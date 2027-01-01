//! Project-owned read-only Wiki synchronization. Providers return observations;
//! only an explicitly reviewed, atomic candidate modifies the native Book.
use crate::wiki::{Book, Note, Source, Status};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub(crate) mod google;
pub(crate) mod local;
pub(crate) mod ui;

pub(crate) const MAX_FILE_BYTES: usize = 128 * 1024;
pub(crate) const MAX_FILES: usize = 500;
pub(crate) const MAX_SCAN_BYTES: usize = 8 * 1024 * 1024;
const MAX_BINDINGS: usize = 32;
const MAX_HISTORY: usize = 2;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) enum Provider {
    Local {
        folder: Option<String>,
        files: Vec<String>,
    },
    GoogleDrive {
        client_id: String,
        roots: Vec<String>,
    },
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Binding {
    pub id: String,
    pub label: String,
    pub provider: Provider,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ExternalFile {
    pub key: String,
    pub name: String,
    pub locator: String,
    pub revision: String,
    pub modified: String,
    pub hash: String,
    pub body: String,
    pub url: Option<String>,
    pub mime: String,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Unavailable {
    pub key: Option<String>,
    pub locator: String,
    pub reason: String,
}
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Scan {
    pub files: Vec<ExternalFile>,
    pub unavailable: Vec<Unavailable>,
    pub complete: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Availability {
    Present,
    Missing,
    Unavailable,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Record {
    pub binding_id: String,
    pub file_key: String,
    pub note_id: Option<u64>,
    pub external: ExternalFile,
    pub history: Vec<ExternalFile>,
    pub availability: Availability,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct State {
    pub schema: u32,
    pub bindings: Vec<Binding>,
    pub records: Vec<Record>,
}
impl Default for State {
    fn default() -> Self {
        Self {
            schema: 1,
            bindings: vec![],
            records: vec![],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum ChangeKind {
    Added,
    Updated,
    Unchanged,
    Removed,
    Unavailable,
    Conflict,
    Detached,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Decision {
    Skip,
    Apply,
    KeepLocal,
    TakeExternal,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Change {
    pub kind: ChangeKind,
    pub key: String,
    pub name: String,
    pub locator: String,
    pub note_id: Option<u64>,
    pub incoming: Option<ExternalFile>,
    pub existing_key: Option<String>,
    pub message: String,
    pub old_title: Option<String>,
    pub old_body: Option<String>,
}
impl Change {
    pub(crate) fn default_decision(&self) -> Decision {
        match self.kind {
            ChangeKind::Added | ChangeKind::Updated | ChangeKind::Removed => Decision::Apply,
            ChangeKind::Unavailable if self.existing_key.is_some() => Decision::Apply,
            _ => Decision::Skip,
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Preview {
    pub binding: Binding,
    pub base_hash: String,
    pub changes: Vec<Change>,
    pub complete: bool,
}

pub(crate) fn content_hash(body: &str) -> String {
    hash_bytes(body.as_bytes())
}
fn hash_bytes(bytes: &[u8]) -> String {
    ring::digest::digest(&ring::digest::SHA256, bytes)
        .as_ref()
        .iter()
        .map(|x| format!("{x:02x}"))
        .collect()
}
fn book_hash(book: &Book) -> Result<String, String> {
    serde_json::to_vec(book)
        .map(|bytes| hash_bytes(&bytes))
        .map_err(|_| "Wiki не сериализуется".into())
}
fn safe_text(value: &str, max: usize) -> bool {
    !value.trim().is_empty() && value.len() <= max && !value.contains('\0')
}
fn drive_id(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 256
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}
fn safe_url(value: &str) -> bool {
    let Ok(u) = url::Url::parse(value) else {
        return false;
    };
    value.len() <= 4096
        && u.scheme() == "https"
        && u.username().is_empty()
        && u.password().is_none()
        && u.host_str().is_some()
}
impl Binding {
    pub(crate) fn validate(&self) -> Result<(), String> {
        if uuid::Uuid::parse_str(&self.id).is_err() || !safe_text(&self.label, 200) {
            return Err("Укажите имя и корректный код привязки".into());
        }
        match &self.provider {
            Provider::Local { folder, files } => {
                if folder.is_none() && files.is_empty() {
                    return Err("Выберите локальную папку или файлы".into());
                }
                if folder.as_ref().is_some_and(|p| !safe_text(p, 4096))
                    || files.len() > MAX_FILES
                    || files.iter().any(|p| !safe_text(p, 4096))
                    || files.iter().collect::<BTreeSet<_>>().len() != files.len()
                {
                    return Err("Неверный набор выбранных локальных файлов".into());
                }
            }
            Provider::GoogleDrive { client_id, roots } => {
                if !safe_text(client_id, 512)
                    || !client_id.ends_with(".apps.googleusercontent.com")
                    || !client_id
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'))
                    || roots.is_empty()
                    || roots.len() > 64
                    || roots.iter().any(|r| !drive_id(r))
                    || roots.iter().collect::<BTreeSet<_>>().len() != roots.len()
                {
                    return Err("Google Drive: требуется Desktop OAuth client ID и выбранные коды папок/файлов".into());
                }
            }
        }
        Ok(())
    }
}
impl ExternalFile {
    fn valid(&self) -> bool {
        safe_text(&self.key, 4096)
            && safe_text(&self.name, 512)
            && safe_text(&self.locator, 4096)
            && safe_text(&self.revision, 512)
            && safe_text(&self.modified, 128)
            && safe_text(&self.mime, 256)
            && self.body.len() <= MAX_FILE_BYTES
            && !self.body.contains('\0')
            && self.hash == content_hash(&self.body)
            && self.url.as_ref().is_none_or(|u| safe_url(u))
    }
}
impl State {
    pub(crate) fn detach_notes(&mut self, notes: &BTreeSet<u64>) {
        for record in &mut self.records {
            if record.note_id.is_some_and(|id| !notes.contains(&id)) {
                record.note_id = None;
            }
        }
    }
    pub(crate) fn validate(&self, notes: &BTreeSet<u64>) -> Result<(), String> {
        if self.schema != 1 || self.bindings.len() > MAX_BINDINGS || self.records.len() > 5000 {
            return Err("Недопустимый размер/схема внешних источников Wiki".into());
        }
        let mut bindings = BTreeSet::new();
        for b in &self.bindings {
            b.validate()?;
            if !bindings.insert(&b.id) {
                return Err("Повторная привязка Wiki".into());
            }
        }
        let mut keys = BTreeSet::new();
        let mut global_files = BTreeSet::new();
        let mut linked = BTreeSet::new();
        for r in &self.records {
            let local = self
                .binding(&r.binding_id)
                .is_some_and(|b| matches!(b.provider, Provider::Local { .. }));
            if !global_files.insert((local, &r.file_key)) {
                return Err("Этот внешний файл уже связан с Wiki в другой привязке".into());
            }
            if !bindings.contains(&r.binding_id)
                || r.file_key != r.external.key
                || !keys.insert((&r.binding_id, &r.file_key))
                || !r.external.valid()
                || r.history.len() > MAX_HISTORY
                || r.history.iter().any(|x| !x.valid())
                || r.note_id
                    .is_some_and(|n| !notes.contains(&n) || !linked.insert(n))
            {
                return Err("Недопустимая история/ссылка внешнего источника Wiki".into());
            }
        }
        Ok(())
    }
    pub(crate) fn binding(&self, id: &str) -> Option<&Binding> {
        self.bindings.iter().find(|b| b.id == id)
    }
}
fn provider_compatible(a: &Provider, b: &Provider) -> bool {
    match (a, b) {
        (Provider::Local { .. }, Provider::Local { .. }) => true,
        (
            Provider::GoogleDrive { client_id: a, .. },
            Provider::GoogleDrive { client_id: b, .. },
        ) => a == b,
        _ => false,
    }
}
fn note_for<'a>(book: &'a Book, record: &Record) -> Option<&'a Note> {
    record
        .note_id
        .and_then(|id| book.notes.iter().find(|n| n.id == id))
}
fn body_changed(old: &ExternalFile, new: &ExternalFile) -> bool {
    old.body != new.body
}
fn title_changed(old: &ExternalFile, new: &ExternalFile) -> bool {
    old.name != new.name
}
fn conflict(note: &Note, old: &ExternalFile, new: &ExternalFile) -> bool {
    (body_changed(old, new) && note.body != old.body && note.body != new.body)
        || (title_changed(old, new) && note.title != old.name && note.title != new.name)
}
fn change_from(
    record: Option<&Record>,
    note: Option<&Note>,
    f: Option<ExternalFile>,
    kind: ChangeKind,
    key: String,
    locator: String,
    name: String,
    message: String,
) -> Change {
    Change {
        kind,
        key,
        name,
        locator,
        note_id: record
            .and_then(|r| r.note_id)
            .or_else(|| note.map(|n| n.id)),
        incoming: f,
        existing_key: record.map(|r| r.file_key.clone()),
        message,
        old_title: note
            .map(|n| n.title.clone())
            .or_else(|| record.map(|r| r.external.name.clone())),
        old_body: note
            .map(|n| n.body.clone())
            .or_else(|| record.map(|r| r.external.body.clone())),
    }
}
/// Complete scans alone can mark missing records. Stable native/provider keys
/// survive renames; a unique identical-content fallback is allowed only for
/// missing local path identities in complete scans.
pub(crate) fn preview(book: &Book, binding: &Binding, scan: Scan) -> Result<Preview, String> {
    binding.validate()?;
    let state = book.sync.as_ref();
    if let Some(old) = state.and_then(|s| s.binding(&binding.id)) {
        if !provider_compatible(&old.provider, &binding.provider) {
            return Err("Нельзя менять провайдера/Google client привязки. Создайте новую.".into());
        }
    }
    let existing: Vec<_> = state
        .into_iter()
        .flat_map(|s| s.records.iter())
        .filter(|r| r.binding_id == binding.id)
        .collect();
    let by_key: BTreeMap<_, _> = existing.iter().map(|r| (r.file_key.as_str(), *r)).collect();
    if scan.files.len() > MAX_FILES
        || scan.unavailable.len() > MAX_FILES * 2
        || scan.files.iter().map(|f| f.body.len()).sum::<usize>() > MAX_SCAN_BYTES
    {
        return Err("Превышен лимит просмотра. Выберите меньшую папку.".into());
    }
    let mut seen = BTreeSet::new();
    if scan
        .files
        .iter()
        .any(|f| !f.valid() || !seen.insert(f.key.as_str()))
    {
        return Err("Провайдер вернул повторный/невалидный документ".into());
    }
    if scan.unavailable.iter().any(|u| {
        !safe_text(&u.locator, 4096)
            || !safe_text(&u.reason, 1024)
            || u.key.as_ref().is_some_and(|k| !safe_text(k, 4096))
    }) {
        return Err("Некорректный статус недоступного документа".into());
    }
    let mut matched = BTreeSet::new();
    let mut changes = vec![];
    for file in &scan.files {
        if state.is_some_and(|s| {
            s.records.iter().any(|r| {
                r.binding_id != binding.id
                    && r.file_key == file.key
                    && s.binding(&r.binding_id).is_some_and(|b| {
                        matches!(b.provider, Provider::Local { .. })
                            == matches!(binding.provider, Provider::Local { .. })
                    })
            })
        }) {
            changes.push(change_from(
                None,
                None,
                None,
                ChangeKind::Unavailable,
                file.key.clone(),
                file.locator.clone(),
                file.name.clone(),
                "Файл уже связан с Wiki в другой привязке; дубликат не создаётся.".into(),
            ));
            continue;
        }
        let mut record = by_key.get(file.key.as_str()).copied();
        // Editors often replace a file atomically (new inode/handle ID).
        // Reconcile the same unique selected locator only if the prior native
        // identity was not found elsewhere. Never conflate a moved original
        // with a different new file occupying its former path.
        if record.is_none() && scan.complete && matches!(binding.provider, Provider::Local { .. }) {
            let same = existing
                .iter()
                .filter(|r| {
                    r.external.locator == file.locator
                        && !seen.contains(r.file_key.as_str())
                        && !matched.contains(&r.file_key)
                })
                .copied()
                .collect::<Vec<_>>();
            let count = scan
                .files
                .iter()
                .filter(|f| f.locator == file.locator)
                .count();
            if same.len() == 1 && count == 1 {
                record = Some(same[0]);
            }
        }
        if record.is_none()
            && scan.complete
            && matches!(binding.provider, Provider::Local { .. })
            && file.key.starts_with("path:")
        {
            let possible = existing
                .iter()
                .filter(|r| {
                    r.file_key.starts_with("path:")
                        && !seen.contains(r.file_key.as_str())
                        && r.external.hash == file.hash
                })
                .copied()
                .collect::<Vec<_>>();
            let new_count = scan
                .files
                .iter()
                .filter(|f| !by_key.contains_key(f.key.as_str()) && f.hash == file.hash)
                .count();
            if possible.len() == 1 && new_count == 1 {
                record = Some(possible[0]);
            }
        }
        let mut note = record.and_then(|r| note_for(book, r));
        let mut possible_existing = record.is_none()
            && scan.complete
            && matches!(binding.provider, Provider::Local { .. })
            && file.key.starts_with("path:")
            && existing
                .iter()
                .any(|r| r.file_key.starts_with("path:") && !seen.contains(r.file_key.as_str()));
        if record.is_none() {
            let available = book
                .notes
                .iter()
                .filter(|n| {
                    !state.is_some_and(|s| s.records.iter().any(|r| r.note_id == Some(n.id)))
                })
                .collect::<Vec<_>>();
            let exact: Vec<_> = available
                .iter()
                .copied()
                .filter(|n| {
                    n.sources.iter().any(|s| {
                        file.url.as_ref().is_some_and(|u| s.reference == *u)
                            || s.reference == file.locator
                            || file.key.strip_prefix("drive:").is_some_and(|id| {
                                google::parse_drive_id(&s.reference).ok().as_deref() == Some(id)
                            })
                    })
                })
                .collect();
            if exact.len() == 1 {
                note = Some(exact[0]);
            }
            let stem = |x: &str| {
                std::path::Path::new(x)
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or(x)
                    .to_lowercase()
            };
            possible_existing =
                !exact.is_empty() || available.iter().any(|n| stem(&n.title) == stem(&file.name));
        }
        if let Some(r) = record {
            if !matched.insert(r.file_key.clone()) {
                return Err("Повторное сопоставление внешнего файла".into());
            }
        }
        let (kind, message) = match (record, note) {
            (None,Some(_))=>(ChangeKind::Conflict,"Найдена существующая заметка с точным исходным документом. Подтвердите привязку, сохраняя локальный текст, или выберите внешний текст."),
            (None,None) if possible_existing=>(ChangeKind::Conflict,"Возможная существующая заметка. Выберите привязку или явное создание отдельной заметки."),
            (None, _) => (ChangeKind::Added, "Новая заметка с внешним источником."),
            (Some(_), None) => (
                ChangeKind::Detached,
                "Связь с удалённой заметкой сохранена; восстановление только явным действием.",
            ),
            (Some(r), Some(n)) if conflict(n, &r.external, file) => (
                ChangeKind::Conflict,
                "Локальное редактирование и внешний текст/название изменились. Выберите вручную.",
            ),
            (Some(r), _) if r.external == *file && r.availability == Availability::Present => {
                (ChangeKind::Unchanged, "Внешняя версия не изменилась.")
            }
            _ => (
                ChangeKind::Updated,
                "Обновление внешней версии; локальные связи и аннотации сохраняются.",
            ),
        };
        changes.push(change_from(
            record,
            note,
            Some(file.clone()),
            kind,
            file.key.clone(),
            file.locator.clone(),
            file.name.clone(),
            message.into(),
        ));
    }
    let mut unavailable_keys = BTreeSet::new();
    for u in &scan.unavailable {
        let record = u
            .key
            .as_deref()
            .and_then(|k| by_key.get(k).copied())
            .or_else(|| {
                let matches: Vec<_> = existing
                    .iter()
                    .filter(|r| r.external.locator == u.locator)
                    .copied()
                    .collect();
                (matches.len() == 1).then(|| matches[0])
            });
        if let Some(r) = record {
            if matched.contains(&r.file_key) || !unavailable_keys.insert(r.file_key.clone()) {
                continue;
            }
            matched.insert(r.file_key.clone());
        }
        changes.push(change_from(
            record,
            record.and_then(|r| note_for(book, r)),
            None,
            ChangeKind::Unavailable,
            u.key
                .clone()
                .unwrap_or_else(|| format!("unavailable:{}", content_hash(&u.locator))),
            u.locator.clone(),
            record
                .map(|r| r.external.name.clone())
                .unwrap_or_else(|| u.locator.clone()),
            u.reason.clone(),
        ));
    }
    for r in existing {
        if matched.contains(&r.file_key) {
            continue;
        }
        let kind = if scan.complete {
            ChangeKind::Removed
        } else {
            ChangeKind::Unavailable
        };
        changes.push(change_from(
            Some(r),
            note_for(book, r),
            None,
            kind,
            r.file_key.clone(),
            r.external.locator.clone(),
            r.external.name.clone(),
            if scan.complete {
                "Не найден в выбранном наборе. Заметка и предыдущий текст останутся в проекте."
            } else {
                "Неполный обход. Нельзя подтвердить удаление; снимок остаётся в проекте."
            }
            .into(),
        ));
    }
    changes.sort_by(|a, b| a.name.cmp(&b.name).then(a.key.cmp(&b.key)));
    Ok(Preview {
        binding: binding.clone(),
        base_hash: book_hash(book)?,
        changes,
        complete: scan.complete,
    })
}
/// Explicit first binding of a selected external document to a previously
/// authored native note. Never attach by title alone without review.
pub(crate) fn choose_existing(
    preview: &mut Preview,
    index: usize,
    book: &Book,
    note_id: Option<u64>,
) -> Result<(), String> {
    if book_hash(book)? != preview.base_hash {
        return Err("Wiki изменилась после просмотра".into());
    }
    let c = preview.changes.get_mut(index).ok_or("Строка отсутствует")?;
    if c.existing_key.is_some()
        || c.incoming.is_none()
        || !matches!(c.kind, ChangeKind::Added | ChangeKind::Conflict)
    {
        return Err("Эта запись уже имеет привязку".into());
    }
    if let Some(id) = note_id {
        if book
            .sync
            .as_ref()
            .is_some_and(|s| s.records.iter().any(|r| r.note_id == Some(id)))
        {
            return Err("Заметка уже связана с внешним документом".into());
        }
        let n = book
            .notes
            .iter()
            .find(|n| n.id == id)
            .ok_or("Заметка не найдена")?;
        c.note_id = Some(id);
        c.old_title = Some(n.title.clone());
        c.old_body = Some(n.body.clone());
        c.kind = ChangeKind::Conflict;
        c.message="Выбранная существующая заметка. Решите, сохранить локальный текст или заменить его внешним; связи и теги остаются.".into();
    } else {
        c.note_id = None;
        c.old_title = None;
        c.old_body = None;
        c.kind = ChangeKind::Added;
        c.message = "Явно выбрано создание отдельной заметки.".into();
    }
    Ok(())
}
fn new_note(book: &mut Book, file: &ExternalFile, binding: &Binding) -> u64 {
    let id = book.next_id();
    let note=Note{id,title:file.name.clone(),body:file.body.clone(),status:Status::Document,
        sources:vec![Source{title:format!("Внешний источник · {}",binding.label),reference:file.url.clone().unwrap_or_else(||file.locator.clone()),date:file.modified.clone(),status:Status::Document,detail:"Снимок внешнего документа. Содержание не является независимо проверенным фактом; источник доступен только при авторизации пользователя.".into()}],..Default::default()};
    book.notes.push(note);
    id
}
fn update_record(record: &mut Record, file: &ExternalFile) {
    if record.external != *file {
        record.history.insert(0, record.external.clone());
        record.history.truncate(MAX_HISTORY);
        record.external = file.clone();
        record.file_key = file.key.clone();
    }
    record.availability = Availability::Present;
}
/// One all-or-nothing candidate is built from the exact reviewed Book.
/// Never fetch, delete remote data or overwrite conflicting local text implicitly.
pub(crate) fn apply(
    book: &Book,
    preview: &Preview,
    decisions: &[Decision],
    live: &BTreeSet<u64>,
) -> Result<Book, String> {
    if book_hash(book)? != preview.base_hash {
        return Err("Wiki изменилась после просмотра. Повторите синхронизацию.".into());
    }
    if decisions.len() != preview.changes.len() {
        return Err("Неполный список решений".into());
    }
    preview.binding.validate()?;
    let mut next = book.clone();
    let mut state = next.sync.take().unwrap_or_default();
    if let Some(b) = state
        .bindings
        .iter_mut()
        .find(|b| b.id == preview.binding.id)
    {
        if !provider_compatible(&b.provider, &preview.binding.provider) {
            return Err("Провайдер привязки изменился".into());
        }
        *b = preview.binding.clone();
    } else {
        state.bindings.push(preview.binding.clone());
    }
    for (c, d) in preview.changes.iter().zip(decisions) {
        if *d == Decision::Skip {
            continue;
        }
        let idx = c.existing_key.as_ref().and_then(|k| {
            state
                .records
                .iter()
                .position(|r| r.binding_id == preview.binding.id && r.file_key == *k)
        });
        match c.kind {
            ChangeKind::Unchanged => continue,
            ChangeKind::Removed | ChangeKind::Unavailable => {
                if *d != Decision::Apply {
                    return Err("Недоступность не заменяет текст".into());
                }
                if let Some(i) = idx {
                    state.records[i].availability = if c.kind == ChangeKind::Removed {
                        Availability::Missing
                    } else {
                        Availability::Unavailable
                    };
                }
            }
            ChangeKind::Added => {
                if *d != Decision::Apply || idx.is_some() {
                    return Err("Неверное создание документа".into());
                }
                let f = c.incoming.as_ref().ok_or("Нет внешнего снимка")?;
                if !f.valid() {
                    return Err("Неверный документ".into());
                }
                if state
                    .records
                    .iter()
                    .any(|r| r.binding_id == preview.binding.id && r.file_key == f.key)
                {
                    return Err("Дубликат внешнего документа".into());
                }
                let id = new_note(&mut next, f, &preview.binding);
                state.records.push(Record {
                    binding_id: preview.binding.id.clone(),
                    file_key: f.key.clone(),
                    note_id: Some(id),
                    external: f.clone(),
                    history: vec![],
                    availability: Availability::Present,
                });
            }
            ChangeKind::Detached => {
                if *d != Decision::Apply {
                    return Err("Восстановление связи требует действия «Применить»".into());
                }
                let i = idx.ok_or("Запись привязки отсутствует")?;
                if state.records[i].note_id.is_some() {
                    return Err("Связь уже существует".into());
                }
                let f = c.incoming.as_ref().ok_or("Нет внешнего снимка")?;
                let id = new_note(&mut next, f, &preview.binding);
                state.records[i].note_id = Some(id);
                update_record(&mut state.records[i], f);
            }
            ChangeKind::Updated | ChangeKind::Conflict => {
                if idx.is_none() && c.existing_key.is_none() && c.kind == ChangeKind::Conflict {
                    let id = c
                        .note_id
                        .ok_or("Выберите существующую заметку или явное создание отдельной")?;
                    if !matches!(d, Decision::KeepLocal | Decision::TakeExternal) {
                        return Err("Привязка требует явного решения по локальному тексту".into());
                    }
                    let f = c.incoming.as_ref().ok_or("Нет внешнего снимка")?;
                    if !f.valid()
                        || state.records.iter().any(|r| {
                            r.note_id == Some(id)
                                || (r.binding_id == preview.binding.id && r.file_key == f.key)
                        })
                    {
                        return Err("Заметка или внешний документ уже имеют привязку".into());
                    }
                    let n = next
                        .notes
                        .iter_mut()
                        .find(|n| n.id == id)
                        .ok_or("Локальная заметка отсутствует")?;
                    if *d == Decision::TakeExternal {
                        n.body = f.body.clone();
                        n.title = f.name.clone();
                    }
                    state.records.push(Record {
                        binding_id: preview.binding.id.clone(),
                        file_key: f.key.clone(),
                        note_id: Some(id),
                        external: f.clone(),
                        history: vec![],
                        availability: Availability::Present,
                    });
                    continue;
                }
                let i = idx.ok_or("Запись привязки отсутствует")?;
                let record = &mut state.records[i];
                let f = c.incoming.as_ref().ok_or("Нет внешнего снимка")?;
                if !f.valid() {
                    return Err("Неверный документ".into());
                }
                let note = next
                    .notes
                    .iter_mut()
                    .find(|n| Some(n.id) == record.note_id)
                    .ok_or("Локальная заметка удалена")?;
                let is_conflict = conflict(note, &record.external, f);
                match d {
                    Decision::Apply => {
                        if is_conflict {
                            return Err("Конфликт требует явного решения".into());
                        }
                        if note.body == record.external.body {
                            note.body = f.body.clone();
                        }
                        if note.title == record.external.name {
                            note.title = f.name.clone();
                        }
                    }
                    Decision::KeepLocal => {} // new external snapshot kept independently
                    Decision::TakeExternal => {
                        note.body = f.body.clone();
                        note.title = f.name.clone();
                    }
                    Decision::Skip => unreachable!(),
                }
                update_record(record, f);
            }
        }
    }
    state
        .records
        .sort_by(|a, b| (&a.binding_id, &a.file_key).cmp(&(&b.binding_id, &b.file_key)));
    next.sync = Some(state);
    next.validate(live)?;
    Ok(next)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, AtomicUsize};
    fn apply_all(book: &Book, binding: &Binding, scan: Scan, live: &BTreeSet<u64>) -> Book {
        let p = preview(book, binding, scan).unwrap();
        let ds = p
            .changes
            .iter()
            .map(Change::default_decision)
            .collect::<Vec<_>>();
        apply(book, &p, &ds, live).unwrap()
    }
    fn temp() -> std::path::PathBuf {
        let p = std::env::temp_dir()
            .canonicalize()
            .unwrap()
            .join(format!("urban-wiki-sync-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir(&p).unwrap();
        p
    }
    #[test]
    fn existing_native_note_attaches_without_duplicate_or_lost_links() {
        let mut book = Book::default();
        let live = BTreeSet::from([77]);
        book.notes.push(Note {
            id: 100,
            title: "Curated observation".into(),
            body: "Native annotation".into(),
            object_ids: vec![77],
            tags: vec!["site".into()],
            sources: vec![Source {
                title: "source".into(),
                reference: "https://docs.google.com/document/d/doc1/edit".into(),
                date: "2026".into(),
                ..Default::default()
            }],
            ..Default::default()
        });
        let binding = Binding {
            id: uuid::Uuid::new_v4().to_string(),
            label: "Drive QA".into(),
            provider: Provider::GoogleDrive {
                client_id: "example.apps.googleusercontent.com".into(),
                roots: vec!["doc1".into()],
            },
        };
        let body = "External document version".to_owned();
        let f = ExternalFile {
            key: "drive:doc1".into(),
            name: "External".into(),
            locator: "Drive/External".into(),
            revision: "1".into(),
            modified: "2026".into(),
            hash: content_hash(&body),
            body,
            url: Some("https://docs.google.com/document/d/doc1/edit".into()),
            mime: "application/vnd.google-apps.document".into(),
        };
        let preview = preview(
            &book,
            &binding,
            Scan {
                files: vec![f],
                complete: true,
                unavailable: vec![],
            },
        )
        .unwrap();
        assert_eq!(preview.changes[0].kind, ChangeKind::Conflict);
        assert_eq!(preview.changes[0].note_id, Some(100));
        assert_eq!(preview.changes[0].default_decision(), Decision::Skip);
        assert!(apply(&book, &preview, &[Decision::Apply], &live).is_err());
        let result = apply(&book, &preview, &[Decision::KeepLocal], &live).unwrap();
        assert_eq!(result.notes.len(), 1);
        assert_eq!(result.notes[0], book.notes[0]);
        assert_eq!(result.sync.as_ref().unwrap().records[0].note_id, Some(100));
    }
    #[test]
    fn actual_local_scan_rename_atomic_replace_conflict_and_missing_preserve_native_links() {
        let dir = temp();
        let old = dir.join("initial.md");
        std::fs::write(&old, "# Source\nFirst edition.").unwrap();
        let b = Binding {
            id: uuid::Uuid::new_v4().to_string(),
            label: "Local QA".into(),
            provider: Provider::Local {
                folder: Some(dir.to_string_lossy().into_owned()),
                files: vec![],
            },
        };
        let live = BTreeSet::from([42]);
        let scan = || local::scan(&b, &AtomicBool::new(false), &AtomicUsize::new(0)).unwrap();
        let mut book = apply_all(&Book::default(), &b, scan(), &live);
        let id = book.notes[0].id;
        assert_eq!(book.notes.len(), 1);
        assert_eq!(book.notes[0].body, "# Source\nFirst edition.");
        book.notes[0].object_ids.push(42);
        book.notes[0].tags.push("local-annotation".into());
        book.notes[0].body.push_str("\nMy native commentary.");
        let renamed = dir.join("renamed.md");
        std::fs::rename(&old, &renamed).unwrap();
        let p = preview(&book, &b, scan()).unwrap();
        assert_eq!(p.changes.len(), 1);
        assert_eq!(p.changes[0].kind, ChangeKind::Updated);
        book = apply(&book, &p, &[Decision::Apply], &live).unwrap();
        assert_eq!(book.notes[0].id, id);
        assert!(book.notes[0].body.ends_with("My native commentary."));
        assert_eq!(book.notes[0].object_ids, [42]);
        // Typical editor atomic save: replacement gets a different file identity.
        let replacement = dir.join("replacement.tmp");
        std::fs::write(&replacement, "# Remote\nSecond edition.").unwrap();
        std::fs::remove_file(&renamed).unwrap();
        std::fs::rename(&replacement, &renamed).unwrap();
        let p = preview(&book, &b, scan()).unwrap();
        assert_eq!(p.changes.len(), 1);
        assert_eq!(p.changes[0].kind, ChangeKind::Conflict);
        assert!(apply(&book, &p, &[Decision::Apply], &live).is_err());
        let mut stale = book.clone();
        stale.notes[0].tags.push("changed-after-preview".into());
        assert!(apply(&stale, &p, &[Decision::KeepLocal], &live).is_err());
        book = apply(&book, &p, &[Decision::KeepLocal], &live).unwrap();
        assert_eq!(book.notes.len(), 1);
        assert_eq!(book.notes[0].id, id);
        assert_eq!(book.notes[0].tags, ["local-annotation"]);
        assert!(book.notes[0].body.ends_with("My native commentary."));
        assert_eq!(
            book.sync.as_ref().unwrap().records[0].external.body,
            "# Remote\nSecond edition."
        );
        assert!(!book.sync.as_ref().unwrap().records[0].history.is_empty());
        // A partial scan cannot report removal and never drops the native note.
        let p = preview(
            &book,
            &b,
            Scan {
                complete: false,
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(p.changes[0].kind, ChangeKind::Unavailable);
        let offline = apply(&book, &p, &[Decision::Apply], &live).unwrap();
        assert_eq!(offline.notes[0], book.notes[0]);
        assert_eq!(
            offline.sync.as_ref().unwrap().records[0].availability,
            Availability::Unavailable
        );
        std::fs::remove_file(&renamed).unwrap();
        let p = preview(&book, &b, scan()).unwrap();
        assert_eq!(p.changes[0].kind, ChangeKind::Removed);
        book = apply(&book, &p, &[Decision::Apply], &live).unwrap();
        assert_eq!(book.notes[0].id, id);
        assert_eq!(
            book.sync.as_ref().unwrap().records[0].availability,
            Availability::Missing
        );
        book.remove(id);
        assert_eq!(book.sync.as_ref().unwrap().records[0].note_id, None);
        book.validate(&live).unwrap();
        std::fs::remove_dir_all(dir).unwrap();
    }
}
