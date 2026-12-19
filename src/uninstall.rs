use crate::{
    App,
    driver::{self, Progress},
    page::{Actions, Page, Step, Words},
};
use objc2::sel;
use objc2_app_kit::{NSColor, NSView};
use objc2_foundation::{NSBundle, NSFileManager, NSUserDefaults};
use objc2_service_management::{SMAppService, SMAppServiceStatus as Status};
use std::{
    cell::{Cell, RefCell},
    path::Path,
    process::{Child, Command, Stdio},
};

const RECEIPTS: [&str; 3] = [
    "io.github.tokarchyn.miclift.enhanced.pkg",
    "io.github.tokarchyn.miclift.pkg",
    "local.miclift.wirelessgo.pkg",
];
const AUDIO_RESTART_DELAY_SECONDS: u32 = 3;

const NEXT_STEPS: [Step; 3] = [
    ("lock", "macOS asks for your password."),
    ("trash", "Mic Lift moves itself to the Trash and quits."),
    (
        "speaker.slash",
        "Mac audio restarts, so sound pauses for a moment.",
    ),
];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Screen {
    Confirm,
    Waiting,
    Kept,
}

fn words(screen: Screen) -> Words {
    match screen {
        Screen::Confirm => Words {
            title: "Uninstall Mic Lift",
            text: "Removes Mic Lift, the Mic Lift Enhanced virtual microphone, your settings and Open at Login. Muted microphones turn back on.",
            action: "Uninstall…",
            next_steps: true,
            waiting: false,
        },
        Screen::Waiting => Words {
            title: "Enter your password",
            text: "macOS asks for your password to remove Mic Lift Enhanced.",
            action: "Uninstalling…",
            next_steps: true,
            waiting: true,
        },
        Screen::Kept => Words {
            title: "Mic Lift wasn’t uninstalled",
            text: "Nothing was removed. macOS needs your password to remove Mic Lift Enhanced.",
            action: "Try Again",
            next_steps: true,
            waiting: false,
        },
    }
}

pub struct Uninstall {
    page: Page,
    screen: Cell<Option<Screen>>,
    removal: RefCell<Option<Child>>,
}

impl Uninstall {
    pub fn new(app: &App, root: &NSView) -> Self {
        let actions = Actions {
            cancel: sel!(uninstallCancel:),
            confirm: sel!(uninstallNow:),
        };
        let color = NSColor::systemRedColor();
        Self {
            page: Page::new(app, root, &NEXT_STEPS, actions, &color),
            screen: Cell::default(),
            removal: RefCell::default(),
        }
    }

    pub fn is_open(&self) -> bool {
        self.screen.get().is_some()
    }

    pub fn is_waiting(&self) -> bool {
        self.screen.get() == Some(Screen::Waiting)
    }

    pub fn offer(&self) {
        self.show(Screen::Confirm);
    }

    pub fn start(&self) -> bool {
        match removal().spawn() {
            Ok(child) => {
                self.removal.replace(Some(child));
                self.show(Screen::Waiting);
                true
            }
            Err(_) => {
                self.show(Screen::Kept);
                false
            }
        }
    }

    pub fn check(&self) -> Progress {
        let finished = match self.removal.borrow_mut().as_mut() {
            Some(child) => child
                .try_wait()
                .map(|status| status.map(|status| status.success())),
            None => return Progress::Waiting,
        };
        match finished {
            Ok(None) => Progress::Waiting,
            Ok(Some(true)) => {
                self.removal.take();
                Progress::Done
            }
            Ok(Some(false)) | Err(_) => {
                self.removal.take();
                self.show(Screen::Kept);
                Progress::Failed
            }
        }
    }

    pub fn close(&self) {
        if let Some(mut child) = self.removal.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
        self.screen.take();
        self.page.hide();
    }

    fn show(&self, screen: Screen) {
        self.page.show(words(screen));
        self.screen.set(Some(screen));
    }
}

pub fn remove_login_item() {
    let service = unsafe { SMAppService::mainAppService() };
    if matches!(
        unsafe { service.status() },
        Status::Enabled | Status::RequiresApproval
    ) {
        let _ = unsafe { service.unregisterAndReturnError() };
    }
}

pub fn move_to_trash() {
    let bundle = NSBundle::mainBundle().bundleURL();
    let _ = NSFileManager::defaultManager().trashItemAtURL_resultingItemURL_error(&bundle, None);
}

pub fn forget_settings() {
    let Some(id) = NSBundle::mainBundle().bundleIdentifier() else {
        return;
    };
    NSUserDefaults::standardUserDefaults().removePersistentDomainForName(&id);
    if let Some(home) = std::env::var_os("HOME") {
        let file = Path::new(&home).join(format!("Library/Preferences/{id}.plist"));
        let _ = std::fs::remove_file(file);
    }
    let _ = Command::new("/usr/bin/tccutil")
        .args(["reset", "Microphone", &id.to_string()])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}

fn removal() -> Command {
    let prompt = format!(
        "{} needs your password to remove Mic Lift Enhanced.",
        crate::name()
    );
    let mut command = Command::new("/usr/bin/osascript");
    command
        .arg("-e")
        .arg(removal_script(&prompt))
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    command
}

fn removal_script(prompt: &str) -> String {
    let forget = RECEIPTS
        .map(|receipt| format!("/usr/sbin/pkgutil --forget {receipt} >/dev/null 2>&1"))
        .join("; ");
    let shell = format!(
        "/bin/rm -rf '{}'; {forget}; (/bin/sleep {AUDIO_RESTART_DELAY_SECONDS}; /usr/bin/killall coreaudiod) >/dev/null 2>&1 &",
        driver::INSTALLED
    );
    format!(
        "do shell script {} with prompt {} with administrator privileges",
        applescript_text(&shell),
        applescript_text(prompt)
    )
}

fn applescript_text(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
}

#[cfg(test)]
mod tests;
