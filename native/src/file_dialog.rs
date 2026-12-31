//! Native desktop path chooser. Selecting a path edits only the candidate field;
//! the project's normal Open/Save/overwrite flow remains responsible for I/O.
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PathKind {
    ProjectOpen,
    ProjectSave,
    AtlasFolder,
}

pub(crate) fn single_path(text: &str) -> Option<&str> {
    let text = text.trim();
    let quoted = ['"', '\'']
        .into_iter()
        .find_map(|q| text.strip_prefix(q)?.strip_suffix(q).map(|path| (q, path)));
    // A copy of several files may have several quoted paths on one line.
    let path = match quoted {
        Some((quote, path)) if path.contains(quote) => return None,
        Some((_, path)) => path,
        None => text,
    };
    (!path.is_empty() && !path.contains(['\n', '\r', '\0'])).then_some(path)
}

/// Explorer and Finder copying a file/folder (rather than copying its text
/// pathname) supplies an OS file-list clipboard format. Read it only on an
/// explicit Paste/keyboard request; no clipboard polling.
pub(crate) fn clipboard_files() -> Vec<PathBuf> {
    arboard::Clipboard::new()
        .ok()
        .and_then(|mut clipboard| clipboard.get().file_list().ok())
        .unwrap_or_default()
}

fn extension(path: &Path, expected: &str) -> bool {
    path.extension()
        .and_then(|value| value.to_str())
        .is_some_and(|value| value.eq_ignore_ascii_case(expected))
}

impl PathKind {
    fn validate(self, mut path: PathBuf) -> Result<String, &'static str> {
        match self {
            Self::ProjectOpen | Self::ProjectSave => {
                if self == Self::ProjectSave && path.extension().is_none() {
                    path.set_extension("urbanthat");
                }
                if path.is_dir() || !extension(&path, "urbanthat") {
                    return Err("Выберите один файл проекта .urbanthat. Папка .utproject открывается в ГИС.");
                }
            }
            Self::AtlasFolder => {
                if path.is_file()
                    || (!extension(&path, "utproject") && !path.join("manifest.json").is_file())
                {
                    return Err(
                        "Выберите папку .utproject (с manifest.json), а не файл или ZIP-архив.",
                    );
                }
            }
        }
        let text = path
            .into_os_string()
            .into_string()
            .map_err(|_| "Путь содержит неподдерживаемые символы. Выберите другой путь.")?;
        if text.is_empty() || text.contains(['\n', '\r', '\0']) {
            return Err("Укажите один путь, без переноса строки.");
        }
        Ok(text)
    }

    /// The caller can set the parent window via configure. This helper must be
    /// called on the app's window/main thread on macOS, where NSOpenPanel runs
    /// a normal synchronous modal event loop.
    pub(crate) fn pick(
        self,
        current: &str,
        configure: impl FnOnce(rfd::FileDialog) -> rfd::FileDialog,
    ) -> Option<PathBuf> {
        let mut dialog = rfd::FileDialog::new().set_title(match self {
            Self::ProjectOpen => "Открыть проект urban that!",
            Self::ProjectSave => "Сохранить проект urban that!",
            Self::AtlasFolder => "Выбрать папку автономного атласа .utproject",
        });
        if self != Self::AtlasFolder {
            dialog = dialog.add_filter("Проект urban that! (.urbanthat)", &["urbanthat"]);
        }
        if let Some(path) = single_path(current).map(Path::new) {
            if path.is_dir() {
                dialog = dialog.set_directory(path);
            } else {
                if let Some(parent) = path.parent().filter(|p| p.is_dir()) {
                    dialog = dialog.set_directory(parent);
                }
                if self != Self::AtlasFolder {
                    if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                        dialog = dialog.set_file_name(name);
                    }
                }
            }
        }
        let dialog = configure(dialog);
        match self {
            Self::ProjectOpen => dialog.pick_file(),
            Self::ProjectSave => dialog.save_file(),
            Self::AtlasFolder => dialog.pick_folder(),
        }
    }

    /// No choice means cancellation (or unavailable host dialog). It does not
    /// change the previous path or manufacture an Open/Save action.
    pub(crate) fn apply_choice(
        self,
        field: &mut String,
        choice: Option<PathBuf>,
    ) -> Result<bool, &'static str> {
        let Some(path) = choice else {
            return Ok(false);
        };
        let validated = self.validate(path)?;
        *field = validated;
        Ok(true)
    }

    /// Use a single actual copied file/folder in preference to arbitrary
    /// clipboard text; reject multiple selected files instead of guessing.
    pub(crate) fn apply_desktop_paste(
        self,
        field: &mut String,
        clipboard: Option<&str>,
        mut files: Vec<PathBuf>,
    ) -> Result<(), &'static str> {
        match files.len() {
            0 => self.apply_paste(field, clipboard),
            1 => {
                self.apply_choice(field, files.pop())?;
                Ok(())
            }
            _ => Err("Скопируйте только один файл проекта или одну папку .utproject."),
        }
    }

    /// Always replace the whole field, rather than inserting a copied path at
    /// the caret. Explorer "Copy as path" supplies surrounding quotes.
    pub(crate) fn apply_paste(
        self,
        field: &mut String,
        clipboard: Option<&str>,
    ) -> Result<(), &'static str> {
        let path = clipboard
            .and_then(single_path)
            .ok_or("Скопируйте один путь к проекту или папке и нажмите «Вставить».")?;
        self.apply_choice(field, Some(PathBuf::from(path)))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chooser_cancel_is_a_noop_for_every_kind() {
        for kind in [
            PathKind::ProjectOpen,
            PathKind::ProjectSave,
            PathKind::AtlasFolder,
        ] {
            let mut field = String::from("старый путь");
            assert_eq!(kind.apply_choice(&mut field, None), Ok(false));
            assert_eq!(field, "старый путь");
        }
    }

    #[test]
    fn project_picker_and_clipboard_accept_unicode_and_spaces() {
        let path = r"C:\Users\Пользователь\Мои проекты\Николаевский район.URBANTHAT";
        let mut field = String::from("старый проект");
        assert_eq!(
            PathKind::ProjectOpen.apply_choice(&mut field, Some(PathBuf::from(path))),
            Ok(true)
        );
        assert_eq!(field, path);
        let copied = format!("\"{path}\"\r\n");
        assert!(PathKind::ProjectOpen
            .apply_paste(&mut field, Some(&copied))
            .is_ok());
        assert_eq!(field, path);
    }

    #[test]
    fn rejects_wrong_kind_or_multiple_paths_without_overwriting_candidate() {
        let mut field = String::from("старый путь");
        for text in [
            None,
            Some(" "),
            Some("a.urbanthat\nb.urbanthat"),
            Some(r#""a.urbanthat" "b.urbanthat""#),
            Some("district.utproject"),
            Some("district.zip"),
        ] {
            assert!(PathKind::ProjectOpen.apply_paste(&mut field, text).is_err());
            assert_eq!(field, "старый путь");
        }
        assert!(PathKind::AtlasFolder
            .apply_choice(&mut field, Some(PathBuf::from("model.urbanthat")))
            .is_err());
        assert_eq!(field, "старый путь");
    }

    #[test]
    fn copied_file_list_is_supported_and_multiple_items_are_rejected() {
        let mut field = "old.urbanthat".to_owned();
        let copied = PathBuf::from(r"C:\Проекты\Мой район.urbanthat");
        assert!(PathKind::ProjectOpen
            .apply_desktop_paste(&mut field, None, vec![copied.clone()])
            .is_ok());
        assert_eq!(Path::new(&field), copied);
        assert!(PathKind::ProjectOpen
            .apply_desktop_paste(
                &mut field,
                Some("ignored.urbanthat"),
                vec![PathBuf::from("a.urbanthat"), PathBuf::from("b.urbanthat")]
            )
            .is_err());
        assert_eq!(Path::new(&field), copied);
        assert!(PathKind::ProjectOpen
            .apply_desktop_paste(&mut field, Some("text.urbanthat"), vec![])
            .is_ok());
        assert_eq!(field, "text.urbanthat");
    }

    #[test]
    fn save_picker_appends_extension_without_writing_a_file() {
        let mut field = String::new();
        let base = PathBuf::from("Николаевский район");
        assert_eq!(
            PathKind::ProjectSave.apply_choice(&mut field, Some(base.clone())),
            Ok(true)
        );
        assert_eq!(field, "Николаевский район.urbanthat");
        assert_eq!(
            PathKind::ProjectSave.apply_choice(&mut field, None),
            Ok(false)
        );
        assert_eq!(field, "Николаевский район.urbanthat");
        assert!(!base.with_extension("urbanthat").exists());
    }

    #[test]
    fn atlas_picker_accepts_folder_name_and_preserves_quoted_path() {
        let path = r"C:\Мастер планы\Николаевский район.utproject";
        let mut field = String::new();
        assert_eq!(
            PathKind::AtlasFolder.apply_choice(&mut field, Some(PathBuf::from(path))),
            Ok(true)
        );
        assert!(PathKind::AtlasFolder
            .apply_paste(&mut field, Some(&format!("'{path}'")))
            .is_ok());
        assert_eq!(field, path);
    }
}
