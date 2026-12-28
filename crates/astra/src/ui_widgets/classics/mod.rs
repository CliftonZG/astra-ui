//! Proven classic UI & interactive computing architectures reimagined for Astra UI:
//! - [`semantic_zoom`]: Pad++ / Piccolo2D Semantic Zoomable UI (ZUI)
//! - [`responder_chain`]: NeXTSTEP / AppKit zero-prop-drilling Command Responder Chain
//! - [`morphic_halo`]: Squeak / Morphic Live Direct-Manipulation Halos
//! - [`hyper_stack`]: HyperCard Stacks, Cards & Shared Backgrounds
//! - [`patch_graph`]: Quartz Composer / Pure Data Typed Reactive Patchbay
//! - [`constraint_canvas`]: Garnet / Cassowary Interactive Geometric Constraint Solver

pub mod constraint_canvas;
pub mod hyper_stack;
pub mod morphic_halo;
pub mod patch_graph;
pub mod pie_menu;
pub mod plumber;
pub mod responder_chain;
pub mod semantic_zoom;
pub mod tangle;

pub use constraint_canvas::{ConstraintSystem, GeoConstraint, GeoPoint, GeoPointId};
pub use hyper_stack::{render_hyper_stack, BackgroundSpec, CardSpec, HyperStack};
pub use morphic_halo::{HaloAction, HaloHandle, MorphOverride, MorphicHalo, MorphicOverlayState};
pub use patch_graph::{PatchError, PatchGraph, PatchNodeId, PatchOp, PatchWire};
pub use pie_menu::{slice_index_for_angle, PieItem, PieMenuConfig, PieMenuState, PieOutcome};
pub use plumber::{PlumbPattern, PlumbPayload, PlumbRoute, PlumbRule, Plumber};
pub use responder_chain::{Command, CommandResult, ResponderChain, ResponderId};
pub use semantic_zoom::{render_zui, SemanticZoomPolicy, ZoomLevel, ZuiNode};
pub use tangle::{TangleDoc, TangleModel, TangleSegment, TangleValues, TangleVar};
