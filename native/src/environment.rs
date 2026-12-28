use super::*;
use bevy_egui::egui;
#[derive(Component)]pub struct GroundSurface;
#[derive(Resource,Clone,serde::Serialize,serde::Deserialize)]
pub struct Environment{pub season:u8,pub weather:u8,pub fog:bool,pub fog_start:f32,pub fog_end:f32,pub fog_opacity:f32,pub fog_tint:[f32;3],pub fog_exponential:bool,pub precipitation:f32,#[serde(skip)]pub open:bool,#[serde(default)]pub visual:VisualSettings,#[serde(skip)]pub materials_open:bool}
impl Default for Environment{fn default()->Self{Self{season:1,weather:std::env::var("UT_WEATHER").ok().and_then(|s|s.parse().ok()).unwrap_or(0),fog:false,fog_start:60.,fog_end:450.,fog_opacity:0.85,fog_tint:[0.73,0.78,0.82],fog_exponential:false,precipitation:0.65,open:false,visual:VisualSettings::default(),materials_open:false}}}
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
pub fn foliage(season:u8)->[f32;3]{match season{0=>[0.43,0.63,0.28],2=>[0.62,0.32,0.12],3=>[0.62,0.65,0.61],_=>[0.33,0.62,0.49]}}
// Artistic seasonal solar path for a northern-temperate design setting.
pub fn solar_position(hour:f32,season:u8)->(f32,f32){
    let (rise,set,peak)=match season{0=>(6.,18.,0.78),1=>(4.5,20.5,1.0),2=>(6.5,17.5,0.65),_=>(8.,16.,0.42)};
    let hour=hour.rem_euclid(24.);let phase=if hour>=rise&&hour<=set{(hour-rise)/(set-rise)*std::f32::consts::PI}else{let after=if hour<rise{hour+24.}else{hour};std::f32::consts::PI+(after-set)/(24.-set+rise)*std::f32::consts::PI};
    (phase,phase.sin()*peak)
}
pub fn update_environment(env:Res<Environment>,orbit:Res<Orbit>,streets:Res<StreetEditor>,time:Res<Time>,mut fog:Query<&mut DistanceFog,With<Camera3d>>,mut sun:Query<&mut DirectionalLight>,mut ambient:ResMut<AmbientLight>,mut clear:ResMut<ClearColor>,camera:Query<(&Camera,&Transform,&Projection),With<Camera3d>>,mut gizmos:Gizmos){

    if env.weather>0{let factor=if env.weather==1{0.42}else{0.27};for mut light in &mut sun{light.illuminance*=factor;light.shadows_enabled=false;}
        ambient.brightness*=1.08;let daylight=solar_position(streets.shown_hour,env.season).1.max(0.);clear.0=Color::srgb(0.09+0.48*daylight,0.11+0.49*daylight,0.15+0.51*daylight);}
    for mut f in &mut fog{let active=env.fog&&!orbit.top;let sun=solar_position(streets.shown_hour,env.season).1.max(0.);let factor=0.28+0.72*sun;f.color=if active{Color::srgba(env.fog_tint[0]*factor,env.fog_tint[1]*factor,env.fog_tint[2]*factor,env.fog_opacity)}else{Color::NONE};f.falloff=if active&&env.fog_exponential{FogFalloff::Exponential{density:3.0/env.fog_end.max(10.)}}else if active{FogFalloff::Linear{start:env.fog_start,end:env.fog_end.max(env.fog_start+10.)}}else{FogFalloff::Linear{start:100000.,end:200000.}};}
    if orbit.top || env.weather<2 || env.precipitation<=0. {return}
    let Ok((cam,eye,lens))=camera.get_single() else{return};
    let Some(view)=cam.logical_viewport_size() else{return};
    if view.min_element()<1. {return}
    let aspect=view.x/view.y;
    let snow=env.weather==3;
    let density=match streets.quality {0=>480.,1=>1150.,_=>2250.};
    let count=(env.precipitation*density*(aspect/1.6).clamp(0.55,3.)) as u32;
    let t=time.elapsed_secs();
    let right=eye.rotation*Vec3::X;
    let up=eye.rotation*Vec3::Y;
    let forward=eye.rotation*Vec3::NEG_Z;
    let wind=Vec3::new(1.0,0.,0.38);
    for i in 0..count {
        let hash=|k:u32|{
            let v=(i*8+k).wrapping_mul(747796405).wrapping_add(2891336453);
            let v=((v>>((v>>28)+4))^v).wrapping_mul(277803737);
            ((v>>22)^v) as f32/u32::MAX as f32
        };
        let z=hash(0);
        let (depth,height)=match lens {
            Projection::Perspective(l)=>{
                let d=(orbit.distance*0.8).clamp(6.,80.)*(0.08+0.92*z);
                (d,2.*d*(l.fov*0.5).tan())
            }
            Projection::Orthographic(l)=>(eye.translation.distance(orbit.target)-l.scale*(0.25+z*0.65),l.scale),
            _=>continue,
        };
        let speed=if snow{0.8+hash(1)*1.3}else{7.+hash(1)*5.};
        let wave=t*(0.7+hash(3))+hash(2)*std::f32::consts::TAU;
        let flow=wind*(0.55+hash(4))-Vec3::Y*speed;
        let flutter=if snow{0.016*wave.sin()}else{0.};
        let rate=if snow{(speed/height).clamp(0.035,0.28)}else{(speed/height).clamp(0.26,1.8)};
        let travel=flow/speed*(rate*t);
        let x=(hash(5)+(travel.dot(right)+flutter)/aspect).rem_euclid(1.)-0.5;
        let y=(hash(6)+travel.dot(up)-rate*t*0.14+flutter*0.25).rem_euclid(1.)-0.5;
        let p=eye.translation+forward*depth+height*(right*x*aspect+up*y);
        let px=height/view.y;
        let alpha=(0.45+0.55*hash(7))*(1.-0.5*z);
        if snow {
            let r=px*(0.85+1.5*(1.-z));
            let ink=Color::linear_rgba(2.8,3.1,3.5,(alpha*1.35).min(1.));
            gizmos.line(p-right*r,p+right*r,ink);
            gizmos.line(p-up*r,p+up*r,ink);
        } else {
            let tail=(up*0.14-flow/speed)*px*(6.+16.*(1.-z));
            gizmos.line_gradient(p,p+tail,Color::linear_rgba(1.25,1.65,2.1,alpha*0.85),Color::srgba(0.76,0.85,0.95,0.02));
        }
    }
}
