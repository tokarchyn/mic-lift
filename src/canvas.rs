use crate::{
    App,
    panel::{FOOTER_ROW, HEIGHT, MARGIN, WIDTH, accent, rect, secondary},
};
use objc2::{MainThreadOnly, rc::Retained, runtime::Sel};
use objc2_app_kit::*;
use objc2_foundation::{MainThreadMarker, NSRect, NSString, ns_string};

pub type Label = Retained<NSTextField>;
pub type Button = Retained<NSButton>;
pub type Surface = Retained<NSBox>;
pub const BODY: f64 = WIDTH - 2. * MARGIN;
pub const END: f64 = WIDTH - MARGIN;

pub fn frame(x: f64, row: f64, width: f64, height: f64) -> NSRect {
    rect(x, HEIGHT - row - height * 0.5, width, height)
}

pub fn symbol(name: &str) -> Option<Retained<NSImage>> {
    NSImage::imageWithSystemSymbolName_accessibilityDescription(&NSString::from_str(name), None)
}

pub fn set_icon(button: &NSButton, name: &str) {
    let gap = match name {
        "chevron.left" | "arrow.right" => "",
        "play.fill" => "\u{2002}",
        _ => " ",
    };
    let title = button.title().to_string();
    button.setTitle(&NSString::from_str(&format!("{gap}{}", title.trim_start())));
    button.setImage(symbol(name).as_deref());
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
