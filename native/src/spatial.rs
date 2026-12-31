use super::*;
use rstar::{AABB, RTree, RTreeObject};

struct Entry(usize, AABB<[f64; 2]>);
impl RTreeObject for Entry {
    type Envelope = AABB<[f64; 2]>;
    fn envelope(&self) -> Self::Envelope { self.1 }
}

fn envelope(rect: geo::Rect<f64>) -> AABB<[f64; 2]> {
    AABB::from_corners([rect.min().x, rect.min().y], [rect.max().x, rect.max().y])
}

pub(super) struct Index(RTree<Entry>);
impl Index {
    pub fn new(items: &[Polygon<f64>]) -> Self {
        Self(RTree::bulk_load(items.iter().enumerate().filter_map(|(i,p)|
            Some(Entry(i,envelope(p.bounding_rect()?)))).collect()))
    }

    pub fn append(&mut self, i: usize, p: &Polygon<f64>) {
        if let Some(b)=p.bounding_rect() { self.0.insert(Entry(i,envelope(b))); }
    }

    pub fn nearby(&self, region: &MultiPolygon<f64>, items: &[Polygon<f64>], first: usize) -> Vec<Polygon<f64>> {
        let Some(b)=region.bounding_rect() else { return vec![] };
        let mut ids: Vec<_> = self.0.locate_in_envelope_intersecting(&envelope(b))
            .map(|e|e.0).filter(|i|*i>=first).collect();
        // Keep original subtraction order, including earlier zones.
        ids.sort_unstable();
        ids.into_iter().map(|i|items[i].clone()).collect()
    }
}

#[test]
fn same_clipping_with_incremental_obstacles() {
    let area=MultiPolygon(vec![rect(Vec2::ZERO,Vec2::splat(30.))]);
    let mut items=vec![rect(Vec2::splat(40.),Vec2::splat(60.)), rect(Vec2::splat(10.),Vec2::splat(20.))];
    let mut index=Index::new(&items);
    items.push(rect(Vec2::splat(-5.),Vec2::splat(15.)));
    index.append(2,&items[2]);
    let local=index.nearby(&area,&items,0);
    assert_eq!(local,items[1..]);
    assert_eq!(subtract(area.clone(),&items),subtract(area,&local));
}

/// Boundary clipping fast paths for measurements. A subject envelope that
/// intersects no boundary-ring edge lies entirely in one component of the
/// complement of those rings. Classifying one point is then sufficient.
/// Any potential boundary or hole interaction falls back to the existing
/// exact overlay/segment clip. Envelopes only reject impossible interactions;
/// they never replace the actual shape.
pub(super) struct BoundaryIndex<'a>{
    region:&'a Polygon<f64>,
    edges:RTree<Entry>,
}
fn pad_for_segment(a:Vec2,b:Vec2)->f64{
    // Match the native crossing routine's ±0.0001 parameter tolerance, plus
    // conservative f32 rounding margin for large world coordinates.
    let [ax,ay]=a.to_array().map(f64::from);
    let [bx,by]=b.to_array().map(f64::from);
    let span=(bx-ax).abs().max((by-ay).abs());
    let magnitude=ax.abs().max(ay.abs()).max(bx.abs()).max(by.abs());
    0.00011*span + 16.*f32::EPSILON as f64*magnitude + 0.001
}
fn padded_envelope(a:[f64;2],b:[f64;2],pad:f64)->AABB<[f64;2]>{
    AABB::from_corners([a[0].min(b[0])-pad,a[1].min(b[1])-pad],
                       [a[0].max(b[0])+pad,a[1].max(b[1])+pad])
}
impl<'a> BoundaryIndex<'a>{
    pub(super) fn new(region:&'a Polygon<f64>)->Self{
        let segments=std::iter::once(region.exterior()).chain(region.interiors())
            .flat_map(|ring|ring.0.windows(2));
        let edges=segments.enumerate().map(|(i,w)|{
            let a=Vec2::new(w[0].x as f32,w[0].y as f32);
            let b=Vec2::new(w[1].x as f32,w[1].y as f32);
            let pad=pad_for_segment(a,b);
            Entry(i,padded_envelope([w[0].x,w[0].y],[w[1].x,w[1].y],pad))
        }).collect();
        Self{region,edges:RTree::bulk_load(edges)}
    }
    fn touches_boundary(&self,env:&AABB<[f64;2]>)->bool{
        self.edges.locate_in_envelope_intersecting(env).next().is_some()
    }
    pub(super) fn area(&self,p:&Polygon<f64>)->f64{
        let Some(bounds)=p.bounding_rect()else{return 0.};
        if !self.touches_boundary(&envelope(bounds)){
            let Some(point)=p.exterior().0.first()else{return 0.};
            return if self.region.intersects(&geo::Point::from(*point)){p.unsigned_area()}else{0.};
        }
        MultiPolygon(vec![p.clone()]).intersection(&MultiPolygon(vec![self.region.clone()])).unsigned_area()
    }
    pub(super) fn length(&self,a:Vec2,b:Vec2)->f32{
        let len=a.distance(b);
        if len<0.0001{return 0.}
        if a.is_finite()&&b.is_finite()&&len.is_finite(){
            let env=padded_envelope(a.to_array().map(f64::from),b.to_array().map(f64::from),pad_for_segment(a,b));
            if !self.touches_boundary(&env){
                let q=a.lerp(b,0.5);
                return if self.region.intersects(&geo::Point::new(q.x as f64,q.y as f64)){len}else{0.};
            }
        }
        // Preserve the established tolerances, splitting and midpoint checks
        // for every segment that may contact any boundary ring.
        super::clipped_length(a,b,Some(self.region))
    }
}

#[cfg(test)]
mod boundary_tests {
    use super::*;
    fn region()->Polygon<f64>{
        let outer=LineString::from(vec![(0.,0.),(100.,0.),(100.,100.),(60.,100.),(60.,40.),(40.,40.),(40.,100.),(0.,100.),(0.,0.)]);
        let hole=LineString::from(vec![(10.,10.),(10.,25.),(25.,25.),(25.,10.),(10.,10.)]);
        Polygon::new(outer,vec![hole])
    }
    #[test]fn indexed_area_equals_exact_with_concavity_holes_and_touching(){
        let boundary=region();let index=BoundaryIndex::new(&boundary);
        let mut cases=Vec::new();
        // Sweep inside, exterior, across notch, hole, outer boundary and vertices.
        for x in (-20..=110).step_by(5){for y in (-20..=110).step_by(5){
            let a=Vec2::new(x as f32,y as f32);
            for size in [2.,13.,45.] {cases.push(rect(a,a+Vec2::splat(size)));}
        }}
        cases.push(rect(Vec2::splat(-200.),Vec2::splat(200.))); // encloses the region
        cases.push(Polygon::new(LineString::from(vec![(70.,10.),(95.,10.),(95.,30.),(70.,30.),(70.,10.)]),
            vec![LineString::from(vec![(75.,15.),(75.,20.),(80.,20.),(80.,15.),(75.,15.)])]));
        for p in cases{
            let expected=MultiPolygon(vec![p.clone()]).intersection(&MultiPolygon(vec![boundary.clone()])).unsigned_area();
            let got=index.area(&p);
            assert!((got-expected).abs()<1e-7*expected.max(1.),"indexed area {got} != exact {expected}");
        }
    }
    #[test]fn indexed_length_equals_original_when_crossing_notch_or_holes(){
        let boundary=region();let index=BoundaryIndex::new(&boundary);
        let mut cases=Vec::new();
        for x in (-20..=120).step_by(5){for y in (-20..=120).step_by(5){
            let a=Vec2::new(x as f32,y as f32);
            for off in [Vec2::new(2.,2.),Vec2::new(40.,0.),Vec2::new(0.,55.),Vec2::new(-65.,45.)]{cases.push((a,a+off));}
        }}
        cases.extend([(Vec2::new(-20.,0.0001),Vec2::new(120.,0.0001)),
            (Vec2::new(-20.,10.),Vec2::new(120.,10.)),
            (Vec2::new(10.,10.),Vec2::new(25.,10.)),
            (Vec2::new(50.,50.),Vec2::new(50.,50.))]);
        for (a,b) in cases{
            let expected=super::super::clipped_length(a,b,Some(&boundary));
            let got=index.length(a,b);
            assert!((got-expected).abs()<1e-4,"indexed length {got} != exact {expected}, {a:?} {b:?}");
        }
    }
}
