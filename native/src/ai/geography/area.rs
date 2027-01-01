//! Download a bounded OSM extract. Only commit after reviewing the individual layers.
use super::{egui, fetch, fragments, rings, Feature, Planning, Value};
use crate::{
    new_id, parse_speed_limit, planning::districts::Kind, Direction, ObjectSource, Profile, RoadClass, Street,
    StreetEditor,
};
use bevy::prelude::Vec2;
use geo::{Area, BooleanOps, Intersects, LineString, Point, Polygon};
use std::{
    collections::HashSet,
    sync::{mpsc, Mutex},
    time::Duration,
};

const LABELS: [&str; 4] = ["Здания", "Дороги", "Озеленение", "Вода"];
#[derive(Default)]
struct Extract {
    buildings: Vec<(Vec<Vec2>, f32,ObjectSource)>,
    roads: Vec<Street>,
    landscape: Vec<Feature>,
    skipped: usize,
    estimated: usize,
}

fn polygon(p: &[Vec2]) -> Polygon<f64> {
    Polygon::new(
        LineString::from(
            p.iter()
                .map(|v| (v.x as f64, v.y as f64))
                .collect::<Vec<_>>(),
        ),
        vec![],
    )
}
fn layer(k: Kind) -> usize {
    if k == Kind::Park {
        2
    } else {
        3
    }
}

// Keep the original direction and intermediate junction vertices of each road.
fn clip(points: &[Vec2], mask: &Polygon<f64>) -> Vec<Vec<Vec2>> {
    let mut paths: Vec<Vec<Vec2>> = vec![];
    for pair in points.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        if a == b {
            continue;
        }
        let d = (b - a).as_dvec2();
        let mut cuts = vec![0., 1.];
        for e in mask.exterior().lines() {
            let v = bevy::math::DVec2::new(e.start.x, e.start.y) - a.as_dvec2();
            let w = bevy::math::DVec2::new(e.dx(), e.dy());
            let det = d.perp_dot(w);
            if det.abs() < 1e-10 {
                continue;
            }
            let t = v.perp_dot(w) / det;
            let u = v.perp_dot(d) / det;
            if t > 0. && t < 1. && (-1e-9..=1.000000001).contains(&u) {
                cuts.push(t);
            }
        }
        cuts.sort_by(f64::total_cmp);
        for w in cuts.windows(2) {
            let p = a.lerp(b, ((w[0] + w[1]) * 0.5) as f32);
            if !mask.intersects(&Point::new(p.x as f64, p.y as f64)) {
                continue;
            }
            let start = if w[0] == 0. {
                a
            } else {
                a.lerp(b, w[0] as f32)
            };
            let end = if w[1] == 1. {
                b
            } else {
                a.lerp(b, w[1] as f32)
            };
            if start.distance(end) < 0.001 {
                continue;
            }
            if let Some(last) = paths.last_mut().filter(|l| l.last() == Some(&start)) {
                last.push(end)
            } else {
                paths.push(vec![start, end]);
            }
        }
    }
    paths
}

fn road(t: &Value, points: Vec<Vec2>) -> Street {
    let kind = t["highway"].as_str().unwrap_or("road");
    let path = matches!(
        kind,
        "footway" | "path" | "steps" | "cycleway" | "pedestrian"
    );
    let major = matches!(kind, "primary" | "trunk" | "motorway");
    let lanes = t["lanes"]
        .as_str()
        .and_then(|v| v.parse::<u32>().ok())
        .unwrap_or(if path || kind == "service" || t["oneway"] == "yes" {
            1
        } else {
            2
        })
        .clamp(1, 8);
    let flag = |k: &str| t[k].as_str().is_some_and(|s| s != "no");
    Street {source:Some(ObjectSource{provider:"OpenStreetMap".into(),attributes:t.as_object().into_iter().flatten().map(|(k,v)|(k.clone(),v.as_str().map(str::to_owned).unwrap_or_else(||v.to_string()))).collect(),..Default::default()}),
        id: new_id(),
        points,
        name: t["name"].as_str().unwrap_or(kind).into(),
        layer: t["layer"]
            .as_str()
            .and_then(|s| s.parse::<i32>().ok())
            .unwrap_or(if flag("bridge") {
                1
            } else if flag("tunnel") {
                -1
            } else {
                0
            })
            .clamp(-10, 10),
        profile: Profile {
            section: path.then(|| crate::CrossSection {
                center: vec![crate::Band::new(
                    if kind == "cycleway" {
                        crate::BandKind::Cycle
                    } else {
                        crate::BandKind::Sidewalk
                    },
                    2.,
                )],
                ..Default::default()
            }),
            road_class: RoadClass::from_highway(Some(kind)),
            direction: Direction::from_osm(
                t["oneway"].as_str(),
                t["junction"] == "roundabout" || kind == "motorway",
            ),
            speed_limit_kph: t["maxspeed"].as_str().and_then(parse_speed_limit),
            lanes: if path { 0 } else { lanes },
            lane_width: if path {
                2.
            } else if major {
                3.5
            } else {
                3.
            },
            lamps: t["lit"] == "yes",
            sidewalk: if matches!(t["sidewalk"].as_str(), Some("both" | "yes")) {
                1.5
            } else {
                0.
            },
            ..Default::default()
        },
    }
}

fn parse(v: &Value, border: &[Vec2], o: [f64; 2]) -> Result<Extract, String> {
    let mask = polygon(border);
    let mut out = Extract::default();
    let elements = v["elements"].as_array().ok_or("Нет данных")?;
    if elements.len() > 15000 {
        return Err("Более 15 000 объектов. Уменьшите границу или выберите меньше слоёв.".into());
    }
    let local = |[lon, lat]: [f64; 2]| {
        Vec2::new(
            ((lon - o[1]) * 111320. * o[0].to_radians().cos()) as f32,
            ((o[0] - lat) * 111132.) as f32,
        )
    };
    for e in elements {
        let t = &e["tags"];
        let name = t["name"].as_str();
        let source = format!(
            "© OpenStreetMap contributors · https://www.openstreetmap.org/{}/{}",
            e["type"].as_str().unwrap_or("way"),
            e["id"].as_u64().unwrap_or(0)
        );
        if t["highway"].is_string()
            || t["waterway"].is_string() && t["waterway"] != "riverbank" && t["natural"] != "water"
        {
            let Some(line) = fragments(&e["geometry"]) else {
                out.skipped += 1;
                continue;
            };
            let points: Vec<_> = line.into_iter().map(local).collect();
            for mut path in clip(&points, &mask) {
                path.dedup_by(|a, b| a.distance(*b) < 0.15);
                if path.len() < 2 {
                    continue;
                }
                if t["highway"].is_string() {
                    out.roads.push(road(t, path));
                } else {
                    let mut f = Feature::new(Kind::Stream, path, name.unwrap_or("Водоток").into());
                    f.details = source.clone();
                    f.width = 4.;
                    if f.valid() {
                        out.landscape.push(f)
                    } else {
                        out.skipped += 1;
                    }
                }
            }
            continue;
        }
        let Some(parts) = rings(e) else {
            out.skipped += 1;
            continue;
        };
        for r in parts {
            let pts: Vec<_> = r.into_iter().map(local).collect();
            let shape = polygon(&pts);
            if !mask.intersects(&shape) {
                continue;
            }
            for p in shape.intersection(&mask).0 {
                if !p.interiors().is_empty() {
                    out.skipped += 1;
                    continue;
                }
                let mut points: Vec<_> = p
                    .exterior()
                    .0
                    .iter()
                    .map(|p| Vec2::new(p.x as f32, p.y as f32))
                    .collect();
                points.pop();
                points.dedup();
                if !crate::planning::valid(&points) {
                    out.skipped += 1;
                    continue;
                }
                if t["building"].is_string() {
                    let number = |k: &str| {
                        t[k].as_str()?
                            .trim()
                            .trim_end_matches('m')
                            .trim()
                            .parse::<f32>()
                            .ok()
                            .filter(|n| n.is_finite() && *n > 0.)
                    };
                    let height = number("height").unwrap_or_else(|| {
                        out.estimated += 1;
                        number("building:levels").map_or(
                            if matches!(t["building"].as_str(), Some("shed" | "garage" | "garages"))
                            {
                                3.
                            } else {
                                6.
                            },
                            |n| n * 3.2,
                        )
                    });
                    let source=ObjectSource{provider:"OpenStreetMap".into(),reference:e["id"].as_u64().map(|id|format!("https://www.openstreetmap.org/{}/{id}",e["type"].as_str().unwrap_or("way"))).unwrap_or_default(),attributes:t.as_object().into_iter().flatten().map(|(k,v)|(k.clone(),v.as_str().map(str::to_owned).unwrap_or_else(||v.to_string()))).collect(),height_basis:if number("height").is_some(){"OSM height"}else if number("building:levels").is_some(){"OSM building:levels × model 3.2 m"}else{"Схематический объём; фактическая высота и этажность неизвестны"}.into()};
                    out.buildings.push((points, height.clamp(2., 300.),source));
                } else {
                    let k = if t["natural"] == "water"
                        || t["waterway"] == "riverbank"
                        || matches!(t["landuse"].as_str(), Some("reservoir" | "basin"))
                    {
                        Kind::Water
                    } else {
                        Kind::Park
                    };
                    let mut f = Feature::new(
                        k,
                        points,
                        name.unwrap_or(if k == Kind::Park {
                            "Озеленение"
                        } else {
                            "Водоём"
                        })
                        .into(),
                    );
                    f.details = source.clone();
                    if f.valid() {
                        out.landscape.push(f)
                    } else {
                        out.skipped += 1;
                    }
                }
            }
        }
    }
    Ok(out)
}

fn download(border: &[Vec2], o: [f64; 2], layers: [bool; 4]) -> Result<Extract, String> {
    if border.len() > 5000 || !crate::planning::valid(border) || o[0].abs() > 85. {
        return Err("Проверьте границу и геопривязку".into());
    }
    let lo = border.iter().copied().reduce(Vec2::min).unwrap();
    let hi = border.iter().copied().reduce(Vec2::max).unwrap();
    if (hi.x - lo.x) * (hi.y - lo.y) > 100_000_000. || (hi - lo).max_element() > 20000. {
        return Err("Выберите меньшую территорию · охват до 100 км² и 20 км по стороне".into());
    }
    let lon = |x: f32| o[1] + x as f64 / (111320. * o[0].to_radians().cos());
    let lat = |y: f32| o[0] - y as f64 / 111132.;
    let bbox = format!(
        "{:.7},{:.7},{:.7},{:.7}",
        lat(hi.y),
        lon(lo.x),
        lat(lo.y),
        lon(hi.x)
    );
    let mut q = format!("[out:json][timeout:25][bbox:{bbox}];(");
    if layers[0] {
        q.push_str(r#"wr["building"]["building"!="no"];"#);
    }
    if layers[1] {
        q.push_str(r#"way["highway"]["area"!="yes"]["highway"!~"^(proposed|construction|abandoned|platform)$"];"#);
    }
    if layers[2] {
        q.push_str(r#"wr["leisure"~"^(park|garden|nature_reserve)$"];wr["natural"~"^(wood|scrub|grassland)$"];wr["landuse"~"^(forest|grass|meadow|recreation_ground)$"];"#);
    }
    if layers[3] {
        q.push_str(r#"wr["natural"="water"];wr["landuse"~"^(reservoir|basin)$"];wr["waterway"="riverbank"];way["waterway"~"^(river|stream|canal|drain|ditch)$"];"#);
    }
    q.push_str(");out geom 15001;");
    parse(&fetch(&q)?, border, o)
}

// Round to centimetres, ignore starting vertex and traversal direction for closed rings.
fn key(p: &[Vec2], closed: bool) -> Vec<(i32, i32)> {
    let mut k: Vec<_> = p
        .iter()
        .map(|v| ((v.x * 100.).round() as i32, (v.y * 100.).round() as i32))
        .collect();
    if closed {
        if let Some(i) = k
            .iter()
            .enumerate()
            .min_by_key(|(_, p)| **p)
            .map(|(i, _)| i)
        {
            k.rotate_left(i);
        }
        if k.len() > 2 && k[1] > k[k.len() - 1] {
            k[1..].reverse();
        }
    } else if k.first() > k.last() {
        k.reverse();
    }
    k
}
impl Extract {
    fn counts(&self) -> [usize; 4] {
        let mut n = [self.buildings.len(), self.roads.len(), 0, 0];
        for f in &self.landscape {
            n[layer(f.kind)] += 1;
        }
        n
    }
    fn apply(&self, plan: &mut Planning, streets: &mut StreetEditor, on: [bool; 4]) -> [usize; 4] {
        let mut n = [0; 4];
        if on[0] {
            for (p,h,source) in &self.buildings{if plan.import_native_building(p.clone(),*h,Some(source.clone())).is_some(){n[0]+=1;}}
        }
        if on[1] {
            let mut axes: HashSet<_> = streets
                .streets
                .iter()
                .map(|s| (s.layer, key(&s.points, false)))
                .collect();
            for s in &self.roads {
                if axes.insert((s.layer, key(&s.points, false))) {
                    let mut s = s.clone();
                    s.id = new_id();
                    streets.streets.push(s);
                    n[1] += 1;
                }
            }
        }
        let mut areas: HashSet<_> = plan
            .districts
            .iter()
            .map(|f| (f.kind as u8, key(&f.points, f.kind.area())))
            .collect();
        for f in &self.landscape {
            let i = layer(f.kind);
            if on[i] && areas.insert((f.kind as u8, key(&f.points, f.kind.area()))) {
                let mut f=f.clone();f.id=new_id();plan.districts.push(f);plan.district_revision=new_id();
                n[i] += 1;
            }
        }
        streets.dirty |= n[1] > 0;
        plan.dirty |= n != [0; 4];
        n
    }
}

struct Preview {
    border: Vec<Vec2>,
    origin: [f64; 2],
    requested: [bool; 4],
    rx: Option<Mutex<mpsc::Receiver<Result<Extract, String>>>>,
    data: Option<Extract>,
    status: String,
}
#[derive(Default)]
pub(super) struct Panel {
    choice: Option<usize>,
    enabled: Option<[bool; 4]>,
    preview: Option<Preview>,
}

fn summary(n: [usize; 4]) -> String {
    LABELS
        .iter()
        .zip(n)
        .map(|(l, n)| format!("{l} · {n}"))
        .collect::<Vec<_>>()
        .join("   ")
}

impl Panel {
    pub fn ui(
        &mut self,
        ui: &mut egui::Ui,
        o: [f64; 2],
        plan: &mut Planning,
        streets: &mut StreetEditor,
        allow: bool,
    ) -> Option<(String, String)> {
        let mut choices = vec![];
        if !plan.boundary.is_empty() {
            choices.push((usize::MAX, "Граница проекта".to_string(), &plan.boundary));
        }
        for (i, d) in plan.districts.iter().enumerate() {
            if matches!(d.kind, Kind::Settlement | Kind::District) {
                choices.push((i, format!("{} · №{}", d.name, i + 1), &d.points));
            }
        }
        let Some(first) = choices.first() else {
            ui.label("Сначала добавьте границу через «Границы OSM», нарисуйте функциональную зону или задайте границу проекта.");
            return None;
        };
        let idx = self
            .choice
            .get_or_insert(plan.district_ui.selected.unwrap_or(first.0));
        if !choices.iter().any(|c| c.0 == *idx) {
            *idx = first.0;
        }
        let chosen = choices.iter().find(|c| c.0 == *idx).unwrap();
        ui.horizontal_wrapped(|ui| {
            egui::ComboBox::from_id_salt("osm_clip_boundary")
                .width(245.)
                .selected_text(&chosen.1)
                .show_ui(ui, |ui| {
                    for (i, name, _) in &choices {
                        ui.selectable_value(idx, *i, name);
                    }
                });
            ui.label(format!(
                "{:.1} га",
                polygon(chosen.2).unsigned_area() / 10000.
            ));
            ui.hyperlink_to(
                "© OpenStreetMap contributors",
                "https://www.openstreetmap.org/copyright",
            );
        });
        if *idx != chosen.0 {
            self.preview = None;
            return None;
        }
        let border = chosen.2.clone();
        let name = chosen.1.clone();
        drop(choices);
        if self
            .preview
            .as_ref()
            .is_some_and(|p| p.origin != o || p.border != border)
        {
            self.preview = None;
        }
        let enabled = self.enabled.get_or_insert([true; 4]);
        let busy = self.preview.as_ref().is_some_and(|p| p.rx.is_some());
        ui.horizontal_wrapped(|ui| {
            for (l, on) in LABELS.iter().zip(enabled.iter_mut()) {
                ui.checkbox(on, *l);
            }
            if ui
                    .add_enabled(
                        !busy && enabled.contains(&true),
                        egui::Button::new("Загрузить из OSM"),
                    )
                    .clicked()
            {
                let (tx, rx) = mpsc::channel();
                let requested = *enabled;
                self.preview = Some(Preview {
                    border: border.clone(),
                    origin: o,
                    requested,
                    rx: Some(Mutex::new(rx)),
                    data: None,
                    status: String::new(),
                });
                std::thread::spawn(move || {
                    let _ = tx.send(download(&border, o, requested));
                });
            }
        });
        ui.small("В Overpass отправляется прямоугольный охват. Обрезка по контуру выполняется на компьютере.");
        let p = self.preview.as_mut()?;
        if let Some(rx) = &mut p.rx {
            match rx.get_mut().unwrap().try_recv() {
                Err(mpsc::TryRecvError::Empty) => {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label("Загрузка и обрезка геометрии…");
                    });
                    if ui.button("Отменить").clicked() {
                        self.preview = None;
                    }
                    ui.ctx().request_repaint_after(Duration::from_millis(180));
                    return None;
                }
                Ok(Ok(data)) => p.data = Some(data),
                Ok(Err(e)) => p.status = e,
                Err(_) => p.status = "Не удалось обработать геометрию".into(),
            }
            p.rx = None;
        }
        if let Some(data) = &p.data {
            let n = data.counts();
            ui.strong(summary(n));
            ui.small(format!(
                "Расчётная высота у {} зданий. Пропущено сложных или некорректных контуров · {}.",
                data.estimated, data.skipped
            ));
            if (0..4).any(|i| enabled[i] && !p.requested[i]) {
                ui.label("Загрузите добавленные слои повторно.");
                return None;
            }
            let mut attached = None;
            ui.horizontal_wrapped(|ui|{
                if ui.add_enabled((0..4).any(|i|enabled[i]&&n[i]>0),egui::Button::new("Добавить выбранные слои")).clicked(){
                    let added=data.apply(plan,streets,*enabled);
                    crate::ai::diagnostics::Trace::new("OSM · импорт").done(if added==[0;4]{"Совпадения пропущены"}else{"Слои добавлены"});
                    p.status=if added==[0;4]{"Все выбранные объекты уже в проекте".into()}else{format!("Добавлено · {}",summary(added))};
                }
                if ui.add_enabled(allow,egui::Button::new("Прикрепить сводку")).clicked(){
                    attached=Some((format!("Срез OSM · {name}"),format!("© OpenStreetMap contributors. После обрезки по границе. {}. Дороги посчитаны по отрезкам OSM. Оценочных высот {}. Пропущено {}. Незапрошенные слои не оценивать. Запрошены: {}",summary(n),data.estimated,data.skipped,LABELS.iter().enumerate().filter(|(i,_)|p.requested[*i]).map(|(_,l)|*l).collect::<Vec<_>>().join(", "))));
                }
            });
            if attached.is_some() {
                return attached;
            }
        }
        if !p.status.is_empty() {
            ui.label(&p.status);
        }
        None
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn footpaths_do_not_route_cars() {
        let s = road(&json!({"highway":"footway"}), vec![Vec2::ZERO, Vec2::X]);
        assert!(s.profile.valid());
        assert_eq!(s.profile.band_count(crate::BandKind::Travel), 0);
        assert_eq!(s.profile.band_count(crate::BandKind::Sidewalk), 1);
    }
    #[test]
    fn clipped_and_repeated() {
        let b = vec![
            Vec2::ZERO,
            Vec2::new(100., 0.),
            Vec2::splat(100.),
            Vec2::new(0., 100.),
        ];
        let mut items = vec![];
        for tags in [
            json!({"building":"yes","building:levels":"3"}),
            json!({"natural":"water"}),
            json!({"leisure":"park"}),
        ] {
            items.push(json!({"type":"way","tags":tags,"geometry":[{"lat":-0.0002,"lon":-0.0001},{"lat":-0.0002,"lon":0.0005},{"lat":-0.0005,"lon":0.0005},{"lat":-0.0005,"lon":-0.0001},{"lat":-0.0002,"lon":-0.0001}]}));
        }
        items.push(json!({"type":"way","tags":{"highway":"residential","oneway":"yes"},"geometry":[{"lat":-0.0004,"lon":0.001},{"lat":-0.0004,"lon":-0.001}]}));
        let out = parse(&json!({"elements":items}), &b, [0., 0.]).unwrap();
        assert_eq!(out.counts(), [1; 4]);
        assert!((out.buildings[0].1 - 9.6).abs() < 0.01);
        assert!(out.buildings[0].0.iter().all(|p| p.x >= -0.001));
        assert!((out.roads[0].points[0].x - 100.).abs() < 0.01);
        let mut p = Planning::default();
        let mut s = StreetEditor::default();
        assert_eq!(
            out.apply(&mut p, &mut s, [true, false, false, false]),
            [1, 0, 0, 0]
        );
        assert_eq!(out.apply(&mut p, &mut s, [true; 4]), [0, 1, 1, 1]);
        assert_eq!(out.apply(&mut p, &mut s, [true; 4]), [0; 4]);
        assert!(p.snapshot().validate().is_ok());
    }
    #[test]
    fn concave_boundary_splits_road() {
        let p = polygon(&[
            Vec2::ZERO,
            Vec2::new(10., 0.),
            Vec2::splat(10.),
            Vec2::new(5., 4.),
            Vec2::new(0., 10.),
        ]);
        let paths = clip(&[Vec2::new(-1., 8.), Vec2::new(11., 8.)], &p);
        assert_eq!(paths.len(), 2);
    }
}
