//! System font discovery helpers backed by `fontdb`.

use fontdb::{Database, Family, Query, Source, Style, Weight, ID};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock, Weak};

pub(crate) const PRIMARY_FONT_COUNT: usize = 8;
pub(crate) const FALLBACK_SLOT_BASE: u8 = 16;

#[derive(Clone)]
struct SystemFonts {
    primary: [Option<LoadedFont>; PRIMARY_FONT_COUNT],
    fallbacks: Vec<(u8, LoadedFont)>,
}

const FALLBACK_FAMILIES: &[&str] = &[
    "Symbols Nerd Font Mono",
    "MesloLGS NF",
    "MesloLGS Nerd Font Mono",
    "JetBrainsMono Nerd Font Mono",
    "Hack Nerd Font Mono",
    "Apple Symbols",
    "Zapf Dingbats",
    "Menlo",
    "Noto Sans Symbols",
    "Noto Sans",
    "Roboto",
    "Hiragino Sans",
    "PingFang SC",
    "Arial Unicode MS",
];

#[cfg(test)]
#[test]
fn installed_meslo_resolves_powerline_and_private_use_symbols() {
    let mut db = Database::new();
    db.load_system_fonts();
    if !db
        .faces()
        .any(|face| face.families.iter().any(|(name, _)| name == "MesloLGS NF"))
    {
        return;
    }
    let fallbacks = load_system_fallbacks_all();
    for ch in [
        '\u{e0b0}', '\u{e0b2}', '\u{f017}', '\u{f07c}', '\u{f113}', '\u{f126}', '\u{f179}',
    ] {
        assert!(
            fallbacks.iter().any(|(_, font)| {
                rustybuzz::Face::from_slice(&font.data, font.index)
                    .and_then(|face| face.glyph_index(ch))
                    .is_some()
            }),
            "missing fallback for {ch:?}"
        );
    }
}

#[cfg(target_os = "android")]
const ANDROID_SYSTEM_FONTS: &[&str] = &[
    "/system/fonts/NotoSansSymbols-Regular-Subsetted.ttf",
    "/system/fonts/NotoSansSymbols2-Regular.ttf",
    "/system/fonts/Roboto-Regular.ttf",
];

/// Zero-copy shared font byte buffer avoiding `Arc::from(Vec<u8>)` double-allocation
/// (which leaves freed 7+ MB regions inside macOS `Malloc Large (empty)`), and supporting
/// caller-provided read-only `mmap` backings without any `unsafe` inside `astra-text`.
#[derive(Clone)]
pub(crate) enum FontBytes {
    Vec(Arc<Vec<u8>>),
    Slice(Arc<[u8]>),
    Mapped(Arc<dyn AsRef<[u8]> + Send + Sync>),
}

struct SharedSlice(Arc<[u8]>);

impl AsRef<[u8]> for SharedSlice {
    #[inline]
    fn as_ref(&self) -> &[u8] {
        &self.0
    }
}

impl FontBytes {
    pub(crate) fn to_arc_slice(&self) -> Arc<[u8]> {
        match self {
            Self::Vec(v) => Arc::from(v.as_slice()),
            Self::Slice(s) => Arc::clone(s),
            Self::Mapped(m) => Arc::from((**m).as_ref()),
        }
    }

    /// Returns a zero-copy shared backing suitable for native rasterizer font providers.
    pub(crate) fn to_shared_bytes(&self) -> Arc<dyn AsRef<[u8]> + Send + Sync> {
        match self {
            Self::Vec(v) => Arc::clone(v) as Arc<dyn AsRef<[u8]> + Send + Sync>,
            Self::Slice(s) => Arc::new(SharedSlice(Arc::clone(s))),
            Self::Mapped(m) => Arc::clone(m),
        }
    }
}

impl std::ops::Deref for FontBytes {
    type Target = [u8];

    #[inline]
    fn deref(&self) -> &[u8] {
        match self {
            Self::Vec(v) => v.as_slice(),
            Self::Slice(s) => s,
            Self::Mapped(m) => (**m).as_ref(),
        }
    }
}

#[derive(Clone)]
pub(crate) struct LoadedFont {
    pub(crate) data: FontBytes,
    pub(crate) index: u32,
    /// The `wght` axis value to render a variable font at; `None` uses its default instance.
    pub(crate) weight: Option<f32>,
}

#[derive(Default)]
struct LazyFallbacks {
    initialized: bool,
    candidates: Vec<(PathBuf, u32)>,
    next_candidate: usize,
    loaded: Vec<(u8, LoadedFont)>,
}

fn shared_file_cache() -> &'static Mutex<HashMap<PathBuf, Weak<Vec<u8>>>> {
    static CACHE: OnceLock<Mutex<HashMap<PathBuf, Weak<Vec<u8>>>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Loads a font file into a zero-copy `Arc<Vec<u8>>`, deduplicating across primary slots,
/// lazy fallbacks, and app-registered custom fonts while letting replaced fonts free.
pub(crate) fn load_shared_font_file(path: &Path) -> Option<FontBytes> {
    if let Ok(guard) = shared_file_cache().lock() {
        if let Some(existing) = guard.get(path).and_then(Weak::upgrade) {
            return Some(FontBytes::Vec(existing));
        }
    }
    let bytes = std::fs::read(path).ok()?;
    let shared = Arc::new(bytes);
    if let Ok(mut guard) = shared_file_cache().lock() {
        guard.retain(|_, w| w.strong_count() > 0);
        guard.insert(path.to_path_buf(), Arc::downgrade(&shared));
    }
    Some(FontBytes::Vec(shared))
}

fn fallback_state() -> &'static Mutex<LazyFallbacks> {
    static STATE: OnceLock<Mutex<LazyFallbacks>> = OnceLock::new();
    STATE.get_or_init(|| Mutex::new(LazyFallbacks::default()))
}

/// Lazily loads the next system fallback font family on demand (100% safe, zero SIGBUS).
///
/// Resolves candidate `(PathBuf, index)` entries once and immediately drops the ~15 MB
/// `fontdb::Database` metadata index instead of retaining it across the process lifetime.
pub(crate) fn load_next_fallback(existing_len: usize) -> Option<(u8, LoadedFont)> {
    let mut state = fallback_state()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if existing_len < state.loaded.len() {
        return state.loaded.get(existing_len).cloned();
    }
    if !state.initialized {
        state.initialized = true;
        let mut db = Database::new();
        db.load_system_fonts();
        #[cfg(target_os = "android")]
        db.load_fonts_dir("/system/fonts");
        let mut seen_ids = HashSet::new();
        for &family in FALLBACK_FAMILIES {
            let query = Query {
                families: &[Family::Name(family)],
                weight: Weight::NORMAL,
                style: Style::Normal,
                ..Query::default()
            };
            if let Some(id) = db.query(&query) {
                if seen_ids.insert(id) {
                    if let Some(face) = db.face(id) {
                        if let Source::File(path) | Source::SharedFile(path, _) = &face.source {
                            state.candidates.push((path.clone(), face.index));
                        }
                    }
                }
            }
        }
        // `db` drops right here, freeing ~15 MB of fontdb metadata immediately!
    }
    while state.next_candidate < state.candidates.len() {
        let (path, index) = state.candidates[state.next_candidate].clone();
        state.next_candidate += 1;
        if let Some(data) = load_shared_font_file(&path) {
            let slot = FALLBACK_SLOT_BASE.saturating_add(state.loaded.len() as u8);
            let font = LoadedFont {
                data,
                index,
                weight: None,
            };
            state.loaded.push((slot, font.clone()));
            return Some((slot, font));
        }
    }
    None
}

#[cfg(test)]
fn load_system_fallbacks_all() -> Vec<(u8, LoadedFont)> {
    let mut out = Vec::new();
    while let Some(fb) = load_next_fallback(out.len()) {
        out.push(fb);
    }
    out
}

/// Discover primary system fonts using the shared [`Weak`] file cache so replaced fonts
/// (e.g. via [`crate::TextEngine::register_font_file`]) are immediately freed from RAM.
pub(crate) fn load_system_fonts() -> (
    [Option<LoadedFont>; PRIMARY_FONT_COUNT],
    Vec<(u8, LoadedFont)>,
) {
    let loaded = load_system_fonts_uncached();
    (loaded.primary, loaded.fallbacks)
}

fn load_system_fonts_uncached() -> SystemFonts {
    let mut db = Database::new();
    db.load_system_fonts();
    #[cfg(target_os = "android")]
    db.load_fonts_dir("/system/fonts");

    let sans = load_first_matching(
        &db,
        &[
            (
                &[
                    Family::Name("SF Pro Text"),
                    Family::Name("Helvetica Neue"),
                    Family::Name("Roboto"),
                    Family::Name("Noto Sans"),
                    Family::SansSerif,
                ],
                Weight::NORMAL,
                Style::Normal,
            ),
            (
                &[Family::Name("Arial"), Family::SansSerif],
                Weight::NORMAL,
                Style::Normal,
            ),
        ],
    );
    let sans_bold = load_first_matching(
        &db,
        &[
            (
                &[
                    Family::Name("SF Pro Display"),
                    Family::Name("Helvetica Neue"),
                    Family::Name("Roboto"),
                    Family::Name("Noto Sans"),
                    Family::SansSerif,
                ],
                Weight::BOLD,
                Style::Normal,
            ),
            (
                &[Family::Name("Arial"), Family::SansSerif],
                Weight::BOLD,
                Style::Normal,
            ),
        ],
    );
    let mono = load_first_matching(
        &db,
        &[
            (
                &[
                    Family::Name("SF Mono"),
                    Family::Name("Menlo"),
                    Family::Name("Droid Sans Mono"),
                    Family::Name("Roboto Mono"),
                    Family::Monospace,
                ],
                Weight::NORMAL,
                Style::Normal,
            ),
            (
                &[Family::Name("Courier New"), Family::Monospace],
                Weight::NORMAL,
                Style::Normal,
            ),
        ],
    );
    let sans_medium = load_first_matching(
        &db,
        &[
            (
                &[
                    Family::Name("SF Pro Text"),
                    Family::Name("Helvetica Neue"),
                    Family::Name("Roboto"),
                    Family::Name("Noto Sans"),
                    Family::SansSerif,
                ],
                Weight::MEDIUM,
                Style::Normal,
            ),
            (
                &[
                    Family::Name("SF Pro Display"),
                    Family::Name("Helvetica Neue"),
                    Family::Name("Roboto"),
                    Family::SansSerif,
                ],
                Weight::SEMIBOLD,
                Style::Normal,
            ),
            (
                &[Family::Name("Arial"), Family::SansSerif],
                Weight::NORMAL,
                Style::Normal,
            ),
        ],
    );
    let mono_bold = load_first_matching(
        &db,
        &[
            (
                &[
                    Family::Name("SF Mono"),
                    Family::Name("Menlo"),
                    Family::Name("Droid Sans Mono"),
                    Family::Name("Roboto Mono"),
                    Family::Monospace,
                ],
                Weight::BOLD,
                Style::Normal,
            ),
            (
                &[Family::Name("Courier New"), Family::Monospace],
                Weight::BOLD,
                Style::Normal,
            ),
        ],
    );
    let mono_italic = load_first_matching(
        &db,
        &[
            (
                &[
                    Family::Name("SF Mono"),
                    Family::Name("Menlo"),
                    Family::Name("Droid Sans Mono"),
                    Family::Name("Roboto Mono"),
                    Family::Monospace,
                ],
                Weight::NORMAL,
                Style::Italic,
            ),
            (
                &[Family::Name("Courier New"), Family::Monospace],
                Weight::NORMAL,
                Style::Italic,
            ),
            (
                &[
                    Family::Name("SF Mono"),
                    Family::Name("Menlo"),
                    Family::Name("Droid Sans Mono"),
                    Family::Monospace,
                ],
                Weight::NORMAL,
                Style::Normal,
            ),
        ],
    );

    #[allow(unused_mut)]
    let mut fallbacks = Vec::new();

    #[allow(unused_mut)]
    let mut fonts = [
        sans.map(|(_, f)| f),
        sans_bold.map(|(_, f)| f),
        mono.map(|(_, f)| f),
        sans_medium.map(|(_, f)| f),
        mono_bold.map(|(_, f)| f),
        mono_italic.map(|(_, f)| f),
        // Display: no system face; an app registers one (e.g. a brand display font).
        None,
        // SansSemiBold: optional dedicated 600-weight face; falls back to Sans/SansMedium.
        None,
    ];

    #[cfg(target_os = "android")]
    apply_android_file_fallbacks(&mut fonts, &mut fallbacks);

    SystemFonts {
        primary: fonts,
        fallbacks,
    }
}

#[cfg(target_os = "android")]
fn apply_android_file_fallbacks(
    fonts: &mut [Option<LoadedFont>; PRIMARY_FONT_COUNT],
    fallbacks: &mut Vec<(u8, LoadedFont)>,
) {
    let load_file = |path: &str| {
        load_shared_font_file(Path::new(path)).map(|data| LoadedFont {
            data,
            index: 0,
            weight: None,
        })
    };
    if fonts[0].is_none() {
        fonts[0] = load_file("/system/fonts/Roboto-Regular.ttf");
    }
    if fonts[1].is_none() {
        fonts[1] = load_file("/system/fonts/Roboto-Bold.ttf")
            .or_else(|| load_file("/system/fonts/Roboto-Regular.ttf"));
    }
    if fonts[2].is_none() {
        fonts[2] = load_file("/system/fonts/DroidSansMono.ttf")
            .or_else(|| load_file("/system/fonts/Roboto-Regular.ttf"));
    }
    if fonts[3].is_none() {
        fonts[3] = load_file("/system/fonts/Roboto-Medium.ttf")
            .or_else(|| load_file("/system/fonts/Roboto-Regular.ttf"));
    }
    if fonts[4].is_none() {
        fonts[4] = load_file("/system/fonts/DroidSansMono.ttf")
            .or_else(|| load_file("/system/fonts/Roboto-Bold.ttf"));
    }
    if fonts[5].is_none() {
        fonts[5] = load_file("/system/fonts/DroidSansMono.ttf")
            .or_else(|| load_file("/system/fonts/Roboto-Regular.ttf"));
    }
    for &path in ANDROID_SYSTEM_FONTS {
        if let Some(font) = load_file(path) {
            let slot = FALLBACK_SLOT_BASE.saturating_add(fallbacks.len() as u8);
            fallbacks.push((slot, font));
        }
    }
}

fn load_first_matching(
    db: &Database,
    candidates: &[(&[Family<'_>], Weight, Style)],
) -> Option<(ID, LoadedFont)> {
    for (families, weight, style) in candidates {
        let query = Query {
            families,
            weight: *weight,
            style: *style,
            ..Query::default()
        };
        if let Some(found) = load_query(db, &query) {
            return Some(found);
        }
    }
    None
}

fn load_query(db: &Database, query: &Query<'_>) -> Option<(ID, LoadedFont)> {
    let id = db.query(query)?;
    let face = db.face(id)?;
    let index = face.index;
    let data = match &face.source {
        Source::Binary(bytes) => Some(FontBytes::Slice(Arc::from(bytes.as_ref().as_ref()))),
        Source::File(path) | Source::SharedFile(path, _) => load_shared_font_file(path),
    }?;
    Some((
        id,
        LoadedFont {
            data,
            index,
            weight: None,
        },
    ))
}
