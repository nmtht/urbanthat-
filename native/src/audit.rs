//! Local, read-only spatial checks. No prompt, credentials or model calls in this module.
use super::*;
use districts::Kind;
use std::{hash::{Hash,Hasher},sync::{Mutex,mpsc}};
use egui::Color32 as Ink;
type Shape=MultiPolygon<f64>;
const EPS:f64=0.01;
const MAX_ROWS:usize=300;
const DENSITY:&str="СП 42.13330.2026 · п. 6.2.5, табл. Б.1";
const PARKING:&str="181-ФЗ · ч. 9 ст. 15";
pub(crate) const TITLE:&str="Пространственный анализ · снимок";
const PROFILES:[(&str,f64,f64);11]=[
    ("Без сравнения",0.,0.),
    ("Жильё · от 9 этажей",0.4,1.2),
    ("Жильё · до 4 или 5–8 этажей",0.4,0.8),
    ("Блокированные дома",0.3,0.6),
    ("Индивидуальные дома",0.2,0.4),
    ("Многофункциональная деловая",1.,3.),
    ("Специализированная общественная",0.8,2.4),
    ("Курортная зона, зона отдыха",0.5,1.6),
    ("Промышленная",0.8,2.4),
    ("Научно-производственная",0.6,1.),
    ("Коммунально-складская",0.6,1.8)
];

#[derive(Default,Clone,Copy,PartialEq,Debug)]
enum Scope { #[default] All, Project, District(usize), Zone(usize) }
impl Scope{
    fn preferred(p:&Planning,territory:bool)->Self{
        let d=p.district_ui.selected.filter(|i|p.districts.get(*i).is_some_and(|x|x.kind.area())).map(Self::District);
        let z=match p.selected{Some(Pick::Zone(i))=>Some(Self::Zone(i)),Some(Pick::Boundary)=>Some(Self::Project),_=>None};
        let picked=if territory{d.or(z)}else{z.or(d)};
        if let Some(choice)=picked{return choice}
        if !p.boundary.is_empty(){return Self::Project}
        let mut places=p.districts.iter().enumerate().filter(|(_,x)|x.kind==Kind::Settlement);
        match (places.next(),places.next()){(Some((i,_)),None)=>Self::District(i),_=>Self::All}
    }
    fn resolve(self,p:&Planning)->Option<(String,&[Vec2])>{
        match self{
            Self::All=>Some(("Вся модель".into(),&[])),
            Self::Project=>(!p.boundary.is_empty()).then_some(("Граница проекта".into(),p.boundary.as_slice())),
            Self::District(i)=>{let x=p.districts.get(i)?;x.kind.area().then(||(format!("{} · №{} {}",x.name.chars().take(38).collect::<String>(),i+1,x.kind.label()),x.points.as_slice()))},
            Self::Zone(i)=>{let z=p.zones.get(i)?;Some((format!("Квартал №{} · {}",i+1,z.spec.use_type.name()),&z.poly))}
        }
    }
}

#[derive(Clone,Copy,PartialEq)]
struct Options{scope:Scope,profile:usize,public:bool,target:usize,radius:u32}
impl Default for Options{
    fn default()->Self{Self{scope:Scope::All,profile:0,public:false,target:0,radius:500}}
}
const TARGETS:[&str;3]=["Не проверять","Остановки","Школы"];
// Rebuild the fingerprint only after the editor has regenerated the model.
// Changing the camera or the choice of visible layers does not change it.
pub(super) fn fingerprint(p:&Planning,s:&StreetEditor)->u64{
    let mut h=std::collections::hash_map::DefaultHasher::new();
    let path=|h:&mut std::collections::hash_map::DefaultHasher,v:&[Vec2]|{
        v.len().hash(h);for q in v{q.x.to_bits().hash(h);q.y.to_bits().hash(h);}
    };
    path(&mut h,&p.boundary);
    for d in &p.districts{
        d.name.hash(&mut h);(d.kind as u8).hash(&mut h);
        d.card.get().map(|k|k.id).hash(&mut h);path(&mut h,&d.points);
    }
    for z in &p.zones{(z.spec.use_type as u8).hash(&mut h);path(&mut h,&z.poly);}
    for a in &p.audit_plates{a.to_bits().hash(&mut h);}
    for b in &p.buildings{
        b.key.hash(&mut h);b.count.hash(&mut h);b.imported.hash(&mut h);b.height.to_bits().hash(&mut h);
        for c in b.footprint.coords_iter(){c.x.to_bits().hash(&mut h);c.y.to_bits().hash(&mut h);}
    }
    for lot in &p.parking {path(&mut h,lot)}
    p.metrics.parking_lots.hash(&mut h);
    for stop in &p.stops{path(&mut h,&[stop.p]);}
    for st in &s.streets{path(&mut h,&st.points);}
    h.finish()
}
use geo::CoordsIter;

struct Snapshot{
    name:String,ring:Vec<Vec2>, opts:Options, stamp:u64,
    buildings:Vec<BuildingRecord>,plates:Vec<f64>,areas:Vec<(usize,Kind,Vec<Vec2>)>,
    roads:Vec<Vec<Vec2>>,lots:Vec<(Vec<Vec2>,Option<[usize;2]>)>,points:Vec<Vec2>
}
impl Snapshot{
    fn capture(p:&Planning,s:&StreetEditor,opts:Options)->Result<Self,&'static str>{
        if p.dirty||s.dirty||p.last_revision!=s.revision{return Err("Идёт пересчёт модели. Повторите после обновления.")}
        let (name,ring)=opts.scope.resolve(p).ok_or("Выберите существующий контур.")?;
        if opts.scope!=Scope::All&&!valid(ring){return Err("Проверьте границу. Нужен замкнутый контур без самопересечений.")}
        if opts.profile>0 && opts.scope==Scope::All{return Err("Для сравнения плотности выберите границу.")}
        let mut points=vec![];
        if opts.target==1{points.extend(p.stops.iter().map(|x|x.p));}
        let mut areas=vec![];
        for (i,d) in p.districts.iter().enumerate(){
            if matches!(d.kind,Kind::District|Kind::Park|Kind::Water){areas.push((i,d.kind,d.points.clone()));}
            if opts.target>0 && d.kind==Kind::Facility && d.card.get().is_some_and(|x|x.id==if opts.target==1{"stop"}else{"school"}){
                if let Some(pt)=d.points.first(){points.push(*pt);}
            }
        }
        Ok(Self{name,opts,stamp:p.audit_stamp,ring:ring.to_vec(),buildings:p.buildings.clone(),plates:p.audit_plates.clone(),areas,
            roads:s.streets.iter().map(|x|x.points.clone()).collect(),
            lots:p.parking.iter().enumerate().map(|(i,x)|(x.clone(),p.metrics.parking_lots.get(i).copied())).collect(),points})
    }
}
#[derive(Clone,Copy,PartialEq)]
enum Group{Overlap,Reach,Parking,Density}
struct Finding{group:Group,text:String,shape:Shape,link:Option<[Vec2;2]>}
struct Report{
    stamp:u64,opts:Options,name:String,summary:String,checks:Vec<String>,
    rows:Vec<Finding>,counts:[usize;4],boundary:Shape
}
impl Report{
    fn push(&mut self,group:Group,text:String,shape:&Shape,link:Option<[Vec2;2]>){
        let n=&mut self.counts[group as usize];*n+=1;
        if *n<=MAX_ROWS {self.rows.push(Finding{group,text,shape:shape.clone(),link});}
    }
    fn text(&self,limit:usize)->String{
        let mut out=format!("{}\n{}\n{}\nЗамечания · пересечения {}, вне радиуса {}, парковки {}, плотность {}.\n",
            self.name,self.summary,self.checks.join("\n"),self.counts[0],self.counts[1],self.counts[2],self.counts[3]);
        for row in self.rows.iter().take(limit){out.push_str(&row.text);out.push('\n');}
        let n=self.counts.iter().sum::<usize>();
        if n>self.rows.len().min(limit){out.push_str(&format!("Показаны первые {} из {n}.\n",self.rows.len().min(limit)));}
        out.push_str("Эскизная оценка по загруженным данным. Применимость условий и исключения проверяются отдельно. Не является заключением о соответствии.");
        out
    }
}
fn shape(p:Polygon<f64>)->Shape{MultiPolygon(vec![p])}
fn clip_to(p:Polygon<f64>,mask:Option<&Polygon<f64>>)->Shape{
    match mask{None=>shape(p),Some(m) if m.intersects(&p)=>m.intersection(&p),_=>MultiPolygon(vec![])}
}
// Union in a balanced tree so adjacent / nested objects are counted once.
fn union(mut v:Vec<Shape>)->Shape{
    if v.is_empty(){return MultiPolygon(vec![])}
    v.sort_by(|a,b|a.bounding_rect().unwrap().min().x.total_cmp(&b.bounding_rect().unwrap().min().x));
    while v.len()>1{
        let mut iter=v.into_iter();v=vec![];
        while let Some(a)=iter.next(){v.push(if let Some(b)=iter.next(){a.union(&b)}else{a});}
    }
    v.pop().unwrap()
}
fn quota(n:usize)->usize{n.div_ceil(10).max(1)}
fn assess(r:&mut Report,n:usize,ground:f64,floors:f64,area:f64){
    if r.opts.profile==0{r.checks.push("Профиль плотности не выбран.".into());return}
    let (name,k,kp)=PROFILES[r.opts.profile];
    r.checks.push(format!("{DENSITY} · {name}. Предельные КЗ {k:.2}, КПЗ {kp:.2}."));
    if n==0||area<=0.{r.checks.push("Нет данных для оценки плотности.".into());return}
    for (key,value,max) in [("КЗ",ground/area,k),("КПЗ",floors/area,kp)]{
        if value>max+1e-8{
            let border=r.boundary.clone();
            r.push(Group::Density,format!("{key} {value:.4} выше {max:.2} · превышение {:.1} м² по модели",(value-max)*area),&border,None);
        }else{r.checks.push(format!("{key} {value:.4} · в пределах выбранного ориентира {max:.2}."));}
    }
    r.checks.push("Базовые значения без повышающих исключений. Для жилья и деловых зон проверьте границы элемента планировочной структуры и обеспеченность инфраструктурой.".into());
}

fn pairs(rows:&[(usize,Shape)],label:&str,r:&mut Report)->Result<(),&'static str>{
    let mut boxes=rows.iter().filter_map(|(id,g)|Some((g.bounding_rect()?,id,g))).collect::<Vec<_>>();
    boxes.sort_by(|a,b|a.0.min().x.total_cmp(&b.0.min().x));
    let mut budget=2_000_000;
    for (i,(a,id,x)) in boxes.iter().enumerate(){
        for (b,other,y) in &boxes[i+1..]{
            if b.min().x>=a.max().x{break}
            if budget==0{return Err("Слишком много пар для проверки. Выберите меньшую территорию.")}
            budget-=1;
            if a.max().y<=b.min().y||b.max().y<=a.min().y{continue}
            let hit=x.intersection(y);
            let area=hit.unsigned_area();
            if area>EPS{r.push(Group::Overlap,format!("{label} №{id} и №{other} · {area:.2} м²"),&hit,None);}
        }
    }
    Ok(())
}
fn calculate(x:Snapshot)->Result<Report,&'static str>{
    let mask=(!x.ring.is_empty()).then(||poly(&x.ring));
    let m=mask.as_ref();
    let mut r=Report{stamp:x.stamp,opts:x.opts,name:x.name,summary:String::new(),checks:vec![],counts:[0;4],rows:vec![],boundary:mask.clone().map(shape).unwrap_or(MultiPolygon(vec![]))};
    let (mut green,mut water,mut zones)=(vec![],vec![],vec![]);
    for (i,kind,v) in x.areas{
        let part=clip_to(poly(&v),m);
        if part.unsigned_area()<=EPS{continue}
        match kind{Kind::Park=>green.push(part),Kind::Water=>water.push(part),Kind::District=>zones.push((i+1,part)),_=>{}}
    }
    pairs(&zones,"Функциональные зоны",&mut r)?;
    let zones_n=zones.len();
    let zoned=union(zones.into_iter().map(|(_,g)|g).collect()).unsigned_area();
    let green=union(green);
    let water=union(water);
    let mut footprints=vec![];
    let mut floors=0.;
    let mut partial=0;
    let mut imported=0;
    let mut peak=0_f32;
    let mut furthest=0_f32;
    let tree=rstar::RTree::bulk_load(x.points.iter().map(|p|p.to_array()).collect::<Vec<_>>());
    for (i,b) in x.buildings.iter().enumerate(){
        let total=b.footprint.unsigned_area();
        let g=clip_to(b.footprint.clone(),m);
        let a=g.unsigned_area();
        if a<=EPS||total<=EPS{continue}
        if b.imported{imported+=1;}
        if total-a>EPS{partial+=1;}
        peak=peak.max(b.height);
        floors+=x.plates.get(i).copied().unwrap_or(total*b.count as f64)*(a/total).min(1.);
        if !water.0.is_empty() && water.intersects(&g){
            let hit=water.intersection(&g);
            let area=hit.unsigned_area();
            if area>EPS{r.push(Group::Overlap,format!("Здание №{} и водоём · {area:.2} м²",i+1),&hit,None);}
        }
        if x.opts.target>0{
            let rect=g.bounding_rect().unwrap();
            let from=Vec2::new(rect.center().x as f32,rect.center().y as f32);
            if let Some(q)=tree.nearest_neighbor(&from.to_array()){
                let to=Vec2::from_array(*q);
                let dist=from.distance(to);
                furthest=furthest.max(dist);
                if dist>x.opts.radius as f32{
                    r.push(Group::Reach,format!("Здание №{} · {:.1} м по прямой",i+1,dist),&g,Some([from,to]));
                }
            }
        }
        footprints.push((i+1,g));
    }
    pairs(&footprints,"Здания",&mut r)?;
    let n=footprints.len();
    let ground=union(footprints.into_iter().map(|(_,g)|g).collect()).unsigned_area();
    let km=x.roads.iter().flat_map(|v|v.windows(2)).map(|w|clipped_length(w[0],w[1],m) as f64).sum::<f64>()/1000.;
    let total=m.map_or(0.,Area::unsigned_area);
    if total>0.{
        r.summary=format!("Территория {:.2} га · функциональных зон {zones_n} · покрытие зонами {:.1} %\n",total/10000.,100.*zoned/total);
        if n>0{r.summary.push_str(&format!("КЗ {:.4} · КПЗ ≈ {:.4} · оси улиц и путей {:.2} км/км²\n",ground/total,floors/total,km*1e6/total));}
    }else{r.summary=format!("Функциональных зон {zones_n} · площадь зон {:.2} га. Для коэффициентов задайте границу.\n",zoned/10000.);}
    r.summary.push_str(&format!("Зданий {n} · из них импортировано {imported} · пятна {:.0} м² · поэтажная площадь ≈ {:.0} м² · макс. высота {:.1} м\nУлицы и пути {km:.2} км · озеленение {:.2} га · водоёмы {:.2} га",ground,floors,peak,green.unsigned_area()/10000.,water.unsigned_area()/10000.));
    r.checks.push(format!("Площади объединены внутри слоя. Оси суммируются. У {partial} зданий на границе площадь этажей оценена по доле пятна. Этажность импорта может быть расчётной. Нули не подтверждают отсутствие объектов."));
    if r.counts[0]>0{r.checks.push("Проверьте пересечения. Совпадающие здания могут завышать сумму площадей этажей.".into());}
    assess(&mut r,n,ground,floors,total);
    if x.opts.public{
        let (mut checked,mut missing,mut deficit,mut edge)=(0,0,0,0);
        for (i,(v,data)) in x.lots.iter().enumerate(){
            let lot=poly(v);
            let part=clip_to(lot.clone(),m);
            if part.unsigned_area()<=EPS{continue}
            if lot.unsigned_area()-part.unsigned_area()>EPS{edge+=1;continue}
            let Some([all,accessible])=*data else{missing+=1;continue};
            if all==0||accessible>all{missing+=1;continue}
            checked+=1;
            let need=quota(all);
            if accessible<need{
                deficit+=need-accessible;
                r.push(Group::Parking,format!("Парковка №{} · всего {all}, для инвалидов {accessible}, требуется {need}",i+1),&part,None);
            }
        }
        r.checks.push(format!("{PARKING} · все площадки приняты за общедоступные. Минимум 10 %, хотя бы одно на каждой. Проверено {checked}, дефицит {deficit} мест. Нет данных {missing}, исключено на границе {edge}. Бесплатность и устройство мест не проверены."));
    }else{r.checks.push("Парковки общего пользования не выбраны для проверки.".into());}
    if x.opts.target>0{
        let msg=if tree.size()==0||n==0{"Недостаточно данных о зданиях или точках.".to_string()}else{format!("Вне радиуса {} из {n}, максимум {furthest:.1} м.",r.counts[1])};
        r.checks.push(format!("{} · проектный радиус {} м, включая точки за границей. {msg} От центра габаритов пятна по прямой. Путь по сети и нормативная доступность не оценивались.",TARGETS[x.opts.target],x.opts.radius));
    }
    r.rows.sort_by_key(|row|match row.group{Group::Density=>0,Group::Parking=>1,Group::Overlap=>2,Group::Reach=>3});
    Ok(r)
}

#[cfg(test)]
mod tests{
    use super::*;
    fn rect(x:f32,y:f32,w:f32,h:f32)->Vec<Vec2>{vec![Vec2::new(x,y),Vec2::new(x+w,y),Vec2::new(x+w,y+h),Vec2::new(x,y+h)]}
    fn house(x:f32)->BuildingRecord{BuildingRecord{key:x as u64,owner:None,footprint:poly(&rect(x,0.,10.,10.)),height:12.,floor:3.,count:4,kind:0,imported:false}}
    fn sample()->Snapshot{Snapshot{name:"Тест".into(),ring:rect(0.,0.,20.,20.),opts:Options{scope:Scope::Project,..Default::default()},stamp:3,buildings:vec![],plates:vec![],areas:vec![],roads:vec![],lots:vec![],points:vec![]}}
    #[test]fn clip_union_touch_and_crossing(){
        let mut x=sample();
        x.buildings=vec![house(0.),house(5.),house(15.),house(30.)];
        x.plates=vec![300.,400.,400.,400.];
        x.areas=vec![(0,Kind::Water,rect(1.,1.,2.,2.)),(1,Kind::District,rect(0.,0.,18.,20.)),(2,Kind::District,rect(8.,0.,20.,20.))];
        x.roads=vec![vec![Vec2::new(-100.,5.),Vec2::new(120.,5.)]];
        let r=calculate(x).unwrap();
        assert_eq!(r.counts,[3,0,0,0]);
        for token in ["КЗ 0.5000","КПЗ ≈ 2.2500","покрытие зонами 100.0 %","0.02 км","Зданий 3"]{assert!(r.summary.contains(token),"{}",r.summary);}
    }
    #[test]fn quota_per_lot_and_only_whole_lots(){
        let mut x=sample();
        x.lots=vec![(rect(0.,0.,6.,6.),Some([11,1])),(rect(7.,0.,6.,6.),Some([10,2])),(rect(19.,0.,6.,6.),Some([10,0]))];
        assert_eq!(calculate(sample()).unwrap().counts[2],0);
        x.opts.public=true;
        let r=calculate(x).unwrap();
        assert_eq!(r.counts,[0,0,1,0]);
        assert!(r.text(4).contains("требуется 2"));
        assert_eq!([quota(1),quota(10),quota(11),quota(101)],[1,1,2,11]);
    }
    #[test]fn profile_requires_explicit_choice_and_data(){
        let mut x=sample();x.opts.profile=4;
        assert!(calculate(x).unwrap().text(4).contains("Нет данных для оценки"));
        let mut x=sample();x.buildings=vec![house(0.)];
        assert_eq!(calculate(x).unwrap().counts[3],0);
        let mut x=sample();x.buildings=vec![house(0.)];x.opts.profile=4;
        assert_eq!(calculate(x).unwrap().counts[3],2);
    }
    #[test]fn destination_outside_and_threshold(){
        for (offset,expected) in [(50.,0),(51.,1)]{
            let mut x=sample();x.buildings=vec![house(0.)];x.opts.target=2;x.opts.radius=50;
            x.points=vec![Vec2::new(5.+offset,5.),Vec2::new(90.,90.)];
            let r=calculate(x).unwrap();assert_eq!(r.counts[1],expected);
        }
    }
    #[test]fn fingerprint_and_invalid_scope(){
        let mut p=Planning::default();let mut s=StreetEditor::default();
        p.dirty=false;s.dirty=false;p.last_revision=s.revision;
        let before=fingerprint(&p,&s);p.boundary=rect(0.,0.,25.,25.);
        assert_ne!(before,fingerprint(&p,&s));
        assert_eq!(Scope::preferred(&p,true),Scope::Project);
        assert!(Snapshot::capture(&p,&s,Options{scope:Scope::Zone(55),..Default::default()}).is_err());
    }
}
