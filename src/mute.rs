use crate::devices;
use objc2_foundation::{NSArray, NSString, NSUserDefaults, ns_string};

pub fn is_off() -> bool {
    NSUserDefaults::standardUserDefaults().boolForKey(ns_string!("MicrophoneOff"))
}

pub fn turn_off(off: bool) {
    NSUserDefaults::standardUserDefaults().setBool_forKey(off, ns_string!("MicrophoneOff"));
    apply(off);
}

fn ignored_list() -> Vec<String> {
    NSUserDefaults::standardUserDefaults()
        .stringArrayForKey(ns_string!("IgnoredMicrophones"))
        .map(|list| list.iter().map(|uid| uid.to_string()).collect())
        .unwrap_or_default()
}

pub fn is_ignored(id: u32) -> bool {
    devices::uid(id).is_some_and(|uid| ignored_list().contains(&uid))
}

pub fn ignore(id: u32, ignored: bool) {
    let Some(uid) = devices::uid(id) else { return };
    let mut list = ignored_list();
    list.retain(|kept| *kept != uid);
    if ignored {
        list.push(uid);
    }
    let strings: Vec<_> = list.iter().map(|uid| NSString::from_str(uid)).collect();
    let array = NSArray::from_retained_slice(&strings);
    unsafe {
        NSUserDefaults::standardUserDefaults()
            .setObject_forKey(Some(&array), ns_string!("IgnoredMicrophones"))
    };
    if ignored && is_off() {
        let _ = devices::set_muted(id, false);
    } else {
        apply(is_off());
    }
}

pub fn follows_switch(id: u32) -> bool {
    devices::can_mute(id) && !is_ignored(id)
}

pub fn apply(off: bool) {
    for microphone in devices::microphones() {
        if follows_switch(microphone.id) && devices::is_muted(microphone.id) != Some(off) {
            let _ = devices::set_muted(microphone.id, off);
        }
    }
}

pub fn adopt(id: u32) {
    if devices::system_microphone() == Some(id)
        && follows_switch(id)
        && let Some(muted) = devices::is_muted(id)
        && muted != is_off()
    {
        turn_off(muted);
    }
}

pub fn caveat() -> Option<String> {
    if !is_off() {
        return None;
    }
    let still_on: Vec<_> = devices::microphones()
        .into_iter()
        .filter(|microphone| {
            !is_ignored(microphone.id) && devices::is_muted(microphone.id) != Some(true)
        })
        .map(|microphone| microphone.title)
        .collect();
    match still_on.as_slice() {
        [] => None,
        [one] => Some(format!("Still on: {one}")),
        [first, second] => Some(format!("Still on: {first} and {second}")),
        [first, second, rest @ ..] => Some(format!(
            "Still on: {first}, {second} and {} more",
            rest.len()
        )),
    }
}
