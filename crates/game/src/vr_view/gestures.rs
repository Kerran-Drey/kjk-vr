//! What the hands' motion does beyond cutting (the VR fork's):
//!
//! - A held lightsaber's or melee weapon's swing is heard (`Whoosh`): a
//!   swing is the blade's tip past `swing_sound` (m/s) one way for
//!   `swing_sound_distance` (metres); the next begins as the tip turns
//!   (`PIVOT_DEGREES`) or after it slows. Each sound plays to its end, and
//!   a swing made meanwhile is skipped; the faster the swing, the shorter
//!   the sound it plays (`by_speed`).
//!   In combat or out of it, as the controller moves, not as the sim's
//!   strokes are counted (which only counts them near someone). Jedi
//!   Academy VR (JKXR) does the same from the controller's speed: a swing
//!   past its velocity trigger presses the attack whose animation plays
//!   the sound.
//! - A throw (`Throw`): the right trigger held, the right hand swung, and
//!   the trigger let go. The swing is the fastest moment of the hand in the
//!   `PEAK_S` before the trigger went up: a lightsaber is thrown (a staff
//!   with both blades lit; `sim::Command::throw`) when that swing went sideways at
//!   `saber_throw_speed` or more (it flies straight where the head looks,
//!   `saber_throw_lift` higher); a readied grenade flies the way the hand
//!   moved at its fastest just before (`GRENADE_S`; as a trigger goes up the
//!   arm is already on its way down), as high as it went, its strength in
//!   step with that speed, `grenade_most` of the game's full throw at
//!   `grenade_full_speed` or faster (`sim::Command::throw`). Let go without
//!   a swing it stays in the hand, or drops from an opened one.

use std::collections::VecDeque;

use bevy::prelude::*;

/// How quickly the measured speed follows the controller (seconds).
const SMOOTH_S: f32 = 0.03;
/// Below this share of the start speed a swing is over: the next fast
/// motion is a new swing.
const CALM_SHARE: f32 = 0.5;
/// A turn of the tip's way this large (degrees), then kept to within
/// `KEPT_DEGREES` at speed for the stroke distance (`swing_sound_distance`),
/// is a new swing: a flick or a wobble is not.
const PIVOT_DEGREES: f32 = 75.0;
const KEPT_DEGREES: f32 = 60.0;
/// A swing this many times the least speed heard, or faster, plays the
/// shortest sound; `NEIGHBOURS` sounds either side of the one its speed
/// picks may play instead, so the same one does not play every time.
const FAST_SHARE: f32 = 3.0;
const NEIGHBOURS: f32 = 3.0;
/// The hand's way as it lets go: its motion over this long (seconds).
const RELEASE_S: f32 = 0.08;
/// How long before the trigger is let go the swing counts (seconds).
const PEAK_S: f32 = 0.3;
/// How long a grenade's throw is sent after the trigger goes up (seconds),
/// so the sim's tick that lets the grenade go sees it.
pub(super) const THROW_SEND_S: f32 = 0.3;
/// Slower than this (m/s), a hand that lets the trigger go throws nothing.
const SWUNG_FROM: f32 = 2.0;
/// How long the trigger is held to arm a grenade (seconds; shorter than the
/// sim's own priming, `grenades::by_hand`).
pub(super) const ARM_S: f32 = 0.35;
/// How long before the trigger is let go a grenade's swing counts, and how
/// far either side of its fastest moment its way is taken over (seconds).
const GRENADE_S: f32 = 0.2;
const ROUND_S: f32 = 0.025;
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

/// A blade's swing sounds, by its tip's velocity: when a swing is heard,
/// and how fast it went (`Whoosh::step`). A swing is the tip at speed one
/// way (within `KEPT_DEGREES`) for the stroke distance; a turn of
/// `PIVOT_DEGREES` or more, or a fresh start after slowing, begins the
/// next. A sound plays to its end: a swing made while one plays is
/// skipped, not heard late (`busy`).
#[derive(Debug, Default)]
pub(super) struct Whoosh {
    /// The way of the last swing, heard or skipped, while the tip moves.
    stroke: Option<Vec3>,
    /// What may be the next swing: its way, how far the tip has gone that
    /// way at speed (metres), and its fastest (m/s).
    turning: Option<(Vec3, f32, f32)>,
    /// How long the sound playing has left (seconds).
    pub busy: f32,
}

impl Whoosh {
    /// A swing goes on that was far enough to be one.
    pub(super) fn swinging(&self) -> bool {
        self.stroke.is_some()
    }

    /// With the tip at `velocity` (none: no blade, or it is not lit), a
    /// swing at least `start` m/s over `distance` metres: a swing heard
    /// now, at its fastest speed. The caller sets `busy` to its sound's
    /// length.
    pub(super) fn step(
        &mut self,
        velocity: Option<Vec3>,
        start: f32,
        distance: f32,
        dt: f32,
    ) -> Option<f32> {
        self.busy = (self.busy - dt).max(0.0);
        let Some(velocity) = velocity.filter(|_| start > 0.0) else {
            self.stroke = None;
            self.turning = None;
            return None;
        };
        let speed = velocity.length();
        let way = velocity / speed.max(f32::EPSILON);
        if speed < start * CALM_SHARE {
            self.stroke = None;
            self.turning = None;
            return None;
        }
        // A new swing may begin: from rest, or turned from the last.
        if self.turning.is_none() && speed >= start {
            let turned = self
                .stroke
                .is_none_or(|heard| heard.angle_between(way).to_degrees() >= PIVOT_DEGREES);
            if turned {
                self.turning = Some((way, 0.0, 0.0));
            }
        }
        let (turned, gone, fastest) = self.turning?;
        if speed < start || turned.angle_between(way).to_degrees() > KEPT_DEGREES {
            self.turning = None;
            return None;
        }
        let (gone, fastest) = (gone + speed * dt, fastest.max(speed));
        if gone < distance {
            self.turning = Some((turned, gone, fastest));
            return None;
        }
        // A swing: heard, unless a sound still plays.
        self.stroke = Some(way);
        self.turning = None;
        (self.busy <= 0.0).then_some(fastest)
    }
}

/// Which of `lengths` (each sound's seconds, any order) a swing at `speed`
/// plays, `start` the least speed heard: the faster, the shorter, as a
/// quick strike is over sooner; `roll` (0 to 1) picks between neighbours.
pub(super) fn by_speed(lengths: &[f32], speed: f32, start: f32, roll: f32) -> Option<usize> {
    if lengths.is_empty() {
        return None;
    }
    let mut order: Vec<usize> = (0..lengths.len()).collect();
    order.sort_by(|a, b| lengths[*a].total_cmp(&lengths[*b]));
    // `FAST_SHARE` times the least speed or more: the shortest.
    let fast = ((speed - start) / (start * (FAST_SHARE - 1.0)).max(0.01)).clamp(0.0, 1.0);
    let last = (order.len() - 1) as f32;
    let at = (1.0 - fast) * last + (roll - 0.5) * NEIGHBOURS;
    Some(order[at.round().clamp(0.0, last) as usize])
}

/// A swing as the trigger was let go: its fastest moment's velocity, and
/// the hand's as it let go (m/s).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Swing {
    pub fastest: Vec3,
    pub release: Vec3,
    /// What a grenade is thrown by (`GRENADE_S`).
    pub grenade: Vec3,
}

/// The grenade in the right hand (`gestures`, `play_scheme`).
#[derive(Resource, Debug, Default)]
pub(super) struct Armed {
    /// Armed: thrown when it is let go, until then live in the hand.
    pub on: bool,
    /// The hand swings: the trigger let go now throws.
    pub swings: bool,
    /// The trigger was held the frame before.
    pub pulled: bool,
}

/// Bare hands that fight as they really move (`sim::holds::OWN_FISTS`): a
/// hand this fast (m/s) for this far (metres) swings, and rests its sound so
/// long after each (seconds).
pub(super) const FIST_SPEED: f32 = 1.8;
pub(super) const FIST_SWING_M: f32 = 0.1;
pub(super) const FIST_REST_S: f32 = 0.12;

/// The hand (0 right, 1 left) whose bare fist swung last, for the rumble of
/// its hit (`hands::feedback`).
#[derive(Resource, Debug, Default)]
pub(super) struct LastFist(pub usize);

/// The mean velocity over the last `span` seconds before `clock` of `recent`
/// (when and how fast); its fastest where that has none.
fn let_go(recent: &[(f32, Vec3)], clock: f32, span: f32) -> Vec3 {
    let last: Vec<Vec3> = (recent.iter())
        .filter(|(at, _)| clock - at <= span)
        .map(|(_, velocity)| *velocity)
        .collect();
    if last.is_empty() {
        return (recent.iter().map(|(_, velocity)| *velocity))
            .max_by(|a, b| a.length().total_cmp(&b.length()))
            .unwrap_or(Vec3::ZERO);
    }
    last.iter().sum::<Vec3>() / last.len() as f32
}

/// The mean velocity round the fastest moment of the last `GRENADE_S` before
/// `clock`, of `recent` (when and how fast), while the hand went about the
/// way it did as it let go (`release`): the wind-up back is no throw.
fn thrown_by(recent: &[(f32, Vec3)], clock: f32, release: Vec3) -> Vec3 {
    let late = || {
        (recent.iter())
            .filter(|(at, velocity)| clock - at <= GRENADE_S && velocity.dot(release) > 0.0)
    };
    let Some((peak, _)) = late().max_by(|a, b| a.1.length().total_cmp(&b.1.length())) else {
        return Vec3::ZERO;
    };
    let round: Vec<Vec3> = late()
        .filter(|(at, _)| (at - peak).abs() <= ROUND_S)
        .map(|(_, velocity)| *velocity)
        .collect();
    round.iter().sum::<Vec3>() / round.len() as f32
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

    /// Whether the hand swings now, fast enough for a grenade's throw.
    pub(super) fn swings(&self) -> bool {
        let recent: Vec<(f32, Vec3)> = self.recent.iter().copied().collect();
        let release = let_go(&recent, self.clock, RELEASE_S);
        thrown_by(&recent, self.clock, release).length() >= SWUNG_FROM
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
        let release = let_go(&recent, clock, RELEASE_S + dt);
        Some(Swing {
            fastest,
            release,
            grenade: thrown_by(&recent, clock, release),
        })
    }
}

/// Whether `swing` (Bevy's axes, +Y up) throws a lightsaber: sideways at
/// `least` (m/s) or faster, more across than up or down.
pub(super) fn throws_saber(swing: Vec3, least: f32) -> bool {
    let across = Vec2::new(swing.x, swing.z).length();
    least > 0.0 && across >= least && swing.y.abs() <= LEVEL_SHARE * swing.length()
}

/// A grenade's way and strength (0 to 1) from the hand's `velocity` (Bevy's
/// axes, +Y up): the way it moved, however high, in step with its speed,
/// `cap` (of the game's full throw) at `full` (m/s) or faster. A hand slower
/// than `SWUNG_FROM` lets it drop from where it is.
pub(super) fn grenade_throw(velocity: Vec3, (full, cap): (f32, f32)) -> (Vec3, f32) {
    let way = velocity.normalize_or(Vec3::NEG_Y);
    let strength = (velocity.length() / full.max(0.1)).clamp(0.0, 1.0) * cap.clamp(0.0, 1.0);
    (way, strength)
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f32 = 1.0 / 90.0;

    fn run(whoosh: &mut Whoosh, velocity: Vec3, frames: usize) -> usize {
        (0..frames)
            .filter(|_| {
                let heard = whoosh.step(Some(velocity), 2.0, 0.4, DT).is_some();
                if heard {
                    whoosh.busy = 0.5;
                }
                heard
            })
            .count()
    }

    #[test]
    fn one_sound_a_swing() {
        let mut whoosh = Whoosh::default();
        assert_eq!(
            run(&mut whoosh, Vec3::X * 4.0, 90),
            1,
            "a long swing is one sound"
        );
        // Turning back for long is a new swing, once the sound is over.
        assert_eq!(run(&mut whoosh, Vec3::NEG_X * 4.0, 30), 1);
        // A slow drift is silent; speeding up again the same way is new.
        assert_eq!(run(&mut whoosh, Vec3::NEG_X * 0.5, 60), 0);
        assert_eq!(run(&mut whoosh, Vec3::NEG_X * 4.0, 30), 1);
        // Too slow is never heard.
        let mut quiet = Whoosh::default();
        assert_eq!(run(&mut quiet, Vec3::Y * 1.5, 60), 0);
        // Too short a motion is no swing.
        let mut short = Whoosh::default();
        assert_eq!(run(&mut short, Vec3::Y * 4.0, 8), 0, "0.36 m");
    }

    #[test]
    fn a_wobble_is_no_swing() {
        let mut whoosh = Whoosh::default();
        let heard = (0..90)
            .filter(|frame| {
                let way = if frame % 8 < 4 { Vec3::X } else { Vec3::NEG_X };
                whoosh.step(Some(way * 4.0), 2.0, 0.4, DT).is_some()
            })
            .count();
        assert_eq!(heard, 0);
    }

    #[test]
    fn a_swing_while_a_sound_plays_is_skipped() {
        // Across (heard, its sound 0.5 s), up quickly (skipped: the sound
        // plays on), then down (heard: the sound is over).
        let mut whoosh = Whoosh::default();
        assert_eq!(run(&mut whoosh, Vec3::X * 4.0, 12), 1);
        assert_eq!(run(&mut whoosh, Vec3::Y * 6.0, 40), 0);
        assert_eq!(run(&mut whoosh, Vec3::NEG_Y * 6.0, 30), 1);
    }

    #[test]
    fn faster_swings_play_shorter_sounds() {
        let lengths = [0.9, 0.4, 0.6];
        assert_eq!(by_speed(&lengths, 8.0, 2.0, 0.5), Some(1), "fast: shortest");
        assert_eq!(by_speed(&lengths, 2.0, 2.0, 0.5), Some(0), "slow: longest");
        assert_eq!(by_speed(&lengths, 4.0, 2.0, 0.5), Some(2));
        assert_eq!(by_speed(&[], 4.0, 2.0, 0.5), None);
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
    fn a_grenade_goes_as_the_arm_threw_it_not_as_it_came_down() {
        // Overhead: a wind-up up and back, forward at speed, then down as
        // the trigger goes up.
        let mut throw = Throw::default();
        let mut run = |velocity: Vec3, frames: usize| {
            for _ in 0..frames {
                assert!(throw.step(true, Some(velocity), DT).is_none());
            }
        };
        run(Vec3::new(0.0, 6.0, 7.0), 9);
        run(Vec3::new(0.0, 2.0, -5.0), 4);
        run(Vec3::new(0.0, 1.0, -6.0), 5);
        run(Vec3::new(0.0, -1.0, -5.0), 4);
        run(Vec3::new(0.0, -4.0, -3.0), 5);
        let swing = throw.step(false, None, DT).unwrap();
        assert!(swing.release.y < -1.0);
        let (way, strength) = grenade_throw(swing.grenade, (9.0, 0.6));
        assert!(way.z < -0.95 && way.y > -0.05, "{way:?}");
        assert!((strength - 0.4).abs() < 0.05, "{strength}");
    }

    #[test]
    fn the_hand_swings_only_at_a_throws_speed() {
        let mut throw = Throw::default();
        for (speed, swings) in [(0.3, false), (6.0, true), (1.2, false)] {
            for _ in 0..30 {
                throw.step(true, Some(Vec3::NEG_Z * speed), DT);
            }
            assert_eq!(throw.swings(), swings, "{speed} m/s");
        }
    }

    #[test]
    fn a_grenade_flies_in_step_with_the_hand() {
        let (_, half) = grenade_throw(Vec3::NEG_Z * 3.0, (6.0, 0.6));
        assert!((half - 0.3).abs() < 1e-5, "{half}");
        let (_, capped) = grenade_throw(Vec3::NEG_Z * 20.0, (6.0, 0.6));
        assert!((capped - 0.6).abs() < 1e-5, "{capped}");
        // As steep as it went.
        let (way, _) = grenade_throw(Vec3::new(0.0, 6.0, -1.0), (9.0, 1.0));
        assert!(way.y.asin().to_degrees() > 75.0, "{way:?}");
        // A still hand's falls.
        assert_eq!(grenade_throw(Vec3::ZERO, (9.0, 1.0)), (Vec3::NEG_Y, 0.0));
    }
}
