use super::{
    State,
    analysis::Segment,
    band::{self, Band, NOTCH, Words},
    graph::{Graph, PLOT_WIDTH, PLOT_X, Scene},
    reading::{Cause, signed},
};
use crate::{
    App,
    canvas::{Board, Label, Surface, Text, ink, numbers, sized_symbol, white},
    dsp::Settings,
    help::{Help, Topic},
    panel::{MARGIN, WIDTH, accent, card, rect, secondary},
    plate::{Plate, Shape, Skin},
    profile::{LARGEST_BOOST, Profile},
    waveform::Waveform,
};
use objc2::{MainThreadOnly, rc::Retained, runtime::AnyObject, sel};
use objc2_app_kit::*;
use objc2_foundation::{NSArray, NSDictionary, NSPoint, NSRect, NSSize, NSString, ns_string};
use std::cell::{Cell, RefCell};

const CARD_WIDTH: f64 = WIDTH - 2. * MARGIN;
const GAP: f64 = 12.;
const BOTTOM: f64 = 24.;
const TOOLS: f64 = 54.;
const STRIP: f64 = 28.;
const PLOT: f64 = 410.;
const MODES: f64 = 52.;
const SWITCHES: f64 = 47.;
const PROMPT: f64 = 292.;
const SLIDER_X: f64 = 332.;
const END: f64 = CARD_WIDTH - 16.;
const HALF: f64 = CARD_WIDTH / 2.;

#[derive(Clone, Copy)]
pub struct Bar {
    pub middle: f64,
    pub lights: f64,
}

impl Bar {
    fn height(self) -> f64 {
        2. * self.middle
    }

    pub fn page_height(self) -> f64 {
        self.height() + GAP + recording_height(PLOT) + GAP + MODES + SWITCHES + BOTTOM
    }
}

fn recording_height(plot: f64) -> f64 {
    TOOLS + STRIP + plot + band::HEIGHT
}

struct Part {
    button: Retained<Plate>,
    divider: Option<Surface>,
}

#[derive(Default)]
struct Strip {
    parts: Vec<Part>,
    take: usize,
}

pub struct Review {
    pub view: Retained<Board>,
    app: Retained<App>,
    help: Help,
    reset: Retained<Plate>,
    tune: Retained<Plate>,
    recording: Retained<Board>,
    play: Retained<Plate>,
    pub(super) listen: Retained<NSSegmentedControl>,
    strip_view: Retained<Board>,
    strip: RefCell<Strip>,
    graph: Retained<Graph>,
    band: Retained<Band>,
    controls: Retained<Board>,
    mode: Retained<NSSegmentedControl>,
    boost: Retained<NSSlider>,
    boost_name: Label,
    boost_info: Retained<NSButton>,
    boost_value: Label,
    boost_blamed: Surface,
    low_cut: Retained<NSSwitch>,
    limiter: Retained<NSSwitch>,
    prompt: Prompt,
    pub(super) auto_stop: Retained<NSButton>,
    is_live: Cell<bool>,
}

struct Prompt {
    view: Retained<Board>,
    title: Label,
    detail: Label,
    time: Label,
    input: Label,
    microphone: Retained<NSImageView>,
    said: [(Retained<NSImageView>, Label); 3],
    live_wave: Retained<Waveform>,
    wave: Retained<Waveform>,
    start: Retained<Plate>,
    cancel: Retained<Plate>,
    hint: Label,
    problem: Label,
}

fn regular(size: f64) -> Retained<NSFont> {
    NSFont::systemFontOfSize(size)
}

fn semibold(size: f64) -> Retained<NSFont> {
    NSFont::systemFontOfSize_weight(size, unsafe { NSFontWeightSemibold })
}

fn bright() -> Retained<NSColor> {
    ink(0xf0f0f2)
}

fn set_text(label: &NSTextField, text: &str) {
    let text = NSString::from_str(text);
    if label.stringValue() != text {
        label.setStringValue(&text);
    }
}

impl Review {
    pub fn new(app: &App, bar: Bar, height: f64) -> Self {
        let mtm = app.mtm();
        let mut help = Help::new(mtm);
        let view = Board::new(mtm, rect(0., 0., WIDTH, height));
        let plate = |title, symbol, action, skin, shape| {
            Plate::new(app, title, symbol, action, skin, shape)
        };
        let small = Shape {
            radius: 6.,
            ..Shape::REGULAR
        };

        let arrow = Shape { icon: 13., ..small };
        let back = plate(
            "",
            "chevron.left",
            sel!(toggleConfiguration:),
            Skin::PLAIN,
            arrow,
        );
        back.describe("Back", "Back to the microphone controls (⌘[)");
        view.place(&back, bar.lights + 12., bar.middle, 26., 24.);
        let title_x = bar.lights + 42.;
        view.label(
            "Configure enhancement",
            &semibold(14.),
            &bright(),
            (title_x, bar.middle, 200.),
        );
        let reset = plate(
            "Reset",
            "arrow.counterclockwise",
            sel!(reset:),
            Skin::PLAIN,
            small,
        );
        view.place(&reset, 422., bar.middle, 70., 24.);
        let tune = plate("", "wand.and.stars", sel!(hearTune:), Skin::TINTED, small);
        view.place(&tune, WIDTH - MARGIN - 152., bar.middle, 152., 24.);

        let top = bar.height() + GAP;
        let plot = PLOT - (bar.page_height() - height).max(0.);
        let recording = Board::new(mtm, rect(MARGIN, top, CARD_WIDTH, recording_height(plot)));
        view.addSubview(&recording);
        recording.surface(recording.bounds(), &card(), 12.);
        let play = plate(
            "Play all",
            "play.fill",
            sel!(hearPlay:),
            Skin::PRIMARY,
            Shape::REGULAR,
        );
        recording.place(&play, 16., 26., 104., 28.);
        let choice = |names: [&NSString; 2], action, label: &NSString| {
            let control = unsafe {
                NSSegmentedControl::segmentedControlWithLabels_trackingMode_target_action(
                    &NSArray::from_slice(&names),
                    NSSegmentSwitchTracking::SelectOne,
                    Some(app),
                    Some(action),
                    mtm,
                )
            };
            control.setSegmentDistribution(NSSegmentDistribution::FillEqually);
            control.setAccessibilityLabel(Some(label));
            control
        };
        let listen = choice(
            [ns_string!("Original"), ns_string!("Enhanced")],
            sel!(hearListen:),
            ns_string!("Recording preview"),
        );
        listen.setToolTip(Some(ns_string!(
            "Hear the recording with or without your settings. Only playback changes."
        )));
        recording.place(&listen, 132., 26., 168., 28.);
        let again = plate(
            "Record again",
            "record.circle",
            sel!(hearRecord:),
            Skin::PLAIN,
            Shape::REGULAR,
        );
        let width = again.natural_width() + 24.;
        recording.place(&again, CARD_WIDTH - 4. - width, 26., width, 28.);

        let strip_view = Board::new(mtm, rect(PLOT_X, TOOLS, PLOT_WIDTH, STRIP));
        strip_view.setAccessibilityElement(true);
        strip_view.setAccessibilityRole(Some(unsafe { NSAccessibilityGroupRole }));
        strip_view.setAccessibilityLabel(Some(ns_string!("Parts of the recording")));
        strip_view.surface(strip_view.bounds(), &ink(0x3a3a3e), 7.);
        recording.addSubview(&strip_view);
        let graph_top = TOOLS + STRIP;
        let graph = Graph::new(app, &mut help, rect(0., graph_top, CARD_WIDTH, plot));
        recording.addSubview(&graph);
        let band = Band::new(
            mtm,
            rect(
                0.,
                graph_top + plot - NOTCH,
                CARD_WIDTH,
                band::HEIGHT + NOTCH,
            ),
        );
        recording.addSubview(&band);

        let controls = Board::new(
            mtm,
            rect(
                MARGIN,
                top + recording_height(plot) + GAP,
                CARD_WIDTH,
                MODES + SWITCHES,
            ),
        );
        view.addSubview(&controls);
        controls.surface(controls.bounds(), &card(), 12.);
        let row = MODES / 2.;
        let mode = choice(
            [ns_string!("Smart"), ns_string!("Fixed")],
            sel!(adjust:),
            ns_string!("Voice gain mode"),
        );
        controls.place(&mode, 16., row, 150., 28.);
        controls.place(&help.button(app, Topic::Mode), 168., row, 22., 22.);
        let boost_blamed = controls.surface(rect(204., row - 16., 414., 32.), &white(0.08), 7.);
        let boost_name = controls.label("", &regular(13.), &secondary(), (212., row, 110.));
        let boost_info = help.button(app, Topic::Boost);
        controls.place(&boost_info, 280., row, 22., 22.);
        let boost = unsafe {
            NSSlider::sliderWithValue_minValue_maxValue_target_action(
                0.,
                0.,
                LARGEST_BOOST,
                Some(app),
                Some(sel!(adjust:)),
                mtm,
            )
        };
        boost.setContinuous(true);
        boost.setControlSize(NSControlSize::Small);
        boost.setTrackFillColor(Some(&accent()));
        controls.place(&boost, SLIDER_X, row, END - 76. - SLIDER_X, 20.);
        let medium = numbers(13., unsafe { NSFontWeightMedium });
        let boost_value = controls.label("", &medium, &accent(), (END - 76., row, 76.));
        boost_value.setAlignment(NSTextAlignment::Right);
        let rule = white(0.1);
        controls.surface(rect(16., MODES, CARD_WIDTH - 32., 1.), &rule, 0.);
        controls.surface(rect(HALF, MODES + 13., 1., 22.), &rule, 0.);
        let row = MODES + 24.;
        let mut half = |topic: Topic, x, end| {
            let name = topic.title(Settings::default());
            let label = controls.label(name, &regular(13.), &secondary(), (x, row, 130.));
            let info = help.button(app, topic);
            controls.place(&info, x + label.fittingSize().width, row, 22., 22.);
            let switch = NSSwitch::new(mtm);
            unsafe {
                switch.setTarget(Some(app));
                switch.setAction(Some(sel!(adjust:)));
            }
            switch.setControlSize(NSControlSize::Small);
            switch.setAccessibilityLabel(Some(&NSString::from_str(name)));
            switch.sizeToFit();
            let NSSize { width, height } = switch.frame().size;
            controls.place(&switch, end - width, row, width, height);
            switch
        };
        let low_cut = half(Topic::Rumble, 16., HALF - 20.);
        let limiter = half(Topic::Limiter, HALF + 20., END);

        let auto_stop = unsafe {
            NSButton::checkboxWithTitle_target_action(
                ns_string!("Stop after a pause"),
                None,
                None,
                mtm,
            )
        };
        auto_stop.setToolTip(Some(ns_string!(
            "Stop by itself after 1.2 seconds of quiet."
        )));
        let prompt = Prompt::new(app, rect(0., top, WIDTH, height - top), &auto_stop);
        view.addSubview(&prompt.view);
        Self {
            view,
            app: objc2::Message::retain(app),
            help,
            reset,
            tune,
            recording,
            play,
            listen,
            strip_view,
            strip: RefCell::default(),
            graph,
            band,
            controls,
            mode,
            boost,
            boost_name,
            boost_info,
            boost_value,
            boost_blamed,
            low_cut,
            limiter,
            prompt,
            auto_stop,
            is_live: Cell::new(false),
        }
    }

    pub fn live_wave(&self) -> &Retained<Waveform> {
        &self.prompt.live_wave
    }

    pub fn show_help(&self, sender: &NSButton, settings: Settings) {
        self.help.show(sender, settings);
    }

    pub fn close_help(&self) -> bool {
        self.help.close()
    }

    pub fn has_focused_line(&self) -> bool {
        self.graph.has_focused_chip()
    }

    pub(super) fn show_input(&self, name: Option<&str>) {
        let name = name.unwrap_or("No microphone available");
        let prompt = &self.prompt;
        set_text(&prompt.input, name);
        let width = prompt.input.fittingSize().width.min(400.);
        let start = ((WIDTH - width - 20.) / 2.).round();
        let middle = |view: &NSView| view.frame().origin.y;
        prompt
            .microphone
            .setFrameOrigin(NSPoint::new(start, middle(&prompt.microphone)));
        let mut frame = prompt.input.frame();
        frame.origin.x = start + 20.;
        frame.size.width = width + 2.;
        prompt.input.setFrame(frame);
    }

    pub(super) fn is_moving(&self) -> bool {
        !self.recording.isHidden() && self.band.is_moving()
    }

    pub(super) fn adjusted(&self, profile: Profile, sender: &NSControl) -> Profile {
        let slider: &NSControl = &self.boost;
        let boost_tenths = if sender == slider {
            (self.boost.doubleValue().clamp(0., LARGEST_BOOST) * 10.).round() as u16
        } else {
            profile.boost_tenths
        };
        Profile {
            boost_tenths,
            low_cut: self.low_cut.state() == 1,
            limiter: self.limiter.state() == 1,
            ..profile
        }
        .with_mode(self.mode.selectedSegment() == 0)
    }

    pub(super) fn announce(&self, s: &State) {
        let Some((_, Words::Reading(reading), _)) = s.view() else {
            return;
        };
        let text = NSString::from_str(&format!("{}. {}", reading.name, reading.text));
        let priority = objc2_foundation::NSNumber::new_isize(NSAccessibilityPriorityLevel::High.0);
        unsafe {
            let details = NSDictionary::<NSString, AnyObject>::from_slices(
                &[NSAccessibilityAnnouncementKey, NSAccessibilityPriorityKey],
                &[&*text as &AnyObject, &*priority as &AnyObject],
            );
            NSAccessibilityPostNotificationWithUserInfo(
                &NSApplication::sharedApplication(self.view.mtm()),
                NSAccessibilityAnnouncementRequestedNotification,
                Some(&details),
            );
        }
    }

    pub(super) fn render(&self, s: &State) {
        self.is_live.set(s.live);
        let ready = !s.is_recording() && s.take.is_some();
        for view in [&self.recording, &self.controls] {
            view.setHidden(!ready);
        }
        self.reset.setHidden(!ready);
        self.tune.setHidden(!ready);
        self.prompt.render(s, ready, &self.auto_stop);
        if !ready {
            return;
        }

        let undo_reset = s.profile == Profile::default() && s.kept.is_some();
        self.reset
            .setEnabled(s.profile != Profile::default() || undo_reset);
        let (title, symbol, tip) = if undo_reset {
            (
                "Undo reset",
                "arrow.uturn.backward",
                "Bring back your settings",
            )
        } else {
            (
                "Reset",
                "arrow.counterclockwise",
                "Go back to Mic Lift’s own settings",
            )
        };
        self.reset.dress(title, symbol, Skin::PLAIN);
        self.reset.describe(title, tip);
        let width = self.reset.natural_width() + 16.;
        let mut frame = self.reset.frame();
        frame.origin.x += frame.size.width - width;
        frame.size.width = width;
        self.reset.setFrame(frame);
        let (title, symbol, skin, tip) = if s.before.is_some() {
            (
                "Undo tuning",
                "arrow.uturn.backward",
                Skin::RAISED,
                "Bring back the settings from before",
            )
        } else {
            (
                "Tune automatically",
                "wand.and.stars",
                Skin::TINTED,
                "Fit every setting to this recording",
            )
        };
        self.tune.dress(title, symbol, skin);
        self.tune.describe(title, tip);

        let (title, symbol, tip) = if s.is_playing() {
            ("Stop", "stop.fill", "Stop (Space)")
        } else {
            ("Play all", "play.fill", "Play from the start")
        };
        self.play.dress(title, symbol, Skin::PRIMARY);
        self.play.describe(title, tip);
        self.listen
            .setSelectedSegment(if s.original { 0 } else { 1 });
        self.show_profile(s.profile);
        self.show_strip(s);
        self.track(s);
    }

    fn show_profile(&self, profile: Profile) {
        self.mode
            .setSelectedSegment(if profile.smart { 0 } else { 1 });
        self.low_cut.setState(profile.low_cut.into());
        self.limiter.setState(profile.limiter.into());
        let settings = profile.settings();
        let name = Topic::Boost.title(settings);
        set_text(&self.boost_name, name);
        let color = if !profile.smart && profile.boost() > 24. {
            NSColor::systemOrangeColor()
        } else {
            secondary()
        };
        self.boost_name.setTextColor(Some(&color));
        self.boost_info.setFrameOrigin(NSPoint::new(
            212. + self.boost_name.fittingSize().width,
            self.boost_info.frame().origin.y,
        ));
        self.boost_info
            .setAccessibilityLabel(Some(&NSString::from_str(&format!("About {name}"))));
        self.boost
            .setAccessibilityLabel(Some(&NSString::from_str(&format!("{name} in dB"))));
    }

    fn show_strip(&self, s: &State) {
        let Some(take) = &s.take else {
            return;
        };
        let mut strip = self.strip.borrow_mut();
        if strip.take != s.takes {
            for part in strip.parts.drain(..) {
                part.button.removeFromSuperview();
                if let Some(divider) = part.divider {
                    divider.removeFromSuperview();
                }
            }
            strip.parts = self.parts(&take.segments, take.length());
            strip.take = s.takes;
        }
        let looped = s.looped.filter(|_| s.is_playing());
        for (i, (part, segment)) in strip.parts.iter().zip(&take.segments).enumerate() {
            let name = segment.kind.name().to_lowercase();
            let on = looped == Some(i);
            let what = if segment.is_room() && i > 0 {
                format!(
                    "Room after {}",
                    take.segments[i - 1].kind.name().to_lowercase()
                )
            } else {
                segment.kind.name().into()
            };
            let lift = if s.original {
                0
            } else {
                take.picture.lift(i).round() as i32
            };
            let (action, tip) = if on {
                ("Stop", "Stop".to_string())
            } else if segment.is_room() {
                ("Loop", "Loop the room between words".into())
            } else {
                ("Loop", format!("Loop {name}"))
            };
            part.button
                .describe(&format!("{what}, {} dB. {action}", signed(lift)), &tip);
        }
    }

    fn parts(&self, segments: &[Segment], length: usize) -> Vec<Part> {
        let font = regular(12.);
        let wide = |segment: &Segment| Text::new(segment.kind.name(), &font, &bright()).width();
        let across = |ms: usize| ms as f64 * PLOT_WIDTH / length.max(1) as f64;
        let width = |segment: &Segment| across(segment.shown.len());
        let fits = |rooms: bool, spare: f64| {
            segments
                .iter()
                .filter(|segment| segment.is_room() == rooms)
                .all(|segment| width(segment) >= wide(segment) + spare)
        };
        let (named_rooms, airy) = (fits(true, 6.), fits(false, 32.));
        segments
            .iter()
            .enumerate()
            .map(|(i, segment)| {
                let (x, space) = (across(segment.shown.start), width(segment));
                let named = if segment.is_room() {
                    named_rooms
                } else {
                    space >= wide(segment) + 6.
                };
                let marked = !segment.is_room() && space >= wide(segment) + 20.;
                let shape = Shape {
                    radius: 7.,
                    font: 12.,
                    icon: if marked && !airy { 8. } else { 9. },
                    gap: if airy { 5. } else { 3. },
                    icon_waits: segment.is_room(),
                };
                let button = Plate::new(
                    &self.app,
                    if named { segment.kind.name() } else { "" },
                    if marked || !named { "repeat" } else { "" },
                    sel!(hearPart:),
                    Skin::PART,
                    shape,
                );
                button.setTag(i as isize);
                let divider = (i > 0).then(|| {
                    self.strip_view
                        .surface(rect(x.round(), 7., 1., STRIP - 14.), &white(0.16), 0.)
                });
                self.strip_view.place(&button, x, STRIP / 2., space, STRIP);
                Part { button, divider }
            })
            .collect()
    }

    pub(super) fn track(&self, s: &State) {
        if s.is_recording() {
            return;
        }
        let Some((scene, words, notch)) = s.view() else {
            return;
        };
        let boost = scene.picture.boost;
        if (self.boost.floatValue() - boost).abs() > 0.04 {
            self.boost.setFloatValue(boost);
        }
        set_text(&self.boost_value, &format!("+{boost:.1} dB"));
        self.boost_blamed
            .setHidden(scene.cause != Some(Cause::Boost));
        self.show_current(&scene);
        let glides = s.told.is_some() || scene.shown.is_some();
        self.band.show(
            words,
            s.live,
            notch,
            glides && super::motion(super::CHANGE).is_some(),
        );
        self.graph.show(scene);
    }

    fn show_current(&self, scene: &Scene) {
        let strip = self.strip.borrow();
        let mut after_highlight = false;
        for (i, part) in strip.parts.iter().enumerate() {
            let skin = if scene.looped == Some(i) {
                Skin::PART_LOOPED
            } else if scene.shown == Some(i) {
                Skin::PART_SHOWN
            } else {
                Skin::PART
            };
            part.button.wear(skin);
            let highlighted = skin != Skin::PART;
            if let Some(divider) = &part.divider {
                divider.setHidden(highlighted || after_highlight);
            }
            after_highlight = highlighted;
        }
    }
}

impl Prompt {
    fn new(app: &App, frame: NSRect, auto_stop: &NSButton) -> Self {
        let mtm = app.mtm();
        let view = Board::new(mtm, frame);
        let top = ((frame.size.height - BOTTOM - PROMPT) / 2.).round();
        let centered = |text: &str, font: &NSFont, color: &NSColor, middle| {
            let label = view.label(text, font, color, (MARGIN, top + middle, CARD_WIDTH));
            label.setAlignment(NSTextAlignment::Center);
            label
        };
        let title = centered("", &semibold(20.), &bright(), 14.);
        let detail = NSTextField::wrappingLabelWithString(
            ns_string!(
                "Then say one line quietly and one line loud. You’ll see and hear what Mic Lift does to each."
            ),
            mtm,
        );
        detail.setFont(Some(&regular(14.)));
        detail.setTextColor(Some(&secondary()));
        detail.setAlignment(NSTextAlignment::Center);
        detail.setPreferredMaxLayoutWidth(400.);
        detail.setSelectable(false);
        view.place(&detail, (WIDTH - 400.) / 2., top + 56., 400., 40.);
        let clock = numbers(14., unsafe { NSFontWeightMedium });
        let time = centered("", &clock, &bright(), 46.);

        let image = |name| sized_symbol(name, 13., &secondary()).unwrap_or_default();
        let microphone = NSImageView::imageViewWithImage(&image("mic"), mtm);
        view.place(&microphone, 0., top + 115., 16., 18.);
        let input = view.label("", &regular(13.), &secondary(), (0., top + 115., 200.));
        let mut x = 0.;
        let said = ["Your normal voice", "Something quiet", "Something loud"].map(|text| {
            let mark = NSImageView::imageViewWithImage(&image("circle"), mtm);
            view.place(&mark, x, top + 90., 16., 16.);
            let label = view.label(
                text,
                &regular(14.),
                &secondary(),
                (x + 22., top + 90., 200.),
            );
            label.sizeToFit();
            x += 22. + label.frame().size.width + 26.;
            (mark, label)
        });
        let shift = ((WIDTH - (x - 26.)) / 2.).round();
        for (mark, label) in &said {
            for item in [&**mark as &NSView, &**label as &NSView] {
                let NSPoint { x, y } = item.frame().origin;
                item.setFrameOrigin(NSPoint::new(x + shift, y));
            }
        }

        let trace = || {
            let wave = Waveform::new(mtm, NSRect::ZERO);
            view.place(&wave, (WIDTH - 560.) / 2., top + 166., 560., 64.);
            wave
        };
        let (live_wave, wave) = (trace(), trace());
        let large = Shape {
            radius: 10.,
            font: 14.,
            icon: 14.,
            ..Shape::REGULAR
        };
        let start = Plate::new(
            app,
            "Record",
            "record.circle",
            sel!(hearRecord:),
            Skin::PRIMARY,
            large,
        );
        view.place(&start, 0., top + 242., 116., 36.);
        let cancel = Plate::new(app, "Cancel", "", sel!(hearCancel:), Skin::PLAIN, large);
        cancel.describe("Cancel", "Keep the last recording (Esc)");
        view.place(&cancel, 0., top + 242., 84., 36.);
        auto_stop.sizeToFit();
        let NSSize { width, height } = auto_stop.frame().size;
        view.place(
            auto_stop,
            ((WIDTH - width) / 2.).round(),
            top + 283.,
            width,
            height,
        );
        let hint = centered("", &regular(13.), &secondary(), 283.);
        let problem = centered("", &regular(13.), &NSColor::systemOrangeColor(), 318.);
        Self {
            view,
            title,
            detail,
            time,
            input,
            microphone,
            said,
            live_wave,
            wave,
            start,
            cancel,
            hint,
            problem,
        }
    }

    fn render(&self, s: &State, ready: bool, auto_stop: &NSButton) {
        self.view.setHidden(ready);
        if ready {
            return;
        }
        let recording = s.recording();
        let idle = recording.is_none();
        if self.live_wave.isHidden() && idle {
            self.live_wave.clear_peaks();
        }
        for view in [
            &*self.detail as &NSView,
            &self.input,
            &self.microphone,
            &self.live_wave,
            auto_stop,
        ] {
            view.setHidden(!idle);
        }
        for view in [&*self.time as &NSView, &self.wave, &self.cancel, &self.hint] {
            view.setHidden(idle);
        }
        let middle = WIDTH / 2.;
        let place = |button: &Plate, x| {
            button.setFrameOrigin(NSPoint::new(x, button.frame().origin.y));
        };
        if idle {
            set_text(&self.title, "Say something you’d say on a call");
            self.start.dress("Record", "record.circle", Skin::PRIMARY);
            place(&self.start, middle - 58.);
        } else {
            set_text(&self.title, "Recording");
            self.start.dress("Stop", "stop.fill", Skin::PRIMARY);
            place(&self.start, middle - 104.);
            place(&self.cancel, middle + 20.);
        }
        set_text(&self.problem, &s.message);
        self.problem
            .setToolTip(Some(&NSString::from_str(&s.message)));
        let heard = recording.map_or([false; 3], |recording| recording.heard);
        for ((mark, label), heard) in self.said.iter().zip(heard) {
            mark.setHidden(idle);
            label.setHidden(idle);
            let (symbol, color, text) = if heard {
                ("checkmark", accent(), bright())
            } else {
                ("circle", ink(0xa0a0a6), ink(0xa0a0a6))
            };
            mark.setImage(sized_symbol(symbol, 12., &color).as_deref());
            label.setTextColor(Some(&text));
        }
        if let Some(recording) = recording {
            let elapsed = recording.samples.len() as f64 / recording.rate;
            set_text(&self.time, &format!("{elapsed:.1} of 15 s"));
            self.wave.show(&recording.trace());
            set_text(
                &self.hint,
                if auto_stop.state() == 1 {
                    "Stops when you pause."
                } else {
                    "Pauses are kept."
                },
            );
        }
    }
}
