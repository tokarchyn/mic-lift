use crate::panel::rect;
use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::Bool;
use objc2_app_kit::*;
use objc2_foundation::{NSArray, NSPoint, NSRect, NSSize, NSString};

const SIZE: f64 = 18.;
const SVG_ORIGIN: f64 = 188.;
const SVG_SIZE: f64 = 648.;
const BARS: [[f64; 4]; 5] = [
    [266., 569., 289., 483.],
    [359., 649., 425., 403.],
    [454., 728., 570., 296.],
    [599., 621., 665., 375.],
    [735., 541., 758., 455.],
];
const BAR_WIDTH: f64 = 78.;
const SLASH_START: [f64; 2] = [2.5, 16.];
const SLASH_END: [f64; 2] = [15.5, 2.];
const SLASH_WIDTH: f64 = 1.8;
const SLASH_GAP: f64 = 4.6;
const BADGE_CENTER: [f64; 2] = [SIZE - 3.3, 3.3];
const BADGE_GAP: f64 = 4.7;

fn svg_point(x: f64, y: f64) -> NSPoint {
    let scale = SIZE / SVG_SIZE;
    NSPoint::new((x - SVG_ORIGIN) * scale, SIZE - (y - SVG_ORIGIN) * scale)
}

fn bars() -> Retained<NSBezierPath> {
    let path = NSBezierPath::bezierPath();
    for [x0, y0, x1, y1] in BARS {
        path.moveToPoint(svg_point(x0, y0));
        path.lineToPoint(svg_point(x1, y1));
    }
    path.setLineWidth(BAR_WIDTH * SIZE / SVG_SIZE);
    path.setLineCapStyle(NSLineCapStyle::Round);
    path
}

fn slash() -> Retained<NSBezierPath> {
    let path = NSBezierPath::bezierPath();
    path.moveToPoint(NSPoint::new(SLASH_START[0], SLASH_START[1]));
    path.lineToPoint(NSPoint::new(SLASH_END[0], SLASH_END[1]));
    path.setLineWidth(SLASH_WIDTH);
    path.setLineCapStyle(NSLineCapStyle::Round);
    path
}

fn slash_gap() -> Retained<NSBezierPath> {
    let [x0, y0] = SLASH_START;
    let [x1, y1] = SLASH_END;
    let length = (x1 - x0).hypot(y1 - y0);
    let half = SLASH_GAP * 0.5;
    let (ux, uy) = ((x1 - x0) / length * half, (y1 - y0) / length * half);
    let (nx, ny) = (-uy, ux);
    let corners = [
        (x0 - ux + nx, y0 - uy + ny),
        (x1 + ux + nx, y1 + uy + ny),
        (x1 + ux - nx, y1 + uy - ny),
        (x0 - ux - nx, y0 - uy - ny),
    ];
    let path = NSBezierPath::bezierPath();
    path.moveToPoint(NSPoint::new(corners[0].0, corners[0].1));
    for (x, y) in &corners[1..] {
        path.lineToPoint(NSPoint::new(*x, *y));
    }
    path.closePath();
    path
}

fn badge_gap() -> Retained<NSBezierPath> {
    let [x, y] = BADGE_CENTER;
    NSBezierPath::bezierPathWithOvalInRect(rect(
        x - BADGE_GAP,
        y - BADGE_GAP,
        2. * BADGE_GAP,
        2. * BADGE_GAP,
    ))
}

fn leave_out(gap: &NSBezierPath) {
    let clip = NSBezierPath::bezierPathWithRect(rect(-SIZE, -SIZE, 3. * SIZE, 3. * SIZE));
    clip.appendBezierPath(gap);
    clip.setWindingRule(NSWindingRule::EvenOdd);
    clip.addClip();
}

fn badge(name: &NSString, color: &NSColor) -> Option<Retained<NSImage>> {
    let size = NSImageSymbolConfiguration::configurationWithPointSize_weight(6.8, unsafe {
        NSFontWeightBlack
    });
    let palette = NSImageSymbolConfiguration::configurationWithPaletteColors(
        &NSArray::from_slice(&[color]),
    );
    NSImage::imageWithSystemSymbolName_accessibilityDescription(name, None)?
        .imageWithSymbolConfiguration(&size.configurationByApplyingConfiguration(&palette))
}

pub fn waveform(slashed: bool, red: bool, corner: Option<&NSString>) -> Retained<NSImage> {
    let color = if red {
        NSColor::systemRedColor()
    } else {
        NSColor::blackColor()
    };
    let corner = corner.and_then(|name| badge(name, &color));
    let draw = RcBlock::new(move |_: NSRect| {
        color.set();
        NSGraphicsContext::saveGraphicsState_class();
        if let Some(corner) = &corner {
            let size = corner.size();
            let [x, y] = BADGE_CENTER;
            corner.drawInRect(rect(
                x - size.width * 0.5,
                y - size.height * 0.5,
                size.width,
                size.height,
            ));
            leave_out(&badge_gap());
        }
        NSGraphicsContext::saveGraphicsState_class();
        if slashed {
            leave_out(&slash_gap());
        }
        bars().stroke();
        NSGraphicsContext::restoreGraphicsState_class();
        if slashed {
            slash().stroke();
        }
        NSGraphicsContext::restoreGraphicsState_class();
        Bool::YES
    });
    let image =
        NSImage::imageWithSize_flipped_drawingHandler(NSSize::new(SIZE, SIZE), false, &draw);
    image.setTemplate(!red);
    image
}
