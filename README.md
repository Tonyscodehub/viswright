# Viswright

A clean-room diagramming application written entirely in Rust – a companion to Mailwright and Wordcraft in the Office-Alternatives family. Single native executable for Windows, Linux and macOS.

## Features

- **Shapes** – about 100 built-in masters across Basic Shapes, Flowchart, Arrows & Callouts, Containers & Swimlanes, UML, Network & IT, BPMN, Org Chart and Entity Relationship; searchable shapes panel with drag-and-drop
- **Visio shapes** – import Visio stencils (`.vssx`, `.vssm`) or the masters of any `.vsdx`/`.vstx` into **My Shapes** (File › Import Visio stencil, the *More shapes…* button, or drop the file on the window); kept between sessions
- **Visio drawings** – open `.vsdx`/`.vsdm`/`.vstx` (masters, style sheets, groups, shape data, hyperlinks, pictures, glued connectors) and save or export `.vsdx`
- **Connectors** – right-angle, straight and curved; glue to connection points or dynamically to shapes, follow shapes as they move; drag from a shape's connection point to draw one; adjustable middle segment; nine arrowhead styles including crow's foot and UML diamonds
- **Quick connect** – hover a shape and click a blue arrow to add a connected copy
- **Editing** – select, rubber-band, move, resize, rotate (Shift for 15° steps), flip, nudge; dynamic alignment guides and grid snapping; group and ungroup; z-order; align, distribute and same-size; lock; Format Painter; cut/copy/paste/duplicate; unlimited-style undo and redo
- **Text** – in-place editing, font size, colour, bold, italic, underline, monospace, horizontal and vertical alignment; `---` lines make UML/ER compartments; labels on connectors
- **Containers and swimlanes** that carry their contents when moved
- **Pages** – multiple pages with rename, reorder, duplicate; page sizes A0 to A5, Letter, Legal, Tabloid, custom, portrait/landscape, size-to-fit, background colour
- **Layers** – visible, locked and printable flags per layer
- **Data** – shape data fields, hyperlinks (Ctrl+click), comments; show data on the page; shape data report to CSV
- **Data-driven diagrams** – org charts and flowcharts generated from CSV, with automatic layout
- **Auto-layout** – hierarchical (top-to-bottom, left-to-right), circular and grid
- **Themes** – eight colour themes for the page or selection
- **Find and replace** across all pages
- **Export** – PDF (all pages, vector), PNG (any scale, optional transparency), SVG, VSDX; print via PDF
- **Pictures** – insert PNG, JPEG, GIF or BMP, or drop them on the window
- Rulers in millimetres or inches, grid, zoom (Ctrl+wheel), pan, light and dark interface

Native file format: `.vwd` (JSON).

## Downloads

Release builds for all three platforms are produced by GitHub Actions on every `v*` tag:

| Platform | File |
|---|---|
| Windows x64 | `Viswright-windows-x64.zip` |
| Linux x64 | `viswright_<version>_amd64.deb`, `Viswright-linux-x64.tar.gz` |
| macOS (Apple Silicon and Intel) | `Viswright-macos-universal.zip` |

The macOS build is ad-hoc signed, not notarised: the first time, right-click the app and choose **Open**.

## Building

```sh
cargo build --release          # native build
cargo test --release           # unit tests (geometry, routing, VSDX round-trip, stencil import, export)
```

Cross-compiling the Windows build from Linux:

```sh
sudo apt install gcc-mingw-w64-x86-64
rustup target add x86_64-pc-windows-gnu
cargo build --release --target x86_64-pc-windows-gnu
```

## Security

Drawings, stencils and pictures are treated as untrusted input; see [SECURITY.md](SECURITY.md) for the limits applied and how to verify downloads with the published SHA-256 checksums.

## Compatibility notes

- Binary `.vsd`/`.vss` files (Visio 2010 and earlier) are not supported; re-save them as `.vsdx`/`.vssx`.
- Visio ShapeSheet formulas are not evaluated; Viswright reads the stored cell values, which Visio always writes.
- Imported group masters are flattened into a single shape that keeps each part's colours.

Viswright is an independent project and is not affiliated with or endorsed by Microsoft. Visio is a trademark of Microsoft Corporation.
