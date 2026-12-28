use super::*;

#[derive(serde::Serialize, serde::Deserialize, Default, PartialEq, Eq, Clone, Copy)]
pub enum Theme {
    #[default]
    Land,
    Figure,
    Density,
    Green,
}
use Theme::*;
const FAR: [Ink; 4] = [
    Ink::from_rgb(240, 232, 224),
    Ink::from_rgb(241, 195, 152),
    Ink::from_rgb(226, 133, 117),
    Ink::from_rgb(172, 73, 112),
];
const GREEN: [Ink; 4] = [
    Ink::from_rgb(243, 230, 202),
    Ink::from_rgb(205, 226, 169),
    Ink::from_rgb(133, 201, 156),
    Ink::from_rgb(54, 150, 129),
];
const EMPTY: Ink = Ink::from_gray(223);
impl Theme {
    pub(super) fn title(self) -> &'static str {
        match self {
            Land => "Использование",
            Figure => "Фигура и фон",
            Density => "Плотность застройки",
            Green => "Доля озеленения",
        }
    }
    fn value(self, m: &ZoneMetrics) -> Option<f64> {
        let (a, b) = match self {
            Density => (m.floor, m.gross),
            Green => (m.green * 100., m.net),
            _ => return None,
        };
        (b > 0.01).then(|| a / b).filter(|x| x.is_finite())
    }
    fn classes(self) -> ([f64; 3], [Ink; 4], [&'static str; 4]) {
        match self {
            Green => (
                [15., 30., 50.],
                GREEN,
                ["< 15%", "15–<30%", "30–<50%", "≥ 50%"],
            ),
            _ => (
                [1., 2., 4.],
                FAR,
                ["< 1.0", "1.0–<2.0", "2.0–<4.0", "≥ 4.0"],
            ),
        }
    }
    pub(super) fn zone(self, ink: Ink, m: Option<&ZoneMetrics>) -> Ink {
        match self {
            Land => ink,
            Figure => PAPER,
            _ => {
                let (breaks, colors, _) = self.classes();
                m.and_then(|m| self.value(m))
                    .map_or(EMPTY, |x| colors[breaks.partition_point(|b| *b <= x)])
            }
        }
    }
    pub(super) fn legend(self) -> Vec<(&'static str, Ink)> {
        let (_, colors, labels) = self.classes();
        labels
            .into_iter()
            .zip(colors)
            .chain([("Нет данных", EMPTY)])
            .collect()
    }
}

#[derive(Clone, serde::Serialize, serde::Deserialize, Default)]
pub struct MapStyle {
    pub theme: Theme,
    pub hide_icons: bool,
    pub hide_names: bool,
    pub hide_roads: bool,
}
impl MapStyle {
    pub fn controls(&mut self, ui: &mut egui::Ui) {
        for &cmd in crate::design::COMMANDS {
            if let crate::design::Action::Layer(t) = cmd.0 {
                if crate::design::button(ui, cmd, self.theme == t).clicked() {
                    self.theme = t;
                }
            }
        }
        ui.separator();
        for (off, name) in [
            (&mut self.hide_names, "Подписи зон"),
            (&mut self.hide_roads, "Названия улиц"),
            (&mut self.hide_icons, "Символы"),
        ] {
            let mut on = !*off;
            if ui.checkbox(&mut on, name).changed() {
                *off = !on;
            }
        }
    }
}

pub(super) struct Labels<'a> {
    pub paint: &'a egui::Painter,
    pub taken: Vec<egui::Rect>,
}
impl Labels<'_> {
    pub fn reserve(&mut self, r: egui::Rect) -> bool {
        if !self.paint.clip_rect().contains_rect(r) || self.taken.iter().any(|b| b.intersects(r)) {
            return false;
        }
        self.taken.push(r);
        true
    }
    pub fn label(&mut self, p: Pos2, text: String, road: bool) {
        if text.trim().is_empty() {
            return;
        }
        let font = egui::FontId::proportional(if road { 11. } else { 12. });
        let g = self
            .paint
            .layout_no_wrap(text, font, if road { Ink::from_gray(85) } else { INK });
        let rect = egui::Rect::from_center_size(p, g.size());
        if self.reserve(rect.expand2(egui::vec2(6., 4.))) {
            self.paint.rect_filled(
                rect.expand2(egui::vec2(4., 1.)),
                3.,
                Ink::from_white_alpha(239),
            );
            self.paint.galley(rect.min, g, INK);
        }
    }
    pub fn zone(&mut self, p: Pos2, spec: &ZoneSpec, style: &MapStyle, m: Option<&ZoneMetrics>) {
        let icon = !style.hide_icons
            && style.theme == Land
            && matches!(spec.use_type, LandUse::Park | LandUse::Public);
        if icon && self.reserve(egui::Rect::from_center_size(p, egui::Vec2::splat(26.))) {
            pictogram(self.paint, p, spec.use_type);
        }
        if style.hide_names {
            return;
        }
        let text = match style.theme {
            Density | Green => m
                .and_then(|v| style.theme.value(v))
                .map(|x| {
                    if style.theme == Green {
                        format!("{x:.0}%")
                    } else {
                        format!("{x:.2}")
                    }
                })
                .unwrap_or_else(|| "n/a".into()),
            _ if !spec.caption.trim().is_empty() => spec.caption.clone(),
            _ => return,
        };
        self.label(p + egui::vec2(0., if icon { 29. } else { 0. }), text, false);
    }
    pub fn transit(&mut self, p: Pos2, mode: u8) {
        if !self.reserve(egui::Rect::from_center_size(p, egui::Vec2::splat(21.))) {
            return;
        }
        self.paint.circle_filled(p, 10., Ink::WHITE);
        self.paint.circle_filled(p, 8.5, ACCENT);
        let at = |x, y| p + egui::vec2(x, y);
        let stroke = Stroke::new(1.2_f32, Ink::WHITE);
        self.paint.rect_filled(
            egui::Rect::from_two_pos(at(-4., -5.), at(4., 3.)),
            2.,
            Ink::WHITE,
        );
        self.paint.rect_filled(
            egui::Rect::from_two_pos(at(-3., -3.), at(3., 0.)),
            1.,
            ACCENT,
        );
        for x in [-2.5, 2.5] {
            self.paint.line_segment(
                [at(x, 3.), at(if mode >= 2 { x * 1.6 } else { x }, 5.)],
                stroke,
            );
        }
        if mode == 1 || mode == 3 {
            self.paint
                .line_segment([at(-2., 1.5), at(2., 1.5)], Stroke::new(1_f32, ACCENT));
        }
    }
}
#[test]
fn classes_distinguish_zero_missing_and_breaks() {
    let mut m = ZoneMetrics::default();
    assert_eq!(Green.zone(INK, Some(&m)), EMPTY);
    m.net = 100.;
    m.gross = 200.;
    assert_eq!(Green.zone(INK, Some(&m)), GREEN[0]);
    m.green = 30.;
    m.floor = 400.;
    assert_eq!(Green.zone(INK, Some(&m)), GREEN[2]);
    assert_eq!(Density.zone(INK, Some(&m)), FAR[2]);
    assert_eq!(Density.legend()[2].1, FAR[2]);
}
