use super::*;
use crate::profile::Level;

const NOON: i64 = 1_000_000;

fn dates(at: i64) -> Stamp {
    Stamp {
        nearby: (at >= NOON).then_some("today"),
        date: "19 Dec".into(),
        time: format!("{at}"),
    }
}

fn at(threshold: i8) -> Profile {
    Profile::default().with_level(Level::Threshold, threshold.into())
}

fn with_desk() -> Library {
    let mut library = Library::default();
    assert!(library.save("Desk", at(-60), at(-60), NOON));
    library
}

fn titles(library: &Library, current: Profile) -> Vec<String> {
    let rows = library.rows(current, dates);
    rows.into_iter().map(|row| row.title).collect()
}

fn details(library: &Library, current: Profile) -> Vec<String> {
    let rows = library.rows(current, dates);
    rows.into_iter()
        .filter(|row| row.kind == Kind::Earlier)
        .map(|row| row.detail)
        .collect()
}

#[test]
fn the_label_follows_what_the_settings_are() {
    let mut library = Library::default();
    assert_eq!(library.title(Profile::default(), dates), "Default");
    assert_eq!(library.title(at(-60), dates), "Custom");
    library.save("Desk", at(-60), at(-60), NOON);
    assert_eq!(library.title(at(-60), dates), "Desk");
    assert_eq!(library.title(at(-61), dates), "Desk — Edited");
    assert_eq!(library.title(Profile::default(), dates), "Default");
    library.tuned = Some((at(-64), NOON));
    assert_eq!(library.title(at(-64), dates), "Tuned today, 1000000");
    library.base = Base::default();
    library.leave(at(-70), 30, false, NOON + 5);
    assert_eq!(library.title(at(-70), dates), "Today, 1000005");
}

#[test]
fn settings_are_recorded_only_after_you_stop_using_them() {
    let mut library = with_desk();
    assert_eq!(
        titles(&library, at(-61)),
        ["Desk — Edited", "Desk", "Default"]
    );
    library.leave(at(-61), 3 * 3600, false, NOON);
    assert_eq!(
        titles(&library, at(-60)),
        ["Desk", "Default", "Today, 1000000"]
    );
    assert_eq!(details(&library, at(-60)), ["Used for 3 h, from Desk"]);
}

#[test]
fn passing_by_is_skipped_but_leaving_through_the_list_is_kept() {
    let mut library = with_desk();
    library.leave(at(-61), 9, false, NOON);
    assert!(library.earlier.is_empty());
    library.leave(at(-61), 0, true, NOON);
    assert_eq!(details(&library, at(-60)), ["Used for 1 s, from Desk"]);
    library.leave(at(-62), 10, false, NOON);
    assert_eq!(library.earlier.len(), 2);
}

#[test]
fn named_and_default_settings_never_repeat_in_earlier() {
    let mut library = with_desk();
    library.leave(at(-60), 9999, true, NOON);
    library.leave(Profile::default(), 9999, true, NOON);
    assert!(library.earlier.is_empty());
}

#[test]
fn using_earlier_settings_again_adds_up_and_moves_them_to_the_top() {
    let mut library = Library::default();
    library.leave(at(-61), 3600, false, NOON);
    library.leave(at(-62), 60, false, NOON + 1);
    library.leave(at(-61), 3, true, NOON + 2);
    assert_eq!(library.earlier[0].profile, at(-62));
    library.leave(at(-61), 3600, false, NOON + 3);
    assert_eq!(library.earlier[0].profile, at(-61));
    assert_eq!(library.earlier.len(), 2);
    assert_eq!(library.earlier[0].left, NOON + 3);
    assert_eq!(details(&library, at(-60))[0], "Used for 2 h");
}

#[test]
fn time_with_other_microphones_in_between_still_counts() {
    let mut library = Library {
        used: 8,
        ..Library::default()
    };
    library.leave(at(-61), 4, false, NOON);
    assert_eq!((library.earlier[0].used, library.used), (12, 0));
}

#[test]
fn after_a_day_only_settings_that_mattered_stay() {
    let mut library = with_desk();
    library.save("Couch", at(-50), at(-60), NOON);
    library.leave(at(-61), 599, false, NOON);
    library.leave(at(-62), 600, false, NOON);
    library.tuned = Some((at(-63), NOON));
    library.leave(at(-63), 1, true, NOON);
    library.release(2, NOON);
    library.prune(NOON + DAY - 1);
    assert_eq!(library.earlier.len(), 4);
    library.prune(NOON + DAY);
    let left: Vec<_> = library.earlier.iter().map(|entry| entry.profile).collect();
    assert_eq!(left, [at(-50), at(-63), at(-62)]);
}

#[test]
fn earlier_never_grows_without_end() {
    let mut library = Library::default();
    for boost_tenths in 0..200 {
        let profile = Profile {
            boost_tenths,
            ..Profile::default()
        };
        library.leave(profile, 9999, false, NOON + i64::from(boost_tenths));
    }
    assert_eq!(library.earlier.len(), MOST_EARLIER);
    assert_eq!(library.earlier[0].profile.boost_tenths, 199);
}

#[test]
fn saving_under_a_taken_name_keeps_the_old_version() {
    let mut library = with_desk();
    assert_eq!(library.naming(" ", None), Naming::Empty);
    assert_eq!(library.naming("Couch", None), Naming::Free);
    assert_eq!(library.naming("default", None), Naming::InUse);
    assert_eq!(
        library.naming(" desk ", None),
        Naming::Replaces("Desk".into())
    );
    library.leave(at(-61), 60, false, NOON);
    assert!(library.save("desk", at(-61), at(-61), NOON));
    assert_eq!(
        titles(&library, at(-61)),
        ["Desk", "Default", "Today, 1000000"]
    );
    assert_eq!(library.earlier[0].profile, at(-60));
    assert_eq!(details(&library, at(-61)), ["Desk until then"]);
    assert!(!library.save("  ", at(-62), at(-61), NOON));
    assert!(!library.save("Default", at(-62), at(-61), NOON));
}

#[test]
fn saving_an_earlier_row_doesnt_change_what_you_hear() {
    let mut library = with_desk();
    library.leave(at(-61), 60, false, NOON);
    library.save("Couch", at(-61), at(-60), NOON);
    assert_eq!(library.title(at(-60), dates), "Desk");
    assert_eq!(library.base, Base::Named(1));
    assert!(library.earlier.is_empty());
}

#[test]
fn renaming_keeps_edits_attached_and_refuses_taken_names() {
    let mut library = with_desk();
    library.save("Couch", at(-50), at(-60), NOON);
    assert!(!library.rename(1, "couch"));
    assert!(library.rename(1, "DESK"));
    assert!(library.rename(1, "  Home   desk "));
    assert_eq!(library.title(at(-61), dates), "Home desk — Edited");
}

#[test]
fn moving_a_profile_to_earlier_never_loses_it_or_reuses_its_place() {
    let mut library = with_desk();
    library.release(1, NOON);
    assert_eq!(details(&library, Profile::default()), ["Was Desk"]);
    assert_eq!(library.title(at(-61), dates), "Custom");
    assert_eq!(library.title(at(-60), dates), "Today, 1000000");
    library.save("Couch", at(-50), Profile::default(), NOON);
    assert_eq!(library.title(at(-61), dates), "Custom");
    library.leave(at(-60), 60, false, NOON);
    assert_eq!(details(&library, Profile::default()), ["Used for 1 min"]);
}

#[test]
fn tuned_settings_keep_the_date_they_were_tuned() {
    let mut library = Library {
        tuned: Some((at(-64), NOON - 9)),
        ..Library::default()
    };
    assert_eq!(library.rows(at(-64), dates)[0].suggestion, "Tuned 19 Dec");
    library.leave(at(-64), 1, true, NOON + 60);
    assert_eq!(
        titles(&library, Profile::default()),
        ["Default", "Tuned 19 Dec, 999991"]
    );
}

#[test]
fn changes_are_counted_from_the_profile_or_from_where_you_started() {
    let mut library = with_desk();
    assert_eq!(library.before_changes(at(-60)), None);
    assert_eq!(library.before_changes(at(-61)), Some(at(-60)));
    library.save("Couch", at(-50), at(-61), NOON);
    assert_eq!(library.before_changes(at(-50)), None);
    library.release(1, NOON);
    assert_eq!(library.before_changes(at(-60)), None);
    assert_eq!(library.before_changes(at(-61)), Some(at(-60)));
    library.base = Base::Settings(at(-70));
    assert_eq!(library.before_changes(at(-70)), None);
    assert_eq!(library.before_changes(at(-71)), Some(at(-70)));
    let untouched = Library::default();
    assert_eq!(untouched.before_changes(Profile::default()), None);
    assert_eq!(untouched.before_changes(at(-60)), Some(Profile::default()));
}

#[test]
fn names_are_suggested_from_where_the_settings_came_from() {
    let mut library = with_desk();
    assert_eq!(library.rows(at(-61), dates)[0].suggestion, "Desk");
    library.base = Base::default();
    assert_eq!(library.rows(at(-61), dates)[0].suggestion, "");
    library.borrowed = Some((at(-61), "Studio".into()));
    assert_eq!(library.rows(at(-61), dates)[0].suggestion, "Studio");
    assert_eq!(library.rows(at(-62), dates)[0].suggestion, "");
}

#[test]
fn other_microphones_offer_profiles_and_unsaved_settings() {
    let library = with_desk();
    let titles = |current| -> Vec<String> {
        let rows = library.offers(current, dates);
        rows.into_iter().map(|row| row.title).collect()
    };
    assert_eq!(titles(at(-60)), ["Desk"]);
    assert_eq!(titles(at(-61)), ["Current settings", "Desk"]);
    assert!(
        Library::default()
            .offers(Profile::default(), dates)
            .is_empty()
    );
}
