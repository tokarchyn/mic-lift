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
use objc2_foundation::{NSObject, NSObjectProtocol, NSRect, NSString};
use std::cell::Cell;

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
}

impl Shape {
    pub const REGULAR: Self = Self {
        radius: 7.,
        font: 13.,
        icon: 12.,
        gap: 6.,
        icon_waits: false,
    };
}

pub struct Face {
    skin: Cell<Skin>,
    shape: Shape,
    symbol: Cell<&'static str>,
    hovered: Cell<bool>,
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
        let face = self.ivars();
        let weight = unsafe {
            if face.skin.get().strong {
                NSFontWeightSemibold
            } else {
                NSFontWeightRegular
            }
        };
        let font = NSFont::systemFontOfSize_weight(face.shape.font, weight);
        Text::new(&self.title().to_string(), &font, color)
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

        let middle = bounds.size.height / 2.;
        let text = self.text(&ink(skin.text).colorWithAlphaComponent(strength));
        let focused = self
            .window()
            .and_then(|window| window.firstResponder())
            .is_some_and(|first| std::ptr::eq(&*first, self as &NSResponder));
        let icon_alpha = if hovered || focused {
            1.
        } else if face.shape.icon_waits && skin != Skin::PART_LOOPED {
            0.
        } else {
            skin.icon_alpha * strength
        };
        let icon = self.icon(icon_alpha);
        let mut x = (bounds.size.width - self.natural_width()) / 2.;
        if let Some(icon) = icon {
            let size = icon.size();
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
            x += size.width + face.shape.gap;
        }
        if self.title().length() > 0 {
            text.draw(x, middle, bounds.size.width - x);
        }
    }
}
