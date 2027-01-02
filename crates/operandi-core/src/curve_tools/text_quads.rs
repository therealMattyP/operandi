//! Text's Quads option (#3108, Operandi's own extra): letters filled with
//! quads only, as few as `quad_fill` can. Unlike the ordinary fill, a
//! letter's polygons share their points, so it bevels, extrudes and
//! subdivides as one piece.
use crate::Result;
use crate::geometry::quad_fill::{QuadFill, quad_fill_outlines};
use crate::text::{Piece, TextParameters, fill, for_each_glyph, glyph_contours};
use glam::DVec2;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

/// Every letter of the text. One whose outline crosses itself can't be
/// filled with quads and gets the ordinary polygons.
pub(crate) fn layout(p: &TextParameters) -> Result<Vec<Piece>> {
    let mut pieces = Vec::new();
    for_each_glyph(p, |face, glyph, offset, scale| {
        if let Some(quads) = glyph_quads(&p.font, face, glyph) {
            pieces.push(Piece {
                points: quads.points.iter().map(|q| offset + *q * scale).collect(),
                polygons: quads.quads.iter().map(|q| q.to_vec()).collect(),
            });
            return;
        }
        let contours = glyph_contours(face, glyph, offset, scale);
        pieces.extend(fill(contours).into_iter().map(Piece::polygon));
    })?;
    Ok(pieces)
}

/// The glyph's quads in font units, worked out once per font and glyph:
/// it takes some milliseconds, and dragging the text asks every frame.
fn glyph_quads(
    font: &str,
    face: &ttf_parser::Face,
    glyph: ttf_parser::GlyphId,
) -> Option<Arc<QuadFill>> {
    type Known = HashMap<(String, u16), Option<Arc<QuadFill>>>;
    static CACHE: OnceLock<Mutex<Known>> = OnceLock::new();
    let cache = CACHE.get_or_init(Default::default);
    let key = (font.to_owned(), glyph.0);
    if let Some(hit) = cache.lock().ok().and_then(|c| c.get(&key).cloned()) {
        return hit;
    }
    let contours = glyph_contours(face, glyph, DVec2::ZERO, 1.);
    let quads = quad_fill_outlines(&contours).map(Arc::new);
    if let Ok(mut c) = cache.lock() {
        c.insert(key, quads.clone());
    }
    quads
}
