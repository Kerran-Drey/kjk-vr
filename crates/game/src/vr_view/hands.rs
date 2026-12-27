//! The player's hands in a headset, while it looks through its own eyes
//! (first person):
//!
//! - **The body is hidden**, its weapons out of hand with it; tracked hand
//!   models may come later. When the character moves into another body
//!   (its armour's, a new area's), the body it left stays as the game left
//!   it (hidden); when another character takes the eyes, or first person
//!   ends, the body is shown again.
//! - **The weapons in hand hang from the controllers**: each hand's
//!   (`play_view::OwnHeld`, from `weapons::Wielded::in_hand`) placed at
//!   that controller's grip, a gun's barrel along where the controller
//!   aims (tipped by `gun_pitch`), a lightsaber's or a melee weapon's
//!   blade standing up from where it aims (`saber_angle` above it: 90,
//!   straight up with the controller held level). Both pistols of a pair
//!   are in their own hands. A lit blade's way out of its hilt is measured
//!   where it was drawn (`scene::DrawnBlades`) rather than taken from the
//!   model, once (`Measured`). While held, a weapon hangs from the
//!   controller's grip pose itself (an `XrSpace` entity), so nothing done
//!   to the hidden body moves it; let go, it hangs from its hand node again
//!   at the place the weapons code gives it there (`InHand::hand`,
//!   `InHand::local`). The weapons code still shows and lights them, and
//!   whenever it hangs one elsewhere (a saber thrown, put away), that
//!   stands.
//! - **While a menu is open** (or anything else takes the pointer) the
//!   weapons are hidden.
//! - **A gun in hand aims the shots** (`sim::Command::hand`, and
//!   `left_hand` for the left gun of a pair, through
//!   `sim_host::CameraAim`): they leave its muzzle along its barrel, a
//!   laser along each gun (`aim_laser`). The head still walks and looks. A
//!   prototype: the hand is live only (no replay or save keeps it). A
//!   blade's cuts still come from the body's animation.
//!
//! It runs before transforms propagate, so the places are worked out from
//! the transforms as they stand this frame (`world`).

use std::collections::HashMap;

use bevy::math::Affine3A;
use bevy::prelude::*;

use super::settings::VrSettings;
use crate::play_view::OwnHeld;
use crate::weapons::InHand;

/// A drawn blade at least this long (metres) is measured.
const MEASURE_FROM_M: f32 = 0.3;

/// The left grip pressed within this far (metres) of the right hand's
/// weapon takes it in both hands: of its line from a little behind the
/// grip (`GRAB_BACK_M`) to `GRAB_REACH_M` ahead along its barrel or blade.
const GRAB_M: f32 = 0.15;
const GRAB_BACK_M: f32 = 0.2;
const GRAB_REACH_M: f32 = 0.7;
/// The hands nearer than this (metres) steady no way.
const STEADY_FROM_M: f32 = 0.05;

/// In a lock the own blade points at the foe's blade (the one drawn
/// nearest the foe's chest, this far over its middle, metres), where it is
/// nearest the hand but between these shares of its length from its hilt;
/// with no blade of the foe's drawn, at its chest.
const LOCK_CHEST_M: f32 = 0.45;
const LOCK_ALONG: (f32, f32) = (0.3, 0.8);
/// How far a melee weapon is turned in the hand about its up (degrees):
/// its model's blade faces back otherwise.
const MELEE_TURN: f32 = 180.0;
/// A foe's blade drawn farther than this from its chest (metres) is not
/// the one in the lock.
const LOCK_BLADE_M: f32 = 1.5;

/// Whether the left hand holds the right hand's weapon too (`hold`): it
/// points along the line through both hands, and the grips show no action
/// bar or minimap meanwhile.
#[derive(Resource, Default)]
pub(crate) struct TwoHanded(pub bool, pub Grip, pub SecondLit);

/// Whether the right hand's weapon's second blade is lit, as kept: a change
/// of what is drawn holds only after `SECOND_LIT_S`, so a blade drawn short
/// or missing for a frame in a swing does not throw the left hand off a
/// staff's grip.
#[derive(Default)]
pub(crate) struct SecondLit {
    lit: bool,
    /// How long what is drawn has said otherwise (s).
    against: f32,
}

const SECOND_LIT_S: f32 = 0.25;

/// The right hand's gun's barrel this frame, in the right aim's space (its
/// muzzle, looking along it): with both hands on it, its way is theirs,
/// not the right controller's, and the crosshair hangs along it.
#[derive(Resource, Default)]
pub(crate) struct GunLine(pub Option<Transform>);

/// Where the held weapons are this frame, for the body's hands to hold
/// them (`body`): each hand's weapon's hook (the node the game hangs it
/// from, under the hand) and where that hook must be for the weapon to
/// sit in it as the game hangs it (the world); and, with both hands on the
/// right hand's weapon, where on it the left hand took it.
#[derive(Resource, Default)]
pub(crate) struct HeldPlaces {
    pub hooks: [Option<Holding>; 2],
    pub left_on: Option<Vec3>,
    /// Both hands on a two-ended blade with both its blades lit, held as a
    /// staff (else as a one-ended blade).
    pub left_staff: bool,
    /// In a lock (`lock_pose`): from the own blade's nearest point to the
    /// nearest other blade's (the foe's), as drawn last frame; the body is
    /// nudged along it until they meet (`body::reach`).
    pub lock_gap: Option<Vec3>,
    /// The right hand's gun from its grip to its muzzle (the world): the
    /// free left hand keeps out of it (`body::reach`).
    pub gun: Option<(Vec3, Vec3)>,
}

/// A weapon held in a hand this frame: the hook it hangs from (under the
/// hand), the weapon and the grip it hangs from now, where it is (the
/// world) and its place under the hook as the game hangs it; and, for a
/// blade, the line it may turn about without moving its blade (a point on
/// it and its way), which leaves the turn of its hilt about its blade free
/// for the hand that holds it (`body`).
#[derive(Clone, Copy, Debug)]
pub(crate) struct Holding {
    pub hook: Entity,
    pub root: Entity,
    pub grip: Entity,
    pub place: Affine3A,
    pub local: Affine3A,
    pub roll: Option<(Vec3, Vec3)>,
    /// A lightsaber staff with only its first blade lit: held further up
    /// toward that blade (`staff_single_slide`).
    pub single_staff: bool,
    /// A melee weapon's blade (a sword's, a vibroblade's), not a
    /// lightsaber's: its hilt faces as `melee_hilt_turn` turns it.
    pub melee: bool,
}

/// How the left hand took the weapon: how far along it from the right
/// grip (metres), and whether it holds a blade (the own hand hides then).
#[derive(Default, Clone, Copy, PartialEq)]
pub(crate) struct Grip {
    pub along: f32,
    pub blade: bool,
}

/// What we took over: the body we hid and whose it is, and each weapon we
/// hang from a controller.
#[derive(Default)]
pub(super) struct Taken {
    body: Option<(Entity, Option<sim::SimId>)>,
    weapons: HashMap<Entity, Held>,
    /// The way the left hand's blade was pushed off the right's while they
    /// touch (`blades_collide`): it stays on the side it met it from.
    parted: Option<Vec3>,
    /// The way from the right hand's blade to the left's last frame, while
    /// they were near (within what `blades_collide_speed` covers in a
    /// frame): a blade passing through between frames is caught by the side
    /// it came from.
    near: Option<Vec3>,
    /// Since the lock's blade gap was last logged (s).
    lock_logged: f32,
    /// Each hand's blades last frame (start, end): how fast they met.
    last_segments: [Vec<(Vec3, Vec3)>; 2],
}

/// Where the own two held blades touch this frame (`blades_collide`), for
/// the sparks and the clang (`own_clash_fx`).
#[derive(Resource, Default)]
pub(crate) struct OwnClash(pub Option<Clash>);

#[derive(Clone, Copy, Debug)]
pub(crate) struct Clash {
    /// Between the two blades where they touch (Bevy's space).
    pub at: Vec3,
    /// From the right's blade toward the left's there.
    pub normal: Vec3,
    /// Whether each (right, left) is a lightsaber's.
    pub sabers: [bool; 2],
    /// How fast they came together there (metres a second).
    pub speed: f32,
}

/// A weapon hung from a controller's grip pose (`grip`): the hand node it
/// hung from, its place there as the weapons code has it, and its size in
/// the world as it hung there.
#[derive(Clone, Copy)]
struct Held {
    grip: Entity,
    hand: Entity,
    local: Transform,
    scale: Vec3,
}

/// How often the held blades' ways are logged (seconds).
const LOG_EVERY_S: f32 = 2.0;

/// Each held hilt's first blade as drawn, in the hilt's own space: where
/// it leaves it and which way it runs.
#[derive(Default)]
pub(super) struct Measured(HashMap<Entity, (Vec3, Vec3)>);

/// The two controllers' poses this frame (Bevy's space), where tracked.
#[derive(Clone, Copy, Default)]
struct Hand {
    grip: Option<Affine3A>,
    aim: Option<Affine3A>,
}

/// In the chase camera with a gun out, the turn (degrees, as `Actions::turn`)
/// that brings the character's view onto where the right controller points
/// (`hold`, read by `into_actions` the next frame).
#[derive(Resource, Default)]
pub(crate) struct AimTurn(pub Vec2);

/// How much of the way to the controller's aim the view turns each frame.
const AIM_GAIN: f32 = 0.25;

/// The turn (degrees, `Actions::turn`'s: x right, y down) that takes a view
/// of `pitch` and `yaw` (the game's degrees: pitch down, yaw to the left)
/// `AIM_GAIN` of the way onto `toward` (Bevy's space).
pub(super) fn aim_turn(view: [f32; 3], toward: Vec3) -> Vec2 {
    let to_game = crate::scene::game_to_bevy().inverse();
    let toward = (to_game * toward).normalize_or_zero();
    if toward == Vec3::ZERO {
        return Vec2::ZERO;
    }
    let pitch = (-toward.z).clamp(-1.0, 1.0).asin().to_degrees();
    let yaw = toward.y.atan2(toward.x).to_degrees();
    let wrap = |degrees: f32| (degrees + 180.0).rem_euclid(360.0) - 180.0;
    Vec2::new(
        -wrap(yaw - view[1]) * AIM_GAIN,
        wrap(pitch - view[0]) * AIM_GAIN,
    )
}

/// Seconds since the held blades' ways were last logged.
#[derive(Default)]
pub(super) struct Logged(f32);

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(super) fn hold(
    held: Option<Res<OwnHeld>>,
    settings: Res<VrSettings>,
    (claim, open, controls, presented, own, quick): (
        Res<vr::PointerClaim>,
        Option<Res<crate::ui_view::UiOpen>>,
        Res<vr::VrControls>,
        Option<Res<crate::sim_host::PresentedSnapshot>>,
        Option<Res<crate::sim_host::OwnSeat>>,
        Res<super::quick::Quick>,
    ),
    (aim, drawn, mut two_handed, arms): (
        Option<Res<crate::play_view::Aim>>,
        Option<Res<crate::scene::DrawnBlades>>,
        ResMut<TwoHanded>,
        Res<super::body::BodyArms>,
    ),
    poses: Query<
        (
            Entity,
            &vr::Tracked,
            Has<vr::RightGrip>,
            Has<vr::RightAim>,
            Has<vr::LeftGrip>,
            Has<vr::LeftAim>,
        ),
        Or<(
            With<vr::RightGrip>,
            With<vr::RightAim>,
            With<vr::LeftGrip>,
            With<vr::LeftAim>,
        )>,
    >,
    parents: Query<&ChildOf>,
    globals: Query<&GlobalTransform>,
    mut transforms: Query<&mut Transform>,
    mut visibility: Query<&mut Visibility>,
    camera_aim: Option<ResMut<crate::sim_host::CameraAim>>,
    mut laser: ResMut<vr::VrLaser>,
    mut commands: Commands,
    (time, mut places, mut gun_line, mut clash, away): (
        Res<Time>,
        ResMut<HeldPlaces>,
        ResMut<GunLine>,
        ResMut<OwnClash>,
        Option<ResMut<crate::cast::HeldAway>>,
    ),
    (mut taken, mut measured, mut logged): (Local<Taken>, Local<Measured>, Local<Logged>),
    (mut hold_space, mut from_hand, mut turned, each): (
        ResMut<vr::HoldSpace>,
        ResMut<crate::play_view::AimFromHand>,
        ResMut<AimTurn>,
        Res<super::draw_each::Drawn>,
    ),
) {
    let third_gun = held.as_deref().is_some_and(|held| held.third_gun);
    let (who, body, held_hands, doubles) = held
        .map_or((None, None, [None; 2], [false; 2]), |held| {
            (held.who, held.body, held.hands, held.doubles)
        });
    let mut placed = HeldPlaces::default();
    // The controllers.
    let mut hands = [Hand::default(); 2];
    let mut aims = [None; 2];
    let mut grips = [None; 2];
    for (pose, tracked, right_grip, right_aim, left_grip, left_aim) in &poses {
        if right_aim {
            aims[0] = Some(pose);
        }
        if left_aim {
            aims[1] = Some(pose);
        }
        if right_grip {
            grips[0] = Some(pose);
        }
        if left_grip {
            grips[1] = Some(pose);
        }
        if !tracked.0 {
            continue;
        }
        let place = world(pose, &transforms, &parents);
        match (right_grip, right_aim, left_grip, left_aim) {
            (true, ..) => hands[0].grip = place,
            (_, true, ..) => hands[0].aim = place,
            (_, _, true, _) => hands[1].grip = place,
            _ => hands[1].aim = place,
        }
    }
    let menu = claim.0 || open.is_some_and(|open| open.0);
    // In the chase camera with a gun out, the right controller aims it:
    // the view turns to where it points (`AimTurn`), the crosshair line
    // runs through it (`AimFromHand`), and the play space holds its facing
    // meanwhile (`vr::HoldSpace`), else it would turn the controller on
    // after the character.
    let view = presented
        .as_deref()
        .zip(own.as_deref())
        .and_then(|(presented, own)| Some(presented.0.current().body(own.0)?.player?.view));
    let third = (third_gun && !menu)
        .then_some(hands[0].aim)
        .flatten()
        .zip(view);
    let wanted_turn = third.map_or(Vec2::ZERO, |(aim, view)| {
        aim_turn(view, aim.transform_vector3(Vec3::NEG_Z))
    });
    if turned.0 != wanted_turn {
        turned.0 = wanted_turn;
    }
    let through = third.map(|(aim, _)| {
        let at = crate::scene::game_to_bevy().inverse() * Vec3::from(aim.translation);
        at.to_array()
    });
    if from_hand.0 != through {
        from_hand.0 = through;
    }
    hold_space.set_if_neq(vr::HoldSpace(third.is_some()));
    // In a lock, where the two blades grind (Bevy's space): between the
    // hand and the foe's chest.
    let lock_at = presented
        .as_deref()
        .zip(own.as_deref())
        .and_then(|(presented, own)| {
            let snapshot = presented.0.current();
            let lock = snapshot.body(own.0)?.fighter.as_ref()?.saber.lock?;
            let foe = snapshot.get(lock.enemy)?;
            Some(Vec3::from_array(foe.position) + Vec3::Z * LOCK_CHEST_M)
        });

    // The body.
    let now = body.map(|body| (body, who));
    if taken.body != now {
        if let Some((left, whose)) = taken.body.take()
            && let_body_go(whose, now)
        {
            show(left, &mut visibility, Visibility::Inherited);
        }
        taken.body = now;
    }
    // Shown, its head kept from the eye, its arms reaching for the
    // controllers (`body`), or hidden.
    if let Some((body, _)) = taken.body {
        let shown = if arms.drawn {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        show(body, &mut visibility, shown);
    }

    // The weapons.
    let mut kept = Vec::new();
    let mut guns = [None; 2];
    let mut blades = Vec::new();
    // Each hand's blades in the world (start, way): its first, and a
    // staff's other end (the 1:1 blades, `sim::Command::blades`).
    let mut held_blades: [[Option<(Vec3, Vec3)>; 2]; 2] = [[None; 2]; 2];
    // The right hand's blades as placed (start, end): the left hand's meet
    // them (`blades_collide`).
    let mut right_segments: Vec<(Vec3, Vec3)> = Vec::new();
    let mut touching = false;
    let mut lock_gaps: Vec<(usize, Option<f32>)> = Vec::new();
    let mut near = None;
    let mut clashed = None;
    let mut right_saber = false;
    let mut segments_now: [Vec<(Vec3, Vec3)>; 2] = Default::default();
    for (n, (in_hand, hand)) in held_hands.iter().zip(hands).enumerate() {
        let Some(in_hand) = in_hand else { continue };
        let (Some(grip), Some(grip_at)) = (grips[n], hand.grip) else {
            continue;
        };
        let Ok(parent) = parents.get(in_hand.root).map(ChildOf::parent) else {
            continue;
        };
        // Taken from its hand node (or hung there again by the weapons
        // code): its size there.
        let was = taken.weapons.get(&in_hand.root).copied();
        let scale = match was {
            Some(held) if parent == held.grip => held.scale,
            _ => {
                let Some(hung_from) = world(parent, &transforms, &parents) else {
                    continue;
                };
                let (scale, _, _) = hung_from.to_scale_rotation_translation();
                scale * in_hand.local.scale
            }
        };
        // A lit blade's way as drawn last frame, in the hilt's space.
        if let (Some(spec), Some(drawn)) = (in_hand.blade_spec, drawn.as_deref())
            && let Some(Some([from, tip])) = drawn.0.get(spec)
            && let Ok(hilt) = globals.get(in_hand.root)
        {
            let to_bevy = crate::scene::game_to_bevy();
            let (from, tip) = (to_bevy * *from, to_bevy * *tip);
            if from.distance(tip) >= MEASURE_FROM_M {
                blades.push((n, (tip - from).normalize_or_zero()));
                if let std::collections::hash_map::Entry::Vacant(entry) =
                    measured.0.entry(in_hand.root)
                {
                    let into = hilt.affine().inverse();
                    let start = into.transform_point3(from);
                    let way = into.transform_vector3(tip - from).normalize_or_zero();
                    info!(
                        "vr: a held blade measured: from {start:?} along {way:?} in its hilt (its model says {:?})",
                        in_hand.blade
                    );
                    entry.insert((start, way));
                }
            }
        }
        let holding = InHand {
            blade: measured.0.get(&in_hand.root).copied().or(in_hand.blade),
            ..*in_hand
        };
        // In a lock (`lock_pose`) a blade goes back to the body's hand,
        // the arms to the game's pose (`body`): the two blades meet as the
        // flat game's lock has them. The game still has them as drawn.
        // (Only with the own body shown, its arms found: else the blade
        // would go with the hidden body.)
        if lock_at.is_some()
            && in_hand.gun.is_none()
            && settings.lock_pose >= 0.5
            && arms.shown
            && arms.arms.is_some()
        {
            let to_bevy = crate::scene::game_to_bevy();
            let drawn_blade = |spec: Option<usize>| {
                let [from, tip] = (*drawn.as_deref()?.0.get(spec?)?)?;
                let (from, tip) = (to_bevy * from, to_bevy * tip);
                (from.distance(tip) >= MEASURE_FROM_M)
                    .then(|| (from, (tip - from).normalize_or_zero()))
            };
            let hilt = || {
                let hilt = globals.get(in_hand.root).ok()?.affine();
                let start = holding.blade.map_or(Vec3::ZERO, |(from, _)| from);
                let way = hilt
                    .transform_vector3(blade_way(&holding))
                    .normalize_or_zero();
                Some((hilt.transform_point3(start), way))
            };
            held_blades[n] = [
                drawn_blade(in_hand.blade_spec).or_else(hilt),
                drawn_blade(in_hand.second_spec),
            ];
            // How near the own blade comes to another's (the foe's), for
            // the log: in a lock they should meet.
            if let Some(drawn) = drawn.as_deref() {
                let ours = [in_hand.blade_spec, in_hand.second_spec];
                let segment = |spec: usize| {
                    let [from, tip] = (*drawn.0.get(spec)?)?;
                    Some((to_bevy * from, to_bevy * tip))
                };
                let nearest = ours
                    .iter()
                    .flatten()
                    .filter_map(|&spec| segment(spec))
                    .flat_map(|own| {
                        (0..drawn.0.len())
                            .filter(|spec| !ours.contains(&Some(*spec)))
                            .filter_map(segment)
                            .map(move |other| {
                                let (p, q) = closest_between(own, other);
                                q - p
                            })
                            .collect::<Vec<_>>()
                    })
                    .min_by(|a, b| a.length().total_cmp(&b.length()));
                if n == 0 || placed.lock_gap.is_none() {
                    placed.lock_gap = nearest.or(placed.lock_gap);
                }
                lock_gaps.push((n, nearest.map(Vec3::length)));
            }
            continue;
        }
        let side = if n == 0 { 1.0 } else { -1.0 };
        let Some(mut place) = place_in_hand(&holding, hand, &settings, scale, side) else {
            continue;
        };
        // The right hand's weapon, the left hand on it too: along both.
        let one_handed = place;
        if n == 0 {
            let forward_in = in_hand
                .gun
                .map_or_else(|| blade_way(&holding), |gun| gun.barrel);
            let forward = place.transform_vector3(forward_in).normalize_or_zero();
            let at: Vec3 = grip_at.translation.into();
            let left: Option<Vec3> = hands[1].grip.map(|grip| grip.translation.into());
            let free = held_hands[1].is_none() && !menu && settings.two_hands >= 0.5;
            let was = two_handed.0;
            // The quick wheel takes the left hand off the weapon.
            if !free || quick.open() || !controls.held(vr::Control::LeftGrip) {
                two_handed.0 = false;
            } else if controls.pressed(vr::Control::LeftGrip)
                && let Some(left) = left.filter(|left| {
                    from_line(
                        *left,
                        at - forward * GRAB_BACK_M,
                        at + forward * GRAB_REACH_M,
                    ) < GRAB_M
                })
            {
                two_handed.0 = true;
                two_handed.1 = Grip {
                    along: (left - at).dot(forward),
                    blade: in_hand.gun.is_none(),
                };
            }
            if two_handed.0 != was {
                info!("vr: two hands on the weapon: {}", two_handed.0);
            }
            // A lightsaber of one blade points as the right hand does, the
            // two hands held fast on its hilt as they took it: a hand
            // sliding along the hilt moves nothing, and across it the hilt
            // sits `two_hand_pivot` of the way to where the left hand has
            // it (1: turning about the left hand, 0: the right hand's
            // alone). A staff's or a gun's points along both hands.
            // A blade of one end (a lightsaber's, a sword's, a vibroblade's),
            // or a staff with only one of its blades lit; not a double-bladed
            // melee weapon, which is held along both hands as a staff is.
            let drawn_lit = in_hand
                .second_spec
                .and_then(|spec| drawn.as_deref()?.0.get(spec).copied().flatten())
                .is_some();
            let kept = &mut two_handed.2;
            if drawn_lit == kept.lit || in_hand.second_spec.is_none() {
                kept.against = 0.0;
                kept.lit = drawn_lit;
            } else {
                kept.against += time.delta_secs();
                if kept.against >= SECOND_LIT_S {
                    kept.lit = drawn_lit;
                    kept.against = 0.0;
                    info!("vr: the staff's second blade lit: {drawn_lit}");
                }
            }
            let second_lit = kept.lit;
            let double = doubles[0];
            let single_saber =
                in_hand.gun.is_none() && !second_lit && !(double && in_hand.second_spec.is_none());
            placed.left_staff = in_hand.gun.is_none() && !single_saber;
            if two_handed.0
                && let Some(left) = left
            {
                place = if single_saber {
                    Affine3A::from_translation(locked_shift(
                        at,
                        forward,
                        two_handed.1.along,
                        left,
                        settings.two_hand_pivot,
                    )) * place
                } else {
                    steadied(place, at, forward, left)
                };
            }
            // In a lock the blade is held on the foe's, following it as
            // the lock sways (`lock_pull` of the way from where the hand
            // points).
            if let Some(chest) = lock_at.filter(|_| in_hand.gun.is_none())
                && settings.lock_pull > 0.0
            {
                let to_bevy = crate::scene::game_to_bevy();
                let own = [in_hand.blade_spec, in_hand.second_spec];
                let hand_game = to_bevy.inverse() * at;
                let grind = drawn
                    .as_deref()
                    .into_iter()
                    .flat_map(|drawn| drawn.0.iter().enumerate())
                    .filter(|(spec, _)| !own.contains(&Some(*spec)))
                    .filter_map(|(_, blade)| *blade)
                    .filter(|[hilt, tip]| from_line(chest, *hilt, *tip) < LOCK_BLADE_M)
                    .min_by(|a, b| {
                        from_line(chest, a[0], a[1]).total_cmp(&from_line(chest, b[0], b[1]))
                    })
                    .map(|[hilt, tip]| {
                        let along = tip - hilt;
                        let t = ((hand_game - hilt).dot(along) / along.length_squared().max(1e-6))
                            .clamp(LOCK_ALONG.0, LOCK_ALONG.1);
                        hilt + along * t
                    })
                    .unwrap_or(chest);
                let grind = to_bevy * grind;
                let forward = place.transform_vector3(forward_in).normalize_or_zero();
                let toward = (grind - at).normalize_or_zero();
                let pulled = forward.slerp(toward, settings.lock_pull.min(1.0));
                place = aimed(place, at, forward, pulled);
            }
            // Where the left hand took it, as it stands now.
            if two_handed.0 {
                let took = at + forward * two_handed.1.along;
                placed.left_on =
                    Some(place.transform_point3(one_handed.inverse().transform_point3(took)));
            }
        }
        // Two blades of the own (one in each hand): the left's turned about
        // its hand off the right's rather than through it.
        if in_hand.gun.is_none() {
            let drawn = drawn.as_deref();
            if n == 1 && settings.blades_collide >= 0.5 && !right_segments.is_empty() {
                let ours = blade_segments(&holding, place, drawn);
                // Where the hand would have it, before it is turned off the
                // other: how fast it came at it.
                let wanted = ours.clone();
                // Near enough to have passed through since last frame at
                // up to `blades_collide_speed`.
                let reach = BLADES_TOUCH_M + settings.blades_collide_speed * time.delta_secs();
                let nearest = nearest_between(&ours, &right_segments);
                let was = taken.parted.or(taken
                    .near
                    .filter(|_| nearest.is_some_and(|(distance, _)| distance < reach)));
                // Pushed through to the other side, still held back within
                // `blades_part_speed` of it.
                let part_reach =
                    BLADES_TOUCH_M + settings.blades_part_speed * time.delta_secs().max(1.0 / 90.0);
                if let Some((parted, way)) = parted(
                    place,
                    grip_at.translation.into(),
                    (&ours, &right_segments),
                    (was, part_reach.max(reach)),
                ) {
                    place = parted;
                    taken.parted = Some(way);
                    touching = true;
                }
                let ours = blade_segments(&holding, place, drawn);
                near = match nearest_between(&ours, &right_segments) {
                    Some((distance, way)) if distance < reach => Some(way),
                    _ => None,
                };
                // Touching: where, and how fast they came together there
                // (each blade's point there against last frame's blade).
                if let Some((p, q)) = nearest_points(&ours, &right_segments)
                    .filter(|(p, q)| touching || p.distance(*q) <= BLADES_TOUCH_M * 1.5)
                {
                    let dt = time.delta_secs().max(1e-3);
                    let moved = |point: Vec3, was: &[(Vec3, Vec3)]| {
                        was.iter()
                            .map(|&segment| point - closest_between(segment, (point, point)).0)
                            .min_by(|a, b| a.length().total_cmp(&b.length()))
                            .unwrap_or(Vec3::ZERO)
                    };
                    let p_wanted = nearest_points(&wanted, &[(q, q)]).map_or(p, |(p, _)| p);
                    let speed = (moved(p_wanted, &taken.last_segments[1])
                        - moved(q, &taken.last_segments[0]))
                    .length()
                        / dt;
                    clashed = Some(Clash {
                        at: (p + q) / 2.0,
                        normal: (p - q).normalize_or_zero(),
                        sabers: [right_saber, holding.blade_spec.is_some()],
                        speed,
                    });
                }
                segments_now[1] = wanted;
            }
            if n == 0 {
                right_segments = blade_segments(&holding, place, drawn);
                right_saber = holding.blade_spec.is_some();
                segments_now[0] = right_segments.clone();
            }
        }
        // How it is held, for the body's hand.
        let roll = in_hand.gun.is_none().then(|| {
            let way = place
                .transform_vector3(blade_way(&holding))
                .normalize_or_zero();
            (Vec3::from(place.translation), way)
        });
        placed.hooks[n] = Some(Holding {
            // (A weapon of the other hand's hangs from that one's.)
            hook: (arms.arms.filter(|_| each.crossed))
                .and_then(|arms| arms[n].hook)
                .unwrap_or(in_hand.hand),
            root: in_hand.root,
            grip,
            place,
            local: in_hand.local.compute_affine(),
            roll: roll.filter(|(_, way)| *way != Vec3::ZERO),
            melee: in_hand.gun.is_none() && in_hand.blade_spec.is_none(),
            // (The right hand's as kept steady, `SecondLit`.)
            single_staff: in_hand.second_spec.is_some_and(|spec| {
                if n == 0 {
                    !two_handed.2.lit
                } else {
                    drawn
                        .as_deref()
                        .and_then(|drawn| drawn.0.get(spec).copied().flatten())
                        .is_none()
                }
            }),
        });
        taken.weapons.insert(
            in_hand.root,
            Held {
                grip,
                hand: in_hand.hand,
                local: in_hand.local,
                scale,
            },
        );
        // Hung from the controller's grip, at the place there.
        if parent != grip {
            commands.entity(in_hand.root).insert(ChildOf(grip));
        }
        let local = Transform::from_matrix((grip_at.inverse() * place).into());
        if let Ok(mut transform) = transforms.get_mut(in_hand.root)
            && *transform != local
        {
            *transform = local;
        }
        let shown = if menu {
            Visibility::Hidden
        } else {
            Visibility::Visible
        };
        show(in_hand.root, &mut visibility, shown);
        kept.push(in_hand.root);
        if in_hand.gun.is_none() {
            // A lightsaber's blade where it was drawn (a frame ago); a
            // melee weapon's (or a blade not drawn yet) from its hilt.
            let drawn_blade = |spec: Option<usize>| {
                let [from, tip] = (*drawn.as_deref()?.0.get(spec?)?)?;
                let to_bevy = crate::scene::game_to_bevy();
                let (from, tip) = (to_bevy * from, to_bevy * tip);
                (from.distance(tip) >= MEASURE_FROM_M)
                    .then(|| (from, (tip - from).normalize_or_zero()))
            };
            let hilt = || {
                let start = holding.blade.map_or(Vec3::ZERO, |(from, _)| from);
                let way = place
                    .transform_vector3(blade_way(&holding))
                    .normalize_or_zero();
                (place.transform_point3(start), way)
            };
            held_blades[n] = [
                drawn_blade(in_hand.blade_spec).or_else(|| Some(hilt())),
                drawn_blade(in_hand.second_spec),
            ];
        }
        guns[n] = in_hand.gun.map(|axes| {
            let muzzle = place.transform_point3(axes.muzzle);
            let barrel = place.transform_vector3(axes.barrel).normalize_or_zero();
            (muzzle, barrel)
        });
        if n == 0 {
            placed.gun = guns[0].map(|(muzzle, barrel)| {
                let grip = Vec3::from(place.translation);
                // From a little behind the grip (the stock, the hand).
                let back = grip - barrel * (muzzle - grip).dot(barrel).abs().max(0.1) * 0.25;
                (back, muzzle)
            });
        }
    }
    if !touching {
        taken.parted = None;
    }
    taken.near = near;
    // The weapons in the headset's hands, away from the model: covered
    // with it in stealth (`stealth_view`).
    if let Some(mut away) = away {
        let now: Vec<(sim::SimId, Entity)> = who
            .map(|who| kept.iter().map(|&root| (who, root)).collect())
            .unwrap_or_else(Vec::new);
        if away.0 != now {
            away.0 = now;
        }
    }
    taken.last_segments = segments_now;
    clash.0 = clashed;
    let let_go: Vec<Entity> = (taken.weapons.keys())
        .filter(|weapon| !kept.contains(weapon))
        .copied()
        .collect();
    for weapon in let_go {
        let Some(held) = taken.weapons.remove(&weapon) else {
            continue;
        };
        // Its hand node gone with the scene it was in (an area left, a
        // minigame come: the Hawk's turret), the weapon hung from the
        // controller outlived it: it goes too. Put back on the hand that is
        // no more, it stood loose in the next scene, in the view (a rifle
        // across the turret's cockpit).
        if globals.get(held.hand).is_err() {
            commands.entity(weapon).try_despawn();
            continue;
        }
        // Back on its hand node where the weapons code hangs it, unless
        // that code hung it elsewhere since.
        if parents.get(weapon).map(ChildOf::parent).ok() == Some(held.grip) {
            commands
                .entity(weapon)
                .insert((ChildOf(held.hand), held.local));
        }
        show(weapon, &mut visibility, Visibility::Inherited);
    }
    // Which way the held blades point as drawn, in their controller's aim
    // (-Z where it points, +Y its top), now and then.
    logged.0 += time.delta_secs();
    let log_now = logged.0 >= LOG_EVERY_S;
    if log_now {
        logged.0 = 0.0;
    }
    taken.lock_logged += time.delta_secs();
    if !lock_gaps.is_empty() && taken.lock_logged >= 0.5 {
        taken.lock_logged = 0.0;
        for (n, gap) in &lock_gaps {
            info!(
                "vr: in a lock, the {} hand's blade comes {} from the nearest other blade",
                ["right", "left"][*n],
                gap.map_or("(none drawn)".to_string(), |gap| format!("{gap:.3} m"))
            );
        }
        // The two lock frames as the game has them, and where the body's
        // right hand is drawn: whether the own pose follows the lock.
        let frames = presented
            .as_deref()
            .zip(own.as_deref())
            .and_then(|(presented, own)| {
                let snapshot = presented.0.current();
                let mine = snapshot.body(own.0)?.fighter.as_ref()?.saber.lock?;
                let theirs = snapshot.get(mine.enemy)?.fighter.as_ref()?.saber.lock?;
                Some((mine.anim, mine.frame, theirs.anim, theirs.frame))
            });
        let hand = arms
            .arms
            .and_then(|both| globals.get(both[0].hand).ok())
            .map(|hand| hand.translation());
        info!(
            "vr: in a lock, frames (own anim, frame, foe anim, frame) {frames:?}; the body's right hand at {hand:?}"
        );
    }
    if log_now && !blades.is_empty() {
        for (n, way) in &blades {
            if let Some(aim) = hands[*n].aim {
                let along = aim.inverse().transform_vector3(*way).normalize_or_zero();
                info!(
                    "vr: the {} hand's blade as drawn points {along:?} in its controller's aim (wanted {:?})",
                    ["right", "left"][*n],
                    Quat::from_rotation_x(settings.saber_angle.to_radians()) * Vec3::NEG_Z
                );
            }
        }
    }
    measured.0.retain(|hilt, _| kept.contains(hilt));

    // The shots, and the lasers along them.
    // A gun in hand (`InHand::gun`: the sim's hand holds a blaster) aims;
    // not only while the game shows a blaster's crosshair, which it does
    // not for every character.
    let crosshair = aim.and_then(|aim| aim.0).map(|look| look.from);
    let aiming = !menu && taken.body.is_some();
    let aimed = guns.map(|gun| gun.filter(|_| aiming).zip(crosshair));
    // The left hand casts the Force, whatever it holds (a staff, a two-
    // handed weapon, a blade): it is sent as the left hand
    // (`sim::Command::left_hand`), from the aim pose along where it points.
    // A gun in it sends its barrel instead (its shots).
    let casting = (taken.body.is_some() && !menu)
        .then_some(hands[1].aim)
        .flatten()
        .zip(crosshair)
        .map(|(aim, crosshair)| {
            let (_, turn, at) = aim.to_scale_rotation_translation();
            hand_aim(at, turn * Vec3::NEG_Z, crosshair)
        });
    if let Some(mut camera_aim) = camera_aim {
        let aims_sent = aimed.map(|aimed| {
            aimed.map(|((muzzle, barrel), crosshair)| hand_aim(muzzle, barrel, crosshair))
        });
        // Which hand holds the sim's main weapon: the left one's drawn alone
        // is that, and so is one there while both are crossed (`draw_each`):
        // its gun's shots, its blades.
        let left_main = each.left_alone() || each.both_crossed();
        let mut sent = aims_sent;
        if each.both_crossed() {
            sent.swap(0, 1);
        } else if left_main {
            sent[0] = sent[1];
        }
        sent[1] = sent[1].or(casting);
        // What the shots leave from, now and then (for a character whose
        // shots still follow the head).
        if log_now && (guns[0].is_some() || held_hands[0].is_some()) {
            info!(
                "vr: aiming {who:?}: right hand holds {}, gun axes {}, crosshair {}, sent {}",
                held_hands[0].is_some(),
                guns[0].is_some(),
                crosshair.is_some(),
                sent[0].is_some(),
            );
        }
        camera_aim.2 = sent;
        // The 1:1 blades by the sim's blade slots: the right hand's first
        // blade, then a staff's other end or the left hand's blade.
        let one_to_one = settings.one_to_one >= 0.5 && !menu && taken.body.is_some();
        let [right, left] = held_blades;
        let slots = if left_main {
            [left[0], left[1].or(right[0])]
        } else {
            [right[0], right[1].or(left[0])]
        };
        camera_aim.3 = if one_to_one {
            slots.map(|slot| {
                slot.zip(crosshair)
                    .map(|((at, way), crosshair)| hand_aim(at, way, crosshair))
            })
        } else {
            [None; 2]
        };
    }
    let lines: [Option<Transform>; 2] = std::array::from_fn(|n| {
        let ((muzzle, barrel), _) = aimed[n]?;
        let into = world(aims[n]?, &transforms, &parents)?.inverse();
        let toward = into.transform_vector3(barrel).normalize_or_zero();
        let from = into.transform_point3(muzzle);
        Some(Transform::from_translation(from).looking_to(toward, Vec3::Y))
    });
    if gun_line.0 != lines[0] {
        gun_line.0 = lines[0];
    }
    let lasers = lines.map(|line| line.filter(|_| settings.aim_laser >= 0.5));
    if laser.aims != lasers {
        laser.aims = lasers;
    }
    *places = placed;
}

/// Whether the body we hid for `whose` eyes is shown again, now that the
/// eyes are `now`'s (a body and whose): not when the same character only
/// moved into another body (its armour's, a new area's), which the game
/// hid as it left it; yes when another character took the eyes, or no one
/// has them.
fn let_body_go(whose: Option<sim::SimId>, now: Option<(Entity, Option<sim::SimId>)>) -> bool {
    !matches!(now, Some((_, who)) if who == whose)
}

/// Where `in_hand` stands held by `hand` (Bevy's space), drawn `scale`
/// times its model's size, if the
/// controller is tracked: a gun's grip at the controller's grip, its
/// barrel along the controller's aim (tipped up by `gun_pitch`); anything
/// else by its middle at the grip, its blade (a hilt's, else its +Z, as a
/// KOTOR weapon hangs) `saber_angle` up from the controller's aim (90:
/// straight up as the controller points level). The aim pose turns both:
/// held by the grip pose's turn, a hilt pointed back at the player.
fn place_in_hand(
    in_hand: &InHand,
    hand: Hand,
    settings: &VrSettings,
    scale: Vec3,
    side: f32,
) -> Option<Affine3A> {
    let grip = hand.grip.or(hand.aim)?;
    let (_, _, at) = grip.to_scale_rotation_translation();
    let (_, aim_turn, _) = hand.aim.unwrap_or(grip).to_scale_rotation_translation();
    // A gun (and the hand on it) `gun_down` lower and `gun_out` further out
    // (`side`: right +1, left -1) than the controller's grip.
    let at = match in_hand.gun {
        Some(_) => at + aim_turn * Vec3::new(side * settings.gun_out, -settings.gun_down, 0.0),
        None => at,
    };
    let (tip, model) = match in_hand.gun {
        Some(gun) => (settings.gun_pitch, model_turn(gun.barrel, gun.up)),
        None => {
            let blade = blade_way(in_hand);
            (
                settings.saber_angle,
                model_turn(blade, blade.any_orthonormal_vector()),
            )
        }
    };
    // A melee weapon (no lightsaber's blade, no gun) turned about the
    // hand's up by `MELEE_TURN`: its model's longest way can run either
    // way from the grip.
    let melee = in_hand.gun.is_none() && in_hand.blade.is_none();
    let about_up = if melee { MELEE_TURN } else { 0.0 };
    // Turned round, its blade is tipped the other way about the hand's
    // side, so it leans forward from the hand by `saber_angle` as a
    // lightsaber's does (70: 20 degrees ahead of straight up), not back.
    let tip = if about_up.to_radians().cos() < 0.0 {
        180.0 - tip
    } else {
        tip
    };
    let turn = aim_turn
        * Quat::from_rotation_y(about_up.to_radians())
        * Quat::from_rotation_x(tip.to_radians());
    Some(
        Affine3A::from_rotation_translation(turn * model, at)
            * Affine3A::from_scale(scale)
            * Affine3A::from_translation(-in_hand.middle),
    )
}

/// How far `point` is from the line from `from` to `to`.
/// How near two of the own blades come before they touch (metres, their
/// middles': a lightsaber's glow, a sword's flat).
const BLADES_TOUCH_M: f32 = 0.045;
/// A nearest point this share of a blade's length from either end is at
/// its end (`parted`: gone round it, not through it).
const END_SHARE: f32 = 0.02;
/// A melee weapon's blade's length from its grip (metres; its model's own
/// length is not known).
const MELEE_BLADE_M: f32 = 0.75;
/// The most a blade is turned off another in a frame (radians).
const MOST_PARTED: f32 = 0.6;

/// A held weapon's blades placed at `place` (start, end; Bevy's space): a
/// lit lightsaber's first as long as it was drawn, a staff's second as it
/// was drawn, a melee weapon's from its grip `MELEE_BLADE_M` along its
/// longest way. An unlit lightsaber has none.
fn blade_segments(
    holding: &InHand,
    place: Affine3A,
    drawn: Option<&crate::scene::DrawnBlades>,
) -> Vec<(Vec3, Vec3)> {
    let to_bevy = crate::scene::game_to_bevy();
    let drawn_of = |spec: Option<usize>| {
        let [from, tip] = (*drawn?.0.get(spec?)?)?;
        Some((to_bevy * from, to_bevy * tip))
    };
    let way = place
        .transform_vector3(blade_way(holding))
        .normalize_or_zero();
    let mut segments = Vec::new();
    match holding.blade_spec {
        Some(spec) => {
            if let Some((from, tip)) = drawn_of(Some(spec)) {
                let start = place.transform_point3(holding.blade.map_or(Vec3::ZERO, |(at, _)| at));
                segments.push((start, start + way * from.distance(tip)));
            }
        }
        None => {
            let start = Vec3::from(place.translation);
            segments.push((start, start + way * MELEE_BLADE_M));
        }
    }
    segments.extend(drawn_of(holding.second_spec));
    segments.retain(|(a, b)| a.distance(*b) > 0.05 && a.is_finite() && b.is_finite());
    segments
}

/// The left weapon at `place`, held at `pivot`, turned about it so its
/// blades (`ours`) stand `BLADES_TOUCH_M` off the right's (`theirs`): and
/// the way they were pushed apart. Once touching, a blade keeps to the side
/// it met the other from (`was`), not passing through: found on the other
/// side within `reach` (as near as a blade passing through since the last
/// frame comes), it is pushed back; further off, they have come apart
/// (pulled away round the other's end, the way between them turns without
/// either passing through). None when apart.
fn parted(
    place: Affine3A,
    pivot: Vec3,
    (ours, theirs): (&[(Vec3, Vec3)], &[(Vec3, Vec3)]),
    (was, reach): (Option<Vec3>, f32),
) -> Option<(Affine3A, Vec3)> {
    // How far the weapon is turned so far (from `place`).
    let mut turn = Affine3A::IDENTITY;
    let mut pushed = None;
    for _ in 0..3 {
        let mut moved = false;
        for &(a0, a1) in ours {
            for &(b0, b1) in theirs {
                let (a0, a1) = (turn.transform_point3(a0), turn.transform_point3(a1));
                let (p, q) = closest_between((a0, a1), (b0, b1));
                let apart = p - q;
                let distance = apart.length();
                let mut way = apart
                    .try_normalize()
                    .unwrap_or_else(|| (a1 - a0).cross(b1 - b0).try_normalize().unwrap_or(Vec3::Y));
                // Met from one side: kept on it.
                let mut short = BLADES_TOUCH_M - distance;
                if let Some(was) = was.or(pushed)
                    && way.dot(was) < 0.0
                {
                    // Gone round the other's end (a nearest point at a
                    // blade's end), or too far over: apart, not through.
                    let inside = |point: Vec3, (from, to): (Vec3, Vec3)| {
                        let along = to - from;
                        let share = (point - from).dot(along) / along.length_squared().max(1e-9);
                        (END_SHARE..=1.0 - END_SHARE).contains(&share)
                    };
                    if distance >= reach || !inside(p, (a0, a1)) || !inside(q, (b0, b1)) {
                        continue;
                    }
                    way = -way;
                    short = BLADES_TOUCH_M + distance;
                }
                if short <= 0.0 {
                    continue;
                }
                let arm = p - pivot;
                let reach = arm.length();
                let Some(axis) = arm.cross(way).try_normalize() else {
                    continue;
                };
                if reach < 0.05 {
                    continue;
                }
                let angle = (short / reach).min(MOST_PARTED);
                turn = Affine3A::from_translation(pivot)
                    * Affine3A::from_quat(Quat::from_axis_angle(axis, angle))
                    * Affine3A::from_translation(-pivot)
                    * turn;
                pushed = Some(way);
                moved = true;
            }
        }
        if !moved {
            break;
        }
    }
    pushed.map(|way| (turn * place, way))
}

/// How near two sets of blades come, and the way from the second's to the
/// first's there.
fn nearest_between(ours: &[(Vec3, Vec3)], theirs: &[(Vec3, Vec3)]) -> Option<(f32, Vec3)> {
    ours.iter()
        .flat_map(|&a| theirs.iter().map(move |&b| closest_between(a, b)))
        .filter_map(|(p, q)| Some(((p - q).length(), (p - q).try_normalize()?)))
        .min_by(|a, b| a.0.total_cmp(&b.0))
}

/// The nearest points of two sets of blades (on the first's, the second's).
fn nearest_points(ours: &[(Vec3, Vec3)], theirs: &[(Vec3, Vec3)]) -> Option<(Vec3, Vec3)> {
    ours.iter()
        .flat_map(|&a| theirs.iter().map(move |&b| closest_between(a, b)))
        .min_by(|(p1, q1), (p2, q2)| p1.distance(*q1).total_cmp(&p2.distance(*q2)))
}

/// The sparks of two blades meeting, where the own blades touch: the ones a
/// lightsaber makes on a wall (`blade_fx`), made afresh each client frame
/// where they touch now, as a wall's are.
const CLASH_SPARKS: &str = crate::blade_fx::WALL_EFFECT;
/// Game units a metre.
const UNIT: f32 = asset_ja::UNIT;
/// Sparks again at most this often while the blades touch (s: a client
/// frame, a sixtieth of a second).
const SPARK_EVERY_S: f32 = 1.0 / 60.0;
/// Two melee blades clang when they come together at least this fast
/// (metres a second), and again only after `CLANG_GAP_S`.
const CLANG_SPEED: f32 = 2.0;
const CLANG_GAP_S: f32 = 0.4;

/// The own two held blades touching (`OwnClash`): a lightsaber among them
/// sparks there as on a wall; two melee blades meeting fast clang, as a
/// parry does (the weapon's `clash` sound), not again for a moment.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(super) fn own_clash_fx(
    clash: Res<OwnClash>,
    held: Option<Res<OwnHeld>>,
    presented: Option<Res<crate::sim_host::PresentedSnapshot>>,
    swap: Option<Res<crate::sim_host::SceneSwap>>,
    kotor: Option<Res<crate::weapon_sounds::WeaponSounds>>,
    time: Res<Time>,
    (bursts, cues, settings): (
        Option<ResMut<crate::fight_effects::Bursts>>,
        Option<ResMut<crate::sound::Cues>>,
        Res<super::VrSettings>,
    ),
    mut since: Local<(f32, f32)>,
) {
    since.0 += time.delta_secs();
    since.1 += time.delta_secs();
    let (Some(clash), Some(presented)) = (clash.0, presented) else {
        return;
    };
    // Game space: in metres (`HookVisual`'s place), in units (sounds,
    // JA's bursts).
    let at = crate::scene::game_to_bevy().inverse() * clash.at;
    let units = at / UNIT;
    let normal = crate::scene::game_to_bevy().inverse() * clash.normal;
    let ms = crate::sim_host::view_ms(&presented.0) as f32;
    if settings.own_blade_sparks >= 0.5 && clash.sabers.contains(&true) && since.0 >= SPARK_EVERY_S
    {
        since.0 = 0.0;
        if let Some(mut bursts) = bursts {
            bursts.0.push(crate::fight_effects::Burst {
                effect: CLASH_SPARKS,
                at: units,
                normal: normal.try_normalize().unwrap_or(Vec3::Z),
                ms,
                times: 1,
                axis: None,
            });
        }
    }
    if settings.own_blade_clang >= 0.5
        && !clash.sabers.contains(&true)
        && clash.speed >= CLANG_SPEED
        && since.1 >= CLANG_GAP_S
    {
        since.1 = 0.0;
        let current = presented.0.current();
        let name = held
            .as_deref()
            .and_then(|held| held.who)
            .zip(kotor.as_deref())
            .zip(swap.as_deref())
            .and_then(|((who, kotor), swap)| {
                let entity = crate::cast::entity(current, who)?;
                let objects = sim::Instances::in_snapshot(&swap.level, current);
                let row = kotor.row(entity, current, &objects)?;
                let mut rng = asset_ja::fx::Rng((ms as i32).wrapping_mul(31));
                kotor
                    .clash(row, &mut rng)
                    .or_else(|| kotor.parry(row, &mut rng))
            });
        info!(
            "vr: the own blades met at {:.1} m/s: {}",
            clash.speed,
            name.as_deref().unwrap_or("(no clash sound for the weapon)")
        );
        if let (Some(name), Some(mut cues)) = (name, cues) {
            cues.0.push(crate::sound::Cue {
                channel: audio::Channel::Weapon,
                ..crate::sound::Cue::at(name, units, ms)
            });
        }
    }
}

/// The nearest points of two segments (on the first, on the second).
fn closest_between((a0, a1): (Vec3, Vec3), (b0, b1): (Vec3, Vec3)) -> (Vec3, Vec3) {
    let (d1, d2, r) = (a1 - a0, b1 - b0, a0 - b0);
    let (a, e, f) = (d1.dot(d1), d2.dot(d2), d2.dot(r));
    let eps = 1e-9;
    let (s, t) = if a <= eps && e <= eps {
        (0.0, 0.0)
    } else if a <= eps {
        (0.0, (f / e).clamp(0.0, 1.0))
    } else {
        let c = d1.dot(r);
        if e <= eps {
            ((-c / a).clamp(0.0, 1.0), 0.0)
        } else {
            let b = d1.dot(d2);
            let denom = a * e - b * b;
            let mut s = if denom > eps {
                ((b * f - c * e) / denom).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let mut t = (b * s + f) / e;
            if t < 0.0 {
                t = 0.0;
                s = (-c / a).clamp(0.0, 1.0);
            } else if t > 1.0 {
                t = 1.0;
                s = ((b - c) / a).clamp(0.0, 1.0);
            }
            (s, t)
        }
    };
    (a0 + d1 * s, b0 + d2 * t)
}

fn from_line(point: Vec3, from: Vec3, to: Vec3) -> f32 {
    let along = to - from;
    let t = ((point - from).dot(along) / along.length_squared().max(f32::EPSILON)).clamp(0.0, 1.0);
    point.distance(from + along * t)
}

/// How far a single saber's hilt moves with both hands on it: the left
/// hand took it `along` metres ahead of the right grip `at` (on the blade's
/// `forward`), and is at `left` now. Its sliding along the hilt is dropped,
/// and across it the hilt goes `pivot` of the way to it.
fn locked_shift(at: Vec3, forward: Vec3, along: f32, left: Vec3, pivot: f32) -> Vec3 {
    let off = left - (at + forward * along);
    (off - forward * off.dot(forward)) * pivot.clamp(0.0, 1.0)
}

/// A weapon placed at `place`, held at `at` pointing `forward`, turned
/// about `at` to point `way` (not the other way along it, as `steadied`
/// may).
fn aimed(place: Affine3A, at: Vec3, forward: Vec3, way: Vec3) -> Affine3A {
    if forward == Vec3::ZERO || way == Vec3::ZERO {
        return place;
    }
    let turn = Quat::from_rotation_arc(forward, way.normalize());
    Affine3A::from_translation(at)
        * Affine3A::from_quat(turn)
        * Affine3A::from_translation(-at)
        * place
}

/// A weapon placed at `place`, held at `at` pointing `forward`, turned
/// about `at` to point along the line through `at` and the other hand at
/// `left` (whichever way along it is nearer its own).
fn steadied(place: Affine3A, at: Vec3, forward: Vec3, left: Vec3) -> Affine3A {
    let apart = left - at;
    if apart.length() < STEADY_FROM_M || forward == Vec3::ZERO {
        return place;
    }
    let mut way = apart.normalize();
    if way.dot(forward) < 0.0 {
        way = -way;
    }
    let turn = Quat::from_rotation_arc(forward, way);
    Affine3A::from_translation(at)
        * Affine3A::from_quat(turn)
        * Affine3A::from_translation(-at)
        * place
}

/// Which way a held weapon's blade runs in its own space: its hilt's first
/// blade's way, away from where it is held (a way pointing back into the
/// hilt is turned round); else its longest way to its far end (a sword's
/// or a vibroblade's blade: `InHand::reach`); else +Z.
fn blade_way(in_hand: &InHand) -> Vec3 {
    match in_hand.blade {
        Some((from, way)) if (from - in_hand.middle).dot(way) < 0.0 => -way,
        Some((_, way)) => way,
        None => in_hand.reach.unwrap_or(Vec3::Z),
    }
}

/// The turn that brings a model's `forward` to -Z and its `up` to +Y.
fn model_turn(forward: Vec3, up: Vec3) -> Quat {
    let forward = forward.normalize_or(Vec3::NEG_Z);
    let up = up
        .reject_from_normalized(forward)
        .normalize_or(forward.any_orthonormal_vector());
    // The model's axes for -Z, +Y and +X; their turn's inverse.
    let side = forward.cross(up);
    Quat::from_mat3(&Mat3::from_cols(side, up, -forward)).inverse()
}

/// Where `entity` stands this frame (Bevy's space), from its and its
/// ancestors' transforms as they stand now (`GlobalTransform` is the last
/// frame's until they propagate).
fn world(
    entity: Entity,
    transforms: &Query<&mut Transform>,
    parents: &Query<&ChildOf>,
) -> Option<Affine3A> {
    let mut place = transforms.get(entity).ok()?.compute_affine();
    let mut at = entity;
    while let Ok(parent) = parents.get(at) {
        at = parent.parent();
        place = transforms.get(at).ok()?.compute_affine() * place;
    }
    Some(place)
}

fn show(entity: Entity, visibility: &mut Query<&mut Visibility>, shown: Visibility) {
    if let Ok(mut visibility) = visibility.get_mut(entity) {
        visibility.set_if_neq(shown);
    }
}

/// A hand at `at` aiming `toward` (Bevy's space) as the sim takes it, off
/// `crosshair` (metres, the game's Z-up space).
pub(super) fn hand_aim(at: Vec3, toward: Vec3, crosshair: [f32; 3]) -> sim::HandAim {
    let to_game = crate::scene::game_to_bevy().inverse();
    let at = to_game * at;
    let toward = (to_game * toward).normalize_or_zero();
    let step = sim::combat::mind::AIM_STEP * collision::UNIT;
    let from =
        std::array::from_fn(|i| ((at[i] - crosshair[i]) / step).round().clamp(-127.0, 127.0) as i8);
    let pitch = (-toward.z).clamp(-1.0, 1.0).asin().to_degrees();
    let yaw = toward.y.atan2(toward.x).to_degrees();
    let [pitch, yaw, _] = sim::moves::view_angles(pitch, yaw);
    sim::HandAim {
        from,
        angles: [pitch, yaw],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_view_turns_toward_where_the_controller_points() {
        let to_bevy = crate::scene::game_to_bevy();
        // Looking along the game's +X; the controller points to the left
        // (+Y): turn left (x < 0), no pitch.
        let left = aim_turn([0.0, 0.0, 0.0], to_bevy * Vec3::Y);
        assert!((left.x + 90.0 * AIM_GAIN).abs() < 1e-3, "{left:?}");
        assert!(left.y.abs() < 1e-3, "{left:?}");
        // Pointing down 30 degrees ahead: look down (y > 0).
        let down = Vec3::new(30f32.to_radians().cos(), 0.0, -30f32.to_radians().sin());
        let turn = aim_turn([0.0, 0.0, 0.0], to_bevy * down);
        assert!((turn.y - 30.0 * AIM_GAIN).abs() < 1e-3, "{turn:?}");
        // Across the back: the short way (from yaw 170 to -170 is 20 left).
        let behind = Vec3::new(
            (-170f32).to_radians().cos(),
            (-170f32).to_radians().sin(),
            0.0,
        );
        let turn = aim_turn([0.0, 170.0, 0.0], to_bevy * behind);
        assert!((turn.x + 20.0 * AIM_GAIN).abs() < 1e-3, "{turn:?}");
    }

    #[test]
    fn crossing_blades_part() {
        // The right's blade along x through the origin; the left's held at
        // (0, -0.5, 0.3) pointing up through it.
        let theirs = [(Vec3::new(-1.0, 0.0, 0.0), Vec3::new(1.0, 0.0, 0.0))];
        let pivot = Vec3::new(0.0, -0.5, 0.01);
        let ours = [(pivot, pivot + Vec3::Y * 1.0)];
        let (place, way) =
            parted(Affine3A::IDENTITY, pivot, (&ours, &theirs), (None, 0.1)).unwrap();
        let (a0, a1) = (
            place.transform_point3(ours[0].0),
            place.transform_point3(ours[0].1),
        );
        let (p, q) = closest_between((a0, a1), theirs[0]);
        assert!(p.distance(q) >= BLADES_TOUCH_M - 1e-3, "{}", p.distance(q));
        // Pushed toward the side it stood on (+z), and its hand still there.
        assert!(way.z > 0.9, "{way:?}");
        assert!(place.transform_point3(pivot).distance(pivot) < 1e-5);
        // Apart, nothing.
        let far = [(Vec3::new(0.0, 0.0, 0.5), Vec3::new(0.0, 1.0, 0.5))];
        assert!(parted(Affine3A::IDENTITY, far[0].0, (&far, &theirs), (None, 0.1)).is_none());
        // Pushed through from the other side, it stays where it met.
        let (_, kept) = parted(
            Affine3A::IDENTITY,
            pivot,
            (&ours, &theirs),
            (Some(Vec3::NEG_Z), 0.1),
        )
        .unwrap();
        assert!(kept.z < -0.9, "{kept:?}");
        // Pulled apart round the other's end, well off it on the other
        // side: no longer held to the side it met from.
        let off = [(Vec3::new(0.0, 0.0, 0.3), Vec3::new(0.0, 1.0, 0.3))];
        assert!(
            parted(
                Affine3A::IDENTITY,
                off[0].0,
                (&off, &theirs),
                (Some(Vec3::NEG_Z), 0.1)
            )
            .is_none()
        );
    }

    #[test]
    fn a_held_hilt_ignores_the_left_hand_sliding_along_it() {
        let forward = Vec3::NEG_Z;
        // Taken 0.2 m ahead; the left hand slid 0.1 m further along.
        let slid = locked_shift(Vec3::ZERO, forward, 0.2, Vec3::new(0.0, 0.0, -0.3), 1.0);
        assert!(slid.length() < 1e-6, "{slid:?}");
        // Moved 0.1 m across: all of it about the left hand, half between.
        let across = Vec3::new(0.1, 0.0, -0.2);
        assert!(
            (locked_shift(Vec3::ZERO, forward, 0.2, across, 1.0) - Vec3::X * 0.1).length() < 1e-6
        );
        assert!(
            (locked_shift(Vec3::ZERO, forward, 0.2, across, 0.5) - Vec3::X * 0.05).length() < 1e-6
        );
        assert!(locked_shift(Vec3::ZERO, forward, 0.2, across, 0.0).length() < 1e-6);
    }

    #[test]
    fn two_hands_point_the_weapon_along_both() {
        // A rifle held at the right grip pointing ahead (-Z), the left hand
        // up and to the left ahead of it: it points at the left hand.
        let at = Vec3::new(0.2, 1.2, 0.0);
        let place = Affine3A::from_translation(at);
        let left = at + Vec3::new(-0.2, 0.2, -0.4);
        let turned = steadied(place, at, Vec3::NEG_Z, left);
        let barrel = turned.transform_vector3(Vec3::NEG_Z);
        assert!(
            (barrel - (left - at).normalize()).length() < 1e-4,
            "{barrel:?}"
        );
        assert!(
            (Vec3::from(turned.translation) - at).length() < 1e-5,
            "held where it was"
        );
        // A lightsaber, the left hand under the right: still up from it.
        let under = at + Vec3::new(0.0, -0.15, 0.02);
        let blade = steadied(place, at, Vec3::Y, under).transform_vector3(Vec3::Y);
        assert!(blade.y > 0.9, "{blade:?}");
        // Near the weapon's line grabs; far from it does not.
        let (from, to) = (at, at + Vec3::NEG_Z * 0.7);
        assert!(from_line(at + Vec3::new(0.1, 0.0, -0.3), from, to) < GRAB_M);
        assert!(from_line(at + Vec3::new(0.4, 0.0, -0.3), from, to) > GRAB_M);
    }

    #[test]
    fn a_body_left_for_another_stays_hidden_unless_the_eyes_move_on() {
        let (me, carth) = (Some(sim::SimId(0)), Some(sim::SimId(174)));
        let armour = Entity::PLACEHOLDER;
        // Into its armour's body (or a new area's): the game hid the old.
        assert!(!let_body_go(me, Some((armour, me))));
        // Another character takes the eyes, or first person ends.
        assert!(let_body_go(me, Some((armour, carth))));
        assert!(let_body_go(me, None));
    }

    #[test]
    fn a_hand_beside_the_eye_aims_level_along_its_pointing() {
        let crosshair = [1.0, 2.0, 1.6];
        // 0.3 m to the game's +Y of the crosshair point, pointing along +X.
        let to_bevy = crate::scene::game_to_bevy();
        let at = to_bevy * Vec3::new(1.0, 2.3, 1.6);
        let aim = hand_aim(at, to_bevy * Vec3::X, crosshair);
        let step = sim::combat::mind::AIM_STEP * collision::UNIT;
        assert_eq!(aim.from, [0, (0.3 / step).round() as i8, 0]);
        assert_eq!(aim.angles, [0, 0]);
        // Pointing up and to the left (+Y is left of +X seen from above).
        let up_left = (Vec3::X + Vec3::Y).normalize() + Vec3::Z;
        let angles = hand_aim(at, to_bevy * up_left.normalize(), crosshair).angles;
        let view = sim::HandAim {
            from: [0; 3],
            angles,
        }
        .view();
        assert!(view[0] < -30.0, "looks up: {}", view[0]);
        assert!((view[1] - 45.0).abs() < 0.1, "turned left 45: {}", view[1]);
    }

    #[test]
    fn a_gun_points_its_barrel_where_the_hand_aims() {
        let gun = crate::weapons::GunAxes {
            muzzle: Vec3::new(0.0, 0.3, 0.05),
            barrel: Vec3::Y,
            up: Vec3::Z,
            support: None,
        };
        let in_hand = InHand {
            root: Entity::PLACEHOLDER,
            hand: Entity::PLACEHOLDER,
            local: Transform::IDENTITY,
            blade_spec: None,
            second_spec: None,
            reach: None,
            middle: Vec3::ZERO,
            gun: Some(gun),
            blade: None,
        };
        // The controller pointing along +X, upright.
        let aim = Affine3A::from_rotation_translation(
            Quat::from_rotation_arc(Vec3::NEG_Z, Vec3::X),
            Vec3::new(0.0, 1.0, 0.0),
        );
        let hand = Hand {
            grip: Some(Affine3A::from_translation(Vec3::new(0.0, 1.0, 0.1))),
            aim: Some(aim),
        };
        let settings = VrSettings::default();
        let place = place_in_hand(&in_hand, hand, &settings, Vec3::ONE, 1.0).unwrap();
        let barrel = place.transform_vector3(gun.barrel);
        assert!(barrel.abs_diff_eq(Vec3::X, 1e-5), "{barrel}");
        assert!(place.transform_vector3(gun.up).abs_diff_eq(Vec3::Y, 1e-5));
        // The grip `gun_down` under the controller's grip and `gun_out`
        // out to its right (the aim's +X, here the world's +Z).
        let wanted = Vec3::new(0.0, 1.0 - settings.gun_down, 0.1 + settings.gun_out);
        assert!(
            Vec3::from(place.translation).abs_diff_eq(wanted, 1e-5),
            "{:?}",
            place.translation
        );
        // Tipped up 30 degrees.
        let settings = VrSettings {
            gun_pitch: 30.0,
            ..settings
        };
        let barrel = place_in_hand(&in_hand, hand, &settings, Vec3::ONE, 1.0)
            .unwrap()
            .transform_vector3(gun.barrel);
        assert!((barrel.y - 0.5).abs() < 1e-5, "{barrel}");
    }

    #[test]
    fn a_hilt_stands_its_blade_up_held_by_its_middle() {
        // The blade leaves the hilt's top, 0.25 m over where it is held.
        let mut in_hand = InHand {
            root: Entity::PLACEHOLDER,
            hand: Entity::PLACEHOLDER,
            local: Transform::IDENTITY,
            blade_spec: None,
            second_spec: None,
            reach: None,
            middle: Vec3::new(0.0, 0.0, 0.1),
            gun: None,
            blade: Some((Vec3::new(0.0, 0.0, 0.35), Vec3::Z)),
        };
        // The grip turned about any way (it does not turn the blade); the
        // controller aiming level along -Z.
        let hand = Hand {
            grip: Some(Affine3A::from_rotation_translation(
                Quat::from_rotation_y(std::f32::consts::PI),
                Vec3::new(0.2, 1.0, -0.3),
            )),
            aim: Some(Affine3A::from_translation(Vec3::new(0.2, 1.0, -0.35))),
        };
        let blade = |in_hand: &InHand, settings: &VrSettings| {
            let place = place_in_hand(in_hand, hand, settings, Vec3::ONE, 1.0).unwrap();
            (
                place.transform_vector3(blade_way(in_hand)),
                place.transform_point3(in_hand.middle),
            )
        };
        let upright = VrSettings {
            saber_angle: 90.0,
            ..VrSettings::default()
        };
        let (up, middle) = blade(&in_hand, &upright);
        assert!(up.abs_diff_eq(Vec3::Y, 1e-5), "straight up: {up}");
        assert!(
            middle.abs_diff_eq(Vec3::new(0.2, 1.0, -0.3), 1e-5),
            "{middle}"
        );
        // At 0 along where the controller points; at 45 up and forward.
        for (angle, wanted) in [
            (0.0, Vec3::NEG_Z),
            (45.0, Vec3::new(0.0, 1.0, -1.0).normalize()),
        ] {
            let settings = VrSettings {
                saber_angle: angle,
                ..VrSettings::default()
            };
            let (way, _) = blade(&in_hand, &settings);
            assert!(way.abs_diff_eq(wanted, 1e-5), "{angle}: {way}");
        }
        // A blade said to run back into its hilt still stands up, away
        // from the hand.
        in_hand.blade = Some((Vec3::new(0.0, 0.0, 0.35), Vec3::NEG_Z));
        let place = place_in_hand(&in_hand, hand, &upright, Vec3::ONE, 1.0).unwrap();
        let tip = place.transform_point3(Vec3::new(0.0, 0.0, 0.35));
        assert!(tip.y > 1.2, "the blade's start is above the hand: {tip}");
        assert!(
            place
                .transform_vector3(Vec3::NEG_Z)
                .abs_diff_eq(Vec3::NEG_Y, 1e-5),
            "the model's -Z runs down"
        );
        // A melee weapon without blade ends: its longest way up (here -Y,
        // a vibroblade's blade), else its +Z.
        in_hand.blade = None;
        in_hand.reach = Some(Vec3::NEG_Y);
        let place = place_in_hand(&in_hand, hand, &upright, Vec3::ONE, 1.0).unwrap();
        assert!(
            place
                .transform_vector3(Vec3::NEG_Y)
                .abs_diff_eq(Vec3::Y, 1e-5)
        );
        in_hand.reach = None;
        let place = place_in_hand(&in_hand, hand, &upright, Vec3::ONE, 1.0).unwrap();
        assert!(place.transform_vector3(Vec3::Z).abs_diff_eq(Vec3::Y, 1e-5));
    }
}

/// What the own blade's contacts feel and show (the 1:1 blades): a rumble
/// in the hand that holds it for each blow of its that lands (`hit_rumble`) and a
/// lighter one for each of its parries; and, with `blade_marks` on, sparks
/// where its blade passes through someone not fighting (`BodySparks`).
pub(super) fn feedback(
    presented: Option<Res<crate::sim_host::PresentedSnapshot>>,
    held: Option<Res<crate::play_view::OwnHeld>>,
    settings: Res<VrSettings>,
    mut haptics: ResMut<vr::VrHaptics>,
    mut sparks: ResMut<crate::blade_fx::BodySparks>,
    fist: Res<super::gestures::LastFist>,
    each: Res<super::draw_each::Drawn>,
) {
    use sim::combat::Outcome;
    let who = held.as_ref().and_then(|held| held.who);
    let marks = who.filter(|_| settings.blade_marks >= 0.5);
    if sparks.0 != marks {
        sparks.0 = marks;
    }
    let (Some(who), Some(presented)) = (who, presented) else {
        return;
    };
    if settings.hit_rumble <= 0.0 {
        return;
    }
    for snapshot in &presented.1 {
        for entity in &snapshot.entities {
            let Some(f) = entity.fighter else { continue };
            for event in f
                .events
                .iter()
                .flatten()
                .filter(|e| e.tick == snapshot.tick)
            {
                let blade = event.weapon.is_some_and(|w| {
                    matches!(
                        w,
                        sim::combat::Delivery::Melee | sim::combat::Delivery::Saber(_)
                    )
                });
                let landed = matches!(
                    event.result,
                    Outcome::Hit | Outcome::Critical | Outcome::Automatic
                );
                let punch = event.weapon == Some(sim::combat::Delivery::Unarmed);
                let by_own = landed && event.by == Some(who);
                let amplitude = if (blade || punch) && by_own {
                    settings.hit_rumble
                } else if blade && event.result == Outcome::Parried && entity.id == who {
                    settings.hit_rumble * PARRY_RUMBLE
                } else {
                    continue;
                };
                haptics.0.push(vr::Pulse {
                    hand: if punch && by_own {
                        fist.0
                    } else {
                        usize::from(each.left_alone())
                    },
                    amplitude,
                    seconds: RUMBLE_S,
                });
            }
        }
    }
}

/// How long a blow's rumble lasts (seconds).
const RUMBLE_S: f32 = 0.06;
/// A parry's rumble, of a landed blow's.
const PARRY_RUMBLE: f32 = 0.6;
