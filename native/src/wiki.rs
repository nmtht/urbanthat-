//! Project-owned, versioned spatial evidence. No external file permission is inferred from data.
use super::*;
use bevy_egui::egui;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Status {
    Observed,
    Document,
    Assumption,
    Calculated,
    #[default]
    Unverified,
}
impl Status {
    const ALL: [Self; 5] = [
        Self::Observed,
        Self::Document,
        Self::Assumption,
        Self::Calculated,
        Self::Unverified,
    ];
    fn label(self) -> &'static str {
        match self {
            Self::Observed => "Наблюдение",
            Self::Document => "Документ",
            Self::Assumption => "Допущение",
            Self::Calculated => "Расчёт",
            Self::Unverified => "Не проверено",
        }
    }
    fn color(self) -> egui::Color32 {
        match self {
            Self::Observed => egui::Color32::from_rgb(35, 140, 92),
            Self::Document => egui::Color32::from_rgb(50, 100, 180),
            Self::Assumption => egui::Color32::from_rgb(211, 120, 37),
            Self::Calculated => egui::Color32::from_rgb(117, 76, 180),
            Self::Unverified => egui::Color32::GRAY,
        }
    }
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct Source {
    pub title: String,
    pub reference: String,
    pub date: String,
    pub status: Status,
    pub detail: String,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct Photo {
    pub title: String,
    pub url: String,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct Location {
    pub point: [f32; 2],
    pub accuracy: String,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Scope {
    Project,
    Objects,
    Unspecified,
}
impl Scope {
    fn label(self) -> &'static str {
        match self {
            Self::Project => "Весь проект",
            Self::Objects => "Связанные / исторические объекты",
            Self::Unspecified => "Охват не установлен",
        }
    }
}
fn scope_valid(scope: Option<Scope>, ids: &[u64], detached: &[u64]) -> bool {
    match scope {
        Some(Scope::Project | Scope::Unspecified) => ids.is_empty() && detached.is_empty(),
        Some(Scope::Objects) => !ids.is_empty() || !detached.is_empty(),
        None => true,
    }
}
fn scope_ui(ui: &mut egui::Ui, scope: &mut Option<Scope>, ids: &[u64], detached: &[u64]) {
    let inferred = if ids.is_empty() && detached.is_empty() {
        Scope::Unspecified
    } else {
        Scope::Objects
    };
    egui::ComboBox::from_id_salt("wiki_scope_label")
        .selected_text(scope.unwrap_or(inferred).label())
        .show_ui(ui, |ui| {
            ui.selectable_value(scope, None, "Из ссылок (без ссылок — неизвестно)");
            if ids.is_empty() && detached.is_empty() {
                ui.selectable_value(scope, Some(Scope::Project), Scope::Project.label());
                ui.selectable_value(scope, Some(Scope::Unspecified), Scope::Unspecified.label());
            } else {
                ui.selectable_value(scope, Some(Scope::Objects), Scope::Objects.label());
            }
        });
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct Note {
    pub id: u64,
    pub title: String,
    pub body: String,
    pub tags: Vec<String>,
    pub object_ids: Vec<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scope: Option<Scope>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub detached_object_ids: Vec<u64>,
    pub location: Option<Location>,
    pub related_notes: Vec<u64>,
    pub sources: Vec<Source>,
    pub photos: Vec<Photo>,
    pub status: Status,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) enum Value {
    Number(f64),
    Text(String),
    Flag(bool),
}
impl Default for Value {
    fn default() -> Self {
        Self::Text(String::new())
    }
}
impl Value {
    fn display(&self) -> String {
        match self {
            Self::Number(n) => n.to_string(),
            Self::Text(t) => t.clone(),
            Self::Flag(v) => {
                if *v {
                    "Да".into()
                } else {
                    "Нет".into()
                }
            }
        }
    }
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct Metric {
    pub id: u64,
    pub title: String,
    pub value: Value,
    pub unit: String,
    pub date: String,
    pub object_ids: Vec<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scope: Option<Scope>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub detached_object_ids: Vec<u64>,
    pub tags: Vec<String>,
    pub sources: Vec<Source>,
    pub status: Status,
    pub detail: String,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Book {
    pub schema: u32,
    pub notes: crate::shared_project::Shared<Vec<Note>>,
    pub metrics: crate::shared_project::Shared<Vec<Metric>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) sync: Option<crate::shared_project::Shared<crate::wiki_sync::State>>,
}
impl Default for Book {
    fn default() -> Self {
        Self {
            schema: 1,
            notes: Default::default(),
            metrics: Default::default(),
            sync: None,
        }
    }
}
fn limit(s: &str, n: usize) -> bool {
    s.len() <= n && !s.contains('\0')
}
fn nonempty(s: &str, n: usize) -> bool {
    !s.trim().is_empty() && limit(s, n)
}
fn unique(ids: &[u64]) -> bool {
    ids.len() <= 256
        && ids.iter().all(|x| *x > 0 && *x != u64::MAX)
        && ids.iter().collect::<BTreeSet<_>>().len() == ids.len()
}
fn tags(t: &[String]) -> bool {
    t.len() <= 64
        && t.iter().all(|x| nonempty(x, 200))
        && t.iter().collect::<BTreeSet<_>>().len() == t.len()
}
fn sources(s: &[Source], status: Status) -> bool {
    (status == Status::Unverified || !s.is_empty())
        && s.len() <= 64
        && s.iter().all(|x| {
            nonempty(&x.title, 512)
                && nonempty(&x.reference, 4096)
                && nonempty(&x.date, 128)
                && limit(&x.detail, 16000)
        })
}
fn https(s: &str) -> bool {
    s.starts_with("https://")
        && s.len() <= 4096
        && !s.chars().any(|x| x.is_whitespace() || x.is_control())
        && s[8..]
            .split('/')
            .next()
            .is_some_and(|x| !x.is_empty() && !x.contains('@'))
}
fn detach_missing(ids: &mut Vec<u64>, detached: &mut Vec<u64>, live: &BTreeSet<u64>) {
    for id in ids.iter().filter(|id| !live.contains(id)) {
        if !detached.contains(id) && detached.len() < 256 {
            detached.push(*id);
        }
    }
    ids.retain(|id| live.contains(id));
}
impl Book {
    pub fn validate(&self, live: &BTreeSet<u64>) -> Result<(), String> {
        if self.schema != 1 || self.notes.len() > 5000 || self.metrics.len() > 5000 {
            return Err("Неподдерживаемая схема / предел Wiki: 5000 записей каждого вида".into());
        }
        if serde_json::to_vec(self).map_err(|e| e.to_string())?.len() > 16 * 1024 * 1024 {
            return Err("Wiki больше 16 МиБ; разделите материалы или храните ссылки".into());
        }
        let mut ids = BTreeSet::new();
        let notes: BTreeSet<_> = self.notes.iter().map(|n| n.id).collect();
        if let Some(sync) = &self.sync {
            sync.validate(&notes)?;
        }
        for n in &self.notes {
            if n.id == 0
                || n.id == u64::MAX
                || !ids.insert(n.id)
                || !nonempty(&n.title, 512)
                || !limit(&n.body, 128 * 1024)
                || !tags(&n.tags)
                || !unique(&n.object_ids)
                || !n.object_ids.iter().all(|id| live.contains(id))
                || !scope_valid(n.scope, &n.object_ids, &n.detached_object_ids)
                || !unique(&n.detached_object_ids)
                || n.detached_object_ids
                    .iter()
                    .any(|id| n.object_ids.contains(id))
                || !unique(&n.related_notes)
                || n.related_notes
                    .iter()
                    .any(|id| *id == n.id || !notes.contains(id))
                || !sources(&n.sources, n.status)
                || n.photos.len() > 64
                || n.photos
                    .iter()
                    .any(|p| !nonempty(&p.title, 512) || !https(&p.url))
                || n.location.as_ref().is_some_and(|l| {
                    !l.point.iter().all(|v| v.is_finite() && v.abs() < 5e7)
                        || !nonempty(&l.accuracy, 1024)
                })
            {
                return Err(format!("Неверная заметка Wiki ID {}: проверьте название, ссылки, источник/дату и координаты",n.id));
            }
        }
        for m in &self.metrics {
            let value = match &m.value {
                Value::Number(n) => n.is_finite() && nonempty(&m.unit, 128),
                Value::Text(t) => nonempty(t, 16000) && limit(&m.unit, 128),
                Value::Flag(_) => limit(&m.unit, 128),
            };
            if m.id == 0
                || m.id == u64::MAX
                || !ids.insert(m.id)
                || !nonempty(&m.title, 512)
                || !value
                || !nonempty(&m.date, 128)
                || !unique(&m.object_ids)
                || !m.object_ids.iter().all(|id| live.contains(id))
                || !scope_valid(m.scope, &m.object_ids, &m.detached_object_ids)
                || !unique(&m.detached_object_ids)
                || m.detached_object_ids
                    .iter()
                    .any(|id| m.object_ids.contains(id))
                || !tags(&m.tags)
                || !sources(&m.sources, m.status)
                || !limit(&m.detail, 16000)
            {
                return Err(format!("Неверный показатель Wiki ID {}: проверьте единицу, дату, значение, источник и ссылки",m.id));
            }
        }
        Ok(())
    }
    pub fn retain(&mut self, live: &BTreeSet<u64>) {
        if self
            .notes
            .iter()
            .any(|n| n.object_ids.iter().any(|id| !live.contains(id)))
        {
            for n in &mut self.notes {
                detach_missing(&mut n.object_ids, &mut n.detached_object_ids, live);
            }
        }
        if self
            .metrics
            .iter()
            .any(|m| m.object_ids.iter().any(|id| !live.contains(id)))
        {
            for m in &mut self.metrics {
                detach_missing(&mut m.object_ids, &mut m.detached_object_ids, live);
            }
        }
    }
    pub(crate) fn remove(&mut self, id: u64) {
        self.notes.retain(|n| n.id != id);
        self.metrics.retain(|m| m.id != id);
        for n in &mut self.notes {
            n.related_notes.retain(|x| *x != id);
        }
        self.detach_sync_notes();
    }
    fn detach_sync_notes(&mut self) {
        if self.sync.is_none() {
            return;
        }
        let notes: BTreeSet<_> = self.notes.iter().map(|n| n.id).collect();
        if self.sync.as_ref().is_some_and(|sync| {
            sync.records
                .iter()
                .any(|r| r.note_id.is_some_and(|id| !notes.contains(&id)))
        }) {
            self.sync.as_mut().unwrap().detach_notes(&notes);
        }
    }
    pub(crate) fn same_storage(&self, other: &Self) -> bool {
        self.schema == other.schema
            && self.notes.ptr_eq(&other.notes)
            && self.metrics.ptr_eq(&other.metrics)
            && match (&self.sync, &other.sync) {
                (None, None) => true,
                (Some(a), Some(b)) => a.ptr_eq(b),
                _ => false,
            }
    }
    pub(crate) fn next_id(&self) -> u64 {
        loop {
            let id = crate::project::new_id();
            if !self.notes.iter().any(|n| n.id == id) && !self.metrics.iter().any(|m| m.id == id) {
                return id;
            }
        }
    }
    pub fn summary(&self) -> serde_json::Value {
        let mut result = serde_json::json!({"schema":self.schema,"notes":self.notes.len(),"metrics":self.metrics.len(),"linked_notes":self.notes.iter().filter(|n|!n.object_ids.is_empty()).count(),"located_notes":self.notes.iter().filter(|n|n.location.is_some()).count(),"sources":self.notes.iter().map(|n|n.sources.len()).sum::<usize>()+self.metrics.iter().map(|m|m.sources.len()).sum::<usize>(),"note":"Project-owned evidence; source status is author supplied, not independently certified."});
        if let Some(s) = &self.sync {
            result["external_sources"] = serde_json::json!({"bindings":s.bindings.len(),"records":s.records.len(),"present":s.records.iter().filter(|r|r.availability==crate::wiki_sync::Availability::Present).count(),"read_only_offline_snapshots":true});
        }
        result
    }
    fn matches(title: &str, body: &str, tags: &[String], sources: &[Source], query: &str) -> bool {
        query.is_empty()
            || title.to_lowercase().contains(query)
            || body.to_lowercase().contains(query)
            || tags.iter().any(|x| x.to_lowercase().contains(query))
            || sources.iter().any(|x| {
                x.title.to_lowercase().contains(query)
                    || x.reference.to_lowercase().contains(query)
                    || x.date.to_lowercase().contains(query)
            })
    }
    pub fn search(
        &self,
        query: &str,
        kind: &str,
        scope: Option<u64>,
        status: Option<Status>,
        offset: usize,
        max: usize,
    ) -> serde_json::Value {
        let query = query.to_lowercase();
        let mut rows = Vec::new();
        if kind != "metric" {
            for n in &self.notes {
                if scope.is_none_or(|x| n.object_ids.contains(&x))
                    && status.is_none_or(|x| x == n.status)
                    && Self::matches(&n.title, &n.body, &n.tags, &n.sources, &query)
                {
                    rows.push(serde_json::json!({"kind":"note","id":n.id.to_string(),"title":n.title,"status":n.status,"tags":n.tags,"object_ids":n.object_ids.iter().map(u64::to_string).collect::<Vec<_>>(),"sources":n.sources.len(),"scope":n.scope.unwrap_or(if n.object_ids.is_empty()&&n.detached_object_ids.is_empty(){Scope::Unspecified}else{Scope::Objects}),"located":n.location.is_some()}));
                }
            }
        }
        if kind != "note" {
            for m in &self.metrics {
                if scope.is_none_or(|x| m.object_ids.contains(&x))
                    && status.is_none_or(|x| x == m.status)
                    && Self::matches(
                        &m.title,
                        &format!("{} {} {} {}", m.value.display(), m.detail, m.date, m.unit),
                        &m.tags,
                        &m.sources,
                        &query,
                    )
                {
                    rows.push(serde_json::json!({"kind":"metric","id":m.id.to_string(),"title":m.title,"status":m.status,"tags":m.tags,"object_ids":m.object_ids.iter().map(u64::to_string).collect::<Vec<_>>(),"value":m.value,"unit":m.unit,"date":m.date,"scope":m.scope.unwrap_or(if m.object_ids.is_empty()&&m.detached_object_ids.is_empty(){Scope::Unspecified}else{Scope::Objects}),"sources":m.sources.len()}));
                }
            }
        }
        serde_json::json!({"total":rows.len(),"offset":offset,"items":rows.into_iter().skip(offset).take(max).collect::<Vec<_>>()})
    }
    pub fn inspect(&self, id: u64) -> Option<serde_json::Value> {
        let mut out = if let Some(n) = self.notes.iter().find(|n| n.id == id) {
            serde_json::json!({"kind":"note","entry":n})
        } else {
            serde_json::json!({"kind":"metric","entry":self.metrics.iter().find(|m|m.id==id)?})
        };
        // Exact JS-safe IDs in all MCP records, never floats.
        let e = &mut out["entry"];
        e["id"] = serde_json::json!(id.to_string());
        for field in ["object_ids", "detached_object_ids", "related_notes"] {
            if let Some(xs) = e.get_mut(field).and_then(|v| v.as_array_mut()) {
                for x in xs {
                    if let Some(v) = x.as_u64() {
                        *x = serde_json::json!(v.to_string());
                    }
                }
            }
        }
        if let Some(r) = self
            .sync
            .as_ref()
            .and_then(|s| s.records.iter().find(|r| r.note_id == Some(id)))
        {
            out["external_source"] = serde_json::json!({"provider_binding":r.binding_id,"file_id":r.file_key,"file_name":r.external.name,"revision":r.external.revision,"modified":r.external.modified,"hash":r.external.hash,"source_url":r.external.url,"availability":r.availability,"history_versions":r.history.len(),"offline_snapshot":true});
        }
        Some(out)
    }
}

#[derive(Default)]
pub(crate) struct Panel {
    pub open: bool,
    pub(crate) sync_ui: crate::wiki_sync::ui::Panel,
    pub map_layer: bool,
    pub(crate) consume_pick: bool,
    pub(crate) changed: bool,
    pub(crate) objects: Vec<crate::phases::Object>,
    pub(crate) sources: BTreeMap<u64, ObjectSource>,
    pub(crate) loaded: bool,
    catalog: bool,
    catalog_id: Option<u64>,
    page: usize,
    query: String,
    kind: u8,
    status: Option<Status>,
    scope: Option<u64>,
    selected: Option<u64>,
    note: Option<Note>,
    metric: Option<Metric>,
    message: String,
    object_query: String,
    object_id: String,
    related_id: String,
    json: String,
    import_confirm: bool,
    delete_confirm: bool,
    pub(crate) focus: Option<u64>,
    tag_input: String,
    smoke_frames: u8,
}
fn status_ui(ui: &mut egui::Ui, st: &mut Status, id: &str) {
    egui::ComboBox::from_id_salt(id)
        .selected_text(st.label())
        .show_ui(ui, |ui| {
            for x in Status::ALL {
                ui.selectable_value(st, x, x.label());
            }
        });
}
fn source_ui(ui: &mut egui::Ui, s: &mut Vec<Source>) {
    ui.strong("Источники и происхождение");
    let mut remove = None;
    for (i, x) in s.iter_mut().enumerate() {
        ui.push_id(i, |ui| {
            ui.group(|ui| {
                ui.label("Название источника");
                ui.text_edit_singleline(&mut x.title);
                ui.label("Ссылка / архивный реквизит");
                ui.text_edit_singleline(&mut x.reference);
                ui.label("Дата / период (или явно неизвестно)");
                ui.text_edit_singleline(&mut x.date);
                status_ui(ui, &mut x.status, "source_status");
                ui.label("Оговорки / страница / область применимости");
                ui.text_edit_multiline(&mut x.detail);
                if ui.small_button("Удалить источник").clicked() {
                    remove = Some(i);
                }
            });
        });
    }
    if let Some(i) = remove {
        s.remove(i);
    }
    if s.len() < 64 && ui.button("+ Источник").clicked() {
        s.push(Source::default());
    }
}
fn tags_ui(ui: &mut egui::Ui, t: &mut Vec<String>, input: &mut String) {
    let mut rem = None;
    ui.horizontal_wrapped(|ui| {
        for (i, x) in t.iter().enumerate() {
            if ui.small_button(format!("{x} ×")).clicked() {
                rem = Some(i);
            }
        }
    });
    if let Some(i) = rem {
        t.remove(i);
    }
    ui.horizontal(|ui| {
        ui.text_edit_singleline(input);
        if ui.small_button("+ Тег").clicked() {
            let x = input.trim();
            if !x.is_empty() && !t.iter().any(|v| v == x) && t.len() < 64 {
                t.push(x.into());
                input.clear();
            }
        }
    });
}
fn object_ui(
    ui: &mut egui::Ui,
    ids: &mut Vec<u64>,
    objects: &[crate::phases::Object],
    query: &mut String,
    typed: &mut String,
    focus: &mut Option<u64>,
    message: &mut String,
) {
    ui.strong("Привязка к нативным объектам");
    ui.small(if ids.is_empty() {
        "Без локальной привязки: проектная область или неизвестное местоположение"
    } else {
        "Ссылки сохраняют ID, а не копии геометрии"
    });
    let mut rem = None;
    for &id in ids.iter() {
        ui.horizontal_wrapped(|ui| {
            let label = objects
                .iter()
                .find(|o| o.id == id)
                .map(|o| format!("{} · {}", o.kind, o.name))
                .unwrap_or_else(|| format!("Нет объекта {id}"));
            if ui.link(label).clicked() {
                *focus = Some(id);
            }
            if ui.small_button("×").clicked() {
                rem = Some(id);
            }
        });
    }
    if let Some(id) = rem {
        ids.retain(|x| *x != id);
    }
    ui.horizontal(|ui| {
        ui.label("ID");
        ui.text_edit_singleline(typed);
        if ui.small_button("Привязать").clicked() {
            match typed.trim().parse::<u64>() {
                Ok(id)
                    if objects.iter().any(|o| o.id == id)
                        && !ids.contains(&id)
                        && ids.len() < 256 =>
                {
                    ids.push(id);
                    typed.clear();
                }
                _ => *message = "Выберите существующий объект с уникальным ID".into(),
            }
        }
    });
    ui.collapsing(
        "Найти объект по названию / типу",
        |ui| {
            ui.text_edit_singleline(query);
            let q = query.to_lowercase();
            let mut found = objects
                .iter()
                .filter(|o| {
                    q.is_empty()
                        || o.name.to_lowercase().contains(&q)
                        || o.kind.to_lowercase().contains(&q)
                        || o.id.to_string().contains(&q)
                })
                .take(60);
            for o in &mut found {
                ui.horizontal(|ui| {
                    if ui.small_button("+").clicked() && !ids.contains(&o.id) && ids.len() < 256 {
                        ids.push(o.id);
                    }
                    if ui
                        .link(format!("{} · {}", o.kind, o.name))
                        .on_hover_text(o.id.to_string())
                        .clicked()
                    {
                        *focus = Some(o.id);
                    }
                });
            }
        },
    );
}
impl Panel {
    fn pick(&mut self, b: &Book, id: u64) {
        self.selected = Some(id);
        self.note = b.notes.iter().find(|n| n.id == id).cloned();
        self.metric = b.metrics.iter().find(|m| m.id == id).cloned();
        self.delete_confirm = false;
        self.tag_input.clear();
    }
    pub fn start(&mut self, scope: Option<u64>) {
        self.open = true;
        self.loaded = false;
        self.scope = scope;
        self.page = 0;
        self.message.clear();
    }
    pub(crate) fn commit(
        &mut self,
        b: &mut Option<Book>,
        candidate: Book,
        live: &BTreeSet<u64>,
    ) -> bool {
        let mut candidate = candidate;
        let old = b.as_ref();
        for n in &mut candidate.notes {
            if let Some(prev) = old.and_then(|o| o.notes.iter().find(|x| x.id == n.id)) {
                for id in prev
                    .object_ids
                    .iter()
                    .filter(|id| !n.object_ids.contains(id))
                {
                    if !n.detached_object_ids.contains(id) && n.detached_object_ids.len() < 256 {
                        n.detached_object_ids.push(*id);
                    }
                }
            }
            n.detached_object_ids
                .retain(|id| !n.object_ids.contains(id));
        }
        for m in &mut candidate.metrics {
            if let Some(prev) = old.and_then(|o| o.metrics.iter().find(|x| x.id == m.id)) {
                for id in prev
                    .object_ids
                    .iter()
                    .filter(|id| !m.object_ids.contains(id))
                {
                    if !m.detached_object_ids.contains(id) && m.detached_object_ids.len() < 256 {
                        m.detached_object_ids.push(*id);
                    }
                }
            }
            m.detached_object_ids
                .retain(|id| !m.object_ids.contains(id));
        }
        candidate.detach_sync_notes();
        match candidate.validate(live) {
            Ok(()) => {
                *b = Some(candidate);
                self.changed = true;
                self.message = "Записано в проект · доступна Отмена".into();
                true
            }
            Err(e) => {
                self.message = e;
                false
            }
        }
    }
    pub fn show(
        &mut self,
        ctx: &egui::Context,
        book: &mut Option<Book>,
        objects: &[crate::phases::Object],
        sources: &BTreeMap<u64, ObjectSource>,
        scope: Option<u64>,
    ) {
        let mut open = self.open;
        let live = objects.iter().map(|o| o.id).collect::<BTreeSet<_>>();
        if self.sync_ui.open && self.sync_ui.show(ctx, book, &live) {
            self.changed = true;
            self.note = None;
            self.metric = None;
            self.selected = None;
        }
        if !self.open {
            return;
        }
        let mut b = book.clone().unwrap_or_default();
        if std::env::args().any(|a| a == "--wiki-edit-ui-smoke") && self.smoke_frames == 2 {
            if let Some(n) = b.notes.first_mut() {
                n.body
                    .push_str("\nEdited through native card workflow · QA only.");
                let id = n.id;
                if self.commit(book, b.clone(), &live) {
                    self.pick(&b, id);
                    self.focus = b.notes.first().and_then(|x| x.object_ids.first()).copied();
                    println!("WIKI_UI_EDIT_APPLIED");
                }
            }
        }
        egui::Window::new("Пространственная Wiki · проект").id(egui::Id::new("native_wiki")).default_pos(egui::pos2(32.,90.)).default_width(700.).default_height(680.).open(&mut open).vscroll(true).show(ctx,|ui|{
            ui.small("Факты и допущения проекта. Ссылки не дают программе доступ к внешним файлам. Отдельные записи с расходящимися значениями не перезаписывают друг друга.");
            ui.horizontal_wrapped(|ui|{ui.checkbox(&mut self.map_layer,"Показывать метки на карте / в 3D");if ui.button("Все записи").clicked(){self.scope=None;}if let Some(id)=scope{if ui.button("Записи выделенного объекта").clicked(){self.scope=Some(id);}}if let Some(id)=self.scope{ui.small(format!("Фильтр ID {id}"));}});
            ui.horizontal(|ui|{ui.selectable_value(&mut self.catalog,false,"Записи Wiki");ui.selectable_value(&mut self.catalog,true,"Каталог нативных объектов");if ui.button("Внешние источники / синхронизация").clicked(){self.sync_ui.open=true;}});
            if self.catalog{ui.small("Нативная геометрия и источник остаются в соответствующем редакторе. Переход выбирает объект, а не создаёт копию. Скрытые документальные слои не включаются автоматически.");ui.text_edit_singleline(&mut self.object_query);let q=self.object_query.to_lowercase();let result=objects.iter().filter(|o|q.is_empty()||o.kind.to_lowercase().contains(&q)||o.name.to_lowercase().contains(&q)||o.id.to_string().contains(&q)).collect::<Vec<_>>();ui.label(format!("{} / {} объектов",result.len(),objects.len()));egui::ScrollArea::vertical().id_salt("native_catalog").max_height(275.).show_rows(ui,22.,result.len(),|ui,rows|{for i in rows{let o=result[i];if ui.selectable_label(self.catalog_id==Some(o.id),format!("{} · {} · {}",o.kind,o.name,o.id)).clicked(){self.catalog_id=Some(o.id);}}});if let Some(o)=objects.iter().find(|o|Some(o.id)==self.catalog_id){ui.strong(format!("{} · {}",o.kind,o.name));ui.label(format!("ID {} · вершин {}",o.id,o.points.len()));if !o.visible{ui.colored_label(egui::Color32::YELLOW,"Скрыт исходным фильтром");}if let Some(s)=sources.get(&o.id){ui.label(format!("{} · {}",s.provider,s.reference));ui.collapsing("Исходные атрибуты",|ui|{for(k,v)in &s.attributes{ui.label(format!("{k}: {v}"));}});}else{ui.small("Источник не задан / проектный объект");}ui.horizontal_wrapped(|ui|{if ui.button("Выбрать на сцене").clicked(){self.focus=Some(o.id);}if ui.button("Записи объекта").clicked(){self.scope=Some(o.id);self.catalog=false;}if ui.button("+ Заметка объекта").clicked(){let id=b.next_id();self.selected=Some(id);self.note=Some(Note{id,object_ids:vec![o.id],..default()});self.metric=None;self.catalog=false;}if ui.button("+ Показатель объекта").clicked(){let id=b.next_id();self.selected=Some(id);self.metric=Some(Metric{id,object_ids:vec![o.id],..default()});self.note=None;self.catalog=false;}});}ui.small("Создание и правка геометрии: рабочие области Улицы, Архитектура, Зонирование, Территориальное планирование → нативные объекты. Все 22 территориальных типа имеют собственные инструменты создания.");return;}
            ui.horizontal_wrapped(|ui|{ui.label("Поиск");if ui.text_edit_singleline(&mut self.query).changed(){self.page=0;}for(i,s) in ["Все","Заметки","Показатели"].into_iter().enumerate(){if ui.selectable_value(&mut self.kind,i as u8,s).changed(){self.page=0;}}egui::ComboBox::from_id_salt("wiki_filter_status").selected_text(self.status.map(Status::label).unwrap_or("Все статусы")).show_ui(ui,|ui|{ui.selectable_value(&mut self.status,None,"Все статусы");for s in Status::ALL{ui.selectable_value(&mut self.status,Some(s),s.label());}});});
            let result=b.search(&self.query,["all","note","metric"][self.kind as usize],self.scope,self.status,self.page*50,50);let total=result["total"].as_u64().unwrap_or(0) as usize;let items=result["items"].as_array().unwrap();ui.horizontal(|ui|{ui.small(format!("Найдено {total} · страница {}",self.page+1));if ui.add_enabled(self.page>0,egui::Button::new("◀")).clicked(){self.page=self.page.saturating_sub(1);}if ui.add_enabled((self.page+1)*50<total,egui::Button::new("▶")).clicked(){self.page+=1;}});if self.page>0&&self.page*50>=total{self.page=0;}
            ui.horizontal(|ui|{if ui.button("+ Заметка").clicked(){let id=b.next_id();self.selected=Some(id);self.metric=None;self.note=Some(Note{id,object_ids:self.scope.into_iter().collect(),..default()});self.delete_confirm=false;}if ui.button("+ Показатель").clicked(){let id=b.next_id();self.selected=Some(id);self.note=None;self.metric=Some(Metric{id,object_ids:self.scope.into_iter().collect(),..default()});self.delete_confirm=false;}});
            egui::ScrollArea::vertical().id_salt("wiki_entries").max_height(145.).show(ui,|ui|{for row in items{let id=row["id"].as_str().unwrap().parse::<u64>().unwrap();let kind=if row["kind"]=="note"{"Заметка"}else{"Показатель"};let label=format!("{} · {} · {}",kind,row["title"].as_str().unwrap_or(""),row["status"].as_str().unwrap_or(""));if ui.selectable_label(self.selected==Some(id),label).clicked(){self.pick(&b,id);}}});
            let mut candidate=None;
            if let Some(n)=&mut self.note{ui.separator();ui.heading("Карточка заметки");if !n.detached_object_ids.is_empty(){ui.small(format!("Исторически отвязанные ID: {:?}. Это не активные геопривязки.",n.detached_object_ids));}ui.text_edit_singleline(&mut n.title);status_ui(ui,&mut n.status,"note_status");ui.add(egui::TextEdit::multiline(&mut n.body).hint_text("Текст / Markdown").desired_rows(5).desired_width(f32::INFINITY));tags_ui(ui,&mut n.tags,&mut self.tag_input);object_ui(ui,&mut n.object_ids,objects,&mut self.object_query,&mut self.object_id,&mut self.focus,&mut self.message);scope_ui(ui,&mut n.scope,&n.object_ids,&n.detached_object_ids);
                ui.collapsing("Локальная точка (метры X восток, Y юг)",|ui|{if n.location.is_none()&&ui.button("Добавить точку вручную").clicked(){n.location=Some(Location::default());}if let Some(l)=&mut n.location{ui.horizontal(|ui|{ui.add(egui::DragValue::new(&mut l.point[0]).prefix("X "));ui.add(egui::DragValue::new(&mut l.point[1]).prefix("Y "));});ui.label("Точность / основание координат (обязательно)");ui.text_edit_singleline(&mut l.accuracy);if ui.button("Убрать точку").clicked(){n.location=None;}}});
                ui.collapsing("Связанные заметки / противоречия",|ui|{let mut rem=None;for &id in &n.related_notes{ui.horizontal(|ui|{ui.label(b.notes.iter().find(|x|x.id==id).map(|x|x.title.as_str()).unwrap_or("Нет записи"));if ui.small_button("×").clicked(){rem=Some(id);}});}if let Some(id)=rem{n.related_notes.retain(|x|*x!=id);}ui.horizontal(|ui|{ui.text_edit_singleline(&mut self.related_id);if ui.button("Связать по ID").clicked(){if let Ok(id)=self.related_id.trim().parse::<u64>(){if id!=n.id&&b.notes.iter().any(|x|x.id==id)&&!n.related_notes.contains(&id){n.related_notes.push(id);self.related_id.clear();}}}});egui::ComboBox::from_id_salt("note_relations").selected_text("Выбрать заметку").show_ui(ui,|ui|{for x in b.notes.iter().filter(|x|x.id!=n.id).take(100){if ui.selectable_label(n.related_notes.contains(&x.id),&x.title).clicked()&&!n.related_notes.contains(&x.id){n.related_notes.push(x.id);}}});});
                source_ui(ui,&mut n.sources);ui.collapsing("Фотографии / внешние HTTPS-ссылки",|ui|{let mut rem=None;for(i,x) in n.photos.iter_mut().enumerate(){ui.text_edit_singleline(&mut x.title);ui.text_edit_singleline(&mut x.url);if ui.small_button("Удалить ссылку").clicked(){rem=Some(i);}}if let Some(i)=rem{n.photos.remove(i);}if n.photos.len()<64&&ui.button("+ Ссылка на фото").clicked(){n.photos.push(Photo::default());}ui.small("Изображения не загружаются автоматически.");});
                if ui.button("Записать заметку в проект").clicked(){let mut next=b.clone();if let Some(x)=next.notes.iter_mut().find(|x|x.id==n.id){*x=n.clone();}else{next.notes.push(n.clone());}candidate=Some(next);}
            } else if let Some(m)=&mut self.metric{ui.separator();ui.heading("Тематический показатель");if !m.detached_object_ids.is_empty(){ui.small(format!("Исторически отвязанные ID: {:?}. Показатель не становится общепроектным.",m.detached_object_ids));}ui.text_edit_singleline(&mut m.title);status_ui(ui,&mut m.status,"metric_status");ui.horizontal_wrapped(|ui|{if ui.selectable_label(matches!(m.value,Value::Number(_)),"Число").clicked()&&!matches!(m.value,Value::Number(_)){m.value=Value::Number(0.);}if ui.selectable_label(matches!(m.value,Value::Text(_)),"Текст").clicked()&&!matches!(m.value,Value::Text(_)){m.value=Value::Text(String::new());}if ui.selectable_label(matches!(m.value,Value::Flag(_)),"Да / нет").clicked()&&!matches!(m.value,Value::Flag(_)){m.value=Value::Flag(false);}});match &mut m.value{Value::Number(x)=>{ui.add(egui::DragValue::new(x).speed(0.1));},Value::Text(x)=>{ui.text_edit_singleline(x);},Value::Flag(x)=>{ui.checkbox(x,"Да");}}ui.label("Единица измерения (число) / дата или период");ui.text_edit_singleline(&mut m.unit);ui.text_edit_singleline(&mut m.date);ui.label("Метод / оговорка / конфликт");ui.text_edit_multiline(&mut m.detail);tags_ui(ui,&mut m.tags,&mut self.tag_input);object_ui(ui,&mut m.object_ids,objects,&mut self.object_query,&mut self.object_id,&mut self.focus,&mut self.message);scope_ui(ui,&mut m.scope,&m.object_ids,&m.detached_object_ids);source_ui(ui,&mut m.sources);if ui.button("Записать показатель в проект").clicked(){let mut next=b.clone();if let Some(x)=next.metrics.iter_mut().find(|x|x.id==m.id){*x=m.clone();}else{next.metrics.push(m.clone());}candidate=Some(next);}}
            if let Some(next)=candidate{self.commit(book,next,&live);}
            if let Some(id)=self.selected{if b.notes.iter().any(|x|x.id==id)||b.metrics.iter().any(|x|x.id==id){if ui.button("Удалить запись…").clicked(){self.delete_confirm=true;}if self.delete_confirm{ui.horizontal(|ui|{ui.label("Удалить запись и ссылки на неё? История позволяет отменить.");if ui.button("Удалить").clicked(){let mut next=b.clone();next.remove(id);if self.commit(book,next,&live){self.selected=None;self.note=None;self.metric=None;self.delete_confirm=false;}}if ui.button("Отмена").clicked(){self.delete_confirm=false;}});}}}
            ui.separator();ui.collapsing("Импорт / экспорт JSON (только данные Wiki)",|ui|{ui.small("Экспорт копирует данные в текст. Импорт заменяет только Wiki после валидации; геометрия, сценарии и внешние файлы не меняются.");if ui.button("Подготовить экспорт / копировать").clicked(){self.json=serde_json::to_string_pretty(&b).unwrap_or_default();ui.ctx().copy_text(self.json.clone());}ui.add(egui::TextEdit::multiline(&mut self.json).desired_rows(6).desired_width(f32::INFINITY));if ui.button("Проверить замену Wiki").clicked(){self.import_confirm=self.json.len()<=16*1024*1024&&serde_json::from_str::<Book>(&self.json).and_then(|x|x.validate(&live).map(|_|x).map_err(serde::de::Error::custom)).is_ok();self.message=if self.import_confirm{"JSON допустим. Подтвердите замену.".into()}else{"JSON неверен либо содержит неизвестную ссылку/недопустимый источник".into()};}if self.import_confirm&&ui.button("Подтвердить замену Wiki").clicked(){if let Ok(x)=serde_json::from_str::<Book>(&self.json){if self.commit(book,x,&live){self.note=None;self.metric=None;self.selected=None;}}self.import_confirm=false;}});
            if !self.message.is_empty(){ui.label(&self.message);}
        });
        self.open = open;
        if std::env::args().any(|a| a == "--wiki-ui-smoke" || a == "--wiki-edit-ui-smoke") {
            self.smoke_frames = self.smoke_frames.saturating_add(1);
            if self.smoke_frames >= 8 {
                crate::simulation::mark_smoke_ready();
            } else {
                ctx.request_repaint();
            }
        }
    }
    pub fn draw_markers(
        &mut self,
        ctx: &egui::Context,
        book: &Book,
        objects: &[crate::phases::Object],
        import: &ImportState,
        orbit: &Orbit,
        map: bool,
        scene: Option<(&Camera, &GlobalTransform)>,
    ) {
        self.consume_pick = false;
        if !self.map_layer {
            return;
        }
        let mut hit = None;
        let click = if !ctx.is_pointer_over_area() && ctx.input(|i| i.pointer.primary_clicked()) {
            ctx.input(|i| i.pointer.interact_pos())
        } else {
            None
        };
        let p = ctx
            .layer_painter(egui::LayerId::background())
            .with_clip_rect(ctx.available_rect());
        let mut cells = BTreeSet::new();
        let query = self.query.to_lowercase();
        // Native object catalogue is in stable numeric ID order; do not rebuild a 28k-entry map on each frame.
        for n in book
            .notes
            .iter()
            .filter(|n| {
                self.scope.is_none_or(|x| n.object_ids.contains(&x))
                    && self.status.is_none_or(|x| x == n.status)
                    && Book::matches(&n.title, &n.body, &n.tags, &n.sources, &query)
            })
            .take(1000)
        {
            let pos = n
                .location
                .as_ref()
                .map(|l| Vec2::from_array(l.point))
                .or_else(|| {
                    n.object_ids.iter().find_map(|id| {
                        objects
                            .binary_search_by_key(id, |o| o.id)
                            .ok()
                            .map(|i| &objects[i])
                            .filter(|o| o.visible)
                            .map(|o| o.center())
                    })
                });
            let Some(pos) = pos else { continue };
            let q = if map {
                let v = (pos - orbit.target.xz())
                    * (ctx.screen_rect().height() / (orbit.distance * 0.83));
                ctx.screen_rect().center() + egui::vec2(v.x, v.y)
            } else {
                let Some((cam, transform)) = scene else {
                    continue;
                };
                let world = Vec3::new(pos.x, import.elevation(pos) + 1., pos.y);
                let Ok(q) = cam.world_to_viewport(transform, world) else {
                    continue;
                };
                egui::pos2(q.x, q.y)
            };
            if !p.clip_rect().contains(q) || !cells.insert(((q.x / 35.) as i32, (q.y / 30.) as i32))
            {
                continue;
            }
            if click.is_some_and(|v| v.distance(q) <= 11.) {
                hit = Some(n.id);
            }
            p.circle_filled(q, 7., n.status.color());
            p.circle_stroke(q, 7., egui::Stroke::new(1.5, egui::Color32::WHITE));
            p.text(
                q + egui::vec2(10., -5.),
                egui::Align2::LEFT_CENTER,
                n.title.chars().take(25).collect::<String>(),
                egui::FontId::proportional(12.),
                n.status.color(),
            );
        }
        if let Some(id) = hit {
            self.open = true;
            self.catalog = false;
            self.pick(book, id);
            self.consume_pick = true;
        }
    }
    pub(crate) fn focus_failed(&mut self) {
        self.message="Объект скрыт исходным фильтром или недоступен. Включите нужный слой явно; геометрия не изменена.".into();
    }
    pub fn smoke(&mut self, b: &Book) {
        self.start(None);
        self.map_layer = true;
        if let Some(n) = b.notes.first() {
            self.pick(b, n.id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sample() -> Book {
        Book {
            schema: 1,
            notes: vec![
                Note {
                    id: 1,
                    title: "Observation".into(),
                    object_ids: vec![10],
                    related_notes: vec![2],
                    ..default()
                },
                Note {
                    id: 2,
                    title: "Contradicts".into(),
                    ..default()
                },
            ]
            .into(),
            metrics: vec![
                Metric {
                    id: 3,
                    title: "Population".into(),
                    value: Value::Number(501.),
                    unit: "people".into(),
                    date: "2032".into(),
                    object_ids: vec![10],
                    ..default()
                },
                Metric {
                    id: 4,
                    title: "Population".into(),
                    value: Value::Number(502.),
                    unit: "people".into(),
                    date: "2032".into(),
                    ..default()
                },
            ]
            .into(),
            sync: None,
        }
    }
    #[test]
    fn wiki_validate_search_and_unlink() {
        let mut b = sample();
        let live = BTreeSet::from([10]);
        assert!(b.validate(&live).is_ok());
        assert_eq!(b.search("population", "all", None, None, 0, 10)["total"], 2);
        assert_eq!(b.search("", "all", Some(10), None, 0, 10)["total"], 2);
        b.remove(2);
        assert!(b.notes[0].related_notes.is_empty());
        b.retain(&BTreeSet::new());
        assert!(b.validate(&BTreeSet::new()).is_ok());
        assert!(b.notes[0].object_ids.is_empty());
    }
    #[test]
    fn wiki_rejects_invalid() {
        let mut b = sample();
        let live = BTreeSet::from([10]);
        b.notes[0].object_ids.push(999);
        assert!(b.validate(&live).is_err());
        b.notes[0].object_ids.pop();
        b.notes[0].photos.push(Photo {
            title: "bad".into(),
            url: "file:///etc/passwd".into(),
        });
        assert!(b.validate(&live).is_err());
        b.notes[0].photos.clear();
        b.notes[0].status = Status::Observed;
        assert!(b.validate(&live).is_err());
    }
}
