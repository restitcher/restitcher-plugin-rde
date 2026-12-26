# restitcher-plugin-rde

Moves Chroma designs (`.rde`) to other embroidery programs, and designs from other programs to Chroma. A plugin for [Restitcher](https://github.com/restitcher/restitcher).

> **No affiliation.** This is an independent project. It is not affiliated with, endorsed by or supported by Ricoma, the maker of Chroma, or any
> other company. Names and trademarks belong to their owners and are only used to say which files are meant.

> **Writing `.rde` files is new and has not been tested in Chroma yet.** We don't have the program. The files follow everything we could learn from
> real ones, but nobody has loaded one so far. Look at the design in Chroma before you sew it, keep your original, and please
> [tell us](https://github.com/restitcher/restitcher-plugin-rde/issues) whether it worked: which version of Chroma, and what looked wrong.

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
- **From Chroma's settings:** the underlay, how close the rows of a fill are, how far a fill goes past its edge, and where the thread is cut.
- **Measured from the stitches:** stitch length, row angle and the directions in a satin. They are marked as guessed.
- **Letters** that Chroma sews as satin: their outline is taken apart where the file says, with the directions and the pull compensation from the file.
- **Wave fills** with the line their rows follow. Programs that can't do that get the finished lines.
- **Lettering** as the shapes of its letters, in a group. On a curve or with several lines the edges come from the stitches: it sews right, but is
  rougher to edit. So do other objects without an outline.

Not read: a few rare kinds of underlay, how often a line is sewn, and Chroma's other settings. Objects with less than four stitches are left out.
Restitcher tells you about both.

### To Chroma

- **Satins, fills, lines and loose stitches,** each with its outline, its settings and its stitches, in order, with threads, cuts and stops.
  Lettering comes as the shapes of its letters.
- **Settings:** density, stitch length, row angle, directions in a satin, underlay, start and end, and whether the thread is secured.
- **Only in the stitches,** because it isn't known where Chroma keeps them: split satins, lines sewn more than once, and
  patterns. They are lost if Chroma makes the stitches anew. Restitcher lists the objects.

How the files are put together, and how sure each part is, is in [`FORMAT.md`](FORMAT.md). It was worked out from sample files; no part of Chroma or its
manuals is used. The samples are not in this repository: the files for the tests are built in code.

## How well it does

**Reading.** Restitcher has a [bar for plugins](https://github.com/restitcher/restitcher/blob/main/docs/PLUGINS.md#the-bar): at least five different designs, sewn before
and after, have to pass `restitcher compare`. This plugin passes it for reading (December 2026): 15 of 16 designs from 1,500 to 17,600 stitches,
converted to Ink/Stitch and compared with Chroma's own stitches. The last one missed by a hair, with nothing to see. The designs are private, so
they aren't here.

**A larger check was less kind:** of 47 designs that nobody had looked at while working on the plugin, 31 pass, and 40 are within 10% of the original's
thread. So look closely at a converted design.

Expect small differences: up to 25% more thread in designs with many small satins, because Ink/Stitch adds its own underlay, and more trims.

**Writing.** 56 free designs made with Embrilliance were written as `.rde` (December 2026). The stitches in all 56 pass `restitcher compare` against what
was meant to be sewn, and 53 pass against the stitches of the original program. Sewn again from only the outlines and settings in the files,
with lines repeated and satins split as in the stitches, 51 of the 56 still pass. This says nothing about Chroma itself: see above.

## Tests

`cargo test`. After a change, also sew a design in the program you convert to and compare it with the original: stitch count, thread length and covered area.

## License

[MIT](LICENSE-MIT) or [Apache 2.0](LICENSE-APACHE), as you like.
