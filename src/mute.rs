use crate::devices::{self, Microphone};
use objc2_foundation::{NSArray, NSString, NSUserDefaults, ns_string};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

const QUICK_REVERSAL: Duration = Duration::from_secs(2);
const QUICK_REVERSALS_BEFORE_GIVING_UP: u32 = 3;
const RESTORE_WINDOW: Duration = Duration::from_secs(10);
const RESTORES_BEFORE_GIVING_UP: usize = 10;
const SIRI_WINDOW: Duration = Duration::from_secs(3);
const NOTE_LIFETIME: Duration = Duration::from_secs(60 * 60);

thread_local! {
    static GUARD: RefCell<Guard> = RefCell::default();
}

pub fn is_off() -> bool {
    NSUserDefaults::standardUserDefaults().boolForKey(ns_string!("MicrophoneOff"))
}

pub fn turn_off(off: bool) {
    NSUserDefaults::standardUserDefaults().setBool_forKey(off, ns_string!("MicrophoneOff"));
    try_again();
}

pub fn try_again() {
    GUARD.with_borrow_mut(Guard::reset);
    apply(is_off());
}

/// Core Audio restarts with new device IDs and may reset mutes on its own.
/// Mic Lift sets every microphone again without blaming another app.
pub fn forget_devices() {
    GUARD.with_borrow_mut(Guard::forget_devices);
    apply(is_off());
}

pub fn release() {
    if is_off() {
        GUARD.with_borrow_mut(Guard::reset);
        apply(false);
    }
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
    GUARD.with_borrow_mut(|guard| guard.forget(id));
    if ignored && is_off() {
        let _ = devices::set_muted(id, false);
    } else {
        apply(is_off());
    }
}

fn follows_switch(id: u32) -> bool {
    devices::can_mute(id) && !is_ignored(id)
}

fn set_muted(guard: &mut Guard, id: u32, muted: bool) {
    if devices::set_muted(id, muted).is_ok() {
        guard.refused.remove(&id);
    } else {
        guard.refused.insert(id);
    }
}

pub fn apply(off: bool) {
    GUARD.with_borrow_mut(|guard| {
        for microphone in devices::microphones() {
            let id = microphone.id;
            guard.known.insert(id);
            if follows_switch(id)
                && !guard.stuck.contains_key(&id)
                && devices::is_muted(id) != Some(off)
            {
                set_muted(guard, id, off);
            }
        }
    });
}

pub fn hold() -> bool {
    let off = is_off();
    let now = Instant::now();
    let microphones = devices::microphones();
    GUARD.with_borrow_mut(|guard| {
        guard.observe_speakers(devices::built_in_speakers_playing(), now);
        guard.forget_missing(&microphones);
        let mut changed_elsewhere = false;
        for microphone in &microphones {
            let id = microphone.id;
            if !follows_switch(id) {
                continue;
            }
            let first_seen = guard.known.insert(id);
            let Some(muted) = devices::is_muted(id) else {
                continue;
            };
            if muted == off {
                guard.settle(id);
            } else if first_seen {
                set_muted(guard, id, off);
            } else if !guard.stuck.contains_key(&id) {
                changed_elsewhere = true;
                let siri_pattern = devices::is_built_in(id) && guard.speakers_turned_near(now);
                if guard.changed(id, &microphone.title, off, siri_pattern, now) == Verdict::Restore
                {
                    set_muted(guard, id, off);
                }
            }
        }
        guard.observe_siri(devices::siri_listening(), now);
        changed_elsewhere
    })
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Report {
    pub warnings: Vec<String>,
    pub note: Option<String>,
    pub can_try_again: bool,
}

pub fn report() -> Report {
    let off = is_off();
    let now = Instant::now();
    GUARD.with_borrow(|guard| {
        let problems: Vec<_> = devices::microphones()
            .into_iter()
            .filter(|microphone| !is_ignored(microphone.id))
            .filter_map(|Microphone { id, title }| {
                problem(
                    off,
                    devices::is_muted(id),
                    devices::can_mute(id),
                    guard.stuck.get(&id),
                    guard.refused.contains(&id),
                )
                .map(|problem| (title, problem))
            })
            .collect();
        describe(off, &problems, guard.last.as_ref(), now)
    })
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Culprit {
    Siri,
    AnotherApp,
}

impl Culprit {
    fn name(self) -> &'static str {
        match self {
            Culprit::Siri => "Siri",
            Culprit::AnotherApp => "Another app",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Verdict {
    Restore,
    GiveUp,
}

#[derive(Clone, Copy, Debug)]
struct Change {
    at: Instant,
    siri_pattern: bool,
    culprit: Option<Culprit>,
}

struct Restored {
    microphone: String,
    turned_on: bool,
    change: Change,
}

#[derive(Default)]
struct Fight {
    restores: Vec<Instant>,
    quick_reversals: u32,
}

#[derive(Default)]
struct Guard {
    known: HashSet<u32>,
    fights: HashMap<u32, Fight>,
    stuck: HashMap<u32, Change>,
    refused: HashSet<u32>,
    last: Option<Restored>,
    speakers_playing: Option<bool>,
    speakers_turned: Option<Instant>,
    siri_heard: Option<Instant>,
}

fn apart(a: Instant, b: Instant) -> Duration {
    a.duration_since(b).max(b.duration_since(a))
}

impl Guard {
    fn reset(&mut self) {
        self.fights.clear();
        self.stuck.clear();
        self.refused.clear();
        self.last = None;
    }

    fn forget(&mut self, id: u32) {
        self.known.remove(&id);
        self.fights.remove(&id);
        self.stuck.remove(&id);
        self.refused.remove(&id);
    }

    fn forget_devices(&mut self) {
        self.known.clear();
        self.fights.clear();
        self.stuck.clear();
        self.refused.clear();
    }

    fn forget_missing(&mut self, present: &[Microphone]) {
        let gone: Vec<u32> = self
            .known
            .iter()
            .copied()
            .filter(|id| !present.iter().any(|microphone| microphone.id == *id))
            .collect();
        for id in gone {
            self.forget(id);
        }
    }

    fn settle(&mut self, id: u32) {
        if self.stuck.remove(&id).is_some() {
            self.fights.remove(&id);
        }
    }

    fn changed(
        &mut self,
        id: u32,
        microphone: &str,
        turned_on: bool,
        siri_pattern: bool,
        now: Instant,
    ) -> Verdict {
        let change = Change {
            at: now,
            siri_pattern,
            culprit: None,
        };
        let fight = self.fights.entry(id).or_default();
        let reversed_quickly = fight
            .restores
            .last()
            .is_some_and(|restored| now.duration_since(*restored) <= QUICK_REVERSAL);
        fight.quick_reversals = if reversed_quickly && !siri_pattern {
            fight.quick_reversals + 1
        } else {
            0
        };
        fight
            .restores
            .retain(|restored| now.duration_since(*restored) < RESTORE_WINDOW);
        if fight.quick_reversals >= QUICK_REVERSALS_BEFORE_GIVING_UP
            || fight.restores.len() >= RESTORES_BEFORE_GIVING_UP
        {
            self.stuck.insert(id, change);
            return Verdict::GiveUp;
        }
        fight.restores.push(now);
        self.last = Some(Restored {
            microphone: microphone.to_owned(),
            turned_on,
            change,
        });
        Verdict::Restore
    }

    fn observe_speakers(&mut self, playing: bool, now: Instant) {
        if self.speakers_playing.is_some_and(|was| was != playing) {
            self.speakers_turned = Some(now);
        }
        self.speakers_playing = Some(playing);
    }

    fn speakers_turned_near(&self, now: Instant) -> bool {
        self.speakers_turned
            .is_some_and(|turned| now.duration_since(turned) <= SIRI_WINDOW)
    }

    fn observe_siri(&mut self, listening: bool, now: Instant) {
        if listening {
            self.siri_heard = Some(now);
        }
        let heard = self.siri_heard;
        let blame = |change: &mut Change| {
            if change.culprit.is_some() {
                return;
            }
            if change.siri_pattern
                && heard.is_some_and(|heard| apart(heard, change.at) <= SIRI_WINDOW)
            {
                change.culprit = Some(Culprit::Siri);
            } else if now.duration_since(change.at) > SIRI_WINDOW {
                change.culprit = Some(Culprit::AnotherApp);
            }
        };
        for change in self.stuck.values_mut() {
            blame(change);
        }
        if let Some(last) = &mut self.last {
            blame(&mut last.change);
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Problem {
    Kept(Culprit),
    Refused,
    CantMute,
    Pending,
}

fn problem(
    off: bool,
    muted: Option<bool>,
    can_mute: bool,
    stuck: Option<&Change>,
    refused: bool,
) -> Option<Problem> {
    let as_switched = if off {
        muted == Some(true)
    } else {
        muted != Some(true)
    };
    if as_switched {
        None
    } else if !can_mute {
        off.then_some(Problem::CantMute)
    } else if let Some(change) = stuck {
        Some(Problem::Kept(change.culprit.unwrap_or(Culprit::AnotherApp)))
    } else if refused {
        Some(Problem::Refused)
    } else {
        Some(Problem::Pending)
    }
}

fn names(list: &[&str]) -> String {
    match list {
        [] => String::new(),
        [one] => (*one).to_owned(),
        [first, second] => format!("{first} and {second}"),
        [first, second, rest @ ..] => format!("{first}, {second} and {} more", rest.len()),
    }
}

fn sentence(problem: Problem, off: bool, microphones: &str) -> String {
    match (problem, off) {
        (Problem::Kept(culprit), true) => {
            format!("{} keeps turning on {microphones}", culprit.name())
        }
        (Problem::Kept(culprit), false) => format!("{} keeps muting {microphones}", culprit.name()),
        (Problem::Refused, true) => format!("Couldn’t mute {microphones}"),
        (Problem::Refused, false) => format!("Couldn’t turn on {microphones}"),
        (Problem::CantMute, _) => format!("{microphones} can’t be muted"),
        (Problem::Pending, true) => format!("Still on: {microphones}"),
        (Problem::Pending, false) => format!("Still muted: {microphones}"),
    }
}

fn ago(elapsed: Duration) -> String {
    match elapsed.as_secs() / 60 {
        0 => "just now".into(),
        minutes => format!("{minutes} min ago"),
    }
}

fn note(last: &Restored, now: Instant) -> Option<String> {
    let elapsed = now.duration_since(last.change.at);
    if elapsed > NOTE_LIFETIME {
        return None;
    }
    let culprit = last.change.culprit.unwrap_or(Culprit::AnotherApp).name();
    let (did, again) = if last.turned_on {
        ("turned on", "muted again")
    } else {
        ("muted", "turned on again")
    };
    Some(format!(
        "{culprit} {did} {} · {again} {}",
        last.microphone,
        ago(elapsed)
    ))
}

fn describe(
    off: bool,
    problems: &[(String, Problem)],
    last: Option<&Restored>,
    now: Instant,
) -> Report {
    let order = [
        Problem::Kept(Culprit::Siri),
        Problem::Kept(Culprit::AnotherApp),
        Problem::Refused,
        Problem::CantMute,
        Problem::Pending,
    ];
    let microphones_with = |wanted: fn(&Problem) -> bool| -> Vec<&str> {
        problems
            .iter()
            .filter(|(_, problem)| wanted(problem))
            .map(|(microphone, _)| microphone.as_str())
            .collect()
    };
    let warnings = order
        .into_iter()
        .filter_map(|kind| {
            let microphones: Vec<&str> = problems
                .iter()
                .filter(|(_, problem)| *problem == kind)
                .map(|(microphone, _)| microphone.as_str())
                .collect();
            (!microphones.is_empty()).then(|| sentence(kind, off, &names(&microphones)))
        })
        .collect();
    let kept = microphones_with(|problem| matches!(problem, Problem::Kept(_)));
    let note = last
        .filter(|last| !kept.contains(&last.microphone.as_str()))
        .and_then(|last| note(last, now));
    let can_try_again =
        !microphones_with(|problem| matches!(problem, Problem::Kept(_) | Problem::Refused))
            .is_empty();
    Report {
        warnings,
        note,
        can_try_again,
    }
}

#[cfg(test)]
mod tests;
