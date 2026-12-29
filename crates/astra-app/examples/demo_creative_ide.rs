//! Live Demo: Figma / Blender / DAW Creative Studio + VS Code / Zed-class IDE.
//!
//! Switch tabs at the top to explore all four pro-tool studios live in one window.
//!
//! Run with:
//! `cargo run -p astra-app --example demo_creative_ide`

use astra::prelude::*;
use astra::ui_widgets::draw_ctx::DrawCtx;
use astra_app::{run_app, AppConfig};
use astra_render::Rect;
use astra_style_layout::{Color, ThemeTokens};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum StudioTab {
    Figma,
    Blender,
    Daw,
    Ide,
}

fn main() {
    let active_tab = signal(StudioTab::Figma);
    let gizmo_mode = signal(GizmoMode::Translate);

    let cfg = AppConfig::default()
        .title("Astra UI — Figma / Blender / DAW / IDE Pro-Tool Showcase")
        .size(1120.0, 680.0);

    run_app(cfg, move || {
        let tab = active_tab.get();
        let theme = ThemeTokens::dark();

        let tab_btn = |label: &'static str, target: StudioTab| {
            button(label)
                .style(if tab == target { ButtonStyle::Primary } else { ButtonStyle::Ghost })
                .selected(tab == target)
                .on_click(move || active_tab.set(target))
        };

        let tabs = HStack::new(8.0)
            .push(tab_btn("Figma Design", StudioTab::Figma))
            .push(tab_btn("Blender 3D & Nodes", StudioTab::Blender))
            .push(tab_btn("DAW Timeline & Piano Roll", StudioTab::Daw))
            .push(tab_btn("VS Code / Zed IDE", StudioTab::Ide));

        let body: VStack = match tab {
            StudioTab::Figma => {
                let layer = DesignLayer {
                    id: 1,
                    name: "Primary Card".into(),
                    kind: DesignLayerKind::AutoLayout,
                    depth: 1,
                    bounds: Rect::new(40.0, 40.0, 200.0, 120.0),
                    rotation_deg: 0.0,
                    corner_radius: 14.0,
                    opacity: 1.0,
                    blend_mode: BlendMode::Normal,
                    visible: true,
                    locked: false,
                    selected: true,
                    auto_layout: Some(AutoLayoutProps { horizontal: false, gap: 10.0, padding_x: 16.0, padding_y: 16.0 }),
                    fills: vec![PaintLayer { color: theme.surface, opacity: 1.0, visible: true }],
                    strokes: vec![],
                };
                let artboard = canvas_view("figma_live_artboard", 460.0, 320.0, move |rect, dl| {
                    let mut ctx = DrawCtx::new(rect, dl, None);
                    let t = ThemeTokens::dark();
                    ctx.clear(Color::rgba(0.08, 0.09, 0.12, 1.0), 10.0);
                    paint_design_rulers_and_distance(&mut ctx, Rect::new(40.0, 40.0, 150.0, 110.0), Rect::new(240.0, 40.0, 150.0, 110.0), &t);
                    paint_color_wheel(&mut ctx, 370.0, 235.0, 46.0, 215.0);
                });
                VStack::new(0.0).push(
                    HStack::new(12.0)
                        .push(figma_layer_tree_view(std::slice::from_ref(&layer), &theme))
                        .push(artboard)
                        .push(figma_inspector_view(&layer, &theme)),
                )
            }
            StudioTab::Blender => {
                let mode = gizmo_mode.get();
                let viewport = canvas_view("blender_live_vp", 980.0, 440.0, move |rect, dl| {
                    let mut ctx = DrawCtx::new(rect, dl, None);
                    let t = ThemeTokens::dark();
                    let nodes = vec![
                        ShaderNode {
                            id: 1,
                            title: "Noise Texture".into(),
                            x: 30.0,
                            y: 30.0,
                            width: 150.0,
                            inputs: vec![("Scale".into(), NodeSocketType::Float)],
                            outputs: vec![("Color".into(), NodeSocketType::Color)],
                        },
                        ShaderNode {
                            id: 2,
                            title: "Principled BSDF".into(),
                            x: 240.0,
                            y: 30.0,
                            width: 160.0,
                            inputs: vec![("Base Color".into(), NodeSocketType::Color)],
                            outputs: vec![("BSDF".into(), NodeSocketType::Shader)],
                        },
                    ];
                    let wires = vec![NodeWire { from_node: 1, from_output: 0, to_node: 2, to_input: 0 }];
                    paint_shader_node_graph(&mut ctx, &nodes, &wires, &t);
                    paint_transform_gizmo(&mut ctx, 620.0, 120.0, 64.0, mode, Some(GizmoAxis::X));
                    let tracks = vec![DopeTrack {
                        name: "Cube.RotZ".into(),
                        keyframes: vec![(0, KeyframeInterp::Bezier), (35, KeyframeInterp::Linear), (80, KeyframeInterp::Constant)],
                    }];
                    paint_dope_sheet(&mut ctx, &tracks, 35, 100, &t);
                });
                let mode_bar = HStack::new(8.0)
                    .push(button("Translate").style(ButtonStyle::Secondary).on_click(move || gizmo_mode.set(GizmoMode::Translate)))
                    .push(button("Rotate").style(ButtonStyle::Secondary).on_click(move || gizmo_mode.set(GizmoMode::Rotate)))
                    .push(button("Scale").style(ButtonStyle::Secondary).on_click(move || gizmo_mode.set(GizmoMode::Scale)));
                VStack::new(10.0).push(mode_bar).push(viewport)
            }
            StudioTab::Daw => {
                let transport = DawTransport { playhead_beat: 5.25, playing: true, ..DawTransport::default() };
                let tracks = vec![DawTrack {
                    name: "Bass Synth".into(),
                    color: Color::rgba(0.28, 0.56, 0.96, 1.0),
                    volume_db: -2.4,
                    pan: 0.0,
                    peak_level: 0.82,
                    muted: false,
                    solo: false,
                    armed: true,
                    clips: vec![ArrangementClip { title: "Main Groove".into(), start_beat: 0.0, length_beats: 8.0, color: Color::rgba(0.28, 0.56, 0.96, 0.72) }],
                    inserts: vec!["Compressor".into()],
                }];
                let t_clone = tracks.clone();
                let timeline = canvas_view("daw_live_timeline", 980.0, 260.0, move |rect, dl| {
                    let mut ctx = DrawCtx::new(rect, dl, None);
                    let t = ThemeTokens::dark();
                    paint_arrangement_timeline(&mut ctx, &t_clone, &transport, 16.0, &t);
                    paint_vu_meter(&mut ctx, 945.0, 20.0, 16.0, 210.0, 0.82);
                });
                VStack::new(10.0)
                    .push(timeline)
                    .push(daw_mixer_view(&tracks, &transport, &theme))
            }
            StudioTab::Ide => {
                let mut ed = IdeCodeEditor::new("crates/astra/src/lib.rs", "Rust", "pub fn render_frame() {\n    let dt = 0.016;\n    step_all(dt);\n}");
                ed.breadcrumbs = vec!["crates".into(), "astra".into(), "render_frame".into()];
                ed.sticky_scopes = vec!["pub fn render_frame() {".into()];
                ed.toggle_breakpoint(1);
                ed.ghost_completion = Some((2, " // 60 FPS".into()));

                let ed_mini = ed.clone();
                let minimap = canvas_view("ide_live_minimap", 110.0, 220.0, move |rect, dl| {
                    let mut ctx = DrawCtx::new(rect, dl, None);
                    paint_code_minimap(&mut ctx, &ed_mini, 0, 4, &ThemeTokens::dark());
                });

                let dbg = DebuggerState {
                    running: true,
                    paused: true,
                    frames: vec![StackFrameItem { function: "render_frame".into(), file: "lib.rs".into(), line: 2, active: true }],
                    variables: vec![DebugVariable { name: "dt".into(), value: "0.016".into(), type_name: "f32".into() }],
                };
                let changes = vec![GitChangeEntry { path: "crates/astra/src/lib.rs".into(), status: GitFileStatus::Modified, staged: true }];
                VStack::new(0.0).push(
                    HStack::new(12.0)
                        .push(ide_code_editor_view(&ed, &theme))
                        .push(minimap)
                        .push(VStack::new(10.0).push(debugger_panel_view(&dbg, &theme)).push(git_source_control_view("main", "feat: live IDE demo", &changes, &theme))),
                )
            }
        };

        VStack::new(12.0).push(tabs).push(body).pad(16.0)
    });
}
