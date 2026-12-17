use crate::dsp::{Processor, Settings, db};
use std::{array, ops::Range, sync::Arc, thread};

pub const MAX_CHOICES: usize = 6;
pub const CLIP: f32 = -1.0;
pub const NOISY: f32 = -48.0;
const LOUD_WARNING: f32 = -9.0;
const BOOST_LIMITS: (f32, f32) = (0.0, 60.0);
const FLOOR_LIMITS: (f32, f32) = (-90.0, -30.0);
const FIRST_SPAN: f32 = 12.0;

const GRACE: f64 = 0.5;
const ROOM_SECONDS: f64 = 3.0;
const SPEECH_SECONDS: f64 = 2.5;
const END_PAUSE: f64 = 0.6;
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
    Quiet,
    Loud,
}

impl Step {
    pub const ALL: [Self; 4] = [Self::Room, Self::Normal, Self::Quiet, Self::Loud];

    pub fn name(self) -> &'static str {
        match self {
            Self::Room => "Room",
            Self::Normal => "Normal",
            Self::Quiet => "Quiet",
            Self::Loud => "Loud",
        }
    }

    pub fn instruction(self) -> &'static str {
        match self {
            Self::Room => "Stay silent for 3 seconds",
            Self::Normal => "Read this in your usual call voice",
            Self::Quiet => "Now say this softly, as if leaning back",
            Self::Loud => "Now say this with energy, as if laughing",
        }
    }

    pub fn phrase(self) -> &'static str {
        match self {
            Self::Room => "Don’t speak or type. Mic Lift is measuring the room.",
            Self::Normal => {
                "“Hi everyone, can you hear me okay? I’ll share my screen in a second.”"
            }
            Self::Quiet => "“Sorry, give me a moment, I’m looking for that file.”",
            Self::Loud => "“Yes, that’s exactly it, great job everyone!”",
        }
    }

    pub fn note(self) -> &'static str {
        match self {
            Self::Room => "Only steady quiet counts. The step starts over if Mic Lift hears sound.",
            Self::Normal => {
                "Speak as you would in a call. Only speech inside the green zone counts."
            }
            Self::Quiet => {
                "Softer than your normal voice, but still clearly speaking. Only speech inside the green zone counts."
            }
            Self::Loud => {
                "Louder than your normal voice, without shouting into the mic. Only speech inside the green zone counts."
            }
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
    pub level: f32,
    pub zone: Option<(f32, f32)>,
    pub tone: Tone,
    pub message: &'static str,
    pub progress: f32,
    pub done: bool,
}

impl Feedback {
    pub fn idle() -> Self {
        Self {
            level: -120.0,
            zone: None,
            tone: Tone::Neutral,
            message: "",
            progress: 0.0,
            done: false,
        }
    }
}

pub struct Take {
    samples: Vec<f32>,
    waveform: Vec<f32>,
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
}

#[derive(Clone)]
pub struct TestClip {
    pub samples: Vec<f32>,
    pub rate: f64,
    pub pause: Range<usize>,
    pub loud_start: usize,
}

impl TestClip {
    pub fn resample(&self, rate: f64) -> Self {
        if rate == self.rate {
            return self.clone();
        }
        let step = self.rate / rate;
        let scale = |i: usize| (i as f64 / step).round() as usize;
        let source = &self.samples;
        let last = source.len().saturating_sub(1);
        let samples = (0..scale(source.len()))
            .map(|i| {
                let position = i as f64 * step;
                let j = (position as usize).min(last);
                let a = source[j];
                let b = source.get(j + 1).copied().unwrap_or(a);
                a + (b - a) * (position - j as f64) as f32
            })
            .collect();
        Self {
            samples,
            rate,
            pause: scale(self.pause.start)..scale(self.pause.end),
            loud_start: scale(self.loud_start),
        }
    }
}

pub struct Guide {
    rate: f64,
    takes: [Option<Take>; 4],
    step: Option<Step>,
    samples: Vec<f32>,
    ticks: Vec<Tick>,
    envelope: f32,
    window: usize,
    counted: f64,
    pause: f64,
    overtime: f64,
    idle: f64,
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
            pause: 0.0,
            overtime: 0.0,
            idle: 0.0,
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

    pub fn waveform(&self, step: Step) -> &[f32] {
        self.takes[step as usize]
            .as_ref()
            .map_or(&[], |t| &t.waveform)
    }

    pub fn has_takes(&self) -> bool {
        self.takes.iter().any(Option::is_some)
    }

    pub fn next(&self) -> Option<Step> {
        Step::ALL
            .into_iter()
            .find(|&step| self.takes[step as usize].is_none())
    }

    pub fn complete(&self) -> bool {
        self.next().is_none()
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

    pub fn zone(&self, step: Step) -> Option<(f32, f32)> {
        let room = self.level(Step::Room);
        let normal = self.level(Step::Normal);
        Some(match step {
            Step::Room => (-90.0, NOISY),
            Step::Normal => (room? + 10.0, CLIP),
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
                level: self.envelope,
                zone: self.zone(step),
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
        let zone = self.zone(Step::Room);
        if done {
            let level = median(self.ticks[self.window..].iter().map(|t| t.rms));
            self.finish(Step::Room, begin, level);
        }
        let (tone, message) = if done {
            (Tone::Good, "Got it")
        } else if self.alert > 0.0 {
            (Tone::Warning, "Mic Lift hears sound. Stay silent.")
        } else if rms > NOISY {
            (Tone::Warning, "Your room is noisy. Keep still anyway.")
        } else {
            (Tone::Neutral, "Measuring the room…")
        };
        Feedback {
            level: self.envelope,
            zone,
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
        }
        self.idle = if envelope >= threshold {
            0.0
        } else {
            self.idle + seconds
        };
        let enough = self.counted >= SPEECH_SECONDS;
        if enough {
            self.overtime += seconds;
            self.pause = if voiced { 0.0 } else { self.pause + seconds };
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
            (
                Tone::Danger,
                "Too loud for the microphone. Lower the transmitter gain.",
            )
        } else if enough {
            (Tone::Good, "Got it. Finish your sentence.")
        } else if self.idle > SILENT_WARNING {
            (
                Tone::Warning,
                "Mic Lift doesn’t hear you. Check that the transmitter is on.",
            )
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
            (
                Tone::Warning,
                "That counts, but your voice is close to the room noise.",
            )
        } else {
            (Tone::Good, "Good. Keep going.")
        };
        Feedback {
            level: envelope,
            zone: Some(zone),
            tone,
            message,
            progress: (self.counted / SPEECH_SECONDS).min(1.0) as f32,
            done,
        }
    }

    fn finish(&mut self, step: Step, begin: usize, level: f32) {
        let samples = self.samples.split_off(begin);
        let len = if step == Step::Room {
            (PAUSE_SECONDS * self.rate) as usize
        } else {
            samples.len()
        };
        self.takes[step as usize] = Some(Take {
            waveform: windows(
                &samples[..len.min(samples.len())],
                (WINDOW_SECONDS * self.rate) as usize,
            ),
            samples,
            level,
        });
        self.stop();
    }

    pub fn test_clip(&self) -> Option<TestClip> {
        let take = |step: Step| self.takes[step as usize].as_ref();
        let (room, normal, quiet, loud) = (
            take(Step::Room)?,
            take(Step::Normal)?,
            take(Step::Quiet)?,
            take(Step::Loud)?,
        );
        let pause = ((PAUSE_SECONDS * self.rate) as usize).min(room.samples.len());
        let mut samples = normal.samples.clone();
        let start = samples.len();
        samples.extend_from_slice(&room.samples[..pause]);
        let end = samples.len();
        samples.extend_from_slice(&quiet.samples);
        let loud_start = samples.len();
        samples.extend_from_slice(&loud.samples);
        Some(TestClip {
            samples,
            rate: self.rate,
            pause: start..end,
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

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Axis {
    pub lo: f32,
    pub hi: f32,
}

impl Axis {
    fn new(a: f32, b: f32, span: f32, (min, max): (f32, f32)) -> Self {
        let (mut lo, mut hi) = (a.min(b).round(), a.max(b).round());
        if hi - lo < span {
            lo = ((lo + hi) / 2.0).round() - (span / 2.0).round();
            hi = lo + span;
        }
        if lo < min {
            hi += min - lo;
            lo = min;
        }
        if hi > max {
            lo = (lo - (hi - max)).max(min);
            hi = max;
        }
        Self { lo, hi }
    }

    pub fn values(self) -> [f32; 3] {
        [self.lo, ((self.lo + self.hi) / 2.0).round(), self.hi]
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Grid {
    pub boost: Axis,
    pub floor: Axis,
}

impl Grid {
    pub fn first(levels: &Levels, goal: f32) -> Self {
        Self {
            boost: Axis::new(
                goal - levels.normal - 6.0,
                goal - levels.quiet + 6.0,
                FIRST_SPAN,
                BOOST_LIMITS,
            ),
            floor: Axis::new(
                levels.room - 3.0,
                levels.quiet - 3.0,
                FIRST_SPAN,
                FLOOR_LIMITS,
            ),
        }
    }

    pub fn boosts(&self) -> [f32; 3] {
        let [lo, mid, hi] = self.boost.values();
        [hi, mid, lo]
    }

    pub fn floors(&self) -> [f32; 3] {
        self.floor.values()
    }

    pub fn cells(&self) -> [(f32, f32); 9] {
        let (boosts, floors) = (self.boosts(), self.floors());
        array::from_fn(|i| (boosts[i / 3], floors[i % 3]))
    }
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

fn windows(samples: &[f32], size: usize) -> Vec<f32> {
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
    signature: [f32; 4],
}

impl Variant {
    pub fn reduction(&self) -> f32 {
        self.limiting.iter().copied().fold(0., f32::max)
    }

    fn distance(&self, other: &Self) -> f32 {
        self.signature
            .iter()
            .zip(other.signature)
            .map(|(x, y)| (x - y).powi(2))
            .sum()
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
    pub sections: [Range<usize>; 5],
    // Positions along the line between the two favorites. Retain the position
    // even if a duplicate or poor intermediate version was skipped.
    positions: Vec<u8>,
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
    fn measure(&self, levels: &[f32]) -> [f32; 4] {
        let size = (self.rate * WINDOW_SECONDS) as usize;
        array::from_fn(|i| {
            let span = &self.sections[i + 1];
            // Let gain from normal speech decay before measuring the pause.
            let start = (span.start / size + if i == 1 { 4 } else { 0 }).min(levels.len());
            let end = (span.end / size).clamp(start, levels.len());
            percentile(
                levels[start..end].iter().copied(),
                if i == 1 { 0.5 } else { 0.75 },
            )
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
        v.signature[1] <= self.original.signature[1] + 6. && v.reduction() <= 3.
    }

    pub fn explore(clip: TestClip, levels: Levels, base: Settings) -> Result<Self, String> {
        let grid = Grid::first(&levels, base.goal.into());
        let rate = clip.rate;
        let n = clip.samples.len();
        let pause = clip.pause;
        let mut round = Self {
            original: Variant {
                name: "Original".into(),
                settings: None,
                signature: [0.; 4],
                levels: windows(&clip.samples, (rate * WINDOW_SECONDS) as usize),
                samples: Arc::new(clip.samples),
                limiting: vec![],
            },
            sections: [
                0..n,
                0..pause.start,
                pause.clone(),
                pause.end..clip.loud_start,
                clip.loud_start..n,
            ],
            rate,
            phase: Phase::Explore,
            cards: vec![],
            positions: vec![],
        };
        round.original.signature = round.measure(&round.original.levels);
        let goals = match base.goal {
            -30..=-28 => [base.goal, base.goal + 3, base.goal + 6],
            -14..=-12 => [base.goal, base.goal - 3, base.goal - 6],
            goal => [goal, goal - 3, goal + 3],
        };
        let mut candidates = vec![];
        // Evaluate the midpoint first so that an equivalent variant cannot
        // displace it. Keep the saved voice target in the search at the edges.
        for cell in [4, 0, 1, 2, 3, 5, 6, 7, 8] {
            let (boost, floor) = grid.cells()[cell];
            for goal in goals {
                let setting = Settings {
                    smart: true,
                    boost_tenths: (boost * 10.) as u16,
                    floor: floor as i8,
                    goal,
                    ..base
                };
                candidates.push(setting);
            }
        }
        // Keep only measurements during the search, not 27 full-length recordings.
        let mut pool: Vec<Variant> = vec![];
        for batch in candidates.chunks(3) {
            let measured = thread::scope(|scope| {
                let round = &round;
                let jobs: Vec<_> = batch
                    .iter()
                    .map(|&s| {
                        scope.spawn(move || {
                            let mut v = round.process(s);
                            v.samples = Arc::default();
                            v
                        })
                    })
                    .collect();
                jobs.into_iter()
                    .map(|j| j.join().unwrap())
                    .collect::<Vec<_>>()
            });
            for v in measured {
                if round.acceptable(&v)
                    && !pool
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
        // Maximize distance to the nearest already selected sound.
        let mut selected = vec![pool.remove(0)];
        while !pool.is_empty() && selected.len() < MAX_CHOICES {
            let score = |v: &Variant| {
                selected
                    .iter()
                    .map(|s| s.distance(v))
                    .fold(f32::INFINITY, f32::min)
            };
            let best = (0..pool.len())
                .max_by(|&i, &j| score(&pool[i]).total_cmp(&score(&pool[j])))
                .unwrap();
            selected.push(pool.remove(best));
        }
        for (i, v) in selected.into_iter().enumerate() {
            let name = format!("Sample {}", (b'A' + i as u8) as char);
            round
                .cards
                .push(round.process(v.settings.unwrap()).named(&name));
        }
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
