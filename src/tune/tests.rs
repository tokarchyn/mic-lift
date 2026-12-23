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

fn say_words(guide: &mut Guide, mic: &mut Mic, words: usize) -> Feedback {
    for _ in 0..words {
        feed(guide, mic, Some(-40.0), 4);
        feed(guide, mic, None, 6);
    }
    feed(guide, mic, None, 1)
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

    guide.begin(Step::Short);
    feed(&mut guide, &mut mic, None, 9);
    say_words(&mut guide, &mut mic, 2);
    feed(&mut guide, &mut mic, Some(-40.0), 4);
    until_done(&mut guide, &mut mic, None);
    assert!((guide.level(Step::Short).unwrap() + 40.0).abs() < 2.0);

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
    let seconds = |samples: usize| samples as f64 / RATE;
    assert!(seconds(clip.quiet_start - clip.pause.end) > 3.0 * 0.24);
    assert!(seconds(clip.loud_start - clip.quiet_start) > SPEECH_SECONDS);
    assert!((LOUD_SECONDS..2.0).contains(&seconds(clip.samples.len() - clip.loud_start)));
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
    assert_eq!(guide.next(), Some(Step::Short));
}

#[test]
fn short_take_finishes_after_three_separate_words() {
    let mut guide = Guide::new(RATE);
    let mut mic = Mic::default();
    guide.begin(Step::Room);
    until_done(&mut guide, &mut mic, None);
    guide.begin(Step::Short);
    feed(&mut guide, &mut mic, None, 9);

    feed(&mut guide, &mut mic, Some(-40.0), 1);
    assert_eq!(feed(&mut guide, &mut mic, None, 6).progress, 0.0);
    assert_eq!(say_words(&mut guide, &mut mic, 1).progress, 1.0 / 3.0);
    let waiting = feed(&mut guide, &mut mic, None, 20);
    assert_eq!(waiting.message, "Two more words, one at a time");
    assert_eq!(say_words(&mut guide, &mut mic, 1).progress, 2.0 / 3.0);
    assert_eq!(
        feed(&mut guide, &mut mic, None, 20).message,
        "One more word"
    );
    assert_eq!(feed(&mut guide, &mut mic, Some(-40.0), 4).progress, 1.0);
    until_done(&mut guide, &mut mic, None);
    assert_eq!(guide.next(), Some(Step::Normal));
}

#[test]
fn words_run_together_count_as_one() {
    let mut guide = Guide::new(RATE);
    let mut mic = Mic::default();
    guide.begin(Step::Room);
    until_done(&mut guide, &mut mic, None);
    guide.begin(Step::Short);
    feed(&mut guide, &mut mic, None, 9);
    for _ in 0..3 {
        feed(&mut guide, &mut mic, Some(-40.0), 4);
        feed(&mut guide, &mut mic, None, 2);
    }
    let together = feed(&mut guide, &mut mic, None, 20);
    assert_eq!(together.progress, 1.0 / 3.0);
    assert_eq!(together.message, "Two more words, one at a time");
}

#[test]
fn one_short_phrase_fills_the_loud_take() {
    let mut guide = Guide::new(RATE);
    let mut mic = Mic::default();
    guide.begin(Step::Room);
    until_done(&mut guide, &mut mic, None);
    speak(&mut guide, &mut mic, Step::Normal, -40.0);
    guide.begin(Step::Loud);
    feed(&mut guide, &mut mic, None, 9);
    feed(&mut guide, &mut mic, Some(-30.0), 12);
    until_done(&mut guide, &mut mic, None);
    assert!((guide.level(Step::Loud).unwrap() + 30.0).abs() < 1.0);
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
    assert_eq!(guide.next(), Some(Step::Short));
}

const LEVELS: Levels = Levels {
    room: -68.0,
    quiet: -52.0,
    normal: -42.0,
    loud: -30.0,
};

#[test]
fn boosts_climb_evenly_until_the_quiet_voice_reaches_the_target() {
    let boosts = LEVELS.boosts(-18.0);
    assert_eq!((boosts[0], boosts[BOOST_STEPS - 1]), (6.0, 34.0));
    assert!(boosts.windows(2).all(|pair| pair[1] - pair[0] >= 2.0));

    let hot = Levels {
        quiet: -14.0,
        ..LEVELS
    };
    assert_eq!(hot.boosts(-18.0)[0], 2.0);
    assert_eq!(hot.boosts(-18.0)[BOOST_STEPS - 1], 12.0);

    let faint = Levels {
        quiet: -85.0,
        ..LEVELS
    };
    assert_eq!(faint.boosts(-12.0)[BOOST_STEPS - 1], 60.0);
}

#[test]
fn thresholds_start_above_the_room() {
    assert_eq!(LEVELS.floors(), [-65.0, -63.0, -61.0, -59.0, -57.0]);

    let clear = Levels {
        quiet: -40.0,
        ..LEVELS
    };
    assert_eq!(clear.floors()[0], -58.0);

    let silent = Levels {
        room: -120.0,
        quiet: -110.0,
        ..LEVELS
    };
    assert_eq!(silent.floors(), [-90.0; 5]);
    let roaring = Levels {
        room: -30.0,
        ..LEVELS
    };
    assert_eq!(roaring.floors(), [-30.0; 5]);
}

#[test]
fn choices_are_spread_from_first_to_last() {
    let chosen = |count| spread(count).collect::<Vec<_>>();
    assert_eq!(chosen(0), []);
    assert_eq!(chosen(1), [0]);
    assert_eq!(chosen(4), [0, 1, 2, 3]);
    assert_eq!(chosen(7), [0, 1, 2, 4, 5, 6]);
    assert_eq!(chosen(11), [0, 2, 4, 6, 8, 10]);
}

fn words(mic: &mut Mic, seconds: usize, room: f32, voice: f32) -> Vec<f32> {
    let part = RATE as usize / 2;
    (0..seconds * 2)
        .flat_map(|i| mic.samples(part, room, (i % 2 == 1).then_some(voice)))
        .collect()
}

fn test_clip(mic: &mut Mic, room_while_speaking: f32) -> TestClip {
    let second = RATE as usize;
    let mut samples = words(mic, 2, room_while_speaking, -42.0);
    let start = samples.len();
    samples.extend(mic.samples(2 * second, -68.0, None));
    let end = samples.len();
    samples.extend(words(mic, 1, room_while_speaking, -42.0));
    samples.extend(words(mic, 2, room_while_speaking, -52.0));
    samples.extend(words(mic, 1, room_while_speaking, -30.0));
    TestClip {
        samples,
        rate: RATE,
        pause: start..end,
        quiet_start: 5 * second,
        loud_start: 7 * second,
    }
}

fn explore() -> Round {
    explore_with_room(-68.0)
}

fn explore_with_room(room_while_speaking: f32) -> Round {
    let base = Settings {
        smart: false,
        low_cut: true,
        peak: -3,
        ..Settings::default()
    };
    let clip = test_clip(&mut Mic::default(), room_while_speaking);
    Round::explore(clip, LEVELS, base).unwrap()
}

#[test]
fn first_round_offers_distinct_sounds_and_preserves_filters() {
    let round = explore();
    assert_eq!(round.cards.len(), 6);
    assert_eq!(round.required(), 2);
    assert_eq!(round.sections[2], 96000..192000);
    assert_eq!(round.sections[SHORT], 192000..240000);
    assert_eq!(round.sections[4], 240000..336000);
    assert_eq!(round.sections[5], 336000..384000);
    for (i, v) in round.cards.iter().enumerate() {
        let s = v.settings.unwrap();
        assert!(s.smart && s.low_cut && s.peak == -3 && s.goal == -18);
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
fn first_round_runs_from_a_gentle_boost_to_a_strong_one() {
    let round = explore();
    let boosts: Vec<f32> = round
        .cards
        .iter()
        .map(|v| v.settings.unwrap().boost())
        .collect();
    assert_eq!(boosts, [6., 11., 17., 23., 28., 34.]);
    let quiet: Vec<f32> = round.cards.iter().map(|v| v.signature[3]).collect();
    assert!(quiet.windows(2).all(|pair| pair[1] > pair[0] + 2.));
}

#[test]
fn noise_between_words_rules_out_a_threshold_that_pauses_alone_would_allow() {
    let round = explore();
    let settings = Settings {
        boost_tenths: 280,
        floor: -71,
        ..Settings::default()
    };
    let noisy = round.process(settings);
    assert!(noisy.signature[1] <= round.original.signature[1] + 6.);
    assert!(round.noise_lift(&noisy) > MAX_NOISE_LIFT);
    assert!(!round.acceptable(&noisy));

    let clean = round.cleanest(settings, &LEVELS.floors()).unwrap();
    assert!(clean.settings.unwrap().floor >= -65);
    assert!(round.noise_lift(&clean) <= MAX_NOISE_LIFT);
}

#[test]
fn a_room_that_gets_louder_during_speech_raises_the_threshold() {
    let round = explore_with_room(-60.0);
    assert!((round.room + 60.).abs() < 1.5, "{}", round.room);
    assert_eq!(round.cards.len(), 6);
    for v in &round.cards {
        assert!(v.settings.unwrap().floor >= -58);
        assert!(round.noise_lift(v) <= MAX_NOISE_LIFT);
    }
}

#[test]
fn heavy_limiting_rules_out_a_strong_boost() {
    let mut round = explore();
    let mut mic = Mic::default();
    let mut samples = mic.samples(RATE as usize, -68.0, Some(-52.0));
    samples.extend(mic.samples(RATE as usize, -68.0, Some(-30.0)));
    round.original.levels = windows(&samples, (RATE * WINDOW_SECONDS) as usize);
    round.original.samples = Arc::new(samples);
    let boosted = |boost_tenths| {
        round.process(Settings {
            boost_tenths,
            floor: -64,
            ..Settings::default()
        })
    };
    let (gentle, strong) = (boosted(100), boosted(400));
    assert!(gentle.reduction() < MAX_REDUCTION && round.acceptable(&gentle));
    assert!(strong.reduction() > MAX_REDUCTION && !round.acceptable(&strong));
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
    let mut clip = test_clip(&mut Mic::default(), -68.0);
    clip.samples.fill(0.);
    let one = Round::explore(clip, LEVELS, Settings::default()).unwrap();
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
        quiet_start: 40000,
        loud_start: 42000,
    };
    let resampled = clip.resample(44100.0);
    assert_eq!(resampled.samples.len(), 44100);
    assert_eq!(resampled.pause, 22050..33075);
    assert_eq!(resampled.quiet_start, 36750);
    assert_eq!(resampled.loud_start, 38588);
    assert!(resampled.samples.iter().all(|&x| x == 0.25));
}
