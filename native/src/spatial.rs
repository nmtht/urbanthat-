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
