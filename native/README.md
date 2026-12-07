# Urban That Native

Experimental Rust rewrite, separate from the original TypeScript prototype.

## Run
Install Rust stable via rustup. From repository root:
```sh
cargo run --release --manifest-path native/Cargo.toml
cargo test --manifest-path native/Cargo.toml
```
For real OSM context (Amsterdam example):
```sh
cargo run --release --manifest-path native/Cargo.toml -- 52.373 4.895
```
Right mouse: orbit. Middle mouse: pan. Wheel: zoom.
OSM data © OpenStreetMap contributors (ODbL): https://www.openstreetmap.org/copyright

## Implemented
Native Bevy 0.15 viewport, physically based materials, sun shadows, street cross sections, facade window geometry, courtyard demo blocks, concave footprint triangulation, Overpass POST with fallback endpoint and height tags.

## Not yet implemented
Interactive road and zoning brushes, topology-aware junctions, arbitrary parcel subdivision, FAR-driven massing, multipolygon relations and holes, async OSM loading and local cache, save/load, undo/redo, map selection, LOD and batching. Local projection is an approximation. Demo is a fixed grid, not a general urban generator. Compilation, visual quality and performance are not verified yet.

## Architecture target
Road graph -> planar faces -> buildable blocks -> frontage parcels -> constrained building envelopes -> facade/roof meshes. Keep authoritative geometry in f64 local meters; GPU meshes are derived f32 data. Use incremental dirty regions and separate render cache. Never use render entities as authoritative planning data.
