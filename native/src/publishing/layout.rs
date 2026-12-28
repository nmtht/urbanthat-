use super::*;
use crate::views::Book;
use egui::{pos2, Vec2};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub(super) enum Kind {
    View,
    Image,
    Text,
    Table,
    Chart,
    Legend,
    North,
    Scale,
}
use Kind::*;
impl Kind{
    fn title(self)->&'static str{match self{
        View=>"Вид",Image=>"Изображение",Text=>"Текст",Table=>"Таблица",
        Chart=>"Диаграмма",Legend=>"Легенда",North=>"Север",Scale=>"Масштаб",
    }}
}
#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Block {
    id: u64,
    pub kind: Kind,
    xy: [f32; 2],
    wh: [f32; 2],
    pub source: Option<u64>,
    pub text: String,
    color: [u8; 3],
    pt: f32,
    align: u8,
    white: bool,
    fill: bool,
    zoom: f32,
    pan: [f32; 2],
}
impl Block {
    fn new(kind: Kind, p: &Page) -> Self {
        let text = match kind {
            Text => "Название проекта",
            Table => "Зона;Площадь\nА;120 м²\nБ;80 м²",
            Chart => "А;60\nБ;40",
            Legend => "Проект;6969FF\nОзеленение;65A78C\nОкружение;AAAAAA",
            _ => "",
        };
        let [l, t, r, b] = p.margin;
        let width = p.w - l - r;
        let height = p.h - t - b;
        let (w, h) = match kind {
            North => (0.08, 0.16),
            Scale => (0.25, 0.1),
            Text => (0.5, 0.14),
            View | Image => (0.55, 0.56),
            _ => (0.36, 0.33),
        };
        let offset = (p.blocks.len() % 6) as f32 * 4.;
        let mut block = Self {
            id: new_id(),
            kind,
            xy: [l + offset, t + height * 0.2 + offset],
            wh: [width * w, height * h],
            source: None,
            text: text.into(),
            color: if kind == Chart {
                [105, 105, 255]
            } else {
                [32; 3]
            },
            pt: if kind == Text { 24. } else { 12. },
            align: 0,
            white: matches!(kind, Chart | Table | Legend | Scale),
            fill: false,
            zoom: 1.,
            pan: [0.5; 2],
        };
        block.fit(p.w, p.h);
        block
    }
    pub(super) fn scale_ratio(&self, p: &Page, views: &Book) -> Option<f32> {
        if self.kind == Scale {
            self.source
                .and_then(|id| map_span(p, views, id))
                .map(|m| m * 1000.)
        } else {
            None
        }
    }
    pub fn fit(&mut self, w: f32, h: f32) {
        for (i, d) in [w, h].into_iter().enumerate() {
            self.wh[i] = self.wh[i].clamp(3., d);
            self.xy[i] = self.xy[i].clamp(0., d - self.wh[i]);
        }
    }
    fn rect(&self, paper: Rect, z: f32) -> Rect {
        Rect::from_min_size(paper.min + Vec2::from(self.xy) * z, Vec2::from(self.wh) * z)
    }
    fn image_size(&self, dim: Vec2) -> Vec2 {
        let ratio = Vec2::from(self.wh) / dim;
        dim * if self.fill {
            ratio.max_elem() * self.zoom
        } else {
            ratio.min_elem()
        }
    }
    fn paint_missing(&self, ink: &egui::Painter, r: Rect, msg: &str) {
        ink.rect_stroke(r, 0., Stroke::new(1_f32, Ink::DARK_RED));
        ink.text(
            r.center(),
            Align2::CENTER_CENTER,
            msg,
            FontId::proportional(12.),
            Ink::DARK_RED,
        );
    }
    pub fn paint(
        &self,
        ui: &egui::Ui,
        paper: Rect,
        z: f32,
        image: Option<Picture>,
        p: &Page,
        views: &Book,
    ) {
        let r = self.rect(paper, z);
        let ink = ui.painter().with_clip_rect(r.intersect(ui.clip_rect()));
        if self.white {
            ink.rect_filled(r, 0., Ink::WHITE);
        }
        let [red, g, b] = self.color;
        let c = Ink::from_rgb(red, g, b);
        let font = FontId::proportional((self.pt * z * 25.4 / 72.).max(0.5));
        match self.kind {
            View | Image => {
                let Some(tex) = image else {
                    return self.paint_missing(&ink, r, "Нет изображения");
                };
                let size = self.image_size(tex.1) * z;
                let origin = r.min
                    + (r.size() - size)
                        * if self.fill {
                            Vec2::from(self.pan)
                        } else {
                            Vec2::splat(0.5)
                        };
                ink.image(
                    tex.0,
                    Rect::from_min_size(origin, size),
                    Rect::from_min_max(pos2(0., 0.), pos2(1., 1.)),
                    Ink::WHITE,
                );
            }
            Text => {
                let mut job = egui::text::LayoutJob::simple(self.text.clone(), font, c, r.width());
                job.halign =
                    [egui::Align::Min, egui::Align::Center, egui::Align::Max][self.align as usize];
                let galley = ink.layout_job(job);
                ink.galley(
                    [r.left_top(), r.center_top(), r.right_top()][self.align as usize],
                    galley,
                    c,
                );
            }
            North => {
                let u = (r.width() * 0.5).min(r.height() * 0.28);
                let a = r.center() + vec2(0., u * 0.5);
                ink.text(
                    a - vec2(0., u),
                    Align2::CENTER_BOTTOM,
                    "N",
                    FontId::proportional(u * 0.7),
                    c,
                );
                ink.add(egui::Shape::convex_polygon(
                    vec![
                        a - vec2(0., u),
                        a + vec2(u * 0.35, u),
                        a + vec2(-u * 0.35, u),
                    ],
                    c,
                    Stroke::NONE,
                ));
            }
            Scale => {
                let Some(m) = self.source.and_then(|id| map_span(p, views, id)) else {
                    return self.paint_missing(&ink, r, "Связать с картой");
                };
                let length = nice(m * r.width() / z * 0.9);
                let w = length / m * z;
                let a = r.left_center() + vec2(r.width() * 0.05, r.height() * 0.18);
                ink.line_segment([a, a + vec2(w, 0.)], Stroke::new((z * 0.9).max(0.5), c));
                for pt in [a, a + vec2(w, 0.)] {
                    ink.line_segment(
                        [pt - vec2(0., z), pt + vec2(0., z)],
                        Stroke::new(z * 0.5, c),
                    );
                }
                ink.text(
                    a - vec2(0., z),
                    Align2::LEFT_BOTTOM,
                    if length >= 1000. {
                        format!("{} км", length / 1000.)
                    } else {
                        format!("{length} м")
                    },
                    font,
                    c,
                );
            }
            Table | Legend | Chart => {
                let lines: Vec<_> = self.text.lines().take(100).collect();
                let h = r.height() / lines.len().max(1) as f32;
                let num = |line: &str| {
                    line.split_once(';')
                        .and_then(|x| x.1.trim().parse::<f32>().ok())
                        .filter(|v| v.is_finite() && *v >= 0.)
                };
                let max = lines
                    .iter()
                    .filter_map(|s| num(s))
                    .fold(0_f32, f32::max)
                    .max(f32::EPSILON);
                let cols = lines
                    .iter()
                    .map(|s| s.split(';').count())
                    .max()
                    .unwrap_or(1);
                for (i, line) in lines.into_iter().enumerate() {
                    let a = r.min + vec2(0., i as f32 * h);
                    let row = Rect::from_min_size(a, vec2(r.width(), h));
                    let painter = ink.with_clip_rect(row.intersect(ink.clip_rect()));
                    let (name, value) = line.split_once(';').unwrap_or((line, ""));
                    match self.kind {
                        Table => {
                            let w = r.width() / cols as f32;
                            if i == 0 {
                                painter.rect_filled(row, 0., c);
                            }
                            for (j, cell) in line.split(';').enumerate() {
                                let cell_rect =
                                    Rect::from_min_size(a + vec2(j as f32 * w, 0.), vec2(w, h));
                                painter
                                    .with_clip_rect(cell_rect.intersect(painter.clip_rect()))
                                    .text(
                                        cell_rect.left_center() + vec2(z, 0.),
                                        Align2::LEFT_CENTER,
                                        cell,
                                        font.clone(),
                                        if i == 0 { Ink::WHITE } else { c },
                                    );
                            }
                            painter.line_segment(
                                [row.left_bottom(), row.right_bottom()],
                                Stroke::new(1_f32, c),
                            );
                        }
                        Chart => {
                            painter.text(
                                row.left_center(),
                                Align2::LEFT_CENTER,
                                name,
                                font.clone(),
                                GRAPHITE,
                            );
                            if let Some(v) = num(line) {
                                painter.rect_filled(
                                    Rect::from_min_size(
                                        a + vec2(r.width() * 0.32, h * 0.23),
                                        vec2(r.width() * 0.48 * v / max, h * 0.54),
                                    ),
                                    0.,
                                    c,
                                );
                            }
                            painter.text(
                                row.right_center(),
                                Align2::RIGHT_CENTER,
                                if num(line).is_some() { value } else { "?" },
                                font.clone(),
                                GRAPHITE,
                            );
                        }
                        _ => {
                            let d = (font.size * 0.85).min(h * 0.7);
                            painter.rect_filled(
                                Rect::from_center_size(
                                    row.left_center() + vec2(d, 0.),
                                    Vec2::splat(d),
                                ),
                                0.,
                                swatch(value).unwrap_or(c),
                            );
                            painter.text(
                                row.left_center() + vec2(d * 2., 0.),
                                Align2::LEFT_CENTER,
                                name,
                                font.clone(),
                                c,
                            );
                        }
                    }
                }
            }
        }
    }
}
// Ground metres per millimetre of printed map, before clipping the image.
pub(super) fn map_span(p: &Page, views: &Book, id: u64) -> Option<f32> {
    let b = p.blocks.iter().find(|b| b.id == id && b.kind == View)?;
    let (meters, aspect) = views.map_dimensions(b.source?)?;
    Some(meters / b.image_size(vec2(aspect, 1.)).y)
}
fn swatch(value: &str) -> Option<Ink> {
    Ink::from_hex(&format!("#{}", value.trim().trim_start_matches('#'))).ok()
}
fn nice(n: f32) -> f32 {
    let base = 10_f32.powf(n.log10().floor());
    base * if n / base >= 5. {
        5.
    } else if n / base >= 2. {
        2.
    } else {
        1.
    }
}
pub(super) fn paper(rect: Rect, p: &Page, guides: bool) -> (Rect, f32) {
    let bleed = if guides { p.bleed } else { 0. };
    let size = vec2(p.w, p.h);
    let z = (rect.size() / (size + Vec2::splat(2. * bleed))).min_elem();
    (Rect::from_center_size(rect.center(), size * z), z)
}
pub(super) fn valid(p: &Page) -> bool {
    let mut ids = HashSet::new();
    p.blocks.iter().all(|b| {
        b.id != 0
            && ids.insert(b.id)
            && b.align < 3
            && (1.0..=8.).contains(&b.zoom)
            && (4.0..=240.).contains(&b.pt)
            && b.pan.iter().all(|x| (0.0..=1.).contains(x))
            && [p.w, p.h]
                .into_iter()
                .enumerate()
                .all(|(i, d)| b.xy[i] >= 0. && b.wh[i] >= 3. && b.xy[i] + b.wh[i] <= d + 0.001)
    })
}
#[derive(Default)]
pub(super) struct Editor {
    pub active: bool,
    selection: Option<(u64, u64)>,
    free: bool,
    drag: Option<(u64, egui::Pos2, Block, bool)>,
    images: HashMap<String, (Option<std::time::SystemTime>, Option<egui::TextureHandle>)>,
}
impl Editor {
    pub fn external(&mut self, ui: &egui::Ui, path: &str) -> Option<egui::TextureHandle> {
        let path = path.trim().trim_matches('"');
        let meta = std::fs::metadata(path).ok()?;
        if !meta.is_file() || meta.len() > 64 * 1024 * 1024 {
            return None;
        }
        let time = meta.modified().ok();
        if let Some((old, tex)) = self.images.get(path) {
            if *old == time {
                return tex.clone();
            }
        }
        let load = || {
            let reader = image::ImageReader::open(path)
                .ok()?
                .with_guessed_format()
                .ok()?;
            if !matches!(
                reader.format(),
                Some(image::ImageFormat::Png | image::ImageFormat::Jpeg)
            ) {
                return None;
            }
            let (w, h) = reader.into_dimensions().ok()?;
            if w as u64 * h as u64 > 48000000 {
                return None;
            }
            let img = image::open(path).ok()?;
            let img = if w.max(h) > 2048 {
                img.thumbnail(2048, 2048)
            } else {
                img
            }
            .to_rgba8();
            let color = egui::ColorImage::from_rgba_unmultiplied(
                [img.width() as usize, img.height() as usize],
                img.as_raw(),
            );
            Some(ui.ctx().load_texture(path, color, Default::default()))
        };
        let tex = load();
        if self.images.len() >= 24 {
            self.images.clear();
        }
        self.images.insert(path.into(), (time, tex.clone()));
        tex
    }
    fn selected(&self, p: &Page) -> Option<usize> {
        p.blocks
            .iter()
            .position(|b| self.selection == Some((p.id, b.id)))
    }
    pub fn controls(&mut self, ui: &mut egui::Ui, p: &mut Page, views: &Book) {
        ui.horizontal(|ui| {
            ui.checkbox(&mut p.plain, "Скрыть заголовок");
            ui.checkbox(&mut self.free, "Свободный сдвиг");
        });
        if let Some(id) = p.frame {
            if ui.button("Преобразовать вид в блок").clicked() {
                let [l, t, r, b] = p.margin;
                let mut block = Block::new(View, p);
                block.source = Some(id);
                let dim = vec2(p.w - l - r, p.h - t - b);
                let gap = dim.min_elem() * 0.17;
                block.xy = [l, t + gap];
                block.wh = [dim.x, dim.y - gap];
                block.fit(p.w, p.h);
                p.frame = None;
                self.selection = Some((p.id, block.id));
                p.blocks.insert(0, block);
            }
        }
        ui.strong("Добавить блок");
        ui.horizontal_wrapped(|ui| {
            for k in [View, Image, Text, Table, Chart, Legend, North, Scale] {
                if ui.button(k.title()).clicked() {
                    let mut b = Block::new(k, p);
                    if k == View {
                        b.source = views.frames().next().map(|x| x.0)
                    }
                    if k == Scale {
                        b.source = p
                            .blocks
                            .iter()
                            .rev()
                            .find(|x| {
                                x.kind == View
                                    && x.source.and_then(|id| views.map_dimensions(id)).is_some()
                            })
                            .map(|x| x.id)
                    }
                    self.selection = Some((p.id, b.id));
                    p.blocks.push(b);
                }
            }
        });
        ui.separator();
        let maps: Vec<_> = p
            .blocks
            .iter()
            .enumerate()
            .filter(|(_, b)| {
                b.kind == View && b.source.and_then(|id| views.map_dimensions(id)).is_some()
            })
            .map(|(i, b)| (i + 1, b.id))
            .collect();
        let mut missing =
            usize::from(p.frame.is_some() && !views.frames().any(|f| Some(f.0) == p.frame));
        for b in &p.blocks {
            let bad = match b.kind {
                View => !views.frames().any(|f| Some(f.0) == b.source),
                Image => self.external(ui, &b.text).is_none(),
                Scale => !maps.iter().any(|x| Some(x.1) == b.source),
                _ => false,
            };
            if bad {
                missing += 1;
            }
        }
        if missing > 0 {
            ui.colored_label(
                Ink::from_rgb(201, 86, 42),
                format!("Нет связей {missing}"),
            );
        }
        egui::ComboBox::from_id_salt("blocks")
            .selected_text(self.selected(p).map_or_else(
                || "Выбрать блок".to_owned(),
                |i| format!("{} · {}", i + 1, p.blocks[i].kind.title()),
            ))
            .show_ui(ui, |ui| {
                for (j, b) in p.blocks.iter().enumerate().rev() {
                    ui.selectable_value(
                        &mut self.selection,
                        Some((p.id, b.id)),
                        format!("{} · {}", j + 1, b.kind.title()),
                    );
                }
            });
        let Some(i) = self.selected(p) else {
            ui.small("Выберите блок. Меняйте размер за правый нижний угол.");
            return;
        };
        ui.horizontal_wrapped(|ui| {
            if ui.add_enabled(i > 0, egui::Button::new("Опустить")).clicked() {
                p.blocks.swap(i, i - 1)
            }
            if ui
                .add_enabled(i + 1 < p.blocks.len(), egui::Button::new("Поднять"))
                .clicked()
            {
                p.blocks.swap(i, i + 1)
            }
            if ui.button("Копировать").clicked() {
                let mut b = p.blocks[i].clone();
                b.id = new_id();
                b.xy = b.xy.map(|x| x + 5.);
                b.fit(p.w, p.h);
                self.selection = Some((p.id, b.id));
                p.blocks.push(b);
            }
            if ui.button("Удалить").clicked() {
                p.blocks.remove(i);
                self.selection = p.blocks.last().map(|b| (p.id, b.id));
            }
        });
        let Some(i) = self.selected(p) else { return };
        let b = &mut p.blocks[i];
        ui.separator();
        ui.small("Положение и размер, мм");
        egui::Grid::new("block_rect").num_columns(2).show(ui, |ui| {
            for (pair, labels) in [(&mut b.xy, ["X ", "Y "]), (&mut b.wh, ["W ", "H "])] {
                for j in 0..2 {
                    ui.add(
                        egui::DragValue::new(&mut pair[j])
                            .speed(0.25)
                            .prefix(labels[j]),
                    );
                }
                ui.end_row();
            }
        });
        ui.horizontal_wrapped(|ui| {
            for (axis, labels) in [["Слева", "По центру", "Справа"], ["Сверху", "По середине", "Снизу"]]
                .iter()
                .enumerate()
            {
                for (j, label) in labels.iter().enumerate() {
                    if ui.small_button(*label).clicked() {
                        let start = p.margin[axis];
                        let space = [p.w, p.h][axis] - p.margin[axis + 2] - start - b.wh[axis];
                        b.xy[axis] = start + space * j as f32 * 0.5;
                    }
                }
            }
        });
        b.fit(p.w, p.h);
        ui.checkbox(&mut b.white, "Белый фон");
        ui.separator();
        match b.kind {
            View | Image => {
                if b.kind == Image {
                    ui.small("PNG / JPEG · вставьте путь или перетащите файл");
                    ui.text_edit_singleline(&mut b.text);
                    if let Some(path) =
                        ui.input(|i| i.raw.dropped_files.first().and_then(|f| f.path.clone()))
                    {
                        b.text = path.to_string_lossy().into_owned();
                    }
                } else {
                    let label = views
                        .frames()
                        .find(|x| Some(x.0) == b.source)
                        .map_or("Выбрать кадр", |x| x.1);
                    egui::ComboBox::from_id_salt("block_source")
                        .selected_text(label)
                        .show_ui(ui, |ui| {
                            for (id, name, _) in views.frames() {
                                ui.push_id(id, |ui| {
                                    ui.selectable_value(&mut b.source, Some(id), name)
                                });
                            }
                        });
                }
                ui.checkbox(&mut b.fill, "Заполнить с обрезкой");
                if b.fill {
                    ui.add(egui::Slider::new(&mut b.zoom, 1.0..=8.).text("Масштаб"));
                    ui.add(egui::Slider::new(&mut b.pan[0], 0.0..=1.).text("Сдвиг X"));
                    ui.add(egui::Slider::new(&mut b.pan[1], 0.0..=1.).text("Сдвиг Y"));
                }
                return;
            }
            Scale => {
                ui.small("Блок карты");
                for (n, id) in maps {
                    ui.selectable_value(&mut b.source, Some(id), format!("Вид {n}"));
                }
            }
            North => {
                ui.small("Север вверху");
            }
            k => {
                ui.small(match k {
                    Table => "Каждая строка отдельно · разделитель ячеек — точка с запятой",
                    Chart => "Подпись;значение · один столбец на строку",
                    Legend => "Подпись;цвет HEX · один элемент на строку",
                    _ => "Текст",
                });
                ui.add(
                    egui::TextEdit::multiline(&mut b.text)
                        .desired_rows(4)
                        .desired_width(ui.available_width()),
                );
                if k == Text {
                    ui.horizontal(|ui| {
                        for (j, label) in ["Слева", "По центру", "Справа"].iter().enumerate() {
                            ui.selectable_value(&mut b.align, j as u8, *label);
                        }
                    });
                }
            }
        }
        ui.horizontal(|ui| {
            ui.color_edit_button_srgb(&mut b.color);
            if b.kind != North {
                ui.add(
                    egui::DragValue::new(&mut b.pt)
                        .range(4.0..=240.)
                        .suffix(" пт"),
                );
            }
        });
    }
    pub fn interact(&mut self, ui: &mut egui::Ui, rect: Rect, p: &mut Page, guides: bool) {
        if !rect.is_positive() {
            return;
        }
        let (paper, z) = paper(rect, p, guides);
        let response = ui.interact(
            paper,
            ui.id().with(("canvas", p.id)),
            egui::Sense::click_and_drag(),
        );
        if response.clicked() || response.drag_started() {
            if let Some(pt) = ui
                .input(|i| i.pointer.press_origin())
                .or(response.interact_pointer_pos())
            {
                let resizing = self
                    .selected(p)
                    .filter(|&i| p.blocks[i].rect(paper, z).max.distance(pt) < 11.);
                let hit = resizing
                    .or_else(|| p.blocks.iter().rposition(|b| b.rect(paper, z).contains(pt)));
                self.selection = hit.map(|i| (p.id, p.blocks[i].id));
                self.drag = hit.map(|i| (p.id, pt, p.blocks[i].clone(), resizing.is_some()));
            }
        }
        if response.dragged() {
            if let (Some((page, start, original, resize)), Some(pt), Some(i)) = (
                &self.drag,
                response.interact_pointer_pos(),
                self.selected(p),
            ) {
                if *page == p.id && original.id == p.blocks[i].id {
                    let delta = (pt - *start) / z;
                    let mut b = original.clone();
                    for axis in 0..2 {
                        let edge = b.xy[axis] + if *resize { b.wh[axis] } else { 0. } + delta[axis];
                        let value = if self.free {
                            edge
                        } else {
                            snap(p, i, axis, edge, *resize, 5. / z)
                        };
                        if *resize {
                            b.wh[axis] = (value - b.xy[axis])
                                .clamp(3., ([p.w, p.h][axis] - b.xy[axis]).max(3.));
                        } else {
                            b.xy[axis] = value
                        }
                    }
                    b.fit(p.w, p.h);
                    p.blocks[i] = b;
                }
            }
        } else if !response.drag_started() {
            self.drag = None
        }
        if let Some(i) = self.selected(p) {
            let r = p.blocks[i].rect(paper, z);
            ui.painter()
                .rect_stroke(r, 0., Stroke::new(1.5_f32, ACCENT));
            ui.painter()
                .rect_filled(Rect::from_center_size(r.max, Vec2::splat(11.)), 1., ACCENT);
        }
    }
}
fn snap(p: &Page, i: usize, axis: usize, edge: f32, resize: bool, tolerance: f32) -> f32 {
    let start = p.margin[axis];
    let end = [p.w, p.h][axis] - p.margin[axis + 2];
    let count = [p.columns, p.rows][axis];
    let mut points = vec![start, end, (start + end) * 0.5];
    for n in 1..count {
        let x = start + (end - start + p.gap) * n as f32 / count as f32;
        points.extend([x, x - p.gap]);
    }
    for (j, b) in p.blocks.iter().enumerate() {
        if i != j {
            points.extend([
                b.xy[axis],
                b.xy[axis] + b.wh[axis],
                b.xy[axis] + b.wh[axis] * 0.5,
            ]);
        }
    }
    let width = if resize { 0. } else { p.blocks[i].wh[axis] };
    points
        .into_iter()
        .flat_map(|x| [x, x - width, x - width * 0.5])
        .filter(|x| (*x - edge).abs() <= tolerance)
        .min_by(|a, b| (a - edge).abs().total_cmp(&(b - edge).abs()))
        .unwrap_or(edge)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fit_crop_and_scale() {
        let mut b = Block::new(View, &Page::new());
        b.wh = [100., 100.];
        assert_eq!(b.image_size(vec2(2., 1.)), vec2(100., 50.));
        b.fill = true;
        b.zoom = 2.;
        assert_eq!(b.image_size(vec2(2., 1.)), vec2(400., 200.));
        assert_eq!(nice(7890.), 5000.);
        assert_eq!(nice(33.), 20.);
    }
    #[test]
    fn blocks_survive_copy_and_roundtrip() {
        let mut a = Album::new();
        let p = &mut a.pages[0];
        let map = Block::new(View, p);
        let mut scale = Block::new(Scale, p);
        scale.source = Some(map.id);
        p.blocks.extend([map, scale]);
        a.insert(0, true);
        a.insert(1, false);
        let data = serde_json::to_vec(&a).unwrap();
        let a: Album = serde_json::from_slice(&data).unwrap();
        assert_eq!(a.pages[1].blocks[1].source, Some(a.pages[1].blocks[0].id));
        assert!(a.pages[2].blocks.is_empty());
        assert!(Library(vec![a]).validate().is_ok());
    }
    #[test]
    fn bounds_snapping_and_validation() {
        let mut p = Page::new();
        let mut b = Block::new(Text, &p);
        b.xy = [-1., 999.];
        b.wh = [50., 10.];
        b.fit(p.w, p.h);
        assert_eq!(b.xy, [0., 287.]);
        p.blocks.push(b);
        assert_eq!(snap(&p, 0, 0, 19., false, 2.), 18.);
        assert_eq!(snap(&p, 0, 0, 24., false, 2.), 24.);
        assert!(valid(&p));
        p.blocks[0].align = 9;
        assert!(!valid(&p));
    }
    #[test]
    fn legend_parses_both_hex_forms() {
        assert_eq!(swatch("6969FF"), Some(ACCENT));
        assert_eq!(swatch("#6969FF"), Some(ACCENT));
        assert!(swatch("invalid").is_none());
    }
    #[test]
    fn external_png_and_missing_link() {
        let path = std::env::temp_dir().join(format!("layout-{}.png", new_id()));
        image::RgbaImage::new(2, 2).save(&path).unwrap();
        let mut editor = Editor::default();
        let ctx = egui::Context::default();
        let _ = ctx.run(Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                assert!(editor.external(ui, path.to_str().unwrap()).is_some());
                std::fs::remove_file(&path).unwrap();
                assert!(editor.external(ui, path.to_str().unwrap()).is_none());
            });
        });
    }
}
