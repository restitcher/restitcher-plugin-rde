//! From the embroidery intent format to a Chroma design: shapes with their settings, and the stitches that belong to them.
//! Nobody has opened such a file in Chroma yet, so every design comes with a note that says so.

use crate::file::{Thread as Yarn, LONGEST_NAME};
use crate::pack::*;
use embroidery_intent::{Document, Kind, Object, ObjectKind, Point, Severity, Size, Stitch, Thread, Underlay, UnderlayKind, Underlays, Warning};
use embroidery_sew::{settle, sew, How, Part};
use plugin_common::column::moved;
use plugin_common::geometry::{along, length, parse, Matrix, Path as Drawn, Seg};
use plugin_common::pairs::paired;
use std::collections::BTreeMap;

const COLUMN: u8 = crate::file::COLUMN;
const LINE: u8 = crate::file::LINE;
const NOT_TRIED: &str = "nobody has opened a file from this plugin in Chroma yet. Look at the design there before you sew it, and please tell us \
    whether it works: https://github.com/restitcher/restitcher-plugin-rde/issues";
const UNDERLAY: &str = "the underlay is in the stitches, but Chroma's setting next to them means a slightly different one";

/// What the settings of the file can't say: a code, a text, and the objects it is about.
#[derive(Default)]
struct Notes(BTreeMap<&'static str, Vec<String>>);

impl Notes {
    fn only_sewn(&mut self, o: &Object, is: bool, text: &'static str) {
        if is {
            self.0.entry(text).or_default().push(o.id.clone());
        }
    }
    fn into_warnings(self) -> impl Iterator<Item = Warning> {
        self.0.into_iter().map(|(text, mut ids)| {
            let count = Some(ids.len() as u32);
            let object = if ids.len() == 1 { ids.pop() } else { None };
            Warning { count, ..Warning::new("only-in-stitches", Severity::Changed, object.as_deref(), text) }
        })
    }
}

pub fn write(doc: &Document) -> Result<(Vec<u8>, Vec<Warning>), String> {
    if doc.kind != Kind::Design {
        return Err("only designs can be written as .rde; a font can't".into());
    }
    let (mut settled, mut warnings) = settle(doc.clone());
    let objects = settled.objects.get_or_insert_default();
    only_with_lines(objects, &mut warnings);
    one_area_each(objects);
    let sewn = sew(&settled);
    warnings.extend(sewn.warnings);
    if sewn.parts.is_empty() {
        return Err("there is nothing in this design that can be sewn".into());
    }
    let needles = || sewn.parts.iter().flat_map(|p| &p.needles).map(|n| n.at);
    let (low, high) = needles().fold(([f64::MAX; 2], [f64::MIN; 2]), |(l, h), p| ([0, 1].map(|i| l[i].min(p[i])), [0, 1].map(|i| h[i].max(p[i]))));
    // 0,0 is most likely the middle of the hoop. Chroma sews every design there: its own DST files are centered, however far from 0,0 the design
    // was drawn (70 of 70), so another place would be lost anyway. Moved by whole steps of 0.1 mm, so that the points stay as exact as they were.
    let middle = [0, 1].map(|i| ((low[i] + high[i]) * 5.0).round() / 10.0);
    let (threads, indexes) = threads(&sewn.parts, &settled.palette);
    let mut notes = Notes::default();
    let mut items = vec![];
    for (k, (part, thread)) in sewn.parts.iter().zip(&indexes).enumerate() {
        let next = sewn.parts.get(k + 1);
        let cut_first = k == 0 || part.needles[0].how == How::Cut;
        let cut_last = next.is_none_or(|n| n.needles[0].how == How::Cut || indexes[k + 1] != *thread);
        let new_thread = k == 0 || indexes[k - 1] != *thread;
        let flag = |i: usize| match part.needles.get(i + 1) {
            Some(n) if n.how == How::Cut => CUT_AFTER,
            None if cut_last => CUT_AFTER,
            _ if i == 0 && new_thread => crate::file::NEW_PATH,
            _ => 0,
        };
        let mut shape = shape(part, [cut_first, cut_last], &mut notes);
        let shift = |p: &mut [f32; 2]| *p = [0, 1].map(|i| (f64::from(p[i]) - middle[i] * 10.0) as f32);
        for n in shape.iter_mut().flat_map(|s| &mut s.1.outlines).flatten() {
            shift(&mut n.at);
            n.handles.iter_mut().flatten().for_each(shift);
        }
        items.push(Item {
            tag: shape.as_ref().map_or(LOOSE, |s| s.0),
            thread: *thread,
            stitches: part.needles.iter().enumerate().map(|(i, n)| (tenths([n.at[0] - middle[0], n.at[1] - middle[1]]), flag(i))).collect(),
            name: part.object.name.iter().flat_map(|n| n.chars()).take(LONGEST_NAME as usize / 2).collect(),
            number: 0,
            shape: shape.map(|s| s.1),
        });
    }
    warnings.extend(notes.into_warnings());
    warnings.extend(plugin_common::place::lost(doc, "Chroma"));
    warnings.push(Warning::new("not-tried-in-chroma", Severity::Info, None, NOT_TRIED));
    Ok((file(&threads, &items), warnings))
}

/// Rows that follow a line are only sewn right if the finished lines are known, and those belong to one area.
fn only_with_lines(objects: &mut Vec<Object>, warnings: &mut Vec<Warning>) {
    for mut o in std::mem::take(objects) {
        let known = o.objects.as_ref().is_some_and(|l| !l.is_empty());
        if o.guide.is_none() || known && o.areas.len() < 2 {
            objects.push(o);
        } else if known {
            warnings.push(Warning::new("guide-flattened", Severity::Changed, Some(&o.id), "a fill of several areas whose rows follow a line became plain lines"));
            let mut lines = o.objects.take().unwrap_or_default();
            lines.iter_mut().last().into_iter().for_each(|l| l.after = o.after);
            objects.extend(lines);
        } else {
            warnings.push(Warning::new("guide-left-out", Severity::Changed, Some(&o.id), "rows that follow a line became straight rows"));
            objects.push(Object { guide: None, ..o });
        }
    }
}

/// A fill of several areas becomes as many fills in a row: nearly all areas in the samples are one outline with its holes.
fn one_area_each(objects: &mut Vec<Object>) {
    for o in std::mem::take(objects) {
        if let (true, Some(mut inner)) = (matches!(o.kind, ObjectKind::Lettering | ObjectKind::Motif), o.objects.clone()) {
            one_area_each(&mut inner);
            objects.push(Object { objects: Some(inner), ..o });
        } else if o.kind == ObjectKind::Fill && o.areas.len() > 1 {
            let last = o.areas.len() - 1;
            objects.extend(o.areas.iter().enumerate().map(|(i, a)| Object {
                id: if i == 0 { o.id.clone() } else { format!("{}-{}", o.id, i + 1) },
                areas: vec![a.clone()],
                entry: o.entry.filter(|_| i == 0),
                exit: o.exit.filter(|_| i == last),
                after: if i == last { o.after } else { Some(embroidery_intent::After::Auto) },
                ..o.clone()
            }));
        } else {
            objects.push(o);
        }
    }
}

/// The list of threads, and which one each part has. After a stop the same thread comes once more: with another number the machine stops.
fn threads(parts: &[Part], palette: &[Thread]) -> (Vec<Yarn>, Vec<u16>) {
    let mut list: Vec<Yarn> = vec![];
    let mut out: Vec<u16> = vec![];
    for (k, p) in parts.iter().enumerate() {
        let t = p.object.thread.as_ref().and_then(|id| palette.iter().find(|t| t.id == *id)).cloned().unwrap_or_default();
        let hex = if t.hex.is_empty() { "#000000".into() } else { t.hex };
        let yarn = Yarn { hex, code: t.code.unwrap_or_default(), name: t.name.unwrap_or_default(), brand: t.brand.unwrap_or_default() };
        let last = out.last().map(|i| usize::from(*i));
        let stopped = k > 0 && parts[k - 1].stop;
        let same = last.filter(|i| !stopped && list[*i] == yarn);
        let known = || list.iter().enumerate().position(|(i, y)| *y == yarn && (!stopped || last != Some(i)));
        out.push(same.or_else(known).unwrap_or_else(|| {
            list.push(yarn);
            list.len() - 1
        }) as u16);
    }
    (list, out)
}

fn number(size: &Option<Size>) -> f64 {
    size.as_ref().and_then(Size::value).unwrap_or(0.0)
}

fn line(d: &str) -> Option<Drawn> {
    parse(d, Matrix::scale(1.0, 1.0)).ok()?.into_iter().next().filter(|p| !p.segs.is_empty())
}

fn end(p: &Drawn) -> Point {
    p.segs.last().map_or(p.start, Seg::end)
}

/// Its tag, outlines and settings. `None`: only stitches.
fn shape(part: &Part, cut: [bool; 2], notes: &mut Notes) -> Option<(u8, Shape)> {
    let o = part.object;
    let plain = Stitch::default();
    let s = o.stitch.as_ref().unwrap_or(&plain);
    let under = match &o.underlay {
        Some(Underlays::List(l)) => l.as_slice(),
        _ => &[],
    };
    let (tag, mut shape) = match o.kind {
        ObjectKind::Satin => (COLUMN, column(part, s, under, notes)?),
        ObjectKind::Fill => (AREA, area(part, s, under, notes)?),
        ObjectKind::Run => (LINE, run(o, s, notes)?),
        _ => return None,
    };
    notes.only_sewn(o, s.push_mm.is_some_and(|v| v != 0.0), "push compensation is in the stitches, but the file has no known setting for it");
    notes.only_sewn(o, s.pattern.as_ref().is_some_and(|p| p != "parallel" && p != "plain"), "the pattern of a satin or fill has no counterpart, so it is sewn plain");
    for ((at, wanted), cut) in [(at::LOCK_START, &s.lock_start), (at::LOCK_END, &s.lock_end)].into_iter().zip(cut) {
        shape.settings.0[at] = u8::from(cut && wanted.as_deref() != Some("none"));
    }
    Some((tag, shape))
}

/// The nodes of a line, each with both of its handles or with none. A closed one ends where it starts.
fn outline(d: &Drawn) -> Vec<Node> {
    let mut out: Vec<(Point, Point, Point)> = vec![(d.start, d.start, d.start)];
    let close = (d.closed && end(d) != d.start).then_some(Seg::Line(d.start));
    for s in d.segs.iter().copied().chain(close) {
        let last = out.last_mut().expect("starts with one");
        match s {
            Seg::Line(p) if p == last.1 => {}
            Seg::Line(p) => out.push((p, p, p)),
            Seg::Curve(a, b, p) => {
                last.2 = a;
                out.push((b, p, p));
            }
        }
    }
    let n = out.len();
    // Around the start of a ring it can be as smooth as anywhere else.
    let ring = n > 2 && out[0].1 == out[n - 1].1;
    let turn = |i: usize| {
        let (before, after) = (if i == 0 && ring { out[n - 1].0 } else { out[i].0 }, if i + 1 == n && ring { out[0].2 } else { out[i].2 });
        let (u, v) = ([0, 1].map(|k| out[i].1[k] - before[k]), [0, 1].map(|k| after[k] - out[i].1[k]));
        let long = u[0].hypot(u[1]) * v[0].hypot(v[1]);
        long < 1e-9 || (u[0] * v[1] - u[1] * v[0]).abs() > 0.02 * long || u[0] * v[0] + u[1] * v[1] < 0.0
    };
    let node = |i: usize| {
        let (before, at, after) = out[i];
        let handles = (before != at || after != at).then(|| [tenths(before), tenths(after)]);
        // Without handles nearly all nodes in the samples say 0, on corners too.
        Node { corner: handles.is_some() && turn(i), at: tenths(at), handles }
    };
    (0..n).map(node).collect()
}

/// How far along a line a point lies, as a share.
fn share(p: Point, line: &[Point]) -> f32 {
    let full = length(line);
    if full > 0.0 { (along(p, line) / full).clamp(0.0, 1.0) as f32 } else { 0.0 }
}

fn satin_pattern() -> (String, Vec<f32>) {
    ("Satin".into(), vec![])
}

/// The kinds of underlay as the setting has them, and its numbers.
fn underlay(o: &Object, under: &[Underlay], settings: &mut Settings, notes: &mut Notes) {
    let has = |kind| under.iter().any(|u| u.kind == kind);
    let (center, edge, zigzag, rows) = (has(UnderlayKind::Center), has(UnderlayKind::Edge), has(UnderlayKind::Zigzag), has(UnderlayKind::Rows));
    let fill = o.kind == ObjectKind::Fill;
    // Chroma sews a zigzag without a center line up to the edges, where it would show.
    let set_back = under.iter().any(|u| u.kind == UnderlayKind::Zigzag && u.inset_mm.is_some_and(|v| v > 0.2));
    settings.0[at::UNDERLAY] = match () {
        _ if under.is_empty() => UNDER_NONE,
        _ if fill => UNDER_ROWS,
        _ if zigzag && !center && !set_back => UNDER_ZIGZAG,
        _ => UNDER_CENTER_ZIGZAG,
    };
    let across = |u: &Underlay| (u.angle_deg.unwrap_or(0.0) - o.stitch.as_ref().and_then(|s| s.angle_deg).unwrap_or(0.0)).rem_euclid(180.0);
    let same = match () {
        _ if under.is_empty() => true,
        _ if fill => rows && under.len() == 1 && (across(&under[0]) - 90.0).abs() < 5.0,
        _ => !edge && (zigzag && center || zigzag && under.iter().all(|u| u.inset_mm.unwrap_or(0.0) < 0.1)),
    };
    notes.only_sewn(o, !same, UNDERLAY);
    if let Some(v) = under.iter().find_map(|u| u.inset_mm) {
        settings.set(at::UNDER_INSET, (v * 10.0) as f32);
    }
    if let Some(v) = under.iter().find_map(|u| u.length_mm) {
        settings.set(at::UNDER_STITCH, (v * 10.0) as f32);
    }
    if let Some(u) = under.iter().find(|u| u.kind == UnderlayKind::Rows) {
        settings.set(at::UNDER_ROWS, (number(&u.spacing_mm).max(0.1) * 20.0) as f32);
    }
    if let Some(v) = under.iter().filter(|u| u.kind == UnderlayKind::Zigzag).find_map(|u| u.spacing_mm.as_ref()?.value()) {
        settings.set(at::UNDER_ZIGZAG, (v.max(0.1) * 10.0) as f32);
    }
}

/// A corner, not a bend in a curve: about 30 degrees.
const SHARP: f64 = 0.5;

/// Along a line, this far away on both sides.
fn band(d: &Drawn, away: [f64; 2]) -> Option<[Drawn; 2]> {
    let mut p = d.points();
    p.dedup_by(|a, b| (a[0] - b[0]).hypot(a[1] - b[1]) < 1e-6);
    let n = p.len();
    if n < 2 {
        return None;
    }
    let way = |i: usize| {
        let (a, b) = (p[i], p[i + 1]);
        let l = (b[0] - a[0]).hypot(b[1] - a[1]);
        [(b[0] - a[0]) / l, (b[1] - a[1]) / l]
    };
    // Both sides get the same number of points. In a sharp corner the outer side goes around it, and the inner side waits in its corner.
    let side = |far: f64| {
        let mut points: Vec<Point> = vec![];
        for (i, at) in p.iter().enumerate() {
            let before = if i > 0 { way(i - 1) } else if d.closed { way(n - 2) } else { way(0) };
            let after = if i + 1 < n { way(i) } else if d.closed { way(0) } else { way(n - 2) };
            let bend = (before[0] * after[1] - before[1] * after[0]).atan2(before[0] * after[0] + before[1] * after[1]);
            let steps = if bend.abs() < SHARP { 0 } else { (bend.abs() / 0.2).ceil() as usize };
            let from = before[1].atan2(before[0]);
            if steps > 0 && (bend > 0.0) == (far > 0.0) {
                points.extend((0..=steps).map(|k| from + bend * k as f64 / steps as f64).map(|t| [at[0] + t.sin() * far, at[1] - t.cos() * far]));
            } else {
                let sum = [before[0] + after[0], before[1] + after[1]];
                let l = sum[0].hypot(sum[1]).max(0.5);
                let corner = [at[0] + sum[1] / l * far * 2.0 / l, at[1] - sum[0] / l * far * 2.0 / l];
                points.extend(std::iter::repeat_n(corner, steps + 1));
            }
            if i == 0 && d.closed {
                points.drain(..steps); // that corner comes at the end
            }
        }
        Drawn { start: points[0], segs: points[1..].iter().map(|p| Seg::Line(*p)).collect(), closed: d.closed }
    };
    Some([side(away[0]), side(-away[1])])
}

/// The places on both sides that belong together, for sides that were drawn point by point: only those without which walking evenly would
/// be more than a little off.
fn together(a: &Drawn, b: &Drawn) -> Vec<[f32; 2]> {
    let far = |d: &Drawn| {
        let line = d.points();
        let full = length(&line).max(1e-9);
        let mut sum = 0.0;
        let steps = line.windows(2).map(|w| {
            sum += length(w);
            sum / full
        });
        (std::iter::once(0.0).chain(steps).collect::<Vec<f64>>(), full)
    };
    let ((p, long), (q, wide)) = (far(a), far(b));
    let last = p.len().min(q.len()) - 1;
    let mut keep = vec![];
    let mut todo = vec![(0, last)];
    while let Some((from, to)) = todo.pop() {
        let off = |i: usize| {
            let t = if p[to] > p[from] { (p[i] - p[from]) / (p[to] - p[from]) } else { 0.5 };
            (q[from] + (q[to] - q[from]) * t - q[i]).abs() * wide.max(long)
        };
        if let Some(i) = (from + 1..to).max_by(|x, y| off(*x).total_cmp(&off(*y))).filter(|i| off(*i) > 0.1) {
            keep.push(i);
            todo.extend([(from, i), (i, to)]);
        }
    }
    keep.sort_unstable();
    keep.into_iter().map(|i| [p[i] as f32, q[i] as f32]).collect()
}

fn column(part: &Part, s: &Stitch, under: &[Underlay], notes: &mut Notes) -> Option<Shape> {
    let o = part.object;
    let mut rungs = o.rungs.clone();
    // No setting for pull compensation was found; the stitches always end on the outline. So the sides move out.
    let pull = s.pull_mm.unwrap_or_default();
    let more = s.pull_percent.unwrap_or_default().map(|p| p / 100.0);
    let pulled = pull.iter().chain(&more).any(|v| v.abs() > 1e-6);
    notes.only_sewn(o, pulled, "pull compensation has no known setting; the sides of these satins are farther apart instead");
    // A line with a width: which points of its two sides belong together is known from the start.
    let mut known = None;
    let [mut a, mut b] = if let Some(r) = &o.rails {
        let sides = [line(&r[0])?, line(&r[1])?];
        match moved(&[sides[0].text(), sides[1].text()], &rungs, |wide| [0, 1].map(|i| pull[i] + more[i] * wide)).filter(|_| pulled) {
            Some((sides, lines)) => {
                rungs = lines;
                [line(&sides[0])?, line(&sides[1])?]
            }
            None => sides,
        }
    } else {
        let wide = o.width_mm?;
        let two = band(&line(o.center.as_ref()?)?, [0, 1].map(|i| (wide / 2.0 + pull[i] + more[i] * wide).max(0.02)))?;
        known = Some(together(&two[0], &two[1]));
        two
    };
    if a.closed && b.closed {
        // Both start at the same line across, and end there.
        (a, b) = paired(&a, &b, &rungs, true);
        for side in [&mut a, &mut b] {
            if end(side) != side.start {
                side.segs.push(Seg::Line(side.start));
            }
            side.closed = false;
        }
    }
    // The first side starts where the first stitch is. If the last one is there too, the program goes there and back; files say so with 0 at the end.
    let far = |p: Point, q: Point| (p[0] - q[0]).hypot(p[1] - q[1]);
    let wide = (0..=20).map(|k| f64::from(k) / 20.0).map(|t| far(place(&a, t), place(&b, t))).fold(0.0, f64::max);
    let near = |n: &Point| [&a, &b].iter().any(|s| s.points().windows(2).any(|w| off(*n, [w[0], w[1]]) <= wide));
    // What comes before it on the way from the last object isn't the start.
    let first = part.needles.iter().map(|n| n.at).find(near).unwrap_or(part.needles[0].at);
    let last = part.needles[part.needles.len() - 1].at;
    if far(first, end(&a)).min(far(first, end(&b))) < far(first, a.start).min(far(first, b.start)) {
        (a, b) = (a.reversed(), b.reversed());
        known = known.map(|k| k.into_iter().rev().map(|l| l.map(|t| 1.0 - t)).collect());
    }
    if far(first, b.start) < far(first, a.start) {
        (a, b) = (b, a);
        rungs.iter_mut().for_each(|r| r.reverse());
        known.iter_mut().flatten().for_each(|l| l.reverse());
    }
    let (p, q) = (a.points(), b.points());
    let mut lines = known.unwrap_or_else(|| rungs.iter().map(|r| [share(r[0], &p), share(r[1], &q)]).collect());
    lines.sort_by(|x, y| x[0].total_cmp(&y[0]).then(x[1].total_cmp(&y[1])));
    let mut kept = vec![[0.0f32; 2]];
    for l in lines {
        // The first one is at the start, and none at the end; lines that cross each other can't both be right.
        let last = kept[kept.len() - 1];
        if l[0] >= last[0] && l[1] >= last[1] && l[0] + l[1] - last[0] - last[1] > 0.004 && l[0] + l[1] < 1.996 {
            kept.push(l);
        }
    }
    let away = |line: &[Point]| line.windows(2).map(|w| off(last, [w[0], w[1]])).fold(f64::MAX, f64::min);
    let closer = away(&q) <= away(&p);
    let mut settings = Settings::new(false);
    settings.set(at::DENSITY, (number(&s.spacing_mm) * 10.0) as f32);
    settings.0[at::SHORT] = u8::from(s.short_stitch_inset != Some(0.0));
    underlay(o, under, &mut settings, notes);
    notes.only_sewn(o, s.split_mm.is_some(), "long satin stitches are split in the stitches, but the file has no known setting for it");
    notes.only_sewn(o, s.spacing_end_mm.is_some_and(|e| (e - number(&s.spacing_mm)).abs() > 1e-3), CHANGES);
    Some(Shape {
        outlines: vec![outline(&a), outline(&b)],
        lines: kept.into_iter().map(|[a, b]| (Place(0, a), Place(1, b), 1)).collect(),
        start: Place(0, end_or(first, &p, wide)),
        end: if closer { Place(1, end_or(last, &q, wide)) } else { Place(0, end_or(last, &p, wide)) },
        settings,
        pattern: satin_pattern(),
        guide: vec![],
    })
}

/// The point at a share of the way along a side.
fn place(side: &Drawn, t: f64) -> Point {
    let line = side.points();
    plugin_common::geometry::at(t * length(&line), &line)
}

/// Where on a side a stitch is. Nearly always that is exactly its start or its end, and in between only where the stitch is farther from
/// both than the satin is wide.
fn end_or(stitch: Point, line: &[Point], wide: f64) -> f32 {
    let far = |p: Point| (p[0] - stitch[0]).hypot(p[1] - stitch[1]);
    let (start, end) = (far(line[0]), far(line[line.len() - 1]));
    if start.min(end) > wide + 0.5 {
        return share(stitch, line);
    }
    if end <= start { 1.0 } else { 0.0 }
}

const CHANGES: &str = "a spacing that changes on the way is in the stitches; the setting has one number";

fn area(part: &Part, s: &Stitch, under: &[Underlay], notes: &mut Notes) -> Option<Shape> {
    let o = part.object;
    let closed = |d: &String| line(d).map(|p| Drawn { closed: true, ..p });
    let area = o.areas.first()?;
    let drawn: Vec<Drawn> = std::iter::once(closed(&area.outline)?).chain(area.holes.iter().filter_map(closed)).collect();
    let rings: Vec<Vec<Point>> = drawn.iter().map(Drawn::points).collect();
    let angle = s.angle_deg.unwrap_or(0.0);
    let mut settings = Settings::new(true);
    let start = number(&s.spacing_mm);
    // the distance that takes as many rows
    let even = s.spacing_end_mm.filter(|e| (e - start).abs() > 1e-3 && *e > 0.0 && start > 0.0).map(|e| (e - start) / (e / start).ln());
    settings.set(at::DENSITY, (even.unwrap_or(start) * 20.0) as f32);
    settings.set(at::LINE_STITCH, 30.0);
    settings.set(at::ROW_STITCH, (number(&s.length_mm) * 10.0) as f32);
    underlay(o, under, &mut settings, notes);
    notes.only_sewn(o, even.is_some(), CHANGES);
    // The setting is the same at both ends of a row, in tenths of a millimeter.
    let [from, to] = s.pull_mm.unwrap_or_default().map(|p| p * 10.0);
    let tenths = ((from + to) / 2.0).round().clamp(0.0, 20.0);
    settings.0[at::PULL] = tenths as u8;
    let other = [from, to].iter().any(|p| (p - tenths).abs() > 0.1) || s.pull_percent.is_some_and(|p| p != [0.0; 2]);
    notes.only_sewn(o, other, "the pull compensation of a fill is in the stitches, but Chroma's setting next to them means a slightly different one");
    let place = |p: Point| {
        let off = |r: &Vec<Point>| r.windows(2).map(|w| off(p, [w[0], w[1]])).fold(f64::MAX, f64::min);
        let k = (0..rings.len()).min_by(|a, b| off(&rings[*a]).total_cmp(&off(&rings[*b]))).unwrap_or(0);
        Place(k as u16, share(p, &rings[k]))
    };
    // Only what lies on top has to do with where the program starts: the underlay goes there by itself.
    let ends = [o.entry.unwrap_or(part.needles[0].at), o.exit.unwrap_or(part.needles[part.needles.len() - 1].at)].map(place);
    Some(Shape {
        outlines: drawn.iter().map(outline).collect(),
        lines: vec![across(&rings[0], angle)],
        start: ends[0],
        end: ends[1],
        settings,
        // the number: how much farther along every row starts, in percent of a stitch
        pattern: ("Tatami".into(), vec![(100.0 / f64::from(s.stagger.unwrap_or(4).max(1))) as f32]),
        guide: o.guide.as_ref().and_then(|d| line(d)).map(|d| outline(&d)).unwrap_or_default(),
    })
}

fn off(p: Point, [a, b]: [Point; 2]) -> f64 {
    let d = [b[0] - a[0], b[1] - a[1]];
    let square = d[0] * d[0] + d[1] * d[1];
    let t = if square > 0.0 { (((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1]) / square).clamp(0.0, 1.0) } else { 0.0 };
    (a[0] + t * d[0] - p[0]).hypot(a[1] + t * d[1] - p[1])
}

/// The line that says which way the rows go: from edge to edge at this angle, near the middle and where it is long.
fn across(ring: &[Point], angle: f64) -> (Place, Place, u8) {
    let (sin, cos) = (-angle.to_radians()).sin_cos();
    let turned: Vec<Point> = ring.iter().map(|p| [p[0] * cos + p[1] * sin, p[1] * cos - p[0] * sin]).collect();
    let (low, high) = turned.iter().fold((f64::MAX, f64::MIN), |(l, h), p| (l.min(p[1]), h.max(p[1])));
    let mut best = (0.0, [ring[0], ring[ring.len() / 2]]);
    for k in 1..20 {
        let t = f64::from(k) / 20.0 + 1e-4; // not exactly through corners
        let y = low + (high - low) * t;
        let hits: Vec<Point> = turned.windows(2).filter(|w| (w[0][1] > y) != (w[1][1] > y)).map(|w| {
            let u = (y - w[0][1]) / (w[1][1] - w[0][1]);
            [w[0][0] + u * (w[1][0] - w[0][0]), y]
        }).collect();
        let (from, to) = hits.iter().fold((f64::MAX, f64::MIN), |(l, h), p| (l.min(p[0]), h.max(p[0])));
        let good = (to - from) * (1.0 - (t - 0.5).abs());
        if good > best.0 {
            best = (good, [from, to].map(|x| [x * cos - y * sin, x * sin + y * cos]));
        }
    }
    let [a, b] = best.1.map(|p| Place(0, share(p, ring)));
    (a, b, 1)
}

fn run(o: &Object, s: &Stitch, notes: &mut Notes) -> Option<Shape> {
    let d = line(o.path.as_ref()?)?;
    let mut settings = Settings::new(false);
    settings.set(at::LINE_STITCH, (number(&s.length_mm) * 10.0) as f32);
    settings.set(at::DENSITY, 4.0);
    // The usual one for lines is the same as for satins; a line doesn't have any.
    settings.0[at::UNDERLAY] = UNDER_CENTER_ZIGZAG;
    notes.only_sewn(o, s.bean.unwrap_or(0) > 0 || s.repeats.unwrap_or(1) > 1, "lines that are sewn more than once are so in the stitches, but the file has no known setting for it");
    Some(Shape { outlines: vec![outline(&d)], lines: vec![], start: Place(0, 0.0), end: Place(0, 1.0), settings, pattern: satin_pattern(), guide: vec![] })
}
