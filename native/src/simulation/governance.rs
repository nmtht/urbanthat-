//! S6 governance experiments: immutable regional source; independent fiscal/phase book.
use super::*;
use sim::{economy as e, governance as g, traffic as t};
const LIMIT: u64 = 32 * 1024 * 1024;
const DISCLAIMER:&str="Только условные сценарии, не правовые акты, сметы или утверждённые расходы. Реальные документы и бюджет read-only. Решения не меняют исходную геометрию; полномочия/согласования, штат, фактическое выполнение неизвестны.";
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Settings {
    book: g::Book,
    date: u32,
    traffic: bool,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            book: g::Book::default(),
            date: 20270701,
            traffic: false,
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct TrafficSummary {
    source: String,
    demand: String,
    people: u64,
    legs: u64,
    metrics: [t::Metrics; 3],
    by_mode: [[t::Metrics; 4]; 3],
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Snapshot {
    schema: String,
    settings: Settings,
    source_fingerprint: String,
    context: g::Context,
    ledger: g::Plan,
    active: [g::Active; 2],
    economy: [e::Report; 3],
    access: [sim::Report; 3],
    traffic: Option<TrafficSummary>,
    evidence: serde_json::Value,
    notes: Vec<String>,
}
fn known_settlements(input: &Input) -> BTreeSet<u64> {
    let known: BTreeSet<_> = census().iter().map(|r| r.osm).collect();
    input
        .places
        .iter()
        .filter(|d| {
            d.kind == planning::districts::Kind::SettlementPoint
                && source_tag(d.source.as_ref(), "osm_id")
                    .and_then(|x| x.parse::<u64>().ok())
                    .is_some_and(|id| known.contains(&id))
        })
        .map(|d| d.id)
        .collect()
}
fn native_context(plan: &Planning, streets: &StreetEditor) -> g::Context {
    let known: BTreeSet<_> = census().iter().map(|r| r.osm).collect();
    let settlements = plan
        .districts
        .iter()
        .filter(|d| {
            d.kind == planning::districts::Kind::SettlementPoint
                && source_tag(d.source.as_ref(), "osm_id")
                    .and_then(|x| x.parse::<u64>().ok())
                    .is_some_and(|id| known.contains(&id))
        })
        .map(|d| d.id)
        .collect();
    g::Context {
        settlements,
        roads: streets.streets.iter().map(|s| s.id).collect(),
        phases: plan.phases.clone(),
    }
}
fn base_access(input: &Input) -> Result<(sim::Baseline, u64), String> {
    let c = Config {
        horizon_days: 365,
        budget: 0,
        target: u64::MAX,
        ..Default::default()
    };
    pilot(input, &c).map(|(b, target, _, _, _)| (b, target))
}
fn actual_context(input: &Input, b: &sim::Baseline, phases: &sim::phases::Book) -> g::Context {
    let native: BTreeSet<_> = input.streets.iter().map(|s| s.id).collect();
    let roads = b
        .graph
        .edges
        .iter()
        .map(|e| e.corridor)
        .filter(|id| native.contains(id))
        .collect();
    g::Context {
        settlements: known_settlements(input),
        roads,
        phases: phases.clone(),
    }
}
fn policy(id: u64, name: &str, branch: g::Branch, scope: g::Scope, effect: g::Effect) -> g::Policy {
    g::Policy{id,name:name.into(),enabled:true,branch,scope,effect,priority:50,start:20270101,end:Some(20300101),phase:None,depends_on:vec![],setup_capex_rub:0,annual_capex_rub:0,annual_opex_rub:0,authority_assumption:"Условное финансирование и необходимые согласования компетентных органов; не получены".into(),provenance:provenance("S6 · редактируемый гипотетический сценарий","постоянные рубли 2025","Условные параметры, не правовой акт, фактические полномочия или подтверждённая стоимость",true)}
}
fn demo(input: &Input, phases: &sim::phases::Book, traffic: bool) -> Result<Settings, String> {
    let (base, target) = base_access(input)?;
    let c = actual_context(input, &base, phases);
    let mut lengths = BTreeMap::<u64, u64>::new();
    for edge in &base.graph.edges {
        if c.roads.contains(&edge.corridor) {
            *lengths.entry(edge.corridor).or_default() += edge.length_mm;
        }
    }
    let road = lengths
        .into_iter()
        .max_by_key(|&(id, n)| (n, std::cmp::Reverse(id)))
        .ok_or("Нет нативного коридора для условного стресс-теста")?
        .0;
    let mut housing = policy(
        1,
        "A · дополнительные условные единицы жилья",
        g::Branch::A,
        g::Scope::District,
        g::Effect::Housing { units_per_year: 2 },
    );
    housing.priority = 90;
    housing.annual_capex_rub = 5_000_000;
    housing.annual_opex_rub = 1_000_000;
    let mut service = policy(
        2,
        "A · условная местная услуга",
        g::Branch::A,
        g::Scope::Settlements(vec![target]),
        g::Effect::Service {
            annual_slots_each: 6000,
        },
    );
    service.priority = 80;
    service.setup_capex_rub = 13_500_000;
    service.annual_opex_rub = 2_250_000;
    let mut jobs = policy(
        3,
        "B · условные рабочие места в секторе услуг",
        g::Branch::B,
        g::Scope::District,
        g::Effect::Jobs {
            sector: 2,
            jobs_per_year: 10,
        },
    );
    jobs.priority = 80;
    jobs.annual_capex_rub = 4_000_000;
    jobs.annual_opex_rub = 2_000_000;
    let mut closure = policy(
        4,
        "B · стресс-тест перекрытия одного коридора",
        g::Branch::B,
        g::Scope::Roads(vec![road]),
        g::Effect::CloseRoads,
    );
    closure.priority = 70;
    closure.start = 20270701;
    closure.end = Some(20280101);
    closure.authority_assumption="Гипотетический стресс-тест сети; владелец/категория дороги, полномочия и объезд требуют отдельной проверки".into();
    closure.provenance.basis="Выбран детерминированно самый длинный нативный коридор по направленным рёбрам S1. Не рекомендация закрытия, не реальная дорожная мера.".into();
    let mut conflicting = policy(
        5,
        "A · дублирующая заявка на жильё (пример конфликта)",
        g::Branch::A,
        g::Scope::District,
        g::Effect::Housing { units_per_year: 10 },
    );
    conflicting.priority = 10;
    conflicting.annual_capex_rub = 20_000_000;
    let mut unfunded = policy(
        6,
        "B · неподкреплённая бюджетом заявка (пример)",
        g::Branch::B,
        g::Scope::District,
        g::Effect::Jobs {
            sector: 1,
            jobs_per_year: 50,
        },
    );
    unfunded.priority = 5;
    unfunded.annual_capex_rub = 90_000_000;
    let b = g::Book {
        annual_limit_rub: 30_000_000,
        total_limit_rub: 100_000_000,
        policies: vec![housing, service, jobs, closure, conflicting, unfunded],
        ..Default::default()
    };
    b.validate(&c)?;
    Ok(Settings {
        book: b,
        date: 20270701,
        traffic,
    })
}
fn access_scenario(
    engine: &sim::Engine,
    active: &g::Active,
    label: &str,
) -> Result<sim::Scenario, String> {
    let mut scenario = engine.branch(label);
    let mut used: BTreeSet<_> = engine
        .baseline()
        .origins
        .iter()
        .map(|x| x.place.id)
        .chain(engine.baseline().services.iter().map(|x| x.place.id))
        .collect();
    let mut next_id = 1u64;
    let auth = engine.baseline().assumptions.authority.clone();
    for (&id, &slots) in &active.services {
        let origin = engine
            .baseline()
            .origins
            .iter()
            .find(|x| x.place.id == id)
            .ok_or("S6 service origin missing")?;
        while used.contains(&next_id) {
            next_id += 1;
        }
        let mut place = origin.place.clone();
        place.id = next_id;
        used.insert(next_id);
        place.label = format!("S6 · условная дополнительная услуга · {}", place.label);
        place.provenance = provenance(
            "S6 · гипотетическое решение",
            "срез выбранной даты",
            "Прокси в центре поселения, не зарегистрированное учреждение или подтверждённая услуга",
            true,
        );
        scenario.events.push(sim::Event {
            id: scenario.events.len() as u64 + 1,
            label: place.label.clone(),
            effective_day: 0,
            lead_days: 0,
            capex_rub: 0,
            annual_opex_rub: 0,
            authority: auth.clone(),
            provenance: place.provenance.clone(),
            change: sim::Change::AddService(sim::Service {
                place,
                annual_slots: slots,
                capacity_basis: provenance(
                    "S6 · условная добавленная ёмкость",
                    "срез выбранной даты",
                    "Годовой эквивалент слотов; не фактическая производительность",
                    true,
                ),
            }),
        });
    }
    for &id in &active.roads {
        scenario.events.push(sim::Event {
            id: scenario.events.len() as u64 + 1,
            label: format!("S6 · условное закрытие {id}"),
            effective_day: 0,
            lead_days: 0,
            capex_rub: 0,
            annual_opex_rub: 0,
            authority: auth.clone(),
            provenance: provenance(
                "S6 · гипотетическое решение",
                "срез",
                "Не фактическое закрытие; статическая недоступность модели",
                true,
            ),
            change: sim::Change::CloseCorridor(id),
        });
    }
    Ok(scenario)
}
fn access_eq(a: &sim::Report, b: &sim::Report) -> bool {
    a.metrics == b.metrics
        && a.groups == b.groups
        && a.origins == b.origins
        && a.service_slots == b.service_slots
}
fn traffic_compare(input: &Input, active: &[g::Active; 2]) -> Result<TrafficSummary, String> {
    let (base, places, r) = residents::traffic_demand(input, &residents::Settings::default())?;
    let legs = r
        .trips
        .iter()
        .filter(|x| x.mode.is_some())
        .cloned()
        .collect::<Vec<_>>();
    let mut cfg = t::Config::default();
    cfg.replay_units = 0;
    cfg.max_samples = 0;
    let mut cache = BTreeMap::<BTreeSet<u64>, (t::Metrics, [t::Metrics; 4])>::new();
    for closed in [
        BTreeSet::new(),
        active[0].roads.clone(),
        active[1].roads.clone(),
    ] {
        if cache.contains_key(&closed) {
            continue;
        }
        let report = t::run(&base.graph, &places, &legs, &cfg, &closed, &[])?;
        report.validate()?;
        if report.totals.attempted_people != legs.len() as u64 {
            return Err("S6: traffic demand conservation".into());
        }
        cache.insert(closed, (report.totals, report.by_mode));
    }
    let rows = [
        &cache[&BTreeSet::new()],
        &cache[&active[0].roads],
        &cache[&active[1].roads],
    ];
    Ok(TrafficSummary {
        source: sim::fingerprint(&(&base, &places))?,
        demand: sim::fingerprint(&r)?,
        people: r.totals.residents,
        legs: legs.len() as u64,
        metrics: std::array::from_fn(|i| rows[i].0.clone()),
        by_mode: std::array::from_fn(|i| rows[i].1.clone()),
    })
}
fn compute(
    input: Input,
    phases: sim::phases::Book,
    settings: Settings,
) -> Result<Snapshot, String> {
    if settings.book.base_year != 2025 {
        return Err("S6 baseline evidence is 2025".into());
    }
    let (basis, _, _) = economy::input_basis(&input)?;
    let (baseline, _) = base_access(&input)?;
    let context = actual_context(&input, &baseline, &phases);
    let source_fingerprint = sim::fingerprint(&(&basis, &baseline, &input.places, &context))?;
    let ledger = settings.book.plan(&context)?;
    let active = [
        settings.book.active(&ledger, 0, settings.date)?,
        settings.book.active(&ledger, 1, settings.date)?,
    ];
    let cfg = e::Config {
        years: settings.book.years,
        ..Default::default()
    };
    let economy = [
        e::solve(&basis, &cfg)?,
        e::solve_scheduled(
            &basis,
            &cfg,
            &ledger.branches[0]
                .iter()
                .map(|y| y.effect)
                .collect::<Vec<_>>(),
        )?,
        e::solve_scheduled(
            &basis,
            &cfg,
            &ledger.branches[1]
                .iter()
                .map(|y| y.effect)
                .collect::<Vec<_>>(),
        )?,
    ];
    let mut engine = sim::Engine::new(baseline)?;
    let base = engine.branch("Base");
    let a = access_scenario(&engine, &active[0], "A")?;
    let b = access_scenario(&engine, &active[1], "B")?;
    let access = [
        engine.run(&base, sim::SENSITIVITIES[0])?,
        engine.run(&a, sim::SENSITIVITIES[0])?,
        engine.run(&b, sim::SENSITIVITIES[0])?,
    ];
    for i in 0..2 {
        if active[i].services.is_empty()
            && active[i].roads.is_empty()
            && !access_eq(&access[0], &access[i + 1])
        {
            return Err("S6 no-op access mismatch".into());
        }
    }
    let traffic = if settings.traffic {
        Some(traffic_compare(&input, &active)?)
    } else {
        None
    };
    let evidence: serde_json::Value =
        serde_json::from_str(include_str!("../../sim/data/nikolaevsky-s6-evidence.json"))
            .map_err(|x| x.to_string())?;
    Ok(Snapshot{schema:g::SCHEMA.into(),settings,source_fingerprint,context,ledger,active,economy,access,traffic,evidence,notes:vec![DISCLAIMER.into(),"Календарный бюджет: одноразовый CAPEX при первом допуске; годовые CAPEX/OPEX пропорциональны дням календарного года, округление вверх. Нефинансируемое решение не действует; приоритет до бюджета, без скрытого переключения на проигравшую заявку. S5 жильё/места только целые календарные годы, запасы остаются после прекращения.".into(),"S2 — статический годовой эквивалент доступности при выбранном календарном срезе, не фактический годовой результат; S6 бюджет учтён единожды в ledger (S2 cost=0). S4 — один условный день исходного S3 спроса, без перепланирования дел и без связи с будущей численностью S5. Только выбранные закрытия передаются обоим S2/S4; сервис влияет только S2, жильё/места только S5. Нет скрытых причинных эффектов.".into(),"Штат, эксплуатационная возможность, земельные разрешения и реальные полномочия не подтверждены. Даты и средства сценарные; исторические/проектные документы отдельно.".into()]})
}
fn save(path: &Path, s: &Snapshot) -> Result<(), String> {
    use std::io::Write;
    if !path
        .extension()
        .is_some_and(|x| x.eq_ignore_ascii_case("json"))
    {
        return Err("Выберите новый отдельный JSON".into());
    }
    let bytes = serde_json::to_vec(s).map_err(|e| e.to_string())?;
    if bytes.len() as u64 > LIMIT {
        return Err("Снимок >32 МиБ".into());
    }
    let mut f = std::fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(path)
        .map_err(|e| e.to_string())?;
    let r = f.write_all(&bytes).and_then(|_| f.sync_all());
    drop(f);
    if r.is_err() {
        let _ = std::fs::remove_file(path);
    }
    r.map_err(|e| e.to_string())
}
fn read(path: &Path) -> Result<Snapshot, String> {
    use std::io::Read;
    let mut bytes = vec![];
    std::fs::File::open(path)
        .and_then(|f| f.take(LIMIT + 1).read_to_end(&mut bytes))
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > LIMIT {
        return Err("Снимок >32 МиБ".into());
    }
    let s: Snapshot = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
    if s.schema != g::SCHEMA {
        return Err("Unknown S6 schema".into());
    }
    Ok(s)
}
type Key = (u64, u64, u64, String);
#[derive(Default)]
pub(super) struct Panel {
    settings: Settings,
    snapshot: Option<Snapshot>,
    key: Option<Key>,
    job_key: Option<Key>,
    job: Option<Mutex<mpsc::Receiver<Result<Snapshot, String>>>>,
    message: String,
    history: Vec<g::Book>,
    redo: Vec<g::Book>,
    budget_draft: Option<(u32, u64, u64)>,
    draft: Option<g::Policy>,
    query: String,
    target_choice: Option<u64>,
    dep_choice: Option<u64>,
    smoke_frames: u8,
}
fn rub(v: u64) -> String {
    format!("{:.2} млн ₽", v as f64 / 1_000_000.)
}
fn effect_label(e: &g::Effect) -> &'static str {
    match e {
        g::Effect::Housing { .. } => "Жильё · S5",
        g::Effect::Jobs { .. } => "Рабочие места · S5",
        g::Effect::Service { .. } => "Слоты услуги · S2",
        g::Effect::CloseRoads => "Закрытие коридора · S2/S4",
    }
}
fn status_label(s: &g::Status) -> String {
    match s {
        g::Status::Disabled => "Выключено".into(),
        g::Status::OtherBranch => "Другая ветка".into(),
        g::Status::Outside => "Вне срока".into(),
        g::Status::ScopeUnavailable => "Объект отсутствует в фазе".into(),
        g::Status::Conflict { winner } => format!("Конфликт с №{winner}"),
        g::Status::Dependency { policy } => format!("Не выполнена зависимость №{policy}"),
        g::Status::Budget => "Не проходит лимит".into(),
        g::Status::Applied => "Допущено".into(),
    }
}
fn date_field(ui: &mut egui::Ui, title: &str, v: &mut u32) {
    field(ui, title, v, 19000101..=23001231);
}
fn result_ui(ui: &mut egui::Ui, s: &Snapshot) {
    let idx = (s.settings.date / 10000 - s.settings.book.base_year) as usize;
    ui.heading(format!("Результат · календарный срез {}", s.settings.date));
    ui.small("S5 — конец календарного года среза. S2 — годовой эквивалент выбранной даты, S4 — условный день с неизменным S3 спросом.");
    egui::Grid::new("s6_summary").striped(true).show(ui, |ui| {
        ui.label("Показатель");
        for label in ["Base", "A", "B"] {
            ui.strong(label);
        }
        ui.end_row();
        macro_rules! row {
            ($name:expr,$f:ident) => {
                ui.label($name);
                for r in &s.economy {
                    ui.label(r.years[idx + 1].$f.to_string());
                }
                ui.end_row();
            };
        }
        row!("Жители", population);
        row!("Жилищный фонд", dwelling_stock);
        row!("Вакантных", vacant);
        row!("Без отдельного жилья*", households_unhoused);
        row!("Без совпавшего места*", unemployed);
        row!("Свободных мест*", unfilled);
        ui.label("Лок. потребление*");
        for r in &s.economy {
            ui.label(rub(r.years[idx + 1].local_other_consumption_rub));
        }
        ui.end_row();
        ui.label("S2 визитов обслужено*");
        for r in &s.access {
            ui.label(r.metrics.served.to_string());
        }
        ui.end_row();
        ui.label("S2 недостижимо*");
        for r in &s.access {
            ui.label(r.metrics.unreachable.to_string());
        }
        ui.end_row();
        ui.label("S2 не хватило слотов*");
        for r in &s.access {
            ui.label(r.metrics.capacity_unserved.to_string());
        }
        ui.end_row();
        ui.label("S2 до 30 мин*");
        for r in &s.access {
            ui.label(r.metrics.within_30.to_string());
        }
        ui.end_row();
        if let Some(t) = &s.traffic {
            ui.label("S4 пассажиро-плеч выполнено*");
            for r in &t.metrics {
                ui.label(r.completed_people.to_string());
            }
            ui.end_row();
            ui.label("S4 недостижимо*");
            for r in &t.metrics {
                ui.label(r.unreachable_people.to_string());
            }
            ui.end_row();
            ui.label("S4 средняя задержка, с*");
            for r in &t.metrics {
                ui.label(
                    r.mean_delay_seconds
                        .map(|v| v.to_string())
                        .unwrap_or("—".into()),
                );
            }
            ui.end_row();
        }
    });
    if s.traffic.is_none() {
        ui.small("S4 не запускался; для сценарного сравнения очередей включите отдельный расчёт.");
    }
    ui.small("* Условное моделирование, не реальные жители/работники/посещения/поездки.");
    for i in 0..2 {
        let y = &s.ledger.branches[i][idx];
        ui.separator();
        ui.strong(format!("Ветка {} · бюджет {}", ["A", "B"][i], y.year));
        ui.label(format!(
            "CAPEX {} + OPEX {} | остаток года {} / всего {}",
            rub(y.capex_rub),
            rub(y.opex_rub),
            rub(y.annual_balance_rub),
            rub(y.total_balance_rub)
        ));
        ui.small(format!("Фактические модельные добавления: +{} жил. ед., +{:?} мест по секторам; на дату: {} центров услуг, {} закрытых коридоров.",y.effect.housing_units,y.effect.jobs,s.active[i].services.len(),s.active[i].roads.len()));
        for d in &y.decisions {
            if d.status == g::Status::OtherBranch {
                continue;
            }
            let p = s
                .settings
                .book
                .policies
                .iter()
                .find(|p| p.id == d.policy)
                .unwrap();
            let txt = format!(
                "№{} · {} · {} · {} + {}",
                p.id,
                p.name,
                status_label(&d.status),
                rub(d.capex_rub),
                rub(d.opex_rub)
            );
            if d.status == g::Status::Applied {
                ui.label(txt);
            } else {
                ui.colored_label(ui.visuals().warn_fg_color, txt);
            }
        }
    }
    ui.collapsing(
        "Правила расчёта и ограничения",
        |ui| {
            for n in &s.notes {
                ui.small(n);
            }
        },
    );
}
impl Panel {
    fn change_book(&mut self, b: g::Book, c: &g::Context) {
        match b.validate(c) {
            Ok(()) => {
                if b != self.settings.book {
                    self.history.push(self.settings.book.clone());
                    if self.history.len() > 100 {
                        self.history.remove(0);
                    }
                    self.redo.clear();
                    self.settings.book = b;
                    self.message = "Решения изменены; пересчитайте. Источник не изменён.".into();
                }
            }
            Err(e) => self.message = e,
        }
    }
    fn undo_book(&mut self) {
        if let Some(old) = self.history.pop() {
            self.redo.push(self.settings.book.clone());
            self.settings.book = old;
            self.draft = None;
            self.budget_draft = None;
            self.message = "Отмена решения S6; нужен пересчёт".into();
        }
    }
    fn redo_book(&mut self) {
        if let Some(old) = self.redo.pop() {
            self.history.push(self.settings.book.clone());
            self.settings.book = old;
            self.draft = None;
            self.budget_draft = None;
            self.message = "Повтор решения S6; нужен пересчёт".into();
        }
    }
    fn start(
        &mut self,
        input: Input,
        phases: sim::phases::Book,
        key: Key,
        settings: Settings,
        expected: Option<Snapshot>,
    ) {
        let (tx, rx) = mpsc::channel();
        self.job = Some(Mutex::new(rx));
        self.job_key = Some(key);
        self.message = "Расчёт в фоновом потоке…".into();
        std::thread::spawn(move || {
            let result = compute(input, phases, settings).and_then(|s| {
                if expected.as_ref().is_some_and(|x| x != &s) {
                    Err("Снимок относится к другой ревизии или параметрам".into())
                } else {
                    Ok(s)
                }
            });
            let _ = tx.send(result);
        });
    }
    fn poll(&mut self, ctx: &egui::Context, key: &Key) {
        let r = self
            .job
            .as_ref()
            .and_then(|j| match j.lock().ok()?.try_recv() {
                Ok(x) => Some(x),
                Err(mpsc::TryRecvError::Disconnected) => Some(Err("Рабочий поток завершён".into())),
                _ => None,
            });
        if let Some(r) = r {
            self.job = None;
            match r {
                Ok(s) if self.job_key.as_ref() == Some(key) => {
                    self.settings = s.settings.clone();
                    self.budget_draft = None;
                    self.draft = None;
                    self.snapshot = Some(s);
                    self.key = Some(key.clone());
                    self.smoke_frames = 0;
                    self.message = "Готово. Исходный проект не изменён.".into();
                }
                Ok(_) => self.message = "Источник изменён, пересчитайте".into(),
                Err(e) => self.message = e,
            }
        }
        if self.job.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
    }
    fn editor(
        &mut self,
        ui: &mut egui::Ui,
        context: &g::Context,
        plan: &Planning,
        streets: &StreetEditor,
    ) {
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(!self.history.is_empty(), egui::Button::new("Отменить S6"))
                .clicked()
            {
                self.undo_book();
            }
            if ui
                .add_enabled(!self.redo.is_empty(), egui::Button::new("Повторить S6"))
                .clicked()
            {
                self.redo_book();
            }
        });
        let mut draft = self.budget_draft.unwrap_or((
            self.settings.book.years,
            self.settings.book.annual_limit_rub,
            self.settings.book.total_limit_rub,
        ));
        ui.collapsing(
            "Общие лимиты сценария (не фактический бюджет)",
            |ui| {
                field(ui, "Горизонт от 2025, лет", &mut draft.0, 1..=30);
                money(ui, "Лимит каждого года / каждой ветки", &mut draft.1);
                money(ui, "Лимит всего горизонта / каждой ветки", &mut draft.2);
                if ui.button("Применить лимиты").clicked() {
                    let mut book = self.settings.book.clone();
                    book.years = draft.0;
                    book.annual_limit_rub = draft.1;
                    book.total_limit_rub = draft.2;
                    self.change_book(book, context);
                }
            },
        );
        self.budget_draft = Some(draft);
        // Settings date affects comparison only; the book and its decisions have independent dates.
        date_field(ui, "Срез YYYYMMDD", &mut self.settings.date);
        ui.checkbox(&mut self.settings.traffic, "Вычислить S4 очереди (дольше)");
        let mut select = None;
        let mut remove = None;
        for p in &self.settings.book.policies {
            ui.horizontal_wrapped(|ui| {
                if ui
                    .selectable_label(
                        self.draft.as_ref().is_some_and(|x| x.id == p.id),
                        format!(
                            "№{} · {} · {}",
                            p.id,
                            if p.enabled { "✓" } else { "off" },
                            p.name
                        ),
                    )
                    .clicked()
                {
                    select = Some(p.clone());
                }
                if ui
                    .small_button("×")
                    .on_hover_text("Удалить решение; ссылки зависимости должны быть сняты")
                    .clicked()
                {
                    remove = Some(p.id);
                }
            });
        }
        if let Some(id) = remove {
            let mut next = self.settings.book.clone();
            next.policies.retain(|p| p.id != id);
            self.change_book(next, context);
            self.draft = None;
        }
        if let Some(p) = select {
            self.draft = Some(p);
            self.target_choice = None;
            self.query.clear();
            self.dep_choice = None;
        }
        if ui.button("+ Новое решение").clicked() {
            let id = self
                .settings
                .book
                .policies
                .iter()
                .map(|p| p.id)
                .max()
                .unwrap_or(0)
                .saturating_add(1);
            self.draft = Some(policy(
                id,
                "Новое условное решение",
                g::Branch::A,
                g::Scope::District,
                g::Effect::Housing { units_per_year: 10 },
            ));
            self.target_choice = None;
            self.query.clear();
        }
        let Some(mut p) = self.draft.take() else {
            return;
        };
        ui.separator();
        ui.strong(format!("Редактирование №{}", p.id));
        ui.text_edit_singleline(&mut p.name);
        ui.checkbox(&mut p.enabled, "Активировать решение");
        ui.horizontal(|ui| {
            for (v, n) in [
                (g::Branch::A, "A"),
                (g::Branch::B, "B"),
                (g::Branch::Both, "A+B"),
            ] {
                ui.selectable_value(&mut p.branch, v, n);
            }
        });
        let kind = match p.effect {
            g::Effect::Housing { .. } => 0,
            g::Effect::Jobs { .. } => 1,
            g::Effect::Service { .. } => 2,
            g::Effect::CloseRoads => 3,
        };
        let mut selected = kind;
        egui::ComboBox::from_id_salt("s6_effect")
            .selected_text(effect_label(&p.effect))
            .show_ui(ui, |ui| {
                for (i, n) in [
                    "Жильё · S5",
                    "Рабочие места · S5",
                    "Слоты услуги · S2",
                    "Закрытие коридора · S2/S4",
                ]
                .into_iter()
                .enumerate()
                {
                    ui.selectable_value(&mut selected, i, n);
                }
            });
        if selected != kind {
            (p.scope, p.effect) = match selected {
                0 => (
                    g::Scope::District,
                    g::Effect::Housing { units_per_year: 10 },
                ),
                1 => (
                    g::Scope::District,
                    g::Effect::Jobs {
                        sector: 0,
                        jobs_per_year: 10,
                    },
                ),
                2 => (
                    g::Scope::Settlements(vec![]),
                    g::Effect::Service {
                        annual_slots_each: 1000,
                    },
                ),
                _ => (g::Scope::Roads(vec![]), g::Effect::CloseRoads),
            };
            self.query.clear();
            self.target_choice = None;
        }
        match &mut p.effect {
            g::Effect::Housing { units_per_year } => field(
                ui,
                "Доп. ед. жилья / полный год",
                units_per_year,
                1..=100000,
            ),
            g::Effect::Jobs {
                sector,
                jobs_per_year,
            } => {
                egui::ComboBox::from_id_salt("s6_sector")
                    .selected_text(
                        e::SECTORS
                            .get(*sector as usize)
                            .unwrap_or(&"Ошибка")
                            .to_owned(),
                    )
                    .show_ui(ui, |ui| {
                        for (i, n) in e::SECTORS.iter().enumerate() {
                            ui.selectable_value(sector, i as u8, *n);
                        }
                    });
                field(
                    ui,
                    "Доп. рабочие места / полный год",
                    jobs_per_year,
                    1..=100000,
                );
            }
            g::Effect::Service { annual_slots_each } => field(
                ui,
                "Доб. годовые слоты на каждый центр",
                annual_slots_each,
                1..=100000,
            ),
            g::Effect::CloseRoads => {
                ui.small("Закрытие всех моделируемых режимов на выбранных нативных коридорах; не физическое распоряжение.");
            }
        }
        if !matches!(p.scope, g::Scope::District) {
            let is_road = matches!(p.scope, g::Scope::Roads(_));
            let ids = match &mut p.scope {
                g::Scope::Roads(x) | g::Scope::Settlements(x) => x,
                _ => unreachable!(),
            };
            let candidates: Vec<(u64, String)> = if is_road {
                streets
                    .streets
                    .iter()
                    .filter(|s| context.roads.contains(&s.id))
                    .map(|s| (s.id, s.name.clone()))
                    .collect()
            } else {
                plan.districts
                    .iter()
                    .filter(|d| context.settlements.contains(&d.id))
                    .map(|d| (d.id, d.name.clone()))
                    .collect()
            };
            ui.small(if is_road {
                "Коридоры · стабильные ID"
            } else {
                "Поселения · стабильные ID"
            });
            ui.text_edit_singleline(&mut self.query);
            let q = self.query.to_lowercase();
            let list: Vec<_> = candidates
                .iter()
                .filter(|(id, n)| {
                    q.is_empty() || n.to_lowercase().contains(&q) || id.to_string().contains(&q)
                })
                .collect();
            egui::ScrollArea::vertical()
                .max_height(100.)
                .id_salt("s6_scopes")
                .show_rows(ui, 20., list.len(), |ui, rows| {
                    for i in rows {
                        let (id, name) = list[i];
                        let label = format!("{name} · {id}");
                        if ui
                            .add_sized(
                                [ui.available_width(), 20.],
                                egui::Button::new(&label)
                                    .selected(self.target_choice == Some(*id))
                                    .truncate(),
                            )
                            .on_hover_text(label)
                            .clicked()
                        {
                            self.target_choice = Some(*id);
                        }
                    }
                });
            if ui.button("Добавить выбранный ID").clicked() {
                if let Some(id) = self.target_choice {
                    if !ids.contains(&id) && ids.len() < 64 {
                        ids.push(id);
                        ids.sort_unstable();
                    }
                }
            }
            let mut drop_id = None;
            for id in ids.iter() {
                let name = candidates
                    .iter()
                    .find(|x| x.0 == *id)
                    .map(|x| x.1.as_str())
                    .unwrap_or("?");
                ui.horizontal(|ui| {
                    ui.small(format!("{name} · {id}"));
                    if ui.small_button("×").clicked() {
                        drop_id = Some(*id);
                    }
                });
            }
            if let Some(id) = drop_id {
                ids.retain(|x| *x != id);
            }
        } else {
            ui.small("Область: весь район (S5 агрегат; не распределяет жильё/места по адресам).");
        }
        ui.horizontal(|ui| {
            ui.label("Приоритет 0–100");
            ui.add(egui::DragValue::new(&mut p.priority).range(0..=100));
        });
        date_field(ui, "Старт YYYYMMDD", &mut p.start);
        let mut end = p.end.is_some();
        ui.checkbox(&mut end, "Дата завершения (исключительно)");
        if end {
            let v = p.end.get_or_insert(20300101);
            date_field(ui, "Завершение YYYYMMDD", v);
        } else {
            p.end = None;
        }
        egui::ComboBox::from_id_salt("s6_phase")
            .selected_text(
                p.phase
                    .and_then(|id| {
                        context
                            .phases
                            .stages
                            .iter()
                            .find(|s| s.id == id)
                            .map(|s| s.name.clone())
                    })
                    .unwrap_or("Без этапа".into()),
            )
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut p.phase, None, "Без этапа");
                for stage in context.phases.ordered() {
                    if ui
                        .selectable_value(
                            &mut p.phase,
                            Some(stage.id),
                            format!("{} · {}", stage.date, stage.name),
                        )
                        .clicked()
                    {
                        p.start = stage.date;
                    }
                }
            });
        ui.small("Если привязано к этапу, старт должен совпадать с его датой. S5 только 1 января.");
        egui::ComboBox::from_id_salt("s6_dep")
            .selected_text(
                self.dep_choice
                    .map(|x| format!("№{x}"))
                    .unwrap_or("Зависимость".into()),
            )
            .show_ui(ui, |ui| {
                for x in &self.settings.book.policies {
                    if x.id != p.id {
                        ui.selectable_value(
                            &mut self.dep_choice,
                            Some(x.id),
                            format!("№{} · {}", x.id, x.name),
                        );
                    }
                }
            });
        if ui.button("Добавить зависимость").clicked() {
            if let Some(id) = self.dep_choice {
                if !p.depends_on.contains(&id) && p.depends_on.len() < 32 {
                    p.depends_on.push(id);
                }
            }
        }
        let mut remove = None;
        for id in &p.depends_on {
            ui.horizontal(|ui| {
                ui.small(format!("Требует №{id}"));
                if ui.small_button("×").clicked() {
                    remove = Some(*id);
                }
            });
        }
        if let Some(id) = remove {
            p.depends_on.retain(|x| *x != id);
        }
        money(ui, "Одноразовый CAPEX ₽", &mut p.setup_capex_rub);
        money(ui, "Годовой CAPEX ₽", &mut p.annual_capex_rub);
        money(ui, "Годовой OPEX ₽", &mut p.annual_opex_rub);
        ui.label("Уполномоченный участник / допущение");
        ui.text_edit_multiline(&mut p.authority_assumption);
        ui.label("Источник/допущение (не утверждение акта)");
        ui.text_edit_singleline(&mut p.provenance.source);
        ui.text_edit_singleline(&mut p.provenance.vintage);
        ui.text_edit_multiline(&mut p.provenance.basis);
        p.provenance.conditional = true;
        if ui.button("Записать решение").clicked() {
            let mut next = self.settings.book.clone();
            if let Some(x) = next.policies.iter_mut().find(|x| x.id == p.id) {
                *x = p.clone();
            } else {
                next.policies.push(p.clone());
            }
            self.change_book(next, context);
        }
        self.draft = Some(p);
    }
    pub(super) fn show(
        &mut self,
        ui: &mut egui::Ui,
        plan: &Planning,
        streets: &StreetEditor,
        project: u64,
        parent: Option<&winit::window::Window>,
    ) {
        let key = (
            project,
            streets.revision,
            plan.residents_stamp(),
            sim::fingerprint(&plan.phases).unwrap_or_default(),
        );
        self.poll(ui.ctx(), &key);
        ui.heading("Решения и политика · S6");
        ui.small(DISCLAIMER);
        if !plan.simulation_district() {
            ui.colored_label(
                ui.visuals().error_fg_color,
                "Откройте редактируемый район прежнего ОКТМО 73625000.",
            );
            return;
        }
        ui.collapsing("Датированные документы, бюджет и полномочия",|ui|{
            ui.label("2025 прежний район: исполнение доходов 1106,135 млн ₽ / расходов 1066,855 млн ₽. 01.12.2026 старый консолидированный контур: фактические доходы 1002,082 млн / расходы 927,886 млн, не полный год и не свободные средства.");
            ui.label("Проект бюджета нового округа 2027–29: 1083,3 млн ₽ на 2027, не подтверждённый принятый бюджет. Проектные строки перевозок 3,516 млн, жилищной поддержки молодых семей 0,592 млн и специалистов образования 0,493 млн — не созданные места/единицы жилья.");
            ui.hyperlink_to("Открытый бюджет · проект 2027–29","https://nikolaevskoe-r73.gosweb.gosuslugi.ru/netcat_files/467/3222/Otkrytyy_byudzhet_na_2027_2029_god_okrug_1_.pdf");
            ui.hyperlink_to("Исполнение прежнего района 2025","https://nikolaevskoe-r73.gosweb.gosuslugi.ru/netcat_files/467/3222/Otkrytyy_byudzhet_po_ispolneniyu_za_2025_god_rayon.pdf");
            ui.small("Утверждение/публикация актов и полномочия по категории дороги, услугам/планированию проверяются отдельно. Сценарий не выдаёт разрешений. Полный реестр источников в JSON S6.");
        });
        let smoke = std::env::args().any(|a| a == "--governance-ui-smoke");
        if smoke {
            ui.colored_label(
                ui.visuals().warn_fg_color,
                "QA · синтетическая сетка, не география района",
            );
        }
        ui.small("Общие предпосылки S2/S3/S4/S5 здесь фиксированные defaults; настройки отдельных вкладок автоматически не переносятся.");
        let context = native_context(plan, streets);
        let busy = self.job.is_some();
        ui.add_enabled_ui(!busy, |ui| {
            if ui.button("Загрузить условный пример A/B").clicked() {
                match demo(
                    &plan.residents_input(streets),
                    &plan.phases,
                    self.settings.traffic,
                ) {
                    Ok(s) => {
                        self.change_book(s.book, &context);
                        self.settings.date = s.date;
                        self.draft = None;
                        self.budget_draft = None;
                    }
                    Err(e) => self.message = e,
                }
            }
            ui.collapsing(
                "Книга решений · добавление / правка",
                |ui| self.editor(ui, &context, plan, streets),
            );
            if ui.button("Рассчитать A/B").clicked() {
                self.start(
                    plan.residents_input(streets),
                    plan.phases.clone(),
                    key.clone(),
                    self.settings.clone(),
                    None,
                );
            }
            ui.horizontal_wrapped(|ui| {
                if ui.button("Открыть JSON S6").clicked() {
                    if let Some(path) = dialog(parent).add_filter("JSON", &["json"]).pick_file() {
                        match read(&path) {
                            Ok(s) => self.start(
                                plan.residents_input(streets),
                                plan.phases.clone(),
                                key.clone(),
                                s.settings.clone(),
                                Some(s),
                            ),
                            Err(e) => self.message = e,
                        }
                    }
                }
                if self
                    .snapshot
                    .as_ref()
                    .is_some_and(|s| s.settings == self.settings)
                    && self.key.as_ref() == Some(&key)
                    && ui.button("Сохранить JSON S6").clicked()
                {
                    if let Some(path) = dialog(parent)
                        .add_filter("JSON", &["json"])
                        .set_file_name("urbanthat-governance-s6.json")
                        .save_file()
                    {
                        self.message = match save(&path, self.snapshot.as_ref().unwrap()) {
                            Ok(()) => "Снимок сохранён, исходный проект не изменён.".into(),
                            Err(e) => e,
                        };
                    }
                }
            });
        });
        if smoke
            && !busy
            && !plan.dirty
            && !streets.dirty
            && (self.snapshot.is_none() || self.key.as_ref() != Some(&key))
            && (self.message.is_empty() || self.message == "Источник изменён, пересчитайте")
        {
            match demo(&plan.residents_input(streets), &plan.phases, false) {
                Ok(s) => self.start(
                    plan.residents_input(streets),
                    plan.phases.clone(),
                    key.clone(),
                    s,
                    None,
                ),
                Err(e) => {
                    eprintln!("S6 smoke: {e}");
                    std::process::exit(1);
                }
            }
        }
        if smoke
            && self.job.is_none()
            && self.snapshot.is_none()
            && !self.message.is_empty()
            && self.message != "Источник изменён, пересчитайте"
        {
            eprintln!("S6 smoke: {}", self.message);
            std::process::exit(1);
        }
        if busy {
            ui.spinner();
        }
        ui.label(&self.message);
        if let Some(s) = &self.snapshot {
            if self.key.as_ref() != Some(&key) {
                ui.colored_label(
                    ui.visuals().error_fg_color,
                    "Источник изменился; нужен пересчёт.",
                );
                return;
            }
            if s.settings != self.settings {
                ui.colored_label(
                    ui.visuals().warn_fg_color,
                    "Показан предыдущий расчёт. Параметры изменены.",
                );
            }
            result_ui(ui, s);
            if smoke {
                self.smoke_frames = self.smoke_frames.saturating_add(1);
                if self.smoke_frames >= 8 {
                    SMOKE_READY.store(true, std::sync::atomic::Ordering::Release);
                } else {
                    ui.ctx().request_repaint();
                }
            }
        }
    }
}
pub(super) fn check(
    input: Input,
    phases: sim::phases::Book,
    with_traffic: bool,
) -> Result<serde_json::Value, String> {
    let settings = demo(&input, &phases, with_traffic)?;
    let start = std::time::Instant::now();
    let s = compute(input.clone(), phases.clone(), settings.clone())?;
    let solve_ms = start.elapsed().as_millis();
    let start = std::time::Instant::now();
    let repeated = compute(input.clone(), phases.clone(), settings.clone())?;
    let repeat_ms = start.elapsed().as_millis();
    if s != repeated {
        return Err("S6 nondeterministic".into());
    }
    let no_settings = Settings {
        book: g::Book {
            policies: vec![],
            ..settings.book.clone()
        },
        traffic: false,
        ..settings.clone()
    };
    let no = compute(input.clone(), phases.clone(), no_settings)?;
    if no.economy[0] != no.economy[1]
        || no.economy[0] != no.economy[2]
        || !access_eq(&no.access[0], &no.access[1])
        || !access_eq(&no.access[0], &no.access[2])
    {
        return Err("S6 no-op".into());
    }
    let path = std::env::temp_dir().join(format!("urbanthat-s6-{}.json", new_id()));
    save(&path, &s)?;
    let reopen = (|| {
        if save(&path, &s).is_ok() || read(&path)? != s {
            return Err("S6 snapshot persistence".into());
        }
        Ok::<u64, String>(std::fs::metadata(&path).map_err(|e| e.to_string())?.len())
    })();
    let _ = std::fs::remove_file(path);
    let bytes = reopen?;
    let idx = (settings.date / 10000 - settings.book.base_year) as usize;
    let y = [&s.ledger.branches[0][idx], &s.ledger.branches[1][idx]];
    if !y[0]
        .decisions
        .iter()
        .any(|d| matches!(d.status, g::Status::Conflict { .. }))
        || !y[1].decisions.iter().any(|d| d.status == g::Status::Budget)
    {
        return Err("S6 example missing conflict or budget refusal".into());
    }
    if s.economy[1].years[idx + 1].dwelling_stock <= s.economy[0].years[idx + 1].dwelling_stock
        || s.economy[2].years[idx + 1].jobs[2] <= s.economy[0].years[idx + 1].jobs[2]
    {
        return Err("S6 S5 effect missing".into());
    }
    if s.access[1].service_slots <= s.access[0].service_slots {
        return Err("S6 added service capacity not applied".into());
    }
    if let Some(t) = &s.traffic {
        if t.metrics[0] != t.metrics[1] || t.metrics.iter().any(|m| m.attempted_people != t.legs) {
            return Err("S6 S4 demand or no-road no-op mismatch".into());
        }
    }
    let erows:Vec<_>=s.economy.iter().map(|r|serde_json::json!({"population":r.years[idx+1].population,"housing":r.years[idx+1].dwelling_stock,"vacant":r.years[idx+1].vacant,"unmatched":r.years[idx+1].unemployed,"jobs":r.years[idx+1].jobs,"local_consumption":r.years[idx+1].local_other_consumption_rub})).collect();
    Ok(
        serde_json::json!({"schema":g::SCHEMA,"date":settings.date,"source_fingerprint":s.source_fingerprint,"snapshot_fingerprint":sim::fingerprint(&s)?,"deterministic":true,"no_policy_noop":true,"snapshot_save_reopen":true,"exclusive_save":true,"snapshot_bytes":bytes,"settlements":s.context.settlements.len(),"roads":s.context.roads.len(),"policies":s.settings.book.policies.len(),"ledger":y,"active":s.active,"economy":erows,"access":s.access.iter().map(|x|&x.metrics).collect::<Vec<_>>(),"traffic":s.traffic,"solve_ms":solve_ms,"repeat_ms":repeat_ms,"conditional":true}),
    )
}
pub(super) fn frame(plan: &Planning, streets: &StreetEditor) -> Result<image::RgbImage, String> {
    let input = plan.residents_input(streets);
    let settings = demo(&input, &plan.phases, false)?;
    let s = compute(input, plan.phases.clone(), settings.clone())?;
    let context = native_context(plan, streets);
    let mut panel = Panel {
        draft: settings.book.policies.get(1).cloned(),
        settings,
        ..Default::default()
    };
    Ok(crate::phases::offscreen(|ctx| {
        egui::TopBottomPanel::top("s6_offscreen").show(ctx, |ui| {
            ui.strong(
                "OFFSCREEN · S6 реальная модель района / условные решения, в источник не записаны",
            );
        });
        egui::SidePanel::left("s6_offscreen_editor")
            .exact_width(440.)
            .show(ctx, |ui| {
                egui::ScrollArea::vertical()
                    .show(ui, |ui| panel.editor(ui, &context, plan, streets));
            });
        egui::CentralPanel::default().show(ctx, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| result_ui(ui, &s));
        });
    }))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn native_policy_editor_create_update_delete_undo_redo() {
        let c = g::Context {
            settlements: BTreeSet::new(),
            roads: BTreeSet::new(),
            phases: sim::phases::Book::default(),
        };
        let mut panel = Panel::default();
        let original = panel.settings.book.clone();
        let mut book = original.clone();
        book.policies.push(policy(
            1,
            "QA",
            g::Branch::A,
            g::Scope::District,
            g::Effect::Jobs {
                sector: 2,
                jobs_per_year: 10,
            },
        ));
        panel.change_book(book.clone(), &c);
        assert_eq!(panel.settings.book, book);
        let mut edited = book.clone();
        edited.policies[0].enabled = false;
        panel.change_book(edited.clone(), &c);
        assert_eq!(panel.settings.book, edited);
        let mut invalid = edited.clone();
        invalid.policies[0].start = 20270202;
        panel.change_book(invalid, &c);
        assert_eq!(panel.settings.book, edited);
        panel.change_book(original.clone(), &c);
        assert!(panel.settings.book.policies.is_empty());
        panel.undo_book();
        assert_eq!(panel.settings.book, edited);
        panel.undo_book();
        assert_eq!(panel.settings.book, book);
        panel.redo_book();
        assert_eq!(panel.settings.book, edited);
    }
    #[test]
    fn native_phase_scope_references_and_snapshot_recompute() {
        let input = fixture_input();
        let mut phases = sim::phases::Book::default();
        phases.stages.push(sim::phases::Stage {
            id: 77,
            name: "QA".into(),
            date: 20270101,
        });
        let mut settings = demo(&input, &phases, false).unwrap();
        settings.book.policies[0].phase = Some(77);
        let s = compute(input.clone(), phases.clone(), settings.clone()).unwrap();
        assert_eq!(
            s,
            compute(input.clone(), phases.clone(), settings.clone()).unwrap()
        );
        phases.stages[0].date = 20280101;
        assert!(compute(input, phases, settings).is_err());
    }
}


pub(super) fn mcp_template(input:&Input,phases:&sim::phases::Book)->Result<serde_json::Value,String>{
    serde_json::to_value(demo(input,phases,false)?).map_err(|e|e.to_string())
}
pub(super) fn mcp_run(input:Input,phases:sim::phases::Book,book:Option<g::Book>,date:u32,traffic:bool)->Result<serde_json::Value,String>{
    let mut settings=match book{Some(book)=>Settings{book,date,traffic},None=>demo(&input,&phases,traffic)?};settings.date=date;
    let snapshot=compute(input,phases,settings)?;
    let mut value=serde_json::to_value(&snapshot).map_err(|e|e.to_string())?;
    value["report_fingerprint"]=serde_json::json!(sim::fingerprint(&snapshot)?);Ok(value)
}
