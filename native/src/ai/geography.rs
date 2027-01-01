//! User-invoked, bounded OSM actions. No LLM output is evaluated as a command.
mod area;
use crate::{
    planning::districts::{self, Feature},
    new_id, Orbit, Planning,
};
use bevy_egui::egui;
use serde_json::{json, Value};
use std::{
    io::Read,
    sync::{mpsc, Mutex},
    time::Duration,
};

#[derive(Default, Clone, Copy, PartialEq)]
enum Mode {
    #[default]
    Help,
    Boundary,
    Context,
    Area,
}

struct Candidate {
    parts: Vec<Feature>,
    url: String,
    summary: String,
}
enum Output {
    Shapes(Vec<Candidate>),
    Report(String, Vec<Feature>),
}
type Reply = Result<Output, String>;
#[derive(Default)]
pub(super) struct Actions {
    pub open: bool,
    area: area::Panel,
    mode: Mode,
    name: String,
    origin: Option<[f64; 2]>,
    rx: Option<Mutex<mpsc::Receiver<Reply>>>,
    result: Option<Output>,
    status: String,
}

fn intent(question: &str) -> Option<Mode> {
    let s = question.trim().to_lowercase();
    if matches!(
        s.as_str(),
        "что ты умеешь" | "что ты умеешь?" | "/help" | "/помощь" | "действия"
    ) {
        return Some(Mode::Help);
    }
    if s == "/слои" {
        return Some(Mode::Area);
    }
    if s == "/osm" {
        return Some(Mode::Boundary);
    }
    if s == "/контекст" {
        return Some(Mode::Context);
    }
    if ![
        "добав",
        "загруз",
        "выгруз",
        "импорт",
        "найди",
        "покажи",
        "получи",
        "скачай",
        "собери",
        "подгруз",
    ]
    .iter()
    .any(|w| s.starts_with(w))
    {
        return None;
    }
    if (s.contains("границ") || s.contains("osm") || s.contains("осм") || s.contains("контур"))
        && [
            "здани",
            "дом",
            "дорог",
            "озелен",
            "вод",
            "слои",
            "застрой",
            "по границ",
            "в границ",
            "внутри границ",
        ]
        .iter()
        .any(|k| s.contains(k))
    {
        return Some(Mode::Area);
    }
    if s.contains("границ")
        && (s.contains("osm")
            || s.contains("осм")
            || s.contains("openstreetmap")
)
    {
        return Some(Mode::Boundary);
    }
    if s.contains("контекст") && (s.contains("территори") || s.contains("osm") || s.contains("осм"))
    {
        return Some(Mode::Context);
    }
    None
}

fn fragments(v: &Value) -> Option<Vec<[f64; 2]>> {
    v.as_array()?
        .iter()
        .map(|p| {
            let x = p["lon"].as_f64()?;
            let y = p["lat"].as_f64()?;
            (x.abs() <= 180. && y.abs() <= 90.).then_some([x, y])
        })
        .collect()
}
fn rings(e: &Value) -> Option<Vec<Vec<[f64; 2]>>> {
    let mut chains = vec![];
    if e["type"] == "way" {
        chains.push(fragments(&e["geometry"])?);
    } else if e["type"] == "relation" {
        for m in e["members"].as_array()? {
            if m["type"] == "node" {
                continue;
            }
            if m["type"] != "way" || !matches!(m["role"].as_str(), Some("outer" | "")) {
                return None;
            }
            chains.push(fragments(&m["geometry"])?);
        }
    }
    if chains.len() > 1500 || chains.iter().any(|c| c.len() < 2) {
        return None;
    }
    let mut out = vec![];
    while let Some(mut path) = chains.pop() {
        while path.first() != path.last() {
            let i = chains
                .iter()
                .position(|c| c.first() == path.last() || c.last() == path.last())?;
            let mut next = chains.swap_remove(i);
            if next.first() != path.last() {
                next.reverse();
            }
            path.extend(next.into_iter().skip(1));
            if path.len() > 5001 {
                return None;
            }
        }
        if !(4..=5001).contains(&path.len()) {
            return None;
        }
        out.push(path);
    }
    (!out.is_empty() && out.len() <= 64).then_some(out)
}

fn shape(e: &Value, origin: [f64; 2]) -> Option<Candidate> {
    let t = &e["tags"];
    let name = t["name"].as_str()?;
    let url = format!(
        "https://www.openstreetmap.org/{}/{}",
        e["type"].as_str()?,
        e["id"].as_u64()?
    );
    let coords: Vec<_> = rings(e)?.into_iter().map(|r| vec![r]).collect();
    let data = json!({"type":"Feature","properties":{"name":name,"ut_kind":"Settlement","details":format!("© OpenStreetMap contributors · {url}")},
        "geometry":{"type":"MultiPolygon","coordinates":coords}});
    let parts = districts::decode(&data.to_string(), Some(origin), false).ok()?;
    let mut area = 0f64;
    let mut length = 0f64;
    for f in &parts {
        let mut sum = 0.;
        for (a, b) in f.points.iter().zip(f.points.iter().cycle().skip(1)) {
            sum += a.as_dvec2().perp_dot(b.as_dvec2());
            length += a.distance(*b) as f64;
        }
        area += sum.abs() / 20000.;
    }
    let kind = t["place"]
        .as_str()
        .or_else(|| t["boundary"].as_str())
        .unwrap_or("—");
    let summary = format!(
        "{name} · {kind} · admin_level {} · {} контур(а) · ≈ {area:.1} га · {:.2} км",
        t["admin_level"].as_str().unwrap_or("—"),
        parts.len(),
        length / 1000.
    );
    Some(Candidate {
        parts,
        url,
        summary,
    })
}

fn fetch(q: &str) -> Result<Value, String> {
    let mut trace=super::diagnostics::Trace::new(if q.contains("[bbox:"){"OSM · слои"}else if q.contains("around:1000,"){"OSM · окружение"}else{"OSM · поиск границы"});
    let result=fetch_inner(q,&mut trace);
    trace.done(if result.is_ok(){"Данные получены"}else{"Ошибка загрузки"});
    result
}
fn fetch_inner(q:&str,trace:&mut super::diagnostics::Trace)->Result<Value,String>{
    let mut err = "Сервис OSM недоступен. Повторите позже.";
    for host in ["overpass-api.de", "overpass.private.coffee"] {
        let request = ureq::post(&format!("https://{host}/api/interpreter"))
            .timeout(Duration::from_secs(32))
            .set(
                "User-Agent",
                "UrbanThat/0.14.6 (https://github.com/nmtht/urbanthat-)",
            )
            .send_form(&[("data", q)]);
        trace.response(&request);
        match request {
            Ok(r) => {
                let mut buf = Vec::new();
                r.into_reader()
                    .take(25_165_825)
                    .read_to_end(&mut buf)
                    .map_err(|_| "Не удалось загрузить ответ OSM")?;
                if buf.len() > 25_165_824 {
                    return Err("Слишком большой ответ OSM".into());
                }
                if let Ok(v) = serde_json::from_slice::<Value>(&buf) {
                    if v["elements"].is_array() && v["remark"].is_null() {
                        return Ok(v);
                    }
                }
                err = "OSM вернул неполные данные. Повторите позже.";
            }
            Err(ureq::Error::Status(429, _)) => {
                err = "Лимит запросов OSM. Подождите перед повтором."
            }
            Err(ureq::Error::Status(400, _)) => {
                return Err("OSM отклонил запрос. Проверьте название.".into())
            }
            _ => {}
        }
    }
    Err(err.into())
}

fn facility(e: &Value, origin: [f64; 2]) -> Option<Feature> {
    let t = &e["tags"];
    let key = if t["highway"] == "bus_stop" {
        "stop"
    } else {
        match t["amenity"].as_str()? {
            "kindergarten" => "preschool",
            "bus_station" => "busstation",
            "post_office" => "post",
            "fire_station" => "fire",
            "theatre" => "theater",
            s @ ("school" | "university" | "college" | "clinic" | "hospital" | "library"
            | "police") => s,
            _ => return None,
        }
    };
    let class = districts::catalog::LIST.iter().find(|c| c.id == key)?;
    let kind = e["type"].as_str()?;
    let p = if kind == "node" { e } else { &e["center"] };
    let label = t["name"].as_str().unwrap_or(class.title);
    let source = format!(
        "© OpenStreetMap contributors · https://www.openstreetmap.org/{kind}/{}",
        e["id"].as_u64()?
    );
    let data = json!({"type":"Feature","properties":{"name":label,"details":source,"ut_kind":"Facility"},
        "geometry":{"type":"Point","coordinates":[p["lon"],p["lat"]]}});
    let mut x = districts::decode(&data.to_string(), Some(origin), false)
        .ok()?
        .pop()?;
    class.assign(&mut x);
    x.card.status = "Существующий".into();
    x.valid().then_some(x)
}

fn run(name: &str, origin: [f64; 2], center: [f64; 2], context: bool) -> Reply {
    let [lat, lon] = center;
    if lat.abs() > 85. || lon.abs() > 180. || !lat.is_finite() || !lon.is_finite() {
        return Err("Проверьте геопривязку".into());
    }
    let q = if context {
        format!(
            r#"[out:json][timeout:22];(nwr(around:1000,{lat},{lon})["amenity"];nwr(around:1000,{lat},{lon})["leisure"="park"];node(around:1000,{lat},{lon})["highway"="bus_stop"];way(around:1000,{lat},{lon})["highway"]["name"];);out center 2001;"#
        )
    } else {
        if name.is_empty()
            || name.chars().count() > 100
            || !name
                .chars()
                .all(|c| c.is_alphanumeric() || " -.'’()".contains(c))
        {
            return Err("Введите название населённого пункта в именительном падеже".into());
        }
        format!(
            r#"[out:json][timeout:22];(wr(around:20000,{lat},{lon})["name"="{name}"]["place"];wr(around:20000,{lat},{lon})["name"="{name}"]["boundary"="administrative"];);out geom 25;"#
        )
    };
    let v = fetch(&q)?;
    let elements = v["elements"].as_array().ok_or("Нет данных")?;
    if elements.is_empty() {
        return Err(if context{"В радиусе 1 км нет подходящих объектов OSM."}else{"Не найден контур с таким названием. Проверьте центр карты и написание. Точка населённого пункта не заменяет границу."}.into());
    }
    if context {
        let mut counts = std::collections::BTreeMap::new();
        let mut streets = std::collections::BTreeSet::new();
        let mut names = vec![];
        for e in elements.iter().take(2000) {
            let t = &e["tags"];
            let k = if let Some(a) = t["amenity"].as_str() {
                a
            } else if t["leisure"] == "park" {
                "park"
            } else if t["highway"] == "bus_stop" {
                "bus_stop"
            } else {
                if let Some(n) = t["name"].as_str() {
                    streets.insert(n);
                }
                continue;
            };
            *counts.entry(k).or_insert(0usize) += 1;
            if let Some(n) = t["name"].as_str() {
                if names.len() < 24 {
                    names.push(format!("{k} · {n}"));
                }
            }
        }
        let limit = if elements.len() > 2000 {
            " · первые 2000 записей"
        } else {
            ""
        };
        let report=format!("© OpenStreetMap contributors · центр {lat:.5}, {lon:.5} · радиус 1 км{limit}\nЗаписи OSM по тегам (возможны дубли) · {}\nУлицы с названиями · {} · {}\nПримеры · {}",
            counts.iter().map(|(k,n)|format!("{k} × {n}")).collect::<Vec<_>>().join(", "),streets.len(),streets.into_iter().take(35).collect::<Vec<_>>().join(", "),names.join(", "));
        let points = elements
            .iter()
            .take(2000)
            .filter_map(|e| facility(e, origin))
            .collect();
        return Ok(Output::Report(report.chars().take(6000).collect(), points));
    }
    let hits: Vec<_> = elements.iter().filter_map(|e| shape(e, origin)).collect();
    if hits.is_empty() {
        return Err("Нет пригодной замкнутой границы. Контуры с отверстиями, разрывами или более 5000 вершинами не импортируются.".into());
    }
    Ok(Output::Shapes(hits))
}

impl Actions {
    pub fn route(&mut self, q: &str) -> bool {
        let Some(mode) = intent(q) else { return false };
        super::diagnostics::Trace::new("Действия").done(match mode{Mode::Boundary=>"Открыт поиск границ",Mode::Area=>"Открыта загрузка слоёв",Mode::Help=>"Открыта справка",Mode::Context=>"Открыт поиск окружения"});
        *self = Self {
            open: true,
            mode,
            ..Default::default()
        };
        if mode==Mode::Boundary{
            // Extract the user-specified name, never substitute a fixed locality.
            let words=q.split_whitespace().collect::<Vec<_>>();
            if let Some(i)=words.iter().position(|w|w.to_lowercase().starts_with("границ")){
                self.name=words[i+1..].iter().copied().take_while(|w|!matches!(w.to_lowercase().trim_matches(|c:char|!c.is_alphanumeric()),"из"|"osm"|"осм"|"openstreetmap"|"данных")).collect::<Vec<_>>().join(" ").trim_matches(|c:char|c=='"'||c=='«'||c=='»'||c==',').to_owned();
            }
        }
        true
    }
    pub fn ui(
        &mut self,
        ui: &mut egui::Ui,
        origin: Option<[f64; 2]>,
        orbit: &mut Orbit,
        plan: &mut Planning,
        streets: &mut crate::StreetEditor,
        allow: bool,
    ) -> Option<(String, String)> {
        if self.origin != origin {
            self.origin = origin;
            self.result = None;
            self.rx = None;
            self.status.clear();
        }
        let old = self.mode;
        ui.horizontal_wrapped(|ui| {
            ui.selectable_value(&mut self.mode, Mode::Help, "Что я умею");
            ui.selectable_value(&mut self.mode, Mode::Boundary, "Границы OSM");
            ui.selectable_value(&mut self.mode, Mode::Context, "Контекст 1 км");
            ui.selectable_value(&mut self.mode, Mode::Area, "По границе");
            if ui.button("Закрыть").clicked() {
                self.open = false;
            }
        });
        if old != self.mode {
            self.rx = None;
            self.status.clear();
            self.result = None;
        }
        if self.mode == Mode::Help {
            ui.label("«/анализ» — площади и пересечения, плотность по СП 42, парковки и радиусы. Проверка работает локально.");
            ui.label("«Добавь границу <название места> из OSM» — поиск, проверка и добавление контура в проект.");
            ui.label("«Собери контекст территории» — улицы, остановки, парки и услуги рядом с центром карты.");
            ui.label("@ → Объекты или База знаний — выберите данные и попросите ИИ сравнить показатели, найти пробелы или подготовить пояснительную записку.");
            ui.small("Карта работает без ключа. Модель получает прикреплённые данные при отправке вопроса. «Загрузи слои OSM по границе» — здания, дороги, озеленение и вода.");
            return None;
        }
        let Some(o) = origin else {
            ui.label("Сначала задайте начало координат в настройках подложки.");
            return None;
        };
        if self.mode == Mode::Area {
            let item = self.area.ui(ui, o, plan, streets, allow);
            if item.is_some() {
                self.open = false;
            }
            return item;
        }
        let center = [
            o[0] - orbit.target.z as f64 / 111132.,
            o[1] + orbit.target.x as f64 / (111320. * o[0].to_radians().cos()),
        ];
        let context = self.mode == Mode::Context;
        if let Some(rx) = &mut self.rx {
            match rx.get_mut().unwrap().try_recv() {
                Err(mpsc::TryRecvError::Empty) => {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label("Загрузка из OpenStreetMap…");
                    });
                    ui.ctx().request_repaint_after(Duration::from_millis(150));
                    return None;
                }
                Ok(Ok(out)) => self.result = Some(out),
                Ok(Err(e)) => self.status = e,
                Err(_) => self.status = "Поиск прерван".into(),
            }
            self.rx = None;
        }
        let mut attach = None;
        ui.horizontal_wrapped(|ui| {
            if !context
                && ui
                    .add(
                        egui::TextEdit::singleline(&mut self.name)
                            .desired_width(180.)
                            .hint_text("Населённый пункт"),
                    )
                    .changed()
            {
                self.result = None;
                self.status.clear();
            }
            if ui
                .button(if context {
                    "Загрузить сводку"
                } else {
                    "Найти в радиусе 20 км"
                })
                .clicked()
            {
                let name = self.name.trim().to_owned();
                let (tx, rx) = mpsc::channel();
                self.rx = Some(Mutex::new(rx));
                self.result = None;
                self.status.clear();
                std::thread::spawn(move || {
                    let _ = tx.send(run(&name, o, center, context));
                });
                ui.ctx().request_repaint();
            }
            ui.hyperlink_to(
                "© OpenStreetMap contributors",
                "https://www.openstreetmap.org/copyright",
            );
        });
        ui.small(format!(
            "В Overpass передаются координаты центра карты {:.5}, {:.5}{}.",
            center[0],
            center[1],
            if context { "" } else { " и название" }
        ));
        egui::ScrollArea::vertical().id_salt("osm_actions").max_height((ui.ctx().screen_rect().height()*0.32).min(255.)).show(ui,|ui|{
            match &self.result{
                Some(Output::Report(s,points))=>{
                    if ui.add_enabled(allow,egui::Button::new("Прикрепить сводку к вопросу")).clicked(){attach=Some(("Окружение · OSM".into(),s.clone()));}
                    if !points.is_empty(){
                        ui.small("Объекты ТП · для площадных объектов показан центр габаритов. Проверьте положение по ссылке.");
                        for x in points{
                            let url=x.details.split_whitespace().last().unwrap_or_default();
                            ui.horizontal_wrapped(|ui|{
                                let exists=plan.districts.iter().any(|d|d.details==x.details);
                                if ui.add_enabled(!exists,egui::Button::new(if exists{"В проекте"}else{"+ На карту"})).clicked(){
                                    let mut added=x.clone();added.id=new_id();plan.districts.push(added);plan.district_revision=new_id();plan.dirty=true;
                                    plan.district_ui.selected=Some(plan.districts.len()-1);
                                    self.status=format!("Добавлено · {}",x.name);
                                }
                                ui.hyperlink_to(&x.name,url);
                                ui.small(x.legend_title());
                            });
                        }
                    }
                    ui.label(s);
                }
                Some(Output::Shapes(hits))=>{
                    ui.small("Сверьте тип и контур. Граница муниципалитета может отличаться от границы населённого пункта.");
                    for h in hits{
                        ui.separator();
                        let all=||h.parts.iter().flat_map(|p|p.points.iter().copied());
                        let a=all().reduce(bevy::prelude::Vec2::min).unwrap();
                        let b=all().reduce(bevy::prelude::Vec2::max).unwrap();
                        let (rect,_)=ui.allocate_exact_size(egui::vec2(ui.available_width(),80.),egui::Sense::hover());
                        let scale=74./(b-a).max_element().max(1.);
                        for part in &h.parts{
                            let path=part.points.iter().map(|p|{let v=(*p-(a+b)*0.5)*scale;rect.center()+egui::vec2(v.x,v.y)}).collect();
                            ui.painter().add(egui::Shape::closed_line(path,egui::Stroke::new(1.7,egui::Color32::from_rgb(122,99,238))));
                        }
                        ui.label(&h.summary);
                        ui.horizontal_wrapped(|ui|{
                            ui.hyperlink_to("Открыть в OSM",&h.url);
                            let exists=plan.districts.iter().any(|d|d.details.ends_with(&h.url));
                            if ui.add_enabled(!exists,egui::Button::new(if exists{"Уже в проекте"}else{"Добавить границу"})).clicked(){
                                let i=plan.districts.len();
                                plan.districts.extend(h.parts.iter().cloned().map(|mut x|{x.id=new_id();x}));plan.district_revision=new_id();
                                plan.locate_note(i,orbit);
                                orbit.target.x=(a.x+b.x)*0.5;orbit.target.z=(a.y+b.y)*0.5;
                                orbit.distance=((b-a).max_element()*2.2).max(200.);
                                plan.dirty=true;
                                self.status=format!("Добавлено в территориальное планирование · {}",h.summary);
                            }
                            if ui.add_enabled(allow,egui::Button::new("Прикрепить показатели")).clicked(){
                                attach=Some(("Граница · OSM".into(),format!("{} · © OpenStreetMap contributors · {}",h.summary,h.url)));
                            }
                        });
                    }
                }
                None=>{}
            }
        });
        if !self.status.is_empty() {
            ui.label(&self.status);
        }
        if !allow {
            ui.small("Уберите одно из восьми вложений, чтобы добавить данные.");
        }
        if attach.is_some() {
            self.open = false;
        }
        attach
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn existing_facility() {
        let o = [53., 47.];
        let e = json!({"id":8,"type":"way","tags":{"amenity":"school"},"center":{"lat":53.0,"lon":47.0}});
        let x = facility(&e, o).unwrap();
        assert_eq!(x.card.status, "Существующий");
        assert_eq!(x.kind, districts::Kind::Facility);
        assert!(x.valid());
    }
    #[test]
    fn area_command(){
        assert!(intent("Загрузи слои OSM по границе")==Some(Mode::Area));
        assert!(intent("Добавь границы Альдер из OSM данных")==Some(Mode::Boundary));
    }
    #[test]
    fn russian_commands() {
        let mut a = Actions::default();
        assert!(a.route("Добавь границы Альдер из OSM данных"));
        assert_eq!(a.name, "Альдер");
        assert!(!a.route("Как добавить границы из OSM?"));
        assert!(a.route("Собери контекст территории") && a.mode == Mode::Context);
    }
    #[test]
    fn join_reversed_outer_and_reject_incomplete() {
        let mut e = json!({"type":"relation","id":43,"tags":{"name":"Тест"},"members":[
            {"type":"way","role":"outer","geometry":[{"lat":53.0,"lon":47.0},{"lat":53.0,"lon":47.01},{"lat":53.01,"lon":47.01}]},
            {"type":"way","role":"outer","geometry":[{"lat":53.0,"lon":47.0},{"lat":53.01,"lon":47.0},{"lat":53.01,"lon":47.01}]}]});
        let h = shape(&e, [53., 47.]).unwrap();
        assert_eq!(h.parts[0].kind, districts::Kind::Settlement);
        assert_eq!(h.parts[0].points.len(), 4);
        e["members"][1]["role"] = json!("inner");
        assert!(rings(&e).is_none());
        e["members"].as_array_mut().unwrap().pop();
        assert!(rings(&e).is_none());
    }
}
