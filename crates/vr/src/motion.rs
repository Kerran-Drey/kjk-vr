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
            .init_resource::<PoseGap>()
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

/// Each eye's pose from the main world, before bevy_oxr's late one, and
/// how far apart the two were (logged now and then).
#[derive(Resource, Default)]
struct PoseGap {
    early: HashMap<u32, GlobalTransform>,
    frames: u32,
    largest_mm: f32,
    largest_deg: f32,
    sum_mm: f32,
    moved_mm: f32,
    last: Option<Vec3>,
}

/// How many frames between two `PoseGap` lines in the log.
const GAP_FRAMES: u32 = 360;

fn early_poses(eyes: Query<(&XrCamera, &ExtractedView)>, mut gap: ResMut<PoseGap>) {
    for (eye, view) in &eyes {
        gap.early.insert(eye.0, view.world_from_view);
    }
}

/// Measures the late pose against the early one (eye 0), and under
/// `earlypose` draws the eyes from the early one.
fn keep_early_poses(
    tests: Res<EyeTests>,
    mut eyes: Query<(&XrCamera, &mut ExtractedView)>,
    mut gap: ResMut<PoseGap>,
) {
    let mut measured = false;
    for (eye, mut view) in &mut eyes {
        let Some(early) = gap.early.get(&eye.0).copied() else {
            continue;
        };
        if eye.0 == 0 && !measured {
            measured = true;
            let late = view.world_from_view;
            let mm = early.translation().distance(late.translation()) * 1000.0;
            let deg = early.rotation().angle_between(late.rotation()).to_degrees();
            let at = late.translation();
            let moved = gap.last.map_or(0.0, |last| last.distance(at) * 1000.0);
            gap.last = Some(at);
            gap.frames += 1;
            gap.largest_mm = gap.largest_mm.max(mm);
            gap.largest_deg = gap.largest_deg.max(deg);
            gap.sum_mm += mm;
            gap.moved_mm += moved;
            if gap.frames >= GAP_FRAMES {
                info!(
                    "vr: eye pose, late against early over {} frames: mean {:.2} mm, largest {:.2} mm and {:.3} deg; the eye moved {:.2} mm a frame on average (world units x 1000)",
                    gap.frames,
                    gap.sum_mm / gap.frames as f32,
                    gap.largest_mm,
                    gap.largest_deg,
                    gap.moved_mm / gap.frames as f32,
                );
                let early = std::mem::take(&mut gap.early);
                *gap = PoseGap {
                    early,
                    last: gap.last,
                    ..default()
                };
            }
        }
        if tests.early_pose {
            view.world_from_view = early;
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
    mut eyes: Query<(
        Entity,
        &MainEntity,
        &XrCamera,
        &ExtractedView,
        Option<&mut PreviousViewData>,
    )>,
    mut drawn: Local<HashMap<MainEntity, PreviousViewData>>,
    mut seen: Local<HashMap<MainEntity, Seen>>,
    mut commands: Commands,
) {
    // Kept by camera, not by eye: each eye has two cameras (its world and
    // its panel over it, `vr_view`'s `PanelEye`) at the same pose, and one
    // must never take the other's view of this frame as its last.
    for (entity, main, eye, view, previous) in &mut eyes {
        let now = previous_of(&view.world_from_view, view.clip_from_view);
        let had = previous.is_some();
        let from = if tests.no_motion_fix {
            previous.as_deref().cloned()
        } else {
            let last = drawn.get(main).cloned();
            match (previous, last.clone()) {
                (Some(mut previous), Some(last)) => *previous = last,
                // No previous view at all: Bevy would take this frame's as
                // the previous one, and the head's motion would be lost.
                (None, Some(last)) => {
                    commands.entity(entity).insert(last);
                }
                _ => {}
            }
            last
        };
        if eye.0 == 0 {
            seen.entry(*main)
                .or_default()
                .step(main, had, from.as_ref(), &now);
        }
        drawn.insert(*main, now);
    }
}

/// What `drawn_views` found, logged every `GAP_FRAMES`: how often the eye
/// had a previous view from Bevy, and how far the previous view it is
/// drawn with is from the view it is drawn from.
#[derive(Default)]
struct Seen {
    frames: u32,
    had: u32,
    mm: f32,
    deg: f32,
}

impl Seen {
    fn step(
        &mut self,
        camera: &MainEntity,
        had: bool,
        from: Option<&PreviousViewData>,
        now: &PreviousViewData,
    ) {
        self.frames += 1;
        self.had += u32::from(had);
        if let Some(from) = from {
            let world_from =
                |data: &PreviousViewData| Transform::from_matrix(data.view_from_world.inverse());
            let (a, b) = (world_from(from), world_from(now));
            self.mm += a.translation.distance(b.translation) * 1000.0;
            self.deg += a.rotation.angle_between(b.rotation).to_degrees();
        }
        if self.frames >= GAP_FRAMES {
            info!(
                "vr: eye 0's camera {:?}, motion over {} frames: Bevy's previous view there {} times; the previous view drawn with is {:.2} mm and {:.3} deg from the frame's on average",
                camera.id(),
                self.frames,
                self.had,
                self.mm / self.frames as f32,
                self.deg / self.frames as f32,
            );
            *self = Seen::default();
        }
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
