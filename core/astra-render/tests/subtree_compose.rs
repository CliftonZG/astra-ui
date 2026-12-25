use astra_render::{
    ColorRgba, DisplayList, DrawCommand, Rect, RenderTree, TextAlign, TextWeightStyle, Transform2D,
};

fn rgba(r: f32, g: f32, b: f32, a: f32) -> ColorRgba {
    ColorRgba { r, g, b, a }
}

#[test]
fn transform_2d_default_is_identity_and_roundtrips_serde() {
    let t = Transform2D::default();
    assert_eq!(t.translate, (0.0, 0.0));
    assert_eq!(t.scale, (1.0, 1.0));
    assert_eq!(t, Transform2D::identity());

    let custom = Transform2D {
        translate: (12.5, -8.0),
        scale: (1.5, 2.0),
    };
    let json = serde_json::to_string(&custom).expect("serialize Transform2D");
    let decoded: Transform2D = serde_json::from_str(&json).expect("deserialize Transform2D");
    assert_eq!(decoded, custom);
}

#[test]
fn display_list_translate_offsets_rects_origins_and_hairlines() {
    let color = rgba(0.8, 0.2, 0.4, 1.0);
    let mut dl = DisplayList::new();
    dl.push(DrawCommand::FillRect {
        rect: Rect::new(10.0, 20.0, 100.0, 40.0),
        color,
    });
    dl.push(DrawCommand::TextRun {
        origin: (15.0, 35.0),
        text: "hi".to_string(),
        font_size: 14.0,
        color,
    });
    dl.push(DrawCommand::StyledTextRun {
        origin: (25.0, 45.0),
        text: "bold".to_string(),
        font_size: 16.0,
        style: TextWeightStyle::SansBold,
        color,
    });
    dl.push(DrawCommand::AlignedTextRun {
        rect: Rect::new(0.0, 5.0, 80.0, 20.0),
        text: "center".to_string(),
        font_size: 12.0,
        style: TextWeightStyle::Sans,
        align: TextAlign::Center,
        color,
    });
    dl.push(DrawCommand::Hairline {
        x0: 4.0,
        y0: 8.5,
        x1: 104.0,
        y1: 8.5,
        color,
    });
    dl.push(DrawCommand::Ripple {
        rect: Rect::new(2.0, 3.0, 50.0, 50.0),
        radius: 6.0,
        center: (27.0, 28.0),
        ripple_radius: 18.0,
        color,
    });
    dl.push(DrawCommand::PushClip {
        rect: Rect::new(1.0, 2.0, 90.0, 80.0),
    });
    dl.push(DrawCommand::PopClip);

    let moved = dl.translate(30.0, -10.0);
    // Original display list remains untouched.
    assert_eq!(
        dl.commands[0],
        DrawCommand::FillRect {
            rect: Rect::new(10.0, 20.0, 100.0, 40.0),
            color,
        }
    );

    assert_eq!(
        moved.commands[0],
        DrawCommand::FillRect {
            rect: Rect::new(40.0, 10.0, 100.0, 40.0),
            color,
        }
    );
    assert_eq!(
        moved.commands[1],
        DrawCommand::TextRun {
            origin: (45.0, 25.0),
            text: "hi".to_string(),
            font_size: 14.0,
            color,
        }
    );
    assert_eq!(
        moved.commands[2],
        DrawCommand::StyledTextRun {
            origin: (55.0, 35.0),
            text: "bold".to_string(),
            font_size: 16.0,
            style: TextWeightStyle::SansBold,
            color,
        }
    );
    assert_eq!(
        moved.commands[3],
        DrawCommand::AlignedTextRun {
            rect: Rect::new(30.0, -5.0, 80.0, 20.0),
            text: "center".to_string(),
            font_size: 12.0,
            style: TextWeightStyle::Sans,
            align: TextAlign::Center,
            color,
        }
    );
    assert_eq!(
        moved.commands[4],
        DrawCommand::Hairline {
            x0: 34.0,
            y0: -1.5,
            x1: 134.0,
            y1: -1.5,
            color,
        }
    );
    assert_eq!(
        moved.commands[5],
        DrawCommand::Ripple {
            rect: Rect::new(32.0, -7.0, 50.0, 50.0),
            radius: 6.0,
            center: (57.0, 18.0),
            ripple_radius: 18.0,
            color,
        }
    );
    assert_eq!(
        moved.commands[6],
        DrawCommand::PushClip {
            rect: Rect::new(31.0, -8.0, 90.0, 80.0),
        }
    );
    assert_eq!(moved.commands[7], DrawCommand::PopClip);
}

#[test]
fn nested_subtree_emits_nested_push_clip_and_pop_clip_in_parent_child_order() {
    let vp = Rect::new(0.0, 0.0, 800.0, 600.0);
    let outer_rect = Rect::new(10.0, 10.0, 400.0, 300.0);
    let inner_rect = Rect::new(20.0, 20.0, 200.0, 150.0);
    let leaf_rect = Rect::new(30.0, 30.0, 80.0, 40.0);
    let sibling_rect = Rect::new(500.0, 10.0, 100.0, 100.0);

    let mut tree = RenderTree::new();
    // Insert child before parent to verify parent->child traversal beats raw insertion order.
    tree.insert(3, leaf_rect, None);
    tree.insert(1, outer_rect, None);
    tree.insert(2, inner_rect, None);
    tree.insert(4, sibling_rect, None);

    tree.set_parent(2, Some(1));
    tree.set_parent(3, Some(2));
    tree.set_clip_children(1, true);
    tree.set_clip_children(2, true);

    tree.rebuild_dirty_only(|id, rect| {
        let mut dl = DisplayList::new();
        dl.push(DrawCommand::FillRect {
            rect,
            color: rgba(id as f32 / 10.0, 0.5, 0.5, 1.0),
        });
        dl
    });

    let frame = tree.compose(vp);
    assert_eq!(frame.commands.len(), 8);
    assert!(matches!(frame.commands[0], DrawCommand::FillRect { rect, .. } if rect == outer_rect));
    assert_eq!(
        frame.commands[1],
        DrawCommand::PushClip { rect: outer_rect }
    );
    assert!(matches!(frame.commands[2], DrawCommand::FillRect { rect, .. } if rect == inner_rect));
    assert_eq!(
        frame.commands[3],
        DrawCommand::PushClip { rect: inner_rect }
    );
    assert!(matches!(frame.commands[4], DrawCommand::FillRect { rect, .. } if rect == leaf_rect));
    assert_eq!(frame.commands[5], DrawCommand::PopClip);
    assert_eq!(frame.commands[6], DrawCommand::PopClip);
    assert!(
        matches!(frame.commands[7], DrawCommand::FillRect { rect, .. } if rect == sibling_rect)
    );
}

#[test]
fn inherited_opacity_multiplies_down_subtree() {
    let vp = Rect::new(0.0, 0.0, 800.0, 600.0);
    let mut tree = RenderTree::new();
    tree.insert(1, Rect::new(0.0, 0.0, 300.0, 200.0), None);
    tree.insert(2, Rect::new(10.0, 10.0, 200.0, 120.0), None);
    tree.insert(3, Rect::new(20.0, 20.0, 100.0, 40.0), None);

    tree.set_parent(2, Some(1));
    tree.set_parent(3, Some(2));
    tree.set_opacity(1, 0.5);
    tree.set_opacity(2, 0.5);
    tree.set_opacity(3, 0.4);

    tree.rebuild_dirty_only(|id, rect| {
        let mut dl = DisplayList::new();
        let base_alpha = if id == 3 { 0.8 } else { 1.0 };
        dl.push(DrawCommand::FillRect {
            rect,
            color: rgba(1.0, 1.0, 1.0, base_alpha),
        });
        dl
    });

    let frame = tree.compose(vp);
    assert_eq!(frame.commands.len(), 3);

    let alphas: Vec<f32> = frame
        .commands
        .iter()
        .map(|cmd| match cmd {
            DrawCommand::FillRect { color, .. } => color.a,
            other => panic!("unexpected command: {other:?}"),
        })
        .collect();

    assert!((alphas[0] - 0.5).abs() < 1e-6, "root alpha: {}", alphas[0]);
    assert!(
        (alphas[1] - 0.25).abs() < 1e-6,
        "child alpha: {}",
        alphas[1]
    );
    // grandchild effective opacity = 0.5 * 0.5 * 0.4 = 0.1; base_alpha 0.8 * 0.1 = 0.08
    assert!(
        (alphas[2] - 0.08).abs() < 1e-6,
        "grandchild alpha: {}",
        alphas[2]
    );
}

#[test]
fn inherited_transform_offsets_descendants_and_clip_rect() {
    let vp = Rect::new(0.0, 0.0, 800.0, 600.0);
    let mut tree = RenderTree::new();
    tree.insert(1, Rect::new(10.0, 20.0, 200.0, 150.0), None);
    tree.insert(2, Rect::new(5.0, 5.0, 50.0, 30.0), None);

    tree.set_parent(2, Some(1));
    tree.set_clip_children(1, true);
    tree.set_transform(1, Transform2D::from_translation(100.0, 50.0));
    tree.set_transform(2, Transform2D::from_translation(15.0, -5.0));

    tree.rebuild_dirty_only(|_, rect| {
        let mut dl = DisplayList::new();
        dl.push(DrawCommand::FillRect {
            rect,
            color: rgba(0.2, 0.4, 0.6, 1.0),
        });
        dl
    });

    let frame = tree.compose(vp);
    assert_eq!(frame.commands.len(), 4);
    assert!(matches!(
        frame.commands[0],
        DrawCommand::FillRect { rect, .. } if rect == Rect::new(110.0, 70.0, 200.0, 150.0)
    ));
    assert_eq!(
        frame.commands[1],
        DrawCommand::PushClip {
            rect: Rect::new(110.0, 70.0, 200.0, 150.0),
        }
    );
    assert!(matches!(
        frame.commands[2],
        DrawCommand::FillRect { rect, .. } if rect == Rect::new(120.0, 50.0, 50.0, 30.0)
    ));
    assert_eq!(frame.commands[3], DrawCommand::PopClip);
}
