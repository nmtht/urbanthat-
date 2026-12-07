# Urban That Native — Urban Planning Studio

Native Rust / Bevy 0.15 / egui 0.31 / geo 0.29. The original TypeScript prototype remains available in the repository.

## Run
From repository root:
```sh
git checkout rewrite/rust-city-engine
git pull --ff-only origin rewrite/rust-city-engine
cargo run --release --manifest-path native/Cargo.toml
```
For verification:
```sh
cargo check --manifest-path native/Cargo.toml
cargo test --manifest-path native/Cargo.toml
```

## Navigation
Perspective view: right-drag orbit, Shift+right-drag pan in the view plane, Cmd+right-drag zoom (Ctrl alternative), Option+middle-drag orbit, wheel or trackpad scroll zoom. WASD moves the camera horizontally in view-relative directions, Shift accelerates. Keyboard motion is disabled while editing text or using a modal.

## Streets
Select (V), Straight (R, two clicks), Curve (C, three points), Freehand (F, drag), Edit nodes (M), Delete. Cmd/Ctrl+Z and Cmd/Ctrl+Shift+Z undo/redo street operations. Right inspector edits general and dedicated bus lanes, parking, planted verges, sidewalks, corner curvature and lamp spacing (6–60 m). The Snapping section controls endpoints, intersections, midpoints, centerlines, road edges for land tools and optional metric grid. Rounded junctions adapt approach length to acute angles and fall back to a convex hull if a sampled boundary self-intersects. This is still a conceptual street geometry model, not an engineering design solver.

## Structures
Bridge / Viaduct / Tunnel: choose tool, set deck height or depth, then click two endpoints. Bridge and viaduct geometry has approach ramps, railings and support columns. Tunnel has an underground alignment mesh and toggleable surface overlay with schematic portals. No terrain excavation or full road-graph integration yet. Short structures may require steeper ramps than the nominal 8%; verify grades separately.

## Land use
Draw zone: choose land use and metrics (residential, mixed, commercial, industrial, park, public), click polygon vertices, finish with Enter or click the first point. Inspect land / structures to select and edit metrics or delete the object. Roads and their junctions are excluded by polygon differences. Existing demo/OSM building footprints and previously allocated zones are preserved. Elevated corridors and tunnel entrances are also protected. Dedicated green polygons are allocated first, then rectangular lot modules and building footprints are placed wholly within the remaining buildable polygon, respecting setbacks, coverage, height and FAR. This is a conservative layout generator, not parcel cadastre or a frontage-aware building typology solver. Actual FAR may be below target.
Surface parking: draw a polygon, finish with Enter. Generates stalls 2.7 × 5.2 m and central aisles in admissible parts of the site. No access/turning validation.
Analytics: open from top bar. Includes centerline and lane lengths, junctions, gross street area, estimated lamps, structure lengths, zone area, floor area, achieved FAR, green area and parking capacity. Road areas are gross approximations (junction overlaps not deducted).

## Lighting
Continuous time slider. Night light gain controls lamp intensity; up to 128 nearby lights are active, with all poles retained. Ambient light is enhanced at night. Lighting is artistic, not a photometric simulation.

## Limitations
- Symmetric street profiles; no detailed traffic simulation or exact tangent circular fillets. Very short or tightly clustered junctions may still need geometry refinement.
- Structures are separate conceptual objects, not integrated into a routable 3D network. OSM bridge/tunnel layers filter intersection detection but do not yet infer real elevation.
- Zoning and structures do not yet share the street undo stack. Importing another OSM area replaces the current scene and clears planning objects. No project save/load.
- OSM raster picker displays one tile at a time; import covers a fixed area around chosen coordinates. OSM attribution: https://www.openstreetmap.org/copyright
- New geometry tests include acute and T junctions, profile widths and road subtraction. GitHub Actions macOS/Linux build workflow exists; this revision has not been locally compiled or visually verified.
