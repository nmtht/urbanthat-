//! Local, read-only spatial checks. No prompt, credentials or model calls in this module.
use super::*;
use districts::Kind;
use egui::Color32 as Ink;
use std::{
    hash::{Hash, Hasher},
    sync::{mpsc, Mutex},
};
type Shape = MultiPolygon<f64>;
const EPS: f64 = 0.01;
const MAX_ROWS: usize = 300;
const DENSITY: &str = "СП 42.13330.2026 · п. 6.2.5, табл. Б.1";
const PARKING: &str = "181-ФЗ · ч. 9 ст. 15";
pub(crate) const TITLE: &str = "Пространственный анализ · снимок";
const CUSTOM: usize = 11;
const PROFILES: [(&str, f64, f64); 12] = [
    ("Без сравнения", 0., 0.),
    ("Жильё · от 9 этажей", 0.4, 1.2),
    ("Жильё · до 4 или 5–8 этажей", 0.4, 0.8),
    ("Блокированные дома", 0.3, 0.6),
    ("Индивидуальные дома", 0.2, 0.4),
    ("Многофункциональная деловая", 1., 3.),
    ("Специализированная общественная", 0.8, 2.4),
    ("Курортная зона, зона отдыха", 0.5, 1.6),
    ("Промышленная", 0.8, 2.4),
    ("Научно-производственная", 0.6, 1.),
    ("Коммунально-складская", 0.6, 1.8),
    ("Свои ограничения", 0., 0.),
];

#[derive(Default, Clone, Copy, PartialEq, Debug)]
enum Scope {
    #[default]
    All,
    Project,
    District(usize),
    Zone(usize),
}
impl Scope {
    fn preferred(p: &Planning, territory: bool) -> Self {
        let d = p
            .district_ui
            .selected
            .filter(|i| p.districts.get(*i).is_some_and(|x| x.kind.area()))
            .map(Self::District);
        let z = match p.selected {
            Some(Pick::Zone(i)) => Some(Self::Zone(i)),
            Some(Pick::Boundary) => Some(Self::Project),
            _ => None,
        };
        let picked = if territory { d.or(z) } else { z.or(d) };
        if let Some(choice) = picked {
            return choice;
        }
        if !p.boundary.is_empty() {
            return Self::Project;
        }
        let mut places = p
            .districts
            .iter()
            .enumerate()
            .filter(|(_, x)| x.kind == Kind::Settlement);
        match (places.next(), places.next()) {
            (Some((i, _)), None) => Self::District(i),
            _ => Self::All,
        }
    }
    fn resolve(self, p: &Planning) -> Option<(String, &[Vec2])> {
        match self {
            Self::All => Some(("Вся модель".into(), &[])),
            Self::Project => (!p.boundary.is_empty())
                .then_some(("Граница проекта".into(), p.boundary.as_slice())),
            Self::District(i) => {
                let x = p.districts.get(i)?;
                x.kind.area().then(|| {
                    (
                        format!(
                            "{} · №{} {}",
                            x.name.chars().take(38).collect::<String>(),
                            i + 1,
                            x.kind.label()
                        ),
                        x.points.as_slice(),
                    )
                })
            }
            Self::Zone(i) => {
                let z = p.zones.get(i)?;
                Some((
                    format!("Квартал №{} · {}", i + 1, z.spec.use_type.name()),
                    &z.poly,
                ))
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
struct Options {
    scope: Scope,
    profile: usize,
    public: bool,
    target: usize,
    radius: u32,
    custom: [f64; 3],
}
impl Default for Options {
    fn default() -> Self {
        Self {
            scope: Scope::All,
            profile: 0,
            public: false,
            target: 0,
            radius: 500,
            custom: [0., 0., 0.],
        }
    }
}
const TARGETS: [&str; 3] = ["Не проверять", "Остановки", "Школы"];
// Rebuild the fingerprint only after the editor has regenerated the model.
// Changing the camera or the choice of visible layers does not change it.
pub(super) fn fingerprint(p: &Planning, s: &StreetEditor) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    let path = |h: &mut std::collections::hash_map::DefaultHasher, v: &[Vec2]| {
        v.len().hash(h);
        for q in v {
            q.x.to_bits().hash(h);
            q.y.to_bits().hash(h);
        }
    };
    path(&mut h, &p.boundary);
    for z in &p.zones {
        (z.spec.use_type as u8).hash(&mut h);
        path(&mut h, &z.poly);
    }
    for a in &p.audit_plates {
        a.to_bits().hash(&mut h);
    }
    for b in &p.buildings {
        b.key.hash(&mut h);
        b.count.hash(&mut h);
        b.imported.hash(&mut h);
        b.height.to_bits().hash(&mut h);
        for c in b.footprint.coords_iter() {
            c.x.to_bits().hash(&mut h);
            c.y.to_bits().hash(&mut h);
        }
    }
    for lot in &p.parking {
        path(&mut h, lot)
    }
    p.metrics.parking_lots.hash(&mut h);
    for stop in &p.stops {
        path(&mut h, &[stop.p]);
    }
    for st in &s.streets {
        st.id.hash(&mut h);
        st.layer.hash(&mut h);
        st.profile.total().to_bits().hash(&mut h);
        st.profile.lanes.hash(&mut h);
        path(&mut h, &st.points);
    }
    h.finish()
}
use geo::CoordsIter;
// Territory drawing tools edit these layers without rebuilding the 3D model.
pub(crate) fn current_stamp(p: &Planning) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    p.audit_stamp.hash(&mut h);
    for d in &p.districts {
        d.name.hash(&mut h);
        (d.kind as u8).hash(&mut h);
        d.card.get().map(|k| k.id).hash(&mut h);
        d.points.len().hash(&mut h);
        for q in &d.points {
            q.x.to_bits().hash(&mut h);
            q.y.to_bits().hash(&mut h);
        }
    }
    h.finish()
}

struct Snapshot {
    name: String,
    ring: Vec<Vec2>,
    opts: Options,
    stamp: u64,
    buildings: Vec<BuildingRecord>,
    plates: Vec<f64>,
    areas: Vec<(usize, Kind, Vec<Vec2>)>,
    roads: Vec<Vec<Vec2>>,
    lots: Vec<(Vec<Vec2>, Option<[usize; 2]>)>,
    points: Vec<Vec2>,
}
impl Snapshot {
    fn capture(p: &Planning, s: &StreetEditor, opts: Options) -> Result<Self, &'static str> {
        if p.dirty || s.dirty || p.last_revision != s.revision {
            return Err("Идёт пересчёт модели. Повторите после обновления.");
        }
        let (name, ring) = opts
            .scope
            .resolve(p)
            .ok_or("Выберите существующий контур.")?;
        if opts.scope != Scope::All && !valid(ring) {
            return Err("Проверьте границу. Нужен замкнутый контур без самопересечений.");
        }
        if opts.profile == CUSTOM && opts.custom.iter().all(|v| *v <= 0.) {
            return Err("Укажите хотя бы один положительный предел.");
        }
        if opts.profile > 0 && opts.scope == Scope::All {
            return Err("Для сравнения плотности выберите границу.");
        }
        let mut points = vec![];
        if opts.target == 1 {
            points.extend(p.stops.iter().map(|x| x.p));
        }
        let mut areas = vec![];
        for (i, d) in p.districts.iter().enumerate() {
            if matches!(
                d.kind,
                Kind::District | Kind::Park | Kind::Water | Kind::Stream | Kind::Greenway
            ) {
                areas.push((i, d.kind, d.points.clone()));
            }
            if opts.target > 0
                && d.kind == Kind::Facility
                && d.card
                    .get()
                    .is_some_and(|x| x.id == if opts.target == 1 { "stop" } else { "school" })
            {
                if let Some(pt) = d.points.first() {
                    points.push(*pt);
                }
            }
        }
        Ok(Self {
            name,
            opts,
            stamp: current_stamp(p),
            ring: ring.to_vec(),
            buildings: p.buildings.clone(),
            plates: p.audit_plates.clone(),
            areas,
            roads: s.streets.iter().map(|x| x.points.clone()).collect(),
            lots: p
                .parking
                .iter()
                .enumerate()
                .map(|(i, x)| (x.clone(), p.metrics.parking_lots.get(i).copied()))
                .collect(),
            points,
        })
    }
}
#[derive(Clone, Copy, PartialEq)]
enum Group {
    Overlap,
    Reach,
    Parking,
    Density,
}
struct Finding {
    group: Group,
    text: String,
    shape: Shape,
    link: Option<[Vec2; 2]>,
}
struct Report {
    stamp: u64,
    opts: Options,
    name: String,
    ratios: Option<(f64, f64)>,
    summary: String,
    checks: Vec<String>,
    rows: Vec<Finding>,
    counts: [usize; 4],
    boundary: Shape,
}
impl Report {
    fn push(&mut self, group: Group, text: String, shape: &Shape, link: Option<[Vec2; 2]>) {
        let n = &mut self.counts[group as usize];
        *n += 1;
        if *n <= MAX_ROWS {
            self.rows.push(Finding {
                group,
                text,
                shape: shape.clone(),
                link,
            });
        }
    }
    fn text(&self, limit: usize) -> String {
        let mut out = format!(
            "{}\n{}\n{}\nЗамечания · пересечения {}, вне радиуса {}, парковки {}, параметры {}.\n",
            self.name,
            self.summary,
            self.checks.join("\n"),
            self.counts[0],
            self.counts[1],
            self.counts[2],
            self.counts[3]
        );
        for row in self.rows.iter().take(limit) {
            out.push_str(&row.text);
            out.push('\n');
        }
        let n = self.counts.iter().sum::<usize>();
        if n > self.rows.len().min(limit) {
            out.push_str(&format!(
                "Показаны первые {} из {n}.\n",
                self.rows.len().min(limit)
            ));
        }
        out.push_str("Эскизная оценка по загруженным данным. Применимость условий и исключения проверяются отдельно. Не является заключением о соответствии.");
        out
    }
}
fn shape(p: Polygon<f64>) -> Shape {
    MultiPolygon(vec![p])
}
fn clip_to(p: Polygon<f64>, mask: Option<&Polygon<f64>>) -> Shape {
    match mask {
        None => shape(p),
        Some(m) if m.intersects(&p) => m.intersection(&p),
        _ => MultiPolygon(vec![]),
    }
}
// Union in a balanced tree so adjacent / nested objects are counted once.
fn union(mut v: Vec<Shape>) -> Shape {
    if v.is_empty() {
        return MultiPolygon(vec![]);
    }
    v.sort_by(|a, b| {
        a.bounding_rect()
            .unwrap()
            .min()
            .x
            .total_cmp(&b.bounding_rect().unwrap().min().x)
    });
    while v.len() > 1 {
        let mut iter = v.into_iter();
        v = vec![];
        while let Some(a) = iter.next() {
            v.push(if let Some(b) = iter.next() {
                a.union(&b)
            } else {
                a
            });
        }
    }
    v.pop().unwrap()
}
fn quota(n: usize) -> usize {
    n.div_ceil(10).max(1)
}
fn assess(r: &mut Report, n: usize, ground: f64, floors: f64, area: f64) {
    if r.opts.profile == 0 {
        r.checks.push("Профиль плотности не выбран.".into());
        return;
    }
    let (name, mut k, mut kp) = PROFILES[r.opts.profile];
    if r.opts.profile == CUSTOM {
        let [a, b, h] = r.opts.custom;
        k = a;
        kp = b;
        r.checks.push(format!("Пределы пользователя · КЗ {k:.3}, КПЗ {kp:.3}, высота {h:.1} м. 0 — проверка отключена. Основание нужно сверить с документом."));
    } else {
        r.checks.push(format!(
            "{DENSITY} · {name}. Предельные КЗ {k:.2}, КПЗ {kp:.2}."
        ));
    }
    if n == 0 || area <= 0. {
        r.checks.push("Нет данных для оценки плотности.".into());
        return;
    }
    for (key, value, max) in [("КЗ", ground / area, k), ("КПЗ", floors / area, kp)] {
        if max <= 0. {
            continue;
        }
        if value > max + 1e-8 {
            let border = r.boundary.clone();
            r.push(
                Group::Density,
                format!(
                    "{key} {value:.4} выше {max:.2} · превышение {:.1} м² по модели",
                    (value - max) * area
                ),
                &border,
                None,
            );
        } else {
            r.checks.push(format!(
                "{key} {value:.4} · в пределах выбранного ориентира {max:.2}."
            ));
        }
    }
    if r.opts.profile == CUSTOM {
        return;
    }
    r.checks.push("Базовые значения без повышающих исключений. Для жилья и деловых зон проверьте границы элемента планировочной структуры и обеспеченность инфраструктурой.".into());
}

fn pairs(rows: &[(usize, Shape)], label: &str, r: &mut Report) -> Result<(), &'static str> {
    let mut boxes = rows
        .iter()
        .filter_map(|(id, g)| Some((g.bounding_rect()?, id, g)))
        .collect::<Vec<_>>();
    boxes.sort_by(|a, b| a.0.min().x.total_cmp(&b.0.min().x));
    let mut budget = 2_000_000;
    for (i, (a, id, x)) in boxes.iter().enumerate() {
        for (b, other, y) in &boxes[i + 1..] {
            if b.min().x >= a.max().x {
                break;
            }
            if budget == 0 {
                return Err("Слишком много пар для проверки. Выберите меньшую территорию.");
            }
            budget -= 1;
            if a.max().y <= b.min().y || b.max().y <= a.min().y {
                continue;
            }
            let hit = x.intersection(*y);
            let area = hit.unsigned_area();
            if area > EPS {
                r.push(
                    Group::Overlap,
                    format!("{label} №{id} и №{other} · {area:.2} м²"),
                    &hit,
                    None,
                );
            }
        }
    }
    Ok(())
}
fn calculate(x: Snapshot) -> Result<Report, &'static str> {
    let mask = (!x.ring.is_empty()).then(|| poly(&x.ring));
    let m = mask.as_ref();
    let mut r = Report {
        stamp: x.stamp,
        opts: x.opts,
        name: x.name,
        ratios: None,
        summary: String::new(),
        checks: vec![],
        counts: [0; 4],
        rows: vec![],
        boundary: mask.clone().map(shape).unwrap_or(MultiPolygon(vec![])),
    };
    let (mut green, mut water, mut zones) = (vec![], vec![], vec![]);
    let (mut streams, mut corridors) = (0_f64, 0_f64);
    for (i, kind, v) in x.areas {
        if matches!(kind, Kind::Stream | Kind::Greenway) {
            let metres = v
                .windows(2)
                .map(|w| clipped_length(w[0], w[1], m) as f64)
                .sum::<f64>();
            if kind == Kind::Stream {
                streams += metres;
            } else {
                corridors += metres;
            }
            continue;
        }
        let part = clip_to(poly(&v), m);
        if part.unsigned_area() <= EPS {
            continue;
        }
        match kind {
            Kind::Park => green.push(part),
            Kind::Water => water.push(part),
            Kind::District => zones.push((i + 1, part)),
            _ => {}
        }
    }
    pairs(&zones, "Функциональные зоны", &mut r)?;
    let zones_n = zones.len();
    let zoned = union(zones.into_iter().map(|(_, g)| g).collect()).unsigned_area();
    let green = union(green);
    let water = union(water);
    let mut footprints = vec![];
    let mut floors = 0.;
    let mut partial = 0;
    let mut imported = 0;
    let mut peak = 0_f32;
    let mut furthest = 0_f32;
    let tree = rstar::RTree::bulk_load(x.points.iter().map(|p| p.to_array()).collect::<Vec<_>>());
    for (i, b) in x.buildings.iter().enumerate() {
        let total = b.footprint.unsigned_area();
        let g = clip_to(b.footprint.clone(), m);
        let a = g.unsigned_area();
        if a <= EPS || total <= EPS {
            continue;
        }
        if b.imported {
            imported += 1;
        }
        if total - a > EPS {
            partial += 1;
        }
        peak = peak.max(b.height);
        let h = x.opts.custom[2];
        if x.opts.profile == CUSTOM && h > 0. && b.height as f64 > h + 1e-5 {
            r.push(
                Group::Density,
                format!(
                    "Здание №{} · высота {:.1} м, предел пользователя {h:.1} м",
                    i + 1,
                    b.height
                ),
                &g,
                None,
            );
        }
        floors += x.plates.get(i).copied().unwrap_or(total * b.count as f64) * (a / total).min(1.);
        if !water.0.is_empty() && water.intersects(&g) {
            let hit = water.intersection(&g);
            let area = hit.unsigned_area();
            if area > EPS {
                r.push(
                    Group::Overlap,
                    format!("Здание №{} и водоём · {area:.2} м²", i + 1),
                    &hit,
                    None,
                );
            }
        }
        if x.opts.target > 0 {
            let rect = g.bounding_rect().unwrap();
            let from = Vec2::new(rect.center().x as f32, rect.center().y as f32);
            if let Some(q) = tree.nearest_neighbor(&from.to_array()) {
                let to = Vec2::from_array(*q);
                let dist = from.distance(to);
                furthest = furthest.max(dist);
                if dist > x.opts.radius as f32 {
                    r.push(
                        Group::Reach,
                        format!("Здание №{} · {:.1} м по прямой", i + 1, dist),
                        &g,
                        Some([from, to]),
                    );
                }
            }
        }
        footprints.push((i + 1, g));
    }
    pairs(&footprints, "Здания", &mut r)?;
    let n = footprints.len();
    let ground = union(footprints.into_iter().map(|(_, g)| g).collect()).unsigned_area();
    let km = x
        .roads
        .iter()
        .flat_map(|v| v.windows(2))
        .map(|w| clipped_length(w[0], w[1], m) as f64)
        .sum::<f64>()
        .abs()
        / 1000.;
    let total = m.map_or(0., Area::unsigned_area);
    if total > 0. {
        r.summary = format!(
            "Территория {:.2} га · функциональных зон {zones_n} · покрытие зонами {:.1} %\n",
            total / 10000.,
            100. * zoned / total
        );
        r.summary.push_str(&format!(
            "Плотность осей улиц и путей {:.2} км/км²",
            km * 1e6 / total
        ));
        if n > 0 {
            r.ratios = Some((ground / total, floors / total));
            r.summary.push_str(&format!(
                " · КЗ {:.4} · КПЗ ≈ {:.4}",
                ground / total,
                floors / total
            ));
        }
        r.summary.push('\n');
    } else {
        r.summary=format!("Функциональных зон {zones_n} · площадь зон {:.2} га. Для коэффициентов задайте границу.\n",zoned/10000.);
    }
    if n == 0 {
        r.summary.push_str("Нет зданий в расчётной области.\n");
    } else {
        r.summary.push_str(&format!("Зданий {n} · импорт {imported} · пятна {:.0} м² · поэтажная площадь ≈ {:.0} м² · макс. высота {:.1} м\n",ground,floors,peak));
    }
    let hectares = |g: &Shape| {
        if g.0.is_empty() {
            "нет полигонов".to_owned()
        } else if g.unsigned_area() < 100. {
            format!("{:.1} м²", g.unsigned_area())
        } else {
            format!("{:.2} га", g.unsigned_area() / 10000.)
        }
    };
    r.summary.push_str(&format!("Улицы и пути {km:.2} км · озеленение {} · водоёмы {}\nВодотоки {:.2} км · зелёные коридоры {:.2} км",hectares(&green),hectares(&water),streams/1000.,corridors/1000.));
    r.checks.push(
        "Площади объединены внутри слоя. Оси суммируются. Нули могут означать отсутствие данных."
            .to_owned(),
    );
    if partial > 0 {
        r.checks.push(format!(
            "Зданий на границе — {partial}. Площадь их этажей оценена по доле пятна."
        ));
    }
    if imported > 0 {
        r.checks
            .push("Этажность импорта может быть расчётной.".into());
    }
    if r.counts[0] > 0 {
        r.checks.push(
            "Проверьте пересечения. Совпадающие здания могут завышать сумму площадей этажей."
                .into(),
        );
    }
    assess(&mut r, n, ground, floors, total);
    if x.opts.public {
        let (mut checked, mut missing, mut deficit, mut edge) = (0, 0, 0, 0);
        for (i, (v, data)) in x.lots.iter().enumerate() {
            let lot = poly(v);
            let part = clip_to(lot.clone(), m);
            if part.unsigned_area() <= EPS {
                continue;
            }
            if lot.unsigned_area() - part.unsigned_area() > EPS {
                edge += 1;
                continue;
            }
            let Some([all, accessible]) = *data else {
                missing += 1;
                continue;
            };
            if all == 0 || accessible > all {
                missing += 1;
                continue;
            }
            checked += 1;
            let need = quota(all);
            if accessible < need {
                deficit += need - accessible;
                r.push(
                    Group::Parking,
                    format!(
                        "Парковка №{} · всего {all}, для инвалидов {accessible}, требуется {need}",
                        i + 1
                    ),
                    &part,
                    None,
                );
            }
        }
        r.checks.push(format!("{PARKING} · все площадки приняты за общедоступные. Минимум 10 %, хотя бы одно на каждой. Проверено {checked}, дефицит {deficit} мест. Нет данных {missing}, исключено на границе {edge}. Бесплатность и устройство мест не проверены."));
    } else {
        r.checks
            .push("Парковки общего пользования не выбраны для проверки.".into());
    }
    if x.opts.target > 0 {
        let msg = if tree.size() == 0 || n == 0 {
            "Недостаточно данных о зданиях или точках.".to_string()
        } else {
            format!(
                "Вне радиуса {} из {n}, максимум {furthest:.1} м.",
                r.counts[1]
            )
        };
        r.checks.push(format!("{} · проектный радиус {} м, включая точки за границей. {msg} От центра габаритов пятна по прямой. Путь по сети и нормативная доступность не оценивались.",TARGETS[x.opts.target],x.opts.radius));
    }
    r.rows.sort_by_key(|row| match row.group {
        Group::Density => 0,
        Group::Parking => 1,
        Group::Overlap => 2,
        Group::Reach => 3,
    });
    Ok(r)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn rect(x: f32, y: f32, w: f32, h: f32) -> Vec<Vec2> {
        vec![
            Vec2::new(x, y),
            Vec2::new(x + w, y),
            Vec2::new(x + w, y + h),
            Vec2::new(x, y + h),
        ]
    }
    fn house(x: f32) -> BuildingRecord {
        BuildingRecord {
            key: x as u64,
            owner: None,
            footprint: poly(&rect(x, 0., 10., 10.)),
            height: 12.,
            floor: 3.,
            count: 4,
            kind: 0,
            imported: false,
        }
    }
    fn sample() -> Snapshot {
        Snapshot {
            name: "Тест".into(),
            ring: rect(0., 0., 20., 20.),
            opts: Options {
                scope: Scope::Project,
                ..Default::default()
            },
            stamp: 3,
            buildings: vec![],
            plates: vec![],
            areas: vec![],
            roads: vec![],
            lots: vec![],
            points: vec![],
        }
    }
    #[test]
    fn clip_union_touch_and_crossing() {
        let mut x = sample();
        x.buildings = vec![house(0.), house(5.), house(15.), house(30.)];
        x.plates = vec![300., 400., 400., 400.];
        x.areas = vec![
            (0, Kind::Water, rect(1., 1., 2., 2.)),
            (1, Kind::District, rect(0., 0., 18., 20.)),
            (2, Kind::District, rect(8., 0., 20., 20.)),
        ];
        x.roads = vec![vec![Vec2::new(-100., 5.), Vec2::new(120., 5.)]];
        let r = calculate(x).unwrap();
        assert_eq!(r.counts, [3, 0, 0, 0]);
        for token in [
            "КЗ 0.5000",
            "КПЗ ≈ 2.2500",
            "покрытие зонами 100.0 %",
            "0.02 км",
            "Зданий 3",
        ] {
            assert!(r.summary.contains(token), "{}", r.summary);
        }
    }
    #[test]
    fn quota_per_lot_and_only_whole_lots() {
        let mut x = sample();
        x.lots = vec![
            (rect(0., 0., 6., 6.), Some([11, 1])),
            (rect(7., 0., 6., 6.), Some([10, 2])),
            (rect(19., 0., 6., 6.), Some([10, 0])),
        ];
        assert_eq!(calculate(sample()).unwrap().counts[2], 0);
        x.opts.public = true;
        let r = calculate(x).unwrap();
        assert_eq!(r.counts, [0, 0, 1, 0]);
        assert!(r.text(4).contains("требуется 2"));
        assert_eq!([quota(1), quota(10), quota(11), quota(101)], [1, 1, 2, 11]);
    }
    #[test]
    fn profile_requires_explicit_choice_and_data() {
        let mut x = sample();
        x.opts.profile = 4;
        assert!(calculate(x)
            .unwrap()
            .text(4)
            .contains("Нет данных для оценки"));
        let mut x = sample();
        x.buildings = vec![house(0.)];
        assert_eq!(calculate(x).unwrap().counts[3], 0);
        let mut x = sample();
        x.buildings = vec![house(0.)];
        x.opts.profile = 4;
        assert_eq!(calculate(x).unwrap().counts[3], 2);
    }
    #[test]
    fn destination_outside_and_threshold() {
        for (offset, expected) in [(50., 0), (51., 1)] {
            let mut x = sample();
            x.buildings = vec![house(0.)];
            x.opts.target = 2;
            x.opts.radius = 50;
            x.points = vec![Vec2::new(5. + offset, 5.), Vec2::new(90., 90.)];
            let r = calculate(x).unwrap();
            assert_eq!(r.counts[1], expected);
        }
    }
    #[test]
    fn linear_water_is_not_an_area() {
        let mut x = sample();
        x.areas.push((
            2,
            Kind::Stream,
            vec![Vec2::new(-1., 4.), Vec2::new(21., 4.)],
        ));
        let r = calculate(x).unwrap();
        assert!(r.summary.contains("Водотоки 0.02 км"));
        assert!(r.summary.contains("водоёмы нет полигонов"));
        assert!(!r.summary.contains("-0.00"));
    }
    #[test]
    fn zero_data_and_bounded_attachment() {
        let mut x = sample();
        x.opts.target = 1;
        let mut r = calculate(x).unwrap();
        assert!(r.text(12).contains("Недостаточно данных"));
        for i in 1..=15 {
            r.push(
                Group::Overlap,
                format!("Результат {i}"),
                &MultiPolygon(vec![]),
                None,
            );
        }
        assert!(r.text(12).contains("первые 12 из 15"));
        assert!(!r.text(12).contains("Результат 13"));
        assert!(r.text(usize::MAX).contains("Результат 15"));
    }
    #[test]
    fn user_limits_do_not_imply_statutory_rules() {
        let mut x = sample();
        x.opts.profile = CUSTOM;
        x.opts.custom = [0.25, 0., 10.];
        x.buildings = vec![house(0.)];
        let r = calculate(x).unwrap();
        assert_eq!(r.counts[3], 1);
        assert!(r.text(4).contains("предел пользователя"));
        assert!(!r.text(4).contains(DENSITY));
    }
    #[test]
    fn fingerprint_and_invalid_scope() {
        let mut p = Planning::default();
        let mut s = StreetEditor::default();
        p.dirty = false;
        s.dirty = false;
        p.last_revision = s.revision;
        let before = fingerprint(&p, &s);
        p.boundary = rect(0., 0., 25., 25.);
        assert_ne!(before, fingerprint(&p, &s));
        assert_eq!(Scope::preferred(&p, true), Scope::Project);
        let old = current_stamp(&p);
        let mut panel = Panel::default();
        panel.attached = Some(old);
        assert!(!panel.stale(&p, &s));
        p.districts.push(districts::Feature::new(
            Kind::District,
            rect(1., 1., 10., 10.),
            "Зона".to_owned(),
        ));
        assert_ne!(old, current_stamp(&p));
        assert!(panel.stale(&p, &s));
        assert!(Snapshot::capture(
            &p,
            &s,
            Options {
                scope: Scope::Zone(55),
                ..Default::default()
            }
        )
        .is_err());
    }
}

#[derive(Default)]
pub(crate) struct Panel {
    pub open: bool,
    opts: Options,
    rx: Option<Mutex<mpsc::Receiver<Result<Report, &'static str>>>>,
    report: Option<Report>,
    error: Option<&'static str>,
    tab: u8,
    filter: usize,
    focus: Option<usize>,
    copied: bool,
    pub attached: Option<u64>,
    visible: bool,
}
pub(crate) fn question(text: &str) -> bool {
    let q = text.trim().to_lowercase();
    (q.starts_with("проанализируй ") || q.starts_with("проверь ") || q.starts_with("рассчитай "))
        && [
            "территор",
            "плотност",
            "норматив",
            "пересечен",
            "застройк",
            "по границе",
        ]
        .iter()
        .any(|k| q.contains(k))
}
#[test]
fn local_action_preserves_analysis_question() {
    assert!(intent("/АНАЛИЗ"));
    assert!(question(
        "Проанализируй показатели территории внутри Николаевки"
    ));
    assert!(!question("Построй улицу внутри территории"));
    assert!(!question("Что такое коэффициент застройки?"));
}
pub(crate) fn intent(text: &str) -> bool {
    let s = text.trim().to_lowercase();
    matches!(
        s.as_str(),
        "/анализ"
            | "/анализ территории"
            | "пространственный анализ"
            | "нормативный анализ"
            | "проверь нормы"
            | "проверь пересечения"
            | "проверь нормативы"
            | "проанализируй территорию"
    )
}
pub(crate) fn ready(p: &Planning, s: &StreetEditor) -> bool {
    !p.dirty && !s.dirty && p.last_revision == s.revision && !s.ui_dragging
}
impl Panel {
    pub fn stale(&self, p: &Planning, s: &StreetEditor) -> bool {
        !ready(p, s) || self.attached != Some(current_stamp(p))
    }
    pub fn launch(&mut self, p: &Planning, territory: bool) {
        if self.report.is_none() && self.rx.is_none() {
            self.opts.scope = Scope::preferred(p, territory);
            self.tab = 0;
        }
        self.open = true;
        self.error = None;
        self.copied = false;
    }
    fn start(&mut self, p: &Planning, s: &StreetEditor) {
        if self.rx.is_some() {
            return;
        }
        self.error = None;
        self.copied = false;
        self.focus = None;
        match Snapshot::capture(p, s, self.opts) {
            Err(e) => self.error = Some(e),
            Ok(input) => {
                self.report = None;
                let (tx, rx) = mpsc::channel();
                self.rx = Some(Mutex::new(rx));
                std::thread::spawn(move || {
                    let _ = tx.send(calculate(input));
                });
            }
        }
    }
    fn poll(&mut self, ctx: &egui::Context) {
        let Some(rx) = self.rx.as_ref() else { return };
        let result = rx.lock().unwrap().try_recv();
        match result {
            Err(mpsc::TryRecvError::Empty) => {
                ctx.request_repaint_after(std::time::Duration::from_millis(100));
                return;
            }
            Err(_) => self.error = Some("Расчёт прерван. Проверьте геометрию границы."),
            Ok(Err(e)) => self.error = Some(e),
            Ok(Ok(report)) => {
                self.report = Some(report);
                self.tab = 1;
                self.filter = 0;
            }
        }
        self.rx = None;
    }
    fn settings(&mut self, ui: &mut egui::Ui, p: &Planning, territory: bool) {
        ui.horizontal_wrapped(|ui| {
            ui.label("Территория");
            egui::ComboBox::from_id_salt("scope14g")
                .width(ui.available_width().clamp(115., 300.))
                .selected_text(
                    self.opts
                        .scope
                        .resolve(p)
                        .map(|x| x.0)
                        .unwrap_or_else(|| "Выберите контур".into()),
                )
                .show_ui(ui, |ui| {
                    for scope in [Scope::All, Scope::Project]
                        .into_iter()
                        .chain((0..p.districts.len()).map(Scope::District))
                        .chain((0..p.zones.len()).map(Scope::Zone))
                    {
                        if let Some((name, _)) = scope.resolve(p) {
                            ui.selectable_value(&mut self.opts.scope, scope, name);
                        }
                    }
                });
            if ui.button("По выделению").clicked() {
                self.opts.scope = Scope::preferred(p, territory);
            }
        });
        if self.opts.scope == Scope::All {
            self.opts.profile = 0;
            ui.small("Для проверки КЗ и КПЗ выберите один контур.");
        } else {
            ui.horizontal_wrapped(|ui| {
                ui.label("Профиль");
                egui::ComboBox::from_id_salt("profile14g")
                    .width(208.)
                    .selected_text(PROFILES[self.opts.profile].0)
                    .show_ui(ui, |ui| {
                        for (i, (name, _, _)) in PROFILES.iter().enumerate() {
                            ui.selectable_value(&mut self.opts.profile, i, *name);
                        }
                    });
                if self.opts.profile > 0 && self.opts.profile != CUSTOM {
                    let (_, k, kp) = PROFILES[self.opts.profile];
                    ui.label(format!("КЗ ≤ {k:.2} · КПЗ ≤ {kp:.2}"));
                }
            });
            if self.opts.profile == CUSTOM {
                ui.horizontal_wrapped(|ui| {
                    for (i, key) in ["КЗ", "КПЗ", "Высота, м"].iter().enumerate() {
                        ui.label(*key);
                        ui.add(
                            egui::DragValue::new(&mut self.opts.custom[i])
                                .range(0.0..=[1., 100., 2000.][i])
                                .speed(if i == 2 { 0.1 } else { 0.01 })
                                .max_decimals(if i == 2 { 1 } else { 3 }),
                        );
                    }
                });
                ui.small("0 отключает проверку. Пределы задаются вручную по выбранному документу.");
            } else {
                ui.small("СП 42.13330.2026 · выбирайте однородную зону. Для жилья и деловых зон нужна граница элемента планировочной структуры.");
            }
        }
        ui.checkbox(
            &mut self.opts.public,
            "Считать все парковки в контуре общедоступными · 181-ФЗ",
        );
        ui.horizontal_wrapped(|ui| {
            ui.label("По прямой");
            egui::ComboBox::from_id_salt("goal14g")
                .selected_text(TARGETS[self.opts.target])
                .show_ui(ui, |ui| {
                    for (i, label) in TARGETS.iter().enumerate() {
                        ui.selectable_value(&mut self.opts.target, i, *label);
                    }
                });
            if self.opts.target > 0 {
                ui.add(
                    egui::DragValue::new(&mut self.opts.radius)
                        .range(1..=50000)
                        .suffix(" м"),
                );
                ui.small("Проектный радиус");
            }
        });
        ui.small("Автоматически проверяются наложения зданий, функциональных зон и пересечения зданий с водоёмами.");
    }
    pub fn ui(
        &mut self,
        ui: &mut egui::Ui,
        p: &Planning,
        s: &StreetEditor,
        territory: bool,
        orbit: &mut Orbit,
        atlas: &mut Atlas,
        height: f32,
        allow: bool,
    ) -> Option<(String, String)> {
        self.poll(ui.ctx());
        let mut attach = None;
        let mut locate = None;
        self.visible = false;
        let fresh = ready(p, s);
        let same = self
            .report
            .as_ref()
            .is_some_and(|r| r.stamp == current_stamp(p) && r.opts == self.opts);
        ui.horizontal_wrapped(|ui| {
            ui.strong("Анализ территории");
            ui.selectable_value(&mut self.tab, 0, "Условия");
            if let Some(r) = &self.report {
                ui.selectable_value(&mut self.tab, 1, "Сводка");
                ui.selectable_value(
                    &mut self.tab,
                    2,
                    format!("Замечания · {}", r.counts.iter().sum::<usize>()),
                );
            }
            ui.selectable_value(&mut self.tab, 3, "Методика");
            if ui.button("К диалогу").clicked() {
                self.open = false;
            }
        });
        ui.separator();
        let before = self.opts;
        egui::ScrollArea::vertical().id_salt(("audit",self.tab,self.filter)).max_height(height).auto_shrink([false,true]).show(ui,|ui|{
            if self.tab==0{
                ui.add_enabled_ui(self.rx.is_none(),|ui|self.settings(ui,p,territory));
            }else if self.tab==3{
                ui.strong(DENSITY);
                ui.label("КЗ — доля территории под пятнами зданий. КПЗ — отношение суммарной площади надземных этажей к площади территории. Учитываются здания модели, без отдельных сооружений. Для участков уточните ПЗЗ. Исключения таблицы Б.1 и местные нормативы не применяются автоматически.");
                ui.hyperlink_to("Карточка СП в Росстандарте","https://protect.gost.ru/sp/details/f6917ab4-63d8-4ecb-9794-0b4990ba3b99");
                ui.strong(PARKING);
                ui.label("Для каждой целой площадки общего пользования отдельно считаем 10 % мест с округлением вверх, минимум одно. Проверяем число отмеченных мест, без оценки их устройства и бесплатности.");
                ui.hyperlink_to("Разъяснение прокуратуры","https://epp.genproc.gov.ru/ru/dvtp/activity/legal-education/explain/e8424942/");
                ui.label("Проверка наложений учитывает общую площадь более 0,01 м². Номера объектов соответствуют порядку в снимке. Радиус измеряется от центра габаритов обрезанного пятна до ближайшей точки модели, включая соседние территории. Учитываются и проектные объекты. Полноту исходных данных нужно проверить.");
            }else if let Some(r)=&self.report{
                ui.strong(&r.name);
                if self.tab==1{
                    ui.label(&r.summary);
                    for l in &r.checks{ui.small(l);}
                    ui.strong(format!("Наложения {} · вне радиуса {} · парковки {} · параметры {}",r.counts[0],r.counts[1],r.counts[2],r.counts[3]));
                }else{
                    ui.horizontal_wrapped(|ui|{
                        for (i,label) in ["Все","Наложения","Радиус","Парковки","Параметры"].iter().enumerate(){
                            if ui.selectable_value(&mut self.filter,i,*label).clicked(){self.focus=None;}
                        }
                    });
                    let mut found=false;
                    for (i,row) in r.rows.iter().enumerate().filter(|(_,r)|self.filter==0||self.filter==r.group as usize+1){
                        found=true;
                        ui.horizontal_wrapped(|ui|{
                            if ui.add_enabled(same&&fresh,egui::SelectableLabel::new(self.focus==Some(i),"На плане")).clicked(){locate=Some(i);}
                            ui.label(&row.text);
                        });
                    }
                    if !found{ui.small("Нет замечаний по фильтру. Проверьте наличие данных и включённые проверки в сводке.");}
                    if r.counts.iter().any(|&v|v>MAX_ROWS){ui.small(format!("Показаны первые {MAX_ROWS} замечаний каждого вида. Сузьте границу для детализации."));}
                }
            }
        });
        if before.scope != self.opts.scope {
            self.opts.profile = 0;
            self.opts.public = false;
        }
        if self.opts != before {
            self.focus = None;
            self.error = None;
            self.copied = false;
        }
        let current = fresh && same && before == self.opts;
        if let Some(i) = locate {
            self.focus = Some(i);
            let row = &self.report.as_ref().unwrap().rows[i];
            if let Some(rect) = row.shape.bounding_rect() {
                let mut lo = Vec2::new(rect.min().x as f32, rect.min().y as f32);
                let mut hi = Vec2::new(rect.max().x as f32, rect.max().y as f32);
                if let Some([_, to]) = row.link {
                    lo = lo.min(to);
                    hi = hi.max(to);
                }
                atlas.locked = Some(Scale::Plan);
                atlas.scale = Scale::Plan;
                orbit.top = true;
                orbit.distance = ((hi - lo).max_element() * 3.8).clamp(85., 60000.);
                orbit.target.x = (lo.x + hi.x) * 0.5;
                orbit.target.z = (lo.y + hi.y) * 0.5 + orbit.distance * 0.16;
            }
        }
        self.visible = current && self.tab == 2;
        if let Some(e) = self.error {
            ui.colored_label(ui.visuals().error_fg_color, e);
        }
        if self.report.is_some() && !current {
            ui.colored_label(
                ui.visuals().warn_fg_color,
                "Расчёт устарел. Обновите сводку перед использованием.",
            );
        }
        ui.separator();
        ui.horizontal_wrapped(|ui| {
            if self.rx.is_some() {
                ui.spinner();
                ui.label("Расчёт на компьютере…");
                return;
            }
            if ui
                .add_enabled(
                    fresh,
                    egui::Button::new(if self.report.is_some() {
                        "Пересчитать"
                    } else {
                        "Проверить"
                    }),
                )
                .clicked()
            {
                self.start(p, s);
            }
            if let Some(r) = &self.report {
                if ui
                    .add_enabled(
                        current,
                        egui::Button::new(if self.copied {
                            "Скопировано"
                        } else {
                            "Копировать отчёт"
                        }),
                    )
                    .clicked()
                {
                    ui.output_mut(|o| o.copied_text = r.text(usize::MAX));
                    self.copied = true;
                }
                if ui
                    .add_enabled(current && allow, egui::Button::new("Обсудить с ИИ"))
                    .on_hover_text("Приложить сводку и до 12 замечаний. Отправка вручную.")
                    .clicked()
                {
                    self.attached = Some(r.stamp);
                    attach = Some((TITLE.to_owned(), r.text(12)));
                    self.open = false;
                }
            }
            ui.small("Локально · предварительная оценка");
        });
        attach
    }
    pub fn overlay(&self, ctx: &egui::Context, orbit: &Orbit) {
        if !self.open || !self.visible {
            return;
        }
        let Some(row) = self.report.as_ref().and_then(|r| r.rows.get(self.focus?)) else {
            return;
        };
        let paint = ctx
            .layer_painter(egui::LayerId::background())
            .with_clip_rect(ctx.available_rect());
        let screen = ctx.screen_rect();
        let px = screen.height() / (orbit.distance * 0.83);
        let screen_pt =
            |v: Vec2| screen.center() + egui::vec2(v.x - orbit.target.x, v.y - orbit.target.z) * px;
        let color = Ink::from_rgb(209, 38, 92);
        for p in &row.shape.0 {
            for ring in std::iter::once(p.exterior()).chain(p.interiors()) {
                let path = ring
                    .0
                    .iter()
                    .map(|q| screen_pt(Vec2::new(q.x as f32, q.y as f32)))
                    .collect::<Vec<_>>();
                paint.add(egui::Shape::line(path, egui::Stroke::new(3_f32, color)));
            }
        }
        if let Some([a, b]) = row.link {
            paint.line_segment(
                [screen_pt(a), screen_pt(b)],
                egui::Stroke::new(2_f32, color),
            );
            paint.circle_filled(screen_pt(b), 6., color);
        }
    }
}

impl Panel {
    pub(crate) fn latest(&self, p: &Planning, s: &StreetEditor, limit: usize) -> Option<String> {
        self.report
            .as_ref()
            .filter(|r| ready(p, s) && r.stamp == current_stamp(p) && r.opts == self.opts)
            .map(|r| r.text(limit))
    }
    pub(crate) fn compute(&mut self, p: &Planning, s: &StreetEditor, territory: bool) {
        self.launch(p, territory);
        if self.opts.scope.resolve(p).is_none() {
            self.opts = Options {
                scope: Scope::preferred(p, territory),
                ..Default::default()
            };
        }
        self.start(p, s);
    }
}

impl Panel {
    fn matching(&self, p: &Planning, s: &StreetEditor, scope: &[Vec2]) -> Option<&Report> {
        self.report.as_ref().filter(|r| {
            ready(p, s)
                && r.stamp == current_stamp(p)
                && r.opts == self.opts
                && r.opts.scope.resolve(p).is_some_and(|(_, v)| v == scope)
        })
    }
    pub(crate) fn album(
        &self,
        p: &Planning,
        s: &StreetEditor,
        scope: &[Vec2],
    ) -> Option<Vec<String>> {
        let r = self.matching(p, s, scope)?;
        Some(
            r.text(12)
                .lines()
                .filter(|x| !x.trim().is_empty())
                .map(str::to_string)
                .collect(),
        )
    }
    pub(crate) fn ratios(
        &self,
        p: &Planning,
        s: &StreetEditor,
        scope: &[Vec2],
    ) -> Option<(f64, f64)> {
        self.matching(p, s, scope)?.ratios
    }
}
