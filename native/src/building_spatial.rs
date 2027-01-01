//! Broad-phase spatial candidate selection. Full original roof/wall ray tests and polygon containment are unchanged.
use super::*;
use rstar::{RTree, RTreeObject, AABB};
#[derive(Clone, Copy)]
struct Item {
    index: usize,
    lo: Vec2,
    hi: Vec2,
}
impl RTreeObject for Item {
    type Envelope = AABB<[f32; 2]>;
    fn envelope(&self) -> Self::Envelope {
        AABB::from_corners(self.lo.to_array(), self.hi.to_array())
    }
}
fn slab(o: Vec2, d: Vec2, lo: Vec2, hi: Vec2) -> Option<(f32, f32)> {
    let mut ta = 0f32;
    let mut tb = f32::INFINITY;
    for (o, d, lo, hi) in [(o.x, d.x, lo.x, hi.x), (o.y, d.y, lo.y, hi.y)] {
        if d == 0.0 {
            if o < lo || o > hi {
                return None;
            }
        } else {
            let a = (lo - o) / d;
            let b = (hi - o) / d;
            ta = ta.max(a.min(b));
            tb = tb.min(a.max(b));
            if tb < ta {
                return None;
            }
        }
    }
    Some((ta, tb))
}
#[derive(Default)]
pub(super) struct BuildingIndex {
    tree: RTree<Item>,
    bounds: Option<(Vec2, Vec2)>,
    count: usize,
}
impl BuildingIndex {
    pub(super) fn rebuild(&mut self, buildings: &[BuildingRecord]) {
        self.count = buildings.len();
        let entries = buildings
            .iter()
            .enumerate()
            .filter_map(|(index, b)| {
                let (lo, hi) = bounds(&b.footprint)?;
                let pad =
                    Vec2::splat(0.05 + lo.abs().max(hi.abs()).max_element() * f32::EPSILON * 8.);
                Some(Item {
                    index,
                    lo: lo - pad,
                    hi: hi + pad,
                })
            })
            .collect::<Vec<_>>();
        self.bounds = entries
            .iter()
            .map(|v| (v.lo, v.hi))
            .reduce(|(a, b), (c, d)| (a.min(c), b.max(d)));
        self.tree = RTree::bulk_load(entries);
    }
    pub(super) fn pick_point(&self, p: Vec2, count: usize) -> Vec<usize> {
        if self.count != count {
            return (0..count).collect();
        }
        let e = AABB::from_point(p.to_array());
        let mut v = self
            .tree
            .locate_in_envelope_intersecting(&e)
            .map(|x| x.index)
            .collect::<Vec<_>>();
        v.sort_unstable();
        v
    }
    pub(super) fn pick_ray(&self, o: Vec2, d: Vec2, count: usize) -> Vec<usize> {
        if self.count != count {
            return (0..count).collect();
        }
        let Some((lo, hi)) = self.bounds else {
            return vec![];
        };
        if d == Vec2::ZERO {
            return self.pick_point(o, count);
        }
        let Some((a, b)) = slab(o, d, lo, hi) else {
            return vec![];
        };
        if !b.is_finite() {
            return (0..count).collect();
        }
        let a = o + d * a;
        let b = o + d * b;
        let pad = Vec2::splat(0.10 + a.abs().max(b.abs()).max_element() * f32::EPSILON * 16.);
        let envelope = AABB::from_corners((a.min(b) - pad).to_array(), (a.max(b) + pad).to_array());
        let mut v = self
            .tree
            .locate_in_envelope_intersecting(&envelope)
            .filter(|x| slab(o, d, x.lo, x.hi).is_some())
            .map(|x| x.index)
            .collect::<Vec<_>>();
        v.sort_unstable();
        v
    }
}
#[test]
fn ray_box_tests_diagonal_and_vertical() {
    assert!(slab(Vec2::splat(-10.), Vec2::ONE, Vec2::ZERO, Vec2::splat(2.)).is_some());
    assert!(slab(Vec2::splat(-10.), -Vec2::ONE, Vec2::ZERO, Vec2::splat(2.)).is_none());
    assert!(slab(Vec2::ONE, Vec2::ZERO, Vec2::ZERO, Vec2::splat(2.)).is_some());
    assert!(slab(Vec2::splat(10.), Vec2::ZERO, Vec2::ZERO, Vec2::splat(2.)).is_none());
}
