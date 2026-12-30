use super::*;
use std::collections::{HashMap, HashSet};
use std::sync::{mpsc, Mutex};

#[derive(Clone, Debug)]
pub(crate) struct Hit {
    pub file: Option<String>,
    pub heading: String,
    pub line: usize,
    pub text: String,
}
impl Hit {
    pub fn label(&self) -> String {
        let name = self.file.as_deref().unwrap_or("Концепция мастер-плана");
        format!("{} · {} · стр. {}", name, self.heading, self.line)
    }
}
fn terms(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.len() <= 100)
        .map(|w| w.to_lowercase().replace('ё', "е"))
        .filter(|w| {
            (w.chars().count() > 1 || w.parse::<u64>().is_ok())
                && !matches!(
                    w.as_str(),
                    "по" | "на"
                        | "для"
                        | "что"
                        | "как"
                        | "где"
                        | "какие"
                        | "какой"
                        | "или"
                        | "при"
                        | "из"
                        | "это"
                        | "the"
                        | "and"
                        | "of"
                )
        })
        .map(|mut w| {
            if w.chars().count() >= 5 && w.chars().all(|c| ('а'..='я').contains(&c)) {
                for suffix in [
                    "иями", "ами", "ями", "ого", "ему", "ыми", "ий", "ая", "ый", "ую", "ой", "ов",
                    "ам", "ах", "ом", "ые", "ое", "ях", "ия", "ие", "ых", "ям", "ку", "а", "у",
                    "ы", "и", "е", "я", "ю", "ь",
                ] {
                    if let Some(base) = w.strip_suffix(suffix) {
                        if base.chars().count() >= 4 {
                            w = base.to_owned();
                            break;
                        }
                    }
                }
            }
            w
        })
        .collect()
}
fn chunks(file: Option<&str>, body: &str, mut emit: impl FnMut(Hit)) {
    let mut heading = String::new();
    let mut text = String::new();
    let mut first = 1;
    let flush = |s: &mut String, h: &str, n| Hit {
        file: file.map(str::to_owned),
        heading: if h.is_empty() {
            "Текст".into()
        } else {
            h.into()
        },
        line: n,
        text: std::mem::take(s),
    };
    for (n, line) in body.lines().enumerate() {
        let title = line.trim_start_matches('#');
        if title.len() != line.len() && title.starts_with(' ') {
            if !text.trim().is_empty() {
                emit(flush(&mut text, &heading, first));
            }
            heading = title.trim().chars().take(100).collect();
        }
        if line.trim().is_empty() {
            continue;
        }
        if text.len() + line.len() > 2400 && !text.is_empty() {
            emit(flush(&mut text, &heading, first));
        }
        if !text.is_empty() {
            text.push('\n');
        }
        for c in line.chars() {
            if text.len() + c.len_utf8() > 2400 {
                emit(flush(&mut text, &heading, first));
            }
            if text.is_empty() {
                first = n + 1;
            }
            text.push(c);
        }
    }
    if !text.trim().is_empty() {
        emit(flush(&mut text, &heading, first));
    }
}
// BM25 over section-bounded passages. Keep the highest ranked candidates only.
fn rank(notes: &Notes, concept: &str, query: &str, linked: &str) -> Vec<Hit> {
    let keys = terms(query).into_iter().take(32).collect::<HashSet<_>>();
    let mut hits = Vec::new();
    let mut df = HashMap::<String, usize>::new();
    let mut n = 0usize;
    let mut len = 0usize;
    let mut visit = |h: Hit| {
        n += 1;
        let mut freq = HashMap::new();
        let body = terms(&h.text);
        len += body.len();
        for word in &body {
            if keys.contains(word) {
                *freq.entry(word.clone()).or_insert(0usize) += 1
            }
        }
        for word in terms(&format!(
            "{} {}",
            h.file.as_deref().unwrap_or("концепция"),
            h.heading
        )) {
            if keys.contains(&word) {
                *freq.entry(word).or_default() += 3;
            }
        }
        let bound = !linked.is_empty() && h.file.as_deref() == Some(linked);
        if freq.is_empty() && (!keys.is_empty() || (!bound && h.file.is_some())) {
            return;
        }
        for term in freq.keys() {
            *df.entry(term.clone()).or_default() += 1;
        }
        hits.push((h, freq, body.len(), bound));
    };
    chunks(None, concept, &mut visit);
    for (name, body) in notes {
        chunks(Some(name), body, &mut visit);
    }
    let avg = len.max(1) as f64 / n.max(1) as f64;
    let mut ranked = hits
        .into_iter()
        .map(|(hit, tf, size, bound)| {
            let mut score = if bound { 1.5 } else { 0. };
            for (term, count) in tf {
                let idf = ((n as f64 + 1.) / (df[&term] as f64 + 0.5)).ln();
                score += idf * count as f64 * 2.2
                    / (count as f64 + 1.2 * (0.25 + 0.75 * size as f64 / avg));
            }
            (score, hit)
        })
        .collect::<Vec<_>>();
    ranked.sort_by(|a, b| b.0.total_cmp(&a.0));
    ranked.into_iter().take(12).map(|(_, h)| h).collect()
}

#[derive(Default)]
pub(crate) struct Search {
    query: String,
    hits: Vec<Hit>,
    worker: Option<Mutex<mpsc::Receiver<Vec<Hit>>>>,
    done: bool,
}
impl Search {
    fn start(&mut self, v: &Vault, plan: &crate::planning::Planning) {
        let notes = v.notes.clone();
        let concept = plan.strategy.markdown();
        let linked = plan
            .district_ui
            .selected
            .and_then(|i| plan.districts.get(i))
            .map(|d| d.note.clone())
            .unwrap_or_default();
        let query = self.query.clone();
        let (tx, rx) = mpsc::channel();
        self.hits.clear();
        self.done = false;
        self.worker = Some(Mutex::new(rx));
        std::thread::spawn(move || {
            let _ = tx.send(rank(&notes, &concept, &query, &linked));
        });
    }
    pub fn ui(
        &mut self,
        ui: &mut egui::Ui,
        v: &mut Vault,
        plan: &crate::planning::Planning,
        draft: &str,
        selected: &mut Vec<Hit>,
        room: usize,
        h: f32,
    ) {
        if let Some(rx) = &mut self.worker {
            match rx.get_mut().unwrap().try_recv() {
                Ok(hits) => {
                    self.hits = hits;
                    self.done = true;
                    self.worker = None;
                }
                Err(mpsc::TryRecvError::Disconnected) => self.worker = None,
                Err(_) => ui
                    .ctx()
                    .request_repaint_after(std::time::Duration::from_millis(100)),
            }
        }
        ui.horizontal_wrapped(|ui| {
            if ui
                .button(if v.root.is_some() {
                    "База и импорт"
                } else {
                    "Подключить базу"
                })
                .clicked()
            {
                v.open = true;
            }
            ui.small(format!(
                "{} заметок · концепция проекта · локальный поиск",
                v.notes.len()
            ));
        });
        let field = ui.add(
            egui::TextEdit::singleline(&mut self.query)
                .desired_width(ui.available_width() - 12.)
                .hint_text(
                    "Слова, тег, название или пустой запрос для концепции и связанной заметки",
                ),
        );
        ui.horizontal_wrapped(|ui| {
            let enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if self.worker.is_some() {
                ui.spinner();
            } else if ui.button("Найти").clicked() || enter {
                self.start(v, plan);
            } else if ui
                .add_enabled(
                    !draft.trim().is_empty(),
                    egui::Button::new("Подобрать по вопросу"),
                )
                .clicked()
            {
                self.query = draft.to_owned();
                self.start(v, plan);
            }
            if self.done && self.hits.is_empty() {
                ui.small("Нет совпадений. Уточните запрос.");
            }
        });
        egui::ScrollArea::vertical()
            .id_salt("passages")
            .max_height(h)
            .show(ui, |ui| {
                for hit in &self.hits {
                    ui.horizontal_wrapped(|ui| {
                        let added = selected
                            .iter()
                            .any(|a| a.label() == hit.label() && a.text == hit.text);
                        if ui
                            .add_enabled(
                                !added && selected.len() < room,
                                egui::Button::new(if added {
                                    "Добавлено"
                                } else {
                                    "+ Добавить"
                                }),
                            )
                            .clicked()
                        {
                            selected.push(hit.clone());
                        }
                        v.source(ui, hit);
                    });
                    ui.label(&hit.text);
                    ui.separator();
                }
            });
    }
}
impl Vault {
    pub(crate) fn source(&mut self, ui: &mut egui::Ui, hit: &Hit) {
        if let Some(file) = &hit.file {
            if ui.link(hit.label()).clicked() {
                self.open = true;
                self.graph = false;
                if self.notes.contains_key(file) {
                    self.switch(file)
                } else {
                    self.status = "Источник отсутствует в подключённой базе".into();
                }
            }
        } else {
            ui.strong(hit.label());
        }
    }
    pub(crate) fn remember(&mut self, q: &str, a: &str, hits: &[Hit]) {
        self.open = true;
        self.graph = false;
        if self.root.is_none() {
            self.status = "Подключите базу и повторите сохранение ответа.".into();
            return;
        }
        let refs = hits
            .iter()
            .map(|h| match &h.file {
                Some(file) => format!("- [[{}]] · {}", file.trim_end_matches(".md"), h.label()),
                None => format!("- {}", h.label()),
            })
            .collect::<Vec<_>>()
            .join("\n");
        self.title = format!("Диалог {}", crate::project::new_id());
        self.status = match self.create(&format!(
            "## Вопрос\n{q}\n\n## Ответ ИИ · требует проверки\n{a}\n\n## Источники\n{refs}"
        )) {
            Ok(()) => "Ответ сохранён отдельной заметкой".into(),
            Err(e) => e.to_string(),
        };
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn russian_sections() {
        let mut n = Notes::new();
        n.insert(
            "Школа.md".into(),
            "# План\nРазвитие школы\n## Транспорт\nАвтобус до школы".into(),
        );
        let h = rank(&n, "", "автобус школа", "");
        assert_eq!(h[0].line, 3);
        assert!(h[0].text.contains("Автобус"));
        assert!(rank(&n, "", "котельная", "").is_empty());
        assert_eq!(rank(&n, "", "", "Школа.md").len(), 2);
    }
    #[test]
    fn long_unicode() {
        let s = "Я".repeat(9000);
        let mut text = String::new();
        chunks(None, &s, |h| {
            assert!(h.text.len() <= 2400);
            text += &h.text;
        });
        assert_eq!(text, s);
    }
}
impl Search{pub fn demo(&mut self,v:&Vault,p:&crate::planning::Planning){self.query="набережная".into();self.start(v,p);}}