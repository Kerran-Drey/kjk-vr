//! The window as a mirror of the headset: while a headset session runs
//! (and the game asks for it, `WindowMirror`), a camera of ours draws the
//! right eye's picture into the window after the eyes are drawn. The
//! picture fills the window; what does not fit its shape is cut off, as much
//! above the way the eye looks as below it where it can. The game's own window
//! camera then needs to draw almost nothing (`vr_view` gives it a few
//! pixels in the corner, which ours draws over); its schedule still runs,
//! for the work every view reads (the traced light's probe volume).
//!
//! The eye's picture is the swapchain image itself, sampled (our copy of
//! `bevy_mod_openxr` lets its textures be bound); after the copy a pass
//! that draws nothing gives the image back to the eye's layout, which
//! OpenXR expects of a released image.

use bevy::asset::{load_internal_asset, uuid_handle};
use bevy::camera::{ManualTextureViewHandle, RenderTarget};
use bevy::core_pipeline::FullscreenShader;
use bevy::ecs::schedule::ScheduleLabel;
use bevy::prelude::*;
use bevy::render::camera::{CameraRenderGraph, ExtractedCamera};
use bevy::render::render_resource::binding_types::{sampler, texture_2d};
use bevy::render::render_resource::{
    BindGroupEntries, BindGroupLayoutDescriptor, BindGroupLayoutEntries, CachedRenderPipelineId,
    ColorTargetState, ColorWrites, FilterMode, FragmentState, LoadOp, Operations, PipelineCache,
    RenderPassColorAttachment, RenderPassDescriptor, RenderPipelineDescriptor, Sampler,
    SamplerBindingType, SamplerDescriptor, ShaderStages, StoreOp, TextureFormat, TextureSampleType,
};
use bevy::render::renderer::{RenderContext, RenderDevice, ViewQuery};
use bevy::render::texture::ManualTextureViews;
use bevy::render::view::ViewTarget;
use bevy::render::{Render, RenderApp, RenderSystems};
use bevy::shader::Shader;
use bevy_mod_openxr::{
    openxr_session_running,
    render::XR_TEXTURE_INDEX,
    resources::{OxrFrameState, OxrViews},
};

const SHADER: Handle<Shader> = uuid_handle!("5d0f7c3a-8b14-4e6f-a2c9-71e3b4d8f026");

/// The eye the window mirrors: OpenXR's second view, the right.
const EYE: u32 = 1;

/// After every eye and the panel's eyes (`order` 10).
const ORDER: isize = 20;

/// Whether the game wants the window to mirror the headset (its setting).
/// It does so only while a headset session runs (`Mirroring`).
#[derive(Resource, Debug, Clone, Copy)]
pub struct WindowMirror(pub bool);

impl Default for WindowMirror {
    fn default() -> Self {
        Self(true)
    }
}

/// Whether the window shows the headset's eye this frame: the game's
/// window camera need draw nothing of its own meanwhile.
#[derive(Resource, Debug, Clone, Copy, Default)]
pub struct Mirroring(pub bool);

/// Our camera, drawing into the window.
#[derive(Component)]
struct MirrorCamera;

/// The mirror camera's schedule: one pass, no scene.
#[derive(ScheduleLabel, Debug, Clone, PartialEq, Eq, Hash, Default)]
struct MirrorEye;

pub(crate) struct MirrorPlugin;

impl Plugin for MirrorPlugin {
    fn build(&self, app: &mut App) {
        load_internal_asset!(app, SHADER, "mirror.wesl", Shader::from_wesl);
        app.init_resource::<WindowMirror>()
            .init_resource::<Mirroring>()
            .add_systems(PostUpdate, mirror_camera);
        let Some(render_app) = app.get_sub_app_mut(RenderApp) else {
            return;
        };
        let mut schedule = Schedule::new(MirrorEye);
        schedule.set_build_settings(bevy::ecs::schedule::ScheduleBuildSettings {
            auto_insert_apply_deferred: false,
            ..default()
        });
        render_app
            .add_schedule(schedule)
            .add_systems(MirrorEye, draw)
            .add_systems(
                Render,
                report_camera.in_set(RenderSystems::PrepareBindGroups),
            );
    }
}

/// Our camera on while the game wants it and a headset session runs (made
/// the first time), off otherwise; `Mirroring` says which.
fn mirror_camera(
    mut commands: Commands,
    wanted: Res<WindowMirror>,
    (status, session): (
        Option<Res<bevy_mod_xr::session::XrState>>,
        Option<Res<bevy_mod_openxr::session::OxrSession>>,
    ),
    mut cameras: Query<&mut Camera, With<MirrorCamera>>,
    mut mirroring: ResMut<Mirroring>,
) {
    let running = openxr_session_running(status, session);
    let on = wanted.0 && running;
    if mirroring.0 != on {
        info!("vr: the window mirrors the right eye: {on}");
        mirroring.0 = on;
    }
    match cameras.single_mut() {
        Ok(mut camera) => {
            if camera.is_active != on {
                camera.is_active = on;
            }
        }
        Err(_) if on => {
            commands.spawn((
                Camera {
                    order: ORDER,
                    clear_color: ClearColorConfig::Custom(Color::BLACK),
                    ..default()
                },
                CameraRenderGraph::new(MirrorEye),
                RenderTarget::default(),
                // Bevy sizes only a camera with a projection, and draws
                // only a sized one: without it the window stayed black.
                Projection::Orthographic(OrthographicProjection::default_2d()),
                Msaa::Off,
                bevy::camera::visibility::RenderLayers::none(),
                MirrorCamera,
            ));
        }
        Err(_) => {}
    }
}

struct MirrorPipeline {
    layout: BindGroupLayoutDescriptor,
    sampler: Sampler,
    fullscreen: FullscreenShader,
}

impl MirrorPipeline {
    fn new(device: &RenderDevice, fullscreen: &FullscreenShader) -> Self {
        let layout = BindGroupLayoutDescriptor::new(
            "vr_mirror",
            &BindGroupLayoutEntries::sequential(
                ShaderStages::FRAGMENT,
                (
                    texture_2d(TextureSampleType::Float { filterable: true }),
                    sampler(SamplerBindingType::Filtering),
                ),
            ),
        );
        let sampler = device.create_sampler(&SamplerDescriptor {
            label: Some("vr_mirror"),
            mag_filter: FilterMode::Linear,
            min_filter: FilterMode::Linear,
            ..default()
        });
        Self {
            layout,
            sampler,
            fullscreen: fullscreen.clone(),
        }
    }
}

/// What the mirror's draw had this frame, logged when it changes: what a
/// black window's log needs to say why.
#[derive(Debug, Clone, PartialEq)]
struct Drew {
    eye: bool,
    frame_drawn: Option<bool>,
    format: Option<TextureFormat>,
    pipeline: String,
    window: UVec2,
    drawn: bool,
}

/// Whether our camera reached the render world with a target to draw on
/// (logged when it changes).
fn report_camera(
    cameras: Query<(&ExtractedCamera, Has<ViewTarget>)>,
    mut was: Local<Option<(usize, bool)>>,
) {
    let ours = MirrorEye.intern();
    let found: Vec<bool> = cameras
        .iter()
        .filter(|(camera, _)| camera.schedule == ours)
        .map(|(_, target)| target)
        .collect();
    let now = (found.len(), found.iter().all(|target| *target));
    if *was != Some(now) {
        info!(
            "vr: mirror camera in the render world: {} (a target to draw on: {})",
            now.0, now.1
        );
        *was = Some(now);
    }
}

/// Where a picture of `picture` pixels stands to fill a target of `target`
/// pixels: its corner (at or before the target's) and size. `ahead`: the
/// point of the picture (0 to 1 from its top left) that stands in the
/// target's middle, or as near it as leaves no edge bare.
fn filling(picture: UVec2, target: UVec2, ahead: Vec2) -> Option<(Vec2, Vec2)> {
    if picture.x == 0 || picture.y == 0 || target.x == 0 || target.y == 0 {
        return None;
    }
    let (picture, target) = (picture.as_vec2(), target.as_vec2());
    let scale = (target.x / picture.x).max(target.y / picture.y);
    let size = picture * scale;
    let corner = (target * 0.5 - size * ahead).clamp((target - size).min(Vec2::ZERO), Vec2::ZERO);
    Some((corner, size))
}

/// The point of an eye's picture (0 to 1 from its top left) straight ahead
/// of it, from the angles its view reaches (radians: left and down negative).
fn straight_ahead([left, right, up, down]: [f32; 4]) -> Vec2 {
    let [left, right, up, down] = [left, right, up, down].map(f32::tan);
    let point = Vec2::new(-left / (right - left), up / (up - down));
    if point.is_finite() {
        point.clamp(Vec2::ZERO, Vec2::ONE)
    } else {
        Vec2::splat(0.5)
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn draw(
    view: ViewQuery<(&ViewTarget, &ExtractedCamera)>,
    views: Res<ManualTextureViews>,
    (frame, looks): (Option<Res<OxrFrameState>>, Option<Res<OxrViews>>),
    fullscreen: Option<Res<FullscreenShader>>,
    cache: Res<PipelineCache>,
    (mut pipeline, mut made, mut was): (
        Local<Option<MirrorPipeline>>,
        Local<Option<(TextureFormat, CachedRenderPipelineId)>>,
        Local<Option<Drew>>,
    ),
    mut ctx: RenderContext,
) {
    let (target, camera) = view.into_inner();
    // Made on the first frame it can be: no start-up order to depend on.
    if pipeline.is_none()
        && let Some(fullscreen) = fullscreen.as_deref()
    {
        *pipeline = Some(MirrorPipeline::new(ctx.render_device(), fullscreen));
    }
    let frame_drawn = frame.as_deref().map(|frame| frame.should_render);
    let Some(out) = target.out_texture_color_attachment(Some(Color::BLACK.into())) else {
        return;
    };
    let format = target.out_texture_view_format();
    // The eye only while this frame draws it (else its image is the
    // runtime's again).
    let eye = (frame_drawn == Some(true))
        .then(|| views.get(&ManualTextureViewHandle(XR_TEXTURE_INDEX + EYE)))
        .flatten();
    let ready = pipeline
        .as_ref()
        .zip(format)
        .and_then(|(pipeline, format)| {
            let id = match *made {
                Some((was, id)) if was == format => id,
                _ => {
                    let id = cache.queue_render_pipeline(RenderPipelineDescriptor {
                        label: Some("vr_mirror".into()),
                        layout: vec![pipeline.layout.clone()],
                        vertex: pipeline.fullscreen.to_vertex_state(),
                        fragment: Some(FragmentState {
                            shader: SHADER,
                            entry_point: Some("fragment".into()),
                            targets: vec![Some(ColorTargetState {
                                format,
                                blend: None,
                                write_mask: ColorWrites::ALL,
                            })],
                            ..default()
                        }),
                        ..default()
                    });
                    *made = Some((format, id));
                    id
                }
            };
            Some((pipeline, cache.get_render_pipeline(id)?))
        });
    let pipeline_state = match (&*pipeline, *made) {
        (None, _) => "not made (no fullscreen shader yet)".to_string(),
        (Some(_), None) => "not queued (no window format)".to_string(),
        (Some(_), Some((_, id))) => format!("{:?}", cache.get_render_pipeline_state(id)),
    };
    let device = ctx.render_device().clone();
    let mut drawn = false;
    let size = camera.physical_target_size.unwrap_or(UVec2::ZERO);
    let ahead = looks
        .as_deref()
        .and_then(|looks| looks.0.get(EYE as usize))
        .map(|view| view.fov)
        .map_or(Vec2::splat(0.5), |fov| {
            straight_ahead([
                fov.angle_left,
                fov.angle_right,
                fov.angle_up,
                fov.angle_down,
            ])
        });
    let fit = eye.and_then(|eye| filling(eye.size, size, ahead));
    let mut out = out;
    if ready.is_some() && fit.is_some() {
        // Nothing of the window's camera left: the view clears the window for
        // its first camera only.
        out.ops.load = LoadOp::Clear(LinearRgba::BLACK.into());
    }
    {
        let mut pass = ctx
            .command_encoder()
            .begin_render_pass(&RenderPassDescriptor {
                label: Some("vr_mirror"),
                color_attachments: &[Some(out)],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
        if let (Some(eye), Some((pipeline, render)), Some((corner, fit))) = (eye, ready, fit) {
            let bind_group = device.create_bind_group(
                "vr_mirror",
                &cache.get_bind_group_layout(&pipeline.layout),
                &BindGroupEntries::sequential((&eye.texture_view, &pipeline.sampler)),
            );
            pass.set_viewport(corner.x, corner.y, fit.x, fit.y, 0.0, 1.0);
            pass.set_pipeline(render);
            pass.set_bind_group(0, &bind_group, &[]);
            pass.draw(0..3, 0..1);
            drawn = true;
        }
    }
    let now = Drew {
        eye: eye.is_some(),
        frame_drawn,
        format,
        pipeline: pipeline_state,
        window: camera.physical_target_size.unwrap_or(UVec2::ZERO),
        drawn,
    };
    if was.as_ref() != Some(&now) {
        info!("vr: mirror drew {now:?}");
        *was = Some(now);
    }
    // The eye's image back in the layout of a drawn colour target, as
    // OpenXR expects it released: a pass on it that keeps it as it is.
    if let Some(eye) = eye {
        ctx.command_encoder()
            .begin_render_pass(&RenderPassDescriptor {
                label: Some("vr_mirror_give_back"),
                color_attachments: &[Some(RenderPassColorAttachment {
                    view: &eye.texture_view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: Operations {
                        load: LoadOp::Load,
                        store: StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_eye_fills_the_window_whatever_its_shape() {
        let eye = UVec2::new(2444, 2940);
        for window in [(1920, 1080), (1680, 1050), (1080, 1920), (3440, 1440)] {
            let window = UVec2::from(window);
            for ahead in [
                Vec2::splat(0.5),
                Vec2::new(0.45, 0.4),
                Vec2::ZERO,
                Vec2::ONE,
            ] {
                let (corner, size) = filling(eye, window, ahead).unwrap();
                let end = corner + size;
                let bare =
                    corner.max_element() > 0.01 || (window.as_vec2() - end).max_element() > 0.01;
                assert!(!bare, "{window} {ahead}: {corner} to {end}");
                // Not stretched.
                assert!((size.x / size.y - 2444.0 / 2940.0).abs() < 1e-3);
            }
        }
        // Straight ahead is the window's middle where the picture reaches.
        let (corner, size) = filling(eye, UVec2::new(1920, 1080), Vec2::new(0.5, 0.4)).unwrap();
        assert!((corner.y + size.y * 0.4 - 540.0).abs() < 0.01);
        assert!(filling(UVec2::ZERO, UVec2::ONE, Vec2::ZERO).is_none());
    }

    #[test]
    fn straight_ahead_is_where_the_views_angles_part() {
        let even = straight_ahead([-0.8, 0.8, 0.7, -0.7]);
        assert!((even - Vec2::splat(0.5)).length() < 1e-5, "{even}");
        // More to see below than above: ahead is above the middle.
        assert!(straight_ahead([-0.8, 0.8, 0.7, -0.9]).y < 0.45);
        assert_eq!(straight_ahead([0.0; 4]), Vec2::splat(0.5));
    }
}
