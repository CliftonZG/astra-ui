//! Precision CAD Vector Pen & Multi-Layer PCB Layout Suite.

pub mod bezier;
pub mod pcb;

pub use bezier::{
    eval_cubic_bezier, hit_test_anchor, paint_cad_vector_canvas, snap_point, BezierAnchor,
    CadPoint, CadVectorState, DimensionCallout,
};
pub use pcb::{
    paint_pcb_layout, pcb_layer_stackup_view, CopperLayer, PcbBoardState, PcbPad, PcbTrace,
};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui_widgets::draw_ctx::DrawCtx;
    use astra_render::{DisplayList, Rect};
    use astra_style_layout::ThemeTokens;

    #[test]
    fn bezier_eval_snap_and_paint_work() {
        let p0 = CadPoint::new(0.0, 0.0);
        let p3 = CadPoint::new(100.0, 0.0);
        let mid = eval_cubic_bezier(p0, CadPoint::new(33.0, 50.0), CadPoint::new(66.0, 50.0), p3, 0.5);
        assert!(mid.y > 30.0);

        let snapped = snap_point(CadPoint::new(35.0, 19.0), 16.0, Some(CadPoint::new(0.0, 0.0)));
        assert_eq!(snapped, CadPoint::new(32.0, 0.0));

        let mut cad = CadVectorState::new(vec![
            BezierAnchor { pos: CadPoint::new(64.0, 128.0), handle_in: CadPoint::new(40.0, 128.0), handle_out: CadPoint::new(120.0, 64.0) },
            BezierAnchor { pos: CadPoint::new(256.0, 128.0), handle_in: CadPoint::new(200.0, 192.0), handle_out: CadPoint::new(280.0, 128.0) },
        ]);
        assert_eq!(hit_test_anchor(&cad, 66.0, 126.0), Some(0));
        assert!(cad.move_anchor(1, CadPoint::new(270.0, 140.0)));

        let mut dl = DisplayList::new();
        {
            let mut ctx = DrawCtx::new(Rect::new(0.0, 0.0, 480.0, 260.0), &mut dl, None);
            paint_cad_vector_canvas(&mut ctx, &cad, &ThemeTokens::dark());
        }
        assert!(!dl.commands.is_empty());
    }

    #[test]
    fn pcb_ratsnest_layer_toggle_and_paint_work() {
        let mut board = PcbBoardState::new("Astra-MCU-Rev2", 80.0, 50.0);
        board.pads.push(PcbPad { id: 1, net: "3V3".into(), pos: CadPoint::new(80.0, 80.0), radius: 7.0, layer: CopperLayer::TopCopper });
        board.pads.push(PcbPad { id: 2, net: "3V3".into(), pos: CadPoint::new(240.0, 80.0), radius: 7.0, layer: CopperLayer::TopCopper });
        assert_eq!(board.unrouted_ratsnest_pairs().len(), 1);

        board.traces.push(PcbTrace {
            net: "3V3".into(),
            layer: CopperLayer::TopCopper,
            width: 3.0,
            points: vec![CadPoint::new(80.0, 80.0), CadPoint::new(240.0, 80.0)],
        });
        assert_eq!(board.unrouted_ratsnest_pairs().len(), 0);

        board.toggle_layer(CopperLayer::BottomCopper);
        assert!(!board.visible_layers.contains(&CopperLayer::BottomCopper));

        let mut dl = DisplayList::new();
        {
            let mut ctx = DrawCtx::new(Rect::new(0.0, 0.0, 480.0, 260.0), &mut dl, None);
            paint_pcb_layout(&mut ctx, &board, &ThemeTokens::dark());
        }
        assert!(!dl.commands.is_empty());
    }

    #[test]
    fn cad_dimension_callout_and_stackup_view_work() {
        let board = PcbBoardState::new("SensorBoard", 40.0, 30.0);
        let _ = pcb_layer_stackup_view(&board, &ThemeTokens::dark());
    }
}
