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
    Ok(Snapshot{schema:"urbanthat-traffic-s4/1".into(),source_fingerprint:sim::fingerprint(&(&base,&places))?,demand_fingerprint:sim::fingerprint(&r)?,population:r.totals.residents,distinct_travelers:legs.iter().map(|t|t.person).collect::<BTreeSet<_>>().len()as u64,graph:base.graph,places,branches:[base_branch,a,b],settings:s,notes:vec![BASIS.into(),"Шаттл — независимое условное расписание по S1 без влияния очередей. Выбранные пассажирские плечи исключены из дорожного спроса, включая неудовлетворённые. Не добавляем автобусы в поток, не моделируем оборот парка.".into(),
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
    if s.schema != "urbanthat-traffic-s4/1" {
        return Err("Неизвестная схема".into());
    }
    Ok(s)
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
    play: bool,
    selected: Option<u64>,
    smoke_frames: u8,
    clock: f32,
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
        let smoke = std::env::args().any(|a| a == "--traffic-ui-smoke");
        if smoke {
            ui.colored_label(
                Color32::LIGHT_RED,
                "QA · СИНТЕТИЧЕСКАЯ СЕТКА, НЕ ГЕОГРАФИЯ РАЙОНА",
            );
            if !plan.dirty
                && !streets.dirty
                && self.job.is_none()
                && self.snapshot.is_none()
                && self.message.is_empty()
            {
                self.start(
                    plan.residents_input(streets),
                    key,
                    self.settings.clone(),
                    None,
                );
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
                        match load(&p).and_then(|s| Ok((sim::fingerprint(&s)?, s.settings))) {
                            Ok((f, s)) => {
                                self.start(plan.residents_input(streets), key, s, Some(f))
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
        if smoke && valid && self.smoke_frames < 3 {
            h.scroll_to_me(Some(egui::Align::TOP));
        }
        if smoke {
            ui.colored_label(
                Color32::LIGHT_RED,
                "QA · СИНТЕТИЧЕСКАЯ СЕТКА, НЕ ГЕОГРАФИЯ РАЙОНА",
            );
        }
        ui.label(format!(
            "{} синтетических жителей · {} уникальных путешественников · {} физических пассажиро-плеч S3",
            s.population,s.distinct_travelers,s.branches[0].original_legs
        ));
        if smoke && valid && self.smoke_frames == 0 {
            self.variant = 0;
            self.metric = 3;
            let rr = &s.branches[0].road;
            let mut marker_counts = BTreeMap::<u32, usize>::new();
            for m in &rr.samples {
                if m.mode == sim::Mode::Car {
                    *marker_counts.entry(m.minute).or_default() += 1;
                }
            }
            self.frame = rr
                .timeline
                .iter()
                .enumerate()
                .max_by_key(|(_, x)| {
                    (
                        marker_counts.get(&x.minute).copied().unwrap_or(0),
                        x.queued_people + x.in_path_people,
                    )
                })
                .map(|(i, _)| i)
                .unwrap_or(0);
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
        ui.horizontal(|ui| {
            for (i, n) in ["Baseline", "A", "B"].iter().enumerate() {
                if ui.selectable_value(&mut self.variant, i, *n).changed() {
                    self.frame = 0;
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
                "Перекрытые такты",
                "Снимок: вместимость",
                "Снимок: очередь",
            ]
            .iter()
            .enumerate()
            {
                ui.selectable_value(&mut self.metric, i, *n);
            }
        });
        if !report.timeline.is_empty() {
            self.frame = self.frame.min(report.timeline.len() - 1);
            ui.horizontal(|ui| {
                if ui
                    .button(if self.play {
                        "Пауза"
                    } else {
                        "▶ Пуск"
                    })
                    .clicked()
                {
                    self.play = !self.play;
                }
                if ui.button("⏮").clicked() {
                    self.frame = 0;
                    self.play = false;
                }
                ui.add(
                    egui::Slider::new(&mut self.frame, 0..=report.timeline.len() - 1)
                        .show_value(false),
                );
            });
            if self.play {
                self.clock += ui.ctx().input(|i| i.stable_dt);
                if self.clock >= 0.18 {
                    self.clock = 0.;
                    self.frame = (self.frame + 1).min(report.timeline.len() - 1);
                    if self.frame == report.timeline.len() - 1 {
                        self.play = false;
                    }
                }
                ui.ctx()
                    .request_repaint_after(std::time::Duration::from_millis(30));
            }
            let x = &report.timeline[self.frame];
            ui.label(format!(
                "{:02}:{:02} · очередь {} · в пути {} · выполнено {}",
                x.minute / 60,
                x.minute % 60,
                x.queued_people,
                x.in_path_people,
                x.completed_people
            ));
            if report.link_times_truncated {
                ui.colored_label(Color32::YELLOW,"Лимит временных снимков рёбер: отсутствующие строки не гарантируют отсутствие потока.");
            }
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
                SMOKE_READY.store(true, std::sync::atomic::Ordering::Release);
            } else {
                ui.ctx().request_repaint();
            }
        }
    }
    pub(super) fn draw(&mut self, ctx: &egui::Context, orbit: &Orbit, key: Key) {
        if self.key != Some(key) {
            return;
        }
        let Some(s) = &self.snapshot else { return };
        let r = &s.branches[self.variant.min(2)].road;
        let mode = map_mode(self.mode);
        let minute = r.timeline.get(self.frame).map(|x| x.minute).unwrap_or(0);
        let screen = ctx.screen_rect();
        let clip = ctx.available_rect();
        let paint = ctx
            .layer_painter(egui::LayerId::background())
            .with_clip_rect(clip);
        let px = screen.height() / (orbit.distance * 0.83);
        let pos = |i: usize| {
            let n = &s.graph.nodes[i];
            let v =
                (Vec2::new(n.x_mm as f32 / 1000., n.y_mm as f32 / 1000.) - orbit.target.xz()) * px;
            screen.center() + egui::vec2(v.x, v.y)
        };
        let times: BTreeMap<_, _> = r
            .link_times
            .iter()
            .filter(|x| x.minute == minute && x.mode == mode)
            .map(|x| (x.edge_id, x))
            .collect();
        let mut nearest = None;
        let mut best = 8.;
        let mouse = ctx.input(|i| i.pointer.interact_pos());
        for l in r.links.iter().filter(|l| l.mode == mode) {
            let (a, b) = (pos(l.from), pos(l.to));
            if !clip.intersects(egui::Rect::from_two_pos(a, b).expand(4.)) {
                continue;
            }
            let ratio = match self.metric {
                1 => (l.blocked_ticks as f32 / 60.).min(1.),
                2 => times
                    .get(&l.edge_id)
                    .map(|x| x.units as f32 / l.storage_units.max(1) as f32)
                    .unwrap_or(0.)
                    .min(1.),
                3 => times
                    .get(&l.edge_id)
                    .map(|x| {
                        (x.queue_units.saturating_add(x.source_queue_units)) as f32
                            / l.storage_units.max(1) as f32
                    })
                    .unwrap_or(0.)
                    .min(1.),
                _ => (l.peak_units as f32 / l.storage_units.max(1) as f32).min(1.),
            };
            let ink = if ratio == 0. {
                Color32::from_rgba_unmultiplied(90, 100, 100, 60)
            } else {
                Color32::from_rgb((50. + 200. * ratio) as u8, (180. - 120. * ratio) as u8, 60)
            };
            paint.line_segment(
                [a, b],
                egui::Stroke::new(
                    if self.selected == Some(l.edge_id) {
                        4_f32
                    } else {
                        1.5 + ratio * 2.
                    },
                    ink,
                ),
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
        let edges: BTreeMap<_, _> = s.graph.edges.iter().map(|e| (e.id, e)).collect();
        for m in r
            .samples
            .iter()
            .filter(|m| m.minute == minute && m.mode == mode)
        {
            if let Some(e) = edges.get(&m.edge_id) {
                let p = pos(e.from).lerp(pos(e.to), m.progress_permille as f32 / 1000.);
                if clip.contains(p) {
                    paint.circle_filled(
                        p,
                        3.,
                        if m.queued {
                            Color32::RED
                        } else {
                            Color32::from_rgb(40, 130, 230)
                        },
                    );
                }
            }
        }
        if !ctx.is_pointer_over_area() && ctx.input(|i| i.pointer.primary_clicked()) {
            self.selected = nearest;
        }
        paint.text(
            clip.left_top() + egui::vec2(12., 14.),
            egui::Align2::LEFT_TOP,
            format!(
                "S4 · условный поток · {:02}:{:02} · {:?}",
                minute / 60,
                minute % 60,
                mode
            ),
            egui::FontId::proportional(14.),
            Color32::from_gray(35),
        );
        paint.text(clip.left_top()+egui::vec2(12.,36.),egui::Align2::LEFT_TOP,"Зелёный→красный: нагрузка. Синие/красные точки: выборка состояний/очереди, не реальные машины.",egui::FontId::proportional(11.),Color32::from_gray(35));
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
    let summary = |b: &Branch| serde_json::json!({"original_legs":b.original_legs,"road_legs":b.road_legs,"road_distinct_travelers":b.road_distinct_travelers,"shuttle_distinct_travelers":b.shuttle_distinct_travelers,"shifted_cycle":b.shifted_cycle,"totals":b.road.totals,"by_mode":b.road.by_mode,"link_count":b.road.links.len(),"timeline_rows":b.road.timeline.len(),"sample_rows":b.road.samples.len(),"link_times_rows":b.road.link_times.len(),"link_times_truncated":b.road.link_times_truncated,"shuttle":b.shuttle.as_ref().map(|t|serde_json::to_value(t).unwrap_or_default()),"report_fingerprint":sim::fingerprint(&b.road).unwrap_or_default(),"prior_assignment":b.road.prior_assignment.as_ref().map(|p|&p.totals)});
    Ok(
        serde_json::json!({"version":"s4/1","source_fingerprint":s.source_fingerprint,"demand_fingerprint":s.demand_fingerprint,"snapshot_fingerprint":fingerprint,"population":s.population,"distinct_travelers":s.distinct_travelers,"baseline":summary(&s.branches[0]),"a":summary(&s.branches[1]),"b":summary(&s.branches[2]),"replay_exact":true,"snapshot_save_reopen":true,"csv_save_reopen":true,"no_overwrite":true,"snapshot_bytes":bytes.len(),"csv_bytes":csv(&s).len(),"solve_ms":solve_ms,"replay_ms":replay_t.elapsed().as_millis(),"elapsed_ms":start.elapsed().as_millis()}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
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
