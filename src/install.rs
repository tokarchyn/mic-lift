use crate::{
    App,
    canvas::{Button, Canvas, Label, Surface},
    driver::{self, Driver, Progress, Watch},
    panel::{FOOTER_ROW, MARGIN, WIDTH},
};
use objc2::{MainThreadOnly, rc::Retained, sel};
use objc2_app_kit::*;
use objc2_foundation::{NSString, ns_string};
use std::{cell::RefCell, time::Instant};

const ICON_SIZE: f64 = 96.;
const TEXT_WIDTH: f64 = 470.;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Screen {
    Offer(Driver),
    Waiting,
    NotInstalled,
    InstallerMissing,
}

struct Words {
    title: &'static str,
    text: &'static str,
    action: &'static str,
}

fn words(screen: Screen) -> Words {
    match screen {
        Screen::Offer(Driver::Outdated) => Words {
            title: "Update Mic Lift Enhanced",
            text: "This version of Mic Lift needs a newer Mic Lift Enhanced, the virtual microphone that carries your boosted voice. The installer asks for your password and restarts Mac audio. All sound pauses for a moment.",
            action: "Update…",
        },
        Screen::Offer(_) => Words {
            title: "Set up enhancement",
            text: "Enhancement sends your boosted voice to Mic Lift Enhanced, a virtual microphone that calling apps can use. Mic Lift opens an installer for it, which asks for your password and restarts Mac audio. All sound pauses for a moment.",
            action: "Install…",
        },
        Screen::Waiting => Words {
            title: "Finish in the installer",
            text: "Follow the steps in the Installer window. Enhancement starts as soon as Mic Lift Enhanced is ready.",
            action: "Installing…",
        },
        Screen::NotInstalled => Words {
            title: "Mic Lift Enhanced wasn’t installed",
            text: "Something went wrong, or the installer closed before it finished. Try again.",
            action: "Try Again",
        },
        Screen::InstallerMissing => Words {
            title: "The installer didn’t open",
            text: "Mic Lift couldn’t open the Mic Lift Enhanced installer. Download Mic Lift again and replace this copy.",
            action: "Try Again",
        },
    }
}

pub struct Install {
    root: Retained<NSView>,
    title: Label,
    text: Label,
    action: Button,
    fill: Surface,
    screen: RefCell<Option<Screen>>,
    watch: RefCell<Option<Watch>>,
}

impl Install {
    pub fn new(app: &App, root: &NSView) -> Self {
        let mtm = app.mtm();
        let page = Canvas::new(mtm);
        if let Some(image) = NSApplication::sharedApplication(mtm).applicationIconImage() {
            let icon = NSImageView::imageViewWithImage(&image, mtm);
            icon.setImageScaling(NSImageScaling::ScaleProportionallyUpOrDown);
            page.add(&icon, (WIDTH - ICON_SIZE) / 2., 200., ICON_SIZE, ICON_SIZE);
        }
        let title = page.centered("", 284., 23., true);
        let text = page.paragraph((WIDTH - TEXT_WIDTH) / 2., 352., TEXT_WIDTH, 84., 13.);
        text.setAlignment(NSTextAlignment::Center);
        let cancel = page.button(app, "Cancel", sel!(installCancel:));
        cancel.setKeyEquivalent(ns_string!("\u{1b}"));
        page.add(&cancel, MARGIN - 8., FOOTER_ROW, 60., 30.);
        let (action, fill) = page.primary(app, sel!(install:), 150.);
        page.view.setHidden(true);
        root.addSubview(&page.view);
        Self {
            root: page.view,
            title,
            text,
            action,
            fill,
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
        self.root.setHidden(true);
    }

    fn show(&self, screen: Screen) {
        let words = words(screen);
        self.title.setStringValue(&NSString::from_str(words.title));
        self.text.setStringValue(&NSString::from_str(words.text));
        self.action.setTitle(&NSString::from_str(words.action));
        let enabled = screen != Screen::Waiting;
        self.action.setEnabled(enabled);
        self.fill.setAlphaValue(if enabled { 1. } else { 0.4 });
        self.screen.replace(Some(screen));
        self.root.setHidden(false);
    }
}
