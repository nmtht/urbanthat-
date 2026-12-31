//! Zone allocation, procedural layouts and feasibility checks.
use super::*;

#[derive(Clone,Debug,serde::Serialize,serde::Deserialize)]
#[serde(default)]
pub struct Rules {
    pub priority:i16,
    pub landscape_gaps:bool,
    pub paths:bool,
    pub path_width:f32,
    pub house_width:f32,
    pub house_depth:f32,
    pub house_floors:u8,
    pub form:massing::Form,
    pub base:u16,
    pub interval:u16,
    pub variation:u8,
    pub accent:u8,
    pub sectional:bool,
    pub section_width:f32,
    pub divide:bool,
    pub frontage:f32,
    pub depth:f32,
    pub rotation:f32,
}
impl Default for Rules {
    fn default()->Self {Self{priority:0,landscape_gaps:false,paths:true,path_width:1.8,house_width:8.,house_depth:12.,house_floors:2,form:massing::Form::Block,base:2,interval:2,variation:0,accent:0,sectional:false,section_width:24.,divide:false,frontage:36.,depth:44.,rotation:0.}}
}

pub(super) fn order(zones:&[Zone])->Vec<usize>{
    let mut ids:Vec<_>=(0..zones.len()).collect();
    ids.sort_by_key(|&i|(std::cmp::Reverse(zones[i].spec.rules.priority),zones[i].id));
    ids
}

pub(super) fn controls(ui:&mut egui::Ui,s:&mut ZoneSpec)->bool{
    let mut changed=false;
    ui.group(|ui|{
        ui.strong("Генератор застройки 2.0");
        if s.morphology!=Morphology::Perimeter && s.use_type!=LandUse::Park{
            changed|=ui.checkbox(&mut s.rules.landscape_gaps,"Озеленить промежутки между зданиями").changed();
        }
        changed|=ui.checkbox(&mut s.rules.paths,"Дорожки от входов до проездов").changed();
        if s.rules.paths{
            changed|=ui.add(egui::Slider::new(&mut s.rules.path_width,1.2..=4.).text("Ширина дорожек, м")).changed();
        }
        if housing(s){
            changed|=ui.add(egui::Slider::new(&mut s.rules.house_width,5.0..=16.).text("Ширина секции, м")).changed();
            changed|=ui.add(egui::Slider::new(&mut s.rules.house_depth,6.0..=20.).text("Глубина секции, м")).changed();
            changed|=ui.add(egui::Slider::new(&mut s.rules.house_floors,1..=3).text("Макс. этажей")).changed();
            ui.small("Блокированные дома имеют общие стены. Отдельно стоящие сохраняют боковые отступы.");
        }
        ui.collapsing("Высота и объём",|ui|{
            use massing::Form;
            ui.horizontal_wrapped(|ui|{
                for (f,name) in [(Form::Block,"Блок"),(Form::Podium,"Стилобат"),(Form::Terrace,"Терраса"),(Form::Twin,"Пара башен"),(Form::Triple,"Три башни на стилобате"),(Form::Crown,"Завершение")]{
                    changed|=ui.selectable_value(&mut s.rules.form,f,name).changed();
                }
            });
            if s.rules.form!=Form::Block {
                changed|=ui.add(egui::Slider::new(&mut s.rules.base,1..=8).text("Этажи основания")).changed();
                if s.rules.form==Form::Terrace{changed|=ui.add(egui::Slider::new(&mut s.rules.interval,1..=6).text("Этажей в уступе")).changed();}
            }
            changed|=ui.add(egui::Slider::new(&mut s.rules.variation,0..=6).text("Разброс этажности ±")).changed();
            changed|=ui.add(egui::Slider::new(&mut s.rules.accent,0..=10).text("Доп. этажи акцента")).changed();
            ui.small("Ограничения высоты и КИТ сохраняются. Ручные настройки приоритетны.");
        });
        if s.morphology==Morphology::Perimeter{
            changed|=ui.checkbox(&mut s.rules.sectional,"Разделить секции периметра").changed();
            if s.rules.sectional{
                changed|=ui.add(egui::Slider::new(&mut s.rules.section_width,12.0..=48.).text("Секция, м")).changed();
            }
        }
        changed|=ui.add(egui::Slider::new(&mut s.rules.rotation,-90.0..=90.).text("Поворот оси, °")).changed();
        if s.morphology!=Morphology::Perimeter{
            changed|=ui.checkbox(&mut s.rules.divide,"Разделить кварталы на участки").changed();
            if s.rules.divide {
                changed|=ui.add(egui::Slider::new(&mut s.rules.frontage,10.0..=120.).text("Фронт, м")).changed();
                changed|=ui.add(egui::Slider::new(&mut s.rules.depth,15.0..=150.).text("Глубина, м")).changed();
            }
        }
        changed|=ui.add(egui::DragValue::new(&mut s.rules.priority).range(-100..=100).prefix("Приоритет ")).changed();
        ui.small("При пересечении важнее высокий приоритет, при равенстве — меньший номер зоны.");
    });
    changed
}

pub(super) fn capacity(m:&ZoneMetrics,s:&ZoneSpec)->(f64,f64,f64,f64){
    let green=f64::from(s.green).clamp(0.,1.);
    let cover=f64::from(s.coverage).clamp(0.,1.-green);
    let floors=((s.height as f64/s.floor.max(0.1) as f64)+1e-6).floor().clamp(0.,512.);
    ((m.gross*f64::from(s.far)-m.floor).max(0.),
     (m.net*cover-m.footprint).max(0.),m.net*green,floors)
}

#[test]
fn pin_charged_once(){
    let m=ZoneMetrics{gross:10000.,net:10000.,footprint:2000.,floor:8000.,..default()};
    let s=ZoneSpec{far:2.,coverage:0.5,green:0.25,height:16.,floor:3.2,..default()};
    assert_eq!(capacity(&m,&s),(12000.,3000.,2500.,5.));
}

fn grid_parts(block:&Polygon<f64>,axis:Vec2,step:Vec2)->Vec<Polygon<f64>>{
    let n=axis.perp();
    let local=map_poly(block,|p|Vec2::new(p.dot(axis),p.dot(n)));
    let Some((lo,hi))=bounds(&local) else{return vec![]};
    let size=hi-lo;
    let cells=(size/step.max(Vec2::splat(1.))).round().clamp(Vec2::ONE,Vec2::splat(64.));
    if cells==Vec2::ONE{return vec![block.clone()]}
    let mut result=Vec::new();
    for y in 0..cells.y as usize{
        for x in 0..cells.x as usize{
            let i=Vec2::new(x as f32,y as f32);
            let cell=rect(lo+size*i/cells,lo+size*(i+Vec2::ONE)/cells);
            for part in local.intersection(&cell).0{
                if part.unsigned_area()>0.01{result.push(map_poly(&part,|v|axis*v.x+n*v.y));}
            }
        }
    }
    result
}

pub(super) fn parcels(block:&Polygon<f64>,axis:Vec2,s:&ZoneSpec)->Vec<Polygon<f64>>{
    if !s.rules.divide{return vec![block.clone()]}
    grid_parts(block,axis,Vec2::new(s.rules.frontage,s.rules.depth))
}

#[test]
fn parcel_balance(){
    let p=rect(Vec2::ZERO,Vec2::new(120.,80.));
    let plots=grid_parts(&p,Vec2::X,Vec2::new(30.,40.));
    assert_eq!(plots.len(),8);
    assert!((plots.iter().map(Area::unsigned_area).sum::<f64>()-p.unsigned_area()).abs()<0.01);
}

pub(super) fn sections(ring:Vec<Polygon<f64>>,axis:Vec2,s:&ZoneSpec)->Vec<Polygon<f64>>{
    if !s.rules.sectional{return ring}
    let mut result=Vec::new();
    for wall in ring{
        let parts=grid_parts(&wall,axis,Vec2::splat(s.rules.section_width));
        for part in parts{
            if part.unsigned_area()>=32. && bounds(&part).is_some_and(|(lo,hi)|(hi-lo).min_element()>=3.){
                result.push(part);
            }
        }
    }
    result
}

#[test]
fn separate_sections_keep_courtyard_open(){
    let mut s=ZoneSpec::default();
    s.rules.sectional=true;
    let site=rect(Vec2::ZERO,Vec2::splat(120.));
    let (ring,access,garden)=perimeter_layout(&site,&s,6000.);
    let parts=sections(ring,Vec2::X,&s);
    assert!(parts.len()>4);
    let walls=area_union(parts);
    assert!(walls.intersection(&garden).unsigned_area()<0.05);
    assert!(walls.intersection(&access).unsigned_area()<0.05);
}

#[test]
fn mixed_grid_contains_slabs_and_towers(){
    let site=rect(Vec2::ZERO,Vec2::new(155.,120.));
    let s=ZoneSpec{morphology:Morphology::Hybrid,..default()};
    let mut seed=17;
    let items=candidates(&site,&s,Vec2::X,12000.,&mut seed);
    let spans:Vec<_>=items.iter().map(|p|{let (a,b)=bounds(p).unwrap();b-a}).collect();
    assert!(spans.iter().any(|d|d.x>1.5*d.y));
    assert!(spans.iter().any(|d|(d.x-d.y).abs()<0.1));
}

pub(super) fn appearance(s:Option<&ZoneSpec>,count:usize,kind:u8)->BuildingSpec{
    let mut result=BuildingSpec::new(count,kind);
    if let Some(s)=s{
        result.composition=massing::Composition::zone(s.rules.form,s.rules.base,s.rules.interval);
    }
    result
}

pub(super) fn levels(s:&ZoneSpec,fp:&Polygon<f64>,i:usize,average:f64,limit:f64)->f64{
    let r=&s.rules;
    let swing=if i.is_multiple_of(2){1.}else{-1.};
    let mixed=if s.morphology==Morphology::Hybrid{
        let d=longest_axis(fp);
        let local=map_poly(fp,|p|Vec2::new(p.dot(d),p.dot(d.perp())));
        if bounds(&local).is_some_and(|(a,b)|(b-a).x>1.5*(b-a).y){-1.}else{2.}
    }else{0.};
    let extra=if i==0{r.accent as f64}else{0.};
    let limit=if housing(s){limit.min(r.house_floors.clamp(1,3) as f64)}else{limit};
    (average+extra+swing*r.variation as f64+mixed).max(1.).min(limit)
}

pub(super) fn housing(s:&ZoneSpec)->bool{
    matches!(s.morphology,Morphology::Townhouse|Morphology::Detached)
}

pub(super) fn homes(part:&Polygon<f64>,s:&ZoneSpec,axis:Vec2)->Vec<Polygon<f64>>{
    let n=axis.perp();
    let local=map_poly(part,|v|Vec2::new(v.dot(axis),v.dot(n)));
    let Some((lo,hi))=bounds(&local)else{return vec![]};
    let side=if s.morphology==Morphology::Townhouse{0.}else{s.setback.max(2.)};
    let margin=s.setback.max(2.);
    let w=s.rules.house_width.clamp(5.,16.);
    let d=s.rules.house_depth.clamp(6.,20.);
    let span=hi-lo;
    let nx=((span.x-2.*margin+2.*side)/(w+2.*side)).floor().clamp(0.,128.) as usize;
    let ny=((span.y-2.*margin+8.)/(d+8.)).floor().clamp(0.,64.) as usize;
    let mut out=Vec::new();
    if nx==0||ny==0{return out}
    let start=lo+(span-Vec2::new(nx as f32*(w+2.*side)-2.*side,ny as f32*(d+8.)-8.))*0.5;
    for j in 0..ny{
        for i in 0..nx{
            let a=start+Vec2::new(i as f32*(w+2.*side),j as f32*(d+8.));
            let b=a+Vec2::new(w,d);
            let pad=Vec2::splat((margin-0.01).max(0.));
            if fits_parcel(&local,&rect(a-pad,b+pad)){
                out.push(map_poly(&rect(a,b),|v|axis*v.x+n*v.y));
            }
        }
    }
    out
}

#[test]
fn attached_and_detached_have_distinct_spacing(){
    let site=rect(Vec2::ZERO,Vec2::new(72.,32.));
    let mut s=ZoneSpec{morphology:Morphology::Townhouse,..default()};
    let row=homes(&site,&s,Vec2::X);
    s.morphology=Morphology::Detached;
    let detached=homes(&site,&s,Vec2::X);
    assert!(row.len()>detached.len()&&detached.len()>1);
    assert!(row[0].intersects(&row[1]));
    assert!(!detached[0].intersects(&detached[1]));
}

pub(super) fn entrances(buildings:&[BuildingRecord],land:&MultiPolygon<f64>,access:&MultiPolygon<f64>,width:f32)->Vec<([Vec2;2],Polygon<f64>)>{
    let mut result=Vec::new();
    if access.0.is_empty(){return result}
    let mut targets=vec![];
    for p in &access.0{
        for ring in std::iter::once(p.exterior()).chain(p.interiors().iter()){
            for w in ring.0.windows(2){
                targets.push((Vec2::new(w[0].x as f32,w[0].y as f32),Vec2::new(w[1].x as f32,w[1].y as f32)));
            }
        }
    }
    let half=width.clamp(1.2,4.)*0.5;
    for b in buildings{
        let mut options=Vec::new();
        for w in b.footprint.exterior().0.windows(2){
            let a=Vec2::new(w[0].x as f32,w[0].y as f32);
            let d=Vec2::new(w[1].x as f32,w[1].y as f32);
            if a.distance(d)<width+0.5{continue}
            let start=(a+d)*0.5;
            for &(u,v) in &targets{
                let end=crate::streets::closest(start,u,v);
                let dist=start.distance(end);
                if (0.25..=45.).contains(&dist){options.push((dist,start,end));}
            }
        }
        options.sort_by(|a,b|a.0.total_cmp(&b.0));
        for (_,start,end) in options.into_iter().take(24){
            let normal=(end-start).normalize().perp()*half;
            let path=poly(&[start-normal,end-normal,end+normal,start+normal]);
            if buildings.iter().any(|o|o.footprint.intersects(&path)&&o.footprint.intersection(&path).unsigned_area()>0.01){continue}
            if MultiPolygon(vec![path.clone()]).difference(land).unsigned_area()>0.02{continue}
            result.push(([start,end],path));
            break
        }
    }
    result
}

pub(super) fn authored(plan:&Planning)->std::collections::BTreeMap<u64,Vec<BuildingRecord>>{
    let mut result=std::collections::BTreeMap::<u64,Vec<BuildingRecord>>::new();
    for b in &plan.buildings{
        let Some(zone)=b.owner else{continue};
        if b.imported||plan.deleted_buildings.contains(&b.key)||plan.pinned.contains_key(&b.key){continue}
        let marked=plan.building_ids.get(&b.key).is_some_and(|id|
            plan.groups.contains_key(id)||plan.locked.contains(id)||plan.layers.member.contains_key(id));
        if marked||plan.building_overrides.contains_key(&b.key){
            result.entry(zone).or_default().push(b.clone());
        }
    }
    result
}

// Require one-to-one overlap. Reject splits, merges and matches to a known footprint.
pub(super) fn matches(old:&[BuildingRecord],new:&[(Polygon<f64>,f64)])->std::collections::BTreeMap<u64,u64>{
    let mut proposals=std::collections::BTreeMap::new();
    let mut touched=std::collections::BTreeMap::<u64,usize>::new();
    for b in old{
        let mut candidate=None;
        let mut count=0;
        let area=b.footprint.unsigned_area();
        for (fp,size) in new{
            if !fp.intersects(&b.footprint){continue}
            let common=fp.intersection(&b.footprint).unsigned_area();
            if common<0.01{continue}
            count+=1;
            let key=building_key(fp,false);
            *touched.entry(key).or_default()+=1;
            if common>=0.75*area.max(*size){candidate=Some(key);}
        }
        if let Some(key)=candidate.filter(|_|count==1){
            if key!=b.key{proposals.insert(key,b.key);}
        }
    }
    proposals.retain(|key,_|touched.get(key)==Some(&1));
    proposals
}

#[test]
fn shift_keeps_edit_but_split_does_not(){
    let b=BuildingRecord{source:None,key:99,owner:Some(1),footprint:rect(Vec2::ZERO,Vec2::splat(20.)),height:12.,floor:3.,count:4,kind:0,imported:false};
    let shifted=rect(Vec2::X,Vec2::splat(20.)+Vec2::X);
    let list=matches(std::slice::from_ref(&b),&[(shifted.clone(),400.)]);
    assert_eq!(list.get(&building_key(&shifted,false)),Some(&99));
    assert!(matches(&[b],&[(rect(Vec2::ZERO,Vec2::new(16.,20.)),320.),(rect(Vec2::new(16.,0.),Vec2::splat(20.)),80.)]).is_empty());
}

pub(super) fn issues(m:&ZoneMetrics,s:&ZoneSpec)->Vec<String>{
    let mut notes=Vec::new();
    if m.invalid{return vec!["Исправьте вершины полигона.".into()]}
    if m.overlap>0.01{notes.push(format!("Перекрытие {:.1} м² отдано другой зоне. Проверьте приоритет.",m.overlap));}
    if m.pin_conflicts>0{notes.push(format!("Закреплённых объектов с конфликтами границ, препятствий или высоты — {}.",m.pin_conflicts));}
    if m.unmatched>0{notes.push(format!("Не сопоставлено правок — {}. Отмените для проверки.",m.unmatched));}
    if m.net<=0.01{notes.push("Нет доступной площади. Проверьте границы и препятствия.".into());return notes}
    let green=m.net*f64::from(s.green);
    if green-m.green>0.1{notes.push(format!("После дорожек и дворов не хватает {:.1} м² зелени.",green-m.green));}
    if s.use_type==LandUse::Park{return notes}
    let cap=m.net*f64::from(s.coverage.min(1.-s.green));
    if m.footprint>cap+0.1{notes.push(format!("Превышение пятна на {:.1} м². Проверьте закрепления.",m.footprint-cap));}
    let mut floors=capacity(m,s).3;
    if housing(s){floors=floors.min(s.rules.house_floors as f64);}
    let target=m.gross*f64::from(s.far);
    if target>cap*floors+0.1{
        notes.push(format!("Заданный КИТ {:.2} выше расчётного предела {:.2}. Проверьте доли и высоту.",s.far,cap*floors/m.gross.max(0.01)));
    }
    if m.floor>target+0.1{notes.push(format!("Превышение цели на {:.0} м². Проверьте закрепления.",m.floor-target));}
    if target-m.floor>1.{notes.push(format!("Не освоено {:.0} м². Проверьте участки, отступы и этажность.",target-m.floor));}
    if m.fire_unconnected>0{notes.push(format!("Проездов без связи с дорогой — {}.",m.fire_unconnected));}
    if m.paths.len()<m.entrance_demand{notes.push(format!("Зданий без прямого выхода к проезду — {}.",m.entrance_demand-m.paths.len()));}
    notes
}

pub(super) fn report(ui:&mut egui::Ui,m:&ZoneMetrics,s:&ZoneSpec){
    ui.label(format!("Участков {} · дорожек {} · покрытий {:.0} м²",m.parcels.len(),m.paths.len(),m.public_area));
    if m.migrated>0{ui.label(format!("Перенесено ручных правок {}",m.migrated));}
    for note in issues(m,s){ui.colored_label(ui.visuals().warn_fg_color,note);}
}

#[test]
fn unreachable_target_is_explained(){
    let m=ZoneMetrics{net:10000.,gross:10000.,..default()};
    let s=ZoneSpec{coverage:0.4,height:16.,floor:3.2,far:3.5,..default()};
    assert!(issues(&m,&s).iter().any(|n|n.contains("расчётного предела 2.00")));
}

pub fn demo(plan:&mut Planning,streets:&mut StreetEditor){
    let mut roads=Vec::new();
    for x in [-210.,-70.,70.,210.]{
        roads.push(vec![Vec2::new(x,-150.),Vec2::new(x,150.)]);
    }
    for y in [-140.,0.,140.]{
        roads.push(vec![Vec2::new(-220.,y),Vec2::new(220.,y)]);
    }
    streets.replace(roads.into_iter().enumerate().map(|(i,points)|Street{source:None,
        id:new_id(),name:format!("Пример {}",i+1),points,profile:Profile::default(),layer:0
    }).collect());
    for (i,form) in [Morphology::Perimeter,Morphology::Towers,Morphology::Hybrid,Morphology::Townhouse,Morphology::Detached,Morphology::Corridor].into_iter().enumerate(){
        let a=Vec2::new((i%3) as f32*140.-200.,(i/3) as f32*140.-130.);
        let mut spec=ZoneSpec{caption:form.name().into(),morphology:form,height:32.,far:1.6,green:0.18,..default()};
        spec.rules.landscape_gaps=matches!(i,1|3|4);
        spec.rules.sectional=i==0;
        spec.rules.variation=if i==0{2}else{0};
        if i==1{spec.rules.form=massing::Form::Podium;}
        if i==2{spec.rules.form=massing::Form::Terrace;}
        if housing(&spec){spec.height=9.6;spec.far=0.65;}
        if i==5{spec.rules.divide=true;spec.rules.frontage=48.;}
        plan.zones.push(Zone{id:new_id(),poly:ring_points(rect(a,a+Vec2::splat(120.)).exterior()),spec});
    }
    plan.dirty=true;
}

#[cfg(test)]
fn app(plan:Planning,streets:StreetEditor)->App{
    let mut app=App::new();
    app.insert_resource(plan).insert_resource(streets)
        .init_resource::<Atlas>().init_resource::<Environment>().init_resource::<VisualLibrary>()
        .init_resource::<Assets<Mesh>>().init_resource::<Assets<Image>>().init_resource::<Assets<StandardMaterial>>()
        .add_systems(Update,rebuild_planning);
    app.world_mut().resource_mut::<Atlas>().scale=Scale::Plan;
    app
}

#[test]
fn priority_changes_allocation_not_total(){
    let mut plan=Planning::default();
    for x in [0.,50.]{
        let shape=rect(Vec2::new(x,0.),Vec2::new(x+100.,100.));
        plan.zones.push(Zone{id:new_id(),poly:ring_points(shape.exterior()),spec:ZoneSpec::preset(LandUse::Park)});
    }
    let mut a=app(plan,StreetEditor::default());
    for i in [1usize,0]{
        let mut p=a.world_mut().resource_mut::<Planning>();
        p.zones[i].spec.rules.priority+=2+i.abs_diff(1) as i16;
        p.dirty=true;
        a.update();
        let m=&a.world().resource::<Planning>().metrics.zones;
        assert!((m[i].gross-10000.).abs()<0.1);
        assert!((m[1-i].gross-5000.).abs()<0.1);
    }
}

#[test]
fn generated_neighborhood_respects_budgets(){
    let mut p=Planning::default();
    let mut s=StreetEditor::default();
    demo(&mut p,&mut s);
    let mut a=app(p,s);
    a.update();
    let p=a.world().resource::<Planning>();
    assert_eq!(p.metrics.zones.len(),6);
    for (z,m) in p.zones.iter().zip(&p.metrics.zones){
        assert!(m.buildings>0,"empty {}",z.spec.caption);
        assert!(m.floor<=m.gross*z.spec.far as f64+0.1);
        assert!(m.footprint<=m.net*z.spec.coverage as f64+0.1);
        assert!(m.green+m.footprint<=m.net+0.5);
        for b in p.buildings.iter().filter(|b|b.owner==Some(z.id)){
            assert!(b.height<=z.spec.height+0.01);
            assert!(b.footprint.difference(&poly(&z.poly)).unsigned_area()<0.01);
        }
    }
    assert!(p.metrics.zones.iter().any(|m|!m.paths.is_empty()));
}

#[test]
fn pin_does_not_change_zone_net(){
    let mut p=Planning::default();
    let mut s=StreetEditor::default();
    demo(&mut p,&mut s);
    let mut a=app(p,s);
    a.update();
    let mut p=a.world_mut().resource_mut::<Planning>();
    let zone=p.zones[1].id;
    let net=p.metrics.zones[1].net;
    let pin=p.buildings.iter().find(|b|b.owner==Some(zone)).unwrap().clone();
    let id=p.building_ids[&pin.key];
    let key=pin.key;
    p.pinned.insert(key,pin);
    p.dirty=true;
    a.update();
    let p=a.world().resource::<Planning>();
    assert!((p.metrics.zones[1].net-net).abs()<0.1);
    assert_eq!(p.building_ids[&key],id);
    assert_eq!(p.buildings.iter().filter(|b|b.key==key).count(),1);
}

#[test]
fn retain_override_after_small_translation(){
    let mut p=Planning::default();
    let site=rect(Vec2::ZERO,Vec2::new(95.,80.));
    p.zones.push(Zone{id:new_id(),poly:ring_points(site.exterior()),spec:ZoneSpec{
        morphology:Morphology::Point,green:0.,auto_fire:false,..default()
    }});
    let mut a=app(p,StreetEditor::default());
    a.update();
    let mut p=a.world_mut().resource_mut::<Planning>();
    let old=p.buildings[0].clone();
    let id=p.building_ids[&old.key];
    let mut manual=BuildingSpec::new(old.count,old.kind);
    manual.style=4;
    p.building_overrides.insert(old.key,manual);
    p.locked.insert(id);
    for v in &mut p.zones[0].poly{v.x+=0.25;}
    p.dirty=true;
    a.update();
    let p=a.world().resource::<Planning>();
    let key=p.buildings[0].key;
    assert_ne!(key,old.key);
    assert_eq!(p.building_overrides[&key].style,4);
    assert_eq!(p.building_ids[&key],id);
    assert!(p.locked.contains(&id));
    assert_eq!(p.metrics.zones[0].migrated,1);
}

#[test]
fn load_pre_generator_zone(){
    let mut json=serde_json::to_value(ZoneSpec::default()).unwrap();
    json.as_object_mut().unwrap().remove("rules");
    let restored:ZoneSpec=serde_json::from_value(json).unwrap();
    assert_eq!(restored.rules.priority,0);
    assert!(!restored.rules.divide);
}
