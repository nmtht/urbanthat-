//! Display-only cache for the terrain-draped project boundary.
//! Native points, editable IDs, pick/simulation/metrics geometry stay untouched.
use super::*;
use bevy::math::Affine3A;
use bevy::render::{
    camera::CameraProjection,
    primitives::{Aabb, Frustum},
};

const CHUNK_SEGMENTS: usize = 64;

#[derive(Default)]
pub(crate) struct BoundaryCache {
    boundary: Vec<Vec2>,
    terrain_key: Option<(u64, Option<[f64; 2]>, bool)>,
    chunks: Vec<Chunk>,
    segments: usize,
}
struct Chunk {
    points: Vec<Vec3>,
    lo: Vec3,
    hi: Vec3,
}
impl Chunk {
    fn new(points: Vec<Vec3>) -> Self {
        let (lo, hi) = points.iter().copied().fold(
            (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY)),
            |(lo, hi), p| (lo.min(p), hi.max(p)),
        );
        Self { points, lo, hi }
    }
}
struct BoundaryView {
    frustum: Frustum,
    padding: f32,
}
impl BoundaryView {
    fn new(
        transform: &Transform,
        projection: &Projection,
        viewport: Vec2,
        orbit_distance: f32,
    ) -> Option<Self> {
        if !viewport.is_finite() || viewport.min_element() < 1. || !orbit_distance.is_finite() {
            return None;
        }
        // Camera projection is updated for the current viewport; camera() has
        // already installed the actual current local Transform this frame.
        let mut projection = projection.clone();
        projection.update(viewport.x, viewport.y);
        let clip = projection.get_clip_from_view() * transform.compute_matrix().inverse();
        if !clip.is_finite() {
            return None;
        }
        // Conservative world padding for stroke/AA and far-depth uncertainty.
        // Near and far planes are deliberately ignored; only side-plane
        // disjoint chunks are omitted.
        let padding = match &projection {
            Projection::Perspective(p) => {
                (2. * (p.fov * 0.5).tan().abs() * p.far.max(orbit_distance) * 16. / viewport.y)
                    .max(4.)
            }
            Projection::Orthographic(o) => (o.area.height().abs() * 16. / viewport.y).max(4.),
        };
        if !padding.is_finite() {
            return None;
        }
        Some(Self {
            frustum: Frustum::from_clip_from_world(&clip),
            padding,
        })
    }
    fn visible(&self, chunk: &Chunk) -> bool {
        let pad =
            Vec3::splat(self.padding) + chunk.lo.abs().max(chunk.hi.abs()) * f32::EPSILON * 16.;
        let aabb = Aabb::from_min_max(chunk.lo - pad, chunk.hi + pad);
        self.frustum
            .intersects_obb(&aabb, &Affine3A::IDENTITY, false, false)
    }
}
impl BoundaryCache {
    fn ensure(&mut self, boundary: &[Vec2], import: &ImportState) -> bool {
        let key = (
            import.terrain_revision,
            import.origin,
            import.terrain.has_grid(),
        );
        if self.terrain_key == Some(key) && self.boundary == boundary {
            return false;
        }
        self.terrain_key = Some(key);
        self.boundary = boundary.to_vec();
        self.chunks.clear();
        self.segments = 0;
        if boundary.len() < 3 {
            return true;
        }
        for i in 0..boundary.len() {
            let v = |p: Vec2| Vec3::new(p.x, 0.40, p.y);
            let mut points = Vec::with_capacity(CHUNK_SEGMENTS + 1);
            projection::sample_line(
                import,
                v(boundary[i]),
                v(boundary[(i + 1) % boundary.len()]),
                |a, b| {
                    if points.is_empty() {
                        points.push(a);
                    }
                    points.push(b);
                    self.segments += 1;
                    if points.len() == CHUNK_SEGMENTS + 1 {
                        self.chunks
                            .push(Chunk::new(std::mem::replace(&mut points, vec![b])));
                    }
                },
            );
            if points.len() > 1 {
                self.chunks.push(Chunk::new(points));
            }
        }
        true
    }
    fn visit(
        &self,
        view: Option<&BoundaryView>,
        mut emit: impl FnMut(Vec3, Vec3),
    ) -> (usize, usize) {
        let mut chunks = 0;
        let mut segments = 0;
        for chunk in &self.chunks {
            if view.is_some_and(|v| !v.visible(chunk)) {
                continue;
            }
            chunks += 1;
            for w in chunk.points.windows(2) {
                emit(w[0], w[1]);
                segments += 1;
            }
        }
        (chunks, segments)
    }
}
/// Runs after camera(), so culling uses the current view, not the previous
/// GlobalTransform. If no valid camera/viewport exists, draws all cached
/// segments rather than guessing a culling volume.
pub(crate) fn preview(
    atlas: Res<Atlas>,
    plan: Res<Planning>,
    import: Res<ImportState>,
    orbit: Res<Orbit>,
    camera: Query<(&Camera, &Transform, &Projection), With<Camera3d>>,
    mut cache: Local<BoundaryCache>,
    mut gizmos: Gizmos,
) {
    let _timer = crate::performance::boundary_timer();
    if atlas.map() || plan.boundary.len() < 3 {
        if plan.boundary.len() < 3 {
            *cache = BoundaryCache::default();
        }
        crate::performance::boundary_stats(
            cache.segments,
            cache.chunks.len(),
            0,
            0,
            false,
            atlas.map(),
        );
        return;
    }
    let rebuilt = cache.ensure(&plan.boundary, &import);
    let view = camera
        .get_single()
        .ok()
        .and_then(|(camera, transform, projection)| {
            BoundaryView::new(
                transform,
                projection,
                camera.logical_viewport_size()?,
                orbit.distance,
            )
        });
    let color = Color::srgb(0.1, 0.65, 0.95);
    let (chunks, segments) = cache.visit(view.as_ref(), |a, b| gizmos.line(a, b, color));
    crate::performance::boundary_stats(
        cache.segments,
        cache.chunks.len(),
        chunks,
        segments,
        rebuilt,
        false,
    );
}

fn original_lines(boundary: &[Vec2], import: &ImportState) -> Vec<[Vec3; 2]> {
    let mut lines = Vec::new();
    if boundary.len() < 3 {
        return lines;
    }
    let v = |p: Vec2| Vec3::new(p.x, 0.40, p.y);
    for i in 0..boundary.len() {
        projection::sample_line(
            import,
            v(boundary[i]),
            v(boundary[(i + 1) % boundary.len()]),
            |a, b| lines.push([a, b]),
        );
    }
    lines
}
fn diagnostic_view(import: &ImportState, center: Vec2, distance: f32) -> Option<BoundaryView> {
    let target = Vec3::new(center.x, import.elevation(center), center.y);
    let offset = Vec3::new(
        0.65_f32.sin() * 0.85_f32.cos(),
        0.85_f32.sin(),
        0.65_f32.cos() * 0.85_f32.cos(),
    ) * distance;
    let transform = Transform::from_translation(target + offset).looking_at(target, Vec3::Y);
    let projection = Projection::Perspective(PerspectiveProjection {
        far: (distance * 2.5).max(80000.),
        ..default()
    });
    BoundaryView::new(&transform, &projection, Vec2::new(1440., 900.), distance)
}
pub(crate) fn benchmark(
    boundary: &[Vec2],
    import: &ImportState,
    local: Vec2,
    wide: Vec2,
    wide_distance: f32,
    district_distance: f32,
    frames: usize,
) -> serde_json::Value {
    let original = original_lines(boundary, import);
    let mut cache = BoundaryCache::default();
    let t = std::time::Instant::now();
    cache.ensure(boundary, import);
    let cold = t.elapsed().as_secs_f64() * 1000.;
    let mut actual = vec![];
    cache.visit(None, |a, b| actual.push([a, b]));
    let local_view = diagnostic_view(import, local, 700.);
    let wide_view = diagnostic_view(import, wide, wide_distance);
    let district_view = diagnostic_view(import, local, district_distance);
    let mut legacy = vec![];
    let mut local_ms = vec![];
    let mut wide_ms = vec![];
    let mut district_ms = vec![];
    let local_counts = cache.visit(local_view.as_ref(), |_, _| {});
    let wide_counts = cache.visit(wide_view.as_ref(), |_, _| {});
    let district_counts = cache.visit(district_view.as_ref(), |_, _| {});
    for _ in 0..frames {
        let t = std::time::Instant::now();
        std::hint::black_box(original_lines(boundary, import));
        legacy.push(t.elapsed().as_secs_f64() * 1000.);
        let t = std::time::Instant::now();
        cache.visit(local_view.as_ref(), |a, b| {
            std::hint::black_box([a, b]);
        });
        local_ms.push(t.elapsed().as_secs_f64() * 1000.);
        let t = std::time::Instant::now();
        cache.visit(wide_view.as_ref(), |a, b| {
            std::hint::black_box([a, b]);
        });
        wide_ms.push(t.elapsed().as_secs_f64() * 1000.);
        let t = std::time::Instant::now();
        cache.visit(district_view.as_ref(), |a, b| {
            std::hint::black_box([a, b]);
        });
        district_ms.push(t.elapsed().as_secs_f64() * 1000.);
    }
    serde_json::json!({"source_segments":original.len(),"cached_segments":cache.segments,"chunks":cache.chunks.len(),"exact_sampled_geometry_equal":original==actual,"cold_cache_ms":cold,
    "legacy_sampling_cpu":crate::performance::percentiles(&legacy),"local_cached_visit_cpu":crate::performance::percentiles(&local_ms),"wide_cached_visit_cpu":crate::performance::percentiles(&wide_ms),"district_cached_visit_cpu":crate::performance::percentiles(&district_ms),
    "local_submitted_segments":local_counts.1,"local_visible_chunks":local_counts.0,"wide_submitted_segments":wide_counts.1,"wide_visible_chunks":wide_counts.0,"district_submitted_segments":district_counts.1,"district_visible_chunks":district_counts.0,"plan_submitted_segments":0,
    "local_distance_m":700.,"district_distance_m":district_distance,"wide_distance_m":wide_distance,"note":"Exact native height sampling, cache and CPU culling/iteration only. No Gizmos upload or GPU time; viewport and projection explicitly set."})
}

#[test]
fn boundary_cache_preserves_every_original_segment_and_rebuilds_only_on_revision() {
    let mut import = ImportState::default();
    import.terrain = TerrainProject::demo();
    let mut ring = vec![
        Vec2::splat(-300.),
        Vec2::new(300., -300.),
        Vec2::splat(300.),
        Vec2::new(-300., 300.),
    ];
    let mut cache = BoundaryCache::default();
    assert!(cache.ensure(&ring, &import));
    let exact = original_lines(&ring, &import);
    let mut actual = vec![];
    cache.visit(None, |a, b| actual.push([a, b]));
    assert_eq!(exact, actual);
    assert_eq!(cache.segments, exact.len());
    assert!(cache.chunks.len() > ring.len());
    assert!(!cache.ensure(&ring, &import));
    import.terrain_revision += 1;
    assert!(cache.ensure(&ring, &import));
    ring[0].x += 1.;
    assert!(cache.ensure(&ring, &import));
    import.origin = Some([51., 4.]);
    assert!(cache.ensure(&ring, &import));
    assert!(!cache.ensure(&ring, &import));
    import.terrain = TerrainProject::default();
    import.terrain_revision += 1;
    assert!(cache.ensure(&ring, &import));
    assert_eq!(cache.segments, ring.len());
}
#[test]
fn conservative_cull_crossing_chunk_and_outside_chunk() {
    let transform = Transform::from_xyz(0., 10., 20.).looking_at(Vec3::ZERO, Vec3::Y);
    let p = Projection::Perspective(PerspectiveProjection {
        far: 100.,
        ..default()
    });
    let view = BoundaryView::new(&transform, &p, Vec2::new(1440., 900.), 20.).unwrap();
    // Endpoints outside opposite sides, geometry crosses the view: retain.
    let crosses = Chunk::new(vec![Vec3::new(-100., 0., 0.), Vec3::new(100., 0., 0.)]);
    assert!(view.visible(&crosses));
    let outside = Chunk::new(vec![Vec3::new(10000., 0., 0.), Vec3::new(10001., 0., 0.)]);
    assert!(!view.visible(&outside));
}
