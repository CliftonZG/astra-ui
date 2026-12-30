//! Lightweight capability-based permission model for `astra-app`, inspired by Tauri v2's ACL.
//!
//! Default-deny by design: sensitive operations (filesystem, clipboard, network, shell) must be
//! explicitly granted to a window label or capability scope before plugins/handlers run.

use std::collections::BTreeSet;

/// Fine-grained capability permission granted to a window or plugin.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Permission {
    FsRead,
    FsWrite,
    ClipboardRead,
    ClipboardWrite,
    NetworkFetch,
    ShellExec,
    /// Custom app- or plugin-defined permission string (e.g. `"camera:capture"`).
    Custom(String),
}

/// Named set of [`Permission`] entries scoped to one or more window labels.
#[derive(Debug, Clone, Default)]
pub struct CapabilitySet {
    windows: BTreeSet<String>,
    allow: BTreeSet<Permission>,
    deny: BTreeSet<Permission>,
}

impl CapabilitySet {
    /// Creates an empty capability set (denies everything until allowed).
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Scopes this capability set to a window label (e.g. `"main"` or `"*"` for all windows).
    #[must_use]
    pub fn for_window(mut self, label: impl Into<String>) -> Self {
        self.windows.insert(label.into());
        self
    }

    /// Explicitly grants `perm`. Explicit denies still take precedence.
    #[must_use]
    pub fn allow(mut self, perm: Permission) -> Self {
        self.allow.insert(perm);
        self
    }

    /// Explicitly denies `perm`, overriding any matching allow entry.
    #[must_use]
    pub fn deny(mut self, perm: Permission) -> Self {
        self.deny.insert(perm);
        self
    }

    /// Returns `true` when this capability set applies to `window_label`.
    #[must_use]
    pub fn applies_to(&self, window_label: &str) -> bool {
        self.windows.contains("*") || self.windows.contains(window_label)
    }

    /// Checks whether `perm` is allowed for `window_label` (deny always overrides allow).
    #[must_use]
    pub fn is_allowed(&self, window_label: &str, perm: &Permission) -> bool {
        if !self.applies_to(window_label) {
            return false;
        }
        if self.deny.contains(perm) {
            return false;
        }
        self.allow.contains(perm)
    }
}

/// Application-wide capability policy aggregating multiple [`CapabilitySet`] rules.
#[derive(Debug, Clone, Default)]
pub struct CapabilityPolicy {
    sets: Vec<CapabilitySet>,
}

impl CapabilityPolicy {
    /// Creates a default-deny policy.
    #[must_use]
    pub fn deny_all() -> Self {
        Self::default()
    }

    /// Adds a capability rule set to this policy.
    #[must_use]
    pub fn with_set(mut self, set: CapabilitySet) -> Self {
        self.sets.push(set);
        self
    }

    /// Returns `true` only if at least one matching set allows `perm` and none deny it.
    #[must_use]
    pub fn check(&self, window_label: &str, perm: &Permission) -> bool {
        let mut allowed = false;
        for set in &self.sets {
            if !set.applies_to(window_label) {
                continue;
            }
            if set.deny.contains(perm) {
                return false;
            }
            if set.allow.contains(perm) {
                allowed = true;
            }
        }
        allowed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capability_policy_is_default_deny_and_deny_overrides_allow() {
        let policy = CapabilityPolicy::deny_all()
            .with_set(
                CapabilitySet::new()
                    .for_window("*")
                    .allow(Permission::ClipboardRead)
                    .allow(Permission::FsRead),
            )
            .with_set(
                CapabilitySet::new()
                    .for_window("sandbox")
                    .deny(Permission::FsRead)
                    .allow(Permission::Custom("preview:render".into())),
            );

        assert!(policy.check("main", &Permission::ClipboardRead));
        assert!(policy.check("main", &Permission::FsRead));
        assert!(!policy.check("main", &Permission::ShellExec));

        // Explicit deny on "sandbox" overrides wildcard allow.
        assert!(!policy.check("sandbox", &Permission::FsRead));
        assert!(policy.check("sandbox", &Permission::ClipboardRead));
        assert!(policy.check("sandbox", &Permission::Custom("preview:render".into())));
    }
}
