# How a `.rde` file is put together

Worked out from 127 different sample files (19,198 objects), by comparing their settings with their own stitches. No part of Chroma or its
manuals was used. 107 of the files are version 21, 20 are version 19. This plugin reads both and writes 21.

How sure something is:

- **measured**: the number was compared with the stitches of many objects, and it fits.
- **seen**: it is the same, or goes along with something visible, in the samples. Nobody has measured what it does.
- **guessed**: it would make sense.
- **usual**: not known. New files get the value that most samples have.

Numbers are little-endian. Lengths are in 0.1 mm, y points down. A text is a u32 length and UTF-16.

## Head, 0xa0 bytes

| At | What | How sure |
|---|---|---|
| 0x00 | `HE`, u16 version | seen |
| 0x04 | u32 needle points in all objects together | measured, exact |
| 0x08 | u32 threads that are used (the list can have more) | measured in 105 of 107 |
| 0x0c | u32 width, u32 height of the stitches | measured, within 1 |
| 0x3a | 1 | usual (85 of 107) |

The rest is 0. 0,0 is most likely the middle of the hoop (guessed from section 0x0a). Where a design lies says nothing about its place on the hoop: Chroma puts every design in the middle when it exports it.

## Sections

From 0xa0 to the end: u8 tag, u32 length, content. The order is always 1, 2, 3, 5 - 0x0c, 4, 0x0d - 0x11, then the objects in sewing order.

| Tag | What | How sure |
|---|---|---|
| 0x01 | a picture of the design, a BMP of 90 x 90 pixels with 24 bits | seen. The plugin draws its own |
| 0x02 | threads: u32 count, then red, green, blue, 0, three texts (number, name, maker), `00 28 00 00` | seen; the last four bytes: usual |
| 0x0a | 1, -1270, -1270, 1270, 1270 | usual; a square of 254 mm, guessed: the hoop |
| 0x64 - 0x6a | objects | below |
| others | mostly zeros, the same in all samples or in most | usual; the numbers are in `src/pack.rs` |

Sections 4 to 6 can hold names and paths from the computer a design was made on. The plugin writes them empty.

## Objects

0x64 has only stitches, 0x65 is a column, 0x66 an area, 0x67 a line. 0x68 is lettering, see below. 0x69 and 0x6a are rare. These
three are not written.

The content is mixed: every byte XOR the next number of `n = n * 1103515245 + 12345`, of which bits 16 to 23 count. `n` starts as the length of the
content.

| What | How sure |
|---|---|
| u16 thread, u32 count, then for each needle point: f32 x, f32 y, u8 flag | measured |
| flag 2: the thread is cut after this point | measured against Chroma's own DST files, 1146 of 1157 |
| flag 4: the first point of a new thread, with two more bytes 0 | seen, always for a new thread; in half of the files also for the first |
| other flags (1, 9, 22) | not known, not written |
| text: name | seen |
| u32, 0 in three of four objects | usual |
| u32 2, u8 0, u32 1, u8 0 | seen, always. An object without a shape ends here |
| u8 the tag again, u32 number of outlines | seen |
| each outline: u32 nodes; each node: u8 corner, u8 0x80 = without handles, point, [handle before, handle after] | seen; corner: nodes with 0 never have a bend between their handles |
| u32 number of lines across; each: u16 outline, f32 place, u16 outline, f32 place, u8 | measured. 1: a direction. 2: a cut that takes a shape with branches apart into plain columns, or opens a ring |
| start and end: u32 outline, f32 place | measured |
| u32 622, the settings | below |
| u32 0, text `100`, u32 0, text `100` | usual |
| u32 count, f32 numbers, text: the pattern | seen: `Satin`, `Tatami` with 25, `Random`, `Brick`, `Corn`, `Smooth` |
| u32 0, u32 nodes of one more line, seldom there, u32 0 | measured: the wave. Every row of the area is a copy of this line, moved over by the distance between rows |
| text `100`, 8 bytes 0, text `100`, u32 0 | usual |

A closed outline ends in the point it starts from. A *place* is how far along the outline something is, as a share of its length.

- **Column:** two outlines that run the same way. The first line across joins their starts (6503 of 6539), the others say how the stitches lie.
  It starts at place 0 of the first side, where the first stitch is, and ends at place 1 of either side, where the last one is (5444 of 5481). When the
  stitches go there and back it ends at place 0, and a few end partway. The stitches end exactly on the sides.
- **Column with closed outlines:** a letter, for example. The cuts take it apart; every part is a column. With a single direction all stitches of a
  part are parallel to it.
- **Area:** the first outline, then holes. One line across; its angle is the angle of the rows (median 1 degree off).
- **Line:** no lines across; from place 0 to place 1.
- **Tatami, 25:** every row starts 25% of a stitch farther along than the one before. Measured for 25; that other numbers work the same is guessed.

### Files of version 19

The same, except: the bytes around the tag before the outlines are 7 (`02 00 00 00`, 0, 1, the tag) instead of 11, and the settings are 460 bytes
instead of 622. The 460 are the first ones of the list below, at the same places. Measured: all 3,654 objects in 20 files read to their end.

### Settings, 622 bytes

| At | What | How sure |
|---|---|---|
| 0 | f32 density. Satins: distance on the same side (1.03 - 1.07 times that; not in petals and other fans, they are sewn with less). Fills: distance to the next row but one | measured |
| 4 | f32 stitch length of lines | measured |
| 9 | f32 stitch length in the rows of a fill | measured, exact |
| 17 | u8 how the rows of a fill run: 13 along the extra line (a wave), 5 straight. 8 was in 6 fills, not known | measured: 13 in all 108 waves and nowhere else |
| 18, 19 | u8 the thread is secured at the start, at the end | measured |
| 25 | u8 underlay: 0 none, 2 a center line there and a zigzag inside the edges back, 4 a line there and a zigzag up to the edges back, 8 rows across a fill (on a satin: nothing). Added to them: 1 a line along the edges, 16 rows far from each other, 64 a center line. So 5 is a line along the edges and a zigzag there and back, 69 the same with a center line there and the zigzag back | seen in pictures; in 2 and 4 each layer is sewn once, not there and back |
| 26 | f32 half the distance between the rows of underlay in a fill | measured for 20 and 50, about 900 fills |
| 30 | f32 distance of the underlay's zigzag on the same side | measured |
| 38 | f32 how far the underlay stays from the edge | measured for 2 and 6 |
| 42 | f32 stitch length of the underlay | measured for 15 and 30 |
| 47 | u8 shorter stitches inside of tight curves | seen |
| 52 | u8 0 satin, 2 rows | measured |
| 67 | u8 2: the thread is cut after this object, 0: it is not. Chroma goes by this, not by the flag of the last point, when it makes the stitches again | measured: the two agree in all but 9 of 38,900 objects |
| 85 | u8 only in version 19, for lines: 0 once, 5 there and back, 6 every stitch three times. In version 21 it is 0 and the outline itself goes back | measured: right for 1,792 of 1,807 lines |
| 106 | u8 pull compensation of satins with a closed outline: 2 to 5 are tenths of a millimeter on both sides, 1 is 0.4 mm on one of them. With two open sides it is always 0 in version 21; in version 19 it counts there too. In fills: tenths of a millimeter at both ends of a row, 1 too | measured on about 400 satins; fills on the samples that have it |
| 110 | u8 1: a ragged edge. The rows of a fill end 0.3 to 1.0 mm farther out, 0.6 on average, the same in big and small shapes | measured |
| 145, 181 | u8 5 and 1 in satins, 0 and 0 in fills | usual |
| 335 | red, green, blue `ff a3 b1` | usual |
| rest | `Settings::new` in `src/pack.rs` has all numbers that aren't 0 | usual |

Not found: the split length of wide satins, how often a line is sewn. The plugin doesn't make up a place for them. It says so when a
design has them. The pull compensation of satins is read, but not written: there the sides are moved.

### Lettering, 0x68

The stitches of all letters are one list, in the order they are sewn. After the name:

| What | How sure |
|---|---|
| 4 bytes, then the 11 bytes with the tag, u32 0 outlines, and lines, settings and texts as in other objects. These settings count for all letters | measured |
| u32 number of letters; for each: u32 parts; for each part: 14 bytes 0, the 11 bytes with a tag (0x65, 0x67, 0x6a), outlines, lines, settings, texts. The settings are the usual ones and don't count | seen |
| u32 number of characters, spaces too; 119 bytes for each: u16 the character at 0, f64 x at 39 and y at 47: how far it was moved by hand | measured |
| text: the font. 6 bytes, 2 f64, then a matrix of 4 x 4 f64 that puts the letters on the cloth, in 0.1 mm | measured |

With these the shapes are within 1.5 mm of their stitches in 42 of 55 letterings. The others are on a curve or have several lines; how those are put
in place isn't known, so the plugin takes their shapes from the stitches. Which stitches belong to which part isn't in the file either: they are shared
among the parts, in order, by where they are.

## How it was checked

- In 107 different files all objects of type 0x64, 0x65, 0x67 and 0x69 come out byte for byte the same when they are read and written again; so do
  0x66 without the extra curve.
- Written files were taken apart by a second parser, and sewn again from only their outlines, directions, starts, ends and settings. That gives the
  stitches in the file in 51 of 56 designs. It shows that shapes and stitches belong together.
