//! Editable project chronology and georeferenced 2D phase preview.
use super::*;
use bevy_egui::egui::{self,Color32,Stroke};
use std::collections::BTreeSet;
use urbanthat_sim::phases::{Book,Lifecycle,Stage,State};

#[derive(Clone,Copy,PartialEq,Eq)]
pub(crate) enum Shape{Point,Line,Area}
pub(crate) struct Object{
    pub id:u64,pub name:String,pub kind:String,pub points:Vec<Vec2>,pub shape:Shape,pub visible:bool,
    lo:Vec2,hi:Vec2,
}
impl Object{
    pub(crate) fn new(id:u64,name:String,kind:String,points:Vec<Vec2>,shape:Shape,visible:bool)->Option<Self>{
        if points.is_empty()||!points.iter().all(|p|p.is_finite()){return None}
        let(lo,hi)=points.iter().fold((Vec2::splat(f32::INFINITY),Vec2::splat(f32::NEG_INFINITY)),|(lo,hi),p|(lo.min(*p),hi.max(*p)));
        Some(Self{id,name,kind,points,shape,visible,lo,hi})
    }
    pub(crate) fn center(&self)->Vec2{(self.lo+self.hi)*0.5}
}
const LABELS:[&str;5]=["Не назначено","Запланирован","Существует","Изменён","Снят/снесён"];
const COLORS:[Color32;5]=[Color32::from_rgb(148,151,149),Color32::from_rgb(48,120,238),Color32::from_rgb(40,151,87),Color32::from_rgb(237,156,40),Color32::from_rgb(215,61,74)];
fn omit_micro(shape:Shape,small:bool,selected:bool,state:State)->bool{
    // A point always has zero bounding-box extent. It is a native symbol,
    // not a tiny polygon/line; keep it visible at every zoom unless filtered.
    shape!=Shape::Point&&small&&!selected&&state==State::Unscheduled
}
#[test]
fn phase_map_point_is_not_microgeometry(){
    assert!(!omit_micro(Shape::Point,true,false,State::Unscheduled));
    assert!(omit_micro(Shape::Area,true,false,State::Unscheduled));
    assert!(!omit_micro(Shape::Area,true,false,State::Planned));
    assert!(!omit_micro(Shape::Line,true,true,State::Unscheduled));
}
fn date_text(d:u32)->String{format!("{:04}-{:02}-{:02}",d/10000,d/100%100,d%100)}
fn parse_date(s:&str)->Option<u32>{let x=s.trim();if x.len()!=10||x.as_bytes()[4]!=b'-'||x.as_bytes()[7]!=b'-'{return None}let y=x.get(..4)?.parse::<u32>().ok()?;let m=x.get(5..7)?.parse::<u32>().ok()?;let d=x.get(8..)?.parse::<u32>().ok()?;let n=y.checked_mul(10000)?.checked_add(m*100+d)?;urbanthat_sim::phases::valid_date(n).then_some(n)}
pub(crate) struct Panel{
    pub open:bool,
    objects:Vec<Object>,live:BTreeSet<u64>,loaded:bool,
    selected:Option<u64>,variant:usize,cursor:usize,filters:[bool;5],hidden_context:bool,query:String,
    edit_stage:Option<u64>,stage_name:String,stage_date:String,
    draft:Lifecycle,draft_for:Option<(u64,usize)>,dep:String,message:String,
    center:Vec2,scale:f32,fit:bool,smoke_frames:u8,
}
impl Default for Panel{
    fn default()->Self{Self{open:false,objects:vec![],live:BTreeSet::new(),loaded:false,selected:None,variant:0,cursor:0,filters:[true,true,true,true,true],hidden_context:false,query:String::new(),edit_stage:None,stage_name:String::new(),stage_date:String::new(),draft:Lifecycle::default(),draft_for:None,dep:String::new(),message:String::new(),center:Vec2::ZERO,scale:1.,fit:true,smoke_frames:0}}
}
impl Panel{
    pub(crate) fn start(&mut self,selected:Option<u64>){*self=Self{open:true,selected,..Default::default()};}
    pub(crate) fn demo_cursor(&mut self){self.cursor=2;self.variant=1;}
    pub(crate) fn needs_objects(&self)->bool{!self.loaded}
    pub(crate) fn set_objects(&mut self,objects:Vec<Object>,live:BTreeSet<u64>){self.objects=objects;self.live=live;self.loaded=true;self.fit=true;}
    fn commit(&mut self,book:&mut Book,candidate:Book){match candidate.validate(&self.live){Ok(())=>{*book=candidate;self.message="Этапы записаны в проект. Доступна обычная отмена.".into();self.draft_for=None;},Err(e)=>self.message=e}}
    fn stage_editor(&mut self,ui:&mut egui::Ui,book:&mut Book){
        ui.heading("Этапы проекта");
        ui.small("Дата YYYY-MM-DD; один этап на дату. Исходная геометрия остаётся в модели.");
        let ordered=book.ordered();
        let mut choose=None;
        for s in ordered{if ui.selectable_label(self.edit_stage==Some(s.id),format!("{} · {}",date_text(s.date),s.name)).clicked(){choose=Some(s.clone());}}
        if let Some(s)=choose{self.edit_stage=Some(s.id);self.stage_name=s.name;self.stage_date=date_text(s.date);}
        if ui.button("+ Новый этап").clicked(){self.edit_stage=None;self.stage_name.clear();self.stage_date.clear();}
        ui.horizontal(|ui|{ui.label("Название");ui.text_edit_singleline(&mut self.stage_name);});
        ui.horizontal(|ui|{ui.label("Дата");ui.text_edit_singleline(&mut self.stage_date);});
        ui.horizontal_wrapped(|ui|{
            if ui.button(if self.edit_stage.is_some(){"Обновить этап"}else{"Добавить этап"}).clicked(){
                if let Some(date)=parse_date(&self.stage_date){
                    let mut next=book.clone();
                    if let Some(id)=self.edit_stage{
                        if let Some(stage)=next.stages.iter_mut().find(|s|s.id==id){stage.date=date;stage.name=self.stage_name.trim().into();self.commit(book,next);}
                        else{self.message="Этап удалён; выберите заново".into();}
                    }else if let Some(id)=next.next_id(){next.stages.push(Stage{id,name:self.stage_name.trim().into(),date});self.commit(book,next);if book.stages.iter().any(|s|s.id==id){self.edit_stage=Some(id);}}
                }else{self.message="Введите действительную календарную дату, например 2028-01-01".into();}
            }
            if let Some(id)=self.edit_stage{
                if ui.button("Удалить этап").on_hover_text("Нельзя удалить этап, пока на него ссылаются объекты").clicked(){
                    let mut next=book.clone();next.stages.retain(|s|s.id!=id);self.commit(book,next);
                    if !book.stages.iter().any(|s|s.id==id){self.edit_stage=None;self.stage_name.clear();self.stage_date.clear();}
                }
            }
        });
    }
    fn object_editor(&mut self,ui:&mut egui::Ui,book:&mut Book){
        ui.heading("Объекты");
        ui.horizontal(|ui|{ui.label("Поиск по имени / ID / типу");ui.text_edit_singleline(&mut self.query);});
        let query=self.query.trim().to_lowercase();
        let result:Vec<usize>=self.objects.iter().enumerate().filter_map(|(i,o)|{
            (query.is_empty()||o.name.to_lowercase().contains(&query)||o.kind.to_lowercase().contains(&query)||o.id.to_string().contains(&query)).then_some(i)
        }).collect();
        ui.small(format!("{} из {} объектов; назначено {}",result.len(),self.objects.len(),book.assignments.len()));
        let date=book.ordered().get(self.cursor.saturating_sub(1)).filter(|_|self.cursor>0).map(|s|s.date);
        let mut selected=None;
        egui::ScrollArea::vertical().id_salt("phase_objects").max_height(170.).show_rows(ui,21.,result.len(),|ui,rows|{
            for i in rows{let o=&self.objects[result[i]];let state=book.state(o.id,self.variant,date);
                let label=format!("{} · {} · {}",LABELS[state.index()],o.kind,o.name);
                if ui.add_sized([ui.available_width(),21.],egui::Button::new(&label).selected(self.selected==Some(o.id)).truncate()).on_hover_text(format!("{label} · ID {}",o.id)).clicked(){selected=Some(o.id);}}
        });
        if let Some(id)=selected{self.selected=Some(id);self.draft_for=None;}
        let Some(id)=self.selected else{ui.small("Выберите объект из списка или на карте.");return};
        let Some(object)=self.objects.iter().find(|x|x.id==id)else{self.selected=None;return};
        ui.strong(format!("{} · {}",object.kind,object.name));ui.small(format!("ID {id}"));
        if !object.visible{ui.colored_label(Color32::YELLOW,"Контекстный слой скрыт; не считать видимость подтверждением юридической точности.");}
        if ui.button("Приблизить объект").clicked(){self.center=object.center();self.scale=(300./(object.hi-object.lo).max_element().max(10.)).clamp(0.00001,20.);self.fit=false;}
        if self.draft_for!=Some((id,self.variant)){
            self.draft=book.assignments.get(&id).and_then(|b|b.effective(self.variant)).cloned().unwrap_or_default();
            self.draft_for=Some((id,self.variant));self.dep.clear();
        }
        let explicit=book.assignments.get(&id).and_then(|x|x.explicit(self.variant)).is_some();
        ui.small(if explicit{"Явный жизненный цикл этой ветки"}else if self.variant>0&&book.assignments.get(&id).and_then(|b|b.base.as_ref()).is_some(){"Наследует Base. Сохранение создаёт отдельное назначение."}else{"Не назначен. Сохранение создаёт явный жизненный цикл."});
        stage_picker(ui,book,"Ввод / старт", &mut self.draft.start,"Существует до первого этапа");
        stage_picker(ui,book,"Изменение статуса", &mut self.draft.changed,"Нет изменения");
        stage_picker(ui,book,"Снятие / снос", &mut self.draft.end,"Не снят");
        ui.small("Изменение — метка статуса, не восстановление прежней формы объекта.");
        ui.label("Зависимости по ID (должны существовать к началу/изменению)");
        let mut remove=None;
        for &dep in &self.draft.depends_on{ui.horizontal(|ui|{ui.small(self.objects.iter().find(|x|x.id==dep).map(|x|format!("{} · {dep}",x.name)).unwrap_or(dep.to_string()));if ui.small_button("×").clicked(){remove=Some(dep);}});}
        if let Some(dep)=remove{self.draft.depends_on.retain(|&x|x!=dep);}
        ui.horizontal(|ui|{ui.text_edit_singleline(&mut self.dep);if ui.button("+").clicked(){match self.dep.trim().parse::<u64>(){Ok(dep)if self.live.contains(&dep)&&dep!=id&&!self.draft.depends_on.contains(&dep)&&self.draft.depends_on.len()<64=>{self.draft.depends_on.push(dep);self.dep.clear();},_=>self.message="Введите ID другого существующего объекта".into()}}});
        ui.horizontal_wrapped(|ui|{
            if ui.button("Назначить объекту").clicked(){match book.set(id,self.variant,Some(self.draft.clone()),&self.live){Ok(())=>self.message="Назначение сохранено в проекте".into(),Err(e)=>self.message=e}}
            if ui.button(if self.variant==0{"Снять назначение"}else{"Наследовать Base"}).clicked(){match book.set(id,self.variant,None,&self.live){Ok(())=>{self.draft_for=None;self.message="Явное назначение снято".into()},Err(e)=>self.message=e}}
        });
    }
    pub(crate) fn show(&mut self,ctx:&egui::Context,book:&mut Book){
        egui::SidePanel::left("phase_tools").resizable(true).default_width(350.).min_width(280.).show(ctx,|ui|{
            egui::ScrollArea::vertical().id_salt("phase_tool_scroll").show(ui,|ui|{
                self.stage_editor(ui,book);ui.separator();
                ui.horizontal_wrapped(|ui|{for(i,n)in ["Base","A","B"].into_iter().enumerate(){ui.selectable_value(&mut self.variant,i,n);}});
                self.object_editor(ui,book);
                if !self.message.is_empty(){ui.separator();ui.label(&self.message);}
            });
        });
        egui::CentralPanel::default().show(ctx,|ui|{
            ui.heading("Этапность · модель на выбранную дату");
            ui.small("Календарь проекта (не часы трафика и не автоматический S5 прогноз). Фильтры действуют на эту геопривязанную 2D карту; обычные 3D/редактор остаются текущей геометрией.");
            let ordered=book.ordered();let old=self.cursor;self.cursor=self.cursor.min(ordered.len());
            ui.horizontal_wrapped(|ui|{
                if ui.button("До этапов").clicked(){self.cursor=0}if ui.button("◀").clicked(){self.cursor=self.cursor.saturating_sub(1)}if ui.button("▶").clicked(){self.cursor=(self.cursor+1).min(ordered.len())}
                ui.add(egui::Slider::new(&mut self.cursor,0..=ordered.len()).text("Этап"));
                if self.cursor>0{let s=ordered[self.cursor-1];ui.strong(format!("{} · {}",date_text(s.date),s.name));}else{ui.strong("До первого этапа");}
                if ui.button("Вписать модель").clicked(){self.fit=true;}
            });
            if old!=self.cursor{ctx.request_repaint();}
            let date=if self.cursor==0{None}else{Some(ordered[self.cursor-1].date)};
            let mut count=[0usize;5];for o in &self.objects{count[book.state(o.id,self.variant,date).index()]+=1;}
            ui.horizontal_wrapped(|ui|{for i in 0..5{ui.scope(|ui|{ui.visuals_mut().override_text_color=Some(COLORS[i]);ui.checkbox(&mut self.filters[i],format!("{} ({})",LABELS[i],count[i]));});}});
            ui.checkbox(&mut self.hidden_context,"Показать исходно скрытые контекстные слои (включая rough draft)");
            self.map(ui,book,date);
        });
        if std::env::args().any(|a|a=="--phases-ui-smoke"){
            self.smoke_frames=self.smoke_frames.saturating_add(1);
            if self.smoke_frames>=8{crate::simulation::mark_smoke_ready();}else{ctx.request_repaint();}
        }
    }
    fn map(&mut self,ui:&mut egui::Ui,book:&Book,date:Option<u32>){
        let size=egui::vec2(ui.available_width().max(120.),ui.available_height().max(180.));
        let(rect,response)=ui.allocate_exact_size(size,egui::Sense::click_and_drag());
        let p=ui.painter_at(rect);p.rect_filled(rect,2.,Color32::from_rgb(235,239,231));
        if self.fit{
            if !self.objects.is_empty(){let(lo,hi)=self.objects.iter().filter(|o|o.visible||self.hidden_context).fold((Vec2::splat(f32::INFINITY),Vec2::splat(f32::NEG_INFINITY)),|(lo,hi),o|(lo.min(o.lo),hi.max(o.hi)));
                if lo.is_finite()&&hi.is_finite(){self.center=(lo+hi)*0.5;let extent=(hi-lo).max(Vec2::ONE);self.scale=(rect.width()/extent.x).min(rect.height()/extent.y)*0.87;self.scale=self.scale.clamp(0.00001,20.);}}
            self.fit=false;
        }
        if response.dragged(){let d=ui.input(|i|i.pointer.delta());self.center-=Vec2::new(d.x,d.y)/self.scale;}
        if response.hovered(){let scroll=ui.input(|i|i.smooth_scroll_delta.y);if scroll!=0.{let before=self.scale;self.scale=(before*(scroll*0.002).exp()).clamp(0.00001,20.);if let Some(pos)=response.hover_pos(){let offset=Vec2::new(pos.x-rect.center().x,pos.y-rect.center().y);self.center+=offset/before-offset/self.scale;}}}
        let screen=rect.center();let scale=self.scale;let center=self.center;let project=|q:Vec2|{let v=(q-center)*scale;screen+egui::vec2(v.x,v.y)};
        let pointer=response.interact_pointer_pos();let mut pick=None;let mut pick_score=f32::INFINITY;let mut drawn=0;let mut simplified=0;
        // Areas, lines, then points. Grey baseline context keeps the drawing cheap.
        for shape in [Shape::Area,Shape::Line,Shape::Point]{
            for o in self.objects.iter().filter(|o|o.shape==shape){
                let state=book.state(o.id,self.variant,date);if !self.filters[state.index()]||(!o.visible&&!self.hidden_context){continue}
                let bounds=egui::Rect::from_two_pos(project(o.lo),project(o.hi));if !bounds.expand(5.).intersects(rect){continue}
                let color=COLORS[state.index()];let chosen=self.selected==Some(o.id);
                let small=bounds.size().x.max(bounds.size().y)<2.;
                if omit_micro(shape,small,chosen,state){simplified+=1;continue}
                if drawn>=30000&&!chosen{simplified+=1;continue}
                drawn+=1;
                let stroke=Stroke::new(if chosen{3.0_f32}else if state==State::Unscheduled{0.7_f32}else{1.8_f32},color);
                if small||o.shape==Shape::Point{p.circle_filled(project(o.center()),if chosen{5.}else{2.6},color);}
                else{
                    let mut pts=o.points.iter().copied().map(project).collect::<Vec<_>>();
                    if shape==Shape::Area{if let Some(first)=pts.first().copied(){pts.push(first);}}
                    p.add(egui::Shape::line(pts,stroke));
                }
                if chosen{p.text(project(o.center()),egui::Align2::CENTER_BOTTOM,&o.name,egui::FontId::proportional(12.),Color32::BLACK);}
                if response.clicked(){if let Some(q)=pointer{if bounds.expand(6.).contains(q){
                    let distance=match shape{
                        Shape::Point=>q.distance(project(o.center())),
                        _=>{
                            let segment=|a:egui::Pos2,b:egui::Pos2|{let v=b-a;q.distance(a+v*((q-a).dot(v)/v.length_sq().max(0.0001)).clamp(0.,1.))};
                            let mut d=o.points.windows(2).map(|w|segment(project(w[0]),project(w[1]))).fold(f32::INFINITY,f32::min);
                            if shape==Shape::Area{d=d.min(segment(project(*o.points.last().unwrap()),project(o.points[0])));let (mut inside,mut prev)=(false,project(*o.points.last().unwrap()));for pt in &o.points{let next=project(*pt);if (prev.y>q.y)!=(next.y>q.y)&&q.x<(next.x-prev.x)*(q.y-prev.y)/(next.y-prev.y)+prev.x{inside=!inside}prev=next;}if inside{d=d.min(5.+bounds.area().sqrt()*0.001);}}
                            d
                        }
                    };
                    if distance<pick_score&&(distance<8.){pick_score=distance;pick=Some(o.id);}
                }}}
            }
        }
        if let Some(id)=pick{self.selected=Some(id);self.draft_for=None;}
        // Scale and drawing counts; omitted microgeometry is explicitly accounted.
        p.text(rect.left_bottom()+egui::vec2(10.,-8.),egui::Align2::LEFT_BOTTOM,format!("{} геометрий · {} вне детализации/лимита · {:.1} м/px",drawn,simplified,1./self.scale),egui::FontId::proportional(11.),Color32::DARK_GRAY);
    }
}
fn stage_picker(ui:&mut egui::Ui,book:&Book,label:&str,value:&mut Option<u64>,none:&str){
    let name=book.stages.iter().find(|s|Some(s.id)==*value).map(|s|format!("{} · {}",date_text(s.date),s.name)).unwrap_or_else(||none.into());
    ui.horizontal_wrapped(|ui|{ui.label(label);egui::ComboBox::from_id_salt(label).selected_text(name).show_ui(ui,|ui|{ui.selectable_value(value,None,none);for s in book.ordered(){ui.selectable_value(value,Some(s.id),format!("{} · {}",date_text(s.date),s.name));}});});
}

/// Software-render the same native Egui widgets at a fixed size; no display or GPU benchmark.
pub(crate) fn offscreen(mut draw:impl FnMut(&egui::Context))->image::RgbImage{
    let ctx=egui::Context::default();crate::editor::configure_workspace_fonts(&ctx);ctx.set_visuals(egui::Visuals::dark());
    let size=egui::vec2(1440.,900.);let mut textures=std::collections::HashMap::<egui::TextureId,egui::ColorImage>::new();
    let mut img=image::RgbImage::new(1,1);
    for _ in 0..4{
        let result=ctx.run(egui::RawInput{screen_rect:Some(egui::Rect::from_min_size(egui::Pos2::ZERO,size)),..Default::default()},|ctx|draw(ctx));
        for(id,delta)in result.textures_delta.set{
            let color=match delta.image{egui::ImageData::Color(x)=>(*x).clone(),egui::ImageData::Font(x)=>egui::ColorImage{size:x.size,pixels:x.srgba_pixels(None).collect()}};
            if let Some([x,y])=delta.pos{if let Some(full)=textures.get_mut(&id){for row in 0..color.height(){if y+row<full.height()&&x+color.width()<=full.width(){let a=(y+row)*full.width()+x;let b=row*color.width();full.pixels[a..a+color.width()].copy_from_slice(&color.pixels[b..b+color.width()]);}}}}else{textures.insert(id,color);}
        }
        let jobs=ctx.tessellate(result.shapes,result.pixels_per_point);img=crate::views::raster(size,&jobs,&textures);
        for id in result.textures_delta.free{textures.remove(&id);}
    }img
}
