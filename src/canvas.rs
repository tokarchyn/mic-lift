use crate::{
    App,
    panel::{FOOTER_ROW, HEIGHT, MARGIN, WIDTH, accent, rect, secondary},
};
use objc2::{
    MainThreadOnly, define_class, msg_send,
    rc::Retained,
    runtime::{AnyObject, Sel},
};
use objc2_app_kit::*;
use objc2_foundation::{
    MainThreadMarker, NSAttributedString, NSDictionary, NSObject, NSObjectProtocol, NSPoint,
    NSRect, NSSize, NSString, ns_string,
};

pub type Label = Retained<NSTextField>;
pub type Button = Retained<NSButton>;
pub type Surface = Retained<NSBox>;
pub const BODY: f64 = WIDTH - 2. * MARGIN;
pub const END: f64 = WIDTH - MARGIN;
const LABEL_INSET: f64 = 2.;

pub fn frame(x: f64, row: f64, width: f64, height: f64) -> NSRect {
    rect(x, HEIGHT - row - height * 0.5, width, height)
}

pub fn ink(hex: u32) -> Retained<NSColor> {
    let channel = |shift: u32| f64::from(hex >> shift & 0xff) / 255.;
    NSColor::colorWithSRGBRed_green_blue_alpha(channel(16), channel(8), channel(0), 1.)
}

pub fn white(alpha: f64) -> Retained<NSColor> {
    NSColor::colorWithWhite_alpha(1., alpha)
}

pub fn rounded(frame: NSRect, radius: f64) -> Retained<NSBezierPath> {
    NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(frame, radius, radius)
}

pub fn fill(frame: NSRect, color: &NSColor) {
    color.set();
    NSRectFillUsingOperation(frame, NSCompositingOperation::SourceOver);
}

pub fn numbers(size: f64, weight: NSFontWeight) -> Retained<NSFont> {
    NSFont::monospacedDigitSystemFontOfSize_weight(size, weight)
}

pub struct Text {
    line: Retained<NSAttributedString>,
}

impl Text {
    pub fn new(text: &str, font: &NSFont, color: &NSColor) -> Self {
        Self::cut(text, font, color, NSLineBreakMode::ByTruncatingTail)
    }

    pub fn cut_in_the_middle(text: &str, font: &NSFont, color: &NSColor) -> Self {
        Self::cut(text, font, color, NSLineBreakMode::ByTruncatingMiddle)
    }

    fn cut(text: &str, font: &NSFont, color: &NSColor, breaks: NSLineBreakMode) -> Self {
        let style = NSMutableParagraphStyle::new();
        style.setLineBreakMode(breaks);
        let attributes: Retained<NSDictionary<NSString, AnyObject>> = unsafe {
            NSDictionary::from_slices(
                &[
                    NSFontAttributeName,
                    NSForegroundColorAttributeName,
                    NSParagraphStyleAttributeName,
                ],
                &[
                    font as &AnyObject,
                    color as &AnyObject,
                    &style as &AnyObject,
                ],
            )
        };
        let line = unsafe {
            NSAttributedString::new_with_attributes(&NSString::from_str(text), &attributes)
        };
        Self { line }
    }

    pub fn width(&self) -> f64 {
        self.line.size().width
    }

    pub fn draw(&self, x: f64, middle: f64, width: f64) {
        let height = self.line.size().height;
        self.line
            .drawInRect(rect(x, (middle - height / 2.).round(), width, height));
    }

    pub fn draw_centered(&self, x: f64, middle: f64) {
        let width = self.width();
        self.draw(x - width / 2., middle, width + 1.);
    }

    pub fn draw_ending(&self, end: f64, middle: f64) {
        let width = self.width();
        self.draw(end - width, middle, width + 1.);
    }
}

pub fn draw_symbol(name: &str, size: f64, color: &NSColor, center: NSPoint) {
    let Some(image) = sized_symbol(name, size, color) else {
        return;
    };
    let NSSize { width, height } = image.size();
    unsafe {
        image.drawInRect_fromRect_operation_fraction_respectFlipped_hints(
            rect(center.x - width / 2., center.y - height / 2., width, height),
            NSRect::ZERO,
            NSCompositingOperation::SourceOver,
            1.,
            true,
            None,
        )
    };
}

pub fn sized_symbol(name: &str, size: f64, color: &NSColor) -> Option<Retained<NSImage>> {
    let look = NSImageSymbolConfiguration::configurationWithPointSize_weight(size, unsafe {
        NSFontWeightMedium
    })
    .configurationByApplyingConfiguration(
        &NSImageSymbolConfiguration::configurationWithHierarchicalColor(color),
    );
    symbol(name)?.imageWithSymbolConfiguration(&look)
}

define_class!(
    #[unsafe(super(NSView, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "MicLiftBoard"]
    pub struct Board;

    unsafe impl NSObjectProtocol for Board {}

    impl Board {
        #[unsafe(method(isFlipped))]
        fn is_flipped(&self) -> bool {
            true
        }
    }
);

impl Board {
    pub fn new(mtm: MainThreadMarker, frame: NSRect) -> Retained<Self> {
        unsafe { msg_send![Self::alloc(mtm), initWithFrame: frame] }
    }

    pub fn surface(&self, frame: NSRect, color: &NSColor, radius: f64) -> Surface {
        let fill = NSBox::new(self.mtm());
        fill.setBoxType(NSBoxType::Custom);
        fill.setTitlePosition(NSTitlePosition::NoTitle);
        fill.setBorderWidth(0.);
        fill.setCornerRadius(radius);
        fill.setFillColor(color);
        fill.setFrame(frame);
        self.addSubview(&fill);
        fill
    }

    pub fn place(&self, item: &NSView, x: f64, middle: f64, width: f64, height: f64) {
        item.setFrame(rect(x, (middle - height / 2.).round(), width, height));
        self.addSubview(item);
    }

    pub fn label(&self, text: &str, font: &NSFont, color: &NSColor, at: (f64, f64, f64)) -> Label {
        let item = NSTextField::labelWithString(&NSString::from_str(text), self.mtm());
        item.setFont(Some(font));
        item.setTextColor(Some(color));
        item.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
        let height = item.fittingSize().height;
        let (x, middle, width) = at;
        self.place(
            &item,
            x - LABEL_INSET,
            middle,
            width + 2. * LABEL_INSET,
            height,
        );
        item
    }
}

pub fn symbol(name: &str) -> Option<Retained<NSImage>> {
    NSImage::imageWithSystemSymbolName_accessibilityDescription(&NSString::from_str(name), None)
}

pub fn primary_style(button: &NSButton) {
    button.setBordered(false);
    button.setImagePosition(NSCellImagePosition::ImageLeft);
    button.setImageHugsTitle(true);
    button.setContentTintColor(Some(&NSColor::colorWithWhite_alpha(0.08, 1.)));
    button.setFont(Some(&NSFont::systemFontOfSize_weight(13., unsafe {
        NSFontWeightSemibold
    })));
}

pub struct Canvas {
    pub view: Retained<NSView>,
    pub mtm: MainThreadMarker,
}

impl Canvas {
    pub fn new(mtm: MainThreadMarker) -> Self {
        Self::with_height(mtm, HEIGHT)
    }

    pub fn with_height(mtm: MainThreadMarker, height: f64) -> Self {
        let view = NSView::initWithFrame(NSView::alloc(mtm), rect(0., 0., WIDTH, height));
        Self { view, mtm }
    }

    pub fn add(&self, item: &NSView, x: f64, row: f64, w: f64, h: f64) {
        item.setFrame(rect(
            x,
            self.view.bounds().size.height - row - h * 0.5,
            w,
            h,
        ));
        self.view.addSubview(item);
    }

    pub fn surface(&self, frame: NSRect, color: &NSColor, radius: f64) -> Retained<NSBox> {
        let fill = NSBox::new(self.mtm);
        fill.setBoxType(NSBoxType::Custom);
        fill.setTitlePosition(NSTitlePosition::NoTitle);
        fill.setBorderWidth(0.);
        fill.setCornerRadius(radius);
        fill.setFillColor(color);
        fill.setFrame(frame);
        self.view.addSubview(&fill);
        fill
    }

    pub fn label(&self, text: &str, x: f64, row: f64, w: f64, size: f64, bold: bool) -> Label {
        let item = NSTextField::labelWithString(&NSString::from_str(text), self.mtm);
        let weight = if bold {
            unsafe { NSFontWeightSemibold }
        } else {
            unsafe { NSFontWeightRegular }
        };
        item.setFont(Some(&NSFont::systemFontOfSize_weight(size, weight)));
        item.setTextColor(Some(&NSColor::colorWithWhite_alpha(0.94, 1.)));
        item.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
        let height = item.fittingSize().height;
        self.add(&item, x, row, w, height);
        item
    }

    pub fn paragraph(&self, x: f64, row: f64, w: f64, h: f64, size: f64) -> Label {
        let item = NSTextField::wrappingLabelWithString(ns_string!(""), self.mtm);
        item.setFont(Some(&NSFont::systemFontOfSize(size)));
        item.setTextColor(Some(&secondary()));
        item.setPreferredMaxLayoutWidth(w);
        self.add(&item, x, row, w, h);
        item
    }

    pub fn button(&self, app: &App, title: &str, action: Sel) -> Retained<NSButton> {
        let button = unsafe {
            NSButton::buttonWithTitle_target_action(
                &NSString::from_str(title),
                Some(app),
                Some(action),
                self.mtm,
            )
        };
        button.setBordered(false);
        button.setImagePosition(NSCellImagePosition::ImageLeft);
        button.setImageHugsTitle(true);
        button.setContentTintColor(Some(&secondary()));
        button
    }

    pub fn centered(&self, text: &str, row: f64, size: f64, bold: bool) -> Label {
        let l = self.label(text, MARGIN, row, BODY, size, bold);
        l.setAlignment(NSTextAlignment::Center);
        l
    }

    pub fn primary(&self, app: &App, action: Sel, width: f64) -> (Button, Surface) {
        let fill = self.surface(frame(END - width, FOOTER_ROW, width, 34.), &accent(), 10.);
        let b = self.button(app, "", action);
        primary_style(&b);
        self.add(&b, END - width, FOOTER_ROW, width, 34.);
        (b, fill)
    }
}
