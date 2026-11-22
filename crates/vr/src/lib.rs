//! VR through OpenXR (`bevy_mod_openxr`): the headset's two views and the
//! tracked controllers hang under one origin, the play space, which stands
//! at an anchor the game sets each frame (`VrAnchor`, the player's eyes)
//! and is turned only by the player: a snap turn on the right stick.
//!
//! The head leads the body: what the headset turns each frame (and each
//! snap turn) is handed to the game as a turn of the view (`HeadTurn`),
//! as the mouse's would be, so the player walks where they look. The
//! play space's facing is set from the anchor's (`PlaySpace::aligned`
//! false), so the player looks where the character faces, whenever the
//! camera cuts (it first shows, or jumps: a load, an area's start, a
//! transition, `CUT_METRES`) and when the runtime recentres (the Meta
//! button held, `RECENTRE_JUMP`).
//!
//! The controllers play as a gamepad (`controls`).
//!
//! The anchor is in Bevy's space, where the game draws: Y up, metres (the
//! game's own Z-up space is turned into it by `scene::game_to_bevy`).
//! OpenXR is Y up too, so the play space only turns about Y.
//!
//! With no OpenXR runtime (or no headset), `with_xr` logs the failure and
//! the game renders to its window as before; nothing here turns anything.

mod controls;

use bevy::app::PluginGroupBuilder;
use bevy::prelude::*;
use bevy_mod_openxr::{add_xr_plugins, reference_space::OxrReferenceSpacePlugin};
use bevy_mod_xr::session::XrTrackingRoot;

pub use bevy_mod_xr::camera::XrCamera;
pub use controls::{ReadControllers, SnapHold, VirtualPad, VrSticks};

/// `plugins` (the game's `DefaultPlugins`, window and log already set) with
/// OpenXR's in place of the render plugin. The reference space is `LOCAL`:
/// its origin is the headset where it was when the session began (or last
/// recentred), so the anchor is where the player's eyes are.
pub fn with_xr<G: PluginGroup>(plugins: G) -> PluginGroupBuilder {
    add_xr_plugins(plugins).set(OxrReferenceSpacePlugin {
        default_primary_ref_space: openxr::ReferenceSpaceType::LOCAL,
    })
}

/// Where the play space stands, in Bevy's space: the eye. `forward`, the
/// way the character faces, sets the play space's facing when it is not
/// aligned (`PlaySpace`). `present` while the game has a camera to stand
/// at (none on the loading screen or in the menus without a scene).
#[derive(Resource, Debug, Clone, Copy)]
pub struct VrAnchor {
    pub eye: Vec3,
    pub forward: Vec3,
    pub present: bool,
}

impl Default for VrAnchor {
    fn default() -> Self {
        Self {
            eye: Vec3::ZERO,
            forward: Vec3::NEG_Z,
            present: false,
        }
    }
}

/// A camera moving farther than this (metres) in one frame cut: the play
/// space re-aligns. A run is some 6 m/s, under 0.1 m a frame.
pub const CUT_METRES: f32 = 1.5;

/// Whether the camera cut between two frames' eyes (`None` with no camera):
/// it showed, or jumped past `CUT_METRES`.
fn cut(was: Option<Vec3>, now: Option<Vec3>) -> bool {
    match (was, now) {
        (None, Some(_)) => true,
        (Some(was), Some(now)) => was.distance(now) > CUT_METRES,
        _ => false,
    }
}

/// The play space's facing: radians about +Y from Bevy's forward (-Z),
/// counter-clockwise seen from above; and `head`, where the head stood in
/// it (metres) when it aligned, which stands at the anchor's eye. Not
/// `aligned`, both are set at the next frame so the head faces the
/// anchor's `forward` from its eye. Leaning since moves the view as the
/// head moves.
#[derive(Resource, Debug, Clone, Copy, Default)]
pub struct PlaySpace {
    pub yaw: f32,
    pub head: Vec3,
    pub aligned: bool,
}

/// Degrees the view turns this frame, as `Look::turn` and a pad's right
/// stick give them (x to the right, y down): the head's turn about the
/// vertical and the snap turn's. Pitch is not handed over (y stays 0).
#[derive(Resource, Debug, Clone, Copy, Default)]
pub struct HeadTurn(pub Vec2);

/// Snap turn: degrees a flick of the right stick turns the play space.
pub const SNAP_DEGREES: f32 = 45.0;

/// Write `VrAnchor` before this set (in `PreUpdate`); `HeadTurn` is ready
/// after it.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct Turned;

/// Write `VrAnchor` before this set (in `PostUpdate`); it places the play
/// space, before transforms propagate.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct FollowAnchor;

pub struct VrPlugin;

impl Plugin for VrPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<VrAnchor>()
            .init_resource::<PlaySpace>()
            .init_resource::<HeadTurn>()
            .add_plugins(controls::ControlsPlugin)
            .add_systems(
                PreUpdate,
                turn.in_set(Turned).after(controls::ReadControllers),
            )
            .add_systems(
                PostUpdate,
                follow_anchor
                    .in_set(FollowAnchor)
                    .before(TransformSystems::Propagate),
            );
    }
}

/// The yaw (radians about +Y, 0 along -Z, counter-clockwise from above) of
/// a direction, its part across the ground; `None` straight up or down.
pub fn yaw_of(direction: Vec3) -> Option<f32> {
    let across = Vec2::new(direction.x, direction.z);
    (across.length_squared() > 1e-8).then(|| (-direction.x).atan2(-direction.z))
}

/// `angle` (radians) brought into -π..=π.
fn wrapped(angle: f32) -> f32 {
    let turns = (angle / std::f32::consts::TAU).round();
    angle - turns * std::f32::consts::TAU
}

/// A head turning faster than this in one frame (radians, some 2600
/// degrees a second at 90 Hz) was recentred by the runtime, not turned.
const RECENTRE_JUMP: f32 = 0.5;

/// Whether the head's yaw jumped between two frames (`RECENTRE_JUMP`).
fn recentred(head: Option<f32>, last: Option<f32>) -> bool {
    matches!((head, last), (Some(head), Some(last)) if wrapped(head - last).abs() > RECENTRE_JUMP)
}

/// What one frame's head and stick do to the play space and the view.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct Step {
    /// The play space's new facing (radians).
    yaw: f32,
    /// The view's turn this frame (`HeadTurn`'s degrees).
    turn: Vec2,
}

/// One frame: `head` the headset's yaw within the play space (radians,
/// `None` while it is not tracked), `last` the frame before's; `snap` the
/// right stick's flick (-1 left, 1 right, 0 none); `space` the play space;
/// `facing` the character's yaw, to align to.
fn step(
    head: Option<f32>,
    last: Option<f32>,
    snap: i8,
    space: PlaySpace,
    facing: Option<f32>,
) -> Step {
    if !space.aligned {
        // The head faces the character; the view does not move.
        let yaw = match (facing, head) {
            (Some(facing), Some(head)) => wrapped(facing - head),
            (Some(facing), None) => facing,
            _ => space.yaw,
        };
        return Step {
            yaw,
            turn: Vec2::ZERO,
        };
    }
    let snapped = -f32::from(snap) * SNAP_DEGREES.to_radians();
    let looked = match (head, last) {
        (Some(head), Some(last)) => wrapped(head - last),
        _ => 0.0,
    };
    Step {
        yaw: wrapped(space.yaw + snapped),
        // Turning left (counter-clockwise) is a turn to the left: x < 0.
        turn: Vec2::new(-(snapped + looked).to_degrees(), 0.0),
    }
}

#[allow(clippy::too_many_arguments)]
fn turn(
    cameras: Query<(&XrCamera, &Transform)>,
    anchor: Res<VrAnchor>,
    mut snap: ResMut<controls::Snap>,
    mut space: ResMut<PlaySpace>,
    mut turned: ResMut<HeadTurn>,
    mut last: Local<Option<f32>>,
    mut last_eye: Local<Option<Vec3>>,
    time: Res<Time>,
    mut since: Local<f32>,
) {
    let eye = anchor.present.then_some(anchor.eye);
    if cut(*last_eye, eye) {
        space.aligned = false;
    }
    *last_eye = eye;
    // The left eye's facing is the head's (both eyes face alike).
    let head = cameras
        .iter()
        .min_by_key(|(eye, _)| eye.0)
        .and_then(|(_, place)| yaw_of(place.rotation * Vec3::NEG_Z));
    // Between the eyes.
    let (sum, eyes) = cameras
        .iter()
        .fold((Vec3::ZERO, 0.0), |(sum, n), (_, place)| {
            (sum + place.translation, n + 1.0)
        });
    let between = (eyes > 0.0).then(|| sum / eyes);
    if recentred(head, *last) {
        // The runtime recentred (the Meta button held): the head's yaw
        // jumped, the head did not turn.
        space.aligned = false;
    }
    // Aligned once there is a head to turn and a character to face.
    let facing = eye.and(yaw_of(anchor.forward));
    let done = step(head, *last, snap.take(), *space, facing);
    let aligning = !space.aligned && head.is_some() && facing.is_some();
    space.yaw = done.yaw;
    if aligning {
        space.aligned = true;
        space.head = between.unwrap_or(Vec3::ZERO);
        info!(
            target: "vr",
            facing = facing.map(f32::to_degrees),
            head = head.map(f32::to_degrees),
            space = space.yaw.to_degrees(),
            head_at = ?space.head,
            "play space aligned"
        );
    }
    turned.0 = done.turn;
    *last = head;
    // Every two seconds, how far the head looks from the camera's facing
    // (both degrees, counter-clockwise from above): near 0 once aligned.
    *since += time.delta_secs();
    if *since > 2.0 {
        *since = 0.0;
        if let (Some(head), Some(facing)) = (head, facing) {
            let looks = wrapped(space.yaw + head);
            info!(
                target: "vr",
                head = looks.to_degrees(),
                camera = facing.to_degrees(),
                apart = wrapped(looks - facing).to_degrees(),
                head_from_eye = ?between.map(|at| at - space.head),
                "head and camera"
            );
        }
    }
}

/// The play space's place: at the anchor's eye, turned by its facing.
pub fn origin(anchor: &VrAnchor, space: &PlaySpace) -> Transform {
    let rotation = Quat::from_rotation_y(space.yaw);
    Transform::from_translation(anchor.eye - rotation * space.head).with_rotation(rotation)
}

fn follow_anchor(
    anchor: Res<VrAnchor>,
    space: Res<PlaySpace>,
    mut roots: Query<&mut Transform, With<XrTrackingRoot>>,
) {
    let place = origin(&anchor, &space);
    for mut root in &mut roots {
        *root = place;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::{FRAC_PI_2, FRAC_PI_4, PI};

    const ALIGNED: PlaySpace = PlaySpace {
        yaw: 0.0,
        head: Vec3::ZERO,
        aligned: true,
    };

    #[test]
    fn yaw_is_zero_along_minus_z_and_grows_to_the_left() {
        assert!(yaw_of(Vec3::NEG_Z).unwrap().abs() < 1e-6);
        // -X is to the left of -Z seen from above: a quarter turn left.
        assert!((yaw_of(Vec3::NEG_X).unwrap() - FRAC_PI_2).abs() < 1e-6);
        assert!((yaw_of(Quat::from_rotation_y(0.3) * Vec3::NEG_Z).unwrap() - 0.3).abs() < 1e-6);
        assert_eq!(yaw_of(Vec3::Y), None);
    }

    #[test]
    fn origin_stands_at_the_eye_upright() {
        let anchor = VrAnchor {
            eye: Vec3::new(1.0, 1.6, 2.0),
            forward: Vec3::NEG_Z,
            present: true,
        };
        let place = origin(
            &anchor,
            &PlaySpace {
                yaw: 1.0,
                head: Vec3::ZERO,
                aligned: true,
            },
        );
        assert_eq!(place.translation, anchor.eye);
        assert!((place.rotation * Vec3::Y).abs_diff_eq(Vec3::Y, 1e-6));
    }

    #[test]
    fn the_head_where_it_stood_when_aligned_is_at_the_eye() {
        let anchor = VrAnchor {
            eye: Vec3::new(1.0, 1.6, 2.0),
            forward: Vec3::NEG_Z,
            present: true,
        };
        // Sat down and stepped half a metre right of where VR began.
        let space = PlaySpace {
            yaw: 0.7,
            head: Vec3::new(0.5, -0.4, 0.0),
            aligned: true,
        };
        let place = origin(&anchor, &space);
        let head_in_world = place.transform_point(space.head);
        assert!(head_in_world.abs_diff_eq(anchor.eye, 1e-5));
    }

    #[test]
    fn aligning_puts_the_head_on_the_characters_facing() {
        let space = PlaySpace::default();
        let done = step(Some(0.5), None, 0, space, Some(2.0));
        assert!((done.yaw - 1.5).abs() < 1e-6);
        assert_eq!(done.turn, Vec2::ZERO);
    }

    #[test]
    fn the_head_turning_right_turns_the_view_right() {
        // 10 degrees clockwise (to the right) since the last frame.
        let done = step(Some(-0.1745), Some(0.0), 0, ALIGNED, None);
        assert!((done.turn.x - 10.0).abs() < 0.01);
        assert_eq!(done.yaw, 0.0);
    }

    #[test]
    fn a_snap_right_turns_the_space_and_the_view_right() {
        let done = step(Some(0.0), Some(0.0), 1, ALIGNED, None);
        assert!((done.yaw + FRAC_PI_4).abs() < 1e-6);
        assert!((done.turn.x - SNAP_DEGREES).abs() < 1e-4);
    }

    #[test]
    fn turning_across_behind_takes_the_short_way() {
        let done = step(Some(-PI + 0.05), Some(PI - 0.05), 0, ALIGNED, None);
        // 0.1 rad to the left, not 2π - 0.1 to the right.
        assert!((done.turn.x + 0.1f32.to_degrees()).abs() < 0.01);
    }

    #[test]
    fn a_camera_that_shows_or_jumps_cuts() {
        let here = Vec3::new(1.0, 1.6, 2.0);
        assert!(cut(None, Some(here)));
        assert!(cut(Some(here), Some(here + Vec3::X * 2.0)));
        assert!(!cut(Some(here), Some(here + Vec3::X * 0.1)));
        assert!(!cut(Some(here), None));
        assert!(!cut(None, None));
    }

    #[test]
    fn with_no_character_to_face_the_space_waits() {
        let done = step(Some(0.5), None, 0, PlaySpace::default(), None);
        assert_eq!(done.yaw, 0.0);
        assert_eq!(done.turn, Vec2::ZERO);
    }

    #[test]
    fn a_jump_of_the_head_is_a_recentre_not_a_turn() {
        assert!(recentred(Some(1.2), Some(0.0)));
        assert!(!recentred(Some(0.05), Some(0.0)));
        assert!(!recentred(Some(-PI + 0.05), Some(PI - 0.05)));
        assert!(!recentred(None, Some(0.0)));
    }

    #[test]
    fn an_untracked_head_turns_nothing() {
        let done = step(None, Some(0.3), 0, ALIGNED, None);
        assert_eq!(done.turn, Vec2::ZERO);
    }
}
