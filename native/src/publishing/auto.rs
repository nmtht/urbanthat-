//! Frozen vector sheets use project metres and draw at the paper's physical scale.
use super::*;
use bevy::prelude::Vec2;
use egui::pos2;
#[derive(Clone,Default,Serialize,Deserialize)]
pub(crate) struct Scene {
    #[serde(default)] pub districts:Vec<crate::planning::districts::Feature>,
    #[serde(default)] pub parking:Vec<Vec<Vec2>>,
    #[serde(default)] pub paths:Vec<[Vec2;2]>,
    pub boundary:Vec<Vec2>,
    pub sites:Vec<(String,Vec2,f32)>,
    pub zones:Vec<(Vec<Vec2>,String)>,
    pub blocks:Vec<(Vec<Vec2>,f32)>,
    pub roads:Vec<(Vec<Vec2>,f32,u8)>,
    pub stops:Vec<Vec2>,
    pub summary:Vec<String>,
    pub overlay:Vec<(Vec<Vec2>,[u8;3])>,
    pub report:Vec<(String,[u8;3])>,
    pub analysis:String,
}
#[derive(Clone,Copy,Serialize,Deserialize,PartialEq,Eq)]
pub(super) enum Kind {Context,Site,Master,Zones,Roads,Green,Transit,Massing,Perspective,Metrics,Analysis}
use Kind::*;
#[derive(Clone,Serialize,Deserialize)]
pub(super) struct Drawing{pub kind:Kind,scene:Scene}

fn zone(name:&str)->Ink{
    match name{
        "Жильё"|"Residential"=>Ink::from_rgb(240,209,152),
        "Коммерческая"|"Commercial"=>Ink::from_rgb(225,144,122),
        "Промышленная"|"Industrial"=>Ink::from_rgb(177,165,197),
        "Парки и зелень"|"Park / green"=>Ink::from_rgb(143,191,146),
        "Смешанная"|"Mixed use"=>Ink::from_rgb(227,172,140),
        _=>Ink::from_rgb(142,185,208),
    }
}
fn site(q:Vec2,side:f32)->[Vec2;4]{
    [(-1.,-1.),(1.,-1.),(1.,1.),(-1.,1.)].map(|(x,y)|q+Vec2::new(x,y)*side*0.5)
}
impl Scene{
    pub fn available(&self)->bool{
        !self.districts.is_empty()||!self.paths.is_empty()||!self.parking.is_empty()||!self.sites.is_empty()||self.boundary.len()>=3||!self.zones.is_empty()||!self.blocks.is_empty()||!self.roads.is_empty()||!self.stops.is_empty()
    }
    pub(super) fn drawing(&self,kind:Kind)->Drawing{
        let mut scene=self.clone();
        if kind!=Analysis{scene.report.clear();scene.overlay.clear();}
        if kind!=Context && (!scene.boundary.is_empty()||!scene.blocks.is_empty()||!scene.roads.is_empty()||!scene.zones.is_empty()){scene.sites.clear();}
        Drawing{kind,scene}
    }
    fn points(&self)->impl Iterator<Item=Vec2>+'_{
        self.boundary.iter().chain(self.zones.iter().flat_map(|x|&x.0))
            .chain(self.blocks.iter().flat_map(|x|&x.0)).chain(self.roads.iter().flat_map(|x|&x.0))
            .chain(self.districts.iter().flat_map(|x|&x.points)).chain(self.parking.iter().flatten()).chain(self.paths.iter().flatten())
            .chain(&self.stops).chain(self.overlay.iter().flat_map(|x|&x.0)).copied()
            .chain(self.sites.iter().flat_map(|x|site(x.1,x.2)))
    }
}
fn bounds(points:impl Iterator<Item=Vec2>)->(Vec2,Vec2){
    points.fold((Vec2::splat(f32::INFINITY),Vec2::splat(f32::NEG_INFINITY)),|(lo,hi),q|(lo.min(q),hi.max(q)))
}
fn scale(required:f32)->f32{
    let base=10f32.powf(required.max(1.).log10().floor());
    [1.,1.25,1.5,2.,2.5,3.,4.,5.,6.,7.5,10.].into_iter().map(|x|x*base).find(|&x|x>=required).unwrap_or(base*10.)
}
fn polygon(p:&egui::Painter,points:&[egui::Pos2],ink:Ink){
    if points.len()<3{return}
    let points=if points.first()==points.last(){&points[..points.len()-1]}else{points};
    if points.len()<3{return}
    let mut sign=0.;
    let convex=(0..points.len()).all(|i|{
        let a=points[i];let b=points[(i+1)%points.len()];let c=points[(i+2)%points.len()];
        let cross=(b.x-a.x)*(c.y-b.y)-(b.y-a.y)*(c.x-b.x);
        if cross.abs()<0.00001{return true}
        if sign==0.{sign=cross;}
        sign*cross>0.
    });
    if convex{
        let mut ring=points.to_vec();
        if sign<0.{ring.reverse();}
        p.add(egui::Shape::convex_polygon(ring,ink,Stroke::NONE));return
    }
    let xy:Vec<_>=points.iter().flat_map(|q|[q.x as f64,q.y as f64]).collect();
    if let Ok(ids)=earcutr::earcut(&xy,&[],2){
        for t in ids.chunks_exact(3){
            p.add(egui::Shape::convex_polygon(vec![points[t[0]],points[t[1]],points[t[2]]],ink,Stroke::NONE));
        }
    }
}
impl Drawing{
    pub(super) fn camera(&self)->Option<(Vec2,Vec2,f32)>{
        if !matches!(self.kind,Massing|Perspective){return None}
        let s=&self.scene;
        let (lo,hi)=if s.boundary.len()>=3{bounds(s.boundary.iter().copied())}else{bounds(s.points())};
        lo.is_finite().then(||((lo+hi)*0.5,hi-lo,s.blocks.iter().map(|b|b.1).fold(0.,f32::max)))
    }
    pub(super) fn draw(&self,ink:&egui::Painter,area:Rect,mm:f32){
        let s=&self.scene;
        let k=self.kind;
        let perspective=matches!(k,Perspective|Massing);
        let unit=area.width().min(area.height());
        let f=unit*0.022;
        let body=Rect::from_min_max(area.min+vec2(0.,unit*0.18),area.max);
        let side=body.width()>=body.height()*1.1;
        let mut map=body;
        if side{map.max.x-=body.width()*0.265;}else{map.max.y-=body.height()*0.30;}
        let key=if side{pos2(map.right()+f,map.top())}else{pos2(map.left(),map.bottom()+f)};
        let (lo,hi)=bounds(s.points());
        if !lo.is_finite()||!map.is_positive(){return}
        let origin=(lo+hi)*0.5;
        let span=(hi-lo).length().max(20.)+s.blocks.iter().map(|x|x.1).fold(0.,f32::max);
        let project=|q:Vec2,h:f32|{
            let v=q-origin;
            if !perspective{return v}
            let x=(v.x-v.y)*std::f32::consts::FRAC_1_SQRT_2;
            let y=(v.x+v.y)*std::f32::consts::FRAC_1_SQRT_2;
            let d=if k==Perspective{1./(1.-(y*0.78+h*0.625)/(span*1.35))}else{1.};
            Vec2::new(x,y*0.625-h*0.78)*d
        };
        let (a,b)=bounds(s.points().map(|q|project(q,0.)).chain(s.blocks.iter().flat_map(|(ring,h)|ring.iter().map(move |&q|project(q,*h)))));
        let size=(b-a).max(Vec2::splat(1.));
        let fit=(map.width()/size.x).min(map.height()/size.y)*if k==Context{0.66}else{0.95};
        let ratio=scale(1000.*mm/fit);
        let zoom=if perspective{fit}else{1000.*mm/ratio};
        let at=|q:Vec2,h:f32|{let v=(project(q,h)-(a+b)*0.5)*zoom;map.center()+vec2(v.x,v.y)};
        let flat=|q:Vec2|at(q,0.);
        let p=ink.with_clip_rect(ink.clip_rect().intersect(map));
        p.rect_filled(map,0.,Ink::from_rgb(245,245,241));
        let road=Ink::from_rgb(66,89,108);
        let mass=Ink::from_rgb(104,111,118);
        let pale=Ink::from_rgb(216,220,218);
        let edge=Ink::from_rgb(211,86,54);
        let mut legend=Vec::<(String,Ink)>::new();
        let outline=|ring:&[Vec2],color:Ink|{
            if ring.len()>=3{for i in 0..ring.len(){p.line_segment([flat(ring[i]),flat(ring[(i+1)%ring.len()])],Stroke::new(f*0.19,color));}}
        };
        for (ring,name) in &s.zones{
            let c=if matches!(k,Zones|Master)||k==Green&&name=="Парки и зелень"{zone(name)}else{Ink::from_gray(232)};
            polygon(&p,&ring.iter().copied().map(flat).collect::<Vec<_>>(),c);
            if matches!(k,Zones|Master|Green)&&!legend.iter().any(|x|x.0==*name){legend.push((name.clone(),c));}
        }
        if matches!(k,Master|Site|Context){
            for q in &s.parking{polygon(&p,&q.iter().copied().map(flat).collect::<Vec<_>>(),Ink::from_rgb(194,204,212));}
            for q in &s.paths{p.line_segment(q.map(flat),Stroke::new(f*0.18,Ink::from_rgb(150,133,106)));}
        }
        for (line,width,typ) in &s.roads{
            let c=match typ{1=>ACCENT,2=>Ink::from_rgb(152,140,183),_=>if matches!(k,Roads|Transit|Metrics){road}else{Ink::from_gray(189)}};
            for w in line.windows(2){
                p.line_segment([flat(w[0]),flat(w[1])],Stroke::new((width*zoom).max(f*0.09),c));
            }
        }
        if matches!(k,Master|Context|Site|Roads|Transit){
            for (line,width,typ) in &s.roads{
                if *typ!=0{continue}
                let stroke=if matches!(k,Roads|Transit){f*0.065}else{width*zoom*0.57};
                for w in line.windows(2){
                    p.line_segment([flat(w[0]),flat(w[1])],Stroke::new(stroke.max(0.1),Ink::from_rgb(248,248,247)));
                }
            }
        }
        if !s.roads.is_empty(){legend.push(("Улица".into(),if matches!(k,Roads|Transit|Metrics){road}else{Ink::from_gray(189)}));}
        for (typ,label,c) in [(1,"Мост / виадук",ACCENT),(2,"Тоннель",Ink::from_rgb(152,140,183))]{
            if s.roads.iter().any(|x|x.2==typ){legend.push((label.into(),c));}
        }
        let mut buildings:Vec<_>=s.blocks.iter().filter(|x|x.0.len()>=3).collect();
        if perspective{buildings.sort_by_key(|x|{let q=x.0.iter().copied().sum::<Vec2>()/x.0.len() as f32;((q.x+q.y)*100.) as i64});}
        let roof=if perspective{Ink::from_gray(252)}else if matches!(k,Master|Site|Context){mass}else{pale};
        for (ring,height) in buildings{
            let h=if perspective{*height}else{0.};
            if perspective{
                let mut walls:Vec<_>=(0..ring.len()).map(|i|(ring[i],ring[(i+1)%ring.len()])).collect();
                walls.sort_by(|(a,b),(c,d)|(a.x+a.y+b.x+b.y).total_cmp(&(c.x+c.y+d.x+d.y)));
                for (u,v) in walls{
                    let c=if (v.x-u.x).abs()>(v.y-u.y).abs(){mass}else{Ink::from_gray(165)};
                    polygon(&p,&[flat(u),flat(v),at(v,h),at(u,h)],c);
                }
            }
            if matches!(k,Master|Site){
                let offset=egui::vec2(0.32,0.42)*f*(*height/24.).clamp(0.4,1.8);
                polygon(&p,&ring.iter().map(|&q|at(q,h)+offset).collect::<Vec<_>>(),Ink::from_black_alpha(42));
            }
            polygon(&p,&ring.iter().map(|&q|at(q,h)).collect::<Vec<_>>(),roof);
        }
        if !s.blocks.is_empty(){legend.push(("Здание".into(),if perspective{mass}else{roof}));}
        for (name,q,d) in &s.sites{
            outline(&site(*q,*d),ACCENT);
            p.text(flat(*q),Align2::CENTER_CENTER,name,FontId::proportional(f),GRAPHITE);
        }
        if s.boundary.len()>=3{outline(&s.boundary,edge);legend.push(("Граница".into(),edge));}
        if !s.stops.is_empty()&&matches!(k,Transit|Roads|Master){
            for &q in &s.stops{p.rect_filled(Rect::from_center_size(flat(q),vec2(f,f)*0.65),0.,ACCENT);}
            legend.push(("Остановка ОТ".into(),ACCENT));
        }

        if matches!(k,Master|Context|Green|Zones|Transit|Roads|Site){
            use crate::planning::districts::Kind as D;
            for layer in 0..3{
                for x in &s.districts{
                    if k==Green&&!matches!(x.kind,D::Park|D::Water|D::Greenway|D::Stream){continue}
                    if matches!(k,Roads|Transit)&&!matches!(x.kind,D::Hub|D::Axis){continue}
                    if (if x.kind.area(){0}else if x.kind.point(){2}else{1})!=layer{continue}
                    x.draw(&p,flat,zoom,f/11.,false);
                    let label=if x.kind==D::District{crate::planning::districts::zone_title(x.spec.use_type).to_owned()}else{x.kind.label().into()};
                    if !legend.iter().any(|e|e.0==label&&e.1==x.color()){legend.push((label,x.color()));}
                }
            }
        }
        if k==Analysis{
            legend.clear();
            for (points,rgb) in &s.overlay{
                let c=Ink::from_rgb(rgb[0],rgb[1],rgb[2]);
                match points.as_slice(){
                    [q]=>{p.rect_filled(Rect::from_center_size(flat(*q),vec2(f,f)),0.,c);}
                    [a,b]=>{p.line_segment([flat(*a),flat(*b)],Stroke::new(f*0.48,c));}
                    _=>polygon(&p,&points.iter().copied().map(flat).collect::<Vec<_>>(),c),
                }
            }
            for (row,rgb) in &s.report{
                let c=Ink::from_rgb(rgb[0],rgb[1],rgb[2]);
                for chunk in row.split(" · ").collect::<Vec<_>>().chunks(2){legend.push((chunk.join(" · "),c));}
            }
        }
        if k==Metrics{
            legend.clear();
            let step=map.height()/(s.summary.len()+1) as f32;
            for (i,row) in s.summary.iter().enumerate(){
                let q=key+vec2(0.,(i+1) as f32*step);
                if !side{legend.push((row.clone(),road));continue}
                ink.line_segment([q,egui::pos2(body.right(),q.y)],Stroke::new(f*0.045,pale));
                let (v,title)=row.split_once(' ').unwrap_or((row,""));
                ink.text(q+vec2(0.,f*0.18),Align2::LEFT_TOP,v,FontId::proportional(f*1.6),road);
                ink.text(q+vec2(0.,f*2.15),Align2::LEFT_TOP,title,FontId::proportional(f*0.82),GRAPHITE);
            }
        }
        let title=if perspective{"Без масштаба".to_owned()}else{format!("1 : {ratio:.0}")};
        ink.text(key,Align2::LEFT_TOP,title,FontId::proportional(f*1.35),GRAPHITE);
        if !perspective{
            let max_bar=map.width()*0.22/zoom;
            let base=10f32.powf(max_bar.log10().floor());
            let bar=if max_bar>=base*5.{base*5.}else if max_bar>=base*2.{base*2.}else{base};
            let start=map.left_bottom()+vec2(f,-f);
            p.line_segment([start,start+vec2(bar*zoom,0.)],Stroke::new(f*0.2,GRAPHITE));
            p.text(start-vec2(0.,f*0.3),Align2::LEFT_BOTTOM,format!("{bar} м"),FontId::proportional(f),GRAPHITE);
            p.text(map.right_top()+vec2(-f,f),Align2::RIGHT_TOP,"С ↑",FontId::proportional(f*1.2),GRAPHITE);
        }
        let cols=if side{1}else{2};
        let count=legend.len().div_ceil(cols).max(1);
        let width=(body.right()-key.x)/cols as f32;
        let step=((body.bottom()-key.y-2.*f)/count as f32).min(f*1.85);
        for (i,(label,c)) in legend.iter().enumerate(){
            let q=key+vec2((i/count) as f32*width,2.*f+(i%count) as f32*step);
            let d=step.min(f)*0.7;
            ink.rect_filled(Rect::from_min_size(q+vec2(0.,d*0.2),vec2(d,d)),0.,*c);
            let font=f.min(step*0.76).min((width-d*1.6)/(label.chars().count().max(1) as f32*0.59));
            ink.text(q+vec2(d*1.6,0.),Align2::LEFT_TOP,label,FontId::proportional(font.max(0.1)),GRAPHITE);
        }
    }
}
#[test]
fn standard_scales_always_fit(){
    for required in [19.,50.,149.,501.,1250.,4987.,100001.]{
        assert!(scale(required)>=required);
    }
}
