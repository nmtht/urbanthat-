//! Runtime-only territorial drawing/index cache. No source coordinates or native objects are modified.
use super::*;
use super::{
    display_lod as lod,
    projected_cache::{ProjectedLayer, ViewKey},
};
use rstar::{RTree, RTreeObject, AABB};
use std::collections::{BTreeMap, BTreeSet};
use std::time::Instant;

#[derive(Clone, Copy, Debug)]
struct Bounds {
    idx: usize,
    lo: Vec2,
    hi: Vec2,
}
impl RTreeObject for Bounds {
    type Envelope = AABB<[f32; 2]>;
    fn envelope(&self) -> Self::Envelope {
        AABB::from_corners(self.lo.to_array(), self.hi.to_array())
    }
}
fn bounds(idx: usize, pts: &[Vec2]) -> Option<Bounds> {
    let first = *pts.first()?;
    let (lo, hi) = pts
        .iter()
        .fold((first, first), |(lo, hi), &p| (lo.min(p), hi.max(p)));
    Some(Bounds { idx, lo, hi })
}
fn candidates(tree: &RTree<Bounds>, lo: Vec2, hi: Vec2) -> Vec<usize> {
    let mut v = tree
        .locate_in_envelope_intersecting(&AABB::from_corners(lo.to_array(), hi.to_array()))
        .map(|b| b.idx)
        .collect::<Vec<_>>();
    v.sort_unstable();
    v
}

/// Bbox prefilter only: original native feature geometry is used for exact picking/snapping.
#[derive(Default)]
pub(super) struct SpatialIndex {
    revision: Option<u64>,
    len: usize,
    tree: RTree<Bounds>,
}
impl SpatialIndex {
    pub(super) fn ensure(&mut self, items: &[Feature], revision: u64) -> bool {
        if self.revision == Some(revision) && self.len == items.len() {
            return false;
        }
        self.revision = Some(revision);
        self.len = items.len();
        self.tree = RTree::bulk_load(
            items
                .iter()
                .enumerate()
                .filter_map(|(i, x)| bounds(i, &x.points))
                .collect(),
        );
        true
    }
    pub(super) fn pick(
        &self,
        items: &[Feature],
        p: Vec2,
        r: f32,
        filter: LegalLayers,
    ) -> Option<usize> {
        let d = Vec2::splat(1.5 * r);
        let hit = candidates(&self.tree, p - d, p + d);
        hit.iter()
            .rev()
            .copied()
            .find(|&i| {
                let x = &items[i];
                filter.visible(x)
                    && ((x.kind.point() && x.points[0].distance(p) <= r * 1.5)
                        || edge(x, p).is_some_and(|(_, q)| q.distance(p) <= r))
            })
            .or_else(|| {
                hit.iter()
                    .copied()
                    .filter(|&i| {
                        let x = &items[i];
                        filter.visible(x)
                            && x.kind.area()
                            && poly(&x.points).contains(&geo::Point::new(p.x as f64, p.y as f64))
                    })
                    .min_by(|&a, &b| {
                        poly(&items[a].points)
                            .unsigned_area()
                            .total_cmp(&poly(&items[b].points).unsigned_area())
                    })
            })
    }
    pub(super) fn snap(
        &self,
        items: &[Feature],
        raw: Vec2,
        r: f32,
        filter: LegalLayers,
        skip: Option<usize>,
    ) -> Vec2 {
        let mut p = raw;
        let mut best = r;
        let d = Vec2::splat(r);
        for i in candidates(&self.tree, raw - d, raw + d) {
            let x = &items[i];
            if !filter.visible(x) || Some(i) == skip {
                continue;
            }
            if let Some(j) = nearest(x, raw, best) {
                p = x.points[j];
                best = p.distance(raw);
            } else if let Some((_, v)) = edge(x, raw).filter(|(_, v)| v.distance(raw) < best) {
                p = v;
                best = p.distance(raw);
            }
        }
        p
    }
}

#[derive(Default, Clone, Debug, serde::Serialize)]
pub(crate) struct DrawStats {
    pub total_features: usize,
    pub candidates: usize,
    pub visible_features: usize,
    pub culled_features: usize,
    pub subpixel_features: usize,
    pub cache_rebuilt: bool,
    pub index_us: u64,
    pub draw_us: u64,
    pub triangulations: usize,
    pub triangle_cache_hits: usize,
    pub legal_groups: usize,
    pub multi_fragment_groups: usize,
    pub prepared_groups: usize,
    pub group_unions: usize,
    pub group_cache_hits: usize,
    pub group_fallbacks: usize,
    pub raw_group_perimeter_m: f64,
    pub union_perimeter_m: f64,
    pub raw_group_area_m2: f64,
    pub union_area_m2: f64,
    pub group_area_difference_m2: f64,
    pub projected_cache_hit: bool,
    pub projected_cache_stored: bool,
    pub projected_meshes: usize,
    pub projected_vertices: usize,
    pub projected_prepare_us: u64,
    pub overview_lod: bool,
    pub lod_error_bound_px: f32,
    pub lod_paths_prepared: usize,
    pub lod_source_vertices: usize,
    pub lod_display_vertices: usize,
    pub lod_compact_points: usize,
    pub lod_omitted_outlines: usize,
}
#[derive(Default)]
struct GroupGeometry {
    rings: Vec<Vec<Vec2>>,
    raw_perimeter: f64,
    perimeter: f64,
    raw_area: f64,
    area: f64,
}
struct Group {
    members: Vec<usize>,
    extent: Bounds,
    geometry: Option<GroupGeometry>,
}
fn hatch_union(
    p: &egui::Painter,
    rings: &[Vec<Vec2>],
    project: impl Fn(Vec2) -> egui::Pos2 + Copy,
    color: Ink,
) {
    let projected = rings
        .iter()
        .map(|r| r.iter().copied().map(project).collect::<Vec<_>>())
        .collect::<Vec<_>>();
    let mut all = projected.iter().flatten().copied();
    let Some(first) = all.next() else { return };
    let bounds = all
        .fold(egui::Rect::from_min_max(first, first), |r, q| {
            r.union(egui::Rect::from_min_max(q, q))
        })
        .intersect(p.clip_rect());
    if !bounds.is_positive() {
        return;
    }
    let mut y = bounds.top() + bounds.left();
    let end = bounds.bottom() + bounds.right();
    let step = 11f32.max((end - y) / 300.);
    for _ in 0..301 {
        if y >= end {
            break;
        }
        let mut xs = vec![];
        for ring in &projected {
            for (a, b) in ring
                .iter()
                .zip(ring.iter().cycle().skip(1))
                .take(ring.len())
            {
                let s = a.x + a.y;
                let e = b.x + b.y;
                if (s <= y) != (e <= y) {
                    xs.push(a.x + (b.x - a.x) * (y - s) / (e - s));
                }
            }
        }
        xs.sort_by(f32::total_cmp);
        for x in xs.chunks_exact(2) {
            p.line_segment(
                [egui::pos2(x[0], y - x[0]), egui::pos2(x[1], y - x[1])],
                egui::Stroke::new(0.8, color.gamma_multiply(0.65)),
            );
        }
        y += step;
    }
}
fn perimeter(points: &[Vec2]) -> f64 {
    if points.len() < 2 {
        return 0.;
    }
    points
        .iter()
        .zip(points.iter().cycle().skip(1))
        .take(points.len())
        .map(|(a, b)| ((a.x as f64 - b.x as f64).hypot(a.y as f64 - b.y as f64)))
        .sum()
}
fn union_geometry(items: &[Feature], ids: &[usize]) -> GroupGeometry {
    let mut raw_area = 0.;
    let mut raw_perimeter = 0.;
    let mut parts = Vec::with_capacity(ids.len());
    for &i in ids {
        let shape = poly(&items[i].points);
        raw_area += shape.unsigned_area();
        raw_perimeter += perimeter(&items[i].points);
        parts.push(MultiPolygon(vec![shape]));
    }
    while parts.len() > 1 {
        parts = parts
            .chunks(2)
            .map(|w| {
                if w.len() == 2 {
                    w[0].union(&w[1])
                } else {
                    w[0].clone()
                }
            })
            .collect();
    }
    let mut rings = Vec::new();
    let mut area = 0.;
    let mut boundary = 0.;
    if let Some(shape) = parts.pop() {
        area = shape.unsigned_area();
        for region in shape.0 {
            for ring in std::iter::once(region.exterior()).chain(region.interiors()) {
                // Keep all union exterior and interior boundaries; no simplification/smoothing.
                let mut points = ring
                    .0
                    .iter()
                    .map(|p| Vec2::new(p.x as f32, p.y as f32))
                    .collect::<Vec<_>>();
                if points.first() == points.last() {
                    points.pop();
                }
                if points.len() >= 3 {
                    boundary += perimeter(&points);
                    rings.push(points);
                }
            }
        }
    }
    GroupGeometry {
        rings,
        raw_perimeter,
        perimeter: boundary,
        raw_area,
        area,
    }
}

#[derive(Default)]
pub(crate) struct RenderCache {
    index: SpatialIndex,
    triangles: Vec<Option<Vec<u32>>>,
    bounds: Vec<Option<Bounds>>,
    pads: Vec<f32>,
    pad: f32,
    groups: Vec<Group>,
    legal_group_count: usize,
    pending_index_us: Option<u64>,
    group_tree: RTree<Bounds>,
    feature_group: Vec<Option<usize>>,
    legend_key: Option<LegalLayers>,
    legend: Vec<(&'static str, Ink)>,
    lod_bucket: Option<i32>,
    display_paths: Vec<Option<Vec<Vec2>>>,
    group_paths: Vec<Option<Vec<Vec<Vec2>>>>,
    projected: Option<(DistrictView, ProjectedLayer, DrawStats)>,
    last_view: Option<DistrictView>,
    pub stats: DrawStats,
}
#[derive(Clone, Debug, PartialEq)]
struct DistrictView {
    view: ViewKey,
    revision: u64,
    len: usize,
    layers: LegalLayers,
    selected: Option<usize>,
}
fn label_pad(f: &Feature) -> f32 {
    let g = &f.graphic;
    let shift = if g.leader {
        (g.shift[0] as f32).abs().max((g.shift[1] as f32).abs())
    } else {
        0.
    };
    // Point glyphs, leader, text (11 px font: generous 16 px per character), arrow heads and stroke.
    if g.hidden {
        48.
    } else {
        shift + 48. + f.name.chars().count() as f32 * 8.
    }
}
impl RenderCache {
    fn ensure(&mut self, items: &[Feature], revision: u64) -> bool {
        let t = Instant::now();
        if !self.index.ensure(items, revision) {
            return false;
        }
        self.triangles = (0..items.len()).map(|_| None).collect();
        self.projected = None;
        self.last_view = None;
        self.lod_bucket = None;
        self.display_paths.clear();
        self.group_paths.clear();
        self.bounds = items
            .iter()
            .enumerate()
            .map(|(i, f)| bounds(i, &f.points))
            .collect();
        self.pads = items.iter().map(label_pad).collect();
        self.pad = self.pads.iter().copied().fold(48., f32::max);
        self.groups.clear();
        self.feature_group = vec![None; items.len()];
        let mut grouped: BTreeMap<LegalGroupKey<'_>, Vec<usize>> = BTreeMap::new();
        for (i, f) in items.iter().enumerate() {
            if let Some(key) = f.legal_group_key() {
                grouped.entry(key).or_default().push(i);
            }
        }
        self.legal_group_count = grouped.len();
        for (_, members) in grouped {
            if members.len() < 2 {
                continue;
            }
            let mut lo = Vec2::splat(f32::INFINITY);
            let mut hi = Vec2::splat(f32::NEG_INFINITY);
            let idx = self.groups.len();
            for &i in &members {
                if let Some(b) = self.bounds[i] {
                    lo = lo.min(b.lo);
                    hi = hi.max(b.hi);
                }
                self.feature_group[i] = Some(idx);
            }
            self.groups.push(Group {
                members,
                extent: Bounds { idx, lo, hi },
                geometry: None,
            });
        }
        self.group_tree = RTree::bulk_load(self.groups.iter().map(|g| g.extent).collect());
        self.legend_key = None;
        self.pending_index_us = Some(t.elapsed().as_micros() as u64);
        true
    }
    pub(crate) fn legend(&mut self, plan: &Planning) -> Vec<(&'static str, Ink)> {
        self.ensure(&plan.districts, plan.district_revision);
        if self.legend_key != Some(plan.legal_layers) {
            self.legend = plan.district_legend();
            self.legend_key = Some(plan.legal_layers);
        }
        self.legend.clone()
    }
    pub(crate) fn diagnostic_union_stats(
        &mut self,
        plan: &Planning,
        source_contains: Option<&str>,
    ) -> Value {
        self.ensure(&plan.districts, plan.district_revision);
        let query = source_contains.map(str::to_lowercase);
        let mut n = 0usize;
        let mut fragments = 0usize;
        let mut rings = 0usize;
        let mut raw_perimeter = 0.;
        let mut perimeter = 0.;
        let mut raw_area = 0.;
        let mut area = 0.;
        let mut delta = 0f64;
        let mut fallbacks = 0usize;
        for g in &mut self.groups {
            if query.as_ref().is_some_and(|q| {
                !g.members.iter().any(|&i| {
                    let x = &plan.districts[i];
                    x.name.to_lowercase().contains(q)
                        || x.source.as_ref().is_some_and(|s| {
                            s.provider.to_lowercase().contains(q)
                                || s.reference.to_lowercase().contains(q)
                                || s.attributes.values().any(|v| v.to_lowercase().contains(q))
                        })
                })
            }) {
                continue;
            }
            if g.geometry.is_none() {
                g.geometry = Some(union_geometry(&plan.districts, &g.members));
            }
            let v = g.geometry.as_ref().unwrap();
            n += 1;
            fragments += g.members.len();
            rings += v.rings.len();
            raw_perimeter += v.raw_perimeter;
            perimeter += v.perimeter;
            raw_area += v.raw_area;
            area += v.area;
            delta = delta.max((v.raw_area - v.area).abs());
            if v.rings.is_empty() {
                fallbacks += 1;
            }
        }
        json!({"multi_fragment_groups":n,"fragments":fragments,"union_rings":rings,"raw_perimeter_m":raw_perimeter,"union_perimeter_m":perimeter,"raw_fragment_area_m2":raw_area,"union_area_m2":area,"max_group_area_difference_m2":delta,"union_fallbacks":fallbacks,"note":"Runtime display union only; fragment area sum can exceed union area where original polygons overlap. Source geometry and IDs remain unchanged."})
    }
    fn draw(
        &mut self,
        plan: &Planning,
        p: &egui::Painter,
        project: impl Fn(Vec2) -> egui::Pos2 + Copy,
        px: f32,
        world_min: Vec2,
        world_max: Vec2,
    ) -> DrawStats {
        // Local/detail views retain the previous exact paths and avoid a second cache.
        if lod::bucket(px).is_none() {
            self.projected = None;
            self.last_view = None;
            return self.draw_uncached(plan, p, project, px, world_min, world_max);
        }
        let t = Instant::now();
        self.ensure(&plan.districts, plan.district_revision);
        let key = DistrictView {
            view: ViewKey::new(p, project, px, world_min, world_max),
            revision: plan.district_revision,
            len: plan.districts.len(),
            layers: plan.legal_layers,
            selected: plan.district_ui.selected.filter(|&i| {
                plan.district_ui.open || plan.districts.get(i).is_some_and(|x| x.amenity.is_some())
            }),
        };
        if let Some((old, layer, stats)) = &self.projected {
            if *old == key && layer.replay(p) {
                let mut v = stats.clone();
                v.projected_cache_hit = true;
                v.projected_prepare_us = 0;
                v.cache_rebuilt = false;
                v.index_us = 0;
                v.triangulations = 0;
                v.triangle_cache_hits = 0;
                v.group_unions = 0;
                v.group_cache_hits = 0;
                v.lod_paths_prepared = 0;
                v.draw_us = t.elapsed().as_micros() as u64;
                self.stats = v.clone();
                return v;
            }
        }
        self.projected = None;
        // While panning, avoid a second tessellation and cache copy: let egui
        // paint the bounded LOD once. Populate the cache only after the view settles.
        let settled = self.last_view.as_ref() == Some(&key);
        self.last_view = Some(key.clone());
        if !settled {
            return self.draw_uncached(plan, p, project, px, world_min, world_max);
        }
        let start = ProjectedLayer::start(p);
        let mut v = self.draw_uncached(plan, p, project, px, world_min, world_max);
        let prep = Instant::now();
        let layer = ProjectedLayer::capture(p, start);
        v.projected_prepare_us = prep.elapsed().as_micros() as u64;
        v.projected_vertices = layer.vertices;
        v.projected_meshes = layer.meshes;
        v.projected_cache_stored = layer.storable();
        layer.draw_initial(p);
        v.draw_us = t.elapsed().as_micros() as u64;
        if v.projected_cache_stored {
            self.projected = Some((key, layer, v.clone()));
        }
        self.stats = v.clone();
        v
    }
    fn draw_uncached(
        &mut self,
        plan: &Planning,
        p: &egui::Painter,
        project: impl Fn(Vec2) -> egui::Pos2 + Copy,
        px: f32,
        world_min: Vec2,
        world_max: Vec2,
    ) -> DrawStats {
        let t = Instant::now();
        let items = &plan.districts;
        self.ensure(items, plan.district_revision);
        let index_us = self.pending_index_us.take();
        let mut stats = DrawStats {
            total_features: items.len(),
            cache_rebuilt: index_us.is_some(),
            index_us: index_us.unwrap_or_default(),
            legal_groups: self.legal_group_count,
            multi_fragment_groups: self.groups.len(),
            ..Default::default()
        };
        let bucket = lod::bucket(px);
        let wide = bucket.is_some();
        stats.overview_lod = wide;
        stats.lod_error_bound_px = if wide { lod::MAX_ERROR_PX } else { 0. };
        if self.lod_bucket != bucket || self.display_paths.len() != items.len() {
            self.lod_bucket = bucket;
            self.display_paths = (0..items.len()).map(|_| None).collect();
            self.group_paths = (0..self.groups.len()).map(|_| None).collect();
        }
        let eps = bucket.map(lod::epsilon).unwrap_or(0.);
        let selected = plan.district_ui.selected.filter(|&i| {
            plan.district_ui.open || plan.districts.get(i).is_some_and(|x| x.amenity.is_some())
        });
        let selected_group = selected.and_then(|i| self.feature_group.get(i).copied().flatten());
        let pad = Vec2::splat(self.pad / px.max(1e-9));
        let mut ids = candidates(&self.index.tree, world_min - pad, world_max + pad);
        if let Some(i) = selected.filter(|&i| i < items.len()) {
            if ids.binary_search(&i).is_err() {
                ids.push(i);
                ids.sort_unstable();
            }
        }
        stats.candidates = ids.len();
        let mut labels = BTreeSet::new();
        let mut visible = Vec::new();
        for i in ids {
            let x = &items[i];
            if !plan.legal_layers.visible(x) {
                continue;
            }
            let Some(b) = self.bounds[i] else { continue };
            let focus = selected == Some(i);
            let rect = egui::Rect::from_two_pos(project(b.lo), project(b.hi));
            if !focus && !p.clip_rect().intersects(rect.expand(self.pads[i])) {
                continue;
            }
            if !focus
                && !x.kind.point()
                && rect.width().max(rect.height()) < 0.8
                && self.feature_group[i].is_none()
            {
                stats.subpixel_features += 1;
                continue;
            }
            visible.push(i);
        }
        stats.visible_features = visible.len();
        stats.culled_features = items.len().saturating_sub(visible.len());
        let group_pad = Vec2::splat(4. / px.max(1e-9));
        let groups = candidates(
            &self.group_tree,
            world_min - group_pad,
            world_max + group_pad,
        );
        // Prepare native-coordinate union only on the first visible frame (per revision).
        for &g in &groups {
            let group = &mut self.groups[g];
            let x = &items[group.members[0]];
            if !plan.legal_layers.visible(x) {
                continue;
            }
            let rect = egui::Rect::from_two_pos(project(group.extent.lo), project(group.extent.hi));
            if selected_group != Some(g) && rect.width().max(rect.height()) < 0.8 {
                continue;
            }
            if group.geometry.is_none() {
                group.geometry = Some(union_geometry(items, &group.members));
                stats.group_unions += 1;
            } else {
                stats.group_cache_hits += 1;
            }
        }
        let mut fills = egui::Mesh::default();
        for &i in &visible {
            let x = &items[i];
            if !x.kind.area() || x.kind == Settlement {
                continue;
            }
            if self.triangles[i].is_none() {
                let coords = x
                    .points
                    .iter()
                    .flat_map(|p| [p.x as f64, p.y as f64])
                    .collect::<Vec<_>>();
                self.triangles[i] = Some(
                    earcutr::earcut(&coords, &[], 2)
                        .unwrap_or_default()
                        .into_iter()
                        .map(|v| v as u32)
                        .collect(),
                );
                stats.triangulations += 1;
            } else {
                stats.triangle_cache_hits += 1;
            }
            let tri = self.triangles[i].as_deref().unwrap_or_default();
            if tri.is_empty() {
                continue;
            }
            let color = x.color();
            let alpha = (x.graphic.opacity.min(100) as f32) * 0.01;
            let ink =
                Ink::from_rgba_unmultiplied(color.r(), color.g(), color.b(), (255. * alpha) as u8);
            let offset = fills.vertices.len() as u32;
            for &v in &x.points {
                fills.colored_vertex(project(v), ink);
            }
            fills.indices.extend(tri.iter().map(|&i| i + offset));
        }
        if !fills.indices.is_empty() {
            p.add(egui::Shape::mesh(fills));
        }
        for layer in 0..3 {
            for &i in &visible {
                let x = &items[i];
                if (if x.kind.area() {
                    0
                } else if x.kind.point() {
                    2
                } else {
                    1
                }) != layer
                {
                    continue;
                }
                let focus = selected == Some(i);
                let Some(b) = self.bounds[i] else { continue };
                let base = project((b.lo + b.hi) * 0.5);
                let g = &x.graphic;
                let label_pos = if g.leader {
                    base + egui::vec2(g.shift[0] as f32, g.shift[1] as f32)
                } else {
                    base - egui::vec2(
                        0.,
                        if x.kind.point() {
                            17. + 4.5 * g.rings.min(5) as f32
                        } else {
                            0.
                        },
                    )
                };
                let label_cell = (
                    (label_pos.x / 90.).floor() as i32,
                    (label_pos.y / 20.).floor() as i32,
                );
                let label = !g.hidden
                    && !x.name.is_empty()
                    && (focus
                        || p.clip_rect().expand(self.pads[i]).contains(label_pos)
                            && labels.insert(label_cell));
                let suppress = self.feature_group[i]
                    .and_then(|g| self.groups[g].geometry.as_ref())
                    .is_some_and(|g| !g.rings.is_empty());
                // Fills are batched once in original feature order; outlines and text remain above fills.
                let grouped_hatch = suppress
                    && self.feature_group[i].is_some_and(|a| {
                        self.groups[a]
                            .members
                            .iter()
                            .all(|&j| items[j].graphic.hatch && items[j].color() == x.color())
                    });
                if suppress && !focus && !label && (!g.hatch || grouped_hatch) {
                    continue;
                }
                let exact =
                    focus || selected_group.is_some() && self.feature_group[i] == selected_group;
                let outline = !(wide
                    && !exact
                    && x.kind.area()
                    && x.kind != Settlement
                    && project(b.lo).distance(project(b.hi)) < 2.0)
                    && !suppress;
                if !outline && !suppress && x.kind.area() {
                    stats.lod_omitted_outlines += 1;
                }
                if wide && !exact && x.kind.point() {
                    stats.lod_compact_points += 1;
                }
                let display = if wide
                    && !exact
                    && !x.kind.point()
                    && (!x.kind.area() || outline || x.kind == Settlement)
                {
                    if self.display_paths[i].is_none() {
                        let simplified = if x.kind.area() {
                            lod::simplify_ring(&x.points, eps)
                        } else {
                            lod::simplify_open(&x.points, eps)
                        };
                        self.display_paths[i] = Some(simplified);
                        stats.lod_paths_prepared += 1;
                    }
                    let q = self.display_paths[i].as_deref().unwrap();
                    stats.lod_source_vertices += x.points.len();
                    stats.lod_display_vertices += q.len();
                    Some(q)
                } else {
                    None
                };
                if x.kind.area()
                    && !outline
                    && x.kind != Settlement
                    && !focus
                    && !label
                    && (!g.hatch || grouped_hatch)
                {
                    continue;
                }
                x.draw_impl(
                    p,
                    project,
                    px,
                    1.,
                    focus,
                    None,
                    outline,
                    label,
                    false,
                    !grouped_hatch,
                    display,
                    wide && !exact,
                );
            }
            // Draw only legal group union outlines after the area fills, beneath point/line objects.
            if layer == 0 {
                for &g in &groups {
                    let group = &self.groups[g];
                    let x = &items[group.members[0]];
                    if !plan.legal_layers.visible(x) {
                        continue;
                    }
                    let Some(geometry) = &group.geometry else {
                        continue;
                    };
                    if geometry.rings.is_empty() {
                        stats.group_fallbacks += 1;
                        continue;
                    }
                    let focus = selected_group == Some(g);
                    if group
                        .members
                        .iter()
                        .all(|&i| items[i].graphic.hatch && items[i].color() == x.color())
                    {
                        hatch_union(p, &geometry.rings, project, x.color());
                    }
                    if wide && !focus && self.group_paths[g].is_none() {
                        self.group_paths[g] = Some(lod::simplify_group_rings(&geometry.rings, eps));
                        stats.lod_paths_prepared += geometry.rings.len();
                    }
                    for (ri, ring) in geometry.rings.iter().enumerate() {
                        let display = if wide && !focus {
                            let q = &self.group_paths[g].as_ref().unwrap()[ri];
                            stats.lod_source_vertices += ring.len();
                            stats.lod_display_vertices += q.len();
                            q
                        } else {
                            ring
                        };
                        if wide
                            && !focus
                            && bounds(0, ring)
                                .is_some_and(|b| (b.hi - b.lo).max_element() * px < 1.2)
                        {
                            stats.lod_omitted_outlines += 1;
                            continue;
                        }
                        draw_union_ring(
                            p,
                            display,
                            project,
                            x.color(),
                            x.graphic.dashed || x.approximate() || x.rough_draft(),
                            wide && !focus,
                        );
                        if focus {
                            let mut line = ring.iter().copied().map(project).collect::<Vec<_>>();
                            line.push(line[0]);
                            p.add(egui::Shape::line(
                                line,
                                egui::Stroke::new(1.7, Ink::from_rgb(50, 56, 184)),
                            ));
                        }
                    }
                }
            }
        }
        for g in &self.groups {
            if let Some(v) = &g.geometry {
                stats.prepared_groups += 1;
                stats.raw_group_perimeter_m += v.raw_perimeter;
                stats.union_perimeter_m += v.perimeter;
                stats.raw_group_area_m2 += v.raw_area;
                stats.union_area_m2 += v.area;
                stats.group_area_difference_m2 += (v.raw_area - v.area).abs();
            }
        }
        stats.draw_us = t.elapsed().as_micros() as u64;
        self.stats = stats.clone();
        stats
    }
}
fn draw_union_ring(
    p: &egui::Painter,
    ring: &[Vec2],
    project: impl Fn(Vec2) -> egui::Pos2 + Copy,
    color: Ink,
    dash: bool,
    wide: bool,
) {
    let clip = p.clip_rect().expand(3.);
    let path = ring.iter().copied().map(project).collect::<Vec<_>>();
    if path.len() < 3 {
        return;
    }
    if wide {
        let mut path = path;
        path.push(path[0]);
        lod::paint_stroke(p, &path, 1.4, color, dash, 1.);
        return;
    }
    let total = path
        .iter()
        .zip(path.iter().cycle().skip(1))
        .take(path.len())
        .map(|(a, b)| a.distance(*b))
        .sum::<f32>();
    let period = 9f32.max(total / 1500.);
    let mut phase = 0.;
    for (&a, &b) in path
        .iter()
        .zip(path.iter().cycle().skip(1))
        .take(path.len())
    {
        let length = a.distance(b);
        if length <= 0. {
            continue;
        }
        if clip.intersects(egui::Rect::from_two_pos(a, b)) {
            if dash {
                let mut v = -phase;
                while v < length {
                    let w = (v + period * 0.49).min(length);
                    if w > 0. {
                        p.line_segment(
                            [a.lerp(b, v.max(0.) / length), a.lerp(b, w / length)],
                            egui::Stroke::new(1.4, color),
                        );
                    }
                    v += period;
                }
            } else {
                p.line_segment([a, b], egui::Stroke::new(1.4, color));
            }
        }
        phase = (phase + length) % period;
    }
}
impl Planning {
    pub(crate) fn draw_districts_cached(
        &self,
        p: &egui::Painter,
        project: impl Fn(Vec2) -> egui::Pos2 + Copy,
        px: f32,
        world_min: Vec2,
        world_max: Vec2,
        cache: &mut RenderCache,
    ) -> DrawStats {
        let stats = cache.draw(self, p, project, px, world_min, world_max);
        self.draw_district_preview(p, project, px);
        stats
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn rect(a: Vec2, b: Vec2) -> Feature {
        Feature::new(
            LegalZone,
            vec![a, Vec2::new(b.x, a.y), b, Vec2::new(a.x, b.y)],
            "source".into(),
        )
    }
    fn part(a: Vec2, b: Vec2, doc: &str) -> Feature {
        let mut f = rect(a, b);
        let mut s = ObjectSource::default();
        s.provider = "source".into();
        s.reference = "sheet".into();
        s.attributes.insert("document_type".into(), doc.into());
        s.attributes.insert("source_group_id".into(), "same".into());
        f.source = Some(s);
        f
    }
    #[test]
    fn union_adjacent_tjunction_and_donut() {
        let x = [
            rect(Vec2::ZERO, Vec2::new(10., 10.)),
            rect(Vec2::new(10., 0.), Vec2::new(20., 5.)),
            rect(Vec2::new(10., 5.), Vec2::new(20., 10.)),
        ];
        let g = union_geometry(&x, &[0, 1, 2]);
        assert_eq!(g.rings.len(), 1);
        assert!((g.area - 200.).abs() < 1e-4);
        assert!((g.perimeter - 60.).abs() < 1e-4);
        assert!(g.raw_perimeter > g.perimeter);
        let x = [
            rect(Vec2::ZERO, Vec2::new(20., 5.)),
            rect(Vec2::new(0., 15.), Vec2::splat(20.)),
            rect(Vec2::new(0., 5.), Vec2::new(5., 15.)),
            rect(Vec2::new(15., 5.), Vec2::new(20., 15.)),
        ];
        let g = union_geometry(&x, &[0, 1, 2, 3]);
        assert_eq!(g.rings.len(), 2);
        assert!((g.area - 300.).abs() < 1e-4);
        assert!((g.perimeter - 120.).abs() < 1e-4);
    }
    #[test]
    fn cached_draw_culls_subpixel_and_keeps_selection_then_invalidates() {
        let mut plan = Planning::default();
        let make = |a: Vec2, b: Vec2| {
            Feature::new(
                Forest,
                vec![a, Vec2::new(b.x, a.y), b, Vec2::new(a.x, b.y)],
                "".into(),
            )
        };
        plan.districts = vec![
            make(Vec2::new(100., 100.), Vec2::new(200., 200.)),
            make(Vec2::new(10000., 10000.), Vec2::new(10100., 10100.)),
            make(Vec2::new(300., 300.), Vec2::new(302., 302.)),
        ]
        .into();
        let mut cache = RenderCache::default();
        let ctx = egui::Context::default();
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(100., 100.));
        let render_at = |plan: &Planning, cache: &mut RenderCache, shift: f32| {
            let _ = ctx.run(
                egui::RawInput {
                    screen_rect: Some(screen),
                    ..Default::default()
                },
                |ctx| {
                    let paint = ctx
                        .layer_painter(egui::LayerId::background())
                        .with_clip_rect(screen);
                    plan.draw_districts_cached(
                        &paint,
                        |p| egui::pos2(p.x * 0.1 + shift, p.y * 0.1),
                        0.1,
                        Vec2::new(-shift * 10., 0.),
                        Vec2::splat(1000.) - Vec2::X * shift * 10.,
                        cache,
                    );
                },
            );
            cache.stats.clone()
        };
        let render = |plan: &Planning, cache: &mut RenderCache| render_at(plan, cache, 0.);
        let a = render(&plan, &mut cache);
        assert_eq!(a.visible_features, 1);
        assert_eq!(a.subpixel_features, 1);
        assert_eq!(a.triangulations, 1);
        let b = render(&plan, &mut cache);
        assert_eq!(b.triangulations, 0);
        assert!(b.projected_cache_stored);
        assert_eq!(b.triangle_cache_hits, 1);
        assert!(!b.cache_rebuilt);
        let hit = render(&plan, &mut cache);
        assert!(hit.projected_cache_hit);
        assert_eq!(hit.triangulations, 0);
        assert_eq!(hit.triangle_cache_hits, 0);
        let moving = render_at(&plan, &mut cache, 1.);
        assert!(!moving.projected_cache_hit && !moving.projected_cache_stored);
        assert_eq!(moving.triangulations, 0);
        let moving = render_at(&plan, &mut cache, 2.);
        assert!(!moving.projected_cache_hit && !moving.projected_cache_stored);
        assert_eq!(moving.lod_paths_prepared, 0);
        let settled = render_at(&plan, &mut cache, 2.);
        assert!(settled.projected_cache_stored);
        assert!(!settled.projected_cache_hit);
        let replay = render_at(&plan, &mut cache, 2.);
        assert!(replay.projected_cache_hit);
        assert_eq!(replay.triangulations, 0);
        assert_eq!(replay.projected_prepare_us, 0);
        plan.district_ui.open = true;
        plan.district_ui.selected = Some(2);
        let c = render(&plan, &mut cache);
        assert!(!c.projected_cache_hit);
        assert_eq!(c.visible_features, 2);
        assert_eq!(c.triangulations, 1);
        plan.districts[0]
            .points
            .iter_mut()
            .for_each(|p| *p += Vec2::splat(20000.));
        plan.district_revision = new_id();
        let d = render(&plan, &mut cache);
        assert!(d.cache_rebuilt);
        assert_eq!(d.visible_features, 1);
        let selected_points = plan.districts[2].points.clone();
        let old = plan.diagnostic_legal_layers([true, true, true, false, false]);
        let hidden = render(&plan, &mut cache);
        assert!(!hidden.projected_cache_hit);
        assert_eq!(hidden.visible_features, 0);
        plan.diagnostic_legal_layers(old);
        assert!(!render(&plan, &mut cache).projected_cache_hit);
        assert_eq!(plan.districts[2].points, selected_points);
        plan.districts[2].graphic.tone = Some([255, 0, 0]);
        plan.district_revision = new_id();
        assert!(!render(&plan, &mut cache).projected_cache_hit);
    }
    #[test]
    fn indexed_pick_snap_match_native_order_and_hidden() {
        let items = [
            part(Vec2::ZERO, Vec2::splat(10.), "GP"),
            part(Vec2::X * 10., Vec2::new(20., 10.), "GP"),
            part(Vec2::ZERO, Vec2::splat(10.), "PZZ"),
            part(Vec2::X * 10., Vec2::new(20., 10.), "PZZ"),
        ];
        let mut index = SpatialIndex::default();
        assert!(index.ensure(&items, 1));
        assert!(!index.ensure(&items, 1));
        for filter in [
            LegalLayers::default(),
            LegalLayers {
                pzz: false,
                ..LegalLayers::default()
            },
        ] {
            for q in [
                Vec2::new(5., 5.),
                Vec2::new(10., 5.),
                Vec2::new(10., 10.),
                Vec2::new(50., 50.),
            ] {
                assert_eq!(
                    index.pick(&items, q, 0.5, filter),
                    pick_visible(&items, q, 0.5, filter)
                );
                let mut expected = q;
                let mut best = 4.;
                for x in &items {
                    if !filter.visible(x) {
                        continue;
                    }
                    if let Some(j) = nearest(x, q, best) {
                        expected = x.points[j];
                        best = expected.distance(q);
                    } else if let Some((_, v)) = edge(x, q).filter(|(_, v)| v.distance(q) < best) {
                        expected = v;
                        best = v.distance(q);
                    }
                }
                assert_eq!(index.snap(&items, q, 4., filter, None), expected);
            }
        }
        let mut c = RenderCache::default();
        assert!(c.ensure(&items, 1));
        assert_eq!(c.groups.len(), 2);
        assert_ne!(c.feature_group[0], c.feature_group[2]);
        assert!(!c.ensure(&items, 1));
        assert!(c.ensure(&items, 2));
        assert_eq!(c.triangles.len(), 4);
    }
}
