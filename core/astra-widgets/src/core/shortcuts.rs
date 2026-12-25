//! Universal keyboard shortcut registry and generic form-field validation state.

use serde::{Deserialize, Serialize};

/// Cross-platform keyboard shortcut descriptor.
///
/// `primary_mod` represents `Cmd` on macOS and `Ctrl` on Windows/Linux.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Shortcut {
    pub key: String,
    pub primary_mod: bool,
    pub shift: bool,
    pub alt: bool,
}

impl Shortcut {
    /// Creates a shortcut bound to `Cmd` (macOS) or `Ctrl` (Windows/Linux) plus `key`.
    #[must_use]
    pub fn cmd_or_ctrl(key: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            primary_mod: true,
            shift: false,
            alt: false,
        }
    }

    #[must_use]
    pub fn shift(mut self) -> Self {
        self.shift = true;
        self
    }

    #[must_use]
    pub fn alt(mut self) -> Self {
        self.alt = true;
        self
    }

    /// Formats the shortcut using platform conventions (`⌘⇧P` on macOS, `Ctrl+Shift+P` elsewhere).
    #[must_use]
    pub fn display_label(&self, is_macos: bool) -> String {
        let key_upper = self.key.to_ascii_uppercase();
        if is_macos {
            let mut out = String::new();
            if self.alt {
                out.push('⌥');
            }
            if self.shift {
                out.push('⇧');
            }
            if self.primary_mod {
                out.push('⌘');
            }
            out.push_str(&key_upper);
            out
        } else {
            let mut parts = Vec::new();
            if self.primary_mod {
                parts.push("Ctrl");
            }
            if self.alt {
                parts.push("Alt");
            }
            if self.shift {
                parts.push("Shift");
            }
            parts.push(&key_upper);
            parts.join("+")
        }
    }

    fn matches(&self, key: &str, primary_mod: bool, shift: bool, alt: bool) -> bool {
        self.primary_mod == primary_mod
            && self.shift == shift
            && self.alt == alt
            && self.key.eq_ignore_ascii_case(key)
    }
}

/// Ordered registry mapping keyboard [`Shortcut`]s to typed application actions.
#[derive(Debug, Clone)]
pub struct ShortcutRegistry<A: Clone> {
    bindings: Vec<(Shortcut, A)>,
}

impl<A: Clone> Default for ShortcutRegistry<A> {
    fn default() -> Self {
        Self::new()
    }
}

impl<A: Clone> ShortcutRegistry<A> {
    #[must_use]
    pub fn new() -> Self {
        Self {
            bindings: Vec::new(),
        }
    }

    /// Registers a shortcut binding, replacing any existing binding with the same modifiers/key.
    pub fn bind(&mut self, shortcut: Shortcut, action: A) {
        self.bindings.retain(|(existing, _)| {
            !existing.matches(
                &shortcut.key,
                shortcut.primary_mod,
                shortcut.shift,
                shortcut.alt,
            )
        });
        self.bindings.push((shortcut, action));
    }

    /// Resolves a key press to its bound action using case-insensitive key matching.
    #[must_use]
    pub fn resolve(&self, key: &str, primary_mod: bool, shift: bool, alt: bool) -> Option<&A> {
        self.bindings
            .iter()
            .find(|(s, _)| s.matches(key, primary_mod, shift, alt))
            .map(|(_, a)| a)
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.bindings.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.bindings.is_empty()
    }
}

/// Validation outcome for a form field.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ValidationState {
    Valid,
    Invalid(String),
}

/// Generic state wrapper for validated form inputs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FormFieldState<T> {
    pub value: T,
    pub touched: bool,
    pub dirty: bool,
    pub error: Option<String>,
}

impl<T> FormFieldState<T> {
    #[must_use]
    pub fn new(value: T) -> Self {
        Self {
            value,
            touched: false,
            dirty: false,
            error: None,
        }
    }

    /// Replaces the field value and marks it dirty.
    pub fn set_value(&mut self, value: T) {
        self.value = value;
        self.dirty = true;
    }

    /// Marks the field as having been interacted with / blurred.
    pub fn mark_touched(&mut self) {
        self.touched = true;
    }

    /// Runs `validator` against the current value and stores any resulting error.
    pub fn validate(
        &mut self,
        validator: impl FnOnce(&T) -> Result<(), String>,
    ) -> ValidationState {
        match validator(&self.value) {
            Ok(()) => {
                self.error = None;
                ValidationState::Valid
            }
            Err(msg) => {
                self.error = Some(msg.clone());
                ValidationState::Invalid(msg)
            }
        }
    }

    #[must_use]
    pub fn is_valid(&self) -> bool {
        self.error.is_none()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortcut_registry_resolves_and_formats_per_platform() {
        let mut reg = ShortcutRegistry::new();
        let palette = Shortcut::cmd_or_ctrl("p").shift();
        assert_eq!(palette.display_label(true), "⇧⌘P");
        assert_eq!(palette.display_label(false), "Ctrl+Shift+P");

        reg.bind(palette, "command_palette");
        assert_eq!(reg.len(), 1);
        assert_eq!(
            reg.resolve("P", true, true, false),
            Some(&"command_palette")
        );
        assert_eq!(reg.resolve("p", true, false, false), None);
    }

    #[test]
    fn form_field_tracks_dirty_touched_and_validation() {
        let mut email = FormFieldState::new(String::new());
        assert!(!email.dirty && !email.touched && email.is_valid());

        email.set_value("invalid".into());
        assert!(email.dirty);
        let state = email.validate(|v| {
            if v.contains('@') {
                Ok(())
            } else {
                Err("Missing @".into())
            }
        });
        assert_eq!(state, ValidationState::Invalid("Missing @".into()));
        assert!(!email.is_valid());

        email.mark_touched();
        email.set_value("dev@example.com".into());
        assert_eq!(
            email.validate(|v| if v.contains('@') {
                Ok(())
            } else {
                Err("Missing @".into())
            }),
            ValidationState::Valid
        );
        assert!(email.touched && email.is_valid());
    }
}
