//! S7 conditional, deterministic sensitivity; no empirical fitting.
use super::*;
use serde_json::{json, Value};
use sim::{economy as e, traffic as t};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
pub(super) const SCHEMA: &str = "urbanthat-validation-s7/1";
const WARNING:&str="Условная чувствительность, не прогноз и не доверительный интервал. Наблюдения оцениваются только при явно заданных сравнимых controls; источник не изменяется.";
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Settings {
    pub travel_low: u32,
    pub travel_high: u32,
    pub slots_low: u32,
    pub slots_high: u32,
    pub migration_low: u32,
    pub migration_high: u32,
    pub traffic: bool,
    pub car_capacity_low: u32,
    pub car_capacity_high: u32,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            travel_low: 80,
            travel_high: 125,
            slots_low: 75,
            slots_high: 125,
            migration_low: 80,
            migration_high: 120,
            traffic: false,
            car_capacity_low: 300,
            car_capacity_high: 900,
        }
    }
}
impl Settings {
    pub fn validate(&self) -> Result<(), String> {
        if !(50..=100).contains(&self.travel_low)
            || !(100..=200).contains(&self.travel_high)
            || !(25..=100).contains(&self.slots_low)
            || !(100..=200).contains(&self.slots_high)
            || !(0..=100).contains(&self.migration_low)
            || !(100..=200).contains(&self.migration_high)
            || self.car_capacity_low > 100000
            || self.car_capacity_high > 100000
            || self.car_capacity_low > self.car_capacity_high
        {
            Err("S7 bounded parameters invalid".into())
        } else {
            Ok(())
        }
    }
}
pub(super) fn evidence(m: &ProjectInputs) -> Value {
    m.evidence_s7.clone()
}
impl Settings {
    pub(super) fn from_model(m: &ProjectInputs) -> Result<Self, String> {
        if let Some(s) = &m.s7_settings {
            return Ok(s.clone());
        }
        let cap = m
            .traffic_config
            .as_ref()
            .map(|c| c.car_capacity_per_hour)
            .unwrap_or(0);
        Ok(Self {
            car_capacity_low: cap / 2,
            car_capacity_high: (cap.saturating_mul(3) / 2).min(100000),
            ..Self::default()
        })
    }
}
fn cancelled(c: &AtomicBool) -> Result<(), String> {
    if c.load(Ordering::Acquire) {
        Err("Cancelled at case boundary".into())
    } else {
        Ok(())
    }
}
/// Comparable annual stock observations only. A fit can use calibration rows,
/// never holdout or the population seed. No automatic change to the project.
fn observed_validation(
    m: &ProjectInputs,
    basis: &e::Basis,
    common: &e::Config,
) -> Result<Value, String> {
    use project_inputs::{ValidationMetric as M, ValidationRole as R};
    let eligible = |v: &project_inputs::ValidationTarget| {
        v.year > basis.year && v.year <= basis.year + common.years
    };
    let model_value = |r: &e::Report, v: &project_inputs::ValidationTarget| -> Option<u64> {
        let y = r.years.iter().find(|y| y.year == v.year)?;
        Some(match v.metric {
            M::Population => u64::from(y.population),
            M::HousingUnits => u64::from(y.dwelling_stock),
            M::MatchedJobs => y.matched.iter().map(|&x| u64::from(x)).sum(),
        })
    };
    let baseline = e::solve(basis, common)?;
    let calibration = m
        .validation_targets
        .iter()
        .filter(|v| eligible(v) && v.role == R::Calibration && v.metric == M::Population)
        .collect::<Vec<_>>();
    let mut grid = Vec::new();
    let mut choice = None;
    if !calibration.is_empty() && !m.migration_fit_candidates.is_empty() {
        let mut candidates = m.migration_fit_candidates.clone();
        candidates.sort_unstable();
        candidates.dedup();
        for p in candidates {
            let mut c = common.clone();
            c.migration_out_per_1000 = p;
            let r = e::solve(basis, &c)?;
            let error = calibration
                .iter()
                .map(|v| model_value(&r, v).unwrap().abs_diff(v.observed))
                .sum::<u64>();
            grid.push(json!({"migration_out_per_1000":p,"absolute_error_sum":error,"calibration_rows":calibration.len()}));
            if choice.is_none_or(|(best, k)| (error, p) < (best, k)) {
                choice = Some((error, p));
            }
        }
    }
    let fitted = if let Some((_, p)) = choice {
        let mut c = common.clone();
        c.migration_out_per_1000 = p;
        e::solve(basis, &c)?
    } else {
        baseline.clone()
    };
    let mut rows = Vec::new();
    for v in &m.validation_targets {
        if !eligible(v) {
            rows.push(json!({"target":v,"status":"outside_independent_year_range","baseline":null,"fitted":null}));
            continue;
        }
        let a = model_value(&baseline, v).ok_or("Missing annual output")?;
        let b = model_value(&fitted, v).ok_or("Missing annual output")?;
        rows.push(json!({"target":v,"status":"comparable_project_scope","used_for_fit":choice.is_some()&&v.role==R::Calibration&&v.metric==M::Population,"baseline":a,"baseline_error":a as i64-v.observed as i64,"fitted":b,"fitted_error":b as i64-v.observed as i64}));
    }
    let holdout = m
        .validation_targets
        .iter()
        .filter(|v| eligible(v) && v.role == R::Holdout)
        .count();
    Ok(
        json!({"holdout_count":holdout,"fit_status":if choice.is_some(){"conditional_grid_fit"}else{"not_fitted"},"selected_migration_out_per_1000":choice.map(|(_,p)|p),"grid":grid,"rows":rows,"note":"Only explicitly comparable annual project stock observations. No seed/holdout in fitting; no predictive validation from synthetic or missing controls. Parameter not applied automatically."}),
    )
}
pub(super) fn compute(
    input: Input,
    settings: Settings,
    cancel: &AtomicBool,
) -> Result<Value, String> {
    settings.validate()?;
    cancelled(cancel)?;
    let (basis, basis_fp, places) = economy::input_basis(&input)?;
    let model = input.project()?;
    let study = run_study(input.clone(), input.access_config()?)?;
    let mut engine = sim::Engine::new(study.baseline.clone())?;
    let baseline_fp = engine.fingerprint().to_owned();
    let branches = [engine.branch("Baseline"), study.a, study.b];
    let mut access = Vec::new();
    for (name, travel, slots) in [
        ("reference", 100, 100),
        ("travel_low", settings.travel_low, 100),
        ("travel_high", settings.travel_high, 100),
        ("slots_low", 100, settings.slots_low),
        ("slots_high", 100, settings.slots_high),
    ] {
        cancelled(cancel)?;
        let mut rows = Vec::new();
        for b in &branches {
            cancelled(cancel)?;
            let r = engine.run(
                b,
                sim::Sensitivity {
                    name,
                    travel_percent: travel,
                    capacity_percent: slots,
                },
            )?;
            if r.metrics.served + r.metrics.unreachable + r.metrics.capacity_unserved
                != r.metrics.demand
            {
                return Err("S7 access conservation".into());
            }
            rows.push(json!({"metrics":r.metrics,"groups":r.groups,"capex_rub":r.capex_rub,"opex_rub":r.opex_rub,"balance_rub":r.balance_rub,"scenario_fingerprint":r.scenario_fingerprint}));
        }
        access.push(
            json!({"case":name,"travel_percent":travel,"slots_percent":slots,"base_a_b":rows}),
        );
    }
    let anchor = access[0].clone();
    for x in &mut access {
        let deltas=[0,1,2].map(|i|{let a=&anchor["base_a_b"][i]["metrics"];let b=&x["base_a_b"][i]["metrics"];json!({"served":b["served"].as_i64().unwrap()-a["served"].as_i64().unwrap(),"within30":b["within_30"].as_i64().unwrap()-a["within_30"].as_i64().unwrap(),"unreachable":b["unreachable"].as_i64().unwrap()-a["unreachable"].as_i64().unwrap()})});
        x["delta_vs_reference"] = json!(deltas);
    }
    let default = model
        .economy_config
        .clone()
        .ok_or("Нет экономических параметров проекта")?;
    let validation = observed_validation(model, &basis, &default)?;
    let mut econ = Vec::new();
    for (name, percent) in [
        ("reference", 100),
        ("migration_low", settings.migration_low),
        ("migration_high", settings.migration_high),
    ] {
        cancelled(cancel)?;
        let mut cfg = default.clone();
        cfg.migration_out_per_1000 = default.migration_out_per_1000 * percent / 100;
        let report = e::solve(&basis, &cfg)?;
        let years=report.years.iter().map(|y|json!({"year":y.year,"population":y.population,"births":y.births,"deaths":y.deaths,"in_migration":y.in_migration,"out_migration":y.out_migration,"housing":y.dwelling_stock,"unmatched":y.unemployed})).collect::<Vec<_>>();
        if report.years[0].population != basis.population {
            return Err("S7 initialization mismatch".into());
        }
        econ.push(json!({"case":name,"migration_percent":percent,"migration_out_per_1000":cfg.migration_out_per_1000,"years":years,"fingerprint":sim::fingerprint(&report)?}));
    }
    let base_final = econ[0]["years"].as_array().unwrap().last().unwrap()["population"]
        .as_i64()
        .unwrap();
    for x in &mut econ {
        x["final_population_delta_vs_reference"] = json!(
            x["years"].as_array().unwrap().last().unwrap()["population"]
                .as_i64()
                .unwrap()
                - base_final
        );
    }
    let traffic = if settings.traffic {
        cancelled(cancel)?;
        let common = model
            .traffic_config
            .clone()
            .ok_or("Нет транспортных параметров проекта")?;
        if settings.car_capacity_low > common.car_capacity_per_hour
            || settings.car_capacity_high < common.car_capacity_per_hour
        {
            return Err("Нижняя/верхняя пропускная должна окружать базовую".into());
        }
        let (base, places, r) =
            residents::traffic_demand(&input, &residents::Settings::from_model(model)?)?;
        let legs = r
            .trips
            .iter()
            .filter(|x| x.mode.is_some())
            .cloned()
            .collect::<Vec<_>>();
        let demand = sim::fingerprint(&r)?;
        let mut cases = Vec::new();
        for (name, capacity) in [
            ("reference", common.car_capacity_per_hour),
            ("car_capacity_low", settings.car_capacity_low),
            ("car_capacity_high", settings.car_capacity_high),
        ] {
            cancelled(cancel)?;
            let mut cfg = common.clone();
            cfg.replay_units = 0;
            cfg.max_samples = 0;
            cfg.car_capacity_per_hour = capacity;
            let report = t::run(&base.graph, &places, &legs, &cfg, &BTreeSet::new(), &[])?;
            report.validate()?;
            if report.totals.attempted_people != legs.len() as u64 {
                return Err("S7 traffic demand mismatch".into());
            }
            cases.push(json!({"case":name,"car_capacity_per_hour":capacity,"totals":report.totals,"by_mode":report.by_mode}));
        }
        let reference = cases[0]["totals"].clone();
        for x in &mut cases {
            x["completed_delta_vs_reference"] = json!(
                x["totals"]["completed_people"].as_i64().unwrap()
                    - reference["completed_people"].as_i64().unwrap()
            );
            x["delay_delta_seconds_vs_reference"] = json!(x["totals"]["mean_delay_seconds"]
                .as_i64()
                .zip(reference["mean_delay_seconds"].as_i64())
                .map(|(a, b)| a - b));
        }
        Some(json!({"demand_fingerprint":demand,"legs":legs.len(),"cases":cases}))
    } else {
        None
    };
    cancelled(cancel)?;
    let source = sim::fingerprint(&(&basis_fp, &baseline_fp, &input.places))?;
    let counts = study
        .baseline
        .origins
        .iter()
        .map(|o| o.residents.iter().sum::<u32>())
        .sum::<u32>();
    if counts != basis.population {
        return Err("S7 origin population mismatch".into());
    }
    let mut report = json!({"schema":SCHEMA,"project":model.name,"currency":model.currency,"price_year":model.price_year,"conditional":true,"claim":"conditional_sensitivity_and_explicit_observation_comparison","holdout_count":validation["holdout_count"],"observed_validation":validation,"settings":settings,"evidence":evidence(model),"source_fingerprint":source,"baseline_fingerprint":baseline_fp,"initialization":{"population":basis.population,"settlements":places,"population_deviation":i64::from(basis.population)-i64::from(counts),"origin_count":study.baseline.origins.len(),"origin_population":counts,"role":"hard_seed_check_not_independent_validation"},"access":{"config":study.settings,"cases":access},"economy":{"source_fingerprint":basis_fp,"cases":econ},"traffic":traffic,"notes":[WARNING,"Одна переменная за раз. Не вероятности. S2, S4, S5 независимы, обратная связь отсутствует.","S2: условные визиты за выбранный горизонт, не уникальные жители. Одинаковые Base/A/B исходные допущения и бюджет при каждом факторе. S4 фиксированный синтетический S3 спрос, только пропускная способность авто. S5 только отток, не наблюдаемая миграция."]});
    report["report_fingerprint"] = json!(sim::fingerprint(&report)?);
    Ok(report)
}
pub(super) fn write(path: &Path, r: &Value) -> Result<(), String> {
    use std::io::Write;
    let bytes = serde_json::to_vec_pretty(r).map_err(|e| e.to_string())?;
    if bytes.len() > 16 * 1024 * 1024 {
        return Err("S7 report too large".into());
    }
    std::fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(path)
        .and_then(|mut f| f.write_all(&bytes))
        .map_err(|e| e.to_string())
}
fn read(path: &Path) -> Result<Value, String> {
    let meta = std::fs::symlink_metadata(path).map_err(|e| e.to_string())?;
    if !meta.is_file() || meta.len() > 16 * 1024 * 1024 {
        return Err("S7 report invalid size/type".into());
    }
    let v: Value = serde_json::from_reader(std::io::BufReader::new(
        std::fs::File::open(path).map_err(|e| e.to_string())?,
    ))
    .map_err(|e| e.to_string())?;
    let mut copy = v.clone();
    let fp = copy
        .as_object_mut()
        .and_then(|v| v.remove("report_fingerprint"))
        .ok_or("Missing fingerprint")?;
    if v["schema"] != SCHEMA || fp != sim::fingerprint(&copy)? {
        return Err("S7 fingerprint mismatch".into());
    }
    Ok(v)
}
pub(super) fn check(input: Input, traffic: bool) -> Result<Value, String> {
    let settings = Settings {
        traffic,
        ..Settings::from_model(input.project()?)?
    };
    let cancel = AtomicBool::new(false);
    let start = std::time::Instant::now();
    let r = compute(input.clone(), settings.clone(), &cancel)?;
    let solve_ms = start.elapsed().as_millis();
    let r2 = compute(input, settings, &cancel)?;
    if r != r2 {
        return Err("S7 determinism".into());
    }
    let path = std::env::temp_dir().join(format!("urbanthat-s7-{}.json", new_id()));
    write(&path, &r)?;
    let reopened = read(&path);
    let exclusive = write(&path, &r).is_err();
    let _ = std::fs::remove_file(path);
    if reopened? != r || !exclusive {
        return Err("S7 export roundtrip".into());
    }
    Ok(
        json!({"report":r,"deterministic":true,"export_roundtrip":true,"exclusive_save":true,"solve_ms":solve_ms}),
    )
}
#[derive(Default)]
pub(super) struct Panel {
    settings: Settings,
    report: Option<Value>,
    job: Option<Mutex<mpsc::Receiver<Result<Value, String>>>>,
    cancel: Option<Arc<AtomicBool>>,
    key: Option<(u64, u64, u64)>,
    job_key: Option<(u64, u64, u64)>,
    message: String,
    smoke_frames: u8,
}
fn display(ui: &mut egui::Ui, r: &Value) {
    ui.strong("Контроль и сравнение · без эмпирической подгонки");
    ui.label(format!(
        "Seed: {} жителей, {} поселений; отклонение = {}. Holdout = {}.",
        r["initialization"]["population"],
        r["initialization"]["settlements"],
        r["initialization"]["population_deviation"],
        r["holdout_count"]
    ));
    ui.small(format!("S2: условные визиты за {} дней (не уникальные жители); столбцы — число визитов с доступом ≤30 мин.",r["access"]["config"]["horizon_days"]));
    egui::Grid::new("s7_access").striped(true).show(ui, |ui| {
        for v in ["S2 · фактор", "Base ≤30мин", "A", "B"] {
            ui.strong(v);
        }
        ui.end_row();
        for x in r["access"]["cases"].as_array().into_iter().flatten() {
            ui.label(format!(
                "{} · {}/{}%",
                x["case"].as_str().unwrap_or(""),
                x["travel_percent"],
                x["slots_percent"]
            ));
            for i in 0..3 {
                ui.label(format!(
                    "{} ({:+})",
                    x["base_a_b"][i]["metrics"]["within_30"],
                    x["delta_vs_reference"][i]["within30"].as_i64().unwrap_or(0)
                ));
            }
            ui.end_row();
        }
    });
    ui.separator();
    egui::Grid::new("s7_economy").striped(true).show(ui, |ui| {
        for v in ["S5 · отток", "Жители в конце", "Нет места*"] {
            ui.strong(v);
        }
        ui.end_row();
        for x in r["economy"]["cases"].as_array().into_iter().flatten() {
            let y = x["years"]
                .as_array()
                .and_then(|y| y.last())
                .unwrap_or(&Value::Null);
            ui.label(format!(
                "{} · {}‰",
                x["case"].as_str().unwrap_or(""),
                x["migration_out_per_1000"]
            ));
            ui.label(format!(
                "{} ({:+})",
                y["population"],
                x["final_population_delta_vs_reference"]
                    .as_i64()
                    .unwrap_or(0)
            ));
            ui.label(y["unmatched"].to_string());
            ui.end_row();
        }
    });
    if let Some(t) = r["traffic"]["cases"].as_array() {
        egui::Grid::new("s7_traffic").striped(true).show(ui, |ui| {
            for v in ["S4 · пропускная", "Завершено", "Задержка, с"] {
                ui.strong(v);
            }
            ui.end_row();
            for x in t {
                ui.label(x["car_capacity_per_hour"].to_string());
                ui.label(x["totals"]["completed_people"].to_string());
                ui.label(x["totals"]["mean_delay_seconds"].to_string());
                ui.end_row();
            }
        });
    } else {
        ui.small("S4 не запускался (включите отдельную чувствительность).");
    }
    ui.collapsing(
        "Сопоставление наблюдений / калибровка",
        |ui| {
            ui.small(r["observed_validation"].to_string());
        },
    );
    ui.small("* Нет совпавшего места — модельное несовпадение рабочих мест, не официальная безработица. S5 — конец горизонта, не прогноз.");
    ui.small(format!(
        "Fingerprint {}",
        r["report_fingerprint"].as_str().unwrap_or("")
    ));
}
impl Panel {
    pub(super) fn show(
        &mut self,
        ui: &mut egui::Ui,
        plan: &Planning,
        streets: &StreetEditor,
        key: (u64, u64, u64),
        parent: Option<&winit::window::Window>,
    ) {
        if self.key != Some(key) {
            if let Some(c) = &self.cancel {
                c.store(true, Ordering::Release)
            }
            self.report = None;
            self.smoke_frames = 0;
            self.key = Some(key);
            if let Some(m) = &plan.simulation_inputs {
                self.settings = Settings::from_model(m).unwrap_or_default();
            }
            self.message = "Исходная ревизия обновилась".into();
        }
        let result = self
            .job
            .as_ref()
            .and_then(|rx| match rx.lock().ok()?.try_recv() {
                Ok(v) => Some(v),
                Err(mpsc::TryRecvError::Disconnected) => Some(Err("Worker disconnected".into())),
                _ => None,
            });
        if let Some(res) = result {
            let stopped = self
                .cancel
                .take()
                .is_some_and(|v| v.load(Ordering::Acquire));
            self.job = None;
            if self.job_key.take() != Some(key) {
                self.message = "Исходная ревизия обновилась".into();
            } else {
                match res {
                    Ok(r) if !stopped => {
                        self.report = Some(r);
                        self.smoke_frames = 0;
                        self.message = "Готово, источник не изменён".into()
                    }
                    Ok(_) => self.message = "Расчёт отменён".into(),
                    Err(e) => self.message = e,
                }
            }
        }
        ui.heading("Достоверность · S7");
        ui.label(WARNING);
        if !plan.simulation_configured() {
            ui.label("Заполните «Данные проекта».");
            return;
        }
        let model = plan.simulation_inputs.as_ref().unwrap();
        ui.collapsing("Реестр источников", |ui| {
            if model.evidence_s7.is_null() {
                ui.label("Наблюдения не внесены");
            }
            for x in evidence(model)["register"].as_array().into_iter().flatten() {
                ui.label(format!(
                    "{} · {} · {}",
                    x["id"].as_str().unwrap_or(""),
                    x["role"].as_str().unwrap_or(""),
                    x["date"].as_str().unwrap_or("")
                ));
                ui.small(format!("{} · {} · {}", x["value"], x["unit"], x["sources"]));
                ui.small(x["interpretation"].as_str().unwrap_or(""));
            }
        });
        ui.collapsing("Неизвестные наблюдения (null)", |ui| {
            for x in evidence(model)["gaps"].as_array().into_iter().flatten() {
                ui.label(format!(
                    "{} · {}",
                    x["id"].as_str().unwrap_or(""),
                    x["request"].as_str().unwrap_or("")
                ));
            }
        });
        let smoke = std::env::args().any(|a| a == "--calibration-ui-smoke");
        if smoke {
            ui.colored_label(
                ui.visuals().warn_fg_color,
                "QA · синтетическая сетка, не география района",
            );
        }
        ui.add_enabled_ui(self.job.is_none(), |ui| {
            for (name, v, range) in [
                ("Время пути ↓ %", &mut self.settings.travel_low, 50..=100),
                ("Время пути ↑ %", &mut self.settings.travel_high, 100..=200),
                ("Ёмкость услуг ↓ %", &mut self.settings.slots_low, 25..=100),
                (
                    "Ёмкость услуг ↑ %",
                    &mut self.settings.slots_high,
                    100..=200,
                ),
                ("Отток ↓ %", &mut self.settings.migration_low, 0..=100),
                ("Отток ↑ %", &mut self.settings.migration_high, 100..=200),
            ] {
                field(ui, name, v, range);
            }
            ui.checkbox(&mut self.settings.traffic, "Добавить S4 (дольше)");
            if self.settings.traffic {
                field(
                    ui,
                    "Авто ёмкость ↓/час",
                    &mut self.settings.car_capacity_low,
                    0..=100000,
                );
                field(
                    ui,
                    "Авто ёмкость ↑/час",
                    &mut self.settings.car_capacity_high,
                    0..=100000,
                );
            }
            if ui.button("Вычислить чувствительность").clicked()
                || (smoke && self.report.is_none() && self.message == "Исходная ревизия обновилась")
            {
                let input = plan.residents_input(streets);
                let settings = self.settings.clone();
                let c = Arc::new(AtomicBool::new(false));
                self.cancel = Some(c.clone());
                let (tx, rx) = mpsc::channel();
                self.job = Some(Mutex::new(rx));
                self.job_key = Some(key);
                self.message = "Вычисление".into();
                if smoke {
                    eprintln!("S7_UI_START");
                }
                self.report = None;
                std::thread::spawn(move || {
                    let _ = tx.send(compute(input, settings, &c));
                });
            }
        });
        if self.job.is_some() {
            if ui.button("Отменить после текущего случая").clicked() {
                if let Some(c) = &self.cancel {
                    c.store(true, Ordering::Release)
                }
                self.message = "Отмена запрошена".into();
            }
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(100));
        }
        ui.small(&self.message);
        if smoke
            && self.job.is_none()
            && self.report.is_none()
            && self.message != "Исходная ревизия обновилась"
        {
            eprintln!("S7 smoke: {}", self.message);
            std::process::exit(1);
        }
        if let Some(r) = &self.report {
            if r["settings"] != json!(self.settings) {
                ui.colored_label(
                    Color32::YELLOW,
                    "Настройки изменены; ниже предыдущий снимок.",
                );
            }
            if ui.button("Сохранить аудит JSON (новый файл)").clicked() {
                if let Some(p) = dialog(parent)
                    .add_filter("S7 JSON", &["json"])
                    .set_file_name("validation-s7.json")
                    .save_file()
                {
                    self.message = write(&p, r).map_or_else(|e| e, |_| "Сохранено".into());
                }
            }
            display(ui, r);
            if smoke {
                self.smoke_frames = self.smoke_frames.saturating_add(1);
                if self.smoke_frames >= 8 {
                    if self.smoke_frames == 8 {
                        eprintln!("S7_UI_READY");
                    }
                    mark_smoke_ready();
                } else {
                    ui.ctx().request_repaint();
                }
            }
        }
    }
}
pub(super) fn frame(plan: &Planning, streets: &StreetEditor) -> Result<image::RgbImage, String> {
    let r = compute(
        plan.residents_input(streets),
        Settings::from_model(
            plan.simulation_inputs
                .as_ref()
                .ok_or("Нет данных проекта")?,
        )?,
        &AtomicBool::new(false),
    )?;
    Ok(crate::phases::offscreen(|ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.heading("S7 · реальная модель проекта / offscreen");
            ui.label(WARNING);
            display(ui, &r);
        });
    }))
}
#[test]
fn bounds_cancellation() {
    let mut s = Settings::default();
    s.travel_low = 0;
    assert!(s.validate().is_err());
    assert!(compute(fixture_input(), Settings::default(), &AtomicBool::new(true)).is_err());
}

impl Panel {
    pub(super) fn save_to_model(&self, m: &mut ProjectInputs) {
        m.s7_settings = Some(self.settings.clone());
    }
}

#[test]
fn synthetic_fit_uses_calibration_only_and_never_seed_or_holdout() {
    use project_inputs::{ValidationMetric as M, ValidationRole as R, ValidationTarget as V};
    let input = fixture_input();
    let mut model = input.project().unwrap().clone();
    let basis = model.economy_basis.clone().unwrap();
    let common = model.economy_config.clone().unwrap();
    let mut generated = common.clone();
    generated.migration_out_per_1000 = 20;
    let r = e::solve(&basis, &generated).unwrap();
    let p = provenance(
        "SYNTHETIC ALGORITHM TEST ONLY",
        "synthetic years",
        "Generated scenario target for a unit test; not empirical data",
        false,
    );
    model.validation_targets = vec![
        V {
            id: "fit".into(),
            metric: M::Population,
            role: R::Calibration,
            year: basis.year + 1,
            observed: u64::from(r.years[1].population),
            unit: "persons".into(),
            scope: "project".into(),
            provenance: p.clone(),
        },
        V {
            id: "holdout".into(),
            metric: M::Population,
            role: R::Holdout,
            year: basis.year + 2,
            observed: u64::from(r.years[2].population) + 7,
            unit: "persons".into(),
            scope: "project".into(),
            provenance: p.clone(),
        },
        V {
            id: "seed".into(),
            metric: M::Population,
            role: R::Calibration,
            year: basis.year,
            observed: 0,
            unit: "persons".into(),
            scope: "project".into(),
            provenance: p,
        },
    ];
    model.migration_fit_candidates = vec![30, 10, 20];
    let v = observed_validation(&model, &basis, &common).unwrap();
    assert_eq!(v["selected_migration_out_per_1000"], 20);
    assert_eq!(v["holdout_count"], 1);
    assert_eq!(v["rows"][0]["used_for_fit"], true);
    assert_eq!(v["rows"][1]["used_for_fit"], false);
    assert_eq!(v["rows"][1]["fitted_error"], -7);
    assert_eq!(v["rows"][2]["status"], "outside_independent_year_range");
}
