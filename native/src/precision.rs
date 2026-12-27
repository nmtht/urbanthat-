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
            for (i,t) in s.streets.iter().enumerate(){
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
            ui.add(egui::DragValue::new(v).prefix(label).speed(0.1).max_decimals(4).suffix(" m"));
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
        egui::Window::new("Precision").open(&mut open).default_width(310.).resizable(true)
            .vscroll(true).show(ctx,|ui|{
            self.numeric(ui,s,&mut panel);
            self.vertex_ui(ui,s,&mut panel);
            if !self.notice.is_empty(){ui.separator();ui.label(&self.notice);}
        });
        panel.open=open;
        self.precision=panel;
    }

    fn numeric(&mut self,ui:&mut egui::Ui,s:&mut StreetEditor,t:&mut Panel){
        let road=self.tool==PlanTool::None && matches!(s.tool,Tool::Line|Tool::Curve);
        let closed=matches!(self.tool,PlanTool::Zone|PlanTool::Parking|PlanTool::Boundary);
        if !road && !closed && !matches!(self.tool,PlanTool::Bridge|PlanTool::Tunnel|PlanTool::Viaduct){
            ui.small("Start a line, curve, structure or polygon to enter coordinates.");
            return
        }
        let draft=if road{&s.draft}else{&self.draft};
        let count=draft.len();
        let last=draft.last().copied();
        ui.strong(format!("Point {} · local metres",count+1));
        xy(ui,&mut t.point);
        let mut add=ui.button("Add X/Z").clicked().then_some(t.point);
        if let Some(origin)=last {
            ui.small(format!("From {:.3}, {:.3} · 0° +X, 90° +Z",origin.x,origin.y));
            ui.horizontal(|ui|{
                ui.add(egui::DragValue::new(&mut t.length).range(0.0..=1e6).speed(0.1).suffix(" m"));
                ui.add(egui::DragValue::new(&mut t.angle).speed(0.5).suffix("°"));
            });
            if count>=2 {
                let v=origin-draft[count-2];
                ui.horizontal(|ui|{
                    for (label,offset) in [("Parallel",0.),("Left",90.),("Right",-90.)]{
                        if ui.button(label).clicked(){t.angle=v.y.atan2(v.x).to_degrees()+offset;}
                    }
                });
            }
            if ui.button("Add length / angle").clicked(){add=Some(polar(origin,t.length,t.angle));}
            if ui.button("Remove last point").clicked(){
                if road{s.draft.pop();}else{self.draft.pop();}
                return
            }
        }
        if closed && count>=3 && ui.button("Close polygon").clicked(){
            if valid(&self.draft){complete(self,s)}else{self.notice="Invalid polygon. Edit the draft.".into()}
            return
        }
        let Some(q)=add else{return};
        if !q.is_finite()||q.abs().max_element()>1e7||last.is_some_and(|p|p.distance(q)<0.2){
            self.notice="Check coordinates and minimum length (0.20 m).".into();return
        }
        if road {
            s.draft.push(q);
            let n=if s.tool==Tool::Line{2}else{3};
            if s.draft.len()==n{
                let p=std::mem::take(&mut s.draft);
                s.add(if n==3{crate::streets::quadratic(p[0],p[1],p[2])}else{p});
                self.adopt_street(s);
            }
        }else{
            if !closed && last.is_some_and(|a|a.distance(q)<10.){self.notice="Minimum structure length is 10 m.".into();return}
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
        if !matches!(pick,Pick::Zone(_)|Pick::Parking(_)|Pick::Boundary|Pick::Street(_)|Pick::Structure(_)){return}
        let Some(id)=self.object_id(pick,s) else{return};
        let mut v=self.vertices(s);
        if v.len()<2{return}
        let closed=matches!(pick,Pick::Zone(_)|Pick::Parking(_)|Pick::Boundary);
        let fixed=matches!(pick,Pick::Structure(_));
        ui.collapsing("Vertices & edges",|ui|{
            if self.is_locked(s){ui.label("Locked");return}
            t.vertex=t.vertex.clamp(1,v.len());
            ui.add(egui::Slider::new(&mut t.vertex,1..=v.len()).text("Vertex"));
            let i=t.vertex-1;
            if t.target!=Some((id,i,v[i])){t.target=Some((id,i,v[i]));t.xy=v[i];}
            xy(ui,&mut t.xy);
            let mut changed=false;
            if ui.button("Set vertex").clicked(){v[i]=t.xy;changed=true}
            if !fixed && !changed && v.len()>if closed{3}else{2} && ui.button("Delete vertex").clicked(){
                v.remove(i);changed=true;
            }
            if !changed && (closed||i+1<v.len()){
                let j=(i+1)%v.len();
                ui.label(format!("Edge {} → {} · {:.3} m",i+1,j+1,v[i].distance(v[j])));
                if !fixed && ui.button("Insert midpoint").clicked(){
                    let mid=(v[i]+v[j])*0.5;
                    v.insert(i+1,mid);t.vertex=i+2;changed=true;
                }else{
                    ui.small("Move both endpoints by ΔX / ΔZ");
                    xy(ui,&mut t.shift);
                    if ui.button("Move edge").clicked(){v[i]+=t.shift;v[j]+=t.shift;changed=true;}
                }
            }
            if changed{
                if v.iter().any(|q|!q.is_finite()||q.abs().max_element()>1e7)||(closed&&!simple_ring(&v)){
                    self.notice="Invalid edit. Original preserved.".into();return
                }
                self.apply_vertices(s,v);
            }
        });
    }
}
