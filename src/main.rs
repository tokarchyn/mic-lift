mod audio;
mod canvas;
mod dates;
mod devices;
mod driver;
mod dsp;
mod hear;
mod help;
mod icon;
mod install;
mod library;
mod mute;
mod page;
mod panel;
mod plate;
mod profile;
mod recordings;
mod shortcut;
mod store;
mod stream;
mod tray;
mod uninstall;
mod update;
mod waveform;

use audio::{Monitor, Pipe};
use block2::RcBlock;
use devices::{Listener, Microphone, Route};
use driver::{Driver, Progress};
use hear::Key;
use install::Install;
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
use plate::Plate;
use shortcut::{Shortcut, Typed};
use std::cell::{Cell, OnceCell, RefCell};
use std::collections::HashMap;
use std::ptr::{self, NonNull};
use tray::Tray;
use uninstall::Uninstall;

const HOLD_INTERVAL: f64 = 2.0;
const BYPASSED_DELAY: f64 = 0.25;
const SECOND_LOOK: f64 = 0.5;

#[derive(Default)]
struct State {
    panel: OnceCell<Panel>,
    tray: OnceCell<Tray>,
    install: OnceCell<Install>,
    install_timer: RefCell<Option<Retained<NSTimer>>>,
    uninstall: OnceCell<Uninstall>,
    uninstall_timer: RefCell<Option<Retained<NSTimer>>>,
    uninstalled: Cell<bool>,
    pipe: RefCell<Option<Pipe>>,
    requesting: Cell<bool>,
    monitor: RefCell<Option<Monitor>>,
    asking: Cell<bool>,
    timer: RefCell<Option<Retained<NSTimer>>>,
    ticker: RefCell<Option<Retained<NSTimer>>>,
    playhead: RefCell<Option<Retained<NSTimer>>>,
    microphones_listener: RefCell<Option<Listener>>,
    restart_listener: OnceCell<Listener>,
    watched: RefCell<HashMap<u32, Listener>>,
    recording: Cell<bool>,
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
            self.ivars().install.get_or_init(|| Install::new(self, self.panel().root()));
            self.ivars().uninstall.get_or_init(|| Uninstall::new(self, self.panel().root()));
            self.ivars().tray.get_or_init(|| Tray::new(self));
            self.show_update();
            self.check_for_update();
            self.timer(update::DUE_CHECK_SECONDS, sel!(updateDue:), true);
            self.show_microphones();
            self.watch_microphones();
            let app = self.retain();
            let restart = devices::watch_restart(move || app.audio_restarted());
            let _ = self.ivars().restart_listener.set(restart);
            self.keep_mute();
            self.timer(HOLD_INTERVAL, sel!(holdMute:), true);
            self.listen_for_shortcut();
            if enhancing() {
                if driver::status() != Driver::Ready {
                    remember_enhancing(false);
                }
                self.start_enhancement();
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
            self.ivars().monitor.take();
            self.panel().put_away();
            self.return_to_source();
            mute::release();
            if self.ivars().uninstalled.get() {
                uninstall::forget_settings();
            }
        }
    }

    unsafe impl NSWindowDelegate for App {
        #[unsafe(method(windowWillClose:))]
        fn window_closing(&self, _: &NSNotification) {
            if self.ivars().recording.get() {
                self.use_shortcut();
            }
            self.panel().close();
            self.sync_ticker();
            if !self.install_page().is_waiting() {
                self.leave_install();
            }
            if !self.uninstall_page().is_waiting() {
                self.leave_uninstall();
            }
        }

        #[unsafe(method(windowDidChangeOcclusionState:))]
        fn window_occlusion(&self, _: &NSNotification) { self.sync_monitor(); }

        #[unsafe(method(windowDidMiniaturize:))]
        fn window_miniaturized(&self, _: &NSNotification) {
            self.panel().hear.list.close();
            self.panel().hear.stop();
            self.sync_ticker();
        }
    }

    unsafe impl NSMenuDelegate for App {
        #[unsafe(method(menuNeedsUpdate:))]
        fn menu_update(&self, _: &NSMenu) {
            if let Some(tray) = self.ivars().tray.get() {
                tray.refresh_preferences();
                let hear = &self.panel().hear;
                tray.show_profiles(self, &hear.title(), hear.is_saved(), &hear.rows());
                self.show_switch();
            }
        }
    }

    unsafe impl NSPopoverDelegate for App {
        #[unsafe(method(popoverWillClose:))]
        fn profiles_closing(&self, _: &NSNotification) {
            self.panel().hear.list_closing();
            self.sync_ticker();
        }
    }

    unsafe impl NSControlTextEditingDelegate for App {
        #[unsafe(method(controlTextDidChange:))]
        fn name_typed(&self, _: &NSNotification) {
            self.panel().hear.name_typed();
        }

        #[unsafe(method(control:textView:doCommandBySelector:))]
        fn name_command(&self, _: &NSControl, _: &NSTextView, command: Sel) -> bool {
            if command == sel!(insertNewline:) {
                self.panel().hear.keep_name();
                self.keep_changes();
                true
            } else if command == sel!(cancelOperation:) {
                self.panel().hear.stop_naming();
                true
            } else {
                false
            }
        }
    }

    unsafe impl NSTextFieldDelegate for App {}

    impl App {
        #[unsafe(method(show:))]
        fn show(&self, _: &AnyObject) { self.panel().show(); }

        #[unsafe(method(quit:))]
        fn quit(&self, _: &AnyObject) { NSApplication::sharedApplication(self.mtm()).terminate(None); }

        #[unsafe(method(login:))]
        fn login(&self, _: &AnyObject) { self.tray().toggle_login(); }

        #[unsafe(method(switchMicrophone:))]
        fn switch_microphone_now(&self, _: &AnyObject) { self.switch_microphone(); }

        #[unsafe(method(tryAgain:))]
        fn try_again(&self, _: &AnyObject) {
            mute::try_again();
            self.show_switch();
        }

        #[unsafe(method(holdMute:))]
        fn hold_mute_now(&self, _: &NSTimer) { self.hold_mute(); }

        #[unsafe(method(updateDue:))]
        fn update_due(&self, _: &NSTimer) { self.check_for_update(); }

        #[unsafe(method(downloadUpdate:))]
        fn download_update(&self, _: &AnyObject) { update::open_release_page(); }

        #[unsafe(method(ignore:))]
        fn ignore(&self, item: &NSMenuItem) {
            let id = item.tag() as u32;
            mute::ignore(id, !mute::is_ignored(id));
            self.show_ignored(&devices::microphones());
            self.show_switch();
        }

        #[unsafe(method(recordShortcut:))]
        fn record_shortcut(&self, _: &AnyObject) {
            if self.ivars().recording.get() {
                self.use_shortcut();
            } else {
                self.ivars().recording.set(true);
                shortcut::unregister();
                self.panel().show_shortcut("Type a shortcut…");
            }
        }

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

        #[unsafe(method(confirmBypassed:))]
        fn confirm_bypassed(&self, _: &NSTimer) {
            self.show_bypassed(self.is_bypassed());
        }

        #[unsafe(method(source:))]
        fn source(&self, item: &NSMenuItem) {
            let id = item.tag() as u32;
            remember_source(id);
            self.show_microphones();
            let live = self.ivars().pipe.borrow().as_ref().map(|pipe| pipe.route.mic);
            if live.is_some_and(|mic| mic != id) {
                self.ivars().pipe.take();
                self.begin(true);
            } else if live.is_none() && !self.ivars().requesting.get() {
                if enhancing() {
                    self.begin(true);
                } else {
                    self.status(ready_or_issue());
                }
            }
        }

        #[unsafe(method(profile:))]
        fn profile(&self, item: &NSMenuItem) {
            let id = item.tag() as u32;
            self.panel()
                .hear
                .use_named((id != tray::DEFAULT_PROFILE).then_some(id));
            self.keep_changes();
        }

        #[unsafe(method(openProfiles:))]
        fn open_profiles(&self, _: &AnyObject) {
            self.panel().open_profiles();
        }

        #[unsafe(method(undoChanges:))]
        fn undo_changes(&self, _: &AnyObject) {
            self.panel().hear.undo_changes();
            self.keep_changes();
        }

        #[unsafe(method(pickProfile:))]
        fn pick_profile(&self, choice: &NSButton) {
            self.panel().hear.pick_row(choice.tag() as usize);
            self.keep_changes();
        }

        #[unsafe(method(playProfiles:))]
        fn play_profiles(&self, _: &AnyObject) {
            self.panel().hear.play_round();
            self.sync_ticker();
        }

        #[unsafe(method(nameProfile:))]
        fn name_profile(&self, button: &NSButton) {
            self.panel().hear.name_row(button.tag() as usize);
        }

        #[unsafe(method(stopNaming:))]
        fn stop_naming(&self, _: &AnyObject) {
            self.panel().hear.stop_naming();
        }

        #[unsafe(method(keepProfile:))]
        fn keep_profile(&self, _: &AnyObject) {
            self.panel().hear.keep_name();
            self.keep_changes();
        }

        #[unsafe(method(manageProfile:))]
        fn manage_profile(&self, button: &Plate) {
            self.panel().hear.list.show_menu(button);
        }

        #[unsafe(method(renameProfile:))]
        fn rename_profile(&self, item: &NSMenuItem) {
            self.panel().hear.name_row(item.tag() as usize);
        }

        #[unsafe(method(releaseProfile:))]
        fn release_profile(&self, item: &NSMenuItem) {
            self.panel().hear.release_row(item.tag() as usize);
            self.keep_changes();
        }

        #[unsafe(method(copyProfiles:))]
        fn copy_profiles(&self, _: &AnyObject) {
            self.panel().hear.show_shelves(true);
        }

        #[unsafe(method(leaveCopying:))]
        fn leave_copying(&self, _: &AnyObject) {
            self.panel().hear.show_shelves(false);
        }

        #[unsafe(method(copyProfile:))]
        fn copy_profile(&self, choice: &NSButton) {
            self.panel().hear.copy_row(choice.tag() as usize);
            self.keep_changes();
        }

        #[unsafe(method(settingHelp:))]
        fn setting_help(&self, sender: &NSButton) {
            self.panel().show_help(sender);
        }

        #[unsafe(method(adjust:))]
        fn adjust(&self, sender: &NSControl) {
            self.panel().hear.adjust(sender);
            self.keep_changes();
        }

        #[unsafe(method(toggleConfiguration:))]
        fn toggle_configuration(&self, _: &AnyObject) {
            self.toggle_page();
        }

        #[unsafe(method(hearListen:))]
        fn hear_listen(&self, _: &AnyObject) {
            self.panel().hear.listen();
            self.sync_ticker();
        }

        #[unsafe(method(hearGraph:))]
        fn hear_graph(&self, graph: &hear::Graph) {
            self.panel().hear.answer(graph);
            self.keep_changes();
        }

        #[unsafe(method(hearPart:))]
        fn hear_part(&self, button: &NSButton) {
            self.panel().hear.play_part(button.tag() as usize);
            self.sync_ticker();
        }

        #[unsafe(method(hearTune:))]
        fn hear_tune(&self, _: &AnyObject) {
            if !self.is_second_click() {
                self.panel().hear.tune();
                self.keep_changes();
            }
        }

        #[unsafe(method(hearCancel:))]
        fn hear_cancel(&self, _: &AnyObject) {
            self.panel().hear.cancel();
            self.sync_ticker();
        }

        #[unsafe(method(hearRecord:))]
        fn hear_record(&self, _: &AnyObject) {
            self.panel().hear.record(recording_source);
            self.sync_ticker();
        }

        #[unsafe(method(hearPlay:))]
        fn hear_play(&self, _: &AnyObject) {
            self.panel().hear.play();
            self.sync_ticker();
        }

        #[unsafe(method(toggle:))]
        fn toggle(&self, _: &AnyObject) {
            if enhancing() {
                remember_enhancing(false);
                self.halt("Stopped");
                self.return_to_source();
            } else if !self.ivars().requesting.get() {
                self.start_enhancement();
            }
        }

        #[unsafe(method(install:))]
        fn install_now(&self, _: &AnyObject) {
            if self.install_page().start() {
                self.status("Installing Mic Lift Enhanced…");
                self.stop_install_watch();
                let timer = self.timer(1.0, sel!(installCheck:), true);
                self.ivars().install_timer.replace(Some(timer));
            }
        }

        #[unsafe(method(installCancel:))]
        fn install_cancel(&self, _: &AnyObject) {
            self.leave_install();
            self.status(ready_or_issue());
        }

        #[unsafe(method(uninstall:))]
        fn uninstall(&self, _: &AnyObject) { self.offer_uninstall(); }

        #[unsafe(method(uninstallNow:))]
        fn uninstall_now(&self, _: &AnyObject) {
            if self.uninstall_page().start() {
                self.stop_uninstall_watch();
                let timer = self.timer(0.25, sel!(uninstallCheck:), true);
                self.ivars().uninstall_timer.replace(Some(timer));
            }
        }

        #[unsafe(method(uninstallCancel:))]
        fn uninstall_cancel(&self, _: &AnyObject) { self.leave_uninstall(); }

        #[unsafe(method(uninstallCheck:))]
        fn uninstall_check(&self, _: &NSTimer) {
            match self.uninstall_page().check() {
                Progress::Waiting => {}
                Progress::Done => self.finish_uninstall(),
                Progress::Failed => self.stop_uninstall_watch(),
            }
        }

        #[unsafe(method(installCheck:))]
        fn install_check(&self, _: &NSTimer) {
            match self.install_page().check() {
                Progress::Waiting => {}
                Progress::Done => self.finish_install(),
                Progress::Failed => {
                    self.stop_install_watch();
                    self.status(ready_or_issue());
                }
            }
        }

        #[unsafe(method(trackPlayback:))]
        fn track_playback(&self, _: &NSTimer) {
            self.panel().hear.track();
            if !self.panel().hear.is_moving() {
                self.sync_ticker();
            }
        }

        #[unsafe(method(tick:))]
        fn tick(&self, _: &NSTimer) {
            self.panel().hear.tick();
            self.keep_changes();
        }

        #[unsafe(method(refresh:))]
        fn refresh(&self, _: &NSTimer) {
            if self.ivars().requesting.get() && permission() != Permission::NotDetermined {
                self.ivars().requesting.set(false);
                self.begin(true);
            }
            if self.ivars().asking.get() && permission() != Permission::NotDetermined {
                self.ivars().asking.set(false);
                self.sync_monitor();
            }
            let peak = self.ivars().monitor.borrow().as_ref().map(Monitor::peak);
            if let Some(peak) = peak {
                self.panel().listen(peak);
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

pub fn is_dev() -> bool {
    NSBundle::mainBundle()
        .bundleIdentifier()
        .is_some_and(|id| id.to_string().ends_with(".dev"))
}

fn enhancing() -> bool {
    NSUserDefaults::standardUserDefaults().boolForKey(ns_string!("AudioOn"))
}

fn remember_enhancing(on: bool) {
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

fn remember_source(id: u32) {
    let (Some(uid), Some(title)) = (devices::uid(id), devices::title(id)) else {
        return;
    };
    let defaults = NSUserDefaults::standardUserDefaults();
    for (key, value) in [
        (ns_string!("SourceMicrophone"), uid),
        (ns_string!("SourceMicrophoneName"), title),
    ] {
        let value = NSString::from_str(&value);
        unsafe { defaults.setObject_forKey(Some(&value), key) };
    }
}

fn locate_route() -> Result<Route, &'static str> {
    Route::locate(chosen_source().as_deref())
}

fn ready_or_issue() -> &'static str {
    match driver::status() {
        Driver::Missing => "Turn on Enhancement to install Mic Lift Enhanced.",
        Driver::Outdated => "Turn on Enhancement to update Mic Lift Enhanced.",
        Driver::Ready => locate_route().err().unwrap_or("Ready"),
    }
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

fn listening_detail() -> String {
    match permission() {
        Permission::Authorized | Permission::NotDetermined => devices::system_microphone()
            .and_then(devices::title)
            .unwrap_or_else(|| "No microphone".into()),
        _ => format!("Allow {} in Privacy & Security → Microphone to see your voice.", name()),
    }
}

fn allow_recording() -> Result<(), String> {
    match permission() {
        Permission::Authorized => Ok(()),
        Permission::NotDetermined => {
            request_permission();
            Err("Allow microphone access, then start recording again.".into())
        }
        _ => Err(format!("Allow {} in Privacy & Security → Microphone.", name())),
    }
}

fn source_microphone() -> Option<u32> {
    devices::source(chosen_source().as_deref())
}

fn recording_source() -> Result<(u32, f64), String> {
    allow_recording()?;
    let mic = source_microphone().ok_or("Choose a source microphone on the main page first.")?;
    let rate = devices::input_rate(mic)
        .ok_or("Set the source microphone to mono or stereo in Audio MIDI Setup.")?;
    if devices::is_muted(mic) == Some(true) {
        return Err("The source microphone is muted. Unmute it, then start recording again.".into());
    }
    Ok((mic, rate))
}

impl App {
    fn panel(&self) -> &Panel {
        self.ivars().panel.get().unwrap()
    }
    fn tray(&self) -> &Tray {
        self.ivars().tray.get().unwrap()
    }
    fn install_page(&self) -> &Install {
        self.ivars().install.get().unwrap()
    }
    fn uninstall_page(&self) -> &Uninstall {
        self.ivars().uninstall.get().unwrap()
    }

    fn show_home(&self, visible: bool) {
        if !visible {
            self.panel().hear.stop();
            self.sync_ticker();
        }
        self.panel().show_home(visible);
        self.sync_monitor();
    }

    fn start_enhancement(&self) {
        if driver::status() != Driver::Ready {
            self.status(ready_or_issue());
            self.offer_install();
            return;
        }
        remember_enhancing(true);
        self.use_enhanced();
        self.begin(true);
    }

    fn offer_install(&self) {
        if !self.install_page().is_waiting() && !self.uninstall_page().is_waiting() {
            self.leave_uninstall();
            self.install_page().offer(driver::status());
            self.show_home(false);
        }
        self.panel().show();
    }

    fn stop_install_watch(&self) {
        if let Some(timer) = self.ivars().install_timer.take() {
            timer.invalidate();
        }
    }

    fn leave_install(&self) {
        self.stop_install_watch();
        self.install_page().close();
        self.show_home(true);
    }

    fn offer_uninstall(&self) {
        if !self.uninstall_page().is_waiting() {
            self.stop_install_watch();
            self.install_page().close();
            self.uninstall_page().offer();
            self.show_home(false);
        }
        self.panel().show();
    }

    fn stop_uninstall_watch(&self) {
        if let Some(timer) = self.ivars().uninstall_timer.take() {
            timer.invalidate();
        }
    }

    fn leave_uninstall(&self) {
        self.stop_uninstall_watch();
        self.uninstall_page().close();
        self.show_home(!self.install_page().is_open());
    }

    fn finish_uninstall(&self) {
        self.stop_uninstall_watch();
        self.ivars().uninstalled.set(true);
        uninstall::remove_login_item();
        uninstall::move_to_trash();
        NSApplication::sharedApplication(self.mtm()).terminate(None);
    }

    fn finish_install(&self) {
        self.leave_install();
        self.show_microphones();
        self.start_enhancement();
        self.panel().show();
    }

    fn show_update(&self) {
        self.tray().show_update(update::available().as_deref());
    }

    fn check_for_update(&self) {
        if update::is_due() {
            let app = self.retain();
            update::check(move || app.show_update());
        }
    }

    fn watch_microphones(&self) {
        let app = self.retain();
        let listener = devices::watch_microphones(move || {
            app.show_microphones();
            app.keep_mute();
            app.resume();
        });
        self.ivars().microphones_listener.replace(Some(listener));
    }

    fn audio_restarted(&self) {
        self.ivars().watched.borrow_mut().clear();
        self.watch_microphones();
        mute::forget_devices();
        self.ivars().pipe.take();
        self.ivars().monitor.take();
        self.panel().hear.stop();
        self.show_microphones();
        self.keep_mute();
        self.status(ready_or_issue());
        self.resume();
    }

    fn repeating(&self, action: Sel) -> Retained<NSTimer> {
        self.timer(0.06, action, true)
    }

    fn timer(&self, seconds: f64, action: Sel, repeats: bool) -> Retained<NSTimer> {
        unsafe {
            let timer = NSTimer::timerWithTimeInterval_target_selector_userInfo_repeats(
                seconds, self, action, None, repeats,
            );
            NSRunLoop::mainRunLoop().addTimer_forMode(&timer, NSRunLoopCommonModes);
            timer
        }
    }

    fn sync_ticker(&self) {
        // Only the recording playhead needs display-rate updates. Keep
        // device polling and recording on their existing slower timer.
        let mut playhead = self.ivars().playhead.borrow_mut();
        if self.panel().hear.is_moving() {
            playhead.get_or_insert_with(|| self.timer(1. / 60., sel!(trackPlayback:), true));
        } else if let Some(timer) = playhead.take() {
            timer.invalidate();
        }
        let mut ticker = self.ivars().ticker.borrow_mut();
        if self.panel().hear.is_busy() {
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
        self.show_ignored(&microphones);

        let sources = devices::sources();
        let chosen = chosen_source();
        let source = devices::source(chosen.as_deref());
        if chosen.is_none()
            && let Some(id) = source
        {
            remember_source(id);
        }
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
        self.panel().source.setToolTip(Some(&NSString::from_str(
            title.as_deref().unwrap_or("Choose a source microphone"),
        )));
        if self.panel().use_source(source_key()) {
            self.panel().clear();
            self.apply();
            self.sync_ticker();
        }
        self.panel().hear.follow(source_microphone());
        self.sync_monitor();
        self.sync_bypassed();
    }

    fn is_bypassed(&self) -> bool {
        let enhanced = devices::enhanced();
        self.ivars().pipe.borrow().is_some()
            && enhanced.is_some()
            && devices::system_microphone() != enhanced
    }

    fn sync_bypassed(&self) {
        if self.is_bypassed() {
            self.timer(BYPASSED_DELAY, sel!(confirmBypassed:), false);
        } else {
            self.show_bypassed(false);
        }
    }

    fn show_bypassed(&self, bypassed: bool) {
        self.panel().show_bypassed(bypassed);
        self.tray().show_bypassed(bypassed);
    }

    fn show_picker(
        &self,
        menu: &NSMenu,
        popup: &NSPopUpButton,
        microphones: &[Microphone],
        current: Option<u32>,
        action: Sel,
    ) {
        let describe = |microphone: &Microphone| {
            (microphone.title.clone(), current == Some(microphone.id), true)
        };
        self.list_microphones(menu, microphones, action, describe);
        if let Some(menu) = popup.menu() {
            self.list_microphones(&menu, microphones, action, describe);
        }
        if !current.is_some_and(|id| popup.selectItemWithTag(id as isize)) {
            popup.selectItemAtIndex(if microphones.is_empty() { 0 } else { -1 });
        }
        popup.setEnabled(!microphones.is_empty());
    }

    fn show_ignored(&self, microphones: &[Microphone]) {
        let describe = |microphone: &Microphone| {
            let title = if devices::can_mute(microphone.id) {
                microphone.title.clone()
            } else {
                format!("{} (can’t be muted)", microphone.title)
            };
            (title, mute::is_ignored(microphone.id), true)
        };
        self.list_microphones(&self.tray().ignored, microphones, sel!(ignore:), describe);
        let popup = &self.panel().ignored;
        if let Some(menu) = popup.menu() {
            self.list_microphones(&menu, microphones, sel!(ignore:), describe);
            let ignored: Vec<_> = microphones
                .iter()
                .filter(|microphone| mute::is_ignored(microphone.id))
                .collect();
            let title = match ignored.as_slice() {
                [] => "None".into(),
                [one] => one.title.clone(),
                many => format!("{} microphones", many.len()),
            };
            unsafe {
                menu.insertItemWithTitle_action_keyEquivalent_atIndex(
                    &NSString::from_str(&title),
                    None,
                    ns_string!(""),
                    0,
                )
            };
        }
        popup.setEnabled(!microphones.is_empty());
    }

    fn keep_mute(&self) {
        mute::apply(mute::is_off());
        let microphones = devices::microphones();
        {
            let mut watched = self.ivars().watched.borrow_mut();
            watched.retain(|id, _| microphones.iter().any(|microphone| microphone.id == *id));
            for microphone in &microphones {
                let id = microphone.id;
                watched.entry(id).or_insert_with(|| {
                    let app = self.retain();
                    devices::watch_mute(id, move || app.hold_mute())
                });
            }
        }
        self.show_switch();
    }

    fn switch_microphone(&self) {
        mute::turn_off(!mute::is_off());
        self.show_switch();
    }

    fn hold_mute(&self) {
        if mute::hold() {
            self.timer(SECOND_LOOK, sel!(holdMute:), false);
        }
        self.show_switch();
    }

    fn show_switch(&self) {
        let off = mute::is_off();
        let report = mute::report();
        let warnings = report.warnings.join(". ");
        let caveat = (off && !warnings.is_empty()).then_some(warnings.as_str());
        self.panel().show_mute(off, caveat);
        self.tray().show_switch(off, report);
        self.sync_monitor();
    }

    fn sync_monitor(&self) {
        let mic = self.monitored_microphone();
        let running = self.ivars().monitor.borrow().as_ref().map(|monitor| monitor.mic);
        if running != mic {
            let stopped = self.ivars().monitor.take().is_some();
            let started = mic.and_then(|mic| Monitor::start(mic).ok());
            if stopped && self.ivars().pipe.borrow().is_none() {
                self.panel().clear();
            }
            self.ivars().monitor.replace(started);
        }
        self.panel().show_listening(&listening_detail());
        self.sync_refresh();
    }

    fn monitored_microphone(&self) -> Option<u32> {
        if self.ivars().pipe.borrow().is_some() || mute::is_off() || !self.panel().is_watched() {
            return None;
        }
        match permission() {
            Permission::Authorized if self.panel().is_configuring() => source_microphone(),
            Permission::Authorized => devices::system_microphone(),
            Permission::NotDetermined => {
                if !self.ivars().asking.replace(true) {
                    request_permission();
                }
                None
            }
            _ => None,
        }
    }

    fn listen_for_shortcut(&self) {
        let app = self.retain();
        shortcut::on_press(move || app.switch_microphone());
        let app = self.retain();
        let typed = RcBlock::new(move |event: NonNull<NSEvent>| {
            if app.ivars().recording.get() {
                app.typed(unsafe { event.as_ref() });
                ptr::null_mut()
            } else if app.use_key(unsafe { event.as_ref() }) {
                ptr::null_mut()
            } else {
                event.as_ptr()
            }
        });
        unsafe { NSEvent::addLocalMonitorForEventsMatchingMask_handler(NSEventMask::KeyDown, &typed) };
        self.use_shortcut();
    }

    fn typed(&self, event: &NSEvent) {
        match Shortcut::typed(event) {
            Typed::Incomplete => NSBeep(),
            Typed::Cancel => self.use_shortcut(),
            Typed::Clear => {
                Shortcut::save(None);
                self.use_shortcut();
            }
            Typed::Shortcut(typed) => match shortcut::register(Some(&typed)) {
                Ok(()) => {
                    Shortcut::save(Some(&typed));
                    self.use_shortcut();
                }
                Err(_) => {
                    NSBeep();
                    self.panel()
                        .show_shortcut(&format!("{} is taken. Try another", typed.title));
                }
            },
        }
    }

    fn use_shortcut(&self) {
        self.ivars().recording.set(false);
        let saved = Shortcut::saved();
        let title = match (&saved, shortcut::register(saved.as_ref())) {
            (None, _) => "Record Shortcut".into(),
            (Some(saved), Ok(())) => saved.title.clone(),
            (Some(saved), Err(_)) => format!("{} is taken", saved.title),
        };
        self.panel().show_shortcut(&title);
    }

    fn use_enhanced(&self) {
        if let Some(enhanced) = devices::enhanced()
            && devices::system_microphone() != Some(enhanced)
        {
            let _ = devices::set_system_microphone(enhanced);
        }
    }

    fn resume(&self) {
        if enhancing()
            && self.ivars().pipe.borrow().is_none()
            && !self.ivars().requesting.get()
        {
            self.begin(false);
        }
    }

    fn return_to_source(&self) {
        let enhanced = devices::enhanced();
        if enhanced.is_some()
            && devices::system_microphone() == enhanced
            && let Some(source) = devices::source(chosen_source().as_deref())
        {
            let _ = devices::set_system_microphone(source);
        }
    }

    fn list_microphones(
        &self,
        menu: &NSMenu,
        microphones: &[Microphone],
        action: Sel,
        describe: impl Fn(&Microphone) -> (String, bool, bool),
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
            let (title, checked, enabled) = describe(microphone);
            let item = add(&title, Some(action));
            unsafe { item.setTarget(Some(self)) };
            item.setTag(microphone.id as isize);
            item.setState(checked.into());
            item.setEnabled(enabled);
        }
        if microphones.is_empty() {
            add("No microphones found", None).setEnabled(false);
        }
    }

    fn is_second_click(&self) -> bool {
        NSApplication::sharedApplication(self.mtm())
            .currentEvent()
            .is_some_and(|event| {
                event.r#type() == NSEventType::LeftMouseUp && event.clickCount() > 1
            })
    }

    fn keep_changes(&self) {
        if self.panel().save() {
            self.apply();
        }
        self.sync_ticker();
    }

    fn use_list_key(&self, event: &NSEvent, step: Option<Key>) -> bool {
        let hear = &self.panel().hear;
        let command = event
            .modifierFlags()
            .contains(NSEventModifierFlags::Command);
        match (step, event.keyCode()) {
            _ if hear.list.is_naming() => return false,
            (Some(step), _) => {
                hear.key(step);
            }
            _ if command => return false,
            (_, 53) => hear.list.close(),
            (_, 36 | 49 | 76) if hear.list.has_focused_button() => return false,
            (_, 36 | 76) => hear.list.close(),
            (_, 49) if event.isARepeat() => {}
            (_, 49) => hear.play_round(),
            (_, 125) => hear.step_rows(1),
            (_, 126) => hear.step_rows(-1),
            _ => return false,
        }
        self.keep_changes();
        true
    }

    fn use_key(&self, event: &NSEvent) -> bool {
        let flags = event.modifierFlags();
        let command = flags.contains(NSEventModifierFlags::Command);
        let shift = flags.contains(NSEventModifierFlags::Shift);
        let typed = event
            .characters()
            .map(|keys| keys.to_string().to_lowercase())
            .unwrap_or_default();
        let step = match typed.as_str() {
            "z" if command && shift => Some(Key::Redo),
            "z" if command => Some(Key::Undo),
            _ => None,
        };
        if self.panel().hear.list.is_open() {
            return self.use_list_key(event, step);
        }
        if !self.panel().takes_keys(event) {
            return false;
        }
        if let Some(step) = step {
            self.panel().hear.key(step);
            self.keep_changes();
            return true;
        }
        if !self.panel().is_configuring() {
            return false;
        }
        let key = match (typed.as_str(), event.keyCode()) {
            ("[", _) if command => {
                self.toggle_page();
                return true;
            }
            _ if command || flags.contains(NSEventModifierFlags::Option) => return false,
            (_, 53) if self.panel().hear.ui().close_help() => return true,
            (_, 53) => Key::Escape,
            (_, 49) if !self.panel().needs_space() => Key::Space,
            (_, 123) if !self.panel().needs_arrows() => Key::Left,
            (_, 124) if !self.panel().needs_arrows() => Key::Right,
            _ => return false,
        };
        if key == Key::Space && event.isARepeat() {
            return true;
        }
        let used = self.panel().hear.key(key);
        self.keep_changes();
        used
    }

    fn toggle_page(&self) {
        if self.ivars().recording.get() {
            self.use_shortcut();
        }
        self.panel().toggle_configuration();
        self.sync_ticker();
        self.sync_monitor();
    }

    fn apply(&self) {
        if let Some(pipe) = self.ivars().pipe.borrow().as_ref() {
            pipe.shared.settings.store(self.panel().settings());
        } else if self.ivars().monitor.borrow().is_none() {
            self.panel().clear();
        }
    }

    fn status(&self, message: &str) {
        self.sync_monitor();
        let live = self.ivars().pipe.borrow().is_some();
        let pending = self.ivars().requesting.get();
        let on = enhancing();
        let text = NSString::from_str(message);
        self.panel().set_status(&text, live, on, pending);
        self.panel().hear.follow(source_microphone());
        self.tray().update(&text, live, on, pending);
        self.sync_bypassed();
    }

    fn sync_refresh(&self) {
        let state = self.ivars();
        let busy = state.pipe.borrow().is_some()
            || state.requesting.get()
            || state.monitor.borrow().is_some()
            || state.asking.get();
        let mut timer = state.timer.borrow_mut();
        if busy {
            // Continue checking the route while tracking a menu or dragging a slider.
            timer.get_or_insert_with(|| self.repeating(sel!(refresh:)));
        } else if let Some(timer) = timer.take() {
            timer.invalidate();
        }
    }

    fn halt(&self, message: &str) {
        self.ivars().pipe.take();
        self.panel().clear();
        self.status(message);
    }

    fn begin(&self, reveal: bool) {
        let show = || {
            if reveal {
                self.panel().show();
            }
        };
        if driver::status() != Driver::Ready {
            remember_enhancing(false);
            self.status(ready_or_issue());
            show();
            return;
        }
        let route = match locate_route() {
            Ok(route) => route,
            Err(issue) => {
                self.status(issue);
                show();
                return;
            }
        };
        match permission() {
            Permission::Authorized => {
                let rate = route.rate / 1000.0;
                match Pipe::start(route, self.panel().settings()) {
                    Ok(pipe) => {
                        self.ivars().pipe.replace(Some(pipe));
                        self.status(&format!("Live · {rate} kHz"));
                    }
                    Err(code) => {
                        self.status(&format!(
                            "Audio error {code}. Check mic access and reconnect the source microphone."
                        ));
                        show();
                    }
                }
            }
            Permission::NotDetermined => {
                self.ivars().requesting.set(true);
                self.status("Waiting for microphone permission…");
                show();
                // AVFoundation calls back on an arbitrary queue. The main-thread
                // timer observes authorization and revalidates the devices.
                request_permission();
            }
            _ => {
                self.status(&format!("Allow {} in Privacy & Security → Microphone.", name()));
                show();
            }
        }
    }
}

fn editing_menu(mtm: MainThreadMarker) -> Retained<NSMenuItem> {
    let menu = NSMenu::initWithTitle(NSMenu::alloc(mtm), ns_string!("Edit"));
    for (title, action, key) in [
        ("Undo", sel!(undo:), "z"),
        ("Redo", sel!(redo:), "Z"),
        ("Cut", sel!(cut:), "x"),
        ("Copy", sel!(copy:), "c"),
        ("Paste", sel!(paste:), "v"),
        ("Select All", sel!(selectAll:), "a"),
    ] {
        unsafe {
            menu.addItemWithTitle_action_keyEquivalent(
                &NSString::from_str(title),
                Some(action),
                &NSString::from_str(key),
            )
        };
    }
    let item = NSMenuItem::new(mtm);
    item.setSubmenu(Some(&menu));
    item
}

fn main() {
    autoreleasepool(|_| {
        if std::env::args_os()
            .nth(1)
            .is_some_and(|arg| arg == "--check")
        {
            match driver::status() {
                Driver::Ready => {}
                Driver::Missing => {
                    println!("Mic Lift Enhanced: not installed.");
                    std::process::exit(1);
                }
                Driver::Outdated => {
                    println!(
                        "Mic Lift Enhanced: older than version {}, which Mic Lift needs.",
                        driver::bundled_version().unwrap_or_default()
                    );
                    std::process::exit(1);
                }
            }
            match locate_route() {
                Ok(route) => println!(
                    "Mic Lift Enhanced: {} and audio formats ready.",
                    devices::title(route.mic).unwrap_or_default()
                ),
                Err(issue) => {
                    println!("Mic Lift Enhanced: {issue}");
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
        bar.addItem(&editing_menu(mtm));
        app.setMainMenu(Some(&bar));
        let this = App::alloc(mtm).set_ivars(State::default());
        let delegate: Retained<App> = unsafe { msg_send![super(this), init] };
        app.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
        app.run();
    });
}
