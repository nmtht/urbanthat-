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
#[derive(Component)] pub struct MapDialog;
#[derive(Component)] pub struct MapPicture;
#[derive(Component)] pub struct MapAction(i32);
#[derive(Component)] pub struct MapLabel;

#[derive(Resource)]
pub struct ImportState {
    input: String,
    receiver: Option<Mutex<mpsc::Receiver<Result<(f64,f64,Osm),String>>>>,
    status: String,
    map_open: bool,
    tile: (i32,i32,i32),
    tile_rx: Option<Mutex<mpsc::Receiver<Result<Vec<u8>,String>>>>,
    map_status: String,
}
impl Default for ImportState {
    fn default()->Self { Self { input:"52.373, 4.895".into(), receiver:None, status:"Demo district".into(), map_open:false, tile:(0,0,15), tile_rx:None, map_status:String::new() } }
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
            .with_children(|b|{b.spawn((Text::new("Import OSM…"),TextFont{font_size:16.,..default()}));});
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
            Key::Enter=>{},
            Key::Character(s)=>{if state.input.len()<64 && s.chars().all(|c|c.is_ascii_digit()||matches!(c,'.'|','|'-'|' ')){state.input.push_str(s);}},
            Key::Space=>state.input.push(' '),
            _=>{}
        }
    }
    for (interaction,import,reset) in &buttons{
        if *interaction==Interaction::Pressed{
            if import.is_some(){state.map_open=true; let z=15; let n=2_f64.powi(z); let lat=52.373_f64.to_radians(); state.tile=(((4.895+180.)/360.*n).floor() as i32,((1.-lat.tan().asinh()/std::f64::consts::PI)/2.*n).floor() as i32,z); request_tile(&mut state);}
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

fn request_tile(state:&mut ImportState){
    let (x,y,z)=state.tile;
    let (tx,rx)=mpsc::channel();
    state.tile_rx=Some(Mutex::new(rx));
    state.map_status="Loading map…".into();
    std::thread::spawn(move || {
        use std::io::Read;
        let url=format!("https://tile.openstreetmap.org/{z}/{x}/{y}.png");
        let result=ureq::AgentBuilder::new().timeout(std::time::Duration::from_secs(15)).build().get(&url)
            .set("User-Agent","UrbanThatNative/0.1 (https://github.com/nmtht/urbanthat-)").call()
            .map_err(|e|e.to_string()).and_then(|r|{let mut bytes=Vec::new();r.into_reader().take(2_000_000).read_to_end(&mut bytes).map_err(|e|e.to_string())?;Ok(bytes)});
        let _=tx.send(result);
    });
}
pub fn map_ui(mut c:Commands,mut state:ResMut<ImportState>,dialog:Query<Entity,With<MapDialog>>,actions:Query<(&Interaction,&MapAction),Changed<Interaction>>,mut pictures:Query<&mut ImageNode,With<MapPicture>>,mut labels:Query<&mut Text,With<MapLabel>>,mut images:ResMut<Assets<Image>>){
    if state.map_open && dialog.is_empty(){
        c.spawn((MapDialog,Node{position_type:PositionType::Absolute,left:Val::Percent(0.),top:Val::Percent(0.),width:Val::Percent(100.),height:Val::Percent(100.),justify_content:JustifyContent::Center,align_items:AlignItems::Center,..default()},BackgroundColor(Color::srgba(0.,0.,0.,0.65)),GlobalZIndex(100)))
        .with_children(|p|{
            p.spawn((Node{width:Val::Px(590.),padding:UiRect::all(Val::Px(18.)),flex_direction:FlexDirection::Column,row_gap:Val::Px(8.),..default()},BackgroundColor(Color::srgb(0.10,0.12,0.15)),BorderRadius::all(Val::Px(12.)))).with_children(|p|{
                p.spawn((Text::new("Import OpenStreetMap"),TextFont{font_size:24.,..default()}));
                p.spawn((Text::new("Navigate to a district. Choose a district, then import around its center."),TextFont{font_size:14.,..default()}));
                p.spawn((MapPicture,ImageNode::default(),Node{width:Val::Px(512.),height:Val::Px(512.),..default()}));
                p.spawn((MapLabel,Text::new("Loading map…"),TextFont{font_size:13.,..default()}));
                p.spawn(Node{column_gap:Val::Px(6.),flex_wrap:FlexWrap::Wrap,..default()}).with_children(|p|{
                    for (id,label) in [(0,"West"),(1,"East"),(2,"North"),(3,"South"),(4,"+"),(5,"−"),(6,"Import area"),(7,"Cancel")]{
                        p.spawn((Button,MapAction(id),Node{padding:UiRect::all(Val::Px(9.)),..default()},BackgroundColor(Color::srgb(0.20,0.32,0.44)))).with_children(|b|{b.spawn(Text::new(label));});
                    }
                });
                p.spawn((Text::new("© OpenStreetMap contributors"),TextFont{font_size:12.,..default()}));
            });
        });
    }
    for (interaction,action) in &actions{
        if *interaction!=Interaction::Pressed || !state.map_open{continue}
        let (mut x,mut y,mut z)=state.tile;
        match action.0{
            0=>x-=1,1=>x+=1,2=>y-=1,3=>y+=1,
            4=>{if z<17{x=x*2+1;y=y*2+1;z+=1;}},
            5=>{if z>14{x/=2;y/=2;z-=1;}},
            6=>{
                let n=2_f64.powi(z);
                let lon=(x as f64+0.5)/n*360.-180.;
                let lat=(std::f64::consts::PI*(1.-2.*(y as f64+0.5)/n)).sinh().atan().to_degrees();
                state.input=format!("{lat:.7}, {lon:.7}");
                start_import(&mut state);state.map_open=false;continue
            },
            7=>{state.map_open=false;continue},
            _=>continue
        }
        let n=1_i32<<z;
        state.tile=(x.rem_euclid(n),y.clamp(0,n-1),z);
        request_tile(&mut state);
    }
    if !state.map_open{
        for e in &dialog{c.entity(e).despawn_recursive();}
        state.tile_rx=None;return
    }
    if !pictures.is_empty(){
        let result=state.tile_rx.as_ref().and_then(|rx|match rx.lock().ok()?.try_recv(){Ok(r)=>Some(r),Err(mpsc::TryRecvError::Disconnected)=>Some(Err("Map worker stopped".into())),Err(mpsc::TryRecvError::Empty)=>None});
        if let Some(result)=result{
            state.tile_rx=None;
            match result.and_then(|bytes|image::load_from_memory(&bytes).map_err(|e|e.to_string())){
                Ok(decoded)=>{let handle=images.add(Image::from_dynamic(decoded,true,RenderAssetUsages::default()));for mut p in &mut pictures{p.image=handle.clone();}state.map_status="Map ready | Import around tile center".into();},
                Err(e)=>state.map_status=format!("Map error: {e}")
            }
        }
    }
    for mut label in &mut labels{label.0=state.map_status.clone();}
}
