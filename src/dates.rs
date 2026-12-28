use objc2::rc::Retained;
use objc2_foundation::{
    NSCalendar, NSCalendarUnit, NSDate, NSDateFormatter, NSDateFormatterStyle, NSLocale, NSString, ns_string,
};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Clone, Debug, PartialEq)]
pub struct Stamp {
    pub nearby: Option<&'static str>,
    pub date: String,
    pub time: String,
}

impl Stamp {
    pub fn title(&self) -> String {
        match self.nearby {
            Some("today") => format!("Today, {}", self.time),
            Some(_) => format!("Yesterday, {}", self.time),
            None => format!("{}, {}", self.date, self.time),
        }
    }

    pub fn tuned(&self) -> String {
        let day = self.nearby.unwrap_or(&self.date);
        format!("Tuned {day}, {}", self.time)
    }
}

pub fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |time| time.as_secs() as i64)
}

fn day(date: &NSDate, pattern: &NSString) -> String {
    let format = NSDateFormatter::new();
    let english = NSLocale::localeWithLocaleIdentifier(ns_string!("en_US_POSIX"));
    format.setLocale(Some(&english));
    format.setDateFormat(Some(pattern));
    format.stringFromDate(date).to_string()
}

fn clock(date: &NSDate) -> String {
    let format = NSDateFormatter::new();
    format.setDateStyle(NSDateFormatterStyle::NoStyle);
    format.setTimeStyle(NSDateFormatterStyle::ShortStyle);
    format.stringFromDate(date).to_string()
}

pub fn stamp(seconds: i64) -> Stamp {
    let date: Retained<NSDate> = NSDate::dateWithTimeIntervalSince1970(seconds as f64);
    let calendar = NSCalendar::currentCalendar();
    let this_year =
        calendar.isDate_equalToDate_toUnitGranularity(&date, &NSDate::date(), NSCalendarUnit::Year);
    let pattern = if this_year {
        ns_string!("d MMM")
    } else {
        ns_string!("d MMM y")
    };
    Stamp {
        nearby: if calendar.isDateInToday(&date) {
            Some("today")
        } else if calendar.isDateInYesterday(&date) {
            Some("yesterday")
        } else {
            None
        },
        date: day(&date, pattern),
        time: clock(&date),
    }
}

pub fn duration(seconds: u64) -> String {
    const MINUTE: u64 = 60;
    const HOUR: u64 = 60 * MINUTE;
    const DAY: u64 = 24 * HOUR;
    let (size, unit) = match seconds {
        0..MINUTE => (1, "s"),
        MINUTE..HOUR => (MINUTE, "min"),
        HOUR.. if seconds < 2 * DAY => (HOUR, "h"),
        _ if seconds < 14 * DAY => (DAY, "days"),
        _ => (7 * DAY, "weeks"),
    };
    format!("{} {unit}", seconds / size)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn durations_use_the_largest_unit_that_still_says_something() {
        for (seconds, text) in [
            (4, "4 s"),
            (59, "59 s"),
            (60, "1 min"),
            (3 * 3600 + 1800, "3 h"),
            (47 * 3600, "47 h"),
            (49 * 3600, "2 days"),
            (15 * 86400, "2 weeks"),
        ] {
            assert_eq!(duration(seconds), text);
        }
    }

    #[test]
    fn stamps_name_today_and_yesterday_and_date_the_rest() {
        let now = now();
        assert_eq!(stamp(now).nearby, Some("today"));
        assert_eq!(stamp(now - 86400).nearby, Some("yesterday"));
        let old = stamp(now - 40 * 86400);
        assert_eq!(old.nearby, None);
        assert_eq!(old.title(), format!("{}, {}", old.date, old.time));
        assert!(stamp(now).title().starts_with("Today, "));
        assert!(stamp(now).tuned().starts_with("Tuned today, "));
        assert!(old.tuned().starts_with(&format!("Tuned {}", old.date)));
    }
}
