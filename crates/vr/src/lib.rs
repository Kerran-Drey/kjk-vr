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
//! transition, `CUT_METRES`; or goes into or out of the character's eyes) and when the runtime recentres (the Meta
//! button held, `RECENTRE_JUMP`).
//!
//! The controllers play as a gamepad (`controls`); what the game draws
//! flat (menus, HUD) hangs on a panel before the head (`panel`).
//!
//! The anchor is in Bevy's space, where the game draws: Y up, metres (the
//! game's own Z-up space is turned into it by `scene::game_to_bevy`).
//! OpenXR is Y up too, so the play space only turns about Y.
//!
//! With no OpenXR runtime (or no headset), `with_xr` logs the failure and
//! the game renders to its window as before; nothing here turns anything.
//! Asked to play `flat`, it goes that way at once without opening a
//! session: a second game on the PC whose headset the first one has.

pub mod components;
mod controls;
mod hologram;
mod laser;
mod mirror;
mod motion;
mod panel;
pub mod profiles;

use bevy::app::PluginGroupBuilder;
use bevy::prelude::*;
use bevy_mod_openxr::{add_xr_plugins, reference_space::OxrReferenceSpacePlugin};
pub use bevy_mod_xr::session::XrTrackingRoot;

pub use bevy_mod_xr::camera::{XrCamera, XrProjection};
pub use controls::{
    Control, LeftAim, LeftGrip, LeftStickGain, PadHeld, PointerClaim, Pulse, ReadControllers,
    RightAim, RightGrip, SnapHold, SticksTaken, Tracked, VirtualPad, VrBindings, VrControls,
    VrHaptics, VrSticks, VrTriggers,
};
pub use hologram::{ArmPlace, Beam, Holo, HoloAt, HologramOver, HologramsPlaced, Near, On, VrHolograms, on_bone};
pub use laser::VrLaser;
pub use mirror::{Mirroring, WindowMirror};
pub use panel::{
    Console, Mount, PANEL_LAYER, PANEL_TESTED_LAYER, PanelPointed, PanelRoot, Piece, VrPanel,
    VrPointer,
};

/// `plugins` (the game's `DefaultPlugins`, window and log already set) with
/// OpenXR's in place of the render plugin; `flat`, OpenXR's start skipped
/// (the window only). The reference space is `LOCAL`:
/// its origin is the headset where it was when the session began (or last
/// recentred), so the anchor is where the player's eyes are.
/// The game's name to the OpenXR runtime (`with_xr`).
pub const APP_NAME: &str = "kjk vr";

pub fn with_xr<G: PluginGroup>(plugins: G, flat: bool) -> PluginGroupBuilder {
    let plugins = add_xr_plugins(plugins).set(OxrReferenceSpacePlugin {
        default_primary_ref_space: openxr::ReferenceSpaceType::LOCAL,
    });
    // The controller profiles of extensions (`profiles`: HP Reverb G2's,
    // Pico 4's), where the runtime has them (bevy_oxr asks only for those).
    let mut exts = bevy_mod_openxr::init::OxrInitPlugin::default().exts;
    exts.raw_mut().ext_hp_mixed_reality_controller = true;
    exts.raw_mut().bd_controller_interaction = true;
    // The name SteamVR, Virtual Desktop and the other runtimes show (and
    // key their own per-game settings and controller bindings by): not
    // bevy_oxr's "Bevy", which every Bevy game would share.
    let app_info = bevy_mod_openxr::types::AppInfo {
        name: APP_NAME.into(),
        ..default()
    };
    if !flat {
        return plugins.set(bevy_mod_openxr::init::OxrInitPlugin {
            app_info,
            exts,
            ..default()
        });
    }
    // No graphics backend allowed: OpenXR's start fails before it makes an
    // instance, and the game renders to its window, as with no runtime.
    info!("vr: flat (KJK_FLAT): no headset session, the window only");
    plugins.set(bevy_mod_openxr::init::OxrInitPlugin {
        app_info,
        backends: Some(Vec::new()),
        exts,
        ..default()
    })
}

/// Where the play space stands, in Bevy's space: the eye, and the game
/// camera's `rotation` there (the way the character looks, which sets the
/// play space's facing when it is not aligned, `PlaySpace`). `present`
/// while the game has a camera to stand at (none on the loading screen or
/// in the menus without a scene); `first_person` while that camera is the
/// character's own eyes, whose look the head keeps up (`keep_up`).
#[derive(Resource, Debug, Clone, Copy, Default)]
pub struct VrAnchor {
    pub eye: Vec3,
    pub rotation: Quat,
    pub present: bool,
    pub first_person: bool,
    /// The character's look is held (a menu, a computer's screen): a look
    /// that does not follow the head then is no fault to heal (`HEAL_S`).
    pub held: bool,
    /// The game turns the character about while the view stays (a
    /// conversation through its own eyes): once let go, the character is
    /// brought round to where the head looks at once (`CatchUp`), not only
    /// when the head next holds still.
    pub turned_about: bool,
}

/// A camera moving farther than this (metres) in one frame cut: the play
/// space re-aligns. A run is some 6 m/s, under 0.1 m a frame.
pub const CUT_METRES: f32 = 1.5;

/// A camera jump not through the character's eyes that turns it less than
/// this (radians, some 45 degrees) is no cut (`turn`).
const CUT_TURN: f32 = 0.8;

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
/// camera's facing from its eye. Leaning since moves the view as the
/// head moves.
#[derive(Resource, Debug, Clone, Copy, Default)]
pub struct PlaySpace {
    pub yaw: f32,
    pub head: Vec3,
    pub aligned: bool,
}

/// Degrees the view turns this frame, as `Look::turn` and a pad's right
/// stick give them (x to the right, y down): the head's turn about the
/// vertical and the snap turn's, and in first person what keeps the
/// character's look on the head's (`keep_up`).
#[derive(Resource, Debug, Clone, Copy, Default)]
pub struct HeadTurn(pub Vec2);

/// Set (by the game, a frame ahead), the play space keeps its facing while
/// the camera is not the character's eyes, rather than turning with the
/// chase camera: a gun aimed by the right controller in third person turns
/// the character to where it points, and the space turning with it would
/// carry the controller round after it (only a snap turns it then).
#[derive(Resource, Default, Debug, Clone, Copy, PartialEq)]
pub struct HoldSpace(pub bool);

/// Snap turn: degrees a flick of the right stick turns the play space, by
/// default (`VrTuning`).
pub const SNAP_DEGREES: f32 = 45.0;

/// Smooth turn: degrees a second the right stick pushed all the way across
/// turns the play space, by default (`VrTuning`; 0 snaps instead).
pub const SMOOTH_DEGREES: f32 = 120.0;

/// What a player tunes (the game reads it from its settings): the panel's
/// distance before the head and width (metres), the snap turn's angle
/// (degrees), and the smooth turn's speed (degrees a second at a full
/// push; 0 turns by snaps).
#[derive(Resource, Debug, Clone, Copy, PartialEq)]
pub struct VrTuning {
    pub panel_distance: f32,
    pub panel_width: f32,
    pub snap_degrees: f32,
    pub smooth_degrees: f32,
    /// How large the world shows around the player (1 = life size; 1.2 =
    /// a fifth larger, the player as if smaller): the play space is drawn
    /// at 1 / this (`origin`).
    pub world_scale: f32,
    /// How steady the menu pointer is held against a hand's tremble (0:
    /// raw, as the controller; 1: the most; `panel::Steady`).
    pub pointer_steady: f32,
}

impl Default for VrTuning {
    fn default() -> Self {
        Self {
            panel_distance: 1.3,
            panel_width: 1.5,
            snap_degrees: SNAP_DEGREES,
            smooth_degrees: SMOOTH_DEGREES,
            world_scale: 1.0,
            pointer_steady: 1.0,
        }
    }
}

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
            .init_resource::<VrTuning>()
            .init_resource::<PlaySpace>()
            .init_resource::<HeadTurn>()
            .init_resource::<HoldSpace>()
            .add_plugins((
                controls::ControlsPlugin,
                panel::PanelPlugin,
                hologram::HologramPlugin,
                laser::LaserPlugin,
                mirror::MirrorPlugin,
                motion::MotionPlugin,
            ))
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

/// A camera's yaw (as `yaw_of`) from its right-hand side, which stays level
/// whatever the camera's pitch: straight up or down, its forward has no
/// part across the ground to read a yaw from.
pub fn camera_yaw(rotation: Quat) -> Option<f32> {
    yaw_of(Vec3::Y.cross(rotation * Vec3::X))
}

/// How far a rotation's forward looks down (degrees, down positive, as the
/// game's pitch is).
pub fn pitch_down(rotation: Quat) -> f32 {
    (-(rotation * Vec3::NEG_Z).y)
        .clamp(-1.0, 1.0)
        .asin()
        .to_degrees()
}

/// The head held still this long (seconds, no turn of its own nor a snap)
/// before the character's look is brought onto it: until then the game's
/// camera is still catching up with the turns already handed over.
const SETTLED: f32 = 0.25;

/// The head held still and the character's look still this far from it
/// (radians, some 25 degrees) for `HEAL_S` (seconds), the look is not
/// following the head (a load left the turns unheard): the play space
/// aligns again, so the way the character faces is the way the view faces.
const HEAL_APART: f32 = 0.44;
const HEAL_S: f32 = 1.5;

/// Under this far apart (radians, some 2 degrees) the look is left be.
const APART: f32 = 0.035;

/// Of how far apart the look is from the head, the share brought back
/// each frame (yaw once settled, pitch always).
const YAW_GAIN: f32 = 0.15;
const PITCH_GAIN: f32 = 0.2;

/// The turn (`HeadTurn`'s degrees) that brings the character's look onto
/// the head's: `head` and `camera` yaws (radians), `settled` whether the
/// head has held still (`SETTLED`), and both pitches (degrees, down).
fn keep_up(head: f32, camera: f32, settled: bool, head_pitch: f32, camera_pitch: f32) -> Vec2 {
    let apart = wrapped(head - camera);
    let yaw = if settled && apart.abs() > APART {
        apart * YAW_GAIN
    } else {
        0.0
    };
    Vec2::new(-yaw.to_degrees(), (head_pitch - camera_pitch) * PITCH_GAIN)
}

/// The longest the character is brought round for (seconds): one whose look
/// does not follow by then is left to `HEAL_S`.
const CATCH_UP_S: f32 = 2.0;

/// The character brought round to the head after the game turned it about
/// (`VrAnchor::turned_about`): the seconds left for it, 0 when it is done.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct CatchUp(f32);

impl CatchUp {
    /// Whether the character is brought round this frame, `apart` (radians)
    /// from the head.
    fn step(&mut self, turned_about: bool, held: bool, apart: f32, dt: f32) -> bool {
        if turned_about {
            self.0 = CATCH_UP_S;
        } else if !held && self.0 > 0.0 {
            self.0 = if apart.abs() > APART {
                (self.0 - dt).max(0.0)
            } else {
                0.0
            };
        }
        !turned_about && !held && self.0 > 0.0
    }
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
/// right stick's flick (degrees: negative left, positive right, 0 none);
/// `space` the play space;
/// `facing` the character's yaw, to align to.
fn step(
    head: Option<f32>,
    last: Option<f32>,
    snap: f32,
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
    let snapped = -snap.to_radians();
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
    mut still: Local<f32>,
    mut last_facing: Local<Option<f32>>,
    (tuning, hold): (Res<VrTuning>, Res<HoldSpace>),
    (mut was_first, mut astray, mut catch_up): (Local<Option<bool>>, Local<f32>, Local<CatchUp>),
) {
    let eye = anchor.present.then_some(anchor.eye);
    // Not through the character's eyes, a jump of the camera that hardly
    // turns it (the chase camera pulled in by a wall and let out) moves the
    // view with it but keeps its facing: aligning the head to the camera
    // again would turn the view by however far the head looks aside.
    let facing_now = eye.and(camera_yaw(anchor.rotation));
    let barely_turned = match (facing_now, *last_facing) {
        (Some(now), Some(was)) => wrapped(now - was).abs() < CUT_TURN,
        _ => false,
    };
    let chasing = anchor.present && !anchor.first_person && *was_first == Some(false);
    if cut(*last_eye, eye) && !(chasing && barely_turned && space.aligned) {
        space.aligned = false;
    }
    // Into or out of the character's eyes (a conversation's end, F1) is a
    // cut too, however near the two cameras stood.
    let first = anchor.present.then_some(anchor.first_person);
    if was_first.is_some() && first.is_some() && *was_first != first {
        space.aligned = false;
    }
    *was_first = first.or(*was_first);
    *last_eye = eye;
    // The left eye's facing is the head's (both eyes face alike).
    let head_rotation = cameras
        .iter()
        .min_by_key(|(eye, _)| eye.0)
        .map(|(_, place)| place.rotation);
    let head = head_rotation.and_then(|rotation| yaw_of(rotation * Vec3::NEG_Z));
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
    let facing = eye.and(camera_yaw(anchor.rotation));
    // The flick, in degrees (`VrTuning::snap_degrees`); turning smoothly,
    // the stick's push this frame (`VrTuning::smooth_degrees`).
    let flick = f32::from(snap.take());
    let snapped = if tuning.smooth_degrees > 0.0 {
        snap.across() * tuning.smooth_degrees * time.delta_secs()
    } else {
        flick * tuning.snap_degrees
    };
    // Not through the character's eyes (a conversation, a cutscene, the
    // chase camera), the game turns the camera: the play space turns with
    // it, cuts and all, and the head only looks around in it. A snap turns
    // the character (the camera, and so the play space, follow).
    let cinematic = anchor.present && !anchor.first_person;
    let done = step(
        head,
        *last,
        if cinematic { 0.0 } else { snapped },
        *space,
        facing,
    );
    let aligning = !space.aligned && head.is_some() && facing.is_some();
    let (yaw, turn) = if cinematic && space.aligned && hold.0 {
        // Held (`HoldSpace`): a snap turns the space, nothing turns the view.
        (wrapped(space.yaw - snapped.to_radians()), Vec2::ZERO)
    } else if cinematic && space.aligned {
        cinematic_step(done.yaw, facing, *last_facing, snapped)
    } else {
        (done.yaw, done.turn)
    };
    *last_facing = facing;
    space.yaw = yaw;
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
    turned.0 = turn;
    // In first person the character's look follows the head's: what the
    // turns handed over missed (a turn the game held, a facing a script or a
    // load set) is brought back once the head holds still.
    let moved = snapped != 0.0 || done.turn.x.abs() > 0.05 || aligning;
    *still = if moved {
        0.0
    } else {
        *still + time.delta_secs()
    };
    if let (true, Some(head), Some(head_rotation), Some(facing)) = (
        anchor.first_person && space.aligned,
        head,
        head_rotation,
        facing,
    ) {
        let apart = wrapped(space.yaw + head - facing);
        *astray = if *still > SETTLED && apart.abs() > HEAL_APART && !anchor.held {
            *astray + time.delta_secs()
        } else {
            0.0
        };
        if *astray > HEAL_S {
            *astray = 0.0;
            space.aligned = false;
            warn!(
                target: "vr",
                apart = apart.to_degrees(),
                "the character's look did not follow the head: aligning again"
            );
        }
        let catching = catch_up.step(
            anchor.turned_about,
            anchor.held,
            apart,
            time.delta_secs(),
        );
        turned.0 += keep_up(
            wrapped(space.yaw + head),
            facing,
            *still > SETTLED || catching,
            pitch_down(head_rotation),
            pitch_down(anchor.rotation),
        );
    }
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
                camera_pitch = pitch_down(anchor.rotation),
                first_person = anchor.first_person,
                apart = wrapped(looks - facing).to_degrees(),
                head_from_eye = ?between.map(|at| at - space.head),
                "head and camera"
            );
        }
    }
}

/// A frame not through the character's eyes: the play space's facing
/// `yaw` turned as the camera turned since the frame before (`facing`,
/// `last`, radians), and the character turned by the snap alone.
fn cinematic_step(yaw: f32, facing: Option<f32>, last: Option<f32>, snap: f32) -> (f32, Vec2) {
    let followed = match (facing, last) {
        (Some(facing), Some(last)) => wrapped(yaw + wrapped(facing - last)),
        _ => yaw,
    };
    (followed, Vec2::new(snap, 0.0))
}

/// The play space's place: the head where it stood when it aligned at the
/// anchor's eye, turned by its facing, drawn at 1 / `world_scale` (the
/// head's steps, the eyes' parting and the hands' reach as much smaller,
/// so the world shows as much larger).
pub fn origin(anchor: &VrAnchor, space: &PlaySpace, world_scale: f32) -> Transform {
    let rotation = Quat::from_rotation_y(space.yaw);
    let scale = 1.0 / world_scale.max(0.1);
    Transform::from_translation(anchor.eye - rotation * space.head * scale)
        .with_rotation(rotation)
        .with_scale(Vec3::splat(scale))
}

fn follow_anchor(
    anchor: Res<VrAnchor>,
    space: Res<PlaySpace>,
    tuning: Res<VrTuning>,
    mut roots: Query<&mut Transform, With<XrTrackingRoot>>,
) {
    let place = origin(&anchor, &space, tuning.world_scale);
    for mut root in &mut roots {
        *root = place;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::{FRAC_PI_2, FRAC_PI_4, FRAC_PI_6, PI};

    /// After a conversation turned the character 88 degrees from the head,
    /// it is brought round within half a second though the head never holds
    /// still; a head turning in plain play starts nothing.
    #[test]
    fn the_character_comes_round_after_a_conversation() {
        let dt = 1.0 / 72.0;
        let mut catch_up = CatchUp::default();
        assert!(!catch_up.step(false, false, 1.5, dt), "plain play");
        assert!(!catch_up.step(true, true, 1.5, dt), "the conversation");
        assert!(!catch_up.step(false, true, 1.5, dt), "a menu straight after");
        let (mut head, mut facing) = (88f32.to_radians(), 0.0);
        let mut frames = 0;
        while catch_up.step(false, false, wrapped(head - facing), dt) {
            // The head turns on at 60 degrees a second; the character is
            // handed as much, and what `keep_up` adds.
            let turn = keep_up(head, facing, true, 0.0, 0.0).x;
            head += 1f32.to_radians() * 60.0 * dt;
            facing += 1f32.to_radians() * 60.0 * dt - turn.to_radians();
            frames += 1;
            assert!(frames < 200);
        }
        assert!(wrapped(head - facing).abs() <= APART);
        assert!((frames as f32 * dt) < 0.5, "{frames} frames");
        assert!(!catch_up.step(false, false, 1.5, dt), "done: plain play again");
    }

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
            rotation: Quat::IDENTITY,
            present: true,
            first_person: true,
            held: false,
            turned_about: false,
        };
        let place = origin(
            &anchor,
            &PlaySpace {
                yaw: 1.0,
                head: Vec3::ZERO,
                aligned: true,
            },
            1.0,
        );
        assert_eq!(place.translation, anchor.eye);
        assert!((place.rotation * Vec3::Y).abs_diff_eq(Vec3::Y, 1e-6));
    }

    #[test]
    fn the_head_where_it_stood_when_aligned_is_at_the_eye() {
        let anchor = VrAnchor {
            eye: Vec3::new(1.0, 1.6, 2.0),
            rotation: Quat::IDENTITY,
            present: true,
            first_person: true,
            held: false,
            turned_about: false,
        };
        // Sat down and stepped half a metre right of where VR began.
        let space = PlaySpace {
            yaw: 0.7,
            head: Vec3::new(0.5, -0.4, 0.0),
            aligned: true,
        };
        let place = origin(&anchor, &space, 1.0);
        let head_in_world = place.transform_point(space.head);
        assert!(head_in_world.abs_diff_eq(anchor.eye, 1e-5));
    }

    #[test]
    fn a_larger_world_keeps_the_head_at_the_eye_and_shrinks_the_space() {
        let anchor = VrAnchor {
            eye: Vec3::new(1.0, 1.6, 2.0),
            rotation: Quat::IDENTITY,
            present: true,
            first_person: true,
            held: false,
            turned_about: false,
        };
        let space = PlaySpace {
            yaw: 0.4,
            head: Vec3::new(0.3, 1.7, -0.2),
            aligned: true,
        };
        let place = origin(&anchor, &space, 1.25);
        assert!(
            place
                .transform_point(space.head)
                .abs_diff_eq(anchor.eye, 1e-5)
        );
        assert!((place.scale - Vec3::splat(0.8)).length() < 1e-6);
    }

    #[test]
    fn aligning_puts_the_head_on_the_characters_facing() {
        let space = PlaySpace::default();
        let done = step(Some(0.5), None, 0.0, space, Some(2.0));
        assert!((done.yaw - 1.5).abs() < 1e-6);
        assert_eq!(done.turn, Vec2::ZERO);
    }

    #[test]
    fn the_head_turning_right_turns_the_view_right() {
        // 10 degrees clockwise (to the right) since the last frame.
        let done = step(Some(-0.1745), Some(0.0), 0.0, ALIGNED, None);
        assert!((done.turn.x - 10.0).abs() < 0.01);
        assert_eq!(done.yaw, 0.0);
    }

    #[test]
    fn a_snap_right_turns_the_space_and_the_view_right() {
        let done = step(Some(0.0), Some(0.0), SNAP_DEGREES, ALIGNED, None);
        assert!((done.yaw + FRAC_PI_4).abs() < 1e-6);
        assert!((done.turn.x - SNAP_DEGREES).abs() < 1e-4);
    }

    #[test]
    fn turning_across_behind_takes_the_short_way() {
        let done = step(Some(-PI + 0.05), Some(PI - 0.05), 0.0, ALIGNED, None);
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
        let done = step(Some(0.5), None, 0.0, PlaySpace::default(), None);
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
    fn a_camera_looking_straight_up_still_has_its_yaw() {
        let yaw = 0.8;
        let up = Quat::from_rotation_y(yaw) * Quat::from_rotation_x(1.55);
        assert!((camera_yaw(up).unwrap() - yaw).abs() < 1e-5);
        assert!(pitch_down(up) < -85.0);
        assert!(pitch_down(Quat::IDENTITY).abs() < 1e-5);
    }

    #[test]
    fn a_settled_head_draws_the_look_onto_it() {
        // The head looks 30 degrees left of the camera, and 10 lower.
        let turn = keep_up(FRAC_PI_6, 0.0, true, 10.0, 0.0);
        assert!(turn.x < 0.0, "turns left");
        assert!(turn.y > 0.0, "looks down");
        // Not settled: the yaw waits, the pitch does not.
        let turn = keep_up(FRAC_PI_6, 0.0, false, 10.0, 0.0);
        assert_eq!(turn.x, 0.0);
        assert!(turn.y > 0.0);
        // Close enough: nothing.
        assert_eq!(keep_up(0.01, 0.0, true, 0.0, 0.0), Vec2::ZERO);
    }

    #[test]
    fn drawing_the_look_settles_and_does_not_swing() {
        // The camera follows the turns handed over two frames late.
        let (head, mut camera, mut pitch) = (1.0f32, 0.0f32, 60.0f32);
        let mut late = [Vec2::ZERO; 2];
        for _ in 0..200 {
            let turn = keep_up(head, camera, true, 0.0, pitch);
            let arrived = late[0];
            late = [late[1], turn];
            camera -= arrived.x.to_radians();
            pitch += arrived.y;
            assert!(wrapped(head - camera) > -0.1, "overshot: {camera}");
        }
        assert!(wrapped(head - camera).abs() < APART * 1.5);
        assert!(pitch.abs() < 0.5);
    }

    #[test]
    fn a_cinematic_camera_turns_the_space_with_it() {
        // The camera cut half a turn round: the space follows, the head is
        // left free, the character does not turn.
        let (yaw, turn) = cinematic_step(0.2, Some(PI - 0.1), Some(-0.1), 0.0);
        assert!((wrapped(yaw - (0.2 + PI))).abs() < 1e-5);
        assert_eq!(turn, Vec2::ZERO);
        // A snap turns the character, not the space.
        let (yaw, turn) = cinematic_step(0.2, Some(0.5), Some(0.5), SNAP_DEGREES);
        assert!((yaw - 0.2).abs() < 1e-6);
        assert_eq!(turn.x, SNAP_DEGREES);
    }

    #[test]
    fn an_untracked_head_turns_nothing() {
        let done = step(None, Some(0.3), 0.0, ALIGNED, None);
        assert_eq!(done.turn, Vec2::ZERO);
    }
}
