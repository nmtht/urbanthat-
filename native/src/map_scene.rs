//! Shared geographic context for district and street cameras.
use super::{egui, local, Base, HashMap, Tile};
use crate::{Atlas, ImportState, Orbit, Planning};
use bevy::{
    prelude::*,
    render::{
        mesh::Indices,
        render_asset::RenderAssetUsages,
        render_resource::{Extent3d, PrimitiveTopology, TextureDimension, TextureFormat},
    },
};

impl Base {
    pub fn scene(
        &mut self,
        ctx: &egui::Context,
        origin: Option<[f64; 2]>,
        center: Vec2,
        distance: f32,
    ) {
        let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::splat(1280.));
        let p = egui::Painter::new(ctx.clone(), egui::LayerId::background(), rect);
        let px = 1280. / (distance * 3.).max(10.);
        self.render(
            &p,
            origin,
            px,
            |v| rect.center() + egui::vec2(v.x - center.x, v.y - center.y) * px,
            true,
        );
        self.credit(ctx, ctx.available_rect());
    }
}

#[derive(Default)]
pub struct Surface {
    key: Option<(Option<[f64; 2]>, u64, u64)>,
    tiles: HashMap<Tile, Entity>,
}

fn surface(tile: Tile, origin: [f64; 2], state: &ImportState) -> Mesh {
    let Tile(_, x, y, z) = tile;
    let a = local(origin, x, y, z);
    let b = local(origin, x + 1, y + 1, z);
    let n = if state.terrain.has_grid() { 32u32 } else { 1 };
    let mut pos = Vec::new();
    let mut uv = Vec::new();
    let mut indices = Vec::new();
    for row in 0..=n {
        for col in 0..=n {
            let t = Vec2::new(col as f32, row as f32) / n as f32;
            // Use identical endpoints on both sides of each tile seam.
            let p = a * (Vec2::ONE - t) + b * t;
            let h = if n == 1 {
                -0.02
            } else {
                state.elevation(p) + 0.012
            };
            pos.push([p.x, h, p.y]);
            uv.push(t.to_array());
            if row < n && col < n {
                let i = row * (n + 1) + col;
                indices.extend([i, i + n + 1, i + 1, i + 1, i + n + 1, i + n + 2]);
            }
        }
    }
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0., 1., 0.]; pos.len()])
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv)
    .with_inserted_indices(Indices::U32(indices))
}

// Clip in camera space before projecting. Never connect separated line segments across the eye.
fn clip(points: &[Vec3], area: bool, near: f32) -> Vec<Vec<Vec3>> {
    if points.is_empty() {
        return vec![];
    }
    let mut out = vec![];
    let mut path = vec![];
    let mut prev = if area {
        *points.last().unwrap()
    } else {
        points[0]
    };
    for &p in points {
        if (prev.z <= -near) != (p.z <= -near) {
            path.push(prev.lerp(p, (-near - prev.z) / (p.z - prev.z)));
            if !area && p.z > -near {
                out.push(std::mem::take(&mut path));
            }
        }
        if p.z <= -near {
            path.push(p);
        }
        prev = p;
    }
    if !path.is_empty() {
        out.push(path);
    }
    out
}

pub fn sync(
    mut c: Commands,
    atlas: Res<Atlas>,
    state: Res<ImportState>,
    mut live: Local<Surface>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut contexts: bevy_egui::EguiContexts,
    cam: Query<(&Transform, &Projection), With<Camera3d>>,
    plan: Res<Planning>,
    orbit: Res<Orbit>,
) {
    let base = &atlas.base;
    let enabled = !atlas.map() && !state.publishing;
    let key = Some((state.origin, state.terrain_revision, base.generation));
    let keep = enabled && live.key == key;
    live.tiles.retain(|tile, entity| {
        if keep && base.active.contains(tile) {
            true
        } else {
            c.entity(*entity).despawn();
            false
        }
    });
    live.key = key;
    if !enabled {
        return;
    }
    if let Some(origin) = state.origin {
        for &tile in &base.active {
            if live.tiles.contains_key(&tile) {
                continue;
            }
            let Some(data) = base.pixels.get(&tile) else {
                continue;
            };
            let img = Image::new(
                Extent3d {
                    width: data.size[0] as u32,
                    height: data.size[1] as u32,
                    depth_or_array_layers: 1,
                },
                TextureDimension::D2,
                data.pixels.iter().flat_map(|p| p.to_array()).collect(),
                TextureFormat::Rgba8UnormSrgb,
                RenderAssetUsages::default(),
            );
            let mat = StandardMaterial {
                base_color_texture: Some(images.add(img)),
                unlit: true,
                ..default()
            };
            let entity = c
                .spawn((
                    Mesh3d(meshes.add(surface(tile, origin, &state))),
                    MeshMaterial3d(materials.add(mat)),
                    Transform::IDENTITY,
                    bevy::pbr::NotShadowCaster,
                ))
                .id();
            live.tiles.insert(tile, entity);
        }
    }
    if !base.context || plan.districts.is_empty() {
        return;
    }
    let Ok((t, lens)) = cam.get_single() else {
        return;
    };
    let ctx = contexts.ctx_mut();
    let screen = ctx.screen_rect();
    let viewport = ctx.available_rect();
    let mut paint = ctx
        .layer_painter(egui::LayerId::background())
        .with_clip_rect(viewport);
    paint.set_opacity(0.75);
    let inverse = t.compute_matrix().inverse();
    let near = (orbit.distance * 0.025).max(0.1);
    let scale = |depth: f32| match lens {
        Projection::Perspective(l) => {
            screen.height() / (2. * (l.fov * 0.5).tan() * depth.max(near))
        }
        Projection::Orthographic(l) => screen.height() / l.scale,
    };
    for layer in 0..3 {
        for x in &plan.districts {
            let area = x.kind.area();
            let point = x.kind.point();
            if layer
                != if area {
                    0
                } else if point {
                    2
                } else {
                    1
                }
            {
                continue;
            }
            let vertices: Vec<_> = x
                .points
                .iter()
                .map(|p| inverse.transform_point3(Vec3::new(p.x, state.elevation(*p), p.y)))
                .collect();
            for path in clip(&vertices, area, near) {
                if path.len()
                    < (if point {
                        1
                    } else if area {
                        3
                    } else {
                        2
                    })
                {
                    continue;
                }
                let mut feature = x.clone();
                feature.points = path
                    .iter()
                    .map(|p| Vec2::new(p.x, -p.y) * scale(-p.z))
                    .collect();
                let project = |p: Vec2| screen.center() + egui::vec2(p.x, p.y);
                let mut bounds = egui::Rect::NOTHING;
                for &p in &feature.points {
                    bounds.extend_with(project(p));
                }
                if bounds.expand(96.).intersects(viewport) {
                    feature.draw(&paint, project, scale(orbit.distance), 1., false);
                }
            }
        }
    }
}

#[test]
fn horizon_splits_lines_and_closes_areas() {
    let a = Vec3::new(-1., 0., -3.);
    let b = Vec3::new(0., 2., 1.);
    let c = Vec3::new(1., 0., -3.);
    let runs = clip(&[a, b, c], false, 1.);
    assert_eq!(runs.len(), 2);
    assert_eq!(runs[0][1].z, -1.);
    assert_eq!(clip(&[a, b, c], true, 1.)[0].len(), 4);
    assert!(clip(&[b], false, 1.).is_empty());
}

#[test]
fn adjacent_tiles_share_world_edge_and_clear_flat_ground(){
    use bevy::render::mesh::VertexAttributeValues;
    let state=ImportState::default();
    let origin=super::SITE;
    let [x,y]=super::grid(origin[0],origin[1],15);
    let edge=|offset|{
        let mesh=surface(Tile(1,x as i32+offset,y as i32,15),origin,&state);
        let Some(VertexAttributeValues::Float32x3(p))=mesh.attribute(Mesh::ATTRIBUTE_POSITION) else{panic!()};
        p.clone()
    };
    let a=edge(0);
    let b=edge(1);
    assert_eq!(a[1],b[0]);
    assert_eq!(a[3],b[2]);
    assert!(a[0][1] > -0.05 && a[0][1]<0.);
    assert!(a[0][0]<=0. && a[3][0]>=0. && a[0][2]<=0. && a[3][2]>=0.);
}
