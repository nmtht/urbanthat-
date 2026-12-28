use super::*;
use std::collections::{HashMap,HashSet};
#[derive(Default)]
pub(crate) struct Contacts {
    bins:HashMap<(i32,i32,i32),Vec<usize>>,
    groups:Vec<(Vec2,Vec<(Vec2,u64,u64)>)>,
}
impl Contacts{
    fn key(p:Vec2,layer:i32)->(i32,i32,i32){((p.x/4.).floor() as i32,(p.y/4.).floor() as i32,layer)}
    pub fn add(&mut self,p:Vec2,layer:i32,a:u64,b:u64){
        if a==b{return}
        let (x,y,z)=Self::key(p,layer);
        for i in x-1..=x+1 {for j in y-1..=y+1 {
            for &k in self.bins.get(&(i,j,z)).into_iter().flatten(){
                let (q,items)=&mut self.groups[k];
                if p.distance(*q)<=3. && items.iter().any(|&(_,u,v)|a==u||a==v||b==u||b==v){
                    items.push((p,a,b));return
                }
            }
        }}
        self.bins.entry((x,y,z)).or_default().push(self.groups.len());
        self.groups.push((p,vec![(p,a,b)]));
    }
    pub fn finish(self)->Centers{
        let mut out=Centers::default();
        for ((_,_,layer),indices) in self.bins{
            for k in indices{
                let items=&self.groups[k].1;
                if items.len()<3{continue}
                let pairs:HashSet<_>=items.iter().map(|&(_,a,b)|(a.min(b),a.max(b))).collect();
                let ids:HashSet<_>=pairs.iter().flat_map(|&(a,b)|[a,b]).collect();
                // Require a cycle of pairwise contacts. Two adjacent T junctions stay separate.
                if pairs.len()<ids.len(){continue}
                let center=items.iter().map(|x|x.0).sum::<Vec2>()/items.len() as f32;
                for &(p,_,_) in items{out.0.entry(Centers::cell(p,layer)).or_default().push((p,center));}
            }
        }
        out
    }
}
#[derive(Default)]
pub(crate) struct Centers(HashMap<(i32,i32,i32),Vec<(Vec2,Vec2)>>);
impl Centers{
    fn cell(p:Vec2,z:i32)->(i32,i32,i32){(p.x.floor() as i32,p.y.floor() as i32,z)}
    pub fn at(&self,p:Vec2,layer:i32)->Vec2{
        if self.0.is_empty(){return p}
        let (x,y,z)=Self::cell(p,layer);
        for i in x-1..=x+1{for j in y-1..=y+1{
            if let Some(&(_,c))=self.0.get(&(i,j,z)).into_iter().flatten().find(|(q,_)|q.distance(p)<0.36){return c}
        }}
        p
    }
}
#[test]
fn three_offset_axes_share_one_node(){
    let mut e=StreetEditor::default();
    for (a,b) in [(-Vec2::X,Vec2::X),(-Vec2::Y,Vec2::Y),(-Vec2::ONE,Vec2::ONE)]{
        let d=if a==-Vec2::ONE{Vec2::Y}else{Vec2::ZERO};
        e.add(vec![a*50.+d,b*50.+d]);
    }
    let g=build_network(&e.streets,&[],&[]);
    assert_eq!(g.stats.branches,1);
    let segs:Vec<_>=e.streets.iter().enumerate().map(|(i,s)|Segment{street:i,
        a:s.points[0],b:s.points[1],offset:0.,len:s.points[0].distance(s.points[1])}).collect();
    let nodes=intersections(&segs,&e.streets);
    assert_eq!(nodes.len(),1);
    assert_eq!(nodes[0].arms.len(),6);
}
