//! S5 annual scenarios; source model read-only, independent versioned JSON.
use super::*;
use sim::economy as e;
const LIMIT: u64 = 8 * 1024 * 1024;
const WARNING:&str="Условные проектные демографические и экономические допущения; не прогноз. Источники и валюта/год цен определяются данными проекта.";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Settings {
    common: e::Config,
    age_weights: [u32; 4],
    a_new_units: u32,
    a_retired: u32,
    a_migration_out: u32,
    b_jobs_delta: [i32; 4],
    b_migration_out: u32,
}
impl Default for Settings {
    fn default() -> Self {
        let common = e::Config::default();
        Self {
            age_weights: [180, 240, 370, 210],
            a_new_units: 100,
            a_retired: 20,
            a_migration_out: common.migration_out_per_1000,
            b_jobs_delta: [10, 20, 30, 10],
            b_migration_out: common.migration_out_per_1000,
            common,
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Snapshot {
    schema: String,
    #[serde(default)]
    currency: String,
    #[serde(default)]
    price_year: u32,
    settings: Settings,
    source_fingerprint: String,
    source_places: usize,
    comparison: e::Comparison,
    evidence: serde_json::Value,
}
impl Settings {
    fn from_model(m: &ProjectInputs) -> Result<Self, String> {
        if let Some(s) = &m.economy_settings {
            let mut s = s.clone();
            s.common = m
                .economy_config
                .clone()
                .ok_or("Нет экономических условий")?;
            s.age_weights = m
                .economy_basis
                .as_ref()
                .ok_or("Нет демографической базы")?
                .age_weights;
            return Ok(s);
        }
        let common = m
            .economy_config
            .clone()
            .ok_or("Задайте исходные экономические допущения")?;
        let basis = m
            .economy_basis
            .as_ref()
            .ok_or("Задайте демографический контроль S5")?;
        Ok(Self {
            age_weights: basis.age_weights,
            a_new_units: m.economy_a_new_units.ok_or("Задайте сценарий жилья A")?,
            a_retired: m.economy_a_retired.ok_or("Задайте выбытие жилья A")?,
            a_migration_out: m.economy_a_migration_out.ok_or("Задайте отток A")?,
            b_jobs_delta: m.economy_b_jobs_delta.ok_or("Задайте сценарий мест B")?,
            b_migration_out: m.economy_b_migration_out.ok_or("Задайте отток B")?,
            common,
        })
    }
}
pub(super) fn input_basis(input: &Input) -> Result<(e::Basis, String, usize), String> {
    let model = input.project()?;
    let basis = model
        .economy_basis
        .clone()
        .ok_or("Нет демографической базы S5 в проекте")?;
    let total = model
        .origins
        .iter()
        .map(|r| u64::from(r.residents))
        .sum::<u64>();
    if total != u64::from(basis.population) || total == 0 {
        return Err(format!("Население геометрических точек {} не совпадает с контрольным S5 {}. Исправьте данные проекта.",total,basis.population));
    }
    for x in &model.origins {
        if !input.places.iter().any(|d| d.id == x.object_id) {
            return Err(format!("Нет объекта населения {}", x.object_id));
        }
    }
    Ok((
        basis.clone(),
        sim::fingerprint(&(&basis, &model.origins, &input.places))?,
        model.origins.len(),
    ))
}
fn compute(input: &Input, settings: &Settings) -> Result<Snapshot, String> {
    let (mut basis, source_fingerprint, source_places) = input_basis(input)?;
    let changed = basis.age_weights != settings.age_weights;
    basis.age_weights = settings.age_weights;
    if changed {
        basis.age_basis.basis=format!("Условные относительные возрастные веса {:?}; внутри интервала равные веса, не возрастная статистика",settings.age_weights);
        basis.age_basis.conditional = true;
    }
    let mut a = settings.common.clone();
    a.annual_new_units = settings.a_new_units;
    a.annual_retired_units = settings.a_retired;
    a.migration_out_per_1000 = settings.a_migration_out;
    let mut b = settings.common.clone();
    b.annual_jobs_delta = settings.b_jobs_delta;
    b.migration_out_per_1000 = settings.b_migration_out;
    let comparison = e::compare(&basis, &settings.common, &a, &b)?;
    Ok(Snapshot {
        schema: e::SCHEMA.into(),
        currency: input.project()?.currency.clone(),
        price_year: input.project()?.price_year,
        settings: settings.clone(),
        source_fingerprint,
        source_places,
        comparison,
        evidence: input.project()?.evidence_s5.clone(),
    })
}
fn save(path: &Path, s: &Snapshot) -> Result<(), String> {
    use std::io::Write;
    if !path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("json"))
    {
        return Err("Выберите отдельный новый JSON-файл; проект .urbanthat не изменяется".into());
    }
    let bytes = serde_json::to_vec(s).map_err(|e| e.to_string())?;
    if bytes.len() as u64 > LIMIT {
        return Err("Снимок слишком большой".into());
    }
    let mut f = std::fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(path)
        .map_err(|e| e.to_string())?;
    let result = f.write_all(&bytes).and_then(|_| f.sync_all());
    drop(f);
    if result.is_err() {
        let _ = std::fs::remove_file(path);
    }
    result.map_err(|e| e.to_string())
}
fn load(path: &Path, input: &Input) -> Result<Snapshot, String> {
    use std::io::Read;
    let mut bytes = vec![];
    std::fs::File::open(path)
        .and_then(|f| f.take(LIMIT + 1).read_to_end(&mut bytes))
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > LIMIT {
        return Err("Снимок слишком большой".into());
    }
    let saved: Snapshot = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
    if saved.schema != e::SCHEMA {
        return Err("Неизвестная версия S5".into());
    }
    let actual = compute(input, &saved.settings)?;
    if actual != saved {
        return Err(
            "Снимок не соответствует этому источнику, параметрам или повторному расчёту".into(),
        );
    }
    Ok(actual)
}
#[derive(Default)]
pub(super) struct Panel {
    model_key: Option<(u64, u64)>,
    settings: Settings,
    snapshot: Option<Snapshot>,
    key: Option<(u64, u64, u64)>,
    year: usize,
    variant: usize,
    metric: usize,
    message: String,
    smoke_frames: u8,
}
fn rub(v: u64) -> String {
    format!("{:.2} млн ден. ед.", v as f64 / 1_000_000.)
}
fn drag_i(ui: &mut egui::Ui, label: &str, v: &mut i32) {
    ui.horizontal_wrapped(|ui| {
        ui.label(label);
        ui.add(egui::DragValue::new(v).range(-100000..=100000));
    });
}
fn metrics(row: &e::Year, m: usize) -> f64 {
    match m {
        0 => row.population as f64,
        1 => row.households_unhoused as f64,
        2 => row.unemployed as f64,
        _ => row.local_other_consumption_rub as f64 / 1_000_000.,
    }
}
fn chart(ui: &mut egui::Ui, r: &[&e::Report; 3], metric: usize, selected: usize) {
    let size = egui::vec2(ui.available_width().max(100.), 110.);
    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    let p = ui.painter_at(rect);
    let inner = rect.shrink(13.);
    p.rect_filled(rect, 4., Color32::from_rgb(32, 38, 48));
    let max = r
        .iter()
        .flat_map(|x| x.years.iter().map(|row| metrics(row, metric)))
        .fold(1_f64, f64::max);
    let min = r
        .iter()
        .flat_map(|x| x.years.iter().map(|row| metrics(row, metric)))
        .fold(max, f64::min);
    let span = (max - min).max(1.);
    let xy = |i: usize, v: f64| {
        egui::pos2(
            inner.left() + inner.width() * i as f32 / (r[0].years.len() - 1).max(1) as f32,
            inner.bottom() - inner.height() * ((v - min) / span) as f32,
        )
    };
    for (k, report) in r.iter().enumerate() {
        let color = [
            Color32::LIGHT_GRAY,
            Color32::from_rgb(98, 190, 255),
            Color32::from_rgb(235, 191, 76),
        ][k];
        for (i, w) in report.years.windows(2).enumerate() {
            p.line_segment(
                [
                    xy(i, metrics(&w[0], metric)),
                    xy(i + 1, metrics(&w[1], metric)),
                ],
                egui::Stroke::new(1.7_f32, color),
            );
        }
        let v = xy(selected, metrics(&report.years[selected], metric));
        p.circle_filled(v, 3., color);
    }
    p.text(
        inner.left_top(),
        egui::Align2::LEFT_TOP,
        format!("{max:.0}"),
        egui::FontId::proportional(10.),
        Color32::LIGHT_GRAY,
    );
    p.text(
        inner.left_bottom(),
        egui::Align2::LEFT_BOTTOM,
        format!("{min:.0}"),
        egui::FontId::proportional(10.),
        Color32::LIGHT_GRAY,
    );
}
fn result_ui(
    ui: &mut egui::Ui,
    s: &Snapshot,
    year: &mut usize,
    variant: &mut usize,
    metric: &mut usize,
) {
    let r = [&s.comparison.baseline, &s.comparison.a, &s.comparison.b];
    let n = r[0].years.len();
    *year = (*year).min(n - 1);
    ui.heading("Годовой горизонт · Baseline / A / B");
    ui.horizontal_wrapped(|ui| {
        let dark = ui.visuals().dark_mode;
        ui.colored_label(ui.visuals().text_color(), "Base");
        ui.colored_label(
            if dark {
                Color32::from_rgb(98, 190, 255)
            } else {
                Color32::from_rgb(18, 99, 175)
            },
            "A · жильё",
        );
        ui.colored_label(
            if dark {
                Color32::from_rgb(235, 191, 76)
            } else {
                Color32::from_rgb(158, 95, 5)
            },
            "B · рабочие места",
        );
    });
    ui.horizontal_wrapped(|ui| {
        for (i, label) in [
            "Население",
            "Дефицит жилья",
            "Без работы",
            "Лок. потребление",
        ]
        .into_iter()
        .enumerate()
        {
            ui.selectable_value(metric, i, label);
        }
    });
    chart(ui, &r, *metric, *year);
    ui.horizontal(|ui| {
        ui.add(egui::Slider::new(year, 0..=n - 1).text("Лет от базы"));
        ui.strong(r[0].years[*year].year.to_string());
    });
    let yy = [&r[0].years[*year], &r[1].years[*year], &r[2].years[*year]];
    egui::Grid::new("economy_table")
        .striped(true)
        .min_col_width(65.)
        .show(ui, |ui| {
            ui.label("Показатель");
            for t in ["Base", "A", "B"] {
                ui.strong(t);
            }
            ui.end_row();
            macro_rules! row {
                ($label:expr,$f:ident) => {{
                    ui.label($label);
                    for y in yy {
                        ui.label(y.$f.to_string());
                    }
                    ui.end_row();
                }};
            }
            row!("Жителей", population);
            row!("Рождений", births);
            row!("Смертей", deaths);
            row!("Прибыло", in_migration);
            row!("Выбыло", out_migration);
            row!("Домохозяйств (модель)", households);
            row!("Единиц жилья", dwelling_stock);
            row!("Вакантных", vacant);
            row!("Без отдельного жилья*", households_unhoused);
            row!("Рабочая сила", labor_force);
            row!("Без совпавшего места*", unemployed);
            row!("Свободных мест*", unfilled);
            ui.label("Доход домохозяйств");
            for y in yy {
                ui.label(rub(y.total_income_rub));
            }
            ui.end_row();
            ui.label("Лок. иное потребление");
            for y in yy {
                ui.label(rub(y.local_other_consumption_rub));
            }
            ui.end_row();
            ui.label("CAPEX жилищ (частный*)");
            for y in yy {
                ui.label(rub(y.private_housing_capex_rub));
            }
            ui.end_row();
        });
    ui.small("* Условные агрегаты, не наблюдения бездомности, регистрации безработицы или сделок.");
    let lo = s.comparison.sensitivity[0].years[*year].population;
    let hi = s.comparison.sensitivity[1].years[*year].population;
    ui.label(format!(
        "Чувствительность Baseline к миграции ±20%: {}–{} жителей (не доверительный интервал).",
        lo.min(hi),
        lo.max(hi)
    ));
    ui.horizontal_wrapped(|ui| {
        for (i, v) in ["Base", "A", "B"].into_iter().enumerate() {
            ui.selectable_value(variant, i, v);
        }
    });
    let row = yy[*variant];
    ui.collapsing("Когорты возраста и пола", |ui| {
        for (low, high) in [(0, 17), (18, 39), (40, 64), (65, 100)] {
            let female: u32 = row
                .cohorts
                .iter()
                .filter(|x| (low..=high).contains(&x.age))
                .map(|x| x.female)
                .sum();
            let male: u32 = row
                .cohorts
                .iter()
                .filter(|x| (low..=high).contains(&x.age))
                .map(|x| x.male)
                .sum();
            ui.label(format!(
                "{low}–{high}{}: {} · ж {female} / м {male}",
                if high == 100 { "+" } else { "" },
                female + male
            ));
        }
    });
    ui.collapsing(
        "Секторное совпадение и занятость",
        |ui| {
            for i in 0..4 {
                ui.label(format!(
                    "{}: спрос {} / места {} / совпало {} / изменение мест {:+}",
                    e::SECTORS[i],
                    row.labor_by_sector[i],
                    row.jobs[i],
                    row.matched[i],
                    row.job_delta_realized[i]
                ));
            }
        },
    );
    ui.collapsing("Прозрачный годовой баланс домохозяйств",|ui|{
        ui.label(format!("Заработки {} + прочие доходы {} = {}",rub(row.wage_income_rub),rub(row.nonlabor_income_rub),rub(row.total_income_rub)));
        ui.label(format!("Жильё {} + лок. потребление {} + внешнее {} + остаток {}.",rub(row.housing_expense_rub),rub(row.local_other_consumption_rub),rub(row.external_other_consumption_rub),rub(row.residual_income_rub)));
        ui.label(format!("Непокрытые жилищные расходы {}. Средняя условная нагрузка: {}.",rub(row.housing_shortfall_rub),row.mean_housing_burden_per_1000.map(|v|format!("{:.1}%",v as f64/10.)).unwrap_or("нет дохода".into())));
        ui.small("CAPEX строительства отдельный условный расход инвестора, не вычитается из дохода домохозяйств и не является бюджетом. Нет полного баланса фирм/налогов, рыночной цены и мультипликатора.");
    });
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
        let smoke = std::env::args().any(|x| x == "--economy-ui-smoke");
        ui.heading("Население и экономика · S5");
        ui.small(WARNING);
        let Some(model) = plan.simulation_inputs.as_ref() else {
            ui.colored_label(Color32::LIGHT_RED, "Заполните «Данные проекта»");
            return;
        };
        let defaults = match Settings::from_model(model) {
            Ok(v) => v,
            Err(e) => {
                ui.colored_label(Color32::LIGHT_RED, e);
                return;
            }
        };
        let mk = (key.0, plan.simulation_stamp());
        if self.model_key != Some(mk) {
            self.model_key = Some(mk);
            self.settings = defaults.clone();
        }
        ui.label(format!(
            "{} · год цен {} · {}",
            model.name, model.price_year, model.currency
        ));
        ui.collapsing("Наблюдения из проекта", |ui| {
            ui.small(model.evidence_s5.to_string());
        });
        if smoke {
            ui.colored_label(
                ui.visuals().warn_fg_color,
                "QA · СИНТЕТИЧЕСКАЯ СЕТКА; официальная численность только контроль",
            );
        }
        ui.collapsing("Общие исходные допущения", |ui| {
            for (i, name) in ["0–17", "18–39", "40–64", "65+"].into_iter().enumerate() {
                field(
                    ui,
                    &format!("Условный вес возраста · {name}"),
                    &mut self.settings.age_weights[i],
                    0..=1000,
                );
            }
            let c = &mut self.settings.common;
            field(ui, "Горизонт, лет", &mut c.years, 1..=30);
            field(
                ui,
                "Рождений / 1000 женщин 15–49",
                &mut c.birth_per_1000_women,
                0..=200,
            );
            for (i, name) in ["0–17", "18–39", "40–64", "65+"].into_iter().enumerate() {
                field(
                    ui,
                    &format!("Смертей / 1000 · {name}"),
                    &mut c.death_per_1000_age[i],
                    0..=1000,
                );
            }
            field(ui, "Прибыло / 1000", &mut c.migration_in_per_1000, 0..=100);
            field(ui, "Выбыло / 1000", &mut c.migration_out_per_1000, 0..=100);
            field(
                ui,
                "Человек на домохозяйство ×100",
                &mut c.household_size_x100,
                100..=1000,
            );
            field(
                ui,
                "Начальная вакантность ‰",
                &mut c.initial_vacancy_per_1000,
                0..=500,
            );
            field(
                ui,
                "Новые единицы жилья / год",
                &mut c.annual_new_units,
                0..=100000,
            );
            field(
                ui,
                "Выбытие единиц / год",
                &mut c.annual_retired_units,
                0..=100000,
            );
            field(
                ui,
                "Участие в рабочей силе 18–64 ‰",
                &mut c.participation_per_1000,
                0..=1000,
            );
            for i in 0..4 {
                ui.label(e::SECTORS[i]);
                field(
                    ui,
                    "Относительный вес профессии",
                    &mut c.sector_weights[i],
                    0..=1000,
                );
                field(
                    ui,
                    "Исходные условные места",
                    &mut c.initial_jobs[i],
                    0..=1000000,
                );
                drag_i(ui, "Изменение мест / год", &mut c.annual_jobs_delta[i]);
                field(
                    ui,
                    "Средняя зарплата, ден. ед./мес",
                    &mut c.monthly_wage_rub[i],
                    0..=10000000,
                );
            }
            field(
                ui,
                "Прочие доходы, ден. ед./чел/мес",
                &mut c.monthly_nonlabor_rub_per_person,
                0..=10000000,
            );
            field(
                ui,
                "Стоимость жилья, ден. ед./занятую единицу/мес",
                &mut c.monthly_housing_cost_rub,
                0..=10000000,
            );
            field(
                ui,
                "Доля иных расходов после жилья ‰",
                &mut c.consumption_share_per_1000,
                0..=1000,
            );
            field(
                ui,
                "Доля локального иного потребления ‰",
                &mut c.local_consumption_share_per_1000,
                0..=1000,
            );
            field(
                ui,
                "CAPEX единицы жилья ден. ед.",
                &mut c.housing_unit_capex_rub,
                0..=100000000,
            );
        });
        ui.collapsing(
            "A · условная жилищная программа",
            |ui| {
                field(
                    ui,
                    "Новые единицы/год",
                    &mut self.settings.a_new_units,
                    0..=100000,
                );
                field(
                    ui,
                    "Выбытие единиц/год",
                    &mut self.settings.a_retired,
                    0..=100000,
                );
                field(
                    ui,
                    "Выбыло жителей /1000",
                    &mut self.settings.a_migration_out,
                    0..=100,
                );
            },
        );
        ui.collapsing(
            "B · условная программа занятости",
            |ui| {
                for i in 0..4 {
                    drag_i(ui, e::SECTORS[i], &mut self.settings.b_jobs_delta[i]);
                }
                field(
                    ui,
                    "Выбыло жителей /1000",
                    &mut self.settings.b_migration_out,
                    0..=100,
                );
            },
        );
        // Like the other simulation smoke tests, wait for the production geometry
        // rebuild. An early calculation can precede streets.revision increment.
        let auto = smoke
            && !plan.dirty
            && !streets.dirty
            && (self.snapshot.is_none() || self.key != Some(key));
        if ui.button("Рассчитать Base / A / B").clicked() || auto {
            match compute(&plan.simulation_input(streets), &self.settings) {
                Ok(s) => {
                    self.year = s.settings.common.years as usize;
                    self.snapshot = Some(s);
                    self.key = Some(key);
                    self.smoke_frames = 0;
                    self.message = "Готово. Исходный проект не изменён.".into();
                    if smoke {
                        println!("S5_UI_READY / settled geometry");
                    }
                }
                Err(e) => {
                    self.message = e;
                    if smoke {
                        eprintln!("S5 smoke calculation: {}", self.message);
                        std::process::exit(1);
                    }
                }
            }
        }
        if smoke && self.key != Some(key) {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(100));
        }
        ui.horizontal_wrapped(|ui| {
            if ui.button("Загрузить отдельный JSON S5").clicked() {
                if let Some(path) = dialog(parent).add_filter("JSON", &["json"]).pick_file() {
                    match load(&path, &plan.simulation_input(streets)) {
                        Ok(s) => {
                            self.settings = s.settings.clone();
                            self.year = s.settings.common.years as usize;
                            self.snapshot = Some(s);
                            self.key = Some(key);
                            self.message = "Снимок проверен повторным расчётом.".into();
                        }
                        Err(e) => self.message = e,
                    }
                }
            }
            if self.key == Some(key)
                && self
                    .snapshot
                    .as_ref()
                    .is_some_and(|s| s.settings == self.settings)
                && ui.button("Сохранить JSON S5").clicked()
            {
                if let Some(path) = dialog(parent)
                    .add_filter("JSON", &["json"])
                    .set_file_name("urbanthat-economy-s5.json")
                    .save_file()
                {
                    self.message = match save(&path, self.snapshot.as_ref().unwrap()) {
                        Ok(()) => "Сохранён отдельный снимок.".into(),
                        Err(e) => e,
                    }
                }
            }
        });
        ui.label(&self.message);
        if let Some(s) = &self.snapshot {
            if self.key != Some(key) {
                ui.colored_label(Color32::LIGHT_RED, "Источник изменился, пересчитайте S5.");
                return;
            }
            if s.settings != self.settings {
                ui.colored_label(
                    ui.visuals().warn_fg_color,
                    "Параметры изменились. Показан предыдущий расчёт.",
                );
            }
            result_ui(ui, s, &mut self.year, &mut self.variant, &mut self.metric);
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
pub(super) fn check(input: Input) -> Result<serde_json::Value, String> {
    let t = std::time::Instant::now();
    let s = compute(&input, &Settings::from_model(input.project()?)?)?;
    let solve_us = t.elapsed().as_micros();
    let t = std::time::Instant::now();
    let repeat = compute(&input, &s.settings)?;
    let repeat_us = t.elapsed().as_micros();
    if s != repeat {
        return Err("S5 nondeterministic".into());
    }
    let dir = std::env::temp_dir().join(format!("urbanthat-economy-{}", new_id()));
    std::fs::create_dir(&dir).map_err(|x| x.to_string())?;
    let path = dir.join("scenario.json");
    let disk = (|| {
        save(&path, &s)?;
        let n = std::fs::metadata(&path).map_err(|e| e.to_string())?.len();
        if save(&path, &s).is_ok() || load(&path, &input)? != s {
            return Err("S5 persistence".into());
        }
        Ok::<u64, String>(n)
    })();
    let _ = std::fs::remove_dir_all(dir);
    let bytes = disk?;
    let summary = |r: &e::Report| {
        r.years.iter().map(|y|serde_json::json!({"year":y.year,"population":y.population,"births":y.births,"deaths":y.deaths,"in":y.in_migration,"out":y.out_migration,"housing":y.dwelling_stock,"households":y.households,"unhoused":y.households_unhoused,"vacant":y.vacant,"labor":y.labor_force,"unemployed":y.unemployed,"jobs":y.jobs,"matched":y.matched,"total_income_rub":y.total_income_rub,"local_consumption_rub":y.local_other_consumption_rub,"housing_capex_rub":y.private_housing_capex_rub})).collect::<Vec<_>>()
    };
    Ok(
        serde_json::json!({"schema":e::SCHEMA,"places":s.source_places,"source_fingerprint":s.source_fingerprint,"snapshot_fingerprint":sim::fingerprint(&s)?,"population":s.comparison.baseline.years[0].population,"baseline":summary(&s.comparison.baseline),"a":summary(&s.comparison.a),"b":summary(&s.comparison.b),"sensitivity":s.comparison.sensitivity.iter().map(summary).collect::<Vec<_>>(),"deterministic":true,"snapshot_save_reopen":true,"exclusive_save":true,"snapshot_bytes":bytes,"solve_us":solve_us,"repeat_us":repeat_us,"conditional":true}),
    )
}

pub(super) fn frame(plan: &Planning, streets: &StreetEditor) -> Result<image::RgbImage, String> {
    let settings = Settings::from_model(
        plan.simulation_inputs
            .as_ref()
            .ok_or("Нет данных проекта")?,
    )?;
    let snapshot = compute(&plan.simulation_input(streets), &settings)?;
    let key = (1, streets.revision, plan.simulation_stamp());
    let mut panel = Panel {
        settings,
        snapshot: Some(snapshot),
        key: Some(key),
        year: 10,
        ..Default::default()
    };
    Ok(crate::phases::offscreen(|ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.strong("OFFSCREEN · фактическая исходная модель района / условный S5");
            egui::ScrollArea::vertical().show(ui, |ui| panel.show(ui, plan, streets, key, None));
        });
    }))
}

impl Panel {
    pub(super) fn save_to_model(&self, m: &mut ProjectInputs) {
        m.economy_config = Some(self.settings.common.clone());
        if let Some(b) = &mut m.economy_basis {
            if b.age_weights != self.settings.age_weights {
                b.age_weights = self.settings.age_weights;
                b.age_basis.conditional = true;
                b.age_basis.basis = "Изменённые пользователем условные возрастные веса".into();
            }
        }
        m.economy_settings = Some(self.settings.clone());
    }
}
