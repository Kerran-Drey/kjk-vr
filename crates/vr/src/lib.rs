//! VR through OpenXR (`bevy_mod_openxr`): the headset's two views and the
//! tracked controllers hang under one origin, which follows an anchor the
//! game sets each frame (`VrAnchor`).
//!
//! The world is kjk's: Z up, metres. OpenXR's is Y up, so the origin is
//! turned to put the headset's up on Z and its forward on the anchor's
//! facing across the ground. Only the anchor's yaw is taken: pitch from the
//! mouse or stick would tilt the world under the player's head.
//!
//! With no OpenXR runtime (or no headset), `with_xr` logs the failure and
//! the game renders to its window as before.

use bevy::app::PluginGroupBuilder;
use bevy::prelude::*;
use bevy_mod_openxr::{add_xr_plugins, reference_space::OxrReferenceSpacePlugin};
use bevy_mod_xr::session::XrTrackingRoot;

pub use bevy_mod_xr::camera::XrCamera;

/// `plugins` (the game's `DefaultPlugins`, window and log already set) with
/// OpenXR's in place of the render plugin. The reference space is `LOCAL`:
/// its origin is the headset where it was when the session began (or last
/// recentred), so the anchor is where the player's eyes are.
pub fn with_xr<G: PluginGroup>(plugins: G) -> PluginGroupBuilder {
    add_xr_plugins(plugins).set(OxrReferenceSpacePlugin {
        default_primary_ref_space: openxr::ReferenceSpaceType::LOCAL,
    })
}

/// Where the headset's origin goes: the eye, and the direction faced (only
/// its part across the ground counts).
#[derive(Resource, Debug, Clone, Copy)]
pub struct VrAnchor {
    pub eye: Vec3,
    pub forward: Vec3,
}

impl Default for VrAnchor {
    fn default() -> Self {
        Self {
            eye: Vec3::ZERO,
            forward: Vec3::Y,
        }
    }
}

/// Write `VrAnchor` before this set; it places the origin, in `PostUpdate`
/// before transforms propagate.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct FollowAnchor;

pub struct VrPlugin;

impl Plugin for VrPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<VrAnchor>().add_systems(
            PostUpdate,
            follow_anchor
                .in_set(FollowAnchor)
                .before(TransformSystems::Propagate),
        );
    }
}

/// The origin's place for `anchor`: at the eye, its -Z (OpenXR's forward)
/// along the facing across the ground, its +Y (OpenXR's up) on +Z.
pub fn origin(anchor: &VrAnchor) -> Transform {
    let across = Vec3::new(anchor.forward.x, anchor.forward.y, 0.0);
    let forward = across.try_normalize().unwrap_or(Vec3::Y);
    Transform::from_translation(anchor.eye).looking_to(forward, Vec3::Z)
}

fn follow_anchor(anchor: Res<VrAnchor>, mut roots: Query<&mut Transform, With<XrTrackingRoot>>) {
    let place = origin(&anchor);
    for mut root in &mut roots {
        *root = place;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn headset_up_is_world_up_and_forward_follows_the_anchor() {
        let anchor = VrAnchor {
            eye: Vec3::new(1.0, 2.0, 1.6),
            // Looking down and along +X: only the +X counts.
            forward: Vec3::new(1.0, 0.0, -0.5),
        };
        let place = origin(&anchor);
        assert_eq!(place.translation, anchor.eye);
        assert!((place.rotation * Vec3::Y).abs_diff_eq(Vec3::Z, 1e-6));
        assert!((place.rotation * Vec3::NEG_Z).abs_diff_eq(Vec3::X, 1e-6));
    }

    #[test]
    fn straight_down_keeps_a_facing() {
        let place = origin(&VrAnchor {
            eye: Vec3::ZERO,
            forward: Vec3::NEG_Z,
        });
        assert!(place.rotation.is_finite());
        assert!((place.rotation * Vec3::Y).abs_diff_eq(Vec3::Z, 1e-6));
    }
}
