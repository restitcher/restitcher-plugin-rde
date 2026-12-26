//! Designs drawn here, written and read back. Nothing comes from Chroma or its samples.

use crate::pack::{at, unpack, Item, CUT_AFTER};
use crate::{file, intent, write::write};
use embroidery_intent::*;
use serde_json::{json, Value};

fn doc(objects: Value) -> Document {
    let palette = json!([{"id": "blue", "hex": "#123456", "name": "Blue ä", "brand": "Maker", "code": "101"}, {"id": "red", "hex": "#ff0000"}]);
    Document { palette: serde_json::from_value(palette).unwrap(), objects: serde_json::from_value(objects).unwrap(), ..Document::design("test") }
}
fn satin() -> Value {
    json!({"id": "s", "type": "satin", "thread": "blue", "rails": ["M 0,0 L 20,0", "M 0,4 C 5,4 15,4 20,6"], "rungs": [[[10, 0], [9, 4.4]]],
        "stitch": {"spacing_mm": 0.4}, "underlay": [{"type": "center"}, {"type": "zigzag", "inset_mm": 0.6}]})
}
fn fill() -> Value {
    json!({"id": "f", "type": "fill", "thread": "red", "areas": [{"outline": "M 0,10 L 30,10 L 30,40 L 0,40 Z", "holes": ["M 10,20 L 20,20 L 20,30 L 10,30 Z"]}],
        "stitch": {"spacing_mm": 0.25, "length_mm": 3.5, "angle_deg": 30, "stagger": 5}, "underlay": [{"type": "rows"}]})
}
fn run() -> Value {
    json!({"id": "r", "type": "run", "thread": "red", "path": "M 0,50 L 20,50 L 20,60", "stitch": {"length_mm": 2}})
}

struct Written {
    bytes: Vec<u8>,
    warnings: Vec<Warning>,
    items: Vec<Item>,
}
fn written(d: &Document) -> Written {
    let (bytes, warnings) = write(d).unwrap();
    let items = sections(&bytes).into_iter().filter(|s| s.0 >= 0x64).map(|(tag, c)| {
        let content = file::mix(c);
        let item = unpack(tag, &content).expect("every byte is where it belongs");
        assert_eq!(item.bytes(), content);
        item
    }).collect();
    Written { bytes, warnings, items }
}
fn sections(b: &[u8]) -> Vec<(u8, &[u8])> {
    let (mut at, mut out) = (0xa0, vec![]);
    while at < b.len() {
        let size = u32::from_le_bytes(b[at + 1..at + 5].try_into().unwrap()) as usize;
        out.push((b[at], &b[at + 5..at + 5 + size]));
        at += 5 + size;
    }
    out
}
fn head(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(b[at..at + 4].try_into().unwrap())
}
fn back(w: &Written) -> Vec<Object> {
    let doc = intent::document(&file::parse(&w.bytes).unwrap()).unwrap();
    assert_eq!(parse(&serde_json::to_string(&doc).unwrap()).as_ref(), Ok(&doc));
    doc.objects.unwrap()
}
fn number(s: &Option<Size>) -> f64 {
    s.as_ref().and_then(Size::value).unwrap()
}

#[test]
fn the_head_belongs_to_the_rest() {
    let w = written(&doc(json!([satin(), fill(), run()])));
    assert_eq!(&w.bytes[..4], b"HE\x15\0");
    assert_eq!(head(&w.bytes, 4) as usize, w.items.iter().map(|i| i.stitches.len()).sum::<usize>());
    assert_eq!(head(&w.bytes, 8), 2);
    let all: Vec<[f32; 2]> = w.items.iter().flat_map(|i| &i.stitches).map(|s| s.0).collect();
    for k in [0, 1] {
        let (low, high) = all.iter().fold((f32::MAX, f32::MIN), |(l, h), p| (l.min(p[k]), h.max(p[k])));
        assert!((head(&w.bytes, 12 + 4 * k) as f32 - (high - low)).abs() <= 1.0);
        assert!((low + high).abs() <= 1.0, "0,0 is the middle");
    }
    let order: Vec<u8> = sections(&w.bytes).iter().map(|s| s.0).collect();
    assert_eq!(order, [1, 2, 3, 5, 6, 7, 8, 9, 10, 11, 12, 4, 13, 14, 15, 16, 17, 0x65, 0x66, 0x67]);
    let picture = sections(&w.bytes)[0].1;
    assert_eq!((picture.len(), &picture[..2], head(picture, 2)), (24534, &b"BM"[..], 24534));
    for color in [[0x56, 0x34, 0x12], [0, 0, 0xff]] {
        assert!(picture[54..].chunks(272).any(|l| l.as_chunks::<3>().0.contains(&color)), "{color:?}");
    }
}

#[test]
fn a_satin_comes_back() {
    let w = written(&doc(json!([satin()])));
    let shape = w.items[0].shape.as_ref().unwrap();
    assert_eq!((shape.outlines.len(), shape.lines.len(), shape.start.0, shape.start.1, shape.end.1), (2, 2, 0, 0.0, 1.0));
    let near = |a: f32, b: f32| assert!((a - b).abs() < 0.02, "{a} {b}");
    near(shape.lines[1].0 .1, 0.5);
    near(shape.settings.get(at::DENSITY), 4.0);
    near(shape.settings.get(at::UNDER_INSET), 6.0);
    assert_eq!([at::UNDERLAY, at::LOCK_START, at::LOCK_END, 52].map(|k| shape.settings.0[k]), [2, 1, 1, 0]);
    let [o] = &back(&w)[..] else { panic!() };
    assert_eq!((o.kind, o.rails.as_ref().unwrap()[1].contains('C')), (ObjectKind::Satin, true));
    assert!((number(&o.stitch.as_ref().unwrap().spacing_mm) - 0.4).abs() < 0.03);
}

/// Both ends are where the needle is, whichever way it is sewn.
#[test]
fn a_satin_starts_and_ends_where_its_stitches_do() {
    let way = |from: [f64; 2], to: [f64; 2]| json!({"id": "d", "type": "satin", "thread": "red", "rails": ["M 0,0 L 30,0", "M 0,2 L 30,2"], "entry": from, "exit": to});
    for (from, to) in [([0.0, 1.0], [30.0, 1.0]), ([30.0, 1.0], [0.0, 1.0])] {
        let w = written(&doc(json!([way(from, to)])));
        let (i, s) = (&w.items[0], w.items[0].shape.as_ref().unwrap());
        let near = |p: [f32; 2], q: [f32; 2]| (p[0] - q[0]).hypot(p[1] - q[1]) < 15.0;
        let (start, stop) = (&s.outlines[usize::from(s.start.0)], &s.outlines[usize::from(s.end.0)]);
        assert!(near(start[0].at, i.stitches[0].0) && near(stop[stop.len() - 1].at, i.stitches[i.stitches.len() - 1].0), "{from:?}");
    }
}

/// Only its underlay goes from side to side in one stitch.
#[test]
fn a_split_satin_has_the_spacing_of_what_is_on_top() {
    let wide = json!({"id": "w", "type": "satin", "thread": "red", "rails": ["M 0,0 L 60,0", "M 0,10 L 60,10"], "stitch": {"spacing_mm": 0.4, "split_mm": 4}, "underlay": [{"type": "zigzag", "spacing_mm": 3}]});
    let [o] = &back(&written(&doc(json!([wide]))))[..] else { panic!() };
    assert_eq!(number(&o.stitch.as_ref().unwrap().spacing_mm), 0.4);
}

/// Almost a circle: the start of each side is closer to the end of the other one than to its start.
#[test]
fn the_sides_of_a_bent_satin_stay_the_same_way() {
    let bent = json!({"id": "c", "type": "satin", "thread": "red", "rails": ["M 0,0 L 20,0 L 20,20 L 0,20 L 0,1", "M 4,4 L 16,4 L 16,16 L 1,16 L 1,1"]});
    let [o] = &back(&written(&doc(json!([bent]))))[..] else { panic!() };
    let [a, b] = o.rails.as_ref().unwrap();
    assert!(a.starts_with("M -10,-10 L 10,-10") && b.starts_with("M -6,-6 L 6,-6"), "{a} {b}");
}

#[test]
fn a_fill_comes_back() {
    let w = written(&doc(json!([fill()])));
    let shape = w.items[0].shape.as_ref().unwrap();
    assert_eq!((w.items[0].tag, shape.outlines.len(), shape.lines.len()), (0x66, 2, 1));
    assert_eq!([at::DENSITY, at::ROW_STITCH].map(|k| shape.settings.get(k)), [5.0, 35.0]); // every second row
    assert_eq!([at::UNDERLAY, 52].map(|k| shape.settings.0[k]), [8, 2]);
    assert_eq!(shape.pattern, ("Tatami".to_string(), vec![20.0]));
    // the one line across is at the angle of the rows; both ends lie on the square
    let place = |t: f32| {
        let at = f64::from(t) * 120.0;
        match (at / 30.0) as u32 { 0 => [at, 0.0], 1 => [30.0, at - 30.0], 2 => [90.0 - at, 30.0], _ => [0.0, 120.0 - at] }
    };
    let (a, b) = (place(shape.lines[0].0 .1), place(shape.lines[0].1 .1));
    let angle = -(b[1] - a[1]).atan2(b[0] - a[0]).to_degrees();
    assert!((angle.rem_euclid(180.0) - 30.0).abs() < 0.1, "{angle}");
    let [o] = &back(&w)[..] else { panic!() };
    assert_eq!((o.kind, o.areas.len(), o.areas[0].holes.len()), (ObjectKind::Fill, 1, 1));
    let s = o.stitch.as_ref().unwrap();
    assert!((s.angle_deg.unwrap() - 30.0).abs() < 3.0 && number(&s.length_mm) == 3.5, "{s:?}");
}

/// Chroma keeps the wave only with both: the line, and the setting that says to follow it.
#[test]
fn a_wave_is_marked_as_one() {
    let mut wave = fill();
    wave["guide"] = json!("M 0,25 C 10,15 20,35 30,25");
    wave["objects"] = json!([{"id": "lines", "type": "run", "path": "M 0,12 C 10,2 20,22 30,12 L 30,17 C 20,27 10,7 0,17", "stitch": {"length_mm": 2}}]);
    let w = written(&doc(json!([wave, fill()])));
    let of = |k: usize| { let s = w.items[k].shape.as_ref().unwrap(); (s.guide.len(), s.settings.0[at::ROWS]) };
    assert_eq!([of(0), of(1)], [(2, 13), (0, 5)]);
}

#[test]
fn lines_and_loose_stitches() {
    let loose = json!({"id": "m", "type": "manual", "name": "By hand", "thread": "blue", "points": [[0, 0], [3, 1], [6, 0], [9, 1], [15, 0]]});
    let w = written(&doc(json!([run(), loose])));
    assert_eq!(w.items.iter().map(|i| i.tag).collect::<Vec<_>>(), [0x67, 0x64]);
    assert!(w.items[1].shape.is_none() && w.items[1].name == "By hand" && w.items[1].stitches.len() == 5);
    assert_eq!(w.items[0].shape.as_ref().unwrap().settings.get(at::LINE_STITCH), 20.0);
    assert_eq!(back(&w)[0].path.as_deref(), Some("M -10,20 L 10,20 L 10,30"));
}

#[test]
fn cuts_stops_and_threads() {
    let at = |x: i32, thread: &str, after: &str| json!({"id": format!("o{x}"), "type": "run", "thread": thread, "after": after, "path": format!("M {x},0 L {},0", x + 10)});
    let w = written(&doc(json!([at(0, "red", "sew"), at(10, "red", "trim"), at(20, "red", "stop"), at(30, "red", "sew"), at(40, "red", "auto"), at(50, "blue", "auto")])));
    assert_eq!(w.items.iter().map(|i| i.thread).collect::<Vec<_>>(), [0, 0, 0, 1, 1, 2]);
    assert_eq!(w.items.iter().map(|i| i.stitches[0].1).collect::<Vec<_>>(), [4, 0, 0, 4, 0, 4]);
    assert_eq!(w.items.iter().map(|i| i.stitches.last().unwrap().1).collect::<Vec<_>>(), [0, 2, 2, 0, 2, 2]);
    // The setting says it too. Without it Chroma forgets the cut as soon as it makes the stitches again.
    assert_eq!(w.items.iter().map(|i| i.shape.as_ref().unwrap().settings.0[at::AFTER]).collect::<Vec<_>>(), [0, 2, 2, 0, 2, 2]);
    assert!(w.items.iter().all(|i| i.stitches[..i.stitches.len() - 1].iter().all(|s| s.1 != CUT_AFTER)));
    assert_eq!(head(&w.bytes, 8), 3);
}

/// The setting used to be 2 in all fills and 0 in everything else.
#[test]
fn every_kind_of_shape_says_whether_it_is_cut() {
    for (kind, mut o) in [("satin", satin()), ("fill", fill()), ("run", run())] {
        for (after, wanted) in [("trim", 2), ("sew", 0)] {
            o["after"] = json!(after);
            o["thread"] = json!("red");
            let next = json!({"id": "n", "type": "run", "thread": "red", "path": "M 60,60 L 70,60"});
            let w = written(&doc(json!([o, next])));
            assert_eq!((w.items[0].shape.as_ref().unwrap().settings.0[at::AFTER], w.items[0].stitches.last().unwrap().1), (wanted, wanted), "{kind} {after}");
        }
    }
}

#[test]
fn rings_borders_and_pull() {
    let ring = json!({"id": "a", "type": "satin", "thread": "red", "rails": ["M 0,0 L 20,0 L 20,20 L 0,20 Z", "M 3,3 L 17,3 L 17,17 L 3,17 Z"], "rungs": [[[0, 0], [3, 3]], [[20, 0], [17, 3]], [[20, 20], [17, 17]], [[0, 20], [3, 17]]]});
    let border = json!({"id": "b", "type": "satin", "thread": "red", "center": "M 0,40 L 30,40", "width_mm": 3, "stitch": {"pull_mm": [0.2, 0.2]}});
    let w = written(&doc(json!([ring, border])));
    let shapes: Vec<_> = w.items.iter().map(|i| i.shape.as_ref().unwrap()).collect();
    for o in &shapes[0].outlines {
        assert_eq!(o[0].at, o[o.len() - 1].at);
    }
    let y = |k: usize| f64::from(shapes[1].outlines[k][0].at[1]) / 10.0;
    assert!(((y(0) - y(1)).abs() - 3.4).abs() < 0.01);
    assert!(w.warnings.iter().any(|w| w.message.contains("pull compensation")));
}

/// In a bend the outer side is longer: without lines across, a point in the middle of one side would belong to a wrong one on the other.
#[test]
fn a_border_with_bends_says_what_belongs_together() {
    let border = json!({"id": "b", "type": "satin", "thread": "red", "center": "M 0,0 L 40,0 L 40,10 L 10,10 L 10,20", "width_mm": 4});
    let w = written(&doc(json!([border])));
    let s = w.items[0].shape.as_ref().unwrap();
    assert!(s.lines.len() >= 3, "{:?}", s.lines);
    assert!(s.lines.iter().any(|l| (l.0 .1 - l.1 .1).abs() > 0.02), "{:?}", s.lines);
    // a star: the inner side is much shorter, and its corners almost touch
    let star = json!({"id": "b", "type": "satin", "thread": "red", "center": "M 0,-10 L 3,-3 L 10,-3 L 4,2 L 6,9 L 0,5 L -6,9 L -4,2 L -10,-3 L -3,-3 Z", "width_mm": 4});
    let w = written(&doc(json!([star])));
    let s = w.items[0].shape.as_ref().unwrap();
    let far = s.outlines.iter().flatten().map(|n| n.at[0].hypot(n.at[1])).fold(0.0, f32::max);
    assert!((110.0..140.0).contains(&far), "no corner sticks out: {far}");
    assert!(s.lines.len() >= 6 && s.lines.is_sorted_by(|x, y| x.0 .1 <= y.0 .1 && x.1 .1 <= y.1 .1), "{:?}", s.lines);
}

#[test]
fn a_plain_design_needs_no_note() {
    let w = written(&doc(json!([run()])));
    assert!(w.warnings.is_empty(), "{:?}", w.warnings);
    assert!(write(&doc(json!([]))).unwrap_err().contains("nothing in this design"));
    let font = Document { kind: Kind::Font, ..Document::design("test") };
    assert!(write(&font).unwrap_err().contains("a font can't"));
}

/// Shapes nobody draws on purpose. Always a file that can be read, or a message.
#[test]
fn strange_shapes() {
    let strange = json!([
        {"id": "a", "type": "satin", "rails": ["M 0,0 L 0,0", "M 1,1 L 1,1"]},
        {"id": "b", "type": "satin", "center": "M 0,0 L 5,0 L 0,0", "width_mm": 2},
        {"id": "c", "type": "fill", "areas": [{"outline": "M 0,0 L 10,0 L 20,0 Z"}]},
        {"id": "d", "type": "fill", "areas": [{"outline": "M 0,0 L 10,10 L 10,0 L 0,10 Z"}], "stitch": {"angle_deg": 1e9, "stagger": 0}},
        {"id": "e", "type": "run", "path": "M 5,5"},
        {"id": "f", "type": "satin", "center": "M 0,0 C 0,10 10,10 10,0 Z", "width_mm": 30},
        {"id": "g", "type": "run", "name": "𝄞".repeat(200), "path": "M 0,0 L 900,900"},
    ]);
    for o in strange.as_array().unwrap() {
        if write(&doc(json!([o]))).is_ok() {
            let w = written(&doc(json!([o])));
            assert!(w.items.iter().flat_map(|i| &i.stitches).all(|s| s.0.iter().all(|v| v.is_finite())), "{o}");
            for s in w.items.iter().filter_map(|i| i.shape.as_ref()) {
                let numbers = s.lines.iter().flat_map(|l| [l.0 .1, l.1 .1]).chain([s.start.1, s.end.1]);
                assert!({ let mut numbers = numbers; numbers.all(|t| (0.0..=1.0).contains(&t)) }, "{o}");
            }
            file::parse(&w.bytes).unwrap();
        }
    }
    assert!(write(&doc(strange)).is_ok());
}

/// With real files, which are not in this repository: `RDE_SAMPLES=folder cargo test -- --ignored`. What is read is written byte for byte.
#[test]
#[ignore = "needs a folder with .rde files"]
fn samples_stay_as_they_are() {
    let folder = std::env::var("RDE_SAMPLES").unwrap();
    let (mut same, mut other, mut files) = ([0; 8], [0; 8], 0);
    for f in std::fs::read_dir(folder).unwrap().map(|f| f.unwrap().path()).filter(|f| f.extension().is_some_and(|e| e == "rde")) {
        let b = std::fs::read(f).unwrap();
        if b[2] != 21 {
            continue;
        }
        files += 1;
        for (tag, c) in sections(&b).into_iter().filter(|s| (0x64..=0x6a).contains(&s.0)) {
            let content = file::mix(c);
            let ok = unpack(tag, &content).is_some_and(|i| i.bytes() == content);
            let list = if ok { &mut same } else { &mut other };
            list[usize::from(tag - 0x64)] += 1;
        }
    }
    println!("{files} files; objects 0x64 - 0x6a the same: {same:?}, not: {other:?}");
    assert!(same.iter().sum::<i32>() > 0);
}

#[test]
fn pull_and_underlay_are_settings_too() {
    let mut area = fill();
    area["stitch"]["pull_mm"] = json!([0.3, 0.3]);
    let mut column = satin();
    column["underlay"] = json!([{"type": "center", "repeats": 1}, {"type": "zigzag", "inset_mm": 0.4, "spacing_mm": 2.0, "repeats": 1}]);
    let w = written(&doc(json!([area, column])));
    assert!(!w.warnings.iter().any(|w| w.message.contains("pull compensation")));
    let all = back(&w);
    assert_eq!(all[0].stitch.as_ref().unwrap().pull_mm, Some([0.3; 2]));
    let Some(Underlays::List(under)) = &all[1].underlay else { panic!() };
    assert_eq!((under[1].kind, under[1].inset_mm, number(&under[1].spacing_mm)), (UnderlayKind::Zigzag, Some(0.4), 2.0));
    // a zigzag alone would go up to the edges, so one that doesn't gets a line too
    for (inset, layers) in [(0.8, 2), (0.0, 1)] {
        let mut column = satin();
        column["underlay"] = json!([{"type": "zigzag", "inset_mm": inset, "spacing_mm": 2.0, "repeats": 1}]);
        let all = back(&written(&doc(json!([column]))));
        let Some(Underlays::List(under)) = &all[0].underlay else { panic!() };
        assert_eq!((under.len(), under[layers - 1].inset_mm), (layers, Some(inset)));
    }
    // one end more than the other can't be a setting
    let mut area = fill();
    area["stitch"]["pull_mm"] = json!([0.0, 0.6]);
    assert!(written(&doc(json!([area]))).warnings.iter().any(|w| w.message.contains("pull compensation")));
}
