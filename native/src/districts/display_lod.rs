//! Display-only overview geometry. Editing and analytical geometry never use this module.
use super::*;
use rstar::{RTree, RTreeObject, AABB};

pub(crate) const WIDE_MAX_PX: f32 = 0.15;
pub(crate) const MAX_ERROR_PX: f32 = 0.45;
pub(crate) fn bucket(px: f32) -> Option<i32> {
    (px.is_finite() && px > 0. && px <= WIDE_MAX_PX).then(|| px.log2().ceil() as i32)
}
pub(crate) fn epsilon(bucket: i32) -> f64 {
    MAX_ERROR_PX as f64 / 2f64.powi(bucket)
}
fn distance_sq(q: Vec2, a: Vec2, b: Vec2) -> f64 {
    let (ax, ay) = (a.x as f64, a.y as f64);
    let (dx, dy) = (b.x as f64 - ax, b.y as f64 - ay);
    let (qx, qy) = (q.x as f64 - ax, q.y as f64 - ay);
    let t = ((qx * dx + qy * dy) / (dx * dx + dy * dy).max(1e-30)).clamp(0., 1.);
    (qx - dx * t).powi(2) + (qy - dy * t).powi(2)
}
/// Douglas-Peucker, retaining native vertices and end points. Every omitted
/// vertex (and its adjacent segment by convexity) is within eps of its chord.
pub(crate) fn simplify_open(points: &[Vec2], eps: f64) -> Vec<Vec2> {
    if points.len() < 3 || eps <= 0. || !eps.is_finite() {
        return points.to_vec();
    }
    let mut keep = vec![false; points.len()];
    keep[0] = true;
    keep[points.len() - 1] = true;
    let mut stack = vec![(0, points.len() - 1)];
    while let Some((a, b)) = stack.pop() {
        if b <= a + 1 {
            continue;
        }
        let (mut best, mut at) = (eps * eps, a);
        for i in a + 1..b {
            let d = distance_sq(points[i], points[a], points[b]);
            if d > best {
                best = d;
                at = i;
            }
        }
        if at != a {
            keep[at] = true;
            stack.push((a, at));
            stack.push((at, b));
        }
    }
    points
        .iter()
        .zip(keep)
        .filter_map(|(&p, k)| k.then_some(p))
        .collect()
}
fn signed_area(points: &[Vec2]) -> f64 {
    let o = points[0];
    points
        .iter()
        .zip(points.iter().cycle().skip(1))
        .take(points.len())
        .map(|(a, b)| {
            let ax = a.x as f64 - o.x as f64;
            let ay = a.y as f64 - o.y as f64;
            let bx = b.x as f64 - o.x as f64;
            let by = b.y as f64 - o.y as f64;
            ax * by - ay * bx
        })
        .sum::<f64>()
        * 0.5
}
#[derive(Clone, Copy)]
struct Segment {
    index: usize,
    a: Vec2,
    b: Vec2,
}
impl RTreeObject for Segment {
    type Envelope = AABB<[f32; 2]>;
    fn envelope(&self) -> Self::Envelope {
        AABB::from_corners(self.a.min(self.b).to_array(), self.a.max(self.b).to_array())
    }
}
fn simple(points: &[Vec2]) -> bool {
    let n = points.len();
    if n < 3 {
        return false;
    }
    // Adjacent backtracking edges overlap even when no non-adjacent pair intersects.
    for i in 0..n {
        let a = points[(i + n - 1) % n];
        let b = points[i];
        let c = points[(i + 1) % n];
        let u = (a.x as f64 - b.x as f64, a.y as f64 - b.y as f64);
        let v = (c.x as f64 - b.x as f64, c.y as f64 - b.y as f64);
        if u.0 * v.1 - u.1 * v.0 == 0. && u.0 * v.0 + u.1 * v.1 > 0. {
            return false;
        }
    }
    let seg = (0..n)
        .map(|index| Segment {
            index,
            a: points[index],
            b: points[(index + 1) % n],
        })
        .collect::<Vec<_>>();
    if seg.iter().any(|s| s.a == s.b) {
        return false;
    }
    let tree = RTree::bulk_load(seg.clone());
    for s in seg {
        let a = geo::Line::new((s.a.x as f64, s.a.y as f64), (s.b.x as f64, s.b.y as f64));
        for t in tree.locate_in_envelope_intersecting(&s.envelope()) {
            if t.index <= s.index || t.index == s.index + 1 || (s.index == 0 && t.index + 1 == n) {
                continue;
            }
            let b = geo::Line::new((t.a.x as f64, t.a.y as f64), (t.b.x as f64, t.b.y as f64));
            if a.intersects(&b) {
                return false;
            }
        }
    }
    true
}
/// Only simple single rings may be simplified. Preserve orientation; reject
/// collapsed or intersecting output. Multi-ring/holed geometry stays exact.
pub(super) fn simplify_ring(points: &[Vec2], eps: f64) -> Vec<Vec2> {
    if points.len() < 4 {
        return points.to_vec();
    }
    let far = (1..points.len())
        .max_by(|&a, &b| {
            points[a]
                .distance_squared(points[0])
                .total_cmp(&points[b].distance_squared(points[0]))
        })
        .unwrap();
    let mut head = simplify_open(&points[..=far], eps);
    let mut tail = points[far..].to_vec();
    tail.push(points[0]);
    let tail = simplify_open(&tail, eps);
    if head.len() + tail.len() < 5 {
        return points.to_vec();
    }
    head.extend_from_slice(&tail[1..tail.len() - 1]);
    let old = signed_area(points);
    let new = signed_area(&head);
    if new == 0. || old.signum() != new.signum() || !simple(&head) {
        return points.to_vec();
    }
    head
}

/// Disconnected rings can be simplified independently only if their padded
/// envelopes are disjoint. Rings near one another or nested (holes) stay exact.
pub(super) fn simplify_group_rings(rings: &[Vec<Vec2>], eps: f64) -> Vec<Vec<Vec2>> {
    if rings.len() > 512 {
        return rings.to_vec();
    }
    let boxes = rings
        .iter()
        .map(|r| {
            r.iter().fold(
                (Vec2::splat(f32::INFINITY), Vec2::splat(f32::NEG_INFINITY)),
                |(a, b), &q| (a.min(q), b.max(q)),
            )
        })
        .collect::<Vec<_>>();
    let pad = Vec2::splat((2. * eps) as f32);
    rings
        .iter()
        .enumerate()
        .map(|(i, r)| {
            let (lo, hi) = boxes[i];
            let near = boxes.iter().enumerate().any(|(j, &(a, b))| {
                j != i && !(hi.cmplt(a - pad).any() || lo.cmpgt(b + pad).any())
            });
            if near {
                r.clone()
            } else {
                simplify_ring(r, eps)
            }
        })
        .collect()
}
/// Overview strokes use bounded egui path joins rather than one shape per edge.
/// A dash crossing a vertex remains one continuous dash, without filling gaps.
pub(super) fn paint_stroke(
    p: &egui::Painter,
    path: &[egui::Pos2],
    width: f32,
    color: Ink,
    dash: bool,
    unit: f32,
) {
    if path.len() < 2 {
        return;
    }
    let stroke = egui::Stroke::new(width, color);
    if !dash {
        p.add(egui::Shape::line(path.to_vec(), stroke));
        return;
    }
    let total = path.windows(2).map(|w| w[0].distance(w[1])).sum::<f32>();
    let period = (9. * unit).max(total / 1500.);
    let mut phase = 0.;
    let mut run: Vec<egui::Pos2> = vec![];
    let clip = p.clip_rect().expand(width + 2.);
    let flush = |r: &mut Vec<egui::Pos2>| {
        if r.len() > 1 {
            p.add(egui::Shape::line(std::mem::take(r), stroke));
        } else {
            r.clear();
        }
    };
    for w in path.windows(2) {
        let len = w[0].distance(w[1]);
        if len <= 0. {
            continue;
        }
        if clip.intersects(egui::Rect::from_two_pos(w[0], w[1])) {
            let mut v = -phase;
            while v < len {
                let z = (v + period * 0.49).min(len);
                let a = v.max(0.);
                if z > a + 1e-5 {
                    let q = w[0].lerp(w[1], a / len);
                    let r = w[0].lerp(w[1], z / len);
                    if run.last().is_none_or(|x| x.distance(q) > 0.0001) {
                        flush(&mut run);
                        run.push(q);
                    }
                    run.push(r);
                    if z < len - 0.0001 {
                        flush(&mut run);
                    }
                }
                v += period;
            }
        } else {
            flush(&mut run);
        }
        phase = (phase + len) % period;
    }
    flush(&mut run);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn open_display_bound_endpoints_and_native_source() {
        let p = (0..101)
            .map(|i| Vec2::new(i as f32, if i % 2 == 0 { 0. } else { 0.1 }))
            .collect::<Vec<_>>();
        let old = p.clone();
        let q = simplify_open(&p, 0.3);
        assert_eq!(p, old);
        assert!(q.len() < p.len());
        assert_eq!(q.first(), p.first());
        assert_eq!(q.last(), p.last());
        assert!(p.iter().all(|v| q
            .windows(2)
            .any(|w| distance_sq(*v, w[0], w[1]) <= 0.3f64.powi(2) + 1e-8)));
        for px in [0.003, 0.01, 0.02, 0.14] {
            assert!(epsilon(bucket(px).unwrap()) * px as f64 <= MAX_ERROR_PX as f64 + 1e-8)
        }
    }
    #[test]
    fn nested_and_touching_rings_stay_exact() {
        let outer = vec![
            Vec2::ZERO,
            Vec2::new(10., 0.),
            Vec2::new(20., 0.),
            Vec2::splat(20.),
            Vec2::new(0., 20.),
        ];
        let inner = vec![
            Vec2::splat(5.),
            Vec2::new(10., 5.),
            Vec2::new(15., 5.),
            Vec2::splat(15.),
            Vec2::new(5., 15.),
        ];
        let mut other = outer.clone();
        other.iter_mut().for_each(|v| *v += Vec2::splat(100.));
        let rings = vec![outer.clone(), inner.clone(), other];
        let q = simplify_group_rings(&rings, 0.2);
        assert_eq!(q[0], outer);
        assert_eq!(q[1], inner);
        assert_eq!(q[2].len(), 4);
    }
    #[test]
    fn ring_preserves_orientation_simple_shape_and_contract() {
        let p = vec![
            Vec2::ZERO,
            Vec2::new(5., 0.1),
            Vec2::new(10., 0.),
            Vec2::new(10., 10.),
            Vec2::new(5., 9.9),
            Vec2::new(0., 10.),
        ];
        let q = simplify_ring(&p, 0.3);
        assert_eq!(q.len(), 4);
        assert!(simple(&q));
        assert_eq!(signed_area(&p).signum(), signed_area(&q).signum());
        assert!(p.iter().all(|v| q
            .iter()
            .zip(q.iter().cycle().skip(1))
            .any(|(a, b)| distance_sq(*v, *a, *b) <= 0.3f64.powi(2) + 1e-8)));
        let tiny = vec![
            Vec2::ZERO,
            Vec2::new(1., 0.),
            Vec2::new(1., 1.),
            Vec2::new(0., 1.),
        ];
        assert_eq!(simplify_ring(&tiny, 100.), tiny);
    }
}
