//! VR through OpenXR (`bevy_mod_openxr`): the headset's two views and the
//! tracked controllers hang under one origin, which follows an anchor the
//! game sets each frame (`VrAnchor`).
//!
//! The anchor is in Bevy's space, where the game draws: Y up, metres (the
//! game's own Z-up space is turned into it by `scene::game_to_bevy`).
//! OpenXR is Y up too, so the origin only turns about Y, to put the
//! headset's forward on the anchor's facing across the ground. The anchor's
//! pitch and roll are dropped: pitch from the mouse or stick would tilt the
//! world under the player's head.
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

/// Where the headset's origin goes, in Bevy's space: the eye, and the
/// direction faced (only its part across the ground counts).
#[derive(Resource, Debug, Clone, Copy)]
pub struct VrAnchor {
    pub eye: Vec3,
    pub forward: Vec3,
}

impl Default for VrAnchor {
    fn default() -> Self {
        Self {
            eye: Vec3::ZERO,
            forward: Vec3::NEG_Z,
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
/// along the facing across the ground, its +Y (OpenXR's up) on +Y.
pub fn origin(anchor: &VrAnchor) -> Transform {
    let across = Vec3::new(anchor.forward.x, 0.0, anchor.forward.z);
    let forward = across.try_normalize().unwrap_or(Vec3::NEG_Z);
    Transform::from_translation(anchor.eye).looking_to(forward, Vec3::Y)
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
    fn headset_up_stays_up_and_forward_follows_the_anchor() {
        let anchor = VrAnchor {
            eye: Vec3::new(1.0, 1.6, 2.0),
            // Looking down and along +X: only the +X counts.
            forward: Vec3::new(1.0, -0.5, 0.0),
        };
        let place = origin(&anchor);
        assert_eq!(place.translation, anchor.eye);
        assert!((place.rotation * Vec3::Y).abs_diff_eq(Vec3::Y, 1e-6));
        assert!((place.rotation * Vec3::NEG_Z).abs_diff_eq(Vec3::X, 1e-6));
    }

    #[test]
    fn straight_down_keeps_a_facing() {
        let place = origin(&VrAnchor {
            eye: Vec3::ZERO,
            forward: Vec3::NEG_Y,
        });
        assert!(place.rotation.is_finite());
        assert!((place.rotation * Vec3::Y).abs_diff_eq(Vec3::Y, 1e-6));
    }
}
