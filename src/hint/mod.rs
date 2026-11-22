//! TrueType hinting: glyph loading, scaling and grid fitting.
//!
//! [`hinted_outline`] scales a glyph to 26.6 pixels, runs the font's
//! `fpgm`, `prep` and glyph programs, and hands back the fitted outline.
//! Instances (the font programs' state at one size and engine setup) are
//! cached, since prep runs once per size.

pub mod glyf;
pub mod interp;
pub mod math;

use crate::font::{FontData, Outline, OutlineSink, Point};
use glyf::{Component, GlyfTables, Glyph};
use interp::{EngineConfig, Instance, Limits, Zone};
use math::*;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

/// Size of one hinting instance.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct HintSize {
    /// 16.16 factor taking design units to 26.6 pixels.
    pub scale: i64,
    /// What MPPEM reports and DELTA instructions match against.
    pub ppem: i64,
    /// What MPS reports.
    pub point_size: i64,
}

impl HintSize {
    /// The sizing FreeType applies for `FT_Set_Char_Size` at 72 dpi: the em
    /// rounds to 26.6, and fonts with head flag 3 snap to whole pixels.
    pub fn freetype(ppem: f32, upem: u16, head_flags: u16) -> Self {
        let size26 = ((ppem * 64.0 + 0.5) as i64).max(1);
        let ippem = (size26 + 32) >> 6;
        let scale = if head_flags & 8 != 0 {
            div_fix(ippem << 6, upem as i64)
        } else {
            div_fix(size26, upem as i64)
        };
        Self { scale, ppem: ippem, point_size: size26 }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Key {
    /// Address, length and head checksum: the address alone can be reused
    /// once a font is dropped.
    font: (usize, usize, u32),
    index: u32,
    size: (i64, i64, i64),
    config: (u32, u32, bool, bool),
}

type Cache = Mutex<HashMap<Key, Option<Arc<Mutex<Instance>>>>>;

fn cache() -> &'static Cache {
    static C: OnceLock<Cache> = OnceLock::new();
    C.get_or_init(|| Mutex::new(HashMap::new()))
}

fn u16_at(d: &[u8], o: usize) -> u16 {
    d.get(o..o + 2).map_or(0, |b| u16::from_be_bytes([b[0], b[1]]))
}

fn instance(data: &FontData, size: HintSize, config: EngineConfig) -> Option<Arc<Mutex<Instance>>> {
    let key = Key {
        font: (
            Arc::as_ptr(&data.bytes) as usize,
            data.bytes.len(),
            data.table(b"head").and_then(|h| h.get(8..12)).map_or(0, |b| u32::from_be_bytes([b[0], b[1], b[2], b[3]])),
        ),
        index: data.index,
        size: (size.scale, size.ppem, size.point_size),
        config: (config.version, config.info_bits, config.backward_compat, config.ms_compat),
    };
    if let Some(v) = cache().lock().unwrap().get(&key) {
        return v.clone();
    }
    let built = build_instance(data, size, config).map(|i| Arc::new(Mutex::new(i)));
    let mut c = cache().lock().unwrap();
    if c.len() > 256 {
        c.clear();
    }
    c.insert(key, built.clone());
    built
}

fn build_instance(data: &FontData, size: HintSize, config: EngineConfig) -> Option<Instance> {
    let maxp = data.table(b"maxp")?;
    if u16_at(maxp, 0) < 1 {
        return None;
    }
    let limits = Limits {
        max_twilight: u16_at(maxp, 16) as usize,
        max_storage: u16_at(maxp, 18) as usize,
        max_functions: u16_at(maxp, 20) as usize,
        max_stack: u16_at(maxp, 24) as usize,
    };
    let cvt: Vec<i16> = data
        .table(b"cvt ")
        .unwrap_or(&[])
        .chunks_exact(2)
        .map(|b| i16::from_be_bytes([b[0], b[1]]))
        .collect();
    let fpgm = data.table(b"fpgm").unwrap_or(&[]);
    let prep = data.table(b"prep").unwrap_or(&[]);
    Instance::new(config, &limits, fpgm, prep, &cvt, size.scale, size.ppem, size.point_size).ok()
}

/// A loaded glyph in 26.6, phantom points last.
struct Loaded {
    zone: Zone,
}

impl Loaded {
    fn points(&self) -> usize {
        self.zone.cur.len() - 4
    }
}

struct Loader<'a> {
    tables: GlyfTables<'a>,
    face: ttf_parser::Face<'a>,
    inst: &'a mut Instance,
    scale: i64,
    backward: bool,
}

impl Loader<'_> {
    /// Phantom points in design units.
    fn phantoms(&self, glyph: u16, x_min: i16, y_max: i16) -> [(i64, i64); 4] {
        let gid = ttf_parser::GlyphId(glyph);
        let aw = self.face.glyph_hor_advance(gid).unwrap_or(0) as i64;
        let lsb = self.face.glyph_hor_side_bearing(gid).unwrap_or(0) as i64;
        let (tsb, ah) = match (self.face.glyph_ver_side_bearing(gid), self.face.glyph_ver_advance(gid)) {
            (Some(t), Some(a)) => (t as i64, a as i64),
            _ => {
                let asc = self.face.typographic_ascender().unwrap_or(self.face.ascender()) as i64;
                let desc = self.face.typographic_descender().unwrap_or(self.face.descender()) as i64;
                (asc - y_max as i64, (asc - desc).abs())
            }
        };
        let pp1x = x_min as i64 - lsb;
        let pp3y = y_max as i64 + tsb;
        [(pp1x, 0), (pp1x + aw, 0), (0, pp3y), (0, pp3y - ah)]
    }

    fn load(&mut self, glyph: u16, depth: u32) -> Option<Loaded> {
        if depth > 16 {
            return None;
        }
        match self.tables.glyph(glyph)? {
            Glyph::Empty => {
                let pp = self.phantoms(glyph, 0, 0);
                let mut zone = Zone::with_len(4);
                for (i, p) in pp.iter().enumerate() {
                    let s = (mul_fix(p.0, self.scale), mul_fix(p.1, self.scale));
                    zone.orus[i] = *p;
                    zone.org[i] = s;
                    zone.cur[i] = s;
                }
                Some(Loaded { zone })
            }
            Glyph::Simple(g) => {
                let n = g.points.len();
                let mut zone = Zone::with_len(n + 4);
                let pp = self.phantoms(glyph, g.x_min, g.y_max);
                for i in 0..n + 4 {
                    let u = if i < n {
                        (g.points[i].0 as i64, g.points[i].1 as i64)
                    } else {
                        pp[i - n]
                    };
                    zone.orus[i] = u;
                    let s = (mul_fix(u.0, self.scale), mul_fix(u.1, self.scale));
                    zone.cur[i] = s;
                    zone.org[i] = s;
                }
                zone.on[..n].copy_from_slice(&g.on_curve);
                zone.ends = g.ends.clone();
                self.hint(&mut zone, g.instructions, false);
                Some(Loaded { zone })
            }
            Glyph::Composite { x_min, y_max, components, instructions } => {
                let pp = self.phantoms(glyph, x_min, y_max);
                let mut phantoms: [(i64, i64); 4] =
                    pp.map(|p| (mul_fix(p.0, self.scale), mul_fix(p.1, self.scale)));
                let mut acc = Zone::default();
                for c in &components {
                    let child = self.load(c.glyph, depth + 1)?;
                    self.place(&mut acc, child, c, &mut phantoms);
                }
                let n = acc.cur.len();
                for p in phantoms {
                    acc.cur.push(p);
                    acc.on.push(true);
                }
                acc.touch = vec![0; n + 4];
                acc.org = acc.cur.clone();
                acc.orus = acc.cur.clone();
                if !instructions.is_empty() {
                    self.hint(&mut acc, instructions, true);
                }
                Some(Loaded { zone: acc })
            }
        }
    }

    /// Appends a loaded component to `acc`, transformed and offset.
    fn place(&mut self, acc: &mut Zone, child: Loaded, c: &Component, phantoms: &mut [(i64, i64); 4]) {
        let n = child.points();
        let mut pts: Vec<(i64, i64)> = child.zone.cur[..n].to_vec();
        if let Some([xx, yx, xy, yy]) = c.matrix {
            for p in &mut pts {
                let (x, y) = *p;
                *p = (
                    mul_fix14(x, xx as i64) + mul_fix14(y, xy as i64),
                    mul_fix14(x, yx as i64) + mul_fix14(y, yy as i64),
                );
            }
        }
        let (dx, dy) = if c.flags & glyf::ARGS_ARE_XY_VALUES == 0 {
            let (k, l) = (c.arg1 as usize, c.arg2 as usize);
            match (acc.cur.get(k), pts.get(l)) {
                (Some(a), Some(b)) => (a.0 - b.0, a.1 - b.1),
                _ => (0, 0),
            }
        } else {
            let (mut x, mut y) = (c.arg1 as i64, c.arg2 as i64);
            if c.flags & glyf::SCALED_COMPONENT_OFFSET != 0
                && c.flags & glyf::UNSCALED_COMPONENT_OFFSET == 0
            {
                if let Some([xx, yx, xy, yy]) = c.matrix {
                    let sx = ((xx as f64).hypot(yx as f64) / 16384.0 * 65536.0) as i64;
                    let sy = ((xy as f64).hypot(yy as f64) / 16384.0 * 65536.0) as i64;
                    x = mul_fix(x, sx);
                    y = mul_fix(y, sy);
                }
            }
            x = mul_fix(x, self.scale);
            y = mul_fix(y, self.scale);
            if c.flags & glyf::ROUND_XY_TO_GRID != 0 {
                // Subpixel-positioned engines keep horizontal offsets.
                if !self.backward_engine() {
                    x = (x + 32) & !63;
                }
                y = (y + 32) & !63;
            }
            (x, y)
        };
        let base = acc.cur.len() as u16;
        for p in &pts {
            acc.cur.push((p.0 + dx, p.1 + dy));
        }
        acc.on.extend_from_slice(&child.zone.on[..n]);
        for &e in &child.zone.ends {
            acc.ends.push(e + base);
        }
        if c.flags & glyf::USE_MY_METRICS != 0 {
            phantoms.copy_from_slice(&child.zone.cur[n..n + 4]);
        }
    }

    fn backward_engine(&self) -> bool {
        self.inst.config.backward_compat
    }

    /// Grid-fits one glyph level in place.
    fn hint(&mut self, zone: &mut Zone, code: &[u8], composite: bool) {
        let n = zone.cur.len();
        let pp1 = zone.cur[n - 4].0;
        let shift = ((pp1 + 32) & !63) - pp1;
        if shift != 0 {
            for p in &mut zone.cur {
                p.0 += shift;
            }
        }
        zone.org = zone.cur.clone();
        if composite {
            zone.orus = zone.cur.clone();
        }
        // Natural widths: the compatibility model keeps the advance where
        // the scaler put it, so distances measured from it stay put.
        if !self.inst.config.ms_compat {
            zone.cur[n - 3].0 = (zone.cur[n - 3].0 + 32) & !63;
        }
        zone.cur[n - 2].1 = (zone.cur[n - 2].1 + 32) & !63;
        zone.cur[n - 1].1 = (zone.cur[n - 1].1 + 32) & !63;
        let saved = [zone.cur[n - 4], zone.cur[n - 3]];
        if !code.is_empty() {
            // Errors keep whatever the program achieved, as lenient
            // interpreters do.
            let _ = self.inst.run_glyph(zone, code, composite);
        }
        if self.backward {
            // No x movement means no reason to change bearings or advance.
            zone.cur[n - 4] = saved[0];
            zone.cur[n - 3] = saved[1];
        }
    }
}

/// Grid-fitted outline of `glyph`, or `None` when the font cannot be hinted
/// (not TrueType, no instructions, or prep turned hinting off).
pub fn hinted_outline(
    data: &FontData,
    glyph: u16,
    size: HintSize,
    config: EngineConfig,
    origin_x: f32,
    origin_y: f32,
    bold_px: f32,
) -> Option<Outline> {
    let face = data.face()?;
    let tables = GlyfTables::new(data.table(b"glyf")?, data.table(b"loca")?, data.table(b"head")?)?;
    let shared = instance(data, size, config)?;
    // Glyph programs may write the CVT and storage; each glyph starts from
    // the state prep left.
    let mut work = shared.lock().unwrap().clone();
    if work.hinting_disabled() {
        return None;
    }
    let backward = config.backward_compat && work.gs.instruct_control & 4 == 0;
    let mut loader = Loader {
        tables,
        face,
        inst: &mut work,
        scale: size.scale,
        backward,
    };
    let loaded = loader.load(glyph, 0)?;
    Some(zone_outline(&loaded.zone, origin_x, origin_y, bold_px))
}

/// Converts fitted points to a device-space outline (y down).
fn zone_outline(zone: &Zone, origin_x: f32, origin_y: f32, bold_px: f32) -> Outline {
    use ttf_parser::OutlineBuilder;
    let n = zone.cur.len() - 4;
    let dx = zone.cur[n].0;
    let mut contours = Vec::new();
    let mut sink = OutlineSink {
        scale: 1.0 / 64.0,
        fixed_scale: 0,
        origin_x,
        origin_y,
        bold: bold_px * 64.0,
        contours: &mut contours,
        current: Vec::new(),
        start: Point { x: 0.0, y: 0.0 },
        closed: false,
    };
    let pt = |i: usize| ((zone.cur[i].0 - dx) as f32, zone.cur[i].1 as f32);
    let mut start = 0usize;
    for &end in &zone.ends {
        let end = end as usize;
        if end >= n || end < start {
            break;
        }
        let idx: Vec<usize> = (start..=end).collect();
        start = end + 1;
        if idx.len() < 2 {
            continue;
        }
        // Start on an on-curve point, or else the midpoint of the last and
        // first off-curve points.
        let len = idx.len();
        let first_on = idx.iter().position(|&i| zone.on[i]);
        let (first, order): (_, Vec<usize>) = match first_on {
            Some(k) => (pt(idx[k]), (1..=len).map(|s| idx[(k + s) % len]).collect()),
            None => {
                let a = pt(idx[0]);
                let b = pt(idx[len - 1]);
                (((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0), idx.clone())
            }
        };
        sink.move_to(first.0, first.1);
        let mut ctrl: Option<(f32, f32)> = None;
        for i in order {
            let p = pt(i);
            if zone.on[i] {
                match ctrl.take() {
                    Some(c) => sink.quad_to(c.0, c.1, p.0, p.1),
                    None => sink.line_to(p.0, p.1),
                }
            } else {
                if let Some(c) = ctrl {
                    sink.quad_to(c.0, c.1, (c.0 + p.0) / 2.0, (c.1 + p.1) / 2.0);
                }
                ctrl = Some(p);
            }
        }
        if let Some(c) = ctrl {
            sink.quad_to(c.0, c.1, first.0, first.1);
        }
        sink.close();
    }
    sink.finish_contour();
    Outline { contours }
}

#[cfg(all(test, rw_freetype))]
mod tests {
    use super::*;
    use interp::*;

    /// FreeType's v40 engine as we understand it.
    fn ft_v40() -> EngineConfig {
        EngineConfig {
            version: 40,
            info_bits: INFO_CLEARTYPE | INFO_SUBPIXEL_POSITIONED | INFO_SYMMETRIC_SMOOTHING | INFO_GRAY_CLEARTYPE,
            backward_compat: true,
            ms_compat: false,
        }
    }

    #[test]
    fn matches_freetype_v40() {
        let fonts = std::env::var("RW_HINT_FONTS").unwrap_or_else(|_| {
            "Segoe-UI-Variable-Static-Text.ttf,Arial.TTF,Times.TTF,cour.ttf,Verdana.TTF,Georgia.TTF".into()
        });
        let sizes = [9.0f32, 11.0, 12.0, 13.0, 16.0, 20.0, 24.0];
        let mut report = Vec::new();
        for name in fonts.split(',') {
            let path = format!("/usr/share/fonts/TTF/{name}");
            let Ok(bytes) = std::fs::read(&path) else { continue };
            let data = FontData { bytes: Arc::new(bytes), index: 0, simulations: 0 };
            let face = data.face().unwrap();
            let upem = face.units_per_em();
            let head = data.table(b"head").unwrap();
            let flags = u16::from_be_bytes([head[16], head[17]]);
            let count = face.number_of_glyphs().min(400);
            let (mut ok, mut bad, mut none) = (0, 0, 0);
            let mut first_bad = None;
            for &ppem in &sizes {
                let size = HintSize::freetype(ppem, upem, flags);
                let scale = ppem / upem as f32;
                for g in 0..count {
                    let _ = scale;
                    if hinted_outline(&data, g, size, ft_v40(), 0.0, 0.0, 0.0).is_none() {
                        none += 1;
                        continue;
                    }
                    let a = super::debug::ft_points(&data, g, ppem);
                    let b = super::debug::our_points(&data, g, size, ft_v40());
                    if a == b {
                        ok += 1;
                    } else {
                        bad += 1;
                        if first_bad.is_none() || std::env::var_os("RW_ALLBAD").is_some() { eprintln!("  bad {name} gid {g} ppem {ppem}"); }
                        first_bad.get_or_insert((g, ppem));
                    }
                }
            }
            report.push(format!("{name}: {ok} same, {bad} differ, {none} unhinted; first {first_bad:?}"));
        }
        for r in &report {
            eprintln!("{r}");
        }
    }
}

#[cfg(all(test, rw_freetype))]
mod debug {
    use super::*;
    extern "C" {
        fn rw_ft_points(d: *const u8, l: std::os::raw::c_ulong, i: u32, ppem: f32, g: u32, xy: *mut std::os::raw::c_long, tags: *mut u8, max: i32) -> i32;
    }

    /// Our fitted points (without phantoms), in 26.6.
    pub(super) fn our_points(data: &FontData, glyph: u16, size: HintSize, config: interp::EngineConfig) -> Vec<(i64, i64)> {
        let face = data.face().unwrap();
        let tables = GlyfTables::new(data.table(b"glyf").unwrap(), data.table(b"loca").unwrap(), data.table(b"head").unwrap()).unwrap();
        let mut work = instance(data, size, config).unwrap().lock().unwrap().clone();
        let backward = config.backward_compat && work.gs.instruct_control & 4 == 0;
        let mut l = Loader { tables, face, inst: &mut work, scale: size.scale, backward };
        let z = l.load(glyph, 0).unwrap().zone;
        let n = z.cur.len() - 4;
        let dx = z.cur[n].0;
        z.cur[..n].iter().map(|p| (p.0 - dx, p.1)).collect()
    }

    pub(super) fn ft_points(data: &FontData, glyph: u16, ppem: f32) -> Vec<(i64, i64)> {
        let mut xy = vec![0 as std::os::raw::c_long; 8192];
        let mut tags = vec![0u8; 4096];
        let n = unsafe { rw_ft_points(data.bytes.as_ptr(), data.bytes.len() as _, data.index, ppem, glyph as u32, xy.as_mut_ptr(), tags.as_mut_ptr(), 4096) };
        (0..n.max(0) as usize).map(|i| (xy[2 * i] as i64, xy[2 * i + 1] as i64)).collect()
    }

    #[test]
    fn dump_points() {
        let font = std::env::var("RW_FONT").unwrap_or("Arial.TTF".into());
        let ppem: f32 = std::env::var("RW_PPEM").ok().and_then(|s| s.parse().ok()).unwrap_or(12.0);
        let g: u16 = std::env::var("RW_GID").ok().and_then(|s| s.parse().ok()).unwrap_or(7);
        let path = if font.starts_with('/') { font.clone() } else { format!("/usr/share/fonts/TTF/{font}") };
        let bytes = std::fs::read(path).unwrap();
        let data = FontData { bytes: Arc::new(bytes), index: 0, simulations: 0 };
        let face = data.face().unwrap();
        let head = data.table(b"head").unwrap();
        let flags = u16::from_be_bytes([head[16], head[17]]);
        let size = HintSize::freetype(ppem, face.units_per_em(), flags);
        let cfg = interp::EngineConfig {
            version: 40,
            info_bits: interp::INFO_CLEARTYPE | interp::INFO_SUBPIXEL_POSITIONED | interp::INFO_SYMMETRIC_SMOOTHING | interp::INFO_GRAY_CLEARTYPE,
            backward_compat: true,
            ms_compat: false,
        };
        let ms = std::env::var_os("RW_MS").is_some();
        let a = if ms {
            // Unhinted reference instead of FreeType.
            let tables = GlyfTables::new(data.table(b"glyf").unwrap(), data.table(b"loca").unwrap(), data.table(b"head").unwrap()).unwrap();
            match tables.glyph(g).unwrap() {
                Glyph::Simple(sg) => sg.points.iter().map(|p| (mul_fix(p.0 as i64, size.scale), mul_fix(p.1 as i64, size.scale))).collect(),
                _ => vec![],
            }
        } else {
            ft_points(&data, g, ppem)
        };
        let cfg = if ms { super::engine_for(4, false) } else { cfg };
        let b = our_points(&data, g, size, cfg);
        eprintln!("ft {} ours {}", a.len(), b.len());
        for i in 0..a.len().max(b.len()) {
            let (p, q) = (a.get(i).copied().unwrap_or_default(), b.get(i).copied().unwrap_or_default());
            eprintln!("{i:4} {:6},{:6}  {:6},{:6} {}", p.0, p.1, q.0, q.1, if p != q { "<--" } else { "" });
        }
    }
    #[test]
    fn dump_one() {
        let font = std::env::var("RW_FONT").unwrap_or("Arial.TTF".into());
        let ch: char = std::env::var("RW_CH").ok().and_then(|s| s.chars().next()).unwrap_or('H');
        let ppem: f32 = std::env::var("RW_PPEM").ok().and_then(|s| s.parse().ok()).unwrap_or(12.0);
        let path = if font.starts_with('/') { font.clone() } else { format!("/usr/share/fonts/TTF/{font}") };
        let bytes = std::fs::read(path).unwrap();
        let data = FontData { bytes: Arc::new(bytes), index: 0, simulations: 0 };
        let face = data.face().unwrap();
        let g = std::env::var("RW_GID").ok().and_then(|s| s.parse().ok()).unwrap_or_else(|| data.glyph_index(ch));
        let head = data.table(b"head").unwrap();
        let flags = u16::from_be_bytes([head[16], head[17]]);
        let size = HintSize::freetype(ppem, face.units_per_em(), flags);
        let cfg = interp::EngineConfig {
            version: 40,
            info_bits: interp::INFO_CLEARTYPE | interp::INFO_SUBPIXEL_POSITIONED | interp::INFO_SYMMETRIC_SMOOTHING | interp::INFO_GRAY_CLEARTYPE,
            backward_compat: true,
            ms_compat: false,
        };
        let ft = crate::font::glyph_outline_hinted(&data, g, ppem / face.units_per_em() as f32, 0.0, 0.0);
        let ours = hinted_outline(&data, g, size, cfg, 0.0, 0.0, 0.0).unwrap();
        let un = crate::font::glyph_outline(&data, g, ppem / face.units_per_em() as f32, 0.0, 0.0);
        eprintln!("size {size:?}");
        for (k, (a, b)) in ft.contours.iter().zip(&ours.contours).enumerate() {
            eprintln!("contour {k}: ft {} ours {}", a.len(), b.len());
            for (i, (p, q)) in a.iter().zip(b).enumerate().take(40) {
                let u = un.contours.get(k).and_then(|c| c.get(i)).map(|u| (u.x, u.y)).unwrap_or_default();
                eprintln!("  {:8.3},{:8.3}   {:8.3},{:8.3}   un {:8.3},{:8.3}", p.x, p.y, q.x, q.y, u.0, u.1);
            }
        }
    }
}

/// Engine answers for one DirectWrite rendering mode. Starting point taken
/// from the GETINFO selectors' documented meaning; tuned against the
/// reference's pixels. `RW_GETINFO_VERSION`, `RW_GETINFO_BITS` (hex) and
/// `RW_BACKWARD` override it for experiments.
pub fn engine_for(rendering_mode: i32, clear_type: bool) -> EngineConfig {
    use interp::*;
    let symmetric = rendering_mode == crate::face::DWRITE_RENDERING_MODE_NATURAL_SYMMETRIC;
    let gdi_classic = rendering_mode == crate::face::DWRITE_RENDERING_MODE_GDI_CLASSIC;
    let natural = rendering_mode == crate::face::DWRITE_RENDERING_MODE_NATURAL || symmetric;
    let mut bits = INFO_CLEARTYPE;
    if !clear_type {
        bits |= INFO_GRAY_CLEARTYPE;
    }
    if gdi_classic {
        bits |= INFO_COMPATIBLE_WIDTHS;
    }
    if natural {
        bits |= INFO_SUBPIXEL_POSITIONED;
    }
    if symmetric {
        bits |= INFO_SYMMETRIC_SMOOTHING;
    }
    // The reference-style compatibility model matches single-instruction
    // probes but not yet whole legacy fonts, where FreeType's rules still
    // come closer; it stays opt-in until it wins there too.
    let mut cfg = EngineConfig { version: 40, info_bits: bits, backward_compat: true, ms_compat: false };
    if let Ok(v) = std::env::var("RW_MS_COMPAT") {
        cfg.ms_compat = v != "0";
    }
    if let Some(v) = std::env::var("RW_GETINFO_VERSION").ok().and_then(|v| v.parse().ok()) {
        cfg.version = v;
    }
    if let Some(v) = std::env::var("RW_GETINFO_BITS").ok().and_then(|v| u32::from_str_radix(&v, 16).ok()) {
        cfg.info_bits = v;
    }
    if let Ok(v) = std::env::var("RW_BACKWARD") {
        cfg.backward_compat = v != "0";
    }
    cfg
}

/// Hinting size for an em of `em_px` pixels. Fonts with head flag 3 hint
/// at the rounded ppem, as the reference does (Segoe UI at 13.33 px matches
/// pixel for pixel only this way); others keep the em rounded to 26.6.
/// `RW_HINT_SIZE=fixed|int` switches to the unhinted scaler's 16.16 scale or
/// to whole-pixel ppem for experiments.
pub fn size_for(em_px: f32, upem: u16, head_flags: u16) -> HintSize {
    let ppem = (em_px + 0.5).floor().max(1.0) as i64;
    match std::env::var("RW_HINT_SIZE").as_deref() {
        Ok("int") => HintSize { scale: div_fix(ppem << 6, upem as i64), ppem, point_size: ppem << 6 },
        Ok("fixed") => {
            let s16 = (em_px as f64 / upem as f64 * 65536.0).round() as i64;
            HintSize { scale: s16 * 64, ppem, point_size: ppem << 6 }
        }
        _ => HintSize::freetype(em_px, upem, head_flags),
    }
}

#[cfg(test)]
mod gsdump {
    use super::*;
    #[test]
    fn dump_gs_after_prep() {
        let Ok(font) = std::env::var("RW_FONT") else { return };
        let ppem: f32 = std::env::var("RW_PPEM").ok().and_then(|s| s.parse().ok()).unwrap_or(12.0);
        let bytes = std::fs::read(&font).unwrap();
        let data = FontData { bytes: Arc::new(bytes), index: 0, simulations: 0 };
        let face = data.face().unwrap();
        let head = data.table(b"head").unwrap();
        let size = HintSize::freetype(ppem, face.units_per_em(), u16::from_be_bytes([head[16], head[17]]));
        let inst = instance(&data, size, engine_for(4, false)).unwrap();
        let i = inst.lock().unwrap();
        eprintln!("gs {:?}", i.gs);
        if let Ok(idx) = std::env::var("RW_CVT") {
            for k in idx.split(',').filter_map(|v| v.parse::<usize>().ok()) {
                eprintln!("cvt[{k}] = {}", i.cvt[k]);
            }
        }
    }
}
