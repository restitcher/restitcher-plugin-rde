//! Letters and other shapes with branches that are sewn as satin: the file has their outline, the cuts that take it apart into plain columns,
//! and the directions of the stitches.

use crate::shape::{distance, drawn, is_closed, to_path};
use crate::file::{Across, Node};
use embroidery_intent::Point;

/// A place on an outline that a line across ends in: twice the number of the line, and one more for its other end.
type Mark = Option<usize>;
type Ring = Vec<(Point, Mark)>;

#[derive(Debug, Clone, PartialEq)]
pub struct Piece {
    /// Both the same way. Of a ring, both are closed.
    pub sides: [Vec<Point>; 2],
    pub rungs: Vec<[Point; 2]>,
}

/// Smaller than this, in mm2, is a leftover of cutting.
const TINY: f64 = 0.02;
/// Closer than this, in mm, is the same place.
const SAME: f64 = 0.02;
/// Shorter columns than this part of their width don't look like one.
const SHORTEST: f64 = 0.2;

fn turning(ring: &[(Point, Mark)]) -> f64 {
    let next = ring.iter().cycle().skip(1);
    ring.iter().zip(next).map(|(a, b)| a.0[0] * b.0[1] - b.0[0] * a.0[1]).sum::<f64>() / 2.0
}

fn contains(ring: &[(Point, Mark)], p: Point) -> bool {
    let crossed = |(a, b): &(Point, Point)| (a[1] > p[1]) != (b[1] > p[1]) && a[0] + (p[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0]) > p[0];
    ring.iter().map(|q| q.0).zip(ring.iter().map(|q| q.0).cycle().skip(1)).filter(crossed).count() % 2 == 1
}

fn on_edge(ring: &[(Point, Mark)], p: Point) -> bool {
    let line: Vec<Point> = ring.iter().chain(ring.first()).map(|q| q.0).collect();
    to_path(p, &line) < SAME
}

/// The outline as points, with the ends of the lines across among them.
fn ring(nodes: &[Node], number: usize, lines: &[Across]) -> Option<Ring> {
    let points = drawn(nodes);
    let full: f64 = points.windows(2).map(|w| distance(w[0], w[1])).sum();
    let mut marks: Vec<(f64, usize)> = lines
        .iter()
        .enumerate()
        .flat_map(|(i, l)| l.ends.iter().enumerate().filter(|(_, e)| e.0 == number).map(move |(k, e)| (e.1.clamp(0.0, 1.0) * full, 2 * i + k)))
        .collect();
    marks.sort_by(|a, b| a.0.total_cmp(&b.0));
    let (mut out, mut gone, mut next) = (vec![], 0.0, marks.into_iter().peekable());
    for w in points.windows(2) {
        let long = distance(w[0], w[1]);
        if long <= 0.0 {
            continue;
        }
        out.push((w[0], None));
        while let Some((at, mark)) = next.next_if(|m| m.0 <= gone + long) {
            let t = (at - gone) / long;
            out.push(([0, 1].map(|i| w[0][i] + (w[1][i] - w[0][i]) * t), Some(mark)));
        }
        gone += long;
    }
    out.extend(next.map(|(_, mark)| (points[points.len() - 1], Some(mark)))); // by a rounding error past the end
    (out.len() > 3).then_some(out)
}

fn from(ring: &Ring, start: usize) -> Ring {
    ring[start..].iter().chain(&ring[..start]).copied().collect()
}

/// Takes the rings apart along one cut, or joins a hole with what is around it: a letter O that is cut open is a bent column.
fn cut(rings: &mut Vec<Ring>, line: usize) -> Option<()> {
    let find = |ring: &Ring, mark: usize| ring.iter().position(|p| p.1 == Some(mark));
    let [u, v] = [2 * line, 2 * line + 1];
    if let Some(n) = rings.iter().position(|r| find(r, u).is_some() && find(r, v).is_some()) {
        let ring = from(&rings[n], find(&rings[n], u)?);
        let at = find(&ring, v)?;
        let one: Ring = ring[..=at].to_vec();
        let other: Ring = ring[at..].iter().chain(&ring[..1]).copied().collect();
        if turning(&one) < TINY || turning(&other) < TINY {
            return None;
        }
        rings.splice(n..=n, [one, other]);
        return Some(());
    }
    let (a, b) = (rings.iter().position(|r| find(r, u).is_some())?, rings.iter().position(|r| find(r, v).is_some())?);
    let (first, second) = (from(&rings[a], find(&rings[a], u)?), from(&rings[b], find(&rings[b], v)?));
    let joined = first.iter().chain(&first[..1]).chain(&second).chain(&second[..1]).copied().collect();
    rings.remove(a.max(b));
    rings.remove(a.min(b));
    rings.push(joined);
    Some(())
}

/// What lies beyond the only line across: where the end itself is, and more lines, parallel to it.
fn beyond(end: &[Point]) -> (usize, usize, Vec<[Point; 2]>) {
    const EVERY: f64 = 1.5; // in widths
    let a = end[0];
    let (wide, out) = outward(end);
    let high: Vec<f64> = end.iter().map(|p| (p[0] - a[0]) * out[0] + (p[1] - a[1]) * out[1]).collect();
    let top = high.iter().copied().fold(0.0, f64::max);
    let (first, last) = (high.iter().position(|h| *h >= top - 0.03 * wide), high.iter().rposition(|h| *h >= top - 0.03 * wide));
    let (first, last) = (first.unwrap_or(0), last.unwrap_or(end.len() - 1));
    let falls = |part: &[f64]| part.iter().scan(0.0_f64, |most, h| { *most = most.max(*h); Some(*most - h) }).any(|by| by > 0.05 * wide);
    let back: Vec<f64> = high[last..].iter().rev().copied().collect();
    if falls(&high[..=first]) || falls(&back) {
        let (first, last) = corners(end); // it bends too much for that
        return (first, last, vec![]);
    }
    // Where one side gets this high: `order` are the points from its lower end on.
    let at = |order: &[usize], h: f64| {
        let step = order.windows(2).find(|w| high[w[1]] >= h && high[w[1]] > high[w[0]])?;
        let t = ((h - high[step[0]]) / (high[step[1]] - high[step[0]])).clamp(0.0, 1.0);
        Some([0, 1].map(|i| end[step[0]][i] + (end[step[1]][i] - end[step[0]][i]) * t))
    };
    let (up, down): (Vec<usize>, Vec<usize>) = ((0..end.len()).collect(), (0..end.len()).rev().collect());
    let count = ((top - 0.4 * wide) / (EVERY * wide)).floor().clamp(0.0, 200.0) as usize;
    let lines = (1..=count).filter_map(|k| {
        let h = k as f64 * EVERY * wide;
        Some([at(&up, h)?, at(&down, h)?])
    });
    (first, last, lines.collect())
}

/// How long the way across is, and the direction away from the rest of the shape. `end` runs from one side to the other.
fn outward(end: &[Point]) -> (f64, Point) {
    let (a, b) = (end[0], end[end.len() - 1]);
    let wide = distance(a, b).max(1e-9);
    let along = [(b[0] - a[0]) / wide, (b[1] - a[1]) / wide];
    let area: f64 = end.windows(2).map(|w| w[0][0] * w[1][1] - w[1][0] * w[0][1]).sum::<f64>() + b[0] * a[1] - a[0] * b[1];
    (wide, if area > 0.0 { [along[1], -along[0]] } else { [-along[1], along[0]] })
}

/// The two corners of an end. `end` runs from one side to the other, and can have a long and bent part of both sides on it. So first along
/// both sides at once, the shortest way across, until only the end itself is left.
fn corners(end: &[Point]) -> (usize, usize) {
    const ONLY_END: f64 = 2.2; // a square end and a bit of both sides, in widths
    let mut gone = vec![0.0];
    end.windows(2).for_each(|w| gone.push(gone[gone.len() - 1] + distance(w[0], w[1])));
    let (mut a, mut b) = (0, end.len() - 1);
    while a + 2 < b && gone[b] - gone[a] > ONLY_END * distance(end[a], end[b]) {
        let step = [(a + 1, b), (a, b - 1), (a + 1, b - 1)].map(|(i, k)| (distance(end[i], end[k]), i, k));
        // Both together, unless one side is so much shorter that the way across would slant.
        let best = step.iter().min_by(|x, y| x.0.total_cmp(&y.0)).map_or((0.0, a + 1, b - 1), |s| *s);
        (a, b) = (best.1, best.2);
    }
    let (first, last) = square(&end[a..=b]);
    (a + first, a + last)
}

/// As far out, and as far to one side, as it gets.
fn square(end: &[Point]) -> (usize, usize) {
    let (a, b) = (end[0], end[end.len() - 1]);
    let (wide, out) = outward(end);
    let along = [(b[0] - a[0]) / wide, (b[1] - a[1]) / wide];
    let far = |p: &Point, side: f64| (p[0] - a[0]) * (out[0] + side * along[0]) + (p[1] - a[1]) * (out[1] + side * along[1]);
    let most = |side: f64| (0..end.len()).max_by(|i, k| far(&end[*i], side).total_cmp(&far(&end[*k], side))).unwrap_or(0);
    let (first, last) = (most(-1.0), most(1.0));
    if first <= last { (first, last) } else { ((first + last) / 2, (first + last) / 2) }
}

/// A plain column between its two ends. `None` if it has branches.
fn column(ring: &Ring, directions: &[usize]) -> Option<Piece> {
    let find = |mark: usize| ring.iter().position(|p| p.1 == Some(mark));
    let mut lines: Vec<(usize, usize)> = vec![];
    for l in directions {
        let Some(line) = find(2 * l).zip(find(2 * l + 1)) else { continue };
        // Two lines that fan out from the same place: one is enough, and which of them comes first there can't be said.
        let near = |a: usize, b: usize| distance(ring[a].0, ring[b].0) < SAME;
        if !lines.iter().any(|o| [o.0, o.1].iter().any(|e| near(*e, line.0) || near(*e, line.1))) {
            lines.push(line);
        }
    }
    let base = lines.first()?.0;
    let n = ring.len();
    // Seen from the start of the first line, every line goes from one side to the other without crossing another.
    lines.iter_mut().for_each(|l| *l = ((l.0 + n - base) % n, (l.1 + n - base) % n));
    let middle = lines[0].1;
    let ring: Vec<Point> = from(ring, base).iter().map(|p| p.0).collect();
    let mut inner = vec![]; // on the way from the start of the first line to its end
    let mut outer = vec![(n, middle)]; // on the way back, both counted from there
    for &(a, b) in &lines[1..] {
        let (a, b) = (a.min(b), a.max(b));
        if b <= middle {
            inner.push((a, b));
        } else if a >= middle {
            outer.push((b, a));
        } else {
            return None;
        }
    }
    inner.push((0, middle));
    inner.sort_by_key(|l| (l.0, std::cmp::Reverse(l.1)));
    outer.sort_by_key(|l| (std::cmp::Reverse(l.0), l.1));
    if inner.windows(2).any(|w| w[1].1 > w[0].1) || outer.windows(2).any(|w| w[1].1 < w[0].1) {
        return None;
    }
    let (first, last) = (*outer.last()?, *inner.last()?);
    // `first` lies on the way back: that end runs from its second place on to its first one.
    let ring: Vec<Point> = ring.iter().chain(&ring).copied().collect();
    // With a single line all stitches are parallel to it. With more of them the shape bends, and there is one close to each end.
    let single = lines.len() == 1;
    let look = |end: &[Point]| if single { beyond(end) } else { let (a, b) = corners(end); (a, b, vec![]) };
    let begin = look(&ring[first.1..=first.0]);
    let end = look(&ring[last.0..=last.1]);
    let (b1, b0) = (first.1 + begin.0, first.1 + begin.1);
    let (e0, e1) = (last.0 + end.0, last.0 + end.1);
    let one: Vec<Point> = ring[b0..=e0 + n].to_vec();
    let other: Vec<Point> = ring[e1..=b1].iter().rev().copied().collect();
    let known = outer.iter().rev().chain(inner.iter().skip(1)).map(|l| [ring[l.0], ring[l.1]]);
    let rungs: Vec<[Point; 2]> = begin.2.iter().rev().map(|l| [l[1], l[0]]).chain(known).chain(end.2.iter().copied()).collect();
    let long = |s: &[Point]| s.windows(2).map(|w| distance(w[0], w[1])).sum::<f64>();
    let wide = rungs.iter().map(|r| distance(r[0], r[1])).sum::<f64>() / rungs.len() as f64;
    (long(&one).max(long(&other)) > SHORTEST * wide && one.len() > 1 && other.len() > 1).then_some(Piece { sides: [one, other], rungs })
}

/// A ring that isn't cut open: from the first line across once around.
fn around(outer: &Ring, hole: &Ring, directions: &[usize]) -> Option<Piece> {
    let find = |ring: &Ring, l: usize| ring.iter().position(|p| p.1.is_some_and(|m| m / 2 == l));
    let lines: Vec<usize> = directions.iter().copied().filter(|l| find(outer, *l).is_some() && find(hole, *l).is_some()).collect();
    let hole: Ring = hole.iter().rev().copied().collect();
    let first = *lines.first()?;
    let (outer, hole) = (from(outer, find(outer, first)?), from(&hole, find(&hole, first)?));
    let mut rungs: Vec<(usize, usize)> = lines.iter().filter_map(|l| Some((find(&outer, *l)?, find(&hole, *l)?))).collect();
    rungs.sort();
    if rungs.windows(2).any(|w| w[1].1 < w[0].1) {
        return None;
    }
    let rungs = rungs.iter().map(|(a, b)| [outer[*a].0, hole[*b].0]).collect();
    Some(Piece { sides: [outer, hole].map(|r| r.iter().chain(&r[..1]).map(|p| p.0).collect()), rungs })
}

/// The columns of a shape, or `None` if this is no such shape, or a part of it can't be understood.
pub fn pieces(outlines: &[Vec<Node>], lines: &[Across]) -> Option<Vec<Piece>> {
    if outlines.is_empty() || lines.is_empty() || !outlines.iter().all(|o| o.len() > 2 && is_closed(o)) {
        return None;
    }
    let mut rings = outlines.iter().enumerate().map(|(i, o)| ring(o, i, lines)).collect::<Option<Vec<Ring>>>()?;
    // Strokes of a script letter overlap: a hole lies inside with all of its points, and no line goes from one side of it to the other.
    let own_line = |i: usize| lines.iter().any(|l| l.ends.iter().all(|e| e.0 == i));
    let is_in = |i: usize, k: usize| i != k && !own_line(i) && rings[i].iter().all(|p| contains(&rings[k], p.0) || on_edge(&rings[k], p.0));
    let depth: Vec<usize> = (0..rings.len()).map(|i| (0..rings.len()).filter(|k| is_in(i, *k)).count()).collect();
    for (i, around) in depth.into_iter().enumerate() {
        if (turning(&rings[i]) > 0.0) == (around % 2 == 1) {
            rings[i].reverse();
        }
    }
    let number = |cut: bool| (0..lines.len()).filter(move |i| lines[*i].is_cut == cut);
    number(true).try_for_each(|i| cut(&mut rings, i))?;
    let directions: Vec<usize> = number(false).collect();
    let (holes, shapes): (Vec<Ring>, Vec<Ring>) = rings.into_iter().partition(|r| turning(r) < 0.0);
    let one = |shape: &Ring| {
        let inside: Vec<&Ring> = holes.iter().filter(|h| contains(shape, h[0].0)).collect();
        match inside[..] {
            [] => column(shape, &directions),
            [hole] => around(shape, hole, &directions),
            _ => None,
        }
    };
    // a hole in none of the shapes: something here isn't as it seems
    if shapes.is_empty() || !holes.iter().all(|h| shapes.iter().any(|s| contains(s, h[0].0))) {
        return None;
    }
    shapes.iter().map(one).collect()
}

/// In which order the pieces are sewn, and from which end. The underlay comes first, so the later stitches count.
pub fn in_order(pieces: Vec<Piece>, stitches: &[Point]) -> Vec<Piece> {
    const STEPS: usize = 40;
    const PAUSE: usize = 12; // so many stitches in a row can seem to lie on a neighbor
    let at = |line: &[Point], t: f64| {
        let mut left = t * line.windows(2).map(|w| distance(w[0], w[1])).sum::<f64>();
        for w in line.windows(2) {
            let long = distance(w[0], w[1]);
            if left <= long && long > 0.0 {
                return [0, 1].map(|i| w[0][i] + (w[1][i] - w[0][i]) * left / long);
            }
            left -= long;
        }
        line[line.len() - 1]
    };
    let middle = |p: &Piece| -> Vec<Point> {
        let t = |k: usize| k as f64 / STEPS as f64;
        (0..=STEPS).map(|k| [at(&p.sides[0], t(k)), at(&p.sides[1], t(k))]).map(|[a, b]| [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0]).collect()
    };
    let middles: Vec<Vec<Point>> = pieces.iter().map(middle).collect();
    let mut on: Vec<Vec<(usize, usize)>> = vec![vec![]; pieces.len()];
    for (i, s) in stitches.iter().enumerate() {
        let places = middles.iter().enumerate().flat_map(|(p, m)| m.iter().enumerate().map(move |(k, c)| (distance(*c, *s), p, k)));
        if let Some((_, p, k)) = places.min_by(|a, b| a.0.total_cmp(&b.0)) {
            on[p].push((i, k));
        }
    }
    let mut out: Vec<(usize, Piece)> = pieces
        .into_iter()
        .zip(on)
        .map(|(mut p, on)| {
            // Stitches of a neighbor that cross this piece come at another time.
            let on = on.chunk_by(|a, b| b.0 - a.0 <= PAUSE).max_by_key(|run| run.len()).unwrap_or(&[]);
            let late = &on[on.len() * 2 / 5..];
            let mean = |f: fn(&(usize, usize)) -> usize| late.iter().map(|s| f(s) as f64).sum::<f64>() / late.len().max(1) as f64;
            let (i, k) = (mean(|s| s.0), mean(|s| s.1));
            if late.iter().map(|s| (s.0 as f64 - i) * (s.1 as f64 - k)).sum::<f64>() < 0.0 {
                p.sides.iter_mut().for_each(|s| s.reverse());
                p.rungs.reverse();
            }
            (on.get(on.len() / 2).map_or(usize::MAX, |s| s.0), p)
        })
        .collect();
    out.sort_by_key(|p| p.0);
    out.into_iter().map(|p| p.1).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn outline(p: &[(f64, f64)]) -> Vec<Node> {
        p.iter().chain(&p[..1]).map(|&(x, y)| Node { at: [x, y], before: [x, y], after: [x, y] }).collect()
    }
    fn line(from: (usize, f64), to: (usize, f64), is_cut: bool) -> Across {
        Across { ends: [from, to], is_cut }
    }
    /// How far along an outline a point is.
    fn place(o: &[Node], p: Point) -> f64 {
        let all: Vec<Point> = o.iter().map(|n| n.at).collect();
        plugin_common::geometry::along(p, &all) / plugin_common::geometry::length(&all)
    }
    fn between(o: &[&Vec<Node>], a: (usize, Point), b: (usize, Point), is_cut: bool) -> Across {
        line((a.0, place(o[a.0], a.1)), (b.0, place(o[b.0], b.1)), is_cut)
    }
    fn ends(p: &Piece) -> [[Point; 2]; 2] {
        let r = |p: Point| p.map(|v| (v * 100.0).round() / 100.0);
        [0, 1].map(|i| [r(p.sides[i][0]), r(p.sides[i][p.sides[i].len() - 1])])
    }

    /// A bar on top, 12 by 2, and a stem below it, 2 wide.
    fn letter_t() -> Vec<Node> {
        outline(&[(0.0, 0.0), (12.0, 0.0), (12.0, 2.0), (7.0, 2.0), (7.0, 12.0), (5.0, 12.0), (5.0, 2.0), (0.0, 2.0)])
    }

    #[test]
    fn strokes_that_overlap_are_no_holes() {
        // two bars that cross; the second starts inside the first
        let a = outline(&[(0.0, 0.0), (20.0, 0.0), (20.0, 2.0), (0.0, 2.0)]);
        let b = outline(&[(9.0, 1.0), (11.0, 1.0), (11.0, 12.0), (9.0, 12.0)]);
        let o = [&a, &b];
        let lines = [between(&o, (0, [5.0, 0.0]), (0, [5.0, 2.0]), false), between(&o, (1, [9.0, 6.0]), (1, [11.0, 6.0]), false)];
        assert_eq!(pieces(&[a.clone(), b], &lines).unwrap().len(), 2);
        // inside with all of it, but with its own direction
        let c = outline(&[(12.0, 0.5), (18.0, 0.5), (18.0, 1.5), (12.0, 1.5)]);
        let o = [&a, &c];
        let lines = [between(&o, (0, [5.0, 0.0]), (0, [5.0, 2.0]), false), between(&o, (1, [15.0, 0.5]), (1, [15.0, 1.5]), false)];
        assert_eq!(pieces(&[a, c], &lines).unwrap().len(), 2);
    }

    /// One line is enough to say that all stitches of the stem are level.
    fn stem_is_level(p: &Piece) -> bool {
        p.rungs.len() > 2 && p.rungs.iter().all(|r| (r[0][1] - r[1][1]).abs() < 1e-6)
    }

    #[test]
    fn a_cut_takes_the_stem_off_the_bar() {
        let t = letter_t();
        let l = |a: Point, b: Point, cut: bool| between(&[&t], (0, a), (0, b), cut);
        let lines = [l([7.0, 2.0], [5.0, 2.0], true), l([2.0, 0.0], [2.0, 2.0], false), l([10.0, 0.0], [10.0, 2.0], false), l([5.0, 6.0], [7.0, 6.0], false)];
        let mut all = pieces(&[t], &lines).unwrap();
        assert_eq!(all.len(), 2);
        let long = |p: &Piece| p.sides[0].iter().map(|q| q[1]).fold(0.0, f64::max);
        all.sort_by(|a, b| long(b).total_cmp(&long(a)));
        assert!(stem_is_level(&all[0]), "{:?}", all[0].rungs);
        let [stem, bar] = &all[..] else { panic!() };
        let mut e = ends(stem);
        e.iter_mut().for_each(|s| s.sort_by(|a, b| a[1].total_cmp(&b[1])));
        e.sort_by(|a, b| a[0][0].total_cmp(&b[0][0]));
        assert_eq!(e, [[[5.0, 2.0], [5.0, 12.0]], [[7.0, 2.0], [7.0, 12.0]]]);
        let mut e = ends(bar);
        e.iter_mut().for_each(|s| s.sort_by(|a, b| a[0].total_cmp(&b[0])));
        e.sort_by(|a, b| a[0][1].total_cmp(&b[0][1]));
        assert_eq!(e, [[[0.0, 0.0], [12.0, 0.0]], [[0.0, 2.0], [12.0, 2.0]]]);

        // without the cut it has a branch, and no two sides
        assert_eq!(pieces(&[letter_t()], &lines[1..]), None);
    }

    #[test]
    fn two_directions_from_one_place_are_one() {
        let t = outline(&[(0.0, 0.0), (12.0, 0.0), (12.0, 2.0), (0.0, 2.0)]);
        let l = |a: Point, b: Point| between(&[&t], (0, a), (0, b), false);
        let all = pieces(std::slice::from_ref(&t), &[l([2.0, 0.0], [2.0, 2.0]), l([2.0, 0.0], [2.5, 2.0]), l([9.0, 2.0], [9.0, 0.0])]).unwrap();
        assert_eq!((all.len(), all[0].rungs.len()), (1, 2));
    }

    #[test]
    fn a_ring_is_a_ring_and_a_cut_opens_it() {
        let around = |r: f64| -> Vec<Node> { outline(&(0..24).map(|k| f64::from(k) * std::f64::consts::TAU / 24.0).map(|t| (r * t.cos(), r * t.sin())).collect::<Vec<_>>()) };
        let o = [around(10.0), around(7.0)];
        let l = |t: f64, cut: bool| line((0, t), (1, t), cut);
        let whole = pieces(&o, &[l(0.1, false), l(0.4, false), l(0.8, false)]).unwrap();
        assert_eq!((whole.len(), whole[0].rungs.len()), (1, 3));
        assert_eq!(whole[0].sides.each_ref().map(|s| s[0] == s[s.len() - 1]), [true, true]);
        let open = pieces(&o, &[l(0.0, true), l(0.1, false), l(0.4, false), l(0.8, false)]).unwrap();
        assert_eq!((open.len(), open[0].rungs.len()), (1, 3));
        // both sides go once around, from the cut to the cut
        let long = |s: &Vec<Point>| s.windows(2).map(|w| distance(w[0], w[1])).sum::<f64>();
        let mut both = open[0].sides.each_ref().map(long);
        both.sort_by(f64::total_cmp);
        assert!((both[0] - 43.9).abs() < 0.3 && (both[1] - 62.7).abs() < 0.3, "right: {both:?}");
    }

    #[test]
    fn the_stitches_say_what_comes_first_and_from_where() {
        let bar = |x: f64| Piece { sides: [vec![[x, 0.0], [x, 10.0]], vec![[x + 2.0, 0.0], [x + 2.0, 10.0]]], rungs: vec![[[x, 5.0], [x + 2.0, 5.0]]] };
        let up = |x: f64| (0..20).map(move |k| [x + 2.0 * f64::from(k % 2), 10.0 - 0.5 * f64::from(k)]);
        let sewn: Vec<Point> = up(20.0).chain(up(0.0)).collect();
        let all = in_order(vec![bar(0.0), bar(20.0)], &sewn);
        assert_eq!(all.iter().map(|p| p.sides[0][0]).collect::<Vec<_>>(), [[20.0, 10.0], [0.0, 10.0]]);
    }
}
