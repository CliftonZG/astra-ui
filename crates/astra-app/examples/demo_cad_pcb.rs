//! Live Demo: Precision CAD Vector Pen & Multi-Layer PCB Layout Workbench.
//!
//! Run with:
//! `cargo run -p astra-app --example demo_cad_pcb`

use astra::prelude::*;
use astra::ui_widgets::draw_ctx::DrawCtx;
use astra_app::{run_app, AppConfig};
use astra_style_layout::ThemeTokens;
use std::cell::RefCell;
use std::rc::Rc;

#[derive(Clone, Copy, PartialEq, Eq)]
enum CadTab {
    Vector,
    Pcb,
}

fn seed_cad() -> CadVectorState {
    let mut cad = CadVectorState::new(vec![
        BezierAnchor {
            pos: CadPoint::new(112.0, 272.0),
            handle_in: CadPoint::new(80.0, 320.0),
            handle_out: CadPoint::new(160.0, 128.0),
        },
        BezierAnchor {
            pos: CadPoint::new(368.0, 144.0),
            handle_in: CadPoint::new(288.0, 96.0),
            handle_out: CadPoint::new(464.0, 192.0),
        },
        BezierAnchor {
            pos: CadPoint::new(624.0, 288.0),
            handle_in: CadPoint::new(544.0, 352.0),
            handle_out: CadPoint::new(688.0, 240.0),
        },
    ]);
    cad.dimensions.push(DimensionCallout {
        start: CadPoint::new(112.0, 352.0),
        end: CadPoint::new(624.0, 352.0),
        label: "512.0 mm".into(),
    });
    cad
}

fn seed_pcb() -> PcbBoardState {
    let mut board = PcbBoardState::new("Astra-RP2350-Carrier", 85.0, 56.0);
    board.pads = vec![
        PcbPad { id: 1, net: "3V3".into(), pos: CadPoint::new(96.0, 96.0), radius: 8.0, layer: CopperLayer::TopCopper },
        PcbPad { id: 2, net: "3V3".into(), pos: CadPoint::new(320.0, 96.0), radius: 8.0, layer: CopperLayer::TopCopper },
        PcbPad { id: 3, net: "SPI_CLK".into(), pos: CadPoint::new(96.0, 176.0), radius: 8.0, layer: CopperLayer::TopCopper },
        PcbPad { id: 4, net: "SPI_CLK".into(), pos: CadPoint::new(416.0, 224.0), radius: 8.0, layer: CopperLayer::TopCopper },
        PcbPad { id: 5, net: "GND".into(), pos: CadPoint::new(144.0, 288.0), radius: 8.0, layer: CopperLayer::BottomCopper },
        PcbPad { id: 6, net: "GND".into(), pos: CadPoint::new(544.0, 288.0), radius: 8.0, layer: CopperLayer::BottomCopper },
    ];
    board.traces = vec![
        PcbTrace {
            net: "3V3".into(),
            layer: CopperLayer::TopCopper,
            width: 3.5,
            points: vec![CadPoint::new(96.0, 96.0), CadPoint::new(208.0, 96.0), CadPoint::new(320.0, 96.0)],
        },
        PcbTrace {
            net: "GND".into(),
            layer: CopperLayer::BottomCopper,
            width: 4.0,
            points: vec![CadPoint::new(144.0, 288.0), CadPoint::new(340.0, 320.0), CadPoint::new(544.0, 288.0)],
        },
    ];
    board
}

fn main() {
    let tab = signal(CadTab::Vector);
    let tick = signal(0_u64);
    let cad = Rc::new(RefCell::new(seed_cad()));
    let pcb = Rc::new(RefCell::new(seed_pcb()));

    let cfg = AppConfig::default()
        .title("Astra UI — Precision CAD Vector Pen & Multi-Layer PCB Layout")
        .size(1160.0, 660.0);

    run_app(cfg, move || {
        let _ = tick.get();
        let active = tab.get();
        let theme = ThemeTokens::dark();
        let bump = move || tick.update(|n| *n += 1);

        let tabs = HStack::new(8.0)
            .push(button("CAD Vector Pen").style(if active == CadTab::Vector { ButtonStyle::Primary } else { ButtonStyle::Secondary }).selected(active == CadTab::Vector).on_click(move || tab.set(CadTab::Vector)))
            .push(button("PCB Layout & Ratsnest").style(if active == CadTab::Pcb { ButtonStyle::Primary } else { ButtonStyle::Secondary }).selected(active == CadTab::Pcb).on_click(move || tab.set(CadTab::Pcb)));

        let mut root = VStack::new(10.0)
            .push(Text::new("Precision CAD / Vector & PCB Workbench").font_size(17.0))
            .push(tabs);

        if active == CadTab::Vector {
            let cad_draw = Rc::clone(&cad);
            let cad_ptr = Rc::clone(&cad);
            let canvas = interactive_canvas_view(
                "cad_bezier_canvas",
                1080.0,
                460.0,
                move |rect, dl| {
                    let mut ctx = DrawCtx::new(rect, dl, None);
                    paint_cad_vector_canvas(&mut ctx, &cad_draw.borrow(), &ThemeTokens::dark());
                },
                move |ev| {
                    if let CanvasPointerEvent::Down { x, y, .. } = ev {
                        let mut c = cad_ptr.borrow_mut();
                        if let Some(idx) = hit_test_anchor(&c, x, y) {
                            c.selected_anchor = Some(idx);
                        } else if let Some(sel) = c.selected_anchor {
                            c.move_anchor(sel, CadPoint::new(x, y));
                        }
                        bump();
                    }
                },
            );

            let tools = HStack::new(8.0)
                .push(button("Toggle Ortho Lock").style(ButtonStyle::Primary).on_click({
                    let cad = Rc::clone(&cad);
                    move || {
                        let mut c = cad.borrow_mut();
                        c.ortho_lock = !c.ortho_lock;
                        bump();
                    }
                }))
                .push(button("Toggle Closed Path").style(ButtonStyle::Secondary).on_click({
                    let cad = Rc::clone(&cad);
                    move || {
                        let mut c = cad.borrow_mut();
                        c.closed = !c.closed;
                        bump();
                    }
                }));

            root = root
                .push(tools)
                .push(Text::new("Tip: Click any anchor square to select it, then click the grid to reposition it with snap.").font_size(11.0))
                .push(canvas);
        } else {
            let pcb_draw = Rc::clone(&pcb);
            let canvas = canvas_view("pcb_layout_canvas", 840.0, 460.0, move |rect, dl| {
                let mut ctx = DrawCtx::new(rect, dl, None);
                paint_pcb_layout(&mut ctx, &pcb_draw.borrow(), &ThemeTokens::dark());
            });

            let tools = HStack::new(8.0)
                .push(button("Toggle Top Copper").style(ButtonStyle::Secondary).on_click({
                    let pcb = Rc::clone(&pcb);
                    move || {
                        pcb.borrow_mut().toggle_layer(CopperLayer::TopCopper);
                        bump();
                    }
                }))
                .push(button("Toggle Bottom Copper").style(ButtonStyle::Secondary).on_click({
                    let pcb = Rc::clone(&pcb);
                    move || {
                        pcb.borrow_mut().toggle_layer(CopperLayer::BottomCopper);
                        bump();
                    }
                }))
                .push(button("Toggle Ratsnest").style(ButtonStyle::Secondary).on_click({
                    let pcb = Rc::clone(&pcb);
                    move || {
                        let mut p = pcb.borrow_mut();
                        p.show_ratsnest = !p.show_ratsnest;
                        bump();
                    }
                }))
                .push(button("Auto-Route SPI_CLK").style(ButtonStyle::Primary).on_click({
                    let pcb = Rc::clone(&pcb);
                    move || {
                        let mut p = pcb.borrow_mut();
                        if !p.traces.iter().any(|t| t.net == "SPI_CLK") {
                            p.traces.push(PcbTrace {
                                net: "SPI_CLK".into(),
                                layer: CopperLayer::TopCopper,
                                width: 3.0,
                                points: vec![
                                    CadPoint::new(96.0, 176.0),
                                    CadPoint::new(260.0, 176.0),
                                    CadPoint::new(308.0, 224.0),
                                    CadPoint::new(416.0, 224.0),
                                ],
                            });
                        }
                        bump();
                    }
                }));

            root = root.push(tools).push(
                HStack::new(12.0)
                    .push(canvas)
                    .push(pcb_layer_stackup_view(&pcb.borrow(), &theme)),
            );
        }

        container(root).pad(14.0).background(theme.background)
    });
}
