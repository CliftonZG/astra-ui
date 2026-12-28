#![forbid(unsafe_code)]
//! Opt-in SwiftUI-inspired state, focus, and view-lifecycle primitives:
//!
//! - [`FocusState`] (`@FocusState`): reactive enum/key-based focus tracking with [`FocusState::bind_field`].
//! - [`TaskLifecycle`] (`.task(id:)`): declarative view-scoped task start/cancel/restart controller.
//! - [`ChangeObserver`] (`.onChange(of:)`): declarative change detector without manual previous-value boilerplate.
//! - [`StorageBackend`], [`MemoryStorage`], [`FileKeyValueStorage`], [`AppStorage`] (`@AppStorage`),
//!   and [`SceneStorage`] (`@SceneStorage`): reactive `Signal<T>` persistence primitives.
//!
//! All APIs are pure safe Rust (`#![forbid(unsafe_code)]`) and strictly opt-in with zero breaking
//! changes to existing Astra widgets or runtime APIs.

use std::collections::BTreeMap;
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::str::FromStr;
use std::sync::{Arc, Mutex};

use astra_reactive::{ReactiveRuntime, Signal};
use astra_widgets::{View, ViewExt};

// ---------------------------------------------------------------------------
// FocusState (@FocusState)
// ---------------------------------------------------------------------------

/// Reactive focus handle modeled after SwiftUI's `@FocusState`.
///
/// Tracks an optional focused field `F` inside an [`astra_reactive::Signal<Option<F>>`] so
/// views and reactive effects re-evaluate automatically when focus moves or clears.
pub struct FocusState<F: Clone + PartialEq + 'static> {
    signal: Signal<Option<F>>,
}

impl<F: Clone + PartialEq + 'static> Clone for FocusState<F> {
    fn clone(&self) -> Self {
        Self {
            signal: self.signal.clone(),
        }
    }
}

impl<F: Clone + PartialEq + 'static> Default for FocusState<F> {
    fn default() -> Self {
        Self::new()
    }
}

impl<F: Clone + PartialEq + fmt::Debug + 'static> fmt::Debug for FocusState<F> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FocusState")
            .field("focused", &self.signal.get())
            .finish()
    }
}

impl<F: Clone + PartialEq + 'static> FocusState<F> {
    /// Creates a new unfocused [`FocusState`] backed by an isolated [`ReactiveRuntime`].
    #[must_use]
    pub fn new() -> Self {
        let runtime = ReactiveRuntime::new();
        Self::with_runtime(&runtime)
    }

    /// Creates a new unfocused [`FocusState`] attached to `runtime` so effects and memos
    /// in that runtime subscribe to focus changes.
    #[must_use]
    pub fn with_runtime(runtime: &ReactiveRuntime) -> Self {
        Self {
            signal: Signal::new(runtime, None),
        }
    }

    /// Wraps an existing `Signal<Option<F>>` as a [`FocusState`].
    #[must_use]
    pub fn from_signal(signal: Signal<Option<F>>) -> Self {
        Self { signal }
    }

    /// Returns the underlying reactive [`Signal<Option<F>>`].
    #[must_use]
    pub fn signal(&self) -> &Signal<Option<F>> {
        &self.signal
    }

    /// Returns the currently focused field, or `None` if nothing is focused.
    #[must_use]
    pub fn focused(&self) -> Option<F> {
        self.signal.get()
    }

    /// Returns `true` if `field` is currently focused.
    #[must_use]
    pub fn is_focused(&self, field: &F) -> bool {
        self.signal.with(|current| current.as_ref() == Some(field))
    }

    /// Moves focus to `field`, notifying subscribers only if focus actually changed.
    pub fn focus(&self, field: F) {
        self.signal.set_if_changed(Some(field));
    }

    /// Clears focus (`None`), notifying subscribers only if a field was previously focused.
    pub fn clear(&self) {
        self.signal.set_if_changed(None);
    }

    /// Binds `view` to `field`: reflects focus via `.selected(is_focused)` and activates
    /// focus for `field` when clicked/activated.
    #[track_caller]
    #[must_use]
    pub fn bind_field(&self, field: F, view: impl View) -> impl View {
        let focused = self.is_focused(&field);
        let state = self.clone();
        view.selected(focused)
            .on_click(move || state.focus(field.clone()))
    }
}

// ---------------------------------------------------------------------------
// TaskLifecycle (.task(id:))
// ---------------------------------------------------------------------------

/// Declarative view-scoped task lifecycle controller modeled after SwiftUI's `.task(id:)`.
///
/// Tracks the active task identifier so:
/// - First appearance starts the task without invoking `on_cancel`.
/// - Re-renders with an unchanged `id` are no-ops.
/// - Re-renders with a new `id` cancel the previous task before starting the new one.
/// - View disappearance cancels the active task (and is a no-op if already inactive).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskLifecycle<Id: Clone + PartialEq> {
    active_id: Option<Id>,
}

impl<Id: Clone + PartialEq> Default for TaskLifecycle<Id> {
    fn default() -> Self {
        Self::new()
    }
}

impl<Id: Clone + PartialEq> TaskLifecycle<Id> {
    /// Creates an idle [`TaskLifecycle`] with no active task.
    #[must_use]
    pub fn new() -> Self {
        Self { active_id: None }
    }

    /// Synchronizes the lifecycle with the view's current `id`.
    ///
    /// Returns `true` if a task was started (first appear or `id` changed), or `false` if
    /// the same `id` was already active.
    pub fn on_appear_or_id_change(
        &mut self,
        id: Id,
        on_cancel: impl FnOnce(),
        on_start: impl FnOnce(&Id),
    ) -> bool {
        if self.active_id.as_ref() == Some(&id) {
            return false;
        }
        if self.active_id.is_some() {
            on_cancel();
        }
        self.active_id = Some(id);
        if let Some(current) = self.active_id.as_ref() {
            on_start(current);
        }
        true
    }

    /// Cancels the active task (if any) when the view disappears.
    ///
    /// Returns `true` if an active task was cancelled, or `false` if already idle.
    pub fn on_disappear(&mut self, on_cancel: impl FnOnce()) -> bool {
        if self.active_id.take().is_some() {
            on_cancel();
            true
        } else {
            false
        }
    }

    /// Returns `true` while a task is active.
    #[must_use]
    pub fn is_active(&self) -> bool {
        self.active_id.is_some()
    }

    /// Returns a reference to the active task identifier, if any.
    #[must_use]
    pub fn current_id(&self) -> Option<&Id> {
        self.active_id.as_ref()
    }
}

// ---------------------------------------------------------------------------
// ChangeObserver (.onChange(of:))
// ---------------------------------------------------------------------------

/// Declarative change observer modeled after SwiftUI's `.onChange(of:)`.
///
/// Eliminates manual `prev_value` tracking by invoking `on_change(&old, &new)` only when
/// `next` differs from the previously observed value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChangeObserver<T: Clone + PartialEq> {
    previous: Option<T>,
}

impl<T: Clone + PartialEq> Default for ChangeObserver<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T: Clone + PartialEq> ChangeObserver<T> {
    /// Creates an uninitialized observer. The first [`Self::check`] records the baseline
    /// without firing `on_change`.
    #[must_use]
    pub fn new() -> Self {
        Self { previous: None }
    }

    /// Creates an observer seeded with an `initial` baseline so the first divergent
    /// [`Self::check`] fires `on_change(&initial, &next)`.
    #[must_use]
    pub fn with_initial(initial: T) -> Self {
        Self {
            previous: Some(initial),
        }
    }

    /// Observes `next`, calling `on_change(&old, &next)` and returning `true` only when a
    /// previous value existed and differed from `next`.
    pub fn check(&mut self, next: T, on_change: impl FnOnce(&T, &T)) -> bool {
        match &self.previous {
            None => {
                self.previous = Some(next);
                false
            }
            Some(prev) if prev == &next => false,
            Some(prev) => {
                on_change(prev, &next);
                self.previous = Some(next);
                true
            }
        }
    }

    /// Returns the most recently observed value, if any.
    #[must_use]
    pub fn last(&self) -> Option<&T> {
        self.previous.as_ref()
    }

    /// Clears the recorded baseline so the next [`Self::check`] establishes a fresh one.
    pub fn reset(&mut self) {
        self.previous = None;
    }
}

// ---------------------------------------------------------------------------
// StorageBackend + MemoryStorage + FileKeyValueStorage
// ---------------------------------------------------------------------------

/// Key-value persistence backend used by [`AppStorage`] and [`SceneStorage`].
pub trait StorageBackend {
    /// Reads the stored string value for `key`, if present.
    fn get(&self, key: &str) -> Option<String>;

    /// Persists `val` under `key`, replacing any prior value.
    fn set(&self, key: &str, val: &str);
}

impl<B: StorageBackend + ?Sized> StorageBackend for Rc<B> {
    fn get(&self, key: &str) -> Option<String> {
        (**self).get(key)
    }

    fn set(&self, key: &str, val: &str) {
        (**self).set(key, val);
    }
}

impl<B: StorageBackend + ?Sized> StorageBackend for Arc<B> {
    fn get(&self, key: &str) -> Option<String> {
        (**self).get(key)
    }

    fn set(&self, key: &str, val: &str) {
        (**self).set(key, val);
    }
}

/// In-memory [`StorageBackend`] suitable for tests, ephemeral sessions, and previews.
#[derive(Clone, Default, Debug)]
pub struct MemoryStorage {
    entries: Arc<Mutex<BTreeMap<String, String>>>,
}

impl MemoryStorage {
    /// Creates an empty in-memory key-value store.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns the number of stored entries.
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .len()
    }

    /// Returns `true` if no entries are stored.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Removes all stored entries.
    pub fn clear(&self) {
        self.entries
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clear();
    }
}

impl StorageBackend for MemoryStorage {
    fn get(&self, key: &str) -> Option<String> {
        self.entries
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(key)
            .cloned()
    }

    fn set(&self, key: &str, val: &str) {
        self.entries
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(key.to_owned(), val.to_owned());
    }
}

/// Safe `key=value` file-backed [`StorageBackend`] with backslash escaping and atomic-rename flush.
#[derive(Clone, Debug)]
pub struct FileKeyValueStorage {
    path: PathBuf,
    entries: Arc<Mutex<BTreeMap<String, String>>>,
}

impl FileKeyValueStorage {
    /// Opens or initializes a `key=value` persistence file at `path`.
    ///
    /// Missing files are treated as empty stores and created on the first [`StorageBackend::set`].
    #[must_use]
    pub fn new(path: impl Into<PathBuf>) -> Self {
        let path = path.into();
        let initial = load_kv_file(&path);
        Self {
            path,
            entries: Arc::new(Mutex::new(initial)),
        }
    }

    /// Returns the backing file path.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Reloads entries from disk, replacing the in-memory cache.
    pub fn reload(&self) {
        let fresh = load_kv_file(&self.path);
        let mut guard = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        *guard = fresh;
    }
}

impl StorageBackend for FileKeyValueStorage {
    fn get(&self, key: &str) -> Option<String> {
        self.entries
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(key)
            .cloned()
    }

    fn set(&self, key: &str, val: &str) {
        let snapshot = {
            let mut guard = self.entries.lock().unwrap_or_else(|e| e.into_inner());
            guard.insert(key.to_owned(), val.to_owned());
            serialize_kv_map(&guard)
        };
        write_kv_file(&self.path, &snapshot);
    }
}

fn escape_kv(input: &str, escape_eq: bool) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '=' if escape_eq => out.push_str("\\="),
            other => out.push(other),
        }
    }
    out
}

fn unescape_kv(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars();
    while let Some(ch) = chars.next() {
        if ch != '\\' {
            out.push(ch);
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some('\\') => out.push('\\'),
            Some('=') => out.push('='),
            Some(other) => {
                out.push('\\');
                out.push(other);
            }
            None => out.push('\\'),
        }
    }
    out
}

fn split_unescaped_eq(line: &str) -> Option<(&str, &str)> {
    let mut escaped = false;
    for (idx, ch) in line.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        if ch == '\\' {
            escaped = true;
        } else if ch == '=' {
            return Some((&line[..idx], &line[idx + 1..]));
        }
    }
    None
}

fn load_kv_file(path: &Path) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    let Ok(contents) = fs::read_to_string(path) else {
        return map;
    };
    for line in contents.lines() {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some((raw_k, raw_v)) = split_unescaped_eq(line) {
            map.insert(unescape_kv(raw_k), unescape_kv(raw_v));
        }
    }
    map
}

fn serialize_kv_map(map: &BTreeMap<String, String>) -> String {
    let mut out = String::new();
    for (k, v) in map {
        out.push_str(&escape_kv(k, true));
        out.push('=');
        out.push_str(&escape_kv(v, false));
        out.push('\n');
    }
    out
}

fn write_kv_file(path: &Path, contents: &str) {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            let _ = fs::create_dir_all(parent);
        }
    }
    let tmp_name = format!(
        ".{}.tmp.{}",
        path.file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("astra_kv"),
        std::process::id()
    );
    let tmp_path = path.with_file_name(tmp_name);
    if fs::write(&tmp_path, contents).is_ok() && fs::rename(&tmp_path, path).is_ok() {
        return;
    }
    let _ = fs::remove_file(&tmp_path);
    let _ = fs::write(path, contents);
}

// ---------------------------------------------------------------------------
// AppStorage (@AppStorage) & SceneStorage (@SceneStorage)
// ---------------------------------------------------------------------------

/// App-wide persisted reactive state modeled after SwiftUI's `@AppStorage`.
///
/// Initializes a [`Signal<T>`] from `backend` (falling back to `default` when absent or
/// unparseable) and writes through to `backend` on every [`Self::set`] / [`Self::update`].
pub struct AppStorage<T: Clone + PartialEq + ToString + FromStr + 'static> {
    key: String,
    signal: Signal<T>,
    backend: Rc<dyn StorageBackend>,
}

impl<T: Clone + PartialEq + ToString + FromStr + 'static> Clone for AppStorage<T> {
    fn clone(&self) -> Self {
        Self {
            key: self.key.clone(),
            signal: self.signal.clone(),
            backend: Rc::clone(&self.backend),
        }
    }
}

impl<T: Clone + PartialEq + ToString + FromStr + 'static> AppStorage<T> {
    /// Creates an [`AppStorage`] backed by an isolated [`ReactiveRuntime`].
    #[must_use]
    pub fn new(
        key: impl Into<String>,
        default: T,
        backend: impl StorageBackend + 'static,
    ) -> Self {
        let runtime = ReactiveRuntime::new();
        Self::with_runtime(&runtime, key, default, backend)
    }

    /// Creates an [`AppStorage`] attached to `runtime`.
    #[must_use]
    pub fn with_runtime(
        runtime: &ReactiveRuntime,
        key: impl Into<String>,
        default: T,
        backend: impl StorageBackend + 'static,
    ) -> Self {
        Self::with_shared_backend(runtime, key, default, Rc::new(backend))
    }

    /// Creates an [`AppStorage`] attached to `runtime` with a shared [`StorageBackend`].
    #[must_use]
    pub fn with_shared_backend(
        runtime: &ReactiveRuntime,
        key: impl Into<String>,
        default: T,
        backend: Rc<dyn StorageBackend>,
    ) -> Self {
        let key = key.into();
        let initial = backend
            .get(&key)
            .and_then(|raw| raw.parse::<T>().ok())
            .unwrap_or(default);
        Self {
            key,
            signal: Signal::new(runtime, initial),
            backend,
        }
    }

    /// Reads the current value reactively.
    #[must_use]
    pub fn get(&self) -> T {
        self.signal.get()
    }

    /// Persists `val` to the backend and updates the reactive signal if changed.
    pub fn set(&self, val: T) {
        self.backend.set(&self.key, &val.to_string());
        self.signal.set_if_changed(val);
    }

    /// Mutates the current value in place, persists it, and notifies subscribers if changed.
    pub fn update(&self, f: impl FnOnce(&mut T)) {
        let mut next = self.signal.get();
        f(&mut next);
        self.set(next);
    }

    /// Returns the storage key.
    #[must_use]
    pub fn key(&self) -> &str {
        &self.key
    }

    /// Returns the underlying reactive [`Signal<T>`].
    #[must_use]
    pub fn signal(&self) -> &Signal<T> {
        &self.signal
    }
}

/// Per-scene persisted reactive state modeled after SwiftUI's `@SceneStorage`.
///
/// Namespaces keys by `scene_id` (`"scene:{scene_id}:{key}"`) so independent windows or
/// scenes share a [`StorageBackend`] without colliding.
pub struct SceneStorage<T: Clone + PartialEq + ToString + FromStr + 'static> {
    scene_id: String,
    key: String,
    inner: AppStorage<T>,
}

impl<T: Clone + PartialEq + ToString + FromStr + 'static> Clone for SceneStorage<T> {
    fn clone(&self) -> Self {
        Self {
            scene_id: self.scene_id.clone(),
            key: self.key.clone(),
            inner: self.inner.clone(),
        }
    }
}

impl<T: Clone + PartialEq + ToString + FromStr + 'static> SceneStorage<T> {
    /// Creates a [`SceneStorage`] scoped to `scene_id` with an isolated [`ReactiveRuntime`].
    #[must_use]
    pub fn new(
        scene_id: impl Into<String>,
        key: impl Into<String>,
        default: T,
        backend: impl StorageBackend + 'static,
    ) -> Self {
        let runtime = ReactiveRuntime::new();
        Self::with_runtime(&runtime, scene_id, key, default, backend)
    }

    /// Creates a [`SceneStorage`] scoped to `scene_id` and attached to `runtime`.
    #[must_use]
    pub fn with_runtime(
        runtime: &ReactiveRuntime,
        scene_id: impl Into<String>,
        key: impl Into<String>,
        default: T,
        backend: impl StorageBackend + 'static,
    ) -> Self {
        Self::with_shared_backend(runtime, scene_id, key, default, Rc::new(backend))
    }

    /// Creates a [`SceneStorage`] scoped to `scene_id` with a shared [`StorageBackend`].
    #[must_use]
    pub fn with_shared_backend(
        runtime: &ReactiveRuntime,
        scene_id: impl Into<String>,
        key: impl Into<String>,
        default: T,
        backend: Rc<dyn StorageBackend>,
    ) -> Self {
        let scene_id = scene_id.into();
        let key = key.into();
        let scoped_key = format!("scene:{scene_id}:{key}");
        Self {
            scene_id,
            key,
            inner: AppStorage::with_shared_backend(runtime, scoped_key, default, backend),
        }
    }

    /// Reads the current scene-scoped value reactively.
    #[must_use]
    pub fn get(&self) -> T {
        self.inner.get()
    }

    /// Persists `val` under this scene's namespaced key and updates the reactive signal.
    pub fn set(&self, val: T) {
        self.inner.set(val);
    }

    /// Mutates the scene-scoped value in place, persists it, and notifies subscribers.
    pub fn update(&self, f: impl FnOnce(&mut T)) {
        self.inner.update(f);
    }

    /// Returns the scene identifier.
    #[must_use]
    pub fn scene_id(&self) -> &str {
        &self.scene_id
    }

    /// Returns the un-namespaced key name.
    #[must_use]
    pub fn key(&self) -> &str {
        &self.key
    }

    /// Returns the full namespaced key written to the backend (`"scene:{scene_id}:{key}"`).
    #[must_use]
    pub fn storage_key(&self) -> &str {
        self.inner.key()
    }

    /// Returns the underlying reactive [`Signal<T>`].
    #[must_use]
    pub fn signal(&self) -> &Signal<T> {
        self.inner.signal()
    }
}

// ---------------------------------------------------------------------------
// Unit tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use astra_reactive::Effect;
    use astra_widgets::{clear_click_handlers, invoke_click_handler, Button};
    use std::cell::Cell;

    #[derive(Debug, Clone, PartialEq, Eq)]
    enum LoginField {
        Email,
        Password,
    }

    #[test]
    fn focus_state_switches_clears_and_notifies_reactive_effects() {
        let rt = ReactiveRuntime::new();
        let scope = rt.create_scope(None);
        let focus = FocusState::<LoginField>::with_runtime(&rt);

        let notifications = Rc::new(Cell::new(0u32));
        let focus_c = focus.clone();
        let notif_c = Rc::clone(&notifications);
        let _eff = Effect::new(&rt, scope, move || {
            let _ = focus_c.focused();
            notif_c.set(notif_c.get() + 1);
        });

        assert_eq!(focus.focused(), None);
        assert!(!focus.is_focused(&LoginField::Email));
        assert_eq!(notifications.get(), 1);

        focus.focus(LoginField::Email);
        assert_eq!(focus.focused(), Some(LoginField::Email));
        assert!(focus.is_focused(&LoginField::Email));
        assert!(!focus.is_focused(&LoginField::Password));
        assert_eq!(notifications.get(), 2);

        // Redundant focus on the same field does not re-notify.
        focus.focus(LoginField::Email);
        assert_eq!(notifications.get(), 2);

        focus.focus(LoginField::Password);
        assert!(focus.is_focused(&LoginField::Password));
        assert_eq!(notifications.get(), 3);

        focus.clear();
        assert_eq!(focus.focused(), None);
        assert_eq!(notifications.get(), 4);

        // Redundant clear does not re-notify.
        focus.clear();
        assert_eq!(notifications.get(), 4);
    }

    #[test]
    fn focus_state_bind_field_marks_selected_and_focuses_on_click() {
        clear_click_handlers();
        let focus = FocusState::<LoginField>::new();

        let mut next_id = 1;
        let email_node = focus
            .bind_field(LoginField::Email, Button::new("Email"))
            .into_node(&mut next_id);
        assert_eq!(email_node.modifiers.selected, Some(false));
        let action_id = email_node
            .modifiers
            .on_click
            .expect("bind_field attaches click focus action");

        assert!(invoke_click_handler(&action_id));
        assert_eq!(focus.focused(), Some(LoginField::Email));

        let rebuilt = focus
            .bind_field(LoginField::Email, Button::new("Email"))
            .into_node(&mut next_id);
        assert_eq!(rebuilt.modifiers.selected, Some(true));
        clear_click_handlers();
    }

    #[test]
    fn task_lifecycle_handles_appear_id_change_dedup_and_disappear() {
        let mut lifecycle = TaskLifecycle::<String>::new();
        let events: std::cell::RefCell<Vec<String>> = std::cell::RefCell::new(Vec::new());

        assert!(!lifecycle.is_active());
        assert_eq!(lifecycle.current_id(), None);

        // First appear starts without cancelling.
        let started = lifecycle.on_appear_or_id_change(
            "user-1".to_owned(),
            || events.borrow_mut().push("cancel".to_owned()),
            |id| events.borrow_mut().push(format!("start:{id}")),
        );
        assert!(started);
        assert!(lifecycle.is_active());
        assert_eq!(lifecycle.current_id().map(String::as_str), Some("user-1"));

        // Same ID is a no-op.
        let restarted = lifecycle.on_appear_or_id_change(
            "user-1".to_owned(),
            || events.borrow_mut().push("cancel".to_owned()),
            |id| events.borrow_mut().push(format!("start:{id}")),
        );
        assert!(!restarted);

        // Different ID cancels previous then starts new.
        let switched = lifecycle.on_appear_or_id_change(
            "user-2".to_owned(),
            || events.borrow_mut().push("cancel".to_owned()),
            |id| events.borrow_mut().push(format!("start:{id}")),
        );
        assert!(switched);
        assert_eq!(lifecycle.current_id().map(String::as_str), Some("user-2"));

        // Disappear cancels once; repeated disappear is a no-op.
        assert!(lifecycle.on_disappear(|| events.borrow_mut().push("cancel".to_owned())));
        assert!(!lifecycle.is_active());
        assert!(!lifecycle.on_disappear(|| events.borrow_mut().push("cancel".to_owned())));

        assert_eq!(
            *events.borrow(),
            vec!["start:user-1", "cancel", "start:user-2", "cancel"]
        );
    }

    #[test]
    fn change_observer_deduplicates_and_tracks_previous_values() {
        let mut observer = ChangeObserver::<i32>::new();
        let mut changes = Vec::new();

        // Baseline observation does not fire.
        assert!(!observer.check(10, |old, new| changes.push((*old, *new))));
        assert_eq!(observer.last(), Some(&10));

        // Equal value is deduplicated.
        assert!(!observer.check(10, |old, new| changes.push((*old, *new))));

        // Divergent values fire with exact (old, new) pairs.
        assert!(observer.check(20, |old, new| changes.push((*old, *new))));
        assert!(!observer.check(20, |old, new| changes.push((*old, *new))));
        assert!(observer.check(35, |old, new| changes.push((*old, *new))));

        assert_eq!(changes, vec![(10, 20), (20, 35)]);
    }

    #[test]
    fn change_observer_with_initial_fires_on_first_divergent_value() {
        let mut observer = ChangeObserver::with_initial("light".to_owned());
        let mut seen = None;

        assert!(!observer.check("light".to_owned(), |_, _| panic!("should not fire")));
        assert!(observer.check("dark".to_owned(), |old, new| {
            seen = Some((old.clone(), new.clone()));
        }));
        assert_eq!(seen, Some(("light".to_owned(), "dark".to_owned())));

        observer.reset();
        assert_eq!(observer.last(), None);
        assert!(!observer.check("system".to_owned(), |_, _| panic!("baseline after reset")));
    }

    #[test]
    fn app_storage_round_trips_with_memory_and_syncs_signal() {
        let rt = ReactiveRuntime::new();
        let scope = rt.create_scope(None);
        let backend = MemoryStorage::new();

        let count = AppStorage::with_runtime(&rt, "launch_count", 1u32, backend.clone());
        let seen = Rc::new(Cell::new(0u32));
        let sig = count.signal().clone();
        let seen_c = Rc::clone(&seen);
        let _eff = Effect::new(&rt, scope, move || {
            seen_c.set(sig.get());
        });

        assert_eq!(count.get(), 1);
        assert_eq!(seen.get(), 1);

        count.set(7);
        assert_eq!(count.get(), 7);
        assert_eq!(seen.get(), 7);
        assert_eq!(backend.get("launch_count").as_deref(), Some("7"));

        // New AppStorage instance hydrates the persisted value instead of the default.
        let reloaded = AppStorage::new("launch_count", 1u32, backend);
        assert_eq!(reloaded.get(), 7);
    }

    #[test]
    fn scene_storage_isolates_scenes_on_shared_backend() {
        let backend = MemoryStorage::new();
        let win_a = SceneStorage::new("window-a", "selected_tab", 0usize, backend.clone());
        let win_b = SceneStorage::new("window-b", "selected_tab", 0usize, backend.clone());

        win_a.set(2);
        win_b.set(5);

        assert_eq!(win_a.storage_key(), "scene:window-a:selected_tab");
        assert_eq!(win_b.storage_key(), "scene:window-b:selected_tab");
        assert_eq!(win_a.get(), 2);
        assert_eq!(win_b.get(), 5);

        // Reloading each scene recovers its own isolated value.
        let win_a_reloaded = SceneStorage::new("window-a", "selected_tab", 0usize, backend.clone());
        let win_b_reloaded = SceneStorage::new("window-b", "selected_tab", 0usize, backend);
        assert_eq!(win_a_reloaded.get(), 2);
        assert_eq!(win_b_reloaded.get(), 5);
    }

    #[test]
    fn file_key_value_storage_persists_and_escapes_special_characters() {
        let dir = std::env::temp_dir().join(format!(
            "astra_swiftui_state_test_{}",
            std::process::id()
        ));
        let path = dir.join("prefs.kv");
        let _ = fs::remove_dir_all(&dir);

        {
            let store = FileKeyValueStorage::new(&path);
            let theme = AppStorage::new("ui.theme", "light".to_owned(), store.clone());
            let note = AppStorage::new("note=draft", String::new(), store);

            theme.set("dark".to_owned());
            note.set("line1\nline2=ok\\done".to_owned());
        }

        // Fresh FileKeyValueStorage reads back from disk losslessly.
        let reopened = FileKeyValueStorage::new(&path);
        let theme = AppStorage::new("ui.theme", "light".to_owned(), reopened.clone());
        let note = AppStorage::new("note=draft", String::new(), reopened);

        assert_eq!(theme.get(), "dark");
        assert_eq!(note.get(), "line1\nline2=ok\\done");

        let _ = fs::remove_dir_all(&dir);
    }
}
