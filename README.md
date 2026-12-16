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

### Спринт 2Б · графическая подача и озеленение

В **Materials → Architectural** выберите стиль. Исходный режим **Detailed** сохраняет все фасады. Параметры записываются с проектом. Возврат в Detailed восстанавливает видимость назначенных фасадов без повторной настройки.

| Стиль | 3D | Аргумент запуска |
| --- | --- | --- |
| White Model | Монохромный макет с тенями и светлыми кронами | `--style=white` |
| Competition | Белый контекст, регулируемый акцент проектных объёмов, линии этажей | `--style=competition` |
| Concept | Белый контекст и детальные фасады проекта на уровне Street | `--style=concept` |
| Diagram | Цвета функций по этажам, упрощённые кроны, без падающих теней | `--style=diagram` |

**Drawing role** в свойствах здания позволяет вручную назначить Context или Proposal. В Auto импортированные здания относятся к контексту, сгенерированные — к проекту. Статус влияет только на подачу. В плане цвет пятна Diagram соответствует первому этажу проекта. У дорог и зон сохраняются собственные картографические обозначения.

В **Planting** доступны смешанные посадки и четыре силуэта деревьев. Кроны и стволы используют общие процедурные сетки. На уровне Street при качестве High включается мебель с ограничением по расстоянию. В озеленённых полосах улиц и местах отдыха появляются скамьи, велостойки и кашпо. На парковых участках площадью свыше 300 м² генерируется дорожка по главной оси с посадками и карманами. С третьего спринта эти дорожки участвуют в анализе пешей доступности, но не вычитаются из площади парковой зоны. В Diagram мелкая мебель скрыта.

Демонстрация из каталога native. В примере левое здание назначено контекстом, центральное и правое — проектом.

```sh
cargo run --release --locked -- --visual-test --axon --terrain-test --facades=17 --combine --overview --style=competition
cargo run --release --locked -- --visual-test --axon --terrain-test --park-view
```

### Спринт 3 · пешеходная доступность

Откройте **Access** на верхней панели. Редактор переключится на мастер-план. Повторное нажатие отключает анализ. Пример с вымышленными наблюдениями запускается из каталога native.

```sh
cargo run --release --locked -- --access-demo
```

1. Выберите A и B на тротуарах или маркерах. Оранжевая линия показывает кратчайший по времени путь. Цветные участки сети показывают достижимость за 5, 10 и 15 минут. Счётчики накопительные, сначала входы, затем остановки. Серый маркер означает отсутствие связи. Приблизьте группу для выбора отдельного маркера.
2. **Entrance** задаёт один вход щелчком по фасаду. Shift и щелчок возвращают автоматическую оценку по серединам сторон. У остановок используется положение платформы.
3. **Passage** соединяет две точки сети прямым проходом. Нельзя пересекать здание, препятствие или ось улицы в обход перехода. **Barrier** задаёт прямоугольное препятствие двумя противоположными углами. Жёлтый показывает проектную связь, даже если позже её перекрыло препятствие. Для редактирования переходов закройте Access и используйте Junctions.
4. **Reach**, **Route**, **Design**, **Markers** и **Flows** управляют показом слоёв. Выключение слоя не меняет расчёт. Входы, препятствия, проектные проходы, ограничение уклона и наблюдения сохраняются в проекте.

Расчёт эскизный. Алгоритм Дейкстры использует тротуары нулевого уровня, переходы на узлах с тремя и более подходами с учётом запретов, проезды, переходы по сооружениям с тротуарами и оси сгенерированных парковых дорожек. Концы парковых дорожек привязываются к сети в пределах 12 м. Входы и остановки привязываются к ближайшему узлу в пределах 65 м с проверкой прямой связи. Для рек и ограждений задавайте Barrier вручную. Мосты и тоннели проходят над или под такими препятствиями. Длина шага дискретизации обычно до 8 м. Время в секундах равно длине в метрах, умноженной на (1 + 3 × абсолютный уклон) и делённой на 1,3. На переход добавляется 8 секунд. Max grade в процентах исключает более крутые отрезки, 0 отключает предел. За пределами данных рельефа используется нулевая отметка. Изохроны показаны на сети без интерполяции через кварталы.

**Наблюдаемые потоки.** Введите путь к [CSV](native/examples/access.csv) в поле CSV file path и нажмите Import CSV. Успешный импорт заменяет таблицу, ошибка сохраняет предыдущие данные. Формат UTF-8 с запятыми, одна запись на строку, точка как десятичный разделитель. Заголовок обязателен.

```csv
from,to,x1,y1,x2,y2,value,source,period,unit
Park,Hub,-320,-100,85,110,120,Synthetic demo,08-09,people
```

Координаты — локальные метры проекта по осям X и Z. У одного идентификатора должна быть одна пара координат. Выборка определяется источником, периодом и единицей измерения. Внутри выборки повторы суммируются отдельно в каждом направлении. Ноль означает измеренный нулевой поток, пустая ячейка — отсутствие наблюдения. Стрелки соединяют пункты OD напрямую, их ширина зависит от квадратного корня доли максимального потока. Нажмите **Inspect** и выберите стрелку для просмотра источника. Только положительные суммы дают стрелки. Проверка примера — Park → Hub 160, Hub → Park 55, Hub → School 95, всего 310, одна нулевая и одна пустая запись.

### 03 — Landscape

Run `cargo run --locked -- --landscape-demo` from native. Select a zone to override the global planting mix. Residential and mixed perimeter blocks support open paving, seating, a shared table or a pergola. Furniture uses High quality and the furniture toggle outside Diagram. A clipped pad can stay empty if the rotated furniture envelope cannot fit. Street planting strips alternate seats and low planting where width and junction clearance permit. These are conceptual layouts, without a compliance check.

### 04 — Cartography

Run `cargo run --locked -- --atlas-demo` from native or select Master plan. Open **Map** to switch between Land use, Figure / ground, Built FAR (floor area divided by gross zone area) and Green / net area (modelled green area divided by net area). Grey denotes a missing denominator. Classes use fixed thresholds for comparison across scenarios. Values are calculated from the project, including its boundary, and can differ from targets.

Set **Map label** in a zone inspector. Names are saved with zones. Map theme and visibility switches are session settings. Transit symbols, civic and park pictograms and street names are placed in screen space. Labels are omitted when there is insufficient space. Access replaces the label overlay with routing and flow information.

### Task workspaces

Choose a workspace in the left rail. The project and current selection remain shared. Switching explicitly cancels unfinished drawing and drag gestures. Auto zoom defers scale changes during a sketch. Interface settings are under Studio.

| Workspace | Main tasks |
| --- | --- |
| Site | Import, grade, boundary and general selection |
| Streets | Road profiles, junctions, connections, stops, parking and structures |
| Zoning | Select through buildings, generate blocks, set targets, configure courtyards |
| Architecture | Select a building by geometry or list, edit massing, facade, roof and floors |
| Master plan | Themes, labels, symbols, pedestrian access and OD overlays |
| Analytics | Compare network quantities, land balance and floor uses alongside the scene |

Use Statistics beside Properties to monitor the current discipline. In Analytics the left rail selects a report. Its summary cards always aggregate all zones. Land balance can be filtered by zone. The ring shows shares of generated floor area. Horizontal bars are scaled to the largest value within each chart. Select a design workspace to edit again.

### 05B — Design System

- Open **Search** with Cmd+K on macOS or Ctrl+K on Linux. Filter by tool name or Russian keywords, navigate with the arrow keys, press Enter to run or Esc to close. Search results switch workspaces automatically. Delete is deliberately local to the current selection.
- **Layout** switches White / Graphite, accent, dock sides and independent floating tools and inspector windows. Drag the title bar to reposition, double-click to collapse. Settings and floating positions live in `~/.urbanthat/interface.json`. Restore docks returns to the fixed layout.
- **Zoning** offers five block diagrams. Drag the upper point of the section to set the height limit, or the lower point horizontally for the setback. The axes use independent scales. Numeric fields allow exact values.
- **Architecture** shows schematic facade cards in Modern, Historic and Classic set. The dropdown provides full names and automatic selection. Per-floor overrides still take precedence. Choose High quality for detailed geometry.
- **Streets** supports horizontal dragging on section bands. Symmetric profiles share matching widths. Choose Customize cross-section for independent bands, including rail and bus lanes. Numeric controls remain available for precision.
