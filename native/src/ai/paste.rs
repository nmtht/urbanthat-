//! Native clipboard fallback, scoped to the target editor. Never retain clipboard data.
use bevy_egui::{
    egui::{self, Event, Id, Key, Ui},
    EguiClipboard,
};

pub(crate) struct Paste<'a> {
    pub clipboard: &'a mut EguiClipboard,
    pub shortcut: bool,
}

fn normalize(text: &str, multiline: bool) -> String {
    if multiline {
        text.replace("\r\n", "\n").replace('\r', "\n")
    } else {
        text.trim()
            .lines()
            .map(str::trim)
            .collect::<Vec<_>>()
            .join(" ")
    }
}

fn prepare(events: &mut Vec<Event>, multiline: bool, read: impl FnOnce() -> Option<String>) {
    // The platform may already have delivered Paste for the same keypress.
    let native = events.iter().find_map(|e| match e {
        Event::Paste(s) if !s.is_empty() => Some(s.clone()),
        _ => None,
    });
    let text = native.or_else(read);
    events.retain(|e| !matches!(e, Event::Paste(_)));
    if let Some(text) = text {
        // bevy_egui also represents native clipboard contents as Text.
        events.retain(|e| !matches!(e, Event::Text(s) if s == &text));
        let value = normalize(&text, multiline);
        if !value.is_empty() {
            events.push(Event::Paste(value));
        }
    }
}

impl Paste<'_> {
    pub fn edit(
        &mut self,
        ui: &mut Ui,
        id: Id,
        edit: egui::TextEdit<'_>,
        multiline: bool,
    ) -> egui::Response {
        let queue = id.with("paste-request");
        let clicked = ui.data_mut(|d| d.remove_temp::<bool>(queue).unwrap_or(false));
        let active = ui.is_enabled() && (clicked || ui.memory(|m| m.has_focus(id)));
        let paste = active
            && (clicked
                || self.shortcut
                || ui.input(|i| {
                    i.events.iter().any(|e| matches!(e, Event::Paste(_)))
                        || ((i.modifiers.command || i.modifiers.ctrl || i.modifiers.mac_cmd)
                            && i.key_pressed(Key::V))
                        || (i.modifiers.shift && i.key_pressed(Key::Insert))
                }));
        if paste {
            if clicked {
                ui.memory_mut(|m| m.request_focus(id));
            }
            ui.input_mut(|i| {
                prepare(&mut i.events, multiline, || {
                    crate::osm::clipboard_text(self.clipboard)
                })
            });
            self.shortcut = false;
        }
        let response = ui.add(edit.id(id));
        if paste {
            ui.input_mut(|i| i.events.retain(|e| !matches!(e, Event::Paste(_))));
        }
        response.context_menu(|ui| {
            if ui.button("Вставить").clicked() {
                ui.data_mut(|d| d.insert_temp(queue, true));
                ui.close_menu();
            }
        });
        response
    }
    pub fn field(&mut self, ui: &mut Ui, id: Id, value: &mut String, secret: bool) -> bool {
        ui.horizontal(|ui| {
            let width = (ui.available_width() - 96.).max(60.);
            let edit = egui::TextEdit::singleline(value)
                .password(secret)
                .desired_width(width);
            let changed = self.edit(ui, id, edit, false).changed();
            if ui.button("Вставить").clicked() {
                ui.data_mut(|d| d.insert_temp(id.with("paste-request"), true));
                ui.ctx().request_repaint();
            }
            changed
        })
        .inner
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bevy_text_and_shortcut_do_not_paste_twice() {
        let mut events = vec![Event::Text("demo".into())];
        prepare(&mut events, false, || Some("demo".into()));
        assert!(matches!(events.as_slice(), [Event::Paste(s)] if s=="demo"));
    }

    #[test]
    fn os_and_shortcut_do_not_paste_twice() {
        let mut events = vec![
            Event::Paste("  test-token\r\n".into()),
            Event::Paste("test-token".into()),
        ];
        prepare(&mut events, false, || panic!("duplicate clipboard read"));
        assert!(matches!(events.as_slice(), [Event::Paste(s)] if s=="test-token"));
    }
    #[test]
    fn clipboard_fallback_keeps_chat_lines_and_unicode() {
        let mut events = vec![];
        prepare(&mut events, true, || Some(" Привет\r\nмир".into()));
        assert!(matches!(events.as_slice(), [Event::Paste(s)] if s==" Привет\nмир"));
        assert_eq!(normalize(" Каталог\r\nмоделей ", false), "Каталог моделей");
    }
}
