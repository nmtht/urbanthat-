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
