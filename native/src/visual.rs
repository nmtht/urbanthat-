use super::*;
use bevy::{image::{ImageLoaderSettings,ImageSampler,ImageSamplerDescriptor,ImageAddressMode},math::Affine2,pbr::prelude::EnvironmentMapLight};
use bevy_egui::egui;
pub const MATERIALS:[(&str,&str);12]=[
    ("Asphalt","asphalt_02"),("Concrete paving","concrete_pavement_02"),("Grass","leafy_grass"),("Red brick","red_bricks_04"),
    ("Stone blocks","sandstone_blocks_04"),("Plaster","plastered_wall_05"),("Concrete","dirty_concrete"),("Brick paving","brick_pavement"),
    ("Brown brick","brown_brick_02"),("White brick","white_bricks"),("Cobblestone","cobblestone_floor_001"),("Painted concrete","painted_concrete_02")
];
pub const ROLES:[&str;8]=["Road asphalt","Sidewalk paving","Landscape","Masonry facade","Brick facade","Modern facade","Industrial facade","Roof"];
#[derive(Clone,serde::Serialize,serde::Deserialize,PartialEq)]
pub struct SurfaceSettings{pub preset:usize,pub tint:[f32;3],pub roughness:f32,pub tile_m:f32,pub metal:f32}
#[derive(Clone,serde::Serialize,serde::Deserialize,PartialEq)]
#[serde(default)]
pub struct VisualSettings{pub style:Style,pub accent:[u8;3],pub planting:u8,pub furniture:bool,pub traffic_signs:bool,pub enabled:bool,pub surfaces:[SurfaceSettings;8],pub hdri:bool,pub hdri_intensity:f32,pub tree_models:bool}
impl Default for VisualSettings{fn default()->Self{Self{style:Style::Architectural,accent:[228,96,145],planting:0,furniture:true,traffic_signs:true,enabled:false,surfaces:std::array::from_fn(|i|SurfaceSettings{preset:[0,1,2,4,3,5,6,6][i],tint:[1.;3],roughness:1.,tile_m:4.,metal:1.}),hdri:false,hdri_intensity:350.,tree_models:false}}}
pub fn asset_exists(path:&str)->bool{asset_root().join(path).is_file()}
#[derive(Resource,Default)]
pub struct VisualLibrary{maps:std::collections::HashMap<(usize,bool),MaterialMaps>,pub trees:Option<Handle<Scene>>,pub fir:Option<Handle<Scene>>,pub diffuse:Option<Handle<Image>>,pub specular:Option<Handle<Image>>,loaded:Option<(u8,bool,bool,bool,[usize;8])>,pub generation:u64,tree_cost:u64,fir_cost:u64}
#[derive(Clone)]
struct MaterialMaps{color:Handle<Image>,normal:Option<Handle<Image>>,arm:Option<Handle<Image>>}
impl VisualLibrary{
    pub fn invalidate(&mut self){self.loaded=None;}
    pub fn load(&mut self,server:&AssetServer,settings:&VisualSettings,quality:u8)->bool{
        let presets=std::array::from_fn(|i|settings.surfaces[i].preset);let key=(quality,settings.enabled,settings.hdri,settings.tree_models,presets);if self.loaded==Some(key){return false}self.loaded=Some(key);self.generation=self.generation.wrapping_add(1);self.maps.clear();self.trees=None;self.fir=None;self.diffuse=None;self.specular=None;
        for (i,(_,slug)) in MATERIALS.iter().enumerate(){if quality<2||!settings.enabled||!presets.contains(&i){continue}let high=quality==2&&(["jpg","png"].into_iter().any(|e|asset_exists(&format!("materials/{slug}/2k/diff.{e}"))));{
            let folder=format!("materials/{slug}/{}",if high{"2k"}else{"1k"});
            let image_path=|kind:&str|["jpg","png"].into_iter().map(|ext|format!("{folder}/{kind}.{ext}")).find(|path|asset_exists(path));let starter=["asphalt","paving","grass","brick","concrete","plaster","concrete","paving","brick","plaster","paving","concrete"][i];let bundled=|kind:&str|["jpg","png"].into_iter().map(|ext|format!("starter/{starter}/{kind}.{ext}")).find(|path|asset_exists(path));let external=image_path("diff");let is_external=external.is_some();let Some(color)=external.or_else(||bundled("diff"))else{continue};
            let load=|path:String,srgb:bool|server.load_with_settings(path,move|s:&mut ImageLoaderSettings|{s.is_srgb=srgb;s.sampler=ImageSampler::Descriptor(ImageSamplerDescriptor{address_mode_u:ImageAddressMode::Repeat,address_mode_v:ImageAddressMode::Repeat,..ImageSamplerDescriptor::linear()});});
            let normal=if is_external{image_path("nor_gl")}else{bundled("nor_gl")};let arm=if is_external{image_path("arm")}else{bundled("arm")};
            self.maps.insert((i,high),MaterialMaps{color:load(color,true),normal:normal.map(|path|load(path,false)),arm:arm.map(|path|load(path,false))});
        }}
        if quality>0&&settings.tree_models{let bundled="starter/tree/render_v1/model.gltf";let cost=std::fs::read_to_string(asset_root().join("starter/tree/render_v1/triangles.txt")).ok().and_then(|s|s.trim().parse::<u64>().ok()).unwrap_or(20_000);self.trees=if asset_exists(bundled){Some(server.load(format!("{bundled}#Scene0")))}else{tree_path("tree").map(|p|server.load(format!("{p}#Scene0")))};self.fir=tree_path("fir").filter(|_|model_cost("fir")<=100_000).map(|p|server.load(format!("{p}#Scene0")));self.tree_cost=if asset_exists(bundled){cost}else{model_cost("tree")};self.fir_cost=model_cost("fir");}
        if quality>0&&settings.hdri&&asset_exists("environment/pisa_diffuse_rgb9e5_zstd.ktx2")&&asset_exists("environment/pisa_specular_rgb9e5_zstd.ktx2"){self.diffuse=Some(server.load("environment/pisa_diffuse_rgb9e5_zstd.ktx2"));self.specular=Some(server.load("environment/pisa_specular_rgb9e5_zstd.ktx2"));}
        true
    }
    pub fn material(&self,settings:&VisualSettings,role:usize,quality:u8,rgb:[f32;3],rough:f32)->StandardMaterial{
        let p=&settings.surfaces[role.min(7)];let maps=if settings.enabled&&quality==2{self.maps.get(&(p.preset,quality==2)).or_else(||self.maps.get(&(p.preset,false)))}else{None};
        let rgb=if !settings.enabled{match role{
            0=>[0.46,0.50,0.57],1=>[0.84,0.83,0.78],2=>[0.62,0.80,0.63],
            6=>[0.61,0.64,0.67],7=>[0.98,0.97,0.92],_=>rgb
        }}else{rgb};
        let rgb=settings.drawing().surface(role,rgb);
        let Some(m)=maps else{return StandardMaterial{base_color:Color::srgb(rgb[0]*p.tint[0],rgb[1]*p.tint[1],rgb[2]*p.tint[2]),perceptual_roughness:(rough*p.roughness).clamp(0.09,1.),..default()}};
        StandardMaterial{base_color:Color::srgb(p.tint[0],p.tint[1],p.tint[2]),base_color_texture:Some(m.color.clone()),normal_map_texture:m.normal.clone(),metallic_roughness_texture:m.arm.clone(),occlusion_texture:if quality==2{m.arm.clone()}else{None},metallic:if m.arm.is_some(){p.metal}else{0.},perceptual_roughness:if m.arm.is_some(){p.roughness.clamp(0.09,1.)}else{(rough*p.roughness).clamp(0.09,1.)},uv_transform:Affine2::from_scale(Vec2::splat(4./p.tile_m.max(0.25))),..default()}
    }
}
pub fn load_visual_assets(mut library:ResMut<VisualLibrary>,server:Res<AssetServer>,env:Res<Environment>,mut streets:ResMut<StreetEditor>,mut plan:ResMut<Planning>){if library.load(&server,&env.visual,streets.quality){streets.dirty=true;plan.dirty=true;}}
pub fn material_ui(ctx:&egui::Context,env:&mut Environment,library:&VisualLibrary,pack:&mut AssetPack,server:&AssetServer,quality:u8)->bool{
    if !env.materials_open{return false}let before=env.visual.clone();let mut open=env.materials_open;
    egui::Window::new("Material library").open(&mut open).default_width(430.).show(ctx,|ui|{
        ui.heading("Drawing style");
        ui.horizontal(|ui|{
            if ui.selectable_label(!env.visual.enabled,"Architectural").clicked(){
                env.visual.enabled=false;env.visual.hdri=false;env.visual.tree_models=false;
            }
            ui.selectable_value(&mut env.visual.enabled,true,"Photo materials");
        });
        if !env.visual.enabled{
            env.visual.presentation_ui(ui);
            ui.checkbox(&mut env.visual.traffic_signs,"Traffic signs");
            for i in [0,1,2,6,7]{ui.horizontal(|ui|{
                ui.color_edit_button_rgb(&mut env.visual.surfaces[i].tint);
                ui.label(ROLES[i]);
            });}
            if ui.button("Reset palette").clicked(){env.visual=VisualSettings::default();}
            return;
        }
        ui.checkbox(&mut env.visual.tree_models,"Use textured tree models");
        ui.checkbox(&mut env.visual.traffic_signs,"Automatic traffic signs");
        ui.checkbox(&mut env.visual.hdri,"HDR environment lighting");ui.add(egui::Slider::new(&mut env.visual.hdri_intensity,0.0..=1200.).text("Environment intensity"));
        ui.separator();ui.strong("Visual asset manager");
        let installed=MATERIALS.iter().filter(|(_,slug)|complete_set(slug,"1k")).count();
        let high=MATERIALS.iter().filter(|(_,slug)|complete_set(slug,"2k")).count();
        let ready=library.maps.values().filter(|m|server.is_loaded_with_dependencies(m.color.id())&&m.normal.as_ref().is_none_or(|h|server.is_loaded_with_dependencies(h.id()))&&m.arm.as_ref().is_none_or(|h|server.is_loaded_with_dependencies(h.id()))).count();
        ui.label(format!("Optional downloaded color sets: {installed}/12 (1K), {high}/12 (2K)"));
        ui.small("Missing maps use solid colours.");ui.label(format!("Active material sets ready in Bevy: {ready}/{}",library.maps.len()));
        ui.label(format!("Tree models: {} · HDRI: {}",[&library.trees,&library.fir].into_iter().filter(|h|h.as_ref().is_some_and(|h|server.is_loaded_with_dependencies(h.id()))).count(),library.diffuse.as_ref().is_some_and(|h|server.is_loaded_with_dependencies(h.id()))&&library.specular.as_ref().is_some_and(|h|server.is_loaded_with_dependencies(h.id()))));
        ui.small(format!("Asset folder: {}",asset_root().display()));
        if quality==0{ui.colored_label(ui.visuals().error_fg_color,"Low quality displays building and tree masses. Switch to High for scanned materials.");}
        if pack.running{ui.add(egui::ProgressBar::new(pack.done as f32/pack.total.max(1) as f32).show_percentage());}
        ui.label(&pack.message);
        ui.horizontal_wrapped(|ui|{if ui.add_enabled(!pack.running,egui::Button::new("Download optional 1K pack")).clicked(){pack.request=Some(false);}if ui.add_enabled(!pack.running,egui::Button::new("Install 2K pack")).clicked(){pack.request=Some(true);}});
        if !pack.errors.is_empty(){ui.collapsing(format!("Download errors ({})",pack.errors.len()),|ui|{egui::ScrollArea::vertical().max_height(130.).show(ui,|ui|{for e in &pack.errors{ui.colored_label(ui.visuals().error_fg_color,e);}});});}
        ui.separator();
        egui::ScrollArea::vertical().max_height(510.).show(ui,|ui|{for (i,role) in ROLES.iter().enumerate(){ui.collapsing(*role,|ui|{
            let p=&mut env.visual.surfaces[i];p.preset=p.preset.min(MATERIALS.len()-1);egui::ComboBox::from_id_salt(("material",i)).selected_text(MATERIALS[p.preset].0).show_ui(ui,|ui|{for (j,(name,_)) in MATERIALS.iter().enumerate(){let slug=MATERIALS[j].1;let label=if complete_set(slug,"1k"){format!("{name} · downloaded")}else{format!("{name} · starter")};ui.selectable_value(&mut p.preset,j,label);}});
            let slug=MATERIALS[p.preset].1;if let Some(path)=map_path(slug,"1k","diff").or_else(||{let starter=["asphalt","paving","grass","brick","concrete","plaster","concrete","paving","brick","plaster","paving","concrete"][p.preset];Some(format!("starter/{starter}/diff.jpg"))}){let cache_id=egui::Id::new(("material_preview",p.preset));let texture=ctx.data_mut(|d|d.get_temp::<egui::TextureHandle>(cache_id));let texture=texture.or_else(||{let image=image::open(asset_root().join(path)).ok()?.thumbnail(128,128).to_rgba8();let t=ctx.load_texture(format!("material-preview-{}",p.preset),egui::ColorImage::from_rgba_unmultiplied([image.width() as usize,image.height() as usize],image.as_raw()),egui::TextureOptions::LINEAR);ctx.data_mut(|d|d.insert_temp(cache_id,t.clone()));Some(t)});if let Some(t)=texture{ui.image((t.id(),egui::vec2(96.,96.)));}}
            ui.color_edit_button_rgb(&mut p.tint);ui.add(egui::Slider::new(&mut p.tile_m,0.25..=20.).suffix(" m").text("Texture repeat"));ui.add(egui::Slider::new(&mut p.roughness,0.09..=1.).text("Roughness multiplier"));ui.add(egui::Slider::new(&mut p.metal,0.0..=1.).text("Metallic multiplier"));
        });}});
        if ui.button("Reset material defaults").clicked(){env.visual=VisualSettings::default();}
        ui.hyperlink_to("Photo-scanned assets • Powered by Poly Haven","https://polyhaven.com/");
    });env.materials_open=open;before!=env.visual
}
pub fn hdri_lighting(mut c:Commands,env:Res<Environment>,library:Res<VisualLibrary>,streets:Res<StreetEditor>,camera:Query<(Entity,Option<&EnvironmentMapLight>),With<Camera3d>>){
    for (entity,existing) in &camera{
        let active=env.visual.hdri&&streets.quality>0&&library.diffuse.is_some()&&library.specular.is_some();
        if active{
            let sun=solar_position(streets.shown_hour,env.season).1.max(0.);
            let intensity=env.visual.hdri_intensity*(0.035+0.965*sun.sqrt())*if env.weather==0{1.}else{0.65};
            if existing.is_none_or(|old|(old.intensity-intensity).abs()>1.||old.diffuse_map!=*library.diffuse.as_ref().unwrap()||old.specular_map!=*library.specular.as_ref().unwrap()){c.entity(entity).insert(EnvironmentMapLight{diffuse_map:library.diffuse.as_ref().unwrap().clone(),specular_map:library.specular.as_ref().unwrap().clone(),intensity,..default()});}
        }else if existing.is_some(){c.entity(entity).remove::<EnvironmentMapLight>();}
    }
}
#[derive(Component)]pub struct BuildingVisual;
#[derive(Component)]pub struct TreeSite(pub Vec2);
pub fn apply_layers(atlas:Res<Atlas>,plan:Res<Planning>,orbit:Res<Orbit>,streets:Res<StreetEditor>,cam:Query<&Transform,With<Camera3d>>,mut meshes:Query<(&mut Visibility,Option<&DetailLod>,Option<&StreetMesh>,Option<&PlanMesh>,Option<&BuildingVisual>,Option<&GroundSurface>,Option<&TreeSite>,Has<Massing>,Has<FacadeSurface>,Has<StreetDetail>,Has<TransportPart>),Or<(With<StreetMesh>,With<PlanMesh>,With<GroundSurface>)>>){
    let Ok(cam)=cam.get_single()else{return};let position=orbit.lod_eye(cam);
    for (mut v,lod,street,planning,building,ground,tree,mass,facade,markings,transport) in &mut meshes{let bit=if building.is_some(){4}else if street.is_some()||transport{1}else if ground.is_some(){8}else if planning.is_some(){2}else{0};
        let scale_visible=match atlas.scale{
            Scale::Street=>!mass,
            Scale::District=>!facade&&!markings&&lod.is_none()&&tree.is_none(),
            Scale::Plan=>false
        };
        let allowed=scale_visible&&plan.layer_mask&bit!=0&&((lod.is_none()&&!markings)||plan.layer_mask&16!=0);
        let visible=allowed&&tree.is_none_or(|t|plan.can_place_tree(t.0))&&lod.is_none_or(|l|l.visible_at(position,streets.quality,*v));
        let next=if visible{Visibility::Inherited}else{Visibility::Hidden};if *v!=next{*v=next;}
    }
}
fn model_cost(name:&str)->u64{
    if asset_root().join(format!("trees/{name}.glb")).is_file(){return 12_000}
    std::fs::read_to_string(asset_root().join(format!("trees/{name}/triangles.txt"))).ok().and_then(|s|s.trim().parse().ok()).unwrap_or(250_000)
}
#[derive(Component)]
pub struct TreeAnchor{center:Vec3,scale:f32,rotation:f32,model:Handle<Scene>,cost:u64,proxies:[Entity;2],detail:Option<Entity>}
pub fn spawn_tree(c:&mut Commands,library:&VisualLibrary,settings:&VisualSettings,quality:u8,street:bool,pos:Vec3,scale:f32,trunk:Handle<Mesh>,crown:Handle<Mesh>,bark:Handle<StandardMaterial>,leaves:Handle<StandardMaterial>,trunk_transform:Transform,crown_transform:Transform){
    let hash=(pos.x*17.17+pos.z*9.39).sin();
    let crown_transform=crown_transform.with_rotation(Quat::from_rotation_y(hash*std::f32::consts::PI));
    let deciduous=library.trees.clone().map(|h|(h,library.tree_cost));let conifer=library.fir.clone().map(|h|(h,library.fir_cost));
    let model=if quality>0&&settings.tree_models{if hash>0.65{conifer.or(deciduous)}else{deciduous.or(conifer)}}else{None};
    let mut parent=c.spawn((Transform::default(),Visibility::Inherited,TreeSite(Vec2::new(pos.x,pos.z))));if street{parent.insert(StreetMesh);}else{parent.insert(PlanMesh);}let root=parent.id();
    if quality==0 {
        let proxy=c.spawn((Mesh3d(crown),MeshMaterial3d(leaves),crown_transform)).id();
        c.entity(root).add_children(&[proxy]);
        return;
    }
    let a=c.spawn((Mesh3d(trunk),MeshMaterial3d(bark),trunk_transform)).id();
    let b=c.spawn((Mesh3d(crown),MeshMaterial3d(leaves),crown_transform)).id();
    c.entity(root).add_children(&[a,b]);
    if let Some((model,cost))=model{c.entity(root).insert(TreeAnchor{center:pos,scale,rotation:hash*std::f32::consts::PI,model,cost:cost.max(1),proxies:[a,b],detail:None});}
}
pub fn update_tree_models(atlas:Res<Atlas>,mut c:Commands,server:Res<AssetServer>,orbit:Res<Orbit>,streets:Res<StreetEditor>,env:Res<Environment>,cam:Query<&Transform,With<Camera3d>>,mut trees:Query<(Entity,&Visibility,&mut TreeAnchor)>,scene_children:Query<&Children,With<SceneRoot>>,mut proxies:Query<&mut Visibility,(Without<TreeAnchor>,Without<StreetMesh>,Without<PlanMesh>)>){
    let Ok(cam)=cam.get_single()else{return};
    // Hidden tree roots retain their bounded set of loaded children during
    // map visits. Re-evaluate the distance budget on return to 3D.
    if atlas.map() {return}
    let position=orbit.lod_eye(cam);
    let range=if streets.quality==2{220.}else{145.};let budget=if streets.quality==2{1_500_000}else{350_000};let max_instances=if streets.quality==2{48}else{12};
    let mut candidates=vec![];
    if env.visual.tree_models&&streets.quality>0{for (id,visible,t) in &trees{let dist=position.distance(t.center);if *visible!=Visibility::Hidden&&dist<range&&server.is_loaded_with_dependencies(t.model.id()){candidates.push((id,dist,t.cost));}}}
    candidates.sort_by(|a,b|a.1.total_cmp(&b.1));let mut used=0;let mut selected=std::collections::HashSet::new();
    for (id,_,cost) in candidates{if selected.len()>=max_instances{break}if used+cost>budget&&!selected.is_empty(){continue}used+=cost;selected.insert(id);}
    for (root,_,mut t) in &mut trees{
        if selected.contains(&root){
            if t.detail.is_none(){let model=c.spawn((SceneRoot(t.model.clone()),Transform::from_translation(t.center).with_rotation(Quat::from_rotation_y(t.rotation)).with_scale(Vec3::splat(t.scale)))).id();c.entity(root).add_child(model);t.detail=Some(model);}
        }else if let Some(model)=t.detail.take(){c.entity(model).despawn_recursive();}
        let ready=t.detail.is_some_and(|e|scene_children.get(e).is_ok_and(|children|!children.is_empty()));
        for e in t.proxies{if let Ok(mut v)=proxies.get_mut(e){let next=if ready{Visibility::Hidden}else{Visibility::Inherited};if *v!=next{*v=next;}}}
    }
}
pub fn update_ground_material(env:Res<Environment>,library:Res<VisualLibrary>,streets:Res<StreetEditor>,ground:Query<(&MeshMaterial3d<StandardMaterial>,Option<&ContextSource>),With<GroundSurface>>,mut materials:ResMut<Assets<StandardMaterial>>,mut last:Local<Option<(VisualSettings,u8,u8,u64)>>){
    let key=(env.visual.clone(),env.season,streets.quality,library.generation);if last.as_ref()==Some(&key){return}
    let rgb=match env.season{0=>[0.43,0.54,0.32],2=>[0.51,0.43,0.28],3=>[0.79,0.82,0.83],_=>[0.37,0.45,0.30]};
    for (handle,source) in &ground{if let Some(mat)=materials.get_mut(source.map_or(&handle.0,|s|&s.0)){*mat=if !env.visual.enabled{StandardMaterial{base_color:Color::srgb(0.94,0.93,0.89),perceptual_roughness:1.,reflectance:0.08,..default()}}else if env.season==3{StandardMaterial{base_color:Color::srgb(rgb[0],rgb[1],rgb[2]),perceptual_roughness:0.98,..default()}}else{library.material(&env.visual,2,streets.quality,rgb,0.98)};}}
    *last=Some(key);
}

#[derive(Component)]
pub struct ContextSource(pub Handle<StandardMaterial>);

fn muted(desk:Desk,road:bool,zone:bool,building:bool)->bool{
    match desk{
        Desk::Streets=>!road,
        Desk::Zones=>!zone,
        Desk::Architecture=>!building,
        _=>false,
    }
}

// Use separate material handles, never recolour an asset shared by active and background meshes.
pub fn context_materials(
    mut commands:Commands,atlas:Res<Atlas>,mut materials:ResMut<Assets<StandardMaterial>>,
    mut palette:Local<Vec<Handle<StandardMaterial>>>,
    mut meshes:Query<(Entity,&mut MeshMaterial3d<StandardMaterial>,Option<&ContextSource>,
        Has<StreetMesh>,Has<TransportPart>,Has<ZonePart>,Has<BuildingVisual>,Has<GroundSurface>)>
){
    if palette.is_empty(){
        for value in [0.83,0.72,0.91,0.78] {
            palette.push(materials.add(StandardMaterial{base_color:Color::srgb(value,value,value),
                perceptual_roughness:0.94,reflectance:0.08,cull_mode:None,double_sided:true,..default()}));
        }
    }
    let desk=atlas.edit_context();
    for (id,mut mat,original,street,part,zone,building,ground) in &mut meshes{
        let road=street||part;
        let overridden=palette.contains(&mat.0);
        if muted(desk,road,zone,building){
            let next=&palette[if ground{2}else if road{1}else if building{0}else{3}];
            if !overridden{commands.entity(id).insert(ContextSource(mat.0.clone()));}
            if mat.0!=*next{mat.0=next.clone();}
        }else if let Some(source)=original{
            if overridden{mat.0=source.0.clone();}
            commands.entity(id).remove::<ContextSource>();
        }
    }
}

#[test]
fn edit_context_is_exclusive_and_reversible(){
    for (i,d) in [Desk::Streets,Desk::Zones,Desk::Architecture].into_iter().enumerate(){
        for j in 0..3{assert_eq!(muted(d,j==0,j==1,j==2),i!=j);}
        assert!(muted(d,false,false,false));
        let mut a=Atlas::default();a.previous=d;a.desk=Desk::Map;
        assert_eq!(a.edit_context(),d);
    }
    assert!(!muted(Desk::Site,false,false,false));
}
