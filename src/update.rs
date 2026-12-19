use block2::RcBlock;
use objc2_app_kit::NSWorkspace;
use objc2_foundation::{
    NSBundle, NSData, NSDictionary, NSError, NSHTTPURLResponse, NSJSONReadingOptions,
    NSJSONSerialization, NSMutableURLRequest, NSOperationQueue, NSString, NSURL,
    NSURLRequestCachePolicy, NSURLResponse, NSURLSession, NSURLSessionConfiguration,
    NSUserDefaults, ns_string,
};
use std::{
    iter,
    time::{SystemTime, UNIX_EPOCH},
};

const RELEASES: &str = "https://github.com/tokarchyn/mic-lift/releases";
const LATEST_RELEASE: &str = "https://api.github.com/repos/tokarchyn/mic-lift/releases/latest";
const CHECK_EVERY_SECONDS: f64 = 6. * 60. * 60.;
pub const DUE_CHECK_SECONDS: f64 = 60. * 60.;
const REQUEST_TIMEOUT_SECONDS: f64 = 30.;
const HTTP_OK: isize = 200;

fn numbers(version: &str) -> Option<Vec<u32>> {
    version
        .split('.')
        .map(|part| {
            let digits = !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit());
            digits.then(|| part.parse().ok()).flatten()
        })
        .collect()
}

fn version_of_tag(tag: &str) -> Option<String> {
    let numbers = numbers(tag.strip_prefix('v')?)?;
    let parts: Vec<String> = numbers.iter().map(u32::to_string).collect();
    Some(parts.join("."))
}

fn is_newer(candidate: &str, current: &str) -> bool {
    let (Some(candidate), Some(current)) = (numbers(candidate), numbers(current)) else {
        return false;
    };
    let length = candidate.len().max(current.len());
    let padded = |numbers: Vec<u32>| numbers.into_iter().chain(iter::repeat(0)).take(length);
    padded(candidate).gt(padded(current))
}

fn is_due_at(checked_at: f64, now: f64) -> bool {
    checked_at <= 0. || now < checked_at || now - checked_at >= CHECK_EVERY_SECONDS
}

fn released_version(status: isize, body: &NSData) -> Option<String> {
    if status != HTTP_OK {
        return None;
    }
    let json =
        NSJSONSerialization::JSONObjectWithData_options_error(body, NSJSONReadingOptions::empty())
            .ok()?;
    let release = json.downcast::<NSDictionary>().ok()?;
    let tag = release
        .objectForKey(ns_string!("tag_name"))?
        .downcast::<NSString>()
        .ok()?;
    version_of_tag(&tag.to_string())
}

fn now() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0., |since| since.as_secs_f64())
}

fn running_version() -> Option<String> {
    if crate::is_dev() {
        return NSUserDefaults::standardUserDefaults()
            .stringForKey(ns_string!("CheckUpdatesAsVersion"))
            .map(|version| version.to_string());
    }
    NSBundle::mainBundle()
        .objectForInfoDictionaryKey(ns_string!("CFBundleShortVersionString"))
        .and_then(|version| version.downcast::<NSString>().ok())
        .map(|version| version.to_string())
}

fn latest_known() -> Option<String> {
    NSUserDefaults::standardUserDefaults()
        .stringForKey(ns_string!("UpdateVersion"))
        .map(|version| version.to_string())
}

fn remember(version: &str) {
    let defaults = NSUserDefaults::standardUserDefaults();
    let version = NSString::from_str(version);
    unsafe { defaults.setObject_forKey(Some(&version), ns_string!("UpdateVersion")) };
    defaults.setDouble_forKey(now(), ns_string!("UpdateCheckedAt"));
}

pub fn available() -> Option<String> {
    let running = running_version()?;
    latest_known().filter(|latest| is_newer(latest, &running))
}

pub fn is_due() -> bool {
    let checked_at =
        NSUserDefaults::standardUserDefaults().doubleForKey(ns_string!("UpdateCheckedAt"));
    running_version().is_some() && is_due_at(checked_at, now())
}

pub fn check(found: impl Fn() + 'static) {
    let Some(url) = NSURL::URLWithString(&NSString::from_str(LATEST_RELEASE)) else {
        return;
    };
    let request = NSMutableURLRequest::requestWithURL_cachePolicy_timeoutInterval(
        &url,
        NSURLRequestCachePolicy::ReloadIgnoringLocalCacheData,
        REQUEST_TIMEOUT_SECONDS,
    );
    request.setValue_forHTTPHeaderField(
        Some(ns_string!("application/vnd.github+json")),
        ns_string!("Accept"),
    );
    let configuration = NSURLSessionConfiguration::ephemeralSessionConfiguration();
    let session = unsafe {
        NSURLSession::sessionWithConfiguration_delegate_delegateQueue(
            &configuration,
            None,
            Some(&NSOperationQueue::mainQueue()),
        )
    };
    let finished = RcBlock::new(
        move |body: *mut NSData, response: *mut NSURLResponse, _: *mut NSError| {
            let (Some(body), Some(response)) =
                (unsafe { body.as_ref() }, unsafe { response.as_ref() })
            else {
                return;
            };
            let status = response
                .downcast_ref::<NSHTTPURLResponse>()
                .map_or(0, |response| response.statusCode());
            if let Some(version) = released_version(status, body) {
                remember(&version);
                found();
            }
        },
    );
    let task = unsafe { session.dataTaskWithRequest_completionHandler(&request, &finished) };
    task.resume();
    session.finishTasksAndInvalidate();
}

pub fn open_release_page() {
    let Some(version) = latest_known() else {
        return;
    };
    let page = NSString::from_str(&format!("{RELEASES}/tag/v{version}"));
    if let Some(url) = NSURL::URLWithString(&page) {
        NSWorkspace::sharedWorkspace().openURL(&url);
    }
}

#[cfg(test)]
mod tests;
