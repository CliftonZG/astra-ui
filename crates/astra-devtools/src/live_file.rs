//! Development-time reload for a typed view definition. State lives in the host.
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Instant;
mod service;

/// Watches one small UTF-8 source file. Parsing happens off the UI thread.
/// `wake` should enqueue a UI event; call [`Self::take`] there to apply the edit.
/// Subscriptions share one native watcher. Only the latest result is retained.
///
/// ```
/// use astra_devtools::LiveFile;
/// let mut edits = LiveFile::watch("Cargo.toml", |s| Ok::<_, String>(s.len()), || {})?;
/// if let Some(Ok(bytes)) = edits.take() {
///     println!("manifest size: {bytes}");
/// }
/// # Ok::<(), std::io::Error>(())
/// ```
type PendingRead<T> = Arc<Mutex<Option<(Result<T, String>, Instant)>>>;

pub struct LiveFile<T> {
    pending: PendingRead<T>,
    _subscription: service::Subscription,
}

#[test]
fn listeners_share_a_worker_and_unsubscribe_independently() {
    use std::{fs, sync::mpsc, time::Duration};
    let dir = std::env::temp_dir().join(format!("astra-shared-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join("view.rs");
    fs::write(&path, "first").unwrap();
    let subscribe = || {
        let (send, rx) = mpsc::channel();
        let mut file = LiveFile::watch(
            &path,
            |s| Ok::<_, String>((std::thread::current().id(), s.to_owned())),
            move || {
                let _ = send.send(());
            },
        )
        .unwrap();
        move || {
            rx.recv_timeout(Duration::from_secs(3)).unwrap();
            file.take().unwrap().unwrap()
        }
    };
    let mut first = subscribe();
    let mut second = subscribe();
    assert_eq!(first(), second());
    let replacement = dir.join("replacement");
    fs::write(&replacement, "updated").unwrap();
    fs::rename(&replacement, &path).unwrap();
    assert_eq!(first().1, "updated");
    assert_eq!(second().1, "updated");
    drop(first);
    fs::write(&path, "final").unwrap();
    assert_eq!(second().1, "final");
    drop(second);
    fs::remove_dir_all(dir).unwrap();
}

impl<T: Send + 'static> LiveFile<T> {
    /// Reads immediately, then waits for native directory notifications.
    /// Reopening by path handles editors that save via atomic replacement.
    pub fn watch<E: std::fmt::Display>(
        path: impl Into<PathBuf>,
        parse: impl Fn(&str) -> Result<T, E> + Send + 'static,
        wake: impl Fn() + Send + 'static,
    ) -> std::io::Result<Self> {
        let path = path.into();
        let pending = Arc::new(Mutex::new(None));
        let output = pending.clone();
        let subscription = service::subscribe(&path, move |path, source, noticed_at| {
            let edit = source
                .and_then(|text| parse(text).map_err(|e| e.to_string()))
                .map_err(|e| format!("{}: {e}", path.display()));
            // Only wake when transitioning from empty to pending; newer saves
            // refresh the timestamp to match the content that will be applied.
            let mut slot = output.lock().unwrap_or_else(|e| e.into_inner());
            let notify = slot.is_none();
            *slot = Some((edit, noticed_at));
            drop(slot);
            if notify {
                wake();
            }
        })?;
        Ok(Self {
            pending,
            _subscription: subscription,
        })
    }

    /// Consume the latest edit once. Keep the current view on errors.
    pub fn take(&mut self) -> Option<Result<T, String>> {
        self.take_stamped().map(|(edit, _)| edit)
    }

    /// Consume the latest edit along with when the watcher first observed the change.
    pub(crate) fn take_stamped(&mut self) -> Option<(Result<T, String>, Instant)> {
        self.pending
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take()
    }
}

#[test]
fn missing_file_recovers_and_unchanged_content_does_not_wake_the_host() {
    use std::sync::mpsc;
    use std::time::Duration;
    let path = std::env::temp_dir().join(format!("astra-live-{}.txt", std::process::id()));
    let (send, events) = mpsc::channel();
    let mut file =
        LiveFile::watch(&path, |s| s.parse::<u32>(), move || send.send(()).unwrap()).unwrap();
    let next = |file: &mut LiveFile<u32>| {
        events.recv_timeout(Duration::from_secs(3)).unwrap();
        file.take().unwrap()
    };
    assert!(next(&mut file).is_err());
    std::fs::write(&path, "12").unwrap();
    assert_eq!(next(&mut file), Ok(12));
    std::fs::write(&path, "12").unwrap();
    assert_eq!(
        events.recv_timeout(Duration::from_millis(400)),
        Err(mpsc::RecvTimeoutError::Timeout)
    );
    drop(file);
    assert!(matches!(
        events.recv_timeout(Duration::from_secs(3)),
        Err(mpsc::RecvTimeoutError::Disconnected)
    ));
    std::fs::remove_file(path).unwrap();
}
