use super::*;
use bevy::tasks::{block_on, poll_once, AsyncComputeTaskPool, Task};

#[derive(Default)]
pub struct SurfaceCache {
    key: Option<(u64, Option<[f64; 2]>, bool)>,
    full: Option<Handle<Mesh>>,
    overview: Option<Handle<Mesh>>,
    switch_distance: f32,
    coarse: bool,
    preparing: Option<Task<(Mesh, Option<(Mesh, f32)>)>>,
    applied: bool,
}

// Only use a coarser mesh if its vertices coincide with source samples,
// including the outer edge. Never bridge missing elevation data.
fn overview(grid: &HeightGrid, origin: Option<[f64; 2]>) -> Option<(HeightGrid, f32)> {
    let [w, h] = grid.size;
    if w.min(h) < 129
        || (w - 1) % 4 != 0
        || (h - 1) % 4 != 0
        || grid.samples.iter().any(Option::is_none)
    {
        return None;
    }
    let mut small = grid.clone();
    small.size = [(w - 1) / 4 + 1, (h - 1) / 4 + 1];
    small.step = grid.step.map(|v| v * 4.);
    small.samples = grid
        .samples
        .chunks_exact(w)
        .step_by(4)
        .flat_map(|row| row.iter().step_by(4).copied())
        .collect();
    let mut rows = SurfaceRows::default();
    let terrain = TerrainProject {
        grid: Some(small),
        ..default()
    };
    rows.prepare(&terrain, origin);
    let mut error = 0f32;
    for (i, sample) in grid.samples.iter().enumerate() {
        let point = grid.world(i % w, i / w, origin);
        error = error.max((sample.as_ref()? - rows.height(&terrain, point)).abs());
    }
    let extent = grid
        .world(0, 0, origin)
        .distance(grid.world(w - 1, h - 1, origin));
    Some((terrain.grid?, (extent * 1.25).max(error * 1400.)))
}

pub fn update_terrain_surface(
    import: Res<ImportState>,
    atlas: Res<Atlas>,
    orbit: Res<Orbit>,
    mut cache: Local<SurfaceCache>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut commands: Commands,
    mut surfaces: Query<(Entity, &mut Mesh3d, &mut Transform), With<GroundSurface>>,
) {
    let _timer=crate::performance::terrain_timer();
    let key = (
        import.terrain_revision,
        import.origin,
        import.link.attached(),
    );
    let changed = cache.key != Some(key);
    let Ok((entity, mut mesh, mut transform)) = surfaces.get_single_mut() else {
        return;
    };
    if changed {
        *cache = SurfaceCache {
            key: Some(key),
            ..default()
        };
        if let Some(grid) = import
            .terrain
            .grid
            .as_ref()
            .filter(|_| import.link.attached())
        {
            if atlas.map() {
                let grid = grid.clone();
                let origin = import.origin;
                cache.preparing = Some(AsyncComputeTaskPool::get().spawn(async move {
                    let low = overview(&grid, origin).map(|(g, d)| (g.mesh(origin), d));
                    (grid.mesh(origin), low)
                }));
            } else if let Some((small, distance)) = overview(grid, import.origin) {
                cache.switch_distance = distance;
                cache.overview = Some(meshes.add(small.mesh(import.origin)));
            }
        }
    }
    if let Some(task) = cache.preparing.as_mut() {
        if let Some((full, low)) = block_on(poll_once(task)) {
            cache.full = Some(meshes.add(full));
            if let Some((mesh, distance)) = low {
                cache.switch_distance = distance;
                cache.overview = Some(meshes.add(mesh));
            }
            cache.preparing = None;
        } else if !atlas.map() {
            // The first 3D frame must agree with the editor's picking surface.
            cache.preparing = None;
        }
    }
    if atlas.map() {
        return;
    }
    let threshold = cache.switch_distance * if cache.coarse { 0.85 } else { 1. };
    let coarse =
        cache.overview.is_some() && !import.terrain_editor.open && orbit.distance > threshold;
    if cache.applied && cache.coarse == coarse {
        return;
    }
    cache.applied = true;
    cache.coarse = coarse;
    commands
        .entity(entity)
        .remove::<bevy::render::primitives::Aabb>();
    transform.scale = Vec3::ONE;
    if let Some(grid) = &import.terrain.grid {
        mesh.0 = if coarse {
            cache.overview.clone().unwrap()
        } else {
            cache
                .full
                .get_or_insert_with(|| meshes.add(grid.mesh(import.origin)))
                .clone()
        };
        transform.translation = Vec3::ZERO;
    } else {
        if import.link.attached() {
            transform.scale = Vec3::new(155., 1., 155.);
        }
        mesh.0 = meshes.add(ground_mesh());
        transform.translation = Vec3::new(0., -0.25, 0.);
    }
}

#[test]
fn overview_keeps_bounds_and_skips_holes() {
    let mut grid = HeightGrid::demo();
    let (small, d) = overview(&grid, None).unwrap();
    assert!(d.is_finite() && d > 0.);
    assert_eq!(small.size, [33, 33]);
    assert_eq!(small.world(32, 32, None), grid.world(128, 128, None));
    assert_eq!(small.samples[33 + 1], grid.samples[129 * 4 + 4]);
    grid.samples[1] = None;
    assert!(overview(&grid, None).is_none());
}
