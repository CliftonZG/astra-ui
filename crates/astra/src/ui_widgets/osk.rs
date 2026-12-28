//! Pure-Rust on-screen keyboard (OSK) state machine, layout specs, and [`KeySink`] trait.
//!
//! Decoupling key layout and shift/layer state from the rendering widget lets the same
//! keyboard logic drive an in-app Astra view, an embedded `#![no_std]`-style panel, or a
//! system-wide IME backend (Wayland `zwp_virtual_keyboard_v1`, Linux `uinput`, etc.).

use crate::events::{KeyMods, UiEvent};
use crate::text::text_input::TextInputEvent;
use crate::AstraApp;

/// Active visual layer of the on-screen keyboard.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum KeyLayer {
    #[default]
    Letters,
    Symbols,
    Numbers,
    Pin,
}

/// Shift state matching mobile OSK ergonomics (`Off` -> `Once` -> `Locked` -> `Off`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ShiftState {
    #[default]
    Off,
    Once,
    Locked,
}

impl ShiftState {
    /// Returns whether letter keys should emit uppercase characters.
    #[must_use]
    pub const fn is_upper(self) -> bool {
        !matches!(self, Self::Off)
    }

    /// Advances shift state on a single Shift tap (`Off -> Once -> Locked -> Off`).
    #[must_use]
    pub const fn cycle(self) -> Self {
        match self {
            Self::Off => Self::Once,
            Self::Once => Self::Locked,
            Self::Locked => Self::Off,
        }
    }

    /// Consumes a one-shot shift after a character is emitted.
    #[must_use]
    pub const fn after_char(self) -> Self {
        match self {
            Self::Once => Self::Off,
            other => other,
        }
    }
}

/// Semantic action emitted when an OSK key commits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeyAction {
    Char(char),
    Text(String),
    Space,
    Backspace,
    Enter,
    Tab,
    Shift,
    SwitchLayer(KeyLayer),
    Dismiss,
}

/// Declarative spec for a single keycap inside an OSK row.
#[derive(Debug, Clone, PartialEq)]
pub struct KeySpec {
    pub label: String,
    pub action: KeyAction,
    /// Relative horizontal weight inside its row (`1.0` = standard keycap).
    pub weight: f32,
    /// Optional long-press alternate characters (e.g., `['à', 'á', 'â', 'ä']`).
    pub alternates: Vec<char>,
}

impl KeySpec {
    /// Standard printable character keycap.
    #[must_use]
    pub fn letter(ch: char) -> Self {
        Self {
            label: ch.to_string(),
            action: KeyAction::Char(ch),
            weight: 1.0,
            alternates: Vec::new(),
        }
    }

    /// Special action keycap with custom relative width.
    #[must_use]
    pub fn special(label: impl Into<String>, action: KeyAction, weight: f32) -> Self {
        Self {
            label: label.into(),
            action,
            weight: weight.max(0.5),
            alternates: Vec::new(),
        }
    }

    /// Attaches long-press alternate characters to this keycap.
    #[must_use]
    pub fn with_alternates(mut self, alts: impl Into<Vec<char>>) -> Self {
        self.alternates = alts.into();
        self
    }
}

/// Destination receiving committed OSK key actions.
pub trait KeySink {
    fn emit_text(&mut self, text: &str);
    fn emit_backspace(&mut self);
    fn emit_enter(&mut self);
    fn emit_tab(&mut self);
    fn emit_dismiss(&mut self) {}
}

/// In-app [`KeySink`] that injects normalized [`UiEvent`]s directly into an [`AstraApp`].
pub struct AppKeySink<'a> {
    pub app: &'a mut AstraApp,
    pub dismissed: bool,
}

impl<'a> AppKeySink<'a> {
    pub fn new(app: &'a mut AstraApp) -> Self {
        Self {
            app,
            dismissed: false,
        }
    }
}

impl KeySink for AppKeySink<'_> {
    fn emit_text(&mut self, text: &str) {
        self.app
            .dispatch_event(UiEvent::Text(TextInputEvent::Insert(text.to_owned())));
    }

    fn emit_backspace(&mut self) {
        self.app
            .dispatch_event(UiEvent::Text(TextInputEvent::Backspace));
    }

    fn emit_enter(&mut self) {
        self.app.dispatch_event(UiEvent::KeyDown {
            key: "Enter".to_owned(),
            mods: KeyMods::default(),
        });
    }

    fn emit_tab(&mut self) {
        self.app.dispatch_event(UiEvent::KeyDown {
            key: "Tab".to_owned(),
            mods: KeyMods::default(),
        });
    }

    fn emit_dismiss(&mut self) {
        self.dismissed = true;
    }
}

/// Lightweight OSK state tracking active layer, shift mode, and chorded shift hold.
#[derive(Debug, Clone, Default)]
pub struct OskState {
    pub layer: KeyLayer,
    pub shift: ShiftState,
    pub chord_shift_held: bool,
}

impl OskState {
    #[must_use]
    pub fn new(layer: KeyLayer) -> Self {
        Self {
            layer,
            shift: ShiftState::Off,
            chord_shift_held: false,
        }
    }

    /// Returns effective uppercase state (accounting for temporary chord hold).
    #[must_use]
    pub const fn is_upper(&self) -> bool {
        self.shift.is_upper() || self.chord_shift_held
    }

    /// Applies a [`KeyAction`], updating shift/layer state and emitting into `sink`.
    pub fn press(&mut self, action: &KeyAction, sink: &mut impl KeySink) {
        match action {
            KeyAction::Char(ch) => {
                let out = if self.is_upper() {
                    ch.to_uppercase().to_string()
                } else {
                    ch.to_string()
                };
                sink.emit_text(&out);
                if !self.chord_shift_held {
                    self.shift = self.shift.after_char();
                }
            }
            KeyAction::Text(s) => {
                sink.emit_text(s);
                if !self.chord_shift_held {
                    self.shift = self.shift.after_char();
                }
            }
            KeyAction::Space => sink.emit_text(" "),
            KeyAction::Backspace => sink.emit_backspace(),
            KeyAction::Enter => sink.emit_enter(),
            KeyAction::Tab => sink.emit_tab(),
            KeyAction::Shift => self.shift = self.shift.cycle(),
            KeyAction::SwitchLayer(layer) => self.layer = *layer,
            KeyAction::Dismiss => sink.emit_dismiss(),
        }
    }

    /// Returns the declarative key rows for the current layer and shift state.
    #[must_use]
    pub fn rows(&self) -> Vec<Vec<KeySpec>> {
        match self.layer {
            KeyLayer::Letters => qwerty_rows(self.is_upper()),
            KeyLayer::Symbols => symbol_rows(),
            KeyLayer::Numbers => number_rows(),
            KeyLayer::Pin => pin_rows(),
        }
    }
}

/// Builds a standard 4-row QWERTY layout matching the current `upper` state.
#[must_use]
pub fn qwerty_rows(upper: bool) -> Vec<Vec<KeySpec>> {
    let row = |chars: &str| -> Vec<KeySpec> {
        chars
            .chars()
            .map(|c| {
                let shown = if upper {
                    c.to_ascii_uppercase()
                } else {
                    c
                };
                let mut spec = KeySpec::letter(c);
                spec.label = shown.to_string();
                match c {
                    'a' => spec = spec.with_alternates(['à', 'á', 'â', 'ä', 'ã']),
                    'e' => spec = spec.with_alternates(['è', 'é', 'ê', 'ë']),
                    'i' => spec = spec.with_alternates(['ì', 'í', 'î', 'ï']),
                    'o' => spec = spec.with_alternates(['ò', 'ó', 'ô', 'ö', 'õ']),
                    'u' => spec = spec.with_alternates(['ù', 'ú', 'û', 'ü']),
                    'n' => spec = spec.with_alternates(['ñ']),
                    'c' => spec = spec.with_alternates(['ç']),
                    _ => {}
                }
                spec
            })
            .collect()
    };

    let mut r3 = vec![KeySpec::special("⇧", KeyAction::Shift, 1.5)];
    r3.extend(row("zxcvbnm"));
    r3.push(KeySpec::special("⌫", KeyAction::Backspace, 1.5));

    let r4 = vec![
        KeySpec::special("?123", KeyAction::SwitchLayer(KeyLayer::Symbols), 1.5),
        KeySpec::letter(','),
        KeySpec::special("Space", KeyAction::Space, 4.5),
        KeySpec::letter('.'),
        KeySpec::special("↵", KeyAction::Enter, 1.5),
    ];

    vec![row("qwertyuiop"), row("asdfghjkl"), r3, r4]
}

/// Builds a 4-row symbols & punctuation layout.
#[must_use]
pub fn symbol_rows() -> Vec<Vec<KeySpec>> {
    let row = |chars: &str| chars.chars().map(KeySpec::letter).collect::<Vec<_>>();
    let mut r3 = vec![KeySpec::special("123", KeyAction::SwitchLayer(KeyLayer::Numbers), 1.5)];
    r3.extend(row(".,?!'\"-"));
    r3.push(KeySpec::special("⌫", KeyAction::Backspace, 1.5));

    let r4 = vec![
        KeySpec::special("ABC", KeyAction::SwitchLayer(KeyLayer::Letters), 1.5),
        KeySpec::letter('/'),
        KeySpec::special("Space", KeyAction::Space, 4.5),
        KeySpec::letter(':'),
        KeySpec::special("↵", KeyAction::Enter, 1.5),
    ];

    vec![row("1234567890"), row("@#$%&*()_+"), r3, r4]
}

/// Builds a compact numeric pad layout with decimal point.
#[must_use]
pub fn number_rows() -> Vec<Vec<KeySpec>> {
    let row = |chars: &str| chars.chars().map(KeySpec::letter).collect::<Vec<_>>();
    vec![
        row("123"),
        row("456"),
        row("789"),
        vec![
            KeySpec::letter('.'),
            KeySpec::letter('0'),
            KeySpec::special("⌫", KeyAction::Backspace, 1.0),
        ],
        vec![
            KeySpec::special("ABC", KeyAction::SwitchLayer(KeyLayer::Letters), 1.5),
            KeySpec::special("↵", KeyAction::Enter, 1.5),
        ],
    ]
}

/// Builds a banking/kiosk PIN pad layout (no decimal point).
#[must_use]
pub fn pin_rows() -> Vec<Vec<KeySpec>> {
    let row = |chars: &str| chars.chars().map(KeySpec::letter).collect::<Vec<_>>();
    vec![
        row("123"),
        row("456"),
        row("789"),
        vec![
            KeySpec::special("⌫", KeyAction::Backspace, 1.0),
            KeySpec::letter('0'),
            KeySpec::special("↵", KeyAction::Enter, 1.0),
        ],
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct RecordingSink {
        text: String,
        backspaces: usize,
        enters: usize,
        dismissed: bool,
    }

    impl KeySink for RecordingSink {
        fn emit_text(&mut self, text: &str) {
            self.text.push_str(text);
        }
        fn emit_backspace(&mut self) {
            self.backspaces += 1;
            self.text.pop();
        }
        fn emit_enter(&mut self) {
            self.enters += 1;
        }
        fn emit_tab(&mut self) {}
        fn emit_dismiss(&mut self) {
            self.dismissed = true;
        }
    }

    #[test]
    fn shift_once_consumes_and_lock_persists() {
        let mut state = OskState::default();
        let mut sink = RecordingSink::default();

        state.press(&KeyAction::Shift, &mut sink);
        assert_eq!(state.shift, ShiftState::Once);
        state.press(&KeyAction::Char('h'), &mut sink);
        state.press(&KeyAction::Char('i'), &mut sink);
        assert_eq!(sink.text, "Hi");
        assert_eq!(state.shift, ShiftState::Off);

        state.press(&KeyAction::Shift, &mut sink);
        state.press(&KeyAction::Shift, &mut sink);
        assert_eq!(state.shift, ShiftState::Locked);
        state.press(&KeyAction::Char('!'), &mut sink);
        state.press(&KeyAction::Char('a'), &mut sink);
        state.press(&KeyAction::Char('b'), &mut sink);
        assert_eq!(sink.text, "Hi!AB");
    }

    #[test]
    fn chord_shift_does_not_clear_until_released() {
        let mut state = OskState::default();
        let mut sink = RecordingSink::default();
        state.chord_shift_held = true;
        state.press(&KeyAction::Char('a'), &mut sink);
        state.press(&KeyAction::Char('b'), &mut sink);
        state.chord_shift_held = false;
        state.press(&KeyAction::Char('c'), &mut sink);
        assert_eq!(sink.text, "ABc");
    }

    #[test]
    fn layer_switching_and_pin_rows_work() {
        let mut state = OskState::new(KeyLayer::Letters);
        let mut sink = RecordingSink::default();
        assert_eq!(state.rows().len(), 4);
        state.press(&KeyAction::SwitchLayer(KeyLayer::Symbols), &mut sink);
        assert_eq!(state.layer, KeyLayer::Symbols);
        state.press(&KeyAction::SwitchLayer(KeyLayer::Pin), &mut sink);
        assert_eq!(state.rows().len(), 4);
        assert_eq!(state.rows()[0].len(), 3);
    }
}
