use super::*;
use bevy::window::PrimaryWindow;

#[derive(Clone)]
pub struct Street { pub points:Vec<Vec2>, pub lanes:u32, pub lane_width:f32, pub sidewalk:f32, pub name:String }
#[derive(Resource,Default)]
pub struct StreetEditor { pub streets:Vec<Street>, selected:Option<usize>, tool:u8, draft:Option<Vec2>, hover:Option<Vec2>, pub dirty:bool, night:bool }
impl StreetEditor {
    pub fn replace(&mut self, streets:Vec<Street>){self.streets=streets;self.selected=None;self.draft=None;self.dirty=true;}
}
#[derive(Component)] pub struct StreetMesh;
#[derive(Component)] pub struct ToolAction(u8);
#[derive(Component)] pub struct Inspector;
#[derive(Component)] pub struct EditorPanel;

pub fn street_ui(mut c:Commands){
    c.spawn((EditorPanel,Interaction::None,Node{position_type:PositionType::Absolute,left:Val::Px(12.),top:Val::Px(72.),padding:UiRect::all(Val::Px(8.)),flex_direction:FlexDirection::Column,row_gap:Val::Px(6.),..default()},BackgroundColor(Color::srgb(0.09,0.11,0.14)),BorderRadius::all(Val::Px(8.))))
    .with_children(|p|{
        for (id,label) in [(0,"Select [V]"),(1,"Road [R]"),(2,"Move end [M]"),(3,"Delete"),(4,"Day / Night")]{
            p.spawn((Button,ToolAction(id),Node{padding:UiRect::all(Val::Px(10.)),..default()},BackgroundColor(Color::srgb(0.19,0.23,0.28)))).with_children(|b|{b.spawn((Text::new(label),TextFont{font_size:14.,..default()}));});
        }
    });
    c.spawn((EditorPanel,Interaction::None,Node{position_type:PositionType::Absolute,right:Val::Px(12.),top:Val::Px(72.),width:Val::Px(235.),padding:UiRect::all(Val::Px(14.)),flex_direction:FlexDirection::Column,row_gap:Val::Px(8.),..default()},BackgroundColor(Color::srgb(0.09,0.11,0.14)),BorderRadius::all(Val::Px(8.))))
    .with_children(|p|{
        p.spawn((Text::new("STREET PROPERTIES"),TextFont{font_size:18.,..default()}));
        p.spawn((Inspector,Text::new("Select a street"),TextFont{font_size:14.,..default()}));
        for (id,label) in [(5,"Lanes +"),(6,"Lanes −"),(7,"Lane width + 0.25 m"),(8,"Lane width − 0.25 m"),(9,"Sidewalk + 0.5 m"),(10,"Sidewalk − 0.5 m"),(11,"Local / 2 lanes"),(12,"Avenue / 4 lanes"),(13,"Boulevard / 6 lanes")]{
            p.spawn((Button,ToolAction(id),Node{padding:UiRect::all(Val::Px(7.)),..default()},BackgroundColor(Color::srgb(0.19,0.23,0.28)))).with_children(|b|{b.spawn((Text::new(label),TextFont{font_size:13.,..default()}));});
        }
    });
}
fn closest(p:Vec2,a:Vec2,b:Vec2)->Vec2{let d=b-a; a+d*((p-a).dot(d)/d.length_squared().max(0.00001)).clamp(0.,1.)}
fn snap(p:Vec2,streets:&[Street])->Vec2{
    let mut best=p;let mut distance=2.5;
    for s in streets{for pair in s.points.windows(2){let q=closest(p,pair[0],pair[1]);let d=p.distance(q);if d<distance{best=q;distance=d;}}}best
}
fn crossing(a:Vec2,b:Vec2,c:Vec2,d:Vec2)->Option<Vec2>{
    let u=b-a;let v=d-c;let den=u.perp_dot(v);if den.abs()<0.00001{return None}
    let t=(c-a).perp_dot(v)/den;let s=(c-a).perp_dot(u)/den;
    if (0.0..=1.0).contains(&t)&&(0.0..=1.0).contains(&s){Some(a+u*t)}else{None}
}
pub fn street_input(mut state:ResMut<StreetEditor>,import:Res<ImportState>,keys:Res<ButtonInput<KeyCode>>,mouse:Res<ButtonInput<MouseButton>>,window:Query<&Window,With<PrimaryWindow>>,camera:Query<(&Camera,&GlobalTransform),With<Camera3d>>,ui:Query<(&Interaction,&ToolAction),Changed<Interaction>>,panels:Query<&Interaction,With<EditorPanel>>,mut inspector:Query<&mut Text,With<Inspector>>,mut sun:Query<&mut DirectionalLight>,mut ambient:ResMut<AmbientLight>,mut clear:ResMut<ClearColor>){
    if import.map_open{return}
    let mut action=None;
    for (i,a) in &ui{if *i==Interaction::Pressed{action=Some(a.0);}}
    if keys.just_pressed(KeyCode::KeyV){action=Some(0)}
    if keys.just_pressed(KeyCode::KeyR){action=Some(1)}
    if keys.just_pressed(KeyCode::KeyM){action=Some(2)}
    if keys.just_pressed(KeyCode::Delete){action=Some(3)}
    if keys.just_pressed(KeyCode::Escape){state.draft=None;state.tool=0;}
    if let Some(a)=action{
        match a{
            0..=2=>{state.tool=a;state.draft=None;},
            3=>{if let Some(i)=state.selected.take(){state.streets.remove(i);state.dirty=true;}},
            4=>{state.night=!state.night;for mut l in &mut sun{l.illuminance=if state.night{180.}else{18000.};l.color=if state.night{Color::srgb(0.48,0.60,1.)}else{Color::WHITE};}ambient.brightness=if state.night{35.}else{350.};clear.0=if state.night{Color::srgb(0.025,0.04,0.09)}else{Color::srgb(0.65,0.75,0.83)};},
            _=>{if let Some(i)=state.selected{let s=&mut state.streets[i];match a{5=>s.lanes=(s.lanes+1).min(8),6=>s.lanes=s.lanes.saturating_sub(1).max(1),7=>s.lane_width=(s.lane_width+0.25).min(4.5),8=>s.lane_width=(s.lane_width-0.25).max(2.),9=>s.sidewalk=(s.sidewalk+0.5).min(8.),10=>s.sidewalk=(s.sidewalk-0.5).max(0.),11=>{s.lanes=2;s.lane_width=3.;s.sidewalk=2.;},12=>{s.lanes=4;s.lane_width=3.25;s.sidewalk=3.;},13=>{s.lanes=6;s.lane_width=3.25;s.sidewalk=4.;},_=>{}}state.dirty=true;}}
        }
    }
    let pointer=window.get_single().ok().and_then(|w|w.cursor_position()).and_then(|p|{
        let (cam,t)=camera.get_single().ok()?;let ray=cam.viewport_to_world(t,p).ok()?;let d=ray.direction.y;if d.abs()<0.00001{return None}let k=-ray.origin.y/d;if k<0.{return None}let p=ray.origin+*ray.direction*k;Some(Vec2::new(p.x,p.z))
    });
    let over_ui=panels.iter().any(|i|*i!=Interaction::None)||window.get_single().ok().and_then(|w|w.cursor_position().map(|p|p.y<65. || (p.x<160. && p.y<330.) || (p.x>w.width()-255. && p.y<650.))).unwrap_or(true);
    state.hover=if over_ui{None}else{pointer.map(|p|snap(p,&state.streets))};
    if !over_ui && mouse.just_pressed(MouseButton::Left) && !mouse.pressed(MouseButton::Right){
        if let Some(p)=pointer{
            match state.tool{
                1=>{let p=snap(p,&state.streets);if let Some(a)=state.draft.take(){if a.distance(p)>1.{state.streets.push(Street{points:vec![a,p],lanes:2,lane_width:3.25,sidewalk:2.,name:"Designed street".into()});state.selected=Some(state.streets.len()-1);state.dirty=true;}}else{state.draft=Some(p);}},
                2=>{if let Some(i)=state.selected{let p=p;let s=&mut state.streets[i];if let (Some(a),Some(b))=(s.points.first().copied(),s.points.last().copied()){if p.distance(a)<p.distance(b){s.points[0]=p;}else{let n=s.points.len()-1;s.points[n]=p;}state.dirty=true;}}},
                _=>{state.selected=state.streets.iter().enumerate().filter_map(|(i,s)|{let d=s.points.windows(2).map(|w|closest(p,w[0],w[1]).distance(p)).fold(f32::INFINITY,f32::min);(d<s.lanes as f32*s.lane_width/2.+s.sidewalk+2.).then_some((i,d))}).min_by(|a,b|a.1.total_cmp(&b.1)).map(|(i,_)|i);state.dirty=true;}
            }
        }
    }
    for mut t in &mut inspector{t.0=if let Some(i)=state.selected{let s=&state.streets[i];format!("{}\n{} lanes × {:.2} m\nSidewalk {:.1} m each\nTotal {:.1} m",s.name,s.lanes,s.lane_width,s.sidewalk,s.lanes as f32*s.lane_width+2.*s.sidewalk)}else{format!("{} streets\n{}\n",state.streets.len(),match state.tool{1=>"Click start and end",2=>"Select street first",_=>"Click a street"})};}
}
pub fn preview_street(state:Res<StreetEditor>,mut gizmos:Gizmos){
    if let (Some(a),Some(b))=(state.draft,state.hover){gizmos.line(Vec3::new(a.x,0.3,a.y),Vec3::new(b.x,0.3,b.y),Color::srgb(0.2,0.8,1.));}
}
fn strip(c:&mut Commands,m:&mut Assets<Mesh>,mat:Handle<StandardMaterial>,a:Vec2,b:Vec2,width:f32,y:f32){
    let d=b-a;if d.length()<0.05{return}let mid=(a+b)*0.5;
    c.spawn((StreetMesh,Mesh3d(m.add(Cuboid::new(width,0.035,d.length()))),MeshMaterial3d(mat),Transform::from_xyz(mid.x,y,mid.y).with_rotation(Quat::from_rotation_y(d.x.atan2(d.y)))));
}
pub fn rebuild_streets(mut c:Commands,mut state:ResMut<StreetEditor>,mut m:ResMut<Assets<Mesh>>,mut materials:ResMut<Assets<StandardMaterial>>,old:Query<Entity,With<StreetMesh>>){
    if !state.dirty{return}state.dirty=false;
    for e in &old{c.entity(e).despawn();}
    let asphalt=material(&mut materials,[0.17,0.18,0.19],0.96);
    let paving=material(&mut materials,[0.55,0.53,0.49],0.9);
    let marking=material(&mut materials,[0.87,0.85,0.76],0.8);
    let selected=material(&mut materials,[0.16,0.42,0.55],0.8);
    let mut segments=Vec::new();
    for (i,s) in state.streets.iter().enumerate(){
        let w=s.lanes as f32*s.lane_width;
        for pair in s.points.windows(2){
            let (a,b)=(pair[0],pair[1]);let d=b-a;if d.length()<0.05{continue}
            strip(&mut c,&mut m,paving.clone(),a,b,w+2.*s.sidewalk,0.08);
            strip(&mut c,&mut m,if state.selected==Some(i){selected.clone()}else{asphalt.clone()},a,b,w,0.12);
            let dir=d.normalize();let normal=Vec2::new(-dir.y,dir.x);
            for lane in 1..s.lanes{let offset=normal*(lane as f32*s.lane_width-w/2.);let mut t=3.;while t+2.<d.length()-3.{strip(&mut c,&mut m,marking.clone(),a+dir*t+offset,a+dir*(t+2.)+offset,0.12,0.15);t+=7.;}}
            segments.push((i,a,b,w));
        }
    }
    // Surface patches cover intersecting lane markings. Not a topology solver.
    let mut grid:std::collections::HashMap<(i32,i32),Vec<usize>>=std::collections::HashMap::new();
    let mut seen=std::collections::HashSet::new();
    for i in 0..segments.len(){let (si,a,b,w)=segments[i];
        let lo=a.min(b)/32.;let hi=a.max(b)/32.;
        for x in lo.x.floor() as i32..=hi.x.floor() as i32{for y in lo.y.floor() as i32..=hi.y.floor() as i32{
            let cell=grid.entry((x,y)).or_default();
            for &j in cell.iter(){if !seen.insert((j,i)){continue}let (sj,c0,d,v)=segments[j];if si==sj{continue}if let Some(p)=crossing(a,b,c0,d){
        let radius=w.max(v)*0.65;
        c.spawn((StreetMesh,Mesh3d(m.add(Cylinder::new(radius,0.035))),MeshMaterial3d(asphalt.clone()),Transform::from_xyz(p.x,0.18,p.y)));
    }}cell.push(i);}}}
}
#[cfg(test)] mod tests{use super::*;#[test]fn cross(){assert_eq!(crossing(Vec2::new(-1.,0.),Vec2::new(1.,0.),Vec2::new(0.,-1.),Vec2::new(0.,1.)),Some(Vec2::ZERO));}}
