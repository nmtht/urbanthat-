//! Exact-view render cache: pre-tessellate only non-text geometry. Text is
//! re-laid out against the current font atlas on reuse (no stale glyph UVs).
use super::*;
use egui::epaint::{tessellator::Tessellator, ClippedShape, Mesh, Shape, TessellationOptions};
use egui::layers::ShapeIdx;

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ViewKey {
    basis: [egui::Pos2; 3],
    clip: egui::Rect,
    world_min: Vec2,
    world_max: Vec2,
    px: f32,
    ppp: f32,
    options: TessellationOptions,
}
impl ViewKey {
    pub(crate) fn new(
        p: &egui::Painter,
        project: impl Fn(Vec2) -> egui::Pos2,
        px: f32,
        world_min: Vec2,
        world_max: Vec2,
    ) -> Self {
        Self {
            basis: [project(Vec2::ZERO), project(Vec2::X), project(Vec2::Y)],
            clip: p.clip_rect(),
            world_min,
            world_max,
            px,
            ppp: p.ctx().pixels_per_point(),
            options: p.ctx().tessellation_options(|v| *v),
        }
    }
}
#[derive(Default)]
pub(crate) struct ProjectedLayer {
    shapes: Vec<ClippedShape>,
    pub vertices: usize,
    pub meshes: usize,
}
const MAX_VERTICES: usize = 1_500_000;
impl ProjectedLayer {
    pub(crate) fn start(p: &egui::Painter) -> usize {
        p.ctx()
            .graphics(|g| g.get(p.layer_id()).map_or(0, |l| l.next_idx().0))
    }
    /// Move new painter entries out, preserving their order and clip rectangles,
    /// and pre-tessellate geometry once. No context font texels are used.
    pub(crate) fn capture(p: &egui::Painter, start: usize) -> Self {
        let input = p.ctx().graphics_mut(|g| {
            let list = g.entry(p.layer_id());
            let end = list.next_idx().0;
            let mut out = Vec::with_capacity(end.saturating_sub(start));
            for i in start..end {
                list.mutate_shape(ShapeIdx(i), |s| {
                    out.push(ClippedShape {
                        clip_rect: s.clip_rect,
                        shape: std::mem::replace(&mut s.shape, Shape::Noop),
                    })
                });
            }
            out
        });
        let mut out = Self::default();
        let mut tess = Tessellator::new(
            p.ctx().pixels_per_point(),
            p.ctx().tessellation_options(|v| *v),
            [1, 1],
            vec![],
        );
        let mut pending: Option<(egui::Rect, Mesh)> = None;
        fn flush(out: &mut ProjectedLayer, pending: &mut Option<(egui::Rect, Mesh)>) {
            if let Some((clip, mesh)) = pending.take() {
                if !mesh.indices.is_empty() {
                    out.vertices += mesh.vertices.len();
                    out.meshes += 1;
                    out.shapes.push(ClippedShape {
                        clip_rect: clip,
                        shape: Shape::mesh(mesh),
                    })
                }
            }
        }
        fn append(
            out: &mut ProjectedLayer,
            pending: &mut Option<(egui::Rect, Mesh)>,
            tess: &mut Tessellator,
            clip: egui::Rect,
            shape: Shape,
        ) {
            match shape {
                Shape::Noop => {}
                Shape::Vec(v) => {
                    for s in v {
                        append(out, pending, tess, clip, s)
                    }
                }
                shape @ Shape::Text(_) | shape @ Shape::Callback(_) => {
                    flush(out, pending);
                    out.shapes.push(ClippedShape {
                        clip_rect: clip,
                        shape,
                    });
                }
                shape => {
                    let tex = shape.texture_id();
                    if pending
                        .as_ref()
                        .is_none_or(|(r, m)| *r != clip || m.texture_id != tex)
                    {
                        flush(out, pending);
                        *pending = Some((clip, Mesh::with_texture(tex)));
                    }
                    tess.set_clip_rect(clip);
                    tess.tessellate_shape(shape, &mut pending.as_mut().unwrap().1);
                }
            }
        }
        for s in input {
            append(&mut out, &mut pending, &mut tess, s.clip_rect, s.shape);
        }
        flush(&mut out, &mut pending);
        out
    }
    pub(crate) fn storable(&self) -> bool {
        self.vertices <= MAX_VERTICES
    }
    pub(crate) fn draw_initial(&self, p: &egui::Painter) {
        for s in &self.shapes {
            p.with_clip_rect(s.clip_rect).add(s.shape.clone());
        }
    }
    /// No partial draw on font-metric changes; caller regenerates the snapshot.
    pub(crate) fn replay(&self, p: &egui::Painter) -> bool {
        let mut text = Vec::new();
        for s in &self.shapes {
            if let Shape::Text(t) = &s.shape {
                let mut t = t.clone();
                let fresh = p.layout_job((*t.galley.job).clone());
                if fresh.size() != t.galley.size() {
                    return false;
                }
                t.galley = fresh;
                text.push(t);
            }
        }
        let mut text = text.into_iter();
        for s in &self.shapes {
            let shape = if matches!(&s.shape, Shape::Text(_)) {
                Shape::Text(text.next().unwrap())
            } else {
                s.shape.clone()
            };
            p.with_clip_rect(s.clip_rect).add(shape);
        }
        true
    }
}
