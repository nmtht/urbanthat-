use super::*;
use std::fs;

pub(super) const LIMIT: usize = 256 * 1024 * 1024;

pub(super) fn load(path: &Path) -> Result<(ProjectData, Vec<u8>), String> {
    use std::io::Read;
    if atlas_path(path){return Err(ATLAS_OPEN_HINT.into())}
    if path.is_dir(){return Err("Выбрана папка. Укажите файл проекта .urbanthat.".into())}
    let mut bytes = Vec::new();
    fs::File::open(path)
        .and_then(|f| f.take(LIMIT as u64 + 1).read_to_end(&mut bytes))
        .map_err(|e| e.to_string())?;
    if bytes.len() > LIMIT {
        return Err("Проект больше 256 МиБ".into());
    }
    let data = ProjectData::decode(&bytes)?;
    let canonical = serde_json::to_vec(&data).map_err(|e| e.to_string())?;
    Ok((data, canonical))
}

pub(super) fn save(path: &Path, bytes: &[u8], replace: bool) -> Result<(), String> {
    if bytes.len() > LIMIT {
        return Err("Проект больше 256 МиБ".into());
    }
    ProjectData::decode(bytes)?;
    if replace && path.exists() {
        let mut backup = path.as_os_str().to_owned();
        backup.push(".bak");
        atomic_save(Path::new(&backup), &fs::read(path).map_err(|e| e.to_string())?)?;
    }
    write_file(path, bytes, replace)
}

fn folder() -> PathBuf {
    default_path().with_file_name("Recovery")
}

pub(super) fn recoveries() -> Vec<PathBuf> {
    let mut files = list(&folder());
    if recovery_path().is_file() {
        files.push(recovery_path());
    }
    files
}

fn list(dir: &Path) -> Vec<PathBuf> {
    let mut files: Vec<_> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|p| p.extension().is_some_and(|x| x == "urbanthat"))
        .collect();
    files.sort_by_cached_key(|p| {
        std::cmp::Reverse((p.metadata().and_then(|m| m.modified()).ok(), p.clone()))
    });
    files
}

pub(super) fn recover(id: u64, name: &str, bytes: &[u8]) -> Result<(), String> {
    rotate(&folder(), id, name, bytes)
}

fn rotate(dir: &Path, id: u64, name: &str, bytes: &[u8]) -> Result<(), String> {
    let stem = Path::new(name)
        .file_stem()
        .and_then(|x| x.to_str())
        .unwrap_or("Без названия");
    let prefix = format!("{id}-");
    let path = dir.join(format!("{prefix}{}-{}.urbanthat", new_id(), stem));
    save(&path, bytes, false)?;
    for old in list(dir)
        .into_iter()
        .filter(|p| p.file_name().unwrap().to_string_lossy().starts_with(&prefix))
        .skip(5)
    {
        let _ = fs::remove_file(old);
    }
    Ok(())
}

#[test]
fn disk_roundtrip_and_backup() {
    let path = std::env::temp_dir().join(format!("urbanthat-{}.urbanthat", new_id()));
    let mut data = ProjectData::capture(
        &StreetEditor::default(),
        &Planning::default(),
        &Environment::default(),
        &ImportState::default(),
    );
    let original = serde_json::to_vec(&data).unwrap();
    save(&path, &original, false).unwrap();
    assert!(save(&path, &original, false).is_err());
    assert!(save(&path, b"broken", true).is_err());
    assert_eq!(fs::read(&path).unwrap(), original);
    for i in 0..100 {
        data.hour = (i % 24) as f32;
        let bytes = serde_json::to_vec(&data).unwrap();
        save(&path, &bytes, true).unwrap();
        let (loaded, normalized) = load(&path).unwrap();
        assert_eq!(normalized, bytes);
        data = loaded;
    }
    let backup = path.with_extension("urbanthat.bak");
    assert_eq!(load(&backup).unwrap().0.hour, 2.);
    fs::remove_file(path).unwrap();
    fs::remove_file(backup).unwrap();
}

#[test]
fn independent_recovery_after_restart() {
    let dir = std::env::temp_dir().join(format!("urbanthat-test-{}", new_id()));
    let mut data = ProjectData::capture(
        &StreetEditor::default(),
        &Planning::default(),
        &Environment::default(),
        &ImportState::default(),
    );
    let first = serde_json::to_vec(&data).unwrap();
    rotate(&dir, 12, "Прочее", &first).unwrap();
    for i in 1..=7 {
        data.hour = i as f32;
        rotate(&dir, 1, "Район", &serde_json::to_vec(&data).unwrap()).unwrap();
    }
    drop(data);
    let paths = list(&dir);
    assert_eq!(paths.len(), 6);
    let latest = paths.iter().find(|p| p.file_name().unwrap().to_string_lossy().starts_with("1-")).unwrap();
    assert_eq!(load(latest).unwrap().0.hour, 7.);
    assert!(paths.iter().any(|p| std::fs::read(p).unwrap() == first));
    std::fs::remove_dir_all(dir).unwrap();
}
