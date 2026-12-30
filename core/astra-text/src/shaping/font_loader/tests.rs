use super::*;

#[test]
fn a_single_installed_text_face_can_supply_the_generic_sans_family() {
    let mut db = Database::new();
    db.load_font_data(crate::FALLBACK_SANS.to_vec());
    db.set_sans_serif_family("Unavailable family");
    defaults::resolve_generic_families(&mut db);
    let face = db.query(&Query {
        families: &[Family::SansSerif],
        ..Query::default()
    });
    assert!(face.is_some());
}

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
