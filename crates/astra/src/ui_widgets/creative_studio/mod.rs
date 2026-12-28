//! Creative Studio GUI suite for Figma, Blender, and DAW (Ableton/Logic/FL) class apps.

pub mod blender_viewport;
pub mod daw_studio;
pub mod figma_layers;

pub use blender_viewport::{
    hit_test_gizmo_axis, paint_dope_sheet, paint_shader_node_graph, paint_transform_gizmo,
    DopeTrack, GizmoAxis, GizmoMode, KeyframeInterp, NodeSocketType, NodeWire, ShaderNode,
};
pub use daw_studio::{
    daw_mixer_view, paint_arrangement_timeline, paint_piano_roll, paint_vu_meter, ArrangementClip,
    DawTrack, DawTransport, MidiNote,
};
pub use figma_layers::{
    figma_inspector_view, figma_layer_tree_view, paint_color_wheel,
    paint_design_rulers_and_distance, AutoLayoutProps, BlendMode, DesignLayer, DesignLayerKind,
    PaintLayer,
};
