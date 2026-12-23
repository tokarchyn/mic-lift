use crate::dsp::{Processor, Settings, db};
use std::{array, ops::Range, sync::Arc, thread};

pub const MAX_CHOICES: usize = 6;
pub const SECTIONS: usize = 6;
const PAUSE: usize = 2;
const SHORT: usize = 3;
const SPEECH: [usize; 4] = [1, SHORT, 4, 5];
pub const CLIP: f32 = -1.0;
pub const NOISY: f32 = -48.0;
const LOUD_WARNING: f32 = -9.0;
const STRONGEST_BOOST: (f32, f32) = (12.0, 60.0);
const BOOST_STEPS: usize = 2 * MAX_CHOICES - 1;
const FLOOR_LIMITS: (f32, f32) = (-90.0, -30.0);
const FLOOR_ABOVE_ROOM: f32 = 3.0;
const FLOOR_BELOW_QUIET: f32 = 18.0;
const FLOOR_RAISES: [f32; 5] = [0.0, 2.0, 4.0, 6.0, 8.0];
const NEAR_ROOM: f32 = 6.0;
const SETTLE_WINDOWS: usize = 2;
const MAX_NOISE_LIFT: f32 = 3.0;
const MAX_REDUCTION: f32 = 3.0;

const GRACE: f64 = 0.5;
pub const ROOM_SECONDS: f64 = 3.0;
const SPEECH_SECONDS: f64 = 2.5;
const LOUD_SECONDS: f64 = 0.6;
const SHORT_WORDS: usize = 3;
const WORD_SECONDS: f64 = 0.1;
const WORD_PAUSE: f64 = 0.2;
const END_PAUSE: f64 = 0.6;
const REPEAT_PAUSE: f64 = 1.2;
const MIN_ATTEMPT: f64 = 0.25;
const OVERTIME: f64 = 8.0;
const SILENT_WARNING: f64 = 5.0;
const LEAD_IN: f64 = 0.4;
const PAUSE_SECONDS: f64 = 2.0;
const DECAY: f32 = 1.5;
const SOUND_JUMP: f32 = 12.0;
const DIGITAL_SILENCE: f32 = -70.0;
pub const WINDOW_SECONDS: f64 = 0.05;
const AUDIBLE_DIFFERENCE: f32 = 0.5;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Step {
    Room,
    Normal,
    Short,
    Quiet,
    Loud,
}

impl Step {
    pub const ALL: [Self; 5] = [
        Self::Room,
        Self::Normal,
        Self::Short,
        Self::Quiet,
        Self::Loud,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Room => "Room",
            Self::Normal => "Normal",
            Self::Short => "Short",
            Self::Quiet => "Quiet",
            Self::Loud => "Loud",
        }
    }

    pub fn instruction(self) -> &'static str {
        match self {
            Self::Room => "When recording starts",
            Self::Normal => "Use your usual voice",
            Self::Short => "Pause after each word",
            Self::Quiet => "Speak softly",
            Self::Loud => "Speak with energy",
        }
    }

    pub fn phrase(self) -> &'static str {
        match self {
            Self::Room => "Stay quiet for 3 seconds",
            Self::Normal => {
                "“Hi everyone, can you hear me okay? I’ll share my screen in a second.”"
            }
            Self::Short => "“Bat. Dead. Cap.”",
            Self::Quiet => "“Sorry, give me a moment, I’m looking for that file.”",
            Self::Loud => "“Yes, great job!”",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tone {
    Neutral,
    Good,
    Warning,
    Danger,
}

#[derive(Clone, Debug)]
pub struct Feedback {
    pub tone: Tone,
    pub message: &'static str,
    pub progress: f32,
    pub done: bool,
}

impl Feedback {
    pub fn idle() -> Self {
        Self {
            tone: Tone::Neutral,
            message: "",
            progress: 0.0,
            done: false,
        }
    }
}

pub struct Take {
    samples: Vec<f32>,
    level: f32,
}

struct Tick {
    start: usize,
    rms: f32,
    envelope: f32,
    voiced: bool,
    counted: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct Levels {
    pub room: f32,
    pub normal: f32,
    pub quiet: f32,
    pub loud: f32,
}

impl Levels {
    pub fn advice(&self) -> String {
        let mut notes = vec![];
        if self.room > NOISY {
            notes.push("Your room is noisy, so a strong boost lifts the noise too.");
        }
        if self.normal - self.room < 20.0 {
            notes.push(
                "Your voice is close to the room noise. Moving the mic closer helps more than any setting.",
            );
        }
        if self.loud > LOUD_WARNING {
            notes.push(
                "Your loud voice comes close to the microphone’s limit. Lowering the transmitter gain a step leaves more room.",
            );
        }
        if notes.is_empty() {
            notes.push("Listen for clear words and quiet pauses when you compare.");
        }
        notes.join(" ")
    }

    fn boosts(&self, goal: f32) -> [f32; BOOST_STEPS] {
        let (min, max) = STRONGEST_BOOST;
        let step = (goal - self.quiet).clamp(min, max) / (BOOST_STEPS + 1) as f32;
        array::from_fn(|i| (step * (i + 2) as f32).round())
    }

    fn floors(&self) -> [f32; FLOOR_RAISES.len()] {
        let (min, max) = FLOOR_LIMITS;
        let lowest = (self.room + FLOOR_ABOVE_ROOM).max(self.quiet - FLOOR_BELOW_QUIET);
        FLOOR_RAISES.map(|raise| (lowest + raise).round().clamp(min, max))
    }
}

fn scaled(frame: usize, from: f64, to: f64) -> usize {
    (frame as f64 * to / from).round() as usize
}

pub fn resample(source: &[f32], from: f64, to: f64) -> Vec<f32> {
    if from == to {
        return source.to_vec();
    }
    let step = from / to;
    let last = source.len().saturating_sub(1);
    (0..scaled(source.len(), from, to))
        .map(|i| {
            let position = i as f64 * step;
            let j = (position as usize).min(last);
            let a = source[j];
            let b = source.get(j + 1).copied().unwrap_or(a);
            a + (b - a) * (position - j as f64) as f32
        })
        .collect()
}

#[derive(Clone)]
pub struct TestClip {
    pub samples: Vec<f32>,
    pub rate: f64,
    pub pause: Range<usize>,
    pub quiet_start: usize,
    pub loud_start: usize,
}

impl TestClip {
    pub fn resample(&self, rate: f64) -> Self {
        let scale = |i| scaled(i, self.rate, rate);
        Self {
            samples: resample(&self.samples, self.rate, rate),
            rate,
            pause: scale(self.pause.start)..scale(self.pause.end),
            quiet_start: scale(self.quiet_start),
            loud_start: scale(self.loud_start),
        }
    }
}

pub struct Guide {
    rate: f64,
    takes: [Option<Take>; Step::ALL.len()],
    step: Option<Step>,
    samples: Vec<f32>,
    ticks: Vec<Tick>,
    envelope: f32,
    window: usize,
    counted: f64,
    words: usize,
    word: f64,
    pause: f64,
    overtime: f64,
    heard: f64,
    alert: f64,
}

impl Guide {
    pub fn new(rate: f64) -> Self {
        Self {
            rate,
            takes: Default::default(),
            step: None,
            samples: vec![],
            ticks: vec![],
            envelope: -120.0,
            window: 0,
            counted: 0.0,
            words: 0,
            word: 0.0,
            pause: 0.0,
            overtime: 0.0,
            heard: 0.0,
            alert: 0.0,
        }
    }

    pub fn rate(&self) -> f64 {
        self.rate
    }

    pub fn step(&self) -> Option<Step> {
        self.step
    }

    pub fn level(&self, step: Step) -> Option<f32> {
        self.takes[step as usize].as_ref().map(|take| take.level)
    }

    pub fn has_takes(&self) -> bool {
        self.takes.iter().any(Option::is_some)
    }

    pub fn next(&self) -> Option<Step> {
        Step::ALL
            .into_iter()
            .find(|&step| self.takes[step as usize].is_none())
    }

    pub fn levels(&self) -> Option<Levels> {
        Some(Levels {
            room: self.level(Step::Room)?,
            normal: self.level(Step::Normal)?,
            quiet: self.level(Step::Quiet)?,
            loud: self.level(Step::Loud)?,
        })
    }

    pub fn begin(&mut self, step: Step) {
        *self = Self {
            takes: std::mem::take(&mut self.takes),
            step: Some(step),
            ..Self::new(self.rate)
        };
    }

    pub fn stop(&mut self) {
        self.step = None;
        self.samples.clear();
        self.ticks.clear();
    }

    fn zone(&self, step: Step) -> Option<(f32, f32)> {
        let room = self.level(Step::Room);
        let normal = self.level(Step::Normal);
        Some(match step {
            Step::Room => (-90.0, NOISY),
            Step::Normal | Step::Short => (room? + 10.0, CLIP),
            Step::Quiet => {
                let lo = room? + 5.0;
                (lo, normal.map_or(CLIP, |n| (n - 4.0).max(lo + 1.0)))
            }
            Step::Loud => {
                let lo = match normal {
                    Some(n) => n + 4.0,
                    None => room? + 8.0,
                };
                (lo, CLIP)
            }
        })
    }

    pub fn feed(&mut self, chunk: &[f32]) -> Feedback {
        let Some(step) = self.step.filter(|_| !chunk.is_empty()) else {
            return Feedback::idle();
        };
        let start = self.samples.len();
        self.samples.extend_from_slice(chunk);
        let seconds = chunk.len() as f64 / self.rate;
        let power = chunk.iter().map(|x| x * x).sum::<f32>() / chunk.len() as f32;
        let rms = db(power.sqrt());
        let peak = db(chunk.iter().fold(0.0_f32, |m, x| m.max(x.abs())));
        self.envelope = rms.max(self.envelope - DECAY);
        self.alert = (self.alert - seconds).max(0.0);
        if (start as f64) < GRACE * self.rate {
            return Feedback {
                tone: Tone::Neutral,
                message: "Get ready…",
                progress: 0.0,
                done: false,
            };
        }
        match step {
            Step::Room => self.room(start, rms),
            _ => self.speech(step, start, rms, peak, seconds),
        }
    }

    fn room(&mut self, start: usize, rms: f32) -> Feedback {
        let quiet = &self.ticks[self.window..];
        let low = quiet.iter().map(|t| t.rms).fold(f32::INFINITY, f32::min);
        let high = quiet
            .iter()
            .map(|t| t.rms)
            .fold(f32::NEG_INFINITY, f32::max);
        if rms > (low + SOUND_JUMP).max(DIGITAL_SILENCE) {
            self.window = self.ticks.len() + 1;
            self.alert = 1.0;
        } else if high > (rms + SOUND_JUMP).max(DIGITAL_SILENCE) {
            self.window = self.ticks.len();
        }
        self.ticks.push(Tick {
            start,
            rms,
            envelope: self.envelope,
            voiced: false,
            counted: true,
        });
        let begin = self
            .ticks
            .get(self.window)
            .map_or(self.samples.len(), |t| t.start);
        let seconds = (self.samples.len() - begin) as f64 / self.rate;
        let done = seconds >= ROOM_SECONDS;
        if done {
            let level = median(self.ticks[self.window..].iter().map(|t| t.rms));
            self.finish(Step::Room, begin, level);
        }
        let (tone, message) = if done {
            (Tone::Good, "Got it")
        } else if self.alert > 0.0 {
            (Tone::Warning, "Noise detected · Restarting")
        } else if rms > NOISY {
            (Tone::Warning, "Background noise detected")
        } else {
            (Tone::Neutral, "Measuring the room…")
        };
        Feedback {
            tone,
            message,
            progress: (seconds / ROOM_SECONDS).min(1.0) as f32,
            done,
        }
    }

    fn speech(&mut self, step: Step, start: usize, rms: f32, peak: f32, seconds: f64) -> Feedback {
        let room = self.level(Step::Room).unwrap_or(DIGITAL_SILENCE);
        let zone = self.zone(step).unwrap_or((room + 8.0, CLIP));
        let (lo, hi) = zone;
        let threshold = room + if step == Step::Quiet { 5.0 } else { 8.0 };
        let envelope = self.envelope;
        let voiced = rms >= threshold;
        if peak >= CLIP {
            self.alert = 1.5;
        }
        let counted = voiced && peak < CLIP && (lo..=hi).contains(&envelope);
        if counted {
            self.counted += seconds;
            let started = self.word < WORD_SECONDS;
            self.word += seconds;
            self.words += usize::from(started && self.word >= WORD_SECONDS);
        }
        // Speech outside the target range is still an attempt. Time the
        // gap from the last voiced chunk, independent of the meter decay.
        if voiced {
            self.heard += seconds;
            self.pause = 0.0;
        } else {
            self.pause += seconds;
            if self.pause >= WORD_PAUSE {
                self.word = 0.0;
            }
        }
        let progress = match step {
            Step::Short => self.words as f64 / SHORT_WORDS as f64,
            Step::Loud => self.counted / LOUD_SECONDS,
            _ => self.counted / SPEECH_SECONDS,
        };
        let enough = progress >= 1.0;
        if enough {
            self.overtime += seconds;
        }
        self.ticks.push(Tick {
            start,
            rms,
            envelope,
            voiced,
            counted,
        });
        let done = enough && (self.pause >= END_PAUSE || self.overtime >= OVERTIME);
        if done {
            let first = self
                .ticks
                .iter()
                .find(|t| t.voiced)
                .map_or(start, |t| t.start);
            let begin = first
                .saturating_sub((LEAD_IN * self.rate) as usize)
                .max(self.ticks[0].start);
            let level = median(self.ticks.iter().filter(|t| t.counted).map(|t| t.envelope));
            self.finish(step, begin, level);
        }
        let (tone, message) = if done {
            (Tone::Good, "Got it")
        } else if self.alert > 0.0 {
            (Tone::Danger, "Clipping · Lower your microphone gain")
        } else if enough {
            (Tone::Good, "Got it. Finish your sentence.")
        } else if self.heard >= MIN_ATTEMPT && self.pause >= REPEAT_PAUSE {
            let again = match (step, self.words) {
                (Step::Short, 0) => "Please say the words again",
                (Step::Short, 1) => "Two more words, one at a time",
                (Step::Short, _) => "One more word",
                _ => "Please read the sentence again",
            };
            (Tone::Warning, again)
        } else if self.pause > SILENT_WARNING {
            (Tone::Warning, "No voice detected · Check your microphone")
        } else if envelope < threshold {
            (Tone::Neutral, "Listening…")
        } else if envelope < lo {
            let louder = if step == Step::Loud {
                "Louder, with more energy"
            } else {
                "A little louder"
            };
            (Tone::Warning, louder)
        } else if envelope > hi {
            let softer = if step == Step::Quiet {
                "Softer than your normal voice"
            } else {
                "Too loud. Ease off a little."
            };
            (Tone::Warning, softer)
        } else if step == Step::Normal && envelope < room + 20.0 {
            (Tone::Warning, "Try moving closer to the microphone")
        } else {
            (Tone::Good, "Good. Keep going.")
        };
        Feedback {
            tone,
            message,
            progress: progress.min(1.0) as f32,
            done,
        }
    }

    // A fixed window keeps the live trace moving at a steady speed as the
    // first few seconds arrive. Use the existing meter ticks, not raw samples.
    pub fn recent_levels(&self) -> [f32; 60] {
        let mut levels = [-120.; 60];
        for (level, tick) in levels.iter_mut().rev().zip(self.ticks.iter().rev()) {
            *level = tick.rms;
        }
        levels
    }

    fn finish(&mut self, step: Step, begin: usize, level: f32) {
        let samples = self.samples.split_off(begin);
        self.takes[step as usize] = Some(Take { samples, level });
        self.stop();
    }

    pub fn test_clip(&self) -> Option<TestClip> {
        let take = |step: Step| self.takes[step as usize].as_ref();
        let (room, normal, short, quiet, loud) = (
            take(Step::Room)?,
            take(Step::Normal)?,
            take(Step::Short)?,
            take(Step::Quiet)?,
            take(Step::Loud)?,
        );
        let pause = ((PAUSE_SECONDS * self.rate) as usize).min(room.samples.len());
        let mut samples = normal.samples.clone();
        let start = samples.len();
        samples.extend_from_slice(&room.samples[..pause]);
        let end = samples.len();
        samples.extend_from_slice(&short.samples);
        let quiet_start = samples.len();
        samples.extend_from_slice(&quiet.samples);
        let loud_start = samples.len();
        samples.extend_from_slice(&loud.samples);
        Some(TestClip {
            samples,
            rate: self.rate,
            pause: start..end,
            quiet_start,
            loud_start,
        })
    }
}

fn percentile(values: impl Iterator<Item = f32>, q: f32) -> f32 {
    let mut values: Vec<f32> = values.collect();
    if values.is_empty() {
        return -120.0;
    }
    values.sort_by(f32::total_cmp);
    values[((values.len() - 1) as f32 * q).round() as usize]
}

fn median(values: impl Iterator<Item = f32>) -> f32 {
    percentile(values, 0.5)
}

pub struct Rendered {
    pub samples: Vec<f32>,
    pub limiting: Vec<f32>,
}

pub fn render(samples: &[f32], rate: f64, settings: Settings, window: usize) -> Rendered {
    let mut processor = Processor::new(rate, settings);
    let mut output = Vec::with_capacity(samples.len());
    let mut limiting = vec![];
    for chunk in samples.chunks(window.max(1)) {
        output.extend(chunk.iter().map(|&x| processor.process(x)));
        let peaks = std::mem::take(&mut processor.peaks);
        limiting.push(-db(1.0 - peaks.reduction));
    }
    Rendered {
        samples: output,
        limiting,
    }
}

pub fn bars(values: &[f32], count: usize) -> Vec<f32> {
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

pub fn windows(samples: &[f32], size: usize) -> Vec<f32> {
    samples
        .chunks(size.max(1))
        .map(|w| db((w.iter().map(|x| x * x).sum::<f32>() / w.len() as f32).sqrt()))
        .collect()
}

fn sounds_same(a: &[f32], b: &[f32]) -> bool {
    a.iter()
        .zip(b)
        .all(|(x, y)| (x - y).abs() < AUDIBLE_DIFFERENCE || x.max(*y) < DIGITAL_SILENCE)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Phase {
    Explore,
    Refine,
    Decide,
    Review,
}

#[derive(Clone)]
pub struct Variant {
    pub name: String,
    pub settings: Option<Settings>,
    pub samples: Arc<Vec<f32>>,
    pub levels: Vec<f32>,
    pub limiting: Vec<f32>,
    // Typical speech levels and steady room noise, measured after processing.
    signature: [f32; SECTIONS - 1],
}

impl Variant {
    pub fn reduction(&self) -> f32 {
        self.limiting.iter().copied().fold(0., f32::max)
    }

    fn delta(&self, other: &Self) -> f32 {
        self.signature
            .iter()
            .zip(other.signature)
            .map(|(x, y)| (x - y).abs())
            .fold(0., f32::max)
    }

    fn named(mut self, name: &str) -> Self {
        self.name = name.to_owned();
        self
    }
}

#[derive(Clone)]
pub struct Round {
    pub phase: Phase,
    pub cards: Vec<Variant>,
    pub original: Variant,
    pub rate: f64,
    pub sections: [Range<usize>; SECTIONS],
    room: f32,
    // Positions along the line between the two favorites. Retain the position
    // even if a duplicate or poor intermediate version was skipped.
    positions: Vec<u8>,
}

fn spread(count: usize) -> impl Iterator<Item = usize> {
    let shown = count.min(MAX_CHOICES);
    let gaps = shown.saturating_sub(1).max(1);
    (0..shown).map(move |i| (i * (count - 1) + gaps / 2) / gaps)
}

fn between(a: Settings, b: Settings, sixths: u8) -> Settings {
    let mix = |x: f32, y: f32| (x + (y - x) * f32::from(sixths) / 6.).round();
    Settings {
        boost_tenths: mix(a.boost_tenths.into(), b.boost_tenths.into()) as u16,
        floor: mix(a.floor.into(), b.floor.into()) as i8,
        goal: mix(a.goal.into(), b.goal.into()) as i8,
        ..a
    }
}

impl Round {
    fn measure(&self, levels: &[f32]) -> [f32; SECTIONS - 1] {
        let size = (self.rate * WINDOW_SECONDS) as usize;
        array::from_fn(|i| {
            let section = i + 1;
            let span = &self.sections[section];
            // Let gain from normal speech decay before measuring the pause.
            let settle = if section == PAUSE { 4 } else { 0 };
            let start = (span.start / size + settle).min(levels.len());
            let end = (span.end / size).clamp(start, levels.len());
            let typical = match section {
                PAUSE => 0.5,
                SHORT => 0.9,
                _ => 0.75,
            };
            percentile(levels[start..end].iter().copied(), typical)
        })
    }

    fn process(&self, settings: Settings) -> Variant {
        let window = (self.rate * WINDOW_SECONDS) as usize;
        let output = render(&self.original.samples, self.rate, settings, window);
        let levels = windows(&output.samples, window);
        Variant {
            name: String::new(),
            settings: Some(settings),
            samples: Arc::new(output.samples),
            signature: self.measure(&levels),
            levels,
            limiting: output.limiting,
        }
    }

    fn acceptable(&self, v: &Variant) -> bool {
        self.noise_lift(v) <= MAX_NOISE_LIFT && v.reduction() <= MAX_REDUCTION
    }

    fn noise_lift(&self, v: &Variant) -> f32 {
        let original = &self.original.levels;
        let near_room = |level: &f32| (level - self.room).abs() <= NEAR_ROOM;
        let lifts = original
            .windows(SETTLE_WINDOWS + 1)
            .zip(v.levels.windows(SETTLE_WINDOWS + 1))
            .filter(|(before, _)| before.iter().all(near_room))
            .map(|(before, after)| after[SETTLE_WINDOWS] - before[SETTLE_WINDOWS]);
        percentile(lifts, 0.95)
    }

    fn room_while_speaking(&self) -> f32 {
        let size = (self.rate * WINDOW_SECONDS) as usize;
        SPEECH
            .map(|take| {
                let span = &self.sections[take];
                let levels = &self.original.levels[span.start / size..span.end / size];
                percentile(levels.iter().copied(), 0.05)
            })
            .into_iter()
            .fold(f32::INFINITY, f32::min)
    }

    fn cleanest(&self, settings: Settings, floors: &[f32]) -> Option<Variant> {
        floors
            .iter()
            .map(|&floor| {
                self.process(Settings {
                    floor: floor as i8,
                    ..settings
                })
            })
            .find(|v| self.acceptable(v))
    }

    pub fn explore(clip: TestClip, levels: Levels, base: Settings) -> Result<Self, String> {
        let rate = clip.rate;
        let n = clip.samples.len();
        let pause = clip.pause;
        let mut round = Self {
            original: Variant {
                name: "Original".into(),
                settings: None,
                signature: [0.; SECTIONS - 1],
                levels: windows(&clip.samples, (rate * WINDOW_SECONDS) as usize),
                samples: Arc::new(clip.samples),
                limiting: vec![],
            },
            sections: [
                0..n,
                0..pause.start,
                pause.clone(),
                pause.end..clip.quiet_start,
                clip.quiet_start..clip.loud_start,
                clip.loud_start..n,
            ],
            room: levels.room,
            rate,
            phase: Phase::Explore,
            cards: vec![],
            positions: vec![],
        };
        round.original.signature = round.measure(&round.original.levels);
        round.room = levels.room.max(round.room_while_speaking());
        let levels = Levels {
            room: round.room,
            ..levels
        };
        let floors = levels.floors();
        let mut pool: Vec<Variant> = vec![];
        for batch in levels.boosts(base.goal.into()).chunks(4) {
            let measured = thread::scope(|scope| {
                let (round, floors) = (&round, &floors);
                let jobs: Vec<_> = batch
                    .iter()
                    .map(|&boost| {
                        let settings = Settings {
                            smart: true,
                            boost_tenths: (boost * 10.) as u16,
                            ..base
                        };
                        scope.spawn(move || {
                            let mut v = round.cleanest(settings, floors)?;
                            v.samples = Arc::default();
                            Some(v)
                        })
                    })
                    .collect();
                jobs.into_iter()
                    .filter_map(|j| j.join().unwrap())
                    .collect::<Vec<_>>()
            });
            for v in measured {
                if !pool
                    .iter()
                    .any(|other| sounds_same(&v.levels, &other.levels))
                {
                    pool.push(v);
                }
            }
        }
        if pool.is_empty() {
            return Err("All samples boost noise or limit too heavily. Check the mic level and record again.".into());
        }
        round.cards = spread(pool.len())
            .enumerate()
            .map(|(i, chosen)| {
                let name = format!("Sample {}", (b'A' + i as u8) as char);
                round.process(pool[chosen].settings.unwrap()).named(&name)
            })
            .collect();
        Ok(round)
    }

    pub fn required(&self) -> usize {
        if self.phase == Phase::Explore {
            self.cards.len().min(2)
        } else {
            1
        }
    }

    pub fn advance(&self, picks: &[usize]) -> Self {
        let mut next = self.clone();
        let picked = &self.cards[picks[0]];
        let review = |next: &mut Self| {
            next.phase = Phase::Review;
            next.cards = vec![self.original.clone(), picked.clone().named("Your sound")];
        };
        match self.phase {
            Phase::Explore if picks.len() == 2 => {
                let other = &self.cards[picks[1]];
                next.phase = Phase::Refine;
                next.cards = vec![picked.clone()];
                next.positions = vec![0];
                for pos in [2, 4] {
                    let settings = between(picked.settings.unwrap(), other.settings.unwrap(), pos);
                    let v = self.process(settings);
                    if self.acceptable(&v)
                        && !next
                            .cards
                            .iter()
                            .chain([other])
                            .any(|c| sounds_same(&v.levels, &c.levels))
                    {
                        let name = if pos == 2 { &picked.name } else { &other.name };
                        next.cards.push(
                            v.named(&format!("Closer to {}", name.trim_start_matches("Sample "))),
                        );
                        next.positions.push(pos);
                    }
                }
                next.cards.push(other.clone());
                next.positions.push(6);
            }
            Phase::Refine => {
                let a = self.cards[0].settings.unwrap();
                let b = self.cards.last().unwrap().settings.unwrap();
                let alternative = self
                    .positions
                    .windows(2)
                    .map(|pair| self.process(between(a, b, (pair[0] + pair[1]) / 2)))
                    .filter(|v| self.acceptable(v) && picked.delta(v) >= 0.75)
                    .min_by(|x, y| picked.delta(x).total_cmp(&picked.delta(y)));
                if let Some(v) = alternative {
                    next.phase = Phase::Decide;
                    next.cards = vec![picked.clone().named("Your pick"), v.named("Alternative")];
                } else {
                    review(&mut next)
                }
            }
            _ => review(&mut next),
        }
        next
    }
}

#[cfg(test)]
mod tests;
