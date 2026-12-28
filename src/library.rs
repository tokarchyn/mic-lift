use crate::{
    dates::{Stamp, duration},
    profile::Profile,
};

const BRIEF: u64 = 10;
const LASTING: u64 = 10 * 60;
const DAY: i64 = 24 * 60 * 60;
const MOST_EARLIER: usize = 100;
const LONGEST_NAME: usize = 60;
const DEFAULT: &str = "Default";

pub type Dates = fn(i64) -> Stamp;

#[derive(Clone, Debug, PartialEq)]
pub struct Named {
    pub id: u32,
    pub name: String,
    pub profile: Profile,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Base {
    Named(u32),
    Settings(Profile),
}

impl Default for Base {
    fn default() -> Self {
        Self::Settings(Profile::default())
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Story {
    Used,
    From(String),
    Was(String),
    Until(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Earlier {
    pub profile: Profile,
    pub left: i64,
    pub used: u64,
    pub tuned: Option<i64>,
    pub story: Story,
}

impl Earlier {
    fn title(&self, dates: Dates) -> String {
        match self.tuned {
            Some(at) => dates(at).tuned(),
            None => dates(self.left).title(),
        }
    }

    fn detail(&self) -> String {
        let used = duration(self.used);
        match &self.story {
            Story::Used => format!("Used for {used}"),
            Story::From(name) => format!("Used for {used}, from {name}"),
            Story::Was(name) => format!("Was {name}"),
            Story::Until(name) => format!("{name} until then"),
        }
    }

    fn lasts(&self, now: i64) -> bool {
        now - self.left < DAY
            || self.used >= LASTING
            || self.tuned.is_some()
            || matches!(self.story, Story::Was(_) | Story::Until(_))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Now,
    Named(u32),
    Default,
    Earlier,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub kind: Kind,
    pub title: String,
    pub detail: String,
    pub profile: Profile,
    pub base: Base,
    pub suggestion: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Naming {
    Empty,
    Free,
    InUse,
    Replaces(String),
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Spot {
    Named(usize),
    Default,
    Earlier(usize),
    Loose,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Library {
    pub microphone: String,
    pub named: Vec<Named>,
    pub earlier: Vec<Earlier>,
    pub base: Base,
    pub tuned: Option<(Profile, i64)>,
    pub used: u64,
    pub last_id: u32,
    pub borrowed: Option<(Profile, String)>,
}

fn tidy(name: &str) -> String {
    let words: Vec<_> = name.split_whitespace().collect();
    let short: String = words.join(" ").chars().take(LONGEST_NAME).collect();
    short.trim_end().into()
}

impl Library {
    pub fn way_back(&self, current: Profile) -> String {
        match self.before_changes(current).map(|start| self.spot(start)) {
            Some(Spot::Named(i)) => format!("Go back to {}", self.named[i].name),
            Some(Spot::Default) => format!("Go back to {DEFAULT}"),
            _ => "Go back to the settings you started from".into(),
        }
    }

    fn spot(&self, profile: Profile) -> Spot {
        if let Some(i) = self
            .named
            .iter()
            .position(|named| named.profile.sounds_like(profile))
        {
            return Spot::Named(i);
        }
        if profile.sounds_like(Profile::default()) {
            return Spot::Default;
        }
        if self.base_name().is_some() || self.tuned_at(profile).is_some() {
            return Spot::Loose;
        }
        self.earlier_like(profile)
            .map_or(Spot::Loose, Spot::Earlier)
    }

    fn earlier_like(&self, profile: Profile) -> Option<usize> {
        self.earlier
            .iter()
            .position(|entry| entry.profile.sounds_like(profile))
    }

    fn base_named(&self) -> Option<&Named> {
        let Base::Named(id) = self.base else {
            return None;
        };
        self.named.iter().find(|named| named.id == id)
    }

    fn base_name(&self) -> Option<&str> {
        self.base_named().map(|named| named.name.as_str())
    }

    pub fn before_changes(&self, current: Profile) -> Option<Profile> {
        let start = match self.base {
            _ if matches!(self.spot(current), Spot::Named(_)) => return None,
            Base::Named(_) => self.base_named()?.profile,
            Base::Settings(profile) => profile,
        };
        (!start.sounds_like(current)).then_some(start)
    }

    fn tuned_at(&self, profile: Profile) -> Option<i64> {
        self.tuned
            .filter(|(tuned, _)| tuned.sounds_like(profile))
            .map(|(_, at)| at)
    }

    fn is_kept(&self, profile: Profile) -> bool {
        matches!(self.spot(profile), Spot::Named(_) | Spot::Default)
    }

    pub fn title(&self, profile: Profile, dates: Dates) -> String {
        match self.spot(profile) {
            Spot::Named(i) => self.named[i].name.clone(),
            Spot::Default => DEFAULT.into(),
            Spot::Earlier(i) => self.earlier[i].title(dates),
            Spot::Loose => match (self.tuned_at(profile), self.base_name()) {
                (Some(at), _) => dates(at).tuned(),
                (None, Some(name)) => format!("{name} — Edited"),
                (None, None) => "Custom".into(),
            },
        }
    }

    pub fn is_saved(&self, profile: Profile) -> bool {
        self.is_kept(profile)
    }

    pub fn base_after(&self, profile: Profile) -> Base {
        match self.spot(profile) {
            Spot::Named(i) => Base::Named(self.named[i].id),
            _ => self.base,
        }
    }

    pub fn leave(&mut self, profile: Profile, seconds: u64, always: bool, now: i64) {
        let used = std::mem::take(&mut self.used) + seconds;
        let brief = used < BRIEF;
        if self.is_kept(profile) {
            return;
        }
        if let Some(at) = self.earlier_like(profile) {
            if !brief {
                let mut entry = self.earlier.remove(at);
                entry.used += used;
                entry.left = now;
                entry.tuned = self.tuned_at(profile).or(entry.tuned);
                if matches!(entry.story, Story::Was(_) | Story::Until(_)) {
                    entry.story = Story::Used;
                }
                self.earlier.insert(0, entry);
            }
        } else if always || !brief {
            let tuned = self.tuned_at(profile);
            let story = match self.base_name() {
                Some(name) => Story::From(name.into()),
                None => Story::Used,
            };
            self.earlier.insert(
                0,
                Earlier {
                    profile,
                    left: now,
                    used: used.max(1),
                    tuned,
                    story,
                },
            );
        }
        self.prune(now);
    }

    pub fn prune(&mut self, now: i64) {
        self.earlier.retain(|entry| entry.lasts(now));
        self.earlier.truncate(MOST_EARLIER);
    }

    fn put_by(&mut self, profile: Profile, story: Story, now: i64) {
        if self.is_kept(profile) {
            return;
        }
        self.earlier
            .retain(|entry| !entry.profile.sounds_like(profile));
        self.earlier.insert(
            0,
            Earlier {
                profile,
                left: now,
                used: 0,
                tuned: None,
                story,
            },
        );
    }

    fn find(&self, name: &str) -> Option<usize> {
        let name = name.to_lowercase();
        self.named
            .iter()
            .position(|named| named.name.to_lowercase() == name)
    }

    pub fn naming(&self, name: &str, renamed: Option<u32>) -> Naming {
        let name = tidy(name);
        if name.is_empty() {
            return Naming::Empty;
        }
        if name.to_lowercase() == DEFAULT.to_lowercase() {
            return Naming::InUse;
        }
        match self.find(&name).map(|i| &self.named[i]) {
            None => Naming::Free,
            Some(named) if renamed == Some(named.id) => Naming::Free,
            Some(_) if renamed.is_some() => Naming::InUse,
            Some(named) => Naming::Replaces(named.name.clone()),
        }
    }

    pub fn save(&mut self, name: &str, profile: Profile, current: Profile, now: i64) -> bool {
        if matches!(self.naming(name, None), Naming::Empty | Naming::InUse) {
            return false;
        }
        let name = tidy(name);
        self.earlier
            .retain(|entry| !entry.profile.sounds_like(profile));
        let id = if let Some(i) = self.find(&name) {
            let old = std::mem::replace(&mut self.named[i].profile, profile);
            let story = Story::Until(self.named[i].name.clone());
            self.put_by(old, story, now);
            self.named[i].id
        } else {
            self.last_id += 1;
            self.named.push(Named {
                id: self.last_id,
                name,
                profile,
            });
            self.last_id
        };
        if profile.sounds_like(current) {
            self.base = Base::Named(id);
        }
        true
    }

    pub fn rename(&mut self, id: u32, name: &str) -> bool {
        if self.naming(name, Some(id)) != Naming::Free {
            return false;
        }
        if let Some(named) = self.named.iter_mut().find(|named| named.id == id) {
            named.name = tidy(name);
        }
        true
    }

    pub fn release(&mut self, id: u32, now: i64) {
        if let Some(i) = self.named.iter().position(|named| named.id == id) {
            let Named { name, profile, .. } = self.named.remove(i);
            if self.base == Base::Named(id) {
                self.base = Base::Settings(profile);
            }
            self.put_by(profile, Story::Was(name), now);
        }
    }

    pub fn rows(&self, current: Profile, dates: Dates) -> Vec<Row> {
        let loose = self.spot(current) == Spot::Loose;
        let now = loose.then(|| Row {
            kind: Kind::Now,
            title: self.title(current, dates),
            detail: String::new(),
            profile: current,
            base: self.base,
            suggestion: self.suggestion(current, dates),
        });
        let named = self.named.iter().map(|named| Row {
            kind: Kind::Named(named.id),
            title: named.name.clone(),
            detail: String::new(),
            profile: named.profile,
            base: Base::Named(named.id),
            suggestion: named.name.clone(),
        });
        let default = Row {
            kind: Kind::Default,
            title: DEFAULT.into(),
            detail: String::new(),
            profile: Profile::default(),
            base: Base::default(),
            suggestion: String::new(),
        };
        let earlier = self
            .earlier
            .iter()
            .filter(|entry| !loose || !entry.profile.sounds_like(current))
            .map(|entry| Row {
                kind: Kind::Earlier,
                title: entry.title(dates),
                detail: entry.detail(),
                profile: entry.profile,
                base: Base::Settings(entry.profile),
                suggestion: entry
                    .tuned
                    .map_or(String::new(), |at| format!("Tuned {}", dates(at).date)),
            });
        now.into_iter()
            .chain(named)
            .chain([default])
            .chain(earlier)
            .collect()
    }

    fn suggestion(&self, profile: Profile, dates: Dates) -> String {
        if let Some(at) = self.tuned_at(profile) {
            return format!("Tuned {}", dates(at).date);
        }
        match (self.base_name(), &self.borrowed) {
            (Some(name), _) => name.into(),
            (None, Some((borrowed, name))) if borrowed.sounds_like(profile) => name.clone(),
            _ => String::new(),
        }
    }

    pub fn offers(&self, current: Profile, dates: Dates) -> Vec<Row> {
        let mut rows = self.rows(current, dates);
        rows.retain(|row| matches!(row.kind, Kind::Named(_)));
        if !self.is_kept(current) {
            let unsaved = Row {
                kind: Kind::Now,
                title: "Current settings".into(),
                detail: String::new(),
                profile: current,
                base: Base::Settings(current),
                suggestion: String::new(),
            };
            rows.insert(0, unsaved);
        }
        rows
    }
}

#[cfg(test)]
mod tests;
