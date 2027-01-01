mod updates;
mod object_source;
pub use object_source::ObjectSource;
mod ai;
mod basemap;
mod knowledge;
mod performance;
use bevy::{prelude::*, render::{mesh::Indices, render_asset::RenderAssetUsages, render_resource::PrimitiveTopology}, input::mouse::{MouseMotion, MouseWheel, MouseScrollUnit}};
use serde::Deserialize;
use bevy_egui::{EguiPlugin, EguiSet};
mod presentation;
mod landscape;
use presentation::Style;
mod rendering;
mod appearance;
use appearance::Appearance;
mod design;
mod territory;
mod osm;
mod editor;
use editor::*;
mod junction;
use junction::*;
mod cross_section;
use cross_section::*;
mod streets;
mod street_spatial;
use streets::*;
mod planning;
mod shared_project;
mod parking;
use planning::*;
mod environment;
use environment::*;
mod network;
mod simulation;
mod phases;
mod wiki;
mod wiki_sync;
use network::*;
#[cfg(feature="photo-starter")]
mod starter_assets;
mod asset_pack;
use asset_pack::*;
mod visual;
use visual::*;
mod project;
mod file_dialog;
mod views;
mod publishing;
use project::*;
mod detail;
mod facade;
mod terrain;
mod projection;
mod boundary_preview;
use terrain::*;
use detail::*;

#[derive(Resource, Clone, serde::Serialize, serde::Deserialize)]
struct Orbit { yaw:f32, pitch:f32, distance:f32, target:Vec3, top:bool }
impl Orbit {
    // Orthographic clipping clearance must not affect level of detail.
    fn lod_eye(&self, camera:&Transform)->Vec3 {
        self.target + *camera.back() * self.distance
    }
}
#[derive(Deserialize)]
struct Osm { elements:Vec<Way> }
#[derive(Deserialize)]
struct Way { #[serde(default)] id:Option<u64>, #[serde(rename="type",default)] kind:String, geometry:Option<Vec<Coord>>, tags:Option<std::collections::HashMap<String,String>> }
#[derive(Deserialize)]
struct Coord { lat:f64, lon:f64 }

fn window_brand(
    windows: NonSend<bevy::winit::WinitWindows>,
    primary: Query<Entity, With<bevy::window::PrimaryWindow>>,
    mut done: Local<bool>,
) {
    if *done { return; }
    let Ok(entity) = primary.get_single() else { return };
    let Some(window) = windows.get_window(entity) else { return };
    let pixels = image::load_from_memory(include_bytes!("../packaging/s256.png"))
        .expect("embedded ut! icon").into_rgba8();
    let (w,h) = pixels.dimensions();
    let icon = winit::window::Icon::from_rgba(pixels.into_raw(),w,h).expect("RGBA icon");
    window.set_window_icon(Some(icon));
    *done = true;
}

mod live;
fn main() {
    // A side-effect-free identity probe for CI, diagnostics and manual bootstrap.
    if std::env::args_os().nth(1).is_some_and(|s|s=="--build-info"){
        println!("{}",updates::build_info());return;
    }
    if std::env::args_os().nth(1).is_some_and(|s|s=="--traffic-private-frames"){
        let result=std::env::args_os().nth(2).zip(std::env::args_os().nth(3)).ok_or("Specify private .urbanthat and new output directory".to_owned()).and_then(|(path,out)|project::capture_traffic_frames(std::path::Path::new(&path),std::path::Path::new(&out)));
        match result{Ok(info)=>println!("{info}"),Err(e)=>{eprintln!("{e}");std::process::exit(1);}}return;
    }
    if std::env::args_os().nth(1).is_some_and(|s|s=="--phases-self-test"){match project::check_phases_fixture(){Ok(info)=>println!("{info}"),Err(e)=>{eprintln!("{e}");std::process::exit(1);}}return;}
    if std::env::args_os().nth(1).is_some_and(|s|s=="--phases-pilot"){let result=std::env::args_os().nth(2).ok_or("Specify .urbanthat".to_owned()).and_then(|p|project::check_phases_project(std::path::Path::new(&p)));match result{Ok(info)=>println!("{info}"),Err(e)=>{eprintln!("{e}");std::process::exit(1);}}return;}
    if std::env::args_os().nth(1).is_some_and(|s|s=="--planning-private-frames"){let result=std::env::args_os().nth(2).zip(std::env::args_os().nth(3)).ok_or("Specify private .urbanthat and new output directory".to_owned()).and_then(|(path,out)|project::capture_planning_frames(std::path::Path::new(&path),std::path::Path::new(&out)));match result{Ok(info)=>println!("{info}"),Err(e)=>{eprintln!("{e}");std::process::exit(1);}}return;}
    if std::env::args_os().nth(1).is_some_and(|s|s=="--benchmark-project"){
        let args=std::env::args().skip(2).collect::<Vec<_>>();let path=args.first().filter(|x|!x.starts_with("--")).map(std::path::Path::new);let n=args.iter().position(|a|a=="--frames").and_then(|i|args.get(i+1)).and_then(|x|x.parse::<usize>().ok()).unwrap_or(30);let focus=args.iter().position(|a|a=="--focus").and_then(|i|args.get(i+1).zip(args.get(i+2))).and_then(|(x,y)|Some(Vec2::new(x.parse().ok()?,y.parse().ok()?))).filter(|p|p.is_finite());let draw_only=args.iter().any(|a|a=="--draw-only");let distance=args.iter().position(|a|a=="--boundary-distance").and_then(|i|args.get(i+1)).and_then(|x|x.parse::<f32>().ok()).filter(|x|x.is_finite()&&(4.0..=600000.0).contains(x)).unwrap_or(5000.);match project::benchmark_project(path,n,focus,draw_only,distance){Ok(report)=>println!("{report}"),Err(e)=>{eprintln!("{e}");std::process::exit(1)}}return;
    }
    if std::env::args_os().nth(1).is_some_and(|s|s=="--check-wiki-sync-project"){let path=std::env::args_os().nth(2);match project::check_wiki_sync_project(path.as_ref().map(|p|std::path::Path::new(p))){Ok(v)=>println!("{v}"),Err(e)=>{eprintln!("{e}");std::process::exit(1)}}return;}
    if std::env::args_os().nth(1).is_some_and(|s|s=="--check-wiki-project"){let path=std::env::args_os().nth(2);match project::check_wiki_project(path.as_ref().map(|p|std::path::Path::new(p))){Ok(v)=>println!("{v}"),Err(e)=>{eprintln!("{e}");std::process::exit(1)}}return;}
    if std::env::args_os().nth(1).is_some_and(|s|s=="--check-simulation-inputs"){let path=std::env::args_os().nth(2);match project::check_simulation_input_persistence(path.as_ref().map(|p|std::path::Path::new(p))){Ok(v)=>println!("{v}"),Err(e)=>{eprintln!("{e}");std::process::exit(1)}}return;}
    if std::env::args_os().nth(1).is_some_and(|s|s=="--calibration-self-test"){match simulation::calibration_fixture_check(){Ok(info)=>println!("{info}"),Err(e)=>{eprintln!("{e}");std::process::exit(1);}}return;}
    if std::env::args_os().nth(1).is_some_and(|s|s=="--calibration-pilot"){let result=std::env::args_os().nth(2).ok_or("Specify .urbanthat".to_owned()).and_then(|p|project::check_calibration_project(std::path::Path::new(&p),std::env::args().any(|a|a=="--traffic")));match result{Ok(info)=>println!("{info}"),Err(e)=>{eprintln!("{e}");std::process::exit(1);}}return;}
    if std::env::args_os().nth(1).is_some_and(|s|s=="--calibration-private-frame"){let result=std::env::args_os().nth(2).zip(std::env::args_os().nth(3)).ok_or("Specify project and new PNG".to_owned()).and_then(|(p,out)|project::capture_calibration_frame(std::path::Path::new(&p),std::path::Path::new(&out)));match result{Ok(info)=>println!("{info}"),Err(e)=>{eprintln!("{e}");std::process::exit(1);}}return;}
    if std::env::args_os().nth(1).is_some_and(|s|s=="--mcp-simulation"){
        let args=std::env::args_os().skip(2).collect::<Vec<_>>();
        if args.len()!=1{eprintln!("Supply one explicit .urbanthat project or --public-fixture");std::process::exit(1);}
        let path=if args[0]=="--public-fixture"{None}else{Some(std::path::Path::new(&args[0]))};
        if let Err(e)=simulation::serve_simulation_mcp(path){eprintln!("{e}");std::process::exit(1);}return;
    }
    if std::env::args_os().nth(1).is_some_and(|s|s=="--governance-self-test"){match simulation::governance_fixture_check(){Ok(info)=>println!("{info}"),Err(e)=>{eprintln!("{e}");std::process::exit(1);}}return;}
    if std::env::args_os().nth(1).is_some_and(|s|s=="--governance-pilot"){let result=std::env::args_os().nth(2).ok_or("Specify .urbanthat".to_owned()).and_then(|p|project::check_governance_project(std::path::Path::new(&p),!std::env::args().any(|a|a=="--no-traffic")));match result{Ok(info)=>println!("{info}"),Err(e)=>{eprintln!("{e}");std::process::exit(1);}}return;}
    if std::env::args_os().nth(1).is_some_and(|s|s=="--governance-private-frame"){let result=std::env::args_os().nth(2).zip(std::env::args_os().nth(3)).ok_or("Specify private .urbanthat and new PNG".to_owned()).and_then(|(p,out)|project::capture_governance_frame(std::path::Path::new(&p),std::path::Path::new(&out)));match result{Ok(info)=>println!("{info}"),Err(e)=>{eprintln!("{e}");std::process::exit(1);}}return;}
    if std::env::args_os().nth(1).is_some_and(|s|s=="--economy-self-test"){match simulation::economy_fixture_check(){Ok(info)=>println!("{info}"),Err(e)=>{eprintln!("{e}");std::process::exit(1);}}return;}
    if std::env::args_os().nth(1).is_some_and(|s|s=="--economy-pilot"){let result=std::env::args_os().nth(2).ok_or("Specify .urbanthat".to_owned()).and_then(|p|project::check_economy_project(std::path::Path::new(&p)));match result{Ok(info)=>println!("{info}"),Err(e)=>{eprintln!("{e}");std::process::exit(1);}}return;}
    if std::env::args_os().nth(1).is_some_and(|s|s=="--traffic-self-test"){match simulation::traffic_fixture_check(){Ok(info)=>println!("{info}"),Err(e)=>{eprintln!("{e}");std::process::exit(1);}}return;}
    if std::env::args_os().nth(1).is_some_and(|s|s=="--traffic-pilot"){let result=std::env::args_os().nth(2).ok_or("Укажите файл .urbanthat".to_owned()).and_then(|p|project::check_traffic_project(std::path::Path::new(&p)));match result{Ok(info)=>println!("{info}"),Err(e)=>{eprintln!("{e}");std::process::exit(1);}}return;}
    if std::env::args_os().nth(1).is_some_and(|s|s=="--residents-self-test"){match simulation::residents_fixture_check(){Ok(info)=>println!("{info}"),Err(e)=>{eprintln!("{e}");std::process::exit(1);}}return;}
    if std::env::args_os().nth(1).is_some_and(|s|s=="--residents-pilot"){
        let result=std::env::args_os().nth(2).ok_or("Укажите файл .urbanthat".to_owned()).and_then(|p|project::check_residents_project(std::path::Path::new(&p)));match result{Ok(info)=>println!("{info}"),Err(e)=>{eprintln!("{e}");std::process::exit(1);}}return;
    }
    if std::env::args_os().nth(1).is_some_and(|s|s=="--check-visual-city"){
        match project::check_visual_city(){Ok(info)=>println!("{info}"),Err(e)=>{eprintln!("{e}");std::process::exit(1);}}return;
    }
    if std::env::args_os().nth(1).is_some_and(|s|s=="--visual-city-fixture"){
        let r=std::env::args_os().nth(2).ok_or("Specify a new project file".to_owned()).and_then(|p|project::visual_city_fixture(std::path::Path::new(&p)));
        if let Err(e)=r{eprintln!("{e}");std::process::exit(1);}return;
    }
    if std::env::args_os().nth(1).is_some_and(|s|s=="--simulation-self-test"){match simulation::fixture_check(){Ok(info)=>println!("{info}"),Err(e)=>{eprintln!("{e}");std::process::exit(1);}}return;}
    if std::env::args_os().nth(1).is_some_and(|s|s=="--simulation-pilot"){
        let result=std::env::args_os().nth(2).ok_or("Укажите файл .urbanthat".to_owned()).and_then(|p|project::check_simulation_project(std::path::Path::new(&p),std::env::args_os().skip(3).any(|s|s=="--candidate-largest")));match result{Ok(info)=>println!("{info}"),Err(e)=>{eprintln!("{e}");std::process::exit(1);}}return;
    }
    if std::env::args_os().nth(1).is_some_and(|s|s=="--check-native-project"){
        let result=std::env::args_os().nth(2).ok_or("Укажите файл .urbanthat".to_owned()).and_then(|p|project::check_native_project(std::path::Path::new(&p)));
        match result{Ok(info)=>println!("{info}"),Err(e)=>{eprintln!("{e}");std::process::exit(1);}}return;
    }
    if std::env::args_os().nth(1).is_some_and(|s|s=="--mcp-live"){
        if let Err(e)=live::serve(){eprintln!("{e}");std::process::exit(1);}
        return;
    }
    if std::env::args_os().nth(1).is_some_and(|s|s=="--mcp"){
        if let Err(e)=knowledge::serve(std::env::args_os().skip(2)){eprintln!("{e}");std::process::exit(1);}
        return;
    }
    #[cfg(feature="photo-starter")]
    if let Err(e)=starter_assets::install_starter(){eprintln!("Не удалось подготовить ресурсы — {e}");}
    let args:Vec<_>=std::env::args().collect();if args.iter().any(|a|a=="--install-assets"){std::process::exit(if pack_cli(args.iter().any(|a|a=="--high")){0}else{1});}
    if let Err(e)=std::fs::create_dir_all(asset_root()){eprintln!("Каталог ресурсов — {e}");}
    let preview=args.iter().any(|a|a=="--mobility-demo"||a=="--architecture-demo"||a=="--visual-test"||a=="--visual-smoke");
    let output=args.iter().position(|a|a=="--visual-smoke").and_then(|i|args.get(i+1)).cloned();
    let mut app=App::new();
    if let Some(i)=args.iter().position(|a|a=="--visual-city-ui-smoke"){
        let Some(path)=args.get(i+1)else{eprintln!("Specify screenshot path");std::process::exit(1)};
        app.insert_resource(VisualCityCapture{path:path.clone(),submitted:None}).add_systems(Update,visual_city_capture.after(update_tree_models));
    }
    if let Some(i)=args.iter().position(|a|a=="--performance-ui-smoke"||a=="--performance-ui-project"){
        let private=args[i]=="--performance-ui-project";let source=if private{args.get(i+1).map(std::path::PathBuf::from)}else{None};let out=args.get(i+if private{2}else{1}).map(std::path::PathBuf::from);let run=out.ok_or("Specify new UI benchmark JSON output".into()).and_then(|out|performance::UiRun::new(out,source));match run{Ok(run)=>{app.insert_resource(run).add_systems(Update,performance::ui_benchmark.after(update_tree_models));},Err(e)=>{eprintln!("{e}");std::process::exit(1);}}
    }
    let capture_path=args.iter().position(|a|a=="--traffic-private-ui-smoke"||a=="--wiki-sync-ui-smoke").and_then(|i|args.get(i+2)).or_else(||args.iter().position(|a|a=="--simulation-ui-smoke"||a=="--simulation-data-ui-smoke"||a=="--simulation-input-edit-ui-smoke"||a=="--residents-ui-smoke"||a=="--traffic-ui-smoke"||a=="--economy-ui-smoke"||a=="--governance-ui-smoke"||a=="--calibration-ui-smoke"||a=="--phases-ui-smoke"||a=="--wiki-ui-smoke"||a=="--wiki-edit-ui-smoke").and_then(|i|args.get(i+1))).cloned();
    if let Some(path)=capture_path{
        if simulation::traffic_private() && !matches!(std::fs::symlink_metadata(&path),Err(e) if e.kind()==std::io::ErrorKind::NotFound){
            eprintln!("Private capture output must be a new file, never an existing path or symlink");std::process::exit(1);
        }
        app.insert_resource(simulation::SmokeCapture::new(path)).add_systems(Update,simulation::screenshot_smoke.after(update_tree_models));
    }
    if args.iter().any(|a|a=="--engine-smoke") && args.iter().any(|a|a=="--benchmark=10000"){
        app.insert_resource(performance::Run(std::time::Instant::now()))
            .add_systems(Update,performance::smoke.after(update_tree_models));
    }
    app.add_plugins(DefaultPlugins.set(AssetPlugin{file_path:asset_root().to_string_lossy().into_owned(),..default()}).set(WindowPlugin {
        close_when_requested:false,
        primary_window:Some(Window { title:"urban that!".into(), resolution:(1440_f32,900_f32).into(), ..default() }), ..default()
    })).add_plugins((EguiPlugin,rendering::DrawingPlugin))
    .add_systems(Update, window_brand)
    .init_resource::<rendering::Studio>()
    .insert_resource(Appearance::load())
    .add_systems(PreUpdate, initialize_workspace_style.after(EguiSet::InitContexts).before(EguiSet::BeginPass))
    .insert_resource(ClearColor(Color::srgb(0.65,0.75,0.83)))
    .insert_resource(Orbit{yaw:0.65,pitch:0.85,distance:370.,target:Vec3::ZERO,top:false})
    .init_resource::<Atlas>().init_resource::<ImportState>().init_resource::<StreetEditor>().init_resource::<Planning>().init_resource::<Environment>().init_resource::<ProjectSession>().init_resource::<VisualLibrary>().init_resource::<AssetPack>().insert_resource(VisualAcceptance{preview,output,submitted:None}).add_systems(Startup,(load_visual_assets,setup).chain()).add_systems(Update,(poll_import,workspace_ui,poll_asset_pack,load_visual_assets,(terrain_section_input,planning_input,street_input).chain(),territory::site_reference,sync_transport,rebuild_streets,rebuild_planning,planning::amenity::sync,project_tick,(update_terrain_surface,projection::project_city,solar,preview_street,preview_planning,preview_grade).chain(),(camera,boundary_preview::preview,rendering::finish_view,basemap::scene::sync,update_environment).chain(),hdri_lighting,update_ground_material,apply_layers,update_lod,update_tree_models).chain()).add_systems(PostUpdate,views::map_frame.after(bevy_egui::update_egui_textures_system)).add_systems(Update,visual_acceptance.after(update_tree_models));app.run();
}

#[derive(Resource)]
struct VisualAcceptance{preview:bool,output:Option<String>,submitted:Option<f32>}
fn visual_acceptance(env:Res<Environment>,mut c:Commands,time:Res<Time>,mut state:ResMut<VisualAcceptance>,meshes:Res<Assets<Mesh>>,materials:Res<Assets<StandardMaterial>>,surfaces:Query<(&Mesh3d,&MeshMaterial3d<StandardMaterial>,&ViewVisibility,Option<&GroundSurface>,Option<&StreetMesh>,Option<&FacadeSurface>,Has<BuildingVisual>)>,scenes:Query<&TreeSite>,mut exit:EventWriter<AppExit>){
    let Some(path)=state.output.clone()else{return};let now=time.elapsed_secs();
    if let Some(sent)=state.submitted{if std::fs::metadata(&path).is_ok_and(|m|m.len()>10_000){println!("Visual acceptance screenshot: {path}");exit.send(AppExit::Success);}else if now-sent>30.{eprintln!("Screenshot capture timed out");exit.send(AppExit::error());}return}
    let mut counts=[0usize;3];
    for (mesh,mat,visibility,ground,road,building,volume) in &surfaces{
        if !visibility.get(){continue}let Some(mat)=materials.get(&mat.0)else{continue};if !meshes.contains(&mesh.0){continue}
        if building.is_some() && mat.base_color_texture.is_none(){continue}
        if ground.is_some(){counts[0]+=1;}if road.is_some(){counts[1]+=1;}if building.is_some() || (volume && env.visual.drawing()!=Style::Architectural){counts[2]+=1;}
    }
    let trees=scenes.iter().count();
    if now>3.&&rendering::drawing_ready()&&counts.iter().all(|&n|n>0)&&trees>0{
        println!("Visual acceptance: visible ground={}, road={}, buildings={}, tree sites={trees}",counts[0],counts[1],counts[2]);
        let _=std::fs::remove_file(&path);
        c.spawn(bevy::render::view::screenshot::Screenshot::primary_window()).observe(bevy::render::view::screenshot::save_to_disk(path));state.submitted=Some(now);
    }else if now>60.{eprintln!("Visual acceptance failed: surfaces {counts:?}; trees {trees}");exit.send(AppExit::error());}
}
#[derive(Resource)] struct VisualCityCapture{path:String,submitted:Option<f32>}
fn visual_city_capture(mut c:Commands,time:Res<Time>,mut state:ResMut<VisualCityCapture>,assets:Query<&Visibility,With<planning::amenity::AmenityVisual>>,building:Query<&ViewVisibility,With<BuildingVisual>>,mut exit:EventWriter<AppExit>){
    let now=time.elapsed_secs();
    if let Some(start)=state.submitted {
        if std::fs::metadata(&state.path).is_ok_and(|m|m.len()>10_000){exit.send(AppExit::Success);}else if now-start>40.{eprintln!("Visual city capture timeout");exit.send(AppExit::error());}return
    }
    if now>3.&&rendering::drawing_ready()&&assets.iter().filter(|v|**v!=Visibility::Hidden).count()>=10&&building.iter().any(|v|v.get()){
        if std::path::Path::new(&state.path).exists(){eprintln!("Screenshot path already exists");exit.send(AppExit::error());return}
        println!("VISUAL_CITY_READY: {} authored asset roots",assets.iter().count());
        c.spawn(bevy::render::view::screenshot::Screenshot::primary_window()).observe(bevy::render::view::screenshot::save_to_disk(state.path.clone()));state.submitted=Some(now);
    }else if now>90.{eprintln!("Visual city render did not reach readiness");exit.send(AppExit::error());}
}
fn cube(c:&mut Commands,m:&mut Assets<Mesh>,a:Handle<StandardMaterial>,p:Vec3,s:Vec3) {
    c.spawn((CityGeometry,Mesh3d(m.add(Cuboid::new(s.x,s.y,s.z))),MeshMaterial3d(a),Transform::from_translation(p)));
}
fn material(a:&mut Assets<StandardMaterial>,rgb:[f32;3],rough:f32)->Handle<StandardMaterial>{
    a.add(StandardMaterial{base_color:Color::srgb(rgb[0],rgb[1],rgb[2]),perceptual_roughness:rough,..default()})
}
fn prism(poly:&[Vec2],height:f32)->Option<Mesh>{
    if poly.len()<3 || height<=0. {return None}
    let flat:Vec<f64>=poly.iter().flat_map(|p|[p.x as f64,p.y as f64]).collect();
    let tris=earcutr::earcut(&flat,&[],2).ok()?;
    let mut pos=Vec::new(); let mut norm=Vec::new(); let mut idx=Vec::new();
    let mut triangle=|a:Vec3,b:Vec3,c:Vec3| {
        let n=(b-a).cross(c-a).normalize_or_zero();
        let k=pos.len() as u32;
        pos.extend([a.to_array(),b.to_array(),c.to_array()]);
        norm.extend([n.to_array();3]); idx.extend([k,k+1,k+2]);
    };
    let point=|i:usize,y:f32|Vec3::new(poly[i].x,y,poly[i].y);
    for t in tris.chunks_exact(3){
        let (a,b,c)=(point(t[0],height),point(t[1],height),point(t[2],height));
        if (b-a).cross(c-a).y>0. {triangle(a,b,c)}else{triangle(a,c,b)}
    }
    let area:f32=(0..poly.len()).map(|i|poly[i].perp_dot(poly[(i+1)%poly.len()])).sum();
    for i in 0..poly.len(){
        let j=(i+1)%poly.len();let (a,b,c,d)=(point(i,0.),point(j,0.),point(j,height),point(i,height));
        if area>0. {triangle(a,c,b);triangle(a,d,c)}else{triangle(a,b,c);triangle(a,c,d)}
    }
    Some(Mesh::new(PrimitiveTopology::TriangleList,RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION,pos)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL,norm)
        .with_inserted_indices(Indices::U32(idx)))
}
fn road(c:&mut Commands,m:&mut Assets<Mesh>,mat:Handle<StandardMaterial>,a:Vec2,b:Vec2,width:f32,y:f32){
    let d=b-a;if d.length()<0.01{return}
    let mid=(a+b)*0.5;
    c.spawn((CityGeometry,Mesh3d(m.add(Cuboid::new(width,0.04,d.length()))),MeshMaterial3d(mat),
        Transform::from_xyz(mid.x,y,mid.y).with_rotation(Quat::from_rotation_y(d.x.atan2(d.y)))));
}
fn osm(lat:f64,lon:f64)->Result<Osm,String>{
    let delta=0.002;
    let bbox=format!("{},{},{},{}",lat-delta,lon-delta,lat+delta,lon+delta);
    let query=format!("[out:json][timeout:25];(way[\"building\"]({bbox});way[\"highway\"]({bbox});way[\"railway\"~\"^(rail|light_rail|tram|subway)$\"]({bbox}););out geom;");
    let agent=ureq::AgentBuilder::new().timeout(std::time::Duration::from_secs(40)).build();
    let mut error=String::new();
    for url in ["https://overpass-api.de/api/interpreter","https://overpass.kumi.systems/api/interpreter"]{
        match agent.post(url).set("User-Agent","UrbanThatNative/0.1 (https://github.com/nmtht/urbanthat-)").send_form(&[("data",&query)]){
            Ok(response)=>match response.into_string().map_err(|e|e.to_string()).and_then(|s|serde_json::from_str(&s).map_err(|e|e.to_string())){
                Ok(data)=>return Ok(data),Err(e)=>error=e
            },Err(e)=>error=e.to_string()
        }
    }
    Err(error)
}
fn ground_mesh()->Mesh{
    let mut mesh=Mesh::new(PrimitiveTopology::TriangleList,RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION,vec![[-1000.,0.2,-1000.],[-1000.,0.2,1000.],[1000.,0.2,1000.],[1000.,0.2,-1000.]])
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL,vec![[0.,1.,0.];4])
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0,vec![[-250.,-250.],[-250.,250.],[250.,250.],[250.,-250.]])
        .with_inserted_indices(Indices::U32(vec![0,1,2,0,2,3]));
    let _=mesh.generate_tangents();mesh
}
fn setup(mut atlas:ResMut<Atlas>,mut env:ResMut<Environment>,mut c:Commands,mut m:ResMut<Assets<Mesh>>,mut a:ResMut<Assets<StandardMaterial>>,mut streets:ResMut<StreetEditor>,mut plan:ResMut<Planning>,mut orbit:ResMut<Orbit>,mut studio:ResMut<rendering::Studio>,mut project:ResMut<ProjectSession>,acceptance:Res<VisualAcceptance>,mut import:ResMut<ImportState>){
    env.visual.style=Style::from_arg();
    studio.parallel=std::env::args().any(|a|a=="--axon");
    let grass=material(&mut a,[0.37,0.45,0.30],0.98);
    
    
    
    
    
    
    c.spawn((GroundSurface,Mesh3d(m.add(ground_mesh())),MeshMaterial3d(grass),Transform::from_xyz(0.,-0.25,0.)));
    c.insert_resource(AmbientLight{color:Color::srgb(0.78,0.85,1.),brightness:350.,..default()});
    c.spawn((DirectionalLight{illuminance:18000.,shadows_enabled:true,..default()},Transform::from_xyz(-100.,180.,80.).looking_at(Vec3::ZERO,Vec3::Y)));
    c.spawn((Camera3d::default(),
        Projection::Perspective(PerspectiveProjection{far:80000.,..default()}),
        bevy::render::view::ColorGrading::default(),
        Msaa::Off,
        bevy::core_pipeline::fxaa::Fxaa::default(),
        bevy::core_pipeline::prepass::DepthPrepass,
        bevy::core_pipeline::prepass::NormalPrepass,
        bevy::pbr::ShadowFilteringMethod::Gaussian,
        (rendering::DrawingSettings::default(),rendering::MapPass::default()),bevy::core_pipeline::tonemapping::Tonemapping::AgX,Camera{hdr:true,..default()},DistanceFog{color:Color::srgb(0.7,0.76,0.8),falloff:FogFalloff::Linear{start:10000.,end:20000.},..default()},Transform::from_xyz(200.,250.,200.).looking_at(Vec3::ZERO,Vec3::Y)));
    streets.replace(Vec::new());
    if std::env::args().any(|a|a=="--visual-city-ui-smoke"||a=="--visual-city-demo"){
        if let Err(e)=planning::amenity::seed_city(&mut plan,&mut streets){eprintln!("{e}");std::process::exit(1);}
        atlas.desk=Desk::Site;atlas.scale=Scale::Street;atlas.locked=Some(Scale::Street);
        orbit.target=Vec3::new(1.,3.,5.);orbit.distance=135.;orbit.pitch=0.82;orbit.yaw=0.70;orbit.top=false;
        streets.quality=2;streets.hour=15.;streets.shown_hour=15.;project.autosave=false;return;
    }
    if let Some(n)=std::env::args().find_map(|s|s.strip_prefix("--benchmark=")?.parse::<usize>().ok()).filter(|n|[1000,10000,50000].contains(n)){
        if std::env::args().any(|s|s=="--engine-smoke"){streets.quality=2;}
        orbit.distance=seed_benchmark(&mut plan,n)*1.4;
        orbit.target=Vec3::ZERO;
        atlas.scale=Scale::Plan;atlas.locked=Some(Scale::Plan);
        project.autosave=false;
        return;
    }
    let capture_args:Vec<_>=std::env::args_os().collect();
    if let Some(path)=capture_args.iter().position(|a|a=="--traffic-private-ui-smoke"||a=="--traffic-private-play").and_then(|i|capture_args.get(i+1)){
        if let Err(e)=project::load_traffic_capture(std::path::Path::new(path),&mut streets,&mut plan,&mut env,&mut import){eprintln!("Private traffic capture: {e}");std::process::exit(1);}
        atlas.scale=Scale::Plan;atlas.locked=Some(Scale::Plan);atlas.desk=Desk::Simulation;
        let(lo,hi)=plan.boundary.iter().fold((Vec2::splat(f32::INFINITY),Vec2::splat(f32::NEG_INFINITY)),|(lo,hi),p|(lo.min(*p),hi.max(*p)));
        let center=(lo+hi)*0.5;orbit.target=Vec3::new(center.x,0.,center.y);orbit.distance=((hi-lo).max_element()*1.7).clamp(100.,600000.);orbit.top=true;
        project.autosave=false;return;
    }
    if let Some(i)=capture_args.iter().position(|a|a=="--performance-ui-smoke"||a=="--performance-ui-project"){
        let result=if capture_args[i]=="--performance-ui-project"{capture_args.get(i+1).ok_or("Specify project".into()).and_then(|p|project::load_traffic_capture(std::path::Path::new(p),&mut streets,&mut plan,&mut env,&mut import))}else{project::seed_wiki_fixture(&mut plan,&mut streets)};
        if let Err(e)=result{eprintln!("{e}");std::process::exit(1)}atlas.scale=Scale::Plan;atlas.locked=Some(Scale::Plan);atlas.desk=Desk::Territory;plan.district_ui.open=true;let(lo,hi)=plan.boundary.iter().fold((Vec2::splat(f32::INFINITY),Vec2::splat(f32::NEG_INFINITY)),|(lo,hi),p|(lo.min(*p),hi.max(*p)));if lo.is_finite()&&hi.is_finite(){let c=(lo+hi)*0.5;orbit.target=Vec3::new(c.x,0.,c.y);orbit.distance=((hi-lo).max_element()*1.7).clamp(120.,600000.);}orbit.top=true;project.autosave=false;return;
    }
    if let Some(i)=capture_args.iter().position(|a|a=="--wiki-sync-ui-smoke"){
        if let Err(e)=project::seed_wiki_fixture(&mut plan,&mut streets){eprintln!("{e}");std::process::exit(1);}
        let Some(folder)=capture_args.get(i+1) else{eprintln!("Specify local Wiki fixture folder");std::process::exit(1);};
        let Some(folder)=folder.to_str()else{eprintln!("Wiki fixture path must be UTF-8");std::process::exit(1);};plan.wiki_ui.sync_ui.qa_open_local(folder.to_owned());atlas.scale=Scale::Plan;atlas.locked=Some(Scale::Plan);atlas.desk=Desk::Territory;plan.district_ui.open=true;orbit.target=Vec3::new(400.,0.,200.);orbit.distance=1800.;orbit.top=true;project.autosave=false;return;
    }
    if std::env::args().any(|a|a=="--wiki-ui-smoke"||a=="--wiki-edit-ui-smoke"){
        if let Err(e)=project::seed_wiki_fixture(&mut plan,&mut streets){eprintln!("{e}");std::process::exit(1);}let b=plan.wiki.clone().unwrap();plan.wiki_ui.smoke(&b);atlas.scale=Scale::Plan;atlas.locked=Some(Scale::Plan);atlas.desk=Desk::Territory;plan.district_ui.open=true;orbit.target=Vec3::new(400.,0.,200.);orbit.distance=1800.;orbit.top=true;project.autosave=false;return;
    }
    if std::env::args().any(|a|a=="--phases-ui-smoke"){
        simulation::seed_smoke(&mut plan,&mut streets);
        plan.districts.push(planning::districts::Feature::new(planning::districts::Kind::Forest,vec![Vec2::new(500.,100.),Vec2::new(750.,100.),Vec2::new(750.,450.),Vec2::new(500.,450.)],"QA лес".into()));
        if let Err(e)=plan.phase_demo(&streets){eprintln!("{e}");std::process::exit(1);}
        atlas.scale=Scale::Plan;atlas.locked=Some(Scale::Plan);atlas.desk=Desk::Map;project.autosave=false;return;
    }
    if std::env::args().any(|a|a=="--simulation-ui-smoke"||a=="--simulation-data-ui-smoke"||a=="--simulation-input-edit-ui-smoke"||a=="--residents-ui-smoke"||a=="--traffic-ui-smoke"||a=="--economy-ui-smoke"||a=="--governance-ui-smoke"||a=="--calibration-ui-smoke"){simulation::seed_smoke(&mut plan,&mut streets);atlas.scale=Scale::Plan;atlas.locked=Some(Scale::Plan);atlas.desk=Desk::Simulation;orbit.target=Vec3::new(400.,0.,200.);orbit.distance=1600.;orbit.top=true;project.autosave=false;return;}
    if std::env::args().any(|a|a=="--generator-demo"){
        generator_demo(&mut plan,&mut streets);
        streets.quality=2;orbit.distance=510.;orbit.pitch=0.98;orbit.yaw=0.22;orbit.target=Vec3::ZERO;
        atlas.locked=Some(Scale::Street);project.autosave=false;
        return;
    }
    if std::env::args().any(|a|a=="--landscape-demo"){
        seed_landscape(&mut plan,&mut streets);
        orbit.distance=38.;orbit.pitch=0.83;orbit.target=Vec3::ZERO;
        project.autosave=false;return;
    }
    if let Some(path)=std::env::args().find_map(|s|s.strip_prefix("--territory=").map(str::to_owned)){
        atlas.desk=Desk::Territory;atlas.locked=Some(Scale::Plan);
        atlas.browser.open(path,&mut import,&mut orbit);
        return;
    }
    if std::env::args().any(|a|a=="--atlas-demo"||a=="--district-demo"||a=="--access-demo"){
        seed_atlas(&mut plan,&mut streets);
        orbit.distance=if std::env::args().any(|a|a=="--atlas-demo"){1300.}else{560.};
        orbit.target=Vec3::new(54.,0.,30.);
        if std::env::args().any(|a|a=="--access-demo"){
            orbit.distance=1150.;
            atlas.locked=Some(Scale::Plan);
            atlas.access.demo();
            plan.demo_flows();
        }
        project.autosave=false;
        return;
    }
    if !acceptance.preview {
        orbit.distance=740.;
        // A new document has no assumed real-world origin. Choose coordinates or open a project explicitly.

    }
    if std::env::args().any(|a|a=="--terrain-test") {
        import.terrain=TerrainProject::demo();
        import.terrain_revision=import.terrain_revision.wrapping_add(1);
        orbit.distance=740.;
    }
    if acceptance.preview{streets.quality=2;import.terrain_editor.open=import.terrain.has_grid();
        let mut profile = Profile{green:2.,sidewalk:3.,parking:2.,..default()};
        let mut section = CrossSection::from_legacy(&profile);
        section.left.insert(2, Band::new(BandKind::Cycle, 1.8));
        profile.section = Some(section);
        let avenue = new_id();
        let branch = new_id();
        let junction = Vec2::new(-45.0, 0.0);
        streets.replace(vec![
            Street {source:None, id: avenue, points: vec![Vec2::new(-65.,0.),Vec2::new(65.,0.)], profile, name:"Тестовый проспект".into(), layer:0 },
            Street {source:None, id: branch, points: vec![junction,Vec2::new(-45.,-42.)], profile: Profile::default(), name:"Боковая улица".into(), layer:0 },
        ]);
        let a = ApproachKey { street: avenue, reversed: false };
        let b = ApproachKey { street: branch, reversed: false };
        let mut approaches = vec![a,b,ApproachKey { street: avenue, reversed: true }];
        approaches.sort_unstable();
        let mut edit = JunctionEdit { id:new_id(),anchor:junction,approaches,no_crosswalk:[b].into(),corners:vec![],prohibited:Default::default(),refuges:Default::default(),turn_lanes:Default::default(), };
        edit.set_radius(b,a,Some(8.0));
        streets.junction_edits.push(edit);
        seed_visual_test(&mut plan);if std::env::args().any(|a|a=="--precision-panel"){plan.toggle_precision();}orbit.target=Vec3::new(0.,2.,0.);orbit.yaw=0.25;orbit.pitch=0.56;orbit.distance=95.;project.autosave=false;
        if std::env::args().any(|a|a=="--mobility-demo"){
            orbit.target=Vec3::new(-34.,0.,0.);orbit.pitch=1.23;orbit.distance=74.;
            planning::mobility_demo(&mut plan,&streets);
        }
        if std::env::args().any(|a|a=="--park-view"){
            orbit.target=Vec3::new(0.,6.,-18.);orbit.yaw=2.93;orbit.pitch=0.68;orbit.distance=50.;
        }
        if std::env::args().any(|a|a=="--architecture-demo"){
            planning::sample_facades(&mut plan,0);
            orbit.target=Vec3::new(0.,8.,24.);orbit.pitch=0.28;orbit.yaw=0.24;orbit.distance=63.;
        }
        if let Some(first)=std::env::args().find_map(|s|s.strip_prefix("--facades=")?.parse::<u8>().ok()).filter(|v|(15..=22).contains(v)){
            planning::sample_facades(&mut plan,first);
            orbit.target=Vec3::new(0.,7.5,30.);
            orbit.pitch=0.14; orbit.yaw=0.21; orbit.distance=59.;
            if std::env::args().any(|a|a=="--massing"||a=="--combine"){orbit.target.z=21.;orbit.pitch=0.52;orbit.yaw=0.38;orbit.distance=65.;}
            if std::env::args().any(|a|a=="--overview"){
                orbit.target=Vec3::new(0.,4.,4.);orbit.yaw=0.38;orbit.pitch=0.61;orbit.distance=94.;
            }
        }
    }
}

fn camera(studio:Res<rendering::Studio>,atlas:Res<Atlas>,mut orbit:ResMut<Orbit>,buttons:Res<ButtonInput<MouseButton>>,mut motion:EventReader<MouseMotion>,mut scroll:EventReader<MouseWheel>,mut q:Query<(&mut Transform,&mut Projection),With<Camera3d>>,keys:Res<ButtonInput<KeyCode>>,import:Res<ImportState>,streets:Res<StreetEditor>,time:Res<Time>){
    let shift=keys.pressed(KeyCode::ShiftLeft)||keys.pressed(KeyCode::ShiftRight);
    let command=keys.pressed(KeyCode::SuperLeft)||keys.pressed(KeyCode::SuperRight)||keys.pressed(KeyCode::ControlLeft)||keys.pressed(KeyCode::ControlRight);
    let option=keys.pressed(KeyCode::AltLeft)||keys.pressed(KeyCode::AltRight);
    if !import.map_open&&!streets.keyboard_blocked&&keys.just_pressed(KeyCode::KeyT){orbit.top=!orbit.top;}
    let top=orbit.top||atlas.map();
    let max_distance=if top || import.link.attached(){600000.}else{30000.};
    let previous_center=orbit.target.xz();
    let yaw=if top{0.}else{orbit.yaw};
    let right=Vec3::new(yaw.cos(),0.,-yaw.sin());
    let back=Vec3::new(yaw.sin(),0.,yaw.cos());
    let up=if top{-Vec3::Z}else{Vec3::Y*orbit.pitch.cos()-back*orbit.pitch.sin()};
    for e in motion.read(){
        if import.map_open||streets.ui_blocked{continue}
        let r=buttons.pressed(MouseButton::Right);let mid=buttons.pressed(MouseButton::Middle);
        if !top&&((r&&(!shift&&!command||shift&&command))||(mid&&option)){orbit.yaw-=e.delta.x*0.003;orbit.pitch=(orbit.pitch+e.delta.y*0.003).clamp(0.035,1.56);}
        else if r&&command&&!shift{orbit.distance=(orbit.distance*(e.delta.y*0.003).exp()).clamp(4.,max_distance);}
        else if mid||r&&(shift||top){let scale=orbit.distance*0.0014;orbit.target+=(-right*e.delta.x+up*e.delta.y)*scale;}
    }
    for e in scroll.read(){if !import.map_open&&!streets.ui_blocked{let delta=match e.unit{MouseScrollUnit::Line=>e.y*0.10,MouseScrollUnit::Pixel=>e.y*0.0018};orbit.distance=(orbit.distance*(-delta).exp()).clamp(4.,max_distance);}}
    if !import.map_open&&!streets.keyboard_blocked&&!command{
        let mut v=Vec3::ZERO;
        if keys.pressed(KeyCode::KeyW){v-=back;}if keys.pressed(KeyCode::KeyS){v+=back;}if keys.pressed(KeyCode::KeyA){v-=right;}if keys.pressed(KeyCode::KeyD){v+=right;}
        let speed=(orbit.distance*0.7).clamp(8.,350.)*if shift{2.5}else{1.};orbit.target+=v.normalize_or_zero()*speed*time.delta_secs().min(0.1);
    }
    if import.link.attached() && !atlas.map() && previous_center!=orbit.target.xz(){
        if let Some(height)=import.terrain.height(orbit.target.xz(),import.origin){
            orbit.target.y=height;
        }
    }
    for (mut t,mut projection) in &mut q {
        if top || studio.parallel {
            let span=orbit.distance*0.83;
            let target=orbit.target;
            let eye_distance=orbit.distance*1.6+350.;
            let direction=if top{Vec3::Y}else{
                back*orbit.pitch.cos()+Vec3::Y*orbit.pitch.sin()
            };
            *t=Transform::from_translation(target+direction*eye_distance)
                .looking_at(target,if top{-Vec3::Z}else{Vec3::Y});
            *projection=Projection::Orthographic(OrthographicProjection{
                scale:span,
                scaling_mode:bevy::render::camera::ScalingMode::FixedVertical{viewport_height:1.},
                far:eye_distance*2.+500.,
                ..OrthographicProjection::default_3d()
            });
            continue
        }
        let far=(orbit.distance*2.5).max(80000.);
        match &mut *projection {
            Projection::Perspective(lens)=>lens.far=far,
            _=>*projection=Projection::Perspective(PerspectiveProjection{far,..default()}),
        }
        let offset=Vec3::new(orbit.yaw.sin()*orbit.pitch.cos(),orbit.pitch.sin(),orbit.yaw.cos()*orbit.pitch.cos())*orbit.distance;*t=Transform::from_translation(orbit.target+offset).looking_at(orbit.target,Vec3::Y);}
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn concave_footprint(){assert!(prism(&[Vec2::ZERO,Vec2::new(4.,0.),Vec2::new(4.,4.),Vec2::new(2.,2.),Vec2::new(0.,4.)],9.).is_some());}
    #[test]fn rejects_short(){assert!(prism(&[Vec2::ZERO],9.).is_none());}
}
