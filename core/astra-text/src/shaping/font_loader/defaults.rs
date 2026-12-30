use fontdb::{Database, Family, Query};

/// On minimal installations the generic family can point at an absent font.
/// Keep a working system preference, otherwise choose an installed text face.
pub(super) fn resolve_generic_families(db: &mut Database) {
    let sans = ["DejaVu Sans", "Liberation Sans", "Ubuntu", "Arial"];
    let mono = [
        "DejaVu Sans Mono",
        "Liberation Mono",
        "Ubuntu Mono",
        "Courier New",
    ];
    if !available(db, Family::SansSerif) {
        if let Some(name) = installed(db, &sans).or_else(|| readable_face(db)) {
            db.set_sans_serif_family(name);
        }
    }
    if !available(db, Family::Monospace) {
        if let Some(name) = installed(db, &mono) {
            db.set_monospace_family(name);
        }
    }
}

fn available(db: &Database, family: Family<'_>) -> bool {
    db.query(&Query {
        families: &[family],
        ..Query::default()
    })
    .is_some()
}

fn installed(db: &Database, names: &[&str]) -> Option<String> {
    names
        .iter()
        .find(|name| available(db, Family::Name(name)))
        .map(|s| s.to_string())
}

fn readable_face(db: &Database) -> Option<String> {
    db.faces().find_map(|face| {
        let (_, font) = super::load_face(db, face.id)?;
        let parsed = rustybuzz::Face::from_slice(&font.data, font.index)?;
        parsed.glyph_index('A')?;
        parsed.glyph_index('0')?;
        Some(face.families.first()?.0.clone())
    })
}
