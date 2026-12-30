//! Replay the sheet painter without editor overlays. Keep text and linework
//! independent of the requested bitmap resolution.
use super::*;
use crate::views::Book;
use egui::{Shape, TextureId};
use pdf_writer::{Content, Finish, Name, Pdf, Ref};
use resvg::{tiny_skia, usvg};
use std::{
    collections::{HashMap, HashSet},
    fmt::Write as _,
    fs,
    path::{Path, PathBuf},
    sync::{mpsc, Mutex},
};

const U: f32 = 4.; // layout units per mm
const PT: f32 = 72. / 25.4;
const FONTS: [(&str, &[u8]); 2] = [
    (
        "IBM Plex Sans",
        include_bytes!("../../assets/starter/fonts/IBMPlexSans-Regular.ttf"),
    ),
    (
        "IBM Plex Mono",
        include_bytes!("../../assets/starter/fonts/IBMPlexMono-Regular.ttf"),
    ),
];
type JobResult = Result<String, String>;

fn xml(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_control() || *c == '\t')
        .collect::<String>()
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}
fn rgb(c: Ink) -> String {
    let [r,g,b,_]=c.to_srgba_unmultiplied();
    format!("#{r:02x}{g:02x}{b:02x}")
}
fn bounds(r: Rect) -> String {
    format!(
        "x='{}' y='{}' width='{}' height='{}'",
        r.left(),
        r.top(),
        r.width(),
        r.height()
    )
}

struct Source {
    data: String,
    size: egui::Vec2,
}
fn source(data: Vec<u8>) -> Result<Source, String> {
    let reader = image::ImageReader::new(std::io::Cursor::new(&data))
        .with_guessed_format()
        .map_err(|e| e.to_string())?;
    let mime = match reader.format() {
        Some(image::ImageFormat::Png) => "png",
        Some(image::ImageFormat::Jpeg) => "jpeg",
        _ => return Err("Нужен PNG или JPEG".into()),
    };
    let (w, h) = reader.into_dimensions().map_err(|e| e.to_string())?;
    if w == 0 || h == 0 || w as u64 * h as u64 > 48_000_000 {
        return Err("Ошибка изображения или больше 48 Мп".into());
    }
    image::load_from_memory(&data).map_err(|e| e.to_string())?;
    Ok(Source {
        data: format!("data:image/{mime};base64,{}", STANDARD.encode(data)),
        size: vec2(w as f32, h as f32),
    })
}
fn load_frame(views: &Book, id: Option<u64>) -> Result<Source, String> {
    let (_, _, data) = views
        .frames()
        .find(|f| Some(f.0) == id)
        .ok_or("Нет сохранённого вида")?;
    source(STANDARD.decode(data).map_err(|e| e.to_string())?)
}
fn load_image(path: &str) -> Result<Source, String> {
    let path = path.trim().trim_matches('"');
    let meta = fs::metadata(path).map_err(|e| format!("{path} · {e}"))?;
    if !meta.is_file() || meta.len() > 64 * 1024 * 1024 {
        return Err(format!("Ошибка файла или больше 64 МиБ · {path}"));
    }
    source(fs::read(path).map_err(|e| e.to_string())?)
}

fn svg(album: &Album, index: usize, views: &Book, report: &mut String) -> Result<String, String> {
    let p = &album.pages[index];
    let mut images = HashMap::new();
    let mut register = |s: Source| {
        let id = TextureId::User(images.len() as u64);
        let dim = s.size;
        images.insert(id, s);
        (id, dim)
    };
    let main = p
        .frame
        .map(|id| load_frame(views, Some(id)).map(&mut register))
        .transpose()?;
    let mut pics = Vec::new();
    for b in &p.blocks {
        pics.push(match b.kind {
            layout::Kind::View => Some(register(load_frame(views, b.source)?)),
            layout::Kind::Image => Some(register(load_image(&b.text)?)),
            layout::Kind::Scale => {
                let ratio = b
                    .scale_ratio(p, views)
                    .ok_or("Для линейки нужен план")?;
                writeln!(report, "Масштаб карты 1:{ratio:.1} при печати 100 %").unwrap();
                None
            }
            _ => None,
        });
    }
    let rect = Rect::from_min_size(egui::Pos2::ZERO, vec2(p.w, p.h) * U);
    let ctx = egui::Context::default();
    crate::editor::configure_workspace_fonts(&ctx);
    let result = ctx.run(
        egui::RawInput {
            screen_rect: Some(rect),
            max_texture_side: Some(8192),
            ..Default::default()
        },
        |ctx| {
            let ui = egui::Ui::new(
                ctx.clone(),
                egui::LayerId::background(),
                egui::Id::new("print"),
                egui::UiBuilder::new().max_rect(rect),
            );
            draw(&ui, rect, p, &album.number(index), &album.name, false, main);
            for (b, pic) in p.blocks.iter().zip(&pics) {
                b.paint(&ui, rect, U, *pic, p, views);
            }
        },
    );
    let mut out=format!("<svg xmlns='http://www.w3.org/2000/svg' xmlns:xlink='http://www.w3.org/1999/xlink' width='{}mm' height='{}mm' viewBox='0 0 {} {}'><style>",p.w,p.h,rect.width(),rect.height());
    for (family, data) in FONTS {
        write!(out,"@font-face{{font-family:'{family}';src:url(data:font/ttf;base64,{}) format('truetype');}}",STANDARD.encode(data)).unwrap();
    }
    out.push_str("</style><metadata>");
    out.push_str(&xml(include_str!(
        "../../assets/starter/fonts/IBMPlex-OFL.txt"
    )));
    out.push_str("</metadata>");
    let mut texts = 0;
    for (i, job) in result.shapes.into_iter().enumerate() {
        let clip = job.clip_rect.intersect(rect);
        if !clip.is_positive() {
            continue;
        }
        // Avoid allocating a raster mask for every glyph run already inside its box.
        let clipped = clip != rect && !clip.contains_rect(job.shape.visual_bounding_rect());
        if clipped {
            write!(
                out,
                "<clipPath id='c{i}'><rect {}/></clipPath><g clip-path='url(#c{i})'>",
                bounds(clip)
            )
            .unwrap();
        }
        match job.shape {
            Shape::Noop => {}
            Shape::Rect(r) => {
                if r.fill.a() > 0 {
                    write!(
                        out,
                        "<rect {} fill='{}' fill-opacity='{}'/>",
                        bounds(r.rect),
                        rgb(r.fill),
                        r.fill.a() as f32 / 255.
                    )
                    .unwrap();
                }
                if r.stroke.width > 0. {
                    write!(
                        out,
                        "<rect {} fill='none' stroke='{}' stroke-width='{}'/>",
                        bounds(r.rect),
                        rgb(r.stroke.color),
                        r.stroke.width
                    )
                    .unwrap();
                }
            }
            Shape::LineSegment {
                points: [a, b],
                stroke,
            } => write!(
                out,
                "<path d='M {} {} L {} {}' stroke='{}' stroke-width='{}'/>",
                a.x,
                a.y,
                b.x,
                b.y,
                rgb(match stroke.color {
                    egui::epaint::ColorMode::Solid(c) => c,
                    _ => return Err("Неизвестный штрих".into()),
                }),
                stroke.width
            )
            .unwrap(),
            Shape::Path(path) => {
                write!(out, "<polygon fill='{}' fill-opacity='{}' points='", rgb(path.fill),path.fill.a() as f32/255.).unwrap();
                for q in path.points {
                    write!(out, "{},{} ", q.x, q.y).unwrap();
                }
                out.push_str("'/>");
            }
            Shape::Text(t) => {
                let format = &t.galley.job.sections[0].format;
                let family = if format.font_id.family == egui::FontFamily::Monospace {
                    FONTS[1].0
                } else {
                    FONTS[0].0
                };
                let c = t
                    .override_text_color
                    .unwrap_or(if format.color == Ink::PLACEHOLDER {
                        t.fallback_color
                    } else {
                        format.color
                    });
                for row in &t.galley.rows {
                    let Some(first) = row.glyphs.first() else {
                        continue;
                    };
                    let start = t.pos + first.pos.to_vec2();
                    let text: String = row.glyphs.iter().map(|g| g.chr).collect();
                    write!(out,"<text xml:space='preserve' x='{}' y='{}' font-family='{family}' font-size='{}' fill='{}'>{}</text>",start.x,start.y,format.font_id.size,rgb(c),xml(&text)).unwrap();
                    if !text.trim().is_empty() {
                        texts += 1;
                    }
                }
            }
            // Territory fills are triangulated, untextured meshes. Emit a single
            // vector path to keep adjacent triangles seamless and preserve opacity.
            Shape::Mesh(mesh) if mesh.texture_id==TextureId::default() => {
                if let Some(first)=mesh.vertices.first(){
                    let ink=first.color;
                    if mesh.vertices.iter().any(|v|v.color!=ink)||!mesh.is_valid(){return Err("Проверьте заливку на листе".into())}
                    write!(out,"<path fill='{}' fill-opacity='{}' d='",rgb(ink),ink.a() as f32/255.).unwrap();
                    for t in mesh.indices.chunks_exact(3){
                        let point=|i:usize|mesh.vertices[t[i] as usize].pos;
                        let (a,b,c)=(point(0),point(1),point(2));
                        write!(out,"M {} {} L {} {} {} {} Z ",a.x,a.y,b.x,b.y,c.x,c.y).unwrap();
                    }
                    out.push_str("'/>");
                }
            }
            Shape::Circle(c)=>{
                write!(out,"<circle cx='{}' cy='{}' r='{}' fill='{}' fill-opacity='{}' stroke='{}' stroke-width='{}' stroke-opacity='{}'/>",c.center.x,c.center.y,c.radius,rgb(c.fill),c.fill.a() as f32/255.,rgb(c.stroke.color),c.stroke.width,c.stroke.color.a() as f32/255.).unwrap();
            }
            Shape::Mesh(mesh) => {
                let img = images.get(&mesh.texture_id).ok_or("Изображение не зарегистрировано")?;
                let r = mesh.calc_bounds();
                let ppi = img.size.x * 25.4 * U / r.width();
                writeln!(
                    report,
                    "Изображение {:.1} пикс./дюйм{}",
                    ppi,
                    if ppi < 150. { " · низкое разрешение" } else { "" }
                )
                .unwrap();
                write!(
                    out,
                    "<image {} preserveAspectRatio='none' xlink:href='{}'/>",
                    bounds(r),
                    img.data
                )
                .unwrap();
            }
            _ => return Err("Элемент листа не поддерживается".into()),
        }
        if clipped {
            out.push_str("</g>");
        }
    }
    if texts == 0 && images.is_empty() {
        report.push_str("Пустой лист\n")
    }
    out.push_str("</svg>");
    Ok(out)
}

fn pixels(p: &Page, dpi: u32) -> Result<(u32, u32), String> {
    let [w, h] = [p.w, p.h].map(|d| (d * dpi as f32 / 25.4).round() as u32);
    if w == 0 || h == 0 || w as u64 * h as u64 > 80_000_000 {
        return Err("PNG больше 80 Мп. Уменьшите разрешение.".into());
    }
    Ok((w, h))
}
fn png_file(tree: &usvg::Tree, p: &Page, dpi: u32, path: &Path) -> Result<(), String> {
    let (w, h) = pixels(p, dpi)?;
    let mut pix = tiny_skia::Pixmap::new(w, h).ok_or("Неверный размер растра")?;
    pix.fill(tiny_skia::Color::WHITE);
    let size = tree.size();
    resvg::render(
        tree,
        tiny_skia::Transform::from_scale(w as f32 / size.width(), h as f32 / size.height()),
        &mut pix.as_mut(),
    );
    let mut enc = png::Encoder::new(fs::File::create(path).map_err(|e| e.to_string())?, w, h);
    enc.set_color(png::ColorType::Rgba);
    let ppm = (dpi as f32 / 0.0254).round() as u32;
    enc.set_pixel_dims(Some(png::PixelDimensions {
        xppu: ppm,
        yppu: ppm,
        unit: png::Unit::Meter,
    }));
    let mut writer = enc.write_header().map_err(|e| e.to_string())?;
    writer
        .write_image_data(pix.data())
        .map_err(|e| e.to_string())?;
    writer.finish().map_err(|e| e.to_string())
}
fn pdf_page(
    pdf: &mut Pdf,
    alloc: &mut Ref,
    parent: Ref,
    tree: &usvg::Tree,
    p: &Page,
) -> Result<Ref, String> {
    let (chunk, root) = svg2pdf::to_chunk(tree, Default::default()).map_err(|e| e.to_string())?;
    let mut map = HashMap::new();
    let chunk = chunk.renumber(|old| *map.entry(old).or_insert_with(|| alloc.bump()));
    let form = map[&root];
    pdf.extend(&chunk);
    let id = alloc.bump();
    let stream = alloc.bump();
    let (w, h) = (p.w * PT, p.h * PT);
    let mut page = pdf.page(id);
    let bounds = pdf_writer::Rect::new(0., 0., w, h);
    page.parent(parent)
        .media_box(bounds)
        .trim_box(bounds)
        .contents(stream);
    page.resources().x_objects().pair(Name(b"Sheet"), form);
    page.finish();
    let mut content = Content::new();
    content
        .transform([w, 0., 0., h, 0., 0.])
        .x_object(Name(b"Sheet"));
    pdf.stream(stream, &content.finish());
    Ok(id)
}

#[derive(Clone)]
struct Settings {
    pdf: bool,
    svg: bool,
    png: bool,
    dpi: u32,
    selected: HashSet<u64>,
    folder: String,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            pdf: true,
            svg: false,
            png: false,
            dpi: 150,
            selected: HashSet::new(),
            folder: String::new(),
        }
    }
}
impl Settings {
    fn export(&self, a: &Album, views: &Book) -> JobResult {
        if !(self.pdf || self.svg || self.png)
            || self.selected.is_empty()
            || self.folder.trim().is_empty()
        {
            return Err("Выберите листы, форматы и папку".into());
        }
        let parent = PathBuf::from(self.folder.trim());
        fs::create_dir_all(&parent).map_err(|e| e.to_string())?;
        let name = format!("Album-{}", new_id());
        let temp = parent.join(format!(".{name}.partial"));
        let dest = parent.join(name);
        fs::create_dir(&temp).map_err(|e| e.to_string())?;
        let result = self.write(a, views, &temp).and_then(|report| {
            fs::rename(&temp, &dest).map_err(|e| e.to_string())?;
            Ok(format!("Сохранено {}\n{report}", dest.display()))
        });
        if result.is_err() {
            let _ = fs::remove_dir_all(&temp);
        }
        result
    }
    fn write(&self, a: &Album, views: &Book, dir: &Path) -> JobResult {
        let mut opt = usvg::Options::default();
        for (_, data) in FONTS {
            opt.fontdb_mut().load_font_data(data.to_vec());
        }
        opt.font_family = FONTS[0].0.into();
        let mut alloc = Ref::new(1);
        let mut pdf = Pdf::new();
        let catalog = alloc.bump();
        let parent = alloc.bump();
        let mut kids = Vec::new();
        let mut report = format!("{} · печать 100 % · обрезной формат без вылетов\n", a.name);
        let mut count = 0;
        for (i, p) in a
            .pages
            .iter()
            .enumerate()
            .filter(|(_, p)| self.selected.contains(&p.id))
        {
            count += 1;
            let file = format!("sheet-{:03}", i + 1);
            let number = a.number(i);
            writeln!(report, "\n{number} · {} · {} × {} мм", p.title, p.w, p.h).unwrap();
            let text =
                svg(a, i, views, &mut report).map_err(|e| format!("Лист {number} · {e}"))?;
            let tree = usvg::Tree::from_str(&text, &opt).map_err(|e| e.to_string())?;
            if self.pdf {
                kids.push(pdf_page(&mut pdf, &mut alloc, parent, &tree, p)?);
            }
            if self.svg {
                fs::write(dir.join(format!("{file}.svg")), text).map_err(|e| e.to_string())?;
            }
            if self.png {
                png_file(&tree, p, self.dpi, &dir.join(format!("{file}.png")))
                    .map_err(|e| format!("Лист {number} · {e}"))?;
                let (w, h) = pixels(p, self.dpi)?;
                writeln!(report, "PNG {w} × {h} пикс. · {} т/дюйм", self.dpi).unwrap();
            }
        }
        if count == 0 {
            return Err("Нет подходящих листов".into());
        }
        if self.pdf {
            pdf.catalog(catalog).pages(parent);
            pdf.pages(parent).kids(kids).count(count);
            fs::write(dir.join("album.pdf"), pdf.finish()).map_err(|e| e.to_string())?;
        }
        fs::write(dir.join("report.txt"), &report).map_err(|e| e.to_string())?;
        Ok(report)
    }
}
#[derive(Default)]
pub(super) struct Dialog {
    pub open: bool,
    settings: Settings,
    worker: Option<Mutex<mpsc::Receiver<JobResult>>>,
    message: String,
}
impl Dialog {
    pub fn start(&mut self, a: &Album, path: &str) {
        self.open = true;
        self.message.clear();
        self.settings.selected = a.pages.iter().map(|p| p.id).collect();
        if self.settings.folder.is_empty() {
            self.settings.folder = Path::new(path)
                .parent()
                .unwrap_or(Path::new("."))
                .to_string_lossy()
                .to_string();
        }
    }
    pub fn show(&mut self, ctx: &egui::Context, a: &Album, views: &Book, current: usize) {
        if let Some(rx) = &self.worker {
            let done = rx.lock().unwrap().try_recv();
            match done {
                Err(mpsc::TryRecvError::Empty) => {
                    ctx.request_repaint_after(std::time::Duration::from_millis(150))
                }
                _ => {
                    self.message = match done {
                        Ok(Ok(ok)) => ok,
                        Ok(Err(e)) => format!("Ошибка экспорта · {e}"),
                        _ => "Экспорт прерван".into(),
                    };
                    self.worker = None;
                }
            }
        }
        let s = &mut self.settings;
        egui::TopBottomPanel::top("output_top").show(ctx, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.set_min_height(40.);
                if ui.button("← Альбомы").clicked()
                    || (!ctx.wants_keyboard_input()
                        && ctx.input(|i| i.key_pressed(egui::Key::Escape)))
                {
                    self.open = false;
                }
                ui.heading("Экспорт");
                ui.separator();
                ui.label(&a.name);
            });
        });
        egui::SidePanel::left("export_sheets")
            .default_width(345.)
            .show(ctx, |ui| {
                ui.heading(format!("Листы · {} / {}", s.selected.len(), a.pages.len()));
                ui.horizontal(|ui| {
                    if ui.button("Все").clicked() {
                        s.selected = a.pages.iter().map(|p| p.id).collect();
                    }
                    if ui.button("Текущий").clicked() {
                        s.selected = a.pages.get(current).map(|p| p.id).into_iter().collect();
                    }
                    if ui.button("Снять выбор").clicked() {
                        s.selected.clear();
                    }
                });
                ui.separator();
                egui::ScrollArea::vertical().show(ui, |ui| {
                    for (i, p) in a.pages.iter().enumerate() {
                        let mut checked = s.selected.contains(&p.id);
                        if ui
                            .checkbox(
                                &mut checked,
                                format!(
                                    "{}   {}    ·    {} × {} мм",
                                    a.number(i),
                                    p.title,
                                    p.w,
                                    p.h
                                ),
                            )
                            .changed()
                        {
                            if checked {
                                s.selected.insert(p.id);
                            } else {
                                s.selected.remove(&p.id);
                            }
                        }
                    }
                });
            });
        egui::CentralPanel::default().show(ctx, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                ui.heading("Форматы");
                ui.checkbox(&mut s.pdf, "PDF · один многостраничный документ");
                ui.checkbox(&mut s.svg, "SVG · отдельные векторные листы");
                ui.checkbox(&mut s.png, "PNG · отдельные изображения");
                if s.png {
                    ui.add(
                        egui::DragValue::new(&mut s.dpi)
                            .range(72..=600)
                            .suffix(" т/дюйм"),
                    );
                }
                ui.separator();
                ui.strong("Папка назначения");
                ui.add(
                    egui::TextEdit::singleline(&mut s.folder).desired_width(ui.available_width()),
                );
                ui.small("Каждый экспорт создаёт папку. Листы без вылетов.");
                ui.separator();
                ui.strong("Печать 100 % · отключите подгонку");
                let mut valid = !s.selected.is_empty()
                    && (s.pdf || s.svg || s.png)
                    && !s.folder.trim().is_empty();
                for (i, p) in a
                    .pages
                    .iter()
                    .enumerate()
                    .filter(|(_, p)| s.selected.contains(&p.id))
                {
                    if p.frame.is_some_and(|id| !views.frames().any(|f| f.0 == id))
                        || p.blocks.iter().any(|b| match b.kind {
                            layout::Kind::Scale => b.scale_ratio(p, views).is_none(),
                            layout::Kind::View => !views.frames().any(|f| Some(f.0) == b.source),
                            layout::Kind::Image => {
                                !Path::new(b.text.trim().trim_matches('"')).is_file()
                            }
                            _ => false,
                        })
                    {
                        valid = false;
                        ui.colored_label(
                            Ink::from_rgb(206, 84, 48),
                            format!("{} · восстановите связи в макете", a.number(i)),
                        );
                    }
                    if s.png {
                        match pixels(p, s.dpi) {
                            Ok((w, h)) => {
                                ui.small(format!("{}   {w} × {h} пикс.", a.number(i)));
                            }
                            Err(e) => {
                                valid = false;
                                ui.colored_label(
                                    Ink::from_rgb(206, 84, 48),
                                    format!("{} · {e}", a.number(i)),
                                );
                            }
                        }
                    }
                    for b in &p.blocks {
                        if let Some(scale) = b.scale_ratio(p, views) {
                            ui.small(format!("{}   Карта 1:{scale:.1}", a.number(i)));
                        }
                    }
                }
                if self.worker.is_some() {
                    ui.spinner();
                    ui.label("Запись файлов…");
                } else if ui
                    .add_enabled(valid, egui::Button::new("Экспорт выбранных листов"))
                    .clicked()
                {
                    let (tx, rx) = mpsc::channel();
                    let (s, a, views) = (s.clone(), a.clone(), views.clone());
                    self.message.clear();
                    self.worker = Some(Mutex::new(rx));
                    std::thread::spawn(move || {
                        let _ = tx.send(s.export(&a, &views));
                    });
                }
                ui.separator();
                ui.label(&self.message);
            });
        });
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn raster_sizes_and_limit() {
        let mut p = Page::new();
        assert_eq!(pixels(&p, 300).unwrap(), (4961, 3508));
        p.w = 1189.;
        p.h = 841.;
        assert!(pixels(&p, 300).is_err());
    }
    #[test]
    fn selected_sheets_are_standalone_and_keep_numbers() {
        let mut a = Album::new();
        a.insert(0, true);
        a.pages[0].frame = Some(999);
        a.pages[1].title = "Карта & <тест>".into();
        a.pages[1].w = 100.;
        a.pages[1].h = 80.;
        a.pages[1].fit();
        let dir = std::env::temp_dir().join(format!("sheet-test-{}", new_id()));
        fs::create_dir(&dir).unwrap();
        let mut s = Settings {
            pdf: true,
            svg: true,
            png: true,
            dpi: 72,
            selected: [a.pages[1].id].into_iter().collect(),
            folder: dir.to_string_lossy().into_owned(),
        };
        let views = Book::default();
        s.write(&a, &views, &dir).unwrap();
        let text = fs::read_to_string(dir.join("sheet-002.svg")).unwrap();
        assert!(text.contains("Карта &amp; &lt;тест&gt;"));
        assert!(!dir.join("sheet-001.svg").exists());
        assert_eq!(
            image::image_dimensions(dir.join("sheet-002.png")).unwrap(),
            (283, 227)
        );
        let pdf = fs::read(dir.join("album.pdf")).unwrap();
        assert!(pdf.starts_with(b"%PDF-"));
        assert!(String::from_utf8_lossy(&pdf).contains("/ToUnicode"));
        s.selected.insert(a.pages[0].id);
        assert!(s
            .export(&a, &views)
            .unwrap_err()
            .contains("Нет сохранённого вида"));
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 4);
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn export_mixed_album() {
        let Some(path) = std::env::var_os("URBANTHAT_EXPORT_TEST") else {
            return;
        };
        let d: serde_json::Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
        let mut a: Album = serde_json::from_value(d["albums"][0].clone()).unwrap();
        let views: Book = serde_json::from_value(d["views"].clone()).unwrap();
        a.pages[1].w = 210.;
        a.pages[1].h = 297.;
        a.pages.swap(0, 1);
        let settings = Settings {
            pdf: true,
            svg: true,
            png: true,
            dpi: 150,
            selected: a.pages.iter().map(|p| p.id).collect(),
            folder: std::env::temp_dir().to_string_lossy().into_owned(),
        };
        println!("{}", settings.export(&a, &views).unwrap());
    }
}

#[cfg(test)]
mod atlas_test{
    use super::*;
    #[test]
    fn generated_album_pdf(){
        use bevy::prelude::Vec2;
        let mut scene=auto::Scene::default();
        scene.boundary=vec![Vec2::ZERO,Vec2::X*200.,Vec2::splat(200.),Vec2::Y*200.];
        scene.zones.push((scene.boundary.clone(),"Жильё".into()));
        for x in 0..4{for y in 0..3{
            let start=Vec2::new(12.+x as f32*46.,15.+y as f32*64.);
            scene.blocks.push((scene.boundary.iter().map(|q|start+*q*0.14).collect(),10.+x as f32*4.));
        }}
        scene.roads.push((vec![Vec2::new(-40.,60.),Vec2::new(260.,60.)],12.,0));
        scene.stops.push(Vec2::new(120.,60.));
        scene.districts.push(crate::planning::districts::Feature::new(crate::planning::districts::Kind::Park,vec![Vec2::new(0.,0.),Vec2::new(50.,0.),Vec2::new(35.,15.),Vec2::new(45.,45.),Vec2::new(0.,45.)],"Парк".into()));
        scene.summary.push("12 зданий".into());
        scene.summary.push("1 остановка".into());
        scene.summary.push("1 компонента".into());
        scene.overlay.push((scene.roads[0].0.clone(),[20,145,128]));
        scene.report.push(("Авто · 300 м · 0,5 мин".into(),[20,145,128]));
        let mut a=Album::new();a.pages.clear();
        use auto::Kind::*;
        for (kind,title) in [(Context,"Окружение"),(Master,"Мастер-план"),(Perspective,"Перспектива"),(Metrics,"Показатели"),(Analysis,"Маршруты")]{
            let mut p=Page::new();p.title=title.into();p.drawing=Some(scene.drawing(kind));a.pages.push(p);
        }
        let dir=std::env::temp_dir().join(format!("atlas-{}",crate::new_id()));
        fs::create_dir(&dir).unwrap();
        let s=Settings{pdf:true,svg:true,png:true,dpi:72,selected:a.pages.iter().map(|p|p.id).collect(),folder:dir.to_string_lossy().into_owned()};
        let bytes=serde_json::to_vec(&a).unwrap();
        let restored:Album=serde_json::from_slice(&bytes).unwrap();
        s.write(&restored,&Book::default(),&dir).unwrap();
        assert!(fs::read(dir.join("album.pdf")).unwrap().starts_with(b"%PDF"));
        assert!(fs::read_to_string(dir.join("sheet-002.svg")).unwrap().contains("<polygon"));
        if std::env::var_os("UT_QA_ATLAS").is_none(){fs::remove_dir_all(dir).unwrap();}
    }
}

pub(super) fn proof(a:&Album,views:&Book){
    let dir=std::path::Path::new("samples");
    let settings=Settings{pdf:true,svg:false,png:false,dpi:72,selected:a.pages.iter().map(|p|p.id).collect(),folder:dir.to_string_lossy().into_owned()};
    settings.write(a,views,dir).unwrap();
    println!("PILOT pages {}",a.pages.len());
}
