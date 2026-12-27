//! The tracked blades' probes (`kjk sim probes --only "tracked blades"`,
//! the VR fork's 1:1 blades, `world::sabers`): duels of the `m6` trace's
//! made-up fighters where a seat holds its blade in a tracked hand
//! (`Command::blades`, the `x` key: degrees left of its view). A tracked
//! blade swept fast through a foe at rest hurts it, though the foe's guard
//! would have turned an animated swing; held still it hurts no one; a foe's
//! tracked blade held in its way turns it; and a tracked foe takes
//! animated swings on its body when its blade is not in the way. A body
//! holding a tracked blade stands as with none lit, and a creature against
//! it paces itself calmer (`ai.blades.calm`). A gunner's bolts are turned
//! by a tracked blade held in their way and get through one held out of it
//! (1:1 blaster blocking); at the top level some go back at the gunner.

use super::duels::play;
use crate::Seat;
use crate::probe::{Checks, check};
use crate::snapshot::Snapshot;

/// Two medium-style players 45 units apart facing each other, lit (an
/// attack lights a blade), under JA's rules, then `then`.
fn duel(then: &str) -> String {
    format!(
        "scenario probe\nrules ja\nseed 7\n\
         fighter 0 medium x=0 defence=2 tiers=2 fp=100 hp=400\n\
         fighter 1 medium x=45 yaw=180 defence=2 tiers=2 fp=100 hp=400\n\
         begin\ntick 1 b0=attack b1=attack\ntick 60\n{then}\n"
    )
}

/// Seat `n`'s hit points at the end of `ticks`.
fn hp(ticks: &[Snapshot], n: u8) -> Option<i32> {
    ticks
        .last()?
        .own(Seat(n))
        .and_then(|entity| entity.fighter)
        .map(|f| f.hp)
}

/// Seat 0's blade swept from `from` to `to` degrees (left of its view) in
/// `steps` ticks, `rounds` times there and back; seat 1 holding its own
/// tracked blade at `guard` degrees, tipped up 30 degrees, if any.
fn sweeps(from: f32, to: f32, steps: usize, rounds: usize, guard: Option<f32>) -> String {
    let held = guard.map_or(String::new(), |at| format!(" x1={at} z1=-30"));
    let mut lines = Vec::new();
    for _ in 0..rounds {
        for (a, b) in [(from, to), (to, from)] {
            for step in 0..=steps {
                let at = a + (b - a) * step as f32 / steps as f32;
                lines.push(format!("tick 1 x0={at}{held}"));
            }
            lines.push(format!("tick 30 x0={b}{held}"));
        }
    }
    lines.join("\n")
}

/// A fast sweep across the foe hurts it (it stands at rest, its guard up).
fn swept_hurts() -> Result<String, String> {
    let ticks = play(&duel(&sweeps(70.0, -70.0, 4, 3, None)))?;
    let left = hp(&ticks, 1).ok_or("no foe")?;
    check(
        left < 40_000,
        format!("the foe kept {left} of 40000 (hundredths)"),
    )
}

/// The same blade held still across the foe's body hurts no one.
fn still_harms_none() -> Result<String, String> {
    let ticks = play(&duel("tick 120 x0=0"))?;
    let left = hp(&ticks, 1).ok_or("no foe")?;
    check(
        left == 40_000,
        format!("the foe kept {left} of 40000 (hundredths)"),
    )
}

/// A fast sweep turned by the foe's tracked blade held in its way: the
/// foe unhurt, a parry recorded.
fn met_blade_turns() -> Result<String, String> {
    let ticks = play(&duel(&sweeps(70.0, -70.0, 4, 3, Some(0.0))))?;
    let left = hp(&ticks, 1).ok_or("no foe")?;
    let parried = ticks.iter().any(|tick| {
        tick.own(Seat(1))
            .and_then(|entity| entity.fighter)
            .is_some_and(|f| {
                f.events
                    .iter()
                    .flatten()
                    .any(|event| event.result == crate::combat::fighter::Outcome::Parried)
            })
    });
    check(
        left == 40_000 && parried,
        format!("the foe kept {left} of 40000 (hundredths); parried: {parried}"),
    )
}

/// Animated swings land on a foe whose tracked blade is held out of
/// their way (behind it, tipped up): nothing of its body turns them.
fn tracked_foe_has_no_guard() -> Result<String, String> {
    let ticks = play(&duel("tick 300 b0=attack x1=180 z1=-30"))?;
    let left = hp(&ticks, 1).ok_or("no foe")?;
    check(
        left < 40_000,
        format!("the foe kept {left} of 40000 (hundredths)"),
    )
}

/// Holding the attack button with a tracked blade starts no attack of the
/// body's: its blade swings only as its hand does.
fn no_animated_attack() -> Result<String, String> {
    let ticks = play(&duel("tick 120 b0=attack x0=60"))?;
    let attacked = ticks.iter().any(|tick| {
        tick.own(Seat(0))
            .and_then(|entity| entity.fighter)
            .is_some_and(|f| f.saber.current_move.attack())
    });
    let left = hp(&ticks, 1).ok_or("no foe")?;
    check(
        !attacked && left == 40_000,
        format!("attacked: {attacked}; the foe kept {left} of 40000"),
    )
}

/// A body whose blade is held in a tracked hand stands as with no blade
/// lit (the headset's eyes at a standing height), and a foe's animated
/// blade still takes its medium style's stance.
fn tracked_stands_plain() -> Result<String, String> {
    let ticks = play(&duel("tick 240 x0=60\ntick 60 x0=60"))?;
    let legs = |n: u8| {
        ticks
            .last()
            .and_then(|tick| tick.own(Seat(n)))
            .and_then(|entity| entity.player)
            .map(|ps| ps.legs.anim)
    };
    let (held, animated) = (legs(0), legs(1));
    check(
        held == Some(crate::motion::Anim::BOTH_STAND1)
            && animated == Some(crate::motion::Anim::BOTH_STAND2),
        format!("the tracked body's legs play {held:?}, the foe's {animated:?}"),
    )
}

/// A lock begun by a foe's swing meeting a held blade, the player pressing
/// every `press_every` ticks (0: never): the ticks it began and ended at,
/// and how the player's body came out of it.
fn lock_fight(press_every: usize) -> Result<(usize, usize, String), String> {
    let before = crate::vr_tuning::get();
    crate::vr_tuning::set(Some(crate::vr_tuning::VrTuning {
        lock_odds: 20,
        ..before
    }));
    let guard = " x0=0 z0=-30";
    let mut lines = Vec::new();
    // The foe attacks; the player presses throughout (no attack of its own
    // until locked: its blade is held).
    for n in 0..1200 {
        let foe = if n % 5 == 0 { " b1=attack" } else { "" };
        let press = if press_every > 0 && n % press_every == 0 {
            " b0=attack"
        } else {
            ""
        };
        lines.push(format!("tick 1{guard}{foe}{press}"));
    }
    let played = play(&duel(&lines.join("\n")));
    crate::vr_tuning::set(Some(before));
    let ticks = played?;
    let locked = |tick: &Snapshot| {
        tick.own(Seat(0))
            .and_then(|entity| entity.fighter)
            .is_some_and(|f| f.saber.lock.is_some())
    };
    let start = ticks.iter().position(locked).ok_or("no lock")?;
    let end = start
        + ticks[start..]
            .iter()
            .position(|tick| !locked(tick))
            .ok_or("no end")?;
    let outcome = ticks[end]
        .own(Seat(0))
        .and_then(|entity| entity.player)
        .map(|ps| format!("{:?}", ps.torso.anim))
        .unwrap_or_default();
    Ok((start, end, outcome))
}

/// A lock with a held blade is the presses': pressing fast the player wins
/// it, not pressing loses it, and it lasts long enough to press (over a
/// second either way).
fn tracked_lock() -> Result<String, String> {
    let (start, end, pressing) = lock_fight(3)?;
    let (idle_start, idle_end, idle) = lock_fight(0)?;
    // The winner comes out in its break's attack, the loser floored.
    let won = !pressing.contains("KNOCKDOWN") && !pressing.ends_with("_L");
    let lost = idle.contains("KNOCKDOWN") || idle.ends_with("_L");
    check(
        won && lost && end - start > 40 && idle_end - idle_start > 40,
        format!(
            "pressing: ticks {start} to {end}, {pressing}; idle: ticks {idle_start} to {idle_end}, {idle}"
        ),
    )
}

/// A duel as `duel`'s with seat 0 holding `kind` (a melee blade or a pair)
/// against a fighter, or a beast (`beast`), then `then`; its blade readied
/// by an attack first, or not (`readied`: a hand that holds it from the
/// start never presses attack, which a held blade's body drops).
fn melee(kind: &str, beast: bool, readied: bool, then: &str) -> String {
    let first = if readied {
        "tick 1 b0=attack"
    } else {
        "tick 1"
    };
    let foe = if beast {
        "creature fists beast=1 x=45 yaw=180 hp=400".to_string()
    } else {
        "fighter 1 medium x=45 yaw=180 defence=2 tiers=2 fp=100 hp=400".to_string()
    };
    format!(
        "scenario probe\nrules ja\nseed 7\n\
         fighter 0 {kind} x=0 defence=2 tiers=2 fp=100 hp=400\n{foe}\n\
         begin\n{first}\ntick 60\n{then}\n"
    )
}

/// The hit points of the first body not seat 0's at the end of `ticks`.
fn foe_hp(ticks: &[Snapshot]) -> Option<i32> {
    let last = ticks.last()?;
    let own = last.own(Seat(0)).map(|entity| entity.id);
    last.entities
        .iter()
        .filter(|entity| Some(entity.id) != own)
        .find_map(|entity| entity.fighter.map(|f| f.hp))
}

/// A melee blade swept fast through a foe hurts it, as a lightsaber does.
fn melee_sweep_hurts(kind: &str, beast: bool, readied: bool) -> Result<String, String> {
    let ticks = play(&melee(
        kind,
        beast,
        readied,
        &sweeps(70.0, -70.0, 4, 3, None),
    ))?;
    let left = foe_hp(&ticks).ok_or("no foe")?;
    let hand = ticks
        .last()
        .and_then(|tick| tick.own(Seat(0)))
        .and_then(|entity| entity.fighter)
        .map(|f| (f.saber.on, f.hand));
    check(
        left < 40_000,
        format!("the foe kept {left} of 40000 (hundredths); seat 0's blade (on, hand): {hand:?}"),
    )
}

/// A held blade of `kind` (`medium`, `staff`) never lit, then attack
/// pressed with it held: whether it lights.
fn trigger_lights(kind: &str) -> Result<String, String> {
    let script = format!(
        "scenario probe\nrules ja\nseed 7\n\
         fighter 0 {kind} x=0 defence=2 tiers=2 fp=100 hp=400\n\
         fighter 1 medium x=200 yaw=180 defence=2 tiers=2 fp=100 hp=400\n\
         begin\ntick 30 x0=0\ntick 60 b0=attack x0=0\n"
    );
    let ticks = play(&script)?;
    let before = ticks
        .get(20)
        .and_then(|tick| tick.own(Seat(0)))
        .and_then(|entity| entity.fighter)
        .map(|f| f.saber.on);
    let after = ticks
        .last()
        .and_then(|tick| tick.own(Seat(0)))
        .and_then(|entity| entity.fighter)
        .map(|f| (f.saber.on, f.saber.current_move, f.saber.style));
    check(
        after.is_some_and(|(on, _, _)| on),
        format!("{kind}: lit before the press {before:?}; after it (on, move, style) {after:?}"),
    )
}

/// A `kind` saber held low, unlit, in a tracked hand, then attack pressed
/// as the low ready ends, as VR's trigger does: whether it lights and the
/// body swings nothing.
fn trigger_lights_from_low(kind: &str) -> Result<String, String> {
    let script = format!(
        "scenario probe\nrules advanced\nseed 7\n\
         fighter 0 {kind} x=0 defence=2 tiers=2 fp=100 hp=400\n\
         fighter 1 medium x=400 yaw=180 defence=2 tiers=2 fp=100 hp=400\n\
         begin\ntick 60 h0=own+low x0=0\ntick 3 h0=own b0=attack x0=0\ntick 90 h0=own x0=0\n"
    );
    let ticks = play(&script)?;
    let sabers: Vec<_> = (ticks.iter())
        .filter_map(|tick| tick.own(Seat(0))?.fighter)
        .map(|f| f.saber)
        .collect();
    let low = sabers.get(50).is_some_and(|saber| !saber.on);
    let lit = sabers.last().is_some_and(|saber| saber.on);
    let moves: std::collections::BTreeSet<_> = (sabers.iter())
        .map(|saber| format!("{:?}", saber.current_move))
        .collect();
    check(
        low && lit && moves.len() == 1,
        format!("{kind}: unlit while low {low}, lit after the press {lit}; moves {moves:?}"),
    )
}

/// A `kind` saber lit, or held low and unlit (`low`), its hand empty a while
/// for an item from the belt, then with it again: whether it is as it was.
fn saber_back_as_it_was(kind: &str, low: bool) -> Result<String, String> {
    let (hold, press) = if low { ("+low", "") } else { ("", " b0=attack") };
    let script = format!(
        "scenario probe\nrules advanced\nseed 7\n\
         fighter 0 {kind} x=0 defence=2 tiers=2 fp=100 hp=400\n\
         fighter 1 medium x=400 yaw=180 defence=2 tiers=2 fp=100 hp=400\n\
         begin\ntick 3 h0=own{hold}{press} x0=0\ntick 90 h0=own{hold} x0=0\n\
         tick 90 h0=empty{hold}\ntick 90 h0=own{hold} x0=0\n"
    );
    let ticks = play(&script)?;
    let lit: Vec<bool> = (ticks.iter())
        .filter_map(|tick| tick.own(Seat(0))?.fighter)
        .map(|f| f.saber.on)
        .collect();
    let at = |tick: usize| lit.get(tick).copied();
    let now = [at(90), at(180), lit.last().copied()];
    check(
        now == [Some(!low), Some(false), Some(!low)],
        format!("{kind}, low {low}: lit before, meanwhile and after: {now:?}"),
    )
}

/// Seat 0 with bare hands that fight as they really move, a foe before it:
/// the attack button held through three swings of the right hand that reach
/// it. The hits, the foe's loss, and the animations of the body.
fn real_fists(attack: bool, ahead: u32) -> Result<(usize, i32, bool), String> {
    let button = if attack { "b0=attack " } else { "" };
    let swing =
        format!("tick 20 h0=fists {button}\ntick 12 h0=fists {button}x0=0 o0={ahead} d0=10\n");
    let script = format!(
        "scenario probe\nrules ja\nseed 7\n\
         fighter 0 fists x=0 defence=2 tiers=2 fp=100 hp=400\n\
         fighter 1 fists x=36 yaw=180 defence=2 tiers=2 fp=100 hp=400\n\
         begin\n{}tick 40 h0=fists\n",
        swing.repeat(3)
    );
    let ticks = play(&script)?;
    let mut blows = std::collections::BTreeSet::new();
    let mut punches = false;
    for tick in &ticks {
        let own = tick.own(Seat(0)).ok_or("no seat 0")?;
        blows.extend(own.fighter.map(|f| f.punched_at).filter(|at| *at > 0));
        let torso = own.player.as_ref().map(|player| player.torso.anim);
        punches |= torso.is_some_and(|anim| format!("{anim:?}").contains("BOTH_MELEE"));
    }
    let whole = hp(&ticks[..1], 1).ok_or("no foe")?;
    Ok((blows.len(), whole - hp(&ticks, 1).ok_or("no foe")?, punches))
}

fn real_fists_hit() -> Result<String, String> {
    let (swung, lost, played) = real_fists(true, 20)?;
    let (short, none, _) = real_fists(true, 0)?;
    let (idle, still, _) = real_fists(false, 20)?;
    check(
        swung == 3 && lost > 0 && !played && [short, idle] == [0; 2] && [none, still] == [0; 2],
        format!(
            "three swings: {swung} blows, the foe lost {lost}, a punch played: {played}; out of reach: {short} blows, {none} lost; without the button: {idle} blows, {still} lost"
        ),
    )
}

/// What a pistol's shots did in 600 ticks to seat 1, a Jedi of Jedi
/// Defense `defence` (bolt level, no deflection bonus) holding its lit
/// blade in a tracked hand as `held` (the `x1`/`z1` keys) 200 units off:
/// the bolts it turned, the health it lost and the gunner's.
fn tracked_shot(defence: u8, held: &str) -> Result<(usize, i32, i32), String> {
    use super::duel_probes::{count_events, fighters};
    let text = format!(
        "scenario probe\nrules ja\nseed 7\n\
         fighter 0 pistol x=0 hp=400\n\
         fighter 1 medium x=200 yaw=180 defence={defence} tiers=2 fp=100 hp=400\n\
         begin\ntick 1 b1=attack\ntick 60 {held}\ntick 600 b0=attack {held}\n"
    );
    let ticks = play(&text)?;
    let lost = |n: u8| {
        let f = fighters(&ticks, n);
        f.first().zip(f.last()).map_or(0, |(a, b)| a.hp - b.hp)
    };
    let turned = count_events(
        &fighters(&ticks, 1),
        crate::combat::fighter::Outcome::Deflected,
    );
    Ok((turned, lost(1), lost(0)))
}

/// The blade held up from low before the body, tipped toward the gunner,
/// across the bolts' way to the chest.
const BLADE_UP: &str = "d1=50 x1=0 z1=-70";
/// The blade held behind, tipped up: out of the bolts' way.
const BLADE_AWAY: &str = "d1=50 x1=180 z1=-30";

/// Held in the bolts' way, a tracked blade turns them and the Jedi is
/// spared; held out of it, they get through.
fn bolts_turned_where_held() -> Result<String, String> {
    let (turned, lost, _) = tracked_shot(1, BLADE_UP)?;
    let (away_turned, away_lost, _) = tracked_shot(1, BLADE_AWAY)?;
    check(
        turned > 0 && turned < 50 && away_turned == 0 && away_lost > lost,
        format!(
            "in the way: {turned} turned, {lost} lost; out of it: {away_turned} turned, {away_lost} lost"
        ),
    )
}

/// At the first level the turned bolts fly off, never hurting the gunner;
/// the second, its space a little wider, turns as many or more; at the top
/// level some go back at the gunner.
fn levels_widen_and_send_back() -> Result<String, String> {
    let (low_turned, _, low_gunner) = tracked_shot(1, BLADE_UP)?;
    let (mid_turned, _, _) = tracked_shot(2, BLADE_UP)?;
    let (top_turned, _, top_gunner) = tracked_shot(3, BLADE_UP)?;
    check(
        low_turned > 0 && low_gunner == 0 && mid_turned >= low_turned && top_gunner > 0,
        format!(
            "level 1: {low_turned} turned, the gunner lost {low_gunner}; \
             level 2: {mid_turned} turned; \
             level 3: {top_turned} turned, the gunner lost {top_gunner}"
        ),
    )
}

pub fn probes() -> Checks {
    vec![
        ("tracked_sweep_hurts", swept_hurts()),
        ("tracked_still_harms_none", still_harms_none()),
        ("tracked_blade_turns_a_sweep", met_blade_turns()),
        ("tracked_foe_has_no_guard", tracked_foe_has_no_guard()),
        ("tracked_no_animated_attack", no_animated_attack()),
        ("tracked_stands_plain", tracked_stands_plain()),
        ("tracked_lock", tracked_lock()),
        (
            "tracked_melee_hurts",
            melee_sweep_hurts("vibroblade", false, true),
        ),
        (
            "tracked_melee_pair_hurts",
            melee_sweep_hurts("vibrodual", false, true),
        ),
        (
            "tracked_melee_hurts_a_beast",
            melee_sweep_hurts("vibroblade", true, true),
        ),
        (
            "tracked_saber_hurts_a_beast",
            melee_sweep_hurts("medium", true, true),
        ),
        (
            "tracked_melee_hurts_unreadied",
            melee_sweep_hurts("vibrodual", true, false),
        ),
        ("tracked_trigger_lights_a_saber", trigger_lights("medium")),
        ("tracked_trigger_lights_a_staff", trigger_lights("staff")),
        (
            "tracked_trigger_lights_a_low_saber",
            trigger_lights_from_low("medium"),
        ),
        (
            "tracked_trigger_lights_a_low_staff",
            trigger_lights_from_low("staff"),
        ),
        ("tracked_saber_back_lit", saber_back_as_it_was("medium", false)),
        ("tracked_saber_back_low", saber_back_as_it_was("medium", true)),
        ("tracked_staff_back_lit", saber_back_as_it_was("staff", false)),
        ("tracked_fists_hit_where_they_swing", real_fists_hit()),
        ("tracked_blade_turns_bolts", bolts_turned_where_held()),
        ("tracked_bolt_levels", levels_widen_and_send_back()),
    ]
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_tracked_blades_probes_pass() {
        let checks = super::probes();
        for (name, result) in &checks {
            println!("{name}: {result:?}");
        }
        assert!(
            checks.iter().all(|(_, result)| result.is_ok()),
            "{checks:?}"
        );
    }
}
