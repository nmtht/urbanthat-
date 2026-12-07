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

## View and navigation
T or the top-bar Perspective / Top control switches between perspective and true orthographic top view. Right drag orbits in perspective and pans in top view; Shift+right drag pans, Cmd/Ctrl+right drag zooms, wheel or trackpad scroll zooms. WASD moves horizontally, Shift accelerates. Fog and precipitation are disabled in top view.

## Unified tools
- **Edit:** V selects any supported design object; M edits vertices/endpoints; Delete removes it. In the right inspector, Scene objects permits explicit selection even where geometry overlaps. Elevated deck picking also tests the 3D surface. Properties depend on the selected object. Completed objects are selected automatically. Vertex edits preview before mouse release and reject invalid polygons.
- **Mobility:** Straight (R), Curve (C), Freehand (F), transit stops, surface parking. Edit street cross-sections via the shared inspector. Cmd/Ctrl+Z and Cmd/Ctrl+Shift+Z undo/redo street operations only.
- **Structures:** bridge, viaduct and tunnel. Choose type, cross-section, height/depth, ramp grade, pier spacing/width, deck thickness, barriers and structural style. Click two endpoints. Modify later using the shared inspector or M.
- **Land use:** zone drawing and inspection. Choose land use, morphology, FAR, height, floor height, coverage, setback, greenery, module size, seed and internal access width. Enter or click the first vertex to finish polygons.
- **Project:** draw the project boundary and press Enter. It scopes analytics and clips generated zoning/parking geometry. Context outside remains visible. Importing OSM replaces scene content; set boundary afterward.

## Mobility and structures
Street profiles support automobile lanes, bus lanes, BRT, cycle tracks, light rail/heavy rail, sidewalks, parking and planting. Stop creation requires a compatible road or track with sufficient arclength and acceptable curvature; the platform is projected onto the corridor. Orphan stops are hidden and excluded from metrics until they have a compatible location again. No operational routing or timetable simulation.
Bridge and tunnel sections use continuous swept meshes rather than overlapping boxes, with smooth cubic vertical ramps. Bridge carriageway, edge bands, rails and barriers follow the same height profile. Peak ramp grade is displayed and short spans can exceed the requested grade. Structural forms are illustrative, not structural analysis.

## Generation
Five distinct conceptual morphologies:
- Perimeter: boundary-following inset building band, courtyard, internal access loop and gate. Interior exclusion holes do not create extra building rings. Building depth is adjustable.
- Corridor: parallel elongated buildings oriented to the longest original zone edge.
- Point: at most one building across all developable components in a zone, density accumulated vertically within the height limit.
- Random: seeded variable footprints and rotations with buffered containment and separation tests.
- Cluster: compact groups around local open space.
Buildings use extruded polygon geometry, including courtyard contours. FAR, height, footprint cap, setback, road and existing building exclusions remain in effect. Green areas reserve dedicated polygons; natural planting uses reproducible rejection sampling and spacing, with optional grid planting. Internal access is conceptual only; public-road connectivity, emergency vehicle manoeuvrability and fire-code compliance are not validated. Actual FAR and green share may be below target on constrained sites.

## Analytics
Open Analytics. Mobility and Land use tabs, boundary-clipped lengths, zone filtering, achieved/target FAR, estimated profile areas, stops and parking counts. Street surface area remains a gross estimate rather than a polygon union.

## Graphics and environment
Low, Medium and High modes retain previous performance/detail tradeoffs. Environment window has spring/summer/autumn/winter palettes and artistic seasonal solar path, clear/overcast/rain/snow weather, precipitation intensity, and distance fog (linear or exponential, range, opacity and tint). Snowy ground/roofs and foliage colours depend on season. Precipitation uses animated scene lines in medium/high; no accumulation, wetness physics or meteorological simulation. Fog and weather are visual effects, not geographically calibrated conditions. The solar model is an illustrative northern-temperate approximation.

## Limitations
- Symmetric street profiles, schematic rail lines and conceptual infrastructure without routable graph or terrain excavation.
- No full-project save/load or unified planning-object undo/redo.
- OSM map picker is tile-based and imports a fixed area.
- Regression tests cover geometry, boundary clipping, morphology, stop placement and smooth bridge sections, including 3D picking. GitHub Actions macOS/Linux workflow is configured. This revision has not been locally compiled or visually verified.
