use super::*;
use std::fs;
use std::path::PathBuf;

const CODE: &str = "#[component] fn first() { let gap = 4.0; }\n\
                    #[component] fn second() { let gap = 8.0; }";

struct Fixture {
    root: PathBuf,
    _guard: HotReload,
}

impl Fixture {
    fn new(name: &str) -> Self {
        let root =
            std::env::temp_dir().join(format!("astra-surface-unit-{name}-{}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("view.rs"), CODE).unwrap();
        fs::write(root.join("other.rs"), CODE).unwrap();
        let checkout = root.clone();
        let guard = HotReload::install_with_paths(|| {}, move |path| checkout.join(path)).unwrap();
        Self {
            root,
            _guard: guard,
        }
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.root).unwrap();
    }
}

fn used(name: &'static str) {
    HotReload::component_named("view.rs", CODE, name);
}

fn affected(name: &str) -> Vec<SurfaceId> {
    SESSION.with_borrow(|session| {
        session.as_ref().unwrap().affected(&[ReloadUpdate {
            path: "view.rs".into(),
            components: vec![name.into()],
        }])
    })
}

fn watching(path: &str) -> bool {
    SESSION.with_borrow(|session| {
        matches!(
            session.as_ref().unwrap().files[path].subscription,
            Subscription::Watching(_)
        )
    })
}

#[test]
fn nested_surfaces_record_only_their_own_builders() {
    let _fixture = Fixture::new("nested");
    let outer = ReloadSurface::default();
    let inner = ReloadSurface::default();
    {
        let _outer = outer.begin_render();
        used("first");
        {
            let _inner = inner.begin_render();
            used("second");
        }
    }
    assert_eq!(affected("first"), [outer.id()]);
    assert_eq!(affected("second"), [inner.id()]);
    drop(inner);
    assert!(watching("view.rs"));
    drop(outer);
    assert!(!watching("view.rs"));
}

#[test]
fn nested_scopes_for_one_surface_merge_before_replacing_dependencies() {
    let _fixture = Fixture::new("same-owner");
    let host = ReloadSurface::default();
    {
        let _outer = host.begin_render();
        used("first");
        {
            let _inner = host.begin_render();
            used("second");
        }
    }
    assert_eq!(affected("first"), [host.id()]);
    assert_eq!(affected("second"), [host.id()]);
    {
        let _scope = host.begin_render();
        used("first");
    }
    assert_eq!(affected("first"), [host.id()]);
    assert!(affected("second").is_empty());
    {
        let _empty_frame = host.begin_render();
    }
    assert!(!watching("view.rs"));
}

#[test]
fn a_panicking_builder_preserves_previous_dependencies_and_releases_new_subscriptions() {
    let _fixture = Fixture::new("unwind");
    let host = ReloadSurface::default();
    {
        let _scope = host.begin_render();
        used("first");
    }
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let _scope = host.begin_render();
        used("second");
        HotReload::component_named("other.rs", CODE, "second");
        panic!("builder failed");
    }));
    assert!(result.is_err());
    assert_eq!(affected("first"), [host.id()]);
    assert!(affected("second").is_empty());
    assert!(watching("view.rs"));
    assert!(!watching("other.rs"));
}

#[test]
fn an_owned_scope_cannot_resurrect_a_dropped_host() {
    let _fixture = Fixture::new("dropped");
    let host = ReloadSurface::default();
    let scope = host.begin_render();
    used("first");
    drop(host);
    assert!(affected("first").is_empty());
    assert!(!watching("view.rs"));
    drop(scope);
    assert!(affected("first").is_empty());
    assert!(!watching("view.rs"));
}

#[test]
fn a_scope_from_an_old_session_cannot_commit_into_a_new_session() {
    let root = std::env::temp_dir().join(format!("astra-surface-session-{}", std::process::id()));
    fs::create_dir_all(&root).unwrap();
    fs::write(root.join("view.rs"), CODE).unwrap();
    let install = || {
        let root = root.clone();
        HotReload::install_with_paths(|| {}, move |path| root.join(path)).unwrap()
    };
    let first_session = install();
    let host = ReloadSurface::default();
    let old_scope = host.begin_render();
    used("first");
    drop(first_session);
    let next_session = install();
    let next_scope = host.begin_render();
    used("second");
    drop(old_scope);
    drop(next_scope);
    assert!(affected("first").is_empty());
    assert_eq!(affected("second"), [host.id()]);
    drop(next_session);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn unscoped_legacy_calls_remain_watched_for_the_session() {
    let _fixture = Fixture::new("legacy");
    used("first");
    let host = ReloadSurface::default();
    {
        let _scope = host.begin_render();
        used("first");
    }
    drop(host);
    assert!(affected("first").is_empty());
    assert!(watching("view.rs"));
}
