use super::*;
use bevy::window::PrimaryWindow;
use bevy_egui::{egui, EguiContext, EguiContexts};
use std::sync::{mpsc,Mutex};

#[derive(Component)]pub struct CityGeometry;
#[derive(Resource)]
pub struct ImportState{
    pub albums:crate::publishing::Library, pub publishing:bool,
    pub views:crate::views::Book,
    pub link:crate::territory::Link,
    pub terrain:TerrainProject,pub terrain_revision:u64,pub terrain_editor:TerrainEditor,
    input:String,receiver:Option<Mutex<mpsc::Receiver<Result<(f64,f64,Osm),String>>>>,status:String,
    pub origin:Option<[f64;2]>,pub map_open:bool,tile:(i32,i32,i32),tile_rx:Option<Mutex<mpsc::Receiver<Result<Vec<u8>,String>>>>,
    map_status:String,texture:Option<egui::TextureHandle>,drag:egui::Vec2,
}
impl Default for ImportState{fn default()->Self{Self{albums:default(),publishing:false,views:default(),link:default(),terrain:TerrainProject::default(),terrain_revision:0,terrain_editor:TerrainEditor::default(),input:"53.1291667, 47.2080556".into(),receiver:None,status:"Пустой проект".into(),origin:None,map_open:false,tile:(0,0,15),tile_rx:None,map_status:String::new(),texture:None,drag:egui::Vec2::ZERO}}}
impl ImportState{pub fn cancel_pending(&mut self){self.terrain_editor.cancel_pending();self.receiver=None;self.map_open=false;self.tile_rx=None;}}
fn tile_for(lat:f64,lon:f64,z:i32)->(i32,i32,i32){let n=2_f64.powi(z);(((lon+180.)/360.*n).floor() as i32,((1.-lat.to_radians().tan().asinh()/std::f64::consts::PI)/2.*n).floor() as i32,z)}
fn tile_center((x,y,z):(i32,i32,i32))->(f64,f64){let n=2_f64.powi(z);((std::f64::consts::PI*(1.-2.*(y as f64+0.5)/n)).sinh().atan().to_degrees(),(x as f64+0.5)/n*360.-180.)}
pub(crate) fn coords(input:&str)->Option<(f64,f64)>{let mut it=input.split(',');let lat=it.next()?.trim().parse::<f64>().ok()?;let lon=it.next()?.trim().parse::<f64>().ok()?;if it.next().is_some()||!lat.is_finite()||!lon.is_finite()||lat.abs()>85.||lon.abs()>179.99{return None}Some((lat,lon))}
fn start_import(state:&mut ImportState){
    if state.receiver.is_some(){return}
    let Some((lat,lon))=coords(&state.input)else{state.status="Неверные координаты".into();return};
    let (tx,rx)=mpsc::channel();std::thread::spawn(move||{let _=tx.send(osm(lat,lon).map(|d|(lat,lon,d)));});state.receiver=Some(Mutex::new(rx));state.status="Импорт зданий и улиц…".into();
}
fn request_tile(state:&mut ImportState){
    let (x,y,z)=state.tile;let (tx,rx)=mpsc::channel();state.tile_rx=Some(Mutex::new(rx));state.map_status="Загрузка карты…".into();state.texture=None;
    std::thread::spawn(move||{use std::io::Read;let url=format!("https://tile.openstreetmap.org/{z}/{x}/{y}.png");let result=ureq::AgentBuilder::new().timeout(std::time::Duration::from_secs(15)).build().get(&url).set("User-Agent","UrbanThatNative/0.2 (https://github.com/nmtht/urbanthat-)").call().map_err(|e|e.to_string()).and_then(|r|{let mut b=vec![];r.into_reader().take(2_000_000).read_to_end(&mut b).map_err(|e|e.to_string())?;Ok(b)});let _=tx.send(result);});
}
fn section(ui:&mut egui::Ui,title:&str){ui.add_space(12.);ui.label(egui::RichText::new(title).size(12.).strong());ui.add_space(5.);}
pub fn profile_ui(ui:&mut egui::Ui,p:&mut Profile)->bool{
    let mut changed=false;
    section(ui,"ПРОЕЗЖАЯ ЧАСТЬ");changed|=ui.checkbox(&mut p.fire_access,"Пожарный или служебный проезд").changed();if p.fire_access{ui.small("Ширина зависит от высоты здания (3,5 / 4,2 / 6 м).");}
    changed|=ui.add(egui::Slider::new(&mut p.lanes,0..=8).text("Полосы движения")).changed();
    changed|=ui.add(egui::Slider::new(&mut p.lane_width,2.0..=if p.fire_access{8.0}else{4.5}).step_by(0.25).suffix(" м").text("Ширина полосы")).changed();
    changed|=ui.checkbox(&mut p.bus,"Автобусные полосы").changed();changed|=ui.checkbox(&mut p.brt,"BRT · 2 × 3,75 м").changed();
    let rail=p.rail;egui::ComboBox::from_id_salt("rail_profile").selected_text(["Без рельсов","Лёгкое метро / трамвай","Железная дорога"][p.rail as usize]).show_ui(ui,|ui|{for (i,label) in ["Без рельсов","Лёгкое метро / трамвай","Железная дорога"].into_iter().enumerate(){ui.selectable_value(&mut p.rail,i as u8,label);}});changed|=p.rail!=rail;
    section(ui,"ПО ОБЕ СТОРОНЫ");
    changed|=ui.add(egui::Slider::new(&mut p.bike,0.0..=4.0).step_by(0.25).suffix(" м").text("Велодорожка")).changed();
    changed|=ui.add(egui::Slider::new(&mut p.parking,0.0..=3.0).step_by(0.25).suffix(" м").text("Парковка")).changed();
    changed|=ui.add(egui::Slider::new(&mut p.green,0.0..=6.0).step_by(0.5).suffix(" м").text("Озеленение")).changed();
    changed|=ui.add(egui::Slider::new(&mut p.sidewalk,0.0..=8.0).step_by(0.25).suffix(" м").text("Тротуар")).changed();
    section(ui,"ДЕТАЛИ");
    changed|=ui.add(egui::Slider::new(&mut p.radius,2.0..=15.0).step_by(0.5).suffix(" м").text("Радиус скругления")).changed();
    changed|=ui.checkbox(&mut p.lamps,"Уличное освещение").changed();
    if p.lamps{changed|=ui.add(egui::Slider::new(&mut p.lamp_spacing,6.0..=60.0).step_by(1.).suffix(" м").text("Шаг фонарей")).changed();}
    ui.add_space(8.);
    ui.horizontal_wrapped(|ui|{
        for (name,profile) in [("Местная",Profile::default()),("Полный профиль",Profile{parking:2.25,green:1.5,..default()}),("Проспект с ОТ",Profile{lanes:4,bus:true,green:2.,sidewalk:3.,..default()}),("Велоулица",Profile{bike:2.,green:1.5,..default()}),("BRT",Profile{brt:true,lanes:2,..default()}),("Трамвай",Profile{rail:1,lanes:2,..default()}),("Железная дорога",Profile{rail:2,lanes:0,sidewalk:0.,lamps:false,..default()}),("Пожарный проезд",Profile{lanes:1,lane_width:6.,sidewalk:0.,lamps:false,fire_access:true,..default()})]{if ui.button(name).clicked(){*p=profile;changed=true;}}
    });changed
}
pub fn street_profile_ui(ui: &mut egui::Ui, profile: &mut Profile) -> bool {
    let mut changed = false;
    section(ui, "1 · Направление и скорость");
    egui::ComboBox::from_id_salt("road_class")
        .selected_text(profile.road_class.label())
        .show_ui(ui, |ui| {
            for class in RoadClass::ALL {
                changed |= ui.selectable_value(&mut profile.road_class, class, class.label()).changed();
            }
        });
    egui::ComboBox::from_id_salt("direction")
        .selected_text(profile.direction.label())
        .show_ui(ui, |ui| {
            for direction in Direction::ALL {
                changed |= ui.selectable_value(&mut profile.direction, direction, direction.label()).changed();
            }
        });
    let mut speed = profile.speed_limit_kph.unwrap_or(0);
    if ui.add(egui::DragValue::new(&mut speed)
        .range(0..=200).suffix(" км/ч").prefix("Ограничение ")).on_hover_text("0 — без ограничения в модели").changed()
    {
        profile.speed_limit_kph = (speed > 0).then_some(speed);
        changed = true;
    }
    section(ui, "2 · Ширина и полосы");
    if let Some(cross_section) = &mut profile.section {
        changed |= edit_cross_section(ui, cross_section);
        section(ui, "3 · Скругления и свет");
        changed |= ui.add(egui::Slider::new(&mut profile.radius, 2.0..=15.0)
            .suffix(" м").text("Радиус скругления")).changed();
        changed |= ui.checkbox(&mut profile.lamps, "Уличное освещение").changed();
        if profile.lamps {
            changed |= ui.add(egui::Slider::new(&mut profile.lamp_spacing, 6.0..=60.0)
                .suffix(" м").text("Шаг фонарей")).changed();
        }
        changed |= ui.checkbox(&mut profile.fire_access, "Пожарный или служебный проезд").changed();
        if ui.button("Вернуть симметрию").clicked() {
            profile.section = None;
            changed = true;
        }
    } else {
        if ui.button("Настроить профиль…").clicked() {
            let mut custom = CrossSection::from_legacy(profile);
            if custom.len() == 0 {
                custom.center.push(Band::new(BandKind::Travel, BandKind::Travel.default_width()));
            }
            if custom.valid() {
                profile.section = Some(custom);
                return true;
            }
        }
        let network_settings = (profile.road_class, profile.direction, profile.speed_limit_kph);
        changed |= profile_ui(ui, profile);
        (profile.road_class, profile.direction, profile.speed_limit_kph) = network_settings;
    }
    changed
}

fn edit_cross_section(ui: &mut egui::Ui, section: &mut CrossSection) -> bool {
    ui.small("Стороны определяются от начала улицы к концу.");
    let mut changed = false;
    if ui.button("Добавить тротуары и велодорожки").on_hover_text("Добавляет недостающие тротуары и защищённые велополосы с обеих сторон. Общая ширина увеличится.").clicked(){
        changed|=section.active_edges();
    }
    let mut count = section.len();
    ui.collapsing("Вписать в полосу отвода",|ui|{
        let [lo,hi]=section.bounds();
        let id=ui.id().with(("width",section.bands().next().map(|b|b.id)));
        let mut target=ui.data(|d|d.get_temp::<f32>(id)).unwrap_or(hi-lo);
        ui.add(egui::DragValue::new(&mut target).speed(0.1).range(1.0..=500.).suffix(" м"));
        ui.data_mut(|d|d.insert_temp(id,target));
        let mut preview=section.clone();
        let fits=preview.fit_travel(target);
        if fits {
            let w=preview.bands().find(|b|b.kind==BandKind::Travel).unwrap().width;
            ui.small(format!("Полосы движения по {w:.2} м. Остальные размеры сохраняются."));
            if ui.button("Применить ширину").clicked(){*section=preview;changed=true;}
        } else {ui.small("Добавьте полосы или увеличьте ширину.");}
        if ui.button("Отразить улицу").on_hover_text("Поменять стороны и порядок центральных полос без изменения направления движения.").clicked(){
            std::mem::swap(&mut section.left,&mut section.right);
            section.center.reverse();changed=true;
        }
    });
    for (name, bands) in [
        ("Слева · от оси", &mut section.left),
        ("Центр · слева направо", &mut section.center),
        ("Справа · от оси", &mut section.right),
    ] {
        egui::CollapsingHeader::new(name).default_open(true).show(ui, |ui| {
            let mut remove = None;
            let mut reorder = None;
            for index in 0..bands.len() {
                let last = index + 1 == bands.len();
                let band = &mut bands[index];
                ui.push_id(band.id, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        egui::ComboBox::from_id_salt("kind").width(94.0).selected_text(band.kind.label())
                            .show_ui(ui, |ui| {
                                for kind in BandKind::ALL {
                                    changed |= ui.selectable_value(&mut band.kind, kind, kind.label()).changed();
                                }
                            });
                        changed |= ui.add(egui::DragValue::new(&mut band.width).range(0.25..=100.0)
                            .speed(0.05).fixed_decimals(2).suffix(" м")).changed();
                        if ui.add_enabled(index > 0, egui::Button::new("↑")).on_hover_text("Выше").clicked() {
                            reorder = Some((index, index - 1));
                        }
                        if ui.add_enabled(!last, egui::Button::new("↓")).on_hover_text("Ниже").clicked() {
                            reorder = Some((index, index + 1));
                        }
                        if ui.add_enabled(count > 1, egui::Button::new("×")).on_hover_text("Удалить полосу").clicked() {
                            remove = Some(index);
                        }
                    });
                });
            }
            if let Some(index) = remove {
                bands.remove(index);
                count -= 1;
                changed = true;
            } else if let Some((from, to)) = reorder {
                bands.swap(from, to);
                changed = true;
            }
            ui.add_enabled_ui(count < CrossSection::MAX_BANDS, |ui| {
                ui.menu_button("Добавить полосу", |ui| {
                    for kind in BandKind::ALL {
                        if ui.button(kind.label()).clicked() {
                            bands.push(Band::new(kind, kind.default_width()));
                            count += 1;
                            changed = true;
                            ui.close_menu();
                        }
                    }
                });
            });
        });
    }
    changed
}

pub fn diagram(ui:&mut egui::Ui,p:&mut Profile)->bool{
    // Reuse a transient section for symmetric profiles. Never copy its band IDs to the project.
    let key=ui.id().with("profile-diagram");
    let cached=if p.section.is_none(){
        let cached=ui.data(|d|d.get_temp::<(Profile,CrossSection)>(key));
        match cached{
            Some((prior,section)) if prior==*p=>Some(section),
            _=>{let section=CrossSection::from_legacy(p);
                ui.data_mut(|d|d.insert_temp(key,(p.clone(),section.clone())));
                Some(section)
            }
        }
    }else{None};
    let section=p.section.as_ref().or(cached.as_ref()).unwrap();
    let [min,max]=section.bounds();
    if max<=min{ui.weak("Пустой профиль");return false}
    let (rect,response)=ui.allocate_exact_size(egui::vec2(ui.available_width(),46.),egui::Sense::hover());
    let scale=rect.width()/(max-min);
    let x=|o:f32|rect.left()+(o-min)*scale;
    let mut edit=None;
    let mut hint=None;
    for (index,(band,span)) in section.bands().zip(section.spans()).enumerate(){
        let color = match span.kind {
            BandKind::Travel => (63, 69, 77),
            BandKind::Bus | BandKind::Brt => (158, 75, 58),
            BandKind::Tram | BandKind::Rail => (139, 127, 110),
            BandKind::Cycle => (57, 123, 99),
            BandKind::Parking => (120, 126, 133),
            BandKind::Median | BandKind::Planting => (108, 146, 95),
            BandKind::Sidewalk => (184, 178, 166),
        };
        let r=egui::Rect::from_min_max(egui::pos2(x(span.min),rect.top()+4.),egui::pos2(x(span.max),rect.bottom()-4.));
        let adjustable=p.section.is_some()||matches!(span.kind,BandKind::Travel|BandKind::Parking|BandKind::Cycle|BandKind::Sidewalk|BandKind::Planting);
        let hit=ui.interact(r,response.id.with(index),if adjustable{egui::Sense::drag()}else{egui::Sense::hover()});
        let fill=egui::Color32::from_rgb(color.0,color.1,color.2);
        ui.painter().rect_filled(r.shrink(0.5),2.,fill);
        if r.width()>36.{
            let ink=if matches!(span.kind,BandKind::Sidewalk|BandKind::Rail|BandKind::Tram){egui::Color32::BLACK}else{egui::Color32::WHITE};
            ui.painter().text(r.center(),egui::Align2::CENTER_CENTER,format!("{:.2}",band.width),egui::FontId::monospace(11.),ink);
        }
        if hit.hovered()||hit.dragged(){
            hint=Some(format!("{} · {:.2} м",span.kind.label(),band.width));
            ui.painter().rect_stroke(r,2.,egui::Stroke::new(1.5_f32,ui.visuals().text_color()));
        }
        if adjustable{
            let hit=hit.on_hover_cursor(egui::CursorIcon::ResizeHorizontal);
            if hit.dragged(){
                let delta=hit.drag_delta().x/scale;
                if delta!=0.{edit=Some((band.id,span.kind,band.width+delta));}
            }
        }
    }
    ui.painter().vline(x(0.),rect.y_range(),ui.visuals().widgets.noninteractive.fg_stroke);
    ui.small(hint.unwrap_or_else(||if p.section.is_some(){"Тяните полосу для изменения ширины, м"}else{"Тяните для изменения парных полос, м"}.into()));
    if let Some((id,kind,width))=edit{return resize_band(p,id,kind,width)}
    false
}
fn resize_band(p:&mut Profile,id:u64,kind:BandKind,width:f32)->bool{
    let (value,min,max)=if let Some(s)=&mut p.section{
        let Some(b)=s.left.iter_mut().chain(&mut s.center).chain(&mut s.right).find(|b|b.id==id)else{return false};
        (&mut b.width,0.25,100.)
    }else{match kind{
        BandKind::Travel=>(&mut p.lane_width,2.,if p.fire_access{8.}else{4.5}),
        BandKind::Cycle=>(&mut p.bike,0.25,4.),
        BandKind::Parking=>(&mut p.parking,0.25,3.),
        BandKind::Planting=>(&mut p.green,0.25,6.),
        BandKind::Sidewalk=>(&mut p.sidewalk,0.25,8.),
        _=>return false
    }};
    let prev=*value;
    *value=width.clamp(min,max);
    prev!=*value
}
#[test]
fn diagram_resizes_matching_or_individual_bands(){
    let mut p=Profile::default();
    assert!(resize_band(&mut p,0,BandKind::Sidewalk,5.));
    assert_eq!(p.sidewalk,5.);
    p.section=Some(CrossSection::from_legacy(&p));
    let id=p.section.as_ref().unwrap().left.last().unwrap().id;
    assert!(resize_band(&mut p,id,BandKind::Sidewalk,3.));
    let section=p.section.unwrap();
    assert_eq!(section.left.last().unwrap().width,3.);
    assert_eq!(section.right.last().unwrap().width,5.);
}
pub fn initialize_workspace_style(
    mut contexts: Query<&mut EguiContext, (With<PrimaryWindow>, Added<EguiContext>)>,
    appearance: Res<Appearance>,
) {
    // egui activates new font definitions when the next pass begins.
    for mut context in &mut contexts {
        let ctx = context.get_mut();
        configure_workspace_fonts(ctx);
        appearance.apply(ctx);
    }
}

pub(crate) fn configure_workspace_fonts(ctx: &egui::Context) {
    use egui::FontFamily::{Monospace, Name, Proportional};
    let mut fonts = egui::FontDefinitions::default();
    for (name, data) in [
        ("plex", include_bytes!("../assets/starter/fonts/IBMPlexSans-Regular.ttf").as_slice()),
        ("medium", include_bytes!("../assets/starter/fonts/IBMPlexSans-Medium.ttf").as_slice()),
        ("semibold", include_bytes!("../assets/starter/fonts/IBMPlexSans-SemiBold.ttf").as_slice()),
        ("mono", include_bytes!("../assets/starter/fonts/IBMPlexMono-Regular.ttf").as_slice()),
        ("computer-modern", include_bytes!("../assets/starter/fonts/ComputerModern-Italic.ttf").as_slice()),
    ] {
        fonts.font_data.insert(name.into(), egui::FontData::from_static(data).into());
    }
    // Preserve egui's symbol coverage for shortcuts, arrows and technical units.
    fonts.families.entry(Proportional).or_default().insert(0, "plex".into());
    fonts.families.entry(Monospace).or_default().splice(0..0, ["mono".into(), "plex".into()]);
    for (family, face) in [("medium","medium"), ("semibold","semibold"), ("brand","computer-modern")] {
        let mut stack = fonts.families[&Proportional].clone();
        stack.insert(0, face.into());
        fonts.families.insert(Name(family.into()), stack);
    }
    ctx.set_fonts(fonts);
}

#[derive(Default)]
struct FrameMeasurement{
    frames:Vec<f64>,
    // workspace includes map, which includes district; following samples
    // are explicit nested-scope wall times, not additive CPU/GPU timings.
    workspace:Vec<f64>,map:Vec<f64>,district:Vec<f64>,unattributed:Vec<f64>,scene:[Vec<f64>;5],
    base:[u64;4],
}
impl FrameMeasurement{
    fn new()->Self{Self{frames:Vec::with_capacity(120),workspace:vec![],map:vec![],district:vec![],unattributed:vec![],scene:std::array::from_fn(|_|Vec::with_capacity(120)),base:crate::performance::counts()}}
    fn push(&mut self,wall:f64,cpu:[f64;8]){if self.frames.len()<120{
        self.frames.push(wall);self.workspace.push(cpu[0]);self.map.push(cpu[1]);self.district.push(cpu[2]);self.unattributed.push((wall-cpu[0]).max(0.));for (samples,value) in self.scene.iter_mut().zip(&cpu[3..]){samples.push(*value);}
    }}
}
#[derive(Default)]
pub struct Performance {
    open: bool,
    previous: Option<std::time::Instant>,
    pending: Option<std::time::Instant>,
    switch_ms: f32,
    frames: std::collections::VecDeque<f32>,
    measurement:Option<FrameMeasurement>,
    last_measurement:Option<serde_json::Value>,
    interval_mode:String,
}
impl Performance {
    fn tick(&mut self) {
        let now = std::time::Instant::now();let cpu=crate::performance::take_frame_cpu();
        if let Some(start) = self.pending.take() {
            self.switch_ms = now.duration_since(start).as_secs_f32() * 1000.;
        }
        if let Some(last) = self.previous.replace(now) {
            if self.frames.len() == 120 { self.frames.pop_front(); }
            let ms=now.duration_since(last).as_secs_f64()*1000.;self.frames.push_back(ms as f32);if let Some(v)=&mut self.measurement{v.push(ms,cpu);}
        }
    }

    fn show(&mut self, ctx: &egui::Context,atlas:&Atlas,streets:&StreetEditor,plan:&Planning,orbit:&Orbit) {
        if !self.open || self.frames.is_empty() {return}
        let mean = self.frames.iter().sum::<f32>() / self.frames.len() as f32;
        let worst = self.frames.iter().copied().fold(0.,f32::max);
        if self.measurement.as_ref().is_some_and(|v|v.frames.len()>=120){let v=self.measurement.take().unwrap();let base=v.base;let now=crate::performance::counts();self.last_measurement=Some(serde_json::json!({"schema":"urbanthat-ui-performance/2","source_revision":option_env!("UT_SOURCE_REVISION").unwrap_or("local"),"profile":if cfg!(debug_assertions){"debug"}else{"optimized"},"mode":self.interval_mode,"mode_end":format!("{:?} / {}",atlas.scale,atlas.desk.title()),"frame_wall":crate::performance::percentiles(&v.frames),"scope_wall_ms":{"workspace":crate::performance::percentiles(&v.workspace),"map_painter":crate::performance::percentiles(&v.map),"district_painter":crate::performance::percentiles(&v.district),"outside_workspace":crate::performance::percentiles(&v.unattributed),"boundary_preview":crate::performance::percentiles(&v.scene[0]),"terrain_projection":crate::performance::percentiles(&v.scene[1]),"visibility":crate::performance::percentiles(&v.scene[2]),"terrain_mesh":crate::performance::percentiles(&v.scene[3]),"planning_preview":crate::performance::percentiles(&v.scene[4])},"view":{"distance_m":orbit.distance,"top":orbit.top,"pixels_per_point":ctx.pixels_per_point()} ,"event_to_next_frame_ms":self.switch_ms,"viewport":[ctx.screen_rect().width(),ctx.screen_rect().height()],"quality":streets.quality,"native_roads":streets.streets.len(),"native_territorial_objects":plan.districts.len(),"rebuild_model_delta":now[0].saturating_sub(base[0]),"rebuild_visual_delta":now[1].saturating_sub(base[1]),"snapshot_delta":now[2].saturating_sub(base[2]),"worker_delta":now[3].saturating_sub(base[3]),"counters":crate::performance::counters(),"district_draw":atlas.district_cache.stats,"district_draw_current":atlas.district_draw_current&&atlas.map(),"note":"Actual application frame wall time, not GPU-only; process CPU uses single-core equivalent. Event-to-next frame is not measured input-to-display. Scope times are nested wall times; outside workspace includes egui tessellation, engine/render scheduling and OS, not GPU-only time."}));}
        egui::Window::new("Производительность").open(&mut self.open).resizable(false).show(ctx,|ui|{
            ui.monospace(format!("{:.1} кадр/с · {:.1} мс/кадр",1000./mean,mean));
            ui.small(format!("Пик за {} кадров · {:.1} мс",self.frames.len(),worst));
            crate::performance::panel(ui,&self.frames);
            if self.switch_ms > 0. {ui.label(format!("Переключение области → следующий кадр · {:.1} мс",self.switch_ms));}
            ui.small("Замер 120 фактических кадров. Для отдельного теста оставьте сцену в покое, перемещайтесь или редактируйте.");
            if ui.button("Начать замер 120 кадров").clicked(){self.measurement=Some(FrameMeasurement::new());self.interval_mode=format!("{:?} / {}",atlas.scale,atlas.desk.title());self.last_measurement=None;}
            if let Some(v)=&self.measurement{ui.label(format!("Замер: {}/120",v.frames.len()));}
            if let Some(report)=&self.last_measurement{if ui.button("Копировать JSON замера").clicked(){ui.ctx().copy_text(serde_json::to_string_pretty(report).unwrap_or_default());}}

        });
    }
}
pub fn workspace_ui(mut studio:ResMut<rendering::Studio>,mut atlas:ResMut<Atlas>,mut contexts:EguiContexts,mut state:ResMut<ImportState>,mut streets:ResMut<StreetEditor>,mut orbit:ResMut<Orbit>,mut plan:ResMut<Planning>,mut env:ResMut<Environment>,mut project:ResMut<ProjectSession>,library:Res<VisualLibrary>,mut pack:ResMut<AssetPack>,server:Res<AssetServer>,mut appearance:ResMut<Appearance>,mut focus:Local<bool>,(mut clipboard,keys,mut perf,mut views,mut commands,mut book,mut vault,mut updater,mut ai,mut simulation,windows,primary,cameras):(ResMut<bevy_egui::EguiClipboard>,Res<ButtonInput<KeyCode>>,Local<Performance>,Local<crate::views::Panel>,Commands,Local<crate::publishing::Panel>,Local<crate::knowledge::Vault>,Local<crate::updates::Updates>,Local<crate::ai::Panel>,Local<crate::simulation::Panel>,NonSend<bevy::winit::WinitWindows>,Query<Entity,With<PrimaryWindow>>,Query<(&Camera,&GlobalTransform),With<Camera3d>>)){
    // NonSend WinitWindows keeps native dialogs on the main thread (NSOpenPanel).
    let parent=primary.get_single().ok().and_then(|entity|windows.get_window(entity)).map(|window|&**window);
    let ctx=contexts.ctx_mut();
    perf.tick();let _workspace_timer=crate::performance::workspace_timer();
    if project.replay_busy(){
        streets.ui_blocked=true;streets.keyboard_blocked=true;streets.ui_dragging=false;
        egui::Window::new("История проекта").collapsible(false).resizable(false).show(ctx,|ui|{ui.spinner();ui.label("Подготовка отмены или повтора…");});
        return
    }

    // Egui text/paste/click interactions can persist metadata without rebuilding geometry.
    // Pointer motion and wheel navigation over the scene are not edits.
    let ui_event=ctx.input(|i|i.events.iter().any(|e|matches!(e,egui::Event::Text(_)|egui::Event::Paste(_)|egui::Event::Key{pressed:true,..}|egui::Event::PointerButton{pressed:false,..})));
    if ui_event&&(ctx.wants_keyboard_input()||ctx.is_pointer_over_area()||vault.open||book.open||plan.phase_ui.open){project.model_event();}

    let modifier = if cfg!(target_os = "macos") { "⌘" } else { "Ctrl+" };
    let shortcut = |key: &str| format!("{modifier}{key}");
    let narrow = ctx.screen_rect().width() < 1540.;
    let previous_desk = atlas.desk;
    poll_terrain(&mut state,&mut orbit);
    atlas.browser.sync(&state.link);
    // Do not allow background shortcuts or file commands to replace a pending decision.
    if project.open {
        streets.ui_blocked=true;
        streets.keyboard_blocked=true;
        streets.ui_dragging=false;
        project_ui(ctx,&mut project,&mut clipboard,&keys,parent);
        return;
    }
    if let Some((center,distance))=project.take_open_fit(){
        // Presentation only; retain the current workspace and its edit mode.
        orbit.target=Vec3::new(center.x,0.,center.y);
        orbit.distance=distance;orbit.top=true;
        atlas.locked=Some(Scale::Plan);atlas.scale=Scale::Plan;
        *focus=false;
    }
    vault.project_changed(&plan.strategy.vault_path,project.workspace_id());
    if vault.open {
        streets.ui_blocked=true;streets.keyboard_blocked=true;streets.ui_dragging=false;
        atlas.paint(ctx,&orbit,&plan,&streets,&state,&[]);
        vault.show(ctx,&mut plan,&mut crate::ai::Paste{clipboard:&mut clipboard,shortcut:crate::osm::paste_shortcut(&keys)});
        project.note_dirty=vault.dirty_note();
        return
    }
    let capture_active=views.capture(&mut commands, &mut state);
    if capture_active {project.capture_activity(true);
        atlas.paint(ctx,&orbit,&plan,&streets,&state,&[]);
        return;
    }
    state.publishing=book.open;
    let book_render=book.render_step(ctx,&mut state,&mut atlas,&mut orbit,&mut studio,&env,&mut streets,&mut plan,&mut views,&mut commands);project.capture_activity(book_render);if book_render{return}
    if book.open {
        streets.ui_blocked=true;
        streets.keyboard_blocked=true;
        book.show(ctx,&mut state,&mut project,&plan,&streets);
        streets.ui_dragging=ctx.is_using_pointer()&&ctx.input(|i|i.pointer.primary_down());
        project_ui(ctx,&mut project,&mut clipboard,&keys,parent);
        return;
    }
    use crate::design::{self,Action};
    if !ctx.wants_keyboard_input() && ctx.input_mut(|i|i.consume_key(egui::Modifiers::COMMAND,egui::Key::K)){appearance.palette.start();}
    let mut searching=appearance.palette.open;
    let (mirror,float_tools,float_props)=appearance.layout();
    let mut overlays=Vec::new();
    let mut show_territory=false;
    egui::TopBottomPanel::top("workspace_header").show(ctx,|ui|{
        ui.horizontal_wrapped(|ui|{
            let logo = design::brand(ui);
            egui::menu::menu_custom_button(ui, egui::Button::image(logo).frame(false), |ui|{
                ui.set_min_width(245.);
                ui.small("ФАЙЛ");
                if ui.add(egui::Button::new("Новый проект").shortcut_text(shortcut("N"))).clicked(){project.request=Some(ProjectAction::New);ui.close_menu();}
                if ui.add(egui::Button::new("Открыть…").shortcut_text(shortcut("O"))).clicked(){project.show_file_dialog(ProjectAction::Open);ui.close_menu();}
                if ui.add(egui::Button::new("Сохранить").shortcut_text(shortcut("S"))).clicked(){project.request=Some(ProjectAction::Save);ui.close_menu();}
                if ui.add(egui::Button::new("Сохранить как…").shortcut_text(shortcut("Shift+S"))).clicked(){project.show_file_dialog(ProjectAction::Save);ui.close_menu();}
                if ui.button("Восстановить автосохранение").clicked(){project.request=Some(ProjectAction::Recover);ui.close_menu();}
                if ui.add_enabled(state.receiver.is_none(),egui::Button::new("Импорт OpenStreetMap…")).clicked(){state.map_open=true;let (lat,lon)=coords(&state.input).unwrap_or((53.1291667,47.2080556));state.tile=tile_for(lat,lon,15);request_tile(&mut state);ui.close_menu();}
                ui.separator();ui.small("ПРАВКА");
                if ui.add_enabled(project.can_undo(),egui::Button::new("Отменить").shortcut_text(shortcut("Z"))).clicked(){project.request=Some(ProjectAction::Undo);ui.close_menu();}
                if ui.add_enabled(project.can_redo(),egui::Button::new("Повторить").shortcut_text(shortcut("Shift+Z"))).clicked(){project.request=Some(ProjectAction::Redo);ui.close_menu();}
                ui.separator();ui.small("НАСТРОЙКИ");
                if ui.button("Интерфейс…").clicked(){appearance.open=true;ui.close_menu();}
                ui.checkbox(&mut project.history_open,"История проекта");
                ui.checkbox(&mut project.autosave,"Автосохранение");
                if ui.button("ИИ · Подключения…").clicked(){ai.open=true;ui.close_menu();}
                if ui.button("Обновления…").clicked(){updater.open=true;ui.close_menu();}
                ui.checkbox(&mut perf.open,"Производительность");
                let quality=streets.quality;ui.menu_button(format!("Качество · {}",["Низкое","Среднее","Высокое"][quality as usize]),|ui|{for (i,label) in ["Низкое","Среднее","Высокое"].into_iter().enumerate(){if ui.selectable_value(&mut streets.quality,i as u8,label).clicked(){ui.close_menu();}}});if quality!=streets.quality{streets.dirty=true;plan.dirty=true;}
                if ui.button("Материалы и ресурсы").clicked(){env.materials_open=true;ui.close_menu();}
                if ui.button("Параметры окружения").clicked(){env.open=true;ui.close_menu();}
                ui.checkbox(&mut streets.snap_enabled,"Привязка к геометрии");ui.separator();ui.small(&project.message);
            });
            if ui.button(if project.dirty{"Сохранить •"}else{"Сохранить"}).on_hover_text(&project.message).clicked(){project.request=Some(ProjectAction::Save);}
            if ui.selectable_label(plan.wiki_ui.open,"Wiki").clicked(){if plan.wiki_ui.open{plan.wiki_ui.open=false;}else{let scope=plan.wiki_selected(&streets);plan.wiki_ui.start(scope);}}
            if ui.selectable_label(plan.phase_ui.open,"Этапность").clicked(){if plan.phase_ui.open{plan.phase_ui.open=false;}else{plan.phase_launch(&streets);}}
            if !narrow {
            let name=std::path::Path::new(&project.path).file_stem().and_then(|s|s.to_str()).unwrap_or("Без названия");ui.add_sized([144.,ui.spacing().interact_size.y],egui::Label::new(egui::RichText::new(name).strong()).truncate()).on_hover_text(&project.path);
            }
            ui.separator();
            if ui.add_enabled(project.can_undo(),egui::Button::new("Отменить").frame(false)).on_hover_text(shortcut("Z")).clicked(){project.request=Some(ProjectAction::Undo);}
            if ui.add_enabled(project.can_redo(),egui::Button::new("Повторить").frame(false)).on_hover_text(shortcut("Shift+Z")).clicked(){project.request=Some(ProjectAction::Redo);}
            ui.separator();
            if ui.button(format!("Поиск {}",shortcut("K"))).clicked(){appearance.palette.start();}
            ui.separator();
            atlas.controls(ui);
            if narrow {
                ui.menu_button("Вывод", |ui| {
                    if ui.toggle_value(&mut views.open,"Виды").clicked(){ui.close_menu();}
                    if ui.button("Альбомы").clicked(){book.open=true;ui.close_menu();}
                });
            } else {
            ui.toggle_value(&mut views.open,"Виды");
            if ui.button("Альбомы").clicked(){book.open=true;}
            }
            studio.controls(ui,&mut orbit,&mut atlas);
            if state.link.attached() && atlas.desk!=Desk::Territory {
                show_territory=ui.button("Карта ТП").on_hover_text("Карта в текущей точке").clicked();
            }
            if atlas.locked!=Some(Scale::Plan){atlas.access.open=false;}
            if ui.button("Вписать").on_hover_text("Сбросить вид").clicked(){let top=orbit.top;*orbit=Orbit{yaw:0.65,pitch:0.85,distance:370.,target:Vec3::ZERO,top};}
            ui.separator();
            if ui.selectable_label(*focus,if *focus {"Выйти из фокуса"} else {"Фокус"}).on_hover_text("Скрыть панели и управление светом").clicked(){*focus=!*focus;if *focus{state.terrain_editor.open=false;}}
            if ui.button("Точность").clicked(){plan.toggle_precision();}
            ui.separator();
            ui.menu_button("Визуал / настройки",|ui|{
                if ui.button("Окружение").clicked(){env.open=true;ui.close_menu();}
                if ui.button("Материалы").on_hover_text(&pack.message).clicked(){env.materials_open=true;ui.close_menu();}
                if ui.button("Интерфейс и панели…").clicked(){appearance.open=true;ui.close_menu();}
            });
        });
    });
    egui::TopBottomPanel::bottom("status").show(ctx,|ui|{
        ui.horizontal_top(|ui|{
        let width=(ui.available_width()-166.).max(60.);
        ui.allocate_ui(egui::vec2(width,18.),|ui|{
        ui.set_max_width(width);
        ui.horizontal_wrapped(|ui|{
            if env.visual.drawing()==Style::Diagram{
                ui.label(if atlas.map(){"Первый этаж"}else{"Функции этажей"});
                for (name,[r,g,b]) in presentation::USES{
                    let (rect,_)=ui.allocate_exact_size(egui::vec2(10.,10.),egui::Sense::hover());
                    ui.painter().rect_filled(rect,2.,egui::Color32::from_rgb(r,g,b));ui.small(name);
                }
                ui.separator();
            }
            ui.strong(if state.terrain.has_grid(){"Рельеф"}else{"Плоский рельеф"});
            if let Some(p)=if plan.tool==PlanTool::None{streets.hover}else{plan.hover}{
                if !state.terrain_editor.owns_click(){
                    ui.monospace(format!("X {:.1}   Z {:.1}   ΔH {:.2} м",p.x,p.y,state.elevation(p)));
                }
            }
            ui.separator();ui.small(format!("Участков дорог {}",streets.streets.len()+plan.section_count()));
            if narrow {
                let name = std::path::Path::new(&project.path).file_stem()
                    .and_then(|s| s.to_str()).unwrap_or("Без названия");
                ui.add_sized([128., 18.], egui::Label::new(egui::RichText::new(name).small()).truncate())
                    .on_hover_text(&project.path);
            }
            if state.status!="Пустой проект"{ui.small(&state.status);}ui.separator();ui.small(&project.message);
            ui.small("© OpenStreetMap contributors");
        });
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center),|ui|{
            if ui.small_button(crate::updates::label()).on_hover_text("Проверить обновления").clicked(){updater.open=true;}
        });
        });
    });
    if plan.phase_ui.open{
        plan.phase_workspace(ctx,&streets);
        project_ui(ctx,&mut project,&mut clipboard,&keys,parent);
        streets.ui_blocked=true;streets.keyboard_blocked=ctx.wants_keyboard_input();streets.ui_dragging=ctx.is_using_pointer()&&ctx.input(|i|i.pointer.primary_down());
        return
    }
    if atlas.desk==Desk::Territory{atlas.browser.update_wizard(ctx,&mut state,&mut orbit);}
    if !plan.hold_scale(&streets,atlas.locked){
        atlas.update(orbit.distance,ctx.screen_rect().height(),state.terrain_editor.open||plan.tool==PlanTool::Junction);
    }
    // Scale changes only representation, not the current tool or selection.
    // The explicit territorial/analytics/simulation workspaces retain their existing semantics.
    searching|=appearance.palette.open;
    let mut command=appearance.palette.show(ctx,atlas.desk);
    if let Some(i)=vault.jump.take(){
        plan.locate_note(i,&mut orbit);
        command=Some(Action::Go(Desk::Territory));
    }
    if show_territory { command=Some(Action::Go(Desk::Territory)); }
    if atlas.desk==Desk::Territory && !plan.district_ui.open && state.link.attached() &&
        (!atlas.map() || atlas.browser.pending_site(ctx)) {
        command=Some(Action::Go(Desk::Site));
    }
    if command.is_some(){*focus=false;}
    if !*focus{
    let nav=|ui:&mut egui::Ui|{
        if float_tools {ui.set_min_width(208.);}
        section(ui,"ПРОЕКТ");
        let primary_design=matches!(atlas.desk,Desk::Site|Desk::Streets|Desk::Zones|Desk::Architecture);
        ui.horizontal_wrapped(|ui|{
            if ui.selectable_label(primary_design,"Проектирование").clicked()&&!primary_design{command=Some(Action::Go(Desk::Site));}
            if ui.selectable_label(atlas.desk==Desk::Simulation,"Симуляция").clicked(){command=Some(Action::Go(Desk::Simulation));}
        });
        ui.menu_button("Данные и расширенные инструменты",|ui|{
            for (d,label) in [(Desk::Territory,"Территория / ГИС"),(Desk::Map,"Мастер-план / карта"),(Desk::Analytics,"Показатели и отчёты")]{
                if ui.selectable_label(atlas.desk==d,label).clicked(){command=Some(Action::Go(d));ui.close_menu();}
            }
            if ui.button("Смыслы · база проекта").clicked(){vault.open=true;ui.close_menu();}
        });
        let desk=atlas.desk;
        ui.add_space(9.);ui.separator();
        egui::ScrollArea::vertical().id_salt(("tools",desk as u8)).show(ui,|ui|{
        if desk==Desk::Territory{ui.spacing_mut().text_edit_width=ui.available_width()-16.;ui.spacing_mut().slider_width=104.;}
        if primary_design{
            let active=|a:Action|match a{
                Action::Plan(t)=>plan.tool==t&&!state.terrain_editor.open,
                Action::Road(t)=>plan.tool==PlanTool::None&&streets.tool==t&&!streets.default_profile.fire_access,
                Action::Grade=>state.terrain_editor.open,
                _=>false,
            };
            let mut draw=|ui:&mut egui::Ui,actions:&[Action]|{
                for &action in actions{
                    if action==Action::Remove&&!plan.has_selection(){continue}
                    if let Some(cmd)=design::COMMANDS.iter().find(|c|c.0==action){if design::button(ui,*cmd,active(action)).clicked(){command=Some(action);}}
                }
            };
            draw(ui,&[Action::Plan(PlanTool::Select),Action::Plan(PlanTool::Vertex),Action::Remove]);
            ui.separator();
            egui::CollapsingHeader::new("АРХИТЕКТУРА").default_open(true).show(ui,|ui|{draw(ui,&[Action::Plan(PlanTool::Building)]);ui.small("Тип, форма, этажность, кровля и фасад · в свойствах");});
            egui::CollapsingHeader::new("БЛАГОУСТРОЙСТВО").default_open(true).show(ui,|ui|{draw(ui,&[Action::Plan(PlanTool::Amenity),Action::Plan(PlanTool::Surface),Action::Plan(PlanTool::Parking)]);});
            ui.collapsing("УЛИЦЫ",|ui|{draw(ui,&[Action::Road(Tool::Line),Action::Road(Tool::Curve),Action::Road(Tool::Freehand),Action::Plan(PlanTool::Junction),Action::Plan(PlanTool::Stop)]);ui.collapsing("Инженерные инструменты",|ui|draw(ui,&[Action::Road(Tool::Ramp),Action::Fire]));});
            ui.collapsing("ТЕРРИТОРИЯ",|ui|{draw(ui,&[Action::Plan(PlanTool::Boundary),Action::Plan(PlanTool::Zone),Action::Import]);});
            ui.collapsing("РЕЛЬЕФ",|ui|draw(ui,&[Action::Grade]));
            ui.separator();
            ui.collapsing("Слои и подложка",|ui|{ui.checkbox(&mut atlas.base.context,"Тематические объекты");atlas.base.controls(ui,&mut state,&mut orbit);});
            ui.small(match plan.tool{PlanTool::Building|PlanTool::Surface=>"Рисуйте в сцене · Enter завершает",PlanTool::Amenity=>"Щелчок в сцене · разместить",PlanTool::Vertex=>"Перемещение/вершины · свойства",_=>"Щелчок в сцене · выбор, Esc · отмена"});
            return
        }
        if matches!(desk,Desk::Territory|Desk::Map){atlas.base.controls(ui,&mut state,&mut orbit);}
        else {ui.collapsing("Подложка и объекты ТП",|ui|{
            ui.checkbox(&mut atlas.base.context,"Объекты территориального планирования");
            atlas.base.controls(ui,&mut state,&mut orbit);
        });}
        if desk==Desk::Territory {
            let current=if plan.district_ui.open{0}else if atlas.browser.editing(){2}else{1};
            let mut mode=current;
            ui.horizontal_wrapped(|ui|{
                ui.selectable_value(&mut mode,0,"Районирование");
                ui.selectable_value(&mut mode,1,"ГИС");
                ui.selectable_value(&mut mode,2,"Объекты");
            });
            if mode!=current{
                plan.district_ui.close();plan.district_ui.open=mode==0;
                atlas.browser.set_editing(mode==2);
                atlas.locked=Some(Scale::Plan);plan.enter(&mut streets,desk);plan.clear_selection();
                return
            }
            ui.separator();
            if mode==0{
                if !atlas.map() && ui.button("К карте 2D").clicked(){atlas.locked=Some(Scale::Plan);}
                plan.district_tools(ui);return
            }
        }
        if state.link.attached(){
            if desk==Desk::Territory && !atlas.browser.editing() && atlas.browser.site_navigation(ui,&mut orbit){command=Some(Action::Go(Desk::Site));}
            if desk==Desk::Site{
                if ui.button("К карте ТП").clicked(){command=Some(Action::Go(Desk::Territory));}
                ui.checkbox(&mut atlas.browser.hide_reference,"Скрыть контуры ГИС");
            }
        }
        if desk==Desk::Territory && !atlas.browser.editing(){if atlas.browser.sites(ui,&mut state,&orbit,&mut streets,&mut plan){command=Some(Action::Go(Desk::Site));}atlas.browser.tools(ui,&mut state,&mut orbit,&mut clipboard,&keys,parent);return}
        if desk==Desk::Simulation{ui.heading("Сценарии");ui.label("Baseline / A / B · независимый снимок. Исходная геометрия только читается.");ui.small("Откройте настройки и расчёт справа. Сценарий сохраняется отдельным JSON-файлом.");return}
        if desk==Desk::Analytics{
            section(ui,"ТРАНСПОРТ");
            for &cmd in design::COMMANDS{if let Action::Report(i)=cmd.0{if i==1{section(ui,"ПРОЕКТ");}if design::button(ui,cmd,plan.stats_tab==i).clicked(){command=Some(cmd.0);}}}
            if ui.button("Пешком → карта").on_hover_text("Время пешком, маршруты, барьеры и остановки").clicked(){command=Some(Action::Access);}
            plan.overview(ui);ui.separator();ui.small("Расчёт показателей сети и проекта ведётся в границе.");
            return
        }
        if desk==Desk::Map{
            if ui.button("Смыслы · база проекта").clicked(){vault.open=true;}
            if ui.selectable_label(plan.brief_open,"Концепция и экономика").clicked(){
                plan.brief_open=!plan.brief_open;
                atlas.access.open=false;plan.enter(&mut streets,desk);
            }
            if plan.brief_open {
                ui.small("Сводка проекта в инспекторе");
                if ui.button("К функциональным зонам").clicked(){atlas.browser.set_editing(false);plan.district_ui.open=true;command=Some(Action::Go(Desk::Territory));}
                if ui.button("К аналитике").clicked(){command=Some(Action::Go(Desk::Analytics));}
                if ui.button("К инструментам карты").clicked(){plan.brief_open=false;}
                return
            }
            section(ui,"КАРТОГРАФИЯ");
            atlas.map_tools(ui);
            let cmd=design::COMMANDS.iter().find(|c|c.0==Action::Access).unwrap();
            if design::button(ui,*cmd,atlas.access.open).clicked(){command=Some(cmd.0);}
            if atlas.access.open{return}
        }
        if !matches!(desk,Desk::Site|Desk::Territory) && !atlas.access.open{plan.summary(ui,desk);}
        section(ui,"ИНСТРУМЕНТЫ");
        ui.spacing_mut().item_spacing.y=2.;
        for &cmd in design::COMMANDS{
            if !cmd.0.visible(desk){continue}
            if atlas.access.open && cmd.0!=Action::Access{continue}
            let active=match cmd.0{
                Action::Plan(t)=>plan.tool==t || (t==PlanTool::Bridge && plan.tool==PlanTool::Viaduct) && !state.terrain_editor.open,
                Action::Road(t)=>(plan.tool==PlanTool::None&&streets.tool==t&& !streets.default_profile.fire_access) || (t==Tool::Line && plan.drawing_deck()),
                Action::Fire=>plan.tool==PlanTool::None&&streets.default_profile.fire_access,
                Action::Grade=>state.terrain_editor.open,
                Action::Access=>atlas.access.open,
                Action::Remove if !plan.kind_matches(desk)||!plan.has_selection()=>continue,
                _=>false,
            };
            if design::button(ui,cmd,active).clicked(){command=Some(cmd.0);}
        }
        if atlas.access.open{return}
        ui.separator();ui.small(match plan.tool{PlanTool::Select=>match desk{
            Desk::Architecture=>"Выберите здание для правки объёма, фасада и крыши.",Desk::Zones=>"Выберите зону, в том числе под зданием.",Desk::Streets=>"Выберите улицу, остановку, сооружение или парковку.",_=>"Выберите объект на сцене или в списке."},PlanTool::Vertex=>"Выберите объект и тяните вершину.",PlanTool::Zone|PlanTool::Parking|PlanTool::Boundary|PlanTool::Building|PlanTool::Surface=>"Укажите вершины, затем нажмите Enter.",PlanTool::Amenity=>"Укажите точку в сцене.",PlanTool::Stop=>"Укажите подходящий коридор.",PlanTool::Junction=>"Щёлкните по метке перекрёстка.",PlanTool::Bridge|PlanTool::Viaduct|PlanTool::Tunnel=>"Укажите начало и конец.",PlanTool::None=>match streets.tool{Tool::Curve=>"Укажите начало, промежуточную точку и конец.",Tool::Ramp=>"Выберите исходную улицу, точку кривой и конечную улицу.",Tool::Freehand=>"Ведите курсор с зажатой кнопкой.",_=>"Укажите начало и конец."}});

        ui.add_space(10.);ui.collapsing("Управление камерой",|ui|{ui.small("T · План / перспектива");ui.small("Esc · Выбор");ui.small("ПКМ · Вращение / сдвиг плана");ui.small("Shift + ПКМ · Сдвиг");ui.small(if cfg!(target_os="macos") {"⌘ + ПКМ · Масштаб"} else {"Ctrl + ПКМ · Масштаб"});ui.small("WASD · Перемещение");});
    });};
    let index=mirror as usize*2;
    let tools_rect=design::panel(ctx,"Инструменты",!mirror,float_tools,228.,appearance.position(index),nav);
    appearance.record_panel(ctx,index,tools_rect);
    overlays.extend(tools_rect);
    let recall=views.show(ctx,&mut state,&atlas,&orbit,&studio,&env,&streets,&plan);
    if let Some(v)=&recall {command=Some(Action::Go(v.desk));}
    if let Some(action)=command{
        use Action::*;
        let next=action.target(atlas.desk);
        if matches!(action,Go(Desk::Territory)) && recall.is_none() && !show_territory {
            atlas.browser.set_editing(false);
            plan.district_ui.open=true;
            atlas.locked=Some(Scale::Plan);
        }
        if next==Desk::Map{plan.brief_open=matches!(action,Go(Desk::Map))&&recall.is_none();}
        if atlas.desk==Desk::Territory && action.territory_tool(){plan.district_ui.close();
            atlas.browser.set_editing(true);
        }
        if atlas.desk==Desk::Territory && next!=Desk::Territory{
            plan.district_ui.close();
            atlas.browser.set_editing(false);
        }
            if next!=atlas.desk{
                if state.link.attached(){
                    if atlas.desk==Desk::Territory && matches!(next,Desk::Site|Desk::Streets|Desk::Zones|Desk::Architecture){
                        atlas.browser.to_site(&state,&mut orbit);
                    }
                    if next==Desk::Territory{atlas.browser.return_to_map(&mut orbit);}
                }
                state.terrain_editor.open=false;
                atlas.access.open=false;atlas.access.cancel_pending();
                if matches!(next,Desk::Map|Desk::Territory|Desk::Analytics|Desk::Simulation){atlas.locked=Some(Scale::Plan);}
                else if matches!(atlas.desk,Desk::Territory|Desk::Map|Desk::Analytics|Desk::Simulation)&&matches!(action,Go(_)){
                    atlas.locked=Some(Scale::Street);
                }
                if state.link.attached() && (next==Desk::Territory || atlas.desk==Desk::Territory) {
                    if let Some(scale)=atlas.locked { atlas.scale=scale; }
                }
                if !matches!(next,Desk::Map|Desk::Analytics|Desk::Territory|Desk::Simulation){atlas.previous=next;}
                let tab=if atlas.desk==Desk::Analytics{plan.stats_tab}else{3};
                atlas.desk=next;plan.enter(&mut streets,next);
                if next==Desk::Analytics{plan.stats_tab=tab;}
                env.open=false;env.materials_open=false;
            }

        match action{
            Go(_)=>{},
            Report(i)=>plan.stats_tab=i,
            Layer(t)=>{atlas.set_theme(t);atlas.access.open=false;atlas.access.cancel_pending();},
            Brush(mode)=>{plan.enter(&mut streets,next);state.terrain_editor.select_brush(mode);},
            Walk(t)=>{plan.enter(&mut streets,next);atlas.access.choose(t);atlas.access.open=true;atlas.access.stale=true;atlas.locked=Some(Scale::Plan);},
            Settings=>appearance.open=true,
            Materials=>env.materials_open=true,
            Light=>env.open=true,
            Remove=>plan.delete(&mut streets),
            Import=>if state.receiver.is_none(){
                state.map_open=true;
                let (lat,lon)=coords(&state.input).unwrap_or((53.1291667,47.2080556));
                state.tile=tile_for(lat,lon,15);request_tile(&mut state);
            },
            _=>{
                plan.enter(&mut streets,next);
                state.terrain_editor.open=action==Grade && !state.terrain_editor.open;
                atlas.access.open=action==Access && !atlas.access.open;
                atlas.access.cancel_pending();
                if atlas.access.open{atlas.access.stale=true;atlas.locked=Some(Scale::Plan);}
                match action{
                    Plan(t)=>{
                        if matches!(t,PlanTool::Bridge|PlanTool::Tunnel|PlanTool::Viaduct){
                            plan.deck_profile=Some(Profile{section:None,..streets.default_profile.clone()});
                        }
                        if t==PlanTool::Building{plan.prepare_building();}
                        if matches!(t,PlanTool::Amenity|PlanTool::Surface){plan.prepare_amenity(t==PlanTool::Surface);}
                        plan.set_tool(t);
                    },
                    Road(_)|Fire=>{
                        plan.set_tool(PlanTool::None);streets.selected=None;
                        if let Road(t)=action{
                            if streets.default_profile.fire_access{streets.default_profile=Profile::default();}
                            streets.set_tool(t);plan.notice.clear();
                        }else{
                            streets.set_tool(Tool::Line);
                            streets.default_profile=Profile{road_class:RoadClass::Access,lanes:1,lane_width:6.,sidewalk:0.,lamps:false,fire_access:true,..default()};
                        }
                    }
                    _=>{}
                }
            }
        }
    }
    if let Some(v)=recall {
        v.apply(&mut state,&mut atlas,&mut orbit,&mut studio,&mut env,&mut streets,&mut plan);
    }
    if state.terrain_editor.open{atlas.access.open=false;}
    let desk=atlas.desk;
    let report=matches!(desk,Desk::Analytics|Desk::Simulation);
    let props_rect=design::panel(ctx,if report{"Отчёты"}else{"Свойства"},mirror,float_props,if desk==Desk::Simulation{495.}else if report{430.}else{335.},appearance.position(index+1),|ui|{
        ui.add_space(8.);
        ui.horizontal_wrapped(|ui| {
            ui.heading(if matches!(desk,Desk::Site|Desk::Streets|Desk::Zones|Desk::Architecture){"Свойства"}else{desk.title()});
            if report{ui.weak("Отчёты");}
        });
        ui.separator();
        if desk==Desk::Simulation{egui::ScrollArea::vertical().id_salt("simulation_workspace").show(ui,|ui|simulation.show(ui,&mut plan,&streets,project.workspace_id(),&mut orbit,parent));return}
        if desk==Desk::Map && plan.brief_open && !atlas.access.open {egui::ScrollArea::vertical().show(ui,|ui|plan.master_brief(ui));return}
        if desk==Desk::Territory && plan.district_ui.open{egui::ScrollArea::vertical().show(ui,|ui|plan.district_panel(ui,state.origin,&mut orbit,&mut vault));return}
        if desk==Desk::Territory && !atlas.browser.editing(){egui::ScrollArea::vertical().show(ui,|ui|atlas.browser.inspector(ui,&mut state.link,&mut orbit,&mut clipboard,&keys));return}
        if desk==Desk::Territory {
            ui.horizontal(|ui|{
                ui.toggle_value(&mut streets.snap_enabled,"Привязка");
                ui.add_enabled_ui(streets.snap_enabled,|ui|{
                    ui.checkbox(&mut atlas.browser.snap_gis,"Вершины и рёбра ГИС");
                });
            });
            if streets.snap_enabled {
                ui.add(egui::Slider::new(&mut streets.snap_radius,0.5..=30.).suffix(" м").text("Допуск"));
            }
        }
        if !report && !atlas.access.open && matches!(desk,Desk::Map|Desk::Territory) {
            ui.horizontal(|ui|{
                ui.selectable_value(&mut plan.stats_open,false,"Свойства");
                ui.selectable_value(&mut plan.stats_open,true,"Статистика");
            });
        }
        egui::ScrollArea::vertical().id_salt(("inspector",desk as u8,plan.stats_open,plan.stats_tab)).show(ui,|ui|{
            if report && plan.stats_tab>=3{
                if !atlas.map() && ui.button("Вернуться к плану 2D").clicked(){atlas.locked=Some(Scale::Plan);}
                plan.analytics_panel(ui,&streets,&state,&mut orbit,mirror);return}
            if report||(plan.stats_open&&matches!(desk,Desk::Map|Desk::Territory)){statistics(ui,&mut plan,&streets);return}

            if atlas.access.open{atlas.access.panel(ui,&mut plan);return}
            if matches!(desk,Desk::Site|Desk::Streets|Desk::Zones){
            ui.horizontal_wrapped(|ui|{
                if desk==Desk::Site{
                    ui.selectable_value(&mut state.terrain_editor.open,false,"Инспектор");
                    ui.selectable_value(&mut state.terrain_editor.open,true,"Рельеф");
                }
                ui.toggle_value(&mut streets.snap_enabled,"Привязка");
            });
            ui.separator();
            if state.terrain_editor.open{terrain_ui(ui,&mut state,&mut streets,&mut orbit);return}
            ui.collapsing("Привязки",|ui|{ui.checkbox(&mut streets.snap_enabled,"Включить привязки");ui.add(egui::Slider::new(&mut streets.snap_radius,0.5..=12.).suffix(" м").text("Допуск"));ui.checkbox(&mut streets.snap_ends,"Концы");ui.checkbox(&mut streets.snap_intersections,"Перекрёстки");ui.checkbox(&mut streets.snap_midpoints,"Середины");ui.checkbox(&mut streets.snap_center,"Оси");ui.checkbox(&mut streets.snap_edges,"Края дорог для участков");ui.checkbox(&mut streets.snap_grid,"Сетка");if streets.snap_grid{ui.add(egui::Slider::new(&mut streets.grid_step,1.0..=25.).suffix(" м"));}});
            }
            if matches!(plan.tool,PlanTool::Select|PlanTool::Vertex) && !plan.kind_matches(desk){
                plan.browse(ui,desk,&streets);return
            }
            if plan.drawing_deck() || (plan.tool==PlanTool::None && streets.tool==Tool::Line && !streets.default_profile.fire_access){
                plan.road_alignment(ui,&mut streets);
            }
            if plan.tool!=PlanTool::None{
                if matches!(plan.tool,PlanTool::Select|PlanTool::Vertex){plan.road_terrain(ui,&mut state,&mut streets);
                    plan.portal_report(ui,&state,&streets);}
                inspector_ui(ui,&mut plan,&mut streets,desk,&mut orbit,&state);return}
            let selected=if matches!(streets.tool,Tool::Select|Tool::Vertex){streets.selected}else{None};
            if streets.tool==Tool::Ramp {
                ui.heading("Наземный съезд");
                ui.strong(match streets.draft.len(){
                    0=>"1 / 3 · Укажите исходную улицу",
                    1=>"2 / 3 · Укажите точку кривой",
                    _=>"3 / 3 · Укажите другую улицу",
                });
                ui.small("Односторонний наземный съезд без пересечений, минимум 8 м между концами");
                if streets.draft.len()!=1 {
                    ui.label(if streets.hover.is_some() {"Улица найдена"} else {"Приблизьтесь к автодороге"});
                }
                if !streets.draft.is_empty() && ui.button("Назад · Backspace").clicked(){
                    streets.draft.pop();plan.notice.clear();
                }
                ui.small("Esc · Отмена");
                if !plan.notice.is_empty() {ui.small(&plan.notice);}
                return;
            }
            ui.heading(if selected.is_some(){"Параметры улицы"}else{"Новая улица"});
            let mut profile=if let Some(i)=selected{ui.label(&streets.streets[i].name);let len:f32=streets.streets[i].points.windows(2).map(|w|w[0].distance(w[1])).sum();ui.small(format!("Длина оси {len:.1} м"));streets.streets[i].profile.clone()}else{ui.small("Исходный профиль для черчения");streets.default_profile.clone()};
            ui.add_space(8.);ui.label(egui::RichText::new(format!("{:.2} м",profile.total())).font(crate::appearance::medium(30.)));ui.small("Ширина полосы отвода");let resized=diagram(ui,&mut profile);
            if street_profile_ui(ui,&mut profile)||resized{if let Some(i)=selected{if !streets.profile_drag{streets.checkpoint();}streets.profile_drag=ui.input(|i|i.pointer.any_down());streets.streets[i].profile=profile;streets.dirty=true;}else{streets.default_profile=profile;}}
            if !ui.input(|i|i.pointer.any_down()){streets.profile_drag=false;}
        });
    });
    appearance.record_panel(ctx,index+1,props_rect);overlays.extend(props_rect);
    if matches!(desk,Desk::Site|Desk::Architecture){egui::TopBottomPanel::bottom("timeline").show(ctx,|ui|{
        ui.horizontal_wrapped(|ui|{
            ui.strong("Солнце");
            let min=(streets.hour*60.) as u32;
            ui.monospace(format!("{:02}:{:02}",min/60,min%60));
            ui.add(egui::Slider::new(&mut streets.hour,0.0..=23.99).show_value(false));
            for (h,label) in [(6.,"Рассвет"),(12.,"Полдень"),(18.,"Сумерки"),(23.,"Ночь")]{
                if ui.selectable_label((streets.hour-h).abs()<0.1,label).clicked(){streets.hour=h;}
            }
            if !(6.0..18.0).contains(&streets.hour){
                ui.add(egui::Slider::new(&mut streets.night_gain,0.5..=3.0).text("Ночной свет"));
            }
        });
    });}
    }
    if !state.map_open && !state.terrain_editor.open && !atlas.access.open && !matches!(atlas.desk,Desk::Analytics|Desk::Simulation) && (atlas.desk!=Desk::Territory||atlas.browser.editing()){
        plan.precision_ui(ctx,&mut streets);
    }
    if material_ui(ctx,&mut env,&library,&mut pack,&server,streets.quality){streets.dirty=true;plan.dirty=true;}project_ui(ctx,&mut project,&mut clipboard,&keys,parent);let season=env.season;environment_ui(ctx,&mut env);if env.season!=season||streets.season!=env.season{streets.season=env.season;streets.dirty=true;plan.dirty=true;}
    if state.map_open{map_dialog(ctx,&mut state);}

    if !plan.hold_scale(&streets,atlas.locked){
        atlas.update(orbit.distance,ctx.screen_rect().height(),state.terrain_editor.open||plan.tool==PlanTool::Junction);
    }
    let mut ai_paste = crate::ai::Paste { clipboard: &mut clipboard, shortcut: crate::osm::paste_shortcut(&keys) };
    if !state.map_open && !searching && !project.open {
        let chat_shortcut = keys.just_pressed(KeyCode::KeyJ) && if cfg!(target_os="macos") {
            keys.any_pressed([KeyCode::SuperLeft,KeyCode::SuperRight])
        } else {
            keys.any_pressed([KeyCode::ControlLeft,KeyCode::ControlRight])
        };
        searching |= ai.workspace(ctx, project.workspace_id(), chat_shortcut, &mut ai_paste, &mut plan, state.origin, &mut streets, &mut orbit, atlas.desk==Desk::Territory, &mut vault, &mut atlas, &mut book, &state.link);
    }
    if atlas.desk==Desk::Analytics && plan.stats_tab>=3 && atlas.map() && !searching && !state.map_open{plan.analytics_input(ctx,&orbit);}
    if atlas.desk==Desk::Territory&&atlas.map()&&plan.district_ui.open&&!searching&&!state.map_open{plan.district_input(ctx,&orbit);}
    atlas.paint(ctx,&orbit,&plan,&streets,&state,&overlays);
    if !state.map_open&&!project.open{plan.wiki_workspace(ctx,&mut streets,&mut orbit,&mut atlas,&state,cameras.get_single().ok());}
    if atlas.desk==Desk::Simulation&&!state.map_open&&!project.open{let scene=if atlas.map(){None}else{cameras.get_single().ok().map(|(c,t)|(c,t,&*state))};simulation.draw(ctx,&orbit,(project.workspace_id(),streets.revision,plan.simulation_stamp()),&plan,atlas.map(),scene);}
    if atlas.map()&&!state.publishing&&!state.map_open&&!project.open{ai.sketch_overlay(ctx,&orbit);}
    if !searching && atlas.map() && !state.map_open {atlas.access.run(ctx,&orbit,&mut plan,&streets,&state);}
    if previous_desk != atlas.desk {perf.pending=perf.previous;}
    updater.tick(ctx);
    ai.show(ctx, &mut ai_paste);
    perf.show(ctx,&atlas,&streets,&plan,&orbit);
    appearance.show(ctx);
    if ui_event&&(ctx.wants_keyboard_input()||ctx.is_pointer_over_area()){project.model_event();}
    streets.ui_blocked=plan.wiki_ui.consume_pick||atlas.switching_view()||searching||state.map_open||ctx.is_pointer_over_area()||ctx.wants_pointer_input();
    streets.keyboard_blocked=searching||state.map_open||ctx.wants_keyboard_input();
    streets.ui_dragging=ctx.is_using_pointer()&&ctx.input(|i|i.pointer.primary_down());
}
fn map_dialog(ctx:&egui::Context,state:&mut ImportState){
    let result=state.tile_rx.as_ref().and_then(|rx|match rx.lock().ok()?.try_recv(){Ok(r)=>Some(r),Err(mpsc::TryRecvError::Disconnected)=>Some(Err("Загрузка карты остановлена".into())),Err(mpsc::TryRecvError::Empty)=>None});
    if let Some(result)=result{state.tile_rx=None;match result.and_then(|b|image::load_from_memory(&b).map_err(|e|e.to_string())){Ok(img)=>{let rgba=img.to_rgba8();state.texture=Some(ctx.load_texture("osm",egui::ColorImage::from_rgba_unmultiplied([rgba.width() as usize,rgba.height() as usize],rgba.as_raw()),egui::TextureOptions::LINEAR));state.map_status="Карта готова".into();},Err(e)=>state.map_status=format!("Ошибка карты — {e}")}}
    let mut open=true;egui::Window::new("Импорт OpenStreetMap").open(&mut open).collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER,egui::vec2(0.,0.)).show(ctx,|ui|{
        ui.small("Перемещайтесь по карте или введите широту и долготу.");
        ui.horizontal(|ui|{ui.text_edit_singleline(&mut state.input);if ui.button("Перейти").clicked(){if let Some((lat,lon))=coords(&state.input){state.tile=tile_for(lat,lon,state.tile.2);request_tile(state);}else{state.map_status="Неверные координаты".into();}}});
        let mut move_tile=(0,0,0);
        if let Some(tex)=&state.texture{
            let response=ui.add(egui::Image::new((tex.id(),egui::vec2(440.,440.))).sense(egui::Sense::drag()));
            if response.dragged(){state.drag+=ctx.input(|i|i.pointer.delta());}
            if response.drag_stopped(){move_tile.0=-(state.drag.x/220.).round() as i32;move_tile.1=-(state.drag.y/220.).round() as i32;state.drag=egui::Vec2::ZERO;}
            if response.hovered(){let scroll=ctx.input(|i|i.smooth_scroll_delta.y);if scroll.abs()>10.{move_tile.2=if scroll>0.{1}else{-1};}}
        }else{ui.allocate_ui(egui::vec2(440.,440.),|ui|{ui.label(&state.map_status);});}
        ui.horizontal(|ui|{for (label,dx,dy,dz) in [("Запад",-1,0,0),("Восток",1,0,0),("Север",0,-1,0),("Юг",0,1,0),("−",0,0,-1),("+",0,0,1)]{if ui.button(label).clicked(){move_tile=(dx,dy,dz);}}});
        if move_tile!=(0,0,0){let (mut x,mut y,mut z)=state.tile;x+=move_tile.0;y+=move_tile.1;let new_z=(z+move_tile.2).clamp(12,18);if new_z!=z{let (lat,lon)=tile_center((x,y,z));(x,y,z)=tile_for(lat,lon,new_z);}let n=1_i32<<z;state.tile=(x.rem_euclid(n),y.clamp(0,n-1),z);let (lat,lon)=tile_center(state.tile);state.input=format!("{lat:.7}, {lon:.7}");request_tile(state);}
        ui.small(&state.map_status);ui.small("Импортируется участок фиксированного размера вокруг заданной точки.");
        ui.horizontal(|ui|{if ui.button("Загрузить участок").clicked(){if coords(&state.input).is_some(){start_import(state);state.map_open=false;}else{state.map_status="Неверные координаты".into();}}if ui.button("Отмена").clicked(){state.map_open=false;}ui.hyperlink_to("© OpenStreetMap contributors","https://www.openstreetmap.org/copyright");});
    });if !open{state.map_open=false;}
}
pub fn poll_import(mut c:Commands,mut state:ResMut<ImportState>,mut m:ResMut<Assets<Mesh>>,mut a:ResMut<Assets<StandardMaterial>>,old:Query<Entity,With<CityGeometry>>,mut orbit:ResMut<Orbit>,mut streets:ResMut<StreetEditor>,mut plan:ResMut<Planning>){
    let result=state.receiver.as_ref().and_then(|rx|match rx.lock().ok()?.try_recv(){Ok(r)=>Some(r),Err(mpsc::TryRecvError::Disconnected)=>Some(Err("Импорт остановлен".into())),Err(mpsc::TryRecvError::Empty)=>None});
    if let Some(result)=result{
        state.receiver=None;
        match result{
            Err(e)=>state.status=format!("Ошибка импорта — {e}"),
            Ok((lat,lon,data))=>{
                let mut buildings=0;let mut roads=0;let mut imported=Vec::new();let mut imported_buildings=Vec::new();let mut imported_features=Vec::new();



                for way in data.elements{
                    let (Some(tags),Some(points))=(way.tags,way.geometry) else{continue};
                    let mut source=ObjectSource{provider:"OpenStreetMap".into(),reference:way.id.map(|id|format!("https://www.openstreetmap.org/{}/{id}",if way.kind.is_empty(){"way"}else{way.kind.as_str()})).unwrap_or_default(),attributes:tags.iter().map(|(k,v)|(k.clone(),v.clone())).collect(),..default()};
                    let mut poly:Vec<Vec2>=points.iter().map(|p|Vec2::new(((p.lon-lon)*111320.*lat.to_radians().cos()) as f32,((lat-p.lat)*111132.) as f32)).collect();
                    if tags.contains_key("building"){
                        if poly.first()!=poly.last(){continue}
                        poly.pop();poly.dedup();
                        let number=|k:&str|tags.get(k).and_then(|s|s.trim().trim_end_matches('m').trim().parse::<f32>().ok()).filter(|n|n.is_finite()&&*n>0.);
                        let (h,basis)=if let Some(h)=number("height"){(h,"OSM height")}else if let Some(n)=number("building:levels"){(n*3.2,"OSM building:levels × model 3.2 m")}else{(3.2,"Схематический объём; фактическая высота и этажность неизвестны")};source.height_basis=basis.into();
                        if prism(&poly,h.clamp(2.,300.)).is_some(){imported_buildings.push((poly,h.clamp(2.,300.),source));buildings+=1;}
                    }else if let Some(kind)=tags.get("highway").or_else(||tags.get("railway")){
                        let role=crate::object_source::transport_way(tags.get("highway").map(String::as_str),tags.get("railway").map(String::as_str),tags.get("public_transport").map(String::as_str));
                        if role==crate::object_source::TransportWay::Object{
                            use crate::planning::districts::{Feature,Kind};
                            let closed=poly.first()==poly.last()&&poly.len()>3;
                            if closed{poly.pop();}poly.dedup();
                            let k=if closed{Kind::TransportArea}else{Kind::TransportLine};
                            let mut f=Feature::new(k,poly.clone(),tags.get("name").cloned().unwrap_or_else(||kind.clone()));f.source=Some(source.clone());
                            if !f.valid()&&closed{let mut line=poly;line.push(line[0]);f=Feature::new(Kind::TransportLine,line,tags.get("name").cloned().unwrap_or_else(||kind.clone()));f.source=Some(source);}
                            if f.valid(){imported_features.push(f);}continue
                        }
                        let w=match kind.as_str(){"primary"=>12.,"secondary"=>9.,"footway"|"path"|"cycleway"=>2.,_=>6.};
                        if poly.len()<2{continue} let road_class = RoadClass::from_highway(tags.get("highway").map(String::as_str));
                        let direction = Direction::from_osm(tags.get("oneway").map(String::as_str), tags.get("junction").is_some_and(|tag| tag == "roundabout") || kind == "motorway");
                        let speed_limit_kph = tags.get("maxspeed").and_then(|value| parse_speed_limit(value));
                        let lanes=tags.get("lanes").and_then(|s|s.parse::<u32>().ok()).unwrap_or(if w>8.{4}else if w>3.{2}else{1}).clamp(1,8); imported.push(Street{source:Some(source),id:new_id(),points:poly,profile:match role{crate::object_source::TransportWay::Track(rail)=>Profile{rail,lanes:0,sidewalk:0.,lamps:false,..default()},crate::object_source::TransportWay::Path(cycle)=>crate::object_source::nonmotor_profile(cycle,tags.get("width").and_then(|v|v.parse().ok()).unwrap_or(2.)),_=>Profile{road_class,direction,speed_limit_kph,lanes,lane_width:w/lanes as f32,sidewalk:if w>3.{1.5}else{0.},lamps:w>3.,..default()}},name:tags.get("name").cloned().unwrap_or_else(||kind.clone()),layer:tags.get("layer").and_then(|s|s.parse().ok()).unwrap_or(if tags.get("bridge").is_some_and(|s|s!="no"){1}else if tags.get("tunnel").is_some_and(|s|s!="no"){-1}else{0})});
                        roads+=1;
                    }
                }
                if buildings+roads+imported_features.len()>0{
                    for entity in &old{c.entity(entity).despawn();} streets.replace(imported);plan.clear();buildings=0;for (ring,height,source) in imported_buildings{if plan.import_native_building(ring,height,Some(source)).is_some(){buildings+=1;}}
                    let thematic=imported_features.len();plan.districts=imported_features.into();plan.district_revision=new_id();
                    state.origin=Some([lat,lon]);orbit.target=Vec3::ZERO;orbit.distance=650.;
                    state.status=format!("Загружено зданий {buildings}, коридоров {roads}, транспортных объектов {thematic}");
                }else{state.status="Нет подходящей геометрии OSM. Сцена сохранена.".into();}
            }
        }
    }
}


#[test]
fn terrain_inspector_fits_sidebar(){
    let ctx=egui::Context::default();
    configure_workspace_fonts(&ctx);
    Appearance::default().apply(&ctx);
    let mut state=ImportState::default();
    state.terrain=TerrainProject::demo();
    state.terrain_editor.open=true;
    let mut streets=StreetEditor::default();
    let mut orbit=Orbit{yaw:0.,pitch:0.8,distance:370.,target:Vec3::ZERO,top:false};
    let result=ctx.run(egui::RawInput::default(),|ctx|{
        egui::SidePanel::right("test").exact_width(300.).show(ctx,|ui|{
            let width=ui.available_width();
            terrain_ui(ui,&mut state,&mut streets,&mut orbit);
            assert!(ui.min_rect().width()<=width+1.,"width {} > {}",ui.min_rect().width(),width);
        });
    });
    assert!(!result.shapes.is_empty());
}
