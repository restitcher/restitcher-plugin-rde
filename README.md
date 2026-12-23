# restitcher-plugin-rde

Opens Chroma designs (`.rde`) in [Restitcher](https://github.com/restitcher/restitcher), which can then save them for other embroidery programs.

> **No affiliation.** This is an independent project. It is not affiliated with, endorsed by or supported by Ricoma, the maker of Chroma, or any
> other company. Names and trademarks belong to their owners and are only used to say which files are meant.

For your own designs and for designs you may edit.

## Install

Put the program `restitcher-plugin-rde` (Windows: `restitcher-plugin-rde.exe`) next to `restitcher`. `restitcher plugins` should then list it.

```
restitcher convert design.rde design.svg
```

There are no ready-made downloads yet. To build it, put the Restitcher sources next to this folder, in a folder called `restitcher`, and run
`cargo build --release`. The program is then in `target/release`.

## What comes over

- **Fills, satins and lines** as shapes you can edit and resize, in the order they are sewn, with their threads and trims.
- **Measured from the stitches,** because it isn't known where Chroma keeps these settings: spacing, stitch length and row angle. They are marked as
  guessed.
- **Lettering and other objects without an outline** get their edges from their stitches. They sew right, but are rougher to edit.

Not read: underlay, pull compensation and Chroma's other settings. Objects of one to three stitches are left out. Restitcher tells you about both.

It only reads; it can't save `.rde` files. How the files are put together is in [`src/file.rs`](src/file.rs). It was worked out from sample files; no
part of Chroma or its manuals is used. The samples are not in this repository: the files for the tests are built in code.

## Tests

`cargo test`. After a change, also sew a design in the program you convert to and compare it with the original: stitch count, thread length and covered area.

## License

[MIT](LICENSE-MIT) or [Apache 2.0](LICENSE-APACHE), as you like.
