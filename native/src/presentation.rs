use super::*;
use bevy_egui::egui;
use serde::{Deserialize, Serialize};

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Style {
    #[default]
    Architectural,
    White,
    Competition,
    Concept,
    Diagram,
}

pub const USES: [(&str, [u8; 3]); 6] = [
    ("Жильё", [248, 180, 79]),
    ("Торговля", [235, 82, 120]),
    ("Офисы", [78, 139, 220]),
    ("Смешанное", [159, 113, 209]),
    ("Общественные", [39, 177, 170]),
    ("Обслуживание", [137, 146, 164]),
];

impl Style {
    pub fn from_arg() -> Self {
        std::env::args()
            .find_map(|s| {
                Some(match s.strip_prefix("--style=")? {
                    "white" => Self::White,
                    "competition" => Self::Competition,
                    "concept" => Self::Concept,
                    "diagram" => Self::Diagram,
                    _ => Self::Architectural,
                })
            })
            .unwrap_or_default()
    }
    pub fn solid(self, proposal: bool, usage: u8, accent: [u8; 3]) -> Option<[u8; 3]> {
        let white = [246, 245, 240];
        match self {
            Self::Architectural => None,
            Self::White => Some(white),
            _ if !proposal => Some(white),
            Self::Competition => Some(accent),
            Self::Concept => None,
            Self::Diagram => Some(USES[usage.min(5) as usize].1),
        }
    }
    pub fn surface(self, role: usize, rgb: [f32; 3]) -> [f32; 3] {
        match (self, role) {
            (Self::White, 0) => [0.76, 0.77, 0.79],
            (Self::White, 2) => [0.85, 0.86, 0.83],
            (Self::White, _) => [0.94, 0.94, 0.93],
            (Self::Diagram, 0) => [0.33, 0.36, 0.53],
            (Self::Diagram, 2) => [0.73, 0.86, 0.53],
            (Self::Competition, 0) => [0.62, 0.64, 0.68],
            (Self::Competition, 2) => [0.63, 0.77, 0.48],
            _ => rgb,
        }
    }
}
impl VisualSettings {
    pub fn drawing(&self) -> Style {
        if self.enabled {
            Style::Architectural
        } else {
            self.style
        }
    }
    pub fn presentation_ui(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            for (value, name) in [
                (Style::Architectural, "Детально"),
                (Style::White, "Белый макет"),
                (Style::Competition, "Конкурс"),
                (Style::Concept, "Концепция"),
                (Style::Diagram, "Схема"),
            ] {
                ui.selectable_value(&mut self.style, value, name);
            }
        });
        match self.style {
            Style::Competition => {
                ui.horizontal(|ui| {
                    ui.color_edit_button_srgb(&mut self.accent);
                    ui.label("Проект · белое окружение");
                });
            }
            Style::Concept => {
                ui.label("Детальный проект · белое окружение");
            }
            Style::Diagram => {
                ui.horizontal_wrapped(|ui| {
                    for (name, [r, g, b]) in USES {
                        ui.colored_label(egui::Color32::from_rgb(r, g, b), name);
                    }
                });
            }
            _ => {}
        }
        ui.separator();
        ui.horizontal_wrapped(|ui| {
            ui.label("Озеленение");
            for (i, s) in ["Смешанное", "Липа", "Колонновидное", "Сосна", "Раскидистое"]
                .iter()
                .enumerate()
            {
                ui.selectable_value(&mut self.planting, i as u8, *s);
            }
        });
        ui.checkbox(
            &mut self.furniture,
            "Скамейки, велостойки и клумбы · высокое качество",
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn drawing_roles_and_programmes() {
        let accent = [198, 90, 120];
        let white = Style::White.solid(false, 0, accent);
        assert_eq!(white, Style::White.solid(true, 2, accent));
        for mode in [Style::Concept, Style::Diagram, Style::Competition] {
            assert_eq!(mode.solid(false, 1, accent), white);
        }
        assert_eq!(Style::Competition.solid(true, 5, accent), Some(accent));
        assert_eq!(Style::Concept.solid(true, 3, accent), None);
        let colours = (0..6)
            .map(|i| Style::Diagram.solid(true, i, accent).unwrap())
            .collect::<std::collections::HashSet<_>>();
        assert_eq!(colours.len(), 6);
    }
    #[test]
    fn style_roundtrip_and_legacy() {
        let mut v: VisualSettings = serde_json::from_str("{}").unwrap();
        assert_eq!(v.drawing(), Style::Architectural);
        v.style = Style::Competition;
        v.accent = [108, 99, 201];
        v.planting = 3;
        v.furniture = false;
        let restored: VisualSettings =
            serde_json::from_str(&serde_json::to_string(&v).unwrap()).unwrap();
        assert!(restored == v);
        v.enabled = true;
        assert_eq!(v.drawing(), Style::Architectural);
    }
}
