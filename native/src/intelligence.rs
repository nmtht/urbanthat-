//! Read-only, local project summaries. Only the displayed snippets can be attached.
use super::*;

fn length(path:&[Vec2])->f64{
    path.windows(2).map(|p|p[0].distance(p[1]) as f64).sum()
}
fn area(path:&[Vec2])->String{
    if path.len()<3 {return "граница не задана".into()}
    format!("{:.2} га",poly(path).unsigned_area()/10000.)
}
fn bounds(path:&[Vec2])->Option<(Vec2,Vec2)>{
    Some((path.iter().copied().reduce(Vec2::min)?,path.iter().copied().reduce(Vec2::max)?))
}
fn spec(s:&ZoneSpec)->String{
    format!("{} · заданные параметры: высота {:.1} м, FAR {:.2}, озеленение {:.0} %, застройка {:.0} %",
        s.use_type.name(),s.height,s.far,s.green*100.,s.coverage*100.)
}
pub(crate) struct Item{
    pub title:String,pub body:String,pub extent:Option<(Vec2,Vec2)>,
}
impl Item{
    fn new(title:String,body:String,path:&[Vec2])->Self{
        Self{title:title.chars().take(144).collect(),body,extent:bounds(path)}
    }
    pub fn locate(&self,orbit:&mut Orbit){
        if let Some((lo,hi))=self.extent{
            orbit.target.x=(lo.x+hi.x)*0.5;
            orbit.target.z=(lo.y+hi.y)*0.5;
            orbit.distance=((hi-lo).max_element()*2.2).max(180.);
        }
    }
}
impl Planning{
    fn ai_overview(&self,streets:&StreetEditor)->Vec<Item>{
        let mut uses=std::collections::BTreeMap::new();
        for d in self.districts.iter().filter(|d|matches!(d.kind,districts::Kind::District)){
            *uses.entry(d.spec.use_type.name()).or_insert(0.)+=poly(&d.points).unsigned_area()/10000.;
        }
        let mix=uses.iter().map(|(k,v)|format!("{k} {v:.2} га")).collect::<Vec<_>>().join(", ");
        let mut rows=vec![Item::new("Территория".into(),format!("Площадь по границе: {}. Объектов территориального планирования: {}. Функциональные зоны (сумма контуров без исключения пересечений): {}. Зон застройки: {}.",
            area(&self.boundary),self.districts.len(),if mix.is_empty(){"нет".into()}else{mix},self.zones.len()),&self.boundary)];
        let total:f64=streets.streets.iter().map(|s|length(&s.points)).sum::<f64>().abs();
        rows.push(Item::new("Транспорт".into(),format!("Дорожных объектов: {}, сумма длин осей {:.1} м. Остановок: {}, отдельных сооружений: {}, парковочных площадок: {}.",
            streets.streets.len(),total,self.stops.len(),self.structures.len(),self.parking.len()),&[]));
        if !self.dirty && !streets.dirty && self.metrics.zones.len()==self.zones.len(){
            let z=&self.metrics.zones;
            rows.push(Item::new("ТЭП".into(),format!("По расчётным зонам застройки: зданий {}, площадь застройки {:.0} м², поэтажная площадь {:.0} м², озеленение {:.0} м². Машино-мест в проекте {}, из них доступных {}. Зон с ошибками {}.",
            z.iter().map(|m|m.buildings).sum::<usize>(),z.iter().map(|m|m.footprint).sum::<f64>().abs(),z.iter().map(|m|m.floor).sum::<f64>().abs(),
            z.iter().map(|m|m.green).sum::<f64>().abs(),self.metrics.stalls,self.metrics.accessible_stalls,z.iter().filter(|m|m.invalid).count()),&[]));
        }
        rows
    }
    pub(crate) fn ai_items(&self,streets:&StreetEditor,query:&str,territory:bool)->Vec<Item>{
        let q=query.trim().trim_start_matches('@').to_lowercase();
        let mut rows=self.ai_overview(streets);
        rows.retain(|i|i.title.to_lowercase().contains(&q));
        let ids=self.selected_ids(streets);
        let mut add=|selected:bool,item:Item|{
            if !item.title.to_lowercase().contains(&q)&&!item.body.to_lowercase().contains(&q){return}
            if selected{
                let mut item=item;
                item.title=format!("Выбрано · {}",item.title);
                rows.insert(0,item);
            }else if rows.len()<48{rows.push(item);}
        };
        for(i,x)in self.districts.iter().enumerate(){
            let measure=if x.kind.area(){area(&x.points)}else if x.kind.point(){"точка".into()}else{format!("{:.1} м",length(&x.points))};
            let mut body=format!("{} · {}",x.legend_title(),measure);
            if x.card.get().is_some(){
                for (k,v) in [("Состояние",&x.card.status),("Значение",&x.card.level),("Этап",&x.card.term)]
                    .into_iter().chain(x.card.values.iter().take(8).map(|(k,v)|(k.as_str(),v))){
                    if !v.is_empty(){body.push_str(&format!(" · {}: {}",k.chars().take(48).collect::<String>(),v.chars().take(96).collect::<String>()));}
                }
            }
            if matches!(x.kind,districts::Kind::District){body.push_str(&format!(" · {}",spec(&x.spec)));}
            add(territory&&self.district_ui.selected==Some(i),Item::new(format!("ТП {} · {}",i+1,x.name),body,&x.points));
        }
        for(i,z)in self.zones.iter().enumerate(){
            add(!territory&&ids.contains(&z.id),Item::new(format!("Зона {} · {}",i+1,z.spec.caption),format!("{} · {}",area(&z.poly),spec(&z.spec)),&z.poly));
        }
        for(i,s)in streets.streets.iter().enumerate(){
            let p=&s.profile;
            let speed=p.speed_limit_kph.map_or("не задана".into(),|v|format!("{v} км/ч"));
            add(!territory&&(ids.contains(&s.id)||streets.selected==Some(i)),Item::new(format!("Дорога {} · {}",i+1,s.name),
                format!("Ось {:.1} м, полос {}, ширина полосы {:.2} м, скорость {}, тротуар {:.1} м",length(&s.points),p.lanes,p.lane_width,speed,p.sidewalk),&s.points));
        }
        for(i,s)in self.structures.iter().enumerate(){
            let kind=match s.kind{PlanTool::Tunnel=>"Тоннель",PlanTool::Viaduct=>"Виадук",_=>"Мост"};
            add(!territory&&ids.contains(&s.id),Item::new(format!("{kind} {}",i+1),format!("Длина {:.1} м, отметка {:.1} м",s.a.distance(s.b),s.height),&[s.a,s.b]));
        }
        for(i,s)in self.stops.iter().enumerate(){
            add(!territory&&ids.contains(&s.id),Item::new(format!("Остановка {}",i+1),if s.shelter{"С павильоном"}else{"Без павильона"}.into(),&[s.p]));
        }
        for(i,p)in self.parking.iter().enumerate(){
            add(!territory&&self.parking_ids.get(i).is_some_and(|id|ids.contains(id)),Item::new(format!("Парковка {}",i+1),area(p),p));
        }
        for b in &self.buildings{
            let Some(id)=self.building_ids.get(&b.key) else{continue};
            if !ids.contains(id)&&q.is_empty(){continue}
            let mut item=Item::new(format!("Здание {id}"),format!("Этажей {}, высота {:.1} м, пятно {:.1} м²",b.count,b.height,b.footprint.unsigned_area()),&[]);
            item.extent=b.footprint.bounding_rect().map(|r|(Vec2::new(r.min().x as f32,r.min().y as f32),Vec2::new(r.max().x as f32,r.max().y as f32)));
            add(!territory&&ids.contains(id),item);
        }
        rows
    }
}
#[test]
fn project_units(){
    assert_eq!(area(&[Vec2::ZERO,Vec2::X*100.,Vec2::splat(100.),Vec2::Y*100.]),"1.00 га");
    assert_eq!(length(&[Vec2::ZERO,Vec2::new(3.,4.)]),5.);
    assert_eq!(area(&[]),"граница не задана");
}

#[test]
fn live_summary_excludes_private_notes_and_uses_current_geometry(){
    let mut plan=Planning::default();
    let streets=StreetEditor::default();
    plan.strategy.vision="private-note".into();
    plan.boundary=vec![Vec2::ZERO,Vec2::X*100.,Vec2::splat(100.),Vec2::Y*100.];
    let row=plan.ai_items(&streets,"@территория",true).remove(0);
    assert!(row.body.contains("1.00 га"));
    assert!(!row.body.contains("private-note"));
    plan.boundary.clear();
    assert!(plan.ai_items(&streets,"территория",true)[0].body.contains("не задана"));
    assert!(!plan.ai_items(&streets,"транспорт",true)[0].body.contains("-0.0"));
}

impl Planning{
    fn summary_mask(&self)->Option<(&str,&[Vec2])>{
        if let Some(x)=self.district_ui.selected.and_then(|i|self.districts.get(i)).filter(|x|x.kind.area()){
            return Some((&x.name,&x.points));
        }
        if !self.boundary.is_empty(){return Some(("Граница проекта",&self.boundary))}
        let mut places=self.districts.iter().filter(|d|d.kind==districts::Kind::Settlement);
        let x=places.next()?;
        places.next().is_none().then_some((x.name.as_str(),x.points.as_slice()))
    }
    pub(crate) fn scope_label(&self)->Option<&str>{self.summary_mask().map(|(name,_)|name)}
    pub(crate) fn scoped_numbers(&self,s:&StreetEditor)->Option<(String,String)>{
        let (name,ring)=self.summary_mask()?;
        let mask=poly(ring);
        let overlap=|fp:&Polygon<f64>|if mask.intersects(fp){mask.intersection(fp).unsigned_area()}else{0.};
        let mut n=0;
        let mut footprint=0.;
        let mut green=0.;
        let mut water=0.;
        for b in &self.buildings{
            let area=overlap(&b.footprint);
            if area>0.01{n+=1;footprint+=area;}
        }
        for f in &self.districts{
            match f.kind{
                districts::Kind::Park|districts::Kind::Forest=>green+=overlap(&poly(&f.points)),
                districts::Kind::Water=>water+=overlap(&poly(&f.points)),
                _=>{}
            }
        }
        let length:f64=s.streets.iter().flat_map(|x|x.points.windows(2)).map(|w|clipped_length(w[0],w[1],Some(&mask)) as f64).sum();
        let title=format!("Показатели по границе · {name}");
        let body=format!("Снимок текущей модели. Площадь {:.2} га. Зданий с пятном в контуре {n}, сумма пятен внутри {:.0} м². Длина осей улиц и путей {:.2} км. Полигоны озеленения {:.2} га, водоёмов {:.2} га. Перекрытия суммируются. Нули могут означать незагруженные слои. Население и жилищный фонд не определены.",
            mask.unsigned_area()/10000.,footprint,length/1000.,green/10000.,water/10000.);
        Some((title,body))
    }
}
#[test]
fn scoped_stats_use_local_boundary(){
    let mut p=Planning::default();let mut s=StreetEditor::default();
    p.boundary=vec![Vec2::ZERO,Vec2::new(100.,0.),Vec2::splat(100.),Vec2::new(0.,100.)];
    s.add(vec![Vec2::new(-100.,50.),Vec2::new(200.,50.)]);
    let (_,body)=p.scoped_numbers(&s).unwrap();
    assert!(body.contains("1.00 га")&&body.contains("0.10 км"));
}
