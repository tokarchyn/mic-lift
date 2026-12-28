mod analysis;
mod auto;
mod band;
mod choice;
mod graph;
mod list;
mod reading;
mod review;

use crate::{
    App,
    audio::{Preview, Recorder},
    dates, devices,
    dsp::{Settings, db},
    library::{Base, Kind, Library, Row},
    plate::Cheer,
    profile::{Level, Profile},
    recordings,
    store::Shelf,
};
use analysis::{Analysis, MS, Segment, Speech, segments};
use auto::Outcome;
use band::{Words, ease};
pub use graph::Graph;
use graph::{Ask, Grip, PLOT_WIDTH, Picture, Scene, Scrub};
pub use list::List;
use objc2_app_kit::NSWorkspace;
use reading::{Cause, Note, Reader, Spot};
pub use review::{Bar, Review};
use std::{
    cell::RefCell,
    ops::Range,
    sync::Arc,
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

pub const RATE: f64 = 48000.;
pub const WINDOW_SECONDS: f64 = 0.05;
const SETTLE_WINDOWS: usize = 5;
const SPEECH_WINDOWS: usize = 6;
const QUIET_WINDOWS: usize = 4;
const CONTRAST: f32 = 10.;
const VOICE_POSITION: f32 = 0.4;
const DIGITAL_SILENCE: f32 = -90.;
const QUIETEST_ROOM: f32 = -70.;
const END_PAUSE: f64 = 1.2;
const NOTICE_WINDOWS: usize = 8;
const LEAD_IN: f64 = 0.8;
pub const MAX_SECONDS: f64 = 15.;
const SILENT_SECONDS: f64 = 8.;
const LOOP_LEAD: usize = 60;
const STEP: isize = 50;
const NOTE_TIME: Duration = Duration::from_secs(4);
const SAME_GESTURE: Duration = Duration::from_millis(500);
const CHANGE: Duration = Duration::from_millis(280);
const TUNE: Duration = Duration::from_millis(480);
const RISE: Duration = Duration::from_millis(620);
const UNHEARD: &str = "Mic Lift didn’t hear you. Check your microphone and record again.";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Progress {
    Waiting,
    Speaking,
    Done,
    Unheard,
}

struct Recording {
    rate: f64,
    samples: Vec<f32>,
    levels: Vec<f32>,
    heard: [bool; 3],
}

impl Recording {
    fn new(rate: f64) -> Self {
        Self {
            rate,
            samples: vec![],
            levels: vec![],
            heard: [false; 3],
        }
    }

    fn window(&self) -> usize {
        (self.rate * WINDOW_SECONDS) as usize
    }

    fn feed(&mut self, chunk: &[f32]) {
        self.samples.extend_from_slice(chunk);
        let size = self.window();
        let complete = self.samples.len() / size * size;
        let known = self.levels.len();
        self.levels
            .extend(analysis::windows(&self.samples[known * size..complete], size));
        if self.levels.len() / NOTICE_WINDOWS != known / NOTICE_WINDOWS {
            self.notice_voices();
        }
    }

    fn voice(&self) -> Option<Range<usize>> {
        let levels = self.levels.get(SETTLE_WINDOWS..)?;
        let started = levels.iter().position(|&level| level > DIGITAL_SILENCE)?;
        let mut sorted = levels[started..].to_vec();
        sorted.sort_by(f32::total_cmp);
        let loud = sorted[sorted.len().checked_sub(SPEECH_WINDOWS)?];
        let quiet = sorted[QUIET_WINDOWS - 1].max(QUIETEST_ROOM);
        if loud - quiet < CONTRAST {
            return None;
        }
        let threshold = quiet + VOICE_POSITION * (loud - quiet);
        let voiced = |pair: &[f32]| pair.iter().all(|&level| level >= threshold);
        let first = levels.windows(2).position(voiced)?;
        let last = levels.windows(2).rposition(voiced)? + 2;
        Some(SETTLE_WINDOWS + first..SETTLE_WINDOWS + last)
    }

    fn progress(&self) -> Progress {
        let seconds = |windows: usize| windows as f64 * WINDOW_SECONDS;
        let length = self.levels.len();
        match self.voice() {
            Some(voice)
                if seconds(length - voice.end) >= END_PAUSE || seconds(length) >= MAX_SECONDS =>
            {
                Progress::Done
            }
            Some(_) => Progress::Speaking,
            None if seconds(length) >= SILENT_SECONDS => Progress::Unheard,
            None => Progress::Waiting,
        }
    }

    fn capture(&mut self, chunk: &[f32], auto_stop: bool) -> Progress {
        let limit = (self.rate * MAX_SECONDS) as usize;
        self.feed(&chunk[..chunk.len().min(limit - self.samples.len())]);
        if self.samples.len() == limit {
            Progress::Done
        } else if auto_stop {
            self.progress()
        } else {
            Progress::Speaking
        }
    }

    fn trace(&self) -> Vec<f32> {
        let full = (MAX_SECONDS / WINDOW_SECONDS) as usize;
        let mut trace = self.levels.clone();
        trace.resize(full.max(trace.len()), db(0.));
        trace
    }

    fn notice_voices(&mut self) {
        let clip = analysis::resample(&self.samples, self.rate, RATE);
        self.heard = Speech::find(&Analysis::new(&clip, Settings::UNTOUCHED).points).heard();
    }

    fn clip(&self, auto_stop: bool) -> Vec<f32> {
        if !auto_stop {
            return analysis::resample(&self.samples, self.rate, RATE);
        }
        let lead_in = (LEAD_IN * self.rate) as usize;
        let start = self.voice().map_or(0, |voice| {
            (voice.start * self.window()).saturating_sub(lead_in)
        });
        analysis::resample(&self.samples[start..], self.rate, RATE)
    }
}

#[derive(Default)]
enum Stage {
    #[default]
    Idle,
    Recording(Recorder, Recording),
    Playing(Preview),
}

struct Take {
    analysis: Analysis,
    segments: Vec<Segment>,
    room: f32,
    picture: Picture,
}

impl Take {
    fn new(clip: &[f32], profile: Profile) -> Self {
        let settings = Settings {
            low_cut: true,
            ..Settings::UNTOUCHED
        };
        let speech = Speech::find(&Analysis::new(clip, settings).points);
        let mut take = Self {
            analysis: Analysis::default(),
            segments: segments(&speech, clip.len().div_ceil(MS), PLOT_WIDTH),
            room: speech.room,
            picture: Picture::default(),
        };
        take.measure(clip, profile);
        take
    }

    fn measure(&mut self, clip: &[f32], profile: Profile) {
        self.analysis = Analysis::new(clip, profile.settings());
        self.picture = Picture::new(&self.reader(profile), &self.segments);
    }

    fn reader(&self, profile: Profile) -> Reader<'_> {
        Reader {
            analysis: &self.analysis,
            room: self.room,
            profile,
            original: false,
            live: false,
        }
    }

    fn length(&self) -> usize {
        self.analysis.points.len()
    }

    fn part_at(&self, ms: usize) -> Option<usize> {
        let last = self.segments.len().checked_sub(1)?;
        let found = self.segments.iter().position(|part| ms < part.shown.end);
        Some(found.unwrap_or(last))
    }

    fn furthest(&self, profile: Profile) -> Option<usize> {
        let reader = self.reader(profile);
        let voices = self.segments.iter().enumerate();
        voices
            .filter(|(_, part)| !part.is_room())
            .map(|(i, part)| (i, reader.loudness(part)))
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(i, _)| i)
            .or((!self.segments.is_empty()).then_some(0))
    }
}

struct Glide {
    from: Picture,
    started: Instant,
    time: Duration,
}

impl Glide {
    fn share(&self, now: Instant) -> f64 {
        now.duration_since(self.started).as_secs_f64() / self.time.as_secs_f64()
    }
}

struct Told {
    note: Note,
    part: Option<usize>,
    at: Instant,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Origin {
    profile: Profile,
    base: Base,
}

#[derive(Default)]
struct History {
    past: Vec<Origin>,
    ahead: Vec<Origin>,
    touched: Option<(Cause, Instant)>,
    held: bool,
}

impl History {
    fn remember(&mut self, from: Origin, to: Profile, grip: Grip) {
        let control = Level::ALL
            .into_iter()
            .find(|&level| from.profile.level(level) != to.level(level))
            .map_or(Cause::Boost, Cause::Line);
        let same = match grip {
            Grip::Fresh => false,
            Grip::Same => self.held,
            Grip::Timed => self
                .touched
                .is_some_and(|(last, at)| last == control && at.elapsed() < SAME_GESTURE),
        };
        if !same {
            self.past.push(from);
            self.ahead.clear();
        }
        self.held = grip != Grip::Timed;
        self.touched = (grip != Grip::Fresh).then(|| (control, Instant::now()));
    }

    fn step(&mut self, current: Origin, forward: bool) -> Option<Origin> {
        let (from, to) = if forward {
            (&mut self.ahead, &mut self.past)
        } else {
            (&mut self.past, &mut self.ahead)
        };
        let next = from.pop()?;
        to.push(current);
        self.touched = None;
        Some(next)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Key {
    Space,
    Left,
    Right,
    Escape,
    Undo,
    Redo,
}

#[derive(Default)]
struct State {
    stage: Stage,
    heard: Option<u32>,
    mic: Option<u32>,
    live: bool,
    source: Option<String>,
    clip: Arc<Vec<f32>>,
    take: Option<Take>,
    takes: usize,
    profile: Profile,
    library: Library,
    since: Option<Instant>,
    original: bool,
    round: bool,
    cue: usize,
    resume: bool,
    focus: Option<usize>,
    looped: Option<usize>,
    again: Option<usize>,
    told: Option<Told>,
    history: History,
    tuned_at: Option<Instant>,
    job: Option<JoinHandle<Outcome>>,
    glide: Option<Glide>,
    message: String,
}

impl State {
    fn processing(&self) -> Settings {
        if self.original {
            Settings::UNTOUCHED
        } else {
            self.profile.settings()
        }
    }

    fn recording(&self) -> Option<&Recording> {
        match &self.stage {
            Stage::Recording(_, recording) => Some(recording),
            _ => None,
        }
    }

    fn is_recording(&self) -> bool {
        self.recording().is_some()
    }

    fn is_playing(&self) -> bool {
        matches!(self.stage, Stage::Playing(_))
    }

    fn position(&self) -> usize {
        match &self.stage {
            Stage::Playing(preview) => preview.position(),
            _ => self.cue,
        }
    }

    fn moment(&self) -> usize {
        let last = self.take.as_ref().map_or(1, Take::length) - 1;
        (self.position() / MS).min(last)
    }

    fn rest(&mut self) {
        *self = Self {
            heard: self.heard,
            mic: self.mic,
            live: self.live,
            source: self.source.take(),
            clip: std::mem::take(&mut self.clip),
            take: self.take.take(),
            profile: self.profile,
            library: std::mem::take(&mut self.library),
            since: self.since,
            history: std::mem::take(&mut self.history),
            takes: self.takes,
            ..Self::default()
        };
        self.focus = self.furthest();
    }

    fn follow(&mut self, heard: Option<u32>) {
        if self.heard == heard {
            return;
        }
        self.heard = heard;
        self.message.clear();
        if heard.is_some() && self.mic != heard {
            self.mic = heard;
            self.rest();
        }
    }

    fn load(
        &mut self,
        source: Option<&str>,
        profile: Profile,
        library: Library,
        clip: Option<Vec<f32>>,
    ) {
        self.take = None;
        self.clip = Arc::default();
        self.rest();
        self.source = source.map(Into::into);
        self.library = library;
        self.since = Some(Instant::now());
        self.adopt(profile, None);
        self.history = History::default();
        if let Some(clip) = clip {
            self.hold(clip);
            self.focus = self.furthest();
        }
    }

    fn hold(&mut self, clip: Vec<f32>) {
        self.clip = Arc::new(clip);
        self.take = Some(Take::new(&self.clip, self.profile));
        self.takes += 1;
    }

    fn origin(&self) -> Origin {
        Origin {
            profile: self.profile,
            base: self.library.base_after(self.profile),
        }
    }

    fn spent(&mut self) -> u64 {
        let since = self.since.replace(Instant::now());
        since.map_or(0, |since| since.elapsed().as_secs())
    }

    fn bank(&mut self) {
        self.library.used += self.spent();
    }

    fn turn_to(&mut self, next: Origin, picked: bool, time: Option<Duration>) {
        if next.profile != self.profile {
            let spent = self.spent();
            self.library
                .leave(self.profile, spent, picked, dates::now());
        }
        self.library.base = next.base;
        self.adopt(next.profile, time);
    }

    fn choose(&mut self, next: Origin, time: Option<Duration>) {
        self.history.held = false;
        self.history
            .remember(self.origin(), next.profile, Grip::Fresh);
        self.turn_to(next, true, time);
    }

    fn pick(&mut self, next: Origin, time: Option<Duration>) {
        if next.profile.sounds_like(self.profile) {
            self.library.base = next.base;
        } else {
            self.choose(next, time);
        }
    }

    fn shown_picture(&self) -> Picture {
        let Some(take) = &self.take else {
            return Picture::default();
        };
        match &self.glide {
            Some(glide) => {
                let share = ease(glide.share(Instant::now()));
                glide.from.blend(&take.picture, share as f32)
            }
            None => take.picture.clone(),
        }
    }

    fn glide(&mut self, from: Picture, time: Option<Duration>) {
        self.glide = time.map(|time| Glide {
            from,
            started: Instant::now(),
            time,
        });
    }

    fn settle(&mut self) {
        let now = Instant::now();
        if self
            .glide
            .as_ref()
            .is_some_and(|glide| glide.share(now) >= 1.)
        {
            self.glide = None;
        }
        self.tuned_at = self.tuned_at.filter(|at| at.elapsed() < Cheer::TIME);
        let told = self.told.as_ref();
        if self.is_playing() && told.is_some_and(|told| told.at.elapsed() > NOTE_TIME) {
            self.told = None;
        }
    }

    fn adopt(&mut self, profile: Profile, time: Option<Duration>) {
        let from = self.shown_picture();
        self.profile = profile;
        self.told = None;
        self.message.clear();
        self.tuned_at = None;
        self.listen(false);
        if let Some(take) = &mut self.take {
            take.measure(&self.clip, profile);
            self.glide(from, time);
        }
    }

    fn change(&mut self, profile: Profile, grip: Grip, time: Option<Duration>) {
        if grip == Grip::Fresh {
            self.history.held = false;
        }
        if profile != self.profile {
            let from = self.origin();
            self.history.remember(from, profile, grip);
            let next = Origin { profile, ..from };
            self.turn_to(next, false, time);
        }
    }

    fn step_history(&mut self, forward: bool, time: Option<Duration>) {
        if let Some(next) = self.history.step(self.origin(), forward) {
            self.turn_to(next, false, time);
        }
    }

    fn listen(&mut self, original: bool) {
        if original != self.original {
            self.told = None;
        }
        self.original = original;
        if let Stage::Playing(preview) = &self.stage {
            preview.apply(self.processing());
        }
    }

    fn undo_changes(&mut self, time: Option<Duration>) {
        if let Some(profile) = self.library.before_changes(self.profile) {
            let base = self.library.base;
            self.choose(Origin { profile, base }, time);
        }
    }

    fn cheer(&self) -> Cheer {
        self.tuned_at.map_or(Cheer::default(), |at| {
            Cheer::at(at.elapsed(), motion(Cheer::TIME).is_none())
        })
    }

    fn use_tuning(&mut self, outcome: Outcome, time: Option<Duration>) {
        let origin = self.origin();
        let from = origin.profile;
        let next = match outcome {
            Outcome::Tuned(tuning) => from.tuned(tuning.settings),
            _ => from,
        };
        if next != from {
            let tuned = Origin {
                profile: next,
                ..origin
            };
            self.choose(tuned, time);
            self.library.tuned = Some((next, dates::now()));
        }
        self.tuned_at = matches!(outcome, Outcome::Tuned(_)).then(Instant::now);
        self.listen(false);
        self.message.clear();
        let furthest = self.furthest();
        self.told = Some(Told {
            note: reading::tuned(outcome, from, next != from),
            part: furthest,
            at: Instant::now(),
        });
        if !self.is_playing() {
            self.focus = furthest;
        }
    }

    fn furthest(&self) -> Option<usize> {
        self.take.as_ref()?.furthest(self.profile)
    }

    fn lap(&self) -> Option<Range<usize>> {
        let take = self.take.as_ref()?;
        match self.looped {
            Some(part) => {
                let shown = &take.segments.get(part)?.shown;
                Some(shown.start * MS..shown.end * MS)
            }
            None => self.round.then_some(0..self.clip.len()),
        }
    }

    fn play(&mut self, position: usize) {
        self.message.clear();
        self.stage = Stage::Idle;
        self.cue = position;
        self.again = self.looped;
        let started = devices::speakers()
            .map_err(String::from)
            .and_then(|output| {
                let (clip, lap, settings) = (self.clip.clone(), self.lap(), self.processing());
                Preview::start(output, RATE, clip, position, lap, settings).map_err(|code| {
                    format!("Audio error {code} while playing. Check the sound output.")
                })
            });
        match started {
            Ok(preview) => self.stage = Stage::Playing(preview),
            Err(message) => self.fail(&message),
        }
    }

    fn play_round(&mut self) {
        self.round = true;
        self.looped = None;
        self.focus = None;
        self.told = None;
        self.play(0);
    }

    fn play_all(&mut self) {
        self.round = false;
        self.looped = None;
        self.focus = None;
        self.told = None;
        self.play(0);
    }

    fn play_part(&mut self, part: usize) {
        let Some(segment) = self.take.as_ref().and_then(|take| take.segments.get(part)) else {
            return;
        };
        let start = segment
            .starts
            .saturating_sub(LOOP_LEAD)
            .max(segment.shown.start);
        self.round = false;
        self.looped = Some(part);
        self.focus = None;
        self.told = None;
        self.play(start * MS);
    }

    fn halt(&mut self) {
        self.cue = self.position().min(self.clip.len().saturating_sub(1));
        self.stage = Stage::Idle;
        self.resume = false;
        self.round = false;
        self.told = None;
        self.focus = self.looped.take();
    }

    fn toggle(&mut self) {
        if self.is_playing() {
            self.halt();
        } else if let Some(part) = self.focus {
            if self.again == Some(part) {
                self.play_part(part);
            } else {
                self.play_all();
            }
        } else {
            let end = self.clip.len().saturating_sub(MS * 20);
            self.play(if self.cue < end { self.cue } else { 0 });
        }
    }

    fn seek(&mut self, ms: usize, scrub: Scrub) {
        let playing = self.is_playing();
        match scrub {
            Scrub::Began => {
                self.stage = Stage::Idle;
                self.resume = playing;
                self.focus = None;
                self.told = None;
                self.message.clear();
                let looped = self
                    .looped
                    .and_then(|i| self.take.as_ref()?.segments.get(i));
                if looped.is_some_and(|part| !part.shown.contains(&ms)) {
                    self.looped = None;
                }
            }
            Scrub::Moved | Scrub::Ended => {}
        }
        let last = self.take.as_ref().map_or(1, Take::length) - 1;
        self.cue = ms.min(last) * MS;
        if scrub == Scrub::Ended && std::mem::take(&mut self.resume) {
            if self.lap().is_some_and(|lap| !lap.contains(&self.cue)) {
                self.looped = None;
            }
            self.play(self.cue);
        }
    }

    fn step(&mut self, by: isize) {
        let Some(take) = &self.take else {
            return;
        };
        let from = match self.focus {
            Some(part) => take.segments[part].starts,
            None => self.moment(),
        };
        self.looped = None;
        self.seek(from.saturating_add_signed(by * STEP), Scrub::Began);
        self.resume = false;
    }

    fn fail(&mut self, message: &str) {
        self.halt();
        self.focus = self.focus.or_else(|| self.furthest());
        self.message = message.into();
    }

    fn finish(&mut self, clip: Vec<f32>, rise: Option<Duration>) {
        self.hold(clip);
        if let Some(take) = &self.take {
            self.glide(take.picture.before_boost(), rise);
        }
        self.job = None;
        self.original = false;
        self.play_all();
    }

    fn shown_part(&self) -> Option<usize> {
        if self.is_playing() {
            self.looped
                .or_else(|| self.take.as_ref()?.part_at(self.moment()))
        } else {
            self.focus
        }
    }

    fn view(&self) -> Option<(Scene, Words, f64)> {
        let take = self.take.as_ref()?;
        let shown = self.shown_part();
        let described = match &self.told {
            Some(told) => told.part,
            None => shown,
        };
        let reader = Reader {
            original: self.original,
            live: self.live,
            ..take.reader(self.profile)
        };
        let moment = self.moment();
        let spot = match described {
            Some(part) => Spot::Part(&take.segments[part]),
            None => Spot::Moment(moment),
        };
        let reading = reader.read(spot, self.told.as_ref().map(|told| &told.note));
        let position = self.position() as f64 / MS as f64;
        let scene = Scene {
            picture: self.shown_picture(),
            segments: take.segments.clone(),
            length: take.length(),
            profile: self.profile,
            original: self.original,
            looped: self.looped.filter(|_| self.is_playing()),
            shown,
            playhead: (self.is_playing() || self.focus.is_none()).then_some(position),
            cause: reading.cause,
        };
        let notch = match described {
            Some(part) => scene.middle(part),
            None => scene.x(position),
        };
        let words = if self.message.is_empty() {
            Words::Reading(reading)
        } else {
            Words::Problem(self.message.clone())
        };
        Some((scene, words, notch))
    }
}

fn motion(time: Duration) -> Option<Duration> {
    let still = NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion();
    (!still).then_some(time)
}

pub struct Hear {
    ui: Review,
    pub list: List,
    state: RefCell<State>,
}

impl Hear {
    pub fn new(app: &App, ui: Review) -> Self {
        let hear = Self {
            ui,
            list: List::new(app),
            state: RefCell::default(),
        };
        hear.render();
        hear
    }

    pub fn ui(&self) -> &Review {
        &self.ui
    }

    pub fn profile(&self) -> Profile {
        self.state.borrow().profile
    }

    pub fn is_busy(&self) -> bool {
        let s = self.state.borrow();
        !matches!(s.stage, Stage::Idle) || s.job.is_some()
    }

    pub fn is_moving(&self) -> bool {
        let s = self.state.borrow();
        s.is_playing() || s.glide.is_some() || s.tuned_at.is_some() || self.ui.is_moving()
    }

    fn act(&self, action: impl FnOnce(&mut State)) {
        action(&mut self.state.borrow_mut());
        self.render();
    }

    pub fn load(&self, source: Option<&str>, profile: Profile, library: Library) {
        let clip = source.and_then(recordings::read);
        self.act(|s| s.load(source, profile, library, clip));
    }

    pub fn library(&self) -> Library {
        self.state.borrow().library.clone()
    }

    pub fn bank(&self) {
        self.state.borrow_mut().bank();
    }

    pub fn set_live(&self, live: bool) {
        if self.state.borrow().live != live {
            self.act(|s| s.live = live);
        }
    }

    pub fn record(&self, source: impl FnOnce() -> Result<(u32, f64), String>) {
        if self.state.borrow().is_recording() {
            self.finish();
            return;
        }
        self.act(|s| {
            s.halt();
            s.message.clear();
            s.job = None;
            let started = source().and_then(|(mic, rate)| {
                Recorder::start(mic, rate)
                    .map(|recorder| Stage::Recording(recorder, Recording::new(rate)))
                    .map_err(|code| format!("Audio error {code}. Reconnect the microphone."))
            });
            match started {
                Ok(stage) => s.stage = stage,
                Err(message) => s.fail(&message),
            }
        });
    }

    pub fn cancel(&self) {
        self.act(|s| {
            s.stage = Stage::Idle;
            s.focus = s.furthest();
        });
    }

    pub fn play(&self) {
        self.act(|s| {
            if s.is_playing() {
                s.halt();
            } else if s.take.is_some() && !s.is_recording() {
                s.play_all();
            }
        });
    }

    pub fn play_part(&self, part: usize) {
        self.act(|s| {
            if s.is_playing() && s.looped == Some(part) {
                s.halt();
            } else {
                s.play_part(part);
            }
        });
    }

    pub fn stop(&self) {
        self.act(|s| {
            if !matches!(s.stage, Stage::Idle) {
                s.halt();
            }
        });
    }

    pub fn rest(&self) {
        self.ui.auto_stop.setState(0);
        self.act(State::rest);
    }

    pub fn follow(&self, heard: Option<u32>) {
        self.ui
            .show_input(heard.and_then(devices::title).as_deref());
        self.act(|s| s.follow(heard));
    }

    pub fn listen(&self) {
        let original = self.ui.listen.selectedSegment() == 0;
        self.act(|s| s.listen(original));
    }

    pub fn answer(&self, graph: &Graph) {
        let Some(ask) = graph.asked() else {
            return;
        };
        self.act(|s| match ask {
            Ask::Pull(level, value, grip) => {
                s.change(s.profile.with_level(level, value), grip, None);
            }
            Ask::UseLimiter => {
                let limited = Profile {
                    limiter: true,
                    ..s.profile
                };
                s.change(limited, Grip::Fresh, motion(CHANGE));
            }
            Ask::Seek(ms, scrub) => s.seek(ms, scrub),
        });
    }

    pub fn adjust(&self, sender: &objc2_app_kit::NSControl) {
        let from = self.profile();
        let next = self.ui.adjusted(from, sender);
        let dragged = next.boost_tenths != from.boost_tenths && next.smart == from.smart;
        self.act(|s| {
            if dragged {
                s.change(next, Grip::Timed, None);
            } else {
                s.change(next, Grip::Fresh, motion(CHANGE));
            }
        });
    }

    pub fn undo_changes(&self) {
        self.act(|s| s.undo_changes(motion(CHANGE)));
    }

    pub fn tune(&self) {
        self.act(|s| {
            if s.job.is_some() || s.take.is_none() {
                return;
            }
            let (clip, settings) = (s.clip.clone(), s.profile.settings());
            s.job = Some(thread::spawn(move || auto::tune(&clip, settings)));
        });
    }

    pub fn key(&self, key: Key) -> bool {
        let s = self.state.borrow();
        let (recording, playing, ready) = (s.is_recording(), s.is_playing(), s.take.is_some());
        drop(s);
        match key {
            Key::Escape if recording => self.cancel(),
            Key::Escape if playing => self.stop(),
            Key::Undo => self.act(|s| s.step_history(false, motion(CHANGE))),
            Key::Redo => self.act(|s| s.step_history(true, motion(CHANGE))),
            _ if recording || !ready => return false,
            Key::Escape => return false,
            Key::Space => self.act(State::toggle),
            Key::Left => self.act(|s| s.step(-1)),
            Key::Right => self.act(|s| s.step(1)),
        }
        true
    }

    pub fn track(&self) {
        let settled = {
            let mut s = self.state.borrow_mut();
            let moving = s.glide.is_some();
            s.settle();
            moving && s.glide.is_none()
        };
        if settled {
            self.render();
        } else {
            self.ui.track(&self.state.borrow());
            self.list.track(&self.state.borrow());
        }
    }

    pub fn tick(&self) {
        let job = self.state.borrow_mut().job.take_if(|job| job.is_finished());
        if let Some(Ok(outcome)) = job.map(JoinHandle::join) {
            self.act(|s| s.use_tuning(outcome, motion(TUNE)));
            self.ui.announce(&self.state.borrow());
        }
        let mut guard = self.state.borrow_mut();
        let s = &mut *guard;
        let progress = match &mut s.stage {
            Stage::Idle => return,
            Stage::Playing(preview) => {
                let position = preview.position();
                match devices::speakers() {
                    _ if preview.finished() => {
                        s.stage = Stage::Idle;
                        s.focus = s.furthest();
                    }
                    Ok(output) if output != preview.output => {
                        let start = s.cue;
                        s.play(position);
                        s.cue = start;
                    }
                    Ok(_) if !preview.failed() => return,
                    _ => s.fail("Playback stopped because the sound output changed."),
                }
                None
            }
            Stage::Recording(recorder, recording) => match recorder.take() {
                Ok(chunk) => Some(recording.capture(&chunk, self.ui.auto_stop.state() == 1)),
                Err(message) => {
                    s.fail(message);
                    None
                }
            },
        };
        if progress == Some(Progress::Unheard) {
            s.fail(UNHEARD);
        }
        drop(guard);
        if progress == Some(Progress::Done) {
            self.finish();
        } else {
            self.render();
        }
    }

    fn finish(&self) {
        let auto_stop = self.ui.auto_stop.state() == 1;
        self.act(|s| {
            let Stage::Recording(mut recorder, mut recording) = std::mem::take(&mut s.stage) else {
                return;
            };
            // Stop may arrive between timer ticks. Include the last buffered syllable.
            let tail = recorder.take();
            drop(recorder);
            match tail {
                Err(message) => s.fail(message),
                Ok(chunk) => {
                    recording.capture(&chunk, auto_stop);
                    if recording.samples.len() < recording.window() {
                        s.fail("That was too short. Record for a little longer.");
                    } else {
                        s.finish(recording.clip(auto_stop), motion(RISE));
                        if let Some(source) = &s.source {
                            recordings::keep(source, &s.clip);
                        }
                    }
                }
            }
        });
    }

    fn render(&self) {
        let s = self.state.borrow();
        self.ui.render(&s);
        self.list.render(&s);
    }

    pub fn refresh(&self) {
        self.render();
    }

    pub fn open_list(&self, shelves: impl FnOnce() -> Vec<Shelf>) {
        if self.list.is_open_or_closed_by_this_click() {
            self.list.close();
            return;
        }
        self.list.prepare(shelves(), &self.state.borrow());
        self.list.show();
        let s = self.state.borrow();
        self.list.reveal(s.profile);
        self.list.render(&s);
    }

    pub fn list_closing(&self) {
        self.list.will_close();
        self.act(|s| {
            if s.is_playing() && s.round {
                s.halt();
                s.focus = s.furthest();
            }
        });
    }

    fn take(&self, row: &Row, time: Option<Duration>) {
        let next = Origin {
            profile: row.profile,
            base: row.base,
        };
        self.act(|s| s.pick(next, time));
    }

    pub fn pick_row(&self, tag: usize) {
        if let Some(row) = self.list.row(tag) {
            self.take(&row, motion(CHANGE));
        }
    }

    pub fn step_rows(&self, by: isize) {
        if let Some(row) = self.list.beside(self.profile(), by) {
            self.take(&row, None);
            self.list.reveal(row.profile);
        }
    }

    pub fn use_named(&self, id: Option<u32>) {
        let kind = id.map_or(Kind::Default, Kind::Named);
        let rows = self.rows();
        if let Some(row) = rows.iter().find(|row| row.kind == kind) {
            self.take(row, motion(CHANGE));
        }
    }

    pub fn rows(&self) -> Vec<Row> {
        let s = self.state.borrow();
        s.library.rows(s.profile, dates::stamp)
    }

    pub fn title(&self) -> String {
        let s = self.state.borrow();
        s.library.title(s.profile, dates::stamp)
    }

    pub fn is_saved(&self) -> bool {
        let s = self.state.borrow();
        s.library.is_saved(s.profile)
    }

    pub fn play_round(&self) {
        self.act(|s| {
            if s.is_playing() {
                s.halt();
            } else if s.take.is_some() && !s.is_recording() {
                s.play_round();
            }
        });
    }

    pub fn name_row(&self, tag: usize) {
        self.list.show_naming(tag, &self.state.borrow());
    }

    pub fn stop_naming(&self) {
        self.list.show_rows(&self.state.borrow());
    }

    pub fn name_typed(&self) {
        self.list.show_name(&self.state.borrow().library);
    }

    pub fn keep_name(&self) {
        let Some((row, name)) = self.list.named() else {
            return;
        };
        let kept = {
            let s = &mut *self.state.borrow_mut();
            match row.kind {
                Kind::Named(id) => s.library.rename(id, &name),
                _ => s.library.save(&name, row.profile, s.profile, dates::now()),
            }
        };
        if kept {
            self.list.rearrange(&self.state.borrow(), Some(row.profile));
            self.render();
        }
    }

    pub fn release_row(&self, tag: usize) {
        let Some(row) = self.list.row(tag) else {
            return;
        };
        if let Kind::Named(id) = row.kind {
            self.state.borrow_mut().library.release(id, dates::now());
            self.list.rearrange(&self.state.borrow(), Some(row.profile));
            self.render();
        }
    }

    pub fn show_shelves(&self, copying: bool) {
        let s = self.state.borrow();
        if copying {
            self.list.show_shelves(&s);
        } else {
            self.list.show_rows(&s);
        }
    }

    pub fn copy_row(&self, tag: usize) {
        let Some(row) = self.list.borrowed(tag) else {
            return;
        };
        if !row.profile.sounds_like(self.profile()) {
            let copied = Row {
                base: Base::Settings(row.profile),
                ..row.clone()
            };
            self.take(&copied, motion(CHANGE));
            self.state.borrow_mut().library.borrowed = Some((row.profile, row.suggestion));
        }
        self.list.rearrange(&self.state.borrow(), Some(row.profile));
    }
}

#[cfg(test)]
mod tests;
