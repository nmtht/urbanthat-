//! S3 representative-day model for synthetic residents. Never edits the source document.
use super::*;
use sim::residents as r;

const BASIS: &str = "Все жители, семьи, цели, места работы, нагрузка и поездки — синтетические. Это один условный день, не наблюдение за людьми и не ежегодный S0–S2 бюджет. Данные OSM — признаки возможных мест деятельности, не реестр работающих объектов. Шаттл и железнодорожное расписание не моделируются.";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Settings {
    pub(super) population: r::Config,
    source: Config,
    work_capacity: u32,
    school_capacity: u32,
    other_capacity: u32,
    service_extra_a: u32,
    service_extra_b: u32,
    target_b: u64,
    close_a: u64,
    close_b: u64,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            population: r::Config::default(),
            source: Config::default(),
            work_capacity: 40,
            school_capacity: 200,
            other_capacity: 100,
            service_extra_a: 24,
            service_extra_b: 24,
            target_b: u64::MAX,
            close_a: 0,
            close_b: 0,
        }
    }
}

impl Settings {
    pub(super) fn from_model(m: &ProjectInputs) -> Result<Self, String> {
        if let Some(s) = &m.residents_settings {
            let mut s = s.clone();
            s.source = m.access.clone().ok_or("Нет параметров доступа")?;
            s.population = m
                .residents_config
                .clone()
                .ok_or("Нет параметров активности")?;
            return Ok(s);
        }
        Ok(Self {
            population: m
                .residents_config
                .clone()
                .ok_or("Задайте параметры дневной активности в данных проекта")?,
            source: m.access.clone().ok_or("Нет параметров доступа")?,
            work_capacity: m.resident_work_capacity.ok_or("Задайте ёмкость работы")?,
            school_capacity: m
                .resident_school_capacity
                .ok_or("Задайте ёмкость обучения")?,
            other_capacity: m
                .resident_other_capacity
                .ok_or("Задайте ёмкость иных целей")?,
            service_extra_a: m.resident_service_extra_a.ok_or("Задайте сценарий A")?,
            service_extra_b: m.resident_service_extra_b.ok_or("Задайте сценарий B")?,
            target_b: m.resident_target_b.ok_or("Задайте цель B")?,
            close_a: 0,
            close_b: 0,
        })
    }
}
#[derive(Debug, Clone, Serialize, Deserialize)]
struct Snapshot {
    schema: String,
    settings: Settings,
    source_fingerprint: String,
    source_notes: Vec<String>,
    target_a: u64,
    target_b: u64,
    origins: Vec<sim::Origin>,
    destinations: Vec<r::Destination>,
    destinations_a: Vec<r::Destination>,
    destinations_b: Vec<r::Destination>,
    baseline: r::Report,
    a: r::Report,
    b: r::Report,
}

fn assumed_capacity(basis: &str) -> sim::Provenance {
    provenance(
        "S3 · сценарное допущение (не замер)",
        "представительный день проекта",
        basis,
        true,
    )
}
fn destination(mut p: sim::Place, kind: r::Purpose, slots: u32, basis: &str) -> r::Destination {
    // Purpose ID namespace, separate from native object IDs. No invention of addresses.
    let tag = match kind {
        r::Purpose::Work => 0x501,
        r::Purpose::Education => 0x502,
        r::Purpose::Service => 0x503,
        r::Purpose::Other => 0x504,
        _ => 0x505,
    };
    p.id = service_id(p.id, tag);
    r::Destination {
        place: p,
        purpose: kind,
        daily_capacity: slots,
        capacity_basis: assumed_capacity(basis),
    }
}
pub(super) fn place_candidate(d: &planning::districts::Feature) -> bool {
    use planning::districts::Kind;
    if d.kind == Kind::SettlementPoint {
        return true;
    }
    if !matches!(
        d.kind,
        Kind::Facility
            | Kind::FacilityArea
            | Kind::District
            | Kind::LandCover
            | Kind::HeritagePoint
            | Kind::HeritageArea
            | Kind::Park
    ) {
        return false;
    }
    let tag = |k| source_tag(d.source.as_ref(), k);
    let amenity = tag("amenity").unwrap_or("");
    let landuse = tag("landuse").unwrap_or("");
    tag("office").is_some()
        || tag("shop").is_some()
        || tag("industrial").is_some()
        || tag("leisure").is_some()
        || tag("tourism").is_some()
        || matches!(landuse, "industrial" | "farmyard" | "quarry")
        || matches!(
            amenity,
            "school"
                | "college"
                | "university"
                | "hospital"
                | "doctors"
                | "pharmacy"
                | "townhall"
                | "post_office"
                | "bank"
                | "cafe"
                | "marketplace"
                | "library"
                | "police"
                | "community_centre"
                | "place_of_worship"
        )
}
fn candidate_destinations(
    input: &Input,
    b: &sim::Baseline,
    s: &Settings,
) -> Result<Vec<r::Destination>, String> {
    let mut items = vec![];
    for service in &b.services {
        // Capacity is a distinct representative weekday assumption: 250 active days/year.
        let daily = service.annual_slots / 250;
        items.push(destination(service.place.clone(), r::Purpose::Service, daily,
            "S0–S2 условная годовая ёмкость / 250 условных рабочих дней; фактические часы и слоты неизвестны"));
    }
    let model = input.project()?;
    if model.infer_osm_destinations {
        for d in &input.places {
            use planning::districts::Kind;
            if !matches!(
                d.kind,
                Kind::Facility
                    | Kind::FacilityArea
                    | Kind::District
                    | Kind::LandCover
                    | Kind::HeritagePoint
                    | Kind::HeritageArea
                    | Kind::Park
            ) {
                continue;
            }
            let tag = |key| source_tag(d.source.as_ref(), key);
            let amenity = tag("amenity").unwrap_or("");
            let landuse = tag("landuse").unwrap_or("");
            let edu = matches!(amenity, "school" | "college" | "university");
            let work = edu
                || tag("office").is_some()
                || tag("shop").is_some()
                || tag("industrial").is_some()
                || matches!(landuse, "industrial" | "farmyard" | "quarry")
                || matches!(
                    amenity,
                    "hospital"
                        | "doctors"
                        | "pharmacy"
                        | "townhall"
                        | "post_office"
                        | "bank"
                        | "cafe"
                        | "marketplace"
                        | "library"
                        | "police"
                );
            let other = tag("shop").is_some()
                || tag("leisure").is_some()
                || tag("tourism").is_some()
                || matches!(
                    amenity,
                    "cafe"
                        | "library"
                        | "community_centre"
                        | "marketplace"
                        | "place_of_worship"
                        | "bank"
                        | "post_office"
                );
            let basis="Геометрия/тег объекта OSM; центр-прокси, не подтверждение наличия работы, обучения, услуг или действующего расписания";
            if edu {
                items.push(destination(place(d,basis),r::Purpose::Education,s.school_capacity,"Условное число учащихся в день на тег образовательного объекта; возраст/ступень и фактический набор неизвестны"));
            }
            if work {
                items.push(destination(
                place(d, basis),
                r::Purpose::Work,
                s.work_capacity,
                "Условные рабочие места на отмеченный объект; не число рабочих мест по статистике",
            ));
            }
            if other {
                items.push(destination(place(d,basis),r::Purpose::Other,s.other_capacity,"Условная дневная вместимость торговли/культуры/досуга, не наблюдаемая посещаемость"));
            }
        }
    }
    for x in &model.destinations {
        let d = input
            .places
            .iter()
            .find(|d| d.id == x.object_id)
            .ok_or_else(|| format!("Нативный объект цели {} отсутствует", x.object_id))?;
        let mut p = place(d, "Явная цель проекта");
        p.provenance = x.provenance.clone();
        let mut item = destination(p, x.purpose, x.daily_capacity, "Явная ёмкость проекта");
        item.capacity_basis = x.provenance.clone();
        items.push(item);
    }
    items.sort_by_key(|d| d.place.id);
    if items.windows(2).any(|x| x[0].place.id == x[1].place.id) {
        return Err("Коллизия ID целей S3".into());
    }
    Ok(items)
}
fn closures(id: u64) -> BTreeSet<u64> {
    if id == 0 {
        BTreeSet::new()
    } else {
        BTreeSet::from([id])
    }
}
fn run(input: Input, s: Settings) -> Result<Snapshot, String> {
    run_timed(input, s, &mut [0; 4])
}
pub(super) fn traffic_demand(
    input: &Input,
    s: &Settings,
) -> Result<(sim::Baseline, Vec<sim::Place>, r::Report), String> {
    let (baseline, _, _, _, _) = pilot(input, &s.source)?;
    let destinations = candidate_destinations(input, &baseline, s)?;
    let report = r::run(&baseline, &destinations, &s.population, &BTreeSet::new())?;
    report.validate()?;
    let mut places = baseline
        .origins
        .iter()
        .map(|o| o.place.clone())
        .chain(destinations.iter().map(|d| d.place.clone()))
        .collect::<Vec<_>>();
    places.sort_by_key(|p| p.id);
    if places.windows(2).any(|w| w[0].id == w[1].id) {
        return Err("S4: duplicate place ID".into());
    }
    Ok((baseline, places, report))
}
fn run_timed(input: Input, s: Settings, timings: &mut [u128; 4]) -> Result<Snapshot, String> {
    let adapter_t = std::time::Instant::now();
    let (baseline, target, _, mut notes, _) = pilot(&input, &s.source)?;
    // Retain inherited evidence for population, geometry and registry sites, not S2
    // annual scenario metrics, municipal budget, shuttle or sensitivity assumptions.
    notes.retain(|n| {
        !n.starts_with("Альтернативный кандидат:")
            && !n.starts_with("Исходный бюджет старого района")
            && !n.starts_with("Показатели — условные визиты")
    });
    notes.insert(0,"Контекст из S0–S2: только источники исходного населения, мест и сети. Дневная модель S3 не рассчитывает годовой бюджет, шаттл, ж/д расписание или интервалы чувствительности S0–S2.".into());
    let d = candidate_destinations(&input, &baseline, &s)?;
    let origin = baseline
        .origins
        .iter()
        .find(|o| o.place.id == target)
        .ok_or("Нет цели сценария")?;
    let extra = |origin: &sim::Origin, n: u32| {
        let mut dest = d.clone();
        if n > 0 {
            let mut p = origin.place.clone();
            p.label = format!("Сценарная дополнительная услуга · {}", p.label);
            p.id = service_id(p.id, 0x5a1);
            p.provenance =
                assumed_capacity("Гипотетическая точка в центре поселения; не существующий объект");
            dest.push(destination(
                p,
                r::Purpose::Service,
                n,
                "Новые условные дневные слоты",
            ));
        }
        dest.sort_by_key(|x| x.place.id);
        dest
    };
    let target_b = match s.target_b {
        0 => target,
        u64::MAX => baseline
            .origins
            .iter()
            .filter(|o| {
                o.place.id != target
                    && !baseline
                        .services
                        .iter()
                        .any(|f| f.place.x_mm == o.place.x_mm && f.place.y_mm == o.place.y_mm)
            })
            .max_by_key(|o| {
                (
                    o.residents.iter().sum::<u32>(),
                    std::cmp::Reverse(o.place.id),
                )
            })
            .map(|o| o.place.id)
            .ok_or("Нет альтернативной целевой точки")?,
        id => id,
    };
    let other = baseline
        .origins
        .iter()
        .find(|o| o.place.id == target_b)
        .ok_or("Нет цели варианта B")?;
    let da = extra(origin, s.service_extra_a);
    let db = extra(other, s.service_extra_b);
    let a_closed = closures(s.close_a);
    let b_closed = closures(s.close_b);
    for id in a_closed.iter().chain(b_closed.iter()) {
        if !baseline.graph.edges.iter().any(|e| e.corridor == *id) {
            return Err(format!("Коридор {id} отсутствует в графе"));
        }
    }
    // Independent common-seed branches. Reuse identical reports for unchanged scenarios.
    timings[0] = adapter_t.elapsed().as_millis();
    let solve_t = std::time::Instant::now();
    let base = r::run(&baseline, &d, &s.population, &BTreeSet::new())?;
    timings[1] = solve_t.elapsed().as_millis();
    let solve_t = std::time::Instant::now();
    let a = if da == d && a_closed.is_empty() {
        base.clone()
    } else {
        r::run(&baseline, &da, &s.population, &a_closed)?
    };
    timings[2] = solve_t.elapsed().as_millis();
    let solve_t = std::time::Instant::now();
    let b = if db == d && b_closed.is_empty() {
        base.clone()
    } else {
        r::run(&baseline, &db, &s.population, &b_closed)?
    };
    timings[3] = solve_t.elapsed().as_millis();
    if base.people != a.people
        || base.people != b.people
        || base.households != a.households
        || base.households != b.households
    {
        return Err("Варианты не имеют идентичной синтетической популяции".into());
    }
    base.validate()?;
    a.validate()?;
    b.validate()?;
    notes.push(BASIS.into());
    notes.push("Сценарии A/B: новые дневные слоты услуг в выбранных целевых точках и полное условное закрытие выбранного коридора на этот день. Это не запуск событий, CAPEX/OPEX, расписания и бюджетов S0–S2; отдельные дневные эксперименты.".into());
    Ok(Snapshot {
        schema: "urbanthat-residents-s3/1".into(),
        source_fingerprint: sim::fingerprint(&(&baseline, &d))?,
        settings: s,
        source_notes: notes,
        target_a: target,
        target_b,
        origins: baseline.origins,
        destinations: d,
        destinations_a: da,
        destinations_b: db,
        baseline: base,
        a,
        b,
    })
}

const SNAPSHOT_LIMIT: u64 = 256 * 1024 * 1024;
fn save(path: &Path, s: &Snapshot) -> Result<(), String> {
    use std::io::Write;
    let data = serde_json::to_vec(s).map_err(|e| e.to_string())?;
    if data.len() as u64 > SNAPSHOT_LIMIT {
        return Err("Снимок больше 256 МиБ".into());
    }
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|e| format!("Выберите новый JSON: {e}"))?;
    let result = file.write_all(&data).and_then(|_| file.sync_all());
    drop(file);
    if result.is_err() {
        let _ = std::fs::remove_file(path);
    }
    result.map_err(|e| e.to_string())
}
fn load(path: &Path) -> Result<Snapshot, String> {
    use std::io::Read;
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .and_then(|f| f.take(SNAPSHOT_LIMIT + 1).read_to_end(&mut bytes))
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > SNAPSHOT_LIMIT {
        return Err("Снимок больше 256 МиБ".into());
    }
    let s: Snapshot = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
    if s.schema != "urbanthat-residents-s3/1" {
        return Err("Неизвестная схема S3".into());
    }
    Ok(s)
}
type Key = (u64, u64, u64);
#[derive(Default)]
pub(super) struct Panel {
    model_key: Option<(u64, u64)>,
    settings: Settings,
    snapshot: Option<Snapshot>,
    key: Option<Key>,
    job: Option<(Key, Mutex<mpsc::Receiver<Result<Snapshot, String>>>)>,
    message: String,
    variant: usize,
    selected: Option<u64>,
    smoke_frames: u8,
}
impl Panel {
    pub(super) fn settings(&self) -> Settings {
        self.settings.clone()
    }
    fn start(&mut self, input: Input, key: Key, settings: Settings, expected: Option<String>) {
        let (tx, rx) = mpsc::channel();
        self.job = Some((key, Mutex::new(rx)));
        self.message = "Синтетические жители, цепочки и маршруты: расчёт в фоновом потоке…".into();
        std::thread::spawn(move || {
            let result = run(input, settings).and_then(|s| {
                if let Some(e) = expected {
                    if sim::fingerprint(&s)? != e {
                        return Err(
                            "Сохранённый снимок не воспроизводится на текущем источнике/версии"
                                .into(),
                        );
                    }
                }
                Ok(s)
            });
            let _ = tx.send(result);
        });
    }
    fn poll(&mut self, ctx: &egui::Context, key: Key) {
        let ready = self
            .job
            .as_ref()
            .and_then(|(k, rx)| match rx.lock().ok()?.try_recv() {
                Ok(x) => Some((*k, x)),
                Err(mpsc::TryRecvError::Disconnected) => {
                    Some((*k, Err("Поток остановился".into())))
                }
                Err(mpsc::TryRecvError::Empty) => None,
            });
        if let Some((k, result)) = ready {
            self.job = None;
            match result {
                Ok(s) if k == key => {
                    self.settings = s.settings.clone();
                    self.snapshot = Some(s);
                    self.key = Some(key);
                    self.message = "Расчёт завершён. Исходный проект не изменён.".into();
                }
                Ok(_) => {
                    self.message = "Источник изменился во время расчёта; результат отброшен.".into()
                }
                Err(e) => self.message = format!("Ошибка: {e}"),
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
    ) {
        self.poll(ui.ctx(), key);
        ui.heading("Жители и активность · S3");
        ui.small(BASIS);
        if !plan.simulation_configured() {
            ui.colored_label(Color32::LIGHT_RED, "Заполните «Данные проекта».");
            return;
        }
        let model = plan.simulation_inputs.as_ref().unwrap();
        if let Err(e) = Settings::from_model(model) {
            ui.colored_label(Color32::LIGHT_RED, e);
            return;
        }
        ui.label(format!(
            "{} · {} жителей (исходный контроль, активность условная)",
            model.name,
            model
                .origins
                .iter()
                .map(|v| u64::from(v.residents))
                .sum::<u64>()
        ));
        if self.model_key != Some((key.0, plan.simulation_stamp())) {
            self.model_key = Some((key.0, plan.simulation_stamp()));
            self.settings = Settings::from_model(model).unwrap();
        }

        let smoke = std::env::args().any(|a| a == "--residents-ui-smoke");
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
        let busy = self.job.is_some();
        ui.add_enabled_ui(!busy,|ui|{
            ui.horizontal(|ui|{
                ui.label("Seed");
                ui.add(egui::DragValue::new(&mut self.settings.population.seed));
            });
            egui::ComboBox::from_id_salt("res_day").selected_text(day_name(self.settings.population.day)).show_ui(ui,|ui|{
                for day in [r::Day::Monday,r::Day::Tuesday,r::Day::Wednesday,r::Day::Thursday,r::Day::Friday,r::Day::Saturday,r::Day::Sunday]{
                    ui.selectable_value(&mut self.settings.population.day,day,day_name(day));
                }
            });
            ui.collapsing("Синтетические параметры жителей / семей",|ui|{
                ui.small("Веса возраста и размеров домохозяйств нормируются. Не реальные семьи. Состав по полу и именам не моделируется.");
                for (i,label) in ["0–17","18–29","30–64","65+"].iter().enumerate(){
                    field(ui,label,&mut self.settings.population.age_weights[i],0..=10000);
                }
                for i in 0..5{
                    field(ui,&format!("Размер семьи {} чел. (вес)",i+1),&mut self.settings.population.household_weights[i],0..=10000);
                }
                field(ui,"Занятые / 1000",&mut self.settings.population.employed_per_1000,0..=1000);
                field(ui,"Учащиеся / 1000",&mut self.settings.population.student_per_1000,0..=1000);
                field(ui,"Группа с авто, %",&mut self.settings.source.car_percent,0..=100);
                field(ui,"Ограниченная мобильность, %",&mut self.settings.source.limited_percent,0..=100);
                ui.checkbox(&mut self.settings.source.alternative_population,"Альтернативное распределение населения");
            });
            ui.collapsing("Спрос, время и условная вместимость",|ui|{
                field(ui,"Услуги / 1000 жителей за день",&mut self.settings.population.service_per_1000,0..=1000);
                field(ui,"Прочие цели / 1000 жителей за день",&mut self.settings.population.other_per_1000,0..=1000);
                field(ui,"Макс. пешком, мин",&mut self.settings.population.max_walk_minutes,1..=180);
                field(ui,"Макс. в одну сторону, мин",&mut self.settings.population.max_trip_minutes,1..=180);
                field(ui,"Макс. подход к графу, м",&mut self.settings.source.connector_m,1..=5000);
                field(ui,"Рабочих мест / объект",&mut self.settings.work_capacity,0..=10000);
                field(ui,"Учащихся / объект",&mut self.settings.school_capacity,0..=10000);
                field(ui,"Прочие посещения / объект",&mut self.settings.other_capacity,0..=10000);
                field(ui,"Местная услуга, условных слотов/год",&mut self.settings.source.annual_local_slots,0..=1000000);
                field(ui,"Филиал Главный узел, слотов/год",&mut self.settings.source.annual_branch_slots,0..=1000000);
                field(ui,"Главный узел, слотов/год",&mut self.settings.source.annual_hub_slots,0..=1000000);
                ui.small("Дневные медицинские слоты = годовые / 250 условных дней. Ни график работы, ни уровень спроса не измерены.");
            });
            ui.collapsing("Варианты A / B (этот день, одинаковый seed)",|ui|{
                target_choice(ui,"s3_a","A · цель",&mut self.settings.source.target,plan,false);
                target_choice(ui,"s3_b","B · цель",&mut self.settings.target_b,plan,true);
                field(ui,"A: дополнительные слоты/день",&mut self.settings.service_extra_a,0..=10000);
                field(ui,"B: дополнительные слоты/день",&mut self.settings.service_extra_b,0..=10000);
                corridor(ui,"A · закрыть коридор",&mut self.settings.close_a,streets);
                corridor(ui,"B · закрыть коридор",&mut self.settings.close_b,streets);
                ui.small("0 слотов и 0 закрытых коридоров = без вмешательства. Нет расчёта стоимости, времени ввода или расписания шаттла.");
            });
            ui.horizontal_wrapped(|ui|{
                if ui.button("Смоделировать день · Baseline / A / B").clicked(){
                    self.start(plan.residents_input(streets),key,self.settings.clone(),None);
                }
                if ui.button("Сбросить допущения").clicked(){self.settings=Settings::from_model(model).unwrap();}
                if ui.button("Открыть JSON и повторить").clicked(){
                    if let Some(path)=dialog(parent).add_filter("UrbanThat residents S3",&["json"]).pick_file(){
                        match load(&path).and_then(|s|Ok((sim::fingerprint(&s)?,s.settings))){
                            Ok((fingerprint,s))=>self.start(plan.residents_input(streets),key,s,Some(fingerprint)),
                            Err(e)=>self.message=e,
                        }
                    }
                }
            });
        });
        ui.label(&self.message);
        if busy {
            ui.spinner();
        }
        if let Some(s) = &self.snapshot {
            let valid = self.key == Some(key);
            if !valid {
                ui.colored_label(
                    Color32::LIGHT_RED,
                    "Источник изменён. Старый результат скрыт на карте; нужен новый расчёт.",
                );
            }
            if self.settings != s.settings {
                ui.colored_label(
                    Color32::YELLOW,
                    "Параметры изменены; показан предыдущий расчёт.",
                );
            }
            ui.separator();
            // CI capture only: allow grid's first sizing pass, ScrollArea movement,
            // chart layout and Egui compositor to settle. Normal UI is unaffected.
            show_results(
                ui,
                s,
                &mut self.variant,
                &mut self.selected,
                orbit,
                smoke && valid && self.smoke_frames < 3,
            );
            if smoke && valid {
                self.smoke_frames = self.smoke_frames.saturating_add(1);
                if self.smoke_frames >= 8 {
                    SMOKE_READY.store(true, std::sync::atomic::Ordering::Release);
                } else {
                    ui.ctx().request_repaint();
                }
            }
            ui.horizontal_wrapped(|ui| {
                if ui.button("Сохранить отдельный JSON S3").clicked() {
                    if let Some(path) = dialog(parent)
                        .add_filter("JSON", &["json"])
                        .set_file_name("urbanthat-residents-s3.json")
                        .save_file()
                    {
                        self.message = match save(&path, s) {
                            Ok(()) => "Отдельный снимок сохранён; проект не изменён.".into(),
                            Err(e) => e,
                        };
                    }
                }
            });
        }
    }
    pub(super) fn draw(&mut self, ctx: &egui::Context, orbit: &Orbit, key: Key) {
        if self.key != Some(key) {
            return;
        }
        let Some(s) = &self.snapshot else { return };
        draw_map(ctx, orbit, s, &mut self.selected, self.variant);
    }
}
fn day_name(d: r::Day) -> &'static str {
    match d {
        r::Day::Monday => "Понедельник",
        r::Day::Tuesday => "Вторник",
        r::Day::Wednesday => "Среда",
        r::Day::Thursday => "Четверг",
        r::Day::Friday => "Пятница",
        r::Day::Saturday => "Суббота",
        r::Day::Sunday => "Воскресенье",
    }
}
fn target_choice(
    ui: &mut egui::Ui,
    id: &str,
    label: &str,
    value: &mut u64,
    plan: &Planning,
    second: bool,
) {
    ui.label(label);
    egui::ComboBox::from_id_salt(id)
        .selected_text(
            plan.districts
                .iter()
                .find(|d| d.id == *value)
                .map(|d| d.name.as_str())
                .unwrap_or(if *value == u64::MAX {
                    "Макс. вес без точки реестра"
                } else if second {
                    "Как A"
                } else {
                    "Цель проекта"
                }),
        )
        .show_ui(ui, |ui| {
            ui.selectable_value(
                value,
                0,
                if second {
                    "Как A"
                } else {
                    "Цель проекта"
                },
            );
            ui.selectable_value(
                value,
                u64::MAX,
                "Макс. вес без точки в перечне (не дефицит)",
            );
            let ids: BTreeSet<_> = plan
                .simulation_inputs
                .as_ref()
                .into_iter()
                .flat_map(|m| m.origins.iter().map(|r| r.object_id))
                .collect();
            for d in plan.districts.iter().filter(|d| {
                d.kind == planning::districts::Kind::SettlementPoint && ids.contains(&d.id)
            }) {
                ui.selectable_value(value, d.id, &d.name);
            }
        });
}

fn name(p: r::Purpose) -> &'static str {
    match p {
        r::Purpose::Home => "Дом",
        r::Purpose::Work => "Работа",
        r::Purpose::Education => "Учёба",
        r::Purpose::Service => "Услуги",
        r::Purpose::Other => "Прочее",
    }
}
fn mode_name(m: sim::Mode) -> &'static str {
    match m {
        sim::Mode::Walk => "Пешком",
        sim::Mode::Car => "Авто",
        sim::Mode::Cycle => "Велосипед",
        sim::Mode::Rail => "Ж/д",
    }
}
fn reports(s: &Snapshot) -> [&r::Report; 3] {
    [&s.baseline, &s.a, &s.b]
}
fn dests(s: &Snapshot, i: usize) -> &[r::Destination] {
    match i {
        1 => &s.destinations_a,
        2 => &s.destinations_b,
        _ => &s.destinations,
    }
}
fn lookup_label(s: &Snapshot, i: usize, id: u64) -> String {
    s.origins
        .iter()
        .find(|o| o.place.id == id)
        .map(|o| o.place.label.clone())
        .or_else(|| {
            dests(s, i)
                .iter()
                .find(|d| d.place.id == id)
                .map(|d| d.place.label.clone())
        })
        .unwrap_or_else(|| format!("ID {id}"))
}
fn table_row(ui: &mut egui::Ui, label: &str, values: [u64; 3]) {
    ui.label(label);
    for n in values {
        ui.label(n.to_string());
    }
    ui.end_row();
}
fn counts_desc(c: &r::Counts) -> String {
    format!(
        "{} / {} целей · вне маршрута {} · нет места {} · нет цели {} · время {}",
        c.assigned, c.requested, c.no_route, c.capacity, c.no_destination, c.time_budget
    )
}
fn bar_chart(ui: &mut egui::Ui, values: &[u64], hourly: bool) {
    let (rect, hover) = ui.allocate_exact_size(
        egui::vec2(ui.available_width().max(100.), 70.),
        egui::Sense::hover(),
    );
    let max = values.iter().copied().max().unwrap_or(0).max(1) as f32;
    let spacing = rect.width() / values.len().max(1) as f32;
    let painter = ui.painter();
    for (i, &v) in values.iter().enumerate() {
        let x = rect.min.x + spacing * (i as f32 + 0.1);
        let t = rect.max.y - 15. - (rect.height() - 18.) * v as f32 / max;
        painter.rect_filled(
            egui::Rect::from_min_max(
                egui::pos2(x, t),
                egui::pos2(x + spacing * 0.8, rect.max.y - 15.),
            ),
            1.,
            Color32::from_rgb(64, 167, 171),
        );
        if !hourly || i % 4 == 0 {
            let label = if hourly {
                i.to_string()
            } else {
                ["≤5", "≤15", "≤30", "≤60", "≤120", ">120"]
                    .get(i)
                    .unwrap_or(&"")
                    .to_string()
            };
            painter.text(
                egui::pos2(x, rect.max.y - 13.),
                egui::Align2::LEFT_TOP,
                label,
                egui::FontId::proportional(9.),
                ui.visuals().text_color(),
            );
        }
    }
    if let Some(p) = hover.hover_pos() {
        let i = ((p.x - rect.min.x) / spacing).floor().max(0.) as usize;
        if let Some(v) = values.get(i) {
            hover.on_hover_text(format!("{} поездок", v));
        }
    }
}
fn show_results(
    ui: &mut egui::Ui,
    s: &Snapshot,
    variant: &mut usize,
    selected: &mut Option<u64>,
    orbit: &mut Orbit,
    smoke_scroll: bool,
) {
    let rs = reports(s);
    let title = ui.heading("День · сравнение вариантов");
    if smoke_scroll {
        title.scroll_to_me(Some(egui::Align::TOP));
    }
    if std::env::args().any(|a| a == "--residents-ui-smoke") {
        ui.colored_label(
            Color32::LIGHT_RED,
            "QA · СИНТЕТИЧЕСКАЯ СЕТКА, НЕ ГЕОГРАФИЯ РАЙОНА",
        );
    }
    ui.small(format!(
        "A: {} (+{} слотов); B: {} (+{} слотов)",
        lookup_label(s, 0, s.target_a),
        s.settings.service_extra_a,
        lookup_label(s, 0, s.target_b),
        s.settings.service_extra_b
    ));
    ui.label(format!(
        "{} человек · {} домохозяйств",
        rs[0].totals.residents, rs[0].totals.households
    ));
    ui.small(format!(
        "{} • seed {} • {}",
        day_name(s.settings.population.day),
        s.settings.population.seed,
        r::VERSION
    ));
    egui::Grid::new("res_totals").striped(true).show(ui, |ui| {
        ui.strong("Показатель");
        ui.strong("Base");
        ui.strong("A");
        ui.strong("B");
        ui.end_row();
        table_row(ui, "Цели", rs.map(|x| x.totals.requested));
        table_row(ui, "Выполнены", rs.map(|x| x.totals.assigned));
        table_row(ui, "Без маршрута", rs.map(|x| x.totals.no_route));
        table_row(ui, "Нет мест", rs.map(|x| x.totals.capacity));
        table_row(ui, "Нет цели", rs.map(|x| x.totals.no_destination));
        table_row(ui, "Нет времени", rs.map(|x| x.totals.time_budget));
        table_row(ui, "Поездки", rs.map(|x| x.totals.trips));
        table_row(ui, "Совп. точки", rs.map(|x| x.totals.colocated_legs));
    });
    ui.small("Цели = выполненные + неудовлетворённые. Поездки — физические сетевые плечи; совпадающие прокси не означают нулевое реальное время.");
    ui.horizontal(|ui| {
        for (i, t) in ["Baseline", "A", "B"].iter().enumerate() {
            ui.selectable_value(variant, i, *t);
        }
    });
    let v = rs[(*variant).min(2)];
    ui.small(format!(
        "Плечи: попытки {} · выполнено {} · отменено {} · в пути/очереди {} (нет S4)",
        v.attempted_legs, v.completed_legs, v.cancelled_legs, v.queued_or_in_path
    ));
    ui.label("Отправления по часу");
    bar_chart(ui, &v.departures_by_hour, true);
    ui.small("Длительность одного сетевого плеча, мин");
    bar_chart(ui, &v.travel_histogram, false);
    ui.horizontal_wrapped(|ui| {
        if ui.button("Весь район").clicked() {
            let (lo, hi) = s.origins.iter().fold(
                (Vec2::splat(f32::INFINITY), Vec2::splat(f32::NEG_INFINITY)),
                |(lo, hi), o| {
                    let p = Vec2::new(o.place.x_mm as f32 / 1000., o.place.y_mm as f32 / 1000.);
                    (lo.min(p), hi.max(p))
                },
            );
            let t = (lo + hi) * 0.5;
            orbit.target.x = t.x;
            orbit.target.z = t.y;
            orbit.distance = (hi - lo).max_element() * 1.7;
            orbit.top = true;
        }
        egui::ComboBox::from_id_salt("res_origin")
            .selected_text(
                selected
                    .map(|id| lookup_label(s, *variant, id))
                    .unwrap_or("Все поселения".into()),
            )
            .show_ui(ui, |ui| {
                ui.selectable_value(selected, None, "Все поселения");
                for o in &s.origins {
                    ui.selectable_value(selected, Some(o.place.id), &o.place.label);
                }
            });
    });
    if let Some(o) = selected.and_then(|id| s.origins.iter().find(|o| o.place.id == id)) {
        ui.strong(&o.place.label);
        for (i, x) in rs.iter().enumerate() {
            if let Some(c) = x.by_origin.iter().find(|c| c.id == o.place.id) {
                ui.small(format!(
                    "{}: {}",
                    ["Base", "A", "B"][i],
                    counts_desc(&c.counts)
                ));
            }
        }
        if ui.button("Показать поселение").clicked() {
            orbit.target.x = o.place.x_mm as f32 / 1000.;
            orbit.target.z = o.place.y_mm as f32 / 1000.;
            orbit.distance = 5000.;
            orbit.top = true;
        }
    }
    ui.collapsing(
        "Домохозяйства / возраст / деятельность",
        |ui| {
            ui.small(format!("Домохозяйства без установленного взрослого/опекуна: {} (синтетическая неопределённость)",v.households_supervision_unresolved));
        for (i, n) in v.household_sizes.iter().enumerate() {
                ui.label(format!("{} чел. · {} домохозяйств", i + 1, n));
            }
            for (label, n) in ["0–17", "18–29", "30–64", "65+"].iter().zip(v.age_counts) {
                ui.label(format!("{label}: {n}"));
            }
            for (label, n) in ["Занятые", "Учащиеся", "Прочие"].iter().zip(v.role_counts)
            {
                ui.label(format!("{label}: {n}"));
            }
            for (i, label) in ["0–17", "18–29", "30–64", "65+"].iter().enumerate() {
                ui.small(format!("{label}: {}", counts_desc(&v.by_age[i])));
            }
        },
    );
    ui.collapsing("Цели и нехватка ресурсов",|ui|{
        for p in r::Purpose::ALL.into_iter().filter(|p|*p!=r::Purpose::Home){
            ui.strong(name(p));
            ui.small(counts_desc(&v.by_purpose[p as usize]));
        }
        for(i,n)in["С авто","Без авто","Огр. мобильность"].iter().enumerate(){
            ui.strong(*n);
            ui.small(counts_desc(&v.by_group[i]));
        }
        for m in sim::Mode::ALL{ui.label(format!("{}: {} плеч",mode_name(m),v.by_mode[m.index()]));}
        ui.small("Ж/д и неподтверждённое общественное сообщение исключены из дневного моделирования; отсутствие поездок не означает отсутствие транспорта.");
        for p in r::Purpose::ALL.into_iter().filter(|p|*p!=r::Purpose::Home){
            let n=v.destination_usage.iter().filter(|d|d.purpose==p).count();
            let (used,cap)=v.destination_usage.iter().filter(|d|d.purpose==p).fold((0u64,0u64),|(a,b),d|(a+u64::from(d.used),b+u64::from(d.capacity)));
            ui.label(format!("{}: {} прокси · {}/{} слотов",name(p),n,used,cap));
        }
    });
    ui.collapsing(
        "OD по часу · крупнейшие потоки (не маршруты)",
        |ui| {
            let mut od =
                v.od.iter()
                    .filter(|d| selected.is_none_or(|id| d.from == id || d.to == id))
                    .collect::<Vec<_>>();
            od.sort_by_key(|d| std::cmp::Reverse(d.trips));
            for d in od.into_iter().take(12) {
                ui.small(format!(
                    "{} → {} · {:02}:00 · {} · {} · {}",
                    lookup_label(s, *variant, d.from),
                    lookup_label(s, *variant, d.to),
                    d.hour,
                    name(d.purpose),
                    mode_name(d.mode),
                    d.trips
                ));
            }
        },
    );
    ui.collapsing(
        "Пример синтетического дня (не реальные люди)",
        |ui| {
            let sample = v
                .people
                .iter()
                .find(|p| selected.is_none_or(|id| p.home == id));
            if let Some(p) = sample {
                ui.label(format!(
                    "Синтетический ID {} · домохозяйство {}",
                    p.id, p.household
                ));
                for a in v.activities.iter().filter(|a| a.person == p.id) {
                    ui.small(format!(
                        "{:02}:{:02}–{:02}:{:02} · {} · {}",
                        a.start_min / 60,
                        a.start_min % 60,
                        a.end_min / 60,
                        a.end_min % 60,
                        name(a.purpose),
                        lookup_label(s, *variant, a.place)
                    ));
                }
                for t in v.trips.iter().filter(|t| t.person == p.id) {
                    ui.small(format!(
                        "{:02}:{:02} · {} → {} · {}",
                        t.departure_min / 60,
                        t.departure_min % 60,
                        lookup_label(s, *variant, t.from),
                        lookup_label(s, *variant, t.to),
                        t.mode.map(mode_name).unwrap_or("совп. прокси")
                    ));
                }
            }
        },
    );
    ui.collapsing(
        "Происхождение данных и ограничения",
        |ui| {
            ui.small(format!("Снимок: {}", s.source_fingerprint));
            ui.small(format!("Входы: {}", v.input_fingerprint));
            for p in &v.config.provenance {
                ui.small(format!("{} · {} · {}", p.source, p.vintage, p.basis));
            }
            for n in s.source_notes.iter().chain(&v.limitations) {
                ui.small(n);
            }
        },
    );
}
fn draw_map(
    ctx: &egui::Context,
    orbit: &Orbit,
    s: &Snapshot,
    selected: &mut Option<u64>,
    variant: usize,
) {
    // Keep the actual geometry intact; circles encode settlement totals, lines show aggregate OD,
    // not imagined individual positions or exact route trajectories.
    let screen = ctx.screen_rect();
    let clip = ctx.available_rect();
    let painter = ctx
        .layer_painter(egui::LayerId::background())
        .with_clip_rect(clip);
    let px = screen.height() / (orbit.distance * 0.83);
    let position = |p: &sim::Place| {
        let v = (Vec2::new(p.x_mm as f32 / 1000., p.y_mm as f32 / 1000.) - orbit.target.xz()) * px;
        screen.center() + egui::vec2(v.x, v.y)
    };
    let report = reports(s)[variant.min(2)];
    let places: BTreeMap<_, _> = s
        .origins
        .iter()
        .map(|o| (o.place.id, &o.place))
        .chain(dests(s, variant).iter().map(|d| (d.place.id, &d.place)))
        .collect();
    if let Some(id) = *selected {
        let mut flows = BTreeMap::<(u64, u64), u64>::new();
        for d in &report.od {
            if d.from == id || d.to == id {
                *flows.entry((d.from, d.to)).or_default() += d.trips;
            }
        }
        let mut flows = flows.into_iter().collect::<Vec<_>>();
        flows.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
        for ((a, b), n) in flows.into_iter().take(30) {
            if let (Some(a), Some(b)) = (places.get(&a), places.get(&b)) {
                painter.line_segment(
                    [position(a), position(b)],
                    egui::Stroke::new(
                        (n as f32).sqrt().min(5.).max(1.),
                        Color32::from_rgba_unmultiplied(58, 148, 176, 120),
                    ),
                );
            }
        }
    }
    let mut nearest = None;
    let mut best = 12.;
    let pointer = ctx.input(|i| i.pointer.interact_pos());
    for o in &s.origins {
        let p = position(&o.place);
        if !clip.contains(p) {
            continue;
        }
        if let Some(c) = report.by_origin.iter().find(|x| x.id == o.place.id) {
            let c = &c.counts;
            let n = if c.requested > 0 {
                c.assigned as f32 / c.requested as f32
            } else {
                0.
            };
            let radius = 4. + (c.residents as f32).sqrt().min(14.);
            let ink = if c.requested == 0 {
                Color32::GRAY
            } else {
                Color32::from_rgb((220. * (1. - n) + 20.) as u8, (80. + 120. * n) as u8, 95)
            };
            painter.circle_filled(p, radius, ink);
            painter.circle_stroke(
                p,
                radius,
                egui::Stroke::new(
                    if *selected == Some(o.place.id) {
                        2.5_f32
                    } else {
                        1_f32
                    },
                    Color32::from_gray(35),
                ),
            );
            if *selected == Some(o.place.id) {
                painter.text(
                    p + egui::vec2(radius + 2., 0.),
                    egui::Align2::LEFT_CENTER,
                    &o.place.label,
                    egui::FontId::proportional(11.),
                    Color32::from_gray(25),
                );
            }
            if let Some(v) = pointer {
                let d = v.distance(p);
                if d < best {
                    best = d;
                    nearest = Some(o.place.id);
                }
            }
        }
    }
    if !ctx.is_pointer_over_area() && ctx.input(|i| i.pointer.primary_clicked()) {
        *selected = nearest;
    }
    painter.text(
        clip.left_top() + egui::vec2(12., 16.),
        egui::Align2::LEFT_TOP,
        "S3 · синтетические жители · зелёный: больше выполненных целей",
        egui::FontId::proportional(14.),
        Color32::from_gray(35),
    );
    painter.text(
        clip.left_top() + egui::vec2(12., 38.),
        egui::Align2::LEFT_TOP,
        "Размер круга: население. Выберите центр: условные OD-связи (не траектории).",
        egui::FontId::proportional(12.),
        Color32::from_gray(35),
    );
}

// Headless diagnostics use exactly the same adapter and solver as the native workspace.
pub(super) fn check(input: Input) -> Result<serde_json::Value, String> {
    let t = std::time::Instant::now();
    let settings = Settings::from_model(input.project()?)?;
    let mut timings = [0; 4];
    let s = run_timed(input.clone(), settings.clone(), &mut timings)?;
    let solve_ms = t.elapsed().as_millis();
    // QA-only separate temp snapshot, with exclusive creation and deletion after
    // checked readback. No mutation of the .urbanthat model.
    let path = std::env::temp_dir().join(format!(
        "urbanthat-s3-check-{}-{}.json",
        std::process::id(),
        new_id()
    ));
    save(&path, &s)?;
    let reopened = (|| -> Result<u64, String> {
        let size = std::fs::metadata(&path).map_err(|e| e.to_string())?.len();
        let loaded = load(&path)?;
        if sim::fingerprint(&s)? != sim::fingerprint(&loaded)? {
            return Err("Снимок не воспроизвёлся после записи и чтения".into());
        }
        Ok(size)
    })();
    let cleaned = std::fs::remove_file(&path);
    let snapshot_bytes = reopened?;
    cleaned.map_err(|e| e.to_string())?;
    let replay_t = std::time::Instant::now();
    let replay = run(input.clone(), settings.clone())?;
    let fp = sim::fingerprint(&s)?;
    let replay_exact = sim::fingerprint(&replay)? == fp;
    if !replay_exact {
        return Err("Разные снимки при повторном расчёте".into());
    }
    let replay_ms = replay_t.elapsed().as_millis();
    drop(replay);
    let mut weekend_settings = settings;
    weekend_settings.population.day = r::Day::Sunday;
    // Weekend control only baseline. Avoid unnecessary branch runs.
    weekend_settings.service_extra_a = 0;
    weekend_settings.service_extra_b = 0;
    weekend_settings.target_b = 0;
    let weekend = run(input, weekend_settings)?;
    if s.baseline.people != weekend.baseline.people {
        return Err("День недели изменил состав популяции".into());
    }
    let summary = |v: &r::Report| {
        serde_json::json!({
            "totals":v.totals,"age_counts":v.age_counts,"role_counts":v.role_counts,"household_sizes":v.household_sizes,
            "by_group":v.by_group,"by_age":v.by_age,"by_role":v.by_role,"by_purpose":v.by_purpose,
            "by_mode":v.by_mode,"departures_by_hour":v.departures_by_hour,"travel_histogram":v.travel_histogram,
            "od_rows":v.od.len(),"od_trips":v.od.iter().map(|d|d.trips).sum::<u64>(),"activities":v.activities.len(),"attempted_legs":v.attempted_legs,"completed_legs":v.completed_legs,"cancelled_legs":v.cancelled_legs,"queued_or_in_path":v.queued_or_in_path,"households_supervision_unresolved":v.households_supervision_unresolved,
            "input_fingerprint":v.input_fingerprint,
            "population_fingerprint":sim::fingerprint(&(&v.people,&v.households)).unwrap_or_default(),
            "destinations":v.destination_usage.len(),"destination_by_purpose":r::Purpose::ALL.map(|purpose|{
            let sites=v.destination_usage.iter().filter(|d|d.purpose==purpose).collect::<Vec<_>>();
            serde_json::json!({"purpose":purpose,"count":sites.len(),"capacity":sites.iter().map(|d|u64::from(d.capacity)).sum::<u64>(),"used":sites.iter().map(|d|u64::from(d.used)).sum::<u64>()})
        }),"route_cache_pairs":v.route_cache_pairs,
        })
    };
    Ok(serde_json::json!({
        "version":r::VERSION,"source_fingerprint":s.source_fingerprint,"snapshot_fingerprint":fp,
        "population":s.baseline.totals.residents,"households":s.baseline.totals.households,"origins":s.origins.len(),
        "target_a":lookup_label(&s,0,s.target_a),"target_b":lookup_label(&s,0,s.target_b),
        "replay_exact":replay_exact,"conservation":true,"common_population":true,"snapshot_save_reopen":true,"snapshot_bytes":snapshot_bytes,
        "baseline":summary(&s.baseline),"a":summary(&s.a),"b":summary(&s.b),"weekend":summary(&weekend.baseline),
        "solve_ms":solve_ms,"adapter_ms":timings[0],"baseline_ms":timings[1],"scenario_a_ms":timings[2],"scenario_b_ms":timings[3],"replay_ms":replay_ms,"elapsed_ms":t.elapsed().as_millis(),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn native_source_filter_and_stale_stamp_include_school_not_unrelated_zone() {
        use planning::districts::{Feature, Kind};
        let mut plan = Planning::default();
        let mut streets = StreetEditor::default();
        seed_smoke(&mut plan, &mut streets);
        let base_s2 = plan.simulation_input(&streets).places.len();
        let base_s3 = plan.residents_input(&streets).places.len();
        let s2 = plan.simulation_stamp();
        let before = plan.residents_stamp();
        let mut school = Feature::new(Kind::Facility, vec![Vec2::new(10., 20.)], "School".into());
        school.source = Some(ObjectSource {
            provider: "OSM".into(),
            reference: "https://www.openstreetmap.org/node/1".into(),
            attributes: BTreeMap::from([("amenity".into(), "school".into())]),
            height_basis: String::new(),
        });
        assert!(place_candidate(&school));
        plan.districts.push(school);
        assert_eq!(s2, plan.simulation_stamp());
        assert_ne!(before, plan.residents_stamp());
        assert_eq!(plan.simulation_input(&streets).places.len(), base_s2);
        assert_eq!(plan.residents_input(&streets).places.len(), base_s3 + 1);
        let updated = plan.residents_stamp();
        plan.districts.last_mut().unwrap().points[0].x += 100.;
        assert_ne!(updated, plan.residents_stamp());
        let changed = plan.residents_stamp();
        plan.districts
            .last_mut()
            .unwrap()
            .source
            .as_mut()
            .unwrap()
            .attributes
            .insert("amenity".into(), "kindergarten".into());
        assert_ne!(changed, plan.residents_stamp());
        assert_eq!(plan.residents_input(&streets).places.len(), base_s3);
    }
    #[test]
    fn snapshot_roundtrip_and_no_overwrite() {
        let s = run(
            fixture_input(),
            Settings::from_model(fixture_input().project().unwrap()).unwrap(),
        )
        .unwrap();
        let path = std::env::temp_dir().join(format!(
            "urbanthat_s3_{}_{}.json",
            std::process::id(),
            new_id()
        ));
        save(&path, &s).unwrap();
        let restored = load(&path).unwrap();
        assert_eq!(
            sim::fingerprint(&s).unwrap(),
            sim::fingerprint(&restored).unwrap()
        );
        assert!(save(&path, &s).is_err());
        assert_eq!(s.baseline.people, s.a.people);
        assert_eq!(s.baseline.people, s.b.people);
        std::fs::remove_file(path).unwrap();
    }
}

impl Panel {
    pub(super) fn save_to_model(&self, m: &mut ProjectInputs) {
        m.residents_config = Some(self.settings.population.clone());
        m.access = Some(self.settings.source.clone());
        m.residents_settings = Some(self.settings.clone());
    }
}

impl Settings {
    pub(super) fn apply_common(&self, m: &mut ProjectInputs) {
        m.residents_config = Some(self.population.clone());
        m.access = Some(self.source.clone());
        m.residents_settings = Some(self.clone());
    }
}
