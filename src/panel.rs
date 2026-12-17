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
    defaults
        .objectForKey(&key)
        .map(|_| defaults.doubleForKey(&key))
}

fn store(key: &str, value: f64) {
    NSUserDefaults::standardUserDefaults().setDouble_forKey(value, &NSString::from_str(key));
}

fn rect(x: f64, y: f64, w: f64, h: f64) -> NSRect {
    NSRect::new(NSPoint::new(x, y), NSSize::new(w, h))
}

const WIDTH: f64 = 504.;
const HEIGHT: f64 = 541.;

fn accent() -> Retained<NSColor> {
    NSColor::colorWithSRGBRed_green_blue_alpha(1., 0.38, 0.345, 1.)
}

fn secondary() -> Retained<NSColor> {
    NSColor::colorWithWhite_alpha(0.76, 1.)
}

struct Meter {
    name: Label,
    bar: Retained<NSLevelIndicator>,
    value: Label,
    level: Cell<f32>,
}

impl Meter {
    fn show(&self, peak: f32) {
        let level = peak.max(self.level.get() - 1.6);
        self.level.set(level);
        self.bar
            .setDoubleValue(f64::from((level + 60.0).max(0.0) * 0.6));
        let text = if level < -80.0 {
            "—".into()
        } else {
            format!("{level:.1} dBFS")
        };
        self.value.setStringValue(&NSString::from_str(&text));
    }
}

struct Slider {
    label: Label,
    control: Retained<NSSlider>,
    value: Label,
}

impl Slider {
    fn show(&self, db: i8, enabled: bool) {
        self.control.setEnabled(enabled);
        let opacity = if enabled { 1. } else { 0.45 };
        self.control.setAlphaValue(opacity);
        self.label.setAlphaValue(opacity);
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
    status: Label,
    start: Retained<NSButton>,
    pub source: Retained<NSPopUpButton>,
    pub microphone: Retained<NSPopUpButton>,
    input: Meter,
    output: Meter,
    mode: Retained<NSSegmentedControl>,
    gain: Slider,
    floor: Slider,
    goal: Slider,
    peak: Slider,
    low_cut: Retained<NSSwitch>,
    limiter: Retained<NSSwitch>,
    activity: Label,
    settings: Cell<Settings>,
}

impl Panel {
    pub fn new(app: &App) -> Self {
        let mtm = app.mtm();
        let style = NSWindowStyleMask::Titled
            | NSWindowStyleMask::Closable
            | NSWindowStyleMask::Miniaturizable
            | NSWindowStyleMask::FullSizeContentView;
        let bounds = rect(0., 0., WIDTH, HEIGHT);
        // The delegate retains the window when it is closed from the title bar.
        let window = unsafe {
            NSWindow::initWithContentRect_styleMask_backing_defer(
                NSWindow::alloc(mtm),
                bounds,
                style,
                NSBackingStoreType::Buffered,
                false,
            )
        };
        unsafe { window.setReleasedWhenClosed(false) };
        let name = crate::name();
        window.setTitle(&NSString::from_str(&name));
        window.setTitleVisibility(NSWindowTitleVisibility::Hidden);
        window.setTitlebarAppearsTransparent(true);
        window.setMovableByWindowBackground(true);
        window.setAppearance(
            NSAppearance::appearanceNamed(unsafe { NSAppearanceNameDarkAqua }).as_deref(),
        );
        window.setOpaque(false);
        window.setBackgroundColor(Some(&NSColor::clearColor()));
        let view = NSVisualEffectView::initWithFrame(NSVisualEffectView::alloc(mtm), bounds);
        view.setMaterial(NSVisualEffectMaterial::HUDWindow);
        view.setBlendingMode(NSVisualEffectBlendingMode::BehindWindow);
        view.setState(NSVisualEffectState::Active);
        window.setContentView(Some(&view));

        // Place controls by row center, measured down from the top of the panel.
        let add = |item: &NSView, x, row, w, h| {
            item.setFrame(rect(x, HEIGHT - row - h * 0.5, w, h));
            view.addSubview(item);
        };
        let surface = |frame, color: &NSColor, radius| {
            let fill = NSBox::new(mtm);
            fill.setBoxType(NSBoxType::Custom);
            fill.setTitlePosition(NSTitlePosition::NoTitle);
            fill.setBorderWidth(0.);
            fill.setCornerRadius(radius);
            fill.setFillColor(color);
            fill.setFrame(frame);
            view.addSubview(&fill);
        };
        // Keep the text readable even with a bright desktop behind the glass.
        surface(
            bounds,
            &NSColor::colorWithSRGBRed_green_blue_alpha(0.025, 0.025, 0.04, 0.43),
            0.,
        );
        surface(
            rect(0., 0., WIDTH, 54.),
            &NSColor::colorWithWhite_alpha(1., 0.035),
            0.,
        );
        for (row, inset) in [(46., 0.), (231., 22.), (388., 22.), (487., 0.)] {
            surface(
                rect(inset, HEIGHT - row, WIDTH - 2. * inset, 1.),
                &NSColor::colorWithWhite_alpha(1., 0.10),
                0.,
            );
        }
        let label = |text: &str, x, row, w, size: f64, bold| {
            let item = NSTextField::labelWithString(&NSString::from_str(text), mtm);
            let weight = if bold {
                unsafe { NSFontWeightSemibold }
            } else {
                unsafe { NSFontWeightRegular }
            };
            item.setFont(Some(&NSFont::systemFontOfSize_weight(size, weight)));
            item.setTextColor(Some(&NSColor::colorWithWhite_alpha(0.94, 1.)));
            let height = item.fittingSize().height;
            add(&item, x, row, w, height);
            item
        };
        let readout = |row| {
            let field = label("—", 389., row, 93., 12., false);
            field.setAlignment(NSTextAlignment::Right);
            field.setFont(Some(&NSFont::monospacedDigitSystemFontOfSize_weight(
                12.,
                unsafe { NSFontWeightMedium },
            )));
            field.setTextColor(Some(&secondary()));
            field
        };
        let glyph = |symbol: &NSString, row| {
            if let Some(image) =
                NSImage::imageWithSystemSymbolName_accessibilityDescription(symbol, None)
            {
                let icon = NSImageView::imageViewWithImage(&image, mtm);
                icon.setContentTintColor(Some(&secondary()));
                add(&icon, 22., row, 18., 18.);
            }
        };
        let meter = |name: &str, row| {
            let title = label(name, 46., row, 117., 13., false);
            title.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
            surface(
                rect(168., HEIGHT - row - 4., 220., 8.),
                &NSColor::colorWithWhite_alpha(1., 0.16),
                2.,
            );
            let bar = NSLevelIndicator::initWithFrame(NSLevelIndicator::alloc(mtm), NSRect::ZERO);
            bar.setLevelIndicatorStyle(NSLevelIndicatorStyle::DiscreteCapacity);
            bar.setMaxValue(36.);
            bar.setWarningValue(33.);
            bar.setCriticalValue(35.);
            bar.setFillColor(Some(&NSColor::labelColor()));
            bar.setWarningFillColor(Some(&NSColor::systemOrangeColor()));
            bar.setCriticalFillColor(Some(&accent()));
            bar.setAccessibilityLabel(Some(&NSString::from_str(name)));
            add(&bar, 168., row, 220., 10.);
            Meter {
                name: title,
                bar,
                value: readout(row),
                level: Cell::new(-120.),
            }
        };
        // Action targets are the long-lived, main-thread app delegate.
        let slider = |name: &str, accessible: &str, row, min, max| {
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
            control.setTrackFillColor(Some(&NSColor::labelColor()));
            control.setAccessibilityLabel(Some(&NSString::from_str(accessible)));
            add(&control, 165., row, 226., 24.);
            Slider {
                label: label(name, 22., row, 140., 13., false),
                control,
                value: readout(row),
            }
        };
        let switch = |name: &str, x, end| {
            let item = NSSwitch::new(mtm);
            unsafe {
                item.setTarget(Some(app));
                item.setAction(Some(sel!(adjust:)));
            }
            item.setControlSize(NSControlSize::Small);
            item.setAccessibilityLabel(Some(&NSString::from_str(name)));
            item.sizeToFit();
            let size = item.frame().size;
            label(name, x, 420., end - x - size.width, 13., false);
            add(&item, end - size.width, 420., size.width, size.height);
            item
        };

        let title = label(&name, 0., 23., 140., 14., true);
        let width = title.fittingSize().width;
        let x = (WIDTH - width - 24.) * 0.5;
        title.setFrameOrigin(NSPoint::new(x + 24., title.frame().origin.y));
        if let Some(mark) = crate::wave_icon() {
            let icon = NSImageView::imageViewWithImage(&mark, mtm);
            icon.setContentTintColor(Some(&accent()));
            add(&icon, x, 23., 18., 18.);
        }
        glyph(ns_string!("mic"), 73.);
        let input = meter("Source", 73.);
        glyph(ns_string!("waveform"), 103.);
        let output = meter("BlackHole 2ch", 103.);
        let activity = label("—", 22., 132., WIDTH - 44., 12., false);
        activity.setTextColor(Some(&secondary()));
        label("Source microphone", 22., 168., 144., 13., false);
        let source =
            NSPopUpButton::initWithFrame_pullsDown(NSPopUpButton::alloc(mtm), NSRect::ZERO, false);
        source.setAccessibilityLabel(Some(ns_string!("Source microphone")));
        source.setToolTip(Some(ns_string!(
            "The microphone Mic Lift boosts and sends to BlackHole 2ch."
        )));
        add(&source, 165., 168., 319., 26.);

        label("Mac microphone", 22., 201., 144., 13., false);
        let microphone =
            NSPopUpButton::initWithFrame_pullsDown(NSPopUpButton::alloc(mtm), NSRect::ZERO, false);
        microphone.setAccessibilityLabel(Some(ns_string!("Mac microphone")));
        microphone.setToolTip(Some(ns_string!(
            "Sets the default microphone for every app on this Mac."
        )));
        add(&microphone, 165., 201., 319., 26.);

        label("Voice gain", 22., 262., 145., 14., true);
        let mode = unsafe {
            NSSegmentedControl::segmentedControlWithLabels_trackingMode_target_action(
                &NSArray::from_slice(&[ns_string!("Smart"), ns_string!("Manual")]),
                NSSegmentSwitchTracking::SelectOne,
                Some(app),
                Some(sel!(adjust:)),
                mtm,
            )
        };
        mode.setAccessibilityLabel(Some(ns_string!("Voice gain mode")));
        mode.setToolTip_forSegment(
            Some(ns_string!(
                "Boost quiet speech and back off for louder voices."
            )),
            SMART,
        );
        mode.setToolTip_forSegment(Some(ns_string!("Apply the same boost to all sounds.")), 1);
        add(&mode, 323., 262., 161., 28.);
        let gain = slider("Max boost", "Boost in decibels", 297., 0., 60.);
        gain.control.setTrackFillColor(Some(&accent()));
        gain.value.setTextColor(Some(&accent()));
        let floor = slider("Quiet floor", "Quiet floor in dBFS", 330., -90., -30.);
        floor.control.setToolTip(Some(ns_string!(
            "Set just above the room level during a pause. Below this level, boost fades to zero."
        )));
        let goal = slider("Voice target", "Voice target in dBFS", 363., -30., -12.);
        goal.control.setToolTip(Some(ns_string!(
            "Smart gain backs off as the average signal approaches this level."
        )));

        let low_cut = switch("75 Hz low cut", 22., 215.);
        low_cut.setToolTip(Some(ns_string!(
            "Reduces low rumble. Leave off if your transmitter already filters bass."
        )));
        let limiter = switch("Peak limiter", 277., 480.);
        limiter.setToolTip(Some(ns_string!(
            "When off, only the 0 dBFS overload guard is active."
        )));
        let peak = slider("Peak ceiling", "Peak ceiling in dBFS", 457., -12., -1.);

        let status = NSTextField::wrappingLabelWithString(ns_string!(""), mtm);
        status.setFont(Some(&NSFont::systemFontOfSize(12.)));
        status.setMaximumNumberOfLines(2);
        status.setPreferredMaxLayoutWidth(283.);
        add(&status, 22., 514., 283., 34.);
        let reset = unsafe {
            NSButton::buttonWithTitle_target_action(
                ns_string!("Reset"),
                Some(app),
                Some(sel!(reset:)),
                mtm,
            )
        };
        reset.setBordered(false);
        reset.setContentTintColor(Some(&secondary()));
        reset.setToolTip(Some(ns_string!("Restore default audio settings")));
        add(&reset, 313., 514., 60., 28.);
        let start = unsafe {
            NSButton::buttonWithTitle_target_action(
                ns_string!("Start"),
                Some(app),
                Some(sel!(toggle:)),
                mtm,
            )
        };
        surface(rect(386., 12., 96., 30.), &accent(), 9.);
        start.setBordered(false);
        start.setImagePosition(NSCellImagePosition::ImageLeft);
        start.setImageHugsTitle(true);
        start.setContentTintColor(Some(&NSColor::colorWithWhite_alpha(0.08, 1.)));
        start.setFont(Some(&NSFont::systemFontOfSize_weight(13., unsafe {
            NSFontWeightSemibold
        })));
        add(&start, 386., 514., 96., 30.);
        window.center();
        let panel = Self {
            window,
            status,
            start,
            source,
            microphone,
            input,
            output,
            mode,
            gain,
            floor,
            goal,
            peak,
            low_cut,
            limiter,
            activity,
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

    pub fn show_source(&self, title: &str) {
        let title = NSString::from_str(title);
        self.input.name.setStringValue(&title);
        self.input.name.setToolTip(Some(&title));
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
        self.settings.set(Settings {
            smart: mode == SMART,
            ..self.settings()
        });
        self.mode.setSelectedSegment(mode);
        self.gain
            .control
            .setDoubleValue(value(BOOST, s.boost().into()));
        self.floor
            .control
            .setDoubleValue(value(FLOOR, s.floor.into()));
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
        let high = !s.smart && s.boost() > 24.;
        self.gain.label.setStringValue(if high {
            ns_string!("High fixed boost")
        } else if s.smart {
            ns_string!("Max boost")
        } else {
            ns_string!("Fixed boost")
        });
        self.gain
            .value
            .setStringValue(&NSString::from_str(&format!("+{:.1} dB", s.boost())));
        self.floor.show(s.floor, s.smart);
        self.goal.show(s.goal, s.smart);
        self.peak.show(s.peak, s.peak < 0);
        let color = if high {
            NSColor::systemOrangeColor()
        } else {
            NSColor::labelColor()
        };
        self.gain.label.setTextColor(Some(&color));
        self.gain.control.setToolTip(Some(if s.smart {
            ns_string!("Maximum boost for quiet speech.")
        } else {
            ns_string!("High fixed gain amplifies room noise and may cause heavy limiting.")
        }));
        self.save();
    }

    pub fn clear(&self) {
        for meter in [&self.input, &self.output] {
            meter.level.set(-120.);
            meter.show(-120.);
        }
        self.activity.setStringValue(ns_string!(
            "Choose BlackHole 2ch as the microphone in your calling app."
        ));
    }

    pub fn set_status(&self, message: &NSString, live: bool, pending: bool) {
        self.status.setStringValue(message);
        self.status.setToolTip(Some(message));
        let color = if live {
            NSColor::colorWithSRGBRed_green_blue_alpha(0.57, 0.90, 0.72, 1.)
        } else {
            secondary()
        };
        self.status.setTextColor(Some(&color));
        let height = self.status.fittingSize().height;
        self.status
            .setFrame(rect(22., 27. - height * 0.5, 283., height));
        self.start.setEnabled(!pending);
        self.start.setTitle(if live {
            ns_string!("Stop")
        } else {
            ns_string!("Start")
        });
        let symbol = if live {
            ns_string!("stop.fill")
        } else {
            ns_string!("play.fill")
        };
        self.start.setImage(
            NSImage::imageWithSystemSymbolName_accessibilityDescription(symbol, None).as_deref(),
        );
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
            "Input RMS  {rms} dBFS     ·     Boost  +{:.1} dB     ·     Reduction  {:.1} dB",
            levels.boost, levels.reduction
        )));
    }
}
