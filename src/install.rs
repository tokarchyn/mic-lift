use crate::{
    App,
    canvas::{Button, Canvas, Label, Surface, frame, symbol},
    driver::{self, Driver, Progress, Watch},
    panel::{FOOTER_ROW, MARGIN, WIDTH, accent, card, secondary},
};
use objc2::{MainThreadOnly, rc::Retained, sel};
use objc2_app_kit::*;
use objc2_foundation::{MainThreadMarker, NSString, ns_string};
use std::{cell::RefCell, time::Instant};

const ICON_SIZE: f64 = 96.;
const TEXT_WIDTH: f64 = 420.;
const TEXT_X: f64 = (WIDTH - TEXT_WIDTH) / 2.;
const CARD_TOP: f64 = 318.;
const CARD_BOTTOM: f64 = 494.;
const HEADING_ROW: f64 = 344.;
const FIRST_STEP_ROW: f64 = 378.;
const STEP_SPACING: f64 = 30.;
const STEP_INSET: f64 = 20.;
const STEP_TEXT_X: f64 = TEXT_X + 52.;

const NEXT_STEPS: [(&str, &str); 4] = [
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

struct Words {
    title: &'static str,
    text: &'static str,
    action: &'static str,
    next_steps: bool,
}

fn words(screen: Screen) -> Words {
    match screen {
        Screen::Offer(Driver::Outdated) => Words {
            title: "Update Mic Lift Enhanced",
            text: "This version of Mic Lift needs a newer Mic Lift Enhanced, the virtual microphone any app can listen to.",
            action: "Update…",
            next_steps: true,
        },
        Screen::Offer(_) => Words {
            title: "Set up enhancement",
            text: "Enhancement boosts your voice and sends it to Mic Lift Enhanced, a virtual microphone any app can listen to.",
            action: "Install…",
            next_steps: true,
        },
        Screen::Waiting => Words {
            title: "Finish in the installer",
            text: "Follow the steps in the Installer window.",
            action: "Installing…",
            next_steps: true,
        },
        Screen::NotInstalled => Words {
            title: "Mic Lift Enhanced wasn’t installed",
            text: "Something went wrong, or the installer closed before it finished.",
            action: "Try Again",
            next_steps: true,
        },
        Screen::InstallerMissing => Words {
            title: "The installer didn’t open",
            text: "Mic Lift couldn’t open the Mic Lift Enhanced installer. Download Mic Lift again and replace this copy.",
            action: "Try Again",
            next_steps: false,
        },
    }
}

pub struct Install {
    root: Retained<NSView>,
    title: Label,
    text: Label,
    next_steps: Retained<NSView>,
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
            page.add(&icon, (WIDTH - ICON_SIZE) / 2., 150., ICON_SIZE, ICON_SIZE);
        }
        let title = page.centered("", 236., 23., true);
        let text = page.paragraph(TEXT_X, 284., TEXT_WIDTH, 40., 13.);
        text.setAlignment(NSTextAlignment::Center);
        let next_steps = next_steps(mtm);
        page.view.addSubview(&next_steps);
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
            next_steps,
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
        self.next_steps.setHidden(!words.next_steps);
        self.action.setTitle(&NSString::from_str(words.action));
        let enabled = screen != Screen::Waiting;
        self.action.setEnabled(enabled);
        self.fill.setAlphaValue(if enabled { 1. } else { 0.4 });
        self.screen.replace(Some(screen));
        self.root.setHidden(false);
    }
}

fn next_steps(mtm: MainThreadMarker) -> Retained<NSView> {
    let card_height = CARD_BOTTOM - CARD_TOP;
    let steps = Canvas::new(mtm);
    let center = CARD_TOP + card_height / 2.;
    steps.surface(frame(TEXT_X, center, TEXT_WIDTH, card_height), &card(), 12.);
    let heading = steps.label(
        "What happens next",
        TEXT_X + STEP_INSET,
        HEADING_ROW,
        TEXT_WIDTH - 2. * STEP_INSET,
        12.,
        true,
    );
    heading.setTextColor(Some(&secondary()));
    for (index, (name, step)) in NEXT_STEPS.into_iter().enumerate() {
        let row = FIRST_STEP_ROW + STEP_SPACING * index as f64;
        if let Some(image) = symbol(name) {
            let icon = NSImageView::imageViewWithImage(&image, mtm);
            icon.setContentTintColor(Some(&accent()));
            steps.add(&icon, TEXT_X + STEP_INSET, row, 20., 18.);
        }
        let width = TEXT_X + TEXT_WIDTH - STEP_INSET - STEP_TEXT_X;
        steps.label(step, STEP_TEXT_X, row, width, 13., false);
    }
    steps.view
}
