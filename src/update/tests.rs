use super::*;

const HOUR: f64 = 60. * 60.;
const LAST_CHECK: f64 = 1_800_000_000.;

fn body(json: &str) -> objc2::rc::Retained<NSData> {
    NSData::with_bytes(json.as_bytes())
}

#[test]
fn a_higher_version_is_newer() {
    assert!(is_newer("1.7", "1.6"));
    assert!(is_newer("1.6.1", "1.6"));
    assert!(is_newer("1.10", "1.9"));
    assert!(is_newer("2.0", "1.10.3"));
}

#[test]
fn the_same_or_a_lower_version_is_not_newer() {
    assert!(!is_newer("1.6", "1.6"));
    assert!(!is_newer("1.6.0", "1.6"));
    assert!(!is_newer("1.6", "1.6.0"));
    assert!(!is_newer("1.5.1", "1.6"));
    assert!(!is_newer("1.9", "1.10"));
}

#[test]
fn an_unreadable_version_is_never_newer() {
    assert!(!is_newer("beta", "1.6"));
    assert!(!is_newer("", "1.6"));
    assert!(!is_newer("1.7-beta", "1.6"));
    assert!(!is_newer("1..7", "1.6"));
    assert!(!is_newer("1.7", "unknown"));
}

#[test]
fn release_tags_become_plain_versions() {
    assert_eq!(version_of_tag("v1.7").as_deref(), Some("1.7"));
    assert_eq!(version_of_tag("v1.6.1").as_deref(), Some("1.6.1"));
    assert_eq!(version_of_tag("v01.7").as_deref(), Some("1.7"));
}

#[test]
fn other_tags_are_ignored() {
    assert_eq!(version_of_tag("1.7"), None);
    assert_eq!(version_of_tag("v"), None);
    assert_eq!(version_of_tag("v1.7-rc1"), None);
    assert_eq!(version_of_tag("v+1.7"), None);
    assert_eq!(version_of_tag("v1.7/../evil"), None);
}

#[test]
fn checks_when_never_checked_or_six_hours_passed() {
    assert!(is_due_at(0., LAST_CHECK));
    assert!(!is_due_at(LAST_CHECK, LAST_CHECK + 5. * HOUR));
    assert!(!is_due_at(LAST_CHECK, LAST_CHECK + 6. * HOUR - 1.));
    assert!(is_due_at(LAST_CHECK, LAST_CHECK + 6. * HOUR));
    assert!(is_due_at(LAST_CHECK, LAST_CHECK + 30. * HOUR));
}

#[test]
fn checks_again_when_the_clock_moved_back() {
    assert!(is_due_at(LAST_CHECK, LAST_CHECK - HOUR));
}

#[test]
fn reads_the_version_of_the_latest_release() {
    let release = body(r#"{"tag_name":"v1.7","name":"Mic Lift 1.7","draft":false}"#);
    assert_eq!(released_version(200, &release).as_deref(), Some("1.7"));
}

#[test]
fn ignores_failed_requests_and_unexpected_answers() {
    let release = body(r#"{"tag_name":"v1.7"}"#);
    assert_eq!(released_version(403, &release), None);
    assert_eq!(released_version(404, &release), None);
    assert_eq!(
        released_version(200, &body(r#"{"message":"Not Found"}"#)),
        None
    );
    assert_eq!(released_version(200, &body(r#"{"tag_name":7}"#)), None);
    assert_eq!(
        released_version(200, &body(r#"[{"tag_name":"v1.7"}]"#)),
        None
    );
    assert_eq!(released_version(200, &body("<html>")), None);
    assert_eq!(released_version(200, &body("")), None);
}
