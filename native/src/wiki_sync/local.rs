//! Explicitly selected local sources, read-only. Never resolves links in a
//! note or executes document content. The importer is intentionally bounded.
use super::{
    content_hash, Binding, ExternalFile, Provider, Scan, Unavailable, MAX_FILES, MAX_FILE_BYTES,
    MAX_SCAN_BYTES,
};
use quick_xml::{events::Event, Reader};
use std::{
    collections::BTreeSet,
    fs::{self, File, Metadata},
    io::{Cursor, Read},
    path::{Component, Path, PathBuf},
    sync::atomic::{AtomicBool, AtomicUsize, Ordering},
    time::UNIX_EPOCH,
};

const MAX_DIRECTORY_ENTRIES: usize = 5000;
const MAX_DEPTH: usize = 32;
const MAX_XML_BYTES: usize = 512 * 1024;

fn cancelled(cancel: &AtomicBool) -> Result<(), String> {
    if cancel.load(Ordering::Relaxed) {
        Err("Сканирование отменено".into())
    } else {
        Ok(())
    }
}

fn supported(path: &Path) -> Option<&'static str> {
    match path.extension()?.to_str()?.to_ascii_lowercase().as_str() {
        "md" | "markdown" => Some("text/markdown"),
        "txt" => Some("text/plain"),
        "docx" => Some("application/vnd.openxmlformats-officedocument.wordprocessingml.document"),
        _ => None,
    }
}

fn checked_path(path: &Path) -> Result<(), String> {
    if !path.is_absolute()
        || path.to_str().is_none()
        || path.components().any(|p| matches!(p, Component::ParentDir))
    {
        return Err("Выберите абсолютный путь без переходов к родительским папкам".into());
    }
    // Explicitly reject symlinks and Windows junction/reparse points at every
    // component, including the selected root. The scanner never follows them.
    for ancestor in path.ancestors() {
        let m = fs::symlink_metadata(ancestor).map_err(|e| e.to_string())?;
        if linked(&m) {
            return Err("Символическая ссылка или точка повторной обработки пропущена".into());
        }
    }
    Ok(())
}

fn linked(metadata: &Metadata) -> bool {
    if metadata.file_type().is_symlink() {
        return true;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        metadata.file_attributes() & 0x400 != 0 // FILE_ATTRIBUTE_REPARSE_POINT
    }
    #[cfg(not(windows))]
    {
        false
    }
}

#[cfg(unix)]
fn open_directory(path: &Path) -> Result<rustix::fd::OwnedFd, String> {
    use rustix::fs::{open, openat, Mode, OFlags};
    let mut directory = open(
        "/",
        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC,
        Mode::empty(),
    )
    .map_err(|e| e.to_string())?;
    for part in path.components() {
        if let Component::Normal(name) = part {
            directory = openat(
                &directory,
                name,
                OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::DIRECTORY | OFlags::CLOEXEC,
                Mode::empty(),
            )
            .map_err(|e| e.to_string())?;
        }
    }
    Ok(directory)
}

#[cfg(unix)]
fn open_regular(path: &Path) -> Result<File, String> {
    // Open each component relative to its already-open parent descriptor,
    // refusing symlinks even if another process replaces a path during scan.
    use rustix::fs::{openat, Mode, OFlags};
    let directory = open_directory(path.parent().ok_or("Нет родительской папки")?)?;
    let fd = openat(
        &directory,
        path.file_name().ok_or("Нет имени файла")?,
        OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC,
        Mode::empty(),
    )
    .map_err(|e| e.to_string())?;
    let file = File::from(fd);
    if !file.metadata().map_err(|e| e.to_string())?.is_file() {
        return Err("Разрешены только обычные файлы".into());
    }
    Ok(file)
}

#[cfg(unix)]
fn children(path: &Path) -> Result<impl Iterator<Item = Result<PathBuf, String>>, String> {
    use std::{ffi::OsStr, os::unix::ffi::OsStrExt};
    let dir = rustix::fs::Dir::read_from(open_directory(path)?).map_err(|e| e.to_string())?;
    let path = path.to_owned();
    Ok(dir.filter_map(move |entry| match entry {
        Ok(e) if matches!(e.file_name().to_bytes(), b"." | b"..") => None,
        Ok(e) => Some(Ok(path.join(OsStr::from_bytes(e.file_name().to_bytes())))),
        Err(e) => Some(Err(e.to_string())),
    }))
}

#[cfg(not(unix))]
fn children(path: &Path) -> Result<impl Iterator<Item = Result<PathBuf, String>>, String> {
    checked_path(path)?;
    let entries = fs::read_dir(path).map_err(|e| e.to_string())?;
    checked_path(path)?;
    Ok(entries.map(|entry| entry.map(|e| e.path()).map_err(|e| e.to_string())))
}

#[cfg(not(unix))]
fn open_regular(path: &Path) -> Result<File, String> {
    checked_path(path)?;
    if !fs::symlink_metadata(path)
        .map_err(|e| e.to_string())?
        .is_file()
    {
        return Err("Разрешены только обычные файлы".into());
    }
    let before = path.canonicalize().map_err(|e| e.to_string())?;
    #[cfg(windows)]
    let file = {
        use std::os::windows::fs::OpenOptionsExt;
        // FILE_FLAG_OPEN_REPARSE_POINT: never dereference the final component.
        fs::OpenOptions::new()
            .read(true)
            .custom_flags(0x0020_0000)
            .open(path)
    }
    .map_err(|e| e.to_string())?;
    #[cfg(not(windows))]
    let file = File::open(path).map_err(|e| e.to_string())?;
    checked_path(path)?;
    #[cfg(windows)]
    if before != windows_final_path(&file)? {
        return Err("Открытый файл находится по другому пути".into());
    }
    if before != path.canonicalize().map_err(|e| e.to_string())?
        || linked(&file.metadata().map_err(|e| e.to_string())?)
        || !file.metadata().map_err(|e| e.to_string())?.is_file()
    {
        return Err("Путь изменился во время сканирования".into());
    }
    Ok(file)
}

fn key(path: &Path, m: &Metadata, file: &File) -> String {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let _ = (path, file);
        format!("local-inode:{}:{}", m.dev(), m.ino())
    }
    #[cfg(not(unix))]
    {
        let _ = m;
        #[cfg(windows)]
        if let Some(identity) = windows_identity(file) {
            return identity;
        }
        let _ = file;
        // Fallback only; core reconciles unique exact-content renames.
        format!("path:{}", path.to_string_lossy())
    }
}

/// Compare the open handle's actual normalized path to the approved
/// canonical path before reading any bytes. Refuse unverifiable handles.
#[cfg(windows)]
fn windows_final_path(file: &File) -> Result<PathBuf, String> {
    use std::{
        ffi::{c_void, OsString},
        os::windows::{ffi::OsStringExt, io::AsRawHandle},
    };
    #[link(name = "kernel32")]
    extern "system" {
        fn GetFinalPathNameByHandleW(
            handle: *mut c_void,
            output: *mut u16,
            capacity: u32,
            flags: u32,
        ) -> u32;
    }
    let mut buffer = vec![0u16; 32768];
    // SAFETY: an owned file keeps the handle valid; output points to the
    // writable UTF-16 buffer of precisely the supplied capacity (characters).
    let count = unsafe {
        GetFinalPathNameByHandleW(
            file.as_raw_handle(),
            buffer.as_mut_ptr(),
            buffer.len() as u32,
            0,
        )
    } as usize;
    if count == 0 || count >= buffer.len() {
        return Err("Не удалось проверить конечный путь открытого файла".into());
    }
    Ok(PathBuf::from(OsString::from_wide(&buffer[..count])))
}

/// Get native Windows volume/file index from the open file handle, not a path
/// lookup that can be raced or a filename that breaks on rename.
#[cfg(windows)]
fn windows_identity(file: &File) -> Option<String> {
    use std::{ffi::c_void, mem::MaybeUninit, os::windows::io::AsRawHandle};
    #[repr(C)]
    struct FileInfo {
        attributes: u32,
        creation: [u32; 2],
        access: [u32; 2],
        write: [u32; 2],
        volume: u32,
        size_high: u32,
        size_low: u32,
        links: u32,
        index_high: u32,
        index_low: u32,
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn GetFileInformationByHandle(handle: *mut c_void, info: *mut FileInfo) -> i32;
    }
    let mut info = MaybeUninit::<FileInfo>::uninit();
    // SAFETY: raw handle remains owned by &File for the call; FileInfo is
    // the documented Win32 BY_HANDLE_FILE_INFORMATION C layout.
    let ok = unsafe { GetFileInformationByHandle(file.as_raw_handle(), info.as_mut_ptr()) };
    if ok == 0 {
        return None;
    }
    let info = unsafe { info.assume_init() };
    let index = (u64::from(info.index_high) << 32) | u64::from(info.index_low);
    (index != 0).then(|| format!("local-win:{}:{}", info.volume, index))
}

fn modified(m: &Metadata) -> String {
    m.modified()
        .ok()
        .and_then(|s| s.duration_since(UNIX_EPOCH).ok())
        .map(|s| format!("{}.{:09} Unix UTC", s.as_secs(), s.subsec_nanos()))
        .unwrap_or_else(|| "Дата изменения не установлена".into())
}

fn plain(bytes: Vec<u8>) -> Result<String, String> {
    let body = String::from_utf8(bytes).map_err(|_| "Текст должен быть в UTF-8".to_owned())?;
    let body = body.trim_start_matches('\u{feff}').to_owned();
    if body.contains('\0') {
        return Err("Текст содержит двоичные данные".into());
    }
    Ok(body.replace("\r\n", "\n").replace('\r', "\n"))
}

/// Extract only main WordprocessingML paragraphs, including table cells. No
/// extraction to disk, no relationship/attachment/XML entity processing.
pub(super) fn decode_docx(bytes: &[u8]) -> Result<String, String> {
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|e| format!("DOCX: {e}"))?;
    if zip.len() > 512 {
        return Err("DOCX: слишком много частей".into());
    }
    let mut member = zip
        .by_name("word/document.xml")
        .map_err(|_| "DOCX: отсутствует word/document.xml".to_owned())?;
    if member.size() > MAX_XML_BYTES as u64 {
        return Err("DOCX: XML превышает лимит распаковки".into());
    }
    let mut xml = Vec::new();
    member
        .by_ref()
        .take((MAX_XML_BYTES + 1) as u64)
        .read_to_end(&mut xml)
        .map_err(|e| format!("DOCX: {e}"))?;
    if xml.len() > MAX_XML_BYTES {
        return Err("DOCX: XML превышает лимит распаковки".into());
    }
    let mut reader = Reader::from_reader(xml.as_slice());
    let mut body = String::new();
    let mut depth = 0usize;
    let mut text_at = None;
    let mut saw_document = false;
    loop {
        match reader.read_event().map_err(|e| format!("DOCX XML: {e}"))? {
            Event::Start(tag) => {
                depth += 1;
                if depth > 128 {
                    return Err("DOCX: слишком глубокая структура XML".into());
                }
                if depth == 1 {
                    if tag.local_name().as_ref() != b"document" {
                        return Err("Некорректный корень WordprocessingML".into());
                    }
                    saw_document = true;
                }
                if tag.local_name().as_ref() == b"t" {
                    text_at = Some(depth);
                }
            }
            Event::Empty(tag) => match tag.local_name().as_ref() {
                b"tab" => body.push('\t'),
                b"br" | b"cr" => body.push('\n'),
                _ => {}
            },
            Event::End(tag) => {
                if text_at == Some(depth) {
                    text_at = None;
                }
                if tag.local_name().as_ref() == b"p" {
                    body.push('\n');
                }
                depth = depth.checked_sub(1).ok_or("Некорректная структура DOCX")?;
            }
            Event::Text(t) if text_at.is_some() => {
                body.push_str(&t.decode().map_err(|e| e.to_string())?)
            }
            Event::GeneralRef(r) if text_at.is_some() => {
                if let Some(c) = r.resolve_char_ref().map_err(|e| e.to_string())? {
                    body.push(c);
                } else {
                    body.push(match r.decode().map_err(|e| e.to_string())?.as_ref() {
                        "amp" => '&',
                        "lt" => '<',
                        "gt" => '>',
                        "quot" => '"',
                        "apos" => '\'',
                        _ => return Err("DOCX: пользовательские XML-сущности запрещены".into()),
                    });
                }
            }
            Event::DocType(_) => return Err("DOCX: DTD запрещён".into()),
            Event::Eof => break,
            _ => {}
        }
        if body.len() > MAX_FILE_BYTES {
            return Err("Извлечённый текст DOCX превышает лимит".into());
        }
    }
    if !saw_document || depth != 0 || body.contains('\0') {
        return Err("Некорректный документ DOCX".into());
    }
    Ok(body)
}

fn read(path: &Path, mime: &str, remaining: &mut usize) -> Result<ExternalFile, String> {
    checked_path(path)?;
    let mut file = open_regular(path)?;
    let m = file.metadata().map_err(|e| e.to_string())?;
    if m.len() > MAX_FILE_BYTES as u64 || m.len() > *remaining as u64 {
        return Err("Файл больше лимита сканирования (128 КиБ на файл)".into());
    }
    let allowance = MAX_FILE_BYTES.min(*remaining);
    // Charge the budget even for a malformed/changed file; repeated invalid
    // files cannot bypass the total scan input limit.
    let charged = m.len() as usize;
    *remaining -= charged;
    let mut bytes = Vec::new();
    file.by_ref()
        .take((charged + 1).min(allowance) as u64)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    let final_m = file.metadata().map_err(|e| e.to_string())?;
    if bytes.len() > charged
        || m.len() != final_m.len()
        || m.modified().ok() != final_m.modified().ok()
        || bytes.len() as u64 != m.len()
    {
        return Err("Файл изменился при чтении или превышает лимит".into());
    }
    let size = bytes.len();
    let body = if mime.starts_with("application/") {
        decode_docx(&bytes)?
    } else {
        plain(bytes)?
    };
    let extra = body.len().saturating_sub(size);
    if extra > *remaining {
        return Err("Превышен общий лимит текста".into());
    }
    *remaining -= extra;
    let hash = content_hash(&body);
    let modified = modified(&m);
    let locator = path.to_str().ok_or("Неподдерживаемый путь")?.to_owned();
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or("Неподдерживаемое имя файла")?
        .to_owned();
    Ok(ExternalFile {
        key: key(path, &m, &file),
        name,
        locator,
        revision: format!("{}:{}", modified, hash),
        modified,
        hash,
        body,
        url: None,
        mime: mime.to_owned(),
    })
}

fn unavailable(scan: &mut Scan, path: &Path, reason: String, incomplete: bool) {
    if incomplete {
        scan.complete = false;
    }
    if scan.unavailable.len() < MAX_FILES {
        scan.unavailable.push(Unavailable {
            key: None,
            locator: path.to_string_lossy().to_string(),
            reason,
        });
    } else {
        scan.complete = false;
    }
}

struct Walker<'a> {
    scan: Scan,
    keys: BTreeSet<String>,
    paths: BTreeSet<PathBuf>,
    bytes: usize,
    entries: usize,
    attempts: usize,
    cancel: &'a AtomicBool,
    progress: &'a AtomicUsize,
}

impl Walker<'_> {
    fn visit(&mut self, path: &Path, depth: usize, allow_dir: bool) -> Result<(), String> {
        cancelled(self.cancel)?;
        if self.entries >= MAX_DIRECTORY_ENTRIES
            || self.attempts >= MAX_FILES
            || depth > MAX_DEPTH
            || self.bytes >= MAX_SCAN_BYTES
        {
            unavailable(
                &mut self.scan,
                path,
                "Достигнут лимит обхода/файлов/данных; результат неполный".into(),
                true,
            );
            return Ok(());
        }
        self.entries += 1;
        if !self.paths.insert(path.to_owned()) {
            return Ok(());
        }
        if let Err(error) = checked_path(path) {
            unavailable(&mut self.scan, path, error, true);
            return Ok(());
        }
        let m = match fs::symlink_metadata(path) {
            Ok(m) => m,
            Err(e) => {
                unavailable(&mut self.scan, path, e.to_string(), true);
                return Ok(());
            }
        };
        if m.is_dir() && allow_dir {
            let mut children = match children(path) {
                Ok(r) => r,
                Err(e) => {
                    unavailable(&mut self.scan, path, e.to_string(), true);
                    return Ok(());
                }
            };
            let mut paths = Vec::new();
            for child in children
                .by_ref()
                .take(MAX_DIRECTORY_ENTRIES.saturating_sub(self.entries) + 1)
            {
                cancelled(self.cancel)?;
                match child {
                    Ok(e) => paths.push(e),
                    Err(e) => unavailable(&mut self.scan, path, e.to_string(), true),
                }
            }
            if paths.len() > MAX_DIRECTORY_ENTRIES.saturating_sub(self.entries) {
                unavailable(
                    &mut self.scan,
                    path,
                    "Слишком большая папка; результат неполный".into(),
                    true,
                );
                return Ok(());
            }
            paths.sort();
            for child in paths {
                if self.entries >= MAX_DIRECTORY_ENTRIES || self.attempts >= MAX_FILES {
                    unavailable(
                        &mut self.scan,
                        path,
                        "Достигнут лимит; остаток папки не прочитан".into(),
                        true,
                    );
                    break;
                }
                self.visit(&child, depth + 1, true)?;
            }
            return Ok(());
        }
        if !m.is_file() {
            unavailable(&mut self.scan, path, "Не обычный файл".into(), true);
            return Ok(());
        }
        let Some(mime) = supported(path) else {
            unavailable(
                &mut self.scan,
                path,
                "Формат не поддержан (MD, TXT, DOCX)".into(),
                false,
            );
            return Ok(());
        };
        self.attempts += 1;
        self.progress.store(self.attempts, Ordering::Relaxed);
        let mut remaining = MAX_SCAN_BYTES - self.bytes;
        let result = read(path, mime, &mut remaining);
        self.bytes = MAX_SCAN_BYTES - remaining;
        match result {
            Ok(file) => {
                // Folder plus explicit selection and hard links won't import
                // two copies of a single native file identity.
                if self.keys.insert(file.key.clone()) {
                    self.scan.files.push(file);
                }
            }
            Err(e) => {
                unavailable(&mut self.scan, path, e, true);
            }
        }
        Ok(())
    }
}

pub(crate) fn scan(
    binding: &Binding,
    cancel: &AtomicBool,
    progress: &AtomicUsize,
) -> Result<Scan, String> {
    let Provider::Local { folder, files } = &binding.provider else {
        return Err("Не локальный источник".into());
    };
    if folder.is_none() && files.is_empty() {
        return Err("Выберите папку или файлы".into());
    }
    if files.len() > MAX_FILES {
        return Err("Слишком много выбранных файлов".into());
    }
    let mut walker = Walker {
        scan: Scan {
            files: vec![],
            unavailable: vec![],
            complete: true,
        },
        keys: BTreeSet::new(),
        paths: BTreeSet::new(),
        bytes: 0,
        entries: 0,
        attempts: 0,
        cancel,
        progress,
    };
    if let Some(folder) = folder {
        walker.visit(Path::new(folder), 0, true)?;
    }
    for file in files {
        walker.visit(Path::new(file), 0, false)?;
    }
    cancelled(cancel)?;
    walker.scan.files.sort_by(|a, b| a.locator.cmp(&b.locator));
    Ok(walker.scan)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn temp() -> PathBuf {
        let parent = std::env::temp_dir().canonicalize().unwrap();
        let p = parent.join(format!("ut-wiki-local-{}", uuid::Uuid::new_v4()));
        fs::create_dir(&p).unwrap();
        p
    }
    fn binding(folder: &Path) -> Binding {
        Binding {
            id: "test".into(),
            label: "local".into(),
            provider: Provider::Local {
                folder: Some(folder.to_str().unwrap().into()),
                files: vec![],
            },
        }
    }
    #[test]
    fn local_scan_read_only_rename_and_rejections() {
        let p = temp();
        fs::write(p.join("a.md"), "# Heading\r\ntext").unwrap();
        fs::write(p.join("b.txt"), "plain").unwrap();
        fs::write(p.join("bad.txt"), [0xff]).unwrap();
        fs::write(p.join("unsupported.pdf"), "not a document").unwrap();
        fs::write(p.join("big.md"), vec![b'a'; MAX_FILE_BYTES + 1]).unwrap();
        let c = AtomicBool::new(false);
        let n = AtomicUsize::new(0);
        let a = scan(&binding(&p), &c, &n).unwrap();
        assert_eq!(a.files.len(), 2);
        assert_eq!(a.files[0].body, "# Heading\ntext");
        assert!(!a.complete);
        assert_eq!(a.unavailable.len(), 3);
        let before = &a.files[0].hash;
        fs::rename(p.join("a.md"), p.join("renamed.md")).unwrap();
        let b = scan(&binding(&p), &c, &n).unwrap();
        let renamed = b.files.iter().find(|f| f.name == "renamed.md").unwrap();
        assert_eq!(before, &renamed.hash);
        if !a.files[0].key.starts_with("path:") {
            assert_eq!(a.files[0].key, renamed.key);
        }
        c.store(true, Ordering::Relaxed);
        assert!(scan(&binding(&p), &c, &n).is_err());
        fs::remove_dir_all(p).unwrap();
    }
    #[cfg(unix)]
    #[test]
    fn local_scan_never_follows_file_or_directory_symlinks() {
        let p = temp();
        let outside = temp();
        fs::write(outside.join("outside.md"), "cannot scan").unwrap();
        std::os::unix::fs::symlink(outside.join("outside.md"), p.join("escape.md")).unwrap();
        std::os::unix::fs::symlink(&outside, p.join("escape_dir")).unwrap();
        let a = scan(&binding(&p), &AtomicBool::new(false), &AtomicUsize::new(0)).unwrap();
        assert!(a.files.is_empty());
        assert!(!a.complete);
        assert_eq!(a.unavailable.len(), 2);
        fs::remove_dir_all(p).unwrap();
        fs::remove_dir_all(outside).unwrap();
    }
    #[test]
    fn docx_main_text_only_and_bounded_xml() {
        use std::io::Write;
        fn archive(xml: &str) -> Vec<u8> {
            let mut zip = zip::ZipWriter::new(Cursor::new(vec![]));
            let o = zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Deflated);
            zip.start_file("word/document.xml", o).unwrap();
            zip.write_all(xml.as_bytes()).unwrap();
            zip.start_file("word/attachments/ignored", o).unwrap();
            zip.write_all(b"should not appear").unwrap();
            zip.finish().unwrap().into_inner()
        }
        let good = archive(
            r#"<w:document xmlns:w="urn:w"><w:body><w:p><w:r><w:t>One &amp; two &#x41;</w:t><w:tab/><w:t>Three</w:t></w:r></w:p></w:body></w:document>"#,
        );
        assert_eq!(decode_docx(&good).unwrap(), "One & two A\tThree\n");
        assert!(decode_docx(&archive("<!DOCTYPE document [<!ENTITY x SYSTEM 'file:///secret'>]><document><p><t>&x;</t></p></document>")).is_err());
        assert!(decode_docx(&archive(&format!(
            "<document><t>{}</t></document>",
            "x".repeat(MAX_XML_BYTES)
        )))
        .is_err());
    }
}
