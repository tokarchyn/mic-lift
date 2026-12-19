use crate::{
    App,
    canvas::{Button, Canvas, Label, Surface, frame, symbol},
    panel::{FOOTER_ROW, MARGIN, WIDTH, accent, card, secondary},
};
use objc2::{MainThreadOnly, rc::Retained, runtime::Sel};
use objc2_app_kit::*;
use objc2_foundation::{MainThreadMarker, NSString, ns_string};

const ICON_SIZE: f64 = 96.;
const TEXT_WIDTH: f64 = 420.;
const TEXT_X: f64 = (WIDTH - TEXT_WIDTH) / 2.;
const CARD_TOP: f64 = 318.;
const CARD_PADDING: f64 = 26.;
const HEADING_ROW: f64 = CARD_TOP + CARD_PADDING;
const FIRST_STEP_ROW: f64 = 378.;
const STEP_SPACING: f64 = 30.;
const STEP_INSET: f64 = 20.;
const STEP_TEXT_X: f64 = TEXT_X + 52.;

pub type Step = (&'static str, &'static str);

pub struct Words {
    pub title: &'static str,
    pub text: &'static str,
    pub action: &'static str,
    pub next_steps: bool,
    pub waiting: bool,
}

pub struct Actions {
    pub cancel: Sel,
    pub confirm: Sel,
}

pub struct Page {
    root: Retained<NSView>,
    title: Label,
    text: Label,
    next_steps: Retained<NSView>,
    action: Button,
    fill: Surface,
}

impl Page {
    pub fn new(
        app: &App,
        root: &NSView,
        steps: &[Step],
        actions: Actions,
        color: &NSColor,
    ) -> Self {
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
        let next_steps = next_steps(mtm, steps);
        page.view.addSubview(&next_steps);
        let cancel = page.button(app, "Cancel", actions.cancel);
        cancel.setKeyEquivalent(ns_string!("\u{1b}"));
        page.add(&cancel, MARGIN - 8., FOOTER_ROW, 60., 30.);
        let (action, fill) = page.primary(app, actions.confirm, 150.);
        fill.setFillColor(color);
        page.view.setHidden(true);
        root.addSubview(&page.view);
        Self {
            root: page.view,
            title,
            text,
            next_steps,
            action,
            fill,
        }
    }

    pub fn show(&self, words: Words) {
        self.title.setStringValue(&NSString::from_str(words.title));
        self.text.setStringValue(&NSString::from_str(words.text));
        self.next_steps.setHidden(!words.next_steps);
        self.action.setTitle(&NSString::from_str(words.action));
        self.action.setEnabled(!words.waiting);
        self.fill
            .setAlphaValue(if words.waiting { 0.4 } else { 1. });
        self.root.setHidden(false);
    }

    pub fn hide(&self) {
        self.root.setHidden(true);
    }
}

fn next_steps(mtm: MainThreadMarker, steps: &[Step]) -> Retained<NSView> {
    let last_row = FIRST_STEP_ROW + STEP_SPACING * (steps.len().max(1) - 1) as f64;
    let card_height = last_row + CARD_PADDING - CARD_TOP;
    let view = Canvas::new(mtm);
    let center = CARD_TOP + card_height / 2.;
    view.surface(frame(TEXT_X, center, TEXT_WIDTH, card_height), &card(), 12.);
    let heading = view.label(
        "What happens next",
        TEXT_X + STEP_INSET,
        HEADING_ROW,
        TEXT_WIDTH - 2. * STEP_INSET,
        12.,
        true,
    );
    heading.setTextColor(Some(&secondary()));
    for (index, (name, step)) in steps.iter().enumerate() {
        let row = FIRST_STEP_ROW + STEP_SPACING * index as f64;
        if let Some(image) = symbol(name) {
            let icon = NSImageView::imageViewWithImage(&image, mtm);
            icon.setContentTintColor(Some(&accent()));
            view.add(&icon, TEXT_X + STEP_INSET, row, 20., 18.);
        }
        let width = TEXT_X + TEXT_WIDTH - STEP_INSET - STEP_TEXT_X;
        view.label(step, STEP_TEXT_X, row, width, 13., false);
    }
    view.view
}
