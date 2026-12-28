use bevy::{
    core_pipeline::{
        core_3d::graph::{Core3d, Node3d},
        fullscreen_vertex_shader::fullscreen_shader_vertex_state,
    },
    ecs::query::QueryItem,
    prelude::*,
    render::{
        extract_component::{
            ComponentUniforms, DynamicUniformIndex, ExtractComponent, ExtractComponentPlugin,
            UniformComponentPlugin,
        },
        render_graph::{
            NodeRunError, RenderGraphApp, RenderGraphContext, RenderLabel, ViewNode, ViewNodeRunner,
        },
        render_resource::{
            binding_types::{texture_2d, texture_depth_2d, uniform_buffer},
            *,
        },
        renderer::{RenderContext, RenderDevice},
        view::ViewTarget,
        RenderApp,
    },
};

use bevy::core_pipeline::prepass::ViewPrepassTextures;
const DRAWING: Handle<Shader> = Handle::weak_from_u128(0x93d9cab42ee94508b4aa98233ab02933);
use std::sync::atomic::{AtomicBool, Ordering};
static DRAWN: AtomicBool = AtomicBool::new(false);
pub fn drawing_ready() -> bool {
    DRAWN.load(Ordering::Relaxed)
}
#[derive(Component, Clone, Copy, Default, ExtractComponent)]
pub struct MapPass(bool);

// The editor has one scene camera. Count completed drawing passes, not UI ticks.
static SCENE_PASSES: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
pub fn scene_ready() -> bool {
    SCENE_PASSES.load(Ordering::Acquire) >= 2
}
pub fn arm_scene() {
    SCENE_PASSES.store(0, Ordering::Release);
}
pub struct DrawingPlugin;
impl Plugin for DrawingPlugin {
    fn build(&self, app: &mut App) {
        bevy::asset::load_internal_asset!(app, DRAWING, "drawing.wgsl", Shader::from_wgsl);
        app.add_plugins((
            ExtractComponentPlugin::<DrawingSettings>::default(),
            ExtractComponentPlugin::<MapPass>::default(),
            UniformComponentPlugin::<DrawingSettings>::default(),
        ));

        let Some(render_app) = app.get_sub_app_mut(RenderApp) else {
            return;
        };

        render_app
            .add_render_graph_node::<ViewNodeRunner<DrawingNode>>(Core3d, DrawingLabel)
            .add_render_graph_edges(Core3d, (Node3d::Tonemapping, DrawingLabel, Node3d::Fxaa));
    }

    fn finish(&self, app: &mut App) {
        let Some(render_app) = app.get_sub_app_mut(RenderApp) else {
            return;
        };

        render_app.init_resource::<DrawingPipeline>();
    }
}

#[derive(Debug, Hash, PartialEq, Eq, Clone, RenderLabel)]
struct DrawingLabel;

#[derive(Default)]
struct DrawingNode;

impl ViewNode for DrawingNode {
    type ViewQuery = (
        &'static ViewTarget,
        &'static ViewPrepassTextures,
        &'static DynamicUniformIndex<DrawingSettings>,
        &'static MapPass,
    );

    fn run(
        &self,
        _graph: &mut RenderGraphContext,
        render_context: &mut RenderContext,
        (view_target, prepass, settings_index, mode): QueryItem<Self::ViewQuery>,
        world: &World,
    ) -> Result<(), NodeRunError> {
        let drawing_pipeline = world.resource::<DrawingPipeline>();

        let pipeline_cache = world.resource::<PipelineCache>();

        let Some(pipeline) = pipeline_cache.get_render_pipeline(drawing_pipeline.pipeline_id)
        else {
            return Ok(());
        };

        let settings_uniforms = world.resource::<ComponentUniforms<DrawingSettings>>();
        let Some(settings_binding) = settings_uniforms.uniforms().binding() else {
            return Ok(());
        };

        let (Some(depth), Some(normals)) = (prepass.depth_view(), prepass.normal_view()) else {
            return Ok(());
        };
        let post_process = view_target.post_process_write();

        let bind_group = render_context.render_device().create_bind_group(
            "post_process_bind_group",
            &drawing_pipeline.layout,
            &BindGroupEntries::sequential((
                post_process.source,
                depth,
                normals,
                settings_binding.clone(),
            )),
        );

        let mut render_pass = render_context.begin_tracked_render_pass(RenderPassDescriptor {
            label: Some("post_process_pass"),
            color_attachments: &[Some(RenderPassColorAttachment {
                view: post_process.destination,
                resolve_target: None,
                ops: Operations::default(),
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
        });

        render_pass.set_render_pipeline(pipeline);
        render_pass.set_bind_group(0, &bind_group, &[settings_index.index()]);
        render_pass.draw(0..3, 0..1);
        DRAWN.store(true, Ordering::Relaxed);
        if mode.0 || pipeline_cache.waiting_pipelines().next().is_some() {
            arm_scene();
        } else {
            SCENE_PASSES.fetch_add(1, Ordering::Release);
        }

        Ok(())
    }
}

#[derive(Resource)]
struct DrawingPipeline {
    layout: BindGroupLayout,

    pipeline_id: CachedRenderPipelineId,
}

impl FromWorld for DrawingPipeline {
    fn from_world(world: &mut World) -> Self {
        let render_device = world.resource::<RenderDevice>();

        let layout = render_device.create_bind_group_layout(
            "post_process_bind_group_layout",
            &BindGroupLayoutEntries::sequential(
                ShaderStages::FRAGMENT,
                (
                    texture_2d(TextureSampleType::Float { filterable: true }),
                    texture_depth_2d(),
                    texture_2d(TextureSampleType::Float { filterable: false }),
                    uniform_buffer::<DrawingSettings>(true),
                ),
            ),
        );

        let shader = DRAWING;

        let pipeline_id =
            world
                .resource_mut::<PipelineCache>()
                .queue_render_pipeline(RenderPipelineDescriptor {
                    label: Some("drawing_pipeline".into()),
                    layout: vec![layout.clone()],
                    vertex: fullscreen_shader_vertex_state(),
                    fragment: Some(FragmentState {
                        shader,
                        shader_defs: vec![],
                        entry_point: "fragment".into(),
                        targets: vec![Some(ColorTargetState {
                            format: ViewTarget::TEXTURE_FORMAT_HDR,
                            blend: None,
                            write_mask: ColorWrites::ALL,
                        })],
                    }),
                    primitive: PrimitiveState::default(),
                    depth_stencil: None,
                    multisample: MultisampleState::default(),
                    push_constant_ranges: vec![],
                    zero_initialize_workgroup_memory: false,
                });

        Self {
            layout,

            pipeline_id,
        }
    }
}

#[derive(Component, Default, Clone, Copy, ExtractComponent, ShaderType)]
pub struct DrawingSettings {
    view_from_world: Mat4,
    projection: Vec4,
    light: Vec4,
    effects: Vec4,
    paper: Vec4,
}

use super::{Atlas, Environment, Orbit, StreetEditor};
use bevy::pbr::{CascadeShadowConfig, CascadeShadowConfigBuilder};
use bevy_egui::egui;

#[derive(Resource, Clone, serde::Serialize, serde::Deserialize)]
pub struct Studio {
    pub parallel: bool,
    ink: f32,
    occlusion: f32,
    contact: f32,
    haze: f32,
    exposure: f32,
    shadows: bool,
}

impl Default for Studio {
    fn default() -> Self {
        Self {
            parallel: false,
            ink: 0.31,
            occlusion: 0.78,
            contact: 0.36,
            haze: 0.34,
            exposure: -0.32,
            shadows: true,
        }
    }
}
impl Studio {
    pub fn controls(&mut self, ui: &mut egui::Ui, orbit: &mut Orbit, atlas: &mut Atlas) {
        if ui
            .selectable_label(!self.parallel && !orbit.top && !atlas.map(), "3D")
            .clicked()
        {
            self.parallel = false;
            orbit.top = false;
            if atlas.map() {
                atlas.locked = Some(super::Scale::District);
            }
        }
        if ui
            .selectable_label(orbit.top || atlas.map(), "Сверху")
            .clicked()
        {
            orbit.top = true;
        }
        ui.menu_button(
            if self.parallel && !orbit.top && !atlas.map() {
                "Аксо •"
            } else {
                "Аксо"
            },
            |ui| {
                for (name, angle) in [
                    ("30°", 30_f32),
                    ("45°", 45.),
                    ("60°", 60.),
                    ("Изометрия", 35.26439),
                ] {
                    if ui.button(name).clicked() {
                        self.parallel = true;
                        orbit.top = false;
                        orbit.pitch = angle.to_radians();
                        if name == "Изометрия" {
                            orbit.yaw = std::f32::consts::FRAC_PI_4;
                        }
                        if atlas.map() {
                            atlas.locked = Some(super::Scale::District);
                        }
                        ui.close_menu();
                    }
                }
            },
        );
        ui.menu_button("Рендер", |ui| {
            ui.set_min_width(245.);
            ui.add(egui::Slider::new(&mut self.ink, 0.0..=0.85).text("Контуры"));
            ui.add(egui::Slider::new(&mut self.occlusion, 0.0..=1.5).text("Фоновое затенение"));
            ui.add(egui::Slider::new(&mut self.contact, 0.0..=0.8).text("Контактные тени"));
            ui.add(egui::Slider::new(&mut self.haze, 0.0..=1.).text("Воздушная перспектива"));
            ui.add(egui::Slider::new(&mut self.exposure, -2.0..=2.).text("Экспозиция · EV"));
            ui.checkbox(&mut self.shadows, "Тени солнца");
            if ui.button("Сбросить свет и контуры").clicked() {
                *self = Self {
                    parallel: self.parallel,
                    ..default()
                };
            }
        });
    }
}

pub fn finish_view(
    studio: Res<Studio>,
    orbit: Res<Orbit>,
    atlas: Res<Atlas>,
    streets: Res<StreetEditor>,
    env: Res<Environment>,
    mut cameras: Query<
        (
            &Transform,
            &Projection,
            &mut DrawingSettings,
            &mut MapPass,
            &mut bevy::render::view::ColorGrading,
        ),
        With<Camera3d>,
    >,
    mut sun: Query<(&Transform, &mut DirectionalLight, &mut CascadeShadowConfig)>,
    mut previous: Local<Option<(u8, u32, bool)>>,
) {
    let Ok((camera, projection, mut drawing, mut mode, mut grade)) = cameras.get_single_mut()
    else {
        return;
    };
    let Ok((direction, mut light, mut cascades)) = sun.get_single_mut() else {
        return;
    };
    let quality = streets.quality;
    let parallel = matches!(projection, Projection::Orthographic(_));
    let distance = camera.translation.distance(orbit.target).max(1.);
    let scale = orbit.distance;
    let span = if parallel {
        distance + scale * 1.6 + 120.
    } else {
        scale * 3. + 80.
    };
    let bucket = (span.log2() * 4.).ceil() as u32;
    let key = (quality, bucket, parallel);
    if *previous != Some(key) {
        let far = 2_f32.powf(bucket as f32 / 4.);
        *cascades = CascadeShadowConfigBuilder {
            num_cascades: if parallel {
                1
            } else if quality == 2 {
                4
            } else {
                2
            },
            maximum_distance: far,
            first_cascade_far_bound: (far * 0.095).max(6.),
            overlap_proportion: 0.18,
            ..default()
        }
        .build();
        *previous = Some(key);
    }
    let diagram = env.visual.drawing() == super::Style::Diagram;
    let day = ((light.illuminance - 200.) / 4500.).clamp(0., 1.);
    light.shadows_enabled &= studio.shadows && !diagram && !atlas.map() && day > 0.01;
    light.shadow_depth_bias = 0.025;
    light.shadow_normal_bias = 0.65;
    grade.global.exposure = studio.exposure;
    grade.global.post_saturation = if env.visual.drawing() == super::Style::White {
        0.
    } else if env.visual.enabled {
        1.
    } else {
        1.08
    };
    let view = Mat4::from_quat(camera.rotation.inverse());
    let light_dir = view.transform_vector3(*direction.back());
    let projection = match projection {
        Projection::Perspective(p) => Vec4::new(p.near, 0., 2. * (p.fov * 0.5).tan(), distance),
        Projection::Orthographic(p) => Vec4::new(p.near, p.far, p.scale, distance),
    };
    let samples = if diagram || studio.occlusion == 0. {
        0.
    } else {
        match quality {
            2 => 16.,
            1 => 8.,
            _ => 0.,
        }
    };
    mode.0 = atlas.map();
    *drawing = DrawingSettings {
        view_from_world: view,
        projection,
        light: light_dir.extend(
            if light.shadows_enabled && env.visual.drawing() == super::Style::Architectural {
                day * studio.contact
            } else {
                0.
            },
        ),
        effects: if atlas.map() {
            Vec4::ZERO
        } else if diagram {
            Vec4::new(studio.ink, 0., 0., 0.)
        } else {
            Vec4::new(studio.ink, studio.occlusion, studio.haze * day, samples)
        },
        paper: Vec4::new(0.94, 0.95, 0.98, scale),
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clipping_clearance_preserves_detail_distance() {
        let orbit = Orbit {
            target: Vec3::new(50., 12., -70.),
            distance: 95.,
            yaw: 0.,
            pitch: 0.,
            top: false,
        };
        let direction = Vec3::new(1., 2., 3.).normalize();
        for distance in [orbit.distance, orbit.distance * 1.6 + 350.] {
            let camera = Transform::from_translation(orbit.target + direction * distance)
                .looking_at(orbit.target, Vec3::Y);
            assert!(
                orbit
                    .lod_eye(&camera)
                    .distance(orbit.target + direction * orbit.distance)
                    < 0.001
            );
        }
    }
}
