use super::flows::{self, Flow};
use super::walk::Graph;
use super::*;
use egui::Color32 as Ink;
use std::collections::{BTreeMap, BTreeSet};
#[derive(Default, Clone, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub(super) struct Survey {
    pub doors: BTreeMap<u64, Vec2>,
    pub barriers: Vec<[Vec2; 2]>,
    pub links: Vec<[Vec2; 2]>,
    pub max_grade: u8,
    flows: Vec<Flow>,
}
#[derive(Default, PartialEq, Eq, Clone, Copy)]
pub enum Tool {
    #[default]
    Start,
    End,
    Passage,
    Barrier,
    Door,
    Inspect,
}
#[derive(Default)]
pub struct Access {
    pub open: bool,
    pub stale: bool,
    graph: Graph,
    revision: Option<(u64, Option<[f64; 2]>)>,
    start: Option<Vec2>,
    end: Option<Vec2>,
    tool: Tool,
    pending: Option<Vec2>,
    times: Vec<f32>,
    prev: Vec<usize>,
    dest: Option<usize>,
    hidden: [bool; 5],
    path: String,
    info: String,
    group: usize,
}
const BANDS: [Ink; 3] = [
    Ink::from_rgb(0, 148, 118),
    Ink::from_rgb(51, 119, 215),
    Ink::from_rgb(146, 89, 187),
];
const FLOW: Ink = Ink::from_rgb(197, 34, 98);
const ROUTE: Ink = Ink::from_rgb(240, 110, 24);
impl Access {
    pub fn choose(&mut self, t: Tool) {
        self.tool = t;
        self.pending = None;
    }
    pub fn cancel_pending(&mut self) {
        self.pending = None;
    }
    pub fn demo(&mut self) {
        self.open = true;
        self.stale = true;
        self.start = Some(Vec2::new(-231., 99.));
        self.end = Some(Vec2::new(322., -58.));
    }
    fn resolve(&self, p: Vec2) -> Option<usize> {
        if let Some(pin) = self.graph.pins.iter().find(|pin| pin.1 == p) {
            return pin.2;
        }
        self.graph.nearest(p, 32.)
    }
    fn solve(&mut self) {
        self.dest = self.end.and_then(|p| self.resolve(p));
        (self.times, self.prev) = self
            .start
            .and_then(|p| self.resolve(p))
            .map(|u| self.graph.solve(u))
            .unwrap_or_default();
    }
    pub fn panel(&mut self, ui: &mut egui::Ui, plan: &mut Planning) {
        let survey = &mut plan.survey;
        ui.heading("Пешая доступность");
        ui.small("А — начало для расчёта зон 5, 10 и 15 минут. Б — пункт назначения. Выберите тротуар, вход или остановку.");
        ui.small("Пешие маршруты проходят только по сооружениям с тротуарами. Проверьте соединения и уклоны.");
        ui.add_space(6.);
        if crate::design::choices(ui, &mut self.tool, |action| match action {
            crate::design::Action::Walk(t) => Some(t),
            _ => None,
        }) {
            self.pending = None;
        }
        ui.small(match self.tool {
            Tool::Start | Tool::End => "Выберите тротуар, вход или остановку",
            Tool::Passage => "Укажите два тротуара для соединения",
            Tool::Barrier => "Укажите противоположные углы препятствия",
            Tool::Door => {
                "Щелчок по фасаду задаёт вход. Shift и щелчок возвращают автовыбор."
            }
            Tool::Inspect => "Выберите поток или метку для просмотра",
        });
        ui.horizontal(|ui| {
            if ui.button("Очистить маршрут").clicked() {
                self.start = None;
                self.end = None;
                self.pending = None;
                self.solve();
                self.tool = Tool::Start;
            }
            if ui.button("Поменять А и Б").clicked() {
                std::mem::swap(&mut self.start, &mut self.end);
                self.solve();
            }
        });
        if self.start.is_some() && self.times.is_empty() {
            ui.label("Начало вне сети");
        }
        if self.end.is_some() && !self.times.is_empty() {
            if let Some((id, time)) = self
                .dest
                .and_then(|v| self.times.get(v).map(|&d| (v, d)))
                .filter(|(_, t)| t.is_finite())
            {
                let mut v = id;
                let mut len = 0.;
                while self.prev[v] != usize::MAX {
                    let u = self.prev[v];
                    len += self.graph.points[u].distance(self.graph.points[v]);
                    v = u;
                }
                ui.strong(format!("{:.1} мин · {:.0} м", time / 60., len));
            } else {
                ui.strong("Нет пешего маршрута");
            }
        }
        ui.separator();
        ui.collapsing("Транспорт · пешие пересадки",|ui|{
            let modes:std::collections::HashMap<_,_>=plan.stops.iter()
                .map(|s|(format!("S{}",s.id),s.mode as usize)).collect();
            let mut rows:Vec<_>=self.graph.pins.iter().filter_map(|(name,p,id)|{
                let mode=*modes.get(name)?;
                let time=id.and_then(|v|self.times.get(v).copied()).unwrap_or(f32::INFINITY);
                Some((time,name,*p,id.is_some(),mode))
            }).collect();
            rows.sort_by(|a,b|a.0.total_cmp(&b.0));
            ui.small("А задаёт начало, Б показывает путь до платформы. Без ожидания и поездки.");
            let mut pick=None;
            egui::ScrollArea::vertical().id_salt("transfers").max_height(190.).show(ui,|ui|{
                for (time,name,p,online,mode) in rows {
                    ui.horizontal_wrapped(|ui|{
                        if ui.add_enabled(online,egui::Button::new("А")).clicked(){pick=Some((true,p));}
                        if ui.add_enabled(online,egui::Button::new("Б")).clicked(){pick=Some((false,p));}
                        let status=if !online {"вне сети".into()} else if time.is_finite(){format!("{:.1} мин",time/60.)} else if self.start.is_some() {"недоступно".into()} else {"готово".into()};
                        ui.label(format!("{} · {status}",["Автобус","BRT","Трамвай","Ж/д"][mode.min(3)])).on_hover_text(name.as_str());
                    });
                }
            });
            if let Some((origin,p))=pick {
                if origin {self.start=Some(p);} else {self.end=Some(p);}
                self.solve();
            }
        });
        ui.label("Доступные входы и остановки");
        ui.horizontal(|ui| {
            for (i, color) in BANDS.iter().enumerate() {
                let limit = (i + 1) * 300;
                let mut counts = [0; 2];
                for (name, _, id) in &self.graph.pins {
                    if id
                        .and_then(|u| self.times.get(u))
                        .is_some_and(|t| *t <= limit as f32)
                    {
                        counts[usize::from(name.starts_with('S'))] += 1;
                    }
                }
                ui.vertical(|ui| {
                    let (r, _) = ui.allocate_exact_size(egui::vec2(60., 4.), egui::Sense::hover());
                    ui.painter().rect_filled(r, 2., *color);
                    ui.label(format!("{} мин", limit / 60));
                    ui.label(format!("{} / {}", counts[0], counts[1]));
                });
            }
        });
        ui.small("1,3 м/с · 8 с на переход · учёт уклона");
        let offline = self.graph.pins.iter().filter(|pin| pin.2.is_none()).count();
        ui.small(format!(
            "Меток {} · вне сети {offline}",
            self.graph.pins.len()
        ));
        if ui
            .add(
                egui::Slider::new(&mut survey.max_grade, 0..=30)
                    .suffix("%")
                    .text("Макс. уклон"),
            )
            .changed()
        {
            self.stale = true;
        }
        ui.small("0 % снимает ограничение");
        ui.horizontal_wrapped(|ui| {
            for (i, label) in ["Охват", "Маршрут", "Проект", "Метки", "Потоки"]
                .iter()
                .enumerate()
            {
                let mut show = !self.hidden[i];
                ui.checkbox(&mut show, *label);
                self.hidden[i] = !show;
            }
        });
        ui.horizontal(|ui| {
            if ui
                .add_enabled(!survey.links.is_empty(), egui::Button::new("Отменить проход"))
                .clicked()
            {
                survey.links.pop();
                self.stale = true;
            }
            if ui
                .add_enabled(
                    !survey.barriers.is_empty(),
                    egui::Button::new("Отменить барьер"),
                )
                .clicked()
            {
                survey.barriers.pop();
                self.stale = true;
            }
        });
        ui.separator();
        ui.strong("Замеры потоков · корреспонденции");
        ui.add(egui::TextEdit::singleline(&mut self.path).hint_text("Путь к файлу CSV"))
            .on_hover_text(flows::HEADER);
        ui.horizontal(|ui| {
            if ui.button("Импорт CSV").clicked() {
                match std::fs::read_to_string(self.path.trim())
                    .map_err(|e| e.to_string())
                    .and_then(|s| flows::parse(&s))
                {
                    Ok(data) => {
                        survey.flows = data;
                        self.group = 0;
                        self.info = "Матрица загружена".into();
                        self.tool = Tool::Inspect;
                    }
                    Err(e) => self.info = e,
                }
            }
            if ui.button("Очистить CSV").clicked() {
                survey.flows.clear();
                self.info.clear();
            }
        });
        if survey.flows.is_empty() {
            ui.small("Нет наблюдений");
        } else {
            if self.group >= survey.flows.len() {
                self.group = 0;
            }
            let mut seen = BTreeSet::new();
            egui::ComboBox::from_id_salt("od-set")
                .selected_text(&survey.flows[self.group].source)
                .show_ui(ui, |ui| {
                    for (i, row) in survey.flows.iter().enumerate() {
                        if seen.insert(row.group()) {
                            ui.selectable_value(
                                &mut self.group,
                                i,
                                format!("{} · {} · {}", row.source, row.period, row.unit),
                            );
                        }
                    }
                });
            let row = &survey.flows[self.group];
            let pairs = flows::totals(&survey.flows, self.group);
            let sum: f64 = pairs.values().map(|p| p.sum).sum();
            let max = pairs.values().map(|p| p.sum).fold(0., f64::max);
            ui.label(format!("{} · {} {}", row.period, sum, row.unit));
            ui.label(format!(
                "Нулей {} · пропусков {}",
                pairs.values().map(|p| p.zero).sum::<usize>(),
                pairs.values().map(|p| p.missing).sum::<usize>()
            ));
            if max > 0. {
                ui.horizontal(|ui| {
                    for ratio in [0.25_f64, 1.] {
                        let (r, _) =
                            ui.allocate_exact_size(egui::vec2(28., 10.), egui::Sense::hover());
                        ui.painter().line_segment(
                            [r.left_center(), r.right_center()],
                            egui::Stroke::new(1. + 6. * ratio.sqrt() as f32, FLOW),
                        );
                        ui.small(format!("{:.1}", max * ratio));
                    }
                });
            }
            ui.collapsing("Итоги по направлениям", |ui| {
                for ((a, b), p) in pairs {
                    ui.label(format!(
                        "{a} → {b}   {}",
                        if p.rows == p.missing {
                            "N/A".into()
                        } else {
                            p.sum.to_string()
                        }
                    ));
                }
            });
        }
        if !self.info.is_empty() {
            ui.label(&self.info);
        }
    }
    pub fn run(
        &mut self,
        ctx: &egui::Context,
        orbit: &Orbit,
        plan: &mut Planning,
        st: &StreetEditor,
        import: &ImportState,
    ) {
        if !self.open {
            return;
        }
        let key = (import.terrain_revision, import.origin);
        if self.stale || self.revision != Some(key) {
            self.graph = Graph::build(plan, st, import);
            self.stale = false;
            self.revision = Some(key);
            self.solve();
        }

        let clip = ctx.available_rect();
        let screen = ctx.screen_rect();
        let scale = screen.height() / (orbit.distance * 0.83);
        let project = |p: Vec2| {
            let v = (p - orbit.target.xz()) * scale;
            screen.center() + egui::vec2(v.x, v.y)
        };
        let paint = ctx
            .layer_painter(egui::LayerId::background())
            .with_clip_rect(clip);
        let click = ctx
            .input(|i| {
                i.pointer
                    .interact_pos()
                    .filter(|p| clip.contains(*p) && i.pointer.primary_clicked())
            })
            .filter(|_| !ctx.is_pointer_over_area());
        let line = |a, b, w: f32, col| {
            paint.line_segment([project(a), project(b)], egui::Stroke::new(w, col));
        };
        if !self.hidden[2] {
            for [a, b] in &plan.survey.barriers {
                paint.rect_filled(
                    egui::Rect::from_two_pos(project(*a), project(*b)),
                    0.,
                    Ink::from_rgba_unmultiplied(57, 90, 134, 115),
                );
            }
            for [a, b] in &plan.survey.links {
                line(*a, *b, 7., Ink::from_rgb(246, 192, 53));
            }
        }
        if !self.hidden[0] {
            for &(a, b, cost) in &self.graph.edges {
                let (p, q) = (self.graph.points[a], self.graph.points[b]);
                if self.times.is_empty() {
                    line(p, q, 1., Ink::from_gray(138));
                    continue;
                }
                for i in (0..3).rev() {
                    let cap = 300. * (i + 1) as f32;
                    for (from, to, id) in [(p, q, a), (q, p, b)] {
                        let t = ((cap - self.times[id]) / cost.max(0.001)).clamp(0., 1.);
                        if t > 0. {
                            line(from, from.lerp(to, t), 2.6, BANDS[i]);
                        }
                    }
                }
            }
        }
        if !self.hidden[1] {
            if let Some(mut v) = self.dest.filter(|_| !self.prev.is_empty()) {
                while self.prev[v] != usize::MAX {
                    let u = self.prev[v];
                    line(self.graph.points[u], self.graph.points[v], 5., ROUTE);
                    v = u;
                }
            }
        }
        let mut hit = None;
        if !self.hidden[4] {
            let pairs = flows::totals(&plan.survey.flows, self.group);
            let max = pairs.values().map(|p| p.sum).fold(0., f64::max);
            for p in pairs.values().filter(|p| p.sum > 0.) {
                let row = &plan.survey.flows[p.index];
                let a = project(row.a);
                let b = project(row.b);
                let d = (b - a).normalized();
                let off = egui::vec2(-d.y, d.x) * 6.;
                let width = 1. + 6. * (p.sum / max).sqrt() as f32;
                let tip = b + off;
                let shaft = egui::Stroke::new(width, FLOW);
                paint.line_segment([a + off, tip], shaft);
                for side in [-1., 1.] {
                    paint.line_segment([tip, tip - d * 13. + off * side], shaft);
                }
                if let Some(pt) = click {
                    let u = ((pt - a - off).dot(b - a) / (b - a).length_sq()).clamp(0., 1.);
                    if pt.distance(a + off + (b - a) * u) < 7. {
                        hit = Some(format!(
                            "{} → {} · {} {}\n{} · {} · строк {} · пропусков {}",
                            row.from,
                            row.to,
                            p.sum,
                            row.unit,
                            row.source,
                            row.period,
                            p.rows,
                            p.missing
                        ));
                    }
                }
            }
        }
        let mut snap = None;
        if !self.hidden[3] {
            let mut clusters: BTreeMap<_, Vec<_>> = BTreeMap::new();
            for pin in &self.graph.pins {
                let p = project(pin.1);
                if clip.contains(p) {
                    clusters
                        .entry(((p.x / 22.) as i32, (p.y / 22.) as i32))
                        .or_default()
                        .push(pin);
                }
            }
            for pins in clusters.values() {
                let pin = pins
                    .iter()
                    .find(|p| p.0.starts_with('S'))
                    .copied()
                    .unwrap_or(pins[0]);
                let p = project(pin.1);
                let color = if pin.2.is_none() {
                    Ink::GRAY
                } else if pin.0.starts_with('S') {
                    FLOW
                } else {
                    Ink::from_rgb(44, 55, 90)
                };
                paint.circle_filled(p, if pins.len() > 1 { 9. } else { 4. }, color);
                if pins.len() > 1 {
                    paint.text(
                        p,
                        egui::Align2::CENTER_CENTER,
                        pins.len().to_string(),
                        egui::FontId::proportional(11.),
                        Ink::WHITE,
                    );
                }
                if click.is_some_and(|q| q.distance(p) < 10.) {
                    snap = Some(pin.1);
                    if hit.is_none() {
                        hit = Some(
                            pins.iter()
                                .take(6)
                                .map(|v| v.0.as_str())
                                .collect::<Vec<_>>()
                                .join(", "),
                        );
                    }
                }
            }
        }
        for (pos, name) in [(self.start, "А"), (self.end, "Б"), (self.pending, "+")] {
            if let Some(p) = pos {
                paint.circle_filled(project(p), 11., ROUTE);
                paint.text(
                    project(p),
                    egui::Align2::CENTER_CENTER,
                    name,
                    egui::FontId::proportional(13.),
                    Ink::WHITE,
                );
            }
        }
        if let Some(pt) = click {
            let v = (pt - screen.center()) / scale;
            let raw = orbit.target.xz() + Vec2::new(v.x, v.y);
            let p = snap.unwrap_or_else(|| {
                self.graph
                    .nearest(raw, 32.)
                    .map_or(raw, |i| self.graph.points[i])
            });
            self.info = hit.unwrap_or_default();
            match self.tool {
                Tool::Start => {
                    self.start = Some(p);
                    self.tool = Tool::End;
                    self.solve();
                }
                Tool::End => {
                    self.end = Some(p);
                    self.solve();
                }
                Tool::Door => {
                    let mut best = None;
                    let mut distance = (12. / scale).min(18.);
                    for b in &plan.buildings {
                        for w in b.footprint.exterior().0.windows(2) {
                            let at = |i: usize| Vec2::new(w[i].x as f32, w[i].y as f32);
                            let q = crate::streets::closest(raw, at(0), at(1));
                            if q.distance(raw) < distance {
                                distance = q.distance(raw);
                                best = Some((b.key, q));
                            }
                        }
                    }
                    if let Some((key, q)) = best {
                        if ctx.input(|i| i.modifiers.shift) {
                            plan.survey.doors.remove(&key);
                        } else {
                            plan.survey.doors.insert(key, q);
                        }
                        self.stale = true;
                    } else {
                        self.info = "Щёлкните ближе к фасаду".into();
                    }
                }
                Tool::Inspect => {}
                Tool::Passage | Tool::Barrier => {
                    let q = if self.tool == Tool::Barrier { raw } else { p };
                    if let Some(a) = self.pending.take() {
                        if self.tool == Tool::Barrier {
                            if (a - q).abs().min_element() > 0.1 {
                                plan.survey.barriers.push([a, q]);
                            }
                        } else if let (Some(u), Some(v)) =
                            (self.graph.nearest(a, 12.), self.graph.nearest(q, 12.))
                        {
                            let (a, b) = (self.graph.points[u], self.graph.points[v]);
                            if u != v && super::walk::passable(plan, st, a, b) {
                                plan.survey.links.push([a, b]);
                            } else {
                                self.info = "Проход или переход перекрыт".into();
                            }
                        } else {
                            self.info = "Выберите два тротуара".into();
                        }
                        self.stale = true;
                    } else {
                        self.pending = Some(q);
                    }
                }
            }
        }
    }
}
impl Planning {
    pub fn demo_flows(&mut self) {
        self.survey.flows = flows::parse(include_str!("../examples/access.csv")).unwrap();
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn survey_roundtrip() {
        let mut p = Planning::default();
        p.demo_flows();
        p.survey.doors.insert(7, Vec2::X);
        p.survey.links.push([Vec2::X, Vec2::Y]);
        p.survey.max_grade = 6;
        let mut json = serde_json::to_value(p.snapshot()).unwrap();
        let mut restored = Planning::default();
        restored.restore(serde_json::from_value(json.clone()).unwrap());
        assert_eq!(restored.survey.flows.len(), 6);
        assert_eq!(restored.survey.links, p.survey.links);
        assert_eq!(restored.survey.doors, p.survey.doors);
        assert_eq!(restored.survey.max_grade, 6);
        json.as_object_mut().unwrap().remove("survey");
        restored.restore(serde_json::from_value(json).unwrap());
        assert!(restored.survey.flows.is_empty());
    }
}
