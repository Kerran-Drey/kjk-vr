//! What the hands' motion does beyond cutting (the VR fork's):
//!
//! - A held lightsaber's swing is heard (`Whoosh`): a swing sound starts as
//!   the blade's tip passes `swing_sound` (m/s), and a new one only when the
//!   tip turns into a new stroke (by `PIVOT_DEGREES` or more) or after it
//!   slows down and speeds up again; never closer together than `GAP_S`.
//!   In combat or out of it, as the controller moves, not as the sim's
//!   strokes are counted (which only counts them near someone). Jedi
//!   Academy VR (JKXR) does the same from the controller's speed: a swing
//!   past its velocity trigger presses the attack whose animation plays
//!   the sound.
//! - A throw (`Throw`): the right trigger held, the right hand swung, and
//!   the trigger let go. The swing is the fastest moment of the hand in the
//!   `PEAK_S` before the trigger went up: a lightsaber is thrown (the
//!   alternate attack held `THROW_HOLD_S`) when that swing went sideways at
//!   `saber_throw_speed` or more; a readied grenade flies the swing's way,
//!   its strength the swing's speed out of `grenade_full_speed`
//!   (`sim::Command::throw`).

use std::collections::VecDeque;

use bevy::prelude::*;

/// How quickly the measured speed follows the controller (seconds).
const SMOOTH_S: f32 = 0.03;
/// Below this share of the start speed a swing is over: the next fast
/// motion is a new swing.
const CALM_SHARE: f32 = 0.5;
/// A turn of the tip's way this large (degrees) is a new stroke.
const PIVOT_DEGREES: f32 = 100.0;
/// The least time between two swing sounds (seconds).
const GAP_S: f32 = 0.25;
/// How long before the trigger is let go the swing counts (seconds).
const PEAK_S: f32 = 0.3;
/// How long the alternate attack is held for a thrown lightsaber (seconds):
/// it comes back as the sim's shortest throw is over.
pub(super) const THROW_HOLD_S: f32 = 0.2;
/// How long a grenade's throw is sent after the trigger goes up (seconds),
/// so the sim's tick that lets the grenade go sees it.
pub(super) const THROW_SEND_S: f32 = 0.3;
/// Slower than this (m/s), a grenade's throw goes where the hand points.
const AIMED_BELOW: f32 = 1.0;
/// A sideways swing has at most this share of its speed up or down.
const LEVEL_SHARE: f32 = 0.7;

/// A point's velocity, smoothed (m/s), from where it is frame to frame.
#[derive(Debug, Default)]
pub(super) struct Motion {
    last: Option<Vec3>,
    velocity: Vec3,
}

impl Motion {
    /// The velocity with the point now at `at` (`None`: not tracked).
    pub(super) fn step(&mut self, at: Option<Vec3>, dt: f32) -> Option<Vec3> {
        let Some(at) = at else {
            *self = Motion::default();
            return None;
        };
        let last = self.last.replace(at)?;
        if dt <= 0.0 {
            return Some(self.velocity);
        }
        let now = (at - last) / dt;
        let keep = (-dt / SMOOTH_S).exp();
        self.velocity = self.velocity * keep + now * (1.0 - keep);
        Some(self.velocity)
    }
}

/// A blade's swing sound, by its tip's velocity.
#[derive(Debug)]
pub(super) struct Whoosh {
    /// The way of the stroke heard, while it goes on.
    stroke: Option<(Vec3, f32)>,
    since: f32,
}

impl Default for Whoosh {
    fn default() -> Self {
        Whoosh {
            stroke: None,
            since: GAP_S,
        }
    }
}

impl Whoosh {
    /// Whether a swing sound starts now, the tip moving at `velocity`
    /// (none: no blade, or it is not lit) with sounds from `start` (m/s).
    pub(super) fn step(&mut self, velocity: Option<Vec3>, start: f32, dt: f32) -> bool {
        self.since += dt;
        let Some(velocity) = velocity.filter(|_| start > 0.0) else {
            self.stroke = None;
            return false;
        };
        let speed = velocity.length();
        let way = velocity / speed.max(f32::EPSILON);
        if speed < start * CALM_SHARE {
            self.stroke = None;
            return false;
        }
        let new = match self.stroke {
            None => speed >= start,
            Some((heard, _)) => {
                speed >= start && heard.angle_between(way).to_degrees() >= PIVOT_DEGREES
            }
        };
        if new && self.since >= GAP_S {
            self.stroke = Some((way, speed));
            self.since = 0.0;
            return true;
        }
        false
    }
}

/// The right hand's swing while the trigger is held.
#[derive(Debug, Default)]
pub(super) struct Throw {
    held: bool,
    clock: f32,
    /// Each frame's velocity while the trigger is held, the last `PEAK_S`.
    recent: VecDeque<(f32, Vec3)>,
}

impl Throw {
    /// With the trigger `held` and the hand at `velocity`: the swing's
    /// velocity (its fastest moment) as the trigger is let go.
    pub(super) fn step(&mut self, held: bool, velocity: Option<Vec3>, dt: f32) -> Option<Vec3> {
        self.clock += dt;
        let was = std::mem::replace(&mut self.held, held);
        if held {
            if !was {
                self.recent.clear();
            }
            if let Some(velocity) = velocity {
                self.recent.push_back((self.clock, velocity));
            }
            while self
                .recent
                .front()
                .is_some_and(|(at, _)| self.clock - at > PEAK_S)
            {
                self.recent.pop_front();
            }
            return None;
        }
        if !was {
            return None;
        }
        let swing = self
            .recent
            .drain(..)
            .map(|(_, velocity)| velocity)
            .max_by(|a, b| a.length().total_cmp(&b.length()));
        Some(swing.unwrap_or(Vec3::ZERO))
    }
}

/// Whether `swing` (Bevy's axes, +Y up) throws a lightsaber: sideways at
/// `least` (m/s) or faster, more across than up or down.
pub(super) fn throws_saber(swing: Vec3, least: f32) -> bool {
    let across = Vec2::new(swing.x, swing.z).length();
    least > 0.0 && across >= least && swing.y.abs() <= LEVEL_SHARE * swing.length()
}

/// A grenade's way and strength (0 to 1) from the swing, `full` (m/s) a
/// full throw; a swing too slow to have a way goes where the hand points
/// (`pointing`).
pub(super) fn grenade_throw(swing: Vec3, pointing: Vec3, full: f32) -> (Vec3, f32) {
    let speed = swing.length();
    let way = if speed < AIMED_BELOW {
        pointing
    } else {
        swing / speed
    };
    (
        way.normalize_or_zero(),
        (speed / full.max(0.1)).clamp(0.0, 1.0),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f32 = 1.0 / 90.0;

    fn run(whoosh: &mut Whoosh, velocity: Vec3, frames: usize) -> usize {
        (0..frames)
            .filter(|_| whoosh.step(Some(velocity), 2.0, DT))
            .count()
    }

    #[test]
    fn one_sound_a_stroke() {
        let mut whoosh = Whoosh::default();
        assert_eq!(
            run(&mut whoosh, Vec3::X * 4.0, 60),
            1,
            "a long stroke is one sound"
        );
        // Turning back is a new stroke.
        assert_eq!(run(&mut whoosh, Vec3::NEG_X * 4.0, 30), 1);
        // A slow drift is silent; speeding up again the same way is new.
        assert_eq!(run(&mut whoosh, Vec3::NEG_X * 0.5, 30), 0);
        assert_eq!(run(&mut whoosh, Vec3::NEG_X * 4.0, 30), 1);
        // Too slow is never heard.
        let mut quiet = Whoosh::default();
        assert_eq!(run(&mut quiet, Vec3::Y * 1.5, 60), 0);
    }

    #[test]
    fn a_shaken_blade_is_not_a_staccato() {
        let mut whoosh = Whoosh::default();
        let heard = (0..90)
            .filter(|frame| {
                let way = if frame % 4 < 2 { Vec3::X } else { Vec3::NEG_X };
                whoosh.step(Some(way * 4.0), 2.0, DT)
            })
            .count();
        assert!(heard <= 5, "{heard} sounds in a second");
    }

    #[test]
    fn a_throw_is_the_swing_before_letting_go() {
        let mut throw = Throw::default();
        assert_eq!(throw.step(true, Some(Vec3::ZERO), DT), None);
        for _ in 0..10 {
            throw.step(true, Some(Vec3::X * 5.0), DT);
        }
        // The hand slows as the trigger goes.
        throw.step(true, Some(Vec3::X * 1.0), DT);
        let swing = throw.step(false, Some(Vec3::ZERO), DT);
        assert_eq!(swing, Some(Vec3::X * 5.0));
        assert_eq!(throw.step(false, None, DT), None, "once");
        assert!(throws_saber(Vec3::X * 5.0, 2.0));
        assert!(
            !throws_saber(Vec3::Y * 5.0, 2.0),
            "straight down is no throw"
        );
        assert!(!throws_saber(Vec3::X * 1.0, 2.0));
        let (way, strength) = grenade_throw(Vec3::new(0.0, 3.0, -4.0), Vec3::NEG_Z, 5.0);
        assert!((way - Vec3::new(0.0, 0.6, -0.8)).length() < 1e-5);
        assert!((strength - 1.0).abs() < 1e-5);
        let (way, strength) = grenade_throw(Vec3::X * 0.2, Vec3::NEG_Z, 5.0);
        assert_eq!(way, Vec3::NEG_Z);
        assert!(strength < 0.1);
    }
}
