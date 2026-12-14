# Urban That

Standalone generative city editor. Draw roads and zones with brushes on a real OSM map fragment and get immediate, visually pleasant 3D feedback — no Rhino, no Unreal, no “generate” button.

**Visual language:** architectural massing, graphic street elevations and a scale-aware vector master plan.

## Status

The active native editor is in [native](native/README.md). See the [product strategy](docs/STRATEGY.md) and [five-sprint plan](docs/FIVE_SPRINTS.md). The following setup describes the original TypeScript prototype.

## Stack

| Layer | Choice |
|-------|--------|
| Shell | Electron |
| 3D | Three.js (+ React Three Fiber) |
| Geometry (2D) | Clipper2 WASM |
| OSM | Overpass API + proj4 |
| UI | React overlay |
| State | Command pattern (undo/redo) |

## Requirements

- Node.js 20+
- macOS (primary) or Windows

## Quick start

```bash
npm install
npm run dev          # Vite only (browser)
# or
npm run electron:dev # Electron + Vite (requires electron main build step — see below)
```

> **Note:** Electron main process is TypeScript. For a minimal first run, use `npm run dev` and open the browser. Full Electron wiring will be completed in Sprint 0.

## Project structure

```
urbanthat/
├── electron/          # Main + preload
├── src/
│   ├── domain/        # Zone, RoadEdge, RoadNode, Building, SceneOrigin
│   ├── geometry/      # Graph, link+hub, metrics, massing
│   ├── osm/           # Overpass client, projection, context layer
│   ├── render/        # Three.js scene, layers, materials
│   ├── tools/         # Road brush, zone brush, raycast
│   ├── state/         # Commands, undo/redo, project model
│   └── ui/            # React panels, import dialog
├── docs/
│   └── TZ.md          # Full technical specification
└── package.json
```

## Principles (non-negotiable)

- No dependency on Rhino / RhinoCommon
- No bridge to Unreal — visualization is in-process
- 3D from day one
- OSM base layer from day one
- Brushes only for roads and zones; buildings are generative only
- Immediate visual feedback while drawing

## License

UNLICENSED (private) for now.

### Архитектурный рендер · native

В верхней панели **3D** включает перспективу, **Top** показывает план, **Axon** задаёт параллельную проекцию с наклоном 30°, 45°, 60° или изометрию. **Render** управляет контурами, затенением стыков (SSAO), контактными и солнечными тенями, воздушной перспективой и экспозицией. Настройки действуют в текущем сеансе. На схеме мастер-плана контуры и затенение 3D отключаются.

В высоком качестве SSAO использует 16 выборок, в среднем 8, в низком отключается вместе с солнечными тенями. Контактные тени учитывают только видимую геометрию. Шейдер встроен в приложение. Дополнительные файлы текстур не нужны.

Проверка из корня репозитория в графическом сеансе

```sh
cd native
cargo test --locked
cargo run --locked -- --visual-smoke perspective.png
cargo run --locked -- --axon --visual-smoke axon.png
cargo run --locked -- --axon --terrain-test --visual-smoke relief.png
```

### Фасады и кровли · Sprint 2A

В режиме Street с качеством High выберите здание и раскройте **Openings & roof · High**. Глубина проёма регулируется от 0 до 0,6 м, высота парапета от 0 до 1,5 м. Ноль отключает соответствующую геометрию. **Rooftop equipment** управляет выходом на крышу и вентиляционными блоками. Для них требуется свободный прямоугольник 7 × 5 м с учётом зоны обслуживания. Генератор проверяет до 25 позиций в осях длинной стены. Для просмотра кровельных деталей включите слой деталей и приблизьте камеру.

Это визуальная детализация плоских кровель. Она не изменяет высоту здания в расчётах или площадь этажей. При открытии старых проектов глубина составляет 0,24 м, парапет 0,55 м, оборудование включено. На узких стенах, низких этажах, полосах свыше 256 окон и после исчерпания бюджета 24 000 объёмных проёмов на перестроение сцены используется плоский рисунок фасада.

### Каталог фасадов · 25 вариантов

В Street при качестве High откройте свойства здания. **Facade system** задаёт общую систему. **Facade pattern by floor** имеет приоритет над ней, **Clear floor overrides** возвращает всем этажам общую систему. В **Colour by system** можно менять и сбрасывать цвет каждого используемого типа в этом здании. У первых 15 вариантов цвет тонирует исходный рисунок. У новых систем он задаёт основной материал, сохраняя отдельный цвет рам и стекла в проёмах.

| ID | Система |
| --- | --- |
| 0–14 | Прежние пять семейств по три варианта |
| 15–17 | Сплошное витражное остекление, матовый поликарбонат, деревянные ламели |
| 18–20 | Складчатый камень, металлические рёбра, лоджии с аркадой |
| 21–24 | Палаццо, Париж XIX века, кирпичная фабрика, ар-деко |

Стекло и опал имитируют внешний вид оболочки без прозрачных интерьеров. Геометрия проёмов задаётся системой. Для глубоких лоджий включите Balconies. Полная детализация новых систем ограничена 9000 модулями за перестроение сцены. Далее используются упрощённые полосы. Для демонстрации из native запустите команду ниже, заменяя 15 на 18, 21 или 22 для просмотра следующих троек.

```sh
cargo run --locked -- --visual-test --axon --facades=15
```

### Генеративная композиция объёма

Выберите здание в два этажа или выше и откройте **Massing · compare volumes**. Для каждого варианта видны контуры ярусов, сумма площадей этажей и изменение относительно исходной призмы. **Original** возвращает прямую экструзию. Настройки хранятся в проекте для этого здания. При изменении границ зоны зафиксируйте здание через **Pin geometry**, если нужно сохранить его идентификатор.

| Приём | Что меняет |
| --- | --- |
| Stepped terraces | Отступ одной стороны через заданное число этажей, до 12 уступов |
| Podium + tower | Сужение и смещение верхней части на общем основании |
| Twin volumes | Два раздельных верхних корпуса |
| Recessed court | Открытый вырез со стороны фасада |
| Chamfered crown | Диагональные срезы углов верхних этажей |

**Base floors** задаёт высоту основания в этажах. **Cut** задаёт относительную величину среза, а **Rotate cut 90°** поворачивает его в осях длинной стороны здания. Пятно, этажность и высота сохраняются. Если срез даёт слишком мелкие части, генератор останавливается на последнем допустимом ярусе. Площадь считается по внешним контурам с вычетом отверстий. В статистике генерируемой зоны учитываются площади новых этажей, включая закреплённые здания. Площадь открытых террас рассчитана в плане без вычета ограждений. Это эскизная модель без проверки конструкций, эвакуации и инсоляции.

Демонстрация из native

```sh
cargo run --locked -- --visual-test --axon --terrain-test --facades=17 --massing
```

### Комбинирование сценариев

В **Massing · compare volumes** выберите первый приём и нажмите **+ Add operation**. В одном здании можно сохранить до шести последовательных операций. Для каждой задаются число нижних этажей без этого среза (**Base floors**, отсчёт от земли), глубина и поворот. Для террас отдельно доступен шаг по этажам.

- **Up / Down** меняют порядок расчёта. Флажок рядом с номером временно отключает шаг. **Remove** удаляет его.
- Каждый шаг использует контур на выбранном уровне после предыдущих преобразований. Если на этом уровне уже два корпуса, маска строится в осях каждого из них. Следующие срезы не восстанавливают ранее удалённую площадь.
- Значение в м² рядом с поворотом показывает вклад шага в общую площадь этажей. **No fit · skipped** означает, что этот шаг не изменил геометрию. Остальные рассчитываются дальше. **Reset to original** очищает цепочку.
- Генератор ограничивает этаж восемью частями. Слишком узкие или малые части отбраковываются по геометрическим критериям. Конструктивную схему требуется проверять отдельно.

Три примера из каталога native

```sh
cargo run --locked -- --visual-test --axon --terrain-test --facades=17 --combine
```
