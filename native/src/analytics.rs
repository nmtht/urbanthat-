//! Transient transport scenarios. All travel times are seconds.
use super::*;
use std::{cmp::Reverse,collections::{BinaryHeap,HashMap,HashSet}};
use egui::Color32 as Ink;
const MODES:[&str;4]=["Walk","Drive","Cycle","Rail"];
const COLORS:[Ink;5]=[Ink::from_rgb(0,128,112),Ink::from_rgb(40,151,200),Ink::from_rgb(84,91,209),Ink::from_rgb(173,88,174),Ink::from_rgb(219,93,61)];
#[derive(Clone,Copy)]
struct Link{v:usize,id:usize,time:f32,len:f32,lanes:f32}
#[derive(Default)]
struct Net{
    xy:Vec<Vec2>, out:Vec<Vec<Link>>, active:Vec<bool>,
    forbidden:HashSet<(usize,usize,usize)>,
    pins:Vec<(String,Vec2,Option<usize>)>,
}
type State=(usize,usize);
struct Search{
    dist:Vec<f32>, end:Vec<State>, prev:HashMap<State,(State,Link)>,
    departures:HashMap<State,(f32,Link)>,
}
impl Search{
    fn path(&self,v:usize)->Vec<(usize,Link)>{
        let mut k=self.end[v];
        let mut path=vec![];
        while let Some(&(parent,e))=self.prev.get(&k){
            path.push((parent.0,e));k=parent;
        }
        path.reverse();path
    }
}
impl Net{
    fn new(xy:Vec<Vec2>)->Self{
        Self{active:vec![false;xy.len()],out:vec![vec![];xy.len()],xy,..default()}
    }
    fn add(&mut self,u:usize,v:usize,id:usize,time:f32,len:f32,lanes:f32){
        self.active[u]=true;self.active[v]=true;
        self.out[u].push(Link{v,id,time:time.max(0.001),len,lanes});
    }
    fn build(p:&Planning,s:&StreetEditor,import:&ImportState,mode:usize)->Self{
        if mode==0{
            let w=walk::Graph::build(p,s,import);
            let mut n=Self::new(w.points);n.pins=w.pins;
            for (id,(a,b,t)) in w.edges.into_iter().enumerate(){
                let d=n.xy[a].distance(n.xy[b]);
                n.add(a,b,id,t,d,1.);n.add(b,a,id,t,d,1.);
            }
            return n
        }
        let g=&p.network;
        let mut n=Self::new(g.nodes.iter().map(|x|x.0).collect());
        let lanes:HashMap<_,_>=s.streets.iter().map(|x|(x.id,x.profile.band_count(BandKind::Travel) as f32)).collect();
        let mut incoming=vec![vec![];n.xy.len()];
        for (i,e) in g.edges.iter().enumerate(){
            let count=g.deck_index.get(&i).map(|&j|p.structures[j].profile.band_count(BandKind::Travel) as f32).or_else(||e.street.and_then(|x|lanes.get(&x.id).copied())).unwrap_or(1.);
            if mode==1 && (g.closed.contains(&i)||count==0.) || mode>1 && !g.modes.get(&i).is_some_and(|x|x[mode-2]){continue}
            let deck=g.decks.get(&i);
            let speed=match mode{
                2=>16,3=>50,_=>e.street.map_or_else(||deck.and_then(|x|x.1).unwrap_or(15),|x|x.speed_limit_kph.unwrap_or(40)).max(1)
            };
            let mut dirs=vec![];
            for (u,v) in [(e.start,e.end),(e.end,e.start)]{
                if deck.is_some_and(|(d,_)|(*d==Direction::Forward&&u!=e.start)||(*d==Direction::Reverse&&u!=e.end)){continue}
                if e.allows(u,v){dirs.push((u,v));}
            }
            for &(u,v) in &dirs{
                n.add(u,v,i,3.6*e.length/speed as f32,e.length,(count/dirs.len() as f32).floor().max(1.));
                incoming[v].push(i);
            }
        }
        for (at,r) in s.applied_rules(){
            if r.prohibited.is_empty(){continue}
            for (u,ids) in incoming.iter().enumerate(){
                if n.xy[u].distance(at)>=0.5{continue}
                let key=|i:usize|g.edges[i].street.map(|x|ApproachKey{street:x.id,reversed:g.edges[i].end==u});
                for &i in ids{for e in &n.out[u]{
                    if let (Some(a),Some(b))=(key(i),key(e.id)){
                        if r.prohibited.contains(&(a,b)){n.forbidden.insert((u,i,e.id));}
                    }
                }}
            }
        }
        n
    }
    fn snap(&self,q:Vec2)->Option<usize>{
        (0..self.xy.len()).filter(|&i|self.active[i]&&q.distance(self.xy[i])<=150.)
            .min_by(|&a,&b|q.distance_squared(self.xy[a]).total_cmp(&q.distance_squared(self.xy[b])))
    }
    // Incoming edge is part of the state so a forbidden turn can still be approached another way.
    fn solve(&self,starts:&[usize],limit:f32,avoid:Option<usize>)->Search{
        let mut heap=BinaryHeap::new();
        let mut best=HashMap::new();
        let mut result=Search{dist:vec![f32::INFINITY;self.xy.len()],end:vec![(0,0);self.xy.len()],prev:default(),departures:default()};
        for &u in starts{
            let k=(u,usize::MAX);best.insert(k,0f32);heap.push(Reverse((0u32,k)));
        }
        while let Some(Reverse((bits,k @ (u,last))))=heap.pop(){
            let t=f32::from_bits(bits);
            if t!=best[&k]{continue}
            if t<result.dist[u]{result.dist[u]=t;result.end[u]=k;}
            for &e in &self.out[u]{
                if last==e.id||Some(e.id)==avoid||self.forbidden.contains(&(u,last,e.id)){continue}
                result.departures.entry((u,e.id)).or_insert((t,e));
                let next=t+e.time;
                let dest=(e.v,e.id);
                if next<=limit && next<*best.get(&dest).unwrap_or(&f32::INFINITY){
                    best.insert(dest,next);result.prev.insert(dest,(k,e));heap.push(Reverse((next.to_bits(),dest)));
                }
            }
        }
        result
    }
}

#[derive(Default)]
struct Report{
    rows:Vec<(Ink,String)>,lines:Vec<([Vec2;2],Ink)>,dots:Vec<(Vec2,Ink)>,
    faces:Vec<([Vec2;3],Ink)>,
}
impl Report{
    fn note(&mut self,msg:String){self.rows.push((Ink::GRAY,msg));}
    fn connectivity(&mut self,n:&Net,p:&Planning){
        let mut adj=vec![HashSet::new();n.xy.len()];
        let mut unique=HashSet::new();
        let boundary=valid(&p.boundary).then(||poly(&p.boundary));
        let mut length=0.;
        for (u,edges) in n.out.iter().enumerate(){for e in edges{
            adj[u].insert(e.v);adj[e.v].insert(u);
            if unique.insert(e.id){length+=clipped_length(n.xy[u],n.xy[e.v],boundary.as_ref());}
        }}
        let mut seen=HashSet::new();let mut groups=vec![];
        for i in 0..adj.len(){
            if !n.active[i]||!seen.insert(i){continue}
            let mut group=vec![];let mut stack=vec![i];
            while let Some(u)=stack.pop(){
                group.push(u);
                for &v in &adj[u]{if seen.insert(v){stack.push(v);}}
            }
            groups.push(group);
        }
        groups.sort_by_key(|x|Reverse(x.len()));
        let(mut ends,mut sinks)=(0,0);
        for (i,group) in groups.iter().enumerate(){for &u in group{
            for &v in &adj[u]{if u<v{self.lines.push(([n.xy[u],n.xy[v]],COLORS[i.min(1)]));}}
            if n.out[u].is_empty(){sinks+=1;self.dots.push((n.xy[u],COLORS[4]));}
            if adj[u].len()==1{ends+=1;if !n.out[u].is_empty(){self.dots.push((n.xy[u],COLORS[3]));}}
        }}
        self.rows.push((COLORS[0],format!("Main component · {} nodes",groups.first().map_or(0,Vec::len))));
        self.rows.push((COLORS[1],format!("Other components · {}",groups.len().saturating_sub(1))));
        self.rows.push((COLORS[3],format!("Dead ends · {ends}")));
        self.rows.push((COLORS[4],format!("One-way sinks · {sinks}")));
        if let Some(b)=boundary{self.note(format!("Boundary density · {:.2} km/km²",length as f64*1000./b.unsigned_area()));}
        else{self.note(format!("{:.2} km · draw boundary for density",length/1000.));}
    }
}

struct Field{base:Vec2,step:f32,w:usize,h:usize,t:Vec<f32>}
impl Field{
    fn point(&self,i:usize)->Vec2{self.base+Vec2::new((i%self.w) as f32,(i/self.w) as f32)*self.step}
    fn index(&self,p:Vec2)->Option<usize>{
        let q=((p-self.base)/self.step).round();
        (q.x>=0.&&q.y>=0.&&q.x<self.w as f32&&q.y<self.h as f32).then(||q.y as usize*self.w+q.x as usize)
    }
    fn build(n:&Net,r:&Search,limit:f32,radius:f32,p:&Planning)->Option<Self>{
        let mut segments=vec![];
        let mut lo=Vec2::splat(f32::INFINITY);let mut hi=-lo;
        for (&(u,_),&(t,e)) in &r.departures{
            let f=((limit-t)/e.time).clamp(0.,1.);
            let a=n.xy[u];let b=a.lerp(n.xy[e.v],f);
            lo=lo.min(a).min(b);hi=hi.max(a).max(b);
            segments.push((a,b,t,e.time*f));
        }
        if segments.is_empty(){return None}
        let step=((hi-lo).max_element()/180.).max(4.);
        let pad=Vec2::splat(radius+2.*step);
        let size=((hi-lo+2.*pad)/step).ceil();
        let (w,h)=(size.x as usize+1,size.y as usize+1);
        let mut grid=Self{base:lo-pad,step,w,h,t:vec![f32::INFINITY;w*h]};
        let walls:Vec<_>=p.survey.barriers.iter().map(|[a,b]|rect(a.min(*b),a.max(*b))).collect();
        for (a,b,t,dt) in segments{
            let d=b-a;
            let steps=(d.length()/radius.max(step)).ceil().max(1.) as usize;
            let span=(1.5*radius.max(step)/step).ceil() as usize+1;
            for k in 0..steps{
                let Some(i)=grid.index(a+d*((k as f32+0.5)/steps as f32)) else{continue};
                for y in (i/w).saturating_sub(span)..=(i/w+span).min(h-1){
                    for x in (i%w).saturating_sub(span)..=(i%w+span).min(w-1){
                        let j=y*w+x;
                        if grid.t[j]<=t{continue}
                        let q=grid.point(j);
                        let f=((q-a).dot(d)/d.length_squared().max(0.0001)).clamp(0.,1.);
                        if (f*steps as f32).floor().min((steps-1) as f32) as usize!=k{continue}
                        let foot=a+d*f;
                        let meters=q.distance(foot);
                        let cost=t+f*dt+meters/1.35;
                        if meters>radius||cost>=grid.t[j]{continue}
                        let ray=geo::Line::new((foot.x as f64,foot.y as f64),(q.x as f64,q.y as f64));
                        if !walls.iter().any(|wall|wall.intersects(&ray)){grid.t[j]=cost;}
                    }
                }
            }
        }
        Some(grid)
    }
    // March each square around its centre to resolve saddle cases. Clip both
    // thresholds so transparent time bands never stack over a faster band.
    fn paint(&self,levels:&[u32],report:&mut Report)->Vec<f32>{
        let mut areas=vec![0.;levels.len()];
        for y in 0..self.h-1{for x in 0..self.w-1{
            let i=y*self.w+x;
            let corners=[i,i+1,i+self.w+1,i+self.w].map(|j|(self.point(j),self.t[j]));
            let low=corners.iter().map(|x|x.1).fold(f32::INFINITY,f32::min);
            if low>*levels.last().unwrap() as f32*60.{continue}
            let high=corners.iter().map(|x|x.1).fold(0.,f32::max);
            let center=((corners[0].0+corners[2].0)*0.5,corners.iter().map(|x|x.1).sum::<f32>()*0.25);
            let mut bottom=-1.;
            for (j,&mins) in levels.iter().enumerate(){
                let top=mins as f32*60.;
                if low<=top&&high>bottom{
                    let color=COLORS[j].linear_multiply(0.45);
                    if low>bottom&&high<=top{
                        for b in [1,2]{report.faces.push(([corners[0].0,corners[b].0,corners[b+1].0],color));}
                        areas[j]+=self.step*self.step;
                    }else{
                        for k in 0..4{
                            // Clip the coverage mask once before interpolating travel times.
                            // Missing cells have no time and must not invent slower bands.
                            let tri=[center,corners[k],corners[(k+1)%4]];
                            let mut ring=Vec::with_capacity(5);
                            for h in 0..3{
                                let (a,t)=tri[h];let (b,u)=tri[(h+1)%3];
                                if t.is_finite(){ring.push((a,t));}
                                if t.is_finite()!=u.is_finite(){ring.push(((a+b)*0.5,t.min(u)));}
                            }
                            for (cut,upper) in [(top,true),(bottom,false)]{
                                let input=std::mem::take(&mut ring);
                                for m in 0..input.len(){
                                    let (a,t)=input[m];let (b,u)=input[(m+1)%input.len()];
                                    if (t<=cut)==upper{ring.push((a,t));}
                                    if (t<=cut)!=(u<=cut){
                                        let f=(cut-t)/(u-t);
                                        ring.push((a.lerp(b,f),cut));
                                    }
                                }
                            }
                            for m in 2..ring.len(){
                                let tri=[ring[0].0,ring[m-1].0,ring[m].0];
                                areas[j]+=(tri[1]-tri[0]).perp_dot(tri[2]-tri[0]).abs()*0.5;
                                report.faces.push((tri,color));
                            }
                        }
                    }
                }
                bottom=top;
            }
        }}
        areas
    }
}
#[derive(Default)]
pub(super) struct Panel{
    tab:u8,mode:usize,pick:u8,starts:Vec<Vec2>,dest:Option<Vec2>,
    levels:[u32;5],radius:f32,space:f32,interval:u32,demand:f32,capacity:f32,
    stops:Vec<u64>,report:Report,
}
impl Panel{
    pub(super) fn legend(&self)->Vec<(String,Ink)>{
        if self.report.rows.is_empty(){return vec![("Road network".into(),Ink::GRAY)]}
        match self.tab{
            3=>self.report.rows.iter().filter(|x|x.0!=Ink::GRAY).map(|(c,s)|(s.split(" · ").next().unwrap_or("").to_string(),*c)).collect(),
            4=>vec![("Main network".into(),COLORS[0]),("Disconnected".into(),COLORS[1]),("Dead end".into(),COLORS[3]),("One-way sink".into(),COLORS[4])],
            5=>vec![("Fastest".into(),COLORS[0]),("Detour".into(),COLORS[3])],
            6=>vec![("Scenario line".into(),COLORS[0]),("Stop".into(),COLORS[1]),("Transfer".into(),COLORS[3])],
            _=>vec![("Below 80%".into(),COLORS[0]),("80–100%".into(),COLORS[3]),("Over capacity".into(),COLORS[4])],
        }
    }
    pub(super) fn invalidate(&mut self){self.report=default();}
    fn access(&mut self,n:&Net,p:&Planning,s:&StreetEditor,import:&ImportState,starts:&[usize]){
        let mut levels=self.levels.to_vec();levels.sort();levels.dedup();
        let limit=*levels.last().unwrap() as f32*60.;
        let r=n.solve(starts,limit,None);
        let Some(grid)=Field::build(n,&r,limit,self.radius,p) else{self.report.note("No outgoing links".into());return};
        let areas=grid.paint(&levels,&mut self.report);
        let walk;
        let pins=if self.mode==0{&n.pins}else{walk=walk::Graph::build(p,s,import);&walk.pins};
        let homes:HashMap<_,_>=p.buildings.iter().filter(|b|b.kind==0).map(|b|(
            format!("B{}",p.building_ids.get(&b.key).unwrap_or(&b.key)),b.footprint.unsigned_area() as f32*b.count as f32/self.space)).collect();
        let mut area=0.;
        for (i,&m) in levels.iter().enumerate(){
            area+=areas[i];
            let(mut buildings,mut stops,mut pop)=(0,0,0f32);
            for (name,q,id) in pins{
                let time=if self.mode==0{id.map(|v|r.dist[v])}else{grid.index(*q).map(|j|grid.t[j])};
                if time.is_some_and(|t|t<=m as f32*60.){
                    if name.starts_with('S'){stops+=1;}
                    if name.starts_with('B'){buildings+=1;pop+=homes.get(name).copied().unwrap_or(0.);}
                }
            }
            self.report.rows.push((COLORS[i],format!("{m} min · {:.1} ha · {buildings} buildings · ~{pop:.0} residents · {stops} stops",area/10000.)));
        }
        self.report.note(format!("Cumulative · {:.1} m grid · residential floor area estimate. {}",grid.step,if self.mode==0{"Counts use connected entrances."}else{"Counts use grid cells at entrances."}));
    }

    fn route(&mut self,n:&Net,a:usize,b:usize,compare:bool){
        let r=n.solve(&[a],f32::INFINITY,None);
        let path=r.path(b);
        let label=MODES[self.mode];
        if path.is_empty(){
            self.report.note(format!("{label} · {}",if a==b{"Same snapped node"}else{"No legal path"}));return
        }
        let length=|path:&[(usize,Link)]|path.iter().map(|x|x.1.len).sum::<f32>();
        if compare{
            self.report.note(format!("{label} · {:.0} m · {:.1} min",length(&path),r.dist[b]/60.));return
        }
        if self.tab==7{
            let(mut peak,mut delay)=(0f32,0f32);
            for (u,e) in path{
                let ratio=self.demand/(self.capacity*e.lanes);
                peak=peak.max(ratio);delay+=e.time*0.15*ratio.powi(4);
                self.report.lines.push(([n.xy[u],n.xy[e.v]],COLORS[if ratio>1.{4}else if ratio>=0.8{3}else{0}]));
            }
            self.report.note(format!("Peak volume / capacity · {peak:.2}"));
            self.report.note(format!("Free flow {:.1} min · loaded {:.1} min",r.dist[b]/60.,(r.dist[b]+delay)/60.));
            for (i,label) in [(0,"Below 80%"),(3,"80–100%"),(4,"Over capacity")]{self.report.rows.push((COLORS[i],label.into()));}
            return
        }
        let alt=n.solve(&[a],f32::INFINITY,Some(path[path.len()/2].1.id));
        let other=alt.path(b);
        if other.is_empty(){self.report.note("No detour around middle link".into());}
        else{
            self.report.rows.push((COLORS[3],format!("Detour · {:.0} m · {:.1} min",length(&other),alt.dist[b]/60.)));
            for (u,e) in other{self.report.lines.push(([n.xy[u],n.xy[e.v]],COLORS[3]));}
        }
        self.report.rows.push((COLORS[0],format!("{label} · {:.0} m · {:.1} min",length(&path),r.dist[b]/60.)));
        for (u,e) in path{self.report.lines.push(([n.xy[u],n.xy[e.v]],COLORS[0]));}
    }
    fn transit(&mut self,p:&Planning,s:&StreetEditor,import:&ImportState){
        let w=Net::build(p,s,import,0);
        let pins:HashMap<_,_>=w.pins.iter().filter_map(|(name,_,id)|Some((name.strip_prefix('S')?.parse::<u64>().ok()?,(*id)?))).collect();
        let mut transfers=HashSet::new();
        for stop in &p.stops{
            self.report.dots.push((stop.p,COLORS[if self.stops.contains(&stop.id){0}else{1}]));
            if !self.stops.contains(&stop.id){continue}
            if let Some(&v)=pins.get(&stop.id){
                let r=w.solve(&[v],300.,None);
                for other in &p.stops{
                    if other.mode!=stop.mode && pins.get(&other.id).is_some_and(|&j|r.dist[j]<=300.){
                        transfers.insert(other.id);
                    }
                }
            }
        }
        for stop in &p.stops{if transfers.contains(&stop.id){self.report.dots.push((stop.p,COLORS[3]));}}
        self.report.rows.push((COLORS[1],format!("{} stops · {} linked to walk network",p.stops.len(),pins.len())));
        self.report.rows.push((COLORS[3],format!("{} intermodal stops within 5 min on foot",transfers.len())));
        let seq:Vec<_>=self.stops.iter().filter_map(|id|p.stops.iter().find(|x|x.id==*id)).collect();
        if seq.len()<2{self.report.note("Select two or more stops in order".into());return}
        let n=Net::build(p,s,import,if seq[0].mode>=2{3}else{1});
        let mut time=0.;
        for pair in seq.windows(2){
            if pair[0].mode!=pair[1].mode{self.report.note("Choose stops of one service type".into());return}
            let Some((a,b))=n.snap(pair[0].p).zip(n.snap(pair[1].p)) else{self.report.note("Stop outside network".into());return};
            let r=n.solve(&[a],f32::INFINITY,None);
            if a==b||!r.dist[b].is_finite(){self.report.note("Unresolved leg · check network and stops".into());return}
            time+=r.dist[b];
            for (u,e) in r.path(b){self.report.lines.push(([n.xy[u],n.xy[e.v]],COLORS[0]));}
        }
        self.report.rows.push((COLORS[0],format!("Scenario · {:.1} min running · {:.1} min average wait",time/60.,self.interval as f32/2.)));
    }
    fn calculate(&mut self,p:&Planning,s:&StreetEditor,import:&ImportState){
        self.report=default();self.pick=0;
        if self.tab==6{return self.transit(p,s,import)}
        let n=Net::build(p,s,import,self.mode);
        if !n.active.contains(&true){self.report.note("No network for this mode".into());return}
        if self.tab==4{return self.report.connectivity(&n,p)}
        let Some(starts)=self.starts.iter().map(|&q|n.snap(q)).collect::<Option<Vec<_>>>() else{self.report.note("Origin outside snap range".into());return};
        if starts.is_empty(){self.report.note("Select origin on map".into());return}
        for &u in &starts{self.report.dots.push((n.xy[u],COLORS[0]));}
        if self.tab==3{return self.access(&n,p,s,import,&starts)}
        let Some(q)=self.dest else{self.report.note("Select destination".into());return};
        let Some(b)=n.snap(q) else{self.report.note("Destination outside snap range".into());return};
        self.report.dots.push((n.xy[b],COLORS[4]));
        self.route(&n,starts[0],b,false);
        if self.tab==5{
            let selected=self.mode;
            for m in 0..4{
                if m==selected{continue}
                let other=Net::build(p,s,import,m);
                self.mode=m;
                if let Some((a,b))=other.snap(self.starts[0]).zip(other.snap(q)){self.route(&other,a,b,true)}
                else{self.report.note(format!("{} · outside network",MODES[m]));}
            }
            self.mode=selected;
        }
    }

    fn ui(&mut self,ui:&mut egui::Ui,p:&Planning,s:&StreetEditor,import:&ImportState){
        if self.interval==0{self.levels=[5,10,15,20,30];self.radius=40.;self.space=35.;self.interval=10;self.demand=800.;self.capacity=1200.;}
        if self.tab!=p.stats_tab{
            self.tab=p.stats_tab;self.report=default();self.pick=0;
            if self.tab!=3{self.starts.truncate(1);}
            if self.tab==7{self.mode=1;}
        }
        ui.heading(["Accessibility","Connectivity","Routes","Public transport","Traffic"][(self.tab-3) as usize]);
        ui.small("Entire network · 2D plan");
        let mut changed=false;
        if self.tab<=5{
            ui.horizontal_wrapped(|ui|{for (i,label) in MODES.iter().enumerate(){changed|=ui.selectable_value(&mut self.mode,i,*label).changed();}});
        }
        if matches!(self.tab,3|5|7){
            ui.horizontal_wrapped(|ui|{
                if ui.selectable_label(self.pick==1,"Set A").clicked(){self.pick=1;}
                if self.tab==3{
                    if ui.selectable_label(self.pick==2,format!("Add origin ({})",self.starts.len())).clicked(){self.pick=2;}
                }else if ui.selectable_label(self.pick==3,"Set B").clicked(){self.pick=3;}
                if ui.button("Clear").clicked(){self.starts.clear();self.dest=None;self.pick=0;changed=true;}
            });
            ui.small(if self.pick>0{"Click on the plan · Esc cancels"}else{"Nearest active node within 150 m · travel between snapped nodes"});
        }
        match self.tab{
            3=>{
                ui.label("Time bands · minutes");
                ui.horizontal_wrapped(|ui|{for m in &mut self.levels{changed|=ui.add(egui::DragValue::new(m).range(1..=180)).changed();}});
                changed|=ui.add(egui::Slider::new(&mut self.radius,10.0..=100.).text("Off-network m")).changed();
                changed|=ui.add(egui::Slider::new(&mut self.space,10.0..=100.).text("m² per resident")).changed();
                ui.small("Approximate coverage · final walk at 1.35 m/s. Survey barriers block final access.");
            }
            4=>{ui.small("Weak components ignore direction. Sinks have no outgoing link.");}
            5=>{ui.small("Fastest path and detour avoiding its middle link. Modes snap independently.");}
            6=>{
                ui.small("Scenario line · choose stops in travel order. Bus follows motor roads, tram and train follow rail. No dwell time.");
                changed|=ui.add(egui::Slider::new(&mut self.interval,1..=90).text("Headway min")).changed();
                ui.horizontal_wrapped(|ui|{
                    for stop in &p.stops{
                        let rank=self.stops.iter().position(|&id|id==stop.id);
                        let label=format!("{} {} #{}",rank.map_or(String::new(),|i|format!("{}.",i+1)),["Bus","BRT","Tram","Rail"][stop.mode.min(3) as usize],stop.id);
                        if ui.selectable_label(rank.is_some(),label).clicked(){
                            if let Some(i)=rank{self.stops.remove(i);}else{self.stops.push(stop.id);}changed=true;
                        }
                    }
                });
            }
            _=>{
                ui.small("Single A–B demand scenario · all vehicles on fastest car route. BPR delay model, α 0.15, β 4. Unknown lane counts use one lane.");
                changed|=ui.add(egui::Slider::new(&mut self.demand,0.0..=5000.).text("Vehicles/h")).changed();
                changed|=ui.add(egui::Slider::new(&mut self.capacity,300.0..=2500.).text("Vehicles/h/lane")).changed();
            }
        }
        if changed{self.report=default();}
        ui.separator();
        if ui.button("Calculate").clicked(){self.calculate(p,s,import);}
        for (color,msg) in &self.report.rows{
            ui.horizontal_wrapped(|ui|{let (dot,_)=ui.allocate_exact_size(egui::vec2(10.,15.),egui::Sense::hover());ui.painter().circle_filled(dot.center(),4.,*color);ui.label(msg);});
        }
    }
    pub(super) fn draw(&self,paint:&egui::Painter,project:impl Fn(Vec2)->egui::Pos2){
        let mut mesh=egui::Mesh::default();
        for (tri,c) in &self.report.faces{
            let i=mesh.vertices.len() as u32;
            for &q in tri{mesh.colored_vertex(project(q),*c);}
            mesh.add_triangle(i,i+1,i+2);
        }
        if !mesh.vertices.is_empty(){paint.add(egui::Shape::mesh(mesh));}
        for (line,c) in &self.report.lines{paint.line_segment(line.map(&project),egui::Stroke::new(4_f32,*c));}
        for &(q,c) in &self.report.dots{paint.circle_filled(project(q),5.,c);}
        if matches!(self.tab,3|5|7){
            for (i,&q) in self.starts.iter().enumerate().chain(self.dest.filter(|_|self.tab!=3).iter().map(|q|(usize::MAX,q))){
                let pos=project(q);
                paint.circle_filled(pos,11.,Ink::from_rgb(25,41,67));
                paint.text(pos,egui::Align2::CENTER_CENTER,if i==usize::MAX{"B".into()}else if i==0{"A".into()}else{format!("{}",i+1)},egui::FontId::proportional(12.),Ink::WHITE);
            }
        }
    }
}
impl Planning{
    pub fn analytics_panel(&mut self,ui:&mut egui::Ui,s:&StreetEditor,import:&ImportState,orbit:&mut Orbit,mirror:bool){
        let mut panel=std::mem::take(&mut self.analysis);
        panel.ui(ui,self,s,import);
        let r=&panel.report;
        if (!r.faces.is_empty()||!r.lines.is_empty()||!r.dots.is_empty()) && ui.button("Fit result to plan").clicked(){
            let mut lo=Vec2::splat(f32::INFINITY);let mut hi=-lo;
            for &q in r.faces.iter().flat_map(|x|&x.0).chain(r.lines.iter().flat_map(|x|&x.0)).chain(r.dots.iter().map(|x|&x.0)){
                lo=lo.min(q);hi=hi.max(q);
            }
            let screen=ui.ctx().screen_rect();
            let scale=((hi.x-lo.x)/(screen.width()-710.).max(150.)).max((hi.y-lo.y)/(screen.height()-180.).max(150.)).max(0.08);
            orbit.distance=scale*screen.height()/0.83;
            let center=(hi+lo)*0.5;
            orbit.target.x=center.x+if mirror{-115.}else{115.}*scale;
            orbit.target.z=center.y;
        }
        self.analysis=panel;
    }
    pub fn analytics_input(&mut self,ctx:&egui::Context,orbit:&Orbit){
        let a=&mut self.analysis;
        if ctx.input(|i|i.key_pressed(egui::Key::Escape)){a.pick=0;}
        if a.pick==0||ctx.is_pointer_over_area(){return}
        if let Some(pos)=ctx.input(|i|i.pointer.interact_pos().filter(|_|i.pointer.primary_clicked())){
            let d=pos-ctx.screen_rect().center();
            let q=orbit.target.xz()+Vec2::new(d.x,d.y)*(orbit.distance*0.83/ctx.screen_rect().height());
            match a.pick{1=>a.starts=vec![q],2=>a.starts.push(q),_=>a.dest=Some(q)}
            a.pick=if a.pick==1&&a.tab!=3&&a.dest.is_none(){3}else{0};
            a.report=default();
        }
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn directed_detour_turn_and_multiple_origins(){
        let mut n=Net::new(vec![Vec2::ZERO;4]);
        for (i,(a,b,t)) in [(0,1,1.),(1,2,1.),(0,3,4.),(3,1,2.)].into_iter().enumerate(){n.add(a,b,i,t,1.,1.);}
        assert_eq!(n.solve(&[0],100.,None).dist[2],2.);
        assert_eq!(n.solve(&[0],100.,Some(0)).dist[2],7.);
        n.forbidden.insert((1,0,1));
        assert_eq!(n.solve(&[0],100.,None).path(2).len(),3);
        assert_eq!(n.solve(&[0,1],100.,None).dist[2],1.);
        assert!(n.solve(&[2],100.,None).dist[0].is_infinite());
    }
    #[test]
    fn partial_edge_barrier_and_disconnected_island(){
        let mut n=Net::new(vec![Vec2::ZERO,Vec2::X*200.,Vec2::Y*100.,Vec2::splat(100.)]);
        n.add(0,1,0,200.,200.,1.);n.add(2,3,1,1.,100.,1.);
        let r=n.solve(&[0],60.,None);
        let mut p=Planning::default();
        p.survey.barriers.push([Vec2::new(0.,5.),Vec2::new(50.,7.)]);
        let g=Field::build(&n,&r,60.,20.,&p).unwrap();
        let at=|q|g.t[g.index(q).unwrap()];
        assert_eq!(at(Vec2::X*40.),40.);
        assert!(at(Vec2::new(20.,12.)).is_infinite());
        assert!(at(Vec2::X*72.)>60.);
        assert!(g.index(Vec2::Y*100.).is_none());
        let areas=g.paint(&[1,2,3],&mut Report::default());
        assert!(areas[0]>0.);
        assert_eq!(areas[2],0.);
    }
}

impl Panel{
    pub(super) fn sheet_report(&self,s:&mut crate::publishing::auto::Scene){
        if self.report.lines.is_empty()&&self.report.faces.is_empty()&&self.report.dots.is_empty(){return}
        let rgb=|c:Ink|[c.r(),c.g(),c.b()];
        s.analysis=match self.tab{3=>"Accessibility",4=>"Connectivity",5=>"Routes",6=>"Public transport",_=>"Traffic"}.into();
        for (a,c) in &self.report.faces{
            let [r,g,b,_]=c.to_srgba_unmultiplied();
            s.overlay.push((a.to_vec(),[r,g,b].map(|v|v/2+120)));
        }
        for (a,c) in &self.report.lines{s.overlay.push((a.to_vec(),rgb(*c)));}
        for (a,c) in &self.report.dots{s.overlay.push((vec![*a],rgb(*c)));}
        s.report=self.report.rows.iter().map(|(c,m)|(m.clone(),rgb(*c))).collect();
    }
}
