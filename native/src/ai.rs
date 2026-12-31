//! 14A. Explicit text requests only. No project, notes or tools enter the transport.
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{io::Read, time::Duration};
use uuid::Uuid;
mod profiles;
mod settings;
mod chat;
mod tool_agent;
mod geography;
mod diagnostics;
mod paste;
pub(crate) use paste::Paste;
pub use settings::Panel;

type Result<T> = std::result::Result<T, &'static str>;

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
enum Provider {
    Yandex,
    Giga,
    OpenAI,
    Claude,
    Gemini,
    DeepSeek,
    Grok,
    Mistral,
    Router,
    Ollama,
    Studio,
    Custom,
}
use Provider::*;

const PROVIDERS: [Provider; 12] = [
    Yandex, Giga, OpenAI, Claude, Gemini, DeepSeek, Grok, Mistral, Router, Ollama, Studio, Custom,
];

impl Provider {
    fn info(self) -> (&'static str, &'static str) {
        match self {
            Yandex => (
                "Яндекс · Алиса AI / YandexGPT",
                "https://ai.api.cloud.yandex.net/v1",
            ),
            Giga => ("Сбер · GigaChat", "https://api.giga.chat/v1"),
            OpenAI => ("OpenAI · GPT", "https://api.openai.com/v1"),
            Claude => ("Anthropic · Claude", "https://api.anthropic.com/v1"),
            Gemini => (
                "Google · Gemini",
                "https://generativelanguage.googleapis.com/v1beta/openai",
            ),
            DeepSeek => ("DeepSeek", "https://api.deepseek.com/v1"),
            Grok => ("xAI · Grok", "https://api.x.ai/v1"),
            Mistral => ("Mistral", "https://api.mistral.ai/v1"),
            Router => ("OpenRouter", "https://openrouter.ai/api/v1"),
            Ollama => ("Ollama", "http://127.0.0.1:11434/v1"),
            Studio => ("LM Studio", "http://127.0.0.1:1234/v1"),
            Custom => ("Свой сервер · формат OpenAI", ""),
        }
    }
    fn optional_key(self) -> bool {
        matches!(self, Ollama | Studio | Custom)
    }
}
const SCOPES: [&str; 3] = ["GIGACHAT_API_PERS", "GIGACHAT_API_B2B", "GIGACHAT_API_CORP"];
#[derive(Clone, Serialize, Deserialize)]
pub struct Profile {
    id: String,
    name: String,
    provider: Provider,
    model: String,
    base: String,
    folder: String,
    scope: String,
    saved_key: bool,
}
impl Profile {
    fn new(provider: Provider) -> Self {
        Self {
            id: Uuid::new_v4().to_string(),
            provider,
            name: provider.info().0.into(),
            base: provider.info().1.into(),
            folder: String::new(),
            model: String::new(),
            scope: SCOPES[0].into(),
            saved_key: false,
        }
    }
    fn validate(&self) -> Result<()> {
        let u = url::Url::parse(&self.base).map_err(|_| "Проверьте адрес сервера")?;
        let local = matches!(u.host_str(), Some("127.0.0.1" | "[::1]" | "localhost"));
        if (!matches!(self.provider, Custom) && self.base != self.provider.info().1)
            || !u.has_host()
            || !(self.base.starts_with("https://") || self.base.starts_with("http://"))
            || !u.username().is_empty()
            || u.password().is_some()
            || u.query().is_some()
            || u.fragment().is_some()
            || !(u.scheme() == "https"
                || (u.scheme() == "http" && local && self.provider.optional_key()))
            || self
                .base
                .chars()
                .any(|c| c.is_control() || c.is_whitespace() || c == '\\')
        {
            return Err("Нужен HTTPS без логина, пароля и параметров. HTTP разрешён только на этом компьютере");
        }
        if self.provider == Yandex
            && (self.folder.is_empty()
                || !self
                    .folder
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || c == b'-'))
        {
            return Err("Проверьте идентификатор каталога Яндекса");
        }
        if self.provider == Giga && !SCOPES.contains(&self.scope.as_str()) {
            return Err("Проверьте область доступа GigaChat");
        }
        Ok(())
    }
    fn model_id(&self) -> Result<String> {
        let id = self.model.trim();
        if id.is_empty() {
            return Err("Укажите модель");
        }
        if self.provider == Yandex {
            let prefix = format!("gpt://{}/", self.folder);
            if !id.starts_with("gpt://") {
                return Ok(format!("{prefix}{id}"));
            }
            if !id.starts_with(&prefix) {
                return Err("Модель из другого каталога Яндекса");
            }
        }
        Ok(id.into())
    }
    fn payload(&self, text: &str) -> Result<(&'static str, Value)> {
        self.conversation(&[], text)
    }
    fn conversation(&self, turns: &[(String, String)], text: &str) -> Result<(&'static str, Value)> {
        let model = self.model_id()?;
        let mut messages = Vec::new();
        for (question, answer) in turns {
            messages.push(json!({"role":"user","content":question}));
            messages.push(json!({"role":"assistant","content":answer}));
        }
        messages.push(json!({"role":"user","content":text}));
        let limit = if turns.is_empty() && text == settings::PROBE { 512 } else { 2048 };
        Ok(match self.provider {
            OpenAI | Grok => (
                "responses",
                json!({"model":model,"input":messages,"store":false,"max_output_tokens":limit}),
            ),
            Claude => (
                "messages",
                json!({"model":model,"max_tokens":limit,"messages":messages}),
            ),
            DeepSeek if model.starts_with("deepseek-v4") && model.contains("flash") => (
                "chat/completions",
                json!({"model":model,"messages":messages,"max_tokens":limit,"thinking":{"type":"disabled"}}),
            ),
            _ => (
                "chat/completions",
                json!({"model":model,"messages":messages,"max_tokens":limit}),
            ),
        })
    }
}
fn status_message(code: u16) -> &'static str {
    match code {
        400 => "HTTP 400 · Проверьте параметры запроса и выбранную модель",
        401 => "HTTP 401 · Неверный или недействительный ключ API",
        402 => "HTTP 402 · Недостаточно средств или требуется оплата. Проверьте баланс API у провайдера",
        403 => "HTTP 403 · Провайдер запретил доступ. Проверьте права ключа и доступность модели",
        404 => "HTTP 404 · Проверьте адрес API и название модели",
        408 => "HTTP 408 · Время ожидания истекло",
        422 => "HTTP 422 · Модель не принимает параметры запроса",
        429 => "HTTP 429 · Превышен лимит запросов. Проверьте квоту или повторите позже",
        500 => "HTTP 500 · Внутренняя ошибка сервера провайдера",
        502 => "HTTP 502 · Ошибка шлюза провайдера",
        503 => "HTTP 503 · Сервер перегружен или временно недоступен. Повторите позже",
        504 => "HTTP 504 · Шлюз не дождался ответа модели",
        _ => "Сервис недоступен",
    }
}

fn http(r: std::result::Result<ureq::Response, ureq::Error>) -> Result<Value> {
    let reply = r.map_err(|e| match e {
        ureq::Error::Status(code, _) => status_message(code),
        ureq::Error::Transport(_) => "Проверьте сеть, сертификаты и доступность сервера",
    })?;
    if !(200..300).contains(&reply.status()) {
        return Err("Перенаправления запрещены");
    }
    serde_json::from_reader(reply.into_reader().take(4 * 1024 * 1024))
        .map_err(|_| "Ответ не является JSON или превышает 4 МБ")
}
fn extract(p: Provider, v: &Value) -> Result<String> {
    let text = match p {
        OpenAI | Grok => v["output"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|x| x["type"] == "message")
            .flat_map(|x| x["content"].as_array().into_iter().flatten())
            .filter(|x| x["type"] == "output_text")
            .filter_map(|x| x["text"].as_str())
            .collect::<String>(),
        Claude => v["content"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|x| x["type"] == "text")
            .filter_map(|x| x["text"].as_str())
            .collect(),
        _ => v["choices"][0]["message"]["content"]
            .as_str()
            .unwrap_or("")
            .to_string(),
    };
    if text.trim().is_empty() {
        let choice=&v["choices"][0];
        let msg=&choice["message"];
        Err(match choice["finish_reason"].as_str(){
            Some("length")=>"Лимит ответа исчерпан до итогового текста. В него могут входить и рассуждения. Увеличьте лимит или выберите другую модель.",
            Some("content_filter")=>"Ответ заблокирован фильтром провайдера.",
            Some("tool_calls")=>"Модель запросила внешний инструмент. Для работы с картой откройте «Действия».",
            Some("insufficient_system_resource")=>"Провайдер прервал генерацию из-за нагрузки. Повторите позже.",
            _ if msg["reasoning_content"].as_str().is_some_and(|s|!s.trim().is_empty())=>"Модель завершила рассуждение без итогового ответа. Попробуйте сократить вопрос или сменить режим.",
            _ if !msg["refusal"].is_null()=>"Провайдер отклонил запрос.",
            _=>"Нет итогового текста. Проверьте модель и формат API в подключениях.",
        })
    } else {
        Ok(text)
    }
}
enum Response {
    Models(Vec<String>),
    Text(String),
}
fn request(p: &Profile, key: &str, prompt: Option<&str>) -> Result<Response> {
    let payload=prompt.map(|s| p.payload(s)).transpose()?;
    exchange(p,key,payload,None)
}
fn exchange(p: &Profile, key: &str, payload: Option<(&str, Value)>,question:Option<&str>) -> Result<Response> {
    let mut trace=diagnostics::Trace::new(if question.is_some(){"Чат"}else if payload.is_some(){"Проверка"}else{"Список моделей"});
    trace.profile(p);
    if let Some((_,body))=&payload{trace.request(body);}
    let result=perform(p,key,payload,&mut trace);
    let status=match &result{Ok(_)=>"Готово",Err(e)=>*e};
    let answer=match &result{Ok(Response::Text(s))=>s.as_str(),_=>status};
    trace.finish_visible(status,question.map(|q|(q,answer,key)));
    result
}
fn perform(p:&Profile,key:&str,payload:Option<(&str,Value)>,trace:&mut diagnostics::Trace)->Result<Response>{
    let message=payload.is_some();
    let value=perform_raw(p,key,payload,trace)?;
    if message{return Ok(Response::Text(extract(p.provider,&value)?))}
    let mut list:Vec<_>=value["data"].as_array().into_iter().flatten().filter_map(|v|v["id"].as_str()).filter(|s|!s.is_empty()&&s.len()<512).map(String::from).collect();
    list.sort();list.dedup();
    if list.is_empty(){return Err("Нет списка моделей. Введите название вручную")}
    Ok(Response::Models(list))
}
fn perform_raw(p:&Profile,key:&str,payload:Option<(&str,Value)>,trace:&mut diagnostics::Trace)->Result<Value>{
    p.validate()?;
    if key.is_empty() && !p.provider.optional_key() {
        return Err("Укажите ключ доступа");
    }
    if !key.bytes().all(|b| b.is_ascii_graphic()) {
        return Err("Проверьте формат ключа");
    }
    if !key.is_empty() && p.base.starts_with("http:") {
        return Err("Для передачи ключа требуется HTTPS");
    }
    let client = ureq::AgentBuilder::new()
        .redirects(0)
        .timeout(Duration::from_secs(60))
        .build();
    let token = if p.provider == Giga {
        let auth = client
                .post("https://ngw.devices.sberbank.ru:9443/api/v2/oauth")
                .set("RqUID", &Uuid::new_v4().to_string())
                .set("Authorization", &format!("Basic {key}"))
                .set("Accept", "application/json")
                .send_form(&[("scope", p.scope.as_str())]);
        trace.response(&auth);
        let result=http(auth)?;
        result["access_token"]
            .as_str()
            .filter(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_graphic()))
            .ok_or("Не получен токен GigaChat")?
            .to_owned()
    } else {
        key.to_owned()
    };
    let root = p.base.trim_end_matches('/');
    let mut req = match &payload {
        Some((path, _)) => client.post(&format!("{root}/{path}")),
        None => client.get(&format!("{root}/models")),
    };
    if p.provider == Claude {
        req = req
            .set("anthropic-version", "2023-06-01")
            .set("x-api-key", &token)
    } else if !token.is_empty() {
        req = req.set("Authorization", &format!("Bearer {token}"))
    }
    if p.provider == Yandex {
        req = req.set("OpenAI-Project", &p.folder)
    }
    match payload {
        Some((_,body))=>{
            let res=req.set("Content-Type","application/json").send_string(&body.to_string());
            trace.response(&res);
            let value=http(res)?;
            trace.metadata(&value);
            Ok(value)
        }
        None=>{
            let res=req.call();
            trace.response(&res);
            http(res)
        }
    }
}
#[cfg(test)]
mod tests;
