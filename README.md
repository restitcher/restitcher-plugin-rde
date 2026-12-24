# restitcher-plugin-rde

Opens Chroma designs (`.rde`) in [Restitcher](https://github.com/restitcher/restitcher), which can then save them for other embroidery programs.

> **No affiliation.** This is an independent project. It is not affiliated with, endorsed by or supported by Ricoma, the maker of Chroma, or any
> other company. Names and trademarks belong to their owners and are only used to say which files are meant.

For your own designs and for designs you may edit.

## Install

1. Download the file for your system from the [releases](https://github.com/restitcher/restitcher-plugin-rde/releases): `windows-x64.exe`, `macos`, `linux-x64`
   or `linux-arm64`. If yours isn't there, build it (below).
2. Drop it on the Restitcher window and choose "Add it".

Without the app: `restitcher add-plugin FILE`, then `restitcher convert design.rde design.svg`.

The downloads are not signed. `SHA256SUMS.txt` on the release page shows whether one arrived intact.

**To build it,** put the Restitcher sources next to this folder, in a folder called `restitcher`, and run `cargo build --release`. The program is then in
`target/release`.

## What comes over

- **Fills, satins and lines** as shapes you can edit and resize, in the order they are sewn, with their threads and trims.
- **Measured from the stitches,** because it isn't known where Chroma keeps these settings: spacing, stitch length, row angle and the directions in a
  satin. They are marked as guessed.
- **Lettering and other objects without an outline** get their edges from their stitches. They sew right, but are rougher to edit.

Not read: underlay, pull compensation and Chroma's other settings. Objects of one to three stitches are left out. Restitcher tells you about both.

It only reads; it can't save `.rde` files. How the files are put together is in [`src/file.rs`](src/file.rs). It was worked out from sample files; no
part of Chroma or its manuals is used. The samples are not in this repository: the files for the tests are built in code.

## How well it does

Restitcher has a [bar for plugins](https://github.com/restitcher/restitcher/blob/main/docs/PLUGINS.md#the-bar): at least five different designs, sewn before
and after, have to pass `restitcher compare`. This plugin passes it for reading (December 2026): 15 of 16 designs from 1,500 to 17,600 stitches,
converted to Ink/Stitch and compared with Chroma's own stitches. The last one missed by a hair, with nothing to see. The designs are private, so
they aren't here.

Expect small differences: up to 25% more thread in designs with many small satins, because Ink/Stitch adds its own underlay, and more trims.

## Tests

`cargo test`. After a change, also sew a design in the program you convert to and compare it with the original: stitch count, thread length and covered area.

## License

[MIT](LICENSE-MIT) or [Apache 2.0](LICENSE-APACHE), as you like.
