mod cartography;
mod stream;
use crate::Orbit;
use bevy::prelude::*;
use bevy_egui::egui::{self, Color32 as Ink};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    path::Path,
};

#[derive(Serialize, Deserialize, Clone)]
struct Style {
    id: usize,
    visible: bool,
    color: [u8; 3],
    opacity: u8,
}
#[derive(Serialize, Deserialize, Clone)]
struct View {
    #[serde(default, skip_serializing_if = "cartography::Options::empty")]
    map: cartography::Options,
    name: String,
    target: [f32; 2],
    distance: f32,
    styles: Vec<Style>,
}
#[derive(Default, Serialize, Deserialize, Clone)]
pub struct Link {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    areas: Vec<Area>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    sources: BTreeMap<u64, Vec<u64>>,
    #[serde(default, skip_serializing_if = "cartography::Options::empty")]
    map: cartography::Options,
    path: String,
    styles: Vec<Style>,
    views: Vec<View>,
}
#[derive(Deserialize)]
struct Layer {
    name: String,
    bounds: [f64; 4],
    count: u64,
    raster: bool,
    tiles: HashSet<String>,
}
#[derive(Deserialize)]
struct Place {
    name: String,
    layer: usize,
    xy: [f64; 2],
    attrs: BTreeMap<String, String>,
}
#[derive(Deserialize)]
struct Catalog {
    #[serde(default)]
    scales_km: Vec<u16>,
    version: u32,
    origin: [f64; 2],
    size: f32,
    layers: Vec<Layer>,
    places: Vec<Place>,
}
#[derive(Serialize, Deserialize, Clone)]
struct Area {
    name: String,
    center: Vec2,
    side: f32,
}
#[derive(Default)]
pub struct Browser {
    range_revision: Option<u64>,
    range: Option<(f32, f32)>,
    draft_area: String,
    side: f32,
    preview: bool,
    transfer_note: String,
    jump: Option<(Vec2, f32)>,
    picking_site: bool,
    editing: bool,
    pub snap_gis: bool,
    pixels_per_meter: f32,
    viewport: Option<egui::Rect>,
    pub hide_reference: bool,
    back: Option<(String, Vec3, f32, bool)>,
    vectors: cartography::Map,
    wizard: crate::osm::Wizard,
    path: String,
    loaded: String,
    catalog: Option<Arc<Catalog>>,
    error: String,
    query: String,
    title: String,
    stream: stream::Stream,
}
fn local([lat, lon]: [f64; 2], [x, y]: [f64; 2]) -> Vec2 {
    Vec2::new(
        ((x - lon) * 111320. * lat.to_radians().cos()) as f32,
        ((lat - y) * 111132.) as f32,
    )
}
fn go(o: &mut Orbit, p: Vec2, d: f32) {
    o.target = Vec3::new(p.x, 0., p.y);
    o.distance = d.clamp(4., 600000.);
}
impl Catalog {
    fn read(path: &str) -> Result<Self, String> {
        let data =
            std::fs::read(Path::new(path).join("manifest.json")).map_err(|e| e.to_string())?;
        let c: Self = serde_json::from_slice(&data).map_err(|e| e.to_string())?;
        if c.scales_km.len() > 8
            || c.scales_km.iter().any(|k| !(1..=300).contains(k))
            || c.version != 1
            || !(1.0..=300000.).contains(&c.size)
            || c.layers.is_empty()
            || c.origin[0].abs() > 89.
            || c.origin[1].abs() > 180.
            || c.places.iter().any(|p| p.layer >= c.layers.len())
        {
            return Err("Некорректный или несовместимый пакет территории".into());
        }
        Ok(c)
    }
    fn overview(&self, o: &mut Orbit) {
        go(o, Vec2::ZERO, self.size * 1.55)
    }
}
impl Link {
    pub(crate) fn history_hint(&self)->u64{use std::hash::{Hash,Hasher};let mut h=std::collections::hash_map::DefaultHasher::new();self.path.hash(&mut h);self.sources.len().hash(&mut h);self.styles.len().hash(&mut h);self.views.len().hash(&mut h);self.areas.len().hash(&mut h);h.finish()}

    pub fn attached(&self) -> bool {
        !self.path.is_empty()
    }
    pub fn relief(&self) -> (crate::terrain::relief::Mode, u8, u16) {
        (self.map.relief, self.map.intensity, self.map.interval)
    }
}
impl Browser {
    pub fn sync(&mut self, link: &Link) {
        if self.loaded != link.path {
            self.preview = false;
            self.transfer_note.clear();
            self.back = None;
            self.picking_site = false;
            self.viewport = None;
            self.jump = None;
            self.loaded = link.path.clone();
            self.path = self.loaded.clone();
            self.stream = default();
            self.error.clear();
            self.vectors = default();
            self.catalog = if self.path.is_empty() {
                None
            } else {
                match Catalog::read(&self.path) {
                    Ok(c) => {
                        let c = Arc::new(c);
                        self.stream = stream::Stream::start(self.path.clone(), c.clone());
                        Some(c)
                    }
                    Err(e) => {
                        self.error = e;
                        None
                    }
                }
            };
        }
        self.stream.poll(&mut self.vectors);
    }

    pub fn loading_view(&self) -> bool { self.stream.loading() || self.geometry_pending() }
    pub fn geometry_pending(&self) -> bool {
        self.vectors.pending() > 0
    }
    pub fn editing(&self) -> bool {
        self.editing
    }
    pub fn set_editing(&mut self, active: bool) {
        self.editing = active;
        self.picking_site = false;
        self.preview = false;
    }
    pub fn to_site(&mut self, state: &crate::ImportState, o: &mut Orbit) {
        self.back = Some((state.link.path.clone(), o.target, o.distance, o.top));
        self.picking_site = false;
        if let Some((point, distance)) = self.jump.take() {
            go(o, point, distance);
        }
        o.top = false;
        o.target.y = state.elevation(o.target.xz());
    }

    pub fn site_navigation(&mut self, ui: &mut egui::Ui, o: &mut Orbit) -> bool {
        if ui.button("Открыть в 3D").clicked() {
            return true;
        }
        ui.toggle_value(&mut self.picking_site, "Указать точку для 3D");
        if self.picking_site {
            ui.small("Щёлкните на карте · Esc отменяет");
        }
        if let Some(point) = self.vectors.target() {
            if ui.button("Показать выбор в 3D").clicked() {
                self.jump = Some((point, o.distance.clamp(80., 600.)));
                return true;
            }
        }
        if self.back.is_some() && ui.button("Предыдущий вид карты").clicked() {
            if let Some((_, target, distance, top)) = self.back.take() {
                o.target = target;
                o.distance = distance;
                o.top = top;
            }
        }
        false
    }

    pub fn pending_site(&mut self, ctx: &egui::Context) -> bool {
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.picking_site = false;
            self.jump = None;
        }
        self.jump.is_some()
    }

    pub fn return_to_map(&mut self, o: &mut Orbit) {
        o.top = true;
        o.target.y = 0.;
        self.picking_site = false;
        self.jump = None;
    }

    pub fn legend(&self, link: &Link) -> Vec<(&str, Ink)> {
        if !link.map.legend || link.path.is_empty() {
            return vec![];
        }
        self.vectors
            .legend
            .iter()
            .rev()
            .take(12)
            .map(|(n, c)| (crate::osm::layer_label(n), *c))
            .collect()
    }
    pub fn open(&mut self, path: String, state: &mut crate::ImportState, o: &mut Orbit) {
        self.path = path.clone();
        match Catalog::read(&path) {
            Ok(c) => {
                if state.origin.is_some_and(|p| p != c.origin) {
                    self.error = "Другое начало координат. Создайте новый проект.".into();
                    return;
                }
                let dem = Path::new(&path).join("terrain.tif");
                let mut note = String::new();
                if dem.is_file() {
                    if state.terrain.has_grid() {
                        note = "Рельеф сохранён. Замените в разделе «Участок».".into();
                    } else if let Err(e) = state.terrain.package_dem(&dem.to_string_lossy()) {
                        self.error = e;
                        return;
                    }
                }
                self.back = None;
                self.picking_site = false;
                self.viewport = None;
                self.jump = None;
                state.terrain_revision = state.terrain_revision.wrapping_add(1);
                let palette = [
                    [101, 158, 138],
                    [105, 105, 255],
                    [204, 84, 119],
                    [65, 148, 191],
                ];
                if state.link.styles.len() == c.layers.len() && state.origin == Some(c.origin) {
                    state.link.path = path.clone();
                } else {
                    state.link = Link {
                        areas: std::mem::take(&mut state.link.areas),
                        sources: std::mem::take(&mut state.link.sources),
                        map: default(),
                        path: path.clone(),
                        views: vec![],
                        styles: c
                            .layers
                            .iter()
                            .enumerate()
                            .map(|(id, l)| Style {
                                id,
                                visible: true,
                                color: if l.raster { [255; 3] } else { palette[id % 4] },
                                opacity: if l.raster { 85 } else { 245 },
                            })
                            .collect(),
                    };
                }
                state.origin = Some(c.origin);
                c.overview(o);
                self.vectors = default();
                let c = Arc::new(c);
                self.stream = stream::Stream::start(path.clone(), c.clone());
                self.loaded = path;
                self.catalog = Some(c);

                self.error = note;
            }
            Err(e) => self.error = e,
        }
    }
    pub fn update_wizard(
        &mut self,
        ctx: &egui::Context,
        state: &mut crate::ImportState,
        o: &mut Orbit,
    ) {
        if let Some(path) = self.wizard.poll() {
            self.open(path.clone(), state, o);
            self.wizard.open_result(&self.error, &path);
        }
        self.wizard.banner(ctx);
    }
    fn apply_package_selection(&mut self,choice:Option<std::path::PathBuf>){
        match crate::file_dialog::PathKind::AtlasFolder.apply_choice(&mut self.path,choice){
            Ok(true)=>self.error.clear(),Ok(false)=>(),Err(error)=>self.error=error.into(),
        }
    }
    fn apply_package_paste(&mut self,text:Option<&str>,files:Vec<std::path::PathBuf>){
        match crate::file_dialog::PathKind::AtlasFolder.apply_desktop_paste(&mut self.path,text,files){
            Ok(())=>self.error.clear(),Err(error)=>self.error=error.into(),
        }
    }
    pub fn tools(
        &mut self,
        ui: &mut egui::Ui,
        state: &mut crate::ImportState,
        o: &mut Orbit,
        clipboard: &mut bevy_egui::EguiClipboard,
        keys: &ButtonInput<KeyCode>,
        parent: Option<&winit::window::Window>,
    ) {
        ui.toggle_value(&mut self.wizard.show, "Создать территорию по карте");
        ui.separator();
        ui.strong("Автономный атлас");
        let old_path = self.path.clone();
        let field =
            ui.add(egui::TextEdit::singleline(&mut self.path).hint_text("Путь к .utproject"));
        let pasted = if field.has_focus() {
            ui.input(|i| {
                i.events.iter().find_map(|e| match e {
                    egui::Event::Paste(text) => Some(text.clone()),
                    _ => None,
                })
            })
        } else {
            None
        };
        let (choose, paste, open) = ui
            .horizontal_wrapped(|ui| {
                (
                    ui.button("Выбрать папку…").on_hover_text("Выберите саму папку .utproject").clicked(),
                    ui.button("Вставить").on_hover_text("Заменить путь из буфера обмена").clicked(),
                    ui.button("Открыть пакет").clicked(),
                )
            })
            .inner;
        if field.changed(){self.error.clear();}
        if choose {
            let choice = crate::file_dialog::PathKind::AtlasFolder.pick(&self.path, |dialog|
                if let Some(window)=parent{dialog.set_parent(window)}else{dialog});
            self.apply_package_selection(choice);
        } else if paste || pasted.is_some() || (field.has_focus() && crate::osm::paste_shortcut(keys)) {
            let text = pasted.or_else(|| crate::osm::clipboard_text(clipboard));
            if !paste{self.path=old_path;}
            self.apply_package_paste(text.as_deref(),crate::file_dialog::clipboard_files());
        }
        if open {
            // Selecting a folder never opens it; explicit Open follows normal Catalog validation.
            if let Some(path)=package_path(&self.path).map(std::path::PathBuf::from){
                match crate::file_dialog::PathKind::AtlasFolder.apply_choice(&mut self.path,Some(path)){
                    Ok(true)=>self.open(self.path.clone(),state,o),
                    Ok(false)=>(),
                    Err(error)=>self.error=error.into(),
                }
            }else{self.error="Укажите путь к одной папке .utproject.".into();}
        }
        if !self.error.is_empty() {
            ui.colored_label(Ink::from_rgb(205, 81, 75), &self.error);
        }
        let Some(c) = &self.catalog else { return };
        if ui.button("Обзор района").clicked() {
            c.overview(o)
        }
        if !c.scales_km.is_empty() {
            ui.horizontal_wrapped(|ui| {
                for &km in &c.scales_km {
                    if ui.button(format!("{km} км")).clicked() {
                        go(o, Vec2::ZERO, f32::from(km) * 1000. / 0.83);
                    }
                }
            });
        }
        ui.separator();
        if self.range_revision != Some(state.terrain_revision) {
            self.range = state.terrain.elevation_range();
            self.range_revision = Some(state.terrain_revision);
        }
        if let Some((low, high)) = self.range {
            use crate::terrain::relief::Mode::*;
            let map = &mut state.link.map;
            ui.strong("Рельеф");
            ui.small(format!("{low:.0} – {high:.0} м"));
            ui.horizontal_wrapped(|ui| {
                for mode in [Off, Height, Slope, Aspect, Shade] {
                    ui.selectable_value(&mut map.relief, mode, match mode{Off=>"Выкл.",Height=>"Высота",Slope=>"Уклон",Aspect=>"Экспозиция",Shade=>"Отмывка"});
                }
            });
            if map.relief != Off {
                ui.small(match map.relief {
                    Height => "Низины бирюзовые, вершины коричневые",
                    Slope => "0° — зелёный, от 30° — красный",
                    Aspect => "С — синий, В — золотой, Ю — красный, З — зелёный",
                    _ => "Свет с СЗ",
                });
                ui.add(
                    egui::Slider::new(&mut map.intensity, 0..=255)
                        .show_value(false)
                        .text("Тон"),
                );
            }
            ui.small("Сечение горизонталей, м");
            ui.horizontal_wrapped(|ui| {
                for (v, title) in [
                    (0, "Авто"),
                    (2, "2"),
                    (5, "5"),
                    (10, "10"),
                    (20, "20"),
                    (50, "50"),
                    (u16::MAX, "Выкл."),
                ] {
                    ui.selectable_value(&mut map.interval, v, title);
                }
            });
            ui.separator();
        }
        ui.strong("Закладки атласа");
        ui.add(egui::TextEdit::singleline(&mut self.title).hint_text("Название вида"));
        let link = &mut state.link;
        if ui
            .add_enabled(
                !self.title.trim().is_empty(),
                egui::Button::new("+ Сохранить вид"),
            )
            .clicked()
        {
            link.views.push(View {
                map: link.map.clone(),
                name: std::mem::take(&mut self.title),
                target: o.target.xz().to_array(),
                distance: o.distance,
                styles: link.styles.clone(),
            })
        }
        link.views.retain(|v| {
            ui.horizontal(|ui| {
                if ui.button(&v.name).clicked() {
                    go(o, v.target.into(), v.distance);
                    link.map = v.map.clone();
                    link.styles = v.styles.clone()
                }
                !ui.small_button("×").clicked()
            })
            .inner
        });
    }
    pub fn inspector(
        &mut self,
        ui: &mut egui::Ui,
        link: &mut Link,
        o: &mut Orbit,
        clipboard: &mut bevy_egui::EguiClipboard,
        keys: &ButtonInput<KeyCode>,
    ) {
        if self.wizard.show {
            self.wizard.ui(ui, clipboard, keys);
            return;
        }
        let Some(c) = &self.catalog else {
            ui.label("Подготовьте GeoPackage, GeoJSON, CSV или GeoTIFF через tools/territory.py и откройте папку пакета.");
            return;
        };
        ui.label(format!(
            "{:.1} км · слоёв {} · мест {}",
            c.size / 1000.,
            c.layers.len(),
            c.places.len()
        ));
        self.stream.status(ui);
        self.vectors.controls(ui, link, c, o);
        ui.separator();
        ui.small("Слои · верхние сначала");
        let mut custom = None;
        let mut swap = None;
        let len = link.styles.len();
        for (i, s) in link.styles.iter_mut().enumerate().rev() {
            let Some(l) = c.layers.get(s.id) else {
                continue;
            };
            ui.push_id(s.id, |ui| {
                ui.horizontal(|ui| {
                    ui.checkbox(&mut s.visible, "");
                    if self.vectors.has(s.id) {
                        let mut rgb = link
                            .map
                            .paint(
                                &Style {
                                    opacity: 255,
                                    ..s.clone()
                                },
                                cartography::kind(&l.name),
                            )
                            .to_array()[..3]
                            .try_into()
                            .unwrap();
                        if ui.color_edit_button_srgb(&mut rgb).changed() {
                            custom = Some((s.id, rgb));
                        }
                    } else {
                        ui.color_edit_button_srgb(&mut s.color);
                    }
                    ui.label(crate::osm::layer_label(&l.name))
                        .on_hover_text(format!("Записей {}", l.count));
                });
                ui.horizontal(|ui| {
                    if ui.small_button("Вписать").clicked() {
                        let [w, e, b, t] = l.bounds;
                        let a = local(c.origin, [w, t]);
                        let b = local(c.origin, [e, b]);
                        go(
                            o,
                            (a + b) * 0.5,
                            (a - b).abs().max_element().max(800.) * 1.55,
                        )
                    }
                    if ui.small_button("↑").clicked() && i + 1 < len {
                        swap = Some((i, i + 1))
                    }
                    if ui.small_button("↓").clicked() && i > 0 {
                        swap = Some((i, i - 1))
                    }
                    ui.add(
                        egui::Slider::new(&mut s.opacity, 0..=255)
                            .show_value(false)
                            .text("Непрозрачность"),
                    );
                });
                if self.vectors.has(s.id) {
                    link.map.layer(ui, s.id, cartography::kind(&l.name));
                } else {
                    ui.small(if !l.tiles.is_empty() {
                        "Тайлы"
                    } else if self.stream.loading() {
                        "Индексация…"
                    } else {
                        "Недоступно"
                    });
                }
                ui.separator();
            });
        }
        if let Some((id, rgb)) = custom {
            for s in &mut link.styles {
                if s.id == id {
                    s.color = rgb;
                } else if self.vectors.has(s.id) {
                    let tint = link.map.paint(
                        &Style {
                            opacity: 255,
                            ..s.clone()
                        },
                        cartography::kind(&c.layers[s.id].name),
                    );
                    s.color = [tint.r(), tint.g(), tint.b()];
                }
            }
            link.map.theme = 6;
        }
        if let Some((a, b)) = swap {
            link.styles.swap(a, b)
        }
        ui.strong("Places");
        ui.add(egui::TextEdit::singleline(&mut self.query).hint_text("Поиск по названию"));
        let q = self.query.to_lowercase();
        for (id, p) in c
            .places
            .iter()
            .enumerate()
            .filter(|(_, p)| p.name.to_lowercase().contains(&q))
            .take(50)
        {
            ui.push_id(id, |ui| {
                if ui.button(&p.name).clicked() {
                    go(o, local(c.origin, p.xy), 2400.)
                }
                ui.collapsing("Атрибуты", |ui| {
                    for (k, v) in &p.attrs {
                        ui.label(format!("{k} · {v}"));
                    }
                });
            });
        }
    }
    pub fn paint(
        &mut self,
        p: &egui::Painter,
        link: &Link,
        origin: Option<[f64; 2]>,
        px: f32,
        project: impl Fn(Vec2) -> egui::Pos2,
        overlays: &[egui::Rect],
        active: bool,
    ) {
        self.sync(link);
        let Some(c) = &self.catalog else { return };
        if origin != Some(c.origin) {
            self.error = "Начало координат изменилось".into();
            return;
        }
        let mut n: usize = if c.size * px > 2800. {
            16
        } else if c.size * px > 720. {
            4
        } else {
            1
        };
        // Fall back to a coarser level before visible tiles exceed 96 MiB of RGBA.
        let layers = link
            .styles
            .iter()
            .filter(|s| s.visible && !self.vectors.has(s.id))
            .count();
        while n > 1 {
            let span = c.size * px / n as f32;
            let count = |v: f32| ((v / span).ceil() as usize + 1).min(n);
            if layers * count(p.clip_rect().width()) * count(p.clip_rect().height()) <= 96 {
                break;
            }
            n /= 4;
        }
        let step = c.size / n as f32;
        let mut visible = HashSet::new();
        self.pixels_per_meter = px;
        let mut frame = self.vectors.begin(p, px, overlays, active && !self.editing);
        if active {
            let origin = project(Vec2::ZERO);
            let world = |q: egui::Pos2| {
                let v = (q - origin) / px;
                egui::pos2(v.x, v.y)
            };
            self.viewport = Some(egui::Rect::from_two_pos(
                world(p.clip_rect().min),
                world(p.clip_rect().max),
            ));
            if self.picking_site {
                p.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
                if let Some(click) = frame.click.take() {
                    let q = world(click);
                    self.jump = Some((Vec2::new(q.x, q.y), 350.));
                    self.picking_site = false;
                }
            }
        }
        self.vectors.fabric(p, link, px, &project);
        self.stream.begin();
        for s in link.styles.iter().filter(|s| s.visible) {
            let Some(l) = c.layers.get(s.id) else {
                continue;
            };
            if s.opacity == 0 {
                continue;
            }
            if self.vectors.has(s.id) {
                self.vectors.draw(&mut frame, p, &project, px, s, l, link);
                continue;
            }
            if l.tiles.is_empty() {
                continue;
            }
            self.vectors.legend.push((
                l.name.clone(),
                Ink::from_rgb(s.color[0], s.color[1], s.color[2]),
            ));
            let [r, g, b] = s.color;
            let tint = Ink::from_rgba_unmultiplied(r, g, b, s.opacity);
            for y in 0..n {
                for x in 0..n {
                    let a = Vec2::new(x as f32, y as f32) * step - Vec2::splat(c.size / 2.);
                    let rect = egui::Rect::from_min_max(project(a), project(a + Vec2::splat(step)));
                    if !rect.intersects(p.clip_rect()) {
                        continue;
                    }
                    let key = format!("{}-{n}-{x}-{y}", s.id);
                    if !l.tiles.contains(&key) {
                        continue;
                    }
                    if visible.len() >= 96 {
                        self.error = "Достигнут лимит тайлов. Скройте часть слоёв.".into();
                        continue;
                    }
                    visible.insert(key.clone());
                    let Some(texture) = self.stream.tile(&self.loaded, &key) else {
                        if let Some((parent, uv)) = self.stream.parent(s.id, n, x, y) {
                            p.image(parent, rect, uv, tint);
                        }
                        continue;
                    };
                    p.image(
                        texture,
                        rect,
                        egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1., 1.)),
                        tint,
                    );
                }
            }
        }
        self.stream.finish(p.ctx(), &visible, &mut self.error);
        if active {
            let height = 70.
                + if link.map.legend {
                    self.vectors.legend.len().min(12) as f32 * 20.
                } else {
                    0.
                };
            frame.reserved.push(crate::design::free_corner(
                p.clip_rect(),
                egui::vec2(150., height),
                overlays,
                false,
            ));
            frame.reserved.push(crate::design::free_corner(
                p.clip_rect(),
                egui::vec2(40., 40.),
                &frame.reserved,
                true,
            ));
        }
        self.vectors.finish(frame, p);
        if self.vectors.pending() > 0 || self.stream.loading() {
            p.ctx().request_repaint();
        }
        let mut occupied = Vec::new();
        for place in &c.places {
            if self.vectors.has(place.layer) || !link.map.labels {
                continue;
            }
            let pt = project(local(c.origin, place.xy));
            if !p.clip_rect().contains(pt) {
                continue;
            }
            let Some(s) = link
                .styles
                .iter()
                .find(|s| s.id == place.layer && s.visible && s.opacity > 0)
            else {
                continue;
            };
            let [r, g, b] = s.color;
            p.circle_filled(pt, 4., Ink::from_rgba_unmultiplied(r, g, b, s.opacity));
            let pos = pt + egui::vec2(7., 0.);
            let galley = p.layout_no_wrap(
                place.name.clone(),
                egui::FontId::proportional(13.),
                Ink::from_black_alpha(s.opacity),
            );
            let rect = egui::Align2::LEFT_CENTER
                .anchor_size(pos, galley.size())
                .expand(2.);
            if occupied.iter().any(|r| rect.intersects(*r)) {
                continue;
            }
            occupied.push(rect);
            p.rect_filled(rect, 2., Ink::from_white_alpha(s.opacity));
            p.galley(rect.min + egui::vec2(2., 2.), galley, Ink::BLACK);
        }
    }
}

#[test]
fn municipal_coordinates_and_views() {
    let point = local([53., 47.], [47.001, 53.001]);
    assert!((point.x - 66.99).abs() < 0.1 && (point.y + 111.132).abs() < 0.01);
    let mut link = Link::default();
    link.views.push(View {
        map: default(),
        name: "Центр".into(),
        target: point.to_array(),
        distance: 55000.,
        styles: vec![Style {
            id: 3,
            color: [10, 99, 201],
            visible: false,
            opacity: 88,
        }],
    });
    let saved = serde_json::to_string(&link).unwrap();
    let loaded: Link = serde_json::from_str(&saved).unwrap();
    assert_eq!(loaded.views[0].target, point.to_array());
    assert_eq!(loaded.views[0].styles[0].opacity, 88);
    assert_eq!(loaded.views[0].name, "Центр");
}

pub fn site_reference(
    windows: Query<&Window, With<bevy::window::PrimaryWindow>>,
    atlas: Res<crate::Atlas>,
    state: Res<crate::ImportState>,
    orbit: Res<Orbit>,
    mut gizmos: Gizmos,
) {
    let b = &atlas.browser;
    if atlas.map()
        || matches!(atlas.desk, crate::Desk::Analytics | crate::Desk::Territory)
        || b.hide_reference
        || b.loaded != state.link.path
    {
        return;
    }
    if let Some(c) = b
        .catalog
        .as_ref()
        .filter(|c| Some(c.origin) == state.origin)
    {
        let height = windows
            .get_single()
            .map_or(900., |window| window.height().max(1.));
        b.vectors
            .site_reference(c, &state, &orbit, height, &mut gizmos);
    }
}
#[test]
fn territory_site_return() {
    let mut state = crate::ImportState::default();
    state.link.path = "district".into();
    state.terrain = crate::TerrainProject::demo();
    let mut o = Orbit {
        target: Vec3::new(25., 0., 32.),
        distance: 32000.,
        top: true,
        pitch: 0.8,
        yaw: 0.,
    };
    let mut b = Browser::default();
    let old = o.target;
    b.to_site(&state, &mut o);
    assert_eq!(o.target.xz(), old.xz());
    assert!(!o.top);
    assert_eq!(o.target.y, state.terrain.height(old.xz(), None).unwrap());
    assert_eq!(o.distance, 32000.);
    o.target.x += 1300.;
    o.distance = 740.;
    b.return_to_map(&mut o);
    assert_eq!(o.target, old + Vec3::X * 1300.);
    assert_eq!(o.distance, 740.);
    b.jump = Some((Vec2::new(24000., -12000.), 350.));
    b.to_site(&state, &mut o);
    assert_eq!(o.target.xz(), Vec2::new(24000., -12000.));
    assert_eq!(o.distance, 350.);
    b.return_to_map(&mut o);
    assert!(o.top);
}

#[cfg(test)] const NIKOLAEVKA: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../examples/Nikolaevka.utproject"
);

#[test]
fn nikolaevka_benchmark() {
    use std::time::Instant;
    let start = Instant::now();
    let path = std::env::var("BENCH_TERRITORY").unwrap_or_else(|_| NIKOLAEVKA.into());
    let c = Catalog::read(&path).unwrap();
    let mut map = cartography::Map::load(&path, &c);
    if path == NIKOLAEVKA {
        assert_eq!(c.places.len(), 57);
        assert_eq!(c.scales_km, [60, 10, 2]);
        let mut state = crate::ImportState::default();
        state
            .terrain
            .package_dem(&format!("{path}/terrain.tif"))
            .unwrap();
        assert!(state.terrain.elevation_range().unwrap().1 > 150.);
    }
    let link = Link {
        styles: (0..c.layers.len())
            .filter(|&id| !c.layers[id].raster)
            .map(|id| {
                assert!(map.has(id), "Нет векторного слоя {id}");
                Style {
                    id,
                    visible: true,
                    color: [60, 80, 120],
                    opacity: 245,
                }
            })
            .collect(),
        ..default()
    };
    println!("Загрузить {:?}", start.elapsed());
    let ctx = egui::Context::default();
    let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1440., 900.));
    for (km, pan) in [(60, false), (10, false), (2, false), (2, true)] {
        let px = 0.9 / km as f32;
        let mut times = Vec::new();
        for step in 0..101 {
            let shift = if pan { step as f32 * 4. } else { 0. };
            let start = Instant::now();
            let out = ctx.run(
                egui::RawInput {
                    screen_rect: Some(rect),
                    ..default()
                },
                |ctx| {
                    let p = ctx.layer_painter(egui::LayerId::background());
                    let mut frame = map.begin(&p, px, &[], true);
                    map.fabric(&p, &link, px, &|v| {
                        rect.center() + egui::vec2(v.x - shift, v.y) * px
                    });
                    for s in &link.styles {
                        map.draw(
                            &mut frame,
                            &p,
                            &|v| rect.center() + egui::vec2(v.x - shift, v.y) * px,
                            px,
                            s,
                            &c.layers[s.id],
                            &link,
                        );
                    }
                    map.finish(frame, &p);
                },
            );
            assert!(!ctx.tessellate(out.shapes, out.pixels_per_point).is_empty());
            times.push(start.elapsed());
        }
        times.remove(0);
        times.sort();
        println!(
            "{km} km {}p50 {:?} p95 {:?}",
            if pan { "pan " } else { "" },
            times[49],
            times[94]
        );
    }
}

fn package_path(text: &str) -> Option<&str> {
    crate::file_dialog::single_path(text)
}

#[test]
fn atlas_folder_picker_only_stages_path_until_explicit_open() {
    let mut browser=Browser::default();
    browser.path="original.utproject".into();
    browser.loaded="original.utproject".into();
    browser.error="previous status".into();
    browser.apply_package_selection(None);
    assert_eq!(browser.path,"original.utproject");
    assert_eq!(browser.error,"previous status");
    let target=r"C:\Мои карты\Николаевский район.utproject";
    browser.apply_package_selection(Some(std::path::PathBuf::from(target)));
    assert_eq!(browser.path,target);
    assert!(browser.error.is_empty());
    assert_eq!(browser.loaded,"original.utproject");
    assert!(browser.catalog.is_none());
    browser.apply_package_paste(Some("wrong.urbanthat"),vec![]);
    assert_eq!(browser.path,target);
    assert!(!browser.error.is_empty());
    browser.apply_package_selection(None);
    assert_eq!(browser.path,target);
    assert!(!browser.error.is_empty());
    assert_eq!(browser.loaded,"original.utproject");
    assert!(browser.catalog.is_none());
}
#[test]
fn atlas_clipboard_paths() {
    assert_eq!(
        package_path(" \"/Users/dburych/Мой проект.utproject\"\r\n"),
        Some("/Users/dburych/Мой проект.utproject")
    );
    assert_eq!(
        package_path("'/tmp/test.utproject'"),
        Some("/tmp/test.utproject")
    );
    assert_eq!(package_path("a\nb"), None);
    assert_eq!(package_path("  "), None);
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Presentation {
    path: String,
    styles: Vec<Style>,
    map: cartography::Options,
}
impl Link {
    pub fn presentation(&self) -> Presentation {
        Presentation { path: self.path.clone(), styles: self.styles.clone(), map: self.map.clone() }
    }
    pub fn matches_view(&self, v: &Presentation) -> bool {
        self.path == v.path && self.styles.len() == v.styles.len()
            && v.styles.iter().all(|s| s.id < self.styles.len())
            && (self.path.is_empty() || Path::new(&self.path).is_dir())
    }
    pub fn present(&mut self, v: &Presentation) {
        self.styles.clone_from(&v.styles);
        self.map.clone_from(&v.map);
    }
}

impl Link{
    pub(crate) fn sheet_sites(&self)->Vec<(String,Vec2,f32)>{
        self.areas.iter().map(|a|(a.name.clone(),a.center,a.side)).collect()
    }
}
