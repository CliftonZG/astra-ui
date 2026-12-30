use super::*;

const BG: [u8; 4] = [10, 12, 16, 255];
const BLUE: ColorRgba = ColorRgba {
    r: 0.2,
    g: 0.4,
    b: 0.9,
    a: 1.0,
};

fn list(cmds: Vec<DrawCommand>) -> DisplayList {
    let mut dl = DisplayList::new();
    cmds.into_iter().for_each(|c| dl.push(c));
    dl
}

#[test]
fn rounded_rect_has_solid_core_clean_corner_and_antialiased_edge() {
    let mut cv = RgbaCanvas::new(20, 20, BG);
    cv.render(
        &list(vec![DrawCommand::RoundedRect {
            rect: Rect::new(4.0, 4.0, 12.0, 12.0),
            radius: 6.0,
            color: BLUE,
        }]),
        1.0,
    );
    assert_eq!(cv.pixel(10, 10), [51, 102, 230, 255]);
    assert_eq!(
        cv.pixel(4, 4),
        BG,
        "corner outside the radius stays background"
    );
    let edge = cv.pixel(4, 10);
    assert!(
        edge[2] > BG[2] && edge[2] < 230,
        "edge pixel is partially covered: {edge:?}"
    );
}

#[test]
fn clip_layer_opacity_and_gradient_compose() {
    let mut cv = RgbaCanvas::new(20, 10, [0, 0, 0, 255]);
    let full = Rect::new(0.0, 0.0, 20.0, 10.0);
    let white = ColorRgba {
        r: 1.0,
        g: 1.0,
        b: 1.0,
        a: 1.0,
    };
    cv.render(
        &list(vec![
            DrawCommand::PushClip {
                rect: Rect::new(0.0, 0.0, 10.0, 10.0),
            },
            DrawCommand::PushLayer {
                layer_id: 1,
                opacity: 0.5,
            },
            DrawCommand::FillRect {
                rect: full,
                color: white,
            },
            DrawCommand::PopLayer,
            DrawCommand::PopClip,
        ]),
        1.0,
    );
    assert_eq!(cv.pixel(5, 5)[0], 128);
    assert_eq!(cv.pixel(15, 5), [0, 0, 0, 255], "outside clip untouched");

    let mut g = RgbaCanvas::new(20, 10, [0, 0, 0, 255]);
    g.render(
        &list(vec![DrawCommand::LinearGradient {
            rect: full,
            radius: 0.0,
            angle_deg: 0.0,
            start_color: ColorRgba {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: 1.0,
            },
            end_color: white,
        }]),
        1.0,
    );
    assert!(g.pixel(1, 5)[0] < 40 && g.pixel(18, 5)[0] > 215);
}

#[test]
fn polygon_coverage_matches_area_and_output_is_deterministic() {
    let mut cv = RgbaCanvas::new(20, 20, [0, 0, 0, 255]);
    let white = ColorRgba {
        r: 1.0,
        g: 1.0,
        b: 1.0,
        a: 1.0,
    };
    cv.fill_polygon(&[(2.0, 2.0), (18.0, 2.0), (2.0, 18.0)], white);
    let sum: f32 = cv
        .pixels
        .as_chunks::<4>().0.iter()
        .map(|p| f32::from(p[0]) / 255.0)
        .sum();
    assert!(
        (sum - 128.0).abs() < 2.0,
        "coverage sum {sum} should approximate area 128"
    );

    let dl = list(vec![DrawCommand::Shadow {
        rect: Rect::new(5.0, 5.0, 8.0, 8.0),
        radius: 3.0,
        blur: 4.0,
        color: BLUE,
    }]);
    let (mut a, mut b) = (RgbaCanvas::new(20, 20, BG), RgbaCanvas::new(20, 20, BG));
    a.render(&dl, 1.0);
    b.render(&dl, 1.0);
    assert_eq!(a.pixel_hash(), b.pixel_hash());
    assert_eq!(a.diff_count(&b, 0), 0);
    assert_ne!(a.pixel(9, 9), BG, "shadow tints the canvas");

    let mut rip = RgbaCanvas::new(20, 20, BG);
    rip.render(
        &list(vec![DrawCommand::Ripple {
            rect: Rect::new(2.0, 2.0, 16.0, 16.0),
            radius: 4.0,
            center: (10.0, 10.0),
            ripple_radius: 6.0,
            color: ColorRgba { r: 1.0, g: 1.0, b: 1.0, a: 0.5 },
        }]),
        1.0,
    );
    assert!(rip.pixel(10, 10)[0] > BG[0], "ripple tints center");
    assert_eq!(rip.pixel(0, 0), BG, "ripple clipped outside rect");
}
