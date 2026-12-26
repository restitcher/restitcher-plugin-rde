//! The other way around: every byte of a `.rde` file from version 21. `FORMAT.md` says what is behind the numbers, and how sure that is.

use crate::file::{mix, Thread, COLUMN, LINE, NEW_PATH, NO_HANDLES, SECTIONS, THREADS};
use embroidery_intent::Point;

/// Stitches without a shape.
pub const LOOSE: u8 = 0x64;
pub const AREA: u8 = 0x66;
/// The thread is cut after this stitch.
pub const CUT_AFTER: u8 = 2;
const VERSION: u16 = 21;
const PICTURE: u8 = 0x01;
/// The picture is this many pixels wide and high.
const SIDE: usize = 90;
pub const SETTINGS: usize = 622;

/// A point on an outline: is it a corner, and its curve handles. In 0.1 mm, like everything here.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Node {
    pub corner: bool,
    pub at: [f32; 2],
    pub handles: Option<[[f32; 2]; 2]>,
}

/// A place on an outline: which one, and how far along it as a share of its length.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Place(pub u16, pub f32);

#[derive(Debug, Clone, PartialEq)]
pub struct Shape {
    pub outlines: Vec<Vec<Node>>,
    /// The directions of the stitches in a column, the one angle of an area. The last number is 1, seldom 2.
    pub lines: Vec<(Place, Place, u8)>,
    pub start: Place,
    pub end: Place,
    pub settings: Settings,
    /// How the needle points of neighboring rows lie: its name and its numbers.
    pub pattern: (String, Vec<f32>),
    /// The line that the rows of an area follow, or empty.
    pub guide: Vec<Node>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    pub tag: u8,
    pub thread: u16,
    pub stitches: Vec<([f32; 2], u8)>,
    pub name: String,
    /// 0 in three of four objects; what it is for isn't known.
    pub number: u32,
    pub shape: Option<Shape>,
}

#[derive(Clone, PartialEq)]
pub struct Settings(pub [u8; SETTINGS]);

impl std::fmt::Debug for Settings {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.debug_list().entries(self.0.iter().enumerate().filter(|b| *b.1 != 0)).finish()
    }
}

/// Lengths in 0.1 mm, unless it says otherwise.
pub mod at {
    /// Satins: from one stitch to the next on the same side. Fills: from one row to the next but one.
    pub const DENSITY: usize = 0;
    pub const LINE_STITCH: usize = 4;
    pub const ROW_STITCH: usize = 9;
    /// 1: the thread is secured there.
    pub const LOCK_START: usize = 18;
    pub const LOCK_END: usize = 19;
    /// How the rows of a fill run: `WAVE` along its guide line, 5 in nearly all others. Without it Chroma sews straight rows as soon as it
    /// makes the stitches itself, guide line or not.
    pub const ROWS: usize = 17;
    /// `CUT`: the thread is cut after this object. 0: it isn't.
    pub const AFTER: usize = 67;
    /// See `UNDER_...`.
    pub const UNDERLAY: usize = 25;
    /// How a line is sewn, in files of version 19: `TWICE`, `TRIPLE` or once. Later the outline itself goes there and back.
    pub const AGAIN: usize = 85;
    /// Half of the distance between the rows of an underlay.
    pub const UNDER_ROWS: usize = 26;
    /// From one stitch to the next on the same side, in tenths of a millimeter.
    pub const UNDER_ZIGZAG: usize = 30;
    pub const UNDER_INSET: usize = 38;
    pub const UNDER_STITCH: usize = 42;
    /// Pull compensation: 2 to 5 are tenths of a millimeter on both sides; 1 is 0.4 mm on one of them.
    pub const PULL: usize = 106;
    /// 1: the rows of a fill end 0.3 to 1.0 mm farther out, some more and some less.
    pub const RAGGED: usize = 110;
    /// 1: every other stitch is shorter inside of tight curves.
    pub const SHORT: usize = 47;
}
pub const WAVE: u8 = 13;
pub const CUT: u8 = 2;
pub const UNDER_NONE: u8 = 0;
/// A center line, and back in a zigzag inside of the edges.
pub const UNDER_CENTER_ZIGZAG: u8 = 2;
/// A zigzag up to the edges.
pub const UNDER_ZIGZAG: u8 = 4;
/// Rows across the ones on top.
pub const UNDER_ROWS: u8 = 8;
/// There and back.
pub const TWICE: u8 = 5;
/// Every stitch three times.
pub const TRIPLE: u8 = 6;
/// These are added to each other and to the ones above: a line along the edges, rows far from each other, and a center line.
pub const UNDER_EDGE: u8 = 1;
pub const UNDER_WIDE_ROWS: u8 = 16;
pub const UNDER_CENTER: u8 = 64;

/// What the settings are that no document knows about: the values that new objects have in most of the sample files.
const USUAL: [(usize, f32); 45] = [
    (4, 20.0), (9, 35.0), (13, 4.0), (26, 20.0), (30, 25.0), (34, 7.0), (38, 6.0), (42, 30.0), (48, 2.0), (54, 80.0), (58, 80.0), (62, 2.0),
    (70, 20.0), (81, QUARTER), (86, 35.0), (90, 4.0), (94, 35.0), (98, 4.0), (113, 70.0), (127, 25.0), (138, 20.0), (146, 40.0), (150, 16.0),
    (161, THIRD), (165, 25.0), (175, QUARTER), (185, 20.0), (190, 70.0), (339, 42.0), (349, 10.0), (353, 40.0), (357, 15.0), (361, 40.0),
    (368, 30.0), (372, 30.0), (398, 1.5), (417, 1.0), (449, 15.0), (466, 70.0), (566, 10.0), (584, 100.0), (602, 10.0), (610, 80.0),
    (614, 80.0), (0, 4.0),
];
/// Angles in radians.
const QUARTER: f32 = std::f32::consts::FRAC_PI_4;
const THIRD: f32 = 2.0 * std::f32::consts::FRAC_PI_3;
const USUAL_BYTES: [(usize, u8); 53] = [
    (17, 5), (21, 100), (23, 80), (47, 1), (53, 40), (79, 50), (108, 1), (123, 0x7d), (124, 0x9e), (125, 0xc0), (131, 20), (137, 1),
    (143, 1), (158, 2), (159, 80), (179, 1), (184, 30), (194, 1), (199, 50), (201, 1), (202, 1), (329, 1), (330, 1), (335, 0xff),
    (336, 0xa3), (337, 0xb1), (390, 100), (392, 100), (403, 70), (405, 150), (408, 1), (415, 100), (421, 1), (425, 100), (443, 100),
    (445, 1), (453, 20), (455, 100), (459, 4), (461, 100), (476, 0x7d), (477, 0x9e), (478, 0xc0), (480, 1), (490, 100), (502, 0x90),
    (503, 1), (507, 0xff), (509, 100), (513, 20), (515, 22), (518, 1), (520, 1),
];
const USUAL_LAST: [(usize, u8); 5] = [(539, 1), (541, 1), (563, 1), (564, 50), (619, 3)];

impl Settings {
    /// `fill`: sewn in rows.
    pub fn new(fill: bool) -> Settings {
        let mut s = Settings([0; SETTINGS]);
        USUAL.iter().for_each(|(at, v)| s.set(*at, *v));
        USUAL_BYTES.iter().chain(&USUAL_LAST).for_each(|(at, v)| s.0[*at] = *v);
        for (at, satin, rows) in [(52, 0, 2), (145, 5, 0), (181, 1, 0)] {
            s.0[at] = if fill { rows } else { satin };
        }
        s
    }
    pub fn set(&mut self, at: usize, v: f32) {
        self.0[at..at + 4].copy_from_slice(&v.to_le_bytes());
    }
    #[cfg(test)]
    pub fn get(&self, at: usize) -> f32 {
        f32::from_le_bytes([0, 1, 2, 3].map(|i| self.0[at + i]))
    }
}

fn text(s: &str) -> Vec<u8> {
    let units: Vec<u16> = s.encode_utf16().collect();
    let mut b = (units.len() as u32).to_le_bytes().to_vec();
    b.extend(units.iter().flat_map(|u| u.to_le_bytes()));
    b
}

fn point(b: &mut Vec<u8>, p: [f32; 2]) {
    p.iter().for_each(|v| b.extend(v.to_le_bytes()));
}

fn count(b: &mut Vec<u8>, n: usize) {
    b.extend((n as u32).to_le_bytes());
}

fn section(b: &mut Vec<u8>, tag: u8, content: &[u8]) {
    b.push(tag);
    count(b, content.len());
    b.extend(content);
}

impl Item {
    /// The content, before it is mixed.
    pub fn bytes(&self) -> Vec<u8> {
        let mut b = self.thread.to_le_bytes().to_vec();
        count(&mut b, self.stitches.len());
        for (p, flag) in &self.stitches {
            point(&mut b, *p);
            b.push(*flag);
            if *flag == NEW_PATH {
                b.extend([0; 2]);
            }
        }
        b.extend(text(&self.name));
        b.extend(self.number.to_le_bytes());
        b.extend([2, 0, 0, 0, 0, 1, 0, 0, 0, 0]);
        if let Some(shape) = &self.shape {
            b.push(self.tag);
            shape.add(&mut b);
        }
        b
    }
}

fn nodes(b: &mut Vec<u8>, line: &[Node]) {
    count(b, line.len());
    for n in line {
        b.extend([u8::from(n.corner), if n.handles.is_some() { 0 } else { NO_HANDLES }]);
        point(b, n.at);
        n.handles.iter().flatten().for_each(|h| point(b, *h));
    }
}

impl Shape {
    fn add(&self, b: &mut Vec<u8>) {
        count(b, self.outlines.len());
        self.outlines.iter().for_each(|o| nodes(b, o));
        count(b, self.lines.len());
        for (from, to, kind) in &self.lines {
            for p in [from, to] {
                b.extend(p.0.to_le_bytes());
                b.extend(p.1.to_le_bytes());
            }
            b.push(*kind);
        }
        for p in [self.start, self.end] {
            count(b, p.0.into());
            b.extend(p.1.to_le_bytes());
        }
        count(b, SETTINGS);
        b.extend(self.settings.0);
        // Three pieces of text say 100 (percent?) in every sample; between them zeros and the pattern.
        let hundred = text("100");
        b.extend([&[0; 4][..], &hundred, &[0; 4], &hundred].concat());
        count(b, self.pattern.1.len());
        self.pattern.1.iter().for_each(|v| b.extend(v.to_le_bytes()));
        b.extend([&text(&self.pattern.0)[..], &[0; 4]].concat());
        nodes(b, &self.guide);
        b.extend([&[0; 4][..], &hundred, &[0; 8], &hundred, &[0; 4]].concat());
    }
}

/// Sections with nothing of the design in them, the same in all samples or in most: tag, length, and the numbers that aren't 0.
type Fixed = (u8, usize, &'static [(usize, u32)]);
const BEFORE: [Fixed; 10] = [
    (0x03, 4, &[]),
    (0x05, 36, &[(24, 0x3ff0_0000)]),
    (0x06, 4, &[]),
    (0x07, 4, &[]),
    (0x08, 8, &[]),
    (0x09, 254, &[
        (0, 0x23b8_0009), (6, 0x23b8), (10, 0x5f4), (14, 0x5f4), (18, 254), (22, 254), (26, 3), (50, 0x80_8080), (58, 80), (62, 5), (74, 1),
        (78, 1), (94, 1), (98, 1), (114, 1), (118, 1), (134, 1), (138, 1), (154, 1), (158, 1), (246, 1), (250, 1),
    ]),
    // the corners of the hoop?
    (0x0a, 20, &[(0, 1), (4, -1270i32 as u32), (8, -1270i32 as u32), (12, 1270), (16, 1270)]),
    (0x0b, 4, &[]),
    (0x0c, 4, &[]),
    (0x04, 4, &[]),
];
const AFTER: [Fixed; 5] = [
    (0x0d, 214, &[
        (0, 32), (6, 50), (34, 1), (42, 1), (46, 1), (50, 1), (54, 7), (58, 1), (62, 1), (66, 1), (78, 1), (82, 1), (110, 4), (122, 1),
        (126, 2), (130, 1),
    ]),
    (0x0e, 9, &[(0, 1)]),
    (0x0f, 4, &[]),
    (0x10, 36, &[(0, 0xffff_0002), (4, 0xff), (10, 0x3ff0_0000), (18, 0x4058_0000)]),
    (0x11, 18, &[]),
];

pub fn file(threads: &[Thread], items: &[Item]) -> Vec<u8> {
    let all = || items.iter().flat_map(|i| &i.stitches).map(|s| s.0);
    let (low, high) = all().fold(([f32::MAX; 2], [f32::MIN; 2]), |(l, h), p| ([0, 1].map(|k| l[k].min(p[k])), [0, 1].map(|k| h[k].max(p[k]))));
    let used: std::collections::BTreeSet<u16> = items.iter().map(|i| i.thread).collect();
    let mut b = b"HE".to_vec();
    b.extend(VERSION.to_le_bytes());
    count(&mut b, all().count());
    count(&mut b, used.len());
    for k in [0, 1] {
        count(&mut b, (high[k].round() - low[k].round()).max(0.0) as usize);
    }
    b.resize(SECTIONS, 0);
    b[0x3a] = 1;
    section(&mut b, PICTURE, &picture(threads, items, low, high));
    let mut list = vec![];
    count(&mut list, threads.len());
    for t in threads {
        list.extend([1, 3, 5].map(|i| t.hex.get(i..i + 2).and_then(|h| u8::from_str_radix(h, 16).ok()).unwrap_or(0)));
        list.push(0);
        [&t.code, &t.name, &t.brand].iter().for_each(|s| list.extend(text(s)));
        list.extend([0, 0x28, 0, 0]);
    }
    section(&mut b, THREADS, &list);
    for (tag, size, numbers) in BEFORE.iter().chain(&AFTER) {
        let mut content = vec![0; *size];
        for (at, v) in *numbers {
            content[*at..at + 4].copy_from_slice(&v.to_le_bytes());
        }
        section(&mut b, *tag, &content);
    }
    for i in items {
        section(&mut b, i.tag, &mix(&i.bytes()));
    }
    b
}

/// A small picture of the stitches: a Windows bitmap with 24 bits per pixel, from the lowest line up.
fn picture(threads: &[Thread], items: &[Item], low: [f32; 2], high: [f32; 2]) -> Vec<u8> {
    const LINE: usize = (SIDE * 3).next_multiple_of(4);
    const HEAD: usize = 54;
    const DOTS_PER_METER: u32 = 3700;
    let mut b = b"BM".to_vec();
    for n in [HEAD + LINE * SIDE, 0, HEAD, 40, SIDE, SIDE] {
        count(&mut b, n);
    }
    b.extend([1, 0, 24, 0]);
    for n in [0, (LINE * SIDE) as u32, DOTS_PER_METER, DOTS_PER_METER, 0, 0] {
        b.extend(n.to_le_bytes());
    }
    b.resize(HEAD + LINE * SIDE, 0xff);
    let room = SIDE as f32 - 5.0;
    let scale = room / (high[0] - low[0]).max(high[1] - low[1]).max(1.0);
    let middle = [0, 1].map(|k| (low[k] + high[k]) / 2.0);
    for i in items {
        let color = threads.get(usize::from(i.thread)).map_or("#000000", |t| t.hex.as_str());
        let bgr = [5, 3, 1].map(|k| color.get(k..k + 2).and_then(|h| u8::from_str_radix(h, 16).ok()).unwrap_or(0));
        for w in i.stitches.windows(2).filter(|w| w[0].1 != CUT_AFTER) {
            let [p, q] = [w[0].0, w[1].0].map(|p| [0, 1].map(|k| (p[k] - middle[k]) * scale + SIDE as f32 / 2.0));
            let steps = (p[0] - q[0]).abs().max((p[1] - q[1]).abs()).ceil().clamp(1.0, 200.0);
            for s in 0..=steps as usize {
                let t = s as f32 / steps;
                let [x, y] = [0, 1].map(|k| ((p[k] + (q[k] - p[k]) * t) as usize).min(SIDE - 1));
                let at = HEAD + (SIDE - 1 - y) * LINE + 3 * x;
                b[at..at + 3].copy_from_slice(&bgr);
            }
        }
    }
    b
}

/// In 0.1 mm.
pub fn tenths(p: Point) -> [f32; 2] {
    p.map(|v| (v * 10.0) as f32)
}

/// An item from its content, only if nothing in it is left over or unexpected. For checks: `file.rs` reads files.
#[cfg(test)]
pub fn unpack(tag: u8, content: &[u8]) -> Option<Item> {
    use crate::file::Data;
    let mut d = Data(content);
    let raw = |d: &mut Data| Some([f32::from_le_bytes(d.array()?), f32::from_le_bytes(d.array()?)]);
    let thread = u16::from_le_bytes(d.array()?);
    let mut stitches = vec![];
    for _ in 0..d.number()? {
        let s = (raw(&mut d)?, d.byte()?);
        if s.1 == NEW_PATH && d.array()? != [0; 2] {
            return None;
        }
        stitches.push(s);
    }
    let name = d.text()?;
    let number = d.number()?;
    (d.array()? == [2, 0, 0, 0, 0, 1, 0, 0, 0, 0]).then_some(())?;
    let mut item = Item { tag, thread, stitches, name, number, shape: None };
    if d.0.is_empty() {
        return Some(item);
    }
    (d.byte()? == tag).then_some(())?;
    let mut outlines = vec![];
    let line = |d: &mut Data| {
        let mut nodes = vec![];
        for _ in 0..d.number()? {
            let [corner, kind] = d.array()?;
            let at = raw(d)?;
            nodes.push(Node { corner: corner == 1, at, handles: if kind == 0 { Some([raw(d)?, raw(d)?]) } else { None } });
        }
        Some(nodes)
    };
    for _ in 0..d.number()? {
        outlines.push(line(&mut d)?);
    }
    let mut lines = vec![];
    for _ in 0..d.number()? {
        let mut place = || Some(Place(u16::from_le_bytes(d.array()?), f32::from_le_bytes(d.array()?)));
        lines.push((place()?, place()?, d.byte()?));
    }
    let mut place = || Some(Place(d.number()?.try_into().ok()?, f32::from_le_bytes(d.array()?)));
    let (start, end) = (place()?, place()?);
    (d.number()? as usize == SETTINGS).then_some(())?;
    let settings = Settings(d.array()?);
    d.take(4 + 10 + 4 + 10)?;
    let mut values = vec![];
    for _ in 0..d.number()? {
        values.push(f32::from_le_bytes(d.array()?));
    }
    let pattern = (d.text()?, values);
    d.take(4)?;
    let guide = line(&mut d)?;
    item.shape = Some(Shape { outlines, lines, start, end, settings, pattern, guide });
    Some(item)
}

const _: () = assert!(COLUMN == 0x65 && AREA == 0x66 && LINE == 0x67);
