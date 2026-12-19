use crate::{
    App,
    driver::{self, Driver, Progress, Watch},
    page::{Actions, Page, Step, Words},
    panel::accent,
};
use objc2::sel;
use objc2_app_kit::NSView;
use std::{cell::RefCell, time::Instant};

const NEXT_STEPS: [Step; 4] = [
    ("shippingbox", "Mic Lift opens the installer."),
    ("lock", "macOS asks for your password."),
    (
        "speaker.slash",
        "Mac audio restarts, so sound pauses for a moment.",
    ),
    ("checkmark.circle", "Enhancement turns on."),
];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Screen {
    Offer(Driver),
    Waiting,
    NotInstalled,
    InstallerMissing,
}

fn words(screen: Screen) -> Words {
    match screen {
        Screen::Offer(Driver::Outdated) => Words {
            title: "Update Mic Lift Enhanced",
            text: "This version of Mic Lift needs a newer Mic Lift Enhanced, the virtual microphone any app can listen to.",
            action: "Update…",
            next_steps: true,
            waiting: false,
        },
        Screen::Offer(_) => Words {
            title: "Set up enhancement",
            text: "Enhancement boosts your voice and sends it to Mic Lift Enhanced, a virtual microphone any app can listen to.",
            action: "Install…",
            next_steps: true,
            waiting: false,
        },
        Screen::Waiting => Words {
            title: "Finish in the installer",
            text: "Follow the steps in the Installer window.",
            action: "Installing…",
            next_steps: true,
            waiting: true,
        },
        Screen::NotInstalled => Words {
            title: "Mic Lift Enhanced wasn’t installed",
            text: "Something went wrong, or the installer closed before it finished.",
            action: "Try Again",
            next_steps: true,
            waiting: false,
        },
        Screen::InstallerMissing => Words {
            title: "The installer didn’t open",
            text: "Mic Lift couldn’t open the Mic Lift Enhanced installer. Download Mic Lift again and replace this copy.",
            action: "Try Again",
            next_steps: false,
            waiting: false,
        },
    }
}

pub struct Install {
    page: Page,
    screen: RefCell<Option<Screen>>,
    watch: RefCell<Option<Watch>>,
}

impl Install {
    pub fn new(app: &App, root: &NSView) -> Self {
        let actions = Actions {
            cancel: sel!(installCancel:),
            confirm: sel!(install:),
        };
        Self {
            page: Page::new(app, root, &NEXT_STEPS, actions, &accent()),
            screen: RefCell::default(),
            watch: RefCell::default(),
        }
    }

    pub fn is_open(&self) -> bool {
        self.screen.borrow().is_some()
    }

    pub fn is_waiting(&self) -> bool {
        *self.screen.borrow() == Some(Screen::Waiting)
    }

    pub fn offer(&self, driver: Driver) {
        self.show(Screen::Offer(driver));
    }

    /// Opens the Mic Lift Enhanced installer and returns whether it opened.
    pub fn start(&self) -> bool {
        if driver::open_installer() {
            self.watch.replace(Some(Watch::new(Instant::now())));
            self.show(Screen::Waiting);
            true
        } else {
            self.show(Screen::InstallerMissing);
            false
        }
    }

    pub fn check(&self) -> Progress {
        let progress = match self.watch.borrow_mut().as_mut() {
            Some(watch) => watch.observe(
                Instant::now(),
                driver::status() == Driver::Ready,
                driver::installer_running(),
            ),
            None => Progress::Waiting,
        };
        if progress == Progress::Failed {
            self.watch.take();
            self.show(Screen::NotInstalled);
        }
        progress
    }

    pub fn close(&self) {
        self.watch.take();
        self.screen.take();
        self.page.hide();
    }

    fn show(&self, screen: Screen) {
        self.page.show(words(screen));
        self.screen.replace(Some(screen));
    }
}
