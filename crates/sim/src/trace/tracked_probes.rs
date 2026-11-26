//! The tracked blades' probes (`kjk sim probes --only "tracked blades"`,
//! the VR fork's 1:1 blades, `world::sabers`): duels of the `m6` trace's
//! made-up fighters where a seat holds its blade in a tracked hand
//! (`Command::blades`, the `x` key: degrees left of its view). A tracked
//! blade swept fast through a foe at rest hurts it, though the foe's guard
//! would have turned an animated swing; held still it hurts no one; a foe's
//! tracked blade held in its way turns it; and a tracked foe takes
//! animated swings on its body when its blade is not in the way.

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

pub fn probes() -> Checks {
    vec![
        ("tracked_sweep_hurts", swept_hurts()),
        ("tracked_still_harms_none", still_harms_none()),
        ("tracked_blade_turns_a_sweep", met_blade_turns()),
        ("tracked_foe_has_no_guard", tracked_foe_has_no_guard()),
        ("tracked_no_animated_attack", no_animated_attack()),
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
