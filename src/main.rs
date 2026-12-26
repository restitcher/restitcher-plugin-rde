//! Reads and writes Chroma designs (`.rde`). Written from sample files only; how such a file is put together is in `FORMAT.md`.

mod across;
mod file;
mod intent;
mod lettering;
mod pack;
mod pieces;
mod shape;
mod thread;
mod write;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_write;

use embroidery_intent::{Document, Warning};
use plugin_common::Plugin;
use std::path::Path;
use std::process::ExitCode;

const INFO: &str = concat!(r#"{
  "contract": 1,
  "version": ""#, env!("CARGO_PKG_VERSION"), r#"",
  "id": "rde",
  "name": "Chroma designs",
  "extensions": [".rde"],
  "reads": {"design": ["satin", "fill", "run"]},
  "writes": {"design": ["satin", "fill", "run", "manual"]},
  "guides": true
}"#);

fn read(name: &Path) -> Result<Document, String> {
    let data = std::fs::read(name).map_err(|e| format!("{}: {e}", name.display()))?;
    intent::document(&file::parse(&data)?)
}

fn write(doc: &Document, name: &Path) -> Result<Vec<Warning>, String> {
    let (bytes, warnings) = write::write(doc)?;
    std::fs::write(name, bytes).map_err(|e| format!("{}: {e}", name.display()))?;
    Ok(warnings)
}

fn main() -> ExitCode {
    Plugin { info: INFO, read: Some(read), write: Some(write), recognizes: None }.run()
}
