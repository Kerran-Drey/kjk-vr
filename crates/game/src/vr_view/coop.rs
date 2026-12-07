//! Co-op between kjk VR players (`crate::coop`): this player's tracked
//! head and hands go out as a pose, the host's 1:1 combat tuning is
//! shared and played by everyone, and the other players' poses come in
//! (drawn on their characters by a later step; logged as they start and
//! stop for now).

use std::collections::BTreeMap;

use bevy::prelude::*;

use super::settings::VrSettings;
use crate::coop::{Coop, TrackedPose, body_at};

/// This player's pose (`Coop::own_pose`): the eyes' middle and each
/// tracked grip, off the character's position, while the character is in
/// a world; none otherwise.
pub(super) fn own_pose(
    eyes: Query<&GlobalTransform, With<vr::XrCamera>>,
    right: Query<(&GlobalTransform, &vr::Tracked), With<vr::RightGrip>>,
    left: Query<(&GlobalTransform, &vr::Tracked), With<vr::LeftGrip>>,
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
        let off = |global: &GlobalTransform| {
            let (_, turn, place) = global.to_scale_rotation_translation();
            (place - at, turn)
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
        let hand = |grip: Option<(&GlobalTransform, &vr::Tracked)>| {
            grip.filter(|(_, tracked)| tracked.0)
                .map(|(global, _)| off(global))
        };
        TrackedPose {
            head,
            hands: [hand(right.iter().next()), hand(left.iter().next())],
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
    let host = coop.as_deref().and_then(|coop| {
        coop.host_tuning
            .as_deref()
            .and_then(sim::vr_tuning::VrTuning::from_bytes)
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
/// it holds (the drawing of it comes in a later step).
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
