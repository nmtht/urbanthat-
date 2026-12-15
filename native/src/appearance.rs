use bevy::prelude::Resource;
use bevy_egui::egui::{self, Color32};
use serde::{Deserialize, Serialize};
use std::{io::ErrorKind, path::PathBuf};

const DEFAULT_ACCENT: [u8; 3] = [39, 196, 168];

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
    mirror: bool,
    float_tools: bool,
    float_properties: bool,
    theme: Theme,
    accent: [u8; 3],
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            positions: [None; 4],
            mirror: false,
            float_tools: false,
            float_properties: false,
            theme: Theme::Light,
            accent: DEFAULT_ACCENT,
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
                eprintln!("Invalid interface settings: {error}");
                Preferences::default()
            }),
            Err(error) if error.kind() == ErrorKind::NotFound => Preferences::default(),
            Err(error) => {
                eprintln!("Could not read interface settings: {error}");
                Preferences::default()
            }
        };
        Self {
            preferences,
            ..Self::default()
        }
    }

    pub fn apply(&self, ctx: &egui::Context) {
        let (theme, mut visuals, background, text, selection_base) = match self.preferences.theme {
            Theme::Dark => (
                egui::Theme::Dark,
                egui::Visuals::dark(),
                Color32::from_rgb(24, 31, 39),
                Color32::from_rgb(229, 237, 244),
                48,
            ),
            Theme::Light => (
                egui::Theme::Light,
                egui::Visuals::light(),
                Color32::from_rgb(249, 248, 244),
                Color32::from_rgb(37, 45, 50),
                208,
            ),
        };
        ctx.set_theme(theme);
        visuals.override_text_color = Some(text);
        visuals.panel_fill = background;
        visuals.window_fill = background;
        let dark = theme == egui::Theme::Dark;
        visuals.extreme_bg_color = if dark {
            Color32::from_rgb(14, 20, 27)
        } else {
            Color32::WHITE
        };
        visuals.widgets.inactive.bg_fill = if dark {
            Color32::from_rgb(40, 51, 63)
        } else {
            Color32::from_rgb(235, 235, 229)
        };
        visuals.widgets.inactive.weak_bg_fill = visuals.widgets.inactive.bg_fill;
        visuals.widgets.hovered.weak_bg_fill = if dark {
            Color32::from_rgb(53, 72, 85)
        } else {
            Color32::from_rgb(217, 229, 224)
        };
        if !dark {
            visuals.window_fill = Color32::from_rgb(255, 254, 250);
            visuals.widgets.noninteractive.bg_stroke =
                egui::Stroke::new(1_f32, Color32::from_rgb(214, 216, 210));
            visuals.window_stroke = visuals.widgets.noninteractive.bg_stroke;
            visuals.hyperlink_color = Color32::from_rgb(16, 101, 110);
            visuals.widgets.active.bg_fill = Color32::from_rgb(194, 221, 210);
        }
        visuals.window_rounding = egui::Rounding::same(10.);
        visuals.faint_bg_color =
            Color32::from_gray(if theme == egui::Theme::Dark { 15 } else { 243 });
        // Tint the selection so the theme's text stays legible at either end of the RGB range.
        let [r, g, b] = self
            .preferences
            .accent
            .map(|channel| ((2 * selection_base + u16::from(channel)) / 3) as u8);
        visuals.selection.bg_fill = Color32::from_rgb(r, g, b);
        visuals.selection.stroke = egui::Stroke::new(1.0_f32, text);

        let mut style = (*ctx.style()).clone();
        visuals.numeric_color_space = style.visuals.numeric_color_space;
        style.visuals = visuals;
        style.spacing.item_spacing = egui::vec2(8.0, 6.0);
        style.spacing.button_padding = egui::vec2(9.0, 6.0);
        style.spacing.interact_size.y = 28.0;
        for (text_style, size) in [
            (egui::TextStyle::Body, 13.0),
            (egui::TextStyle::Button, 13.0),
            (egui::TextStyle::Small, 11.0),
            (egui::TextStyle::Heading, 19.0),
        ] {
            style
                .text_styles
                .insert(text_style, egui::FontId::proportional(size));
        }
        ctx.set_style(style);
    }

    pub fn show(&mut self, ctx: &egui::Context) {
        let previous = self.preferences;
        if self.open {
            egui::Window::new("Interface")
                .open(&mut self.open)
                .collapsible(false)
                .resizable(false)
                .default_width(260.0)
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.label("Theme");
                        ui.selectable_value(&mut self.preferences.theme, Theme::Dark, "Dark");
                        ui.selectable_value(&mut self.preferences.theme, Theme::Light, "Paper");
                    });
                    ui.separator();
                    ui.strong("Panel layout");
                    ui.checkbox(&mut self.preferences.mirror, "Swap dock sides");
                    ui.checkbox(&mut self.preferences.float_tools, "Floating tools");
                    ui.checkbox(&mut self.preferences.float_properties, "Floating inspector");
                    if ui.button("Restore docks").clicked() {
                        self.preferences.positions = [None; 4];
                        self.preferences.mirror = false;
                        self.preferences.float_tools = false;
                        self.preferences.float_properties = false;
                    }
                    ui.separator();
                    ui.label("Accent color");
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
                    if ui.button("Reset accent").clicked() {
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
                .map(|error| format!("Could not save interface settings: {error}"));
            ctx.request_repaint();
        }
    }
}
