//! Data-driven schema form descriptor so entire validated forms fit in a few concise lines.

/// Input kind for a single schema-driven form field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldKind {
    Text,
    Email,
    Password,
    Number,
    Toggle,
    Choice,
}

/// Declarative definition for one form field.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FieldSpec {
    pub id: String,
    pub label: String,
    pub kind: FieldKind,
    pub required: bool,
    pub placeholder: String,
}

impl FieldSpec {
    #[must_use]
    pub fn new(id: impl Into<String>, label: impl Into<String>, kind: FieldKind) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            kind,
            required: false,
            placeholder: String::new(),
        }
    }

    #[must_use]
    pub fn required(mut self) -> Self {
        self.required = true;
        self
    }

    #[must_use]
    pub fn placeholder(mut self, text: impl Into<String>) -> Self {
        self.placeholder = text.into();
        self
    }
}

/// Compact multi-field form schema with built-in required-field checking.
#[derive(Debug, Clone, Default)]
pub struct FormSchema {
    pub title: String,
    pub fields: Vec<FieldSpec>,
}

impl FormSchema {
    #[must_use]
    pub fn new(title: impl Into<String>, fields: Vec<FieldSpec>) -> Self {
        Self {
            title: title.into(),
            fields,
        }
    }

    /// Returns IDs of required fields missing or blank in `values`.
    #[must_use]
    pub fn missing_required<'a>(
        &'a self,
        values: &std::collections::BTreeMap<String, String>,
    ) -> Vec<&'a str> {
        self.fields
            .iter()
            .filter(|f| f.required)
            .filter(|f| values.get(&f.id).is_none_or(|v| v.trim().is_empty()))
            .map(|f| f.id.as_str())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    #[test]
    fn validates_required_fields_compactly() {
        let schema = FormSchema::new(
            "Sign In",
            vec![
                FieldSpec::new("email", "Email", FieldKind::Email).required(),
                FieldSpec::new("note", "Note", FieldKind::Text),
            ],
        );
        let mut vals = BTreeMap::new();
        assert_eq!(schema.missing_required(&vals), vec!["email"]);
        vals.insert("email".into(), "a@b.co".into());
        assert!(schema.missing_required(&vals).is_empty());
    }
}
