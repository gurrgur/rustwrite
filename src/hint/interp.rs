//! TrueType bytecode interpreter.
//!
//! Written from the TrueType instruction set specification. Where the
//! specification is silent or wrong, behaviour follows what rasterizers in
//! the field agree on; such places are marked. Coordinates are 26.6 fixed
//! point, vectors 2.14, held in i64 so intermediate products do not wrap.

use super::math::*;

pub const TOUCH_X: u8 = 1;
pub const TOUCH_Y: u8 = 2;

#[derive(Clone, Default)]
pub struct Zone {
    pub cur: Vec<(i64, i64)>,
    pub org: Vec<(i64, i64)>,
    /// Unscaled design coordinates (or, for composites, the hinted
    /// coordinates with a unit scale).
    pub orus: Vec<(i64, i64)>,
    pub touch: Vec<u8>,
    pub on: Vec<bool>,
    pub ends: Vec<u16>,
}

impl Zone {
    pub fn with_len(n: usize) -> Self {
        Self {
            cur: vec![(0, 0); n],
            org: vec![(0, 0); n],
            orus: vec![(0, 0); n],
            touch: vec![0; n],
            on: vec![true; n],
            ends: Vec::new(),
        }
    }
    fn len(&self) -> usize {
        self.cur.len()
    }
}

/// How the engine answers GETINFO and treats x-direction instructions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EngineConfig {
    /// GETINFO selector 1 result.
    pub version: u32,
    /// Result bits (12..19) GETINFO reports when the matching selector bit
    /// is asked for.
    pub info_bits: u32,
    /// ClearType backward compatibility for fonts that do not opt out with
    /// INSTCTRL selector 3: x-direction moves are ignored, and y moves after
    /// both IUPs are ignored.
    pub backward_compat: bool,
    /// Backward compatibility the way the reference does it instead: x
    /// moves are carried out, but x distances keep their original length
    /// (MDRP, MIRP, MSIRP ignore CVT, rounding, minimum distance and the
    /// requested distance), x positions are not rounded, and x DELTAs are
    /// ignored. Recovered by probing single instructions.
    pub ms_compat: bool,
}

pub const INFO_GRAYSCALE: u32 = 1 << 12;
pub const INFO_CLEARTYPE: u32 = 1 << 13;
pub const INFO_COMPATIBLE_WIDTHS: u32 = 1 << 14;
pub const INFO_SUBPIXEL_POSITIONED: u32 = 1 << 17;
pub const INFO_SYMMETRIC_SMOOTHING: u32 = 1 << 18;
pub const INFO_GRAY_CLEARTYPE: u32 = 1 << 19;

#[derive(Clone, Copy, Debug)]
pub struct GraphicsState {
    pub pv: (i64, i64),
    pub fv: (i64, i64),
    pub dv: (i64, i64),
    pub rp: [usize; 3],
    pub gep: [usize; 3],
    pub loop_count: i64,
    pub minimum_distance: i64,
    pub round_state: u8,
    pub period: i64,
    pub phase: i64,
    pub threshold: i64,
    pub auto_flip: bool,
    pub cvt_cutin: i64,
    pub sw_cutin: i64,
    pub sw_value: i64,
    pub delta_base: i64,
    pub delta_shift: i64,
    pub instruct_control: u8,
    pub scan_control: u32,
    pub scan_type: i64,
}

pub const ROUND_HALF: u8 = 0;
pub const ROUND_GRID: u8 = 1;
pub const ROUND_DOUBLE: u8 = 2;
pub const ROUND_DOWN: u8 = 3;
pub const ROUND_UP: u8 = 4;
pub const ROUND_OFF: u8 = 5;
pub const ROUND_SUPER: u8 = 6;
pub const ROUND_SUPER45: u8 = 7;

impl Default for GraphicsState {
    fn default() -> Self {
        Self {
            pv: (0x4000, 0),
            fv: (0x4000, 0),
            dv: (0x4000, 0),
            rp: [0; 3],
            gep: [1; 3],
            loop_count: 1,
            minimum_distance: 64,
            round_state: ROUND_GRID,
            period: 64,
            phase: 0,
            threshold: 0,
            auto_flip: true,
            cvt_cutin: 68,
            sw_cutin: 0,
            sw_value: 0,
            delta_base: 9,
            delta_shift: 3,
            instruct_control: 0,
            scan_control: 0,
            scan_type: 0,
        }
    }
}

#[derive(Clone, Copy, Default)]
struct Def {
    range: u8,
    start: usize,
    end: usize,
    active: bool,
    /// The body is the common "delta within a ppem range" helper, whose
    /// SHPIX the reference skips in compatibility mode.
    range_delta: bool,
}

/// `MPPEM GTEQ SWAP MPPEM LTEQ AND IF SHPIX ELSE POP POP EIF`: a helper
/// found in the fpgm of many fonts (Verdana, Arial, Times, Courier,
/// Georgia, Segoe UI, Roboto...). In ClearType compatibility mode the
/// reference leaves its SHPIX out, in either direction; native fonts get it.
const RANGE_DELTA_BODY: &[u8] = &[0x4B, 0x53, 0x23, 0x4B, 0x51, 0x5A, 0x58, 0x38, 0x1B, 0x21, 0x21, 0x59];

const RANGE_FPGM: u8 = 1;
const RANGE_PREP: u8 = 2;
const RANGE_GLYPH: u8 = 3;

#[derive(Debug)]
pub enum Error {
    Stack,
    Bounds,
    Opcode(u8),
    Flow,
    Limit,
}

type R<T> = Result<T, Error>;

/// Persistent state of one font instance: definitions, CVT, storage and the
/// graphics state the prep program leaves behind.
#[derive(Clone)]
pub struct Instance {
    pub config: EngineConfig,
    pub ppem: i64,
    pub point_size: i64,
    /// 16.16 scale from design units to 26.6.
    pub scale: i64,
    pub cvt: Vec<i64>,
    pub storage: Vec<i64>,
    pub gs: GraphicsState,
    functions: Vec<Def>,
    idefs: Vec<(u8, Def)>,
    pub twilight: Zone,
    max_stack: usize,
    fpgm: std::sync::Arc<[u8]>,
    prep: std::sync::Arc<[u8]>,
}

pub struct Limits {
    pub max_stack: usize,
    pub max_storage: usize,
    pub max_functions: usize,
    pub max_twilight: usize,
}

impl Instance {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        config: EngineConfig,
        limits: &Limits,
        fpgm: &[u8],
        prep: &[u8],
        cvt_units: &[i16],
        scale: i64,
        ppem: i64,
        point_size: i64,
    ) -> R<Self> {
        let mut inst = Instance {
            config,
            ppem,
            point_size,
            scale,
            cvt: cvt_units.iter().map(|&v| mul_fix(v as i64, scale)).collect(),
            storage: vec![0; limits.max_storage],
            gs: GraphicsState::default(),
            functions: vec![Def::default(); limits.max_functions.max(1)],
            idefs: Vec::new(),
            twilight: Zone::with_len(limits.max_twilight),
            max_stack: limits.max_stack.max(32) + 32,
            fpgm: fpgm.into(),
            prep: prep.into(),
        };
        let mut glyph = Zone::default();
        if !inst.fpgm.is_empty() {
            Exec::new(&mut inst, &mut glyph, false).run(RANGE_FPGM, &[])?;
        }
        inst.gs = GraphicsState::default();
        if !inst.prep.is_empty() {
            let mut e = Exec::new(&mut inst, &mut glyph, false);
            e.run(RANGE_PREP, &[])?;
            let gs = e.gs;
            inst.gs = gs;
        }
        // The prep program's zone pointers, vectors and loop counter do not
        // carry over into glyph programs.
        Ok(inst)
    }

    /// Whether prep turned glyph hinting off (INSTCTRL selector 1).
    pub fn hinting_disabled(&self) -> bool {
        self.gs.instruct_control & 1 != 0
    }

    /// Runs a glyph program over `zone`, whose last four points are the
    /// phantom points.
    pub fn run_glyph(&mut self, zone: &mut Zone, code: &[u8], composite: bool) -> R<()> {
        let mut e = Exec::new(self, zone, composite);
        if e.inst.gs.instruct_control & 2 != 0 {
            e.gs = GraphicsState::default();
        }
        e.gs.pv = (0x4000, 0);
        e.gs.fv = (0x4000, 0);
        e.gs.dv = (0x4000, 0);
        e.gs.gep = [1; 3];
        e.gs.rp = [0; 3];
        e.gs.loop_count = 1;
        e.gs.round_state = ROUND_GRID;
        e.update_fdotp();
        e.run(RANGE_GLYPH, code)
    }
}

struct Exec<'a> {
    inst: &'a mut Instance,
    glyph: &'a mut Zone,
    gs: GraphicsState,
    stack: Vec<i64>,
    fdotp: i64,
    composite: bool,
    backward: bool,
    /// Microsoft-style compatibility in force (see `EngineConfig`).
    ms: bool,
    /// Executing inside the ppem-range delta helper.
    in_range_delta: bool,
    iupx: bool,
    iupy: bool,
    budget: u64,
    trace: bool,
    xgrid: i64,
    /// Scale applied to `orus` distances: the instance scale, or unity for
    /// composites whose `orus` are already hinted.
    orus_scale: i64,
}

#[derive(Clone, Copy)]
struct Frame {
    range_delta: bool,
    range: u8,
    ret: usize,
    start: usize,
    end: usize,
    count: i64,
}

impl<'a> Exec<'a> {
    fn new(inst: &'a mut Instance, glyph: &'a mut Zone, composite: bool) -> Self {
        let gs = inst.gs;
        let compat = inst.config.backward_compat && gs.instruct_control & 4 == 0;
        let ms = compat && inst.config.ms_compat;
        let backward = compat && !ms;
        let orus_scale = if composite { 0x10000 } else { inst.scale };
        let mut e = Exec {
            inst,
            glyph,
            gs,
            stack: Vec::with_capacity(256),
            fdotp: 0x4000,
            composite,
            backward,
            ms,
            in_range_delta: false,
            iupx: false,
            iupy: false,
            budget: 2_000_000,
            xgrid: std::env::var("RW_XGRID").ok().and_then(|v| v.parse().ok()).unwrap_or(1),
            trace: cfg!(debug_assertions) && std::env::var_os("RW_TRACE").is_some(),
            orus_scale,
        };
        e.update_fdotp();
        e
    }

    // ---- stack -------------------------------------------------------

    fn pop(&mut self) -> i64 {
        // Underflow reads zeros, as tolerant interpreters do.
        self.stack.pop().unwrap_or(0)
    }

    fn push(&mut self, v: i64) -> R<()> {
        if self.stack.len() >= self.inst.max_stack {
            return Err(Error::Stack);
        }
        self.stack.push(v);
        Ok(())
    }

    // ---- zones -------------------------------------------------------

    fn zone(&self, z: usize) -> &Zone {
        if self.gs.gep[z] == 0 {
            &self.inst.twilight
        } else {
            self.glyph
        }
    }

    fn zone_mut(&mut self, z: usize) -> &mut Zone {
        if self.gs.gep[z] == 0 {
            &mut self.inst.twilight
        } else {
            self.glyph
        }
    }

    fn check(&self, z: usize, p: i64) -> bool {
        p >= 0 && (p as usize) < self.zone(z).len()
    }

    fn update_fdotp(&mut self) {
        let (fv, pv) = (self.gs.fv, self.gs.pv);
        self.fdotp = if fv.0 == 0x4000 {
            pv.0
        } else if fv.1 == 0x4000 {
            pv.1
        } else {
            (pv.0 * fv.0 + pv.1 * fv.1) >> 14
        };
        if self.fdotp.abs() < 0x400 {
            self.fdotp = 0x4000;
        }
    }

    fn project(&self, a: (i64, i64), b: (i64, i64)) -> i64 {
        dot14(a.0 - b.0, a.1 - b.1, self.gs.pv.0, self.gs.pv.1)
    }

    fn dual_project(&self, a: (i64, i64), b: (i64, i64)) -> i64 {
        dot14(a.0 - b.0, a.1 - b.1, self.gs.dv.0, self.gs.dv.1)
    }

    /// Moves a point along the freedom vector so its projection changes by
    /// `d`, honouring backward compatibility.
    fn move_point(&mut self, z: usize, p: usize, d: i64) {
        let (fv, fdotp) = (self.gs.fv, self.fdotp);
        let block_x = self.backward;
        let block_y = self.backward && self.iupx && self.iupy;
        let zone = self.zone_mut(z);
        if fv.0 != 0 {
            if !block_x {
                zone.cur[p].0 += mul_div(d, fv.0, fdotp);
            }
            zone.touch[p] |= TOUCH_X;
        }
        if fv.1 != 0 {
            if !block_y {
                zone.cur[p].1 += mul_div(d, fv.1, fdotp);
            }
            zone.touch[p] |= TOUCH_Y;
        }
    }

    fn move_orig(&mut self, z: usize, p: usize, d: i64) {
        let (fv, fdotp) = (self.gs.fv, self.fdotp);
        let zone = self.zone_mut(z);
        if fv.0 != 0 {
            zone.org[p].0 += mul_div(d, fv.0, fdotp);
        }
        if fv.1 != 0 {
            zone.org[p].1 += mul_div(d, fv.1, fdotp);
        }
    }

    /// Shift by an already resolved (dx, dy), for SHP/SHC/SHZ/SHPIX.
    fn shift_point(&mut self, p: usize, dx: i64, dy: i64, touch: bool) {
        let fv = self.gs.fv;
        let block_x = self.backward;
        let block_y = self.backward && self.iupx && self.iupy;
        let zone = self.zone_mut(2);
        if fv.0 != 0 {
            if !block_x {
                zone.cur[p].0 += dx;
            }
            if touch {
                zone.touch[p] |= TOUCH_X;
            }
        }
        if fv.1 != 0 {
            if !block_y {
                zone.cur[p].1 += dy;
            }
            if touch {
                zone.touch[p] |= TOUCH_Y;
            }
        }
    }

    // ---- rounding ----------------------------------------------------

    fn round(&self, d: i64) -> i64 {
        if self.xgrid > 1 && self.gs.pv.1 == 0 {
            // Experimental: x distances round on a finer grid.
            let k = self.xgrid;
            return self.round_base(d * k) / k;
        }
        self.round_base(d)
    }

    fn round_base(&self, d: i64) -> i64 {
        let gs = &self.gs;
        match gs.round_state {
            ROUND_OFF => d,
            ROUND_GRID => {
                if d >= 0 {
                    ((d + 32) & !63).max(0)
                } else {
                    (-((-d + 32) & !63)).min(0)
                }
            }
            ROUND_HALF => {
                if d >= 0 {
                    ((d & !63) + 32).max(0)
                } else {
                    (-((-d & !63) + 32)).min(0)
                }
            }
            ROUND_DOUBLE => {
                if d >= 0 {
                    ((d + 16) & !31).max(0)
                } else {
                    (-((-d + 16) & !31)).min(0)
                }
            }
            ROUND_DOWN => {
                if d >= 0 {
                    (d & !63).max(0)
                } else {
                    (-(-d & !63)).min(0)
                }
            }
            ROUND_UP => {
                if d >= 0 {
                    ((d + 63) & !63).max(0)
                } else {
                    (-((-d + 63) & !63)).min(0)
                }
            }
            ROUND_SUPER => {
                if d >= 0 {
                    let v = ((d + gs.threshold - gs.phase) & -gs.period) + gs.phase;
                    if v < 0 {
                        gs.phase
                    } else {
                        v
                    }
                } else {
                    let v = -((gs.threshold - gs.phase - d) & -gs.period) - gs.phase;
                    if v > 0 {
                        -gs.phase
                    } else {
                        v
                    }
                }
            }
            _ => {
                // Super round 45: periods need not be powers of two.
                let p = gs.period.max(1);
                if d >= 0 {
                    let v = (d + gs.threshold - gs.phase) / p * p + gs.phase;
                    if v < 0 {
                        gs.phase
                    } else {
                        v
                    }
                } else {
                    let v = -((gs.threshold - gs.phase - d) / p * p) - gs.phase;
                    if v > 0 {
                        -gs.phase
                    } else {
                        v
                    }
                }
            }
        }
    }

    /// Whether x-direction compatibility rules apply: the move has an x
    /// component, whatever the projection.
    fn ms_x(&self) -> bool {
        self.ms && self.gs.fv.0 != 0
    }

    /// Rounding of a point position or distance being set. Compatibility
    /// mode rounds x on a sixteenth-pixel grid.
    fn round_move(&self, d: i64) -> i64 {
        if self.ms_x() {
            self.round_base(d * 16) / 16
        } else {
            self.round(d)
        }
    }

    fn set_super_round(&mut self, grid_period: i64, selector: i64) {
        let period = match selector & 0xC0 {
            0x00 => grid_period / 2,
            0x80 => grid_period * 2,
            _ => grid_period,
        };
        let phase = match selector & 0x30 {
            0x00 => 0,
            0x10 => period / 4,
            0x20 => period / 2,
            _ => period * 3 / 4,
        };
        let threshold = if selector & 0x0F == 0 {
            period - 1
        } else {
            ((selector & 0x0F) - 4) * period / 8
        };
        self.gs.period = (period >> 8).max(1);
        self.gs.phase = phase >> 8;
        self.gs.threshold = threshold >> 8;
    }

    // ---- control flow ------------------------------------------------

    fn run(&mut self, range: u8, glyph_code: &[u8]) -> R<()> {
        let fpgm = self.inst.fpgm.clone();
        let prep = self.inst.prep.clone();
        let mut frames: Vec<Frame> = Vec::new();
        let mut range = range;
        let mut ip = 0usize;
        loop {
            let code: &[u8] = match range {
                RANGE_FPGM => &fpgm,
                RANGE_PREP => &prep,
                _ => glyph_code,
            };
            if ip >= code.len() {
                if !frames.is_empty() {
                    // Ran off the end of a function body.
                    return Err(Error::Flow);
                }
                return Ok(());
            }
            if self.budget == 0 {
                return Err(Error::Limit);
            }
            self.budget -= 1;
            let op = code[ip];
            if self.trace && (range == RANGE_GLYPH || std::env::var_os("RW_TRACE_ALL").is_some()) {
                let n = self.stack.len();
                let pts: Vec<(i64, i64)> = std::env::var("RW_TRACE_PTS")
                    .ok()
                    .map(|v| v.split(',').filter_map(|x| x.parse::<usize>().ok()).filter_map(|i| self.glyph.cur.get(i).copied()).collect())
                    .unwrap_or_default();
                eprintln!(
                    "r{range} {ip:5} op {op:02X} stack {:?} pv {:?} fv {:?} gep {:?} rp {:?} pts {:?}",
                    &self.stack[n.saturating_sub(6)..],
                    self.gs.pv,
                    self.gs.fv,
                    self.gs.gep,
                    self.gs.rp,
                    pts
                );
            }
            let len = insn_len(code, ip).ok_or(Error::Flow)?;
            let next = ip + len;
            match op {
                // NPUSHB, NPUSHW, PUSHB, PUSHW
                0x40 => {
                    let n = code[ip + 1] as usize;
                    for k in 0..n {
                        self.push(code[ip + 2 + k] as i64)?;
                    }
                }
                0x41 => {
                    let n = code[ip + 1] as usize;
                    for k in 0..n {
                        let o = ip + 2 + 2 * k;
                        self.push(i16::from_be_bytes([code[o], code[o + 1]]) as i64)?;
                    }
                }
                0xB0..=0xB7 => {
                    for k in 0..(op - 0xB0 + 1) as usize {
                        self.push(code[ip + 1 + k] as i64)?;
                    }
                }
                0xB8..=0xBF => {
                    for k in 0..(op - 0xB8 + 1) as usize {
                        let o = ip + 1 + 2 * k;
                        self.push(i16::from_be_bytes([code[o], code[o + 1]]) as i64)?;
                    }
                }
                // IF
                0x58 => {
                    if self.pop() == 0 {
                        ip = skip_cond(code, next, true)?;
                        continue;
                    }
                }
                // ELSE: reached only from a taken IF branch.
                0x1B => {
                    ip = skip_cond(code, next, false)?;
                    continue;
                }
                0x59 => {}
                // JMPR, JROT, JROF
                0x1C | 0x78 | 0x79 => {
                    let (jump, off) = if op == 0x1C {
                        (true, self.pop())
                    } else {
                        let cond = self.pop();
                        let off = self.pop();
                        ((cond != 0) == (op == 0x78), off)
                    };
                    if jump {
                        if off == 0 {
                            return Err(Error::Flow);
                        }
                        let t = ip as i64 + off;
                        if t < 0 || t as usize > code.len() {
                            return Err(Error::Flow);
                        }
                        ip = t as usize;
                        continue;
                    }
                }
                // FDEF
                0x2C => {
                    let n = self.pop();
                    let end = find_endf(code, next)?;
                    if n < 0 || n as usize >= self.inst.functions.len() {
                        return Err(Error::Bounds);
                    }
                    let range_delta = code[next..end] == *RANGE_DELTA_BODY;
                    self.inst.functions[n as usize] = Def { range, start: next, end, active: true, range_delta };
                    ip = end + 1;
                    continue;
                }
                // IDEF
                0x89 => {
                    let n = self.pop() as u8;
                    let end = find_endf(code, next)?;
                    let def = Def { range, start: next, end, active: true, range_delta: false };
                    if let Some(slot) = self.inst.idefs.iter_mut().find(|(o, _)| *o == n) {
                        slot.1 = def;
                    } else {
                        self.inst.idefs.push((n, def));
                    }
                    ip = end + 1;
                    continue;
                }
                // ENDF
                0x2D => {
                    let Some(mut f) = frames.pop() else {
                        return Err(Error::Flow);
                    };
                    f.count -= 1;
                    if f.count > 0 {
                        frames.push(f);
                        ip = f.start;
                        continue;
                    }
                    range = f.range;
                    ip = f.ret;
                    continue;
                }
                // CALL, LOOPCALL
                0x2B | 0x2A => {
                    let n = self.pop();
                    let count = if op == 0x2A { self.pop() } else { 1 };
                    if n < 0 || n as usize >= self.inst.functions.len() {
                        return Err(Error::Bounds);
                    }
                    let def = self.inst.functions[n as usize];
                    if !def.active {
                        return Err(Error::Bounds);
                    }
                    if count <= 0 {
                        ip = next;
                        continue;
                    }
                    if frames.len() >= 64 {
                        return Err(Error::Flow);
                    }
                    frames.push(Frame { range_delta: def.range_delta, range, ret: next, start: def.start, end: def.end, count });
                    range = def.range;
                    ip = def.start;
                    continue;
                }
                _ => {
                    if let Some(def) = self.inst.idefs.iter().find(|(o, _)| *o == op).map(|d| d.1) {
                        if frames.len() >= 64 {
                            return Err(Error::Flow);
                        }
                        frames.push(Frame { range_delta: false, range, ret: next, start: def.start, end: def.end, count: 1 });
                        range = def.range;
                        ip = def.start;
                        continue;
                    }
                    self.in_range_delta = frames.last().is_some_and(|f| f.range_delta);
                    match self.exec(op) {
                        Ok(()) => {}
                        // Bad references skip the instruction.
                        Err(Error::Bounds) => {}
                        Err(e) => return Err(e),
                    }
                }
            }
            ip = next;
        }
    }

    // ---- instructions ------------------------------------------------

    fn exec(&mut self, op: u8) -> R<()> {
        match op {
            0x00..=0x05 => {
                let v = if op & 1 != 0 { (0x4000, 0) } else { (0, 0x4000) };
                match op >> 1 {
                    0 => {
                        self.gs.pv = v;
                        self.gs.fv = v;
                        self.gs.dv = v;
                    }
                    1 => {
                        self.gs.pv = v;
                        self.gs.dv = v;
                    }
                    _ => self.gs.fv = v,
                }
                self.update_fdotp();
            }
            0x06..=0x09 => {
                let p2 = self.pop();
                let p1 = self.pop();
                if !self.check(1, p2) || !self.check(2, p1) {
                    return Err(Error::Bounds);
                }
                let a = self.zone(1).cur[p2 as usize];
                let b = self.zone(2).cur[p1 as usize];
                let (mut dx, mut dy) = (a.0 - b.0, a.1 - b.1);
                let mut perp = op & 1 != 0;
                if dx == 0 && dy == 0 {
                    dx = 0x4000;
                    perp = false;
                }
                if perp {
                    let t = dy;
                    dy = dx;
                    dx = -t;
                }
                let v = normalize(dx, dy);
                if op < 0x08 {
                    self.gs.pv = v;
                    self.gs.dv = v;
                } else {
                    self.gs.fv = v;
                }
                self.update_fdotp();
            }
            0x0A | 0x0B => {
                let y = self.pop() as i16 as i64;
                let x = self.pop() as i16 as i64;
                let v = normalize(x, y);
                if op == 0x0A {
                    self.gs.pv = v;
                    self.gs.dv = v;
                } else {
                    self.gs.fv = v;
                }
                self.update_fdotp();
            }
            0x0C => {
                let v = self.gs.pv;
                self.push(v.0)?;
                self.push(v.1)?;
            }
            0x0D => {
                let v = self.gs.fv;
                self.push(v.0)?;
                self.push(v.1)?;
            }
            0x0E => {
                self.gs.fv = self.gs.pv;
                self.update_fdotp();
            }
            0x0F => self.isect()?,
            0x10..=0x12 => {
                let v = self.pop();
                self.gs.rp[(op - 0x10) as usize] = v.max(0) as usize;
            }
            0x13..=0x15 => {
                let v = self.pop();
                if !(0..=1).contains(&v) {
                    return Err(Error::Bounds);
                }
                self.gs.gep[(op - 0x13) as usize] = v as usize;
            }
            0x16 => {
                let v = self.pop();
                if !(0..=1).contains(&v) {
                    return Err(Error::Bounds);
                }
                self.gs.gep = [v as usize; 3];
            }
            0x17 => {
                let v = self.pop();
                self.gs.loop_count = v.max(0).min(0xFFFF);
                if v < 0 {
                    return Err(Error::Bounds);
                }
            }
            0x18 => self.gs.round_state = ROUND_GRID,
            0x19 => self.gs.round_state = ROUND_HALF,
            0x1A => self.gs.minimum_distance = self.pop(),
            0x1D => self.gs.cvt_cutin = self.pop(),
            0x1E => self.gs.sw_cutin = self.pop(),
            0x1F => {
                let v = self.pop();
                self.gs.sw_value = mul_fix(v, self.inst.scale);
            }
            0x20 => {
                let v = self.pop();
                self.push(v)?;
                self.push(v)?;
            }
            0x21 => {
                self.pop();
            }
            0x22 => self.stack.clear(),
            0x23 => {
                let a = self.pop();
                let b = self.pop();
                self.push(a)?;
                self.push(b)?;
            }
            0x24 => {
                let n = self.stack.len() as i64;
                self.push(n)?;
            }
            0x25 | 0x26 => {
                let k = self.pop();
                let n = self.stack.len() as i64;
                if k <= 0 || k > n {
                    self.push(0)?;
                    return Err(Error::Bounds);
                }
                let i = (n - k) as usize;
                if op == 0x25 {
                    let v = self.stack[i];
                    self.push(v)?;
                } else {
                    let v = self.stack.remove(i);
                    self.push(v)?;
                }
            }
            0x27 => {
                let p2 = self.pop();
                let p1 = self.pop();
                if !self.check(1, p1) || !self.check(0, p2) {
                    return Err(Error::Bounds);
                }
                let d = self.project(self.zone(0).cur[p2 as usize], self.zone(1).cur[p1 as usize]) / 2;
                self.move_point(1, p1 as usize, d);
                self.move_point(0, p2 as usize, -d);
            }
            0x29 => {
                let p = self.pop();
                if !self.check(0, p) {
                    return Err(Error::Bounds);
                }
                let mut mask = 0xFF;
                if self.gs.fv.0 != 0 {
                    mask &= !TOUCH_X;
                }
                if self.gs.fv.1 != 0 {
                    mask &= !TOUCH_Y;
                }
                self.zone_mut(0).touch[p as usize] &= mask;
            }
            0x2E | 0x2F => {
                let p = self.pop();
                if !self.check(0, p) {
                    return Err(Error::Bounds);
                }
                let p = p as usize;
                let d = if op & 1 != 0 {
                    let cur = self.project(self.zone(0).cur[p], (0, 0));
                    self.round_move(cur) - cur
                } else {
                    0
                };
                self.move_point(0, p, d);
                self.gs.rp[0] = p;
                self.gs.rp[1] = p;
            }
            0x30 | 0x31 => self.iup(op & 1 != 0),
            0x32 | 0x33 => {
                let (dx, dy, _, _) = self.displacement(op)?;
                let count = std::mem::replace(&mut self.gs.loop_count, 1);
                for _ in 0..count {
                    let p = self.pop();
                    if !self.check(2, p) {
                        if self.stack.is_empty() {
                            break;
                        }
                        continue;
                    }
                    self.shift_point(p as usize, dx, dy, true);
                }
            }
            0x34 | 0x35 => {
                let (dx, dy, rz, rp) = self.displacement(op)?;
                let c = self.pop();
                let ends = self.zone(2).ends.clone();
                if c < 0 || c as usize >= ends.len() {
                    return Err(Error::Bounds);
                }
                let start = if c == 0 { 0 } else { ends[c as usize - 1] as usize + 1 };
                let end = ends[c as usize] as usize;
                let same = self.gs.gep[2] == self.gs.gep[rz];
                for i in start..=end.min(self.zone(2).len().saturating_sub(1)) {
                    if !same || i != rp {
                        self.shift_point(i, dx, dy, true);
                    }
                }
            }
            0x36 | 0x37 => {
                let (dx, dy, rz, rp) = self.displacement(op)?;
                let z = self.pop();
                if !(0..=1).contains(&z) {
                    return Err(Error::Bounds);
                }
                // Shifts zp2. Phantom points stay put.
                let limit = if self.gs.gep[2] == 0 {
                    self.zone(2).len()
                } else {
                    self.zone(2).ends.last().map_or(0, |&e| e as usize + 1)
                };
                let same = self.gs.gep[2] == self.gs.gep[rz];
                for i in 0..limit {
                    if !same || i != rp {
                        self.shift_point(i, dx, dy, false);
                    }
                }
            }
            0x38 if self.ms && self.in_range_delta => {
                self.pop();
                let count = std::mem::replace(&mut self.gs.loop_count, 1);
                for _ in 0..count {
                    self.pop();
                }
            }
            0x38 => {
                let amount = self.pop();
                let dx = mul_fix14(amount, self.gs.fv.0);
                let dy = mul_fix14(amount, self.gs.fv.1);
                let count = std::mem::replace(&mut self.gs.loop_count, 1);
                for _ in 0..count {
                    let p = self.pop();
                    if !self.check(2, p) {
                        if self.stack.is_empty() {
                            break;
                        }
                        continue;
                    }
                    let p = p as usize;
                    if self.backward {
                        // Backward compatibility treats SHPIX like DELTAP:
                        // y only, before IUP, on touched points or in
                        // composites.
                        let ok = !(self.iupx && self.iupy)
                            && ((self.composite && self.gs.fv.1 != 0)
                                || self.zone(2).touch[p] & TOUCH_Y != 0);
                        if ok {
                            self.shift_point(p, 0, dy, true);
                        }
                    } else {
                        self.shift_point(p, dx, dy, true);
                    }
                }
            }
            0x39 => self.ip()?,
            0x3A | 0x3B => {
                let d = self.pop();
                let p = self.pop();
                let rp0 = self.gs.rp[0];
                if !self.check(1, p) || !self.check(0, rp0 as i64) {
                    return Err(Error::Bounds);
                }
                let p = p as usize;
                if self.gs.gep[1] == 0 {
                    let o = self.zone(0).org[rp0];
                    self.zone_mut(1).org[p] = o;
                    self.move_orig(1, p, d);
                    let o = self.zone(1).org[p];
                    self.zone_mut(1).cur[p] = o;
                }
                let mut d = d;
                if self.ms_x() && self.gs.gep[0] != 0 && self.gs.gep[1] != 0 {
                    // The requested distance gives way to the original one.
                    d = self.dual_project(self.zone(1).org[p], self.zone(0).org[rp0]);
                }
                let cur = self.project(self.zone(1).cur[p], self.zone(0).cur[rp0]);
                self.move_point(1, p, d - cur);
                self.gs.rp[1] = rp0;
                self.gs.rp[2] = p;
                if op & 1 != 0 {
                    self.gs.rp[0] = p;
                }
            }
            0x3C => {
                let rp0 = self.gs.rp[0];
                let count = std::mem::replace(&mut self.gs.loop_count, 1);
                for _ in 0..count {
                    let p = self.pop();
                    if !self.check(1, p) || !self.check(0, rp0 as i64) {
                        if self.stack.is_empty() {
                            break;
                        }
                        continue;
                    }
                    let d = self.project(self.zone(1).cur[p as usize], self.zone(0).cur[rp0]);
                    self.move_point(1, p as usize, -d);
                }
            }
            0x3D => self.gs.round_state = ROUND_DOUBLE,
            0x3E | 0x3F => {
                let cvt = self.pop();
                let p = self.pop();
                if !self.check(0, p) || cvt < 0 || cvt as usize >= self.inst.cvt.len() {
                    return Err(Error::Bounds);
                }
                let p = p as usize;
                let mut d = self.inst.cvt[cvt as usize];
                if self.gs.gep[0] == 0 {
                    let o = (mul_fix14(d, self.gs.fv.0), mul_fix14(d, self.gs.fv.1));
                    let z = self.zone_mut(0);
                    z.org[p] = o;
                    z.cur[p] = o;
                }
                let org = self.project(self.zone(0).cur[p], (0, 0));
                if op & 1 != 0 {
                    if (d - org).abs() > self.gs.cvt_cutin {
                        d = org;
                    }
                    d = self.round_move(d);
                }
                self.move_point(0, p, d - org);
                self.gs.rp[0] = p;
                self.gs.rp[1] = p;
            }
            0x42 => {
                let v = self.pop();
                let i = self.pop();
                if i < 0 || i as usize >= self.inst.storage.len() {
                    return Err(Error::Bounds);
                }
                self.inst.storage[i as usize] = v;
            }
            0x43 => {
                let i = self.pop();
                let v = if i < 0 || i as usize >= self.inst.storage.len() {
                    0
                } else {
                    self.inst.storage[i as usize]
                };
                self.push(v)?;
            }
            0x44 | 0x70 => {
                let v = self.pop();
                let i = self.pop();
                if i < 0 || i as usize >= self.inst.cvt.len() {
                    return Err(Error::Bounds);
                }
                self.inst.cvt[i as usize] = if op == 0x70 { mul_fix(v, self.inst.scale) } else { v };
            }
            0x45 => {
                let i = self.pop();
                let v = if i < 0 || i as usize >= self.inst.cvt.len() {
                    0
                } else {
                    self.inst.cvt[i as usize]
                };
                self.push(v)?;
            }
            0x46 | 0x47 => {
                let p = self.pop();
                if !self.check(2, p) {
                    self.push(0)?;
                    return Err(Error::Bounds);
                }
                let v = if op & 1 != 0 {
                    self.dual_project(self.zone(2).org[p as usize], (0, 0))
                } else {
                    self.project(self.zone(2).cur[p as usize], (0, 0))
                };
                self.push(v)?;
            }
            0x48 => {
                let k = self.pop();
                let p = self.pop();
                if !self.check(2, p) {
                    return Err(Error::Bounds);
                }
                let p = p as usize;
                let d = k - self.project(self.zone(2).cur[p], (0, 0));
                self.move_point(2, p, d);
                if self.gs.gep[2] == 0 {
                    let c = self.zone(2).cur[p];
                    self.zone_mut(2).org[p] = c;
                }
            }
            0x49 | 0x4A => {
                // Top of stack names a point in zp1, the next one in zp0;
                // the result is zp0 point minus zp1 point.
                let k = self.pop();
                let l = self.pop();
                if !self.check(0, l) || !self.check(1, k) {
                    self.push(0)?;
                    return Err(Error::Bounds);
                }
                let (k, l) = (k as usize, l as usize);
                // MD[1] measures the fitted outline, MD[0] the original.
                let d = if op & 1 != 0 {
                    self.project(self.zone(0).cur[l], self.zone(1).cur[k])
                } else if self.gs.gep[0] == 0 || self.gs.gep[1] == 0 {
                    self.dual_project(self.zone(0).org[l], self.zone(1).org[k])
                } else {
                    let d = self.dual_project(self.zone(0).orus[l], self.zone(1).orus[k]);
                    mul_fix(d, self.orus_scale)
                };
                self.push(d)?;
            }
            0x4B => {
                let v = self.inst.ppem;
                self.push(v)?;
            }
            0x4C => {
                let v = self.inst.point_size;
                self.push(v)?;
            }
            0x4D => self.gs.auto_flip = true,
            0x4E => self.gs.auto_flip = false,
            0x4F => {
                self.pop();
            }
            0x50..=0x55 => {
                let b = self.pop();
                let a = self.pop();
                let r = match op {
                    0x50 => a < b,
                    0x51 => a <= b,
                    0x52 => a > b,
                    0x53 => a >= b,
                    0x54 => a == b,
                    _ => a != b,
                };
                self.push(r as i64)?;
            }
            0x56 | 0x57 => {
                let a = self.pop();
                let v = self.round(a);
                let odd = (v & 127) == 64;
                self.push((odd == (op == 0x56)) as i64)?;
            }
            0x5A => {
                let b = self.pop();
                let a = self.pop();
                self.push((a != 0 && b != 0) as i64)?;
            }
            0x5B => {
                let b = self.pop();
                let a = self.pop();
                self.push((a != 0 || b != 0) as i64)?;
            }
            0x5C => {
                let a = self.pop();
                self.push((a == 0) as i64)?;
            }
            0x5D | 0x71 | 0x72 => {
                let base = match op {
                    0x5D => 0,
                    0x71 => 16,
                    _ => 32,
                };
                self.deltap(base)?;
            }
            0x73..=0x75 => {
                let base = (op - 0x73) as i64 * 16;
                self.deltac(base)?;
            }
            0x5E => self.gs.delta_base = self.pop(),
            0x5F => self.gs.delta_shift = self.pop().clamp(0, 6),
            0x60 => {
                let b = self.pop();
                let a = self.pop();
                self.push(a.wrapping_add(b))?;
            }
            0x61 => {
                let b = self.pop();
                let a = self.pop();
                self.push(a.wrapping_sub(b))?;
            }
            0x62 => {
                let b = self.pop();
                let a = self.pop();
                if b == 0 {
                    self.push(0)?;
                    return Err(Error::Flow);
                }
                self.push(mul_div_no_round(a, 64, b))?;
            }
            0x63 => {
                let b = self.pop();
                let a = self.pop();
                self.push(mul_div(a, b, 64))?;
            }
            0x64 => {
                let a = self.pop();
                self.push(a.abs())?;
            }
            0x65 => {
                let a = self.pop();
                self.push(-a)?;
            }
            0x66 => {
                let a = self.pop();
                self.push(a & !63)?;
            }
            0x67 => {
                let a = self.pop();
                self.push((a + 63) & !63)?;
            }
            0x68..=0x6B => {
                let a = self.pop();
                let v = self.round(a);
                self.push(v)?;
            }
            0x6C..=0x6F => {}
            0x76 => {
                let s = self.pop();
                self.set_super_round(0x4000, s);
                self.gs.round_state = ROUND_SUPER;
            }
            0x77 => {
                let s = self.pop();
                self.set_super_round(0x2D41, s);
                self.gs.round_state = ROUND_SUPER45;
            }
            0x7A => self.gs.round_state = ROUND_OFF,
            0x7C => self.gs.round_state = ROUND_UP,
            0x7D => self.gs.round_state = ROUND_DOWN,
            0x7E | 0x7F => {
                self.pop();
            }
            0x80 => {
                let count = std::mem::replace(&mut self.gs.loop_count, 1);
                let blocked = self.backward && self.iupx && self.iupy;
                for _ in 0..count {
                    let p = self.pop();
                    if !self.check(0, p) {
                        if self.stack.is_empty() {
                            break;
                        }
                        continue;
                    }
                    if !blocked {
                        let z = self.zone_mut(0);
                        z.on[p as usize] = !z.on[p as usize];
                    }
                }
            }
            0x81 | 0x82 => {
                let hi = self.pop();
                let lo = self.pop();
                if !self.check(0, hi) || !self.check(0, lo) {
                    return Err(Error::Bounds);
                }
                if self.backward && self.iupx && self.iupy {
                    return Ok(());
                }
                let z = self.zone_mut(0);
                for i in lo as usize..=hi as usize {
                    z.on[i] = op == 0x81;
                }
            }
            0x85 => {
                let v = self.pop();
                self.gs.scan_control = v as u32;
            }
            0x86 | 0x87 => {
                let p2 = self.pop();
                let p1 = self.pop();
                if !self.check(1, p2) || !self.check(2, p1) {
                    return Err(Error::Bounds);
                }
                let (p1, p2) = (p1 as usize, p2 as usize);
                let mut perp = op & 1 != 0;
                let a = self.zone(1).org[p2];
                let b = self.zone(2).org[p1];
                let (mut dx, mut dy) = (a.0 - b.0, a.1 - b.1);
                if dx == 0 && dy == 0 {
                    dx = 0x4000;
                    perp = false;
                }
                if perp {
                    let t = dy;
                    dy = dx;
                    dx = -t;
                }
                self.gs.dv = normalize(dx, dy);
                let a = self.zone(1).cur[p2];
                let b = self.zone(2).cur[p1];
                let (mut dx, mut dy) = (a.0 - b.0, a.1 - b.1);
                if dx == 0 && dy == 0 {
                    dx = 0x4000;
                    perp = false;
                }
                if perp {
                    let t = dy;
                    dy = dx;
                    dx = -t;
                }
                self.gs.pv = normalize(dx, dy);
                self.update_fdotp();
            }
            0x88 => {
                let sel = self.pop();
                let mut k = 0i64;
                if sel & 1 != 0 {
                    k = self.inst.config.version as i64;
                }
                let bits = self.inst.config.info_bits as i64;
                for b in 5..=12 {
                    if sel & (1 << b) != 0 {
                        k |= bits & (1 << (b + 7));
                    }
                }
                self.push(k)?;
            }
            0x8A => {
                let a = self.pop();
                let b = self.pop();
                let c = self.pop();
                self.push(b)?;
                self.push(a)?;
                self.push(c)?;
            }
            0x8B => {
                let b = self.pop();
                let a = self.pop();
                self.push(a.max(b))?;
            }
            0x8C => {
                let b = self.pop();
                let a = self.pop();
                self.push(a.min(b))?;
            }
            0x8D => self.gs.scan_type = self.pop(),
            0x8E => {
                let sel = self.pop();
                let v = self.pop();
                if !(1..=3).contains(&sel) {
                    return Ok(());
                }
                let bit = 1u8 << (sel - 1);
                // Selector 3 (native ClearType) only counts in prep.
                self.gs.instruct_control = (self.gs.instruct_control & !bit) | if v != 0 { bit } else { 0 };
            }
            0xC0..=0xDF => self.mdrp(op)?,
            0xE0..=0xFF => self.mirp(op)?,
            _ => return Err(Error::Opcode(op)),
        }
        Ok(())
    }

    /// SHP/SHC/SHZ reference: displacement of rp2 (zp1) or rp1 (zp0).
    fn displacement(&mut self, op: u8) -> R<(i64, i64, usize, usize)> {
        let (z, p) = if op & 1 != 0 { (0, self.gs.rp[1]) } else { (1, self.gs.rp[2]) };
        if !self.check(z, p as i64) {
            return Err(Error::Bounds);
        }
        let zone = self.zone(z);
        let d = self.project(zone.cur[p], zone.org[p]);
        Ok((
            mul_div(d, self.gs.fv.0, self.fdotp),
            mul_div(d, self.gs.fv.1, self.fdotp),
            z,
            p,
        ))
    }

    fn isect(&mut self) -> R<()> {
        let b1 = self.pop();
        let b0 = self.pop();
        let a1 = self.pop();
        let a0 = self.pop();
        let p = self.pop();
        if !self.check(2, p)
            || !self.check(1, a0)
            || !self.check(1, a1)
            || !self.check(0, b0)
            || !self.check(0, b1)
        {
            return Err(Error::Bounds);
        }
        let (pa0, pa1) = (self.zone(1).cur[a0 as usize], self.zone(1).cur[a1 as usize]);
        let (pb0, pb1) = (self.zone(0).cur[b0 as usize], self.zone(0).cur[b1 as usize]);
        let (dbx, dby) = (pb1.0 - pb0.0, pb1.1 - pb0.1);
        let (dax, day) = (pa1.0 - pa0.0, pa1.1 - pa0.1);
        let (dx, dy) = (pb0.0 - pa0.0, pb0.1 - pa0.1);
        let disc = mul_div(dax, -dby, 0x40) + mul_div(day, dbx, 0x40);
        let dot = mul_div(dax, dbx, 0x40) + mul_div(day, dby, 0x40);
        let r = if 19 * disc.abs() > dot.abs() {
            let val = mul_div(dx, -dby, 0x40) + mul_div(dy, dbx, 0x40);
            (pa0.0 + mul_div(val, dax, disc), pa0.1 + mul_div(val, day, disc))
        } else {
            (
                (pa0.0 + pa1.0 + pb0.0 + pb1.0) / 4,
                (pa0.1 + pa1.1 + pb0.1 + pb1.1) / 4,
            )
        };
        let z = self.zone_mut(2);
        z.cur[p as usize] = r;
        z.touch[p as usize] |= TOUCH_X | TOUCH_Y;
        Ok(())
    }

    fn ip(&mut self) -> R<()> {
        let count = std::mem::replace(&mut self.gs.loop_count, 1);
        let (rp1, rp2) = (self.gs.rp[1], self.gs.rp[2]);
        let twilight = self.gs.gep[0] == 0 || self.gs.gep[1] == 0 || self.gs.gep[2] == 0;
        // Original distances stay in design units outside the twilight
        // zone: only their ratio matters, and scaling would round.
        let orig = |z: &Zone, p: usize| if twilight { z.org[p] } else { z.orus[p] };
        let valid = self.check(0, rp1 as i64) && self.check(1, rp2 as i64);
        let (orus_base, cur_base, old_range, cur_range) = if valid {
            let ob = orig(self.zone(0), rp1);
            let cb = self.zone(0).cur[rp1];
            let old = self.dual_project(orig(self.zone(1), rp2), ob);
            let cur = self.project(self.zone(1).cur[rp2], cb);
            (ob, cb, old, cur)
        } else {
            ((0, 0), (0, 0), 0, 0)
        };
        for _ in 0..count {
            let p = self.pop();
            if !self.check(2, p) {
                if self.stack.is_empty() {
                    break;
                }
                continue;
            }
            let p = p as usize;
            let org = self.dual_project(orig(self.zone(2), p), orus_base);
            let cur = self.project(self.zone(2).cur[p], cur_base);
            let new = if org == 0 {
                0
            } else if old_range != 0 {
                mul_div(org, cur_range, old_range)
            } else {
                cur
            };
            self.move_point(2, p, new - cur);
        }
        Ok(())
    }

    fn iup(&mut self, x: bool) {
        if self.glyph.ends.is_empty() {
            return;
        }
        if self.backward {
            if self.iupx && self.iupy {
                return;
            }
            if x {
                self.iupx = true;
            } else {
                self.iupy = true;
            }
        }
        let mask = if x { TOUCH_X } else { TOUCH_Y };
        let g = &mut *self.glyph;
        let axis = |v: (i64, i64)| if x { v.0 } else { v.1 };
        let n = g.cur.len();
        let mut point = 0usize;
        let ends = g.ends.clone();
        for &end in &ends {
            let end = (end as usize).min(n.saturating_sub(1));
            let first = point;
            while point <= end && g.touch[point] & mask == 0 {
                point += 1;
            }
            if point <= end {
                let first_touched = point;
                let mut cur_touched = point;
                point += 1;
                while point <= end {
                    if g.touch[point] & mask != 0 {
                        iup_interp(g, x, cur_touched + 1, point - 1, cur_touched, point);
                        cur_touched = point;
                    }
                    point += 1;
                }
                if cur_touched == first_touched {
                    let d = axis(g.cur[cur_touched]) - axis(g.org[cur_touched]);
                    for i in first..=end {
                        if i != cur_touched {
                            if x {
                                g.cur[i].0 += d;
                            } else {
                                g.cur[i].1 += d;
                            }
                        }
                    }
                } else {
                    iup_interp(g, x, cur_touched + 1, end, cur_touched, first_touched);
                    if first_touched > 0 {
                        iup_interp(g, x, first, first_touched - 1, cur_touched, first_touched);
                    }
                }
            }
            point = end + 1;
        }
    }

    fn deltap(&mut self, base: i64) -> R<()> {
        let n = self.pop();
        let ppem = self.inst.ppem;
        for _ in 0..n.max(0) {
            if self.stack.len() < 2 {
                self.stack.clear();
                return Err(Error::Stack);
            }
            let a = self.pop();
            let b = self.pop();
            if !self.check(0, a) {
                continue;
            }
            let c = ((b & 0xF0) >> 4) + self.gs.delta_base + base;
            if c != ppem {
                continue;
            }
            let mut s = (b & 0xF) - 8;
            if s >= 0 {
                s += 1;
            }
            let d = s * (1 << (6 - self.gs.delta_shift));
            let a = a as usize;
            if self.ms_x() {
                continue;
            }
            if self.ms {
                // y deltas only reach points already touched in y (or any
                // point of a composite).
                if self.composite || self.zone(0).touch[a] & TOUCH_Y != 0 {
                    self.move_point(0, a, d);
                }
                continue;
            }
            if self.backward {
                let ok = !(self.iupx && self.iupy)
                    && ((self.composite && self.gs.fv.1 != 0)
                        || self.zone(0).touch[a] & TOUCH_Y != 0);
                if ok {
                    self.move_point(0, a, d);
                }
            } else {
                self.move_point(0, a, d);
            }
        }
        Ok(())
    }

    fn deltac(&mut self, base: i64) -> R<()> {
        let n = self.pop();
        let ppem = self.inst.ppem;
        for _ in 0..n.max(0) {
            if self.stack.len() < 2 {
                self.stack.clear();
                return Err(Error::Stack);
            }
            let a = self.pop();
            let b = self.pop();
            if a < 0 || a as usize >= self.inst.cvt.len() {
                continue;
            }
            let c = ((b & 0xF0) >> 4) + self.gs.delta_base + base;
            if c != ppem {
                continue;
            }
            let mut s = (b & 0xF) - 8;
            if s >= 0 {
                s += 1;
            }
            self.inst.cvt[a as usize] += s * (1 << (6 - self.gs.delta_shift));
        }
        Ok(())
    }

    fn mdrp(&mut self, op: u8) -> R<()> {
        let p = self.pop();
        let rp0 = self.gs.rp[0];
        if !self.check(1, p) || !self.check(0, rp0 as i64) {
            return Err(Error::Bounds);
        }
        let p = p as usize;
        let mut org = if self.gs.gep[0] == 0 || self.gs.gep[1] == 0 {
            self.dual_project(self.zone(1).org[p], self.zone(0).org[rp0])
        } else {
            let d = self.dual_project(self.zone(1).orus[p], self.zone(0).orus[rp0]);
            mul_fix(d, self.orus_scale)
        };
        let raw = org;
        if (org - self.gs.sw_value).abs() < self.gs.sw_cutin {
            org = if org >= 0 { self.gs.sw_value } else { -self.gs.sw_value };
        }
        let mut d = if op & 4 != 0 { self.round(org) } else { round_none(org) };
        if self.ms_x() {
            // Scaled original positions, so an unmoved reference leaves the
            // point exactly where it is.
            let o = self.dual_project(self.zone(1).org[p], self.zone(0).org[rp0]);
            let _ = raw;
            let o = if op & 4 != 0 { self.round_move(o) } else { o };
            d = ms_min_distance(o, op, self.gs.minimum_distance);
        } else if op & 8 != 0 {
            let md = self.gs.minimum_distance;
            if org >= 0 {
                d = d.max(md);
            } else {
                d = d.min(-md);
            }
        }
        let cur = self.project(self.zone(1).cur[p], self.zone(0).cur[rp0]);
        self.move_point(1, p, d - cur);
        self.gs.rp[1] = rp0;
        self.gs.rp[2] = p;
        if op & 16 != 0 {
            self.gs.rp[0] = p;
        }
        Ok(())
    }

    fn mirp(&mut self, op: u8) -> R<()> {
        let cvt = self.pop();
        let p = self.pop();
        let rp0 = self.gs.rp[0];
        if !self.check(1, p) || !self.check(0, rp0 as i64) || cvt < -1 || cvt >= self.inst.cvt.len() as i64 {
            return Err(Error::Bounds);
        }
        let p = p as usize;
        let mut cd = if cvt < 0 { 0 } else { self.inst.cvt[cvt as usize] };
        if (cd - self.gs.sw_value).abs() < self.gs.sw_cutin {
            cd = if cd >= 0 { self.gs.sw_value } else { -self.gs.sw_value };
        }
        if self.gs.gep[1] == 0 {
            let base = self.zone(0).org[rp0];
            let o = (base.0 + mul_fix14(cd, self.gs.fv.0), base.1 + mul_fix14(cd, self.gs.fv.1));
            let z = self.zone_mut(1);
            z.org[p] = o;
            z.cur[p] = o;
        }
        let org = self.dual_project(self.zone(1).org[p], self.zone(0).org[rp0]);
        let cur = self.project(self.zone(1).cur[p], self.zone(0).cur[rp0]);
        if self.gs.auto_flip && (org ^ cd) < 0 {
            cd = -cd;
        }
        let mut d = if self.ms_x() && self.gs.gep[1] != 0 {
            // The CVT wins only within a sixteenth of the cut-in, whether or
            // not the instruction rounds.
            let base = if (cd - org).abs() <= self.gs.cvt_cutin / 16 { cd } else { org };
            let o = if op & 4 != 0 { self.round_move(base) } else { base };
            ms_min_distance(o, op, self.gs.minimum_distance)
        } else if op & 4 != 0 {
            // The cut-in applies only within one zone.
            if self.gs.gep[0] == self.gs.gep[1] && (cd - org).abs() > self.gs.cvt_cutin {
                cd = org;
            }
            self.round(cd)
        } else {
            round_none(cd)
        };
        if op & 8 != 0 && !(self.ms_x() && self.gs.gep[1] != 0) {
            let md = self.gs.minimum_distance;
            if org >= 0 {
                d = d.max(md);
            } else {
                d = d.min(-md);
            }
        }
        self.move_point(1, p, d - cur);
        self.gs.rp[1] = rp0;
        if op & 16 != 0 {
            self.gs.rp[0] = p;
        }
        self.gs.rp[2] = p;
        Ok(())
    }
}

/// Compatibility-mode x distance: the original length, held to half the
/// minimum distance when the instruction asks for one.
fn ms_min_distance(org: i64, op: u8, md: i64) -> i64 {
    if op & 8 == 0 {
        return org;
    }
    let half = md / 2;
    if org >= 0 {
        org.max(half)
    } else {
        org.min(-half)
    }
}

fn round_none(d: i64) -> i64 {
    d
}

fn iup_interp(g: &mut Zone, x: bool, p1: usize, p2: usize, ref1: usize, ref2: usize) {
    if p1 > p2 || ref1 >= g.cur.len() || ref2 >= g.cur.len() {
        return;
    }
    let a = |v: (i64, i64)| if x { v.0 } else { v.1 };
    let (mut r1, mut r2) = (ref1, ref2);
    if a(g.orus[r1]) > a(g.orus[r2]) {
        std::mem::swap(&mut r1, &mut r2);
    }
    let (orus1, orus2) = (a(g.orus[r1]), a(g.orus[r2]));
    let (org1, org2) = (a(g.org[r1]), a(g.org[r2]));
    let (cur1, cur2) = (a(g.cur[r1]), a(g.cur[r2]));
    let (d1, d2) = (cur1 - org1, cur2 - org2);
    let set = |g: &mut Zone, i: usize, v: i64| {
        if x {
            g.cur[i].0 = v;
        } else {
            g.cur[i].1 = v;
        }
    };
    if cur1 == cur2 || orus1 == orus2 {
        for i in p1..=p2.min(g.cur.len() - 1) {
            let o = a(g.org[i]);
            let v = if o <= org1 {
                o + d1
            } else if o >= org2 {
                o + d2
            } else {
                cur1
            };
            set(g, i, v);
        }
    } else {
        let mut scale = None;
        for i in p1..=p2.min(g.cur.len() - 1) {
            let o = a(g.org[i]);
            let v = if o <= org1 {
                o + d1
            } else if o >= org2 {
                o + d2
            } else {
                let s = *scale.get_or_insert_with(|| div_fix(cur2 - cur1, orus2 - orus1));
                cur1 + mul_fix(a(g.orus[i]) - orus1, s)
            };
            set(g, i, v);
        }
    }
}

/// Length in bytes of the instruction at `ip`.
fn insn_len(code: &[u8], ip: usize) -> Option<usize> {
    let op = *code.get(ip)?;
    let len = match op {
        0x40 => 2 + *code.get(ip + 1)? as usize,
        0x41 => 2 + 2 * *code.get(ip + 1)? as usize,
        0xB0..=0xB7 => 1 + (op - 0xAF) as usize,
        0xB8..=0xBF => 1 + 2 * (op - 0xB7) as usize,
        _ => 1,
    };
    if ip + len > code.len() {
        return None;
    }
    Some(len)
}

/// From just after an IF (or ELSE), skips to just after the matching ELSE
/// (if `stop_at_else`) or EIF.
fn skip_cond(code: &[u8], mut ip: usize, stop_at_else: bool) -> R<usize> {
    let mut depth = 0;
    while ip < code.len() {
        let op = code[ip];
        let len = insn_len(code, ip).ok_or(Error::Flow)?;
        match op {
            0x58 => depth += 1,
            0x1B if depth == 0 && stop_at_else => return Ok(ip + len),
            0x59 => {
                if depth == 0 {
                    return Ok(ip + len);
                }
                depth -= 1;
            }
            _ => {}
        }
        ip += len;
    }
    Err(Error::Flow)
}

fn find_endf(code: &[u8], mut ip: usize) -> R<usize> {
    while ip < code.len() {
        let op = code[ip];
        let len = insn_len(code, ip).ok_or(Error::Flow)?;
        if op == 0x2D {
            return Ok(ip);
        }
        if op == 0x2C || op == 0x89 {
            return Err(Error::Flow);
        }
        ip += len;
    }
    Err(Error::Flow)
}
