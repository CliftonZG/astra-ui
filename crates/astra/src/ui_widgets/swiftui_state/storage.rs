use astra_reactive::{ReactiveRuntime, Signal};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::str::FromStr;
use std::sync::{Arc, Mutex};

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

