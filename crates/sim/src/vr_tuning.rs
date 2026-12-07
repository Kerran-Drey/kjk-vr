//! The VR fork's tuning of its 1:1 combat, which a player sets in `vr.ini`
//! and the game hands over (`set`): how fast a blade in a tracked hand must
//! move to cut (`sabers.tracked`), and how creatures pace themselves
//! against it (`ai.blades.calm`). The rulebook's values are the defaults.
//!
//! Live only, as the tracked hands are: it is kept beside the world, not
//! in it, so no save or replay holds it.

use std::sync::RwLock;

use rules::ai::blades::calm;

/// The 1:1 combat's numbers (`vr_tuning`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VrTuning {
    /// A blade in a tracked hand cuts while its tip moves faster than this
    /// (units a second), and strokes this close (ms) are one swing.
    pub tracked_speed: f32,
    pub tracked_gap_ms: u64,
    /// Out of 20, the chance that a tracked blade meeting a foe's swing
    /// starts a lock (`saber_locks.start.clash_odds`).
    pub lock_odds: i32,
    /// A lock with a tracked blade in it: how far each press pushes
    /// (frames of the lock's animation), how often the foe presses (a
    /// second), and how long after it starts no press counts (ms).
    pub lock_push: i32,
    pub lock_foe_rate: f32,
    pub lock_delay_ms: u64,
    /// Whether creatures pace themselves calmer against a held blade, and
    /// how (`ai.blades.calm`).
    pub calm: bool,
    pub walk_within: f32,
    pub circling_odds: i64,
    pub chain_most: i64,
    pub swing_speed: f32,
    pub retreat_ms: [u64; 2],
    pub rest_scale: f32,
    pub rest_ms: u64,
    /// Whether the character a player moves with tracked hands (VR) plays
    /// its idles standing still (`combat::idle`): off, it keeps its stance
    /// (the view rides its head in first person).
    pub own_idle: bool,
}

impl Default for VrTuning {
    fn default() -> Self {
        VrTuning {
            tracked_speed: rules::sabers::tracked::SPEED,
            tracked_gap_ms: rules::sabers::tracked::GAP_MS,
            lock_odds: rules::saber_locks::start::CLASH_ODDS,
            lock_push: rules::saber_locks::tracked::PUSH,
            lock_foe_rate: rules::saber_locks::tracked::FOE_RATE,
            lock_delay_ms: rules::saber_locks::tracked::DELAY_MS,
            calm: true,
            walk_within: calm::WALK_WITHIN,
            circling_odds: calm::CIRCLING_ODDS,
            chain_most: calm::CHAIN_MOST,
            swing_speed: calm::SWING_SPEED,
            retreat_ms: calm::RETREAT_MS,
            rest_scale: calm::REST_SCALE,
            rest_ms: calm::REST_MS,
            own_idle: true,
        }
    }
}

static TUNING: RwLock<Option<VrTuning>> = RwLock::new(None);

/// The tuning now: the last set, else the rulebook's.
pub fn get() -> VrTuning {
    TUNING
        .read()
        .ok()
        .and_then(|tuning| *tuning)
        .unwrap_or_else(VrTuning::default)
}

/// Sets the tuning, kept in bounds; `None` goes back to the rulebook's.
pub fn set(tuning: Option<VrTuning>) {
    let tuning = tuning.map(|t| VrTuning {
        tracked_speed: t.tracked_speed.max(1.0),
        chain_most: t.chain_most.clamp(1, 10),
        lock_odds: t.lock_odds.clamp(0, 20),
        lock_push: t.lock_push.clamp(1, 50),
        lock_foe_rate: t.lock_foe_rate.clamp(0.0, 30.0),
        circling_odds: t.circling_odds.clamp(0, 50),
        swing_speed: t.swing_speed.clamp(0.25, 1.0),
        retreat_ms: [
            t.retreat_ms[0].min(t.retreat_ms[1]),
            t.retreat_ms[1].max(t.retreat_ms[0]),
        ],
        rest_scale: t.rest_scale.max(0.0),
        ..t
    });
    if let Ok(mut now) = TUNING.write() {
        *now = tuning;
    }
}

/// The coding's version (`VrTuning::to_bytes`).
const TUNING_VERSION: u8 = 1;

impl VrTuning {
    /// Its bytes, as a co-op host shares them with its players (the VR
    /// fork's `net::session::Server::share_tuning`): a version, then each
    /// field little-endian in the struct's order, the flags last.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = vec![TUNING_VERSION];
        out.extend(self.tracked_speed.to_le_bytes());
        out.extend(self.tracked_gap_ms.to_le_bytes());
        out.extend(self.lock_odds.to_le_bytes());
        out.extend(self.lock_push.to_le_bytes());
        out.extend(self.lock_foe_rate.to_le_bytes());
        out.extend(self.lock_delay_ms.to_le_bytes());
        out.extend(self.walk_within.to_le_bytes());
        out.extend(self.circling_odds.to_le_bytes());
        out.extend(self.chain_most.to_le_bytes());
        out.extend(self.swing_speed.to_le_bytes());
        out.extend(self.retreat_ms[0].to_le_bytes());
        out.extend(self.retreat_ms[1].to_le_bytes());
        out.extend(self.rest_scale.to_le_bytes());
        out.extend(self.rest_ms.to_le_bytes());
        out.push(u8::from(self.calm) | (u8::from(self.own_idle) << 1));
        out
    }

    /// The tuning `to_bytes` coded; `None` for other bytes (another
    /// version, the wrong length).
    pub fn from_bytes(bytes: &[u8]) -> Option<VrTuning> {
        let (&version, mut rest) = bytes.split_first()?;
        if version != TUNING_VERSION {
            return None;
        }
        let mut take = |n: usize| -> Option<&[u8]> {
            let (head, tail) = rest.split_at_checked(n)?;
            rest = tail;
            Some(head)
        };
        let f32_ = |b: &[u8]| f32::from_le_bytes(b.try_into().unwrap_or([0; 4]));
        let u64_ = |b: &[u8]| u64::from_le_bytes(b.try_into().unwrap_or([0; 8]));
        let i64_ = |b: &[u8]| i64::from_le_bytes(b.try_into().unwrap_or([0; 8]));
        let i32_ = |b: &[u8]| i32::from_le_bytes(b.try_into().unwrap_or([0; 4]));
        let tuning = VrTuning {
            tracked_speed: f32_(take(4)?),
            tracked_gap_ms: u64_(take(8)?),
            lock_odds: i32_(take(4)?),
            lock_push: i32_(take(4)?),
            lock_foe_rate: f32_(take(4)?),
            lock_delay_ms: u64_(take(8)?),
            walk_within: f32_(take(4)?),
            circling_odds: i64_(take(8)?),
            chain_most: i64_(take(8)?),
            swing_speed: f32_(take(4)?),
            retreat_ms: [u64_(take(8)?), u64_(take(8)?)],
            rest_scale: f32_(take(4)?),
            rest_ms: u64_(take(8)?),
            calm: false,
            own_idle: false,
        };
        let flags = take(1)?[0];
        if !take(0)?.is_empty() || !rest.is_empty() {
            return None;
        }
        Some(VrTuning {
            calm: flags & 1 != 0,
            own_idle: flags & 2 != 0,
            ..tuning
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tuning_comes_back_from_its_bytes() {
        let tuning = VrTuning {
            lock_push: 6,
            lock_foe_rate: 12.0,
            calm: false,
            own_idle: true,
            retreat_ms: [700, 1500],
            ..VrTuning::default()
        };
        let bytes = tuning.to_bytes();
        assert_eq!(VrTuning::from_bytes(&bytes), Some(tuning));
        assert_eq!(VrTuning::from_bytes(&bytes[..bytes.len() - 1]), None);
        let mut longer = bytes.clone();
        longer.push(0);
        assert_eq!(VrTuning::from_bytes(&longer), None);
    }
}
