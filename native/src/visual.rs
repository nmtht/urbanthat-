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
pub struct VisualSettings{pub enabled:bool,pub surfaces:[SurfaceSettings;8],pub hdri:bool,pub hdri_intensity:f32,pub tree_models:bool}
impl Default for VisualSettings{fn default()->Self{Self{enabled:true,surfaces:std::array::from_fn(|i|SurfaceSettings{preset:[0,1,2,4,3,5,6,6][i],tint:[1.;3],roughness:1.,tile_m:4.,metal:1.}),hdri:true,hdri_intensity:350.,tree_models:true}}}
pub fn asset_exists(path:&str)->bool{std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets").join(path).is_file()}
#[derive(Resource,Default)]
pub struct VisualLibrary{maps:std::collections::HashMap<(usize,bool),MaterialMaps>,pub trees:Option<Handle<Scene>>,pub fir:Option<Handle<Scene>>,pub diffuse:Option<Handle<Image>>,pub specular:Option<Handle<Image>>,loaded:Option<(u8,bool,bool,bool,[usize;8])>}
#[derive(Clone)]
struct MaterialMaps{color:Handle<Image>,normal:Option<Handle<Image>>,arm:Option<Handle<Image>>}
impl VisualLibrary{
    pub fn load(&mut self,server:&AssetServer,settings:&VisualSettings,quality:u8){
        let presets=std::array::from_fn(|i|settings.surfaces[i].preset);let key=(quality,settings.enabled,settings.hdri,settings.tree_models,presets);if self.loaded==Some(key){return}self.loaded=Some(key);self.maps.clear();self.trees=None;self.fir=None;self.diffuse=None;self.specular=None;
        for (i,(_,slug)) in MATERIALS.iter().enumerate(){if quality==0||!settings.enabled||!presets.contains(&i){continue}let high=quality==2&&(["jpg","png"].into_iter().any(|e|asset_exists(&format!("materials/{slug}/2k/diff.{e}"))));{
            let folder=format!("materials/{slug}/{}",if high{"2k"}else{"1k"});
            let image_path=|kind:&str|["jpg","png"].into_iter().map(|ext|format!("{folder}/{kind}.{ext}")).find(|path|asset_exists(path));let Some(color)=image_path("diff")else{continue};
            let load=|path:String,srgb:bool|server.load_with_settings(path,move|s:&mut ImageLoaderSettings|{s.is_srgb=srgb;s.sampler=ImageSampler::Descriptor(ImageSamplerDescriptor{address_mode_u:ImageAddressMode::Repeat,address_mode_v:ImageAddressMode::Repeat,..ImageSamplerDescriptor::linear()});});
            let normal=image_path("nor_gl");let arm=image_path("arm");
            self.maps.insert((i,high),MaterialMaps{color:load(color,true),normal:normal.map(|path|load(path,false)),arm:arm.map(|path|load(path,false))});
        }}
        if quality==2&&settings.tree_models&&asset_exists("trees/tree.glb"){self.trees=Some(server.load("trees/tree.glb#Scene0"));}else if quality==2&&settings.tree_models&&asset_exists("trees/tree.gltf"){self.trees=Some(server.load("trees/tree.gltf#Scene0"));}
        if quality==2&&settings.tree_models&&asset_exists("trees/fir.glb"){self.fir=Some(server.load("trees/fir.glb#Scene0"));}
        if quality>0&&settings.hdri&&asset_exists("environment/pisa_diffuse_rgb9e5_zstd.ktx2")&&asset_exists("environment/pisa_specular_rgb9e5_zstd.ktx2"){self.diffuse=Some(server.load("environment/pisa_diffuse_rgb9e5_zstd.ktx2"));self.specular=Some(server.load("environment/pisa_specular_rgb9e5_zstd.ktx2"));}
    }
    pub fn material(&self,settings:&VisualSettings,role:usize,quality:u8,rgb:[f32;3],rough:f32)->StandardMaterial{
        let p=&settings.surfaces[role.min(7)];let maps=if settings.enabled&&quality>0{self.maps.get(&(p.preset,quality==2)).or_else(||self.maps.get(&(p.preset,false)))}else{None};
        let Some(m)=maps else{return StandardMaterial{base_color:Color::srgb(rgb[0]*p.tint[0],rgb[1]*p.tint[1],rgb[2]*p.tint[2]),perceptual_roughness:(rough*p.roughness).clamp(0.09,1.),..default()}};
        StandardMaterial{base_color:Color::srgb(p.tint[0],p.tint[1],p.tint[2]),base_color_texture:Some(m.color.clone()),normal_map_texture:if quality==2{m.normal.clone()}else{None},metallic_roughness_texture:m.arm.clone(),occlusion_texture:if quality==2{m.arm.clone()}else{None},metallic:if m.arm.is_some(){p.metal}else{0.},perceptual_roughness:p.roughness.clamp(0.09,1.),uv_transform:Affine2::from_scale(Vec2::splat(4./p.tile_m.max(0.25))),..default()}
    }
}
pub fn load_visual_assets(mut library:ResMut<VisualLibrary>,server:Res<AssetServer>,env:Res<Environment>,streets:Res<StreetEditor>){library.load(&server,&env.visual,streets.quality);}
pub fn material_ui(ctx:&egui::Context,env:&mut Environment,library:&VisualLibrary)->bool{
    if !env.materials_open{return false}let before=env.visual.clone();let mut open=env.materials_open;
    egui::Window::new("Material library").open(&mut open).default_width(430.).show(ctx,|ui|{
        ui.checkbox(&mut env.visual.enabled,"Use installed photo-scanned PBR materials");
        ui.checkbox(&mut env.visual.tree_models,"Use installed tree model in High");
        ui.checkbox(&mut env.visual.hdri,"HDR environment lighting");ui.add(egui::Slider::new(&mut env.visual.hdri_intensity,0.0..=1200.).text("Environment intensity"));
        ui.small(format!("Loaded texture sets (active presets): {} · HDRI: {} · tree: {}",library.maps.len(),library.diffuse.is_some(),library.trees.is_some()));
        if library.maps.is_empty(){ui.small("Run python3 native/tools/install_visual_assets.py, then restart Urban That.");}
        egui::ScrollArea::vertical().max_height(510.).show(ui,|ui|{for (i,role) in ROLES.iter().enumerate(){ui.collapsing(*role,|ui|{
            let p=&mut env.visual.surfaces[i];p.preset=p.preset.min(MATERIALS.len()-1);egui::ComboBox::from_id_salt(("material",i)).selected_text(MATERIALS[p.preset].0).show_ui(ui,|ui|{for (j,(name,_)) in MATERIALS.iter().enumerate(){ui.selectable_value(&mut p.preset,j,*name);}});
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
            if existing.is_none_or(|old|(old.intensity-intensity).abs()>1.){c.entity(entity).insert(EnvironmentMapLight{diffuse_map:library.diffuse.as_ref().unwrap().clone(),specular_map:library.specular.as_ref().unwrap().clone(),intensity,..default()});}
        }else if existing.is_some(){c.entity(entity).remove::<EnvironmentMapLight>();}
    }
}
#[derive(Component)]pub struct BuildingVisual;
pub fn apply_layers(server:Res<AssetServer>,plan:Res<Planning>,orbit:Res<Orbit>,streets:Res<StreetEditor>,cam:Query<&Transform,With<Camera3d>>,mut meshes:Query<(&mut Visibility,Option<&DetailLod>,Option<&StreetMesh>,Option<&PlanMesh>,Option<&BuildingVisual>,Option<&GroundSurface>,Option<&TreeDistance>),Or<(With<StreetMesh>,With<PlanMesh>,With<GroundSurface>)>>){
    let Ok(cam)=cam.get_single()else{return};let position=if orbit.top{orbit.target+Vec3::Y*orbit.distance}else{cam.translation};
    for (mut v,lod,street,planning,building,ground,tree) in &mut meshes{let bit=if building.is_some(){4}else if street.is_some(){1}else if ground.is_some(){8}else if planning.is_some(){2}else{0};
        let allowed=plan.layer_mask&bit!=0&&(lod.is_none()||plan.layer_mask&16!=0);
        let visible=allowed&&lod.is_none_or(|l|l.visible_at(position,streets.quality,*v))&&tree.is_none_or(|t|{let ready=server.is_loaded_with_dependencies(t.model.id());let close=ready&&position.distance(t.center)<t.range;close==t.near});
        let next=if visible{Visibility::Inherited}else{Visibility::Hidden};if *v!=next{*v=next;}
    }
}

#[derive(Component)]
pub struct TreeDistance{center:Vec3,range:f32,model:Handle<Scene>,near:bool}
pub fn spawn_tree(c:&mut Commands,library:&VisualLibrary,settings:&VisualSettings,quality:u8,street:bool,pos:Vec3,scale:f32,trunk:Handle<Mesh>,crown:Handle<Mesh>,bark:Handle<StandardMaterial>,leaves:Handle<StandardMaterial>,trunk_transform:Transform,crown_transform:Transform){
    let hash=(pos.x*17.17+pos.z*9.39).sin();let model=if quality==2&&settings.tree_models{if hash>0.65{library.fir.clone().or_else(||library.trees.clone())}else{library.trees.clone().or_else(||library.fir.clone())}}else{None};
    for (mesh,mat,transform) in [(trunk,bark,trunk_transform),(crown,leaves,crown_transform)]{
        let mut e=c.spawn((Mesh3d(mesh),MeshMaterial3d(mat),transform));
        if street{e.insert(StreetMesh);}else{e.insert(PlanMesh);}
        if let Some(model)=&model{e.insert(TreeDistance{center:pos,range:105.,model:model.clone(),near:false});}
    }
    if let Some(model)=model{let mut e=c.spawn((SceneRoot(model.clone()),Transform::from_translation(pos).with_rotation(Quat::from_rotation_y(hash*std::f32::consts::PI)).with_scale(Vec3::splat(scale)),Visibility::Hidden,TreeDistance{center:pos,range:105.,model,near:true}));if street{e.insert(StreetMesh);}else{e.insert(PlanMesh);}}
}
