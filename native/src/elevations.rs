//! Local elevation coordinates: horizontal station, height and outward projection.
use super::*;

struct Elevation<'a> {
    cache: &'a mut BuildingRenderCache,
    tile: (i32, i32),
    anchor: Vec2,
    origin: Vec3,
    x: Vec3,
    n: Vec3,
}
type Finish = (u8, [u8; 3]);
impl Elevation<'_> {
    fn face(&mut self, mat: Finish, pts: [[f32; 3]; 4], normal: Vec3) {
        let points = pts.map(|[x, y, z]| self.origin + self.x * x + Vec3::Y * y + self.n * z);
        self.cache
            .facades
            .entry((self.tile.0, self.tile.1, mat.0, 0, mat.1))
            .or_default()
            .add(points, normal, 1., 1., self.anchor);
    }
    fn flat(&mut self, m: Finish, l: f32, r: f32, b: f32, t: f32, d: f32) {
        self.face(m, [[l, b, d], [r, b, d], [r, t, d], [l, t, d]], self.n);
    }
    fn block(&mut self, m: Finish, l: f32, r: f32, b: f32, t: f32, z: f32, d: f32) {
        self.flat(m, l, r, b, t, d);
        for (x, n) in [(l, -self.x), (r, self.x)] {
            self.face(m, [[x, b, z], [x, b, d], [x, t, d], [x, t, z]], n);
        }
        for (y, n) in [(b, -Vec3::Y), (t, Vec3::Y)] {
            self.face(m, [[l, y, z], [r, y, z], [r, y, d], [l, y, d]], n);
        }
    }
    // Elliptical intrados, solid spandrel and projecting archivolt.
    fn arch(&mut self, m: Finish, trim: Finish, l: f32, r: f32, h: f32, rise: f32, z: f32) {
        let point = |i: usize| {
            let a = std::f32::consts::PI * i as f32 / 12.;
            (
                (l + r) * 0.5 - (r - l) * 0.5 * a.cos(),
                h - rise - 0.18 + rise * a.sin(),
            )
        };
        for i in 0..12 {
            let (x, y) = point(i);
            let (u, v) = point(i + 1);
            let dir = (self.x * (v - y) - Vec3::Y * (u - x)).normalize();
            self.face(m, [[x, y, 0.], [u, v, 0.], [u, h, 0.], [x, h, 0.]], self.n);
            self.face(
                trim,
                [[x, y, z], [u, v, z], [u, v, 0.055], [x, y, 0.055]],
                dir,
            );
            self.face(
                trim,
                [
                    [x, y, 0.055],
                    [u, v, 0.055],
                    [u, v + 0.125, 0.055],
                    [x, y + 0.125, 0.055],
                ],
                self.n,
            );
            self.face(
                trim,
                [
                    [x, y + 0.125, 0.],
                    [u, v + 0.125, 0.],
                    [u, v + 0.125, 0.055],
                    [x, y + 0.125, 0.055],
                ],
                -dir,
            );
        }
    }
}

pub(super) fn draw(
    cache: &mut BuildingRenderCache,
    tile: (i32, i32),
    anchor: Vec2,
    id: u8,
    rgb: [u8; 3],
    start: Vec2,
    x: Vec3,
    n: Vec3,
    len: f32,
    b: f32,
    t: f32,
    k: usize,
    floors: usize,
    spec: &BuildingSpec,
) {
    let h = t - b;
    let count = (len / crate::facade::SYSTEMS[id as usize - 15].2)
        .round()
        .max(1.) as usize;
    let w = len / count as f32;
    let wall = (17, rgb);
    let trim = (17, rgb.map(|v| v.saturating_add(26)));
    let metal = (18, [55, 62, 68]);
    let glass = (15, if id == 15 { rgb } else { [91, 119, 135] });
    let detailed = cache.profiles + count <= 9000 && count <= 180 && w >= 0.9 && h >= 1.6;
    if detailed {
        cache.profiles += count;
    }
    let mut e = Elevation {
        cache,
        tile,
        anchor,
        origin: Vec3::new(start.x, 0., start.y),
        x,
        n,
    };
    if !detailed {
        let mat = match id {
            15 => glass,
            16 => (16, rgb),
            _ => wall,
        };
        e.flat(mat, 0., len, b, t, 0.);
        if id > 16 && h > 1. {
            e.flat(glass, 0., len, b + h * 0.25, t - h * 0.2, 0.01);
        }
        return;
    }
    let z = -spec.recess.clamp(0.02, 0.6).min(w * 0.23);
    let arcade =
        id == 21 || id == 22 && k == 0 || id == 23 && k + 1 == floors || id == 20 && k == 0;
    let pier = w * match id {
        17 => 0.19,
        18 => 0.21,
        19 => 0.13,
        20 => 0.055,
        21 => 0.18,
        22 => 0.22,
        23 => 0.12,
        _ => 0.17,
    };
    let sill = if k == 0 {
        0.06
    } else {
        h * match id {
            20 | 22 => 0.09,
            21 | 23 => 0.21,
            _ => 0.16,
        }
    };
    for i in 0..count {
        let a = i as f32 * w;
        let end = (i + 1) as f32 * w;
        let mid = a + w * 0.5;
        if id == 15 || id == 16 {
            e.flat(if id == 15 { glass } else { (16, rgb) }, a, end, b, t, 0.);
            let frame = if id == 15 { metal } else { trim };
            e.block(frame, a, a + 0.045, b, t, 0., 0.055);
            if id == 15 {
                e.flat(metal, a + 0.045, end, t - 0.065, t, 0.015);
            }
            continue;
        }
        let l = a + pier;
        let r = end - pier;
        let head = t - h * 0.155;
        e.flat(glass, l, r, b + sill, t, z);
        for (left, right) in [(a, l), (r, end)] {
            e.block(wall, left, right, b, t, z, 0.);
        }
        e.block(wall, l, r, b, b + sill, z, 0.);
        if arcade {
            e.arch(
                wall,
                trim,
                l,
                r,
                t,
                ((r - l) * if id == 23 { 0.19 } else { 0.5 }).min(h * 0.4),
                z,
            );
        } else {
            e.block(wall, l, r, head, t, z, 0.);
        }
        let bar = if id == 23 { metal } else { trim };
        e.flat(bar, l, r, b + h * 0.65, b + h * 0.65 + 0.05, z + 0.008);
        e.flat(bar, mid - 0.024, mid + 0.024, b + sill, t - 0.19, z + 0.012);
        match id {
            17 => {
                for j in 0..5 {
                    let p = a + (j as f32 + 0.5) * pier / 5.;
                    for x in [p, end - (p - a)] {
                        e.block(trim, x - 0.018, x + 0.018, b, t, 0., 0.045);
                    }
                }
                e.block(wall, a, a + 0.055, b, t, 0., 0.13);
            }
            18 => {
                for (u, v, sign) in [(a, l, -1.), (end, r, 1.)] {
                    let d = pier * 0.46;
                    e.face(
                        wall,
                        [[u, b, 0.], [v, b, d], [v, t, d], [u, t, 0.]],
                        (n + x * sign * 0.46).normalize(),
                    );
                    e.face(
                        trim,
                        [[v, b, 0.], [v, b, d], [v, t, d], [v, t, 0.]],
                        -sign * x,
                    );
                    for (y, dir) in [(b, -Vec3::Y), (t, Vec3::Y)] {
                        e.face(wall, [[u, y, 0.], [v, y, d], [v, y, 0.], [u, y, 0.]], dir);
                    }
                }
            }
            19 => {
                e.block(wall, a, a + 0.07, b, t, 0., 0.34);
                e.block(metal, r, r + 0.045, b, t, 0., 0.17);
            }
            20 if k > 0 && spec.balconies => {
                e.block(wall, a, end, b, b + 0.22, 0., 0.97);
                e.block(metal, a, end, b + 1.12, b + 1.16, 0.87, 0.93);
                for j in 0..18 {
                    let p = a + w * j as f32 / 18.;
                    e.flat(metal, p, p + 0.027, b + 0.22, b + 1.12, 0.9);
                }
            }
            21 => {
                e.block(trim, mid - 0.105, mid + 0.105, t - 0.17, t, 0., 0.12);
                for (u, v) in [(a, l), (r, end)] {
                    for j in 0..6 {
                        let y = b + h * j as f32 / 6.;
                        e.block(wall, u, v, y, y + h / 6. - 0.03, 0., 0.06);
                    }
                }
            }
            22 if k > 0 => {
                for p in [l, r] {
                    e.block(trim, p - 0.055, p + 0.055, b + sill, head, 0., 0.075);
                }
                e.block(trim, l - 0.1, r + 0.1, head, head + 0.12, 0., 0.18);
                e.block(trim, l - 0.1, r + 0.1, b + sill - 0.09, b + sill, 0., 0.29);
                e.block(metal, l, r, b + 1.03, b + 1.08, 0.2, 0.26);
                for j in 0..9 {
                    let p = l + (r - l) * j as f32 / 9.;
                    e.flat(metal, p, p + 0.028, b + sill, b + 1.03, 0.23);
                }
            }
            23 => {
                e.block(wall, a, a + pier * 0.72, b, t, 0., 0.18);
                for f in [0.25, 0.75] {
                    let p = l + (r - l) * f;
                    e.flat(metal, p, p + 0.04, b + sill, head, z + 0.014);
                }
                e.flat(metal, l, r, b + h * 0.43, b + h * 0.43 + 0.045, z + 0.01);
                e.block(trim, l, r, b + sill - 0.06, b + sill, 0., 0.115);
            }
            24 => {
                for j in 0..3 {
                    let p = a + pier * j as f32 / 3.;
                    e.block(trim, p, p + pier * 0.24, b, t, 0., 0.12 + j as f32 * 0.07);
                    let inset = (j + 1) as f32 * (r - l) * 0.09;
                    e.block(
                        wall,
                        l + inset,
                        r - inset,
                        head,
                        head + h * (0.04 + j as f32 * 0.033),
                        0.,
                        0.035 + j as f32 * 0.04,
                    );
                }
            }
            _ => {}
        }
    }
    if (21..=23).contains(&id) {
        e.block(
            trim,
            0.,
            len,
            t - 0.105,
            t,
            0.,
            if k + 1 == floors { 0.37 } else { 0.16 },
        );
        if k + 1 == floors {
            e.block(wall, 0., len, t - 0.17, t - 0.105, 0., 0.24);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn systems_have_finite_anchored_geometry_in_both_windings() {
        let mut signatures = std::collections::BTreeSet::new();
        for id in 15..crate::facade::COUNT as u8 {
            let mut cache = BuildingRenderCache::default();
            for sign in [1., -1.] {
                for k in 0..3 {
                    draw(
                        &mut cache,
                        (0, 0),
                        Vec2::ZERO,
                        id,
                        crate::facade::swatch(id),
                        Vec2::ZERO,
                        Vec3::X,
                        sign * Vec3::Z,
                        17.,
                        k as f32 * 3.,
                        (k + 1) as f32 * 3.,
                        k,
                        3,
                        &BuildingSpec::new(3, 0),
                    );
                }
            }
            let mut size = 0;
            for batch in cache.facades.values() {
                let mesh = &batch.mesh;
                size += mesh.positions.len();
                assert_eq!(mesh.positions.len(), batch.uv.len());
                assert_eq!(
                    mesh.positions.len(),
                    mesh.anchors.0.iter().map(|a| a.0).sum::<usize>()
                );
                assert!(mesh.positions.iter().flatten().all(|v| v.is_finite()));
                assert!(mesh
                    .normals
                    .iter()
                    .all(|v| Vec3::from_array(*v).is_normalized()));
            }
            assert!(size > 0);
            signatures.insert(size);
        }
        assert_eq!(signatures.len(), 10);
    }
}
