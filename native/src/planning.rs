#[path="masterplan.rs"] pub(crate) mod masterplan;
#[path="agent.rs"] pub(crate) mod agent;
#[path="audit.rs"] pub(crate) mod audit;
#[path="intelligence.rs"] mod intelligence;
#[path="generator.rs"] mod generator;
#[path="architecture.rs"] pub mod architecture;
#[path="lowrise.rs"] pub mod lowrise;
#[path="amenity.rs"] pub(crate) mod amenity;
pub use generator::demo as generator_demo;
#[path="precision.rs"] mod precision;
#[path="tiles.rs"] mod tiles;
#[path="blocks.rs"] mod blocks;
#[path="spatial.rs"] mod spatial;
#[path="building_spatial.rs"] mod building_spatial;
#[path="fixtures.rs"] mod fixtures;
pub use fixtures::seed_benchmark;
#[path="workspace.rs"]
mod workspace;
pub use workspace::Desk;
use workspace::{chart,floor_mix};
#[path="walk.rs"]
mod walk;
#[path="flows.rs"]
mod flows;
#[path="access.rs"]
mod access;
#[path="analytics.rs"] mod analytics;
#[path="modeling.rs"] pub(crate) mod modeling;
#[path="districts.rs"] pub(crate) mod districts;
pub use access::Tool as WalkTool;
#[path="massing.rs"]
pub mod massing;
#[path="elevations.rs"]
mod elevations;
#[path="envelope.rs"]
mod envelope;
#[path="atlas.rs"]
mod atlas;
pub use atlas::*;
use super::*;
use bevy::window::PrimaryWindow;
use geo::{Area,BooleanOps,BoundingRect,Contains,ConvexHull,Intersects,Coord as GCoord,LineString,MultiPolygon,Polygon};
use bevy_egui::egui;

#[derive(Clone,Copy,PartialEq,Eq,Default,serde::Serialize,serde::Deserialize)]
pub enum PlanTool{#[default] None,Zone,Parking,Bridge,Viaduct,Tunnel,Select,Boundary,Stop,Vertex,Junction,Building,Amenity,Surface}
#[derive(Clone,Copy,PartialEq,Eq,Debug,Default,serde::Serialize,serde::Deserialize)]
pub enum LandUse{#[default] Residential,Mixed,Commercial,Industrial,Park,Public}
impl LandUse{pub(crate) fn name(self)->&'static str{match self{Self::Residential=>"Жильё",Self::Mixed=>"Смешанная",Self::Commercial=>"Коммерческая",Self::Industrial=>"Промышленная",Self::Park=>"Парки и зелень",Self::Public=>"Общественная"}}}
#[derive(Clone,Copy,Debug,PartialEq,Eq,Default,serde::Serialize,serde::Deserialize)]
pub enum Morphology{#[default] Perimeter,Random,Point,Corridor,Cluster,Towers,Hybrid,Townhouse,Detached}
impl Morphology{pub fn name(self)->&'static str{match self{Self::Perimeter=>"Периметр / двор",Self::Random=>"Переменная",Self::Point=>"Точечная",Self::Corridor=>"Линейная",Self::Cluster=>"Группа",Self::Towers=>"Башни",Self::Hybrid=>"Пластины и башни",Self::Townhouse=>"Таунхаусы",Self::Detached=>"Отдельные дома"}}}
#[derive(Clone,Debug,serde::Serialize,serde::Deserialize)]
pub struct ZoneSpec{#[serde(default)] pub rules:generator::Rules,#[serde(default)] pub caption:String,#[serde(default)] pub court_program:u8,#[serde(default)] pub palette:u8,#[serde(default="courtyard_default")] pub courtyard:bool,pub use_type:LandUse,pub far:f32,pub height:f32,pub setback:f32,pub green:f32,pub coverage:f32,pub lot:f32,pub floor:f32,pub tree_spacing:f32,pub morphology:Morphology,pub fire_width:f32,pub seed:u32,pub random_trees:bool,pub perimeter_depth:f32,pub auto_fire:bool}
fn courtyard_default()->bool{true}
impl Default for ZoneSpec{fn default()->Self{Self{rules:default(),caption:String::new(),court_program:2,palette:0,courtyard:true,use_type:LandUse::Residential,far:2.,height:21.,setback:3.,green:0.25,coverage:0.55,lot:16.,floor:3.2,tree_spacing:8.,morphology:Morphology::Perimeter,fire_width:6.,seed:17,random_trees:true,perimeter_depth:12.,auto_fire:true}}}
impl ZoneSpec{fn preset(kind:LandUse)->Self{let mut p=Self{use_type:kind,..default()};match kind{LandUse::Mixed=>{p.far=3.;p.height=30.;p.green=0.2;},LandUse::Commercial=>{p.far=4.;p.height=42.;p.green=0.15;},LandUse::Industrial=>{p.far=0.8;p.height=12.;p.lot=30.;},LandUse::Park=>{p.far=0.;p.green=1.;p.coverage=0.;},LandUse::Public=>{p.far=1.2;p.height=18.;p.green=0.4;},_=>{}}p}}
#[derive(Clone,serde::Serialize,serde::Deserialize)]
pub struct Zone{pub id:u64,poly:Vec<Vec2>,spec:ZoneSpec}
#[derive(Clone,serde::Serialize,serde::Deserialize)]
pub struct Structure{pub id:u64,a:Vec2,b:Vec2,height:f32,kind:PlanTool,profile:Profile,span:f32,pier_width:f32,deck:f32,grade:f32,railing:bool,style:u8}
#[derive(Clone,serde::Serialize,serde::Deserialize)]struct Stop{id:u64,p:Vec2,mode:u8,shelter:bool}
#[derive(Default,Clone)]
pub struct ZoneMetrics{pub migrated:usize,pub unmatched:usize,pub paths:Vec<[Vec2;2]>,pub public_area:f64,pub entrance_demand:usize,pub parcels:Vec<Vec<Vec2>>,pub overlap:f64,pub pin_conflicts:usize,pub invalid:bool,pub gross:f64,pub net:f64,pub floor:f64,pub footprint:f64,pub green:f64,pub buildings:usize,pub fire_area:f64,pub fire_connections:usize,pub fire_unconnected:usize,pub fire_turning:usize,pub fire_width:f32}
#[derive(Default,Clone)]
pub struct PlanMetrics{pub zones:Vec<ZoneMetrics>,pub parking_area:f64,pub stalls:usize,pub accessible_stalls:usize,pub parking_lots:Vec<[usize;2]>,parking_access:Vec<ParkingCheck>,pub elevated:f32,pub tunnel:f32,pub stops:usize,pub structure_links:usize,pub network:NetworkStats,pub floor_uses:[f64;6]}
#[derive(Clone,Copy,PartialEq,Eq)]
enum Pick{Zone(usize),Parking(usize),Structure(usize),Stop(usize),Street(usize),Boundary,Building(u64)}
#[derive(Clone,Default)]
struct ParkingCheck {
    street: Option<String>,
    drive_length:f32,
    exits:usize,
    routes: Vec<Vec<Vec2>>,
}

#[derive(Resource)]
pub struct Planning{building_visual_dirty:bool,building_audit_dirty:bool,building_pick_index:building_spatial::BuildingIndex,pub(crate) model_revision:u64,pub(crate) district_revision:u64,pub(crate) wiki:Option<crate::wiki::Book>,pub(crate) wiki_ui:crate::wiki::Panel,pub(crate) simulation_inputs:Option<crate::simulation::ProjectInputs>,pub(crate) phases:urbanthat_sim::phases::Book,pub(crate) phase_ui:crate::phases::Panel,audit_stamp:u64,audit_plates:Vec<f64>,pub strategy:Strategy,pub brief_open:bool,pub district_ui:districts::Panel,pub(crate) districts:crate::shared_project::Shared<Vec<districts::Feature>>,legal_layers:districts::LegalLayers,analysis:analytics::Panel,pub deck_profile:Option<Profile>,layers:precision::Layers,precision:precision::Panel,walks:Vec<[Vec2;2]>,survey:access::Survey,tree_clearance:std::collections::HashMap<(i32,i32),Vec<usize>>,parking_entrances:std::collections::BTreeMap<u64,Vec2>,pick_parking_entrance:Option<u64>,pub tool:PlanTool,pub draft:Vec<Vec2>,pub hover:Option<Vec2>,pub spec:ZoneSpec,pub height:f32,building_height:f32,building_floors:usize,building_typology:Option<lowrise::Typology>,building_rectangle:bool,rectangle_drag:bool,building_roof:lowrise::RoofSpec,pub(crate) amenity_draft:amenity::AssetSpec,building_query:String,list_category:Desk,pub dirty:bool,pub stats_open:bool,pub show_zones:bool,pub show_tunnels:bool,zones:Vec<Zone>,parking:Vec<Vec<Vec2>>,structures:Vec<Structure>,selected:Option<Pick>,pub metrics:PlanMetrics,last_revision:u64,pub notice:String,pub existing_footprints:Vec<Vec<Vec2>>,pub boundary:Vec<Vec2>,pub boundary_source:Option<ObjectSource>,stops:Vec<Stop>,stop_mode:u8,bridge_span:f32,bridge_pier:f32,bridge_deck:f32,bridge_grade:f32,bridge_railing:bool,bridge_style:u8,pub stats_tab:u8,stats_filter:usize,pub last_quality:u8,road_cache:Vec<Polygon<f64>>,road_cache_revision:u64,mobility_cache:[f64;12],existing_count:usize,existing_area:f64,drag:Option<(usize,Vec<Vec2>)>,pub imported_buildings:Vec<(Vec<Vec2>,f32)>,buildings:Vec<BuildingRecord>,building_overrides:std::collections::BTreeMap<u64,BuildingSpec>,deleted_buildings:std::collections::BTreeSet<u64>,network:NetworkGraph,parking_ids:Vec<u64>,boundary_id:u64,building_ids:std::collections::BTreeMap<u64,u64>,pinned:crate::shared_project::Shared<std::collections::BTreeMap<u64,BuildingRecord>>,pub groups:std::collections::BTreeMap<u64,u64>,pub locked:std::collections::BTreeSet<u64>,pub layer_mask:u8,pub multi:Vec<u64>,pub transform_delta:Vec2,pub transform_angle:f32,clipboard:Vec<ClipboardObject>}
impl Planning {
    pub(crate) fn simulation_configured(&self)->bool { self.simulation_inputs.is_some() }
    pub(crate) fn simulation_input(&self, streets:&StreetEditor)->crate::simulation::Input {
        let refs=self.simulation_inputs.as_ref().map(|m|m.refs()).unwrap_or_default();
        crate::simulation::Input { streets:streets.streets.clone(), decks:self.structures.iter().map(|s|crate::simulation::Deck{id:s.id,a:s.a,b:s.b,profile:s.profile.clone(),raised:s.raised()}).collect(), turns:streets.applied_rules().map(|(p,r)|(p,r.clone())).collect(), places:self.districts.iter().filter(|d|d.kind==districts::Kind::SettlementPoint||refs.contains(&d.id)).cloned().collect(), configured:self.simulation_configured(),model:self.simulation_inputs.clone() }
    }
    pub(crate) fn residents_input(&self, streets:&StreetEditor)->crate::simulation::Input {
        let mut input=self.simulation_input(streets);let refs=self.simulation_inputs.as_ref().map(|m|m.refs()).unwrap_or_default();
        input.places=self.districts.iter().filter(|d|crate::simulation::resident_place_candidate(d)||refs.contains(&d.id)).cloned().collect();
        input
    }
    pub(crate) fn residents_stamp(&self)->u64 {
        use std::hash::{Hash,Hasher};
        let mut h=std::collections::hash_map::DefaultHasher::new();
        self.simulation_stamp().hash(&mut h);
        for d in self.districts.iter().filter(|d|crate::simulation::resident_place_candidate(d)){
            d.id.hash(&mut h);d.name.hash(&mut h);
            std::mem::discriminant(&d.kind).hash(&mut h);
            for p in &d.points{p.x.to_bits().hash(&mut h);p.y.to_bits().hash(&mut h);}
            d.source.as_ref().map(|s|(&s.provider,&s.reference,&s.attributes)).hash(&mut h);
        }
        h.finish()
    }
    pub(crate) fn simulation_stamp(&self)->u64 {
        use std::hash::{Hash,Hasher};let mut h=std::collections::hash_map::DefaultHasher::new();self.simulation_configured().hash(&mut h);serde_json::to_string(&self.simulation_inputs).unwrap_or_default().hash(&mut h);
        let refs=self.simulation_inputs.as_ref().map(|m|m.refs()).unwrap_or_default();
        for d in self.districts.iter().filter(|d|d.kind==districts::Kind::SettlementPoint||refs.contains(&d.id)){d.id.hash(&mut h);d.name.hash(&mut h);for p in &d.points{p.x.to_bits().hash(&mut h);p.y.to_bits().hash(&mut h);}d.source.as_ref().map(|s|(&s.reference,&s.attributes)).hash(&mut h);}
        for x in &self.structures{x.id.hash(&mut h);x.a.x.to_bits().hash(&mut h);x.a.y.to_bits().hash(&mut h);x.b.x.to_bits().hash(&mut h);x.b.y.to_bits().hash(&mut h);x.raised().hash(&mut h);serde_json::to_string(&x.profile).unwrap_or_default().hash(&mut h);}h.finish()
    }
}
impl Default for Planning{fn default()->Self{Self{building_visual_dirty:false,building_audit_dirty:false,building_pick_index:default(),model_revision:new_id(),district_revision:new_id(),wiki:None,wiki_ui:default(),simulation_inputs:None,phases:default(),phase_ui:default(),audit_stamp:0,audit_plates:vec![],strategy:default(),brief_open:false,district_ui:default(),districts:default(),legal_layers:default(),analysis:default(),deck_profile:None,layers:default(),precision:default(),walks:Vec::new(),survey:Default::default(),tree_clearance:Default::default(),parking_entrances:Default::default(),pick_parking_entrance:None,tool:PlanTool::Select,draft:vec![],hover:None,spec:ZoneSpec::default(),height:8.,building_height:6.4,building_floors:2,building_typology:None,building_rectangle:false,rectangle_drag:false,building_roof:default(),amenity_draft:default(),building_query:String::new(),list_category:Desk::Architecture,dirty:true,stats_open:false,show_zones:true,show_tunnels:true,zones:vec![],parking:vec![],structures:vec![],selected:None,metrics:PlanMetrics::default(),last_revision:0,notice:String::new(),existing_footprints:vec![],boundary:vec![],boundary_source:None,stops:vec![],stop_mode:0,bridge_span:24.,bridge_pier:1.6,bridge_deck:0.8,bridge_grade:6.,bridge_railing:true,bridge_style:0,stats_tab:0,stats_filter:0,last_quality:255,road_cache:vec![],road_cache_revision:u64::MAX,mobility_cache:[0.;12],existing_count:0,existing_area:0.,drag:None,imported_buildings:vec![],buildings:vec![],building_overrides:default(),deleted_buildings:default(),network:NetworkGraph::default(),parking_ids:vec![],boundary_id:new_id(),building_ids:default(),pinned:default(),groups:default(),locked:default(),layer_mask:31,multi:vec![],transform_delta:Vec2::new(20.,0.),transform_angle:0.,clipboard:vec![]}}}
#[derive(Clone)]
enum ClipboardObject{Street(Street),Zone(Zone),Parking(Vec<Vec2>,Option<Vec2>),Structure(Structure),Stop(Stop),Building(BuildingRecord,BuildingSpec)}
#[derive(Clone,serde::Serialize,serde::Deserialize)]
pub struct PlanningData {
    #[serde(default,skip_serializing_if="Option::is_none")] pub(crate) wiki:Option<crate::wiki::Book>,
    #[serde(default,skip_serializing_if="Option::is_none",rename="simulation")] simulation_inputs:Option<crate::simulation::ProjectInputs>,
    #[serde(default,skip_serializing_if="urbanthat_sim::phases::Book::is_empty")] phases:urbanthat_sim::phases::Book,
    #[serde(default)] strategy:Strategy,
    #[serde(default)] districts:crate::shared_project::Shared<Vec<districts::Feature>>,
    #[serde(default)] legal_layers:districts::LegalLayers,
    #[serde(default,skip_serializing_if="Option::is_none")] boundary_source:Option<ObjectSource>,
    #[serde(default)] layers:precision::Layers,
    #[serde(default)] survey:access::Survey,
    #[serde(default)] parking_entrances:std::collections::BTreeMap<u64,Vec2>,
    zones:Vec<Zone>,parking:Vec<Vec<Vec2>>,parking_ids:Vec<u64>,structures:Vec<Structure>,stops:Vec<Stop>,boundary:Vec<Vec2>,boundary_id:u64,
    existing_footprints:Vec<Vec<Vec2>>,imported_buildings:Vec<(Vec<Vec2>,f32)>,
    building_overrides:std::collections::BTreeMap<u64,BuildingSpec>,deleted_buildings:std::collections::BTreeSet<u64>,
    building_ids:std::collections::BTreeMap<u64,u64>,pinned:crate::shared_project::Shared<std::collections::BTreeMap<u64,BuildingRecord>>,
    groups:std::collections::BTreeMap<u64,u64>,locked:std::collections::BTreeSet<u64>,layer_mask:u8,
}
pub(crate) struct PlanningMetadata {
    wiki:Option<crate::wiki::Book>,
    simulation_inputs:Option<crate::simulation::ProjectInputs>,
    phases:urbanthat_sim::phases::Book,
}
impl PlanningData {
    pub(crate) fn into_metadata(self)->PlanningMetadata{
        PlanningMetadata{wiki:self.wiki,simulation_inputs:self.simulation_inputs,phases:self.phases}
    }
    pub(crate) fn visual_schema(&self)->bool { self.districts.iter().any(|d|d.amenity.is_some())||self.building_overrides.values().any(|b|b.typology.is_some()||!b.roof.is_default()) }
    pub fn object_ids(&self)->Vec<u64>{let mut ids=vec![self.boundary_id];ids.extend(self.districts.iter().map(|x|x.id));ids.extend(self.zones.iter().map(|x|x.id));ids.extend(self.structures.iter().map(|x|x.id));ids.extend(self.stops.iter().map(|x|x.id));ids.extend(self.parking_ids.iter().copied());ids.extend(self.building_ids.values().copied());ids}
    pub fn validate(&self)->Result<(),String>{if let Some(v)=&self.simulation_inputs{v.validate_storage()?;}if self.boundary_source.as_ref().is_some_and(|s|!s.valid())||self.districts.iter().any(|d|!d.valid())||self.parking_entrances.iter().any(|(id,p)|!p.is_finite()||!self.parking_ids.contains(id))||self.parking.len()!=self.parking_ids.len()||self.parking.iter().any(|p|!valid(p))||(!self.boundary.is_empty()&&!valid(&self.boundary))||self.zones.iter().any(|z|!valid(&z.poly)||z.spec.floor<=0.||z.spec.height<=0.)||self.structures.iter().any(|s|!s.a.is_finite()||!s.b.is_finite()||s.a.distance(s.b)<10.||s.style>8||!s.profile.valid()||s.profile.section.is_some())||self.stops.iter().any(|s|!s.p.is_finite()||s.mode>3)||self.building_overrides.values().any(|b|!b.roof.valid()||!b.architecture.valid()||b.operations.len()>=massing::LIMIT||b.style>4||b.system.into_iter().chain(b.finishes.keys().copied()).any(|id|id as usize>=crate::facade::COUNT)||b.facade_floors.values().any(|&id|id as usize>=crate::facade::COUNT)||b.floors.iter().any(|&v|v>5))||self.pinned.values().any(|b|self.building_overrides.get(&b.key).is_some_and(|s|s.roof.is_pitched()&&(s.roof.shape_support(&b.footprint).is_err()||!s.operations.is_empty()||s.composition.form!=massing::Form::Block))||b.source.as_ref().is_some_and(|s|!s.valid())||!b.footprint.unsigned_area().is_finite()||b.footprint.unsigned_area()<=0.||b.footprint.exterior().0.len()<4||!b.height.is_finite()||b.height<=0.||b.floor<=0.||b.count==0||b.count>1000){return Err("Ошибка объектов планировки".into())}Ok(())}
}

impl PlanningData{
    pub(crate) fn phase_ids(&self,streets:&[Street])->std::collections::BTreeSet<u64>{
        let mut ids:std::collections::BTreeSet<_>=self.object_ids().into_iter().chain(streets.iter().map(|s|s.id)).collect();
        if self.boundary.is_empty(){ids.remove(&self.boundary_id);}
        for key in &self.deleted_buildings{if let Some(id)=self.building_ids.get(key){ids.remove(id);}}
        ids
    }
    pub(crate) fn retain_phases(&mut self,streets:&[Street]){
        if !self.phases.is_empty()||self.wiki.is_some(){let live=self.phase_ids(streets);self.phases.retain(&live);if let Some(w)=&mut self.wiki{w.retain(&live);}}
    }
    pub(crate) fn validate_phases(&self,streets:&[Street])->Result<(),String>{
        if let Some(w)=&self.wiki{w.validate(&self.phase_ids(streets))?;}
        if self.phases.is_empty(){Ok(())}else{self.phases.validate(&self.phase_ids(streets))}
    }
}
impl Planning{
    pub(crate) fn simulation_sources(&self,streets:&StreetEditor)->std::collections::BTreeMap<u64,ObjectSource>{
        let mut result=std::collections::BTreeMap::new();
        for x in &streets.streets{if let Some(v)=&x.source{result.insert(x.id,v.clone());}}
        for x in &self.districts{if let Some(v)=&x.source{result.insert(x.id,v.clone());}}
        if let Some(v)=&self.boundary_source{result.insert(self.boundary_id,v.clone());}
        for x in self.buildings.iter().chain(self.pinned.values()){if let (Some(id),Some(v))=(self.building_ids.get(&x.key),x.source.as_ref()){if !self.deleted_buildings.contains(&x.key){result.insert(*id,v.clone());}}}
        result
    }
    pub(crate) fn phase_objects(&self,streets:&StreetEditor)->Vec<crate::phases::Object>{
        use crate::phases::{Object,Shape};
        let mut result=std::collections::BTreeMap::<u64,Object>::new();
        let mut add=|id,name:String,kind:&str,points,shape,visible|{if let Some(o)=Object::new(id,name,kind.into(),points,shape,visible){result.insert(id,o);}};
        for s in &streets.streets{add(s.id,s.name.clone(),"Улица / путь",s.points.clone(),Shape::Line,true);}
        for d in &self.districts{add(d.id,d.name.clone(),d.kind.label(),d.points.clone(),if d.kind.area(){Shape::Area}else if d.kind.point(){Shape::Point}else{Shape::Line},self.legal_layers.visible(d));}
        for z in &self.zones{add(z.id,z.spec.use_type.name().into(),"Зона проектирования",z.poly.clone(),Shape::Area,true);}
        for (id,p) in self.parking_ids.iter().zip(&self.parking){add(*id,"Парковка".into(),"Парковка",p.clone(),Shape::Area,true);}
        for x in &self.structures{add(x.id,"Инженерное сооружение".into(),"Сооружение",vec![x.a,x.b],Shape::Line,true);}
        for x in &self.stops{add(x.id,"Остановка".into(),"Остановка",vec![x.p],Shape::Point,true);}
        if !self.boundary.is_empty(){add(self.boundary_id,"Граница проекта".into(),"Граница",self.boundary.clone(),Shape::Area,true);}
        for b in self.buildings.iter().chain(self.pinned.values()){
            if self.deleted_buildings.contains(&b.key){continue;}
            if let Some(&id)=self.building_ids.get(&b.key){
                let name=b.source.as_ref().and_then(|s|s.attributes.get("name")).cloned().unwrap_or_else(||format!("Здание {:06x}",b.key&0xffffff));
                add(id,name,"Архитектура",ring_points(b.footprint.exterior()),Shape::Area,true);
            }
        }
        result.into_values().collect()
    }
    /// Only public QA or offscreen temporary demo; never save to user's source.

    pub(crate) fn wiki_selected(&self,streets:&StreetEditor)->Option<u64>{self.district_ui.selected.and_then(|i|self.districts.get(i)).map(|d|d.id).or_else(||self.selected.and_then(|p|self.object_id(p,streets))).or_else(||streets.selected.and_then(|i|streets.streets.get(i)).map(|s|s.id))}
    pub(crate) fn wiki_focus(&mut self,id:u64,streets:&mut StreetEditor,orbit:&mut Orbit,atlas:&mut Atlas)->bool{
        if let Some(i)=self.districts.iter().position(|d|d.id==id){if self.districts[i].amenity.is_some()&&self.legal_layers.visible(&self.districts[i]){let p=self.districts[i].points.iter().sum::<Vec2>()/self.districts[i].points.len() as f32;self.clear_selection();self.district_ui.selected=Some(i);streets.selected=None;self.set_tool(PlanTool::Select);orbit.target.x=p.x;orbit.target.z=p.y;atlas.desk=Desk::Site;return true}if !self.legal_layers.visible(&self.districts[i]){self.notice="Связанный объект скрыт фильтром исходных слоёв; включите слой явно".into();return false}self.clear_selection();streets.selected=None;self.locate_note(i,orbit);self.district_ui.open=true;atlas.desk=Desk::Territory;atlas.scale=Scale::Plan;atlas.locked=Some(Scale::Plan);orbit.top=true;return true;}
        let Some(p)=self.pick_id(id,streets)else{return false};self.district_ui.selected=None;self.clear_selection();self.set_tool(PlanTool::Select);self.selected=Some(p);streets.selected=if let Pick::Street(i)=p{Some(i)}else{None};let points=self.vertices(streets);if let Some(lo)=points.iter().copied().reduce(Vec2::min){let hi=points.iter().copied().reduce(Vec2::max).unwrap();orbit.target.x=(lo.x+hi.x)*0.5;orbit.target.z=(lo.y+hi.y)*0.5;orbit.distance=((hi-lo).max_element()*2.2).clamp(75.,100000.);}atlas.desk=if matches!(p,Pick::Building(_)){Desk::Architecture}else if matches!(p,Pick::Street(_)|Pick::Structure(_)|Pick::Stop(_)|Pick::Parking(_)){Desk::Streets}else{Desk::Site};if !atlas.map(){atlas.locked=Some(Scale::District);atlas.scale=Scale::District;}true
    }
    pub(crate) fn wiki_workspace(&mut self,ctx:&egui::Context,streets:&mut StreetEditor,orbit:&mut Orbit,atlas:&mut Atlas,import:&ImportState,scene:Option<(&Camera,&GlobalTransform)>){
        let mut panel=std::mem::take(&mut self.wiki_ui);panel.consume_pick=false;if !panel.open&&!panel.map_layer&&!panel.sync_ui.open{self.wiki_ui=panel;return;}
        if !panel.loaded||self.dirty||streets.dirty{panel.objects=self.phase_objects(streets);panel.sources=self.simulation_sources(streets);panel.loaded=true;}
        let objects=std::mem::take(&mut panel.objects);let sources=std::mem::take(&mut panel.sources);let selection=self.wiki_selected(streets);if panel.open||panel.sync_ui.open{panel.show(ctx,&mut self.wiki,&objects,&sources,selection);if std::mem::take(&mut panel.changed){self.model_revision=new_id();}}
        if let Some(id)=panel.focus.take(){if !self.wiki_focus(id,streets,orbit,atlas){panel.focus_failed();}}
        if let Some(w)=&self.wiki{panel.draw_markers(ctx,w,&objects,import,orbit,atlas.map(),scene);}
        panel.objects=objects;panel.sources=sources;self.wiki_ui=panel;
    }
    pub(crate) fn wiki_prune(&mut self,streets:&StreetEditor){if self.wiki.is_some(){let mut live:std::collections::BTreeSet<_>=streets.streets.iter().map(|s|s.id).chain(self.districts.iter().map(|d|d.id)).chain(self.zones.iter().map(|z|z.id)).chain(self.structures.iter().map(|s|s.id)).chain(self.stops.iter().map(|s|s.id)).chain(self.parking_ids.iter().copied()).chain(self.building_ids.values().copied()).collect();if !self.boundary.is_empty(){live.insert(self.boundary_id);}for k in &self.deleted_buildings{if let Some(id)=self.building_ids.get(k){live.remove(id);}}if let Some(w)=&mut self.wiki{w.retain(&live);}}}
    pub(crate) fn phase_demo(&mut self,streets:&StreetEditor)->Result<[u64;3],String>{
        use urbanthat_sim::phases::{Book,Stage,Lifecycle,State};
        let cards=self.phase_objects(streets);let live=self.snapshot().phase_ids(&streets.streets);
        let road=cards.iter().find(|x|x.kind=="Улица / путь").ok_or("Нет улицы для QA")?.id;
        let feature=cards.iter().filter(|x|x.kind=="Лес").max_by_key(|x|x.points.len()).or_else(||cards.iter().find(|x|x.kind=="Населённый пункт (точка)")).ok_or("Нет тематического объекта для QA")?.id;
        let building=cards.iter().find(|x|x.kind=="Архитектура").or_else(||cards.iter().find(|x|x.id!=road&&x.id!=feature)).ok_or("Нет третьего объекта для QA")?.id;
        let mut book=Book{stages:vec![Stage{id:1,name:"QA · старт".into(),date:20280101},Stage{id:2,name:"QA · изменение".into(),date:20300101},Stage{id:3,name:"QA · снятие".into(),date:20320101}],..default()};
        book.set(road,0,Some(Lifecycle::default()),&live)?;
        book.set(feature,0,Some(Lifecycle{start:Some(1),changed:Some(2),end:Some(3),depends_on:vec![road]}),&live)?;
        book.set(building,1,Some(Lifecycle{start:Some(2),depends_on:vec![feature],..default()}),&live)?;
        book.set(building,2,Some(Lifecycle::default()),&live)?;
        if book.state(feature,0,None)!=State::Planned||book.state(feature,0,Some(20280101))!=State::Existing||book.state(feature,0,Some(20300101))!=State::Changed||book.state(feature,0,Some(20320101))!=State::Demolished||book.state(building,1,None)!=State::Planned||book.state(building,2,None)!=State::Existing{return Err("Фазы QA не совпадают".into());}
        self.phases=book;self.phase_ui.start(Some(feature));self.phase_ui.demo_cursor();Ok([road,feature,building])
    }
    pub(crate) fn phase_launch(&mut self,streets:&StreetEditor){
        let picked=self.district_ui.selected.and_then(|i|self.districts.get(i)).map(|d|d.id).or_else(||self.selected.and_then(|p|self.object_id(p,streets))).or_else(||streets.selected.and_then(|i|streets.streets.get(i)).map(|s|s.id));
        self.phase_ui.start(picked);
    }
    pub(crate) fn phase_workspace(&mut self,ctx:&egui::Context,streets:&StreetEditor){
        let mut panel=std::mem::take(&mut self.phase_ui);
        if panel.needs_objects(){
            let live=self.snapshot().phase_ids(&streets.streets);
            self.phases.retain(&live);
            panel.set_objects(self.phase_objects(streets),live);
        }
        panel.show(ctx,&mut self.phases);
        self.phase_ui=panel;
    }
}
// Deliberate, isolated visual acceptance scene; normal projects still start empty.
pub fn sample_facades(plan:&mut Planning,first:u8){
    for (i,(p,_)) in plan.imported_buildings.iter().enumerate(){
        if let Some(spec)=plan.building_overrides.get_mut(&building_key(&poly(p),true)){
            spec.system=Some(first+i as u8);
            if first==0 {architecture::preset(spec,i);}
            if std::env::args().any(|a|a=="--combine"){
                massing::example(spec,i);
            }else if std::env::args().any(|a|a=="--massing"){
                spec.composition.form=[massing::Form::Terrace,massing::Form::Twin,massing::Form::Podium][i];
            }
            spec.facade_floors.clear();
        }
    }
}
pub fn seed_visual_test(plan:&mut Planning){
    let quad=|x:f32,z:f32,w:f32,d:f32|vec![Vec2::new(x,z),Vec2::new(x+w,z),Vec2::new(x+w,z+d),Vec2::new(x,z+d)];
    plan.imported_buildings=vec![(quad(-35.,14.,21.,15.),15.),(quad(-9.,14.,20.,16.),19.),(quad(16.,14.,20.,18.),12.)];
    plan.existing_footprints=plan.imported_buildings.iter().map(|(p,_)|p.clone()).collect();
    for (i,(p,_)) in plan.imported_buildings.iter().enumerate(){let key=building_key(&poly(p),true);let mut spec=BuildingSpec::new(5,0);spec.proposal=Some(i!=0);spec.style=[1,2,4][i];spec.floors[0]=1;spec.facade_floors.insert(2,((i+2)%5*3+2) as u8);plan.building_overrides.insert(key,spec);}
    plan.zones.push(Zone{id:new_id(),poly:quad(-37.,-43.,74.,29.),spec:ZoneSpec{tree_spacing:8.,..ZoneSpec::preset(LandUse::Park)}});
    plan.parking.push(quad(-39.,32.,62.,28.));
    plan.parking_ids.push(new_id());
    plan.show_zones=false;plan.dirty=true;
}
impl Planning {
    pub(crate) fn restore_metadata(&mut self,d:PlanningMetadata,streets:&StreetEditor){
        let phase_open=self.phase_ui.open;
        self.wiki=d.wiki;self.simulation_inputs=d.simulation_inputs;self.phases=d.phases;
        let wiki_open=self.wiki_ui.open;let wiki_layer=self.wiki_ui.map_layer;
        self.wiki_ui=default();self.wiki_ui.open=wiki_open;self.wiki_ui.map_layer=wiki_layer;
        if phase_open{self.phase_launch(streets);}
        self.model_revision=new_id();
    }
    pub fn snapshot(&self)->PlanningData{PlanningData{wiki:self.wiki.clone(),simulation_inputs:self.simulation_inputs.clone(),phases:self.phases.clone(),strategy:self.strategy.clone(),districts:self.districts.clone(),legal_layers:self.legal_layers,boundary_source:self.boundary_source.clone(),layers:self.layers.clone(),survey:self.survey.clone(),parking_entrances:self.parking_entrances.clone(),zones:self.zones.clone(),parking:self.parking.clone(),parking_ids:self.parking_ids.clone(),structures:self.structures.clone(),stops:self.stops.clone(),boundary:self.boundary.clone(),boundary_id:self.boundary_id,existing_footprints:self.existing_footprints.clone(),imported_buildings:self.imported_buildings.clone(),building_overrides:self.building_overrides.clone(),deleted_buildings:self.deleted_buildings.clone(),building_ids:self.building_ids.clone(),pinned:self.pinned.clone(),groups:self.groups.clone(),locked:self.locked.clone(),layer_mask:self.layer_mask}}
    pub fn restore(&mut self,d:PlanningData){let clipboard=std::mem::take(&mut self.clipboard);let open=self.precision.open;let wiki_open=self.wiki_ui.open;let wiki_layer=self.wiki_ui.map_layer;*self=Self{wiki:d.wiki,simulation_inputs:d.simulation_inputs,phases:d.phases,strategy:d.strategy,districts:d.districts,legal_layers:d.legal_layers,boundary_source:d.boundary_source,layers:d.layers,precision:precision::Panel{open,..default()},clipboard,survey:d.survey,parking_entrances:d.parking_entrances,zones:d.zones,parking:d.parking,parking_ids:d.parking_ids,structures:d.structures,stops:d.stops,boundary:d.boundary,boundary_id:d.boundary_id,existing_footprints:d.existing_footprints,imported_buildings:d.imported_buildings,building_overrides:d.building_overrides,deleted_buildings:d.deleted_buildings,building_ids:d.building_ids,pinned:d.pinned,groups:d.groups,locked:d.locked,layer_mask:d.layer_mask,..default()};self.wiki_ui.open=wiki_open;self.wiki_ui.map_layer=wiki_layer;}
    fn object_id(&self,p:Pick,streets:&StreetEditor)->Option<u64>{match p{Pick::Street(i)=>streets.streets.get(i).map(|s|s.id),Pick::Zone(i)=>self.zones.get(i).map(|z|z.id),Pick::Structure(i)=>self.structures.get(i).map(|s|s.id),Pick::Stop(i)=>self.stops.get(i).map(|s|s.id),Pick::Parking(i)=>self.parking_ids.get(i).copied(),Pick::Boundary=>Some(self.boundary_id),Pick::Building(k)=>self.building_ids.get(&k).copied()}}
    fn pick_id(&self,id:u64,streets:&StreetEditor)->Option<Pick>{
        if let Some(i)=streets.streets.iter().position(|s|s.id==id){return Some(Pick::Street(i))}
        if let Some(i)=self.zones.iter().position(|z|z.id==id){return Some(Pick::Zone(i))}
        if let Some(i)=self.structures.iter().position(|s|s.id==id){return Some(Pick::Structure(i))}
        if let Some(i)=self.stops.iter().position(|s|s.id==id){return Some(Pick::Stop(i))}
        if let Some(i)=self.parking_ids.iter().position(|&x|x==id){return Some(Pick::Parking(i))}
        if id==self.boundary_id&&!self.boundary.is_empty(){return Some(Pick::Boundary)}
        self.buildings.iter().find(|b|self.building_ids.get(&b.key)==Some(&id)).map(|b|Pick::Building(b.key))
    }
    fn selected_ids(&self,streets:&StreetEditor)->Vec<u64>{let mut ids=self.multi.clone();if let Some(id)=self.selected.and_then(|p|self.object_id(p,streets)){if !ids.contains(&id){ids.push(id);}}if ids.len()>64{
            let mut live=std::collections::HashSet::new();
            live.extend(streets.streets.iter().map(|r|r.id));
            live.extend(self.zones.iter().map(|z|z.id));
            live.extend(self.stops.iter().map(|x|x.id));
            live.extend(self.structures.iter().map(|x|x.id));
            live.extend(self.parking_ids.iter().copied());
            live.extend(self.buildings.iter().filter_map(|b|self.building_ids.get(&b.key).copied()));
            if !self.boundary.is_empty(){live.insert(self.boundary_id);}
            ids.retain(|id|live.contains(id));
        }else{ids.retain(|id|self.pick_id(*id,streets).is_some());}
        ids
    }
    fn is_locked(&self,streets:&StreetEditor)->bool{self.selected.and_then(|p|self.object_id(p,streets)).is_some_and(|id|self.locked.contains(&id))}
    pub fn duplicate_selected(&mut self,streets:&mut StreetEditor){self.transform_selection(streets,true);}
    pub fn copy_selection(&mut self,streets:&StreetEditor){
        let mut copied=vec![];
        for id in self.selected_ids(streets){let Some(p)=self.pick_id(id,streets)else{continue};match p{
            Pick::Street(i)=>copied.push(ClipboardObject::Street(streets.streets[i].clone())),
            Pick::Zone(i)=>copied.push(ClipboardObject::Zone(self.zones[i].clone())),
            Pick::Parking(i)=>copied.push(ClipboardObject::Parking(self.parking[i].clone(),self.parking_entrances.get(&self.parking_ids[i]).copied())),
            Pick::Structure(i)=>copied.push(ClipboardObject::Structure(self.structures[i].clone())),
            Pick::Stop(i)=>copied.push(ClipboardObject::Stop(self.stops[i].clone())),
            Pick::Building(k)=>if let Some(b)=self.buildings.iter().find(|b|b.key==k){let spec=self.building_overrides.get(&k).cloned().unwrap_or_else(||generator::appearance(self.zones.iter().find(|z|Some(z.id)==b.owner).map(|z|&z.spec),b.count,b.kind));copied.push(ClipboardObject::Building(b.clone(),spec));},
            Pick::Boundary=>{},
        }}
        self.clipboard=copied;self.notice=format!("Скопировано объектов {}",self.clipboard.len());
    }
    pub fn paste_selection(&mut self,streets:&mut StreetEditor){
        let mut ids=vec![];let offset=self.transform_delta;let mut objects=self.clipboard.clone();
        // Install transport first so copied stops can snap to their copied corridor.
        objects.sort_by_key(|o|match o{ClipboardObject::Street(_)=>0,ClipboardObject::Stop(_)=>2,_=>1});
        for o in objects{let id=new_id();match o{
            ClipboardObject::Street(mut s)=>{s.id=id;s.points.iter_mut().for_each(|p|*p+=offset);streets.streets.push(s);streets.dirty=true;},
            ClipboardObject::Zone(mut z)=>{z.id=id;z.poly.iter_mut().for_each(|p|*p+=offset);self.zones.push(z);},
            ClipboardObject::Parking(mut p,entrance)=>{p.iter_mut().for_each(|p|*p+=offset);self.parking.push(p);self.parking_ids.push(id);if let Some(entrance)=entrance{self.parking_entrances.insert(id,entrance+offset);}},
            ClipboardObject::Structure(mut s)=>{s.id=id;s.a+=offset;s.b+=offset;self.structures.push(s);},
            ClipboardObject::Stop(mut s)=>{let Some((p,_))=stop_location(s.p+offset,s.mode,streets)else{continue};s.id=id;s.p=p;self.stops.push(s);},
            ClipboardObject::Building(mut b,mut spec)=>{b.footprint=map_poly(&b.footprint,|p|p+offset);if self.buildings.iter().any(|o|o.footprint.intersects(&b.footprint))||self.pinned.values().any(|o|o.footprint.intersects(&b.footprint))||road_obstacles(streets).iter().any(|o|o.intersects(&b.footprint)){continue}b.key=new_id();b.owner=None;b.imported=false;b.source=None;spec.proposal=Some(true);self.building_ids.insert(b.key,id);self.building_overrides.insert(b.key,spec);self.pinned.insert(b.key,b);},
        }ids.push(id);}
        if ids.len()>1{let group=new_id();for &id in &ids{self.groups.insert(id,group);}}
        self.notice=format!("Вставлено объектов {}",ids.len());self.set_tool(PlanTool::Select);self.multi=ids;self.selected=None;self.dirty=true;
    }

    fn transform_selection(&mut self,streets:&mut StreetEditor,copy:bool){
        let ids=self.selected_ids(streets);let delta=self.transform_delta;let angle=self.transform_angle.to_radians();let (sin,cos)=angle.sin_cos();
        // Transform around the combined selection centroid, not the global origin.
        let old=self.selected;let mut points=vec![];for id in &ids{self.selected=self.pick_id(*id,streets);points.extend(self.vertices(streets));}self.selected=old;
        if points.is_empty(){return}let center=points.iter().copied().sum::<Vec2>()/points.len() as f32;
        let map=|v:Vec2|{let v=v-center;center+Vec2::new(v.x*cos-v.y*sin,v.x*sin+v.y*cos)+delta};
        let mut next=vec![];
        for id in ids{if self.locked.contains(&id){continue}let Some(p)=self.pick_id(id,streets)else{continue};let new=if copy{new_id()}else{id};
            match p{
                Pick::Street(i)=>{let mut o=streets.streets[i].clone();o.id=new;o.points=o.points.into_iter().map(map).collect();if copy{streets.streets.push(o)}else{streets.streets[i]=o}streets.dirty=true;},
                Pick::Zone(i)=>{let mut o=self.zones[i].clone();o.id=new;o.poly=o.poly.into_iter().map(map).collect();if copy{self.zones.push(o)}else{self.zones[i]=o}},
                Pick::Parking(i)=>{let o=self.parking[i].iter().copied().map(map).collect();let old=self.parking_ids[i];if copy{self.parking.push(o);self.parking_ids.push(new)}else{self.parking[i]=o}if let Some(point)=self.parking_entrances.get(&old).copied(){self.parking_entrances.insert(if copy{new}else{old},map(point));}},
                Pick::Structure(i)=>{let mut o=self.structures[i].clone();o.id=new;o.a=map(o.a);o.b=map(o.b);if copy{self.structures.push(o)}else{self.move_structure(i,o.a,o.b,streets)}},
                Pick::Stop(i)=>{let mut o=self.stops[i].clone();let Some((q,_))=stop_location(map(o.p),o.mode,streets)else{continue};o.id=new;o.p=q;if copy{self.stops.push(o)}else{self.stops[i]=o}},
                Pick::Boundary=>{if copy{continue}self.boundary=self.boundary.iter().copied().map(map).collect();},
                Pick::Building(k)=>{let Some(mut b)=self.buildings.iter().find(|b|b.key==k).cloned()else{continue};let old_fp=b.footprint.clone();let owner=b.owner;b.footprint=map_poly(&b.footprint,map);b.owner=None;if copy{b.imported=false;b.source=None;b.key=new_id();}let mut spec=self.building_overrides.get(&k).cloned().unwrap_or_else(||generator::appearance(self.zones.iter().find(|z|Some(z.id)==owner).map(|z|&z.spec),b.count,b.kind));if self.buildings.iter().any(|o|o.key!=k&&o.footprint.intersects(&b.footprint))||road_obstacles(streets).iter().any(|o|o.intersects(&b.footprint))||(copy&&old_fp.intersects(&b.footprint)){continue}if copy{spec.proposal=Some(true);}self.building_ids.insert(b.key,new);self.building_overrides.insert(b.key,spec);self.pinned.insert(b.key,b);},
            }self.layers.inherit(id,new);next.push(new);
        }
        self.multi=next;self.selected=None;self.dirty=true;
    }
    pub fn selection_ui(&mut self,ui:&mut egui::Ui,streets:&mut StreetEditor){
        ui.collapsing("Слои и видимость",|ui|{for (bit,label) in [(1,"Улицы"),(2,"Планировка и инфраструктура"),(4,"Здания"),(8,"Рельеф"),(16,"Мелкие детали")]{let mut v=self.layer_mask&bit!=0;if ui.checkbox(&mut v,label).changed(){if v{self.layer_mask|=bit}else{self.layer_mask&=!bit}}}});
        let ids=self.selected_ids(streets);if ids.is_empty(){if !self.clipboard.is_empty()&&ui.button("Вставить ⌘V").clicked(){self.paste_selection(streets);}return}
        ui.collapsing(format!("Действия с выбором · {}",ids.len()),|ui|{
        if let Some(id)=self.selected.and_then(|p|self.object_id(p,streets)){ui.small(format!("Код объекта {id}"));}
        ui.horizontal(|ui|{if ui.button("Закрепить").clicked(){self.locked.extend(ids.iter().copied());}if ui.button("Открепить").clicked(){for id in &ids{self.locked.remove(id);}}if ui.button("Снять выделение").clicked(){self.clear_selection();self.multi.clear();}});
        ui.horizontal(|ui|{if ui.add_enabled(ids.len()>1,egui::Button::new("Сгруппировать")).clicked(){let group=new_id();for &id in &ids{self.groups.insert(id,group);}}if ui.button("Разгруппировать").clicked(){for id in &ids{self.groups.remove(id);}}});
        if let Some(id)=ids.first(){if let Some(g)=self.groups.get(id).copied(){if ui.button("Выбрать группу").clicked(){self.multi=self.groups.iter().filter_map(|(&id,&group)|(group==g).then_some(id)).collect();}}}
        ui.horizontal(|ui|{if ui.button("Копировать ⌘C").clicked(){self.copy_selection(streets);}if ui.button("Вставить ⌘V").clicked(){self.paste_selection(streets);}});
        ui.collapsing("Преобразование",|ui|{ui.add(egui::DragValue::new(&mut self.transform_delta.x).prefix("X ").suffix(" м"));ui.add(egui::DragValue::new(&mut self.transform_delta.y).prefix("Y ").suffix(" м"));ui.add(egui::DragValue::new(&mut self.transform_angle).prefix("Поворот ").suffix("°"));ui.horizontal(|ui|{if ui.button("Перенос и поворот").clicked(){self.transform_selection(streets,false);}if ui.button("Дублировать ⌘D").clicked(){self.transform_selection(streets,true);}});});
        });
    }
}
impl Planning{
    pub fn set_tool(&mut self,t:PlanTool){if self.tool!=t{self.precision.measuring=false;self.pick_parking_entrance=None;self.tool=t;self.draft.clear();self.drag=None;self.rectangle_drag=false;if !matches!(t,PlanTool::Select|PlanTool::Vertex){self.selected=None;self.multi.clear();self.district_ui.selected=None;}}}
    pub fn snap_transport(&self,p:Vec2,streets:&StreetEditor)->Vec2{self.precise(p,streets,None,false)}
    fn move_structure(&mut self,index:usize,start:Vec2,end:Vec2,streets:&mut StreetEditor){
        if start.distance(end)<10.{self.notice="Длина сооружения от 10 м.".into();return}
        let old=[self.structures[index].a,self.structures[index].b];let new=[start,end];
        let mut modified=streets.streets.clone();let mut changed=false;
        for street in &mut modified{if street.layer!=0||street.points.len()<2{continue}let last=street.points.len()-1;
            for k in [0,last]{for j in 0..2{if old[j]!=new[j] && street.points[k].distance(old[j])<0.35{if self.locked.contains(&street.id){self.notice="Связанная улица закреплена".into();return}street.points[k]=new[j];changed=true;break}}}
        }
        if modified.iter().any(|r|r.points.windows(2).any(|w|w[0].distance(w[1])<0.15)){self.notice="Сдвиг обнулит участок улицы.".into();return}
        let mut spans=self.structures.clone();
        for (i,s) in spans.iter_mut().enumerate(){
            if i==index{continue}
            for p in [&mut s.a,&mut s.b]{
                for j in 0..2{
                    if old[j]!=new[j] && p.distance(old[j])<0.35{
                        if self.locked.contains(&s.id){self.notice="Связанный пролёт закреплён.".into();return}
                        *p=new[j];break
                    }
                }
            }
            if s.a.distance(s.b)<10.{self.notice="Сдвиг обнулит соседний пролёт.".into();return}
        }
        self.structures=spans;
        if changed{streets.checkpoint();streets.streets=modified;streets.dirty=true;}
        self.structures[index].a=start;self.structures[index].b=end;self.dirty=true;
    }
    pub fn clear(&mut self){*self=Self::default();}
    pub fn delete(&mut self,streets:&mut StreetEditor){
        if let Some(i)=self.district_ui.selected.filter(|i|self.districts.get(*i).is_some_and(|d|d.amenity.is_some())){
            let id=self.districts[i].id;if self.locked.contains(&id){self.notice="Объект закреплён".into();return}
            if self.remove_district_id(id){self.phases.remove_object(id);self.wiki_prune(streets);self.notice="Объект благоустройства удалён".into();}
            return;
        }
        let ids=self.selected_ids(streets);let mut removed=0;
        for id in ids{if self.locked.contains(&id){continue}let Some(p)=self.pick_id(id,streets)else{continue};
            match p{Pick::Zone(i)=>{self.zones.remove(i);},Pick::Parking(i)=>{self.parking.remove(i);let id=self.parking_ids.remove(i);self.parking_entrances.remove(&id);},Pick::Structure(i)=>{self.structures.remove(i);},Pick::Stop(i)=>{self.stops.remove(i);},Pick::Boundary=>{self.boundary.clear();self.boundary_source=None;},Pick::Building(key)=>{self.deleted_buildings.insert(key);self.pinned.remove(&key);},Pick::Street(i)=>{streets.selected=Some(i);streets.delete();}}
            self.layers.member.remove(&id);self.groups.remove(&id);self.phases.remove_object(id);removed+=1;
        }
        self.clear_selection();self.notice=format!("Удалено свободных объектов {removed}");self.dirty=true;
    }
    pub fn has_selection(&self)->bool{self.selected.is_some()||!self.multi.is_empty()||self.district_ui.selected.is_some_and(|i|self.districts.get(i).is_some_and(|x|x.amenity.is_some()))}
    pub fn clear_selection(&mut self){self.selected=None;self.drag=None;self.multi.clear();self.district_ui.selected=None;}
    pub fn adopt_street(&mut self,streets:&mut StreetEditor){if let Some(i)=streets.selected{self.selected=Some(Pick::Street(i));self.set_tool(PlanTool::Select);}}
    fn vertices(&self,streets:&StreetEditor)->Vec<Vec2>{if let Some(item)=self.district_ui.selected.and_then(|i|self.districts.get(i)).filter(|x|x.amenity.is_some()){return item.points.clone()}match self.selected{
        Some(Pick::Street(i))=>streets.streets.get(i).map(|s|s.points.clone()).unwrap_or_default(),
        Some(Pick::Structure(i))=>vec![self.structures[i].a,self.structures[i].b],
        Some(Pick::Zone(i))=>self.zones[i].poly.clone(),Some(Pick::Parking(i))=>self.parking[i].clone(),
        Some(Pick::Stop(i))=>vec![stop_location(self.stops[i].p,self.stops[i].mode,streets).map(|p|p.0).unwrap_or(self.stops[i].p)],Some(Pick::Boundary)=>self.boundary.clone(),Some(Pick::Building(key))=>self.buildings.iter().find(|b|b.key==key).map(|b|ring_points(b.footprint.exterior())).unwrap_or_default(),None=>vec![]}}
    fn apply_vertices(&mut self,streets:&mut StreetEditor,points:Vec<Vec2>){if self.is_locked(streets){return}
        if let Some(i)=self.district_ui.selected.filter(|i|self.districts.get(*i).is_some_and(|x|x.amenity.is_some())){
            if self.locked.contains(&self.districts[i].id){return}
            let mut item=self.districts[i].clone();item.points=points;if item.valid(){self.districts[i]=item;self.district_revision=new_id();self.wiki_ui.loaded=false;self.notice="Объект среды перемещён".into();}else{self.notice="Недопустимый контур".into();}return
        }
        match self.selected{
            Some(Pick::Street(i))=>{if points.len()<2||points.windows(2).any(|w|w[0].distance(w[1])<0.15){self.notice="Вершины улицы должны различаться.".into();return}if i>=streets.streets.len(){return}let old=streets.streets[i].points.clone();for (a,b) in [(old[0],points[0]),(*old.last().unwrap(),*points.last().unwrap())]{for s in &mut self.structures{if self.locked.contains(&s.id){continue}if s.a.distance(a)<0.35&&b.distance(s.b)>=10.{s.a=b;}if s.b.distance(a)<0.35&&b.distance(s.a)>=10.{s.b=b;}}}streets.checkpoint();streets.streets[i].points=points;streets.dirty=true;},
            Some(Pick::Structure(i))=>{if points.len()!=2||points[0].distance(points[1])<10.{self.notice="Длина сооружения от 10 м.".into();return}self.move_structure(i,points[0],points[1],streets);},
            Some(Pick::Zone(i))=>{if !precision::simple_ring(&points){self.notice="Изменение отклонено из-за формы полигона.".into();return}self.zones[i].poly=points;},
            Some(Pick::Parking(i))=>{if !valid(&points){self.notice="Изменение отклонено из-за формы полигона.".into();return}self.parking[i]=points;},
            Some(Pick::Boundary)=>{if !valid(&points){self.notice="Изменение границы отклонено.".into();return}self.boundary=points;},
            Some(Pick::Stop(i))=>{if let Some((q,_))=stop_location(points[0],self.stops[i].mode,streets){self.stops[i].p=q;}else{self.notice="Нужна подходящая дорога или путь.".into();return}},
            Some(Pick::Building(k))=>{if let Err(e)=self.set_native_footprint(k,points){self.notice=e;return}},
            None=>return,
        }self.dirty=true;self.notice="Геометрия обновлена".into();
    }
}
#[derive(Component)]pub struct PlanMesh;
#[derive(Component)]pub struct TransportPart;
#[derive(Component)]pub struct ZonePart;
#[path="spans.rs"] mod spans;
#[derive(Clone,serde::Serialize,serde::Deserialize)]
struct BuildingRecord{#[serde(default,skip_serializing_if="Option::is_none")] source:Option<ObjectSource>,key:u64,owner:Option<u64>,footprint:Polygon<f64>,height:f32,floor:f32,count:usize,kind:u8,imported:bool}
impl Planning {
    fn editable_building(&self,key:u64)->Option<BuildingRecord>{self.pinned.get(&key).or_else(||self.buildings.iter().find(|b|b.key==key)).cloned()}
    fn store_native_building(&mut self,mut b:BuildingRecord)->u64{
        let key=b.key;let id=*self.building_ids.entry(key).or_insert_with(new_id);
        let mut spec=self.building_overrides.get(&key).cloned().unwrap_or_else(||generator::appearance(self.zones.iter().find(|z|Some(z.id)==b.owner).map(|z|&z.spec),b.count,b.kind));
        b.owner=None; // authored independently of generator
        spec.floors.resize(b.count,b.kind);
        self.building_overrides.insert(key,spec);self.pinned.insert(key,b);self.dirty=true;id
    }
    fn set_native_footprint(&mut self,key:u64,points:Vec<Vec2>)->Result<(),String>{
        let mut b=self.editable_building(key).ok_or("Здание не найдено")?;
        if !self.pinned.contains_key(&key)&&b.owner.is_some(){return Err("Сначала закрепите здание как независимую архитектуру".into())}
        if points.len()>5000||!precision::simple_ring(&points){return Err("Контур здания должен быть простым, от 4 м²".into())}
        let outer=poly(&points);let holes=b.footprint.interiors().to_vec();
        if holes.iter().any(|r|!outer.contains(&Polygon::new(r.clone(),vec![]))||outer.exterior().intersects(r)){return Err("Контур пересекает существующий внутренний двор".into())}
        b.footprint=Polygon::new(outer.exterior().clone(),holes);
        if let Some(s)=self.building_overrides.get(&key){s.roof.shape_support(&b.footprint).map_err(|e|format!("{e}. Выберите плоскую или односкатную кровлю перед изменением формы."))?;}
        self.store_native_building(b);Ok(())
    }
    fn resize_native_building(&mut self,key:u64,height:f32,count:usize)->Result<(),String>{
        if !height.is_finite()||!(0.5..=1000.).contains(&height)||!(1..=250).contains(&count){return Err("Некорректная высота или этажность".into())}
        let mut b=self.editable_building(key).ok_or("Здание не найдено")?;
        if !self.pinned.contains_key(&key)&&b.owner.is_some(){return Err("Сначала закрепите здание как независимую архитектуру".into())}
        // A height-only edit to an independent, simple existing building in a
        // model without generated development zones changes no planar obstacle,
        // floor area, network, footprint or spatial index. Keep these caches.
        // More complex massing/count/zone changes take the full exact rebuild.
        let index=(!self.dirty&&self.zones.is_empty()&&b.imported&&b.owner.is_none()&&
            b.count==count&&self.pinned.contains_key(&key)&&
            self.building_overrides.get(&key).is_none_or(|s|s.operations.is_empty()&&s.composition.form==massing::Form::Block))
            .then(||self.buildings.iter().position(|x|x.key==key)).flatten();
        b.height=height;b.count=count;b.floor=height/count as f32;
        if let Some(i)=index {
            self.store_native_building(b.clone());
            self.buildings[i]=b;
            self.dirty=false;self.building_visual_dirty=true;self.building_audit_dirty=true;
            self.model_revision=new_id();
        }else{self.store_native_building(b);}
        Ok(())
    }
    pub(crate) fn import_native_building(&mut self,ring:Vec<Vec2>,height:f32,source:Option<ObjectSource>)->Option<u64>{
        if ring.len()>5000||!precision::simple_ring(&ring)||!height.is_finite()||!(0.5..=1000.).contains(&height){return None}
        let footprint=poly(&ring);let key=building_key(&footprint,true);
        if self.deleted_buildings.contains(&key)||self.pinned.contains_key(&key)||self.imported_buildings.iter().any(|(p,_)|building_key(&poly(p),true)==key){return None}
        let count=(height/3.2).round().clamp(1.,250.) as usize;
        Some(self.store_native_building(BuildingRecord{source,key,owner:None,footprint,height,floor:height/count as f32,count,kind:0,imported:true}))
    }
    pub(crate) fn native_object_summary(&self)->serde_json::Value {serde_json::json!({"buildings":self.buildings.len(),"native_architecture":self.pinned.values().filter(|b|!self.deleted_buildings.contains(&b.key)).count(),"legacy_buildings":self.imported_buildings.len(),"existing":self.existing_count,"distinct_building_ids":self.buildings.iter().filter_map(|b|self.building_ids.get(&b.key)).collect::<std::collections::BTreeSet<_>>().len(),"sourced_buildings":self.buildings.iter().filter(|b|b.source.is_some()).count(),"district_features":self.districts.len(),"sourced_features":self.districts.iter().filter(|d|d.source.is_some()).count(),"boundary_source":self.boundary_source.is_some(),"document_layers":districts::legal_layer_stats(&self.districts)})}
    pub(crate) fn native_test_pick(&self,import:&ImportState)->Option<u64>{
        use geo::InteriorPoint;
        let b=self.buildings.iter().find(|b|b.owner.is_none()&&b.count<250&&b.height<999.&&self.building_ids.get(&b.key).is_some_and(|id|!self.locked.contains(id)))?;
        let at=b.footprint.interior_point()?;let p=Vec2::new(at.x() as f32,at.y() as f32);
        let elevation=bounds(&b.footprint).map_or(0.,|(lo,hi)|import.elevation((lo+hi)*0.5));
        match pick_building(Vec3::new(p.x,elevation+b.height+1000.,p.y),Vec3::NEG_Y,self,import){Some(Pick::Building(k))=>Some(k),_=>None}
    }
    pub(crate) fn native_test_edit(&mut self,key:u64)->Result<(u64,f32,Option<ObjectSource>),String>{
        let before=self.editable_building(key).ok_or("Нет здания для теста")?;let id=*self.building_ids.get(&key).ok_or("Нет кода здания")?;
        if self.locked.contains(&id){return Err("Здание закреплено".into())}self.selected=Some(Pick::Building(key));let height=before.height+0.25;
        self.resize_native_building(key,height,before.count)?;let after=self.editable_building(key).unwrap();
        if !self.pinned.contains_key(&key)||after.imported!=before.imported||after.source!=before.source||after.footprint!=before.footprint||self.building_ids.get(&key)!=Some(&id){return Err("Правка изменила исходную геометрию, источник или код".into())}
        Ok((id,height,after.source))
    }
    pub(crate) fn native_test_state(&self,id:u64,height:f32,src:&Option<ObjectSource>)->bool{self.pinned.values().any(|b|self.building_ids.get(&b.key)==Some(&id)&&(b.height-height).abs()<0.001&&&b.source==src)}
    fn native_vertex_editable(&self)->bool {match self.selected{Some(Pick::Building(k))=>self.editable_building(k).is_some_and(|b|b.owner.is_none()||self.pinned.contains_key(&k)),_=>true}}
}
fn building_key(p:&Polygon<f64>,imported:bool)->u64{
    use std::hash::{Hash,Hasher};let mut h=std::collections::hash_map::DefaultHasher::new();imported.hash(&mut h);
    // Canonical sorted quantized coordinates, independent of ring starting vertex.
    let mut pts=p.exterior().0.iter().map(|q|((q.x*100.).round() as i64,(q.y*100.).round() as i64)).collect::<Vec<_>>();pts.sort();pts.dedup();pts.hash(&mut h);h.finish()
}
fn pick_building(origin:Vec3,dir:Vec3,plan:&Planning,import:&ImportState)->Option<Pick>{pick_building_distance(origin,dir,plan,import).map(|x|x.0)}
fn pick_building_distance(origin:Vec3,dir:Vec3,plan:&Planning,import:&ImportState)->Option<(Pick,f32)>{if plan.layer_mask&4==0{return None}
    let mut best=None;let mut distance=f32::INFINITY;
    for i in plan.building_pick_index.pick_ray(origin.xz(),dir.xz(),plan.buildings.len()){let b=&plan.buildings[i];
        let origin=origin-Vec3::Y*bounds(&b.footprint).map_or(0.,|(lo,hi)|import.elevation((lo+hi)*0.5));
        let pitched=plan.building_overrides.get(&b.key).filter(|s|s.roof.is_pitched()).and_then(|s|lowrise::mesh_parts(&b.footprint,b.height,&s.roof).ok());
        if let Some(mesh)=&pitched {for tri in mesh.roof.iter().chain(&mesh.walls){if let Some(t)=ray_triangle(origin,dir,tri[0],tri[1],tri[2]){if t<distance{distance=t;best=Some(Pick::Building(b.key));}}}}
        if pitched.is_none()&&dir.y.abs()>0.0001{let t=(b.height-origin.y)/dir.y;if t>=0.&&t<distance{let p=origin+dir*t;if b.footprint.intersects(&geo::Point::new(p.x as f64,p.z as f64)){distance=t;best=Some(Pick::Building(b.key));}}}
        for ring in std::iter::once(b.footprint.exterior()).chain(b.footprint.interiors().iter()){
            for w in ring.0.windows(2){let a=Vec3::new(w[0].x as f32,0.,w[0].y as f32);let c=Vec3::new(w[1].x as f32,0.,w[1].y as f32);let up=Vec3::Y*b.height;
                for tri in [[a,c,c+up],[a,c+up,a+up]]{if let Some(t)=ray_triangle(origin,dir,tri[0],tri[1],tri[2]){if t<distance{distance=t;best=Some(Pick::Building(b.key));}}}
            }
        }
    }best.map(|p|(p,distance))
}
fn poly(p:&[Vec2])->Polygon<f64>{let mut c=p.iter().map(|p|GCoord{x:p.x as f64,y:p.y as f64}).collect::<Vec<_>>();if let Some(first)=c.first().copied(){if c.last()!=Some(&first){c.push(first);}}Polygon::new(LineString::new(c),vec![])}
fn rect(a:Vec2,b:Vec2)->Polygon<f64>{poly(&[a,Vec2::new(b.x,a.y),b,Vec2::new(a.x,b.y)])}
fn circle(p:Vec2,r:f32)->Polygon<f64>{poly(&(0..32).map(|i|{let a=i as f32*std::f32::consts::TAU/32.;p+Vec2::new(a.cos(),a.sin())*r}).collect::<Vec<_>>())}
fn corridor(a:Vec2,b:Vec2,r:f32)->Polygon<f64>{let d=(b-a).normalize_or_zero();let n=Vec2::new(-d.y,d.x)*r;poly(&[a-d*r-n,b+d*r-n,b+d*r+n,a-d*r+n])}
pub(crate) fn valid(p:&[Vec2])->bool{
    if p.len()<3||!p.iter().all(|p|p.is_finite())||poly(p).unsigned_area()<4.{return false}
    for i in 0..p.len(){for j in i+1..p.len(){if j==i+1||(i==0&&j==p.len()-1){continue}if super::streets::crossing(p[i],p[(i+1)%p.len()],p[j],p[(j+1)%p.len()]).is_some(){return false}}}true
}
// Unlike a geo ring, these four corners are never implicitly closed or
// shortened. A coincident snapped hover is normal during the first click.
fn rectangle_corners(a:Vec2,b:Vec2)->Option<[Vec2;4]>{
    if !a.is_finite()||!b.is_finite(){return None}
    let lo=a.min(b);let hi=a.max(b);
    Some([lo,Vec2::new(hi.x,lo.y),hi,Vec2::new(lo.x,hi.y)])
}
fn rectangle_footprint(a:Vec2,b:Vec2)->Option<[Vec2;4]>{
    let corners=rectangle_corners(a,b)?;
    (precision::simple_ring(&corners)&&(b-a).abs().min_element()>=0.2).then_some(corners)
}
fn rectangle_pointer(plan:&mut Planning,streets:&StreetEditor,point:Option<Vec2>,pressed:bool,released:bool){
    if pressed {
        if let Some(q)=point.filter(|p|p.is_finite()){
            if let Some(a)=plan.draft.first().copied(){
                plan.rectangle_drag=false;
                plan.draft=vec![a,q];complete(plan,streets);
                // Failed second corner (degenerate or intersects an existing
                // object) keeps the anchor and permits another attempt.
                if plan.tool==PlanTool::Building{plan.draft.truncate(1);}
            }else{
                plan.draft=vec![q];plan.rectangle_drag=true;
            }
        }
    }
    if released&&std::mem::take(&mut plan.rectangle_drag){
        if let (Some(a),Some(q))=(plan.draft.first().copied(),point){
            // A stationary click starts the two-click workflow, not an
            // invalid building. A valid drag may complete on mouse-up.
            if rectangle_footprint(a,q).is_some(){
                plan.draft=vec![a,q];complete(plan,streets);
                if plan.tool==PlanTool::Building{plan.draft.truncate(1);}
            }
        }
    }
}
fn complete(plan:&mut Planning,streets:&StreetEditor){
    let mut p=plan.draft.clone();
    if plan.tool==PlanTool::Building&&plan.building_rectangle{
        let corners=if p.len()==2{rectangle_footprint(p[0],p[1])}else{None};
        let Some(corners)=corners else{plan.notice="Нужны два противоположных угла и площадь от 4 м²".into();plan.draft.truncate(1);return};
        p=corners.to_vec();
    }
    p.dedup_by(|a,b|a.distance(*b)<0.2);
    match plan.tool{
        PlanTool::Building=>{
            if !precision::simple_ring(&p){plan.notice="Нужен контур здания без самопересечений, от 4 м²".into();return}
            let footprint=poly(&p);
            if plan.buildings.iter().any(|b|b.footprint.intersection(&footprint).unsigned_area()>0.01)||plan.pinned.values().any(|b|b.footprint.intersection(&footprint).unsigned_area()>0.01)||road_obstacles(streets).iter().any(|p|p.intersection(&footprint).unsigned_area()>0.01){plan.notice="Контур пересекает здание или дорогу".into();return}
            let key=new_id();let count=plan.building_floors.clamp(1,250);let height=plan.building_height.clamp(0.5,1000.);
            let mut spec=BuildingSpec::new(count,0);
            let kind=if let Some(t)=plan.building_typology {t.apply(&mut spec);t.kind()}else{0};
            spec.roof=plan.building_roof;spec.floors.resize(count,kind);
            if let Err(e)=spec.roof.shape_support(&footprint){plan.notice=format!("{e}. Выберите плоскую или односкатную кровлю.");return}
            plan.building_overrides.insert(key,spec);
            plan.store_native_building(BuildingRecord{source:None,key,owner:None,footprint,height,floor:height/count as f32,count,kind,imported:false});plan.selected=Some(Pick::Building(key));
        },
        PlanTool::Surface=>{
            if !precision::simple_ring(&p){plan.notice="Нужен контур покрытия без самопересечений, от 4 м²".into();return}
            if let Err(e)=plan.create_amenity(p,true){plan.notice=e;return}
            plan.draft.clear();plan.set_tool(PlanTool::Select);return
        },
        PlanTool::Zone|PlanTool::Parking|PlanTool::Boundary=>{if !precision::simple_ring(&p){plan.notice="Нужны минимум три точки без самопересечений.".into();return}if plan.tool==PlanTool::Boundary{plan.boundary=p;plan.boundary_source=None;plan.selected=Some(Pick::Boundary);}else if plan.tool==PlanTool::Zone{let mut spec=plan.spec.clone();if let Some(d)=districts::parent(&plan.districts,&p){d.apply(&mut spec);}plan.zones.push(Zone{id:new_id(),poly:p,spec});plan.selected=Some(Pick::Zone(plan.zones.len()-1));}else{plan.parking.push(p);plan.parking_ids.push(new_id());plan.selected=Some(Pick::Parking(plan.parking.len()-1));}},
        PlanTool::Bridge|PlanTool::Viaduct|PlanTool::Tunnel=>{if p.len()!=2||p[0].distance(p[1])<10.{plan.notice="Длина сооружения от 10 м.".into();return}
            if plan.structures.iter().any(|s| (s.a.distance(p[0])<0.35 && s.b.distance(p[1])<0.35)||(s.a.distance(p[1])<0.35 && s.b.distance(p[0])<0.35)){
                plan.draft.truncate(1);plan.notice="Пролёт уже существует.".into();return
            }
            plan.structures.push(Structure{id:new_id(),a:p[0],b:p[1],height:plan.height,kind:plan.tool,profile:plan.deck_profile.clone().unwrap_or_else(||Profile{section:None,..streets.default_profile.clone()}),span:plan.bridge_span,pier_width:plan.bridge_pier,deck:plan.bridge_deck,grade:plan.bridge_grade,railing:plan.bridge_railing,style:if plan.tool==PlanTool::Tunnel{0}else{plan.bridge_style}});plan.selected=Some(Pick::Structure(plan.structures.len()-1));},
        _=>return
    }plan.dirty=true;plan.notice="Геометрия создана".into();plan.set_tool(PlanTool::Select);
}
fn ray_triangle(origin:Vec3,dir:Vec3,a:Vec3,b:Vec3,c:Vec3)->Option<f32>{
    let e=b-a;let f=c-a;let h=dir.cross(f);let det=e.dot(h);if det.abs()<0.000001{return None}
    let u=(origin-a).dot(h)/det;if !(0.0..=1.0).contains(&u){return None}
    let q=(origin-a).cross(e);let v=dir.dot(q)/det;if v<0.||u+v>1.{return None}
    let t=f.dot(q)/det;if t>=0.{Some(t)}else{None}
}
fn pick_elevated(origin:Vec3,ray:Vec3,plan:&Planning,import:&ImportState)->Option<Pick>{if plan.layer_mask&1==0{return None}
    let mut best=None;let mut distance=f32::INFINITY;
    for (i,s) in plan.structures.iter().enumerate(){if s.kind==PlanTool::Tunnel{continue}
        let len=s.a.distance(s.b);if len<1.{continue}let dir=(s.b-s.a)/len;let n=Vec2::new(-dir.y,dir.x);let width=s.profile.total()/2.;
        let ramp=(1.5*s.height/(s.grade/100.).max(0.01)).min(len*0.45);let steps=(len/4.).ceil().clamp(8.,180.) as usize;
        let at=|t:f32,side:f32,dy:f32|{let p=s.a+dir*t+n*side*width;Vec3::new(p.x,import.elevation(p)+s.level(t,s.joins(&plan.structures))+0.19+dy,p.y)};
        for j in 0..steps{
            let t0=len*j as f32/steps as f32;let t1=len*(j+1) as f32/steps as f32;
            let l=at(t0,-1.,0.);let r=at(t0,1.,0.);let ll=at(t1,-1.,0.);let rr=at(t1,1.,0.);
            let mut quads=vec![[l,r,rr,ll]];
            for side in [-1.,1.]{quads.push([at(t0,side,-s.deck),at(t0,side,0.),at(t1,side,0.),at(t1,side,-s.deck)]);}
            for [a,b,c,d] in quads{for tri in [[a,b,c],[a,c,d]]{if let Some(t)=ray_triangle(origin,ray,tri[0],tri[1],tri[2]){if t<distance{distance=t;best=Some(Pick::Structure(i));}}}}
        }
    }best
}
fn pick_object(p:Vec2,plan:&Planning,streets:&StreetEditor)->Option<Pick>{
    let point=geo::Point::new(p.x as f64,p.y as f64);
    if plan.layer_mask&1!=0{if let Some((i,_))=plan.stops.iter().enumerate().find(|(_,s)|stop_location(s.p,s.mode,streets).is_some_and(|(q,_)|q.distance(p)<4.)){return Some(Pick::Stop(i))}
    if let Some((i,_))=plan.structures.iter().enumerate().filter(|(_,s)|s.kind!=PlanTool::Tunnel||plan.show_tunnels).filter(|(_,s)|super::streets::closest(p,s.a,s.b).distance(p)<s.profile.total()/2.+2.).min_by(|(_,a),(_,b)|super::streets::closest(p,a.a,a.b).distance(p).total_cmp(&super::streets::closest(p,b.a,b.b).distance(p))){return Some(Pick::Structure(i))}}
    if plan.layer_mask&1!=0{if let Some(i)=streets.select_indexed(p){return Some(Pick::Street(i))}}
    if plan.layer_mask&4!=0{if let Some(b)=plan.building_pick_index.pick_point(p,plan.buildings.len()).into_iter().rev().map(|i|&plan.buildings[i]).find(|b|b.footprint.intersects(&point)){return Some(Pick::Building(b.key))}}
    if plan.layer_mask&2==0{return None}if let Some((i,_))=plan.parking.iter().enumerate().rev().find(|(_,v)|poly(v).intersects(&point)){return Some(Pick::Parking(i))}
    if let Some((i,_))=plan.zones.iter().enumerate().rev().find(|(_,z)|poly(&z.poly).intersects(&point)){return Some(Pick::Zone(i))}
    if plan.boundary.len()>2&&(0..plan.boundary.len()).any(|i|super::streets::closest(p,plan.boundary[i],plan.boundary[(i+1)%plan.boundary.len()]).distance(p)<3.){return Some(Pick::Boundary)}None
}
fn chain_at(points:&[Vec2],cum:&[f32],t:f32)->Vec2{
    for i in 0..points.len().saturating_sub(1){if t<=cum[i+1]||i+2==points.len(){let len=cum[i+1]-cum[i];return points[i].lerp(points[i+1],((t-cum[i])/len.max(0.0001)).clamp(0.,1.));}}
    points.first().copied().unwrap_or(Vec2::ZERO)
}
fn stop_location(p:Vec2,mode:u8,streets:&StreetEditor)->Option<(Vec2,Vec2)>{
    let mut best=None;let mut distance=f32::INFINITY;
    for s in &streets.streets{
        let compatible=match mode{0=>[BandKind::Travel,BandKind::Bus,BandKind::Brt].into_iter().any(|kind|s.profile.band_count(kind)>0),1=>s.profile.band_count(BandKind::Brt)>0,2=>s.profile.band_count(BandKind::Tram)>0,_=>s.profile.band_count(BandKind::Rail)>0};
        if s.layer!=0||s.profile.total()<3.||!compatible||s.points.len()<2{continue}
        let half=match mode{0=>5.,1=>9.,2=>15.,_=>24.};let mut cum=vec![0.];
        let mut nearest=f32::INFINITY;let mut station=0.;
        for w in s.points.windows(2){let len=w[0].distance(w[1]);let start=*cum.last().unwrap();let q=super::streets::closest(p,w[0],w[1]);let d=p.distance(q);if d<nearest{nearest=d;station=start+w[0].distance(q);}cum.push(start+len);}
        let total=*cum.last().unwrap();
        let [min,max]=s.profile.bounds();
        if total<2.*half||nearest>min.abs().max(max)+3.{continue}
        let station=station.clamp(half,total-half);let center=chain_at(&s.points,&cum,station);let a=chain_at(&s.points,&cum,station-half);let b=chain_at(&s.points,&cum,station+half);
        let d=(b-a).normalize_or_zero();if d.length_squared()<0.5{continue}
        // A rigid platform must not extend across a sharp bend. A finely sampled
        // straight or gently curved street is accepted using arclength, not segment length.
        let deviation=[-0.5,0.,0.5].into_iter().map(|f|{let q=chain_at(&s.points,&cum,station+half*f);q.distance(super::streets::closest(q,a,b))}).fold(0_f32,f32::max);
        if deviation>(if mode>=2{0.45}else{0.9}){continue}
        let n=Vec2::new(-d.y,d.x);
        let lateral=(p-center).dot(n);
        let offset = if mode >= 2 {
            let kind = if mode == 2 { BandKind::Tram } else { BandKind::Rail };
            s.profile.section.as_ref().and_then(|section| {
                section.spans().filter(|span| span.kind == kind)
                    .map(|span| span.center())
                    .min_by(|a,b| (a-lateral).abs().total_cmp(&(b-lateral).abs()))
            }).unwrap_or(0.0)
        } else if lateral < 0.0 { (min + 1.5).min(0.0) } else { (max - 1.5).max(0.0) };
        let q=center+n*offset;let dist=p.distance(q);if dist<distance{distance=dist;best=Some((q,d));}
    }best
}
pub fn planning_input(atlas:Res<Atlas>,mut plan:ResMut<Planning>,mut streets:ResMut<StreetEditor>,import:Res<ImportState>,keys:Res<ButtonInput<KeyCode>>,mouse:Res<ButtonInput<MouseButton>>,window:Query<&Window,With<PrimaryWindow>>,camera:Query<(&Camera,&GlobalTransform),With<Camera3d>>){
    if atlas.desk==Desk::Simulation {return}
    if import.publishing{return}
    if atlas.desk==Desk::Analytics {
        if keys.just_pressed(KeyCode::Escape){plan.network.picking=None;}
        if plan.stats_tab==0 && plan.network.picking.is_some() && !streets.ui_blocked && !import.map_open && mouse.just_pressed(MouseButton::Left){
            if let Some(p)=window.get_single().ok().and_then(|w|w.cursor_position()).and_then(|p|{
                let (cam,t)=camera.get_single().ok()?;
                let ray=cam.viewport_to_world(t,p).ok()?;
                atlas.pointer(&import,ray.origin,*ray.direction)
            }){plan.network.pick_node(p,&streets);}
        }
        return
    }
    if (atlas.desk==Desk::Territory && !atlas.browser.editing()) ||(atlas.map()&&atlas.access.open)||import.map_open||import.terrain_editor.owns_click(){return}let plan=&mut *plan;let streets=&mut *streets;
    if plan.precision.open && plan.precision.measuring && plan.tool==PlanTool::Select{
        if keys.just_pressed(KeyCode::Escape){plan.precision.measuring=false;return}
        if streets.ui_blocked {plan.hover=None;return}
        plan.hover=window.get_single().ok().and_then(|w|w.cursor_position()).and_then(|p|{
            let (cam,t)=camera.get_single().ok()?;
            let ray=cam.viewport_to_world(t,p).ok()?;
            atlas.pointer(&import,ray.origin,*ray.direction)
        }).map(|q|plan.precise(q,streets,None,true));
        if mouse.just_pressed(MouseButton::Left){
            if let Some(p)=plan.hover{plan.precision.ruler.push(p);}
        }
        return
    }
    if !streets.keyboard_blocked{
        if keys.just_pressed(KeyCode::KeyV)&&!keys.pressed(KeyCode::SuperLeft)&&!keys.pressed(KeyCode::SuperRight)&&!keys.pressed(KeyCode::ControlLeft)&&!keys.pressed(KeyCode::ControlRight){plan.set_tool(PlanTool::Select);streets.draft.clear();}
        if atlas.desk!=Desk::Analytics{if keys.just_pressed(KeyCode::KeyM){plan.set_tool(PlanTool::Vertex);streets.draft.clear();}}
        if keys.just_pressed(KeyCode::Escape){plan.pick_parking_entrance=None;plan.draft.clear();streets.draft.clear();plan.set_tool(PlanTool::Select);return}
        let cmd=keys.pressed(KeyCode::SuperLeft)||keys.pressed(KeyCode::SuperRight)||keys.pressed(KeyCode::ControlLeft)||keys.pressed(KeyCode::ControlRight);

        if !cmd && matches!(atlas.desk,Desk::Site|Desk::Streets|Desk::Territory){for (k,t) in [(KeyCode::KeyR,Tool::Line),(KeyCode::KeyC,Tool::Curve),(KeyCode::KeyF,Tool::Freehand)]{if keys.just_pressed(k){plan.stats_open=false;plan.set_tool(PlanTool::None);streets.set_tool(t);}}}
        if plan.kind_matches(atlas.desk)&&plan.tool!=PlanTool::None&&(keys.just_pressed(KeyCode::Delete)||keys.just_pressed(KeyCode::Backspace)){plan.delete(streets);}
        if keys.just_pressed(KeyCode::Enter)&&matches!(plan.tool,PlanTool::Zone|PlanTool::Parking|PlanTool::Boundary|PlanTool::Building|PlanTool::Surface){complete(plan,streets);}
    }
    if plan.tool==PlanTool::None{return}
    let view_ray=window.get_single().ok().and_then(|w|w.cursor_position()).and_then(|p|{let (cam,t)=camera.get_single().ok()?;cam.viewport_to_world(t,p).ok()});
    let pointer=view_ray.as_ref().and_then(|ray|{atlas.pointer(&import,ray.origin,*ray.direction)});
    if mouse.just_released(MouseButton::Left){if let Some((_,points))=plan.drag.take(){if !streets.ui_blocked{plan.apply_vertices(streets,points);}return}}
    if streets.ui_blocked{plan.hover=None;if mouse.just_released(MouseButton::Left){plan.rectangle_drag=false;}return}
    let pointer=pointer.map(|p|{
        if atlas.desk==Desk::Territory && streets.snap_enabled &&
            (plan.drag.is_some() || !matches!(plan.tool,PlanTool::Select|PlanTool::Vertex|PlanTool::Stop)){
            atlas.browser.snap(&import.link,p,streets.snap_radius)
        }else{p}
    });
    plan.hover=pointer.and_then(|p|if plan.tool==PlanTool::Stop{stop_location(p,plan.stop_mode,streets).map(|v|v.0)}else if matches!(plan.tool,PlanTool::Select|PlanTool::Vertex)&&plan.drag.is_none()&&plan.pick_parking_entrance.is_none(){Some(p)}else{Some(plan.precise(p,streets,plan.drag.as_ref().and(plan.selected),matches!(plan.tool,PlanTool::Zone|PlanTool::Parking|PlanTool::Boundary|PlanTool::Building|PlanTool::Surface)))});
    if plan.tool==PlanTool::Building&&plan.building_rectangle{
        if !mouse.pressed(MouseButton::Left)&&!mouse.just_released(MouseButton::Left){plan.rectangle_drag=false;}
        if mouse.pressed(MouseButton::Right){plan.rectangle_drag=false;return}
        let hover=plan.hover;rectangle_pointer(plan,streets,hover,mouse.just_pressed(MouseButton::Left),mouse.just_released(MouseButton::Left));
        return
    }
    let Some(p)=pointer else{return};
    if mouse.pressed(MouseButton::Right){return}
    if plan.tool==PlanTool::Vertex&&mouse.pressed(MouseButton::Left){
        if let Some((j,points))=&mut plan.drag{points[*j]=plan.hover.unwrap_or(p);return}
    }
    if !mouse.just_pressed(MouseButton::Left){return}
    if let Some(id)=plan.pick_parking_entrance.take() {
        if matches!(plan.selected,Some(Pick::Parking(i)) if plan.parking_ids.get(i)==Some(&id)) && !plan.locked.contains(&id) {
            plan.parking_entrances.insert(id,p);
            plan.dirty=true;
            return;
        }
    }
    if plan.tool==PlanTool::Junction {
        if plan.layer_mask&1!=0 { streets.pick_junction(p); }
        return;
    }
    if matches!(plan.tool,PlanTool::Select|PlanTool::Vertex){
        if plan.tool==PlanTool::Vertex&&plan.native_vertex_editable(){
            let points=plan.vertices(streets);if let Some((j,q))=points.iter().enumerate().min_by(|a,b|a.1.distance(p).total_cmp(&b.1.distance(p))){if q.distance(p)<if atlas.desk==Desk::Territory{atlas.browser.handle_radius()}else{8.}{plan.drag=Some((j,points));return}}
        }
        let asset=plan.pick_amenity_point(p,view_ray.as_ref().map(|r|(r.origin,*r.direction)),&import,atlas.map());
        if let Some(i)=asset{plan.selected=None;plan.multi.clear();streets.selected=None;plan.district_ui.selected=Some(i);return}
        plan.district_ui.selected=None;
        let picked=match atlas.desk{
            Desk::Zones if keys.pressed(KeyCode::AltLeft)||keys.pressed(KeyCode::AltRight)=>plan.zones.iter().rposition(|z|poly(&z.poly).intersects(&geo::Point::new(p.x as f64,p.y as f64))).map(Pick::Zone),
            Desk::Territory=>pick_object(p,plan,streets).or_else(|| {
                if plan.layer_mask & 1 == 0 {return None}
                let radius = atlas.browser.handle_radius()*0.625;
                streets.streets.iter().enumerate().flat_map(|(i,street)| {
                    street.points.windows(2).map(move |w| {
                        (i,super::streets::closest(p,w[0],w[1]).distance_squared(p))
                    })
                }).filter(|(_,d)| *d<=radius*radius)
                    .min_by(|a,b|a.1.total_cmp(&b.1)).map(|(i,_)|Pick::Street(i))
            }),
            _ if atlas.map()=>pick_object(p,plan,streets),
            _=>view_ray.as_ref().and_then(|r|pick_elevated(r.origin,*r.direction,plan,&import).or_else(||pick_building(r.origin,*r.direction,plan,&import))).or_else(||pick_object(p,plan,streets))
        };let picked=picked.filter(|&o|!atlas.map()||plan.object_id(o,streets).is_none_or(|id|plan.layers.visible(id)));
        if picked.is_none()||keys.pressed(KeyCode::AltLeft)||keys.pressed(KeyCode::AltRight){if let Some(i)=plan.pick_surface(p){plan.selected=None;plan.multi.clear();streets.selected=None;plan.district_ui.selected=Some(i);return}}
        if keys.pressed(KeyCode::ShiftLeft)||keys.pressed(KeyCode::ShiftRight){if let Some(old)=plan.selected.and_then(|p|plan.object_id(p,streets)){if !plan.multi.contains(&old){plan.multi.push(old);}}if let Some(id)=picked.and_then(|p|plan.object_id(p,streets)){if let Some(i)=plan.multi.iter().position(|&x|x==id){plan.multi.remove(i);plan.selected=plan.multi.last().and_then(|&id|plan.pick_id(id,streets));}else{plan.multi.push(id);plan.selected=picked;}}}else{plan.multi.clear();plan.selected=picked;}streets.selected=if let Some(Pick::Street(i))=plan.selected{Some(i)}else{None};return
    }
    if plan.tool==PlanTool::Amenity {
        if let Err(e)=plan.create_amenity(vec![p],false){plan.notice=e;}else{plan.set_tool(PlanTool::Select);}return
    }
    if plan.tool==PlanTool::Stop{
        if let Some((q,_))=stop_location(p,plan.stop_mode,streets){plan.stops.push(Stop{id:new_id(),p:q,mode:plan.stop_mode,shelter:true});plan.selected=Some(Pick::Stop(plan.stops.len()-1));plan.dirty=true;plan.set_tool(PlanTool::Select);}else{plan.notice="Укажите улицу или путь с местом под платформу.".into();}return
    }
    let mut q=plan.hover.unwrap_or(p);
    if plan.drawing_deck() && streets.snap_enabled{
        if let Some(end)=plan.structures.iter().flat_map(|s|[s.a,s.b])
            .filter(|v|v.distance(p)<=streets.snap_radius.max(1.))
            .min_by(|a,b|a.distance(p).total_cmp(&b.distance(p))){q=end;}
    }
    if matches!(plan.tool,PlanTool::Zone|PlanTool::Parking|PlanTool::Boundary|PlanTool::Building|PlanTool::Surface){
        if let Some(first)=plan.draft.first().copied(){if plan.draft.len()>=3&&q.distance(first)<streets.snap_radius.max(1.5){complete(plan,streets);return}}

    }
    if plan.draft.last().is_none_or(|v|v.distance(q)>0.2){plan.draft.push(q);}
    if plan.draft.len()==2&&matches!(plan.tool,PlanTool::Bridge|PlanTool::Tunnel|PlanTool::Viaduct){complete(plan,streets);}
}
pub fn preview_planning(atlas:Res<Atlas>,plan:Res<Planning>,streets:Res<StreetEditor>,mut gizmos:Gizmos,import:Res<ImportState>){
    let _timer=crate::performance::planning_preview_timer();
    let v=|p:Vec2|Vec3::new(p.x,0.40,p.y);let c=Color::srgb(0.1,0.65,0.95);
    if !atlas.map(){
        if let Some(item)=plan.district_ui.selected.and_then(|i|plan.districts.get(i)){if let Some(s)=&item.amenity{
            let pts=if s.kind==amenity::AssetKind::Paving{item.points.clone()}else{s.footprint(item.points[0])};
            for j in 0..pts.len(){projection::line(&mut gizmos,&import,v(pts[j]),v(pts[(j+1)%pts.len()]),c);}
        }}
        if plan.tool==PlanTool::Amenity{if let Some(p)=plan.hover{let pts=plan.amenity_draft.footprint(p);for j in 0..4{projection::line(&mut gizmos,&import,v(pts[j]),v(pts[(j+1)%4]),c);}}}
    }
    if (atlas.desk==Desk::Analytics || plan.stats_open) && plan.stats_tab==0 {
    for (i,node) in plan.network.anchors.iter().enumerate(){
        if let Some(id)=node{
            let p=v(plan.network.nodes[*id].0);
            let ink=if i==0{Color::srgb(0.1,0.65,1.)}else{Color::srgb(1.,0.22,0.05)};
            projection::line(&mut gizmos,&import,p,p+Vec3::Y*7.,ink);
            for axis in [Vec3::X,Vec3::Z]{projection::line(&mut gizmos,&import,p-axis*2.,p+axis*2.,ink);}
        }
    }
    let mut trace=|idx:usize,start:usize,fraction:f32,color:Color,lift:f32|{
        let e=plan.network.edges[idx];
        let a=plan.network.nodes[start].0;
        let b=plan.network.nodes[if start==e.start{e.end}else{e.start}].0;
        let deck=plan.network.deck_index.get(&idx).map(|&i|&plan.structures[i]);
        let len=a.distance(b);
        let point=|u:f32|{
            let h=deck.filter(|s|s.kind!=PlanTool::Tunnel).map_or(0.,|s|{
                s.level(if a.distance(s.a)<0.36{u*len}else{(1.-u)*len},s.joins(&plan.structures))
            });
            v(a.lerp(b,u))+Vec3::Y*(h+lift)
        };
        let steps=if deck.is_some(){32}else{1};
        for k in 0..steps{
            projection::line(&mut gizmos,&import,point(fraction*k as f32/steps as f32),
                point(fraction*(k+1) as f32/steps as f32),color);
        }
    };
    for &(i,u,f) in &plan.network.reach{trace(i,u,f,Color::srgb(0.06,0.82,0.47),0.12);}
    if let Some((_,_,path))=&plan.network.route {
        for &idx in path {trace(idx,plan.network.edges[idx].start,1.,Color::srgb(1.,0.35,0.02),0.23);}
    }
    }
    if plan.precision.open{
        let mut points=plan.precision.ruler.clone();
        if plan.precision.measuring{points.extend(plan.hover);}
        for w in points.windows(2){projection::line(&mut gizmos,&import,v(w[0]),v(w[1]),Color::srgb(1.,0.4,0.1));}
    }
    if plan.tool==PlanTool::None{return}
    if let Some(Pick::Parking(index))=plan.selected {
        if let Some(check)=plan.metrics.parking_access.get(index) {
            for route in &check.routes {
                for pair in route.windows(2) { projection::line(&mut gizmos,&import,v(pair[0]),v(pair[1]),Color::srgb(0.13,0.82,0.68)); }
            }
        }
        if let Some(&entry)=plan.parking_ids.get(index).and_then(|id|plan.parking_entrances.get(id)) {
            for axis in [Vec2::X,Vec2::Y] { projection::line(&mut gizmos,&import,v(entry-axis),v(entry+axis),Color::srgb(0.13,0.82,0.68)); }
        }
    }
    if plan.tool==PlanTool::Junction {
        if plan.layer_mask&1!=0 { streets.preview_junctions(&mut gizmos,&import); }
        return;
    }
    if matches!(plan.tool,PlanTool::Select|PlanTool::Vertex){
        if !atlas.map(){plan.outlines(&streets,|pts,closed|{
            for w in pts.windows(2){projection::line(&mut gizmos,&import,v(w[0]),v(w[1]),c);}
            if closed&&pts.len()>2{projection::line(&mut gizmos,&import,v(pts[0]),v(pts[pts.len()-1]),c);}
        });}
        let pts=plan.drag.as_ref().map(|(_,p)|p.clone()).unwrap_or_else(||plan.vertices(&streets));
        let height=match plan.selected{Some(Pick::Structure(i))=>{let s=&plan.structures[i];if s.kind==PlanTool::Tunnel{0.4}else{s.height+s.deck+0.3}},Some(Pick::Building(key))=>plan.buildings.iter().find(|b|b.key==key).map(|b|b.height+0.2).unwrap_or(0.4),_=>0.4};
        let pos=|p:Vec2|Vec3::new(p.x,height,p.y);
        for w in pts.windows(2){projection::line(&mut gizmos,&import,pos(w[0]),pos(w[1]),c);}
        if pts.len()>2&&matches!(plan.selected,Some(Pick::Zone(_)|Pick::Parking(_)|Pick::Boundary|Pick::Building(_))){projection::line(&mut gizmos,&import,pos(pts[0]),pos(*pts.last().unwrap()),c);}
        if plan.kind_matches(atlas.desk)&&plan.tool==PlanTool::Vertex&&plan.native_vertex_editable(){for p in pts{let q=v(p);projection::line(&mut gizmos,&import,q-Vec3::X*1.1,q+Vec3::X*1.1,c);projection::line(&mut gizmos,&import,q-Vec3::Z*1.1,q+Vec3::Z*1.1,c);}}
        return
    }
    let mut pts=plan.draft.clone();if plan.tool==PlanTool::Building&&plan.building_rectangle&&pts.len()==1{if let Some(h)=plan.hover{if let Some(points)=rectangle_corners(pts[0],h){for (a,b) in points.iter().zip(points.iter().cycle().skip(1)){if a!=b{projection::line(&mut gizmos,&import,v(*a),v(*b),c);}}}return}}if let Some(h)=plan.hover{if !pts.is_empty(){pts.push(h);}let p=v(h);projection::line(&mut gizmos,&import,p-Vec3::X,p+Vec3::X,c);projection::line(&mut gizmos,&import,p-Vec3::Z,p+Vec3::Z,c);}
    for w in pts.windows(2){projection::line(&mut gizmos,&import,v(w[0]),v(w[1]),c);}if pts.len()>2&&matches!(plan.tool,PlanTool::Zone|PlanTool::Parking|PlanTool::Boundary|PlanTool::Building|PlanTool::Surface){projection::line(&mut gizmos,&import,v(pts[0]),v(*pts.last().unwrap()),c);}
}
fn ring_points(r:&LineString<f64>)->Vec<Vec2>{r.0.iter().take(r.0.len().saturating_sub(1)).map(|p|Vec2::new(p.x as f32,p.y as f32)).collect()}
fn surface(p:&Polygon<f64>,y:f32)->Option<Mesh>{
    let mut pts=ring_points(p.exterior());let mut holes=vec![];for ring in p.interiors(){holes.push(pts.len());pts.extend(ring_points(ring));}
    if pts.len()<3{return None}let coords:Vec<f64>=pts.iter().flat_map(|p|[p.x as f64,p.y as f64]).collect();let ix=earcutr::earcut(&coords,&holes,2).ok()?;let mut idx=vec![];for t in ix.chunks_exact(3){let (a,b,c)=(pts[t[0]],pts[t[1]],pts[t[2]]);if (b-a).perp_dot(c-a)>0.{idx.extend([t[0] as u32,t[2] as u32,t[1] as u32]);}else{idx.extend([t[0] as u32,t[1] as u32,t[2] as u32]);}}
    let uv=pts.iter().map(|p|[p.x/4.,p.y/4.]).collect::<Vec<_>>();let mut mesh=Mesh::new(PrimitiveTopology::TriangleList,RenderAssetUsages::default()).with_inserted_attribute(Mesh::ATTRIBUTE_POSITION,pts.iter().map(|p|[p.x,y,p.y]).collect::<Vec<_>>()).with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL,vec![[0.,1.,0.];pts.len()]).with_inserted_attribute(Mesh::ATTRIBUTE_UV_0,uv).with_inserted_indices(Indices::U32(idx));let _=mesh.generate_tangents();Some(mesh)
}
fn zone_flat(c:&mut Commands,m:&mut Assets<Mesh>,p:&Polygon<f64>,y:f32,mat:&Handle<StandardMaterial>){if let Some(mesh)=surface(p,y){c.spawn((PlanMesh,ZonePart,Mesh3d(m.add(mesh)),MeshMaterial3d(mat.clone())));}}
fn transport_flat(c:&mut Commands,m:&mut Assets<Mesh>,p:&Polygon<f64>,y:f32,mat:&Handle<StandardMaterial>){if let Some(mesh)=surface(p,y){c.spawn((PlanMesh,TransportPart,Mesh3d(m.add(mesh)),MeshMaterial3d(mat.clone())));}}
fn flat(c:&mut Commands,m:&mut Assets<Mesh>,p:&Polygon<f64>,y:f32,mat:&Handle<StandardMaterial>){if let Some(mesh)=surface(p,y){c.spawn((PlanMesh,Mesh3d(m.add(mesh)),MeshMaterial3d(mat.clone())));}}
fn box_at(c:&mut Commands,unit:&Handle<Mesh>,mat:&Handle<StandardMaterial>,pos:Vec3,size:Vec3){
    c.spawn((PlanMesh,TransportPart,Mesh3d(unit.clone()),MeshMaterial3d(mat.clone()),Transform::from_translation(pos).with_scale(size)));
}
#[derive(Default)]
struct BoxBatch{anchors:projection::BuildingAnchors,positions:Vec<[f32;3]>,normals:Vec<[f32;3]>,indices:Vec<u32>}
impl BoxBatch{
    fn add(&mut self,center:Vec3,size:Vec3){
        let half=size*0.5;
        for (normal,u,v) in [(Vec3::X,Vec3::Y,Vec3::Z),(-Vec3::X,Vec3::Z,Vec3::Y),(Vec3::Y,Vec3::Z,Vec3::X),(-Vec3::Y,Vec3::X,Vec3::Z),(Vec3::Z,Vec3::X,Vec3::Y),(-Vec3::Z,Vec3::Y,Vec3::X)]{
            let face=center+normal*half;let a=u*half;let b=v*half;let k=self.positions.len() as u32;
            for p in [face-a-b,face+a-b,face+a+b,face-a+b]{self.positions.push(p.to_array());self.normals.push(normal.to_array());}
            self.indices.extend([k,k+1,k+2,k,k+2,k+3]);
        }
    }
    fn append(&mut self,other:BoxBatch,center:Vec2){self.anchors.0.push((other.positions.len(),center));let base=self.positions.len() as u32;self.positions.extend(other.positions);self.normals.extend(other.normals);self.indices.extend(other.indices.into_iter().map(|i|i+base));}
    fn spawn(self,c:&mut Commands,m:&mut Assets<Mesh>,material:Handle<StandardMaterial>){if self.indices.is_empty(){return}
        let uv=self.positions.iter().zip(&self.normals).map(|(p,n)|if n[1].abs()>0.5{[p[0]/4.,p[2]/4.]}else if n[0].abs()>n[2].abs(){[p[2]/4.,p[1]/4.]}else{[p[0]/4.,p[1]/4.]}).collect::<Vec<_>>();
        let mut mesh=Mesh::new(PrimitiveTopology::TriangleList,RenderAssetUsages::default()).with_inserted_attribute(Mesh::ATTRIBUTE_POSITION,self.positions).with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL,self.normals).with_inserted_attribute(Mesh::ATTRIBUTE_UV_0,uv).with_inserted_indices(Indices::U32(self.indices));let _=mesh.generate_tangents();c.spawn((PlanMesh,BuildingVisual,self.anchors,Mesh3d(m.add(mesh)),MeshMaterial3d(material)));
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
fn spawn_section(c:&mut Commands,m:&mut Assets<Mesh>,mat:&Handle<StandardMaterial>,a:Vec2,dir:Vec2,len:f32,steps:usize,offset:f32,width:f32,bottom:f32,top:f32,h:impl Fn(f32)->f32){if let Some(mesh)=sweep_section(a,dir,len,steps,offset,width,bottom,top,h){c.spawn((PlanMesh,TransportPart,Mesh3d(m.add(mesh)),MeshMaterial3d(mat.clone())));}}
fn ramp_height(t:f32,len:f32,ramp:f32,height:f32)->f32{
    let u=(t.min(len-t)/ramp.max(0.1)).clamp(0.,1.);height*u*u*(3.-2.*u)
}
fn random01(seed:&mut u32)->f32{*seed=seed.wrapping_mul(1664525).wrapping_add(1013904223);(*seed>>8) as f32/16777216.}
fn longest_axis(p:&Polygon<f64>)->Vec2{
    let mut best=Vec2::X;let mut len=0.;for w in p.exterior().0.windows(2){let d=Vec2::new((w[1].x-w[0].x) as f32,(w[1].y-w[0].y) as f32);if d.length_squared()>len{len=d.length_squared();best=d.normalize_or_zero();}}best
}
fn map_poly(p:&Polygon<f64>,map:impl Fn(Vec2)->Vec2)->Polygon<f64>{
    let ring=|r:&LineString<f64>|LineString::new(r.0.iter().map(|q|{let v=map(Vec2::new(q.x as f32,q.y as f32));GCoord{x:v.x as f64,y:v.y as f64}}).collect());
    Polygon::new(ring(p.exterior()),p.interiors().iter().map(ring).collect())
}
const TREE_FACADE_DISTANCE:f32=5.0;
fn tree_cell(q:Vec2)->(i32,i32){((q.x/24.).floor() as i32,(q.y/24.).floor() as i32)}
fn tree_clear_of_building(q:Vec2,p:&Polygon<f64>)->bool {
    if p.contains(&geo::Point::new(q.x as f64,q.y as f64)){return false;}
    std::iter::once(p.exterior()).chain(p.interiors()).all(|ring|ring.lines().all(|edge|{
        let v=|p:GCoord<f64>|Vec2::new(p.x as f32,p.y as f32);
        closest(q,v(edge.start),v(edge.end)).distance_squared(q)>=TREE_FACADE_DISTANCE.powi(2)
    }))
}
impl Planning {
    pub fn can_place_tree(&self,q:Vec2)->bool{
        self.tree_clearance.get(&tree_cell(q)).is_none_or(|ids|{
            ids.iter().all(|&id|tree_clear_of_building(q,&self.buildings[id].footprint))
        })
    }

    fn index_tree_clearance(&mut self){
        self.tree_clearance.clear();
        for (i,b) in self.buildings.iter().enumerate(){
            let Some((lo,hi))=bounds(&b.footprint)else{continue;};
            let (x0,y0)=tree_cell(lo-Vec2::splat(TREE_FACADE_DISTANCE));
            let (x1,y1)=tree_cell(hi+Vec2::splat(TREE_FACADE_DISTANCE));
            for x in x0..=x1 {for y in y0..=y1 {self.tree_clearance.entry((x,y)).or_default().push(i);}}
        }
    }
}

fn frontage_strips(building:&Polygon<f64>,street_edges:&[(Vec2,Vec2,Vec2)],reach:f32)->MultiPolygon<f64>{
    let mut strips=Vec::new();
    for wall in building.exterior().lines() {
        let v=|p:GCoord<f64>|Vec2::new(p.x as f32,p.y as f32);
        let (a,b)=(v(wall.start),v(wall.end));
        let axis=(b-a).normalize_or_zero();
        let normal=Vec2::new(-axis.y,axis.x);
        let length=a.distance(b);
        if length<0.7 {continue;}
        for &(c,d,outward) in street_edges {
            if ((a+b)*0.5-c).dot(outward)< -0.01 {continue;}
            if axis.dot((d-c).normalize_or_zero()).abs()<0.94 {continue;}
            let (u,w)=((c-a).dot(axis),(d-a).dot(axis));
            let lo=u.min(w).max(0.);
            let hi=u.max(w).min(length);
            if hi-lo<0.65{continue;}
            let at=|x:f32|c.lerp(d,((x-u)/(w-u)).clamp(0.,1.));
            let (p,q)=(at(lo),at(hi));
            let (gap1,gap2)=((p-a).dot(normal),(q-a).dot(normal));
            if gap1*gap2<=0.||gap1.abs().max(gap2.abs())>reach {continue;}
            let outward=normal*gap1.signum()*0.03;
            let probe=a+axis*((lo+hi)*0.5)+outward*3.;
            if building.contains(&geo::Point::new(probe.x as f64,probe.y as f64)){continue;}
            strips.push(poly(&[a+axis*lo,a+axis*hi,q+outward,p+outward]));
        }
    }
    area_union(strips)
}

fn court_center(patch:&Polygon<f64>,axis:Vec2,program:u8)->Option<Vec2>{
    let (lo,hi)=bounds(patch)?;
    let q=(lo+hi)*0.5;
    let extent=match program {0=>Vec2::new(3.2,0.7),1=>Vec2::new(2.,1.5),2=>Vec2::new(2.5,2.),_=>return None};
    let envelope=map_poly(&rect(-extent,extent),|v|q+axis*v.x+axis.perp()*v.y);
    fits_parcel(patch,&envelope).then_some(q)
}
#[test]
fn rotated_court_checks_complete_envelope(){
    let d=Vec2::new(0.6,0.8);
    let patch=map_poly(&rect(Vec2::new(-3.,-2.5),Vec2::new(3.,2.5)),|v|d*v.x+d.perp()*v.y);
    assert!(court_center(&patch,d,2).is_some());
    assert!(court_center(&patch,Vec2::X,2).is_none());
}
fn courtyard_pad(garden:&Polygon<f64>,axis:Vec2)->Option<Polygon<f64>>{
    let normal=Vec2::new(-axis.y,axis.x);
    let local=map_poly(garden,|p|Vec2::new(p.dot(axis),p.dot(normal)));
    let (lo,hi)=bounds(&local)?;
    let mut best=None;
    let mid=(lo+hi)*0.5;
    let step=((hi-lo).max_element()/60.).max(2.);
    for size in [Vec2::new(9.,7.),Vec2::new(6.,5.)] {
        let mut y=lo.y+size.y*0.5+1.;
        while y+size.y*0.5+1.<=hi.y {
            let mut x=lo.x+size.x*0.5+1.;
            while x+size.x*0.5+1.<=hi.x {
                let position=Vec2::new(x,y);
                let half=size*0.5;
                let score=position.distance_squared(mid);
                if best.as_ref().is_none_or(|(prev,_)| score<*prev)
                    && fits_parcel(&local,&rect(position-half-Vec2::ONE,position+half+Vec2::ONE)) {
                    best=Some((score,rect(position-half,position+half)));
                }
                x+=step;
            }
            y+=step;
        }
        if let Some((_,pad))=best {return Some(map_poly(&pad,|p|axis*p.x+normal*p.y));}
    }
    None
}

fn area_union(polys:impl IntoIterator<Item=Polygon<f64>>)->MultiPolygon<f64>{
    let mut out=MultiPolygon(vec![]);for p in polys{if p.unsigned_area()>0.001{out=out.union(&MultiPolygon(vec![p]));}}out
}
// Negative offset via subtraction of a boundary band (including holes).
// Capsule-like strips approximate rounded offset corners without a new dependency.
fn inset(p:&Polygon<f64>,dist:f32)->MultiPolygon<f64>{
    if dist<=0.01{return MultiPolygon(vec![p.clone()])}
    let mut bands=vec![];
    for ring in std::iter::once(p.exterior()).chain(p.interiors().iter()){
        let points=ring_points(ring);if points.len()<3{continue}
        for i in 0..points.len(){let a=points[i];let b=points[(i+1)%points.len()];let d=(b-a).normalize_or_zero();if d.length_squared()<0.5{continue}
            let n=Vec2::new(-d.y,d.x)*dist;
            bands.push(poly(&[a-n,b-n,b+n,a+n]));
            bands.push(poly(&(0..16).map(|k|{let angle=k as f32*std::f32::consts::TAU/16.;a+Vec2::new(angle.cos(),angle.sin())*dist}).collect::<Vec<_>>()));
        }
    }
    MultiPolygon(vec![p.clone()]).difference(&area_union(bands))
}
fn inset_multi(p:&MultiPolygon<f64>,dist:f32)->MultiPolygon<f64>{MultiPolygon(p.0.iter().flat_map(|p|inset(p,dist).0).collect())}
fn footprint_ring(outer:&MultiPolygon<f64>,depth:f32)->(MultiPolygon<f64>,MultiPolygon<f64>){
    let inner=inset_multi(outer,depth);(outer.difference(&inner),inner)
}
fn take_green(area:&MultiPolygon<f64>,wanted:f64)->MultiPolygon<f64>{
    if wanted<=0.01{return MultiPolygon(vec![])}
    if wanted>=area.unsigned_area()-0.01{return area.clone()}
    let Some(b)=area.bounding_rect()else{return MultiPolygon(vec![])};let lo=Vec2::new(b.min().x as f32,b.min().y as f32);let hi=Vec2::new(b.max().x as f32,b.max().y as f32);
    let mut l=lo.x;let mut r=hi.x;
    for _ in 0..20{let mid=(l+r)/2.;let a=area.intersection(&MultiPolygon(vec![rect(lo-Vec2::splat(1.),Vec2::new(mid,hi.y+1.))])).unsigned_area();if a<wanted{l=mid}else{r=mid}}
    area.intersection(&MultiPolygon(vec![rect(lo-Vec2::splat(1.),Vec2::new((l+r)/2.,hi.y+1.))]))
}
fn perimeter_layout(part:&Polygon<f64>,spec:&ZoneSpec,cap:f64)->(Vec<Polygon<f64>>,MultiPolygon<f64>,MultiPolygon<f64>){
    let empty=|| (vec![],MultiPolygon(vec![]),MultiPolygon(vec![part.clone()]));
    let allowed=inset(part,spec.setback.max(0.5));if allowed.0.is_empty()||cap<16.{return empty()}
    // Only the outside boundary generates perimeter buildings; inner exclusion holes
    // from existing buildings do not create new rings of their own.
    let shell=Polygon::new(part.exterior().clone(),vec![]);
    let outer=inset(&shell,spec.setback.max(0.5));
    let fw=fire_width(spec);
    let at_depth=|depth:f32|{
        let (ring,court)=footprint_ring(&outer,depth);
        let ring=ring.intersection(&allowed);
        let court=court.intersection(&MultiPolygon(vec![part.clone()]));
        let drive=inset_multi(&court,fire_clearance(spec.height));let garden=inset_multi(&drive,fw);
        (ring,court,garden)
    };
    let max_depth=spec.perimeter_depth.max(3.);let mut lo=0.5;let mut hi=max_depth;
    let (trial,_,garden)=at_depth(max_depth);
    if trial.unsigned_area()<=cap&&garden.unsigned_area()>=16.{lo=max_depth;}else{
        for _ in 0..10{let depth=(lo+hi)/2.;let (ring,_,garden)=at_depth(depth);
            if ring.unsigned_area()>cap||garden.unsigned_area()<16.{hi=depth;}else{lo=depth;}}
    }
    let (ring,court,garden)=at_depth(lo);
    if lo<2.8||court.0.is_empty()||garden.unsigned_area()<16.{return empty()}
    // Open a gate through the perimeter on the longest street-facing edge (proxy).
    let edge=part.exterior().0.windows(2).max_by(|a,b|{let len=|w:&[GCoord<f64>]|(w[1].x-w[0].x).powi(2)+(w[1].y-w[0].y).powi(2);len(a).total_cmp(&len(b))});
    let Some(e)=edge else{return empty()};
    let start=Vec2::new(((e[0].x+e[1].x)*0.5) as f32,((e[0].y+e[1].y)*0.5) as f32);
    let mut end=start;let mut best=f32::INFINITY;
    for p in &court.0{let r=ring_points(p.exterior());for i in 0..r.len(){let q=super::streets::closest(start,r[i],r[(i+1)%r.len()]);let d=q.distance(start);if d<best{best=d;end=q;}}}
    if best<0.05||!best.is_finite(){return empty()}
    let gate=MultiPolygon(vec![corridor(start,end,fw/2.)]).intersection(&MultiPolygon(vec![part.clone()]));
    let drive=inset_multi(&court,fire_clearance(spec.height));let internal=drive.difference(&garden).union(&gate);
    let gate_to_drive=MultiPolygon(vec![corridor(start,end+(end-start).normalize_or_zero()*(fire_clearance(spec.height)+fw),fw/2.)]).intersection(&MultiPolygon(vec![part.clone()]));let internal=internal.union(&gate_to_drive);
    let garden=garden.difference(&internal);
    let building=ring.difference(&gate_to_drive);
    (building.0.into_iter().filter(|p|p.unsigned_area()>16.).collect(),internal,garden)
}
fn local_access(part:&Polygon<f64>,spec:&ZoneSpec,axis:Vec2)->(MultiPolygon<f64>,MultiPolygon<f64>){
    let n=Vec2::new(-axis.y,axis.x);let local=map_poly(part,|v|Vec2::new(v.dot(axis),v.dot(n)));let Some((lo,hi))=bounds(&local)else{return(MultiPolygon(vec![]),MultiPolygon(vec![part.clone()]))};
    let size=hi-lo;let fw=fire_width(spec);let module=if generator::housing(spec){84.}else if matches!(spec.morphology,Morphology::Towers|Morphology::Hybrid){(spec.lot*5.).max(80.)}else{(spec.lot*3.4).max(46.)};let mut lanes=vec![];
    if spec.morphology==Morphology::Point||size.min_element()<module{
        lanes.push(rect(lo-Vec2::splat(1.),Vec2::new(hi.x+1.,lo.y+fw)));
    }else{
        let nx=(size.x/module).floor().max(1.) as usize;let ny=(size.y/module).floor().max(1.) as usize;
        for i in 1..=nx{let x=lo.x+size.x*i as f32/(nx+1) as f32;lanes.push(rect(Vec2::new(x-fw/2.,lo.y-1.),Vec2::new(x+fw/2.,hi.y+1.)));}
        for i in 1..=ny{let y=lo.y+size.y*i as f32/(ny+1) as f32;lanes.push(rect(Vec2::new(lo.x-1.,y-fw/2.),Vec2::new(hi.x+1.,y+fw/2.)));}
    }
    let raw=MultiPolygon(vec![local]).intersection(&area_union(lanes));
    let access=MultiPolygon(raw.0.into_iter().max_by(|a,b|a.unsigned_area().total_cmp(&b.unsigned_area())).into_iter().map(|p|map_poly(&p,|v|axis*v.x+n*v.y)).collect());
    let buildable=MultiPolygon(vec![part.clone()]).difference(&access);(access,buildable)
}
// Rotated parcel clipping can produce coincident or almost collinear edges.
// geo 0.29's polygon relation graph can panic there. Use the same Boolean
// overlay as lot subdivision and reject any positive spill beyond rounding.
fn fits_parcel(parcel:&Polygon<f64>,candidate:&Polygon<f64>)->bool{
    candidate.exterior().points().all(|p|parcel.intersects(&p))
        && candidate.difference(parcel).unsigned_area()<1e-6
}

#[test]
fn parcel_check_respects_shared_edges_and_interior_voids(){
    let outline=rect(Vec2::ZERO,Vec2::splat(30.));
    let hole=rect(Vec2::splat(10.),Vec2::splat(20.));
    let parcel=Polygon::new(outline.exterior().clone(),vec![hole.exterior().clone()]);
    assert!(fits_parcel(&parcel,&rect(Vec2::ZERO,Vec2::splat(8.))));
    assert!(!fits_parcel(&parcel,&outline));
}

fn candidates(part:&Polygon<f64>,spec:&ZoneSpec,axis:Vec2,cap:f64,seed:&mut u32)->Vec<Polygon<f64>>{
    let n=Vec2::new(-axis.y,axis.x);let to_world=|v:Vec2|axis*v.x+n*v.y;let local=map_poly(part,|v|Vec2::new(v.dot(axis),v.dot(n)));
    let Some((lo,hi))=bounds(&local)else{return vec![]};let size=hi-lo;let m=spec.setback.max(fire_clearance(spec.height));let step=spec.lot.max(8.);let mut out:Vec<Polygon<f64>>=vec![];
    // A buffered containment test, plus explicit separation from already accepted buildings.
    let mut offer=|center:Vec2,w:f32,h:f32,angle:f32|{
        if w<4.||h<4.{return}
        let (sin,cos)=angle.sin_cos();let rotate=|v:Vec2|Vec2::new(v.x*cos-v.y*sin,v.x*sin+v.y*cos);
        let shape=|pad:f32|{let x=w/2.+pad;let y=h/2.+pad;poly(&[center+rotate(Vec2::new(-x,-y)),center+rotate(Vec2::new(x,-y)),center+rotate(Vec2::new(x,y)),center+rotate(Vec2::new(-x,y))])};
        let buffered=shape(m);if !fits_parcel(&local,&buffered){return}let fp=shape(0.);if out.iter().any(|q|q.intersects(&buffered)){return}out.push(fp);
    };
    match spec.morphology{
        Morphology::Point=>{
            // Return candidates, best selected globally after all components.
            let max_size=step.min((cap.max(0.) as f32).sqrt()).min(size.min_element()-2.*m);
            if max_size>=4.{let mut width=max_size;while width>=4.{let mut list=vec![];let spacing=(width/3.).max(2.);
                grid(&local,Vec2::splat(spacing),0.,|a,b|{let c=(a+b)/2.;let pad=Vec2::splat(width/2.+m);if fits_parcel(&local,&rect(c-pad,c+pad)){list.push(c);}});
                if let Some(center)=list.into_iter().min_by(|a,b|a.distance((lo+hi)/2.).total_cmp(&b.distance((lo+hi)/2.))){offer(center,width,width,0.);break}width*=0.82;
            }}
        },
        Morphology::Corridor=>{
            // Long axis of every row matches the longest original boundary edge.
            let depth=(step*0.55).clamp(6.,14.).min(size.y-2.*m);let gap=(m*2.).max(4.);let length=(step*2.7).max(18.).min(size.x-2.*m);
            if depth>=4.&&length>=4.{let mut y=lo.y+m+depth/2.;while y+depth/2.+m<=hi.y+0.001{let mut x=lo.x+m+length/2.;while x+length/2.+m<=hi.x+0.001{offer(Vec2::new(x,y),length,depth,0.);x+=length+gap;}y+=depth+gap;}}
        },
        Morphology::Random=>{
            // Seeded irregular footprints and rotations, rejection sampled.
            let count=(local.unsigned_area()/(step*step) as f64*30.).ceil().clamp(30.,2400.) as usize;
            for _ in 0..count{let c=lo+size*Vec2::new(random01(seed),random01(seed));let w=step*(0.45+random01(seed)*0.65);let h=step*(0.35+random01(seed)*0.6);let angle=(random01(seed)-0.5)*0.85;offer(c,w,h,angle);}
        },
        Morphology::Cluster=>{
            let cell=(step*2.3).max(20.);let w=(step*0.65).max(5.);let separation=w/2.+m+1.;
            grid(&local,Vec2::splat(cell),0.,|a,b|{let center=(a+b)/2.;for x in [-1.,1.]{for y in [-1.,1.]{offer(center+Vec2::new(x,y)*separation,w,w*0.85,0.);}}});
        },
        Morphology::Townhouse|Morphology::Detached=>return generator::homes(part,spec,axis),
        Morphology::Towers|Morphology::Hybrid=>{
            let mixed=spec.morphology==Morphology::Hybrid;
            let grid_step=Vec2::new(if mixed {step*2.7}else{step*1.6},step*1.6)+Vec2::splat(2.*m);
            let cells=(size/grid_step).round().clamp(Vec2::ONE,Vec2::splat(64.));
            let cell=size/cells;
            for y in 0..cells.y as usize{
                for x in 0..cells.x as usize{
                    let center=lo+cell*(Vec2::new(x as f32,y as f32)+Vec2::splat(0.5));
                    let span=cell-Vec2::splat(2.*m+0.1);
                    let width=span.min_element().min(step);
                    if mixed && (*seed&1)==0{
                        offer(center,span.x.min(step*2.6),span.y.min(step*0.52),0.);
                    }else{offer(center,width,width,0.);}
                    *seed=seed.wrapping_add(1);
                }
            }
        },
        Morphology::Perimeter=>{},
    }
    out.into_iter().map(|p|map_poly(&p,to_world)).collect()
}
fn tree_points(p:&Polygon<f64>,spec:&ZoneSpec)->Vec<(Vec2,f32)>{
    let mut out=vec![];let step=spec.tree_spacing.max(4.);let mut seed=spec.seed.wrapping_add(901);
    if !spec.random_trees{grid(p,Vec2::splat(step),0.5,|a,b|{let q=(a+b)/2.;if p.contains(&geo::Point::new(q.x as f64,q.y as f64)){out.push((q,1.));}});return out}
    let Some((lo,hi))=bounds(p)else{return out};let size=hi-lo;let target=(p.unsigned_area()/(step*step) as f64).ceil().clamp(0.,2000.) as usize;
    let mut cells:std::collections::HashMap<(i32,i32),Vec<Vec2>>=std::collections::HashMap::new();let spacing=step*0.68;
    for _ in 0..target*25+50{if out.len()>=target{break}let q=lo+size*Vec2::new(random01(&mut seed),random01(&mut seed));if !p.contains(&geo::Point::new(q.x as f64,q.y as f64)){continue}
        let cell=((q.x/spacing).floor() as i32,(q.y/spacing).floor() as i32);
        if (-1..=1).any(|x|(-1..=1).any(|y|cells.get(&(cell.0+x,cell.1+y)).is_some_and(|pts|pts.iter().any(|v|v.distance(q)<spacing)))){continue}
        cells.entry(cell).or_default().push(q);out.push((q,0.72+random01(&mut seed)*0.58));
    }out
}
fn add_quad(batch:&mut BoxBatch,mut p:[Vec3;4],normal:Vec3){
    if (p[1]-p[0]).cross(p[2]-p[0]).dot(normal)<0.{p.swap(1,3);}
    let k=batch.positions.len() as u32;batch.positions.extend(p.map(|p|p.to_array()));batch.normals.extend([normal.to_array();4]);batch.indices.extend([k,k+1,k+2,k,k+2,k+3]);
}
fn extrude_building(p:&Polygon<f64>,base:f32,height:f32,walls:&mut BoxBatch,roof:&mut BoxBatch){
    let mut pts=ring_points(p.exterior());let mut holes=vec![];for ring in p.interiors(){holes.push(pts.len());pts.extend(ring_points(ring));}
    let xy=pts.iter().flat_map(|p|[p.x as f64,p.y as f64]).collect::<Vec<_>>();
    if let Ok(ix)=earcutr::earcut(&xy,&holes,2){for t in ix.chunks_exact(3){let q=|i:usize|Vec3::new(pts[i].x,height,pts[i].y);let a=q(t[0]);let mut b=q(t[1]);let mut c=q(t[2]);if (b-a).cross(c-a).y<0.{std::mem::swap(&mut b,&mut c);}let k=roof.positions.len() as u32;roof.positions.extend([a.to_array(),b.to_array(),c.to_array()]);roof.normals.extend([[0.,1.,0.];3]);roof.indices.extend([k,k+1,k+2]);}}
    wall_sides(p,base,height,walls);
}
fn wall_sides(p:&Polygon<f64>,base:f32,height:f32,walls:&mut BoxBatch){
    for (i,ring) in std::iter::once(p.exterior()).chain(p.interiors().iter()).enumerate(){let v=ring_points(ring);if v.len()<3{continue}
        let area:f32=(0..v.len()).map(|j|v[j].perp_dot(v[(j+1)%v.len()])).sum();let sign=if (area>0.)==(i==0){1.}else{-1.};
        for j in 0..v.len(){let a=v[j];let b=v[(j+1)%v.len()];let d=b-a;if d.length()<0.05{continue}let n=Vec3::new(d.y,0.,-d.x).normalize_or_zero()*sign;
            let at=|q:Vec2,y:f32|Vec3::new(q.x,y,q.y);add_quad(walls,[at(a,base),at(b,base),at(b,height),at(a,height)],n);

        }
    }
}
fn spawn_detail(batch:BoxBatch,c:&mut Commands,m:&mut Assets<Mesh>,mat:Handle<StandardMaterial>,center:Vec3,range:f32,high:bool){
    if batch.indices.is_empty(){return}
    let count=batch.positions.len();
    let mesh=Mesh::new(PrimitiveTopology::TriangleList,RenderAssetUsages::default()).with_inserted_attribute(Mesh::ATTRIBUTE_POSITION,batch.positions).with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL,batch.normals).with_inserted_indices(Indices::U32(batch.indices));
    let mut entity=c.spawn((PlanMesh,if high{DetailLod::near(center,range)}else{DetailLod::medium(center,range)},Mesh3d(m.add(mesh)),MeshMaterial3d(mat)));if range>650.{entity.insert(TransportPart);}else{entity.insert((BuildingVisual,projection::BuildingAnchors(vec![(count,center.xz())])));}
}
#[derive(Default)]
struct BuildingRenderCache{
    solids:tiles::Input,
    scale:Scale,
    style:Style,accent:[u8;3],
    profiles:usize,
    architectural_bays:usize,
    finishes:std::collections::HashMap<(u8,bool),Handle<StandardMaterial>>,
    openings:usize,
    foundations:BoxBatch,
    massing:BoxBatch,
    facades:std::collections::HashMap<(i32,i32,u8,u8,[u8;3]),FacadeBatch>,
    base:std::collections::HashMap<(i32,i32,[u8;3],u8,usize,bool),BoxBatch>,
    materials:std::collections::HashMap<([u8;3],u8),Handle<StandardMaterial>>
}
impl BuildingRenderCache{
    fn key(rgb:[f32;3],rough:f32)->([u8;3],u8){(rgb.map(|v|(v.clamp(0.,1.)*255.).round() as u8),(rough.clamp(0.,1.)*255.).round() as u8)}
    fn mat(&mut self,a:&mut Assets<StandardMaterial>,rgb:[f32;3],rough:f32)->Handle<StandardMaterial>{let key=Self::key(rgb,rough);self.materials.entry(key).or_insert_with(||material(a,rgb,rough)).clone()}
    fn add(&mut self,center:Vec2,rgb:[f32;3],rough:f32,role:usize,custom:bool,batch:BoxBatch){let (color,r)=Self::key(rgb,rough);let x=(center.x/120.).floor() as i32;let y=(center.y/120.).floor() as i32;self.base.entry((x,y,color,r,role,custom)).or_default().append(batch,center);}
    fn flush(&mut self,c:&mut Commands,m:&mut Assets<Mesh>,a:&mut Assets<StandardMaterial>,library:&VisualLibrary,settings:&VisualSettings,quality:u8){let mut mats=std::collections::HashMap::new();for ((_,_,rgb,r,role,custom),batch) in std::mem::take(&mut self.base){let color=rgb.map(|v|v as f32/255.);let mat=mats.entry((rgb,r,role,custom)).or_insert_with(||{if role<8{let mut mat=library.material(settings,role,quality,color,r as f32/255.);if custom&&mat.base_color_texture.is_some(){mat.base_color=Color::srgb(color[0],color[1],color[2]);}a.add(mat)}else{material(a,color,r as f32/255.)}}).clone();batch.spawn(c,m,mat);}}
}
#[derive(Component)]
pub struct FacadeSurface;

#[derive(Default)]
struct FacadeBatch {
    mesh: BoxBatch,
    uv: Vec<[f32;2]>,
}

impl FacadeBatch {
    fn add(&mut self, points: [Vec3;4], normal: Vec3, repeats: f32, top_fraction:f32,anchor:Vec2) {
        self.mesh.anchors.0.push((4,anchor));
        let [a,b,c,_] = points;
        let mut uv = [[0.,1.],[repeats,1.],[repeats,1.-top_fraction],[0.,1.-top_fraction]];
        if (b-a).cross(c-a).dot(normal)<0. { uv.swap(1,3); }
        add_quad(&mut self.mesh,points,normal);
        self.uv.extend(uv);
    }
}

fn flush_facades(cache:&mut BuildingRenderCache,c:&mut Commands,m:&mut Assets<Mesh>,a:&mut Assets<StandardMaterial>,
                 images:&mut Assets<Image>,textures:&mut crate::facade::FacadeTextures) {
    let mut materials = std::collections::HashMap::new();
    for ((_,_,id,glazing,tint),batch) in std::mem::take(&mut cache.facades) {
        let handle = materials.entry((id,glazing,tint))
            .or_insert_with(|| a.add(textures.material(images,id,glazing,tint))).clone();
        let mut mesh=Mesh::new(PrimitiveTopology::TriangleList,RenderAssetUsages::default())
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION,batch.mesh.positions)
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL,batch.mesh.normals)
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0,batch.uv)
            .with_inserted_indices(Indices::U32(batch.mesh.indices));
        let _=mesh.generate_tangents();
        c.spawn((PlanMesh,BuildingVisual,batch.mesh.anchors,FacadeSurface,Mesh3d(m.add(mesh)),MeshMaterial3d(handle)));
    }
}

fn render_building(b:&BuildingRecord,spec:&BuildingSpec,c:&mut Commands,m:&mut Assets<Mesh>,a:&mut Assets<StandardMaterial>,quality:u8,season:u8,cache:&mut BuildingRenderCache)->Vec<f64>{

    let Some((lo,hi))=bounds(&b.footprint) else {return vec![]};
    let mid=(lo+hi)*0.5;
    let simple=(spec.operations.is_empty() && spec.composition.form==massing::Form::Block) || b.count==1;
    if cache.scale==Scale::Plan {
        return if simple {vec![b.footprint.unsigned_area();b.count]}
            else {massing::areas(&massing::generate(b,spec),Area::unsigned_area)};
    }
    if simple {
        if (quality==0 || cache.scale==Scale::District) && cache.style==Style::Architectural && !spec.roof.is_pitched() && spec.roof.material==lowrise::RoofMaterial::Default {
            let color=spec.palette();
            let roof=if quality==0 {color} else if spec.green_roof {[0.29,0.44,0.21]} else if season==3 {[0.81,0.84,0.86]} else {[0.34,0.35,0.37]};
            tiles::collect(&mut cache.solids,b,mid,color,cache.scale==Scale::District && quality==2,roof);
        } else {
            render_tier(b,spec,c,m,a,quality,season,cache,mid,0,b.count);
        }
        return vec![b.footprint.unsigned_area();b.count]
    }
    let stack=massing::generate(b,spec);
    if quality==2 && spec.architecture.detail==2 && cache.style.solid(spec.proposal.unwrap_or(!b.imported),b.kind,cache.accent).is_none() && stack.len()>1{
        let mut railing=BoxBatch::default();
        for pair in stack.windows(2){massing::rails(&pair[0],&pair[1],pair[1].first as f32*b.floor,&mut railing);}
        let mat=cache.mat(a,[0.28,0.33,0.36],0.65);
        spawn_detail(railing,c,m,mat,Vec3::new(mid.x,b.height*0.5,mid.y),350.,true);
    }
    for tier in &stack{
        for part in &tier.parts{
            let last=tier.end==b.count;
            let height=if last{b.height}else{tier.end as f32*b.floor};
            let segment=BuildingRecord{footprint:part.clone(),height,..b.clone()};
            render_tier(&segment,spec,c,m,a,quality,season,cache,mid,tier.first,tier.end);
        }
    }
    massing::areas(&stack,Area::unsigned_area)
}
fn render_tier(b:&BuildingRecord,spec:&BuildingSpec,c:&mut Commands,m:&mut Assets<Mesh>,a:&mut Assets<StandardMaterial>,quality:u8,season:u8,cache:&mut BuildingRenderCache,mid:Vec2,first:usize,end_floor:usize) {
    let quality=if spec.architecture.detail==0 {0} else {quality};
    let (mut wall,mut roof) = (BoxBatch::default(),BoxBatch::default());
    extrude_building(&b.footprint,first as f32*b.floor,b.height,&mut wall,&mut roof);
    let pitched=spec.roof.is_pitched()&&first==0&&end_floor==b.count;
    let mut roof_infill=BoxBatch::default();
    if pitched {
        let(mut extra,mut slopes)=(BoxBatch::default(),BoxBatch::default());
        if lowrise::build_roof(&b.footprint,b.height,&spec.roof,&mut extra,&mut slopes).is_ok(){
            roof=slopes;roof_infill=extra;
        }
    }
    if first==0{
    // Keep the facade rigid and extend a separate plinth down to the local ground.
    let mut plinth=BoxBatch::default();
    for ring in std::iter::once(b.footprint.exterior()).chain(b.footprint.interiors()){
        for edge in ring.0.windows(2){
            let a=Vec2::new(edge[0].x as f32,edge[0].y as f32);
            let d=Vec2::new(edge[1].x as f32,edge[1].y as f32)-a;
            if d.length_squared()<0.0001{continue}
            let steps=(d.length()/3.).ceil().min(1024.) as usize;
            let n=Vec3::new(d.y,0.,-d.x).normalize();
            let at=|i:usize,y:f32|{let p=a+d*(i as f32/steps as f32);Vec3::new(p.x,y,p.y)};
            for i in 0..steps{
                add_quad(&mut plinth,[at(i,-0.05),at(i+1,-0.05),at(i+1,0.),at(i,0.)],n);
            }
        }
    }
    cache.foundations.append(plinth,mid);
    }
    let center=Vec3::new(mid.x,b.height*0.5,mid.y);
    let proposal=spec.proposal.unwrap_or(!b.imported);
    let usage=|k|spec.floors.get(k).copied().unwrap_or(b.kind);
    if let Some(rgb)=cache.style.solid(proposal,usage(end_floor-1),cache.accent){
        let color=rgb.map(|v|v as f32/255.);
        cache.add(mid,color,1.,8,false,roof);
        cache.add(mid,color,1.,8,false,roof_infill);
        if proposal && cache.style==Style::Diagram{
            for k in first..end_floor{
                let mut strip=BoxBatch::default();
                let top=if k+1==end_floor{b.height}else{(k+1) as f32*b.floor};
                wall_sides(&b.footprint,k as f32*b.floor,top,&mut strip);
                let ink=presentation::USES[usage(k).min(5) as usize].1;
                cache.add(mid,ink.map(|v|v as f32/255.),1.,8,false,strip);
            }
        }else{cache.add(mid,color,1.,8,false,wall);}
        if proposal && cache.style==Style::Competition && quality>0{
            let mut bands=BoxBatch::default();
            for ring in std::iter::once(b.footprint.exterior()).chain(b.footprint.interiors()){
                for edge in ring.0.windows(2){
                    let pos=|i:usize|Vec3::new(edge[i].x as f32,0.,edge[i].y as f32);
                    let dir=(pos(1)-pos(0)).normalize_or_zero().cross(Vec3::Y);
                    for k in first.max(1)..end_floor{
                        let y=k as f32*b.floor;
                        for n in [dir,-dir]{
                            let p=|i,h|pos(i)+n*0.018+Vec3::Y*h;
                            add_quad(&mut bands,[p(0,y),p(1,y),p(1,y+0.085),p(0,y+0.085)],n);
                        }
                    }
                }
            }
            if !bands.indices.is_empty(){cache.add(mid,color.map(|v|v*0.73),1.,8,false,bands);}
        }
        return
    }
    let color=spec.palette();
    let roof_color=if pitched||spec.roof.material!=lowrise::RoofMaterial::Default {spec.roof.color(season)} else if quality==0 {color} else if spec.green_roof {[0.29,0.44,0.21]} else if season==3 {[0.81,0.84,0.86]} else {[0.34,0.35,0.37]};
    if quality<2 {cache.add(mid,color,0.88,8,false,wall);}else{cache.massing.append(wall,mid);}
    if pitched{cache.add(mid,color,0.88,8,false,roof_infill);}
    let explicit_roof=pitched||spec.roof.material!=lowrise::RoofMaterial::Default;
    cache.add(mid,roof_color,if explicit_roof{spec.roof.roughness(season)}else{0.91},if explicit_roof||quality<2||season==3{8}else if spec.green_roof{2}else{7},false,roof);
    if quality==0 {return;}
    let mut lines=BoxBatch::default();
    if quality==2 && spec.architecture.detail==2 && end_floor==b.count && !pitched {envelope::roof_details(b,spec,center,cache,c,m,a);}
    let mut balconies=BoxBatch::default();
    let mut parts=architecture::Parts::default();
    let glazing=((spec.glazing.clamp(0.2,0.85)-0.2)*10.).round() as u8;
    let tint=if spec.custom_color{color.map(|c|(c.clamp(0.,1.)*255.).round() as u8)}else{[255;3]};
    let tiles=((mid.x/120.).floor() as i32,(mid.y/120.).floor() as i32);
    for (index,ring) in std::iter::once(b.footprint.exterior()).chain(b.footprint.interiors()).enumerate() {
        let points=ring_points(ring);
        let front=(0..points.len()).max_by(|&i,&j|{
            let span=|n:usize|points[n].distance_squared(points[(n+1)%points.len()]);
            span(i).total_cmp(&span(j))
        });
        let area:f32=(0..points.len()).map(|i|points[i].perp_dot(points[(i+1)%points.len()])).sum();
        let sign=if (area>0.)==(index==0){1.}else{-1.};
        for i in 0..points.len() {
            let start=points[i]; let d=points[(i+1)%points.len()]-start; let len=d.length();
            if len<0.001 {continue;}
            let tangent=Vec3::new(d.x,0.,d.y)/len;
            let normal=Vec3::new(d.y,0.,-d.x).normalize_or_zero()*sign;
            let at=|x,y,z| Vec3::new(start.x,0.,start.y)+tangent*x+Vec3::Y*y+normal*z;
            for k in first..end_floor {
                let bottom=k as f32*b.floor;
                let top=if k+1==b.count{b.height}else{(bottom+b.floor).min(b.height)};
                if top<=bottom {break;}
                if quality==1 {
                    if k>0 {let end=(bottom+0.07).min(top);add_quad(&mut lines,[at(0.,bottom,0.012),at(len,bottom,0.012),at(len,end,0.012),at(0.,end,0.012)],normal);}
                    continue;
                }
                let usage=spec.floors.get(k).copied().unwrap_or(b.kind);
                let id=spec.facade_floors.get(&k).copied().or(spec.system).unwrap_or_else(||crate::facade::automatic(spec.style,usage));
                let tint=spec.finishes.get(&id).copied().unwrap_or(if spec.custom_color{tint}else{crate::facade::swatch(id)});
                if id>=15 {
                    elevations::draw(cache,tiles,mid,id,tint,start,tangent,normal,len,bottom,top,k,b.count,spec);
                    continue;
                }
                let bay=[2.8,2.5,3.6,2.4,4.5][id as usize/3];
                let repeats=spec.architecture.bays(len,bay);
                let face=architecture::Wall{origin:at(0.,0.,0.),along:tangent,out:normal};
                let cfg=&spec.architecture;
                let custom=cfg.pitch>0. || cfg.projection!=0 || cfg.frontage!=0;
                let detailed=cfg.detail==2 && (!custom || cache.architectural_bays+repeats as usize<=6000);
                if detailed && custom {cache.architectural_bays+=repeats as usize;}
                if detailed && k==0 && index==0 && cfg.frontage>0 {
                    face.shop(&mut parts,len,top,Some(i)==front,spec.architecture.frontage==2);
                }
                if detailed && !(k==0 && spec.architecture.frontage>0) && spec.architecture.pitch>0. && top-bottom>1.8 && len>=1.8 && repeats<=120. {
                    let (_,sill,half)=crate::facade::opening(id,glazing);
                    let width=len/repeats;
                    for j in 0..repeats as usize {
                        face.sill(&mut parts.trim,(j as f32+0.5)*width,width*(half as f32+1.)/64.,top-(top-bottom)*sill as f32/64.);
                    }
                }
                let batch=cache.facades.entry((tiles.0,tiles.1,id,glazing,tint)).or_default();
                let depth=spec.recess.clamp(0.,0.6);
                if detailed && depth>0.005 && len>=1.4 && top-bottom>=1.8 && repeats<=256. && cache.openings+repeats as usize<=24000 {
                    batch.recessed(at,normal,tangent,len,bottom,top,repeats as usize,id,glazing,depth,mid);
                    cache.openings+=repeats as usize;
                }else{
                    batch.add([at(0.,bottom,0.),at(len,bottom,0.),at(len,top,0.),at(0.,top,0.)],normal,repeats,((top-bottom)/b.floor).clamp(0.,1.),mid);
                }
                if detailed && spec.architecture.projection>0 && spec.balconies && usage==0 && k>0 && len>=2. && top-bottom>1.8 {
                    let step=len/repeats;
                    for j in (0..repeats.min(120.) as usize).step_by(2) {
                        face.extension(&mut parts,&spec.architecture,(j as f32+0.5)*step,step*0.39,bottom,top-bottom);
                    }
                } else if detailed && spec.architecture.projection==0&&spec.balconies&&usage==0&&id%3==0&&id/3<3&&k>0&&len>=2.0 {
                    let spacing=len/repeats;
                    for j in (0..repeats.min(120.) as usize).step_by(2) {
                        let x=(j as f32+0.5)*spacing; let half=spacing*0.31; let y=bottom+0.22;
                        add_quad(&mut balconies,[at(x-half,y,0.),at(x+half,y,0.),at(x+half,y,0.82),at(x-half,y,0.82)],Vec3::Y);
                        add_quad(&mut balconies,[at(x-half,y,0.82),at(x+half,y,0.82),at(x+half,y+0.62,0.82),at(x-half,y+0.62,0.82)],normal);
                    }
                }
            }
        }
    }
    if quality==1 {cache.add(mid,color.map(|channel|channel*0.72),0.9,8,false,lines);}
    for (mesh,glass) in [(parts.trim,false),(parts.glass,true)] {
        if !mesh.indices.is_empty(){
            let mat=cache.finishes.entry((spec.architecture.finish,glass))
                .or_insert_with(||a.add(spec.architecture.material(glass))).clone();
            spawn_detail(mesh,c,m,mat,center,220.,true);
        }
    }
    if !balconies.indices.is_empty() {
        let balcony=cache.mat(a,[0.58,0.60,0.60],0.65);
        spawn_detail(balconies,c,m,balcony,center,175.,true);
    }
}
fn fire_min_width(height:f32)->f32{if height>46.{6.}else if height>13.{4.2}else{3.5}}
fn fire_clearance(height:f32)->f32{if height>28.{8.}else{5.}}
fn fire_width(spec:&ZoneSpec)->f32{spec.fire_width.max(fire_min_width(spec.height)).clamp(3.5,8.)}
// Join each internal access component to the nearest plausible motor-road axis.
// The candidate is rejected if it crosses an existing building or unrelated reserved parcel.
fn fire_link(access:&MultiPolygon<f64>,streets:&StreetEditor,blocked:&[Polygon<f64>],width:f32)->Option<(Polygon<f64>,Vec2,Vec2)>{
    let mut best=None;let mut distance=80_f32;
    for patch in &access.0{let ring=ring_points(patch.exterior());
        for street in &streets.streets{if street.layer!=0||street.profile.band_count(BandKind::Travel)==0||{let [a,b]=street.profile.carriageway_bounds(); b-a<3.5}{continue}
            for w in street.points.windows(2){let dir=(w[1]-w[0]).normalize_or_zero();if dir.length_squared()<0.5{continue}
                for j in 0..ring.len(){let a=ring[j];let b=ring[(j+1)%ring.len()];for p in [a,(a+b)*0.5,super::streets::closest(w[0],a,b),super::streets::closest(w[1],a,b)]{
                    let q=super::streets::closest(p,w[0],w[1]);let d=p.distance(q);if d>=distance{continue}
                    let link=if d<0.1{circle(p,width/2.)}else{corridor(p,q,width/2.)};
                    if blocked.iter().any(|o|o.intersects(&link)){continue}
                    distance=d;best=Some((link,p,q));
                }}
            }
        }
    }best
}
fn turning_pad(part:&Polygon<f64>,access:&MultiPolygon<f64>)->Option<Polygon<f64>>{
    if access.0.is_empty(){return None}
    let mut best=None;let mut score=0_f64;
    let Some((lo,hi))=bounds(part)else{return None};if (hi-lo).min_element()<15.{return None}
    // Reserve an unobstructed 15 x 15 m area attached to an existing access surface.
    // This is a geometric candidate, not a swept-path validation.
    for area in &access.0{let ring=ring_points(area.exterior());for i in 0..ring.len(){let a=ring[i];let b=ring[(i+1)%ring.len()];
        for q in [a,(a+b)*0.5]{for dx in [-7.5,0.,7.5]{for dy in [-7.5,0.,7.5]{let c=q+Vec2::new(dx,dy);let pad=rect(c-Vec2::splat(7.5),c+Vec2::splat(7.5));if !fits_parcel(part,&pad){continue}let overlap=access.intersection(&MultiPolygon(vec![pad.clone()])).unsigned_area();if overlap>=20.&&overlap>score{score=overlap;best=Some(pad);}}}}
    }}best
}
fn subtract(mut region:MultiPolygon<f64>,obstacles:&[Polygon<f64>])->MultiPolygon<f64>{let Some(bounds)=region.bounding_rect()else{return region};for o in obstacles{if let Some(b)=o.bounding_rect(){if b.min().x>bounds.max().x||b.max().x<bounds.min().x||b.min().y>bounds.max().y||b.max().y<bounds.min().y{continue}}if region.intersects(o){region=region.difference(&MultiPolygon(vec![o.clone()]));if region.0.is_empty(){break}}}region}
fn bounds(p:&Polygon<f64>)->Option<(Vec2,Vec2)>{let r=p.bounding_rect()?;Some((Vec2::new(r.min().x as f32,r.min().y as f32),Vec2::new(r.max().x as f32,r.max().y as f32)))}
fn road_obstacles(streets:&StreetEditor)->Vec<Polygon<f64>>{
    super::streets::road_exclusion_shapes(&streets.streets,&streets.approaches,&streets.junction_edits).iter().map(|v|if valid(v){poly(v)}else{geo::MultiPoint::new(v.iter().map(|p|geo::Point::new(p.x as f64,p.y as f64)).collect()).convex_hull()}).filter(|p|p.unsigned_area()>0.01).collect()
}
fn grid(p:&Polygon<f64>,step:Vec2,margin:f32,mut f:impl FnMut(Vec2,Vec2)){
    let Some((lo,hi))=bounds(p)else{return};let mut x=lo.x+margin;let mut count=0;while x+step.x<=hi.x-margin&&count<10000{let mut y=lo.y+margin;while y+step.y<=hi.y-margin&&count<10000{f(Vec2::new(x,y),Vec2::new(x+step.x,y+step.y));y+=step.y;count+=1;}x+=step.x;}
}
pub fn sync_transport(plan:Res<Planning>,mut streets:ResMut<StreetEditor>){
    let mut approaches=vec![];
    for s in &plan.structures{if s.kind==PlanTool::Tunnel{continue}let dir=(s.b-s.a).normalize_or_zero();if dir.length_squared()<0.5{continue}
        let joins=s.joins(&plan.structures);
        if joins[0]==0.{approaches.push((s.a,dir,s.profile.clone()));}
        if joins[1]==0.{approaches.push((s.b,-dir,s.profile.clone()));}}
    if approaches!=streets.approaches{streets.approaches=approaches;streets.dirty=true;}
}
fn access_strip(a:Vec2,b:Vec2,half:f32)->Polygon<f64> {
    let n=Vec2::new(a.y-b.y,b.x-a.x).normalize_or_zero()*half;
    poly(&[a-n,b-n,b+n,a+n])
}

type Driveway = (Polygon<f64>,String,Vec<(Vec2,Vec2)>);

fn parking_connections(
    layout:&crate::parking::Layout,streets:&StreetEditor,obstacles:&[Polygon<f64>],
    road_count:usize,entry:Option<Vec2>,boundary:Option<&Polygon<f64>>,
) -> (Option<Driveway>,Vec<Vec<Vec2>>) {
    let Some(spine)=layout.aisles.last() else { return (None,Vec::new()); };
    let world=|x,y| {let p=layout.world(x,y);Vec2::new(p.x as f32,p.y as f32)};
    let bays:Vec<_>=layout.stalls.iter().map(|bay|{
        let (a,b)=(bay.rect.min(),bay.rect.max());
        poly(&[world(a.x,a.y),world(b.x,a.y),world(b.x,b.y),world(a.x,b.y)])
    }).collect();
    let clear=|strip:&Polygon<f64>,road:bool|{
        boundary.is_none_or(|region|region.contains(strip))
            && bays.iter().chain(obstacles.iter().skip(if road{road_count}else{0}))
                .all(|obstacle|!strip.intersects(obstacle)||strip.intersection(obstacle).unsigned_area()<0.01)
    };
    let start=world(spine.center().x,spine.min().y+1.);
    let end=world(spine.center().x,spine.max().y-1.);
    let axis=(end-start).normalize_or_zero();
    let mut best=None;
    let mut best_length=45.0;
    let mut exits=vec![(start,-axis),(end,axis)];
    for row in &layout.aisles[..layout.aisles.len()-1] {
        let y=row.center().y;
        let far=world(row.max().x-1.,y);
        exits.push((far,(far-world(spine.center().x,y)).normalize_or_zero()));
    }
    for (from,out) in exits {
        for road in streets.streets.iter().filter(|s|s.layer==0&&s.profile.road_class!=RoadClass::Expressway&&s.profile.band_count(BandKind::Travel)>0) {
            for pair in road.points.windows(2) {
                let to=closest(from,pair[0],pair[1]);
                let distance=from.distance(to);
                if distance<1.||distance>=best_length||(to-from).normalize_or_zero().dot(out)<0.6 {continue;}
                let strip=access_strip(from,to,2.7);
                if !clear(&strip,true) {continue;}
                let crosses_other_road=streets.streets.iter().filter(|s|s.id!=road.id&&s.layer==0)
                    .any(|s|s.points.windows(2).any(|w| {
                        if closest(from,w[0],w[1]).distance(from)>distance+s.profile.total() {return false;}
                        let obstruction=corridor(w[0],w[1],s.profile.total()*0.5);
                        strip.intersects(&obstruction) && strip.intersection(&obstruction).unsigned_area()>0.05
                    }));
                if crosses_other_road {continue;}
                best_length=distance;
                let mut edges=vec![(from,to),(start,end)];
                for row in &layout.aisles[..layout.aisles.len()-1] {
                    let y=row.center().y;
                    edges.push((world(spine.center().x,y),world(row.max().x,y)));
                }
                best=Some((strip,road.name.clone(),edges));
            }
        }
    }
    let Some(entry)=entry else {return (best,Vec::new());};
    let mut routes=Vec::new();
    for stall in layout.stalls.iter().filter(|stall|stall.accessible) {
        let x=stall.rect.max().x-crate::parking::Layout::access_width()*0.5;
        let mut shortest=None;
        for row in &layout.aisles[..layout.aisles.len()-1] {
            let at=[stall.rect.min().y,stall.rect.max().y].into_iter()
                .find(|side|(row.min().y-side).abs()<0.001||(row.max().y-side).abs()<0.001);
            let Some(at)=at.filter(|_|x>row.min().x+0.75&&x<row.max().x-0.75) else {continue;};
            let y=row.center().y;
            let transfer=world(x,at);
            let mid=world(x,y);
            let join=world(spine.center().x,y);
            let far=world(row.max().x-0.85,y);
            for (bend,exit) in [(join,start),(join,end),(mid,far),(mid,mid)] {
                let len=transfer.distance(mid)+mid.distance(bend)+bend.distance(exit)+exit.distance(entry);
                if exit.distance(entry)>75.||shortest.as_ref().is_some_and(|(best,_)|len>=*best){continue;}
                if exit.distance(entry)>0.1&&!clear(&access_strip(exit,entry,0.75),false){continue;}
                shortest=Some((len,vec![transfer,mid,bend,exit,entry]));
            }
        }
        if let Some((_,route))=shortest {routes.push(route);}
    }
    (best,routes)
}

fn parking_markings(layout: &crate::parking::Layout, paint: &mut BoxBatch, blue: &mut BoxBatch) {
    let point = |x, y, h| {
        let p = layout.world(x, y);
        Vec3::new(p.x as f32, h, p.y as f32)
    };
    let line = |batch: &mut BoxBatch, a: (f64,f64), b: (f64,f64), width: f32, h| {
        let a = point(a.0, a.1, h);
        let b = point(b.0, b.1, h);
        let n = (b-a).cross(Vec3::Y).normalize_or_zero() * (width*0.5);
        add_quad(batch,[a-n,b-n,b+n,a+n],Vec3::Y);
    };
    for aisle in layout.aisles.iter().take(layout.aisles.len().saturating_sub(1)) {
        let y=aisle.center().y;
        let mut x=aisle.min().x+7.0;
        while x+1.6<aisle.max().x-1.0 {
            line(paint,(x,y),(x+1.6,y),0.075,0.09);
            x+=4.5;
        }
    }
    for stall in &layout.stalls {
        let (min,max) = (stall.rect.min(),stall.rect.max());
        // Small insets keep markings inside the checked envelope and avoid doubled shared stripes.
        let (x0,y0,x1,y1) = (min.x+0.07,min.y+0.07,max.x-0.07,max.y-0.07);
        let corners = [(x0,y0),(x1,y0),(x1,y1),(x0,y1)];
        for i in 0..4 {
            line(paint,corners[i],corners[(i+1)%4],0.07,0.091);
        }
        if !stall.accessible { continue; }
        let edge = max.x - crate::parking::Layout::access_width();
        line(paint,(edge,y0),(edge,y1),0.08,0.091);
        let mut y = y0;
        while y+0.58 < y1 {
            line(paint,(edge+0.06,y),(x1,y+0.58),0.07,0.091);
            y += 0.7;
        }
        let (x,y) = ((min.x+edge)*0.5,(min.y+max.y)*0.5);
        let symbol = |dx,dy| (x+dx,y+dy);
        add_quad(blue,[
            point(x-0.82,y-0.82,0.084),point(x+0.82,y-0.82,0.084),
            point(x+0.82,y+0.82,0.084),point(x-0.82,y+0.82,0.084),
        ],Vec3::Y);
        for (cx,cy,r,segments,sweep) in [
            (-0.13,-0.13,0.31,16,5.0),(0.06,0.51,0.085,12,std::f64::consts::TAU)
        ] {
            for i in 0..segments {
                let at = |i| {
                    let t = 0.95 + sweep*f64::from(i)/f64::from(segments);
                    symbol(cx+r*t.cos(),cy+r*t.sin())
                };
                line(paint,at(i),at(i+1),0.075,0.093);
            }
        }
        for (a,b) in [((0.06,0.34),(0.06,-0.03)),((0.06,0.10),(0.37,0.10)),
            ((0.06,-0.03),(0.39,-0.03)),((0.39,-0.03),(0.56,-0.30))]
        {
            line(paint,symbol(a.0,a.1),symbol(b.0,b.1),0.08,0.093);
        }
    }
}

fn spawn_parking_markings(batch: BoxBatch,c: &mut Commands,m: &mut Assets<Mesh>,material: Handle<StandardMaterial>) {
    if batch.indices.is_empty() { return; }
    let mesh = Mesh::new(PrimitiveTopology::TriangleList,RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION,batch.positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL,batch.normals)
        .with_inserted_indices(Indices::U32(batch.indices));
    c.spawn((PlanMesh,Mesh3d(m.add(mesh)),MeshMaterial3d(material)));
}

fn flush_building_visuals(cache:&mut BuildingRenderCache,tiles:&mut tiles::Tiles,c:&mut Commands,m:&mut Assets<Mesh>,a:&mut Assets<StandardMaterial>,images:&mut Assets<Image>,textures:&mut crate::facade::FacadeTextures,library:&VisualLibrary,settings:&VisualSettings,quality:u8){
    tiles.sync(std::mem::take(&mut cache.solids),c);
    tiles.poll(c,m,a);
    let mass=std::mem::take(&mut cache.massing);
    if !mass.indices.is_empty(){
        let mesh=Mesh::new(PrimitiveTopology::TriangleList,RenderAssetUsages::default())
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION,mass.positions)
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL,mass.normals)
            .with_inserted_indices(Indices::U32(mass.indices));
        let mat=material(a,[0.87,0.85,0.80],1.);
        c.spawn((PlanMesh,BuildingVisual,Massing,mass.anchors,Mesh3d(m.add(mesh)),MeshMaterial3d(mat)));
    }
    let base=std::mem::take(&mut cache.foundations);
    if !base.indices.is_empty(){
        let mesh=Mesh::new(PrimitiveTopology::TriangleList,RenderAssetUsages::default())
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION,base.positions)
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL,base.normals)
            .with_inserted_indices(Indices::U32(base.indices));
        let mat=a.add(StandardMaterial{base_color:Color::srgb(0.44,0.44,0.42),cull_mode:None,..default()});
        c.spawn((PlanMesh,BuildingVisual,projection::Plinth,base.anchors,Mesh3d(m.add(mesh)),MeshMaterial3d(mat)));
    }
    flush_facades(cache,c,m,a,images,textures);
    cache.flush(c,m,a,library,settings,quality);
}
pub fn rebuild_planning(import:Option<Res<ImportState>>,mut tiles:Local<tiles::Tiles>,mut blocks:Local<blocks::Blocks>,mut atlas:ResMut<Atlas>,mut c:Commands,mut plan:ResMut<Planning>,streets:Res<StreetEditor>,mut m:ResMut<Assets<Mesh>>,mut a:ResMut<Assets<StandardMaterial>>,old:Query<(Entity,Has<BuildingVisual>),(With<PlanMesh>,Without<tiles::Resident>,Without<amenity::AmenityVisual>)>,env:Res<Environment>,library:Res<VisualLibrary>,mut images:ResMut<Assets<Image>>,mut facade_textures:Local<crate::facade::FacadeTextures>){
    let plan=&mut *plan;if streets.ui_dragging{return}
    let grid=import.as_ref().is_some_and(|s|s.terrain.has_grid());
    if tiles.terrain!=grid {tiles.set_terrain(grid,&mut c);plan.dirty=true;}
    let model_dirty=plan.dirty||plan.last_revision!=streets.revision||plan.last_quality!=streets.quality;
    if !model_dirty{
        if plan.building_audit_dirty{plan.audit_stamp=audit::fingerprint(plan,&streets);plan.building_audit_dirty=false;}
        let visual_dirty=std::mem::take(&mut plan.building_visual_dirty);
        if tiles.scale==Some(atlas.scale)&&(!visual_dirty||atlas.scale==Scale::Plan){tiles.poll(&mut c,&mut m,&mut a);return}
        // Preserve the established memory invariant: Plan 2D releases 3D building volumes.
        // This is a visual change only; native records, network and all metrics stay cached.
        let started=std::time::Instant::now();tiles.scale=Some(atlas.scale);
        for (e,is_building) in &old{if is_building{c.entity(e).despawn_recursive();}}
        if atlas.scale==Scale::Plan{tiles.sync(tiles::Input::new(),&mut c);crate::performance::visual_rebuilt(started);return}
        let mut cache=BuildingRenderCache{scale:atlas.scale,style:env.visual.drawing(),accent:env.visual.accent,..default()};
        let zones:std::collections::BTreeMap<_,_>=plan.zones.iter().map(|z|(z.id,&z.spec)).collect();
        for b in &plan.buildings{let mut appearance=plan.building_overrides.get(&b.key).cloned().unwrap_or_else(||if b.imported||plan.pinned.contains_key(&b.key){BuildingSpec::new(b.count,b.kind)}else{generator::appearance(b.owner.and_then(|id|zones.get(&id).copied()),b.count,b.kind)});appearance.floors.resize(b.count,b.kind);let _=render_building(b,&appearance,&mut c,&mut m,&mut a,streets.quality,streets.season,&mut cache);}
        flush_building_visuals(&mut cache,&mut tiles,&mut c,&mut m,&mut a,&mut images,&mut facade_textures,&library,&env.visual,streets.quality);
        crate::performance::visual_rebuilt(started);return;
    }
    tiles.scale=Some(atlas.scale);plan.building_visual_dirty=false;plan.building_audit_dirty=false;plan.dirty=false;plan.model_revision=new_id();plan.wiki_ui.loaded=false;plan.last_revision=streets.revision;plan.last_quality=streets.quality;let started=std::time::Instant::now();for (e,_) in &old{c.entity(e).despawn_recursive();}

    let boundary=if valid(&plan.boundary){Some(poly(&plan.boundary))}else{None};let boundary_index=boundary.as_ref().map(spatial::BoundaryIndex::new);let clip=|p:&Polygon<f64>|{let region=MultiPolygon(vec![p.clone()]);if let Some(b)=&boundary{region.intersection(&MultiPolygon(vec![b.clone()]))}else{region}};
    let unit_box=tiles.unit(&mut m);
    let mut metrics=PlanMetrics::default();let mut building_cache=BuildingRenderCache{scale:atlas.scale,style:env.visual.drawing(),accent:env.visual.accent,..default()};let mut access_axes=vec![];let prior_edits=generator::authored(plan);plan.buildings.clear();plan.audit_plates.clear();let mut fire_blockers:Vec<Polygon<f64>>=plan.existing_footprints.iter().filter(|v|valid(v)).map(|v|poly(v)).filter(|p|{let key=building_key(p,true);!plan.deleted_buildings.contains(&key)&&!plan.pinned.contains_key(&key)}).collect();
    fire_blockers.extend(plan.parking.iter().filter(|v|valid(v)).map(|v|poly(v)));for s in &plan.structures{if s.kind!=PlanTool::Tunnel&&s.a.distance(s.b)>1.{fire_blockers.push(corridor(s.a,s.b,s.profile.total()/2.));}}
    if plan.road_cache_revision!=streets.revision{plan.road_cache=road_obstacles(&streets);plan.road_cache_revision=streets.revision;}
    let mut obstacles=plan.road_cache.clone();
    let mut existing_count=0;let mut existing_area=0.;
    for p in plan.existing_footprints.iter().filter(|v|valid(v)).map(|v|poly(v)).filter(|p|{let key=building_key(p,true);!plan.deleted_buildings.contains(&key)&&!plan.pinned.contains_key(&key)}){let area=boundary_index.as_ref().map_or_else(||p.unsigned_area(),|index|index.area(&p));if area>0.01{existing_count+=1;existing_area+=area;}obstacles.push(p);}
    for b in plan.pinned.values().filter(|b|b.imported&&!plan.deleted_buildings.contains(&b.key)) {let area=boundary_index.as_ref().map_or_else(||b.footprint.unsigned_area(),|index|index.area(&b.footprint));if area>0.01{existing_count+=1;existing_area+=area;}}
    plan.existing_count=existing_count;plan.existing_area=existing_area;
    plan.mobility_cache=mobility_metrics(&streets,boundary_index.as_ref());
    for s in &plan.structures{
        let l=clipped_length(s.a,s.b,boundary.as_ref()) as f64;
        let p=&s.profile;
        plan.mobility_cache[0]+=l;
        for (i,kind) in [BandKind::Travel,BandKind::Bus,BandKind::Brt,BandKind::Cycle].into_iter().enumerate(){
            plan.mobility_cache[i+1]+=l*p.band_count(kind) as f64;
        }
        if p.rail==1{plan.mobility_cache[5]+=l;}
        if p.rail==2{plan.mobility_cache[6]+=l;}
        plan.mobility_cache[7]+=l*p.edge_width(BandKind::Sidewalk) as f64;
        plan.mobility_cache[10]+=l*p.total() as f64;
    }
    for s in &plan.structures{if s.kind!=PlanTool::Tunnel{obstacles.push(corridor(s.a,s.b,s.profile.total()/2.+1.));}}
    let asphalt=material(&mut a,[0.25,0.27,0.29],0.94);let paint=material(&mut a,[0.93,0.91,0.82],0.8);let green=material(&mut a,if streets.season==3{[0.79,0.82,0.83]}else if streets.season==2{[0.47,0.41,0.26]}else{[0.33,0.48,0.26]},0.97);
    let asphalt_surface=a.add(library.material(&env.visual,0,streets.quality,[0.25,0.27,0.29],0.94));let grass_surface=if streets.season==3{green.clone()}else{a.add(library.material(&env.visual,2,streets.quality,[0.33,0.48,0.26],0.97))};let roof=material(&mut a,[0.34,0.35,0.37],0.9);let steel=material(&mut a,[0.22,0.31,0.35],0.4);
    let lamp=a.add(StandardMaterial{base_color:Color::srgb(0.94,0.91,0.8),emissive:LinearRgba::new(3.,2.4,1.6,1.),..default()});
    let mut kit=landscape::Kit::new(&mut m,&mut a,&env.visual,streets.quality,streets.season);
    let gravel=a.add(library.material(&env.visual,1,streets.quality,[0.84,0.79,0.65],0.95));
    let mut parking_paint = BoxBatch::default();
    let mut parking_blue = BoxBatch::default();
    let pinned_obstacles: Vec<_> = plan.pinned.values().filter(|b|!plan.deleted_buildings.contains(&b.key)).map(|b|b.footprint.clone()).collect();
    for (lot,raw) in plan.parking.iter().enumerate() {
        let p = poly(raw);
        let mut blockers=obstacles.clone();
        blockers.extend(pinned_obstacles.iter().cloned());
        let net = subtract(clip(&p), &blockers);
        let mut counts = [0;2];
        let mut check = ParkingCheck::default();
        let entry = plan.parking_entrances.get(&plan.parking_ids[lot]).copied();
        let mut connections = Vec::new();
        for part in &net.0 {
            transport_flat(&mut c,&mut m,part,0.07,&asphalt_surface);
            metrics.parking_area += part.unsigned_area();
            let access = bounds(part).and_then(|(lo,hi)| {
                let center = (lo+hi)*0.5;
                streets.streets.iter().filter(|street| street.layer==0 && street.profile.band_count(BandKind::Travel)>0)
                    .flat_map(|street| street.points.windows(2))
                    .map(|w| closest(center,w[0],w[1]))
                    .min_by(|a,b| a.distance_squared(center).total_cmp(&b.distance_squared(center)))
                    .map(|q| GCoord { x:q.x as f64,y:q.y as f64 })
            });
            let layout = crate::parking::generate(part, access);
            counts[0] += layout.stalls.len();
            counts[1] += layout.stalls.iter().filter(|stall| stall.accessible).count();
            let (drive,paths) = parking_connections(&layout, &streets, &blockers, plan.road_cache.len(), entry, boundary.as_ref());
            if let Some((strip,street,edges)) = drive {
                transport_flat(&mut c,&mut m,&strip,0.073,&asphalt_surface);
                if let Some((a,b))=edges.first(){check.drive_length+=a.distance(*b);check.exits+=1;}
                access_axes.extend(edges);
                connections.push(strip);
                check.street.get_or_insert(street);
            }
            for path in &paths {
                if let [..,from,to]=path.as_slice() {
                    if from.distance(*to)>0.1 {connections.push(access_strip(*from,*to,0.75));}
                }
            }
            check.routes.extend(paths);
            if streets.quality>0 { parking_markings(&layout,&mut parking_paint,&mut parking_blue); }
        }
        metrics.stalls += counts[0];
        metrics.accessible_stalls += counts[1];
        metrics.parking_lots.push(counts);
        metrics.parking_access.push(check);
        obstacles.extend(connections);
        obstacles.push(p);
    }
    spawn_parking_markings(parking_paint,&mut c,&mut m,paint.clone());
    if !parking_blue.indices.is_empty() {
        let blue = material(&mut a,[0.055,0.24,0.59],0.85);
        spawn_parking_markings(parking_blue,&mut c,&mut m,blue);
    }
    for s in &plan.structures{
        metrics.structure_links+=[s.a,s.b].into_iter().filter(|p|streets.streets.iter().any(|r|r.layer==0&&r.points.windows(2).any(|w|super::streets::closest(*p,w[0],w[1]).distance(*p)<0.35))).count();
        let d=s.b-s.a;let len=d.length();if len<1.{continue}let dir=d.normalize_or_zero();let n=Vec2::new(-dir.y,dir.x);let width=s.profile.total();let ramp=(1.5*s.height/(s.grade/100.).max(0.01)).min(len*0.45);let joins=s.joins(&plan.structures);let h=|t:f32|s.level(t,joins);
        if s.kind==PlanTool::Tunnel{
            metrics.tunnel+=clipped_length(s.a,s.b,boundary.as_ref());
            // Underground physical alignment with a schematic surface overlay. Terrain portals are not excavated.
            let steps=(len/if streets.quality==0{10.}else if streets.quality==1{5.}else{3.}).ceil().clamp(2.,200.) as usize;
            let shell=a.add(StandardMaterial{base_color:Color::srgba(0.12,0.52,0.76,0.38),alpha_mode:AlphaMode::Blend,double_sided:true,cull_mode:None,..default()});
            // The bore follows portal elevations. Only the translucent locator drapes over the hill.
            let clearance=if s.profile.rail>0{6.5}else if s.profile.lanes>0{5.}else{3.};
            for (off,w,lo,hi) in [(0.,width,-0.35,0.),(-width/2.,0.24,0.,clearance),
                (width/2.,0.24,0.,clearance),(0.,width,clearance,clearance+0.3)]{
                if let Some(mesh)=sweep_section(s.a,dir,len,steps,off,w,lo,hi,h){
                    c.spawn((PlanMesh,TransportPart,projection::PortalAxis(s.a,s.b),Mesh3d(m.add(mesh)),MeshMaterial3d(shell.clone())));
                }
            }
            if plan.show_tunnels{
                let rot=Quat::from_rotation_y(dir.x.atan2(dir.y));
                for (i,p) in [s.a,s.b].into_iter().enumerate(){let v=if i==0{dir}else{-dir};let q=p+v*1.5;
                    c.spawn((PlanMesh,TransportPart,Mesh3d(m.add(Cuboid::new(width,0.35,2.))),MeshMaterial3d(roof.clone()),Transform::from_xyz(q.x,clearance,q.y).with_rotation(rot)));
                    for side in [-1.,1.]{let q=q+n*side*(width/2.);c.spawn((PlanMesh,TransportPart,Mesh3d(m.add(Cuboid::new(0.35,clearance,2.))),MeshMaterial3d(roof.clone()),Transform::from_xyz(q.x,clearance/2.,q.y).with_rotation(rot)));}
                }
                spawn_section(&mut c,&mut m,&shell,s.a,dir,len,steps,0.,width,0.20,0.22,|_|0.);
            }
            // Protect entrance/exit corridors from generated buildings, not the entire underground route.
            for (p,q) in [(s.a,s.a+dir*ramp.min(len*0.45)),(s.b,s.b-dir*ramp.min(len*0.4))]{obstacles.push(corridor(p,q,width/2.+1.));}
            continue
        }
        metrics.elevated+=clipped_length(s.a,s.b,boundary.as_ref());let steps=(len/if streets.quality==0{5.}else if streets.quality==1{2.5}else{1.25}).ceil().clamp(16.,400.) as usize;
        let top=|t:f32|h(t)+0.12;
        spans::build(&mut c,&unit_box,&steel,&roof,&lamp,s,joins,streets.quality);
        if s.raised(){
            for start in [0.,len*0.65]{
                let segment=|t:f32|top(t+start);
                let a0=s.a+dir*start;
                spawn_section(&mut c,&mut m,&roof,a0,dir,len*0.35,steps,0.,width,-s.deck,0.,segment);
                spawn_section(&mut c,&mut m,&asphalt,a0,dir,len*0.35,steps,0.,width,0.,0.07,segment);
                for side in [-1.,1.]{
                    let walk=s.profile.sidewalk;
                    if walk>0.{spawn_section(&mut c,&mut m,&roof,a0,dir,len*0.35,steps,side*(width-walk)/2.,walk,0.,0.18,segment);}
                    spawn_section(&mut c,&mut m,&steel,a0,dir,len*0.35,steps,side*(width/2.-0.16),0.18,0.1,1.1,segment);
                }
            }
            obstacles.push(corridor(s.a,s.b,width/2.+1.));continue
        }
        spawn_section(&mut c,&mut m,&roof,s.a,dir,len,steps,0.,width,-s.deck,0.,top);
        let core=s.profile.core()/2.;let p=&s.profile;
        if core>0. {spawn_section(&mut c,&mut m,&asphalt,s.a,dir,len,steps,0.,core*2.,0.,0.07,top);}
        for side in [-1.,1.]{
            let mut edge=core;
            for (band,mat,elev) in [(p.parking,&asphalt,0.07),(p.bike,&paint,0.10),(p.green,&green,0.12),(p.sidewalk,&roof,0.18)]{if band>0.01{spawn_section(&mut c,&mut m,mat,s.a,dir,len,steps,side*(edge+band/2.),band,0.,elev,top);edge+=band;}}
            {let off=side*(width/2.-0.16);
                if streets.quality==0{spawn_section(&mut c,&mut m,&roof,s.a,dir,len,steps,off,0.25,0.12,1.,top);}
                else{
                    spawn_section(&mut c,&mut m,&roof,s.a,dir,len,steps,off,0.25,0.12,0.43,top);
                    spawn_section(&mut c,&mut m,&steel,s.a,dir,len,steps,off,0.09,0.98,1.07,top);
                    let mut t=1.5;let mut posts=BoxBatch::default();while t<len-0.8{let p=s.a+dir*t+n*off;posts.add(Vec3::new(p.x,top(t)+0.71,p.y),Vec3::new(0.10,0.60,0.10));t+=if streets.quality==2{2.5}else{4.};}
                    let center=Vec3::new((s.a.x+s.b.x)*0.5,s.height*0.5,(s.a.y+s.b.y)*0.5);spawn_detail(posts,&mut c,&mut m,steel.clone(),center,650.+len*0.5,false);
                    if streets.quality==2{spawn_section(&mut c,&mut m,&steel,s.a,dir,len,steps,off,0.045,0.68,0.73,top);}
                }
            }
            if p.rail>0{for rail in [-0.7175,0.7175]{let o=side*p.rail_width()/4.+rail;spawn_section(&mut c,&mut m,&roof,s.a,dir,len,steps,o,0.08,0.07,0.15,top);}}
        }
        let mut t=3.;while t+2.<len-3.{for lane in 1..p.lanes{let o=lane as f32*p.lane_width-p.lanes as f32*p.lane_width/2.;if p.rail>0&&o.abs()<p.rail_width()/2.{continue}spawn_section(&mut c,&mut m,&paint,s.a+dir*t,dir,2.,2,o,0.11,0.071,0.084,|x|top(t+x));}t+=7.;}
        let bays=(len/s.span.max(6.)).ceil().clamp(2.,512.) as usize;
        for i in 1..bays {
            if !matches!(s.style,0|2){break}
            let t=len*i as f32/bays as f32;
            let height=h(t)+0.12-s.deck;
            if height<1. {continue}
            let q=s.a+dir*t;
            if conflicts_with_road(q,s.pier_width,&streets){continue}
            let cap=(height*0.25).min(0.65);
            let rot=Quat::from_rotation_y(dir.x.atan2(dir.y));
            let head=if s.kind==PlanTool::Viaduct{width*0.84}else{width*0.68};
            c.spawn((PlanMesh,TransportPart,Mesh3d(unit_box.clone()),MeshMaterial3d(roof.clone()),
                Transform::from_xyz(q.x,height-cap/2.,q.y).with_rotation(rot)
                    .with_scale(Vec3::new(head,cap,s.pier_width+0.5))));
            let paired=s.kind==PlanTool::Viaduct && width>9.;
            for side in if paired {&[-1.,1.][..]}else{&[0.][..]}{
                let p=q+n*(*side*width*0.25);
                if !conflicts_with_road(p,s.pier_width,&streets){
                    box_at(&mut c,&unit_box,&roof,Vec3::new(p.x,(height-cap)/2.,p.y),
                        Vec3::new(s.pier_width,height-cap,s.pier_width));
                }
            }
        }
        obstacles.push(corridor(s.a,s.b,width/2.+1.));
    }
    for stop in &plan.stops{
        let Some((q,dir))=stop_location(stop.p,stop.mode,&streets)else{continue};if boundary.as_ref().is_none_or(|b|b.contains(&geo::Point::new(q.x as f64,q.y as f64))){metrics.stops+=1;}
        let half=match stop.mode{0=>5.,1=>9.,2=>15.,_=>24.};let n=Vec2::new(-dir.y,dir.x);let half_width=match stop.mode{2=>0.75,3=>1.0,_=>1.5};let platform=poly(&[q-dir*half-n*half_width,q+dir*half-n*half_width,q+dir*half+n*half_width,q-dir*half+n*half_width]);transport_flat(&mut c,&mut m,&platform,0.18,&paint);
        if streets.quality>0&&stop.shelter{for x in [-3.5,3.5]{let p=q+dir*x+n*(half_width*0.6);box_at(&mut c,&unit_box,&roof,Vec3::new(p.x,1.45,p.y),Vec3::new(0.12,2.9,0.12));}c.spawn((PlanMesh,Mesh3d(m.add(Cuboid::new((2.*half_width-0.1).max(0.5),0.16,8.))),MeshMaterial3d(roof.clone()),Transform::from_xyz(q.x,2.9,q.y).with_rotation(Quat::from_rotation_y(dir.x.atan2(dir.y)))));}
        if streets.quality==2&&stop.shelter{let center=Vec3::new(q.x,0.,q.y);let bench=q-n*half_width*0.45;let rot=Quat::from_rotation_y(dir.x.atan2(dir.y));c.spawn((PlanMesh,DetailLod::near(center,180.),Mesh3d(m.add(Cuboid::new(0.45,0.12,3.2))),MeshMaterial3d(steel.clone()),Transform::from_xyz(bench.x,0.65,bench.y).with_rotation(rot)));let bin=q+dir*3.;c.spawn((PlanMesh,DetailLod::near(center,160.),Mesh3d(m.add(Cylinder::new(0.24,0.8))),MeshMaterial3d(steel.clone()),Transform::from_xyz(bin.x,0.58,bin.y)));}
        if streets.quality>0 {let pole=q-dir*(half-1.);box_at(&mut c,&unit_box,&paint,Vec3::new(pole.x,1.3,pole.y),Vec3::new(0.12,2.6,0.12));}
        obstacles.push(platform);
    }
    for b in plan.pinned.values(){if !plan.deleted_buildings.contains(&b.key){obstacles.push(b.footprint.clone());fire_blockers.push(b.footprint.clone());let mut appearance=plan.building_overrides.get(&b.key).cloned().unwrap_or_else(||BuildingSpec::new(b.count,b.kind));appearance.floors.resize(b.count,b.kind);plan.audit_plates.push(render_building(b,&appearance,&mut c,&mut m,&mut a,streets.quality,streets.season,&mut building_cache).iter().sum());plan.buildings.push(b.clone());}}
    for (raw,height) in &plan.imported_buildings{if !valid(raw){continue}let fp=poly(raw);let key=building_key(&fp,true);if plan.deleted_buildings.contains(&key)||plan.pinned.contains_key(&key){continue}let count=(*height/3.2).round().max(1.) as usize;let b=BuildingRecord{source:None,key,owner:None,footprint:fp,height:*height,floor:*height/count as f32,count,kind:0,imported:true};let mut spec=plan.building_overrides.get(&key).cloned().unwrap_or_else(||BuildingSpec::new(count,0));spec.floors.resize(count,0);plan.audit_plates.push(render_building(&b,&spec,&mut c,&mut m,&mut a,streets.quality,streets.season,&mut building_cache).iter().sum());plan.buildings.push(b);}
    let sidewalk_edges=crate::streets::sidewalk_frontages(&streets.streets);
    let paving=a.add(library.material(&env.visual,1,streets.quality,[0.58,0.56,0.52],0.88));
    let court_surface=material(&mut a,[0.68,0.43,0.29],0.9);
    plan.walks.clear();
    let mut plantings=Vec::new();
    let mut index=spatial::Index::new(if plan.zones.is_empty(){&[]}else{&obstacles});
    let prior_start=obstacles.len();
    metrics.zones.resize(plan.zones.len(),ZoneMetrics::default());
    for zi in generator::order(&plan.zones){
        let z=&plan.zones[zi];
        if !precision::simple_ring(&z.poly){metrics.zones[zi].invalid=true;continue}
        let first_building=plan.buildings.len();
        let mut yards=Vec::new();
        let p=poly(&z.poly);let spec=&z.spec;let raw=clip(&p);
        let prior=index.nearby(&raw,&obstacles,prior_start);
        let clipped=subtract(raw.clone(),&prior);
        let mut zm=ZoneMetrics{gross:clipped.unsigned_area(),overlap:(raw.unsigned_area()-clipped.unsigned_area()).max(0.),fire_width:fire_width(spec),..default()};
        let nearby=index.nearby(&clipped,&obstacles,0);
        let owned:Vec<_>=plan.pinned.values().filter(|b|!b.imported&&b.owner==Some(z.id)&&!plan.deleted_buildings.contains(&b.key)).collect();
        let base=if owned.is_empty(){None}else{
            let fixed:Vec<_>=nearby.iter().filter(|p|!owned.iter().any(|b|&b.footprint==*p)).cloned().collect();
            Some(subtract(clipped.clone(),&fixed))
        };
        let net=blocks.net(z.id,clipped.clone(),nearby);
        zm.net=base.as_ref().unwrap_or(&net).unsigned_area();
        let color=match spec.use_type{LandUse::Residential=>[0.59,0.67,0.52],LandUse::Mixed=>[0.75,0.66,0.48],LandUse::Commercial=>[0.53,0.65,0.76],LandUse::Industrial=>[0.63,0.58,0.66],LandUse::Park=>[0.41,0.61,0.35],LandUse::Public=>[0.72,0.55,0.48]};
        let zone_mat=material(&mut a,color,0.97);
        for b in owned{
            let area=clipped.intersection(&MultiPolygon(vec![b.footprint.clone()])).unsigned_area();
            if base.as_ref().is_some_and(|land|MultiPolygon(vec![b.footprint.clone()]).difference(land).unsigned_area()>0.01)||b.height>spec.height+0.001{zm.pin_conflicts+=1;}if area>0.01{zm.footprint+=area;let mut app=plan.building_overrides.get(&b.key).cloned().unwrap_or_else(||BuildingSpec::new(b.count,b.kind));
            app.floors.resize(b.count,b.kind);
            let areas=massing::areas(&massing::generate(b,&app),|p|clipped.intersection(&MultiPolygon(vec![p.clone()])).unsigned_area());
            zm.floor+=areas.iter().sum::<f64>();
            for (&usage,plate) in app.floors.iter().zip(areas){metrics.floor_uses[usage as usize]+=plate;}zm.buildings+=1;}}
        let (target,max_foot,target_green,max_floors)=generator::capacity(&zm,spec);
        let mut footprints=vec![];let mut green_areas=vec![];let mut reserved_access=MultiPolygon(vec![]);let mut reserved_foot=0.;let mut seed=spec.seed;
        let axis=Vec2::from_angle(spec.rules.rotation.to_radians()).rotate(longest_axis(&p));
        for part in &net.0{
            if plan.show_zones{if let Some(mesh)=surface(part,0.025){c.spawn((PlanMesh,ZonePart,Mesh3d(m.add(mesh)),MeshMaterial3d(zone_mat.clone())));}}
            if spec.use_type==LandUse::Park{green_areas.push(part.clone());continue}
            if spec.morphology==Morphology::Perimeter{
                let cap=(max_foot-reserved_foot).max(0.).min(target);
                let (mut ring,mut access,mut garden)=blocks.perimeter(z.id,part,spec,cap);
                let connection=if spec.auto_fire{fire_link(&access,&streets,&fire_blockers,fire_width(spec))}else{None};
                if let Some((link,a0,b0))=connection{access_axes.push((a0,b0));let links=MultiPolygon(vec![link]);ring=MultiPolygon(ring).difference(&links).0;garden=garden.difference(&links);access=access.union(&links);zm.fire_connections+=1;}else if !access.0.is_empty(){zm.fire_unconnected+=1;}
                let ring=generator::sections(ring,axis,spec);
                reserved_foot+=ring.iter().map(|p|p.unsigned_area()).sum::<f64>();
                let remaining=MultiPolygon(vec![part.clone()]).difference(&MultiPolygon(ring.clone())).difference(&access).difference(&garden);
                let existing_green:f64=green_areas.iter().map(|p:&Polygon<f64>|p.unsigned_area()).sum();
                let extra=take_green(&remaining,(target_green-existing_green-garden.unsigned_area()).max(0.));
                footprints.extend(ring);
                reserved_access=reserved_access.union(&access);
                for area in access.0{zm.fire_area+=clip(&area).intersection(&MultiPolygon(vec![p.clone()])).unsigned_area();flat(&mut c,&mut m,&area,0.135,&asphalt_surface);}
                if spec.courtyard&&matches!(spec.use_type,LandUse::Residential|LandUse::Mixed) {
                    yards.extend(garden.0.iter().filter_map(|court|courtyard_pad(court,axis)));
                }
                green_areas.extend(garden.0);green_areas.extend(extra.0);continue
            }
            let available=MultiPolygon(vec![part.clone()]);
            let already:f64=green_areas.iter().map(|p|p.unsigned_area()).sum();
            let greens=if spec.rules.landscape_gaps{MultiPolygon(vec![])}else{take_green(&available,(target_green-already).max(0.).min(part.unsigned_area()))};green_areas.extend(greens.0.clone());
            let available=available.difference(&greens);
            for component in &available.0{
                let (mut access,mut buildable)=local_access(component,spec,axis);
                let connection=if spec.auto_fire{fire_link(&access,&streets,&fire_blockers,fire_width(spec))}else{None};
                if let Some((link,a0,b0))=connection{access_axes.push((a0,b0));let links=MultiPolygon(vec![link]);buildable=buildable.difference(&links);green_areas=MultiPolygon(green_areas).difference(&links).0;access=access.union(&links);zm.fire_connections+=1;}else if !access.0.is_empty(){zm.fire_unconnected+=1;}
                if let Some(pad)=turning_pad(component,&access){let pad=MultiPolygon(vec![pad]);buildable=buildable.difference(&pad);access=access.union(&pad);zm.fire_turning+=1;}
                reserved_access=reserved_access.union(&access);
                for area in access.0{zm.fire_area+=clip(&area).intersection(&MultiPolygon(vec![p.clone()])).unsigned_area();flat(&mut c,&mut m,&area,0.135,&asphalt_surface);}
                for block in &buildable.0{
                    for parcel in generator::parcels(block,axis,spec){
                        if spec.rules.divide{zm.parcels.push(ring_points(parcel.exterior()));}
                        footprints.extend(blocks.lots(z.id,&parcel,spec,axis,max_foot.min(target),&mut seed));
                    }
                }
            }
        }
        if !reserved_access.0.is_empty(){footprints=footprints.into_iter().flat_map(|p|MultiPolygon(vec![p]).difference(&reserved_access).0).filter(|p|p.unsigned_area()>=16.).collect();}
        if spec.morphology==Morphology::Point&&zm.buildings>0{footprints.clear();}
        if spec.morphology==Morphology::Point{
            // Exactly one building across all disconnected buildable components.
            footprints.sort_by(|a,b|b.unsigned_area().total_cmp(&a.unsigned_area()));footprints.truncate(1);
        }
        let mut chosen=vec![];let mut used=0.;
        for fp in footprints{let area=fp.unsigned_area();if area>0.01&&used+area<=max_foot+0.01&&used+area<=target+0.01{used+=area;chosen.push((fp,area));}}
        let prior=prior_edits.get(&z.id).map(Vec::as_slice).unwrap_or_default();
        let transfers=generator::matches(prior,&chosen);
        let mut retained=std::collections::BTreeSet::new();
        let initial_floor=zm.floor;let mut remaining_area=used;
        for (ordinal,(fp,area)) in chosen.into_iter().enumerate(){
            let budget=(target-(zm.floor-initial_floor)).max(0.);
            let desired=(budget/remaining_area.max(1.)+1e-7).floor().max(1.).min(max_floors);
            remaining_area=(remaining_area-area).max(0.);
            let floors=(budget/area+1e-7).floor().min(generator::levels(spec,&fp,ordinal,desired,max_floors));if floors<1.{continue}
            let height=floors as f32*spec.floor;let key=building_key(&fp,false);if plan.deleted_buildings.contains(&key)||plan.pinned.contains_key(&key){continue}
            retained.insert(key);
            if let Some(&old)=transfers.get(&key){
                if !plan.building_ids.contains_key(&key)&&!plan.building_overrides.contains_key(&key){
                    if let Some(id)=plan.building_ids.remove(&old){
                        plan.building_ids.insert(key,id);
                        if let Some(edit)=plan.building_overrides.remove(&old){plan.building_overrides.insert(key,edit);}
                        if plan.selected==Some(Pick::Building(old)){plan.selected=Some(Pick::Building(key));}
                        retained.insert(old);
                        zm.migrated+=1;
                    }
                }
            }
            let kind=match spec.use_type{LandUse::Residential=>0,LandUse::Mixed=>3,LandUse::Commercial=>1,LandUse::Industrial=>5,LandUse::Public=>4,_=>0};let count=floors as usize;let b=BuildingRecord{source:None,key,owner:Some(z.id),footprint:fp,height,floor:spec.floor,count,kind,imported:false};let mut appearance=plan.building_overrides.get(&key).cloned().unwrap_or_else(||generator::appearance(Some(spec),count,kind));appearance.floors.resize(count,kind);let plates=render_building(&b,&appearance,&mut c,&mut m,&mut a,streets.quality,streets.season,&mut building_cache);
            plan.audit_plates.push(plates.iter().sum());zm.floor+=plates.iter().sum::<f64>();
            for (&usage,plate) in appearance.floors.iter().zip(plates){metrics.floor_uses[usage as usize]+=plate;}
            fire_blockers.push(b.footprint.clone());plan.buildings.push(b);
            zm.footprint+=area;zm.buildings+=1;
        }
        
        zm.unmatched=prior.iter().filter(|b|!retained.contains(&b.key)).count();
        let frontage=if spec.morphology==Morphology::Perimeter{
            let strips=area_union(plan.buildings[first_building..].iter().flat_map(|b|
                frontage_strips(&b.footprint,&sidewalk_edges,(spec.setback+1.5).clamp(2.,10.)).0));
            let walls=area_union(plan.buildings[first_building..].iter().map(|b|b.footprint.clone()));
            let region=strips.difference(&reserved_access).difference(&walls);
            let local=index.nearby(&region,&obstacles,plan.road_cache.len());
            subtract(region,&local)
        }else{MultiPolygon(vec![])};
        for apron in &frontage.0 {zone_flat(&mut c,&mut m,apron,0.159,&paving);}
        let routes=if spec.rules.paths{
            zm.entrance_demand=plan.buildings.len()-first_building;
            generator::entrances(&plan.buildings[first_building..],&net,&reserved_access,spec.rules.path_width)
        }else{vec![]};
        for &(line,_) in &routes{
            zm.paths.push(line);
            plan.walks.push(line);
        }
        let paths=area_union(routes.into_iter().map(|(_,p)|p)).difference(&reserved_access).difference(&frontage);
        for patch in &paths.0{zone_flat(&mut c,&mut m,patch,0.154,&paving);}
        let courts=area_union(yards).difference(&reserved_access).difference(&frontage).difference(&paths);
        zm.public_area=courts.unsigned_area()+frontage.unsigned_area()+paths.unsigned_area();
        for patch in &courts.0 {
            zone_flat(&mut c,&mut m,patch,0.071,&court_surface);
            if let Some(q)=court_center(patch,axis,spec.court_program){
                if spec.court_program==0 {kit.seat(&mut c,q,axis,false);}
                else {kit.court(&mut c,q,axis,spec.court_program);}
            }
        }
        let landscape=if spec.rules.landscape_gaps && spec.morphology!=Morphology::Perimeter && spec.use_type!=LandUse::Park{
            let built=MultiPolygon(plan.buildings[first_building..].iter().map(|b|b.footprint.clone()).collect());
            net.difference(&built)
        }else{MultiPolygon(green_areas)};
        let greens=landscape.difference(&reserved_access).difference(&frontage).difference(&courts).difference(&paths);
        for patch in &greens.0{
            zm.green+=patch.unsigned_area();
            zone_flat(&mut c,&mut m,patch,0.055,&grass_surface);
            let mut sites=tree_points(patch,spec);
            if !courts.0.is_empty(){sites.retain(|(q,_)|!courts.intersects(&rect(*q-Vec2::splat(1.3),*q+Vec2::splat(1.3))));}
            if spec.use_type==LandUse::Park && env.visual.furniture && patch.unsigned_area()>300.{
                if let Some((lo,hi))=bounds(patch){
                    let center=(lo+hi)*0.5;
                    let axis=longest_axis(patch);
                    let normal=axis.perp();
                    let reach=lo.distance(hi);
                    let path=corridor(center-axis*reach,center+axis*reach,1.35);
                    let spine=geo::MultiLineString(vec![LineString::from([-reach,reach].map(|d|{
                        let p=center+axis*d;(p.x as f64,p.y as f64)
                    }).to_vec())]);
                    for section in patch.clip(&spine,false).0{
                        if let (Some(a),Some(b))=(section.0.first(),section.0.last()){
                            plan.walks.push([a,b].map(|p|Vec2::new(p.x as f32,p.y as f32)));
                        }
                    }
                    for strip in patch.intersection(&path).0{zm.green=(zm.green-strip.unsigned_area()).max(0.);zone_flat(&mut c,&mut m,&strip,0.077,&gravel);}
                    sites.retain(|(p,_)|(*p-center).dot(normal).abs()>1.95);
                    for i in -((reach/32.).ceil() as i32).min(100)..=((reach/32.).ceil() as i32).min(100){
                        let dir=if i%2==0{axis}else{-axis};
                        let q=center+axis*i as f32*16.+dir.perp()*2.;
                        for offset in [-5.7,5.7]{
                            let shrub=q+dir*offset;
                            if patch.contains(&corridor(shrub-dir*1.65,shrub+dir*1.65,0.61)){
                                kit.border(&mut c,shrub,dir);
                            }
                        }
                        let pad=poly(&[q-dir*3.2-dir.perp()*0.7,q+dir*3.2-dir.perp()*0.7,q+dir*3.2+dir.perp()*0.7,q-dir*3.2+dir.perp()*0.7]);
                        if patch.contains(&pad){
                            zone_flat(&mut c,&mut m,&pad,0.075,&gravel);
                            kit.seat(&mut c,q,dir,false);
                            sites.retain(|(p,_)|(*p-q).dot(axis).abs()>3.8 || (*p-q).dot(normal).abs()>1.35);
                        }
                    }
                }
            }
            plantings.extend(sites.into_iter().map(|(q,s)|(q,s,spec.palette)));
        }
        index.append(obstacles.len(),&p);
        obstacles.push(p);metrics.zones[zi]=zm;
    }
    plan.index_tree_clearance();
    for (q,scale,palette) in plantings.into_iter().filter(|(q,_,_)|plan.can_place_tree(*q)){
        kit.set_palette(palette,env.visual.planting);
        let pos=Vec3::new(q.x,0.,q.y);
        let (trunk,crown,bark,tree)=kit.tree(pos);
        spawn_tree(&mut c,&library,&env.visual,streets.quality,false,pos,scale,trunk,crown,bark,tree,Transform::from_translation(pos+Vec3::Y*1.2*scale).with_scale(Vec3::splat(scale)),Transform::from_translation(pos+Vec3::Y*3.2*scale).with_scale(Vec3::new(1.8,2.3,1.8)*scale));
    }
    for b in &plan.buildings{plan.building_ids.entry(b.key).or_insert_with(new_id);}
    plan.building_pick_index.rebuild(&plan.buildings);
    flush_building_visuals(&mut building_cache,&mut tiles,&mut c,&mut m,&mut a,&mut images,&mut facade_textures,&library,&env.visual,streets.quality);
    let links=plan.structures.iter().map(|s|if s.raised(){(s.a,s.a)}else{(s.a,s.b)}).collect::<Vec<_>>();let mut network=build_network(&streets.streets,&links,&access_axes);
    let flags=|p:&Profile|[p.band_count(BandKind::Cycle)>0,
        p.band_count(BandKind::Rail)+p.band_count(BandKind::Tram)>0];
    let profiles:std::collections::HashMap<_,_>=streets.streets.iter().map(|s|(s.id,flags(&s.profile))).collect();
    for (idx,edge) in network.edges.iter_mut().enumerate(){
        if let Some(&j)=network.deck_index.get(&idx){
            let s=&plan.structures[j];
            if s.raised() || s.profile.band_count(BandKind::Travel)==0 {network.closed.insert(idx);}
            network.decks.insert(idx,(s.profile.direction,s.profile.speed_limit_kph));
            network.deck_names.insert(idx,match s.kind{PlanTool::Tunnel=>"Тоннель",PlanTool::Viaduct=>"Виадук",_=>"Мост"});
            network.modes.insert(idx,if s.raised(){[false,false]}else{flags(&s.profile)});
            let len=s.a.distance(s.b);
            let ramp=(1.5*s.height/(s.grade/100.).max(0.01)).min(len*0.45);
            let joined=s.joins(&plan.structures);
            let step=len/64.;
            let delta=import.as_ref().map_or(0.,|data|data.elevation(s.b)-data.elevation(s.a));
            edge.length=(1..=64).map(|k|{
                let h=|i:i32|{
                    let u=i as f32/64.;
                    let offset=s.level(step*i as f32,joined);
                    if s.kind==PlanTool::Tunnel{u*delta+offset}
                    else{offset+import.as_ref().map_or(0.,|data|data.elevation(s.a.lerp(s.b,u)))}
                };
                step.hypot(h(k)-h(k-1))
            }).sum();
        }else if let Some(rule)=edge.street{
            if let Some(f)=profiles.get(&rule.id){network.modes.insert(idx,*f);}
        }
    }
    metrics.network=network.stats;plan.network=network;plan.analysis.invalidate();
    atlas.rebuild(plan,&env.visual);
    crate::performance::rebuilt(started,plan.buildings.len());
    plan.metrics=metrics;plan.audit_stamp=audit::fingerprint(plan,&streets);if let Some(Pick::Building(key))=plan.selected{if !plan.buildings.iter().any(|b|b.key==key){plan.selected=None;}}
}
fn landing(p:Vec2,streets:&StreetEditor,deck:&Profile)->Option<Vec2>{
    streets.streets.iter().filter(|s|s.layer==0 && [BandKind::Travel,BandKind::Sidewalk,BandKind::Cycle,BandKind::Rail,BandKind::Tram].into_iter().any(|b|deck.band_count(b)>0 && s.profile.band_count(b)>0))
        .flat_map(|s|s.points.windows(2)).map(|w|closest(p,w[0],w[1]))
        .filter(|q|q.distance(p)<=12.).min_by(|a,b|a.distance_squared(p).total_cmp(&b.distance_squared(p)))
}
fn conflicts_with_road(p:Vec2,width:f32,streets:&StreetEditor)->bool{
    streets.streets.iter().filter(|s|s.layer==0).any(|s|s.points.windows(2).any(|w|
        super::streets::closest(p,w[0],w[1]).distance(p)<s.profile.total()/2.+width*0.71))
}

fn deck_controls(ui:&mut egui::Ui,s:&mut Structure)->bool{
    let old=(s.kind,s.profile.clone());
    if s.a!=s.b {
        ui.horizontal_wrapped(|ui|{
            crate::design::alignment(ui,&mut s.kind,PlanTool::Bridge,"Мост");
            crate::design::alignment(ui,&mut s.kind,PlanTool::Viaduct,"Виадук");
            crate::design::alignment(ui,&mut s.kind,PlanTool::Tunnel,"Тоннель");
        });
        if s.kind==PlanTool::Tunnel{s.style=0;}
    }
    let p=&mut s.profile;
    ui.separator();
    ui.strong(format!("Полотно · {:.2} м",p.total()));
    ui.horizontal_wrapped(|ui|{
        for (i,label) in ["Дорога","Пешком","Вело","Ж/д"].iter().enumerate(){
            if ui.button(*label).clicked(){
                *p=Profile{lanes:if i==0{2}else{0},sidewalk:if i<2{2.}else{0.},
                    bike:if i==2{2.}else{0.},rail:if i==3{2}else{0},lamps:false,..default()};
            }
        }
    });
    ui.add(egui::Slider::new(&mut p.lanes,0..=8).text("Автополосы"));
    if p.lanes>0 {
        ui.add(egui::Slider::new(&mut p.lane_width,2.0..=4.5).text("Ширина полосы").suffix(" м"));
        ui.checkbox(&mut p.bus,"Полосы автобуса");
        ui.checkbox(&mut p.brt,"BRT");
    } else {p.bus=false;p.brt=false;}
    ui.horizontal_wrapped(|ui|{
        ui.selectable_value(&mut p.rail,0,"Без путей");
        ui.selectable_value(&mut p.rail,1,"Трамвай");
        ui.selectable_value(&mut p.rail,2,"Ж/д");
    });
    ui.add(egui::Slider::new(&mut p.sidewalk,0.0..=6.).text("Тротуар с каждой стороны").suffix(" м"));
    ui.add(egui::Slider::new(&mut p.bike,0.0..=4.).text("Вело с каждой стороны").suffix(" м"));
    ui.horizontal_wrapped(|ui|{
        ui.selectable_value(&mut p.direction,Direction::Both,"Оба");
        ui.selectable_value(&mut p.direction,Direction::Forward,"A → B");
        ui.selectable_value(&mut p.direction,Direction::Reverse,"B → A");
    });
    let mut speed=p.speed_limit_kph.unwrap_or(15);
    if ui.add(egui::Slider::new(&mut speed,1..=160).text("Скорость").suffix(" км/ч")).changed(){
        p.speed_limit_kph=Some(speed);
    }
    if p.lanes==0 && p.rail==0 && p.sidewalk+p.bike<0.5 {
        p.sidewalk=1.5;
        ui.small("Нужен путь движения. Восстановлен тротуар.");
    }
    if s.kind!=PlanTool::Tunnel && p.lanes>0 {
        if p.sidewalk>0. && p.sidewalk<1.5 {
            ui.small("СП 35.13330.2011 п. 5.61 · тротуар уже 1,5 м. Проверьте применимость.");
        }
        if p.sidewalk==0. {ui.small("Проверьте служебные проходы и исключения · СП 35 п. 5.61");}
        ui.small("Проверьте уклоны водоотвода · СП 35 п. 5.76");
    }
    old.0!=s.kind || old.1!=*p
}

fn bridge_controls(ui:&mut egui::Ui,s:&mut Structure)->bool{
    let mut dirty=false;
    dirty|=ui.add(egui::Slider::new(&mut s.height,3.0..=45.).suffix(" м").text("Высота / глубина")).changed();
    dirty|=ui.add(egui::Slider::new(&mut s.grade,2.0..=12.).suffix("%").text("Уклон подхода")).changed();
    if s.kind!=PlanTool::Tunnel{
        dirty|=ui.add(egui::Slider::new(&mut s.span,6.0..=80.).suffix(" м").text("Шаг опор")).changed();
        dirty|=ui.add(egui::Slider::new(&mut s.pier_width,0.5..=5.).suffix(" м").text("Ширина опоры")).changed();
        dirty|=ui.add(egui::Slider::new(&mut s.deck,0.3..=3.).suffix(" м").text("Толщина полотна")).changed();
        s.railing=true;ui.small("С ограждениями");
        let style=s.style;egui::ComboBox::from_id_salt("bridge_style").selected_text(BRIDGE_TYPES[s.style.min(7) as usize]).show_ui(ui,|ui|{for (i,label) in BRIDGE_TYPES.into_iter().enumerate(){ui.selectable_value(&mut s.style,i as u8,label);}});if s.style>=7{
            let mut raised=s.style==8;
            if ui.checkbox(&mut raised,"Развести мост и закрыть движение").changed(){s.style=if raised{8}else{7};}
        }
        dirty|=style!=s.style;
    }
    let len=s.a.distance(s.b);if len>1.{let actual=(1.5*s.height/(1.5*s.height/(s.grade/100.).max(0.01)).min(len*0.45))*100.;ui.label(format!("Длина {len:.1} м · уклон {actual:.1} %"));
        if s.kind==PlanTool::Tunnel && s.profile.lanes>0 && actual>4. {
            ui.small("СП 122.13330.2023 · выше 40 ‰. Проверьте рельеф, водоотвод и исключения.");
        }
        if s.kind!=PlanTool::Tunnel {ui.small(format!("Низ пролёта ≈ {:.1} м над рельефом · проверьте габарит и опоры",s.height-s.deck));}
        if actual>s.grade+0.1{ui.colored_label(ui.visuals().error_fg_color,"Пролёт слишком короток для уклона.");
        let max_height=len*0.45*s.grade/150.;
        ui.small(format!("Нужная длина {:.1} м",150.*s.height/(0.45*s.grade)));
        if max_height>=3. && ui.button(format!("Подобрать высоту / глубину · {max_height:.2} м")).clicked(){
            s.height=max_height;dirty=true;
        }}}
    dirty |= deck_controls(ui,s);
    dirty
}
fn stop_controls(ui:&mut egui::Ui,mode:&mut u8)->bool{let prev=*mode;egui::ComboBox::from_id_salt("stop_mode").selected_text(["Автобус","BRT","Лёгкое метро","Ж/д"][*mode as usize]).show_ui(ui,|ui|{for (i,label) in ["Автобус","BRT","Лёгкое метро","Ж/д"].into_iter().enumerate(){ui.selectable_value(mode,i as u8,label);}});prev!=*mode}
fn spec_ui(ui:&mut egui::Ui,p:&mut ZoneSpec)->bool{
    let mut change=false;let mut kind=p.use_type;egui::ComboBox::from_id_salt("land_use").selected_text(kind.name()).show_ui(ui,|ui|{for k in [LandUse::Residential,LandUse::Mixed,LandUse::Commercial,LandUse::Industrial,LandUse::Park,LandUse::Public]{ui.selectable_value(&mut kind,k,k.name());}});if kind!=p.use_type{let caption=std::mem::take(&mut p.caption);let rules=p.rules.clone();*p=ZoneSpec::preset(kind);p.rules=rules;p.caption=caption;change=true;}
    change|=ui.add(egui::TextEdit::singleline(&mut p.caption).hint_text("Подпись на карте").char_limit(48)).changed();
    change|=crate::design::morphology(ui,p);
    change|=generator::controls(ui,p);
    ui.collapsing("Пожарный проезд",|ui|{
    change|=ui.checkbox(&mut p.auto_fire,"Соединять пожарные проезды с улицами").changed();
    change|=ui.add(egui::Slider::new(&mut p.fire_width,3.5..=8.).suffix(" м").text("Ширина пожарного проезда")).changed();ui.small(format!("СП 4.13130 · минимум {:.1} м, ориентир до фасада {:.0}–{:.0} м",fire_min_width(p.height),fire_clearance(p.height),if p.height>28.{10.}else{8.}));
    });
    ui.collapsing("Озеленение и двор",|ui|{

    ui.horizontal_wrapped(|ui|{
        for (i,label) in ["Общие","Липа","Колонновидное","Сосна","Раскидистое","Смешанное"].iter().enumerate(){
            change|=ui.selectable_value(&mut p.palette,i as u8,*label).changed();
        }
    });
    if matches!(p.use_type,LandUse::Residential|LandUse::Mixed) && p.morphology==Morphology::Perimeter{
        change|=ui.checkbox(&mut p.courtyard,"Двор · мебель при высоком качестве").changed();
        if p.courtyard {ui.horizontal_wrapped(|ui|{
            for (i,label) in ["Скамейки","Общий стол","Пергола","Открыть"].iter().enumerate(){
                change|=ui.selectable_value(&mut p.court_program,i as u8,*label).changed();
            }
        });}
    }
    change|=ui.checkbox(&mut p.random_trees,"Естественная посадка деревьев").changed();
    if p.morphology==Morphology::Random||p.random_trees{change|=ui.add(egui::DragValue::new(&mut p.seed).prefix("Зерно ")).changed();}
change|=ui.add(egui::Slider::new(&mut p.tree_spacing,4.0..=30.).suffix(" м").text("Шаг деревьев")).changed();
    });
    ui.separator();ui.strong("Параметры застройки");
    change|=crate::design::section(ui,p);
    ui.horizontal_wrapped(|ui|{
        change|=ui.add(egui::DragValue::new(&mut p.height).range(3.2..=90.).speed(0.1).prefix("Высота ").suffix(" м")).changed();
        change|=ui.add(egui::DragValue::new(&mut p.setback).range(0.0..=10.).speed(0.1).prefix("Отступ ").suffix(" м")).changed();
    });
    if p.morphology==Morphology::Perimeter{change|=ui.add(egui::Slider::new(&mut p.perimeter_depth,4.0..=24.).suffix(" м").text("Глубина корпуса")).changed();}
    change|=ui.add(egui::Slider::new(&mut p.far,0.0..=8.).text("Целевой КИТ")).changed();change|=ui.add(egui::Slider::new(&mut p.floor,2.8..=4.5).suffix(" м").text("Высота этажа")).changed();change|=ui.add(egui::Slider::new(&mut p.coverage,0.0..=0.9).text("Макс. застройка")).changed();change|=ui.add(egui::Slider::new(&mut p.green,0.0..=1.).text("Доля озеленения")).changed();change|=ui.add(egui::Slider::new(&mut p.lot,8.0..=40.).suffix(" м").text("Модуль участка")).changed();change
}
fn object_list(ui:&mut egui::Ui,plan:&mut Planning,streets:&StreetEditor){
    ui.collapsing("Объекты сцены",|ui|{egui::ScrollArea::vertical().max_height(190.).show(ui,|ui|{
        let mut pick=None;
        if !plan.boundary.is_empty()&&ui.button("Граница проекта").clicked(){pick=Some(Pick::Boundary);}
        for (i,s) in plan.structures.iter().enumerate(){if ui.button(format!("{} {}",match s.kind{PlanTool::Bridge=>"Мост",PlanTool::Viaduct=>"Виадук",_=>"Тоннель"},i+1)).clicked(){pick=Some(Pick::Structure(i));}}
        for b in plan.buildings.iter().take(500){if ui.button(format!("Здание {:06x} · этажей {}",b.key&0xffffff,b.count)).clicked(){pick=Some(Pick::Building(b.key));}}
        for (i,z) in plan.zones.iter().enumerate(){if ui.button(format!("Зона {} · {}",i+1,z.spec.use_type.name())).clicked(){pick=Some(Pick::Zone(i));}}
        for i in 0..plan.parking.len(){if ui.button(format!("Парковка {}",i+1)).clicked(){pick=Some(Pick::Parking(i));}}
        for i in 0..plan.stops.len(){if ui.button(format!("Остановка {}",i+1)).clicked(){pick=Some(Pick::Stop(i));}}
        for (i,s) in streets.streets.iter().enumerate(){if ui.button(format!("{} · {}",i+1,s.name)).clicked(){pick=Some(Pick::Street(i));}}
        if let Some(p)=pick{if ui.input(|i|i.modifiers.shift){if let Some(id)=plan.selected.and_then(|p|plan.object_id(p,streets)){if !plan.multi.contains(&id){plan.multi.push(id);}}if let Some(id)=plan.object_id(p,streets){if !plan.multi.contains(&id){plan.multi.push(id);}}}else{plan.multi.clear();}plan.selected=Some(p);plan.drag=None;}
    });});
}
pub fn inspector_ui(ui:&mut egui::Ui,plan:&mut Planning,streets:&mut StreetEditor,desk:Desk,orbit:&mut Orbit,import:&ImportState){
    match plan.tool{
        PlanTool::Boundary=>{ui.heading("Граница проекта");ui.label("Задайте границу расчёта и генерации. Enter замыкает контур.");if valid(&plan.boundary){ui.label(format!("{:.2} га",poly(&plan.boundary).unsigned_area()/10000.));if ui.button("Удалить границу").clicked(){plan.boundary.clear();plan.boundary_source=None;plan.dirty=true;}}},
        PlanTool::Junction=>{streets.junction_ui(ui,&plan.locked);},
        PlanTool::Stop=>{ui.heading("Остановка ОТ");stop_controls(ui,&mut plan.stop_mode);ui.small("Остановка привязывается к платформе подходящей дороги или пути.");},
        PlanTool::Building=>{plan.new_building_ui(ui);},
        PlanTool::Amenity|PlanTool::Surface=>{plan.amenity_creation_ui(ui);},
        PlanTool::Zone=>{ui.heading("Новая зона");spec_ui(ui,&mut plan.spec);ui.small("Здания, дороги и проезды исключаются из пятна.");},
        PlanTool::Parking=>{ui.heading("Парковка");ui.label("Задайте контур для рядов, проездов и доступных мест.");},
        PlanTool::Bridge|PlanTool::Viaduct|PlanTool::Tunnel=>{
            ui.heading("Участок дороги");let mut s=Structure{id:new_id(),a:Vec2::ZERO,b:Vec2::ZERO,height:plan.height,kind:plan.tool,profile:plan.deck_profile.clone().unwrap_or_else(||Profile{section:None,..streets.default_profile.clone()}),span:plan.bridge_span,pier_width:plan.bridge_pier,deck:plan.bridge_deck,grade:plan.bridge_grade,railing:plan.bridge_railing,style:plan.bridge_style};
            if bridge_controls(ui,&mut s){plan.height=s.height;plan.bridge_span=s.span;plan.bridge_pier=s.pier_width;plan.bridge_deck=s.deck;plan.bridge_grade=s.grade;plan.bridge_railing=s.railing;plan.bridge_style=s.style;plan.tool=s.kind;plan.deck_profile=Some(s.profile);}
        },
        PlanTool::Select|PlanTool::Vertex=>{
            if plan.amenity_inspector(ui,streets,orbit,import){return}
            if !plan.has_selection(){ui.label("Выберите объект непосредственно в сцене или откройте список.");}
            ui.collapsing("Объекты проекта",|ui|{ui.horizontal_wrapped(|ui|{for (d,label) in [(Desk::Architecture,"Здания"),(Desk::Streets,"Улицы"),(Desk::Zones,"Зоны")]{if ui.selectable_label(plan.list_category==d,label).clicked(){plan.list_category=d;}}});plan.browse(ui,plan.list_category,streets);plan.amenity_list(ui,streets);});
            plan.selection_ui(ui,streets);ui.separator();if plan.is_locked(streets){ui.label("Для правки открепите объект");return}match plan.selected{
            Some(Pick::Building(key))=>{if let Some(b)=plan.editable_building(key){
                ui.label(if b.imported{"Существующая архитектура"}else{"Проектная архитектура"});
                if ui.button("Показать выбранное здание").clicked(){if let Some((lo,hi))=bounds(&b.footprint){let p=(lo+hi)*0.5;orbit.target=Vec3::new(p.x,import.elevation(p)+b.height*0.5,p.y);orbit.distance=((hi-lo).max_element().max(b.height)*3.).clamp(30.,1500.);if desk==Desk::Architecture{orbit.top=false;}}}
                if let Some(source)=&b.source{source.show(ui);}else if b.imported{ui.small("Импортированный контур; исходная высота и этажность могут быть оценочными.");}
                if b.imported{ui.small("Назначения этажей и объём — параметры модели; не сведения о назначении здания или фактической этажности. Проверьте атрибуты источника, включая ruins/collapsed.");}
                if !plan.pinned.contains_key(&key)&&b.owner.is_some(){
                    if ui.button("Сделать независимым зданием").clicked(){plan.store_native_building(b.clone());}
                    ui.small("Контур связан с генератором квартала до преобразования.");
                }else{
                    ui.small("Независимый архитектурный объект · контур, этажность, фасад и крыша");
                    let(mut height,mut floors)=(b.height,b.count);
                    let mut changed=ui.add(egui::DragValue::new(&mut height).prefix("Высота ").suffix(" м").range(0.5..=1000.).speed(0.1)).changed();
                    changed|=ui.add(egui::DragValue::new(&mut floors).prefix("Этажей ").range(1..=250)).changed();
                    if changed{if let Err(e)=plan.resize_native_building(key,height,floors){plan.notice=e;}}
                }
                ui.label(format!("Пятно {:.1} м²",b.footprint.unsigned_area()));
                let mut spec=plan.building_overrides.get(&key).cloned().unwrap_or_else(||generator::appearance(plan.zones.iter().find(|z|Some(z.id)==b.owner).map(|z|&z.spec),b.count,b.kind));
                spec.floors.resize(plan.editable_building(key).map_or(b.count,|v|v.count),b.kind);
                let shape=plan.editable_building(key).unwrap_or(b.clone());
                let mut changed=plan.building_form_ui(ui,&shape,&mut spec);
                ui.collapsing("Дополнительно · форма, фасады и этажи",|ui|{
                    if !spec.roof.is_pitched(){changed|=massing::controls(ui,&shape,&mut spec);}
                    changed|=building_ui(ui,&mut spec);
                });
                if changed{plan.building_overrides.insert(key,spec);plan.dirty=true;}
            }},
            Some(Pick::Zone(i))=>{if spec_ui(ui,&mut plan.zones[i].spec){plan.dirty=true;}if let Some(m)=plan.metrics.zones.get(i){ui.separator();generator::report(ui,m,&plan.zones[i].spec);
                ui.label(format!("Брутто {:.0} м² · нетто {:.0} м²",m.gross,m.net));ui.label(format!("КИТ {:.2} / {:.2} · зданий {}",m.floor/m.gross.max(1.),plan.zones[i].spec.far,m.buildings));ui.label(format!("Зелень {:.0} м² · проезды {:.0} м²",m.green,m.fire_area));ui.label(format!("Пожарный проезд {:.1} м · связей {}",m.fire_width,m.fire_connections));if m.buildings>0&&m.fire_area<1.{ui.colored_label(ui.visuals().error_fg_color,"Не удалось создать пожарный проезд.");}if m.fire_unconnected>0{ui.colored_label(ui.visuals().error_fg_color,format!("Участков проезда без связи с дорогой {}",m.fire_unconnected));}ui.label(format!("Возможных разворотных площадок 15 × 15 м — {}",m.fire_turning));ui.small("Предварительная проверка СП 4.13130 и СП 42. Проверьте тупики, интервалы 150 м, охват фасадов, нагрузки и класс. Соответствие не подтверждено.");}},
            Some(Pick::Structure(i))=>{
                if ui.button("Продолжить дорогу от Б").clicked(){
                    let s=plan.structures[i].clone();
                    plan.set_tool(s.kind);plan.draft.push(s.b);plan.deck_profile=Some(s.profile);
                    plan.height=s.height;plan.bridge_span=s.span;plan.bridge_pier=s.pier_width;
                    plan.bridge_grade=s.grade;plan.bridge_deck=s.deck;plan.bridge_style=s.style.min(7);
                    return
                }
                if bridge_controls(ui,&mut plan.structures[i]){plan.dirty=true;}let s=&plan.structures[i];
                let (mut a,mut b)=(s.a,s.b);
                for (label,p) in [("Начало",&mut a),("Конец",&mut b)]{
                    if plan.structures.iter().any(|o|o.id!=s.id && (o.a.distance(*p)<0.35||o.b.distance(*p)<0.35)){
                        ui.small(format!("{label} · связь со следующим пролётом"));
                    }else if let Some(q)=landing(*p,streets,&s.profile){
                        let gap=q.distance(*p);
                        if gap<0.35 {ui.small(format!("{label} · соединено"));}
                        else if ui.button(format!("Привязать {label} к улице · {gap:.1} м")).clicked(){*p=q;}
                    }else{ui.small(format!("{label} · нет подходящей улицы в 12 м"));}
                }
                if a!=s.a || b!=s.b {plan.move_structure(i,a,b,streets);}
                ui.collapsing("Концы",|ui|{let s=&plan.structures[i];let(mut start,mut end)=(s.a,s.b);let mut changed=false;for (label,v) in [("Начало X",&mut start.x),("Начало Y",&mut start.y),("Конец X",&mut end.x),("Конец Y",&mut end.y)]{ui.horizontal(|ui|{ui.label(label);changed|=ui.add(egui::DragValue::new(v).speed(0.5)).changed();});}if changed&&start.distance(end)>=10.{plan.move_structure(i,start,end,streets);}else if changed{plan.notice="Длина сооружения от 10 м.".into();}});},
            Some(Pick::Stop(i))=>{let s=&mut plan.stops[i];if stop_location(s.p,s.mode,streets).is_none(){ui.colored_label(ui.visuals().error_fg_color,"Нет подходящего коридора. Остановка скрыта.");}let mut mode=s.mode;let changed=stop_controls(ui,&mut mode);if changed{if let Some((q,_))=stop_location(s.p,mode,streets){s.mode=mode;s.p=q;plan.dirty=true;}else{plan.notice="Нет подходящего коридора для остановки".into();}}if ui.checkbox(&mut s.shelter,"Навес").changed(){plan.dirty=true;}},
            Some(Pick::Street(i))=>{if let Some(street)=streets.streets.get(i){ui.label(&street.name);if let Some(src)=&street.source{src.show(ui);}let mut p=street.profile.clone();let len:f32=street.points.windows(2).map(|w|w[0].distance(w[1])).sum();ui.label(format!("Полоса отвода {:.2} м · длина {len:.1} м",p.total()));let resized=super::editor::diagram(ui,&mut p);if super::editor::street_profile_ui(ui,&mut p)||resized{if !streets.profile_drag{streets.checkpoint();}streets.profile_drag=ui.input(|i|i.pointer.any_down());streets.streets[i].profile=p;streets.dirty=true;}if !ui.input(|i|i.pointer.any_down()){streets.profile_drag=false;}}},Some(Pick::Boundary)=>{if let Some(src)=&plan.boundary_source{src.show(ui);}ui.label(format!("Площадь проекта {:.2} га",poly(&plan.boundary).unsigned_area()/10000.));},Some(Pick::Parking(i))=>{ui.label(format!("Парковка {:.0} м²",poly(&plan.parking[i]).unsigned_area()));
                if let Some(&[total,accessible])=plan.metrics.parking_lots.get(i){
                    ui.label(format!("Мест {total} · доступных {accessible}"));
                    if total==0 {ui.small("Нет места для ряда с проездом.");}
                    else if accessible==0 {ui.small("Расширенное место и проход не помещаются.");}
                    if let Some(check)=plan.metrics.parking_access.get(i) {
                        if let Some(street)=&check.street {ui.label(format!("Въезд → {street}"));ui.small(format!("Связей {} · общая длина {:.1} м",check.exits,check.drive_length));}
                        else if total>0 {ui.small("Нет свободного въезда с улицы.");}
                        if plan.parking_entrances.contains_key(&plan.parking_ids[i]) {
                            ui.label(format!("С входом связано {} из {accessible} площадок",check.routes.len()));
                            ui.small("Проверка в плане. Маршруты могут совпадать с проездами.");
                        }
                    }
                }
                let id=plan.parking_ids[i];
                if ui.button("Указать пеший вход…").clicked() {plan.pick_parking_entrance=Some(id);}
                if plan.pick_parking_entrance==Some(id) {ui.small("Укажите подход к зданию. Esc отменяет.");}
                if plan.parking_entrances.contains_key(&id)&&ui.button("Убрать пеший вход").clicked(){
                    plan.parking_entrances.remove(&id);plan.dirty=true;
                }},None=>{ui.label("Выберите зону, парковку, остановку или сооружение.");}}
            if plan.selected.is_some()&&plan.native_vertex_editable(){ui.horizontal(|ui|{if ui.selectable_label(plan.tool==PlanTool::Vertex,"Изменить вершины").clicked(){plan.set_tool(PlanTool::Vertex);}if ui.selectable_label(plan.tool==PlanTool::Select,"Свойства").clicked(){plan.set_tool(PlanTool::Select);}});}
            if ui.add_enabled(plan.selected.is_some(),egui::Button::new("Удалить объект")).clicked(){plan.delete(streets);}},
        _=>{}
    }
    ui.separator();if ui.checkbox(&mut plan.show_zones,"Показать зоны").changed(){plan.dirty=true;}if ui.checkbox(&mut plan.show_tunnels,"Показать тоннели").changed(){plan.dirty=true;}ui.small(&plan.notice);
}
fn clipped_length(a:Vec2,b:Vec2,region:Option<&Polygon<f64>>)->f32{
    let len=a.distance(b);let Some(region)=region else{return len};if len<0.0001{return 0.}
    let mut ts=vec![0_f32,1_f32];
    for ring in std::iter::once(region.exterior()).chain(region.interiors().iter()){
        for w in ring.0.windows(2){let c=Vec2::new(w[0].x as f32,w[0].y as f32);let d=Vec2::new(w[1].x as f32,w[1].y as f32);if let Some((t,_))=super::streets::crossing(a,b,c,d){ts.push(t);}}
    }ts.sort_by(f32::total_cmp);ts.dedup_by(|a,b|(*a-*b).abs()<0.00001);
    ts.windows(2).filter(|w|{let q=a.lerp(b,(w[0]+w[1])/2.);region.intersects(&geo::Point::new(q.x as f64,q.y as f64))}).map(|w|(w[1]-w[0])*len).sum()
}
fn mobility_metrics(streets:&StreetEditor,boundary:Option<&spatial::BoundaryIndex>)->[f64;12]{
    let(mut len,mut lane,mut bus,mut brt,mut bike,mut lrt,mut rail,mut walk,mut parking,mut green,mut area,mut lights)=(0_f64,0_f64,0_f64,0_f64,0_f64,0_f64,0_f64,0_f64,0_f64,0_f64,0_f64,0_f64);
            for s in &streets.streets{let l=s.points.windows(2).map(|w|boundary.map_or_else(||w[0].distance(w[1]),|index|index.length(w[0],w[1])) as f64).sum::<f64>();let p=&s.profile;len+=l;lane+=l*p.band_count(BandKind::Travel) as f64;bus+=l*p.band_count(BandKind::Bus) as f64;brt+=l*p.band_count(BandKind::Brt) as f64;bike+=l*p.band_count(BandKind::Cycle) as f64;if p.band_count(BandKind::Tram)>0{lrt+=l;}if p.band_count(BandKind::Rail)>0{rail+=l;}walk+=l*p.edge_width(BandKind::Sidewalk) as f64;parking+=l*p.edge_width(BandKind::Parking) as f64;green+=l*p.edge_width(BandKind::Planting) as f64;area+=l*p.total() as f64;if p.lamps{lights+=l/p.lamp_spacing as f64;}}
    [len,lane,bus,brt,bike,lrt,rail,walk,parking,green,area,lights]
}
pub fn statistics(ui:&mut egui::Ui,plan:&mut Planning,streets:&StreetEditor){
    let boundary=if valid(&plan.boundary){Some(poly(&plan.boundary))}else{None};
        if let Some(b)=&boundary{ui.heading(format!("{:.2} га · граница проекта",b.unsigned_area()/10000.));}else{ui.heading("Вся сцена");ui.small("Задайте границу расчёта.");}
        ui.small(["СЕТЬ","БАЛАНС ТЕРРИТОРИИ","ПЛОЩАДЬ ЭТАЖЕЙ"][plan.stats_tab.min(2) as usize]);
        ui.separator();
        if plan.stats_tab==2{
            floor_mix(ui,plan.metrics.floor_uses);
            ui.separator();
            ui.label(format!("Существующие здания {} · пятно {:.0} м²",plan.existing_count,plan.existing_area));
            return
        }
        if plan.stats_tab==0{

            let [len,lane,bus,brt,bike,lrt,rail,walk,parking,green,area,lights]=plan.mobility_cache;
            let junctions=streets.junctions_inside(boundary.as_ref());
            ui.label(egui::RichText::new(format!("{:.2} км",len/1000.)).font(crate::appearance::medium(27.)));ui.label(format!("Перекрёстков {junctions} · остановок {} · фонарей ≈{lights:.0}",plan.metrics.stops));ui.label(format!("Полоса отвода {:.2} га",area/10000.));
            if let Some(b)=&boundary{ui.label(format!("Плотность осей {:.2} км/км²",len*1000./b.unsigned_area().max(1.)));}
            ui.separator();ui.strong("Длина сети");chart(ui,&[("Полосы движения",lane/1000.),("Полосы автобуса",bus/1000.),("Полосы BRT",brt/1000.),("Велополосы",bike/1000.),("Лёгкий рельсовый транспорт",lrt/1000.),("Железная дорога",rail/1000.)],"км");
            ui.separator();ui.strong("Края улиц и сооружений");chart(ui,&[("Тротуар",walk/10000.),("Парковка",parking/10000.),("Озеленение",green/10000.)],"га");ui.label(format!("Над землёй {:.0} м · тоннели {:.0} м · соединено концов {}",plan.metrics.elevated,plan.metrics.tunnel,plan.metrics.network.structures_connected));ui.label(format!("Вся сцена · узлов {} · рёбер {} · компонент {}",plan.metrics.network.nodes,plan.metrics.network.edges,plan.metrics.network.components));ui.label(format!("Открытых концов {} · разветвлений {}",plan.network.stats.ends,plan.network.stats.branches));ui.small("С учётом сооружений. Полосы в полосо-км, рельсы в км коридора. Площади без вычета пересечений.");
        }else{
            ui.collapsing("Проверки генератора",|ui|{
                for (i,(z,m)) in plan.zones.iter().zip(&plan.metrics.zones).enumerate(){
                    let notes=generator::issues(m,&z.spec);
                    if notes.is_empty(){continue}
                    if ui.selectable_label(plan.stats_filter==i+1,format!("Зона {} · {} · замечаний {}",i+1,z.spec.caption,notes.len())).clicked(){
                        plan.multi.clear();plan.selected=Some(Pick::Zone(i));plan.stats_filter=i+1;
                    }
                    for msg in notes{ui.small(msg);}
                }
            });
            let choices=plan.metrics.zones.len();plan.stats_filter=plan.stats_filter.min(choices);
            egui::ComboBox::from_id_salt("zone_filter").selected_text(if plan.stats_filter==0{"Все зоны".into()}else{format!("Зона {}",plan.stats_filter)}).show_ui(ui,|ui|{ui.selectable_value(&mut plan.stats_filter,0,"Все зоны");for i in 1..=choices{ui.selectable_value(&mut plan.stats_filter,i,format!("Зона {i}"));}});
            let(mut gross,mut net,mut floor,mut green,mut footprint,mut fire)=(0_f64,0_f64,0_f64,0_f64,0_f64,0_f64);let mut buildings=0;
            for (i,z) in plan.metrics.zones.iter().enumerate(){if plan.stats_filter!=0&&plan.stats_filter!=i+1{continue}gross+=z.gross;net+=z.net;floor+=z.floor;green+=z.green;footprint+=z.footprint;fire+=z.fire_area;buildings+=z.buildings;}
            ui.label(egui::RichText::new(if gross>0.{format!("{:.2} КИТ",floor/gross)}else{"КИТ —".into()}).font(crate::appearance::medium(27.)));ui.label(format!("Зданий {buildings} · этажи {floor:.0} м²"));chart(ui,&[("Пятно застройки",footprint/10000.),("Озеленение",green/10000.),("Пожарный проезд",fire/10000.),("Прочая площадь нетто",(net-footprint-green-fire).max(0.)/10000.),("Исключено",(gross-net).max(0.)/10000.)],"га");
            ui.separator();ui.label(format!("Существующие здания · контуров {} / {:.0} м²",plan.existing_count,plan.existing_area));ui.label(format!("Парковка · мест {} · доступных {} / {:.0} м²",plan.metrics.stalls,plan.metrics.accessible_stalls,plan.metrics.parking_area));ui.small("Существующие здания и парковки считаются по границе проекта без фильтра зон.");
            ui.separator();ui.strong("КИТ по зонам");for (i,m) in plan.metrics.zones.iter().take(plan.zones.len()).enumerate(){if m.gross<=0.01{continue}let target=plan.zones[i].spec.far as f64;let actual=m.floor/m.gross;if ui.selectable_label(plan.stats_filter==i+1,format!("Зона {} · {}  {actual:.2} / {target:.2}",i+1,plan.zones[i].spec.use_type.name())).clicked(){plan.stats_filter=i+1;}ui.add(egui::ProgressBar::new((actual/target.max(0.01)).clamp(0.,1.) as f32).desired_width(ui.available_width())).on_hover_text("Фактический КИТ / целевой КИТ");}
        }
}
#[cfg(test)]mod tests{use super::*;
#[test]
fn rectangle_pointer_preview_and_retry(){
    let mut plan=Planning::default();let streets=StreetEditor::default();
    let a=Vec2::new(20.,30.);let b=Vec2::new(32.,38.);
    plan.set_tool(PlanTool::Building);plan.building_rectangle=true;
    rectangle_pointer(&mut plan,&streets,Some(a),true,false);
    // Exact first-corner hover and axis-aligned degenerate hover must
    // always supply four safe preview corners, without a zero-area commit.
    assert_eq!(rectangle_corners(a,a),Some([a;4]));
    assert!(rectangle_footprint(a,a).is_none());
    assert!(rectangle_footprint(a,Vec2::new(a.x,b.y)).is_none());
    assert!(rectangle_corners(a,Vec2::splat(f32::NAN)).is_none());
    rectangle_pointer(&mut plan,&streets,Some(a),false,true);
    assert_eq!(plan.draft,vec![a]);assert!(plan.pinned.is_empty());
    rectangle_pointer(&mut plan,&streets,Some(Vec2::new(a.x,b.y)),true,false);
    assert_eq!(plan.draft,vec![a]);assert!(plan.pinned.is_empty());
    rectangle_pointer(&mut plan,&streets,Some(b),false,false); // hover
    rectangle_pointer(&mut plan,&streets,Some(b),true,false);
    assert_eq!(plan.pinned.len(),1);assert!(plan.tool==PlanTool::Select);
    assert_eq!(plan.pinned.values().next().unwrap().footprint.unsigned_area(),96.);
    let saved=serde_json::to_vec(&plan.snapshot()).unwrap();
    let mut reopened=Planning::default();reopened.restore(serde_json::from_slice(&saved).unwrap());
    assert_eq!(reopened.pinned.len(),1);
    assert_eq!(serde_json::to_vec(&reopened.snapshot()).unwrap(),saved);

    // Direct press/drag/release, cancellation, and a second creation.
    plan.set_tool(PlanTool::Building);let c=Vec2::new(100.,100.);let d=Vec2::new(111.,110.);
    rectangle_pointer(&mut plan,&streets,Some(c),true,false);
    rectangle_pointer(&mut plan,&streets,Some(d),false,false);
    plan.set_tool(PlanTool::Select);
    assert!(!plan.rectangle_drag&&plan.draft.is_empty());
    plan.set_tool(PlanTool::Building);
    rectangle_pointer(&mut plan,&streets,Some(c),true,false);
    rectangle_pointer(&mut plan,&streets,Some(d),false,false);
    rectangle_pointer(&mut plan,&streets,Some(d),false,true);
    assert_eq!(plan.pinned.len(),2);assert!(plan.tool==PlanTool::Select);
}

#[test]fn boundary_length(){let p=rect(Vec2::ZERO,Vec2::splat(100.));assert!((clipped_length(Vec2::new(-20.,50.),Vec2::new(120.,50.),Some(&p))-100.).abs()<0.001);}
#[test]fn concave_boundary_length(){let p=poly(&[Vec2::ZERO,Vec2::new(100.,0.),Vec2::new(100.,100.),Vec2::new(60.,100.),Vec2::new(60.,20.),Vec2::new(40.,20.),Vec2::new(40.,100.),Vec2::new(0.,100.)]);assert!((clipped_length(Vec2::new(-20.,50.),Vec2::new(120.,50.),Some(&p))-80.).abs()<0.001);}
#[test]fn building_batch(){let mut b=BoxBatch::default();b.add(Vec3::ZERO,Vec3::ONE);assert_eq!(b.positions.len(),24);assert_eq!(b.indices.len(),36);}
#[test]fn road_cut(){let zone=rect(Vec2::ZERO,Vec2::splat(100.));let road=corridor(Vec2::new(50.,-5.),Vec2::new(50.,105.),5.);let result=subtract(MultiPolygon(vec![zone]),&[road]);assert!((result.unsigned_area()-9000.).abs()<1.);}
#[test]fn perimeter_courtyard(){
    let p=rect(Vec2::ZERO,Vec2::new(100.,80.));let spec=ZoneSpec{setback:3.,perimeter_depth:12.,..default()};
    let (ring,access,garden)=perimeter_layout(&p,&spec,4000.);
    assert!(!ring.is_empty());assert!(garden.unsigned_area()>300.);assert!(access.unsigned_area()>100.);
    let building=MultiPolygon(ring);assert!(building.unsigned_area()<=4000.1);assert!(building.intersection(&garden).unsigned_area()<0.1);assert!(building.intersection(&access).unsigned_area()<0.1);
    assert!(!building.contains(&geo::Point::new(50.,40.)));
}
#[test]fn single_point_candidates(){
    let p=rect(Vec2::ZERO,Vec2::new(80.,80.));let spec=ZoneSpec{morphology:Morphology::Point,..default()};let mut seed=1;
    let c=candidates(&p,&spec,Vec2::X,1000.,&mut seed);assert_eq!(c.len(),1);assert!(p.contains(&c[0]));
}
#[test]fn corridor_follows_rotated_edge(){
    let axis=Vec2::new(0.6,0.8);let n=Vec2::new(-axis.y,axis.x);let p=map_poly(&rect(Vec2::ZERO,Vec2::new(120.,60.)),|v|axis*v.x+n*v.y);
    let spec=ZoneSpec{morphology:Morphology::Corridor,..default()};let mut seed=1;let c=candidates(&p,&spec,longest_axis(&p),10000.,&mut seed);
    assert!(!c.is_empty());assert!(c.iter().all(|q|longest_axis(q).dot(axis).abs()>0.999));
}
#[test]fn natural_planting_reproducible(){
    let p=rect(Vec2::ZERO,Vec2::splat(50.));let spec=ZoneSpec::default();let a=tree_points(&p,&spec);assert!(!a.is_empty());assert_eq!(a,tree_points(&p,&spec));assert!(a.iter().all(|(q,_)|p.contains(&geo::Point::new(q.x as f64,q.y as f64))));
}
#[test]fn stop_requires_corridor(){
    let mut streets=StreetEditor::default();assert!(stop_location(Vec2::ZERO,0,&streets).is_none());
    streets.streets.push(Street{source:None,id:new_id(),points:vec![Vec2::ZERO,Vec2::new(100.,0.)],profile:Profile::default(),name:"Test".into(),layer:0});
    assert!(stop_location(Vec2::new(50.,1.),0,&streets).is_some());streets.streets[0].points=(0..=50).map(|i|Vec2::new(i as f32*2.,0.)).collect();assert!(stop_location(Vec2::new(50.,1.),0,&streets).is_some());assert!(stop_location(Vec2::new(50.,40.),0,&streets).is_none());assert!(stop_location(Vec2::new(50.,0.),2,&streets).is_none());
}
#[test]fn smooth_deck(){
    let len=150.;let ramp=50.;let h=|t|ramp_height(t,len,ramp,7.);
    assert_eq!(h(0.),0.);assert_eq!(h(50.),7.);assert_eq!(h(150.),0.);assert!(h(0.01)<0.0001);
    assert!(sweep_section(Vec2::ZERO,Vec2::X,len,50,0.,10.,-0.8,0.,h).is_some());
}

#[test]fn bridge_ray_pick(){
    let mut plan=Planning::default();
    plan.structures.push(Structure{id:new_id(),a:Vec2::ZERO,b:Vec2::new(120.,0.),height:8.,kind:PlanTool::Bridge,profile:Profile::default(),span:24.,pier_width:1.6,deck:0.8,grade:6.,railing:true,style:0});
    assert!(matches!(pick_elevated(Vec3::new(60.,100.,0.),-Vec3::Y,&plan,&ImportState::default()),Some(Pick::Structure(0))));
    assert!(pick_elevated(Vec3::new(60.,100.,40.),-Vec3::Y,&plan,&ImportState::default()).is_none());
}

#[test]fn fire_width_by_height(){assert_eq!(fire_min_width(13.),3.5);assert_eq!(fire_min_width(28.),4.2);assert_eq!(fire_min_width(47.),6.);}
#[test]fn fire_links_to_motor_road(){
    let access=MultiPolygon(vec![rect(Vec2::new(10.,10.),Vec2::new(30.,20.))]);let mut streets=StreetEditor::default();
    assert!(fire_link(&access,&streets,&[],6.).is_none());streets.streets.push(Street{source:None,id:new_id(),points:vec![Vec2::new(0.,0.),Vec2::new(100.,0.)],profile:Profile::default(),name:"road".into(),layer:0});
    assert!(fire_link(&access,&streets,&[],6.).is_some());
}
#[test]fn building_key_stable(){let p=rect(Vec2::ZERO,Vec2::splat(20.));assert_eq!(building_key(&p,false),building_key(&p.clone(),false));assert_ne!(building_key(&p,false),building_key(&p,true));}

#[test]fn stable_id_and_pin_survive_serialization(){
    let mut plan=Planning::default();let id=new_id();let key=77;let fp=rect(Vec2::ZERO,Vec2::splat(20.));
    plan.building_ids.insert(key,id);plan.pinned.insert(key,BuildingRecord{source:None,key,owner:None,footprint:fp.clone(),height:12.,floor:3.,count:4,kind:0,imported:false});
    plan.building_overrides.insert(key,BuildingSpec::new(4,0));plan.locked.insert(id);
    let bytes=serde_json::to_vec(&plan.snapshot()).unwrap();let restored:PlanningData=serde_json::from_slice(&bytes).unwrap();restored.validate().unwrap();
    let mut next=Planning::default();next.restore(restored);assert_eq!(next.building_ids[&key],id);assert_eq!(next.pinned[&key].footprint,fp);assert!(next.locked.contains(&id));
}
#[test]fn copy_paste_street_preserves_original_id(){
    let mut plan=Planning::default();let mut streets=StreetEditor::default();let id=new_id();streets.streets.push(Street{source:None,id,points:vec![Vec2::ZERO,Vec2::new(50.,0.)],profile:Profile::default(),name:"Исходный".into(),layer:0});
    plan.selected=Some(Pick::Street(0));plan.copy_selection(&streets);plan.paste_selection(&mut streets);assert_eq!(streets.streets.len(),2);assert_eq!(streets.streets[0].id,id);assert_ne!(streets.streets[1].id,id);assert_eq!(streets.streets[1].points[0],Vec2::new(20.,0.));
}
}


#[cfg(test)]
mod parking_access_tests {
    use super::*;
    #[test]
    fn connects_a_parking_spine_and_checks_a_walk_to_the_entrance() {
        let lot=rect(Vec2::ZERO,Vec2::new(42.,30.));
        let layout=crate::parking::generate(&lot,None);
        let spine=layout.aisles.last().unwrap();
        let world=|x,y|{let p=layout.world(x,y);Vec2::new(p.x as f32,p.y as f32)};
        let end=world(spine.center().x,spine.max().y-1.);
        let toward=(end-world(spine.center().x,spine.min().y)).normalize();
        let side=Vec2::new(-toward.y,toward.x);
        let street=end+toward*16.;
        let mut streets=StreetEditor::default();
        streets.streets.push(Street{source:None,id:77,name:"Подъездная улица".into(),layer:0,profile:Profile::default(),
            points:vec![street-side*20.,street+side*20.]});
        let entry=end+toward*6.;
        let (drive,paths)=parking_connections(&layout,&streets,&[],0,Some(entry),None);
        assert!(drive.is_some());
        assert_eq!(paths.len(),layout.stalls.iter().filter(|stall|stall.accessible).count());
        let block=rect(entry-Vec2::splat(1.),entry+Vec2::splat(1.));
        let (drive,paths)=parking_connections(&layout,&streets,&[block],0,Some(entry),None);
        assert!(drive.is_none());
        assert!(paths.is_empty());
    }
}

#[cfg(test)]
mod frontage_tests {
    use super::*;
    #[test]
    fn frontage_paves_to_the_near_sidewalk_and_respects_tree_clearance() {
        let building=rect(Vec2::new(0.,4.),Vec2::new(20.,14.));
        let edges=[(Vec2::new(0.,0.),Vec2::new(20.,0.),Vec2::Y),
            (Vec2::new(0.,-2.),Vec2::new(20.,-2.),Vec2::NEG_Y)];
        let strip=frontage_strips(&building,&edges,7.0);
        assert!(strip.contains(&geo::Point::new(10.,0.)));
        assert!(!strip.contains(&geo::Point::new(10.,-1.)));
        assert!(!tree_clear_of_building(Vec2::new(10.,18.9),&building));
        assert!(tree_clear_of_building(Vec2::new(10.,19.0),&building));
        assert!(!tree_clear_of_building(Vec2::new(10.,9.),&building));
    }

    #[test]
    fn courtyard_pad_fits_only_when_the_clearance_envelope_fits() {
        let garden=rect(Vec2::ZERO,Vec2::new(13.,12.));
        let pad=courtyard_pad(&garden,Vec2::X).unwrap();
        assert!(garden.contains(&pad));
        assert!(courtyard_pad(&rect(Vec2::ZERO,Vec2::splat(5.)),Vec2::X).is_none());
    }
}

pub fn seed_landscape(plan:&mut Planning,streets:&mut StreetEditor){
    let block=rect(Vec2::new(-48.,-45.),Vec2::new(48.,45.));
    plan.zones.push(Zone{id:new_id(),poly:ring_points(block.exterior()),spec:ZoneSpec{
        height:10.,tree_spacing:7.,perimeter_depth:10.,auto_fire:false,..default()
    }});
    streets.replace(vec![Street{source:None,id:new_id(),name:"Садовая аллея".into(),points:vec![Vec2::new(-72.,55.),Vec2::new(72.,55.)],
        layer:0,profile:Profile{green:2.5,sidewalk:3.,..default()}}]);
}

pub fn mobility_demo(plan:&mut Planning,st:&StreetEditor){
    for p in [Vec2::new(-18.,8.),Vec2::new(8.,-8.)] {
        if let Some((q,_))=stop_location(p,0,st){
            plan.stops.push(Stop{id:new_id(),p:q,mode:0,shelter:true});
        }
    }
}

impl Planning {
    pub fn portal_report(&self,ui:&mut egui::Ui,import:&ImportState,streets:&StreetEditor){
        let Some(Pick::Structure(i))=self.selected else{return};
        let Some(s)=self.structures.get(i) else{return};
        if s.kind!=PlanTool::Tunnel{
            if !matches!(s.style,0|2){return}
            let len=s.a.distance(s.b);
            let bays=(len/s.span.max(6.)).ceil().clamp(2.,512.) as usize;
            let ramp=(150.*s.height/s.grade.max(1.)).min(0.45*len);
            let omitted=(1..bays).filter(|&j|{
                let t=j as f32/bays as f32;
                ramp_height(t*len,len,ramp,s.height)+0.12-s.deck>=1. &&
                    conflicts_with_road(s.a.lerp(s.b,t),s.pier_width,streets)
            }).count();
            if omitted>0 {ui.colored_label(ui.visuals().error_fg_color,format!("Пропущено опор над дорогами {omitted}. Проверьте пролёты и габариты."));}
            return
        }
        let len=s.a.distance(s.b);
        let ramp=(150.*s.height/s.grade.max(1.)).min(0.45*len);
        let clearance=if s.profile.rail>0{6.5}else if s.profile.lanes>0{5.}else{3.};
        let z=|p|import.terrain.height(p,import.origin);
        let (Some(a),Some(b))=(z(s.a),z(s.b))else{ui.label("Нет высот порталов");return};
        let mut cover=f32::INFINITY;
        for i in 0..=48{
            let t=(ramp+(len-2.*ramp)*i as f32/48.)/len;
            let Some(ground)=z(s.a.lerp(s.b,t))else{ui.label("Неполные данные рельефа");return};
            cover=cover.min(ground-(a+(b-a)*t-s.height+clearance+0.3));
        }
        let peak=100.*((a-b).abs()/len+1.5*s.height/ramp.max(0.1));
        ui.label(format!("Тоннель · габарит {clearance:.1} м · покрытие от {cover:.1} м · уклон до {peak:.1} %"));
        if (a-b).abs()/len<0.003 {ui.small("Малый уклон · проверьте водоотвод и исключения СП 122 п. 5.3.2.10");}
        if cover<0.{ui.colored_label(ui.visuals().error_fg_color,"Свод выходит на поверхность. Проверьте глубину и трассу.");}
        if s.profile.lanes>0 && peak>4.{ui.small("Более 40 ‰ с учётом разницы отметок порталов.");}
        ui.small("Эскиз · проверьте порталы, водоотвод, вентиляцию и эвакуацию.");
    }
    pub fn road_terrain(&mut self,ui:&mut egui::Ui,import:&mut ImportState,streets:&mut StreetEditor){
        let Some(Pick::Street(i))=self.selected else{return};
        let Some(s)=streets.streets.get(i) else{return};
        if self.locked.contains(&s.id) || !import.terrain.has_grid(){return}
        if !grade_assistant(ui,import,s){return}
        if s.points.len()!=2 || s.profile.section.is_some(){
            self.notice="Нужна прямая дорога из двух точек с симметричным профилем.".into();return
        }
        let (a,b)=(s.points[0],s.points[1]);
        let interior=|p:Vec2|p.distance(a)>0.36 && p.distance(b)>0.36;
        if streets.streets.iter().any(|r|r.id!=s.id && r.layer==0 && r.points.windows(2).any(|w|
            junction_contact(a,b,w[0],w[1]).is_some_and(|(t,_)|interior(a.lerp(b,t))))) ||
            self.structures.iter().flat_map(|d|[d.a,d.b]).any(|p|interior(p)&&closest(p,a,b).distance(p)<0.36) ||
            self.stops.iter().any(|stop|closest(stop.p,a,b).distance(stop.p)<s.profile.total()/2.+4.) ||
            streets.junction_edits.iter().any(|j|j.approaches.iter().any(|k|k.street==s.id)){
            self.notice="Сначала проверьте правила, примыкания и остановки.".into();return
        }
        let road=streets.streets.remove(i);
        import.terrain.remove_grade(road.id);
        self.structures.push(Structure{id:road.id,a,b,kind:PlanTool::Tunnel,profile:road.profile,
            height:6.,span:24.,pier_width:1.6,deck:0.8,grade:4.,railing:false,style:0});
        streets.selected=None;streets.dirty=true;self.multi.clear();
        self.selected=Some(Pick::Structure(self.structures.len()-1));self.show_tunnels=true;
        self.dirty=true;self.notice="Тоннель создан. Проверьте уклон, покрытие и габариты порталов.".into();
    }
}

const BRIDGE_TYPES:[&str;8]=["Балочный","Вантовый","Стальная сквозная ферма","Арочный","Арка с затяжкой","Висячий","Консольный","Разводной"];
impl Planning{
    pub fn section_count(&self)->usize{self.structures.len()}
    pub fn drawing_deck(&self)->bool{matches!(self.tool,PlanTool::Bridge|PlanTool::Viaduct|PlanTool::Tunnel)}
    pub fn road_alignment(&mut self,ui:&mut egui::Ui,streets:&mut StreetEditor){
        let mut choice=self.tool;
        ui.strong("Положение дороги");
        ui.horizontal_wrapped(|ui|{
            for (kind,label) in [(PlanTool::None,"По земле"),(PlanTool::Bridge,"Мост"),(PlanTool::Viaduct,"Виадук"),(PlanTool::Tunnel,"Тоннель")]{
                crate::design::alignment(ui,&mut choice,kind,label);
            }
        });
        if choice!=self.tool{
            let start=if self.drawing_deck(){self.draft.first().copied()}else{
                self.deck_profile=Some(Profile{section:None,..streets.default_profile.clone()});
                streets.draft.first().copied()
            };
            self.set_tool(choice);streets.set_tool(Tool::Line);streets.draft.clear();
            if let Some(q)=start{if self.drawing_deck(){self.draft.push(q)}else{streets.draft.push(q)}}
        }
        ui.separator();
    }
}
impl Structure{
    fn raised(&self)->bool{self.kind!=PlanTool::Tunnel && self.style==8}
    fn joins(&self,all:&[Structure])->[f32;2]{
        if self.kind==PlanTool::Tunnel{return [0.;2]}
        [self.a,self.b].map(|p|all.iter().filter(|o|o.id!=self.id && o.kind!=PlanTool::Tunnel &&
            (o.a.distance(p)<0.35||o.b.distance(p)<0.35)).map(|o|o.height.min(self.height)).reduce(f32::min).unwrap_or(0.))
    }
    fn level(&self,t:f32,joins:[f32;2])->f32{
        let len=self.a.distance(self.b);
        let ramp=(150.*self.height/self.grade.max(1.)).min(len*0.45);
        if self.kind==PlanTool::Tunnel{return ramp_height(t,len,ramp,-self.height)}
        let base=if t<len/2.{joins[0]}else{joins[1]};
        base+ramp_height(t,len,ramp,self.height-base)
    }
}

#[test]
fn continuous_road_spans(){
    let mut p=Planning::default();
    let streets=StreetEditor::default();
    for (a,b,style) in [(0.,100.,0),(100.,220.,1)]{
        p.tool=PlanTool::Bridge;
        p.bridge_style=style;
        p.draft=vec![Vec2::X*a,Vec2::X*b];
        complete(&mut p,&streets);
    }
    let a=&p.structures[0];let b=&p.structures[1];
    let h=a.level(100.,a.joins(&p.structures));
    assert!(h>0. && h==b.level(0.,b.joins(&p.structures)));
    let g=build_network(&[],&[(a.a,a.b),(b.a,b.b)],&[]);
    assert_eq!(g.drive(&streets,0,2).unwrap().2.len(),2);
    let mut streets=streets;
    p.move_structure(0,Vec2::ZERO,Vec2::X*110.,&mut streets);
    assert_eq!(p.structures[1].a,Vec2::X*110.);
    p.structures[0].style=8;
    assert!(p.structures[0].raised());
    assert!(p.snapshot().validate().is_ok());
}

impl Planning {
    pub(crate) fn sheet_scene(&self, streets:&StreetEditor, link:&crate::territory::Link)->crate::publishing::auto::Scene{
        self.sheet_scope(streets,link,&self.boundary)
    }
    pub(crate) fn sheet_scope(&self,streets:&StreetEditor,link:&crate::territory::Link,scope:&[Vec2])->crate::publishing::auto::Scene{
        use crate::publishing::auto::*;
        let mut scene=Scene::default();
        scene.boundary=scope.to_vec();
        scene.sites=link.sheet_sites();
        scene.zones=self.zones.iter().map(|z|(z.poly.clone(),z.spec.use_type.name().to_owned())).collect();
        scene.blocks=self.buildings.iter().map(|b|{
            let ring=b.footprint.exterior().0.iter().map(|q|Vec2::new(q.x as f32,q.y as f32)).collect();
            (ring,b.height)
        }).collect();
        scene.roads=streets.streets.iter().map(|s|(s.points.clone(),s.profile.total(),0)).collect();
        for s in &self.structures{
            scene.roads.push((vec![s.a,s.b],s.profile.total(),if s.kind==PlanTool::Tunnel{2}else{1}));
        }
        scene.stops=self.stops.iter().map(|s|s.p).collect();
        scene.districts=self.districts.to_vec();
        scene.parking=self.parking.clone();
        scene.paths=self.walks.clone();
        self.analysis.sheet_report(&mut scene);
        let boundary=valid(&scene.boundary).then(||poly(&scene.boundary));
        if let Some(b)=&boundary{
            scene.sites.clear();
            let inside=|q:Vec2|b.intersects(&geo::Point::new(q.x as f64,q.y as f64));
            let areas=|q:&[Vec2]|poly(q).intersection(b).0.into_iter().map(|p|ring_points(p.exterior())).filter(|x|x.len()>=3).collect::<Vec<_>>();
            let lines=|q:&[Vec2]|{
                let line=LineString::from(q.iter().map(|p|(p.x as f64,p.y as f64)).collect::<Vec<_>>());
                b.clip(&geo::MultiLineString(vec![line]),false).0.into_iter().map(|l|l.0.iter().map(|q|Vec2::new(q.x as f32,q.y as f32)).collect::<Vec<_>>()).filter(|x|x.len()>1).collect::<Vec<_>>()
            };
            scene.zones=scene.zones.into_iter().flat_map(|(q,name)|areas(&q).into_iter().map(move |a|(a,name.clone()))).collect();
            scene.blocks=scene.blocks.into_iter().flat_map(|(q,h)|areas(&q).into_iter().map(move |a|(a,h))).collect();
            scene.roads=scene.roads.into_iter().flat_map(|(q,w,k)|lines(&q).into_iter().map(move |a|(a,w,k))).collect();
            scene.stops.retain(|q|inside(*q));
            scene.parking=scene.parking.into_iter().flat_map(|q|areas(&q)).collect();
            scene.paths=scene.paths.into_iter().flat_map(|q|lines(&q).into_iter().map(|a|[a[0],*a.last().unwrap()])).collect();
            let parts=|q:&[Vec2],area:bool|if area{areas(q)}else if q.len()==1{if inside(q[0]){vec![q.to_vec()]}else{vec![]}}else{lines(q)};
            scene.districts=scene.districts.into_iter().flat_map(|x|parts(&x.points,x.kind.area()).into_iter().map(move |points|districts::Feature{points,..x.clone()})).collect();
            scene.overlay=scene.overlay.into_iter().flat_map(|(q,c)|parts(&q,q.len()>2).into_iter().map(move |a|(a,c))).collect();
            if !scene.overlay.is_empty(){scene.report.push(("Карта обрезана · итоги по всей сети".into(),[80,80,80]));}
        }
        let mut count=0;
        let mut floor=0.;
        let mut footprint=0.;
        for (i,b) in self.buildings.iter().enumerate(){
            let full=b.footprint.unsigned_area();
            let area=boundary.as_ref().map_or_else(||full,|v|b.footprint.intersection(v).unsigned_area());
            if area>0.01 && full>0.01{count+=1;footprint+=area;floor+=self.audit_plates.get(i).copied().unwrap_or(full*b.count as f64)*(area/full).min(1.);}
        }
        let road_m=scene.roads.iter().map(|(q,_,_)|q.windows(2).map(|w|w[0].distance(w[1])).sum::<f32>()).sum::<f32>();
        scene.summary=vec![
            format!("{count} зданий"),
            format!("{floor:.0} м² этажей"),
            format!("{footprint:.0} м² пятно"),
            format!("{} остановок",scene.stops.len()),
            format!("{:.2} км улиц",road_m.abs()/1000.),
        ];
        if let Some(b)=boundary{
            let area=b.unsigned_area();
            scene.summary.insert(0,format!("{:.2} га территория",area/10000.));
            scene.summary.push(format!("{:.2} КИТ",floor/area));
            scene.summary.push(format!("{:.1} % застройки",100.*footprint/area));
        }else{
            scene.summary.push(format!("{} машино-мест",self.metrics.stalls));
            scene.summary.push(format!("{} компонент",self.network.stats.components));
            scene.summary.push(format!("{} тупиков",self.network.stats.ends));
        }
        scene
    }
}
#[test]
fn atlas_boundary_clips_crossing_roads_and_excludes_remote_objects(){
    let mut p=Planning::default();
    p.boundary=vec![Vec2::ZERO,Vec2::X*100.,Vec2::splat(100.),Vec2::Y*100.];
    let mut s=StreetEditor::default();
    s.streets.push(Street{source:None,id:new_id(),name:"Test".into(),layer:0,profile:default(),points:vec![Vec2::new(-200.,40.),Vec2::new(150.,40.)]});
    p.stops.push(Stop{id:new_id(),mode:0,shelter:false,p:Vec2::splat(150.)});
    let scene=p.sheet_scene(&s,&default());
    assert_eq!(scene.roads.len(),1);
    assert!((scene.roads[0].0[0].distance(scene.roads[0].0[1])-100.).abs()<0.01);
    assert!(scene.stops.is_empty());
    p.boundary.clear();
    assert_eq!(p.sheet_scene(&s,&default()).stops.len(),1);
}

#[derive(Default,Clone,serde::Serialize,serde::Deserialize)]
#[serde(default)]
pub struct Strategy {
    pub vault_path:String,
    pub scheme:bool,
    vision:String,
    initiatives:String,
    rate:u32,
    infrastructure:u32,
}
impl Planning {
    pub fn master_brief(&mut self,ui:&mut egui::Ui){
        ui.heading("Концепция развития");
        ui.label("Цель и образ территории");
        ui.add(egui::TextEdit::multiline(&mut self.strategy.vision).desired_rows(3).desired_width(f32::INFINITY).hint_text("Какие изменения нужны жителям?"));
        ui.label("Ключевые проекты и этапы");
        ui.add(egui::TextEdit::multiline(&mut self.strategy.initiatives).desired_rows(4).desired_width(f32::INFINITY).hint_text("Инициатива, срок и ожидаемый результат"));
        ui.separator();
        ui.strong("Предварительная оценка затрат");
        let floor:f64=self.metrics.zones.iter().map(|z|z.floor).sum();
        ui.label(format!("Площадь этажей по всем зонам · {floor:.0} м²"));
        ui.label("Строительство, руб./м²");
        ui.add(egui::DragValue::new(&mut self.strategy.rate).speed(500.));
        ui.label("Инфраструктура, млн руб.");
        ui.add(egui::DragValue::new(&mut self.strategy.infrastructure));
        if self.strategy.rate>0 && floor>0.{
            let total=floor*self.strategy.rate as f64/1e6+self.strategy.infrastructure as f64;
            ui.heading(format!("{total:.2} млн руб."));
            ui.small("Площадь этажей × ставка + инфраструктура. Без стоимости земли и финансирования.");
        }else{ui.small("Задайте ставку и сформируйте застройку для оценки.");}
        self.overview(ui);
    }
}

impl Strategy {
    pub fn markdown(&self)->String{
        format!("## Образ территории\n{}\n\n## Инициативы\n{}\n\n## Экономика\nСтроительство — {} руб./м²\n\nИнфраструктура — {} млн руб.\n",self.vision,self.initiatives,self.rate,self.infrastructure)
    }
}

#[test]
fn native_architecture_creation_edit_preserves_source_and_identity(){
    let mut app=App::new();app.init_resource::<Atlas>().init_resource::<StreetEditor>().init_resource::<Planning>().init_resource::<Environment>().init_resource::<VisualLibrary>().init_resource::<Assets<Mesh>>().init_resource::<Assets<Image>>().init_resource::<Assets<StandardMaterial>>().add_systems(Update,rebuild_planning);
    app.world_mut().resource_mut::<StreetEditor>().quality=0;
    let square=|x:f32|vec![Vec2::new(x,0.),Vec2::new(x+10.,0.),Vec2::new(x+10.,10.),Vec2::new(x,10.)];
    let src=ObjectSource{provider:"OpenStreetMap".into(),reference:"way/test".into(),height_basis:"schematic placeholder; actual height unknown".into(),attributes:std::collections::BTreeMap::from([("building".into(),"yes".into())])};
    let id={let mut p=app.world_mut().resource_mut::<Planning>();let id=p.import_native_building(square(0.),3.2,Some(src.clone())).unwrap();assert!(p.import_native_building(square(0.),3.2,Some(src.clone())).is_none());p.existing_footprints.push(square(30.));p.imported_buildings.push((square(30.),3.2));p.set_tool(PlanTool::Building);p.draft=square(60.);complete(&mut p,&StreetEditor::default());id};
    app.update();
    let key={let p=app.world().resource::<Planning>();assert_eq!(p.buildings.len(),3);assert_eq!(p.existing_count,2);*p.building_ids.iter().find(|(_,v)|**v==id).unwrap().0};
    {let mut p=app.world_mut().resource_mut::<Planning>();p.resize_native_building(key,5.,2).unwrap();p.set_native_footprint(key,square(2.)).unwrap();let legacy=building_key(&poly(&square(30.)),true);p.resize_native_building(legacy,6.,2).unwrap();assert!(p.set_native_footprint(key,vec![Vec2::ZERO,Vec2::ONE,Vec2::X,Vec2::Y]).is_err());}
    app.update();let p=app.world().resource::<Planning>();assert_eq!(p.buildings.len(),3);assert_eq!(p.existing_count,2);assert_eq!(p.pinned.len(),3);assert!(p.native_test_state(id,5.,&Some(src)));assert_eq!(p.building_ids[&key],id);assert!(p.pinned[&key].imported);p.snapshot().validate().unwrap();
}
#[test]fn indexed_building_ray_and_map_pick_preserve_original_order(){let mut p=Planning::default();let s=StreetEditor::default();let i=ImportState::default();for x in 0..15{for y in 0..5{let lo=Vec2::new(x as f32*20.,y as f32*20.);p.buildings.push(BuildingRecord{key:new_id(),owner:None,footprint:rect(lo,lo+Vec2::splat(12.)),height:5.+(x%3)as f32*4.,floor:3.,count:2,kind:0,imported:true,source:None});}}p.building_pick_index.rebuild(&p.buildings);let mut cases=vec![];for x in (0..300).step_by(13){for y in (0..100).step_by(11){let q=Vec2::new(x as f32,y as f32);let origin=Vec3::new(q.x,60.,q.y);for dir in [Vec3::NEG_Y,Vec3::new(0.4,-1.,0.3).normalize(),Vec3::new(-0.8,-1.,0.1).normalize()]{cases.push((q,origin,dir,pick_building(origin,dir,&p,&i),pick_object(q,&p,&s)));}}}p.building_pick_index=default();for(q,o,d,ray,map)in cases{assert!(ray==pick_building(o,d,&p,&i));assert!(map==pick_object(q,&p,&s));}}

#[test]
fn independent_height_edit_matches_full_rebuild(){
    let mut app=App::new();
    app.init_resource::<Atlas>().init_resource::<StreetEditor>().init_resource::<Planning>()
       .init_resource::<Environment>().init_resource::<VisualLibrary>().init_resource::<Assets<Mesh>>()
       .init_resource::<Assets<Image>>().init_resource::<Assets<StandardMaterial>>()
       .add_systems(Update,rebuild_planning);
    app.world_mut().resource_mut::<Atlas>().scale=Scale::Plan;
    app.world_mut().resource_mut::<StreetEditor>().quality=0;
    let id=app.world_mut().resource_mut::<Planning>().import_native_building(
       vec![Vec2::ZERO,Vec2::X*10.,Vec2::splat(10.),Vec2::Y*10.],3.2,None).unwrap();
    app.update();
    let (key,district_revision)={let p=app.world().resource::<Planning>();(*p.building_ids.iter().find(|(_,v)|**v==id).unwrap().0,p.district_revision)};
    {let mut p=app.world_mut().resource_mut::<Planning>();p.resize_native_building(key,4.2,1).unwrap();assert!(!p.dirty);}
    app.update();
    let cached={let p=app.world().resource::<Planning>();assert_eq!(p.district_revision,district_revision);
        assert_eq!(p.buildings[0].height,4.2);(p.audit_stamp,p.audit_plates.clone(),p.existing_count,p.existing_area,p.metrics.floor_uses,serde_json::to_vec(&p.snapshot()).unwrap())};
    app.world_mut().resource_mut::<Planning>().dirty=true;app.update();
    let p=app.world().resource::<Planning>();
    assert_eq!((p.audit_stamp,p.audit_plates.clone(),p.existing_count,p.existing_area,p.metrics.floor_uses,serde_json::to_vec(&p.snapshot()).unwrap()),cached);
}
