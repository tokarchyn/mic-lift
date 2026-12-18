use crate::devices;
use objc2::runtime::AnyObject;
use objc2_app_kit::{NSRunningApplication, NSWorkspace};
use objc2_foundation::{NSBundle, NSMutableDictionary, NSString, NSURL, ns_string};
use std::time::{Duration, Instant};

const INSTALLED_INFO: &str =
    "/Library/Audio/Plug-Ins/HAL/Mic Lift Enhanced.driver/Contents/Info.plist";
const INSTALLER_START: Duration = Duration::from_secs(15);
const AUDIO_RESTART: Duration = Duration::from_secs(10);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Driver {
    Missing,
    Outdated,
    Ready,
}

pub fn status() -> Driver {
    judge(
        devices::enhanced_present(),
        installed_version(),
        bundled_version(),
    )
}

pub fn installed() -> bool {
    devices::enhanced_present()
}

fn judge(present: bool, installed: Option<u32>, bundled: Option<u32>) -> Driver {
    let older_than_bundled =
        bundled.is_some_and(|bundled| installed.is_none_or(|installed| installed < bundled));
    if !present {
        Driver::Missing
    } else if older_than_bundled {
        Driver::Outdated
    } else {
        Driver::Ready
    }
}

fn version(text: &NSString) -> Option<u32> {
    text.to_string().trim().parse().ok()
}

fn installed_version() -> Option<u32> {
    let info = unsafe {
        NSMutableDictionary::<NSString, AnyObject>::dictionaryWithContentsOfFile(
            &NSString::from_str(INSTALLED_INFO),
        )
    }?;
    let text = info.objectForKey(ns_string!("CFBundleVersion"))?;
    version(&*text.downcast::<NSString>().ok()?)
}

pub fn bundled_version() -> Option<u32> {
    let text =
        NSBundle::mainBundle().objectForInfoDictionaryKey(ns_string!("MicLiftEnhancedVersion"))?;
    version(&*text.downcast::<NSString>().ok()?)
}

pub fn open_installer() -> bool {
    let Some(path) = NSBundle::mainBundle().pathForResource_ofType(
        Some(ns_string!("Mic Lift Enhanced")),
        Some(ns_string!("pkg")),
    ) else {
        return false;
    };
    NSWorkspace::sharedWorkspace().openURL(&NSURL::fileURLWithPath(&path))
}

pub fn installer_running() -> bool {
    !NSRunningApplication::runningApplicationsWithBundleIdentifier(ns_string!(
        "com.apple.installer"
    ))
    .is_empty()
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Progress {
    Waiting,
    Done,
    Failed,
}

pub struct Watch {
    opened: Instant,
    installer_seen: bool,
    installer_left: Option<Instant>,
}

impl Watch {
    pub fn new(opened: Instant) -> Self {
        Self {
            opened,
            installer_seen: false,
            installer_left: None,
        }
    }

    pub fn observe(&mut self, now: Instant, ready: bool, installer_running: bool) -> Progress {
        if ready {
            return Progress::Done;
        }
        if installer_running {
            self.installer_seen = true;
            self.installer_left = None;
            return Progress::Waiting;
        }
        let (since, patience) = if self.installer_seen {
            (*self.installer_left.get_or_insert(now), AUDIO_RESTART)
        } else {
            (self.opened, INSTALLER_START)
        };
        if now.duration_since(since) < patience {
            Progress::Waiting
        } else {
            Progress::Failed
        }
    }
}

#[cfg(test)]
mod tests;
