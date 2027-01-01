use super::*;
use serde_json::value::RawValue;
use std::collections::BTreeMap;

const MAX_BYTES: usize = 96 * 1024 * 1024;

#[derive(Clone)]
struct Edit {
    start: usize,
    before: Vec<u8>,
    after: Vec<u8>,
}

impl Edit {
    fn between(offset: usize, old: &[u8], new: &[u8]) -> Self {
        let prefix = old.iter().zip(new).take_while(|(a, b)| a == b).count();
        let tail = old[prefix..]
            .iter()
            .rev()
            .zip(new[prefix..].iter().rev())
            .take_while(|(a, b)| a == b)
            .count();
        Self {
            start: offset + prefix,
            before: old[prefix..old.len() - tail].to_vec(),
            after: new[prefix..new.len() - tail].to_vec(),
        }
    }
}

#[derive(Clone)]
pub(super) struct Change {
    label: String,
    edits: Vec<Edit>,
}

impl Change {
    pub(super) fn new(old: &[u8], new: &[u8]) -> Self {
        Self::fields(old, new).unwrap_or_else(|| Self {
            label: "Проект".into(),
            edits: vec![Edit::between(0, old, new)],
        })
    }

    // Borrow raw JSON to preserve float spelling, object order and large embedded frames.
    fn fields(old: &[u8], new: &[u8]) -> Option<Self> {
        type Fields<'a> = BTreeMap<&'a str, &'a RawValue>;
        let a: Fields<'_> = serde_json::from_slice(old).ok()?;
        let b: Fields<'_> = serde_json::from_slice(new).ok()?;
        if a.keys().ne(b.keys()) {
            return None;
        }
        let mut edits = Vec::new();
        let mut names = Vec::new();
        for (key, value) in a {
            let from = value.get().as_bytes();
            let to = b[key].get().as_bytes();
            if from != to {
                let offset = from.as_ptr() as usize - old.as_ptr() as usize;
                edits.push(Edit::between(offset, from, to));
                names.push(key);
            }
        }
        edits.sort_by_key(|e| e.start);
        let change = Self {
            label: names.join(" · "),
            edits,
        };
        // Noncanonical key ordering or whitespace requires a whole-document splice.
        (change.apply(old, true).ok()?.as_slice() == new).then_some(change)
    }

    pub(super) fn size(&self) -> usize {
        self.edits
            .iter()
            .map(|e| e.before.len() + e.after.len())
            .sum()
    }

    pub(super) fn apply(&self, source: &[u8], forward: bool) -> Result<Vec<u8>, String> {
        let mut result = Vec::with_capacity(source.len());
        let mut cursor = 0;
        for edit in &self.edits {
            let (expected, replacement) = if forward {
                (&edit.before, &edit.after)
            } else {
                (&edit.after, &edit.before)
            };
            let pos = if forward { cursor } else { result.len() };
            let gap = edit.start.checked_sub(pos).ok_or("Конфликт правок")?;
            result.extend_from_slice(
                source
                    .get(cursor..cursor + gap)
                    .ok_or("Неверное смещение")?,
            );
            cursor += gap;
            if source.get(cursor..cursor + expected.len()) != Some(expected.as_slice()) {
                return Err("История не соответствует модели".into());
            }
            result.extend_from_slice(replacement);
            cursor += expected.len();
        }
        result.extend_from_slice(&source[cursor..]);
        Ok(result)
    }
}

impl ProjectSession {
    pub(super) fn record(&mut self, old: &[u8], new: &[u8]) {
        self.record_prepared(Change::new(old, new));
    }
    pub(super) fn record_prepared(&mut self, change: Change) {
        self.redo.clear();
        self.undo.push_back(std::sync::Arc::new(change));
        while self.undo.len() > 200
            || (self.undo.len() > 1
                && self.undo.iter().map(|c| c.size()).sum::<usize>() > MAX_BYTES)
        {
            self.undo.pop_front();
        }
    }

    pub(super) fn start_replay(&mut self, forward: bool) -> Result<bool, String> {
        if self.replay_worker.is_some() {
            return Ok(false);
        }
        let Some(change) = (if forward {
            self.redo.last()
        } else {
            self.undo.back()
        })
        .cloned() else {
            return Ok(false);
        };
        let old = self.current.as_ref().ok_or("Проект отсутствует")?.clone();
        let saved = self.saved.clone();
        let (tx, rx) = std::sync::mpsc::sync_channel(1);
        std::thread::spawn(move || {
            let result = (|| {
                let bytes = change.apply(&old, forward)?;
                let metadata_only = metadata_only(&old, &bytes);
                let data = ProjectData::decode(&bytes)?;
                // Release heavy decoded but unchanged geometry in this worker,
                // not during the application's metadata-only UI update.
                let data = if metadata_only {
                    ReplayData::Metadata(data.planning.into_metadata())
                } else {
                    ReplayData::Full(Box::new(data))
                };
                let dirty = saved.as_deref() != Some(&bytes);
                Ok(ReplayResult {
                    data,
                    bytes,
                    forward,
                    dirty,
                })
            })();
            let _ = tx.send(result);
        });
        self.replay_worker = Some(ReplayWorker {
            rx: std::sync::Mutex::new(rx),
        });
        Ok(true)
    }
    pub(super) fn poll_replay(&mut self) -> Result<Option<ReplayResult>, String> {
        let received =
            self.replay_worker
                .as_ref()
                .and_then(|job| match job.rx.lock().ok()?.try_recv() {
                    Ok(r) => Some(r),
                    Err(std::sync::mpsc::TryRecvError::Empty) => None,
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                        Some(Err("История прервана".into()))
                    }
                });
        let Some(result) = received else {
            return Ok(None);
        };
        self.replay_worker = None;
        let mut result = result?;
        if result.forward {
            self.undo
                .push_back(self.redo.pop().ok_or("История изменилась")?);
        } else {
            self.redo
                .push(self.undo.pop_back().ok_or("История изменилась")?);
        }
        self.current = Some(HistoryBytes::new(std::mem::take(&mut result.bytes)));
        self.dirty = result.dirty;
        Ok(Some(result))
    }

    pub(super) fn replay(&mut self, forward: bool) -> Result<Option<ProjectData>, String> {
        let change = if forward {
            self.redo.last()
        } else {
            self.undo.back()
        };
        let Some(change) = change else {
            return Ok(None);
        };
        let bytes = change.apply(
            self.current.as_deref().ok_or("Проект отсутствует")?,
            forward,
        )?;
        let data = ProjectData::decode(&bytes)?;
        if forward {
            self.undo.push_back(self.redo.pop().unwrap());
        } else {
            self.redo.push(self.undo.pop_back().unwrap());
        }
        self.current = Some(HistoryBytes::new(bytes));
        self.dirty = self.saved != self.current;
        Ok(Some(data))
    }

    pub(super) fn history_ui(&mut self, ctx: &egui::Context) {
        let mut open = self.history_open;
        egui::Window::new("История проекта")
            .open(&mut open)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    if ui
                        .add_enabled(self.can_undo(), egui::Button::new("Отменить"))
                        .clicked()
                    {
                        self.request = Some(ProjectAction::Undo);
                    }
                    if ui
                        .add_enabled(self.can_redo(), egui::Button::new("Повторить"))
                        .clicked()
                    {
                        self.request = Some(ProjectAction::Redo);
                    }
                });
                let bytes: usize = self.undo.iter().chain(&self.redo).map(|c| c.size()).sum();
                ui.small(format!(
                    "Правок {} · повторов {} · {:.2} МиБ",
                    self.undo.len(),
                    self.redo.len(),
                    bytes as f64 / 1048576.
                ));
                egui::ScrollArea::vertical()
                    .max_height(280.)
                    .show(ui, |ui| {
                        for item in &self.redo {
                            ui.weak(&item.label);
                        }
                        ui.separator();
                        for item in self.undo.iter().rev() {
                            ui.label(&item.label);
                        }
                    });
            });
        self.history_open = open;
    }
}

#[test]
fn separate_fields_exclude_large_unchanged_payload() {
    let terrain = "0".repeat(1_000_000);
    let a = format!(r#"{{"a":10,"terrain":"{terrain}","b":[]}}"#);
    let b = format!(r#"{{"a":2,"terrain":"{terrain}","b":[1,2]}}"#);
    let change = Change::new(a.as_bytes(), b.as_bytes());
    assert!(change.size() < 12);
    assert_eq!(change.apply(a.as_bytes(), true).unwrap(), b.as_bytes());
    assert_eq!(change.apply(b.as_bytes(), false).unwrap(), a.as_bytes());
}

#[test]
fn fifty_steps_then_branch() {
    let mut session = ProjectSession::default();
    let mut data = ProjectData::capture(
        &StreetEditor::default(),
        &Planning::default(),
        &Environment::default(),
        &ImportState::default(),
    );
    data.hour = 0.;
    let start = serde_json::to_vec(&data).unwrap();
    session.reset_history(start.clone(), true);
    for step in 1..=50 {
        data.hour = step as f32 / 4.;
        session.observe(serde_json::to_vec(&data).unwrap());
    }
    for _ in 0..50 {
        session.replay(false).unwrap().unwrap();
    }
    assert_eq!(session.current.as_deref(), Some(&start));
    assert!(!session.dirty);
    session.replay(true).unwrap().unwrap();
    session.observe(start);
    assert!(!session.can_redo());
}

// Only these explicitly non-geometric fields can skip full model replacement.
// Borrowed raw comparisons avoid normalizing or silently overlooking other fields.
fn metadata_only(a: &[u8], b: &[u8]) -> bool {
    type Fields<'a> = BTreeMap<&'a str, &'a RawValue>;
    let (Ok(mut a), Ok(mut b)) = (
        serde_json::from_slice::<Fields>(a),
        serde_json::from_slice::<Fields>(b),
    ) else {
        return false;
    };
    let (Some(ap), Some(bp)) = (a.remove("planning"), b.remove("planning")) else {
        return false;
    };
    a.remove("version");
    b.remove("version");
    if a.len() != b.len()
        || a.iter()
            .any(|(k, v)| b.get(k).is_none_or(|w| v.get() != w.get()))
    {
        return false;
    }
    let (Ok(mut a), Ok(mut b)) = (
        serde_json::from_str::<Fields>(ap.get()),
        serde_json::from_str::<Fields>(bp.get()),
    ) else {
        return false;
    };
    for key in ["wiki", "simulation", "phases"] {
        a.remove(key);
        b.remove(key);
    }
    a.len() == b.len()
        && a.iter()
            .all(|(k, v)| b.get(k).is_some_and(|w| v.get() == w.get()))
}
#[test]
fn metadata_replay_only_whitelist() {
    assert!(metadata_only(
        br#"{"version":3,"planning":{"wiki":1,"zones":[1]}}"#,
        br#"{"version":4,"planning":{"wiki":2,"zones":[1]}}"#
    ));
    assert!(!metadata_only(
        br#"{"planning":{"wiki":1,"zones":[1]}}"#,
        br#"{"planning":{"wiki":2,"zones":[2]}}"#
    ));
    assert!(!metadata_only(
        br#"{"planning":{},"streets":[]}"#,
        br#"{"planning":{},"streets":[1]}"#
    ));
}
