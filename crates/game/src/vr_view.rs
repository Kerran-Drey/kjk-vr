//! The headset follows the scene camera (`vr` feature): its origin sits
//! where the window's camera is, turned as that camera faces across the
//! ground. In first person (F1) that is the player's eyes; in third person
//! the headset floats at the chase camera.
//!
//! The headset's own views are not scene cameras (`SceneCamera` leaves
//! `XrCamera` out), so every view that reads "the" camera keeps reading the
//! window's.

use bevy::prelude::*;

use crate::lifecycle_view::SceneCamera;

pub struct VrViewPlugin;

impl Plugin for VrViewPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(vr::VrPlugin).add_systems(
            PostUpdate,
            anchor_to_camera
                .before(vr::FollowAnchor)
                .before(TransformSystems::Propagate),
        );
    }
}

fn anchor_to_camera(cameras: Query<&Transform, SceneCamera>, mut anchor: ResMut<vr::VrAnchor>) {
    let Ok(camera) = cameras.single() else {
        return;
    };
    anchor.eye = camera.translation;
    anchor.forward = *camera.forward();
}
