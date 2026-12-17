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
                self.noise = self.noise.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let uniform = (self.noise >> 8) as f32 / (1 << 24) as f32 * 2.0 - 1.0;
                self.phase += TAU * 220.0 / RATE;
                let tone = voice.map_or(0.0, |v| {
                    amplitude(v) * (SQRT_2 * self.phase.sin()) as f32
                });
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

    assert!(guide.complete());
    let clip = guide.test_clip().unwrap();
    assert_eq!(clip.pause.len(), (PAUSE_SECONDS * RATE) as usize);
    assert!(clip.samples.len() > clip.pause.end + 2 * (SPEECH_SECONDS * RATE) as usize);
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
fn first_round_spans_measured_levels_and_narrows_around_picks() {
    let levels = Levels {
        room: -68.0,
        quiet: -52.0,
        normal: -42.0,
        loud: -30.0,
    };
    let first = Grid::first(&levels, -18.0);
    assert_eq!(first.boosts(), [40.0, 29.0, 18.0]);
    assert_eq!(first.floors(), [-71.0, -63.0, -55.0]);

    let second = first.narrow(&[(29.0, -63.0)]);
    assert_eq!(second.boosts(), [35.0, 29.0, 23.0]);
    assert_eq!(second.floors(), [-67.0, -63.0, -59.0]);

    let third = second.narrow(&[(35.0, -67.0), (29.0, -63.0)]);
    assert_eq!(third.boosts(), [35.0, 32.0, 29.0]);
    assert_eq!(third.floors(), [-67.0, -65.0, -63.0]);

    let edge = Grid {
        boost: Axis { lo: 0.0, hi: 12.0 },
        floor: Axis {
            lo: -90.0,
            hi: -78.0,
        },
    }
    .narrow(&[(0.0, -90.0)]);
    assert_eq!(edge.boosts(), [6.0, 3.0, 0.0]);
    assert_eq!(edge.floors(), [-90.0, -87.0, -84.0]);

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
    }
}

#[test]
fn rounds_hide_versions_that_sound_the_same() {
    let clip = test_clip(&mut Mic::default());
    let grid = Grid {
        boost: Axis { lo: 40.0, hi: 60.0 },
        floor: Axis {
            lo: -63.0,
            hi: -55.0,
        },
    };
    let round = Round::new(grid, &clip, Settings::default());
    assert_eq!(round.clips.len(), ORIGINAL + 1);
    assert_eq!(round.original.len(), round.variants[0].levels.len());
    assert!(round.variants.iter().all(|v| v.limiting.len() == v.levels.len()));
    assert!(round.clips.iter().all(|c| c.len() == clip.samples.len()));
    for (i, variant) in round.variants.iter().enumerate() {
        if i < 6 {
            assert_eq!(variant.same_as, Some(6 + i % 3), "variant {i}");
        } else {
            assert_eq!(variant.same_as, None, "variant {i}");
            assert!(variant.pause < -60.0, "variant {i} pause {}", variant.pause);
        }
    }
    let full = &round.variants[6];
    assert!((full.voice + 18.0).abs() < 1.5, "voice {}", full.voice);
}

#[test]
fn low_floor_lifts_the_room_in_pauses() {
    let clip = test_clip(&mut Mic::default());
    let grid = Grid {
        boost: Axis { lo: 40.0, hi: 40.0 },
        floor: Axis {
            lo: -80.0,
            hi: -64.0,
        },
    };
    let round = Round::new(grid, &clip, Settings::default());
    let (open, gated) = (&round.variants[6], &round.variants[8]);
    assert!(open.pause > gated.pause + 20.0, "{} vs {}", open.pause, gated.pause);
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
    };
    let resampled = clip.resample(44100.0);
    assert_eq!(resampled.samples.len(), 44100);
    assert_eq!(resampled.pause, 22050..33075);
    assert!(resampled.samples.iter().all(|&x| x == 0.25));
}
