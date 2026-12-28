use crate::panel::accent;
use objc2::{DefinedClass, MainThreadOnly, define_class, msg_send, rc::Retained};
use objc2_app_kit::{
    NSColor, NSCompositingOperation, NSRectFillUsingOperation, NSResponder, NSView,
};
use objc2_foundation::{MainThreadMarker, NSObject, NSObjectProtocol, NSPoint, NSRect, NSSize};
use std::cell::RefCell;

const QUIETEST: f32 = -72.0;
const STRIDE: f64 = 3.0;

#[derive(Default)]
pub struct Trace {
    heights: RefCell<Vec<f32>>,
    enhanced: RefCell<Vec<bool>>,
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
    }
);

impl Waveform {
    pub fn new(mtm: MainThreadMarker, frame: NSRect) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(Trace::default());
        unsafe { msg_send![super(this), initWithFrame: frame] }
    }

    fn count(&self) -> usize {
        (self.bounds().size.width / STRIDE).floor().max(1.) as usize
    }

    pub fn show(&self, levels: &[f32]) {
        let count = self.count();
        let heights: Vec<f32> = bars(levels, count)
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
        if *self.ivars().heights.borrow() != heights {
            self.ivars().heights.replace(heights);
            self.setNeedsDisplay(true);
        }
    }

    pub fn mark_played(&self, share: f64) {
        let trace = self.ivars();
        let count = trace.heights.borrow().len();
        let played = (share.clamp(0., 1.) * count as f64).round() as usize;
        let flags: Vec<bool> = (0..count).map(|i| i < played).collect();
        if *trace.enhanced.borrow() != flags {
            trace.enhanced.replace(flags);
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

    fn draw(&self) {
        let bounds = self.bounds();
        let trace = self.ivars();
        let middle = bounds.origin.y + bounds.size.height * 0.5;
        let highlighted = accent().colorWithAlphaComponent(0.8);
        let plain = NSColor::colorWithWhite_alpha(1., 0.63);
        let enhanced = trace.enhanced.borrow();
        for (i, &height) in trace.heights.borrow().iter().enumerate() {
            let color = if enhanced.get(i) == Some(&true) {
                &highlighted
            } else {
                &plain
            };
            color.set();
            let bar = (f64::from(height) * bounds.size.height).max(1.);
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

fn bars(values: &[f32], count: usize) -> Vec<f32> {
    let len = values.len();
    if len == 0 {
        return vec![];
    }
    (0..count)
        .map(|i| {
            let start = i * len / count;
            let end = ((i + 1) * len / count).max(start + 1);
            values[start..end]
                .iter()
                .copied()
                .fold(f32::NEG_INFINITY, f32::max)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bars_keep_the_loudest_window_in_each_span() {
        assert_eq!(bars(&[1., 5., 2., 8., 3., 4.], 3), [5., 8., 4.]);
        assert_eq!(bars(&[1., 2.], 4), [1., 1., 2., 2.]);
        assert!(bars(&[], 4).is_empty());
    }
}
