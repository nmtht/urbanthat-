//! Authoritative project-scoped simulation inputs. Optional in legacy projects.
//! No geographic dataset, currency or observed control is compiled into the application.
use super::*;
use serde_json::Value;
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Population {
    pub object_id: u64,
    pub residents: u32,
    #[serde(default)]
    pub alternative_residents: Option<u32>,
    pub provenance: sim::Provenance,
    #[serde(default)]
    pub alternative_provenance: Option<sim::Provenance>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum CapacityKind {
    Local,
    Branch,
    Hub,
    Fixed,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct ServiceInput {
    pub object_id: u64,
    pub tag: u64,
    pub label: String,
    pub capacity_kind: CapacityKind,
    pub annual_slots: u32,
    pub provenance: sim::Provenance,
    pub capacity_basis: sim::Provenance,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct DestinationInput {
    pub object_id: u64,
    pub purpose: sim::residents::Purpose,
    pub daily_capacity: u32,
    pub provenance: sim::Provenance,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum ValidationMetric {
    Population,
    HousingUnits,
    MatchedJobs,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum ValidationRole {
    Calibration,
    Holdout,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct ValidationTarget {
    pub id: String,
    pub metric: ValidationMetric,
    pub role: ValidationRole,
    pub year: u32,
    pub observed: u64,
    pub unit: String,
    pub scope: String,
    pub provenance: sim::Provenance,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct ProjectInputs {
    pub schema: u32,
    pub name: String,
    pub currency: String,
    pub as_of: String,
    pub price_year: u32,
    pub authority: String,
    pub population_basis: Option<sim::Provenance>,
    pub budget_basis: Option<sim::Provenance>,
    pub origins: Vec<Population>,
    pub services: Vec<ServiceInput>,
    pub hub_service_id: u64,
    pub access: Option<Config>,
    pub source_notes: Vec<String>,
    pub economy_basis: Option<sim::economy::Basis>,
    pub economy_config: Option<sim::economy::Config>,
    pub economy_a_new_units: Option<u32>,
    pub economy_a_retired: Option<u32>,
    pub economy_a_migration_out: Option<u32>,
    pub economy_b_jobs_delta: Option<[i32; 4]>,
    pub economy_b_migration_out: Option<u32>,
    pub traffic_capacity_percent_a: Option<u32>,
    pub traffic_peak_percent_b: Option<u32>,
    pub residents_config: Option<sim::residents::Config>,
    pub traffic_config: Option<sim::traffic::Config>,
    pub infer_osm_destinations: bool,
    pub destinations: Vec<DestinationInput>,
    pub resident_work_capacity: Option<u32>,
    pub resident_school_capacity: Option<u32>,
    pub resident_other_capacity: Option<u32>,
    pub resident_service_extra_a: Option<u32>,
    pub resident_service_extra_b: Option<u32>,
    pub resident_target_b: Option<u64>,
    pub shuttle_stops: [u64; 3],
    pub shuttle_provenance: Option<sim::Provenance>,
    pub governance_book: Option<sim::governance::Book>,
    pub governance_date: Option<u32>,
    pub governance_traffic: Option<bool>,
    pub residents_settings: Option<residents::Settings>,
    pub traffic_settings: Option<traffic::Settings>,
    pub economy_settings: Option<economy::Settings>,
    pub s7_settings: Option<calibration::Settings>,
    pub evidence_s5: Value,
    pub evidence_s6: Value,
    pub evidence_s7: Value,
    pub validation_targets: Vec<ValidationTarget>,
    pub migration_fit_candidates: Vec<u32>,
}
impl Default for ProjectInputs {
    fn default() -> Self {
        Self {
            schema: 1,
            name: String::new(),
            currency: String::new(),
            as_of: String::new(),
            price_year: 0,
            authority: String::new(),
            population_basis: None,
            budget_basis: None,
            origins: vec![],
            services: vec![],
            hub_service_id: 0,
            access: None,
            source_notes: vec![],
            economy_basis: None,
            economy_config: None,
            economy_a_new_units: None,
            economy_a_retired: None,
            economy_a_migration_out: None,
            economy_b_jobs_delta: None,
            economy_b_migration_out: None,
            traffic_capacity_percent_a: None,
            traffic_peak_percent_b: None,
            residents_config: None,
            traffic_config: None,
            infer_osm_destinations: false,
            destinations: vec![],
            resident_work_capacity: None,
            resident_school_capacity: None,
            resident_other_capacity: None,
            resident_service_extra_a: None,
            resident_service_extra_b: None,
            resident_target_b: None,
            shuttle_stops: [0; 3],
            shuttle_provenance: None,
            governance_book: None,
            governance_date: None,
            governance_traffic: None,
            residents_settings: None,
            traffic_settings: None,
            economy_settings: None,
            s7_settings: None,
            evidence_s5: Value::Null,
            evidence_s6: Value::Null,
            evidence_s7: Value::Null,
            validation_targets: vec![],
            migration_fit_candidates: vec![],
        }
    }
}
impl ProjectInputs {
    pub(crate) fn validate_storage(&self) -> Result<(), String> {
        if self.schema != 1
            || self.name.len() > 200
            || self.currency.len() > 12
            || self.as_of.len() > 128
            || self.authority.len() > 1024
            || self.origins.len() > 100000
            || self.services.len() > 100000
            || self.destinations.len() > 200000
            || self.source_notes.len() > 512
            || self.validation_targets.len() > 1000
            || self.migration_fit_candidates.len() > 21
        {
            return Err("Неверная версия/размер входных данных симуляции".into());
        }
        let mut target_ids = BTreeSet::new();
        let mut target_keys = BTreeSet::new();
        if self.validation_targets.iter().any(|x| {
            x.id.trim().is_empty()
                || x.id.len() > 120
                || !target_ids.insert(&x.id)
                || !target_keys.insert((format!("{:?}", x.metric), x.year, x.scope.as_str()))
                || x.scope != "project"
                || x.observed > 100_000_000
                || !x.provenance.valid()
                || x.provenance.conditional
                || match x.metric {
                    ValidationMetric::Population => x.unit != "persons",
                    ValidationMetric::HousingUnits => x.unit != "dwellings",
                    ValidationMetric::MatchedJobs => x.unit != "jobs",
                }
        }) || self.migration_fit_candidates.iter().any(|&x| x > 100)
        {
            return Err(
                "Неверный наблюдаемый контроль S7, единица/периметр или набор калибровки".into(),
            );
        }
        let mut ids = BTreeSet::new();
        let mut srv = BTreeSet::new();
        let mut dest = BTreeSet::new();
        if self.origins.iter().any(|x| {
            x.object_id == 0
                || !ids.insert(x.object_id)
                || !x.provenance.valid()
                || x.alternative_provenance
                    .as_ref()
                    .is_some_and(|p| !p.valid())
                || x.alternative_residents.is_some() != x.alternative_provenance.is_some()
        }) || self.services.iter().any(|x| {
            x.object_id == 0
                || x.tag == 0
                || !srv.insert(service_id(x.object_id, x.tag))
                || x.label.trim().is_empty()
                || !x.provenance.valid()
                || !x.capacity_basis.valid()
        }) || self.destinations.iter().any(|x| {
            x.object_id == 0
                || !dest.insert((x.object_id, format!("{:?}", x.purpose)))
                || !x.provenance.valid()
                || x.daily_capacity > 1_000_000
        }) {
            return Err("Повтор ID, недопустимая вместимость или отсутствующий источник".into());
        }
        let sum = self
            .origins
            .iter()
            .map(|x| u64::from(x.residents))
            .sum::<u64>();
        if sum > 10_000_000 {
            return Err("Слишком большая популяция".into());
        }
        let alt = self
            .origins
            .iter()
            .map(|x| u64::from(x.alternative_residents.unwrap_or(x.residents)))
            .sum::<u64>();
        if alt != sum {
            return Err("Альтернативное распределение должно сохранить общий итог".into());
        }
        for p in [
            &self.population_basis,
            &self.budget_basis,
            &self.shuttle_provenance,
        ]
        .into_iter()
        .flatten()
        {
            if !p.valid() {
                return Err("Источник не заполнен".into());
            }
        }
        if serde_json::to_vec(self).map_err(|e| e.to_string())?.len() > 16 * 1024 * 1024 {
            return Err("Входные данные превышают 16 МиБ".into());
        }
        Ok(())
    }
    pub(super) fn ready_access(&self) -> Result<(), String> {
        self.validate_storage()?;
        if self.name.trim().is_empty()
            || self.currency.trim().is_empty()
            || self.as_of.trim().is_empty()
            || !(1900..=2300).contains(&self.price_year)
            || self.authority.trim().is_empty()
            || self.population_basis.is_none()
            || self.budget_basis.is_none()
            || self.access.is_none()
            || self
                .origins
                .iter()
                .map(|x| u64::from(x.residents))
                .sum::<u64>()
                == 0
            || self.services.is_empty()
            || self.hub_service_id == 0
        {
            return Err("Заполните в «Данные проекта»: имя, валюта, дата/год цен, источники населения/бюджета, население по объектам, услуги и узел, сценарные параметры доступа".into());
        }
        Ok(())
    }
    pub(crate) fn refs(&self) -> BTreeSet<u64> {
        self.origins
            .iter()
            .map(|x| x.object_id)
            .chain(self.services.iter().map(|x| x.object_id))
            .chain(self.destinations.iter().map(|x| x.object_id))
            .chain(self.shuttle_stops.into_iter().filter(|&id| id != 0))
            .collect()
    }
}
#[derive(Default)]
pub(super) struct DataPanel {
    draft: String,
    key: Option<(u64, u64)>,
    message: String,
    query: String,
    selected: Option<u64>,
    smoke_frames: u8,
}
impl DataPanel {
    fn apply_draft(&mut self, plan: &mut Planning) -> Result<(), String> {
        let v: ProjectInputs = serde_json::from_str(&self.draft).map_err(|e| e.to_string())?;
        v.validate_storage()?;
        plan.simulation_inputs = Some(v);
        plan.dirty = true;
        Ok(())
    }
    pub(super) fn smoke_edit(&mut self, plan: &mut Planning) -> Result<(u64, u64), String> {
        let mut m = plan
            .simulation_inputs
            .clone()
            .ok_or("Нет тестовых входов")?;
        let before = m.origins.iter().map(|x| u64::from(x.residents)).sum();
        let o = m.origins.first_mut().ok_or("Нет точек")?;
        o.residents += 1;
        if let Some(v) = &mut o.alternative_residents {
            *v += 1;
        }
        if let Some(v) = &mut m.economy_basis {
            v.population += 1;
        }
        let after = m.origins.iter().map(|x| u64::from(x.residents)).sum();
        self.draft = serde_json::to_string_pretty(&m).map_err(|e| e.to_string())?;
        self.apply_draft(plan)?;
        Ok((before, after))
    }
    pub(super) fn show(
        &mut self,
        ui: &mut egui::Ui,
        plan: &mut Planning,
        streets: &StreetEditor,
        project: u64,
        parent: Option<&winit::window::Window>,
    ) {
        let fp = sim::fingerprint(&plan.simulation_inputs).unwrap_or_default();
        let k = (
            project,
            fp.bytes()
                .fold(0u64, |a, v| a.wrapping_mul(131).wrapping_add(u64::from(v))),
        );
        if self.key != Some(k) {
            self.key = Some(k);
            self.draft = plan
                .simulation_inputs
                .as_ref()
                .map(|v| serde_json::to_string_pretty(v).unwrap_or_default())
                .unwrap_or_default();
        }
        ui.heading("Данные проекта · S0–S7");
        ui.label("Население, услуги, исходные предположения и источники принадлежат только выбранному проекту. Без данных расчёт не запускается.");
        if plan.simulation_inputs.is_none()
            && ui.button("Создать пустую схему входных данных").clicked()
        {
            self.draft =
                serde_json::to_string_pretty(&ProjectInputs::default()).unwrap_or_default();
        }
        if let Ok(mut m) = serde_json::from_str::<ProjectInputs>(&self.draft) {
            let before = m.clone();
            egui::CollapsingHeader::new("Параметры и население (редактируемые поля)")
                .default_open(std::env::args().any(|a| a == "--simulation-data-ui-smoke"))
                .show(ui, |ui| {
                    for (label, v) in [
                        ("Название", &mut m.name),
                        ("Валюта", &mut m.currency),
                        ("Дата/период", &mut m.as_of),
                        ("Полномочия/условия", &mut m.authority),
                    ] {
                        ui.horizontal(|ui| {
                            ui.label(label);
                            ui.text_edit_singleline(v);
                        });
                    }
                    field(ui, "Год цен", &mut m.price_year, 1900..=2300);
                    let blank = || {
                        provenance(
                            "Ввод пользователя",
                            "дата должна быть указана",
                            "Условное значение; укажите источник и основание",
                            true,
                        )
                    };
                    fn edit_provenance(ui: &mut egui::Ui, p: &mut sim::Provenance) {
                        ui.text_edit_singleline(&mut p.source);
                        ui.text_edit_singleline(&mut p.vintage);
                        ui.text_edit_multiline(&mut p.basis);
                        ui.checkbox(&mut p.conditional, "Условное, не наблюдение");
                    }
                    if ui.button("Добавить источник населения").clicked() {
                        m.population_basis = Some(blank());
                    }
                    if let Some(p) = &mut m.population_basis {
                        ui.collapsing("Источник общего населения", |ui| {
                            edit_provenance(ui, p)
                        });
                    }
                    if ui.button("Добавить источник бюджета").clicked() {
                        m.budget_basis = Some(blank());
                    }
                    if let Some(p) = &mut m.budget_basis {
                        ui.collapsing("Источник бюджета", |ui| {
                            edit_provenance(ui, p)
                        });
                    }
                    ui.label("Выберите уже созданный нативный объект в проекте");
                    ui.text_edit_singleline(&mut self.query);
                    let q = self.query.to_lowercase();
                    egui::ComboBox::from_id_salt("simulation_native_ref")
                        .selected_text(
                            self.selected
                                .and_then(|id| plan.districts.iter().find(|d| d.id == id))
                                .map(|d| format!("{} · {}", d.name, d.id))
                                .unwrap_or("Выбрать объект".into()),
                        )
                        .show_ui(ui, |ui| {
                            for d in plan
                                .districts
                                .iter()
                                .filter(|d| {
                                    q.is_empty()
                                        || d.name.to_lowercase().contains(&q)
                                        || d.id.to_string().contains(&q)
                                })
                                .take(100)
                            {
                                ui.selectable_value(
                                    &mut self.selected,
                                    Some(d.id),
                                    format!("{} · {}", d.name, d.id),
                                );
                            }
                        });
                    if let Some(id) = self.selected {
                        if ui.button("Добавить население к объекту").clicked()
                            && !m.origins.iter().any(|x| x.object_id == id)
                        {
                            m.origins.push(Population {
                                object_id: id,
                                residents: 0,
                                alternative_residents: None,
                                provenance: blank(),
                                alternative_provenance: None,
                            });
                        }
                        if ui.button("Добавить услугу к объекту").clicked() {
                            let tag = m
                                .services
                                .iter()
                                .filter(|x| x.object_id == id)
                                .map(|x| x.tag)
                                .max()
                                .unwrap_or(0)
                                .saturating_add(1);
                            let name = plan
                                .districts
                                .iter()
                                .find(|d| d.id == id)
                                .map(|d| d.name.clone())
                                .unwrap_or_default();
                            m.services.push(ServiceInput {
                                object_id: id,
                                tag,
                                label: name,
                                capacity_kind: CapacityKind::Fixed,
                                annual_slots: 0,
                                provenance: blank(),
                                capacity_basis: blank(),
                            });
                        }
                        for (label, purpose) in [
                            ("Работа", sim::residents::Purpose::Work),
                            ("Учёба", sim::residents::Purpose::Education),
                            ("Иные цели", sim::residents::Purpose::Other),
                        ] {
                            if ui.button(format!("Добавить: {label}")).clicked()
                                && !m
                                    .destinations
                                    .iter()
                                    .any(|x| x.object_id == id && x.purpose == purpose)
                            {
                                m.destinations.push(DestinationInput {
                                    object_id: id,
                                    purpose,
                                    daily_capacity: 0,
                                    provenance: blank(),
                                });
                            }
                        }
                    }
                    let mut remove = None;
                    for (i, o) in m.origins.iter_mut().enumerate() {
                        ui.collapsing(
                            format!("Население {} · {}", o.object_id, o.residents),
                            |ui| {
                                field(ui, "Жители", &mut o.residents, 0..=1000000);
                                edit_provenance(ui, &mut o.provenance);
                                if ui.button("Удалить запись").clicked() {
                                    remove = Some(i);
                                }
                            },
                        );
                    }
                    if let Some(i) = remove {
                        m.origins.remove(i);
                    }
                    let mut remove = None;
                    for (i, v) in m.services.iter_mut().enumerate() {
                        ui.collapsing(
                            format!("Услуга {} · {}", v.object_id, v.label),
                            |ui| {
                                ui.text_edit_singleline(&mut v.label);
                                egui::ComboBox::from_id_salt(("capacity_kind", i))
                                    .selected_text(format!("{:?}", v.capacity_kind))
                                    .show_ui(ui, |ui| {
                                        for t in [
                                            CapacityKind::Fixed,
                                            CapacityKind::Local,
                                            CapacityKind::Branch,
                                            CapacityKind::Hub,
                                        ] {
                                            ui.selectable_value(
                                                &mut v.capacity_kind,
                                                t,
                                                format!("{t:?}"),
                                            );
                                        }
                                    });
                                field(
                                    ui,
                                    "Годовые слоты (Fixed)",
                                    &mut v.annual_slots,
                                    0..=1000000,
                                );
                                ui.small(
                                    "Local/Branch/Hub используют общую ёмкость из параметров S2.",
                                );
                                if ui.button("Выбрать как главный узел").clicked()
                                {
                                    m.hub_service_id = service_id(v.object_id, v.tag);
                                }
                                edit_provenance(ui, &mut v.provenance);
                                edit_provenance(ui, &mut v.capacity_basis);
                                if ui.button("Удалить услугу").clicked() {
                                    remove = Some(i);
                                }
                            },
                        );
                    }
                    if let Some(i) = remove {
                        m.services.remove(i);
                    }
                    let mut remove = None;
                    for (i, v) in m.destinations.iter_mut().enumerate() {
                        ui.collapsing(
                            format!("Цель {} · {:?}", v.object_id, v.purpose),
                            |ui| {
                                field(ui, "Дневная ёмкость", &mut v.daily_capacity, 0..=1000000);
                                edit_provenance(ui, &mut v.provenance);
                                if ui.button("Удалить цель").clicked() {
                                    remove = Some(i);
                                }
                            },
                        );
                    }
                    if let Some(i) = remove {
                        m.destinations.remove(i);
                    }
                });
            ui.collapsing("Явные шаблоны условных параметров (не фактические данные)",|ui|{
                if m.access.is_none()&&ui.button("Добавить параметры S2").clicked(){m.access=Some(Config::default());}
                if let Some(c)=&mut m.access{field(ui,"Горизонт, дней",&mut c.horizon_days,1..=10950);money(ui,"Лимит",&mut c.budget);field(ui,"Спрос/1000",&mut c.demand_per_1000,0..=100000);if let Some(id)=self.selected{if ui.button("Установить выбранный объект целью A/B").clicked(){c.target=id;}}}
                if m.residents_config.is_none()&&ui.button("Добавить условные параметры S3").clicked(){m.residents_config=Some(sim::residents::Config::default());m.resident_work_capacity=Some(0);m.resident_school_capacity=Some(0);m.resident_other_capacity=Some(0);m.resident_service_extra_a=Some(0);m.resident_service_extra_b=Some(0);m.resident_target_b=Some(0);}
                if m.traffic_config.is_none()&&ui.button("Добавить условные параметры S4").clicked(){m.traffic_config=Some(sim::traffic::Config::default());m.traffic_capacity_percent_a=Some(100);m.traffic_peak_percent_b=Some(100);}
                if m.economy_basis.is_none()&&ui.button("Создать демографическую базу S5").clicked(){let total=m.origins.iter().map(|x|u64::from(x.residents)).sum::<u64>().min(u64::from(u32::MAX))as u32;let p=provenance("Ввод пользователя","период проекта","Укажите наблюдение или условное допущение",true);m.economy_basis=Some(sim::economy::Basis{year:m.price_year,population:total,female:0,age_weights:[0;4],population_basis:m.population_basis.clone().unwrap_or(p.clone()),age_basis:p.clone(),sex_basis:p});}
                if let Some(b)=&mut m.economy_basis{field(ui,"Базовый год населения",&mut b.year,1900..=2200);field(ui,"Контроль населения",&mut b.population,0..=1000000);field(ui,"Женщины (контроль/допущение)",&mut b.female,0..=1000000);for(i,a)in b.age_weights.iter_mut().enumerate(){field(ui,&format!("Вес возраста {}",i+1),a,0..=1000);}ui.small("Нулевые все возрастные веса не проходят расчёт. Источники возраста и пола редактируются в JSON.");}
                if m.economy_config.is_none()&&ui.button("Добавить условные параметры S5 (заполните демографическую базу в JSON)").clicked(){m.economy_config=Some(sim::economy::Config::default());m.economy_a_new_units=Some(0);m.economy_a_retired=Some(0);m.economy_a_migration_out=Some(0);m.economy_b_jobs_delta=Some([0;4]);m.economy_b_migration_out=Some(0);}
                if m.governance_book.is_none()&&ui.button("Добавить пустую книгу решений S6").clicked(){if let Some(b)=&m.economy_basis{m.governance_book=Some(sim::governance::Book{base_year:b.year,annual_limit_rub:0,total_limit_rub:0,policies:vec![],..Default::default()});m.governance_date=Some(b.year*10000+101);}}
                ui.small("Все расширенные поля, происхождение, группы, варианты и исходные наблюдения редактируются ниже; пустые обязательные данные останавливают соответствующий этап.");
            });
            if before != m {
                self.draft = serde_json::to_string_pretty(&m).unwrap_or_default();
            }
        }
        ui.horizontal_wrapped(|ui| {
            if ui.button("Импортировать входные данные JSON").clicked() {
                if let Some(p) = dialog(parent).add_filter("JSON", &["json"]).pick_file() {
                    let result = std::fs::metadata(&p)
                        .map_err(|e| e.to_string())
                        .and_then(|m| {
                            if m.is_file() && m.len() <= 16 * 1024 * 1024 {
                                std::fs::read_to_string(p).map_err(|e| e.to_string())
                            } else {
                                Err("Нужен JSON до 16 МиБ".into())
                            }
                        });
                    match result {
                        Ok(v) => {
                            self.draft = v;
                            self.message = "Проверьте и примените".into()
                        }
                        Err(e) => self.message = e,
                    }
                }
            }
            if ui.button("Применить данные к проекту").clicked() {
                self.message = self.apply_draft(plan).map_or_else(
                    |e| e,
                    |_| "Входные данные изменены; сохраните проект. Отмена через Undo".into(),
                );
            }
            if ui.button("Экспортировать текущий JSON").clicked() {
                if let Some(v) = &plan.simulation_inputs {
                    if let Some(p) = dialog(parent).add_filter("JSON", &["json"]).save_file() {
                        use std::io::Write;
                        let r = std::fs::OpenOptions::new()
                            .create_new(true)
                            .write(true)
                            .open(p)
                            .and_then(|mut f| {
                                f.write_all(
                                    serde_json::to_string_pretty(v)
                                        .unwrap_or_default()
                                        .as_bytes(),
                                )
                            });
                        self.message =
                            r.map_or_else(|e| e.to_string(), |_| "Экспортировано".into());
                    }
                }
            }
        });
        if let Some(v) = &plan.simulation_inputs {
            ui.label(format!(
                "{} · {} · {} жителей в {} точках, {} услуг, {} целей",
                v.name,
                v.currency,
                v.origins
                    .iter()
                    .map(|o| u64::from(o.residents))
                    .sum::<u64>(),
                v.origins.len(),
                v.services.len(),
                v.destinations.len()
            ));
            if let Err(e) = v.ready_access() {
                ui.colored_label(ui.visuals().warn_fg_color, e);
            }
            let live = plan
                .phase_objects(streets)
                .into_iter()
                .map(|x| x.id)
                .collect::<BTreeSet<_>>();
            let missing = v.refs().difference(&live).count();
            if missing > 0 {
                ui.colored_label(
                    Color32::LIGHT_RED,
                    format!(
                        "{} ссылок на удалённые объекты; исправьте ID или Undo",
                        missing
                    ),
                );
            }
        }
        ui.collapsing(
            "ID нативных объектов для ссылок",
            |ui| {
                egui::ScrollArea::vertical()
                    .max_height(120.)
                    .show(ui, |ui| {
                        for o in plan
                            .phase_objects(streets)
                            .into_iter()
                            .filter(|o| o.kind != "Архитектура")
                            .take(500)
                        {
                            ui.monospace(format!("{} · {} · {}", o.id, o.kind, o.name));
                        }
                    });
            },
        );
        ui.small("S7: validation_targets — наблюдаемые годовые Population/persons, HousingUnits/dwellings, MatchedJobs/jobs с scope=project, role Calibration/Holdout и источником conditional=false. migration_fit_candidates — явный список 0..100, до 21 значения. Без наблюдений подгонки нет.");
        ui.label("Редактируемый JSON (числовые ID нативных объектов, явный источник у каждой записи). Сохранённая версия включается в проект/Undo.");
        ui.add(
            egui::TextEdit::multiline(&mut self.draft)
                .desired_width(f32::INFINITY)
                .desired_rows(20)
                .code_editor(),
        );
        ui.label(&self.message);
        if std::env::args().any(|a| a == "--simulation-data-ui-smoke") {
            self.smoke_frames = self.smoke_frames.saturating_add(1);
            if self.smoke_frames >= 8 {
                mark_smoke_ready();
            } else {
                ui.ctx().request_repaint();
            }
        }
    }
}
