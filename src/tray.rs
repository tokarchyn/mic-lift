use crate::{
    App, icon,
    library::{Kind, Row},
    mute::Report,
    panel::BYPASSED,
};
use objc2::{
    MainThreadOnly,
    rc::Retained,
    runtime::{ProtocolObject, Sel},
    sel,
};
use objc2_app_kit::*;
use objc2_foundation::{
    NSArray, NSAttributedString, NSMutableAttributedString, NSPoint, NSRange, NSRect, NSString,
    ns_string,
};
use objc2_service_management::{SMAppService, SMAppServiceStatus as Status};
use std::cell::{Cell, RefCell};

pub const DEFAULT_PROFILE: u32 = 0;

pub struct Tray {
    item: Retained<NSStatusItem>,
    status: Retained<NSMenuItem>,
    menu: Retained<NSMenu>,
    switch: Retained<NSMenuItem>,
    lines: RefCell<Vec<Retained<NSMenuItem>>>,
    try_again: Retained<NSMenuItem>,
    toggle: Retained<NSMenuItem>,
    source: Retained<NSMenuItem>,
    pub sources: Retained<NSMenu>,
    profile: Retained<NSMenuItem>,
    profiles: Retained<NSMenu>,
    microphone: Retained<NSMenuItem>,
    pub microphones: Retained<NSMenu>,
    pub ignored: Retained<NSMenu>,
    login: Retained<NSMenuItem>,
    update: Retained<NSMenuItem>,
    message: RefCell<String>,
    live: Cell<bool>,
    off: Cell<bool>,
    report: RefCell<Option<Report>>,
}

fn symbol(name: &NSString) -> Option<Retained<NSImage>> {
    NSImage::imageWithSystemSymbolName_accessibilityDescription(name, None)
}

fn new_version_badge(font: &NSFont) -> Option<Retained<NSAttributedString>> {
    let size =
        NSImageSymbolConfiguration::configurationWithPointSize_weight(font.pointSize(), unsafe {
            NSFontWeightRegular
        });
    let palette = NSImageSymbolConfiguration::configurationWithPaletteColors(
        &NSArray::from_retained_slice(&[NSColor::whiteColor(), NSColor::systemBlueColor()]),
    );
    let image = NSImage::imageWithSystemSymbolName_accessibilityDescription(
        ns_string!("arrow.up.circle.fill"),
        Some(ns_string!("New version")),
    )?
    .imageWithSymbolConfiguration(&size.configurationByApplyingConfiguration(&palette))?;
    let attachment = NSTextAttachment::new();
    let image_size = image.size();
    let centered_on_capitals = (font.capHeight() - image_size.height) / 2.;
    attachment.setBounds(NSRect::new(
        NSPoint::new(0., centered_on_capitals),
        image_size,
    ));
    attachment.setImage(Some(&image));
    Some(NSAttributedString::attributedStringWithAttachment(
        &attachment,
    ))
}

fn with_new_version_badge(title: &str) -> Retained<NSAttributedString> {
    let font = NSFont::menuFontOfSize(0.);
    let text = NSMutableAttributedString::from_nsstring(&NSString::from_str(&format!("{title} ")));
    if let Some(badge) = new_version_badge(&font) {
        text.appendAttributedString(&badge);
    }
    unsafe {
        text.addAttribute_value_range(NSFontAttributeName, &font, NSRange::new(0, text.length()))
    };
    text.into_super()
}

impl Tray {
    pub fn new(app: &App) -> Self {
        let mtm = app.mtm();
        let item = NSStatusBar::systemStatusBar().statusItemWithLength(NSVariableStatusItemLength);
        if crate::is_dev()
            && let Some(button) = item.button(mtm)
        {
            button.setTitle(ns_string!("Dev"));
            button.setImagePosition(NSCellImagePosition::ImageLeft);
        }
        let name = crate::name();
        let menu = NSMenu::new(mtm);
        menu.setAutoenablesItems(false);
        menu.setDelegate(Some(ProtocolObject::from_ref(app)));
        let add = |title: &str, action: Option<Sel>, image: &NSString| unsafe {
            let item = menu.addItemWithTitle_action_keyEquivalent(
                &NSString::from_str(title),
                action,
                ns_string!(""),
            );
            item.setTarget(Some(app));
            item.setImage(symbol(image).as_deref());
            item
        };
        add(
            "Show Application",
            Some(sel!(show:)),
            ns_string!("slider.horizontal.3"),
        );
        menu.addItem(&NSMenuItem::separatorItem(mtm));
        let switch = add(
            "Mute All Microphones",
            Some(sel!(switchMicrophone:)),
            ns_string!("waveform.slash"),
        );
        let try_again = add(
            "Try Again",
            Some(sel!(tryAgain:)),
            ns_string!("arrow.clockwise"),
        );
        try_again.setHidden(true);
        let ignored = NSMenu::new(mtm);
        add("Ignored Microphones", None, ns_string!("eye.slash")).setSubmenu(Some(&ignored));
        menu.addItem(&NSMenuItem::separatorItem(mtm));
        let toggle = add("Enhancement", Some(sel!(toggle:)), ns_string!("sparkle"));
        let status = add("", None, ns_string!("waveform"));
        status.setEnabled(false);
        status.setHidden(true);
        let sources = NSMenu::new(mtm);
        let source = add("Source Microphone", None, ns_string!("waveform.and.mic"));
        source.setSubmenu(Some(&sources));
        let profiles = NSMenu::new(mtm);
        profiles.setAutoenablesItems(false);
        let profile = add("Profile", None, ns_string!("person.wave.2"));
        profile.setSubmenu(Some(&profiles));
        menu.addItem(&NSMenuItem::separatorItem(mtm));
        let microphones = NSMenu::new(mtm);
        let microphone = add("Mac Microphone", None, ns_string!("mic"));
        microphone.setSubmenu(Some(&microphones));
        menu.addItem(&NSMenuItem::separatorItem(mtm));
        let login = add("Open at Login", Some(sel!(login:)), ns_string!("power"));
        add(
            &format!("Uninstall {name}…"),
            Some(sel!(uninstall:)),
            ns_string!("trash"),
        );
        let update = add(
            "",
            Some(sel!(downloadUpdate:)),
            ns_string!("arrow.down.circle"),
        );
        update.setHidden(true);
        add(
            &format!("Quit {name}"),
            Some(sel!(quit:)),
            ns_string!("xmark.circle"),
        )
        .setKeyEquivalent(ns_string!("q"));
        item.setMenu(Some(&menu));
        Self {
            item,
            status,
            menu,
            switch,
            lines: RefCell::default(),
            try_again,
            toggle,
            source,
            sources,
            profile,
            profiles,
            microphone,
            microphones,
            ignored,
            login,
            update,
            message: RefCell::default(),
            live: Cell::new(false),
            off: Cell::new(false),
            report: RefCell::default(),
        }
    }

    pub fn update(&self, message: &NSString, live: bool, on: bool, pending: bool) {
        self.status.setTitle(message);
        self.status.setHidden(!on && !pending);
        let image = if live {
            ns_string!("waveform")
        } else if pending {
            ns_string!("hourglass")
        } else {
            ns_string!("exclamationmark.triangle")
        };
        self.status.setImage(symbol(image).as_deref());
        self.toggle.setState(on.into());
        self.toggle.setEnabled(!pending);
        self.source.setHidden(!on);
        self.profile.setHidden(!on);
        self.message.replace(message.to_string());
        self.live.set(live);
        self.draw();
    }

    pub fn show_bypassed(&self, bypassed: bool) {
        let (image, tip) = if bypassed {
            ("exclamationmark.triangle", Some(BYPASSED))
        } else {
            ("mic", None)
        };
        self.microphone
            .setImage(symbol(&NSString::from_str(image)).as_deref());
        self.microphone
            .setToolTip(tip.map(NSString::from_str).as_deref());
    }

    pub fn show_switch(&self, off: bool, report: Report) {
        if self.off.get() == off && self.report.borrow().as_ref() == Some(&report) {
            return;
        }
        for line in self.lines.take() {
            self.menu.removeItem(&line);
        }
        let warnings = report
            .warnings
            .iter()
            .map(|warning| (warning, ns_string!("exclamationmark.triangle")));
        let note = report
            .note
            .iter()
            .map(|note| (note, ns_string!("arrow.uturn.backward")));
        let below = self.menu.indexOfItem(&self.switch) + 1;
        let lines = warnings
            .chain(note)
            .enumerate()
            .map(|(offset, (title, image))| {
                let line = unsafe {
                    self.menu.insertItemWithTitle_action_keyEquivalent_atIndex(
                        &NSString::from_str(title),
                        None,
                        ns_string!(""),
                        below + offset as isize,
                    )
                };
                line.setEnabled(false);
                line.setImage(symbol(image).as_deref());
                line
            })
            .collect();
        self.lines.replace(lines);
        self.try_again.setHidden(!report.can_try_again);
        self.report.replace(Some(report));
        self.off.set(off);
        self.switch.setState(off.into());
        self.draw();
    }

    fn draw(&self) {
        let Some(button) = self.item.button(self.toggle.mtm()) else {
            return;
        };
        let off = self.off.get();
        let report = self.report.borrow();
        let warnings = report
            .as_ref()
            .map_or(&[][..], |report| report.warnings.as_slice());
        let corner = if !warnings.is_empty() {
            Some(ns_string!("exclamationmark"))
        } else if self.live.get() {
            Some(ns_string!("sparkle"))
        } else {
            None
        };
        let switch_state = if off {
            "Microphones muted"
        } else {
            "Microphones on"
        };
        let state = if warnings.is_empty() {
            switch_state.to_owned()
        } else {
            format!("{switch_state}. {}", warnings.join(". "))
        };
        let name = crate::name();
        let live = !off || !warnings.is_empty();
        let image = icon::waveform(!live, live, corner);
        image.setAccessibilityDescription(Some(&NSString::from_str(&format!("{name}: {state}"))));
        button.setImage(Some(&image));
        button.setToolTip(Some(&NSString::from_str(&format!(
            "{state}\n{}",
            self.message.borrow()
        ))));
    }

    pub fn show_profiles(&self, app: &App, title: &str, saved: bool, rows: &[Row]) {
        let menu = &self.profiles;
        menu.removeAllItems();
        let add = |title: &str, action, checked: bool| {
            let item = unsafe {
                menu.addItemWithTitle_action_keyEquivalent(
                    &NSString::from_str(title),
                    action,
                    ns_string!(""),
                )
            };
            unsafe { item.setTarget(Some(app)) };
            item.setState(checked.into());
            item
        };
        if !saved {
            add(title, None, true);
            menu.addItem(&NSMenuItem::separatorItem(self.toggle.mtm()));
        }
        for row in rows {
            let id = match row.kind {
                Kind::Named(id) => id,
                Kind::Default => DEFAULT_PROFILE,
                Kind::Now | Kind::Earlier => continue,
            };
            let current = saved && row.title == title;
            let item = add(&row.title, Some(sel!(profile:)), current);
            item.setTag(id as isize);
        }
    }

    pub fn show_update(&self, version: Option<&str>) {
        if let Some(version) = version {
            let title = format!("Download Mic Lift {version}…");
            self.update.setTitle(&NSString::from_str(&title));
            self.update
                .setAttributedTitle(Some(&with_new_version_badge(&title)));
        }
        self.update.setHidden(version.is_none());
    }

    pub fn refresh_preferences(&self) {
        let status = unsafe { SMAppService::mainAppService().status() };
        self.login.setState((status == Status::Enabled).into());
        self.login.setTitle(if status == Status::RequiresApproval {
            ns_string!("Approve Open at Login…")
        } else {
            ns_string!("Open at Login")
        });
    }

    pub fn toggle_login(&self) {
        // Use the system's registration as the source of truth. It can change
        // independently of this process in System Settings.
        let service = unsafe { SMAppService::mainAppService() };
        let result = unsafe {
            match service.status() {
                Status::RequiresApproval => {
                    SMAppService::openSystemSettingsLoginItems();
                    return;
                }
                Status::Enabled => service.unregisterAndReturnError(),
                _ => service.registerAndReturnError(),
            }
        };
        if unsafe { service.status() } == Status::RequiresApproval {
            unsafe { SMAppService::openSystemSettingsLoginItems() };
        } else if let Err(error) = result {
            NSAlert::alertWithError(&error, self.login.mtm()).runModal();
        }
        self.refresh_preferences();
    }
}
