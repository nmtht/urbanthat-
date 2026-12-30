//! One-way import. Only the user's chosen destination vault can be written.
use super::*;
use serde_json::Value;
use std::io::Read;
use std::sync::Mutex;

#[derive(Clone, Copy, PartialEq, Default)]
enum Source {
    #[default]
    Local,
    Yandex,
    Google,
}

#[derive(Default)]
pub(super) struct Import {
    provider: Source,
    folder: String,
    token: String,
    job: Option<Mutex<std::sync::mpsc::Receiver<Result<Batch, String>>>>,
    batch: Batch,
    status: String,
}
type Batch = Vec<(String, String, bool)>;
const LIMIT: usize = 1048576;

fn title(name: &str, doc: bool) -> Option<String> {
    let (stem, ext) = name.rsplit_once('.').unwrap_or((name, ""));
    let base = if doc {
        name
    } else if matches!(ext.to_ascii_lowercase().as_str(), "md" | "txt") {
        stem
    } else {
        return None;
    };
    let base = base.trim();
    if base.is_empty()
        || base.starts_with('.')
        || base.ends_with('.')
        || base.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|'])
        || base.chars().any(char::is_control)
        || base.len() > 230
    {
        return None;
    }
    Some(format!("{base}.md"))
}
fn fetch(request: ureq::Request, limit: usize) -> Result<String, String> {
    let reply = request.call().map_err(|e| match e {
        ureq::Error::Status(401 | 403, _) => "Проверьте срок действия токена и права чтения",
        ureq::Error::Status(404, _) => "Папка или файл не найдены",
        _ => "Не удалось получить данные сервиса",
    })?;
    if reply.status() != 200 {
        return Err("Сервис не вернул содержимое файла".into());
    }
    read(reply.into_reader(), limit)
}
fn read(r: impl Read, limit: usize) -> Result<String, String> {
    let mut s = String::new();
    r.take(limit as u64 + 1)
        .read_to_string(&mut s)
        .map_err(|_| "Нужен текст UTF-8")?;
    if s.len() > limit || s.contains('\0') {
        return Err("Документ слишком большой или содержит двоичные данные".into());
    }
    Ok(s.trim_start_matches('\u{feff}').to_owned())
}
fn json(req: ureq::Request) -> Result<Value, String> {
    serde_json::from_str(&fetch(req, 4 * LIMIT)?).map_err(|_| "Неверный формат ответа".into())
}
fn file_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
}
fn collect(provider: Source, folder: String, token: String) -> Result<Batch, String> {
    let mut batch = vec![];
    let mut size = 0;
    let mut add = |name: String, body: String| -> Result<(), String> {
        size += body.len();
        if size > 16 * LIMIT || batch.len() >= 100 {
            return Err("Выберите подпапку до 100 заметок и 16 МиБ".into());
        }
        batch.push((name, body, false));
        Ok(())
    };
    if provider == Source::Local {
        let p = Path::new(folder.trim());
        if !p.is_absolute() {
            return Err("Введите полный путь к синхронизированной папке".into());
        }
        let root = p.canonicalize().map_err(|_| "Папка недоступна")?;
        for entry in fs::read_dir(&root).map_err(|_| "Нет доступа к папке")? {
            let entry = entry.map_err(|_| "Ошибка чтения папки")?;
            if !entry.file_type().is_ok_and(|f| f.is_file()) {
                continue;
            }
            let Some(name) = title(&entry.file_name().to_string_lossy(), false) else {
                continue;
            };
            let path = entry.path();
            if !path.canonicalize().is_ok_and(|p| p.starts_with(&root)) {
                continue;
            }
            add(
                name,
                read(
                    fs::File::open(path).map_err(|_| "Скачайте файлы на компьютер")?,
                    LIMIT,
                )?,
            )?;
        }
    } else {
        let token = token.trim();
        if token.is_empty() || !token.bytes().all(|c| c.is_ascii_graphic()) {
            return Err("Требуется временный OAuth-токен чтения".into());
        }
        let client = ureq::AgentBuilder::new()
            .redirects(0)
            .timeout(std::time::Duration::from_secs(30))
            .build();
        let folder = folder.trim();
        if provider == Source::Google {
            let id = folder
                .split("/folders/")
                .last()
                .unwrap_or("")
                .split(['?', '#', '/'])
                .next()
                .unwrap_or("");
            if !file_id(id) {
                return Err("Введите ID папки или ссылку Google Drive".into());
            }
            let get = |url: &str| {
                client
                    .get(url)
                    .set("Authorization", &format!("Bearer {token}"))
            };
            let base = "https://www.googleapis.com/drive/v3/files";
            let mut cursor = String::new();
            for page in 0..10 {
                let mut req = get(base)
                    .query("q", &format!("'{id}' in parents and trashed = false"))
                    .query("fields", "nextPageToken,files(id,name,mimeType)")
                    .query("pageSize", "100");
                if !cursor.is_empty() {
                    req = req.query("pageToken", &cursor)
                }
                let list = json(req)?;
                for f in list["files"].as_array().ok_or("Недоступен список файлов")?
                {
                    let doc = f["mimeType"] == "application/vnd.google-apps.document";
                    if !doc
                        && f["mimeType"]
                            .as_str()
                            .unwrap_or("")
                            .starts_with("application/vnd.google-apps.")
                    {
                        continue;
                    }
                    let Some(name) = title(f["name"].as_str().unwrap_or(""), doc) else {
                        continue;
                    };
                    let key = f["id"]
                        .as_str()
                        .filter(|s| file_id(s))
                        .ok_or("Некорректный ID")?;
                    let req = if doc {
                        get(&format!("{base}/{key}/export")).query("mimeType", "text/plain")
                    } else {
                        get(&format!("{base}/{key}")).query("alt", "media")
                    };
                    add(name, fetch(req, LIMIT)?)?;
                }
                cursor = list["nextPageToken"].as_str().unwrap_or("").into();
                if cursor.is_empty() {
                    break;
                }
                if page == 9 {
                    return Err("В папке более 1000 объектов".into());
                }
            }
        } else {
            if folder.is_empty() {
                return Err("Укажите путь к папке Диска".into());
            }
            let get = |suffix: &str| {
                client
                    .get(&format!(
                        "https://cloud-api.yandex.net/v1/disk/resources{suffix}"
                    ))
                    .set("Authorization", &format!("OAuth {token}"))
            };
            let list = json(get("").query("path", folder).query("limit", "1000"))?;
            let group = &list["_embedded"];
            let entries = group["items"].as_array().ok_or("Проверьте путь к папке")?;
            if group["total"].as_u64().unwrap_or(0) > entries.len() as u64 {
                return Err("Выберите меньшую папку".into());
            }
            for f in entries {
                if f["type"] != "file" {
                    continue;
                }
                let Some(name) = title(f["name"].as_str().unwrap_or(""), false) else {
                    continue;
                };
                let link =
                    json(get("/download").query("path", f["path"].as_str().ok_or("Нет пути")?))?;
                let href = link["href"].as_str().ok_or("Нет ссылки на файл")?;
                let url = url::Url::parse(href).map_err(|_| "Ошибка ссылки")?;
                if url.scheme() != "https"
                    || !url.host_str().is_some_and(|s| {
                        s.ends_with(".yandex.ru")
                            || s.ends_with(".yandex.net")
                            || s.ends_with(".yandex.com")
                    })
                {
                    return Err("Неизвестный адрес загрузки".into());
                }
                // Never send the OAuth token to the download host.
                add(name, fetch(client.get(href), LIMIT)?)?;
            }
        }
    }
    batch.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(batch)
}
impl Vault {
    pub(super) fn import_ui(&mut self, ui: &mut egui::Ui, paste: &mut crate::ai::Paste<'_>) {
        let Some(root) = self.root.clone() else {
            return;
        };
        let dirty = self.dirty();
        let panel = &mut self.import;
        ui.collapsing("Импорт заметок · Яндекс Диск / Google Drive",|ui|{
            if let Some(rx)=&mut panel.job{
                match rx.get_mut().unwrap().try_recv(){
                    Ok(Ok(batch))=>{panel.batch=batch;panel.status=format!("Найдено заметок · {}",panel.batch.len());}
                    Ok(Err(e))=>panel.status=e,
                    Err(std::sync::mpsc::TryRecvError::Empty)=>{ui.spinner();ui.ctx().request_repaint_after(std::time::Duration::from_millis(150));return}
                    Err(_)=>panel.status="Импорт прерван".into(),
                }
                panel.job=None;
            }
            ui.small("Копирование в активную базу без перезаписи. Только верхний уровень папки. До 100 файлов MD или TXT, по 1 МиБ.");
            let old=panel.provider;
            ui.horizontal_wrapped(|ui|{
                for(p,label)in [(Source::Local,"Папка на компьютере"),(Source::Yandex,"Яндекс Диск"),(Source::Google,"Google Drive")]{
                    ui.selectable_value(&mut panel.provider,p,label);
                }
            });
            if old!=panel.provider{*panel=Import{provider:panel.provider,..Default::default()};}
            let hint=match panel.provider{Source::Local=>"Полный путь к папке, включая синхронизированную",Source::Google=>"ID или ссылка на папку · Google Docs импортируются как текст",Source::Yandex=>"Путь на Диске, например /Проекты/Заметки"};
            ui.small(hint);
            if paste.field(ui,egui::Id::new(("source-folder",panel.provider as u8)),&mut panel.folder,false){panel.batch.clear();panel.status.clear();}
            if panel.provider!=Source::Local{
                ui.small("Временный OAuth-токен чтения · только для этого получения");
                paste.field(ui,egui::Id::new(("cloud",panel.provider as u8)),&mut panel.token,true);
            }
            if ui.button("Получить заметки для просмотра").clicked(){
                let (tx,rx)=std::sync::mpsc::channel();
                let args=(panel.provider,panel.folder.clone(),std::mem::take(&mut panel.token));
                panel.batch.clear();panel.job=Some(Mutex::new(rx));
                std::thread::spawn(move||{let _=tx.send(collect(args.0,args.1,args.2));});
            }
            ui.label(&panel.status);
            if panel.batch.is_empty(){return}
            ui.horizontal(|ui|{
                if ui.button("Выбрать все").clicked(){for item in &mut panel.batch{item.2=true;}}
                if ui.button("Очистить список").clicked(){panel.batch.clear();}
            });
            egui::ScrollArea::vertical().id_salt("imports").max_height(122.).show(ui,|ui|{
                for (name,body,on)in &mut panel.batch{
                    ui.checkbox(on,name.as_str()).on_hover_text(body.chars().take(400).collect::<String>());
                }
            });
            if ui.add_enabled(!dirty,egui::Button::new("Импортировать выбранные")).clicked(){
                let mut count=0;let mut skipped=0;
                let mut total=self.notes.values().map(String::len).sum::<usize>();
                for (name,body,on)in &mut panel.batch{
                    if !*on{continue}
                    let path=root.join(&*name);
                    if total+body.len()>32*LIMIT||self.notes.len()>=5000||self.notes.contains_key(name){skipped+=1;continue}
                    let Ok(mut file)=fs::File::create_new(&path) else{skipped+=1;continue};
                    if file.write_all(body.as_bytes()).and_then(|_|file.sync_all()).is_err(){drop(file);let _=fs::remove_file(path);skipped+=1;continue}
                    self.notes.insert(name.clone(),body.clone());total+=body.len();count+=1;*on=false;
                }
                panel.status=format!("Добавлено {count} · пропущено {skipped} (совпадение имени, лимит или ошибка записи)");
                if count>0{self.revision=crate::project::new_id();if self.active.is_empty(){if let Some((k,v))=self.notes.first_key_value(){self.active=k.clone();self.body=v.clone();}}}
            }
        });
    }
}
#[test]
fn import_names() {
    assert_eq!(title("Заметка.TXT", false).unwrap(), "Заметка.md");
    assert_eq!(title("План", true).unwrap(), "План.md");
    for n in ["../secret.md", ".hidden.md", "a.pdf", "a/b.md", "C:evil.md"] {
        assert!(title(n, false).is_none());
    }
}

#[test]
fn local_folder_is_read_only() {
    let root = std::env::temp_dir().join(format!("ut-import-{}", crate::project::new_id()));
    fs::create_dir(&root).unwrap();
    fs::write(root.join("Заметка.txt"), "Привет").unwrap();
    fs::write(root.join("Карта.md"), "## Центр").unwrap();
    fs::write(root.join(".secret.md"), "test").unwrap();
    fs::write(root.join("skip.docx"), "test").unwrap();
    let batch = collect(Source::Local, root.display().to_string(), String::new()).unwrap();
    assert_eq!(batch.len(), 2);
    assert!(batch
        .iter()
        .any(|(n, b, checked)| n == "Заметка.md" && b == "Привет" && !*checked));
    assert!(!root.join("Заметка.md").exists());
    fs::remove_dir_all(root).unwrap();
}
