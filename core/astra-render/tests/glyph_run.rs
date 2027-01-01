use astra_render::{ColorRgba, DrawCommand, Glyph, GlyphRun};
use std::sync::Arc;

#[test]
fn compositing_moves_glyphs_and_tints_them_without_copying_the_font() {
    let font: Arc<[u8]> = Arc::from([4, 2, 6]);
    let glyphs = vec![Glyph {
        id: 23,
        x: 0.75,
        y: 8.0,
        font_size: 10.0,
    }];
    let cmd = DrawCommand::GlyphRun {
        run: GlyphRun::new(font.clone(), glyphs),
        origin: (2.0, 4.0),
        color: ColorRgba {
            r: 1.0,
            g: 0.3,
            b: 0.0,
            a: 0.5,
        },
    };
    let moved = cmd.translate(20.0, 3.0).scale_opacity(0.4);
    let DrawCommand::GlyphRun {
        origin,
        color,
        ref run,
    } = moved
    else {
        panic!("expected glyph run")
    };
    assert_eq!(origin, (22.0, 7.0));
    assert_eq!(color.a, 0.2);
    assert!(Arc::ptr_eq(&font, &run.font));
    assert_eq!(run.glyphs[0].x, 0.75);
    assert!(!format!("{moved:?}").contains("[4, 2, 6]"));
    let serialized = serde_json::to_string(&moved).unwrap();
    assert_eq!(
        serde_json::from_str::<DrawCommand>(&serialized).unwrap(),
        moved
    );
}
