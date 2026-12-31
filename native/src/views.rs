//! Project views store presentation separately from geometry and external atlas data.
use super::*;
use base64::{engine::general_purpose::STANDARD, Engine};
use bevy::render::view::screenshot::{Screenshot, ScreenshotCaptured};
use bevy_egui::egui;
use serde::Serialize;
use std::sync::{mpsc, Mutex};

#[derive(Default, Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
enum Mode {
    #[default]
    Live,
    Manual,
    Frozen,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct View {
    id: u64,
    project: u64,
    name: String,
    scenario: String,
    mode: Mode,
    #[serde(serialize_with = "serialize_project_desk")]
    pub desk: Desk,
    camera: Orbit,
    frame: [f32; 2],
    scale: Scale,
    studio: rendering::Studio,
    environment: Environment,
    hour: f32,
    gain: f32,
    layers: u8,
    style: MapStyle,
    gis: territory::Presentation,
    hide_reference: bool,
    origin: Option<[f64; 2]>,
    revision: u32,
    image: String,
}
// A simulation is an independent sidecar, never a new persistent v2 project desk.
// This also guards any future capture path from emitting an enum unknown to main #83.
fn serialize_project_desk<S:serde::Serializer>(desk:&Desk,serializer:S)->Result<S::Ok,S::Error>{
    let compatible=if *desk==Desk::Simulation{Desk::Map}else{*desk};compatible.serialize(serializer)
}
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Book {
    project: u64,
    entries: Vec<View>,
}
impl Book {
    pub fn validate(&self) -> Result<(), String> {
        let mut ids = std::collections::HashSet::new();
        for v in &self.entries {
            if v.project != self.project
                || v.project == 0
                || v.id == 0
                || !ids.insert(v.id)
                || v.camera.distance <= 0.
                || v.frame.iter().any(|x| *x <= 0.)
                || v.environment.season > 3
                || v.environment.weather > 3
                || v.name.trim().is_empty()
                || (v.mode != Mode::Live && v.image.is_empty())
            {
                return Err("Некорректный вид проекта".into());
            }
        }
        Ok(())
    }
    fn put(&mut self, v: View) {
        if let Some(old) = self.entries.iter_mut().find(|x| x.id == v.id) {
            if old.mode != Mode::Frozen {
                *old = v
            }
        } else {
            self.entries.push(v)
        }
    }
}
impl View {
    pub fn apply(
        self,
        state: &mut ImportState,
        a: &mut Atlas,
        o: &mut Orbit,
        s: &mut rendering::Studio,
        e: &mut Environment,
        r: &mut StreetEditor,
        p: &mut Planning,
    ) {
        *o = self.camera;
        *s = self.studio;
        *e = self.environment;
        a.style = self.style;
        a.scale = self.scale;
        a.locked = Some(self.scale);
        a.browser.hide_reference = self.hide_reference;
        a.access.open = false;
        state.terrain_editor.open = false;
        state.link.present(&self.gis);
        r.season = e.season;
        r.hour = self.hour;
        r.shown_hour = self.hour;
        r.night_gain = self.gain;
        p.layer_mask = self.layers;
        p.dirty = true;
        r.dirty = true;
    }
}
#[derive(Default)]
pub struct Panel {
    pub open: bool,
    name: String,
    scenario: String,
    mode: Mode,
    search: String,
    next: Option<View>,
    target: Option<Handle<Image>>,
    waiting: Option<(View, Mutex<mpsc::Receiver<String>>, std::time::Instant)>,
    preview: Option<(String, egui::TextureHandle)>,
    message: String,
    fingerprint: Option<(u64, u32)>,
    revision: u32,
    check: Option<std::time::Instant>,
}
impl Mode{
    fn title(self)->&'static str{match self{Self::Live=>"Текущий",Self::Manual=>"Ручной",Self::Frozen=>"Фиксированный"}}
}
impl Panel {
    // Capture one clean viewport without the toolbar, inspectors or library.
    pub fn capture(&mut self, c: &mut Commands, state: &mut ImportState) -> bool {
        if let Some(v) = self.next.take() {
            let (tx, rx) = mpsc::channel();
            if v.scale == Scale::Plan {
                c.spawn(MapCapture(tx));
            } else {
                let shot=if let Some(target)=self.target.clone(){
                    Screenshot::image(target)
                }else{Screenshot::primary_window()};
                c.spawn(shot).observe(
                    move |event: Trigger<ScreenshotCaptured>| {
                        let image = event.event().0.clone();
                        let tx = tx.clone();
                        std::thread::spawn(move || {
                            let Ok(image) = image.try_into_dynamic() else {
                                return;
                            };
                            let rgb = if image.width().max(image.height())>4096{image.thumbnail(4096,4096).to_rgb8()}else{image.into_rgb8()};
                            let mut data = Vec::new();
                            if image::codecs::jpeg::JpegEncoder::new_with_quality(&mut data, 93)
                                .encode_image(&rgb)
                                .is_ok()
                            {
                                let _ = tx.send(STANDARD.encode(data));
                            }
                        });
                    },
                );
            }
            self.waiting = Some((v, Mutex::new(rx), std::time::Instant::now()));
            return true;
        }
        if let Some((mut v, rx, start)) = self.waiting.take() {
            let result = rx.lock().unwrap().try_recv();
            match result {
                Ok(data) if v.project == state.views.project => {
                    v.image = data;
                    state.views.put(v);
                    self.message = "Кадр сохранён".into()
                }
                Err(mpsc::TryRecvError::Empty) if start.elapsed().as_secs() < 60 => {
                    self.waiting = Some((v, rx, start))
                }
                _ => self.message = "Захват отменён или не удался. Повторите.".into(),
            }
        }
        false
    }
    fn preview(&mut self, ctx: &egui::Context, v: &View) {
        let Some(rgb) = STANDARD
            .decode(&v.image)
            .ok()
            .and_then(|b| image::load_from_memory(&b).ok())
            .map(|im| im.to_rgb8())
        else {
            self.message = "Кадр не читается".into();
            return;
        };
        let im =
            egui::ColorImage::from_rgb([rgb.width() as usize, rgb.height() as usize], rgb.as_raw());
        self.preview = Some((
            v.name.clone(),
            ctx.load_texture("Рамка вида", im, default()),
        ));
    }
    fn revision(&mut self, state: &ImportState, r: &StreetEditor, p: &Planning) -> u32 {
        if self.fingerprint.map(|x| x.0) != Some(state.terrain_revision) {
            self.fingerprint = Some((
                state.terrain_revision,
                crc32fast::hash(&serde_json::to_vec(&state.terrain).unwrap_or_default()),
            ));
        }
        crc32fast::hash(
            &serde_json::to_vec(&(
                &r.streets,
                &r.junction_edits,
                p.snapshot(),
                self.fingerprint.unwrap().1,
            ))
            .unwrap_or_default(),
        )
    }
    pub fn show(
        &mut self,
        ctx: &egui::Context,
        state: &mut ImportState,
        a: &Atlas,
        o: &Orbit,
        s: &rendering::Studio,
        e: &Environment,
        r: &StreetEditor,
        p: &Planning,
    ) -> Option<View> {
        if let Some((name, t)) = &self.preview {
            let mut open = true;
            egui::Window::new(name)
                .id(egui::Id::new("view_preview"))
                .open(&mut open)
                .show(ctx, |ui| {
                    let size = t.size_vec2();
                    let factor = (ctx.screen_rect().size() * 0.8 / size).min_elem().min(1.);
                    ui.image((t.id(), size * factor));
                });
            if !open {
                self.preview = None
            }
        }
        if !self.open {
            return None;
        }
        if state.views.entries.iter().any(|v| v.mode == Mode::Manual)
            && self.check.is_none_or(|t| t.elapsed().as_secs_f32() > 1.)
        {
            self.revision = self.revision(state, r, p);
            self.check = Some(std::time::Instant::now());
        }
        let mut open = true;
        let mut recall = None;
        let mut save = None;
        let mut remove = None;
        egui::Window::new("Виды")
            .open(&mut open)
            .default_width(345.)
            .vscroll(true)
            .show(ctx, |ui| {
                ui.add(egui::TextEdit::singleline(&mut self.name).hint_text("Название вида"));
                ui.add(
                    egui::TextEdit::singleline(&mut self.scenario).hint_text("Сценарий · необязательно"),
                );
                ui.horizontal(|ui| {
                    for mode in [Mode::Live, Mode::Manual, Mode::Frozen] {
                        ui.selectable_value(&mut self.mode, mode, mode.title());
                    }
                });
                ui.small(match self.mode {
                    Mode::Live => "Камера с текущей геометрией",
                    Mode::Manual => "Кадр сохраняется до обновления",
                    Mode::Frozen => "Зафиксировать кадр и настройки",
                });
                let loading = a.map() && a.browser.loading_view();
                if loading {
                    ui.small("Ожидание геометрии карты…");
                }
                let ready = self.waiting.is_none()
                    && !matches!(a.desk,Desk::Analytics|Desk::Simulation)
                    && (!loading || self.mode == Mode::Live);
                if ui
                    .add_enabled(
                        ready && !self.name.trim().is_empty(),
                        egui::Button::new("+ Сохранить текущий вид"),
                    )
                    .clicked()
                {
                    save = Some((
                        new_id(),
                        self.name.trim().to_owned(),
                        self.scenario.trim().to_owned(),
                        self.mode,
                    ));
                }
                if self.waiting.is_some() {
                    ui.spinner();
                }
                if a.desk == Desk::Simulation {
                    ui.small("Сценарий сохраняется отдельным JSON. Для сохранения вида откройте карту или сцену.");
                }else if a.desk == Desk::Analytics {
                    ui.small("Откройте карту или сцену для захвата.");
                }
                ui.small(&self.message);
                ui.separator();
                ui.add(
                    egui::TextEdit::singleline(&mut self.search).hint_text("Найти вид или сценарий"),
                );
                let query = self.search.trim().to_lowercase();
                for v in &mut state.views.entries {
                    if !format!("{} {}", v.name, v.scenario)
                        .to_lowercase()
                        .contains(&query)
                    {
                        continue;
                    }
                    let linked = state.origin == v.origin && state.link.matches_view(&v.gis);
                    ui.push_id(v.id, |ui| {
                        ui.separator();
                        ui.strong(&v.name);
                        ui.small(format!(
                            "{} · {} · {} × {}  {}",
                            v.desk.title(), v.mode.title(), v.frame[0], v.frame[1], v.scenario
                        ));
                        if v.scale == Scale::Plan {
                            ui.small(format!("{:.2} м/пикс.", v.camera.distance * 0.83 / v.frame[1]));
                        }
                        if !linked {
                            ui.colored_label(
                                egui::Color32::DARK_RED,
                                "Другой атлас или начало координат",
                            );
                        } else if v.mode == Mode::Manual && v.revision != self.revision {
                            ui.colored_label(egui::Color32::DARK_RED, "Модель изменилась");
                        }
                        ui.horizontal_wrapped(|ui| {
                            if ui
                                .add_enabled(linked, egui::Button::new("Вызвать"))
                                .on_hover_text("Применить к модели")
                                .clicked()
                            {
                                recall = Some(v.clone());
                            }
                            if v.mode != Mode::Live && ui.button("Кадр").clicked() {
                                self.preview(ctx, v);
                            }
                            if v.mode != Mode::Frozen
                                && ui
                                    .add_enabled(
                                        ready && (!loading || v.mode == Mode::Live),
                                        egui::Button::new("Обновить"),
                                    )
                                    .on_hover_text("Заменить текущим видом")
                                    .clicked()
                            {
                                save = Some((v.id, v.name.clone(), v.scenario.clone(), v.mode));
                            }
                            ui.add_enabled_ui(a.desk!=Desk::Simulation,|ui|{ui.menu_button("Ещё", |ui| {
                                ui.label("Название");
                                let old = v.name.clone();
                                ui.text_edit_singleline(&mut v.name);
                                if v.name.trim().is_empty() {
                                    v.name = old;
                                }
                                ui.label("Сценарий");
                                ui.text_edit_singleline(&mut v.scenario);
                                if ui.button("Удалить вид").clicked() {
                                    remove = Some(v.id);
                                    ui.close_menu();
                                }
                            });});
                        });
                    });
                }
            });
        if let Some(id) = remove {
            state.views.entries.retain(|v| v.id != id);
        }
        if let Some((id, name, scenario, mode)) = save {
            if state.views.project == 0 {
                state.views.project = new_id()
            }
            self.message.clear();
            if mode == Mode::Manual {
                self.revision = self.revision(state, r, p);
            }
            let v = View {
                id,
                name,
                scenario,
                mode,
                project: state.views.project,
                desk: a.desk,
                camera: o.clone(),
                frame: ctx.screen_rect().size().into(),
                scale: a.scale,
                studio: s.clone(),
                environment: e.clone(),
                hour: r.hour,
                gain: r.night_gain,
                layers: p.layer_mask,
                style: a.style.clone(),
                gis: state.link.presentation(),
                hide_reference: a.browser.hide_reference,
                origin: state.origin,
                revision: self.revision,
                image: String::new(),
            };
            if mode == Mode::Live {
                state.views.put(v)
            } else {
                self.next = Some(v)
            }
        }
        self.open = open;
        recall
    }
}

// Window screenshots precede the egui pass. Replay its clipped map meshes
// off-thread, including the actual glyph atlas and visible GIS tile textures.
#[derive(Component)]
pub struct MapCapture(mpsc::Sender<String>);
impl MapCapture{pub(crate) fn new(sender:mpsc::Sender<String>)->Self{Self(sender)}}
pub fn map_frame(
    mut commands: Commands,
    requests: Query<(Entity, &MapCapture)>,
    outputs: Query<(Entity, &bevy_egui::EguiRenderOutput), With<bevy::window::PrimaryWindow>>,
    textures: Res<bevy_egui::EguiManagedTextures>,
    windows: Query<&Window, With<bevy::window::PrimaryWindow>>,
) {
    for (entity, req) in &requests {
        commands.entity(entity).despawn();
        let (Ok((id, output)), Ok(w)) = (outputs.get_single(), windows.get_single()) else {
            continue;
        };
        let jobs = output.paint_jobs.clone();
        let mut images = std::collections::HashMap::new();
        for job in &jobs {
            if let egui::epaint::Primitive::Mesh(m) = &job.primitive {
                if let egui::TextureId::Managed(k) = m.texture_id {
                    if let Some(t) = textures.0.get(&(id, k)) {
                        images
                            .entry(m.texture_id)
                            .or_insert_with(|| t.color_image.clone());
                    }
                }
            }
        }
        let size = egui::vec2(w.width(), w.height());
        let tx = req.0.clone();
        std::thread::spawn(move || {
            let rgb = raster(size, &jobs, &images);
            let mut data = Vec::new();
            if image::codecs::jpeg::JpegEncoder::new_with_quality(&mut data, 93)
                .encode_image(&rgb)
                .is_ok()
            {
                let _ = tx.send(STANDARD.encode(data));
            }
        });
    }
}
pub(crate) fn raster(
    size: egui::Vec2,
    jobs: &[egui::ClippedPrimitive],
    images: &std::collections::HashMap<egui::TextureId, egui::ColorImage>,
) -> image::RgbImage {
    let zoom = (1920. / size.max_elem()).min(1.);
    let mut out = image::RgbImage::from_pixel(
        (size.x * zoom) as u32,
        (size.y * zoom) as u32,
        image::Rgb([255; 3]),
    );
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, size);
    for job in jobs {
        let egui::epaint::Primitive::Mesh(m) = &job.primitive else {
            continue;
        };
        let Some(tex) = images.get(&m.texture_id) else {
            continue;
        };
        let clip = job.clip_rect.intersect(screen);
        for triangle in m.indices.chunks_exact(3) {
            let [a, b, c] = [0, 1, 2].map(|i| m.vertices[triangle[i] as usize]);
            let bb = egui::Rect::from_points(&[a.pos, b.pos, c.pos]).intersect(clip);
            let u = b.pos - a.pos;
            let v = c.pos - a.pos;
            let det = u.x * v.y - u.y * v.x;
            if det.abs() < 1e-8 {
                continue;
            }
            for y in (bb.min.y * zoom).round() as u32
                ..((bb.max.y * zoom).round() as u32).min(out.height())
            {
                for x in (bb.min.x * zoom).round() as u32
                    ..((bb.max.x * zoom).round() as u32).min(out.width())
                {
                    let d = egui::pos2((x as f32 + 0.5) / zoom, (y as f32 + 0.5) / zoom) - a.pos;
                    let j = (d.x * v.y - d.y * v.x) / det;
                    let k = (u.x * d.y - u.y * d.x) / det;
                    let i = 1. - j - k;
                    if i.min(j).min(k) < 0. {
                        continue;
                    }
                    let uv = a.uv + (b.uv - a.uv) * j + (c.uv - a.uv) * k;
                    let sample = tex[(
                        ((uv.x * tex.width() as f32) as usize).min(tex.width() - 1),
                        ((uv.y * tex.height() as f32) as usize).min(tex.height() - 1),
                    )];
                    let component = |n: usize| {
                        (a.color[n] as f32 * i + b.color[n] as f32 * j + c.color[n] as f32 * k)
                            * sample[n] as f32
                            / 255.
                    };
                    let dst = out.get_pixel_mut(x, y);
                    let alpha = 1. - component(3) / 255.;
                    for n in 0..3 {
                        dst[n] = (dst[n] as f32 * alpha + component(n)).round() as u8;
                    }
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    pub(super) fn sample() -> View {
        View {
            id: 11,
            project: 42,
            name: "Центр".into(),
            scenario: "Вариант А".into(),
            mode: Mode::Live,
            desk: Desk::Architecture,
            camera: Orbit {
                yaw: 0.4,
                pitch: 0.8,
                distance: 250.,
                target: Vec3::new(1., 2., 3.),
                top: false,
            },
            frame: [1440., 900.],
            scale: Scale::Street,
            studio: default(),
            environment: Environment {
                season: 3,
                ..default()
            },
            hour: 17.,
            gain: 1.,
            layers: 7,
            style: default(),
            gis: territory::Link::default().presentation(),
            hide_reference: true,
            origin: None,
            revision: 0,
            image: String::new(),
        }
    }
    #[test]
    fn recall_only_changes_presentation() {
        let mut state = ImportState::default();
        let mut a = Atlas::default();
        let mut o = sample().camera;
        o.distance = 999.;
        let mut e = Environment::default();
        let mut r = StreetEditor::default();
        let mut p = Planning::default();
        let v: View = serde_json::from_slice(&serde_json::to_vec(&sample()).unwrap()).unwrap();
        v.apply(
            &mut state,
            &mut a,
            &mut o,
            &mut default(),
            &mut e,
            &mut r,
            &mut p,
        );
        assert_eq!(
            (o.distance, r.hour, p.layer_mask, e.season),
            (250., 17., 7, 3)
        );
        assert_eq!(a.locked, Some(Scale::Street));
        assert!(a.browser.hide_reference);
    }
    #[test]
    fn frozen_is_immutable_and_ids_are_local() {
        let mut b = Book {
            project: 42,
            entries: vec![],
        };
        b.put(View {
            mode: Mode::Frozen,
            image: "abc".into(),
            ..sample()
        });
        b.put(sample());
        assert_eq!(b.entries[0].mode, Mode::Frozen);
        assert!(b.validate().is_ok());
        b.entries.push(sample());
        assert!(b.validate().is_err());
        b.entries.pop();
        b.project = 43;
        assert!(b.validate().is_err());
    }
    #[test]
    fn map_frame_clips_and_blends() {
        let mut mesh = egui::Mesh::default();
        let size = egui::vec2(16., 16.);
        mesh.add_colored_rect(
            egui::Rect::from_min_size(egui::Pos2::ZERO, size),
            egui::Color32::RED,
        );
        let images = std::collections::HashMap::from([(
            mesh.texture_id,
            egui::ColorImage::new([1, 1], egui::Color32::WHITE),
        )]);
        let job = egui::ClippedPrimitive {
            clip_rect: egui::Rect::from_min_size(egui::Pos2::ZERO, size * 0.5),
            primitive: egui::epaint::Primitive::Mesh(mesh),
        };
        let out = raster(size, &[job], &images);
        assert_eq!(out.get_pixel(2, 3).0, [255, 0, 0]);
        assert_eq!(out.get_pixel(12, 13).0, [255; 3]);
    }
}

#[cfg(test)]
pub(crate) fn simulation_legacy_fixture()->Book{let mut v=tests::sample();v.desk=Desk::Simulation;Book{project:v.project,entries:vec![v]}}

impl Book {
    pub fn frames(&self) -> impl Iterator<Item = (u64, &str, &str)> {
        self.entries
            .iter()
            .filter(|v| !v.image.is_empty())
            .map(|v| (v.id, v.name.as_str(), v.image.as_str()))
    }
}

impl Book {
    pub fn assembly_frames(&self) -> impl Iterator<Item = (u64, &str, Desk, &str)> {
        self.entries
            .iter()
            .filter(|v| !v.image.is_empty())
            .map(|v| (v.id, v.name.as_str(), v.desk, v.scenario.as_str()))
    }
}

impl Book {
    pub fn map_dimensions(&self, id: u64) -> Option<(f32, f32)> {
        self.entries
            .iter()
            .find(|v| v.id == id && v.scale == Scale::Plan && !v.image.is_empty())
            .map(|v| (v.camera.distance * 0.83, v.frame[0] / v.frame[1]))
    }
}

impl Panel{
    pub(crate) fn busy(&self)->bool{self.next.is_some()||self.waiting.is_some()}
    pub(crate) fn queue_album(&mut self,_ctx:&egui::Context,state:&mut ImportState,a:&Atlas,o:&Orbit,
        s:&rendering::Studio,e:&Environment,r:&StreetEditor,p:&Planning,name:&str)->u64{
        if state.views.project==0{state.views.project=new_id();}
        let id=new_id();
        self.next=Some(View{
            id,name:format!("{name} · {:04}",id%10000),scenario:"Виды альбома".into(),mode:Mode::Frozen,
            project:state.views.project,desk:Desk::Architecture,camera:o.clone(),
            frame:[4096.,2482.],scale:a.scale,studio:s.clone(),environment:e.clone(),
            hour:r.hour,gain:r.night_gain,layers:p.layer_mask,style:a.style.clone(),gis:state.link.presentation(),
            hide_reference:true,origin:state.origin,revision:0,image:String::new(),
        });
        id
    }
}

impl Panel{
    pub(crate) fn sheet_target(&mut self,c:&mut Commands,aspect:f32){
        use bevy::render::{camera::RenderTarget,render_resource::{TextureFormat,TextureUsages,TextureDimension,Extent3d}};
        let size=Extent3d{width:4096,height:(4096./aspect.clamp(1.25,2.4)).round() as u32,depth_or_array_layers:1};
        let mut image=Image::new_fill(size,TextureDimension::D2,&[255;4],TextureFormat::Bgra8UnormSrgb,RenderAssetUsages::default());
        image.texture_descriptor.usage=TextureUsages::COPY_SRC|TextureUsages::COPY_DST|TextureUsages::RENDER_ATTACHMENT|TextureUsages::TEXTURE_BINDING;
        let handle=Handle::weak_from_u128((new_id() as u128)<<64|new_id() as u128);
        self.target=Some(handle.clone());
        c.queue(move |world:&mut World|{
            world.resource_mut::<Assets<Image>>().insert(handle.id(),image);
            for mut camera in world.query_filtered::<&mut Camera,With<Camera3d>>().iter_mut(world){
                camera.target=RenderTarget::Image(handle.clone());
            }
        });
    }
    pub(crate) fn restore_target(&mut self,c:&mut Commands){
        if let Some(target)=self.target.take(){
            c.queue(move |world:&mut World|{
                for mut camera in world.query_filtered::<&mut Camera,With<Camera3d>>().iter_mut(world){
                    camera.target=Default::default();
                }
                world.resource_mut::<Assets<Image>>().remove(target.id());
            });
        }
    }
}
