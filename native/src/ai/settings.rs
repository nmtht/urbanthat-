use super::*;
use bevy_egui::egui;
use std::sync::{mpsc, Mutex};

pub(super) const PROBE: &str = "Ответь одним словом OK.";
pub struct Panel {
    pub open: bool,
    pub(super) chat: chat::Chat,
    loaded: bool,
    pub(super) store: profiles::Store,
    current: Profile,
    selected: bool,
    secret: String,
    keep: bool,
    confirm: bool,
    models: Vec<String>,
    status: String,
    job: Option<Mutex<mpsc::Receiver<Result<Response>>>>,
}
impl Default for Panel {
    fn default() -> Self {
        Self {
            open: false,
            chat: Default::default(),
            loaded: false,
            store: Default::default(),
            current: Profile::new(DeepSeek),
            selected: false,
            secret: String::new(),
            keep: false,
            confirm: false,
            models: vec![],
            status: String::new(),
            job: None,
        }
    }
}
impl Panel {
    fn choose(&mut self, p: Profile, selected: bool) {
        self.current = p;
        self.selected = selected;
        self.secret = String::new();
        self.confirm = false;
        self.keep = false;
        self.models.clear();
        self.status.clear();
    }
    fn start(&mut self, test: bool) {
        let p = self.current.clone();
        let key = if self.selected {
            match self.store.key(&p) {
                Ok(k) => k,
                Err(e) => {
                    self.status = e.into();
                    return;
                }
            }
        } else {
            self.secret.trim().to_owned()
        };
        let (tx, rx) = mpsc::channel();
        self.job = Some(Mutex::new(rx));
        self.status = "Ожидание ответа…".into();
        std::thread::spawn(move || {
            let _ = tx.send(request(&p, &key, test.then_some(PROBE)));
        });
    }
    fn poll(&mut self, ctx: &egui::Context) {
        let Some(rx) = self.job.as_mut() else { return };
        let result = rx.get_mut().unwrap().try_recv();
        self.status = match result {
            Err(mpsc::TryRecvError::Empty) => {
                ctx.request_repaint_after(Duration::from_millis(100));
                return;
            }
            Err(_) => "Запрос прерван".into(),
            Ok(Err(e)) => e.into(),
            Ok(Ok(Response::Models(m))) => {
                self.models = m;
                format!(
                    "Получено моделей · {}. Выберите текстовую модель",
                    self.models.len()
                )
            }
            Ok(Ok(Response::Text(t))) => format!("Ответ получен · {} знаков", t.chars().count()),
        };
        self.job = None;
    }
    pub fn show(&mut self, ctx: &egui::Context, paste: &mut paste::Paste<'_>) {
        self.poll(ctx);
        if !self.open {
            return;
        }
        self.load_profiles();
        self.window(ctx, paste);
    }
    pub(super) fn load_profiles(&mut self) {
        if !self.loaded {
            self.loaded = true;
            if let Err(e) = self.store.load() {
                self.status = e.into()
            }
        }
    }
    fn window(&mut self, ctx: &egui::Context, paste: &mut paste::Paste<'_>) {
        let mut visible = true;
        egui::Window::new("ИИ · Подключения")
            .default_width(430.)
            .open(&mut visible)
            .vscroll(true)
            .show(ctx, |ui| {
                ui.add_enabled_ui(self.job.is_none(), |ui| self.form(ui, paste));
                if !self.status.is_empty() {
                    ui.separator();
                    ui.label(&self.status);
                }
            });
        self.open = visible;
        if !visible {
            self.choose(Profile::new(DeepSeek), false);
            self.job = None;
        }
    }
    fn form(&mut self, ui: &mut egui::Ui, paste: &mut paste::Paste<'_>) {
        let fields = egui::Id::new(("ai-settings", &self.current.id));
        ui.spacing_mut().text_edit_width = (ui.available_width() - 12.).max(100.);
        if !self.store.items.is_empty() {
            ui.strong("Мои подключения");
            let mut select = None;
            ui.horizontal_wrapped(|ui| {
                for p in &self.store.items {
                    if ui
                        .selectable_label(p.id == self.current.id, &p.name)
                        .clicked()
                    {
                        select = Some(p.clone())
                    }
                }
                if ui.button("+ Добавить").clicked() {
                    self.choose(Profile::new(DeepSeek), false)
                }
            });
            if let Some(p) = select {
                self.choose(p, true)
            }
            ui.separator();
        }
        if !self.selected {
            let mut provider = self.current.provider;
            egui::ComboBox::from_id_salt("ai_provider")
                .width(275.)
                .selected_text(provider.info().0)
                .show_ui(ui, |ui| {
                    for p in PROVIDERS {
                        ui.selectable_value(&mut provider, p, p.info().0);
                    }
                });
            if provider != self.current.provider {
                self.choose(Profile::new(provider), false)
            }
            ui.label("Название подключения");
            paste.field(ui, fields.with("name"), &mut self.current.name, false);
            if provider == Custom {
                ui.label("Базовый адрес API, включая /v1 без параметров");
                if paste.field(ui, fields.with("base"), &mut self.current.base, false) {
                    self.secret.clear();
                    self.models.clear();
                    self.status.clear();
                }
            } else {
                ui.small(&self.current.base);
            }
            if provider == Yandex {
                ui.label("Идентификатор каталога Яндекса");
                if paste.field(ui, fields.with("folder"), &mut self.current.folder, false) {
                    self.models.clear();
                }
            }
            if provider == Giga {
                egui::ComboBox::from_id_salt("giga_scope")
                    .selected_text(&self.current.scope)
                    .show_ui(ui, |ui| {
                        for s in SCOPES {
                            ui.selectable_value(&mut self.current.scope, s.to_owned(), s);
                        }
                    });
            }
            if !self.current.base.starts_with("http:") {
                ui.label(if provider == Giga {
                    "Ключ авторизации без префикса Basic"
                } else if provider.optional_key() {
                    "Ключ API при необходимости"
                } else {
                    "Ключ API"
                });
                if paste.field(ui, fields.with(("key", &self.current.base)), &mut self.secret, true)
                {
                    self.models.clear();
                    self.status.clear();
                }
                if self.secret == "dummy-test-key" { eprintln!("MASKED_KEY_OK"); }
                if profiles::NATIVE {
                    ui.checkbox(&mut self.keep, "Сохранить ключ в системном хранилище");
                }
                if !self.keep {
                    ui.small("Подключения с ключом действуют до выхода из приложения.");
                }
            }
        } else {
            ui.strong(self.current.provider.info().0);
            ui.label(&self.current.base);
            if self.current.provider == Yandex {
                ui.label(&self.current.folder);
            }
            if self.current.provider == Giga {
                ui.label(&self.current.scope);
            }
            ui.small(if self.current.saved_key {
                "Ключ в системном хранилище"
            } else if self.store.key(&self.current).unwrap_or_default().is_empty() {
                "Без ключа"
            } else {
                "До выхода из приложения"
            });
        }
        ui.label("Идентификатор модели");
        if self.selected {
            ui.label(&self.current.model);
        } else if paste.field(ui, fields.with("model"), &mut self.current.model, false) {
            self.status.clear();
        }
        if !self.selected && self.current.provider == Router {
            if ui.button("Бесплатные модели · openrouter/free").clicked() {
                self.current.model = "openrouter/free".into();
                self.status.clear();
            }
            ui.small("Нужен ключ OpenRouter. Сервис выбирает доступную бесплатную модель. Действуют лимиты.");
        }
        if !self.models.is_empty() && !self.selected {
            egui::ComboBox::from_id_salt("ai_models")
                .selected_text("Выбрать из списка")
                .show_ui(ui, |ui| {
                    for m in &self.models {
                        ui.selectable_value(&mut self.current.model, m.clone(), m);
                    }
                });
        }
        ui.separator();
        ui.small(
            "Проверка отправит только «Ответь одним словом OK.». Возможна оплата по тарифу API.",
        );
        ui.horizontal_wrapped(|ui| {
            if !self.selected && ui.button("Получить модели").clicked() {
                self.start(false)
            }
            if ui.button("Проверить ответ").clicked() {
                self.start(true)
            }
        });
        if self.job.is_some() {
            return;
        }
        if !self.selected {
            if ui.button("Сохранить подключение").clicked() {
                match self
                    .store
                    .save(self.current.clone(), self.secret.trim().into(), self.keep)
                {
                    Ok(p) => {
                        self.chat.select(&p.id);
                        self.choose(p, true);
                        self.status = "Подключение добавлено".into()
                    }
                    Err(e) => self.status = e.into(),
                }
            }
        } else if self.confirm {
            ui.label("Удалить подключение и сохранённый ключ?");
            ui.horizontal(|ui| {
                if ui.button("Да, удалить").clicked() {
                    match self.store.remove(&self.current) {
                        Ok(()) => self.choose(Profile::new(DeepSeek), false),
                        Err(e) => self.status = e.into(),
                    }
                }
                if ui.button("Отмена").clicked() {
                    self.confirm = false
                }
            });
        } else {
            ui.horizontal(|ui| {
                if ui.button("Копия без ключа").clicked() {
                    let mut p = self.current.clone();
                    p.id = Uuid::new_v4().to_string();
                    p.name.push_str(" · копия");
                    p.saved_key = false;
                    self.choose(p, false);
                }
                if ui.button("Удалить…").clicked() {
                    self.confirm = true
                }
            });
        }
    }
}
