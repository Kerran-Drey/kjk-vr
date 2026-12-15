//! The eyes' motion vectors from the poses they were drawn from.
//!
//! bevy_oxr places each eye twice a frame: in the main world (`PostUpdate`,
//! the pose predicted then) and again in the render world just before
//! drawing (`update_views_render_world`, a later, better prediction). Bevy
//! records a camera's previous view in the main world (`PreUpdate`, last
//! frame's main-world pose), so the motion vectors of an eye drawn from the
//! later pose carry the gap between the two predictions, every frame: a
//! temporal upscaler or TAA then reprojects its history by the wrong
//! amount, more for near things than far ones, and the world shimmers in
//! layers. Here each eye's previous view is the view it was last drawn
//! from, in the render world, so the motion vectors hold only the head's
//! real motion.

use std::collections::HashMap;

use bevy::core_pipeline::prepass::PreviousViewData;
use bevy::math::Mat4;
use bevy::prelude::*;
use bevy::render::camera::TemporalJitter;
use bevy::render::sync_world::MainEntity;
use bevy::render::view::ExtractedView;
use bevy::render::{Render, RenderApp, RenderSystems};
use bevy_mod_xr::camera::XrCamera;
use bevy_mod_xr::session::XrRenderSystems;

pub(crate) struct MotionPlugin;

impl Plugin for MotionPlugin {
    fn build(&self, app: &mut App) {
        let Some(render_app) = app.get_sub_app_mut(RenderApp) else {
            return;
        };
        let tests = EyeTests::from_env();
        if tests != EyeTests::default() {
            warn!("vr: eye tests on ({TESTS_VAR}): {tests:?}");
        }
        render_app
            .insert_resource(tests)
            .init_resource::<EarlyPoses>()
            .add_systems(
                Render,
                (
                    early_poses
                        .after(RenderSystems::ExtractCommands)
                        .before(XrRenderSystems::PreRender),
                    (keep_early_poses, drawn_views)
                        .chain()
                        .after(XrRenderSystems::PreRender)
                        .before(RenderSystems::PrepareResources),
                    no_jitter
                        .after(RenderSystems::PrepareViews)
                        .before(RenderSystems::PrepareResources),
                ),
            );
    }
}

/// The environment variable naming the eye tests to run, comma-separated:
/// `earlypose` (the eyes drawn from the main world's pose, not the late
/// one), `nojitter` (the eyes not jittered), `nomotionfix` (Bevy's own
/// previous view, not `drawn_views`'). For finding what makes the eyes
/// shimmer under an upscaler; none in play.
const TESTS_VAR: &str = "KJK_VR_EYE_TEST";

/// The eye tests asked for (`TESTS_VAR`).
#[derive(Resource, Debug, Default, Clone, Copy, PartialEq, Eq)]
struct EyeTests {
    early_pose: bool,
    no_jitter: bool,
    no_motion_fix: bool,
}

impl EyeTests {
    fn from_env() -> EyeTests {
        EyeTests::parse(&std::env::var(TESTS_VAR).unwrap_or_else(|_| String::new()))
    }

    fn parse(text: &str) -> EyeTests {
        let has = |name: &str| {
            text.split(',')
                .any(|word| word.trim().eq_ignore_ascii_case(name))
        };
        EyeTests {
            early_pose: has("earlypose"),
            no_jitter: has("nojitter"),
            no_motion_fix: has("nomotionfix"),
        }
    }
}

/// Each eye's pose from the main world, before bevy_oxr's late one
/// (`earlypose`).
#[derive(Resource, Default)]
struct EarlyPoses(HashMap<u32, GlobalTransform>);

fn early_poses(
    tests: Res<EyeTests>,
    eyes: Query<(&XrCamera, &ExtractedView)>,
    mut poses: ResMut<EarlyPoses>,
) {
    if !tests.early_pose {
        return;
    }
    for (eye, view) in &eyes {
        poses.0.insert(eye.0, view.world_from_view);
    }
}

/// Under `earlypose` the eyes draw from the main world's pose.
fn keep_early_poses(
    tests: Res<EyeTests>,
    mut eyes: Query<(&XrCamera, &mut ExtractedView)>,
    poses: Res<EarlyPoses>,
) {
    if !tests.early_pose {
        return;
    }
    for (eye, mut view) in &mut eyes {
        if let Some(early) = poses.0.get(&eye.0) {
            view.world_from_view = *early;
        }
    }
}

/// Under `nojitter` the eyes draw unjittered, and their upscaler is told so.
fn no_jitter(tests: Res<EyeTests>, mut eyes: Query<&mut TemporalJitter, With<XrCamera>>) {
    if !tests.no_jitter {
        return;
    }
    for mut jitter in &mut eyes {
        if jitter.offset != Vec2::ZERO {
            jitter.offset = Vec2::ZERO;
        }
    }
}

/// The previous view of a view drawn as `view`: what the next frame's
/// motion vectors start from (unjittered: Bevy jitters it after).
fn previous_of(world_from_view: &GlobalTransform, clip_from_view: Mat4) -> PreviousViewData {
    let world_from_view = world_from_view.affine();
    let view_from_world = Mat4::from(world_from_view.inverse());
    let view_from_clip = clip_from_view.inverse();
    PreviousViewData {
        view_from_world,
        clip_from_world: clip_from_view * view_from_world,
        unjittered_clip_from_world: clip_from_view * view_from_world,
        clip_from_view,
        world_from_clip: Mat4::from(world_from_view) * view_from_clip,
        view_from_clip,
    }
}

/// Each eye's previous view becomes the view it was last drawn from, and
/// this frame's is kept for the next.
fn drawn_views(
    tests: Res<EyeTests>,
    mut eyes: Query<
        (
            Entity,
            &MainEntity,
            &ExtractedView,
            Option<&mut PreviousViewData>,
        ),
        With<XrCamera>,
    >,
    mut drawn: Local<HashMap<MainEntity, PreviousViewData>>,
    mut commands: Commands,
) {
    // Kept by camera, not by eye: each eye has two cameras (its world and
    // its panel over it, `vr_view`'s `PanelEye`) at the same pose, and one
    // must never take the other's view of this frame as its last.
    for (entity, main, view, previous) in &mut eyes {
        let now = previous_of(&view.world_from_view, view.clip_from_view);
        if !tests.no_motion_fix {
            match (previous, drawn.get(main).cloned()) {
                (Some(mut previous), Some(last)) => *previous = last,
                // No previous view at all: Bevy would take this frame's as
                // the previous one, and the head's motion would be lost.
                (None, Some(last)) => {
                    commands.entity(entity).insert(last);
                }
                _ => {}
            }
        }
        drawn.insert(*main, now);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_eye_tests_read_from_a_comma_list() {
        assert_eq!(EyeTests::parse(""), EyeTests::default());
        let tests = EyeTests::parse("nojitter, EarlyPose");
        assert!(tests.no_jitter && tests.early_pose && !tests.no_motion_fix);
        assert!(EyeTests::parse("nomotionfix").no_motion_fix);
    }

    #[test]
    fn a_views_previous_is_where_it_was_drawn_from() {
        let world_from_view = Transform::from_xyz(1.0, 1.6, -2.0)
            .with_rotation(Quat::from_rotation_y(0.4))
            .to_matrix();
        // An infinite reversed-Z projection, as the eyes' (near 0.05).
        let clip_from_view = Mat4::from_cols_array(&[
            1.2, 0.0, 0.0, 0.0, //
            0.0, 1.6, 0.0, 0.0, //
            0.1, -0.05, 0.0, -1.0, //
            0.0, 0.0, 0.05, 0.0,
        ]);
        let previous = previous_of(&GlobalTransform::from(world_from_view), clip_from_view);
        let point = Vec3::new(0.3, 1.2, -5.0);
        let by_view =
            clip_from_view.project_point3(world_from_view.inverse().transform_point3(point));
        let by_previous = previous.clip_from_world.project_point3(point);
        assert!(
            by_view.abs_diff_eq(by_previous, 1e-5),
            "{by_view} {by_previous}"
        );
        assert!(
            (previous.world_from_clip * previous.clip_from_world).abs_diff_eq(Mat4::IDENTITY, 1e-4)
        );
    }
}
