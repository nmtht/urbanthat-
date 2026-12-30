//! Bounded diagnostics. Only the opt-in local journal may receive screened visible text.
use super::{Profile, Value};
use bevy_egui::egui;
use std::{
    collections::VecDeque,
    sync::Mutex,
    time::{Instant, SystemTime, UNIX_EPOCH},
};
struct Journal {
    disk: bool,
    failed: bool,
    enabled: bool,
    generation: u64,
    sequence: u64,
    rows: VecDeque<String>,
}
static LOG: Mutex<Journal> = Mutex::new(Journal {
    disk: false,
    failed: false,
    enabled: true,
    generation: 0,
    sequence: 0,
    rows: VecDeque::new(),
});

pub(super) struct Trace {
    generation: Option<u64>,
    start: Instant,
    action: &'static str,
    provider: &'static str,
    status: Option<u16>,
    finish: &'static str,
    tokens: [Option<u64>; 3],
    limit: Option<u64>,
    calls: u8,
}
impl Trace {
    pub fn new(action: &'static str) -> Self {
        let generation = LOG
            .lock()
            .ok()
            .and_then(|j| j.enabled.then_some(j.generation));
        Self {
            generation,
            start: Instant::now(),
            action,
            provider: "UrbanThat",
            status: None,
            finish: "—",
            tokens: [None; 3],
            limit: None,
            calls: 0,
        }
    }
    pub fn profile(&mut self, p: &Profile) {
        self.provider = if p.provider == super::DeepSeek
            && p.model.starts_with("deepseek-v4")
            && p.model.contains("flash")
        {
            "DeepSeek Flash"
        } else {
            p.provider.info().0
        };
    }
    pub fn request(&mut self, v: &Value) {
        self.limit = v["max_tokens"]
            .as_u64()
            .or_else(|| v["max_output_tokens"].as_u64());
    }
    pub fn response(&mut self, r: &std::result::Result<ureq::Response, ureq::Error>) {
        self.calls = self.calls.saturating_add(1);
        self.status = match r {
            Ok(r) => Some(r.status()),
            Err(ureq::Error::Status(n, _)) => Some(*n),
            _ => None,
        };
    }
    pub fn metadata(&mut self, v: &Value) {
        let u = &v["usage"];
        self.tokens = [
            u["prompt_tokens"]
                .as_u64()
                .or_else(|| u["input_tokens"].as_u64()),
            u["completion_tokens"]
                .as_u64()
                .or_else(|| u["output_tokens"].as_u64()),
            u["completion_tokens_details"]["reasoning_tokens"]
                .as_u64()
                .or_else(|| u["output_tokens_details"]["reasoning_tokens"].as_u64()),
        ];
        let reason = v["choices"][0]["finish_reason"]
            .as_str()
            .or_else(|| v["stop_reason"].as_str())
            .or_else(|| v["status"].as_str());
        self.finish = [
            "stop",
            "length",
            "content_filter",
            "tool_calls",
            "insufficient_system_resource",
            "end_turn",
            "max_tokens",
            "completed",
            "incomplete",
            "refusal",
            "failed",
        ]
        .into_iter()
        .find(|r| Some(*r) == reason)
        .unwrap_or("—");
    }
    fn line(&self, outcome: &'static str) -> String {
        let num = |n: Option<u64>| n.map_or_else(|| "—".to_string(), |x| x.to_string());
        let http = self.status.map_or_else(
            || {
                if self.calls == 0 {
                    "локально"
                } else {
                    "нет ответа"
                }
                .to_owned()
            },
            |s| format!("HTTP {s}"),
        );
        let [a, b, c] = self.tokens;
        let mut line = format!(
            "{} · {} · {} · {} мс · {}",
            self.action,
            self.provider,
            http,
            self.start.elapsed().as_millis(),
            outcome
        );
        if self.finish != "—" {
            line.push_str(&format!(" · {}", self.finish));
        }
        if self.limit.is_some() || self.tokens.iter().any(Option::is_some) {
            line.push_str(&format!(
                " · вход {} · выход {} · из них рассуждения {} · лимит {}",
                num(a),
                num(b),
                num(c),
                num(self.limit)
            ));
        }
        line
    }
    pub fn done(self, outcome: &'static str) {
        self.finish_visible(outcome, None);
    }
    pub fn finish_visible(self, outcome: &'static str, pair: Option<(&str, &str, &str)>) {
        let Ok(mut j) = LOG.lock() else { return };
        if !j.enabled || self.generation != Some(j.generation) {
            return;
        }
        let secs = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        j.sequence += 1;
        let row = format!(
            "#{} · {:02}:{:02}:{:02} UTC · {}",
            j.sequence,
            secs / 3600 % 24,
            secs / 60 % 60,
            secs % 60,
            self.line(outcome)
        );
        if j.disk {
            let mut record = serde_json::json!({"utc_unix":secs,"event":row,"version":env!("CARGO_PKG_VERSION")});
            if let Some((question, answer, key)) = pair {
                let filtered = safe(question, key);
                record["request"] = filtered.into();
                record["response"] = if filtered == question {safe(answer, key)} else {filtered}.into();
            }
            if append(&record).is_err() {
                j.failed = true;
                j.disk = false;
                j.generation += 1;
            }
        }
        if j.rows.len() == 100 {
            j.rows.pop_back();
        }
        j.rows.push_front(row);
    }
}
pub(super) fn ui(ui: &mut egui::Ui) {
    ui.collapsing("Журнал запросов ИИ и OSM",|ui|{
        let Ok(mut j)=LOG.lock()else{return};
        ui.small("В памяти — 100 последних событий без содержимого диалогов. Прочерк означает, что показатель не получен.");
        if let Ok(path)=path(){
            ui.label(egui::RichText::new(path.to_string_lossy()).monospace().small());
            ui.horizontal_wrapped(|ui|{
                if ui.button("Открыть папку").clicked(){
                    j.failed=open_folder().is_err();
                }
                if ui.button("Копировать путь").clicked(){ui.ctx().copy_text(path.to_string_lossy().to_string());}
            });
            ui.small("Файл содержит вопросы и ответы в открытом виде. Фильтр скрывает подозрительные сообщения, но может пропустить личные сведения. Включайте только для диагностики на этом устройстве.");
            let enabled=j.enabled;
            if ui.add_enabled(enabled,egui::Checkbox::new(&mut j.disk,"Писать диалог в файл до выхода")).changed(){j.generation+=1;j.failed=false;}
            if j.failed{ui.colored_label(ui.visuals().error_fg_color,"Не удалось открыть папку или записать журнал. Проверьте права доступа.");}
        }else{ui.label("Каталог журнала недоступен");}
        ui.horizontal_wrapped(|ui|{
            if ui.checkbox(&mut j.enabled,"Диагностика").changed(){j.generation+=1;j.disk=false;}
            if ui.button("Очистить экран").clicked(){j.rows.clear();j.generation+=1;}
            if !j.rows.is_empty()&&ui.button("Копировать без текстов").clicked(){
                ui.ctx().copy_text(format!("UrbanThat {}\n{}",env!("CARGO_PKG_VERSION"),j.rows.iter().cloned().collect::<Vec<_>>().join("\n")));
            }
        });
        if j.rows.is_empty(){ui.small("Записей пока нет");}
        egui::ScrollArea::vertical().id_salt("request_log").max_height(190.).show(ui,|ui|{
            for row in &j.rows{
                ui.label(row);
                ui.separator();
            }
        });
    });
}

#[test]
fn log_whitelists_fields() {
    let mut t = Trace::new("Чат");
    t.request(&serde_json::json!({"max_tokens":2048,"messages":["secret"]}));
    t.metadata(&serde_json::json!({"choices":[{"finish_reason":"secret","message":{"content":"secret"}}],"usage":{"completion_tokens":12,"completion_tokens_details":{"reasoning_tokens":11}}}));
    let line = t.line("OK");
    assert!(!line.contains("secret"));
    assert!(line.contains("выход 12") && line.contains("рассуждения 11") && line.contains("2048"));
}

// Fail closed for an entire message, including any continuation lines.
fn safe<'a>(s: &'a str, key: &str) -> &'a str {
    const HIDDEN: &str = "[сообщение скрыто фильтром]";
    if (!key.is_empty() && s.contains(key)) || s.len() > 65536 {
        return HIDDEN;
    }
    let lower = s.to_lowercase();
    if [
        "authorization",
        "bearer",
        "api_key",
        "api-key",
        "apikey",
        "api key",
        "парол",
        "password",
        "secret",
        "токен",
        "token",
        "cookie",
        "private key",
        "ключ доступа",
        "key=",
        "ключ:",
        "key:",
        "cookie:",
        "client_secret",
        "access_key",
        "секретный ключ",
        "auth=",
        "ssh-",
        "ya29-",
        "y0_",
        "y0-",
        "xoxb-",
        "пароль",
        "секрет",
        "ключ api",
        "api ключ",
        "sk-",
        "ghp_",
        "github_pat_",
        "ya29.",
        "oauth",
        "sessionid",
        "@",
        "http:",
        "https:",
        "/users/",
        "/home/",
        "c:\\",
        "паспорт",
        "снилс",
        "телефон",
        "адрес проживания",
    ]
    .iter()
    .any(|m| lower.contains(m))
    {
        return HIDDEN;
    }
    let mut digits = 0;
    for c in lower.chars() {
        if c.is_ascii_digit() {
            digits += 1;
            if digits >= 7 {
                return HIDDEN;
            }
        } else if !matches!(c, ' ' | '-' | '(' | ')' | '.' | '+' | ',' | '/') {
            digits = 0
        }
    }
    if lower
        .split(|c: char| {
            !(c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '/' | '+' | '=' | '.'))
        })
        .any(|w| {
            w.len() >= 20
                || w.len() >= 12
                    && w.chars().any(|c| c.is_ascii_digit())
                    && w.chars().any(|c| c.is_ascii_alphabetic())
        })
    {
        return HIDDEN;
    }
    s
}
fn path() -> std::io::Result<std::path::PathBuf> {
    Ok(super::profiles::dir()
        .map_err(std::io::Error::other)?
        .join("logs")
        .join("requests.jsonl"))
}
fn folder() -> std::io::Result<std::path::PathBuf> {
    let dir = path()?.parent().unwrap().to_path_buf();
    let mut builder = std::fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.recursive(true).create(&dir)?;
    if dir.is_symlink() {
        return Err(std::io::Error::other("link"));
    }
    Ok(dir)
}
fn open_folder() -> std::io::Result<()> {
    let dir = folder()?;
    let app = if cfg!(target_os = "macos") {
        "/usr/bin/open"
    } else if cfg!(windows) {
        "explorer.exe"
    } else {
        "xdg-open"
    };
    std::process::Command::new(app).arg(dir).spawn()?;
    Ok(())
}
fn append(v: &serde_json::Value) -> std::io::Result<()> {
    use std::{fs, io::Write};
    let dir = folder()?;
    let file = path()?;
    if file.is_symlink() {
        return Err(std::io::Error::other("link"));
    }
    if file.metadata().is_ok_and(|m| m.len() >= 2 * 1024 * 1024) {
        let old = dir.join("requests.previous.jsonl");
        if old.exists() {
            fs::remove_file(&old)?;
        }
        fs::rename(&file, old)?;
    }
    let mut opts = fs::OpenOptions::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut stream = opts.create(true).append(true).open(file)?;
    writeln!(stream, "{v}")
}
#[test]
fn filter_private_messages() {
    for s in [
        "Bearer abc",
        "key=example-private-token",
        "a@b.ru",
        "Пароль тест",
        "hello Key123",
        "sk-service",
        "+7 (900) 123-45-67",
        "53.129167, 47.208056",
        "https://example.com/",
        "aaabc123456789xyz",
    ] {
        assert_ne!(safe(s, "Key123"), s);
    }
    let q = "Добавь границу Николаевки из OSM";
    assert_eq!(safe(q, ""), q);
}

