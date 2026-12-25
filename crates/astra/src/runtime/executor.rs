//! Lightweight `std` foreground/background task executor with a bounded lazy worker pool,
//! cooperative [`CancelToken`]s, and coalesced [`AtomicBool`] wake notifications (zero `tokio`).
//!
//! Offloads blocking I/O, indexing, git commands, and parsing off the UI thread and delivers
//! completions into a non-blocking foreground queue while firing at most one wake callback
//! (`winit::event_loop::EventLoopProxy::send_event(())`) per drain cycle.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;

type UiTask = Box<dyn FnOnce() + Send + 'static>;
type BgJob = Box<dyn FnOnce() + Send + 'static>;
type WakerFn = Arc<dyn Fn() + Send + Sync + 'static>;

/// Cooperative cancellation handle returned by [`TaskExecutor::spawn_cancellable`].
#[derive(Debug, Clone, Default)]
pub struct CancelToken {
    cancelled: Arc<AtomicBool>,
}

impl CancelToken {
    /// Creates an active (non-cancelled) token.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Signals cancellation; queued or in-flight work and its UI callback will be skipped.
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::Release);
    }

    /// Returns `true` after [`Self::cancel`] has been called.
    #[must_use]
    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::Acquire)
    }
}

struct WorkerPool {
    job_tx: Sender<BgJob>,
    job_rx: Arc<Mutex<Receiver<BgJob>>>,
    max_workers: usize,
    spawned_workers: AtomicUsize,
}

impl WorkerPool {
    fn new(max_workers: usize) -> Self {
        let (job_tx, job_rx) = mpsc::channel();
        Self {
            job_tx,
            job_rx: Arc::new(Mutex::new(job_rx)),
            max_workers: max_workers.max(1),
            spawned_workers: AtomicUsize::new(0),
        }
    }

    fn submit(&self, job: BgJob) {
        let _ = self.job_tx.send(job);
        let cur = self.spawned_workers.load(Ordering::Acquire);
        if cur < self.max_workers
            && self
                .spawned_workers
                .compare_exchange(cur, cur + 1, Ordering::AcqRel, Ordering::Acquire)
                .is_ok()
        {
            let rx = Arc::clone(&self.job_rx);
            let _ = thread::Builder::new()
                .name(format!("astra-worker-{}", cur + 1))
                .spawn(move || loop {
                    let next = {
                        let Ok(guard) = rx.lock() else { break };
                        guard.recv().ok()
                    };
                    let Some(task) = next else { break };
                    task();
                });
        }
    }

    fn worker_count(&self) -> usize {
        self.spawned_workers.load(Ordering::Acquire)
    }
}

/// Non-blocking foreground/background executor bound to a UI event loop.
#[derive(Clone)]
pub struct TaskExecutor {
    tx: Sender<UiTask>,
    rx: Arc<Mutex<Receiver<UiTask>>>,
    waker: Option<WakerFn>,
    wake_pending: Arc<AtomicBool>,
    pool: Arc<WorkerPool>,
}

impl Default for TaskExecutor {
    fn default() -> Self {
        Self::new()
    }
}

fn default_worker_cap() -> usize {
    thread::available_parallelism()
        .map_or(4, |n| n.get().clamp(2, 8))
}

impl TaskExecutor {
    /// Creates a new executor with a default bounded lazy worker pool and no wake callback.
    #[must_use]
    pub fn new() -> Self {
        Self::with_max_workers(default_worker_cap())
    }

    /// Creates a new executor whose background worker pool is capped at `max_workers` threads.
    #[must_use]
    pub fn with_max_workers(max_workers: usize) -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            tx,
            rx: Arc::new(Mutex::new(rx)),
            waker: None,
            wake_pending: Arc::new(AtomicBool::new(false)),
            pool: Arc::new(WorkerPool::new(max_workers)),
        }
    }

    /// Attaches a coalesced wake callback invoked at most once per [`Self::drain_foreground`] cycle.
    #[must_use]
    pub fn with_waker(mut self, waker: impl Fn() + Send + Sync + 'static) -> Self {
        self.waker = Some(Arc::new(waker));
        self
    }

    /// Returns the number of background worker threads lazily started so far.
    #[must_use]
    pub fn spawned_worker_count(&self) -> usize {
        self.pool.worker_count()
    }

    fn notify_waker(waker: &Option<WakerFn>, wake_pending: &AtomicBool) {
        if let Some(ref wake) = waker {
            if !wake_pending.swap(true, Ordering::AcqRel) {
                wake();
            }
        }
    }

    /// Schedules a closure to run on the foreground UI thread on the next [`Self::drain_foreground`].
    pub fn spawn_foreground(&self, task: impl FnOnce() + Send + 'static) {
        let _ = self.tx.send(Box::new(task));
        Self::notify_waker(&self.waker, &self.wake_pending);
    }

    /// Runs `work` on the bounded background worker pool and schedules `on_ui(result)` on the foreground queue.
    pub fn spawn_background<T, W, C>(&self, work: W, on_ui: C)
    where
        T: Send + 'static,
        W: FnOnce() -> T + Send + 'static,
        C: FnOnce(T) + Send + 'static,
    {
        let tx = self.tx.clone();
        let waker = self.waker.clone();
        let wake_pending = Arc::clone(&self.wake_pending);
        self.pool.submit(Box::new(move || {
            let value = work();
            let _ = tx.send(Box::new(move || on_ui(value)));
            Self::notify_waker(&waker, &wake_pending);
        }));
    }

    /// Runs cooperative cancellable `work` on the bounded worker pool, returning a [`CancelToken`].
    ///
    /// If cancelled before dequeuing, `work` is skipped; if cancelled before UI delivery, `on_ui` is skipped.
    #[must_use]
    pub fn spawn_cancellable<T, W, C>(&self, work: W, on_ui: C) -> CancelToken
    where
        T: Send + 'static,
        W: FnOnce(CancelToken) -> T + Send + 'static,
        C: FnOnce(T) + Send + 'static,
    {
        let token = CancelToken::new();
        let work_tok = token.clone();
        let ui_tok = token.clone();
        let tx = self.tx.clone();
        let waker = self.waker.clone();
        let wake_pending = Arc::clone(&self.wake_pending);
        self.pool.submit(Box::new(move || {
            if work_tok.is_cancelled() {
                return;
            }
            let value = work(work_tok);
            if ui_tok.is_cancelled() {
                return;
            }
            let _ = tx.send(Box::new(move || {
                if !ui_tok.is_cancelled() {
                    on_ui(value);
                }
            }));
            Self::notify_waker(&waker, &wake_pending);
        }));
        token
    }

    /// Drains and executes all queued foreground tasks without blocking, resetting the coalesced
    /// wake latch before draining so concurrent completions can never lose a wakeup.
    pub fn drain_foreground(&self) -> usize {
        self.wake_pending.store(false, Ordering::SeqCst);
        let mut ran = 0usize;
        loop {
            let next = match self.rx.lock() {
                Ok(rx) => rx.try_recv().ok(),
                Err(_) => break,
            };
            let Some(task) = next else { break };
            task();
            ran += 1;
        }
        ran
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn background_work_wakes_and_delivers_result_on_foreground_drain() {
        let wakes = Arc::new(AtomicUsize::new(0));
        let wakes_cb = Arc::clone(&wakes);
        let exec = TaskExecutor::with_max_workers(2).with_waker(move || {
            wakes_cb.fetch_add(1, Ordering::SeqCst);
        });

        let done = Arc::new(AtomicBool::new(false));
        let result = Arc::new(Mutex::new(0usize));
        let done_cb = Arc::clone(&done);
        let res_cb = Arc::clone(&result);

        exec.spawn_background(
            || (1..=100).sum::<usize>(),
            move |sum| {
                *res_cb.lock().expect("lock") = sum;
                done_cb.store(true, Ordering::SeqCst);
            },
        );

        for _ in 0..100 {
            exec.drain_foreground();
            if done.load(Ordering::SeqCst) {
                break;
            }
            thread::sleep(Duration::from_millis(5));
        }

        assert!(done.load(Ordering::SeqCst));
        assert_eq!(*result.lock().expect("lock"), 5050);
        assert!(wakes.load(Ordering::SeqCst) >= 1);
        assert!(exec.spawned_worker_count() <= 2);
        assert_eq!(exec.drain_foreground(), 0);
    }

    #[test]
    fn foreground_queue_preserves_fifo_order_and_coalesces_wakes() {
        let wakes = Arc::new(AtomicUsize::new(0));
        let w = Arc::clone(&wakes);
        let exec = TaskExecutor::new().with_waker(move || {
            w.fetch_add(1, Ordering::SeqCst);
        });
        let log = Arc::new(Mutex::new(Vec::<u32>::new()));
        for i in 1..=10 {
            let l = Arc::clone(&log);
            exec.spawn_foreground(move || l.lock().expect("lock").push(i));
        }
        assert_eq!(wakes.load(Ordering::SeqCst), 1, "10 queued tasks coalesce to 1 wakeup");
        assert_eq!(exec.drain_foreground(), 10);
        assert_eq!(*log.lock().expect("lock"), (1..=10).collect::<Vec<_>>());
        // Next enqueue after drain fires a fresh wakeup.
        exec.spawn_foreground(|| {});
        assert_eq!(wakes.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn cancellable_task_skips_ui_callback_when_cancelled() {
        let exec = TaskExecutor::with_max_workers(1);
        let ui_ran = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&ui_ran);
        let tok = exec.spawn_cancellable(
            |t| {
                for _ in 0..20 {
                    if t.is_cancelled() {
                        return 0;
                    }
                    thread::sleep(Duration::from_millis(2));
                }
                42
            },
            move |_| {
                flag.store(true, Ordering::SeqCst);
            },
        );
        tok.cancel();
        thread::sleep(Duration::from_millis(30));
        exec.drain_foreground();
        assert!(!ui_ran.load(Ordering::SeqCst), "cancelled callback must not run");
    }
}
