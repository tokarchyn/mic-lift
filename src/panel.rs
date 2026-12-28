use crate::{
    App,
    canvas::{Canvas, set_icon},
    dsp::Settings,
    hear::{Hear, Review},
    help::{Help, Topic},
    stream::Levels,
    waveform::Waveform,
};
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
use std::{
    cell::{Cell, RefCell},
    time::{Duration, Instant},
};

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

pub const WIDTH: f64 = 680.;
pub const HEIGHT: f64 = 624.;
pub const MARGIN: f64 = 28.;
pub const FOOTER_HEIGHT: f64 = 72.;
pub const FOOTER_ROW: f64 = HEIGHT - FOOTER_HEIGHT / 2.;
const HOME_HEIGHT: f64 = 604.;
const MAX_CONFIG_HEIGHT: f64 = 828.;
const SETTINGS_HEIGHT: f64 = 264.;
const LEFT: f64 = MARGIN + 47.;
const RIGHT: f64 = WIDTH - MARGIN - 17.;
const METER_WIDTH: f64 = 153.;
fn configuration_height(available: f64) -> f64 {
    (available - 16.).clamp(HEIGHT, MAX_CONFIG_HEIGHT)
}

pub fn accent() -> Retained<NSColor> {
    NSColor::colorWithSRGBRed_green_blue_alpha(0.486, 0.776, 1., 1.)
}

pub fn secondary() -> Retained<NSColor> {
    NSColor::colorWithWhite_alpha(0.76, 1.)
}

pub fn card() -> Retained<NSColor> {
    NSColor::colorWithSRGBRed_green_blue_alpha(44. / 255., 44. / 255., 47. / 255., 1.)
}

// Standard window buttons sit at different heights across macOS versions.
pub fn title_row(root: &NSView) -> f64 {
    let Some(button) = root
        .window()
        .and_then(|w| w.standardWindowButton(NSWindowButton::CloseButton))
    else {
        return 16.;
    };
    let frame = button.convertRect_toView(button.bounds(), Some(root));
    root.bounds().size.height - frame.origin.y - frame.size.height / 2.
}

#[derive(Default)]
struct ReadoutClock {
    last: Option<Instant>,
    peak_reduction: f32,
}

impl ReadoutClock {
    fn sample(&mut self, now: Instant, reduction: f32) -> Option<f32> {
        // The stream clears peak reduction on every meter tick. Hold the
        // largest reading until the slower numeric display catches up.
        if reduction > self.peak_reduction {
            self.peak_reduction = reduction;
        }
        if self
            .last
            .is_some_and(|t| now.duration_since(t) < Duration::from_millis(240))
        {
            return None;
        }
        self.last = Some(now);
        Some(std::mem::take(&mut self.peak_reduction))
    }
}

struct Meter {
    bar: Retained<NSBox>,
    color: Retained<NSColor>,
    value: Label,
    level: Cell<f32>,
}

impl Meter {
    fn update_bar(&self, peak: f32) {
        let level = peak.max(self.level.get() - 1.6);
        self.level.set(level);
        let width = METER_WIDTH * f64::from(((level + 60.) / 60.).clamp(0., 1.));
        self.bar.setHidden(width < 1.);
        let mut frame = self.bar.frame();
        frame.size.width = width.max(1.);
        self.bar.setFrame(frame);
        let color = if level >= -1.7 {
            NSColor::systemRedColor()
        } else if level >= -5. {
            NSColor::systemOrangeColor()
        } else {
            self.color.clone()
        };
        self.bar.setFillColor(&color);
    }

    fn update_value(&self) {
        let level = self.level.get();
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
        let opacity = if enabled { 1. } else { 0.45 };
        self.control.setAlphaValue(opacity);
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
    root: Retained<NSView>,
    home: Retained<NSView>,
    configuration: Retained<NSView>,
    configuring: Cell<bool>,
    preview_wave: Retained<Waveform>,
    live_switch: Retained<NSSwitch>,
    impact: Label,
    status: Label,
    enhancement: Retained<NSSwitch>,
    mute: Retained<NSSwitch>,
    wave: Retained<Waveform>,
    warning: Label,
    live: Cell<bool>,
    listening: RefCell<String>,
    pub source: Retained<NSPopUpButton>,
    pub microphone: Retained<NSPopUpButton>,
    shortcut: Retained<NSButton>,
    pub ignored: Retained<NSPopUpButton>,
    input: Meter,
    output: Meter,
    help: Help,
    mode: Retained<NSSegmentedControl>,
    gain: Slider,
    gain_label: Label,
    gain_info: Retained<NSButton>,
    smart_labels: [Label; 2],
    floor: Slider,
    goal: Slider,
    peak: Slider,
    low_cut: Retained<NSSwitch>,
    limiter: Retained<NSSwitch>,
    hint: Label,
    activity: Retained<NSView>,
    rms: Label,
    boost: Label,
    reduction: Label,
    readouts: RefCell<ReadoutClock>,
    settings: Cell<Settings>,
    source_uid: RefCell<Option<String>>,
    pub hear: Hear,
}

impl Panel {
    pub fn new(app: &App, source_uid: Option<String>) -> Self {
        let mtm = app.mtm();
        let style = NSWindowStyleMask::Titled
            | NSWindowStyleMask::Closable
            | NSWindowStyleMask::Miniaturizable
            | NSWindowStyleMask::FullSizeContentView;
        let config_height = NSScreen::mainScreen(mtm).map_or(HEIGHT, |screen| {
            configuration_height(screen.visibleFrame().size.height)
        });
        let bounds = rect(0., 0., WIDTH, HOME_HEIGHT);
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
        window.setOpaque(true);
        window.setBackgroundColor(Some(&NSColor::colorWithSRGBRed_green_blue_alpha(
            32. / 255.,
            32. / 255.,
            34. / 255.,
            1.,
        )));
        let root = NSView::initWithFrame(NSView::alloc(mtm), bounds);
        window.setContentView(Some(&root));
        window.layoutIfNeeded();
        let title_row = title_row(&root);
        // Anchor the shared title to the top as the window changes height.
        let header = NSView::initWithFrame(
            NSView::alloc(mtm),
            rect(0., HOME_HEIGHT - 2. * title_row, WIDTH, 2. * title_row),
        );
        header.setAutoresizingMask(NSAutoresizingMaskOptions::ViewMinYMargin);
        root.addSubview(&header);
        let surface = |view: &NSView, frame, color: &NSColor, radius| {
            let fill = NSBox::new(mtm);
            fill.setBoxType(NSBoxType::Custom);
            fill.setTitlePosition(NSTitlePosition::NoTitle);
            fill.setBorderWidth(0.);
            fill.setCornerRadius(radius);
            fill.setFillColor(color);
            fill.setFrame(frame);
            view.addSubview(&fill);
            fill
        };
        let rule = NSColor::colorWithWhite_alpha(1., 0.1);
        surface(&header, rect(0., 0., WIDTH, 1.), &rule, 0.);
        let title = NSTextField::labelWithString(&NSString::from_str(&name), mtm);
        title.setFont(Some(&NSFont::systemFontOfSize_weight(14., unsafe {
            NSFontWeightSemibold
        })));
        title.sizeToFit();
        let size = title.frame().size;
        let x = (WIDTH - size.width - 24.) / 2.;
        title.setFrameOrigin(NSPoint::new(x + 24., title_row + 1. - size.height / 2.));
        header.addSubview(&title);
        let mark = NSImageView::imageViewWithImage(&crate::icon::waveform(false, false, None), mtm);
        mark.setContentTintColor(Some(&accent()));
        mark.setFrame(rect(x, title_row - 9., 18., 18.));
        header.addSubview(&mark);

        let home = Canvas::with_height(mtm, HOME_HEIGHT);
        let config = Canvas::with_height(mtm, config_height);
        // Keep navigation and the title bar together throughout the native resize.
        home.view
            .setAutoresizingMask(NSAutoresizingMaskOptions::ViewMinYMargin);
        config
            .view
            .setAutoresizingMask(NSAutoresizingMaskOptions::ViewMinYMargin);
        config
            .view
            .setFrameOrigin(NSPoint::new(0., HOME_HEIGHT - config_height));
        config.view.setHidden(true);
        root.addSubview(&home.view);
        root.addSubview(&config.view);
        let y = |row| HOME_HEIGHT - row;
        let group = |page: &Canvas, top, bottom| {
            page.surface(
                rect(
                    MARGIN,
                    page.view.bounds().size.height - bottom,
                    WIDTH - 2. * MARGIN,
                    bottom - top,
                ),
                &card(),
                12.,
            );
        };
        let divider = |page: &Canvas, row| {
            page.surface(
                rect(LEFT, page.view.bounds().size.height - row, RIGHT - LEFT, 1.),
                &rule,
                0.,
            );
        };
        let label = |page: &Canvas, text: &str, x, row, w, size, bold| {
            let item = page.label(text, x, row, w, size, bold);
            let color = if bold {
                NSColor::labelColor()
            } else {
                secondary()
            };
            item.setTextColor(Some(&color));
            item
        };
        let readout = |page: &Canvas, end, row, w| {
            let field = label(page, "—", end - w, row, w, 12., false);
            field.setAlignment(NSTextAlignment::Right);
            field.setFont(Some(&NSFont::monospacedDigitSystemFontOfSize_weight(
                12.,
                unsafe { NSFontWeightMedium },
            )));
            field.setTextColor(Some(&NSColor::labelColor()));
            field
        };
        let heading = |page: &Canvas, text, symbol: &NSString, row| {
            if let Some(image) =
                NSImage::imageWithSystemSymbolName_accessibilityDescription(symbol, None)
            {
                let icon = NSImageView::imageViewWithImage(&image, mtm);
                icon.setContentTintColor(Some(&accent()));
                page.add(&icon, LEFT - 30., row, 19., 19.);
            }
            label(page, text, LEFT, row, 228., 14., true)
        };
        let switch = |page: &Canvas, name, row, action| {
            let item = NSSwitch::new(mtm);
            unsafe {
                item.setTarget(Some(app));
                item.setAction(Some(action));
            }
            item.setControlSize(NSControlSize::Small);
            item.setAccessibilityLabel(Some(&NSString::from_str(name)));
            item.sizeToFit();
            let size = item.frame().size;
            page.add(&item, RIGHT - size.width, row, size.width, size.height);
            item
        };
        let picker = |name, row, width, pulls_down| {
            let item = NSPopUpButton::initWithFrame_pullsDown(
                NSPopUpButton::alloc(mtm),
                NSRect::ZERO,
                pulls_down,
            );
            item.setBordered(false);
            item.setAlignment(NSTextAlignment::Right);
            item.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
            item.setFont(Some(&NSFont::systemFontOfSize(13.)));
            item.setAccessibilityLabel(Some(&NSString::from_str(name)));
            home.add(&item, RIGHT + 3. - width, row, width, 26.);
            item
        };
        let action = |name: &NSString, symbol, x, row, width, selector, color: &NSColor| {
            let button = unsafe {
                NSButton::buttonWithTitle_target_action(name, Some(app), Some(selector), mtm)
            };
            button.setBordered(false);
            button.setImagePosition(NSCellImagePosition::ImageLeft);
            button.setImageHugsTitle(true);
            button.setContentTintColor(Some(color));
            button.setFont(Some(&NSFont::systemFontOfSize(12.)));
            set_icon(&button, symbol);
            config.add(&button, x, row, width, 28.);
            button
        };

        let status = label(
            &home,
            "Your microphone is on",
            MARGIN,
            80.,
            WIDTH - 2. * MARGIN,
            23.,
            true,
        );
        status.setAlignment(NSTextAlignment::Center);
        let wave = Waveform::new(
            mtm,
            rect(
                MARGIN + 6.,
                y(171.),
                WIDTH - 2. * MARGIN - 12.,
                y(103.) - y(171.),
            ),
            usize::MAX,
        );
        home.view.addSubview(&wave);
        let warning = label(&home, "", MARGIN, 138., WIDTH - 2. * MARGIN, 13., false);
        warning.setAlignment(NSTextAlignment::Center);
        warning.setTextColor(Some(&NSColor::systemOrangeColor()));
        warning.setHidden(true);
        let hint = NSTextField::wrappingLabelWithString(ns_string!(""), mtm);
        hint.setFont(Some(&NSFont::systemFontOfSize(12.)));
        hint.setAlignment(NSTextAlignment::Center);
        hint.setTextColor(Some(&secondary()));
        hint.setMaximumNumberOfLines(2);
        hint.setPreferredMaxLayoutWidth(WIDTH - 2. * MARGIN);
        home.add(&hint, MARGIN, 190., WIDTH - 2. * MARGIN, 34.);
        let activity = NSView::initWithFrame(NSView::alloc(mtm), NSRect::ZERO);
        home.add(&activity, MARGIN, 190., WIDTH - 2. * MARGIN, 20.);
        let metric = |name: &str, x, end| {
            let caption = NSTextField::labelWithString(&NSString::from_str(name), mtm);
            caption.setFont(Some(&NSFont::systemFontOfSize(12.)));
            caption.setTextColor(Some(&secondary()));
            caption.sizeToFit();
            let h = caption.frame().size.height;
            caption.setFrameOrigin(NSPoint::new(x, (20. - h) / 2.));
            activity.addSubview(&caption);
            let number = NSTextField::labelWithString(ns_string!("—"), mtm);
            number.setFont(Some(&NSFont::monospacedDigitSystemFontOfSize_weight(
                12.,
                unsafe { NSFontWeightMedium },
            )));
            number.setAlignment(NSTextAlignment::Right);
            number.setFrame(rect(end - 82., (20. - h) / 2., 82., h));
            activity.addSubview(&number);
            number
        };
        let rms = metric("Input RMS", 32., 174.);
        let boost = metric("Boost", 260., 362.);
        boost.setTextColor(Some(&accent()));
        let reduction = metric("Reduction", 454., 581.);
        for x in [208., 416.] {
            surface(&activity, rect(x, 2., 1., 16.), &rule, 0.);
        }

        group(&home, 219., 318.);
        heading(&home, "Mute all microphones", ns_string!("mic.slash"), 245.);
        let mute = switch(&home, "Mute all microphones", 245., sel!(switchMicrophone:));
        let shortcut = unsafe {
            NSButton::buttonWithTitle_target_action(
                ns_string!("Record Shortcut"),
                Some(app),
                Some(sel!(recordShortcut:)),
                mtm,
            )
        };
        shortcut.setAccessibilityLabel(Some(ns_string!(
            "Shortcut to mute or unmute all microphones"
        )));
        shortcut.setToolTip(Some(ns_string!(
            "Click and type a shortcut. Delete clears it, Escape cancels."
        )));
        shortcut.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
        home.add(&shortcut, RIGHT - 220., 245., 170., 26.);
        divider(&home, 271.);
        label(&home, "Ignored microphones", LEFT, 294., 170., 13., false);
        let ignored = picker("Ignored microphones", 294., 360., true);
        ignored.setToolTip(Some(ns_string!(
            "Mic Lift never mutes, unmutes or warns about these microphones."
        )));

        group(&home, 330., 382.);
        heading(&home, "Mac microphone", ns_string!("mic"), 356.);
        let microphone = picker("Mac microphone", 356., 345., false);
        microphone.setToolTip(Some(ns_string!(
            "Sets the default microphone for apps on this Mac."
        )));

        group(&home, 394., 584.);
        heading(&home, "Enhancement", ns_string!("sparkles"), 420.);
        let enhancement = switch(&home, "Enhancement", 420., sel!(toggle:));
        for row in [446., 489., 532.] {
            divider(&home, row);
        }
        // Keep both device names in one column, clear of the live dBFS values.
        let readout_end = 448.;
        let device_x = readout_end + 12.;
        let device_width = RIGHT - device_x;
        let meter = |name, row, color: Retained<NSColor>| {
            label(&home, name, LEFT, row, 132., 13., false);
            let track = rect(211., y(row) - 3., METER_WIDTH, 6.);
            surface(
                &home.view,
                track,
                &NSColor::colorWithWhite_alpha(1., 0.12),
                3.,
            );
            let bar = surface(&home.view, track, &color, 3.);
            let value = readout(&home, readout_end, row, 80.);
            value.setAccessibilityLabel(Some(&NSString::from_str(&format!("{name} peak"))));
            Meter {
                bar,
                color,
                value,
                level: Cell::new(-120.),
            }
        };
        let input = meter("Source microphone", 467., secondary());
        let source = picker("Source microphone", 467., device_width, false);
        let output = meter("Enhanced output", 510., accent());
        // Match the native picker's text edge, leaving space for its chevrons.
        let chevrons = 12.;
        let destination = label(
            &home,
            "Mic Lift Enhanced",
            device_x,
            510.,
            device_width - chevrons,
            13.,
            false,
        );
        destination.setTextColor(Some(&NSColor::labelColor()));
        destination.setAlignment(NSTextAlignment::Right);

        let configure = home.button(app, "Configure enhancement…", sel!(toggleConfiguration:));
        configure.setFont(Some(&NSFont::systemFontOfSize(13.)));
        configure.setContentTintColor(Some(&accent()));
        configure.setImagePosition(NSCellImagePosition::ImageRight);
        configure.setImageHugsTitle(false);
        configure.setAlignment(NSTextAlignment::Left);
        configure.setImage(crate::canvas::symbol("chevron.right").as_deref());
        configure.setToolTip(Some(ns_string!(
            "Record your voice, compare playback and adjust the sound."
        )));
        home.add(&configure, LEFT, 558., RIGHT - LEFT, 40.);

        // Only the graph grows on taller displays. The controls keep their spacing.
        let top = config_height - SETTINGS_HEIGHT;
        let mut help = Help::new(mtm);
        let review = Review::new(
            app,
            &mut help,
            rect(0., SETTINGS_HEIGHT + 6., WIDTH, top - 6.),
        );
        config.view.addSubview(&review.view);
        let preview_wave = review.live_wave.clone();
        let hear = Hear::new(review);
        group(&config, top, config_height - 20.);
        heading(
            &config,
            "Live enhancement",
            ns_string!("sparkles"),
            top + 26.,
        );
        let live_switch = switch(&config, "Live enhancement", top + 26., sel!(toggle:));
        let impact = label(
            &config,
            "Edits saved for later",
            218.,
            top + 26.,
            140.,
            12.,
            false,
        );
        action(
            ns_string!("Reset"),
            "arrow.counterclockwise",
            361.,
            top + 26.,
            66.,
            sel!(reset:),
            &secondary(),
        )
        .setToolTip(Some(ns_string!("Restore default audio settings")));
        action(
            ns_string!("Tune your voice…"),
            "wand.and.stars",
            438.,
            top + 26.,
            145.,
            sel!(configure:),
            &accent(),
        )
        .setToolTip(Some(ns_string!(
            "Record a few short takes and compare Smart settings by ear."
        )));
        divider(&config, top + 52.);
        let titles = top + 81.;
        let [first, second, third] = [top + 127., top + 174., top + 221.];
        let split = 416.;
        let gain_end = 395.;
        let processing_x = 438.;
        config.surface(rect(split, 36., 1., SETTINGS_HEIGHT - 104.), &rule, 0.);
        let mut setting_label = |topic: Topic, x, row, bold| {
            let width = if bold { 145. } else { 105. };
            let item = label(
                &config,
                topic.title(Settings::default()),
                x,
                row,
                width,
                13.,
                bold,
            );
            let info = help.button(app, topic);
            config.add(&info, x + item.fittingSize().width, row, 22., 22.);
            (item, info)
        };
        setting_label(Topic::Gain, LEFT, titles, true);
        let mode = unsafe {
            NSSegmentedControl::segmentedControlWithLabels_trackingMode_target_action(
                &NSArray::from_slice(&[ns_string!("Smart"), ns_string!("Manual")]),
                NSSegmentSwitchTracking::SelectOne,
                Some(app),
                Some(sel!(adjust:)),
                mtm,
            )
        };
        mode.setSegmentDistribution(NSSegmentDistribution::FillEqually);
        mode.setAccessibilityLabel(Some(ns_string!("Voice gain mode")));
        config.add(&mode, gain_end - 148., titles, 150., 28.);
        let slider = |accessible: &str, x, end, row, min, max| {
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
            control.setControlSize(NSControlSize::Small);
            control.setTrackFillColor(Some(&accent()));
            control.setAccessibilityLabel(Some(&NSString::from_str(accessible)));
            let value_width = 70.;
            config.add(&control, x, row, end - x - value_width, 20.);
            Slider {
                control,
                value: readout(&config, end, row, value_width),
            }
        };
        let (gain_label, gain_info) = setting_label(Topic::Boost, LEFT, first, false);
        let gain = slider("Max boost in dB", 202., gain_end, first, 0., 60.);
        gain.value.setTextColor(Some(&accent()));
        let (floor_label, _) = setting_label(Topic::Threshold, LEFT, second, false);
        let floor = slider(
            "Boost threshold in dBFS",
            202.,
            gain_end,
            second,
            -90.,
            -30.,
        );
        let (goal_label, _) = setting_label(Topic::Target, LEFT, third, false);
        let goal = slider("Target loudness in dBFS", 202., gain_end, third, -30., -12.);

        setting_label(Topic::Processing, processing_x, titles, true);
        setting_label(Topic::Rumble, processing_x, first, false);
        let low_cut = switch(&config, "Reduce rumble", first, sel!(adjust:));
        setting_label(Topic::Limiter, processing_x, second, false);
        let limiter = switch(&config, "Peak limiter", second, sel!(adjust:));
        let peak = slider(
            "Peak limiter ceiling in dBFS",
            processing_x,
            RIGHT,
            third,
            -12.,
            -1.,
        );

        window.center();
        let panel = Self {
            window,
            root,
            home: home.view,
            configuration: config.view,
            configuring: Cell::new(false),
            live_switch,
            preview_wave,
            impact,
            status,
            enhancement,
            mute,
            wave,
            warning,
            live: Cell::new(false),
            listening: RefCell::default(),
            source,
            microphone,
            shortcut,
            ignored,
            input,
            output,
            help,
            mode,
            gain,
            gain_label,
            gain_info,
            smart_labels: [floor_label, goal_label],
            floor,
            goal,
            peak,
            low_cut,
            limiter,
            hint,
            activity,
            rms,
            boost,
            reduction,
            readouts: RefCell::default(),
            settings: Cell::default(),
            source_uid: RefCell::default(),
            hear,
        };
        panel.load(source_uid);
        panel.clear();
        panel
    }

    pub fn show(&self) {
        if !self.window.isVisible() || self.window.isMiniaturized() {
            self.wave.clear_peaks();
            self.preview_wave.clear_peaks();
        }
        NSApplication::sharedApplication(self.window.mtm()).activate();
        self.window.makeKeyAndOrderFront(None);
    }

    pub fn root(&self) -> &NSView {
        &self.root
    }

    pub fn is_watched(&self) -> bool {
        self.window
            .occlusionState()
            .contains(NSWindowOcclusionState::Visible)
            && (!self.home.isHidden() || !self.configuration.isHidden())
    }

    pub fn toggle_configuration(&self) {
        let open = !self.configuring.get();
        if !open {
            self.hear.stop();
        }
        self.configuring.set(open);
        self.show_page(true, true);
    }

    pub fn close(&self) {
        self.hear.discard();
        self.configuring.set(false);
        if !self.configuration.isHidden() {
            self.show_page(true, false);
        }
    }

    pub fn show_home(&self, visible: bool) {
        self.show_page(visible, false);
    }

    fn show_page(&self, visible: bool, animate: bool) {
        // Tuning and installation temporarily cover whichever page opened them.
        let config = self.configuring.get();
        let hide_home = !visible || config;
        let hide_config = !visible || !config;
        if self.home.isHidden() == hide_home && self.configuration.isHidden() == hide_config {
            return;
        }
        self.home.setHidden(hide_home);
        self.configuration.setHidden(hide_config);
        let mut frame = self.window.frame();
        let height = if !visible {
            HEIGHT
        } else if config {
            self.configuration.frame().size.height
        } else {
            HOME_HEIGHT
        };
        frame.origin.y += frame.size.height - height;
        frame.size.height = height;
        if let Some(screen) = self.window.screen() {
            frame.origin.y = frame.origin.y.max(screen.visibleFrame().origin.y);
        }
        let motion = animate
            && self.window.isVisible()
            && !NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion();
        self.window.setFrame_display_animate(frame, true, motion);
        if !visible {
            self.wave.clear_peaks();
            self.preview_wave.clear_peaks();
        }
    }

    pub fn use_tuned(&self, settings: Settings) {
        self.mode.setSelectedSegment(SMART);
        self.gain.control.setDoubleValue(settings.boost().into());
        self.floor.control.setDoubleValue(settings.floor.into());
        self.goal.control.setDoubleValue(settings.goal.into());
        self.adjust();
    }

    pub fn show_shortcut(&self, title: &str) {
        self.shortcut.setTitle(&NSString::from_str(title));
        let mut frame = self.shortcut.frame();
        frame.size.width = (self.shortcut.fittingSize().width + 12.).clamp(66., 265.);
        frame.origin.x = self.mute.frame().origin.x - 12. - frame.size.width;
        self.shortcut.setFrame(frame);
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

    pub fn show_help(&self, sender: &NSButton) {
        self.help.show(sender, self.settings());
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
        let name = Topic::Boost.title(s);
        self.gain_label.setStringValue(&NSString::from_str(name));
        self.gain
            .control
            .setAccessibilityLabel(Some(&NSString::from_str(&format!("{name} in dB"))));
        self.gain_info
            .setAccessibilityLabel(Some(&NSString::from_str(&format!("About {name}"))));
        self.gain_info.setFrameOrigin(NSPoint::new(
            LEFT + self.gain_label.fittingSize().width,
            self.gain_info.frame().origin.y,
        ));
        self.gain
            .value
            .setStringValue(&NSString::from_str(&format!("+{:.1} dB", s.boost())));
        for label in &self.smart_labels {
            label.setAlphaValue(if s.smart { 1. } else { 0.45 });
        }
        self.floor.show(s.floor, s.smart);
        self.goal.show(s.goal, s.smart);
        self.peak.show(s.peak, s.peak < 0);
        let color = if high {
            NSColor::systemOrangeColor()
        } else {
            secondary()
        };
        self.gain_label.setTextColor(Some(&color));
        self.hear.apply(self.settings());
        self.save();
    }

    pub fn clear(&self) {
        for meter in [&self.input, &self.output] {
            meter.level.set(-120.);
            meter.update_bar(-120.);
            meter.update_value();
        }
        self.readouts.replace(ReadoutClock::default());
        self.preview_wave.clear_peaks();
        self.wave.clear_peaks();
        self.activity.setHidden(true);
        self.hint.setHidden(false);
    }

    pub fn show_mute(&self, off: bool, caveat: Option<&str>) {
        if off || caveat.is_some() {
            self.preview_wave.clear_peaks();
        }
        self.mute.setState(off.into());
        self.warning.setHidden(caveat.is_none());
        let detail = NSString::from_str(caveat.unwrap_or_default());
        self.warning.setStringValue(&detail);
        self.warning.setToolTip(Some(&detail));
        if self.wave.isHidden() != caveat.is_some() {
            self.wave.clear_peaks();
            self.wave.setHidden(caveat.is_some());
        }
        self.update_heading();
    }

    fn update_heading(&self) {
        let heading = if !self.warning.isHidden() {
            "Some microphones are still on"
        } else if self.mute.state() == 1 {
            "Mute all is on"
        } else if self.live.get() {
            "Your voice is enhanced"
        } else if !self.enhancement.isEnabled() {
            "Waiting for microphone access"
        } else if self.enhancement.state() == 1 {
            "Enhancement is unavailable"
        } else {
            "Your microphone is on"
        };
        self.status.setStringValue(&NSString::from_str(heading));
    }

    pub fn set_status(&self, message: &NSString, live: bool, on: bool, pending: bool) {
        self.live.set(live);
        for control in [&self.enhancement, &self.live_switch] {
            control.setEnabled(!pending);
            control.setState(on.into());
        }
        self.impact.setStringValue(if live {
            ns_string!("Edits saved and live")
        } else {
            ns_string!("Edits saved for later")
        });
        self.update_heading();
        self.status.setToolTip(on.then_some(message));
        if on {
            self.show_hint(message);
        } else {
            self.show_hint(&NSString::from_str(&self.listening.borrow()));
        }
    }

    pub fn show_listening(&self, detail: &str) {
        if *self.listening.borrow() == detail {
            return;
        }
        self.listening.replace(detail.into());
        if self.enhancement.state() == 0 {
            self.show_hint(&NSString::from_str(detail));
        }
    }

    fn show_hint(&self, detail: &NSString) {
        self.hint.setStringValue(detail);
        self.hint.setToolTip(Some(detail));
        let mut frame = self.hint.frame();
        let center = frame.origin.y + frame.size.height / 2.;
        frame.size.height = self.hint.fittingSize().height.min(34.);
        frame.origin.y = center - frame.size.height / 2.;
        self.hint.setFrame(frame);
    }

    fn show_peak(&self, peak: f32, enhanced: bool) {
        self.wave.push_peak(peak, enhanced);
        if !self.preview_wave.isHidden() && self.mute.state() == 0 {
            self.preview_wave.push_peak(peak, enhanced);
        }
    }

    pub fn listen(&self, peak: f32) {
        if self.is_watched() && !self.wave.isHidden() {
            self.show_peak(peak, false);
        }
    }

    pub fn update(&self, levels: Levels) {
        if !self.is_watched() {
            return;
        }
        if !self.wave.isHidden() {
            self.show_peak(levels.output, true);
        }
        self.input.update_bar(levels.input);
        self.output.update_bar(levels.output);
        let Some(reduction) = self
            .readouts
            .borrow_mut()
            .sample(Instant::now(), levels.reduction)
        else {
            return;
        };
        self.hint.setHidden(true);
        self.activity.setHidden(false);
        self.input.update_value();
        self.output.update_value();
        let rms = if levels.rms < -95. {
            "< −95".into()
        } else {
            format!("{:.0}", levels.rms)
        };
        self.rms
            .setStringValue(&NSString::from_str(&format!("{rms} dBFS")));
        self.boost
            .setStringValue(&NSString::from_str(&format!("{:+.1} dB", levels.boost)));
        self.reduction
            .setStringValue(&NSString::from_str(&format!("{reduction:.1} dB")));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn configuration_leaves_room_for_the_graph_on_short_displays() {
        for available in [640., 700., 820., 1080.] {
            let height = configuration_height(available);
            assert!(height <= available - 16.);
            assert!(height - SETTINGS_HEIGHT - 6. >= 344.);
            assert!(height > HOME_HEIGHT);
        }
    }

    #[test]
    fn readouts_refresh_immediately_then_hold_the_largest_reduction() {
        let start = Instant::now();
        let mut clock = ReadoutClock::default();
        let mut tick = |ms, reduction| clock.sample(start + Duration::from_millis(ms), reduction);
        assert!(tick(0, -0.).unwrap().is_sign_positive());
        assert_eq!(tick(60, 2.4), None);
        assert_eq!(tick(120, 0.), None);
        assert_eq!(tick(180, 0.5), None);
        assert_eq!(tick(240, 0.), Some(2.4));
        assert_eq!(tick(540, 0.), Some(0.));
    }
}
