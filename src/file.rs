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

use crate::lettering::{parts, LETTERING};
use crate::pack::at;
use embroidery_intent::Point;

const TOO_SHORT: &str = "the file ends too early; is it complete?";
pub const SECTIONS: usize = 0xa0;
pub const THREADS: u8 = 0x02;
pub const COLUMN: u8 = 0x65;
pub const LINE: u8 = 0x67;
/// The last byte of a line across that is a cut.
const CUT: u8 = 2;
const OBJECTS: std::ops::RangeInclusive<u8> = 0x64..=0x6a;
pub const NEW_PATH: u8 = 4;
pub const CUT_AFTER: u8 = 2;
pub const NO_HANDLES: u8 = 0x80;
const SETTINGS: [[u8; 4]; 2] = [622u32.to_le_bytes(), 460u32.to_le_bytes()];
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
    /// After which of them the thread is cut.
    pub cuts: Vec<usize>,
    pub outlines: Vec<Vec<Node>>,
    pub lines: Vec<Across>,
    pub settings: Settings,
    /// `None` if the file doesn't say it where we can find it.
    pub fill: Option<bool>,
    /// The line that the rows of a fill follow, in Chroma's wave. Empty in all others.
    pub guide: Vec<Node>,
    /// The parts of a lettering have the same number here.
    pub word: Option<u32>,
}

/// A line from one place on an outline to another: which outline, and how far along it (0 to 1).
#[derive(Debug, Clone, PartialEq)]
pub struct Across {
    pub ends: [(usize, f64); 2],
    /// It takes the shape apart. The others say how the stitches lie.
    pub is_cut: bool,
}

/// Lengths in mm. `None` for what isn't there or makes no sense.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Settings {
    /// In a satin from one stitch to the next on the same side, in a fill from one row to the next but one.
    pub density: Option<f64>,
    pub row_stitch: Option<f64>,
    /// As it is in the file: 2 and more are tenths of a millimeter on both sides, 1 is one side only.
    pub pull: u8,
    /// The rows of a fill end in a ragged line outside of the edge.
    pub ragged: bool,
    /// `None`: this object says nothing about it.
    pub underlay: Option<Under>,
    /// See `pack::at::AGAIN`.
    pub again: u8,
}

/// What is sewn below. Lengths in mm.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Under {
    /// See `pack::UNDER_...`.
    pub kind: u8,
    pub rows: Option<f64>,
    pub zigzag: Option<f64>,
    pub inset: Option<f64>,
    pub stitch: Option<f64>,
}

impl Object {
    /// The thread is cut at its end. One or two small stitches can come after the cut.
    pub fn is_cut(&self) -> bool {
        self.cuts.last().is_some_and(|c| c + 3 > self.stitches.len())
    }

    /// The file says that both sides of this column start at the same end.
    pub fn is_paired(&self) -> bool {
        self.lines.first().is_some_and(|l| l.ends == [(0, 0.0), (1, 0.0)])
    }
}

#[derive(Debug, PartialEq)]
pub struct Design {
    pub threads: Vec<Thread>,
    pub objects: Vec<Object>,
    /// Objects that can't be read.
    pub unreadable: u32,
    /// Letterings that were taken apart.
    pub words: u32,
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
    let mut design = Design { threads: vec![], objects: vec![], unreadable: 0, words: 0 };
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
                Some(o) => {
                    design.words += u32::from(o.len() > 1);
                    let word = (o.len() > 1).then_some(design.words);
                    design.objects.extend(o.into_iter().map(|o| Object { word, ..o }));
                }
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

/// A lettering that has to be traced: traced in one go, the way over a cut would be sewn.
fn between_cuts(o: Object) -> Vec<Object> {
    let ends = o.cuts.iter().map(|c| c + 1).filter(|e| *e < o.stitches.len()).chain([o.stitches.len()]);
    let mut from = 0;
    ends.map(|to| {
        let stitches = o.stitches[from..to].to_vec();
        let cuts = if o.cuts.contains(&(to - 1)) { vec![to - 1 - from] } else { vec![] };
        from = to;
        Object { stitches, cuts, ..o.clone() }
    })
    .collect()
}

/// One object, or the parts of a lettering.
fn object(tag: u8, content: &[u8]) -> Option<Vec<Object>> {
    let mut d = Data(content);
    let thread = u16::from_le_bytes(d.array()?).into();
    let count = d.number()?;
    let (mut stitches, mut cuts) = (vec![], vec![]);
    for _ in 0..count {
        stitches.push(d.point()?);
        match d.byte()? {
            NEW_PATH => drop(d.take(2)?),
            CUT_AFTER => cuts.push(stitches.len() - 1),
            _ => {}
        }
    }
    let behind = d.clone();
    let (name, outlines) = outlines(tag, &mut d).unwrap_or_default();
    if tag == LETTERING {
        let word = Object { tag, thread, name, stitches, cuts, outlines: vec![], lines: vec![], settings: Settings::default(), fill: is_fill(d.0), guide: vec![], word: None };
        let shapes = shapes_of(behind);
        let settings = shapes.clone().and_then(rest).and_then(|r| r.settings).unwrap_or_default();
        return Some(shapes.and_then(|d| parts(&word, d)).unwrap_or_else(|| between_cuts(Object { fill: None, settings, ..word })));
    }
    let fill = if outlines.is_empty() { None } else { is_fill(d.0) };
    let Rest { lines, settings, guide } = rest(d.clone()).filter(|_| !outlines.is_empty()).unwrap_or(Rest { lines: vec![], settings: None, guide: vec![] });
    Some(vec![Object { tag, thread, name, stitches, cuts, outlines, lines, settings: settings.unwrap_or_default(), fill, guide, word: None }])
}

/// Behind the outlines that the lettering itself has: none, or the curve that the text follows.
fn shapes_of(mut d: Data) -> Option<Data> {
    d.text()?;
    d.take(4 + 11)?;
    for _ in 0..d.number()? {
        outline(&mut d)?;
    }
    Some(d)
}

/// The name and the outlines; `d` then stands behind them.
fn outlines(tag: u8, d: &mut Data) -> Option<(String, Vec<Vec<Node>>)> {
    if d.clone().number()? > LONGEST_NAME {
        return None;
    }
    let name = d.text()?;
    d.take(4)?;
    // Files from version 21 have two more numbers of four bytes here; in version 19 one of them is a single byte.
    let mut old = d.clone();
    if (old.number()?, old.byte().is_some(), old.byte()?, old.byte()?) == (2, true, 1, tag) {
        *d = old;
    } else {
        let head = (d.number()?, d.byte()?, d.number()?, d.byte()?, d.byte()?);
        if (head.0, head.2, head.4) != (2, 1, tag) {
            return Some((name, vec![]));
        }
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

pub fn outline(d: &mut Data) -> Option<Vec<Node>> {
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

/// What stands behind the outlines.
pub struct Rest {
    pub lines: Vec<Across>,
    pub settings: Option<Settings>,
    /// How many nodes the line has that the rows of a fill follow.
    guide: Vec<Node>,
}

pub fn rest(mut d: Data) -> Option<Rest> {
    let count = d.number()?;
    let mut lines = vec![];
    for _ in 0..count {
        let mut place = || Some((usize::from(u16::from_le_bytes(d.array()?)), f64::from(f32::from_le_bytes(d.array()?))));
        lines.push(Across { ends: [place()?, place()?], is_cut: false });
        let kind = d.byte()?;
        lines.last_mut()?.is_cut = kind == CUT;
    }
    d.take(16)?; // start and end
    let size = d.array()?;
    if !SETTINGS.contains(&size) {
        return Some(Rest { lines, settings: None, guide: vec![] });
    }
    let settings = d.take(u32::from_le_bytes(size) as usize).map(Settings::new);
    let guide = guide(d).unwrap_or_default();
    Some(Rest { lines, settings, guide })
}

impl Settings {
    fn new(b: &[u8]) -> Settings {
        let length = |at: usize, most: f64| {
            let v = f64::from(f32::from_le_bytes([0, 1, 2, 3].map(|i| b[at + i]))) / 10.0;
            Some(v).filter(|v| (0.1..=most).contains(v))
        };
        let under = Under {
            kind: b[at::UNDERLAY],
            rows: length(at::UNDER_ROWS, 20.0).map(|v| v / 2.0),
            zigzag: length(at::UNDER_ZIGZAG, 20.0),
            inset: length(at::UNDER_INSET, 5.0),
            stitch: length(at::UNDER_STITCH, 12.0),
        };
        Settings { density: length(at::DENSITY, 5.0), row_stitch: length(at::ROW_STITCH, 12.0), pull: b[at::PULL], ragged: b[at::RAGGED] == 1, underlay: Some(under), again: b[at::AGAIN] }
    }
}

/// The line that the rows of a wave follow. It comes after two texts and the pattern.
fn guide(mut d: Data) -> Option<Vec<Node>> {
    for _ in 0..2 {
        d.take(4)?;
        d.text()?;
    }
    let numbers = usize::try_from(d.number()?).ok()?;
    d.take(numbers.checked_mul(4)?)?;
    d.text()?;
    d.take(4)?;
    outline(&mut d).filter(|nodes| nodes.len() > 1)
}

fn is_fill(rest: &[u8]) -> Option<bool> {
    let near = &rest[..rest.len().min(SETTINGS_WITHIN + 4)];
    let start = near.windows(4).position(|w| SETTINGS.iter().any(|s| s == w))?;
    rest.get(start + FILL_AT).map(|kind| *kind == 2)
}
