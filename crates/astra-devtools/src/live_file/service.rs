//! One native watcher and one serial dispatcher for all live files in the process.
use notify::{Event, RecommendedWatcher, RecursiveMode, Watcher};
use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{mpsc, Arc, Mutex, Weak};
use std::time::{Duration, Instant};

type Callback = Box<dyn Fn(&Path, Result<&str, String>, Instant) + Send>;

enum Message {
    Add(PathBuf, Callback, mpsc::Sender<io::Result<u64>>),
    Remove(PathBuf, u64),
    Event(notify::Result<Event>),
    Stop,
}

struct Service(mpsc::Sender<Message>);

impl Service {
    fn shared() -> io::Result<Arc<Self>> {
        static CURRENT: Mutex<Weak<Service>> = Mutex::new(Weak::new());
        let mut current = CURRENT.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(service) = current.upgrade() {
            return Ok(service);
        }
        let (tx, rx) = mpsc::channel();
        let events = tx.clone();
        let watcher = notify::recommended_watcher(move |event| {
            let _ = events.send(Message::Event(event));
        })
        .map_err(io::Error::other)?;
        std::thread::Builder::new()
            .name("astra-live".into())
            .spawn(move || dispatch(watcher, rx))?;
        let service = Arc::new(Self(tx));
        *current = Arc::downgrade(&service);
        Ok(service)
    }
}

impl Drop for Service {
    fn drop(&mut self) {
        let _ = self.0.send(Message::Stop);
    }
}

pub(super) struct Subscription {
    service: Arc<Service>,
    path: PathBuf,
    id: u64,
}

impl Drop for Subscription {
    fn drop(&mut self) {
        let _ = self
            .service
            .0
            .send(Message::Remove(self.path.clone(), self.id));
    }
}

pub(super) fn subscribe(
    path: &Path,
    callback: impl Fn(&Path, Result<&str, String>, Instant) + Send + 'static,
) -> io::Result<Subscription> {
    let absolute = std::path::absolute(path)?;
    let name = absolute
        .file_name()
        .ok_or_else(|| io::Error::other("expected file name"))?;
    let parent = absolute
        .parent()
        .ok_or_else(|| io::Error::other("expected parent directory"))?;
    let path = parent.canonicalize()?.join(name);
    let service = Service::shared()?;
    let (reply, ready) = mpsc::channel();
    service
        .0
        .send(Message::Add(path.clone(), Box::new(callback), reply))
        .map_err(|_| io::Error::other("watcher stopped"))?;
    let id = ready.recv().map_err(io::Error::other)??;
    Ok(Subscription { service, path, id })
}

#[derive(Default)]
struct File {
    listeners: BTreeMap<u64, Callback>,
    previous: Option<Result<String, String>>,
}

impl File {
    fn refresh(&mut self, path: &Path, added: Option<u64>, noticed_at: Instant) {
        let source = std::fs::read_to_string(path).map_err(|e| e.to_string());
        let changed = self.previous.as_ref() != Some(&source);
        for (&id, callback) in &self.listeners {
            if changed || Some(id) == added {
                callback(path, source.as_deref().map_err(Clone::clone), noticed_at);
            }
        }
        self.previous = Some(source);
    }
}

fn dispatch(mut watcher: RecommendedWatcher, rx: mpsc::Receiver<Message>) {
    let mut files = BTreeMap::<PathBuf, File>::new();
    let mut id = 0;
    let mut dirty = BTreeSet::<PathBuf>::new();
    let mut changed_at = BTreeMap::<PathBuf, Instant>::new();
    let mut deadline: Option<Instant> = None;
    loop {
        // Editors often truncate, write and rename in a single save. Batch those
        // notifications, and block indefinitely when there is no pending work.
        let message = if let Some(until) = deadline {
            let remaining = until.saturating_duration_since(Instant::now());
            let event = if remaining.is_zero() {
                Err(mpsc::RecvTimeoutError::Timeout)
            } else {
                rx.recv_timeout(remaining)
            };
            match event {
                Ok(event) => event,
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    for path in std::mem::take(&mut dirty) {
                        let noticed_at = changed_at.remove(&path).unwrap_or_else(Instant::now);
                        if let Some(file) = files.get_mut(&path) {
                            file.refresh(&path, None, noticed_at);
                        }
                    }
                    deadline = None;
                    continue;
                }
            }
        } else {
            let Ok(event) = rx.recv() else { break };
            event
        };
        match message {
            Message::Add(path, callback, reply) => {
                let Some(dir) = path.parent() else {
                    let _ = reply.send(Err(io::Error::other("expected parent directory")));
                    continue;
                };
                if !files.keys().any(|p| p.parent() == Some(dir)) {
                    // FSEvents restarts its stream on each directory change. A
                    // single reconciliation covers saves in the restart gap.
                    #[cfg(target_os = "macos")]
                    for existing in files.keys() {
                        dirty.insert(existing.clone());
                        changed_at
                            .entry(existing.clone())
                            .or_insert_with(Instant::now);
                    }
                    if let Err(error) = watcher.watch(dir, RecursiveMode::NonRecursive) {
                        let _ = reply.send(Err(io::Error::other(error)));
                        deadline = Some(Instant::now() + Duration::from_millis(25));
                        continue;
                    }
                }
                id += 1;
                let file = files.entry(path.clone()).or_default();
                file.listeners.insert(id, callback);
                let _ = reply.send(Ok(id));
                file.refresh(&path, Some(id), Instant::now());
            }
            Message::Remove(path, id) => {
                if let Some(file) = files.get_mut(&path) {
                    file.listeners.remove(&id);
                    if file.listeners.is_empty() {
                        files.remove(&path);
                        changed_at.remove(&path);
                    }
                }
                if !files.keys().any(|p| p.parent() == path.parent()) {
                    #[cfg(target_os = "macos")]
                    for existing in files.keys() {
                        dirty.insert(existing.clone());
                        changed_at
                            .entry(existing.clone())
                            .or_insert_with(Instant::now);
                    }
                    if let Some(dir) = path.parent() {
                        if let Err(e) = watcher.unwatch(dir) {
                            eprintln!("[astra] unwatch: {e}");
                        }
                    }
                }
            }
            Message::Event(Ok(event)) if !event.kind.is_access() => {
                for path in files.keys() {
                    if event.need_rescan()
                        || event
                            .paths
                            .iter()
                            .any(|p| p == path || path.parent() == Some(p))
                    {
                        dirty.insert(path.clone());
                        changed_at.entry(path.clone()).or_insert_with(Instant::now);
                    }
                }
            }
            Message::Event(Err(error)) => {
                eprintln!("[astra] filesystem notification: {error}");
                for existing in files.keys() {
                    dirty.insert(existing.clone());
                    changed_at
                        .entry(existing.clone())
                        .or_insert_with(Instant::now);
                }
            }
            Message::Event(_) => {}
            Message::Stop => break,
        }
        if !dirty.is_empty() && deadline.is_none() {
            deadline = Some(Instant::now() + Duration::from_millis(25));
        }
    }
}
