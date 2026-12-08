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
    /// 1:1 blaster blocking (`world::sabers::bolt_block`): a lightsaber
    /// in a tracked hand turns the bolts it is held in the way of, and
    /// lets the others through; off, the character turns them as the game
    /// does, by its stats and stance. By bolt level (0 to 3, the Jedi
    /// Defense feats moved by the deflection bonus), how wide around the
    /// blade a bolt is still turned (a cone from the hilt, degrees either
    /// side) and the chance in a hundred that a turned bolt goes back at
    /// its shooter.
    pub bolt_blocking: bool,
    pub bolt_cone: [f32; 4],
    pub bolt_reflect: [u32; 4],
    /// Keep the tracked blades and their cones for the view to draw
    /// (`shown_blades`): a debug aid.
    pub bolt_debug: bool,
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
            bolt_blocking: true,
            bolt_cone: BOLT_CONE,
            bolt_reflect: BOLT_REFLECT,
            bolt_debug: false,
        }
    }
}

/// 1:1 blaster blocking's defaults by bolt level: the first level (and a
/// character without Jedi Defense) turns only what meets the blade and
/// sends none back; each level more turns bolts a little wider of it and
/// sends more back at the shooter.
pub const BOLT_CONE: [f32; 4] = [0.0, 0.0, 6.0, 12.0];
pub const BOLT_REFLECT: [u32; 4] = [0, 0, 10, 30];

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
        bolt_cone: t.bolt_cone.map(|cone| cone.clamp(0.0, 30.0)),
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
/// (units), the blade's own reach for bolts either side (units) and the
/// cone around it (degrees).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShownBlade {
    pub holder: u32,
    pub muzzle: [f32; 3],
    pub tip: [f32; 3],
    pub reach: f32,
    pub cone: f32,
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

/// The bolts turned since last asked (`note_turned`).
pub fn take_turned() -> Vec<TurnedBolt> {
    TURNED
        .write()
        .map(|mut turned| std::mem::take(&mut *turned))
        .unwrap_or_else(|_| Vec::new())
}
