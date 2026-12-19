use super::*;

#[test]
fn applescript_text_escapes_quotes_and_backslashes() {
    assert_eq!(
        applescript_text(r#"say "hi" \ bye"#),
        r#""say \"hi\" \\ bye""#
    );
}

#[test]
fn removal_removes_the_driver_and_every_receipt_then_restarts_audio_later() {
    let script = removal_script("Mic Lift needs your password.");
    assert!(script.starts_with(
        "do shell script \"/bin/rm -rf '/Library/Audio/Plug-Ins/HAL/Mic Lift Enhanced.driver';"
    ));
    for receipt in RECEIPTS {
        assert!(script.contains(&format!("pkgutil --forget {receipt} ")));
    }
    assert!(script.contains("(/bin/sleep 3; /usr/bin/killall coreaudiod) >/dev/null 2>&1 &\""));
    assert!(
        script.ends_with(
            "with prompt \"Mic Lift needs your password.\" with administrator privileges"
        )
    );
}
