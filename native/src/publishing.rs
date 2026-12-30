//! Sheet geometry uses millimetres. Selection and presentation mode are session-only.
use crate::{new_id, ImportState, ProjectAction, ProjectSession};
use base64::{engine::general_purpose::STANDARD, Engine};
use bevy_egui::egui::{self, vec2, Align2, Color32 as Ink, FontId, Rect, Stroke};
use serde::{Deserialize, Serialize};

mod assembly;
pub(crate) mod auto;
mod layout;
mod output;
type Picture = (egui::TextureId, egui::Vec2);
fn preview_image(img: image::DynamicImage, limit: usize) -> image::DynamicImage {
    let edge = limit.clamp(1, 2048) as u32;
    if img.width().max(img.height()) > edge {
        img.thumbnail(edge, edge)
    } else {
        img
    }
}
#[test]
fn preview_respects_device_limit_and_aspect_ratio() {
    let img = image::DynamicImage::new_rgb8(4096, 2482);
    let small = preview_image(img, 1024);
    assert_eq!((small.width(), small.height()), (1024, 621));
    let native = preview_image(image::DynamicImage::new_rgb8(52, 23), 4096);
    assert_eq!((native.width(), native.height()), (52, 23));
}
fn picture(t: &egui::TextureHandle) -> Picture {
    (t.id(), t.size_vec2())
}
const ISO: [(&str, f32, f32); 5] = [
    ("A0", 841., 1189.),
    ("A1", 594., 841.),
    ("A2", 420., 594.),
    ("A3", 297., 420.),
    ("A4", 210., 297.),
];
const ACCENT: Ink = Ink::from_rgb(105, 105, 255);
const GRAPHITE: Ink = Ink::from_gray(32);

#[derive(Default, Serialize, Deserialize, Clone)]
pub struct Library(Vec<Album>);
#[derive(Serialize, Deserialize, Clone)]
struct Album {
    id: u64,
    name: String,
    prefix: String,
    start: u32,
    pages: Vec<Page>,
}
#[derive(Serialize, Deserialize, Clone)]
struct Page {
    id: u64,
    title: String,
    #[serde(default)]
    cover: bool,
    #[serde(default)]
    blocks: Vec<layout::Block>,
    #[serde(default)]
    plain: bool,
    w: f32,
    h: f32,
    margin: [f32; 4],
    bleed: f32,
    columns: u8,
    rows: u8,
    gap: f32,
    frame: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    facts: Option<assembly::Facts>,
    #[serde(default,skip_serializing_if="Option::is_none")]
    drawing:Option<auto::Drawing>,
    #[serde(default,skip_serializing_if="Vec::is_empty")]
    review:Vec<String>,
    #[serde(default,skip_serializing_if="Option::is_none")]
    fixed_scope:Option<Vec<bevy::prelude::Vec2>>,
}
impl Page {
    fn new() -> Self {
        Self {
            id: new_id(),
            title: "Обзор проекта".into(),
            cover: false,
            blocks: vec![],
            plain: false,
            w: 420.,
            h: 297.,
            margin: [18.; 4],
            bleed: 3.,
            columns: 6,
            rows: 4,
            gap: 5.,
            frame: None,
            facts: None,
            drawing:None,review:vec![],fixed_scope:None,
        }
    }
    fn fit(&mut self) {
        self.w = self.w.clamp(40., 3000.);
        self.h = self.h.clamp(40., 3000.);
        for (m, d) in self.margin.iter_mut().zip([self.w, self.h, self.w, self.h]) {
            *m = m.clamp(0., d * 0.45);
        }
        self.bleed = self.bleed.clamp(0., 30.);
        self.columns = self.columns.clamp(1, 24);
        self.rows = self.rows.clamp(1, 24);
        let [l, t, r, b] = self.margin;
        self.gap = self.gap.clamp(
            0.,
            ((self.w - l - r) / self.columns as f32)
                .min((self.h - t - b) / self.rows as f32)
                .min(100.),
        );
    }
    fn format(&self) -> &'static str {
        ISO.iter()
            .find(|(_, w, h)| *w == self.w.min(self.h) && *h == self.w.max(self.h))
            .map_or("Свой формат", |x| x.0)
    }
}
impl Album {
    fn new() -> Self {
        Self {
            id: new_id(),
            name: "Альбом проекта".into(),
            prefix: String::new(),
            start: 1,
            pages: vec![Page::new()],
        }
    }
    fn number(&self, i: usize) -> String {
        format!("{}{:02}", self.prefix, self.start as usize + i)
    }
    fn insert(&mut self, i: usize, copy: bool) -> usize {
        let mut page = self.pages[i].clone();
        page.id = new_id();
        if !copy {
            page.title = "Лист без названия".into();
            page.cover = false;
            page.blocks.clear();
            page.frame = None;
            page.facts = None;page.drawing=None;page.review.clear();page.fixed_scope=None;
        }
        self.pages.insert(i + 1, page);
        i + 1
    }
    fn move_page(&mut self, i: usize, to: usize) -> usize {
        let page = self.pages.remove(i);
        self.pages.insert(to, page);
        to
    }
}
impl Library {
    pub fn validate(&self) -> Result<(), String> {
        let mut ids = std::collections::HashSet::new();
        for a in &self.0 {
            if a.id == 0 || !ids.insert(a.id) || a.pages.is_empty() || a.start > 9999 {
                return Err("Ошибка альбома".into());
            }
            for p in &a.pages {
                let mut q = p.clone();
                q.fit();
                if p.review.len()>14||p.review.iter().any(|t|t.chars().count()>1024)||p.fixed_scope.as_ref().is_some_and(|v|v.iter().any(|x|!x.is_finite()))||!layout::valid(p)
                    || p.id == 0
                    || !ids.insert(p.id)
                    || (p.w, p.h, p.margin, p.bleed, p.columns, p.rows, p.gap)
                        != (q.w, q.h, q.margin, q.bleed, q.columns, q.rows, q.gap)
                {
                    return Err("Ошибка макета листа".into());
                }
            }
        }
        Ok(())
    }
}
#[derive(Default, PartialEq, Clone, Copy)]
enum Mode {
    #[default]
    Pages,
    Overview,
    Presentation,
}
#[derive(Default)]
pub struct Panel {
    render:RenderQueue,
    draft: Option<assembly::Draft>,
    layout: layout::Editor,
    output: output::Dialog,
    pub open: bool,
    album: usize,
    page: usize,
    mode: Mode,
    hide_grid: bool,
    confirm: Option<u64>,
    textures: std::collections::HashMap<u64, (u32, egui::TextureHandle)>,
}
impl Panel {
    pub(crate) fn prepare_plan(&mut self,scene:auto::Scene,kind:usize,paper:usize,report:Option<Vec<String>>){
        self.draft=Some(assembly::Draft::plan(scene,kind,paper,report));
        self.open=true;self.output.open=false;self.confirm=None;
    }
    pub fn show(
        &mut self,
        ctx: &egui::Context,
        state: &mut ImportState,
        project: &mut ProjectSession,
        plan: &crate::Planning, streets:&crate::StreetEditor,
    ) {
        let metrics=&plan.metrics;
        if self.render.failed{egui::Window::new("Визуализация не завершена").show(ctx,|ui|{
            ui.label("Захват не удался. На листе осталась векторная схема.");
            if ui.button("Закрыть").clicked(){self.render.failed=false;}
        });}
        let books = &mut state.albums.0;
        if let Some(draft) = &mut self.draft {
            match draft.show(ctx, &state.views, metrics,plan,streets,&state.link) {
                assembly::Result::Cancel => self.draft = None,
                assembly::Result::Create(album) => {
                    self.album = books.len();
                    self.page = 0;
                    self.mode = if album.pages.len() == 1 {
                        Mode::Pages
                    } else {
                        Mode::Overview
                    };
                    for page in &album.pages{
                        if let Some(d)=&page.drawing{
                            if let Some((q,size,h))=d.camera(){self.render.jobs.push((page.id,d.kind,q,size,h));}
                        }
                    }
                    books.push(album);
                    self.draft = None;
                }
                assembly::Result::Stay => {}
            }
            return;
        }
        if self.output.open && !books.is_empty() {
            self.album = self.album.min(books.len() - 1);
            self.output
                .show(ctx, &books[self.album], &state.views, self.page);
            return;
        }
        let editing = ctx.wants_keyboard_input() || project.open;
        if !editing {
            ctx.input_mut(|i| {
                use egui::{Key, Modifiers};
                if i.consume_key(Modifiers::COMMAND, Key::S) {
                    project.request = Some(ProjectAction::Save);
                }
                if i.consume_key(Modifiers::COMMAND | Modifiers::SHIFT, Key::S) {
                    project.show_file_dialog(ProjectAction::Save);
                }
                if i.consume_key(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z) {
                    project.request = Some(ProjectAction::Redo);
                } else if i.consume_key(Modifiers::COMMAND, Key::Z) {
                    project.request = Some(ProjectAction::Undo);
                }
                if i.key_pressed(Key::Escape) {
                    if self.mode == Mode::Pages {
                        self.open = false;
                    } else {
                        self.mode = Mode::Pages;
                    }
                }
                if i.key_pressed(Key::ArrowLeft) {
                    self.page = self.page.saturating_sub(1);
                }
                if i.key_pressed(Key::ArrowRight) {
                    self.page += 1;
                }
            });
        }
        if books.is_empty() {
            self.mode = Mode::Pages;
        }
        self.album = self.album.min(books.len().saturating_sub(1));
        egui::TopBottomPanel::top("book_header").show(ctx, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.set_min_height(36.);
                if self.mode != Mode::Presentation {
                    if ui.button("← Редактор").clicked() {
                        self.open = false;
                    }
                    ui.strong("Альбомы"); if !books.is_empty()&&!std::path::Path::new("samples/album.pdf").exists(){output::proof(&books[self.album],&state.views);}
                    if !books.is_empty() && ui.button("Экспорт…").clicked() {
                        self.output.start(&books[self.album], &project.path);
                    }
                    ui.separator();
                    if ui
                        .button(if project.dirty { "Сохранить •" } else { "Сохранить" })
                        .on_hover_text(&project.message)
                        .clicked()
                    {
                        project.request = Some(ProjectAction::Save);
                    }
                    if ui.button("Сохранить как…").clicked() {
                        project.show_file_dialog(ProjectAction::Save);
                    }
                    if ui
                        .add_enabled(project.can_undo(), egui::Button::new("Отменить"))
                        .clicked()
                    {
                        project.request = Some(ProjectAction::Undo);
                    }
                    if ui
                        .add_enabled(project.can_redo(), egui::Button::new("Повторить"))
                        .clicked()
                    {
                        project.request = Some(ProjectAction::Redo);
                    }
                    ui.separator();
                    if !books.is_empty() {
                        egui::ComboBox::from_id_salt("albums")
                            .selected_text(&books[self.album].name)
                            .show_ui(ui, |ui| {
                                for (i, b) in books.iter().enumerate() {
                                    if ui
                                        .selectable_value(
                                            &mut self.album,
                                            i,
                                            format!("{} · {}", i + 1, b.name),
                                        )
                                        .clicked()
                                    {
                                        self.page = 0;
                                    }
                                }
                            });
                    }
                    if ui.button("+ Альбом").clicked() {
                        self.draft = Some(assembly::Draft::default());
                    }
                }
                if !books.is_empty() {
                    ui.separator();
                    ui.selectable_value(&mut self.mode, Mode::Pages, "Листы");
                    ui.selectable_value(&mut self.mode, Mode::Overview, "Обзор");
                    ui.selectable_value(&mut self.mode, Mode::Presentation, "Показ");
                    let n = books[self.album].pages.len();
                    self.page = self.page.min(n - 1);
                    if ui
                        .add_enabled(self.page > 0, egui::Button::new("←"))
                        .clicked()
                    {
                        self.page -= 1;
                    }
                    ui.monospace(format!("{:02} / {:02}", self.page + 1, n));
                    if ui
                        .add_enabled(self.page + 1 < n, egui::Button::new("→"))
                        .clicked()
                    {
                        self.page += 1;
                    }
                }
            });
        });
        if books.is_empty() {
            egui::CentralPanel::default().show(ctx, |ui| {
                ui.vertical_centered(|ui| {
                    ui.add_space(ui.available_height() * 0.32);
                    ui.heading("Альбомы проекта");
                    ui.label("Выберите шаблон, листы из библиотеки или пустой альбом.");
                    ui.add_space(12.);
                    if ui.button("+ Создать альбом").clicked() {
                        self.draft = Some(assembly::Draft::default());
                    }
                });
            });
            return;
        }
        let book = &mut books[self.album];
        let views = &state.views;
        let mut delete = false;
        if self.mode != Mode::Presentation {
            egui::SidePanel::left("sheet_list")
                .default_width(236.)
                .width_range(226.0..=320.)
                .show(ctx, |ui| {
                    ui.add_space(10.);
                    ui.strong("Альбом");
                    ui.text_edit_singleline(&mut book.name);
                    ui.horizontal(|ui| {
                        ui.label("Префикс");
                        ui.add(egui::TextEdit::singleline(&mut book.prefix).desired_width(42.));
                        ui.label("Начало");
                        ui.add(egui::DragValue::new(&mut book.start).range(0..=9999));
                    });
                    ui.separator();
                    ui.horizontal_wrapped(|ui| {
                        if ui.button("+ Лист").clicked() {
                            self.page = book.insert(self.page, false);
                        }
                        if ui.button("Копировать").clicked() {
                            self.page = book.insert(self.page, true);
                        }
                        if ui
                            .add_enabled(self.page > 0, egui::Button::new("↑"))
                            .clicked()
                        {
                            self.page = book.move_page(self.page, self.page - 1);
                        }
                        if ui
                            .add_enabled(self.page + 1 < book.pages.len(), egui::Button::new("↓"))
                            .clicked()
                        {
                            self.page = book.move_page(self.page, self.page + 1);
                        }
                    });
                    ui.menu_button("Управление альбомом", |ui| {
                        if ui.button("Удалить альбом…").clicked() {
                            self.confirm = Some(book.id);
                            ui.close_menu();
                        }
                    });
                    if self.confirm == Some(book.id) {
                        ui.horizontal(|ui| {
                            if ui.button("Удалить все листы").clicked() {
                                delete = true;
                                self.confirm = None;
                            }
                            if ui.button("Отмена").clicked() {
                                self.confirm = None;
                            }
                        });
                    }
                    ui.separator();
                    egui::ScrollArea::vertical().show(ui, |ui| {
                        for (i, p) in book.pages.iter().enumerate() {
                            let (rect, response) = ui.allocate_exact_size(
                                vec2(ui.available_width(), 62.),
                                egui::Sense::click(),
                            );
                            if response.clicked() {
                                self.page = i;
                            }
                            if self.page == i || response.hovered() {
                                ui.painter()
                                    .rect_filled(rect, 4., ACCENT.gamma_multiply(0.13));
                            }
                            let r = Rect::from_center_size(
                                rect.left_center() + vec2(34., 0.),
                                vec2(52., 48.),
                            );
                            if ui.is_rect_visible(r) {
                                self.sheet(ui, r, book, i, views, false);
                            }
                            let painter =
                                ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
                            painter.text(
                                rect.left_top() + vec2(68., 11.),
                                Align2::LEFT_TOP,
                                format!("{}   {}", book.number(i), p.format()),
                                FontId::monospace(12.),
                                if self.page == i {
                                    ACCENT
                                } else {
                                    ui.visuals().text_color()
                                },
                            );
                            painter.text(
                                rect.left_top() + vec2(68., 31.),
                                Align2::LEFT_TOP,
                                &p.title,
                                FontId::proportional(14.),
                                ui.visuals().text_color(),
                            );
                        }
                    });
                });
        }
        if delete {
            books.remove(self.album);
            self.page = 0;
            return;
        }
        if self.mode == Mode::Pages {
            egui::SidePanel::right("sheet_properties")
                .default_width(268.)
                .show(ctx, |ui| {
                    egui::ScrollArea::vertical().show(ui, |ui| {
                        ui.add_space(10.);
                        ui.horizontal(|ui| {
                            ui.selectable_value(&mut self.layout.active, false, "Лист");
                            ui.selectable_value(&mut self.layout.active, true, "Макет");
                            ui.checkbox(&mut self.hide_grid, "Скрыть направляющие");
                        });
                        ui.separator();
                        if self.layout.active {
                            self.layout.controls(ui, &mut book.pages[self.page], views);
                            return;
                        }
                        ui.heading(format!("Лист {}", book.number(self.page)));
                        let multiple = book.pages.len() > 1;
                        let p = &mut book.pages[self.page];
                        ui.text_edit_singleline(&mut p.title);
                        ui.separator();
                        ui.strong("Формат, мм");
                        ui.horizontal_wrapped(|ui| {
                            for (name, w, h) in ISO {
                                if ui.selectable_label(p.format() == name, name).clicked() {
                                    (p.w, p.h) = if p.w >= p.h { (h, w) } else { (w, h) };
                                }
                            }
                        });
                        ui.horizontal_wrapped(|ui| {
                            ui.add(
                                egui::DragValue::new(&mut p.w)
                                    .range(40.0..=3000.)
                                    .prefix("W "),
                            );
                            ui.add(
                                egui::DragValue::new(&mut p.h)
                                    .range(40.0..=3000.)
                                    .prefix("H "),
                            );
                            if ui.button("Повернуть").clicked() {
                                std::mem::swap(&mut p.w, &mut p.h);
                                p.margin.rotate_right(1);
                            }
                        });
                        ui.separator();
                        ui.strong("Поля, мм");
                        egui::Grid::new("margins").show(ui, |ui| {
                            for (i, label) in ["Слева", "Сверху", "Справа", "Снизу"].iter().enumerate()
                            {
                                ui.label(*label);
                                ui.add(egui::DragValue::new(&mut p.margin[i]).speed(0.25));
                                if i % 2 == 1 {
                                    ui.end_row();
                                }
                            }
                        });
                        ui.add(
                            egui::DragValue::new(&mut p.bleed)
                                .range(0.0..=30.)
                                .prefix("Вылеты  ")
                                .suffix(" мм"),
                        );
                        ui.separator();
                        ui.strong("Модульная сетка");
                        ui.horizontal_wrapped(|ui| {
                            ui.add(
                                egui::DragValue::new(&mut p.columns)
                                    .range(1..=24)
                                    .prefix("Столбцы  "),
                            );
                            ui.add(
                                egui::DragValue::new(&mut p.rows)
                                    .range(1..=24)
                                    .prefix("Строки  "),
                            );
                        });
                        ui.add(
                            egui::DragValue::new(&mut p.gap)
                                .speed(0.25)
                                .prefix("Интервал  ")
                                .suffix(" мм"),
                        );
                        p.fit();
                        for block in &mut p.blocks {
                            block.fit(p.w, p.h);
                        }
                        ui.separator();
                        if let Some(d)=&p.drawing{
                            ui.strong("Автовид");
                            ui.small("Геометрия зафиксирована · масштаб по листу");
                            let kind=d.kind;
                            if ui.button("Обновить из проекта").clicked(){
                                let scene=if let Some(scope)=&p.fixed_scope{plan.sheet_scope(streets,&state.link,scope)}else{plan.sheet_scene(streets,&state.link)};
                                if scene.available()&&(kind!=auto::Kind::Analysis||!scene.overlay.is_empty()){
                                    if kind==auto::Kind::Analysis{p.title=scene.analysis.clone();}
                                    let next=scene.drawing(kind);
                                    if let Some((q,size,h))=next.camera(){self.render.jobs.push((p.id,kind,q,size,h));}
                                    p.drawing=Some(next);
                                }
                            }
                            if ui.button("Удалить автовид").clicked(){p.drawing=None;}
                        }else if p.facts.is_some() {
                            ui.strong("Показатели проекта");
                            ui.small("Снимок всех зон проекта");
                            if p.facts != assembly::Facts::read(metrics) {
                                ui.colored_label(
                                    Ink::from_rgb(195, 95, 38),
                                    "Показатели изменились",
                                );
                            }
                            if ui
                                .add_enabled(
                                    !metrics.zones.is_empty(),
                                    egui::Button::new("Обновить показатели"),
                                )
                                .clicked()
                            {
                                p.facts = assembly::Facts::read(metrics);
                            }
                            if ui.button("Удалить показатели").clicked() {
                                p.facts = None;
                            }
                        } else {
                            ui.strong("Рамка вида");
                            if let Some((_,name,_))=views.frames().find(|f|Some(f.0)==p.frame&&views.assembly_frames().any(|x|x.0==f.0&&matches!(x.3,"Виды альбома"|"Album renders"))){
                                if ui.button("Повторить визуализацию").clicked(){
                                    let k=if name.starts_with("Аксонометрия")||name.starts_with("Axonometric"){auto::Kind::Massing}else{auto::Kind::Perspective};
                                    let scene=plan.sheet_scene(streets,&state.link);
                                    if let Some((q,size,h))=scene.drawing(k).camera(){self.render.jobs.push((p.id,k,q,size,h));}
                                }
                            }
                            let name = views
                                .frames()
                                .find(|x| Some(x.0) == p.frame)
                                .map(|x| x.1)
                                .unwrap_or(if p.frame.is_some() {
                                    "Нет кадра"
                                } else {
                                    "Только заголовок"
                                });
                            egui::ComboBox::from_id_salt("sheet_frame")
                                .selected_text(name)
                                .show_ui(ui, |ui| {
                                    ui.selectable_value(&mut p.frame, None, "Только заголовок");
                                    for (id, name, _) in views.frames() {
                                        ui.selectable_value(&mut p.frame, Some(id), name);
                                    }
                                });
                            ui.small("Сохраните ручной или зафиксированный вид в редакторе.");
                            if p.frame.is_none()
                                && !p.cover
                                && ui
                                    .add_enabled(
                                        !metrics.zones.is_empty(),
                                        egui::Button::new("Добавить показатели"),
                                    )
                                    .clicked()
                            {
                                p.facts = assembly::Facts::read(metrics);
                            }
                        }
                        ui.separator();
                        if ui
                            .add_enabled(multiple, egui::Button::new("Удалить лист"))
                            .clicked()
                        {
                            book.pages.remove(self.page);
                            self.page = self.page.min(book.pages.len() - 1);
                        }
                    });
                });
        }
        let bg = if self.mode == Mode::Presentation || ctx.style().visuals.dark_mode {
            GRAPHITE
        } else {
            Ink::from_gray(236)
        };
        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(bg))
            .show(ctx, |ui| {
                if self.mode == Mode::Overview {
                    egui::ScrollArea::vertical().show(ui, |ui| {
                        let cols = ((ui.available_width() / 270.) as usize).max(1);
                        let size = vec2((ui.available_width() - 18.) / cols as f32, 222.);
                        for (row, chunk) in book.pages.chunks(cols).enumerate() {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 0.;
                                for (col, p) in chunk.iter().enumerate() {
                                    let i = row * cols + col;
                                    let (r, response) =
                                        ui.allocate_exact_size(size, egui::Sense::click());
                                    if !ui.is_rect_visible(r) {
                                        continue;
                                    }
                                    if response.clicked() {
                                        self.page = i;
                                    }
                                    if response.double_clicked() {
                                        self.mode = Mode::Pages;
                                    }
                                    if i == self.page || response.hovered() {
                                        ui.painter().rect_stroke(
                                            r.shrink(5.),
                                            4.,
                                            Stroke::new(2_f32, ACCENT),
                                        );
                                    }
                                    self.sheet(
                                        ui,
                                        r.shrink2(vec2(18., 26.)),
                                        book,
                                        i,
                                        views,
                                        false,
                                    );
                                    ui.painter().text(
                                        r.center_bottom() - vec2(0., 9.),
                                        Align2::CENTER_BOTTOM,
                                        format!("{}   {}", book.number(i), p.format()),
                                        FontId::monospace(12.),
                                        ui.visuals().text_color(),
                                    );
                                }
                            });
                        }
                    });
                } else {
                    self.sheet(
                        ui,
                        ui.max_rect().shrink(28.),
                        book,
                        self.page,
                        views,
                        self.mode == Mode::Pages && !self.hide_grid,
                    );
                    if self.mode == Mode::Pages && self.layout.active {
                        self.layout.interact(
                            ui,
                            ui.max_rect().shrink(28.),
                            &mut book.pages[self.page],
                            !self.hide_grid,
                        );
                    }
                }
            });
    }
    fn sheet(
        &mut self,
        ui: &egui::Ui,
        rect: Rect,
        b: &Album,
        i: usize,
        views: &crate::views::Book,
        guides: bool,
    ) {
        let p = &b.pages[i];
        let texture = p.frame.and_then(|id| self.frame_texture(ui, views, id));
        draw(
            ui,
            rect,
            p,
            &b.number(i),
            &b.name,
            guides,
            texture.as_ref().map(picture),
        );
        if !p.blocks.is_empty() && rect.is_positive() {
            let (paper, z) = layout::paper(rect, p, guides);
            for block in &p.blocks {
                let image = match block.kind {
                    layout::Kind::View => block
                        .source
                        .and_then(|id| self.frame_texture(ui, views, id)),
                    layout::Kind::Image => self.layout.external(ui, &block.text),
                    _ => None,
                };
                block.paint(ui, paper, z, image.as_ref().map(picture), p, views);
            }
        }
    }
    fn frame_texture(
        &mut self,
        ui: &egui::Ui,
        views: &crate::views::Book,
        id: u64,
    ) -> Option<egui::TextureHandle> {
        let (_, _, bytes) = views.frames().find(|x| x.0 == id)?;
        let hash = crc32fast::hash(bytes.as_bytes());
        if !self.textures.get(&id).is_some_and(|x| x.0 == hash) {
            let src = image::load_from_memory(&STANDARD.decode(bytes).ok()?).ok()?;
            let rgb = preview_image(src, ui.input(|i| i.max_texture_side)).into_rgb8();
            let im = egui::ColorImage::from_rgb(
                [rgb.width() as usize, rgb.height() as usize],
                rgb.as_raw(),
            );
            if self.textures.len() >= 24 {
                self.textures.clear();
            }
            self.textures.insert(
                id,
                (
                    hash,
                    ui.ctx()
                        .load_texture(format!("sheet-{id}"), im, Default::default()),
                ),
            );
        }
        self.textures.get(&id).map(|x| x.1.clone())
    }
}
fn draw(
    ui: &egui::Ui,
    rect: Rect,
    p: &Page,
    number: &str,
    album: &str,
    guides: bool,
    texture: Option<Picture>,
) {
    if !rect.is_positive() || !ui.is_rect_visible(rect) {
        return;
    }
    let bleed = if guides { p.bleed } else { 0. };
    let (paper, z) = layout::paper(rect, p, guides);
    let painter = ui.painter();
    painter.rect_filled(paper.translate(vec2(1., 2.)), 0., Ink::from_black_alpha(30));
    painter.rect_filled(paper, 0., Ink::WHITE);
    let [l, t, r, b] = p.margin;
    let area = Rect::from_min_max(paper.min + vec2(l, t) * z, paper.max - vec2(r, b) * z);
    let ink = painter.with_clip_rect(area.intersect(ui.clip_rect()));
    let unit = area.width().min(area.height());
    if !p.plain {
        let f = unit * 0.032;
        let cover = p.cover && p.frame.is_none();
        let title_y = area.top()
            + if cover {
                area.height() * 0.43
            } else {
                unit * 0.075
            };
        if cover {
            ink.rect_filled(
                Rect::from_min_size(area.left_top(), vec2(unit * 0.15, unit * 0.018)),
                0.,
                ACCENT,
            );
            ink.text(
                area.right_bottom(),
                Align2::RIGHT_BOTTOM,
                number,
                FontId::monospace(f),
                ACCENT,
            );
        } else {
            ink.line_segment(
                [
                    area.left_top() + vec2(0., f * 1.65),
                    area.right_top() + vec2(0., f * 1.65),
                ],
                Stroke::new((unit * 0.002).max(0.5), GRAPHITE),
            );
            ink.text(
                area.right_top(),
                Align2::RIGHT_TOP,
                number,
                FontId::monospace(f),
                ACCENT,
            );
            ink.with_clip_rect(ink.clip_rect().intersect(Rect::from_min_max(
                area.min,
                area.max - vec2(f * (number.chars().count() + 2) as f32, 0.),
            )))
            .text(
                area.left_top(),
                Align2::LEFT_TOP,
                album,
                FontId::proportional(f),
                GRAPHITE,
            );
        }
        let mut font = if cover {
            unit * 0.14
        } else if p.frame.is_some() || p.facts.is_some() || p.drawing.is_some() || !p.review.is_empty() {
            unit * 0.06
        } else {
            unit * 0.108
        };
        let mut text = ink.layout_no_wrap(p.title.clone(), FontId::proportional(font), GRAPHITE);
        if text.size().x > area.width() {
            font *= area.width() / text.size().x;
            text = ink.layout_no_wrap(p.title.clone(), FontId::proportional(font), GRAPHITE);
        }
        ink.galley(egui::pos2(area.left(), title_y), text, GRAPHITE);
    }
    if !p.review.is_empty(){
        let top=area.top()+unit*0.19;
        let step=(area.bottom()-top)/14.;
        for (i,line) in p.review.iter().enumerate(){
            let y=top+step*i as f32;
            let col=if i==0{ACCENT}else{GRAPHITE};
            ink.line_segment([egui::pos2(area.left(),y),egui::pos2(area.right(),y)],Stroke::new(unit*0.0015,Ink::from_gray(215)));
            ink.text(egui::pos2(area.left(),y+step*0.5),Align2::LEFT_CENTER,format!("{:02}",i+1),FontId::monospace(unit*0.018),ACCENT);
            let x=area.left()+unit*0.065;
            let mut size=(step*0.41).min(unit*0.025);
            let mut g=ink.layout(line.clone(),FontId::proportional(size),col,area.right()-x);
            while g.size().y>step*0.93 && size>unit*0.008{
                size*=0.90;g=ink.layout(line.clone(),FontId::proportional(size),col,area.right()-x);
            }
            ink.galley(egui::pos2(x,y+(step-g.size().y)*0.5),g,col);
        }
    }else if let Some(drawing)=&p.drawing{
        drawing.draw(&ink,area,z);
    } else if let Some(facts) = &p.facts {
        facts.draw(&ink, area);
    } else if let Some(texture) = texture {
        let body = Rect::from_min_max(area.min + vec2(0., unit * 0.17), area.max);
        let dim = texture.1;
        let image = Rect::from_center_size(body.center(), dim * (body.size() / dim).min_elem());
        ink.image(
            texture.0,
            image,
            Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1., 1.)),
            Ink::WHITE,
        );
    } else if p.frame.is_some() && rect.width() > 100. {
        ink.text(
            area.center(),
            Align2::CENTER_CENTER,
            "Нет кадра",
            FontId::proportional(unit * 0.032),
            Ink::DARK_RED,
        );
    }
    if !guides {
        return;
    }
    if bleed > 0. {
        painter.rect_stroke(
            paper.expand(bleed * z),
            0.,
            Stroke::new(1_f32, Ink::from_rgb(220, 104, 89)),
        );
    }
    painter.rect_stroke(area, 0., Stroke::new(1_f32, ACCENT.gamma_multiply(0.65)));
    for (n, axis) in [(p.columns, vec2(1., 0.)), (p.rows, vec2(0., 1.))] {
        let cross = area.size() * (vec2(1., 1.) - axis);
        let gap = p.gap * z;
        for i in 1..n {
            let at = area.min + axis * ((area.size().dot(axis) + gap) * i as f32 / n as f32);
            painter.rect_filled(
                Rect::from_two_pos(at - axis * gap, at + cross),
                0.,
                ACCENT.gamma_multiply(0.075),
            );
            for pt in [at, at - axis * gap] {
                painter.line_segment(
                    [pt, pt + cross],
                    Stroke::new(0.6_f32, ACCENT.gamma_multiply(0.36)),
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reorder_preserves_links_and_renumbers() {
        let mut a = Album::new();
        a.prefix = "MP-".into();
        a.start = 9;
        a.pages[0].frame = Some(27);
        let id = a.pages[0].id;
        a.insert(0, true);
        assert_ne!(a.pages[1].id, id);
        assert_eq!(a.pages[1].frame, Some(27));
        a.insert(1, false);
        assert_eq!(a.pages[2].frame, None);
        a.move_page(0, 2);
        assert_eq!(a.pages[2].id, id);
        assert_eq!(a.number(0), "MP-09");
        assert_eq!(a.number(2), "MP-11");
    }
    #[test]
    fn valid_grid_after_resize() {
        let mut p = Page::new();
        for (name, w, h) in ISO {
            p.w = h;
            p.h = w;
            assert_eq!(p.format(), name);
        }
        p.w = 55.;
        p.h = 40.;
        p.margin = [50.; 4];
        p.gap = 150.;
        p.rows = 24;
        p.columns = 0;
        p.fit();
        assert_eq!(p.format(), "Свой формат");
        assert!(p.gap * 23. < p.h - p.margin[1] - p.margin[3]);
        assert_eq!(p.columns, 1);
    }
    #[test]
    fn multiple_albums_roundtrip_and_validation() {
        let b = Library(vec![Album::new(), Album::new()]);
        let mut copy: Library = serde_json::from_slice(&serde_json::to_vec(&b).unwrap()).unwrap();
        assert!(copy.validate().is_ok());
        copy.0[1].pages[0].id = copy.0[0].pages[0].id;
        assert!(copy.validate().is_err());
        copy.0[1].pages.clear();
        assert!(copy.validate().is_err());
    }
}

struct Original{
    orbit:crate::Orbit,scale:crate::Scale,locked:Option<crate::Scale>,parallel:bool,
    quality:u8,layers:u8,hide:bool,
}
#[derive(Default)]
struct RenderQueue{
    jobs:Vec<(u64,auto::Kind,bevy::prelude::Vec2,bevy::prelude::Vec2,f32)>,
    original:Option<Original>,wait:u8,pending:Option<(u64,u64)>,failed:bool,
}
impl Panel{
    // Do not change project geometry. Force the detailed LOD for clean render frames,
    // then restore the editor camera, quality and visibility even if a capture failed.
    pub(crate) fn render_step(&mut self,ctx:&egui::Context,state:&mut ImportState,atlas:&mut crate::Atlas,
        orbit:&mut crate::Orbit,studio:&mut crate::rendering::Studio,env:&crate::Environment,
        streets:&mut crate::StreetEditor,plan:&mut crate::Planning,views:&mut crate::views::Panel,commands:&mut bevy::prelude::Commands)->bool{
        let r=&mut self.render;
        if r.original.is_none()&&r.jobs.is_empty(){return false}
        ctx.request_repaint();
        streets.ui_blocked=true;streets.keyboard_blocked=true;streets.ui_dragging=false;
        if let Some((sheet,id))=r.pending{
            if views.busy(){return true}
            if state.views.frames().any(|f|f.0==id){
                if let Some(page)=state.albums.0.iter_mut().flat_map(|x|&mut x.pages).find(|p|p.id==sheet){
                    page.frame=Some(id);page.drawing=None;
                }
            }else{r.failed=true;}
            r.pending=None;r.jobs.pop();r.wait=0;
        }
        let Some(&(sheet,kind,center,extent,height))=r.jobs.last() else{
            views.restore_target(commands);
            if let Some(old)=r.original.take(){
                *orbit=old.orbit;atlas.scale=old.scale;atlas.locked=old.locked;
                studio.parallel=old.parallel;atlas.browser.hide_reference=old.hide;
                streets.quality=old.quality;plan.layer_mask=old.layers;plan.dirty=true;streets.dirty=true;
            }
            return true
        };
        if r.wait==0{
            if r.original.is_none(){
                r.original=Some(Original{orbit:orbit.clone(),scale:atlas.scale,locked:atlas.locked,parallel:studio.parallel,
                    quality:streets.quality,layers:plan.layer_mask,hide:atlas.browser.hide_reference});
                r.failed=false;
            }
            let aspect=1.65;
            if r.wait==0{views.restore_target(commands);views.sheet_target(commands,aspect);}
            atlas.scale=crate::Scale::Street;atlas.locked=Some(atlas.scale);
            atlas.browser.hide_reference=true;
            studio.parallel=kind==auto::Kind::Massing;
            orbit.top=false;
            orbit.pitch=if studio.parallel{0.87}else{0.57};
            orbit.yaw=if studio.parallel{0.42}else{-0.34};
            if extent.y>extent.x{orbit.yaw+=std::f32::consts::FRAC_PI_2;}
            let ground=state.terrain.height(center,state.origin).unwrap_or(0.);
            orbit.target=bevy::prelude::Vec3::new(center.x,ground+height*0.42,center.y);
            // Fit the eight corners in camera space with a margin for street widths.
            let (sy,cy)=orbit.yaw.sin_cos();
            let (sp,cp)=orbit.pitch.sin_cos();
            let mut distance=15_f32;
            for x in [-extent.x*0.5,extent.x*0.5]{
                for z in [-extent.y*0.5,extent.y*0.5]{
                    for y in [-height*0.42,height*0.58]{
                        let side=x*cy-z*sy;
                        let back=x*sy+z*cy;
                        let vertical=y*cp-back*sp;
                        let depth=if studio.parallel{0.}else{y*sp+back*cp};
                        distance=distance.max(depth+(side.abs()/aspect).max(vertical.abs())/0.365);
                    }
                }
            }
            orbit.distance=distance;
            streets.quality=2;plan.layer_mask=31;plan.dirty=true;streets.dirty=true;
        }
        r.wait+=1;
        if r.wait>=9{
            let name=if studio.parallel{"Аксонометрия"}else{"Перспектива"};
            let id=views.queue_album(ctx,state,atlas,orbit,studio,env,streets,plan,name);
            r.pending=Some((sheet,id));
        }
        true
    }
}
