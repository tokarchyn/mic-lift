mod audio;
mod devices;
mod dsp;
mod panel;
mod stream;
mod tray;

use audio::Pipe;
use block2::RcBlock;
use devices::Route;
use objc2::{
    DefinedClass, MainThreadOnly, define_class, msg_send,
    rc::{Retained, autoreleasepool},
    runtime::{AnyObject, Bool, ProtocolObject},
    sel,
};
use objc2_app_kit::*;
use objc2_av_foundation::{AVAuthorizationStatus as Permission, AVCaptureDevice, AVMediaTypeAudio};
use objc2_foundation::{
    MainThreadMarker, NSNotification, NSObject, NSObjectProtocol, NSRunLoop, NSRunLoopCommonModes,
    NSString, NSTimer, ns_string,
};
use panel::Panel;
use std::cell::{Cell, OnceCell, RefCell};
use tray::Tray;

#[derive(Default)]
struct State {
    panel: OnceCell<Panel>,
    tray: OnceCell<Tray>,
    pipe: RefCell<Option<Pipe>>,
    requesting: Cell<bool>,
    timer: RefCell<Option<Retained<NSTimer>>>,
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
            self.ivars().panel.get_or_init(|| Panel::new(self));
            self.ivars().tray.get_or_init(|| Tray::new(self));
            if tray::auto_audio() {
                self.begin();
            } else {
                let message = Route::locate().err()
                    .unwrap_or("Ready   ·   Press Start to enable the microphone");
                self.status(message);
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

        #[unsafe(method(automatic:))]
        fn automatic(&self, _: &AnyObject) { self.tray().toggle_auto_audio(); }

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
                self.halt("Stopped  ·  No audio captured");
            } else if !self.ivars().requesting.get() {
                self.begin();
            }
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

fn permission() -> Permission {
    unsafe { AVCaptureDevice::authorizationStatusForMediaType(AVMediaTypeAudio.unwrap()) }
}

impl App {
    fn panel(&self) -> &Panel {
        self.ivars().panel.get().unwrap()
    }
    fn tray(&self) -> &Tray {
        self.ivars().tray.get().unwrap()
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
            timer.get_or_insert_with(|| unsafe {
                let timer = NSTimer::timerWithTimeInterval_target_selector_userInfo_repeats(
                    0.06,
                    self,
                    sel!(refresh:),
                    None,
                    true,
                );
                NSRunLoop::mainRunLoop().addTimer_forMode(&timer, NSRunLoopCommonModes);
                timer
            });
        } else if let Some(timer) = timer.take() {
            timer.invalidate();
        }
        let text = NSString::from_str(message);
        self.panel().status.setStringValue(&text);
        self.panel().start.setEnabled(!pending);
        self.panel().start.setTitle(if live {
            ns_string!("Stop")
        } else {
            ns_string!("Start")
        });
        self.tray().update(&text, live, pending);
    }

    fn halt(&self, message: &str) {
        self.ivars().pipe.take();
        self.panel().clear();
        self.status(message);
    }

    fn begin(&self) {
        let route = match Route::locate() {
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
                            "Audio error {code}. Check mic access and reconnect the receiver."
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
                let completion = RcBlock::new(|_: Bool| {});
                unsafe {
                    AVCaptureDevice::requestAccessForMediaType_completionHandler(
                        AVMediaTypeAudio.unwrap(),
                        &completion,
                    )
                };
            }
            _ => {
                self.status("Allow Mic Lift in Privacy & Security → Microphone.");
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
            match Route::locate() {
                Ok(_) => println!(
                    "BlackHole 2ch: Wireless GO RX and BlackHole stereo audio formats ready."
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
                ns_string!("Quit Mic Lift"),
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
