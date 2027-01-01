//! Low-rise typologies and explicitly supported roof geometry.
//!
//! The native building height remains the eave/storey height. Roof rise is above
//! it, without inventing an additional habitable floor. Gable and hip require a
//! rectangular footprint; shed is a single plane clipped to a valid polygon,
//! including holes. Unsupported shapes are reported, never filled by a hull.

use super::*;
use geo::{Area, Contains, Intersects, Point, Polygon};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum RoofForm {
    #[default]
    Flat,
    Gable,
    Hip,
    Shed,
}

impl RoofForm {
    pub const ALL: [Self; 4] = [Self::Flat, Self::Gable, Self::Hip, Self::Shed];
    pub fn name(self) -> &'static str {
        match self {
            Self::Flat => "Плоская",
            Self::Gable => "Двускатная",
            Self::Hip => "Вальмовая",
            Self::Shed => "Односкатная",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum RoofMaterial {
    #[default]
    Default,
    Tile,
    Metal,
    Slate,
}

impl RoofMaterial {
    pub const ALL: [Self; 4] = [Self::Default, Self::Tile, Self::Metal, Self::Slate];
    pub fn name(self) -> &'static str {
        match self {
            Self::Default => "Нейтральный",
            Self::Tile => "Терракотовая черепица",
            Self::Metal => "Фальцевый металл",
            Self::Slate => "Графитовая кровля",
        }
    }
    pub fn color(self, season: u8) -> [f32; 3] {
        if season == 3 {
            return [0.81, 0.84, 0.86];
        }
        match self {
            Self::Default => [0.34, 0.35, 0.37],
            Self::Tile => [0.48, 0.20, 0.13],
            Self::Metal => [0.25, 0.36, 0.40],
            Self::Slate => [0.20, 0.21, 0.24],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RoofSpec {
    pub form: RoofForm,
    /// Rise above the eave in metres (not another habitable storey).
    pub rise: f32,
    pub material: RoofMaterial,
}

impl Default for RoofSpec {
    fn default() -> Self {
        Self {
            form: RoofForm::Flat,
            rise: 2.4,
            material: RoofMaterial::Default,
        }
    }
}

impl RoofSpec {
    pub fn is_default(&self) -> bool {
        self == &Self::default()
    }
    pub fn valid(&self) -> bool {
        self.rise.is_finite()
            && if self.form == RoofForm::Flat {
                (0.0..=12.0).contains(&self.rise)
            } else {
                (0.15..=12.0).contains(&self.rise)
            }
    }
    pub fn color(&self, season: u8) -> [f32; 3] {
        self.material.color(season)
    }
    pub fn roughness(&self, season: u8) -> f32 {
        if season == 3 {
            return 0.9;
        }
        match self.material {
            RoofMaterial::Default => 0.91,
            RoofMaterial::Tile => 0.83,
            RoofMaterial::Metal => 0.36,
            RoofMaterial::Slate => 0.68,
        }
    }

    pub fn is_pitched(&self) -> bool {
        self.form != RoofForm::Flat
    }
    pub fn shape_support(&self, footprint: &Polygon<f64>) -> Result<(), RoofError> {
        shape_support(footprint, self)
    }
    /// Contextual selected-object inspector; unsupported roof forms are not committed.
    pub fn controls(&mut self, ui: &mut egui::Ui, footprint: &Polygon<f64>) -> bool {
        let before = *self;
        ui.label("Кровля");
        egui::ComboBox::from_id_salt("lowrise_roof_form")
            .selected_text(self.form.name())
            .show_ui(ui, |ui| {
                for form in RoofForm::ALL {
                    let mut candidate = *self;
                    candidate.form = form;
                    if candidate.is_pitched() {
                        candidate.rise = candidate.rise.clamp(0.15, 12.0);
                    }
                    let support = candidate.shape_support(footprint);
                    let response = ui.add_enabled(
                        support.is_ok(),
                        egui::Button::new(form.name()).selected(self.form == form),
                    );
                    if response.clicked() {
                        *self = candidate;
                        ui.close_menu();
                    }
                    if let Err(e) = support {
                        response.on_disabled_hover_text(e.to_string());
                    }
                }
            });
        if self.is_pitched() {
            if let Err(e) = self.shape_support(footprint) {
                ui.colored_label(egui::Color32::DARK_RED, e.to_string());
                if ui.button("Применить плоскую кровлю").clicked() {
                    self.form = RoofForm::Flat;
                }
            }
            ui.add(
                egui::DragValue::new(&mut self.rise)
                    .range(0.15..=12.0)
                    .speed(0.05)
                    .prefix("Подъём конька ")
                    .suffix(" м"),
            );
            let run = match self.form {
                RoofForm::Gable | RoofForm::Hip => rectangle(footprint).map(|r| r.width * 0.5),
                RoofForm::Shed => bounds(footprint).map(|(lo, hi)| (hi - lo).min_element()),
                RoofForm::Flat => None,
            };
            if let Some(run) = run.filter(|r| *r > 0.001) {
                let mut angle = (self.rise / run).atan().to_degrees();
                let min = (0.15 / run).atan().to_degrees();
                let max = (12.0 / run).atan().to_degrees();
                if ui
                    .add(
                        egui::DragValue::new(&mut angle)
                            .range(min..=max)
                            .speed(0.5)
                            .max_decimals(1)
                            .prefix("Уклон ")
                            .suffix("°"),
                    )
                    .changed()
                {
                    self.rise = (run * angle.to_radians().tan()).clamp(0.15, 12.0);
                }
                ui.small("Подъём кровли над высотой стен; не дополнительный этаж.");
            }
        }
        egui::ComboBox::from_id_salt("lowrise_roof_material")
            .selected_text(self.material.name())
            .show_ui(ui, |ui| {
                for material in RoofMaterial::ALL {
                    ui.selectable_value(&mut self.material, material, material.name());
                }
            });
        *self != before
    }

    pub fn effective_rise(&self, footprint: &Polygon<f64>) -> f32 {
        if self.is_pitched() && self.shape_support(footprint).is_ok() {
            self.rise
        } else {
            0.0
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RoofError {
    Parameters,
    Footprint,
    RectangleRequired,
    Triangulation,
}
impl std::fmt::Display for RoofError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Parameters => "Проверьте высоту кровли (0,15–12 м для скатной).",
            Self::Footprint => "Нужен корректный замкнутый контур без пересечений.",
            Self::RectangleRequired => {
                "Двускатная и вальмовая кровли поддерживают прямоугольный контур. Выберите плоскую или односкатную кровлю либо измените контур."
            }
            Self::Triangulation => "Не удалось построить кровлю из этого контура.",
        })
    }
}
impl std::error::Error for RoofError {}

fn ring_ok(ring: &geo::LineString<f64>) -> bool {
    let v = &ring.0;
    let n = v.len().saturating_sub(1);
    if !(3..=4096).contains(&n)
        || v.first() != v.last()
        || !v.iter().all(|c| c.x.is_finite() && c.y.is_finite())
    {
        return false;
    }
    let edges: Vec<_> = ring.lines().collect();
    for (i, a) in edges.iter().enumerate() {
        let d = a.end - a.start;
        if d.x * d.x + d.y * d.y <= 1e-8 {
            return false;
        }
        for (j, b) in edges.iter().enumerate().skip(i + 1) {
            if j != i + 1 && !(i == 0 && j == n - 1) && a.intersects(b) {
                return false;
            }
        }
        // Adjacent edges may share their endpoint but may not double back.
        let b = edges[(i + 1) % n];
        let back = a.start - a.end;
        let next = b.end - b.start;
        let cross = back.x * next.y - back.y * next.x;
        let dot = back.x * next.x + back.y * next.y;
        let norm =
            ((back.x * back.x + back.y * back.y) * (next.x * next.x + next.y * next.y)).sqrt();
        if cross.abs() <= 1e-12 * norm && dot > 0.0 {
            return false;
        }
    }
    true
}

fn valid_footprint(p: &Polygon<f64>) -> bool {
    let area = p.unsigned_area();
    if !area.is_finite() || area < 0.01 || !ring_ok(p.exterior()) {
        return false;
    }
    // A native roof never fills courtyards or silently repairs invalid holes.
    let shell = Polygon::new(p.exterior().clone(), vec![]);
    let mut holes: Vec<Polygon<f64>> = Vec::new();
    let mut count = p.exterior().0.len();
    for r in p.interiors() {
        count += r.0.len();
        if count > 4096 || !ring_ok(r) {
            return false;
        }
        let hole = Polygon::new(r.clone(), vec![]);
        if hole.unsigned_area() <= 0.0001
            || !shell.contains(&Point::from(r.0[0]))
            || r.intersects(p.exterior())
            || holes.iter().any(|other| other.intersects(&hole))
        {
            return false;
        }
        holes.push(hole);
    }
    // Footprints are eventually rendered as f32. Reject collapsed vertices
    // instead of building zero-area triangles at extreme coordinates.
    std::iter::once(p.exterior()).chain(p.interiors()).all(|r| {
        let v = ring_points(r);
        v.iter().all(|p| p.is_finite())
            && (0..v.len()).all(|i| v[i].distance(v[(i + 1) % v.len()]) > 0.0001)
    })
}

#[derive(Clone, Copy)]
struct Rectangle {
    corners: [Vec2; 4],
    length: f32,
    width: f32,
}

fn rectangle(p: &Polygon<f64>) -> Option<Rectangle> {
    if !p.interiors().is_empty() {
        return None;
    }
    let mut v = ring_points(p.exterior());
    // Collinear drafting vertices along a true rectangular edge need not force
    // the user to redraw the footprint. Preserve all four actual corner points.
    while v.len() > 4 {
        let i = (0..v.len()).find(|&i| {
            let a = v[(i + v.len() - 1) % v.len()];
            let b = v[i];
            let c = v[(i + 1) % v.len()];
            let ac = c - a;
            ac.length() > 0.001
                && ac.perp_dot(b - a).abs() <= 0.001 * ac.length()
                && (b - a).dot(b - c) <= 0.0
        });
        if let Some(i) = i {
            v.remove(i);
        } else {
            return None;
        }
    }
    if v.len() != 4 {
        return None;
    }
    let e = std::array::from_fn::<_, 4, _>(|i| v[(i + 1) % 4] - v[i]);
    let lengths = e.map(|d| d.length());
    if lengths.iter().any(|&a| a < 0.2) {
        return None;
    }
    // Tight angular check, plus a millimetre-scale relative parallel-side
    // check: irregular plots do not quietly get a bounding-box roof.
    if (0..4).any(|i| e[i].dot(e[(i + 1) % 4]).abs() > 0.001 * lengths[i] * lengths[(i + 1) % 4])
        || (e[0] + e[2]).length() > (lengths[0] * 0.0001).max(0.005)
        || (e[1] + e[3]).length() > (lengths[1] * 0.0001).max(0.005)
    {
        return None;
    }
    let start = if lengths[0] >= lengths[1] { 0 } else { 1 };
    Some(Rectangle {
        corners: std::array::from_fn(|i| v[(start + i) % 4]),
        length: (lengths[start] + lengths[(start + 2) % 4]) * 0.5,
        width: (lengths[(start + 1) % 4] + lengths[(start + 3) % 4]) * 0.5,
    })
}

pub fn shape_support(p: &Polygon<f64>, spec: &RoofSpec) -> Result<(), RoofError> {
    if !spec.valid() {
        return Err(RoofError::Parameters);
    }
    if !valid_footprint(p) {
        return Err(RoofError::Footprint);
    }
    if matches!(spec.form, RoofForm::Gable | RoofForm::Hip) && rectangle(p).is_none() {
        return Err(RoofError::RectangleRequired);
    }
    Ok(())
}

/// Public triangles support exact picked roof intersections, not a fictional
/// bounding-box top. Wall triangles close gable and shed sides above the eave.
#[derive(Default)]
pub struct RoofMesh {
    pub roof: Vec<[Vec3; 3]>,
    pub walls: Vec<[Vec3; 3]>,
}

fn at(p: Vec2, y: f32) -> Vec3 {
    Vec3::new(p.x, y, p.y)
}
fn triangle(out: &mut Vec<[Vec3; 3]>, mut t: [Vec3; 3], normal: Vec3) -> Result<(), RoofError> {
    let n = (t[1] - t[0]).cross(t[2] - t[0]);
    if !n.is_finite() || n.length_squared() <= 1e-12 {
        return Err(RoofError::Triangulation);
    }
    if n.dot(normal) < 0.0 {
        t.swap(1, 2);
    }
    out.push(t);
    Ok(())
}
fn quad(out: &mut Vec<[Vec3; 3]>, p: [Vec3; 4], normal: Vec3) -> Result<(), RoofError> {
    triangle(out, [p[0], p[1], p[2]], normal)?;
    triangle(out, [p[0], p[2], p[3]], normal)
}

fn plane_mesh(p: &Polygon<f64>, eave: f32, spec: &RoofSpec) -> Result<RoofMesh, RoofError> {
    let mut pts = ring_points(p.exterior());
    let mut holes = Vec::new();
    for r in p.interiors() {
        holes.push(pts.len());
        pts.extend(ring_points(r));
    }
    let lo = pts
        .iter()
        .copied()
        .reduce(Vec2::min)
        .ok_or(RoofError::Footprint)?;
    let hi = pts
        .iter()
        .copied()
        .reduce(Vec2::max)
        .ok_or(RoofError::Footprint)?;
    let d = hi - lo;
    // Single-plane shed slopes along the shorter world extent; flat has zero rise.
    let axis = if d.x <= d.y { Vec2::X } else { Vec2::Y };
    let extent = d.dot(axis);
    if extent <= 0.0001 {
        return Err(RoofError::Footprint);
    }
    let h = |q: Vec2| {
        eave + if spec.is_pitched() {
            spec.rise * ((q - lo).dot(axis) / extent).clamp(0.0, 1.0)
        } else {
            0.0
        }
    };
    let xy = pts
        .iter()
        .flat_map(|q| [q.x as f64, q.y as f64])
        .collect::<Vec<_>>();
    let ix = earcutr::earcut(&xy, &holes, 2).map_err(|_| RoofError::Triangulation)?;
    if ix.is_empty() || ix.len() % 3 != 0 {
        return Err(RoofError::Triangulation);
    }
    let mut mesh = RoofMesh::default();
    let mut projected = 0.0f64;
    for t in ix.chunks_exact(3) {
        let [a, b, c] = [pts[t[0]], pts[t[1]], pts[t[2]]];
        let cross = (b - a).perp_dot(c - a);
        if cross.abs() <= 1e-8 {
            continue;
        }
        projected += 0.5 * cross.abs() as f64;
        triangle(
            &mut mesh.roof,
            [at(a, h(a)), at(b, h(b)), at(c, h(c))],
            Vec3::Y,
        )?;
    }
    if mesh.roof.is_empty()
        || (projected - p.unsigned_area()).abs() > (0.001 * p.unsigned_area()).max(0.02)
    {
        return Err(RoofError::Triangulation);
    }
    if spec.is_pitched() {
        for (i, ring) in std::iter::once(p.exterior())
            .chain(p.interiors())
            .enumerate()
        {
            let v = ring_points(ring);
            // Shift before summation to avoid loss of winding at large coordinates.
            let origin = v[0];
            let area: f32 = (0..v.len())
                .map(|j| (v[j] - origin).perp_dot(v[(j + 1) % v.len()] - origin))
                .sum();
            let sign = if (area > 0.0) == (i == 0) { 1.0 } else { -1.0 };
            for j in 0..v.len() {
                let a = v[j];
                let b = v[(j + 1) % v.len()];
                let ha = h(a);
                let hb = h(b);
                let n = Vec3::new((b - a).y, 0.0, -(b - a).x).normalize() * sign;
                if hb > eave {
                    triangle(&mut mesh.walls, [at(a, eave), at(b, eave), at(b, hb)], n)?;
                }
                if ha > eave {
                    triangle(&mut mesh.walls, [at(a, eave), at(b, hb), at(a, ha)], n)?;
                }
            }
        }
    }
    Ok(mesh)
}

/// Generate exact roof + side infill triangles. Does not mutate model or batches.
pub fn mesh_parts(p: &Polygon<f64>, eave: f32, spec: &RoofSpec) -> Result<RoofMesh, RoofError> {
    if !eave.is_finite() || !(eave + spec.rise).is_finite() {
        return Err(RoofError::Parameters);
    }
    shape_support(p, spec)?;
    if matches!(spec.form, RoofForm::Flat | RoofForm::Shed) {
        return plane_mesh(p, eave, spec);
    }
    let r = rectangle(p).ok_or(RoofError::RectangleRequired)?;
    let [a, b, c, d] = r.corners;
    let [a3, b3, c3, d3] = [a, b, c, d].map(|q| at(q, eave));
    let left = (a + d) * 0.5;
    let right = (b + c) * 0.5;
    let high = eave + spec.rise;
    let mut mesh = RoofMesh::default();
    if spec.form == RoofForm::Gable {
        let l = at(left, high);
        let r = at(right, high);
        quad(&mut mesh.roof, [a3, b3, r, l], Vec3::Y)?;
        quad(&mut mesh.roof, [d3, l, r, c3], Vec3::Y)?;
        let axis = (right - left).normalize();
        triangle(&mut mesh.walls, [a3, d3, l], at(-axis, 0.0))?;
        triangle(&mut mesh.walls, [b3, c3, r], at(axis, 0.0))?;
    } else {
        let inset = (r.width / (2.0 * r.length)).clamp(0.0, 0.5);
        let l = at(left.lerp(right, inset), high);
        let r = at(right.lerp(left, inset), high);
        if l.distance_squared(r) <= 1e-8 {
            // Square footprint: four faces meet in a single pyramid apex.
            let apex = (l + r) * 0.5;
            for (v, w) in [(a3, b3), (b3, c3), (c3, d3), (d3, a3)] {
                triangle(&mut mesh.roof, [v, w, apex], Vec3::Y)?;
            }
        } else {
            quad(&mut mesh.roof, [a3, b3, r, l], Vec3::Y)?;
            triangle(&mut mesh.roof, [b3, c3, r], Vec3::Y)?;
            quad(&mut mesh.roof, [c3, d3, l, r], Vec3::Y)?;
            triangle(&mut mesh.roof, [d3, a3, l], Vec3::Y)?;
        }
    }
    Ok(mesh)
}

fn append(batch: &mut BoxBatch, faces: Vec<[Vec3; 3]>) {
    for t in faces {
        let n = (t[1] - t[0]).cross(t[2] - t[0]).normalize();
        let k = batch.positions.len() as u32;
        batch.positions.extend(t.map(|v| v.to_array()));
        batch.normals.extend([n.to_array(); 3]);
        batch.indices.extend([k, k + 1, k + 2]);
    }
}

/// Append the roof and the facade-colored side infill only after complete
/// validation. The caller replaces the old flat top only after success.
pub(super) fn build_roof(
    p: &Polygon<f64>,
    eave: f32,
    spec: &RoofSpec,
    walls: &mut BoxBatch,
    roof: &mut BoxBatch,
) -> Result<(), RoofError> {
    let parts = mesh_parts(p, eave, spec)?;
    append(walls, parts.walls);
    append(roof, parts.roof);
    Ok(())
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Typology {
    #[default]
    DetachedHouse,
    Townhouse,
    SmallApartment,
    MixedUse,
    Public,
    Shop,
    Workshop,
}

impl Typology {
    pub const ALL: [Self; 7] = [
        Self::DetachedHouse,
        Self::Townhouse,
        Self::SmallApartment,
        Self::MixedUse,
        Self::Public,
        Self::Shop,
        Self::Workshop,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Self::DetachedHouse => "Индивидуальный дом",
            Self::Townhouse => "Блокированный дом",
            Self::SmallApartment => "Малоэтажный многоквартирный дом",
            Self::MixedUse => "Жильё и первые этажи",
            Self::Public => "Общественное здание",
            Self::Shop => "Магазин / кафе",
            Self::Workshop => "Мастерская / хозяйственное",
        }
    }
    pub fn floors(self) -> usize {
        match self {
            Self::DetachedHouse | Self::Shop | Self::Workshop => 1,
            Self::Townhouse | Self::Public => 2,
            Self::SmallApartment | Self::MixedUse => 3,
        }
    }
    pub fn height(self) -> f32 {
        self.floors() as f32
            * match self {
                Self::Public | Self::Shop | Self::Workshop => 3.6,
                _ => 3.1,
            }
    }
    /// Native functional code, consistent with BuildingSpec's floor use schema.
    pub fn kind(self) -> u8 {
        match self {
            Self::MixedUse => 3,
            Self::Public => 4,
            Self::Shop => 1,
            Self::Workshop => 5,
            _ => 0,
        }
    }
    pub fn roof(self) -> RoofSpec {
        let (form, rise, material) = match self {
            Self::DetachedHouse => (RoofForm::Gable, 2.5, RoofMaterial::Tile),
            Self::Townhouse => (RoofForm::Gable, 2.1, RoofMaterial::Slate),
            Self::SmallApartment => (RoofForm::Hip, 2.1, RoofMaterial::Metal),
            Self::MixedUse => (RoofForm::Flat, 2.4, RoofMaterial::Default),
            Self::Public => (RoofForm::Hip, 2.8, RoofMaterial::Tile),
            Self::Shop => (RoofForm::Flat, 2.4, RoofMaterial::Metal),
            Self::Workshop => (RoofForm::Shed, 1.2, RoofMaterial::Metal),
        };
        RoofSpec {
            form,
            rise,
            material,
        }
    }
    /// Apply appearance/use defaults explicitly (creation or user-selected reset).
    /// The caller sets native count/eave height to match floors()/height() or an
    /// edited count and footprint; use codes are resized accordingly.
    pub fn apply(self, spec: &mut BuildingSpec) {
        spec.typology = Some(self);
        spec.floors = vec![self.kind(); self.floors()];
        if self == Self::MixedUse {
            spec.floors.fill(0);
            spec.floors[0] = 1;
        }
        spec.roof = self.roof();
        spec.green_roof = false;
        spec.rooftop_plant = false;
        spec.parapet = if self.roof().is_pitched() { 0.0 } else { 0.25 };
        spec.proposal = Some(true);
        spec.architecture = Default::default();
        spec.composition = Default::default();
        spec.operations.clear();
        spec.system = None;
        spec.facade_floors.clear();
        spec.finishes.clear();
        spec.custom_color = false;
        let (style, glazing, balconies) = match self {
            Self::DetachedHouse => (1, 0.30, false),
            Self::Townhouse => (0, 0.34, false),
            Self::SmallApartment => (1, 0.41, true),
            Self::MixedUse => (2, 0.52, true),
            Self::Public => (0, 0.50, false),
            Self::Shop => (3, 0.72, false),
            Self::Workshop => (4, 0.25, false),
        };
        spec.style = style;
        spec.glazing = glazing;
        spec.balconies = balconies;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn rectangle_at(transform: impl Fn(Vec2) -> Vec2) -> Polygon<f64> {
        poly(&[
            transform(Vec2::new(0.0, 0.0)),
            transform(Vec2::new(12.0, 0.0)),
            transform(Vec2::new(12.0, 8.0)),
            transform(Vec2::new(0.0, 8.0)),
        ])
    }
    fn projected_area(mesh: &RoofMesh) -> f32 {
        mesh.roof
            .iter()
            .map(|t| ((t[1] - t[0]).cross(t[2] - t[0])).y * 0.5)
            .sum()
    }
    fn highest(mesh: &RoofMesh) -> f32 {
        mesh.roof
            .iter()
            .flatten()
            .map(|p| p.y)
            .fold(f32::NEG_INFINITY, f32::max)
    }
    #[test]
    fn gable_and_hip_rotated_rectangle_are_closed_and_upward() {
        let p = rectangle_at(|q| Mat2::from_angle(0.63) * q + Vec2::new(2000.0, -3000.0));
        for (form, n, walls) in [(RoofForm::Gable, 4, 2), (RoofForm::Hip, 6, 0)] {
            let spec = RoofSpec {
                form,
                rise: 2.0,
                ..Default::default()
            };
            let mesh = mesh_parts(&p, 6.0, &spec).unwrap();
            assert_eq!(mesh.roof.len(), n);
            assert_eq!(mesh.walls.len(), walls);
            assert!((projected_area(&mesh) - p.unsigned_area() as f32).abs() < 0.01);
            assert!((highest(&mesh) - 8.0).abs() < 1e-5);
            assert!(mesh
                .roof
                .iter()
                .all(|t| (t[1] - t[0]).cross(t[2] - t[0]).y > 0.0));
            let mut wall = BoxBatch::default();
            let mut roof = BoxBatch::default();
            build_roof(&p, 6.0, &spec, &mut wall, &mut roof).unwrap();
            assert_eq!(roof.indices.len(), n * 3);
            assert_eq!(wall.indices.len(), walls * 3);
            assert!(roof
                .normals
                .iter()
                .all(|&n| (Vec3::from_array(n).length() - 1.0).abs() < 0.0001));
        }
    }
    #[test]
    fn hip_square_has_no_degenerate_ridge() {
        let p = rect(Vec2::ZERO, Vec2::splat(8.0));
        let spec = RoofSpec {
            form: RoofForm::Hip,
            ..Default::default()
        };
        let m = mesh_parts(&p, 3.0, &spec).unwrap();
        assert_eq!(m.roof.len(), 4);
        assert!(m.walls.is_empty());
        assert!((projected_area(&m) - 64.0).abs() < 0.001);
    }
    #[test]
    fn shed_respects_concavity_and_holes_and_gable_rejects_them() {
        let outer = poly(&[
            Vec2::ZERO,
            Vec2::new(12.0, 0.0),
            Vec2::new(12.0, 5.0),
            Vec2::new(7.0, 5.0),
            Vec2::new(7.0, 12.0),
            Vec2::new(0.0, 12.0),
        ]);
        let courtyard = rect(Vec2::new(1.0, 1.0), Vec2::new(3.0, 4.0));
        let p = Polygon::new(outer.exterior().clone(), vec![courtyard.exterior().clone()]);
        let shed = RoofSpec {
            form: RoofForm::Shed,
            rise: 1.8,
            ..Default::default()
        };
        let m = mesh_parts(&p, 3.0, &shed).unwrap();
        assert!((projected_area(&m) - p.unsigned_area() as f32).abs() < 0.001);
        assert!((highest(&m) - 4.8).abs() < 0.001);
        assert!(!m.walls.is_empty());
        for form in [RoofForm::Gable, RoofForm::Hip] {
            let spec = RoofSpec { form, ..shed };
            assert!(matches!(
                mesh_parts(&p, 3.0, &spec),
                Err(RoofError::RectangleRequired)
            ));
            let mut walls = BoxBatch::default();
            let mut roof = BoxBatch::default();
            walls.add(Vec3::ZERO, Vec3::ONE);
            let before = walls.positions.len();
            assert!(build_roof(&p, 3.0, &spec, &mut walls, &mut roof).is_err());
            assert_eq!(walls.positions.len(), before);
            assert!(roof.positions.is_empty());
        }
    }
    #[test]
    fn rectangular_collinear_edges_and_reverse_winding_keep_geometry() {
        let p = poly(&[
            Vec2::new(0.0, 0.0),
            Vec2::new(0.0, 8.0),
            Vec2::new(7.0, 8.0),
            Vec2::new(12.0, 8.0),
            Vec2::new(12.0, 0.0),
        ]);
        let spec = RoofSpec {
            form: RoofForm::Gable,
            ..Default::default()
        };
        let m = mesh_parts(&p, 4.0, &spec).unwrap();
        assert_eq!(m.roof.len(), 4);
        assert_eq!(m.walls.len(), 2);
        assert!((projected_area(&m) - 96.0).abs() < 0.001);
        let trapezoid = poly(&[
            Vec2::ZERO,
            Vec2::new(12.0, 0.0),
            Vec2::new(11.0, 8.0),
            Vec2::new(0.0, 8.0),
        ]);
        assert_eq!(
            spec.shape_support(&trapezoid),
            Err(RoofError::RectangleRequired)
        );
    }

    #[test]
    fn courtyard_touching_or_outside_shell_is_not_silently_filled() {
        let shell = rect(Vec2::ZERO, Vec2::splat(10.0));
        let spec = RoofSpec {
            form: RoofForm::Shed,
            ..Default::default()
        };
        for hole in [
            rect(Vec2::new(0.0, 3.0), Vec2::new(2.0, 5.0)),
            rect(Vec2::new(9.0, 9.0), Vec2::new(11.0, 11.0)),
        ] {
            let p = Polygon::new(shell.exterior().clone(), vec![hole.exterior().clone()]);
            assert_eq!(spec.shape_support(&p), Err(RoofError::Footprint));
        }
    }

    #[test]
    fn invalid_bowtie_and_parameters_rejected() {
        let p = poly(&[
            Vec2::ZERO,
            Vec2::splat(8.0),
            Vec2::new(0.0, 8.0),
            Vec2::new(8.0, 0.0),
        ]);
        let spec = RoofSpec {
            form: RoofForm::Shed,
            ..Default::default()
        };
        assert_eq!(spec.shape_support(&p), Err(RoofError::Footprint));
        assert!(!RoofSpec {
            rise: f32::NAN,
            ..spec
        }
        .valid());
        assert!(!RoofSpec { rise: 0.0, ..spec }.valid());
    }
    #[test]
    fn legacy_defaults_and_typology_native_fields_round_trip() {
        let old: RoofSpec = serde_json::from_str("{}").unwrap();
        assert!(old.is_default());
        assert_eq!(old.effective_rise(&rect(Vec2::ZERO, Vec2::ONE)), 0.0);
        for ty in Typology::ALL {
            let mut b = BuildingSpec::new(1, 0);
            ty.apply(&mut b);
            assert_eq!(b.floors.len(), ty.floors());
            assert!(b.roof.valid());
            assert!(b.architecture.valid());
            let saved = serde_json::to_value(&b).unwrap();
            let restored: BuildingSpec = serde_json::from_value(saved).unwrap();
            assert_eq!(restored.roof, b.roof);
            assert_eq!(restored.typology, Some(ty));
            assert_eq!(restored.floors, b.floors);
        }
    }
}
