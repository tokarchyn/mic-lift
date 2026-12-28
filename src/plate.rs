use crate::{
    App,
    canvas::{Text, ink, rounded, sized_symbol},
    panel::rect,
};
use objc2::{
    AnyThread, DefinedClass, MainThreadOnly, define_class, msg_send,
    rc::Retained,
    runtime::{AnyObject, Sel},
};
use objc2_app_kit::*;
use objc2_foundation::{NSObject, NSObjectProtocol, NSPoint, NSRect, NSSize, NSString};
use std::{cell::Cell, time::Duration};

pub const PICKER_EDGE: f64 = 8.;
const CHECK: [(f64, f64); 3] = [(0., 0.5), (3.6, 4.2), (10.4, -4.)];
const CHECK_WIDTH: f64 = 11.;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Cheer {
    shown: f64,
    drawn: f64,
}

impl Cheer {
    pub const TIME: Duration = Duration::from_millis(1900);
    const SWAP: f64 = 0.16;
    const STROKE_STARTS: f64 = 0.06;
    const STROKE: f64 = 0.26;
    const LEAVE: f64 = 0.2;

    pub fn at(elapsed: Duration, still: bool) -> Self {
        if elapsed >= Self::TIME {
            return Self::default();
        }
        if still {
            return Self {
                shown: 1.,
                drawn: 1.,
            };
        }
        let now = elapsed.as_secs_f64();
        let left = Self::TIME.as_secs_f64() - now;
        let ease = |share: f64| 1. - (1. - share.clamp(0., 1.)).powi(3);
        Self {
            shown: ease(now / Self::SWAP).min(1. - ease(1. - left / Self::LEAVE)),
            drawn: ease((now - Self::STROKE_STARTS) / Self::STROKE),
        }
    }

    fn visible(self) -> f64 {
        (2. * self.shown - 1.).max(0.)
    }

    fn title_visible(self) -> f64 {
        (1. - 2. * self.shown).max(0.)
    }
}

#[derive(Clone, Copy, PartialEq)]
pub struct Skin {
    fill: Option<u32>,
    hover: u32,
    text: u32,
    icon_alpha: f64,
    strong: bool,
}

impl Skin {
    pub const PRIMARY: Self = Self {
        fill: Some(0x7cc6ff),
        hover: 0x97d2ff,
        text: 0x10202c,
        icon_alpha: 1.,
        strong: true,
    };
    pub const TINTED: Self = Self {
        fill: Some(0x23435c),
        hover: 0x2b5170,
        text: 0xc9e7ff,
        icon_alpha: 1.,
        strong: false,
    };
    pub const RAISED: Self = Self {
        fill: Some(0x3a3a3e),
        hover: 0x48484d,
        text: 0xf0f0f2,
        icon_alpha: 1.,
        strong: false,
    };
    pub const PLAIN: Self = Self {
        fill: None,
        hover: 0x3a3a3e,
        text: 0xc2c2c4,
        icon_alpha: 1.,
        strong: false,
    };
    pub const PICKER: Self = Self {
        fill: None,
        hover: 0x3a3a3e,
        text: 0xf0f0f2,
        icon_alpha: 0.75,
        strong: false,
    };
    pub const PICKER_OPEN: Self = Self {
        fill: Some(0x48484d),
        hover: 0x48484d,
        ..Self::PICKER
    };
    pub const LINK: Self = Self {
        fill: None,
        hover: 0x48484d,
        text: 0x7cc6ff,
        icon_alpha: 1.,
        strong: false,
    };
    pub const HEADING: Self = Self {
        fill: None,
        hover: 0x48484d,
        text: 0xf0f0f2,
        icon_alpha: 0.7,
        strong: true,
    };
    pub const PART: Self = Self {
        fill: None,
        hover: 0x48484d,
        text: 0xf0f0f2,
        icon_alpha: 0.55,
        strong: false,
    };
    pub const PART_SHOWN: Self = Self {
        fill: Some(0x58585f),
        hover: 0x606068,
        ..Self::PART
    };
    pub const PART_LOOPED: Self = Self {
        fill: Some(0x7cc6ff),
        hover: 0x97d2ff,
        text: 0x10202c,
        icon_alpha: 1.,
        strong: false,
    };
}

#[derive(Clone, Copy)]
pub struct Shape {
    pub radius: f64,
    pub font: f64,
    pub icon: f64,
    pub gap: f64,
    pub icon_waits: bool,
    pub icon_trails: bool,
}

impl Shape {
    pub const REGULAR: Self = Self {
        radius: 7.,
        font: 13.,
        icon: 12.,
        gap: 6.,
        icon_waits: false,
        icon_trails: false,
    };
    pub const PICKER: Self = Self {
        radius: 6.,
        icon: 10.,
        gap: 4.,
        icon_trails: true,
        ..Self::REGULAR
    };
    pub const SMALL: Self = Self {
        radius: 6.,
        font: 12.,
        icon: 11.,
        gap: 5.,
        ..Self::REGULAR
    };
}

pub struct Face {
    skin: Cell<Skin>,
    shape: Shape,
    symbol: Cell<&'static str>,
    hovered: Cell<bool>,
    cheer: Cell<Cheer>,
    cheer_text: Cell<&'static str>,
}

define_class!(
    #[unsafe(super(NSButton, NSControl, NSView, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "MicLiftPlate"]
    #[ivars = Face]
    pub struct Plate;

    unsafe impl NSObjectProtocol for Plate {}

    impl Plate {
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

        #[unsafe(method(viewDidHide))]
        fn view_did_hide(&self) {
            self.hover(false);
        }

        #[unsafe(method(mouseDownCanMoveWindow))]
        fn mouse_down_can_move_window(&self) -> bool {
            false
        }

        #[unsafe(method(drawFocusRingMask))]
        fn draw_focus_ring_mask(&self) {
            rounded(self.bounds(), self.ivars().shape.radius).fill();
        }

        #[unsafe(method(focusRingMaskBounds))]
        fn focus_ring_mask_bounds(&self) -> NSRect {
            self.bounds()
        }
    }
);

impl Plate {
    pub fn new(
        app: &App,
        title: &str,
        symbol: &'static str,
        action: Sel,
        skin: Skin,
        shape: Shape,
    ) -> Retained<Self> {
        let face = Face {
            skin: Cell::new(skin),
            shape,
            symbol: Cell::new(symbol),
            hovered: Cell::new(false),
            cheer: Cell::default(),
            cheer_text: Cell::default(),
        };
        let this = Self::alloc(app.mtm()).set_ivars(face);
        let plate: Retained<Self> = unsafe { msg_send![super(this), initWithFrame: NSRect::ZERO] };
        plate.setTitle(&NSString::from_str(title));
        plate.setBordered(false);
        unsafe {
            plate.setTarget(Some(app));
            plate.setAction(Some(action));
        }
        let area = unsafe {
            NSTrackingArea::initWithRect_options_owner_userInfo(
                NSTrackingArea::alloc(),
                NSRect::ZERO,
                NSTrackingAreaOptions::MouseEnteredAndExited
                    | NSTrackingAreaOptions::ActiveInKeyWindow
                    | NSTrackingAreaOptions::InVisibleRect,
                Some(&plate as &AnyObject),
                None,
            )
        };
        plate.addTrackingArea(&area);
        plate
    }

    pub fn dress(&self, title: &str, symbol: &'static str, skin: Skin) {
        let face = self.ivars();
        if self.title().to_string() != title {
            self.setTitle(&NSString::from_str(title));
            self.redraw();
        }
        if face.symbol.replace(symbol) != symbol {
            self.redraw();
        }
        self.wear(skin);
    }

    pub fn wear(&self, skin: Skin) {
        if self.ivars().skin.replace(skin) != skin {
            self.redraw();
        }
    }

    pub fn cheer(&self, text: &'static str, cheer: Cheer) {
        self.ivars().cheer_text.set(text);
        if self.ivars().cheer.replace(cheer) != cheer {
            self.redraw();
        }
    }

    pub fn describe(&self, label: &str, tip: &str) {
        self.setAccessibilityLabel(Some(&NSString::from_str(label)));
        self.setToolTip(Some(&NSString::from_str(tip)));
    }

    pub fn natural_width(&self) -> f64 {
        let face = self.ivars();
        let icon = self.icon(1.).map_or(0., |image| image.size().width);
        let text = self.text(&ink(0)).width();
        let gap = if icon > 0. && text > 0. {
            face.shape.gap
        } else {
            0.
        };
        (icon + gap + text).ceil()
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

    fn icon(&self, alpha: f64) -> Option<Retained<NSImage>> {
        let face = self.ivars();
        let name = face.symbol.get();
        if name.is_empty() {
            return None;
        }
        let color = ink(face.skin.get().text).colorWithAlphaComponent(alpha);
        sized_symbol(name, face.shape.icon, &color)
    }

    fn text(&self, color: &NSColor) -> Text {
        self.written(&self.title().to_string(), color)
    }

    fn written(&self, title: &str, color: &NSColor) -> Text {
        let face = self.ivars();
        let weight = unsafe {
            if face.skin.get().strong {
                NSFontWeightSemibold
            } else {
                NSFontWeightRegular
            }
        };
        let font = NSFont::systemFontOfSize_weight(face.shape.font, weight);
        if face.shape.icon_trails {
            Text::cut_in_the_middle(title, &font, color)
        } else {
            Text::new(title, &font, color)
        }
    }

    fn place_icon(&self, icon: &NSImage, x: f64) {
        let size = icon.size();
        let middle = self.bounds().size.height / 2.;
        unsafe {
            icon.drawInRect_fromRect_operation_fraction_respectFlipped_hints(
                rect(x, middle - size.height / 2., size.width, size.height),
                NSRect::ZERO,
                NSCompositingOperation::SourceOver,
                1.,
                true,
                None,
            )
        };
    }

    fn draw_cheer(&self, cheer: Cheer) {
        let face = self.ivars();
        let NSSize { width, height } = self.bounds().size;
        let color = ink(face.skin.get().text).colorWithAlphaComponent(cheer.visible());
        let text = self.written(face.cheer_text.get(), &color);
        let gap = face.shape.gap;
        let x = (width - CHECK_WIDTH - gap - text.width()) / 2.;
        color.set();
        let check = traced(&CHECK, cheer.drawn, NSPoint::new(x, height / 2.));
        check.setLineWidth(1.8);
        check.setLineCapStyle(NSLineCapStyle::Round);
        check.setLineJoinStyle(NSLineJoinStyle::Round);
        check.stroke();
        let text_x = x + CHECK_WIDTH + gap;
        text.draw(text_x, height / 2., width - text_x);
    }

    fn draw(&self) {
        let face = self.ivars();
        let bounds = self.bounds();
        let skin = face.skin.get();
        let enabled = self.isEnabled();
        let hovered = enabled && face.hovered.get();
        let pressed = enabled && self.isHighlighted();
        let strength = if enabled { 1. } else { 0.45 };
        let fill = match skin.fill {
            Some(fill) if !hovered && !pressed => Some(ink(fill)),
            None if !hovered && !pressed => None,
            _ => Some(ink(skin.hover)),
        };
        if let Some(fill) = fill {
            let alpha = if pressed { 0.75 } else { strength };
            fill.colorWithAlphaComponent(alpha).set();
            rounded(bounds, face.shape.radius).fill();
        }

        let cheer = face.cheer.get();
        if cheer.visible() > 0. {
            self.draw_cheer(cheer);
        }
        let strength = strength * cheer.title_visible();
        let middle = bounds.size.height / 2.;
        let text = self.text(&ink(skin.text).colorWithAlphaComponent(strength));
        let focused = self
            .window()
            .and_then(|window| window.firstResponder())
            .is_some_and(|first| std::ptr::eq(&*first, self as &NSResponder));
        let icon_alpha = if hovered || focused {
            cheer.title_visible()
        } else if face.shape.icon_waits && skin != Skin::PART_LOOPED {
            0.
        } else {
            skin.icon_alpha * strength
        };
        let icon = self.icon(icon_alpha);
        if let Some(icon) = icon.as_ref().filter(|_| face.shape.icon_trails) {
            let end = bounds.size.width - PICKER_EDGE - icon.size().width;
            self.place_icon(icon, end);
            text.draw(PICKER_EDGE, middle, end - face.shape.gap - PICKER_EDGE);
            return;
        }
        let mut x = (bounds.size.width - self.natural_width()) / 2.;
        if let Some(icon) = icon {
            self.place_icon(&icon, x);
            x += icon.size().width + face.shape.gap;
        }
        if self.title().length() > 0 {
            text.draw(x, middle, bounds.size.width - x);
        }
    }
}

fn traced(points: &[(f64, f64)], share: f64, from: NSPoint) -> Retained<NSBezierPath> {
    let place = |(x, y): (f64, f64)| NSPoint::new(from.x + x, from.y + y);
    let long = |a: (f64, f64), b: (f64, f64)| (b.0 - a.0).hypot(b.1 - a.1);
    let whole: f64 = points.windows(2).map(|pair| long(pair[0], pair[1])).sum();
    let mut left = whole * share;
    let path = NSBezierPath::bezierPath();
    path.moveToPoint(place(points[0]));
    for pair in points.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        let part = (left / long(a, b)).clamp(0., 1.);
        path.lineToPoint(place((a.0 + (b.0 - a.0) * part, a.1 + (b.1 - a.1) * part)));
        left -= long(a, b);
        if left <= 0. {
            break;
        }
    }
    path
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(ms: u64) -> Cheer {
        Cheer::at(Duration::from_millis(ms), false)
    }

    #[test]
    fn a_cheer_comes_in_stays_and_leaves_the_button_as_it_was() {
        assert_eq!(at(0).shown, 0.);
        assert!(at(80).shown > 0.5 && at(80).drawn < 0.5);
        for ms in [400, 1000, 1690] {
            assert_eq!(at(ms), Cheer { shown: 1., drawn: 1. });
        }
        assert!(at(1800).shown < 1. && at(1800).drawn == 1.);
        for ms in 0..1900 {
            assert!(at(ms).visible() == 0. || at(ms).title_visible() == 0.);
        }
        assert_eq!(at(1900), Cheer::default());
    }

    #[test]
    fn with_reduce_motion_a_cheer_only_appears_and_goes() {
        let still = |ms| Cheer::at(Duration::from_millis(ms), true);
        assert_eq!(still(0), Cheer { shown: 1., drawn: 1. });
        assert_eq!(still(1899), still(0));
        assert_eq!(still(1900), Cheer::default());
    }
}
