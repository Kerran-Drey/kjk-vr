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
    /// Those a conversation turned to face someone turn back as it ends
    /// (`turned_to_talk`).
    pub talk_turns_back: bool,
    /// 1:1 blaster blocking (`world::sabers::bolt_block`): a lightsaber
    /// in a tracked hand turns the bolts it is held in the way of, and
    /// lets the others through; off, the character turns them as the game
    /// does, by its stats and stance. The space around each such blade
    /// that still turns a bolt (`world::sabers::TrackedBlade`): `bolt_width`
    /// more either side of the blade, across it and facing where its holder
    /// looks (units), with `bolt_width_bonus` more at each bolt level (0 to
    /// 3, the Jedi Defense feats moved by the deflection bonus; units) up
    /// to `BOLT_WIDTH_MOST`; and `bolt_below` on past the hilt (units, at
    /// most the blade's length). With `bolt_any`, a bolt flying through
    /// that space is turned though it was not coming at the holder. By bolt
    /// level, the chance in a hundred that a turned bolt goes back at its
    /// shooter.
    pub bolt_blocking: bool,
    pub bolt_any: bool,
    pub bolt_width: f32,
    pub bolt_below: f32,
    pub bolt_width_bonus: [f32; 4],
    pub bolt_reflect: [u32; 4],
    /// Keep the tracked blades and their spaces for the view to draw
    /// (`shown_blades`): a debug aid.
    pub bolt_debug: bool,
}

impl Default for VrTuning {
    fn default() -> Self {
        let advanced = rules::sabers::tracked::bolts::WIDTH_ADV_M / collision::UNIT;
        let master = rules::sabers::tracked::bolts::WIDTH_MASTER_M / collision::UNIT;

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
            talk_turns_back: false,
            bolt_blocking: true,
            bolt_any: true,
            bolt_width: BOLT_WIDTH,
            bolt_below: 0.0,
            bolt_width_bonus: [0.0, 0.0, advanced, advanced + master],
            bolt_reflect: BOLT_REFLECT,
            bolt_debug: false,
        }
    }
}

/// The default base width of a tracked blade's bolt-blocking space.
pub const BOLT_WIDTH: f32 = rules::sabers::tracked::bolts::WIDTH_M / collision::UNIT;
/// The most that space reaches to either side of the blade.
pub const BOLT_WIDTH_MOST: f32 = rules::sabers::tracked::bolts::WIDTH_MOST;
/// The default chances that a turned bolt goes back at its shooter.
pub const BOLT_REFLECT: [u32; 4] = rules::sabers::tracked::bolts::REFLECT;

impl VrTuning {
    /// How far either side of a tracked blade a bolt is still turned at
    /// bolt `level` (units): `bolt_width` and its bonus, at most
    /// `BOLT_WIDTH_MOST`.
    pub fn bolt_width_at(&self, level: u8) -> f32 {
        let bonus = self.bolt_width_bonus[usize::from(level.min(3))];
        (self.bolt_width + bonus).clamp(0.0, BOLT_WIDTH_MOST)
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
        bolt_width: t.bolt_width.clamp(0.0, BOLT_WIDTH_MOST),
        bolt_below: t.bolt_below.clamp(0.0, BOLT_WIDTH_MOST * 2.0),
        bolt_width_bonus: t
            .bolt_width_bonus
            .map(|bonus| bonus.clamp(0.0, BOLT_WIDTH_MOST)),
        bolt_reflect: t.bolt_reflect.map(|chance| chance.min(100)),
        ..t
    });
    if let Ok(mut now) = TUNING.write() {
        *now = tuning;
    }
}

/// A lightsaber held in a tracked hand as the last authority step had it,
/// for the view's debug drawing of 1:1 blaster blocking
/// (`VrTuning::bolt_debug`): its holder (the body's sim id), muzzle and tip
/// (units), the unit way across it its space spreads along, the blade's own
/// reach for bolts either side, and how much more its space reaches either
/// side and on past the hilt (units).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShownBlade {
    pub holder: u32,
    pub muzzle: [f32; 3],
    pub tip: [f32; 3],
    pub side: [f32; 3],
    pub reach: f32,
    pub width: f32,
    pub below: f32,
}

static SHOWN: RwLock<Vec<ShownBlade>> = RwLock::new(Vec::new());

/// The tracked blades the last authority step kept (`show_blades`); none
/// unless `VrTuning::bolt_debug`.
pub fn shown_blades() -> Vec<ShownBlade> {
    SHOWN
        .read()
        .map(|shown| shown.clone())
        .unwrap_or_else(|_| Vec::new())
}

/// Keeps `blades` for the view (`shown_blades`).
pub fn show_blades(blades: Vec<ShownBlade>) {
    if let Ok(mut shown) = SHOWN.write() {
        *shown = blades;
    }
}

/// A bolt a tracked blade turned (`VrTuning::bolt_debug`): where, the way
/// it went, and whether it went back at its shooter.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TurnedBolt {
    pub at: [f32; 3],
    pub way: [f32; 3],
    pub back: bool,
}

static TURNED: RwLock<Vec<TurnedBolt>> = RwLock::new(Vec::new());

/// Notes a turned bolt for the view's log, while `bolt_debug` is on.
pub fn note_turned(bolt: TurnedBolt) {
    if get().bolt_debug
        && let Ok(mut turned) = TURNED.write()
        && turned.len() < 64
    {
        turned.push(bolt);
    }
}

/// A body a conversation turned (`VrTuning::talk_turns_back`): the
/// conversation, the body, and where it stood (metres) and faced (degrees)
/// before.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Turned {
    talk: u32,
    who: u32,
    at: [f32; 3],
    yaw: f32,
}

static TALKED: RwLock<Vec<Turned>> = RwLock::new(Vec::new());

/// How far a body may move from where it stood and still turn back.
const STAYED_M: f32 = rules::dialogue::own_eyes::TURN_BACK_WITHIN_M;

/// Notes, as conversation `talk` first turns body `who`, where it stands
/// and faces; nothing while `talk_turns_back` is off.
pub fn turned_to_talk(talk: u32, who: u32, at: [f32; 3], yaw: f32) {
    if get().talk_turns_back
        && let Ok(mut talked) = TALKED.write()
        && !talked.iter().any(|t| (t.talk, t.who) == (talk, who))
        && talked.len() < 64
    {
        talked.push(Turned { talk, who, at, yaw });
    }
}

/// The bodies conversation `talk` turned, as it ends, and the yaw each
/// turns back to: those still where they stood (`stands`, none for one
/// gone or dead).
pub fn turn_back(talk: u32, stands: impl Fn(u32) -> Option<[f32; 3]>) -> Vec<(u32, f32)> {
    let Ok(mut talked) = TALKED.write() else {
        return Vec::new();
    };
    let (over, going): (Vec<Turned>, Vec<Turned>) =
        talked.drain(..).partition(|turned| turned.talk == talk);
    *talked = going;
    over.into_iter()
        .filter(|turned| {
            stands(turned.who).is_some_and(|now| {
                let off = (0..3).map(|i| (now[i] - turned.at[i]).powi(2)).sum::<f32>();
                off.sqrt() <= STAYED_M
            })
        })
        .map(|turned| (turned.who, turned.yaw))
        .collect()
}

/// The bolts turned since last asked (`note_turned`).
pub fn take_turned() -> Vec<TurnedBolt> {
    TURNED
        .write()
        .map(|mut turned| std::mem::take(&mut *turned))
        .unwrap_or_else(|_| Vec::new())
}

/// The coding's version (`VrTuning::to_bytes`).
/// 3: with 1:1 blaster blocking (its switch, space and chances; the debug
/// drawing stays each player's own).
/// 4: the bonuses absolute, and `bolt_any`.
const TUNING_VERSION: u8 = 4;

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
        out.extend(self.bolt_width.to_le_bytes());
        out.extend(self.bolt_below.to_le_bytes());
        for bonus in self.bolt_width_bonus {
            out.extend(bonus.to_le_bytes());
        }
        for chance in self.bolt_reflect {
            out.extend(chance.to_le_bytes());
        }
        out.push(
            u8::from(self.calm)
                | (u8::from(self.own_idle) << 1)
                | (u8::from(self.bolt_blocking) << 2)
                | (u8::from(self.bolt_any) << 3)
                | (u8::from(self.talk_turns_back) << 4),
        );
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
        let u32_ = |b: &[u8]| u32::from_le_bytes(b.try_into().unwrap_or([0; 4]));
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
            bolt_width: f32_(take(4)?),
            bolt_below: f32_(take(4)?),
            bolt_width_bonus: [
                f32_(take(4)?),
                f32_(take(4)?),
                f32_(take(4)?),
                f32_(take(4)?),
            ],
            bolt_reflect: [
                u32_(take(4)?),
                u32_(take(4)?),
                u32_(take(4)?),
                u32_(take(4)?),
            ],
            calm: false,
            own_idle: false,
            talk_turns_back: false,
            bolt_blocking: false,
            bolt_any: false,
            bolt_debug: false,
        };
        let flags = take(1)?[0];
        if !take(0)?.is_empty() || !rest.is_empty() {
            return None;
        }
        Some(VrTuning {
            calm: flags & 1 != 0,
            own_idle: flags & 2 != 0,
            talk_turns_back: flags & 16 != 0,
            bolt_blocking: flags & 4 != 0,
            bolt_any: flags & 8 != 0,
            ..tuning
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Those a conversation turned turn back to how they first stood as it
    /// ends, but for one who walked off or is gone; another conversation's
    /// wait for their own.
    #[test]
    fn the_turned_turn_back() {
        let on = VrTuning {
            talk_turns_back: true,
            ..VrTuning::default()
        };
        assert_eq!(VrTuning::from_bytes(&on.to_bytes()), Some(on));
        let (talk, other) = (900_001, 900_002);
        turned_to_talk(talk, 1, [0.0; 3], 10.0);
        assert!(turn_back(talk, |_| Some([0.0; 3])).is_empty(), "off");
        set(Some(on));
        turned_to_talk(talk, 1, [0.0; 3], 10.0);
        turned_to_talk(talk, 1, [0.0; 3], 99.0);
        turned_to_talk(talk, 2, [0.0; 3], 20.0);
        turned_to_talk(talk, 3, [0.0; 3], 30.0);
        turned_to_talk(other, 4, [0.0; 3], 40.0);
        set(None);
        let stands = |who| match who {
            2 => Some([2.0, 0.0, 0.0]),
            3 => None,
            _ => Some([0.1, 0.0, 0.0]),
        };
        assert_eq!(turn_back(talk, stands), [(1, 10.0)]);
        assert!(turn_back(talk, stands).is_empty());
        assert_eq!(turn_back(other, stands), [(4, 40.0)]);
    }

    #[test]
    fn a_tuning_comes_back_from_its_bytes() {
        let tuning = VrTuning {
            lock_push: 6,
            lock_foe_rate: 12.0,
            calm: false,
            own_idle: true,
            retreat_ms: [700, 1500],
            bolt_blocking: true,
            bolt_width: 6.0,
            bolt_below: 12.0,
            bolt_width_bonus: [0.0, 1.0, 3.0, 6.0],
            bolt_any: true,
            bolt_reflect: [0, 5, 20, 45],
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
