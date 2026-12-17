use crate::{App, dsp::Settings, stream::Levels};
use objc2::{MainThreadOnly, rc::Retained, sel};
use objc2_app_kit::*;
use objc2_foundation::{NSArray, NSPoint, NSRect, NSSize, NSString, NSUserDefaults, ns_string};
use std::cell::Cell;

type Label = Retained<NSTextField>;

const MODE: &str = "Mode";
const BOOST: &str = "Boost";
const FLOOR: &str = "QuietFloor";
const GOAL: &str = "VoiceTarget";
const PEAK: &str = "PeakCeiling";
const LOW_CUT: &str = "LowCut";
const LIMITER: &str = "PeakLimiter";
const SMART: isize = 0;

fn stored(key: &str) -> Option<f64> {
    let defaults = NSUserDefaults::standardUserDefaults();
    let key = NSString::from_str(key);
    defaults.objectForKey(&key).map(|_| defaults.doubleForKey(&key))
}

fn store(key: &str, value: f64) {
    NSUserDefaults::standardUserDefaults().setDouble_forKey(value, &NSString::from_str(key));
}

fn rect(x: f64, y: f64, w: f64, h: f64) -> NSRect {
    NSRect::new(NSPoint::new(x, y), NSSize::new(w, h))
}

fn mint() -> Retained<NSColor> {
    NSColor::colorWithSRGBRed_green_blue_alpha(0.38, 0.87, 0.74, 1.0)
}

struct Meter {
    bar: Retained<NSLevelIndicator>,
    value: Label,
    level: Cell<f32>,
}

impl Meter {
    fn show(&self, peak: f32) {
        let level = peak.max(self.level.get() - 1.6);
        self.level.set(level);
        self.bar
            .setDoubleValue(f64::from((level + 60.0).max(0.0) * 0.9));
        let text = if level < -80.0 {
            "—".into()
        } else {
            format!("{level:.1} dBFS")
        };
        self.value.setStringValue(&NSString::from_str(&text));
    }
}

struct Slider {
    control: Retained<NSSlider>,
    value: Label,
}

impl Slider {
    fn show(&self, db: i8, enabled: bool) {
        self.control.setEnabled(enabled);
        let text = if enabled {
            format!("{db} dBFS")
        } else {
            "—".into()
        };
        self.value.setStringValue(&NSString::from_str(&text));
    }
}

pub struct Panel {
    window: Retained<NSWindow>,
    pub status: Label,
    pub start: Retained<NSButton>,
    pub microphone: Retained<NSPopUpButton>,
    input: Meter,
    output: Meter,
    mode: Retained<NSSegmentedControl>,
    gain_label: Label,
    gain: Slider,
    floor: Slider,
    goal: Slider,
    peak: Slider,
    low_cut: Retained<NSButton>,
    limiter: Retained<NSButton>,
    tip: Label,
    activity: Label,
    limit: Label,
    settings: Cell<Settings>,
}

impl Panel {
    pub fn new(app: &App) -> Self {
        let mtm = app.mtm();
        let style = NSWindowStyleMask::Titled
            | NSWindowStyleMask::Closable
            | NSWindowStyleMask::Miniaturizable;
        // The panel is retained by the delegate and can be reopened from the status item.
        let window = unsafe {
            NSWindow::initWithContentRect_styleMask_backing_defer(
                NSWindow::alloc(mtm),
                rect(0., 0., 568., 700.),
                style,
                NSBackingStoreType::Buffered,
                false,
            )
        };
        unsafe { window.setReleasedWhenClosed(false) };
        window.setTitle(&NSString::from_str(&crate::name()));
        window.setAppearance(
            NSAppearance::appearanceNamed(unsafe { NSAppearanceNameDarkAqua }).as_deref(),
        );
        window.setBackgroundColor(Some(&NSColor::colorWithSRGBRed_green_blue_alpha(
            0.09, 0.10, 0.125, 1.0,
        )));
        let view = window.contentView().unwrap();
        let add = |item: &NSView, frame| {
            item.setFrame(frame);
            view.addSubview(item);
        };
        let label = |text: &str, x, y, w, size: f64, bold| {
            let item = NSTextField::labelWithString(&NSString::from_str(text), mtm);
            if bold {
                item.setFont(Some(&NSFont::systemFontOfSize_weight(size, unsafe {
                    NSFontWeightSemibold
                })));
            } else {
                item.setFont(Some(&NSFont::systemFontOfSize(size)));
                item.setTextColor(Some(&NSColor::secondaryLabelColor()));
            }
            add(&item, rect(x, y, w, size + 8.));
            item
        };
        let readout = |y| {
            let field = label("—", 425., y, 116., 13., true);
            field.setAlignment(NSTextAlignment::Right);
            field.setFont(Some(&NSFont::monospacedDigitSystemFontOfSize_weight(
                13.,
                unsafe { NSFontWeightMedium },
            )));
            field
        };
        let meter = |name: &str, y: f64| {
            label(name, 26., y + 17., 200., 13., true);
            let bar = NSLevelIndicator::initWithFrame(
                NSLevelIndicator::alloc(mtm),
                rect(26., y, 396., 12.),
            );
            bar.setLevelIndicatorStyle(NSLevelIndicatorStyle::DiscreteCapacity);
            bar.setMaxValue(54.);
            bar.setWarningValue(50.);
            bar.setCriticalValue(53.);
            bar.setFillColor(Some(&mint()));
            bar.setWarningFillColor(Some(&NSColor::systemOrangeColor()));
            view.addSubview(&bar);
            Meter {
                bar,
                value: readout(y - 5.),
                level: Cell::new(-120.),
            }
        };
        // All action targets are the long-lived, main-thread app delegate.
        let slider = |name: &str, y, min, max| {
            let control = unsafe {
                NSSlider::sliderWithValue_minValue_maxValue_target_action(
                    min,
                    min,
                    max,
                    Some(app),
                    Some(sel!(adjust:)),
                    mtm,
                )
            };
            control.setContinuous(true);
            control.setTrackFillColor(Some(&mint()));
            control.setAccessibilityLabel(Some(&NSString::from_str(name)));
            add(&control, rect(160., y, 263., 24.));
            Slider {
                control,
                value: readout(y),
            }
        };
        let check = |name: &str, frame| {
            let item = unsafe {
                NSButton::checkboxWithTitle_target_action(
                    &NSString::from_str(name),
                    Some(app),
                    Some(sel!(adjust:)),
                    mtm,
                )
            };
            add(&item, frame);
            item
        };
        for y in [441., 200., 72.] {
            let line = NSBox::initWithFrame(NSBox::alloc(mtm), rect(26., y, 515., 1.));
            line.setBoxType(NSBoxType::Separator);
            view.addSubview(&line);
        }
        label(
            "Wireless GO RX    →    BlackHole 2ch",
            26.,
            650.,
            516.,
            19.,
            true,
        );
        let status = label("", 26., 622., 516., 13., false);
        status.setTextColor(Some(&mint()));
        label("Mac microphone", 26., 579., 131., 14., true);
        let microphone = NSPopUpButton::initWithFrame_pullsDown(
            NSPopUpButton::alloc(mtm),
            rect(157., 577., 387., 26.),
            false,
        );
        microphone.setAccessibilityLabel(Some(ns_string!("Mac microphone")));
        microphone.setToolTip(Some(ns_string!(
            "Sets the default microphone for every app on this Mac."
        )));
        view.addSubview(&microphone);
        let input = meter("Receiver input", 520.);
        let output = meter("Boosted output", 465.);
        label("Voice gain", 26., 395., 230., 17., true);
        let mode = unsafe {
            NSSegmentedControl::segmentedControlWithLabels_trackingMode_target_action(
                &NSArray::from_slice(&[ns_string!("Smart"), ns_string!("Manual")]),
                NSSegmentSwitchTracking::SelectOne,
                Some(app),
                Some(sel!(adjust:)),
                mtm,
            )
        };
        add(&mode, rect(343., 394., 201., 30.));
        let gain_label = label("Max boost", 26., 353., 131., 14., true);
        let gain = slider("Boost in decibels", 353., 0., 60.);
        gain.value.setTextColor(Some(&mint()));
        label("Quiet floor", 26., 315., 131., 14., false);
        let floor = slider("Quiet floor in dBFS", 315., -90., -30.);
        floor.control.setToolTip(Some(ns_string!(
            "Set just above the room level during a pause. Below this level, boost fades to zero."
        )));
        label("Voice target", 26., 277., 131., 14., false);
        let goal = slider("Voice target in dBFS", 277., -30., -12.);
        goal.control.setToolTip(Some(ns_string!(
            "Smart gain backs off as the average signal approaches this level."
        )));
        let tip = label("", 26., 243., 518., 13., false);
        let activity = label("", 26., 219., 518., 13., false);
        activity.setTextColor(Some(&mint()));
        label("Filter & peaks", 26., 157., 230., 17., true);
        let low_cut = check("75 Hz low cut", rect(417., 158., 130., 24.));
        low_cut.setToolTip(Some(ns_string!(
            "Reduces low rumble. Leave off if your transmitter already filters bass."
        )));
        let limiter = check("Peak limiter", rect(24., 119., 139., 24.));
        let peak = slider("Peak ceiling in dBFS", 119., -12., -1.);
        let limit = label("", 26., 87., 518., 13., false);
        let start = unsafe {
            NSButton::buttonWithTitle_target_action(
                ns_string!("Start"),
                Some(app),
                Some(sel!(toggle:)),
                mtm,
            )
        };
        start.setBezelStyle(NSBezelStyle::Push);
        start.setControlSize(NSControlSize::Large);
        start.setBezelColor(Some(&NSColor::colorWithSRGBRed_green_blue_alpha(
            0.06, 0.49, 0.42, 1.0,
        )));
        add(&start, rect(22., 16., 146., 40.));
        label(
            "Local audio only. Nothing is recorded.",
            181.,
            24.,
            275.,
            13.,
            false,
        );
        let reset = unsafe {
            NSButton::buttonWithTitle_target_action(
                ns_string!("Reset"),
                Some(app),
                Some(sel!(reset:)),
                mtm,
            )
        };
        add(&reset, rect(459., 19., 88., 32.));
        window.center();
        let panel = Self {
            window,
            status,
            start,
            microphone,
            input,
            output,
            mode,
            gain_label,
            gain,
            floor,
            goal,
            peak,
            low_cut,
            limiter,
            tip,
            activity,
            limit,
            settings: Cell::default(),
        };
        panel.restore();
        panel.clear();
        panel
    }

    pub fn show(&self) {
        NSApplication::sharedApplication(self.window.mtm()).activate();
        self.window.makeKeyAndOrderFront(None);
    }

    pub fn reset(&self) {
        self.show_controls(|_| None);
    }

    fn restore(&self) {
        self.show_controls(stored);
    }

    fn show_controls(&self, saved: impl Fn(&str) -> Option<f64>) {
        let s = Settings::default();
        let value = |key, default: f64| saved(key).unwrap_or(default);
        let mode = value(MODE, SMART as f64) as isize;
        self.settings.set(Settings { smart: mode == SMART, ..self.settings() });
        self.mode.setSelectedSegment(mode);
        self.gain.control.setDoubleValue(value(BOOST, s.boost().into()));
        self.floor.control.setDoubleValue(value(FLOOR, s.floor.into()));
        self.goal.control.setDoubleValue(value(GOAL, s.goal.into()));
        self.peak.control.setDoubleValue(value(PEAK, s.peak.into()));
        self.low_cut.setState(value(LOW_CUT, 0.) as isize);
        self.limiter.setState(value(LIMITER, 1.) as isize);
        self.adjust();
    }

    fn save(&self) {
        store(MODE, self.mode.selectedSegment() as f64);
        store(BOOST, self.gain.control.doubleValue());
        store(FLOOR, self.floor.control.doubleValue());
        store(GOAL, self.goal.control.doubleValue());
        store(PEAK, self.peak.control.doubleValue());
        store(LOW_CUT, self.low_cut.state() as f64);
        store(LIMITER, self.limiter.state() as f64);
    }

    pub fn settings(&self) -> Settings {
        self.settings.get()
    }

    pub fn adjust(&self) {
        let mut s = self.settings();
        s.boost_tenths = (self.gain.control.doubleValue() * 10.).round() as u16;
        let old_boost = s.boost_tenths;
        s.switch_mode(self.mode.selectedSegment() == SMART);
        if old_boost != s.boost_tenths {
            self.gain.control.setDoubleValue(s.boost().into());
        }
        s.low_cut = self.low_cut.state() == 1;
        s.floor = self.floor.control.doubleValue().round() as i8;
        s.goal = self.goal.control.doubleValue().round() as i8;
        s.peak = if self.limiter.state() == 1 {
            self.peak.control.doubleValue().round() as i8
        } else {
            0
        };
        self.settings.set(s);
        self.gain_label.setStringValue(if s.smart {
            ns_string!("Max boost")
        } else {
            ns_string!("Fixed boost")
        });
        self.gain
            .value
            .setStringValue(&NSString::from_str(&format!("+{:.1} dB", s.boost())));
        self.floor.show(s.floor, s.smart);
        self.goal.show(s.goal, s.smart);
        self.peak.control.setEnabled(s.peak < 0);
        self.peak
            .value
            .setStringValue(&NSString::from_str(&format!("{} dBFS", s.peak)));
        let high = !s.smart && s.boost() > 24.0;
        self.tip.setStringValue(if s.smart {
            ns_string!("Set the floor just above room noise. Loud voices get less boost.")
        } else if high {
            ns_string!("High fixed gain also amplifies room noise and may cause heavy limiting.")
        } else {
            ns_string!("Fixed gain boosts quiet sounds and loud voices equally.")
        });
        let color = if high {
            NSColor::systemOrangeColor()
        } else {
            NSColor::secondaryLabelColor()
        };
        self.tip.setTextColor(Some(&color));
        self.save();
    }

    pub fn clear(&self) {
        for meter in [&self.input, &self.output] {
            meter.level.set(-120.);
            meter.show(-120.);
        }
        self.activity.setStringValue(ns_string!(
            "Choose BlackHole 2ch as the microphone in your app."
        ));
        self.limit.setStringValue(if self.settings().peak < 0 {
            ns_string!("Limits sudden peaks. Keep Mac output on speakers or headphones.")
        } else {
            ns_string!("Only the 0 dBFS overload guard is active.")
        });
    }

    pub fn update(&self, levels: Levels) {
        if !self.window.isVisible() || self.window.isMiniaturized() {
            return;
        }
        self.input.show(levels.input);
        self.output.show(levels.output);
        let rms = if levels.rms < -95. {
            "< −95".into()
        } else {
            format!("{:.0}", levels.rms)
        };
        self.activity.setStringValue(&NSString::from_str(&format!(
            "Input RMS  {rms} dBFS     ·     Applied boost  +{:.1} dB",
            levels.boost
        )));
        let kind = if self.settings().peak < 0 {
            "Peak limiter"
        } else {
            "0 dBFS overload guard"
        };
        self.limit.setStringValue(&NSString::from_str(&format!(
            "{kind}   ·   {:.1} dB reduction",
            levels.reduction
        )));
    }
}
