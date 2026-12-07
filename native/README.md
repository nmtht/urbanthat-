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
The editor starts with empty terrain. Import map is optional.

## Workspaces
- **Mobility:** Select (V), Straight (R, two clicks), Curve (C, three points), Freehand (F, drag), Edit nodes (M), transit stops and surface parking. Select an existing street to edit it. Set the default cross-section before drawing.
- **Structures:** bridge, viaduct, tunnel and object inspector. Set the height, target ramp grade, pier spacing/width, deck thickness, barriers, structural style and cross-section before drawing two points. Inspect an existing structure to modify its parameters and endpoint coordinates. Girder, cable-stayed and side-truss conceptual forms.
- **Land use:** zone drawing and inspection. Choose land use, typology, FAR, height, floor height, coverage, setback, green share, lot module and internal access width. Enter or click the first vertex to finish the polygon.
- **Project:** draw a project boundary and press Enter. It scopes analytics and clips generated zoning/parking geometry. Context outside the boundary remains visible. Clear boundary for whole-scene metrics. Define the boundary after OSM import because import replaces scene content.

## Mobility and navigation
Perspective: right-drag orbit, Shift+right-drag pan, Cmd/Ctrl+right-drag zoom, Option+middle-drag orbit, wheel or trackpad scroll zoom. WASD moves the camera horizontally in view-relative directions, Shift accelerates. Cmd/Ctrl+Z and Cmd/Ctrl+Shift+Z undo/redo street operations. Escape cancels the tool.
Street profiles support automobile lanes, bus lanes, BRT (two 3.75 m lanes), two cycle tracks with independent width control per profile (symmetric), two-track light rail or heavy rail, sidewalks, parking and planting. Select the Railway preset for a rail-only alignment. Rail geometry is schematic and not a turnout or signalling design. Stops support bus, BRT, light rail and rail platform lengths and shelters. Snap controls: endpoints, intersections, midpoints, centerlines, road edges and grid.
OSM import includes basic rail, light_rail, tram and subway ways; individual OSM track ways are simplified to corridor profiles and may overrepresent tracks.

## Generation
Five conceptual morphologies: perimeter courtyard blocks, seeded variable footprints, point buildings, elongated corridor buildings and clustered groups. Fifth mode (cluster) was selected as a design default. Roads/junctions, existing footprints and prior allocations are excluded. Dedicated green polygons are reserved, followed by internal access corridors. Larger sites use connected orthogonal grids within each buildable component; narrow sites use an edge lane. The largest connected internal access polygon is retained. Building footprints are checked against the remaining region, with FAR, setbacks, height and coverage limits. Building floor area is distributed across selected footprints. Actual FAR may be below target.
Internal access is conceptual only: connection to public roads, emergency vehicle turning radius, gradient, and regulatory fire-service access are not validated. Nonrectangular sites may yield incomplete perimeter forms or no buildings where constraints cannot be met.

## Analytics
Open Analytics from the top bar. Switch Mobility / Land use. Road lengths are clipped to the project polygon, junctions and stops counted within it, zoning/parking metrics are generated inside it. Chart bars have tooltips; land use has zone selection and achieved/target FAR comparisons. Existing footprint totals are reported separately. Street profile area and lamp counts are gross estimates, not a unioned cadastral area; bridge/viaduct and tunnel lengths are reported separately.

## Graphics
Low: no dynamic street lights, trees or solar shadows. Medium: shadows, vegetation, up to 48 nearby active lights. High: up to 128 nearby lights, procedural tiled surface materials, sleeper detail, facade glazing geometry and finer structure mesh segments. Dawn/dusk use continuous solar elevation, warm twilight colour, enhanced ambient illumination and light intensity. Material textures are illustrative, not calibrated scanned PBR assets. No guaranteed FPS benchmark.
Performance: shared street material batches, cached procedural textures and road exclusion polygons, cached mobility totals, batched building walls/roofs/glazing, no mesh rebuild just for street selection, deferred expensive updates during slider drags. Geometry changes still rebuild the full relevant layer.

## Limitations
- Symmetric profiles; no detailed traffic simulation, routable lane graph, exact railway turnout geometry or exact civil engineering fillets. Very short or tightly clustered junctions may still need geometry refinement.
- Structures are separate conceptual objects, not integrated into a routable 3D network. No terrain excavation; short ramps can exceed requested design grade. Deck structural styles are illustrative, not load-bearing designs.
- Zoning and structures do not yet share the street undo stack. No project save/load.
- OSM raster picker displays one tile at a time; import covers a fixed area around chosen coordinates. OSM attribution: https://www.openstreetmap.org/copyright
- Tests include acute and T junctions, profile widths, polygon subtraction, boundary-clipped lengths and building mesh batching. GitHub Actions macOS/Linux build workflow exists; this revision has not been locally compiled or visually verified.
