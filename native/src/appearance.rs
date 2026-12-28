use bevy::prelude::Resource;
use bevy_egui::egui::{self, Color32};
use serde::{Deserialize, Serialize};
use std::{io::ErrorKind, path::PathBuf};

const DEFAULT_ACCENT: [u8; 3] = [105, 105, 255];

#[derive(Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
enum Theme {
    #[default]
    Dark,
    Light,
}

#[derive(Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default)]
struct Preferences {
    positions: [Option<[i32; 2]>; 4],
    compact: bool,
    mirror: bool,
    float_tools: bool,
    float_properties: bool,
    theme: Theme,
    accent: [u8; 3],
    #[serde(default)]
    palette_version: u8,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            positions: [None; 4],
            compact: false,
            mirror: false,
            float_tools: false,
            float_properties: false,
            theme: Theme::Light,
            accent: DEFAULT_ACCENT,
            palette_version: 1,
        }
    }
}

#[derive(Default, Resource)]
pub struct Appearance {
    pub open: bool,
    pub palette: crate::design::Palette,
    preferences: Preferences,
    save_pending: bool,
    save_error: Option<String>,
}

fn preferences_path() -> PathBuf {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
        .join(".urbanthat")
        .join("interface.json")
}

impl Preferences {
    fn upgraded(mut self) -> Self {
        if self.palette_version == 0 {
            if self.accent == [39, 196, 168] {
                self.accent = DEFAULT_ACCENT;
            }
            self.palette_version = 1;
        }
        self
    }
}
pub fn medium(size: f32) -> egui::FontId {
    egui::FontId::new(size, egui::FontFamily::Name("medium".into()))
}

impl Appearance {
    pub fn position(&self, index: usize) -> Option<egui::Pos2> {
        self.preferences.positions[index].map(|[x, y]| egui::pos2(x as f32, y as f32))
    }
    pub fn record_panel(&mut self, ctx: &egui::Context, index: usize, rect: Option<egui::Rect>) {
        if let Some(rect) = rect {
            if ctx.input(|i| i.pointer.primary_released()) {
                let pos = Some([rect.left().round() as i32, rect.top().round() as i32]);
                if self.preferences.positions[index] != pos {
                    self.preferences.positions[index] = pos;
                    self.save_pending = true;
                }
            }
        }
    }
    pub fn layout(&self) -> (bool, bool, bool) {
        (
            self.preferences.mirror,
            self.preferences.float_tools,
            self.preferences.float_properties,
        )
    }
    pub fn load() -> Self {
        let preferences = match std::fs::read(preferences_path()) {
            Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or_else(|error| {
                eprintln!("Ошибка настроек интерфейса — {error}");
                Preferences::default()
            }),
            Err(error) if error.kind() == ErrorKind::NotFound => Preferences::default(),
            Err(error) => {
                eprintln!("Не удалось прочитать настройки интерфейса — {error}");
                Preferences::default()
            }
        };
        Self {
            preferences: preferences.upgraded(),
            ..Self::default()
        }
    }

    pub fn apply(&self, ctx: &egui::Context) {
        let dark = self.preferences.theme == Theme::Dark;
        ctx.set_theme(if dark {
            egui::Theme::Dark
        } else {
            egui::Theme::Light
        });
        let mut visuals = if dark {
            egui::Visuals::dark()
        } else {
            egui::Visuals::light()
        };
        let neutral = |light, dark_value| Color32::from_gray(if dark { dark_value } else { light });
        let background = neutral(255, 32);
        let text = neutral(32, 255);
        let [r, g, b] = self.preferences.accent;
        let accent = Color32::from_rgb(r, g, b);
        visuals.override_text_color = Some(text);
        visuals.panel_fill = background;
        visuals.window_fill = background;
        visuals.extreme_bg_color = neutral(246, 24);
        visuals.faint_bg_color = neutral(249, 38);
        visuals.code_bg_color = neutral(246, 40);
        visuals.widgets.inactive.bg_fill = neutral(244, 47);
        visuals.widgets.inactive.weak_bg_fill = visuals.widgets.inactive.bg_fill;
        visuals.widgets.hovered.bg_fill = neutral(232, 58);
        visuals.widgets.hovered.weak_bg_fill = visuals.widgets.hovered.bg_fill;
        visuals.widgets.noninteractive.bg_stroke = egui::Stroke::new(1_f32, neutral(225, 63));
        visuals.window_stroke = visuals.widgets.noninteractive.bg_stroke;
        visuals.window_rounding = egui::Rounding::same(10.);
        // Keep labels neutral and use the exact accent on marks and outlines.
        let tint = |channel: u8| ((u16::from(channel) + 4 * u16::from(background.r())) / 5) as u8;
        visuals.selection.bg_fill = Color32::from_rgb(tint(r), tint(g), tint(b));
        visuals.selection.stroke = egui::Stroke::new(1.5_f32, accent);
        visuals.widgets.active.bg_fill = visuals.selection.bg_fill;
        visuals.widgets.active.weak_bg_fill = visuals.selection.bg_fill;
        visuals.widgets.active.bg_stroke = visuals.selection.stroke;
        visuals.hyperlink_color = neutral(48, 240);
        let mut style = (*ctx.style()).clone();
        visuals.numeric_color_space = style.visuals.numeric_color_space;
        style.visuals = visuals;
        let (gap, padding, height) = if self.preferences.compact {
            (egui::vec2(6., 4.), egui::vec2(6., 4.), 24.)
        } else {
            (egui::vec2(8., 6.), egui::vec2(9., 6.), 28.)
        };
        style.spacing.item_spacing = gap;
        style.spacing.button_padding = padding;
        style.spacing.interact_size.y = height;
        for widget in [
            &mut style.visuals.widgets.inactive,
            &mut style.visuals.widgets.hovered,
            &mut style.visuals.widgets.active,
            &mut style.visuals.widgets.open,
        ] {
            widget.rounding = egui::Rounding::same(5.);
        }
        use egui::{FontId, TextStyle};
        style.text_styles.extend([
            (TextStyle::Body, FontId::proportional(14.)),
            (TextStyle::Button, medium(14.)),
            (TextStyle::Small, FontId::proportional(12.)),
            (TextStyle::Monospace, FontId::monospace(13.)),
            (
                TextStyle::Heading,
                FontId::new(19., egui::FontFamily::Name("semibold".into())),
            ),
        ]);
        ctx.set_style(style);
    }

    pub fn show(&mut self, ctx: &egui::Context) {
        let previous = self.preferences;
        if self.open {
            egui::Window::new("Интерфейс")
                .open(&mut self.open)
                .collapsible(false)
                .resizable(false)
                .default_width(260.0)
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.label("Тема");
                        ui.selectable_value(&mut self.preferences.theme, Theme::Dark, "Графит");
                        ui.selectable_value(&mut self.preferences.theme, Theme::Light, "Белая");
                    });
                    ui.separator();
                    ui.horizontal(|ui| {
                        ui.label("Плотность");
                        ui.selectable_value(&mut self.preferences.compact, false, "Обычная");
                        ui.selectable_value(&mut self.preferences.compact, true, "Компактная");
                    });
                    ui.strong("Панели");
                    ui.checkbox(&mut self.preferences.mirror, "Поменять стороны");
                    ui.checkbox(&mut self.preferences.float_tools, "Плавающие инструменты");
                    ui.checkbox(&mut self.preferences.float_properties, "Плавающий инспектор");
                    if ui.button("Вернуть панели").clicked() {
                        self.preferences.positions = [None; 4];
                        self.preferences.mirror = false;
                        self.preferences.float_tools = false;
                        self.preferences.float_properties = false;
                    }
                    ui.separator();
                    ui.label("Акцентный цвет");
                    ui.spacing_mut().slider_width = 180.0;
                    let [r, g, b] = self.preferences.accent;
                    let mut color = Color32::from_rgb(r, g, b);
                    if egui::color_picker::color_picker_color32(
                        ui,
                        &mut color,
                        egui::color_picker::Alpha::Opaque,
                    ) {
                        self.preferences.accent = [color.r(), color.g(), color.b()];
                    }
                    if ui.button("Сбросить цвет").clicked() {
                        self.preferences.accent = DEFAULT_ACCENT;
                    }
                    if let Some(error) = &self.save_error {
                        ui.colored_label(ui.visuals().error_fg_color, error);
                    }
                });
        }
        if self.preferences != previous {
            self.apply(ctx);
            ctx.request_repaint();
            self.save_pending = true;
        }
        if self.save_pending && !ctx.input(|input| input.pointer.any_down()) {
            self.save_pending = false;
            self.save_error = serde_json::to_vec_pretty(&self.preferences)
                .map_err(|error| error.to_string())
                .and_then(|bytes| crate::asset_pack::atomic(&preferences_path(), &bytes))
                .err()
                .map(|error| format!("Не удалось сохранить настройки интерфейса — {error}"));
            ctx.request_repaint();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn density_migrates_and_round_trips() {
        let mut app = Appearance::default();
        app.preferences = serde_json::from_str(r#"{"mirror":true}"#).unwrap();
        let ctx = egui::Context::default();
        app.apply(&ctx);
        assert_eq!(ctx.style().spacing.interact_size.y, 28.);
        app.preferences.compact = true;
        let json = serde_json::to_string(&app.preferences).unwrap();
        app.preferences = serde_json::from_str(&json).unwrap();
        app.apply(&ctx);
        assert!(app.preferences.mirror);
        assert_eq!(ctx.style().spacing.interact_size.y, 24.);
    }

    #[test]
    fn surfaces_and_accent() {
        let ctx = egui::Context::default();
        let mut app = Appearance::default();
        for (theme, byte) in [(Theme::Light, 255), (Theme::Dark, 32)] {
            app.preferences.theme = theme;
            app.apply(&ctx);
            let style = ctx.style();
            assert_eq!(style.visuals.panel_fill, Color32::from_gray(byte));
            assert_eq!(style.visuals.window_fill, style.visuals.panel_fill);
            assert_eq!(
                style.visuals.selection.stroke.color,
                Color32::from_rgb(105, 105, 255)
            );
        }
    }
    #[test]
    fn legacy_default_and_custom_preferences() {
        let read = |s: &str| {
            serde_json::from_str::<Preferences>(s)
                .unwrap()
                .upgraded()
                .accent
        };
        assert_eq!(read(r#"{"accent":[39,196,168]}"#), DEFAULT_ACCENT);
        assert_eq!(read(r#"{"accent":[47,17,18]}"#), [47, 17, 18]);
        assert_eq!(
            read(r#"{"accent":[39,196,168],"palette_version":1}"#),
            [39, 196, 168]
        );
    }
}
