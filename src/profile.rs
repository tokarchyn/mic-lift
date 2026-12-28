use crate::dsp::Settings;
use std::ops::RangeInclusive;

pub const LARGEST_BOOST: f64 = 60.;
const CLOSEST_LEVELS: i8 = 6;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    Ceiling,
    Target,
    Threshold,
}

impl Level {
    pub const ALL: [Self; 3] = [Self::Ceiling, Self::Target, Self::Threshold];

    pub fn range(self) -> RangeInclusive<i8> {
        match self {
            Self::Ceiling => -12..=-1,
            Self::Target => -30..=-12,
            Self::Threshold => -72..=-30,
        }
    }

    pub fn clamp(self, value: f64) -> i8 {
        let range = self.range();
        value
            .round()
            .clamp((*range.start()).into(), (*range.end()).into()) as i8
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Profile {
    pub smart: bool,
    pub low_cut: bool,
    pub limiter: bool,
    pub boost_tenths: u16,
    pub floor: i8,
    pub goal: i8,
    pub ceiling: i8,
}

impl Default for Profile {
    fn default() -> Self {
        let s = Settings::default();
        Self {
            smart: s.smart,
            low_cut: s.low_cut,
            limiter: true,
            boost_tenths: s.boost_tenths,
            floor: s.floor,
            goal: s.goal,
            ceiling: s.peak,
        }
    }
}

impl Profile {
    pub fn settings(self) -> Settings {
        Settings {
            smart: self.smart,
            low_cut: self.low_cut,
            boost_tenths: self.boost_tenths,
            floor: self.floor,
            goal: self.goal,
            peak: if self.limiter { self.ceiling } else { 0 },
        }
    }

    pub fn tuned(self, settings: Settings) -> Self {
        Self {
            smart: settings.smart,
            low_cut: settings.low_cut,
            limiter: settings.peak < 0,
            boost_tenths: settings.boost_tenths,
            floor: settings.floor,
            goal: settings.goal,
            ceiling: if settings.peak < 0 {
                settings.peak
            } else {
                self.ceiling
            },
        }
    }

    fn audible(self) -> Settings {
        let plain = Settings::default();
        match self.settings() {
            settings if settings.smart => settings,
            settings => Settings {
                floor: plain.floor,
                goal: plain.goal,
                ..settings
            },
        }
    }

    pub fn sounds_like(self, other: Self) -> bool {
        self.audible() == other.audible()
    }

    pub fn boost(self) -> f32 {
        self.settings().boost()
    }

    pub fn with_mode(self, smart: bool) -> Self {
        let mut settings = self.settings();
        settings.switch_mode(smart);
        Self {
            smart,
            boost_tenths: settings.boost_tenths,
            ..self
        }
    }

    pub fn level(self, level: Level) -> i8 {
        match level {
            Level::Ceiling => self.ceiling,
            Level::Target => self.goal,
            Level::Threshold => self.floor,
        }
    }

    pub fn uses(self, level: Level) -> bool {
        match level {
            Level::Ceiling => self.limiter,
            Level::Target | Level::Threshold => self.smart,
        }
    }

    pub fn with_level(self, level: Level, value: f64) -> Self {
        let value = level.clamp(value);
        match level {
            Level::Ceiling => Self {
                ceiling: value,
                ..self
            },
            Level::Target => Self {
                goal: value.max(self.floor.saturating_add(CLOSEST_LEVELS)),
                ..self
            },
            Level::Threshold => Self {
                floor: value.min(self.goal - CLOSEST_LEVELS),
                ..self
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn turning_the_limiter_off_remembers_the_ceiling() {
        let off = Profile {
            limiter: false,
            ceiling: -5,
            ..Profile::default()
        };
        assert_eq!(off.settings().peak, 0);
        assert_eq!(off.tuned(off.settings()), off);
        let on = Profile {
            limiter: true,
            ..off
        };
        assert_eq!(on.settings().peak, -5);
    }

    #[test]
    fn settings_that_change_nothing_you_hear_count_as_the_same() {
        let fixed = Profile::default().with_mode(false);
        assert!(fixed.sounds_like(Profile {
            floor: -70,
            ..fixed
        }));
        assert!(!fixed.sounds_like(Profile::default()));
        let open = Profile {
            limiter: false,
            ..Profile::default()
        };
        assert!(open.sounds_like(Profile {
            ceiling: -9,
            ..open
        }));
        assert!(!open.sounds_like(Profile { floor: -70, ..open }));
    }

    #[test]
    fn threshold_and_target_never_get_closer_than_six_db() {
        let start = Profile::default();
        assert_eq!(start.with_level(Level::Threshold, -10.).floor, -30);
        let low = start.with_level(Level::Target, -30.);
        assert_eq!(low.goal, -30);
        assert_eq!(low.with_level(Level::Threshold, -30.).floor, -36);
        let high = start.with_level(Level::Threshold, -30.);
        assert_eq!(high.with_level(Level::Target, -30.).goal, -24);
        assert_eq!(start.with_level(Level::Threshold, -99.).floor, -72);
    }

    #[test]
    fn fixed_never_starts_with_a_large_smart_boost() {
        let strong = Profile {
            boost_tenths: 340,
            ..Profile::default()
        };
        assert_eq!(strong.with_mode(false).boost_tenths, 156);
        assert_eq!(strong.with_mode(true).boost_tenths, 340);
    }
}
