# Urban That Native — Urban Planning Studio

Native Rust / Bevy 0.15 / egui 0.31 / geo 0.29. The original TypeScript prototype remains available in the repository.

## Run
From repository root:
```sh
git checkout feature/architectural-atlas
git pull --ff-only origin feature/architectural-atlas
cargo run --release --manifest-path native/Cargo.toml
```
For verification:
```sh
cargo check --manifest-path native/Cargo.toml
cargo test --manifest-path native/Cargo.toml
```
The editor starts on synthetic hills. New projects start flat. Map import is optional.

### Opening local projects and atlases
In **File → Open** (Ctrl/Cmd+O), **Choose file…** opens the system file picker with an .urbanthat filter. **Paste** replaces the entire path from the clipboard (including Windows Explorer's quoted paths and copying a single file/folder directly); manual entry remains available. A chosen path is only a candidate, and Open must still be clicked. Save As uses the same native picker; if no extension is supplied it adds .urbanthat, and the application's existing overwrite/backup confirmation is unchanged.

In **Territory → GIS → Autonomous atlas**, **Choose folder…** opens the system folder picker for the .utproject folder itself, not its ZIP or a file inside. Click Open package afterward. Canceling either system dialog leaves the candidate and live model unchanged. On Windows and macOS the picker uses the native desktop dialog; on Linux it uses the XDG Desktop Portal (with Zenity fallback when available). Wayland support is dynamically loaded; no new development-system packages are required. If the host cannot provide a system dialog, use Paste or manual entry instead.

## Architectural atlas

Use the scale menu next to Undo/Redo. **Auto** switches according to estimated metres per logical screen pixel at the view target. You can also pin a representation. Terrain and junction editing temporarily use Street so the 3D tools remain visible.

| View | Zooming out | Zooming in | Drawing |
| --- | --- | --- | --- |
| Street | Below 0.36 m/px | At or below 0.28 m/px | Graphic windows at High quality, shopfronts, street furniture, planting and markings |
| District | From 0.36 m/px | At or below 0.92 m/px | Building volumes, road surfaces, parks and shadows |
| Master plan | From 1.15 m/px | Above 0.92 m/px | North-up vector plan with land use, courtyards, road hierarchy, stops, parks and contours |

Zooming across a threshold keeps the same project and view target. Master plan uses the existing layer mask. Use the planning layer to hide land use, the buildings layer for footprints and terrain for contours. The separate zoning-surface toggle affects 3D. A white background in plan view means no land use has been drawn. The scale bar follows zoom. The plan is schematic. Road widths have minimums for legibility. Stops that share a small screen cell use one symbol. Contours use a 5 m interval or a coarser multiple on high-relief rasters. Building geometry stays resident while hidden. Large edits still regenerate whole layers.

Try the same editable 30-zone site at two initial zoom levels. Each command opens its own demo with recovery autosave off.

```sh
cargo run --manifest-path native/Cargo.toml -- --atlas-demo
cargo run --manifest-path native/Cargo.toml -- --district-demo
```

[Five-sprint delivery plan](../docs/FIVE_SPRINTS.md)

### Size check

On x86-64 Linux, the baseline at `75f13d5` measured 260,662,880 bytes and the architectural build measured 193,565,960 bytes. Both used the development profile with debug information disabled. These measurements exclude the source checkout and Cargo cache. They do not predict the size of a signed release. Reproduce in a clean checkout with the same toolchain.

```sh
CARGO_PROFILE_DEV_DEBUG=0 cargo build --locked --manifest-path native/Cargo.toml
wc -c native/target/debug/urbanthat-native
```

The optional starter feature keeps its own decode tests. Run them with `cargo test --locked --manifest-path native/Cargo.toml --features photo-starter`.

## Working with terrain

Open **Site → Terrain & grade** or the Terrain tab on the right. Load the starter grid or enter a local DEM GeoTIFF path. Importing OSM does not replace synthetic hills with surveyed heights. For real projects use a matching georeferenced raster. The status bar shows scene-relative height in metres.

- Pick Raise, Lower, Smooth or Level, adjust the radius and click the scene once per edit. Level uses an absolute target in the raster datum. A small radius can miss every sample on coarse grids. Esc stops the brush. Use Undo to restore the previous surface.
- Draw terrain section takes two clicks. For a longitudinal section select a street, open Terrain and start a grade. Edit the orange proposal and choose Apply grade to terrain to overwrite samples across the street with a blended shoulder. Clearing the proposal leaves applied edits in place. Save a copy before comparing alternatives.
- Meshes and picking use the same height field. Ground layers are subdivided to approximate the surface with a 4 m target edge length and a 400,000 additional vertex limit per mesh. Buildings use their footprint bounding-box centre and stay rigid. A plinth follows the downhill edge. Uphill edges can intersect steep slopes. Bridges and tunnels keep relative offsets. No excavation, retaining walls or automatic foundations are generated.
- Missing raster samples are preserved. Outside coverage, geometry uses zero offset and terrain tools cannot pick a surface. Use flat ground to remove the current grid. Project files retain the active grid and grade proposals.
- Focus hides the sidebars and lighting strip. Toggle Focus again to restore them. The file menu remains under the wordmark.

Run the visual regression scene on synthetic terrain with
```sh
cargo run --manifest-path native/Cargo.toml -- --terrain-test --visual-smoke /tmp/urban-terrain.png
```

See the [product roadmap](../docs/STRATEGY.md).

## View and navigation
T or the top-bar Perspective / Top control switches between perspective and true orthographic top view. Right drag orbits in perspective and pans in top view; Shift+right drag pans, Cmd/Ctrl+right drag zooms, wheel or trackpad scroll zooms. WASD moves horizontally, Shift accelerates. Fog and precipitation are disabled in top view.

## Unified tools
- **Edit:** V selects any supported design object; M edits vertices/endpoints; Delete removes it. In the right inspector, Scene objects permits explicit selection even where geometry overlaps. Elevated deck picking also tests the 3D surface. Properties depend on the selected object. Completed objects are selected automatically. Vertex edits preview before mouse release and reject invalid polygons.
- **Mobility:** Straight (R), Curve (C), Freehand (F), transit stops, surface parking. Edit street cross-sections via the shared inspector. Cmd/Ctrl+Z and Cmd/Ctrl+Shift+Z now use shared project history.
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
- Project persistence and unified snapshot history are now available; see Foundation below.
- OSM map picker is tile-based and imports a fixed area.
- Regression tests cover geometry, boundary clipping, morphology, stop placement and smooth bridge sections, including 3D picking. GitHub Actions macOS/Linux workflow is configured. This revision has not been locally compiled or visually verified.

## Network and architectural editor (current iteration)
- Global selection now includes generated and imported OSM buildings. Click a roof/facade in perspective or a footprint in top view; choose Properties in the right inspector. Scene objects also permits explicit selection.
- Building attributes: five architectural presets (European masonry, brick, modernist, contemporary glass, industrial/concrete), green roof, balconies, glazing and facade colour, and a use for each floor. Generated floor-use areas are reported in Analytics. Overrides are keyed to the quantized footprint; major zone regeneration can change the identity. Building footprint/height remain controlled by the zone generator or the imported source.
- LOD: base walls and roofs are batched by 120 m tiles and material. High-quality facade windows and near-detail trim, balconies, roof parapets, traffic signals, lamp bases and street furniture use distance-based visibility with hysteresis. High quality adds the closest detail tier. Medium/High lamp output is doubled to 36,000 lm × night gain, with cantilever arms, housings and downward-facing light sources. Signals are static visualization, not a traffic simulation.
- Road endpoints snap to all sampled vertices. Tolerant endpoint-to-segment contacts generate junction arms even where a new street begins at an existing internal vertex. Bridge/viaduct endpoints participate in street junction construction; connecting roads snap to their ends. Moving a structure endpoint moves directly attached street endpoints, subject to minimum lengths. Bridge and tunnel edges are part of the geometric graph, which splits same-layer streets at intersections and attaches structures only at their endpoints. Crossings under bridge interiors do not create an at-grade connection. Analytics reports graph nodes, edges and components for the full scene. It is not a lane-routing or traffic simulation graph.
- Fire access: Mobility > Fire access road creates an editable street with a default 6 m single carriageway. Zone settings include automatic connection to an adjacent motor-road axis, width and clearance references based on the zone height, and candidate 15 × 15 m turning pads. The perimeter courtyard loop reserves a facade clearance strip and entrance gate. Auto links reserve polygon area from buildings and green patches, and their connector axes enter the geometric graph. Internal generated access surfaces do not yet have a fully routable lane graph. Inspect zones for connection and turning-pad counts and warnings. Links are limited to a local 80 m search, reject collisions with existing buildings and selected obstacles, and can fail on constrained sites.
- Normative references: SP 42.13330.2016 (urban planning); SP 4.13130.2013, section 8.1 (changes 1–4, as applicable in December 2026): preliminary width references 3.5 m up to 13 m, 4.2 m above 13 through 46 m, 6 m above 46 m; facade distance references 5–8 m through 28 m and 8–10 m above 28 m; 15 × 15 m turning pads. Amendment 5 takes effect 2027-01-01. These are geometric planning checks, not a certificate of regulatory compliance. Full facade coverage, access by fire class, all dead-end turn intervals, swept paths, structural loading, hydrants, actual building heights and fire breaks require separate validation.
- Bridge barriers use continuous parapets, top rails and detail-dependent metal posts. Street signals, stop benches and bins are schematic static objects.
- All geometry remains concept-design level. Project persistence and unified snapshot history are now available; see Foundation below. LOD reduces rendered detail, not all geometry generation or memory; hardware benchmarks are pending.

## Foundation / Visual Engine

### Project files
The Project button opens a file panel. Enter an absolute path or use the default ~/Documents/UrbanThat/Untitled.urbanthat. Save (Cmd/Ctrl+S), open the panel (Cmd/Ctrl+O), create a new project or Recover autosave. The JSON file contains versioned domain state, georeference origin, street profiles, zones, infrastructure, imported footprints, pinned building geometry, architecture overrides, visibility, group and lock metadata, time and visual settings. GPU handles, derived meshes and transient selection/camera state are excluded. The format is version 1; incompatible versions are rejected. Saving uses a same-directory temporary file, fsync and rename; on macOS/Linux this replaces the destination atomically. Recovery.urbanthat is separate from the named project and written by a worker every 30 seconds when there are unsaved changes. Recovery is explicit; it does not overwrite your named project. New/open/recover require confirmation if unsaved changes exist.

Unified undo/redo: Cmd/Ctrl+Z and Cmd/Ctrl+Shift+Z. The history stores up to 40 snapshots and a 96 MiB undo budget; slider drags are coalesced, completed clicks and key actions trigger capture. This replaces the old road-only history. The history itself is session-local and is not saved in the project file.

### Editing and identity
Use V or Scene objects to select; Shift-click adds objects. Layers / visibility controls streets, planning/infrastructure, buildings, terrain and fine details. These are fixed display categories, not arbitrary CAD layers; hiding a category does not remove objects from analysis. Lock / Unlock prevents direct editing and deletion. Group / Ungroup and Select group manage persistent group membership. Transform applies translation in metres and rotation in degrees around the selected centroid. Cmd/Ctrl+C copies selected object data into the editor clipboard, Cmd/Ctrl+V pastes an offset copy; Cmd/Ctrl+D duplicates using Transform. Copied objects receive new IDs. Pasted buildings become independent pinned geometry; invalid overlaps can cause a paste to be rejected. Stops must still have a compatible corridor. The project boundary is unique and is not duplicated.

All authored objects have stored 64-bit IDs, distinct from array indices. Generated buildings reconcile identity by quantized footprint; enable Pin geometry across regeneration in the building inspector to retain the exact building and its identity even when a zone changes. Unpinned buildings that change footprint may acquire new IDs. Pinned buildings are reserved from later generation; inspect conflicts if streets or zones are changed substantially. A pin is not a full constraint solver.

### Install real visual assets
Run from the repository root:
```sh
python3 native/tools/install_visual_assets.py
# Optional 2K textures:
python3 native/tools/install_visual_assets.py --high
# Optional actual tree GLB models, with Blender installed:
python3 native/tools/install_visual_assets.py --high --trees
```
The installer retrieves 12 CC0 photo-scanned material presets from Poly Haven, with albedo/diffuse, OpenGL normal and packed AO/roughness/metallic maps. It verifies provider hashes/sizes when available. It also retrieves Bevy v0.15.3 example prefiltered environment maps. For trees, it downloads two source glTF models and uses Blender to normalize to 6 m and target 12k triangles; specify --blender /path/to/blender if needed. Network or missing assets may prevent individual downloads; available resources are usable independently. Large assets are local, not committed. Restart after installation. Without installed assets the editor retains the procedural/flat material and tree proxy fallback.

In Materials, choose Architectural to reset the lighting and tree modes to the lightweight defaults. Photo materials uses optional installed maps at High quality. Earlier saved projects retain their material preferences. High-quality facades use generated 64 × 64 RGBA patterns in both modes.

### Current boundaries
This is the foundation pass, not a completed P0 architecture. Persistent domain snapshots exist, but the live editor still uses existing StreetEditor and Planning resources; geometry generation remains synchronous and full-layer rebuilds still occur after edits. True per-object incremental mesh updates and asynchronous geometry generation are the next required refactor. Fixed visibility layers do not support arbitrary per-object layer assignment; group edits and transforms are preliminary and not a fully constrained CAD solver. No measured FPS or visual acceptance on macOS has been performed. The asset installer must be executed on a network-enabled machine to verify the downloads and resulting rendering. 

## Offline visual starter and workspace refresh

Default builds omit the legacy tree and scanned photo pack. Build with `--features photo-starter` to embed and install it, then choose Photo materials and enable tree models. The sources remain in Git for compatibility. The default executable includes the interface fonts and logo typeface. Distribute the release executable and licensing notices without the starter data or the Cargo target directory. No photo download is required.

Open the italic urban that! logo to access New, Open, Save, Save As, Recover, Import, Undo/Redo and preferences. Only transient path/confirmation dialogs remain. Main labels use IBM Plex Sans, measurements use IBM Plex Mono, and the UI retains KaTeX Main Italic (Computer Modern style) for the logo.

Run normally:
```sh
cargo run --release --manifest-path native/Cargo.toml
```
For a populated, isolated visual test scene (not your current project):
```sh
cargo run --release --manifest-path native/Cargo.toml -- --visual-test
```
To capture the actual rendered acceptance scene and exit after visible ground, roads, graphic facades and tree sites are detected:
```sh
cargo run --release --manifest-path native/Cargo.toml -- --visual-smoke /tmp/urbanthat-visual.png
```
Normal launches still begin empty. The visual test disables recovery autosave. The CI smoke test uses a fresh asset directory and Mesa Vulkan with Xvfb on Linux; the resulting PNG, if generated, is an Actions artifact. GPU screenshot review and macOS performance are distinct from source/unit tests.

### Starter credits
- Photographic texture source: Poly Haven, CC0 1.0, https://polyhaven.com/license. Asphalt 02, Brick Wall 001, White Stucco and Concrete Wall 008 are re-encoded copies documented in https://github.com/roszhan2684/california-drive/blob/main/ASSET_LICENSES.md . Aerial Grass Rock and Concrete Floor Worn 001 maps are copies from https://github.com/OmniTender-Systems/game-visual-assets/tree/main/vendor/polyhaven .
- Optimized tree geometry and foliage atlas: Poly Haven Tree Small 02, converted and released CC0 by Heaven3D, https://github.com/lolgg313/Heaven3D/blob/main/packages/tropical_islands/ASSETS_LICENSE.md . The embedded NPZ is converted to ordinary glTF; the alpha atlas is reconstructed from binary parts.
- Typography: IBM Plex Sans, IBM Plex Mono and EB Garamond (SIL OFL 1.1); KaTeX Main Italic (see bundled licenses).

### Обновления из main
Переход с прежнего канала 13b-mobility/сборки №80 или переносимой локальной сборки 14J выполняется **один раз вручную**: после успешного запуска Native stability для main скачайте соответствующий установщик или Update-артефакт с официальной страницы GitHub Actions, сохраните проект и закройте старый редактор. Windows: распакуйте ZIP и замените нужный экземпляр urbanthat-native.exe или установите проверенный инсталлятор. macOS ARM64: установите проверенный .pkg либо распакуйте Update-архив и вложенный UrbanThat.zip в UrbanThat.app. Не удаляйте свои .urbanthat документы; сохраните старую программу, если хотите иметь возможность вернуться.

Новый release отображает «v… · main · сборка №N», где N — номер успешного запуска существующего Native stability workflow (>80). Далее «Обновления… → Проверить обновления» или автоматическая проверка при запуске release выбирает только успешные push-сборки main из того же репозитория и workflow. Загрузка через nightly.link проверяется по SHA-256, размеру и идентичности GitHub Actions run/artifact; для Mac дополнительно CFBundleVersion и подпись пакета. Установка требует явного действия, предыдущая версия сохраняется при обмене. Если GitHub API недоступен или артефакт истёк, используйте официальные артефакты соответствующего успешного main run вручную. Никаких токенов для обновления вводить не нужно.

Проверка точного бинарника без запуска редактора: `urbanthat-native --build-info` (Windows: `urbanthat-native.exe --build-info`). Локальный debug/непронумерованный бинарник не является release и не участвует в автообновлении.


### Независимая архитектура и фактические объекты (14K)

- В пространстве «Архитектура» команда «Начертить здание»: точки внешнего контура, Enter. Далее высота, число этажей, вершины, фасад и крыша. Контур не зависит от генератора зоны. Импортированные здания можно редактировать независимо; ID и атрибуты исходника сохраняются, без дублирования старого пятна. Для некоторых исходников высота и этажность лишь схематические. Копия — новый проектный объект, а не новый факт.
- В «Территориальное планирование → Документ/Генплан/СТП» доступны типизированные карты леса, сельхозугодий, фактического землепользования, охраняемых территорий, водных объектов, населённых пунктов, сервисных площадок, транспорта и наследия. Точки, линии и полигоны создаются и редактируются своими инструментами. Это схемы/контуры, не выдуманные 3D-модели. Для «Зоны документа» обязательны название и реквизиты/ссылка на подлинный источник; OSM landuse не является правовой зоной. Контур зоны документа не запускает генерацию застройки.
- В сохранённом `.urbanthat` происхождение исходного объекта (`source`), его атрибуты и устойчивый ID хранятся вместе с объектом. Новые типы территориальных объектов требуют 14K или более поздней версии. Старые проекты читаются; прежний импортированный объём при правке превращается в независимый, без дублирования исходного пятна.
- `urbanthat-native --check-native-project <file.urbanthat>` выполняет локальную диагностику без GPU, сети и изменения входного файла: открытие, CPU rebuild, выбор лучом здания, правка в копии, история и сохранение/повторное открытие временной копии. Это не FPS-тест и не замена визуальной проверке.


### Раздельные слои оцифрованных ГП и ПЗЗ

`LegalZone.source.attributes.document_type=GP|PZZ` группирует функциональные (ГП) и территориальные (ПЗЗ) зоны; слои можно независимо скрыть, в том числе для выбора/привязки. Оригинальные контуры не удаляются, проектные зоны генерации не затрагиваются. Для растровой оцифровки используйте `geometry_origin=digitized_from_official_raster`, `geometry_accuracy=approximate_non_legal_coordinates`, `map_type=functional|territorial`, реквизиты/дату/лист документа, код и название зоны, результат проверки контрольных точек и ошибку (только измеренные значения). Такие контуры явно отмечаются как приближённые, не юридические координаты; сохраняйте первичный растр и результаты геопривязки отдельно. Ручное построение тоже считается приближённым.

Документальная геометрия может быть разбита на простые нативные контуры для сохранения отверстий. Укажите общий `source_feature_id`, `part_index`, `part_count`; список и счётчик объединяют такие контуры по первичному документу и исходному объекту. Выбор показывает всю группу, но редактируется конкретный контур. Число фрагментов — не число самостоятельных правовых зон.

При `confidence_tier=rough_draft` или `low_confidence=true` приближённые контуры образуют отдельный черновой слой, скрытый по умолчанию независимо от ГП/ПЗЗ. Его можно временно включить для осторожного просмотра. Скрытые контуры нельзя случайно выделить или использовать для привязки; исходные данные сохраняются. Частичный охват и метрики погрешности показываются в инспекторе; черновики не считаются подтверждёнными зонами.
