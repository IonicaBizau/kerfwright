# Kerfwright

Kerfwright brings together a complete set of 2D and 2.5D design tools with advanced 3D modeling capabilities, allowing you to create detailed 3D relief models and machine them using a wide range of powerful CNC machining strategies. Featuring the same familiar design environment and intuitive workflow, it provides everything you need to design, model, and produce projects from simple 2D cuts to complex 3D carvings.

**[Donate with PayPal](https://paypal.me/ionicabizau)** - Kerfwright is free to use and paid for by donations. If you download it, please give what it is worth to you.

**[Website](https://ionicabizau.github.io/kerfwright/)** | **[Download](https://github.com/IonicaBizau/kerfwright/releases/latest)**

![Kerfwright showing a sign and its profile toolpath](docs/img/profile.png)

For Windows, macOS and Linux, written in Rust, with its own code, design and artwork.

**Not built yet:** two-sided and rotary jobs, multiple sheets, 3D sculpting and two-rail sweep, text on a curve, bitmap tracing, scissors trim, dimensions, and fluting, texture, prism and moulding toolpaths.

**Run it:** `cargo run --release`   **Sample project:** `cargo run --release -- --demo`

## What it does
- **Layout:** design panel on the left, 2D and 3D views in the middle (single or tiled), toolpaths on the right, with the toolpath list always in view below them. Right-click toolpaths, vectors, points, layers and components for their menus.
- **Draw:** shapes, polylines, arcs, curves, node editing, editable text, layers, align, weld/subtract/overlap, offset, rounded corners, array and circular copies, measuring. Imports SVG and DXF; exports both.
- **Components:** surfaces raised from vectors, pictures (white is high), STL models and library heightmaps. Exports STL.
- **Toolpaths:** profile with tabs, ramps (smooth, zig zag, spiral, or along the lead in), leads, a separate last pass and a choice of cutting order; pocket, V-carve, engrave, drill, 3D roughing and finishing.
- **Templates and job sheets:** reuse toolpath settings in other projects, and print a summary for the machine.
- **Nesting:** packs parts by true outline with a set gap, rotation and copies.
- **Inlays:** matching pocket and plug, V-carved or straight-sided.
- **Preview:** simulated cutting with the real cutter shapes, and time estimates.
- **G-code:** GRBL, LinuxCNC, Mach3/4 and Fanuc style.
- **Library and plugins:** 353 bundled items, all adjustable. See [docs/PLUGINS.md](docs/PLUGINS.md).

## Donation prompts
The app asks for a donation at first start, after saving G-code and after the first finished preview of a session. Switch this off in Edit > Options.

## Before you cut
Set feeds and speeds for your own machine in Toolpaths > Tool Database, check the preview, and run an air cut first.
The G-code has not been tried on a physical machine.

## Limits
- Opens `.kerf` projects. Bring drawings in from other programs as SVG or DXF.
- Curves are cut as short straight moves (G1); arcs (G2/G3) are not written.

## Code
`crates/kerf-core` has the geometry, toolpaths, simulator, G-code and plugins; `crates/kerfwright` is the interface; `plugins` holds the bundled packs.
Tests: `cargo test --release --workspace`. Packages: `packaging/package.sh`, or the GitHub workflow for all three systems.
