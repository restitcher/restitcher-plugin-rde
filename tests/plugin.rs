//! Started by Restitcher, like any plugin. What it reads and writes is tested in `src/tests.rs` and `src/tests_write.rs`.
use embroidery_intent::{Document, Object, ObjectKind, Thread};
use restitcher_core::plugin::Plugin;
use std::path::Path;

#[test]
fn reads_writes_and_explains_itself() {
    let plugin = Plugin::load(Path::new(env!("CARGO_BIN_EXE_restitcher-plugin-rde"))).unwrap();
    assert_eq!((plugin.info.id.as_str(), plugin.info.writes.is_empty()), ("rde", false));
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("something else.rde");
    std::fs::write(&file, "hello").unwrap();
    let e = plugin.read(&file).unwrap_err().to_string();
    assert!(e.contains("not a Chroma design"), "{e}");

    let mut doc = Document::design("test");
    assert!(plugin.write(&doc, &file).is_err(), "a design without anything");
    doc.palette = vec![Thread { id: "t1".into(), hex: "#204080".into(), ..Default::default() }];
    doc.objects = Some(vec![Object { id: "o1".into(), thread: Some("t1".into()), kind: ObjectKind::Run, path: Some("M 0,0 L 20,0 L 20,15".into()), ..Default::default() }]);
    let said = plugin.write(&doc, &file).unwrap();
    assert!(said.len() == 1 && said[0].message.contains("nobody has opened a file from this plugin in Chroma yet"));
    let back = plugin.read(&file).unwrap();
    let all = back.objects.unwrap();
    assert_eq!((all.len(), all[0].kind, all[0].path.as_deref()), (1, ObjectKind::Run, Some("M -10,-7.5 L 10,-7.5 L 10,7.5")));
    assert_eq!(back.palette[0].hex, "#204080");
}
