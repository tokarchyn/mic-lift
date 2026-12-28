use crate::{panel::accent, tune};
use objc2::{
    DefinedClass, MainThreadOnly, define_class, msg_send, rc::Retained, runtime::AnyObject, sel,
};
use objc2_app_kit::{
    NSApplication, NSColor, NSCompositingOperation, NSRectFillUsingOperation, NSResponder, NSView,
};
use objc2_foundation::{MainThreadMarker, NSObject, NSObjectProtocol, NSPoint, NSRect, NSSize};
use std::cell::{Cell, RefCell};

const QUIETEST: f32 = -72.0;
const AUDIBLE_LIMITING: f32 = 1.0;
const STRIDE: f64 = 3.0;

#[derive(Default)]
pub struct Trace {
    heights: RefCell<Vec<f32>>,
    limited: RefCell<Vec<bool>>,
    enhanced: RefCell<Vec<bool>>,
    played: Cell<Option<usize>>,
    selected: Cell<bool>,
    index: Cell<usize>,
    clicked: Cell<f64>,
    overview: Cell<bool>,
    released: Cell<bool>,
}

define_class!(
    #[unsafe(super(NSView, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "MicLiftWaveform"]
    #[ivars = Trace]
    pub struct Waveform;

    unsafe impl NSObjectProtocol for Waveform {}

    impl Waveform {
        #[unsafe(method(drawRect:))]
        fn draw_rect(&self, _: NSRect) {
            self.draw();
        }

        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, _: &AnyObject) {
            self.scrub(false);
        }

        #[unsafe(method(mouseDragged:))]
        fn mouse_dragged(&self, _: &AnyObject) {
            self.scrub(false);
        }

        #[unsafe(method(mouseUp:))]
        fn mouse_up(&self, _: &AnyObject) {
            if self.ivars().overview.get() {
                self.scrub(true);
            }
        }

        #[unsafe(method(mouseDownCanMoveWindow))]
        fn mouse_down_can_move_window(&self) -> bool {
            false
        }

        #[unsafe(method(acceptsFirstMouse:))]
        fn accepts_first_mouse(&self, _: Option<&AnyObject>) -> bool {
            true
        }
    }
);

impl Waveform {
    pub fn new(mtm: MainThreadMarker, frame: NSRect, index: usize) -> Retained<Self> {
        let trace = Trace {
            index: Cell::new(index),
            ..Trace::default()
        };
        let this = Self::alloc(mtm).set_ivars(trace);
        unsafe { msg_send![super(this), initWithFrame: frame] }
    }

    pub fn index(&self) -> usize {
        self.ivars().index.get()
    }

    pub fn clicked(&self) -> f64 {
        self.ivars().clicked.get()
    }

    pub fn set_overview(&self, enabled: bool) {
        self.ivars().overview.set(enabled);
    }

    pub fn released(&self) -> bool {
        self.ivars().released.get()
    }

    fn scrub(&self, released: bool) {
        let action = if self.ivars().overview.get() {
            sel!(hearOverview:)
        } else if self.index() != usize::MAX {
            sel!(setupSeek:)
        } else {
            return;
        };
        self.ivars().released.set(released);
        let Some(window) = self.window() else {
            return;
        };
        let point = self.convertPoint_fromView(window.mouseLocationOutsideOfEventStream(), None);
        let bounds = self.bounds();
        let fraction = (point.x - bounds.origin.x) / bounds.size.width.max(1.);
        self.ivars().clicked.set(fraction.clamp(0., 1.));
        unsafe {
            NSApplication::sharedApplication(self.mtm()).sendAction_to_from(
                action,
                None,
                Some(self),
            )
        };
    }

    fn count(&self) -> usize {
        (self.bounds().size.width / STRIDE).floor().max(1.) as usize
    }

    pub fn show(&self, levels: &[f32], limiting: &[f32], selected: bool) {
        let count = self.count();
        let heights: Vec<f32> = tune::bars(levels, count)
            .into_iter()
            .enumerate()
            .map(|(i, peak)| {
                let start = i * levels.len() / count;
                let end = ((i + 1) * levels.len() / count).max(start + 1);
                let mean = levels[start..end].iter().sum::<f32>() / (end - start) as f32;
                let db = 0.4 * peak + 0.6 * mean;
                ((db - QUIETEST) / -QUIETEST).clamp(0., 1.).powf(1.55)
            })
            .collect();
        let limited: Vec<bool> = tune::bars(limiting, count)
            .into_iter()
            .map(|db| db >= AUDIBLE_LIMITING)
            .collect();
        let trace = self.ivars();
        if *trace.heights.borrow() != heights
            || *trace.limited.borrow() != limited
            || trace.selected.get() != selected
        {
            trace.heights.replace(heights);
            trace.limited.replace(limited);
            trace.selected.set(selected);
            self.setNeedsDisplay(true);
        }
    }

    // Home reads one peak per meter tick. Keep only the visible history,
    // without copying audio samples or doing work in the audio callback.
    pub fn push_peak(&self, db: f32, enhanced: bool) {
        let trace = self.ivars();
        let count = self.count();
        let mut heights = trace.heights.borrow_mut();
        let mut flags = trace.enhanced.borrow_mut();
        heights.resize(count, 0.);
        flags.resize(count, false);
        heights.rotate_left(1);
        flags.rotate_left(1);
        *heights.last_mut().unwrap() = ((db + 60.) / 60.).clamp(0., 1.).powf(1.55);
        *flags.last_mut().unwrap() = enhanced;
        self.setNeedsDisplay(true);
    }

    pub fn clear_peaks(&self) {
        self.ivars().heights.borrow_mut().clear();
        self.ivars().enhanced.borrow_mut().clear();
        self.push_peak(-120., false);
    }

    pub fn play(&self, progress: Option<f64>) {
        let played = progress.map(|p| {
            let count = self.count();
            let index = (p.clamp(0., 1.) * count as f64).round() as usize;
            if self.ivars().overview.get() {
                index.min(count - 1)
            } else {
                index
            }
        });
        if self.ivars().played.replace(played) != played {
            self.setNeedsDisplay(true);
        }
    }

    fn draw(&self) {
        let bounds = self.bounds();
        let trace = self.ivars();
        let played = trace.played.get();
        let middle = bounds.origin.y + bounds.size.height * 0.5;
        let (limited_color, played_color) = (NSColor::systemOrangeColor(), accent());
        let highlighted = accent().colorWithAlphaComponent(0.8);
        let plain = NSColor::colorWithWhite_alpha(1., 0.63);
        let playhead = NSColor::whiteColor();
        let limited = trace.limited.borrow();
        let enhanced = trace.enhanced.borrow();
        let flagged = |flags: &[bool], i| flags.get(i).copied().unwrap_or(false);
        for (i, &height) in trace.heights.borrow().iter().enumerate() {
            let color = if played == Some(i) {
                &playhead
            } else if flagged(&limited, i) {
                &limited_color
            } else if played.is_some_and(|p| i < p) {
                &played_color
            } else if trace.selected.get() || flagged(&enhanced, i) {
                &highlighted
            } else {
                &plain
            };
            color.set();
            let bar = if played == Some(i) {
                bounds.size.height
            } else {
                (f64::from(height) * bounds.size.height).max(1.)
            };
            NSRectFillUsingOperation(
                NSRect::new(
                    NSPoint::new(bounds.origin.x + i as f64 * STRIDE, middle - bar * 0.5),
                    NSSize::new(STRIDE - 1., bar),
                ),
                NSCompositingOperation::SourceOver,
            );
        }
    }
}
