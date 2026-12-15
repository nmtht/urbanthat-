//! Task-oriented navigation and project summaries. Only the model is persisted.
use super::*;
use egui::{vec2, Color32 as Ink, Stroke};
#[derive(Default, Clone, Copy, PartialEq, Eq, Debug)]
pub enum Desk {
    #[default]
    Site,
    Streets,
    Zones,
    Architecture,
    Map,
    Analytics,
}
use Desk::*;
const COLORS: [Ink; 6] = [
    Ink::from_rgb(91, 183, 158),
    Ink::from_rgb(107, 162, 226),
    Ink::from_rgb(231, 171, 94),
    Ink::from_rgb(217, 118, 146),
    Ink::from_rgb(160, 139, 220),
    Ink::from_rgb(92, 185, 198),
];
impl Desk {
    pub fn title(self) -> &'static str {
        match self {
            Site => "Site",
            Streets => "Streets",
            Zones => "Zoning",
            Architecture => "Architecture",
            Map => "Master plan",
            Analytics => "Analytics",
        }
    }
    pub fn navigation(self, ui: &mut egui::Ui) -> Option<Self> {
        let mut next = None;
        for d in [Site, Streets, Zones, Architecture, Map, Analytics] {
            let (r, response) =
                ui.allocate_exact_size(vec2(ui.available_width(), 33.), egui::Sense::click());
            let paint = ui.painter();
            if self == d || response.hovered() {
                paint.rect_filled(
                    r,
                    6.,
                    if self == d {
                        ui.visuals().selection.bg_fill
                    } else {
                        ui.visuals().widgets.hovered.weak_bg_fill
                    },
                );
            }
            let mut ink = COLORS[d as usize];
            if !ui.visuals().dark_mode {
                ink = ink.gamma_multiply(0.7);
            }
            let at = |x: f32, y: f32| r.left_center() + vec2(19. + x, y);
            let line = |x, y, u, v| {
                paint.line_segment([at(x, y), at(u, v)], Stroke::new(1.7_f32, ink));
            };
            match d {
                Site => {
                    for y in [-5., 0., 5.] {
                        line(-8., y + 2., 0., y - 2.);
                        line(0., y - 2., 8., y + 1.);
                    }
                }
                Streets => {
                    for x in [-6., 6.] {
                        line(x - 1., 8., x + 1., -8.);
                    }
                    for y in [-6., 0., 6.] {
                        line(0., y - 1., 0., y + 1.);
                    }
                }
                Zones => {
                    for x in [-7., 2.] {
                        for y in [-7., 2.] {
                            paint.rect_filled(
                                egui::Rect::from_min_size(at(x, y), vec2(6., 6.)),
                                1.,
                                ink,
                            );
                        }
                    }
                }
                Architecture => {
                    line(-7., 7., -7., -3.);
                    line(-7., -3., 2., -8.);
                    line(2., -8., 7., -4.);
                    line(7., -4., 7., 7.);
                    line(2., -8., 2., 7.);
                    line(-7., 7., 7., 7.);
                }
                Map => {
                    for x in [-8., -3., 2., 7.] {
                        line(x, -6., x, 6.);
                        if x < 7. {
                            line(x, -6., x + 5., -3.);
                            line(x, 3., x + 5., 6.);
                        }
                    }
                }
                Analytics => {
                    for (x, h) in [(-6., 6.), (0., 15.), (6., 10.)] {
                        paint.rect_filled(
                            egui::Rect::from_min_size(at(x - 2., 7. - h), vec2(4., h)),
                            1.,
                            ink,
                        );
                    }
                }
            }
            paint.text(
                at(20., 0.),
                egui::Align2::LEFT_CENTER,
                d.title(),
                egui::FontId::proportional(14.),
                ui.visuals().text_color(),
            );
            if response.clicked() {
                next = Some(d);
            }
        }
        next
    }
}
impl Planning {
    // Auto LOD must never cancel a partially drawn feature.
    pub fn hold_scale(&self, streets: &StreetEditor, lock: Option<Scale>) -> bool {
        lock.is_none()
            && (!self.draft.is_empty() || self.drag.is_some() || !streets.draft.is_empty())
    }
    pub fn enter(&mut self, streets: &mut StreetEditor, d: Desk) {
        self.set_tool(PlanTool::Select);
        self.draft.clear();
        self.drag = None;
        self.pick_parking_entrance = None;
        streets.cancel_edit();

        self.stats_open = false;
        self.stats_filter = 0;
        self.stats_tab = match d {
            Streets => 0,
            Architecture => 2,
            _ => 1,
        };
    }
    pub fn kind_matches(&self, d: Desk) -> bool {
        matches!(
            (d, self.selected),
            (Site | Map | Analytics, _)
                | (
                    Streets,
                    Some(Pick::Street(_) | Pick::Structure(_) | Pick::Stop(_) | Pick::Parking(_))
                )
                | (Zones, Some(Pick::Zone(_) | Pick::Boundary))
                | (Architecture, Some(Pick::Building(_)))
        )
    }
    pub fn summary(&mut self, ui: &mut egui::Ui, d: Desk) {
        let zones = &self.metrics.zones;
        let area = zones.iter().map(|z| z.gross).sum::<f64>();
        let floor = zones.iter().map(|z| z.floor).sum::<f64>();
        let (value, sub) = match d {
            Streets => (
                format!("{:.2} km", self.mobility_cache[0] / 1000.),
                format!("Centerline · {} stops", self.metrics.stops),
            ),
            Architecture => (
                format!("{floor:.0} m²"),
                format!(
                    "Floor area · {} buildings",
                    zones.iter().map(|z| z.buildings).sum::<usize>()
                ),
            ),
            _ => (
                format!("{:.2} ha", area / 10000.),
                format!("Gross · {} zones", zones.len()),
            ),
        };
        ui.add_space(10.);
        ui.separator();
        ui.small("PROJECT TOTALS");
        ui.label(egui::RichText::new(value).size(23.).strong());
        ui.small(sub);
        if ui
            .selectable_label(self.stats_open, "Charts & breakdown")
            .clicked()
        {
            self.stats_open = !self.stats_open;
        }
    }
    pub fn browse(&mut self, ui: &mut egui::Ui, d: Desk, streets: &StreetEditor) {
        let count = match d {
            Architecture => self.buildings.len(),
            Zones => self.zones.len(),
            Streets => streets.streets.len(),
            _ => return,
        };
        if count == 0 {
            ui.label(match d {
                Architecture => "Generate a zone or import buildings in Site.",
                Streets => "Draw a street to define its cross section.",
                _ => "Draw a zone to generate a block.",
            });
            return;
        }
        ui.small(format!("{} OBJECTS", count));
        egui::ScrollArea::vertical()
            .id_salt("inventory")
            .max_height(310.)
            .show_rows(ui, 28., count, |ui, range| {
                for i in range {
                    let (p, label) = match d {
                        Architecture => {
                            let b = &self.buildings[i];
                            (
                                Pick::Building(b.key),
                                format!(
                                    "{} {:06x}   /   {} floors",
                                    if b.imported { "Existing" } else { "Building" },
                                    b.key & 0xffffff,
                                    b.count
                                ),
                            )
                        }
                        Zones => {
                            let z = &self.zones[i];
                            (
                                Pick::Zone(i),
                                format!(
                                    "{:02}   {}   {}",
                                    i + 1,
                                    z.spec.use_type.name(),
                                    z.spec.caption
                                ),
                            )
                        }
                        _ => (Pick::Street(i), streets.streets[i].name.clone()),
                    };
                    if ui.button(label).clicked() {
                        self.selected = Some(p);
                        self.multi.clear();
                        self.drag = None;
                    }
                }
            });
    }
}
pub(super) fn chart(ui: &mut egui::Ui, rows: &[(&str, f64)], unit: &str) {
    let max = rows.iter().map(|r| r.1).fold(0., f64::max);
    if max <= 0. {
        ui.weak("No quantities in this scope");
        return;
    }
    for (i, &(name, val)) in rows.iter().enumerate() {
        ui.horizontal(|ui| {
            ui.label(name);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.monospace(format!("{val:.2} {unit}"));
            });
        });
        let (mut r, response) =
            ui.allocate_exact_size(vec2(ui.available_width(), 6.), egui::Sense::hover());
        ui.painter()
            .rect_filled(r, 3., ui.visuals().extreme_bg_color);
        r.set_width(r.width() * (val / max) as f32);
        if val > 0. {
            ui.painter().rect_filled(r, 3., COLORS[i % 6]);
        }
        response.on_hover_text(format!("{name} · {val:.3} {unit}"));
    }
}
pub(super) fn floor_mix(ui: &mut egui::Ui, f: [f64; 6]) {
    let total: f64 = f.iter().sum();
    ui.strong("Generated floor area");
    if total <= 0. {
        ui.weak("No generated floor area");
        return;
    }
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 146.), egui::Sense::hover());
    let mut start = -std::f32::consts::FRAC_PI_2;
    for (i, &value) in f.iter().enumerate() {
        if value <= 0. {
            continue;
        }
        let delta = std::f32::consts::TAU * (value / total) as f32;
        let points = (0..=96)
            .map(|k| r.center() + egui::Vec2::angled(start + delta * k as f32 / 96.) * 59.)
            .collect();
        ui.painter()
            .add(egui::Shape::line(points, Stroke::new(15_f32, COLORS[i])));
        start += delta;
    }
    ui.painter().text(
        r.center(),
        egui::Align2::CENTER_CENTER,
        format!("{total:.0} m²"),
        egui::FontId::proportional(14.),
        ui.visuals().text_color(),
    );
    chart(
        ui,
        &[
            ("Residential", f[0]),
            ("Commercial", f[1]),
            ("Office", f[2]),
            ("Mixed", f[3]),
            ("Public", f[4]),
            ("Technical", f[5]),
        ],
        "m²",
    );
}

impl Planning {
    pub fn overview(&self, ui: &mut egui::Ui) {
        let zones = &self.metrics.zones;
        let floor: f64 = zones.iter().map(|z| z.floor).sum();
        let gross: f64 = zones.iter().map(|z| z.gross).sum();
        let net: f64 = zones.iter().map(|z| z.net).sum();
        let green: f64 = zones.iter().map(|z| z.green).sum();
        ui.add_space(12.);
        ui.separator();
        ui.small("ALL ZONES");
        for (i, (label, value)) in [
            ("Gross area", format!("{:.2} ha", gross / 10000.)),
            ("Floor area", format!("{floor:.0} m²")),
            (
                "Built FAR",
                if gross > 0. {
                    format!("{:.2}", floor / gross)
                } else {
                    "—".into()
                },
            ),
            (
                "Green / net",
                if net > 0. {
                    format!("{:.1} %", green * 100. / net)
                } else {
                    "—".into()
                },
            ),
        ]
        .into_iter()
        .enumerate()
        {
            egui::Frame::none()
                .fill(ui.visuals().widgets.inactive.bg_fill)
                .rounding(6.)
                .inner_margin(9.)
                .show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.horizontal(|ui| {
                        let (r, _) = ui.allocate_exact_size(vec2(7., 7.), egui::Sense::hover());
                        ui.painter()
                            .circle_filled(r.center(), 3.5, COLORS[[2, 3, 4, 0][i]]);
                        ui.small(label);
                    });
                    ui.label(egui::RichText::new(value).size(19.).strong());
                });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn changing_workspaces_cancels_drafts_preserves_model_and_selection() {
        let mut p = Planning::default();
        let mut streets = StreetEditor::default();
        seed_atlas(&mut p, &mut streets);
        let ids = p.snapshot().object_ids();
        p.selected = Some(Pick::Zone(0));
        p.draft.push(Vec2::X);
        p.drag = Some((0, vec![Vec2::Y]));
        streets.set_tool(Tool::Curve);
        streets.draft.push(Vec2::ZERO);
        assert!(p.hold_scale(&streets, None));
        assert!(!p.hold_scale(&streets, Some(Scale::Plan)));
        p.enter(&mut streets, Architecture);
        assert!(!p.hold_scale(&streets, None));
        assert!(p.drag.is_none() && p.draft.is_empty() && streets.draft.is_empty());
        assert!(streets.tool == Tool::Select && p.tool == PlanTool::Select);
        assert!(!p.kind_matches(Architecture));
        assert_eq!(p.stats_tab, 2);
        p.enter(&mut streets, Streets);
        assert_eq!(p.stats_tab, 0);
        p.enter(&mut streets, Zones);
        assert_eq!(p.stats_tab, 1);
        assert!(p.kind_matches(Zones));
        assert_eq!(ids, p.snapshot().object_ids());
    }
    #[test]
    fn reports_render_with_empty_and_nonempty_data() {
        let ctx = egui::Context::default();
        let mut p = Planning::default();
        let streets = StreetEditor::default();
        for n in [0., 100.] {
            p.metrics.floor_uses = [n; 6];
            let _ = ctx.run(Default::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    p.overview(ui);
                    for i in 0..3 {
                        p.stats_tab = i;
                        statistics(ui, &mut p, &streets);
                    }
                });
            });
        }
    }
}
