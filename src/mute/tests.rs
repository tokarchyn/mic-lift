use super::*;

const MIC: u32 = 7;
const BUILT_IN: &str = "MacBook Air Microphone";

fn clock() -> impl Fn(u64) -> Instant {
    let start = Instant::now();
    move |ms| start + Duration::from_millis(ms)
}

fn last_culprit(guard: &Guard) -> Option<Culprit> {
    guard.last.as_ref().and_then(|last| last.change.culprit)
}

#[test]
fn gives_up_after_three_quick_reversals() {
    let at = clock();
    let mut guard = Guard::default();
    for ms in [0, 40, 80] {
        assert_eq!(
            guard.changed(MIC, BUILT_IN, true, false, at(ms)),
            Verdict::Restore
        );
    }
    assert_eq!(
        guard.changed(MIC, BUILT_IN, true, false, at(120)),
        Verdict::GiveUp
    );
    assert!(guard.stuck.contains_key(&MIC));
}

#[test]
fn slow_changes_are_restored_every_time() {
    let at = clock();
    let mut guard = Guard::default();
    for second in 0..8 {
        let verdict = guard.changed(MIC, BUILT_IN, true, false, at(second * 5_000));
        assert_eq!(verdict, Verdict::Restore);
    }
}

#[test]
fn speaker_restarts_do_not_count_as_a_fight() {
    let at = clock();
    let mut guard = Guard::default();
    for ms in [0, 900, 1_800, 2_700, 3_600] {
        assert_eq!(
            guard.changed(MIC, BUILT_IN, true, true, at(ms)),
            Verdict::Restore
        );
    }
}

#[test]
fn gives_up_on_a_storm_even_when_speakers_turned() {
    let at = clock();
    let mut guard = Guard::default();
    for ms in (0..10).map(|step| step * 100) {
        assert_eq!(
            guard.changed(MIC, BUILT_IN, true, true, at(ms)),
            Verdict::Restore
        );
    }
    assert_eq!(
        guard.changed(MIC, BUILT_IN, true, true, at(1_000)),
        Verdict::GiveUp
    );
}

#[test]
fn settling_ends_the_fight() {
    let at = clock();
    let mut guard = Guard::default();
    for ms in [0, 40, 80, 120] {
        guard.changed(MIC, BUILT_IN, true, false, at(ms));
    }
    guard.settle(MIC);
    assert!(!guard.stuck.contains_key(&MIC));
    assert_eq!(
        guard.changed(MIC, BUILT_IN, true, false, at(200)),
        Verdict::Restore
    );
}

#[test]
fn notices_speakers_turning_on_or_off() {
    let at = clock();
    let mut guard = Guard::default();
    guard.observe_speakers(true, at(0));
    assert!(!guard.speakers_turned_near(at(0)));
    guard.observe_speakers(false, at(1_000));
    assert!(guard.speakers_turned_near(at(2_000)));
    assert!(!guard.speakers_turned_near(at(4_500)));
}

#[test]
fn blames_siri_when_it_starts_listening_right_after_the_change() {
    let at = clock();
    let mut guard = Guard::default();
    guard.changed(MIC, BUILT_IN, true, true, at(0));
    guard.observe_siri(false, at(0));
    assert_eq!(last_culprit(&guard), None);
    guard.observe_siri(true, at(500));
    assert_eq!(last_culprit(&guard), Some(Culprit::Siri));
}

#[test]
fn blames_siri_when_it_stopped_listening_right_before_the_change() {
    let at = clock();
    let mut guard = Guard::default();
    guard.observe_siri(true, at(0));
    guard.changed(MIC, BUILT_IN, false, true, at(1_900));
    guard.observe_siri(false, at(1_900));
    assert_eq!(last_culprit(&guard), Some(Culprit::Siri));
}

#[test]
fn blames_another_app_without_the_speaker_pattern() {
    let at = clock();
    let mut guard = Guard::default();
    guard.changed(MIC, BUILT_IN, true, false, at(0));
    guard.observe_siri(true, at(500));
    assert_eq!(last_culprit(&guard), None);
    guard.observe_siri(true, at(3_500));
    assert_eq!(last_culprit(&guard), Some(Culprit::AnotherApp));
}

#[test]
fn finds_problems_only_where_the_switch_is_not_kept() {
    assert_eq!(problem(true, Some(true), true, None, false), None);
    assert_eq!(
        problem(true, None, false, None, false),
        Some(Problem::CantMute)
    );
    assert_eq!(problem(false, None, false, None, false), None);
    assert_eq!(problem(false, Some(true), false, None, false), None);
    assert_eq!(
        problem(true, Some(false), true, None, true),
        Some(Problem::Refused)
    );
    assert_eq!(
        problem(false, Some(true), true, None, false),
        Some(Problem::Pending)
    );
    let change = Change {
        at: Instant::now(),
        siri_pattern: true,
        culprit: Some(Culprit::Siri),
    };
    assert_eq!(
        problem(true, Some(false), true, Some(&change), false),
        Some(Problem::Kept(Culprit::Siri))
    );
}

#[test]
fn groups_warnings_by_reason() {
    let problems = [
        ("Wireless GO RX".to_owned(), Problem::CantMute),
        (BUILT_IN.to_owned(), Problem::Kept(Culprit::Siri)),
        ("MOTIV Mix Virtual".to_owned(), Problem::CantMute),
    ];
    let report = describe(true, &problems, None, Instant::now());
    assert_eq!(
        report.warnings,
        [
            "Siri keeps turning on MacBook Air Microphone",
            "Wireless GO RX and MOTIV Mix Virtual can’t be muted",
        ]
    );
    assert!(report.can_try_again);
}

#[test]
fn words_warnings_for_microphones_that_should_be_on() {
    let problems = [
        ("Shure MVX2U".to_owned(), Problem::Kept(Culprit::AnotherApp)),
        ("BlackHole 2ch".to_owned(), Problem::Refused),
        ("Mic Lift Enhanced".to_owned(), Problem::Pending),
    ];
    let report = describe(false, &problems, None, Instant::now());
    assert_eq!(
        report.warnings,
        [
            "Another app keeps muting Shure MVX2U",
            "Couldn’t turn on BlackHole 2ch",
            "Still muted: Mic Lift Enhanced",
        ]
    );
}

#[test]
fn shortens_long_lists() {
    assert_eq!(names(&["A", "B", "C", "D"]), "A, B and 2 more");
}

#[test]
fn notes_the_last_restore_until_it_gets_old() {
    let at = clock();
    let last = Restored {
        microphone: BUILT_IN.to_owned(),
        turned_on: true,
        change: Change {
            at: at(0),
            siri_pattern: true,
            culprit: Some(Culprit::Siri),
        },
    };
    let note_at = |ms| describe(true, &[], Some(&last), at(ms)).note;
    assert_eq!(
        note_at(20_000).as_deref(),
        Some("Siri turned on MacBook Air Microphone · muted again just now")
    );
    assert_eq!(
        note_at(150_000).as_deref(),
        Some("Siri turned on MacBook Air Microphone · muted again 2 min ago")
    );
    assert_eq!(note_at(3_700_000), None);
}

#[test]
fn notes_a_restored_mute() {
    let last = Restored {
        microphone: "Shure MVX2U".to_owned(),
        turned_on: false,
        change: Change {
            at: Instant::now(),
            siri_pattern: false,
            culprit: None,
        },
    };
    assert_eq!(
        note(&last, last.change.at).as_deref(),
        Some("Another app muted Shure MVX2U · turned on again just now")
    );
}

#[test]
fn leaves_out_the_note_while_that_microphone_is_kept_on() {
    let last = Restored {
        microphone: "Shure MVX2U".to_owned(),
        turned_on: true,
        change: Change {
            at: Instant::now(),
            siri_pattern: false,
            culprit: Some(Culprit::AnotherApp),
        },
    };
    let problems = [("Shure MVX2U".to_owned(), Problem::Kept(Culprit::AnotherApp))];
    assert_eq!(
        describe(true, &problems, Some(&last), last.change.at).note,
        None
    );
}

#[test]
fn forgets_fights_after_an_audio_restart_but_keeps_the_note() {
    let at = clock();
    let mut guard = Guard::default();
    guard.known.insert(MIC);
    for ms in [0, 40, 80, 120] {
        guard.changed(MIC, BUILT_IN, true, false, at(ms));
    }
    guard.refused.insert(MIC);
    assert!(guard.stuck.contains_key(&MIC));
    guard.forget_devices();
    assert!(guard.known.is_empty());
    assert!(guard.fights.is_empty());
    assert!(guard.stuck.is_empty());
    assert!(guard.refused.is_empty());
    assert!(guard.last.is_some());
}
