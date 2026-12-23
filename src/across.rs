//! Which way the stitches go in a column. The file has its two sides, but the points on them are not pairs; the stitches show it.

use embroidery_intent::Point;

/// One way across: from the first side to the second.
pub type Line = [Point; 2];

const FEWEST: usize = 4;

fn far(a: Point, b: Point) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// How close to a side a stitch has to land, in mm.
const AT_SIDE: f64 = 0.3;
const SHORTEST: f64 = 0.8;
/// How far a line may land from where it would be without it, in mm.
const EVEN: f64 = 0.4;

/// The place on a side nearest to `p`: distance, and how far along.
fn nearest(p: Point, side: &[Point]) -> (f64, f64, Point) {
    let (mut best, mut gone) = ((f64::INFINITY, 0.0, p), 0.0);
    for w in side.windows(2) {
        let (d, e) = ([w[1][0] - w[0][0], w[1][1] - w[0][1]], [p[0] - w[0][0], p[1] - w[0][1]]);
        let length = d[0].hypot(d[1]);
        let t = if length > 0.0 { ((e[0] * d[0] + e[1] * d[1]) / (length * length)).clamp(0.0, 1.0) } else { 0.0 };
        let on = [w[0][0] + t * d[0], w[0][1] + t * d[1]];
        if far(p, on) < best.0 {
            best = (far(p, on), gone + t * length, on);
        }
        gone += length;
    }
    best
}

/// The point this far along a side.
fn place(mut along: f64, side: &[Point]) -> Point {
    for w in side.windows(2) {
        let length = far(w[0], w[1]);
        if along <= length && length > 0.0 {
            return [0, 1].map(|i| w[0][i] + along / length * (w[1][i] - w[0][i]));
        }
        along -= length;
    }
    side[side.len() - 1]
}

/// The lines that set the direction of the stitches between two known sides, from one end to the other.
/// No lines if the stitches don't show it.
pub fn directions(stitches: &[Point], sides: [&[Point]; 2]) -> Vec<Line> {
    // every way from one side to the other, with where it lands on both
    let mut found: Vec<([f64; 2], Line)> = vec![];
    let mut from: Option<(usize, usize)> = None;
    for (i, &p) in stitches.iter().enumerate() {
        let [a, b] = sides.map(|s| nearest(p, s).0);
        if a.min(b) > AT_SIDE {
            continue;
        }
        let side = usize::from(b < a);
        if let Some((start, before)) = from.filter(|f| f.1 != side) {
            let way: f64 = stitches[start..=i].windows(2).map(|w| far(w[0], w[1])).sum();
            let direct = far(stitches[start], p);
            if direct > SHORTEST && way < 1.15 * direct {
                let mut ends = [p; 2];
                ends[before] = stitches[start];
                let on = [0, 1].map(|k| nearest(ends[k], sides[k]));
                found.push((on.map(|o| o.1), on.map(|o| o.2)));
            }
        }
        from = Some((i, side));
    }
    // a zigzag slants one way and then the other, so the direction is what two lines have in common
    let found: Vec<([f64; 2], Line)> = in_order(found)
        .windows(2)
        .map(|w| [0, 1].map(|i| (w[0].0[i] + w[1].0[i]) / 2.0))
        .map(|at| (at, [0, 1].map(|i| place(at[i], sides[i]))))
        .collect();
    if found.len() < FEWEST {
        return vec![];
    }
    // Both sides are walked evenly between two lines, from their beginning to their end. So only the lines that change something are needed.
    let ends = sides.map(|s| s.windows(2).map(|w| far(w[0], w[1])).sum::<f64>());
    let at = |k: usize| if k == 0 { [0.0; 2] } else if k > found.len() { ends } else { found[k - 1].0 };
    let mut keep = vec![];
    let mut todo = vec![(0, found.len() + 1)];
    while let Some((a, b)) = todo.pop() {
        let (u, v) = (at(a), at(b));
        let off = |k: usize| {
            let part = (at(k)[0] - u[0] + at(k)[1] - u[1]) / (v[0] - u[0] + v[1] - u[1]).max(1e-9);
            (u[0] + part * (v[0] - u[0]) - at(k)[0]).abs()
        };
        if let Some((_, k)) = (a + 1..b).map(|k| (off(k), k)).max_by(|x, y| x.0.total_cmp(&y.0)).filter(|m| m.0 > EVEN) {
            keep.push(k);
            todo.extend([(k, b), (a, k)]);
        }
    }
    keep.sort_unstable();
    keep.into_iter().map(|k| found[k - 1].1).collect()
}

/// The most lines that go forward on both sides. What is left out is underlay.
fn in_order(mut lines: Vec<([f64; 2], Line)>) -> Vec<([f64; 2], Line)> {
    lines.sort_by(|a, b| a.0[0].total_cmp(&b.0[0]).then(a.0[1].total_cmp(&b.0[1])));
    let mut ends: Vec<usize> = vec![]; // the line with the lowest end for every length
    let mut before = vec![usize::MAX; lines.len()];
    for i in 0..lines.len() {
        let at = ends.partition_point(|&k| lines[k].0[1] <= lines[i].0[1]);
        if at > 0 {
            before[i] = ends[at - 1];
        }
        if at == ends.len() { ends.push(i) } else { ends[at] = i }
    }
    let mut out = vec![];
    let mut at = ends.last().copied().unwrap_or(usize::MAX);
    while let Some(line) = lines.get(at) {
        out.push(*line);
        at = before[at];
    }
    out.reverse();
    out
}
