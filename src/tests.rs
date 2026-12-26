//! The files here are built by hand, byte by byte; nothing comes from Chroma or its samples.

use crate::pack::at;
use crate::{file, intent};
use embroidery_intent::*;

type P = (f32, f32); // 0.1 mm

/// One object: its section, thread, needle points, outlines, and the setting that says "fill".
#[derive(Clone)]
struct Built {
    tag: u8,
    thread: u16,
    name: &'static str,
    stitches: Vec<P>,
    outlines: Vec<Vec<P>>,
    fill: Option<u8>,
    more: More,
}

/// What only a few objects have: lines across (outline and place for both ends, 2 is a cut), pull compensation, the line rows follow.
#[derive(Clone, Default)]
struct More {
    lines: Vec<(u16, f32, u16, f32, u8)>,
    pull: u8,
    guide: Vec<P>,
}

fn text(s: &str) -> Vec<u8> {
    let units: Vec<u16> = s.encode_utf16().collect();
    (units.len() as u32).to_le_bytes().into_iter().chain(units.iter().flat_map(|u| u.to_le_bytes())).collect()
}
fn point((x, y): P) -> Vec<u8> {
    [x.to_le_bytes(), y.to_le_bytes()].concat()
}
fn section(tag: u8, content: &[u8]) -> Vec<u8> {
    [&[tag][..], &(content.len() as u32).to_le_bytes(), content].concat()
}

impl Built {
    fn content(&self) -> Vec<u8> {
        let mut b = self.thread.to_le_bytes().to_vec();
        b.extend((self.stitches.len() as u32).to_le_bytes());
        for (i, p) in self.stitches.iter().enumerate() {
            b.extend(point(*p));
            b.extend(if i == 0 { &[4, 7, 7][..] } else { &[0] });
        }
        b.extend(text(self.name));
        b.extend([0; 4]);
        if !self.outlines.is_empty() {
            b.extend([2, 0, 0, 0, 0, 1, 0, 0, 0, 0, self.tag]);
            b.extend((self.outlines.len() as u32).to_le_bytes());
            for o in &self.outlines {
                b.extend((o.len() as u32).to_le_bytes());
                b.extend(o.iter().flat_map(|p| [vec![0, 0x80], point(*p)].concat()));
            }
        }
        if !self.more.lines.is_empty() || !self.more.guide.is_empty() {
            b.extend((self.more.lines.len() as u32).to_le_bytes());
            for (o, x, p, y, kind) in &self.more.lines {
                b.extend([&o.to_le_bytes()[..], &x.to_le_bytes(), &p.to_le_bytes(), &y.to_le_bytes(), &[*kind]].concat());
            }
            b.extend([0; 16]);
            let mut settings = crate::pack::Settings::new(self.fill == Some(2));
            settings.set(at::DENSITY, if self.fill == Some(2) { 30.0 } else { 4.5 });
            settings.0[at::PULL] = self.more.pull;
            b.extend([0x6e, 2, 0, 0]);
            b.extend(settings.0);
            b.extend([vec![0; 4], text("100"), vec![0; 4], text("100"), vec![0; 4], text("Tatami"), vec![0; 4]].concat());
            b.extend((self.more.guide.len() as u32).to_le_bytes());
            b.extend(self.more.guide.iter().flat_map(|p| [vec![0, 0x80], point(*p)].concat()));
            return b;
        }
        b.extend([9; 20]);
        if let Some(fill) = self.fill {
            let mut settings = vec![0x6e, 2, 0, 0];
            settings.resize(56, 0);
            b.extend(settings);
            b.extend([fill, 0, 0]);
        }
        b
    }
}

fn head() -> Vec<u8> {
    let mut b = b"HE\x15\0".to_vec();
    b.resize(0xa0, 0);
    b
}
fn threads() -> Vec<u8> {
    let mut list = 2u32.to_le_bytes().to_vec();
    for (rgb, code, name) in [([0x12, 0x34, 0x56, 0], "101", "Blue"), ([0xff, 0, 0, 0], "102", "Rot ä")] {
        list.extend(rgb);
        list.extend([text(code), text(name), text("Maker"), vec![0; 4]].concat());
    }
    section(2, &list)
}
fn design(objects: &[Built]) -> Vec<u8> {
    let all = objects.iter().flat_map(|o| section(o.tag, &file::mix(&o.content())));
    [head(), section(1, b"a picture"), threads()].concat().into_iter().chain(all).collect()
}

/// Rows from left to right and back, 0.4 mm apart, in stitches of 3 mm; nothing in `without`.
fn rows(x: [f32; 2], y: [f32; 2], without: Option<[f32; 4]>) -> Vec<P> {
    let mut out = vec![];
    for k in 0..((y[1] - y[0]) / 4.0) as i32 {
        let at = y[0] + 4.0 * k as f32 + 2.0;
        let steps = ((x[1] - x[0]) / 30.0) as i32;
        let row = (0..=steps).map(|s| (x[0] + 30.0 * s as f32, at));
        let row: Vec<P> = row.filter(|p| without.is_none_or(|w| p.0 <= w[0] || p.0 >= w[1] || p.1 <= w[2] || p.1 >= w[3])).collect();
        if k % 2 == 0 { out.extend(row) } else { out.extend(row.into_iter().rev()) }
    }
    out
}
fn square(from: f32, to: f32) -> Vec<P> {
    vec![(from, from), (to, from), (to, to), (from, to), (from, from)]
}
/// Across and back between two lines 3 mm apart, 0.4 mm further every time it is back.
fn zigzag(x: f32, steps: i32) -> Vec<P> {
    (0..steps).map(|k| (x + 2.0 * k as f32, if k % 2 == 0 { 0.0 } else { 30.0 })).collect()
}

fn fill() -> Built {
    Built { tag: 0x66, thread: 1, name: "", stitches: rows([0.0, 300.0], [0.0, 300.0], None), outlines: vec![square(0.0, 300.0)], fill: Some(2), more: More::default() }
}
fn column() -> Built {
    // the second side is stored the other way around
    let sides = vec![vec![(0.0, 0.0), (80.0, 0.0)], vec![(80.0, 30.0), (0.0, 30.0)]];
    Built { tag: 0x65, thread: 0, name: "", stitches: zigzag(0.0, 41), outlines: sides, fill: Some(0), more: More::default() }
}
fn line() -> Built {
    let path = vec![(0.0, 0.0), (100.0, 0.0), (100.0, 100.0)];
    let there = (0..=5).map(|k| (20.0 * k as f32, 0.0)).chain((1..=5).map(|k| (100.0, 20.0 * k as f32)));
    Built { tag: 0x67, thread: 0, name: "", stitches: there.collect(), outlines: vec![path], fill: Some(0), more: More::default() }
}
fn moved(o: Built, by: f32) -> Built {
    let go = |p: &P| (p.0 + by, p.1);
    Built { stitches: o.stitches.iter().map(go).collect(), outlines: o.outlines.iter().map(|l| l.iter().map(go).collect()).collect(), ..o }
}

fn read(data: &[u8]) -> Result<Document, String> {
    let doc = intent::document(&file::parse(data)?)?;
    // what comes out must also pass the format's own checks
    assert_eq!(parse(&serde_json::to_string(&doc).unwrap()).as_ref(), Ok(&doc));
    Ok(doc)
}
fn objects(all: &[Built]) -> Vec<Object> {
    read(&design(all)).unwrap().objects.unwrap()
}
fn kinds(all: &[Object]) -> Vec<ObjectKind> {
    all.iter().map(|o| o.kind).collect()
}
fn codes(doc: &Document) -> Vec<(&str, Option<u32>)> {
    doc.warnings.iter().map(|w| (w.code.as_str(), w.count)).collect()
}

#[test]
fn a_fill() {
    let doc = read(&design(&[fill()])).unwrap();
    let red = Thread { id: "t2".into(), hex: "#ff0000".into(), name: Some("Rot ä".into()), brand: Some("Maker".into()), code: Some("102".into()) };
    assert_eq!(doc.palette, [red]);
    assert_eq!(codes(&doc), [("underlay-unknown", Some(1))]);
    let [o] = doc.objects.as_deref().unwrap() else { panic!() };
    assert_eq!((o.kind, o.areas[0].outline.as_str()), (ObjectKind::Fill, "M 0,0 L 30,0 L 30,30 L 0,30 L 0,0 Z"));
    let stitch = o.stitch.as_ref().unwrap();
    assert_eq!((stitch.angle_deg, &stitch.length_mm), (Some(0.0), &Some(Size::Fixed(3.0))));
    // rows 0.4 mm apart; a part of the thread is taken for underlay
    assert_eq!(stitch.spacing_mm, Some(Size::Fixed(0.58)));
    assert_eq!((o.entry, o.exit), (Some([0.0, 0.2]), Some([30.0, 29.8])));
    assert_eq!(o.guessed, ["stitch.angle_deg", "stitch.spacing_mm", "stitch.length_mm", "underlay"]);
}

#[test]
fn the_angle_is_counterclockwise_as_seen() {
    let turn = |p: &P| (0.866 * p.0 - 0.5 * p.1, 0.5 * p.0 + 0.866 * p.1); // 30 degrees clockwise, y points down
    let o = fill();
    let o = Built { stitches: o.stitches.iter().map(turn).collect(), outlines: vec![o.outlines[0].iter().map(turn).collect()], ..o };
    let angle = objects(&[o])[0].stitch.as_ref().unwrap().angle_deg.unwrap();
    assert!((149.0..=151.0).contains(&angle), "{angle}");
}

#[test]
fn a_hole_is_not_a_detail() {
    let empty = Built { stitches: rows([0.0, 300.0], [0.0, 300.0], Some([80.0, 220.0, 80.0, 220.0])), outlines: vec![square(0.0, 300.0), square(90.0, 210.0)], ..fill() };
    // the machine crosses the hole in every row; split that so that it isn't thread lying there
    let mut sewn = empty.stitches.clone();
    sewn.retain(|p| !(80.0..220.0).contains(&p.1) || p.0 < 80.0);
    let [o] = &objects(&[Built { stitches: sewn, ..empty }])[..] else { panic!() };
    assert_eq!((o.areas[0].holes.len(), o.areas.len()), (1, 1));

    // a thin line in the same place is sewn as a line
    let detail = vec![(100.0, 100.0), (200.0, 101.0), (100.0, 100.0)];
    let all = objects(&[Built { outlines: vec![square(0.0, 300.0), detail], ..fill() }]);
    assert_eq!(kinds(&all), [ObjectKind::Fill, ObjectKind::Run]);
    assert!(all.iter().all(|o| o.group.as_deref() == Some("g1")));
}

#[test]
fn neighbors_that_touch_do_not_cut_each_other() {
    let next = |x: f32| vec![(x, 0.0), (x + 150.0, 0.0), (x + 150.0, 300.0), (x, 300.0), (x, 0.0)];
    // the smaller one starts on the edge of the other, a bit inside
    let small = vec![(140.0, 50.0), (300.0, 50.0), (300.0, 250.0), (140.0, 250.0), (140.0, 50.0)];
    let all = objects(&[Built { outlines: vec![next(0.0), small], ..fill() }]);
    assert_eq!(kinds(&all), [ObjectKind::Fill; 2]);
    assert!(all.iter().all(|o| o.areas[0].holes.is_empty()));
}

#[test]
fn an_outline_that_was_never_filled_is_a_line() {
    let around = [(0.0, 0.0), (100.0, 0.0), (200.0, 0.0), (300.0, 0.0), (300.0, 150.0), (300.0, 300.0), (150.0, 300.0), (0.0, 300.0), (0.0, 0.0)];
    assert_eq!(kinds(&objects(&[Built { stitches: around.to_vec(), fill: Some(0), ..fill() }])), [ObjectKind::Run]);
}

#[test]
fn a_column_keeps_its_two_sides() {
    let [o] = &objects(&[column()])[..] else { panic!() };
    assert_eq!((o.kind, o.rails.as_ref().unwrap()), (ObjectKind::Satin, &["M 0,0 L 8,0".to_string(), "M 0,3 L 8,3".to_string()]));
    assert_eq!(o.stitch.as_ref().unwrap().spacing_mm, Some(Size::Fixed(0.4)));
    assert_eq!(o.guessed, ["stitch.spacing_mm", "underlay"]);

    // sewn from the other end
    let back = Built { stitches: column().stitches.into_iter().rev().collect(), ..column() };
    assert_eq!(objects(&[back])[0].rails.as_ref().unwrap(), &["M 8,0 L 0,0".to_string(), "M 8,3 L 0,3".to_string()]);

    // too few stitches to see a satin in them: it still is one
    let short = Built { stitches: zigzag(0.0, 5), outlines: vec![vec![(0.0, 0.0), (8.0, 0.0)], vec![(0.0, 30.0), (8.0, 30.0)]], ..column() };
    let [o] = &objects(&[short])[..] else { panic!() };
    assert_eq!((o.kind, &o.stitch.as_ref().unwrap().spacing_mm), (ObjectKind::Satin, &Some(Size::Fixed(0.4))));
}

#[test]
fn a_filled_column_is_the_area_between_its_sides() {
    let sides = vec![vec![(0.0, 0.0), (300.0, 0.0)], vec![(0.0, 300.0), (300.0, 300.0)]];
    let [o] = &objects(&[Built { tag: 0x65, outlines: sides, ..fill() }])[..] else { panic!() };
    assert_eq!((o.kind, o.areas[0].outline.as_str()), (ObjectKind::Fill, "M 0,0 L 30,0 L 30,30 L 0,30 Z"));
}

#[test]
fn an_open_line_stays_open() {
    let [o] = &objects(&[line()])[..] else { panic!() };
    assert_eq!((o.kind, o.path.as_deref()), (ObjectKind::Run, Some("M 0,0 L 10,0 L 10,10")));
    assert_eq!(o.stitch.as_ref().unwrap().length_mm, Some(Size::Fixed(2.0)));
    let round = Built { outlines: vec![square(0.0, 100.0)], ..line() };
    assert!(objects(&[round])[0].path.as_ref().unwrap().ends_with('Z'));
}

#[test]
fn without_an_outline_the_stitches_have_to_do() {
    let bare = |stitches| Built { tag: 0x64, name: "K", stitches, outlines: vec![], fill: None, ..line() };
    let doc = read(&design(&[bare(zigzag(0.0, 41)), bare(line().stitches)])).unwrap();
    let all = doc.objects.as_deref().unwrap();
    assert_eq!(kinds(all), [ObjectKind::Satin, ObjectKind::Run]);
    assert_eq!(all[1].path.as_deref(), Some("M 0,0 L 10,0 L 10,10"));
    assert_eq!((all[0].name.as_deref(), &all[0].guessed[1]), (Some("K"), &"rails".to_string()));
    assert_eq!(codes(&doc), [("underlay-unknown", Some(1)), ("shape-from-stitches", Some(2))]);
}

/// Lettering: a stem, a line that leads to the next one, and that one.
#[test]
fn the_lines_between_satins_are_kept() {
    let bare = |stitches| Built { tag: 0x64, stitches, outlines: vec![], fill: None, ..line() };
    let stem = |x: f32| zigzag(x, 41);
    let way = |points: &[f32]| points.iter().map(|x| (*x, 0.0)).collect::<Vec<P>>();
    let all = objects(&[bare([stem(0.0), way(&[100.0, 120.0, 140.0, 160.0]), stem(180.0)].concat())]);
    assert_eq!(kinds(&all), [ObjectKind::Satin, ObjectKind::Run, ObjectKind::Satin]);
    assert!(all[1].guessed.contains(&"path".to_string()));
    // one stitch is only the way there
    assert_eq!(kinds(&objects(&[bare([stem(0.0), stem(180.0)].concat())])), [ObjectKind::Satin; 2]);
}

#[test]
fn a_zigzag_under_a_satin_is_its_underlay() {
    let bare = |stitches| Built { tag: 0x64, stitches, outlines: vec![], fill: None, ..line() };
    let there: Vec<P> = (0..21).map(|k| (15.0 * k as f32, if k % 2 == 0 { 3.0 } else { 27.0 })).collect();
    let back: Vec<P> = (0..151).map(|k| (300.0 - 2.0 * k as f32, if k % 2 == 0 { 0.0 } else { 30.0 })).collect();
    let [o] = &objects(&[bare([there, back].concat())])[..] else { panic!() };
    let spacing = o.stitch.as_ref().unwrap().spacing_mm.as_ref().and_then(Size::value).unwrap();
    assert!(o.kind == ObjectKind::Satin && (0.38..=0.42).contains(&spacing), "{spacing}");
}

/// Drawn 6 mm wide, sewn 1 mm wide.
#[test]
fn a_stem_that_is_sewn_thinner_than_drawn_is_as_wide_as_sewn() {
    let drawn = vec![(0.0, 0.0), (300.0, 0.0), (300.0, 60.0), (0.0, 60.0), (0.0, 0.0)];
    let sewn: Vec<P> = (0..151).map(|k| (2.0 * k as f32, if k % 2 == 0 { 25.0 } else { 35.0 })).collect();
    let o = &objects(&[Built { stitches: sewn, outlines: vec![drawn], fill: None, ..fill() }])[0];
    assert_eq!(o.kind, ObjectKind::Satin);
    assert!(o.rails.as_ref().unwrap()[0].starts_with("M 0,2.5"));
}

/// A fan: all stitches start on a few millimetres and end on a long side. Halfway along one side isn't halfway along the other.
#[test]
fn the_directions_in_a_column_come_from_its_stitches() {
    let sides = vec![vec![(0.0, 0.0), (40.0, 0.0)], vec![(0.0, 60.0), (200.0, 60.0)]];
    let along = |k: usize| if k <= 20 { (k as f32, k as f32 * 2.0) } else { (20.0 + (k - 20) as f32, 40.0 + (k - 20) as f32 * 8.0) };
    let sewn = (0..=40).map(|k| if k % 2 == 0 { (along(k).0, 0.0) } else { (along(k).1, 60.0) }).collect();
    let [o] = &objects(&[Built { stitches: sewn, outlines: sides, ..column() }])[..] else { panic!() };
    let [[a, b]] = o.rungs[..] else { panic!("{:?}", o.rungs) }; // one is enough: the directions change at one place
    assert!((a[0] - 2.0).abs() < 0.2 && (b[0] - 4.0).abs() < 1.0, "{:?}", o.rungs);
    assert!(o.guessed.contains(&"rungs".to_string()));
}

#[test]
fn a_thin_fill_grows_less() {
    let grown = |o: &Object| o.ext["inkstitch"]["expand_mm"].as_str().unwrap().to_string();
    assert_eq!(grown(&objects(&[fill()])[0]), "0.2");
    let thin = vec![(0.0, 0.0), (300.0, 0.0), (300.0, 8.0), (0.0, 8.0), (0.0, 0.0)];
    let o = &objects(&[Built { stitches: rows([0.0, 300.0], [0.0, 8.0], None), outlines: vec![thin], ..fill() }])[0];
    assert_eq!(grown(o), "0.08");
}

#[test]
fn order_threads_and_trims() {
    let blue = |by| moved(line(), by);
    let red = Built { thread: 1, ..blue(0.0) };
    // the second starts 10 mm + 1 mm from the end of the first; then another thread; then the first one again
    let all = objects(&[blue(0.0), blue(10.0), red, blue(500.0)]);
    assert_eq!(all.iter().map(|o| o.thread.as_deref().unwrap()).collect::<Vec<_>>(), ["t1", "t1", "t2", "t1"]);
    assert_eq!(all.iter().map(|o| o.after.unwrap()).collect::<Vec<_>>(), [After::Trim, After::Auto, After::Auto, After::Auto]);
    let near = Built { stitches: line().stitches.into_iter().rev().collect(), ..line() };
    assert_eq!(objects(&[near.clone(), line(), near])[0].after, Some(After::Auto));
}

#[test]
fn what_is_left_out_is_said() {
    let tiny = Built { stitches: vec![(0.0, 0.0), (5.0, 0.0)], outlines: vec![], ..line() };
    let nothing = Built { stitches: vec![], ..tiny.clone() };
    let strange = Built { stitches: vec![(f32::NAN, 0.0); 9], ..line() };
    let doc = read(&design(&[tiny.clone(), nothing, strange, Built { thread: 9, ..line() }])).unwrap();
    assert_eq!(codes(&doc), [("too-few-stitches", Some(1)), ("object-unreadable", Some(1)), ("color-unknown", Some(1))]);
    assert_eq!((doc.palette[0].id.as_str(), doc.palette[0].hex.as_str()), ("t10", "#000000"));
    assert!(read(&design(&[tiny])).unwrap_err().contains("nothing in this design"));
}

#[test]
fn other_and_broken_files() {
    assert!(read(b"PK\x03\x04").unwrap_err().contains("not a Chroma design"));
    assert!(read(&design(&[])).unwrap_err().contains("nothing in this design"));
    let whole = design(&[column(), line(), fill()]);
    assert!(read(&whole[..whole.len() - 1]).unwrap_err().contains("ends too early"));
    // cut off or changed anywhere: a design or a message, never a crash
    for i in (0..whole.len()).step_by(3) {
        let _ = read(&whole[..i]);
    }
    for o in [column(), line(), fill()] {
        let content = o.content();
        for i in (0..content.len()).step_by(content.len() / 150 + 1) {
            for v in [0, 1, 0x7f, 0x80, 0xff] {
                let mut c = content.clone();
                c[i] = v;
                let _ = read(&[head(), threads(), section(o.tag, &file::mix(&c))].concat());
            }
        }
    }
}

#[test]
fn a_letter_comes_apart_where_the_file_says() {
    // T: a bar of 12 x 2 mm and a stem of 2 x 10 mm below it
    let t = vec![(0.0, 0.0), (120.0, 0.0), (120.0, 20.0), (70.0, 20.0), (70.0, 120.0), (50.0, 120.0), (50.0, 20.0), (0.0, 20.0), (0.0, 0.0)];
    let share = |mm: f32| mm / 48.0;
    let lines = vec![(0, share(19.0), 0, share(41.0), 2), (0, share(2.0), 0, share(46.0), 1), (0, share(10.0), 0, share(16.0), 1), (0, share(24.0), 0, share(36.0), 1)];
    // both sides 0.3 mm wider than the outline
    let bar = (0..52).map(|k| (2.25 * k as f32, if k % 2 == 0 { -3.0 } else { 23.0 }));
    let stem = (0..44).map(|k| (if k % 2 == 0 { 47.0 } else { 73.0 }, 20.0 + 2.25 * k as f32));
    let letter = Built { stitches: stem.chain(bar).collect(), outlines: vec![t], more: More { lines, pull: 3, ..More::default() }, ..column() };
    let all = objects(&[letter]);
    assert_eq!(kinds(&all), [ObjectKind::Satin; 2]);
    for o in &all {
        let s = o.stitch.as_ref().unwrap();
        assert_eq!((&s.spacing_mm, s.pull_mm), (&Some(Size::Fixed(0.45)), Some([0.3, 0.3])));
    }
    // the stem was sewn first, from the top down
    let mut sides = all[0].rails.clone().unwrap();
    sides.sort();
    assert_eq!(sides, ["M 5,2 L 5,12", "M 7,2 L 7,12"]);
}

#[test]
fn with_1_only_one_side_is_wider() {
    let lines = vec![(0, 0.1, 0, 0.7, 1)];
    let bar = vec![(0.0, 0.0), (80.0, 0.0), (80.0, 30.0), (0.0, 30.0), (0.0, 0.0)];
    let stitches = |low: f32, high: f32| (0..40).map(|k| (2.0 * k as f32, if k % 2 == 0 { low } else { high })).collect();
    let pull = |s: Vec<P>| {
        let o = &objects(&[Built { stitches: s, outlines: vec![bar.clone()], more: More { lines: lines.clone(), pull: 1, ..More::default() }, ..column() }])[0];
        let top = usize::from(!o.rails.as_ref().unwrap()[0].ends_with(",0"));
        o.stitch.as_ref().unwrap().pull_mm.map(|p| [p[top], p[1 - top]])
    };
    assert_eq!(pull(stitches(-4.0, 30.0)), Some([0.4, 0.0]));
    assert_eq!(pull(stitches(0.0, 34.0)), Some([0.0, 0.4]));
    assert_eq!(pull(stitches(0.0, 30.0)), None);
}

#[test]
fn a_wave_stays_a_fill_with_its_line() {
    // rows 1.5 mm apart: so little thread that it once was taken for an outline
    let rows: Vec<P> = (0..20).flat_map(|k| { let x = 7.5 + 15.0 * k as f32; let up = [(x, 0.0), (x + 5.0, 150.0), (x, 300.0)]; if k % 2 == 0 { up } else { [up[2], up[1], up[0]] } }).collect();
    let line = vec![(150.0, 0.0), (155.0, 150.0), (150.0, 300.0)];
    let wave = Built { stitches: rows.clone(), more: More { guide: line, ..More::default() }, ..fill() };
    let doc = read(&design(&[wave])).unwrap();
    let [o] = &doc.objects.as_ref().unwrap()[..] else { panic!() };
    assert_eq!((o.kind, o.guide.as_deref(), o.areas.len()), (ObjectKind::Fill, Some("M 15,0 L 15.5,15 L 15,30"), 1));
    assert_eq!(o.stitch.as_ref().unwrap().spacing_mm, Some(Size::Fixed(1.5)));
    let finished = o.objects.as_ref().unwrap();
    assert_eq!((finished.len(), finished[0].kind), (1, ObjectKind::Run));
    assert_eq!(finished[0].path.as_ref().unwrap().matches(',').count(), rows.len());

    // and back into the file
    let (bytes, warnings) = crate::write::write(&doc).unwrap();
    assert!(warnings.iter().all(|w| !w.code.starts_with("guide")), "{warnings:?}");
    let again = read(&bytes).unwrap().objects.unwrap();
    assert_eq!((again.len(), again[0].kind, again[0].guide.is_some()), (1, ObjectKind::Fill, true));
}

#[test]
fn a_ring_is_not_sewn_twice() {
    // the inner side goes back a little at the seam, so the second line across is before it there
    let around = |r: f32| (0..=36).map(move |k| ((k % 36) as f32 * 10.0).to_radians()).map(move |t| (r * t.cos(), r * t.sin()));
    let mut inner: Vec<P> = around(70.0).collect();
    inner.insert(1, (70.0, -0.7));
    let lines = vec![(0, 0.0, 1, 0.0, 1), (0, 0.003, 1, 0.0015, 1), (0, 0.25, 1, 0.25, 1), (0, 0.5, 1, 0.5, 1), (0, 0.75, 1, 0.75, 1)];
    let stitches = (0..300).map(|k| { let t = (k as f32 * 1.2).to_radians(); let r = if k % 2 == 0 { 100.0 } else { 70.0 }; (r * t.cos(), r * t.sin()) }).collect();
    let o = &objects(&[Built { stitches, outlines: vec![around(100.0).collect(), inner], more: More { lines, ..More::default() }, ..column() }])[0];
    assert_eq!((o.kind, o.rungs.len()), (ObjectKind::Satin, 4), "{:?}", o.rungs);
}
