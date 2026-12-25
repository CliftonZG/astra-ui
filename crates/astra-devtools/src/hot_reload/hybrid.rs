//! Two-tier hybrid hot-reload coordinator for Astra UI (zero `subsecond` dependency).
//!
//! - **Tier 1 (fast path, ~5ms):** AST literal diffing via [`LiveValues`].
//! - **Tier 2 (code path):** Custom [`CodePatchPort`] backend invoked only when a structural
//!   or logic edit cannot be applied as a literal change.
//!
//! When Tier 2 succeeds, the module's Tier 1 baseline is refreshed to the patched source so
//! subsequent literal edits drop straight back onto the fast path instead of going stale.

use crate::LiveValues;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Result returned by a custom Tier 2 compiled-code patch backend.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PatchOutcome {
    /// Compiled patch succeeded and live function pointers were swapped.
    Applied {
        /// New source baseline to seed subsequent Tier 1 AST literal diffs.
        new_baseline: String,
        /// Number of functions/symbols swapped in the jump table.
        patched_symbols: usize,
    },
    /// Edit crossed an ABI boundary (struct layout, static size, trait signature) and needs restart.
    RequiresRestart { reason: String },
    /// Incremental patch failed to compile; previous live code remains active.
    CompileError { message: String },
}

/// Port implemented by Astra's custom dynamic-library / jump-table hot-patch engine.
pub trait CodePatchPort {
    /// Compiles and swaps code changes between `baseline` and `new_source` for `path`.
    fn patch_file(&mut self, path: &Path, baseline: &str, new_source: &str) -> PatchOutcome;
}

/// Unified result emitted after processing a `.rs` file save through both tiers.
#[derive(Debug)]
pub enum HybridReloadResult {
    /// Applied in-place on Tier 1 with zero compilation.
    LiteralsUpdated { values: LiveValues, generation: u64 },
    /// Applied via Tier 2 live code patching; Tier 1 baseline has been refreshed.
    CodePatched {
        patched_symbols: usize,
        generation: u64,
    },
    /// Change cannot be hot-patched safely; full rebuild/restart is required.
    RestartRequired { reason: String },
    /// Patch failed; prior working code and baseline remain untouched.
    Failed { message: String },
}

/// Coordinates Tier 1 literal diffs and Tier 2 live code patching per source file.
#[derive(Debug, Default)]
pub struct HybridReloadCoordinator {
    baselines: BTreeMap<PathBuf, String>,
    generation: u64,
}

impl HybridReloadCoordinator {
    /// Creates an empty coordinator.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers a file's initial compiled source baseline (typically from `include_str!`).
    pub fn register_baseline(&mut self, path: impl Into<PathBuf>, source: impl Into<String>) {
        self.baselines.insert(path.into(), source.into());
    }

    /// Returns the active Tier 1 baseline source for `path`, if registered.
    #[must_use]
    pub fn baseline(&self, path: &Path) -> Option<&str> {
        self.baselines.get(path).map(String::as_str)
    }

    /// Returns the monotonic count of applied reloads (Tier 1 or Tier 2).
    #[must_use]
    pub const fn generation(&self) -> u64 {
        self.generation
    }

    /// Routes a saved file through Tier 1 if `literal_diff` succeeded, or falls back to
    /// Tier 2 via `patcher` for structural/logic edits.
    pub fn process_edit(
        &mut self,
        path: &Path,
        new_source: &str,
        literal_diff: Result<LiveValues, String>,
        patcher: &mut impl CodePatchPort,
    ) -> HybridReloadResult {
        if let Ok(values) = literal_diff {
            self.generation += 1;
            return HybridReloadResult::LiteralsUpdated {
                values,
                generation: self.generation,
            };
        }

        let current_baseline = self.baselines.get(path).cloned().unwrap_or_default();
        match patcher.patch_file(path, &current_baseline, new_source) {
            PatchOutcome::Applied {
                new_baseline,
                patched_symbols,
            } => {
                // Refresh Tier 1 baseline so subsequent literal tweaks stay on the 5ms fast path.
                self.baselines.insert(path.to_path_buf(), new_baseline);
                self.generation += 1;
                HybridReloadResult::CodePatched {
                    patched_symbols,
                    generation: self.generation,
                }
            }
            PatchOutcome::RequiresRestart { reason } => {
                HybridReloadResult::RestartRequired { reason }
            }
            PatchOutcome::CompileError { message } => HybridReloadResult::Failed { message },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct FakePatcher {
        calls: usize,
        last_baseline: String,
        next: PatchOutcome,
    }

    impl CodePatchPort for FakePatcher {
        fn patch_file(&mut self, _path: &Path, baseline: &str, _new_source: &str) -> PatchOutcome {
            self.calls += 1;
            self.last_baseline = baseline.to_string();
            self.next.clone()
        }
    }

    #[test]
    fn literal_edits_stay_on_tier1_without_invoking_patcher() {
        let path = Path::new("src/view.rs");
        let mut coord = HybridReloadCoordinator::new();
        coord.register_baseline(path, "fn view() { text(\"hi\") }");
        let mut patcher = FakePatcher {
            calls: 0,
            last_baseline: String::new(),
            next: PatchOutcome::CompileError {
                message: "unused".into(),
            },
        };

        let res = coord.process_edit(
            path,
            "fn view() { text(\"yo\") }",
            Ok(LiveValues::default()),
            &mut patcher,
        );
        assert!(matches!(
            res,
            HybridReloadResult::LiteralsUpdated { generation: 1, .. }
        ));
        assert_eq!(patcher.calls, 0);
    }

    #[test]
    fn code_patch_refreshes_tier1_baseline_and_errors_preserve_it() {
        let path = Path::new("src/view.rs");
        let mut coord = HybridReloadCoordinator::new();
        coord.register_baseline(path, "v1");
        let mut patcher = FakePatcher {
            calls: 0,
            last_baseline: String::new(),
            next: PatchOutcome::Applied {
                new_baseline: "v2".into(),
                patched_symbols: 2,
            },
        };

        let patched = coord.process_edit(path, "v2", Err("structural change".into()), &mut patcher);
        assert!(matches!(
            patched,
            HybridReloadResult::CodePatched {
                patched_symbols: 2,
                generation: 1
            }
        ));
        assert_eq!(patcher.last_baseline, "v1");
        assert_eq!(coord.baseline(path), Some("v2"));

        // Failed patch must NOT overwrite the working v2 baseline.
        patcher.next = PatchOutcome::CompileError {
            message: "syntax error".into(),
        };
        let failed = coord.process_edit(
            path,
            "v3-broken",
            Err("structural change".into()),
            &mut patcher,
        );
        assert!(matches!(failed, HybridReloadResult::Failed { .. }));
        assert_eq!(coord.baseline(path), Some("v2"));
        assert_eq!(coord.generation(), 1);
    }
}
