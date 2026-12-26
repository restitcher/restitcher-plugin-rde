//! From what is in the file to the embroidery intent format.
//!
//! Chroma's own settings aren't known, so what an object is and how dense it is comes from its outlines and its stitches together. Where the
//! limits below come from: about 19,000 objects in 127 designs.

use crate::across::directions;
use crate::file::{Design, Node, Object as Source, COLUMN, LINE};
use crate::pack::{TRIPLE, TWICE, UNDER_CENTER, UNDER_CENTER_ZIGZAG, UNDER_EDGE, UNDER_NONE, UNDER_ROWS, UNDER_WIDE_ROWS, UNDER_ZIGZAG};
use crate::pieces::{in_order, pieces, Piece};
use crate::shape::{between, distance, drawn, is_closed, nest, reversed, share, sides_of_column, to_path, Shape};
use crate::thread::{self, Column};
use embroidery_intent::{After, Area, Document, Object, ObjectKind, Point, Severity, Size, Stitch, Thread, Underlay, UnderlayKind, Underlays, Warning};
use plugin_common::geometry::{along, at as on, length, parse, Matrix};
use plugin_common::pairs::needed;
use serde_json::json;

/// Fewer needle points than this don't make an object.
pub const FEWEST: usize = 4;
/// From this part of its stitches on, an object is a satin. The others are underlay and the way there.
const SATIN: f64 = 0.25;
/// Stitches this parallel are the rows of a fill.
const PARALLEL: f64 = 0.6;
/// An outline with less than this part of the stitches is a detail or a hole, not the shape that is sewn.
const HELD: f64 = 0.15;
/// One that lies in no other is a shape with this part of the stitches that its size calls for.
const ENOUGH: f64 = 0.4;
/// In a hole lies at most this much thread, compared with around it. The machine does cross holes, so it isn't zero.
const HOLE: f64 = 0.25;
/// A shape with thread on less of it than this isn't what was sewn.
const SEWN: f64 = 0.8;
/// With less than this part of the thread a fill needs, a shape was only outlined.
const FILLED: f64 = 0.25;
const USUAL_ROWS: f64 = 0.25;
/// This much of a fill's thread is in its rows, the rest is underlay and travel.
const IN_ROWS: f64 = 0.68;
/// Chroma lets neighbors overlap. Without that, a program that sews exactly to the edge leaves gaps.
const OVERLAP: f64 = 0.2;
/// How far a ragged edge is outside of the shape, on average.
const RAGGED: f64 = 0.6;

/// In mm: a longer thread between two objects would have to be cut by hand, so it is not kept, even if the file has no cut there.
const LONG: f64 = 12.0;
/// In mm: a longer thread inside of an object is a way to somewhere else.
const ONE_STITCH: f64 = 7.0;

pub fn document(design: &Design) -> Result<Document, String> {
    let mut out = Out { design, doc: Document::design("rde"), objects: vec![], unknown_threads: 0 };
    out.doc.source.app = Some("Chroma".into());
    let mut short = 0;
    let mut before: Option<(&Source, usize)> = None; // with how many objects there were
    // One that is left out can end with a cut.
    let mut cut = false;
    let mut not_understood = 0;
    for (n, o) in design.objects.iter().enumerate() {
        if o.stitches.len() < FEWEST {
            short += u32::from(!o.stitches.is_empty() || o.word.is_some() && o.tag != LINE);
            cut |= o.is_cut();
            continue;
        }
        let from = out.objects.len();
        out.add(o);
        if out.objects.len() == from {
            // Its outline makes no sense: then its stitches have to do.
            out.add(&Source { outlines: vec![], lines: vec![], fill: None, guide: vec![], ..o.clone() });
        }
        let made = out.objects.len() - from;
        if made == 0 {
            not_understood += 1;
            cut |= o.is_cut();
            continue;
        }
        let group = o.word.map(|w| format!("w{w}")).or((made > 1).then(|| format!("g{}", n + 1)));
        out.objects[from..].iter_mut().for_each(|part| part.group = group.clone());
        if let Some((last, end)) = before {
            if last.thread == o.thread && (cut || last.is_cut()) {
                out.objects[end - 1].after = Some(After::Trim);
            } else if last.thread == o.thread {
                // Without a cut Chroma sews on with the next object.
                let there = [last.stitches[last.stitches.len() - 1], o.stitches[0]];
                if out.way(end - 1, from, there).is_some_and(|far| far <= LONG) {
                    out.objects[end - 1].after = Some(After::Jump);
                }
            }
        }
        before = Some((o, out.objects.len()));
        cut = false;
    }
    if out.objects.is_empty() {
        return Err("there is nothing in this design that can be sewn".into());
    }
    let traced = out.objects.iter().filter(|o| o.guessed.iter().any(|g| g == "rails" || g == "path")).count() as u32;
    let guessed = out.objects.iter().filter(|o| matches!(o.underlay, Some(Underlays::Auto(_)))).count() as u32;
    out.warn(Severity::Lost, "underlay-unknown", "the underlay of these shapes can't be read; the next program chooses its own", guessed);
    out.warn(Severity::Changed, "shape-from-stitches", "the edges of these satins and lines come from their stitches", traced);
    out.warn(Severity::Lost, "too-few-stitches", "objects with less than four stitches were left out", short);
    out.warn(Severity::Lost, "object-unreadable", "objects that can't be read were left out", design.unreadable + not_understood);
    let unknown = out.unknown_threads;
    out.warn(Severity::Changed, "color-unknown", "the thread isn't in the file's list; black is used", unknown);
    // No `hoop_center`, wherever it was drawn: Chroma puts every design in the middle when it is sewn.
    out.doc.objects = Some(out.objects);
    Ok(out.doc)
}

struct Out<'a> {
    design: &'a Design,
    doc: Document,
    objects: Vec<Object>,
    unknown_threads: u32,
}

impl Out<'_> {
    fn warn(&mut self, severity: Severity, code: &str, text: &str, count: u32) {
        if count > 0 {
            self.doc.warnings.push(Warning { count: Some(count), ..Warning::new(code, severity, None, text) });
        }
    }

    fn push(&mut self, from: &Source, kind: ObjectKind, mut o: Object) {
        let known = self.design.threads.get(from.thread);
        self.unknown_threads += u32::from(known.is_none());
        let id = format!("t{}", from.thread + 1);
        if !self.doc.palette.iter().any(|t| t.id == id) {
            let known = known.cloned().unwrap_or_default();
            let given = |s: String| Some(s).filter(|s| !s.is_empty());
            self.doc.palette.push(Thread {
                id: id.clone(),
                hex: given(known.hex).unwrap_or("#000000".into()),
                name: given(known.name),
                brand: given(known.brand),
                code: given(known.code),
            });
        }
        let name = Some(from.name.clone()).filter(|n| !n.is_empty());
        let angle = o.stitch.as_ref().and_then(|s| s.angle_deg).unwrap_or(0.0);
        let known = below(from, kind, angle);
        o.guessed.retain(|g| known.is_none() || g != "underlay");
        let underlay = (kind != ObjectKind::Run).then(|| known.map_or_else(|| Underlays::Auto("auto".into()), Underlays::List));
        let after = o.after.or(Some(After::Auto));
        self.objects.push(Object { id: format!("o{}", self.objects.len() + 1), name, kind, thread: Some(id), underlay, after, ..o });
    }

    fn add(&mut self, o: &Source) {
        let columns = thread::columns(&o.stitches);
        let turning: usize = columns.iter().map(|c| c.stitches).sum();
        let turns = turning as f64 >= SATIN * o.stitches.len() as f64;
        let fill = o.tag != LINE && o.fill.unwrap_or_else(|| !turns && thread::direction(&o.stitches).1 >= PARALLEL);
        let sides = sides_of_column(&o.outlines, o.is_paired(), o.stitches[0]).filter(|_| o.tag == COLUMN);
        if let (Some(sides), false) = (&sides, fill) {
            return self.column(o, sides, &columns);
        }
        if fill && !o.guide.is_empty() {
            return self.wave(o);
        }
        if let Some(parts) = pieces(&o.outlines, &o.lines).filter(|_| !fill && o.tag == COLUMN) {
            return self.taken_apart(o, in_order(parts, &o.stitches));
        }
        if (!fill || o.outlines.is_empty()) && turns && self.zigzags(o, &columns) {
            return;
        }
        if o.outlines.is_empty() {
            let line = thread::simpler(&o.stitches, 0.08);
            return self.line(o, points(&line), &["type", "path", "stitch.length_mm"]);
        }
        if o.tag == LINE {
            let several = o.outlines.iter().filter(|l| l.len() > 1).count() > 1;
            if several && o.stitches.windows(2).all(|w| distance(w[0], w[1]) < ONE_STITCH) {
                // Chroma goes back along lines it has sewn to get to the next one. As lines of their own they would have to be cut apart.
                return self.line(o, points(&thread::simpler(&o.stitches, 0.08)), &["path", "stitch.length_mm"]);
            }
            for l in o.outlines.iter().filter(|l| l.len() > 1) {
                // The way it was drawn is not always the way it is sewn.
                let turned = o.outlines.len() == 1 && distance(l[0].at, o.stitches[0]) > distance(l[l.len() - 1].at, o.stitches[0]) + 0.1;
                self.line(o, if turned { curve(&reversed(l)) } else { curve(l) }, &["stitch.length_mm"]);
            }
            return;
        }
        let shapes = match sides {
            Some(sides) => vec![between(&sides)],
            None => o.outlines.iter().cloned().map(Shape::new).collect(),
        };
        // What is sewn counts more than an outline that is hardly filled: a stem can be sewn thinner than it is drawn.
        if turning > 0 && thread::sewn_part(&shapes, &o.stitches) < SEWN && self.zigzags(o, &columns) {
            return;
        }
        self.outlined(o, shapes);
    }

    /// A satin with its two sides from the file.
    fn column(&mut self, o: &Source, sides: &[Vec<Node>; 2], columns: &[Column]) {
        // The underlay can zigzag too, with fewer stitches. For a short satin: twice across for every step along the side.
        let main = columns.iter().max_by_key(|c| c.stitches);
        let [a, b] = sides.each_ref().map(|s| drawn(s));
        let pull = pull(o, &[a.clone(), b.clone()]);
        // The thread goes past the sides too.
        let covered = || between(sides).area + pull[0] * length(&a) + pull[1] * length(&b);
        let spacing = main.and_then(Column::spacing).unwrap_or_else(|| 2.0 * covered() / thread::used(&o.stitches).max(0.1)).clamp(0.1, 5.0);
        // Where a wide satin is split, the only stitches from side to side are the underlay. Only then the setting is better than the stitches:
        // in petals and other fans Chroma sews much less than it says.
        let split = main.is_some_and(|c| c.stitches * 3 < o.stitches.len());
        let spacing = o.settings.density.filter(|d| split && spacing > 2.0 * d).unwrap_or(spacing);
        let rungs = directions(&o.stitches, [&a, &b]).into_iter().map(|r| r.map(|p| p.map(|v| round(v, 4)))).collect();
        let from = self.objects.len();
        self.satin(o, [curve(&sides[0]), curve(&sides[1])], rungs, Some(spacing), &["rungs", "stitch.spacing_mm", "underlay"]);
        self.pulled(from, pull);
    }

    /// Satins without sides in the file, read from the stitches, and the lines between them. `false` if there are no satins.
    fn zigzags(&mut self, o: &Source, columns: &[Column]) -> bool {
        let real: Vec<&Column> = columns.iter().filter(|c| c.is_real()).collect();
        let real: Vec<&Column> = real.iter().filter(|c| !c.is_under(&real)).copied().collect();
        let mut lines = thread::between_columns(&o.stitches, &real).into_iter().peekable();
        let mut line = |out: &mut Self, before: usize| {
            while let Some((_, points)) = lines.next_if(|l| l.0 < before) {
                out.line(o, self::points(&thread::simpler(&points, 0.08)), &["type", "path", "stitch.length_mm"]);
            }
        };
        for c in &real {
            line(self, c.from);
            // The sides come from the stitches in pairs, and are not always walked evenly.
            let sides = [0, 1].map(|k| points(&c.sides[k]));
            let [a, b] = sides.each_ref().map(|d| parse(d, Matrix::scale(1.0, 1.0)).ok().and_then(|p| p.into_iter().next()));
            let rungs = a.zip(b).map_or(vec![], |(a, b)| needed(&a, &b, false));
            self.satin(o, sides, rungs, c.spacing(), &["type", "rails", "rungs", "stitch.spacing_mm", "underlay"]);
        }
        if !real.is_empty() {
            line(self, usize::MAX);
        }
        !real.is_empty()
    }

    fn satin(&mut self, o: &Source, rails: [String; 2], rungs: Vec<[Point; 2]>, spacing: Option<f64>, guessed: &[&str]) {
        let rungs = up_to(&rails, rungs);
        let known = |g: &&&str| (spacing.is_some() || !g.starts_with("stitch")) && (!rungs.is_empty() || **g != "rungs");
        self.push(o, ObjectKind::Satin, Object {
            rails: Some(rails),
            rungs: rungs.clone(),
            stitch: spacing.map(|v| Stitch { spacing_mm: Some(Size::Fixed(round(v, 2).max(0.01))), ..Default::default() }),
            guessed: guessed.iter().filter(known).map(|s| s.to_string()).collect(),
            ..Default::default()
        });
    }

    /// A shape whose columns are all known from the file.
    fn taken_apart(&mut self, o: &Source, parts: Vec<Piece>) {
        for p in parts {
            let pull = pull(o, &p.sides);
            let from = self.objects.len();
            let sides = p.sides.each_ref().map(|s| thread::simpler(s, 0.01));
            let rungs = in_line(&sides, p.rungs).iter().map(|r| r.map(|p| p.map(|v| round(v, 4)))).collect();
            let sides = sides.each_ref().map(|s| points(s));
            self.satin(o, sides, rungs, o.settings.density, &["underlay"]);
            self.pulled(from, pull);
        }
    }

    fn pulled(&mut self, from: usize, pull: [f64; 2]) {
        for o in &mut self.objects[from..] {
            o.stitch.get_or_insert_default().pull_mm = Some(pull).filter(|p| *p != [0.0; 2]);
        }
    }

    /// A fill whose rows follow a line. Its stitches are one line, and that is what other programs sew.
    fn wave(&mut self, o: &Source) {
        let from = self.objects.len();
        self.line(o, points(&thread::simpler(&o.stitches, 0.02)), &["path", "stitch.length_mm"]);
        let mut finished: Vec<Object> = self.objects.drain(from..).collect();
        finished.iter_mut().for_each(|l| l.id += "-lines");
        let shapes = nest(o.outlines.iter().cloned().map(Shape::new).collect());
        let areas = shapes.iter().map(|f| Area { outline: ring(&f.outline.nodes), holes: f.holes.iter().map(|h| ring(&h.nodes)).collect() }).collect();
        let s = &o.settings;
        self.push(o, ObjectKind::Fill, Object {
            areas,
            guide: Some(curve(&o.guide)),
            objects: Some(finished),
            stitch: Some(Stitch {
                spacing_mm: s.density.map(|v| Size::Fixed(round(v / 2.0, 3))),
                length_mm: s.row_stitch.map(|v| Size::Fixed(round(v, 2))),
                ..Default::default()
            }),
            entry: Some(o.stitches[0].map(|v| round(v, 4))),
            exit: Some(o.stitches[o.stitches.len() - 1].map(|v| round(v, 4))),
            ..Default::default()
        });
    }

    /// How far it is between two objects without a cut between them, or `None` if they don't end and start where they do in the file.
    fn way(&self, one: usize, next: usize, [end, start]: [Point; 2]) -> Option<f64> {
        const AWAY: f64 = 1.0;
        let ends = |o: &Object, last: bool| -> Vec<Point> {
            // Sewn there and back, it ends where it starts.
            let last = last && !o.stitch.as_ref().and_then(|s| s.repeats).is_some_and(|n| n % 2 == 0);
            let line = |d: &String| Some(parse(d, Matrix::scale(1.0, 1.0)).ok()?.first()?.points());
            let end = |l: Vec<Point>| if last { l.last().copied() } else { l.first().copied() };
            o.rails.iter().flatten().chain(&o.path).filter_map(line).filter_map(end).collect()
        };
        let place = |k: usize, last: bool, p: Point| {
            let o = &self.objects[k];
            let given = if last { o.exit } else { o.entry };
            let q = given.or_else(|| match ends(o, last).as_slice() {
                // on a satin's end any place will do
                [a, b] => {
                    let end = [*a, *b];
                    Some(if distance(*a, *b) > 1e-6 { on(along(p, &end), &end) } else { *a })
                }
                all => all.first().copied(),
            })?;
            (distance(q, p) <= AWAY).then_some(q)
        };
        Some(distance(place(one, true, end)?, place(next, false, start)?))
    }

    fn line(&mut self, o: &Source, path: String, guessed: &[&str]) {
        let length = round(thread::line_stitch(&o.stitches), 1);
        let again = (o.tag == LINE).then_some(o.settings.again);
        let repeats = again.filter(|a| *a == TWICE).map(|_| 2);
        let bean = again.filter(|a| *a == TRIPLE).map(|_| 1);
        self.push(o, ObjectKind::Run, Object {
            path: Some(path),
            stitch: Some(Stitch { length_mm: Some(Size::Fixed(length)), repeats, bean, ..Default::default() }),
            guessed: guessed.iter().map(|s| s.to_string()).collect(),
            ..Default::default()
        });
    }

    fn outlined(&mut self, o: &Source, all: Vec<Shape>) {
        let sewn = &o.stitches;
        let Parts { mut shapes, holes, mut details } = parts(all, sewn);
        let area = shapes.iter().map(|s| s.area).sum::<f64>() - holes.iter().map(|s| s.area).sum::<f64>();
        let used = thread::used(sewn);
        shapes.extend(holes);
        // Rows far apart hold down the cloth under a whole design; that is a fill too.
        let rows = o.settings.density.filter(|_| o.fill == Some(true)).map_or(USUAL_ROWS, |d| (d / 2.0).max(USUAL_ROWS));
        if area > 0.5 && used / (area / rows) < FILLED {
            details = shapes.into_iter().chain(details).collect();
            shapes = vec![];
        }
        let length = thread::row_stitch(sewn).map(|v| Size::Fixed(round(v, 1)));
        // The file has the distance to the next row but one.
        let known = o.settings.density.filter(|_| o.fill == Some(true)).map(|v| Size::Fixed(round(v / 2.0, 3)));
        let measured_spacing = known.is_none();
        let spacing = known.or((area > 0.5 && used > 0.5).then(|| Size::Fixed(round((area / (used * IN_ROWS)).clamp(0.15, 1.5), 2))));
        let measured = [("type", o.fill != Some(true)), ("stitch.angle_deg", true), ("stitch.spacing_mm", measured_spacing && spacing.is_some()),
                        ("stitch.length_mm", length.is_some()), ("underlay", true)];
        let guessed: Vec<String> = measured.iter().filter(|m| m.1).map(|m| m.0.to_string()).collect();
        let angle = round(thread::direction(sewn).0, 1) % 180.0;
        let filled: Vec<_> = nest(shapes).into_iter().filter(|f| f.outline.nodes.len() > 1).collect();
        let only = filled.len() == 1;
        let beyond = (o.settings.underlay.is_some() && o.fill == Some(true)).then(|| f64::from(o.settings.pull.min(20)) / 10.0 + if o.settings.ragged { RAGGED } else { 0.0 });
        for f in filled {
            // Where Chroma starts and ends is not a setting: it is the first and the last stitch on the shape.
            let mut on = sewn.iter().filter(|p| only || f.outline.touches(**p, 1.0));
            let ends = on.next().zip(on.next_back()).unwrap_or((&sewn[0], &sewn[sewn.len() - 1]));
            let holes = f.holes.iter().filter(|h| h.nodes.len() > 1).map(|h| ring(&h.nodes)).collect();
            // The file says how far the rows go past the edge. Without that: a little, but a stem would become much thicker.
            let expand = beyond.map_or_else(|| round(OVERLAP.min(f.outline.width() / 10.0), 2), |v| round(v, 2));
            let ink = json!({"expand_mm": expand.to_string()}).as_object().cloned().filter(|_| expand > 0.0);
            self.push(o, ObjectKind::Fill, Object {
                areas: vec![Area { outline: ring(&f.outline.nodes), holes }],
                stitch: Some(Stitch { spacing_mm: spacing.clone(), length_mm: length.clone(), angle_deg: Some(angle), pull_mm: beyond.map(|v| [round(v, 2); 2]), ..Default::default() }),
                entry: Some(ends.0.map(|v| round(v, 4))),
                exit: Some(ends.1.map(|v| round(v, 4))),
                guessed: guessed.clone(),
                ext: ink.map(|ink| ("inkstitch".to_string(), ink)).into_iter().collect(),
                ..Default::default()
            });
        }
        for d in details.iter().filter(|d| d.nodes.len() > 1) {
            self.line(o, curve(&d.nodes), &["type", "stitch.length_mm"]);
        }
    }
}

/// Lines across that agree on the way along the sides. Next to the seam of a ring, one can lie before it on one side and after it on the other;
/// then the satin would go around twice.
fn in_line(sides: &[Vec<Point>; 2], rungs: Vec<[Point; 2]>) -> Vec<[Point; 2]> {
    let full = sides.each_ref().map(|s| length(s).max(1e-9));
    let mut last = [0.0; 2];
    let on = |r: &[Point; 2]| {
        let at = [0, 1].map(|i| along(r[i], &sides[i]) / full[i]);
        let fits = (at[0] - at[1]).abs() < 0.5 && (0..2).all(|i| at[i] >= last[i] - 1e-6);
        last = if fits { at } else { last };
        fits
    };
    rungs.into_iter().filter(on).collect()
}

/// Lines across that end exactly on the sides. One that stops just short of a side makes Ink/Stitch give up on the whole design.
pub fn up_to(rails: &[String; 2], rungs: Vec<[Point; 2]>) -> Vec<[Point; 2]> {
    const SHORT: f64 = 1.0;
    let lines = rails.each_ref().map(|d| parse(d, Matrix::scale(1.0, 1.0)).ok().and_then(|p| Some(p.first()?.points())).unwrap_or_default());
    let onto = |p: Point, l: &Vec<Point>| {
        let q = if l.len() > 1 { on(along(p, l), l) } else { p };
        if (0.002..SHORT).contains(&distance(p, q)) { q.map(|v| round(v, 4)) } else { p }
    };
    rungs.into_iter().map(|[a, b]| [onto(a, &lines[0]), onto(b, &lines[1])]).collect()
}

/// The underlay as the file has it, or `None` if it doesn't say.
fn below(o: &Source, kind: ObjectKind, angle: f64) -> Option<Vec<Underlay>> {
    let u = o.settings.underlay?;
    let layer = |kind| Underlay { kind, inset_mm: None, spacing_mm: None, length_mm: None, angle_deg: None, repeats: None };
    let center = Underlay { length_mm: u.stitch, ..layer(UnderlayKind::Center) };
    let zigzag = Underlay { inset_mm: u.inset, spacing_mm: u.zigzag.map(Size::Fixed), ..layer(UnderlayKind::Zigzag) };
    let edge = Underlay { inset_mm: u.inset, length_mm: u.stitch, ..layer(UnderlayKind::Edge) };
    let across = round((angle + 90.0) % 180.0, 1);
    let rows = Underlay { inset_mm: u.inset, spacing_mm: u.rows.map(Size::Fixed), length_mm: u.stitch, angle_deg: Some(across), ..layer(UnderlayKind::Rows) };
    match (u.kind, kind) {
        (UNDER_NONE, _) => Some(vec![]),
        // A wave with the underlay of a satin has none.
        (UNDER_CENTER_ZIGZAG | UNDER_ZIGZAG, ObjectKind::Fill) if !o.guide.is_empty() => Some(vec![]),
        (UNDER_ROWS, ObjectKind::Fill) => Some(vec![rows]),
        // The line goes there, the zigzag comes back.
        (UNDER_CENTER_ZIGZAG, ObjectKind::Satin) => Some([center, zigzag].map(|u| Underlay { repeats: Some(1), ..u }).into()),
        (UNDER_ZIGZAG, ObjectKind::Satin) => Some(vec![Underlay { inset_mm: Some(0.0), repeats: Some(1), ..zigzag }]),
        // Rows are for fills.
        (UNDER_ROWS, ObjectKind::Satin) => Some(vec![]),
        (k, ObjectKind::Fill) if k & !(UNDER_EDGE | UNDER_ROWS | UNDER_WIDE_ROWS) == 0 => {
            Some([(UNDER_EDGE, edge), (UNDER_ROWS | UNDER_WIDE_ROWS, rows)].into_iter().filter(|(bit, _)| k & bit != 0).map(|(_, u)| u).collect())
        }
        // First along the edges; then a center line there and a zigzag back, or only one of them, there and back.
        (k, ObjectKind::Satin) if k & !(UNDER_EDGE | UNDER_CENTER | UNDER_CENTER_ZIGZAG | UNDER_ZIGZAG) == 0 => {
            let line = k & (UNDER_CENTER | UNDER_CENTER_ZIGZAG) != 0;
            let back = k & (UNDER_ZIGZAG | UNDER_CENTER_ZIGZAG) != 0;
            let times = if line && back { 1 } else { 2 };
            let all = [(k & UNDER_EDGE != 0, edge), (line, Underlay { repeats: Some(times), ..center }), (back, Underlay { repeats: Some(times), ..zigzag })];
            Some(all.into_iter().filter(|(on, _)| *on).map(|(_, u)| u).collect())
        }
        _ => None,
    }
}

/// How far a satin is sewn past its sides.
fn pull(o: &Source, sides: &[Vec<Point>; 2]) -> [f64; 2] {
    const ONE_SIDE: f64 = 0.4;
    if o.settings.pull != 1 {
        return [f64::from(o.settings.pull.min(20)) / 10.0; 2];
    }
    // With 1 it is only one of the sides. Which one, the needle points show: on the other one they end on the line.
    let shapes: Vec<Shape> = o.outlines.iter().cloned().map(Shape::new).collect();
    let mut beyond = [0, 0];
    for p in &o.stitches {
        let far = sides.each_ref().map(|s| to_path(*p, s));
        let inside = shapes.iter().filter(|s| s.contains(*p)).count() % 2 == 1;
        if !inside && (far[0].min(far[1]) - ONE_SIDE).abs() < 0.1 {
            beyond[usize::from(far[1] < far[0])] += 1;
        }
    }
    match beyond {
        [0, 0] => [0.0; 2],
        [a, b] if a >= b => [ONE_SIDE, 0.0],
        _ => [0.0, ONE_SIDE],
    }
}

struct Parts {
    shapes: Vec<Shape>,
    holes: Vec<Shape>,
    /// Thin things inside or next to a shape that are sewn as a line.
    details: Vec<Shape>,
}

fn parts(all: Vec<Shape>, sewn: &[Point]) -> Parts {
    // With many shapes a few stitches decide, so more of them are looked at.
    let held: Vec<f64> = all.iter().map(|s| share(sewn, if all.len() > 2 { 2000 } else { 150 }, |p| s.contains(p))).collect();
    let most = held.iter().copied().fold(0.0, f64::max);
    let first = held.iter().position(|h| *h == most);
    // Of many shapes side by side, every one has only a few of the stitches: as many as its size says.
    let own: Vec<bool> = all.iter().enumerate().map(|(i, s)| !all.iter().enumerate().any(|(k, a)| k != i && s.is_in(a))).collect();
    let area: f64 = all.iter().zip(&own).filter(|(_, own)| **own).map(|(s, _)| s.area).sum();
    let filled = |i: usize| own[i] && !all[i].is_thin() && held[i] > 0.0 && held[i] >= ENOUGH * all[i].area / area;
    let is_shape: Vec<bool> = (0..all.len()).map(|i| held[i] >= HELD || filled(i) || (most < HELD && Some(i) == first)).collect();
    let (mut shapes, mut rest) = (vec![], vec![]);
    for (i, s) in all.into_iter().enumerate() {
        if is_shape[i] { &mut shapes } else { &mut rest }.push(s);
    }
    let (holes, details) = rest.into_iter().partition(|s| is_hole(s, &shapes, sewn));
    Parts { shapes, holes, details }
}

/// The inside of an A or O has as few stitches as a thin detail. What tells them apart is how much thread lies in it.
fn is_hole(s: &Shape, shapes: &[Shape], sewn: &[Point]) -> bool {
    let around = shapes.iter().filter(|a| s.is_in(a)).min_by(|a, b| a.area.total_cmp(&b.area));
    let Some(around) = around.filter(|a| !s.is_thin() && s.area > 0.05 && a.area - s.area > 0.5) else { return false };
    let outside = thread::density(around, Some(s), around.area - s.area, sewn);
    outside > 0.0 && thread::density(s, None, s.area, sewn) / outside <= HOLE
}

fn round(v: f64, digits: usize) -> f64 {
    format!("{v:.digits$}").parse().unwrap_or(v)
}

fn at(p: Point) -> String {
    // + 0.0: no "-0"
    format!("{},{}", round(p[0], 4) + 0.0, round(p[1], 4) + 0.0)
}

fn points(line: &[Point]) -> String {
    let all: Vec<String> = line.iter().map(|p| at(*p)).collect();
    format!("M {}", all.join(" L "))
}

fn curve(nodes: &[Node]) -> String {
    let mut d = format!("M {}", at(nodes[0].at));
    for (a, b) in nodes.iter().zip(&nodes[1..]) {
        if a.after == a.at && b.before == b.at {
            d += &format!(" L {}", at(b.at));
        } else {
            d += &format!(" C {} {} {}", at(a.after), at(b.before), at(b.at));
        }
    }
    if is_closed(nodes) { d + " Z" } else { d }
}

/// The same, always closed.
fn ring(nodes: &[Node]) -> String {
    let d = curve(nodes);
    if d.ends_with('Z') { d } else { d + " Z" }
}
