use crate::{App, dsp::Settings, stream::Levels};
use objc2::{
    MainThreadOnly,
    rc::Retained,
    runtime::{AnyObject, ProtocolObject},
    sel,
};
use objc2_app_kit::*;
use objc2_foundation::{
    NSArray, NSDictionary, NSNumber, NSPoint, NSRect, NSSize, NSString, NSUserDefaults, ns_string,
};
use std::cell::{Cell, RefCell};

type Label = Retained<NSTextField>;

const MODE: &str = "Mode";
const BOOST: &str = "Boost";
const FLOOR: &str = "QuietFloor";
const GOAL: &str = "VoiceTarget";
const PEAK: &str = "PeakCeiling";
const LOW_CUT: &str = "LowCut";
const LIMITER: &str = "PeakLimiter";
const KEYS: [&str; 7] = [MODE, BOOST, FLOOR, GOAL, PEAK, LOW_CUT, LIMITER];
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

fn profile_key(source: &str) -> Retained<NSString> {
    NSString::from_str(&format!("Settings {source}"))
}

fn profile(source: &str) -> Option<Retained<NSDictionary<NSString, AnyObject>>> {
    NSUserDefaults::standardUserDefaults().dictionaryForKey(&profile_key(source))
}

fn number(profile: &NSDictionary<NSString, AnyObject>, key: &str) -> Option<f64> {
    let value = profile.objectForKey(&NSString::from_str(key))?;
    value.downcast::<NSNumber>().ok().map(|n| n.doubleValue())
}

fn store_profile(source: &str, values: [f64; 7]) {
    let keys = KEYS.map(NSString::from_str);
    let numbers = values.map(NSNumber::new_f64);
    let profile = NSDictionary::from_slices(
        &keys.each_ref().map(|k| &**k),
        &numbers.each_ref().map(|n| &**n),
    );
    unsafe {
        NSUserDefaults::standardUserDefaults()
            .setObject_forKey(Some(&profile), &profile_key(source))
    };
}

fn forget_unassigned() {
    let defaults = NSUserDefaults::standardUserDefaults();
    for key in KEYS {
        defaults.removeObjectForKey(&NSString::from_str(key));
    }
}

pub fn rect(x: f64, y: f64, w: f64, h: f64) -> NSRect {
    NSRect::new(NSPoint::new(x, y), NSSize::new(w, h))
}

pub const WIDTH: f64 = 656.;
pub const HEIGHT: f64 = 574.;
pub const MARGIN: f64 = 22.;
pub const FOOTER_ROW: f64 = HEIGHT - 27.;
pub const FOOTER_RULE: f64 = HEIGHT - 54.;
const CONTROL_X: f64 = 165.;
const READOUT_WIDTH: f64 = 93.;
const READOUT_X: f64 = WIDTH - MARGIN - READOUT_WIDTH;
const SLIDER_WIDTH: f64 = READOUT_X + 2. - CONTROL_X;
const METER_X: f64 = 168.;
const METER_WIDTH: f64 = READOUT_X - 1. - METER_X;
const PICKER_WIDTH: f64 = WIDTH - MARGIN + 2. - CONTROL_X;
const MODE_WIDTH: f64 = 161.;
const START_WIDTH: f64 = 96.;
const START_X: f64 = WIDTH - MARGIN - START_WIDTH;
const RESET_X: f64 = START_X - 73.;
const STATUS_WIDTH: f64 = RESET_X - 8. - MARGIN;
const SHORTCUT_WIDTH: f64 = 170.;
const IGNORE_X: f64 = CONTROL_X + SHORTCUT_WIDTH + 10.;

pub fn accent() -> Retained<NSColor> {
    NSColor::colorWithSRGBRed_green_blue_alpha(0.486, 0.776, 1., 1.)
}

pub fn secondary() -> Retained<NSColor> {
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
    root: Retained<NSVisualEffectView>,
    home: Retained<NSView>,
    status: Label,
    start: Retained<NSButton>,
    pub source: Retained<NSPopUpButton>,
    pub microphone: Retained<NSPopUpButton>,
    shortcut: Retained<NSButton>,
    pub ignored: Retained<NSPopUpButton>,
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
    source_uid: RefCell<Option<String>>,
}

impl Panel {
    pub fn new(app: &App, source_uid: Option<String>) -> Self {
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
        window.setDelegate(Some(ProtocolObject::from_ref(app)));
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
        let root = NSVisualEffectView::initWithFrame(NSVisualEffectView::alloc(mtm), bounds);
        root.setMaterial(NSVisualEffectMaterial::HUDWindow);
        root.setBlendingMode(NSVisualEffectBlendingMode::BehindWindow);
        root.setState(NSVisualEffectState::Active);
        window.setContentView(Some(&root));
        let view = NSView::initWithFrame(NSView::alloc(mtm), bounds);
        root.addSubview(&view);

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
        for (row, inset) in [(46., 0.), (264., 22.), (421., 22.), (FOOTER_RULE, 0.)] {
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
            let field = label("—", READOUT_X, row, READOUT_WIDTH, 12., false);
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
                rect(METER_X, HEIGHT - row - 4., METER_WIDTH, 8.),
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
            bar.setCriticalFillColor(Some(&NSColor::systemRedColor()));
            bar.setAccessibilityLabel(Some(&NSString::from_str(name)));
            add(&bar, METER_X, row, METER_WIDTH, 10.);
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
            add(&control, CONTROL_X, row, SLIDER_WIDTH, 24.);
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
            label(name, x, 453., end - x - size.width, 13., false);
            add(&item, end - size.width, 453., size.width, size.height);
            item
        };

        let title = label(&name, 0., 23., 140., 14., true);
        let width = title.fittingSize().width;
        let x = (WIDTH - width - 24.) * 0.5;
        title.setFrameOrigin(NSPoint::new(x + 24., title.frame().origin.y));
        let mark = NSImageView::imageViewWithImage(&crate::icon::waveform(false, false, None), mtm);
        mark.setContentTintColor(Some(&accent()));
        add(&mark, x, 23., 18., 18.);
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
        add(&source, CONTROL_X, 168., PICKER_WIDTH, 26.);

        label("Mac microphone", 22., 201., 144., 13., false);
        let microphone =
            NSPopUpButton::initWithFrame_pullsDown(NSPopUpButton::alloc(mtm), NSRect::ZERO, false);
        microphone.setAccessibilityLabel(Some(ns_string!("Mac microphone")));
        microphone.setToolTip(Some(ns_string!(
            "Sets the default microphone for every app on this Mac."
        )));
        add(&microphone, CONTROL_X, 201., PICKER_WIDTH, 26.);

        label("Mute all mics", 22., 234., 144., 13., false);
        let shortcut = unsafe {
            NSButton::buttonWithTitle_target_action(
                ns_string!("Record Shortcut"),
                Some(app),
                Some(sel!(recordShortcut:)),
                mtm,
            )
        };
        shortcut.setAccessibilityLabel(Some(ns_string!("Shortcut to mute or unmute all microphones")));
        shortcut.setToolTip(Some(ns_string!(
            "Mutes or unmutes all microphones from any app. Click, then type the new shortcut. Delete clears it, Escape cancels."
        )));
        add(&shortcut, CONTROL_X, 234., SHORTCUT_WIDTH, 26.);
        let ignored =
            NSPopUpButton::initWithFrame_pullsDown(NSPopUpButton::alloc(mtm), NSRect::ZERO, true);
        ignored.setAccessibilityLabel(Some(ns_string!("Ignored microphones")));
        ignored.setToolTip(Some(ns_string!(
            "Mic Lift never mutes, unmutes or warns about these microphones."
        )));
        add(&ignored, IGNORE_X, 234., WIDTH - MARGIN + 2. - IGNORE_X, 26.);

        label("Voice gain", 22., 295., 145., 14., true);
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
        add(&mode, WIDTH - 20. - MODE_WIDTH, 295., MODE_WIDTH, 28.);
        let configure = unsafe {
            NSButton::buttonWithTitle_target_action(
                ns_string!("Help Configure…"),
                Some(app),
                Some(sel!(configure:)),
                mtm,
            )
        };
        configure.setBordered(false);
        configure.setImage(
            NSImage::imageWithSystemSymbolName_accessibilityDescription(
                ns_string!("wand.and.stars"),
                None,
            )
            .as_deref(),
        );
        configure.setImagePosition(NSCellImagePosition::ImageLeft);
        configure.setImageHugsTitle(true);
        configure.setContentTintColor(Some(&accent()));
        configure.setFont(Some(&NSFont::systemFontOfSize(12.)));
        configure.setToolTip(Some(ns_string!(
            "Record a few short takes and compare Smart settings by ear."
        )));
        add(&configure, 170., 295., 145., 24.);
        let gain = slider("Max boost", "Boost in decibels", 330., 0., 60.);
        gain.control.setTrackFillColor(Some(&accent()));
        gain.value.setTextColor(Some(&accent()));
        let floor = slider("Quiet floor", "Quiet floor in dBFS", 363., -90., -30.);
        floor.control.setToolTip(Some(ns_string!(
            "Set just above the room level during a pause. Below this level, boost fades to zero."
        )));
        let goal = slider("Voice target", "Voice target in dBFS", 396., -30., -12.);
        goal.control.setToolTip(Some(ns_string!(
            "Smart gain backs off as the average signal approaches this level."
        )));

        let low_cut = switch("75 Hz low cut", MARGIN, WIDTH * 0.5 - 37.);
        low_cut.setToolTip(Some(ns_string!(
            "Reduces low rumble. Leave off if your transmitter already filters bass."
        )));
        let limiter = switch("Peak limiter", WIDTH * 0.5 + 25., WIDTH - 24.);
        limiter.setToolTip(Some(ns_string!(
            "When off, only the 0 dBFS overload guard is active."
        )));
        let peak = slider("Peak ceiling", "Peak ceiling in dBFS", 490., -12., -1.);

        let status = NSTextField::wrappingLabelWithString(ns_string!(""), mtm);
        status.setFont(Some(&NSFont::systemFontOfSize(12.)));
        status.setMaximumNumberOfLines(2);
        status.setPreferredMaxLayoutWidth(STATUS_WIDTH);
        add(&status, MARGIN, FOOTER_ROW, STATUS_WIDTH, 34.);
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
        add(&reset, RESET_X, FOOTER_ROW, 60., 28.);
        let start = unsafe {
            NSButton::buttonWithTitle_target_action(
                ns_string!("Start"),
                Some(app),
                Some(sel!(toggle:)),
                mtm,
            )
        };
        surface(rect(START_X, 12., START_WIDTH, 30.), &accent(), 9.);
        start.setBordered(false);
        start.setImagePosition(NSCellImagePosition::ImageLeft);
        start.setImageHugsTitle(true);
        start.setContentTintColor(Some(&NSColor::colorWithWhite_alpha(0.08, 1.)));
        start.setFont(Some(&NSFont::systemFontOfSize_weight(13., unsafe {
            NSFontWeightSemibold
        })));
        add(&start, START_X, FOOTER_ROW, START_WIDTH, 30.);
        window.center();
        let panel = Self {
            window,
            root,
            home: view,
            status,
            start,
            source,
            microphone,
            shortcut,
            ignored,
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
            source_uid: RefCell::default(),
        };
        panel.load(source_uid);
        panel.clear();
        panel
    }

    pub fn show(&self) {
        NSApplication::sharedApplication(self.window.mtm()).activate();
        self.window.makeKeyAndOrderFront(None);
    }

    pub fn root(&self) -> &NSView {
        &self.root
    }

    pub fn show_home(&self, visible: bool) {
        self.home.setHidden(!visible);
    }

    pub fn use_tuned(&self, boost: f32, floor: f32) {
        self.mode.setSelectedSegment(SMART);
        self.gain.control.setDoubleValue(boost.into());
        self.floor.control.setDoubleValue(floor.into());
        self.adjust();
    }

    pub fn show_shortcut(&self, title: &str) {
        self.shortcut.setTitle(&NSString::from_str(title));
    }

    pub fn show_source(&self, title: &str) {
        let title = NSString::from_str(title);
        self.input.name.setStringValue(&title);
        self.input.name.setToolTip(Some(&title));
    }

    pub fn reset(&self) {
        self.show_controls(|_| None);
    }

    pub fn use_source(&self, uid: Option<String>) -> bool {
        if uid.is_none() || *self.source_uid.borrow() == uid {
            return false;
        }
        self.load(uid);
        true
    }

    fn load(&self, uid: Option<String>) {
        let saved = uid.as_deref().and_then(profile);
        let unassigned = KEYS.iter().any(|key| stored(key).is_some());
        let adopting = uid.is_some() && saved.is_none() && unassigned;
        let unknown = uid.is_none();
        self.source_uid.replace(uid);
        match saved {
            Some(profile) => self.show_controls(|key| number(&profile, key)),
            None if adopting || unknown => self.show_controls(stored),
            None => self.show_controls(|_| None),
        }
        if adopting {
            forget_unassigned();
        }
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
        let values = [
            self.mode.selectedSegment() as f64,
            self.gain.control.doubleValue(),
            self.floor.control.doubleValue(),
            self.goal.control.doubleValue(),
            self.peak.control.doubleValue(),
            self.low_cut.state() as f64,
            self.limiter.state() as f64,
        ];
        match self.source_uid.borrow().as_deref() {
            Some(source) => store_profile(source, values),
            None => {
                for (key, value) in KEYS.into_iter().zip(values) {
                    store(key, value);
                }
            }
        }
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

    pub fn set_status(&self, message: &NSString, live: bool, on: bool, pending: bool) {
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
            .setFrame(rect(MARGIN, 27. - height * 0.5, STATUS_WIDTH, height));
        self.start.setEnabled(!pending);
        self.start.setTitle(if on {
            ns_string!("Stop")
        } else {
            ns_string!("Start")
        });
        let symbol = if on {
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
