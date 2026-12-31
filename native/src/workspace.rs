//! Task-oriented navigation and project summaries. Only the model is persisted.
use super::*;
use egui::{vec2, Color32 as Ink, Stroke};
#[derive(serde::Serialize, serde::Deserialize, Default, Clone, Copy, PartialEq, Eq, Debug)]
pub enum Desk {
    #[default]
    Site,
    Streets,
    Zones,
    Architecture,
    Map,
    Analytics,
    Territory,
    Simulation,
}
use Desk::*;
const COLORS: [Ink; 7] = [
    Ink::from_rgb(91, 183, 158),
    Ink::from_rgb(107, 162, 226),
    Ink::from_rgb(231, 171, 94),
    Ink::from_rgb(217, 118, 146),
    Ink::from_rgb(160, 139, 220),
    Ink::from_rgb(92, 185, 198),
    Ink::from_rgb(105,105,255),
];
impl Desk {
    pub fn title(self) -> &'static str {
        match self {
            Site => "Участок",
            Streets => "Улицы",
            Zones => "Зонирование",
            Architecture => "Архитектура",
            Map => "Мастер-планирование",
            Analytics => "Аналитика",
            Territory => "Территориальное планирование",
            Simulation => "Симуляция",
        }
    }
    pub fn navigation(self, ui: &mut egui::Ui) -> Option<Self> {
        let mut next = None;
        for &cmd in crate::design::COMMANDS {
            if let crate::design::Action::Go(d) = cmd.0 {
                if crate::design::button(ui, cmd, d == self).clicked() {
                    next = Some(d);
                }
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
            (Site | Map | Analytics | Territory, _)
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
        let (value, sub) = match d {
            Streets => (
                format!("{:.2} км", self.mobility_cache[0] / 1000.),
                format!("Оси · остановок {}", self.metrics.stops),
            ),
            Architecture => (
                format!("{:.0} м²",self.buildings.iter().map(|b|b.footprint.unsigned_area()*b.count as f64).sum::<f64>()),
                format!("Схематическая площадь этажей · зданий {}",self.buildings.len()),
            ),
            _ => (
                format!("{:.2} га", area / 10000.),
                format!("Брутто · зон {}", zones.len()),
            ),
        };
        ui.add_space(10.);
        ui.separator();
        ui.small("ИТОГИ ПРОЕКТА");
        ui.label(egui::RichText::new(value).font(crate::appearance::medium(24.)));
        ui.small(sub);
        if ui
            .selectable_label(self.stats_open, "Графики и состав")
            .clicked()
        {
            self.stats_open = !self.stats_open;
        }
    }
    pub fn browse(&mut self, ui: &mut egui::Ui, d: Desk, streets: &StreetEditor) {
        let filtered=if d==Architecture {
            ui.add(egui::TextEdit::singleline(&mut self.building_query).hint_text("Найти по названию, ID или источнику"));
            let q=self.building_query.trim().to_lowercase();
            self.buildings.iter().enumerate().filter(|(_,b)|q.is_empty()||format!("{:06x}",b.key&0xffffff).contains(&q)||self.building_ids.get(&b.key).is_some_and(|id|id.to_string().contains(&q))||b.source.as_ref().is_some_and(|s|s.reference.to_lowercase().contains(&q)||s.attributes.get("name").is_some_and(|n|n.to_lowercase().contains(&q)))).map(|(i,_)|i).collect::<Vec<_>>()
        }else{vec![]};
        let count = match d {
            Architecture => filtered.len(),
            Zones => self.zones.len(),
            Streets => streets.streets.len()+self.structures.len(),
            _ => return,
        };
        if count == 0 {
            ui.label(match d {
                Architecture if !self.building_query.trim().is_empty()=>"Нет зданий по запросу.",
                Architecture => "Начертите независимое здание или импортируйте существующие.",
                Streets => "Начертите улицу для настройки профиля.",
                _ => "Начертите зону для генерации квартала.",
            });
            return;
        }
        ui.small(format!("ОБЪЕКТОВ {}", count));
        egui::ScrollArea::vertical()
            .id_salt("inventory")
            .max_height(310.)
            .show_rows(ui, 28., count, |ui, range| {
                for i in range {
                    let (p, label) = match d {
                        Architecture => {
                            let b = &self.buildings[filtered[i]];
                            (
                                Pick::Building(b.key),
                                format!(
                                    "{} {:06x} / модель: {} эт.",
                                    b.source.as_ref().and_then(|s|s.attributes.get("name")).map(String::as_str).filter(|n|!n.is_empty()).unwrap_or(if b.imported { "Существующая архитектура" } else { "Проектное здание" }),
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
                        Streets if i>=streets.streets.len()=>{
                            let j=i-streets.streets.len();
                            let s=&self.structures[j];
                            let label=match s.kind{PlanTool::Tunnel=>"Тоннель",PlanTool::Viaduct=>"Виадук",_=>"Мост"};
                            (Pick::Structure(j),format!("{} {} · {:.0} м",label,j+1,s.a.distance(s.b)))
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
        ui.weak("Нет данных в границах");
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
    ui.strong("Площадь созданных этажей");
    if total <= 0. {
        ui.weak("Нет созданных этажей");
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
        format!("{total:.0} м²"),
        egui::FontId::proportional(14.),
        ui.visuals().text_color(),
    );
    chart(
        ui,
        &[
            ("Жильё", f[0]),
            ("Коммерческая", f[1]),
            ("Офисы", f[2]),
            ("Смешанное", f[3]),
            ("Общественные", f[4]),
            ("Технические", f[5]),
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
        ui.small("ВСЕ ЗОНЫ");
        for (i, (label, value)) in [
            ("Площадь брутто", format!("{:.2} га", gross / 10000.)),
            ("Площадь этажей", format!("{floor:.0} м²")),
            (
                "Плотность застройки",
                if gross > 0. {
                    format!("{:.2}", floor / gross)
                } else {
                    "—".into()
                },
            ),
            (
                "Озеленение / нетто",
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
                    ui.label(egui::RichText::new(value).font(crate::appearance::medium(19.)));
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
        crate::editor::configure_workspace_fonts(&ctx);
        Appearance::default().apply(&ctx);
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
