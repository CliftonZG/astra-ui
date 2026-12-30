//! Non-blocking image decoding and byte-budget LRU caching.
//!
//! [`ImageCache`] dispatches disk reads and image decoding to a dedicated
//! background worker thread so UI, input, and layout loops never block.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;
use std::thread;

/// Decoded RGBA8 pixel buffer ready for renderer upload or CPU blitting.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecodedImage {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

impl DecodedImage {
    /// Returns the size of the decoded RGBA pixel buffer in bytes.
    #[inline]
    pub fn byte_len(&self) -> usize {
        self.rgba.len()
    }
}

/// Lifecycle state of an image tracked by [`ImageCache`].
#[derive(Debug, Clone)]
pub enum ImageState {
    Loading,
    Ready(Arc<DecodedImage>),
    Failed(String),
}

struct DecodeRequest {
    key: String,
    path: PathBuf,
}
struct DecodeResult {
    key: String,
    outcome: Result<Arc<DecodedImage>, String>,
}
struct CacheEntry {
    id: u64,
    state: ImageState,
    byte_size: usize,
    last_used: u64,
}

/// Asynchronous image cache backed by a single worker thread and an LRU byte budget.
pub struct ImageCache {
    entries: HashMap<String, CacheEntry>,
    next_id: u64,
    access_tick: u64,
    total_bytes: usize,
    max_bytes: usize,
    ready_queue: Vec<(u64, Arc<DecodedImage>)>,
    evicted_queue: Vec<u64>,
    request_tx: Sender<DecodeRequest>,
    result_rx: Receiver<DecodeResult>,
}

impl ImageCache {
    /// Creates a cache capped at `max_bytes` of decoded RGBA pixel data and
    /// spawns a dedicated background worker thread for file I/O and decoding.
    pub fn new(max_bytes: usize) -> Self {
        let (request_tx, request_rx) = mpsc::channel::<DecodeRequest>();
        let (result_tx, result_rx) = mpsc::channel::<DecodeResult>();
        let _ = thread::Builder::new()
            .name("astra-image-loader".to_string())
            .spawn(move || {
                while let Ok(req) = request_rx.recv() {
                    let outcome = std::fs::read(&req.path)
                        .map_err(|e| format!("failed to read {}: {e}", req.path.display()))
                        .and_then(|bytes| Self::decode_bytes(&bytes).map(Arc::new));
                    if result_tx
                        .send(DecodeResult {
                            key: req.key,
                            outcome,
                        })
                        .is_err()
                    {
                        break;
                    }
                }
            });
        Self {
            entries: HashMap::new(),
            next_id: 1,
            access_tick: 0,
            total_bytes: 0,
            max_bytes,
            ready_queue: Vec::new(),
            evicted_queue: Vec::new(),
            request_tx,
            result_rx,
        }
    }

    /// Synchronously decodes encoded image bytes (PNG, JPEG, or WebP) into RGBA8.
    pub fn decode_bytes(bytes: &[u8]) -> Result<DecodedImage, String> {
        let img = image::load_from_memory(bytes)
            .map_err(|e| format!("image decode failed: {e}"))?
            .into_rgba8();
        let (width, height) = img.dimensions();
        Ok(DecodedImage {
            width,
            height,
            rgba: img.into_raw(),
        })
    }

    /// Requests an image by filesystem path without blocking the caller.
    ///
    /// Returns the cached state if already tracked, or enqueues a background
    /// load and returns [`ImageState::Loading`].
    pub fn request_path(&mut self, path: impl AsRef<Path>) -> ImageState {
        self.request_with_id(path).1
    }

    /// Requests an image by path and returns its stable texture `u64` ID alongside its [`ImageState`].
    pub fn request_with_id(&mut self, path: impl AsRef<Path>) -> (u64, ImageState) {
        let path = path.as_ref();
        let key = path.to_string_lossy().into_owned();
        if self.entries.contains_key(&key) {
            let tick = self.next_tick();
            if let Some(entry) = self.entries.get_mut(&key) {
                entry.last_used = tick;
                return (entry.id, entry.state.clone());
            }
        }
        let id = self.next_id;
        self.next_id = self.next_id.wrapping_add(1).max(1);
        let tick = self.next_tick();
        let req = DecodeRequest {
            key: key.clone(),
            path: path.to_path_buf(),
        };
        let state = match self.request_tx.send(req) {
            Ok(()) => ImageState::Loading,
            Err(_) => ImageState::Failed("image loader worker is stopped".to_string()),
        };
        self.entries.insert(
            key,
            CacheEntry {
                id,
                state: state.clone(),
                byte_size: 0,
                last_used: tick,
            },
        );
        (id, state)
    }

    /// Returns the stable texture ID for a tracked path, if present.
    #[must_use]
    pub fn texture_id(&self, path: impl AsRef<Path>) -> Option<u64> {
        let key = path.as_ref().to_string_lossy();
        self.entries.get(key.as_ref()).map(|e| e.id)
    }

    /// Drains newly decoded `(texture_id, image)` pairs ready for GPU upload or recycling.
    pub fn drain_ready(&mut self) -> Vec<(u64, Arc<DecodedImage>)> {
        std::mem::take(&mut self.ready_queue)
    }

    /// Drains texture IDs evicted by the LRU byte budget so GPU slots can be recycled or freed.
    pub fn drain_evicted(&mut self) -> Vec<u64> {
        std::mem::take(&mut self.evicted_queue)
    }

    /// Drains all completed background decodes without blocking.
    ///
    /// Returns the number of entries that transitioned to `Ready` or `Failed`.
    pub fn poll_ready(&mut self) -> usize {
        let mut completed = 0;
        while let Ok(res) = self.result_rx.try_recv() {
            if !self.entries.contains_key(&res.key) {
                continue;
            }
            let tick = self.next_tick();
            match res.outcome {
                Ok(image) => {
                    let byte_size = image.byte_len();
                    if let Some(entry) = self.entries.get_mut(&res.key) {
                        self.total_bytes = self.total_bytes.saturating_sub(entry.byte_size);
                        entry.state = ImageState::Ready(Arc::clone(&image));
                        entry.byte_size = byte_size;
                        entry.last_used = tick;
                        self.total_bytes = self.total_bytes.saturating_add(byte_size);
                        self.ready_queue.push((entry.id, image));
                    }
                    self.evict_if_needed();
                }
                Err(err) => {
                    if let Some(entry) = self.entries.get_mut(&res.key) {
                        self.total_bytes = self.total_bytes.saturating_sub(entry.byte_size);
                        entry.state = ImageState::Failed(err);
                        entry.byte_size = 0;
                        entry.last_used = tick;
                    }
                }
            }
            completed += 1;
        }
        completed
    }

    /// Looks up a tracked image by path and marks it as recently used.
    pub fn get(&mut self, path: impl AsRef<Path>) -> Option<ImageState> {
        let key = path.as_ref().to_string_lossy();
        let tick = self.next_tick();
        let entry = self.entries.get_mut(key.as_ref())?;
        entry.last_used = tick;
        Some(entry.state.clone())
    }

    /// Returns the total decoded RGBA bytes currently retained in the cache.
    #[inline]
    pub fn cached_bytes(&self) -> usize {
        self.total_bytes
    }

    /// Returns the number of tracked entries (including loading and failed).
    #[inline]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Returns `true` if no entries are currently tracked.
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    fn next_tick(&mut self) -> u64 {
        self.access_tick = self.access_tick.wrapping_add(1);
        self.access_tick
    }

    fn evict_if_needed(&mut self) {
        while self.total_bytes > self.max_bytes {
            let lru_key = self
                .entries
                .iter()
                .filter(|(_, e)| matches!(e.state, ImageState::Ready(_)))
                .min_by_key(|(_, e)| e.last_used)
                .map(|(k, _)| k.clone());
            let Some(key) = lru_key else { break };
            if let Some(removed) = self.entries.remove(&key) {
                self.total_bytes = self.total_bytes.saturating_sub(removed.byte_size);
                // An image can finish and be evicted before the next GPU sync.
                self.ready_queue.retain(|(id, _)| *id != removed.id);
                self.evicted_queue.push(removed.id);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;
    use std::time::{Duration, Instant};

    fn encode_test_png(width: u32, height: u32, rgba: [u8; 4]) -> Vec<u8> {
        let img = image::RgbaImage::from_pixel(width, height, image::Rgba(rgba));
        let mut buf = Cursor::new(Vec::new());
        img.write_to(&mut buf, image::ImageFormat::Png)
            .expect("encode png");
        buf.into_inner()
    }

    fn write_png(dir: &Path, name: &str, w: u32, h: u32, rgba: [u8; 4]) -> PathBuf {
        std::fs::create_dir_all(dir).expect("create temp dir");
        let path = dir.join(name);
        std::fs::write(&path, encode_test_png(w, h, rgba)).expect("write png");
        path
    }

    fn wait_for_ready(cache: &mut ImageCache, path: &Path) -> ImageState {
        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline {
            cache.poll_ready();
            if let Some(state @ (ImageState::Ready(_) | ImageState::Failed(_))) = cache.get(path) {
                return state;
            }
            thread::sleep(Duration::from_millis(5));
        }
        panic!("timed out waiting for image decode: {}", path.display());
    }

    #[test]
    fn decode_bytes_png_roundtrip() {
        let png = encode_test_png(2, 2, [12, 34, 56, 255]);
        let decoded = ImageCache::decode_bytes(&png).expect("decode png");
        assert_eq!(
            (decoded.width, decoded.height, decoded.byte_len()),
            (2, 2, 16)
        );
        assert_eq!(&decoded.rgba[0..4], &[12, 34, 56, 255]);
    }

    #[test]
    fn async_request_and_poll_ready() {
        let dir = std::env::temp_dir().join(format!("astra-image-test-{}", std::process::id()));
        let path = write_png(&dir, "sample.png", 1, 1, [255, 0, 128, 255]);
        let mut cache = ImageCache::new(1024);
        assert!(matches!(cache.request_path(&path), ImageState::Loading));
        match wait_for_ready(&mut cache, &path) {
            ImageState::Ready(img) => {
                assert_eq!((img.width, img.height), (1, 1));
                assert_eq!(img.rgba, vec![255, 0, 128, 255]);
            }
            other => panic!("expected Ready, got {other:?}"),
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn lru_eviction_respects_byte_budget() {
        let dir = std::env::temp_dir().join(format!("astra-image-lru-{}", std::process::id()));
        let p1 = write_png(&dir, "one.png", 2, 2, [1, 2, 3, 255]);
        let p2 = write_png(&dir, "two.png", 2, 2, [1, 2, 3, 255]);
        let p3 = write_png(&dir, "three.png", 2, 2, [1, 2, 3, 255]);
        let mut cache = ImageCache::new(32); // room for 2x 16-byte images
        cache.request_path(&p1);
        assert!(matches!(
            wait_for_ready(&mut cache, &p1),
            ImageState::Ready(_)
        ));
        let (second_id, _) = cache.request_with_id(&p2);
        assert!(matches!(
            wait_for_ready(&mut cache, &p2),
            ImageState::Ready(_)
        ));
        assert!(matches!(cache.get(&p1), Some(ImageState::Ready(_)))); // p2 is now LRU
        cache.request_path(&p3);
        assert!(matches!(
            wait_for_ready(&mut cache, &p3),
            ImageState::Ready(_)
        ));
        assert_eq!(cache.cached_bytes(), 32);
        assert!(matches!(cache.get(&p1), Some(ImageState::Ready(_))));
        assert!(cache.get(&p2).is_none(), "expected p2 to be evicted");
        assert!(matches!(cache.get(&p3), Some(ImageState::Ready(_))));
        let ready = cache.drain_ready();
        let evicted = cache.drain_evicted();
        assert_eq!(evicted, [second_id]);
        assert_eq!(ready.len(), 2);
        assert!(ready.iter().all(|(id, _)| *id != second_id));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
