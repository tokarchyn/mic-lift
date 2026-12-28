use super::*;
use crate::dsp::{LOOK, Processor, db};
use std::f64::consts::{SQRT_2, TAU};

fn amplitude(db: f32) -> f32 {
    10.0_f32.powf(db / 20.0)
}

fn rendered(clip: &[f32], settings: Settings) -> Vec<f32> {
    let mut processor = Processor::new(48000., settings);
    clip.iter().map(|&x| processor.process(x)).collect()
}

fn booth(clip: &[f32], settings: Settings, output_rate: f64) -> (Booth, Arc<Rehearsal>) {
    let state = Arc::<Rehearsal>::default();
    state.settings.store(settings);
    let clip = Arc::new(clip.to_vec());
    (
        Booth::new(state.clone(), clip, 48000., output_rate, 0, None),
        state,
    )
}

#[test]
fn preview_sounds_like_the_live_settings_on_every_channel() {
    let clip: Vec<f32> = (0..9600).map(|i| 0.05 * (0.04 * i as f32).sin()).collect();
    let settings = Settings::default();
    let expected = rendered(&clip, settings);
    let (mut booth, state) = booth(&clip, settings, 48000.);
    let mut heard = vec![];
    while !state.finished.load(Relaxed) {
        let (mut stereo, mut mono) = ([0.; 512], [0.; 256]);
        unsafe {
            booth
                .process(&[buffer(&mut stereo, 2), buffer(&mut mono, 1)])
                .unwrap()
        };
        for (pair, &one) in stereo.chunks(2).zip(&mono) {
            assert_eq!(pair, [one, one]);
        }
        heard.extend(mono);
    }
    assert_eq!(heard[1..=clip.len()], expected);
    assert_eq!(state.position.load(Relaxed), clip.len());
}

#[test]
fn preview_without_enhancement_leaves_the_voice_untouched() {
    let clip: Vec<f32> = (0..4800).map(|i| 0.9 * (0.04 * i as f32).sin()).collect();
    let (mut booth, _) = booth(&clip, Settings::UNTOUCHED, 48000.);
    let mut heard = vec![0.; clip.len() + LOOK + 1];
    unsafe { booth.process(&[buffer(&mut heard, 1)]).unwrap() };
    for (heard, spoken) in heard[LOOK + 1..].iter().zip(&clip) {
        assert!((heard - spoken).abs() < 1e-6);
    }
}

#[test]
fn preview_follows_the_settings_while_it_plays() {
    let clip: Vec<f32> = (0..96000).map(|i| 0.01 * (0.04 * i as f32).sin()).collect();
    let manual = |boost_tenths| Settings {
        smart: false,
        boost_tenths,
        ..Settings::default()
    };
    let (mut booth, state) = booth(&clip, manual(0), 48000.);
    let mut loudest = || {
        let mut out = vec![0.; 24000];
        unsafe { booth.process(&[buffer(&mut out, 1)]).unwrap() };
        out[12000..].iter().fold(0f32, |peak, x| peak.max(x.abs()))
    };
    assert!((db(loudest()) + 40.).abs() < 0.1);
    state.settings.store(manual(200));
    assert!((db(loudest()) + 20.).abs() < 0.1);
}

#[test]
fn seeking_preserves_the_gain_history_and_limiter_delay() {
    let mut clip = vec![0.01; 24000];
    clip[..9600].fill(0.2);
    clip[9800] = 1.;
    let settings = Settings {
        low_cut: true,
        ..Settings::default()
    };
    let (mut reference, _) = booth(&clip, settings, 48000.);
    let mut all = vec![0.; clip.len() + LOOK + 1];
    unsafe { reference.process(&[buffer(&mut all, 1)]).unwrap() };
    for start in [1, 9600, 9800, 12000, 23999] {
        let state = Arc::<Rehearsal>::default();
        state.settings.store(settings);
        let mut seek = Booth::new(
            state.clone(),
            Arc::new(clip.clone()),
            48000.,
            48000.,
            start,
            None,
        );
        let mut part = vec![0.; (clip.len() - start).min(1000)];
        unsafe { seek.process(&[buffer(&mut part, 1)]).unwrap() };
        let at = start + LOOK + 1;
        assert_eq!(part, all[at..at + part.len()]);
        assert_eq!(state.position.load(Relaxed), start + part.len());
    }
}

#[test]
fn a_looped_part_sounds_the_same_every_time_and_never_finishes() {
    let mut clip: Vec<f32> = (0..48000).map(|i| 0.02 * (0.04 * i as f32).sin()).collect();
    clip[4000..9000].iter_mut().for_each(|x| *x *= 20.);
    let settings = Settings::default();
    let whole = rendered(&clip, settings);
    let state = Arc::<Rehearsal>::default();
    state.settings.store(settings);
    let part = 9600..24000;
    let mut booth = Booth::new(
        state.clone(),
        Arc::new(clip),
        48000.,
        48000.,
        part.start + 1200,
        Some(part.clone()),
    );
    let mut play = |count: usize| {
        let mut heard = vec![0.; count];
        unsafe { booth.process(&[buffer(&mut heard, 1)]).unwrap() };
        assert!(part.contains(&state.position.load(Relaxed)));
        assert!(!state.finished.load(Relaxed));
        heard
    };
    play(part.len() - 1200);
    let (first, second) = (play(part.len()), play(part.len()));
    assert_eq!(first, second);
    assert_eq!(first[0], 0.);
    let delayed = &whole[part.start + LOOK..];
    assert_eq!(first[300..14000], delayed[300..14000]);

    state.settings.store(Settings::UNTOUCHED);
    let quiet = play(part.len());
    assert!(quiet[9600..].iter().all(|x| x.abs() < 0.021));
}

#[test]
fn a_changed_setting_never_bursts_at_the_start_of_the_next_lap() {
    let clip: Vec<f32> = (0..48000).map(|i| 0.002 * (0.04 * i as f32).sin()).collect();
    let boosted = Settings {
        floor: -72,
        ..Settings::default()
    };
    let gated = Settings {
        floor: -45,
        ..Settings::default()
    };
    let loudest = |part: &[f32]| part.iter().fold(0_f32, |most, x| most.max(x.abs()));
    for next in [gated, Settings::UNTOUCHED] {
        let state = Arc::<Rehearsal>::default();
        state.settings.store(boosted);
        let lap = 19200..38400;
        let start = lap.start;
        let mut booth =
            Booth::new(state.clone(), Arc::new(clip.clone()), 48000., 48000., start, Some(lap));
        let mut play = |count: usize| {
            let mut heard = vec![0.; count];
            unsafe { booth.process(&[buffer(&mut heard, 1)]).unwrap() };
            heard
        };
        assert!(loudest(&play(9600)) > 0.004);
        state.settings.store(next);
        play(9600);
        assert!(loudest(&play(4800)) < 0.0022);
    }
}

#[test]
fn a_loop_from_the_very_start_keeps_its_place() {
    let clip = vec![0.05; 9600];
    let state = Arc::<Rehearsal>::default();
    let mut booth = Booth::new(
        state.clone(),
        Arc::new(clip),
        48000.,
        48000.,
        0,
        Some(0..4800),
    );
    for lap in 0..3 {
        let mut heard = vec![0.; 4800];
        unsafe { booth.process(&[buffer(&mut heard, 1)]).unwrap() };
        assert_eq!(heard[0], 0., "lap {lap}");
        assert!(heard[2400] > 0.04, "lap {lap}");
    }
}

#[test]
fn preview_keeps_its_speed_at_any_output_rate() {
    for rate in [16000., 24000., 44100., 48000., 96000.] {
        let (mut booth, state) = booth(&[0.1; 48000], Settings::default(), rate);
        let mut blocks = 0.;
        while !state.finished.load(Relaxed) {
            unsafe { booth.process(&[buffer(&mut [0.; 256], 1)]).unwrap() };
            blocks += 1.;
        }
        assert!((blocks * 256. / rate - 1.).abs() < 0.03);
    }
}

#[test]
fn switching_to_fixed_resets_large_boost_only_once() {
    for (boost, expected) in [(240, 240), (241, 156), (600, 156)] {
        let mut s = Settings {
            boost_tenths: boost,
            ..Settings::default()
        };
        s.switch_mode(false);
        assert_eq!(s.boost_tenths, expected);
        s.boost_tenths = 600;
        s.switch_mode(false);
        assert_eq!(s.boost_tenths, 600);
    }
}

#[test]
fn lookahead_handles_both_polarities() {
    let mut p = Processor::new(
        48000.0,
        Settings {
            smart: false,
            ..Settings::default()
        },
    );
    for i in 0..2 * LOOK + 2 {
        let pulse = |n| {
            if n == 0 {
                1.0
            } else if n == LOOK + 1 {
                -1.0
            } else {
                0.0
            }
        };
        let expected = if i < LOOK {
            0.0
        } else {
            pulse(i - LOOK) * amplitude(-2.0)
        };
        assert!((p.process(pulse(i)) - expected).abs() < 1e-5);
    }
}

#[test]
fn independent_device_clocks() {
    for ppm in [-300, 0, 300] {
        let (mut input, mut output) = stream::stream(
            Settings {
                smart: false,
                ..Settings::default()
            },
            48000.0,
            48000.0,
            1024,
        );
        let mut phase = 0.0;
        let mut count = 0;
        for _ in 0..8000 {
            phase += 512.0 * (1.0 + f64::from(ppm) * 1e-6);
            while phase >= 256.0 {
                for _ in 0..256 {
                    input.push(0.7 * (0.027 * count as f32).sin());
                    count += 1;
                }
                phase -= 256.0;
            }
            output.render(512, |_, y| assert!(y.abs() <= amplitude(-2.0) + 1e-5));
        }
        assert_eq!((input.overruns, output.underruns), (0, 0));
        assert!(output.shared.levels().output > db(0.785));
    }
}

// Measure only the last 200 ms to allow the envelopes to settle.
fn tone(p: &mut Processor, s: Settings, rate: usize, input: f32, hz: f64) -> f32 {
    p.configure(s);
    let mut sum = 0.0;
    for i in 0..rate {
        let x = SQRT_2 * (TAU * hz * i as f64 / rate as f64).sin();
        let y = p.process(x as f32 * amplitude(input));
        assert!(y.abs() <= amplitude(s.peak.into()) + 1e-6);
        if i >= rate - rate / 5 {
            sum += f64::from(y).powi(2);
        }
    }
    db((sum / (rate / 5) as f64).sqrt() as f32)
}

#[test]
fn voice_envelopes_floor_target_and_recovery() {
    for rate in [48000, 44100] {
        let expect = |p: &mut Processor, s, input, expected: f32| {
            let measured = tone(p, s, rate, input, 1000.0);
            assert!(
                (measured - expected).abs() < 0.15,
                "{input} dB in, {measured} out, expected {expected}"
            );
        };
        let mut s = Settings::default();
        let mut p = Processor::new(rate as f64, s);
        for (input, expected) in [
            (-65., -65.),
            (-40., -24.4),
            (-24., -18.),
            (-12., -12.),
            (-65., -65.),
        ] {
            expect(&mut p, s, input, expected);
        }
        s.boost_tenths = 600;
        let mut p = Processor::new(rate as f64, s);
        for (input, expected) in [(-60., -60.), (-49., -33.5), (-40., -18.)] {
            expect(&mut p, s, input, expected);
        }
        s.goal = -22;
        expect(&mut p, s, -40., -22.);
        s.floor = -90;
        s.goal = -18;
        expect(&mut p, s, -78., -18.);
        s.peak = -9;
        p.configure(s);
        let mut peak = p.process(-1.0).abs();
        for _ in 0..2 * LOOK {
            peak = peak.max(p.process(0.0).abs());
        }
        assert!((db(peak) + 9.0).abs() < 0.001);
        tone(&mut p, s, rate, -70., 1000.);
        expect(&mut p, s, -70., -18.);
    }
}

#[test]
fn boost_opens_within_the_first_letter_of_a_word() {
    for rate in [48000, 44100] {
        let s = Settings {
            boost_tenths: 300,
            floor: -65,
            goal: -10,
            ..Settings::default()
        };
        let mut p = Processor::new(rate as f64, s);
        tone(&mut p, s, rate, -70., 1000.);
        for i in 0..rate * 3 / 100 {
            let x = SQRT_2 * (TAU * 1000. * i as f64 / rate as f64).sin();
            p.process(x as f32 * amplitude(-40.));
        }
        assert!(p.applied_db > 26., "{}", p.applied_db);
    }
}

#[test]
fn manual_ceiling_overload_guard_and_low_cut() {
    for rate in [48000, 44100] {
        let mut s = Settings {
            smart: false,
            boost_tenths: 600,
            ..Settings::default()
        };
        let mut p = Processor::new(rate as f64, s);
        assert!((tone(&mut p, s, rate, -84., 1000.) + 24.0).abs() < 0.15);
        for peak in -12..=0 {
            s.peak = peak;
            p.configure(s);
            let ceiling = amplitude(peak.into());
            assert!(p.process(1.0).abs() <= ceiling + 1e-6);
            for _ in 1..LOOK {
                p.process(0.0);
            }
            assert!((p.process(0.0) - ceiling).abs() < 1e-6);
        }
        s.boost_tenths = 0;
        let mut p = Processor::new(rate as f64, s);
        s.low_cut = true;
        assert!(tone(&mut p, s, rate, -30., 25.) < -48.);
        assert!((tone(&mut p, s, rate, -30., 1000.) + 30.).abs() < 0.05);
        s.low_cut = false;
        assert!((tone(&mut p, s, rate, -30., 25.) + 30.).abs() < 0.05);
    }
}

fn buffer(samples: &mut [f32], channels: u32) -> AudioBuffer {
    AudioBuffer {
        mData: samples.as_mut_ptr().cast(),
        mDataByteSize: size_of_val(samples) as u32,
        mNumberChannels: channels,
    }
}

#[test]
fn stereo_io() {
    for rate in [48000., 44100.] {
        for planar in [false, true] {
            for smart in [false, true] {
                let (mut input, mut output) = stream::stream(
                    Settings {
                        smart,
                        goal: -12,
                        ..Settings::default()
                    },
                    48000.0,
                    rate,
                    768,
                );
                let mut clock = 0.0;
                let mut peak = 0.0f32;
                let mut limited = false;
                for k in 0..200 {
                    clock += 48000.0 / rate;
                    while clock >= 1.0 {
                        clock -= 1.0;
                        let mut samples = [0.0; 512];
                        for i in 0..256 {
                            let x = (if k > 100 { 0.85 } else { 0.05 })
                                * (0.04 * (k * 256 + i) as f32).sin();
                            samples[if planar { i } else { 2 * i }] = x;
                            samples[if planar { i + 256 } else { 2 * i + 1 }] = x;
                        }
                        let buffers = planes(&mut samples, planar);
                        unsafe {
                            input.process(&buffers).unwrap();
                        }
                    }
                    let mut samples = [f32::NAN; 512];
                    let buffers = planes(&mut samples, planar);
                    unsafe {
                        output.process(&buffers).unwrap();
                    }
                    for i in 0..256 {
                        let y = samples[if planar { i } else { 2 * i }];
                        assert_eq!(y, samples[if planar { i + 256 } else { 2 * i + 1 }]);
                        assert!(y.abs() < 0.795);
                        if k < 95 {
                            peak = peak.max(y.abs());
                        }
                        limited |= y.abs() > 0.79;
                    }
                }
                assert!(limited && (db(peak / 0.05) - 15.6).abs() < 0.01);
                assert_eq!((input.overruns, output.underruns), (0, 0));
            }
        }
    }
}

fn planes(samples: &mut [f32], planar: bool) -> Vec<AudioBuffer> {
    if planar {
        let (l, r) = samples.split_at_mut(256);
        vec![buffer(l, 1), buffer(r, 1)]
    } else {
        vec![buffer(samples, 2)]
    }
}

#[test]
fn unexpected_output_is_silenced() {
    let (_, mut output) = stream::stream(Settings::default(), 48000., 48000., 768);
    let mut mono = [1.0; 256];
    assert!(unsafe { output.process(&[buffer(&mut mono, 1)]) }.is_none());
    assert_eq!(mono, [0.0; 256]);
}

#[test]
fn mono_and_non_finite_samples_recover_after_starvation() {
    let (mut input, mut output) = stream::stream(
        Settings {
            smart: false,
            boost_tenths: 0,
            ..Settings::default()
        },
        48000.,
        48000.,
        768,
    );
    let mut mono = [0.125; 1024];
    mono[..3].copy_from_slice(&[f32::NAN, f32::INFINITY, f32::NEG_INFINITY]);
    unsafe { input.process(&[buffer(&mut mono, 1)]).unwrap() };
    output.render(256, |i, y| {
        assert_eq!(y, if i < LOOK + 3 { 0.0 } else { 0.125 });
    });
    output.render(1024, |i, y| {
        if i >= 768 {
            assert_eq!(y, 0.0);
        }
    });
    assert_eq!(output.underruns, 1);
    output.render(256, |_, y| assert_eq!(y, 0.0));
    mono.fill(0.25);
    unsafe { input.process(&[buffer(&mut mono, 1)]).unwrap() };
    output.render(256, |i, y| {
        if i > LOOK + 3 {
            assert!((y - 0.25).abs() < 1e-6);
        }
    });
    assert_eq!(output.underruns, 1);
}

#[test]
fn source_rates_resample_to_output_rate() {
    for (input_rate, output_rate) in [
        (16000.0, 48000.0),
        (24000.0, 44100.0),
        (44100.0, 48000.0),
        (96000.0, 44100.0),
    ] {
        let (mut input, mut output) = stream::stream(
            Settings {
                smart: false,
                boost_tenths: 0,
                ..Settings::default()
            },
            input_rate,
            output_rate,
            768,
        );
        let mut owed = 0.0;
        let mut count = 0.0;
        for _ in 0..2000 {
            owed += 512.0 * input_rate / output_rate;
            while owed >= 1.0 {
                input.push(0.5 * (TAU * 300.0 * count / input_rate).sin() as f32);
                count += 1.0;
                owed -= 1.0;
            }
            output.render(512, |_, y| assert!(y.abs() <= 0.5 + 1e-5));
        }
        assert_eq!((input.overruns, output.underruns), (0, 0));
        assert!((output.shared.levels().output - db(0.5)).abs() < 0.05);
    }
}

#[test]
fn tap_keeps_the_loudest_sample_of_any_channel_layout_until_read() {
    let peak = Arc::<Peak>::default();
    let mut tap = Tap(peak.clone());
    let mut four = [0.1, -0.5, 0.2, f32::NAN, 0.0, 0.3, -0.05, 0.4];
    let mut plane = [0.25; 4];
    unsafe { tap.process(&[buffer(&mut four, 4), buffer(&mut plane, 1)]).unwrap() };
    let mut quiet = [0.01; 2];
    unsafe { tap.process(&[buffer(&mut quiet, 2)]).unwrap() };
    assert!((peak.take() - db(0.5)).abs() < 1e-4);
    assert_eq!(peak.take(), db(0.));
    let mut odd = [0.9; 3];
    assert!(unsafe { tap.process(&[buffer(&mut odd, 2)]) }.is_none());
}
