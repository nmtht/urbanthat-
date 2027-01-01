//! Real Google Drive REST v3 read-only provider with Desktop OAuth PKCE.
//! No connector credentials, no third-party auth proxy, no token logging.
use super::*;
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use ring::rand::{SecureRandom, SystemRandom};
use std::{
    io::{Read, Write},
    net::TcpListener,
    sync::atomic::{AtomicBool, AtomicUsize, Ordering},
    time::{Duration, Instant},
};
use url::Url;

const AUTH: &str = "https://accounts.google.com/o/oauth2/v2/auth";
const TOKEN: &str = "https://oauth2.googleapis.com/token";
const API: &str = "https://www.googleapis.com/drive/v3/files";
const SCOPE: &str = "https://www.googleapis.com/auth/drive.readonly";
const FOLDER: &str = "application/vnd.google-apps.folder";
const DOC: &str = "application/vnd.google-apps.document";
const DOCX: &str = "application/vnd.openxmlformats-officedocument.wordprocessingml.document";
const FIELDS:&str="id,name,mimeType,modifiedTime,version,md5Checksum,size,trashed,capabilities(canDownload),webViewLink";
const MAX_META: usize = 2 * 1024 * 1024;
const MAX_PAGES: usize = 100;
const MAX_DEPTH: usize = 20;

/// Deliberately does not implement Debug or Serialize. Only client_id enters
/// the project binding. A Desktop client secret remains in session memory.
#[derive(Clone)]
pub(crate) struct DesktopClient {
    id: String,
    secret: Option<String>,
}
impl DesktopClient {
    pub(crate) fn parse_json(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() > 64 * 1024 {
            return Err("OAuth Desktop JSON больше 64 КиБ".into());
        }
        let v: serde_json::Value =
            serde_json::from_slice(bytes).map_err(|_| "Неверный OAuth Desktop JSON")?;
        let c = v
            .get("installed")
            .and_then(|v| v.as_object())
            .ok_or("Нужен JSON типа Desktop application (installed), не Web client")?;
        let id = c
            .get("client_id")
            .and_then(|v| v.as_str())
            .ok_or("Отсутствует Desktop client_id")?;
        if !id.ends_with(".apps.googleusercontent.com")
            || id.len() > 512
            || !id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'))
        {
            return Err("Неверный Google Desktop client_id".into());
        }
        // Never trust endpoint URLs from a user-supplied configuration to
        // receive tokens. Reject misleading non-Google configured endpoints.
        if c.get("auth_uri")
            .and_then(|v| v.as_str())
            .is_some_and(|uri| uri != AUTH && uri != "https://accounts.google.com/o/oauth2/auth")
            || c.get("token_uri")
                .and_then(|v| v.as_str())
                .is_some_and(|uri| {
                    uri != TOKEN && uri != "https://accounts.google.com/o/oauth2/token"
                })
        {
            return Err("OAuth JSON содержит неподдерживаемые endpoints".into());
        }
        let secret = c
            .get("client_secret")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty());
        if secret.is_some_and(|s| {
            s.len() > 512 || s.chars().any(|c| c.is_control() || c.is_whitespace())
        }) {
            return Err("Неверный Desktop client_secret".into());
        }
        Ok(Self {
            id: id.into(),
            secret: secret.map(str::to_owned),
        })
    }
    pub(crate) fn client_id(&self) -> &str {
        &self.id
    }
}
#[derive(Clone)]
pub(crate) struct Session {
    client: DesktopClient,
    access: String,
    refresh: Option<String>,
    expiry: Instant,
}
#[derive(Deserialize)]
struct TokenResponse {
    access_token: String,
    refresh_token: Option<String>,
    expires_in: u64,
    token_type: String,
    scope: Option<String>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum HttpFailure {
    Status(u16),
    Network,
    TooLarge,
}
impl HttpFailure {
    fn message(self) -> String {
        match self {
            Self::Status(401) => "Google: авторизация истекла. Войдите снова.".into(),
            Self::Status(403) => "Google: нет разрешения или скачивание запрещено.".into(),
            Self::Status(404) => "Google: файл недоступен или удалён.".into(),
            Self::Status(429) => "Google: достигнут лимит запросов. Повторите позже.".into(),
            Self::Status(n) => format!("Google: HTTP {n}"),
            Self::Network => "Google: недоступно соединение; снимок проекта сохранён.".into(),
            Self::TooLarge => "Документ превышает установленный предел содержания.".into(),
        }
    }
}
trait Http {
    fn get(&self, url: &Url, token: &str, limit: usize) -> Result<Vec<u8>, HttpFailure>;
    fn post_form(
        &self,
        url: &Url,
        form: &[(&str, &str)],
        limit: usize,
    ) -> Result<Vec<u8>, HttpFailure>;
}
struct RealHttp(ureq::Agent);
impl RealHttp {
    fn new() -> Self {
        Self(
            ureq::AgentBuilder::new()
                .redirects(0)
                .timeout_connect(Duration::from_secs(10))
                .timeout_read(Duration::from_secs(20))
                .timeout_write(Duration::from_secs(15))
                .build(),
        )
    }
    fn bounded(
        response: Result<ureq::Response, ureq::Error>,
        limit: usize,
    ) -> Result<Vec<u8>, HttpFailure> {
        let response = response.map_err(|e| match e {
            ureq::Error::Status(n, _) => HttpFailure::Status(n),
            _ => HttpFailure::Network,
        })?;
        if !(200..300).contains(&response.status()) {
            return Err(HttpFailure::Status(response.status()));
        }
        if response
            .header("Content-Length")
            .and_then(|x| x.parse::<usize>().ok())
            .is_some_and(|n| n > limit)
        {
            return Err(HttpFailure::TooLarge);
        }
        let mut body = vec![];
        response
            .into_reader()
            .take(limit as u64 + 1)
            .read_to_end(&mut body)
            .map_err(|_| HttpFailure::Network)?;
        if body.len() > limit {
            return Err(HttpFailure::TooLarge);
        }
        Ok(body)
    }
}
impl Http for RealHttp {
    fn get(&self, url: &Url, token: &str, limit: usize) -> Result<Vec<u8>, HttpFailure> {
        if url.scheme() != "https"
            || url.host_str() != Some("www.googleapis.com")
            || !url.path().starts_with("/drive/v3/files")
        {
            return Err(HttpFailure::Network);
        }
        Self::bounded(
            self.0
                .get(url.as_str())
                .set("Authorization", &format!("Bearer {token}"))
                .call(),
            limit,
        )
    }
    fn post_form(
        &self,
        url: &Url,
        form: &[(&str, &str)],
        limit: usize,
    ) -> Result<Vec<u8>, HttpFailure> {
        if url.as_str() != TOKEN {
            return Err(HttpFailure::Network);
        }
        Self::bounded(self.0.post(url.as_str()).send_form(form), limit)
    }
}
fn request_token(http: &impl Http, form: &[(&str, &str)]) -> Result<TokenResponse, String> {
    let url = Url::parse(TOKEN).unwrap();
    let bytes = http
        .post_form(&url, form, 64 * 1024)
        .map_err(HttpFailure::message)?;
    let t: TokenResponse =
        serde_json::from_slice(&bytes).map_err(|_| "Google вернул неверный OAuth ответ")?;
    let token_valid = |v: &str| {
        !v.is_empty() && v.len() <= 8192 && !v.chars().any(|c| c.is_control() || c.is_whitespace())
    };
    if !t.token_type.eq_ignore_ascii_case("Bearer")
        || t.expires_in == 0
        || !token_valid(&t.access_token)
        || t.refresh_token.as_ref().is_some_and(|s| !token_valid(s))
    {
        return Err("Google вернул неподдерживаемый токен".into());
    }
    if t.scope.as_ref().is_some_and(|s| {
        let scopes = s.split_whitespace().collect::<Vec<_>>();
        scopes.len() != 1 || scopes[0] != SCOPE
    }) {
        return Err("Google не вернул запрошенный единственный scope Drive read-only".into());
    }
    Ok(t)
}
impl Session {
    fn install(&mut self, t: TokenResponse) {
        self.access = t.access_token;
        if t.refresh_token.is_some() {
            self.refresh = t.refresh_token;
        }
        self.expiry = Instant::now() + Duration::from_secs(t.expires_in.min(24 * 3600));
    }
    fn refresh_now(&mut self, http: &impl Http) -> Result<(), String> {
        let refresh = self
            .refresh
            .as_deref()
            .ok_or("Сессия Google истекла; авторизуйтесь снова")?;
        let mut form = vec![
            ("client_id", self.client.id.as_str()),
            ("refresh_token", refresh),
            ("grant_type", "refresh_token"),
        ];
        if let Some(secret) = &self.client.secret {
            form.push(("client_secret", secret));
        }
        let t = request_token(http, &form)?;
        self.install(t);
        Ok(())
    }
    fn ensure(&mut self, http: &impl Http) -> Result<(), String> {
        if self.access.is_empty() || Instant::now() + Duration::from_secs(30) >= self.expiry {
            self.refresh_now(http)?
        }
        Ok(())
    }
    fn get(&mut self, http: &impl Http, url: &Url, limit: usize) -> Result<Vec<u8>, HttpFailure> {
        self.ensure(http).map_err(|_| HttpFailure::Status(401))?;
        match http.get(url, &self.access, limit) {
            Err(HttpFailure::Status(401)) => {
                self.refresh_now(http)
                    .map_err(|_| HttpFailure::Status(401))?;
                http.get(url, &self.access, limit)
            }
            v => v,
        }
    }
}
fn random_token() -> Result<String, String> {
    let mut bytes = [0u8; 32];
    SystemRandom::new()
        .fill(&mut bytes)
        .map_err(|_| "Не удалось получить криптографическую случайность")?;
    Ok(URL_SAFE_NO_PAD.encode(bytes))
}
fn challenge(verifier: &str) -> String {
    URL_SAFE_NO_PAD
        .encode(ring::digest::digest(&ring::digest::SHA256, verifier.as_bytes()).as_ref())
}
fn auth_url(client: &DesktopClient, redirect: &str, state: &str, verifier: &str) -> Url {
    let mut url = Url::parse(AUTH).unwrap();
    url.query_pairs_mut()
        .append_pair("client_id", &client.id)
        .append_pair("redirect_uri", redirect)
        .append_pair("response_type", "code")
        .append_pair("scope", SCOPE)
        .append_pair("state", state)
        .append_pair("code_challenge", &challenge(verifier))
        .append_pair("code_challenge_method", "S256")
        .append_pair("access_type", "offline")
        .append_pair("prompt", "consent");
    url
}
fn browser(url: &Url) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    let mut cmd = {
        let mut c = std::process::Command::new("rundll32.exe");
        c.arg("url.dll,FileProtocolHandler");
        c
    };
    #[cfg(target_os = "macos")]
    let mut cmd = std::process::Command::new("open");
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    let mut cmd = std::process::Command::new("xdg-open");
    cmd.arg(url.as_str())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map(|_| ())
        .map_err(|_| "Не удалось открыть системный браузер".into())
}
enum Callback {
    Ignore,
    Denied,
    Code(String),
}
fn parse_callback(request: &str, state: &str) -> Callback {
    let Some(line) = request.lines().next() else {
        return Callback::Ignore;
    };
    let mut parts = line.split_whitespace();
    if parts.next() != Some("GET") {
        return Callback::Ignore;
    }
    let Some(target) = parts.next() else {
        return Callback::Ignore;
    };
    if !target.starts_with("/?") {
        return Callback::Ignore;
    }
    let Ok(u) = Url::parse(&format!("http://127.0.0.1{target}")) else {
        return Callback::Ignore;
    };
    if u.path() != "/" {
        return Callback::Ignore;
    }
    let q = u.query_pairs().collect::<Vec<_>>();
    let states = q.iter().filter(|(k, _)| k == "state").collect::<Vec<_>>();
    if states.len() != 1 || states[0].1.as_ref() != state {
        return Callback::Ignore;
    }
    if q.iter().any(|(k, _)| k == "error") {
        return Callback::Denied;
    }
    let codes = q.iter().filter(|(k, _)| k == "code").collect::<Vec<_>>();
    if codes.len() != 1
        || codes[0].1.is_empty()
        || codes[0].1.len() > 4096
        || codes[0].1.chars().any(char::is_control)
    {
        return Callback::Ignore;
    }
    Callback::Code(codes[0].1.to_string())
}
fn exchange(
    client: DesktopClient,
    code: &str,
    verifier: &str,
    redirect: &str,
    http: &impl Http,
) -> Result<Session, String> {
    let mut form = vec![
        ("code", code),
        ("client_id", client.id.as_str()),
        ("code_verifier", verifier),
        ("redirect_uri", redirect),
        ("grant_type", "authorization_code"),
    ];
    if let Some(secret) = &client.secret {
        form.push(("client_secret", secret));
    }
    let t = request_token(http, &form)?;
    let mut s = Session {
        client,
        access: String::new(),
        refresh: None,
        expiry: Instant::now(),
    };
    s.install(t);
    Ok(s)
}
pub(crate) fn authorize(
    client: DesktopClient,
    cancel: &AtomicBool,
    progress: &AtomicUsize,
) -> Result<Session, String> {
    let listener = TcpListener::bind(("127.0.0.1", 0))
        .map_err(|_| "Не удалось открыть локальный OAuth callback")?;
    listener
        .set_nonblocking(true)
        .map_err(|_| "Не удалось настроить OAuth callback")?;
    let redirect = format!(
        "http://127.0.0.1:{}",
        listener
            .local_addr()
            .map_err(|_| "OAuth callback недоступен")?
            .port()
    );
    let state = random_token()?;
    let verifier = random_token()?;
    if cancel.load(Ordering::Relaxed) {
        return Err("Авторизация отменена".into());
    }
    browser(&auth_url(&client, &redirect, &state, &verifier))?;
    progress.store(1, Ordering::Relaxed);
    let until = Instant::now() + Duration::from_secs(180);
    while Instant::now() < until {
        if cancel.load(Ordering::Relaxed) {
            return Err("Авторизация отменена".into());
        }
        match listener.accept() {
            Ok((mut stream, peer)) => {
                if !peer.ip().is_loopback() {
                    continue;
                }
                let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
                let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));
                let mut bytes = Vec::with_capacity(8192);
                let mut buf = [0u8; 1024];
                while bytes.len() < 8192 {
                    match stream.read(&mut buf) {
                        Ok(0) | Err(_) => break,
                        Ok(n) => {
                            bytes.extend_from_slice(&buf[..n]);
                            if bytes.windows(4).any(|w| w == b"\r\n\r\n") {
                                break;
                            }
                        }
                    }
                }
                let callback = std::str::from_utf8(&bytes)
                    .ok()
                    .map(|s| parse_callback(s, &state))
                    .unwrap_or(Callback::Ignore);
                let response = match callback {
                    Callback::Ignore => "Invalid callback. Return to UrbanThat.",
                    Callback::Denied => "Authorization declined. Return to UrbanThat.",
                    Callback::Code(_) => "Authorization response received. Return to UrbanThat.",
                };
                let status = if matches!(callback, Callback::Ignore) {
                    "400 Bad Request"
                } else {
                    "200 OK"
                };
                let _=write!(stream,"HTTP/1.1 {status}\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\n\r\n{response}",response.len());
                match callback {
                    Callback::Ignore => continue,
                    Callback::Denied => return Err("Авторизация Google отклонена".into()),
                    Callback::Code(code) => {
                        if cancel.load(Ordering::Relaxed) {
                            return Err("Авторизация отменена".into());
                        }
                        progress.store(2, Ordering::Relaxed);
                        return exchange(client, &code, &verifier, &redirect, &RealHttp::new());
                    }
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(100))
            }
            Err(_) => return Err("Локальный OAuth callback прерван".into()),
        }
    }
    Err("Истекло время ожидания согласия Google. Начните снова.".into())
}
#[cfg(any(target_os = "windows", target_os = "macos"))]
fn credential(client_id: &str, binding_id: &str) -> Result<keyring::Entry, String> {
    if uuid::Uuid::parse_str(binding_id).is_err() {
        return Err("Неверный код привязки".into());
    }
    keyring::Entry::new(
        &format!("UrbanThat Wiki Google Drive/{client_id}"),
        binding_id,
    )
    .map_err(|_| "Недоступно системное хранилище учётных данных".into())
}
pub(crate) fn load_saved(
    client: &DesktopClient,
    binding_id: &str,
) -> Result<Option<Session>, String> {
    #[cfg(any(target_os = "windows", target_os = "macos"))]
    {
        match credential(client.client_id(), binding_id)?.get_password() {
            Ok(refresh) => Ok(Some(Session {
                client: client.clone(),
                access: String::new(),
                refresh: Some(refresh),
                expiry: Instant::now(),
            })),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(_) => Err("Не удалось прочитать системную учётную запись Google".into()),
        }
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        let _ = (client, binding_id);
        Ok(None)
    }
}
pub(crate) fn save_session(session: &Session, binding_id: &str) -> Result<(), String> {
    #[cfg(any(target_os = "windows", target_os = "macos"))]
    {
        let refresh = session
            .refresh
            .as_deref()
            .ok_or("Google не выдал refresh token; сессия останется текущей")?;
        credential(session.client.client_id(), binding_id)?
            .set_password(refresh)
            .map_err(|_| "Не удалось сохранить токен в системном хранилище".into())
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        let _ = (session, binding_id);
        Err("В этой сборке Linux OAuth хранится только в памяти текущей сессии; постоянные токены не записываются".into())
    }
}
pub(crate) fn forget_saved(client_id: &str, binding_id: &str) -> Result<(), String> {
    #[cfg(any(target_os = "windows", target_os = "macos"))]
    {
        match credential(client_id, binding_id)?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(_) => Err("Не удалось удалить системный токен".into()),
        }
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        let _ = (client_id, binding_id);
        Ok(())
    }
}
pub(crate) fn parse_drive_id(value: &str) -> Result<String, String> {
    let v = value.trim();
    if drive_id(v) {
        return Ok(v.to_owned());
    }
    let u = Url::parse(v).map_err(|_| "Укажите Google Drive ID или HTTPS-ссылку Google")?;
    if u.scheme() != "https"
        || !u.username().is_empty()
        || u.password().is_some()
        || !matches!(u.host_str(), Some("drive.google.com" | "docs.google.com"))
    {
        return Err("Разрешены только ссылки drive.google.com/docs.google.com".into());
    }
    let segments = u
        .path_segments()
        .map(|s| s.collect::<Vec<_>>())
        .unwrap_or_default();
    for (i, s) in segments.iter().enumerate() {
        if matches!(*s, "folders" | "d") {
            if let Some(id) = segments.get(i + 1).filter(|id| drive_id(id)) {
                return Ok((*id).into());
            }
        }
    }
    if let Some((_, id)) = u.query_pairs().find(|(k, v)| k == "id" && drive_id(v)) {
        return Ok(id.into_owned());
    }
    Err("Google ID не найден в ссылке".into())
}
#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Meta {
    id: String,
    name: String,
    mime_type: String,
    modified_time: Option<String>,
    version: Option<String>,
    md5_checksum: Option<String>,
    size: Option<String>,
    trashed: Option<bool>,
    capabilities: Option<Capabilities>,
    web_view_link: Option<String>,
}
#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Capabilities {
    can_download: Option<bool>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Listing {
    #[serde(default)]
    files: Vec<Meta>,
    next_page_token: Option<String>,
    incomplete_search: Option<bool>,
}
fn meta_url(id: &str) -> Url {
    let mut u = Url::parse(&format!("{API}/{id}")).unwrap();
    u.query_pairs_mut()
        .append_pair("fields", FIELDS)
        .append_pair("supportsAllDrives", "true");
    u
}
fn list_url(parent: &str, page: Option<&str>) -> Url {
    let mut u = Url::parse(API).unwrap();
    {
        let mut q = u.query_pairs_mut();
        q.append_pair("q", &format!("'{parent}' in parents and trashed = false"))
            .append_pair(
                "fields",
                &format!("nextPageToken,incompleteSearch,files({FIELDS})"),
            )
            .append_pair("pageSize", "100")
            .append_pair("supportsAllDrives", "true")
            .append_pair("includeItemsFromAllDrives", "true");
        if let Some(token) = page {
            q.append_pair("pageToken", token);
        }
    }
    u
}
fn data_url(meta: &Meta) -> Url {
    let mut u = if meta.mime_type == DOC {
        Url::parse(&format!("{API}/{}/export", meta.id)).unwrap()
    } else {
        Url::parse(&format!("{API}/{}", meta.id)).unwrap()
    };
    if meta.mime_type == DOC {
        u.query_pairs_mut().append_pair("mimeType", "text/plain");
    } else {
        u.query_pairs_mut()
            .append_pair("alt", "media")
            .append_pair("supportsAllDrives", "true");
    }
    u
}
fn allowed(meta: &Meta) -> bool {
    matches!(
        meta.mime_type.as_str(),
        DOC | DOCX | "text/plain" | "text/markdown" | "text/x-markdown"
    ) || (meta.mime_type == "application/octet-stream"
        && meta
            .name
            .rsplit('.')
            .next()
            .is_some_and(|x| matches!(x.to_ascii_lowercase().as_str(), "txt" | "md" | "markdown")))
}
fn unavailable(
    result: &mut Scan,
    key: Option<String>,
    locator: String,
    reason: impl Into<String>,
    complete: bool,
) {
    if result.unavailable.len() < MAX_FILES * 2 {
        result.unavailable.push(Unavailable {
            key,
            locator,
            reason: reason.into(),
        });
    } else {
        result.complete = false
    }
    if !complete {
        result.complete = false;
    }
}
fn trim_text(s: &str, max: usize) -> String {
    let mut n = s.len().min(max);
    while !s.is_char_boundary(n) {
        n -= 1
    }
    s[..n].replace('\0', "�")
}
fn safe_meta(meta: &Meta) -> bool {
    drive_id(&meta.id) && safe_text(&meta.name, 512) && safe_text(&meta.mime_type, 256)
}
fn fetch_data(
    meta: &Meta,
    key: String,
    locator: String,
    session: &mut Session,
    http: &impl Http,
) -> Result<ExternalFile, String> {
    if meta.trashed == Some(true) {
        return Err("Документ в корзине".into());
    }
    if meta.capabilities.as_ref().and_then(|c| c.can_download) != Some(true) {
        return Err("Google не подтвердил разрешение на скачивание".into());
    }
    if !allowed(meta) {
        return Err(
            "Тип файла не поддерживается: только Markdown, текст, DOCX и Google Docs.".into(),
        );
    }
    let limit = if meta.mime_type == DOCX {
        2 * 1024 * 1024
    } else {
        MAX_FILE_BYTES
    };
    if meta.mime_type != DOC
        && meta
            .size
            .as_ref()
            .and_then(|x| x.parse::<usize>().ok())
            .is_some_and(|n| n > limit)
    {
        return Err("Файл превышает предел содержания".into());
    }
    let bytes = session
        .get(http, &data_url(meta), limit)
        .map_err(HttpFailure::message)?;
    let verified = session
        .get(http, &meta_url(&meta.id), MAX_META)
        .map_err(HttpFailure::message)?;
    let verified: Meta =
        serde_json::from_slice(&verified).map_err(|_| "Некорректный ответ версии Google")?;
    if verified.id != meta.id
        || verified.version != meta.version
        || verified.modified_time != meta.modified_time
        || verified.md5_checksum != meta.md5_checksum
        || verified.name != meta.name
        || verified.mime_type != meta.mime_type
        || verified.trashed == Some(true)
        || verified.capabilities.as_ref().and_then(|c| c.can_download) != Some(true)
    {
        return Err(
            "Документ изменился во время чтения или стал недоступен. Повторите синхронизацию."
                .into(),
        );
    }
    let body = if meta.mime_type == DOCX {
        super::local::decode_docx(&bytes)?
    } else {
        String::from_utf8(bytes).map_err(|_| "Документ не является UTF-8 текстом")?
    };
    let body = body.strip_prefix('\u{feff}').unwrap_or(&body).to_owned();
    if body.len() > MAX_FILE_BYTES || body.contains('\0') {
        return Err("Текст превышает предел или содержит двоичные данные".into());
    }
    let hash = content_hash(&body);
    let modified = meta
        .modified_time
        .clone()
        .filter(|s| safe_text(s, 128))
        .unwrap_or_else(|| "Не указано Google".into());
    let revision = meta
        .version
        .clone()
        .or_else(|| meta.md5_checksum.clone())
        .filter(|s| safe_text(s, 512))
        .unwrap_or_else(|| hash.clone());
    // Build a known Google viewer URL using the verified file ID; never
    // automatically open webViewLink/other external URLs or fetch them.
    let url = Some(if meta.mime_type == DOC {
        format!("https://docs.google.com/document/d/{}/edit", meta.id)
    } else {
        format!("https://drive.google.com/file/d/{}/view", meta.id)
    });
    let _ = &meta.web_view_link;
    Ok(ExternalFile {
        key,
        name: meta.name.clone(),
        locator,
        revision,
        modified,
        hash,
        body,
        url,
        mime: meta.mime_type.clone(),
    })
}
pub(crate) fn scan(
    binding: &Binding,
    session: &mut Session,
    cancel: &AtomicBool,
    progress: &AtomicUsize,
) -> Result<Scan, String> {
    scan_with(binding, session, cancel, progress, &RealHttp::new())
}
fn scan_with(
    binding: &Binding,
    session: &mut Session,
    cancel: &AtomicBool,
    progress: &AtomicUsize,
    http: &impl Http,
) -> Result<Scan, String> {
    binding.validate()?;
    let Provider::GoogleDrive { client_id, roots } = &binding.provider else {
        return Err("Привязка не Google Drive".into());
    };
    if *client_id != session.client.id {
        return Err("OAuth Desktop client не совпадает с привязкой".into());
    }
    session.ensure(http)?;
    let mut result = Scan {
        complete: true,
        ..Default::default()
    };
    let mut queued: std::collections::VecDeque<(Meta, String, usize)> = Default::default();
    let mut visited = BTreeSet::new();
    let mut pages = 0usize;
    let mut count = 0usize;
    let mut bytes = 0usize;
    for id in roots {
        if cancel.load(Ordering::Relaxed) {
            return Err("Синхронизация отменена".into());
        }
        match session
            .get(http, &meta_url(id), MAX_META)
            .and_then(|x| serde_json::from_slice::<Meta>(&x).map_err(|_| HttpFailure::Network))
        {
            Ok(meta) if meta.id == *id && safe_meta(&meta) => {
                let label = meta.name.clone();
                queued.push_back((meta, label, 0))
            }
            _ => unavailable(
                &mut result,
                Some(format!("drive:{id}")),
                format!("Google Drive · {id}"),
                "Выбранный файл/папка недоступны; удаление не подтверждено",
                false,
            ),
        }
    }
    while let Some((meta, locator, depth)) = queued.pop_front() {
        if cancel.load(Ordering::Relaxed) {
            return Err("Синхронизация отменена".into());
        }
        if !safe_meta(&meta) {
            result.complete = false;
            continue;
        }
        if !visited.insert(meta.id.clone()) {
            continue;
        }
        count += 1;
        progress.store(count, Ordering::Relaxed);
        let key = format!("drive:{}", meta.id);
        if count > MAX_FILES * 3
            || depth > MAX_DEPTH
            || result.files.len() >= MAX_FILES
            || bytes >= MAX_SCAN_BYTES
        {
            unavailable(
                &mut result,
                Some(key),
                locator,
                "Достигнут предел обхода. Выберите меньший набор.",
                false,
            );
            break;
        }
        if meta.mime_type == FOLDER {
            if meta.trashed == Some(true) {
                unavailable(&mut result, Some(key), locator, "Папка в корзине", false);
                continue;
            }
            let mut page = None;
            let mut page_tokens = BTreeSet::new();
            loop {
                if cancel.load(Ordering::Relaxed) {
                    return Err("Синхронизация отменена".into());
                }
                pages += 1;
                if pages > MAX_PAGES {
                    unavailable(
                        &mut result,
                        Some(key.clone()),
                        locator.clone(),
                        "Достигнут предел страниц Drive",
                        false,
                    );
                    break;
                }
                let res = session
                    .get(http, &list_url(&meta.id, page.as_deref()), MAX_META)
                    .and_then(|x| {
                        serde_json::from_slice::<Listing>(&x).map_err(|_| HttpFailure::Network)
                    });
                let listing = match res {
                    Ok(l) => l,
                    Err(e) => {
                        unavailable(
                            &mut result,
                            Some(key.clone()),
                            locator.clone(),
                            e.message(),
                            false,
                        );
                        break;
                    }
                };
                if listing.incomplete_search == Some(true) {
                    result.complete = false;
                }
                for child in listing.files {
                    if child.trashed == Some(true) {
                        continue;
                    }
                    if queued.len() >= MAX_FILES * 3 {
                        result.complete = false;
                        break;
                    }
                    if !safe_meta(&child) {
                        result.complete = false;
                        continue;
                    }
                    let child_path = trim_text(&format!("{locator}/{}", child.name), 4096);
                    queued.push_back((child, child_path, depth + 1));
                }
                match listing.next_page_token {
                    Some(t)
                        if !t.is_empty() && t.len() <= 4096 && page_tokens.insert(t.clone()) =>
                    {
                        page = Some(t)
                    }
                    Some(_) => {
                        result.complete = false;
                        break;
                    }
                    None => break,
                }
            }
            continue;
        }
        match fetch_data(&meta, key.clone(), locator.clone(), session, http) {
            Ok(file) if bytes + file.body.len() <= MAX_SCAN_BYTES => {
                bytes += file.body.len();
                result.files.push(file);
            }
            Ok(_) => {
                unavailable(
                    &mut result,
                    Some(key),
                    locator,
                    "Достигнут общий предел снимка Wiki",
                    false,
                );
                break;
            }
            Err(e) => unavailable(&mut result, Some(key), locator, e, true),
        }
    }
    if cancel.load(Ordering::Relaxed) {
        return Err("Синхронизация отменена".into());
    }
    result.files.sort_by(|a, b| a.key.cmp(&b.key));
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{collections::VecDeque, sync::Mutex};
    fn client() -> DesktopClient {
        DesktopClient::parse_json(br#"{"installed":{"client_id":"example.apps.googleusercontent.com","client_secret":"test-not-real","auth_uri":"https://accounts.google.com/o/oauth2/auth","token_uri":"https://oauth2.googleapis.com/token"}}"#).unwrap()
    }
    #[test]
    fn pkce_and_loopback_state_contract() {
        assert_eq!(
            challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
        let url = auth_url(&client(), "http://127.0.0.1:12345", "abc", "verifier");
        let q = url.query_pairs().collect::<BTreeMap<_, _>>();
        assert_eq!(q.get("scope").unwrap(), SCOPE);
        assert_eq!(q.get("code_challenge_method").unwrap(), "S256");
        assert!(!url.as_str().contains("test-not-real"));
        assert!(matches!(
            parse_callback("GET /?state=bad&code=wrong HTTP/1.1\r\n", "abc"),
            Callback::Ignore
        ));
        assert!(matches!(
            parse_callback("GET /?state=abc&state=bad&code=wrong HTTP/1.1\r\n", "abc"),
            Callback::Ignore
        ));
        assert!(matches!(
            parse_callback("GET /?state=abc&error=access_denied HTTP/1.1\r\n", "abc"),
            Callback::Denied
        ));
        assert!(
            matches!(parse_callback("GET /?state=abc&code=good HTTP/1.1\r\n","abc"),Callback::Code(code) if code=="good")
        );
        assert!(DesktopClient::parse_json(
            br#"{"web":{"client_id":"example.apps.googleusercontent.com"}}"#
        )
        .is_err());
        assert!(DesktopClient::parse_json(br#"{"installed":{"client_id":"example.apps.googleusercontent.com","token_uri":"https://evil.example/token"}}"#).is_err());
        assert!(parse_drive_id("https://evil.example/file/d/abc/view").is_err());
        assert_eq!(
            parse_drive_id("https://drive.google.com/drive/folders/ABC-123").unwrap(),
            "ABC-123"
        );
    }
    struct Mock {
        get: Mutex<VecDeque<(String, Result<Vec<u8>, HttpFailure>)>>,
        post: Mutex<VecDeque<Vec<u8>>>,
    }
    impl Http for Mock {
        fn get(&self, u: &Url, token: &str, _: usize) -> Result<Vec<u8>, HttpFailure> {
            assert_eq!(u.host_str(), Some("www.googleapis.com"));
            assert_eq!(token, "fake-access");
            let (expect, result) = self
                .get
                .lock()
                .unwrap()
                .pop_front()
                .expect("Unexpected HTTP GET");
            assert!(u.as_str().contains(&expect), "request {}", u.path());
            result
        }
        fn post_form(
            &self,
            u: &Url,
            form: &[(&str, &str)],
            _: usize,
        ) -> Result<Vec<u8>, HttpFailure> {
            assert_eq!(u.as_str(), TOKEN);
            assert!(form.iter().any(|(k, v)| *k == "grant_type"
                && (*v == "refresh_token" || *v == "authorization_code")));
            self.post
                .lock()
                .unwrap()
                .pop_front()
                .ok_or(HttpFailure::Network)
        }
    }
    fn meta(id: &str, name: &str, mime: &str) -> serde_json::Value {
        serde_json::json!({"id":id,"name":name,"mimeType":mime,"modifiedTime":"2026-12-01T00:00:00Z","version":"42","capabilities":{"canDownload":true}})
    }
    fn response(v: serde_json::Value) -> Result<Vec<u8>, HttpFailure> {
        Ok(serde_json::to_vec(&v).unwrap())
    }
    fn active() -> Session {
        Session {
            client: client(),
            access: "fake-access".into(),
            refresh: Some("fake-refresh".into()),
            expiry: Instant::now() + Duration::from_secs(3600),
        }
    }
    #[test]
    fn mock_real_rest_contract_paginates_only_selected_folders_exports_and_preserves_identity() {
        let folder = meta("root", "Selected folder", FOLDER);
        let file = meta("md1", "a.md", "text/markdown");
        let doc = meta("doc1", "Council", DOC);
        let shortcut = meta(
            "shortcut1",
            "Outside shortcut",
            "application/vnd.google-apps.shortcut",
        );
        let mut queue = VecDeque::new();
        queue.push_back(("/root?".into(), response(folder)));
        queue.push_back((
            "q=%27root%27+in+parents+and+trashed+%3D+false".into(),
            response(serde_json::json!({"files":[file.clone()],"nextPageToken":"next"})),
        ));
        queue.push_back((
            "pageToken=next".into(),
            response(serde_json::json!({"files":[doc.clone(),shortcut]})),
        ));
        queue.push_back(("/md1?alt=media".into(), Ok(b"# Note".to_vec())));
        queue.push_back(("/md1?fields=".into(), response(file)));
        queue.push_back((
            "/doc1/export?mimeType=text%2Fplain".into(),
            Ok(b"External document".to_vec()),
        ));
        queue.push_back(("/doc1?fields=".into(), response(doc)));
        let http = Mock {
            get: Mutex::new(queue),
            post: Mutex::new(VecDeque::new()),
        };
        let binding = Binding {
            id: uuid::Uuid::new_v4().to_string(),
            label: "Selected Drive".into(),
            provider: Provider::GoogleDrive {
                client_id: client().id,
                roots: vec!["root".into()],
            },
        };
        let scan = scan_with(
            &binding,
            &mut active(),
            &AtomicBool::new(false),
            &AtomicUsize::new(0),
            &http,
        )
        .unwrap();
        assert!(scan.complete);
        assert_eq!(scan.files.len(), 2);
        assert_eq!(scan.unavailable.len(), 1);
        assert_eq!(scan.files[0].key, "drive:doc1");
        assert_eq!(scan.files[0].revision, "42");
        assert_eq!(scan.files[0].body, "External document");
        assert_eq!(scan.files[1].hash, content_hash("# Note"));
        assert!(http.get.lock().unwrap().is_empty());
    }
    #[test]
    fn mock_refresh_and_failed_folder_are_not_deletions() {
        let token = serde_json::json!({"access_token":"fake-access","expires_in":3600,"token_type":"Bearer","scope":SCOPE});
        let http = Mock {
            get: Mutex::new(VecDeque::from([(
                "/folder?".into(),
                Err(HttpFailure::Status(403)),
            )])),
            post: Mutex::new(VecDeque::from([serde_json::to_vec(&token).unwrap()])),
        };
        let mut session = active();
        session.expiry = Instant::now();
        let b = Binding {
            id: uuid::Uuid::new_v4().to_string(),
            label: "Selected".into(),
            provider: Provider::GoogleDrive {
                client_id: client().id,
                roots: vec!["folder".into()],
            },
        };
        let s = scan_with(
            &b,
            &mut session,
            &AtomicBool::new(false),
            &AtomicUsize::new(0),
            &http,
        )
        .unwrap();
        assert!(!s.complete);
        assert!(s.files.is_empty());
        assert_eq!(s.unavailable.len(), 1);
        assert_eq!(session.refresh.as_deref(), Some("fake-refresh"));
    }
}
