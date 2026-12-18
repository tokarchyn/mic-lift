use super::*;
use std::f64::consts::{SQRT_2, TAU};

const RATE: f64 = 48000.0;
const TICK: usize = 2880;
const ROOM: f32 = -65.0;

fn amplitude(db: f32) -> f32 {
    10.0_f32.powf(db / 20.0)
}

#[derive(Default)]
struct Mic {
    noise: u32,
    phase: f64,
}

impl Mic {
    fn samples(&mut self, count: usize, room: f32, voice: Option<f32>) -> Vec<f32> {
        (0..count)
            .map(|_| {
                self.noise = self
                    .noise
                    .wrapping_mul(1_664_525)
                    .wrapping_add(1_013_904_223);
                let uniform = (self.noise >> 8) as f32 / (1 << 24) as f32 * 2.0 - 1.0;
                self.phase += TAU * 220.0 / RATE;
                let tone = voice.map_or(0.0, |v| amplitude(v) * (SQRT_2 * self.phase.sin()) as f32);
                uniform * amplitude(room) * 3.0_f32.sqrt() + tone
            })
            .collect()
    }

    fn tick(&mut self, voice: Option<f32>) -> Vec<f32> {
        self.samples(TICK, ROOM, voice)
    }
}

fn feed(guide: &mut Guide, mic: &mut Mic, voice: Option<f32>, ticks: usize) -> Feedback {
    let mut last = Feedback::idle();
    for _ in 0..ticks {
        last = guide.feed(&mic.tick(voice));
        assert!(!last.done, "finished early: {last:?}");
    }
    last
}

fn until_done(guide: &mut Guide, mic: &mut Mic, voice: Option<f32>) -> usize {
    for ticks in 1..400 {
        if guide.feed(&mic.tick(voice)).done {
            return ticks;
        }
    }
    panic!("step never finished");
}

fn speak(guide: &mut Guide, mic: &mut Mic, step: Step, voice: f32) {
    guide.begin(step);
    feed(guide, mic, None, 9);
    speak_after_grace(guide, mic, step, voice);
}

fn speak_after_grace(guide: &mut Guide, mic: &mut Mic, step: Step, voice: f32) {
    let mut ticks = 0;
    let filled = loop {
        let feedback = guide.feed(&mic.tick(Some(voice)));
        if feedback.progress >= 1.0 {
            break feedback;
        }
        ticks += 1;
        assert!(ticks < 100, "{step:?} never filled");
    };
    assert_eq!(filled.message, "Got it. Finish your sentence.");
    until_done(guide, mic, None);
    let level = guide.level(step).unwrap();
    assert!((level - voice).abs() < 1.0, "{step:?} measured {level}");
}

#[test]
fn guided_takes_measure_room_and_voice_levels() {
    let mut guide = Guide::new(RATE);
    let mut mic = Mic::default();
    assert_eq!(guide.next(), Some(Step::Room));

    guide.begin(Step::Room);
    assert_eq!(feed(&mut guide, &mut mic, None, 1).message, "Get ready…");
    feed(&mut guide, &mut mic, None, 19);
    let heard = guide.feed(&mic.tick(Some(-30.0)));
    assert_eq!((heard.tone, heard.progress), (Tone::Warning, 0.0));
    let quiet_ticks = until_done(&mut guide, &mut mic, None);
    assert!(quiet_ticks as f64 * TICK as f64 / RATE >= ROOM_SECONDS);
    assert!((guide.level(Step::Room).unwrap() - ROOM).abs() < 1.0);

    guide.begin(Step::Normal);
    feed(&mut guide, &mut mic, None, 9);
    let clipping = feed(&mut guide, &mut mic, Some(-3.0), 5);
    assert_eq!((clipping.tone, clipping.progress), (Tone::Danger, 0.0));
    feed(&mut guide, &mut mic, None, 30);
    speak_after_grace(&mut guide, &mut mic, Step::Normal, -40.0);

    guide.begin(Step::Quiet);
    feed(&mut guide, &mut mic, None, 9);
    let too_loud = feed(&mut guide, &mut mic, Some(-40.0), 10);
    assert_eq!(too_loud.message, "Softer than your normal voice");
    assert_eq!(too_loud.progress, 0.0);
    feed(&mut guide, &mut mic, None, 30);
    speak_after_grace(&mut guide, &mut mic, Step::Quiet, -50.0);

    guide.begin(Step::Loud);
    feed(&mut guide, &mut mic, None, 9);
    let too_soft = feed(&mut guide, &mut mic, Some(-40.0), 10);
    assert_eq!(too_soft.message, "Louder, with more energy");
    speak_after_grace(&mut guide, &mut mic, Step::Loud, -30.0);

    assert_eq!(guide.next(), None);
    let clip = guide.test_clip().unwrap();
    assert_eq!(clip.pause.len(), (PAUSE_SECONDS * RATE) as usize);
    assert!(clip.samples.len() > clip.pause.end + 2 * (SPEECH_SECONDS * RATE) as usize);
}

#[test]
fn short_reading_prompts_after_a_pause_and_keeps_progress() {
    let mut guide = Guide::new(RATE);
    let mut mic = Mic::default();
    guide.begin(Step::Room);
    until_done(&mut guide, &mut mic, None);
    guide.begin(Step::Normal);
    let silent = feed(&mut guide, &mut mic, None, 100);
    assert_eq!(silent.message, "No voice detected · Check your microphone");

    let first = feed(&mut guide, &mut mic, Some(-40.), 24);
    assert!((0.5..1.).contains(&first.progress));
    let brief = feed(&mut guide, &mut mic, None, 12);
    assert_ne!(brief.tone, Tone::Warning);
    let repeat = feed(&mut guide, &mut mic, None, 10);
    assert_eq!(repeat.tone, Tone::Warning);
    assert_eq!(repeat.message, "Please read the sentence again");
    assert_eq!(repeat.progress, first.progress);
    assert_eq!(feed(&mut guide, &mut mic, None, 90).message, repeat.message);

    let resumed = feed(&mut guide, &mut mic, Some(-40.), 1);
    assert_eq!(resumed.tone, Tone::Good);
    assert!(resumed.progress > first.progress);
    let full = feed(&mut guide, &mut mic, Some(-40.), 20);
    assert_eq!(full.progress, 1.);
    until_done(&mut guide, &mut mic, None);
    assert_eq!(guide.next(), Some(Step::Quiet));
}

#[test]
fn out_of_range_readings_prompt_for_another_attempt() {
    let mut guide = Guide::new(RATE);
    let mut mic = Mic::default();
    guide.begin(Step::Room);
    until_done(&mut guide, &mut mic, None);
    speak(&mut guide, &mut mic, Step::Normal, -40.);
    for step in [Step::Quiet, Step::Loud] {
        guide.begin(step);
        feed(&mut guide, &mut mic, None, 9);
        feed(&mut guide, &mut mic, Some(-40.), 1);
        assert_ne!(
            feed(&mut guide, &mut mic, None, 25).message,
            "Please read the sentence again"
        );
        feed(&mut guide, &mut mic, Some(-40.), 30);
        let feedback = feed(&mut guide, &mut mic, None, 22);
        assert_eq!(feedback.progress, 0.);
        assert_eq!(feedback.message, "Please read the sentence again");
    }
}

#[test]
fn redoing_a_step_keeps_the_other_takes() {
    let mut guide = Guide::new(RATE);
    let mut mic = Mic::default();
    guide.begin(Step::Room);
    until_done(&mut guide, &mut mic, None);
    speak(&mut guide, &mut mic, Step::Normal, -40.0);
    speak(&mut guide, &mut mic, Step::Normal, -36.0);
    assert!(guide.level(Step::Room).is_some());
    assert_eq!(guide.next(), Some(Step::Quiet));
}

#[test]
fn first_round_spans_measured_levels() {
    let levels = Levels {
        room: -68.0,
        quiet: -52.0,
        normal: -42.0,
        loud: -30.0,
    };
    let first = Grid::first(&levels, -18.0);
    assert_eq!(first.boosts(), [40.0, 29.0, 18.0]);
    assert_eq!(first.floors(), [-71.0, -63.0, -55.0]);

    let edge = Axis::new(0., 0., 12., BOOST_LIMITS);
    assert_eq!(edge.values(), [0., 6., 12.]);

    let crowded = Grid::first(
        &Levels {
            room: -60.0,
            quiet: -57.0,
            normal: -50.0,
            loud: -40.0,
        },
        -18.0,
    );
    assert_eq!(crowded.floors(), [-68.0, -62.0, -56.0]);
    assert_eq!(crowded.boosts(), [45.0, 36.0, 26.0]);
}

fn test_clip(mic: &mut Mic) -> TestClip {
    let second = RATE as usize;
    let mut samples = mic.samples(2 * second, -68.0, Some(-42.0));
    let start = samples.len();
    samples.extend(mic.samples(2 * second, -68.0, None));
    let end = samples.len();
    samples.extend(mic.samples(2 * second, -68.0, Some(-52.0)));
    samples.extend(mic.samples(second, -68.0, Some(-30.0)));
    TestClip {
        samples,
        rate: RATE,
        pause: start..end,
        loud_start: 6 * second,
    }
}

fn explore() -> Round {
    let levels = Levels {
        room: -68.,
        quiet: -52.,
        normal: -42.,
        loud: -30.,
    };
    let base = Settings {
        smart: false,
        low_cut: true,
        peak: -3,
        ..Settings::default()
    };
    Round::explore(test_clip(&mut Mic::default()), levels, base).unwrap()
}

#[test]
fn first_round_offers_distinct_sounds_and_preserves_filters() {
    let round = explore();
    assert_eq!(round.cards.len(), 6);
    assert_eq!(round.required(), 2);
    assert_eq!(round.sections[2], 96000..192000);
    assert_eq!(round.sections[3], 192000..288000);
    assert_eq!(round.sections[4], 288000..336000);
    for (i, v) in round.cards.iter().enumerate() {
        let s = v.settings.unwrap();
        assert!(s.smart && s.low_cut && s.peak == -3);
        assert!(round.acceptable(v));
        assert_eq!(v.samples.len(), round.original.samples.len());
        assert_eq!(v.levels.len(), v.limiting.len());
        assert!(
            round.cards[..i]
                .iter()
                .all(|other| !sounds_same(&other.levels, &v.levels))
        );
    }
}

#[test]
fn low_floor_lifts_the_room_in_pauses() {
    let round = explore();
    let settings = Settings {
        boost_tenths: 400,
        floor: -80,
        ..Settings::default()
    };
    let open = round.process(settings);
    let gated = round.process(Settings {
        floor: -64,
        ..settings
    });
    assert!(open.signature[1] > gated.signature[1] + 20.);
    assert!(!round.acceptable(&open));
    assert!((gated.signature[1] + 68.).abs() < 1.);
    // The abrupt jump from quiet to loud still hits the limiter at +40 dB.
    assert!(gated.reduction() > 3.);
    assert!(!round.acceptable(&gated));
}

#[test]
fn narrowing_keeps_both_picks_and_reviews_the_exact_choice() {
    let first = explore();
    let second = first.advance(&[0, 1]);
    assert_eq!(second.phase, Phase::Refine);
    assert_eq!(
        second.cards.first().unwrap().settings,
        first.cards[0].settings
    );
    assert_eq!(
        second.cards.last().unwrap().settings,
        first.cards[1].settings
    );
    assert!((2..=4).contains(&second.cards.len()));
    for i in 0..second.cards.len() {
        let third = second.advance(&[i]);
        if third.phase == Phase::Review {
            assert_eq!(third.cards[1].settings, second.cards[i].settings);
            continue;
        }
        assert_eq!(third.phase, Phase::Decide);
        assert!(third.cards[0].delta(&third.cards[1]) >= 0.75);
        for winner in 0..2 {
            let review = third.advance(&[winner]);
            assert_eq!(review.phase, Phase::Review);
            assert!(review.cards[0].settings.is_none());
            assert_eq!(review.cards[1].settings, third.cards[winner].settings);
            assert!(Arc::ptr_eq(
                &review.cards[1].samples,
                &third.cards[winner].samples
            ));
        }
    }
}

#[test]
fn settings_interpolate_in_device_units() {
    let a = Settings {
        boost_tenths: 150,
        floor: -54,
        goal: -21,
        ..Settings::default()
    };
    let b = Settings {
        boost_tenths: 390,
        floor: -71,
        goal: -15,
        ..a
    };
    assert_eq!(
        between(a, b, 2),
        Settings {
            boost_tenths: 230,
            floor: -60,
            goal: -19,
            ..a
        }
    );
    assert_eq!(
        between(a, b, 4),
        Settings {
            boost_tenths: 310,
            floor: -65,
            goal: -17,
            ..a
        }
    );
}

#[test]
fn single_distinct_version_goes_directly_to_review() {
    let mut clip = test_clip(&mut Mic::default());
    clip.samples.fill(0.);
    let levels = Levels {
        room: -68.,
        quiet: -52.,
        normal: -42.,
        loud: -30.,
    };
    let one = Round::explore(clip, levels, Settings::default()).unwrap();
    assert_eq!(one.cards.len(), 1);
    assert_eq!(one.required(), 1);
    assert_eq!(one.advance(&[0]).phase, Phase::Review);
}

#[test]
fn bars_keep_the_loudest_window_in_each_span() {
    assert_eq!(bars(&[1., 5., 2., 8., 3., 4.], 3), [5., 8., 4.]);
    assert_eq!(bars(&[1., 2.], 4), [1., 1., 2., 2.]);
    assert!(bars(&[], 4).is_empty());
}

#[test]
fn limiter_activity_is_reported_per_window() {
    let mut clip = vec![0.01; 4800];
    clip.extend(vec![0.9; 4800]);
    let settings = Settings {
        smart: false,
        boost_tenths: 0,
        ..Settings::default()
    };
    let rendered = render(&clip, RATE, settings, 2400);
    assert_eq!(rendered.samples.len(), clip.len());
    assert_eq!(rendered.limiting.len(), 4);
    assert!(rendered.limiting[0] < 0.01);
    assert!(rendered.limiting[3] > 1.0);
}

#[test]
fn resampling_keeps_the_pause_in_place() {
    let clip = TestClip {
        samples: vec![0.25; 48000],
        rate: 48000.0,
        pause: 24000..36000,
        loud_start: 42000,
    };
    let resampled = clip.resample(44100.0);
    assert_eq!(resampled.samples.len(), 44100);
    assert_eq!(resampled.pause, 22050..33075);
    assert_eq!(resampled.loud_start, 38588);
    assert!(resampled.samples.iter().all(|&x| x == 0.25));
}
