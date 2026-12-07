use bevy::{prelude::*, render::{mesh::Indices, render_asset::RenderAssetUsages, render_resource::PrimitiveTopology}, input::mouse::{MouseMotion, MouseWheel}};
use serde::Deserialize;
use bevy_egui::EguiPlugin;
mod editor;
use editor::*;
mod streets;
use streets::*;

#[derive(Resource)]
struct Orbit { yaw:f32, pitch:f32, distance:f32, target:Vec3 }
#[derive(Deserialize)]
struct Osm { elements:Vec<Way> }
#[derive(Deserialize)]
struct Way { geometry:Option<Vec<Coord>>, tags:Option<std::collections::HashMap<String,String>> }
#[derive(Deserialize)]
struct Coord { lat:f64, lon:f64 }

fn main() {
    App::new().add_plugins(DefaultPlugins.set(WindowPlugin {
        primary_window:Some(Window { title:"Urban That | Native".into(), resolution:(1440_f32,900_f32).into(), ..default() }), ..default()
    })).add_plugins(EguiPlugin).insert_resource(ClearColor(Color::srgb(0.65,0.75,0.83)))
    .insert_resource(Orbit{yaw:0.65,pitch:0.85,distance:370.,target:Vec3::ZERO})
    .init_resource::<ImportState>().init_resource::<StreetEditor>().add_systems(Startup,setup).add_systems(Update,(poll_import,workspace_ui,street_input,rebuild_streets,solar,preview_street,camera).chain()).run();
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
    let query=format!("[out:json][timeout:25];(way[\"building\"]({bbox});way[\"highway\"]({bbox}););out geom;");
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
fn setup(mut c:Commands,mut m:ResMut<Assets<Mesh>>,mut a:ResMut<Assets<StandardMaterial>>,mut streets:ResMut<StreetEditor>){
    let grass=material(&mut a,[0.37,0.45,0.30],0.98);
    
    
    
    let wall=material(&mut a,[0.72,0.65,0.55],0.88);
    let glass=material(&mut a,[0.12,0.24,0.31],0.25);
    let roof=material(&mut a,[0.30,0.31,0.32],0.82);
    c.spawn((Mesh3d(m.add(Cuboid::new(2000.,0.4,2000.))),MeshMaterial3d(grass),Transform::from_xyz(0.,-0.25,0.)));
    c.insert_resource(AmbientLight{color:Color::srgb(0.78,0.85,1.),brightness:350.,..default()});
    c.spawn((DirectionalLight{illuminance:18000.,shadows_enabled:true,..default()},Transform::from_xyz(-100.,180.,80.).looking_at(Vec3::ZERO,Vec3::Y)));
    c.spawn((Camera3d::default(),Transform::from_xyz(200.,250.,200.).looking_at(Vec3::ZERO,Vec3::Y)));
    let mut demo=Vec::new();
    for i in -2..=2{
        let x=i as f32*64.;
        demo.push(Street{points:vec![Vec2::new(x,-160.),Vec2::new(x,160.)],profile:Profile::default(),layer:0,name:format!("North street {}",i+3)});
        demo.push(Street{points:vec![Vec2::new(-160.,x),Vec2::new(160.,x)],profile:Profile::default(),layer:0,name:format!("East street {}",i+3)});
    }
    streets.replace(demo);
    for i in -2_i32..2{for j in -2_i32..2{
        let center=Vec2::new(i as f32*64.+32.,j as f32*64.+32.);
        for side in [-1.,1.] {for k in 0_i32..3{
            let x=center.x+(k as f32-1.)*14.;
            let z=center.y+side*17.;
            let floors: i32 = 3 + (i * 17 + j * 7 + k * 3).rem_euclid(5);
            let h=floors as f32*3.2;
            cube(&mut c,&mut m,wall.clone(),Vec3::new(x,h/2.,z),Vec3::new(12.,h,11.));
            cube(&mut c,&mut m,roof.clone(),Vec3::new(x,h+0.12,z),Vec3::new(12.4,0.24,11.4));
            for f in 0..floors{for w in -2..=2{
                let y=f as f32*3.2+1.8;
                cube(&mut c,&mut m,glass.clone(),Vec3::new(x+w as f32*2.15,y,z+side*5.52),Vec3::new(1.25,1.65,0.06));
            }}
        }}
    }}
}
fn camera(mut orbit:ResMut<Orbit>,buttons:Res<ButtonInput<MouseButton>>,mut motion:EventReader<MouseMotion>,mut scroll:EventReader<MouseWheel>,mut q:Query<&mut Transform,With<Camera3d>>,keys:Res<ButtonInput<KeyCode>>,import:Res<ImportState>,streets:Res<StreetEditor>){
    if import.map_open||streets.ui_blocked{for _ in motion.read(){}for _ in scroll.read(){}return}
    let shift=keys.pressed(KeyCode::ShiftLeft)||keys.pressed(KeyCode::ShiftRight);
    let ctrl=keys.pressed(KeyCode::ControlLeft)||keys.pressed(KeyCode::ControlRight);
    for e in motion.read(){
        if buttons.pressed(MouseButton::Right)&&!shift&&!ctrl{orbit.yaw-=e.delta.x*0.0018;orbit.pitch=(orbit.pitch+e.delta.y*0.0018).clamp(0.15,1.5);}
        if buttons.pressed(MouseButton::Right)&&ctrl&&!shift{orbit.distance=(orbit.distance*(e.delta.y*0.003).exp()).clamp(15.,2000.);}
        if buttons.pressed(MouseButton::Middle)||(buttons.pressed(MouseButton::Right)&&shift){
            let right=Vec3::new(orbit.yaw.cos(),0.,-orbit.yaw.sin());
            let forward=Vec3::new(orbit.yaw.sin(),0.,orbit.yaw.cos());
            let scale=orbit.distance*0.0009;
            orbit.target+=(-right*e.delta.x+forward*e.delta.y)*scale;
        }
    }
    for e in scroll.read(){orbit.distance=(orbit.distance*(-e.y*0.035).exp()).clamp(15.,2000.);}
    for mut t in &mut q {
        let offset=Vec3::new(orbit.yaw.sin()*orbit.pitch.cos(),orbit.pitch.sin(),orbit.yaw.cos()*orbit.pitch.cos())*orbit.distance;
        *t=Transform::from_translation(orbit.target+offset).looking_at(orbit.target,Vec3::Y);
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn concave_footprint(){assert!(prism(&[Vec2::ZERO,Vec2::new(4.,0.),Vec2::new(4.,4.),Vec2::new(2.,2.),Vec2::new(0.,4.)],9.).is_some());}
    #[test]fn rejects_short(){assert!(prism(&[Vec2::ZERO],9.).is_none());}
}
