use crate::App;
use objc2::{
    MainThreadOnly,
    rc::Retained,
    runtime::{ProtocolObject, Sel},
    sel,
};
use objc2_app_kit::*;
use objc2_foundation::{NSString, ns_string};
use objc2_service_management::{SMAppService, SMAppServiceStatus as Status};

pub struct Tray {
    item: Retained<NSStatusItem>,
    status: Retained<NSMenuItem>,
    toggle: Retained<NSMenuItem>,
    pub sources: Retained<NSMenu>,
    pub microphones: Retained<NSMenu>,
    login: Retained<NSMenuItem>,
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
        let add = |title: &str, action: Option<Sel>, symbol: &NSString| unsafe {
            let item = menu.addItemWithTitle_action_keyEquivalent(
                &NSString::from_str(title),
                action,
                ns_string!(""),
            );
            item.setTarget(Some(app));
            item.setImage(
                NSImage::imageWithSystemSymbolName_accessibilityDescription(symbol, None)
                    .as_deref(),
            );
            item
        };
        let status = add(&name, None, ns_string!("waveform"));
        status.setEnabled(false);
        menu.addItem(&NSMenuItem::separatorItem(mtm));
        let toggle = add("Start Audio", Some(sel!(toggle:)), ns_string!("play.fill"));
        add(
            &format!("Show {name}"),
            Some(sel!(show:)),
            ns_string!("slider.horizontal.3"),
        );
        let sources = NSMenu::new(mtm);
        add("Source Microphone", None, ns_string!("waveform.and.mic")).setSubmenu(Some(&sources));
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
            toggle,
            sources,
            microphones,
            login,
        }
    }

    pub fn update(&self, message: &NSString, live: bool, pending: bool) {
        self.status.setTitle(message);
        self.toggle.setTitle(if live {
            ns_string!("Stop Audio")
        } else {
            ns_string!("Start Audio")
        });
        self.toggle.setEnabled(!pending);
        let action = if live {
            ns_string!("stop.fill")
        } else {
            ns_string!("play.fill")
        };
        self.toggle.setImage(
            NSImage::imageWithSystemSymbolName_accessibilityDescription(action, None).as_deref(),
        );
        if let Some(button) = self.item.button(self.toggle.mtm()) {
            let name = NSString::from_str(&crate::name());
            let image = if live {
                crate::wave_icon()
            } else {
                NSImage::imageWithSystemSymbolName_accessibilityDescription(
                    ns_string!("mic.slash"),
                    Some(&name),
                )
            };
            if let Some(icon) = image {
                icon.setTemplate(true);
                icon.setAccessibilityDescription(Some(&name));
                button.setImage(Some(&icon));
            } else {
                button.setTitle(&name);
            }
            button.setToolTip(Some(message));
        }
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
