use super::{
    analysis::{Analysis, Segment},
    auto::{Outcome, Tuning, Verdict},
};
use crate::{
    dsp::Settings,
    profile::{Level, Profile},
};

const TRIMMED: i32 = 3;
const ABOVE_ROOM: f32 = 10.;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Idle,
    Lift,
    Trim,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cause {
    Boost,
    Line(Level),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Reason {
    Room,
    Edge,
    Partial,
    Full,
    Mixed,
    Eased,
    Held,
    Loud,
    Limited,
    Fixed,
}

impl Reason {
    fn name(self) -> &'static str {
        match self {
            Self::Room | Self::Edge => "Left alone",
            Self::Partial => "Partial boost",
            Self::Full => "Full boost",
            Self::Mixed => "Mixed loudness",
            Self::Eased => "Eased boost",
            Self::Held => "Held back",
            Self::Loud => "Loud enough",
            Self::Limited => "Trimmed",
            Self::Fixed => "Fixed boost",
        }
    }

    fn text(self) -> &'static str {
        match self {
            Self::Room => "Quieter than your threshold, so nothing is added.",
            Self::Edge => "Right at your threshold, so almost nothing is added.",
            Self::Partial => "Just above your threshold, so it gets only part of the boost.",
            Self::Full => "This gets all of your Max boost.",
            Self::Mixed => "Loud and quiet words here, so the boost varies.",
            Self::Eased => "Smart adds just enough to reach your target.",
            Self::Held => "A louder word just before is still holding the boost down.",
            Self::Loud => "Already as loud as your target, so nothing is added.",
            Self::Limited => "A peak would pass the ceiling, so the limiter trims it.",
            Self::Fixed => "Fixed adds the same boost to your voice and the room.",
        }
    }

    fn cause(self) -> Cause {
        match self {
            Self::Room | Self::Edge | Self::Partial => Cause::Line(Level::Threshold),
            Self::Full | Self::Mixed | Self::Fixed => Cause::Boost,
            Self::Eased | Self::Held | Self::Loud => Cause::Line(Level::Target),
            Self::Limited => Cause::Line(Level::Ceiling),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Note {
    pub name: &'static str,
    pub text: String,
    pub tick: bool,
    pub placed: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Reading {
    pub tone: Tone,
    pub gain: i32,
    pub name: &'static str,
    pub place: String,
    pub text: String,
    pub mic: i32,
    pub apps: i32,
    pub cause: Option<Cause>,
    pub tick: bool,
}

#[derive(Clone, Copy)]
pub enum Spot<'a> {
    Part(&'a Segment),
    Moment(usize),
}

pub struct Reader<'a> {
    pub analysis: &'a Analysis,
    pub room: f32,
    pub profile: Profile,
    pub original: bool,
    pub live: bool,
}

struct Status {
    reason: Reason,
    input: f32,
    gain: f32,
    cut: i32,
    trimmed: bool,
    fading: bool,
}

pub fn signed(value: i32) -> String {
    match value {
        1.. => format!("+{value}"),
        0 => "0".into(),
        _ => minus(value),
    }
}

pub fn minus(value: i32) -> String {
    value.to_string().replace('-', "−")
}

impl Reader<'_> {
    fn settings(&self) -> Settings {
        self.profile.settings()
    }

    fn reason(&self, ms: usize) -> Reason {
        let s = self.settings();
        let goal = f32::from(s.goal);
        let point = &self.analysis.points[ms];
        if point.cut >= 1. {
            Reason::Limited
        } else if !s.smart {
            Reason::Fixed
        } else if point.input <= f32::from(s.floor) {
            Reason::Room
        } else if point.held >= goal - 0.5 {
            Reason::Loud
        } else if point.held > point.input + 4. && point.held > goal - s.boost() {
            Reason::Held
        } else if point.wanted >= s.boost() - 0.5 {
            Reason::Full
        } else if point.input < f32::from(s.floor) + 12. {
            Reason::Partial
        } else {
            Reason::Eased
        }
    }

    pub fn lift(&self, part: &Segment) -> f32 {
        self.analysis.mean(part.heard.clone(), |p| p.output)
            - self.analysis.mean(part.heard.clone(), |p| p.input)
    }

    fn usual_reason(&self, part: &Segment, quietest: f32) -> Option<Reason> {
        let mut votes: Vec<(Reason, usize)> = vec![];
        for ms in part.heard.clone().step_by(4) {
            if self.analysis.points[ms].input <= quietest {
                continue;
            }
            let reason = self.reason(ms);
            match votes.iter_mut().find(|(known, _)| *known == reason) {
                Some((_, count)) => *count += 1,
                None => votes.push((reason, 1)),
            }
        }
        votes
            .into_iter()
            .filter(|&(reason, _)| reason != Reason::Limited)
            .rev()
            .max_by_key(|&(_, count)| count)
            .map(|(reason, _)| reason)
    }

    fn part(&self, part: &Segment) -> Status {
        let clear_voice = (!part.is_room()).then_some(self.room + ABOVE_ROOM);
        let gain = self.lift(part);
        let reason = clear_voice
            .and_then(|level| self.usual_reason(part, level))
            .or_else(|| self.usual_reason(part, f32::MIN))
            .unwrap_or(Reason::Room);
        let reason = match reason {
            Reason::Room if !part.is_room() && gain.round() >= 1. => Reason::Partial,
            Reason::Partial if gain.round() < 1. => Reason::Edge,
            Reason::Full if gain < self.settings().boost() / 2. => Reason::Mixed,
            Reason::Loud if gain.round() >= 2. => Reason::Eased,
            reason => reason,
        };
        let cut = self.analysis.most(part.heard.clone(), |p| p.cut).round() as i32;
        Status {
            reason,
            input: self.analysis.mean(part.heard.clone(), |p| p.input),
            gain,
            cut,
            trimmed: cut >= TRIMMED && !part.is_room(),
            fading: false,
        }
    }

    fn moment(&self, ms: usize) -> Status {
        let point = &self.analysis.points[ms];
        let reason = self.reason(ms);
        Status {
            reason,
            input: point.input,
            gain: point.applied,
            cut: point.cut.round() as i32,
            trimmed: reason == Reason::Limited,
            fading: reason == Reason::Room && point.applied > 0.5,
        }
    }

    pub fn loudness(&self, part: &Segment) -> f32 {
        self.analysis.mean(part.heard.clone(), |p| p.output)
    }

    pub fn read(&self, spot: Spot, note: Option<&Note>) -> Reading {
        let (status, part, place) = match spot {
            Spot::Part(part) => (self.part(part), Some(part), part.kind.name().to_string()),
            Spot::Moment(ms) => (
                self.moment(ms),
                None,
                format!("at {:.1} s", ms as f64 / 1000.),
            ),
        };
        let mic = status.input.round() as i32;
        let gain = status.gain.round() as i32;
        let apps = mic + gain;
        let under = i32::from(self.profile.goal) - apps;
        let below_target = || format!("{place}, {under} dB under target");
        let mut reading = Reading {
            tone: if status.trimmed {
                Tone::Trim
            } else if gain == 0 {
                Tone::Idle
            } else {
                Tone::Lift
            },
            gain,
            name: status.reason.name(),
            place: place.clone(),
            text: status.reason.text().into(),
            mic,
            apps,
            cause: Some(status.reason.cause()),
            tick: false,
        };

        if let Some(note) = note {
            reading.tone = Tone::Lift;
            reading.name = note.name;
            reading.text = note.text.clone();
            reading.tick = note.tick;
            reading.cause = None;
            if !note.placed {
                reading.place = String::new();
            } else if !note.tick && part.is_some() && under >= 4 {
                reading.place = below_target();
            }
            return reading;
        }
        if self.original {
            return Reading {
                tone: Tone::Idle,
                gain: 0,
                name: "Original",
                text: if self.live {
                    "This is your microphone. Apps still hear Enhanced.".into()
                } else {
                    "This is your microphone, without these settings.".into()
                },
                cause: None,
                ..reading
            };
        }

        let smart_voice = self.profile.smart && part.is_some_and(|part| !part.is_room());
        if status.trimmed {
            reading.cause = Some(Cause::Line(Level::Ceiling));
            if !self.profile.limiter {
                reading.name = "Capped";
                reading.text = "The limiter is off, so peaks are capped at 0 dBFS.".into();
            } else if part.is_some() {
                reading.name = Reason::Limited.name();
                reading.text = format!(
                    "The limiter trims peaks by {} dB to hold the ceiling.",
                    status.cut
                );
            }
        } else if status.fading {
            reading.name = "Fading out";
            reading.text = "You stopped speaking. The boost is fading out.".into();
        } else if part.is_some_and(Segment::is_room) && self.profile.smart && gain >= 1 {
            reading.name = "Room gets louder";
            reading.text = "Your threshold is below the room, so it gets boosted too.".into();
            reading.cause = Some(Cause::Line(Level::Threshold));
        } else if status.reason == Reason::Loud {
            if part.is_none() && status.input < f32::from(self.profile.goal) - 6. {
                reading.name = Reason::Held.name();
                reading.text = Reason::Held.text().into();
            } else if part.is_some() && status.cut >= 1 {
                reading.text = format!(
                    "Nothing to add here. Peaks are trimmed by up to {} dB.",
                    status.cut
                );
            } else if under <= -3 {
                reading.text = "Already louder than your target, so nothing is added.".into();
            }
        } else if status.reason == Reason::Eased && under >= 5 {
            reading.text = "Smart stops a little short of your target here.".into();
        } else if status.reason == Reason::Eased || smart_voice && gain >= 1 && under < 5 {
            reading.name = "On target";
            reading.text = Reason::Eased.text().into();
            reading.tick = true;
        }
        if smart_voice && under >= 4 && !reading.tick {
            reading.place = below_target();
        }
        reading
    }
}

pub fn tuned(outcome: Outcome, from: Profile, moved: bool) -> Note {
    let nothing = |name, text: &str| Note {
        name,
        text: text.into(),
        tick: false,
        placed: false,
    };
    let tuning = match outcome {
        Outcome::Silent => {
            return nothing("No voice found", "Record again and say something first.");
        }
        Outcome::Brief => {
            return nothing(
                "Too short to tune",
                "Record again and say a sentence or two.",
            );
        }
        Outcome::NoPause => {
            return nothing(
                "No pause found",
                "Record again and pause between sentences.",
            );
        }
        Outcome::Tuned(tuning) => tuning,
    };
    let tick = tuning.verdict == Verdict::Good && tuning.now.busy <= 3.;
    Note {
        name: if moved {
            "Tuned to your voice"
        } else {
            "Already tuned"
        },
        text: explain(&tuning, from, moved, tick),
        tick,
        placed: true,
    }
}

fn explain(tuning: &Tuning, from: Profile, moved: bool, tick: bool) -> String {
    let Tuning {
        settings,
        verdict,
        now,
        before,
        has_quiet,
    } = *tuning;
    let louder = now.heard - before.heard;
    let quieter = (before.pause - now.pause).round() as i32;
    let (voice, are, reach) = if has_quiet {
        ("Quiet words", "are", "reach")
    } else {
        ("Your voice", "is", "reaches")
    };

    let mut news: Vec<String> = vec![];
    if moved {
        let squashed = louder < 2 && from.goal - settings.goal >= 2;
        let sentences = [
            (!from.smart, "Now on Smart.".into()),
            (
                settings.low_cut && !from.low_cut,
                "Reduce rumble is now on.".into(),
            ),
            (louder >= 2, format!("{voice} {are} {louder} dB louder.")),
            (
                quieter >= 3 && verdict != Verdict::NoClearPause,
                format!("Pauses are {quieter} dB quieter."),
            ),
            (
                squashed && verdict != Verdict::NoQuietLine,
                "A lower target avoids squashing.".into(),
            ),
        ];
        news.extend(sentences.into_iter().filter(|(said, _)| *said).map(|s| s.1));
    }

    let first = news.first().cloned();
    let after = |text: &str| match &first {
        Some(first) => format!("{first} {text}"),
        None => text.into(),
    };
    match verdict {
        Verdict::Clipped => "Your mic is set too loud. Lower its gain and record again.".into(),
        Verdict::FarVoice if louder <= -2 => {
            format!("{voice} {are} {} dB quieter. Move the mic closer.", -louder)
        }
        Verdict::FarVoice => "Your voice is close to the room noise. Move the mic closer.".into(),
        Verdict::NoClearPause => {
            "No quiet pause heard. Pause longer, or go somewhere quieter.".into()
        }
        Verdict::HardPeaks => "Loud peaks are trimmed more than usual here.".into(),
        Verdict::NoQuietLine => after("Now add a much quieter line."),
        Verdict::LoudRoom => "Your room is noisy, so a strong boost lifts the noise too.".into(),
        Verdict::CloseToRoom if first.is_some() => after("Room noise limits the rest."),
        Verdict::CloseToRoom => "These words are close to the room noise, so it stops here.".into(),
        Verdict::Good | Verdict::Almost => {
            let hushed = if now.busy > 3. {
                Some("Sounds in pauses get louder.".to_string())
            } else {
                (quieter < 3).then(|| "Pauses stay quiet.".into())
            };
            let reached = tick.then(|| format!("{voice} {reach} your target."));
            let steady = if news.is_empty() {
                let most = (!tick).then(|| "This is as loud as it stays clean.".into());
                [reached, hushed, most]
            } else {
                [hushed, reached, None]
            };
            news.extend(steady.into_iter().flatten());
            news.truncate(2);
            news.join(" ")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::canvas::{Text, ink};
    use crate::hear::{
        analysis::{Kind, Speech, segments},
        auto::{Trial, tune},
    };

    const MS: usize = crate::hear::analysis::MS;

    fn take(parts: &[(f32, usize)]) -> Vec<f32> {
        parts
            .iter()
            .flat_map(|&(amplitude, ms)| {
                (0..ms * MS).map(move |i| if i % 2 == 0 { amplitude } else { -amplitude })
            })
            .collect()
    }

    fn sentence() -> Vec<f32> {
        take(&[
            (0.0006, 600),
            (0.05, 1500),
            (0.0006, 900),
            (0.008, 1500),
            (0.0006, 900),
            (0.3, 1200),
            (0.0006, 800),
        ])
    }

    fn check(profile: Profile, clip: &[f32], test: impl Fn(&Reader, &[Segment])) {
        let analysis = Analysis::new(clip, profile.settings());
        let speech = Speech::find(&Analysis::new(clip, Settings::UNTOUCHED).points);
        let reader = Reader {
            analysis: &analysis,
            room: speech.room,
            profile,
            original: false,
            live: true,
        };
        test(&reader, &segments(&speech, analysis.points.len(), 462.));
    }

    #[test]
    fn each_part_says_what_smart_did_to_it() {
        check(Profile::default(), &sentence(), |reader, parts| {
            let read = |i: usize| reader.read(Spot::Part(&parts[i]), None);
            let normal = read(0);
            assert_eq!((normal.name, normal.tick), ("On target", true));
            assert_eq!(normal.apps, normal.mic + normal.gain);
            assert_eq!(read(1).name, "Left alone");
            assert_eq!(read(1).tone, Tone::Idle);
            let quiet = read(2);
            assert_eq!(quiet.name, "Full boost");
            assert_eq!(quiet.cause, Some(Cause::Boost));
            assert!(quiet.place.starts_with("Quiet, ") && quiet.place.ends_with("under target"));
            assert_eq!(read(4).name, "Loud enough");
        });
        let high = Profile::default().with_level(Level::Threshold, -46.);
        check(high, &sentence(), |reader, parts| {
            let quiet = reader.read(Spot::Part(&parts[2]), None);
            assert_eq!(quiet.name, "Partial boost");
            assert_eq!(quiet.cause, Some(Cause::Line(Level::Threshold)));
        });
        let gentle = Profile {
            floor: -72,
            boost_tenths: 60,
            ..Profile::default()
        };
        check(gentle, &sentence(), |reader, parts| {
            let quiet = reader.read(Spot::Part(&parts[2]), None);
            assert_eq!(quiet.name, "Full boost");
            assert_eq!(quiet.cause, Some(Cause::Boost));
            let room = reader.read(Spot::Part(&parts[1]), None);
            assert_eq!(room.name, "Room gets louder");
        });
    }

    #[test]
    fn hard_trimming_blames_the_ceiling_or_the_missing_limiter() {
        let strong = Profile {
            smart: false,
            boost_tenths: 200,
            ..Profile::default()
        };
        check(strong, &sentence(), |reader, parts| {
            let loud = reader.read(Spot::Part(&parts[4]), None);
            assert_eq!((loud.name, loud.tone), ("Trimmed", Tone::Trim));
            assert_eq!(loud.cause, Some(Cause::Line(Level::Ceiling)));
            let normal = reader.read(Spot::Part(&parts[0]), None);
            assert_eq!((normal.name, normal.gain), ("Fixed boost", 20));
        });
        let off = Profile {
            limiter: false,
            ..strong
        };
        check(off, &sentence(), |reader, parts| {
            assert_eq!(reader.read(Spot::Part(&parts[4]), None).name, "Capped");
        });
    }

    #[test]
    fn moments_explain_themselves_too() {
        check(Profile::default(), &sentence(), |reader, parts| {
            let quiet_ends = parts[2].heard.end;
            let read = |ms| reader.read(Spot::Moment(ms), None);
            assert_eq!(read(100).name, "Left alone");
            assert_eq!(read(1500).name, "On target");
            assert_eq!(read(1500).place, "at 1.5 s");
            assert_eq!(read(parts[4].heard.start + 600).name, "Loud enough");
            assert_eq!(read(quiet_ends + 300).name, "Left alone");
            assert_eq!(parts[3].kind, Kind::Room);
        });
    }

    #[test]
    fn original_never_claims_apps_hear_enhanced_when_they_do_not() {
        check(Profile::default(), &sentence(), |reader, parts| {
            for (live, said) in [(true, true), (false, false)] {
                let reader = Reader {
                    original: true,
                    live,
                    ..Reader { ..*reader }
                };
                let reading = reader.read(Spot::Part(&parts[0]), None);
                assert_eq!((reading.name, reading.gain), ("Original", 0));
                assert_eq!(reading.text.contains("Apps still hear"), said);
            }
        });
    }

    #[test]
    fn tuning_lifts_quiet_words_to_the_target_and_says_so() {
        let from = Profile::default();
        let outcome = tune(&sentence(), from.settings());
        let Outcome::Tuned(tuning) = outcome else {
            panic!("{outcome:?}");
        };
        assert_eq!(tuning.verdict, Verdict::Good);
        assert!(tuning.has_quiet);
        assert!(tuning.now.heard > tuning.before.heard + 5);
        let note = tuned(outcome, from, true);
        assert_eq!((note.name, note.tick), ("Tuned to your voice", true));
        assert!(note.text.starts_with("Quiet words are "), "{}", note.text);

        let settled = from.tuned(tuning.settings);
        let Outcome::Tuned(again) = tune(&sentence(), settled.settings()) else {
            panic!();
        };
        assert_eq!(again.settings, tuning.settings);
        let note = tuned(Outcome::Tuned(again), settled, false);
        assert_eq!(note.name, "Already tuned");
        assert_eq!(
            note.text,
            "Quiet words reach your target. Pauses stay quiet."
        );
    }

    #[test]
    fn a_recording_that_cannot_be_tuned_says_what_to_do_next() {
        let room = take(&[(0.0006, 3000)]);
        let word = take(&[(0.0006, 900), (0.05, 300), (0.0006, 1500)]);
        let noise = take(&[(0.05, 3000)]);
        for (clip, name) in [
            (room, "No voice found"),
            (word, "Too short to tune"),
            (noise, "No pause found"),
        ] {
            let outcome = tune(&clip, Settings::default());
            let note = tuned(outcome, Profile::default(), false);
            assert_eq!(note.name, name);
            assert!(note.text.starts_with("Record again and "));
            assert!(!note.placed && !note.tick);
        }
    }

    #[test]
    fn the_words_never_contradict_the_number() {
        for room in [0.0004, 0.002, 0.006, 0.012] {
            for voices in [[0.05, 0.008, 0.3], [0.03, 0.02, 0.09], [0.3, 0.2, 0.5]] {
                let mut parts = vec![(room, 700)];
                for voice in voices {
                    parts.extend([(voice, 1300), (room, 900)]);
                }
                let clip = take(&parts);
                for (floor, goal, boost_tenths) in [
                    (-72, -12, 600),
                    (-55, -18, 156),
                    (-45, -24, 300),
                    (-36, -30, 60),
                ] {
                    let profile = Profile {
                        floor,
                        goal,
                        boost_tenths,
                        ..Profile::default()
                    };
                    check(profile, &clip, |reader, parts| {
                        for part in parts {
                            let reading = reader.read(Spot::Part(part), None);
                            let nothing = reading.text.to_lowercase().contains("nothing");
                            assert!(!nothing || reading.gain <= 1, "{reading:?}");
                            let adds = reading.name.contains("boost");
                            assert!(!adds || reading.gain >= 1, "{reading:?}");
                        }
                    });
                }
            }
        }
    }

    fn fits(text: &str) -> bool {
        let font = objc2_app_kit::NSFont::systemFontOfSize(13.);
        Text::new(text, &font, &ink(0)).width() <= crate::hear::band::TEXT_WIDTH
    }

    #[test]
    fn every_verdict_stays_within_two_short_sentences() {
        let trial = |heard, pause, busy| Trial::sample(heard, pause, busy);
        for verdict in [
            Verdict::Good,
            Verdict::Almost,
            Verdict::CloseToRoom,
            Verdict::NoQuietLine,
            Verdict::HardPeaks,
            Verdict::LoudRoom,
            Verdict::FarVoice,
            Verdict::NoClearPause,
            Verdict::Clipped,
        ] {
            for before in [-60, -40, -21, -18, -10] {
                for (pause, busy) in [(-20., 0.), (-60., 0.), (-60., 9.)] {
                    for has_quiet in [true, false] {
                        for from in [
                            Profile::default(),
                            Profile::default().with_mode(false),
                            Profile::default().with_level(Level::Target, -12.),
                        ] {
                            let tuning = Tuning {
                                settings: Settings::default(),
                                verdict,
                                now: trial(-20, -60., busy),
                                before: trial(before, pause, 0.),
                                has_quiet,
                            };
                            for moved in [true, false] {
                                let note = tuned(Outcome::Tuned(tuning), from, moved);
                                assert!(!note.text.is_empty());
                                assert!(note.text.matches('.').count() <= 2, "{}", note.text);
                                assert!(fits(&note.text), "{}", note.text);
                                assert!(!note.tick || busy <= 3.);
                            }
                        }
                    }
                }
            }
        }
    }
}
