use super::*;
use bevy_egui::egui;
#[derive(Component)]pub struct GroundSurface;
#[derive(Resource,Clone,serde::Serialize,serde::Deserialize)]
pub struct Environment{pub season:u8,pub weather:u8,pub fog:bool,pub fog_start:f32,pub fog_end:f32,pub fog_opacity:f32,pub fog_tint:[f32;3],pub fog_exponential:bool,pub precipitation:f32,#[serde(skip)]pub open:bool,#[serde(default)]pub visual:VisualSettings,#[serde(skip)]pub materials_open:bool}
impl Default for Environment{fn default()->Self{Self{season:1,weather:0,fog:false,fog_start:60.,fog_end:450.,fog_opacity:0.85,fog_tint:[0.73,0.78,0.82],fog_exponential:false,precipitation:0.65,open:false,visual:VisualSettings::default(),materials_open:false}}}
pub fn environment_ui(ctx:&egui::Context,env:&mut Environment){
    let mut open=env.open;if !open{return}
    egui::Window::new("Environment").open(&mut open).default_width(310.).show(ctx,|ui|{
        ui.strong("Season");ui.horizontal_wrapped(|ui|{for (i,label) in ["Spring","Summer","Autumn","Winter"].into_iter().enumerate(){ui.selectable_value(&mut env.season,i as u8,label);}});
        ui.separator();ui.strong("Weather");ui.horizontal_wrapped(|ui|{for (i,label) in ["Clear","Overcast","Rain","Snow"].into_iter().enumerate(){ui.selectable_value(&mut env.weather,i as u8,label);}});
        if env.weather>=2{ui.add(egui::Slider::new(&mut env.precipitation,0.0..=1.).text("Intensity"));}
        ui.separator();ui.checkbox(&mut env.fog,"Distance fog");
        if env.fog{ui.checkbox(&mut env.fog_exponential,"Exponential falloff");if !env.fog_exponential{ui.add(egui::Slider::new(&mut env.fog_start,0.0..=500.).suffix(" m").text("Start"));}ui.add(egui::Slider::new(&mut env.fog_end,10.0..=2000.).suffix(" m").text(if env.fog_exponential{"Visibility scale"}else{"End"}));env.fog_end=env.fog_end.max(env.fog_start+10.);ui.add(egui::Slider::new(&mut env.fog_opacity,0.0..=1.).text("Opacity"));ui.horizontal(|ui|{ui.label("Fog tint");ui.color_edit_button_rgb(&mut env.fog_tint);});}
        ui.small("Artistic atmosphere; top view disables fog and precipitation for drafting.");
    });env.open=open;
}
pub fn foliage(season:u8)->[f32;3]{match season{0=>[0.43,0.63,0.28],2=>[0.62,0.32,0.12],3=>[0.62,0.65,0.61],_=>[0.22,0.40,0.19]}}
// Artistic seasonal solar path for a northern-temperate design setting.
pub fn solar_position(hour:f32,season:u8)->(f32,f32){
    let (rise,set,peak)=match season{0=>(6.,18.,0.78),1=>(4.5,20.5,1.0),2=>(6.5,17.5,0.65),_=>(8.,16.,0.42)};
    let hour=hour.rem_euclid(24.);let phase=if hour>=rise&&hour<=set{(hour-rise)/(set-rise)*std::f32::consts::PI}else{let after=if hour<rise{hour+24.}else{hour};std::f32::consts::PI+(after-set)/(24.-set+rise)*std::f32::consts::PI};
    (phase,phase.sin()*peak)
}
pub fn update_environment(env:Res<Environment>,orbit:Res<Orbit>,streets:Res<StreetEditor>,time:Res<Time>,mut fog:Query<&mut DistanceFog,With<Camera3d>>,ground:Query<&MeshMaterial3d<StandardMaterial>,With<GroundSurface>>,mut materials:ResMut<Assets<StandardMaterial>>,mut sun:Query<&mut DirectionalLight>,mut ambient:ResMut<AmbientLight>,mut clear:ResMut<ClearColor>,mut gizmos:Gizmos){
    let grass=match env.season{0=>[0.43,0.54,0.32],2=>[0.51,0.43,0.28],3=>[0.79,0.82,0.83],_=>[0.37,0.45,0.30]};
    for handle in &ground{if let Some(mat)=materials.get_mut(&handle.0){let color=Color::srgb(grass[0],grass[1],grass[2]);if mat.base_color!=color{mat.base_color=color;}}}
    if env.weather>0{let factor=if env.weather==1{0.42}else{0.27};for mut light in &mut sun{light.illuminance*=factor;light.shadows_enabled=false;}
        ambient.brightness*=1.08;let daylight=solar_position(streets.shown_hour,env.season).1.max(0.);clear.0=Color::srgb(0.09+0.48*daylight,0.11+0.49*daylight,0.15+0.51*daylight);}
    for mut f in &mut fog{let active=env.fog&&!orbit.top;let sun=solar_position(streets.shown_hour,env.season).1.max(0.);let factor=0.28+0.72*sun;f.color=if active{Color::srgba(env.fog_tint[0]*factor,env.fog_tint[1]*factor,env.fog_tint[2]*factor,env.fog_opacity)}else{Color::NONE};f.falloff=if active&&env.fog_exponential{FogFalloff::Exponential{density:3.0/env.fog_end.max(10.)}}else if active{FogFalloff::Linear{start:env.fog_start,end:env.fog_end.max(env.fog_start+10.)}}else{FogFalloff::Linear{start:100000.,end:200000.}};}
    if orbit.top||env.weather<2||env.precipitation<=0.||streets.quality==0{return}
    let snow=env.weather==3;let count=(env.precipitation*if streets.quality==2{520.}else{220.}) as u32;let t=time.elapsed_secs();let extent=(orbit.distance*0.8).clamp(35.,160.);let speed=if snow{3.}else{24.};
    for i in 0..count{let hash=|x:u32|{let v=x.wrapping_mul(747796405).wrapping_add(2891336453);let v=((v>>((v>>28)+4))^v).wrapping_mul(277803737);((v>>22)^v) as f32/u32::MAX as f32};
        let y=(hash(i.wrapping_mul(3)+2)*70.-t*speed).rem_euclid(70.);
        let p=Vec3::new(orbit.target.x+(hash(i*3)-0.5)*extent+(t*0.45+i as f32).sin()*if snow{1.8}else{0.25},y,orbit.target.z+(hash(i*3+1)-0.5)*extent);
        let d=if snow{Vec3::new(0.09,0.18,0.)}else{Vec3::new(0.12,1.3,0.04)};
        gizmos.line(p,p+d,if snow{Color::srgba(0.95,0.98,1.,0.9)}else{Color::srgba(0.65,0.78,0.90,0.48)});
    }
}
