//! The node graph's card look on the rig Schematic, the Mesh Stack level
//! and their frames (NG-90, NG-92; Sylvain, 2026-12-21, "mockup style"):
//! the colours of `docs/design/node-graph/mockup/mesh-stack-mockup.html`.
//! The canvas draws the shapes (`node_canvas/paint_card.rs`); this file
//! only picks the colours. The material board and the Node Material graph
//! use it too (plan 3.5), with their own stripes in `nodes/material_look.rs`.
//! Fixed colours, not the theme's: the mockup
//! is the reference, and every theme Operandi ships is dark.
//! *Provisional*: a departure from the UI Bible's look, waiting for the
//! maintainer's OK (docs/SPECIFICATION_QUESTIONS.md).
use crate::node_canvas::model::BoxLook;
use crate::node_canvas::style::CardLook;
use eframe::egui::Color32;

/// The page (mockup `.canvas`) and its dot grid.
pub(crate) const CANVAS: Color32 = Color32::from_rgb(0x22, 0x23, 0x27);
const GRID: Color32 = Color32::from_rgb(0x34, 0x36, 0x3c);
/// A node's body, border and header band (mockup `.node`, `.node .hd`
/// gradients' `#34363c`).
pub(crate) const NODE_FILL: Color32 = Color32::from_rgb(0x2e, 0x30, 0x35);
const NODE_OUTLINE: Color32 = Color32::from_rgb(0x4a, 0x4d, 0x55);
pub(crate) const NODE_HEADER: Color32 = Color32::from_rgb(0x34, 0x36, 0x3c);
/// Base Mesh and Result's header (mockup `.node.locked .hd`): no stripe.
pub(crate) const LOCKED_HEADER: Color32 = Color32::from_rgb(0x33, 0x35, 0x3b);
/// The family stripes on the Mesh Stack level (mockup `.node.step`,
/// `.selnode`, `.falloff`, `.link`); a rig mesh with a stack takes the
/// linked mesh's.
pub(crate) const STEP_STRIPE: Color32 = Color32::from_rgba_unmultiplied_const(242, 163, 58, 89);
pub(crate) const SELECTION_STRIPE: Color32 =
    Color32::from_rgba_unmultiplied_const(170, 120, 80, 204);
pub(crate) const FALLOFF_STRIPE: Color32 =
    Color32::from_rgba_unmultiplied_const(180, 160, 230, 204);
pub(crate) const LINK_STRIPE: Color32 = Color32::from_rgba_unmultiplied_const(120, 190, 230, 204);
/// Port row names (mockup `.node .row`).
pub(crate) const PORT_TEXT: Color32 = Color32::from_rgb(0xb9, 0xbb, 0xc1);
/// A frame's fill and dashed border (mockup `.frame`).
const FRAME_FILL: Color32 = Color32::from_rgba_unmultiplied_const(120, 190, 230, 13);
const FRAME_BORDER: Color32 = Color32::from_rgb(0x6b, 0x6e, 0x77);
/// The frame's title chip, its banks and their inner line (mockup
/// `.frame .ft`, `.frame .bank`).
const CHIP: Color32 = Color32::from_rgb(0x34, 0x36, 0x3c);
const BANK_FILL: Color32 = Color32::from_black_alpha(46);
const BANK_LINE: Color32 = Color32::from_rgb(0x3a, 0x3c, 0x42);
/// The marks: a step's order badge, the unfold mark ▸ and the fold mark
/// ▾ (mockup `.ord`, `.hd .k`, `.ft`'s ▾: `#f2a33a`).
pub(crate) const MARK: Color32 = Color32::from_rgb(0xf2, 0xa3, 0x3a);
/// The double contour of a node carrying a stack (NG-90b; mockup
/// `.node.stk`).
pub(crate) const STACK_CONTOUR: Color32 = Color32::from_rgb(0x6e, 0xa4, 0xd6);
/// The nodes' drop shadow (mockup `.node`: `rgba(0,0,0,.35)`).
const SHADOW: Color32 = Color32::from_black_alpha(89);

/// The card look's canvas colours.
pub(crate) fn card() -> CardLook {
    CardLook {
        shadow: SHADOW,
        grid: Some(GRID),
        chip: CHIP,
        bank_fill: BANK_FILL,
        bank_line: BANK_LINE,
        mark: MARK,
    }
}

/// A node card in `text`, with its family `strip` down the header's left.
pub(crate) fn node_look(text: Color32, strip: Option<Color32>) -> BoxLook {
    BoxLook {
        fill: NODE_FILL,
        header: Some(NODE_HEADER),
        outline: NODE_OUTLINE,
        text,
        strip,
        ..BoxLook::default()
    }
}

/// An open frame (a group or an unfolded stack) in `text`.
pub(crate) fn frame_look(text: Color32) -> BoxLook {
    BoxLook {
        fill: FRAME_FILL,
        header: None,
        outline: FRAME_BORDER,
        text,
        ..BoxLook::default()
    }
}
