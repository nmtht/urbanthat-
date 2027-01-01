use super::*;
use bevy::render::mesh::VertexAttributeValues;
use std::collections::HashMap;

impl ImportState {
    pub fn elevation(&self, p: Vec2) -> f32 {
        self.terrain.height(p, self.origin).unwrap_or_default()
    }
}

// Store unmodified geometry so undo, changing the map origin and switching back
// to flat ground are lossless. Shared prop meshes must never be edited in place.
#[derive(Component)]
pub struct Source {
    transform: Transform,
    mesh: Option<Handle<Mesh>>,
}

// Number of consecutive vertices and footprint centre for each batched solid.
#[derive(Component, Default)]
pub struct BuildingAnchors(pub Vec<(usize, Vec2)>);

#[derive(Component)]
pub struct Plinth;

#[derive(Component)]
pub struct PortalAxis(pub Vec2,pub Vec2);

pub fn project_city(
    mut commands: Commands,
    import: Res<ImportState>,
    mut assets: ResMut<Assets<Mesh>>,
    mut rows: Local<crate::terrain::SurfaceRows>,
    mut last: Local<Option<(u64, Option<[f64; 2]>)>>,
    mut objects: Query<
        (
            Entity,
            &mut Transform,
            Option<&mut Mesh3d>,
            Option<&TreeSite>,
            Option<&Source>,
            Option<&BuildingAnchors>,
            Has<Plinth>,
            Option<&PortalAxis>,
        ),
        Or<(With<StreetMesh>, With<PlanMesh>, With<CityGeometry>)>,
    >,
) {
    let _timer=crate::performance::projection_timer();
    let key = (import.terrain_revision, import.origin);
    let changed = *last != Some(key);
    *last = Some(key);
    if changed {
        rows.prepare(&import.terrain, import.origin);
    }
    let height = |p| rows.height(&import.terrain, p);
    let active = import.terrain.has_grid();
    if !active && !changed {
        return;
    }
    for (entity, mut transform, mesh, tree, source, anchors, plinth, portal) in &mut objects {
        if source.is_some() && !changed {
            continue;
        }
        let base = source.map_or(*transform, |s| s.transform);
        let original = match source {
            Some(s) => s.mesh.clone(),
            None => mesh.as_ref().map(|m| m.0.clone()),
        };
        if !active {
            if source.is_some() {
                *transform = base;
                if let (Some(mut handle), Some(id)) = (mesh, original) {
                    handle.0 = id;
                    commands
                        .entity(entity)
                        .remove::<bevy::render::primitives::Aabb>();
                }
                commands.entity(entity).remove::<Source>();
            }
            continue;
        }
        if let (Some(mut handle), Some(id), true) =
            (mesh, original.as_ref(), base == Transform::IDENTITY)
        {
            let Some(flat) = assets.get(id) else { continue };
            let mut projected = flat.clone();
            if let Some(spans) = anchors {
                if let Some(VertexAttributeValues::Float32x3(vertices)) =
                    projected.attribute_mut(Mesh::ATTRIBUTE_POSITION)
                {
                    let mut start = 0;
                    for &(count, center) in &spans.0 {
                        let offset = height(center);
                        for vertex in &mut vertices[start..start + count] {
                            let level = if plinth && vertex[1] < 0. {
                                offset.min(height(Vec2::new(vertex[0], vertex[2])))
                            } else {
                                offset
                            };
                            vertex[1] += level;
                        }
                        start += count;
                    }
                    debug_assert_eq!(start, vertices.len());
                }
            } else {
                drape(&mut projected, rows.edge, height);
            }
            handle.0 = assets.add(projected);
            commands
                .entity(entity)
                .remove::<bevy::render::primitives::Aabb>();
        } else {
            let anchor = tree.map_or(base.translation.xz(), |s| s.0);
            transform.translation.y = base.translation.y + height(anchor);
        }
        if source.is_none() {
            commands.entity(entity).insert(Source {
                transform: base,
                mesh: original,
            });
        }
    }
}

// Bisect long triangles in plan view. Reuse shared midpoints and interpolate UVs
// before applying elevation, otherwise a straight road can span an entire hill.
fn drape(mesh: &mut Mesh, edge: f32, height: impl Fn(Vec2) -> f32) {
    let Some(VertexAttributeValues::Float32x3(raw)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION)
    else {
        return;
    };
    let mut points: Vec<Vec3> = raw.iter().copied().map(Vec3::from_array).collect();
    let mut uv = match mesh.attribute(Mesh::ATTRIBUTE_UV_0) {
        Some(VertexAttributeValues::Float32x2(v)) => v.clone(),
        _ => vec![[0.; 2]; points.len()],
    };
    let mut indices = Vec::new();
    if let Some(input) = mesh.indices() {
        let mut edges = HashMap::new();
        let limit = points.len() + 400_000;
        let mut stack = Vec::new();
        let mut it = input.iter();
        while let (Some(a), Some(b), Some(c)) = (it.next(), it.next(), it.next()) {
            stack.push([a, b, c]);
            while let Some([a, b, c]) = stack.pop() {
                let [i, j, k] = [[a, b, c], [b, c, a], [c, a, b]]
                    .into_iter()
                    .max_by_key(|[i, j, _]| {
                        points[*i].xz().distance_squared(points[*j].xz()).to_bits()
                    })
                    .unwrap();
                if points.len() < limit
                    && points[i].xz().distance_squared(points[j].xz()) > edge * edge
                {
                    let mid = *edges.entry((i.min(j), i.max(j))).or_insert_with(|| {
                        points.push((points[i] + points[j]) * 0.5);
                        uv.push(((Vec2::from(uv[i]) + Vec2::from(uv[j])) * 0.5).to_array());
                        points.len() - 1
                    });
                    stack.extend([[i, mid, k], [mid, j, k]]);
                } else {
                    indices.extend([a as u32, b as u32, c as u32]);
                }
            }
        }
        drop(it);
        mesh.insert_indices(Indices::U32(indices));
    }
    for p in &mut points {
        p.y += height(p.xz());
    }
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, points);
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uv);
    mesh.compute_normals();
    if mesh.contains_attribute(Mesh::ATTRIBUTE_TANGENT) {
        mesh.remove_attribute(Mesh::ATTRIBUTE_TANGENT);
        let _ = mesh.generate_tangents();
    }
}

#[test]
fn road_crosses_crest() {
    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(
        Mesh::ATTRIBUTE_POSITION,
        vec![[-10., 0.2, 0.], [0., 0.2, 1.], [10., 0.2, 0.]],
    )
    .with_inserted_indices(Indices::U32(vec![0, 1, 2]));
    drape(&mut mesh, 4., |p| 10. - p.x.abs());
    assert!(mesh.count_vertices() > 3);
    let Some(VertexAttributeValues::Float32x3(p)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION) else {
        panic!()
    };
    assert!(p.contains(&[0., 10.2, 0.]));
}

pub fn line(gizmos: &mut Gizmos, import: &ImportState, a: Vec3, b: Vec3, color: Color) {
    sample_line(import,a,b,|a,b|gizmos.line(a,b,color));
}
pub(crate) fn sample_line(import:&ImportState,a:Vec3,b:Vec3,mut emit:impl FnMut(Vec3,Vec3)) {
    let steps = if import.terrain.has_grid() {
        (a.distance(b) / 4.).ceil().clamp(1., 2048.) as usize
    } else {
        1
    };
    let lift = |p: Vec3| p + Vec3::Y * import.elevation(p.xz());
    let mut previous = lift(a);
    for i in 1..=steps {
        let next = lift(a.lerp(b, i as f32 / steps as f32));
        emit(previous,next);
        previous = next;
    }
}

#[test]
fn reprojection_preserves_source_and_restores_flat_scene() {
    let mut app = App::new();
    app.init_resource::<Assets<Mesh>>()
        .init_resource::<ImportState>()
        .add_systems(Update, project_city);
    let point = Vec2::new(100., -90.);
    let height = TerrainProject::demo().height(point, None).unwrap();
    let prop = app
        .world_mut()
        .spawn((StreetMesh, Transform::from_xyz(point.x, 3., point.y)))
        .id();
    let tree = app
        .world_mut()
        .spawn((PlanMesh, Transform::default(), TreeSite(point)))
        .id();
    let mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(
        Mesh::ATTRIBUTE_POSITION,
        vec![[90., 0., -90.], [110., 8., -90.], [100., 8., -80.]],
    );
    let original = app.world_mut().resource_mut::<Assets<Mesh>>().add(mesh);
    let building = app
        .world_mut()
        .spawn((
            PlanMesh,
            Mesh3d(original.clone()),
            BuildingAnchors(vec![(3, point)]),
        ))
        .id();
    for revision in 1..=3 {
        let mut state = app.world_mut().resource_mut::<ImportState>();
        state.terrain_revision = revision;
        state.terrain = if revision == 3 {
            TerrainProject::default()
        } else {
            TerrainProject::demo()
        };
        app.update();
        let delta = if revision == 3 { 0. } else { height };
        assert_eq!(
            app.world().get::<Transform>(prop).unwrap().translation.y,
            3. + delta
        );
        assert_eq!(
            app.world().get::<Transform>(tree).unwrap().translation.y,
            delta
        );
        let id = &app.world().get::<Mesh3d>(building).unwrap().0;
        assert_eq!(*id == original, revision == 3);
        let mesh = app.world().resource::<Assets<Mesh>>().get(id).unwrap();
        let Some(VertexAttributeValues::Float32x3(p)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            panic!()
        };
        assert_eq!(p[0][1], delta);
        assert_eq!(p[1][1], 8. + delta);
    }
}
