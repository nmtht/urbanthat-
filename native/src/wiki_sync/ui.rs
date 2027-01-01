//! Native read-only synchronization panel: select sources, fetch explicitly,
//! choose changes in a preview, then apply one validated Wiki transaction.
use super::{google, local, Binding, ChangeKind, Decision, Preview, Provider, MAX_FILES};
use crate::wiki;
use bevy_egui::egui;
use std::{
    collections::BTreeSet,
    fs::File,
    io::Read,
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        mpsc::{self, Receiver, TryRecvError},
        Arc,
    },
    thread,
    time::Duration,
};

enum Done {
    Authorized(Result<google::Session, String>),
    Loaded(Result<Option<google::Session>, String>),
    Scanned(Result<Preview, String>, Option<google::Session>),
    Credentials(Result<(), String>),
    Applied {
        before: Option<wiki::Book>,
        live: BTreeSet<u64>,
        result: Result<(wiki::Book, bool), String>,
    },
}

struct Task {
    cancel: Arc<AtomicBool>,
    progress: Arc<AtomicUsize>,
    receive: std::sync::Mutex<Receiver<Done>>,
    label: &'static str,
}
impl Drop for Task {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

pub(crate) struct Panel {
    pub open: bool,
    binding: Binding,
    saved_binding: bool,
    client: Option<google::DesktopClient>,
    session: Option<google::Session>,
    client_filename: String,
    drive_input: String,
    task: Option<Task>,
    preview: Option<Arc<Preview>>,
    decisions: Vec<Decision>,
    row: Option<usize>,
    filter: String,
    attach_filter: String,
    only_changes: bool,
    message: String,
    qa_scan: bool,
    qa_preview_reported: bool,
}
fn new_binding() -> Binding {
    Binding {
        id: uuid::Uuid::new_v4().to_string(),
        label: "Локальные материалы".into(),
        provider: Provider::Local {
            folder: None,
            files: vec![],
        },
    }
}
impl Default for Panel {
    fn default() -> Self {
        Self {
            open: false,
            binding: new_binding(),
            saved_binding: false,
            client: None,
            session: None,
            client_filename: String::new(),
            drive_input: String::new(),
            task: None,
            preview: None,
            decisions: vec![],
            row: None,
            filter: String::new(),
            attach_filter: String::new(),
            only_changes: true,
            message: String::new(),
            qa_scan: false,
            qa_preview_reported: false,
        }
    }
}

fn path_string(path: PathBuf) -> Result<String, String> {
    let path = path
        .into_os_string()
        .into_string()
        .map_err(|_| "Путь не представим в UTF-8")?;
    if path.is_empty() || path.contains(['\n', '\r', '\0']) {
        return Err("Некорректный путь".into());
    }
    Ok(path)
}
fn read_client(path: PathBuf) -> Result<google::DesktopClient, String> {
    let file = File::open(&path).map_err(|_| "Не удалось открыть выбранный JSON".to_owned())?;
    if !file
        .metadata()
        .map_err(|_| "Не удалось прочитать сведения о файле")?
        .is_file()
    {
        return Err("Выберите обычный файл OAuth JSON".into());
    }
    let mut bytes = Vec::new();
    file.take(64 * 1024 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| "Не удалось прочитать OAuth JSON")?;
    if bytes.len() > 64 * 1024 {
        return Err("OAuth JSON больше 64 КиБ".into());
    }
    google::DesktopClient::parse_json(&bytes)
        .map_err(|_| "Нужен действительный JSON OAuth 2.0 Client ID типа Desktop app".into())
}
fn kind_label(k: &ChangeKind) -> &'static str {
    match k {
        ChangeKind::Added => "Новый",
        ChangeKind::Updated => "Изменён",
        ChangeKind::Unchanged => "Без изменений",
        ChangeKind::Removed => "Не найден",
        ChangeKind::Unavailable => "Недоступен",
        ChangeKind::Conflict => "Конфликт",
        ChangeKind::Detached => "Отвязан",
    }
}
fn decision_label(d: &Decision) -> &'static str {
    match d {
        Decision::Skip => "Пропустить",
        Decision::Apply => "Принять",
        Decision::KeepLocal => "Оставить локальный текст",
        Decision::TakeExternal => "Принять внешний текст",
    }
}
fn allowed(kind: &ChangeKind) -> &'static [Decision] {
    match kind {
        ChangeKind::Conflict => &[Decision::Skip, Decision::KeepLocal, Decision::TakeExternal],
        ChangeKind::Detached => &[Decision::Skip, Decision::Apply],
        ChangeKind::Added
        | ChangeKind::Updated
        | ChangeKind::Removed
        | ChangeKind::Unavailable
        | ChangeKind::Unchanged => &[Decision::Skip, Decision::Apply],
    }
}
fn choice_ui(ui: &mut egui::Ui, index: usize, kind: &ChangeKind, decision: &mut Decision) {
    egui::ComboBox::from_id_salt(("sync_decision", index))
        .selected_text(decision_label(decision))
        .show_ui(ui, |ui| {
            for choice in allowed(kind) {
                ui.selectable_value(decision, choice.clone(), decision_label(choice));
            }
        });
}

impl Panel {
    fn invalidate(&mut self) {
        self.preview = None;
        self.decisions.clear();
        self.row = None;
    }
    fn choose(&mut self, binding: Binding, saved: bool) {
        self.task = None;
        self.invalidate();
        self.client = None;
        self.session = None;
        self.client_filename.clear();
        self.drive_input.clear();
        self.binding = binding;
        self.saved_binding = saved;
        self.message.clear();
    }
    fn start(
        &mut self,
        ctx: &egui::Context,
        label: &'static str,
        action: impl FnOnce(&AtomicBool, &AtomicUsize) -> Done + Send + 'static,
    ) {
        if self.task.is_some() {
            return;
        }
        let cancel = Arc::new(AtomicBool::new(false));
        let progress = Arc::new(AtomicUsize::new(0));
        let (send, receive) = mpsc::channel();
        let c = Arc::clone(&cancel);
        let p = Arc::clone(&progress);
        let ctx = ctx.clone();
        let spawned = thread::Builder::new()
            .name("urban-wiki-sync".into())
            .spawn(move || {
                let result = action(&c, &p);
                if !c.load(Ordering::Relaxed) {
                    let _ = send.send(result);
                }
                ctx.request_repaint();
            });
        match spawned {
            Ok(_) => {
                self.task = Some(Task {
                    cancel,
                    progress,
                    receive: std::sync::Mutex::new(receive),
                    label,
                });
                self.message.clear();
            }
            Err(_) => self.message = "Не удалось запустить фоновую задачу".into(),
        }
    }
    fn poll(
        &mut self,
        ctx: &egui::Context,
        book: &mut Option<wiki::Book>,
        live_now: &BTreeSet<u64>,
    ) -> bool {
        let Some(task) = &self.task else {
            return false;
        };
        if task.cancel.load(Ordering::Relaxed) {
            self.task = None;
            return false;
        }
        let received = task
            .receive
            .lock()
            .map(|rx| rx.try_recv())
            .unwrap_or(Err(TryRecvError::Disconnected));
        let done = match received {
            Ok(done) => done,
            Err(TryRecvError::Empty) => {
                ctx.request_repaint_after(Duration::from_millis(120));
                return false;
            }
            Err(TryRecvError::Disconnected) => {
                self.task = None;
                self.message = "Фоновая задача завершилась без результата".into();
                return false;
            }
        };
        self.task = None;
        ctx.request_repaint();
        match done {
            Done::Authorized(Ok(session)) | Done::Loaded(Ok(Some(session))) => {
                self.session = Some(session);
                self.message =
                    "Доступ для чтения получен. Теперь можно запросить выбранные материалы.".into();
            }
            Done::Loaded(Ok(None)) => {
                self.message = "Сохранённый вход для этого источника не найден".into()
            }
            Done::Authorized(Err(e)) | Done::Loaded(Err(e)) | Done::Credentials(Err(e)) => {
                self.message = e
            }
            Done::Credentials(Ok(())) => {
                self.message = "Настройка локального хранилища учётных данных выполнена".into()
            }
            Done::Applied {
                before,
                live,
                result,
            } => {
                // The expensive, fully validated candidate was built off the UI
                // thread. Do not replace a Wiki edited/reopened in the meantime.
                let same_book = match (&before, &*book) {
                    (None, None) => true,
                    (Some(a), Some(b)) => a.same_storage(b),
                    _ => false,
                };
                if !same_book || live != *live_now {
                    self.message =
                        "Проект изменился после подтверждения. Выполните повторное сканирование."
                            .into();
                    self.invalidate();
                    return false;
                }
                match result {
                    Ok((next, true)) => {
                        *book = Some(next);
                        self.saved_binding = true;
                        self.message = "Изменения записаны в Wiki. Доступна Отмена.".into();
                        self.invalidate();
                        return true;
                    }
                    Ok((_, false)) => {
                        self.message = "Нет изменений для записи.".into();
                        self.invalidate();
                    }
                    Err(e) => self.message = e,
                }
            }
            Done::Scanned(result, session) => {
                if let Some(s) = session {
                    self.session = Some(s);
                }
                match result {
                    Ok(preview) => {
                        self.decisions = preview
                            .changes
                            .iter()
                            .map(|change| change.default_decision())
                            .collect();
                        self.message = format!(
                            "Предпросмотр: {} результатов. Проект пока не изменён.",
                            preview.changes.len()
                        );
                        self.row = None;
                        self.preview = Some(Arc::new(preview));
                    }
                    Err(e) => self.message = e,
                }
            }
        }
        false
    }
    fn setup_local(&mut self, ui: &mut egui::Ui) {
        let Provider::Local { folder, files } = &mut self.binding.provider else {
            return;
        };
        let mut changed = false;
        ui.small("Читаются только выбранные пути: UTF-8 Markdown, TXT, текст основной части DOCX. Без ссылок, вложений и макросов. Лимиты: 128 КиБ/файл, до 500 файлов и 8 МиБ данных.");
        ui.horizontal(|ui| {
            if ui.button("Выбрать папку…").clicked() {
                if let Some(path) = rfd::FileDialog::new()
                    .set_title("Выбрать папку материалов Wiki")
                    .pick_folder()
                {
                    match path_string(path) {
                        Ok(path) => {
                            *folder = Some(path);
                            changed = true;
                        }
                        Err(e) => self.message = e,
                    }
                }
            }
            if folder.is_some() && ui.button("Убрать папку").clicked() {
                *folder = None;
                changed = true;
            }
        });
        if let Some(path) = folder {
            ui.label(path.as_str());
        }
        if ui.button("Добавить файлы…").clicked() {
            if let Some(paths) = rfd::FileDialog::new()
                .set_title("Выбрать материалы Wiki")
                .add_filter("Markdown, текст, Word", &["md", "markdown", "txt", "docx"])
                .pick_files()
            {
                for path in paths {
                    match path_string(path) {
                        Ok(path) if files.contains(&path) => {}
                        Ok(path) if files.len() < MAX_FILES => {
                            files.push(path);
                            changed = true;
                        }
                        Ok(_) => {
                            self.message = format!("Допускается не более {MAX_FILES} файлов");
                            break;
                        }
                        Err(e) => self.message = e,
                    }
                }
            }
        }
        if !files.is_empty() {
            let mut remove = None;
            egui::ScrollArea::vertical()
                .id_salt("sync_selected_paths")
                .max_height(115.)
                .show(ui, |ui| {
                    for (index, path) in files.iter().enumerate() {
                        ui.horizontal_wrapped(|ui| {
                            if ui.small_button("×").clicked() {
                                remove = Some(index);
                            }
                            ui.label(path);
                        });
                    }
                });
            if let Some(index) = remove {
                files.remove(index);
                changed = true;
            }
        }
        if changed {
            self.invalidate();
        }
    }
    fn setup_google(&mut self, ui: &mut egui::Ui) {
        ui.small("Google Drive: read-only OAuth 2.0, выбранные файлы/папки; Google Документы экспортируются как текст. Укажите собственный Desktop OAuth Client ID. Браузер покажет аккаунт и разрешение. JSON клиента и токены не записываются в проект.");
        let mut changed = false;
        if ui.button("Выбрать OAuth Desktop JSON…").clicked() {
            if let Some(path) = rfd::FileDialog::new()
                .set_title("Выберите Google OAuth Desktop client JSON")
                .add_filter("JSON", &["json"])
                .pick_file()
            {
                match read_client(path.clone()) {
                    Ok(client) => {
                        if let Provider::GoogleDrive { client_id, .. } = &mut self.binding.provider
                        {
                            if self.saved_binding
                                && !client_id.is_empty()
                                && client_id.as_str() != client.client_id()
                            {
                                self.message = "Этот источник привязан к другому OAuth Client ID. Создайте новый источник.".into();
                            } else {
                                *client_id = client.client_id().to_owned();
                                self.client_filename = path
                                    .file_name()
                                    .map(|x| x.to_string_lossy().into_owned())
                                    .unwrap_or_else(|| "OAuth JSON".into());
                                self.client = Some(client);
                                self.session = None;
                                changed = true;
                            }
                        }
                    }
                    Err(e) => self.message = e,
                }
            }
        }
        if self.client.is_some() {
            ui.small(format!(
                "Клиент загружен в память: {}",
                self.client_filename
            ));
        }
        if let Provider::GoogleDrive { roots, .. } = &mut self.binding.provider {
            ui.horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.drive_input)
                        .hint_text("URL папки/файла Google Drive или ID")
                        .desired_width(340.),
                );
                if ui
                    .add_enabled(roots.len() < 64, egui::Button::new("Добавить"))
                    .clicked()
                {
                    match google::parse_drive_id(self.drive_input.trim()) {
                        Ok(id) => {
                            if !roots.contains(&id) {
                                roots.push(id);
                                changed = true;
                            }
                            self.drive_input.clear();
                        }
                        Err(e) => self.message = e,
                    }
                }
            });
            let mut remove = None;
            egui::ScrollArea::vertical()
                .id_salt("sync_selected_roots")
                .max_height(115.)
                .show(ui, |ui| {
                    for (index, id) in roots.iter().enumerate() {
                        ui.horizontal(|ui| {
                            if ui.small_button("×").clicked() {
                                remove = Some(index);
                            }
                            ui.label(id);
                        });
                    }
                });
            if let Some(index) = remove {
                roots.remove(index);
                changed = true;
            }
        }
        if changed {
            self.invalidate();
        }
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(
                    self.client.is_some(),
                    egui::Button::new("Войти через браузер…"),
                )
                .clicked()
            {
                if let Some(client) = self.client.clone() {
                    self.start(
                        ui.ctx(),
                        "Авторизация Google",
                        move |cancel, progress| {
                            Done::Authorized(google::authorize(client, cancel, progress))
                        },
                    );
                }
            }
            if ui
                .add_enabled(
                    self.client.is_some(),
                    egui::Button::new("Использовать сохранённый вход"),
                )
                .clicked()
            {
                if let Some(client) = self.client.clone() {
                    let id = self.binding.id.clone();
                    self.start(
                        ui.ctx(),
                        "Локальное хранилище учётных данных",
                        move |_, _| Done::Loaded(google::load_saved(&client, &id)),
                    );
                }
            }
            if ui
                .add_enabled(
                    self.session.is_some(),
                    egui::Button::new("Сохранить вход в ОС"),
                )
                .clicked()
            {
                if let Some(session) = self.session.clone() {
                    let id = self.binding.id.clone();
                    self.start(
                        ui.ctx(),
                        "Сохранение входа в ОС",
                        move |_, _| Done::Credentials(google::save_session(&session, &id)),
                    );
                }
            }
            if ui
                .add_enabled(self.session.is_some(), egui::Button::new("Выйти из сеанса"))
                .clicked()
            {
                self.session = None;
                self.invalidate();
                self.message = "Локальный сеанс завершён; сохранённый вход не удалён".into();
            }
            if let Provider::GoogleDrive { client_id, .. } = &self.binding.provider {
                if ui
                    .add_enabled(
                        !client_id.is_empty(),
                        egui::Button::new("Удалить сохранённый вход"),
                    )
                    .clicked()
                {
                    let client_id = client_id.clone();
                    let id = self.binding.id.clone();
                    self.session = None;
                    self.invalidate();
                    self.start(
                        ui.ctx(),
                        "Удаление локального входа",
                        move |_, _| Done::Credentials(google::forget_saved(&client_id, &id)),
                    );
                }
            }
        });
        ui.small(if self.session.is_some() {
            "Сеанс чтения активен"
        } else {
            "Сеанс чтения отсутствует. Вход выполняется только по кнопке."
        });
    }

    fn scan(&mut self, ctx: &egui::Context, book: &Option<wiki::Book>) {
        if self.task.is_some() {
            return;
        }
        let binding = self.binding.clone();
        let book = book.clone().unwrap_or_default();
        self.invalidate();
        match &binding.provider {
            Provider::Local { .. } => {
                self.start(
                    ctx,
                    "Чтение выбранных локальных материалов",
                    move |cancel, progress| {
                        let result = local::scan(&binding, cancel, progress)
                            .and_then(|scan| super::preview(&book, &binding, scan));
                        Done::Scanned(result, None)
                    },
                );
            }
            Provider::GoogleDrive { .. } => {
                if let Some(mut session) = self.session.clone() {
                    self.start(
                        ctx,
                        "Чтение выбранных материалов Google Drive",
                        move |cancel, progress| {
                            let result = google::scan(&binding, &mut session, cancel, progress)
                                .and_then(|scan| super::preview(&book, &binding, scan));
                            Done::Scanned(result, Some(session))
                        },
                    );
                } else {
                    self.message = "Сначала выполните вход".into();
                }
            }
        }
    }

    fn start_apply(
        &mut self,
        ctx: &egui::Context,
        book: &Option<wiki::Book>,
        live: &BTreeSet<u64>,
    ) {
        let Some(preview) = self.preview.clone() else {
            return;
        };
        let decisions = self.decisions.clone();
        let before = book.clone();
        let live = live.clone();
        self.start(
            ctx,
            "Проверка и подготовка записи Wiki",
            move |_, progress| {
                let original = before.clone().unwrap_or_default();
                let result = super::apply(&original, &preview, &decisions, &live).map(|next| {
                    let changed = next != original;
                    (next, changed)
                });
                progress.store(decisions.len(), Ordering::Relaxed);
                Done::Applied {
                    before,
                    live,
                    result,
                }
            },
        );
    }

    /// Native QA entrypoint receives an explicitly supplied local fixture
    /// directory; preview is produced by the same background worker as normal
    /// usage. No automatic application of the preview or external writes.
    pub(crate) fn qa_open_local(&mut self, folder: String) {
        let mut binding = new_binding();
        binding.provider = Provider::Local {
            folder: Some(folder),
            files: vec![],
        };
        self.choose(binding, false);
        self.open = true;
        self.qa_scan = true;
        self.qa_preview_reported = false;
    }

    /// This method may be called every frame. It returns true only after the
    /// explicit apply click successfully installs a validated Book.
    pub fn show(
        &mut self,
        ctx: &egui::Context,
        book: &mut Option<wiki::Book>,
        live: &BTreeSet<u64>,
    ) -> bool {
        if !self.open {
            self.task = None;
            return false;
        }
        if self.qa_scan {
            self.qa_scan = false;
            self.scan(ctx, book);
        }
        let mut open = self.open;
        let mut confirm = false;
        let mut attach: Option<(usize, Option<u64>)> = None;
        egui::Window::new("Внешние материалы · синхронизация Wiki")
            .id(egui::Id::new("native_wiki_sync"))
            .default_width(760.).default_height(620.).vscroll(true).open(&mut open)
            .show(ctx, |ui| {
                ui.label("Внешние источники → проект. Сначала выберите материалы и посмотрите изменения, затем подтвердите запись. Исходные файлы и Google Drive никогда не изменяются.");
                let busy = self.task.is_some();
                ui.add_enabled_ui(!busy, |ui| {
                    let mut selection = None;
                    ui.horizontal_wrapped(|ui| {
                        if ui.button("+ Новый источник").clicked() { selection = Some((new_binding(), false)); }
                        egui::ComboBox::from_id_salt("wiki_sync_binding").selected_text(if self.saved_binding { self.binding.label.as_str() } else { "Новый источник" }).show_ui(ui, |ui| {
                            if let Some(state) = book.as_ref().and_then(|b| b.sync.as_ref()) {
                                for binding in &state.bindings {
                                    if ui.selectable_label(self.saved_binding && binding.id == self.binding.id, &binding.label).clicked() {
                                        selection = Some((binding.clone(), true));
                                    }
                                }
                            }
                        });
                    });
                    if let Some((binding, saved)) = selection { self.choose(binding, saved); }
                    if ui.add(egui::TextEdit::singleline(&mut self.binding.label).char_limit(200)).changed() { self.invalidate(); }
                    ui.horizontal(|ui| {
                        let is_local = matches!(&self.binding.provider, Provider::Local { .. });
                        if ui.add_enabled(!self.saved_binding && !is_local, egui::Button::new("Локальные файлы")).clicked() {
                            self.binding.provider = Provider::Local { folder: None, files: vec![] };
                            self.client = None; self.session = None; self.invalidate();
                        }
                        if ui.add_enabled(!self.saved_binding && is_local, egui::Button::new("Google Drive")).clicked() {
                            self.binding.provider = Provider::GoogleDrive { client_id: String::new(), roots: vec![] };
                            self.binding.label = "Google Drive".into(); self.invalidate();
                        }
                    });
                    if matches!(&self.binding.provider, Provider::Local { .. }) { self.setup_local(ui); }
                    else { self.setup_google(ui); }
                    let ready = self.binding.validate().is_ok() && match &self.binding.provider {
                        Provider::Local { folder, files } => folder.is_some() || !files.is_empty(),
                        Provider::GoogleDrive { roots, .. } => self.session.is_some() && !roots.is_empty(),
                    };
                    ui.separator();
                    ui.small("Даже если связь сохранена в проекте, файлы не читаются автоматически при открытии. Нажмите кнопку, только если разрешаете чтение указанных путей/ID.");
                    if ui.add_enabled(ready, egui::Button::new("Сканировать выбранные материалы → предпросмотр")).clicked() {
                        self.scan(ui.ctx(), book);
                    }
                });
                if let Some(task) = &self.task {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(format!("{} · обработано {}", task.label, task.progress.load(Ordering::Relaxed)));
                        if ui.button("Отмена").clicked() {
                            task.cancel.store(true, Ordering::Relaxed);
                        }
                    });
                    if task.cancel.load(Ordering::Relaxed) {
                        self.task = None;
                        self.message = "Отменено. Проект не изменён.".into();
                    }
                }
                if let Some(preview) = &self.preview {
                    ui.separator();
                    ui.heading("Предпросмотр изменений");
                    if !preview.complete { ui.colored_label(egui::Color32::YELLOW,"Сканирование неполное: недоступность не означает удаление."); }
                    ui.small("Ни одна локальная заметка не удаляется автоматически. Существующие теги, связи с объектами и пользовательские аннотации сохраняются. Конфликт текста требует явного решения.");
                    ui.horizontal_wrapped(|ui| {
                        ui.checkbox(&mut self.only_changes, "Только изменения");
                        ui.add(egui::TextEdit::singleline(&mut self.filter).hint_text("Найти имя/путь"));
                        if ui.add_enabled(!busy, egui::Button::new("Все пропустить")).clicked() { self.decisions.fill(Decision::Skip); }
                        if ui.add_enabled(!busy, egui::Button::new("Безопасные решения по умолчанию")).clicked() {
                            self.decisions = preview.changes.iter().map(|c| c.default_decision()).collect();
                        }
                    });
                    let query = self.filter.to_lowercase();
                    let rows: Vec<_> = preview.changes.iter().enumerate().filter(|(_, c)| {
                        (!self.only_changes || c.kind != ChangeKind::Unchanged) && (query.is_empty() || c.name.to_lowercase().contains(&query) || c.locator.to_lowercase().contains(&query))
                    }).map(|(i,_)| i).collect();
                    ui.label(format!("Показано {} / {} · выбрано к записи {}",rows.len(),preview.changes.len(),self.decisions.iter().filter(|d| **d != Decision::Skip).count()));
                    egui::ScrollArea::vertical().id_salt("wiki_sync_diff_rows").max_height(210.).show_rows(ui, 25., rows.len(), |ui, range| {
                        for row in range {
                            let i = rows[row];
                            let c = &preview.changes[i];
                            ui.horizontal(|ui| {
                                ui.add_enabled_ui(!busy, |ui| choice_ui(ui, i, &c.kind, &mut self.decisions[i]));
                                if ui.selectable_label(self.row == Some(i), format!("{} · {}",kind_label(&c.kind),c.name)).clicked() { self.row = Some(i); }
                            });
                        }
                    });
                    if let Some(c) = self.row.and_then(|i| preview.changes.get(i)) {
                        ui.label(format!("{} · {}",kind_label(&c.kind),c.locator));
                        if !busy&&c.existing_key.is_none()&&c.incoming.is_some()&&matches!(c.kind,ChangeKind::Added|ChangeKind::Conflict){
                            ui.collapsing("Связать с уже существующей заметкой (без дубликата)",|ui|{
                                ui.add(egui::TextEdit::singleline(&mut self.attach_filter).hint_text("Название / ID заметки"));
                                let q=self.attach_filter.to_lowercase();
                                if let Some(book)=book.as_ref(){
                                    egui::ScrollArea::vertical().id_salt("wiki_sync_attach_notes").max_height(120.).show(ui,|ui|{
                                        for note in book.notes.iter().filter(|n|{
                                            (q.is_empty()||n.title.to_lowercase().contains(&q)||n.id.to_string().contains(&q))
                                                &&!book.sync.as_ref().is_some_and(|s|s.records.iter().any(|r|r.note_id==Some(n.id)))
                                        }).take(100){
                                            if ui.selectable_label(c.note_id==Some(note.id),format!("{} · {}",note.title,note.id)).clicked(){attach=Some((self.row.unwrap(),Some(note.id)));}
                                        }
                                    });
                                }
                                if ui.button("Явно создать отдельную заметку").clicked(){attach=Some((self.row.unwrap(),None));}
                            });
                        }
                        ui.small(&c.message);
                        if let Some(id) = c.note_id { ui.small(format!("ID существующей заметки: {id}")); }
                        ui.columns(2, |cols| {
                            cols[0].strong("Текст в проекте");
                            cols[1].strong("Внешняя версия");
                            for (i, text) in [c.old_body.as_deref(), c.incoming.as_ref().map(|f| f.body.as_str())].into_iter().enumerate() {
                                egui::ScrollArea::vertical().id_salt(("wiki_sync_body", i)).max_height(180.).show(&mut cols[i], |ui| {
                                    ui.label(text.unwrap_or("Нет текста"));
                                });
                            }
                        });
                    }
                    if ui.add_enabled(!busy, egui::Button::new("Подтвердить выбранные изменения в проекте")).clicked() {
                        confirm = true;
                    }
                }
                if !self.message.is_empty() { ui.separator(); ui.label(&self.message); }
            });
        self.open = open;
        if !open {
            if self.task.is_some() {
                self.task = None;
                self.message = "Задача отменена при закрытии. Проект не изменён.".into();
            }
            return false;
        }
        if let Some((index, id)) = attach {
            if let (Some(p), Some(book)) = (self.preview.as_mut(), book.as_ref()) {
                match super::choose_existing(Arc::make_mut(p), index, book, id) {
                    Ok(()) => {
                        self.decisions[index] = if id.is_some() {
                            Decision::KeepLocal
                        } else {
                            Decision::Apply
                        }
                    }
                    Err(e) => self.message = e,
                }
            }
        }
        if confirm {
            self.start_apply(ctx, book, live);
        }
        // Render and process Cancel/Close before accepting any completed result.
        // The next rendered frame shows the preview, never an unreviewed apply.
        let preview_was_rendered = self.preview.is_some();
        let changed = self.poll(ctx, book, live);
        if preview_was_rendered
            && !self.qa_preview_reported
            && std::env::args().any(|arg| arg == "--wiki-sync-ui-smoke")
        {
            self.qa_preview_reported = true;
            println!("WIKI_SYNC_UI_PREVIEW");
            crate::simulation::mark_smoke_ready();
        }
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, time::Instant};

    // Exercise the actual local-provider worker and native panel entrypoint.
    // The explicit confirm handler is tested independently from pointer
    // coordinates so headless CI is not dependent on font positioning.
    #[test]
    fn native_preview_apply_stale_and_cancel() {
        let dir = std::env::temp_dir()
            .canonicalize()
            .unwrap()
            .join(format!("ut-sync-ui-{}", uuid::Uuid::new_v4()));
        fs::create_dir(&dir).unwrap();
        fs::write(dir.join("actual.md"), "# Actual fixture\nRead-only.").unwrap();
        let ctx = egui::Context::default();
        let live = BTreeSet::new();
        let mut book = Some(wiki::Book::default());
        let mut panel = Panel::default();
        let frame = |panel: &mut Panel, book: &mut Option<wiki::Book>| {
            let mut changed = false;
            let _ = ctx.run(egui::RawInput::default(), |ctx| {
                changed = panel.show(ctx, book, &live);
            });
            changed
        };
        let settle = |panel: &mut Panel, book: &mut Option<wiki::Book>| {
            let timeout = Instant::now() + Duration::from_secs(5);
            let mut changed = false;
            while panel.task.is_some() {
                assert!(Instant::now() < timeout, "Sync worker timed out");
                changed |= frame(panel, book);
                thread::sleep(Duration::from_millis(5));
            }
            changed
        };
        panel.qa_open_local(dir.to_str().unwrap().to_owned());
        assert!(!frame(&mut panel, &mut book));
        assert!(!settle(&mut panel, &mut book));
        assert_eq!(panel.preview.as_ref().unwrap().changes.len(), 1);
        assert!(book.as_ref().unwrap().notes.is_empty());

        panel.start_apply(&ctx, &book, &live);
        // Mutate the original while the validated candidate is in flight.
        book.as_mut().unwrap().notes.push(wiki::Note {
            id: 101,
            title: "Concurrent note".into(),
            ..Default::default()
        });
        assert!(!settle(&mut panel, &mut book));
        assert_eq!(book.as_ref().unwrap().notes.len(), 1);
        assert!(panel.preview.is_none());

        panel.scan(&ctx, &book);
        assert!(!settle(&mut panel, &mut book));
        panel.start_apply(&ctx, &book, &live);
        panel
            .task
            .as_ref()
            .unwrap()
            .cancel
            .store(true, Ordering::Relaxed);
        assert!(!settle(&mut panel, &mut book));
        assert_eq!(book.as_ref().unwrap().notes.len(), 1);

        panel.start_apply(&ctx, &book, &live);
        assert!(settle(&mut panel, &mut book));
        let b = book.as_ref().unwrap();
        assert_eq!(b.notes.len(), 2);
        assert_eq!(b.notes[0].title, "Concurrent note");
        assert!(b.notes.iter().any(|n| n.body.contains("Read-only.")));
        assert_eq!(
            fs::read_to_string(dir.join("actual.md")).unwrap(),
            "# Actual fixture\nRead-only."
        );
        fs::remove_dir_all(dir).unwrap();
    }
}
