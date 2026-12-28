use super::*;
use egui::Color32 as Ink;
use serde::{Serialize,Deserialize};
use serde_json::{Value,json};
#[derive(Clone,Copy,PartialEq,Eq,Default,Serialize,Deserialize,Debug)]
pub enum Kind{#[default]District,Park,Water,Greenway,Stream,Axis,Hub}
use Kind::*;
const TYPES:[Kind;7]=[District,Park,Water,Greenway,Stream,Axis,Hub];
impl Kind{
    pub fn area(self)->bool{matches!(self,District|Park|Water)}
    pub fn label(self)->&'static str{match self{District=>"Район",Park=>"Зелёное ядро",Water=>"Водоём",Greenway=>"Зелёный коридор",Stream=>"Водоток",Axis=>"Стратегическая ось",Hub=>"Центр"}}
}
#[derive(Clone,Serialize,Deserialize)]
pub struct Feature{
    pub points:Vec<Vec2>,pub kind:Kind,pub name:String,
    pub spec:ZoneSpec,pub width:f32,
}
impl Feature{
    fn new(kind:Kind,points:Vec<Vec2>,name:String)->Self{
        Self{kind,points,name,width:20.,spec:default()}
    }
    pub fn valid(&self)->bool{
        let p=&self.points;
        p.len()<=5000 && p.iter().all(|v|v.is_finite()&&v.abs().max_element()<5e7)&&
        (if self.kind.area(){valid(p)&&precision::simple_ring(p)}else if self.kind==Hub{p.len()==1}else{p.len()>1&&p.windows(2).all(|x|x[0]!=x[1])})&&
        self.width>0.&&self.width<=5000.&&self.spec.height>0.&&self.spec.height<=1000.&&(0.0..=50.).contains(&self.spec.far)&&(0.0..=1.).contains(&self.spec.green)&&(0.0..=1.).contains(&self.spec.coverage)
    }
    pub fn apply(&self,z:&mut ZoneSpec){
        z.use_type=self.spec.use_type;z.height=self.spec.height;z.far=self.spec.far;
        z.green=self.spec.green;z.coverage=self.spec.coverage;
    }
    pub fn color(&self)->Ink{
        let c=match self.kind{
            Park=>[141,197,91],Water=>[101,195,220],Greenway=>[89,154,65],Stream=>[37,153,196],
            Axis=>[83,58,151],Hub=>[211,45,129],
            District=>match self.spec.use_type{
                LandUse::Residential=>[246,193,89],LandUse::Mixed=>[241,131,75],LandUse::Park=>[95,186,148],
                LandUse::Commercial=>[214,93,142],LandUse::Public=>[120,109,211],LandUse::Industrial=>[139,146,180],
            }
        };Ink::from_rgb(c[0],c[1],c[2])
    }
    pub fn draw(&self,p:&egui::Painter,project:impl Fn(Vec2)->egui::Pos2,px:f32,unit:f32,selected:bool){
        let color=self.color();
        let pts:Vec<_>=self.points.iter().copied().map(project).collect();
        if pts.is_empty(){return}
        let line=|a,b,w,c|{p.line_segment([a,b],egui::Stroke::new(w,c));};
        let square=|q,d,c|{p.rect_filled(egui::Rect::from_center_size(q,egui::Vec2::splat(d)),0.,c);};
        if self.kind.area(){
            let rgb=color.to_array();
            let fill=Ink::from_rgba_unmultiplied(rgb[0],rgb[1],rgb[2],if self.kind==District{76}else{148});
            let xy:Vec<_>=pts.iter().flat_map(|q|[q.x as f64,q.y as f64]).collect();
            if let Ok(ix)=earcutr::earcut(&xy,&[],2){
                for t in ix.chunks_exact(3){p.add(egui::Shape::convex_polygon(t.iter().map(|&i|pts[i]).collect(),fill,egui::Stroke::NONE));}
            }
            for i in 0..pts.len(){line(pts[i],pts[(i+1)%pts.len()],unit*1.6,color);}
        }else if self.kind==Hub{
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
        if selected{for &q in &pts{square(q,7.*unit,Ink::WHITE);square(q,4.*unit,color);}}
        if !self.name.is_empty(){
            let q=egui::Rect::from_points(&pts).center()-egui::vec2(0.,if self.kind==Hub{21.*unit}else{0.});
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
#[derive(Default)]
pub struct Panel{
    pub open:bool,kind:Kind,draw:bool,draft:Vec<Vec2>,selected:Option<usize>,path:String,local:bool,
    message:String,move_vertex:Option<usize>,as_zone:bool,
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
            if kind.area()!=base.area()||(kind==Hub)!=(base==Hub){return Err("Тип геометрии не совпадает".into())}
            let mut item=Feature::new(kind,pts,props["name"].as_str().unwrap_or(kind.label()).into());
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
        let (typ,coords)=if x.kind.area(){pts.push(pts[0].clone());("Polygon",json!([pts]))}else if x.kind==Hub{("Point",pts[0].clone())}else{("LineString",json!(pts))};
        features.push(json!({"type":"Feature","properties":{"name":x.name,"ut_kind":x.kind,"use":x.spec.use_type,"far":x.spec.far,"height":x.spec.height,"green":x.spec.green,"coverage":x.spec.coverage,"width":x.width},"geometry":{"type":typ,"coordinates":coords}}));
    }
    Ok(json!({"type":"FeatureCollection","features":features}).to_string())
}

impl Planning{
    pub fn district_input(&mut self,ctx:&egui::Context,o:&Orbit){
        let t=&mut self.district_ui;
        if ctx.input(|i|i.key_pressed(egui::Key::Escape)){t.draw=false;t.draft.clear();t.move_vertex=None;return}
        if ctx.is_pointer_over_area(){return}
        let Some(q)=ctx.input(|i|i.pointer.interact_pos().filter(|_|i.pointer.primary_clicked())) else{return};
        let delta=q-ctx.screen_rect().center();
        let point=o.target.xz()+Vec2::new(delta.x,delta.y)*(o.distance*0.83/ctx.screen_rect().height());
        if let Some(i)=t.move_vertex.take(){
            if let Some(item)=t.selected.and_then(|j|self.districts.get_mut(j)){
                let old=item.points[i];item.points[i]=point;
                if !item.valid(){item.points[i]=old;t.message="Недопустимый сдвиг".into();}
            }
        }else if t.draw{
            if t.kind==Hub{t.draft.clear();}
            t.draft.push(point);
        }else{
            t.selected=self.districts.iter().rposition(|x|x.kind.area()&&poly(&x.points).contains(&geo::Point::new(point.x as f64,point.y as f64)));
        }
    }
    pub fn district_panel(&mut self,ui:&mut egui::Ui,origin:Option<[f64;2]>,orbit:&mut Orbit){
        let t=&mut self.district_ui;
        ui.heading("Районирование");
        ui.horizontal_wrapped(|ui|{
            for k in TYPES{
                if ui.selectable_label(t.draw&&t.kind==k,k.label()).clicked(){
                    t.kind=k;t.draft.clear();t.draw=true;t.selected=None;t.message.clear();t.move_vertex=None;
                }
            }
        });
        if t.draw{
            ui.small(format!("Точек {} · щелчок добавляет · Esc отменяет",t.draft.len()));
            ui.horizontal(|ui|{
                if ui.button("Назад").clicked(){t.draft.pop();}
                if ui.button("Завершить").clicked(){
                    let x=Feature::new(t.kind,t.draft.clone(),format!("{} {}",t.kind.label(),self.districts.len()+1));
                    if x.valid(){t.selected=Some(self.districts.len());self.districts.push(x);t.draw=false;t.draft.clear();t.message.clear();}
                    else{t.message="Проверьте число точек и пересечения".into();}
                }
            });
        }
        ui.separator();
        for (i,x) in self.districts.iter().enumerate(){
            if ui.selectable_label(t.selected==Some(i),egui::RichText::new(format!("{} · {}",x.kind.label(),x.name)).color(x.color())).clicked(){
                t.selected=Some(i);t.move_vertex=None;t.draw=false;t.draft.clear();
            }
        }
        if let Some(i)=t.selected.filter(|&i|i<self.districts.len()){
            let x=&mut self.districts[i];
            ui.text_edit_singleline(&mut x.name);
            if ui.button("Показать на карте").clicked(){
                let lo=x.points.iter().copied().reduce(Vec2::min).unwrap();
                let hi=x.points.iter().copied().reduce(Vec2::max).unwrap();
                orbit.target.x=(lo.x+hi.x)*0.5;orbit.target.z=(lo.y+hi.y)*0.5;orbit.distance=((hi-lo).max_element()*2.2).max(200.);
            }
            ui.collapsing("Изменить вершины",|ui|{
                ui.small("Выберите вершину и укажите новое положение.");
                ui.horizontal_wrapped(|ui|{for n in 0..x.points.len(){
                    if ui.selectable_label(t.move_vertex==Some(n),format!("{}",n+1)).clicked(){t.move_vertex=Some(n);}
                }});
            });
            if x.kind.area(){ui.label(format!("{:.2} га",poly(&x.points).unsigned_area()/10000.));}
            if x.kind==District{
                ui.horizontal_wrapped(|ui|{
                    for use_type in [LandUse::Residential,LandUse::Mixed,LandUse::Commercial,LandUse::Public,LandUse::Industrial,LandUse::Park]{
                        if ui.selectable_label(x.spec.use_type==use_type,use_type.name()).clicked(){x.spec=ZoneSpec::preset(use_type);}
                    }
                });
                ui.add(egui::Slider::new(&mut x.spec.height,3.0..=300.).text("Высота, м"));
                ui.add(egui::Slider::new(&mut x.spec.far,0.0..=15.).text("КИТ"));
                ui.add(egui::Slider::new(&mut x.spec.green,0.0..=1.).text("Доля озеленения"));
                ui.add(egui::Slider::new(&mut x.spec.coverage,0.0..=1.).text("Доля застройки"));
                ui.small("Новые зоны наследуют параметры наименьшего охватывающего района.");
                let ids:Vec<_>=self.zones.iter().enumerate().filter(|(_,z)|!self.locked.contains(&z.id)&&parent(&self.districts,&z.poly).is_some_and(|p|std::ptr::eq(p,&self.districts[i]))).map(|(i,_)|i).collect();
                if ui.button(format!("Применить к свободным зонам ({})",ids.len())).clicked(){
                    for j in ids{self.districts[i].apply(&mut self.zones[j].spec);}
                    self.dirty=true;
                }
            }else if !x.kind.area()&&x.kind!=Hub{
                ui.add(egui::Slider::new(&mut x.width,1.0..=500.).text("Ширина, м"));
            }
            if ui.button("Удалить объект").clicked(){self.districts.remove(i);t.selected=None;t.move_vertex=None;}
        }
        ui.separator();
        ui.strong("Путь к GeoJSON");
        ui.text_edit_singleline(&mut t.path);
        ui.checkbox(&mut t.local,"Локальные метры (X на восток, Y на юг)");
        ui.checkbox(&mut t.as_zone,"Обмен полигонами зон");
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
                        }else{t.selected=Some(self.districts.len());self.districts.extend(items);t.move_vertex=None;t.draw=false;t.draft.clear();}
                        format!("Импортировано {count}")
                    }
                    Err(e)=>e,
                };
            }
            if ui.button("Экспорт в новый файл").clicked(){
                use std::io::Write;
                let zones;
                let src=if t.as_zone{zones=self.zones.iter().map(|z|Feature{kind:District,points:z.poly.clone(),name:z.spec.caption.clone(),spec:z.spec.clone(),width:1.}).collect::<Vec<_>>();&zones}else{&self.districts};
                t.message=encode(src,origin,t.local).and_then(|data|std::fs::File::create_new(t.path.trim()).and_then(|mut f|f.write_all(data.as_bytes())).map_err(|e|e.to_string())).map_or_else(|e|e,|_|"Сохранено".into());
            }
        });
        ui.label(&t.message);
    }
    pub fn district_legend(&self)->Vec<(&'static str,Ink)>{
        let mut rows=vec![];
        for x in &self.districts{
            let label=if x.kind==District{x.spec.use_type.name()}else{x.kind.label()};
            if !rows.iter().any(|(s,_)|*s==label){rows.push((label,x.color()));}
        }
        rows
    }
    pub fn draw_districts(&self,p:&egui::Painter,project:impl Fn(Vec2)->egui::Pos2+Copy,px:f32){
        let t=&self.district_ui;
        for layer in 0..3{
            for (i,x) in self.districts.iter().enumerate(){
                if (if x.kind.area(){0}else if x.kind==Hub{2}else{1})==layer{x.draw(p,project,px,1.,t.open&&t.selected==Some(i));}
            }
        }
        if t.open{
            for w in t.draft.windows(2){p.line_segment([project(w[0]),project(w[1])],egui::Stroke::new(2_f32,Ink::BLUE));}
            for &q in &t.draft{p.circle_filled(project(q),4.,Ink::BLUE);}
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
