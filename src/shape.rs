//! Measuring outlines. Everything in mm.

use crate::file::Node;
use embroidery_intent::Point;
use std::f64::consts::PI;

const STEPS: u32 = 6; // points per curve: enough to measure with, the curves themselves are kept
/// Below this an outline is a thin line, not an area. A circle has 1, a line 0.
const THIN: f64 = 0.15;

pub fn distance(a: Point, b: Point) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

pub fn length(line: &[Point]) -> f64 {
    line.windows(2).map(|w| distance(w[0], w[1])).sum()
}

/// A closed outline and what was measured on it.
#[derive(Debug, Clone)]
pub struct Shape {
    pub nodes: Vec<Node>,
    pub ring: Vec<Point>,
    pub area: f64,
}

impl Shape {
    pub fn new(nodes: Vec<Node>) -> Shape {
        let ends = nodes.iter().zip(nodes.iter().cycle().skip(1));
        let ring: Vec<Point> = ends.flat_map(|(a, b)| (0..STEPS).map(|s| on_curve(a, b, f64::from(s) / f64::from(STEPS)))).collect();
        let area = sides(&ring).map(|(a, b)| a[0] * b[1] - b[0] * a[1]).sum::<f64>().abs() / 2.0;
        Shape { nodes, ring, area }
    }

    /// Almost all of it lies in the other shape. One point isn't enough to tell: neighbors often touch.
    pub fn is_in(&self, other: &Shape) -> bool {
        self.area < other.area && share(&self.ring, self.ring.len(), |p| other.contains(p)) > 0.9
    }

    pub fn contains(&self, p: Point) -> bool {
        let crossed = |(a, b): &(Point, Point)| (a[1] > p[1]) != (b[1] > p[1]) && a[0] + (p[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0]) > p[0];
        sides(&self.ring).filter(crossed).count() % 2 == 1
    }

    /// In the shape, or at most `far` away from its edge.
    pub fn touches(&self, p: Point, far: f64) -> bool {
        self.contains(p) || sides(&self.ring).any(|(a, b)| to_line(p, a, b) <= far)
    }

    fn around(&self) -> f64 {
        sides(&self.ring).map(|(a, b)| distance(a, b)).sum()
    }

    /// Of a long thin one: how wide it is.
    pub fn width(&self) -> f64 {
        2.0 * self.area / self.around().max(1e-9)
    }

    pub fn is_thin(&self) -> bool {
        let around = self.around();
        around <= 0.0 || 4.0 * PI * self.area / (around * around) < THIN
    }

    /// Which part of the points is inside.
    pub fn share(&self, points: &[Point]) -> f64 {
        share(points, 150, |p| self.contains(p))
    }
}

/// Which part of the points `wanted` is true for. With many points only about `enough` of them are looked at.
pub fn share(points: &[Point], enough: usize, wanted: impl Fn(Point) -> bool) -> f64 {
    let some = points.iter().step_by((points.len() / enough).max(1));
    let all = some.len().max(1) as f64;
    some.filter(|p| wanted(**p)).count() as f64 / all
}

fn sides(ring: &[Point]) -> impl Iterator<Item = (Point, Point)> + '_ {
    ring.iter().copied().zip(ring.iter().copied().cycle().skip(1))
}

fn on_curve(a: &Node, b: &Node, t: f64) -> Point {
    let u = 1.0 - t;
    let part = [u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t];
    [0, 1].map(|i| part[0] * a.at[i] + part[1] * a.after[i] + part[2] * b.before[i] + part[3] * b.at[i])
}

fn to_line(p: Point, a: Point, b: Point) -> f64 {
    let [dx, dy] = [b[0] - a[0], b[1] - a[1]];
    let square = dx * dx + dy * dy;
    let t = if square == 0.0 { 0.0 } else { (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / square).clamp(0.0, 1.0) };
    distance(p, [a[0] + t * dx, a[1] + t * dy])
}

/// How far a point is from an open line.
pub fn to_path(p: Point, line: &[Point]) -> f64 {
    line.windows(2).map(|w| to_line(p, w[0], w[1])).fold(f64::MAX, f64::min)
}

/// Whether an outline ends where it starts.
pub fn is_closed(nodes: &[Node]) -> bool {
    distance(nodes[0].at, nodes[nodes.len() - 1].at) < 0.05
}

pub fn reversed(nodes: &[Node]) -> Vec<Node> {
    nodes.iter().rev().map(|n| Node { at: n.at, before: n.after, after: n.before }).collect()
}

/// The two sides of a column, both the same way. `None` if there aren't two, or if they are closed. `paired`: they are the same way in the
/// file. Otherwise the ends that are closer to each other belong together; in a letter like B that would be wrong.
pub fn sides_of_column(outlines: &[Vec<Node>], paired: bool, first_stitch: Point) -> Option<[Vec<Node>; 2]> {
    let [a, b] = outlines else { return None };
    if a.len() < 2 || b.len() < 2 || is_closed(a) || is_closed(b) {
        return None;
    }
    let ends = |n: &[Node]| [n[0].at, n[n.len() - 1].at];
    let ([a0, a1], [b0, b1]) = (ends(a), ends(b));
    let same = paired || distance(a0, b0) + distance(a1, b1) <= distance(a0, b1) + distance(a1, b0);
    let mut two = [a.clone(), if same { b.clone() } else { reversed(b) }];
    let from = |k: usize| two.iter().map(|n| distance(ends(n)[k], first_stitch)).fold(f64::MAX, f64::min);
    if from(1) < from(0) {
        two = two.map(|n| reversed(&n));
    }
    Some(two)
}

/// An open line of short straight pieces.
pub fn drawn(nodes: &[Node]) -> Vec<Point> {
    let pieces = nodes.windows(2).flat_map(|w| (0..STEPS).map(|s| on_curve(&w[0], &w[1], f64::from(s) / f64::from(STEPS))));
    pieces.chain(nodes.last().map(|n| n.at)).collect()
}

/// The area between the two sides.
pub fn between([a, b]: &[Vec<Node>; 2]) -> Shape {
    let straight = |n: &Node, before: bool| if before { Node { before: n.at, ..*n } } else { Node { after: n.at, ..*n } };
    let mut ring: Vec<Node> = vec![];
    for side in [a.clone(), reversed(b)] {
        let last = side.len() - 1;
        ring.extend(side.iter().enumerate().map(|(i, n)| if i == 0 { straight(n, true) } else if i == last { straight(n, false) } else { *n }));
    }
    Shape::new(ring)
}

/// A shape with the holes in it.
pub struct Filled {
    pub outline: Shape,
    pub holes: Vec<Shape>,
}

/// Shapes in shapes are holes, shapes in holes are filled again. Shapes that only overlap stay as they are.
pub fn nest(shapes: Vec<Shape>) -> Vec<Filled> {
    let around: Vec<Vec<usize>> = (0..shapes.len())
        .map(|i| (0..shapes.len()).filter(|&k| k != i && shapes[i].is_in(&shapes[k])).collect())
        .collect();
    let mut out: Vec<(usize, Filled)> = vec![];
    for (i, s) in shapes.iter().enumerate().filter(|(i, _)| around[*i].len().is_multiple_of(2)) {
        out.push((i, Filled { outline: s.clone(), holes: vec![] }));
    }
    for (i, s) in shapes.iter().enumerate().filter(|(i, _)| !around[*i].len().is_multiple_of(2)) {
        let hosts = out.iter_mut().filter(|(k, _)| around[i].contains(k));
        if let Some((_, host)) = hosts.min_by(|a, b| a.1.outline.area.total_cmp(&b.1.outline.area)) {
            host.holes.push(s.clone());
        }
    }
    out.into_iter().map(|f| f.1).collect()
}
