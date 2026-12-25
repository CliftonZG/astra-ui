//! Keyed async query cache with dedup, stale-time, and invalidation (inspired by `freya-query`).
//!
//! [`QueryCache`] is the deterministic core (time is injected). [`QueryClient`] is a cloneable
//! thread-safe handle that runs fetches/mutations through a [`TaskExecutor`] so completions land
//! on the UI thread via `drain_foreground`.

use super::lru::LruCache;
use crate::runtime::executor::TaskExecutor;
use std::collections::{HashMap, HashSet};
use std::hash::Hash;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// Cached status of a query key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QueryState<V> {
    /// Nothing cached.
    Missing,
    /// Cached and younger than the stale time.
    Fresh(V),
    /// Cached but expired or invalidated: show it while refetching.
    Stale(V),
}

#[derive(Debug, Clone)]
struct Entry<V> {
    value: V,
    fetched_at: Instant,
    invalidated: bool,
}

/// Single-threaded query cache core.
#[derive(Debug)]
pub struct QueryCache<K, V> {
    entries: LruCache<K, Entry<V>>,
    in_flight: HashSet<K>,
    errors: HashMap<K, String>,
    stale_after: Duration,
}

impl<K: Hash + Eq + Clone, V: Clone> QueryCache<K, V> {
    #[must_use]
    pub fn new(capacity: usize, stale_after: Duration) -> Self {
        Self {
            entries: LruCache::new(capacity),
            in_flight: HashSet::new(),
            errors: HashMap::new(),
            stale_after,
        }
    }

    /// Returns the cached state of `key` at `now`.
    pub fn state(&mut self, key: &K, now: Instant) -> QueryState<V> {
        let stale_after = self.stale_after;
        match self.entries.get(key) {
            None => QueryState::Missing,
            Some(e)
                if e.invalidated || now.saturating_duration_since(e.fetched_at) >= stale_after =>
            {
                QueryState::Stale(e.value.clone())
            }
            Some(e) => QueryState::Fresh(e.value.clone()),
        }
    }

    /// Marks `key` as fetching; `false` means a fetch is already in flight (dedup).
    pub fn begin_fetch(&mut self, key: &K) -> bool {
        self.in_flight.insert(key.clone())
    }

    pub fn complete(&mut self, key: K, value: V, now: Instant) {
        self.in_flight.remove(&key);
        self.errors.remove(&key);
        self.entries.insert(
            key,
            Entry {
                value,
                fetched_at: now,
                invalidated: false,
            },
        );
    }

    /// Records a failed fetch; any previously cached value is kept.
    pub fn fail(&mut self, key: &K, error: String) {
        self.in_flight.remove(key);
        self.errors.insert(key.clone(), error);
    }

    #[must_use]
    pub fn error(&self, key: &K) -> Option<&str> {
        self.errors.get(key).map(String::as_str)
    }

    #[must_use]
    pub fn is_in_flight(&self, key: &K) -> bool {
        self.in_flight.contains(key)
    }

    /// Marks one key stale so the next request refetches it.
    pub fn invalidate(&mut self, key: &K) -> bool {
        self.entries
            .peek_mut(key)
            .map(|e| e.invalidated = true)
            .is_some()
    }

    /// Marks every cached key matching `pred` stale; returns how many were marked.
    pub fn invalidate_where(&mut self, pred: impl Fn(&K) -> bool) -> usize {
        let mut n = 0;
        for (k, e) in self.entries.iter_mut() {
            if pred(k) {
                e.invalidated = true;
                n += 1;
            }
        }
        n
    }
}

/// Cloneable thread-safe handle over a [`QueryCache`] wired to a [`TaskExecutor`].
pub struct QueryClient<K, V> {
    inner: Arc<Mutex<QueryCache<K, V>>>,
}

impl<K, V> Clone for QueryClient<K, V> {
    fn clone(&self) -> Self {
        Self {
            inner: Arc::clone(&self.inner),
        }
    }
}

fn lock<K, V>(m: &Mutex<QueryCache<K, V>>) -> MutexGuard<'_, QueryCache<K, V>> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

impl<K, V> QueryClient<K, V>
where
    K: Hash + Eq + Clone + Send + 'static,
    V: Clone + Send + 'static,
{
    #[must_use]
    pub fn new(capacity: usize, stale_after: Duration) -> Self {
        Self {
            inner: Arc::new(Mutex::new(QueryCache::new(capacity, stale_after))),
        }
    }

    /// Returns the cached state now and starts a background fetch if it is missing/stale and
    /// not already in flight. Completion is applied during `exec.drain_foreground()`.
    pub fn request(
        &self,
        exec: &TaskExecutor,
        key: K,
        now: Instant,
        fetch: impl FnOnce(&K) -> Result<V, String> + Send + 'static,
    ) -> QueryState<V> {
        let (state, start) = {
            let mut cache = lock(&self.inner);
            let state = cache.state(&key, now);
            let start = !matches!(state, QueryState::Fresh(_)) && cache.begin_fetch(&key);
            (state, start)
        };
        if start {
            let shared = Arc::clone(&self.inner);
            let work_key = key.clone();
            exec.spawn_background(
                move || fetch(&work_key),
                move |result| {
                    let mut cache = lock(&shared);
                    match result {
                        Ok(v) => cache.complete(key, v, Instant::now()),
                        Err(e) => cache.fail(&key, e),
                    }
                },
            );
        }
        state
    }

    /// Runs `work` in the background; on `Ok` every key in `invalidates` is marked stale
    /// before `done` is called on the UI thread.
    pub fn mutate<R: Send + 'static>(
        &self,
        exec: &TaskExecutor,
        work: impl FnOnce() -> Result<R, String> + Send + 'static,
        invalidates: Vec<K>,
        done: impl FnOnce(Result<R, String>) + Send + 'static,
    ) {
        let shared = Arc::clone(&self.inner);
        exec.spawn_background(work, move |result| {
            if result.is_ok() {
                let mut cache = lock(&shared);
                for k in &invalidates {
                    cache.invalidate(k);
                }
            }
            done(result);
        });
    }

    pub fn state(&self, key: &K, now: Instant) -> QueryState<V> {
        lock(&self.inner).state(key, now)
    }

    #[must_use]
    pub fn error(&self, key: &K) -> Option<String> {
        lock(&self.inner).error(key).map(str::to_string)
    }

    pub fn invalidate(&self, key: &K) -> bool {
        lock(&self.inner).invalidate(key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::thread::sleep;

    fn pump(exec: &TaskExecutor, until: impl Fn() -> bool) {
        for _ in 0..400 {
            exec.drain_foreground();
            if until() {
                return;
            }
            sleep(Duration::from_millis(5));
        }
        panic!("timed out waiting for background work");
    }

    #[test]
    fn cache_core_tracks_fresh_stale_invalidation_and_errors() {
        let t0 = Instant::now();
        let mut c: QueryCache<&str, i32> = QueryCache::new(4, Duration::from_secs(10));
        assert_eq!(c.state(&"a", t0), QueryState::Missing);
        assert!(c.begin_fetch(&"a"));
        assert!(!c.begin_fetch(&"a"), "second fetch deduped");
        c.complete("a", 1, t0);
        assert_eq!(
            c.state(&"a", t0 + Duration::from_secs(5)),
            QueryState::Fresh(1)
        );
        assert_eq!(
            c.state(&"a", t0 + Duration::from_secs(10)),
            QueryState::Stale(1)
        );
        c.complete("a", 2, t0);
        assert_eq!(c.invalidate_where(|k| k.starts_with('a')), 1);
        assert_eq!(c.state(&"a", t0), QueryState::Stale(2));
        c.begin_fetch(&"b");
        c.fail(&"b", "boom".into());
        assert_eq!((c.error(&"b"), c.is_in_flight(&"b")), (Some("boom"), false));
    }

    #[test]
    fn client_dedups_concurrent_requests_and_mutation_invalidates() {
        let exec = TaskExecutor::new();
        let client: QueryClient<u32, String> = QueryClient::new(8, Duration::from_secs(60));
        let calls = Arc::new(AtomicUsize::new(0));
        let fetcher = |calls: &Arc<AtomicUsize>| {
            let calls = Arc::clone(calls);
            move |k: &u32| {
                calls.fetch_add(1, Ordering::SeqCst);
                Ok(format!("user {k}"))
            }
        };

        assert_eq!(
            client.request(&exec, 7, Instant::now(), fetcher(&calls)),
            QueryState::Missing
        );
        // Still in flight: must not start a second fetch.
        assert_eq!(
            client.request(&exec, 7, Instant::now(), fetcher(&calls)),
            QueryState::Missing
        );
        pump(&exec, || {
            matches!(client.state(&7, Instant::now()), QueryState::Fresh(_))
        });
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        assert_eq!(
            client.state(&7, Instant::now()),
            QueryState::Fresh("user 7".into())
        );

        let done = Arc::new(AtomicUsize::new(0));
        let done_cb = Arc::clone(&done);
        client.mutate(
            &exec,
            || Ok::<_, String>(()),
            vec![7],
            move |r| {
                assert!(r.is_ok());
                done_cb.fetch_add(1, Ordering::SeqCst);
            },
        );
        pump(&exec, || done.load(Ordering::SeqCst) == 1);
        assert_eq!(
            client.state(&7, Instant::now()),
            QueryState::Stale("user 7".into())
        );

        // Failed mutation leaves the cache untouched.
        client.request(&exec, 7, Instant::now(), fetcher(&calls));
        pump(&exec, || {
            matches!(client.state(&7, Instant::now()), QueryState::Fresh(_))
        });
        client.mutate(&exec, || Err::<(), _>("nope".to_string()), vec![7], |_| {});
        exec.drain_foreground();
        sleep(Duration::from_millis(30));
        exec.drain_foreground();
        assert!(matches!(
            client.state(&7, Instant::now()),
            QueryState::Fresh(_)
        ));
    }
}
