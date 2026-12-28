use super::RATE;
use crate::dsp::{LOOK, Processor, Settings, db, follow_power};
use std::ops::Range;

pub const MS: usize = RATE as usize / 1000;
const SETTLING: usize = 200;
const FIRST_WORD: usize = 30;
const ABOVE_ROOM: f32 = 8.;
const PHRASE_PAUSE: usize = 420;
const SHORTEST_PHRASE: usize = 160;
const LEAD: usize = 40;
const TRAIL: usize = 60;
const LOUDER: f32 = 8.;
const QUIETER: f32 = 7.;
const GAP_START: usize = 60;
const GAP_DELAY: usize = 120;
const SHORTEST_GAP: usize = 220;

#[derive(Clone, Copy, Debug, Default)]
pub struct Point {
    pub input: f32,
    pub held: f32,
    pub wanted: f32,
    pub applied: f32,
    pub output: f32,
    pub peak: f32,
    pub cut: f32,
}

#[derive(Default)]
pub struct Analysis {
    pub points: Vec<Point>,
    pub audio: Vec<f32>,
}

impl Analysis {
    pub fn new(clip: &[f32], settings: Settings) -> Self {
        let mut dsp = Processor::new(RATE, settings);
        let mut points = vec![Point::default(); clip.len().div_ceil(MS)];
        let mut audio = Vec::with_capacity(clip.len());
        let mut power = 0.;
        for (i, &x) in clip.iter().chain([0.; LOOK].iter()).enumerate() {
            let y = dsp.process(x);
            if i < clip.len() && i % MS == 0 {
                let point = &mut points[i / MS];
                point.input = dsp.rms_db;
                point.held = dsp.remembered_db();
                point.wanted = dsp.desired_db();
                point.applied = dsp.applied_db;
            }
            let Some(heard) = i.checked_sub(LOOK) else {
                dsp.peaks.reduction = 0.;
                continue;
            };
            audio.push(y);
            power = follow_power(power, y);
            let point = &mut points[heard / MS];
            if heard % MS == 0 {
                point.output = db(power.sqrt());
            }
            point.peak = point.peak.max(y.abs());
            if heard % MS == MS - 1 || heard + 1 == clip.len() {
                point.peak = db(point.peak);
                point.cut = db(1. - dsp.peaks.reduction).abs();
                dsp.peaks.reduction = 0.;
            }
        }
        Self { points, audio }
    }

    pub fn mean(&self, range: Range<usize>, value: fn(&Point) -> f32) -> f32 {
        mean(self.points[range].iter().map(value))
    }

    pub fn most(&self, range: Range<usize>, value: fn(&Point) -> f32) -> f32 {
        self.points[range]
            .iter()
            .map(value)
            .fold(f32::NEG_INFINITY, f32::max)
    }
}

fn mean(levels: impl ExactSizeIterator<Item = f32>) -> f32 {
    let count = levels.len().max(1) as f64;
    let power: f64 = levels
        .map(|level| 10_f64.powf(f64::from(level) / 10.))
        .sum();
    (10. * (power / count).log10()) as f32
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Room,
    Normal,
    Quiet,
    Loud,
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Self::Room => "Room",
            Self::Normal => "Normal",
            Self::Quiet => "Quiet",
            Self::Loud => "Loud",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Phrase {
    pub kind: Kind,
    pub at: Range<usize>,
    pub level: f32,
}

#[derive(Default)]
pub struct Speech {
    pub phrases: Vec<Phrase>,
    pub gaps: Vec<Range<usize>>,
    pub room: f32,
}

impl Speech {
    pub fn find(points: &[Point]) -> Self {
        let mut sorted: Vec<f32> = points.iter().skip(SETTLING).map(|p| p.input).collect();
        if sorted.is_empty() {
            return Self::default();
        }
        sorted.sort_by(f32::total_cmp);
        let room = sorted[sorted.len() / 10];
        let mut phrases: Vec<Phrase> = voiced(points, room + ABOVE_ROOM)
            .into_iter()
            .filter(|run| run.len() > SHORTEST_PHRASE)
            .map(|run| {
                let at = run.start.saturating_sub(LEAD)..(run.end + TRAIL).min(points.len() - 1);
                Phrase {
                    kind: Kind::Normal,
                    level: mean(points[at.clone()].iter().map(|p| p.input)),
                    at,
                }
            })
            .collect();
        let mut levels: Vec<f32> = phrases.iter().map(|phrase| phrase.level).collect();
        levels.sort_by(f32::total_cmp);
        if let Some(&usual) = levels.get(levels.len() / 2) {
            for phrase in &mut phrases {
                if phrase.level > usual + LOUDER {
                    phrase.kind = Kind::Loud;
                } else if phrase.level < usual - QUIETER {
                    phrase.kind = Kind::Quiet;
                }
            }
        }
        let mut gaps = vec![];
        let mut start = GAP_START;
        let end = points.len() - 1;
        for phrase in &phrases {
            if phrase.at.start > start + SHORTEST_GAP {
                gaps.push(start..phrase.at.start);
            }
            start = phrase.at.end + GAP_DELAY;
        }
        if points.len() > start + SHORTEST_GAP {
            gaps.push(start..end);
        }
        Self {
            phrases,
            gaps,
            room,
        }
    }

    pub fn heard(&self) -> [bool; 3] {
        let Some(first) = self.phrases.first().map(|phrase| phrase.level) else {
            return [false; 3];
        };
        let any = |test: &dyn Fn(f32) -> bool| self.phrases.iter().any(|p| test(p.level));
        [
            true,
            any(&|level| level < first - QUIETER),
            any(&|level| level > first + LOUDER),
        ]
    }
}

fn voiced(points: &[Point], threshold: f32) -> Vec<Range<usize>> {
    let mut runs: Vec<Range<usize>> = vec![];
    for (i, point) in points.iter().enumerate().skip(FIRST_WORD) {
        if point.input < threshold {
            continue;
        }
        match runs.last_mut() {
            Some(run) if i - run.end <= PHRASE_PAUSE => run.end = i,
            _ => runs.push(i..i),
        }
    }
    runs
}

#[derive(Clone, Debug)]
pub struct Segment {
    pub kind: Kind,
    pub shown: Range<usize>,
    pub starts: usize,
    pub heard: Range<usize>,
}

impl Segment {
    pub fn is_room(&self) -> bool {
        self.kind == Kind::Room
    }
}

pub fn segments(speech: &Speech, length: usize, width: f64) -> Vec<Segment> {
    const NARROW: f64 = 40.;
    const SMALLEST: f64 = 24.;
    const SMALLEST_ROOM: f64 = 10.;
    let last = length.saturating_sub(1);
    if speech.phrases.is_empty() && last > 0 {
        return vec![Segment {
            kind: Kind::Room,
            shown: 0..last,
            starts: 0,
            heard: 0..last,
        }];
    }
    let wide = |range: Range<usize>| range.len() as f64 * width / length.max(1) as f64;
    let mut list: Vec<Segment> = vec![];
    for (i, phrase) in speech.phrases.iter().enumerate() {
        if i > 0 {
            let before = list.last().unwrap().shown.end;
            let gap = speech
                .gaps
                .iter()
                .find(|gap| gap.start >= before && gap.end <= phrase.at.start);
            if let Some(gap) = gap {
                list.push(Segment {
                    kind: Kind::Room,
                    shown: before..phrase.at.start,
                    starts: before,
                    heard: gap.clone(),
                });
            }
        }
        list.push(Segment {
            kind: phrase.kind,
            shown: phrase.at.clone(),
            starts: phrase.at.start,
            heard: phrase.at.clone(),
        });
    }
    let mut i = 0;
    while i + 2 < list.len() {
        let (first, next) = (&list[i], &list[i + 2]);
        let narrow = wide(first.shown.clone()).min(wide(next.shown.clone())) < NARROW;
        if !first.is_room() && list[i + 1].is_room() && first.kind == next.kind && narrow {
            let end = next.shown.end;
            let starts = first.starts;
            list[i].shown.end = end;
            list[i].heard = starts..end;
            list.drain(i + 1..i + 3);
        } else {
            i += 1;
        }
    }
    let count = list.len();
    for i in 1..count {
        list[i - 1].shown.end = list[i].shown.start;
    }
    if let Some(first) = list.first_mut() {
        first.shown.start = 0;
    }
    if let Some(end) = list.last_mut() {
        end.shown.end = last;
    }
    let ms = |points: f64| (points * length as f64 / width) as usize;
    for i in 0..count {
        let missing = ms(SMALLEST).saturating_sub(list[i].shown.len());
        if list[i].is_room() || missing == 0 {
            continue;
        }
        let spare = |segment: Option<&Segment>| {
            segment
                .filter(|segment| segment.is_room())
                .map_or(0, |room| room.shown.len().saturating_sub(ms(SMALLEST_ROOM)))
        };
        let before = (missing / 2).min(spare(i.checked_sub(1).and_then(|i| list.get(i))));
        let after = (missing - before).min(spare(list.get(i + 1)));
        list[i].shown.start -= before;
        list[i].shown.end += after;
        if before > 0 {
            list[i - 1].shown.end = list[i].shown.start;
        }
        if after > 0 {
            list[i + 1].shown.start = list[i].shown.end;
        }
    }
    list
}

pub fn resample(source: &[f32], from: f64, to: f64) -> Vec<f32> {
    if from == to {
        return source.to_vec();
    }
    let step = from / to;
    let last = source.len().saturating_sub(1);
    (0..(source.len() as f64 * to / from).round() as usize)
        .map(|i| {
            let position = i as f64 * step;
            let j = (position as usize).min(last);
            let a = source[j];
            let b = source.get(j + 1).copied().unwrap_or(a);
            a + (b - a) * (position - j as f64) as f32
        })
        .collect()
}

pub fn windows(samples: &[f32], size: usize) -> Vec<f32> {
    samples
        .chunks(size.max(1))
        .map(|w| db((w.iter().map(|x| x * x).sum::<f32>() / w.len() as f32).sqrt()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(parts: &[(f32, usize)]) -> Vec<f32> {
        parts
            .iter()
            .flat_map(|&(amplitude, ms)| {
                (0..ms * MS).map(move |i| if i % 2 == 0 { amplitude } else { -amplitude })
            })
            .collect()
    }

    const ROOM: f32 = 0.0006;
    const NORMAL: f32 = 0.05;
    const QUIET: f32 = 0.012;
    const LOUD: f32 = 0.25;

    fn speech(parts: &[(f32, usize)]) -> (Speech, usize) {
        let points = Analysis::new(&tone(parts), Settings::UNTOUCHED).points;
        (Speech::find(&points), points.len())
    }

    #[test]
    fn memory_holds_a_loud_word_and_gain_follows_the_desired_level() {
        let mut clip = vec![0.01; MS * 500];
        clip[100 * MS..200 * MS].fill(0.1);
        clip[350 * MS..].fill(0.);
        let points = Analysis::new(&clip, Settings::default()).points;
        assert_eq!(points.len(), 500);
        assert!(points[5].applied < points[5].wanted);
        assert!(points[103].applied > points[103].wanted);
        let soft = points[300];
        assert!((soft.input + 40.).abs() < 0.1);
        assert!((soft.held + 25.4).abs() < 0.1);
        assert!((soft.wanted - 7.4).abs() < 0.1);
        assert!(soft.applied < soft.wanted);
        assert_eq!(points[400].wanted, 0.);
        assert!(points[400].applied > 1.);
    }

    #[test]
    fn limiter_lookahead_lines_up_with_the_voice_up_to_the_last_sample() {
        let mut clip = vec![0.; MS * 100 + 1];
        clip[MS * 100] = 1.;
        let fixed = Settings {
            smart: false,
            boost_tenths: 100,
            peak: -2,
            ..Settings::default()
        };
        let points = Analysis::new(&clip, fixed).points;
        assert_eq!(points.len(), 101);
        assert_eq!(points[95].cut, 0.);
        assert!((points[96].cut - 12.).abs() < 0.01);
        assert!((points[100].cut - 12.).abs() < 0.01);
        assert!((points[100].peak + 2.).abs() < 0.01);
        let untouched = Analysis::new(&clip, Settings::UNTOUCHED);
        assert_eq!(untouched.points[100].applied, 0.);
        assert_eq!(untouched.points[100].peak, 0.);
        assert_eq!(untouched.audio, clip);
    }

    #[test]
    fn a_take_splits_into_normal_quiet_and_loud_with_room_between() {
        let (found, length) = speech(&[
            (ROOM, 500),
            (NORMAL, 1200),
            (ROOM, 700),
            (QUIET, 1000),
            (ROOM, 700),
            (LOUD, 900),
            (ROOM, 900),
        ]);
        let kinds = |list: &[Segment]| list.iter().map(|s| s.kind).collect::<Vec<_>>();
        let list = segments(&found, length, 462.);
        assert_eq!(
            kinds(&list),
            [
                Kind::Normal,
                Kind::Room,
                Kind::Quiet,
                Kind::Room,
                Kind::Loud
            ]
        );
        assert_eq!(found.gaps.len(), 4);
        assert_eq!(found.heard(), [true; 3]);
        assert_eq!(list[0].shown.start, 0);
        assert_eq!(list[4].shown.end, length - 1);
        for pair in list.windows(2) {
            assert_eq!(pair[0].shown.end, pair[1].shown.start);
        }
    }

    #[test]
    fn words_close_together_are_one_phrase_and_short_ones_join() {
        let (found, _) = speech(&[
            (ROOM, 500),
            (NORMAL, 400),
            (ROOM, 250),
            (NORMAL, 400),
            (ROOM, 500),
        ]);
        assert_eq!(found.phrases.len(), 1);
        let word = [(NORMAL, 300), (ROOM, 900)];
        let (found, length) = speech(&[&[(ROOM, 900)], &word.repeat(6)[..]].concat());
        assert_eq!(found.phrases.len(), 6);
        assert!(segments(&found, length, 462.).len() < 11);
    }

    #[test]
    fn a_take_without_a_voice_is_one_room() {
        for parts in [&[(0., 900)][..], &[(ROOM, 900)], &[(ROOM, 20)]] {
            let (found, length) = speech(parts);
            assert!(found.phrases.is_empty());
            assert_eq!(found.heard(), [false; 3]);
            let list = segments(&found, length, 462.);
            assert_eq!(list.len(), 1);
            assert!(list[0].is_room());
            assert_eq!(list[0].shown, 0..length - 1);
        }
        let (found, length) = speech(&[]);
        assert!(segments(&found, length, 462.).is_empty());
    }

    #[test]
    fn resampling_keeps_the_pause_in_place() {
        let clip = tone(&[(NORMAL, 1000), (0., 500), (NORMAL, 500)]);
        let resampled = resample(&clip, 48000., 44100.);
        assert_eq!(resampled.len(), 88200);
        assert!(resampled[44200..66000].iter().all(|x| *x == 0.));
        assert!(resampled[66200..].iter().any(|x| *x != 0.));
        assert_eq!(resample(&clip, 48000., 48000.), clip);
    }
}
