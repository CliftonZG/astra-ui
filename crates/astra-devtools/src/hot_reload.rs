//! Registration is scoped to the UI thread and the lifetime of its event loop.
use crate::{LiveFile, LiveValues};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::marker::PhantomData;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Instant;

mod hybrid;
pub use hybrid::{CodePatchPort, HybridReloadCoordinator, HybridReloadResult, PatchOutcome};
mod jump_table;
pub use jump_table::{JumpSlot, JumpTable};
mod report;
pub use report::{ReloadIssue, ReloadLocation, ReloadRejection, ReloadReport, ReloadUpdate};
mod surface;
pub use surface::{ReloadSurface, RenderScope, SurfaceId};
#[cfg(test)]
mod surface_tests;
#[cfg(test)]
mod tests;

thread_local! {
    static SESSION: RefCell<Option<Session>> = const { RefCell::new(None) };
}

struct Session {
    wake: Arc<dyn Fn() + Send + Sync>,
    resolve: Box<dyn Fn(&Path) -> PathBuf>,
    files: BTreeMap<&'static str, Module>,
    owners: surface::Owners,
    active: Vec<Rc<surface::Recording>>,
}

#[derive(Default)]
struct Module {
    subscription: Subscription,
    values: Rc<LiveValues>,
    unscoped: bool,
}

type StampedParseResult = (
    Result<LiveValues, (ReloadIssue, Option<ReloadLocation>)>,
    Instant,
);

#[derive(Default)]
enum Subscription {
    #[default]
    Dormant,
    Watching(LiveFile<Result<LiveValues, (ReloadIssue, Option<ReloadLocation>)>>),
    Failed(Option<ReloadIssue>),
}

impl Subscription {
    fn take(&mut self) -> Option<StampedParseResult> {
        match self {
            Self::Dormant => None,
            Self::Failed(issue) => issue.take().map(|err| (Err((err, None)), Instant::now())),
            Self::Watching(file) => file.take_stamped().map(|(read, noticed_at)| {
                let result = read
                    .map_err(|msg| (ReloadIssue::Unavailable(msg), None))
                    .and_then(|parsed| parsed);
                (result, noticed_at)
            }),
        }
    }
}

impl Module {
    fn watch(&mut self, source: &Path, compiled: &str, wake: Arc<dyn Fn() + Send + Sync>) {
        let parse = crate::live_values::source::source_parser(compiled);
        let notify = wake.clone();
        self.subscription = match LiveFile::watch(
            source,
            move |text| Ok::<_, String>(parse(text)),
            move || notify(),
        ) {
            Ok(file) => Subscription::Watching(file),
            Err(error) => {
                wake();
                Subscription::Failed(Some(ReloadIssue::Unavailable(format!(
                    "{}: {error}",
                    source.display()
                ))))
            }
        };
    }
}

/// Keep this guard alive around the UI event loop. Bare `#[component]` functions
/// register their source on first use. Drop the guard to remove all subscriptions.
pub struct HotReload(PhantomData<Rc<()>>);

impl HotReload {
    /// Install once per UI thread. `wake` must only enqueue a UI event.
    pub fn install(wake: impl Fn() + Send + Sync + 'static) -> Result<Self, &'static str> {
        Self::install_with_paths(wake, Path::to_path_buf)
    }

    /// Map compile-time paths to a different source checkout or test directory.
    pub fn install_with_paths(
        wake: impl Fn() + Send + Sync + 'static,
        resolve: impl Fn(&Path) -> PathBuf + 'static,
    ) -> Result<Self, &'static str> {
        SESSION.with_borrow_mut(|session| {
            if session.is_some() {
                return Err("Astra hot reload is already installed on this UI thread");
            }
            *session = Some(Session {
                wake: Arc::new(wake),
                resolve: Box::new(resolve),
                files: BTreeMap::new(),
                owners: BTreeMap::new(),
                active: Vec::new(),
            });
            Ok(Self(PhantomData))
        })
    }

    /// Consume pending edits on the UI thread. Repaint when this returns true.
    /// Invalid saves are reported individually and preserve the previous values.
    #[must_use]
    pub fn apply() -> bool {
        let report = Self::apply_report();
        for rejection in &report.rejected {
            eprintln!("[astra] keeping current view: {rejection}");
        }
        report.changed()
    }

    /// Consume pending edits with module/function identities, locations, and latency.
    /// Reverting to compiled defaults is reported as an update, not an empty edit.
    #[must_use]
    pub fn apply_report() -> ReloadReport {
        let started = Instant::now();
        SESSION.with_borrow_mut(|session| {
            let mut report = ReloadReport::default();
            let Some(session) = session else {
                return report;
            };
            let mut first_noticed_at: Option<Instant> = None;
            for (&path, module) in &mut session.files {
                let edit = module.subscription.take();
                match edit {
                    Some((Ok(next), noticed_at)) if *module.values != next => {
                        first_noticed_at = Some(match first_noticed_at {
                            Some(prev) => prev.min(noticed_at),
                            None => noticed_at,
                        });
                        report.updated.push(ReloadUpdate {
                            path: path.into(),
                            components: module.values.changed_components(&next),
                        });
                        module.values = Rc::new(next);
                    }
                    Some((Err((issue, location)), _)) => report.rejected.push(ReloadRejection {
                        path: path.into(),
                        issue,
                        location,
                    }),
                    _ => {}
                }
            }
            report.affected_surfaces = session.affected(&report.updated);
            report.first_noticed_at = first_noticed_at;
            report.notification_to_apply = first_noticed_at.map(|noticed| noticed.elapsed());
            report.apply_duration = started.elapsed();
            report
        })
    }

    #[doc(hidden)]
    pub fn component(path: &'static str, compiled: &'static str) -> Rc<LiveValues> {
        Self::values(path, compiled, None)
    }

    #[doc(hidden)]
    pub fn component_named(
        path: &'static str,
        compiled: &'static str,
        name: &'static str,
    ) -> Rc<LiveValues> {
        Self::values(path, compiled, Some(name))
    }

    fn values(
        path: &'static str,
        compiled: &'static str,
        name: Option<&'static str>,
    ) -> Rc<LiveValues> {
        thread_local! {
            static DEFAULTS: Rc<LiveValues> = Rc::default();
        }
        SESSION.with_borrow_mut(|session| {
            let Some(session) = session else {
                return DEFAULTS.with(Rc::clone);
            };
            let scoped = session.record_use(path, name);
            let module = session.files.entry(path).or_default();
            module.unscoped |= !scoped;
            if matches!(module.subscription, Subscription::Dormant) {
                let source = (session.resolve)(Path::new(path));
                module.watch(&source, compiled, session.wake.clone());
            }
            module.values.clone()
        })
    }
}

impl Drop for HotReload {
    fn drop(&mut self) {
        SESSION.set(None);
    }
}
