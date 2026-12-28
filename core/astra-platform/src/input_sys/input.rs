//! Unified keyboard, pointer, touch, IME, clipboard, and native dialog abstractions.

use serde::{Deserialize, Serialize};

/// Keyboard modifier flags.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Modifiers {
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
    pub meta: bool,
}

/// Keyboard press/release event.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeyEvent {
    pub key: String,
    pub pressed: bool,
    pub repeat: bool,
    pub modifiers: Modifiers,
}

/// Pointer/mouse button discriminator.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PointerButton {
    Primary,
    Secondary,
    Middle,
}

/// Unified mouse/trackpad/touch pointer event.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum PointerEvent {
    Move {
        x: f32,
        y: f32,
    },
    Down {
        x: f32,
        y: f32,
        button: PointerButton,
    },
    Up {
        x: f32,
        y: f32,
        button: PointerButton,
    },
    Scroll {
        delta_x: f32,
        delta_y: f32,
    },
    Pinch {
        magnification: f32,
    },
    /// Multi-touch contact began for `id` (distinct from mouse pointer `0`).
    TouchDown {
        id: u64,
        x: f32,
        y: f32,
    },
    /// Multi-touch contact moved for `id`.
    TouchMove {
        id: u64,
        x: f32,
        y: f32,
    },
    /// Multi-touch contact ended for `id`.
    TouchUp {
        id: u64,
        x: f32,
        y: f32,
    },
    /// Multi-touch contact was cancelled by the OS (palm rejection, gesture takeover).
    TouchCancel {
        id: u64,
    },
}

impl PointerEvent {
    /// Returns the contact identifier (`0` for mouse/trackpad events, `id` for `Touch*` events).
    #[must_use]
    pub const fn pointer_id(&self) -> u64 {
        match *self {
            Self::TouchDown { id, .. }
            | Self::TouchMove { id, .. }
            | Self::TouchUp { id, .. }
            | Self::TouchCancel { id } => id,
            Self::Move { .. }
            | Self::Down { .. }
            | Self::Up { .. }
            | Self::Scroll { .. }
            | Self::Pinch { .. } => 0,
        }
    }
}

/// Input-method editor (IME) composition event.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ImeEvent {
    Preedit { text: String },
    Commit { text: String },
    Cancel,
}

/// Rotary encoder input event for embedded and industrial panels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct EncoderEvent {
    pub delta: i32,
    pub pressed: bool,
}

/// Physical hardware button event.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct HardwareButtonEvent {
    pub id: u16,
    pub pressed: bool,
}

/// Lifecycle phase of a continuous gesture such as a pinch-to-zoom interaction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum GesturePhase {
    /// The gesture has just begun.
    Started,
    /// The gesture is actively updating.
    Changed,
    /// The gesture completed normally.
    Ended,
    /// The gesture was interrupted or cancelled before completion.
    Cancelled,
}

/// Unified multiplatform input event spanning desktop, mobile, web, and embedded devices.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum InputEvent {
    Pointer(PointerEvent),
    Key(KeyEvent),
    Ime(ImeEvent),
    Encoder(EncoderEvent),
    HardwareButton(HardwareButtonEvent),
    /// Continuous pinch-to-zoom gesture event with focal point in surface coordinates.
    PinchGesture {
        /// Additive scale delta for this event (positive zooms in, negative zooms out).
        delta: f32,
        /// Lifecycle phase of the pinch gesture.
        phase: GesturePhase,
        /// Focal point `(x, y)` of the gesture in surface coordinates.
        focal_point: (f32, f32),
    },
}

/// OCP port for native clipboard integration.
pub trait ClipboardPort {
    fn read_text(&self) -> Option<String>;
    fn write_text(&mut self, text: &str);
}

/// File-type filter descriptor for native file dialogs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileDialogFilter {
    pub label: String,
    pub extensions: Vec<String>,
}

/// Options configuring a native open/multi-select file dialog.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileDialogOptions {
    pub title: String,
    pub default_name: Option<String>,
    pub filters: Vec<FileDialogFilter>,
    pub allow_multiple: bool,
}

/// OCP port for native open/save file dialogs.
pub trait FileDialogPort {
    fn pick_file(&self, title: &str) -> Option<String>;
    fn save_file(&self, title: &str, default_name: &str) -> Option<String>;
    fn pick_directory(&self, _title: &str) -> Option<String> {
        None
    }
    fn pick_files(&self, opts: &FileDialogOptions) -> Vec<String> {
        self.pick_file(&opts.title).into_iter().collect()
    }
}

/// No-op file dialog port for headless platforms and unit tests.
#[derive(Debug, Default, Clone, Copy)]
pub struct NoopFileDialogPort;

impl FileDialogPort for NoopFileDialogPort {
    fn pick_file(&self, _title: &str) -> Option<String> {
        None
    }

    fn save_file(&self, _title: &str, _default_name: &str) -> Option<String> {
        None
    }
}

/// OCP port for requesting or dismissing the host OS soft/virtual keyboard.
pub trait SoftKeyboardPort {
    /// Requests the OS virtual keyboard to appear (no-op on desktop targets).
    fn show(&self);
    /// Requests the OS virtual keyboard to hide.
    fn hide(&self);
}

/// No-op soft keyboard port for desktop platforms or headless tests.
#[derive(Debug, Default, Clone, Copy)]
pub struct NoopSoftKeyboardPort;

impl SoftKeyboardPort for NoopSoftKeyboardPort {
    fn show(&self) {}
    fn hide(&self) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    struct StubSingleFileDialog;

    impl FileDialogPort for StubSingleFileDialog {
        fn pick_file(&self, _title: &str) -> Option<String> {
            Some("/tmp/doc.txt".to_owned())
        }

        fn save_file(&self, _title: &str, default_name: &str) -> Option<String> {
            Some(format!("/tmp/{default_name}"))
        }
    }

    #[test]
    fn noop_file_dialog_port_returns_empty_defaults() {
        let port = NoopFileDialogPort;
        let opts = FileDialogOptions {
            title: "Open Files".to_owned(),
            default_name: Some("notes.md".to_owned()),
            filters: vec![FileDialogFilter {
                label: "Markdown".to_owned(),
                extensions: vec!["md".to_owned()],
            }],
            allow_multiple: true,
        };

        assert_eq!(port.pick_file("Open"), None);
        assert_eq!(port.save_file("Save", "notes.md"), None);
        assert_eq!(port.pick_directory("Choose folder"), None);
        assert!(port.pick_files(&opts).is_empty());
    }

    #[test]
    fn file_dialog_port_default_pick_files_falls_back_to_pick_file() {
        let port = StubSingleFileDialog;
        let opts = FileDialogOptions {
            title: "Open".to_owned(),
            ..FileDialogOptions::default()
        };

        assert_eq!(port.pick_files(&opts), vec!["/tmp/doc.txt".to_owned()]);
        assert_eq!(port.pick_directory("Dir"), None);
    }

    #[test]
    fn file_dialog_options_serde_roundtrip() {
        let opts = FileDialogOptions {
            title: "Select assets".to_owned(),
            default_name: None,
            filters: vec![FileDialogFilter {
                label: "Images".to_owned(),
                extensions: vec!["png".to_owned(), "jpg".to_owned()],
            }],
            allow_multiple: true,
        };
        let json = serde_json::to_string(&opts).expect("serialize");
        let decoded: FileDialogOptions = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(decoded, opts);
    }
}
