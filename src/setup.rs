use crate::{
    App,
    audio::{Player, Recorder},
    devices,
    dsp::Settings,
    panel::{FOOTER_ROW, FOOTER_RULE, HEIGHT, MARGIN, WIDTH, accent, rect, secondary},
    tune::{CLIP, Feedback, Grid, Guide, ORIGINAL, ROUNDS, Round, Step, Tone},
    waveform::Waveform,
};
use objc2::{MainThreadOnly, rc::Retained, runtime::Sel, sel};
use objc2_app_kit::*;
use objc2_foundation::{MainThreadMarker, NSRect, NSString, ns_string};
use std::cell::RefCell;

type Label = Retained<NSTextField>;

const LOWEST: f32 = -90.0;
const TRACK_X: f64 = MARGIN;
const TRACK_WIDTH: f64 = WIDTH - 2. * MARGIN;
const STEP_STRIDE: f64 = (TRACK_WIDTH + 4.) / 4.;
const PRIMARY_RIGHT: f64 = WIDTH - MARGIN;
const RECORD_WIDTH: f64 = 166.;
const CHOOSE_WIDTH: f64 = 126.;
const NARROW_WIDTH: f64 = 134.;
const ORIGINAL_WIDTH: f64 = 100.;
const ORIGINAL_WAVE_X: f64 = 150.;
const METER_ROW: f64 = 236.;
const FEEDBACK_ROW: f64 = 292.;
const PROGRESS_ROW: f64 = 318.;
const GRID_X: f64 = 98.;
const TILE_GAP: f64 = 10.;
const TILE_WIDTH: f64 = (WIDTH - MARGIN - GRID_X - 2. * TILE_GAP) / 3.;
const TILE_STRIDE: f64 = TILE_WIDTH + TILE_GAP;
const TILE_HEIGHT: f64 = 98.;
const TILE_ROWS: [f64; 3] = [171., 277., 383.];

fn x_of(db: f32) -> f64 {
    TRACK_X + f64::from(((db - LOWEST) / -LOWEST).clamp(0., 1.)) * TRACK_WIDTH
}

fn decibels(value: f32) -> String {
    let rounded = value.round();
    if rounded < 0. {
        format!("−{}", -rounded)
    } else {
        format!("{}", rounded.abs())
    }
}

fn symbol(name: &str) -> Option<Retained<NSImage>> {
    NSImage::imageWithSystemSymbolName_accessibilityDescription(&NSString::from_str(name), None)
}

fn show(label: &NSTextField, text: &str) {
    label.setStringValue(&NSString::from_str(text));
}

fn tone_color(tone: Tone) -> Retained<NSColor> {
    match tone {
        Tone::Good => NSColor::systemGreenColor(),
        Tone::Warning => NSColor::systemOrangeColor(),
        Tone::Danger => NSColor::systemRedColor(),
        Tone::Neutral => NSColor::colorWithWhite_alpha(0.85, 1.),
    }
}

fn primary_style(button: &NSButton) {
    button.setBordered(false);
    button.setImagePosition(NSCellImagePosition::ImageLeft);
    button.setImageHugsTitle(true);
    button.setContentTintColor(Some(&NSColor::colorWithWhite_alpha(0.08, 1.)));
    button.setFont(Some(&NSFont::systemFontOfSize_weight(13., unsafe {
        NSFontWeightSemibold
    })));
}

struct Canvas {
    view: Retained<NSView>,
    mtm: MainThreadMarker,
}

impl Canvas {
    fn new(mtm: MainThreadMarker) -> Self {
        let view = NSView::initWithFrame(NSView::alloc(mtm), rect(0., 0., WIDTH, HEIGHT));
        Self { view, mtm }
    }

    fn add(&self, item: &NSView, x: f64, row: f64, w: f64, h: f64) {
        item.setFrame(rect(x, HEIGHT - row - h * 0.5, w, h));
        self.view.addSubview(item);
    }

    fn surface(&self, frame: NSRect, color: &NSColor, radius: f64) -> Retained<NSBox> {
        let fill = NSBox::new(self.mtm);
        fill.setBoxType(NSBoxType::Custom);
        fill.setTitlePosition(NSTitlePosition::NoTitle);
        fill.setBorderWidth(0.);
        fill.setCornerRadius(radius);
        fill.setFillColor(color);
        fill.setFrame(frame);
        self.view.addSubview(&fill);
        fill
    }

    fn label(&self, text: &str, x: f64, row: f64, w: f64, size: f64, bold: bool) -> Label {
        let item = NSTextField::labelWithString(&NSString::from_str(text), self.mtm);
        let weight = if bold {
            unsafe { NSFontWeightSemibold }
        } else {
            unsafe { NSFontWeightRegular }
        };
        item.setFont(Some(&NSFont::systemFontOfSize_weight(size, weight)));
        item.setTextColor(Some(&NSColor::colorWithWhite_alpha(0.94, 1.)));
        item.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
        let height = item.fittingSize().height;
        self.add(&item, x, row, w, height);
        item
    }

    fn paragraph(&self, x: f64, row: f64, w: f64, h: f64, size: f64) -> Label {
        let item = NSTextField::wrappingLabelWithString(ns_string!(""), self.mtm);
        item.setFont(Some(&NSFont::systemFontOfSize(size)));
        item.setTextColor(Some(&secondary()));
        item.setPreferredMaxLayoutWidth(w);
        self.add(&item, x, row, w, h);
        item
    }

    fn button(&self, app: &App, title: &str, action: Sel) -> Retained<NSButton> {
        let button = unsafe {
            NSButton::buttonWithTitle_target_action(
                &NSString::from_str(title),
                Some(app),
                Some(action),
                self.mtm,
            )
        };
        button.setBordered(false);
        button.setImagePosition(NSCellImagePosition::ImageLeft);
        button.setImageHugsTitle(true);
        button.setContentTintColor(Some(&secondary()));
        button
    }
}

struct Marker {
    line: Retained<NSBox>,
    label: Label,
}

struct Tile {
    back: Retained<NSBox>,
    play: Retained<NSButton>,
    limit: Label,
    wave: Retained<Waveform>,
    details: Label,
    like: Retained<NSButton>,
}

#[derive(PartialEq)]
enum Stage {
    Takes,
    Rounds,
}

struct Compared {
    round: Round,
    liked: [bool; 9],
}

impl Compared {
    fn picks(&self) -> Vec<(f32, f32)> {
        self.round
            .variants
            .iter()
            .zip(self.liked)
            .filter(|(_, liked)| *liked)
            .map(|(v, _)| (v.boost, v.floor))
            .collect()
    }
}

struct State {
    stage: Stage,
    base: Settings,
    guide: Option<Guide>,
    feedback: Feedback,
    recorder: Option<Recorder>,
    player: Option<Player>,
    playing: Option<usize>,
    rounds: Vec<Compared>,
    message: String,
}

impl State {
    fn new(base: Settings) -> Self {
        Self {
            stage: Stage::Takes,
            base,
            guide: None,
            feedback: Feedback::idle(),
            recorder: None,
            player: None,
            playing: None,
            rounds: vec![],
            message: String::new(),
        }
    }

    fn stop_playback(&mut self) {
        self.player = None;
        self.playing = None;
    }

    fn add_round(&mut self, grid: Grid) -> Result<(), String> {
        let (_, rate) = devices::speakers()?;
        let clip = self
            .guide
            .as_ref()
            .and_then(Guide::test_clip)
            .ok_or("Record all four takes first.")?;
        let round = Round::new(grid, &clip.resample(rate), self.base);
        self.rounds.push(Compared {
            round,
            liked: [false; 9],
        });
        self.stage = Stage::Rounds;
        Ok(())
    }

    fn speak(&mut self, index: usize, position: usize) -> Result<(), String> {
        let (device, rate) = devices::speakers()?;
        let current = self.rounds.last().ok_or("Nothing to play yet.")?;
        if current.round.rate != rate {
            let grid = current.round.grid;
            let clip = self
                .guide
                .as_ref()
                .and_then(Guide::test_clip)
                .ok_or("Record all four takes first.")?;
            let round = Round::new(grid, &clip.resample(rate), self.base);
            if let Some(current) = self.rounds.last_mut() {
                current.round = round;
            }
        }
        let clips = self
            .rounds
            .last()
            .map(|c| c.round.clips.clone())
            .ok_or("Nothing to play yet.")?;
        let player = Player::start(device, clips, index, position)
            .map_err(|code| format!("Audio error {code} while playing. Check the sound output."))?;
        self.player = Some(player);
        self.playing = Some(index);
        Ok(())
    }
}

pub struct Setup {
    view: Retained<NSView>,
    takes: Retained<NSView>,
    steps: Vec<Retained<NSButton>>,
    step_title: Label,
    phrase: Label,
    zone: Retained<NSBox>,
    bar: Retained<NSBox>,
    markers: Vec<Marker>,
    feedback: Label,
    progress_track: Retained<NSBox>,
    progress: Retained<NSBox>,
    note: Label,
    status: Label,
    record: Retained<NSButton>,
    comparing: Retained<NSView>,
    round_title: Label,
    original: Retained<NSButton>,
    original_wave: Retained<Waveform>,
    columns: Vec<Label>,
    rows: Vec<Label>,
    tiles: Vec<Tile>,
    hint: Label,
    back: Retained<NSButton>,
    narrow: Retained<NSButton>,
    choose: Retained<NSButton>,
    choose_fill: Retained<NSBox>,
    state: RefCell<State>,
}

impl Setup {
    pub fn new(app: &App, root: &NSView) -> Self {
        let mtm = app.mtm();
        let page = Canvas::new(mtm);
        page.surface(
            rect(0., 0., WIDTH, HEIGHT),
            &NSColor::colorWithSRGBRed_green_blue_alpha(0.025, 0.025, 0.04, 0.43),
            0.,
        );
        page.surface(
            rect(0., 0., WIDTH, 54.),
            &NSColor::colorWithWhite_alpha(1., 0.035),
            0.,
        );
        for row in [46., FOOTER_RULE] {
            page.surface(
                rect(0., HEIGHT - row, WIDTH, 1.),
                &NSColor::colorWithWhite_alpha(1., 0.10),
                0.,
            );
        }

        let takes = Canvas::new(mtm);
        let steps = Step::ALL
            .iter()
            .enumerate()
            .map(|(i, step)| {
                let button = takes.button(app, &format!("{} {}", i + 1, step.name()), sel!(setupStep:));
                button.setTag(i as isize);
                button.setFont(Some(&NSFont::systemFontOfSize(13.)));
                button.setToolTip(Some(&NSString::from_str(&format!(
                    "Record the {} take",
                    step.name().to_lowercase()
                ))));
                takes.add(&button, MARGIN + i as f64 * STEP_STRIDE, 76., STEP_STRIDE - 4., 28.);
                button
            })
            .collect();
        let step_title = takes.label("", MARGIN, 118., TRACK_WIDTH, 13., false);
        step_title.setTextColor(Some(&secondary()));
        let phrase = takes.paragraph(MARGIN, 166., TRACK_WIDTH, 72., 19.);
        phrase.setFont(Some(&NSFont::systemFontOfSize_weight(19., unsafe {
            NSFontWeightMedium
        })));
        phrase.setTextColor(Some(&NSColor::colorWithWhite_alpha(0.94, 1.)));
        takes.surface(
            rect(TRACK_X, HEIGHT - METER_ROW - 11., TRACK_WIDTH, 22.),
            &NSColor::colorWithWhite_alpha(1., 0.10),
            5.,
        );
        let zone = takes.surface(NSRect::ZERO, &NSColor::systemGreenColor(), 4.);
        let bar = takes.surface(NSRect::ZERO, &NSColor::colorWithWhite_alpha(0.85, 1.), 3.);
        takes.surface(
            rect(x_of(CLIP) - 1., HEIGHT - METER_ROW - 15., 2., 30.),
            &NSColor::systemRedColor(),
            0.,
        );
        let markers = Step::ALL
            .iter()
            .map(|step| {
                let color = if *step == Step::Room {
                    NSColor::colorWithWhite_alpha(0.7, 1.)
                } else {
                    accent()
                };
                let line = takes.surface(NSRect::ZERO, &color, 1.);
                let label = takes.label(step.name(), 0., 0., 60., 11., false);
                label.setAlignment(NSTextAlignment::Center);
                label.setTextColor(Some(&secondary()));
                Marker { line, label }
            })
            .collect();
        let feedback = takes.label("", MARGIN, FEEDBACK_ROW, TRACK_WIDTH, 15., true);
        let progress_track = takes.surface(
            rect(TRACK_X, HEIGHT - PROGRESS_ROW - 2., TRACK_WIDTH, 4.),
            &NSColor::colorWithWhite_alpha(1., 0.12),
            2.,
        );
        let progress = takes.surface(NSRect::ZERO, &accent(), 2.);
        let note = takes.paragraph(MARGIN, 372., TRACK_WIDTH, 70., 12.);
        let status = takes.paragraph(MARGIN, FOOTER_ROW, PRIMARY_RIGHT - RECORD_WIDTH - 16. - MARGIN, 34., 12.);
        status.setTextColor(Some(&NSColor::systemOrangeColor()));
        takes.surface(
            rect(PRIMARY_RIGHT - RECORD_WIDTH, 12., RECORD_WIDTH, 30.),
            &accent(),
            9.,
        );
        let record = takes.button(app, "Start Recording", sel!(setupRecord:));
        primary_style(&record);
        takes.add(&record, PRIMARY_RIGHT - RECORD_WIDTH, FOOTER_ROW, RECORD_WIDTH, 30.);

        let comparing = Canvas::new(mtm);
        let round_title = comparing.label("", MARGIN, 76., ORIGINAL_WAVE_X - 30., 14., true);
        let original = comparing.button(app, "Original", sel!(setupPlay:));
        original.setTag(ORIGINAL as isize);
        original.setToolTip(Some(ns_string!("Play your takes without Mic Lift")));
        comparing.add(&original, PRIMARY_RIGHT - ORIGINAL_WIDTH, 76., ORIGINAL_WIDTH, 26.);
        let original_wave = Waveform::new(
            mtm,
            rect(
                ORIGINAL_WAVE_X,
                HEIGHT - 76. - 11.,
                PRIMARY_RIGHT - ORIGINAL_WIDTH - 12. - ORIGINAL_WAVE_X,
                22.,
            ),
            ORIGINAL,
        );
        original_wave.setToolTip(Some(ns_string!(
            "Your takes without Mic Lift. Click or drag to play from that point."
        )));
        comparing.view.addSubview(&original_wave);
        let caption = comparing.label("Max boost", 22., 108., 70., 11., false);
        caption.setTextColor(Some(&secondary()));
        let columns = (0..3)
            .map(|c| {
                let label =
                    comparing.label("", GRID_X + c as f64 * TILE_STRIDE, 108., TILE_WIDTH, 12., false);
                label.setAlignment(NSTextAlignment::Center);
                label.setTextColor(Some(&secondary()));
                label
            })
            .collect();
        let rows = TILE_ROWS
            .iter()
            .map(|&row| comparing.label("", 22., row, 70., 13., true))
            .collect();
        let tiles = (0..9)
            .map(|i| {
                let x = GRID_X + (i % 3) as f64 * TILE_STRIDE;
                let top = TILE_ROWS[i / 3] - TILE_HEIGHT * 0.5;
                let back = comparing.surface(
                    rect(x, HEIGHT - top - TILE_HEIGHT, TILE_WIDTH, TILE_HEIGHT),
                    &NSColor::colorWithWhite_alpha(1., 0.06),
                    10.,
                );
                back.setBorderColor(&accent());
                let play = comparing.button(app, "Play", sel!(setupPlay:));
                play.setTag(i as isize);
                play.setContentTintColor(Some(&NSColor::colorWithWhite_alpha(0.94, 1.)));
                play.setFont(Some(&NSFont::systemFontOfSize_weight(13., unsafe {
                    NSFontWeightSemibold
                })));
                play.setAlignment(NSTextAlignment::Left);
                comparing.add(&play, x + 6., top + 16., 76., 24.);
                let limit = comparing.label("", x + TILE_WIDTH - 96., top + 16., 86., 11., false);
                limit.setAlignment(NSTextAlignment::Right);
                limit.setTextColor(Some(&NSColor::systemOrangeColor()));
                let wave = Waveform::new(
                    mtm,
                    rect(x + 10., HEIGHT - top - 42. - 11., TILE_WIDTH - 20., 22.),
                    i,
                );
                wave.setToolTip(Some(ns_string!(
                    "Level every 50 ms. Orange bars mark where the peak limiter cut more than 1 dB. Click or drag to play from that point."
                )));
                comparing.view.addSubview(&wave);
                let details = comparing.paragraph(x + 10., top + 68., TILE_WIDTH - 20., 28., 11.);
                details.setMaximumNumberOfLines(2);
                let like = unsafe {
                    NSButton::checkboxWithTitle_target_action(
                        ns_string!("Sounds good"),
                        Some(app),
                        Some(sel!(setupLike:)),
                        mtm,
                    )
                };
                like.setTag(i as isize);
                like.setControlSize(NSControlSize::Small);
                like.setFont(Some(&NSFont::systemFontOfSize(11.)));
                comparing.add(&like, x + 8., top + 89., 140., 16.);
                Tile {
                    back,
                    play,
                    limit,
                    wave,
                    details,
                    like,
                }
            })
            .collect();
        let hint = comparing.paragraph(MARGIN, 454., TRACK_WIDTH, 34., 12.);
        let back = comparing.button(app, "Takes", sel!(setupBack:));
        back.setImage(symbol("chevron.left").as_deref());
        comparing.add(&back, 22., FOOTER_ROW, 120., 28.);
        let narrow = comparing.button(app, "Narrow Down", sel!(setupNarrow:));
        narrow.setImage(symbol("scope").as_deref());
        narrow.setContentTintColor(Some(&accent()));
        narrow.setToolTip(Some(ns_string!(
            "Try values closer together around the versions you checked."
        )));
        let choose_x = PRIMARY_RIGHT - CHOOSE_WIDTH;
        comparing.add(&narrow, choose_x - 8. - NARROW_WIDTH, FOOTER_ROW, NARROW_WIDTH, 28.);
        let choose_fill = comparing.surface(rect(choose_x, 12., CHOOSE_WIDTH, 30.), &accent(), 9.);
        let choose = comparing.button(app, "Use Selected", sel!(setupChoose:));
        primary_style(&choose);
        choose.setImage(symbol("checkmark").as_deref());
        comparing.add(&choose, choose_x, FOOTER_ROW, CHOOSE_WIDTH, 30.);

        page.view.addSubview(&takes.view);
        page.view.addSubview(&comparing.view);
        let cancel = page.button(app, "Cancel", sel!(setupCancel:));
        cancel.setImage(symbol("chevron.left").as_deref());
        cancel.setKeyEquivalent(ns_string!("\u{1b}"));
        cancel.setToolTip(Some(ns_string!("Back to the main page without changing settings")));
        page.add(&cancel, 76., 23., 84., 24.);
        let title = page.label("Help Configure", (WIDTH - 150.) * 0.5, 23., 150., 14., true);
        title.setAlignment(NSTextAlignment::Center);
        page.view.setHidden(true);
        root.addSubview(&page.view);

        let setup = Self {
            view: page.view,
            takes: takes.view,
            steps,
            step_title,
            phrase,
            zone,
            bar,
            markers,
            feedback,
            progress_track,
            progress,
            note,
            status,
            record,
            comparing: comparing.view,
            round_title,
            original,
            original_wave,
            columns,
            rows,
            tiles,
            hint,
            back,
            narrow,
            choose,
            choose_fill,
            state: RefCell::new(State::new(Settings::default())),
        };
        setup.render();
        setup
    }

    pub fn open(&self, base: Settings) {
        self.state.replace(State::new(base));
        self.render();
        self.view.setHidden(false);
    }

    pub fn restart(&self, base: Settings) {
        if !self.view.isHidden() {
            self.open(base);
        }
    }

    pub fn close(&self) {
        self.state.replace(State::new(Settings::default()));
        self.view.setHidden(true);
    }

    pub fn pause(&self) {
        let mut s = self.state.borrow_mut();
        s.recorder = None;
        s.stop_playback();
        if let Some(guide) = s.guide.as_mut() {
            guide.stop();
        }
        s.feedback = Feedback::idle();
        drop(s);
        self.render();
    }

    pub fn busy(&self) -> bool {
        let s = self.state.borrow();
        s.recorder.is_some() || s.player.is_some()
    }

    pub fn record(&self, source: impl FnOnce() -> Result<(u32, f64), String>) {
        let s = self.state.borrow();
        let recording = s.recorder.is_some();
        let next = s.guide.as_ref().map_or(Some(Step::Room), Guide::next);
        drop(s);
        match (recording, next) {
            (true, _) => self.pause(),
            (false, Some(step)) => self.start(step, source),
            (false, None) => self.compare(),
        }
    }

    pub fn redo(&self, index: usize, source: impl FnOnce() -> Result<(u32, f64), String>) {
        if let Some(&step) = Step::ALL.get(index) {
            self.start(step, source);
        }
    }

    fn start(&self, step: Step, source: impl FnOnce() -> Result<(u32, f64), String>) {
        let mut guard = self.state.borrow_mut();
        let s = &mut *guard;
        s.stop_playback();
        if s.recorder.is_none() {
            let started = source().and_then(|(mic, rate)| {
                Recorder::start(mic, rate)
                    .map(|recorder| (recorder, rate))
                    .map_err(|code| format!("Audio error {code}. Reconnect the source microphone."))
            });
            match started {
                Ok((recorder, rate)) => {
                    if s.guide.as_ref().is_none_or(|g| g.rate() != rate) {
                        s.guide = Some(Guide::new(rate));
                    }
                    s.recorder = Some(recorder);
                }
                Err(message) => {
                    s.message = message;
                    drop(guard);
                    self.render();
                    return;
                }
            }
        }
        s.message.clear();
        s.feedback = Feedback::idle();
        if let Some(guide) = s.guide.as_mut() {
            guide.begin(step);
        }
        drop(guard);
        self.render();
    }

    pub fn tick(&self) {
        let mut guard = self.state.borrow_mut();
        let s = &mut *guard;
        if let Some(recorder) = s.recorder.as_mut() {
            match recorder.take() {
                Err(message) => {
                    s.recorder = None;
                    s.message = message.into();
                    s.feedback = Feedback::idle();
                    if let Some(guide) = s.guide.as_mut() {
                        guide.stop();
                    }
                }
                Ok(chunk) if !chunk.is_empty() => {
                    if let Some(guide) = s.guide.as_mut() {
                        let feedback = guide.feed(&chunk);
                        if feedback.done {
                            match guide.next() {
                                Some(step) => guide.begin(step),
                                None => s.recorder = None,
                            }
                        }
                        s.feedback = feedback;
                    }
                }
                Ok(_) => {}
            }
        }
        if let Some(player) = &s.player {
            if player.failed() {
                s.message = "Playback stopped because the sound output changed.".into();
                s.stop_playback();
            } else if player.finished() {
                s.stop_playback();
            }
        }
        drop(guard);
        self.render();
    }

    fn compare(&self) {
        let mut s = self.state.borrow_mut();
        let Some(levels) = s.guide.as_ref().and_then(Guide::levels) else {
            return;
        };
        let grid = Grid::first(&levels, s.base.goal.into());
        s.message = s.add_round(grid).err().unwrap_or_default();
        drop(s);
        self.render();
    }

    pub fn play(&self, index: usize) {
        let mut s = self.state.borrow_mut();
        if s.playing == Some(index) {
            s.stop_playback();
        } else if let Some(player) = &s.player {
            player.select(index);
            s.playing = Some(index);
        } else {
            s.message = s.speak(index, 0).err().unwrap_or_default();
        }
        drop(s);
        self.render();
    }

    pub fn seek(&self, index: usize, fraction: f64) {
        let mut s = self.state.borrow_mut();
        let Some(current) = s.rounds.last() else {
            return;
        };
        if current.round.variants.get(index).is_some_and(|v| v.same_as.is_some()) {
            return;
        }
        let length = current.round.clips.first().map_or(0, Vec::len);
        let position = ((fraction * length as f64) as usize).min(length.saturating_sub(1));
        if let Some(player) = &s.player {
            player.select(index);
            player.seek(position);
            s.playing = Some(index);
        } else {
            s.message = s.speak(index, position).err().unwrap_or_default();
        }
        drop(s);
        self.render();
    }

    pub fn like(&self, index: usize, liked: bool) {
        if let Some(current) = self.state.borrow_mut().rounds.last_mut()
            && index < current.liked.len()
        {
            current.liked[index] = liked;
        }
        self.render();
    }

    pub fn narrow(&self) {
        let mut s = self.state.borrow_mut();
        let Some(current) = s.rounds.last() else {
            return;
        };
        let picks = current.picks();
        if picks.is_empty() || s.rounds.len() >= ROUNDS {
            return;
        }
        let grid = current.round.grid.narrow(&picks);
        s.stop_playback();
        s.message = s.add_round(grid).err().unwrap_or_default();
        drop(s);
        self.render();
    }

    pub fn back(&self) {
        let mut s = self.state.borrow_mut();
        s.stop_playback();
        s.rounds.pop();
        if s.rounds.is_empty() {
            s.stage = Stage::Takes;
        }
        s.message.clear();
        drop(s);
        self.render();
    }

    pub fn chosen(&self) -> Option<(f32, f32)> {
        match self.state.borrow().rounds.last()?.picks()[..] {
            [pick] => Some(pick),
            _ => None,
        }
    }

    fn render(&self) {
        let s = self.state.borrow();
        let comparing = s.stage == Stage::Rounds && !s.rounds.is_empty();
        self.takes.setHidden(comparing);
        self.comparing.setHidden(!comparing);
        if comparing {
            self.render_round(&s);
        } else {
            self.render_takes(&s);
        }
    }

    fn render_takes(&self, s: &State) {
        let guide = s.guide.as_ref();
        let current = guide.and_then(Guide::step);
        let level = |step| guide.and_then(|g| g.level(step));
        let complete = guide.is_some_and(Guide::complete);
        let started = guide.is_some_and(Guide::has_takes);
        let preview = guide
            .and_then(Guide::levels)
            .map(|levels| (levels, Grid::first(&levels, s.base.goal.into())));

        for (button, &step) in self.steps.iter().zip(&Step::ALL) {
            let (image, color) = if current == Some(step) {
                ("mic.fill", accent())
            } else if level(step).is_some() {
                ("checkmark.circle.fill", NSColor::systemGreenColor())
            } else {
                ("circle", secondary())
            };
            button.setImage(symbol(image).as_deref());
            button.setContentTintColor(Some(&color));
        }

        let (title, phrase, note) = match (current, &preview) {
            (Some(step), _) => (
                format!("Step {} of 4 · {}", step as usize + 1, step.instruction()),
                step.phrase().to_string(),
                step.note().to_string(),
            ),
            (None, Some((levels, _))) => (
                "All four takes recorded".into(),
                "Next, compare Smart settings by ear.".into(),
                levels.advice(),
            ),
            (None, None) if started => (
                "Recording paused".into(),
                "Continue with the remaining steps, or click a step to record it again.".into(),
                "The takes stay in memory and are discarded when you leave this page.".into(),
            ),
            (None, None) => (
                "Four short takes, about a minute".into(),
                "Mic Lift will record silence, your normal voice, a soft voice and a loud voice."
                    .into(),
                "Use the microphone and position you use for calls. The takes stay in memory and are discarded when you leave this page."
                    .into(),
            ),
        };
        show(&self.step_title, &title);
        show(&self.phrase, &phrase);
        show(&self.note, &note);

        let feedback = &s.feedback;
        let zone = match (current, &preview) {
            (Some(_), _) => feedback.zone,
            (None, Some((_, grid))) => Some((grid.floor.lo, grid.floor.hi)),
            (None, None) => None,
        };
        self.zone.setHidden(zone.is_none());
        if let Some((lo, hi)) = zone {
            let color = if current.is_some() {
                NSColor::systemGreenColor().colorWithAlphaComponent(0.30)
            } else {
                accent().colorWithAlphaComponent(0.30)
            };
            self.zone.setFillColor(&color);
            self.zone.setFrame(rect(
                x_of(lo),
                HEIGHT - METER_ROW - 11.,
                (x_of(hi) - x_of(lo)).max(2.),
                22.,
            ));
        }
        let live = current.is_some();
        self.bar.setHidden(!live);
        self.progress.setHidden(!live);
        self.progress_track.setHidden(!live);
        if live {
            self.bar.setFillColor(&tone_color(feedback.tone));
            self.bar.setFrame(rect(
                TRACK_X,
                HEIGHT - METER_ROW - 5.,
                (x_of(feedback.level) - TRACK_X).max(0.),
                10.,
            ));
            self.progress.setFrame(rect(
                TRACK_X,
                HEIGHT - PROGRESS_ROW - 2.,
                TRACK_WIDTH * f64::from(feedback.progress),
                4.,
            ));
        }
        for (marker, &step) in self.markers.iter().zip(&Step::ALL) {
            let shown = level(step).filter(|_| current != Some(step));
            marker.line.setHidden(shown.is_none());
            marker.label.setHidden(shown.is_none());
            if let Some(db) = shown {
                let x = x_of(db);
                let row = METER_ROW + if matches!(step, Step::Quiet | Step::Loud) { 39. } else { 26. };
                marker.line.setFrame(rect(x - 1., HEIGHT - METER_ROW - 15., 2., 30.));
                marker.label.setFrame(rect(x - 30., HEIGHT - row - 7., 60., 14.));
            }
        }

        let (message, color) = match (current, &preview) {
            (Some(_), _) => (feedback.message.to_string(), tone_color(feedback.tone)),
            (None, Some((_, grid))) => (
                format!(
                    "Rounds start with max boost +{}…+{} dB and quiet floor {}…{} dBFS",
                    decibels(grid.boost.lo),
                    decibels(grid.boost.hi),
                    decibels(grid.floor.lo),
                    decibels(grid.floor.hi),
                ),
                secondary(),
            ),
            (None, None) => (String::new(), secondary()),
        };
        show(&self.feedback, &message);
        self.feedback.setTextColor(Some(&color));
        show(&self.status, &s.message);

        let (title, image) = if s.recorder.is_some() {
            ("Stop Recording", "stop.fill")
        } else if complete {
            ("Compare Settings", "slider.horizontal.3")
        } else if started {
            ("Continue Recording", "record.circle")
        } else {
            ("Start Recording", "record.circle")
        };
        self.record.setTitle(&NSString::from_str(title));
        self.record.setImage(symbol(image).as_deref());
    }

    fn render_round(&self, s: &State) {
        let Some(current) = s.rounds.last() else {
            return;
        };
        let round = &current.round;
        let number = s.rounds.len();
        show(&self.round_title, &format!("Round {number} of {ROUNDS}"));
        for (label, floor) in self.columns.iter().zip(round.grid.floors()) {
            show(label, &format!("Quiet floor {}", decibels(floor)));
        }
        for (label, boost) in self.rows.iter().zip(round.grid.boosts()) {
            show(label, &format!("+{} dB", decibels(boost)));
        }
        let length = round.clips.first().map_or(1, Vec::len).max(1);
        let progress = s
            .player
            .as_ref()
            .map(|player| player.position() as f64 / length as f64);
        for (i, (tile, variant)) in self.tiles.iter().zip(&round.variants).enumerate() {
            let playing = s.playing == Some(i);
            let liked = current.liked[i];
            let twin = variant.same_as.map(|j| &round.variants[j]);
            tile.play.setTitle(if playing {
                ns_string!("Stop")
            } else {
                ns_string!("Play")
            });
            tile.play
                .setImage(symbol(if playing { "stop.fill" } else { "play.fill" }).as_deref());
            tile.play.setEnabled(twin.is_none());
            tile.play.setAccessibilityLabel(Some(&NSString::from_str(&format!(
                "Play max boost +{} dB, quiet floor {} dBFS",
                decibels(variant.boost),
                decibels(variant.floor)
            ))));
            tile.like.setHidden(twin.is_some());
            tile.like.setState(isize::from(liked));
            let details = match twin {
                Some(other) => format!(
                    "Sounds the same as +{} dB, {}",
                    decibels(other.boost),
                    decibels(other.floor)
                ),
                None => format!(
                    "Voice {} dBFS\nPauses {} dBFS",
                    decibels(variant.voice),
                    decibels(variant.pause)
                ),
            };
            show(&tile.details, &details);
            let limit = if twin.is_none() && variant.limited >= 0.5 {
                format!("Limiter {:.1} dB", variant.limited)
            } else {
                String::new()
            };
            show(&tile.limit, &limit);
            tile.wave
                .show(&variant.levels, &variant.limiting, twin.is_some());
            tile.wave.play(progress.filter(|_| playing));
            let fill = if liked {
                accent().colorWithAlphaComponent(0.22)
            } else {
                NSColor::colorWithWhite_alpha(1., 0.06)
            };
            tile.back.setFillColor(&fill);
            tile.back.setBorderWidth(if playing { 1.5 } else { 0. });
        }
        let original = s.playing == Some(ORIGINAL);
        self.original_wave.show(&round.original, &[], false);
        self.original_wave.play(progress.filter(|_| original));
        self.original.setTitle(if original {
            ns_string!("Stop")
        } else {
            ns_string!("Original")
        });
        self.original
            .setImage(symbol(if original { "stop.fill" } else { "play.fill" }).as_deref());

        let liked = current.liked.iter().filter(|&&l| l).count();
        let last = number >= ROUNDS;
        self.narrow.setEnabled(liked > 0 && !last);
        self.choose.setEnabled(liked == 1);
        self.choose_fill.setAlphaValue(if liked == 1 { 1. } else { 0.35 });
        self.back.setTitle(&NSString::from_str(&if number == 1 {
            "Takes".to_string()
        } else {
            format!("Round {}", number - 1)
        }));
        let hint = if !s.message.is_empty() {
            s.message.as_str()
        } else {
            match (liked, last) {
                (0, _) => {
                    "Play each version on your speakers or headphones. Check the ones that sound best."
                }
                (1, true) => "Use Selected copies its max boost and quiet floor to the main page.",
                (_, true) => "This is the last round. Keep one version checked to use it.",
                (1, false) => "Narrow down to try values close to it, or use it now.",
                (_, false) => "Narrow down to try values between the checked versions.",
            }
        };
        show(&self.hint, hint);
        let color = if s.message.is_empty() {
            secondary()
        } else {
            NSColor::systemOrangeColor()
        };
        self.hint.setTextColor(Some(&color));
    }
}
