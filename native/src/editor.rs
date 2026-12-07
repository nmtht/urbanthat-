use super::*;
use bevy::input::keyboard::{KeyboardInput, Key};
use bevy::input::ButtonState;
use std::sync::{mpsc, Mutex};

#[derive(Component)]
pub struct CityGeometry;
#[derive(Component)]
pub struct CoordinateText;
#[derive(Component)]
pub struct StatusText;
#[derive(Component)]
pub struct ImportButton;
#[derive(Component)]
pub struct ResetButton;

#[derive(Resource)]
pub struct ImportState {
    input: String,
    receiver: Option<Mutex<mpsc::Receiver<Result<(f64,f64,Osm),String>>>>,
    status: String,
}
impl Default for ImportState {
    fn default()->Self { Self { input:"52.373, 4.895".into(), receiver:None, status:"Demo district | Edit coordinates to import".into() } }
}

pub fn setup_ui(mut c:Commands) {
    c.spawn((Node {
        position_type:PositionType::Absolute, left:Val::Px(20.), top:Val::Px(20.),
        width:Val::Px(310.), padding:UiRect::all(Val::Px(18.)),
        flex_direction:FlexDirection::Column, row_gap:Val::Px(12.), ..default()
    },BackgroundColor(Color::srgba(0.055,0.07,0.085,0.96)),BorderRadius::all(Val::Px(12.))))
    .with_children(|p|{
        p.spawn((Text::new("URBAN THAT"),TextFont{font_size:24.,..default()},TextColor(Color::WHITE)));
        p.spawn((Text::new("CONTEXT / OPENSTREETMAP"),TextFont{font_size:13.,..default()},TextColor(Color::srgb(0.65,0.73,0.8))));
        p.spawn((Text::new("Latitude, longitude"),TextFont{font_size:14.,..default()}));
        p.spawn((CoordinateText,Text::new("52.373, 4.895"),TextFont{font_size:19.,..default()},TextColor(Color::srgb(0.8,0.9,1.))));
        p.spawn((Text::new("Type coordinates • Backspace to edit"),TextFont{font_size:12.,..default()}));
        p.spawn((Button,ImportButton,Node{padding:UiRect::all(Val::Px(12.)),..default()},BackgroundColor(Color::srgb(0.15,0.36,0.55)),BorderRadius::all(Val::Px(6.))))
            .with_children(|b|{b.spawn((Text::new("Import OSM"),TextFont{font_size:16.,..default()}));});
        p.spawn((Button,ResetButton,Node{padding:UiRect::all(Val::Px(10.)),..default()},BackgroundColor(Color::srgb(0.15,0.18,0.21)),BorderRadius::all(Val::Px(6.))))
            .with_children(|b|{b.spawn(Text::new("Reset camera"));});
        p.spawn((StatusText,Text::new("Demo district"),TextFont{font_size:13.,..default()},TextColor(Color::srgb(0.72,0.82,0.88))));
        p.spawn((Text::new("Right drag: orbit | Middle drag: pan\nScroll: zoom\n© OpenStreetMap contributors"),TextFont{font_size:12.,..default()},TextColor(Color::srgb(0.65,0.7,0.75))));
    });
}
fn start_import(state:&mut ImportState){
    if state.receiver.is_some(){return}
    let parsed:Vec<f64>=state.input.split(|c:char|c==','||c.is_whitespace()).filter(|s|!s.is_empty()).filter_map(|s|s.parse().ok()).collect();
    if parsed.len()!=2 || !parsed[0].is_finite() || !parsed[1].is_finite() || parsed[0].abs()>85. || parsed[1].abs()>179.99 {
        state.status="Enter valid latitude, longitude".into();return
    }
    let (lat,lon)=(parsed[0],parsed[1]);
    let (tx,rx)=mpsc::channel();
    std::thread::spawn(move || {let _=tx.send(osm(lat,lon).map(|data|(lat,lon,data)));});
    state.receiver=Some(Mutex::new(rx));
    state.status="Downloading OSM… Please wait.".into();
}
pub fn editor_input(mut state:ResMut<ImportState>,mut keys:EventReader<KeyboardInput>,buttons:Query<(&Interaction,Option<&ImportButton>,Option<&ResetButton>),Changed<Interaction>>,mut orbit:ResMut<Orbit>,mut coords:Query<&mut Text,With<CoordinateText>>){
    for event in keys.read(){
        if event.state!=ButtonState::Pressed{continue}
        match &event.logical_key{
            Key::Backspace=>{state.input.pop();},
            Key::Delete=>state.input.clear(),
            Key::Enter=>start_import(&mut state),
            Key::Character(s)=>{if state.input.len()<64 && s.chars().all(|c|c.is_ascii_digit()||matches!(c,'.'|','|'-'|' ')){state.input.push_str(s);}},
            Key::Space=>state.input.push(' '),
            _=>{}
        }
    }
    for (interaction,import,reset) in &buttons{
        if *interaction==Interaction::Pressed{
            if import.is_some(){start_import(&mut state);}
            if reset.is_some(){*orbit=Orbit{yaw:0.65,pitch:0.85,distance:370.,target:Vec3::ZERO};}
        }
    }
    for mut t in &mut coords{t.0=state.input.clone();}
}
pub fn poll_import(mut c:Commands,mut state:ResMut<ImportState>,mut m:ResMut<Assets<Mesh>>,mut a:ResMut<Assets<StandardMaterial>>,old:Query<Entity,With<CityGeometry>>,mut status:Query<&mut Text,With<StatusText>>,mut orbit:ResMut<Orbit>){
    let result=state.receiver.as_ref().and_then(|rx|match rx.lock().ok()?.try_recv(){Ok(r)=>Some(r),Err(mpsc::TryRecvError::Disconnected)=>Some(Err("Import worker stopped".into())),Err(mpsc::TryRecvError::Empty)=>None});
    if let Some(result)=result{
        state.receiver=None;
        match result{
            Err(e)=>state.status=format!("Import failed: {e}"),
            Ok((lat,lon,data))=>{
                let mut buildings=0;let mut roads=0;
                let wall=material(&mut a,[0.72,0.68,0.61],0.88);
                let asphalt=material(&mut a,[0.20,0.21,0.22],0.95);
                let paving=material(&mut a,[0.55,0.54,0.50],0.9);
                for way in data.elements{
                    let (Some(tags),Some(points))=(way.tags,way.geometry) else{continue};
                    let mut poly:Vec<Vec2>=points.iter().map(|p|Vec2::new(((p.lon-lon)*111320.*lat.to_radians().cos()) as f32,((lat-p.lat)*111132.) as f32)).collect();
                    if tags.contains_key("building"){
                        if poly.first()!=poly.last(){continue}
                        poly.pop();poly.dedup();
                        let h=tags.get("height").and_then(|s|s.trim().trim_end_matches('m').trim().parse::<f32>().ok()).or_else(||tags.get("building:levels").and_then(|s|s.parse::<f32>().ok()).map(|n|n*3.2)).unwrap_or(9.);
                        if let Some(mesh)=prism(&poly,h.clamp(2.,300.)){c.spawn((CityGeometry,Mesh3d(m.add(mesh)),MeshMaterial3d(wall.clone())));buildings+=1;}
                    }else if let Some(kind)=tags.get("highway"){
                        let w=match kind.as_str(){"primary"=>12.,"secondary"=>9.,"footway"|"path"|"cycleway"=>2.,_=>6.};
                        for pair in poly.windows(2){
                            if w>3.{road(&mut c,&mut m,paving.clone(),pair[0],pair[1],w+3.,0.01);}
                            road(&mut c,&mut m,asphalt.clone(),pair[0],pair[1],w,0.06);
                        }
                        roads+=1;
                    }
                }
                if buildings+roads>0{
                    for entity in &old{c.entity(entity).despawn();}
                    orbit.target=Vec3::ZERO;orbit.distance=650.;
                    state.status=format!("Imported {buildings} buildings / {roads} roads");
                }else{state.status="No supported OSM geometry; previous scene retained".into();}
            }
        }
    }
    for mut t in &mut status{t.0=state.status.clone();}
}
