use super::*;
use crate::{hear::analysis::Kind, library::Kind as Row};

const ROOM: f32 = 0.0006;
const VOICE: f32 = 0.03;

fn recorded(rate: f64, parts: &[(f32, f64)]) -> (Recording, Progress) {
    let mut recording = Recording::new(rate);
    let mut progress = Progress::Waiting;
    for &(amplitude, seconds) in parts {
        let mut left = (seconds * rate) as usize;
        while left > 0 && !matches!(progress, Progress::Done | Progress::Unheard) {
            let count = left.min((rate * 0.06) as usize);
            let start = recording.samples.len();
            let chunk: Vec<f32> = (start..start + count)
                .map(|i| if i % 2 == 0 { amplitude } else { -amplitude })
                .collect();
            progress = recording.capture(&chunk, true);
            left -= count;
        }
    }
    (recording, progress)
}

fn seconds(recording: &Recording) -> f64 {
    recording.samples.len() as f64 / recording.rate
}

#[test]
fn graph_keeps_long_pauses_and_caps_the_clip_at_fifteen_seconds() {
    let mut recording = Recording::new(16000.);
    for (amplitude, seconds) in [(ROOM, 1), (VOICE, 1), (ROOM, 9), (VOICE, 1)] {
        assert_eq!(
            recording.capture(&vec![amplitude; 16000 * seconds], false),
            Progress::Speaking
        );
    }
    let clip = recording.clip(false);
    assert_eq!(clip.len(), 48000 * 12);
    assert_eq!(clip[0], ROOM);
    assert_eq!(clip[48000], VOICE);
    assert_eq!(clip[48000 * 10], ROOM);
    assert_eq!(clip[48000 * 11], VOICE);
    assert_eq!(
        recording.capture(&vec![ROOM; 16000 * 4], false),
        Progress::Done
    );
    assert_eq!(recording.clip(false).len(), 48000 * 15);
}

#[test]
fn a_pause_ends_the_recording_and_enough_room_is_kept_to_tune() {
    for rate in [16000., 44100., 48000., 96000.] {
        let (recording, progress) = recorded(rate, &[(ROOM, 2.), (VOICE, 1.5), (ROOM, 9.)]);
        assert_eq!(progress, Progress::Done);
        assert!((seconds(&recording) - 4.7).abs() < 0.15);
        let kept = recording.clip(true).len() as f64 / RATE;
        assert!((kept - (LEAD_IN + 1.5 + END_PAUSE)).abs() < 0.15, "{kept}");
    }
}

#[test]
fn short_gaps_between_words_dont_end_the_recording() {
    let sentence = [
        (VOICE, 0.6),
        (ROOM, 0.8),
        (VOICE, 0.6),
        (ROOM, 0.8),
        (VOICE, 0.6),
    ];
    let (recording, progress) = recorded(RATE, &sentence);
    assert_eq!(progress, Progress::Speaking);
    assert!((seconds(&recording) - 3.4).abs() < 0.01);
    let (_, progress) = recorded(RATE, &[&sentence[..], &[(ROOM, 1.4)]].concat());
    assert_eq!(progress, Progress::Done);
}

#[test]
fn speaking_right_away_keeps_the_first_word() {
    let (recording, progress) = recorded(RATE, &[(VOICE, 1.), (ROOM, 2.)]);
    assert_eq!(progress, Progress::Done);
    assert_eq!(recording.clip(true)[0], VOICE);
}

#[test]
fn a_quiet_voice_in_a_noisy_room_is_heard() {
    let (_, progress) = recorded(RATE, &[(0.004, 1.), (0.016, 1.), (0.004, 2.)]);
    assert_eq!(progress, Progress::Done);
}

#[test]
fn silence_and_a_click_are_not_a_voice() {
    for parts in [
        &[(0., 9.)][..],
        &[(ROOM, 9.)],
        &[(ROOM, 1.), (0.5, 0.1), (ROOM, 9.)],
        &[(0., 0.2), (ROOM, 9.)],
    ] {
        let (recording, progress) = recorded(RATE, parts);
        assert_eq!(progress, Progress::Unheard);
        assert!((seconds(&recording) - SILENT_SECONDS).abs() < 0.1);
    }
}

#[test]
fn microphones_that_gate_pauses_to_digital_silence_still_end() {
    let words = [(0., 1.), (0.01, 0.3), (VOICE, 0.6), (0.01, 0.3), (0., 3.)];
    let (recording, progress) = recorded(RATE, &words);
    assert_eq!(progress, Progress::Done);
    assert!(seconds(&recording) < 3.6);
}

#[test]
fn talking_without_a_pause_stops_at_the_limit() {
    let (recording, progress) = recorded(RATE, &[(ROOM, 0.5), (VOICE, 30.)]);
    assert_eq!(progress, Progress::Done);
    assert!((seconds(&recording) - MAX_SECONDS).abs() < 0.1);
}

fn spoken(parts: &[(f32, usize)]) -> Vec<f32> {
    parts
        .iter()
        .flat_map(|&(amplitude, ms)| {
            (0..ms * MS).map(move |i| if i % 2 == 0 { amplitude } else { -amplitude })
        })
        .collect()
}

fn reviewed() -> State {
    let clip = spoken(&[
        (ROOM, 600),
        (0.05, 1500),
        (ROOM, 900),
        (0.008, 1500),
        (ROOM, 900),
        (0.3, 1200),
        (ROOM, 800),
    ]);
    let mut s = State {
        heard: Some(1),
        mic: Some(1),
        ..State::default()
    };
    s.take = Some(Take::new(&clip, s.profile));
    s.clip = Arc::new(clip);
    s.takes = 1;
    s.focus = s.furthest();
    s
}

fn kind(s: &State, part: Option<usize>) -> Option<Kind> {
    Some(s.take.as_ref()?.segments[part?].kind)
}

fn tune_now(s: &mut State) {
    let outcome = auto::tune(&s.clip, s.profile.settings());
    s.use_tuning(outcome, None);
}

fn name(s: &State) -> &'static str {
    match s.view().unwrap().1 {
        Words::Reading(reading) => reading.name,
        Words::Problem(problem) => panic!("{problem}"),
    }
}

#[test]
fn a_recording_stays_when_its_microphone_goes_away_or_comes_back() {
    let mut s = reviewed();
    s.profile.floor = -62;
    for heard in [None, Some(1), Some(1), None, Some(2)] {
        s.message = "Muted".into();
        let changed = s.heard != heard;
        s.follow(heard);
        assert_eq!(s.message.is_empty(), changed);
        assert!(s.take.is_some());
    }
    assert_eq!((s.takes, s.profile.floor), (1, -62));
}

#[test]
fn every_microphone_brings_its_own_recording() {
    let mut s = reviewed();
    let clip = s.clip.to_vec();
    let load = |s: &mut State, source, clip| {
        s.load(Some(source), Profile::default(), Library::default(), clip);
        s.follow(Some(source.len() as u32));
    };
    s.message = "Muted".into();
    load(&mut s, "new", None);
    assert!(s.take.is_none() && s.clip.is_empty() && s.message.is_empty());
    assert_eq!(s.focus, None);

    let taken = s.takes;
    load(&mut s, "used before", Some(clip.clone()));
    assert_eq!(*s.clip, clip);
    assert_eq!(s.takes, taken + 1, "the strip is drawn again");
    assert!(!s.is_playing() && s.glide.is_none(), "nothing plays by itself");
    assert_eq!(kind(&s, s.focus), Some(Kind::Quiet));
    assert_eq!(s.cue, 0);
    assert_eq!(s.source.as_deref(), Some("used before"));
}

#[test]
fn closing_the_window_keeps_the_recording_but_ends_what_was_going_on() {
    let mut s = reviewed();
    let clip = s.clip.clone();
    s.listen(true);
    s.message = "Muted".into();
    tune_now(&mut s);
    s.rest();
    assert!(Arc::ptr_eq(&s.clip, &clip) && s.take.is_some());
    assert!(!s.original && s.message.is_empty() && s.tuned_at.is_none());
    assert_eq!(kind(&s, s.focus), Some(Kind::Quiet));
    tune_now(&mut s);
    assert!(s.view().is_some());
}

#[test]
fn the_page_opens_on_the_part_furthest_from_the_target() {
    let s = reviewed();
    assert_eq!(kind(&s, s.focus), Some(Kind::Quiet));
    let (scene, _, notch) = s.view().unwrap();
    assert_eq!(scene.shown, s.focus);
    assert_eq!(scene.playhead, None);
    assert_eq!(notch, scene.middle(s.focus.unwrap()));
}

#[test]
fn original_only_changes_playback_and_any_edit_returns_to_enhanced() {
    let mut s = reviewed();
    assert_eq!(s.processing(), s.profile.settings());
    s.listen(true);
    assert_eq!(s.processing(), Settings::UNTOUCHED);
    assert_eq!(name(&s), "Original");
    s.change(
        s.profile.with_level(Level::Threshold, -62.),
        Grip::Fresh,
        None,
    );
    assert!(!s.original);
    assert_eq!(s.processing().floor, -62);
}

#[test]
fn tuning_changes_every_setting_and_one_undo_takes_it_back() {
    let mut s = reviewed();
    let odd = Profile {
        smart: false,
        limiter: false,
        ceiling: -9,
        goal: -28,
        floor: -36,
        ..Profile::default()
    };
    s.change(odd, Grip::Fresh, None);
    tune_now(&mut s);
    let tuned = s.profile;
    assert!(tuned.smart && tuned.limiter);
    assert_eq!(tuned.ceiling, -2);
    assert_eq!(name(&s), "Tuned to your voice");
    assert_eq!(kind(&s, s.focus), Some(Kind::Quiet));

    s.step_history(false, None);
    assert_eq!(s.profile, odd);
    assert_ne!(name(&s), "Tuned to your voice");

    let clip = s.clip.to_vec();
    s.load(None, Profile::default(), Library::default(), Some(clip));
    tune_now(&mut s);
    assert_eq!(s.profile, tuned);
    tune_now(&mut s);
    assert_eq!(s.profile, tuned);
    assert_eq!(name(&s), "Already tuned");
}

#[test]
fn changes_after_tuning_are_undone_one_by_one() {
    let mut s = reviewed();
    tune_now(&mut s);
    let tuned = s.profile;
    s.change(tuned.with_level(Level::Target, -20.), Grip::Fresh, None);
    s.step_history(false, None);
    assert_eq!(s.profile, tuned);
    s.step_history(false, None);
    assert_eq!(s.profile, Profile::default());
    s.step_history(false, None);
    assert_eq!(s.profile, Profile::default());
    s.step_history(true, None);
    s.step_history(true, None);
    assert_eq!(s.profile, tuned.with_level(Level::Target, -20.));
}

#[test]
fn one_drag_is_one_undo_step() {
    let mut s = reviewed();
    let start = s.profile;
    for (i, value) in [-56., -57., -60., -64.].into_iter().enumerate() {
        let grip = if i == 0 { Grip::Fresh } else { Grip::Same };
        s.change(s.profile.with_level(Level::Threshold, value), grip, None);
    }
    for value in [-19., -20., -21.] {
        s.change(
            s.profile.with_level(Level::Target, value),
            Grip::Timed,
            None,
        );
    }
    s.step_history(false, None);
    assert_eq!((s.profile.floor, s.profile.goal), (-64, -18));
    s.step_history(false, None);
    assert_eq!(s.profile, start);
}

#[test]
fn a_drag_that_starts_with_a_tiny_move_is_still_one_undo_step() {
    let mut s = reviewed();
    s.change(s.profile.with_level(Level::Target, -20.), Grip::Fresh, None);
    let start = s.profile;
    for (i, value) in [-55.2, -55.4, -56., -58., -60.].into_iter().enumerate() {
        let grip = if i == 0 { Grip::Fresh } else { Grip::Same };
        s.change(s.profile.with_level(Level::Threshold, value), grip, None);
    }
    assert_eq!(s.profile.floor, -60);
    s.step_history(false, None);
    assert_eq!(s.profile, start);
    s.step_history(true, None);
    assert_eq!(s.profile.floor, -60);
}

fn threshold(value: f64) -> Profile {
    Profile::default().with_level(Level::Threshold, value)
}

fn pick(s: &mut State, kind: Row) {
    let rows = s.library.rows(s.profile, dates::stamp);
    let row = rows.iter().find(|row| row.kind == kind).unwrap();
    let next = Origin {
        profile: row.profile,
        base: row.base,
    };
    s.pick(next, None);
}

fn title(s: &State) -> String {
    s.library.title(s.profile, dates::stamp)
}

fn on_desk() -> State {
    let mut s = State::default();
    s.change(threshold(-60.), Grip::Fresh, None);
    s.library.save("Desk", s.profile, s.profile, dates::now());
    s
}

fn wait(s: &mut State, seconds: u64) {
    s.since = Instant::now().checked_sub(Duration::from_secs(seconds));
}

#[test]
fn undo_and_redo_work_without_a_recording_and_cover_picks() {
    let mut s = on_desk();
    s.change(threshold(-61.), Grip::Fresh, None);
    assert_eq!(title(&s), "Desk — Edited");
    pick(&mut s, Row::Default);
    assert_eq!(title(&s), "Default");
    s.step_history(false, None);
    assert_eq!(
        (s.profile, title(&s)),
        (threshold(-61.), "Desk — Edited".into())
    );
    s.step_history(false, None);
    assert_eq!(title(&s), "Desk");
    s.step_history(true, None);
    assert_eq!(title(&s), "Desk — Edited");
    s.step_history(true, None);
    assert_eq!(title(&s), "Default");
}

#[test]
fn choosing_what_you_already_hear_is_not_an_undo_step() {
    let mut s = on_desk();
    let steps = s.history.past.len();
    pick(&mut s, Row::Named(1));
    assert_eq!(s.history.past.len(), steps);
}

#[test]
fn a_drag_leaves_only_where_it_started_and_only_if_you_stayed_there() {
    let mut s = on_desk();
    s.change(threshold(-61.), Grip::Fresh, None);
    for value in [-62., -63., -64.] {
        s.change(threshold(value), Grip::Same, None);
    }
    assert!(s.library.earlier.is_empty());
    wait(&mut s, 11);
    s.change(threshold(-50.), Grip::Fresh, None);
    s.change(threshold(-49.), Grip::Same, None);
    let left: Vec<_> = s
        .library
        .earlier
        .iter()
        .map(|entry| entry.profile)
        .collect();
    assert_eq!(left, [threshold(-64.)]);
}

#[test]
fn picking_and_tuning_keep_what_you_had_even_after_a_moment() {
    let mut s = reviewed();
    s.change(threshold(-61.), Grip::Fresh, None);
    tune_now(&mut s);
    assert!(title(&s).starts_with("Tuned today, "));
    assert_eq!(s.library.earlier[0].profile, threshold(-61.));
    let tuned = s.profile;
    pick(&mut s, Row::Default);
    assert_eq!(s.library.earlier[0].profile, tuned);
    assert!(s.library.earlier[0].tuned.is_some());
    assert_eq!(s.library.earlier.len(), 2);
}

#[test]
fn undo_changes_goes_back_to_the_profile_even_after_tuning() {
    let mut s = reviewed();
    s.change(threshold(-60.), Grip::Fresh, None);
    s.library.save("Desk", s.profile, s.profile, dates::now());
    s.undo_changes(None);
    assert_eq!(title(&s), "Desk");
    s.change(threshold(-61.), Grip::Fresh, None);
    tune_now(&mut s);
    let tuned = s.profile;
    assert_eq!(s.library.way_back(tuned), "Go back to Desk");
    s.undo_changes(None);
    assert_eq!((title(&s), s.profile), ("Desk".into(), threshold(-60.)));
    assert_eq!(s.library.before_changes(s.profile), None);
    assert_eq!(s.library.earlier[0].profile, tuned);
    s.step_history(false, None);
    assert_eq!(s.profile, tuned);
}

#[test]
fn the_button_cheers_only_for_tuning_that_worked_and_stops_when_you_move_on() {
    let mut s = reviewed();
    tune_now(&mut s);
    assert!(s.tuned_at.is_some());
    tune_now(&mut s);
    assert_eq!(name(&s), "Already tuned");
    assert!(s.tuned_at.is_some());
    s.change(threshold(-61.), Grip::Fresh, None);
    assert!(s.tuned_at.is_none());
    s.use_tuning(Outcome::Silent, None);
    assert!(s.tuned_at.is_none());
}

#[test]
fn closing_the_window_keeps_profiles_and_undo() {
    let mut s = on_desk();
    s.change(threshold(-61.), Grip::Fresh, None);
    s.rest();
    assert_eq!(title(&s), "Desk — Edited");
    s.step_history(false, None);
    assert_eq!(title(&s), "Desk");
}

#[test]
fn time_away_from_a_microphone_is_not_time_used() {
    let mut s = on_desk();
    s.change(threshold(-61.), Grip::Fresh, None);
    wait(&mut s, 7);
    s.bank();
    assert_eq!(s.library.used, 7);
    let library = s.library.clone();
    s.load(None, threshold(-61.), library, None);
    wait(&mut s, 4);
    s.change(threshold(-62.), Grip::Fresh, None);
    assert_eq!(s.library.earlier[0].used, 11);
}

#[test]
fn comparing_from_the_list_loops_the_whole_recording() {
    let mut s = reviewed();
    assert_eq!(s.lap(), None);
    s.round = true;
    assert_eq!(s.lap(), Some(0..s.clip.len()));
    s.looped = s.furthest();
    assert_ne!(s.lap(), Some(0..s.clip.len()));
    s.halt();
    assert!(!s.round);
}

#[test]
fn clicking_the_graph_reads_that_moment_and_arrows_step_from_it() {
    let mut s = reviewed();
    s.seek(1500, Scrub::Began);
    s.seek(1600, Scrub::Moved);
    s.seek(1700, Scrub::Ended);
    assert_eq!((s.moment(), s.focus), (1700, None));
    assert!(s.view().unwrap().0.playhead.is_some());
    s.step(1);
    assert_eq!(s.moment(), 1750);
    s.step(-1);
    s.step(-1);
    assert_eq!(s.moment(), 1650);
    s.seek(usize::MAX, Scrub::Began);
    assert_eq!(s.moment(), s.take.as_ref().unwrap().length() - 1);
    s.focus = s.furthest();
    let quiet = s.take.as_ref().unwrap().segments[s.focus.unwrap()].starts;
    s.step(1);
    assert_eq!((s.moment(), s.focus), (quiet + 50, None));
}

#[test]
fn a_loop_covers_exactly_the_part_you_clicked() {
    let mut s = reviewed();
    s.looped = s.furthest();
    let shown = s.take.as_ref().unwrap().segments[s.looped.unwrap()]
        .shown
        .clone();
    assert_eq!(s.lap(), Some(shown.start * MS..shown.end * MS));
    s.halt();
    assert_eq!((s.looped, kind(&s, s.focus)), (None, Some(Kind::Quiet)));
}

#[test]
fn the_picture_glides_from_what_is_shown_to_the_new_settings() {
    let mut s = reviewed();
    let from = s.shown_picture();
    let next = s.profile.with_level(Level::Target, -24.);
    s.change(next, Grip::Fresh, Some(Duration::from_secs(60)));
    assert!(s.glide.is_some());
    let early = s.shown_picture();
    assert!((early.boost - from.boost).abs() < 0.01);
    assert_ne!(early, s.take.as_ref().unwrap().picture);
    s.glide.as_mut().unwrap().time = Duration::ZERO;
    s.settle();
    assert!(s.glide.is_none());
    assert_eq!(s.shown_picture(), s.take.as_ref().unwrap().picture);
}

#[test]
fn a_problem_replaces_the_explanation_until_the_next_action() {
    let mut s = reviewed();
    s.fail("The microphone is muted.");
    assert!(matches!(s.view().unwrap().1, Words::Problem(_)));
    assert_eq!(kind(&s, s.focus), Some(Kind::Quiet));
    s.change(s.profile.with_level(Level::Target, -20.), Grip::Fresh, None);
    assert!(matches!(s.view().unwrap().1, Words::Reading(_)));
}

#[test]
fn a_take_without_a_voice_still_shows_a_reading() {
    let mut s = State::default();
    let clip = spoken(&[(ROOM, 400)]);
    s.take = Some(Take::new(&clip, s.profile));
    s.clip = Arc::new(clip);
    s.focus = s.furthest();
    assert_eq!(kind(&s, s.focus), Some(Kind::Room));
    assert_eq!(name(&s), "Left alone");
    tune_now(&mut s);
    assert_eq!(name(&s), "No voice found");
    assert_eq!((s.profile, s.tuned_at), (Profile::default(), None));
}

#[test]
fn recording_ticks_off_each_voice_it_hears() {
    let mut recording = Recording::new(RATE);
    let mut feed = |amplitude: f32, ms: usize| {
        recording.capture(&spoken(&[(amplitude, ms)]), false);
        recording.heard
    };
    assert_eq!(feed(ROOM, 800), [false; 3]);
    feed(0.05, 1200);
    assert_eq!(feed(ROOM, 800), [true, false, false]);
    feed(0.3, 1200);
    assert_eq!(feed(ROOM, 800), [true, false, true]);
    feed(0.008, 1200);
    assert_eq!(feed(ROOM, 800), [true; 3]);
    assert_eq!(recording.trace().len(), 300);
}
