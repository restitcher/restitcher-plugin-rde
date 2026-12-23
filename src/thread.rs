//! What the stitches say: how much thread, which way, how dense. Everything in mm.

use crate::file::Node;
use crate::shape::{distance, length, share, Shape};
use embroidery_intent::Point;
use std::collections::HashSet;
use std::f64::consts::PI;

/// Longer than this isn't sewn.
const JUMP: f64 = 15.0;
/// Shorter than this says nothing about a direction.
const TINY: f64 = 0.03;
/// In a satin the needle turns back at every stitch, by more than this.
const TURN: f64 = 140.0 / 180.0 * PI;
const FEWEST_TURNS: usize = 6;

pub fn used(stitches: &[Point]) -> f64 {
    stitches.windows(2).map(|w| distance(w[0], w[1])).filter(|d| *d < JUMP).sum()
}

/// The direction most stitches have (0 to 180, counterclockwise as seen), and how clear that is: 0 all ways, 1 all parallel.
pub fn direction(stitches: &[Point]) -> (f64, f64) {
    let (mut x, mut y, mut n) = (0.0, 0.0, 0);
    for w in stitches.windows(2) {
        let d = distance(w[0], w[1]);
        if d > TINY && d < JUMP {
            let double = 2.0 * (w[0][1] - w[1][1]).atan2(w[1][0] - w[0][0]); // y points down
            x += double.cos();
            y += double.sin();
            n += 1;
        }
    }
    if n < 8 {
        return (0.0, 0.0);
    }
    ((y.atan2(x) / 2.0).to_degrees().rem_euclid(180.0), x.hypot(y) / f64::from(n))
}

/// The stitch length of a fill. Its rows are the long stitches, so: longer than nine out of ten.
pub fn row_stitch(stitches: &[Point]) -> Option<f64> {
    let mut all: Vec<f64> = stitches.windows(2).map(|w| distance(w[0], w[1])).filter(|d| (1.5..=7.0).contains(d)).collect();
    all.sort_by(f64::total_cmp);
    (all.len() >= 20).then(|| all[(0.9 * (all.len() - 1) as f64) as usize])
}

/// The usual stitch of a line.
pub fn line_stitch(stitches: &[Point]) -> f64 {
    middle(stitches.windows(2).map(|w| distance(w[0], w[1])).filter(|d| *d > TINY && *d < JUMP).chain([0.3]).collect()).clamp(0.3, 7.0)
}

/// Thread per mm² in `inside`, without what lies in `except`.
pub fn density(inside: &Shape, except: Option<&Shape>, area: f64, stitches: &[Point]) -> f64 {
    let step = (stitches.len() / 3000).max(1);
    let some: Vec<Point> = stitches.iter().step_by(step).copied().collect();
    let sewn = some.windows(2).filter(|w| {
        let middle = [0, 1].map(|i| (w[0][i] + w[1][i]) / 2.0);
        distance(w[0], w[1]) <= JUMP * step as f64 && inside.contains(middle) && !except.is_some_and(|e| e.contains(middle))
    });
    sewn.map(|w| distance(w[0], w[1])).sum::<f64>() * step as f64 / area
}

/// The two sides of a satin, read from its stitches: every other needle point is on the same side.
pub struct Column {
    pub sides: [Vec<Point>; 2],
    /// How many stitches it was read from.
    pub stitches: usize,
    /// Which one of the object's needle points is its first.
    pub from: usize,
}

pub fn columns(stitches: &[Point]) -> Vec<Column> {
    let turns: Vec<bool> = stitches
        .windows(3)
        .map(|w| {
            let [a, b] = [0, 1].map(|i| [w[i + 1][0] - w[i][0], w[i + 1][1] - w[i][1]]);
            let sewn = [a, b].iter().all(|v| (TINY..JUMP).contains(&v[0].hypot(v[1])));
            sewn && (a[0] * b[1] - a[1] * b[0]).atan2(a[0] * b[0] + a[1] * b[1]).abs() > TURN
        })
        .collect();
    let mut out = vec![];
    let mut at = 0;
    for run in turns.chunk_by(|a, b| a == b) {
        if run[0] && run.len() >= FEWEST_TURNS {
            for (from, part) in layers(&stitches[at..at + run.len() + 2]) {
                let side = |k: usize| part.iter().skip(k).step_by(2).take(part.len() / 2).copied().collect();
                out.push(Column { sides: [side(0), side(1)], stitches: part.len(), from: at + from });
            }
        }
        at += run.len();
    }
    out
}

/// Often the machine goes there with a wide zigzag as underlay and comes back with the satin, without a break. Those are two columns.
fn layers(zigzag: &[Point]) -> Vec<(usize, &[Point])> {
    const WIDER: f64 = 2.2;
    // both sides together: in a fan one side has wide steps and the other hardly any
    let steps: Vec<f64> = zigzag.windows(4).map(|w| distance(w[0], w[2]).max(distance(w[1], w[3]))).collect();
    let mut sorted = steps.clone();
    sorted.sort_by(f64::total_cmp);
    let (usual, wide) = (sorted[sorted.len() / 2], sorted[sorted.len() * 19 / 20]);
    if steps.len() < 4 * FEWEST_TURNS || wide < 1.2 || wide < WIDER * usual {
        return vec![(0, zigzag)];
    }
    // a few in a row have to agree
    let is_wide = |i: usize| middle(steps[i.saturating_sub(3)..(i + 4).min(steps.len())].to_vec()) > (usual * wide).sqrt();
    let mut cuts = vec![0];
    for i in 1..steps.len() {
        if is_wide(i) != is_wide(i - 1) && i - cuts[cuts.len() - 1] >= FEWEST_TURNS && steps.len() - i >= FEWEST_TURNS {
            cuts.push(i);
        }
    }
    let ends = cuts.iter().skip(1).copied().chain([zigzag.len()]);
    cuts.iter().zip(ends).map(|(&a, b)| (a, &zigzag[a..b])).collect()
}

impl Column {
    /// The ground it covers.
    pub fn ribbon(&self) -> Shape {
        let corner = |p: &Point| Node { at: *p, before: *p, after: *p };
        Shape::new(self.sides[0].iter().chain(self.sides[1].iter().rev()).map(corner).collect())
    }

    /// Lies most of it under denser ones? Then it is their underlay.
    pub fn is_under(&self, others: &[&Column]) -> bool {
        const DENSER: f64 = 1.8;
        let own = middle(self.steps().chain([0.0]).collect());
        let above: Vec<Shape> = others.iter().filter(|o| o.spacing().is_some_and(|s| s * DENSER < own)).map(|o| o.ribbon()).collect();
        let middles: Vec<Point> = self.sides[0].iter().zip(&self.sides[1]).map(|(a, b)| [0, 1].map(|i| (a[i] + b[i]) / 2.0)).collect();
        !above.is_empty() && share(&middles, middles.len(), |p| above.iter().any(|a| a.contains(p))) > 0.6
    }
    /// Too narrow or too short to be more than a wobble in a line.
    pub fn is_real(&self) -> bool {
        let [a, b] = &self.sides;
        middle(a.iter().zip(b).map(|(p, q)| distance(*p, *q)).collect()) >= 0.16 && self.sides.iter().all(|s| length(s) >= 0.53)
    }

    fn steps(&self) -> impl Iterator<Item = f64> + '_ {
        self.sides[0].windows(2).map(|w| distance(w[0], w[1])).filter(|d| *d > TINY && *d < 6.0)
    }

    /// From one stitch to the next on the same side.
    pub fn spacing(&self) -> Option<f64> {
        // Every other row can be shorter so that a bend doesn't get too dense, so not from row to row but over a few.
        const ROWS: usize = 4;
        // Rows are closer together inside a bend. Other programs keep their distance on the outside.
        let step = |s: &[Point]| distance(s[0], s[s.len() - 1]) / (s.len() - 1) as f64;
        let rows = ROWS.min(self.sides[0].len() - 1);
        let [a, b] = self.sides.each_ref().map(|s| s.windows(rows + 1).map(step));
        let steps: Vec<f64> = a.zip(b).map(|(a, b)| a.max(b)).collect();
        (self.sides[0].len() > 4).then(|| steps.iter().sum::<f64>() / steps.len() as f64)
    }
}

fn middle(mut all: Vec<f64>) -> f64 {
    all.sort_by(f64::total_cmp);
    all[all.len() / 2]
}

/// What is sewn outside of the columns, in pieces that go on without a break: the first needle point of each, and the points.
pub fn between_columns(stitches: &[Point], columns: &[&Column]) -> Vec<(usize, Vec<Point>)> {
    const SHORTEST: f64 = 1.5;
    /// One or two stitches are the way to the next column. Whether to cut it, the next program decides.
    const FEWEST: usize = 3;
    let ground: Vec<Shape> = columns.iter().map(|c| c.ribbon()).collect();
    let is_column = |i: usize| columns.iter().any(|c| (c.from..c.from + c.stitches - 1).contains(&i));
    let hidden = |p: Point| ground.iter().any(|g| g.contains(p) || g.touches(p, 0.3));
    let open = |i: usize| {
        let (a, b) = (stitches[i], stitches[i + 1]);
        let d = distance(a, b);
        !is_column(i) && d < JUMP && !hidden([0, 1].map(|k| (a[k] + b[k]) / 2.0))
    };
    let all: Vec<bool> = (0..stitches.len().saturating_sub(1)).map(open).collect();
    let (mut out, mut at) = (vec![], 0);
    for run in all.chunk_by(|a, b| a == b) {
        let points = &stitches[at..=at + run.len()];
        if run[0] && run.len() >= FEWEST && length(points) >= SHORTEST {
            out.push((at, points.to_vec()));
        }
        at += run.len();
    }
    out
}

/// Which part of a shape has thread on it or right next to it. Without holes.
pub fn sewn_part(shapes: &[Shape], stitches: &[Point]) -> f64 {
    const CELL: f64 = 0.25;
    let cell = |p: Point| p.map(|v| (v / CELL).floor() as i64);
    let mut thread = HashSet::new();
    for w in stitches.windows(2).filter(|w| distance(w[0], w[1]) < JUMP) {
        let n = (distance(w[0], w[1]) / (CELL / 2.0)).ceil().max(1.0);
        thread.extend((0..=n as usize).map(|k| cell([0, 1].map(|i| w[0][i] + (w[1][i] - w[0][i]) * k as f64 / n))));
    }
    let near = |[x, y]: [i64; 2]| (-1..=1).any(|i| (-1..=1).any(|k| thread.contains(&[x + i, y + k])));
    let points = shapes.iter().flat_map(|s| s.ring.iter());
    let (low, high) = points.fold(([f64::MAX; 2], [f64::MIN; 2]), |(l, h), p| ([l[0].min(p[0]), l[1].min(p[1])], [h[0].max(p[0]), h[1].max(p[1])]));
    // at most about 10,000 places
    let step = ((high[0] - low[0]) * (high[1] - low[1]) / 1e4).sqrt().max(CELL);
    let (mut inside, mut sewn) = (0, 0);
    let mut y = low[1] + step / 2.0;
    while y < high[1] {
        let mut x = low[0] + step / 2.0;
        while x < high[0] {
            if shapes.iter().filter(|s| s.contains([x, y])).count() % 2 == 1 {
                inside += 1;
                sewn += usize::from(near(cell([x, y])));
            }
            x += step;
        }
        y += step;
    }
    if inside == 0 { 1.0 } else { sewn as f64 / inside as f64 }
}

/// Leaves out the points that are less than `far` away from the line without them.
pub fn simpler(line: &[Point], far: f64) -> Vec<Point> {
    let mut keep = vec![false; line.len()];
    let mut parts = vec![(0, line.len() - 1)];
    while let Some((a, b)) = parts.pop() {
        (keep[a], keep[b]) = (true, true);
        let (p, q) = (line[a], line[b]);
        let whole = distance(p, q);
        let off = |r: Point| {
            if whole < 1e-9 { distance(p, r) } else { ((q[1] - p[1]) * (r[0] - p[0]) - (q[0] - p[0]) * (r[1] - p[1])).abs() / whole }
        };
        let worst = (a + 1..b).rev().max_by(|i, k| off(line[*i]).total_cmp(&off(line[*k]))); // of equals the first
        if let Some(i) = worst.filter(|i| off(line[*i]) > far) {
            parts.extend([(a, i), (i, b)]);
        }
    }
    line.iter().zip(keep).filter(|(_, k)| *k).map(|(p, _)| *p).collect()
}
