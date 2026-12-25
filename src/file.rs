//! What is in a `.rde` file. All numbers are little-endian, all texts are a u32 length and UTF-16.
//!
//! ```text
//! 0x00  "HE", u16 (19 or 21 in the samples), u32 stitches in the whole design, u32 threads, u32 width, u32 height (0.1 mm)
//! 0xa0  sections up to the end of the file: tag, u32 length, content
//!       0x02         the threads: u32 count, then for each: red, green, blue, 0, number, name, maker, 4 bytes
//!       0x64 - 0x6a  the objects, in sewing order. 0x64 has no outline, 0x65 is a column (its two sides), 0x66 an area, 0x67 a line
//! ```
//!
//! The content of an object is mixed (XOR) with a row of numbers that only depends on its length; no key is involved. Inside:
//!
//! ```text
//! u16 thread, u32 stitches, for each: f32 x, f32 y, flag, [2 more bytes after flag 4]
//! name, 4 bytes
//! u32 2, 1 byte, u32 1, 1 byte, the tag once more, u32 outlines      (missing in about a quarter of the objects)
//!       each outline: u32 nodes, for each: 2 bytes, point, [handle before, handle after]    bit 7 of the 2nd byte = no handles
//!       a closed outline ends where it starts, the others are open
//! u32 lines across, each: u16 outline, f32 how far along it (0-1), the same for the other end, 1 byte
//! u32 outline and f32 for the start, the same for the end
//! the settings, from 6e 02 00 00 on; right behind it f32 density; 56 bytes further: 2 = sewn as a fill
//! ```
//!
//! Points are in 0.1 mm, y down. This is what reading needs. `FORMAT.md` has the rest, `pack.rs` writes it.

use embroidery_intent::Point;

const TOO_SHORT: &str = "the file ends too early; is it complete?";
pub const SECTIONS: usize = 0xa0;
pub const THREADS: u8 = 0x02;
pub const COLUMN: u8 = 0x65;
pub const LINE: u8 = 0x67;
const OBJECTS: std::ops::RangeInclusive<u8> = 0x64..=0x6a;
pub const NEW_PATH: u8 = 4;
pub const NO_HANDLES: u8 = 0x80;
const SETTINGS: [u8; 4] = [0x6e, 2, 0, 0];
/// How far after the outlines the settings can start.
const SETTINGS_WITHIN: usize = 300;
const FILL_AT: usize = 56;
pub const LONGEST_NAME: u32 = 64;
/// 10 m; a number beyond it means that something else is stored here.
const FARTHEST: f32 = 1e5;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Thread {
    pub hex: String,
    pub code: String,
    pub name: String,
    pub brand: String,
}

/// A corner of an outline with its curve handles; without handles all three are the same point.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Node {
    pub at: Point,
    pub before: Point,
    pub after: Point,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Object {
    pub tag: u8,
    pub thread: usize,
    pub name: String,
    /// Every needle point, in mm.
    pub stitches: Vec<Point>,
    pub outlines: Vec<Vec<Node>>,
    /// The file says that both sides of this column start at the same end.
    pub paired: bool,
    /// The setting for how far apart the stitches are, in mm: in a satin on the same side.
    pub density: Option<f64>,
    /// `None` if the file doesn't say it where we can find it.
    pub fill: Option<bool>,
}

#[derive(Debug, PartialEq)]
pub struct Design {
    pub threads: Vec<Thread>,
    pub objects: Vec<Object>,
    /// Objects that can't be read.
    pub unreadable: u32,
}

#[derive(Clone)]
pub struct Data<'a>(pub &'a [u8]);

impl<'a> Data<'a> {
    pub fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let (part, rest) = self.0.split_at_checked(n)?;
        self.0 = rest;
        Some(part)
    }
    pub fn array<const N: usize>(&mut self) -> Option<[u8; N]> {
        self.take(N)?.try_into().ok()
    }
    pub fn byte(&mut self) -> Option<u8> {
        self.array().map(|[b]| b)
    }
    pub fn number(&mut self) -> Option<u32> {
        self.array().map(u32::from_le_bytes)
    }
    fn point(&mut self) -> Option<Point> {
        let p = [self.array()?, self.array()?].map(f32::from_le_bytes);
        p.iter().all(|v| v.abs() < FARTHEST).then(|| p.map(|v| f64::from(v) / 10.0))
    }
    pub fn text(&mut self) -> Option<String> {
        let n = usize::try_from(self.number()?).ok()?.checked_mul(2)?;
        let units: Vec<u16> = self.take(n)?.as_chunks().0.iter().map(|b| u16::from_le_bytes(*b)).collect();
        Some(String::from_utf16_lossy(&units).trim_matches(['\0', ' ']).to_string())
    }
}

/// Mixes the content of an object, or puts it back in order: doing it twice changes nothing.
pub fn mix(content: &[u8]) -> Vec<u8> {
    let mut n = content.len() as u32;
    let mut next = || {
        n = n.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        (n >> 16) as u8
    };
    content.iter().map(|b| b ^ next()).collect()
}

pub fn parse(data: &[u8]) -> Result<Design, String> {
    if !data.starts_with(b"HE") {
        return Err("this is not a Chroma design".into());
    }
    let mut rest = Data(data.get(SECTIONS..).ok_or(TOO_SHORT)?);
    let mut design = Design { threads: vec![], objects: vec![], unreadable: 0 };
    while !rest.0.is_empty() {
        let mut section = || {
            let (tag, size) = (rest.byte()?, rest.number()?);
            Some((tag, rest.take(size.try_into().ok()?)?))
        };
        let (tag, content) = section().ok_or(TOO_SHORT)?;
        if tag == THREADS {
            design.threads = threads(Data(content)).ok_or("the list of threads can't be read")?;
        } else if OBJECTS.contains(&tag) {
            match object(tag, &mix(content)) {
                Some(o) => design.objects.push(o),
                None => design.unreadable += 1,
            }
        }
    }
    if design.objects.is_empty() {
        let why = if design.unreadable > 0 { "none of the objects in this design can be read" } else { "there is nothing in this design" };
        return Err(why.into());
    }
    Ok(design)
}

fn threads(mut d: Data) -> Option<Vec<Thread>> {
    let count = d.number()?;
    let mut thread = || {
        let [r, g, b, _] = d.array()?;
        let (code, name, brand) = (d.text()?, d.text()?, d.text()?);
        d.take(4)?;
        Some(Thread { hex: format!("#{r:02x}{g:02x}{b:02x}"), code, name, brand })
    };
    (0..count).map(|_| thread()).collect()
}

fn object(tag: u8, content: &[u8]) -> Option<Object> {
    let mut d = Data(content);
    let thread = u16::from_le_bytes(d.array()?).into();
    let count = d.number()?;
    let mut stitches = vec![];
    for _ in 0..count {
        stitches.push(d.point()?);
        if d.byte()? == NEW_PATH {
            d.take(2)?;
        }
    }
    let (name, outlines) = outlines(tag, &mut d).unwrap_or_default();
    let (paired, density) = lines(d.clone()).unwrap_or_default();
    let fill = if outlines.is_empty() { None } else { is_fill(d.0) };
    Some(Object { tag, thread, name, stitches, outlines, paired, density, fill })
}

/// The name and the outlines; `d` then stands behind them.
fn outlines(tag: u8, d: &mut Data) -> Option<(String, Vec<Vec<Node>>)> {
    if d.clone().number()? > LONGEST_NAME {
        return None;
    }
    let name = d.text()?;
    d.take(4)?;
    let head = (d.number()?, d.byte()?, d.number()?, d.byte()?, d.byte()?);
    if (head.0, head.2, head.4) != (2, 1, tag) {
        return Some((name, vec![]));
    }
    let count = d.number()?.max(1);
    let mut all = vec![];
    for _ in 0..count {
        match outline(d) {
            Some(nodes) if !nodes.is_empty() => all.push(nodes),
            _ => break,
        }
    }
    Some((name, all))
}

fn outline(d: &mut Data) -> Option<Vec<Node>> {
    let count = d.number()?;
    let mut nodes = vec![];
    for _ in 0..count {
        let [_, kind] = d.array()?;
        let at = d.point()?;
        let (before, after) = if kind & NO_HANDLES == 0 { (d.point()?, d.point()?) } else { (at, at) };
        nodes.push(Node { at, before, after });
    }
    Some(nodes)
}

/// Whether the first line across a column goes from the start of one side to the start of the other, and the first setting.
fn lines(mut d: Data) -> Option<(bool, Option<f64>)> {
    let count = d.number()?;
    let mut paired = false;
    for i in 0..count {
        let mut place = || Some((u16::from_le_bytes(d.array()?), f32::from_le_bytes(d.array()?)));
        let line = (place()?, place()?);
        d.byte()?;
        paired |= i == 0 && line == ((0, 0.0), (1, 0.0));
    }
    d.take(16)?; // start and end
    let density = if d.array()? == SETTINGS { d.array().map(f32::from_le_bytes) } else { None };
    Some((paired, density.map(|v| f64::from(v) / 10.0).filter(|v| (0.1..=5.0).contains(v))))
}

fn is_fill(rest: &[u8]) -> Option<bool> {
    let near = &rest[..rest.len().min(SETTINGS_WITHIN + SETTINGS.len())];
    let start = near.windows(SETTINGS.len()).position(|w| w == SETTINGS)?;
    rest.get(start + FILL_AT).map(|kind| *kind == 2)
}
