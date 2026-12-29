//! Typed form state with dirty/touched tracking and async-ready validation lifecycle.

use std::collections::BTreeMap;

/// Lifecycle state for validating a single form field.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum ValidationState {
    #[default]
    Idle,
    Validating,
    Valid,
    Invalid(String),
}

/// Tracked metadata and validation status for one form field.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FormFieldMeta {
    pub value: String,
    pub dirty: bool,
    pub touched: bool,
    pub validation: ValidationState,
}

/// Coordinates multi-field form state, dirty checking, and submit readiness.
#[derive(Debug, Clone, Default)]
pub struct FormState {
    fields: BTreeMap<String, FormFieldMeta>,
}

impl FormState {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set_value(&mut self, name: impl Into<String>, value: impl Into<String>) {
        let entry = self.fields.entry(name.into()).or_default();
        entry.value = value.into();
        entry.dirty = true;
    }

    pub fn mark_touched(&mut self, name: &str) {
        self.fields.entry(name.to_owned()).or_default().touched = true;
    }

    pub fn set_validation(&mut self, name: &str, state: ValidationState) {
        self.fields.entry(name.to_owned()).or_default().validation = state;
    }

    #[must_use]
    pub fn field(&self, name: &str) -> Option<&FormFieldMeta> {
        self.fields.get(name)
    }

    #[must_use]
    pub fn is_dirty(&self) -> bool {
        self.fields.values().any(|f| f.dirty)
    }

    #[must_use]
    pub fn is_validating(&self) -> bool {
        self.fields
            .values()
            .any(|f| matches!(f.validation, ValidationState::Validating))
    }

    #[must_use]
    pub fn can_submit(&self) -> bool {
        !self.fields.is_empty()
            && self
                .fields
                .values()
                .all(|f| matches!(f.validation, ValidationState::Valid))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tracks_dirty_async_validation_and_submit_readiness() {
        let mut form = FormState::new();
        form.set_value("email", "dev@astra.ui");
        assert!(form.is_dirty());
        assert!(!form.can_submit());

        form.set_validation("email", ValidationState::Validating);
        assert!(form.is_validating());
        assert!(!form.can_submit());

        form.set_validation("email", ValidationState::Valid);
        assert!(form.can_submit());
    }
}
