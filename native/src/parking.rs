use geo::{BoundingRect, Contains, Coord, MapCoords, Polygon, Rect};

const WIDTH: f64 = 2.7;
const DEPTH: f64 = 5.2;
const AISLE: f64 = 6.0;
const ACCESS_WIDTH: f64 = WIDTH * 2.0;
const ACCESS_BAY: f64 = 3.6;
const EDGE: f64 = 0.35;

#[derive(Clone, Copy)]
pub struct Stall {
    pub rect: Rect<f64>,
    pub accessible: bool,
}

#[derive(Default)]
pub struct Layout {
    origin: Coord<f64>,
    axis: Coord<f64>,
    pub stalls: Vec<Stall>,
    pub aisles: Vec<Rect<f64>>,
}

impl Layout {
    pub fn world(&self, x: f64, y: f64) -> Coord<f64> {
        Coord {
            x: self.origin.x + x * self.axis.x - y * self.axis.y,
            y: self.origin.y + x * self.axis.y + y * self.axis.x,
        }
    }

    pub fn access_width() -> f64 {
        ACCESS_WIDTH - ACCESS_BAY
    }
}

fn rect(x: f64, y: f64, w: f64, h: f64) -> Rect<f64> {
    Rect::new((x, y), (x + w, y + h))
}

fn pack(
    part: &Polygon<f64>,
    origin: Coord<f64>,
    axis: Coord<f64>,
    offset: f64,
    access: Option<Coord<f64>>,
) -> Layout {
    let local = |p: Coord<f64>| {
        let d = p - origin;
        Coord {
            x: d.x * axis.x + d.y * axis.y,
            y: d.y * axis.x - d.x * axis.y,
        }
    };
    let poly = part.map_coords(local);
    let mut result = Layout {
        origin,
        axis,
        ..Default::default()
    };
    let Some(bounds) = poly.bounding_rect() else {
        return result;
    };
    let x = bounds.min().x + EDGE;
    let base = bounds.min().y + EDGE + offset;
    let end = bounds.max().x - EDGE;
    let y_end = bounds.max().y - EDGE;
    let pitch = 2.0 * DEPTH + AISLE;
    let mut pairs = Vec::new();
    for row in 0..(((y_end - base) / pitch).ceil().clamp(0.0, 100.0) as usize) {
        let y = base + row as f64 * pitch;
        let spine = rect(x, base, AISLE, y + AISLE - base);
        if y + AISLE > y_end || !poly.contains(&spine.to_polygon()) {
            break;
        }
        let start = x + AISLE;
        let mut right = start;
        let mut sides = [Vec::new(), Vec::new()];
        for col in 0..(((end - start) / WIDTH).floor().clamp(0.0, 250.0) as usize) {
            let at = start + col as f64 * WIDTH;
            if !poly.contains(&rect(at, y, WIDTH, AISLE).to_polygon()) {
                break;
            }
            right = at + WIDTH;
            for (index, depth_start) in [y - DEPTH, y + AISLE].into_iter().enumerate() {
                let bay = rect(at, depth_start, WIDTH, DEPTH);
                if poly.contains(&bay.to_polygon()) {
                    sides[index].push((col, bay));
                }
            }
        }
        let mut used = false;
        for side in sides {
            let mut last: Option<(usize, usize)> = None;
            for (col, bay) in side {
                used = true;
                let index = result.stalls.len();
                result.stalls.push(Stall {
                    rect: bay,
                    accessible: false,
                });
                if let Some((previous, first)) = last.take() {
                    if previous + 1 == col {
                        pairs.push((first, index));
                        continue;
                    }
                }
                last = Some((col, index));
            }
        }
        if used {
            result.aisles.push(rect(x, y, right - x, AISLE));
        }
    }
    if let Some(last) = result.aisles.last() {
        result
            .aisles
            .push(rect(x, base, AISLE, last.max().y - base));
    }

    // Reserve widened bays in pairs nearest the access side while retaining their aisle frontage.
    let entry = access.map(local).unwrap_or(Coord { x, y: base });
    pairs.sort_by(|&(a, _), &(b, _)| {
        let distance = |i: usize| {
            let d = result.stalls[i].rect.center() - entry;
            d.x * d.x + d.y * d.y
        };
        distance(a).total_cmp(&distance(b))
    });
    let count = result.stalls.len();
    let target = count.div_ceil(11);
    let mut remove = vec![false; count];
    for (first, second) in pairs.into_iter().take(target) {
        let a = result.stalls[first].rect;
        result.stalls[first] = Stall {
            rect: rect(a.min().x, a.min().y, ACCESS_WIDTH, DEPTH),
            accessible: true,
        };
        remove[second] = true;
    }
    let mut index = 0;
    result.stalls.retain(|_| {
        let keep = !remove[index];
        index += 1;
        keep
    });
    result
}

pub fn generate(part: &Polygon<f64>, access: Option<Coord<f64>>) -> Layout {
    let Some(bounds) = part.bounding_rect() else {
        return Layout::default();
    };
    let origin = bounds.center();
    let mut edges = part
        .exterior()
        .lines()
        .map(|line| {
            let d = line.end - line.start;
            (
                d.x.hypot(d.y),
                d.y.atan2(d.x).rem_euclid(std::f64::consts::FRAC_PI_2),
            )
        })
        .collect::<Vec<_>>();
    edges.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut angles = vec![0.0];
    for (_, angle) in edges {
        if angles.len() >= 4 {
            break;
        }
        if angles.iter().all(|other| {
            let delta = (angle - other).abs();
            delta.min(std::f64::consts::FRAC_PI_2 - delta) > 0.05
        }) {
            angles.push(angle);
        }
    }
    let mut best = Layout::default();
    let score = |layout: &Layout| {
        let accessible = layout
            .stalls
            .iter()
            .filter(|stall| stall.accessible)
            .count();
        (accessible > 0, layout.stalls.len(), accessible)
    };
    let distance = |layout: &Layout| {
        let Some((access, spine)) = access.zip(layout.aisles.last()) else {
            return f64::INFINITY;
        };
        let start = layout.world(spine.center().x, spine.min().y);
        let end = layout.world(spine.center().x, spine.max().y);
        (start - access)
            .x
            .hypot((start - access).y)
            .min((end - access).x.hypot((end - access).y))
    };
    for angle in angles {
        for quarter in 0..4 {
            let (y, x) = (angle + quarter as f64 * std::f64::consts::FRAC_PI_2).sin_cos();
            for offset in [0.0, DEPTH, DEPTH * 0.5] {
                let candidate = pack(part, origin, Coord { x, y }, offset, access);
                if score(&candidate) > score(&best)
                    || (score(&candidate) == score(&best) && distance(&candidate) < distance(&best))
                {
                    best = candidate;
                }
            }
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;
    use geo::{Area, BooleanOps};

    #[test]
    fn rotated_lot_reserves_access_areas_and_keeps_stalls_clear_of_aisles() {
        let angle = 0.45_f64;
        let rotate = |p: Coord<f64>| Coord {
            x: p.x * angle.cos() - p.y * angle.sin(),
            y: p.x * angle.sin() + p.y * angle.cos(),
        };
        let lot = Polygon::new(
            rect(0., 0., 42., 32.).to_polygon().exterior().clone(),
            vec![rect(29., 20., 5., 4.).to_polygon().exterior().clone()],
        )
        .map_coords(rotate);
        let layout = generate(&lot, None);
        let world = |r: Rect<f64>| r.to_polygon().map_coords(|p| layout.world(p.x, p.y));
        assert!(layout.stalls.len() >= 18);
        assert!(layout.stalls.iter().filter(|s| s.accessible).count() >= 2);
        for (i, stall) in layout.stalls.iter().enumerate() {
            let bay = world(stall.rect);
            assert!(lot.contains(&bay));
            assert!(layout
                .aisles
                .iter()
                .all(|a| bay.intersection(&world(*a)).unsigned_area() < 1e-6));
            assert!(layout.stalls[..i]
                .iter()
                .all(|s| bay.intersection(&world(s.rect)).unsigned_area() < 1e-6));
        }
    }

    #[test]
    fn narrow_site_without_room_for_a_drive_aisle_has_no_stalls() {
        assert!(generate(&rect(0., 0., 40., 9.).to_polygon(), None)
            .stalls
            .is_empty());
    }
}
