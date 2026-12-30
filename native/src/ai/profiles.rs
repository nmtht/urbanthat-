use super::*;
use std::{collections::HashMap, fs, io::Write, path::PathBuf};

pub(super) const NATIVE: bool = cfg!(any(target_os = "windows", target_os = "macos"));
pub(super) fn dir() -> Result<PathBuf> {
    std::env::var_os(if cfg!(windows) {
        "LOCALAPPDATA"
    } else {
        "HOME"
    })
    .filter(|s| !s.is_empty())
    .map(|s| PathBuf::from(s).join(".urbanthat/ai"))
    .ok_or("Недоступен каталог пользователя")
}
#[cfg(any(target_os = "windows", target_os = "macos"))]
fn entry(p: &Profile) -> Result<keyring::Entry> {
    keyring::Entry::new(&format!("UrbanThat AI/{:?}/{}", p.provider, p.base), &p.id)
        .map_err(|_| "Недоступно системное хранилище ключей")
}
fn forget(p: &Profile) -> Result<()> {
    if !p.saved_key {
        return Ok(());
    }
    #[cfg(any(target_os = "windows", target_os = "macos"))]
    match entry(p)?.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(_) => Err("Не удалось удалить ключ из системного хранилища"),
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    Err("Удалите ключ в исходной системе")
}

#[derive(Default)]
pub(super) struct Store {
    pub items: Vec<Profile>,
    session: HashMap<String, String>,
}
impl Store {
    pub fn load(&mut self) -> Result<()> {
        let path = dir()?;
        if !path.exists() {
            return Ok(());
        }
        let mut bad = false;
        for file in fs::read_dir(path)
            .map_err(|_| "Не удалось прочитать профили")?
            .flatten()
        {
            let path = file.path();
            if path.extension().and_then(|x| x.to_str()) != Some("json") || path.is_symlink() {
                continue;
            }
            let profile = fs::File::open(&path)
                .ok()
                .and_then(|f| serde_json::from_reader::<_, Profile>(f.take(64 * 1024)).ok());
            match profile {
                Some(p)
                    if Uuid::parse_str(&p.id).is_ok()
                        && path.file_stem() == Some(p.id.as_ref())
                        && p.validate().is_ok() =>
                {
                    self.items.push(p)
                }
                _ => bad = true,
            }
        }
        self.items.sort_by_key(|p| p.name.to_lowercase());
        if bad {
            return Err("Некоторые профили повреждены и пропущены");
        }
        Ok(())
    }
    pub fn key(&self, p: &Profile) -> Result<String> {
        if p.saved_key {
            #[cfg(any(target_os = "windows", target_os = "macos"))]
            return entry(p)?
                .get_password()
                .map_err(|_| "Ключ недоступен. Введите его заново");
            #[cfg(not(any(target_os = "windows", target_os = "macos")))]
            return Err("Введите ключ заново");
        }
        Ok(self.session.get(&p.id).cloned().unwrap_or_default())
    }
    pub fn save(&mut self, mut p: Profile, key: String, keep: bool) -> Result<Profile> {
        p.validate()?;
        p.model_id()?;
        if p.name.trim().is_empty() {
            return Err("Введите название подключения");
        }
        if key.is_empty() && !p.provider.optional_key() {
            return Err("Введите ключ");
        }
        if !key.bytes().all(|b| b.is_ascii_graphic())
            || (!key.is_empty() && p.base.starts_with("http:"))
        {
            return Err("Проверьте ключ и протокол HTTPS");
        }
        if !keep && !key.is_empty() {
            p.saved_key = false;
            self.session.insert(p.id.clone(), key);
            self.items.push(p.clone());
            return Ok(p);
        }
        let path = dir()?;
        let err = "Не удалось сохранить профиль";
        fs::create_dir_all(&path).map_err(|_| err)?;
        let file = path.join(format!("{}.json", p.id));
        p.saved_key = !key.is_empty();
        let data = serde_json::to_vec_pretty(&p).map_err(|_| err)?;
        if data.len() > 64000 {
            return Err("Слишком длинные поля");
        }
        if p.saved_key {
            #[cfg(any(target_os = "windows", target_os = "macos"))]
            entry(&p)?.set_password(&key).map_err(|_| {
                "Не удалось сохранить ключ. Отключите запоминание для работы до выхода"
            })?;
            #[cfg(not(any(target_os = "windows", target_os = "macos")))]
            return Err("Доступно только до выхода");
        }
        let written = fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&file)
            .and_then(|mut f| {
                let result = f.write_all(&data).and_then(|_| f.sync_all());
                drop(f);
                if result.is_err() {
                    let _ = fs::remove_file(&file);
                }
                result
            });
        if written.is_err() {
            forget(&p)?;
            return Err(err);
        }
        self.items.push(p.clone());
        Ok(p)
    }
    pub fn remove(&mut self, p: &Profile) -> Result<()> {
        if !self.session.contains_key(&p.id) {
            forget(p)?;
            fs::remove_file(dir()?.join(format!("{}.json", p.id)))
                .map_err(|_| "Не удалось удалить файл профиля")?;
        }
        self.session.remove(&p.id);
        self.items.retain(|v| v.id != p.id);
        Ok(())
    }
}
