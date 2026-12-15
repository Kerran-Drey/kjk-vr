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
        render_app.add_systems(
            Render,
            drawn_views
                .after(XrRenderSystems::PreRender)
                .before(RenderSystems::PrepareResources),
        );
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
    mut eyes: Query<(&XrCamera, &ExtractedView, Option<&mut PreviousViewData>)>,
    mut drawn: Local<HashMap<u32, PreviousViewData>>,
) {
    for (eye, view, previous) in &mut eyes {
        if let (Some(mut previous), Some(last)) = (previous, drawn.get(&eye.0)) {
            *previous = last.clone();
        }
        drawn.insert(
            eye.0,
            previous_of(&view.world_from_view, view.clip_from_view),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
