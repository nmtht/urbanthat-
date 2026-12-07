use super::*;
use bevy::window::PrimaryWindow;
use geo::{Area,BooleanOps,BoundingRect,Contains,ConvexHull,Intersects,Coord as GCoord,LineString,MultiPolygon,Polygon};
use bevy_egui::egui;

#[derive(Clone,Copy,PartialEq,Eq,Default)]
pub enum PlanTool{#[default] None,Zone,Parking,Bridge,Viaduct,Tunnel,Select,Boundary,Stop,Vertex}
#[derive(Clone,Copy,PartialEq,Eq,Debug,Default)]
pub enum LandUse{#[default] Residential,Mixed,Commercial,Industrial,Park,Public}
impl LandUse{fn name(self)->&'static str{match self{Self::Residential=>"Residential",Self::Mixed=>"Mixed use",Self::Commercial=>"Commercial",Self::Industrial=>"Industrial",Self::Park=>"Park / green",Self::Public=>"Public / civic"}}}
#[derive(Clone,Copy,Debug,PartialEq,Eq,Default)]
pub enum Morphology{#[default] Perimeter,Random,Point,Corridor,Cluster}
impl Morphology{fn name(self)->&'static str{match self{Self::Perimeter=>"Perimeter / courtyard",Self::Random=>"Varied / random",Self::Point=>"Point buildings",Self::Corridor=>"Linear / corridor",Self::Cluster=>"Cluster"}}}
#[derive(Clone,Debug)]
pub struct ZoneSpec{pub use_type:LandUse,pub far:f32,pub height:f32,pub setback:f32,pub green:f32,pub coverage:f32,pub lot:f32,pub floor:f32,pub tree_spacing:f32,pub morphology:Morphology,pub fire_width:f32,pub seed:u32}
impl Default for ZoneSpec{fn default()->Self{Self{use_type:LandUse::Residential,far:2.,height:21.,setback:3.,green:0.25,coverage:0.55,lot:16.,floor:3.2,tree_spacing:8.,morphology:Morphology::Perimeter,fire_width:6.,seed:17}}}
impl ZoneSpec{fn preset(kind:LandUse)->Self{let mut p=Self{use_type:kind,..default()};match kind{LandUse::Mixed=>{p.far=3.;p.height=30.;p.green=0.2;},LandUse::Commercial=>{p.far=4.;p.height=42.;p.green=0.15;},LandUse::Industrial=>{p.far=0.8;p.height=12.;p.lot=30.;},LandUse::Park=>{p.far=0.;p.green=1.;p.coverage=0.;},LandUse::Public=>{p.far=1.2;p.height=18.;p.green=0.4;},_=>{}}p}}
#[derive(Clone)]
pub struct Zone{poly:Vec<Vec2>,spec:ZoneSpec}
#[derive(Clone)]
pub struct Structure{a:Vec2,b:Vec2,height:f32,kind:PlanTool,profile:Profile,span:f32,pier_width:f32,deck:f32,grade:f32,railing:bool,style:u8}
#[derive(Clone)]struct Stop{p:Vec2,mode:u8,shelter:bool}
#[derive(Default,Clone)]
pub struct ZoneMetrics{pub gross:f64,pub net:f64,pub floor:f64,pub footprint:f64,pub green:f64,pub buildings:usize,pub fire_area:f64}
#[derive(Default,Clone)]
pub struct PlanMetrics{pub zones:Vec<ZoneMetrics>,pub parking_area:f64,pub stalls:usize,pub elevated:f32,pub tunnel:f32,pub stops:usize}
#[derive(Clone,Copy)]
enum Pick{Zone(usize),Parking(usize),Structure(usize),Stop(usize),Street(usize),Boundary}
#[derive(Resource)]
pub struct Planning{pub tool:PlanTool,pub draft:Vec<Vec2>,pub hover:Option<Vec2>,pub spec:ZoneSpec,pub height:f32,pub dirty:bool,pub stats_open:bool,pub show_zones:bool,pub show_tunnels:bool,zones:Vec<Zone>,parking:Vec<Vec<Vec2>>,structures:Vec<Structure>,selected:Option<Pick>,pub metrics:PlanMetrics,last_revision:u64,pub notice:String,pub existing_footprints:Vec<Vec<Vec2>>,pub boundary:Vec<Vec2>,stops:Vec<Stop>,stop_mode:u8,bridge_span:f32,bridge_pier:f32,bridge_deck:f32,bridge_grade:f32,bridge_railing:bool,bridge_style:u8,pub workspace:u8,stats_tab:u8,stats_filter:usize,pub last_quality:u8,road_cache:Vec<Polygon<f64>>,road_cache_revision:u64,mobility_cache:[f64;12],existing_count:usize,existing_area:f64,drag:Option<(usize,Vec<Vec2>)>}
impl Default for Planning{fn default()->Self{Self{tool:PlanTool::Select,draft:vec![],hover:None,spec:ZoneSpec::default(),height:8.,dirty:true,stats_open:false,show_zones:true,show_tunnels:true,zones:vec![],parking:vec![],structures:vec![],selected:None,metrics:PlanMetrics::default(),last_revision:0,notice:String::new(),existing_footprints:vec![],boundary:vec![],stops:vec![],stop_mode:0,bridge_span:24.,bridge_pier:1.6,bridge_deck:0.8,bridge_grade:6.,bridge_railing:true,bridge_style:0,workspace:0,stats_tab:0,stats_filter:0,last_quality:255,road_cache:vec![],road_cache_revision:u64::MAX,mobility_cache:[0.;12],existing_count:0,existing_area:0.,drag:None}}}
impl Planning{
    pub fn set_tool(&mut self,t:PlanTool){if self.tool!=t{self.tool=t;self.draft.clear();self.drag=None;if !matches!(t,PlanTool::Select|PlanTool::Vertex){self.selected=None;}}}
    pub fn clear(&mut self){*self=Self::default();}
    pub fn delete(&mut self,streets:&mut StreetEditor){if let Some(p)=self.selected.take(){match p{Pick::Zone(i)=>{self.zones.remove(i);},Pick::Parking(i)=>{self.parking.remove(i);},Pick::Structure(i)=>{self.structures.remove(i);},Pick::Stop(i)=>{self.stops.remove(i);},Pick::Boundary=>self.boundary.clear(),Pick::Street(i)=>{if i<streets.streets.len(){streets.selected=Some(i);streets.delete();}}}self.dirty=true;}}
    pub fn has_selection(&self)->bool{self.selected.is_some()}
    pub fn clear_selection(&mut self){self.selected=None;self.drag=None;}
    pub fn adopt_street(&mut self,streets:&mut StreetEditor){if let Some(i)=streets.selected{self.selected=Some(Pick::Street(i));self.set_tool(PlanTool::Select);}}
    fn vertices(&self,streets:&StreetEditor)->Vec<Vec2>{match self.selected{
        Some(Pick::Street(i))=>streets.streets.get(i).map(|s|s.points.clone()).unwrap_or_default(),
        Some(Pick::Structure(i))=>vec![self.structures[i].a,self.structures[i].b],
        Some(Pick::Zone(i))=>self.zones[i].poly.clone(),Some(Pick::Parking(i))=>self.parking[i].clone(),
        Some(Pick::Stop(i))=>vec![self.stops[i].p],Some(Pick::Boundary)=>self.boundary.clone(),None=>vec![]}}
    fn apply_vertices(&mut self,streets:&mut StreetEditor,points:Vec<Vec2>){
        match self.selected{
            Some(Pick::Street(i))=>{if points.len()<2||points.windows(2).any(|w|w[0].distance(w[1])<0.15){self.notice="Street vertices must be distinct.".into();return}if i>=streets.streets.len(){return}streets.checkpoint();streets.streets[i].points=points;streets.dirty=true;},
            Some(Pick::Structure(i))=>{if points.len()!=2||points[0].distance(points[1])<10.{self.notice="Structure must be at least 10 m long.".into();return}self.structures[i].a=points[0];self.structures[i].b=points[1];},
            Some(Pick::Zone(i))=>{if !valid(&points){self.notice="Invalid polygon; change rejected.".into();return}self.zones[i].poly=points;},
            Some(Pick::Parking(i))=>{if !valid(&points){self.notice="Invalid polygon; change rejected.".into();return}self.parking[i]=points;},
            Some(Pick::Boundary)=>{if !valid(&points){self.notice="Invalid boundary; change rejected.".into();return}self.boundary=points;},
            Some(Pick::Stop(i))=>{if let Some((q,_))=stop_location(points[0],self.stops[i].mode,streets){self.stops[i].p=q;}else{self.notice="Stop needs a compatible road or track.".into();return}},
            None=>return,
        }self.dirty=true;self.notice="Geometry updated".into();
    }
}
#[derive(Component)]pub struct PlanMesh;
fn poly(p:&[Vec2])->Polygon<f64>{let mut c=p.iter().map(|p|GCoord{x:p.x as f64,y:p.y as f64}).collect::<Vec<_>>();if let Some(first)=c.first().copied(){if c.last()!=Some(&first){c.push(first);}}Polygon::new(LineString::new(c),vec![])}
fn rect(a:Vec2,b:Vec2)->Polygon<f64>{poly(&[a,Vec2::new(b.x,a.y),b,Vec2::new(a.x,b.y)])}
fn circle(p:Vec2,r:f32)->Polygon<f64>{poly(&(0..32).map(|i|{let a=i as f32*std::f32::consts::TAU/32.;p+Vec2::new(a.cos(),a.sin())*r}).collect::<Vec<_>>())}
fn corridor(a:Vec2,b:Vec2,r:f32)->Polygon<f64>{let d=(b-a).normalize_or_zero();let n=Vec2::new(-d.y,d.x)*r;poly(&[a-d*r-n,b+d*r-n,b+d*r+n,a-d*r+n])}
fn valid(p:&[Vec2])->bool{
    if p.len()<3||!p.iter().all(|p|p.is_finite())||poly(p).unsigned_area()<4.{return false}
    for i in 0..p.len(){for j in i+1..p.len(){if j==i+1||(i==0&&j==p.len()-1){continue}if super::streets::crossing(p[i],p[(i+1)%p.len()],p[j],p[(j+1)%p.len()]).is_some(){return false}}}true
}
fn complete(plan:&mut Planning,streets:&StreetEditor){
    let mut p=std::mem::take(&mut plan.draft);p.dedup_by(|a,b|a.distance(*b)<0.2);
    match plan.tool{
        PlanTool::Zone|PlanTool::Parking|PlanTool::Boundary=>{if !valid(&p){plan.notice="Invalid polygon: use at least 3 non-crossing points.".into();return}if plan.tool==PlanTool::Boundary{plan.boundary=p;plan.selected=Some(Pick::Boundary);}else if plan.tool==PlanTool::Zone{plan.zones.push(Zone{poly:p,spec:plan.spec.clone()});plan.selected=Some(Pick::Zone(plan.zones.len()-1));}else{plan.parking.push(p);plan.selected=Some(Pick::Parking(plan.parking.len()-1));}},
        PlanTool::Bridge|PlanTool::Viaduct|PlanTool::Tunnel=>{if p.len()!=2||p[0].distance(p[1])<10.{plan.notice="Structure must be at least 10 m long.".into();return}plan.structures.push(Structure{a:p[0],b:p[1],height:plan.height,kind:plan.tool,profile:streets.default_profile.clone(),span:plan.bridge_span,pier_width:plan.bridge_pier,deck:plan.bridge_deck,grade:plan.bridge_grade,railing:plan.bridge_railing,style:plan.bridge_style});plan.selected=Some(Pick::Structure(plan.structures.len()-1));},
        _=>return
    }plan.dirty=true;plan.notice="Geometry created".into();plan.set_tool(PlanTool::Select);
}
fn pick_object(p:Vec2,plan:&Planning,streets:&StreetEditor)->Option<Pick>{
    let point=geo::Point::new(p.x as f64,p.y as f64);
    if let Some((i,_))=plan.stops.iter().enumerate().find(|(_,s)|s.p.distance(p)<4.){return Some(Pick::Stop(i))}
    if let Some((i,_))=plan.structures.iter().enumerate().filter(|(_,s)|s.kind!=PlanTool::Tunnel||plan.show_tunnels).filter(|(_,s)|super::streets::closest(p,s.a,s.b).distance(p)<s.profile.total()/2.+2.).min_by(|(_,a),(_,b)|super::streets::closest(p,a.a,a.b).distance(p).total_cmp(&super::streets::closest(p,b.a,b.b).distance(p))){return Some(Pick::Structure(i))}
    if let Some(i)=super::streets::select(p,&streets.streets){return Some(Pick::Street(i))}
    if let Some((i,_))=plan.parking.iter().enumerate().rev().find(|(_,v)|poly(v).intersects(&point)){return Some(Pick::Parking(i))}
    if let Some((i,_))=plan.zones.iter().enumerate().rev().find(|(_,z)|poly(&z.poly).intersects(&point)){return Some(Pick::Zone(i))}
    if plan.boundary.len()>2&&(0..plan.boundary.len()).any(|i|super::streets::closest(p,plan.boundary[i],plan.boundary[(i+1)%plan.boundary.len()]).distance(p)<3.){return Some(Pick::Boundary)}None
}
fn stop_location(p:Vec2,mode:u8,streets:&StreetEditor)->Option<(Vec2,Vec2)>{
    let mut best=None;let mut distance=f32::INFINITY;
    for s in &streets.streets{
        if s.layer!=0||!match mode{0=>s.profile.lanes>0||s.profile.bus||s.profile.brt,1=>s.profile.brt,2=>s.profile.rail==1,_=>s.profile.rail==2}{continue}
        let half=match mode{0=>5.,1=>9.,2=>15.,_=>24.};
        for w in s.points.windows(2){let len=w[0].distance(w[1]);if len<2.*half{continue}let d=(w[1]-w[0])/len;let n=Vec2::new(-d.y,d.x);let along=(p-w[0]).dot(d).clamp(half,len-half);let center=w[0]+d*along;
            if p.distance(super::streets::closest(p,w[0],w[1]))>s.profile.total()/2.+3.{continue}
            let side=if (p-center).dot(n)<0.{-1.}else{1.};
            let offset=if mode>=2{(s.profile.rail_width()/2.-1.5).max(0.)}else{(s.profile.total()/2.-1.5).max(0.)};
            let q=center+n*side*offset;let dist=p.distance(q);if dist<distance{distance=dist;best=Some((q,d));}
        }
    }best
}
pub fn planning_input(mut plan:ResMut<Planning>,mut streets:ResMut<StreetEditor>,import:Res<ImportState>,keys:Res<ButtonInput<KeyCode>>,mouse:Res<ButtonInput<MouseButton>>,window:Query<&Window,With<PrimaryWindow>>,camera:Query<(&Camera,&GlobalTransform),With<Camera3d>>){
    if import.map_open{return}let plan=&mut *plan;let streets=&mut *streets;
    if !streets.keyboard_blocked{
        if keys.just_pressed(KeyCode::KeyV){plan.set_tool(PlanTool::Select);streets.draft.clear();}
        if keys.just_pressed(KeyCode::KeyM){plan.set_tool(PlanTool::Vertex);streets.draft.clear();}
        if keys.just_pressed(KeyCode::Escape){plan.draft.clear();streets.draft.clear();plan.set_tool(PlanTool::Select);return}
        let cmd=keys.pressed(KeyCode::SuperLeft)||keys.pressed(KeyCode::SuperRight)||keys.pressed(KeyCode::ControlLeft)||keys.pressed(KeyCode::ControlRight);
        if cmd&&keys.just_pressed(KeyCode::KeyZ)&&plan.tool!=PlanTool::None{plan.clear_selection();if keys.pressed(KeyCode::ShiftLeft)||keys.pressed(KeyCode::ShiftRight){streets.redo();}else{streets.undo();}}
        if !cmd{for (k,t) in [(KeyCode::KeyR,Tool::Line),(KeyCode::KeyC,Tool::Curve),(KeyCode::KeyF,Tool::Freehand)]{if keys.just_pressed(k){plan.set_tool(PlanTool::None);streets.set_tool(t);}}}
        if plan.tool!=PlanTool::None&&(keys.just_pressed(KeyCode::Delete)||keys.just_pressed(KeyCode::Backspace)){plan.delete(streets);}
        if keys.just_pressed(KeyCode::Enter)&&matches!(plan.tool,PlanTool::Zone|PlanTool::Parking|PlanTool::Boundary){complete(plan,streets);}
    }
    if plan.tool==PlanTool::None{return}
    let pointer=window.get_single().ok().and_then(|w|w.cursor_position()).and_then(|p|{let (cam,t)=camera.get_single().ok()?;let ray=cam.viewport_to_world(t,p).ok()?;let dy=ray.direction.y;if dy.abs()<0.00001{return None}let k=-ray.origin.y/dy;if k<0.{return None}let p=ray.origin+*ray.direction*k;Some(Vec2::new(p.x,p.z))});
    if mouse.just_released(MouseButton::Left){if let Some((_,points))=plan.drag.take(){if !streets.ui_blocked{plan.apply_vertices(streets,points);}return}}
    if streets.ui_blocked{plan.hover=None;return}
    plan.hover=pointer.and_then(|p|if plan.tool==PlanTool::Stop{stop_location(p,plan.stop_mode,streets).map(|v|v.0)}else{Some(streets.snap_point(p,None,matches!(plan.tool,PlanTool::Zone|PlanTool::Parking|PlanTool::Boundary)))});
    let Some(p)=pointer else{return};
    if mouse.pressed(MouseButton::Right){return}
    if plan.tool==PlanTool::Vertex&&mouse.pressed(MouseButton::Left){
        if let Some((j,points))=&mut plan.drag{let skip=if let Some(Pick::Street(i))=plan.selected{Some(i)}else{None};points[*j]=streets.snap_point(p,skip,!matches!(plan.selected,Some(Pick::Street(_)|Pick::Structure(_))));return}
    }
    if !mouse.just_pressed(MouseButton::Left){return}
    if matches!(plan.tool,PlanTool::Select|PlanTool::Vertex){
        if plan.tool==PlanTool::Vertex{
            let points=plan.vertices(streets);if let Some((j,q))=points.iter().enumerate().min_by(|a,b|a.1.distance(p).total_cmp(&b.1.distance(p))){if q.distance(p)<8.{plan.drag=Some((j,points));return}}
        }
        plan.selected=pick_object(p,plan,streets);streets.selected=if let Some(Pick::Street(i))=plan.selected{Some(i)}else{None};return
    }
    if plan.tool==PlanTool::Stop{
        if let Some((q,_))=stop_location(p,plan.stop_mode,streets){plan.stops.push(Stop{p:q,mode:plan.stop_mode,shelter:true});plan.selected=Some(Pick::Stop(plan.stops.len()-1));plan.dirty=true;plan.set_tool(PlanTool::Select);}else{plan.notice="Click a compatible street or rail corridor with enough platform length.".into();}return
    }
    let mut q=streets.snap_point(p,None,matches!(plan.tool,PlanTool::Zone|PlanTool::Parking|PlanTool::Boundary));
    if matches!(plan.tool,PlanTool::Zone|PlanTool::Parking|PlanTool::Boundary){
        if let Some(first)=plan.draft.first().copied(){if plan.draft.len()>=3&&q.distance(first)<streets.snap_radius.max(1.5){complete(plan,streets);return}}
        for z in &plan.zones{for v in &z.poly{if streets.snap_enabled&&v.distance(q)<streets.snap_radius{q=*v;}}}
    }
    if plan.draft.last().is_none_or(|v|v.distance(q)>0.2){plan.draft.push(q);}
    if plan.draft.len()==2&&matches!(plan.tool,PlanTool::Bridge|PlanTool::Tunnel|PlanTool::Viaduct){complete(plan,streets);}
}
pub fn preview_planning(plan:Res<Planning>,streets:Res<StreetEditor>,mut gizmos:Gizmos){
    let v=|p:Vec2|Vec3::new(p.x,0.40,p.y);let c=Color::srgb(0.1,0.65,0.95);
    if plan.boundary.len()>=3{for i in 0..plan.boundary.len(){gizmos.line(v(plan.boundary[i]),v(plan.boundary[(i+1)%plan.boundary.len()]),c);}}
    if plan.tool==PlanTool::None{return}
    if matches!(plan.tool,PlanTool::Select|PlanTool::Vertex){
        let pts=plan.drag.as_ref().map(|(_,p)|p.clone()).unwrap_or_else(||plan.vertices(&streets));
        let height=match plan.selected{Some(Pick::Structure(i))=>{let s=&plan.structures[i];if s.kind==PlanTool::Tunnel{0.4}else{s.height+s.deck+0.3}},_=>0.4};
        let pos=|p:Vec2|Vec3::new(p.x,height,p.y);
        for w in pts.windows(2){gizmos.line(pos(w[0]),pos(w[1]),c);}
        if pts.len()>2&&matches!(plan.selected,Some(Pick::Zone(_)|Pick::Parking(_)|Pick::Boundary)){gizmos.line(pos(pts[0]),pos(*pts.last().unwrap()),c);}
        if plan.tool==PlanTool::Vertex{for p in pts{let q=v(p);gizmos.line(q-Vec3::X*1.1,q+Vec3::X*1.1,c);gizmos.line(q-Vec3::Z*1.1,q+Vec3::Z*1.1,c);}}
        return
    }
    let mut pts=plan.draft.clone();if let Some(h)=plan.hover{if !pts.is_empty(){pts.push(h);}let p=v(h);gizmos.line(p-Vec3::X,p+Vec3::X,c);gizmos.line(p-Vec3::Z,p+Vec3::Z,c);}
    for w in pts.windows(2){gizmos.line(v(w[0]),v(w[1]),c);}if pts.len()>2&&matches!(plan.tool,PlanTool::Zone|PlanTool::Parking|PlanTool::Boundary){gizmos.line(v(pts[0]),v(*pts.last().unwrap()),c);}
}
fn ring_points(r:&LineString<f64>)->Vec<Vec2>{r.0.iter().take(r.0.len().saturating_sub(1)).map(|p|Vec2::new(p.x as f32,p.y as f32)).collect()}
fn surface(p:&Polygon<f64>,y:f32)->Option<Mesh>{
    let mut pts=ring_points(p.exterior());let mut holes=vec![];for ring in p.interiors(){holes.push(pts.len());pts.extend(ring_points(ring));}
    if pts.len()<3{return None}let coords:Vec<f64>=pts.iter().flat_map(|p|[p.x as f64,p.y as f64]).collect();let ix=earcutr::earcut(&coords,&holes,2).ok()?;let mut idx=vec![];for t in ix.chunks_exact(3){let (a,b,c)=(pts[t[0]],pts[t[1]],pts[t[2]]);if (b-a).perp_dot(c-a)>0.{idx.extend([t[0] as u32,t[2] as u32,t[1] as u32]);}else{idx.extend([t[0] as u32,t[1] as u32,t[2] as u32]);}}
    Some(Mesh::new(PrimitiveTopology::TriangleList,RenderAssetUsages::default()).with_inserted_attribute(Mesh::ATTRIBUTE_POSITION,pts.iter().map(|p|[p.x,y,p.y]).collect::<Vec<_>>()).with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL,vec![[0.,1.,0.];pts.len()]).with_inserted_indices(Indices::U32(idx)))
}
fn flat(c:&mut Commands,m:&mut Assets<Mesh>,p:&Polygon<f64>,y:f32,mat:&Handle<StandardMaterial>){if let Some(mesh)=surface(p,y){c.spawn((PlanMesh,Mesh3d(m.add(mesh)),MeshMaterial3d(mat.clone())));}}
fn box_at(c:&mut Commands,m:&mut Assets<Mesh>,mat:&Handle<StandardMaterial>,pos:Vec3,size:Vec3){c.spawn((PlanMesh,Mesh3d(m.add(Cuboid::new(size.x,size.y,size.z))),MeshMaterial3d(mat.clone()),Transform::from_translation(pos)));}
#[derive(Default)]
struct BoxBatch{positions:Vec<[f32;3]>,normals:Vec<[f32;3]>,indices:Vec<u32>}
impl BoxBatch{
    fn add(&mut self,center:Vec3,size:Vec3){
        let half=size*0.5;
        for (normal,u,v) in [(Vec3::X,Vec3::Y,Vec3::Z),(-Vec3::X,Vec3::Z,Vec3::Y),(Vec3::Y,Vec3::Z,Vec3::X),(-Vec3::Y,Vec3::X,Vec3::Z),(Vec3::Z,Vec3::X,Vec3::Y),(-Vec3::Z,Vec3::Y,Vec3::X)]{
            let face=center+normal*half;let a=u*half;let b=v*half;let k=self.positions.len() as u32;
            for p in [face-a-b,face+a-b,face+a+b,face-a+b]{self.positions.push(p.to_array());self.normals.push(normal.to_array());}
            self.indices.extend([k,k+1,k+2,k,k+2,k+3]);
        }
    }
    fn spawn(self,c:&mut Commands,m:&mut Assets<Mesh>,material:Handle<StandardMaterial>){if self.indices.is_empty(){return}
        let mesh=Mesh::new(PrimitiveTopology::TriangleList,RenderAssetUsages::default()).with_inserted_attribute(Mesh::ATTRIBUTE_POSITION,self.positions).with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL,self.normals).with_inserted_indices(Indices::U32(self.indices));c.spawn((PlanMesh,Mesh3d(m.add(mesh)),MeshMaterial3d(material)));
    }
}
// Continuous swept rectangular section. Adjacent spans share vertices, with separate normals
// on each cross-section face. No overlapping cuboids or internal segment caps.
fn sweep_section(a:Vec2,dir:Vec2,len:f32,steps:usize,offset:f32,width:f32,bottom:f32,top:f32,height:impl Fn(f32)->f32)->Option<Mesh>{
    if len<0.1||width<0.01||top<=bottom{return None}
    let n=Vec2::new(-dir.y,dir.x);let steps=steps.max(2);
    let at=|i:usize,x:f32,y:f32|{let t=len*i as f32/steps as f32;let p=a+dir*t+n*(offset+x);Vec3::new(p.x,height(t)+y,p.y)};
    let w=width/2.;let mut pos=vec![];let mut norm=vec![];let mut indices=vec![];
    // Left, right, bottom and top surfaces; tangential normals on sloped sections.
    for (x0,y0,x1,y1) in [(-w,bottom,-w,top),(w,top,w,bottom),(w,bottom,-w,bottom),(-w,top,w,top)]{
        let base=pos.len() as u32;
        for i in 0..=steps{let p=at(i,x0,y0);let q=at(i,x1,y1);let tangent=at((i+1).min(steps),x0,y0)-at(i.saturating_sub(1),x0,y0);
            let normal=(q-p).cross(tangent).normalize_or_zero();pos.extend([p.to_array(),q.to_array()]);norm.extend([normal.to_array();2]);
            if i<steps{let k=base+2*i as u32;indices.extend([k,k+1,k+2,k+1,k+3,k+2]);}
        }
    }
    for i in [0,steps]{let corners=[at(i,-w,bottom),at(i,w,bottom),at(i,w,top),at(i,-w,top)];let base=pos.len() as u32;
        let normal=if i==0{-Vec3::new(dir.x,0.,dir.y)}else{Vec3::new(dir.x,0.,dir.y)};
        pos.extend(corners.map(|v|v.to_array()));norm.extend([normal.to_array();4]);if i==0{indices.extend([base,base+1,base+2,base,base+2,base+3]);}else{indices.extend([base,base+2,base+1,base,base+3,base+2]);}
    }
    Some(Mesh::new(PrimitiveTopology::TriangleList,RenderAssetUsages::default()).with_inserted_attribute(Mesh::ATTRIBUTE_POSITION,pos).with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL,norm).with_inserted_indices(Indices::U32(indices)))
}
fn spawn_section(c:&mut Commands,m:&mut Assets<Mesh>,mat:&Handle<StandardMaterial>,a:Vec2,dir:Vec2,len:f32,steps:usize,offset:f32,width:f32,bottom:f32,top:f32,h:impl Fn(f32)->f32){if let Some(mesh)=sweep_section(a,dir,len,steps,offset,width,bottom,top,h){c.spawn((PlanMesh,Mesh3d(m.add(mesh)),MeshMaterial3d(mat.clone())));}}
fn ramp_height(t:f32,len:f32,ramp:f32,height:f32)->f32{
    let u=(t.min(len-t)/ramp.max(0.1)).clamp(0.,1.);height*u*u*(3.-2.*u)
}
fn subtract(mut region:MultiPolygon<f64>,obstacles:&[Polygon<f64>])->MultiPolygon<f64>{let Some(bounds)=region.bounding_rect()else{return region};for o in obstacles{if let Some(b)=o.bounding_rect(){if b.min().x>bounds.max().x||b.max().x<bounds.min().x||b.min().y>bounds.max().y||b.max().y<bounds.min().y{continue}}if region.intersects(o){region=region.difference(&MultiPolygon(vec![o.clone()]));if region.0.is_empty(){break}}}region}
fn bounds(p:&Polygon<f64>)->Option<(Vec2,Vec2)>{let r=p.bounding_rect()?;Some((Vec2::new(r.min().x as f32,r.min().y as f32),Vec2::new(r.max().x as f32,r.max().y as f32)))}
fn road_obstacles(streets:&StreetEditor)->Vec<Polygon<f64>>{
    super::streets::road_exclusion_shapes(&streets.streets).iter().map(|v|if valid(v){poly(v)}else{geo::MultiPoint::new(v.iter().map(|p|geo::Point::new(p.x as f64,p.y as f64)).collect()).convex_hull()}).filter(|p|p.unsigned_area()>0.01).collect()
}
fn grid(p:&Polygon<f64>,step:Vec2,margin:f32,mut f:impl FnMut(Vec2,Vec2)){
    let Some((lo,hi))=bounds(p)else{return};let mut x=lo.x+margin;let mut count=0;while x+step.x<=hi.x-margin&&count<10000{let mut y=lo.y+margin;while y+step.y<=hi.y-margin&&count<10000{f(Vec2::new(x,y),Vec2::new(x+step.x,y+step.y));y+=step.y;count+=1;}x+=step.x;}
}
pub fn rebuild_planning(mut c:Commands,mut plan:ResMut<Planning>,streets:Res<StreetEditor>,mut m:ResMut<Assets<Mesh>>,mut a:ResMut<Assets<StandardMaterial>>,old:Query<Entity,With<PlanMesh>>){
    if streets.ui_dragging{return}if !plan.dirty&&plan.last_revision==streets.revision&&plan.last_quality==streets.quality{return}plan.dirty=false;plan.last_revision=streets.revision;plan.last_quality=streets.quality;for e in &old{c.entity(e).despawn();}
    let boundary=if valid(&plan.boundary){Some(poly(&plan.boundary))}else{None};let clip=|p:&Polygon<f64>|{let region=MultiPolygon(vec![p.clone()]);if let Some(b)=&boundary{region.intersection(&MultiPolygon(vec![b.clone()]))}else{region}};
    let mut metrics=PlanMetrics::default();
    if plan.road_cache_revision!=streets.revision{plan.road_cache=road_obstacles(&streets);plan.road_cache_revision=streets.revision;}
    let mut obstacles=plan.road_cache.clone();
    let mut existing_count=0;let mut existing_area=0.;
    for p in plan.existing_footprints.iter().filter(|v|valid(v)).map(|v|poly(v)){let area=clip(&p).unsigned_area();if area>0.01{existing_count+=1;existing_area+=area;}obstacles.push(p);}
    plan.existing_count=existing_count;plan.existing_area=existing_area;
    plan.mobility_cache=mobility_metrics(&streets,boundary.as_ref());
    for s in &plan.structures{if s.kind!=PlanTool::Tunnel{obstacles.push(corridor(s.a,s.b,s.profile.total()/2.+1.));}}
    let asphalt=material(&mut a,[0.25,0.27,0.29],0.94);let paint=material(&mut a,[0.93,0.91,0.82],0.8);let green=material(&mut a,[0.33,0.48,0.26],0.97);
    let roof=material(&mut a,[0.34,0.35,0.37],0.9);let tree=material(&mut a,[0.19,0.37,0.17],0.95);let bark=material(&mut a,[0.30,0.23,0.16],0.95);let trunk=m.add(Cylinder::new(0.13,2.4));let crown=m.add(Sphere::new(1.));
    for raw in &plan.parking{let p=poly(raw);let net=subtract(clip(&p),&obstacles);for part in &net.0{flat(&mut c,&mut m,part,0.07,&asphalt);metrics.parking_area+=part.unsigned_area();
        grid(part,Vec2::new(2.7,16.),0.5,|lo,hi|{if !part.contains(&rect(lo,hi)){return}for z in [lo.y,hi.y-5.2]{let stall=rect(Vec2::new(lo.x,z),Vec2::new(hi.x,z+5.2));if part.contains(&stall){metrics.stalls+=1;box_at(&mut c,&mut m,&paint,Vec3::new(lo.x,0.10,z+2.6),Vec3::new(0.09,0.025,5.2));box_at(&mut c,&mut m,&paint,Vec3::new((lo.x+hi.x)/2.,0.10,z),Vec3::new(2.7,0.025,0.09));}}});
    }obstacles.push(p);}
    for s in &plan.structures{
        let d=s.b-s.a;let len=d.length();if len<1.{continue}let dir=d.normalize_or_zero();let n=Vec2::new(-dir.y,dir.x);let width=s.profile.total();let sign=if s.kind==PlanTool::Tunnel{-1.}else{1.};let ramp=(1.5*s.height/(s.grade/100.).max(0.01)).min(len*0.45);let h=|t:f32|ramp_height(t,len,ramp,sign*s.height);
        if s.kind==PlanTool::Tunnel{
            metrics.tunnel+=clipped_length(s.a,s.b,boundary.as_ref());
            // Underground physical alignment with a schematic surface overlay. Terrain portals are not excavated.
            let steps=(len/if streets.quality==0{10.}else if streets.quality==1{5.}else{3.}).ceil().clamp(2.,200.) as usize;
            spawn_section(&mut c,&mut m,&asphalt,s.a,dir,len,steps,0.,width,-0.35,0.,h);
            if plan.show_tunnels{
                let rot=Quat::from_rotation_y(dir.x.atan2(dir.y));
                for (i,p) in [s.a,s.b].into_iter().enumerate(){let v=if i==0{dir}else{-dir};let q=p+v*1.5;
                    c.spawn((PlanMesh,Mesh3d(m.add(Cuboid::new(width,0.35,2.))),MeshMaterial3d(roof.clone()),Transform::from_xyz(q.x,2.7,q.y).with_rotation(rot)));
                    for side in [-1.,1.]{let q=q+n*side*(width/2.);c.spawn((PlanMesh,Mesh3d(m.add(Cuboid::new(0.35,2.7,2.))),MeshMaterial3d(roof.clone()),Transform::from_xyz(q.x,1.35,q.y).with_rotation(rot)));}
                }
                let mid=(s.a+s.b)/2.;let mat=a.add(StandardMaterial{base_color:Color::srgba(0.17,0.62,0.90,0.50),alpha_mode:AlphaMode::Blend,unlit:true,..default()});c.spawn((PlanMesh,Mesh3d(m.add(Cuboid::new(width,0.025,len))),MeshMaterial3d(mat),Transform::from_xyz(mid.x,0.22,mid.y).with_rotation(rot)));
            }
            // Protect entrance/exit corridors from generated buildings, not the entire underground route.
            for (p,q) in [(s.a,s.a+dir*ramp.min(len*0.45)),(s.b,s.b-dir*ramp.min(len*0.4))]{obstacles.push(corridor(p,q,width/2.+1.));}
            continue
        }
        metrics.elevated+=clipped_length(s.a,s.b,boundary.as_ref());let steps=(len/if streets.quality==0{5.}else if streets.quality==1{2.5}else{1.25}).ceil().clamp(16.,400.) as usize;
        let top=|t:f32|h(t)+0.12;
        spawn_section(&mut c,&mut m,&roof,s.a,dir,len,steps,0.,width,-s.deck,0.,top);
        let core=s.profile.core()/2.;let p=&s.profile;
        spawn_section(&mut c,&mut m,&asphalt,s.a,dir,len,steps,0.,core*2.,0.,0.07,top);
        for side in [-1.,1.]{
            let mut edge=core;
            for (band,mat,elev) in [(p.parking,&asphalt,0.07),(p.bike,&paint,0.10),(p.green,&green,0.12),(p.sidewalk,&roof,0.18)]{if band>0.01{spawn_section(&mut c,&mut m,mat,s.a,dir,len,steps,side*(edge+band/2.),band,0.,elev,top);edge+=band;}}
            if s.railing{spawn_section(&mut c,&mut m,&roof,s.a,dir,len,steps,side*(width/2.-0.16),0.25,0.12,1.0,top);}
            if p.rail>0{for rail in [-0.7175,0.7175]{let o=side*p.rail_width()/4.+rail;spawn_section(&mut c,&mut m,&roof,s.a,dir,len,steps,o,0.08,0.07,0.15,top);}}
        }
        let mut t=3.;while t+2.<len-3.{for lane in 1..p.lanes{let o=lane as f32*p.lane_width-p.lanes as f32*p.lane_width/2.;if p.rail>0&&o.abs()<p.rail_width()/2.{continue}spawn_section(&mut c,&mut m,&paint,s.a+dir*t,dir,2.,2,o,0.11,0.071,0.084,|x|top(t+x));}t+=7.;}
        let spacing=s.span.max(6.);let mut t=spacing;while t<len-spacing/2.{let q=s.a+dir*t;let height=h(t)+0.12-s.deck;if height>1.{box_at(&mut c,&mut m,&roof,Vec3::new(q.x,height/2.,q.y),Vec3::new(s.pier_width,height,s.pier_width));}t+=spacing;}
        if s.style==1&&streets.quality>0{
            // Cable-stayed or truss-style conceptual superstructure.
            let tower_t=len/2.;let q=s.a+dir*tower_t;let base=h(tower_t)+0.12;let top=Vec3::new(q.x,base+if s.style==1{12.}else{6.},q.y);
            box_at(&mut c,&mut m,&roof,Vec3::new(q.x,(top.y+base)/2.,q.y),Vec3::new(0.8,top.y-base,0.8));
            for f in [0.20,0.32,0.68,0.80]{let t=len*f;let p=s.a+dir*t;let end=Vec3::new(p.x,h(t)+0.12,p.y);let v=top-end;c.spawn((PlanMesh,Mesh3d(m.add(Cuboid::new(0.12,0.12,v.length()))),MeshMaterial3d(roof.clone()),Transform::from_translation((top+end)/2.).with_rotation(Quat::from_rotation_arc(Vec3::Z,v.normalize_or_zero()))));}
        }
        if s.style==2&&streets.quality>0{
            // Two side trusses with alternating diagonal members and top chords.
            let cells=(len/12.).ceil().clamp(2.,80.) as usize;
            for side in [-1.,1.]{
                let edge=n*side*(width/2.-0.25);
                let pt=|t:f32,top:bool|{let p=s.a+dir*t+edge;Vec3::new(p.x,h(t)+0.12+if top{4.5}else{0.25},p.y)};
                for i in 0..cells{let t0=len*i as f32/cells as f32;let t1=len*(i+1) as f32/cells as f32;for (a0,b0) in [(pt(t0,true),pt(t1,true)),(pt(t0,false),pt(t0,true)),(pt(t0,i%2==0),pt(t1,i%2!=0))]{let v=b0-a0;c.spawn((PlanMesh,Mesh3d(m.add(Cuboid::new(0.22,0.22,v.length()))),MeshMaterial3d(roof.clone()),Transform::from_translation((a0+b0)/2.).with_rotation(Quat::from_rotation_arc(Vec3::Z,v.normalize_or_zero()))));}}
            }
        }
        obstacles.push(corridor(s.a,s.b,width/2.+1.));
    }
    for stop in &plan.stops{
        let Some((q,dir))=stop_location(stop.p,stop.mode,&streets)else{continue};if boundary.as_ref().is_none_or(|b|b.contains(&geo::Point::new(q.x as f64,q.y as f64))){metrics.stops+=1;}
        let half=match stop.mode{0=>5.,1=>9.,2=>15.,_=>24.};let n=Vec2::new(-dir.y,dir.x);let platform=poly(&[q-dir*half-n*1.5,q+dir*half-n*1.5,q+dir*half+n*1.5,q-dir*half+n*1.5]);flat(&mut c,&mut m,&platform,0.18,&paint);
        if streets.quality>0&&stop.shelter{for x in [-3.5,3.5]{let p=q+dir*x+n*0.9;box_at(&mut c,&mut m,&roof,Vec3::new(p.x,1.45,p.y),Vec3::new(0.12,2.9,0.12));}c.spawn((PlanMesh,Mesh3d(m.add(Cuboid::new(2.,0.16,8.))),MeshMaterial3d(roof.clone()),Transform::from_xyz(q.x,2.9,q.y).with_rotation(Quat::from_rotation_y(dir.x.atan2(dir.y)))));}
        let pole=q-dir*(half-1.);box_at(&mut c,&mut m,&paint,Vec3::new(pole.x,1.3,pole.y),Vec3::new(0.12,2.6,0.12));
        obstacles.push(platform);
    }
    for z in &plan.zones{
        let p=poly(&z.poly);let spec=&z.spec;let mut zm=ZoneMetrics{gross:clip(&p).unsigned_area(),..default()};let net=subtract(clip(&p),&obstacles);zm.net=net.unsigned_area();let color=match spec.use_type{LandUse::Residential=>[0.59,0.67,0.52],LandUse::Mixed=>[0.75,0.66,0.48],LandUse::Commercial=>[0.53,0.65,0.76],LandUse::Industrial=>[0.63,0.58,0.66],LandUse::Park=>[0.41,0.61,0.35],LandUse::Public=>[0.72,0.55,0.48]};let zone_mat=material(&mut a,color,0.97);let walls=material(&mut a,[0.76,0.72,0.65],0.82);
        let mut wall_batch=BoxBatch::default();let mut roof_batch=BoxBatch::default();let mut glass_batch=BoxBatch::default();let glass=material(&mut a,[0.25,0.36,0.43],0.24);
        let target=zm.gross*spec.far as f64;let max_foot=zm.net*(spec.coverage.min(1.-spec.green)) as f64;let target_green=zm.net*spec.green as f64;
        for part in &net.0{
            if plan.show_zones{flat(&mut c,&mut m,part,0.025,&zone_mat);}
            // Allocate an actual contiguous green polygon by clipping a strip to the developable land.
            let part_area=part.unsigned_area();
            let wanted=if spec.use_type==LandUse::Park{part_area}else{(target_green-zm.green).max(0.).min(part_area)};
            let mut available=MultiPolygon(vec![part.clone()]);
            if wanted>0.1{
                let greens=if wanted>=part_area-0.1{available.clone()}else if let Some((lo,hi))=bounds(part){
                    let mut l=lo.x;let mut r=hi.x;
                    for _ in 0..20{let mid=(l+r)/2.;let clip=rect(lo-Vec2::splat(1.),Vec2::new(mid,hi.y+1.));let a=available.intersection(&MultiPolygon(vec![clip])).unsigned_area();if a<wanted{l=mid}else{r=mid}}
                    available.intersection(&MultiPolygon(vec![rect(lo-Vec2::splat(1.),Vec2::new((l+r)/2.,hi.y+1.))]))
                }else{MultiPolygon(vec![])};
                zm.green+=greens.unsigned_area();
                for patch in &greens.0{
                    flat(&mut c,&mut m,patch,0.055,&green);
                    if streets.quality>0{grid(patch,Vec2::splat(spec.tree_spacing.max(4.)),0.5,|a0,b|{let q=(a0+b)/2.;if !patch.contains(&geo::Point::new(q.x as f64,q.y as f64)){return}let pos=Vec3::new(q.x,0.,q.y);c.spawn((PlanMesh,Mesh3d(trunk.clone()),MeshMaterial3d(bark.clone()),Transform::from_translation(pos+Vec3::Y*1.2)));c.spawn((PlanMesh,Mesh3d(crown.clone()),MeshMaterial3d(tree.clone()),Transform::from_translation(pos+Vec3::Y*3.2).with_scale(Vec3::new(1.8,2.3,1.8))));});}
                }
                available=available.difference(&greens);
            }
            if spec.use_type==LandUse::Park{continue}
            // A connected orthogonal access grid for each admissible component. Clip it before placing footprints.
            let step=spec.lot.max(12.);let module=(step*3.4).max(52.);let fw=spec.fire_width.clamp(4.,8.);
            let mut candidates=vec![];
            for component in available.0.clone(){
                let Some((lo,hi))=bounds(&component)else{continue};if (hi-lo).min_element()<2.{continue}let mut strips=MultiPolygon(vec![]);
                let size=hi-lo;
                // Narrow sites receive an access lane along one edge rather than a cross that consumes every lot.
                if size.min_element()<module{
                    let lane=if size.x<size.y{rect(lo-Vec2::splat(1.),Vec2::new(lo.x+fw,hi.y+1.))}else{rect(lo-Vec2::splat(1.),Vec2::new(hi.x+1.,lo.y+fw))};
                    strips=MultiPolygon(vec![lane]);
                }else{
                    let nx=(size.x/module).floor().max(1.) as usize;let ny=(size.y/module).floor().max(1.) as usize;
                    for k in 1..=nx{let x=lo.x+size.x*k as f32/(nx+1) as f32;strips=strips.union(&MultiPolygon(vec![rect(Vec2::new(x-fw/2.,lo.y-1.),Vec2::new(x+fw/2.,hi.y+1.))]));}
                    for k in 1..=ny{let y=lo.y+size.y*k as f32/(ny+1) as f32;strips=strips.union(&MultiPolygon(vec![rect(Vec2::new(lo.x-1.,y-fw/2.),Vec2::new(hi.x+1.,y+fw/2.))]));}
                }
                let access=MultiPolygon(vec![component.clone()]).intersection(&strips);
                // Keep the largest connected internal access component.
                let access=access.0.into_iter().max_by(|a,b|a.unsigned_area().total_cmp(&b.unsigned_area()));
                let buildable=if let Some(access)=access{zm.fire_area+=access.unsigned_area();flat(&mut c,&mut m,&access,0.085,&asphalt);MultiPolygon(vec![component]).difference(&MultiPolygon(vec![access]))}else{MultiPolygon(vec![component])};
                for block in &buildable.0{let Some((lo,hi))=bounds(block)else{continue};let size=hi-lo;let mrg=spec.setback.max(1.);let inner_lo=lo+Vec2::splat(mrg);let inner_hi=hi-Vec2::splat(mrg);
                    if (inner_hi-inner_lo).min_element()<4.{continue}
                    if spec.morphology==Morphology::Perimeter&&size.min_element()>22.{
                        let depth=(step*0.6).clamp(7.,15.).min((size.min_element()-2.*mrg-8.)/2.);
                        let gap=fw.max(4.);let mid=(inner_lo+inner_hi)/2.;
                        for (a,b) in [(inner_lo,Vec2::new(mid.x-gap/2.,inner_lo.y+depth)),(Vec2::new(mid.x+gap/2.,inner_lo.y),Vec2::new(inner_hi.x,inner_lo.y+depth)),(Vec2::new(inner_lo.x,inner_hi.y-depth),inner_hi),(Vec2::new(inner_lo.x,inner_lo.y+depth+1.),Vec2::new(inner_lo.x+depth,inner_hi.y-depth-1.)),(Vec2::new(inner_hi.x-depth,inner_lo.y+depth+1.),Vec2::new(inner_hi.x,inner_hi.y-depth-1.))]{if (b-a).min_element()>=4.{let p=rect(a,b);if block.contains(&p){candidates.push((a,b));}}}
                    }else{
                        let desired_cell=match spec.morphology{Morphology::Corridor=>Vec2::new(step*2.0,step*0.85),Morphology::Cluster=>Vec2::splat(step*2.0),_=>Vec2::splat(step)};let cell=desired_cell.min(size-Vec2::splat(0.01));if cell.min_element()<4.+2.*mrg{continue}
                        let mut k=0_u32;grid(block,cell,0.,|a,b|{k+=1;let r=spec.seed.wrapping_add(k.wrapping_mul(2654435761));let u=((r>>8)&255) as f32/255.;let v=((r>>16)&255) as f32/255.;
                            if spec.morphology==Morphology::Cluster{let mid=(a+b)/2.;let width=(cell.x*0.28).max(4.);for sx in [-1.,1.]{for sy in [-1.,1.]{let center=mid+Vec2::new(sx,sy)*cell.x*0.24;let a=center-Vec2::splat(width/2.);let b=center+Vec2::splat(width/2.);if block.contains(&rect(a-Vec2::splat(mrg),b+Vec2::splat(mrg))){candidates.push((a,b));}}}return;}
                            let (a,b)=match spec.morphology{Morphology::Point=>{let center=(a+b)/2.;let half=(cell.min_element()*0.22).min((cell.min_element()-2.*mrg)/2.);(center-Vec2::splat(half),center+Vec2::splat(half))},Morphology::Random=>{let shrink=Vec2::new(mrg+u*2.,mrg+v*2.);let shift=Vec2::new((u-0.5)*mrg,(v-0.5)*mrg);(a+shrink+shift,b-shrink+shift)},Morphology::Cluster=>unreachable!(),_ =>(a+Vec2::splat(mrg),b-Vec2::splat(mrg))};
                            if (b-a).min_element()>=4.&&block.contains(&rect(a-Vec2::splat(mrg),b+Vec2::splat(mrg))){candidates.push((a,b));}
                        });
                    }
                }
            }
            // Distribute the target floor area over footprints instead of filling the first lots to maximum height.
            let mut chosen=vec![];let mut footprint=zm.footprint;
            for (a0,b) in candidates{let area=rect(a0,b).unsigned_area();if footprint+area<=max_foot&&area<=target-zm.floor{footprint+=area;chosen.push((a0,b,area));}}
            let sum_area:f64=chosen.iter().map(|x|x.2).sum();let desired=((target-zm.floor)/sum_area.max(1.)).floor().max(1.);
            let max_floors=(f64::from(spec.height)/f64::from(spec.floor)).floor();
            for (a0,b,area) in chosen{let floors=((target-zm.floor)/area).floor().min(max_floors).min(desired);if floors<1.{continue}
                let h=floors as f32*spec.floor;let mid=(a0+b)/2.;let sz=b-a0;
                wall_batch.add(Vec3::new(mid.x,(h-0.24)/2.,mid.y),Vec3::new(sz.x,h-0.24,sz.y));roof_batch.add(Vec3::new(mid.x,h-0.12,mid.y),Vec3::new(sz.x,0.24,sz.y));
                if streets.quality==2{for level in 0..(floors as u32).min(20){let y=(level as f32+0.55)*spec.floor;for side in [-1.,1.]{glass_batch.add(Vec3::new(mid.x,y,mid.y+side*(sz.y/2.+0.015)),Vec3::new(sz.x*0.80,spec.floor*0.42,0.03));glass_batch.add(Vec3::new(mid.x+side*(sz.x/2.+0.015),y,mid.y),Vec3::new(0.03,spec.floor*0.42,sz.y*0.80));}}}
                zm.footprint+=area;zm.floor+=area*floors;zm.buildings+=1;
            }
        }
        wall_batch.spawn(&mut c,&mut m,walls);roof_batch.spawn(&mut c,&mut m,roof.clone());glass_batch.spawn(&mut c,&mut m,glass);
        obstacles.push(p);metrics.zones.push(zm);
    }plan.metrics=metrics;
}
pub fn tools_ui(ui:&mut egui::Ui,plan:&mut Planning,streets:&mut StreetEditor){
    let items:&[(PlanTool,&str)]=match plan.workspace{
        0=>&[(PlanTool::Stop,"Transit stop"),(PlanTool::Parking,"Surface parking")],
        1=>&[(PlanTool::Bridge,"Bridge"),(PlanTool::Viaduct,"Viaduct"),(PlanTool::Tunnel,"Tunnel"),(PlanTool::Select,"Inspect structure")],
        2=>&[(PlanTool::Zone,"Draw zone"),(PlanTool::Select,"Inspect zone"),(PlanTool::Parking,"Surface parking")],
        _=>&[(PlanTool::Boundary,"Project boundary"),(PlanTool::Select,"Inspect object")],
    };
    for &(t,name) in items{if ui.selectable_label(plan.tool==t,name).clicked(){plan.set_tool(t);streets.draft.clear();}}
    if plan.tool!=PlanTool::None{ui.small(match plan.tool{PlanTool::Zone|PlanTool::Parking|PlanTool::Boundary=>"Click polygon vertices. Enter to finish.",PlanTool::Select|PlanTool::Vertex=>"Select or edit any design object.",PlanTool::Stop=>"Click beside a transit corridor.",_=>"Click start and end. Adjust structure in inspector."});}
}
fn bridge_controls(ui:&mut egui::Ui,s:&mut Structure)->bool{
    let mut dirty=false;
    dirty|=ui.add(egui::Slider::new(&mut s.height,3.0..=45.).suffix(" m").text("Height / depth")).changed();
    dirty|=ui.add(egui::Slider::new(&mut s.grade,2.0..=12.).suffix("%").text("Design ramp grade")).changed();
    if s.kind!=PlanTool::Tunnel{
        dirty|=ui.add(egui::Slider::new(&mut s.span,6.0..=80.).suffix(" m").text("Pier spacing")).changed();
        dirty|=ui.add(egui::Slider::new(&mut s.pier_width,0.5..=5.).suffix(" m").text("Pier width")).changed();
        dirty|=ui.add(egui::Slider::new(&mut s.deck,0.3..=3.).suffix(" m").text("Deck thickness")).changed();
        dirty|=ui.checkbox(&mut s.railing,"Safety barriers").changed();
        let style=s.style;egui::ComboBox::from_id_salt("bridge_style").selected_text(["Girder","Cable stayed","Truss concept"][s.style as usize]).show_ui(ui,|ui|{for (i,label) in ["Girder","Cable stayed","Truss concept"].into_iter().enumerate(){ui.selectable_value(&mut s.style,i as u8,label);}});dirty|=style!=s.style;
    }
    let len=s.a.distance(s.b);if len>1.{let actual=(1.5*s.height/(1.5*s.height/(s.grade/100.).max(0.01)).min(len*0.45))*100.;ui.label(format!("Length {len:.1} m · ramp {actual:.1}%"));if actual>s.grade+0.1{ui.colored_label(egui::Color32::DARK_RED,"Span too short for requested slope.");}}
    ui.collapsing("Cross-section",|ui|{dirty|=super::editor::profile_ui(ui,&mut s.profile);});
    dirty
}
fn stop_controls(ui:&mut egui::Ui,mode:&mut u8)->bool{let prev=*mode;egui::ComboBox::from_id_salt("stop_mode").selected_text(["Bus","BRT","Light rail","Rail"][*mode as usize]).show_ui(ui,|ui|{for (i,label) in ["Bus","BRT","Light rail","Rail"].into_iter().enumerate(){ui.selectable_value(mode,i as u8,label);}});prev!=*mode}
fn spec_ui(ui:&mut egui::Ui,p:&mut ZoneSpec)->bool{
    let mut change=false;let mut kind=p.use_type;egui::ComboBox::from_id_salt("land_use").selected_text(kind.name()).show_ui(ui,|ui|{for k in [LandUse::Residential,LandUse::Mixed,LandUse::Commercial,LandUse::Industrial,LandUse::Park,LandUse::Public]{ui.selectable_value(&mut kind,k,k.name());}});if kind!=p.use_type{*p=ZoneSpec::preset(kind);change=true;}
    let before=p.morphology;egui::ComboBox::from_id_salt("morphology").selected_text(p.morphology.name()).show_ui(ui,|ui|{for m in [Morphology::Perimeter,Morphology::Random,Morphology::Point,Morphology::Corridor,Morphology::Cluster]{ui.selectable_value(&mut p.morphology,m,m.name());}});change|=before!=p.morphology;
    change|=ui.add(egui::Slider::new(&mut p.fire_width,4.0..=8.).suffix(" m").text("Fire access width")).changed();
    if p.morphology==Morphology::Random{change|=ui.add(egui::DragValue::new(&mut p.seed).prefix("Seed ")).changed();}
    change|=ui.add(egui::Slider::new(&mut p.far,0.0..=8.).text("Target FAR")).changed();change|=ui.add(egui::Slider::new(&mut p.height,3.2..=90.).suffix(" m").text("Maximum height")).changed();change|=ui.add(egui::Slider::new(&mut p.floor,2.8..=4.5).suffix(" m").text("Floor height")).changed();change|=ui.add(egui::Slider::new(&mut p.setback,0.0..=10.).suffix(" m").text("Lot setback")).changed();change|=ui.add(egui::Slider::new(&mut p.coverage,0.0..=0.9).text("Max coverage")).changed();change|=ui.add(egui::Slider::new(&mut p.green,0.0..=1.).text("Green share")).changed();change|=ui.add(egui::Slider::new(&mut p.lot,8.0..=40.).suffix(" m").text("Lot module")).changed();change|=ui.add(egui::Slider::new(&mut p.tree_spacing,4.0..=16.).suffix(" m").text("Tree spacing")).changed();change
}
fn object_list(ui:&mut egui::Ui,plan:&mut Planning,streets:&StreetEditor){
    ui.collapsing("Scene objects",|ui|{egui::ScrollArea::vertical().max_height(190.).show(ui,|ui|{
        let mut pick=None;
        if !plan.boundary.is_empty()&&ui.button("Project boundary").clicked(){pick=Some(Pick::Boundary);}
        for (i,s) in plan.structures.iter().enumerate(){if ui.button(format!("{} {}",match s.kind{PlanTool::Bridge=>"Bridge",PlanTool::Viaduct=>"Viaduct",_=>"Tunnel"},i+1)).clicked(){pick=Some(Pick::Structure(i));}}
        for (i,z) in plan.zones.iter().enumerate(){if ui.button(format!("Zone {} · {}",i+1,z.spec.use_type.name())).clicked(){pick=Some(Pick::Zone(i));}}
        for i in 0..plan.parking.len(){if ui.button(format!("Parking {}",i+1)).clicked(){pick=Some(Pick::Parking(i));}}
        for i in 0..plan.stops.len(){if ui.button(format!("Stop {}",i+1)).clicked(){pick=Some(Pick::Stop(i));}}
        for (i,s) in streets.streets.iter().enumerate(){if ui.button(format!("{} · {}",i+1,s.name)).clicked(){pick=Some(Pick::Street(i));}}
        if let Some(p)=pick{plan.selected=Some(p);plan.drag=None;}
    });});
}
pub fn inspector_ui(ui:&mut egui::Ui,plan:&mut Planning,streets:&mut StreetEditor){
    match plan.tool{
        PlanTool::Boundary=>{ui.heading("Project boundary");ui.label("Define the analysis and generation extent. Enter to close polygon.");if valid(&plan.boundary){ui.label(format!("{:.2} ha",poly(&plan.boundary).unsigned_area()/10000.));if ui.button("Clear boundary").clicked(){plan.boundary.clear();plan.dirty=true;}}},
        PlanTool::Stop=>{ui.heading("Transit stop");stop_controls(ui,&mut plan.stop_mode);ui.small("Click near the desired platform location.");},
        PlanTool::Zone=>{ui.heading("New zone");spec_ui(ui,&mut plan.spec);ui.small("Roads, buildings and access lanes are excluded from footprints.");},
        PlanTool::Parking=>{ui.heading("Surface parking");ui.label("Draw a boundary. Generates stalls and aisle modules.");},
        PlanTool::Bridge|PlanTool::Viaduct|PlanTool::Tunnel=>{
            ui.heading("New structure");let mut s=Structure{a:Vec2::ZERO,b:Vec2::ZERO,height:plan.height,kind:plan.tool,profile:streets.default_profile.clone(),span:plan.bridge_span,pier_width:plan.bridge_pier,deck:plan.bridge_deck,grade:plan.bridge_grade,railing:plan.bridge_railing,style:plan.bridge_style};
            if bridge_controls(ui,&mut s){plan.height=s.height;plan.bridge_span=s.span;plan.bridge_pier=s.pier_width;plan.bridge_deck=s.deck;plan.bridge_grade=s.grade;plan.bridge_railing=s.railing;plan.bridge_style=s.style;streets.default_profile=s.profile;}
        },
        PlanTool::Select|PlanTool::Vertex=>{ui.heading("Object inspector");object_list(ui,plan,streets);match plan.selected{
            Some(Pick::Zone(i))=>{if spec_ui(ui,&mut plan.zones[i].spec){plan.dirty=true;}if let Some(m)=plan.metrics.zones.get(i){ui.separator();ui.label(format!("Gross {:.0} m² · net {:.0} m²",m.gross,m.net));ui.label(format!("FAR {:.2} / {:.2} · {} buildings",m.floor/m.gross.max(1.),plan.zones[i].spec.far,m.buildings));ui.label(format!("Green {:.0} m² · access {:.0} m²",m.green,m.fire_area));}},
            Some(Pick::Structure(i))=>{if bridge_controls(ui,&mut plan.structures[i]){plan.dirty=true;}ui.collapsing("Endpoints",|ui|{let s=&mut plan.structures[i];let mut changed=false;for (label,v) in [("Start X",&mut s.a.x),("Start Y",&mut s.a.y),("End X",&mut s.b.x),("End Y",&mut s.b.y)]{ui.horizontal(|ui|{ui.label(label);changed|=ui.add(egui::DragValue::new(v).speed(0.5)).changed();});}if changed{plan.dirty=true;}});},
            Some(Pick::Stop(i))=>{let s=&mut plan.stops[i];let mut mode=s.mode;let changed=stop_controls(ui,&mut mode);if changed{if let Some((q,_))=stop_location(s.p,mode,streets){s.mode=mode;s.p=q;plan.dirty=true;}else{plan.notice="No compatible corridor at this stop".into();}}if ui.checkbox(&mut s.shelter,"Shelter").changed(){plan.dirty=true;}},
            Some(Pick::Street(i))=>{if let Some(street)=streets.streets.get(i){ui.label(&street.name);let mut p=street.profile.clone();ui.label(format!("{:.2} m right-of-way",p.total()));if super::editor::profile_ui(ui,&mut p){if !streets.profile_drag{streets.checkpoint();}streets.profile_drag=ui.input(|i|i.pointer.any_down());streets.streets[i].profile=p;streets.dirty=true;}if !ui.input(|i|i.pointer.any_down()){streets.profile_drag=false;}}},Some(Pick::Boundary)=>{ui.label(format!("Project area {:.2} ha",poly(&plan.boundary).unsigned_area()/10000.));},Some(Pick::Parking(i))=>{ui.label(format!("Parking polygon: {:.0} m²",poly(&plan.parking[i]).unsigned_area()));},None=>{ui.label("Select a zone, car park, stop or structure.");}}
            if plan.selected.is_some(){ui.horizontal(|ui|{if ui.selectable_label(plan.tool==PlanTool::Vertex,"Edit vertices").clicked(){plan.set_tool(PlanTool::Vertex);}if ui.selectable_label(plan.tool==PlanTool::Select,"Properties").clicked(){plan.set_tool(PlanTool::Select);}});}
            if ui.add_enabled(plan.selected.is_some(),egui::Button::new("Delete object")).clicked(){plan.delete(streets);}},
        _=>{}
    }
    ui.separator();if ui.checkbox(&mut plan.show_zones,"Show zoning surfaces").changed(){plan.dirty=true;}if ui.checkbox(&mut plan.show_tunnels,"Show tunnel overlay").changed(){plan.dirty=true;}ui.small(&plan.notice);
}
fn clipped_length(a:Vec2,b:Vec2,region:Option<&Polygon<f64>>)->f32{
    let len=a.distance(b);let Some(region)=region else{return len};if len<0.0001{return 0.}
    let mut ts=vec![0_f32,1_f32];
    for ring in std::iter::once(region.exterior()).chain(region.interiors().iter()){
        for w in ring.0.windows(2){let c=Vec2::new(w[0].x as f32,w[0].y as f32);let d=Vec2::new(w[1].x as f32,w[1].y as f32);if let Some((t,_))=super::streets::crossing(a,b,c,d){ts.push(t);}}
    }ts.sort_by(f32::total_cmp);ts.dedup_by(|a,b|(*a-*b).abs()<0.00001);
    ts.windows(2).filter(|w|{let q=a.lerp(b,(w[0]+w[1])/2.);region.intersects(&geo::Point::new(q.x as f64,q.y as f64))}).map(|w|(w[1]-w[0])*len).sum()
}
fn mobility_metrics(streets:&StreetEditor,boundary:Option<&Polygon<f64>>)->[f64;12]{
    let(mut len,mut lane,mut bus,mut brt,mut bike,mut lrt,mut rail,mut walk,mut parking,mut green,mut area,mut lights)=(0_f64,0_f64,0_f64,0_f64,0_f64,0_f64,0_f64,0_f64,0_f64,0_f64,0_f64,0_f64);
            for s in &streets.streets{let l=s.points.windows(2).map(|w|clipped_length(w[0],w[1],boundary) as f64).sum::<f64>();let p=&s.profile;len+=l;lane+=l*p.lanes as f64;if p.brt{brt+=l*2.}else if p.bus{bus+=l*2.}if p.bike>0.{bike+=l*2.}if p.rail==1{lrt+=l;}if p.rail==2{rail+=l;}walk+=l*p.sidewalk as f64*2.;parking+=l*p.parking as f64*2.;green+=l*p.green as f64*2.;area+=l*p.total() as f64;if p.lamps{lights+=l/p.lamp_spacing as f64;}}
    [len,lane,bus,brt,bike,lrt,rail,walk,parking,green,area,lights]
}
fn chart(ui:&mut egui::Ui,rows:&[(&str,f64)],unit:&str){
    let max=rows.iter().map(|x|x.1).fold(0_f64,f64::max).max(0.001);
    for &(name,val) in rows{ui.horizontal(|ui|{ui.label(name);ui.with_layout(egui::Layout::right_to_left(egui::Align::Center),|ui|{ui.monospace(format!("{val:.2} {unit}"));});});ui.add(egui::ProgressBar::new((val/max) as f32).desired_width(ui.available_width())).on_hover_text(format!("{name}: {val:.3} {unit}"));}
}
pub fn statistics(ctx:&egui::Context,plan:&mut Planning,streets:&StreetEditor){
    let mut open=plan.stats_open;if !open{return}let boundary=if valid(&plan.boundary){Some(poly(&plan.boundary))}else{None};
    egui::Window::new("Urban analytics").open(&mut open).default_width(510.).show(ctx,|ui|{
        if let Some(b)=&boundary{ui.heading(format!("{:.2} ha · Project boundary",b.unsigned_area()/10000.));}else{ui.heading("Entire scene");ui.small("Draw Project boundary to scope analytics.");}
        ui.horizontal(|ui|{ui.selectable_value(&mut plan.stats_tab,0,"Mobility");ui.selectable_value(&mut plan.stats_tab,1,"Land use");});
        ui.separator();egui::ScrollArea::vertical().max_height(560.).show(ui,|ui|{
        if plan.stats_tab==0{
            let [len,lane,bus,brt,bike,lrt,rail,walk,parking,green,area,lights]=plan.mobility_cache;
            let junctions=streets.junctions_inside(boundary.as_ref());
            ui.heading(format!("{:.2} km",len/1000.));ui.label(format!("{junctions} junctions · {} stops · {lights:.0} estimated lamps",plan.metrics.stops));ui.label(format!("{:.2} ha gross right-of-way",area/10000.));
            if let Some(b)=&boundary{ui.label(format!("{:.2} km/km² centerline density",len*1000./b.unsigned_area().max(1.)));}
            ui.separator();ui.strong("Network length");chart(ui,&[("General lanes",lane/1000.),("Bus lanes",bus/1000.),("BRT lanes",brt/1000.),("Cycle lanes",bike/1000.),("Light rail corridor",lrt/1000.),("Rail corridor",rail/1000.)],"km");
            ui.separator();ui.strong("Street edge area");chart(ui,&[("Sidewalk",walk/10000.),("Parking",parking/10000.),("Planting",green/10000.)],"ha");ui.label(format!("Elevated {:.0} m · tunnel {:.0} m",plan.metrics.elevated,plan.metrics.tunnel));ui.small("Lane totals use lane-km; rail uses corridor-km. Areas are gross estimates; junction overlaps are not deducted.");
        }else{
            let choices=plan.metrics.zones.len();plan.stats_filter=plan.stats_filter.min(choices);
            egui::ComboBox::from_id_salt("zone_filter").selected_text(if plan.stats_filter==0{"All zones".into()}else{format!("Zone {}",plan.stats_filter)}).show_ui(ui,|ui|{ui.selectable_value(&mut plan.stats_filter,0,"All zones");for i in 1..=choices{ui.selectable_value(&mut plan.stats_filter,i,format!("Zone {i}"));}});
            let(mut gross,mut net,mut floor,mut green,mut footprint,mut fire)=(0_f64,0_f64,0_f64,0_f64,0_f64,0_f64);let mut buildings=0;
            for (i,z) in plan.metrics.zones.iter().enumerate(){if plan.stats_filter!=0&&plan.stats_filter!=i+1{continue}gross+=z.gross;net+=z.net;floor+=z.floor;green+=z.green;footprint+=z.footprint;fire+=z.fire_area;buildings+=z.buildings;}
            ui.heading(format!("{:.2} FAR",floor/gross.max(1.)));ui.label(format!("{buildings} buildings · {floor:.0} m² floor area"));chart(ui,&[("Building footprint",footprint/10000.),("Dedicated green",green/10000.),("Fire access",fire/10000.),("Other net area",(net-footprint-green-fire).max(0.)/10000.),("Excluded",(gross-net).max(0.)/10000.)],"ha");
            ui.separator();ui.label(format!("Existing buildings: {} footprints / {:.0} m²",plan.existing_count,plan.existing_area));ui.label(format!("Parking: {} stalls / {:.0} m²",plan.metrics.stalls,plan.metrics.parking_area));ui.small("Existing buildings and parking totals refer to the full project boundary, not the zone filter.");
            ui.separator();ui.strong("FAR by zone");for (i,m) in plan.metrics.zones.iter().enumerate(){if m.gross<=0.01{continue}let target=plan.zones[i].spec.far as f64;let actual=m.floor/m.gross;if ui.selectable_label(plan.stats_filter==i+1,format!("Zone {} · {}  {actual:.2} / {target:.2}",i+1,plan.zones[i].spec.use_type.name())).clicked(){plan.stats_filter=i+1;}ui.add(egui::ProgressBar::new((actual/target.max(0.01)).clamp(0.,1.) as f32).desired_width(ui.available_width())).on_hover_text("Achieved FAR / target FAR");}
        }});
    });plan.stats_open=open;
}
#[cfg(test)]mod tests{use super::*;
#[test]fn boundary_length(){let p=rect(Vec2::ZERO,Vec2::splat(100.));assert!((clipped_length(Vec2::new(-20.,50.),Vec2::new(120.,50.),Some(&p))-100.).abs()<0.001);}
#[test]fn concave_boundary_length(){let p=poly(&[Vec2::ZERO,Vec2::new(100.,0.),Vec2::new(100.,100.),Vec2::new(60.,100.),Vec2::new(60.,20.),Vec2::new(40.,20.),Vec2::new(40.,100.),Vec2::new(0.,100.)]);assert!((clipped_length(Vec2::new(-20.,50.),Vec2::new(120.,50.),Some(&p))-80.).abs()<0.001);}
#[test]fn building_batch(){let mut b=BoxBatch::default();b.add(Vec3::ZERO,Vec3::ONE);assert_eq!(b.positions.len(),24);assert_eq!(b.indices.len(),36);}
#[test]fn road_cut(){let zone=rect(Vec2::ZERO,Vec2::splat(100.));let road=corridor(Vec2::new(50.,-5.),Vec2::new(50.,105.),5.);let result=subtract(MultiPolygon(vec![zone]),&[road]);assert!((result.unsigned_area()-9000.).abs()<1.);}}
