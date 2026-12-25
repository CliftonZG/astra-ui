//! UI-thread surface ownership. Successful render scopes replace dependency sets.
use super::{ReloadReport, ReloadUpdate, Session, Subscription, SESSION};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::rc::{Rc, Weak};
use std::sync::atomic::{AtomicU64, Ordering};

/// Opaque, process-unique retained surface identity, allocated by the framework.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct SurfaceId(u64);

struct Life {
    id: SurfaceId,
    alive: Cell<bool>,
}

/// One retained host's development-time ownership. Dropping it removes its
/// dependencies and suspends subscriptions no longer used by another surface.
pub struct ReloadSurface(Rc<Life>);

impl Default for ReloadSurface {
    fn default() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let id = NEXT
            .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |id| id.checked_add(1))
            .expect("exhausted reload surface identities");
        Self(Rc::new(Life {
            id: SurfaceId(id),
            alive: Cell::new(true),
        }))
    }
}

impl ReloadSurface {
    #[must_use]
    pub fn id(&self) -> SurfaceId {
        self.0.id
    }

    /// Start before invoking component builders. The guard does not borrow the host.
    /// A successful scope replaces prior dependencies; unwinding preserves them.
    pub fn begin_render(&self) -> RenderScope {
        let recording = SESSION.with_borrow_mut(|session| {
            let session = session.as_mut()?;
            let frame = Rc::new(Recording {
                id: self.id(),
                life: Rc::downgrade(&self.0),
                uses: RefCell::default(),
            });
            session.active.push(frame.clone());
            Some(frame)
        });
        RenderScope { recording }
    }
}

impl Drop for ReloadSurface {
    fn drop(&mut self) {
        self.0.alive.set(false);
        // TLS may already be destroyed during thread shutdown.
        let _ = SESSION.try_with(|session| {
            if let Some(session) = session.borrow_mut().as_mut() {
                session.owners.remove(&self.id());
                session.active.retain(|frame| frame.id != self.id());
                session.suspend_unused();
            }
        });
    }
}

/// Keep alive through construction and reconciliation of one retained surface.
#[must_use = "keep this guard alive while constructing and rendering the view"]
pub struct RenderScope {
    recording: Option<Rc<Recording>>,
}

impl Drop for RenderScope {
    fn drop(&mut self) {
        let Some(frame) = self.recording.take() else {
            return;
        };
        let _ = SESSION.try_with(|session| {
            let mut session = session.borrow_mut();
            let Some(session) = session.as_mut() else {
                return;
            };
            // An old guard must not register dependencies in a replacement session,
            // or resurrect a dropped host. Exact Rc identity handles both cases.
            let Some(index) = session
                .active
                .iter()
                .position(|active| Rc::ptr_eq(active, &frame))
            else {
                return;
            };
            session.active.remove(index);
            if !std::thread::panicking()
                && frame.life.upgrade().is_some_and(|life| life.alive.get())
            {
                let uses = frame.uses.take();
                if let Some(outer) = session
                    .active
                    .iter()
                    .rev()
                    .find(|outer| outer.id == frame.id)
                {
                    outer.uses.borrow_mut().extend(uses);
                } else {
                    session.owners.insert(frame.id, uses);
                }
            }
            session.suspend_unused();
        });
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct ComponentUse {
    path: &'static str,
    name: Option<&'static str>,
}

pub(super) struct Recording {
    id: SurfaceId,
    life: Weak<Life>,
    uses: RefCell<BTreeSet<ComponentUse>>,
}

pub(super) type Owners = BTreeMap<SurfaceId, BTreeSet<ComponentUse>>;

impl Session {
    pub(super) fn record_use(&mut self, path: &'static str, name: Option<&'static str>) -> bool {
        let Some(frame) = self.active.last() else {
            return false;
        };
        frame.uses.borrow_mut().insert(ComponentUse { path, name });
        true
    }

    fn suspend_unused(&mut self) {
        let mut paths: BTreeSet<_> = self
            .owners
            .values()
            .flat_map(|uses| uses.iter().map(|used| used.path))
            .collect();
        for frame in &self.active {
            paths.extend(frame.uses.borrow().iter().map(|used| used.path));
        }
        for (&path, module) in &mut self.files {
            if !module.unscoped && !paths.contains(path) {
                // Keep lightweight last-good values until session teardown, but
                // release the native subscription and parser while not rendered.
                module.subscription = Subscription::Dormant;
            }
        }
    }

    pub(super) fn affected(&self, updates: &[ReloadUpdate]) -> Vec<SurfaceId> {
        let matches = |uses: &BTreeSet<ComponentUse>| {
            uses.iter().any(|used| {
                updates.iter().any(|update| {
                    update.path == Path::new(used.path)
                        && used.name.is_none_or(|name| {
                            update.components.iter().any(|changed| changed == name)
                        })
                })
            })
        };
        let mut ids: BTreeSet<_> = self
            .owners
            .iter()
            .filter(|(_, uses)| matches(uses))
            .map(|(&id, _)| id)
            .collect();
        for frame in &self.active {
            if matches(&frame.uses.borrow()) {
                ids.insert(frame.id);
            }
        }
        ids.into_iter().collect()
    }
}

impl ReloadReport {
    #[must_use]
    pub fn affects(&self, surface: SurfaceId) -> bool {
        self.affected_surfaces.contains(&surface)
    }
}
