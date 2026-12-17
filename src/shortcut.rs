use objc2_app_kit::{NSEvent, NSEventModifierFlags};
use objc2_foundation::{NSString, NSUserDefaults, ns_string};
use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::ptr;

#[repr(C)]
struct EventTypeSpec {
    class: u32,
    kind: u32,
}

#[repr(C)]
struct EventHotKeyId {
    signature: u32,
    id: u32,
}

type Handler = extern "C" fn(*mut c_void, *mut c_void, *mut c_void) -> i32;

#[link(name = "Carbon", kind = "framework")]
unsafe extern "C" {
    fn GetApplicationEventTarget() -> *mut c_void;
    fn InstallEventHandler(
        target: *mut c_void,
        handler: Handler,
        count: usize,
        types: *const EventTypeSpec,
        data: *mut c_void,
        installed: *mut *mut c_void,
    ) -> i32;
    fn RegisterEventHotKey(
        code: u32,
        modifiers: u32,
        id: EventHotKeyId,
        target: *mut c_void,
        options: u32,
        registered: *mut *mut c_void,
    ) -> i32;
    fn UnregisterEventHotKey(registered: *mut c_void) -> i32;
}

const KEYBOARD_EVENTS: u32 = u32::from_be_bytes(*b"keyb");
const HOT_KEY_PRESSED: u32 = 5;
const SIGNATURE: u32 = u32::from_be_bytes(*b"MLft");
const ESCAPE: u16 = 53;
const DELETE: [u16; 2] = [51, 117];

thread_local! {
    static PRESSED: RefCell<Option<Box<dyn Fn()>>> = RefCell::new(None);
    static REGISTERED: Cell<*mut c_void> = const { Cell::new(ptr::null_mut()) };
}

extern "C" fn pressed(_: *mut c_void, _: *mut c_void, _: *mut c_void) -> i32 {
    PRESSED.with_borrow(|action| action.as_ref().map(|action| action()));
    0
}

pub fn on_press(action: impl Fn() + 'static) {
    PRESSED.replace(Some(Box::new(action)));
    let spec = EventTypeSpec {
        class: KEYBOARD_EVENTS,
        kind: HOT_KEY_PRESSED,
    };
    unsafe {
        InstallEventHandler(
            GetApplicationEventTarget(),
            pressed,
            1,
            &spec,
            ptr::null_mut(),
            ptr::null_mut(),
        );
    }
}

pub enum Typed {
    Cancel,
    Clear,
    Shortcut(Shortcut),
    Incomplete,
}

#[derive(Clone)]
pub struct Shortcut {
    code: u16,
    flags: NSEventModifierFlags,
    pub title: String,
}

fn key_name(code: u16) -> Option<&'static str> {
    Some(match code {
        49 => "Space",
        36 => "↩",
        48 => "⇥",
        123 => "←",
        124 => "→",
        125 => "↓",
        126 => "↑",
        122 => "F1",
        120 => "F2",
        99 => "F3",
        118 => "F4",
        96 => "F5",
        97 => "F6",
        98 => "F7",
        100 => "F8",
        101 => "F9",
        109 => "F10",
        103 => "F11",
        111 => "F12",
        105 => "F13",
        107 => "F14",
        113 => "F15",
        _ => return None,
    })
}

fn is_function_key(code: u16) -> bool {
    key_name(code).is_some_and(|name| name.starts_with('F'))
}

const MODIFIERS: [(NSEventModifierFlags, &str, u32); 4] = [
    (NSEventModifierFlags::Control, "⌃", 0x1000),
    (NSEventModifierFlags::Option, "⌥", 0x800),
    (NSEventModifierFlags::Shift, "⇧", 0x200),
    (NSEventModifierFlags::Command, "⌘", 0x100),
];

impl Shortcut {
    pub fn typed(event: &NSEvent) -> Typed {
        let code = event.keyCode();
        let flags = event.modifierFlags()
            & (NSEventModifierFlags::Control
                | NSEventModifierFlags::Option
                | NSEventModifierFlags::Shift
                | NSEventModifierFlags::Command);
        if code == ESCAPE {
            return Typed::Cancel;
        }
        if DELETE.contains(&code) && flags.is_empty() {
            return Typed::Clear;
        }
        let chorded = flags.intersects(
            NSEventModifierFlags::Control
                | NSEventModifierFlags::Option
                | NSEventModifierFlags::Command,
        );
        if !chorded && !is_function_key(code) {
            return Typed::Incomplete;
        }
        let key = key_name(code).map(str::to_owned).or_else(|| {
            event
                .charactersIgnoringModifiers()
                .map(|text| text.to_string().to_uppercase())
                .filter(|text| !text.trim().is_empty())
        });
        let Some(key) = key else {
            return Typed::Incomplete;
        };
        let symbols: String = MODIFIERS
            .iter()
            .filter(|(flag, ..)| flags.contains(*flag))
            .map(|(_, symbol, _)| *symbol)
            .collect();
        Typed::Shortcut(Self {
            code,
            flags,
            title: symbols + &key,
        })
    }

    pub fn saved() -> Option<Self> {
        let defaults = NSUserDefaults::standardUserDefaults();
        let title = defaults.stringForKey(ns_string!("ShortcutTitle"))?.to_string();
        Some(Self {
            code: defaults.integerForKey(ns_string!("ShortcutKeyCode")) as u16,
            flags: NSEventModifierFlags(
                defaults.integerForKey(ns_string!("ShortcutModifiers")) as usize,
            ),
            title,
        })
    }

    pub fn save(shortcut: Option<&Self>) {
        let defaults = NSUserDefaults::standardUserDefaults();
        match shortcut {
            Some(shortcut) => {
                defaults.setInteger_forKey(shortcut.code as isize, ns_string!("ShortcutKeyCode"));
                defaults.setInteger_forKey(
                    shortcut.flags.0 as isize,
                    ns_string!("ShortcutModifiers"),
                );
                unsafe {
                    defaults.setObject_forKey(
                        Some(&NSString::from_str(&shortcut.title)),
                        ns_string!("ShortcutTitle"),
                    )
                };
            }
            None => {
                for key in [
                    ns_string!("ShortcutKeyCode"),
                    ns_string!("ShortcutModifiers"),
                    ns_string!("ShortcutTitle"),
                ] {
                    defaults.removeObjectForKey(key);
                }
            }
        }
    }

    fn carbon_modifiers(&self) -> u32 {
        MODIFIERS
            .iter()
            .filter(|(flag, ..)| self.flags.contains(*flag))
            .map(|(.., carbon)| carbon)
            .sum()
    }
}

pub fn unregister() {
    let registered = REGISTERED.replace(ptr::null_mut());
    if !registered.is_null() {
        unsafe { UnregisterEventHotKey(registered) };
    }
}

pub fn register(shortcut: Option<&Shortcut>) -> Result<(), i32> {
    unregister();
    let Some(shortcut) = shortcut else {
        return Ok(());
    };
    let mut registered = ptr::null_mut();
    let id = EventHotKeyId {
        signature: SIGNATURE,
        id: 1,
    };
    let status = unsafe {
        RegisterEventHotKey(
            shortcut.code.into(),
            shortcut.carbon_modifiers(),
            id,
            GetApplicationEventTarget(),
            0,
            &mut registered,
        )
    };
    REGISTERED.set(registered);
    if status == 0 { Ok(()) } else { Err(status) }
}
