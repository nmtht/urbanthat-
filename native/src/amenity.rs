//! Native, project-owned urban furniture and hardscape; metres, no manufacturer claims.
use super::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum AssetKind {
    #[default]
    Bench,
    Lamp,
    Tree,
    Canopy,
    Bollard,
    Planter,
    Paving,
}
impl AssetKind {
    pub const POINTS: [Self; 6] = [
        Self::Bench,
        Self::Lamp,
        Self::Tree,
        Self::Canopy,
        Self::Bollard,
        Self::Planter,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Self::Bench => "Скамья",
            Self::Lamp => "Фонарь",
            Self::Tree => "Дерево",
            Self::Canopy => "Навес",
            Self::Bollard => "Боллард",
            Self::Planter => "Кашпо",
            Self::Paving => "Площадь / покрытие",
        }
    }
    fn size(self) -> [f32; 3] {
        match self {
            Self::Bench => [1.9, 0.65, 0.95],
            Self::Lamp => [0.7, 0.7, 4.2],
            Self::Tree => [4., 4., 6.],
            Self::Canopy => [4., 3., 3.],
            Self::Bollard => [0.22, 0.22, 0.85],
            Self::Planter => [1.2, 0.8, 0.8],
            Self::Paving => [1., 1., 0.12],
        }
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Finish {
    #[default]
    Natural,
    Stone,
    Brick,
    Timber,
    Dark,
}
impl Finish {
    fn label(self) -> &'static str {
        match self {
            Self::Natural => "Естественный",
            Self::Stone => "Светлый камень",
            Self::Brick => "Терракота",
            Self::Timber => "Дерево",
            Self::Dark => "Графит",
        }
    }
    pub fn rgb(self) -> [f32; 3] {
        match self {
            Self::Natural => [0.55, 0.53, 0.47],
            Self::Stone => [0.70, 0.69, 0.65],
            Self::Brick => [0.65, 0.34, 0.22],
            Self::Timber => [0.53, 0.32, 0.17],
            Self::Dark => [0.23, 0.26, 0.27],
        }
    }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AssetSpec {
    pub kind: AssetKind,
    pub width: f32,
    pub depth: f32,
    pub height: f32,
    pub rotation: f32,
    pub finish: Finish,
}
impl Default for AssetSpec {
    fn default() -> Self {
        Self::new(AssetKind::Bench)
    }
}
impl AssetSpec {
    pub fn new(kind: AssetKind) -> Self {
        let [width, depth, height] = kind.size();
        Self {
            kind,
            width,
            depth,
            height,
            rotation: 0.,
            finish: if kind == AssetKind::Bench || kind == AssetKind::Canopy {
                Finish::Timber
            } else {
                Finish::Natural
            },
        }
    }
    pub fn valid(&self) -> bool {
        (0.08..=30.).contains(&self.width)
            && (0.08..=30.).contains(&self.depth)
            && (0.03..=40.).contains(&self.height)
            && (-360.0..=360.0).contains(&self.rotation)
    }
    pub fn controls(&mut self, ui: &mut egui::Ui) -> bool {
        let before = self.clone();
        if self.kind != AssetKind::Paving {
            egui::ComboBox::from_id_salt("amenity_type")
                .selected_text(self.kind.label())
                .show_ui(ui, |ui| {
                    for k in AssetKind::POINTS {
                        if ui.selectable_label(k == self.kind, k.label()).clicked() {
                            let rotation = self.rotation;
                            *self = Self::new(k);
                            self.rotation = rotation;
                        }
                    }
                });
            for (p, name) in [
                (&mut self.width, "Ширина"),
                (&mut self.depth, "Глубина"),
                (&mut self.height, "Высота"),
            ] {
                ui.horizontal(|ui| {
                    ui.label(name);
                    ui.add(
                        egui::DragValue::new(p)
                            .range(0.08..=30.)
                            .speed(0.05)
                            .suffix(" м"),
                    );
                });
            }
            ui.add(egui::Slider::new(&mut self.rotation, -180.0..=180.0).text("Поворот, °"));
        }
        egui::ComboBox::from_id_salt("amenity_finish")
            .selected_text(self.finish.label())
            .show_ui(ui, |ui| {
                for k in [
                    Finish::Natural,
                    Finish::Stone,
                    Finish::Brick,
                    Finish::Timber,
                    Finish::Dark,
                ] {
                    ui.selectable_value(&mut self.finish, k, k.label());
                }
            });
        *self != before
    }
    fn matrix(&self) -> Quat {
        Quat::from_rotation_y(self.rotation.to_radians())
    }
    pub fn footprint(&self, p: Vec2) -> Vec<Vec2> {
        let r = self.matrix();
        [[-1., -1.], [1., -1.], [1., 1.], [-1., 1.]]
            .into_iter()
            .map(|[x, y]| p + (r * Vec3::new(x * self.width * 0.5, 0., y * self.depth * 0.5)).xz())
            .collect()
    }
    // Finite model envelope used only for the point object's native 3D selection.
    pub fn ray_hit(&self, p: Vec2, ground: f32, origin: Vec3, dir: Vec3) -> Option<f32> {
        let r = self.matrix().inverse();
        let o = r * (origin - Vec3::new(p.x, ground, p.y));
        let d = r * dir;
        let lo = Vec3::new(-self.width * 0.5, 0., -self.depth * 0.5);
        let hi = Vec3::new(self.width * 0.5, self.height, self.depth * 0.5);
        let (mut near, mut far) = (0_f32, f32::INFINITY);
        for i in 0..3 {
            if d[i].abs() < 1e-7 {
                if o[i] < lo[i] || o[i] > hi[i] {
                    return None;
                }
            } else {
                let a = (lo[i] - o[i]) / d[i];
                let b = (hi[i] - o[i]) / d[i];
                near = near.max(a.min(b));
                far = far.min(a.max(b));
                if far < near {
                    return None;
                }
            }
        }
        Some(near)
    }
}

#[derive(Component)]
pub(crate) struct AmenityVisual;
#[derive(Default)]
pub(crate) struct Cache {
    stamp: Option<(u64, u64, u8, u8)>,
    cube: Option<Handle<Mesh>>,
    round: Option<Handle<Mesh>>,
    crown: Option<Handle<Mesh>>,
    materials: std::collections::BTreeMap<([u8; 3], bool), Handle<StandardMaterial>>,
}
fn mat(
    cache: &mut Cache,
    assets: &mut Assets<StandardMaterial>,
    rgb: [f32; 3],
    emissive: bool,
) -> Handle<StandardMaterial> {
    let key = (
        rgb.map(|x| (x * 255.).round().clamp(0., 255.) as u8),
        emissive,
    );
    cache
        .materials
        .entry(key)
        .or_insert_with(|| {
            assets.add(StandardMaterial {
                base_color: Color::srgb(rgb[0], rgb[1], rgb[2]),
                perceptual_roughness: 0.78,
                emissive: if emissive {
                    LinearRgba::new(1.7, 1.3, 0.8, 1.)
                } else {
                    LinearRgba::BLACK
                },
                ..default()
            })
        })
        .clone()
}
/// Render only authored objects, never instantiate the existing district GIS POIs.
/// The stable source record remains the source of truth; these entities are derived.
pub(crate) fn sync(
    mut cache: Local<Cache>,
    mut c: Commands,
    plan: Res<Planning>,
    streets: Res<StreetEditor>,
    mut m: ResMut<Assets<Mesh>>,
    mut a: ResMut<Assets<StandardMaterial>>,
    old: Query<Entity, With<AmenityVisual>>,
) {
    if streets.ui_dragging {
        return;
    }
    let key = (
        plan.district_revision,
        plan.model_revision,
        streets.quality,
        streets.season,
    );
    if cache.stamp == Some(key) {
        return;
    }
    cache.stamp = Some(key);
    for e in &old {
        c.entity(e).despawn_recursive();
    }
    let cube = cache
        .cube
        .get_or_insert_with(|| m.add(Cuboid::new(1., 1., 1.)))
        .clone();
    let round = cache
        .round
        .get_or_insert_with(|| m.add(Cylinder::new(0.5, 1.)))
        .clone();
    let crown = cache
        .crown
        .get_or_insert_with(|| m.add(Sphere::new(0.5).mesh().ico(2).unwrap()))
        .clone();
    let steel = mat(&mut cache, &mut a, [0.19, 0.22, 0.23], false);
    let wood = mat(&mut cache, &mut a, [0.49, 0.29, 0.14], false);
    let light = mat(&mut cache, &mut a, [0.94, 0.89, 0.68], true);
    let green = mat(
        &mut cache,
        &mut a,
        if streets.season == 3 {
            [0.60, 0.61, 0.58]
        } else if streets.season == 2 {
            [0.65, 0.39, 0.15]
        } else {
            [0.24, 0.48, 0.18]
        },
        false,
    );
    for x in plan
        .districts
        .iter()
        .filter(|x| plan.legal_layers.visible(x) && plan.layers.visible(x.id))
    {
        let Some(s) = &x.amenity else { continue };
        if s.kind == AssetKind::Paving {
            if let Some(mesh) = surface(&poly(&x.points), 0.035) {
                let material = mat(&mut cache, &mut a, s.finish.rgb(), false);
                c.spawn((
                    AmenityVisual,
                    PlanMesh,
                    Mesh3d(m.add(mesh)),
                    MeshMaterial3d(material),
                    Transform::IDENTITY,
                ));
            }
            continue;
        }
        let p = x.points[0];
        let root = c
            .spawn((
                AmenityVisual,
                PlanMesh,
                Transform::from_xyz(p.x, 0., p.y)
                    .with_rotation(s.matrix())
                    .with_scale(Vec3::new(s.width, s.height, s.depth)),
                Visibility::Inherited,
            ))
            .id();
        let finish = mat(&mut cache, &mut a, s.finish.rgb(), false);
        let mut part = |mesh: &Handle<Mesh>,
                        material: &Handle<StandardMaterial>,
                        pos: [f32; 3],
                        size: [f32; 3]| {
            let child = c
                .spawn((
                    Mesh3d(mesh.clone()),
                    MeshMaterial3d(material.clone()),
                    Transform::from_translation(Vec3::from_array(pos))
                        .with_scale(Vec3::from_array(size)),
                ))
                .id();
            c.entity(root).add_child(child);
        };
        match s.kind {
            AssetKind::Bench => {
                for x in [-0.36, 0.36] {
                    part(&cube, &steel, [x, 0.25, 0.], [0.06, 0.5, 0.72]);
                    part(&cube, &steel, [x, 0.71, 0.39], [0.045, 0.58, 0.06]);
                }
                for z in [-0.23, 0., 0.23] {
                    part(&cube, &finish, [0., 0.52, z], [1., 0.075, 0.21]);
                }
                for y in [0.72, 0.85, 0.95] {
                    part(&cube, &finish, [0., y, 0.37], [1., 0.10, 0.10]);
                }
            }
            AssetKind::Lamp => {
                part(&round, &steel, [0., 0.036, 0.], [0.55, 0.072, 0.55]);
                part(&round, &steel, [0., 0.47, 0.], [0.16, 0.87, 0.16]);
                part(&cube, &finish, [0.12, 0.91, 0.], [0.75, 0.045, 0.19]);
                part(&cube, &light, [0.25, 0.88, 0.], [0.40, 0.04, 0.38]);
            }
            AssetKind::Tree => {
                part(&round, &wood, [0., 0.29, 0.], [0.08, 0.58, 0.08]);
                for (p, s) in [
                    ([0., 0.70, 0.], [0.88, 0.60, 0.88]),
                    ([-0.25, 0.65, 0.], [0.5, 0.42, 0.58]),
                    ([0.24, 0.68, 0.10], [0.52, 0.46, 0.53]),
                ] {
                    part(&crown, &green, p, s);
                }
            }
            AssetKind::Canopy => {
                for x in [-0.43, 0.43] {
                    for z in [-0.42, 0.42] {
                        part(&cube, &steel, [x, 0.47, z], [0.05, 0.94, 0.065]);
                    }
                }
                for n in 0..6 {
                    let z = -0.42 + n as f32 * 0.168;
                    part(&cube, &finish, [0., 0.97, z], [1., 0.055, 0.125]);
                }
                for x in [-0.44, 0.44] {
                    part(&cube, &steel, [x, 0.92, 0.], [0.07, 0.08, 1.]);
                }
            }
            AssetKind::Bollard => {
                part(&round, &steel, [0., 0.05, 0.], [1., 0.1, 1.]);
                part(&round, &finish, [0., 0.52, 0.], [0.78, 0.86, 0.78]);
                part(&round, &light, [0., 0.93, 0.], [0.80, 0.08, 0.80]);
            }
            AssetKind::Planter => {
                part(&cube, &finish, [0., 0.18, 0.], [1., 0.36, 1.]);
                part(&cube, &wood, [0., 0.36, 0.], [0.84, 0.04, 0.84]);
                for i in [-0.29, 0., 0.29] {
                    part(&crown, &green, [i, 0.66, 0.], [0.42, 0.67, 0.82]);
                }
            }
            AssetKind::Paving => unreachable!(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dimensions_and_rotation_roundtrip() {
        for kind in AssetKind::POINTS {
            let mut s = AssetSpec::new(kind);
            s.rotation = 90.;
            assert!(s.valid());
            let p = Vec2::new(20., 30.);
            let f = s.footprint(p);
            assert!((f[0].distance(f[1]) - s.width).abs() < 0.001);
            assert!((f[1].distance(f[2]) - s.depth).abs() < 0.001);
            assert!(s
                .ray_hit(p, 0., Vec3::new(p.x, 50., p.y), Vec3::NEG_Y)
                .is_some());
            assert!(s
                .ray_hit(p, 0., Vec3::new(100., 50., 100.), Vec3::NEG_Y)
                .is_none());
            let v = serde_json::to_value(&s).unwrap();
            assert_eq!(s, serde_json::from_value(v).unwrap());
        }
        let mut s = AssetSpec::default();
        s.height = f32::NAN;
        assert!(!s.valid());
    }
}

impl Planning {
    pub(crate) fn prepare_building(&mut self) {
        if self.building_typology.is_none() {
            self.choose_typology(lowrise::Typology::DetachedHouse);
        }
        self.list_category = Desk::Architecture;
    }
    fn choose_typology(&mut self, t: lowrise::Typology) {
        self.building_typology = Some(t);
        self.building_height = t.height();
        self.building_floors = t.floors();
        self.building_roof = t.roof();
    }
    pub(super) fn new_building_ui(&mut self, ui: &mut egui::Ui) {
        self.prepare_building();
        ui.heading("Новое здание");
        let mut next = None;
        egui::ComboBox::from_id_salt("new_typology")
            .selected_text(
                self.building_typology
                    .map_or("Свободный объём", |t| t.name()),
            )
            .show_ui(ui, |ui| {
                for t in lowrise::Typology::ALL {
                    if ui
                        .selectable_label(self.building_typology == Some(t), t.name())
                        .clicked()
                    {
                        next = Some(t);
                    }
                }
            });
        if let Some(t) = next {
            self.choose_typology(t);
        }
        ui.horizontal_wrapped(|ui| {
            if ui
                .selectable_value(&mut self.building_rectangle, true, "Прямоугольник")
                .changed()
            {
                self.draft.clear();
                self.rectangle_drag = false;
            }
            if ui
                .selectable_value(&mut self.building_rectangle, false, "Контур")
                .changed()
            {
                self.draft.clear();
                self.rectangle_drag = false;
            }
        });
        ui.small(if self.building_rectangle {
            "Два противоположных угла или перетащите мышью."
        } else {
            "Укажите вершины. Enter или щелчок по началу завершает контур."
        });
        ui.add(
            egui::DragValue::new(&mut self.building_height)
                .prefix("Высота стен ")
                .suffix(" м")
                .range(0.5..=1000.)
                .speed(0.1),
        );
        ui.add(
            egui::DragValue::new(&mut self.building_floors)
                .prefix("Этажей ")
                .range(1..=250),
        );
        // Before sufficient points, show all forms against a neutral rectangle.
        let preview = if self.draft.len() >= 3 && !self.building_rectangle {
            poly(&self.draft)
        } else {
            rect(Vec2::ZERO, Vec2::new(12., 8.))
        };
        self.building_roof.controls(ui, &preview);
        ui.small("Крыша выше стен, не считается жилым этажом. Для произвольного контура доступны плоская и односкатная.");
    }
    pub(super) fn building_form_ui(
        &mut self,
        ui: &mut egui::Ui,
        b: &BuildingRecord,
        s: &mut BuildingSpec,
    ) -> bool {
        let mut changed = false;
        if let Some(t) = s.typology {
            ui.strong(t.name());
        }
        if b.owner.is_none() && !b.imported {
            ui.menu_button(
                "Тип здания · применить шаблон",
                |ui| {
                    ui.small("Заменяет назначение, кровлю и внешний вид; контур сохраняется.");
                    for t in lowrise::Typology::ALL {
                        if ui.button(t.name()).clicked() {
                            let mut candidate = s.clone();
                            t.apply(&mut candidate);
                            if let Err(e) = candidate.roof.shape_support(&b.footprint) {
                                self.notice = format!("{e}. Выберите форму кровли вручную.");
                            } else if self
                                .resize_native_building(b.key, t.height(), t.floors())
                                .is_ok()
                            {
                                if let Some(record) = self.pinned.get_mut(&b.key) {
                                    record.kind = t.kind();
                                }
                                *s = candidate;
                                changed = true;
                            }
                            ui.close_menu();
                        }
                    }
                },
            );
        }
        let mut roof = s.roof;
        if (b.owner.is_none() || self.pinned.contains_key(&b.key))
            && roof.controls(ui, &b.footprint)
        {
            if roof.is_pitched()
                && (!s.operations.is_empty() || s.composition.form != massing::Form::Block)
            {
                self.notice = "Для скатной кровли сначала сбросьте составной объём в блок.".into();
            } else if roof.shape_support(&b.footprint).is_ok() {
                s.roof = roof;
                if roof.is_pitched() {
                    s.green_roof = false;
                    s.rooftop_plant = false;
                }
                changed = true;
            }
        }
        ui.horizontal(|ui| {
            ui.label("Фасад");
            let mut rgb = s.palette();
            if ui.color_edit_button_rgb(&mut rgb).changed() {
                s.color = rgb;
                s.custom_color = true;
                changed = true;
            }
            if ui.small_button("Авто").clicked() {
                s.custom_color = false;
                changed = true;
            }
        });
        if let Some((lo, hi)) = bounds(&b.footprint) {
            let mut size = hi - lo;
            let old = size;
            ui.horizontal(|ui| {
                ui.label("Габариты X × Z, м");
                ui.add(
                    egui::DragValue::new(&mut size.x)
                        .range(1.0..=5000.)
                        .speed(0.1),
                );
                ui.add(
                    egui::DragValue::new(&mut size.y)
                        .range(1.0..=5000.)
                        .speed(0.1),
                );
            });
            if size != old && old.min_element() > 0.05 && b.footprint.interiors().is_empty() {
                let center = (hi + lo) * 0.5;
                let points = ring_points(b.footprint.exterior())
                    .into_iter()
                    .map(|p| center + (p - center) * size / old)
                    .collect();
                if let Err(e) = self.set_native_footprint(b.key, points) {
                    self.notice = e;
                }
            }
        }
        if ui.button("Изменить вершины в сцене").clicked() {
            self.set_tool(PlanTool::Vertex);
        }
        changed
    }
    pub(crate) fn create_amenity(&mut self, points: Vec<Vec2>, area: bool) -> Result<u64, String> {
        let mut spec = self.amenity_draft.clone();
        if area {
            if spec.kind != AssetKind::Paving {
                spec = AssetSpec::new(AssetKind::Paving)
            }
        } else if spec.kind == AssetKind::Paving {
            spec = AssetSpec::default();
        }
        let mut x = districts::Feature::new(
            if area {
                districts::Kind::PublicSpace
            } else {
                districts::Kind::StreetFurniture
            },
            points,
            spec.kind.label().into(),
        );
        x.amenity = Some(spec);
        if !x.valid() {
            return Err("Проверьте контур, размеры и координаты.".into());
        }
        let id = x.id;
        self.clear_selection();
        self.district_ui.selected = Some(self.districts.len());
        self.districts.push(x);
        self.district_revision = new_id();
        self.wiki_ui.loaded = false;
        self.notice = "Создан самостоятельный объект благоустройства".into();
        Ok(id)
    }
    pub(crate) fn prepare_amenity(&mut self, area: bool) {
        if area {
            self.amenity_draft = AssetSpec::new(AssetKind::Paving);
        } else if self.amenity_draft.kind == AssetKind::Paving {
            self.amenity_draft = AssetSpec::default();
        }
    }
    pub(super) fn amenity_creation_ui(&mut self, ui: &mut egui::Ui) {
        let area = self.tool == PlanTool::Surface;
        self.prepare_amenity_if_needed(area);
        ui.heading(if area {
            "Новое городское пространство"
        } else {
            "Новый объект среды"
        });
        self.amenity_draft.controls(ui);
        ui.small(if area {
            "Начертите границу покрытия, Enter завершит."
        } else {
            "Щёлкните в сцене для размещения. Размеры в метрах."
        });
        ui.small("Условная проектная геометрия, не изделие конкретного производителя.");
    }
    fn prepare_amenity_if_needed(&mut self, area: bool) {
        if area != (self.amenity_draft.kind == AssetKind::Paving) {
            self.prepare_amenity(area);
        }
    }
    pub(super) fn pick_amenity_point(
        &self,
        p: Vec2,
        ray: Option<(Vec3, Vec3)>,
        i: &ImportState,
        map: bool,
    ) -> Option<usize> {
        if self.layer_mask & 2 == 0 || !self.districts.iter().any(|d| d.amenity.is_some()) {
            return None;
        }
        let building = if map {
            None
        } else {
            ray.and_then(|(o, d)| pick_building_distance(o, d, self, i).map(|p| p.1))
        };
        self.districts
            .iter()
            .enumerate()
            .filter(|(_, x)| self.legal_layers.visible(x) && self.layers.visible(x.id))
            .filter_map(|(j, x)| {
                let s = x.amenity.as_ref().filter(|s| s.kind != AssetKind::Paving)?;
                let q = *x.points.first()?;
                let hit = if map {
                    let f = s.footprint(q);
                    if !poly(&f).intersects(&geo::Point::new(p.x as f64, p.y as f64)) {
                        return None;
                    }
                    p.distance(q)
                } else {
                    let (o, d) = ray?;
                    s.ray_hit(q, i.elevation(q), o, d)?
                };
                if building.is_some_and(|t| t < hit) {
                    return None;
                }
                Some((j, hit))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|p| p.0)
    }
    pub(super) fn pick_surface(&self, p: Vec2) -> Option<usize> {
        if self.layer_mask & 2 == 0 {
            return None;
        }
        self.districts.iter().rposition(|x| {
            x.kind == districts::Kind::PublicSpace
                && self.legal_layers.visible(x)
                && self.layers.visible(x.id)
                && poly(&x.points).intersects(&geo::Point::new(p.x as f64, p.y as f64))
        })
    }
    pub(super) fn amenity_list(&mut self, ui: &mut egui::Ui, streets: &mut StreetEditor) {
        let rows = self
            .districts
            .iter()
            .enumerate()
            .filter(|(_, d)| d.amenity.is_some() && self.legal_layers.visible(d))
            .map(|(i, d)| (i, d.name.as_str()))
            .collect::<Vec<_>>();
        if rows.is_empty() {
            return;
        }
        ui.separator();
        ui.small(format!("Благоустройство · {}", rows.len()));
        egui::ScrollArea::vertical()
            .id_salt("amenity_inventory")
            .max_height(190.)
            .show_rows(ui, 20., rows.len(), |ui, range| {
                for row in range {
                    let (i, name) = rows[row];
                    if ui
                        .selectable_label(self.district_ui.selected == Some(i), name)
                        .clicked()
                    {
                        self.selected = None;
                        self.multi.clear();
                        self.district_ui.selected = Some(i);
                        streets.selected = None;
                    }
                }
            });
    }
    pub(super) fn amenity_inspector(
        &mut self,
        ui: &mut egui::Ui,
        streets: &mut StreetEditor,
        o: &mut Orbit,
        import: &ImportState,
    ) -> bool {
        let Some(j) = self.district_ui.selected else {
            return false;
        };
        let Some(mut item) = self
            .districts
            .get(j)
            .filter(|d| d.amenity.is_some())
            .cloned()
        else {
            return false;
        };
        let before = serde_json::to_value(&item).ok();
        let s = item.amenity.as_mut().unwrap();
        ui.heading(s.kind.label());
        ui.text_edit_singleline(&mut item.name);
        let center = item.points.iter().sum::<Vec2>() / item.points.len() as f32;
        if ui.button("Показать объект").clicked() {
            o.target = Vec3::new(
                center.x,
                import.elevation(center) + s.height * 0.5,
                center.y,
            );
            o.distance = if s.kind == AssetKind::Paving {
                let (lo, hi) = bounds(&poly(&item.points)).unwrap();
                (hi - lo).max_element() * 2.5
            } else {
                (s.width.max(s.depth).max(s.height) * 4.).max(12.)
            };
        }
        let locked = self.locked.contains(&item.id);
        if locked {
            ui.label("Объект закреплён");
            return true;
        }
        s.controls(ui);
        if s.kind == AssetKind::Paving {
            ui.label(format!(
                "Площадь {:.1} м²",
                poly(&item.points).unsigned_area()
            ));
            ui.collapsing("Вершины покрытия", |ui| {
                for (i, p) in item.points.iter_mut().enumerate() {
                    ui.horizontal(|ui| {
                        ui.small(format!("{}", i + 1));
                        ui.add(egui::DragValue::new(&mut p.x).prefix("X ").speed(0.2));
                        ui.add(egui::DragValue::new(&mut p.y).prefix("Z ").speed(0.2));
                    });
                }
            });
        } else {
            let p = &mut item.points[0];
            ui.horizontal(|ui| {
                ui.label("Положение");
                ui.add(egui::DragValue::new(&mut p.x).prefix("X ").speed(0.2));
                ui.add(egui::DragValue::new(&mut p.y).prefix("Z ").speed(0.2));
            });
        }
        if ui
            .button("Переместить / изменить вершины в сцене")
            .clicked()
        {
            self.set_tool(PlanTool::Vertex);
        }
        ui.collapsing("Примечание", |ui| {
            ui.text_edit_multiline(&mut item.note);
        });
        if serde_json::to_value(&item).ok() != before {
            if item.valid() {
                self.districts[j] = item;
                self.district_revision = new_id();
                self.wiki_ui.loaded = false;
            } else {
                self.notice = "Правка отклонена: недопустимая геометрия или размеры".into();
            }
        }
        if ui.button("Удалить объект").clicked() {
            self.delete(streets);
        }
        true
    }
}

/// Generic authored city scene, generated through the same admission path as
/// the editor. This is a fictional software QA sample, not a town model.
pub(crate) fn seed_city(plan: &mut Planning, streets: &mut StreetEditor) -> Result<(), String> {
    *plan = Planning::default();
    streets.replace(vec![]);
    streets.default_profile = Profile {
        sidewalk: 3.,
        green: 1.2,
        lamps: true,
        lamp_spacing: 21.,
        ..default()
    };
    streets.add(vec![Vec2::new(-65., -23.), Vec2::new(65., -23.)]);
    streets.default_profile = Profile {
        lanes: 1,
        sidewalk: 2.,
        lamps: false,
        ..default()
    };
    streets.add(vec![Vec2::new(-57., -23.), Vec2::new(-57., 39.)]);
    streets.default_profile = Profile::default();
    plan.boundary = vec![
        Vec2::new(-71., -37.),
        Vec2::new(71., -37.),
        Vec2::new(71., 47.),
        Vec2::new(-71., 47.),
    ];
    for (t, lo, hi) in [
        (
            lowrise::Typology::DetachedHouse,
            Vec2::new(-45., -8.),
            Vec2::new(-33., 4.),
        ),
        (
            lowrise::Typology::Townhouse,
            Vec2::new(-28., -9.),
            Vec2::new(-10., 3.),
        ),
        (
            lowrise::Typology::SmallApartment,
            Vec2::new(-44., 16.),
            Vec2::new(-27., 31.),
        ),
        (
            lowrise::Typology::Shop,
            Vec2::new(24., -9.),
            Vec2::new(44., 2.),
        ),
        (
            lowrise::Typology::Public,
            Vec2::new(30., 16.),
            Vec2::new(48., 31.),
        ),
        (
            lowrise::Typology::MixedUse,
            Vec2::new(5., -10.),
            Vec2::new(20., 2.),
        ),
        (
            lowrise::Typology::Workshop,
            Vec2::new(-17., 30.),
            Vec2::new(1., 40.),
        ),
    ] {
        let n = plan.pinned.len();
        plan.choose_typology(t);
        plan.set_tool(PlanTool::Building);
        plan.building_rectangle = true;
        plan.draft = vec![lo, hi];
        complete(plan, streets);
        if plan.pinned.len() != n + 1 {
            return Err(format!("Не создано {}: {}", t.name(), plan.notice));
        }
    }
    plan.prepare_amenity(true);
    plan.amenity_draft.finish = Finish::Stone;
    plan.create_amenity(
        vec![
            Vec2::new(-22., 7.),
            Vec2::new(23., 7.),
            Vec2::new(23., 26.),
            Vec2::new(-22., 26.),
        ],
        true,
    )?;
    for (kind, pos, rot) in [
        (AssetKind::Canopy, Vec2::new(1., 17.), 0.),
        (AssetKind::Bench, Vec2::new(-5., 12.), 0.),
        (AssetKind::Bench, Vec2::new(8., 12.), 180.),
        (AssetKind::Bench, Vec2::new(17., 21.), 90.),
        (AssetKind::Lamp, Vec2::new(-16., 10.), 90.),
        (AssetKind::Lamp, Vec2::new(17., 10.), 0.),
        (AssetKind::Lamp, Vec2::new(17., 24.), 90.),
        (AssetKind::Tree, Vec2::new(-17., 22.), 0.),
        (AssetKind::Tree, Vec2::new(-7., 24.), 0.),
        (AssetKind::Tree, Vec2::new(6., 24.), 0.),
        (AssetKind::Tree, Vec2::new(21., 15.), 0.),
        (AssetKind::Planter, Vec2::new(-5., 8.), 0.),
        (AssetKind::Planter, Vec2::new(9., 8.), 0.),
        (AssetKind::Bollard, Vec2::new(-2., 8.), 0.),
        (AssetKind::Bollard, Vec2::new(5., 8.), 0.),
    ] {
        plan.amenity_draft = AssetSpec::new(kind);
        plan.amenity_draft.rotation = rot;
        plan.create_amenity(vec![pos], false)?;
    }
    plan.set_tool(PlanTool::Select);
    plan.clear_selection();
    plan.dirty = true;
    Ok(())
}
pub(crate) fn exercise_editor(
    plan: &mut Planning,
    streets: &mut StreetEditor,
    import: &ImportState,
) -> Result<serde_json::Value, String> {
    // Native ray selection of the authored roof, through the same pick path.
    let key = plan
        .pinned
        .values()
        .find(|b| {
            plan.building_overrides
                .get(&b.key)
                .is_some_and(|s| s.typology == Some(lowrise::Typology::DetachedHouse))
        })
        .ok_or("Нет дома")?
        .key;
    let b = plan.pinned.get(&key).unwrap().clone();
    let spec = plan.building_overrides.get(&key).cloned().unwrap();
    let (lo, hi) = bounds(&b.footprint).unwrap();
    let center = (lo + hi) * 0.5;
    let (picked, t) = pick_building_distance(
        Vec3::new(center.x, 100., center.y),
        Vec3::NEG_Y,
        plan,
        import,
    )
    .ok_or("Не выбран дом")?;
    if picked != Pick::Building(key)
        || (100. - t - b.height - spec.roof.effective_rise(&b.footprint)).abs() > 0.05
    {
        return Err("Выбор по скатной кровле".into());
    }
    plan.selected = Some(picked);
    plan.district_ui.selected = None;
    plan.resize_native_building(key, b.height + 0.4, b.count)?;
    // Select and move an actual point object and a surface; do not alter unrelated data.
    let bench = plan
        .districts
        .iter()
        .position(|x| {
            x.amenity
                .as_ref()
                .is_some_and(|s| s.kind == AssetKind::Bench)
        })
        .ok_or("Нет скамьи")?;
    let p = plan.districts[bench].points[0];
    let id = plan.districts[bench].id;
    let selected = plan
        .pick_amenity_point(
            p,
            Some((Vec3::new(p.x, 30., p.y), Vec3::NEG_Y)),
            import,
            false,
        )
        .ok_or("Нет ray pick мебели")?;
    if selected != bench {
        return Err("Выбран чужой объект".into());
    }
    plan.selected = None;
    plan.district_ui.selected = Some(bench);
    plan.apply_vertices(streets, vec![p + Vec2::new(0.6, 0.2)]);
    let x = &mut plan.districts[bench];
    x.amenity.as_mut().unwrap().rotation = 45.;
    x.amenity.as_mut().unwrap().finish = Finish::Dark;
    if x.id != id || x.points[0] == p || !x.valid() {
        return Err("Не прошла правка объекта".into());
    }
    plan.district_revision = new_id();
    let paving = plan
        .districts
        .iter()
        .find(|x| x.kind == districts::Kind::PublicSpace)
        .ok_or("Нет покрытия")?;
    if plan
        .pick_surface(Vec2::new(-12., 15.))
        .map(|i| plan.districts[i].id)
        != Some(paving.id)
    {
        return Err("Не выбрана площадь".into());
    }
    // Select an independent bollard and delete with the real editor method.
    let j = plan
        .districts
        .iter()
        .position(|x| {
            x.amenity
                .as_ref()
                .is_some_and(|s| s.kind == AssetKind::Bollard)
        })
        .unwrap();
    let removed = plan.districts[j].id;
    plan.district_ui.selected = Some(j);
    plan.delete(streets);
    if plan.districts.iter().any(|x| x.id == removed) {
        return Err("Удаление объекта не применено".into());
    }
    Ok(
        serde_json::json!({"roof_ray_pick":true,"height_edit":true,"asset_ray_pick":true,"asset_move_rotate_material":true,"surface_pick":true,"asset_delete":true,"stable_id":true}),
    )
}
