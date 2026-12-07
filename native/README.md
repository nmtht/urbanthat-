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

## Network and architectural editor (current iteration)
- Global selection now includes generated and imported OSM buildings. Click a roof/facade in perspective or a footprint in top view; choose Properties in the right inspector. Scene objects also permits explicit selection.
- Building attributes: five architectural presets (European masonry, brick, modernist, contemporary glass, industrial/concrete), green roof, balconies, glazing and facade colour, and a use for each floor. Generated floor-use areas are reported in Analytics. Overrides are keyed to the quantized footprint; major zone regeneration can change the identity. Building footprint/height remain controlled by the zone generator or the imported source.
- LOD: base walls and roofs are batched by 120 m tiles and material. Medium-distance facade windows and near-detail trim, balconies, roof parapets, traffic signals, lamp bases and street furniture use distance-based visibility with hysteresis. High quality adds the closest detail tier. Medium/High lamp output is doubled to 36,000 lm × night gain, with cantilever arms, housings and downward-facing light sources. Signals are static visualization, not a traffic simulation.
- Road endpoints snap to all sampled vertices. Tolerant endpoint-to-segment contacts generate junction arms even where a new street begins at an existing internal vertex. Bridge/viaduct endpoints participate in street junction construction; connecting roads snap to their ends. Moving a structure endpoint moves directly attached street endpoints, subject to minimum lengths. Bridge and tunnel edges are part of the geometric graph, which splits same-layer streets at intersections and attaches structures only at their endpoints. Crossings under bridge interiors do not create an at-grade connection. Analytics reports graph nodes, edges and components for the full scene. It is not a lane-routing or traffic simulation graph.
- Fire access: Mobility > Fire access road creates an editable street with a default 6 m single carriageway. Zone settings include automatic connection to an adjacent motor-road axis, width and clearance references based on the zone height, and candidate 15 × 15 m turning pads. The perimeter courtyard loop reserves a facade clearance strip and entrance gate. Auto links reserve polygon area from buildings and green patches, and their connector axes enter the geometric graph. Internal generated access surfaces do not yet have a fully routable lane graph. Inspect zones for connection and turning-pad counts and warnings. Links are limited to a local 80 m search, reject collisions with existing buildings and selected obstacles, and can fail on constrained sites.
- Normative references: SP 42.13330.2016 (urban planning); SP 4.13130.2013, section 8.1 (changes 1–4, as applicable in December 2026): preliminary width references 3.5 m up to 13 m, 4.2 m above 13 through 46 m, 6 m above 46 m; facade distance references 5–8 m through 28 m and 8–10 m above 28 m; 15 × 15 m turning pads. Amendment 5 takes effect 2027-01-01. These are geometric planning checks, not a certificate of regulatory compliance. Full facade coverage, access by fire class, all dead-end turn intervals, swept paths, structural loading, hydrants, actual building heights and fire breaks require separate validation.
- Bridge barriers use continuous parapets, top rails and detail-dependent metal posts. Street signals, stop benches and bins are schematic static objects.
- All geometry remains concept-design level. No project save/load or unified undo/redo; street-only undo can desynchronize moved structure connections. LOD reduces rendered detail, not all geometry generation or memory; no benchmark or GPU visual validation has been performed.
