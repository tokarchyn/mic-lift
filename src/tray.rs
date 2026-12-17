use crate::{App, icon};
use objc2::{
    MainThreadOnly,
    rc::Retained,
    runtime::{ProtocolObject, Sel},
    sel,
};
use objc2_app_kit::*;
use objc2_foundation::{NSString, ns_string};
use objc2_service_management::{SMAppService, SMAppServiceStatus as Status};
use std::cell::{Cell, RefCell};

pub struct Tray {
    item: Retained<NSStatusItem>,
    status: Retained<NSMenuItem>,
    switch: Retained<NSMenuItem>,
    caveat: Retained<NSMenuItem>,
    toggle: Retained<NSMenuItem>,
    source: Retained<NSMenuItem>,
    pub sources: Retained<NSMenu>,
    pub microphones: Retained<NSMenu>,
    pub ignored: Retained<NSMenu>,
    login: Retained<NSMenuItem>,
    message: RefCell<String>,
    live: Cell<bool>,
    off: Cell<bool>,
    still_on: RefCell<Option<String>>,
}

fn symbol(name: &NSString) -> Option<Retained<NSImage>> {
    NSImage::imageWithSystemSymbolName_accessibilityDescription(name, None)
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
        let status = add(&name, None, ns_string!("waveform"));
        status.setEnabled(false);
        menu.addItem(&NSMenuItem::separatorItem(mtm));
        let switch = add(
            "Mute All Microphones",
            Some(sel!(switchMicrophone:)),
            ns_string!("waveform.slash"),
        );
        let caveat = add("", None, ns_string!("exclamationmark.triangle"));
        caveat.setEnabled(false);
        caveat.setHidden(true);
        let ignored = NSMenu::new(mtm);
        add("Ignored Microphones", None, ns_string!("eye.slash")).setSubmenu(Some(&ignored));
        menu.addItem(&NSMenuItem::separatorItem(mtm));
        let toggle = add("Enhancement", Some(sel!(toggle:)), ns_string!("sparkle"));
        let sources = NSMenu::new(mtm);
        let source = add("Source Microphone", None, ns_string!("waveform.and.mic"));
        source.setSubmenu(Some(&sources));
        menu.addItem(&NSMenuItem::separatorItem(mtm));
        let microphones = NSMenu::new(mtm);
        add("Mac Microphone", None, ns_string!("mic")).setSubmenu(Some(&microphones));
        menu.addItem(&NSMenuItem::separatorItem(mtm));
        let login = add("Open at Login", Some(sel!(login:)), ns_string!("power"));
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
            switch,
            caveat,
            toggle,
            source,
            sources,
            microphones,
            ignored,
            login,
            message: RefCell::default(),
            live: Cell::new(false),
            off: Cell::new(false),
            still_on: RefCell::default(),
        }
    }

    pub fn update(&self, message: &NSString, live: bool, on: bool, pending: bool) {
        self.status.setTitle(message);
        self.toggle.setState(on.into());
        self.toggle.setEnabled(!pending);
        self.source.setHidden(!on);
        self.message.replace(message.to_string());
        self.live.set(live);
        self.draw();
    }

    pub fn show_switch(&self, off: bool, caveat: Option<String>) {
        self.caveat.setHidden(caveat.is_none());
        if let Some(caveat) = &caveat {
            self.caveat.setTitle(&NSString::from_str(caveat));
        }
        self.still_on.replace(caveat);
        self.off.set(off);
        self.switch.setState(off.into());
        self.draw();
    }

    fn draw(&self) {
        let Some(button) = self.item.button(self.toggle.mtm()) else {
            return;
        };
        let off = self.off.get();
        let still_on = self.still_on.borrow();
        let corner = if still_on.is_some() {
            Some(ns_string!("exclamationmark"))
        } else if self.live.get() {
            Some(ns_string!("sparkle"))
        } else {
            None
        };
        let state = match still_on.as_deref() {
            Some(still_on) => format!("Microphones muted. {still_on}"),
            None if off => "Microphones muted".into(),
            None => "Microphones on".into(),
        };
        let name = crate::name();
        let live = !off || still_on.is_some();
        let image = icon::waveform(!live, live, corner);
        image.setAccessibilityDescription(Some(&NSString::from_str(&format!("{name}: {state}"))));
        button.setImage(Some(&image));
        button.setToolTip(Some(&NSString::from_str(&format!(
            "{state}\n{}",
            self.message.borrow()
        ))));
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
