//! System font discovery helpers backed by `fontdb`.

use fontdb::{Database, Family, Query, Source, Style, Weight, ID};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};

pub(crate) const PRIMARY_FONT_COUNT: usize = 7;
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

#[derive(Clone)]
pub(crate) struct LoadedFont {
    pub(crate) data: Arc<[u8]>,
    pub(crate) index: u32,
    /// The `wght` axis value to render a variable font at; `None` uses its default instance.
    pub(crate) weight: Option<f32>,
}

#[derive(Default)]
struct LazyFallbacks {
    db: Option<Database>,
    loaded: Vec<(u8, LoadedFont)>,
    seen_ids: HashSet<ID>,
    file_cache: HashMap<PathBuf, Arc<[u8]>>,
    next_family: usize,
}

fn fallback_state() -> &'static Mutex<LazyFallbacks> {
    static STATE: OnceLock<Mutex<LazyFallbacks>> = OnceLock::new();
    STATE.get_or_init(|| Mutex::new(LazyFallbacks::default()))
}

/// Lazily loads the next system fallback font family on demand (100% safe, zero SIGBUS).
///
/// Returns `Some((slot, font))` when a new fallback font becomes available, or `None`
/// when all [`FALLBACK_FAMILIES`] have been exhausted.
pub(crate) fn load_next_fallback(existing_len: usize) -> Option<(u8, LoadedFont)> {
    let mut state = fallback_state()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if existing_len < state.loaded.len() {
        return state.loaded.get(existing_len).cloned();
    }
    if state.next_family >= FALLBACK_FAMILIES.len() {
        return None;
    }
    if state.db.is_none() {
        let mut db = Database::new();
        db.load_system_fonts();
        #[cfg(target_os = "android")]
        db.load_fonts_dir("/system/fonts");
        state.db = Some(db);
    }
    while state.next_family < FALLBACK_FAMILIES.len() {
        let family = FALLBACK_FAMILIES[state.next_family];
        state.next_family += 1;
        let query = Query {
            families: &[Family::Name(family)],
            weight: Weight::NORMAL,
            style: Style::Normal,
            ..Query::default()
        };
        let found = {
            let LazyFallbacks { db, file_cache, .. } = &mut *state;
            db.as_ref().and_then(|d| load_query(d, &query, file_cache))
        };
        if let Some((id, font)) = found {
            if state.seen_ids.insert(id) {
                let slot = FALLBACK_SLOT_BASE.saturating_add(state.loaded.len() as u8);
                state.loaded.push((slot, font.clone()));
                return Some((slot, font));
            }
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

/// Discover primary system fonts once per process. Fallback CJK/symbol/emoji fonts
/// are loaded lazily via [`load_next_fallback`] only when an unmapped glyph appears.
pub(crate) fn load_system_fonts() -> (
    [Option<LoadedFont>; PRIMARY_FONT_COUNT],
    Vec<(u8, LoadedFont)>,
) {
    static CACHE: OnceLock<SystemFonts> = OnceLock::new();
    let cached = CACHE.get_or_init(load_system_fonts_uncached);
    (cached.primary.clone(), cached.fallbacks.clone())
}

fn load_system_fonts_uncached() -> SystemFonts {
    let mut db = Database::new();
    db.load_system_fonts();
    #[cfg(target_os = "android")]
    db.load_fonts_dir("/system/fonts");
    let mut file_cache: HashMap<PathBuf, Arc<[u8]>> = HashMap::new();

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
        &mut file_cache,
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
        &mut file_cache,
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
        &mut file_cache,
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
        &mut file_cache,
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
        &mut file_cache,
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
        &mut file_cache,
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
        std::fs::read(path).ok().map(|bytes| LoadedFont {
            data: Arc::from(bytes),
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
    file_cache: &mut HashMap<PathBuf, Arc<[u8]>>,
) -> Option<(ID, LoadedFont)> {
    for (families, weight, style) in candidates {
        let query = Query {
            families,
            weight: *weight,
            style: *style,
            ..Query::default()
        };
        if let Some(found) = load_query(db, &query, file_cache) {
            return Some(found);
        }
    }
    None
}

fn load_query(
    db: &Database,
    query: &Query<'_>,
    file_cache: &mut HashMap<PathBuf, Arc<[u8]>>,
) -> Option<(ID, LoadedFont)> {
    let id = db.query(query)?;
    let face = db.face(id)?;
    let index = face.index;
    let data = match &face.source {
        Source::Binary(bytes) => Some(Arc::from(bytes.as_ref().as_ref())),
        Source::File(path) | Source::SharedFile(path, _) => {
            if let Some(cached) = file_cache.get(path) {
                Some(Arc::clone(cached))
            } else {
                let loaded: Arc<[u8]> = Arc::from(std::fs::read(path).ok()?);
                file_cache.insert(path.clone(), Arc::clone(&loaded));
                Some(loaded)
            }
        }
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
