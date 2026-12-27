//! Architectural mesh detail. All dimensions in metres, before terrain projection.
use super::*;

impl FacadeBatch {
    fn panel(&mut self, points: [Vec3; 4], n: Vec3, uv: [f32; 4]) {
        let [l, b, r, t] = uv;
        let mut coords = [[l, b], [r, b], [r, t], [l, t]];
        if (points[1] - points[0]).cross(points[2] - points[0]).dot(n) < 0. {
            coords.swap(1, 3);
        }
        add_quad(&mut self.mesh, points, n);
        self.uv.extend(coords);
    }

    pub(super) fn recessed(
        &mut self,
        at: impl Fn(f32, f32, f32) -> Vec3,
        n: Vec3,
        axis: Vec3,
        len: f32,
        bottom: f32,
        top: f32,
        count: usize,
        id: u8,
        glazing: u8,
        depth: f32,
        anchor: Vec2,
    ) {
        let start = self.mesh.positions.len();
        let (head, sill, half) = crate::facade::opening(id, glazing);
        let l = (33 - half) as f32 / 64.;
        let r = (32 + half) as f32 / 64.;
        let t = head as f32 / 64.;
        let b = sill as f32 / 64.;
        let width = len / count as f32;
        let low = top - (top - bottom) * b;
        let high = top - (top - bottom) * t;
        let repeat = count as f32;
        // The unbroken horizontal bands share one quad across the entire storey.
        self.panel(
            [
                at(0., bottom, 0.),
                at(len, bottom, 0.),
                at(len, low, 0.),
                at(0., low, 0.),
            ],
            n,
            [0., 1., repeat, b],
        );
        self.panel(
            [
                at(0., high, 0.),
                at(len, high, 0.),
                at(len, top, 0.),
                at(0., top, 0.),
            ],
            n,
            [0., t, repeat, 0.],
        );
        let mut previous = 0.;
        let mut u = 0.;
        for i in 0..count {
            let x = (i as f32 + l) * width;
            let y = (i as f32 + r) * width;
            let z = -depth.min((y - x) * 0.45);
            self.panel(
                [
                    at(previous, low, 0.),
                    at(x, low, 0.),
                    at(x, high, 0.),
                    at(previous, high, 0.),
                ],
                n,
                [u, b, i as f32 + l, t],
            );
            previous = y;
            u = i as f32 + r;
            self.panel(
                [at(x, low, z), at(y, low, z), at(y, high, z), at(x, high, z)],
                n,
                [l, b, r, t],
            );
            // Sample the opaque margin for jambs, lintel and sill.
            let trim = [0.01, 0.7, 0.06, 0.25];
            for (p, dir) in [(x, axis), (y, -axis)] {
                self.panel(
                    [
                        at(p, low, 0.),
                        at(p, low, z),
                        at(p, high, z),
                        at(p, high, 0.),
                    ],
                    dir,
                    trim,
                );
            }
            for (h, dir) in [(low, Vec3::Y), (high, -Vec3::Y)] {
                self.panel(
                    [at(x, h, 0.), at(y, h, 0.), at(y, h, z), at(x, h, z)],
                    dir,
                    trim,
                );
            }
        }
        self.panel(
            [
                at(previous, low, 0.),
                at(len, low, 0.),
                at(len, high, 0.),
                at(previous, high, 0.),
            ],
            n,
            [u, b, repeat, t],
        );
        self.mesh
            .anchors
            .0
            .push((self.mesh.positions.len() - start, anchor));
    }
}

// Continuous mitred rim on exterior and courtyard edges. Limit spikes at acute corners.
fn rim(p: &Polygon<f64>, base: f32, height: f32, out: &mut BoxBatch) {
    for (index, ring) in std::iter::once(p.exterior())
        .chain(p.interiors())
        .enumerate()
    {
        let v = ring_points(ring);
        let count = v.len();
        if count < 3 {
            continue;
        }
        let area: f32 = (0..count).map(|i| v[i].perp_dot(v[(i + 1) % count])).sum();
        let sign = if (area > 0.) == (index == 0) { 1. } else { -1. };
        let normals: Vec<_> = (0..count)
            .map(|i| -(v[(i + 1) % count] - v[i]).normalize_or_zero().perp() * sign)
            .collect();
        let at = |i: usize, d: f32, h: f32| {
            let a = normals[(i + count - 1) % count];
            let b = normals[i];
            let m = ((a + b) / (1. + a.dot(b)).max(0.001)).clamp_length_max(2.);
            let q = v[i] + m * d;
            Vec3::new(q.x, base + h, q.y)
        };
        for i in 0..count {
            let j = (i + 1) % count;
            let n = Vec3::new(normals[i].x, 0., normals[i].y);
            if n.length_squared() < 0.5 {
                continue;
            }
            for (outer, inner, low, high) in [
                (0., -0.18, 0., height * 0.9),
                (0.035, -0.215, height * 0.9, height),
            ] {
                for (d, dir) in [(outer, n), (inner, -n)] {
                    add_quad(
                        out,
                        [at(i, d, low), at(j, d, low), at(j, d, high), at(i, d, high)],
                        dir,
                    );
                }
            }
            add_quad(
                out,
                [
                    at(i, 0.035, height),
                    at(j, 0.035, height),
                    at(j, -0.215, height),
                    at(i, -0.215, height),
                ],
                Vec3::Y,
            );
        }
    }
}

// Fit the full maintenance clearance, including holes, before placing any equipment.
fn plant_site(p: &Polygon<f64>, variant: usize) -> Option<Vec2> {
    let (a, b) = bounds(p)?;
    if (b - a).x < 7. || (b - a).y < 5. {
        return None;
    }
    let margin = Vec2::new(3.5, 2.5);
    let mut stations = [0.5, 0.22, 0.78, 0., 1.];
    stations[..3].rotate_left(variant % 3);
    for x in stations {
        for y in [0.5, 0.25, 0.75, 0., 1.] {
            let q = a + margin + (b - a - 2. * margin) * Vec2::new(x, y);
            if p.contains(&rect(q - margin, q + margin)) {
                return Some(q);
            }
        }
    }
    None
}

pub(super) fn roof_details(
    b: &BuildingRecord,
    spec: &BuildingSpec,
    center: Vec3,
    cache: &mut BuildingRenderCache,
    c: &mut Commands,
    m: &mut Assets<Mesh>,
    a: &mut Assets<StandardMaterial>,
) {
    let mut stone = BoxBatch::default();
    let mut metal = BoxBatch::default();
    if spec.parapet > 0.01 {
        rim(&b.footprint, b.height, spec.parapet.min(1.5), &mut stone);
    }
    if spec.rooftop_plant || spec.architecture.technical {
        let axis = b
            .footprint
            .exterior()
            .0
            .windows(2)
            .map(|w| Vec2::new((w[1].x - w[0].x) as f32, (w[1].y - w[0].y) as f32))
            .max_by(|a, b| a.length_squared().total_cmp(&b.length_squared()))
            .and_then(Vec2::try_normalize)
            .unwrap_or(Vec2::X);
        let frame = Mat2::from_cols(axis, axis.perp());
        let local = map_poly(&b.footprint, |p| frame.transpose() * (p - center.xz()));
        if let Some(q) = plant_site(&local, b.count) {
            let start = stone.positions.len();
            let root = Vec3::new(q.x, b.height, q.y);
            if spec.architecture.technical {
                // Screened mechanical level within the tested 7 x 5 m clearance.
                stone.add(root + Vec3::Y*1.35, Vec3::new(6.,2.7,4.));
                metal.add(root + Vec3::Y*2.78, Vec3::new(6.3,0.16,4.3));
                for side in [-2.04,2.04] {
                    for i in 0..8 {
                        metal.add(root + Vec3::new(0.,0.6+i as f32*0.23,side),Vec3::new(5.4,0.12,0.14));
                    }
                }
            } else {
            // Access core, folded cap, door, twin ventilation cabinets and grilles.
            stone.add(root + Vec3::new(-1., 1.15, 0.), Vec3::new(2.8, 2.3, 3.));
            metal.add(root + Vec3::new(-1., 2.36, 0.), Vec3::new(3., 0.12, 3.2));
            metal.add(root + Vec3::new(-1., 1., 1.53), Vec3::new(1., 2., 0.06));
            for z in [-0.8, 0.8] {
                metal.add(root + Vec3::new(1.65, 0.47, z), Vec3::new(1.55, 0.94, 1.3));
                for k in -3..=3 {
                    stone.add(
                        root + Vec3::new(1.65 + k as f32 * 0.2, 0.97, z),
                        Vec3::new(0.075, 0.06, 1.14),
                    );
                }
            }
            }
            for (batch, offset) in [(&mut stone, start), (&mut metal, 0)] {
                for point in &mut batch.positions[offset..] {
                    let world = frame * Vec2::new(point[0], point[2]) + center.xz();
                    *point = [world.x, point[1], world.y];
                }
                for n in &mut batch.normals[offset..] {
                    let dir = frame * Vec2::new(n[0], n[2]);
                    *n = [dir.x, n[1], dir.y];
                }
            }
        }
    }
    for (batch, rgb, range) in [
        (stone, [0.78, 0.77, 0.73], 420.),
        (metal, [0.32, 0.38, 0.42], 420.),
    ] {
        let mat = cache.mat(a, rgb, 0.76);
        spawn_detail(batch, c, m, mat, center, range, true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn opening_depth_and_winding_match_each_elevation() {
        for id in 0..15 {
            for sign in [-1., 1.] {
                let mut batch = FacadeBatch::default();
                batch.recessed(
                    |x, y, z| Vec3::new(x, y, z * sign),
                    Vec3::Z * sign,
                    Vec3::X,
                    10.,
                    3.,
                    6.,
                    4,
                    id,
                    7,
                    0.25,
                    Vec2::ZERO,
                );
                let mesh = batch.mesh;
                assert_eq!(mesh.positions.len(), batch.uv.len());
                assert_eq!(mesh.anchors.0, vec![(mesh.positions.len(), Vec2::ZERO)]);
                assert_eq!(
                    mesh.positions
                        .iter()
                        .filter(|v| v[2] * sign == -0.25)
                        .count(),
                    4 * 12
                );
                for tri in mesh.indices.chunks_exact(3) {
                    let pos = |i: usize| Vec3::from_array(mesh.positions[tri[i] as usize]);
                    let normal = Vec3::from_array(mesh.normals[tri[0] as usize]);
                    assert!((pos(1) - pos(0)).cross(pos(2) - pos(0)).dot(normal) > 0.);
                }
            }
        }
    }

    #[test]
    fn plant_clearance_excludes_voids_and_narrow_roofs() {
        let outer = rect(Vec2::ZERO, Vec2::splat(30.));
        let hole = rect(Vec2::splat(10.), Vec2::splat(20.));
        let roof = Polygon::new(outer.exterior().clone(), vec![hole.exterior().clone()]);
        let q = plant_site(&roof, 0).unwrap();
        let size = Vec2::new(3.5, 2.5);
        assert!(roof.contains(&rect(q - size, q + size)));
        assert!(plant_site(&rect(Vec2::ZERO, Vec2::new(6., 20.)), 0).is_none());
        let mut batch = BoxBatch::default();
        rim(&roof, 12., 0.6, &mut batch);
        assert_eq!(batch.positions.len(), 8 * 5 * 4);
        assert!(batch.positions.iter().all(|v| v[1] >= 12. && v[1] <= 12.6));
    }

    #[test]
    fn existing_building_settings_upgrade() {
        let mut data = serde_json::to_value(BuildingSpec::new(3, 0)).unwrap();
        for key in ["parapet", "recess", "rooftop_plant"] {
            data.as_object_mut().unwrap().remove(key);
        }
        let loaded: BuildingSpec = serde_json::from_value(data).unwrap();
        assert_eq!(loaded.recess, 0.24);
        assert_eq!(loaded.parapet, 0.55);
        assert!(loaded.rooftop_plant);
    }
}
