//! Swings: a lightsaber or melee weapon in the right hand, swung fast
//! enough (`swing_speed` in vr.ini), makes the character swing that way.
//!
//! Jedi Academy picks a swing by the movement keys held as the attack
//! starts (the sim's `keys_quadrant`): a side key starts the blade on the
//! other side, forward raises it, back lowers it. So a swing of the
//! controller, seen across the head's view (right and up), is turned into
//! those keys with the attack, held a moment (`HOLD_S`), walking, so the
//! body barely steps: swung down, the top; swung right, from the left;
//! down and to the right, from the top left; and so on round the eight
//! ways (`swing_keys`). A thrust straight ahead makes none. One swing is
//! taken at most every `EVERY_S`.
//!
//! The blade the sim cuts with still follows the animation it picks, not
//! the controller: the swing chooses the move, the 1:1 blade is later.

use bevy::prelude::*;

use crate::settings::Action;

/// How long a swing holds its keys and the attack (seconds).
const HOLD_S: f32 = 0.12;
/// The least time between two swings (seconds).
const EVERY_S: f32 = 0.4;
/// How quickly the measured speed follows the controller (seconds).
const SMOOTH_S: f32 = 0.04;
/// A swing more ahead than across (by this much) is a thrust: none.
const THRUST: f32 = 1.5;

/// The swing being measured or played.
#[derive(Debug, Default)]
pub(super) struct Swing {
    last: Option<Vec3>,
    velocity: Vec3,
    /// The keys being held, and for how long still.
    playing: Option<((i8, i8), f32)>,
    since: f32,
}

impl Swing {
    /// The controller now at `at` (the play space's, metres), `dt` after
    /// the last frame, the head facing `forward` (flat): the keys and the
    /// attack to hold this frame, and whether the attack starts now. A
    /// `speed` of 0 swings never.
    pub(super) fn step(
        &mut self,
        at: Option<Vec3>,
        forward: Vec3,
        dt: f32,
        speed: f32,
    ) -> Option<((i8, i8), bool)> {
        self.since += dt;
        if let (Some(at), Some(last)) = (at, self.last)
            && dt > 0.0
        {
            let now = (at - last) / dt;
            let follow = (dt / SMOOTH_S).min(1.0);
            self.velocity += (now - self.velocity) * follow;
        }
        self.last = at;
        if let Some((keys, left)) = &mut self.playing {
            *left -= dt;
            let keys = *keys;
            if *left <= 0.0 {
                self.playing = None;
            }
            return Some((keys, false));
        }
        if speed <= 0.0 || at.is_none() || self.since < EVERY_S {
            return None;
        }
        let ahead = forward.with_y(0.0).normalize_or(Vec3::NEG_Z);
        let right = ahead.cross(Vec3::Y);
        let (across, up, onward) = (
            self.velocity.dot(right),
            self.velocity.y,
            self.velocity.dot(ahead),
        );
        let swept = Vec2::new(across, up).length();
        if swept < speed || onward.abs() > swept * THRUST {
            return None;
        }
        let keys = swing_keys(across, up);
        self.playing = Some((keys, HOLD_S));
        self.since = 0.0;
        Some((keys, true))
    }
}

/// The movement keys (forward, right) that make Jedi Academy swing the way
/// a blade moved `across` (to the right) and `up`: the eight ways, the
/// swing starting opposite where it goes.
pub(super) fn swing_keys(across: f32, up: f32) -> (i8, i8) {
    let eighth = std::f32::consts::FRAC_PI_4;
    // 0 to the right, counter-clockwise, in eighths.
    let way = (up.atan2(across) / eighth).round() as i32;
    match way.rem_euclid(8) {
        // Right: from the left.
        0 => (0, 127),
        // Up and right: from the bottom left.
        1 => (-127, 127),
        // Up: from the bottom, by which side it leans.
        2 if across < 0.0 => (-127, -127),
        2 => (-127, 127),
        // Up and left: from the bottom right.
        3 => (-127, -127),
        // Left: from the right.
        4 => (0, -127),
        // Down and left: from the top right.
        5 => (127, -127),
        // Down: from the top.
        6 => (127, 0),
        // Down and right: from the top left.
        _ => (127, 127),
    }
}

/// The actions holding `keys` (forward, right) walking, with the attack.
pub(super) fn swing_actions(keys: (i8, i8)) -> Vec<Action> {
    let mut held = vec![Action::Attack, Action::Walk];
    match keys.0.signum() {
        1 => held.push(Action::Forward),
        -1 => held.push(Action::Backward),
        _ => {}
    }
    match keys.1.signum() {
        1 => held.push(Action::Right),
        -1 => held.push(Action::Left),
        _ => {}
    }
    held
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The quadrant the sim's `keys_quadrant` gives for `keys`, as
    /// (forward, right): the blade's start.
    fn start(keys: (i8, i8)) -> &'static str {
        match (keys.1.signum(), keys.0.signum()) {
            (1, 1) => "TL",
            (1, -1) => "BL",
            (1, _) => "L",
            (-1, 1) => "TR",
            (-1, -1) => "BR",
            (-1, _) => "R",
            (_, 0) => "R",
            _ => "T",
        }
    }

    #[test]
    fn each_way_starts_opposite_where_it_goes() {
        assert_eq!(start(swing_keys(1.0, 0.0)), "L", "to the right");
        assert_eq!(start(swing_keys(-1.0, 0.0)), "R", "to the left");
        assert_eq!(start(swing_keys(0.0, -1.0)), "T", "down");
        assert_eq!(start(swing_keys(1.0, -1.0)), "TL", "down and right");
        assert_eq!(start(swing_keys(-1.0, -1.0)), "TR", "down and left");
        assert_eq!(start(swing_keys(1.0, 1.0)), "BL", "up and right");
        assert_eq!(start(swing_keys(-1.0, 1.0)), "BR", "up and left");
        assert_eq!(start(swing_keys(-0.1, 1.0)), "BR", "up, leaning left");
    }

    #[test]
    fn a_fast_sweep_swings_once_and_holds_a_moment() {
        let mut swing = Swing {
            since: 1.0,
            ..Swing::default()
        };
        let dt = 0.011;
        let forward = Vec3::NEG_Z;
        let mut x = 0.0;
        let mut started = 0;
        let mut held = 0;
        // Sweeping right at 3 m/s for a quarter of a second.
        for _ in 0..23 {
            if let Some((keys, starts)) =
                swing.step(Some(Vec3::new(x, 1.2, -0.4)), forward, dt, 2.0)
            {
                assert_eq!(keys, (0, 127));
                started += usize::from(starts);
                held += 1;
            }
            x += 3.0 * dt;
        }
        assert_eq!(started, 1, "once in EVERY_S");
        assert!(
            (10..=13).contains(&held),
            "held about HOLD_S: {held} frames"
        );
        // Slow, or a thrust ahead: none.
        let mut swing = Swing {
            since: 1.0,
            ..Swing::default()
        };
        let mut z = -0.3;
        for _ in 0..30 {
            assert_eq!(
                swing.step(Some(Vec3::new(0.0, 1.2, z)), forward, dt, 2.0),
                None
            );
            z -= 4.0 * dt;
        }
        // Off.
        let mut swing = Swing {
            since: 1.0,
            ..Swing::default()
        };
        let mut x = 0.0;
        for _ in 0..30 {
            assert_eq!(
                swing.step(Some(Vec3::new(x, 1.2, -0.4)), forward, dt, 0.0),
                None
            );
            x += 5.0 * dt;
        }
    }

    #[test]
    fn a_swing_holds_its_keys_walking_with_the_attack() {
        let held = swing_actions((127, -127));
        for action in [Action::Attack, Action::Walk, Action::Forward, Action::Left] {
            assert!(held.contains(&action), "{held:?}");
        }
        assert!(!held.contains(&Action::Right));
    }
}
