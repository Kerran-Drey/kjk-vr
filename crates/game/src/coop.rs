//! The VR fork's (kjk VR) co-op side channel, between the session
//! (`solo::Solo` for the host, `net_join::Joined` for a player who joined)
//! and the VR view: this player's tracked pose and the host's 1:1 combat
//! tuning going out, the other players' poses and the host's tuning coming
//! in (`net::session::poses`). Nothing here is part of the world.
//!
//! A pose is coded here (`TrackedPose`) so the session only carries bytes:
//! the head and each tracked hand, placed off the character's own position
//! (`sim::EntityState::position`, Bevy's space, metres) and turned as they
//! are in Bevy's space.

use bevy::prelude::*;
use sim::Seat;

/// What goes out and what came in (see the module).
#[derive(Resource, Default, Debug)]
pub struct Coop {
    /// This player's pose (`TrackedPose::to_bytes`), set by the VR view
    /// each frame; `None` without a headset.
    pub own_pose: Option<Vec<u8>>,
    /// The other players' newest poses, as the session last had them.
    pub others: Vec<(Seat, Vec<u8>)>,
    /// The host's own 1:1 combat tuning to share
    /// (`sim::vr_tuning::VrTuning::to_bytes`); only the host's is sent.
    pub own_tuning: Option<Vec<u8>>,
    /// The host's tuning as it came (the host's own player gets it too).
    pub host_tuning: Option<Vec<u8>>,
}

/// A place and a turn, off a character's position (Bevy's space).
pub type Placed = (Vec3, Quat);

/// A player's tracked head and hands (`Coop::own_pose`), each off the
/// character's position: `hands[0]` the right, `hands[1]` the left.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct TrackedPose {
    pub head: Option<Placed>,
    pub hands: [Option<Placed>; 2],
}

/// The coding's version (`TrackedPose::to_bytes`).
const POSE_VERSION: u8 = 1;
/// Places are coded in millimetres, each axis an i16 (±32 m).
const MM: f32 = 1000.0;

impl TrackedPose {
    /// Its bytes: a version, a mask of what it holds (head, right, left),
    /// then each held one's place (3 × i16 mm) and turn (4 × i16, the
    /// quaternion × 32 767).
    pub fn to_bytes(&self) -> Vec<u8> {
        let all = [self.head, self.hands[0], self.hands[1]];
        let mask = all
            .iter()
            .enumerate()
            .filter(|(_, placed)| placed.is_some())
            .fold(0u8, |mask, (n, _)| mask | (1 << n));
        let mut out = vec![POSE_VERSION, mask];
        for (at, turn) in all.into_iter().flatten() {
            for axis in at.to_array() {
                out.extend(((axis * MM).round().clamp(-32_767.0, 32_767.0) as i16).to_le_bytes());
            }
            for part in turn.normalize().to_array() {
                out.extend(((part * 32_767.0).round() as i16).to_le_bytes());
            }
        }
        out
    }

    /// The pose `to_bytes` coded; `None` for other bytes.
    pub fn from_bytes(bytes: &[u8]) -> Option<TrackedPose> {
        let [version, mask, rest @ ..] = bytes else {
            return None;
        };
        if *version != POSE_VERSION || *mask > 0b111 {
            return None;
        }
        let held = mask.count_ones() as usize;
        if rest.len() != held * 14 {
            return None;
        }
        let i16_at = |n: usize| f32::from(i16::from_le_bytes([rest[2 * n], rest[2 * n + 1]]));
        let mut next = 0;
        let mut placed = [None; 3];
        for (n, slot) in placed.iter_mut().enumerate() {
            if mask & (1 << n) == 0 {
                continue;
            }
            let at = Vec3::new(i16_at(next), i16_at(next + 1), i16_at(next + 2)) / MM;
            let turn = Quat::from_xyzw(
                i16_at(next + 3),
                i16_at(next + 4),
                i16_at(next + 5),
                i16_at(next + 6),
            );
            if turn.length_squared() < 0.25 {
                return None;
            }
            let turn = turn.normalize();
            *slot = Some((at, turn));
            next += 7;
        }
        Some(TrackedPose {
            head: placed[0],
            hands: [placed[1], placed[2]],
        })
    }
}

/// Where a character stands in Bevy's space: its position
/// (`sim::EntityState::position`, game metres) turned into Bevy's.
pub fn body_at(position: [f32; 3]) -> Vec3 {
    crate::scene::game_to_bevy() * Vec3::from_array(position)
}

/// Whether this game was asked to play flat (`KJK_FLAT` set, not 0): no
/// headset session, the window only, though the headset is there (the
/// first game on the PC has it). The co-op still draws the VR players'
/// poses (`vr_view`).
pub fn flat() -> bool {
    flat_asked(std::env::var("KJK_FLAT").ok().as_deref())
}

fn flat_asked(value: Option<&str>) -> bool {
    value.is_some_and(|value| !matches!(value.trim(), "" | "0" | "false" | "no" | "off"))
}

pub struct CoopPlugin;

impl Plugin for CoopPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Coop>();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flat_is_asked_by_any_value_but_off() {
        assert!(!flat_asked(None));
        for off in ["", "0", "false", "no", "off"] {
            assert!(!flat_asked(Some(off)), "{off}");
        }
        assert!(flat_asked(Some("1")));
        assert!(flat_asked(Some("yes")));
    }

    #[test]
    fn a_pose_comes_back_from_its_bytes_within_a_millimetre() {
        let pose = TrackedPose {
            head: Some((Vec3::new(0.05, 1.12, -0.2), Quat::from_rotation_y(0.7))),
            hands: [
                None,
                Some((
                    Vec3::new(-0.3, 0.9, -0.45),
                    Quat::from_euler(EulerRot::YXZ, 1.0, -0.4, 0.2),
                )),
            ],
        };
        let bytes = pose.to_bytes();
        assert_eq!(bytes.len(), 2 + 2 * 14);
        let back = TrackedPose::from_bytes(&bytes).unwrap();
        assert!(back.hands[0].is_none());
        for (a, b) in [(pose.head, back.head), (pose.hands[1], back.hands[1])] {
            let ((at, turn), (back_at, back_turn)) = (a.unwrap(), b.unwrap());
            assert!(at.distance(back_at) < 0.001);
            assert!(turn.angle_between(back_turn) < 0.001);
        }
        assert_eq!(TrackedPose::from_bytes(&bytes[..bytes.len() - 1]), None);
        assert_eq!(TrackedPose::from_bytes(&[]), None);
    }
}
