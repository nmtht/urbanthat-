//! Shared planting silhouettes and street furniture in local metres.
use super::*;
type Part = (Handle<Mesh>, Handle<StandardMaterial>);
pub struct Kit {
    courts: Vec<Vec<Part>>,
    crowns: [Part; 4],
    trunk: Part,
    furniture: Vec<Part>,
    border: Option<Part>,
    planting: u8,
}

fn cluster(kind: usize, simple: bool) -> Mesh {
    let leaf = Sphere::new(1.)
        .mesh()
        .ico(if simple { 0 } else { 1 })
        .unwrap();
    let shape = |at: Vec3, size: Vec3| {
        leaf.clone()
            .transformed_by(Transform::from_translation(at).with_scale(size))
    };
    let proportion = [
        Vec3::new(0.94, 1., 0.94),
        Vec3::new(0.53, 1.37, 0.53),
        Vec3::new(0.78, 1.23, 0.78),
        Vec3::new(1.17, 0.78, 1.17),
    ][kind];
    if simple {
        return shape(Vec3::ZERO, proportion);
    }
    let mut mesh = shape(
        Vec3::Y * 0.12,
        proportion * if kind == 2 { 0.51 } else { 0.78 },
    );
    for j in 0..if kind == 2 { 16 } else { 10 } {
        let f = j as f32;
        let y = if kind == 2 {
            f / 10. - 0.68
        } else {
            f / 7. - 0.57
        };
        let angle = f * 2.39996;
        let r = if kind == 2 {
            0.52 - f * 0.031
        } else {
            0.54 - y * y * 0.51
        };
        let radius = if kind == 2 {
            0.53 - f * 0.02
        } else {
            0.48 + 0.07 * (f * 7.).sin()
        };
        mesh.merge(&shape(
            proportion * Vec3::new(angle.cos() * r, y, angle.sin() * r),
            proportion * Vec3::new(radius, radius * 0.86, radius),
        ));
    }
    // A continuous displacement field keeps neighbouring faces joined.
    if let Some(bevy::render::mesh::VertexAttributeValues::Float32x3(positions)) =
        mesh.attribute_mut(Mesh::ATTRIBUTE_POSITION)
    {
        for vertex in positions {
            let p = Vec3::from_array(*vertex);
            let wave = (p.x * 14. + p.y * 7.).sin() * (p.z * 11. - p.y * 5.).cos();
            *vertex = (p * (1. + wave * 0.095) + Vec3::Y * 0.1).to_array();
        }
    }
    mesh
}
fn slats(boxes: Vec<(Vec3, Vec3)>) -> Mesh {
    let mut pieces = boxes.into_iter().map(|(p, s)| {
        Mesh::from(Cuboid::from_size(s)).transformed_by(Transform::from_translation(p))
    });
    let mut model = pieces.next().unwrap();
    for piece in pieces {
        model.merge(&piece);
    }
    model
}
impl Kit {
    pub fn new(
        m: &mut Assets<Mesh>,
        a: &mut Assets<StandardMaterial>,
        v: &VisualSettings,
        quality: u8,
        season: u8,
    ) -> Self {
        let white = v.drawing() == Style::White;
        let simple = quality == 0 || v.drawing() == Style::Diagram;
        let mut paint =
            |rgb: [f32; 3]| material(a, if white { [0.91, 0.91, 0.88] } else { rgb }, 0.95);
        let crowns = std::array::from_fn(|i| {
            let rgb = match (season, i) {
                (_, 2) => [0.24, 0.45, 0.36],
                (1, 0) => [0.48, 0.66, 0.32],
                (1, 1) => [0.36, 0.56, 0.32],
                (1, 3) => [0.61, 0.73, 0.39],
                _ => foliage(season),
            };
            (m.add(cluster(i, simple)), paint(rgb))
        });
        let mut stem = Cylinder::new(0.115, 2.4).mesh().resolution(8).build();
        if !simple {
            for j in 0..4 {
                let angle = j as f32 * 2.4;
                let axis = Vec3::new(angle.cos() * 0.55, 0.88, angle.sin() * 0.55);
                let branch = Cylinder::new(0.061, axis.length())
                    .mesh()
                    .resolution(5)
                    .build()
                    .transformed_by(
                        Transform::from_translation(Vec3::Y * 0.42 + axis * 0.5)
                            .with_rotation(Quat::from_rotation_arc(Vec3::Y, axis.normalize())),
                    );
                stem.merge(&branch);
            }
        }
        let trunk = (m.add(stem), paint([0.38, 0.31, 0.24]));
        let mut furniture = Vec::new();
        if quality == 2 && v.furniture && v.drawing() != Style::Diagram {
            let mut wood = vec![];
            let mut steel = vec![];
            for j in 0..5 {
                wood.push((
                    Vec3::new(0., 0.45, j as f32 * 0.11 - 0.22),
                    Vec3::new(1.94, 0.055, 0.093),
                ));
            }
            for j in 0..3 {
                wood.push((
                    Vec3::new(0., 0.63 + j as f32 * 0.105, 0.27),
                    Vec3::new(1.94, 0.088, 0.052),
                ));
            }
            for x in [-0.74, 0.74] {
                for z in [-0.18, 0.22] {
                    steel.push((Vec3::new(x, 0.215, z), Vec3::new(0.065, 0.43, 0.065)));
                }
                steel.push((Vec3::new(x, 0.65, 0.22), Vec3::new(0.055, 0.47, 0.055)));
            }
            for x in [1.73, 2.37, 3.01] {
                for z in [-0.32, 0.32] {
                    steel.push((Vec3::new(x, 0.39, z), Vec3::new(0.048, 0.78, 0.048)));
                }
                steel.push((Vec3::new(x, 0.78, 0.), Vec3::new(0.048, 0.048, 0.69)));
            }
            let bed = vec![(Vec3::new(-1.97, 0.195, 0.), Vec3::new(1.58, 0.39, 0.84))];
            let mut shrubs = cluster(3, false).transformed_by(
                Transform::from_xyz(-1.97, 0.54, 0.).with_scale(Vec3::new(0.65, 0.41, 0.37)),
            );
            shrubs.merge(&cluster(0, false).transformed_by(
                Transform::from_xyz(-2.33, 0.68, 0.).with_scale(Vec3::splat(0.33)),
            ));
            for (mesh, color) in [
                (slats(wood), [0.69, 0.46, 0.28]),
                (slats(steel), [0.23, 0.26, 0.28]),
                (slats(bed), [0.75, 0.74, 0.68]),
                (shrubs, [0.37, 0.56, 0.26]),
            ] {
                furniture.push((m.add(mesh), paint(color)));
            }
        }
        let border = if furniture.is_empty() {
            None
        } else {
            let mut shrubs = (0..12).map(|i| {
                let j = i as f32;
                let size = 0.28 + 0.12 * (j * 1.72).sin();
                Sphere::new(1.).mesh().ico(1).unwrap().transformed_by(
                    Transform::from_xyz(j * 0.34 - 1.87, size * 0.63, (j * 2.6).cos() * 0.22)
                        .with_scale(Vec3::new(0.39, size, 0.31)),
                )
            });
            let mut bed = shrubs.next().unwrap();
            for plant in shrubs {
                bed.merge(&plant);
            }
            Some((
                m.add(bed),
                paint(if season == 3 {
                    [0.71, 0.73, 0.65]
                } else {
                    [0.49, 0.62, 0.26]
                }),
            ))
        };
        let mut courts = vec![];
        if !furniture.is_empty() {
            let timber = paint([0.72, 0.53, 0.34]);
            let frame = paint([0.28, 0.32, 0.30]);
            // A communal table, paired benches and a slatted shade canopy.
            let mut boards = vec![];
            let mut legs = vec![];
            for (z, y, n) in [(0., 0.76, 8), (-0.88, 0.44, 4), (0.88, 0.44, 4)] {
                for j in 0..n {
                    boards.push((
                        Vec3::new(0., y, z + (j as f32 - (n - 1) as f32 * 0.5) * 0.11),
                        Vec3::new(3.2, 0.06, 0.10),
                    ));
                }
                for x in [-1.25, 1.25] {
                    legs.push((Vec3::new(x, y / 2., z), Vec3::new(0.10, y, 0.34)));
                }
            }
            courts.push(vec![
                (m.add(slats(boards)), timber.clone()),
                (m.add(slats(legs)), frame.clone()),
            ]);
            let mut posts = vec![];
            for z in [-1.45, 1.45] {
                for x in [-2., 2.] {
                    posts.push((Vec3::new(x, 1.32, z), Vec3::new(0.10, 2.64, 0.10)));
                }
                posts.push((Vec3::new(0., 2.71, z), Vec3::new(4.6, 0.14, 0.10)));
            }
            let rafters = (0..23)
                .map(|i| {
                    (
                        Vec3::new(i as f32 * 0.2 - 2.2, 2.86, 0.),
                        Vec3::new(0.08, 0.16, 3.55),
                    )
                })
                .collect();
            let mut shade = courts[0].clone();
            shade.extend([
                (m.add(slats(posts)), frame),
                (m.add(slats(rafters)), timber),
            ]);
            courts.push(shade);
        }
        Self {
            courts,
            border,
            crowns,
            trunk,
            furniture,
            planting: v.planting,
        }
    }
    pub fn set_palette(&mut self, local: u8, global: u8) {
        self.planting = match local {
            1..=4 => local,
            5 => 0,
            _ => global,
        };
    }
    pub fn tree(
        &self,
        p: Vec3,
    ) -> (
        Handle<Mesh>,
        Handle<Mesh>,
        Handle<StandardMaterial>,
        Handle<StandardMaterial>,
    ) {
        let key = p.x.to_bits().wrapping_mul(2654435761) ^ p.z.to_bits().wrapping_mul(2246822519);
        let i = if self.planting == 0 {
            (key >> 30) as usize
        } else {
            (self.planting.min(4) - 1) as usize
        };
        let (crown, leaf) = &self.crowns[i];
        (
            self.trunk.0.clone(),
            crown.clone(),
            self.trunk.1.clone(),
            leaf.clone(),
        )
    }
    pub fn border(&self, c: &mut Commands, p: Vec2, dir: Vec2) {
        if let Some((mesh, mat)) = &self.border {
            let center = Vec3::new(p.x, 0.06, p.y);
            c.spawn((
                PlanMesh,
                DetailLod::near(center, 190.),
                Mesh3d(mesh.clone()),
                MeshMaterial3d(mat.clone()),
                Transform::from_translation(center)
                    .with_rotation(Quat::from_rotation_y(-dir.y.atan2(dir.x))),
            ));
        }
    }
    pub fn seat(&self, c: &mut Commands, p: Vec2, dir: Vec2, street: bool) {
        Self::place(c, p, dir, street, &self.furniture);
    }
    pub fn court(&self, c: &mut Commands, p: Vec2, dir: Vec2, program: u8) {
        if let Some(parts) = self.courts.get(program.wrapping_sub(1) as usize) {
            Self::place(c, p, dir, false, parts);
        }
    }
    fn place(c: &mut Commands, p: Vec2, dir: Vec2, street: bool, parts: &[Part]) {
        if parts.is_empty() {
            return;
        }
        let center = Vec3::new(p.x, if street { 0.16 } else { 0.076 }, p.y);
        let mut root = c.spawn((
            Transform::from_translation(center)
                .with_rotation(Quat::from_rotation_y(-dir.y.atan2(dir.x))),
            Visibility::Inherited,
            DetailLod::near(center, 190.),
        ));
        if street {
            root.insert(StreetMesh);
        } else {
            root.insert(PlanMesh);
        }
        root.with_children(|parent| {
            for (mesh, mat) in parts {
                parent.spawn((Mesh3d(mesh.clone()), MeshMaterial3d(mat.clone())));
            }
        });
    }
    pub fn verge(&self, c: &mut Commands, p: Vec2, dir: Vec2) {
        if let Some(part) = &self.border {
            Self::place(c, p, dir, true, std::slice::from_ref(part));
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn crowns_are_distinct_and_simplify() {
        let mut shapes = std::collections::HashSet::new();
        for kind in 0..4 {
            let mesh = cluster(kind, false);
            assert!(mesh.count_vertices() > cluster(kind, true).count_vertices());
            let Some(bevy::render::mesh::VertexAttributeValues::Float32x3(p)) =
                mesh.attribute(Mesh::ATTRIBUTE_POSITION)
            else {
                panic!()
            };
            assert!(p.iter().flatten().all(|v| v.is_finite()));
            let max = p.iter().map(|p| p[0]).fold(0., f32::max);
            shapes.insert((max * 100.) as i32);
        }
        assert_eq!(shapes.len(), 4);
    }
    #[test]
    fn assets_are_reused_and_furniture_respects_quality() {
        let mut meshes = Assets::default();
        let mut mats = Assets::default();
        let v = VisualSettings {
            planting: 2,
            ..default()
        };
        for q in 0..=2 {
            let kit = Kit::new(&mut meshes, &mut mats, &v, q, 1);
            let count = meshes.len();
            assert_eq!(kit.tree(Vec3::X).1, kit.tree(Vec3::Z).1);
            assert_eq!(meshes.len(), count);
            assert_eq!(kit.furniture.is_empty(), q != 2);
            assert_eq!(kit.courts.len(), if q == 2 { 2 } else { 0 });
        }
    }
}
