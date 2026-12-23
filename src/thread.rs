//! What the stitches say: how much thread, which way, how dense. Everything in mm.

use crate::shape::{distance, length, Shape};
use embroidery_intent::Point;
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
            let part = &stitches[at..at + run.len() + 2];
            let side = |k: usize| part.iter().skip(k).step_by(2).take(part.len() / 2).copied().collect();
            out.push(Column { sides: [side(0), side(1)], stitches: part.len() });
        }
        at += run.len();
    }
    out
}

impl Column {
    /// Too narrow or too short to be more than a wobble in a line.
    pub fn is_real(&self) -> bool {
        let [a, b] = &self.sides;
        middle(a.iter().zip(b).map(|(p, q)| distance(*p, *q)).collect()) >= 0.16 && self.sides.iter().all(|s| length(s) >= 0.53)
    }

    /// From one stitch to the next on the same side.
    pub fn spacing(&self) -> Option<f64> {
        let steps: Vec<f64> = self.sides[0].windows(2).map(|w| distance(w[0], w[1])).filter(|d| *d > TINY && *d < 6.0).collect();
        (steps.len() >= 4).then(|| middle(steps))
    }
}

fn middle(mut all: Vec<f64>) -> f64 {
    all.sort_by(f64::total_cmp);
    all[all.len() / 2]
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
