//! Native macOS AppKit `NSMenu` and `NSStatusItem` bridge for [`MenuItem`] and [`TrayConfig`].
//!
//! Uses `objc` directly (already in `Cargo.lock`) with zero extra AppKit wrapper crates.
//! Must be called on the main thread after `NSApplication` initialization.

use crate::menu::{MenuItem, TrayConfig};
use objc::runtime::{Class, Object, BOOL, NO, YES};
use objc::{msg_send, sel, sel_impl};
use std::ffi::CString;

const NS_CONTROL_STATE_ON: isize = 1;
const NS_CONTROL_STATE_OFF: isize = 0;
const NS_VARIABLE_STATUS_ITEM_LENGTH: f64 = -1.0;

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
                if let Some(menu) = build_ns_menu(config.tooltip.as_deref().unwrap_or(&config.id), &config.menu) {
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
                label,
                accelerator,
                enabled,
                ..
            } => {
                if let Some(item) = make_ns_item(item_cls, label, accelerator.as_deref()) {
                    let flag: BOOL = if *enabled { YES } else { NO };
                    let _: () = msg_send![item, setEnabled: flag];
                    let _: () = msg_send![menu, addItem: item];
                    let _: () = msg_send![item, release];
                }
            }
            MenuItem::Check {
                label,
                checked,
                enabled,
                ..
            } => {
                if let Some(item) = make_ns_item(item_cls, label, None) {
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
                if let Some(parent) = make_ns_item(item_cls, label, None) {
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
) -> Option<*mut Object> {
    let alloc: *mut Object = msg_send![item_cls, alloc];
    let title_ns = ns_string(label)?;
    let key = accelerator
        .map(key_equivalent_from_accelerator)
        .unwrap_or_default();
    let key_ns = ns_string(&key)?;
    let item: *mut Object = msg_send![
        alloc,
        initWithTitle: title_ns
        action: sel!(noop:)
        keyEquivalent: key_ns
    ];
    (!item.is_null()).then_some(item)
}

fn key_equivalent_from_accelerator(accel: &str) -> String {
    accel
        .rsplit('+')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase()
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
    fn key_equivalent_extracts_final_lowercase_key() {
        assert_eq!(key_equivalent_from_accelerator("CmdOrCtrl+S"), "s");
        assert_eq!(key_equivalent_from_accelerator("Cmd+Shift+R"), "r");
        assert_eq!(key_equivalent_from_accelerator("q"), "q");
    }
}
