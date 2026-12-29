use super::*;
use egui::Color32 as Ink;
use serde::{Serialize,Deserialize};
use serde_json::{Value,json};
#[derive(Clone,Copy,PartialEq,Eq,Default,Serialize,Deserialize,Debug)]
pub enum Kind{#[default]District,Park,Water,Greenway,Stream,Axis,Hub,Settlement,Facility,Linear}
use Kind::*;
const TYPES:[Kind;10]=[District,Settlement,Facility,Linear,Park,Water,Greenway,Stream,Axis,Hub];
impl Kind{
    pub fn point(self)->bool{matches!(self,Hub|Facility)}

    pub fn area(self)->bool{matches!(self,District|Park|Water|Settlement)}
    pub fn label(self)->&'static str{match self{District=>"Функциональная зона",Settlement=>"Граница населённого пункта",Facility=>"Объект местного значения",Linear=>"Линейный объект",Park=>"Зелёное ядро",Water=>"Водоём",Greenway=>"Зелёный коридор",Stream=>"Водоток",Axis=>"Стратегическая ось",Hub=>"Центр"}}
}
#[derive(Clone,Serialize,Deserialize)]
pub struct Feature{
    #[serde(default)] pub note:String,
    pub points:Vec<Vec2>,pub kind:Kind,pub name:String,
    pub spec:ZoneSpec,pub width:f32,
    #[serde(default)] pub purpose:String,
    #[serde(default)] pub details:String,
    #[serde(default)] pub location:String,
    #[serde(default)] pub limits:String,
}
impl Feature{
    fn new(kind:Kind,points:Vec<Vec2>,name:String)->Self{
        Self{kind,points,name,note:String::new(),purpose:String::new(),details:String::new(),location:String::new(),limits:String::new(),width:20.,spec:default()}
    }
    pub fn valid(&self)->bool{
        let p=&self.points;
        p.len()<=5000 && p.iter().all(|v|v.is_finite()&&v.abs().max_element()<5e7)&&
        (if self.kind.area(){valid(p)&&precision::simple_ring(p)}else if self.kind.point(){p.len()==1}else{p.len()>1&&p.windows(2).all(|x|x[0]!=x[1])})&&
        self.width>0.&&self.width<=5000.&&self.spec.height>0.&&self.spec.height<=1000.&&(0.0..=50.).contains(&self.spec.far)&&(0.0..=1.).contains(&self.spec.green)&&(0.0..=1.).contains(&self.spec.coverage)
    }
    pub fn apply(&self,z:&mut ZoneSpec){
        z.use_type=self.spec.use_type;z.height=self.spec.height;z.far=self.spec.far;
        z.green=self.spec.green;z.coverage=self.spec.coverage;
    }
    pub fn color(&self)->Ink{
        let c=match self.kind{
            Park=>[141,197,91],Water=>[101,195,220],Greenway=>[89,154,65],Stream=>[37,153,196],
            Settlement=>[108,63,149],Facility=>[207,62,54],Linear=>[184,89,43],Axis=>[83,58,151],Hub=>[211,45,129],
            District=>return use_color(self.spec.use_type),
        };Ink::from_rgb(c[0],c[1],c[2])
    }
}
fn use_color(u:LandUse)->Ink{
        let c=match u{
                LandUse::Residential=>[246,193,89],LandUse::Mixed=>[241,131,75],LandUse::Park=>[95,186,148],
                LandUse::Commercial=>[214,93,142],LandUse::Public=>[120,109,211],LandUse::Industrial=>[139,146,180],
        };Ink::from_rgb(c[0],c[1],c[2])
}
impl Feature{
    pub fn draw(&self,p:&egui::Painter,project:impl Fn(Vec2)->egui::Pos2,px:f32,unit:f32,selected:bool){
        let color=self.color();
        let pts:Vec<_>=self.points.iter().copied().map(project).collect();
        if pts.is_empty(){return}
        let line=|a,b,w,c|{p.line_segment([a,b],egui::Stroke::new(w,c));};
        let square=|q,d,c|{p.rect_filled(egui::Rect::from_center_size(q,egui::Vec2::splat(d)),0.,c);};
        if self.kind==Settlement{
            for i in 0..pts.len(){line(pts[i],pts[(i+1)%pts.len()],unit*4.,Ink::WHITE);line(pts[i],pts[(i+1)%pts.len()],unit*2.,color);}
        }else if self.kind.area(){
            let rgb=color.to_array();
            let fill=Ink::from_rgba_unmultiplied(rgb[0],rgb[1],rgb[2],if self.kind==District{76}else{148});
            let xy:Vec<_>=pts.iter().flat_map(|q|[q.x as f64,q.y as f64]).collect();
            if let Ok(ix)=earcutr::earcut(&xy,&[],2){
                for t in ix.chunks_exact(3){p.add(egui::Shape::convex_polygon(t.iter().map(|&i|pts[i]).collect(),fill,egui::Stroke::NONE));}
            }
            for i in 0..pts.len(){line(pts[i],pts[(i+1)%pts.len()],unit*1.6,color);}
        }else if self.kind.point(){
            for (r,c) in [(12.,Ink::WHITE),(10.,color),(6.,Ink::WHITE),(4.,color)]{
                let ring=(0..24).map(|i|pts[0]+egui::Vec2::angled(i as f32*std::f32::consts::TAU/24.)*r*unit).collect();
                p.add(egui::Shape::convex_polygon(ring,c,egui::Stroke::NONE));
            }
        }else{
            let width=(self.width*px).clamp(2.6*unit,18.*unit);
            for w in pts.windows(2){
                line(w[0],w[1],width+2.*unit,Ink::WHITE);
                line(w[0],w[1],width,color);
                if self.kind==Greenway{
                    let n=(w[0].distance(w[1])/(7.*unit)).min(500.) as usize;
                    for i in 0..n{square(w[0].lerp(w[1],i as f32/n as f32),unit*1.5,Ink::WHITE);}
                }
            }
            if self.kind==Axis&&pts.len()>1{
                let q=pts[pts.len()-1];let d=(q-pts[pts.len()-2]).normalized()*unit*10.;
                for sign in [-1.,1.]{line(q,q-d+egui::vec2(-d.y,d.x)*sign*0.55,unit*3.,color);}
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
        if !self.name.is_empty(){
            let q=egui::Rect::from_points(&pts).center()-egui::vec2(0.,if self.kind.point(){21.*unit}else{0.});
            let font=egui::FontId::proportional(11.*unit);
            let galley=p.layout_no_wrap(self.name.clone(),font,Ink::from_rgb(39,39,82));
            p.rect_filled(egui::Rect::from_center_size(q,galley.size()+egui::vec2(7.,3.)*unit),0.,Ink::WHITE);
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
enum ShapeMode { #[default] Trace, Box, Nodes }
#[derive(Clone, Copy, Default, PartialEq)]
enum Edit { #[default] New, Add, Cut }

#[derive(Default)]
pub struct Panel {
    pub open: bool,
    kind: Kind, draw: bool, draft: Vec<Vec2>, selected: Option<usize>,
    path: String, local: bool, message: String, as_zone: bool,
    mode: ShapeMode, edit: Edit, cursor: Option<Vec2>, drag: Option<usize>,
    loose: bool, fine: bool, filter: String, usage: LandUse,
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
fn pick(items:&[Feature],p:Vec2,r:f32)->Option<usize>{
    items.iter().rposition(|x| (x.kind.point() && x.points[0].distance(p)<=r*1.5)
        || edge(x,p).is_some_and(|(_,q)|q.distance(p)<=r))
        .or_else(||items.iter().enumerate().filter(|(_,x)|x.kind.area()&&poly(&x.points).contains(&geo::Point::new(p.x as f64,p.y as f64)))
            .min_by(|(_,a),(_,b)|poly(&a.points).unsigned_area().total_cmp(&poly(&b.points).unsigned_area())).map(|(i,_)|i))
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
fn set_points(x:&mut Feature,points:Vec<Vec2>)->Result<(),String>{
    let old=std::mem::replace(&mut x.points,points);
    if x.valid(){Ok(())}else{
        x.points=old;
        Err("Проверьте контур. Исключите пересечения и совпадающие вершины. Минимальная площадь 4 м².".into())
    }
}
impl Panel {
    fn reset(&mut self){
        self.draft.clear();self.drag=None;self.cursor=None;self.draw=false;
        self.edit=Edit::New;self.message.clear();
    }
    pub fn close(&mut self){self.reset();self.open=false;}
    fn start(&mut self,k:Kind,op:Edit){
        self.reset();self.draw=true;self.kind=k;self.edit=op;
        if op==Edit::New {self.selected=None;}
        if !k.area() && self.mode==ShapeMode::Box {self.mode=ShapeMode::Trace;}
    }
    fn finish(&mut self,items:&mut Vec<Feature>)->Result<(),String>{
        let mut points=std::mem::take(&mut self.draft);
        if self.kind.area()&&points.len()>1&&points.first()==points.last(){points.pop();}
        let title=if self.kind==District{zone_title(self.usage)}else{self.kind.label()};
        let mut x=Feature::new(self.kind,points,format!("{title} {}",items.len()+1));
        if x.kind==District{x.spec=ZoneSpec::preset(self.usage);}
        if !x.valid(){
            if self.mode==ShapeMode::Nodes{self.draft=x.points;}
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
    fn commit(&mut self,items:&mut Vec<Feature>){
        if let Err(e)=self.finish(items){self.message=e;}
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
fn decode(data:&str,origin:Option<[f64;2]>,local:bool)->Result<Vec<Feature>,String>{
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
        features.push(json!({"type":"Feature","properties":{"name":x.name,"ut_kind":x.kind,"ut_note":x.note,"purpose":x.purpose,"details":x.details,"location":x.location,"limits":x.limits,"use":x.spec.use_type,"far":x.spec.far,"height":x.spec.height,"green":x.spec.green,"coverage":x.spec.coverage,"width":x.width},"geometry":{"type":typ,"coordinates":coords}}));
    }
    Ok(json!({"type":"FeatureCollection","features":features}).to_string())
}

impl Planning{
    pub fn locate_note(&mut self,i:usize,orbit:&mut Orbit){
        if let Some(x)=self.districts.get(i){
            self.district_ui.reset();self.district_ui.selected=Some(i);self.district_ui.filter.clear();
            let lo=x.points.iter().copied().reduce(Vec2::min).unwrap();
            let hi=x.points.iter().copied().reduce(Vec2::max).unwrap();
            orbit.target.x=(lo.x+hi.x)*0.5;orbit.target.z=(lo.y+hi.y)*0.5;orbit.distance=((hi-lo).max_element()*2.2).max(200.);
        }
    }
    pub fn district_input(&mut self,ctx:&egui::Context,o:&Orbit){
        let t=&mut self.district_ui;
        let items=&mut self.districts;
        if ctx.wants_keyboard_input(){return}
        let (esc,enter,back,pos,press,down,release,double,shift)=ctx.input(|i|(
            i.key_pressed(egui::Key::Escape),i.key_pressed(egui::Key::Enter),
            i.key_pressed(egui::Key::Backspace),i.pointer.interact_pos(),
            i.pointer.primary_pressed(),i.pointer.primary_down(),i.pointer.primary_released(),
            i.pointer.button_double_clicked(egui::PointerButton::Primary),i.modifiers.shift));
        if esc {t.reset();return}
        if t.drag.is_some() && !down && !release {t.drag=None;t.draft.clear();return}
        if t.draw&&t.mode==ShapeMode::Nodes{
            if back{t.draft.pop();}
            if enter{t.commit(items);return}
        }
        let Some(q)=pos.filter(|_|!ctx.is_pointer_over_area()) else{
            t.cursor=None;
            if !down && (t.drag.is_some()||t.mode!=ShapeMode::Nodes){
                t.draft.clear();t.drag=None;
            }
            return
        };
        let unit=o.distance*0.83/ctx.screen_rect().height();
        let delta=q-ctx.screen_rect().center();
        let raw=o.target.xz()+Vec2::new(delta.x,delta.y)*unit;
        let mut p=raw;
        let r=unit*9.;
        if !t.loose && (t.draw||t.drag.is_some()) && (t.mode!=ShapeMode::Trace||t.draft.is_empty()||t.drag.is_some()){
            let mut best=r;
            for (i,x) in items.iter().enumerate(){
                if t.drag.is_some()&&Some(i)==t.selected{continue}
                if let Some(j)=nearest(x,raw,best){p=x.points[j];best=p.distance(raw);}
                else if let Some((_,v))=edge(x,raw).filter(|(_,v)|v.distance(raw)<best){
                    p=v;best=p.distance(raw);
                }
            }
        }
        t.cursor=Some(p);
        if t.draw{
            ctx.set_cursor_icon(egui::CursorIcon::Crosshair);
            if t.kind.point(){
                if press{t.draft=vec![p];t.commit(items);}
            }else if t.mode==ShapeMode::Nodes{
                if press{
                    t.message.clear();
                    if t.kind.area()&&t.draft.len()>=3&&t.draft[0].distance(p)<r{
                        t.commit(items);
                    }else if t.draft.last().is_none_or(|v|v.distance(p)>unit*2.){t.draft.push(p);}
                }
                if double&&!t.draft.is_empty(){t.commit(items);}
            }else{
                if press {t.message.clear();t.draft=vec![p];}
                if (down||release)&&!t.draft.is_empty(){
                    t.sample(p,unit);
                    if release{
                        if t.mode==ShapeMode::Trace {
                            while t.kind.area() && t.draft.len()>3 && t.draft[0].distance(*t.draft.last().unwrap())<r{t.draft.pop();}
                            simplify_trace(&mut t.draft,unit*if t.fine{1.}else{3.});
                        }
                        t.commit(items);
                    }
                }
            }
            return
        }
        if let Some(x)=t.selected.and_then(|i|items.get_mut(i)){
            if let Some(j)=t.drag {
                t.draft[j]=p;
                if release||!down{
                    t.drag=None;
                    t.message=set_points(x,std::mem::take(&mut t.draft)).err().unwrap_or_default();
                }
                return
            }
            if let Some(j)=nearest(x,raw,r){
                ctx.set_cursor_icon(egui::CursorIcon::Grab);
                if press{
                    let mut points=x.points.clone();
                    if shift{points.remove(j);t.message=set_points(x,points).err().unwrap_or_default();}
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
        if press {t.selected=pick(items,raw,r);t.filter.clear();t.message.clear();}
    }
    pub fn district_tools(&mut self,ui:&mut egui::Ui){
        let t=&mut self.district_ui;
        ui.strong("Документ");
        ui.horizontal(|ui|{
            ui.selectable_value(&mut self.strategy.scheme,false,"Генплан");
            ui.selectable_value(&mut self.strategy.scheme,true,"СТП района");
        });
        if self.strategy.scheme{
            ui.small("СТП муниципального района · ст. 19 ГрК РФ");
            ui.small("Функциональные зоны на межселенных территориях — при размещении нелинейных объектов федерального, регионального или местного значения.");
        }else{
            ui.small("Генеральный план · ст. 23 ГрК РФ");
        }
        ui.separator();
        if ui.selectable_label(!t.draw,"Выбор и правка").clicked(){t.reset();}
        for (i,k) in TYPES.into_iter().enumerate(){
            if i==2{ui.separator();ui.small("Планируемое размещение");}
            if i==4{ui.separator();ui.strong("Зелёно-голубой каркас");}
            if i==8{ui.separator();ui.strong("Проектные предложения");}
            if ui.selectable_label(t.draw&&t.edit==Edit::New&&t.kind==k,k.label()).clicked(){t.start(k,Edit::New);}
        }
        ui.separator();
        let mut snap=!t.loose;ui.checkbox(&mut snap,"Привязка к контурам");t.loose=!snap;
    }
    pub fn district_panel(&mut self,ui:&mut egui::Ui,origin:Option<[f64;2]>,orbit:&mut Orbit,vault:&mut crate::knowledge::Vault){
        let t=&mut self.district_ui;
        if !t.message.is_empty(){ui.label(egui::RichText::new(&t.message).strong());}
        if t.draw{
            ui.heading(match t.edit{Edit::Add=>"Расширение границы",Edit::Cut=>"Подрезка границы",_=>t.kind.label()});
            if t.kind==Settlement && self.strategy.scheme {ui.label("Уточните применимость по п. 3 ч. 1 ст. 19 ГрК РФ.");}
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
                for (m,label) in [(ShapeMode::Trace,"От руки"),(ShapeMode::Box,"Прямоугольник"),(ShapeMode::Nodes,"По точкам")]{
                    if m==ShapeMode::Box&&!t.kind.area(){continue}
                    if ui.selectable_value(&mut t.mode,m,label).changed(){t.draft.clear();t.message.clear();}
                }
                if t.mode==ShapeMode::Trace{ui.checkbox(&mut t.fine,"Больше деталей");}
            }
            ui.separator();
            if t.edit!=Edit::New{ui.label("Обведите участок поперёк границы выбранного объекта.");}
            ui.label(if t.kind.point(){"Укажите место на карте."}else{match t.mode{
                ShapeMode::Trace=>"Удерживайте левую кнопку и ведите по карте. Отпустите для завершения.",
                ShapeMode::Box=>"Потяните от одного угла до противоположного.",
                ShapeMode::Nodes=>"Щелчок добавляет вершину. Для завершения нажмите Enter или дважды щёлкните.",
            }});
            if t.kind.area()&&t.draft.len()>=3{ui.strong(format!("Обводка · {:.2} га",poly(&t.draft).unsigned_area()/10000.));}
            if t.mode==ShapeMode::Nodes&&!t.kind.point(){
                ui.horizontal(|ui|{
                    if ui.button("Шаг назад").clicked(){t.draft.pop();}
                    if ui.button("Завершить").clicked(){t.commit(&mut self.districts);}
                });
            }
            if ui.button("Отменить · Esc").clicked(){t.reset();}
            return
        }
        ui.strong(format!("Объекты на карте · {}",self.districts.len()));
        if !self.districts.is_empty(){
            ui.add(egui::TextEdit::singleline(&mut t.filter).hint_text("Найти по названию"));
            let query=t.filter.trim().to_lowercase();
            egui::ScrollArea::vertical().id_salt("tp_list").max_height(136.).show(ui,|ui|{
                for (i,x) in self.districts.iter().enumerate(){
                    if !x.name.to_lowercase().contains(&query){continue}
                    ui.horizontal(|ui|{
                        ui.colored_label(x.color(),"●");
                        if ui.selectable_label(t.selected==Some(i),&x.name).clicked(){t.selected=Some(i);t.reset();}
                    });
                }
            });
        }else{ui.label("Выберите «Функциональная зона» слева и обведите территорию на карте.");}
        ui.separator();
        if let Some(i)=t.selected.filter(|&i|i<self.districts.len()){
            let x=&mut self.districts[i];
            ui.strong(x.kind.label());
            ui.text_edit_singleline(&mut x.name);
            if ui.button(if x.note.is_empty(){"Связать с заметкой".into()}else{format!("Смыслы · {}",x.note)}).clicked(){vault.object(i,x);}
            if matches!(x.kind,Facility|Linear){
                ui.small(if self.strategy.scheme{"Местное значение муниципального района"}else{"Планируемый объект местного значения"});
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
                    for j in ids{self.districts[i].apply(&mut self.zones[j].spec);}
                    self.dirty=true;
                }
            }else if !x.kind.area()&&!x.kind.point(){
                ui.add(egui::Slider::new(&mut x.width,1.0..=500.).text("Ширина, м"));
            }
            if ui.button("Удалить объект").clicked(){self.districts.remove(i);t.selected=None;t.reset();}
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
                        }else{t.selected=Some(self.districts.len());self.districts.extend(items);t.reset();}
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
    pub fn district_legend(&self)->Vec<(&'static str,Ink)>{
        let mut rows=vec![];
        for x in &self.districts{
            let label=if x.kind==District{zone_title(x.spec.use_type)}else{x.kind.label()};
            if !rows.iter().any(|(s,_)|*s==label){rows.push((label,x.color()));}
        }
        rows
    }
    pub fn draw_districts(&self,p:&egui::Painter,project:impl Fn(Vec2)->egui::Pos2+Copy,px:f32){
        let t=&self.district_ui;
        for layer in 0..3{
            for (i,x) in self.districts.iter().enumerate(){
                if (if x.kind.area(){0}else if x.kind.point(){2}else{1})==layer{x.draw(p,project,px,1.,t.open&&t.selected==Some(i));}
            }
        }
        if t.open && (t.draw||t.drag.is_some()){
            let mut pts:Vec<_>=t.draft.iter().copied().map(project).collect();
            let kind=if t.drag.is_some(){t.selected.and_then(|i|self.districts.get(i)).map_or(t.kind,|x|x.kind)}else{t.kind};
            let c=if t.edit==Edit::Cut{Ink::from_rgb(209,55,72)}else{Ink::from_rgb(69,78,228)};
            if t.draw&&t.mode==ShapeMode::Nodes&&!pts.is_empty(){
                if let Some(q)=t.cursor{pts.push(project(q));}
            }
            if kind.area() && pts.len()>=3{
                if pts.len()<600{
                    let data:Vec<_>=pts.iter().flat_map(|q|[q.x as f64,q.y as f64]).collect();
                    if let Ok(ix)=earcutr::earcut(&data,&[],2){
                        for face in ix.chunks_exact(3){
                            p.add(egui::Shape::convex_polygon(face.iter().map(|&i|pts[i]).collect(),c.gamma_multiply(0.18),egui::Stroke::NONE));
                        }
                    }
                }
                pts.push(pts[0]);
            }
            if pts.len()>1{p.add(egui::Shape::line(pts.clone(),egui::Stroke::new(2.5_f32,c)));}
            if t.mode==ShapeMode::Nodes||t.mode==ShapeMode::Box{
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
    p.districts=read;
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
