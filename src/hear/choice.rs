use super::reading::minus;
use crate::{
    App,
    canvas::{Text, draw_symbol, ink, numbers, rounded, white},
    panel::accent,
    profile::Profile,
};
use objc2::{
    AnyThread, DefinedClass, MainThreadOnly, define_class, msg_send,
    rc::Retained,
    runtime::{AnyObject, Sel},
};
use objc2_app_kit::*;
use objc2_foundation::{NSNumber, NSObject, NSObjectProtocol, NSPoint, NSRect, NSString};
use std::cell::{Cell, RefCell};

pub const COLUMNS: [(&str, f64); 5] = [
    ("Boost", 233.),
    ("Threshold", 297.),
    ("Target", 345.),
    ("Rumble", 399.),
    ("Limiter", 451.),
];
pub const NAME_X: f64 = 28.;
const NAME_WIDTH: f64 = 155.;
const VALUE_WIDTH: f64 = 60.;
const SHORT: f64 = 32.;
const TALL: f64 = 40.;

fn values(profile: Profile) -> [String; 5] {
    let level = |used: bool, level: i8, unused: &str| {
        if used {
            minus(level.into())
        } else {
            unused.into()
        }
    };
    [
        format!("+{:.1}", profile.boost()),
        level(profile.smart, profile.floor, "—"),
        level(profile.smart, profile.goal, "—"),
        if profile.low_cut { "On" } else { "Off" }.into(),
        level(profile.limiter, profile.ceiling, "Off"),
    ]
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Look {
    title: String,
    detail: String,
    values: [String; 5],
    differs: [bool; 5],
    current: bool,
}

impl Look {
    pub fn new(title: &str, detail: &str, profile: Profile, heard: Profile) -> Self {
        let (values, compared) = (values(profile), values(heard));
        Self {
            title: title.into(),
            detail: detail.into(),
            differs: std::array::from_fn(|i| values[i] != compared[i]),
            values,
            current: false,
        }
    }

    pub fn checked(self, current: bool) -> Self {
        Self { current, ..self }
    }

    pub fn height(&self) -> f64 {
        if self.detail.is_empty() { SHORT } else { TALL }
    }

    fn spoken(&self) -> String {
        let named = COLUMNS.iter().zip(&self.values);
        let values = named.map(|((name, _), value)| format!("{name} {value}"));
        let about = [&self.title, &self.detail];
        let about = about.into_iter().filter(|text| !text.is_empty()).cloned();
        about.chain(values).collect::<Vec<_>>().join(", ")
    }
}

#[derive(Default)]
pub struct Face {
    look: RefCell<Look>,
    hovered: Cell<bool>,
}

define_class!(
    #[unsafe(super(NSButton, NSControl, NSView, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "MicLiftChoice"]
    #[ivars = Face]
    pub struct Choice;

    unsafe impl NSObjectProtocol for Choice {}

    impl Choice {
        #[unsafe(method(drawRect:))]
        fn draw_rect(&self, _: NSRect) {
            self.draw();
        }

        #[unsafe(method(mouseEntered:))]
        fn mouse_entered(&self, _: &NSEvent) {
            self.hover(true);
        }

        #[unsafe(method(mouseExited:))]
        fn mouse_exited(&self, _: &NSEvent) {
            self.hover(false);
        }

        #[unsafe(method(drawFocusRingMask))]
        fn draw_focus_ring_mask(&self) {
            rounded(self.bounds(), 7.).fill();
        }

        #[unsafe(method(focusRingMaskBounds))]
        fn focus_ring_mask_bounds(&self) -> NSRect {
            self.bounds()
        }
    }
);

impl Choice {
    pub fn new(app: &App, action: Sel, tag: usize, look: Look) -> Retained<Self> {
        let this = Self::alloc(app.mtm()).set_ivars(Face::default());
        let choice: Retained<Self> = unsafe { msg_send![super(this), initWithFrame: NSRect::ZERO] };
        choice.setTitle(&NSString::from_str(&look.title));
        choice.setBordered(false);
        choice.setTag(tag as isize);
        choice.setAccessibilityRole(Some(unsafe { NSAccessibilityRadioButtonRole }));
        unsafe {
            choice.setTarget(Some(app));
            choice.setAction(Some(action));
        }
        let area = unsafe {
            NSTrackingArea::initWithRect_options_owner_userInfo(
                NSTrackingArea::alloc(),
                NSRect::ZERO,
                NSTrackingAreaOptions::MouseEnteredAndExited
                    | NSTrackingAreaOptions::ActiveInKeyWindow
                    | NSTrackingAreaOptions::InVisibleRect,
                Some(&choice as &AnyObject),
                None,
            )
        };
        choice.addTrackingArea(&area);
        choice.wear(look);
        choice
    }

    pub fn wear(&self, look: Look) {
        let face = self.ivars();
        if *face.look.borrow() == look {
            return;
        }
        self.setAccessibilityLabel(Some(&NSString::from_str(&look.spoken())));
        unsafe { self.setAccessibilityValue(Some(&NSNumber::new_bool(look.current))) };
        if look.title.is_empty() || look.detail.is_empty() {
            self.setToolTip(None);
        } else {
            let tip = format!("{}\n{}", look.title, look.detail);
            self.setToolTip(Some(&NSString::from_str(&tip)));
        }
        face.look.replace(look);
        self.redraw();
    }

    fn hover(&self, over: bool) {
        if self.ivars().hovered.replace(over) != over {
            self.redraw();
        }
    }

    fn redraw(&self) {
        let view: &NSView = self;
        view.setNeedsDisplay(true);
    }

    fn draw(&self) {
        let look = self.ivars().look.borrow();
        let bounds = self.bounds();
        if look.current {
            accent().colorWithAlphaComponent(0.16).set();
            rounded(bounds, 7.).fill();
        }
        let shade = if self.isHighlighted() { 0.12 } else { 0.07 };
        if self.isHighlighted() || (self.ivars().hovered.get() && !look.current) {
            white(shade).set();
            rounded(bounds, 7.).fill();
        }
        let middle = bounds.size.height / 2.;
        if look.current {
            draw_symbol("checkmark", 11., &accent(), NSPoint::new(15., middle));
        }
        let title = Text::new(&look.title, &NSFont::systemFontOfSize(13.), &ink(0xf4f4f6));
        if look.detail.is_empty() {
            title.draw(NAME_X, middle, NAME_WIDTH);
        } else {
            title.draw(NAME_X, middle - 7., NAME_WIDTH);
            let small = NSFont::systemFontOfSize(11.);
            Text::new(&look.detail, &small, &ink(0xb6b6ba)).draw(NAME_X, middle + 8., NAME_WIDTH);
        }
        let plain = numbers(12., unsafe { NSFontWeightRegular });
        let strong = numbers(12., unsafe { NSFontWeightSemibold });
        for (((_, end), value), differs) in COLUMNS.iter().zip(&look.values).zip(look.differs) {
            let (font, color) = match (differs, look.current) {
                (true, _) => (&strong, 0xffffff),
                (false, true) => (&plain, 0xdededf),
                (false, false) => (&plain, 0xa8a8ad),
            };
            let text = Text::new(value, font, &ink(color));
            debug_assert!(text.width() <= VALUE_WIDTH);
            text.draw_ending(*end, middle);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_that_play_no_part_are_left_out() {
        let fixed = Profile {
            limiter: false,
            ..Profile::default().with_mode(false)
        };
        assert_eq!(values(fixed)[1..], ["—", "—", "Off", "Off"]);
        assert_eq!(values(Profile::default())[1..], ["−55", "−18", "Off", "−2"]);
    }

    #[test]
    fn only_what_would_change_stands_out() {
        let heard = Profile::default();
        let other = Profile {
            floor: -60,
            low_cut: true,
            ..heard
        };
        let look = Look::new("Desk", "", other, heard);
        assert_eq!(look.differs, [false, true, false, true, false]);
        assert!(look.spoken().starts_with("Desk, Boost +"));
    }
}
