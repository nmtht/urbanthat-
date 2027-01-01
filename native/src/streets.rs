use super::*;
#[path="roundabout.rs"]
mod roundabout;
#[path="contacts.rs"] pub(crate) mod contacts;
use bevy::window::PrimaryWindow;

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Profile {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub section: Option<CrossSection>,
    #[serde(default)]
    pub road_class: RoadClass,
    #[serde(default)]
    pub direction: Direction,
    #[serde(default)]
    pub speed_limit_kph: Option<u16>,
    pub lanes:u32, pub lane_width:f32, pub sidewalk:f32,
    pub parking:f32, pub green:f32, pub bus:bool, pub lamps:bool, pub radius:f32, pub lamp_spacing:f32,pub bike:f32,pub brt:bool,pub rail:u8,pub fire_access:bool,
}
impl Default for Profile {fn default()->Self{Self{section:None,road_class:RoadClass::default(),direction:Direction::default(),speed_limit_kph:None,lanes:2,lane_width:3.25,sidewalk:2.,parking:0.,green:0.,bus:false,lamps:true,radius:5.,lamp_spacing:20.,bike:0.,brt:false,rail:0,fire_access:false}}}
impl Profile {
    pub fn transit_width(&self)->f32{if self.brt{7.5}else if self.bus{6.5}else{0.}}
    pub fn rail_width(&self)->f32{match self.rail{1=>6.5,2=>8.,_=>0.}}
    pub fn core(&self)->f32{self.lanes as f32*self.lane_width+self.transit_width()+self.rail_width()}
    pub fn total(&self) -> f32 {
        let [min, max] = self.bounds();
        max - min
    }

    pub fn bounds(&self) -> [f32; 2] {
        self.section.as_ref().map_or_else(
            || {
                let half = self.core() * 0.5 + self.sidewalk + self.parking + self.green + self.bike;
                [-half, half]
            },
            CrossSection::bounds,
        )
    }

    pub fn carriageway_bounds(&self) -> [f32; 2] {
        self.section.as_ref().map_or_else(
            || { let half = self.core() * 0.5 + self.parking; [-half, half] },
            CrossSection::carriageway_bounds,
        )
    }

    pub fn band_count(&self, kind: BandKind) -> usize {
        self.section.as_ref().map_or_else(
            || match kind {
                BandKind::Travel => self.lanes as usize,
                BandKind::Bus if self.bus && !self.brt => 2,
                BandKind::Brt if self.brt => 2,
                BandKind::Tram if self.rail == 1 => 2,
                BandKind::Rail if self.rail == 2 => 2,
                BandKind::Sidewalk if self.sidewalk>0. => 2,
                BandKind::Parking if self.parking>0. => 2,
                BandKind::Planting if self.green>0. => 2,
                BandKind::Cycle if self.bike > 0.0 => 2,
                _ => 0,
            },
            |section| section.bands().filter(|band| band.kind == kind).count(),
        )
    }

    pub fn edge_width(&self, kind: BandKind) -> f32 {
        self.section.as_ref().map_or_else(
            || 2.0 * match kind {
                BandKind::Cycle => self.bike,
                BandKind::Sidewalk => self.sidewalk,
                BandKind::Parking => self.parking,
                BandKind::Planting => self.green,
                _ => 0.0,
            },
            |section| section.bands().filter(|band| band.kind == kind).map(|band| band.width).sum(),
        )
    }

    pub fn valid(&self) -> bool {
        self.rail <= 2 && self.speed_limit_kph.is_none_or(|speed| (1..=200).contains(&speed))
            && self.section.as_ref().is_none_or(CrossSection::valid)
    }

}
#[derive(Clone,Debug,PartialEq,serde::Serialize,serde::Deserialize)]
pub struct Street {#[serde(default,skip_serializing_if="Option::is_none")] pub source:Option<ObjectSource>,pub id:u64,pub points:Vec<Vec2>,pub profile:Profile,pub name:String,pub layer:i32}
#[derive(Clone,Copy,PartialEq,Eq,Default)]
pub enum Tool{#[default] Select,Line,Curve,Freehand,Vertex,Ramp}
#[derive(Resource)]
pub struct StreetEditor{
    snap_index:crate::street_spatial::Index,
    pub rings: Vec<RingRecord>,
    pub junction_edits: Vec<JunctionEdit>,
    last_junction_edits: Vec<JunctionEdit>,
    editable_junctions: Vec<Junction>,
    pub selected_junction: Option<Vec2>,
    junction_from:Option<ApproachKey>,
    unresolved_junction_edits: usize,
    pub streets:Vec<Street>,pub selected:Option<usize>,pub tool:Tool,pub draft:Vec<Vec2>,
    pub hover:Option<Vec2>,pub dirty:bool,pub default_profile:Profile,
    pub hour:f32,pub shown_hour:f32,pub ui_blocked:bool,pub keyboard_blocked:bool,
    pub undo:Vec<Vec<Street>>,pub redo:Vec<Vec<Street>>,
    drag_vertex:Option<usize>, pub profile_drag:bool,
    pub snap_enabled:bool,pub snap_radius:f32,pub snap_grid:bool,pub snap_ends:bool,pub snap_center:bool,pub snap_edges:bool,pub grid_step:f32,pub revision:u64,pub junction_count:usize,pub night_gain:f32,pub quality:u8,pub season:u8,pub ui_dragging:bool,pub snap_intersections:bool,pub snap_midpoints:bool,junction_points:Vec<Vec2>,last_geometry:Vec<Street>,pub approaches:Vec<(Vec2,Vec2,Profile)>,
}
impl Default for StreetEditor{fn default()->Self{Self{snap_index:default(),rings:vec![],junction_edits:vec![],last_junction_edits:vec![],editable_junctions:vec![],selected_junction:None,junction_from:None,unresolved_junction_edits:0,streets:vec![],selected:None,tool:Tool::Select,draft:vec![],hover:None,dirty:true,default_profile:Profile::default(),hour:13.,shown_hour:13.,ui_blocked:false,keyboard_blocked:false,undo:vec![],redo:vec![],drag_vertex:None,profile_drag:false,snap_enabled:true,snap_radius:3.,snap_grid:false,snap_ends:true,snap_center:true,snap_edges:true,grid_step:5.,revision:0,junction_count:0,night_gain:1.6,quality:2,season:1,ui_dragging:false,snap_intersections:true,snap_midpoints:false,junction_points:vec![],last_geometry:vec![],approaches:vec![]}}}
impl StreetEditor{
    pub fn replace(&mut self,streets:Vec<Street>){self.streets=streets;self.rings.clear();self.junction_edits.clear();self.editable_junctions.clear();self.selected_junction=None;self.selected=None;self.draft.clear();self.undo.clear();self.redo.clear();self.drag_vertex=None;self.dirty=true;}
    pub fn checkpoint(&mut self){}
    pub fn undo(&mut self){if let Some(prev)=self.undo.pop(){self.redo.push(std::mem::replace(&mut self.streets,prev));self.selected=None;self.draft.clear();self.drag_vertex=None;self.dirty=true;}}
    pub fn redo(&mut self){if let Some(next)=self.redo.pop(){self.undo.push(std::mem::replace(&mut self.streets,next));self.selected=None;self.draft.clear();self.drag_vertex=None;self.dirty=true;}}
    pub fn cancel_edit(&mut self){self.draft.clear();self.drag_vertex=None;self.selected_junction=None;self.junction_from=None;self.profile_drag=false;self.tool=Tool::Select;}
    pub fn set_tool(&mut self,tool:Tool){if self.tool!=tool{self.tool=tool;self.draft.clear();self.drag_vertex=None;}}
    pub fn delete(&mut self){if let Some(i)=self.selected.take(){self.checkpoint();self.streets.remove(i);self.draft.clear();self.drag_vertex=None;self.dirty=true;}}
    pub(crate) fn add(&mut self,points:Vec<Vec2>){self.add_with_profile(points,self.default_profile.clone());}
    fn add_with_profile(&mut self,mut points:Vec<Vec2>,profile:Profile){points.dedup_by(|a,b|a.distance(*b)<0.15);if points.len()<2{return}self.checkpoint();self.streets.push(Street{source:None,id:new_id(),points,profile,name:format!("Улица {}",self.streets.len()+1),layer:0});self.selected=Some(self.streets.len()-1);self.dirty=true;}
}
#[derive(Component)]pub struct StreetMesh;
#[derive(Component)]pub struct StreetLight;
#[derive(Component)]pub struct LampLens;

pub fn closest(p:Vec2,a:Vec2,b:Vec2)->Vec2{let d=b-a;a+d*((p-a).dot(d)/d.length_squared().max(0.00001)).clamp(0.,1.)}
impl StreetEditor{
    pub fn junctions_inside(&self,region:Option<&geo::Polygon<f64>>)->usize{
        use geo::Intersects;
        if let Some(p)=region{self.junction_points.iter().chain(self.rings.iter().map(|r|&r.center)).filter(|v|p.intersects(&geo::Point::new(v.x as f64,v.y as f64))).count()}else{self.junction_count}
    }
    pub fn snap_point(&self,p:Vec2,skip:Option<usize>,edges:bool)->Vec2{
        self.snap_candidate(p,skip,edges).0
    }
    pub(crate) fn snap_candidate(&self,p:Vec2,skip:Option<usize>,edges:bool)->(Vec2,f32){
        if !self.snap_enabled{return (p,0.)}let mut best=p;let mut distance=self.snap_radius;
        let mut offer=|q:Vec2,priority:f32|{let d=p.distance(q)*priority;if p.distance(q)<=self.snap_radius&&d<distance{best=q;distance=d;}};
        let indexed=self.snap_index.valid(self.revision,self.streets.len(),self.dirty);
        if self.snap_intersections{if indexed{for i in self.snap_index.junctions(p,self.snap_radius){offer(self.junction_points[i],0.65);}}else{for &q in &self.junction_points{offer(q,0.65);}}}
        if self.snap_grid{offer((p/self.grid_step).round()*self.grid_step,1.);}
        let candidates=if indexed{self.snap_index.roads(p,self.snap_radius)}else{(0..self.streets.len()).collect()};
        for i in candidates{let s=&self.streets[i];if Some(i)==skip||s.layer!=0{continue}
            if self.snap_ends{for &q in &s.points{offer(q,0.70);}}
            for w in s.points.windows(2){if self.snap_midpoints{offer((w[0]+w[1])*0.5,0.85);}if self.snap_center{offer(closest(p,w[0],w[1]),1.);}
                if edges&&self.snap_edges{let d=(w[1]-w[0]).normalize_or_zero();let n=normal(d);for side in s.profile.bounds(){offer(closest(p,w[0]+n*side,w[1]+n*side),0.9);}}
            }
        }(best,distance)
    }
}
fn select_candidates(p:Vec2,streets:&[Street],ids:impl Iterator<Item=usize>)->Option<usize>{
    ids.filter_map(|i| {let street=&streets[i];
        let [min, max] = street.profile.bounds();
        let distance = street.points.windows(2).filter_map(|points| {
            let axis = (points[1] - points[0]).normalize_or_zero();
            let delta = p - closest(p, points[0], points[1]);
            let n = normal(axis);
            let edge = delta.dot(n).clamp(min, max);
            ((delta - n * edge).length() < 2.0).then_some(delta.length())
        }).min_by(f32::total_cmp)?;
        Some((i, distance))
    }).min_by(|a, b| a.1.total_cmp(&b.1)).map(|(i, _)| i)
}
pub fn select(p:Vec2,streets:&[Street])->Option<usize>{select_candidates(p,streets,0..streets.len())}
impl StreetEditor{pub(crate) fn select_indexed(&self,p:Vec2)->Option<usize>{if self.snap_index.valid(self.revision,self.streets.len(),self.dirty){select_candidates(p,&self.streets,self.snap_index.roads(p,2.1).into_iter())}else{select(p,&self.streets)}}pub(crate) fn near_road_indices(&self,p:Vec2,r:f32)->Vec<usize>{if self.snap_index.valid(self.revision,self.streets.len(),self.dirty){self.snap_index.roads(p,r)}else{(0..self.streets.len()).collect()}}}
pub fn crossing(a:Vec2,b:Vec2,c:Vec2,d:Vec2)->Option<(f32,f32)>{
    let u=b-a;let v=d-c;let den=u.perp_dot(v);if den.abs()<0.00001{return None}
    let t=(c-a).perp_dot(v)/den;let s=(c-a).perp_dot(u)/den;
    if (-0.0001..=1.0001).contains(&t)&&(-0.0001..=1.0001).contains(&s){Some((t.clamp(0.,1.),s.clamp(0.,1.)))}else{None}
}
// Endpoint-to-segment contact with geometric tolerance, including nearly collinear joins.
pub fn junction_contact(a:Vec2,b:Vec2,c:Vec2,d:Vec2)->Option<(f32,f32)>{
    if let Some((u,v))=crossing(a,b,c,d){return Some((u,v))}
    let ab=b-a;let cd=d-c;
    let param=|p:Vec2,x:Vec2,v:Vec2|((p-x).dot(v)/v.length_squared().max(0.00001)).clamp(0.,1.);
    let mut best=None;let mut gap=0.35;
    for (p,u) in [(a,0.),(b,1.)]{let v=param(p,c,cd);let dist=p.distance(c+cd*v);if dist<gap{gap=dist;best=Some((u,v));}}
    for (p,v) in [(c,0.),(d,1.)]{let u=param(p,a,ab);let dist=p.distance(a+ab*u);if dist<gap{gap=dist;best=Some((u,v));}}
    best
}
pub(crate) fn quadratic(a:Vec2,mid:Vec2,b:Vec2)->Vec<Vec2>{
    let control=2.*mid-0.5*(a+b);let steps=((a.distance(control)+control.distance(b))/2.).ceil().clamp(8.,128.) as usize;
    (0..=steps).map(|i|{let t=i as f32/steps as f32; a*(1.-t).powi(2)+control*(2.*t*(1.-t))+b*t*t}).collect()
}
fn smooth(mut p:Vec<Vec2>)->Vec<Vec2>{
    for _ in 0..2{if p.len()<3{break}let mut q=vec![p[0]];for w in p.windows(2){q.push(w[0].lerp(w[1],0.25));q.push(w[0].lerp(w[1],0.75));}q.push(*p.last().unwrap());p=q;}p
}
fn ramp_profile() -> Profile {
    Profile {road_class:RoadClass::Access,direction:Direction::Forward,lanes:1,lane_width:3.75,sidewalk:0.,lamps:false,..default()}
}

fn ramp_endpoint(p:Vec2,streets:&[Street],radius:f32)->Option<(u64,Vec2)> {
    streets.iter().filter(|s|s.layer==0&&s.profile.band_count(BandKind::Travel)>0)
        .flat_map(|s|s.points.windows(2).map(move |w|(s.id,closest(p,w[0],w[1]))))
        .filter(|(_,q)|p.distance(*q)<=radius)
        .min_by(|(_,a),(_,b)|p.distance_squared(*a).total_cmp(&p.distance_squared(*b)))
}

fn ramp_has_extra_crossing(points:&[Vec2],streets:&[Street])->bool {
    let (Some(start),Some(end))=(points.first(),points.last()) else {return true};
    streets.iter().filter(|street|street.layer==0).any(|street|{
        street.points.windows(2).any(|road|{
            points.windows(2).any(|ramp|{
                crossing(ramp[0],ramp[1],road[0],road[1]).is_some_and(|(t,_)|{
                    let p=ramp[0].lerp(ramp[1],t);
                    p.distance(*start)>0.5&&p.distance(*end)>0.5
                })
            })
        })
    })
}

pub fn street_input(atlas:Res<Atlas>,mut state:ResMut<StreetEditor>,import:Res<ImportState>,keys:Res<ButtonInput<KeyCode>>,mouse:Res<ButtonInput<MouseButton>>,window:Query<&Window,With<PrimaryWindow>>,camera:Query<(&Camera,&GlobalTransform),With<Camera3d>>,mut plan:ResMut<Planning>){
    if atlas.desk==Desk::Simulation {return}
    if import.publishing{return}
    if (atlas.desk==Desk::Territory && !atlas.browser.editing()) || (atlas.map()&&atlas.access.open)||import.map_open||import.terrain_editor.owns_click()||plan.tool!=PlanTool::None{return}
    if !state.keyboard_blocked{
        for (k,t) in [(KeyCode::KeyV,Tool::Select),(KeyCode::KeyR,Tool::Line),(KeyCode::KeyC,Tool::Curve),(KeyCode::KeyF,Tool::Freehand),(KeyCode::KeyM,Tool::Vertex)]{if keys.just_pressed(k){state.set_tool(t);}}
        if keys.just_pressed(KeyCode::Delete)||keys.just_pressed(KeyCode::Backspace){
            if state.tool==Tool::Ramp {state.draft.pop();plan.notice.clear();} else {state.delete();}
        }
        if keys.just_pressed(KeyCode::Escape){state.draft.clear();state.drag_vertex=None;state.set_tool(Tool::Select);}
        let cmd=keys.pressed(KeyCode::SuperLeft)||keys.pressed(KeyCode::SuperRight)||keys.pressed(KeyCode::ControlLeft)||keys.pressed(KeyCode::ControlRight);

    }
    let pointer=window.get_single().ok().and_then(|w|w.cursor_position()).and_then(|p|{
        let (cam,t)=camera.get_single().ok()?;let ray=cam.viewport_to_world(t,p).ok()?;atlas.pointer(&import,ray.origin,*ray.direction)
    });
    let over_ui=state.ui_blocked;
    let pointer=pointer.map(|p| {
        if !over_ui && atlas.desk==Desk::Territory && state.snap_enabled && !matches!(state.tool,Tool::Select) {
            atlas.browser.snap(&import.link,p,state.snap_radius)
        }else{p}
    });
    state.hover=if over_ui{None}else{pointer.and_then(|p|{
        if matches!(state.tool,Tool::Select)||state.tool==Tool::Vertex&&state.drag_vertex.is_none(){Some(p)}else if state.tool!=Tool::Ramp {Some(plan.snap_transport(p,&state))}
        else if state.draft.len()==1 {Some(p)}
        else {ramp_endpoint(p,&state.streets,state.snap_radius.max(6.)).map(|(_,q)|q)}
    })};
    if !over_ui&&!mouse.pressed(MouseButton::Right){
        if let Some(p)=pointer{
            if mouse.just_pressed(MouseButton::Left){
                match state.tool{
                    Tool::Select=>{state.selected=state.select_indexed(p);},
                    Tool::Line|Tool::Curve=>{let q=plan.snap_transport(p,&state);state.draft.push(q);let n=if state.tool==Tool::Line{2}else{3};if state.draft.len()==n{let pts=std::mem::take(&mut state.draft);let pts=if n==3{quadratic(pts[0],pts[1],pts[2])}else{pts};state.add(pts);plan.adopt_street(&mut state);}},
                    Tool::Ramp=>{
                        plan.notice.clear();
                        if state.draft.len()==1 { state.draft.push(p); }
                        else if let Some((id,end))=ramp_endpoint(p,&state.streets,state.snap_radius.max(6.)) {
                            if state.draft.is_empty(){state.draft.push(end);}
                            else {
                                let (start,via)=(state.draft[0],state.draft[1]);
                                let source=ramp_endpoint(start,&state.streets,0.2).map(|(id,_)|id);
                                let points=quadratic(start,via,end);
                                if source.is_none() {
                                    state.draft.clear();
                                    plan.notice="Начало сместилось. Выберите первую улицу снова.".into();
                                } else if source==Some(id) {
                                    plan.notice="Выберите другую улицу назначения.".into();
                                } else if start.distance(end)<8. {
                                    plan.notice="Между концами должно быть не менее 8 м.".into();
                                } else if ramp_has_extra_crossing(&points,&state.streets) {
                                    plan.notice="Лишнее пересечение. Backspace изменяет изгиб.".into();
                                } else {
                                    state.draft.clear();
                                    state.add_with_profile(points,ramp_profile());
                                    plan.adopt_street(&mut state);
                                    plan.notice="Односторонний съезд соединён от начала к концу.".into();
                                }
                            }
                        } else {plan.notice="Щёлкните рядом с автодорогой для привязки съезда.".into();}
                    },
                    Tool::Freehand=>{state.draft=vec![plan.snap_transport(p,&state)];},
                    Tool::Vertex=>{if let Some(i)=state.selected{let idx=state.streets[i].points.iter().enumerate().min_by(|a,b|a.1.distance(p).total_cmp(&b.1.distance(p))).map(|(i,_)|i);if let Some(j)=idx{if state.streets[i].points[j].distance(p)<8.{state.checkpoint();state.drag_vertex=Some(j);}}}else{state.selected=select(p,&state.streets);state.dirty=true;}}
                }
            }
            if mouse.pressed(MouseButton::Left)&&state.tool==Tool::Freehand&&!state.draft.is_empty()&&state.draft.last().unwrap().distance(p)>3.&&state.draft.len()<512{state.draft.push(p);}
            if mouse.pressed(MouseButton::Left)&&state.tool==Tool::Vertex{if let (Some(i),Some(j))=(state.selected,state.drag_vertex){let q=plan.snap_street_vertex(p,&state,i);state.streets[i].points[j]=q;}}
        }
    }
    if mouse.just_released(MouseButton::Left){
        if state.tool==Tool::Freehand&&state.draft.len()>=2{let mut p=std::mem::take(&mut state.draft);if let Some(q)=pointer.filter(|_|!over_ui){p.push(plan.snap_transport(q,&state));}state.add(smooth(p));plan.adopt_street(&mut state);}else if state.tool==Tool::Freehand{state.draft.clear();}
        if state.drag_vertex.take().is_some(){state.dirty=true;}
    }
}
pub fn preview_street(state:Res<StreetEditor>,plan:Res<Planning>,mut gizmos:Gizmos,import:Res<ImportState>){
    if plan.tool!=PlanTool::None{return}
    let color=Color::srgb(0.1,0.65,1.);let pos=|p:Vec2|Vec3::new(p.x,0.35,p.y);
    let mut p=state.draft.clone();if let Some(h)=state.hover{if !p.is_empty()&&state.tool!=Tool::Freehand{p.push(h);}}
    if matches!(state.tool,Tool::Curve|Tool::Ramp)&&p.len()==3{p=quadratic(p[0],p[1],p[2]);}
    let widths=if state.tool==Tool::Ramp{ramp_profile().bounds()}else{state.default_profile.bounds()};
    for w in p.windows(2){let d=(w[1]-w[0]).normalize_or_zero();let n=normal(d);projection::line(&mut gizmos,&import,pos(w[0]),pos(w[1]),color);for side in widths{projection::line(&mut gizmos,&import,pos(w[0]+n*side),pos(w[1]+n*side),color);}}
    if let Some(h)=state.hover{if state.snap_enabled||state.tool==Tool::Ramp{let q=pos(h);projection::line(&mut gizmos,&import,q-Vec3::X*0.65,q+Vec3::X*0.65,color);projection::line(&mut gizmos,&import,q-Vec3::Z*0.65,q+Vec3::Z*0.65,color);}}
    if state.tool==Tool::Select{if let Some(i)=state.selected{let s=&state.streets[i];for w in s.points.windows(2){projection::line(&mut gizmos,&import,pos(w[0]),pos(w[1]),color);}}}
    if state.tool==Tool::Vertex{if let Some(i)=state.selected{let s=&state.streets[i];for p in &s.points{let p=pos(*p);projection::line(&mut gizmos,&import,p-Vec3::X*0.8,p+Vec3::X*0.8,color);projection::line(&mut gizmos,&import,p-Vec3::Z*0.8,p+Vec3::Z*0.8,color);}for w in s.points.windows(2){projection::line(&mut gizmos,&import,pos(w[0]),pos(w[1]),color);}}}
}
pub fn solar(atlas:Res<Atlas>,mut state:ResMut<StreetEditor>,time:Res<Time>,mut sun:Query<(&mut DirectionalLight,&mut Transform)>,mut lamps:Query<(Entity,&Transform,&mut PointLight),(With<StreetLight>,Without<DirectionalLight>)>,mut ambient:ResMut<AmbientLight>,mut clear:ResMut<ClearColor>,orbit:Res<Orbit>,lenses:Query<&MeshMaterial3d<StandardMaterial>,With<LampLens>>,mut mats:ResMut<Assets<StandardMaterial>>,plan:Res<Planning>,env:Res<Environment>){
    let diff=(state.hour-state.shown_hour+12.).rem_euclid(24.)-12.;
    state.shown_hour=(state.shown_hour+diff*(1.-(-time.delta_secs()*4.).exp())).rem_euclid(24.);
    let (angle,elevation)=solar_position(state.shown_hour,state.season);
    let day=((elevation+0.12)/0.42).clamp(0.,1.);let day=day*day*(3.-2.*day);
    let twilight=(-((elevation-0.045)/0.24).powi(2)).exp();let warm=twilight*((elevation+0.20)/0.18).clamp(0.,1.);
    for (mut l,mut tr) in &mut sun{l.illuminance=200.+day*22000.+warm*3400.;l.shadows_enabled=state.quality>0;l.color=Color::srgb(0.55+0.45*day.max(warm),0.66+0.29*day-0.25*warm,1.-0.62*warm);let p=Vec3::new(angle.cos(),elevation.max(0.08),if env.visual.enabled{0.42}else{0.74});*tr=Transform::from_translation(p*300.).looking_at(Vec3::ZERO,Vec3::Y);}
    ambient.brightness=(110.+day*240.)*if day<0.5{1.+(1.-day)*0.45}else{1.};
    ambient.color=Color::srgb(0.57+0.24*day+0.12*warm,0.65+0.19*day,0.9+0.1*day);clear.0=Color::srgb((0.025+0.63*day+0.65*warm).min(1.),(0.04+0.69*day+0.19*warm).min(1.),0.09+0.75*day-0.08*warm);
    if !env.visual.enabled{
        clear.0=Color::srgb(0.12+day*0.84,0.14+day*0.81,0.20+day*0.72);
        ambient.brightness=125.+day*430.;
        for (mut light,_) in &mut sun{light.illuminance*=0.56;}
    }
    for handle in &lenses{if let Some(mat)=mats.get_mut(&handle.0){let e=(1.-day)*4.;let glow=LinearRgba::new(e,e*0.79,e*0.55,1.);if mat.emissive!=glow{mat.emissive=glow;}}}
    if atlas.scale!=Scale::Street||day>0.999||plan.layer_mask&1==0{for (_,_,mut l) in &mut lamps{if l.intensity!=0.{l.intensity=0.;}}return}
    let mut ranked=lamps.iter_mut().map(|(e,t,_)|(e,t.translation.distance_squared(orbit.target))).collect::<Vec<_>>();ranked.sort_by(|a,b|a.1.total_cmp(&b.1));let active:std::collections::HashSet<_>=ranked.iter().take(match state.quality{0=>0,1=>48,_=>128}).map(|p|p.0).collect();
    for (e,_,mut l) in &mut lamps{l.intensity=if active.contains(&e){(1.-day)*36000.*state.night_gain}else{0.};}
}

#[derive(Default)]struct Batch{p:Vec<[f32;3]>,n:Vec<[f32;3]>,idx:Vec<u32>}
impl Batch{
    fn tri(&mut self,a:Vec3,b:Vec3,c:Vec3){let mut b=b;let mut c=c;if (b-a).cross(c-a).y<0.{std::mem::swap(&mut b,&mut c);}let n=(b-a).cross(c-a).normalize_or_zero();if n.length_squared()<0.1{return}let k=self.p.len() as u32;self.p.extend([a.to_array(),b.to_array(),c.to_array()]);self.n.extend([n.to_array();3]);self.idx.extend([k,k+1,k+2]);}
    fn quad(&mut self,a:Vec2,b:Vec2,c:Vec2,d:Vec2,y:f32){let p=|v:Vec2|Vec3::new(v.x,y,v.y);self.tri(p(a),p(b),p(c));self.tri(p(a),p(c),p(d));}
    fn polygon(&mut self,p:&[Vec2],y:f32){if p.len()<3{return}let xy:Vec<f64>=p.iter().flat_map(|v|[v.x as f64,v.y as f64]).collect();if let Ok(indices)=earcutr::earcut(&xy,&[],2){let v=|i:usize|Vec3::new(p[i].x,y,p[i].y);for t in indices.chunks_exact(3){self.tri(v(t[0]),v(t[1]),v(t[2]));}}}
    fn mesh(self)->Option<Mesh>{if self.idx.is_empty(){return None}let uv=self.p.iter().zip(&self.n).map(|(p,n)|if n[1].abs()>0.5{[p[0]/4.,p[2]/4.]}else if n[0].abs()>n[2].abs(){[p[2]/4.,p[1]/4.]}else{[p[0]/4.,p[1]/4.]}).collect::<Vec<_>>();let mesh=Mesh::new(PrimitiveTopology::TriangleList,RenderAssetUsages::default()).with_inserted_attribute(Mesh::ATTRIBUTE_POSITION,self.p).with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL,self.n).with_inserted_attribute(Mesh::ATTRIBUTE_UV_0,uv).with_inserted_indices(Indices::U32(self.idx));Some(mesh)}
}
#[derive(Clone,Copy)]struct Segment{street:usize,a:Vec2,b:Vec2,offset:f32,len:f32}
#[derive(Clone)]
struct Arm { d: Vec2, core: [f32; 2], outer: [f32; 2], radius: f32, key: Option<ApproachKey>, inbound:bool,outbound:bool, refuge:[f32;2], incoming_lanes:Vec<f32> }

impl Arm {
    fn new(d: Vec2, profile: &Profile, reversed: bool) -> Self {
        let orient = |[min, max]: [f32; 2]| if reversed { [-max, -min] } else { [min, max] };
        let refuge=profile.section.as_ref().and_then(|section|section.spans()
            .find(|span|span.kind==BandKind::Median&&span.min<=0.&&span.max>=0.&&span.max-span.min>=1.5))
            .map_or([0.,0.],|span|orient([span.min,span.max]));
        let motor=profile.band_count(BandKind::Travel)>0;
        let incoming=|center:f32| if reversed{-center}else{center};
        let incoming_lanes=if let Some(section)=&profile.section {
            section.spans().filter(|span|span.kind==BandKind::Travel).map(|span|incoming(span.center()))
                .filter(|offset|profile.direction!=Direction::Both||*offset < -0.01).collect()
        } else {
            (0..profile.lanes).map(|lane|incoming((lane as f32+0.5-profile.lanes as f32*0.5)*profile.lane_width))
                .filter(|offset|profile.direction!=Direction::Both||*offset < -0.01).collect()
        };
        Self { d, core: orient(profile.carriageway_bounds()), outer: orient(profile.bounds()), radius: profile.radius, key: None,
            inbound:motor&&(profile.direction==Direction::Both||(profile.direction==Direction::Forward)==reversed),
            outbound:motor&&(profile.direction==Direction::Both||(profile.direction==Direction::Reverse)==reversed),
            refuge, incoming_lanes }
    }

    fn half_extent(&self) -> f32 {
        self.outer[0].abs().max(self.outer[1].abs())
    }
}
#[derive(Clone)]
struct Junction { p: Vec2, layer: i32, arms: Vec<Arm>, edit: Option<JunctionEdit> }

impl Junction {
    fn approaches(&self) -> Option<Vec<ApproachKey>> {
        if self.layer != 0 || self.arms.len() < 3 {
            return None;
        }
        let mut keys = self.arms.iter().map(|arm| arm.key).collect::<Option<Vec<_>>>()?;
        keys.sort_unstable();
        keys.dedup();
        (keys.len() == self.arms.len()).then_some(keys)
    }

    fn sorted_arms(&self) -> Vec<Arm> {
        let mut arms = self.arms.clone();
        let angle = |arm: &Arm| arm.d.y.atan2(arm.d.x);
        arms.sort_by(|a, b| angle(a).total_cmp(&angle(b)));
        arms
    }
}

fn apply_junction_edits(nodes: &mut [Junction], edits: &[JunctionEdit]) -> usize {
    if edits.is_empty() { return 0; }
    let keys: Vec<_> = nodes.iter().map(Junction::approaches).collect();
    let mut unresolved = 0;
    for edit in edits {
        let mut candidates: Vec<_> = nodes.iter().enumerate()
            .filter(|(index, node)| keys[*index].as_ref() == Some(&edit.approaches)
                && node.p.distance(edit.anchor) <= 25.0)
            .map(|(index, node)| (index, node.p.distance(edit.anchor)))
            .collect();
        candidates.sort_by(|a, b| a.1.total_cmp(&b.1));
        if let Some(&(index, distance)) = candidates.first() {
            if nodes[index].edit.is_none() && candidates.get(1).is_none_or(|other| other.1 > distance + 1.0) {
                nodes[index].edit = Some(edit.clone());
                continue;
            }
        }
        unresolved += 1;
    }
    unresolved
}
impl StreetEditor {
    pub fn applied_rules(&self)->impl Iterator<Item=(Vec2,&JunctionEdit)> {
        self.editable_junctions.iter().filter_map(|j|Some((j.p,j.edit.as_ref()?)))
            .chain(self.junction_edits.iter().filter(|_|self.editable_junctions.is_empty() && self.dirty).map(|r|(r.anchor,r)))
    }
    fn junction_near(&self, point: Vec2) -> Option<&Junction> {
        self.editable_junctions.iter().filter(|junction| junction.p.distance(point) <= 8.0)
            .min_by(|a,b| a.p.distance_squared(point).total_cmp(&b.p.distance_squared(point)))
    }

    pub fn pick_junction(&mut self, point: Vec2) {
        self.selected_junction = self.rings.iter().find(|r|r.center.distance(point)<=r.radius+2.)
            .map(|r|r.center).or_else(||self.junction_near(point).map(|junction| junction.p));
        self.junction_from=None;
    }

    pub fn preview_junctions(&self, mut gizmos: &mut Gizmos,import:&ImportState) {
        let ground = |point: Vec2| Vec3::new(point.x, 0.6, point.y);
        for r in &self.rings {
            for axis in [Vec2::X,Vec2::Y] {
                projection::line(&mut gizmos,&import,ground(r.center-axis*2.),ground(r.center+axis*2.),Color::srgb(1.,0.48,0.12));
            }
        }
        for node in &self.editable_junctions {
            let selected = self.selected_junction.is_some_and(|point| point.distance(node.p) < 0.5);
            let tint = if selected { Color::srgb(1.0, 0.48, 0.12) } else { Color::srgb(0.85, 0.85, 0.85) };
            for axis in [Vec2::X, Vec2::Y] {
                projection::line(&mut gizmos,&import,ground(node.p-axis*1.5), ground(node.p+axis*1.5), tint);
            }
            if selected {
                let reach = junction_reach(node);
                for arm in &node.arms {
                    projection::line(&mut gizmos,&import,ground(node.p), ground(node.p+arm.d*reach), tint);
                }
                if let Some(from)=node.arms.iter().find(|arm|arm.inbound&&arm.key==self.junction_from) {
                    for to in node.arms.iter().filter(|arm|arm.outbound&&arm.key!=from.key) {
                        let pair=from.key.zip(to.key);
                        let denied=pair.is_some_and(|pair|node.edit.as_ref().is_some_and(|edit|edit.prohibited.contains(&pair)));
                        let tint=if denied{Color::srgb(0.90,0.22,0.17)}else{Color::srgb(0.17,0.84,0.65)};
                        let lane=|arm:&Arm,incoming:bool|{
                            let center=(arm.core[0]+arm.core[1])*0.5;
                            let edge=if incoming{arm.core[0]}else{arm.core[1]};
                            node.p+arm.d*(reach+1.)+normal(arm.d)*(center+0.55*(edge-center))
                        };
                        let (start,end)=(lane(from,true),lane(to,false));
                        let mut previous=start;
                        for step in 1..=16 {
                            let t=step as f32/16.;
                            let next=start*(1.-t).powi(2)+node.p*2.*t*(1.-t)+end*t*t;
                            if !denied||step%2==0{projection::line(&mut gizmos,&import,ground(previous),ground(next),tint);}
                            if step==16 {
                                let d=(next-previous).normalize_or_zero();
                                for side in [-1.,1.] {projection::line(&mut gizmos,&import,ground(next),ground(next-d*1.6+normal(d)*side*0.8),tint);}
                            }
                            previous=next;
                        }
                    }
                }
            }
        }
    }

    pub fn junction_ui(&mut self, ui: &mut bevy_egui::egui::Ui, locked: &std::collections::BTreeSet<u64>) {
        use bevy_egui::egui;
        ui.heading("Параметры перекрёстка");
        if self.unresolved_junction_edits > 0 {
            ui.small(format!("Не удалось привязать правки перекрёстков к улицам — {}.", self.unresolved_junction_edits));
        }
        if let Some(i)=self.rings.iter().position(|r|Some(r.center)==self.selected_junction){
            let rec=&self.rings[i];
            ui.strong(format!("Кольцо · {:.1} м",rec.radius));
            if rec.after.iter().any(|a|locked.contains(&a.id)||!self.streets.contains(a)){
                ui.label("Для восстановления открепите дороги или отмените правки.");
            }else if ui.button("Вернуть обычный перекрёсток").clicked(){
                self.restore_ring(i);
            }
            return;
        }
        let Some(node) = self.selected_junction.and_then(|point| self.junction_near(point)).cloned() else {
            ui.label("Выберите маркер перекрёстка для правки подходов.");
            return;
        };
        let Some(approaches) = node.approaches() else { return };
        if approaches.iter().any(|key| locked.contains(&key.street)) {
            ui.label("Открепите связанные улицы.");
            return;
        }
        let id=ui.make_persistent_id(("ring",node.p.x.to_bits(),node.p.y.to_bits()));
        let mut radius=ui.data(|d|d.get_temp::<f32>(id)).unwrap_or(20.);
        let mut converted=None;
        ui.collapsing("Преобразовать перекрёсток",|ui|{
            if ui.add(egui::Slider::new(&mut radius,12.0..=48.).text("Радиус по оси").suffix(" м")).changed(){
                ui.data_mut(|d|{d.insert_temp(id,radius);d.remove::<String>(id.with("error"));});
            }
            ui.small("Дороги делятся на редактируемые подходы. Движение одностороннее. Турбокольцо добавляет две спирали. Отмена вернёт перекрёсток.");
            for (turbo,label) in [(false,"Кольцевой перекрёсток"),(true,"Турбокольцо")]{
                if ui.add_enabled(!turbo || approaches.len()==4,egui::Button::new(label)).clicked(){
                    match roundabout::convert(self,&node,radius,turbo){
                        Ok(roads)=>converted=Some(roads),
                        Err(msg)=>ui.data_mut(|d|d.insert_temp(id.with("error"),msg.to_string())),
                    }
                }
            }
            if let Some(msg)=ui.data(|d|d.get_temp::<String>(id.with("error"))){ui.label(msg);}
        });
        if let Some(roads)=converted{
            self.remember_ring(&roads,node.p,radius);
            self.streets=roads;self.selected=None;self.selected_junction=Some(node.p);
            self.junction_from=None;self.dirty=true;return;
        }
        let existing = self.junction_edits.iter().find(|saved| {
            node.edit.as_ref().is_some_and(|applied| applied.id == saved.id)
                || (saved.approaches == approaches && saved.anchor.distance(node.p) < 0.5)
        });
        let mut edit = existing.cloned().unwrap_or_else(|| JunctionEdit {
            id: 0, anchor: node.p, approaches, no_crosswalk: Default::default(), corners:Vec::new(),prohibited:Default::default(),refuges:Default::default(),turn_lanes:Default::default(),
        });
        let name = |key: ApproachKey| self.streets.iter().find(|street| street.id == key.street)
            .map_or_else(|| "Улица".to_owned(), |street| {
                format!("{} · к {}", street.name, if key.reversed { "началу" } else { "концу" })
            });
        let mut changed = false;
        let arms = node.sorted_arms();
        ui.label("Пешеходные переходы");
        for arm in &arms {
            let Some(key) = arm.key else { continue };
            let mut shown = !edit.no_crosswalk.contains(&key);
            ui.push_id((key.street,key.reversed), |ui| {
                if ui.checkbox(&mut shown, name(key)).changed() {
                    if shown { edit.no_crosswalk.remove(&key); } else { edit.no_crosswalk.insert(key); }
                    changed = true;
                }
            });
        }
        ui.separator();
        ui.label("Манёвры транспорта");
        ui.small("Выберите вход и отметьте разрешённые выезды. Поворот занимает одну входящую полосу.");
        let mut source=self.junction_from.filter(|key|arms.iter().any(|arm|arm.inbound&&arm.key==Some(*key)))
            .or_else(||arms.iter().find(|arm|arm.inbound).and_then(|arm|arm.key));
        egui::ComboBox::from_id_salt("junction_incoming")
            .selected_text(source.map_or_else(||"Нет автоподхода".into(),name))
            .show_ui(ui,|ui|{
                for key in arms.iter().filter(|arm|arm.inbound).filter_map(|arm|arm.key) {
                    ui.selectable_value(&mut source,Some(key),name(key));
                }
            });
        self.junction_from=source;
        if let Some(from)=source {
            for to in arms.iter().filter(|arm|arm.outbound).filter_map(|arm|arm.key).filter(|to|*to!=from) {
                let mut allowed=!edit.prohibited.contains(&(from,to));
                if ui.checkbox(&mut allowed,name(to)).changed() {
                    if allowed {edit.prohibited.remove(&(from,to));}
                    else {edit.prohibited.insert((from,to));edit.turn_lanes.remove(&(from,to));}
                    changed=true;
                }
            }
            if let Some(incoming)=arms.iter().find(|arm|arm.key==Some(from)&&arm.incoming_lanes.len()>=2) {
                let saved=edit.turn_lanes.iter().find(|(source,_)|*source==from).map(|(_,to)|*to);
                let mut lane=saved;
                egui::ComboBox::from_id_salt("junction_turn_lane")
                    .selected_text(lane.map_or_else(||"Без полосы поворота".into(),name))
                    .show_ui(ui,|ui|{
                        ui.selectable_value(&mut lane,None,"Без полосы поворота");
                        for target in arms.iter().filter(|arm|arm.outbound&&arm.key!=Some(from)
                            && incoming.d.perp_dot(arm.d).abs()>0.35) {
                            let Some(to)=target.key else {continue;};
                            if !edit.prohibited.contains(&(from,to)) {
                                ui.selectable_value(&mut lane,Some(to),format!("Полоса поворота → {}",name(to)));
                            }
                        }
                    });
                if lane!=saved {
                    edit.turn_lanes.retain(|(source,_)|*source!=from);
                    if let Some(to)=lane {edit.turn_lanes.insert((from,to));}
                    changed=true;
                }
            } else {ui.small("Для поворота нужны две входящие полосы.");}
        }
        for arm in &arms {
            let Some(key)=arm.key else { continue; };
            if arm.refuge[1]<=arm.refuge[0] {continue;}
            let mut placed=edit.refuges.contains(&key);
            if ui.checkbox(&mut placed,format!("Островок безопасности · {}",name(key))).changed() {
                if placed {edit.refuges.insert(key);} else {edit.refuges.remove(&key);}
                changed=true;
            }
        }
        ui.separator();
        ui.label("Радиусы углов");
        ui.small("Автоматически берётся меньший радиус. Ниже можно изменить один угол.");
        if ui.add_enabled(!edit.corners.is_empty(),egui::Button::new("Сбросить радиусы")).clicked(){
            edit.corners.clear();changed=true;
        }
        for (arm, next) in arms.iter().zip(arms.iter().cycle().skip(1)) {
            let (Some(from),Some(to)) = (arm.key,next.key) else { continue };
            let Some(turn) = CornerGeometry::new(arm,next,arm.outer,next.outer) else { continue };
            ui.push_id((from.street,from.reversed,to.street,to.reversed), |ui| {
                ui.small(format!("{} / {}",name(from),name(to)));
                let automatic = arm.radius.min(next.radius);
                let current = edit.radius(from,to);
                let mut value = current.unwrap_or(automatic);
                let mut override_radius = current.is_some();
                let toggle = ui.checkbox(&mut override_radius,"Задать радиус").changed();
                let adjusted = ui.add_enabled(override_radius,egui::DragValue::new(&mut value)
                    .range(1.0..=30.0).speed(0.1).suffix(" м")).changed();
                if toggle || adjusted {
                    edit.set_radius(from,to,override_radius.then_some(value));
                    changed = true;
                }
                if turn.required_reach(if override_radius {value} else {automatic}) > 65.0 {
                    ui.small("Радиус ограничен углом и глубиной перекрёстка.");
                }
            });
        }
        if changed {
            self.junction_edits.retain(|saved| saved.id != edit.id);
            if edit.has_overrides() {
                if edit.id == 0 { edit.id = new_id(); }
                edit.anchor = node.p;
                self.junction_edits.push(edit);
            }
            self.dirty = true;
        }
    }
}

struct CornerGeometry {
    origin: Vec2,
    a: Vec2,
    b: Vec2,
    angle: f32,
}

impl CornerGeometry {
    fn new(a: &Arm, b: &Arm, bounds_a: [f32;2], bounds_b: [f32;2]) -> Option<Self> {
        let den = a.d.perp_dot(b.d);
        if den <= 0.08 { return None; }
        let p = normal(a.d)*bounds_a[1];
        let q = normal(b.d)*bounds_b[0];
        let origin = p + a.d*((q-p).perp_dot(b.d)/den);
        Some(Self { origin, a:a.d, b:b.d, angle:den.atan2(a.d.dot(b.d)) })
    }

    fn required_reach(&self, radius: f32) -> f32 {
        self.origin.dot(self.a).max(self.origin.dot(self.b)) + radius / (self.angle*0.5).tan()
    }

    fn append(&self, points: &mut Vec<Vec2>, node: Vec2, radius: f32, reach: f32) -> bool {
        let half_angle = self.angle*0.5;
        let available = (reach - self.required_reach(0.0))*half_angle.tan();
        let radius = radius.min(available);
        if radius <= 0.05 { return false; }
        let center = self.origin + (self.a+self.b).normalize() * (radius/half_angle.sin());
        let tangent = self.origin + self.a*(radius/half_angle.tan());
        let from = (tangent-center).y.atan2((tangent-center).x);
        let sweep = self.angle - std::f32::consts::PI;
        let segments=(sweep.abs()/(2.*(1.-0.025/radius).clamp(-1.,1.).acos()).max(0.01)).ceil().clamp(3.,48.) as usize;
        for i in 0..=segments {
            let theta = from + sweep*i as f32/segments as f32;
            points.push(node + center + Vec2::new(theta.cos(),theta.sin())*radius);
        }
        true
    }
}

fn corner_override(node: &Junction, from: &Arm, to: &Arm) -> Option<f32> {
    node.edit.as_ref().and_then(|edit|edit.radius(from.key?,to.key?))
        .or_else(||Some(from.radius.min(to.radius)).filter(|r|*r>0.05))
}

fn intersections(segments:&[Segment],streets:&[Street])->Vec<Junction>{
    let mut contacts=contacts::Contacts::default();
    let mut grid:std::collections::HashMap<(i32,i32),Vec<usize>>=std::collections::HashMap::new();let mut seen=std::collections::HashSet::new();let mut nodes:Vec<Junction>=vec![];
    for (i,s) in segments.iter().enumerate(){
        let lo=(s.a.min(s.b)-Vec2::splat(0.35))/32.;let hi=(s.a.max(s.b)+Vec2::splat(0.35))/32.;
        for x in lo.x.floor() as i32..=hi.x.floor() as i32{for y in lo.y.floor() as i32..=hi.y.floor() as i32{
            let cell=grid.entry((x,y)).or_default();
            for &j in cell.iter(){if !seen.insert((j,i)){continue}let t=segments[j];let layer=streets[s.street].layer;if s.street==t.street||layer!=streets[t.street].layer{continue}
                if let Some((u,v))=junction_contact(s.a,s.b,t.a,t.b){
                    let p=(s.a.lerp(s.b,u)+t.a.lerp(t.b,v))*0.5;contacts.add(p,layer,streets[s.street].id,streets[t.street].id);
                    let idx=nodes.iter().position(|n|n.layer==layer&&n.p.distance(p)<0.5).unwrap_or_else(||{nodes.push(Junction{p,layer,arms:vec![],edit:None});nodes.len()-1});
                    for (seg,f) in [(*s,u),(t,v)]{let prof=&streets[seg.street].profile;for (end,valid,reversed) in [(seg.a,f>0.001,true),(seg.b,f<0.999,false)]{if !valid{continue}let d=(end-p).normalize_or_zero();if end.distance(p)<0.35||d.length_squared()<0.5{continue}if !nodes[idx].arms.iter().any(|a|a.d.dot(d)>0.995){let mut arm=Arm::new(d,prof,reversed);arm.key=Some(ApproachKey{street:streets[seg.street].id,reversed});nodes[idx].arms.push(arm);}}}
                }
            }cell.push(i);
        }}
    }
    let centers=contacts.finish();
    let mut merged:Vec<Junction>=Vec::new();
    for mut n in nodes{
        n.p=centers.at(n.p,n.layer);
        if let Some(old)=merged.iter_mut().find(|x|x.layer==n.layer && x.p==n.p){
            for a in n.arms{
                if !old.arms.iter().any(|b|b.key==a.key){old.arms.push(a);}
            }
        }else{merged.push(n)}
    }
    let mut nodes=merged;
    // Ring entries already have a continuous paved surface. Extruding a
    // tangent junction apron here produces long stubs across the island.
    let arcs:std::collections::HashSet<_>=streets.iter().filter(|s|is_ring_arc(s)).map(|s|s.id).collect();
    nodes.retain(|n|!n.arms.iter().any(|a|a.key.is_some_and(|k|arcs.contains(&k.street))));
    nodes.retain(|n|n.arms.len()>=3||n.arms.len()==2&&n.arms[0].d.dot(n.arms[1].d)>-0.995);nodes
}
fn add_structure_junctions(nodes:&mut Vec<Junction>,segments:&[Segment],streets:&[Street],approaches:&[(Vec2,Vec2,Profile)]){
    for (p,dir,profile) in approaches{
        let mut arms=vec![];
        let mut add=|d:Vec2,prof:&Profile,reversed:bool|{let d=d.normalize_or_zero();if d.length_squared()<0.5{return}if !arms.iter().any(|a:&Arm|a.d.dot(d)>0.995){arms.push(Arm::new(d,prof,reversed));}};
        for seg in segments{let street=&streets[seg.street];if street.layer!=0||closest(*p,seg.a,seg.b).distance(*p)>0.35{continue}
            for (end,reversed) in [(seg.a,true),(seg.b,false)]{if end.distance(*p)>0.35{add(end-*p,&street.profile,reversed);}}
        }
        add(*dir,profile,false);drop(add);
        if arms.len()<2{continue}
        if let Some(node)=nodes.iter_mut().find(|n|n.layer==0&&n.p.distance(*p)<0.5){for arm in arms{if !node.arms.iter().any(|a|a.d.dot(arm.d)>0.995){node.arms.push(arm);}}}
        else if arms.len()>=3||arms.len()==2&&arms[0].d.dot(arms[1].d)>-0.995{nodes.push(Junction{p:*p,layer:0,arms,edit:None});}
    }
}
fn junction_reach(n:&Junction)->f32{
    let mut reach=n.arms.iter().map(|a|a.half_extent()+a.radius).fold(3.,f32::max);
    let arms = n.sorted_arms();
    for i in 0..arms.len(){let a=&arms[i];let b=&arms[(i+1)%arms.len()];let angle=a.d.perp_dot(b.d).atan2(a.d.dot(b.d)).rem_euclid(std::f32::consts::TAU);
        if let Some(radius)=corner_override(n,a,b) {
            for bounds in [(a.outer,b.outer),(a.core,b.core)] {
                if let Some(corner)=CornerGeometry::new(a,b,bounds.0,bounds.1) { reach=reach.max(corner.required_reach(radius)+0.05); }
            }
        }
        if angle<1.6{let gap=(angle*0.5).tan().max(0.08);reach=reach.max((a.half_extent().max(b.half_extent())+a.radius.min(b.radius)*0.45)/gap);}
    }reach.clamp(3.,65.)
}
pub fn sidewalk_frontages(streets:&[Street])->Vec<(Vec2,Vec2,Vec2)> {
    let mut edges=Vec::new();
    for street in streets.iter().filter(|s|s.layer==0) {
        let [lo,hi]=street.profile.bounds();
        let sides=street.profile.section.as_ref().map_or_else(
            || [street.profile.sidewalk>0.1;2],
            |section|[section.spans().next(),section.spans().last()].map(|band|band.is_some_and(|b|b.kind==BandKind::Sidewalk)),
        );
        for (i,w) in street.points.windows(2).enumerate() {
            if w[0].distance(w[1])<0.05{continue;}
            let (na,nb)=(join(&street.points,i),join(&street.points,i+1));
            for (offset,walk,sign) in [(lo,sides[0],-1.),(hi,sides[1],1.)] {
                if walk {edges.push((w[0]+na*offset,w[1]+nb*offset,normal((w[1]-w[0]).normalize())*sign));}
            }
        }
    }
    edges
}

pub fn road_exclusion_shapes(streets:&[Street], approaches:&[(Vec2,Vec2,Profile)], edits:&[JunctionEdit])->Vec<Vec<Vec2>>{
    let mut segs=vec![];let mut shapes=vec![];
    for (i,s) in streets.iter().enumerate(){let mut off=0.;for (j,w) in s.points.windows(2).enumerate(){let len=w[0].distance(w[1]);if len>0.05{segs.push(Segment{street:i,a:w[0],b:w[1],offset:off,len});let [min,max]=s.profile.bounds();let d=(w[1]-w[0])/len;let na=join(&s.points,j);let nb=join(&s.points,j+1);shapes.push(vec![w[0]-d+na*(min-1.),w[1]+d+nb*(min-1.),w[1]+d+nb*(max+1.),w[0]-d+na*(max+1.)]);}off+=len;}}
    let mut nodes=intersections(&segs,streets);
    add_structure_junctions(&mut nodes,&segs,streets,approaches);
    apply_junction_edits(&mut nodes,edits);
    for n in nodes{let p=junction_polygon(&n,true);if p.len()>=3{shapes.push(p);}}shapes
}
fn junction_polygon(n:&Junction,outer:bool)->Vec<Vec2>{
    use geo::ConvexHull;
    let arms = n.sorted_arms();
    let reach=junction_reach(n);let width=|a:&Arm|if outer{a.outer}else{a.core};let normal=|d:Vec2|Vec2::new(-d.y,d.x);
    let mut out=vec![];
    for i in 0..arms.len(){let a=&arms[i];let b=&arms[(i+1)%arms.len()];let right=n.p+a.d*reach+normal(a.d)*width(a)[0];let left=n.p+a.d*reach+normal(a.d)*width(a)[1];let next=n.p+b.d*reach+normal(b.d)*width(b)[0];
        out.extend([right,left]);
        if let Some(radius)=corner_override(n,a,b) {
            if let Some(corner)=CornerGeometry::new(a,b,width(a),width(b)) {
                if corner.append(&mut out,n.p,radius,reach) { continue; }
            }
        }
        let p=n.p+normal(a.d)*width(a)[1];let q=n.p+normal(b.d)*width(b)[0];let den=a.d.perp_dot(b.d);let mut control=if den.abs()>0.05{p+a.d*((q-p).perp_dot(b.d)/den)}else{(p+q)*0.5};
        if a.d.perp_dot(b.d)<0.{control=(p+q)*0.5;}else if control.distance(n.p)>reach*0.94{control=n.p+(control-n.p).normalize_or_zero()*reach*0.94;}
        for k in 1..8{let t=k as f32/8.;out.push(left*(1.-t).powi(2)+control*2.*t*(1.-t)+next*t*t);}
    }
    let mut invalid=false;
    for i in 0..out.len(){for j in i+2..out.len(){if i==0&&j==out.len()-1{continue}if crossing(out[i],out[(i+1)%out.len()],out[j],out[(j+1)%out.len()]).is_some(){invalid=true;break}}if invalid{break}}
    if invalid{let points=geo::MultiPoint::new(out.iter().map(|p|geo::Point::new(p.x as f64,p.y as f64)).collect());let hull=points.convex_hull();return hull.exterior().0.iter().take(hull.exterior().0.len().saturating_sub(1)).map(|p|Vec2::new(p.x as f32,p.y as f32)).collect();}
    out
}
fn normal(d:Vec2)->Vec2{Vec2::new(-d.y,d.x)}
fn join(points:&[Vec2],i:usize)->Vec2{
    let a=if i>0{(points[i]-points[i-1]).normalize_or_zero()}else{(points[1]-points[0]).normalize_or_zero()};
    let b=if i+1<points.len(){(points[i+1]-points[i]).normalize_or_zero()}else{a};let n=normal(a);let m=(n+normal(b)).normalize_or_zero();if m.length_squared()<0.1{n}else{m/m.dot(n).max(0.4)}
}
fn ribbon(batch:&mut Batch,a:Vec2,b:Vec2,na:Vec2,nb:Vec2,l:f32,r:f32,y:f32){if r-l<0.01{return}batch.quad(a+na*l,b+nb*l,b+nb*r,a+na*r,y);}
fn gaps(s:&Segment,nodes:&[Junction],layer:i32)->Vec<(f32,f32)>{
    let mut blocked=vec![];let d=(s.b-s.a)/s.len;
    for n in nodes{if n.layer!=layer{continue}let t=(n.p-s.a).dot(d);let lateral=(n.p-s.a).perp_dot(d).abs();if lateral>if n.arms.len()>=5{3.}else{0.6}{continue}let r=junction_reach(n);if t+r<0.||t-r>s.len{continue}blocked.push(((t-r).max(0.),(t+r).min(s.len)));}
    blocked.sort_by(|a,b|a.0.total_cmp(&b.0));let mut cursor:f32=0.;let mut out=vec![];for (a,b) in blocked{if a>cursor+0.02{out.push((cursor,a));}cursor=cursor.max(b);}if cursor<s.len-0.02{out.push((cursor,s.len));}out
}
#[derive(Clone,Copy)]
enum TrafficSign { Speed(u16), OneWay, NoEntry, NoTurn(bool) }

fn sign_board(batches:&mut [Batch;4],pos:Vec2,travel:Vec2,height:f32,sign:TrafficSign) {
    let n=normal(travel);
    let at=|x:f32,y:f32,depth:f32| {
        let q=pos+n*x-travel*depth;
        Vec3::new(q.x,height+y,q.y)
    };
    let disk=|batch:&mut Batch,r:f32,depth:f32| {
        for i in 0..24 {
            let a=std::f32::consts::TAU*i as f32/24.;
            let b=std::f32::consts::TAU*(i+1) as f32/24.;
            batch.tri(at(0.,0.,depth),at(a.cos()*r,a.sin()*r,depth),at(b.cos()*r,b.sin()*r,depth));
        }
    };
    let segment=|batch:&mut Batch,a:Vec2,b:Vec2,w:f32,z:f32| {
        let s=normal((b-a).normalize_or_zero())*w*0.5;
        let points=[a-s,b-s,b+s,a+s].map(|p|at(p.x,p.y,z));
        batch.tri(points[0],points[1],points[2]);
        batch.tri(points[0],points[2],points[3]);
    };
    if matches!(sign,TrafficSign::OneWay) {
        segment(&mut batches[3],Vec2::new(-0.3,0.),Vec2::new(0.3,0.),0.60,0.);
        segment(&mut batches[1],Vec2::new(0.,-0.18),Vec2::new(0.,0.17),0.065,0.015);
        batches[1].tri(at(-0.12,0.06,0.016),at(0.12,0.06,0.016),at(0.,0.20,0.016));
        return;
    }
    disk(&mut batches[0],0.33,0.);
    match sign {
        TrafficSign::NoEntry => segment(&mut batches[1],Vec2::new(-0.22,0.),Vec2::new(0.22,0.),0.11,0.015),
        TrafficSign::Speed(limit) => {
            disk(&mut batches[1],0.268,0.012);
            let digits=limit.to_string();
            let start=-(digits.len() as f32-1.)*0.074;
            const BITS:[u8;10]=[63,6,91,79,102,109,125,7,127,111];
            for (i,digit) in digits.bytes().enumerate() {
                let x=start+0.148*i as f32;
                let glyph=[((-0.046,0.104),(0.046,0.104)),((0.046,0.104),(0.046,0.)),
                    ((0.046,0.),(0.046,-0.104)),((-0.046,-0.104),(0.046,-0.104)),
                    ((-0.046,-0.104),(-0.046,0.)),((-0.046,0.),(-0.046,0.104)),((-0.046,0.),(0.046,0.))];
                for (j,(a,b)) in glyph.iter().enumerate() {
                    if BITS[usize::from(digit-b'0')]&(1<<j)!=0 {
                        segment(&mut batches[2],Vec2::new(x+a.0,a.1),Vec2::new(x+b.0,b.1),0.025,0.02);
                    }
                }
            }
        },
        TrafficSign::NoTurn(right) => {
            disk(&mut batches[1],0.268,0.012);
            let side=if right{1.}else{-1.};
            segment(&mut batches[2],Vec2::new(-side*0.10,-0.15),Vec2::new(-side*0.10,0.06),0.06,0.020);
            segment(&mut batches[2],Vec2::new(-side*0.10,0.06),Vec2::new(side*0.15,0.06),0.06,0.020);
            let points=[at(side*0.11,0.13,0.020),at(side*0.11,-0.01,0.020),at(side*0.20,0.06,0.020)];
            if right {batches[2].tri(points[0],points[1],points[2]);}
            else {batches[2].tri(points[1],points[0],points[2]);}
            segment(&mut batches[0],Vec2::new(-0.21,0.21),Vec2::new(0.21,-0.21),0.045,0.025);
        },
        TrafficSign::OneWay=>{},
    }
}

fn draw_traffic_signs(streets:&[Street],nodes:&[Junction],batches:&mut [Batch;4])->Vec<(Vec2,f32)> {
    let mut poles=Vec::new();
    for road in streets.iter().filter(|s|s.layer==0&&s.profile.band_count(BandKind::Travel)>0) {
        let [lo,hi]=road.profile.bounds();
        for (reverse,pair) in [(false,road.points.get(..2)),(true,road.points.get(road.points.len().saturating_sub(2)..))] {
            let Some([a,b])=pair else {continue;};
            let (start,end,edge)=if reverse {(*b,*a,-lo)}else{(*a,*b,hi)};
            let travel=(end-start).normalize_or_zero();
            if travel==Vec2::ZERO {continue;}
            if nodes.iter().any(|node|node.layer==0&&node.p.distance(start)<2.){continue;}
            let enters=match road.profile.direction{Direction::Both=>true,Direction::Forward=>!reverse,Direction::Reverse=>reverse};
            let mut signs=Vec::new();
            if !enters {signs.push(TrafficSign::NoEntry);}
            else {
                if road.profile.direction!=Direction::Both{signs.push(TrafficSign::OneWay);}
                if let Some(value)=road.profile.speed_limit_kph{signs.push(TrafficSign::Speed(value));}
            }
            if signs.is_empty(){continue;}
            let position=start+travel*start.distance(end).min(2.)*0.5+normal(travel)*(edge+0.55);
            let height=2.2+0.72*(signs.len()-1) as f32;
            poles.push((position,height));
            for (i,sign) in signs.into_iter().enumerate(){sign_board(batches,position,travel,height-i as f32*0.72,sign);}
        }
    }
    for node in nodes.iter().filter(|node|node.layer==0){
        let reach=junction_reach(node);
        for arm in &node.arms {
            let Some(key)=arm.key else{continue;};
            let Some(road)=streets.iter().find(|s|s.id==key.street) else{continue;};
            let endpoint=if key.reversed{road.points.last()}else{road.points.first()};
            if endpoint.is_none_or(|point|point.distance(node.p)>0.6){continue;}
            let mut signs=Vec::new();
            if arm.outbound{
                if road.profile.direction!=Direction::Both{signs.push(TrafficSign::OneWay);}
                if let Some(value)=road.profile.speed_limit_kph{signs.push(TrafficSign::Speed(value));}
            }else if arm.inbound && road.profile.direction!=Direction::Both{signs.push(TrafficSign::NoEntry);}
            if signs.is_empty(){continue;}
            let position=node.p+arm.d*(reach+1.)+normal(arm.d)*(arm.outer[1]+0.55);
            let height=2.2+0.72*(signs.len()-1) as f32;
            poles.push((position,height));
            for (i,sign) in signs.into_iter().enumerate(){sign_board(batches,position,arm.d,height-i as f32*0.72,sign);}
        }
        let Some(edit)=&node.edit else{continue;};
        for from in node.arms.iter().filter(|arm|arm.inbound){
            let mut found=[false;2];
            let mut allowed=[false;2];
            for to in node.arms.iter().filter(|arm|arm.outbound&&arm.key!=from.key){
                let cross=(-from.d).perp_dot(to.d);
                if cross.abs()>0.35 {
                    let i=usize::from(cross>0.);
                    found[i]=true;
                    if from.key.zip(to.key).is_none_or(|pair|!edit.prohibited.contains(&pair)){
                        allowed[i]=true;
                    }
                }
            }
            let turns=[found[0]&&!allowed[0],found[1]&&!allowed[1]];
            let count=turns.iter().filter(|&&turn|turn).count();
            if count==0{continue;}
            let position=node.p+from.d*(reach+1.)+normal(from.d)*(from.outer[0]-0.45);
            let height=2.2+0.72*(count-1) as f32;
            poles.push((position,height));
            for (i,right) in [false,true].into_iter().filter(|&right|turns[usize::from(right)]).enumerate(){
                sign_board(batches,position,-from.d,height-i as f32*0.72,TrafficSign::NoTurn(right));
            }
        }
    }
    poles
}

pub fn rebuild_streets(mut c:Commands,mut state:ResMut<StreetEditor>,mut m:ResMut<Assets<Mesh>>,mut materials:ResMut<Assets<StandardMaterial>>,old:Query<Entity,With<StreetMesh>>,env:Res<Environment>,library:Res<VisualLibrary>){
    if !state.dirty||state.ui_dragging{return}state.dirty=false;for e in &old{c.entity(e).despawn_recursive();}
    let mut batches:[Batch;11]=std::array::from_fn(|_|Batch::default());
    let mut segs=vec![];
    for (i,s) in state.streets.iter().enumerate(){let mut off=0.;for w in s.points.windows(2){let len=w[0].distance(w[1]);if len>0.05{segs.push(Segment{street:i,a:w[0],b:w[1],offset:off,len});}off+=len;}}
    let mut nodes=intersections(&segs,&state.streets);
    add_structure_junctions(&mut nodes,&segs,&state.streets,&state.approaches);
    state.unresolved_junction_edits=apply_junction_edits(&mut nodes,&state.junction_edits);
    state.editable_junctions=nodes.iter().filter(|node|node.approaches().is_some()).cloned().collect();
    state.junction_count=nodes.len()+state.rings.len();state.junction_points=nodes.iter().filter(|n|n.layer==0).map(|n|n.p).collect();if state.last_geometry!=state.streets||state.last_junction_edits!=state.junction_edits{state.last_geometry=state.streets.clone();state.last_junction_edits=state.junction_edits.clone();state.revision=state.revision.wrapping_add(1);let mut index=std::mem::take(&mut state.snap_index);index.rebuild(&state.streets,&state.junction_points,state.revision);state.snap_index=index;}
    for n in &nodes{batches[1].polygon(&junction_polygon(n,true),0.075);batches[0].polygon(&junction_polygon(n,false),0.13);}
    // Zebra crossings and stop lines on each junction approach, on the carriageway.
    for node in &nodes{
        let reach=junction_reach(node);
        for arm in &node.arms{
            let d=arm.d;let n=normal(d);let center=node.p+d*(reach-1.6);
            let visible = !arm.key.is_some_and(|key| node.edit.as_ref().is_some_and(|edit| edit.no_crosswalk.contains(&key)));
            let island=arm.refuge[1]>arm.refuge[0]&&arm.key.is_some_and(|key|node.edit.as_ref().is_some_and(|edit|edit.refuges.contains(&key)));
            if island {
                // Leave the crossing itself flush between the raised islands.
                for (lo,hi) in [(-3.1,-1.16),(1.16,2.7)] {
                    ribbon(&mut batches[1],center+d*lo,center+d*hi,n,n,arm.refuge[0],arm.refuge[1],0.19);
                }
            }
            let mut x=arm.core[0]+0.25;
            while visible&&x+0.4<arm.core[1]-0.25{
                ribbon(&mut batches[5],center-d*1.1,center+d*1.1,n,n,x,x+0.4,0.154);x+=0.8;
            }
            if let Some((_,target))=node.edit.as_ref().and_then(|edit|edit.turn_lanes.iter().find(|(from,_)|Some(*from)==arm.key)) {
                if let Some(exit)=node.arms.iter().find(|a|a.key==Some(*target)&&a.outbound) {
                    let side=d.perp_dot(exit.d).signum();
                    let lane=arm.incoming_lanes.iter().copied().max_by(|a,b|(side*a).total_cmp(&(side*b)));
                    if let Some(lane)=lane.filter(|_|arm.incoming_lanes.len()>=2&&arm.inbound) {
                        let p=node.p+d*(reach+3.8)+n*lane;
                        let elbow=p-d*1.1;
                        let tip=elbow+n*side*1.05;
                        let mut arrow=|a:Vec2,b:Vec2,width:f32|{
                            let across=normal((b-a).normalize_or_zero())*width*0.5;
                            batches[5].quad(a-across,b-across,b+across,a+across,0.158);
                        };
                        arrow(p+d*0.8,elbow,0.15);
                        arrow(elbow,tip,0.15);
                        batches[5].polygon(&[tip,tip-n*side*0.48+d*0.30,tip-n*side*0.48-d*0.30],0.158);
                    }
                }
            }
            let stop=node.p+d*(reach+1.5);
            ribbon(&mut batches[5],stop,stop+d*0.25,n,n,((arm.core[0]+arm.core[1])*0.5+0.1).max(arm.core[0]),arm.core[1]-0.15,0.153);
        }
    }
    let pole_mat=material(&mut materials,[0.25,0.28,0.29],0.75);
    let lamp_mat=materials.add(StandardMaterial{base_color:Color::srgb(0.94,0.91,0.80),emissive:LinearRgba::new(3.0,2.4,1.6,1.),..default()});
    let pole=m.add(Cylinder::new(0.085,6.));let head=m.add(Cuboid::new(0.34,0.14,0.82));let arm=m.add(Cylinder::new(0.045,1.35));let base=m.add(Cylinder::new(0.15,0.65));let lens=m.add(Cuboid::new(0.28,0.035,0.62));let signal=m.add(Cuboid::new(0.24,0.78,0.26));let bulb=m.add(Sphere::new(0.075));let red=materials.add(StandardMaterial{base_color:Color::srgb(0.65,0.025,0.015),emissive:LinearRgba::new(2.,0.04,0.02,1.),..default()});let amber=material(&mut materials,[0.38,0.20,0.04],0.5);let green_signal=material(&mut materials,[0.04,0.22,0.08],0.5);
    let kit=landscape::Kit::new(&mut m,&mut materials,&env.visual,state.quality,state.season);
    
    if state.quality==2{for node in &nodes{if node.arms.len()<3||!node.arms.iter().all(|a|a.core[1]-a.core[0]>=5.6){continue}
        for a in &node.arms{let d=a.d;let n=normal(d);let q=node.p+d*(junction_reach(node)+1.2)+n*(a.core[1]+0.35);let p=Vec3::new(q.x,0.,q.y);let forward=Vec3::new(d.x,0.,d.y);
            c.spawn((StreetMesh,DetailLod::near(p,250.),Mesh3d(pole.clone()),MeshMaterial3d(pole_mat.clone()),Transform::from_translation(p+Vec3::Y*1.65).with_scale(Vec3::new(0.8,0.55,0.8))));
            c.spawn((StreetMesh,DetailLod::near(p,250.),Mesh3d(signal.clone()),MeshMaterial3d(pole_mat.clone()),Transform::from_translation(p+Vec3::Y*3.25).with_rotation(Quat::from_rotation_y(forward.x.atan2(forward.z)))));
            for (height,mat) in [(3.49,&red),(3.25,&amber),(3.01,&green_signal)]{c.spawn((StreetMesh,DetailLod::near(p,250.),Mesh3d(bulb.clone()),MeshMaterial3d(mat.clone()),Transform::from_translation(p+Vec3::Y*height+forward*0.14).with_scale(Vec3::new(1.,1.,0.5))));}
        }
    }}
    for (i,s) in state.streets.iter().enumerate(){
        if s.points.len()<2{continue}let p=&s.profile;let core=p.core()/2.;let mut offset:f32=0.;
        let spans = p.section.as_ref().map(|section| section.spans().collect::<Vec<_>>());
        let planting = if let Some(spans) = &spans {
            spans.iter().filter(|span| span.kind == BandKind::Planting && span.max-span.min >= 1.5)
                .map(|span| (span.center(), span.max-span.min)).collect::<Vec<_>>()
        } else if p.green >= 1.5 {
            let center = core + p.parking + p.bike + p.green / 2.0;
            vec![(-center, p.green), (center, p.green)]
        } else { Vec::new() };

        for j in 0..s.points.len()-1{let a=s.points[j];let b=s.points[j+1];let len=a.distance(b);if len<0.05{continue}let d=(b-a)/len;let n=normal(d);let seg=Segment{street:i,a,b,offset,len};
            for (lo,hi) in if is_ring_arc(s){vec![(0.,len)]}else{gaps(&seg,&nodes,s.layer)}{
                let aa=a+d*lo;let bb=a+d*hi;let na=if lo<0.01{join(&s.points,j)}else{n};let nb=if hi>len-0.01{join(&s.points,j+1)}else{n};
                if let Some(spans) = &spans {
                    draw_cross_section(&mut batches, spans, aa, bb, na, nb, offset + lo);
                } else {
                ribbon(&mut batches[0],aa,bb,na,nb,-core,core,0.12);
                for side in [-1.,1.]{
                    let mut edge=core;
                    for (width,mat,y) in [(p.parking,3,0.125),(p.bike,7,0.14),(p.green,2,0.10),(p.sidewalk,1,0.16)]{let l=(edge*side).min((edge+width)*side);let r=(edge*side).max((edge+width)*side);ribbon(&mut batches[mat],aa,bb,na,nb,l,r,y);edge+=width;}
                    if p.bus||p.brt{let l=((core-p.transit_width()/2.)*side).min(core*side);let r=((core-p.transit_width()/2.)*side).max(core*side);ribbon(&mut batches[if p.brt{10}else{4}],aa,bb,na,nb,l,r,0.132);}
                    if p.parking>0.2{let o=side*(core+p.parking);ribbon(&mut batches[5],aa,bb,na,nb,o-0.045,o+0.045,0.145);}
                    if p.sidewalk>0.1{let o=side*(core+p.parking+p.bike+p.green);ribbon(&mut batches[1],aa,bb,na,nb,o-0.07,o+0.07,0.19);}
                }
                if p.rail>0{let rw=p.rail_width()/2.;ribbon(&mut batches[8],aa,bb,na,nb,-rw,rw,0.136);if state.quality==2&&p.rail==2{let mut t=((offset+lo)/0.65).ceil()*0.65-offset;while t+0.14<hi{for side in [-1.,1.]{let o=side*rw/2.;ribbon(&mut batches[3],a+d*t,a+d*(t+0.14),n,n,o-1.10,o+1.10,0.149);}t+=0.65;}}}
                let mut t=((offset+lo)/7.).ceil()*7.-offset;
                while t+2.<hi{for lane in 1..p.lanes{let left=p.lanes/2;let mut o=lane as f32*p.lane_width-p.lanes as f32*p.lane_width/2.;if p.rail>0{if lane==left{continue}o=if lane<left{-p.rail_width()/2.-(left-lane) as f32*p.lane_width}else{p.rail_width()/2.+(lane-left) as f32*p.lane_width};}ribbon(&mut batches[5],a+d*t,a+d*(t+2.),n,n,o-0.055,o+0.055,0.145);}t+=7.;}
                if p.parking>0.5{let mut t=((offset+lo)/6.).ceil()*6.-offset;while t+0.15<hi{for side in [-1.,1.]{let l=(side*core).min(side*(core+p.parking));let r=(side*core).max(side*(core+p.parking));ribbon(&mut batches[5],a+d*t,a+d*(t+0.12),n,n,l,r,0.145);}t+=6.;}}
                }
                if !planting.is_empty() {
                    let mut t = ((offset + lo + 3.0) / 12.0).ceil() * 12.0 - offset;
                    while t < hi - 3.0 {
                        for &(lateral, width) in &planting {
                            let q = a + d * t + n * lateral;
                            let pos = Vec3::new(q.x, 0.0, q.y);
                            let radius = (width * 0.62).clamp(0.9, 2.5);
                            if state.quality==2 && env.visual.furniture && env.visual.drawing()!=Style::Diagram && width>=1.1 && t+10.<hi && ((offset+t)/12.).round() as i32%3==0{
                                ribbon(&mut batches[1],q+d*2.7,q+d*9.3,n,n,-width/2.,width/2.,0.158);
                                kit.seat(&mut c,q+d*6.,-d*lateral.signum(),true);
                            }else if width>=1.4 && t+10.<hi{
                                kit.verge(&mut c,q+d*6.,d);
                            }
                            let (trunk,crown,bark,leaves)=kit.tree(pos);
                            spawn_tree(&mut c,&library,&env.visual,state.quality,true,pos,(2.+radius*2.35)/6.,trunk,crown,bark,leaves,Transform::from_translation(pos+Vec3::Y*1.2),Transform::from_translation(pos+Vec3::Y*(2.0+radius)).with_scale(Vec3::new(radius,radius*1.35,radius)));
                        }
                        t += 12.0;
                    }
                }
                if p.direction != Direction::Both {
                    let travel = spans.as_ref().map_or_else(
                        || (p.lanes > 0).then_some(0.0),
                        |spans| spans.iter().find(|span| span.kind == BandKind::Travel).map(|span| span.center()),
                    );
                    if let Some(lateral) = travel {
                        let mut t = ((offset + lo + 2.0) / 22.0).ceil() * 22.0 - offset;
                        let heading = if p.direction == Direction::Forward { d } else { -d };
                        while t < hi - 2.0 {
                            let q = a + d * t + n * lateral;
                            batches[5].polygon(&[q + heading * 0.9, q - heading * 0.5 - n * 0.38, q - heading * 0.5 + n * 0.38], 0.168);
                            t += 22.0;
                        }
                    }
                }
                if state.quality>0&&p.lamps{let spacing=p.lamp_spacing.clamp(6.,60.);let mut t=((offset+lo+1.)/spacing).ceil()*spacing-offset;while t<hi-1.{
                    let side=if ((offset+t)/spacing).round() as i32%2==0{1.}else{-1.};let lateral = if spans.is_some() { let bounds=p.bounds(); if side>0.0 {bounds[1]-0.25} else {bounds[0]+0.25} } else {side*(core+p.parking+p.bike+p.green+0.35)};let q=a+d*t+n*lateral;let pos=Vec3::new(q.x,0.,q.y);let toward=Vec3::new(-n.x*side,0.,-n.y*side);let tip=pos+Vec3::Y*6.05+toward*1.35;
                    c.spawn((StreetMesh,DetailLod::medium(pos,1000.),Mesh3d(pole.clone()),MeshMaterial3d(pole_mat.clone()),Transform::from_translation(pos+Vec3::Y*3.)));
                    c.spawn((StreetMesh,DetailLod::medium(pos,600.),Mesh3d(arm.clone()),MeshMaterial3d(pole_mat.clone()),Transform::from_translation(pos+Vec3::Y*6.+toward*0.675).with_rotation(Quat::from_rotation_arc(Vec3::Y,toward))));
                    c.spawn((StreetMesh,DetailLod::medium(pos,600.),Mesh3d(head.clone()),MeshMaterial3d(pole_mat.clone()),Transform::from_translation(tip).with_rotation(Quat::from_rotation_y(toward.x.atan2(toward.z)))));
                    c.spawn((StreetMesh,DetailLod::near(pos,140.),Mesh3d(base.clone()),MeshMaterial3d(pole_mat.clone()),Transform::from_translation(pos+Vec3::Y*0.325)));
                    c.spawn((StreetMesh,LampLens,DetailLod::medium(pos,600.),Mesh3d(lens.clone()),MeshMaterial3d(lamp_mat.clone()),Transform::from_translation(tip-Vec3::Y*0.085).with_rotation(Quat::from_rotation_y(toward.x.atan2(toward.z)))));
                    c.spawn((StreetMesh,StreetLight,PointLight{intensity:0.,range:42.,radius:0.25,color:Color::srgb(1.,0.86,0.68),shadows_enabled:false,..default()},Transform::from_translation(tip-Vec3::Y*0.15)));t+=spacing;}}

            }
            // Keep tracks visually continuous over the trimmed street approaches and surface junctions.
            if let Some(spans) = &spans {
                let na = join(&s.points,j); let nb = join(&s.points,j+1);
                for span in spans.iter().filter(|span| span.kind.is_track()) {
                    let gauge = 0.7175_f32.min((span.max-span.min)*0.35);
                    for rail in [-gauge,gauge] {
                        let o=span.center()+rail; ribbon(&mut batches[9],a,b,na,nb,o-0.04,o+0.04,0.17);
                    }
                }
            } else if p.rail>0{let rw=p.rail_width()/2.;let na=join(&s.points,j);let nb=join(&s.points,j+1);for side in [-1.,1.]{for rail in [-0.7175,0.7175]{let o=side*rw/2.+rail;ribbon(&mut batches[9],a,b,na,nb,o-0.04,o+0.04,0.17);}}}
            offset+=len;
        }
    }
    if env.visual.traffic_signs&&state.quality>0 {
        let mut signs=std::array::from_fn(|_|Batch::default());
        let posts=draw_traffic_signs(&state.streets,&nodes,&mut signs);
        if !posts.is_empty(){
            let mesh=m.add(Cylinder::new(0.044,1.));
            for (pos,height) in posts{
                c.spawn((StreetMesh,StreetDetail,Mesh3d(mesh.clone()),MeshMaterial3d(pole_mat.clone()),
                    Transform::from_xyz(pos.x,height*0.5,pos.y).with_scale(Vec3::new(1.,height,1.))));
            }
            for (batch,rgb) in signs.into_iter().zip([[0.75,0.035,0.025],[0.93,0.93,0.91],[0.07,0.07,0.07],[0.025,0.22,0.60]]){
                if let Some(mesh)=batch.mesh(){c.spawn((StreetMesh,StreetDetail,Mesh3d(m.add(mesh)),MeshMaterial3d(material(&mut materials,rgb,0.75))));}
            }
        }
    }
    for (idx,(batch,rgb)) in batches.into_iter().zip([[0.16,0.17,0.18],[0.61,0.59,0.55],[0.30,0.43,0.23],[0.24,0.25,0.25],[0.49,0.20,0.16],[0.92,0.90,0.80],[0.12,0.40,0.65],[0.20,0.43,0.32],[0.36,0.35,0.32],[0.66,0.69,0.70],[0.59,0.31,0.20]]).enumerate(){if state.quality==0&&matches!(idx,5|9){continue}if let Some(mut mesh)=batch.mesh(){let rgb=if idx==2&&state.season==3{[0.76,0.80,0.81]}else if idx==2&&state.season==2{[0.43,0.38,0.23]}else{rgb};let mat=if matches!(idx,0|1|2|3|8)&&!(idx==2&&state.season==3){let role=match idx{0|3=>0,1=>1,2=>2,_=>6};let mat=library.material(&env.visual,role,state.quality,rgb,0.92);materials.add(mat)}else{material(&mut materials,if env.visual.drawing()==Style::White{[0.87;3]}else{rgb},if idx==9{0.38}else{0.92})};
        if materials.get(&mat).is_some_and(|m|m.normal_map_texture.is_some()) {
            let _=mesh.generate_tangents();
        }
        let mut entity=c.spawn((StreetMesh,Mesh3d(m.add(mesh)),MeshMaterial3d(mat)));if matches!(idx,5|9){entity.insert(StreetDetail);}}}
}
fn draw_cross_section(
    batches: &mut [Batch; 11],
    spans: &[BandSpan],
    a: Vec2,
    b: Vec2,
    na: Vec2,
    nb: Vec2,
    station: f32,
) {
    for span in spans {
        let (material, height) = match span.kind {
            BandKind::Travel => (0, 0.12),
            BandKind::Bus => (4, 0.132),
            BandKind::Brt => (10, 0.132),
            BandKind::Tram | BandKind::Rail => (8, 0.136),
            BandKind::Cycle => (7, 0.14),
            BandKind::Parking => (3, 0.125),
            BandKind::Median | BandKind::Sidewalk => (1, 0.16),
            BandKind::Planting => (2, 0.10),
        };
        ribbon(&mut batches[material], a, b, na, nb, span.min, span.max, height);
    }
    let length = a.distance(b);
    let direction = (b - a).normalize_or_zero();
    let n = normal(direction);
    for pair in spans.windows(2) {
        if pair.iter().all(|span| span.kind == BandKind::Travel) {
            let boundary = pair[0].max;
            let mut t = (station / 7.0).ceil() * 7.0 - station;
            while t + 2.0 < length {
                ribbon(&mut batches[5], a + direction * t, a + direction * (t + 2.0), n, n, boundary - 0.05, boundary + 0.05, 0.145);
                t += 7.0;
            }
        }
    }
    for span in spans.iter().filter(|span| span.kind == BandKind::Parking) {
        let mut t = (station / 6.0).ceil() * 6.0 - station;
        while t + 0.12 < length {
            ribbon(&mut batches[5], a + direction * t, a + direction * (t + 0.12), n, n, span.min, span.max, 0.145);
            t += 6.0;
        }
    }
}

#[cfg(test)]mod tests{use super::*;
#[test]fn cross(){assert_eq!(crossing(Vec2::new(-1.,0.),Vec2::new(1.,0.),Vec2::new(0.,-1.),Vec2::new(0.,1.)),Some((0.5,0.5)));}
#[test]fn transport_profile(){let p=Profile{lanes:2,bike:2.,brt:true,rail:1,..Default::default()};assert!((p.total()-28.5).abs()<0.01);}
#[test]fn profile(){let p=Profile{parking:2.,green:1.,bus:true,..Default::default()};assert!((p.total()-23.).abs()<0.01);}
#[test]fn curve(){let p=quadratic(Vec2::ZERO,Vec2::new(5.,5.),Vec2::new(10.,0.));assert_eq!(p[0],Vec2::ZERO);assert_eq!(*p.last().unwrap(),Vec2::new(10.,0.));}
#[test]fn t_junction(){
    let streets=vec![Street{source:None,id:new_id(),points:vec![Vec2::new(-40.,0.),Vec2::new(40.,0.)],profile:Profile::default(),name:"A".into(),layer:0},Street{source:None,id:new_id(),points:vec![Vec2::ZERO,Vec2::new(0.,40.)],profile:Profile::default(),name:"B".into(),layer:0}];
    let segs=streets.iter().enumerate().map(|(i,s)|Segment{street:i,a:s.points[0],b:s.points[1],offset:0.,len:s.points[0].distance(s.points[1])}).collect::<Vec<_>>();
    let n=intersections(&segs,&streets);assert_eq!(n.len(),1);assert_eq!(n[0].arms.len(),3);
    let p=junction_polygon(&n[0],false);assert!(p.iter().all(|v|v.is_finite()));let mut batch=Batch::default();batch.polygon(&p,0.1);assert!(batch.mesh().is_some());
}

#[test]fn acute_junction(){
    let a=Street{source:None,id:new_id(),points:vec![Vec2::new(-120.,0.),Vec2::new(120.,0.)],profile:Profile::default(),name:"A".into(),layer:0};
    let d=Vec2::new(0.94,0.342)*120.;
    let b=Street{source:None,id:new_id(),points:vec![-d,d],profile:Profile::default(),name:"B".into(),layer:0};
    let streets=vec![a,b];let segs=streets.iter().enumerate().map(|(i,s)|Segment{street:i,a:s.points[0],b:s.points[1],offset:0.,len:s.points[0].distance(s.points[1])}).collect::<Vec<_>>();
    let nodes=intersections(&segs,&streets);assert_eq!(nodes.len(),1);assert!(junction_reach(&nodes[0])>10.);
    let p=junction_polygon(&nodes[0],true);assert!(p.len()>=3&&p.iter().all(|v|v.is_finite()));let mut batch=Batch::default();batch.polygon(&p,0.1);assert!(batch.mesh().is_some());
}


#[test]fn vertex_t_contact(){let a=Vec2::new(0.,0.);let b=Vec2::new(50.,0.);let c=Vec2::new(50.1,0.12);let d=Vec2::new(50.,50.);assert!(junction_contact(a,b,c,d).is_some());}

#[test]fn structure_approach_creates_t(){
    let street=Street{source:None,id:new_id(),points:vec![Vec2::new(-40.,0.),Vec2::new(40.,0.)],profile:Profile::default(),name:"street".into(),layer:0};let segs=[Segment{street:0,a:street.points[0],b:street.points[1],offset:0.,len:80.}];let mut nodes=vec![];
    add_structure_junctions(&mut nodes,&segs,&[street],&[(Vec2::ZERO,Vec2::Y,Profile::default())]);assert_eq!(nodes.len(),1);assert_eq!(nodes[0].arms.len(),3);
}

#[test]fn vertex_t_junction_has_three_arms(){
    let a=Street{source:None,id:new_id(),points:vec![Vec2::new(-40.,0.),Vec2::ZERO,Vec2::new(40.,0.)],profile:Profile::default(),name:"through".into(),layer:0};
    let b=Street{source:None,id:new_id(),points:vec![Vec2::ZERO,Vec2::new(0.,50.)],profile:Profile::default(),name:"branch".into(),layer:0};
    let streets=vec![a,b];let segs=streets.iter().enumerate().flat_map(|(i,s)|s.points.windows(2).map(move|w|Segment{street:i,a:w[0],b:w[1],offset:0.,len:w[0].distance(w[1])})).collect::<Vec<_>>();
    let n=intersections(&segs,&streets);assert_eq!(n.len(),1);assert_eq!(n[0].arms.len(),3);
}

#[test]
fn asymmetric_section_matches_geometry_and_picking() {
    let profile = Profile {
        section: Some(CrossSection {
            left: vec![Band::new(BandKind::Travel, 3.0), Band::new(BandKind::Cycle, 2.0)],
            right: vec![Band::new(BandKind::Sidewalk, 1.5)],
            ..Default::default()
        }),
        ..Default::default()
    };
    let street = Street {source:None,
        id: new_id(), points: vec![Vec2::ZERO, Vec2::new(30.0, 0.0)],
        profile, name: "Асимметричный".into(), layer: 0,
    };
    let spokes: Vec<_> = street.profile.section.as_ref().unwrap().spans().collect();
    let mut batches = std::array::from_fn(|_| Batch::default());
    draw_cross_section(&mut batches, &spokes, street.points[0], street.points[1], Vec2::Y, Vec2::Y, 0.0);
    assert!(batches[7].p.iter().all(|p| (-5.0..=-3.0).contains(&p[2])));
    assert!(batches[7].p.iter().any(|p| p[2] == -5.0));
    assert_eq!(select(Vec2::new(15.0, -4.5), std::slice::from_ref(&street)), Some(0));
    assert_eq!(select(Vec2::new(15.0, 4.5), std::slice::from_ref(&street)), None);
    assert_eq!(Arm::new(Vec2::NEG_X, &street.profile, true).outer, [-1.5, 5.0]);
}

#[test]
fn junction_edits_follow_the_same_approaches_and_shape_the_corner() {
    let a = Street {source:None,
        id: new_id(), points: vec![Vec2::new(-30.0,0.0),Vec2::new(30.0,0.0)],
        profile: Profile::default(), name: "Основной".into(), layer: 0,
    };
    let mut b = a.clone();
    b.id = new_id();
    b.points = vec![Vec2::ZERO, Vec2::new(0.0,30.0)];
    let build = |b: &Street| {
        let streets = [a.clone(), b.clone()];
        let segments: Vec<_> = streets.iter().enumerate().map(|(street,s)| Segment{
            street,a:s.points[0],b:s.points[1],offset:0.0,len:s.points[0].distance(s.points[1]),
        }).collect();
        intersections(&segments,&streets)
    };
    let mut nodes = build(&b);
    let node = &nodes[0];
    let [from,to] = [ApproachKey{street:a.id,reversed:false}, ApproachKey{street:b.id,reversed:false}];
    let mut edit = JunctionEdit {
        id:new_id(),anchor:node.p,approaches:node.approaches().unwrap(),no_crosswalk:[to].into(),corners:vec![],prohibited:Default::default(),refuges:Default::default(),turn_lanes:Default::default(),
    };
    edit.set_radius(from,to,Some(12.0));
    assert!(edit.valid());
    let original = junction_polygon(node,true);
    assert_eq!(apply_junction_edits(&mut nodes,std::slice::from_ref(&edit)),0);
    assert!(nodes[0].edit.as_ref().unwrap().no_crosswalk.contains(&to));
    assert_ne!(original,junction_polygon(&nodes[0],true));
    let arms = nodes[0].sorted_arms();
    let arm = arms.iter().find(|arm|arm.key==Some(from)).unwrap();
    let next = arms.iter().find(|arm|arm.key==Some(to)).unwrap();
    let corner = CornerGeometry::new(arm,next,arm.outer,next.outer).unwrap();
    let mut arc = Vec::new();
    assert!(corner.append(&mut arc,Vec2::ZERO,12.0,junction_reach(&nodes[0])));
    let expected = 5.25+12.0;
    assert!((arc[0].x-expected).abs()<0.001 && (arc.last().unwrap().y-expected).abs()<0.001);
    for point in &mut b.points { point.x += 3.0; }
    assert_eq!(apply_junction_edits(&mut build(&b),std::slice::from_ref(&edit)),0);
    b.layer = 1;
    assert_eq!(apply_junction_edits(&mut build(&b),std::slice::from_ref(&edit)),1);
}

#[test]
fn one_way_approaches_and_ramp_connections_respect_direction_and_level() {
    let profile=Profile{direction:Direction::Forward,lanes:2,..default()};
    assert!(Arm::new(Vec2::X,&profile,false).outbound);
    assert!(!Arm::new(Vec2::X,&profile,false).inbound);
    assert!(Arm::new(Vec2::NEG_X,&profile,true).inbound);
    assert!(!Arm::new(Vec2::NEG_X,&profile,true).outbound);
    let at_grade=Street{source:None,id:7,name:"Test".into(),points:vec![Vec2::new(0.,-5.),Vec2::new(0.,5.)],profile,layer:0};
    let mut elevated=at_grade.clone();
    elevated.layer=1;
    assert!(ramp_endpoint(Vec2::ZERO,std::slice::from_ref(&elevated),1.).is_none());
    assert_eq!(ramp_endpoint(Vec2::ZERO,std::slice::from_ref(&at_grade),1.),Some((7,Vec2::ZERO)));
    assert!(ramp_has_extra_crossing(&[Vec2::new(-8.,0.),Vec2::new(8.,0.)],&[at_grade]));
    assert!(!ramp_has_extra_crossing(&[Vec2::new(-8.,0.),Vec2::new(8.,0.)],&[elevated]));
}

#[test]
fn traffic_signs_follow_street_rules() {
    let road=Street{source:None,id:7,name:"Пример".into(),points:vec![Vec2::ZERO,Vec2::X*40.],layer:0,
        profile:Profile{direction:Direction::Forward,speed_limit_kph:Some(30),..default()}};
    let mut plates=std::array::from_fn(|_|Batch::default());
    let posts=draw_traffic_signs(&[road],&[],&mut plates);
    assert_eq!(posts.len(),2);
    assert!(plates.iter().all(|plate|!plate.idx.is_empty()));
}
}

#[test]
fn ramp_curve_and_crossing_guard(){
    let mut roads=StreetEditor::default();
    for x in [0.,50.] {roads.add(vec![Vec2::new(x,-30.),Vec2::new(x,30.)]);}
    let a=ramp_endpoint(Vec2::new(1.,0.),&roads.streets,6.).unwrap();
    let b=ramp_endpoint(Vec2::new(49.,0.),&roads.streets,6.).unwrap();
    assert_ne!(a.0,b.0);
    let curve=quadratic(a.1,Vec2::new(25.,8.),b.1);
    assert!(!ramp_has_extra_crossing(&curve,&roads.streets));
    roads.add_with_profile(curve.clone(),ramp_profile());
    let g=build_network(&roads.streets,&[],&[]);
    let at=|q:Vec2|g.nodes.iter().position(|(p,_)|q.distance(*p)<0.35).unwrap();
    assert!(g.drive(&roads,at(a.1),at(b.1)).is_some());
    assert!(g.drive(&roads,at(b.1),at(a.1)).is_none());
    roads.streets.pop();
    roads.add(vec![Vec2::new(25.,-30.),Vec2::new(25.,30.)]);
    assert!(ramp_has_extra_crossing(&curve,&roads.streets));
}

#[derive(Clone,PartialEq,serde::Serialize,serde::Deserialize)]
pub struct RingRecord{center:Vec2,radius:f32,before:Vec<Street>,after:Vec<Street>}

pub(crate) fn is_ring_arc(s:&Street)->bool{
    s.profile.direction==Direction::Forward && s.points.len()>=8 &&
        ["Кольцо ","Турбо · внешняя ","Турбо · спираль "].iter()
            .any(|prefix|s.name.strip_prefix(*prefix).is_some_and(|v|v.parse::<usize>().is_ok()))
}
impl StreetEditor{
    fn remember_ring(&mut self,roads:&[Street],center:Vec2,radius:f32){
        let before=self.streets.iter().zip(roads).filter(|(a,b)|a!=b).map(|(a,_)|a.clone()).collect::<Vec<_>>();
        let after=roads.iter().enumerate().filter(|(i,b)|self.streets.get(*i)!=Some(*b)).map(|(_,b)|b.clone()).collect();
        self.rings.push(RingRecord{center,radius,before,after});
    }
    fn restore_ring(&mut self,i:usize){
        let r=self.rings.remove(i);
        self.streets.retain_mut(|s|{
            if let Some(old)=r.before.iter().find(|a|a.id==s.id){*s=old.clone();true}
            else{!r.after.iter().any(|a|a.id==s.id)}
        });
        self.selected=None;self.selected_junction=Some(r.center);self.dirty=true;
    }
}

#[test]fn indexed_street_snap_and_pick_matches_exhaustive(){let mut s=StreetEditor::default();for i in 0..40 {s.streets.push(Street{source:None,id:i+1,points:vec![Vec2::new(i as f32*30.,-10.),Vec2::new(i as f32*30.,50.),Vec2::new(i as f32*30.+7.,68.)],profile:Profile::default(),name:String::new(),layer:0});}s.junction_points=vec![Vec2::ZERO,Vec2::new(30.,50.)];s.snap_index.rebuild(&s.streets,&s.junction_points,s.revision);for x in (0..1200).step_by(7){for y in [-11.,0.,45.,60.,80.]{let p=Vec2::new(x as f32,y);s.dirty=false;let got=s.snap_candidate(p,None,true);let picked=s.select_indexed(p);s.dirty=true;assert_eq!(got,s.snap_candidate(p,None,true));assert_eq!(picked,select(p,&s.streets));}}}
