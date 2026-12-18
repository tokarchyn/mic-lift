use super::*;

fn clock() -> impl Fn(u64) -> Instant {
    let start = Instant::now();
    move |ms| start + Duration::from_millis(ms)
}

#[test]
fn a_missing_device_needs_an_install_whatever_the_files_say() {
    assert_eq!(judge(false, Some(2), Some(1)), Driver::Missing);
    assert_eq!(judge(false, None, None), Driver::Missing);
}

#[test]
fn an_older_or_unreadable_driver_needs_an_update() {
    assert_eq!(judge(true, Some(1), Some(2)), Driver::Outdated);
    assert_eq!(judge(true, None, Some(1)), Driver::Outdated);
}

#[test]
fn the_same_or_a_newer_driver_is_ready() {
    assert_eq!(judge(true, Some(2), Some(2)), Driver::Ready);
    assert_eq!(judge(true, Some(3), Some(2)), Driver::Ready);
    assert_eq!(judge(true, None, None), Driver::Ready);
}

#[test]
fn finishes_as_soon_as_the_driver_is_ready() {
    let at = clock();
    let mut watch = Watch::new(at(0));
    assert_eq!(watch.observe(at(1_000), false, true), Progress::Waiting);
    assert_eq!(watch.observe(at(2_000), true, true), Progress::Done);
}

#[test]
fn fails_when_the_installer_never_opens() {
    let at = clock();
    let mut watch = Watch::new(at(0));
    assert_eq!(watch.observe(at(14_000), false, false), Progress::Waiting);
    assert_eq!(watch.observe(at(15_000), false, false), Progress::Failed);
}

#[test]
fn waits_for_audio_to_restart_after_the_installer_quits() {
    let at = clock();
    let mut watch = Watch::new(at(0));
    assert_eq!(watch.observe(at(1_000), false, true), Progress::Waiting);
    assert_eq!(watch.observe(at(60_000), false, true), Progress::Waiting);
    assert_eq!(watch.observe(at(61_000), false, false), Progress::Waiting);
    assert_eq!(watch.observe(at(70_000), false, false), Progress::Waiting);
    assert_eq!(watch.observe(at(71_000), false, false), Progress::Failed);
}

#[test]
fn reopening_the_installer_keeps_waiting() {
    let at = clock();
    let mut watch = Watch::new(at(0));
    watch.observe(at(1_000), false, true);
    watch.observe(at(2_000), false, false);
    assert_eq!(watch.observe(at(11_000), false, true), Progress::Waiting);
    assert_eq!(watch.observe(at(20_000), false, false), Progress::Waiting);
    assert_eq!(watch.observe(at(29_000), false, false), Progress::Waiting);
    assert_eq!(watch.observe(at(30_000), false, false), Progress::Failed);
}
