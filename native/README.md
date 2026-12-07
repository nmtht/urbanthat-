# Urban That Native — Street Design Studio

Native Rust / Bevy 0.15 / egui 0.31. The original TypeScript prototype remains available in the repository.

## Run
From the repository root:
```sh
git checkout rewrite/rust-city-engine
cargo run --release --manifest-path native/Cargo.toml
```
For a faster compilation check:
```sh
cargo check --manifest-path native/Cargo.toml
cargo test --manifest-path native/Cargo.toml
```

## Workspace
- Import map: OSM raster tile picker with coordinate search, tile navigation and Overpass geometry import.
- Left: Select (V), Straight (R, two clicks), Curve (C, three points), Freehand (F, drag), Edit nodes (M, select a street and drag a sampled vertex).
- Right: New street defaults in drawing modes; selected street properties in selection and node editing modes. Configure general lanes, lane width, dedicated bus lanes, parking, planted verges, sidewalks, corner curvature, lamp poles.
- Bottom: continuous time-of-day slider, dawn/noon/dusk/night shortcuts.
- Camera: right drag orbit, Shift+right drag pan, Ctrl+right drag zoom, wheel zoom. Esc cancels the tool; Delete removes selected street. Cmd/Ctrl+Z undo; Cmd/Ctrl+Shift+Z redo.

## Geometry
Centerlines and profiles are authoritative. Roads use mitered ribbon surfaces with batched material meshes. Same-layer intersections are spatially indexed and grouped into nodes with oriented arms. Approach segments are trimmed, and quadratic transitions connect the junction boundaries. Zebra crossings and stop lines are generated as visual markings. Green verges can include trees; poles are placed at 30 m intervals with a capped number of point lights.

## Limitations
- Symmetric profiles only; bus lanes are a fixed pair. No lane-level routing, traffic simulation, asymmetric lane arrangement or exact civil-engineering circular fillets yet.
- Quadratic corner curves are an approximation. Tight junction clusters, acute angles and complex overlapping road corridors require further validation; bridge/tunnel layers filter intersection detection but do not yet create elevation geometry.
- OSM map still uses one tile at a time; import covers a fixed area around chosen coordinates. OSM attribution: https://www.openstreetmap.org/copyright
- Time of day is an artistic lighting model, not an astronomically/geographically accurate sun simulation. Night lighting has a 48 point-light cap.
- Node editing manipulates sampled vertices rather than persistent parametric spline controls. Full project save/load and zoning are not implemented.
- GitHub Actions workflow added for macOS/Linux cargo check and tests. Compilation and rendering of this revision have not yet been verified.
