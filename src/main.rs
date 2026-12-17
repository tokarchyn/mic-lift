mod audio;
mod devices;
mod dsp;
mod panel;
mod setup;
mod stream;
mod tray;
mod tune;
mod waveform;

use audio::Pipe;
use block2::RcBlock;
use devices::{Microphone, Route};
use objc2::{
    DefinedClass, MainThreadOnly, Message, define_class, msg_send,
    rc::{Retained, autoreleasepool},
    runtime::{AnyObject, Bool, ProtocolObject, Sel},
    sel,
};
use objc2_app_kit::*;
use objc2_av_foundation::{AVAuthorizationStatus as Permission, AVCaptureDevice, AVMediaTypeAudio};
use objc2_foundation::{
    MainThreadMarker, NSBundle, NSNotification, NSObject, NSObjectProtocol, NSRunLoop,
    NSRunLoopCommonModes, NSString, NSTimer, NSUserDefaults, ns_string,
};
use panel::Panel;
use setup::Setup;
use std::cell::{Cell, OnceCell, RefCell};
use tray::Tray;
use waveform::Waveform;

#[derive(Default)]
struct State {
    panel: OnceCell<Panel>,
    tray: OnceCell<Tray>,
    setup: OnceCell<Setup>,
    pipe: RefCell<Option<Pipe>>,
    requesting: Cell<bool>,
    timer: RefCell<Option<Retained<NSTimer>>>,
    ticker: RefCell<Option<Retained<NSTimer>>>,
}

define_class!(
    #[unsafe(super = NSObject)]
    #[thread_kind = MainThreadOnly]
    #[ivars = State]
    struct App;

    unsafe impl NSObjectProtocol for App {}

    unsafe impl NSApplicationDelegate for App {
        #[unsafe(method(applicationDidFinishLaunching:))]
        fn launched(&self, _: &NSNotification) {
            self.ivars().panel.get_or_init(|| Panel::new(self, source_key()));
            self.ivars().setup.get_or_init(|| Setup::new(self, self.panel().root()));
            self.ivars().tray.get_or_init(|| Tray::new(self));
            self.show_microphones();
            let app = self.retain();
            devices::watch_microphones(move || app.show_microphones());
            if audio_was_on() {
                self.begin();
            } else {
                self.status(ready_or_issue());
                self.panel().show();
            }
        }

        #[unsafe(method(applicationShouldHandleReopen:hasVisibleWindows:))]
        fn reopen(&self, _: &NSApplication, _: bool) -> bool {
            self.panel().show();
            false
        }

        #[unsafe(method(applicationWillTerminate:))]
        fn terminating(&self, _: &NSNotification) {
            self.ivars().pipe.take();
        }
    }

    unsafe impl NSWindowDelegate for App {
        #[unsafe(method(windowWillClose:))]
        fn window_closing(&self, _: &NSNotification) {
            self.setup().pause();
            self.sync_ticker();
        }
    }

    unsafe impl NSMenuDelegate for App {
        #[unsafe(method(menuNeedsUpdate:))]
        fn menu_update(&self, _: &NSMenu) {
            if let Some(tray) = self.ivars().tray.get() { tray.refresh_preferences(); }
        }
    }

    impl App {
        #[unsafe(method(show:))]
        fn show(&self, _: &AnyObject) { self.panel().show(); }

        #[unsafe(method(quit:))]
        fn quit(&self, _: &AnyObject) { NSApplication::sharedApplication(self.mtm()).terminate(None); }

        #[unsafe(method(login:))]
        fn login(&self, _: &AnyObject) { self.tray().toggle_login(); }

        #[unsafe(method(microphone:))]
        fn microphone(&self, item: &NSMenuItem) {
            if let Err(code) = devices::set_system_microphone(item.tag() as u32) {
                let alert = NSAlert::new(self.mtm());
                alert.setMessageText(ns_string!("Couldn’t switch the Mac microphone"));
                alert.setInformativeText(&NSString::from_str(&format!("Core Audio error {code}.")));
                alert.runModal();
            }
            self.show_microphones();
        }

        #[unsafe(method(source:))]
        fn source(&self, item: &NSMenuItem) {
            let id = item.tag() as u32;
            if let (Some(uid), Some(title)) = (devices::uid(id), devices::title(id)) {
                remember_source(&uid, &title);
            }
            self.show_microphones();
            let live = self.ivars().pipe.borrow().as_ref().map(|pipe| pipe.route.mic);
            if live.is_some_and(|mic| mic != id) {
                self.ivars().pipe.take();
                self.begin();
            } else if live.is_none() && !self.ivars().requesting.get() {
                self.status(ready_or_issue());
            }
        }

        #[unsafe(method(reset:))]
        fn reset(&self, _: &AnyObject) {
            self.panel().reset();
            self.apply();
        }

        #[unsafe(method(adjust:))]
        fn adjust(&self, _: &AnyObject) {
            self.panel().adjust();
            self.apply();
        }

        #[unsafe(method(toggle:))]
        fn toggle(&self, _: &AnyObject) {
            if self.ivars().pipe.borrow().is_some() {
                remember_audio(false);
                self.halt("Stopped");
            } else if !self.ivars().requesting.get() {
                remember_audio(true);
                self.begin();
            }
        }

        #[unsafe(method(configure:))]
        fn configure(&self, _: &AnyObject) {
            self.setup().open(self.panel().settings());
            self.panel().show_home(false);
        }

        #[unsafe(method(setupCancel:))]
        fn setup_cancel(&self, _: &AnyObject) { self.leave_setup(); }

        #[unsafe(method(setupRecord:))]
        fn setup_record(&self, _: &AnyObject) {
            self.setup().record(recording_source);
            self.sync_ticker();
        }

        #[unsafe(method(setupStep:))]
        fn setup_step(&self, button: &NSButton) {
            self.setup().redo(button.tag() as usize, recording_source);
            self.sync_ticker();
        }

        #[unsafe(method(setupPlay:))]
        fn setup_play(&self, button: &NSButton) {
            self.setup().play(button.tag() as usize);
            self.sync_ticker();
        }

        #[unsafe(method(setupSeek:))]
        fn setup_seek(&self, wave: &Waveform) {
            self.setup().seek(wave.index(), wave.clicked());
            self.sync_ticker();
        }

        #[unsafe(method(setupLike:))]
        fn setup_like(&self, button: &NSButton) {
            self.setup().like(button.tag() as usize, button.state() == NSControlStateValueOn);
        }

        #[unsafe(method(setupNarrow:))]
        fn setup_narrow(&self, _: &AnyObject) {
            self.setup().narrow();
            self.sync_ticker();
        }

        #[unsafe(method(setupBack:))]
        fn setup_back(&self, _: &AnyObject) {
            self.setup().back();
            self.sync_ticker();
        }

        #[unsafe(method(setupChoose:))]
        fn setup_choose(&self, _: &AnyObject) {
            if let Some((boost, floor)) = self.setup().chosen() {
                self.panel().use_tuned(boost, floor);
                self.apply();
                self.leave_setup();
            }
        }

        #[unsafe(method(tick:))]
        fn tick(&self, _: &NSTimer) {
            self.setup().tick();
            self.sync_ticker();
        }

        #[unsafe(method(refresh:))]
        fn refresh(&self, _: &NSTimer) {
            if self.ivars().requesting.get() && permission() != Permission::NotDetermined {
                self.ivars().requesting.set(false);
                self.begin();
            }
            let result = {
                let mut pipe = self.ivars().pipe.borrow_mut();
                let Some(pipe) = pipe.as_mut() else { return };
                pipe.check().map(|()| pipe.shared.levels())
            };
            match result {
                Ok(levels) => self.panel().update(levels),
                Err(message) => self.halt(message),
            }
        }
    }
);

pub fn name() -> String {
    NSBundle::mainBundle()
        .objectForInfoDictionaryKey(ns_string!("CFBundleDisplayName"))
        .and_then(|name| name.downcast::<NSString>().ok())
        .map_or_else(|| "Mic Lift".into(), |name| name.to_string())
}

fn wave_icon() -> Option<Retained<NSImage>> {
    use objc2::AnyThread;
    let data = objc2_foundation::NSData::with_bytes(include_bytes!("../assets/Wave.svg"));
    let icon = NSImage::initWithData(NSImage::alloc(), &data)?;
    icon.setTemplate(true);
    Some(icon)
}

pub fn is_dev() -> bool {
    NSBundle::mainBundle()
        .bundleIdentifier()
        .is_some_and(|id| id.to_string().ends_with(".dev"))
}

fn audio_was_on() -> bool {
    NSUserDefaults::standardUserDefaults().boolForKey(ns_string!("AudioOn"))
}

fn remember_audio(on: bool) {
    NSUserDefaults::standardUserDefaults().setBool_forKey(on, ns_string!("AudioOn"));
}

fn chosen_source() -> Option<String> {
    NSUserDefaults::standardUserDefaults()
        .stringForKey(ns_string!("SourceMicrophone"))
        .map(|uid| uid.to_string())
}

fn chosen_source_name() -> Option<String> {
    NSUserDefaults::standardUserDefaults()
        .stringForKey(ns_string!("SourceMicrophoneName"))
        .map(|name| name.to_string())
}

fn source_key() -> Option<String> {
    chosen_source().or_else(|| devices::source(None).and_then(devices::uid))
}

fn remember_source(uid: &str, title: &str) {
    let defaults = NSUserDefaults::standardUserDefaults();
    for (key, value) in [
        (ns_string!("SourceMicrophone"), uid),
        (ns_string!("SourceMicrophoneName"), title),
    ] {
        let value = NSString::from_str(value);
        unsafe { defaults.setObject_forKey(Some(&value), key) };
    }
}

fn locate_route() -> Result<Route, &'static str> {
    Route::locate(chosen_source().as_deref())
}

fn ready_or_issue() -> &'static str {
    locate_route().err().unwrap_or("Ready")
}

fn permission() -> Permission {
    unsafe { AVCaptureDevice::authorizationStatusForMediaType(AVMediaTypeAudio.unwrap()) }
}

fn request_permission() {
    let completion = RcBlock::new(|_: Bool| {});
    unsafe {
        AVCaptureDevice::requestAccessForMediaType_completionHandler(
            AVMediaTypeAudio.unwrap(),
            &completion,
        )
    };
}

fn recording_source() -> Result<(u32, f64), String> {
    match permission() {
        Permission::Authorized => {}
        Permission::NotDetermined => {
            request_permission();
            return Err("Allow microphone access, then press Start Recording again.".into());
        }
        _ => return Err(format!("Allow {} in Privacy & Security → Microphone.", name())),
    }
    let mic = devices::source(chosen_source().as_deref())
        .ok_or("Choose a source microphone on the main page first.")?;
    let rate = devices::input_rate(mic)
        .ok_or("Set the source microphone to mono or stereo in Audio MIDI Setup.")?;
    Ok((mic, rate))
}

impl App {
    fn panel(&self) -> &Panel {
        self.ivars().panel.get().unwrap()
    }
    fn tray(&self) -> &Tray {
        self.ivars().tray.get().unwrap()
    }
    fn setup(&self) -> &Setup {
        self.ivars().setup.get().unwrap()
    }

    fn leave_setup(&self) {
        self.setup().close();
        self.sync_ticker();
        self.panel().show_home(true);
    }

    fn repeating(&self, action: Sel) -> Retained<NSTimer> {
        unsafe {
            let timer = NSTimer::timerWithTimeInterval_target_selector_userInfo_repeats(
                0.06, self, action, None, true,
            );
            NSRunLoop::mainRunLoop().addTimer_forMode(&timer, NSRunLoopCommonModes);
            timer
        }
    }

    fn sync_ticker(&self) {
        let mut ticker = self.ivars().ticker.borrow_mut();
        if self.setup().busy() {
            ticker.get_or_insert_with(|| self.repeating(sel!(tick:)));
        } else if let Some(timer) = ticker.take() {
            timer.invalidate();
        }
    }

    fn show_microphones(&self) {
        let microphones = devices::microphones();
        let current = devices::system_microphone();
        let (menu, popup) = (&self.tray().microphones, &self.panel().microphone);
        self.show_picker(menu, popup, &microphones, current, sel!(microphone:));

        let sources = devices::sources();
        let chosen = chosen_source();
        let source = devices::source(chosen.as_deref());
        let (menu, popup) = (&self.tray().sources, &self.panel().source);
        self.show_picker(menu, popup, &sources, source, sel!(source:));
        let title = source
            .and_then(devices::title)
            .or_else(|| chosen.and_then(|_| chosen_source_name()));
        if source.is_none()
            && let Some(title) = &title
        {
            let missing = NSString::from_str(&format!("{title} (not connected)"));
            for menu in [Some(menu.clone()), popup.menu()].into_iter().flatten() {
                let item = unsafe {
                    menu.insertItemWithTitle_action_keyEquivalent_atIndex(
                        &missing,
                        None,
                        ns_string!(""),
                        0,
                    )
                };
                item.setEnabled(false);
                item.setState(NSControlStateValueOn);
            }
            popup.selectItemAtIndex(0);
        }
        self.panel().show_source(title.as_deref().unwrap_or("Source"));
        if self.panel().use_source(source_key()) {
            self.apply();
            self.setup().restart(self.panel().settings());
            self.sync_ticker();
        }
    }

    fn show_picker(
        &self,
        menu: &NSMenu,
        popup: &NSPopUpButton,
        microphones: &[Microphone],
        current: Option<u32>,
        action: Sel,
    ) {
        self.list_microphones(menu, microphones, current, action);
        if let Some(menu) = popup.menu() {
            self.list_microphones(&menu, microphones, current, action);
        }
        if !current.is_some_and(|id| popup.selectItemWithTag(id as isize)) {
            popup.selectItemAtIndex(if microphones.is_empty() { 0 } else { -1 });
        }
        popup.setEnabled(!microphones.is_empty());
    }

    fn list_microphones(
        &self,
        menu: &NSMenu,
        microphones: &[Microphone],
        current: Option<u32>,
        action: Sel,
    ) {
        menu.removeAllItems();
        menu.setAutoenablesItems(false);
        let add = |title: &str, action| unsafe {
            menu.addItemWithTitle_action_keyEquivalent(
                &NSString::from_str(title),
                action,
                ns_string!(""),
            )
        };
        for microphone in microphones {
            let item = add(&microphone.title, Some(action));
            unsafe { item.setTarget(Some(self)) };
            item.setTag(microphone.id as isize);
            item.setState((current == Some(microphone.id)).into());
        }
        if microphones.is_empty() {
            add("No microphones found", None).setEnabled(false);
        }
    }

    fn apply(&self) {
        if let Some(pipe) = self.ivars().pipe.borrow().as_ref() {
            pipe.shared.settings.store(self.panel().settings());
        } else {
            self.panel().clear();
        }
    }

    fn status(&self, message: &str) {
        let live = self.ivars().pipe.borrow().is_some();
        let pending = self.ivars().requesting.get();
        let mut timer = self.ivars().timer.borrow_mut();
        if live || pending {
            // Continue checking the route while tracking a menu or dragging a slider.
            timer.get_or_insert_with(|| self.repeating(sel!(refresh:)));
        } else if let Some(timer) = timer.take() {
            timer.invalidate();
        }
        let text = NSString::from_str(message);
        self.panel().set_status(&text, live, pending);
        self.tray().update(&text, live, pending);
    }

    fn halt(&self, message: &str) {
        self.ivars().pipe.take();
        self.panel().clear();
        self.status(message);
    }

    fn begin(&self) {
        let route = match locate_route() {
            Ok(route) => route,
            Err(issue) => {
                self.status(issue);
                self.panel().show();
                return;
            }
        };
        match permission() {
            Permission::Authorized => {
                let rate = route.rate / 1000.0;
                match Pipe::start(route, self.panel().settings()) {
                    Ok(pipe) => {
                        self.ivars().pipe.replace(Some(pipe));
                        self.status(&format!("Live   ·   {rate} kHz   ·   BlackHole 2ch"));
                    }
                    Err(code) => {
                        self.status(&format!(
                            "Audio error {code}. Check mic access and reconnect the source microphone."
                        ));
                        self.panel().show();
                    }
                }
            }
            Permission::NotDetermined => {
                self.ivars().requesting.set(true);
                self.status("Waiting for microphone permission…");
                self.panel().show();
                // AVFoundation calls back on an arbitrary queue. The main-thread
                // timer observes authorization and revalidates the devices.
                request_permission();
            }
            _ => {
                self.status(&format!("Allow {} in Privacy & Security → Microphone.", name()));
                self.panel().show();
            }
        }
    }
}

fn main() {
    autoreleasepool(|_| {
        if std::env::args_os()
            .nth(1)
            .is_some_and(|arg| arg == "--check")
        {
            match locate_route() {
                Ok(route) => println!(
                    "BlackHole 2ch: {} and BlackHole audio formats ready.",
                    devices::title(route.mic).unwrap_or_default()
                ),
                Err(issue) => {
                    println!("BlackHole 2ch: {issue}");
                    std::process::exit(1);
                }
            }
            return;
        }
        let mtm = MainThreadMarker::new().unwrap();
        let app = NSApplication::sharedApplication(mtm);
        app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
        let bar = NSMenu::new(mtm);
        let item = NSMenuItem::new(mtm);
        let menu = NSMenu::new(mtm);
        unsafe {
            menu.addItemWithTitle_action_keyEquivalent(
                ns_string!("Close Window"),
                Some(sel!(performClose:)),
                ns_string!("w"),
            );
            menu.addItemWithTitle_action_keyEquivalent(
                &NSString::from_str(&format!("Quit {}", name())),
                Some(sel!(terminate:)),
                ns_string!("q"),
            );
        }
        item.setSubmenu(Some(&menu));
        bar.addItem(&item);
        app.setMainMenu(Some(&bar));
        let this = App::alloc(mtm).set_ivars(State::default());
        let delegate: Retained<App> = unsafe { msg_send![super(this), init] };
        app.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
        app.run();
    });
}
