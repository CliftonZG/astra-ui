//! Lightweight `std` foreground/background task executor (zero `tokio` bloat).
//!
//! Offloads blocking I/O, indexing, and parsing off the UI thread and delivers completions
//! into a non-blocking foreground queue while firing an optional wake callback (e.g.
//! `winit::event_loop::EventLoopProxy::send_event(())`).

use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;

type UiTask = Box<dyn FnOnce() + Send + 'static>;
type WakerFn = Arc<dyn Fn() + Send + Sync + 'static>;

/// Non-blocking foreground/background executor bound to a UI event loop.
#[derive(Clone)]
pub struct TaskExecutor {
    tx: Sender<UiTask>,
    rx: Arc<Mutex<Receiver<UiTask>>>,
    waker: Option<WakerFn>,
}

impl Default for TaskExecutor {
    fn default() -> Self {
        Self::new()
    }
}

impl TaskExecutor {
    /// Creates a new executor with no wake callback attached.
    #[must_use]
    pub fn new() -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            tx,
            rx: Arc::new(Mutex::new(rx)),
            waker: None,
        }
    }

    /// Attaches a wake callback invoked whenever a background task queues a UI completion.
    #[must_use]
    pub fn with_waker(mut self, waker: impl Fn() + Send + Sync + 'static) -> Self {
        self.waker = Some(Arc::new(waker));
        self
    }

    /// Schedules a closure to run on the foreground UI thread on the next [`Self::drain_foreground`].
    pub fn spawn_foreground(&self, task: impl FnOnce() + Send + 'static) {
        let _ = self.tx.send(Box::new(task));
        if let Some(ref wake) = self.waker {
            wake();
        }
    }

    /// Runs `work` on a background thread and schedules `on_ui(result)` on the foreground queue.
    pub fn spawn_background<T, W, C>(&self, work: W, on_ui: C)
    where
        T: Send + 'static,
        W: FnOnce() -> T + Send + 'static,
        C: FnOnce(T) + Send + 'static,
    {
        let tx = self.tx.clone();
        let waker = self.waker.clone();
        thread::spawn(move || {
            let value = work();
            let _ = tx.send(Box::new(move || on_ui(value)));
            if let Some(ref wake) = waker {
                wake();
            }
        });
    }

    /// Drains and executes all queued foreground tasks without blocking.
    ///
    /// Returns the number of completed UI tasks executed during this tick.
    pub fn drain_foreground(&self) -> usize {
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
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::time::Duration;

    #[test]
    fn background_work_wakes_and_delivers_result_on_foreground_drain() {
        let wakes = Arc::new(AtomicUsize::new(0));
        let wakes_cb = Arc::clone(&wakes);
        let exec = TaskExecutor::new().with_waker(move || {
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
        assert_eq!(exec.drain_foreground(), 0);
    }

    #[test]
    fn foreground_queue_preserves_fifo_order() {
        let exec = TaskExecutor::new();
        let log = Arc::new(Mutex::new(Vec::<u32>::new()));
        for i in 1..=3 {
            let l = Arc::clone(&log);
            exec.spawn_foreground(move || l.lock().expect("lock").push(i));
        }
        assert_eq!(exec.drain_foreground(), 3);
        assert_eq!(*log.lock().expect("lock"), vec![1, 2, 3]);
    }
}
