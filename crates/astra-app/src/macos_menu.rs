//! Native macOS AppKit `NSMenu` and `NSStatusItem` bridge for [`MenuItem`] and [`TrayConfig`].
//!
//! Uses `objc` directly (already in `Cargo.lock`) with zero extra AppKit wrapper crates.
//! Must be called on the main thread after `NSApplication` initialization.

use crate::menu::{MenuItem, TrayConfig};
use objc::declare::ClassDecl;
use objc::runtime::{Class, Object, Sel, BOOL, NO, YES};
use objc::{msg_send, sel, sel_impl};
use std::ffi::{CStr, CString};
use std::sync::{Mutex, Once};

const NS_CONTROL_STATE_ON: isize = 1;
const NS_CONTROL_STATE_OFF: isize = 0;
const NS_VARIABLE_STATUS_ITEM_LENGTH: f64 = -1.0;

/// AppKit `NSEventModifierFlags` bitmasks for `NSMenuItem::setKeyEquivalentModifierMask:`.
const NS_EVENT_MODIFIER_FLAG_SHIFT: usize = 1 << 17;
const NS_EVENT_MODIFIER_FLAG_CONTROL: usize = 1 << 18;
const NS_EVENT_MODIFIER_FLAG_OPTION: usize = 1 << 19;
const NS_EVENT_MODIFIER_FLAG_COMMAND: usize = 1 << 20;

type MenuCallback = Box<dyn FnMut(&str) + Send>;

static MENU_HANDLER: Mutex<Option<MenuCallback>> = Mutex::new(None);
static TARGET_INIT: Once = Once::new();
static mut TARGET_INSTANCE: *mut Object = std::ptr::null_mut();

/// Registers the Rust closure invoked when any native `NSMenuItem` created by this module is clicked.
pub fn set_menu_action_handler(handler: impl FnMut(&str) + Send + 'static) {
    if let Ok(mut guard) = MENU_HANDLER.lock() {
        *guard = Some(Box::new(handler));
    }
}

/// Clears any registered native menu action handler.
pub fn clear_menu_action_handler() {
    if let Ok(mut guard) = MENU_HANDLER.lock() {
        *guard = None;
    }
}

fn dispatch_menu_action(id: &str) {
    if let Ok(mut guard) = MENU_HANDLER.lock() {
        if let Some(ref mut cb) = *guard {
            cb(id);
        }
    }
}

extern "C" fn on_menu_item(_this: &Object, _cmd: Sel, sender: *mut Object) {
    if sender.is_null() {
        return;
    }
    unsafe {
        let rep: *mut Object = msg_send![sender, representedObject];
        if rep.is_null() {
            return;
        }
        let utf8: *const std::os::raw::c_char = msg_send![rep, UTF8String];
        if utf8.is_null() {
            return;
        }
        if let Ok(id) = CStr::from_ptr(utf8).to_str() {
            dispatch_menu_action(id);
        }
    }
}

unsafe fn menu_target_singleton() -> Option<*mut Object> {
    TARGET_INIT.call_once(|| {
        let Some(superclass) = Class::get("NSObject") else {
            return;
        };
        let cls = if let Some(existing) = Class::get("AstraMenuTarget") {
            existing
        } else {
            let Some(mut decl) = ClassDecl::new("AstraMenuTarget", superclass) else {
                return;
            };
            decl.add_method(
                sel!(astraMenuAction:),
                on_menu_item as extern "C" fn(&Object, Sel, *mut Object),
            );
            decl.register()
        };
        let obj: *mut Object = msg_send![cls, new];
        TARGET_INSTANCE = obj;
    });
    (!TARGET_INSTANCE.is_null()).then_some(TARGET_INSTANCE)
}

/// Live handle to a native macOS menu-bar status item (`NSStatusItem`).
///
/// Automatically removes the item from `[NSStatusBar systemStatusBar]` on drop.
pub struct MacOsTray {
    item: *mut Object,
}

impl MacOsTray {
    /// Installs a native `NSStatusItem` in the system menu bar using `config`.
    ///
    /// Returns `None` if AppKit classes (`NSStatusBar`, `NSMenu`) are unavailable.
    #[must_use]
    pub fn install(config: &TrayConfig) -> Option<Self> {
        unsafe {
            let status_bar_cls = Class::get("NSStatusBar")?;
            let status_bar: *mut Object = msg_send![status_bar_cls, systemStatusBar];
            if status_bar.is_null() {
                return None;
            }
            let item: *mut Object =
                msg_send![status_bar, statusItemWithLength: NS_VARIABLE_STATUS_ITEM_LENGTH];
            if item.is_null() {
                return None;
            }
            let _: *mut Object = msg_send![item, retain];

            let button: *mut Object = msg_send![item, button];
            if !button.is_null() {
                let label = config.tooltip.as_deref().unwrap_or(&config.id);
                if let Some(title) = ns_string(label) {
                    let _: () = msg_send![button, setTitle: title];
                }
                if let Some(tip) = config.tooltip.as_deref().and_then(|s| ns_string(s)) {
                    let _: () = msg_send![button, setToolTip: tip];
                }
            }

            if !config.menu.is_empty() {
                if let Some(menu) = build_ns_menu(
                    config.tooltip.as_deref().unwrap_or(&config.id),
                    &config.menu,
                ) {
                    let _: () = msg_send![item, setMenu: menu];
                }
            }

            Some(Self { item })
        }
    }
}

impl Drop for MacOsTray {
    fn drop(&mut self) {
        if self.item.is_null() {
            return;
        }
        unsafe {
            if let Some(status_bar_cls) = Class::get("NSStatusBar") {
                let status_bar: *mut Object = msg_send![status_bar_cls, systemStatusBar];
                if !status_bar.is_null() {
                    let _: () = msg_send![status_bar, removeStatusItem: self.item];
                }
            }
            let _: () = msg_send![self.item, release];
        }
    }
}

/// Builds a native AppKit `NSMenu` recursively from Astra [`MenuItem`] definitions.
///
/// # Safety
/// Must be called on the main thread when AppKit is available.
#[must_use]
pub unsafe fn build_ns_menu(title: &str, items: &[MenuItem]) -> Option<*mut Object> {
    let menu_cls = Class::get("NSMenu")?;
    let item_cls = Class::get("NSMenuItem")?;
    let menu_alloc: *mut Object = msg_send![menu_cls, alloc];
    let title_ns = ns_string(title)?;
    let menu: *mut Object = msg_send![menu_alloc, initWithTitle: title_ns];
    if menu.is_null() {
        return None;
    }

    for entry in items {
        match entry {
            MenuItem::Separator => {
                let sep: *mut Object = msg_send![item_cls, separatorItem];
                if !sep.is_null() {
                    let _: () = msg_send![menu, addItem: sep];
                }
            }
            MenuItem::Action {
                id,
                label,
                accelerator,
                enabled,
            } => {
                if let Some(item) = make_ns_item(item_cls, label, accelerator.as_deref(), Some(id))
                {
                    let flag: BOOL = if *enabled { YES } else { NO };
                    let _: () = msg_send![item, setEnabled: flag];
                    let _: () = msg_send![menu, addItem: item];
                    let _: () = msg_send![item, release];
                }
            }
            MenuItem::Check {
                id,
                label,
                checked,
                enabled,
            } => {
                if let Some(item) = make_ns_item(item_cls, label, None, Some(id)) {
                    let state = if *checked {
                        NS_CONTROL_STATE_ON
                    } else {
                        NS_CONTROL_STATE_OFF
                    };
                    let flag: BOOL = if *enabled { YES } else { NO };
                    let _: () = msg_send![item, setState: state];
                    let _: () = msg_send![item, setEnabled: flag];
                    let _: () = msg_send![menu, addItem: item];
                    let _: () = msg_send![item, release];
                }
            }
            MenuItem::Submenu { label, items } => {
                if let Some(parent) = make_ns_item(item_cls, label, None, None) {
                    if let Some(sub) = build_ns_menu(label, items) {
                        let _: () = msg_send![parent, setSubmenu: sub];
                        let _: () = msg_send![sub, release];
                    }
                    let _: () = msg_send![menu, addItem: parent];
                    let _: () = msg_send![parent, release];
                }
            }
        }
    }

    Some(menu)
}

/// Replaces `[NSApp mainMenu]` with a menu bar built from `items`.
///
/// # Safety
/// Must be called on the main thread after `NSApplication` is running.
pub unsafe fn install_macos_menu_bar(title: &str, items: &[MenuItem]) -> bool {
    let Some(app_cls) = Class::get("NSApplication") else {
        return false;
    };
    let app: *mut Object = msg_send![app_cls, sharedApplication];
    if app.is_null() {
        return false;
    }
    let Some(menu) = build_ns_menu(title, items) else {
        return false;
    };
    let _: () = msg_send![app, setMainMenu: menu];
    let _: () = msg_send![menu, release];
    true
}

unsafe fn make_ns_item(
    item_cls: &Class,
    label: &str,
    accelerator: Option<&str>,
    action_id: Option<&str>,
) -> Option<*mut Object> {
    let alloc: *mut Object = msg_send![item_cls, alloc];
    let title_ns = ns_string(label)?;
    let (key, modifier_mask) = accelerator
        .map(parse_accelerator)
        .unwrap_or_else(|| (String::new(), 0));
    let key_ns = ns_string(&key)?;
    let item: *mut Object = msg_send![
        alloc,
        initWithTitle: title_ns
        action: sel!(astraMenuAction:)
        keyEquivalent: key_ns
    ];
    if item.is_null() {
        return None;
    }
    if !key.is_empty() {
        let _: () = msg_send![item, setKeyEquivalentModifierMask: modifier_mask];
    }
    if let Some(id) = action_id {
        if let Some(target) = menu_target_singleton() {
            let _: () = msg_send![item, setTarget: target];
        }
        if let Some(id_ns) = ns_string(id) {
            let _: () = msg_send![item, setRepresentedObject: id_ns];
        }
    }
    Some(item)
}

/// Parses an accelerator string (e.g. `"Cmd+Shift+P"`, `"Ctrl+Alt+R"`, `"CmdOrCtrl+S"`) into
/// `(key_equivalent, NSEventModifierFlags)`.
#[must_use]
pub fn parse_accelerator(accel: &str) -> (String, usize) {
    let mut mask = 0usize;
    let mut parts: Vec<&str> = accel.split('+').map(str::trim).filter(|s| !s.is_empty()).collect();
    let Some(last) = parts.pop() else {
        return (String::new(), 0);
    };
    for modifier in parts {
        match modifier.to_ascii_lowercase().as_str() {
            "cmd" | "command" | "meta" | "super" | "cmdorctrl" | "primary" => {
                mask |= NS_EVENT_MODIFIER_FLAG_COMMAND;
            }
            "shift" => mask |= NS_EVENT_MODIFIER_FLAG_SHIFT,
            "ctrl" | "control" => mask |= NS_EVENT_MODIFIER_FLAG_CONTROL,
            "alt" | "opt" | "option" => mask |= NS_EVENT_MODIFIER_FLAG_OPTION,
            _ => {}
        }
    }
    let key = match last.to_ascii_lowercase().as_str() {
        "enter" | "return" => "\r".to_string(),
        "tab" => "\t".to_string(),
        "esc" | "escape" => "\u{1b}".to_string(),
        "space" => " ".to_string(),
        "backspace" | "delete" => "\u{08}".to_string(),
        other => other.to_string(),
    };
    (key, mask)
}

unsafe fn ns_string(s: &str) -> Option<*mut Object> {
    let cls = Class::get("NSString")?;
    let c = CString::new(s).ok()?;
    let ns: *mut Object = msg_send![cls, stringWithUTF8String: c.as_ptr()];
    (!ns.is_null()).then_some(ns)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accelerator_parser_extracts_key_and_modifier_masks() {
        assert_eq!(
            parse_accelerator("CmdOrCtrl+S"),
            ("s".into(), NS_EVENT_MODIFIER_FLAG_COMMAND)
        );
        assert_eq!(
            parse_accelerator("Cmd+Shift+P"),
            (
                "p".into(),
                NS_EVENT_MODIFIER_FLAG_COMMAND | NS_EVENT_MODIFIER_FLAG_SHIFT
            )
        );
        assert_eq!(
            parse_accelerator("Ctrl+Opt+Shift+R"),
            (
                "r".into(),
                NS_EVENT_MODIFIER_FLAG_CONTROL
                    | NS_EVENT_MODIFIER_FLAG_OPTION
                    | NS_EVENT_MODIFIER_FLAG_SHIFT
            )
        );
        assert_eq!(parse_accelerator("q"), ("q".into(), 0));
    }

    #[test]
    fn menu_action_handler_dispatches_and_clears() {
        let log = std::sync::Arc::new(Mutex::new(Vec::<String>::new()));
        let log_cb = std::sync::Arc::clone(&log);
        set_menu_action_handler(move |id| {
            log_cb.lock().expect("lock").push(id.to_string());
        });
        dispatch_menu_action("file.save");
        dispatch_menu_action("view.toggle_sidebar");
        clear_menu_action_handler();
        dispatch_menu_action("ignored.after.clear");
        let got = log.lock().expect("lock").clone();
        assert_eq!(got, vec!["file.save", "view.toggle_sidebar"]);
    }

    #[test]
    fn objc_target_class_registers_and_responds_to_selector() {
        unsafe {
            let target = menu_target_singleton().expect("register AstraMenuTarget");
            let responds: BOOL = msg_send![target, respondsToSelector: sel!(astraMenuAction:)];
            assert_eq!(responds, YES);
        }
    }
}
