//! Glyph rendering without the COM layer: what IDWriteGlyphRunAnalysis and
//! the FreeType interposer share.

use crate::face::{
    recommend_mode, DWriteMatrix, DWRITE_GRID_FIT_MODE_ENABLED, DWRITE_RENDERING_MODE_ALIASED,
    DWRITE_RENDERING_MODE_NATURAL_SYMMETRIC, DWRITE_RENDERING_MODE_OUTLINE,
};
use crate::font::{FontData, Outline};
use crate::raster::{rasterize_with, Mask, Sampling};

/// How one run is drawn, with DEFAULT modes already resolved.
#[derive(Clone, Copy, Debug)]
pub struct RenderMode {
    pub rendering_mode: i32,
    pub hinted: bool,
    pub clear_type: bool,
}

impl RenderMode {
    /// The mode DirectWrite recommends for this font and size with natural
    /// measuring, as Direct2D and DirectWrite text use it.
    pub fn recommended(data: &FontData, em_px: f32, clear_type: bool) -> Self {
        let (mode, grid) = recommend_mode(data, em_px, 0, 0);
        // Outline sizes go through geometry rendering, which antialiases
        // in both directions without hinting.
        let rendering_mode = if mode == DWRITE_RENDERING_MODE_OUTLINE {
            DWRITE_RENDERING_MODE_NATURAL_SYMMETRIC
        } else {
            mode
        };
        RenderMode { rendering_mode, hinted: grid == DWRITE_GRID_FIT_MODE_ENABLED, clear_type }
    }

    fn sampling(&self) -> Sampling {
        Sampling::for_mode(
            self.rendering_mode == DWRITE_RENDERING_MODE_ALIASED,
            self.clear_type,
            self.rendering_mode == DWRITE_RENDERING_MODE_NATURAL_SYMMETRIC,
        )
    }
}

/// Rasterizes glyphs placed at device-space origins (y down, pixels). A
/// transform, when given, applies around `center` after placement.
pub fn render_run(
    data: &FontData,
    glyphs: &[u16],
    origins: &[(f32, f32)],
    em_px: f32,
    mode: RenderMode,
    transform: Option<(DWriteMatrix, f32, f32)>,
) -> Mask {
    let upem = data.metrics().design_units_per_em.max(1) as f32;
    let scale = em_px / upem;
    let sampling = mode.sampling();
    // The reference moves each glyph by whole samples: its origin snaps to
    // the sample grid, ties going right and down.
    let snap = |v: f32, n: usize| -> f32 {
        if transform.is_some() {
            v
        } else {
            (v * n as f32 + 0.5).floor() / n as f32
        }
    };
    let mut contours = Vec::new();
    for (&glyph, &(x, y)) in glyphs.iter().zip(origins) {
        let gx = snap(x, sampling.xs);
        let gy = snap(y, sampling.ys);
        let outline = if mode.hinted {
            hinted_glyph(data, glyph, scale, gx, gy, mode)
        } else {
            crate::font::glyph_outline(data, glyph, scale, gx, gy)
        };
        contours.extend(outline.contours);
    }
    let mut outline = Outline { contours };
    if let Some((m, cx, cy)) = transform {
        for contour in &mut outline.contours {
            for p in contour {
                let x = p.x - cx;
                let y = p.y - cy;
                p.x = cx + x * m.m11 + y * m.m21 + m.dx;
                p.y = cy + x * m.m12 + y * m.m22 + m.dy;
            }
        }
    }
    let sampling = Sampling { widen: crate::font::widened_by_reference(data), ..sampling };
    rasterize_with(&outline, sampling)
}

/// One glyph in the recommended mode, origin at (x, y) in device pixels.
pub fn render_glyph(data: &FontData, glyph: u16, em_px: f32, clear_type: bool, x: f32, y: f32) -> Mask {
    let mode = RenderMode::recommended(data, em_px, clear_type);
    render_run(data, &[glyph], &[(x, y)], em_px, mode, None)
}

/// Grid-fitted glyph through our interpreter, falling back to the unhinted
/// outline when the font cannot be hinted. `RW_HINT=ft` uses the FreeType
/// backend instead, in builds with the `ft-compare` feature.
fn hinted_glyph(data: &FontData, glyph: u16, scale: f32, x: f32, y: f32, mode: RenderMode) -> Outline {
    if std::env::var("RW_HINT").as_deref() == Ok("ft") {
        return crate::font::glyph_outline_hinted(data, glyph, scale, x, y);
    }
    let upem = data.metrics().design_units_per_em.max(1);
    let head_flags = data.table(b"head").map_or(0, |h| u16::from_be_bytes([h[16], h[17]]));
    let em_px = scale * upem as f32;
    let size = crate::hint::size_for(em_px, upem, head_flags);
    let config = crate::hint::engine_for(mode.rendering_mode, mode.clear_type);
    let bold = if data.simulations & crate::font::DWRITE_FONT_SIMULATIONS_BOLD != 0 { em_px / 24.0 } else { 0.0 };
    crate::hint::hinted_outline(data, glyph, size, config, x, y, bold)
        .unwrap_or_else(|| crate::font::glyph_outline(data, glyph, scale, x, y))
}
