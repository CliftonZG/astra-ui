//! Widgets-local accessible role vocabulary declared by [`crate::ViewExt`] modifiers.
//!
//! `astra-widgets` is a leaf crate and must not depend on `astra-platform`, so the
//! platform's `SemanticsRole` is mirrored here as [`SemanticsRoleTag`]. The `astra`
//! crate maps a tag onto `astra_platform::SemanticsRole` during semantics lowering,
//! keeping the two vocabularies free to evolve independently.

use serde::{Deserialize, Serialize};

/// Explicit accessible role a caller can declare on any [`crate::View`] via
/// [`crate::ViewExt::role`]. Mirrors `astra_platform::SemanticsRole` without a crate
/// dependency. `#[non_exhaustive]` so new roles can be added without a breaking change.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub enum SemanticsRoleTag {
    /// Activatable command (default control role for clickable containers).
    Button,
    /// Toggleable checked/unchecked control.
    Checkbox,
    /// On/off switch.
    Switch,
    /// Value control adjusted along a range.
    Slider,
    /// Navigational link.
    Link,
    /// Grouping/decorative container (the non-interactive default).
    Group,
    /// Static text content.
    Text,
    /// Scrollable or logical list container.
    List,
    /// Single item inside a list.
    ListItem,
    /// Selectable tab within a tab list.
    Tab,
    /// Container of selectable tabs.
    TabList,
}

impl SemanticsRoleTag {
    /// Whether a node carrying this role should become a focusable, keyboard- and
    /// a11y-activatable control (Decision D5). Decorative roles stay non-focusable.
    #[must_use]
    pub fn is_interactive(self) -> bool {
        matches!(
            self,
            SemanticsRoleTag::Button
                | SemanticsRoleTag::Checkbox
                | SemanticsRoleTag::Switch
                | SemanticsRoleTag::Slider
                | SemanticsRoleTag::Link
                | SemanticsRoleTag::ListItem
                | SemanticsRoleTag::Tab
        )
    }
}

#[cfg(test)]
mod tests {
    use super::SemanticsRoleTag;

    #[test]
    fn interactive_roles_are_focusable_and_decorative_are_not() {
        assert!(SemanticsRoleTag::Button.is_interactive());
        assert!(SemanticsRoleTag::Link.is_interactive());
        assert!(SemanticsRoleTag::ListItem.is_interactive());
        assert!(SemanticsRoleTag::Tab.is_interactive());
        assert!(!SemanticsRoleTag::Group.is_interactive());
        assert!(!SemanticsRoleTag::Text.is_interactive());
        assert!(!SemanticsRoleTag::List.is_interactive());
        assert!(!SemanticsRoleTag::TabList.is_interactive());
    }
}
