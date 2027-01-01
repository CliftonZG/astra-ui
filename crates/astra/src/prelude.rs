//! Focused day-to-day prelude for Astra UI applications.
//!
//! Low-level platform, i18n, animation, devtools, and rendering internals live in
//! their respective crates (`astra_platform`, `astra_animation`, `astra_render`, etc.).

pub use crate::paint::hover_anim::{clear_hover_transitions, has_active_hover_transitions};
pub use crate::paint::painter::{paint_animation_phase, set_paint_animation_phase};
pub use crate::events::{EventOutcome, PointerButton, UiEvent};
pub use crate::lazy::{lazy_column, lazy_row, LazyColumn, LazyRow};
#[cfg(feature = "math")]
pub use crate::math::{math, Math};
pub use crate::rich_text::{rich_text, rich_text_from_styled, shared_text, RichText};
pub use crate::rich_widgets::{
    grid, image_view, rgba_image, rgba_image_id, text_editor, Grid, ImageFit, ImageView,
    TextEditor,
};
pub use crate::text_area::{text_area, TextArea};
pub use crate::scroll::{scroll_view, ScrollView};
pub use crate::ui::{
    box_view, button, checkbox, container, divider, dot, hstack, icon, progress_bar, slider,
    spacer, switch, text, text_field, vertical_divider, vstack, zstack, Container, Divider, Dot,
    Icon, Spacer,
};
pub use crate::ui_widgets::canvas_paint::{
    canvas_view, clear_canvas_painters, interactive_canvas_view, register_canvas_painter,
    register_canvas_pointer_handler, CanvasPointerEvent,
};
pub use crate::ui_widgets::extra_ui::{
    badge, badge_count, badge_dot, chip, circular_progress, drag_value, dropdown_select,
    filter_chip, knob, range_slider, segmented_control, skeleton, spinbox, tab_row,
};
pub use crate::ui_widgets::gradient::{
    linear_gradient, linear_gradient_fill, radial_glow, radial_glow_fill, scroll_edge_fade_bottom,
    scroll_edge_fade_top, Gradient,
};
pub use crate::ui_widgets::bindings::{
    checkbox_bind, column_resize_handle, column_resize_handle_trailing, slider_bind, switch_bind,
    text_field_bind, text_field_bind_id,
};
pub use crate::{col, component, row, txt, AstraApp};
pub use astra_animation::{
    AnimationClock, CubicBezier, FrameAction, MotionScheme, MovieClip, ReducedMotionPolicy,
    SpringSpec, StaggerConfig, TrackEasing, TrackKeyframe, TweenSpec,
};
pub use astra_reactive::{
    batch, batch_updates, effect, memo, signal, untrack, CxMemo, CxSignal, Memo, Signal,
};
pub use astra_render::{
    hit_test_path, hit_test_stroke, path_bounds, FillRule, GradientDirection, MotionGuide,
    MotionPose, Scale9Grid, Scale9Patch, ShapeTween, TextAlign, VectorPath,
};
pub use astra_style_layout::{
    Color, Constraints, Length, Material3ColorScheme, Material3ControlStyle, ShapeMorph,
    ShapeScale, StateLayerRole, Style, StyleSheet, ThemeTokens, TonalPalette,
};
pub use astra_widgets::{
    clear_click_handlers, dock_titled, dock_view as dock, either_view, invoke_click_handler,
    register_click_handler, Button, ButtonStyle, CrossAlign, DividerStyle, DockLayout, DockPanel,
    DockView, EitherView, FlowDirection, FontWeightMode, HStack, MainJustify, PaneId, PaneRect,
    SemanticsRoleTag, SplitAxis, Text, TextAlignMode, TextField, VStack, View, ViewExt, ZStack,
};
#[cfg(feature = "classics")]
pub use crate::ui_widgets::classics::{
    render_hyper_stack, render_zui, BackgroundSpec, CardSpec, Command, CommandResult,
    ConstraintSystem, GeoConstraint, GeoPoint, GeoPointId, HaloAction, HyperStack, MorphicHalo,
    MorphicOverlayState, PatchError, PatchGraph, PatchNodeId, PatchOp, PieItem, PieMenuConfig,
    PieMenuState, PieOutcome, PlumbPattern, PlumbPayload, PlumbRoute, Plumber, ResponderChain,
    ResponderId, SemanticZoomPolicy, TangleDoc, TangleModel, TangleVar, ZoomLevel, ZuiNode,
};
#[cfg(feature = "whiteboard")]
pub use crate::ui_widgets::whiteboard::{
    AnchorSide, ArrowHead, BoardEditor, BoardElement, BoardScene, BoardShape, BoardTool,
    ConnectorEndpoint, ConnectorRouting, ElementId, FillStyle, GroupId, InkSample, InkStyle,
    RoughStyle, SnapGuide,
};
#[cfg(feature = "porting")]
pub use crate::ui_widgets::porting::{
    builtin_strategy, AndroidStrategy, CrossOsSymbolMap, DialogButtonOrder, ForeignNode,
    ForeignNodeAdapter, IOsStrategy, MacOsStrategy, NavChromeStyle, PlatformFamily,
    PlatformKeymap, PlatformMetrics, PlatformStrategy, PortingKit, SettingRow, SymbolResolver,
    SystemPattern, WindowsStrategy,
};
#[cfg(feature = "knowledge")]
pub use crate::ui_widgets::knowledge::{
    block_editor_view, code_block_view, database_view_switcher, db_calendar_view, db_gallery_view,
    db_kanban_view, db_table_view, db_timeline_view, detect_active_trigger, flashcard_review_view,
    obsidian_graph_hud, paint_math_box, parse_inline_spans, parse_math_preview, ActiveTrigger,
    BacklinkIndex, BlockDoc, BlockDropTarget, BlockEditorState, BlockId, BlockKind, BlockNode,
    BlockPlugin, BlockPluginRegistry, CalloutTone, CodeToken, ColumnAggregation,
    CrossBlockSelection, DatabaseCollection, DatabaseColumn, DatabaseRecord, DatabaseViewKind,
    DatabaseViewRegistry, DatabaseViewRenderer, DatabaseViewSpec, DefaultCodeHighlighter,
    EditorMode, FlashcardCard, GraphEdge, GraphEdgeKind, GraphFilter, GraphNode, GraphNodeKind,
    GraphPhysicsConfig, InlineMark, InlineSpan, KnowledgeGraph, MathBox, PdfAnnotationOverlay,
    PdfHighlightRect, PropertyType, PropertyValue, ReviewRating, SlashCommandItem,
    SyntaxHighlighter, TokenKind, TriggerKind, VisibleBlockRow,
};
#[cfg(feature = "ai-chat")]
pub use crate::ui_widgets::ai_chat::{
    approval_card_view, artifact_panel_view, chat_composer_view, chat_sidebar_view,
    chat_thread_view, chat_with_artifact_shell, citation_pill_view, deep_research_card_view,
    inline_diff_card_view, paint_voice_orb, reasoning_accordion_view, sources_rail_view,
    subagent_lanes_view, terminal_output_card_view, tool_call_card_view, voice_live_hud_view,
    ApprovalDecision, ApprovalRequest, ArtifactDoc, ArtifactKind, ArtifactTab, ArtifactVersion,
    CanvasComment, ChatMessage, CitationSource, ComposerAttachment, ComposerState,
    ConversationTree, DeepResearchProgress, DiffLine, DiffLineKind, InlineDiffCard,
    MessageFeedback, MessageId, MessagePart, MessagePartRegistry, MessagePartRenderer,
    MessageRole, ModelSpec, ReasoningTrace, ResearchStep, ResearchStepStatus, RiskLevel,
    SidebarChatEntry, StreamPhase, SubagentLane, TerminalOutputCard, ThinkingEffort, ThinkingStep,
    ToolCallCard, ToolCallStatus, VoiceLiveState, VoicePhase,
};
#[cfg(feature = "particles")]
pub use crate::ui_widgets::particles::{
    paint_glow_halo, EmitterConfig, EmitterShape, ForceField, Particle, ParticlePreset,
    ParticleShape, ParticleSystem, ScreenShake, ShockwaveEffect, TrailRibbonEffect,
};
#[cfg(feature = "creative-studio")]
pub use crate::ui_widgets::creative_studio::{
    daw_mixer_view, figma_inspector_view, figma_layer_tree_view, hit_test_gizmo_axis,
    paint_arrangement_timeline, paint_color_wheel, paint_design_rulers_and_distance,
    paint_dope_sheet, paint_piano_roll, paint_shader_node_graph, paint_transform_gizmo,
    paint_vu_meter, ArrangementClip, AutoLayoutProps, BlendMode, DawTrack, DawTransport,
    DesignLayer, DesignLayerKind, DopeTrack, GizmoAxis, GizmoMode, KeyframeInterp, MidiNote,
    NodeSocketType, NodeWire, PaintLayer, ShaderNode,
};
#[cfg(feature = "ide")]
pub use crate::ui_widgets::ide::{
    debugger_panel_view, filter_completions, git_source_control_view, ide_code_editor_view,
    lsp_completion_popup_view, lsp_hover_card_view, merge_conflict_banner_view,
    paint_code_minimap, problems_panel_view, workspace_search_panel_view, CompletionItem,
    CompletionKind, DebugVariable, DebuggerState, DiagnosticSeverity, EditorCursor,
    GitChangeEntry, GitFileStatus, GutterDiffKind, IdeCodeEditor, InlineDiagnostic,
    StackFrameItem, WorkspaceSearchHit,
};
#[cfg(feature = "spreadsheet")]
pub use crate::ui_widgets::spreadsheet::{
    drag_fill, evaluate_formula, export_sheet_csv, formula_bar_view, formula_dependencies,
    hit_test_cell, paint_spreadsheet_grid, parse_literal, pivot_summary, pivot_summary_view,
    recalculate_sheet, sheet_tabs_view, shift_formula_refs, CellCoord, CellError, CellFormat,
    CellRange, CellRecord, CellValue, ConditionalRule, NumberFormat, PivotRow, SheetGrid,
    COL_HEADER_HEIGHT, ROW_GUTTER_WIDTH,
};
#[cfg(feature = "video-nle")]
pub use crate::ui_widgets::video_nle::{
    compute_rgb_parade, hit_test_nle_timeline, magnetic_snap_frame, nle_inspector_view,
    nle_transport_view, paint_color_wheels, paint_nle_timeline, paint_rgb_scope, razor_split_clip,
    ripple_delete_clip, ripple_trim_out, ColorGrade, NleClip, NleTimeline, NleTrack, Timecode,
    TimelineHit, TrackKind, TransitionKind, RULER_HEIGHT, TRACK_HEADER_WIDTH,
};
#[cfg(feature = "terminal")]
pub use crate::ui_widgets::terminal::{
    ansi_256_color, append_command_block, feed_ansi_str, hit_test_terminal_cell, paint_mux_layout,
    paint_terminal_buffer, search_terminal_screen, tmux_status_bar_view, warp_blocks_view,
    CellAttr, CommandBlock, PaneNode, SplitDir, TermBuffer, TermCell, TermMultiplexer, CELL_H,
    CELL_W, TERM_DEFAULT_BG, TERM_DEFAULT_FG,
};
#[cfg(feature = "productivity")]
pub use crate::ui_widgets::productivity::{
    finder_breadcrumb_view, hit_test_calendar_grid, mail_reader_view, mail_sidebar_view,
    mail_thread_list_view, miller_columns_view, paint_calendar_week_grid, quicklook_preview_view,
    CalendarEvent, CalendarHit, CalendarWeekState, FsEntryKind, FsNode, MailMessage, MailState,
    MailThread, MailboxKind, MillerBrowserState, CAL_HEADER_H, CAL_TIME_GUTTER_W,
};
#[cfg(feature = "trading")]
pub use crate::ui_widgets::trading::{
    compute_sma, compute_vwap, hit_test_candle, order_book_ladder_view, order_ticket_view,
    paint_candlestick_chart, paint_depth_chart, positions_blotter_view, trade_tape_view, Candle,
    CandlestickChartState, ChartOverlay, OrderBookState, OrderSide, OrderStatus, OrderTicket,
    OrderType, Position, PriceLevel, Timeframe, TradeFill, TradingDeskState, WorkingOrder,
};
#[cfg(feature = "observability")]
pub use crate::ui_widgets::observability::{
    hit_test_flamegraph, hit_test_trace_row, log_explorer_view, paint_flamegraph,
    paint_trace_waterfall, span_inspector_view, FlameFrame, FlamegraphState, LogExplorerState,
    LogLevel, LogRecord, SpanStatus, TraceSpan, TraceWaterfallState, FLAME_HEADER_H, FLAME_ROW_H,
    TRACE_LABEL_W, TRACE_ROW_H, TRACE_RULER_H,
};
#[cfg(feature = "sql-studio")]
pub use crate::ui_widgets::sql_studio::{
    hit_test_er_table, paint_er_diagram, query_plan_view, row_inspector_view, sql_result_grid_view,
    ColumnDef, ErDiagramState, ForeignKeyEdge, PlanNode, PlanNodeKind, QueryPlanState,
    RelationKind, SqlCell, SqlResultSet, TableSchema, ER_COL_ROW_H, ER_HEADER_H, ER_TABLE_W,
};
#[cfg(feature = "network-workbench")]
pub use crate::ui_widgets::network_workbench::{
    format_hex_row, hex_inspector_view, hit_test_network_row, paint_timing_waterfall,
    request_builder_view, response_viewer_view, ApiRequest, ApiResponse, HeaderEntry,
    HexInspectorState, HttpMethod, NetworkEntry, NetworkWaterfallState, TimingBreakdown,
    NET_HEADER_H, NET_LABEL_W, NET_ROW_H,
};
#[cfg(feature = "cad-pcb")]
pub use crate::ui_widgets::cad_pcb::{
    eval_cubic_bezier, hit_test_anchor, paint_cad_vector_canvas, paint_pcb_layout,
    pcb_layer_stackup_view, snap_point, BezierAnchor, CadPoint, CadVectorState, CopperLayer,
    DimensionCallout, PcbBoardState, PcbPad, PcbTrace,
};
#[cfg(feature = "gantt")]
pub use crate::ui_widgets::gantt::{
    compute_resource_load, hit_test_gantt_row, paint_gantt_chart, resource_capacity_view,
    GanttState, GanttTask, GANTT_HEADER_H, GANTT_LABEL_W, GANTT_ROW_H,
};
#[cfg(feature = "telemetry")]
pub use crate::ui_widgets::telemetry::{
    paint_artificial_horizon, paint_radial_gauge, paint_waveform_monitor, synthetic_ecg_sample,
    telemetry_status_strip_view, AttitudeState, RadialGaugeSpec, WaveformChannel,
    WaveformMonitorState,
};
