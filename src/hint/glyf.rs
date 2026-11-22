//! Raw `glyf` access: points, on-curve flags, contours, instructions and
//! composite components, in design units.

/// Composite component flags.
pub const ARG_1_AND_2_ARE_WORDS: u16 = 0x0001;
pub const ARGS_ARE_XY_VALUES: u16 = 0x0002;
pub const ROUND_XY_TO_GRID: u16 = 0x0004;
pub const WE_HAVE_A_SCALE: u16 = 0x0008;
pub const MORE_COMPONENTS: u16 = 0x0020;
pub const WE_HAVE_AN_X_AND_Y_SCALE: u16 = 0x0040;
pub const WE_HAVE_A_TWO_BY_TWO: u16 = 0x0080;
pub const WE_HAVE_INSTRUCTIONS: u16 = 0x0100;
pub const USE_MY_METRICS: u16 = 0x0200;
pub const SCALED_COMPONENT_OFFSET: u16 = 0x0800;
pub const UNSCALED_COMPONENT_OFFSET: u16 = 0x1000;

#[derive(Clone, Debug, Default)]
pub struct SimpleGlyph<'a> {
    pub x_min: i16,
    pub y_max: i16,
    pub points: Vec<(i32, i32)>,
    pub on_curve: Vec<bool>,
    /// Index of the last point of each contour.
    pub ends: Vec<u16>,
    pub instructions: &'a [u8],
}

#[derive(Clone, Copy, Debug)]
pub struct Component {
    pub flags: u16,
    pub glyph: u16,
    pub arg1: i32,
    pub arg2: i32,
    /// 2x2 matrix in 2.14: xx, yx, xy, yy (applied as x' = xx*x + xy*y).
    pub matrix: Option<[i32; 4]>,
}

#[derive(Clone, Debug)]
pub enum Glyph<'a> {
    Empty,
    Simple(SimpleGlyph<'a>),
    Composite {
        x_min: i16,
        y_max: i16,
        components: Vec<Component>,
        instructions: &'a [u8],
    },
}

pub struct GlyfTables<'a> {
    pub glyf: &'a [u8],
    pub loca: &'a [u8],
    pub long_loca: bool,
}

fn u16_at(d: &[u8], o: usize) -> Option<u16> {
    d.get(o..o + 2).map(|b| u16::from_be_bytes([b[0], b[1]]))
}

fn i16_at(d: &[u8], o: usize) -> Option<i16> {
    u16_at(d, o).map(|v| v as i16)
}

fn u32_at(d: &[u8], o: usize) -> Option<u32> {
    d.get(o..o + 4).map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
}

impl<'a> GlyfTables<'a> {
    pub fn new(glyf: &'a [u8], loca: &'a [u8], head: &[u8]) -> Option<Self> {
        let long_loca = i16_at(head, 50)? != 0;
        Some(Self { glyf, loca, long_loca })
    }

    fn range(&self, glyph: u16) -> Option<(usize, usize)> {
        let i = glyph as usize;
        let (a, b) = if self.long_loca {
            (u32_at(self.loca, i * 4)? as usize, u32_at(self.loca, i * 4 + 4)? as usize)
        } else {
            (
                u16_at(self.loca, i * 2)? as usize * 2,
                u16_at(self.loca, i * 2 + 2)? as usize * 2,
            )
        };
        if b < a || b > self.glyf.len() {
            return None;
        }
        Some((a, b))
    }

    pub fn glyph(&self, glyph: u16) -> Option<Glyph<'a>> {
        let (a, b) = self.range(glyph)?;
        if a == b {
            return Some(Glyph::Empty);
        }
        let d = &self.glyf[a..b];
        let contours = i16_at(d, 0)?;
        let x_min = i16_at(d, 2)?;
        let y_max = i16_at(d, 8)?;
        if contours >= 0 {
            parse_simple(d, contours as usize, x_min, y_max).map(Glyph::Simple)
        } else {
            parse_composite(d, x_min, y_max)
        }
    }
}

fn parse_simple(d: &[u8], contours: usize, x_min: i16, y_max: i16) -> Option<SimpleGlyph<'_>> {
    let mut o = 10;
    let mut ends = Vec::with_capacity(contours);
    for _ in 0..contours {
        ends.push(u16_at(d, o)?);
        o += 2;
    }
    let n = ends.last().map_or(0, |&e| e as usize + 1);
    let ilen = u16_at(d, o)? as usize;
    o += 2;
    let instructions = d.get(o..o + ilen)?;
    o += ilen;
    let mut flags = Vec::with_capacity(n);
    while flags.len() < n {
        let f = *d.get(o)?;
        o += 1;
        flags.push(f);
        if f & 0x08 != 0 {
            let r = *d.get(o)?;
            o += 1;
            for _ in 0..r {
                flags.push(f);
            }
        }
    }
    flags.truncate(n);
    let mut xs = Vec::with_capacity(n);
    let mut v = 0i32;
    for &f in &flags {
        if f & 0x02 != 0 {
            let dx = *d.get(o)? as i32;
            o += 1;
            v += if f & 0x10 != 0 { dx } else { -dx };
        } else if f & 0x10 == 0 {
            v += i16_at(d, o)? as i32;
            o += 2;
        }
        xs.push(v);
    }
    let mut points = Vec::with_capacity(n);
    v = 0;
    for (i, &f) in flags.iter().enumerate() {
        if f & 0x04 != 0 {
            let dy = *d.get(o)? as i32;
            o += 1;
            v += if f & 0x20 != 0 { dy } else { -dy };
        } else if f & 0x20 == 0 {
            v += i16_at(d, o)? as i32;
            o += 2;
        }
        points.push((xs[i], v));
    }
    Some(SimpleGlyph {
        x_min,
        y_max,
        on_curve: flags.iter().map(|f| f & 1 != 0).collect(),
        points,
        ends,
        instructions,
    })
}

fn parse_composite(d: &[u8], x_min: i16, y_max: i16) -> Option<Glyph<'_>> {
    let mut o = 10;
    let mut components = Vec::new();
    let mut last_flags;
    loop {
        let flags = u16_at(d, o)?;
        let glyph = u16_at(d, o + 2)?;
        o += 4;
        let (arg1, arg2) = if flags & ARG_1_AND_2_ARE_WORDS != 0 {
            let r = if flags & ARGS_ARE_XY_VALUES != 0 {
                (i16_at(d, o)? as i32, i16_at(d, o + 2)? as i32)
            } else {
                (u16_at(d, o)? as i32, u16_at(d, o + 2)? as i32)
            };
            o += 4;
            r
        } else {
            let (a, b) = (*d.get(o)?, *d.get(o + 1)?);
            o += 2;
            if flags & ARGS_ARE_XY_VALUES != 0 {
                (a as i8 as i32, b as i8 as i32)
            } else {
                (a as i32, b as i32)
            }
        };
        let matrix = if flags & WE_HAVE_A_SCALE != 0 {
            let s = i16_at(d, o)? as i32;
            o += 2;
            Some([s, 0, 0, s])
        } else if flags & WE_HAVE_AN_X_AND_Y_SCALE != 0 {
            let (a, b) = (i16_at(d, o)? as i32, i16_at(d, o + 2)? as i32);
            o += 4;
            Some([a, 0, 0, b])
        } else if flags & WE_HAVE_A_TWO_BY_TWO != 0 {
            let m = [
                i16_at(d, o)? as i32,
                i16_at(d, o + 2)? as i32,
                i16_at(d, o + 4)? as i32,
                i16_at(d, o + 6)? as i32,
            ];
            o += 8;
            // File order is xscale, scale01, scale10, yscale:
            // x' = xscale*x + scale10*y, y' = scale01*x + yscale*y.
            Some([m[0], m[1], m[2], m[3]])
        } else {
            None
        };
        components.push(Component { flags, glyph, arg1, arg2, matrix });
        last_flags = flags;
        if flags & MORE_COMPONENTS == 0 {
            break;
        }
    }
    let instructions = if last_flags & WE_HAVE_INSTRUCTIONS != 0 {
        let n = u16_at(d, o)? as usize;
        d.get(o + 2..o + 2 + n).unwrap_or(&[])
    } else {
        &[]
    };
    Some(Glyph::Composite { x_min, y_max, components, instructions })
}
