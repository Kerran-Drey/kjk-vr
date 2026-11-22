//! The headset in play (`vr` feature).
//!
//! The play space stands at the scene camera, which in first person (F1)
//! is the player's eyes (in third person the headset floats at the chase
//! camera). It faces where the character faces whenever the camera cuts
//! (a load, an area's start, F1) or the right stick is clicked, and
//! otherwise turns only by the right stick's snap turn (`vr::PlaySpace`).
//!
//! The rooms' occlusion queries are off in a VR build (`room_queries`):
//! they are made from the window's camera, which the headset looks past.
//!
//! The head leads the character: what the headset turns each frame comes
//! into `Actions` as a pad's right stick would (`Actions::turn`), so the
//! view, and with it where the keys and the left stick walk, follows the
//! head. The left stick is the pad's left stick (`Actions::stick`).
//!
//! The headset's own views are not scene cameras (`SceneCamera` leaves
//! `XrCamera` out), so every view that reads "the" camera keeps reading the
//! window's.

use bevy::prelude::*;

use crate::lifecycle_view::SceneCamera;
use crate::pad::Actions;

pub struct VrViewPlugin;

impl Plugin for VrViewPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(vr::VrPlugin)
            .add_systems(
                PreUpdate,
                into_actions
                    .in_set(crate::pad::Sampled)
                    .after(crate::pad::sample)
                    .after(vr::Turned),
            )
            .add_systems(
                PostUpdate,
                anchor_to_camera
                    .before(vr::FollowAnchor)
                    .before(TransformSystems::Propagate),
            );
    }
}

/// The head's turn and the left stick, as a pad's sticks: added to the
/// pad's, the left only while the pad's own rests.
fn into_actions(turn: Res<vr::HeadTurn>, sticks: Res<vr::VrSticks>, mut actions: ResMut<Actions>) {
    actions.turn += turn.0;
    if actions.stick == Vec2::ZERO {
        actions.stick = sticks.left;
    }
}

fn anchor_to_camera(cameras: Query<&Transform, SceneCamera>, mut anchor: ResMut<vr::VrAnchor>) {
    let Ok(camera) = cameras.single() else {
        anchor.present = false;
        return;
    };
    anchor.present = true;
    anchor.eye = camera.translation;
    anchor.forward = *camera.forward();
}
