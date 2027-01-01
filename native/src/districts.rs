#[path="catalog.rs"] pub(crate) mod catalog;
use super::*;
#[path="districts/render_cache.rs"] mod render_cache;
#[path="districts/display_lod.rs"] pub(crate) mod display_lod;
#[path="districts/projected_cache.rs"] pub(crate) mod projected_cache;
pub(crate) use render_cache::{RenderCache,DrawStats};
use egui::Color32 as Ink;
use serde::{Serialize,Deserialize};
use serde_json::{Value,json};
#[derive(Clone,Copy,PartialEq,Eq,Default,Serialize,Deserialize,Debug)]
pub enum Kind{#[default]District,Park,Water,Greenway,Stream,Axis,Hub,Settlement,Facility,Linear,Forest,Farmland,LandCover,Protected,SettlementPoint,FacilityArea,TransportArea,HeritageArea,LegalZone,TransportPoint,TransportLine,HeritagePoint,StreetFurniture,PublicSpace}
use Kind::*;
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
enum DocumentGroup { Gp, Pzz, Other }
// Composite source identity prevents part IDs from separate maps colliding.
type LegalGroupKey<'a>=(&'a str,&'a str,&'a str,&'a str,&'a str,&'a str,&'a str,u64);
pub(super) fn legal_layer_stats(items:&[Feature])->Value {
    let mut parts=[0usize;3];let mut groups:[std::collections::BTreeSet<LegalGroupKey<'_>>;3]=std::array::from_fn(|_|Default::default());let mut rough_parts=0usize;let mut rough_groups=std::collections::BTreeSet::new();
    for x in items{if let Some(key)=x.legal_group_key(){let i=match x.document_group(){DocumentGroup::Gp=>0,DocumentGroup::Pzz=>1,DocumentGroup::Other=>2};parts[i]+=1;groups[i].insert(key);if x.rough_draft(){rough_parts+=1;rough_groups.insert(key);}}}
    json!({"gp_fragments":parts[0],"pzz_fragments":parts[1],"other_fragments":parts[2],"gp_source_groups":groups[0].len(),"pzz_source_groups":groups[1].len(),"other_source_groups":groups[2].len(),"legal_fragments":parts.iter().sum::<usize>(),"legal_source_groups":groups.iter().map(|g|g.len()).sum::<usize>(),"rough_draft_fragments":rough_parts,"rough_draft_source_groups":rough_groups.len(),"non_draft_fragments":parts.iter().sum::<usize>()-rough_parts,"non_draft_source_groups":groups.iter().map(|g|g.len()).sum::<usize>()-rough_groups.len()})
}
#[derive(Clone,Copy,Debug,PartialEq,Eq,serde::Serialize,serde::Deserialize)]
#[serde(default)]
pub(crate) struct LegalLayers{gp:bool,pzz:bool,other:bool,context:bool,rough_draft:bool}
impl Default for LegalLayers{fn default()->Self{Self{gp:true,pzz:true,other:true,context:true,rough_draft:false}}}
impl LegalLayers{
    pub(crate) fn visible(self,x:&Feature)->bool{if x.kind!=LegalZone{return self.context}if x.rough_draft()&&!self.rough_draft{return false}match x.document_group(){DocumentGroup::Gp=>self.gp,DocumentGroup::Pzz=>self.pzz,DocumentGroup::Other=>self.other}}
    fn ui(&mut self,ui:&mut egui::Ui,draft_fragments:usize)->bool{let mut changed=false;ui.collapsing("Слои документов ГП / ПЗЗ",|ui|{
        changed|=ui.checkbox(&mut self.gp,"ГП · функциональные зоны").changed();
        changed|=ui.checkbox(&mut self.pzz,"ПЗЗ · территориальные зоны").changed();
        changed|=ui.checkbox(&mut self.other,"Прочие зоны документов").changed();
        changed|=ui.checkbox(&mut self.context,"Контекст · тематические объекты").changed();
        changed|=ui.checkbox(&mut self.rough_draft,format!("Черновики низкой уверенности · {draft_fragments} фрагм.")).on_hover_text("Скрыты по умолчанию. Включайте только для осторожного просмотра, не для юридических решений.").changed();
        ui.small("Видимость управляет картой, выделением и привязками. Исходные зоны сохраняются раздельно.");
    });changed}
}

const TYPES:[Kind;22]=[District,Settlement,Facility,Linear,Park,Water,Greenway,Stream,Axis,Hub,LegalZone,Forest,Farmland,LandCover,Protected,SettlementPoint,FacilityArea,TransportPoint,TransportLine,TransportArea,HeritagePoint,HeritageArea];
impl Kind{
    pub fn point(self)->bool{matches!(self,Hub|Facility|SettlementPoint|TransportPoint|HeritagePoint|StreetFurniture)}

    pub fn area(self)->bool{matches!(self,District|Park|Water|Settlement|Forest|Farmland|LandCover|Protected|FacilityArea|TransportArea|HeritageArea|LegalZone|PublicSpace)}
    pub fn label(self)->&'static str{match self{District=>"Функциональная зона",Settlement=>"Граница населённого пункта",Facility=>"Объект местного значения",Linear=>"Линейный объект",Park=>"Зелёное ядро",Water=>"Водоём",Greenway=>"Зелёный коридор",Stream=>"Водоток",Axis=>"Стратегическая ось",Hub=>"Центр",Forest=>"Лес",Farmland=>"Сельхозугодья",LandCover=>"Землепользование (факт)",Protected=>"Охраняемая территория",SettlementPoint=>"Населённый пункт (точка)",FacilityArea=>"Площадка объекта",TransportArea=>"Транспортная площадка",HeritageArea=>"Территория наследия",LegalZone=>"Зона документа (с источником)",TransportPoint=>"Транспортный объект (точка)",TransportLine=>"Транспортный объект (линия)",HeritagePoint=>"Объект наследия (точка)",StreetFurniture=>"Объект благоустройства",PublicSpace=>"Городское пространство"}}
}
#[derive(Clone,Serialize,Deserialize)]
#[serde(default)]
pub struct Graphic{
    tone:Option<[u8;3]>, opacity:u8, hatch:bool, dashed:bool, arrow:bool,
    rings:u8, hidden:bool, leader:bool, shift:[i16;2],
}
impl Default for Graphic{
    fn default()->Self{
        Self{tone:None,opacity:42,hatch:false,dashed:false,arrow:false,rings:3,hidden:false,leader:false,shift:[78,-42]}
    }
}
impl Graphic{
    fn controls(&mut self,ui:&mut egui::Ui,k:Kind){
        ui.horizontal_wrapped(|ui|{
            if ui.selectable_label(self.tone.is_none(),"Авто").clicked(){self.tone=None;}
            for rgb in [[53,44,213],[109,96,238],[232,18,165],[246,135,86],[255,215,42],[186,229,37],[94,145,44],[44,204,205],[132,178,244],[60,68,99]]{
                let c=Ink::from_rgb(rgb[0],rgb[1],rgb[2]);
                let (r,response)=ui.allocate_exact_size(egui::vec2(21.,21.),egui::Sense::click());
                ui.painter().circle_filled(r.center(),8.,c);
                if self.tone==Some(rgb){ui.painter().circle_stroke(r.center(),10.,egui::Stroke::new(1.5_f32,ui.visuals().text_color()));}
                if response.clicked(){self.tone=Some(rgb);}
            }
        });
        if k.area()&&k!=Settlement{
            ui.add(egui::Slider::new(&mut self.opacity,0..=100).text("Заливка, %"));
            ui.checkbox(&mut self.hatch,"Штриховка");
        }
        if k.point(){
            ui.add(egui::Slider::new(&mut self.rings,0..=5).text("Кольца центра"));
        }else{
            ui.checkbox(&mut self.dashed,"Пунктир");
            if !k.area(){ui.checkbox(&mut self.arrow,"Стрелка направления");}
        }
        ui.checkbox(&mut self.hidden,"Скрыть подпись");
        if !self.hidden{
            ui.checkbox(&mut self.leader,"Выноска");
            if self.leader{
                ui.add(egui::Slider::new(&mut self.shift[0],-300..=300).text("Сдвиг X"));
                ui.add(egui::Slider::new(&mut self.shift[1],-300..=300).text("Сдвиг Y"));
            }
        }
    }
}
fn hatch(p:&egui::Painter,points:&[egui::Pos2],unit:f32,ink:Ink){
    let rect=egui::Rect::from_points(points).intersect(p.clip_rect());
    if !rect.is_positive(){return}
    let mut y=rect.top()+rect.left();
    let end=rect.bottom()+rect.right();
    let step=(unit*11.).max((end-y)/300.);
    for _ in 0..301{
        if y>=end{break}
        let mut xs=vec![];
        for (i,a) in points.iter().enumerate(){
            let b=points[(i+1)%points.len()];
            let s=a.x+a.y;let e=b.x+b.y;
            if (s<=y)!=(e<=y){xs.push(a.x+(b.x-a.x)*(y-s)/(e-s));}
        }
        xs.sort_by(f32::total_cmp);
        for span in xs.chunks_exact(2){
            p.line_segment([egui::pos2(span[0],y-span[0]),egui::pos2(span[1],y-span[1])],egui::Stroke::new(0.8*unit,ink.gamma_multiply(0.65)));
        }
        y+=step;
    }
}
#[derive(Clone,Serialize,Deserialize)]
pub struct Feature{
    #[serde(default,skip_serializing_if="Option::is_none")] pub(crate) amenity:Option<super::amenity::AssetSpec>,
    #[serde(default="new_id")] pub id:u64,
    #[serde(default,skip_serializing_if="Option::is_none")] pub source:Option<ObjectSource>,
    #[serde(default)] pub card:catalog::Card,
    #[serde(default)] pub graphic:Graphic,
    #[serde(default)] pub note:String,
    pub points:Vec<Vec2>,pub kind:Kind,pub name:String,
    pub spec:ZoneSpec,pub width:f32,
    #[serde(default)] pub purpose:String,
    #[serde(default)] pub details:String,
    #[serde(default)] pub location:String,
    #[serde(default)] pub limits:String,
}
// Tessellating each skinny triangle as a stroked path creates unbounded
// antialiasing miters at acute corners. Share the original vertices instead.
pub(crate) fn fill_ring(p:&egui::Painter,pts:&[egui::Pos2],ink:Ink){
    if pts.len()<3||!pts.iter().all(|v|v.is_finite()){return}
    let xy:Vec<_>=pts.iter().flat_map(|q|[q.x as f64,q.y as f64]).collect();
    if let Ok(ix)=earcutr::earcut(&xy,&[],2){
        let mut mesh=egui::Mesh::default();
        for &v in pts{mesh.colored_vertex(v,ink);}
        mesh.indices.extend(ix.into_iter().map(|i|i as u32));
        p.add(egui::Shape::mesh(mesh));
    }
}
impl Feature{
    pub(crate) fn new(kind:Kind,points:Vec<Vec2>,name:String)->Self{
        Self{id:new_id(),source:None,amenity:None,kind,points,name,card:default(),graphic:Graphic{arrow:kind==Axis,dashed:matches!(kind,Greenway|Settlement),rings:if kind==Hub{3}else{0},..default()},note:String::new(),purpose:String::new(),details:String::new(),location:String::new(),limits:String::new(),width:20.,spec:default()}
    }
    pub fn valid(&self)->bool{
        if self.id==0||self.id==u64::MAX||self.source.as_ref().is_some_and(|s|!s.valid())||(self.kind==LegalZone&&!self.source.as_ref().is_some_and(ObjectSource::identified)){return false}
        if !match (&self.amenity,self.kind) {
            (Some(s),StreetFurniture)=>s.kind!=super::amenity::AssetKind::Paving && s.valid(),
            (Some(s),PublicSpace)=>s.kind==super::amenity::AssetKind::Paving && s.valid(),
            (None,StreetFurniture|PublicSpace)=>false,
            (None,_)=>true,
            _=>false,
        } {return false}
        if !self.card.class.is_empty()&&!self.card.get().is_some_and(|c|self.kind==if c.line{Linear}else{Facility}){return false}
        let p=&self.points;
        p.len()<=5000 && p.iter().all(|v|v.is_finite()&&v.abs().max_element()<5e7)&&
        (if self.kind.area(){valid(p)&&precision::simple_ring(p)}else if self.kind.point(){p.len()==1}else{p.len()>1&&p.windows(2).all(|x|x[0]!=x[1])})&&
        self.width>0.&&self.width<=5000.&&self.spec.height>0.&&self.spec.height<=1000.&&(0.0..=50.).contains(&self.spec.far)&&(0.0..=1.).contains(&self.spec.green)&&(0.0..=1.).contains(&self.spec.coverage)
    }
    fn attr(&self,key:&str)->Option<&str>{self.source.as_ref()?.attributes.get(key).map(String::as_str)}
    fn document_group(&self)->DocumentGroup{
        match self.attr("document_type"){
            Some(v) if v.eq_ignore_ascii_case("GP")||v=="ГП"=>DocumentGroup::Gp,
            Some(v) if v.eq_ignore_ascii_case("PZZ")||v=="ПЗЗ"=>DocumentGroup::Pzz,
            _=>DocumentGroup::Other,
        }
    }
    fn legal_group_key(&self)->Option<LegalGroupKey<'_>>{
        if self.kind!=LegalZone{return None}
        let attr=|k|self.attr(k).unwrap_or_default();let source_id=if attr("source_group_id").is_empty(){attr("source_feature_id")}else{attr("source_group_id")};let identity=self.source.as_ref().map(|s|(s.provider.as_str(),s.reference.as_str())).unwrap_or(("",""));
        Some((identity.0,identity.1,attr("document_type"),attr("document_number"),attr("map_sheet"),source_id,if self.rough_draft(){"rough_draft"}else{attr("confidence_tier")},if source_id.is_empty(){self.id}else{0}))
    }
    fn zone_group_label(&self)->String{let name=self.attr("zone_name").or_else(||self.attr("zone_class")).or_else(||self.attr("zone_code")).unwrap_or(&self.name);let doc=match self.document_group(){DocumentGroup::Gp=>"ГП",DocumentGroup::Pzz=>"ПЗЗ",DocumentGroup::Other=>"Документ"};format!("{doc} · {name}{}",if self.rough_draft(){" · ЧЕРНОВИК"}else{""})}
    fn rough_draft(&self)->bool{self.attr("confidence_tier")==Some("rough_draft")||self.attr("low_confidence").is_some_and(|v|v.eq_ignore_ascii_case("true")||v=="1")}
    fn raster_derived(&self)->bool{self.attr("geometry_origin")==Some("digitized_from_official_raster")}
    fn approximate(&self)->bool{self.raster_derived()||self.attr("geometry_accuracy")==Some("approximate_non_legal_coordinates")}
    fn legal_warning(&self,ui:&mut egui::Ui){
        if self.rough_draft(){ui.colored_label(ui.visuals().error_fg_color,"ЧЕРНОВИК НИЗКОЙ УВЕРЕННОСТИ. Ориентировочная геометрия; не использовать как подтверждённую зону.");}
        if self.attr("coverage_partial").is_some_and(|v|v.eq_ignore_ascii_case("true")||v=="1"){ui.small("Охват частичный: отсутствие зоны на карте не означает её отсутствие в документе.");}
        if self.raster_derived(){ui.colored_label(Ink::from_rgb(225,126,30),"Оцифровка растровой карты: приближённая геометрия, не официальные координаты границы.");}
        else if self.attr("geometry_origin")==Some("transformed_official_coordinate_table"){ui.colored_label(Ink::from_rgb(225,126,30),"Координатная таблица первичного документа: ориентировочное преобразование в координаты модели. Система координат/преобразование и актуальность требуют проверки.");}
        else if self.approximate(){ui.colored_label(Ink::from_rgb(225,126,30),"Приближённый контур; не официальные координаты границы.");}
        else{ui.small("Координатная точность и юридическая сила геометрии не подтверждаются редактором.");}
        for (k,label) in [("document_date","Дата документа"),("document_number","Номер документа"),("map_type","Тип карты"),("map_sheet","Лист"),("zone_code","Код зоны"),("zone_name","Наименование зоны"),("zone_class","Класс по исходной легенде"),("source_feature_id","Исходная геометрия"),("source_group_id","Код исходной группы"),("part_index","Часть"),("part_count","Частей у источника"),("control_points","Контрольные точки"),("rmse_m","RMSE, м"),("holdout_max_m","Максимальная ошибка контрольных точек, м"),("confidence_tier","Уровень уверенности"),("source_crs","Исходная CRS"),("document_revision","Редакция"),("accuracy_note","Примечание о точности")]{if let Some(v)=self.attr(k){ui.small(format!("{label}: {v}"));}}
        ui.small("Не создаёт застройку автоматически. Для юридических решений сверяйте действующий первичный документ и официальные координаты.");
    }
    pub fn apply(&self,z:&mut ZoneSpec){
        z.use_type=self.spec.use_type;z.height=self.spec.height;z.far=self.spec.far;
        z.green=self.spec.green;z.coverage=self.spec.coverage;
    }
    pub fn legend_title(&self)->&'static str{
        if let Some(s)=&self.amenity{return s.kind.label()}
        if let Some(c)=self.card.get(){c.title}else if self.kind==District{zone_title(self.spec.use_type)}else if self.kind==LegalZone&&self.rough_draft(){match self.document_group(){DocumentGroup::Gp=>"ГП · ЧЕРНОВИК",DocumentGroup::Pzz=>"ПЗЗ · ЧЕРНОВИК",DocumentGroup::Other=>"Документ · ЧЕРНОВИК"}}else if self.kind==LegalZone{match(self.document_group(),self.approximate()){
            (DocumentGroup::Gp,true)=>"ГП · приближённые контуры",(DocumentGroup::Pzz,true)=>"ПЗЗ · приближённые контуры",(DocumentGroup::Other,true)=>"Документ · приближённый контур",
            (DocumentGroup::Gp,false)=>"ГП · функциональная зона",(DocumentGroup::Pzz,false)=>"ПЗЗ · территориальная зона",_=>"Зона документа",
        }}else{self.kind.label()}
    }
    pub fn color(&self)->Ink{
        if let Some(s)=&self.amenity{let [r,g,b]=s.finish.rgb().map(|x|(x*255.).round() as u8);return Ink::from_rgb(r,g,b)}
        if let Some([r,g,b])=self.graphic.tone{return Ink::from_rgb(r,g,b)}
        if let Some(c)=self.card.get(){return c.color()}
        let c=match self.kind{
            Park=>[185,227,75],Water=>[120,181,244],Greenway=>[105,152,43],Stream=>[38,198,215],
            Settlement=>[242,126,104],Facility=>[230,15,164],Linear=>[115,103,179],Axis=>[223,14,172],Hub=>[47,40,198],
            District=>return use_color(self.spec.use_type),
            Forest=>[63,117,69],Farmland=>[210,180,102],LandCover=>[145,154,154],Protected=>[77,157,126],SettlementPoint=>[212,94,83],FacilityArea=>[230,15,164],TransportArea|TransportPoint|TransportLine=>[100,112,151],HeritageArea|HeritagePoint=>[171,100,54],StreetFurniture=>[119,89,50],PublicSpace=>[170,163,148],LegalZone=>match self.document_group(){DocumentGroup::Gp=>[197,80,224],DocumentGroup::Pzz=>[30,155,167],DocumentGroup::Other=>[133,104,181]},
        };Ink::from_rgb(c[0],c[1],c[2])
    }
}
fn use_color(u:LandUse)->Ink{
        let c=match u{
                LandUse::Residential=>[255,220,44],LandUse::Mixed=>[248,148,104],LandUse::Park=>[180,225,65],
                LandUse::Commercial=>[105,74,237],LandUse::Public=>[80,60,220],LandUse::Industrial=>[139,146,180],
        };Ink::from_rgb(c[0],c[1],c[2])
}
impl Feature{
    pub fn draw(&self,p:&egui::Painter,project:impl Fn(Vec2)->egui::Pos2,px:f32,unit:f32,selected:bool){self.draw_impl(p,project,px,unit,selected,None,true,true,true,true,None,false);}
    fn draw_impl(&self,p:&egui::Painter,project:impl Fn(Vec2)->egui::Pos2,px:f32,unit:f32,selected:bool,triangles:Option<&[u32]>,area_outline:bool,label:bool,fill_area:bool,hatch_area:bool,display_path:Option<&[Vec2]>,wide:bool){
        let color=self.color();
        let pts:Vec<_>=self.points.iter().copied().map(&project).collect();
        if pts.is_empty(){return}
        let line=|a,b,w,c|{p.line_segment([a,b],egui::Stroke::new(w,c));};
        let g=&self.graphic;
        let mut path=display_path.map(|v|v.iter().copied().map(&project).collect::<Vec<_>>()).unwrap_or_else(||pts.clone());
        if self.kind.area(){path.push(path[0]);}
        let stroke=|width:f32,ink:Ink,dash:bool|{
            if wide{display_lod::paint_stroke(p,&path,width,ink,dash,unit);return;}
            if dash{
                let total:f32=path.windows(2).map(|w|w[0].distance(w[1])).sum();
                let period=(9.*unit).max(total/1500.);
                let mut offset=0.;
                for seg in path.windows(2){
                    let length=seg[0].distance(seg[1]);
                    if length<=0.{continue}
                    let mut a= -offset;
                    while a<length {
                        let b=(a+period*0.49).min(length);
                        if b>0.{line(seg[0].lerp(seg[1],a.max(0.)/length),seg[0].lerp(seg[1],b/length),width,ink);}
                        a+=period;
                    }
                    offset=(offset+length)%period;
                }
            }else{
                for w in path.windows(2){line(w[0],w[1],width,ink);}
            }
        };
        if let Some(s)=self.amenity.as_ref().filter(|s|s.kind!=super::amenity::AssetKind::Paving && px*s.width.max(s.depth)>5.){
            let ring=s.footprint(self.points[0]).into_iter().map(&project).collect::<Vec<_>>();fill_ring(p,&ring,color);let mut path=ring;path.push(path[0]);p.add(egui::Shape::line(path,egui::Stroke::new(if selected{2.0_f32}else{0.8_f32},if selected{Ink::from_rgb(0,120,255)}else{Ink::from_gray(65)})));
        }else if wide&&!selected&&self.kind.point(){p.circle_filled(pts[0],4.0*unit,Ink::WHITE);p.circle_filled(pts[0],2.8*unit,color);}
        else if self.kind==Facility&&self.card.get().is_some(){
            for (r,ink) in [(13.,Ink::WHITE),(11.5,color)]{
                let polygon=(0..24).map(|i|pts[0]+egui::Vec2::angled(i as f32*std::f32::consts::TAU/24.)*r*unit).collect();
                p.add(egui::Shape::convex_polygon(polygon,ink,egui::Stroke::NONE));
            }
            self.card.get().unwrap().icon(p,pts[0],unit*0.88,Ink::WHITE);
        }else if self.kind==Settlement{
            stroke(4.*unit,Ink::WHITE,false);
            stroke(1.8*unit,color,g.dashed);
        }else if self.kind.area(){
            let alpha=(g.opacity.min(100) as f32)*0.01;
            let ink=Ink::from_rgba_unmultiplied(color.r(),color.g(),color.b(),(255.*alpha) as u8);
            if fill_area{if let Some(ix)=triangles{let mut mesh=egui::Mesh::default();for &v in &pts{mesh.colored_vertex(v,ink);}mesh.indices.extend_from_slice(ix);p.add(egui::Shape::mesh(mesh));}else{fill_ring(p,&pts,ink);}}
            if g.hatch&&hatch_area{hatch(p,&pts,unit,color);}
            if area_outline{stroke(1.4*unit,color,g.dashed||(self.kind==LegalZone&&(self.approximate()||self.rough_draft())));}
        }else if self.kind.point(){
            let at=pts[0];
            for i in 0..g.rings.min(5){
                let r=(10.+4.5*i as f32)*unit;
                for j in 0..48{
                    let v=|n:i32|at+egui::Vec2::angled(n as f32*std::f32::consts::TAU/48.)*r;
                    line(v(j),v(j+1),unit*1.1,color);
                }
            }
            for (r,c) in [(7.,Ink::WHITE),(5.5,color)]{
                let ring=(0..24).map(|i|at+egui::Vec2::angled(i as f32*std::f32::consts::TAU/24.)*r*unit).collect();
                p.add(egui::Shape::convex_polygon(ring,c,egui::Stroke::NONE));
            }
            if self.kind==Facility{
                for v in [egui::vec2(3.*unit,0.),egui::vec2(0.,3.*unit)]{line(at-v,at+v,1.5*unit,Ink::WHITE);}
            }
        }else{
            let width=(self.width*px).clamp(2.6*unit,12.*unit);
            stroke(width+2.*unit,Ink::WHITE,false);
            stroke(width,color,g.dashed);
            if let Some(c)=self.card.get(){
                if c.symbol=="rail"{
                    let mut phase=0.;
                    let spacing=(path.windows(2).map(|w|w[0].distance(w[1])).sum::<f32>()/1200.).max(9.*unit);
                    for pair in path.windows(2){
                        let d=pair[1]-pair[0];let len=d.length();if len<0.01{continue}
                        let normal=egui::vec2(-d.y,d.x)/len*(width*0.5+unit*2.5);
                        while phase<len{
                            let m=pair[0]+d*(phase/len);
                            line(m-normal,m+normal,unit*1.6,color);phase+=spacing;
                        }
                        phase-=len;
                    }
                }
                let mid=path.windows(2).max_by(|a,b|a[0].distance(a[1]).total_cmp(&b[0].distance(b[1]))).unwrap();
                if mid[0].distance(mid[1])>55.*unit{
                    let q=mid[0].lerp(mid[1],0.35);
                    p.rect_filled(egui::Rect::from_center_size(q,egui::vec2(19.,19.)*unit),0.,Ink::WHITE);
                    c.icon(p,q,0.84*unit,color);
                }
            }
            if g.arrow&&pts.len()>1{
                let q=pts[pts.len()-1];
                let d=(q-pts[pts.len()-2]).normalized()*width.max(unit*5.)*2.6;
                let side=egui::vec2(-d.y,d.x)*0.49;
                p.add(egui::Shape::convex_polygon(vec![q+d*0.3,q-d+side,q-d-side],color,egui::Stroke::NONE));
            }
        }
        if selected {
            let focus=Ink::from_rgb(50,56,184);
            if !self.kind.point() {
                let mut path=pts.clone();
                if self.kind.area(){path.push(pts[0]);}
                p.add(egui::Shape::line(path.clone(),egui::Stroke::new(4.5*unit,Ink::WHITE)));
                p.add(egui::Shape::line(path,egui::Stroke::new(2.*unit,focus)));
            }
            for &q in &pts {
                p.circle_filled(q,4.5*unit,focus);
                p.circle_filled(q,2.8*unit,Ink::WHITE);
            }
        }
        let osm=self.details.starts_with("© OpenStreetMap contributors");
        let generic=osm&&matches!(self.name.as_str(),"Озеленение"|"Водоток"|"Водоём");
        if label&&!g.hidden&&!self.name.is_empty()&&(selected||g.leader||!generic){
            let base=egui::Rect::from_points(&pts).center();
            let q=if g.leader{
                let target=base+egui::vec2(g.shift[0] as f32,g.shift[1] as f32)*unit;
                let elbow=egui::pos2(target.x,base.y);
                line(base,elbow,1.3*unit,color);
                line(elbow,target,1.3*unit,color);
                target
            }else{base-egui::vec2(0.,if self.kind.point(){(17.+4.5*g.rings.min(5) as f32)*unit}else{0.})};
            let font=egui::FontId::proportional(11.*unit);
            let galley=p.layout_no_wrap(self.name.clone(),font,Ink::from_rgb(39,39,82));
            let box_rect=egui::Rect::from_center_size(q,galley.size()+egui::vec2(9.,4.)*unit);
            if g.leader{p.rect_filled(box_rect.expand(unit),0.,color);}
            p.rect_filled(box_rect,0.,Ink::WHITE);
            p.galley(q-galley.size()*0.5,galley,Ink::BLACK);
        }
    }
}
pub fn parent<'a>(features:&'a[Feature],ring:&[Vec2])->Option<&'a Feature>{
    let shape=poly(ring);
    features.iter().filter(|x|x.kind==District&&poly(&x.points).contains(&shape))
        .min_by(|a,b|poly(&a.points).unsigned_area().total_cmp(&poly(&b.points).unsigned_area()))
}
#[derive(Clone, Copy, Default, PartialEq)]
enum ShapeMode { #[default] Trace, Box, Nodes, Brush, Oval, Curve }
#[derive(Clone, Copy, Default, PartialEq)]
enum Edit { #[default] New, Add, Cut }

#[derive(Default)]
pub struct Panel {
    pub open: bool,
    kind: Kind, draw: bool, draft: Vec<Vec2>, pub(crate) selected: Option<usize>,
    path: String, local: bool, message: String, as_zone: bool,
    mode: ShapeMode, edit: Edit, cursor: Option<Vec2>, drag: Option<usize>,
    class:&'static str,query:String,filter_kind:usize,
    pub wash:u8, radius:f32, split:bool, moving:bool, anchor:Option<Vec2>,
    loose: bool, fine: bool, filter: String, usage: LandUse, source: ObjectSource, source_for:Option<u64>,
    spatial:render_cache::SpatialIndex,
    inventory:InventoryCache,
}
#[derive(Default)]
struct InventoryCache {
    key:Option<(u64,LegalLayers,String)>, rows:Vec<InventoryRow>,
    context_count:usize,group_count:usize,fragment_count:usize,draft_count:usize,
    groups:Vec<Vec<usize>>,group_lookup:Vec<Option<usize>>,
}
struct InventoryRow {i:usize,label:String,group:Option<usize>}
impl InventoryCache {
    fn ensure(&mut self,items:&[Feature],revision:u64,layers:LegalLayers,query:&str){
        let query=query.trim().to_lowercase();if self.key.as_ref().is_some_and(|(r,l,q)|*r==revision&&*l==layers&&q==&query){return}
        self.rows.clear();self.groups.clear();self.group_lookup=vec![None;items.len()];self.draft_count=0;
        let mut legal:std::collections::BTreeMap<LegalGroupKey<'_>,Vec<usize>>=Default::default();let mut context=vec![];
        for (i,x) in items.iter().enumerate(){if x.kind==LegalZone&&x.rough_draft(){self.draft_count+=1;}if !layers.visible(x){continue}if let Some(key)=x.legal_group_key(){legal.entry(key).or_default().push(i);}else{context.push(i);}}
        self.context_count=context.len();self.group_count=legal.len();self.fragment_count=legal.values().map(Vec::len).sum();
        for (key,mut parts) in legal{let x=&items[parts[0]];let title=x.zone_group_label();let row=InventoryRow{i:parts[0],label:format!("{title} · {} фрагм.",parts.len()),group:Some(self.groups.len())};
            let matched=query.is_empty()||title.to_lowercase().contains(&query)||parts.iter().any(|&i|items[i].name.to_lowercase().contains(&query)||items[i].attr("source_feature_id").is_some_and(|id|id.to_lowercase().contains(&query)))||key.5.to_lowercase().contains(&query);
            for &i in &parts{self.group_lookup[i]=row.group;}parts.sort_by_key(|&j|items[j].attr("part_index").and_then(|v|v.parse::<usize>().ok()).unwrap_or(usize::MAX));self.groups.push(parts);if matched{self.rows.push(row);}
        }
        for i in context{let x=&items[i];let label=if x.name.trim().is_empty(){format!("{} {}",x.kind.label(),i+1)}else{x.name.clone()};if label.to_lowercase().contains(&query){self.rows.push(InventoryRow{i,label,group:None});}}
        self.key=Some((revision,layers,query));
    }
}
pub(crate) fn zone_title(u: LandUse) -> &'static str {
    match u {
        LandUse::Residential => "Жилая зона",
        LandUse::Commercial => "Общественно-деловая зона",
        LandUse::Industrial => "Производственная зона",
        LandUse::Park => "Зона рекреационного назначения",
        LandUse::Mixed => "Смешанная жилая зона",
        LandUse::Public => "Зона общественных объектов",
    }
}
const USES: [LandUse;6] = [LandUse::Residential,LandUse::Mixed,LandUse::Commercial,
    LandUse::Public,LandUse::Industrial,LandUse::Park];

fn segment(p:Vec2, a:Vec2, b:Vec2)->Vec2 {
    let v=b-a;
    a+v*((p-a).dot(v)/v.length_squared().max(1e-12)).clamp(0.,1.)
}
fn edge(x:&Feature,p:Vec2)->Option<(usize,Vec2)> {
    let n=x.points.len();
    (0..if x.kind.area(){n}else{n.saturating_sub(1)})
        .map(|j|(j,segment(p,x.points[j],x.points[(j+1)%n])))
        .min_by(|a,b|a.1.distance_squared(p).total_cmp(&b.1.distance_squared(p)))
}
fn nearest(x:&Feature,p:Vec2,r:f32)->Option<usize>{
    x.points.iter().enumerate().filter(|(_,q)|q.distance(p)<=r)
        .min_by(|a,b|a.1.distance_squared(p).total_cmp(&b.1.distance_squared(p))).map(|(i,_)|i)
}
fn pick_visible(items:&[Feature],p:Vec2,r:f32,filter:LegalLayers)->Option<usize>{
    items.iter().rposition(|x| filter.visible(x)&&((x.kind.point() && x.points[0].distance(p)<=r*1.5)
        || edge(x,p).is_some_and(|(_,q)|q.distance(p)<=r)))
        .or_else(||items.iter().enumerate().filter(|(_,x)|filter.visible(x)&&x.kind.area()&&poly(&x.points).contains(&geo::Point::new(p.x as f64,p.y as f64)))
            .min_by(|(_,a),(_,b)|poly(&a.points).unsigned_area().total_cmp(&poly(&b.points).unsigned_area())).map(|(i,_)|i))
}
#[cfg(test)]
fn pick(items:&[Feature],p:Vec2,r:f32)->Option<usize>{pick_visible(items,p,r,LegalLayers::default())}
/// Result of editing one genuine native document fragment in a disposable diagnostic copy.
pub(crate) struct LegalEditEvidence{pub report:Value,id:u64,points:Vec<Vec2>,source:Option<ObjectSource>,layers:LegalLayers}
impl Planning{
    pub(crate) fn legal_diagnostic_edit(&mut self)->Result<Option<LegalEditEvidence>,String>{
        use geo::InteriorPoint;
        if !self.districts.iter().any(|f|f.kind==LegalZone){return Ok(None)}
        let filter=|g,rough|LegalLayers{gp:g==DocumentGroup::Gp,pzz:g==DocumentGroup::Pzz,other:g==DocumentGroup::Other,context:false,rough_draft:rough};
        let point=|x:&Feature|poly(&x.points).interior_point().map(|p|Vec2::new(p.x() as f32,p.y() as f32));
        let mut selected=vec![];let mut layer_report=serde_json::Map::new();layer_report.insert("rough_fragments_visible_on_open".into(),json!(self.districts.iter().filter(|x|x.kind==LegalZone&&x.rough_draft()&&self.legal_layers.visible(x)).count()));
        for (g,label) in [(DocumentGroup::Gp,"gp_pick"),(DocumentGroup::Pzz,"pzz_pick"),(DocumentGroup::Other,"other_pick")]{
            let candidate=self.districts.iter().filter(|x|x.kind==LegalZone&&x.document_group()==g&&!x.rough_draft()).max_by(|a,b|poly(&a.points).unsigned_area().total_cmp(&poly(&b.points).unsigned_area()));
            if let Some(x)=candidate{let p=point(x).ok_or("Нет внутренней точки документа")?;let active=filter(g,false);let i=pick_visible(&self.districts,p,0.01,active).ok_or("Видимая зона документа не выбрана")?;if !active.visible(&self.districts[i])||self.districts[i].document_group()!=g{return Err("Выбран скрытый или чужой документ".into())}selected.push((i,active));layer_report.insert(label.into(),Value::Bool(true));}
            else{layer_report.insert(label.into(),Value::Null);}
        }
        if let Some((i,x))=self.districts.iter().enumerate().filter(|(_,x)|x.kind==LegalZone&&x.rough_draft()).max_by(|(_,a),(_,b)|poly(&a.points).unsigned_area().total_cmp(&poly(&b.points).unsigned_area())){
            let p=point(x).ok_or("Нет внутренней точки черновика")?;let g=x.document_group();let off=filter(g,false);let on=filter(g,true);
            if LegalLayers::default().visible(x)||off.visible(x)||!on.visible(x)||pick_visible(&self.districts,p,0.01,off).is_some_and(|j|self.districts[j].rough_draft())||pick_visible(std::slice::from_ref(x),p,0.01,on)!=Some(0){return Err("Черновой слой не изолируется выбором".into())}
            layer_report.insert("rough_hidden_default".into(),Value::Bool(true));layer_report.insert("rough_pick_when_enabled".into(),Value::Bool(true));selected.push((i,on));
        }else{layer_report.insert("rough_hidden_default".into(),Value::Null);layer_report.insert("rough_pick_when_enabled".into(),Value::Null);}
        // Move only a copy of one actual visible fragment, never the source file or
        // the entire legal feature group. Save/undo/redo checks this exact source/ID.
        for (i,layers) in selected {
            let x=&mut self.districts[i];let id=x.id;let source=x.source.clone();let points=x.points.iter().map(|p|*p+Vec2::splat(1.)).collect::<Vec<_>>();
            if set_points(x,points.clone()).is_err(){continue}
            if x.id!=id||x.source!=source{return Err("Правка изменила код или первичный источник зоны".into())}
            self.legal_layers=layers;self.district_ui.selected=Some(i);self.dirty=true;
            layer_report.insert("legal_fragment_edit".into(),Value::Bool(true));layer_report.insert("legal_source_preserved".into(),Value::Bool(true));
            return Ok(Some(LegalEditEvidence{report:Value::Object(layer_report),id,points,source,layers}))
        }
        Err("Не найден редактируемый контур документа".into())
    }
    pub(crate) fn legal_diagnostic_state(&self,e:&LegalEditEvidence)->bool{self.legal_layers==e.layers&&self.districts.iter().any(|x|x.id==e.id&&x.points==e.points&&x.source==e.source)}
    /// New sourced coordinate-table objects use the normal native pick + geometry edit.
    /// Mutate only the supplied in-memory QA copy; call project history/save-reopen afterwards.
    pub(crate) fn coordinate_table_diagnostic(&mut self)->Result<(Vec<(u64,Vec<Vec2>,Option<ObjectSource>,String)>,usize),String>{
        use geo::InteriorPoint;
        let mut groups=std::collections::BTreeSet::new();let mut evidence=vec![];
        for f in &mut self.districts{
            if f.kind!=LegalZone||f.attr("geometry_origin")!=Some("transformed_official_coordinate_table"){continue;}
            if !f.rough_draft()||!f.approximate()||LegalLayers::default().visible(f){return Err("Непроверенная координатная таблица должна быть hidden draft".into())}
            if let Some(key)=f.legal_group_key(){groups.insert(format!("{key:?}"));}
            let p=poly(&f.points).interior_point().map(|p|Vec2::new(p.x()as f32,p.y()as f32)).ok_or("Нет внутренней точки")?;
            let on=LegalLayers{rough_draft:true,..Default::default()};
            if pick_visible(std::slice::from_ref(f),p,0.01,on)!=Some(0){return Err("Контур из таблицы не выбирается".into())}
            let id=f.id;let source=f.source.clone();let points=f.points.iter().map(|p|*p+Vec2::splat(1.)).collect::<Vec<_>>();
            set_points(f,points.clone())?;f.note.push_str(" · QA — только временная правка");
            if f.source!=source||f.id!=id||!f.valid(){return Err("Не сохранена геометрия/источник".into())}
            evidence.push((id,points,source,f.note.clone()));
        }
        Ok((evidence,groups.len()))
    }
    pub(crate) fn coordinate_table_diagnostic_state(&self,e:&[(u64,Vec<Vec2>,Option<ObjectSource>,String)])->bool{
        e.iter().all(|(id,points,source,note)|self.districts.iter().any(|x|x.id==*id&&x.points==*points&&x.source==*source&&x.note==*note))
    }

}
fn simplify_trace(v:&mut Vec<Vec2>,eps:f32){
    if v.len()<3{return}
    let mut keep=vec![false;v.len()];
    let last=v.len()-1;
    keep[0]=true;keep[last]=true;
    let mut ranges=vec![(0,last)];
    while let Some((a,b))=ranges.pop(){
        let mut worst=eps*eps;
        let mut split=a;
        for i in a+1..b {
            let d=v[i].distance_squared(segment(v[i],v[a],v[b]));
            if d>worst {worst=d;split=i;}
        }
        if split!=a {keep[split]=true;ranges.extend([(a,split),(split,b)]);}
    }
    let mut flags=keep.into_iter();
    v.retain(|_|flags.next().unwrap());
}
fn smooth(v:&[Vec2],closed:bool)->Vec<Vec2>{
    let mut out=vec![];
    if !closed{out.push(v[0]);}
    for i in 0..if closed{v.len()}else{v.len()-1}{
        let (a,b)=(v[i],v[(i+1)%v.len()]);
        out.extend([a.lerp(b,0.25),a.lerp(b,0.75)]);
    }
    if !closed{out.push(*v.last().unwrap());}
    out
}
fn ellipse(a:Vec2,b:Vec2)->Vec<Vec2>{
    let c=(a+b)*0.5;
    (0..48).map(|i|c+Vec2::from_angle(std::f32::consts::TAU*i as f32/48.)*(b-c)).collect()
}
// Each segment sweeps a disk. Balanced unions keep the cost bounded on long strokes.
fn brushed(path:&[Vec2],r:f32)->Result<Vec<Vec2>,String>{
    if path.is_empty()||path.len()>768{return Err("Разбейте длинный мазок на несколько коротких".into());}
    let mut parts=Vec::new();
    for j in 0..path.len().saturating_sub(1).max(1){
        let a=path[j];let b=path[(j+1).min(path.len()-1)];
        let pts=(0..20).flat_map(|i|{
            let d=Vec2::from_angle(std::f32::consts::TAU*i as f32/20.)*r;
            [a+d,b+d]
        }).collect::<Vec<_>>();
        parts.push(MultiPolygon(vec![poly(&pts).convex_hull()]));
    }
    while parts.len()>1{
        parts=parts.chunks(2).map(|w|if w.len()==2{w[0].union(&w[1])}else{w[0].clone()}).collect();
    }
    if parts[0].0.len()!=1||!parts[0].0[0].interiors().is_empty(){return Err("Проведите кисть без замкнутых петель".into());}
    Ok(ring_points(parts[0].0[0].exterior()))
}
fn divide(items:&mut Vec<Feature>,i:usize,a:Vec2,b:Vec2)->Result<(),String>{
    let src=&items[i];
    let span=src.points.iter().map(|p|p.distance(a)).fold(0.,f32::max);
    if a.distance(b)<0.1{return Err("Проведите линию раздела".into())}
    let u=(b-a).normalize()*(span*2.+10.);
    let side=poly(&[a-u,a+u,a+u+u.perp(),a-u+u.perp()]);
    let region=poly(&src.points);
    let mut out=vec![];
    for half in [region.intersection(&side),region.difference(&side)]{
        if half.0.is_empty(){return Err("Линия должна пересечь объект".into())}
        for p in half.0{
            if !p.interiors().is_empty(){return Err("Получился контур с отверстием".into())}
            let mut x=src.clone();
            set_points(&mut x,ring_points(p.exterior()))?;
            if !out.is_empty(){x.id=new_id();x.name=format!("{} · {}",x.name,out.len()+1);}
            out.push(x);
        }
    }
    items[i]=out.remove(0);items.extend(out);Ok(())
}
fn set_points(x:&mut Feature,points:Vec<Vec2>)->Result<(),String>{
    let old=std::mem::replace(&mut x.points,points);
    if x.valid(){Ok(())}else{
        x.points=old;
        Err("Проверьте контур. Исключите пересечения и совпадающие вершины. Минимальная площадь 4 м².".into())
    }
}
impl Panel {
    fn reset(&mut self){
        self.draft.clear();self.drag=None;self.anchor=None;self.split=false;self.moving=false;self.cursor=None;self.draw=false;
        self.edit=Edit::New;self.message.clear();
    }
    pub fn close(&mut self){self.reset();self.open=false;}
    fn start(&mut self,k:Kind,op:Edit){
        self.reset();self.class="";self.draw=true;self.kind=k;self.edit=op;
        if op==Edit::New {self.selected=None;self.source=ObjectSource::default();}
        if !k.area() && matches!(self.mode,ShapeMode::Box|ShapeMode::Brush|ShapeMode::Oval) {self.mode=ShapeMode::Trace;}
    }
    fn finish(&mut self,items:&mut Vec<Feature>)->Result<(),String>{
        let mut points=std::mem::take(&mut self.draft);
        let control=(self.mode==ShapeMode::Curve).then(||points.clone());
        if !self.kind.point() && self.mode==ShapeMode::Brush{points=brushed(&points,self.radius.max(3.))?;}
        if !self.kind.point() && self.mode==ShapeMode::Curve && points.len()>=(if self.kind.area(){3}else{2}){
            points=smooth(&smooth(&points,self.kind.area()),self.kind.area());
        }
        if self.kind.area()&&points.len()>1&&points.first()==points.last(){points.pop();}
        let title=if self.kind==District{zone_title(self.usage)}else{self.kind.label()};
        let mut x=Feature::new(self.kind,points,format!("{title} {}",items.len()+1));
        if let Some(c)=catalog::LIST.iter().find(|c|c.id==self.class){
            c.assign(&mut x);x.name=format!("{} {}",c.title,items.len()+1);
        }
        if x.kind==District{x.spec=ZoneSpec::preset(self.usage);}
        if x.kind==LegalZone {x.source=if self.edit==Edit::New{let mut source=self.source.clone();source.attributes.entry("geometry_origin".into()).or_insert_with(||"manual_trace_unverified".into());source.attributes.entry("geometry_accuracy".into()).or_insert_with(||"approximate_non_legal_coordinates".into());Some(source)}else{self.selected.and_then(|i|items.get(i)).and_then(|f|f.source.clone())};if !x.source.as_ref().is_some_and(ObjectSource::identified){self.draft=x.points;return Err("Укажите название документа и точную ссылку/реквизиты источника".into())}}
        if !x.valid(){
            if self.mode==ShapeMode::Nodes{self.draft=x.points;}else if let Some(v)=control{self.draft=v;}
            return Err("Проверьте число точек и самопересечения. Минимальная площадь 4 м².".into());
        }
        if self.edit==Edit::New{
            self.filter.clear();
            self.selected=Some(items.len());items.push(x);
        }else{
            let target=self.selected.and_then(|i|items.get_mut(i)).ok_or("Выберите зону")?;
            let a=poly(&target.points);let b=poly(&x.points);
            if a.intersection(&b).unsigned_area()==0.{return Err("Захватите часть выбранной зоны".into());}
            let shape=if self.edit==Edit::Add{a.union(&b)}else{a.difference(&b)};
            if shape.0.len()!=1||!shape.0[0].interiors().is_empty(){
                return Err("Проведите контур через границу. Должна остаться одна область без отверстий.".into());
            }
            set_points(target,ring_points(shape.0[0].exterior()))?;
        }
        self.reset();Ok(())
    }
    fn commit(&mut self,items:&mut Vec<Feature>)->bool{
        match self.finish(items){Ok(())=>true,Err(e)=>{self.message=e;false}}
    }
    fn sample(&mut self,p:Vec2,unit:f32){
        let Some(&a)=self.draft.first() else{return};
        if self.mode==ShapeMode::Box{
            self.draft=vec![a,Vec2::new(p.x,a.y),p,Vec2::new(a.x,p.y)];
        }else if self.draft.len()<5000 && self.draft.last().unwrap().distance(p)>=unit*2.{
            self.draft.push(p);
        }
    }
}
pub(crate) fn decode(data:&str,origin:Option<[f64;2]>,local:bool)->Result<Vec<Feature>,String>{
    let doc:Value=serde_json::from_str(data).map_err(|e|e.to_string())?;
    let read=|v:&Value|->Result<Vec2,String>{
        let x=v[0].as_f64().ok_or("Нет X")?;let y=v[1].as_f64().ok_or("Нет Y")?;
        if local{return Ok(Vec2::new(x as f32,y as f32))}
        let [lat,lon]=origin.ok_or("Задайте начало координат или выберите локальные метры")?;
        if x.abs()>180.||y.abs()>90.{return Err("Нужны долгота и широта WGS84".into())}
        Ok(Vec2::new(((x-lon)*111320.*lat.to_radians().cos()) as f32,((lat-y)*111132.) as f32))
    };
    let mut result=vec![];
    let entries=doc["features"].as_array().map(Vec::as_slice).unwrap_or(std::slice::from_ref(&doc));
    for f in entries{
        let g=if f["geometry"].is_object(){&f["geometry"]}else{f};
        let props=&f["properties"];
        let typ=g["type"].as_str().ok_or("Нет типа геометрии")?;
        let parts=match typ{
            "MultiPolygon"|"MultiLineString"=>g["coordinates"].as_array().ok_or("Нет частей")?.as_slice(),
            "Point"|"Polygon"|"LineString"=>std::slice::from_ref(&g["coordinates"]),
            _=>return Err(format!("Геометрия не поддерживается — {typ}")),
        };
        for part in parts{
            let (mut pts,base)=if typ=="Point"{(vec![read(part)?],Hub)}else{
                let area=typ.ends_with("Polygon");
                if area&&part.as_array().map(Vec::len)!=Some(1){return Err("Разделите полигоны с отверстиями перед импортом".into())}
                let coords=if area{&part[0]}else{part};
                let mut pts=coords.as_array().ok_or("Нет координат")?.iter().map(read).collect::<Result<Vec<_>,_>>()?;
                if area&&pts.first()==pts.last(){pts.pop();}
                (pts,if area{District}else{Greenway})
            };
            pts.dedup();
            let kind=if props["ut_kind"].is_null(){base}else{serde_json::from_value(props["ut_kind"].clone()).map_err(|e|e.to_string())?};
            if kind.area()!=base.area()||(kind.point())!=(base.point()){return Err("Тип геометрии не совпадает".into())}
            let mut item=Feature::new(kind,pts,props["name"].as_str().unwrap_or(kind.label()).into());
            if !props["ut_source"].is_null(){item.source=Some(serde_json::from_value(props["ut_source"].clone()).map_err(|e|e.to_string())?);}
            if !props["ut_card"].is_null(){item.card=serde_json::from_value(props["ut_card"].clone()).map_err(|e|e.to_string())?;}
            if !props["ut_graphic"].is_null(){item.graphic=serde_json::from_value(props["ut_graphic"].clone()).map_err(|e|e.to_string())?;}
            for (key,field) in [("ut_note",&mut item.note),("purpose",&mut item.purpose),("details",&mut item.details),("location",&mut item.location),("limits",&mut item.limits)]{
                *field=props[key].as_str().unwrap_or_default().into();
            }
            if let Some(v)=props["use"].as_str(){
                let land=serde_json::from_value(json!(v)).map_err(|e|e.to_string())?;
                item.spec=ZoneSpec::preset(land);
            }
            for (name,target) in [("far",&mut item.spec.far),("height",&mut item.spec.height),("green",&mut item.spec.green),("coverage",&mut item.spec.coverage),("width",&mut item.width)]{
                if let Some(v)=props[name].as_f64(){*target=v as f32;}
            }
            if !item.valid(){return Err(format!("Ошибка геометрии или параметров · {}",item.name))}
            result.push(item);
        }
    }
    if result.is_empty(){return Err("Нет данных для импорта".into())}
    Ok(result)
}
fn encode(items:&[Feature],origin:Option<[f64;2]>,local:bool)->Result<String,String>{
    if !local&&origin.is_none(){return Err("Нет начала координат".into())}
    let mut features=vec![];
    for x in items{
        let mut pts:Vec<_>=x.points.iter().map(|q|{
            if local{return json!([q.x,q.y])}
            let [lat,lon]=origin.unwrap();
            json!([lon+q.x as f64/(111320.*lat.to_radians().cos()),lat-q.y as f64/111132.])
        }).collect();
        let (typ,coords)=if x.kind.area(){pts.push(pts[0].clone());("Polygon",json!([pts]))}else if x.kind.point(){("Point",pts[0].clone())}else{("LineString",json!(pts))};
        features.push(json!({"type":"Feature","properties":{"name":x.name,"ut_kind":x.kind,"ut_source":x.source,"ut_card":x.card,"ut_note":x.note,"ut_graphic":x.graphic,"purpose":x.purpose,"details":x.details,"location":x.location,"limits":x.limits,"use":x.spec.use_type,"far":x.spec.far,"height":x.spec.height,"green":x.spec.green,"coverage":x.spec.coverage,"width":x.width},"geometry":{"type":typ,"coordinates":coords}}));
    }
    Ok(json!({"type":"FeatureCollection","features":features}).to_string())
}

impl Planning{
    pub(crate) fn remove_district_id(&mut self,id:u64)->bool{if let Some(i)=self.districts.iter().position(|x|x.id==id){self.districts.remove(i);if let Some(j)=self.district_ui.selected{if j==i{self.district_ui.selected=None;self.district_ui.reset();}else if j>i{self.district_ui.selected=Some(j-1);}}self.district_revision=new_id();self.wiki_ui.loaded=false;true}else{false}}
    pub(crate) fn create_wiki_diagnostic_forest(&mut self)->Result<u64,String>{let mut panel=Panel::default();panel.start(Forest,Edit::New);panel.mode=ShapeMode::Nodes;panel.draft=vec![Vec2::ZERO,Vec2::X*20.,Vec2::splat(20.),Vec2::Y*20.];panel.finish(&mut self.districts)?;let x=self.districts.last_mut().ok_or("Нет нового леса")?;x.name="QA temporary native forest".into();let old_id=x.id;let moved=x.points.iter().map(|p|*p+Vec2::new(10.,10.)).collect();set_points(x,moved)?;if x.id!=old_id||!x.valid(){return Err("Правка леса потеряла ID".into())}self.district_revision=new_id();self.wiki_ui.loaded=false;Ok(old_id)}
    pub fn locate_note(&mut self,i:usize,orbit:&mut Orbit){
        if let Some(x)=self.districts.get(i){
            self.district_ui.reset();self.district_ui.selected=Some(i);self.district_ui.filter.clear();
            let lo=x.points.iter().copied().reduce(Vec2::min).unwrap();
            let hi=x.points.iter().copied().reduce(Vec2::max).unwrap();
            orbit.target.x=(lo.x+hi.x)*0.5;orbit.target.z=(lo.y+hi.y)*0.5;orbit.distance=((hi-lo).max_element()*2.2).max(200.);
        }
    }
    pub fn district_input(&mut self,ctx:&egui::Context,o:&Orbit){
        let filter=self.legal_layers;let t=&mut self.district_ui;
        // Only successful native mutations invalidate the geometry and Wiki caches.
        let previous_revision=self.district_revision;let revision=&mut self.district_revision;let loaded=&mut self.wiki_ui.loaded;
        let mut changed=||{*revision=new_id();*loaded=false;};
        let items=&mut self.districts;
        if t.selected.is_some_and(|i|items.get(i).is_none_or(|x|!filter.visible(x))){t.selected=None;t.reset();}
        if ctx.wants_keyboard_input(){return}
        let (esc,enter,back,pos,press,down,release,double,shift)=ctx.input(|i|(
            i.key_pressed(egui::Key::Escape),i.key_pressed(egui::Key::Enter),
            i.key_pressed(egui::Key::Backspace),i.pointer.interact_pos(),
            i.pointer.primary_pressed(),i.pointer.primary_down(),i.pointer.primary_released(),
            i.pointer.button_double_clicked(egui::PointerButton::Primary),i.modifiers.shift));
        if esc {t.reset();return}
        if t.drag.is_some() && !down && !release {t.drag=None;t.draft.clear();return}
        if t.draw&&matches!(t.mode,ShapeMode::Nodes|ShapeMode::Curve){
            if back{t.draft.pop();}
            if enter{if t.commit(items){changed();}return}
        }
        let Some(q)=pos.filter(|_|!ctx.is_pointer_over_area()) else{
            t.cursor=None;
            if !down && (t.drag.is_some()||t.mode!=ShapeMode::Nodes){
                t.draft.clear();t.drag=None;t.anchor=None;
            }
            return
        };
        let unit=o.distance*0.83/ctx.screen_rect().height();
        let delta=q-ctx.screen_rect().center();
        let raw=o.target.xz()+Vec2::new(delta.x,delta.y)*unit;
        let mut p=raw;
        let r=unit*9.;
        if !t.loose && (t.draw||t.drag.is_some()) && (t.mode!=ShapeMode::Trace||t.draft.is_empty()||t.drag.is_some()){
            t.spatial.ensure(items,previous_revision);
            p=t.spatial.snap(items,raw,r,filter,t.selected.filter(|_|t.drag.is_some()));
        }
        t.cursor=Some(p);
        if t.split||t.moving {
            let Some(i)=t.selected.filter(|i|*i<items.len()) else{t.reset();return};
            ctx.set_cursor_icon(if t.moving{egui::CursorIcon::Move}else{egui::CursorIcon::Crosshair});
            if press{t.anchor=Some(raw);}
            if let Some(a)=t.anchor{
                t.draft=if t.split{vec![a,raw]}else{items[i].points.iter().map(|v|*v+(raw-a)).collect()};
                if release||!down{
                    let result=if t.split{divide(items,i,a,raw).map(|_|true)}else{let points=std::mem::take(&mut t.draft);let different=points!=items[i].points;if different{set_points(&mut items[i],points).map(|_|true)}else{Ok(false)}};
                    if result.as_ref().is_ok_and(|v|*v){changed();}t.reset();t.message=result.err().unwrap_or_default();
                }
            }
            return
        }
        if t.draw{
            ctx.set_cursor_icon(egui::CursorIcon::Crosshair);
            if t.kind.point(){
                if press{t.draft=vec![p];if t.commit(items){changed();}}
            }else if matches!(t.mode,ShapeMode::Nodes|ShapeMode::Curve){
                if press{
                    t.message.clear();
                    if t.kind.area()&&t.draft.len()>=3&&t.draft[0].distance(p)<r{
                        if t.commit(items){changed();}
                    }else if t.draft.len()<(if t.mode==ShapeMode::Curve{1200}else{5000}) && t.draft.last().is_none_or(|v|v.distance(p)>unit*2.){t.draft.push(p);}
                }
                if double&&!t.draft.is_empty(){if t.commit(items){changed();}}
            }else{
                if press {t.message.clear();t.draft=vec![p];}
                if (down||release)&&!t.draft.is_empty(){
                    t.sample(p,unit);
                    if release{
                        if t.mode==ShapeMode::Brush{simplify_trace(&mut t.draft,unit*1.5);}
                        if t.mode==ShapeMode::Oval{t.draft=ellipse(t.draft[0],p);}
                        if t.mode==ShapeMode::Trace {
                            while t.kind.area() && t.draft.len()>3 && t.draft[0].distance(*t.draft.last().unwrap())<r{t.draft.pop();}
                            simplify_trace(&mut t.draft,unit*if t.fine{1.}else{3.});
                        }
                        if t.commit(items){changed();}
                    }
                }
            }
            return
        }
        if let Some(i)=t.selected.filter(|&i|i<items.len()){
            let x=&items[i];
            if let Some(j)=t.drag {
                t.draft[j]=p;
                if release||!down{
                    t.drag=None;
                    let points=std::mem::take(&mut t.draft);if points!=x.points{let result=set_points(&mut items[i],points);if result.is_ok(){changed();}t.message=result.err().unwrap_or_default();}
                }
                return
            }
            if let Some(j)=nearest(x,raw,r){
                ctx.set_cursor_icon(egui::CursorIcon::Grab);
                if press{
                    let mut points=x.points.clone();
                    if shift{points.remove(j);let result=set_points(&mut items[i],points);if result.is_ok(){changed();}t.message=result.err().unwrap_or_default();}
                    else{t.drag=Some(j);t.draft=points;}
                }
                return
            }
            if let Some((j,v))=edge(x,raw).filter(|(_,v)|v.distance(raw)<r*0.7){
                ctx.set_cursor_icon(egui::CursorIcon::Crosshair);
                if press{
                    t.draft=x.points.clone();t.draft.insert(j+1,v);t.drag=Some(j+1);
                }
                return
            }
        }
        if press {t.spatial.ensure(items,previous_revision);t.selected=t.spatial.pick(items,raw,r,filter);t.filter.clear();t.message.clear();}
    }
    pub fn district_tools(&mut self,ui:&mut egui::Ui){
        let t=&mut self.district_ui;
        t.inventory.ensure(&self.districts,self.district_revision,self.legal_layers,&t.filter);let draft_fragments=t.inventory.draft_count;
        if self.legal_layers.ui(ui,draft_fragments){self.wiki_ui.loaded=false;self.model_revision=new_id();if t.selected.is_some_and(|i|self.districts.get(i).is_none_or(|x|!self.legal_layers.visible(x))){t.selected=None;t.reset();}}
        ui.strong("Документ");
        let scheme=self.strategy.scheme;
        ui.horizontal(|ui|{
            ui.selectable_value(&mut self.strategy.scheme,false,"Генплан");
            ui.selectable_value(&mut self.strategy.scheme,true,"СТП района");
        });
        if scheme!=self.strategy.scheme{self.model_revision=new_id();}
        if self.strategy.scheme{
            ui.small("СТП муниципального района · ст. 19 ГрК РФ");
            ui.small("Функциональные зоны на межселенных территориях — при размещении нелинейных объектов федерального, регионального или местного значения.");
        }else{
            ui.small("Генеральный план · ст. 23 ГрК РФ");
        }
        ui.separator();
        if ui.selectable_label(!t.draw,"Выбор и правка").clicked(){t.reset();}
        for (i,k) in TYPES.into_iter().enumerate(){
            if i==2{ui.separator();catalog::browser(t,ui);ui.small("Без классификации");}
            if i==4{ui.separator();ui.strong("Зелёно-голубой каркас");}
            if i==8{ui.separator();ui.strong("Проектные предложения");}
            if i==10{ui.separator();ui.strong("Документы и фактические объекты");}
            if ui.selectable_label(t.draw&&t.class.is_empty()&&t.edit==Edit::New&&t.kind==k,k.label()).clicked(){t.start(k,Edit::New);}
        }
        ui.separator();
        ui.small("Осветление подложки");ui.add(egui::Slider::new(&mut t.wash,0..=90).suffix(" %")).on_hover_text("Осветлить подоснову для проектной схемы");
        let mut snap=!t.loose;ui.checkbox(&mut snap,"Привязка к контурам");t.loose=!snap;
    }
    pub fn district_panel(&mut self,ui:&mut egui::Ui,origin:Option<[f64;2]>,orbit:&mut Orbit,vault:&mut crate::knowledge::Vault){
        if let Some(item)=self.district_ui.selected.and_then(|i|self.districts.get(i)).filter(|x|x.amenity.is_some()){
            ui.heading(&item.name);ui.label("Нативный объект благоустройства. Габариты, расположение и материалы редактируются в режиме «Проектирование».");
            if ui.button("Снять выделение").clicked(){self.district_ui.selected=None;}return
        }
        let t=&mut self.district_ui;
        if !t.message.is_empty(){ui.label(egui::RichText::new(&t.message).strong());}
        if t.draw{
            ui.heading(match t.edit{Edit::Add=>"Расширение границы",Edit::Cut=>"Подрезка границы",_=>catalog::LIST.iter().find(|c|c.id==t.class).map_or(t.kind.label(),|c|c.title)});
            if t.kind==Settlement && self.strategy.scheme {ui.label("Уточните применимость по п. 3 ч. 1 ст. 19 ГрК РФ.");}
            if t.kind==LegalZone&&t.edit==Edit::New{
                ui.small("Только зона подтверждённого документа, не OSM landuse и не проектная гипотеза.");
                ui.label("Документ / орган");ui.text_edit_singleline(&mut t.source.provider);
                ui.label("Ссылка, номер, лист карты");ui.text_edit_singleline(&mut t.source.reference);
                let mut doc=t.source.attributes.get("document_type").cloned().unwrap_or_default();
                ui.horizontal(|ui|{ui.selectable_value(&mut doc,"GP".into(),"ГП");ui.selectable_value(&mut doc,"PZZ".into(),"ПЗЗ");ui.selectable_value(&mut doc,String::new(),"Другой");});
                if doc.is_empty(){t.source.attributes.remove("document_type");t.source.attributes.remove("map_type");}else{t.source.attributes.insert("document_type".into(),doc.clone());t.source.attributes.insert("map_type".into(),if doc=="GP"{"functional"}else{"territorial"}.into());}
                ui.small("Ручное построение сохраняется как приближённое, а не официальные координаты.");
            }
            if t.kind==District&&t.edit==Edit::New{
                ui.strong("Назначение зоны");
                for u in USES {
                    let color=use_color(u);
                    ui.horizontal(|ui|{
                        ui.colored_label(color,"●");
                        ui.selectable_value(&mut t.usage,u,zone_title(u));
                    });
                }
            }
            if !t.kind.point(){
                ui.separator();ui.strong("Построение");
                for (m,label) in [(ShapeMode::Trace,"От руки"),(ShapeMode::Brush,"Кисть"),(ShapeMode::Curve,"Плавная кривая"),(ShapeMode::Oval,"Эллипс"),(ShapeMode::Box,"Прямоугольник"),(ShapeMode::Nodes,"По точкам")]{
                    if matches!(m,ShapeMode::Box|ShapeMode::Oval|ShapeMode::Brush)&&!t.kind.area(){continue}
                    if ui.selectable_value(&mut t.mode,m,label).changed(){t.draft.clear();t.message.clear();}
                }
                if t.mode==ShapeMode::Brush{
                    if t.radius<3.{t.radius=25.;}
                    ui.add(egui::Slider::new(&mut t.radius,3.0..=2500.).logarithmic(true).text("Радиус, м"));
                }
                if t.mode==ShapeMode::Trace{ui.checkbox(&mut t.fine,"Больше деталей");}
            }
            ui.separator();
            if t.edit!=Edit::New{ui.label("Обведите участок поперёк границы выбранного объекта.");}
            ui.label(if t.kind.point(){"Укажите место на карте."}else{match t.mode{
                ShapeMode::Trace=>"Удерживайте левую кнопку и ведите по карте. Отпустите для завершения.",
                ShapeMode::Brush=>"Ведите кистью по карте. Одиночный щелчок создаёт круг.",
                ShapeMode::Oval|ShapeMode::Box=>"Потяните от одного угла до противоположного.",
                ShapeMode::Curve|ShapeMode::Nodes=>"Щелчок добавляет вершину. Для завершения нажмите Enter или дважды щёлкните.",
            }});
            if t.kind.area()&&t.draft.len()>=3{ui.strong(format!("Обводка · {:.2} га",poly(&t.draft).unsigned_area()/10000.));}
            if matches!(t.mode,ShapeMode::Nodes|ShapeMode::Curve)&&!t.kind.point(){
                ui.horizontal(|ui|{
                    if ui.button("Шаг назад").clicked(){t.draft.pop();}
                    if ui.button("Завершить").clicked()&&t.commit(&mut self.districts){self.district_revision=new_id();self.wiki_ui.loaded=false;}
                });
            }
            if ui.button("Отменить · Esc").clicked(){t.reset();}
            return
        }
        if t.split||t.moving{
            ui.label(if t.split{"Проведите прямую через объект. Линия раздела продлевается в обе стороны."}else{"Перетащите объект одним движением по карте."});
            if ui.button("Отменить · Esc").clicked(){t.reset();}
            return
        }
        // Documentary geometries with holes may be decomposed into native simple rings.
        // Group by original source identity, never count fragments as separate legal zones.
        if !self.districts.is_empty(){
            ui.add(egui::TextEdit::singleline(&mut t.filter).hint_text("Найти по названию, типу, коду или источнику"));
            t.inventory.ensure(&self.districts,self.district_revision,self.legal_layers,&t.filter);
            ui.strong(format!("Контекст · {} объектов",t.inventory.context_count));
            if t.inventory.group_count>0{ui.strong(format!("Документы · {} исходных групп / {} фрагментов",t.inventory.group_count,t.inventory.fragment_count));ui.small("Одна исходная геометрия может состоять из нескольких редактируемых контуров.");}
            let mut chosen=None;
            egui::ScrollArea::vertical().id_salt("tp_list").max_height(190.).show_rows(ui,22.,t.inventory.rows.len(),|ui,range|{
                for j in range{let row=&t.inventory.rows[j];let x=&self.districts[row.i];let selected=if let Some(group)=row.group{t.selected.is_some_and(|i|t.inventory.group_lookup.get(i).copied().flatten()==Some(group))}else{t.selected==Some(row.i)};
                    ui.push_id(x.id,|ui|{ui.horizontal(|ui|{let (dot,_)=ui.allocate_exact_size(egui::vec2(12.,16.),egui::Sense::hover());ui.painter().circle_filled(dot.center(),5.,x.color());if ui.selectable_label(selected,&row.label).clicked(){chosen=Some(row.i);}});});}
            });if let Some(i)=chosen{t.selected=Some(i);t.reset();}
        }else{ui.label("Выберите тип объекта слева и обведите территорию на карте.");}
        ui.separator();
        if let Some(mut i)=t.selected.filter(|&i|i<self.districts.len()){
            if let Some(parts)=t.inventory.group_lookup.get(i).copied().flatten().and_then(|g|t.inventory.groups.get(g)){
                if parts.len()>1{let mut index=parts.iter().position(|&j|j==i).unwrap_or(0)+1;ui.strong(format!("Исходная группа · {} фрагментов",parts.len()));ui.small("Подсвечена вся группа, редактируется только выбранный контур.");if ui.button("Показать всю исходную группу").clicked(){let points=parts.iter().flat_map(|&j|self.districts[j].points.iter().copied());if let (Some(lo),Some(hi))=(points.clone().reduce(Vec2::min),points.reduce(Vec2::max)){orbit.target.x=(lo.x+hi.x)*0.5;orbit.target.z=(lo.y+hi.y)*0.5;orbit.distance=((hi-lo).max_element()*2.2).max(200.);}}if ui.add(egui::DragValue::new(&mut index).range(1..=parts.len()).prefix("Фрагмент ")).changed(){i=parts[index-1];t.selected=Some(i);t.reset();}}
            }
            // Editing one local draft avoids cloning the whole shared native vector
            // while an asynchronous immutable history snapshot is alive.
            let mut edited=self.districts[i].clone();
            let before=ui.input(|input|!input.events.is_empty()).then(||serde_json::to_vec(&edited).ok()).flatten();
            let x=&mut edited;
            if t.source_for!=Some(x.id){t.source=ObjectSource::default();t.source_for=Some(x.id);}
            ui.strong(x.kind.label());
            ui.text_edit_singleline(&mut x.name);ui.small(format!("Код объекта {}",x.id));if let Some(source)=&x.source{source.show(ui);ui.small("Для дополнительных или расходящихся источников используйте Wiki, не заменяя исходную атрибуцию.");}else{ui.collapsing("Добавить исходный источник объекта",|ui|{ui.label("Название / автор источника");ui.text_edit_singleline(&mut t.source.provider);ui.label("Ссылка или архивный реквизит");ui.text_edit_singleline(&mut t.source.reference);if ui.button("Привязать исходный источник").clicked(){if t.source.identified(){x.source=Some(t.source.clone());t.source=ObjectSource::default();}else{t.message="Укажите название и реквизиты источника".into();}}});}
            if !matches!(x.kind,Facility|Linear){ui.collapsing("Семантическая карточка объекта",|ui|{for(field,title)in[(&mut x.purpose,"Вид и назначение"),(&mut x.details,"Основные характеристики"),(&mut x.location,"Местоположение / пространственный контекст"),(&mut x.limits,"Ограничения / условия")]{ui.label(title);ui.text_edit_singleline(field);}});}
            if x.kind==LegalZone{x.legal_warning(ui);}
            ui.collapsing("Графика и выноска",|ui|x.graphic.controls(ui,x.kind));
            if ui.button(if x.note.is_empty(){"Связать с заметкой".into()}else{format!("Смыслы · {}",x.note)}).clicked(){vault.object(i,x);}
            if matches!(x.kind,Facility|Linear){
                if x.kind==Linear{
                    let length=x.points.windows(2).map(|w|w[0].distance(w[1])).sum::<f32>();
                    ui.strong(format!("Протяжённость · {length:.1} м"));
                }
                egui::ComboBox::from_id_salt("infra_class").selected_text(x.legend_title()).show_ui(ui,|ui|{
                    let line=x.kind==Linear;
                    for c in catalog::LIST.iter().filter(|c|c.line==line){
                        if ui.selectable_label(x.card.class==c.id,c.title).clicked()&&c.id!=x.card.class{
                            let values=std::mem::take(&mut x.card.values);
                            let old=x.card.clone();
                            let was_classified=!old.class.is_empty();
                            c.assign(x);x.card.values=values;
                            if was_classified{x.card.level=old.level;x.card.status=old.status;x.card.term=old.term;}
                            ui.close_menu();
                        }
                    }
                });
                x.card.inspector(ui,x.kind);
                for (field,title) in [
                    (&mut x.purpose,"Вид и назначение"),
                    (&mut x.details,"Основные характеристики"),
                    (&mut x.location,if self.strategy.scheme{"Поселение, межселенная территория, населённый пункт"}else if x.kind==Linear{"Местоположение трассы"}else{"Местоположение и функциональная зона"}),
                    (&mut x.limits,"Характеристики ЗОУИТ, если требуются"),
                ]{
                    ui.small(title);
                    ui.text_edit_singleline(field);
                }
            }
            ui.horizontal_wrapped(|ui|{
                if ui.button("Перенести").clicked(){t.reset();t.moving=true;}
                if x.kind.area()&&ui.button("Разделить").clicked(){t.reset();t.split=true;}
                if !x.kind.point()&&ui.button("Сгладить").clicked(){
                    let new=smooth(&x.points,x.kind.area());
                    t.message=set_points(x,new).err().unwrap_or_default();
                }
                if !x.kind.area()&&!x.kind.point()&&ui.button("Развернуть").clicked(){x.points.reverse();}
            });
            if ui.button("Показать на карте").clicked(){
                let lo=x.points.iter().copied().reduce(Vec2::min).unwrap();
                let hi=x.points.iter().copied().reduce(Vec2::max).unwrap();
                orbit.target.x=(lo.x+hi.x)*0.5;orbit.target.z=(lo.y+hi.y)*0.5;orbit.distance=((hi-lo).max_element()*2.2).max(200.);
            }
            if !x.kind.point(){ui.small("Тяните вершину для переноса или ребро для вставки точки. Shift + щелчок удаляет вершину.");}else{ui.small("Перетащите знак на карте для переноса.");}
            if x.kind.area(){
                ui.strong(format!("{:.2} га",poly(&x.points).unsigned_area()/10000.));
                ui.horizontal(|ui|{
                    if ui.button("Расширить").clicked(){t.start(x.kind,Edit::Add);}
                    if ui.button("Подрезать").clicked(){t.start(x.kind,Edit::Cut);}
                });
            }
            if x.kind==District{
                ui.separator();
                ui.strong("Функциональное назначение");
                egui::ComboBox::from_id_salt("tp_use").selected_text(zone_title(x.spec.use_type)).show_ui(ui,|ui|{
                    for u in USES{
                        if ui.selectable_label(x.spec.use_type==u,zone_title(u)).clicked(){
                            if u!=x.spec.use_type{x.spec=ZoneSpec::preset(u);}
                            ui.close_menu();
                        }
                    }
                });
                ui.small("Смена назначения задаёт начальные проектные параметры. Уточните их для своей территории.");
                ui.add(egui::Slider::new(&mut x.spec.height,3.0..=300.).text("Высота, м"));
                ui.add(egui::Slider::new(&mut x.spec.far,0.0..=15.).text("КИТ"));
                ui.add(egui::Slider::new(&mut x.spec.green,0.0..=1.).text("Доля озеленения"));
                ui.add(egui::Slider::new(&mut x.spec.coverage,0.0..=1.).text("Доля застройки"));
                ui.small("Новые зоны застройки наследуют параметры наименьшего охватывающего контура.");
                let shape=poly(&x.points);
                let bounds=shape.bounding_rect();
                let conflicts=self.districts.iter().enumerate().filter(|(j,y)|*j!=i&&y.kind==District&&{let region=poly(&y.points);bounds.zip(region.bounding_rect()).is_some_and(|(a,b)|a.intersects(&b))&&shape.intersection(&region).unsigned_area()>0.01}).count();
                if conflicts>0{ui.colored_label(ui.visuals().warn_fg_color,format!("Наложения с функциональными зонами · {conflicts}"));}
                let ids:Vec<_>=self.zones.iter().enumerate().filter(|(_,z)|!self.locked.contains(&z.id)&&parent(&self.districts,&z.poly).is_some_and(|p|std::ptr::eq(p,&self.districts[i]))).map(|(i,_)|i).collect();
                if ui.button(format!("Применить к незакреплённым зонам ({})",ids.len())).clicked(){
                    for j in ids{x.apply(&mut self.zones[j].spec);}
                    self.dirty=true;
                }
            }else if !x.kind.area()&&!x.kind.point(){
                ui.add(egui::Slider::new(&mut x.width,1.0..=500.).text("Ширина, м"));
            }
            if before.is_some_and(|b|serde_json::to_vec(&edited).ok().is_some_and(|a|a!=b)){self.districts[i]=edited;self.district_revision=new_id();self.wiki_ui.loaded=false;}
            if ui.button("Удалить объект").clicked(){self.districts.remove(i);self.district_revision=new_id();self.wiki_ui.loaded=false;t.selected=None;t.reset();}
        }
        ui.collapsing("Импорт и экспорт GeoJSON",|ui|{
        ui.strong("Путь к GeoJSON");
        ui.text_edit_singleline(&mut t.path);
        ui.checkbox(&mut t.local,"Локальные метры (X на восток, Y на юг)");
        ui.checkbox(&mut t.as_zone,"Вместо объектов карты — зоны застройки");
        ui.horizontal(|ui|{
            if ui.button("Импорт").clicked(){
                let res=std::fs::read_to_string(t.path.trim()).map_err(|e|e.to_string()).and_then(|s|decode(&s,origin,t.local));
                t.message=match res{
                    Ok(items) if t.as_zone&&items.iter().any(|x|!x.kind.area())=>"Для зон нужны полигоны".into(),
                    Ok(items)=>{
                        let count=items.len();
                        if t.as_zone{
                            for x in items{
                                let mut spec=x.spec;
                                if let Some(d)=parent(&self.districts,&x.points){d.apply(&mut spec);}
                                spec.caption=x.name;
                                self.zones.push(Zone{id:new_id(),poly:x.points,spec});
                            }
                            self.dirty=true;
                        }else{t.selected=Some(self.districts.len());self.districts.extend(items);t.reset();self.district_revision=new_id();self.wiki_ui.loaded=false;}
                        format!("Импортировано {count}")
                    }
                    Err(e)=>e,
                };
            }
            if ui.button("Экспорт в новый файл").clicked(){
                use std::io::Write;
                let zones;
                let src=if t.as_zone{zones=self.zones.iter().map(|z|Feature{spec:z.spec.clone(),width:1.,..Feature::new(District,z.poly.clone(),z.spec.caption.clone())}).collect::<Vec<_>>();&zones}else{&self.districts};
                t.message=encode(src,origin,t.local).and_then(|data|std::fs::File::create_new(t.path.trim()).and_then(|mut f|f.write_all(data.as_bytes())).map_err(|e|e.to_string())).map_or_else(|e|e,|_|"Сохранено".into());
            }
        });
        });
    }
    // Diagnostic view filter only; no geometry or source mutation.
    pub(crate) fn diagnostic_legal_layers(&mut self,flags:[bool;5])->[bool;5]{let old=self.legal_layers;let [gp,pzz,other,context,rough_draft]=flags;self.legal_layers=LegalLayers{gp,pzz,other,context,rough_draft};if self.legal_layers!=old{self.model_revision=new_id();self.wiki_ui.loaded=false;}[old.gp,old.pzz,old.other,old.context,old.rough_draft]}
    pub fn district_legend(&self)->Vec<(&'static str,Ink)>{
        let mut rows=vec![];
        for x in &self.districts{
            if !self.legal_layers.visible(x){continue}
            let label=x.legend_title();
            if !rows.iter().any(|(s,c)|*s==label&&*c==x.color()){rows.push((label,x.color()));}
        }
        rows
    }
    pub(crate) fn draw_districts_legacy(&self,p:&egui::Painter,project:impl Fn(Vec2)->egui::Pos2+Copy,px:f32){
        let t=&self.district_ui;let group=if t.open{t.selected.and_then(|i|self.districts.get(i)).and_then(Feature::legal_group_key)}else{None};
        for layer in 0..3{
            for (i,x) in self.districts.iter().enumerate(){
                if !self.legal_layers.visible(x){continue}
                if (if x.kind.area(){0}else if x.kind.point(){2}else{1})==layer{
                    let selected=t.open&&t.selected==Some(i);x.draw(p,project,px,1.,selected);
                    if !selected&&group.is_some()&&x.legal_group_key()==group{let mut path=x.points.iter().copied().map(project).collect::<Vec<_>>();if let Some(first)=path.first().copied(){path.push(first);}p.add(egui::Shape::line(path,egui::Stroke::new(1.7_f32,Ink::from_rgb(50,56,184))));}
                }
            }
        }
        self.draw_district_preview(p,project,px);
    }
    fn draw_district_preview(&self,p:&egui::Painter,project:impl Fn(Vec2)->egui::Pos2+Copy,px:f32){
        let t=&self.district_ui;
        if t.open && (t.draw||t.drag.is_some()||t.anchor.is_some()){
            let mut pts:Vec<_>=t.draft.iter().copied().map(project).collect();
            let kind=if t.drag.is_some()||t.anchor.is_some(){t.selected.and_then(|i|self.districts.get(i)).map_or(t.kind,|x|x.kind)}else{t.kind};
            let c=if t.edit==Edit::Cut{Ink::from_rgb(209,55,72)}else{Ink::from_rgb(69,78,228)};
            if t.draw&&matches!(t.mode,ShapeMode::Nodes|ShapeMode::Curve)&&!pts.is_empty(){
                if let Some(q)=t.cursor{pts.push(project(q));}
            }
            if t.draw&&t.mode==ShapeMode::Oval&&!pts.is_empty()&&!kind.point(){
                if let Some(q)=t.cursor{pts=ellipse(t.draft[0],q).into_iter().map(project).collect();}
            }
            if t.draw&&t.mode==ShapeMode::Brush && !kind.point(){
                let radius=t.radius.max(3.)*px;
                let paint=c.gamma_multiply(0.25);
                if let Some(q)=t.cursor{p.circle_stroke(project(q),radius,egui::Stroke::new(1.5_f32,c));}
                if pts.len()>1{p.add(egui::Shape::line(pts.clone(),egui::Stroke::new(radius*2.,paint)));}
                return
            }
            if t.draw&&t.mode==ShapeMode::Curve&&pts.len()>=3{
                let mut control=t.draft.clone();
                if let Some(q)=t.cursor{control.push(q);}
                pts=smooth(&smooth(&control,kind.area()),kind.area()).into_iter().map(project).collect();
            }
            if kind.area() && pts.len()>=3{
                if pts.len()<600{
                    fill_ring(p,&pts,c.gamma_multiply(0.18));
                }
                pts.push(pts[0]);
            }
            if pts.len()>1{p.add(egui::Shape::line(pts.clone(),egui::Stroke::new(2.5_f32,c)));}
            if matches!(t.mode,ShapeMode::Nodes|ShapeMode::Curve)||t.mode==ShapeMode::Box{
                for q in pts{p.circle_filled(q,3.,c);}
            }
            if let Some(q)=t.cursor{p.circle_stroke(project(q),5.,egui::Stroke::new(2_f32,c));}
        }
    }
}
#[test]
fn district_roundtrip_and_priority(){
    let make=|n|Feature::new(District,vec![Vec2::ZERO,Vec2::X*n,Vec2::splat(n),Vec2::Y*n],format!("D{n}"));
    let items=[make(100.),make(50.)];
    assert_eq!(parent(&items,&make(25.).points).unwrap().name,"D50");
    assert!(parent(&items,&make(125.).points).is_none());
    let origin=Some([55.,37.]);
    let data=encode(&items,origin,false).unwrap();
    assert_eq!(decode(&data,origin,false).unwrap().len(),2);
    assert!(decode(&data,None,false).is_err());
}


#[test]
fn sketch_boolean_edits_are_atomic(){
    let mut t=Panel::default();let mut v=vec![];
    let rect=|t:&mut Panel,op,a:Vec2,b:Vec2,items:&mut Vec<Feature>|{
        t.start(District,op);t.mode=ShapeMode::Box;t.draft.push(a);t.sample(b,1.);t.finish(items)
    };
    rect(&mut t,Edit::New,Vec2::ZERO,Vec2::splat(100.),&mut v).unwrap();
    rect(&mut t,Edit::Add,Vec2::new(90.,0.),Vec2::new(120.,100.),&mut v).unwrap();
    assert_eq!(poly(&v[0].points).unsigned_area(),12000.);
    rect(&mut t,Edit::Cut,Vec2::new(90.,-5.),Vec2::new(150.,101.),&mut v).unwrap();
    assert_eq!(poly(&v[0].points).unsigned_area(),9000.);
    let old=v[0].points.clone();
    assert!(rect(&mut t,Edit::Cut,Vec2::splat(20.),Vec2::splat(40.),&mut v).is_err());
    assert_eq!(old,v[0].points);
    assert!(set_points(&mut v[0],vec![Vec2::ZERO]).is_err());
    assert_eq!(old,v[0].points);
}
#[test]
fn sketch_trace_and_pick(){
    let mut pts:Vec<_>=(0..100).map(|i|Vec2::new(i as f32,0.)).collect();
    pts.extend([Vec2::splat(100.),Vec2::Y*100.]);simplify_trace(&mut pts,2.);
    assert_eq!(pts.len(),4);
    let list=[Feature::new(District,pts,String::new()),Feature::new(Stream,vec![Vec2::ZERO,Vec2::splat(100.)],String::new())];
    assert_eq!(pick(&list,Vec2::splat(50.),4.),Some(1));
    assert_eq!(pick(&list,Vec2::new(45.,85.),4.),Some(0));
}

#[test]
fn tp_attributes_roundtrip(){
    let mut x=Feature::new(Facility,vec![Vec2::new(1.,2.)],"Школа".into());
    x.purpose="Образование".into();x.details="500 мест".into();
    x.location="Жилая зона".into();x.limits="Уточнить".into();
    let data=encode(&[x],None,true).unwrap();
    let read=decode(&data,None,true).unwrap();
    assert_eq!(read[0].kind,Facility);
    assert_eq!(read[0].details,"500 мест");
    assert_eq!(read[0].limits,"Уточнить");
    assert_eq!(read[0].location,"Жилая зона");
    let mut p=Planning::default();
    p.strategy.scheme=true;p.strategy.vision="Город у воды".into();p.strategy.rate=100000;
    p.districts=read.into();
    let mut file=serde_json::to_value(p.snapshot()).unwrap();
    let mut loaded=Planning::default();
    loaded.restore(serde_json::from_value(file.clone()).unwrap());
    assert_eq!(loaded.strategy.rate,100000);
    assert!(loaded.strategy.scheme);
    assert_eq!(loaded.strategy.vision,"Город у воды");
    file.as_object_mut().unwrap().remove("strategy");
    file["districts"][0].as_object_mut().unwrap().remove("purpose");
    loaded.restore(serde_json::from_value(file).unwrap());
    assert!(!loaded.strategy.scheme);
    assert!(loaded.districts[0].purpose.is_empty());
}

#[test]
fn sketch_stamp_cut_and_style_roundtrip(){
    let ring=brushed(&[Vec2::ZERO,Vec2::X*90.],10.).unwrap();
    assert!(valid(&ring));
    let area=poly(&ring).unsigned_area();
    let mut items=vec![Feature::new(Park,ring,"Сквер".into())];
    items[0].graphic.hatch=true;items[0].note="Сквер.md".into();
    divide(&mut items,0,Vec2::new(40.,-2.),Vec2::new(40.,3.)).unwrap();
    assert_eq!(items.len(),2);
    assert!((items.iter().map(|x|poly(&x.points).unsigned_area()).sum::<f64>()-area).abs()<0.1);
    let list=decode(&encode(&items,None,true).unwrap(),None,true).unwrap();
    assert!(list[1].graphic.hatch);assert_eq!(list[1].note,"Сквер.md");
    assert!(valid(&ellipse(Vec2::ZERO,Vec2::splat(35.))));
    assert!(valid(&smooth(&items[0].points,true)));
}

#[test]
fn narrow_park_fill_uses_only_original_vertices(){
    use egui::{Context,Shape,pos2};
    let pts=[pos2(5.,30.),pos2(730.,30.01),pos2(5.,30.02)];
    let out=Context::default().run(Default::default(),|ctx|{
        fill_ring(&ctx.layer_painter(egui::LayerId::background()),&pts,Ink::GREEN);
    });
    let mesh=out.shapes.iter().find_map(|s|match &s.shape{Shape::Mesh(m)=>Some(m),_=>None}).unwrap();
    assert_eq!(mesh.indices.len(),3);
    assert!(mesh.vertices.iter().all(|v|pts.contains(&v.pos)));
}

#[test]
fn typed_native_features_create_edit_export_with_source(){
    let mut panel=Panel::default();let mut items=vec![];
    for kind in TYPES{panel.start(kind,Edit::New);panel.mode=ShapeMode::Nodes;panel.source=ObjectSource{provider:"Test planning document".into(),reference:"test map sheet 1".into(),..default()};panel.draft=if kind.point(){vec![Vec2::ZERO]}else if kind.area(){vec![Vec2::ZERO,Vec2::X*20.,Vec2::splat(20.),Vec2::Y*20.]}else{vec![Vec2::ZERO,Vec2::X*20.]};panel.finish(&mut items).unwrap();}
    for f in &mut items{let id=f.id;let source=f.source.clone();let points=f.points.iter().map(|p|*p+Vec2::splat(2.)).collect();set_points(f,points).unwrap();f.name.push_str(" edited");assert!(f.valid()&&f.id==id&&f.source==source);}
    assert_eq!(items.len(),TYPES.len());assert_eq!(items.iter().map(|x|x.id).collect::<std::collections::BTreeSet<_>>().len(),items.len());
    let legal=items.iter().find(|x|x.kind==LegalZone).unwrap();assert!(legal.source.as_ref().unwrap().identified());
    let mut missing=legal.clone();missing.source=None;assert!(!missing.valid());
    let bytes=encode(&items,None,true).unwrap();let copy=decode(&bytes,None,true).unwrap();assert_eq!(copy.iter().map(|x|x.kind).collect::<Vec<_>>(),items.iter().map(|x|x.kind).collect::<Vec<_>>());assert_eq!(copy.iter().find(|x|x.kind==LegalZone).unwrap().source,legal.source);
    assert!(parent(&[legal.clone()],&[Vec2::ONE,Vec2::splat(2.),Vec2::new(1.,2.)]).is_none());
}

#[test]
fn digitized_gp_pzz_remain_separate_selectable_layers_and_never_generate(){
    let ring=vec![Vec2::ZERO,Vec2::X*100.,Vec2::splat(100.),Vec2::Y*100.];
    let make=|doc:&str|{let mut f=Feature::new(LegalZone,ring.clone(),doc.into());f.source=Some(ObjectSource{provider:"Test original map".into(),reference:"Sheet test".into(),attributes:std::collections::BTreeMap::from([("document_type".into(),doc.into()),("geometry_origin".into(),"digitized_from_official_raster".into()),("geometry_accuracy".into(),"approximate_non_legal_coordinates".into())]),..default()});f};
    let gp=make("GP");let pzz=make("PZZ");assert!(gp.valid()&&pzz.valid()&&gp.approximate()&&pzz.approximate());assert_ne!(gp.color(),pzz.color());assert_ne!(gp.legend_title(),pzz.legend_title());let objects=[gp,pzz];
    let point=Vec2::splat(50.);let only_gp=LegalLayers{gp:true,pzz:false,other:false,context:false,rough_draft:false};let only_pzz=LegalLayers{gp:false,pzz:true,other:false,context:false,rough_draft:false};
    assert_eq!(pick_visible(&objects,point,0.5,only_gp),Some(0));assert_eq!(pick_visible(&objects,point,0.5,only_pzz),Some(1));assert_eq!(pick_visible(&objects,point,0.5,LegalLayers{gp:false,..only_gp}),None);assert!(parent(&objects,&ring).is_none());
    let bytes=serde_json::to_string(&only_gp).unwrap();let restored:LegalLayers=serde_json::from_str(&bytes).unwrap();assert!(restored.visible(&objects[0])&&!restored.visible(&objects[1]));
}

#[test]
fn source_fragments_count_as_one_document_geometry_not_separate_zones(){
    let make=|doc:&str,feature:&str,part:&str|{let mut x=Feature::new(LegalZone,vec![Vec2::ZERO,Vec2::X*10.,Vec2::splat(10.),Vec2::Y*10.],feature.into());x.source=Some(ObjectSource{provider:"Test maps".into(),reference:"Sheet".into(),attributes:std::collections::BTreeMap::from([("document_type".into(),doc.into()),("source_feature_id".into(),feature.into()),("part_index".into(),part.into()),("geometry_origin".into(),"digitized_from_official_raster".into())]),..default()});x};
    let items=vec![make("GP","a","1"),make("GP","a","2"),make("PZZ","a","1"),make("PZZ","b","1")];let stats=legal_layer_stats(&items);
    assert_eq!(stats["legal_fragments"],4);assert_eq!(stats["legal_source_groups"],3);assert_eq!(stats["gp_source_groups"],1);assert_eq!(stats["pzz_source_groups"],2);assert_eq!(items[0].legal_group_key(),items[1].legal_group_key());assert_ne!(items[0].legal_group_key(),items[2].legal_group_key());assert!(items.iter().all(Feature::valid));
}

#[test]
fn rough_document_drafts_are_hidden_by_default_and_independent_of_document_filter(){
    let mut sure=Feature::new(LegalZone,vec![Vec2::ZERO,Vec2::X*100.,Vec2::splat(100.),Vec2::Y*100.],"Validated".into());
    sure.source=Some(ObjectSource{provider:"Test GP".into(),reference:"Sheet".into(),attributes:std::collections::BTreeMap::from([("document_type".into(),"GP".into()),("source_feature_id".into(),"one".into()),("geometry_origin".into(),"digitized_from_official_raster".into()),("confidence_tier".into(),"validated_overview".into())]),..default()});
    let mut rough=sure.clone();rough.id=new_id();let a=&mut rough.source.as_mut().unwrap().attributes;a.insert("confidence_tier".into(),"rough_draft".into());a.insert("low_confidence".into(),"true".into());a.insert("coverage_partial".into(),"true".into());
    let items=[sure,rough];let default=LegalLayers::default();assert!(default.visible(&items[0])&&!default.visible(&items[1]));assert_eq!(pick_visible(&items,Vec2::ZERO,2.,default),Some(0));let show=LegalLayers{rough_draft:true,..default};assert!(show.visible(&items[1]));assert_eq!(pick_visible(&items,Vec2::ZERO,2.,show),Some(1));assert!(!LegalLayers{gp:false,..show}.visible(&items[1]));assert_ne!(items[0].legal_group_key(),items[1].legal_group_key());assert!(items[1].legend_title().contains("ЧЕРНОВИК"));
    let old:LegalLayers=serde_json::from_str(r#"{"gp":true,"pzz":true,"other":true,"context":true}"#).unwrap();assert!(!old.visible(&items[1]));let stats=legal_layer_stats(&items);assert_eq!(stats["legal_source_groups"],2);assert_eq!(stats["rough_draft_source_groups"],1);assert_eq!(stats["non_draft_source_groups"],1);
}

#[test]
fn actual_legal_editor_diagnostic_preserves_source_geometry_and_filter_in_snapshot(){
    let make=|doc:&str,rough:bool|{let mut x=Feature::new(LegalZone,vec![Vec2::ZERO,Vec2::X*100.,Vec2::splat(100.),Vec2::Y*100.],doc.into());x.source=Some(ObjectSource{provider:"Test original raster".into(),reference:"Sheet".into(),attributes:std::collections::BTreeMap::from([("document_type".into(),doc.into()),("source_feature_id".into(),"one".into()),("confidence_tier".into(),if rough{"rough_draft"}else{"validated_overview"}.into()),("geometry_origin".into(),"digitized_from_official_raster".into())]),..default()});x};
    let mut p=Planning::default();p.districts=vec![make("GP",false),make("PZZ",false),make("GP",true)].into();let original=p.snapshot();let evidence=p.legal_diagnostic_edit().unwrap().unwrap();assert_eq!(evidence.report["gp_pick"],true);assert_eq!(evidence.report["pzz_pick"],true);assert_eq!(evidence.report["rough_hidden_default"],true);assert_eq!(evidence.report["rough_pick_when_enabled"],true);assert!(p.legal_diagnostic_state(&evidence));let changed=p.snapshot();let bytes=serde_json::to_vec(&changed).unwrap();p.restore(original);assert!(!p.legal_diagnostic_state(&evidence));p.restore(serde_json::from_slice(&bytes).unwrap());assert!(p.legal_diagnostic_state(&evidence));
}
