//! CSS-style pseudoclass bitflags and selector rule matching inspired by Vizia's `style/`.

/// Bitmask of dynamic interaction/state pseudoclasses for a widget node.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct PseudoClass(pub u8);

impl PseudoClass {
    pub const NONE: Self = Self(0);
    pub const HOVER: Self = Self(1 << 0);
    pub const ACTIVE: Self = Self(1 << 1);
    pub const FOCUS: Self = Self(1 << 2);
    pub const CHECKED: Self = Self(1 << 3);
    pub const DISABLED: Self = Self(1 << 4);

    #[must_use]
    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    #[must_use]
    pub const fn contains(self, required: Self) -> bool {
        (self.0 & required.0) == required.0
    }

    /// Specificity equals the number of required pseudoclass bits.
    #[must_use]
    pub const fn specificity(self) -> u32 {
        self.0.count_ones()
    }
}

/// Conditional style rule matching a widget `kind` and required [`PseudoClass`] mask.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StyleRule {
    pub kind: &'static str,
    pub requires: PseudoClass,
    pub token: &'static str,
}

impl StyleRule {
    #[must_use]
    pub fn matches(&self, kind: &str, state: PseudoClass) -> bool {
        self.kind == kind && state.contains(self.requires)
    }
}

/// Picks the highest-specificity matching rule token (later rules win ties).
#[must_use]
pub fn resolve_style_token<'a>(
    rules: &'a [StyleRule],
    kind: &str,
    state: PseudoClass,
) -> Option<&'a str> {
    let mut best: Option<(u32, usize, &'a str)> = None;
    for (idx, rule) in rules.iter().enumerate() {
        if rule.matches(kind, state) {
            let spec = rule.requires.specificity();
            if best.is_none_or(|(bs, bi, _)| (spec, idx) >= (bs, bi)) {
                best = Some((spec, idx, rule.token));
            }
        }
    }
    best.map(|(_, _, tok)| tok)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn style_rule_resolves_highest_pseudoclass_specificity() {
        let rules = [
            StyleRule {
                kind: "Button",
                requires: PseudoClass::NONE,
                token: "btn.base",
            },
            StyleRule {
                kind: "Button",
                requires: PseudoClass::HOVER,
                token: "btn.hover",
            },
            StyleRule {
                kind: "Button",
                requires: PseudoClass::HOVER.union(PseudoClass::ACTIVE),
                token: "btn.hover_active",
            },
        ];
        assert_eq!(
            resolve_style_token(&rules, "Button", PseudoClass::NONE),
            Some("btn.base")
        );
        assert_eq!(
            resolve_style_token(&rules, "Button", PseudoClass::HOVER),
            Some("btn.hover")
        );
        assert_eq!(
            resolve_style_token(
                &rules,
                "Button",
                PseudoClass::HOVER.union(PseudoClass::ACTIVE)
            ),
            Some("btn.hover_active")
        );
        assert_eq!(
            resolve_style_token(&rules, "Label", PseudoClass::HOVER),
            None
        );
    }
}
