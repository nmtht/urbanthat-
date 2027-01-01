//! Conservative road/junction bbox index. The original exact projection and priority order remain authoritative.
use super::*;
use rstar::{RTree, RTreeObject, AABB};
#[derive(Clone, Copy)]
struct Item {
    index: usize,
    env: AABB<[f32; 2]>,
}
impl RTreeObject for Item {
    type Envelope = AABB<[f32; 2]>;
    fn envelope(&self) -> Self::Envelope {
        self.env
    }
}
fn envelope(lo: Vec2, hi: Vec2) -> AABB<[f32; 2]> {
    AABB::from_corners(lo.to_array(), hi.to_array())
}
#[derive(Default)]
pub(crate) struct Index {
    revision: Option<u64>,
    count: usize,
    roads: RTree<Item>,
    junctions: RTree<Item>,
}
impl Index {
    pub(crate) fn rebuild(&mut self, streets: &[Street], junctions: &[Vec2], revision: u64) {
        self.revision = Some(revision);
        self.count = streets.len();
        self.roads = RTree::bulk_load(
            streets
                .iter()
                .enumerate()
                .filter_map(|(index, s)| {
                    let lo = s.points.iter().copied().reduce(Vec2::min)?;
                    let hi = s.points.iter().copied().reduce(Vec2::max)?;
                    let [a, b] = s.profile.bounds();
                    let pad = Vec2::splat(a.abs().max(b.abs()) + 2.1);
                    Some(Item {
                        index,
                        env: envelope(lo - pad, hi + pad),
                    })
                })
                .collect(),
        );
        self.junctions = RTree::bulk_load(
            junctions
                .iter()
                .enumerate()
                .map(|(index, &p)| Item {
                    index,
                    env: envelope(p, p),
                })
                .collect(),
        );
    }
    pub(crate) fn valid(&self, revision: u64, count: usize, dirty: bool) -> bool {
        !dirty && self.revision == Some(revision) && self.count == count
    }
    pub(crate) fn roads(&self, p: Vec2, r: f32) -> Vec<usize> {
        let d = Vec2::splat(r.max(0.));
        let mut v = self
            .roads
            .locate_in_envelope_intersecting(&envelope(p - d, p + d))
            .map(|x| x.index)
            .collect::<Vec<_>>();
        v.sort_unstable();
        v
    }
    pub(crate) fn junctions(&self, p: Vec2, r: f32) -> Vec<usize> {
        let d = Vec2::splat(r.max(0.));
        let mut v = self
            .junctions
            .locate_in_envelope_intersecting(&envelope(p - d, p + d))
            .map(|x| x.index)
            .collect::<Vec<_>>();
        v.sort_unstable();
        v
    }
}
