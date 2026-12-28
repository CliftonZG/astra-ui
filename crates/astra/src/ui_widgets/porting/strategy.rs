//! Open/Closed **Platform Strategy** (`PlatformStrategy`) for porting macOS, iOS,
//! Android, and Windows system apps to Astra UI without branching on OS checks.
//!
//! Implement [`PlatformStrategy`] for any new OS, form factor, or custom shell
//! (e.g. Linux/GTK, embedded HMI, or a custom mobile OS) without modifying Astra.

use crate::ui_widgets::classics::responder_chain::Command;
use astra_style_layout::{Color, ThemeMode, ThemeTokens};

/// High-level platform family identifier (open to custom platforms via `Custom`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PlatformFamily {
    MacOs,
    IOs,
    Android,
    Windows,
    Custom(&'static str),
}

/// Platform convention for modal dialog button ordering.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DialogButtonOrder {
    /// Cancel/Secondary on the left, Primary/Confirm on the right (macOS, iOS, Android).
    PrimaryRight,
    /// Primary/Confirm on the left, Cancel/Secondary on the right (Windows WinUI).
    PrimaryLeft,
}

/// Platform convention for top-level app navigation chrome.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavChromeStyle {
    /// Translucent left sidebar + top unified toolbar (macOS AppKit/SwiftUI).
    SidebarToolbar,
    /// Bottom tab bar + large navigation title + swipe-back (iOS UIKit/SwiftUI).
    BottomTabsLargeTitle,
    /// Material 3 navigation bar / rail + top app bar + FAB (Android Compose).
    MaterialRailAndFab,
    /// WinUI 3 collapsible NavigationView pane + CommandBar (Windows Fluent).
    FluentNavView,
}

/// Platform ergonomic metrics: touch targets, spacing, corner radii, and chrome sizes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlatformMetrics {
    pub min_hit_target: f32,
    pub spacing_unit: f32,
    pub control_radius: f32,
    pub card_radius: f32,
    pub sidebar_width: f32,
    pub toolbar_height: f32,
    pub body_font_size: f32,
    pub title_font_size: f32,
    pub dialog_order: DialogButtonOrder,
    pub nav_chrome: NavChromeStyle,
}

/// Platform-native keyboard shortcut hint bound to a semantic [`Command`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShortcutBinding {
    pub command: Command,
    pub hint: &'static str,
}

/// Strategy-supplied mapping from semantic [`Command`]s to platform-native shortcuts.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PlatformKeymap {
    pub bindings: Vec<ShortcutBinding>,
}

impl PlatformKeymap {
    #[must_use]
    pub fn hint_for(&self, cmd: &Command) -> Option<&'static str> {
        self.bindings
            .iter()
            .find(|b| &b.command == cmd)
            .map(|b| b.hint)
    }
}

/// Open/Closed strategy encapsulating an operating system's design language,
/// ergonomic metrics, navigation conventions, and semantic shortcut hints.
pub trait PlatformStrategy {
    fn id(&self) -> &'static str;
    fn family(&self) -> PlatformFamily;
    fn metrics(&self) -> PlatformMetrics;
    fn theme(&self, dark: bool) -> ThemeTokens;
    fn keymap(&self) -> PlatformKeymap;
}

/// macOS (AppKit / SwiftUI) system app strategy.
#[derive(Debug, Clone, Copy, Default)]
pub struct MacOsStrategy;

impl PlatformStrategy for MacOsStrategy {
    fn id(&self) -> &'static str {
        "macos"
    }

    fn family(&self) -> PlatformFamily {
        PlatformFamily::MacOs
    }

    fn metrics(&self) -> PlatformMetrics {
        PlatformMetrics {
            min_hit_target: 28.0,
            spacing_unit: 8.0,
            control_radius: 6.0,
            card_radius: 10.0,
            sidebar_width: 220.0,
            toolbar_height: 38.0,
            body_font_size: 13.0,
            title_font_size: 17.0,
            dialog_order: DialogButtonOrder::PrimaryRight,
            nav_chrome: NavChromeStyle::SidebarToolbar,
        }
    }

    fn theme(&self, dark: bool) -> ThemeTokens {
        let accent = Color::from_rgb8([10, 132, 255]);
        ThemeTokens::from_seed(accent, if dark { ThemeMode::Dark } else { ThemeMode::Light })
            .with_button_radius(6.0)
            .with_font_size(13.0)
    }

    fn keymap(&self) -> PlatformKeymap {
        PlatformKeymap {
            bindings: vec![
                ShortcutBinding { command: Command::Undo, hint: "Cmd+Z" },
                ShortcutBinding { command: Command::Redo, hint: "Cmd+Shift+Z" },
                ShortcutBinding { command: Command::Copy, hint: "Cmd+C" },
                ShortcutBinding { command: Command::Paste, hint: "Cmd+V" },
                ShortcutBinding { command: Command::Save, hint: "Cmd+S" },
                ShortcutBinding { command: Command::ZoomIn, hint: "Cmd++" },
                ShortcutBinding { command: Command::ZoomOut, hint: "Cmd+-" },
                ShortcutBinding { command: Command::Custom("settings".into()), hint: "Cmd+," },
            ],
        }
    }
}

/// iOS / iPadOS (UIKit / SwiftUI) system app strategy.
#[derive(Debug, Clone, Copy, Default)]
pub struct IOsStrategy;

impl PlatformStrategy for IOsStrategy {
    fn id(&self) -> &'static str {
        "ios"
    }

    fn family(&self) -> PlatformFamily {
        PlatformFamily::IOs
    }

    fn metrics(&self) -> PlatformMetrics {
        PlatformMetrics {
            min_hit_target: 44.0,
            spacing_unit: 12.0,
            control_radius: 10.0,
            card_radius: 14.0,
            sidebar_width: 300.0,
            toolbar_height: 44.0,
            body_font_size: 17.0,
            title_font_size: 28.0,
            dialog_order: DialogButtonOrder::PrimaryRight,
            nav_chrome: NavChromeStyle::BottomTabsLargeTitle,
        }
    }

    fn theme(&self, dark: bool) -> ThemeTokens {
        let accent = Color::from_rgb8([0, 122, 255]);
        ThemeTokens::from_seed(accent, if dark { ThemeMode::Dark } else { ThemeMode::Light })
            .with_button_radius(10.0)
            .with_font_size(17.0)
    }

    fn keymap(&self) -> PlatformKeymap {
        MacOsStrategy.keymap()
    }
}

/// Android (Material 3 / Jetpack Compose) system app strategy.
#[derive(Debug, Clone, Copy, Default)]
pub struct AndroidStrategy;

impl PlatformStrategy for AndroidStrategy {
    fn id(&self) -> &'static str {
        "android"
    }

    fn family(&self) -> PlatformFamily {
        PlatformFamily::Android
    }

    fn metrics(&self) -> PlatformMetrics {
        PlatformMetrics {
            min_hit_target: 48.0,
            spacing_unit: 12.0,
            control_radius: 20.0,
            card_radius: 16.0,
            sidebar_width: 280.0,
            toolbar_height: 56.0,
            body_font_size: 15.0,
            title_font_size: 22.0,
            dialog_order: DialogButtonOrder::PrimaryRight,
            nav_chrome: NavChromeStyle::MaterialRailAndFab,
        }
    }

    fn theme(&self, dark: bool) -> ThemeTokens {
        let accent = Color::from_rgb8([103, 80, 164]);
        ThemeTokens::from_seed(accent, if dark { ThemeMode::Dark } else { ThemeMode::Light })
            .with_button_radius(20.0)
            .with_font_size(15.0)
    }

    fn keymap(&self) -> PlatformKeymap {
        WindowsStrategy.keymap()
    }
}

/// Windows 11 (WinUI 3 / Fluent Design) system app strategy.
#[derive(Debug, Clone, Copy, Default)]
pub struct WindowsStrategy;

impl PlatformStrategy for WindowsStrategy {
    fn id(&self) -> &'static str {
        "windows"
    }

    fn family(&self) -> PlatformFamily {
        PlatformFamily::Windows
    }

    fn metrics(&self) -> PlatformMetrics {
        PlatformMetrics {
            min_hit_target: 32.0,
            spacing_unit: 8.0,
            control_radius: 4.0,
            card_radius: 8.0,
            sidebar_width: 260.0,
            toolbar_height: 40.0,
            body_font_size: 14.0,
            title_font_size: 20.0,
            dialog_order: DialogButtonOrder::PrimaryLeft,
            nav_chrome: NavChromeStyle::FluentNavView,
        }
    }

    fn theme(&self, dark: bool) -> ThemeTokens {
        let accent = Color::from_rgb8([0, 120, 212]);
        ThemeTokens::from_seed(accent, if dark { ThemeMode::Dark } else { ThemeMode::Light })
            .with_button_radius(4.0)
            .with_font_size(14.0)
    }

    fn keymap(&self) -> PlatformKeymap {
        PlatformKeymap {
            bindings: vec![
                ShortcutBinding { command: Command::Undo, hint: "Ctrl+Z" },
                ShortcutBinding { command: Command::Redo, hint: "Ctrl+Y" },
                ShortcutBinding { command: Command::Copy, hint: "Ctrl+C" },
                ShortcutBinding { command: Command::Paste, hint: "Ctrl+V" },
                ShortcutBinding { command: Command::Save, hint: "Ctrl+S" },
                ShortcutBinding { command: Command::ZoomIn, hint: "Ctrl++" },
                ShortcutBinding { command: Command::ZoomOut, hint: "Ctrl+-" },
                ShortcutBinding { command: Command::Custom("settings".into()), hint: "Ctrl+," },
            ],
        }
    }
}

/// Factory returning the built-in [`PlatformStrategy`] for a [`PlatformFamily`].
#[must_use]
pub fn builtin_strategy(family: PlatformFamily) -> Box<dyn PlatformStrategy> {
    match family {
        PlatformFamily::MacOs => Box::new(MacOsStrategy),
        PlatformFamily::IOs => Box::new(IOsStrategy),
        PlatformFamily::Android => Box::new(AndroidStrategy),
        PlatformFamily::Windows | PlatformFamily::Custom(_) => Box::new(WindowsStrategy),
    }
}
