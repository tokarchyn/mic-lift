use super::reading::{Reading, Tone, minus, signed};
use crate::{
    canvas::{Text, draw_symbol, ink, numbers, rounded},
    panel::{accent, rect},
};
use objc2::{DefinedClass, MainThreadOnly, define_class, msg_send, rc::Retained};
use objc2_app_kit::*;
use objc2_foundation::{
    MainThreadMarker, NSObject, NSObjectProtocol, NSPoint, NSRect, NSString, ns_string,
};
use std::{
    cell::{Cell, RefCell},
    time::{Duration, Instant},
};

pub const NOTCH: f64 = 7.;
pub const HEIGHT: f64 = 64.;
const RADIUS: f64 = 12.;
const GLIDE: Duration = Duration::from_millis(180);
const TEXT_X: f64 = 100.;
pub const TEXT_WIDTH: f64 = 384.;
const LEVELS_X: f64 = 496.;
const LEVELS_END: f64 = 608.;

#[derive(Clone, Debug, PartialEq)]
pub enum Words {
    Reading(Reading),
    Problem(String),
}

struct Slide {
    from: f64,
    to: f64,
    started: Instant,
}

impl Slide {
    fn at(&self, now: Instant) -> f64 {
        let share = now.duration_since(self.started).as_secs_f64() / GLIDE.as_secs_f64();
        self.from + (self.to - self.from) * ease(share)
    }
}

pub fn ease(share: f64) -> f64 {
    1. - (1. - share.clamp(0., 1.)).powi(4)
}

#[derive(Default)]
pub struct State {
    words: RefCell<Option<Words>>,
    live: Cell<bool>,
    slide: RefCell<Option<Slide>>,
    notch: Cell<f64>,
}

define_class!(
    #[unsafe(super(NSView, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "MicLiftBand"]
    #[ivars = State]
    pub struct Band;

    unsafe impl NSObjectProtocol for Band {}

    impl Band {
        #[unsafe(method(isFlipped))]
        fn is_flipped(&self) -> bool {
            true
        }

        #[unsafe(method(drawRect:))]
        fn draw_rect(&self, _: NSRect) {
            self.draw();
        }
    }
);

impl Band {
    pub fn new(mtm: MainThreadMarker, frame: NSRect) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(State::default());
        let band: Retained<Self> = unsafe { msg_send![super(this), initWithFrame: frame] };
        band.setAccessibilityElement(true);
        band.setAccessibilityRole(Some(unsafe { NSAccessibilityStaticTextRole }));
        band.setAccessibilityLabel(Some(ns_string!("What Mic Lift does here")));
        band
    }

    pub fn show(&self, words: Words, live: bool, notch: f64, glides: bool) {
        let state = self.ivars();
        let relabelled = state.live.replace(live) != live;
        if relabelled || state.words.borrow().as_ref() != Some(&words) {
            unsafe { self.setAccessibilityValue(Some(&NSString::from_str(&spoken(&words, live)))) };
            state.words.replace(Some(words));
            self.setNeedsDisplay(true);
        }
        let now = Instant::now();
        if state.notch.replace(notch) != notch {
            let from = state.slide.borrow().as_ref().map(|slide| slide.at(now));
            let moves = glides && self.window().is_some_and(|window| window.isVisible());
            state.slide.replace(Some(Slide {
                from: from.filter(|_| moves).unwrap_or(notch),
                to: notch,
                started: now,
            }));
            self.setNeedsDisplay(true);
        } else if self.is_moving() {
            self.setNeedsDisplay(true);
        }
    }

    pub fn is_moving(&self) -> bool {
        self.ivars()
            .slide
            .borrow()
            .as_ref()
            .is_some_and(|slide| slide.from != slide.to && slide.started.elapsed() <= 2 * GLIDE)
    }

    fn draw(&self) {
        let state = self.ivars();
        let words = state.words.borrow();
        let Some(words) = words.as_ref() else {
            return;
        };
        let tone = match words {
            Words::Reading(reading) => reading.tone,
            Words::Problem(_) => Tone::Trim,
        };
        let (background, strong) = match tone {
            Tone::Idle => (0x3a3a3e, 0xf0f0f2),
            Tone::Lift => (0x1d3040, 0x7cc6ff),
            Tone::Trim => (0x3a2b13, 0xffa62b),
        };
        self.draw_background(&ink(background));
        match words {
            Words::Reading(reading) => draw_reading(reading, &ink(strong), state.live.get()),
            Words::Problem(text) => draw_problem(text, &ink(strong)),
        }
    }

    fn draw_background(&self, color: &NSColor) {
        let width = self.bounds().size.width;
        NSGraphicsContext::saveGraphicsState_class();
        NSBezierPath::clipRect(rect(0., NOTCH, width, HEIGHT));
        color.set();
        rounded(
            rect(0., NOTCH - 2. * RADIUS, width, HEIGHT + 2. * RADIUS),
            RADIUS,
        )
        .fill();
        NSGraphicsContext::restoreGraphicsState_class();
        let slide = self.ivars().slide.borrow();
        if matches!(*self.ivars().words.borrow(), Some(Words::Problem(_))) {
            return;
        }
        let Some(x) = slide.as_ref().map(|slide| slide.at(Instant::now())) else {
            return;
        };
        let arrow = NSBezierPath::bezierPath();
        arrow.moveToPoint(NSPoint::new(x - 8., NOTCH + 0.5));
        arrow.lineToPoint(NSPoint::new(x, 0.));
        arrow.lineToPoint(NSPoint::new(x + 8., NOTCH + 0.5));
        arrow.closePath();
        color.set();
        arrow.fill();
    }
}

const FIRST: f64 = NOTCH + 22.;
const SECOND: f64 = NOTCH + 42.;

fn draw_reading(reading: &Reading, strong: &NSColor, live: bool) {
    let (plain, soft) = (ink(0xf0f0f2), ink(0xc2c2c4));
    let regular = NSFont::systemFontOfSize(13.);
    let heading = |size| NSFont::systemFontOfSize_weight(size, unsafe { NSFontWeightSemibold });
    let gain = format!("{} dB", signed(reading.gain));
    let large = numbers(17., unsafe { NSFontWeightSemibold });
    Text::new(&gain, &large, strong).draw(16., FIRST - 1., 80.);
    let unit = if reading.gain < 0 {
        "turned down"
    } else {
        "added"
    };
    Text::new(unit, &regular, &soft).draw(16., SECOND, 80.);

    let mut x = TEXT_X;
    if reading.tick {
        draw_symbol("checkmark", 11., &accent(), NSPoint::new(x + 6., FIRST));
        x += 19.;
    }
    let name = Text::new(reading.name, &heading(14.), &plain);
    name.draw(x, FIRST, TEXT_WIDTH);
    let place = x + name.width() + 8.;
    let left = TEXT_X + TEXT_WIDTH - place;
    Text::new(&reading.place, &regular, &soft).draw(place, FIRST, left);
    Text::new(&reading.text, &regular, &plain).draw(TEXT_X, SECOND, TEXT_WIDTH);

    let medium = numbers(13., unsafe { NSFontWeightMedium });
    let apps = level_name(live);
    for (name, value, color, middle) in [
        ("Mic", reading.mic, ink(0x85858c), FIRST),
        (apps, reading.apps, accent(), SECOND),
    ] {
        color.set();
        rounded(rect(LEVELS_X, middle - 3.5, 7., 7.), 2.).fill();
        Text::new(name, &regular, &soft).draw(LEVELS_X + 13., middle, 70.);
        Text::new(&minus(value), &medium, &plain).draw_ending(LEVELS_END, middle);
    }
}

fn draw_problem(text: &str, strong: &NSColor) {
    let middle = NOTCH + HEIGHT / 2.;
    draw_symbol(
        "exclamationmark.triangle",
        17.,
        strong,
        NSPoint::new(28., middle),
    );
    let font = NSFont::systemFontOfSize(13.);
    Text::new(text, &font, &ink(0xf0f0f2)).draw(52., middle, LEVELS_END - 52.);
}

fn level_name(live: bool) -> &'static str {
    if live { "Apps hear" } else { "Enhanced" }
}

fn spoken(words: &Words, live: bool) -> String {
    match words {
        Words::Problem(text) => text.clone(),
        Words::Reading(reading) => format!(
            "{}, {}. {} Boost {} dB. Mic {}, {} {} dBFS.",
            reading.name,
            reading.place,
            reading.text,
            signed(reading.gain),
            minus(reading.mic),
            level_name(live).to_lowercase(),
            minus(reading.apps)
        ),
    }
}
