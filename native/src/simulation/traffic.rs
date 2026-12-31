//! S4 representative-day mesoscopic traffic. Immutable S3 demand, S1 network, no source writes.
use super::*;
use sim::{residents as r, traffic as t};
const BASIS:&str="S4: условный день и свободные исходные S3-цепочки; дорожные очереди и задержки не перепланируют последующие дела. Места, спрос, вместимость и доля режимов гипотетические, не измеренный трафик. Автомобильные единицы — условные группировки пассажиро-поездок, не реальные машины.";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
struct ShuttleSettings {
    enabled: bool,
    stops: [u64; 3],
    first: u32,
    last: u32,
    headway: u32,
    seats: u32,
    max_wait: u32,
    catchment: u32,
    shift: u32,
}
impl Default for ShuttleSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            stops: [0; 3],
            first: 360,
            last: 1200,
            headway: 60,
            seats: 16,
            max_wait: 90,
            catchment: 750,
            shift: 250,
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
struct Variant {
    closed: u64,
    capacity_percent: u32,
    speed_percent: u32,
    peak_percent: u32,
    cycle_shift: u32,
    link_id: u64,
    link_capacity: u32,
    shuttle: ShuttleSettings,
}
impl Default for Variant {
    fn default() -> Self {
        Self {
            closed: 0,
            capacity_percent: 100,
            speed_percent: 100,
            peak_percent: 100,
            cycle_shift: 0,
            link_id: 0,
            link_capacity: 300,
            shuttle: ShuttleSettings::default(),
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
struct Settings {
    resident: residents::Settings,
    common: t::Config,
    a: Variant,
    b: Variant,
}
impl Default for Settings {
    fn default() -> Self {
        let mut a = Variant::default();
        a.capacity_percent = 65;
        let mut b = Variant::default();
        b.peak_percent = 75;
        Self {
            resident: residents::Settings::default(),
            common: t::Config::default(),
            a,
            b,
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
struct Branch {
    road: t::Report,
    shuttle: Option<t::transit::Report>,
    original_legs: u64,
    road_legs: u64,
    road_distinct_travelers: u64,
    shuttle_distinct_travelers: u64,
    shifted_cycle: u64,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
struct Snapshot {
    schema: String,
    settings: Settings,
    source_fingerprint: String,
    demand_fingerprint: String,
    population: u64,
    distinct_travelers: u64,
    graph: sim::Graph,
    places: Vec<sim::Place>,
    branches: [Branch; 3],
    notes: Vec<String>,
}
fn branch(
    graph: &sim::Graph,
    places: &[sim::Place],
    origins: &[sim::Origin],
    people: &[r::Person],
    legs: &[r::Trip],
    common: &t::Config,
    v: &Variant,
    seed: u64,
) -> Result<Branch, String> {
    if v.capacity_percent > 200
        || v.capacity_percent == 0
        || v.speed_percent == 0
        || v.speed_percent > 100
        || v.peak_percent == 0
        || v.peak_percent > 200
        || v.cycle_shift > 1000
    {
        return Err("Неверные доли S4".into());
    }
    // A lower hypothetical free-flow speed modifies only a scenario graph copy.
    // Never exceed S1 speed assumptions or alter the native source.
    let mut scenario_graph = graph.clone();
    if v.speed_percent != 100 {
        for e in &mut scenario_graph.edges {
            for cost in &mut e.cost_ms {
                if let Some(ms) = cost {
                    *ms = ms.saturating_mul(100).div_ceil(u64::from(v.speed_percent));
                }
            }
        }
    }
    let graph = &scenario_graph;
    let closed = if v.closed == 0 {
        BTreeSet::new()
    } else {
        if !graph.edges.iter().any(|e| e.corridor == v.closed) {
            return Err("Коридор не найден".into());
        }
        BTreeSet::from([v.closed])
    };
    let mut cfg = common.clone();
    let scale = |n: u32| {
        if n == 0 {
            return 0;
        }
        ((u64::from(n) * u64::from(v.capacity_percent)) / 100)
            .max(1)
            .min(u32::MAX as u64) as u32
    };
    cfg.car_capacity_per_hour = scale(cfg.car_capacity_per_hour);
    cfg.walk_capacity_per_hour = scale(cfg.walk_capacity_per_hour);
    cfg.cycle_capacity_per_hour = scale(cfg.cycle_capacity_per_hour);
    let mut demand = legs.to_vec();
    let mut shifted = 0;
    let adults: BTreeSet<_> = people
        .iter()
        .filter(|p| p.age != r::Age::Child)
        .map(|p| p.id)
        .collect();
    for leg in &mut demand {
        let minute = leg.departure_min;
        let center = if (360..600).contains(&minute) {
            Some(480)
        } else if (900..1140).contains(&minute) {
            Some(1020)
        } else {
            None
        };
        if let Some(c) = center {
            let m =
                (c + (minute as i64 - c) * i64::from(v.peak_percent) / 100).clamp(0, 1439) as u32;
            let duration = leg.arrival_min.saturating_sub(minute);
            leg.departure_min = m;
            leg.arrival_min = m.saturating_add(duration).min(1440);
        }
        let hash = (u64::from(leg.person) ^ seed).wrapping_mul(0x9e3779b97f4a7c15);
        if leg.mode == Some(sim::Mode::Car)
            && adults.contains(&leg.person)
            && (hash ^ (hash >> 32)) % 1000 < u64::from(v.cycle_shift)
        {
            leg.mode = Some(sim::Mode::Cycle);
            shifted += 1;
        }
    }
    let mut transit = None;
    let mut shuttle_distinct_travelers = 0;
    if v.shuttle.enabled {
        let names = ["Николаевка", "Крутец", "Канадей"];
        let mut stops = vec![];
        for (i, &id) in v.shuttle.stops.iter().enumerate() {
            let origin = if id == 0 {
                origins
                    .iter()
                    .find(|o| o.place.label.to_lowercase() == names[i].to_lowercase())
            } else {
                origins.iter().find(|o| o.place.id == id)
            };
            // Public synthetic fixture has generic labels for Kрутец; select its documented OSM source only.
            let origin = origin.or_else(|| {
                if id == 0 && i == 1 {
                    origins
                        .iter()
                        .find(|o| o.place.provenance.source.ends_with("/node/1305073549"))
                } else {
                    None
                }
            });
            stops.push(
                origin
                    .ok_or_else(|| {
                        format!("Не задана остановка {}. Выберите центр поселения.", i + 1)
                    })?
                    .place
                    .clone(),
            );
        }
        let tc=t::transit::Config{seed,stops,first_departure_min:v.shuttle.first,last_departure_min:v.shuttle.last,headway_min:v.shuttle.headway,seats:v.shuttle.seats,max_wait_min:v.shuttle.max_wait,catchment_m:v.shuttle.catchment,shift_per_1000:v.shuttle.shift,connector_m:cfg.connector_m,horizon_min:cfg.horizon_minutes,provenance:provenance("https://zakupki.gov.ru/epz/order/notice/ea20/view/common-info.html?regNumber=0168300011026000096 ; https://zakupki.gov.ru/epz/order/notice/ea20/view/common-info.html?regNumber=0168300011026000132","извещения 2026; условный день S4","Маршрут 278 через Крутец послужил примером, не подтверждение расписания, остановок или работы. Независимый свободный S1 маршрут; условные отправления с обоих концов, без оборота парка",true)};
        let tr = t::transit::run(graph, places, &demand, &tc, &closed)?;
        let selected: BTreeSet<_> = tr.selected_leg_indices.iter().copied().collect();
        shuttle_distinct_travelers = selected
            .iter()
            .filter_map(|&i| demand.get(i).map(|v| v.person))
            .collect::<BTreeSet<_>>()
            .len() as u64;
        let filtered = demand
            .into_iter()
            .enumerate()
            .filter(|(i, _)| !selected.contains(i))
            .map(|(_, x)| x)
            .collect();
        demand = filtered;
        transit = Some(tr);
    }
    let overrides = if v.link_id == 0 {
        vec![]
    } else {
        vec![t::LinkOverride {
            edge_id: v.link_id,
            mode: sim::Mode::Car,
            capacity_per_hour: Some(v.link_capacity),
            storage_units: None,
        }]
    };
    let road = t::run(graph, places, &demand, &cfg, &closed, &overrides)?;
    road.validate()?;
    let selected = transit
        .as_ref()
        .map(|x| x.selected_leg_indices.len())
        .unwrap_or(0);
    if demand.len() + selected != legs.len() || road.totals.attempted_people != demand.len() as u64
    {
        return Err("Нарушен баланс переноса S4".into());
    }
    if let Some(x) = &transit {
        if x.attempted != selected as u64 || x.attempted != x.completed + x.in_progress + x.unserved
        {
            return Err("Нарушен баланс шаттла".into());
        }
    }
    Ok(Branch {
        road,
        shuttle: transit,
        original_legs: legs.len() as u64,
        road_legs: demand.len() as u64,
        road_distinct_travelers: demand
            .iter()
            .map(|t| t.person)
            .collect::<BTreeSet<_>>()
            .len() as u64,
        shuttle_distinct_travelers,
        shifted_cycle: shifted,
    })
}
fn run(input: Input, s: Settings) -> Result<Snapshot, String> {
    let (base, places, r) = residents::traffic_demand(&input, &s.resident)?;
    let legs = r
        .trips
        .iter()
        .filter(|x| x.mode.is_some())
        .cloned()
        .collect::<Vec<_>>();
    let seed = s.resident.population.seed;
    let base_branch = branch(
        &base.graph,
        &places,
        &base.origins,
        &r.people,
        &legs,
        &s.common,
        &Variant::default(),
        seed,
    )?;
    let a = branch(
        &base.graph,
        &places,
        &base.origins,
        &r.people,
        &legs,
        &s.common,
        &s.a,
        seed,
    )?;
    let b = branch(
        &base.graph,
        &places,
        &base.origins,
        &r.people,
        &legs,
        &s.common,
        &s.b,
        seed,
    )?;
    Ok(Snapshot{schema:"urbanthat-traffic-s4/2".into(),source_fingerprint:sim::fingerprint(&(&base,&places))?,demand_fingerprint:sim::fingerprint(&r)?,population:r.totals.residents,distinct_travelers:legs.iter().map(|t|t.person).collect::<BTreeSet<_>>().len()as u64,graph:base.graph,places,branches:[base_branch,a,b],settings:s,notes:vec![BASIS.into(),"Шаттл — независимое условное расписание по S1 без влияния очередей. Выбранные пассажирские плечи исключены из дорожного спроса, включая неудовлетворённые. Не добавляем автобусы в поток, не моделируем оборот парка.".into(),
        "Вместимость — единая условная ставка на направленное ребро (не инвентаризация полос, не замер); допускается явное изменение на выбранном ребре. Скорость только снижается относительно S1, не превышая исходную условную скорость. Не учитываются внешние потоки М5, реальные часы пик, доля грузовых и фактический автотрафик.".into(),
        "Официальные извещения 278 от 17.08 и 04.12.2026 подтверждают название направления, но не движение: https://zakupki.gov.ru/epz/order/notice/ea20/view/common-info.html?regNumber=0168300011026000096 и https://zakupki.gov.ru/epz/order/notice/ea20/view/common-info.html?regNumber=0168300011026000132. Данные о фактических поездках, посадках, расписании, вместимости и выполненных км неизвестны. Доля дорог, не соответствовавших требованиям по длине в 2022, 19% (https://ulgov.ru/pub/atts/page/_2022.pdf#page=14), не пропускная способность конкретных улиц.".into(),"Пик: масштаб смещения отправления от 08:00 и 17:00 в окнах 06–10 и 15–19. 75% — сжатие; 125% — расширение. Перенос взрослых с авто на велосипед — детерминированная доля по синтетическому ID, не оценка поведения.".into(),"S3 ранее неудовлетворённые и совпадающие якоря не являются физическими поездками S4.".into()]})
}
const LIMIT: u64 = 512 * 1024 * 1024;
fn save(path: &Path, bytes: &[u8]) -> Result<(), String> {
    use std::io::Write;
    if bytes.len() as u64 > LIMIT {
        return Err("Экспорт слишком велик".into());
    }
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|e| e.to_string())?;
    let r = f.write_all(bytes).and_then(|_| f.sync_all());
    drop(f);
    if r.is_err() {
        let _ = std::fs::remove_file(path);
    }
    r.map_err(|e| e.to_string())
}
fn load(path: &Path) -> Result<Snapshot, String> {
    use std::io::Read;
    let mut bytes = vec![];
    std::fs::File::open(path)
        .and_then(|f| f.take(LIMIT + 1).read_to_end(&mut bytes))
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > LIMIT {
        return Err("Снимок слишком велик".into());
    }
    let s: Snapshot = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
    if s.schema != "urbanthat-traffic-s4/2" {
        return Err("Неизвестная схема".into());
    }
    Ok(s)
}
fn load_for_replay(path: &Path) -> Result<(Option<String>, Settings), String> {
    use std::io::Read;
    #[derive(Deserialize)]
    struct Header {
        schema: String,
        settings: Settings,
    }
    let mut bytes = vec![];
    std::fs::File::open(path)
        .and_then(|f| f.take(LIMIT + 1).read_to_end(&mut bytes))
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > LIMIT {
        return Err("Снимок слишком велик".into());
    }
    let h: Header = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
    if h.schema == "urbanthat-traffic-s4/1" {
        return Ok((None, h.settings));
    }
    if h.schema != "urbanthat-traffic-s4/2" {
        return Err("Неизвестная схема".into());
    }
    let s: Snapshot = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
    Ok((Some(sim::fingerprint(&s)?), s.settings))
}

fn csv(s: &Snapshot) -> Vec<u8> {
    let mut out=String::from("scenario,edge_id,mode,from,to,capacity_per_hour,storage_units,entered_units,exited_units,peak_units,blocked_ticks,wait_ticks_sum,source_queue_units,final_units\n");
    for (i, b) in s.branches.iter().enumerate() {
        for l in &b.road.links {
            out += &format!(
                "{},{},{:?},{},{},{},{},{},{},{},{},{},{},{}\n",
                ["base", "a", "b"][i],
                l.edge_id,
                l.mode,
                l.from,
                l.to,
                l.capacity_per_hour,
                l.storage_units,
                l.entered_units,
                l.exited_units,
                l.peak_units,
                l.blocked_ticks,
                l.wait_ticks_sum,
                l.source_queue_units,
                l.final_units
            );
        }
    }
    out.into_bytes()
}

type Key = (u64, u64, u64);
#[derive(Default)]
pub(super) struct Panel {
    settings: Settings,
    snapshot: Option<Snapshot>,
    key: Option<Key>,
    job: Option<(Key, Mutex<mpsc::Receiver<Result<Snapshot, String>>>)>,
    message: String,
    variant: usize,
    mode: usize,
    metric: usize,
    frame: usize,
    tick: f64,
    speed: usize,
    hidden: [bool; 4],
    actor: Option<u64>,
    edge_indices: BTreeMap<u64, usize>,
    place_indices: BTreeMap<u64, usize>,
    capture_caption: String,
    play: bool,
    selected: Option<u64>,
    smoke_frames: u8,
}
impl Panel {
    fn start(&mut self, input: Input, key: Key, settings: Settings, expected: Option<String>) {
        let (tx, rx) = mpsc::channel();
        self.job = Some((key, Mutex::new(rx)));
        self.message = "S3 спрос и транспортные очереди: расчёт в фоновом потоке…".into();
        self.play = false;
        std::thread::spawn(move || {
            let result = run(input, settings).and_then(|s| {
                if expected
                    .as_ref()
                    .is_some_and(|e| sim::fingerprint(&s).ok().as_ref() != Some(e))
                {
                    Err("Снимок не воспроизводится на текущем источнике".into())
                } else {
                    Ok(s)
                }
            });
            let _ = tx.send(result);
        });
    }
    fn poll(&mut self, ctx: &egui::Context, key: Key) {
        let ready = self
            .job
            .as_ref()
            .and_then(|(k, r)| match r.lock().ok()?.try_recv() {
                Ok(v) => Some((*k, v)),
                Err(mpsc::TryRecvError::Disconnected) => {
                    Some((*k, Err("Рабочий поток остановился".into())))
                }
                Err(mpsc::TryRecvError::Empty) => None,
            });
        if let Some((k, r)) = ready {
            self.job = None;
            match r {
                Ok(s) if k == key => {
                    self.settings = s.settings.clone();
                    self.snapshot = Some(s);
                    self.key = Some(key);
                    self.message = "Расчёт завершён; проект не изменён".into();
                    self.frame = 0;
                    self.tick = 0.;
                    self.speed = 2;
                    self.actor = None;
                    self.edge_indices.clear();
                    self.place_indices.clear();
                    self.smoke_frames = 0;
                }
                Ok(_) => self.message = "Источник изменился, результат отброшен".into(),
                Err(e) => self.message = e,
            }
        }
        if self.job.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
    }
    pub(super) fn show(
        &mut self,
        ui: &mut egui::Ui,
        plan: &Planning,
        streets: &StreetEditor,
        key: Key,
        orbit: &mut Orbit,
        parent: Option<&winit::window::Window>,
        resident: residents::Settings,
    ) {
        self.poll(ui.ctx(), key);
        ui.heading("Транспорт · S4");
        ui.small(BASIS);
        if !plan.simulation_district() {
            ui.colored_label(
                Color32::LIGHT_RED,
                "Откройте редактируемую модель Николаевского района.",
            );
            return;
        }
        let smoke = super::traffic_smoke();
        let private = super::traffic_private();
        let auto_play = std::env::args().any(|a| a == "--traffic-private-play");
        if smoke {
            ui.colored_label(
                Color32::LIGHT_RED,
                if private {
                    "QA · ГЕОГРАФИЯ РАЙОНА, УСЛОВНЫЕ ПОЕЗДКИ"
                } else {
                    "QA · СИНТЕТИЧЕСКАЯ СЕТКА, НЕ ГЕОГРАФИЯ РАЙОНА"
                },
            );
            if !plan.dirty
                && !streets.dirty
                && self.job.is_none()
                && self.snapshot.is_none()
                && self.message.is_empty()
            {
                let mut cfg = self.settings.clone();
                cfg.b.shuttle.enabled = true;
                if !private {
                    for (i, name) in ["Николаевка", "QA settlement", "Канадей"]
                        .iter()
                        .enumerate()
                    {
                        if let Some(d) = plan.districts.iter().find(|d| d.name == *name) {
                            cfg.b.shuttle.stops[i] = d.id;
                        }
                    }
                }

                self.start(plan.residents_input(streets), key, cfg, None);
            }
        }
        ui.add_enabled_ui(self.job.is_none(), |ui| {
            if ui.button("Взять текущие параметры жителей S3").clicked()
            {
                self.settings.resident = resident;
            }
            ui.label(format!(
                "Seed S3 {} / {:?}",
                self.settings.resident.population.seed, self.settings.resident.population.day
            ));
            ui.collapsing("Общая вместимость и шаг", |ui| {
                egui::ComboBox::from_id_salt("s4_step")
                    .selected_text(format!("Шаг {} с", self.settings.common.step_seconds))
                    .show_ui(ui, |ui| {
                        for step in [1, 2, 3, 4, 5, 6, 10, 12, 15, 20, 30, 60] {
                            ui.selectable_value(
                                &mut self.settings.common.step_seconds,
                                step,
                                step.to_string(),
                            );
                        }
                    });
                field(ui,"Проходы выбора пути (1 или 2)",&mut self.settings.common.assignment_passes,1..=2);
                ui.small("2: один повторный выбор по штрафу очередей предыдущего прохода, не онлайн-перепланирование и не динамическое равновесие.");
                field(
                    ui,
                    "Горизонт, мин",
                    &mut self.settings.common.horizon_minutes,
                    1440..=2880,
                );
                field(
                    ui,
                    "Пассажиров / авто (условно)",
                    &mut self.settings.common.car_occupancy,
                    1..=8,
                );
                field(
                    ui,
                    "Авто / час",
                    &mut self.settings.common.car_capacity_per_hour,
                    1..=10000,
                );
                field(
                    ui,
                    "Пешком / час",
                    &mut self.settings.common.walk_capacity_per_hour,
                    1..=20000,
                );
                field(
                    ui,
                    "Вело / час",
                    &mut self.settings.common.cycle_capacity_per_hour,
                    1..=10000,
                );
                field(
                    ui,
                    "Авто на км (хранилище)",
                    &mut self.settings.common.storage_car_per_km,
                    1..=1000,
                );
                field(
                    ui,
                    "Пешком на км",
                    &mut self.settings.common.storage_walk_per_km,
                    1..=10000,
                );
                field(
                    ui,
                    "Вело на км",
                    &mut self.settings.common.storage_cycle_per_km,
                    1..=4000,
                );
                field(
                    ui,
                    "Макс. подход, м",
                    &mut self.settings.common.connector_m,
                    1..=5000,
                );
                field(
                    ui,
                    "Снимок каждые, мин",
                    &mut self.settings.common.sample_every_minutes,
                    1..=60,
                );
                field(
                    ui,
                    "Лимит маркеров",
                    &mut self.settings.common.max_samples,
                    1..=100000,
                );
                field(ui,"Записываемых трасс (0–10000)",&mut self.settings.common.replay_units,0..=10000);
                ui.small("Выборка стабильных ID; лимит влияет только на представление, не транспортный расчёт.");

            });
            ui.collapsing("A · изменение сети/спроса", |ui| {
                variant_controls(ui, &mut self.settings.a, plan, streets, "a")
            });
            ui.collapsing("B · изменение сети/спроса", |ui| {
                variant_controls(ui, &mut self.settings.b, plan, streets, "b")
            });
            ui.horizontal_wrapped(|ui| {
                if ui.button("Рассчитать Baseline / A / B").clicked() {
                    self.start(
                        plan.residents_input(streets),
                        key,
                        self.settings.clone(),
                        None,
                    );
                }
                if ui.button("Сбросить допущения").clicked() {
                    self.settings = Settings::default();
                }
                if ui.button("Открыть снимок и повторить").clicked() {
                    if let Some(p) = dialog(parent).add_filter("S4 JSON", &["json"]).pick_file() {
                        match load_for_replay(&p) {
                            Ok((f, s)) => {
                                let legacy=f.is_none();
                                self.start(plan.residents_input(streets), key, s, f);
                                if legacy{self.message="Старый S4/1: импорт допущений, пересчёт трасс S4/2 (не сравнение старого хеша)".into();}
                            }
                            Err(e) => self.message = e,
                        }
                    }
                }
            });
        });
        ui.label(&self.message);
        if self.job.is_some() {
            ui.spinner();
        }
        let Some(s) = &self.snapshot else { return };
        let valid = self.key == Some(key);
        if !valid {
            ui.colored_label(
                Color32::LIGHT_RED,
                "Источник изменён. Карта скрыта до пересчёта.",
            );
        }
        if self.settings != s.settings {
            ui.colored_label(Color32::YELLOW, "Показан предыдущий расчёт.");
        }
        let h = ui.heading("Сравнение транспортных сценариев");
        let _ = h;
        if smoke {
            ui.colored_label(
                Color32::LIGHT_RED,
                if private {
                    "QA · ГЕОГРАФИЯ РАЙОНА, УСЛОВНЫЕ ПОЕЗДКИ"
                } else {
                    "QA · СИНТЕТИЧЕСКАЯ СЕТКА, НЕ ГЕОГРАФИЯ РАЙОНА"
                },
            );
        }
        ui.label(format!(
            "{} синтетических жителей · {} уникальных путешественников · {} физических пассажиро-плеч S3",
            s.population,s.distinct_travelers,s.branches[0].original_legs
        ));
        if smoke && valid && self.smoke_frames == 0 {
            self.variant = 2;
            self.metric = 3;
            let rr = &s.branches[2].road;
            self.frame = rr
                .timeline
                .iter()
                .enumerate()
                .max_by_key(|(_, x)| {
                    let tick = f64::from(x.minute) * 60. / f64::from(rr.replay.step_seconds.max(1));
                    (
                        rr.replay
                            .at(tick)
                            .iter()
                            .filter(|m| active_state(m.state) && m.edge_id.is_some())
                            .count(),
                        x.queued_people + x.in_path_people,
                    )
                })
                .map(|(i, _)| i)
                .unwrap_or(0);
            self.tick = rr
                .timeline
                .get(self.frame)
                .map(|x| f64::from(x.minute) * 60. / f64::from(rr.replay.step_seconds.max(1)))
                .unwrap_or(0.);
            if auto_play {
                self.play = true;
                self.speed = 1;
            }
            // Fit a dense cell of actual active replay links, not a decorative route.
            let edge_lookup: BTreeMap<_, _> = s.graph.edges.iter().map(|e| (e.id, e)).collect();
            let mut cells = BTreeMap::<(i64, i64), (u32, i64, i64)>::new();
            for m in rr
                .replay
                .at(self.tick)
                .iter()
                .filter(|m| active_state(m.state))
            {
                if let Some(e) = m.edge_id.and_then(|id| edge_lookup.get(&id)) {
                    let a = &s.graph.nodes[e.from];
                    let b = &s.graph.nodes[e.to];
                    let q = i64::from(m.progress_permille);
                    let x = a.x_mm + (b.x_mm - a.x_mm) * q / 1000;
                    let y = a.y_mm + (b.y_mm - a.y_mm) * q / 1000;
                    let cell = cells
                        .entry((x.div_euclid(1_000_000), y.div_euclid(1_000_000)))
                        .or_default();
                    cell.0 += 1;
                    cell.1 += x;
                    cell.2 += y;
                }
            }
            if let Some((_, (n, x, y))) = cells.into_iter().max_by_key(|(_, v)| v.0) {
                orbit.target.x = x as f32 / n as f32 / 1000.;
                orbit.target.z = y as f32 / n as f32 / 1000.;
                orbit.distance = if private { 3000. } else { 2400. };
                orbit.top = true;
            }
        }

        egui::Grid::new("s4_grid").striped(true).show(ui, |ui| {
            ui.strong("Показатель");
            for n in ["Base", "A", "B"] {
                ui.strong(n);
            }
            ui.end_row();
            let rows: [(&str, fn(&t::Metrics) -> u64); 6] = [
                ("Пассажиро-плечи", |m| m.attempted_people),
                ("Выполнены", |m| m.completed_people),
                ("В очереди", |m| m.queued_people),
                ("В пути", |m| m.in_path_people),
                ("Без маршрута", |m| m.unreachable_people),
                ("Отменены", |m| m.cancelled_people),
            ];
            for (name, get) in rows {
                ui.label(name);
                for b in &s.branches {
                    ui.label(get(&b.road.totals).to_string());
                }
                ui.end_row();
            }
            ui.label("Шаттл: выбрано");
            for b in &s.branches {
                ui.label((b.original_legs - b.road_legs).to_string());
            }
            ui.end_row();
            ui.label("Всего выполнено");
            for b in &s.branches {
                ui.label(
                    (b.road.totals.completed_people
                        + b.shuttle.as_ref().map(|t| t.completed).unwrap_or(0))
                    .to_string(),
                );
            }
            ui.end_row();
            ui.label("Сред. задержка, с");
            for b in &s.branches {
                ui.label(
                    b.road
                        .totals
                        .mean_delay_seconds
                        .map(|v| v.to_string())
                        .unwrap_or("—".into()),
                );
            }
            ui.end_row();
        });
        ui.small("Таблица — дорожные пассажиро-плечи; выбранные для условного шаттла учитываются отдельно. Пределы горизонта: очереди и в пути не считаются завершёнными.");
        let live_heading = ui.heading("Живая модель · воспроизведение");
        if smoke && valid && self.smoke_frames < 3 {
            live_heading.scroll_to_me(Some(egui::Align::TOP));
        }
        if smoke {
            ui.small(if private {
                "QA · реальная геометрия / условные состояния"
            } else {
                "QA · синтетическая геометрия / условные состояния"
            });
        }
        ui.horizontal(|ui| {
            for (i, n) in ["Baseline", "A", "B"].iter().enumerate() {
                if ui.selectable_value(&mut self.variant, i, *n).changed() {
                    self.actor = None;
                }
            }
        });
        let b = &s.branches[self.variant.min(2)];
        let report = &b.road;
        ui.small(format!("Уникальных синтетических путешественников: дорожные {} · шаттл {} (группы могут пересекаться). Автомобильных плеч-единиц: {}",b.road_distinct_travelers,b.shuttle_distinct_travelers,report.by_mode[sim::Mode::Car.index()].attempted_units));
        ui.horizontal_wrapped(|ui| {
            for (i, n) in ["Авто", "Пешком", "Велосипед"].iter().enumerate() {
                ui.selectable_value(&mut self.mode, i, *n);
            }
        });
        ui.horizontal_wrapped(|ui| {
            for (i, n) in [
                "Вместимость (пик)",
                "Накопленное ожидание",
                "Снимок: вместимость",
                "Снимок: очередь",
            ]
            .iter()
            .enumerate()
            {
                ui.selectable_value(&mut self.metric, i, *n);
            }
        });
        ui.horizontal_wrapped(|ui| {
            for (i, n) in ["Авто", "Пешком", "Вело", "Шаттл"].iter().enumerate()
            {
                let mut visible = !self.hidden[i];
                if ui.checkbox(&mut visible, *n).changed() {
                    self.hidden[i] = !visible;
                }
            }
        });
        ui.horizontal_wrapped(|ui| {
            if ui.button("Вписать сеть").clicked() {
                let (lo, hi) = s.graph.nodes.iter().fold(
                    (Vec2::splat(f32::INFINITY), Vec2::splat(f32::NEG_INFINITY)),
                    |(lo, hi), n| {
                        let p = Vec2::new(n.x_mm as f32 / 1000., n.y_mm as f32 / 1000.);
                        (lo.min(p), hi.max(p))
                    },
                );
                let p = (lo + hi) * 0.5;
                orbit.target.x = p.x;
                orbit.target.z = p.y;
                orbit.distance = ((hi - lo).max_element() * 1.7).clamp(100., 600000.);
                orbit.top = true;
            }
            if ui.button("⏮ 00:00").clicked() {
                self.tick = 0.;
                self.play = false;
            }
            if ui
                .button(if self.play {
                    "⏸ Пауза"
                } else {
                    "▶ Пуск"
                })
                .clicked()
            {
                self.play = !self.play;
            }
            egui::ComboBox::from_id_salt("s4_replay_speed")
                .selected_text(format!("{}×", [1, 10, 60, 300, 900][self.speed.min(4)]))
                .show_ui(ui, |ui| {
                    for (i, n) in [1, 10, 60, 300, 900].iter().enumerate() {
                        ui.selectable_value(&mut self.speed, i, format!("{n}×"));
                    }
                });
        });
        let step = f64::from(report.replay.step_seconds.max(1));
        let horizon = f64::from(report.replay.horizon_tick);
        self.tick = self.tick.clamp(0., horizon);
        let mut minute = self.tick * step / 60.;
        if ui
            .add(
                egui::Slider::new(&mut minute, 0.0..=(horizon * step / 60.))
                    .text("мин суток")
                    .fixed_decimals(2),
            )
            .changed()
        {
            self.tick = (minute * 60. / step).clamp(0., horizon);
            self.play = false;
        }
        if self.play {
            self.tick = (self.tick
                + f64::from(ui.ctx().input(|i| i.stable_dt).min(0.1))
                    * [1., 10., 60., 300., 900.][self.speed.min(4)]
                    / step)
                .min(horizon);
            if self.tick >= horizon {
                self.play = false;
            }
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(16));
        }
        let sec = (self.tick * step) as u64;
        ui.strong(format!(
            "{:02}:{:02}:{:02} · воспроизведение расчёта",
            sec / 3600,
            (sec / 60) % 60,
            sec % 60
        ));
        if !report.timeline.is_empty() {
            self.frame = report
                .timeline
                .partition_point(|x| u64::from(x.minute) * 60 <= sec)
                .saturating_sub(1)
                .min(report.timeline.len() - 1);
            let x = &report.timeline[self.frame];
            ui.small(format!("Последний контрольный срез {:02}:{:02}: очередь {} · в пути {} · выполнено {} пассажиро-плеч",x.minute/60,x.minute%60,x.queued_people,x.in_path_people,x.completed_people));
        }
        let markers = report.replay.at(self.tick);
        let live = markers.iter().filter(|m| active_state(m.state)).count();
        let q = markers
            .iter()
            .filter(|m| active_state(m.state) && m.queued)
            .count();
        ui.small("Пустые кольца — абстрактные подходы/выходы у прокси, без вымышленного соединителя. Накопленное ожидание: красный при 5 мин суммарного модельного ожидания на ребре.");
        ui.small(format!("Трассы: {}/{} условных единиц; не записано {}. В моменте выборка: {} активных, {} ждут. Это НЕ все транспортные единицы.",report.replay.selected_units,report.replay.eligible_units,report.replay.omitted_units,live,q));
        if let Some(id) = self.actor {
            if let Some(m) = markers.iter().find(|m| m.id == id) {
                let label = |id| {
                    s.places
                        .iter()
                        .find(|p| p.id == id)
                        .map(|p| p.label.as_str())
                        .unwrap_or("прокси")
                };
                ui.small(format!("{} → {}", label(m.from_place), label(m.to_place)));
                ui.small(format!(
                    "Трасса #{} · {:?} · {:?} · {} пасс.{}",
                    m.id,
                    m.mode,
                    m.state,
                    m.people,
                    if m.queued { " · очередь" } else { "" }
                ));
            } else {
                ui.small(format!("Трасса #{id}: ещё не отправилась или завершена"));
            }
            if ui.button("Снять выбор трассы").clicked() {
                self.actor = None;
            }
        }
        if report.link_times_truncated {
            ui.colored_label(
                Color32::YELLOW,
                "Лимит временных снимков рёбер: отсутствие строки не означает отсутствие потока.",
            );
        }
        if let Some(id) = self.selected {
            if let Some(x) = report
                .links
                .iter()
                .find(|l| l.edge_id == id && l.mode == map_mode(self.mode))
            {
                ui.label(format!(
                    "Ребро {}: вошло {}, вышло {}, пик {}/{}, блокировки {}",
                    id,
                    x.entered_units,
                    x.exited_units,
                    x.peak_units,
                    x.storage_units,
                    x.blocked_ticks
                ));
                if let Some(minute) = report.timeline.get(self.frame).map(|v| v.minute) {
                    if let Some(t) = report.link_times.iter().find(|t| {
                        t.minute == minute && t.edge_id == id && t.mode == map_mode(self.mode)
                    }) {
                        ui.small(format!(
                            "Снимок: внутри {} · готовых к выходу {} · очередь перед входом {}",
                            t.units, t.queue_units, t.source_queue_units
                        ));
                    }
                }

                if let Some(e) = s.graph.edges.iter().find(|e| e.id == id) {
                    ui.small(format!("Коридор {} · ID ребра {}", e.corridor, id));
                    ui.add_enabled_ui(self.job.is_none(), |ui| {
                        if e.cost_ms[sim::Mode::Car.index()].is_some() {
                            ui.horizontal_wrapped(|ui| {
                                if ui.button("Вместимость A").clicked() {
                                    self.settings.a.link_id = id;
                                }
                                if ui.button("Вместимость B").clicked() {
                                    self.settings.b.link_id = id;
                                }
                            });
                        }
                        ui.horizontal_wrapped(|ui| {
                            if ui.button("Закрыть коридор A").clicked() {
                                self.settings.a.closed = e.corridor;
                            }
                            if ui.button("Закрыть коридор B").clicked() {
                                self.settings.b.closed = e.corridor;
                            }
                        });
                    });
                    if ui.button("Показать ребро").clicked() {
                        let a = &s.graph.nodes[e.from];
                        let b = &s.graph.nodes[e.to];
                        orbit.target.x = (a.x_mm + b.x_mm) as f32 / 2000.;
                        orbit.target.z = (a.y_mm + b.y_mm) as f32 / 2000.;
                        orbit.distance = 2000.;
                        orbit.top = true;
                    }
                }
            }
        }
        if let Some(prior) = &report.prior_assignment {
            ui.collapsing("Первый проход назначения пути",|ui|{ui.label(format!("Первый: выполнено {}, задержка {:?} с · итог: {} / {:?} с",prior.totals.completed_people,prior.totals.mean_delay_seconds,report.totals.completed_people,report.totals.mean_delay_seconds));ui.small("Одно ограниченное повторное назначение по предыдущей очереди; не равновесие и не онлайн-реакция.");});
        }
        ui.collapsing(
            "Динамика очереди и незавершённых плеч",
            |ui| {
                let (rect, _) = ui.allocate_exact_size(
                    egui::vec2(ui.available_width().max(100.), 80.),
                    egui::Sense::hover(),
                );
                let max = report
                    .timeline
                    .iter()
                    .map(|x| x.queued_people + x.in_path_people)
                    .max()
                    .unwrap_or(1)
                    .max(1) as f32;
                let p = ui.painter();
                let n = report.timeline.len().max(2) - 1;
                for (i, win) in report.timeline.windows(2).enumerate() {
                    let pt = |j: usize, v: u64| {
                        egui::pos2(
                            rect.left() + rect.width() * j as f32 / n as f32,
                            rect.bottom() - rect.height() * v as f32 / max,
                        )
                    };
                    p.line_segment(
                        [pt(i, win[0].queued_people), pt(i + 1, win[1].queued_people)],
                        egui::Stroke::new(2_f32, Color32::RED),
                    );
                    p.line_segment(
                        [
                            pt(i, win[0].queued_people + win[0].in_path_people),
                            pt(i + 1, win[1].queued_people + win[1].in_path_people),
                        ],
                        egui::Stroke::new(1.5_f32, Color32::LIGHT_BLUE),
                    );
                }
                ui.small("Красный — очередь; синий — очередь + в пути (пассажирские плечи). Карта очереди включает готовые к выходу и ожидающие входа; вместимость — только физически на ребре.");
            },
        );
        ui.collapsing("Режимы и единицы", |ui| {
            for m in sim::Mode::ALL {
                let x = &report.by_mode[m.index()];
                ui.label(format!(
                    "{m:?}: {} пассажиров, {} единиц, выполнено {}, P90 {} с",
                    x.attempted_people,
                    x.attempted_units,
                    x.completed_people,
                    x.p90_travel_seconds
                        .map(|x| x.to_string())
                        .unwrap_or("—".into())
                ));
            }
            ui.small(format!(
                "Перенесено авто → велосипед: {} плеч.",
                b.shifted_cycle
            ));
        });
        if let Some(t) = &b.shuttle {
            ui.collapsing("Условный шаттл (отдельно)",|ui|{ui.label(format!("Выбрано {} плеч",t.selected_leg_indices.len()));let v=serde_json::to_value(t).unwrap_or_default();for(name,key)in[("Попытки","attempted"),("Посадка","boarded"),("Выполнены","completed"),("В пути","in_progress"),("Не обслужены","unserved"),("Нет места","no_seat"),("Нет рейса","no_departure"),("Нет маршрута","no_route"),("Ожидание выше порога","over_wait")]{if let Some(n)=v.get(key){ui.label(format!("{name}: {n}"));}}ui.small(format!("Условные отправления {}, суммарное ожидание {} мин.",t.departures.len(),t.total_wait_min));ui.small("Расписание гипотетическое; очередь дорог не влияет на шаттл. Автобусы не включены в дорожные единицы. Вместимость проверяется на каждом сегменте.");});
        }
        ui.collapsing("Ограничения и источники", |ui| {
            for n in s.notes.iter().chain(report.limitations.iter()) {
                ui.small(n);
            }
            ui.small(format!(
                "Источник {} · спрос {}",
                s.source_fingerprint, s.demand_fingerprint
            ));
        });
        ui.horizontal_wrapped(|ui| {
            if ui.button("Сохранить JSON").clicked() {
                if let Some(p) = dialog(parent)
                    .add_filter("JSON", &["json"])
                    .set_file_name("urbanthat-traffic-s4.json")
                    .save_file()
                {
                    self.message = serde_json::to_vec(s)
                        .map_err(|e| e.to_string())
                        .and_then(|v| save(&p, &v))
                        .map(|_| "Снимок сохранён отдельно".into())
                        .unwrap_or_else(|e| e);
                }
            }
            if ui.button("CSV рёбер").clicked() {
                if let Some(p) = dialog(parent)
                    .add_filter("CSV", &["csv"])
                    .set_file_name("urbanthat-traffic-links.csv")
                    .save_file()
                {
                    self.message = save(&p, &csv(s))
                        .map(|_| "CSV сохранён отдельно".into())
                        .unwrap_or_else(|e| e);
                }
            }
        });
        if smoke && valid {
            self.smoke_frames = self.smoke_frames.saturating_add(1);
            if self.smoke_frames >= 8 {
                if self.smoke_frames == 8 {
                    println!(
                        "S4_LIVE_READY variant={} tick={:.2} sampled={}",
                        self.variant, self.tick, report.replay.selected_units
                    );
                }
                SMOKE_READY.store(true, std::sync::atomic::Ordering::Release);
            } else {
                ui.ctx().request_repaint();
            }
        }
    }
    pub(super) fn draw(
        &mut self,
        ctx: &egui::Context,
        orbit: &Orbit,
        key: Key,
        scene: Option<(&Camera, &GlobalTransform, &ImportState)>,
    ) {
        if self.key != Some(key) {
            return;
        }
        let Some(s) = &self.snapshot else { return };
        let b = &s.branches[self.variant.min(2)];
        let r = &b.road;
        let mode = map_mode(self.mode);
        let minute = r.timeline.get(self.frame).map(|x| x.minute).unwrap_or(0);
        let sec = self.tick * f64::from(r.replay.step_seconds.max(1));
        let screen = ctx.screen_rect();
        let clip = ctx.available_rect();
        let paint = ctx
            .layer_painter(egui::LayerId::background())
            .with_clip_rect(clip);
        let project = |x: i64, y: i64| -> Option<egui::Pos2> {
            let p = Vec2::new(x as f32 / 1000., y as f32 / 1000.);
            if let Some((camera, transform, import)) = scene {
                // Ground-referenced screen overlay: depth/occlusion and deck elevation are
                // not reconstructed by the motion solver.
                let z = import.terrain.height(p, import.origin).unwrap_or(0.);
                camera
                    .world_to_viewport(transform, Vec3::new(p.x, z + 0.6, p.y))
                    .ok()
                    .map(|v| egui::pos2(v.x, v.y))
            } else {
                Some(map_position(screen, orbit, p))
            }
        };
        let pos = |i: usize| {
            let n = &s.graph.nodes[i];
            project(n.x_mm, n.y_mm)
        };
        let times: BTreeMap<_, _> = r
            .link_times
            .iter()
            .filter(|x| x.minute == minute && x.mode == mode)
            .map(|x| (x.edge_id, x))
            .collect();
        if self.edge_indices.len() != s.graph.edges.len() {
            self.edge_indices = s
                .graph
                .edges
                .iter()
                .enumerate()
                .map(|(i, e)| (e.id, i))
                .collect();
        }
        if self.place_indices.len() != s.places.len() {
            self.place_indices = s
                .places
                .iter()
                .enumerate()
                .map(|(i, p)| (p.id, i))
                .collect();
        }
        let edge = |id: u64| {
            self.edge_indices
                .get(&id)
                .and_then(|&i| s.graph.edges.get(i))
        };
        let place_pos = |id: u64| {
            self.place_indices
                .get(&id)
                .and_then(|&i| s.places.get(i))
                .and_then(|p| project(p.x_mm, p.y_mm))
        };

        let edge_pos = |id: u64, progress: f32| -> Option<(egui::Pos2, egui::Vec2)> {
            let e = edge(id)?;
            let a = &s.graph.nodes[e.from];
            let b = &s.graph.nodes[e.to];
            let at = |q: f32| {
                let q = f64::from(q.clamp(0., 1.));
                project(
                    (a.x_mm as f64 + (b.x_mm - a.x_mm) as f64 * q).round() as i64,
                    (a.y_mm as f64 + (b.y_mm - a.y_mm) as f64 * q).round() as i64,
                )
            };
            let q = progress.clamp(0., 1.);
            let p = at(q)?;
            let d = at(q + 0.015)
                .zip(at(q - 0.015))
                .map(|(f, b)| (f - b).normalized())
                .unwrap_or(egui::vec2(1., 0.));
            Some((p, d))
        };
        let mut nearest = None;
        let mut best = 8.;
        let mouse = ctx.input(|i| i.pointer.interact_pos());
        let mut lines = 0usize;
        // prioritise loaded/selected links then inactive context; cap visible geometry
        // (the underlying Atlas remains the actual full map).
        for active in [true, false] {
            for l in r.links.iter().filter(|l| l.mode == mode) {
                let ratio = match self.metric {
                    1 => (l.wait_ticks_sum as f32 * r.config.step_seconds as f32 / 300.).min(1.),
                    2 => times
                        .get(&l.edge_id)
                        .map(|x| x.units as f32 / l.storage_units.max(1) as f32)
                        .unwrap_or(0.)
                        .min(1.),
                    3 => times
                        .get(&l.edge_id)
                        .map(|x| {
                            x.queue_units.saturating_add(x.source_queue_units) as f32
                                / l.storage_units.max(1) as f32
                        })
                        .unwrap_or(0.)
                        .min(1.),
                    _ => (l.peak_units as f32 / l.storage_units.max(1) as f32).min(1.),
                };
                let selected = self.selected == Some(l.edge_id);
                if (ratio > 0. || selected) != active {
                    continue;
                }
                let (Some(a), Some(b)) = (pos(l.from), pos(l.to)) else {
                    continue;
                };
                if !clip.intersects(egui::Rect::from_two_pos(a, b).expand(4.)) {
                    continue;
                }
                if lines >= 6000 && !selected {
                    continue;
                }
                if a.distance(b) < 1.5 && !active {
                    continue;
                }
                lines += 1;
                let ink = if ratio == 0. {
                    Color32::from_rgba_unmultiplied(90, 110, 120, 65)
                } else {
                    Color32::from_rgb((40. + 210. * ratio) as u8, (200. - 145. * ratio) as u8, 65)
                };
                paint.line_segment(
                    [a, b],
                    egui::Stroke::new(if selected { 4_f32 } else { 1.4 + ratio * 2. }, ink),
                );
                if let Some(m) = mouse {
                    let ab = b - a;
                    let d = if ab.length_sq() > 0. {
                        m.distance(a + ab * ((m - a).dot(ab) / ab.length_sq()).clamp(0., 1.))
                    } else {
                        m.distance(a)
                    };
                    if d < best {
                        best = d;
                        nearest = Some(l.edge_id);
                    }
                }
            }
        }
        if let Some(id) = self.actor {
            if let Some(unit) = r.replay.units.iter().find(|u| u.id == id) {
                for span in unit
                    .spans
                    .iter()
                    .filter(|x| x.state == t::ReplayState::Link)
                    .take(1000)
                {
                    if let Some(e) = span.edge_id.and_then(edge) {
                        if let (Some(a), Some(b)) = (pos(e.from), pos(e.to)) {
                            paint.line_segment(
                                [a, b],
                                egui::Stroke::new(3_f32, Color32::from_rgb(30, 125, 235)),
                            );
                        }
                    }
                }
            }
        }
        let mut shown = 0usize;
        let mut cells = BTreeSet::new();
        let mut actor_near = None;
        let mut actor_dist = 12.;
        let markers = r.replay.at(self.tick);
        let mut visible = 0usize;
        for m in markers.iter().filter(|m| active_state(m.state)) {
            let which = match m.mode {
                sim::Mode::Car => 0,
                sim::Mode::Walk => 1,
                sim::Mode::Cycle => 2,
                _ => continue,
            };
            if self.hidden[which] {
                continue;
            }
            let at = match m.state {
                t::ReplayState::Link => m
                    .edge_id
                    .and_then(|id| edge_pos(id, m.progress_permille as f32 / 1000.)),
                t::ReplayState::SourceWaiting => m
                    .edge_id
                    .and_then(|id| edge_pos(id, 0.))
                    .or_else(|| place_pos(m.from_place).map(|p| (p, egui::vec2(1., 0.)))),
                t::ReplayState::Approach => {
                    place_pos(m.from_place).map(|p| (p, egui::vec2(1., 0.)))
                }
                t::ReplayState::Egress => place_pos(m.to_place).map(|p| (p, egui::vec2(1., 0.))),
                _ => None,
            };
            let Some((p, d)) = at else { continue };
            if !clip.contains(p) {
                continue;
            }
            visible += 1;
            if let Some(q) = mouse {
                let dist = q.distance(p);
                if dist < actor_dist {
                    actor_near = Some(m.id);
                    actor_dist = dist;
                }
            }
            let selected = self.actor == Some(m.id);
            let cell = ((p.x / 8.).floor() as i32, (p.y / 8.).floor() as i32);
            if !selected && (shown >= 1200 || !cells.insert(cell)) {
                continue;
            }
            shown += 1;
            if matches!(m.state, t::ReplayState::Approach | t::ReplayState::Egress) {
                paint.circle_stroke(
                    p,
                    4.,
                    egui::Stroke::new(1.5_f32, Color32::from_rgb(125, 135, 145)),
                );
            } else {
                draw_marker(&paint, p, d, which, m.queued, selected);
            }

            if selected {
                paint.text(
                    p + egui::vec2(10., -11.),
                    egui::Align2::LEFT_CENTER,
                    format!("#{} · {}", m.id, m.people),
                    egui::FontId::proportional(11.),
                    Color32::WHITE,
                );
            }
        }
        let mut bus_active = 0usize;
        if !self.hidden[3] {
            if let Some(tr) = &b.shuttle {
                let mut route_edges = BTreeSet::new();
                for span in tr.routes.iter().flat_map(|r| r.spans.iter()) {
                    if route_edges.len() >= 2000 {
                        break;
                    }
                    if route_edges.insert(span.edge_id) {
                        if let Some(e) = edge(span.edge_id) {
                            if let (Some(a), Some(b)) = (pos(e.from), pos(e.to)) {
                                if clip.intersects(egui::Rect::from_two_pos(a, b)) {
                                    paint.line_segment(
                                        [a, b],
                                        egui::Stroke::new(
                                            1.7_f32,
                                            Color32::from_rgba_unmultiplied(235, 178, 32, 170),
                                        ),
                                    );
                                }
                            }
                        }
                    }
                }

                for bus in tr.at(sec / 60.) {
                    let at = match bus.position {
                        t::transit::BusPosition::OnEdge { edge_id, progress } => {
                            edge_pos(edge_id, progress as f32)
                        }
                        t::transit::BusPosition::AtStop { stop_id } => {
                            place_pos(stop_id).map(|p| (p, egui::vec2(1., 0.)))
                        }
                        t::transit::BusPosition::OffNetworkConnector { .. } => None,
                    };
                    bus_active += 1;
                    if let Some((p, d)) = at {
                        if clip.contains(p) {
                            draw_marker(&paint, p, d, 3, false, false);
                        }
                    }
                }
            }
        }
        if !ctx.is_pointer_over_area() && ctx.input(|i| i.pointer.primary_clicked()) {
            if actor_near.is_some() {
                self.actor = actor_near;
            } else {
                self.selected = nearest;
            }
        }
        let secs = sec as u64;
        let rect = egui::Rect::from_min_size(
            clip.left_top() + egui::vec2(8., 8.),
            egui::vec2(
                (clip.width() - 16.).max(120.).min(655.),
                if self.capture_caption.is_empty() {
                    82.
                } else {
                    101.
                },
            ),
        );
        paint.rect_filled(rect, 5., Color32::from_rgba_unmultiplied(19, 29, 38, 225));
        let at = rect.left_top() + egui::vec2(10., 9.);
        paint.text(
            at,
            egui::Align2::LEFT_TOP,
            format!(
                "S4  ·  {:02}:{:02}:{:02}   ·   {}   ·   {:?}",
                secs / 3600,
                (secs / 60) % 60,
                secs % 60,
                ["Baseline", "A", "B"][self.variant.min(2)],
                mode
            ),
            egui::FontId::proportional(17.),
            Color32::WHITE,
        );
        paint.text(
            at + egui::vec2(0., 25.),
            egui::Align2::LEFT_TOP,
            format!(
                "В окне выборка: {} / {}   ·   шаттлы {}   ·   слои {}",
                shown, visible, bus_active, lines
            ),
            egui::FontId::proportional(12.),
            Color32::from_rgb(179, 216, 228),
        );
        paint.text(
            at + egui::vec2(0., 44.),
            egui::Align2::LEFT_TOP,
            if scene.is_some() {
                "Проекция на рельеф; не точная высота и не окклюзия. Условный расчёт."
            } else {
                "Синий авто · бирюзовый пешком · фиолетовый вело · жёлтый шаттл · красный очередь"
            },
            egui::FontId::proportional(11.),
            Color32::from_rgb(200, 223, 230),
        );
        if !self.capture_caption.is_empty() {
            paint.text(
                at + egui::vec2(0., 65.),
                egui::Align2::LEFT_TOP,
                &self.capture_caption,
                egui::FontId::proportional(12.),
                Color32::from_rgb(250, 209, 93),
            );
        }
    }
}
fn map_position(screen: egui::Rect, orbit: &Orbit, p: Vec2) -> egui::Pos2 {
    let v = (p - orbit.target.xz()) * (screen.height() / (orbit.distance.max(0.01) * 0.83));
    screen.center() + egui::vec2(v.x, v.y)
}
fn active_state(state: t::ReplayState) -> bool {
    matches!(
        state,
        t::ReplayState::Link
            | t::ReplayState::SourceWaiting
            | t::ReplayState::Approach
            | t::ReplayState::Egress
    )
}
fn draw_marker(
    paint: &egui::Painter,
    p: egui::Pos2,
    d: egui::Vec2,
    kind: usize,
    queued: bool,
    selected: bool,
) {
    let direction = if d.length_sq() > 0.001 {
        d.normalized()
    } else {
        egui::vec2(1., 0.)
    };
    let right = egui::vec2(-direction.y, direction.x);
    let color = [
        Color32::from_rgb(48, 145, 243),
        Color32::from_rgb(18, 196, 170),
        Color32::from_rgb(163, 100, 239),
        Color32::from_rgb(244, 188, 55),
    ][kind.min(3)];
    let outline = if queued {
        Color32::from_rgb(255, 65, 55)
    } else if selected {
        Color32::WHITE
    } else {
        Color32::from_gray(25)
    };
    if kind == 0 || kind == 3 {
        let (l, w) = if kind == 3 { (9., 4.) } else { (6.5, 3.5) };
        let corners = vec![
            p - direction * l - right * w,
            p + direction * l - right * w,
            p + direction * l + right * w,
            p - direction * l + right * w,
        ];
        paint.add(egui::Shape::convex_polygon(
            corners,
            color,
            egui::Stroke::new(if queued { 2_f32 } else { 1_f32 }, outline),
        ));
        paint.line_segment(
            [
                p + direction * (l * 0.35) - right * (w - 1.),
                p + direction * (l * 0.35) + right * (w - 1.),
            ],
            egui::Stroke::new(1_f32, Color32::WHITE),
        );
    } else if kind == 1 {
        paint.circle_filled(p - direction * 2.7, 2.3, color);
        paint.line_segment(
            [p - direction, p + direction * 3.5],
            egui::Stroke::new(2.5_f32, color),
        );
        paint.line_segment(
            [p + direction * 2., p + direction * 5. + right * 2.2],
            egui::Stroke::new(1.7_f32, color),
        );
        paint.line_segment(
            [p + direction * 2., p + direction * 5. - right * 2.2],
            egui::Stroke::new(1.7_f32, color),
        );
    } else {
        let a = p - direction * 4.;
        let b = p + direction * 4.;
        paint.circle_stroke(a, 2.8, egui::Stroke::new(1.5_f32, color));
        paint.circle_stroke(b, 2.8, egui::Stroke::new(1.5_f32, color));
        paint.line_segment([a, b], egui::Stroke::new(2_f32, outline));
        paint.circle_filled(p, 2., color);
    }
    if queued || selected {
        paint.circle_stroke(
            p,
            if kind == 3 { 11. } else { 9. },
            egui::Stroke::new(1.5_f32, outline),
        );
    }
}

fn map_mode(i: usize) -> sim::Mode {
    [sim::Mode::Car, sim::Mode::Walk, sim::Mode::Cycle][i.min(2)]
}
fn variant_controls(
    ui: &mut egui::Ui,
    v: &mut Variant,
    plan: &Planning,
    streets: &StreetEditor,
    id: &str,
) {
    ui.push_id(id, |ui| {
        field(
            ui,
            "Пропускная способность, %",
            &mut v.capacity_percent,
            1..=200,
        );
        field(
            ui,
            "Свободная скорость S1, % (снижение)",
            &mut v.speed_percent,
            1..=100,
        );
        field(
            ui,
            "Масштаб пиковых отправлений, %",
            &mut v.peak_percent,
            1..=200,
        );
        field(
            ui,
            "Взрослые авто → вело / 1000",
            &mut v.cycle_shift,
            0..=1000,
        );
        corridor(ui, "Закрыть коридор", &mut v.closed, streets);
        ui.horizontal(|ui| {
            ui.label("ID ребра (0=нет)");
            ui.add(egui::DragValue::new(&mut v.link_id));
        });
        field(
            ui,
            "Пропускная способность ребра, авто/ч",
            &mut v.link_capacity,
            0..=10000,
        );
        ui.checkbox(
            &mut v.shuttle.enabled,
            "Условный шаттл (не рейс перевозчика)",
        );
        if v.shuttle.enabled {
            for i in 0..3 {
                egui::ComboBox::from_id_salt(("s4_stops", i))
                    .selected_text(
                        plan.districts
                            .iter()
                            .find(|d| d.id == v.shuttle.stops[i])
                            .map(|d| d.name.as_str())
                            .unwrap_or(["Николаевка", "Крутец", "Канадей"][i]),
                    )
                    .show_ui(ui, |ui| {
                        ui.selectable_value(
                            &mut v.shuttle.stops[i],
                            0,
                            ["Николаевка", "Крутец", "Канадей"][i],
                        );
                        for d in plan
                            .districts
                            .iter()
                            .filter(|d| d.kind == planning::districts::Kind::SettlementPoint)
                        {
                            ui.selectable_value(&mut v.shuttle.stops[i], d.id, &d.name);
                        }
                    });
            }
            field(
                ui,
                "Первое отправление, мин",
                &mut v.shuttle.first,
                0..=1439,
            );
            field(
                ui,
                "Последнее отправление, мин",
                &mut v.shuttle.last,
                0..=1439,
            );
            field(ui, "Интервал, мин", &mut v.shuttle.headway, 1..=240);
            field(ui, "Мест", &mut v.shuttle.seats, 1..=200);
            field(ui, "Макс. ожидание, мин", &mut v.shuttle.max_wait, 1..=360);
            field(ui, "Радиус подхода, м", &mut v.shuttle.catchment, 1..=5000);
            field(ui, "Перенос спроса / 1000", &mut v.shuttle.shift, 0..=1000);
        }
    });
}

fn replay_diagnostic(s: &Snapshot, b: &Branch) -> serde_json::Value {
    let r = &b.road;
    let step = f64::from(r.replay.step_seconds.max(1));
    let tick = r
        .timeline
        .iter()
        .map(|x| f64::from(x.minute) * 60. / step)
        .max_by_key(|t| {
            r.replay
                .at(*t)
                .iter()
                .filter(|m| active_state(m.state) && m.edge_id.is_some())
                .count()
        })
        .unwrap_or(0.);
    let frame = r.replay.at(tick);
    let active = frame
        .iter()
        .filter(|m| active_state(m.state))
        .collect::<Vec<_>>();
    let edges: BTreeMap<_, _> = s.graph.edges.iter().map(|e| (e.id, e)).collect();
    let sample=active.iter().filter_map(|m|{let e=edges.get(&m.edge_id?)?;let a=&s.graph.nodes[e.from];let b=&s.graph.nodes[e.to];let q=i64::from(m.progress_permille);Some(serde_json::json!({"id":m.id,"mode":m.mode,"state":m.state,"edge_id":e.id,"progress_permille":m.progress_permille,"queued":m.queued,"x_mm":a.x_mm+(b.x_mm-a.x_mm)*q/1000,"y_mm":a.y_mm+(b.y_mm-a.y_mm)*q/1000}))}).take(12).collect::<Vec<_>>();
    serde_json::json!({"version":"s4/2","recorded_units":r.replay.selected_units,"total_units":r.replay.eligible_units,"omitted_units":r.replay.omitted_units,"span_count":r.replay.segments_total,"span_limit":r.replay.segment_limit,"query_tick":tick,"query_active":active.len(),"query_queued":active.iter().filter(|m|m.queued).count(),"query_off_network":active.iter().filter(|m|matches!(m.state,t::ReplayState::Approach|t::ReplayState::Egress)).count(),"query_unique_ids":active.iter().map(|m|m.id).collect::<BTreeSet<_>>().len(),"sample_positions":sample,"shuttle_routes":b.shuttle.as_ref().map(|tr|tr.routes.len()).unwrap_or(0)})
}
pub(super) fn check(input: Input) -> Result<serde_json::Value, String> {
    let start = std::time::Instant::now();
    let mut settings = Settings::default();
    // Exercise transit explicitly in QA with three real source anchors (or public grid proxies).
    settings.b.shuttle.enabled = true;
    let settlement = input
        .places
        .iter()
        .filter(|d| d.kind == planning::districts::Kind::SettlementPoint)
        .collect::<Vec<_>>();
    for (i, name) in ["Николаевка", "Крутец", "Канадей"].iter().enumerate() {
        settings.b.shuttle.stops[i] = settlement
            .iter()
            .find(|d| d.name.to_lowercase() == name.to_lowercase())
            .or_else(|| {
                if *name == "Крутец" {
                    settlement.iter().find(|d| d.name == "QA settlement")
                } else {
                    None
                }
            })
            .ok_or("QA: missing stop")?
            .id;
    }
    let s = run(input.clone(), settings.clone())?;
    let solve_ms = start.elapsed().as_millis();
    let fingerprint = sim::fingerprint(&s)?;
    let path = std::env::temp_dir().join(format!(
        "urbanthat-s4-check-{}-{}.json",
        std::process::id(),
        new_id()
    ));
    let bytes = serde_json::to_vec(&s).map_err(|e| e.to_string())?;
    save(&path, &bytes)?;
    if save(&path, &bytes).is_ok() {
        return Err("QA snapshot overwrite was allowed".into());
    }
    let csv_path = path.with_extension("csv");
    let csv_bytes = csv(&s);
    save(&csv_path, &csv_bytes)?;
    let csv_reopened = std::fs::read(&csv_path).map_err(|e| e.to_string());
    let overwrite_refused = save(&csv_path, &csv_bytes).is_err();
    let csv_cleaned = std::fs::remove_file(&csv_path);
    if csv_reopened? != csv_bytes || !overwrite_refused {
        return Err("QA CSV roundtrip/overwrite mismatch".into());
    }
    csv_cleaned.map_err(|e| e.to_string())?;
    let reopened = load(&path).and_then(|v| sim::fingerprint(&v));
    let cleaned = std::fs::remove_file(&path);
    if reopened? != fingerprint {
        return Err("QA snapshot roundtrip mismatch".into());
    }
    cleaned.map_err(|e| e.to_string())?;
    let replay_t = std::time::Instant::now();
    let replay = run(input, settings)?;
    if sim::fingerprint(&replay)? != fingerprint {
        return Err("QA replay mismatch".into());
    }
    let summary = |b: &Branch| serde_json::json!({"original_legs":b.original_legs,"road_legs":b.road_legs,"road_distinct_travelers":b.road_distinct_travelers,"shuttle_distinct_travelers":b.shuttle_distinct_travelers,"shifted_cycle":b.shifted_cycle,"totals":b.road.totals,"by_mode":b.road.by_mode,"link_count":b.road.links.len(),"timeline_rows":b.road.timeline.len(),"sample_rows":b.road.samples.len(),"link_times_rows":b.road.link_times.len(),"link_times_truncated":b.road.link_times_truncated,"shuttle":b.shuttle.as_ref().map(|t|serde_json::to_value(t).unwrap_or_default()),"report_fingerprint":sim::fingerprint(&b.road).unwrap_or_default(),"prior_assignment":b.road.prior_assignment.as_ref().map(|p|&p.totals),"replay_eligible":b.road.replay.eligible_units,"replay_selected":b.road.replay.selected_units,"replay_omitted":b.road.replay.omitted_units,"replay_segments":b.road.replay.segments_total,"replay":replay_diagnostic(&s,b)});
    Ok(
        serde_json::json!({"version":"s4/2","source_fingerprint":s.source_fingerprint,"demand_fingerprint":s.demand_fingerprint,"snapshot_fingerprint":fingerprint,"population":s.population,"distinct_travelers":s.distinct_travelers,"baseline":summary(&s.branches[0]),"a":summary(&s.branches[1]),"b":summary(&s.branches[2]),"replay_exact":true,"snapshot_save_reopen":true,"csv_save_reopen":true,"no_overwrite":true,"snapshot_bytes":bytes.len(),"csv_bytes":csv(&s).len(),"solve_ms":solve_ms,"replay_ms":replay_t.elapsed().as_millis(),"elapsed_ms":start.elapsed().as_millis()}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn map_projection_pan_zoom_and_legacy_settings() {
        let screen = egui::Rect::from_min_size(egui::pos2(0., 0.), egui::vec2(1000., 830.));
        let mut orbit = Orbit {
            yaw: 0.,
            pitch: 1.,
            distance: 1000.,
            target: Vec3::ZERO,
            top: true,
        };
        assert_eq!(map_position(screen, &orbit, Vec2::ZERO), screen.center());
        let p = map_position(screen, &orbit, Vec2::new(100., 0.));
        assert!((p.x - screen.center().x - 100.).abs() < 0.01);
        orbit.distance = 500.;
        assert!(
            (map_position(screen, &orbit, Vec2::new(100., 0.)).x - screen.center().x - 200.).abs()
                < 0.01
        );
        orbit.target.x = 100.;
        assert_eq!(
            map_position(screen, &orbit, Vec2::new(100., 0.)),
            screen.center()
        );
        let settings = Settings::default();
        let path = std::env::temp_dir().join(format!(
            "urbanthat-s4-legacy-{}-{}.json",
            std::process::id(),
            new_id()
        ));
        save(
            &path,
            &serde_json::to_vec(
                &serde_json::json!({"schema":"urbanthat-traffic-s4/1","settings":settings}),
            )
            .unwrap(),
        )
        .unwrap();
        let (expected, loaded) = load_for_replay(&path).unwrap();
        assert!(expected.is_none());
        assert_eq!(loaded, settings);
        std::fs::remove_file(path).unwrap();
    }
    #[test]
    fn scenario_graph_is_immutable_and_closure_conserves() {
        let provenance = provenance("QA", "synthetic", "not observed", true);
        let graph = sim::Graph {
            nodes: vec![
                sim::Node {
                    x_mm: 0,
                    y_mm: 0,
                    layer: 0,
                },
                sim::Node {
                    x_mm: 100_000,
                    y_mm: 0,
                    layer: 0,
                },
            ],
            edges: vec![sim::Edge {
                id: 7,
                corridor: 8,
                from: 0,
                to: 1,
                length_mm: 100_000,
                cost_ms: [Some(120_000), Some(60_000), Some(90_000), None],
            }],
            motor_turn_bans: BTreeSet::new(),
        };
        let a = sim::Place {
            id: 1,
            label: "QA home".into(),
            x_mm: 0,
            y_mm: 0,
            provenance: provenance.clone(),
        };
        let b = sim::Place {
            id: 2,
            label: "QA work".into(),
            x_mm: 100_000,
            y_mm: 0,
            provenance,
        };
        let places = vec![a, b];
        let trips = vec![r::Trip {
            person: 1,
            from: 1,
            to: 2,
            purpose: r::Purpose::Work,
            mode: Some(sim::Mode::Car),
            departure_min: 1,
            arrival_min: 2,
            travel_ms: 60_000,
        }];
        let mut c = t::Config::default();
        c.horizon_minutes = 30;
        let base = branch(
            &graph,
            &places,
            &[],
            &[],
            &trips,
            &c,
            &Variant::default(),
            42,
        )
        .unwrap();
        let mut v = Variant::default();
        v.speed_percent = 50;
        let slow = branch(&graph, &places, &[], &[], &trips, &c, &v, 42).unwrap();
        assert_eq!(base.road.totals.completed_people, 1);
        assert!(slow.road.totals.mean_travel_seconds > base.road.totals.mean_travel_seconds);
        assert_eq!(graph.edges[0].cost_ms[sim::Mode::Car.index()], Some(60_000));
        v.closed = 8;
        c.assignment_passes = 2;
        let closed = branch(&graph, &places, &[], &[], &trips, &c, &v, 42).unwrap();
        assert!(closed.road.prior_assignment.is_some());
        assert_eq!(closed.road.totals.attempted_people, 1);
        assert_eq!(closed.road.totals.unreachable_people, 1);
    }
    #[test]
    fn separate_export_refuses_overwrite() {
        let path = std::env::temp_dir().join(format!(
            "urbanthat-s4-native-{}-{}.csv",
            std::process::id(),
            new_id()
        ));
        save(&path, b"schema,test\n").unwrap();
        assert!(save(&path, b"replacement").is_err());
        assert_eq!(std::fs::read(&path).unwrap(), b"schema,test\n");
        std::fs::remove_file(&path).unwrap();
    }
}

/// Real private source through production S4 calculation and exact same Egui panel,
/// map marker renderer and software map-frame compositor. No desktop/GPU claimed.
pub(super) fn capture_frames(
    plan: &Planning,
    streets: &StreetEditor,
    out: &Path,
) -> Result<serde_json::Value, String> {
    use std::collections::HashMap;
    let start = std::time::Instant::now();
    std::fs::create_dir(out).map_err(|e| format!("Choose a new frame directory: {e}"))?;
    let mut settings = Settings::default();
    settings.b.shuttle.enabled = true;
    settings.common.replay_units = 4000; // visual-only private capture sample cap
    let graph_input = plan.residents_input(streets);
    let s = run(graph_input, settings)?;
    let rr = &s.branches[2].road;
    let step = f64::from(rr.replay.step_seconds.max(1));
    let peak = rr
        .timeline
        .iter()
        .map(|x| f64::from(x.minute) * 60. / step)
        .max_by_key(|tick| {
            rr.replay
                .at(*tick)
                .iter()
                .filter(|m| active_state(m.state) && m.edge_id.is_some())
                .count()
        })
        .unwrap_or(0.);
    let edges: BTreeMap<_, _> = s.graph.edges.iter().map(|e| (e.id, e)).collect();
    let mut cells = BTreeMap::<(i64, i64), (u32, i64, i64)>::new();
    for m in rr.replay.at(peak).iter().filter(|m| active_state(m.state)) {
        if let Some(e) = m.edge_id.and_then(|id| edges.get(&id)) {
            let a = &s.graph.nodes[e.from];
            let b = &s.graph.nodes[e.to];
            let q = i64::from(m.progress_permille);
            let x = a.x_mm + (b.x_mm - a.x_mm) * q / 1000;
            let y = a.y_mm + (b.y_mm - a.y_mm) * q / 1000;
            let v = cells
                .entry((x.div_euclid(1_000_000), y.div_euclid(1_000_000)))
                .or_default();
            v.0 += 1;
            v.1 += x;
            v.2 += y;
        }
    }
    let (_, (n, x, y)) = cells
        .into_iter()
        .max_by_key(|(_, v)| v.0)
        .ok_or("No active real replay sample near peak")?;
    let focus = Vec3::new(x as f32 / n as f32 / 1000., 0., y as f32 / n as f32 / 1000.);
    let (lo, hi) = s.graph.nodes.iter().fold(
        (Vec2::splat(f32::INFINITY), Vec2::splat(f32::NEG_INFINITY)),
        |(lo, hi), n| {
            let p = Vec2::new(n.x_mm as f32 / 1000., n.y_mm as f32 / 1000.);
            (lo.min(p), hi.max(p))
        },
    );
    let c = (lo + hi) * 0.5;
    let mut orbit = Orbit {
        top: true,
        yaw: 0.,
        pitch: 1.,
        distance: ((hi - lo).max_element() * 2.1).clamp(100., 600000.),
        target: Vec3::new(c.x, 0., c.y),
    };
    let bus_plan = s.branches[2].shuttle.as_ref().and_then(|tr| {
        let desired = peak * step / 60. + 5.;
        let mut minutes = (0..120)
            .flat_map(|d| [desired + f64::from(d), desired - f64::from(d)])
            .filter(|v| *v >= 0.);
        minutes.find_map(|minute| {
            tr.at(minute)
                .into_iter()
                .find(|m| matches!(m.position, t::transit::BusPosition::OnEdge { .. }))
                .map(|m| (minute, m.id))
        })
    });
    let key = (1, 1, 1);
    let settings = s.settings.clone();
    let mut panel = Panel {
        settings: settings.clone(),
        snapshot: Some(s),
        key: Some(key),
        message: "Отдельное offscreen воспроизведение · исходный проект не изменён".into(),
        variant: 2,
        mode: 0,
        metric: 3,
        tick: peak,
        speed: 2,
        smoke_frames: 1,
        capture_caption: "OFFSCREEN · район → активный участок · модельный поток".into(),
        ..Default::default()
    };
    let ctx = egui::Context::default();
    ctx.set_visuals(egui::Visuals::dark());
    let size = egui::vec2(1280., 720.);
    let mut textures = HashMap::<egui::TextureId, egui::ColorImage>::new();
    let mut render = |panel: &mut Panel, orbit: &mut Orbit| -> Result<image::RgbImage, String> {
        let result = ctx.run(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                ..Default::default()
            },
            |ctx| {
                egui::SidePanel::right("offscreen_live_controls")
                    .exact_width(390.)
                    .show(ctx, |ui| {
                        ui.strong("OFFSCREEN · native S4 replay");
                        egui::ScrollArea::vertical()
                            .id_salt("simulation_workspace")
                            .show(ui, |ui| {
                                panel.show(
                                    ui,
                                    plan,
                                    streets,
                                    key,
                                    orbit,
                                    None,
                                    settings.resident.clone(),
                                )
                            });
                    });
                let clip = ctx.available_rect();
                let p = ctx
                    .layer_painter(egui::LayerId::background())
                    .with_clip_rect(clip);
                p.rect_filled(clip, 0., Color32::from_rgb(235, 239, 228));
                let screen = ctx.screen_rect();
                let map = |v: Vec2| map_position(screen, orbit, v);
                if plan.boundary.len() > 2 {
                    let path = plan.boundary.iter().copied().map(map).collect::<Vec<_>>();
                    p.add(egui::Shape::closed_line(
                        path,
                        egui::Stroke::new(1.6_f32, Color32::from_rgb(79, 114, 84)),
                    ));
                }
                if let Some(s) = &panel.snapshot {
                    let mut seen = BTreeSet::new();
                    let mut drawn = 0usize;
                    for e in &s.graph.edges {
                        if drawn >= 18000 {
                            break;
                        }
                        if !seen.insert((e.from.min(e.to), e.from.max(e.to))) {
                            continue;
                        }
                        let a = &s.graph.nodes[e.from];
                        let b = &s.graph.nodes[e.to];
                        let (a, b) = (
                            map(Vec2::new(a.x_mm as f32 / 1000., a.y_mm as f32 / 1000.)),
                            map(Vec2::new(b.x_mm as f32 / 1000., b.y_mm as f32 / 1000.)),
                        );
                        if a.distance(b) > 0.8 && clip.intersects(egui::Rect::from_two_pos(a, b)) {
                            p.line_segment(
                                [a, b],
                                egui::Stroke::new(1_f32, Color32::from_rgb(180, 187, 177)),
                            );
                            drawn += 1;
                        }
                    }
                }
                for d in plan
                    .districts
                    .iter()
                    .filter(|d| d.kind == planning::districts::Kind::SettlementPoint)
                {
                    if let Some(pt) = d.points.first() {
                        let pt = map(*pt);
                        if clip.contains(pt) {
                            p.circle_filled(pt, 2.5, Color32::from_rgb(50, 78, 67));
                            p.text(
                                pt + egui::vec2(4., -5.),
                                egui::Align2::LEFT_BOTTOM,
                                &d.name,
                                egui::FontId::proportional(10.),
                                Color32::from_rgb(35, 55, 47),
                            );
                        }
                    }
                }
                panel.draw(ctx, orbit, key, None);
            },
        );
        for (id, delta) in result.textures_delta.set {
            let color = match delta.image {
                egui::ImageData::Color(img) => (*img).clone(),
                egui::ImageData::Font(img) => egui::ColorImage {
                    size: img.size,
                    pixels: img.srgba_pixels(None).collect(),
                },
            };
            if let Some([x, y]) = delta.pos {
                if let Some(full) = textures.get_mut(&id) {
                    for row in 0..color.height() {
                        if y + row < full.height() && x + color.width() <= full.width() {
                            let a = (y + row) * full.width() + x;
                            let b = row * color.width();
                            full.pixels[a..a + color.width()]
                                .copy_from_slice(&color.pixels[b..b + color.width()]);
                        }
                    }
                }
            } else {
                textures.insert(id, color);
            }
        }
        let jobs = ctx.tessellate(result.shapes, result.pixels_per_point);
        let rgb = crate::views::raster(size, &jobs, &textures);
        for id in result.textures_delta.free {
            textures.remove(&id);
        }
        Ok(rgb)
    };
    // Warm up native grid/font layout, then save overview and focused actual replay.
    for _ in 0..4 {
        let _ = render(&mut panel, &mut orbit)?;
    }
    render(&mut panel, &mut orbit)?
        .save(out.join("overview.png"))
        .map_err(|e| e.to_string())?;
    let wide_target = orbit.target;
    let wide_distance = orbit.distance;
    let frame_count = 192u32;
    let fps = 24u32;
    let seconds_per_frame = 2.5;
    let mut shuttle_saved = false;
    for i in 0..frame_count {
        if i >= 120 && bus_plan.is_some() {
            let (minute, id) = bus_plan.unwrap();
            panel.tick =
                ((minute * 60. + f64::from(i - 120) * seconds_per_frame) / step).min(f64::from(
                    panel.snapshot.as_ref().unwrap().branches[2]
                        .road
                        .replay
                        .horizon_tick,
                ));
            let ss = panel.snapshot.as_ref().unwrap();
            if let Some(tr) = ss.branches[2].shuttle.as_ref() {
                if let Some(bus) = tr
                    .at(panel.tick * step / 60.)
                    .into_iter()
                    .find(|m| m.id == id)
                {
                    let point = match bus.position {
                        t::transit::BusPosition::OnEdge { edge_id, progress } => {
                            ss.graph.edges.iter().find(|e| e.id == edge_id).map(|e| {
                                let a = &ss.graph.nodes[e.from];
                                let b = &ss.graph.nodes[e.to];
                                Vec3::new(
                                    (a.x_mm as f64 + (b.x_mm - a.x_mm) as f64 * progress) as f32
                                        / 1000.,
                                    0.,
                                    (a.y_mm as f64 + (b.y_mm - a.y_mm) as f64 * progress) as f32
                                        / 1000.,
                                )
                            })
                        }
                        t::transit::BusPosition::AtStop { stop_id } => {
                            ss.places.iter().find(|p| p.id == stop_id).map(|p| {
                                Vec3::new(p.x_mm as f32 / 1000., 0., p.y_mm as f32 / 1000.)
                            })
                        }
                        _ => None,
                    };
                    if let Some(p) = point {
                        orbit.target = p;
                        orbit.distance = 3400.;
                    }
                }
            }
            panel.capture_caption=format!("OFFSCREEN · отдельный момент {:02}:{:02} · условный шаттл #{} (не дорожная очередь)",minute as u32/60,minute as u32%60,id);
        } else {
            let q = (i as f32 / 30.).clamp(0., 1.);
            let q = q * q * (3. - 2. * q);
            orbit.target = wide_target.lerp(focus, q);
            orbit.distance = (wide_distance.ln() * (1. - q) + 2600_f32.ln() * q).exp();
            panel.tick = (peak + f64::from(i) * seconds_per_frame / step).min(f64::from(
                panel.snapshot.as_ref().unwrap().branches[2]
                    .road
                    .replay
                    .horizon_tick,
            ));
        }
        let img = render(&mut panel, &mut orbit)?;
        if i == 30 {
            img.save(out.join("focused.png"))
                .map_err(|e| e.to_string())?;
        }
        if i == 120 && bus_plan.is_some() {
            img.save(out.join("shuttle.png"))
                .map_err(|e| e.to_string())?;
            shuttle_saved = true;
        }
        img.save(out.join(format!("frame{i:03}.png")))
            .map_err(|e| e.to_string())?;
    }
    let s = panel.snapshot.as_ref().unwrap();
    Ok(
        serde_json::json!({"mode":"offscreen_native_egui_same_replay_draw","frames":frame_count,"fps":fps,"sim_seconds_per_frame":seconds_per_frame,"peak_tick":peak,"focus_active_units":n,"capture_replay_limit":s.settings.common.replay_units,"capture_replay_recorded":s.branches[2].road.replay.selected_units,"shuttle_view":shuttle_saved,"source_fingerprint":s.source_fingerprint,"demand_fingerprint":s.demand_fingerprint,"snapshot_fingerprint":sim::fingerprint(s)?,"elapsed_ms":start.elapsed().as_millis()}),
    )
}
