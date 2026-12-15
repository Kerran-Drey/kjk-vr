//! Co-op between kjk VR players (`crate::coop`): this player's tracked
//! head and hands go out as a pose, the host's 1:1 combat tuning is
//! shared and played by everyone, and the other players' poses come in and
//! are drawn on their characters (`others_posed`): the head turned to
//! where theirs looks (the upper torso taking a share), each arm reaching
//! for where their hand is, whatever it holds hanging from it as the game
//! hangs it.

use std::collections::{BTreeMap, HashMap};

use bevy::prelude::*;

use super::body;
use super::settings::VrSettings;
use crate::coop::{Coop, Placed, TrackedPose, body_at};

/// This player's pose (`Coop::own_pose`): the eyes' middle and each
/// tracked hand, off the character's position, while the character is in
/// a world; none otherwise. A hand is sent as the own body's arm reaches
/// for it (`body::reach`): its wrist (`hand_up` and `hand_back` off the
/// controller's aim) and the held hand's frame (`hand_roll` turned in), so
/// the other players' games draw it just so.
pub(super) fn own_pose(
    eyes: Query<&GlobalTransform, With<vr::XrCamera>>,
    right: Query<(&GlobalTransform, &vr::Tracked), With<vr::RightAim>>,
    left: Query<(&GlobalTransform, &vr::Tracked), With<vr::LeftAim>>,
    settings: Res<VrSettings>,
    (presented, own): (
        Option<Res<crate::sim_host::PresentedSnapshot>>,
        Option<Res<crate::sim_host::OwnSeat>>,
    ),
    mut coop: ResMut<Coop>,
) {
    let body = presented
        .as_deref()
        .zip(own.as_deref())
        .and_then(|(presented, own)| presented.0.current().body(own.0).map(|body| body.position));
    let pose = body.map(|position| {
        let at = body_at(position);
        let off = |global: &GlobalTransform, left: bool| {
            let (_, aim, place) = global.to_scale_rotation_translation();
            let mirror = if left { 1.0 } else { -1.0 };
            let wrist =
                place + aim * Vec3::new(0.0, settings.hand_up, body::WRIST_M + settings.hand_back);
            let turn = aim * Quat::from_rotation_z(mirror * settings.hand_roll.to_radians());
            (wrist - at, turn.normalize())
        };
        let mut eyes_seen = eyes
            .iter()
            .map(GlobalTransform::to_scale_rotation_translation);
        let head = eyes_seen.next().map(|(_, turn, first)| {
            let middle = eyes_seen
                .next()
                .map_or(first, |(_, _, second)| (first + second) / 2.0);
            (middle - at, turn)
        });
        let hand = |aim: Option<(&GlobalTransform, &vr::Tracked)>, left: bool| {
            aim.filter(|(_, tracked)| tracked.0)
                .map(|(global, _)| off(global, left))
        };
        TrackedPose {
            head,
            hands: [
                hand(right.iter().next(), false),
                hand(left.iter().next(), true),
            ],
        }
    });
    let bytes = pose
        .filter(|pose| pose.head.is_some() || pose.hands.iter().any(Option::is_some))
        .map(|pose| pose.to_bytes());
    if coop.own_pose != bytes {
        coop.own_pose = bytes;
    }
}

/// The 1:1 combat's numbers in `vr.ini` (`sim::vr_tuning`).
pub(super) fn combat_tuning(settings: &VrSettings) -> sim::vr_tuning::VrTuning {
    let ms = |seconds: f32| (seconds.max(0.0) * 1000.0).round() as u64;
    sim::vr_tuning::VrTuning {
        tracked_speed: settings.blade_cut_speed / asset_ja::UNIT,
        tracked_gap_ms: ms(settings.blade_stroke_gap),
        lock_odds: (settings.lock_chance * 20.0).round() as i32,
        lock_push: settings.lock_push.round() as i32,
        lock_foe_rate: settings.lock_foe_rate,
        lock_delay_ms: ms(settings.lock_delay),
        calm: settings.calm_foes >= 0.5,
        walk_within: settings.foe_walk_distance / asset_ja::UNIT,
        circling_odds: settings.foe_circling.round() as i64,
        chain_most: settings.foe_chain.round() as i64,
        swing_speed: settings.foe_swing_speed,
        retreat_ms: [ms(settings.foe_retreat_min), ms(settings.foe_retreat_max)],
        rest_scale: settings.foe_rest_scale,
        rest_ms: ms(settings.foe_rest_min),
        own_idle: settings.own_idle >= 0.5,
        talk_turns_back: settings.talk_first_person >= 0.5,
        bolt_blocking: settings.bolt_blocking >= 0.5,
        bolt_width: settings.bolt_width / asset_ja::UNIT,
        bolt_below: settings.bolt_below / asset_ja::UNIT,
        bolt_any: settings.bolt_any >= 0.5,
        bolt_width_bonus: [
            0.0,
            0.0,
            settings.bolt_width_adv,
            settings.bolt_width_adv + settings.bolt_width_master,
        ]
        .map(|metres| metres.max(0.0) / asset_ja::UNIT),
        bolt_reflect: [0.0, 0.0, settings.bolt_reflect_2, settings.bolt_reflect_3]
            .map(|percent: f32| percent.clamp(0.0, 100.0).round() as u32),
        bolt_debug: settings.bolt_debug >= 0.5,
    }
}

/// The 1:1 combat tuning the sim plays: the host's once it came (every
/// player's world steps with the host's numbers, so a player's own
/// `vr.ini` does not make it predict its fights otherwise), else this
/// player's own. This player's own is offered to share (only a host's is
/// sent).
pub(super) fn tune_combat(
    settings: Res<VrSettings>,
    coop: Option<ResMut<Coop>>,
    mut played: Local<Option<sim::vr_tuning::VrTuning>>,
) {
    let own = combat_tuning(&settings);
    // The debug drawing (`bolt_debug`) stays this player's own.
    let host = coop.as_deref().and_then(|coop| {
        coop.host_tuning
            .as_deref()
            .and_then(sim::vr_tuning::VrTuning::from_bytes)
            .map(|host| sim::vr_tuning::VrTuning {
                bolt_debug: own.bolt_debug,
                ..host
            })
    });
    if let Some(mut coop) = coop {
        let bytes = Some(own.to_bytes());
        if coop.own_tuning != bytes {
            coop.own_tuning = bytes;
        }
    }
    let wanted = host.unwrap_or(own);
    if *played == Some(wanted) {
        return;
    }
    if host.is_some_and(|host| host != own) {
        info!("vr: co-op: playing the host's 1:1 combat tuning {wanted:?} (this vr.ini's differs)");
    } else {
        info!("vr: combat tuning {wanted:?}");
    }
    sim::vr_tuning::set(Some(wanted));
    *played = Some(wanted);
}

/// Logs each other player's pose as it starts and stops coming, and what
/// it holds.
pub(super) fn others_logged(coop: Res<Coop>, mut seen: Local<BTreeMap<u8, [bool; 3]>>) {
    let now: BTreeMap<u8, [bool; 3]> = (coop.others.iter())
        .filter_map(|(seat, bytes)| {
            let pose = TrackedPose::from_bytes(bytes)?;
            Some((
                seat.0,
                [
                    pose.head.is_some(),
                    pose.hands[0].is_some(),
                    pose.hands[1].is_some(),
                ],
            ))
        })
        .collect();
    for (seat, held) in &now {
        if seen.get(seat) != Some(held) {
            info!(
                "vr: co-op: seat {seat}'s tracked pose comes (head {}, right hand {}, left hand {})",
                held[0], held[1], held[2]
            );
        }
    }
    for seat in seen.keys().filter(|seat| !now.contains_key(seat)) {
        info!("vr: co-op: seat {seat}'s tracked pose stopped coming");
    }
    *seen = now;
}

/// How quickly a drawn pose catches up with the newest that came (s): poses
/// come about 30 times a second (`net::session::poses`), the headset draws
/// 72 to 120; followed so, a hand glides rather than steps.
const FOLLOW_S: f32 = 0.05;
/// How far another player's head turns off where their body faces
/// (radians): about up (yaw), across (pitch), along the look (roll).
const HEAD_MOST: [f32; 3] = [
    80.0_f32.to_radians(),
    60.0_f32.to_radians(),
    35.0_f32.to_radians(),
];
/// The share of the head's turn about up the upper torso takes, at most
/// `TORSO_MOST` (radians).
const TORSO_SHARE: f32 = 0.4;
const TORSO_MOST: f32 = 35.0_f32.to_radians();

/// Another player's pose as drawn: followed toward the newest
/// (`FOLLOW_S`), and how much of it shows over the game's pose (blended in
/// and out over `body::BLEND_S`).
#[derive(Default)]
pub(super) struct Shown {
    pose: TrackedPose,
    weight: f32,
    pulled: [Option<Vec3>; 2],
}

/// `was` moved `share` of the way to `now`; either alone taken as it is.
fn followed(was: Option<Placed>, now: Option<Placed>, share: f32) -> Option<Placed> {
    match (was, now) {
        (Some((at, turn)), Some((to, to_turn))) => {
            Some((at.lerp(to, share), turn.slerp(to_turn, share).normalize()))
        }
        (_, now) => now,
    }
}

/// `bone` turned by `turn` in the world (from where the game posed it this
/// frame), noted in `changed` first.
fn turn_in_world(
    bone: Entity,
    turn: Quat,
    (transforms, parents, changed): (
        &mut Query<&mut Transform>,
        &Query<&ChildOf>,
        &mut body::Changed,
    ),
) {
    let Some(over) = parents.get(bone).ok().map(ChildOf::parent) else {
        return;
    };
    let (Some(over), Some(place)) = (
        body::world_of(over, transforms, parents),
        body::world_of(bone, transforms, parents),
    ) else {
        return;
    };
    let (_, over, _) = over.to_scale_rotation_translation();
    let (_, place, _) = place.to_scale_rotation_translation();
    let local = (over.inverse() * turn * place).normalize();
    if !local.is_finite() {
        return;
    }
    changed.note(bone, transforms);
    if let Ok(mut transform) = transforms.get_mut(bone) {
        transform.rotation = local;
    }
}

/// The other players' tracked poses drawn on their characters, after the
/// game posed them: the head turned toward where theirs looks (the upper
/// torso taking `TORSO_SHARE` of its turn about up), each arm reaching for
/// their hand as the own arms reach for the controllers (`body::reach_other`;
/// a weapon in it hangs from it as the game hangs it). Knocked down,
/// downed, dead, thrown or in a grapple or a saber lock, the body is the
/// game's again (`body::the_games`), as it is while no pose comes. What we
/// changed is put back each frame before we change it again, as the own
/// body's is. Nothing here reaches the sim: the blades the others' fights
/// are cut with came in their commands.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(super) fn others_posed(
    coop: Res<Coop>,
    drawn: Res<crate::play_view::OthersDrawn>,
    (scene, presented, settings, time): (
        Option<Res<crate::scene::SceneContent>>,
        Option<Res<crate::sim_host::PresentedSnapshot>>,
        Res<VrSettings>,
        Res<Time>,
    ),
    parents: Query<&ChildOf>,
    mut transforms: Query<&mut Transform>,
    (mut changed, mut shown, mut rigs): (
        Local<body::Changed>,
        Local<BTreeMap<u8, Shown>>,
        Local<HashMap<usize, Option<body::Rig>>>,
    ),
) {
    changed.put_back(&mut transforms);
    let dt = time.delta_secs();
    let newest: BTreeMap<u8, TrackedPose> = (coop.others.iter())
        .filter_map(|(seat, bytes)| Some((seat.0, TrackedPose::from_bytes(bytes)?)))
        .collect();
    let share = 1.0 - (-dt / FOLLOW_S).exp();
    let steady = if settings.elbow_lag > 0.0 {
        1.0 - (-dt / settings.elbow_lag).exp()
    } else {
        1.0
    };
    let seats: Vec<u8> = newest.keys().chain(shown.keys()).copied().collect();
    for seat in seats {
        let body_now = presented.as_deref().and_then(|presented| {
            let body = presented.0.current().body(sim::Seat(seat))?;
            Some((body.id, body.position))
        });
        let entry = shown.entry(seat).or_default();
        let came = newest.get(&seat).copied();
        if let Some(came) = came {
            let fresh = entry.weight <= 0.0;
            let share = if fresh { 1.0 } else { share };
            entry.pose = TrackedPose {
                head: followed(entry.pose.head, came.head, share),
                hands: [0, 1].map(|n| {
                    came.hands[n].and_then(|_| followed(entry.pose.hands[n], came.hands[n], share))
                }),
            };
            if fresh {
                entry.pulled = [None; 2];
            }
        }
        let the_games = body::the_games(presented.as_deref(), body_now.map(|(id, _)| id), true);
        let wanted = if came.is_some() && body_now.is_some() && !the_games {
            1.0
        } else {
            0.0
        };
        let step = dt / body::BLEND_S;
        entry.weight = if wanted > entry.weight {
            (entry.weight + step).min(wanted)
        } else {
            (entry.weight - step).max(wanted)
        };
        if entry.weight <= 0.0 && came.is_none() {
            shown.remove(&seat);
            continue;
        }
        let w = entry.weight;
        if w <= 0.0 {
            continue;
        }
        let Some((id, position)) = body_now else {
            continue;
        };
        let Some((model, nodes)) = drawn.0.get(&id) else {
            continue;
        };
        let Some(rig) = rigs
            .entry(*model)
            .or_insert_with(|| {
                let ir = &scene.as_deref()?.0.models.get(*model)?.ir;
                let rig = body::rig_of(ir);
                if rig.is_none() {
                    info!(
                        "vr: co-op: {} has no arms to draw a tracked pose with",
                        ir.name
                    );
                }
                rig
            })
            .and_then(|rig| rig.on(nodes))
        else {
            continue;
        };
        let at = body_at(position);
        let place = |bone: Entity, transforms: &Query<&mut Transform>| {
            body::world_of(bone, transforms, &parents).map(|place| Vec3::from(place.translation))
        };
        let [right_arm, left_arm] = rig.arms;
        let Some(right) = place(right_arm.bicep, &transforms)
            .zip(place(left_arm.bicep, &transforms))
            .and_then(|(r, l)| Vec3::new(r.x - l.x, 0.0, r.z - l.z).try_normalize())
        else {
            continue;
        };
        let forward = Vec3::Y.cross(right);
        let back = right.cross(Vec3::Y);
        let Some(entry) = shown.get_mut(&seat) else {
            continue;
        };
        // The head toward its look, the upper torso taking a share.
        if let Some((_, look)) = entry.pose.head {
            let facing = Quat::from_rotation_arc(Vec3::NEG_Z, forward);
            let (yaw, pitch, roll) = (facing.inverse() * look).to_euler(EulerRot::YXZ);
            let [yaw, pitch, roll] = [body::wrapped(yaw), pitch, roll]
                .into_iter()
                .zip(HEAD_MOST)
                .map(|(angle, most)| angle.clamp(-most, most) * w)
                .collect::<Vec<_>>()
                .try_into()
                .unwrap_or([0.0; 3]);
            let torso_yaw = (yaw * TORSO_SHARE).clamp(-TORSO_MOST, TORSO_MOST);
            if let Some(torso) = rig.torso {
                turn_in_world(
                    torso,
                    Quat::from_rotation_y(torso_yaw),
                    (&mut transforms, &parents, &mut changed),
                );
            }
            if let Some(head) = rig.head {
                let facing = Quat::from_rotation_y(torso_yaw) * facing;
                let turn = facing
                    * Quat::from_euler(EulerRot::YXZ, yaw - torso_yaw, pitch, roll)
                    * facing.inverse();
                turn_in_world(head, turn, (&mut transforms, &parents, &mut changed));
            }
        }
        // Each arm to its hand.
        for (side, arm) in rig.arms.iter().enumerate() {
            let Some((wrist, turn)) = entry.pose.hands[side] else {
                entry.pulled[side] = None;
                continue;
            };
            let _ = body::reach_other(
                arm,
                (at + wrist, turn),
                side == 1,
                (right, back),
                &settings,
                (steady, w),
                &mut entry.pulled[side],
                (&mut transforms, &parents, &mut changed),
            );
        }
    }
    changed.left(&transforms);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_followed_pose_glides_and_a_new_part_comes_at_once() {
        let was = Some((Vec3::ZERO, Quat::IDENTITY));
        let now = Some((Vec3::new(1.0, 0.0, 0.0), Quat::from_rotation_y(1.0)));
        let (at, turn) = followed(was, now, 0.25).unwrap();
        assert!((at.x - 0.25).abs() < 1e-5);
        assert!((turn.angle_between(Quat::IDENTITY) - 0.25).abs() < 1e-4);
        assert_eq!(followed(None, now, 0.25), now);
        assert_eq!(followed(was, None, 0.25), None);
    }
}
