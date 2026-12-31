use super::*;
use crate::{new_id, Direction, ObjectSource, Planning, Profile, RoadClass, Street, StreetEditor};

// Stable across layer reordering and independent of mutable street vertices.
// FNV-1a on local millimetres, including path boundaries.
pub(super) fn geometry_key(parts: &[Part]) -> u64 {
    let mut h = 14695981039346656037u64;
    let mut feed = |v: u32| {
        h = (h ^ v as u64).wrapping_mul(1099511628211);
    };
    for part in parts {
        feed(part.tri.is_empty() as u32);
        for path in &part.paths {
            feed(path.len() as u32);
            for p in path {
                for x in p.to_array() {
                    feed((x * 1000.).round() as i32 as u32)
                }
            }
        }
    }
    h
}
impl Area {
    fn rect(&self) -> Rect {
        Rect::from_center_size(
            egui::pos2(self.center.x, self.center.y),
            vec2(self.side, self.side),
        )
    }
    fn hits(r: Rect, obj: &Object) -> bool {
        let pos = |v: Vec2| egui::pos2(v.x, v.y);
        if !r.intersects(Rect::from_two_pos(pos(obj.min), pos(obj.max))) {
            return false;
        }
        if !obj.parts[0].tri.is_empty() {
            return r.contains(pos((obj.min + obj.max) * 0.5));
        }
        obj.parts.iter().flat_map(|p| &p.paths).any(|line| {
            line.windows(2)
                .any(|w| clipped(pos(w[0]), pos(w[1]), r).is_some())
        })
    }
}
impl Object {
    fn source(&self,height_basis:String)->ObjectSource{ObjectSource{provider:"Связанный атлас".into(),reference:format!("geometry-key:{}",self.key),attributes:self.attrs.clone(),height_basis}}
    fn street(&self, mut points: Vec<Vec2>) -> Option<Street> {
        points.dedup_by(|a, b| a.distance(*b) < 0.15);
        if points.len() < 2 {
            return None;
        }
        let tag = |k: &str| self.attrs.get(k).map(String::as_str);
        let hw = tag("highway");
        let mut profile = Profile {
            road_class: RoadClass::from_highway(hw),
            direction: Direction::from_osm(
                tag("oneway"),
                tag("junction") == Some("roundabout") || hw == Some("motorway"),
            ),
            lanes: tag("lanes")
                .and_then(|v| v.parse::<u32>().ok())
                .unwrap_or(2)
                .clamp(1, 8),
            speed_limit_kph: tag("maxspeed")
                .and_then(crate::parse_speed_limit)
                .filter(|x| (1..=200).contains(x)),
            ..default()
        };
        use crate::object_source::{transport_way,TransportWay};
        if hw.is_some()||tag("railway").is_some()||tag("public_transport").is_some(){
            match transport_way(hw,tag("railway"),tag("public_transport")){
                TransportWay::Object=>return None,
                TransportWay::Path(cycle)=>profile=crate::object_source::nonmotor_profile(cycle,tag("width").and_then(|v|v.parse().ok()).unwrap_or(2.)),
                TransportWay::Track(rail)=>profile=Profile{rail,lanes:0,sidewalk:0.,lamps:false,..Default::default()},
                TransportWay::Road=>{},
            }
        }
        let layer = tag("layer")
            .and_then(|s| s.parse().ok())
            .unwrap_or_else(|| {
                if tag("bridge").is_some_and(|s| s != "no") {
                    1
                } else if tag("tunnel").is_some_and(|s| s != "no") {
                    -1
                } else {
                    0
                }
            });
        Some(Street {source:Some(self.source(String::new())),
            id: new_id(),
            points,
            profile,
            layer,
            name: if self.name.is_empty() {
                hw.unwrap_or("Существующая улица").into()
            } else {
                self.name.clone()
            },
        })
    }
    fn height(&self) -> (f32,String) {
        let number = |key: &str| {
            self.attrs
                .get(key)?
                .trim()
                .trim_end_matches('m')
                .trim()
                .parse::<f32>()
                .ok()
                .filter(|v| v.is_finite() && *v > 0.)
        };
        let (height,basis)=if let Some(h)=number("height"){(h,"height в атрибуте источника")}else if let Some(n)=number("building:levels"){(n*3.2,"building:levels × модельные 3.2 м")}else{(3.2,"Схематический объём; фактическая высота и этажность неизвестны")};
        (height.clamp(2.,300.),basis.into())
    }
    fn transfer(
        &self,
        k: usize,
        link: &mut Link,
        streets: &mut StreetEditor,
        plan: &mut Planning,
    ) -> bool {
        if link.sources.contains_key(&self.key)
            || self.parts.is_empty()
            || self.parts.iter().any(|p| p.points || p.paths.len() != 1)
        {
            return false;
        }
        let mut ids = vec![];
        if k <= 1 && self.parts.iter().all(|p| p.tri.is_empty()) {
            let Some(roads) = self
                .parts
                .iter()
                .map(|p| self.street(p.paths[0].clone()))
                .collect::<Option<Vec<_>>>()
            else {
                return false;
            };
            ids.extend(roads.iter().map(|s| s.id));
            streets.streets.extend(roads);
            streets.dirty = true;
        } else if k == 3 && self.parts.iter().all(|p| !p.tri.is_empty()) {
            let mut footprints = vec![];
            for part in &self.parts {
                let mut line = part.paths[0].clone();
                if line.first() == line.last() {
                    line.pop();
                }
                if line.len() > 2048 || !crate::planning::valid(&line) {
                    return false;
                }
                footprints.push(line);
            }
            let (height,basis)=self.height();
            for line in footprints {
                if let Some(id)=plan.import_native_building(line,height,Some(self.source(basis.clone()))){ids.push(id);}
            }
            if ids.is_empty(){return false;}
        } else {
            return false;
        }
        plan.dirty = true;
        link.sources.insert(self.key, ids);
        true
    }
}
impl Link {
    pub fn existing_ids(&self) -> HashSet<u64> {
        self.sources.values().flatten().copied().collect()
    }
}
impl Map {
    fn totals(&self, c: &Catalog, link: &Link, streets: &StreetEditor) -> [f64; 2] {
        let mut seen = HashSet::new();
        let mut lengths = [0., 0.];
        for f in &self.objects {
            if kind(&c.layers[f.layer].name) <= 1
                && !link.sources.contains_key(&f.key)
                && seen.insert(f.key)
            {
                lengths[0] += f.length
            }
        }
        let existing = link.existing_ids();
        for s in &streets.streets {
            if s.profile.rail == 0 {
                lengths[usize::from(!existing.contains(&s.id))] += s
                    .points
                    .windows(2)
                    .map(|w| w[0].distance(w[1]) as f64)
                    .sum::<f64>();
            }
        }
        lengths
    }
}
impl Browser {
    pub fn draw_sites(
        &self,
        p: &egui::Painter,
        link: &Link,
        o: &Orbit,
        project: impl Fn(Vec2) -> Pos2,
    ) {
        let preview = Area {
            name: "Новый участок".into(),
            center: o.target.xz(),
            side: self.side,
        };
        for a in link.areas.iter().chain(self.preview.then_some(&preview)) {
            let d = Vec2::splat(a.side / 2.);
            let r = Rect::from_two_pos(project(a.center - d), project(a.center + d));
            let ink = Ink::from_rgb(105, 105, 255);
            p.rect_stroke(r, 0., Stroke::new(1.5_f32, ink));
            p.text(
                r.left_top(),
                egui::Align2::LEFT_BOTTOM,
                &a.name,
                egui::FontId::proportional(12.),
                ink,
            );
        }
    }
    pub fn sites(
        &mut self,
        ui: &mut egui::Ui,
        state: &mut crate::ImportState,
        o: &Orbit,
        streets: &mut StreetEditor,
        plan: &mut Planning,
    ) -> bool {
        let Some(c) = &self.catalog else { return false };
        if state.origin != Some(c.origin) {
            return false;
        }
        if self.stream.loading() {
            ui.small("Индексация векторных слоёв…");
            return false;
        }
        let link = &mut state.link;
        let mut open = false;
        ui.separator();
        let mut batch = None;
        if let Some(rect) = self.viewport {
            ui.strong("Перенос текущего вида");
            ui.horizontal(|ui| {
                if ui
                    .small_button("Улицы")
                    .on_hover_text("Целые оси в пределах вида")
                    .clicked()
                {
                    batch = Some((rect, true));
                }
                if ui
                    .small_button("Здания")
                    .on_hover_text("Здания с центром в кадре")
                    .clicked()
                {
                    batch = Some((rect, false));
                }
            });
        }
        ui.separator();
        ui.strong("Проектные участки");
        ui.toggle_value(&mut self.preview, "+ Рамка в центре карты");
        if self.preview {
            if self.side == 0. {
                self.side = 500.
            }
            ui.add(egui::TextEdit::singleline(&mut self.draft_area).hint_text("Название участка"));
            ui.add(egui::Slider::new(&mut self.side, 100.0..=5000.).suffix(" м"));
            let name = self.draft_area.trim();
            if ui
                .add_enabled(
                    !name.is_empty() && !link.areas.iter().any(|a| a.name == name),
                    egui::Button::new("Сохранить участок"),
                )
                .clicked()
            {
                link.areas.push(Area {
                    name: name.into(),
                    center: o.target.xz(),
                    side: self.side,
                });
                self.draft_area.clear();
                self.preview = false;
            }
        }
        let mut remove = None;

        for (i, a) in link.areas.iter().enumerate() {
            ui.horizontal_wrapped(|ui| {
                if ui.button(&a.name).on_hover_text("Открыть участок").clicked() {
                    self.jump = Some((a.center, a.side * 1.6));
                    open = true;
                }
                if ui
                    .small_button("×")
                    .on_hover_text("Убрать только рамку")
                    .clicked()
                {
                    remove = Some(i)
                }
            });
            ui.horizontal(|ui| {
                if ui
                    .small_button("Улицы")
                    .on_hover_text("Перенести видимые оси целиком")
                    .clicked()
                {
                    batch = Some((a.rect(), true))
                }
                if ui
                    .small_button("Здания")
                    .on_hover_text("Перенести здания по центру")
                    .clicked()
                {
                    batch = Some((a.rect(), false))
                }
            });
        }
        let mut ids = vec![];
        if let Some((rect, roads)) = batch {
            let filter = link.map.filter.trim().to_lowercase();
            for style in link.styles.iter().filter(|s| s.visible && s.opacity > 0) {
                let k = kind(&c.layers[style.id].name);
                if (roads && k > 1) || (!roads && k != 3) {
                    continue;
                }
                for &id in self.vectors.candidates(style.id, rect).iter() {
                    let f = &self.vectors.objects[id];
                    // Building transfers use the envelope centre. Only read their
                    // geometry for the actual batch of up to 500 objects.
                    if !link.sources.contains_key(&f.key)
                        && f.index.contains(&filter)
                        && if roads {
                            self.vectors
                                .resolve(id)
                                .is_some_and(|obj| Area::hits(rect, &obj))
                        } else {
                            let p = (f.min + f.max) * 0.5;
                            rect.contains(egui::pos2(p.x, p.y))
                        }
                    {
                        ids.push(id)
                    }
                }
            }
            ids.sort_unstable();
            self.transfer_note = "Нет новых подходящих объектов".into();
        }
        if let Some(i) = remove {
            link.areas.remove(i);
        }
        if let Some(id) = self.vectors.selected {
            let f = &self.vectors.objects[id];
            if matches!(kind(&c.layers[f.layer].name), 0 | 1 | 3)
                && ui
                    .add_enabled(
                        !link.sources.contains_key(&f.key),
                        egui::Button::new("Перенести выбор"),
                    )
                    .clicked()
            {
                ids.push(id)
            }
        }
        if !ids.is_empty() {
            let mut n = 0;
            for &id in &ids {
                if n == 500 {
                    break;
                }
                let Some(f) = self.vectors.resolve(id) else {
                    continue;
                };
                if f.transfer(kind(&c.layers[f.layer].name), link, streets, plan) {
                    n += 1;
                }
            }
            self.transfer_note = format!("Перенесено {n} из {}", ids.len());
        }
        if !self.transfer_note.is_empty() {
            ui.small(&self.transfer_note);
        }
        ui.collapsing("Улицы района", |ui| {
            let [e, p] = self.vectors.totals(c, link, streets);
            ui.label(format!(
                "Существующие {:.2} км\nПроектные {:.2} км\nВсего {:.2} км",
                e / 1000.,
                p / 1000.,
                (e + p) / 1000.
            ));
            ui.small("Векторы и проект");
        });
        open
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn shared_axis_after_edit_save_and_delete() {
        let c:Catalog=serde_json::from_value(json!({"version":1,"origin":[0,0],"size":2000,"layers":[{"name":"Главные дороги","bounds":[0,0,1,1],"count":1,"raster":false,"tiles":[]}],"places":[]})).unwrap();
        let f=Object::read(&json!({"properties":{"name":"A","lanes":"3","oneway":"yes"},"geometry":{"type":"LineString","coordinates":[[-0.001,0],[0.001,0]]}}),0,c.origin).unwrap();
        let mut link = Link::default();
        let mut streets = StreetEditor::default();
        let mut plan = Planning::default();
        for x in [0., 50.] {
            let a = Area {
                name: format!("Участок {x}"),
                side: 100.,
                center: Vec2::new(x, 0.),
            };
            assert!(Area::hits(a.rect(), &f));
            link.areas.push(a);
            assert_eq!(f.transfer(0, &mut link, &mut streets, &mut plan), x == 0.);
        }
        assert_eq!(streets.streets.len(), 1);
        assert_eq!(streets.streets[0].profile.lanes, 3);
        let mut map = Map::default();
        map.objects.push(Arc::new(f));
        let link: Link = serde_json::from_slice(&serde_json::to_vec(&link).unwrap()).unwrap();
        assert_eq!(link.areas.len(), 2);
        streets.streets[0].points = vec![Vec2::ZERO, Vec2::X * 300.];
        let mut new = streets.streets[0].clone();
        new.id = new_id();
        new.points[1] = Vec2::Y * 80.;
        streets.streets.push(new);
        assert_eq!(map.totals(&c, &link, &streets), [300., 80.]);
        streets.streets.remove(0);
        assert_eq!(map.totals(&c, &link, &streets), [0., 80.]);
    }
    #[test]
    fn context_uses_levels_and_preserves_existing_plan() {
        let f=Object::read(&json!({"properties":{"building:levels":"4"},"geometry":{"type":"Polygon","coordinates":[[[0,0],[0.001,0],[0.001,0.001],[0,0.001],[0,0]]]}}),0,[0.,0.]).unwrap();
        let mut link = Link::default();
        let mut streets = StreetEditor::default();
        let mut plan = Planning::default();
        assert!(f.transfer(3, &mut link, &mut streets, &mut plan));
        assert!(!f.transfer(3, &mut link, &mut streets, &mut plan));
        assert!(plan.imported_buildings.is_empty());
        assert!(plan.existing_footprints.is_empty());
        assert_eq!(link.sources[&f.key].len(),1);
        let data=serde_json::to_value(plan.snapshot()).unwrap();let b=data["pinned"].as_object().unwrap().values().next().unwrap();
        assert!((b["height"].as_f64().unwrap()-12.8).abs()<0.001);assert_eq!(b["imported"],true);assert_eq!(b["source"]["attributes"]["building:levels"],"4");
        plan.snapshot().validate().unwrap();
    }
}

#[test]
fn streamed_axis_transfer_uses_original_key() {
    let source = super::paging::tests::paged_demo();
    let mut link = Link::default();
    let mut streets = StreetEditor::default();
    let mut plan = Planning::default();
    let id = 57;
    assert!(source.objects[id].parts.is_empty());
    let road = source.resolve(id).unwrap();
    assert!(road.transfer(0, &mut link, &mut streets, &mut plan));
    assert!(link.sources.contains_key(&source.objects[id].key));
    assert!(!road.transfer(0, &mut link, &mut streets, &mut plan));
}
