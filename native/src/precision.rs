use super::*;

impl Planning {
    pub fn snap_street_vertex(&self,p:Vec2,s:&StreetEditor,i:usize)->Vec2{
        self.precise(p,s,Some(Pick::Street(i)),false)
    }

    pub(super) fn precise(&self,p:Vec2,s:&StreetEditor,skip:Option<Pick>,edges:bool)->Vec2{
        if !s.snap_enabled {return p}
        let road=if let Some(Pick::Street(i))=skip{Some(i)}else{None};
        let (mut best,mut cost)=s.snap_candidate(p,road,edges);
        let mut offer=|q:Vec2,weight:f32|{
            let d=q.distance(p);
            if d<=s.snap_radius && d*weight<cost {best=q;cost=d*weight;}
        };
        let mut local=Vec::new();
        let mut path=|pts:&[Vec2],closed:bool|{
            if pts.len()<2{return}
            for i in 0..pts.len(){
                let a=pts[i];
                if s.snap_ends {offer(a,0.65)}
                if !closed && i+1==pts.len(){break}
                let b=pts[(i+1)%pts.len()];
                if s.snap_midpoints {offer((a+b)*0.5,0.72)}
                let q=crate::streets::closest(p,a,b);
                if s.snap_edges {offer(q,1.)}
                if s.snap_intersections && q.distance(p)<=s.snap_radius {local.push((a,b));}
            }
        };
        if self.layer_mask&2!=0 {
            for (i,z) in self.zones.iter().enumerate(){if skip!=Some(Pick::Zone(i)){path(&z.poly,true)}}
            for (i,z) in self.parking.iter().enumerate(){if skip!=Some(Pick::Parking(i)){path(z,true)}}
            if skip!=Some(Pick::Boundary){path(&self.boundary,true)}
            for (i,t) in self.structures.iter().enumerate(){if skip!=Some(Pick::Structure(i)){path(&[t.a,t.b],false)}}
        }
        if !local.is_empty(){
            for i in s.near_road_indices(p,s.snap_radius){let t=&s.streets[i];
                if Some(i)==road || t.layer!=0 {continue}
                for w in t.points.windows(2){
                    if crate::streets::closest(p,w[0],w[1]).distance(p)<=s.snap_radius {local.push((w[0],w[1]));}
                }
            }
            for (i,&(a,b)) in local.iter().enumerate(){
                for &(c,d) in &local[..i] {
                    if let Some((u,_))=crate::streets::crossing(a,b,c,d){offer(a.lerp(b,u),0.55)}
                }
            }
        }
        best
    }
}

#[derive(Default)]
pub(super) struct Panel {
    pub(super) pivot:Vec2,
    pub(super) custom:bool,
    pub(super) mirror:bool,
    pub(super) axis:f32,
    pub(super) copies:usize,
    pub(super) name:String,
    pub(super) filter:String,
    pub(super) height:f32,
    pub(super) far:f32,
    pub(super) speed:u16,
    pub(super) measuring:bool,
    pub(super) ruler:Vec<Vec2>,
    pub(super) offset:f32,
    pub(super) split:Vec2,
    pub(super) direction:f32,
    pub(super) vertex:usize,
    pub(super) target:Option<(u64,usize,Vec2)>,
    pub(super) xy:Vec2,
    pub(super) shift:Vec2,
    pub(super) open:bool,
    pub(super) point:Vec2,
    pub(super) length:f32,
    pub(super) angle:f32,
}

fn xy(ui:&mut egui::Ui,p:&mut Vec2){
    ui.horizontal(|ui|{
        for (label,v) in [("X ",&mut p.x),("Z ",&mut p.y)]{
            ui.add(egui::DragValue::new(v).prefix(label).speed(0.1).max_decimals(4).suffix(" м"));
        }
    });
}

fn polar(start:Vec2,length:f32,degrees:f32)->Vec2{
    start+Vec2::from_angle(degrees.to_radians())*length
}

impl Planning {
    pub fn toggle_precision(&mut self){ self.precision.open=!self.precision.open; }

    pub fn precision_ui(&mut self,ctx:&egui::Context,s:&mut StreetEditor){
        if !self.precision.open{return}
        let mut panel=std::mem::take(&mut self.precision);
        let mut open=true;
        egui::Window::new("Точность").open(&mut open).default_width(310.).resizable(true)
            .vscroll(true).show(ctx,|ui|{
            if panel.measuring && ui.button("Завершить замер · Esc").clicked(){panel.measuring=false;}
            self.numeric(ui,s,&mut panel);
            self.vertex_ui(ui,s,&mut panel);
            self.boolean_ui(ui,s,&mut panel);
            self.ruler_ui(ui,s,&mut panel);
            self.batch_ui(ui,s,&mut panel);
            self.tree_ui(ui,s,&mut panel);
            self.transform_ui(ui,s,&mut panel);
            if !self.notice.is_empty(){ui.separator();ui.label(&self.notice);}
        });
        if !open{panel.measuring=false;}
        panel.open=open;
        self.precision=panel;
    }

    fn numeric(&mut self,ui:&mut egui::Ui,s:&mut StreetEditor,t:&mut Panel){
        let road=self.tool==PlanTool::None && matches!(s.tool,Tool::Line|Tool::Curve);
        let closed=matches!(self.tool,PlanTool::Zone|PlanTool::Parking|PlanTool::Boundary|PlanTool::Building|PlanTool::Surface);
        if !road && !closed && !matches!(self.tool,PlanTool::Bridge|PlanTool::Tunnel|PlanTool::Viaduct){
            ui.small("Для ввода координат начните линию, кривую, сооружение или полигон.");
            return
        }
        let draft=if road{&s.draft}else{&self.draft};
        let count=draft.len();
        let last=draft.last().copied();
        ui.strong(format!("Точка {} · локальные метры",count+1));
        xy(ui,&mut t.point);
        let mut add=ui.button("Добавить X/Z").clicked().then_some(t.point);
        if let Some(origin)=last {
            ui.small(format!("От {:.3}, {:.3} · 0° +X, 90° +Z",origin.x,origin.y));
            ui.horizontal(|ui|{
                ui.add(egui::DragValue::new(&mut t.length).range(0.0..=1e6).speed(0.1).suffix(" м"));
                ui.add(egui::DragValue::new(&mut t.angle).speed(0.5).suffix("°"));
            });
            if count>=2 {
                let v=origin-draft[count-2];
                ui.horizontal(|ui|{
                    for (label,offset) in [("Параллельно",0.),("Слева",90.),("Справа",-90.)]{
                        if ui.button(label).clicked(){t.angle=v.y.atan2(v.x).to_degrees()+offset;}
                    }
                });
            }
            if ui.button("Длина и угол").clicked(){add=Some(polar(origin,t.length,t.angle));}
            if ui.button("Убрать последнюю точку").clicked(){
                if road{s.draft.pop();}else{self.draft.pop();}
                return
            }
        }
        if closed && count>=3 && ui.button("Замкнуть контур").clicked(){
            if valid(&self.draft){complete(self,s)}else{self.notice="Исправьте контур.".into()}
            return
        }
        let Some(q)=add else{return};
        if !q.is_finite()||q.abs().max_element()>1e7||last.is_some_and(|p|p.distance(q)<0.2){
            self.notice="Проверьте координаты и длину от 0,20 м.".into();return
        }
        if road {
            s.draft.push(q);
            let n=if s.tool==Tool::Line{2}else{3};
            if s.draft.len()==n{
                let p=std::mem::take(&mut s.draft);
                s.add(if n==3{crate::streets::quadratic(p[0],p[1],p[2])}else{p});
                self.adopt_street(s);
            }
        }else if self.tool==PlanTool::Building&&self.building_rectangle{
            // The numeric tool supplies the same two-corner gesture, not a
            // polygon draft that would require three vertices to close.
            rectangle_pointer(self,s,Some(q),true,true);
        }else{
            if !closed && last.is_some_and(|a|a.distance(q)<10.){self.notice="Длина сооружения от 10 м.".into();return}
            self.draft.push(q);
            if !closed && self.draft.len()==2{complete(self,s)}
        }
        t.point=q;
    }
}

pub(super) fn simple_ring(p:&[Vec2])->bool{
    valid(p) && (0..p.len()).all(|i|{
        let a=p[i];
        let b=p[(i+1)%p.len()];
        if a.distance(b)<0.02{return false}
        p.iter().enumerate().all(|(j,&q)|j==i||j==(i+1)%p.len()||crate::streets::closest(q,a,b).distance(q)>0.001)
    })
}

impl Planning {
    fn vertex_ui(&mut self,ui:&mut egui::Ui,s:&mut StreetEditor,t:&mut Panel){
        let Some(pick)=self.selected else{return};
        if !matches!(pick,Pick::Zone(_)|Pick::Parking(_)|Pick::Boundary|Pick::Street(_)|Pick::Structure(_)|Pick::Building(_)){return}
        let Some(id)=self.object_id(pick,s) else{return};
        let mut v=self.vertices(s);
        if v.len()<2{return}
        let closed=matches!(pick,Pick::Zone(_)|Pick::Parking(_)|Pick::Boundary|Pick::Building(_));
        let fixed=matches!(pick,Pick::Structure(_));
        ui.collapsing("Вершины и рёбра",|ui|{
            if self.is_locked(s){ui.label("Закреплено");return}
            t.vertex=t.vertex.clamp(1,v.len());
            ui.add(egui::Slider::new(&mut t.vertex,1..=v.len()).text("Вершина"));
            let i=t.vertex-1;
            if t.target!=Some((id,i,v[i])){t.target=Some((id,i,v[i]));t.xy=v[i];}
            xy(ui,&mut t.xy);
            let mut changed=false;
            if ui.button("Задать вершину").clicked(){v[i]=t.xy;changed=true}
            if !fixed && !changed && v.len()>(if closed{3}else{2}) && ui.button("Удалить вершину").clicked(){
                v.remove(i);changed=true;
            }
            if !changed && (closed||i+1<v.len()){
                let j=(i+1)%v.len();
                ui.label(format!("Ребро {} → {} · {:.3} м",i+1,j+1,v[i].distance(v[j])));
                if !fixed && ui.button("Вставить середину").clicked(){
                    let mid=(v[i]+v[j])*0.5;
                    v.insert(i+1,mid);t.vertex=i+2;changed=true;
                }else{
                    ui.small("Сдвинуть концы на ΔX / ΔZ");
                    xy(ui,&mut t.shift);
                    if ui.button("Сдвинуть ребро").clicked(){v[i]+=t.shift;v[j]+=t.shift;changed=true;}
                }
            }
            if changed{
                if v.iter().any(|q|!q.is_finite()||q.abs().max_element()>1e7)||(closed&&!simple_ring(&v)){
                    self.notice="Правка отклонена. Исходная форма сохранена.".into();return
                }
                self.apply_vertices(s,v);
            }
        });
    }
}

#[derive(Clone,Copy)]
enum Op {Offset(f32),Split(Vec2,f32),Union,Difference}

fn operate(a:&Polygon<f64>,b:Option<&Polygon<f64>>,op:Op)->Result<Vec<Vec<Vec2>>,&'static str>{
    let source=MultiPolygon(vec![a.clone()]);
    let result=match op{
        Op::Union|Op::Difference=>{
            let other=b.ok_or("Выберите две зоны с Shift.")?;
            if !a.intersects(other){return Err("Зоны не соприкасаются.")}
            let clip=MultiPolygon(vec![other.clone()]);
            if matches!(op,Op::Union){source.union(&clip)}else{source.difference(&clip)}
        }
        Op::Split(point,angle)=>{
            let (lo,hi)=bounds(a).ok_or("Пустая зона")?;
            let radius=point.distance(lo)+lo.distance(hi)+10.;
            let along=Vec2::from_angle(angle.to_radians())*radius;
            let across=Vec2::new(-along.y,along.x);
            let half=MultiPolygon(vec![poly(&[point-along,point+along,point+along+across,point-along+across])]);
            let mut pieces=source.intersection(&half);
            let rest=source.difference(&half);
            if pieces.0.is_empty()||rest.0.is_empty(){return Err("Линия должна пересекать зону.")}
            pieces.0.extend(rest.0);pieces
        }
        Op::Offset(d)=>{
            if !d.is_finite()||d.abs()<0.02{return Err("Смещение от 0,02 м.")}
            if d<0. {inset(a,-d)}else{
                let points=ring_points(a.exterior());
                let mut bands=vec![a.clone()];
                for i in 0..points.len(){
                    let p=points[i];let q=points[(i+1)%points.len()];
                    let v=(q-p).normalize_or_zero();
                    let n=Vec2::new(-v.y,v.x)*d;
                    bands.push(poly(&[p-n,q-n,q+n,p+n]));
                    bands.push(poly(&(0..32).map(|k|polar(p,d,k as f32*11.25)).collect::<Vec<_>>()));
                }
                area_union(bands)
            }
        }
    };
    if result.0.is_empty(){return Err("Операция удалит зону.")}
    let mut rings=Vec::new();
    for part in result.0{
        if !part.interiors().is_empty(){return Err("Сначала разделите зону с отверстиями.")}
        let ring=ring_points(part.exterior());
        if !simple_ring(&ring){return Err("Недопустимая или малая часть. Исходная форма сохранена.")}
        rings.push(ring);
    }
    rings.sort_by(|x,y|poly(y).unsigned_area().total_cmp(&poly(x).unsigned_area()));
    Ok(rings)
}

impl Planning {
    fn boolean_ui(&mut self,ui:&mut egui::Ui,s:&StreetEditor,t:&mut Panel){
        let Some(Pick::Zone(i))=self.selected else{return};
        ui.collapsing("Операции с зонами",|ui|{
            let ids=self.selected_ids(s);
            let mut op=None;
            if ids.len()==1 {
                ui.add(egui::DragValue::new(&mut t.offset).speed(0.1).range(-5000.0..=5000.).suffix(" м"));
                if ui.button("Смещение · + наружу / − внутрь").clicked(){op=Some(Op::Offset(t.offset));}
                ui.separator();
                ui.label("Линия разреза · точка и угол");
                xy(ui,&mut t.split);
                if ui.button("Центр границ").clicked(){
                    if let Some((a,b))=bounds(&poly(&self.zones[i].poly)){t.split=(a+b)*0.5;}
                }
                ui.add(egui::DragValue::new(&mut t.direction).suffix("°"));
                if ui.button("Разделить").clicked(){op=Some(Op::Split(t.split,t.direction));}
            }else if ids.len()==2{
                ui.small("Последняя зона — А. Объединение сохраняет параметры А, разность сохраняет Б.");
                if ui.button("Объединить А + Б").clicked(){op=Some(Op::Union)}
                if ui.button("Разность А − Б").clicked(){op=Some(Op::Difference)}
            }else{ui.small("Выберите одну или две зоны.");}
            if let Some(action)=op{
                self.notice=match self.zone_op(i,&ids,action){
                    Ok(n)=>format!("Обновлено зон {n}"),
                    Err(e)=>e.into(),
                };
            }
        });
    }

    fn zone_op(&mut self,i:usize,ids:&[u64],op:Op)->Result<usize,&'static str>{
        let original=self.zones[i].clone();
        if ids.iter().any(|id|self.locked.contains(id)) {return Err("Есть закреплённые объекты.")}
        if self.pinned.values().any(|b|b.owner.is_some_and(|id|ids.contains(&id))){return Err("Сначала открепите здания.")}
        let other=self.zones.iter().find(|z|z.id!=original.id&&ids.contains(&z.id)).map(|z|(z.id,poly(&z.poly)));
        let rings=operate(&poly(&original.poly),other.as_ref().map(|(_,p)|p),op)?;
        self.zones[i].poly=rings[0].clone();
        if let (Op::Union,Some((id,_)))=(op,other){
            self.layers.member.remove(&id);self.zones.retain(|z|z.id!=id);self.groups.remove(&id);
        }
        self.selected=self.zones.iter().position(|z|z.id==original.id).map(Pick::Zone);
        self.multi=vec![original.id];
        for ring in rings.into_iter().skip(1){
            let id=new_id();
            self.layers.inherit(original.id,id);
            self.zones.push(Zone{id,poly:ring,spec:original.spec.clone()});
            self.multi.push(id);
        }
        self.dirty=true;
        Ok(self.multi.len())
    }
}

fn measures(v:&[Vec2],closed:bool)->(f32,Option<f64>,Option<f32>){
    let mut length=v.windows(2).map(|w|w[0].distance(w[1])).sum::<f32>();
    let n=v.len();
    let area=if closed && n>=3 {
        length+=v[n-1].distance(v[0]);
        Some(poly(v).unsigned_area())
    }else{None};
    let angle=if n>=3{
        let a=v[n-3]-v[n-2];
        let b=v[n-1]-v[n-2];
        (a.length()>0.001&&b.length()>0.001).then(||a.perp_dot(b).abs().atan2(a.dot(b)).to_degrees())
    }else{None};
    (length,area,angle)
}

impl Planning {
    fn ruler_ui(&mut self,ui:&mut egui::Ui,s:&mut StreetEditor,t:&mut Panel){
        ui.collapsing("Измерение в плане",|ui|{
            if ui.toggle_value(&mut t.measuring,"Выберите точки · Esc завершает").clicked() && t.measuring{
                self.set_tool(PlanTool::Select);s.cancel_edit();t.ruler.clear();
            }
            ui.horizontal(|ui|{
                if ui.button("Назад").clicked(){t.ruler.pop();}
                if ui.button("Очистить").clicked(){t.ruler.clear();t.measuring=false;}
            });
            let custom=t.measuring||!t.ruler.is_empty();
            let v=if custom{t.ruler.clone()}else{self.vertices(s)};
            if v.len()<2 {ui.small("Выберите объект или минимум две точки.");return}
            let closed=if custom{simple_ring(&v)}else{matches!(self.selected,Some(Pick::Zone(_)|Pick::Boundary|Pick::Building(_)|Pick::Parking(_)))};
            let (len,area,angle)=measures(&v,closed);
            let d=v[v.len()-1]-v[v.len()-2];
            ui.monospace(format!("Последний отрезок {:.3} м · {:.2}°",d.length(),d.y.atan2(d.x).to_degrees()));
            if let Some(a)=area{
                ui.monospace(format!("Периметр {len:.3} м · {a:.2} м²"));
            }else{ui.monospace(format!("Длина {len:.3} м"));}
            if let Some(a)=angle{ui.monospace(format!("Последний угол {a:.2}°"));}
        });
    }
}

impl Planning {
    fn choose(&mut self,s:&mut StreetEditor,ids:Vec<u64>){
        self.clear_selection();
        self.draft.clear();
        self.set_tool(PlanTool::Select);
        s.cancel_edit();
        s.set_tool(Tool::Select);
        self.selected=ids.last().and_then(|id|self.pick_id(*id,s));
        self.multi=ids;
        s.selected=match self.selected{Some(Pick::Street(i))=>Some(i),_=>None};
    }

    fn batch_ui(&mut self,ui:&mut egui::Ui,s:&mut StreetEditor,t:&mut Panel){
        ui.collapsing("Группа · Shift и щелчок",|ui|{
            ui.horizontal_wrapped(|ui|{
                if ui.button("Все зоны").clicked(){self.choose(s,self.zones.iter().map(|z|z.id).collect());}
                if ui.button("Все дороги").clicked(){let ids=s.streets.iter().map(|r|r.id).collect();self.choose(s,ids);}
                if ui.button("Очистить").clicked(){self.choose(s,vec![]);}
            });
            let ids=self.selected_ids(s);
            let targets:std::collections::BTreeSet<_>=ids.iter().copied().filter(|id|!self.locked.contains(id)).collect();
            ui.label(format!("Выбрано {} · закреплено {}",ids.len(),ids.len()-targets.len()));
            let zones=self.zones.iter().filter(|z|targets.contains(&z.id)).count();
            if zones>0{
                ui.label(format!("Изменяемых зон {zones}"));
                t.height=t.height.clamp(3.2,90.);
                ui.horizontal(|ui|{
                    ui.add(egui::DragValue::new(&mut t.height).speed(0.1).range(3.2..=90.).suffix(" м"));
                    if ui.button("Задать высоту").clicked(){self.batch_zones(&targets,Some(t.height),None);}
                });
                ui.horizontal(|ui|{
                    ui.add(egui::DragValue::new(&mut t.far).speed(0.05).range(0.0..=8.));
                    if ui.button("Задать КИТ").clicked(){self.batch_zones(&targets,None,Some(t.far));}
                });
            }
            if s.streets.iter().any(|r|targets.contains(&r.id)){
                ui.horizontal(|ui|{
                    t.speed=t.speed.clamp(1,200);
                    ui.add(egui::DragValue::new(&mut t.speed).range(1..=200).suffix(" км/ч"));
                    if ui.button("Скорость улицы").clicked(){
                        s.checkpoint();
                        for r in &mut s.streets{if targets.contains(&r.id){r.profile.speed_limit_kph=Some(t.speed);}}
                        s.dirty=true;
                    }
                });
            }
        });
    }

    fn batch_zones(&mut self,ids:&std::collections::BTreeSet<u64>,height:Option<f32>,far:Option<f32>){
        for z in &mut self.zones{
            if !ids.contains(&z.id)||self.locked.contains(&z.id){continue}
            if let Some(h)=height{z.spec.height=h;}
            if let Some(f)=far{z.spec.far=f;}
            self.dirty=true;
        }
    }

    pub(super) fn outlines(&self,s:&StreetEditor,mut draw:impl FnMut(&[Vec2],bool)){
        if self.multi.len()>64{
            let mut ids:std::collections::HashSet<_>=self.multi.iter().copied().collect();
            if let Some(active)=self.selected.and_then(|p|self.object_id(p,s)){ids.remove(&active);}
            for z in &self.zones{if ids.contains(&z.id){draw(&z.poly,true);}}
            for (p,id) in self.parking.iter().zip(&self.parking_ids){if ids.contains(id){draw(p,true);}}
            for road in &s.streets{if ids.contains(&road.id){draw(&road.points,false);}}
            for o in &self.structures{if ids.contains(&o.id){draw(&[o.a,o.b],false);}}
            if ids.contains(&self.boundary_id){draw(&self.boundary,true);}
            for b in &self.buildings{
                if self.building_ids.get(&b.key).is_some_and(|id|ids.contains(id)){
                    draw(&ring_points(b.footprint.exterior()),true);
                }
            }
            return
        }
        for &id in &self.multi{
            let pick=self.pick_id(id,s);
            if pick==self.selected{continue}
            match pick{
                Some(Pick::Zone(i))=>draw(&self.zones[i].poly,true),
                Some(Pick::Parking(i))=>draw(&self.parking[i],true),
                Some(Pick::Street(i))=>draw(&s.streets[i].points,false),
                Some(Pick::Structure(i))=>draw(&[self.structures[i].a,self.structures[i].b],false),
                Some(Pick::Boundary)=>draw(&self.boundary,true),
                Some(Pick::Building(k))=>if let Some(b)=self.buildings.iter().find(|b|b.key==k){draw(&ring_points(b.footprint.exterior()),true)},
                _=>{}
            }
        }
    }
}

#[derive(Default,Clone,serde::Serialize,serde::Deserialize)]
pub(super) struct Layers{
    names:std::collections::BTreeMap<u64,String>,
    hidden:std::collections::BTreeSet<u64>,
    pub(super) member:std::collections::BTreeMap<u64,u64>,
}
impl Layers{
    pub(super) fn visible(&self,id:u64)->bool{
        !self.member.get(&id).is_some_and(|layer|self.hidden.contains(layer))
    }
    pub(super) fn inherit(&mut self,old:u64,new:u64){
        if let Some(&layer)=self.member.get(&old){self.member.insert(new,layer);}
    }
}

impl Planning {
    fn tree_ui(&mut self,ui:&mut egui::Ui,s:&mut StreetEditor,t:&mut Panel){
        ui.collapsing("Слои и объекты",|ui|{
            ui.small("Видимость только на мастер-плане. В расчёте участвуют все слои.");
            ui.horizontal(|ui|{
                ui.add(egui::TextEdit::singleline(&mut t.name).desired_width(150.).hint_text("Новый слой").char_limit(64));
                if ui.button("Создать").clicked()&&!t.name.trim().is_empty(){
                    self.layers.names.insert(new_id(),t.name.trim().to_owned());
                    t.name.clear();
                }
            });
            ui.add(egui::TextEdit::singleline(&mut t.filter).hint_text("Найти объект или код"));
            let query=t.filter.to_lowercase();
            let mut rows=std::collections::BTreeMap::<u64,Vec<(u64,String)>>::new();
            let mut add=|id:u64,label:String|{
                if !query.is_empty()&&!label.to_lowercase().contains(&query)&&!id.to_string().contains(&query){return}
                rows.entry(self.layers.member.get(&id).copied().unwrap_or(0)).or_default().push((id,label));
            };
            for (i,z) in self.zones.iter().enumerate(){add(z.id,format!("Зона {} {}",i+1,z.spec.caption));}
            for r in &s.streets{add(r.id,format!("Улица · {}",r.name));}
            for (i,&id) in self.parking_ids.iter().enumerate(){add(id,format!("Парковка {}",i+1));}
            for (i,o) in self.structures.iter().enumerate(){add(o.id,format!("Сооружение {}",i+1));}
            for (i,o) in self.stops.iter().enumerate(){add(o.id,format!("Остановка {}",i+1));}
            if !self.boundary.is_empty(){add(self.boundary_id,"Граница участка".into());}
            for (i,b) in self.buildings.iter().enumerate(){
                if let Some(&id)=self.building_ids.get(&b.key){add(id,format!("Здание {}",i+1));}
            }
            let selected=self.selected_ids(s);
            let selected_set:std::collections::HashSet<_>=selected.iter().copied().collect();
            ui.horizontal(|ui|{
                if ui.button("Закрепить выбор").clicked(){self.locked.extend(selected.iter().copied());}
                if ui.button("Открепить выбор").clicked(){for id in &selected{self.locked.remove(id);}}
            });
            let mut layers=vec![(0,"Без слоя".to_owned())];
            layers.extend(self.layers.names.clone());
            for (layer,name) in layers{
                let items=rows.remove(&layer).unwrap_or_default();
                egui::CollapsingHeader::new(format!("{} · {}",name,items.len())).id_salt(("objects",layer)).show(ui,|ui|{
                    if layer!=0{
                        let mut visible=!self.layers.hidden.contains(&layer);
                        if ui.checkbox(&mut visible,"Видимость на плане").changed(){
                            if visible{self.layers.hidden.remove(&layer);}else{self.layers.hidden.insert(layer);self.choose(s,vec![]);}
                            self.dirty=true;
                        }
                        if let Some(label)=self.layers.names.get_mut(&layer){ui.add(egui::TextEdit::singleline(label).char_limit(64));}
                    }
                    ui.horizontal_wrapped(|ui|{
                        if ui.button("Назначить выбранным").clicked(){
                            for &id in &selected{
                                if self.locked.contains(&id){continue}
                                if layer==0{self.layers.member.remove(&id);}else{self.layers.member.insert(id,layer);}
                            }
                            self.dirty=true;
                        }
                        if ui.button("Выбрать из списка").clicked(){self.choose(s,items.iter().map(|x|x.0).collect());}
                        if layer!=0&&ui.button("Удалить только слой").clicked(){
                            self.layers.names.remove(&layer);self.layers.hidden.remove(&layer);
                            self.layers.member.retain(|_,l|*l!=layer);self.dirty=true;
                        }
                    });
                    egui::ScrollArea::vertical().id_salt(layer).max_height(190.).show_rows(ui,20.,items.len(),|ui,range|{
                        for i in range{
                            let (id,label)=&items[i];
                            if ui.selectable_label(selected_set.contains(id),label.as_str()).on_hover_text(id.to_string()).clicked(){
                                let mut ids=if ui.input(|k|k.modifiers.shift){selected.clone()}else{vec![]};
                                if ids.contains(id){ids.retain(|x|x!=id)}else{ids.push(*id)}
                                self.choose(s,ids);
                            }
                        }
                    });
                });
            }
        });
    }
}

fn mapped(q:Vec2,center:Vec2,delta:Vec2,angle:f32,mirror:Option<f32>)->Vec2{
    let mut v=q-center;
    if let Some(axis)=mirror{
        let d=Vec2::from_angle(axis.to_radians());
        v=2.*v.dot(d)*d-v;
    }
    center+Vec2::from_angle(angle.to_radians()).rotate(v)+delta
}

impl Planning {
    fn transform_ui(&mut self,ui:&mut egui::Ui,s:&mut StreetEditor,t:&mut Panel){
        if !self.has_selection(){return}
        ui.collapsing("Сдвиг · поворот · отражение · массив",|ui|{
            ui.small("Зоны, парковки и улицы · на шаг");
            xy(ui,&mut self.transform_delta);
            ui.add(egui::DragValue::new(&mut self.transform_angle).prefix("Поворот ").suffix("°"));
            ui.checkbox(&mut t.custom,"Свой центр");
            if t.custom{xy(ui,&mut t.pivot);}
            ui.checkbox(&mut t.mirror,"Отразить до поворота");
            if t.mirror{ui.add(egui::DragValue::new(&mut t.axis).prefix("Ось ").suffix("°"));}
            t.copies=t.copies.clamp(1,100);
            ui.add(egui::DragValue::new(&mut t.copies).range(1..=100).prefix("Копий "));
            let mut action=None;
            ui.horizontal(|ui|{
                if ui.button("Изменить исходные").clicked(){action=Some(0);}
                if ui.button("Создать копии").clicked(){action=Some(t.copies);}
            });
            if let Some(n)=action{
                self.notice=match self.array(s,t,n){
                    Ok(count)=>format!("Изменено объектов {count}"),
                    Err(e)=>e.into(),
                };
            }
        });
    }

    fn array(&mut self,s:&mut StreetEditor,t:&Panel,copies:usize)->Result<usize,&'static str>{
        let ids=self.selected_ids(s);
        if ids.is_empty()||copies>100{return Err("Проверьте выбор и размер массива.")}
        if ids.iter().any(|id|self.locked.contains(id)){return Err("Сначала открепите выбранные объекты.")}
        if copies>1 && self.transform_delta==Vec2::ZERO && self.transform_angle%360.==0.{return Err("Задайте ненулевой шаг.")}
        let mut sources=vec![];
        let mut center=Vec2::ZERO;
        let mut count=0;
        for id in ids {
            let Some(pick)=self.pick_id(id,s) else{return Err("Объект не найден")};
            let v=match pick{
                Pick::Street(i)=>&s.streets[i].points,
                Pick::Zone(i)=>&self.zones[i].poly,
                Pick::Parking(i)=>&self.parking[i],
                _=>return Err("Для других объектов используйте действия с выбором."),
            };
            for &p in v{center+=p;count+=1;}
            sources.push((id,pick,v.clone()));
        }
        if count==0{return Err("Нет геометрии.")}
        center=if t.custom{t.pivot}else{center/count as f32};
        let mut edits=vec![];
        for step in 1..=copies.max(1){
            let f=step as f32;
            let map=|v|mapped(v,center,self.transform_delta*f,self.transform_angle*f,t.mirror.then_some(t.axis));
            for (id,pick,v) in &sources{
                let points:Vec<_>=v.iter().copied().map(map).collect();
                if points.iter().any(|p|!p.is_finite()||p.abs().max_element()>1e7){return Err("Вне диапазона координат.")}
                if matches!(pick,Pick::Street(_)){
                    if copies==0 && self.structures.iter().any(|o|
                        [v[0],v[v.len()-1]].iter().any(|q|q.distance(o.a)<0.35||q.distance(o.b)<0.35)){
                        return Err("Сооружение соединено. Правьте концы улиц отдельно.")
                    }
                    if points.windows(2).any(|w|w[0].distance(w[1])<0.15){return Err("Слишком короткий участок.")}
                }else if !simple_ring(&points){return Err("Неверный контур.")}
                if copies>0 && points==*v{return Err("Копия совпадает с исходным объектом.")}
                let entrance=self.parking_entrances.get(id).copied().map(map);
                edits.push((*id,*pick,points,entrance));
            }
        }
        let mut next=Vec::new();
        if sources.iter().any(|(_,p,_)|matches!(p,Pick::Street(_))){s.checkpoint();s.dirty=true;}
        for (old,pick,v,entrance) in edits{
            let id=if copies==0{old}else{new_id()};
            match pick{
                Pick::Zone(i)=>{
                    if copies==0{self.zones[i].poly=v}
                    else{self.zones.push(Zone{id,poly:v,spec:self.zones[i].spec.clone()});}
                }
                Pick::Parking(i)=>{
                    if copies==0{self.parking[i]=v}else{self.parking.push(v);self.parking_ids.push(id);}
                    if let Some(q)=entrance{self.parking_entrances.insert(id,q);}
                }
                Pick::Street(i)=>{
                    if copies==0{s.streets[i].points=v}
                    else{let mut road=s.streets[i].clone();road.points=v;road.id=id;s.streets.push(road);}
                }
                _=>unreachable!(),
            }
            self.layers.inherit(old,id);
            next.push(id);
        }
        let n=next.len();
        self.choose(s,next);
        self.dirty=true;
        Ok(n)
    }
}

#[cfg(test)]
fn square(x:f32)->Vec<Vec2>{
    vec![Vec2::new(x,0.),Vec2::new(x+20.,0.),Vec2::new(x+20.,20.),Vec2::new(x,20.)]
}

#[cfg(test)]
impl Planning{
    pub(crate) fn precision_fixture(&mut self,s:&mut StreetEditor)->u64{
        let id=new_id();
        self.zones.push(Zone{id,poly:square(0.),spec:default()});
        self.choose(s,vec![id]);
        id
    }
    pub(crate) fn precision_fixture_edit(&mut self,s:&mut StreetEditor,id:u64){
        let layer=new_id();
        self.layers.names.insert(layer,"Test layer".into());
        self.layers.member.insert(id,layer);
        self.transform_delta=Vec2::new(30.,0.);
        self.array(s,&Panel::default(),3).unwrap();
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn exact_point_and_corner(){
        let a=Vec2::new(2.,3.);
        let b=polar(a,30.,0.);
        let c=polar(b,40.,90.);
        assert!(c.distance(Vec2::new(32.,43.))<0.0001);
        let (p,area,angle)=measures(&[a,b,c],true);
        assert!((p-120.).abs()<0.001);
        assert!((area.unwrap()-600.).abs()<0.001);
        assert!((angle.unwrap()-90.).abs()<0.001);
    }
    #[test]
    fn bounds_and_self_snapping(){
        let mut p=Planning::default();let mut s=StreetEditor::default();
        p.precision_fixture(&mut s);
        s.snap_midpoints=true;s.snap_radius=1.;
        let q=Vec2::new(10.,0.4);
        assert_eq!(p.precise(q,&s,None,true),Vec2::new(10.,0.));
        assert_eq!(p.precise(q,&s,p.selected,true),q);
        assert_eq!(p.precise(Vec2::new(-1.1,0.),&s,None,true),Vec2::new(-1.1,0.));
        s.snap_enabled=false;
        assert_eq!(p.precise(q,&s,None,true),q);
    }
    #[test]
    fn split_offset_union_difference(){
        let a=poly(&square(0.));let b=poly(&square(10.));
        for (op,n,area) in [(Op::Split(Vec2::splat(10.),90.),2,400.),(Op::Union,1,600.),(Op::Difference,1,200.),(Op::Offset(-2.),1,256.)]{
            let parts=operate(&a,Some(&b),op).unwrap();
            assert_eq!(parts.len(),n);
            let sum=parts.iter().map(|v|poly(v).unsigned_area()).sum::<f64>();
            assert!((sum-area).abs()<0.01);
        }
        let larger=operate(&a,None,Op::Offset(2.)).unwrap();
        assert!(poly(&larger[0]).unsigned_area()>570.);
        let hole=rect(Vec2::splat(4.),Vec2::splat(16.));
        assert!(operate(&a,Some(&hole),Op::Difference).is_err());
    }
    #[test]
    fn locked_batch_and_array(){
        let mut p=Planning::default();let mut s=StreetEditor::default();
        let a=p.precision_fixture(&mut s);let b=p.precision_fixture(&mut s);
        p.choose(&mut s,vec![a,b]);p.locked.insert(b);
        p.batch_zones(&[a,b].into(),Some(37.),None);
        assert_eq!(p.zones[0].spec.height,37.);
        assert_ne!(p.zones[1].spec.height,37.);
        assert!(p.array(&mut s,&Panel::default(),2).is_err());
        assert_eq!(p.zones.len(),2);
    }
    #[test]
    fn mirror_rotate_and_validate(){
        let q=Vec2::new(2.,3.);
        assert!(mapped(q,Vec2::ZERO,Vec2::ZERO,90.,Some(0.)).distance(Vec2::new(3.,2.))<0.0001);
        let mut pts=square(0.);pts.insert(1,Vec2::new(10.,0.));
        assert!(simple_ring(&pts));
        pts[1]=pts[0];assert!(!simple_ring(&pts));
    }
}

#[cfg(test)]
mod more_tests {
    use super::*;
    #[test]
    fn large_selection_prunes_removed_objects_and_draws_each_neighbor_once(){
        let mut p=Planning::default();
        let mut s=StreetEditor::default();
        let id=p.precision_fixture(&mut s);
        p.precision_fixture_edit(&mut s,id);
        p.transform_delta=Vec2::new(0.,30.);
        p.array(&mut s,&Panel::default(),30).unwrap();
        p.multi.push(new_id());
        assert_eq!(p.selected_ids(&s).len(),90);
        let mut paths=0;
        p.outlines(&s,|_,closed|{assert!(closed);paths+=1;});
        assert_eq!(paths,89);
    }
    #[test]
    fn split_preserves_identity_and_layer_and_union_reclaims_membership(){
        let mut p=Planning::default();let mut s=StreetEditor::default();
        let id=p.precision_fixture(&mut s);
        let layer=new_id();p.layers.names.insert(layer,"Участок".into());p.layers.member.insert(id,layer);
        assert_eq!(p.zone_op(0,&[id],Op::Split(Vec2::splat(10.),0.)).unwrap(),2);
        let other=p.zones[1].id;
        assert_eq!(p.layers.member.get(&other),Some(&layer));
        assert_eq!(p.zone_op(0,&[id,other],Op::Union).unwrap(),1);
        assert_eq!(p.zones[0].id,id);
        assert!(!p.layers.member.contains_key(&other));
        assert!((poly(&p.zones[0].poly).unsigned_area()-400.).abs()<0.01);
    }
}
