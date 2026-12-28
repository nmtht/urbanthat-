use bevy::prelude::{ButtonInput, KeyCode};
use bevy_egui::egui::{self, Color32, Pos2, Rect};
use serde_json::{json, Value};
use std::{
    io::{BufRead, BufReader, Read, Write},
    process::{Command, Stdio},
    sync::{Arc, Mutex},
    thread::JoinHandle,
};

const LAYERS: [&str; 10] = [
    "Places",
    "Main roads",
    "Rail",
    "Rivers",
    "Local streets",
    "Buildings",
    "Services",
    "Forests",
    "Water",
    "Farmland",
];
const LAYER_NAMES: [&str; 10] = [
    "Населённые пункты",
    "Главные дороги",
    "Ж/д",
    "Реки",
    "Местные улицы",
    "Здания",
    "Услуги",
    "Леса",
    "Вода",
    "Сельхозугодья",
];
type Job = JoinHandle<Result<Value, String>>;

#[derive(Default)]
pub struct Wizard {
    pub show: bool,
    query: String,
    results: Vec<Value>,
    choice: usize,
    manual: String,
    site_map: bool,
    offline: bool,
    pbf: String,
    dem: String,
    imagery: String,
    copernicus: bool,
    area: Option<[f64; 4]>,
    drag: Option<Pos2>,
    selected: Option<[bool; 10]>,
    path: String,
    status: String,
    job: Option<Job>,
    started: Option<std::time::Instant>,
    searching: bool,
    progress: Arc<Mutex<String>>,
}
fn interpreter() -> Result<String, String> {
    let explicit = std::env::var("URBANTHAT_PYTHON")
        .ok()
        .filter(|s| !s.trim().is_empty());
    let mut candidates = vec!["python3".to_owned()];
    if let Ok(home) = std::env::var("HOME") {
        candidates.push(format!("{home}/.urbanthat/urban-gis/bin/python"));
        for base in ["miniforge3", "miniconda3", "anaconda3", ".conda"] {
            candidates.push(format!("{home}/{base}/envs/urban-gis/bin/python"));
        }
    }
    for path in [
        "/opt/homebrew/Caskroom/miniforge/base/envs/urban-gis/bin/python",
        "/opt/anaconda3/envs/urban-gis/bin/python",
        "/opt/homebrew/bin/python3",
        "/usr/local/bin/python3",
        "/usr/bin/python3",
    ] {
        candidates.push(path.into());
    }
    if let Some(path) = explicit {
        candidates.insert(0, path);
    }
    for path in candidates {
        if Command::new(&path)
            .args(["-c", "import numpy; from osgeo import ogr, gdal, osr"])
            .output()
            .is_ok_and(|r| r.status.success())
        {
            return Ok(path);
        }
    }
    Err("Не найдены Python, GDAL и NumPy. В каталоге native выполните bash tools/start-territory.sh".into())
}
fn failure(msg: &str) -> String {
    let detail = msg
        .lines()
        .filter(|l| !l.trim().is_empty())
        .last()
        .unwrap_or("Импорт завершён без результата");
    if detail.contains("403") {
        format!("Нет доступа к сети. Проверьте прокси и сеть. {detail}")
    } else if detail.contains("429") {
        format!("Лимит запросов. Повторите позже с тем же путём. {detail}")
    } else {
        detail.to_owned()
    }
}
fn run(spec: Value, progress: Arc<Mutex<String>>) -> Result<Value, String> {
    let base = include_str!("../tools/territory.py")
        .split("if __name__ ==")
        .next()
        .unwrap();
    let script = format!(
        "{base}\n{}\n{}",
        include_str!("../tools/geography.py"),
        include_str!("../tools/osm.py")
    );
    let python = interpreter()?;
    *progress.lock().unwrap() = "Запуск ГИС…".into();
    let mut child = Command::new(python)
        .env("PYTHONIOENCODING", "utf-8")
        .args(["-c", &script])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Нужны Python и GDAL · {e}"))?;
    child
        .stdin
        .take()
        .unwrap()
        .write_all(spec.to_string().as_bytes())
        .map_err(|e| e.to_string())?;
    let mut err = child.stderr.take().unwrap();
    let errors = std::thread::spawn(move || {
        let mut msg = String::new();
        let _ = err.read_to_string(&mut msg);
        msg
    });
    let mut last = String::new();
    for line in BufReader::new(child.stdout.take().unwrap()).lines() {
        last = line.map_err(|e| e.to_string())?;
        if last.len() < 256 && !last.starts_with(['[', '{']) {
            *progress.lock().unwrap() = layer_label(&last).to_owned()
        }
    }
    let exit = child.wait().map_err(|e| e.to_string())?;
    let msg = errors.join().unwrap_or_default();
    if !exit.success() {
        return Err(failure(&msg));
    }
    serde_json::from_str(&last).map_err(|e| e.to_string())
}
fn rings(g: &Value) -> Vec<Vec<[f64; 2]>> {
    let mut result = vec![];
    if let Some(items) = g["coordinates"].as_array() {
        for part in items {
            if g["type"] == "Polygon" {
                if let Ok(points) = serde_json::from_value(part.clone()) {
                    result.push(points)
                }
            } else if let Some(rings) = part.as_array() {
                for ring in rings {
                    if let Ok(points) = serde_json::from_value(ring.clone()) {
                        result.push(points)
                    }
                }
            }
        }
    }
    result
}
fn bounds(lines: &[Vec<[f64; 2]>]) -> [f64; 4] {
    lines
        .iter()
        .flatten()
        .fold([180., 90., -180., -90.], |[w, s, e, n], &[x, y]| {
            [w.min(x), s.min(y), e.max(x), n.max(y)]
        })
}
fn sizes([w, s, e, n]: [f64; 4]) -> [f64; 2] {
    [
        (e - w) * 111.32 * ((s + n) / 2.).to_radians().cos(),
        (n - s) * 111.132,
    ]
}
// Approximate 4 × 4 km extent centred on GeoNames 521966.
const PILOT: &str = "47.1815, 53.1129, 47.2415, 53.1489";

fn new_package(stem: &str) -> String {
    let home = std::path::PathBuf::from(std::env::var("HOME").unwrap_or_else(|_| ".".into()));
    for i in 1..=1000 {
        let name = if i == 1 {
            stem.to_string()
        } else {
            format!("{stem}-{i}")
        };
        let path = home.join(format!("{name}.utproject"));
        if !path.exists() {
            return path.to_string_lossy().into_owned();
        }
    }
    String::new()
}

fn parse_box(text: &str) -> Option<[f64; 4]> {
    let b: [f64; 4] = text
        .split(|c: char| c == ',' || c == ';' || c.is_whitespace())
        .filter(|s| !s.is_empty())
        .map(|x| x.trim().parse::<f64>())
        .collect::<Result<Vec<_>, _>>()
        .ok()?
        .try_into()
        .ok()?;
    let [w, s, e, n] = b;
    (w >= -180. && w < e && e <= 180. && s >= -89. && s < n && n <= 89.).then_some(b)
}
impl Wizard {
    pub fn banner(&mut self, ctx: &egui::Context) {
        if self.job.is_none() && self.status.is_empty() {
            return;
        }
        egui::TopBottomPanel::top("territory_progress").show(ctx, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.strong("Территория");
                if self.job.is_some() {
                    ui.spinner();
                    ui.label(self.progress.lock().unwrap().as_str());
                    ui.label(format!(
                        "{} s",
                        self.started.map_or(0, |t| t.elapsed().as_secs())
                    ));
                    ctx.request_repaint_after(std::time::Duration::from_millis(250));
                } else {
                    ui.label(&self.status);
                    if ui.small_button("Копировать").clicked() {
                        ui.ctx().copy_text(self.status.clone());
                    }
                    if ui.small_button("Закрыть").clicked() {
                        self.status.clear();
                    }
                }
            });
        });
    }
    pub fn open_result(&mut self, error: &str, path: &str) {
        if !error.is_empty() {
            self.status = format!("Сохранено {path}. {error}");
        } else {
            self.status = format!("Открыто {path}  {}", self.status);
        }
    }
    fn start(&mut self, spec: Value) {
        self.searching = spec.get("query").is_some();
        self.status.clear();
        self.started = Some(std::time::Instant::now());
        *self.progress.lock().unwrap() = "Проверка Python, GDAL и NumPy…".into();
        let p = self.progress.clone();
        self.job = Some(std::thread::spawn(move || run(spec, p)));
    }
    pub fn poll(&mut self) -> Option<String> {
        if self.job.as_ref().is_some_and(|j| j.is_finished()) {
            match self
                .job
                .take()
                .unwrap()
                .join()
                .unwrap_or_else(|_| Err("Процесс остановлен".into()))
            {
                Err(msg) => {
                    self.status = format!(
                        "Ошибка {} · {msg}",
                        if self.searching { "поиска" } else { "создания" }
                    )
                }
                Ok(value) if self.searching => {
                    self.results = value.as_array().cloned().unwrap_or_default();
                    self.choice = 0;
                    self.area = None;
                    self.manual.clear();
                    if self.results.is_empty() {
                        self.status = "Полигон не найден. Укажите муниципалитет или координаты.".into()
                    }
                }
                Ok(value) => {
                    self.show = false;
                    if let Some(empty) = value["empty"].as_array().filter(|v| !v.is_empty()) {
                        self.status = format!("Нет объектов · {}", json!(empty))
                    }
                    return value["path"].as_str().map(str::to_owned);
                }
            }
        }
        None
    }
    pub fn ui(
        &mut self,
        ui: &mut egui::Ui,
        clipboard: &mut bevy_egui::EguiClipboard,
        keys: &ButtonInput<KeyCode>,
    ) {
        ui.heading("Создать территорию по карте");
        ui.hyperlink_to(
            "© OpenStreetMap contributors",
            "https://www.openstreetmap.org/copyright",
        );
        if self.job.is_some() {
            ui.spinner();
            ui.label(self.progress.lock().unwrap().as_str());
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(300));
            return;
        }
        if ui
            .add(egui::TextEdit::singleline(&mut self.query).hint_text("Муниципалитет, регион"))
            .changed()
            && parse_box(&self.query).is_some()
        {
            self.manual = std::mem::take(&mut self.query);
            self.area = None;
        }
        if ui
            .add_enabled(
                !self.query.trim().is_empty(),
                egui::Button::new("Поиск границ"),
            )
            .clicked()
        {
            self.start(json!({"query":self.query.trim()}));
            ui.ctx().request_repaint();
            return;
        }
        for (i, v) in self.results.iter().enumerate() {
            if ui
                .selectable_label(
                    i == self.choice && self.manual.is_empty(),
                    v["name"].as_str().unwrap_or("Площадь"),
                )
                .clicked()
            {
                self.choice = i;
                self.area = None;
                self.manual.clear()
            }
        }
        if ui.button("Пример · Николаевка, Ульяновская область · 4 км").clicked() {
            self.manual = PILOT.into();
            self.site_map = true;
            self.offline = false;
            self.area = None;
            self.query.clear();
            self.results.clear();
            self.selected = Some([
                true, true, false, false, true, false, false, false, false, false,
            ]);
            self.path = new_package("Николаевка");
            self.status.clear();
        }
        ui.small("Или запад, юг, восток, север · WGS 84");
        let mut paste = false;
        ui.horizontal(|ui| {
            let field = ui.add(
                egui::TextEdit::singleline(&mut self.manual)
                    .desired_width(228.)
                    .id_salt("territory_bbox"),
            );
            if field.changed() {
                self.area = None;
            }
            paste = ui.button("Вставить").clicked()
                || (field.has_focus() && paste_shortcut(keys));
        });
        if paste {
            let text = clipboard_text(clipboard);
            if let Some([w, s, e, n]) = text.as_deref().and_then(parse_box) {
                self.manual = format!("{w}, {s}, {e}, {n}");
                self.area = None;
                self.status.clear();
            } else {
                self.status = "Вставьте координаты в порядке запад, юг, восток, север.".into();
            }
        }
        let mut spec = self
            .results
            .get(self.choice)
            .cloned()
            .unwrap_or_else(|| json!({}));
        let mut extent = None;
        if !self.manual.is_empty() {
            extent = parse_box(&self.manual);
            if extent.is_none() {
                ui.label("Проверить координаты");
            }
            spec = json!({"box":extent});
        } else if let Some(g) = spec.get("geometry") {
            let lines = rings(g);
            let bbox = bounds(&lines);
            let [w, s, e, n] = bbox;
            let [dx, dy] = sizes(bbox);
            if dx > 0. && dy > 0. {
                let scale = (ui.available_width() as f64 / dx).min(168. / dy);
                let (rect, response) = ui.allocate_exact_size(
                    egui::vec2((dx * scale) as f32, (dy * scale) as f32),
                    egui::Sense::drag(),
                );
                let point = |[x, y]: [f64; 2]| {
                    egui::pos2(
                        rect.left() + rect.width() * ((x - w) / (e - w)) as f32,
                        rect.bottom() - rect.height() * ((y - s) / (n - s)) as f32,
                    )
                };
                let inverse = |p: Pos2| {
                    [
                        w + (e - w) * ((p.x - rect.left()) / rect.width()) as f64,
                        n - (n - s) * ((p.y - rect.top()) / rect.height()) as f64,
                    ]
                };
                let accent = Color32::from_rgb(105, 105, 255);
                for line in lines {
                    ui.painter().add(egui::Shape::line(
                        line.into_iter().map(point).collect(),
                        (1.4, accent),
                    ));
                }
                if response.drag_started() {
                    self.drag = ui.input(|i| i.pointer.press_origin())
                }
                if let (Some(a), Some(b)) = (self.drag, response.interact_pointer_pos()) {
                    let r = Rect::from_two_pos(rect.clamp(a), rect.clamp(b));
                    if r.width() > 4. && r.height() > 4. {
                        let [l, b] = inverse(r.left_bottom());
                        let [r, t] = inverse(r.right_top());
                        self.area = Some([l, b, r, t])
                    }
                }
                if response.drag_stopped() {
                    self.drag = None
                }
                if let Some([l, b, r, t]) = self.area {
                    ui.painter().rect_filled(
                        Rect::from_two_pos(point([l, b]), point([r, t])),
                        0.,
                        accent.gamma_multiply(0.25),
                    );
                    if ui.small_button("Вернуть всю границу").clicked() {
                        self.area = None
                    }
                } else {
                    ui.small("Выделите меньшую область мышью");
                }
                if let Some(area) = self.area {
                    spec["box"] = json!(area)
                }
                extent = Some(self.area.unwrap_or(bbox));
            }
        }
        ui.separator();
        let [x, y] = extent.map(sizes).unwrap_or_default();
        let size = x.max(y);
        if let Some([w, s, e, n]) = extent {
            let lat = (s + n) / 2.;
            let lon = (w + e) / 2.;
            let zoom = (15.0 / size.max(0.01)).log2().floor() as i32 + 12;
            ui.hyperlink_to(
                format!("Проверить центр в OSM · {lat:.4}, {lon:.4}"),
                format!(
                    "https://www.openstreetmap.org/?mlat={lat}&mlon={lon}#map={}/{lat}/{lon}",
                    zoom.clamp(2, 19)
                ),
            );
            ui.strong(format!("{x:.1} × {y:.1} км"));
            if size > 277. {
                ui.label("Выберите до 277 км");
            }
        }
        ui.horizontal(|ui| {
            if ui
                .selectable_label(!self.offline && !self.site_map, "Overpass")
                .clicked()
            {
                self.offline = false;
                self.site_map = false;
            }
            if ui
                .selectable_label(!self.offline && self.site_map, "Карта OSM")
                .clicked()
            {
                self.offline = false;
                self.site_map = true;
            }
            if ui.selectable_label(self.offline, "Локальный PBF").clicked() {
                self.offline = true;
                self.site_map = false;
            }
        });
        if self.offline {
            ui.add(egui::TextEdit::singleline(&mut self.pbf).hint_text("Путь к .osm.pbf или .osm"));
            ui.small("Обрезать локальную выгрузку по границе");
        } else if self.site_map {
            ui.small("Один участок до 4,1 км · полная загрузка с локальной фильтрацией.");
            if size > 4.1 {
                ui.label("Уменьшите область или выберите Overpass.");
            }
        }
        ui.label("С границей");
        let selected = self.selected.get_or_insert([
            true, true, false, false, false, false, false, false, false, false,
        ]);
        for (i, name) in LAYER_NAMES.iter().enumerate() {
            let limit = match i {
                _ if self.offline => 277.,
                4 => 65.,
                5 => 25.,
                _ => 277.,
            };
            if size > limit {
                selected[i] = false
            }
            ui.add_enabled(
                size <= limit,
                egui::Checkbox::new(
                    &mut selected[i],
                    if !self.offline && (i == 4 || i == 5) {
                        format!("{name} · ≤ {limit} км")
                    } else {
                        name.to_string()
                    },
                ),
            );
        }
        ui.separator();
        ui.strong("Ландшафт");
        ui.checkbox(&mut self.copernicus, "Загрузить Copernicus GLO-30");
        if !self.copernicus {
            ui.add(
                egui::TextEdit::singleline(&mut self.dem)
                    .hint_text("ЦМР · GeoTIFF в метрах (необязательно)"),
            );
        }
        ui.add(
            egui::TextEdit::singleline(&mut self.imagery)
                .hint_text("Ортофото · GeoTIFF (необязательно)"),
        );
        if self.path.is_empty() {
            self.path = new_package("Территория");
        }
        ui.label("Путь нового пакета");
        ui.text_edit_singleline(&mut self.path);
        if extent.is_none() {
            ui.label("Выберите границу или задайте четыре координаты.");
        } else if size > 277. {
            ui.label("Уменьшите длинную сторону до 277 км.");
        } else if self.path.trim().is_empty() {
            ui.label("Введите путь нового пакета.");
        }
        if ui
            .add_enabled(
                extent.is_some()
                    && size <= 277.
                    && (!self.site_map || size <= 4.1)
                    && (!self.offline || !self.pbf.trim().is_empty())
                    && !self.path.trim().is_empty(),
                egui::Button::new("Создать территорию"),
            )
            .clicked()
        {
            spec["layers"] = json!(LAYERS
                .iter()
                .enumerate()
                .filter(|(i, _)| selected[*i])
                .map(|(_, n)| n)
                .collect::<Vec<_>>());
            if self.offline {
                spec["pbf"] = json!(self.pbf.trim());
            }
            if self.copernicus {
                spec["copernicus"] = json!(true)
            } else if !self.dem.trim().is_empty() {
                spec["dem"] = json!(self.dem.trim())
            }
            if !self.imagery.trim().is_empty() {
                spec["imagery"] = json!(self.imagery.trim());
            }
            spec["site_map"] = json!(self.site_map);
            spec["path"] = json!(self.path.trim());
            self.start(spec);
            ui.ctx().request_repaint();
        }
    }
}

#[test]
fn municipal_extent() {
    assert!(parse_box("47,53,46,54").is_none());
    assert!(parse_box("47,53,48,91").is_none());
    let g = json!({"type":"MultiPolygon","coordinates":[[[[47,53],[48,53],[48,54],[47,53]]]]});
    assert_eq!(bounds(&rings(&g)), parse_box("47, 53,48,54").unwrap());
}

#[test]
fn territory_failure_remains_visible() {
    let mut wizard = Wizard::default();
    wizard.job = Some(std::thread::spawn(|| {
        Err(failure("Tunnel connection failed: 403 Forbidden"))
    }));
    while !wizard.job.as_ref().unwrap().is_finished() {
        std::thread::yield_now();
    }
    assert!(wizard.poll().is_none());
    assert!(wizard.status.contains("403"));
    wizard.poll();
    assert!(wizard.status.contains("Ошибка создания"));
}

#[test]
fn pasted_coordinates_with_line_breaks() {
    let bbox = Some([47.195, 53.575, 47.215, 53.585]);
    assert_eq!(parse_box("47.195, 53.575, 47.215, 53.585\r\n"), bbox);
    assert_eq!(parse_box("47.195\t53.575\n47.215;53.585"), bbox);
    assert_eq!(parse_box("47.195 53.575 47.215 53.585 0"), None);
}

#[test]
fn pilot_contains_nikolayevka() {
    let bbox = parse_box(PILOT).unwrap();
    let [w, s, e, n] = bbox;
    assert!(w < 47.21153 && e > 47.21153 && s < 53.1309 && n > 53.1309);
    assert!(sizes(bbox).iter().all(|d| (3.9..4.1).contains(d)));
}

pub(crate) fn paste_shortcut(keys: &ButtonInput<KeyCode>) -> bool {
    let command = if cfg!(target_os = "macos") {
        keys.any_pressed([KeyCode::SuperLeft, KeyCode::SuperRight])
    } else {
        keys.any_pressed([KeyCode::ControlLeft, KeyCode::ControlRight])
    };
    command && keys.just_pressed(KeyCode::KeyV)
}

pub(crate) fn clipboard_text(clipboard: &mut bevy_egui::EguiClipboard) -> Option<String> {
    let text = clipboard.get_contents();
    #[cfg(target_os = "macos")]
    let text = if text.as_deref().unwrap_or("").trim().is_empty() {
        Command::new("/usr/bin/pbpaste")
            .output()
            .ok()
            .filter(|o| o.status.success())
            .and_then(|o| String::from_utf8(o.stdout).ok())
    } else {
        text
    };
    text
}

pub(crate) fn layer_label(name:&str)->&str{
    LAYERS.iter().position(|v|*v==name).map_or(name,|i|LAYER_NAMES[i])
}
