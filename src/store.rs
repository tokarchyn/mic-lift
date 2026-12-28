use crate::{
    dates, devices,
    library::{Base, Earlier, Library, Named, Row, Story},
    profile::{LARGEST_BOOST, Profile},
};
use objc2::{rc::Retained, runtime::AnyObject};
use objc2_foundation::{
    NSArray, NSDictionary, NSMutableDictionary, NSNumber, NSString, NSUserDefaults,
};

const MODE: &str = "Mode";
const BOOST: &str = "Boost";
const FLOOR: &str = "QuietFloor";
const GOAL: &str = "VoiceTarget";
const PEAK: &str = "PeakCeiling";
const LOW_CUT: &str = "LowCut";
const LIMITER: &str = "PeakLimiter";
const KEYS: [&str; 7] = [MODE, BOOST, FLOOR, GOAL, PEAK, LOW_CUT, LIMITER];
const SMART: f64 = 0.;
const FIXED: f64 = 1.;

const SETTINGS: &str = "Settings ";
const PROFILES: &str = "Profiles ";
const MICROPHONE: &str = "Microphone";
const NAMED: &str = "Named";
const EARLIER: &str = "Earlier";
const BASE: &str = "Base";
const BASE_SETTINGS: &str = "BaseSettings";
const LAST_ID: &str = "LastID";
const ID: &str = "ID";
const NAME: &str = "Name";
const USED: &str = "Used";
const LEFT: &str = "Left";
const TUNED: &str = "Tuned";
const TUNED_SETTINGS: &str = "TunedSettings";
const FROM: &str = "From";
const WAS: &str = "Was";
const UNTIL: &str = "Until";

type Record = NSDictionary<NSString, AnyObject>;

pub struct Shelf {
    pub microphone: String,
    pub rows: Vec<Row>,
}

struct Writer(Retained<NSMutableDictionary<NSString, AnyObject>>);

impl Writer {
    fn new() -> Self {
        Self(NSMutableDictionary::new())
    }

    fn put(&self, key: &str, value: &AnyObject) {
        self.0.insert(&*NSString::from_str(key), value);
    }

    fn number(&self, key: &str, value: impl Into<f64>) {
        self.put(key, &NSNumber::new_f64(value.into()));
    }

    fn date(&self, key: &str, value: i64) {
        self.put(key, &NSNumber::new_i64(value));
    }

    fn text(&self, key: &str, value: &str) {
        self.put(key, &NSString::from_str(value));
    }

    fn list(&self, key: &str, records: Vec<Retained<Record>>) {
        self.put(key, &NSArray::from_retained_slice(&records));
    }

    fn profile(&self, profile: Profile) {
        for (key, value) in KEYS.into_iter().zip(numbers(profile)) {
            self.number(key, value);
        }
    }

    fn settings(&self, key: &str, profile: Profile) {
        let settings = Self::new();
        settings.profile(profile);
        self.put(key, &settings.done());
    }

    fn done(self) -> Retained<Record> {
        self.0.into_super()
    }
}

fn value<T: objc2::DowncastTarget>(record: &Record, key: &str) -> Option<Retained<T>> {
    record
        .objectForKey(&NSString::from_str(key))?
        .downcast()
        .ok()
}

fn number(record: &Record, key: &str) -> Option<f64> {
    value::<NSNumber>(record, key).map(|number| number.doubleValue())
}

fn count(record: &Record, key: &str) -> Option<u32> {
    number(record, key).map(|number| number as u32)
}

fn date(record: &Record, key: &str) -> Option<i64> {
    value::<NSNumber>(record, key).map(|number| number.as_i64())
}

fn text(record: &Record, key: &str) -> Option<String> {
    value::<NSString>(record, key).map(|text| text.to_string())
}

fn as_record(object: Retained<AnyObject>) -> Option<Retained<Record>> {
    let record = object.downcast::<NSDictionary>().ok()?;
    Some(unsafe { Retained::cast_unchecked(record) })
}

fn list(record: &Record, key: &str) -> Vec<Retained<Record>> {
    let Some(items) = value::<NSArray>(record, key) else {
        return vec![];
    };
    items.iter().filter_map(as_record).collect()
}

fn numbers(profile: Profile) -> [f64; 7] {
    [
        if profile.smart { SMART } else { FIXED },
        profile.boost().into(),
        profile.floor.into(),
        profile.goal.into(),
        profile.ceiling.into(),
        f64::from(u8::from(profile.low_cut)),
        f64::from(u8::from(profile.limiter)),
    ]
}

fn profile_from(saved: impl Fn(&str) -> Option<f64>) -> Profile {
    let plain = Profile::default();
    let level =
        |key, usual: i8| saved(key).map_or(usual, |value| value.round().clamp(-90., 0.) as i8);
    let switch = |key, usual| saved(key).map_or(usual, |value| value != 0.);
    Profile {
        smart: saved(MODE).is_none_or(|mode| mode == SMART),
        low_cut: switch(LOW_CUT, plain.low_cut),
        limiter: switch(LIMITER, plain.limiter),
        boost_tenths: saved(BOOST).map_or(plain.boost_tenths, |boost| {
            (boost.clamp(0., LARGEST_BOOST) * 10.).round() as u16
        }),
        floor: level(FLOOR, plain.floor),
        goal: level(GOAL, plain.goal),
        ceiling: level(PEAK, plain.ceiling),
    }
}

fn profile_in(record: &Record) -> Profile {
    profile_from(|key| number(record, key))
}

fn record_of(library: &Library) -> Retained<Record> {
    let record = Writer::new();
    record.text(MICROPHONE, &library.microphone);
    record.number(LAST_ID, library.last_id);
    record.date(USED, library.used as i64);
    match library.base {
        Base::Named(id) => record.number(BASE, id),
        Base::Settings(profile) => record.settings(BASE_SETTINGS, profile),
    }
    if let Some((profile, at)) = library.tuned {
        record.settings(TUNED_SETTINGS, profile);
        record.date(TUNED, at);
    }
    let named = library.named.iter().map(|named| {
        let record = Writer::new();
        record.number(ID, named.id);
        record.text(NAME, &named.name);
        record.profile(named.profile);
        record.done()
    });
    record.list(NAMED, named.collect());
    let earlier = library.earlier.iter().map(|entry| {
        let record = Writer::new();
        record.profile(entry.profile);
        record.date(LEFT, entry.left);
        record.date(USED, entry.used as i64);
        if let Some(at) = entry.tuned {
            record.date(TUNED, at);
        }
        match &entry.story {
            Story::Used => {}
            Story::From(name) => record.text(FROM, name),
            Story::Was(name) => record.text(WAS, name),
            Story::Until(name) => record.text(UNTIL, name),
        }
        record.done()
    });
    record.list(EARLIER, earlier.collect());
    record.done()
}

fn settings(record: &Record, key: &str) -> Option<Profile> {
    let settings = record.objectForKey(&NSString::from_str(key))?;
    as_record(settings).map(|settings| profile_in(&settings))
}

fn library_in(record: &Record, current: Profile) -> Library {
    let seconds = |record: &Record| date(record, USED).unwrap_or_default().max(0) as u64;
    let named: Vec<Named> = list(record, NAMED)
        .iter()
        .filter_map(|record| {
            Some(Named {
                id: count(record, ID)?,
                name: text(record, NAME)?,
                profile: profile_in(record),
            })
        })
        .collect();
    let earlier = list(record, EARLIER)
        .iter()
        .filter_map(|record| {
            let story = if let Some(name) = text(record, FROM) {
                Story::From(name)
            } else if let Some(name) = text(record, WAS) {
                Story::Was(name)
            } else if let Some(name) = text(record, UNTIL) {
                Story::Until(name)
            } else {
                Story::Used
            };
            Some(Earlier {
                profile: profile_in(record),
                left: date(record, LEFT)?,
                used: seconds(record),
                tuned: date(record, TUNED),
                story,
            })
        })
        .collect();
    let largest = named.iter().map(|named| named.id).max().unwrap_or(0);
    Library {
        microphone: text(record, MICROPHONE).unwrap_or_default(),
        base: count(record, BASE).map_or_else(
            || Base::Settings(settings(record, BASE_SETTINGS).unwrap_or(current)),
            Base::Named,
        ),
        last_id: count(record, LAST_ID).unwrap_or(0).max(largest),
        used: seconds(record),
        tuned: settings(record, TUNED_SETTINGS).zip(date(record, TUNED)),
        named,
        earlier,
        borrowed: None,
    }
}

fn defaults() -> Retained<NSUserDefaults> {
    NSUserDefaults::standardUserDefaults()
}

fn key(kind: &str, source: Option<&str>) -> Retained<NSString> {
    NSString::from_str(&format!("{kind}{}", source.unwrap_or_default()))
}

fn read(kind: &str, source: Option<&str>) -> Option<Retained<Record>> {
    defaults().dictionaryForKey(&key(kind, source))
}

fn write(kind: &str, source: Option<&str>, record: &Record) {
    unsafe { defaults().setObject_forKey(Some(record), &key(kind, source)) };
}

fn unassigned(key: &str) -> Option<f64> {
    let key = NSString::from_str(key);
    defaults()
        .objectForKey(&key)
        .map(|_| defaults().doubleForKey(&key))
}

fn forget_unassigned() {
    for key in KEYS.map(String::from).into_iter().chain([PROFILES.into()]) {
        defaults().removeObjectForKey(&NSString::from_str(&key));
    }
}

fn library(source: Option<&str>, current: Profile) -> Library {
    let library =
        read(PROFILES, source).unwrap_or_else(|| Writer::new().done());
    let mut library = library_in(&library, current);
    library.prune(dates::now());
    if let Some(title) = source.and_then(connected_title) {
        library.microphone = title;
    }
    library
}

fn connected_title(source: &str) -> Option<String> {
    devices::sources()
        .into_iter()
        .find(|microphone| devices::uid(microphone.id).as_deref() == Some(source))
        .map(|microphone| microphone.title)
}

pub fn load(source: Option<&str>) -> (Profile, Library) {
    let saved = source.and_then(|_| read(SETTINGS, source));
    if let Some(saved) = saved {
        let profile = profile_in(&saved);
        return (profile, library(source, profile));
    }
    let adopting = KEYS.iter().any(|key| unassigned(key).is_some());
    if !adopting && source.is_some() {
        let profile = Profile::default();
        return (profile, library(source, profile));
    }
    let profile = profile_from(unassigned);
    let mut library = library(None, profile);
    if let Some(source) = source {
        library.microphone = connected_title(source).unwrap_or_default();
        save_profile(Some(source), profile);
        save_library(Some(source), &library);
        forget_unassigned();
    }
    (profile, library)
}

pub fn save_profile(source: Option<&str>, profile: Profile) {
    if source.is_some() {
        let record = Writer::new();
        record.profile(profile);
        write(SETTINGS, source, &record.done());
    } else {
        for (key, value) in KEYS.into_iter().zip(numbers(profile)) {
            defaults().setDouble_forKey(value, &NSString::from_str(key));
        }
    }
}

pub fn save_library(source: Option<&str>, library: &Library) {
    write(PROFILES, source, &record_of(library));
}

pub fn others(source: Option<&str>) -> Vec<Shelf> {
    let keys = defaults().dictionaryRepresentation().allKeys();
    let mut shelves: Vec<Shelf> = keys
        .iter()
        .filter_map(|key| Some(key.to_string().strip_prefix(SETTINGS)?.to_owned()))
        .filter(|other| Some(other.as_str()) != source)
        .filter_map(|other| {
            let profile = profile_in(&*read(SETTINGS, Some(&other))?);
            let library = library(Some(&other), profile);
            let rows = library.offers(profile, dates::stamp);
            let microphone = library.microphone;
            (!rows.is_empty() && !microphone.is_empty()).then_some(Shelf { microphone, rows })
        })
        .collect();
    shelves.sort_by(|a, b| a.microphone.cmp(&b.microphone));
    shelves
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saved_settings_survive_and_missing_ones_use_the_defaults() {
        assert_eq!(profile_from(|_| None), Profile::default());
        let saved = |key: &str| match key {
            MODE => Some(1.),
            BOOST => Some(24.04),
            FLOOR => Some(-85.4),
            PEAK => Some(-3.),
            LIMITER => Some(0.),
            _ => None,
        };
        let profile = profile_from(saved);
        assert!(!profile.smart && !profile.limiter);
        assert_eq!((profile.boost_tenths, profile.floor), (240, -85));
        assert_eq!((profile.ceiling, profile.settings().peak), (-3, 0));
        assert_eq!(profile.goal, Profile::default().goal);
    }

    #[test]
    fn a_library_comes_back_exactly_as_it_was_saved() {
        let quiet = Profile {
            smart: false,
            limiter: false,
            low_cut: true,
            boost_tenths: 123,
            floor: -61,
            goal: -20,
            ceiling: -7,
        };
        let entry = |story, tuned| Earlier {
            profile: quiet,
            left: 1_798_459_200,
            used: 1_900_000,
            tuned,
            story,
        };
        let library = Library {
            microphone: "Wireless GO RX".into(),
            named: vec![
                Named {
                    id: 3,
                    name: "Дім — “Desk”".into(),
                    profile: quiet,
                },
                Named {
                    id: 5,
                    name: "Couch".into(),
                    profile: Profile::default(),
                },
            ],
            earlier: vec![
                entry(Story::Used, Some(1_798_459_100)),
                entry(Story::From("Desk".into()), None),
                entry(Story::Was("Desk".into()), None),
                entry(Story::Until("Desk".into()), None),
            ],
            base: Base::Named(3),
            tuned: Some((quiet, 1_798_459_100)),
            used: 42,
            last_id: 9,
            borrowed: None,
        };
        let restored = |library: &Library| library_in(&record_of(library), Profile::default());
        assert_eq!(restored(&library), library);
        let empty = Library::default();
        assert_eq!(restored(&empty), empty);
        let started = Library {
            base: Base::Settings(quiet),
            ..empty
        };
        assert_eq!(restored(&started), started);
        assert_eq!(library_in(&Writer::new().done(), quiet), started);
    }
}
