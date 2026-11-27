//! What the hands' motion does beyond cutting (the VR fork's):
//!
//! - A held lightsaber's or melee weapon's swing is heard (`Whoosh`): a
//!   swing sound starts as the blade's tip passes `swing_sound` (m/s), and a
//!   new one only when the tip turns into a new stroke (by `PIVOT_DEGREES`
//!   or more, then on that way at speed for `STROKE_M`) or after it slows
//!   down and speeds up again; never closer together than `GAP_S`.
//!   In combat or out of it, as the controller moves, not as the sim's
//!   strokes are counted (which only counts them near someone). Jedi
//!   Academy VR (JKXR) does the same from the controller's speed: a swing
//!   past its velocity trigger presses the attack whose animation plays
//!   the sound.
//! - A throw (`Throw`): the right trigger held, the right hand swung, and
//!   the trigger let go. The swing is the fastest moment of the hand in the
//!   `PEAK_S` before the trigger went up: a lightsaber is thrown (the
//!   alternate attack held `THROW_HOLD_S`) when that swing went sideways at
//!   `saber_throw_speed` or more; a readied grenade flies the way the hand
//!   moved as it let go (`RELEASE_S`), at most `MOST_LOFT_DEGREES` up, its
//!   strength the swing's speed out of `grenade_full_speed`
//!   (`sim::Command::throw`).

use std::collections::VecDeque;

use bevy::prelude::*;

/// How quickly the measured speed follows the controller (seconds).
const SMOOTH_S: f32 = 0.03;
/// Below this share of the start speed a swing is over: the next fast
/// motion is a new swing.
const CALM_SHARE: f32 = 0.5;
/// A turn of the tip's way this large (degrees), then kept to within
/// `KEPT_DEGREES` at speed for `STROKE_M` (metres), is a new stroke: a
/// flick or a wobble is not.
const PIVOT_DEGREES: f32 = 100.0;
const KEPT_DEGREES: f32 = 60.0;
const STROKE_M: f32 = 0.25;
/// The hand's way as it lets go: its motion over this long (seconds).
const RELEASE_S: f32 = 0.08;
/// A grenade's throw goes at most this far up from level (degrees).
const MOST_LOFT_DEGREES: f32 = 40.0;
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
    stroke: Option<Vec3>,
    /// A turn into what may be a new stroke: its way, and how far the tip
    /// has gone that way (metres).
    turning: Option<(Vec3, f32)>,
    since: f32,
}

impl Default for Whoosh {
    fn default() -> Self {
        Whoosh {
            stroke: None,
            turning: None,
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
            self.turning = None;
            return false;
        };
        let speed = velocity.length();
        let way = velocity / speed.max(f32::EPSILON);
        if speed < start * CALM_SHARE {
            self.stroke = None;
            self.turning = None;
            return false;
        }
        let new = match (self.stroke, self.turning) {
            (None, _) => speed >= start,
            (Some(_), Some((turned, gone))) => {
                if speed >= start && turned.angle_between(way).to_degrees() <= KEPT_DEGREES {
                    let gone = gone + speed * dt;
                    self.turning = Some((turned, gone));
                    gone >= STROKE_M
                } else {
                    self.turning = None;
                    false
                }
            }
            (Some(heard), None) => {
                if speed >= start && heard.angle_between(way).to_degrees() >= PIVOT_DEGREES {
                    self.turning = Some((way, speed * dt));
                }
                false
            }
        };
        if new && self.since >= GAP_S {
            self.stroke = Some(way);
            self.turning = None;
            self.since = 0.0;
            return true;
        }
        false
    }
}

/// A swing as the trigger was let go: its fastest moment's velocity, and
/// the hand's as it let go (m/s).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Swing {
    pub fastest: Vec3,
    pub release: Vec3,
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
    /// Whether the trigger was held the frame before.
    pub(super) fn held(&self) -> bool {
        self.held
    }

    /// With the trigger `held` and the hand at `velocity`: as the trigger is
    /// let go, the swing.
    pub(super) fn step(&mut self, held: bool, velocity: Option<Vec3>, dt: f32) -> Option<Swing> {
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
        let clock = self.clock;
        let recent: Vec<(f32, Vec3)> = self.recent.drain(..).collect();
        let fastest = recent
            .iter()
            .map(|(_, velocity)| *velocity)
            .max_by(|a, b| a.length().total_cmp(&b.length()))
            .unwrap_or(Vec3::ZERO);
        let last: Vec<Vec3> = recent
            .iter()
            .filter(|(at, _)| clock - at <= RELEASE_S + dt)
            .map(|(_, velocity)| *velocity)
            .collect();
        let release = if last.is_empty() {
            fastest
        } else {
            last.iter().sum::<Vec3>() / last.len() as f32
        };
        Some(Swing { fastest, release })
    }
}

/// Whether `swing` (Bevy's axes, +Y up) throws a lightsaber: sideways at
/// `least` (m/s) or faster, more across than up or down.
pub(super) fn throws_saber(swing: Vec3, least: f32) -> bool {
    let across = Vec2::new(swing.x, swing.z).length();
    least > 0.0 && across >= least && swing.y.abs() <= LEVEL_SHARE * swing.length()
}

/// A grenade's way and strength (0 to 1) from the swing, `full` (m/s) a
/// full throw (Bevy's axes, +Y up): the way the hand moved as it let go,
/// else at its fastest, else where it points (`pointing`); at most
/// `MOST_LOFT_DEGREES` up.
pub(super) fn grenade_throw(swing: Swing, pointing: Vec3, full: f32) -> (Vec3, f32) {
    let way = [swing.release, swing.fastest]
        .into_iter()
        .find(|velocity| velocity.length() >= AIMED_BELOW)
        .unwrap_or(pointing)
        .normalize_or(Vec3::NEG_Z);
    let level = Vec2::new(way.x, way.z);
    let most = MOST_LOFT_DEGREES.to_radians();
    let way = if way.y.atan2(level.length()) > most && level.length() > 1e-3 {
        let across = level.normalize();
        Vec3::new(across.x * most.cos(), most.sin(), across.y * most.cos())
    } else {
        way
    };
    let strength = (swing.fastest.length() / full.max(0.1)).clamp(0.0, 1.0);
    (way, strength)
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
        // Turning back for long is a new stroke.
        assert_eq!(run(&mut whoosh, Vec3::NEG_X * 4.0, 30), 1);
        // A slow drift is silent; speeding up again the same way is new.
        assert_eq!(run(&mut whoosh, Vec3::NEG_X * 0.5, 30), 0);
        assert_eq!(run(&mut whoosh, Vec3::NEG_X * 4.0, 30), 1);
        // Too slow is never heard.
        let mut quiet = Whoosh::default();
        assert_eq!(run(&mut quiet, Vec3::Y * 1.5, 60), 0);
    }

    #[test]
    fn a_wobble_is_one_swing() {
        let mut whoosh = Whoosh::default();
        let heard = (0..90)
            .filter(|frame| {
                let way = if frame % 4 < 2 { Vec3::X } else { Vec3::NEG_X };
                whoosh.step(Some(way * 4.0), 2.0, DT)
            })
            .count();
        assert_eq!(heard, 1);
    }

    #[test]
    fn a_flick_back_is_no_new_stroke_a_long_one_is() {
        let mut whoosh = Whoosh::default();
        assert_eq!(run(&mut whoosh, Vec3::X * 4.0, 30), 1);
        // Back for 0.09 m: a flick.
        assert_eq!(run(&mut whoosh, Vec3::NEG_X * 4.0, 2), 0);
        assert_eq!(run(&mut whoosh, Vec3::X * 4.0, 30), 0);
        // Back for 0.4 m: a stroke.
        assert_eq!(run(&mut whoosh, Vec3::NEG_X * 4.0, 9), 1);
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
        let swing = throw.step(false, Some(Vec3::ZERO), DT).unwrap();
        assert_eq!(swing.fastest, Vec3::X * 5.0);
        assert!(swing.release.x > 1.0 && swing.release.x < 5.0, "{swing:?}");
        assert_eq!(throw.step(false, None, DT), None, "once");
        assert!(throws_saber(Vec3::X * 5.0, 2.0));
        assert!(
            !throws_saber(Vec3::Y * 5.0, 2.0),
            "straight down is no throw"
        );
        assert!(!throws_saber(Vec3::X * 1.0, 2.0));
    }

    #[test]
    fn a_grenade_goes_the_way_it_was_let_go() {
        let swing = |release: Vec3, fastest: Vec3| Swing { fastest, release };
        // An overhead throw: up fastest in the wind-up, forward and down as
        // it lets go.
        let overhead = swing(Vec3::new(0.0, -1.0, -4.0), Vec3::new(0.0, 8.0, -1.0));
        let (way, strength) = grenade_throw(overhead, Vec3::NEG_Z, 9.0);
        assert!(way.z < -0.9 && way.y < 0.0, "{way:?}");
        assert!(strength < 1.0);
        // Thrown straight up: lofted no more than `MOST_LOFT_DEGREES`.
        let up = swing(Vec3::new(0.0, 6.0, -0.5), Vec3::ZERO);
        let (way, _) = grenade_throw(up, Vec3::NEG_Z, 9.0);
        assert!(
            (way.y.asin().to_degrees() - MOST_LOFT_DEGREES).abs() < 0.1,
            "{way:?}"
        );
        let slow = swing(Vec3::X * 0.2, Vec3::X * 0.3);
        let (way, strength) = grenade_throw(slow, Vec3::NEG_Z, 5.0);
        assert_eq!(way, Vec3::NEG_Z);
        assert!(strength < 0.1);
    }
}
