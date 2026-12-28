use super::analysis::{Analysis, Kind, MS, Point, Speech};
use crate::dsp::{Settings, db};
use std::{collections::HashMap, ops::Range};

const WINDOW: usize = 50;
const WINDOW_SAMPLES: usize = WINDOW * MS;
const NOISE_RISE: f32 = 3.;
const HARDEST_TRIM: f32 = 3.;
const ON_TARGET: i32 = 4;
const TARGETS: (i32, i32) = (-24, -15);
const SAFE_CEILING: i8 = -2;
const BOOSTS: (f32, f32) = (12., 60.);
const LOWEST_FLOOR: i32 = -72;
const HIGHEST_FLOOR: i32 = -30;
const CAUTIOUS_FLOOR: i32 = -55;
const BELOW_TARGET: i32 = 6;
const LOUDER_ROOM: f32 = 3.;
const QUIET_WORDS: f32 = -46.;
const SHORTEST_SPEECH: usize = 1000;
const CLEAR_PAUSE: usize = 10;
const PAUSE_SHARE: f32 = 0.075;
const PAUSE_SETTLES: usize = 150;
const RUMBLE_DROP: f32 = 3.;
const KEPT_VOICE: f32 = 1.5;
const FULL_SCALE: f32 = 0.99;
const NOISY: f32 = -48.;

#[derive(Clone, Copy, Debug)]
pub struct Trial {
    pub heard: i32,
    under: i32,
    pub pause: f32,
    pub busy: f32,
    rise: f32,
    trim: f32,
    reach: f32,
}

#[cfg(test)]
impl Trial {
    pub fn sample(heard: i32, pause: f32, busy: f32) -> Self {
        Self {
            heard,
            under: 0,
            pause,
            busy,
            rise: 0.,
            trim: 0.,
            reach: 0.,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    Good,
    Almost,
    CloseToRoom,
    NoQuietLine,
    HardPeaks,
    LoudRoom,
    FarVoice,
    NoClearPause,
    Clipped,
}

#[derive(Clone, Copy, Debug)]
pub struct Tuning {
    pub settings: Settings,
    pub verdict: Verdict,
    pub now: Trial,
    pub before: Trial,
    pub has_quiet: bool,
}

#[derive(Clone, Copy, Debug)]
pub enum Outcome {
    Silent,
    Brief,
    NoPause,
    Tuned(Tuning),
}

struct Part {
    at: Range<usize>,
    level: f32,
    quiet: bool,
}

struct Windows<'a> {
    gaps: &'a [Range<usize>],
    parts: &'a [Part],
}

impl Windows<'_> {
    fn paused(&self, i: usize) -> bool {
        self.gaps
            .iter()
            .any(|gap| i * WINDOW >= gap.start + PAUSE_SETTLES && (i + 1) * WINDOW <= gap.end)
    }

    fn spoken(&self, i: usize) -> bool {
        self.parts
            .iter()
            .any(|part| i * WINDOW >= part.at.start && (i + 1) * WINDOW <= part.at.end)
    }

    fn pauses(&self, levels: &[f32]) -> Vec<f32> {
        chosen(levels, |i| self.paused(i))
    }

    fn hush(&self, levels: &[f32]) -> f32 {
        let pauses = self.pauses(levels);
        if pauses.len() > 3 {
            ranked(pauses, 0.5)
        } else {
            ranked(levels.to_vec(), 0.05)
        }
    }
}

fn chosen(levels: &[f32], keep: impl Fn(usize) -> bool) -> Vec<f32> {
    levels
        .iter()
        .enumerate()
        .filter(|&(i, _)| keep(i))
        .map(|(_, &level)| level)
        .collect()
}

fn ranked(mut levels: Vec<f32>, share: f32) -> f32 {
    levels.sort_by(f32::total_cmp);
    let last = levels.len().saturating_sub(1) as f32;
    levels
        .get((last * share).round() as usize)
        .copied()
        .unwrap_or(-120.)
}

fn spans(samples: &[f32]) -> Vec<f32> {
    samples
        .chunks_exact(WINDOW_SAMPLES)
        .map(|window| {
            let power: f32 = window.iter().map(|x| x * x).sum();
            db((power / WINDOW_SAMPLES as f32).sqrt())
        })
        .collect()
}

fn clean_target(samples: &[f32], points: &[Point], spoken: impl Fn(usize) -> bool) -> i32 {
    let mut reach = vec![];
    let mut peak = 0_f32;
    for (i, x) in samples.iter().enumerate() {
        peak = x.abs().max(peak * 0.99974);
        if i % MS == 0 && spoken(i / MS) {
            reach.push(points[i / MS].held - db(peak) - 6.);
        }
    }
    let (softest, loudest) = TARGETS;
    (ranked(reach, 0.2).floor() as i32).clamp(softest, loudest)
}

fn steady_rise(level: f32, floor: i32, boost: i32, goal: i32) -> f32 {
    let open = ((level - floor as f32) / 12.).clamp(0., 1.);
    open * open * (3. - 2. * open) * (boost as f32).min(goal as f32 - level).max(0.)
}

struct Search<'a> {
    clip: &'a [f32],
    low_cut: bool,
    plain: Vec<f32>,
    room: f32,
    windows: Windows<'a>,
    softest: Range<usize>,
    quietest: f32,
    goal: i32,
    tried: HashMap<(i32, i32, i32), Trial>,
}

impl Search<'_> {
    fn settings(&self, floor: i32, boost: i32) -> Settings {
        Settings {
            smart: true,
            low_cut: self.low_cut,
            boost_tenths: boost as u16 * 10,
            floor: floor as i8,
            goal: self.goal as i8,
            peak: SAFE_CEILING,
        }
    }

    fn strongest(&self) -> i32 {
        let (gentlest, strongest) = BOOSTS;
        (self.goal as f32 - self.quietest)
            .clamp(gentlest, strongest)
            .round() as i32
    }

    fn steady(&self, i: usize) -> bool {
        i >= 2
            && self.plain[i - 2..=i]
                .iter()
                .all(|level| (level - self.room).abs() <= 6.)
    }

    fn judge(&self, settings: Settings) -> Trial {
        let result = Analysis::new(self.clip, settings);
        let output = spans(&result.audio);
        let lifted: Vec<f32> = output.iter().zip(&self.plain).map(|(o, p)| o - p).collect();
        let heard = self
            .windows
            .parts
            .iter()
            .map(|part| {
                let mic = result.mean(part.at.clone(), |p| p.input);
                let gain = result.mean(part.at.clone(), |p| p.output) - mic;
                (mic.round() + gain.round()) as i32
            })
            .min()
            .unwrap_or_default();
        Trial {
            heard,
            under: i32::from(settings.goal) - heard,
            pause: self.windows.hush(&output),
            busy: ranked(chosen(&lifted, |i| self.windows.paused(i)), 0.8),
            rise: ranked(chosen(&lifted, |i| self.steady(i)), 0.95),
            trim: result.most(0..result.points.len(), |p| p.cut),
            reach: result.mean(self.softest.clone(), |p| p.output),
        }
    }

    fn attempt(&mut self, floor: i32, boost: i32) -> Trial {
        let id = (self.goal, floor, boost);
        if let Some(&known) = self.tried.get(&id) {
            return known;
        }
        let trial = self.judge(self.settings(floor, boost));
        self.tried.insert(id, trial);
        trial
    }

    fn strongest_attempt(&mut self, floor: i32) -> Trial {
        self.attempt(floor, self.strongest())
    }
}

pub fn tune(clip: &[f32], now: Settings) -> Outcome {
    let raw = Analysis::new(clip, Settings::UNTOUCHED);
    let cleaned = Analysis::new(
        clip,
        Settings {
            low_cut: true,
            ..Settings::UNTOUCHED
        },
    );
    let speech = Speech::find(&cleaned.points);
    if speech.phrases.is_empty() {
        let levels = cleaned.points.iter().map(|p| p.input).collect();
        return if ranked(levels, 0.9) > -50. {
            Outcome::NoPause
        } else {
            Outcome::Silent
        };
    }
    let spoken: usize = speech.phrases.iter().map(|phrase| phrase.at.len()).sum();
    if spoken < SHORTEST_SPEECH {
        return Outcome::Brief;
    }

    let measured = |analysis: &Analysis| -> Vec<Part> {
        speech
            .phrases
            .iter()
            .map(|phrase| Part {
                at: phrase.at.clone(),
                level: analysis.mean(phrase.at.clone(), |p| p.input),
                quiet: phrase.kind == Kind::Quiet,
            })
            .collect()
    };
    let raw_parts = measured(&raw);
    let raw_windows = Windows {
        gaps: &speech.gaps,
        parts: &raw_parts,
    };
    let (before, after) = (spans(clip), spans(&cleaned.audio));
    let voice = |levels: &[f32]| ranked(chosen(levels, |i| raw_windows.spoken(i)), 0.75);
    let low_cut = raw_windows.hush(&before) - raw_windows.hush(&after) >= RUMBLE_DROP
        && voice(&before) - voice(&after) < KEPT_VOICE;
    let (plain, analysis) = if low_cut {
        (after, &cleaned)
    } else {
        (before, &raw)
    };
    let parts = measured(analysis);
    let windows = Windows {
        gaps: &speech.gaps,
        parts: &parts,
    };

    let room = windows.hush(&plain);
    let pauses = windows.pauses(&plain);
    let unclear =
        (pauses.len() as f32) < (plain.len() as f32 * PAUSE_SHARE).max(CLEAR_PAUSE as f32);
    let loudest_room = if pauses.len() > 3 {
        ranked(pauses, 0.95).min(room + 3.)
    } else {
        room
    };
    let soft = parts
        .iter()
        .min_by(|a, b| a.level.total_cmp(&b.level))
        .unwrap();
    let loudest = parts.iter().map(|part| part.level).fold(f32::MIN, f32::max);
    let has_quiet = soft.quiet
        && (soft.level <= QUIET_WORDS + 6.
            || parts
                .iter()
                .any(|part| part.level > soft.level + 7. && part.level < loudest - 7.));
    let usual = parts
        .iter()
        .filter(|part| !has_quiet || !part.quiet)
        .map(|part| part.level)
        .fold(f32::INFINITY, f32::min);
    let quietest = if unclear {
        QUIET_WORDS
    } else if has_quiet {
        soft.level
    } else {
        soft.level
            .min((soft.level - 14.).clamp(QUIET_WORDS - 4., QUIET_WORDS))
    };
    let roomy = soft.level - room >= 10.;

    let samples = if low_cut { &cleaned.audio } else { clip };
    let goal = clean_target(samples, &analysis.points, |ms| {
        analysis.points[ms].input > soft.level - 6.
            && parts
                .iter()
                .any(|part| ms >= part.at.start && ms <= part.at.end)
    });
    let mut search = Search {
        clip,
        low_cut,
        plain,
        room,
        windows,
        softest: soft.at.clone(),
        quietest,
        goal,
        tried: HashMap::new(),
    };
    let untouched_trim = Analysis::new(clip, search.settings(HIGHEST_FLOOR, 0));
    let limit =
        HARDEST_TRIM.max(untouched_trim.most(0..untouched_trim.points.len(), |p| p.cut) + 1.);
    let clean = |trial: Trial| trial.rise <= NOISE_RISE;
    let gentle = |trial: Trial| trial.trim <= limit;

    let top = (goal - BELOW_TARGET).min(HIGHEST_FLOOR);
    let lowest = if unclear {
        CAUTIOUS_FLOOR
    } else {
        LOWEST_FLOOR
    };
    let mut floor = (room.floor() as i32).clamp(lowest, top);
    let mut boost = search.strongest();
    while steady_rise(loudest_room + LOUDER_ROOM, floor, boost, goal) > NOISE_RISE && floor < top {
        floor += 1;
    }
    while !clean(search.attempt(floor, boost)) && floor < top {
        floor += 1;
    }
    let loudest = search.attempt(floor, boost);
    let keeps_voice = |trial: Trial| {
        trial.reach >= loudest.reach - KEPT_VOICE
            && (trial.under <= ON_TARGET || loudest.under > ON_TARGET)
    };
    if roomy && !unclear {
        let above_room = (room + 5.).round() as i32;
        let below_voice = (quietest - 10.).round() as i32;
        floor = floor.max(top.min(below_voice - 3));
        let mut high = top.min(above_room.max(below_voice)) + 1;
        while high - floor > 1 {
            let middle = (high + floor).div_euclid(2);
            if keeps_voice(search.attempt(middle, boost)) {
                floor = middle;
            } else {
                high = middle;
            }
        }
    }
    let quietest_goal = TARGETS.0.max(goal - 4).max(floor + BELOW_TARGET);
    while !gentle(search.strongest_attempt(floor)) && search.goal > quietest_goal {
        search.goal -= 1;
    }
    if !gentle(search.strongest_attempt(floor)) {
        search.goal = goal;
    }
    boost = search.strongest();
    while !clean(search.attempt(floor, boost)) && boost > BOOSTS.0 as i32 {
        boost = (boost - 2).max(BOOSTS.0 as i32);
    }

    let pick = search.attempt(floor, boost);
    let clipped = clip.iter().filter(|x| x.abs() > FULL_SCALE).count() * 1000 > clip.len();
    let verdict = if clipped {
        Verdict::Clipped
    } else if unclear {
        Verdict::NoClearPause
    } else if usual - room < 20. {
        Verdict::FarVoice
    } else if room > NOISY {
        Verdict::LoudRoom
    } else if !gentle(pick) {
        Verdict::HardPeaks
    } else if !has_quiet {
        Verdict::NoQuietLine
    } else if pick.under <= ON_TARGET {
        Verdict::Good
    } else if roomy {
        Verdict::Almost
    } else {
        Verdict::CloseToRoom
    };
    Outcome::Tuned(Tuning {
        settings: search.settings(floor, boost),
        verdict,
        now: pick,
        before: search.judge(now),
        has_quiet,
    })
}
