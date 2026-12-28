use super::{GradeMode as G, MapTheme as M, WalkTool as W};
// Shared vector commands, command search and interactive design controls.
use super::{facade, BuildingSpec, Desk, Morphology, PlanTool, Tool, ZoneSpec};
use bevy_egui::egui::{self, pos2, vec2, Align2, Color32 as Ink, FontId, Rect, Sense, Stroke, Ui};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Go(Desk),
    Brush(G),
    Walk(W),
    Layer(M),
    Plan(PlanTool),
    Road(Tool),
    Fire,
    Import,
    Grade,
    Materials,
    Light,
    Access,
    Report(u8),
    Settings,
    Remove,
}
use Action::*;
use Desk::*;
#[derive(Clone, Copy)]
pub struct Command(pub Action, pub &'static str, pub &'static str);
pub const COMMANDS: &[Command] = &[
    Command(Go(Site), "Site", "участок"),
    Command(Go(Streets), "Streets", "удс дороги"),
    Command(
        Go(Zones),
        "Zoning",
        "зонирование морфология morphology landscape",
    ),
    Command(
        Go(Architecture),
        "Architecture",
        "архитектура фасад facade massing roof",
    ),
    Command(Go(Territory), "Territory", "территория район gis"),
    Command(Go(Map), "Master plan", "карта генплан cartography"),
    Command(Go(Analytics), "Analytics", "аналитика статистика"),
    Command(Plan(PlanTool::Select), "Select", "выбрать V"),
    Command(Plan(PlanTool::Vertex), "Edit vertices", "вершины M"),
    Command(Remove, "Delete selection", "удалить"),
    Command(Import, "Import map", "импорт osm"),
    Command(Grade, "Terrain & grade", "рельеф"),
    Command(Plan(PlanTool::Boundary), "Project boundary", "граница"),
    Command(Plan(PlanTool::Zone), "Draw zone", "зона"),
    Command(Road(Tool::Line), "Road · straight", "прямая R bridge viaduct tunnel мост эстакада тоннель"),
    Command(Road(Tool::Curve), "Curve", "кривая C"),
    Command(Road(Tool::Freehand), "Freehand", "эскиз F"),
    Command(Plan(PlanTool::Junction), "Junctions", "перекресток"),
    Command(Road(Tool::Ramp), "At-grade ramp", "съезд"),
    Command(Fire, "Fire access road", "пожарный"),
    Command(Plan(PlanTool::Stop), "Transit stop", "остановка"),
    Command(Plan(PlanTool::Parking), "Surface parking", "парковка"),
    Command(Materials, "Materials", "материалы"),
    Command(Light, "Lighting & shadows", "свет тени"),
    Command(Access, "Pedestrian access", "доступность маршруты"),
    Command(Report(3), "Accessibility", "доступность изохроны"),
    Command(Report(4), "Connectivity", "связность тупики"),
    Command(Report(5), "Routes", "маршруты"),
    Command(Report(6), "Public transport", "остановки пересадки"),
    Command(Report(7), "Traffic", "трафик нагрузка"),
    Command(Report(0), "Network metrics", "удс статистика"),
    Command(Report(1), "Land balance", "баланс"),
    Command(Report(2), "Floor area", "площади"),
    Command(Brush(G::Off), "Brush off", "рельеф выключить"),
    Command(Brush(G::Raise), "Raise", "рельеф поднять"),
    Command(Brush(G::Lower), "Lower", "рельеф опустить"),
    Command(Brush(G::Smooth), "Smooth", "рельеф сгладить"),
    Command(Brush(G::Level), "Level", "рельеф выровнять"),
    Command(Walk(W::Start), "A · Start", "access начало"),
    Command(Walk(W::End), "B · End", "access конец"),
    Command(Walk(W::Passage), "Passage", "access проход"),
    Command(Walk(W::Barrier), "Barrier", "access барьер"),
    Command(Walk(W::Door), "Entrance", "access вход"),
    Command(Walk(W::Inspect), "Inspect", "access потоки"),
    Command(Layer(M::Land), "Land use", "карта назначение"),
    Command(Layer(M::Figure), "Figure / ground", "карта фигура фон"),
    Command(Layer(M::Density), "Built FAR", "карта плотность"),
    Command(Layer(M::Green), "Green / net area", "карта озеленение"),
    Command(Settings, "Interface", "тема панели theme panels layout"),
];
impl Action {
    pub fn territory_tool(self) -> bool {
        matches!(self, Road(Tool::Line | Tool::Curve | Tool::Freehand)
            | Plan(PlanTool::Select | PlanTool::Vertex | PlanTool::Boundary | PlanTool::Zone
                | PlanTool::Parking | PlanTool::Stop | PlanTool::Bridge | PlanTool::Tunnel | PlanTool::Viaduct)
            | Remove)
    }
    pub fn target(self, current: Desk) -> Desk {
        if current == Territory && self.territory_tool() { return Territory; }
        match self {
            Go(d) => d,
            Import | Grade | Brush(_) => Site,
            Plan(PlanTool::Zone) => Zones,
            Report(_) => Analytics,
            Access | Walk(_) | Layer(_) => Map,
            Plan(PlanTool::Boundary) if !matches!(current, Site | Map | Zones) => Site,
            Plan(PlanTool::Vertex) if matches!(current, Architecture | Analytics | Territory) => Site,
            Plan(PlanTool::Select) if matches!(current, Analytics | Territory) => Site,
            Plan(PlanTool::Select | PlanTool::Vertex | PlanTool::Boundary)
            | Remove
            | Materials
            | Light
            | Settings => current,
            _ => Streets,
        }
    }
    pub fn visible(self, d: Desk) -> bool {
        match self {
            Go(_) | Settings | Brush(_) | Walk(_) | Layer(_) | Access => false,
            Materials | Light => d == Architecture,
            Report(_) => d == Analytics,
            _ => d != Analytics && self.target(d) == d,
        }
    }
}
// Each chain is a continuous stroke on a 16-unit square.
fn glyph(a: Action) -> &'static [&'static [(i8, i8)]] {
    use PlanTool as P;
    match a {
        Brush(G::Off) => &[&[(2, 2), (14, 14)], &[(14, 2), (2, 14)]],
        Brush(G::Raise) => &[&[(2, 9), (8, 3), (14, 9)], &[(8, 3), (8, 15)]],
        Brush(G::Lower) => &[&[(2, 7), (8, 13), (14, 7)], &[(8, 13), (8, 1)]],
        Brush(G::Level) => &[&[(1, 6), (15, 6)], &[(1, 10), (15, 10)]],
        Brush(G::Smooth) => &[&[(1, 10), (4, 6), (7, 6), (10, 10), (13, 10), (15, 7)]],
        Walk(W::Start) => &[&[(2, 14), (2, 1), (14, 4), (2, 8)]],
        Walk(W::End) => &[
            &[(8, 15), (2, 6), (5, 1), (11, 1), (14, 6), (8, 15)],
            &[(7, 6), (9, 6)],
        ],
        Walk(W::Passage) => &[&[(1, 8), (15, 8)], &[(11, 4), (15, 8), (11, 12)]],
        Walk(W::Barrier) => &[
            &[(1, 4), (15, 4), (15, 10), (1, 10), (1, 4)],
            &[(3, 10), (3, 15)],
            &[(13, 10), (13, 15)],
        ],
        Walk(W::Door) => &[&[(2, 15), (2, 1), (14, 1), (14, 15)], &[(9, 9), (11, 9)]],
        Walk(W::Inspect) => &[
            &[(2, 2), (10, 2), (10, 10), (2, 10), (2, 2)],
            &[(10, 10), (15, 15)],
        ],
        Layer(M::Green) => &[&[(8, 1), (2, 10), (14, 10), (8, 1)], &[(8, 10), (8, 15)]],
        Layer(M::Figure) => &[
            &[(1, 1), (1, 15), (15, 15), (15, 1), (1, 1)],
            &[(6, 2), (6, 14)],
            &[(10, 2), (10, 14)],
        ],
        Layer(M::Density) => glyph(Go(Analytics)),
        Layer(M::Land) => glyph(Go(Zones)),
        Go(Site) | Grade => &[
            &[(1, 6), (7, 2), (15, 4)],
            &[(1, 10), (7, 6), (15, 8)],
            &[(1, 14), (7, 10), (15, 12)],
        ],
        Go(Streets) | Road(Tool::Line) => {
            &[&[(2, 15), (6, 1)], &[(10, 15), (14, 1)], &[(7, 11), (9, 5)]]
        }
        Go(Zones) | Plan(P::Zone) => &[
            &[(1, 4), (10, 1), (15, 6), (12, 15), (1, 12), (1, 4)],
            &[(6, 3), (6, 13)],
            &[(6, 8), (14, 8)],
        ],
        Go(Architecture) => &[
            &[(1, 14), (1, 5), (10, 1), (15, 5), (15, 14), (1, 14)],
            &[(10, 1), (10, 14)],
            &[(4, 7), (4, 10)],
            &[(7, 6), (7, 9)],
        ],
        Go(Territory) | Go(Map) | Import => &[
            &[
                (1, 4),
                (6, 1),
                (10, 4),
                (15, 1),
                (15, 12),
                (10, 15),
                (6, 12),
                (1, 15),
                (1, 4),
            ],
            &[(6, 1), (6, 12)],
            &[(10, 4), (10, 15)],
        ],
        Go(Analytics) | Report(0) => &[
            &[(2, 14), (2, 9)],
            &[(6, 14), (6, 5)],
            &[(10, 14), (10, 8)],
            &[(14, 14), (14, 1)],
        ],
        Plan(P::Select) => &[&[
            (2, 1),
            (14, 8),
            (9, 9),
            (12, 14),
            (10, 15),
            (7, 10),
            (3, 14),
            (2, 1),
        ]],
        Plan(P::Vertex) => &[
            &[(1, 14), (7, 5), (15, 12)],
            &[(5, 1), (9, 1), (9, 5), (5, 5), (5, 1)],
        ],
        Plan(P::Boundary) => &[
            &[(1, 1), (8, 1)],
            &[(12, 1), (15, 1), (15, 8)],
            &[(15, 12), (15, 15), (7, 15)],
            &[(3, 15), (1, 15), (1, 5)],
        ],
        Road(Tool::Curve) => &[
            &[(1, 14), (2, 9), (4, 5), (8, 3), (15, 2)],
            &[(1, 2), (1, 5)],
            &[(1, 2), (5, 2)],
        ],
        Road(Tool::Freehand) => &[&[(1, 13), (4, 3), (6, 2), (7, 13), (9, 13), (12, 5), (15, 8)]],
        Road(_) => &[&[(3, 15), (3, 1)], &[(3, 13), (6, 7), (10, 4), (15, 3)]],
        Plan(P::Junction) => &[
            &[(1, 5), (15, 5)],
            &[(1, 11), (15, 11)],
            &[(5, 1), (5, 15)],
            &[(11, 1), (11, 15)],
        ],
        Fire => &[
            &[(2, 12), (2, 6), (10, 6), (10, 12), (2, 12)],
            &[(10, 8), (13, 8), (15, 12), (10, 12)],
            &[(4, 12), (4, 15)],
            &[(12, 12), (12, 15)],
            &[(4, 3), (12, 3)],
        ],
        Plan(P::Stop) => &[
            &[(3, 14), (3, 2), (13, 2), (13, 14)],
            &[(3, 8), (13, 8)],
            &[(3, 12), (13, 12)],
        ],
        Plan(P::Parking) => &[&[(4, 15), (4, 2), (10, 2), (13, 4), (13, 7), (10, 9), (4, 9)]],
        Plan(P::Bridge) => &[
            &[(1, 8), (15, 8)],
            &[(3, 14), (3, 2), (8, 6), (13, 2), (13, 14)],
        ],
        Plan(P::Viaduct) => &[
            &[(1, 4), (15, 4)],
            &[(2, 14), (2, 4), (8, 9), (14, 4), (14, 14)],
        ],
        Plan(P::Tunnel) => &[
            &[(1, 14), (1, 7), (3, 3), (8, 1), (13, 3), (15, 7), (15, 14)],
            &[(5, 14), (5, 7), (8, 5), (11, 7), (11, 14)],
        ],
        Materials | Report(1) => &[
            &[(1, 5), (8, 1), (15, 5), (8, 9), (1, 5)],
            &[(1, 9), (8, 13), (15, 9)],
        ],
        Light => &[
            &[(1, 13), (15, 13)],
            &[(4, 11), (5, 8), (8, 7), (11, 8), (12, 11)],
            &[(8, 1), (8, 4)],
            &[(1, 4), (3, 6)],
            &[(13, 6), (15, 4)],
        ],
        Access => &[
            &[(1, 14), (6, 14), (6, 6), (12, 6), (12, 1)],
            &[(9, 4), (12, 1), (15, 4)],
        ],
        Remove => &[
            &[(1, 4), (15, 4)],
            &[(3, 4), (4, 15), (12, 15), (13, 4)],
            &[(6, 1), (10, 1)],
        ],
        Report(_) => &[
            &[(1, 13), (15, 13)],
            &[(1, 9), (15, 9)],
            &[(1, 5), (15, 5)],
            &[(1, 1), (15, 1)],
        ],
        _ => &[
            &[(1, 5), (15, 5)],
            &[(5, 2), (5, 8)],
            &[(1, 12), (15, 12)],
            &[(11, 9), (11, 15)],
        ],
    }
}
pub fn choices<T: Copy + PartialEq>(
    ui: &mut Ui,
    active: &mut T,
    extract: impl Fn(Action) -> Option<T>,
) -> bool {
    let before = *active;
    let list: Vec<_> = COMMANDS
        .iter()
        .filter_map(|&c| extract(c.0).map(|v| (c, v)))
        .collect();
    for pair in list.chunks(2) {
        ui.columns(2, |cols| {
            for (col, &(c, v)) in cols.iter_mut().zip(pair) {
                if button(col, c, *active == v).clicked() {
                    *active = v;
                }
            }
        });
    }
    before != *active
}
pub fn button(ui: &mut Ui, cmd: Command, selected: bool) -> egui::Response {
    let (r, res) = ui.allocate_exact_size(vec2(ui.available_width(), ui.spacing().interact_size.y), Sense::click());
    let p = ui.painter();
    if selected || res.hovered() || res.has_focus() {
        p.rect_filled(
            r,
            5.,
            if selected {
                ui.visuals().selection.bg_fill
            } else {
                ui.visuals().widgets.hovered.weak_bg_fill
            },
        );
    }
    let color = ui.visuals().text_color();
    let icon = if selected {
        let mark = Rect::from_min_size(r.left_top() + vec2(0., 4.), vec2(3., r.height() - 8.));
        p.rect_filled(mark, 1.5, accent(ui));
        accent(ui)
    } else {
        color
    };
    let origin = r.left_center() + vec2(8., -8.);
    for chain in glyph(cmd.0) {
        p.add(egui::Shape::line(
            chain
                .iter()
                .map(|&(x, y)| origin + vec2(x as f32, y as f32))
                .collect(),
            Stroke::new(1.55_f32, icon),
        ));
    }
    p.text(
        r.left_center() + vec2(34., 0.),
        Align2::LEFT_CENTER,
        cmd.1,
        crate::appearance::medium(14.),
        color,
    );
    if res.has_focus() {
        p.rect_stroke(r.shrink(1.), 5., ui.visuals().selection.stroke);
    }
    res.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, ui.is_enabled(), selected, cmd.1));
    res.on_hover_text(cmd.1)
}
#[derive(Default)]
pub struct Palette {
    pub open: bool,
    query: String,
    index: usize,
    focus: bool,
    local_only: bool,
}
impl Palette {
    pub fn start(&mut self) {
        *self = Self {
            open: true,
            focus: true,
            ..Default::default()
        };
    }
    pub fn show(&mut self, ctx: &egui::Context, desk: Desk) -> Option<Action> {
        if !self.open {
            return None;
        }
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.open = false;
            return None;
        }
        let mut result = None;
        let mut open = true;
        egui::Window::new("Commands")
            .anchor(Align2::CENTER_TOP, [0., 58.])
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(370.)
            .show(ctx, |ui| {
                let edit = ui.add(
                    egui::TextEdit::singleline(&mut self.query)
                        .desired_width(f32::INFINITY)
                        .hint_text("Search tools or workspaces…"),
                );
                if self.focus {
                    edit.request_focus();
                    self.focus = false
                }
                if edit.changed() {
                    self.index = 0
                }
                if ui.checkbox(&mut self.local_only, format!("Only in {}", desk.title())).changed() {
                    self.index = 0;
                    edit.request_focus();
                }
                let hits = results(&self.query, desk, self.local_only);
                if hits.is_empty() {
                    ui.weak("No matching tools or workspaces");
                    if ui.button("Clear search and filters").clicked() {
                        self.query.clear();
                        self.local_only = false;
                        self.index = 0;
                        edit.request_focus();
                    }
                    return;
                }
                let key = |k| ctx.input(|i| i.key_pressed(k));
                if key(egui::Key::ArrowDown) {
                    self.index = (self.index + 1) % hits.len();
                }
                if key(egui::Key::ArrowUp) {
                    self.index = (self.index + hits.len() - 1) % hits.len();
                }
                self.index = self.index.min(hits.len() - 1);
                if key(egui::Key::Enter) {
                    result = Some(hits[self.index].0);
                }
                egui::ScrollArea::vertical()
                    .max_height((ctx.screen_rect().height() - 280.).clamp(72., 310.))
                    .show(ui, |ui| {
                        for (i, c) in hits.iter().enumerate() {
                            let res = button(ui, **c, i == self.index);
                            if i == self.index
                                && (edit.changed()
                                    || key(egui::Key::ArrowDown)
                                    || key(egui::Key::ArrowUp))
                            {
                                res.scroll_to_me(None);
                            }
                            if res.clicked() {
                                result = Some(c.0);
                            }
                        }
                    });
                ui.separator();
                let active = hits[self.index];
                ui.small(format!("{} / {}   ·   {}   /   {}", self.index + 1, hits.len(),
                    active.0.target(desk).title(), active.1));
                ui.small("↑ ↓   Navigate       Enter   Run       Esc   Close");
            });
        self.open = open && result.is_none();
        result
    }
}
fn results(query: &str, desk: Desk, local: bool) -> Vec<&'static Command> {
    let q = query.trim().to_lowercase();
    let mut hits: Vec<_> = COMMANDS.iter()
        .filter(|c| c.0 != Remove && (!local || c.0.target(desk) == desk))
        .filter(|c| matches_query(c, &q))
        .collect();
    if !q.is_empty() {
        hits.sort_by_key(|c| {
            let label = c.1.to_lowercase();
            (label != q, !label.starts_with(&q), c.0.target(desk) != desk)
        });
    }
    hits
}

fn matches_query(c: &Command, q: &str) -> bool {
    let haystack = format!("{} {}", c.1, c.2).to_lowercase();
    q.to_lowercase()
        .split_whitespace()
        .all(|word| haystack.contains(word))
}
pub fn panel(
    ctx: &egui::Context,
    id: &'static str,
    left: bool,
    float: bool,
    width: f32,
    saved: Option<egui::Pos2>,
    contents: impl FnOnce(&mut Ui),
) -> Option<Rect> {
    let tools = id == "Tools";
    let min = if tools { 175. } else { 275. };
    let limit = if tools { 265_f32 } else { 540_f32 };
    let max = if float {
        limit.min(ctx.available_rect().width() - 32.).max(min)
    } else {
        let share = if tools { 0.22 } else { 0.40 };
        limit.min(ctx.screen_rect().width() * share).max(min)
    };
    let width = width.clamp(min, max);
    if float {
        let screen = ctx.available_rect();
        let x = if left {
            screen.left() + 14.
        } else {
            screen.right() - width - 28.
        };
        // The first sizing pass uses egui's provisional area width. Restore
        // position once more after measuring, then leave dragging to egui.
        let key = egui::Id::new(("float", id, left));
        let mut pos = saved.unwrap_or(pos2(x, screen.top() + 14.));
        pos.x = pos.x.clamp(screen.left(), (screen.right() - width).max(screen.left()));
        pos.y = pos.y.clamp(screen.top(), (screen.bottom() - 60.).max(screen.top()));
        let restore = ctx.data_mut(|d| {
            let passes = d.get_temp_mut_or_default::<u8>(key.with("restore"));
            *passes = passes.saturating_add(1);
            *passes <= 2
        });
        let mut window = egui::Window::new(id).id(key);
        if restore {
            window = window.current_pos(pos);
        }
        window
            .default_pos(pos)
            .default_size(vec2(width - 16., (screen.height().min(560.) - 80.).max(140.)))
            .min_width(min)
            .max_width(max)
            .max_height((screen.height() - 70.).max(140.))
            .show(ctx, contents)
            .map(|w| w.response.rect)
    } else {
        let panel = if left {
            egui::SidePanel::left(egui::Id::new((id, left)))
        } else {
            egui::SidePanel::right(egui::Id::new((id, left)))
        };
        panel
            .default_width(width)
            .width_range(min..=max)
            .show(ctx, contents);
        None
    }
}

fn accent(ui: &Ui) -> Ink {
    ui.visuals().selection.stroke.color
}
fn card(ui: &mut Ui, w: f32, h: f32, on: bool, label: &str) -> (Rect, bool) {
    let (r, response) = ui.allocate_exact_size(vec2(w, h), Sense::click());
    let fill = if on {
        ui.visuals().selection.bg_fill
    } else {
        ui.visuals().widgets.inactive.bg_fill
    };
    ui.painter().rect_filled(r, 5., fill);
    if on || response.hovered() {
        ui.painter()
            .rect_stroke(r, 5., Stroke::new(1.6_f32, accent(ui)));
    }
    ui.painter().text(
        r.center_bottom() - vec2(0., 4.),
        Align2::CENTER_BOTTOM,
        label,
        FontId::proportional(11.),
        ui.visuals().text_color(),
    );
    (
        Rect::from_min_max(r.min + vec2(5., 6.), r.max - vec2(5., 21.)),
        response.clicked(),
    )
}
pub fn morphology(ui: &mut Ui, z: &mut ZoneSpec) -> bool {
    use Morphology::*;
    let old = z.morphology;
    ui.strong("Block form").on_hover_text(z.morphology.name());
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.;
        let w = (ui.available_width() - 16.) / 5.;
        for (m, title) in [
            (Perimeter, "Court"),
            (Random, "Varied"),
            (Point, "Point"),
            (Corridor, "Linear"),
            (Cluster, "Cluster"),
        ] {
            let (r, clicked) = card(ui, w, 65., m == z.morphology, title);
            let at = |x: f32, y: f32| r.min + vec2(x * r.width() / 10., y * r.height() / 10.);
            let block = |x, y, w, h| {
                ui.painter().rect_filled(
                    Rect::from_min_max(at(x, y), at(x + w, y + h)),
                    0.5,
                    ui.visuals().text_color(),
                );
            };
            match m {
                Perimeter => {
                    block(0., 0., 10., 2.);
                    block(0., 2., 2., 6.);
                    block(8., 2., 2., 6.);
                    block(0., 8., 10., 2.);
                }
                Random => {
                    block(0., 1., 3., 5.);
                    block(5., 0., 5., 3.);
                    block(6., 5., 3., 5.);
                    block(0., 8., 4., 2.);
                }
                Point => {
                    for x in [0., 6.5] {
                        for y in [0., 6.5] {
                            block(x, y, 3.5, 3.5);
                        }
                    }
                }
                Corridor => {
                    for x in [0., 4., 8.] {
                        block(x, 0., 2., 10.);
                    }
                }
                Cluster => {
                    block(0., 2., 3., 3.);
                    block(4., 0., 3., 5.);
                    block(2., 6., 5., 3.);
                    block(8., 4., 2., 6.);
                }
                _=>{}
            }
            if clicked {
                z.morphology = m;
            }
        }
    });
    ui.horizontal_wrapped(|ui|{
        for m in [Towers,Hybrid,Townhouse,Detached] {ui.selectable_value(&mut z.morphology,m,m.name());}
    });
    old != z.morphology
}

fn target(t: f32, min: f32, max: f32) -> f32 {
    ((min + t.clamp(0., 1.) * (max - min)) * 10.).round() / 10.
}
pub fn section(ui: &mut Ui, z: &mut ZoneSpec) -> bool {
    let before = (z.height, z.setback);
    let (rect, res) = ui.allocate_exact_size(vec2(ui.available_width(), 112.), Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, 6., ui.visuals().widgets.inactive.bg_fill);
    let r = rect.shrink2(vec2(16., 21.));
    let step = r.width() * 0.32;
    let roof = r.bottom() - (z.height - 3.2).clamp(0., 86.8) / 86.8 * r.height();
    let edge = r.left() + step * z.setback.clamp(0., 10.) / 10.;
    let body = Rect::from_min_max(pos2(edge, roof), pos2(r.right() - step, r.bottom() + 4.));
    let color = accent(ui);
    p.rect_filled(body, 1., color.gamma_multiply(0.55));
    for j in 1..=((z.height / z.floor.max(1.)) as i32).min(30) {
        let y = body.bottom() - j as f32 * z.floor * r.height() / 86.8;
        if y > roof {
            p.line_segment(
                [pos2(edge, y), pos2(body.right(), y)],
                Stroke::new(0.7_f32, ui.visuals().panel_fill),
            );
        }
    }
    p.line_segment(
        [
            r.left_bottom() + vec2(0., 4.),
            r.right_bottom() + vec2(0., 4.),
        ],
        Stroke::new(1_f32, ui.visuals().text_color()),
    );
    let h = body.center_top();
    let s = body.left_bottom();
    for (i, q) in [h, s].into_iter().enumerate() {
        p.circle_filled(q, 5., color);
        p.circle_filled(q, 2., ui.visuals().panel_fill);
        let handle = ui
            .interact(
                Rect::from_center_size(q, vec2(20., 20.)),
                res.id.with(i),
                Sense::drag(),
            )
            .on_hover_cursor(if i == 0 {
                egui::CursorIcon::ResizeVertical
            } else {
                egui::CursorIcon::ResizeHorizontal
            });
        if handle.dragged() {
            if let Some(pos) = handle.interact_pointer_pos() {
                if i == 0 {
                    z.height = target((r.bottom() - pos.y) / r.height(), 3.2, 90.)
                } else {
                    z.setback = target((pos.x - r.left()) / step, 0., 10.)
                }
            }
        }
    }
    p.text(
        r.right_top(),
        Align2::RIGHT_BOTTOM,
        format!("Height  {:.1} m", z.height),
        FontId::proportional(12.),
        ui.visuals().text_color(),
    );
    p.text(
        rect.left_bottom() + vec2(12., -1.),
        Align2::LEFT_BOTTOM,
        format!("Setback  {:.1} m", z.setback),
        FontId::proportional(11.),
        ui.visuals().text_color(),
    );
    res.on_hover_text(
        "Drag roof vertically or base horizontally. Diagram uses independent scales.",
    );
    before != (z.height, z.setback)
}

fn elevation(ui: &Ui, r: Rect, id: u8, b: &BuildingSpec) {
    let rgb = if b.custom_color {
        b.color.map(|x| (255. * x) as u8)
    } else if id >= 15 {
        facade::swatch(id)
    } else {
        [
            [223, 209, 187],
            [193, 119, 96],
            [210, 209, 203],
            [157, 188, 198],
            [171, 171, 161],
        ][id as usize / 3]
    };
    let [red, g, blue] = b.finishes.get(&id).copied().unwrap_or(rgb);
    let wall = Ink::from_rgb(red, g, blue);
    let glass = Ink::from_rgb(63, 84, 96);
    let p = ui.painter_at(r);
    p.rect_filled(r, 2., wall);
    let cols = match id {
        15 | 19 => 6,
        16 => 16,
        20 => 2,
        21..=24 => 4,
        _ => 3,
    };
    let w = r.width() / cols as f32;
    let h = r.height() / 3.;
    let at = |x: f32, y: f32| r.min + vec2(w * x, h * y);
    for i in 0..cols {
        let x = i as f32;
        if id == 16 {
            p.line_segment(
                [at(x, 0.), at(x, 3.)],
                Stroke::new(0.75_f32, Ink::from_black_alpha(54)),
            );
            continue;
        }
        for j in 0..3 {
            let y = j as f32;
            let (a, t, base) = if id < 15 {
                let (t, bottom, k) = facade::opening(id, (b.glazing * 8.) as u8);
                (0.5 - k as f32 / 64., t as f32 / 64., bottom as f32 / 64.)
            } else {
                match id {
                    15 => (0.04, 0.06, 0.97),
                    17 => (0.24, 0.1, 0.94),
                    19 => (0.12, 0.04, 0.86),
                    20 => (0.04, 0.12, 0.82),
                    24 => (0.28, 0.06, 0.95),
                    _ => (0.21, 0.22, 0.84),
                }
            };
            let pane = Rect::from_min_max(at(x + a, y + t), at(x + 1. - a, y + base));
            p.rect_filled(pane, 0., glass);
            if matches!(id, 21 | 23) && (id == 23 || j == 2) {
                p.circle_filled(pane.center_top(), pane.width() * 0.5, glass);
            }
            if matches!(id, 17 | 19 | 24) {
                p.line_segment(
                    [at(x, 0.), at(x, 3.)],
                    Stroke::new(1_f32, Ink::from_black_alpha(40)),
                );
            }
            if id == 18 {
                p.add(egui::Shape::convex_polygon(
                    vec![pane.left_top(), pane.left_bottom(), at(x, y + base)],
                    Ink::from_black_alpha(75),
                    Stroke::NONE,
                ));
            }
            if id == 22 || id == 20 {
                p.rect_filled(
                    Rect::from_min_max(at(x, y + 0.78), at(x + 1., y + 0.91)),
                    0.,
                    Ink::from_black_alpha(89),
                );
            }
            if id >= 21 {
                p.line_segment(
                    [pane.center_top(), pane.center_bottom()],
                    Stroke::new(0.7_f32, wall),
                );
            }
        }
    }
}
pub fn gallery(ui: &mut Ui, b: &mut BuildingSpec) {
    let key = ui.id().with("elevation-group");
    let mut group = ui
        .data(|d| d.get_temp::<usize>(key))
        .unwrap_or_else(|| match b.system {
            Some(0..=14) => 2,
            Some(21..=24) => 1,
            _ => 0,
        });
    ui.horizontal_wrapped(|ui| {
        for (i, label) in ["Modern", "Historic", "Classic set"].iter().enumerate() {
            ui.selectable_value(&mut group, i, *label);
        }
    });
    ui.data_mut(|d| d.insert_temp(key, group));
    let ids = match group {
        0 => 15..21,
        1 => 21..25,
        _ => 0..15,
    };
    let w = (ui.available_width() - 2. * ui.spacing().item_spacing.x) / 3.;
    for row in ids.collect::<Vec<_>>().chunks(3) {
        ui.horizontal(|ui| {
            for &id in row {
                let title = facade::name(id);
                let short = if id >= 15 {
                    title.split(" · ").next().unwrap().to_string()
                } else {
                    format!(
                        "{} · {}",
                        ["Stone", "Brick", "Modern", "Glass", "Factory"][id as usize / 3],
                        id % 3 + 1
                    )
                };
                let (r, clicked) = card(ui, w, 75., b.system == Some(id), &short);
                elevation(ui, r, id, b);
                ui.interact(r, ui.id().with(("sample", id)), Sense::hover())
                    .on_hover_text(title);
                if clicked {
                    b.system = Some(id);
                }
            }
        });
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn commands_are_unique_and_searchable() {
        for (i, c) in COMMANDS.iter().enumerate() {
            assert!(!glyph(c.0).is_empty());
            assert!(!COMMANDS[..i].iter().any(|a| a.0 == c.0));
            assert!(matches_query(c, c.1));
        }
        assert!(COMMANDS
            .iter()
            .any(|c| matches_query(c, "МОСТ") && c.0 == Road(Tool::Line)));
        for tool in [Road(Tool::Line),Plan(PlanTool::Zone),Plan(PlanTool::Vertex),Plan(PlanTool::Stop)] {
            assert!(tool.visible(Territory));
            assert_eq!(tool.target(Territory),Territory);
        }
        assert_eq!(Plan(PlanTool::Bridge).target(Map), Streets);
        assert_eq!(Access.target(Architecture), Map);
    }
    #[test]
    fn ranked_results_follow_command_destinations() {
        assert!(results("  BRIDGE ", Map, false)[0].0 == Road(Tool::Line));
        assert!(results("МОСТ", Streets, true).iter().any(|c| c.0 == Road(Tool::Line)));
        assert!(results("Bridge", Map, true).iter().all(|c| c.0 != Road(Tool::Line)));
        assert!(results("", Site, false).iter().all(|c| c.0 != Remove));
        assert!(results("no_such_tool", Site, false).is_empty());
        for desk in [Site, Streets, Zones, Architecture, Map, Analytics, Territory] {
            let hits = results("", desk, true);
            assert!(!hits.is_empty());
            assert!(hits.iter().all(|c| c.0.target(desk) == desk));
        }
    }

    #[test]
    fn drag_limits() {
        assert_eq!(target(-1., 3.2, 90.), 3.2);
        assert_eq!(target(2., 0., 10.), 10.);
        assert_eq!(target(0.25, 0., 10.), 2.5);
    }
}

pub fn free_corner(clip: Rect, size: egui::Vec2, windows: &[Rect], right: bool) -> Rect {
    let inner = clip.shrink(14.);
    let x = [inner.left(), inner.right() - size.x];
    let mut best = Rect::NOTHING;
    let mut score = f32::INFINITY;
    for i in [right as usize, (!right) as usize] {
        for y in [inner.top(), inner.bottom() - size.y] {
            let r = Rect::from_min_size(pos2(x[i], y), size);
            let area = windows
                .iter()
                .map(|w| {
                    let v = w.intersect(r);
                    v.width().max(0.) * v.height().max(0.)
                })
                .sum::<f32>();
            if area < score {
                best = r;
                score = area;
            }
        }
    }
    best
}
#[test]
fn legend_clears_docked_overlays() {
    let clip = Rect::from_min_size(pos2(0., 0.), vec2(1024., 700.));
    let blocked = Rect::from_min_size(clip.min, vec2(300., 400.));
    let legend = free_corner(clip, vec2(150., 230.), &[blocked], false);
    assert!(!legend.intersects(blocked) && clip.contains_rect(legend));
}
