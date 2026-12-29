//! Pixel-parity / golden-image API over [`RgbaCanvas`] (the software renderer's own output).
//!
//! Renders a [`DisplayList`] to an RGBA8 buffer, diffs it against a golden with a per-channel
//! tolerance, and exports the result (PPM always, PNG behind the `png` feature). This is the
//! primary GPU-free path the CI gate exercises; the optional `wgpu` readback wrapper reuses the
//! same [`RgbaCanvas`] / [`PixelDiff`] types.
//!
//! Goldens are the software renderer's output: it uses schematic 5x7 text and resolves backdrops
//! to opaque solids (see [`crate::raster`]), so a software golden is never a desktop-GPU reference.
//!
//! ```rust
//! use astra_render::{ColorRgba, DisplayList, DrawCommand, Rect};
//! use astra_render_software::{capture, PixelDiff};
//!
//! let mut list = DisplayList::new();
//! list.push(DrawCommand::RoundedRect {
//!     rect: Rect::new(4.0, 4.0, 12.0, 12.0),
//!     radius: 6.0,
//!     color: ColorRgba { r: 0.2, g: 0.4, b: 0.9, a: 1.0 },
//! });
//! let bg = [10, 12, 16, 255];
//! let a = capture(&list, 20, 20, 1.0, bg);
//! let b = capture(&list, 20, 20, 1.0, bg);
//! // Identical input is byte-stable, so the diff is empty.
//! assert!(a.diff(&b, 0).is_match());
//! assert_eq!(a.pixel_hash(), b.pixel_hash());
//! ```

use crate::RgbaCanvas;
use astra_render::DisplayList;
use std::fmt;
use std::fs;
use std::io;
use std::path::Path;

/// Sentinel `mismatched` value reported when two canvases have different dimensions.
///
/// Matches the [`RgbaCanvas::diff_count`] size-mismatch convention (`usize::MAX`).
pub const SIZE_MISMATCH: usize = usize::MAX;

/// Environment variable opting in to golden record mode (`ASTRA_UPDATE_GOLDENS=1`).
///
/// Normal `cargo test` runs leave this unset and never overwrite goldens on disk.
pub const UPDATE_ENV: &str = "ASTRA_UPDATE_GOLDENS";

/// Renders `list` to a fresh [`RgbaCanvas`]: the one-call "`DisplayList` -> RGBA" entry point.
///
/// `background` is straight-alpha RGBA8. The result is byte-stable for identical
/// `(list, width, height, scale, background)` (the rasterizer uses fixed subsampling, no
/// wall-clock, no threads), so `capture(..).pixel_hash()` is a reproducible golden key.
#[must_use]
pub fn capture(
    list: &DisplayList,
    width: u32,
    height: u32,
    scale: f32,
    background: [u8; 4],
) -> RgbaCanvas {
    let mut canvas = RgbaCanvas::new(width, height, background);
    canvas.render(list, scale);
    canvas
}

/// Alias for [`capture`] documenting the `SceneSnapshot.display_list` -> canvas tie-in.
///
/// Lives here (not on `astra::testing::TestScene`) on purpose: a method on `TestScene` would make
/// `astra` depend on `astra-render-software`, and that crate already dev-depends on `astra`, so the
/// edge would form a cycle. Call it as
/// `capture_snapshot_like(&scene.render(view).display_list, (w, h), 1.0, bg)`.
#[must_use]
pub fn capture_snapshot_like(
    list: &DisplayList,
    size: (u32, u32),
    scale: f32,
    background: [u8; 4],
) -> RgbaCanvas {
    capture(list, size.0, size.1, scale, background)
}

/// Structured result of comparing a candidate [`RgbaCanvas`] against a golden one.
///
/// A pixel counts as mismatched when any RGBA channel differs by more than `tolerance`
/// (same predicate as [`RgbaCanvas::diff_count`]). On a size mismatch, `mismatched` is
/// [`SIZE_MISMATCH`] and `first_mismatch` is `None`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PixelDiff {
    /// Number of mismatched pixels, or [`SIZE_MISMATCH`] when dimensions differ.
    pub mismatched: usize,
    /// Total pixels compared (`width * height`) for the candidate canvas.
    pub total: usize,
    /// Largest single-channel absolute delta observed across compared pixels.
    pub max_channel_delta: u8,
    /// Row-major first mismatching pixel `(x, y)`, if any.
    pub first_mismatch: Option<(u32, u32)>,
    /// Per-channel tolerance used for the comparison.
    pub tolerance: u8,
}

impl PixelDiff {
    /// True when nothing differs beyond tolerance (and sizes matched).
    #[must_use]
    pub fn is_match(&self) -> bool {
        self.mismatched == 0
    }

    /// True when the two canvases had different dimensions.
    #[must_use]
    pub fn is_size_mismatch(&self) -> bool {
        self.mismatched == SIZE_MISMATCH
    }

    /// One-line, actionable summary naming the first mismatch coordinate, both RGBA values,
    /// and the max channel delta. Used verbatim in failing assertions.
    #[must_use]
    pub fn summary(&self) -> String {
        format!("{self}")
    }
}

impl fmt::Display for PixelDiff {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.is_size_mismatch() {
            return write!(
                f,
                "pixel diff: size mismatch (golden and candidate differ in dimensions)"
            );
        }
        if self.is_match() {
            return write!(
                f,
                "pixel diff: match ({} pixels, tolerance {})",
                self.total, self.tolerance
            );
        }
        match self.first_mismatch {
            Some((x, y)) => write!(
                f,
                "pixel diff: {}/{} pixels differ (tolerance {}), max channel delta {}, \
                 first mismatch at ({x}, {y})",
                self.mismatched, self.total, self.tolerance, self.max_channel_delta
            ),
            None => write!(
                f,
                "pixel diff: {}/{} pixels differ (tolerance {}), max channel delta {}",
                self.mismatched, self.total, self.tolerance, self.max_channel_delta
            ),
        }
    }
}

impl RgbaCanvas {
    /// Diffs this candidate canvas against `golden`, counting pixels whose RGBA channels differ
    /// by more than `tolerance`, in one pass.
    ///
    /// On a size mismatch returns a [`PixelDiff`] with `mismatched == SIZE_MISMATCH` (consistent
    /// with [`RgbaCanvas::diff_count`]); the summary says so.
    #[must_use]
    pub fn diff(&self, golden: &RgbaCanvas, tolerance: u8) -> PixelDiff {
        let total = (self.width as usize) * (self.height as usize);
        if self.width != golden.width
            || self.height != golden.height
            || self.pixels.len() != golden.pixels.len()
        {
            return PixelDiff {
                mismatched: SIZE_MISMATCH,
                total,
                max_channel_delta: 0,
                first_mismatch: None,
                tolerance,
            };
        }
        let mut mismatched = 0usize;
        let mut max_channel_delta = 0u8;
        let mut first_mismatch = None;
        for (idx, (a, b)) in self
            .pixels
            .as_chunks::<4>()
            .0
            .iter()
            .zip(golden.pixels.as_chunks::<4>().0.iter())
            .enumerate()
        {
            let mut pixel_differs = false;
            for (ca, cb) in a.iter().zip(b.iter()) {
                let delta = ca.abs_diff(*cb);
                max_channel_delta = max_channel_delta.max(delta);
                if delta > tolerance {
                    pixel_differs = true;
                }
            }
            if pixel_differs {
                mismatched += 1;
                if first_mismatch.is_none() {
                    let i = idx as u32;
                    first_mismatch = Some((i % self.width, i / self.width));
                }
            }
        }
        PixelDiff {
            mismatched,
            total,
            max_channel_delta,
            first_mismatch,
            tolerance,
        }
    }

    /// Encodes the canvas as a PNG byte vector (straight-alpha RGBA8).
    ///
    /// Available only with the `png` feature; PPM via [`RgbaCanvas::to_ppm`] is always available
    /// and dependency-free. Encoder errors are mapped to a `String` (no panic in a library path).
    ///
    /// # Errors
    ///
    /// Returns `Err` if the `image` encoder rejects the buffer (e.g. a zero-sized canvas).
    #[cfg(feature = "png")]
    pub fn to_png(&self) -> Result<Vec<u8>, String> {
        use image::{ExtendedColorType, ImageEncoder};
        let mut out = Vec::new();
        image::codecs::png::PngEncoder::new(&mut out)
            .write_image(
                &self.pixels,
                self.width,
                self.height,
                ExtendedColorType::Rgba8,
            )
            .map_err(|e| format!("PNG encode failed: {e}"))?;
        Ok(out)
    }
}

/// Compares `canvas` against `golden` within `tolerance`, returning the structured diff on failure.
///
/// Tests turn `Err(diff)` into a panic carrying [`PixelDiff::summary`], e.g.
/// `assert_golden(&cv, &golden, 0).unwrap_or_else(|d| panic!("{}", d.summary()))`.
///
/// # Errors
///
/// Returns the [`PixelDiff`] when any pixel differs beyond tolerance or the sizes differ.
pub fn assert_golden(
    canvas: &RgbaCanvas,
    golden: &RgbaCanvas,
    tolerance: u8,
) -> Result<(), PixelDiff> {
    let diff = canvas.diff(golden, tolerance);
    if diff.is_match() {
        Ok(())
    } else {
        Err(diff)
    }
}

/// Writes `canvas` to `path` as a golden file, but *only* when `ASTRA_UPDATE_GOLDENS=1` is set.
///
/// Returns `Ok(true)` when it wrote the file (record mode), `Ok(false)` when the env var is unset
/// (the normal `cargo test` path: a no-op that never overwrites a committed golden). The format
/// is chosen by `path`'s extension: `.png` (requires the `png` feature) or PPM otherwise.
/// Regenerating goldens is therefore a deliberate `ASTRA_UPDATE_GOLDENS=1 cargo test` step,
/// mirroring how `.ice` expectations are refreshed by hand.
///
/// # Errors
///
/// Returns any I/O error from writing the file, or a PNG encode error (as `io::Error`) when a
/// `.png` path is requested without the `png` feature or the encoder fails.
pub fn maybe_update_golden(path: &Path, canvas: &RgbaCanvas) -> io::Result<bool> {
    let enabled = std::env::var(UPDATE_ENV).map(|v| v == "1").unwrap_or(false);
    if !enabled {
        return Ok(false);
    }
    let is_png = path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("png"));
    if is_png {
        #[cfg(feature = "png")]
        {
            let bytes = canvas.to_png().map_err(io::Error::other)?;
            fs::write(path, bytes)?;
            return Ok(true);
        }
        #[cfg(not(feature = "png"))]
        {
            return Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "PNG goldens require the `png` feature; rebuild with --features png",
            ));
        }
    }
    fs::write(path, canvas.to_ppm())?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use astra_render::{ColorRgba, DrawCommand, Rect};

    const BG: [u8; 4] = [10, 12, 16, 255];
    const BLUE: ColorRgba = ColorRgba {
        r: 0.2,
        g: 0.4,
        b: 0.9,
        a: 1.0,
    };

    fn one_rect() -> DisplayList {
        let mut dl = DisplayList::new();
        dl.push(DrawCommand::RoundedRect {
            rect: Rect::new(4.0, 4.0, 12.0, 12.0),
            radius: 6.0,
            color: BLUE,
        });
        dl
    }

    #[test]
    fn capture_of_fixed_display_list_has_stable_hash() {
        let cv = capture(&one_rect(), 20, 20, 1.0, BG);
        // Committed constant: identical input is byte-stable across runs.
        assert_eq!(
            cv.pixel_hash(),
            0xf6df_1391_b928_f93d_u64,
            "unexpected golden hash; software render changed"
        );
    }

    #[test]
    fn two_identical_captures_diff_to_zero() {
        let a = capture(&one_rect(), 20, 20, 1.0, BG);
        let b = capture(&one_rect(), 20, 20, 1.0, BG);
        let diff = a.diff(&b, 0);
        assert!(diff.is_match());
        assert_eq!(diff.mismatched, 0);
        assert_eq!(diff.total, 400);
        assert!(assert_golden(&a, &b, 0).is_ok());
    }

    #[test]
    fn one_pixel_change_reports_expected_count_within_and_outside_tolerance() {
        let golden = capture(&one_rect(), 20, 20, 1.0, BG);
        let mut candidate = golden.clone();
        // Bump the red channel of pixel (10, 10) by 5.
        let i = ((10 * candidate.width + 10) * 4) as usize;
        let before = candidate.pixels[i];
        candidate.pixels[i] = before.wrapping_add(5);

        let strict = candidate.diff(&golden, 0);
        assert_eq!(strict.mismatched, 1);
        assert_eq!(strict.max_channel_delta, 5);
        assert_eq!(strict.first_mismatch, Some((10, 10)));

        // A tolerance at or above the delta makes it match again.
        let loose = candidate.diff(&golden, 5);
        assert!(loose.is_match());
        assert_eq!(loose.mismatched, 0);
    }

    #[test]
    fn size_mismatch_returns_sentinel() {
        let a = capture(&one_rect(), 20, 20, 1.0, BG);
        let b = capture(&one_rect(), 21, 20, 1.0, BG);
        let diff = a.diff(&b, 0);
        assert!(diff.is_size_mismatch());
        assert_eq!(diff.mismatched, SIZE_MISMATCH);
        assert!(diff.summary().contains("size mismatch"));
    }

    #[test]
    fn summary_names_first_mismatch_and_deltas() {
        let golden = capture(&one_rect(), 20, 20, 1.0, BG);
        let mut candidate = golden.clone();
        let i = ((7 * candidate.width + 3) * 4) as usize;
        candidate.pixels[i + 1] = candidate.pixels[i + 1].wrapping_add(40);
        let msg = candidate.diff(&golden, 0).summary();
        assert!(
            msg.contains("(3, 7)"),
            "summary should name the first mismatch: {msg}"
        );
        assert!(
            msg.contains("max channel delta 40"),
            "summary should name the delta: {msg}"
        );
    }

    #[test]
    fn ppm_export_has_correct_header_and_body_length() {
        let cv = capture(&one_rect(), 20, 10, 1.0, BG);
        let ppm = cv.to_ppm();
        let header = b"P6\n20 10\n255\n";
        assert!(
            ppm.starts_with(header),
            "PPM should start with the P6 header"
        );
        assert_eq!(ppm.len(), header.len() + 20 * 10 * 3);
    }

    #[test]
    fn maybe_update_golden_is_a_noop_without_the_env_var() {
        // The env var is unset in normal `cargo test`; the helper must not write.
        std::env::remove_var(UPDATE_ENV);
        let cv = capture(&one_rect(), 8, 8, 1.0, BG);
        let path = std::env::temp_dir().join("astra_golden_noop_should_not_exist.ppm");
        let _ = fs::remove_file(&path);
        let wrote = maybe_update_golden(&path, &cv).expect("no-op should not error");
        assert!(!wrote, "must be a no-op when ASTRA_UPDATE_GOLDENS is unset");
        assert!(!path.exists(), "no file should be written");
    }

    #[cfg(feature = "png")]
    #[test]
    fn png_export_has_signature_and_matching_dimensions() {
        let cv = capture(&one_rect(), 20, 10, 1.0, BG);
        let bytes = cv.to_png().expect("encode PNG");
        assert_eq!(
            &bytes[..8],
            &[0x89, b'P', b'N', b'G', b'\r', b'\n', 0x1a, b'\n']
        );
        let decoded = image::load_from_memory(&bytes)
            .expect("decode PNG")
            .to_rgba8();
        assert_eq!(decoded.dimensions(), (20, 10));
        // Opaque straight-alpha RGBA8 round-trips losslessly.
        assert_eq!(decoded.as_raw().as_slice(), cv.pixels.as_slice());
    }
}
