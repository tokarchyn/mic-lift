use super::RATE;
use crate::{
    dsp::{LOOK, Processor, Settings, db, follow_power},
    panel::{accent, rect, secondary},
    tune::{self, WINDOW_SECONDS},
};
use objc2::{
    DefinedClass, MainThreadOnly, define_class, msg_send, rc::Retained, runtime::AnyObject, sel,
};
use objc2_app_kit::*;
use objc2_foundation::{
    MainThreadMarker, NSDictionary, NSObject, NSObjectProtocol, NSPoint, NSRect, NSString,
    ns_string,
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

const MS: usize = RATE as usize / 1000;
const LEFT: f64 = 38.;
const RIGHT: f64 = 12.;
pub const DETAIL: usize = 250;

#[derive(Clone, Copy, Default)]
pub struct Point {
    input: f32,
    held: f32,
    output: f32,
    wanted: f32,
    applied: f32,
    reduction: f32,
}

impl Point {
    fn explanation(self, s: Settings) -> &'static str {
        if self.reduction >= 0.1 {
            "The limiter is turning the output down to keep peaks under the ceiling."
        } else if !s.smart {
            "Manual applies the same boost to speech and room noise."
        } else if self.input <= s.floor as f32 {
            if self.applied >= 0.1 {
                "The voice fell below the boost threshold. The remaining gain is fading out."
            } else {
                "The input is below the boost threshold, so Smart adds no gain."
            }
        } else if self.held > self.input + 1.
            && self.held > s.goal as f32 - s.boost()
            && (self.wanted - (s.goal as f32 - self.held).max(0.)).abs() < 0.05
        {
            "A louder sound is still holding the boost down. Watch the dashed held level fall."
        } else if self.wanted > 0. && self.input < s.floor as f32 + 12. {
            "The input is near the boost threshold. Smart adds only part of the available gain."
        } else if self.applied > self.wanted + 0.2 {
            "The applied gain is falling toward the lower boost shown by the dashed line."
        } else if self.applied + 0.2 < self.wanted {
            "The applied gain is rising toward the desired boost."
        } else if self.applied >= s.boost() - 0.05 {
            "The boost has reached the maximum you set."
        } else {
            "Smart leaves room for louder sounds by keeping the boost below your maximum."
        }
    }
}

#[derive(Default)]
pub struct Analysis {
    pub levels: Vec<f32>,
    pub limiting: Vec<f32>,
    pub points: Rc<[Point]>,
}

impl Analysis {
    pub fn explanation(&self, position: usize, settings: Settings) -> &'static str {
        self.points[(position / MS).min(self.points.len() - 1)].explanation(settings)
    }

    pub fn new(clip: &[f32], settings: Settings) -> Self {
        let mut dsp = Processor::new(RATE, settings);
        let mut points = vec![Point::default(); clip.len().div_ceil(MS)];
        let mut output = Vec::with_capacity(clip.len());
        let mut power = 0.;
        // Sample both envelopes on the same timeline. The limiter returns
        // earlier audio, so assign its output and reduction to that earlier time.
        for (i, &x) in clip.iter().chain([0.; LOOK].iter()).enumerate() {
            let y = dsp.process(x);
            if i < clip.len() && i % MS == 0 {
                let p = &mut points[i / MS];
                p.input = dsp.rms_db;
                p.held = dsp.remembered_db();
                p.wanted = dsp.desired_db();
                p.applied = dsp.applied_db;
            }
            if let Some(j) = i.checked_sub(LOOK) {
                output.push(y);
                power = follow_power(power, y);
                let p = &mut points[j / MS];
                if j % MS == 0 {
                    p.output = db(power.sqrt());
                }
                if j % MS == MS - 1 || j + 1 == clip.len() {
                    p.reduction = db(1. - dsp.peaks.reduction).abs();
                    dsp.peaks.reduction = 0.;
                }
            } else {
                dsp.peaks.reduction = 0.;
            }
        }
        let window = (RATE * WINDOW_SECONDS) as usize;
        let levels = tune::windows(&output, window);
        let limiting = points
            .chunks(window / MS)
            .map(|w| w.iter().map(|p| p.reduction).fold(0., f32::max))
            .collect();
        Self {
            levels,
            limiting,
            points: points.into(),
        }
    }
}

// Keep a selected detail still while scrubbing. During playback the time
// under the playhead advances at audio speed without jumping back to center.
fn detail_start(left: usize, cursor: usize, full: usize, follow: bool) -> usize {
    let end = full.saturating_sub(DETAIL);
    if cursor < left || cursor > left + DETAIL || left > end {
        return cursor.saturating_sub(DETAIL / 2).min(end);
    }
    if follow {
        left.max(cursor.saturating_sub(DETAIL * 3 / 5)).min(end)
    } else {
        left
    }
}

#[derive(Default)]
pub struct Plot {
    points: RefCell<Rc<[Point]>>,
    cursor: Cell<usize>,
    left: Cell<usize>,
    zoom: Cell<bool>,
    focused: Cell<bool>,
    released: Cell<bool>,
    selected: Cell<usize>,
}

define_class!(
    #[unsafe(super(NSView, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "MicLiftGainGraph"]
    #[ivars = Plot]
    pub struct Graph;

    unsafe impl NSObjectProtocol for Graph {}

    impl Graph {
        #[unsafe(method(drawRect:))]
        fn draw_rect(&self, _: NSRect) { self.draw(); }

        #[unsafe(method(mouseDownCanMoveWindow))]
        fn mouse_down_can_move_window(&self) -> bool { false }

        #[unsafe(method(acceptsFirstResponder))]
        fn accepts_first_responder(&self) -> bool { true }

        #[unsafe(method(resetCursorRects))]
        fn reset_cursor_rects(&self) {
            self.addCursorRect_cursor(self.bounds(), &NSCursor::crosshairCursor());
        }

        #[unsafe(method(becomeFirstResponder))]
        fn become_first_responder(&self) -> bool {
            self.ivars().focused.set(true);
            self.setNeedsDisplay(true);
            true
        }

        #[unsafe(method(resignFirstResponder))]
        fn resign_first_responder(&self) -> bool {
            self.ivars().focused.set(false);
            self.setNeedsDisplay(true);
            true
        }

        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, event: &NSEvent) {
            if let Some(window) = self.window() {
                window.makeFirstResponder(Some(self));
            }
            self.scrub(event, false);
        }

        #[unsafe(method(mouseDragged:))]
        fn mouse_dragged(&self, event: &NSEvent) { self.scrub(event, false); }

        #[unsafe(method(mouseUp:))]
        fn mouse_up(&self, event: &NSEvent) { self.scrub(event, true); }

        #[unsafe(method(keyDown:))]
        fn key_down(&self, event: &NSEvent) {
            let ms = self.ivars().cursor.get();
            match event.keyCode() {
                123 => self.seek(ms.saturating_sub(1), true),
                124 => self.seek(ms + 1, true),
                49 => unsafe { NSApplication::sharedApplication(self.mtm())
                    .sendAction_to_from(sel!(hearPlay:), None, Some(self)); },
                _ => unsafe { let _: () = msg_send![super(self), keyDown: event]; },
            }
        }
    }
);

impl Graph {
    pub fn new(mtm: MainThreadMarker, frame: NSRect) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(Plot::default());
        let graph: Retained<Self> = unsafe { msg_send![super(this), initWithFrame: frame] };
        graph.setAccessibilityElement(true);
        graph.setAccessibilityRole(Some(unsafe { NSAccessibilityGroupRole }));
        graph.setAccessibilityLabel(Some(ns_string!("Voice level and gain at the playhead")));
        let help = ns_string!(
            "Click or drag to seek. Use the left and right arrows to step 1 ms and Space to play or pause."
        );
        graph.setAccessibilityHelp(Some(help));
        graph.setToolTip(Some(help));
        graph
    }

    pub fn selection(&self) -> (usize, bool) {
        (
            self.ivars().selected.get() * MS,
            self.ivars().released.get(),
        )
    }

    fn seek(&self, ms: usize, released: bool) {
        let n = self.ivars().points.borrow().len();
        if n == 0 {
            return;
        }
        self.ivars().selected.set(ms.min(n - 1));
        self.ivars().released.set(released);
        unsafe {
            NSApplication::sharedApplication(self.mtm()).sendAction_to_from(
                sel!(hearSeek:),
                None,
                Some(self),
            );
        }
    }

    fn scrub(&self, event: &NSEvent, released: bool) {
        let x = self.convertPoint_fromView(event.locationInWindow(), None).x;
        let fraction = ((x - LEFT) / (self.bounds().size.width - LEFT - RIGHT)).clamp(0., 1.);
        let offset = (fraction * self.span() as f64).round() as usize;
        self.seek(self.ivars().left.get() + offset, released);
    }

    fn span(&self) -> usize {
        let p = self.ivars();
        let full = p.points.borrow().len().saturating_sub(1);
        if p.zoom.get() { full.min(DETAIL) } else { full }
    }

    pub fn clear(&self) {
        let p = self.ivars();
        if !p.points.borrow().is_empty() {
            p.points.take();
            p.zoom.set(false);
            p.left.set(0);
            self.setAccessibilityValueDescription(None);
        }
    }

    pub fn show(&self, points: &Rc<[Point]>, position: usize, zoom: bool, playing: bool) {
        let p = self.ivars();
        let changed = !Rc::ptr_eq(&p.points.borrow(), points);
        if changed {
            p.points.replace(points.clone());
        }
        let full = points.len().saturating_sub(1);
        let cursor = (position / MS).min(full);
        let resized = p.zoom.replace(zoom) != zoom;
        let left = if !zoom {
            0
        } else if resized {
            cursor
                .saturating_sub(DETAIL / 2)
                .min(full.saturating_sub(DETAIL))
        } else {
            let follow =
                playing && !NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion();
            detail_start(p.left.get(), cursor, full, follow)
        };
        let moved = p.left.replace(left) != left;
        if p.cursor.replace(cursor) != cursor || changed || resized || moved {
            let now = points[cursor];
            self.setAccessibilityValueDescription(Some(&NSString::from_str(&format!(
                "{cursor} ms. Input {:.1}, held level {:.1}, output {:.1} dBFS. Applied {:.1}, desired {:.1}, limiter cut {:.1} dB.",
                now.input, now.held, now.output, now.applied, now.wanted, now.reduction
            ))));
            self.setNeedsDisplay(true);
        }
    }

    fn draw(&self) {
        let p = self.ivars();
        let points = p.points.borrow();
        let Some(now) = points.get(p.cursor.get()) else {
            return;
        };
        let size = self.bounds().size;
        let left = p.left.get();
        let span = self.span();
        let data = &points[left..=left + span];
        let width = size.width - LEFT - RIGHT;
        let x = |i: usize| LEFT + i as f64 * width / span.max(1) as f64;
        let half = (size.height - 20.) / 2.;
        let height = half - 32.;
        let tick =
            NSFont::monospacedDigitSystemFontOfSize_weight(11., unsafe { NSFontWeightRegular });
        let label =
            &NSFont::monospacedDigitSystemFontOfSize_weight(12., unsafe { NSFontWeightMedium });
        let heading = NSFont::systemFontOfSize_weight(13., unsafe { NSFontWeightSemibold });
        let text = |s: &str, x, y, color: &NSColor, font: &NSFont| {
            let attrs: Retained<NSDictionary<NSString, AnyObject>> = unsafe {
                NSDictionary::from_slices(
                    &[NSFontAttributeName, NSForegroundColorAttributeName],
                    &[font as &AnyObject, color as &AnyObject],
                )
            };
            unsafe {
                NSString::from_str(s).drawAtPoint_withAttributes(NSPoint::new(x, y), Some(&attrs))
            };
        };
        let grid = NSColor::colorWithWhite_alpha(1., 0.12);
        let muted = &secondary();
        let row = |base: f64, low: f32, high: f32, unit: &str| {
            let y =
                move |db: f32| base + height * f64::from(((db - low) / (high - low)).clamp(0., 1.));
            let top = base + height + 7.;
            text(unit, 0., top, &NSColor::labelColor(), &heading);
            for v in [low, (low + high) / 2., high] {
                grid.set();
                NSBezierPath::strokeLineFromPoint_toPoint(
                    NSPoint::new(LEFT, y(v)),
                    NSPoint::new(LEFT + width, y(v)),
                );
                text(&format!("{v:.0}"), 4., y(v) - 7., muted, &tick);
            }
            for i in 0..=4 {
                let at = span * i / 4;
                grid.set();
                NSBezierPath::strokeLineFromPoint_toPoint(
                    NSPoint::new(x(at), base),
                    NSPoint::new(x(at), base + height),
                );
            }
            move |column: usize,
                  name: &str,
                  value: fn(&Point) -> f32,
                  color: Retained<NSColor>,
                  dashed: bool| {
                let start = 136. + column as f64 * 164.;
                text(name, start + 24., top, muted, label);
                text(
                    &format!("{:.1}", value(now)),
                    start + 104.,
                    top,
                    &color,
                    label,
                );
                let path = NSBezierPath::bezierPath();
                path.setLineWidth(if dashed { 1.4 } else { 1.8 });
                if dashed {
                    let dash = [4., 3.];
                    unsafe { path.setLineDash_count_phase(dash.as_ptr(), 2, 0.) };
                }
                path.moveToPoint(NSPoint::new(start, top + 8.));
                path.lineToPoint(NSPoint::new(start + 17., top + 8.));
                // Keep narrow peaks visible even in the full 15-second view.
                let stride = data.len().div_ceil(width as usize);
                path.moveToPoint(NSPoint::new(LEFT, y(value(&data[0]))));
                for (i, chunk) in data.chunks(stride).enumerate() {
                    let mut lo = 0;
                    let mut hi = 0;
                    for j in 1..chunk.len() {
                        if value(&chunk[j]) < value(&chunk[lo]) {
                            lo = j;
                        }
                        if value(&chunk[j]) > value(&chunk[hi]) {
                            hi = j;
                        }
                    }
                    let line = |j: usize| {
                        path.lineToPoint(NSPoint::new(x(i * stride + j), y(value(&chunk[j]))))
                    };
                    line(lo.min(hi));
                    if lo != hi {
                        line(lo.max(hi));
                    }
                }
                path.lineToPoint(NSPoint::new(x(span), y(value(&data[span]))));
                color.set();
                path.stroke();
                let dot = rect(x(p.cursor.get() - left) - 3., y(value(now)) - 3., 6., 6.);
                NSBezierPath::bezierPathWithOvalInRect(dot).fill();
            }
        };
        let voice = row(20. + half, -90., 0., "Voice level (dBFS)");
        voice(0, "Input", |p| p.input, secondary(), false);
        voice(
            1,
            "Held level",
            |p| p.held,
            NSColor::colorWithSRGBRed_green_blue_alpha(0.82, 0.65, 1., 1.),
            true,
        );
        voice(2, "Output", |p| p.output, NSColor::systemMintColor(), false);
        let max = points
            .iter()
            .map(|p| p.applied.max(p.wanted).max(p.reduction))
            .fold(12., f32::max);
        let gain = row(20., 0., (max / 6.).ceil() * 6., "Gain (dB)");
        gain(0, "Applied", |p| p.applied, accent(), false);
        gain(
            1,
            "Desired",
            |p| p.wanted,
            NSColor::systemYellowColor(),
            true,
        );
        gain(
            2,
            "Limiter cut",
            |p| p.reduction,
            NSColor::systemOrangeColor(),
            false,
        );
        for i in 0..=4 {
            let at = span * i / 4;
            let seconds = (left + at) as f64 / 1000.;
            text(
                &format!("{seconds:.3} s"),
                (x(at) - 21.).min(size.width - 49.),
                0.,
                muted,
                &tick,
            );
        }
        if p.focused.get() {
            accent().set();
            let marker = NSBezierPath::bezierPath();
            let at = x(p.cursor.get() - left);
            let top = 20. + half + height + 4.;
            marker.moveToPoint(NSPoint::new(at - 5., top));
            marker.lineToPoint(NSPoint::new(at + 5., top));
            marker.lineToPoint(NSPoint::new(at, top - 7.));
            marker.closePath();
            marker.fill();
        }
        NSColor::colorWithWhite_alpha(1., 0.8).set();
        let playhead = x(p.cursor.get() - left);
        for base in [20., 20. + half] {
            NSBezierPath::strokeLineFromPoint_toPoint(
                NSPoint::new(playhead, base - 3.),
                NSPoint::new(playhead, base + height + 3.),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zoom_follows_playback_but_holds_still_for_scrubbing_and_reduced_motion() {
        assert_eq!(detail_start(0, 192, 1000, false), 0);
        assert_eq!(detail_start(0, 192, 1000, true), 42);
        assert_eq!(detail_start(42, 209, 1000, true), 59);
        assert_eq!(detail_start(42, 43, 1000, false), 42);
        assert_eq!(detail_start(42, 41, 1000, false), 0);
        assert_eq!(detail_start(700, 950, 1000, true), 750);
        assert_eq!(detail_start(0, 999, 1000, false), 750);
        assert_eq!(detail_start(750, 0, 100, true), 0);
    }

    #[test]
    fn memory_holds_a_loud_word_and_gain_follows_the_desired_level() {
        let mut clip = vec![0.01; MS * 500];
        clip[100 * MS..200 * MS].fill(0.1);
        clip[350 * MS..].fill(0.);
        let analysis = Analysis::new(&clip, Settings::default());
        let points = &analysis.points;
        assert_eq!(points.len(), 500);
        assert!(points[5].applied < points[5].wanted);
        assert!(points[103].applied > points[103].wanted);
        let soft = points[300];
        assert!((soft.input + 40.).abs() < 0.1);
        assert!((soft.held + 25.4).abs() < 0.1);
        assert!((soft.wanted - 7.4).abs() < 0.1);
        assert!(soft.applied < soft.wanted);
        let hint = |ms| analysis.explanation(ms * MS, Settings::default());
        assert!(hint(300).contains("louder sound"));
        assert!(hint(400).contains("fading out"));
        assert!(hint(90).contains("maximum"));
        assert_eq!(points[400].wanted, 0.);
        assert!(points[400].applied > 1.);
    }

    #[test]
    fn graph_aligns_limiter_lookahead_and_keeps_the_last_partial_window() {
        let mut clip = vec![0.; MS * 100 + 1];
        clip[MS * 100] = 1.;
        let settings = Settings {
            smart: false,
            boost_tenths: 100,
            peak: -2,
            ..Settings::default()
        };
        let analysis = Analysis::new(&clip, settings);
        assert_eq!(analysis.points.len(), 101);
        assert!(
            analysis
                .explanation(clip.len(), settings)
                .contains("limiter")
        );
        assert!(analysis.explanation(0, settings).contains("Manual"));
        assert_eq!(analysis.levels.len(), 3);
        assert_eq!(analysis.limiting.len(), 3);
        assert!((analysis.levels[2] + 2.).abs() < 0.01);
        assert_eq!(analysis.points[95].reduction, 0.);
        assert!((analysis.points[96].reduction - 12.).abs() < 0.01);
        assert!((analysis.points[100].reduction - 12.).abs() < 0.01);
        assert!(analysis.points[100].output > -30.);
        let original = Analysis::new(&clip, Settings::UNTOUCHED);
        assert_eq!(original.points[100].applied, 0.);
        assert_eq!(original.points[100].input, original.points[100].output);
        assert_eq!(original.levels[2], 0.);
    }
}
