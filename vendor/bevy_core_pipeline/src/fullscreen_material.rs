//! This is mostly a pluginified version of the `custom_post_processing` example
//!
//! The plugin will create a new system that runs a fullscreen triangle.
//!
//! Users need to use the [`FullscreenMaterial`] trait to define the parameters like ordering.

use core::any::type_name;
use core::marker::PhantomData;

use crate::{
    schedule::Core3d, tonemapping::tonemapping, upscaling::OutputWrittenByPostProcess,
    Core3dSystems, FullscreenShader,
};
use bevy_camera::{CameraOutputMode, ClearColor, ClearColorConfig, CompositingSpace};
use bevy_app::{App, Plugin};
use bevy_asset::AssetServer;
use bevy_ecs::{
    component::Component,
    entity::Entity,
    error::BevyError,
    query::{Has, With},
    resource::Resource,
    schedule::{IntoScheduleConfigs, ScheduleConfigs, ScheduleLabel},
    system::{BoxedSystem, Commands, Local, Query, Res, ResMut},
};
use bevy_render::{
    camera::ExtractedCamera,
    diagnostic::RecordDiagnostics,
    extract_component::{
        ComponentUniforms, DynamicUniformIndex, ExtractComponent, ExtractComponentPlugin,
        UniformComponentPlugin,
    },
    render_resource::{
        binding_types::{sampler, texture_2d, uniform_buffer},
        encase::internal::WriteInto,
        BindGroupEntries, BindGroupLayoutDescriptor, BindGroupLayoutEntries,
        CachedRenderPipelineId, Canonical, ColorTargetState, ColorWrites, FragmentState,
        Operations, PipelineCache, RenderPassColorAttachment, RenderPassDescriptor, RenderPipeline,
        RenderPipelineDescriptor, Sampler, SamplerBindingType, SamplerDescriptor, ShaderStages,
        ShaderType, Specializer, SpecializerKey, TextureFormat, TextureSampleType, TextureView,
        Variants,
    },
    renderer::{RenderContext, RenderDevice, ViewQuery},
    view::{
        ExtractedView, PostProcessBindGroupCache, PostProcessBindGroupCacheBuilder,
        ResolvedCompositingSpace, ViewTarget,
    },
    Render, RenderApp, RenderStartup, RenderSystems,
};
use bevy_shader::ShaderRef;
use bevy_utils::default;

#[derive(Default)]
pub struct FullscreenMaterialPlugin<T: FullscreenMaterial> {
    _marker: PhantomData<T>,
}

impl<T: FullscreenMaterial> Plugin for FullscreenMaterialPlugin<T> {
    fn build(&self, app: &mut App) {
        app.add_plugins((
            ExtractComponentPlugin::<T>::default(),
            UniformComponentPlugin::<T>::default(),
        ));

        let Some(render_app) = app.get_sub_app_mut(RenderApp) else {
            return;
        };

        render_app
            .add_systems(RenderStartup, init_pipeline::<T>)
            .add_systems(
                Render,
                (
                    prepare_fullscreen_material_pipelines::<T>.in_set(RenderSystems::Prepare),
                    prepare_bind_groups::<T>.in_set(RenderSystems::PrepareBindGroups),
                ),
            );

        let system = T::schedule_configs(fullscreen_material_system::<T>.into_configs());
        render_app.add_systems(T::schedule(), system);
    }
}

/// A trait to define a material that will render to the entire screen using a fullscreen triangle.
pub trait FullscreenMaterial:
    Component + ExtractComponent<RenderApp> + Clone + Copy + ShaderType + WriteInto + Default
{
    /// The shader that will run on the entire screen using a fullscreen triangle.
    fn fragment_shader() -> ShaderRef;

    /// The schedule this effect runs in.
    ///
    /// Defaults to [`Core3d`] for 3D post-processing effects.
    fn schedule() -> impl ScheduleLabel + Clone {
        Core3d
    }

    /// Configures this effect's system set and system order.
    ///
    /// By default it's in [`Core3dSystems::PostProcess`] and before [`tonemapping`].
    fn schedule_configs(system: ScheduleConfigs<BoxedSystem>) -> ScheduleConfigs<BoxedSystem> {
        system
            .in_set(Core3dSystems::PostProcess)
            .before(tonemapping)
    }

    fn writes_output() -> bool {
        false
    }
}

pub static WRITE_OUTPUT_DIRECTLY: core::sync::atomic::AtomicBool =
    core::sync::atomic::AtomicBool::new(true);

fn direct_output_format(
    target: &ViewTarget,
    camera: &ExtractedCamera,
    space: Option<&ResolvedCompositingSpace>,
) -> Option<TextureFormat> {
    let writes_alone = matches!(
        camera.output_mode,
        CameraOutputMode::Write {
            blend_state: None,
            ..
        }
    ) && camera.sorted_camera_index_for_target == 0
        && camera.viewport.is_none()
        && camera.physical_viewport_size == camera.physical_target_size;
    let linear = matches!(
        ResolvedCompositingSpace::space(space),
        None | Some(CompositingSpace::Linear)
    );
    let enabled = WRITE_OUTPUT_DIRECTLY.load(core::sync::atomic::Ordering::Relaxed);
    if writes_alone && linear && enabled {
        target.out_texture_view_format()
    } else {
        None
    }
}

#[derive(Resource)]
pub struct FullscreenMaterialPipeline<T: FullscreenMaterial> {
    layout: BindGroupLayoutDescriptor,
    sampler: Sampler,
    variants: Variants<RenderPipeline, FullscreenMaterialPipelineSpecializer>,
    _marker: PhantomData<T>,
}

struct FullscreenMaterialPipelineSpecializer;

#[derive(PartialEq, Eq, Hash, Clone, Copy, SpecializerKey)]
struct FullscreenMaterialPipelineKey {
    target_format: TextureFormat,
}

impl Specializer<RenderPipeline> for FullscreenMaterialPipelineSpecializer {
    type Key = FullscreenMaterialPipelineKey;

    fn specialize(
        &self,
        key: Self::Key,
        descriptor: &mut RenderPipelineDescriptor,
    ) -> Result<Canonical<Self::Key>, BevyError> {
        let fragment = descriptor.fragment_mut()?;
        let color_target_state = ColorTargetState {
            format: key.target_format,
            blend: None,
            write_mask: ColorWrites::ALL,
        };
        fragment.set_target(0, color_target_state);
        Ok(key)
    }
}

fn init_pipeline<T: FullscreenMaterial>(
    mut commands: Commands,
    render_device: Res<RenderDevice>,
    asset_server: Res<AssetServer>,
    fullscreen_shader: Res<FullscreenShader>,
) {
    let layout = BindGroupLayoutDescriptor::new(
        "fullscreen_material_bind_group_layout",
        &BindGroupLayoutEntries::sequential(
            ShaderStages::FRAGMENT,
            (
                texture_2d(TextureSampleType::Float { filterable: true }),
                sampler(SamplerBindingType::Filtering),
                uniform_buffer::<T>(true),
            ),
        ),
    );
    let sampler = render_device.create_sampler(&SamplerDescriptor::default());
    let shader = match T::fragment_shader() {
        ShaderRef::Default => {
            unimplemented!(
                "FullscreenMaterial::fragment_shader() must not return ShaderRef::Default"
            )
        }
        ShaderRef::Handle(handle) => handle,
        ShaderRef::Path(path) => asset_server.load(path),
    };

    let vertex_state = fullscreen_shader.to_vertex_state();
    let desc = RenderPipelineDescriptor {
        label: Some(format!("fullscreen_material_pipeline<{}>", type_name::<T>()).into()),
        layout: vec![layout.clone()],
        vertex: vertex_state,
        fragment: Some(FragmentState {
            shader,
            targets: vec![Some(ColorTargetState {
                format: TextureFormat::Rgba8UnormSrgb,
                blend: None,
                write_mask: ColorWrites::ALL,
            })],
            ..default()
        }),
        ..default()
    };

    commands.insert_resource(FullscreenMaterialPipeline::<T> {
        layout,
        sampler,
        variants: Variants::new(FullscreenMaterialPipelineSpecializer, desc),
        _marker: PhantomData,
    });
}

#[derive(Component)]
pub struct FullscreenMaterialPipelineId<T: FullscreenMaterial>(
    pub CachedRenderPipelineId,
    PhantomData<T>,
);

fn prepare_fullscreen_material_pipelines<T: FullscreenMaterial>(
    mut commands: Commands,
    pipeline_cache: Res<PipelineCache>,
    mut pipeline: ResMut<FullscreenMaterialPipeline<T>>,
    views: Query<(
        Entity,
        &ExtractedView,
        &ExtractedCamera,
        Option<&ViewTarget>,
        Option<&ResolvedCompositingSpace>,
        Option<&T>,
    )>,
) -> Result<(), BevyError> {
    for (entity, view, camera, target, space, material) in &views {
        if material.is_none() {
            commands
                .entity(entity)
                .remove::<(FullscreenMaterialPipelineId<T>, OutputWrittenByPostProcess)>();
            continue;
        }

        let direct_format = target
            .filter(|_| T::writes_output())
            .and_then(|target| direct_output_format(target, camera, space));
        let direct_id = match direct_format {
            Some(target_format) => Some(
                pipeline
                    .variants
                    .specialize(&pipeline_cache, FullscreenMaterialPipelineKey { target_format })?,
            ),
            None => None,
        };
        let ready_direct_id =
            direct_id.filter(|id| pipeline_cache.get_render_pipeline(*id).is_some());

        let pipeline_id = match ready_direct_id {
            Some(id) => id,
            None => pipeline.variants.specialize(
                &pipeline_cache,
                FullscreenMaterialPipelineKey {
                    target_format: view.target_format,
                },
            )?,
        };

        let mut entity_commands = commands.entity(entity);
        entity_commands.insert(FullscreenMaterialPipelineId::<T>(pipeline_id, PhantomData));
        if ready_direct_id.is_some() {
            entity_commands.insert(OutputWrittenByPostProcess);
        } else {
            entity_commands.remove::<OutputWrittenByPostProcess>();
        }
    }

    Ok(())
}

/// Holds the bind groups for both main textures
///
/// We can't know ahead of time which one is the source or destination so we create a bind group
/// for both
#[derive(Component)]
pub struct FullscreenMaterialBindGroup<T: FullscreenMaterial> {
    cache: PostProcessBindGroupCache,
    // This is in case someone wants multiple `FullscreenMaterial` per camera
    _marker: PhantomData<T>,
}

/// Prepare the bind groups for both main textures for all views that have a [`FullscreenMaterial`]
fn prepare_bind_groups<T: FullscreenMaterial>(
    mut commands: Commands,
    mut view: Query<(
        Entity,
        &ViewTarget,
        Option<&mut FullscreenMaterialBindGroup<T>>,
        Option<&T>,
    )>,
    fullscreen_pipeline: Option<Res<FullscreenMaterialPipeline<T>>>,
    pipeline_cache: Res<PipelineCache>,
    data_uniforms: Res<ComponentUniforms<T>>,
    render_device: Res<RenderDevice>,
) {
    let Some(fullscreen_pipeline) = fullscreen_pipeline else {
        return;
    };
    let Some(settings_binding) = data_uniforms.uniforms().binding() else {
        return;
    };

    for (entity, view_target, mut maybe_bind_groups, material) in &mut view {
        if material.is_none() {
            commands
                .entity(entity)
                .remove::<FullscreenMaterialBindGroup<T>>();
            continue;
        }

        let builder = PostProcessBindGroupCacheBuilder::new(|texture: &TextureView| {
            (
                texture.id(),
                render_device.create_bind_group(
                    "fullscreen_material_bind_group",
                    &pipeline_cache.get_bind_group_layout(&fullscreen_pipeline.layout),
                    &BindGroupEntries::sequential((
                        texture,
                        &fullscreen_pipeline.sampler,
                        settings_binding.clone(),
                    )),
                ),
            )
        });

        if let Some(bind_groups) = &mut maybe_bind_groups {
            if bind_groups.cache.should_update(view_target) {
                bind_groups.cache.update(view_target, builder);
            }
        } else {
            commands.entity(entity).insert(FullscreenMaterialBindGroup {
                cache: builder.generate_bind_groups(view_target),
                _marker: PhantomData::<T>,
            });
        }
    }
}

pub fn fullscreen_material_system<T: FullscreenMaterial>(
    view: ViewQuery<(
        &ViewTarget,
        &DynamicUniformIndex<T>,
        &FullscreenMaterialBindGroup<T>,
        &FullscreenMaterialPipelineId<T>,
        Option<&ExtractedCamera>,
        Has<OutputWrittenByPostProcess>,
    )>,
    pipeline_cache: Res<PipelineCache>,
    clear_color_global: Res<ClearColor>,
    mut ctx: RenderContext,
    mut pass_label: Local<String>,
) {
    let (view_target, settings_index, bind_groups, pipeline_id, camera, writes_output) =
        view.into_inner();

    let Some(pipeline) = pipeline_cache.get_render_pipeline(pipeline_id.0) else {
        return;
    };

    let (source, attachment) = if writes_output {
        let clear_color = match camera.map(|camera| camera.output_mode) {
            Some(CameraOutputMode::Write { clear_color, .. }) => {
                clear_color_of(clear_color, &clear_color_global)
            }
            Some(CameraOutputMode::Skip) => return,
            None => clear_color_of(ClearColorConfig::Default, &clear_color_global),
        };
        let Some(attachment) = view_target.out_texture_color_attachment(clear_color) else {
            return;
        };
        (view_target.main_texture_view(), attachment)
    } else {
        let post_process = view_target.post_process_write();
        (
            post_process.source,
            RenderPassColorAttachment {
                view: post_process.destination,
                depth_slice: None,
                resolve_target: None,
                ops: Operations::default(),
            },
        )
    };

    let bind_group = bind_groups.cache.get_current_bind_group(source);

    if pass_label.is_empty() {
        *pass_label = format!("fullscreen_material_pass<{}>", type_name::<T>());
    }
    let pass_descriptor = RenderPassDescriptor {
        label: Some(&pass_label),
        color_attachments: &[Some(attachment)],
        depth_stencil_attachment: None,
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    };

    {
        let diagnostics = ctx.diagnostic_recorder();
        let diagnostics = diagnostics.as_deref();

        let mut render_pass = ctx.command_encoder().begin_render_pass(&pass_descriptor);
        let pass_span = diagnostics.pass_span(&mut render_pass, pass_label.clone());

        render_pass.set_pipeline(pipeline);
        render_pass.set_bind_group(0, bind_group, &[settings_index.index()]);
        render_pass.draw(0..3, 0..1);
        pass_span.end(&mut render_pass);
    }
}

fn clear_color_of(
    config: ClearColorConfig,
    global: &ClearColor,
) -> Option<bevy_color::LinearRgba> {
    match config {
        ClearColorConfig::Default => Some(global.0.into()),
        ClearColorConfig::Custom(color) => Some(color.into()),
        ClearColorConfig::None => None,
    }
}
