use super::*;
use bevy::window::PrimaryWindow;
use bevy_egui::{egui, EguiContext, EguiContexts};
use std::sync::{mpsc,Mutex};

#[derive(Component)]pub struct CityGeometry;
#[derive(Resource)]
pub struct ImportState{
    pub terrain:TerrainProject,pub terrain_revision:u64,pub terrain_editor:TerrainEditor,
    input:String,receiver:Option<Mutex<mpsc::Receiver<Result<(f64,f64,Osm),String>>>>,status:String,
    pub origin:Option<[f64;2]>,pub map_open:bool,tile:(i32,i32,i32),tile_rx:Option<Mutex<mpsc::Receiver<Result<Vec<u8>,String>>>>,
    map_status:String,texture:Option<egui::TextureHandle>,drag:egui::Vec2,
}
impl Default for ImportState{fn default()->Self{Self{terrain:TerrainProject::default(),terrain_revision:0,terrain_editor:TerrainEditor::default(),input:"52.373, 4.895".into(),receiver:None,status:"Empty project".into(),origin:None,map_open:false,tile:(0,0,15),tile_rx:None,map_status:String::new(),texture:None,drag:egui::Vec2::ZERO}}}
impl ImportState{pub fn cancel_pending(&mut self){self.terrain_editor.cancel_pending();self.receiver=None;self.map_open=false;self.tile_rx=None;}}
fn tile_for(lat:f64,lon:f64,z:i32)->(i32,i32,i32){let n=2_f64.powi(z);(((lon+180.)/360.*n).floor() as i32,((1.-lat.to_radians().tan().asinh()/std::f64::consts::PI)/2.*n).floor() as i32,z)}
fn tile_center((x,y,z):(i32,i32,i32))->(f64,f64){let n=2_f64.powi(z);((std::f64::consts::PI*(1.-2.*(y as f64+0.5)/n)).sinh().atan().to_degrees(),(x as f64+0.5)/n*360.-180.)}
fn coords(input:&str)->Option<(f64,f64)>{let mut it=input.split(',');let lat=it.next()?.trim().parse::<f64>().ok()?;let lon=it.next()?.trim().parse::<f64>().ok()?;if it.next().is_some()||!lat.is_finite()||!lon.is_finite()||lat.abs()>85.||lon.abs()>179.99{return None}Some((lat,lon))}
fn start_import(state:&mut ImportState){
    if state.receiver.is_some(){return}
    let Some((lat,lon))=coords(&state.input)else{state.status="Invalid coordinates".into();return};
    let (tx,rx)=mpsc::channel();std::thread::spawn(move||{let _=tx.send(osm(lat,lon).map(|d|(lat,lon,d)));});state.receiver=Some(Mutex::new(rx));state.status="Importing buildings and streets…".into();
}
fn request_tile(state:&mut ImportState){
    let (x,y,z)=state.tile;let (tx,rx)=mpsc::channel();state.tile_rx=Some(Mutex::new(rx));state.map_status="Loading map…".into();state.texture=None;
    std::thread::spawn(move||{use std::io::Read;let url=format!("https://tile.openstreetmap.org/{z}/{x}/{y}.png");let result=ureq::AgentBuilder::new().timeout(std::time::Duration::from_secs(15)).build().get(&url).set("User-Agent","UrbanThatNative/0.2 (https://github.com/nmtht/urbanthat-)").call().map_err(|e|e.to_string()).and_then(|r|{let mut b=vec![];r.into_reader().take(2_000_000).read_to_end(&mut b).map_err(|e|e.to_string())?;Ok(b)});let _=tx.send(result);});
}
fn section(ui:&mut egui::Ui,title:&str){ui.add_space(12.);ui.label(egui::RichText::new(title).size(12.).strong());ui.add_space(5.);}
pub fn profile_ui(ui:&mut egui::Ui,p:&mut Profile)->bool{
    let mut changed=false;
    section(ui,"CARRIAGEWAY");changed|=ui.checkbox(&mut p.fire_access,"Fire access / service drive").changed();if p.fire_access{ui.small("Design width depends on building height (3.5 / 4.2 / 6 m).");}
    changed|=ui.add(egui::Slider::new(&mut p.lanes,0..=8).text("General lanes")).changed();
    changed|=ui.add(egui::Slider::new(&mut p.lane_width,2.0..=if p.fire_access{8.0}else{4.5}).step_by(0.25).suffix(" m").text("Lane width")).changed();
    changed|=ui.checkbox(&mut p.bus,"Dedicated bus lanes").changed();changed|=ui.checkbox(&mut p.brt,"BRT · 2 × 3.75 m").changed();
    let rail=p.rail;egui::ComboBox::from_id_salt("rail_profile").selected_text(["No rail","Light rail / tram","Heavy rail"][p.rail as usize]).show_ui(ui,|ui|{for (i,label) in ["No rail","Light rail / tram","Heavy rail"].into_iter().enumerate(){ui.selectable_value(&mut p.rail,i as u8,label);}});changed|=p.rail!=rail;
    section(ui,"STREET EDGE · EACH SIDE");
    changed|=ui.add(egui::Slider::new(&mut p.bike,0.0..=4.0).step_by(0.25).suffix(" m").text("Cycle track")).changed();
    changed|=ui.add(egui::Slider::new(&mut p.parking,0.0..=3.0).step_by(0.25).suffix(" m").text("Parking")).changed();
    changed|=ui.add(egui::Slider::new(&mut p.green,0.0..=6.0).step_by(0.5).suffix(" m").text("Planting")).changed();
    changed|=ui.add(egui::Slider::new(&mut p.sidewalk,0.0..=8.0).step_by(0.25).suffix(" m").text("Sidewalk")).changed();
    section(ui,"DETAILS");
    changed|=ui.add(egui::Slider::new(&mut p.radius,2.0..=15.0).step_by(0.5).suffix(" m").text("Corner radius")).changed();
    changed|=ui.checkbox(&mut p.lamps,"Street lighting").changed();
    if p.lamps{changed|=ui.add(egui::Slider::new(&mut p.lamp_spacing,6.0..=60.0).step_by(1.).suffix(" m").text("Lamp spacing")).changed();}
    ui.add_space(8.);
    ui.horizontal_wrapped(|ui|{
        for (name,profile) in [("Local",Profile::default()),("Complete street",Profile{parking:2.25,green:1.5,..default()}),("Transit avenue",Profile{lanes:4,bus:true,green:2.,sidewalk:3.,..default()}),("Cycle street",Profile{bike:2.,green:1.5,..default()}),("BRT",Profile{brt:true,lanes:2,..default()}),("Tram",Profile{rail:1,lanes:2,..default()}),("Railway",Profile{rail:2,lanes:0,sidewalk:0.,lamps:false,..default()}),("Fire access",Profile{lanes:1,lane_width:6.,sidewalk:0.,lamps:false,fire_access:true,..default()})]{if ui.button(name).clicked(){*p=profile;changed=true;}}
    });changed
}
pub fn street_profile_ui(ui: &mut egui::Ui, profile: &mut Profile) -> bool {
    let mut changed = false;
    section(ui, "STREET NETWORK");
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
        .range(0..=200).suffix(" km/h").prefix("Speed limit ")).on_hover_text("0 leaves the limit unspecified").changed()
    {
        profile.speed_limit_kph = (speed > 0).then_some(speed);
        changed = true;
    }
    section(ui, "CROSS-SECTION");
    if let Some(cross_section) = &mut profile.section {
        changed |= edit_cross_section(ui, cross_section);
        section(ui, "DETAILS");
        changed |= ui.add(egui::Slider::new(&mut profile.radius, 2.0..=15.0)
            .suffix(" m").text("Corner radius")).changed();
        changed |= ui.checkbox(&mut profile.lamps, "Street lighting").changed();
        if profile.lamps {
            changed |= ui.add(egui::Slider::new(&mut profile.lamp_spacing, 6.0..=60.0)
                .suffix(" m").text("Lamp spacing")).changed();
        }
        changed |= ui.checkbox(&mut profile.fire_access, "Fire access / service drive").changed();
        if ui.button("Restore symmetric profile").clicked() {
            profile.section = None;
            changed = true;
        }
    } else {
        if ui.button("Customize cross-section…").clicked() {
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
    ui.small("Left and right face from the start of the street toward its end.");
    let mut count = section.len();
    let mut changed = false;
    for (name, bands) in [
        ("Left · axis to edge", &mut section.left),
        ("Center · left to right", &mut section.center),
        ("Right · axis to edge", &mut section.right),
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
                            .speed(0.05).fixed_decimals(2).suffix(" m")).changed();
                        if ui.add_enabled(index > 0, egui::Button::new("↑")).on_hover_text("Move up").clicked() {
                            reorder = Some((index, index - 1));
                        }
                        if ui.add_enabled(!last, egui::Button::new("↓")).on_hover_text("Move down").clicked() {
                            reorder = Some((index, index + 1));
                        }
                        if ui.add_enabled(count > 1, egui::Button::new("×")).on_hover_text("Remove band").clicked() {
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
                ui.menu_button("Add band", |ui| {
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

fn section_diagram(ui: &mut egui::Ui, section: &CrossSection) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 35.0), egui::Sense::hover());
    let [min, max] = section.bounds();
    let scale = rect.width() / (max - min);
    let x = |offset: f32| rect.left() + (offset - min) * scale;
    for span in section.spans() {
        let color = match span.kind {
            BandKind::Travel => (63, 69, 77),
            BandKind::Bus | BandKind::Brt => (158, 75, 58),
            BandKind::Tram | BandKind::Rail => (139, 127, 110),
            BandKind::Cycle => (57, 123, 99),
            BandKind::Parking => (120, 126, 133),
            BandKind::Median | BandKind::Planting => (108, 146, 95),
            BandKind::Sidewalk => (184, 178, 166),
        };
        let band_rect = egui::Rect::from_min_max(
            egui::pos2(x(span.max), rect.top() + 4.0),
            egui::pos2(x(span.min), rect.bottom() - 4.0),
        );
        ui.painter().rect_filled(band_rect.shrink(0.5), 1.0, egui::Color32::from_rgb(color.0, color.1, color.2));
    }
    ui.painter().vline(x(0.0), rect.y_range(), ui.visuals().widgets.noninteractive.fg_stroke);
    ui.horizontal(|ui| {
        ui.small("Left");
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| { ui.small("Right"); });
    });
}

pub fn diagram(ui:&mut egui::Ui,p:&Profile){
    if let Some(section) = &p.section { section_diagram(ui, section); return; }
    let (rect,_)=ui.allocate_exact_size(egui::vec2(ui.available_width(),45.),egui::Sense::hover());let paint=ui.painter();let mut x=rect.left();let total=p.total().max(1.);let scale=rect.width()/total;let mut band=|w:f32,c:egui::Color32|{if w>0.01{let next=x+w*scale;paint.rect_filled(egui::Rect::from_min_max(egui::pos2(x,rect.top()+8.),egui::pos2(next,rect.bottom()-8.)),2.,c);x=next;}};
    let walk=egui::Color32::from_rgb(184,179,168);let green=egui::Color32::from_rgb(111,153,95);let park=egui::Color32::from_rgb(119,126,133);let bus=egui::Color32::from_rgb(178,88,68);let road=egui::Color32::from_rgb(56,63,70);
    let cycle=egui::Color32::from_rgb(55,120,100);let rail=egui::Color32::from_rgb(135,130,120);band(p.sidewalk,walk);band(p.green,green);band(p.bike,cycle);band(p.parking,park);band(p.transit_width()/2.,bus);for i in 0..p.lanes{if i==p.lanes/2{band(p.rail_width(),rail);}band(p.lane_width-0.06,road);band(0.06,if i==p.lanes-1{road}else{egui::Color32::WHITE});}if p.lanes==0{band(p.rail_width(),rail);}band(p.transit_width()/2.,bus);band(p.parking,park);band(p.bike,cycle);band(p.green,green);band(p.sidewalk,walk);
    ui.horizontal_wrapped(|ui|{for (name,c) in [("Walk",walk),("Green",green),("Park",park),("Cycle",cycle),("Bus/BRT",bus),("Rail",rail),("Drive",road)]{ui.colored_label(c,"●");ui.small(name);}});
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

fn configure_workspace_fonts(ctx:&egui::Context){
    let mut fonts=egui::FontDefinitions::default();
    fonts.font_data.insert("manrope".into(),egui::FontData::from_static(include_bytes!("../assets/starter/fonts/Manrope.ttf")).into());
    fonts.font_data.insert("computer-modern".into(),egui::FontData::from_static(include_bytes!("../assets/starter/fonts/ComputerModern-Italic.ttf")).into());
    fonts.families.entry(egui::FontFamily::Proportional).or_default().insert(0,"manrope".into());
    fonts.families.insert(egui::FontFamily::Name("brand".into()),vec!["computer-modern".into(),"manrope".into()]);
    ctx.set_fonts(fonts);
}
pub fn workspace_ui(mut studio:ResMut<rendering::Studio>,mut atlas:ResMut<Atlas>,mut contexts:EguiContexts,mut state:ResMut<ImportState>,mut streets:ResMut<StreetEditor>,mut orbit:ResMut<Orbit>,mut plan:ResMut<Planning>,mut env:ResMut<Environment>,mut project:ResMut<ProjectSession>,library:Res<VisualLibrary>,mut pack:ResMut<AssetPack>,server:Res<AssetServer>,mut appearance:ResMut<Appearance>,mut focus:Local<bool>){
    let ctx=contexts.ctx_mut();
    poll_terrain(&mut state,&mut orbit);
    egui::TopBottomPanel::top("workspace_header").show(ctx,|ui|{
        ui.horizontal_wrapped(|ui|{
            let logo = egui::RichText::new("urban that!")
                .font(egui::FontId::new(26., egui::FontFamily::Name("brand".into())));
            egui::menu::menu_custom_button(ui, egui::Button::new(logo).frame(false), |ui|{
                ui.set_min_width(245.);
                ui.small("FILE");
                if ui.button("New project                  ⌘N").clicked(){project.request=Some(ProjectAction::New);ui.close_menu();}
                if ui.button("Open…                          ⌘O").clicked(){project.show_file_dialog(ProjectAction::Open);ui.close_menu();}
                if ui.button("Save                             ⌘S").clicked(){project.request=Some(ProjectAction::Save);ui.close_menu();}
                if ui.button("Save as…                    ⇧⌘S").clicked(){project.show_file_dialog(ProjectAction::Save);ui.close_menu();}
                if ui.button("Recover autosave").clicked(){project.request=Some(ProjectAction::Recover);ui.close_menu();}
                if ui.add_enabled(state.receiver.is_none(),egui::Button::new("Import OpenStreetMap…")).clicked(){state.map_open=true;let (lat,lon)=coords(&state.input).unwrap_or((52.373,4.895));state.tile=tile_for(lat,lon,15);request_tile(&mut state);ui.close_menu();}
                ui.separator();ui.small("EDIT");
                if ui.add_enabled(project.can_undo(),egui::Button::new("Undo                            ⌘Z")).clicked(){project.request=Some(ProjectAction::Undo);ui.close_menu();}
                if ui.add_enabled(project.can_redo(),egui::Button::new("Redo                          ⇧⌘Z")).clicked(){project.request=Some(ProjectAction::Redo);ui.close_menu();}
                ui.separator();ui.small("PREFERENCES");
                if ui.button("Interface…").clicked(){appearance.open=true;ui.close_menu();}
                ui.checkbox(&mut project.autosave,"Recovery autosave");
                let quality=streets.quality;ui.menu_button(format!("Graphics · {}",["Low","Medium","High"][quality as usize]),|ui|{for (i,label) in ["Low","Medium","High"].into_iter().enumerate(){if ui.selectable_value(&mut streets.quality,i as u8,label).clicked(){ui.close_menu();}}});if quality!=streets.quality{streets.dirty=true;plan.dirty=true;}
                if ui.button("Materials & visual assets").clicked(){env.materials_open=true;ui.close_menu();}
                if ui.button("Environment settings").clicked(){env.open=true;ui.close_menu();}
                ui.checkbox(&mut streets.snap_enabled,"Snap to geometry");ui.separator();ui.small(&project.message);
            });
            if ui.button(if project.dirty{"Save •"}else{"Save"}).on_hover_text(&project.message).clicked(){project.request=Some(ProjectAction::Save);}
            let name=std::path::Path::new(&project.path).file_stem().and_then(|s|s.to_str()).unwrap_or("Untitled");ui.add(egui::Label::new(egui::RichText::new(name).strong()).truncate()).on_hover_text(&project.path);
            ui.separator();
            if ui.add_enabled(project.can_undo(),egui::Button::new("Undo").frame(false)).on_hover_text("Undo · ⌘Z").clicked(){project.request=Some(ProjectAction::Undo);}
            if ui.add_enabled(project.can_redo(),egui::Button::new("Redo").frame(false)).on_hover_text("Redo · ⇧⌘Z").clicked(){project.request=Some(ProjectAction::Redo);}
            ui.separator();
            atlas.controls(ui);
            studio.controls(ui,&mut orbit,&mut atlas);
            if atlas.locked!=Some(Scale::Plan){atlas.access.open=false;}
            if ui.button("Frame").on_hover_text("Reset view").clicked(){let top=orbit.top;*orbit=Orbit{yaw:0.65,pitch:0.85,distance:370.,target:Vec3::ZERO,top};}
            ui.separator();
            if ui.selectable_label(*focus,"Focus").on_hover_text("Hide side panels and lighting controls").clicked(){*focus=!*focus;if *focus{state.terrain_editor.open=false;}}
            ui.menu_button("Studio",|ui|{
                if ui.button("Environment").clicked(){env.open=true;ui.close_menu();}
                if ui.button("Materials").on_hover_text(&pack.message).clicked(){env.materials_open=true;ui.close_menu();}
                if ui.button("Interface").clicked(){appearance.open=true;ui.close_menu();}
            });
        });
    });
    egui::TopBottomPanel::bottom("status").show(ctx,|ui|{
        ui.horizontal_wrapped(|ui|{
            if env.visual.drawing()==Style::Diagram{
                ui.label(if atlas.map(){"Ground floor"}else{"Floor use"});
                for (name,[r,g,b]) in presentation::USES{
                    let (rect,_)=ui.allocate_exact_size(egui::vec2(10.,10.),egui::Sense::hover());
                    ui.painter().rect_filled(rect,2.,egui::Color32::from_rgb(r,g,b));ui.small(name);
                }
                ui.separator();
            }
            ui.strong(if state.terrain.has_grid(){"Terrain"}else{"Flat ground"});
            if let Some(p)=if plan.tool==PlanTool::None{streets.hover}else{plan.hover}{
                if !state.terrain_editor.owns_click(){
                    ui.monospace(format!("X {:.1}   Z {:.1}   ΔH {:.2} m",p.x,p.y,state.elevation(p)));
                }
            }
            ui.separator();ui.small(format!("{} streets",streets.streets.len()));
            if state.status!="Empty project"{ui.small(&state.status);}ui.separator();ui.small(&project.message);
            ui.small("© OpenStreetMap contributors");
        });
    });
    if !plan.hold_scale(&streets,atlas.locked){
        atlas.update(orbit.distance,ctx.screen_rect().height(),state.terrain_editor.open||plan.tool==PlanTool::Junction);
    }
    if atlas.desk!=Desk::Analytics{
        if atlas.map() && atlas.desk!=Desk::Map{
            atlas.previous=atlas.desk;
            atlas.desk=Desk::Map;
            plan.enter(&mut streets,Desk::Map);
        }else if !atlas.map() && atlas.desk==Desk::Map{
            atlas.desk=atlas.previous;
            plan.enter(&mut streets,atlas.desk);
            atlas.access.open=false;
        }else if plan.tool==PlanTool::None && matches!(streets.tool,Tool::Line|Tool::Curve|Tool::Freehand|Tool::Ramp) && !atlas.map(){
            if atlas.desk!=Desk::Streets{plan.stats_tab=0;plan.stats_open=false;}
            atlas.desk=Desk::Streets;
        }
    }
    if !*focus{
    egui::SidePanel::left("task_nav").resizable(true).default_width(199.).width_range(175.0..=265.0).show(ctx,|ui|{
        section(ui,"WORKSPACE");
        if let Some(next)=atlas.desk.navigation(ui){
            if next!=atlas.desk{
                state.terrain_editor.open=false;
                atlas.access.open=false;atlas.access.cancel_pending();
                if next==Desk::Map{atlas.locked=Some(Scale::Plan);}
                else if next==Desk::Architecture && atlas.locked==Some(Scale::District){atlas.locked=Some(Scale::Street);}
                else if next!=Desk::Analytics && (atlas.map()||atlas.locked==Some(Scale::Plan)){
                    atlas.locked=Some(if next==Desk::Architecture{Scale::Street}else{Scale::District});
                }
                if next!=Desk::Map && next!=Desk::Analytics{atlas.previous=next;}
                let tab=plan.stats_tab;
                atlas.desk=next;plan.enter(&mut streets,next);
                if next==Desk::Analytics{plan.stats_tab=tab;}
                env.open=false;env.materials_open=false;
            }
        }
        let desk=atlas.desk;
        ui.add_space(9.);ui.separator();
        egui::ScrollArea::vertical().id_salt(("tools",desk as u8)).show(ui,|ui|{
        if desk==Desk::Analytics{
            section(ui,"REPORT");
            for (i,name) in ["Street network","Land balance","Floor area"].iter().enumerate(){ui.selectable_value(&mut plan.stats_tab,i as u8,*name);}
            plan.overview(ui);ui.separator();ui.small("Reports follow the project boundary. Select a design workspace to resume editing.");
            return
        }
        if desk==Desk::Map{
            section(ui,"CARTOGRAPHY");
            let access=atlas.access.open;
            atlas.map_tools(ui);
            if access!=atlas.access.open{plan.enter(&mut streets,desk);}
            if atlas.access.open{return}
        }
        if desk==Desk::Site{
        section(ui,"SITE");
        if ui.add_enabled(state.receiver.is_none(),egui::Button::new("Import map…")).clicked(){
            state.map_open=true;
            let (lat,lon)=coords(&state.input).unwrap_or((52.373,4.895));
            state.tile=tile_for(lat,lon,15);request_tile(&mut state);
        }
        if ui.selectable_label(state.terrain_editor.open,"Terrain & grade").clicked(){
            plan.enter(&mut streets,desk);
            state.terrain_editor.open=!state.terrain_editor.open;
        }
        }
        if desk!=Desk::Site{plan.summary(ui,desk);}
        section(ui,"EDIT");
        let before=(plan.tool,streets.tool);
        let tools=ui.scope(|ui|{
        if ui.selectable_label(plan.tool==PlanTool::Select,"Select     V").clicked(){plan.set_tool(PlanTool::Select);streets.draft.clear();}
        if desk!=Desk::Architecture && ui.selectable_label(plan.tool==PlanTool::Vertex,"Edit vertices     M").clicked(){plan.set_tool(PlanTool::Vertex);streets.draft.clear();}
        if plan.kind_matches(desk)&&plan.has_selection()&&ui.button("Delete object").clicked(){plan.delete(&mut streets);}
        ui.separator();
        if desk==Desk::Streets{
            section(ui,"NETWORK");
            if ui.selectable_label(plan.tool==PlanTool::Junction,"Junctions").clicked(){
                plan.set_tool(PlanTool::Junction);streets.selected_junction=None;streets.draft.clear();
            }
            for (tool,name,tip) in [(Tool::Line,"Straight    R","Click start, then end"),(Tool::Curve,"Curve       C","Click start, through point, then end"),(Tool::Freehand,"Freehand    F","Press and drag to sketch")]{if ui.selectable_label(plan.tool==PlanTool::None&&streets.tool==tool,name).on_hover_text(tip).clicked(){plan.set_tool(PlanTool::None);streets.selected=None;streets.draft.clear();streets.set_tool(tool);}}
            ui.collapsing("More street tools",|ui|{
            if ui.button("At-grade ramp…").on_hover_text("Draw a one-way connector from start to end with a control point. Snap its ends to existing streets.").clicked(){
                plan.set_tool(PlanTool::None);streets.set_tool(Tool::Ramp);streets.draft.clear();streets.selected=None;
            }
            if ui.button("Fire access road").clicked(){plan.set_tool(PlanTool::None);streets.set_tool(Tool::Line);streets.default_profile=Profile{road_class:RoadClass::Access,lanes:1,lane_width:6.,sidewalk:0.,lamps:false,fire_access:true,..default()};streets.selected=None;streets.draft.clear();}
            });
            for (t,name) in [(PlanTool::Stop,"Transit stop"),(PlanTool::Parking,"Surface parking")]{if ui.selectable_label(plan.tool==t,name).clicked(){plan.set_tool(t);streets.draft.clear();}}
        egui::CollapsingHeader::new("Structures").default_open(false).show(ui,|ui|{for (t,name) in [(PlanTool::Bridge,"Bridge"),(PlanTool::Viaduct,"Viaduct"),(PlanTool::Tunnel,"Tunnel")]{if ui.selectable_label(plan.tool==t,name).clicked(){plan.set_tool(t);streets.draft.clear();}}});
        }
        if desk==Desk::Zones && ui.selectable_label(plan.tool==PlanTool::Zone,"Draw zone").clicked(){plan.set_tool(PlanTool::Zone);}
        if matches!(desk,Desk::Site|Desk::Zones|Desk::Map) && ui.selectable_label(plan.tool==PlanTool::Boundary,"Project boundary").clicked(){plan.set_tool(PlanTool::Boundary);}
        if desk==Desk::Architecture{
            if ui.button("Materials & finishes").clicked(){env.materials_open=true;}
            if ui.button("Lighting & shadows").clicked(){env.open=true;}
        }
        });
        if before!=(plan.tool,streets.tool)||tools.response.contains_pointer()&&ui.input(|i|i.pointer.any_click()){
            state.terrain_editor.open=false;atlas.access.open=false;plan.stats_open=false;
        }
        ui.separator();ui.small(match plan.tool{PlanTool::Select=>match desk{
            Desk::Architecture=>"Pick a building to edit its massing, facade and roof.",Desk::Zones=>"Pick a zone, including under a building.",Desk::Streets=>"Pick a street, stop, structure or parking lot.",_=>"Select any object or use the scene list."},PlanTool::Vertex=>"Select object, then drag a vertex.",PlanTool::Zone|PlanTool::Parking|PlanTool::Boundary=>"Click vertices; Enter to finish.",PlanTool::Stop=>"Click on a compatible corridor.",PlanTool::Junction=>"Click a junction marker to edit it.",PlanTool::Bridge|PlanTool::Viaduct|PlanTool::Tunnel=>"Click start and end.",PlanTool::None=>match streets.tool{Tool::Curve=>"Click start, through point, end.",Tool::Ramp=>"Click the source street, a point on the curve, then the destination street.",Tool::Freehand=>"Drag to sketch.",_=>"Click start and end."}});

        ui.add_space(10.);ui.collapsing("Navigation shortcuts",|ui|{ui.small("T · Top / perspective");ui.small("Esc · Select");ui.small("Right drag · Orbit / top pan");ui.small("Shift + right · Pan");ui.small("⌘ + right · Zoom");ui.small("WASD · Move");});
    });});
    if state.terrain_editor.open{atlas.access.open=false;}
    let desk=atlas.desk;
    let report=desk==Desk::Analytics;
    egui::SidePanel::right(if report{"reports"}else{"inspector"}).resizable(true).default_width(if report{430.}else{335.}).width_range(275.0..=540.0).show(ctx,|ui|{
        ui.add_space(8.);
        ui.heading(desk.title());
        ui.separator();
        if !report && !atlas.access.open && desk!=Desk::Site {
            ui.horizontal(|ui|{
                ui.selectable_value(&mut plan.stats_open,false,"Properties");
                ui.selectable_value(&mut plan.stats_open,true,"Statistics");
            });
        }
        egui::ScrollArea::vertical().id_salt(("inspector",desk as u8,plan.stats_open,plan.stats_tab)).show(ui,|ui|{
            if report||plan.stats_open{statistics(ui,&mut plan,&streets);return}

            if atlas.access.open{atlas.access.panel(ui,&mut plan);return}
            if matches!(desk,Desk::Site|Desk::Streets|Desk::Zones){
            ui.horizontal_wrapped(|ui|{
                if desk==Desk::Site{
                    ui.selectable_value(&mut state.terrain_editor.open,false,"Inspector");
                    ui.selectable_value(&mut state.terrain_editor.open,true,"Terrain");
                }
                ui.toggle_value(&mut streets.snap_enabled,"Snap");
            });
            ui.separator();
            if state.terrain_editor.open{terrain_ui(ui,&mut state,&mut streets,&mut orbit);return}
            ui.collapsing("Snapping",|ui|{ui.checkbox(&mut streets.snap_enabled,"Enable snapping");ui.add(egui::Slider::new(&mut streets.snap_radius,0.5..=12.).suffix(" m").text("Tolerance"));ui.checkbox(&mut streets.snap_ends,"Endpoints");ui.checkbox(&mut streets.snap_intersections,"Junctions");ui.checkbox(&mut streets.snap_midpoints,"Midpoints");ui.checkbox(&mut streets.snap_center,"Centerlines");ui.checkbox(&mut streets.snap_edges,"Road edges (land tools)");ui.checkbox(&mut streets.snap_grid,"Grid");if streets.snap_grid{ui.add(egui::Slider::new(&mut streets.grid_step,1.0..=25.).suffix(" m"));}});
            }
            if matches!(plan.tool,PlanTool::Select|PlanTool::Vertex) && !plan.kind_matches(desk){
                plan.browse(ui,desk,&streets);return
            }
            if plan.tool!=PlanTool::None{inspector_ui(ui,&mut plan,&mut streets,desk);return}
            let selected=if matches!(streets.tool,Tool::Select|Tool::Vertex){streets.selected}else{None};
            if streets.tool==Tool::Ramp {
                ui.heading("At-grade ramp");
                ui.label("The start and end connect to different motor streets.");
                if !plan.notice.is_empty() {ui.small(&plan.notice);}
                return;
            }
            ui.heading(if selected.is_some(){"Street inspector"}else{"New street"});
            let mut profile=if let Some(i)=selected{ui.label(&streets.streets[i].name);let len:f32=streets.streets[i].points.windows(2).map(|w|w[0].distance(w[1])).sum();ui.small(format!("{len:.1} m centerline"));streets.streets[i].profile.clone()}else{ui.small("Default profile for drawing tools");streets.default_profile.clone()};
            ui.add_space(8.);ui.label(egui::RichText::new(format!("{:.2} m",profile.total())).size(30.).strong());ui.small("Total right-of-way");diagram(ui,&profile);
            if street_profile_ui(ui,&mut profile){if let Some(i)=selected{if !streets.profile_drag{streets.checkpoint();}streets.profile_drag=ui.input(|i|i.pointer.any_down());streets.streets[i].profile=profile;streets.dirty=true;}else{streets.default_profile=profile;}}
            if !ui.input(|i|i.pointer.any_down()){streets.profile_drag=false;}
        });
    });
    if matches!(desk,Desk::Site|Desk::Architecture){egui::TopBottomPanel::bottom("timeline").show(ctx,|ui|{
        ui.horizontal_wrapped(|ui|{
            ui.strong("Sun");
            let min=(streets.hour*60.) as u32;
            ui.monospace(format!("{:02}:{:02}",min/60,min%60));
            ui.add(egui::Slider::new(&mut streets.hour,0.0..=23.99).show_value(false));
            for (h,label) in [(6.,"Dawn"),(12.,"Noon"),(18.,"Dusk"),(23.,"Night")]{
                if ui.selectable_label((streets.hour-h).abs()<0.1,label).clicked(){streets.hour=h;}
            }
            if !(6.0..18.0).contains(&streets.hour){
                ui.add(egui::Slider::new(&mut streets.night_gain,0.5..=3.0).text("Night light"));
            }
        });
    });}
    }
    if material_ui(ctx,&mut env,&library,&mut pack,&server,streets.quality){streets.dirty=true;plan.dirty=true;}project_ui(ctx,&mut project);let season=env.season;environment_ui(ctx,&mut env);if env.season!=season||streets.season!=env.season{streets.season=env.season;streets.dirty=true;plan.dirty=true;}
    if state.map_open{map_dialog(ctx,&mut state);}

    if !plan.hold_scale(&streets,atlas.locked){
        atlas.update(orbit.distance,ctx.screen_rect().height(),state.terrain_editor.open||plan.tool==PlanTool::Junction);
    }
    atlas.paint(ctx,&orbit,&plan,&streets,&state);
    if atlas.map() && !state.map_open {atlas.access.run(ctx,&orbit,&mut plan,&streets,&state);}
    appearance.show(ctx);
    streets.ui_blocked=state.map_open||ctx.is_pointer_over_area()||ctx.wants_pointer_input();
    streets.keyboard_blocked=state.map_open||ctx.wants_keyboard_input();
    streets.ui_dragging=ctx.is_using_pointer()&&ctx.input(|i|i.pointer.primary_down());
}
fn map_dialog(ctx:&egui::Context,state:&mut ImportState){
    let result=state.tile_rx.as_ref().and_then(|rx|match rx.lock().ok()?.try_recv(){Ok(r)=>Some(r),Err(mpsc::TryRecvError::Disconnected)=>Some(Err("Map worker stopped".into())),Err(mpsc::TryRecvError::Empty)=>None});
    if let Some(result)=result{state.tile_rx=None;match result.and_then(|b|image::load_from_memory(&b).map_err(|e|e.to_string())){Ok(img)=>{let rgba=img.to_rgba8();state.texture=Some(ctx.load_texture("osm",egui::ColorImage::from_rgba_unmultiplied([rgba.width() as usize,rgba.height() as usize],rgba.as_raw()),egui::TextureOptions::LINEAR));state.map_status="Map ready".into();},Err(e)=>state.map_status=format!("Map error: {e}")}}
    let mut open=true;egui::Window::new("Import OpenStreetMap").open(&mut open).collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER,egui::vec2(0.,0.)).show(ctx,|ui|{
        ui.small("Navigate the map or enter latitude, longitude.");
        ui.horizontal(|ui|{ui.text_edit_singleline(&mut state.input);if ui.button("Go to").clicked(){if let Some((lat,lon))=coords(&state.input){state.tile=tile_for(lat,lon,state.tile.2);request_tile(state);}else{state.map_status="Invalid coordinates".into();}}});
        let mut move_tile=(0,0,0);
        if let Some(tex)=&state.texture{
            let response=ui.add(egui::Image::new((tex.id(),egui::vec2(440.,440.))).sense(egui::Sense::drag()));
            if response.dragged(){state.drag+=ctx.input(|i|i.pointer.delta());}
            if response.drag_stopped(){move_tile.0=-(state.drag.x/220.).round() as i32;move_tile.1=-(state.drag.y/220.).round() as i32;state.drag=egui::Vec2::ZERO;}
            if response.hovered(){let scroll=ctx.input(|i|i.smooth_scroll_delta.y);if scroll.abs()>10.{move_tile.2=if scroll>0.{1}else{-1};}}
        }else{ui.allocate_ui(egui::vec2(440.,440.),|ui|{ui.label(&state.map_status);});}
        ui.horizontal(|ui|{for (label,dx,dy,dz) in [("West",-1,0,0),("East",1,0,0),("North",0,-1,0),("South",0,1,0),("−",0,0,-1),("+",0,0,1)]{if ui.button(label).clicked(){move_tile=(dx,dy,dz);}}});
        if move_tile!=(0,0,0){let (mut x,mut y,mut z)=state.tile;x+=move_tile.0;y+=move_tile.1;let new_z=(z+move_tile.2).clamp(12,18);if new_z!=z{let (lat,lon)=tile_center((x,y,z));(x,y,z)=tile_for(lat,lon,new_z);}let n=1_i32<<z;state.tile=(x.rem_euclid(n),y.clamp(0,n-1),z);let (lat,lon)=tile_center(state.tile);state.input=format!("{lat:.7}, {lon:.7}");request_tile(state);}
        ui.small(&state.map_status);ui.small("Import uses a fixed geographic area around the entered coordinates.");
        ui.horizontal(|ui|{if ui.button("Import area").clicked(){if coords(&state.input).is_some(){start_import(state);state.map_open=false;}else{state.map_status="Invalid coordinates".into();}}if ui.button("Cancel").clicked(){state.map_open=false;}ui.hyperlink_to("© OpenStreetMap contributors","https://www.openstreetmap.org/copyright");});
    });if !open{state.map_open=false;}
}
pub fn poll_import(mut c:Commands,mut state:ResMut<ImportState>,mut m:ResMut<Assets<Mesh>>,mut a:ResMut<Assets<StandardMaterial>>,old:Query<Entity,With<CityGeometry>>,mut orbit:ResMut<Orbit>,mut streets:ResMut<StreetEditor>,mut plan:ResMut<Planning>){
    let result=state.receiver.as_ref().and_then(|rx|match rx.lock().ok()?.try_recv(){Ok(r)=>Some(r),Err(mpsc::TryRecvError::Disconnected)=>Some(Err("Import worker stopped".into())),Err(mpsc::TryRecvError::Empty)=>None});
    if let Some(result)=result{
        state.receiver=None;
        match result{
            Err(e)=>state.status=format!("Import failed: {e}"),
            Ok((lat,lon,data))=>{
                let mut buildings=0;let mut roads=0;let mut imported=Vec::new();let mut footprints=Vec::new();let mut imported_buildings=Vec::new();
                
                
                
                for way in data.elements{
                    let (Some(tags),Some(points))=(way.tags,way.geometry) else{continue};
                    let mut poly:Vec<Vec2>=points.iter().map(|p|Vec2::new(((p.lon-lon)*111320.*lat.to_radians().cos()) as f32,((lat-p.lat)*111132.) as f32)).collect();
                    if tags.contains_key("building"){
                        if poly.first()!=poly.last(){continue}
                        poly.pop();poly.dedup();
                        let h=tags.get("height").and_then(|s|s.trim().trim_end_matches('m').trim().parse::<f32>().ok()).or_else(||tags.get("building:levels").and_then(|s|s.parse::<f32>().ok()).map(|n|n*3.2)).unwrap_or(9.);
                        if prism(&poly,h.clamp(2.,300.)).is_some(){imported_buildings.push((poly.clone(),h.clamp(2.,300.)));footprints.push(poly);buildings+=1;}
                    }else if let Some(kind)=tags.get("highway").or_else(||tags.get("railway")){
                        let w=match kind.as_str(){"primary"=>12.,"secondary"=>9.,"footway"|"path"|"cycleway"=>2.,_=>6.};
                        if poly.len()<2{continue} let road_class = RoadClass::from_highway(tags.get("highway").map(String::as_str));
                        let direction = Direction::from_osm(tags.get("oneway").map(String::as_str), tags.get("junction").is_some_and(|tag| tag == "roundabout") || kind == "motorway");
                        let speed_limit_kph = tags.get("maxspeed").and_then(|value| parse_speed_limit(value));
                        let lanes=tags.get("lanes").and_then(|s|s.parse::<u32>().ok()).unwrap_or(if w>8.{4}else if w>3.{2}else{1}).clamp(1,8); imported.push(Street{id:new_id(),points:poly,profile:if tags.contains_key("railway"){Profile{rail:if matches!(kind.as_str(),"tram"|"light_rail"){1}else{2},lanes:0,sidewalk:0.,lamps:false,..default()}}else{Profile{road_class,direction,speed_limit_kph,lanes,lane_width:w/lanes as f32,sidewalk:if w>3.{1.5}else{0.},lamps:w>3.,..default()}},name:tags.get("name").cloned().unwrap_or_else(||kind.clone()),layer:tags.get("layer").and_then(|s|s.parse().ok()).unwrap_or(if tags.get("bridge").is_some_and(|s|s!="no"){1}else if tags.get("tunnel").is_some_and(|s|s!="no"){-1}else{0})});
                        roads+=1;
                    }
                }
                if buildings+roads>0{
                    for entity in &old{c.entity(entity).despawn();} streets.replace(imported);plan.clear();plan.existing_footprints=footprints;plan.imported_buildings=imported_buildings;
                    state.origin=Some([lat,lon]);orbit.target=Vec3::ZERO;orbit.distance=650.;
                    state.status=format!("Imported {buildings} buildings / {roads} roads");
                }else{state.status="No supported OSM geometry; previous scene retained".into();}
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
