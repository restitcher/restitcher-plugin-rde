//! Lettering: a list of letters, every one with its parts. A part is stored like an object of its own, only without stitches: those are in one long
//! list for all letters together. Behind the letters are their characters, how far each was moved by hand, the font, and one matrix for all of them.

use crate::file::{outline, rest, Across, Data, Node, Object, Settings, LINE};
use crate::shape::{distance, drawn, to_path, Shape};
use embroidery_intent::Point;

pub const LETTERING: u8 = 0x68;
/// Bytes per character behind the letters, and where in them it says how far it was moved by hand.
const CHARACTER: usize = 119;
const MOVED: usize = 39;
/// A part this far away from its stitches, in mm, is as wrong as one that is farther away.
const FAR: f64 = 3.0;
/// The shapes and the stitches have the same size, within this many mm.
const SAME_SIZE: f64 = 1.5;
/// In the right place, the needle points are this close to their part on average. The rows of a satin can go 0.4 mm beyond the edge.
const CLOSE: f64 = 0.35;
/// Fewer needle points are not a satin.
const FEWEST: usize = 4;

struct Part {
    tag: u8,
    letter: usize,
    outlines: Vec<Vec<Node>>,
    lines: Vec<Across>,
}

/// The parts as objects with their stitches, in the order they are sewn. `None` if the shapes are not where the stitches are, as in a text on a
/// curve: the place of each letter on it is not in the file, or not found yet.
pub fn parts(word: &Object, mut d: Data) -> Option<Vec<Object>> {
    let settings = settings(&mut d)?;
    let (mut parts, letters) = (vec![], d.number()? as usize);
    for letter in 0..letters {
        for _ in 0..d.number()? {
            d.take(14)?;
            let (_, [_, _, _, _, _, tag]) = (d.take(5)?, d.array()?);
            let count = d.number()?;
            let outlines = (0..count).map(|_| outline(&mut d)).collect::<Option<Vec<_>>>()?;
            let lines = rest(d.clone())?.lines;
            settings_and_lines(&mut d)?;
            parts.push(Part { tag, letter, outlines, lines });
        }
    }
    let names = place(&mut parts, letters, d)?;
    if !same_size(&parts, &word.stitches) {
        return None;
    }
    let ends = shared(&parts, &word.stitches)?;
    let mut from = 0;
    let mut all = vec![];
    for (p, to) in parts.into_iter().zip(ends) {
        let stitches = word.stitches[from..to].to_vec();
        from = to;
        if p.tag != LINE && stitches.len() < FEWEST {
            return None; // it would get lost
        }
        let name = names[p.letter].to_string();
        all.push(Object { tag: p.tag, name, stitches, outlines: p.outlines, lines: p.lines, settings: settings.clone(), ..word.clone() });
    }
    Some(all)
}

/// Those of the lettering count for all its letters.
fn settings(d: &mut Data) -> Option<Settings> {
    let settings = rest(d.clone())?.settings;
    settings_and_lines(d)?;
    settings
}

/// Goes past everything that stands behind the outlines of an object.
fn settings_and_lines(d: &mut Data) -> Option<()> {
    let lines = usize::try_from(d.number()?).ok()?;
    d.take(lines.checked_mul(13)?)?;
    d.take(16)?;
    let size = usize::try_from(d.number()?).ok()?;
    d.take(size)?;
    for _ in 0..2 {
        d.take(4)?;
        d.text()?;
    }
    let numbers = usize::try_from(d.number()?).ok()?;
    d.take(numbers.checked_mul(4)?)?;
    d.text()?;
    d.take(4)?;
    outline(d)?;
    d.take(4)?;
    d.text()?;
    d.take(8)?;
    d.text()?;
    d.take(4)?;
    Some(())
}

/// Puts the parts where the lettering is. Gives the characters.
fn place(parts: &mut [Part], letters: usize, mut d: Data) -> Option<Vec<char>> {
    let count = d.number()?;
    let mut characters = vec![];
    for _ in 0..count {
        let b = d.take(CHARACTER)?;
        let moved = [0, 8].map(|i| f64::from_le_bytes(std::array::from_fn(|k| b[MOVED + i + k])));
        let c = char::from_u32(u16::from_le_bytes([b[0], b[1]]).into())?;
        if c > ' ' {
            characters.push((c, moved));
        }
    }
    d.text()?;
    d.take(6 + 16)?;
    let mut matrix = [0.0; 16];
    for v in &mut matrix {
        *v = f64::from_le_bytes(d.array()?);
    }
    let [a, b, _, _, c, e, ..] = matrix;
    if characters.len() != letters || !matrix.iter().chain(characters.iter().flat_map(|c| &c.1)).all(|v| v.abs() < 1e6) {
        return None;
    }
    for p in parts {
        let by = characters[p.letter].1;
        // The numbers of the matrix are for tenths of a millimeter.
        let put = |q: Point| {
            let [x, y] = [q[0] + by[0] / 10.0, q[1] + by[1] / 10.0];
            [x * a + y * c + matrix[12] / 10.0, x * b + y * e + matrix[13] / 10.0]
        };
        p.outlines.iter_mut().flatten().for_each(|n| *n = Node { at: put(n.at), before: put(n.before), after: put(n.after) });
    }
    Some(characters.into_iter().map(|c| c.0).collect())
}

fn around<'a>(points: impl Iterator<Item = &'a Point>) -> [f64; 4] {
    points.fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, p| [b[0].min(p[0]), b[1].min(p[1]), b[2].max(p[0]), b[3].max(p[1])])
}

fn same_size(parts: &[Part], stitches: &[Point]) -> bool {
    let drawn: Vec<Point> = parts.iter().flat_map(|p| &p.outlines).flat_map(|o| drawn(o)).collect();
    around(drawn.iter()).iter().zip(around(stitches.iter())).all(|(a, b)| (a - b).abs() < SAME_SIZE)
}

/// Where in the list of stitches each part ends: they are sewn one after the other, and every needle point is as close to its part as possible.
fn shared(parts: &[Part], stitches: &[Point]) -> Option<Vec<usize>> {
    struct Region {
        shapes: Vec<Shape>,
        lines: Vec<Vec<Point>>,
        around: [f64; 4],
        is_line: bool,
    }
    let regions: Vec<Region> = parts
        .iter()
        .map(|p| {
            let lines: Vec<_> = p.outlines.iter().map(|o| drawn(o)).collect();
            Region { shapes: p.outlines.iter().cloned().map(Shape::new).collect(), around: around(lines.iter().flatten()), lines, is_line: p.tag == LINE }
        })
        .collect();
    let off = |r: &Region, p: Point| {
        let out = [r.around[0] - p[0], p[0] - r.around[2], r.around[1] - p[1], p[1] - r.around[3]];
        if out.iter().any(|v| *v >= FAR) || r.lines.is_empty() {
            return FAR;
        }
        if !r.is_line && r.shapes.iter().filter(|s| s.contains(p)).count() % 2 == 1 {
            return 0.0;
        }
        r.lines.iter().map(|l| if l.len() < 2 { l.first().map_or(FAR, |q| distance(*q, p)) } else { to_path(p, l) }).fold(FAR, f64::min)
    };
    // best[k]: the first needle points are shared among the parts up to k, and the last one is on k.
    let mut best = vec![0.0; parts.len()];
    let mut came = vec![0u16; parts.len() * stitches.len()];
    if parts.is_empty() || parts.len() > usize::from(u16::MAX) || stitches.is_empty() {
        return None;
    }
    for (i, p) in stitches.iter().enumerate() {
        let (mut least, mut at) = (f64::MAX, 0);
        for (k, r) in regions.iter().enumerate() {
            if best[k] < least {
                (least, at) = (best[k], k);
            }
            best[k] = least + off(r, *p);
            came[i * parts.len() + k] = at as u16;
        }
    }
    let mut k = (0..parts.len()).min_by(|a, b| best[*a].total_cmp(&best[*b]))?;
    if best[k] / stitches.len() as f64 > CLOSE {
        return None;
    }
    let mut ends = vec![stitches.len(); parts.len()];
    for i in (1..stitches.len()).rev() {
        let before = usize::from(came[i * parts.len() + k]);
        ends[before..k].fill(i);
        k = before;
    }
    ends[..k].fill(0);
    Some(ends)
}
