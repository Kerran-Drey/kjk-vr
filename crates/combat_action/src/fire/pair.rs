//! Dual-wielded pistol trigger alternation and paired feat specials.

pub use sim_world::combat::weapons::pair_raise as raise;

use sim_world::combat::weapons;

use super::specials::{self, Shooting, Shot, Special, Trigger};

/// Converts `ms` into the paired-pistol inter-hand stagger gap.
#[inline]
fn gap_with_rules(ms: u32, book: &rules::RuleBook) -> i32 {
    (ms * book.weapons.pistol.pair_gap / 1000) as i32
}

/// Refire intervals (after Rage scaling) and unscaled cadence paces for the
/// right and left pistols.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hands {
    pub refires: [u32; 2],
    pub paces: [u32; 2],
}

/// Advances a dual-pistol trigger without feat specials using the default
/// rulebook.
#[cfg_attr(not(feature = "probes"), allow(dead_code))]
#[inline]
pub fn pull(
    shooting: &mut Shooting,
    main_ms: &mut i32,
    trigger: Trigger,
    refires: [u32; 2],
) -> Option<u8> {
    pull_with_rules(shooting, main_ms, trigger, refires, &rules::DEFAULTS)
}

/// [`pull`] reading a live [`rules::RuleBook`].
pub fn pull_with_rules(
    shooting: &mut Shooting,
    main_ms: &mut i32,
    trigger: Trigger,
    refires: [u32; 2],
    book: &rules::RuleBook,
) -> Option<u8> {
    shooting.alt_held = trigger.alt;
    let mut timers = [*main_ms, shooting.off_ms];
    let ready = timers.map(|mut timer| {
        let ready = weapons::count_down(&mut timer, trigger.msec);
        (timer, ready)
    });
    timers = ready.map(|(timer, _)| timer);
    let fired = if trigger.attack || trigger.alt {
        let hand = usize::from(shooting.next_off);
        ready[hand].1.then(|| {
            timers[hand] += refires[hand] as i32;
            let other = 1 - hand;
            timers[other] = timers[other].max(gap_with_rules(refires[other], book));
            hand
        })
    } else {
        for (timer, (_, ready)) in timers.iter_mut().zip(ready) {
            if ready {
                *timer = 0;
            }
        }
        None
    };
    [*main_ms, shooting.off_ms] = timers;
    let hand = fired?;
    shooting.next_off = hand == 0;
    shooting.hands = 1 << hand;
    Some(hand as u8)
}

/// Two guns each fired by its own trigger (`holds::OWN_HANDS`): each hand
/// at its own gun's rate while its trigger is `pulled` (right, left). Both
/// held fire as often as the pair on one trigger does.
pub fn pull_each(
    shooting: &mut Shooting,
    main_ms: &mut i32,
    pulled: [bool; 2],
    hands: Hands,
    msec: u32,
) -> [Option<Shot>; 2] {
    shooting.alt_held = false;
    let mut timers = [*main_ms, shooting.off_ms];
    let fired: [bool; 2] = std::array::from_fn(|hand| {
        let ready = weapons::count_down(&mut timers[hand], msec);
        if ready && pulled[hand] {
            timers[hand] += hands.refires[hand] as i32;
        } else if ready {
            timers[hand] = 0;
        }
        ready && pulled[hand]
    });
    [*main_ms, shooting.off_ms] = timers;
    let bits = u8::from(fired[0]) | u8::from(fired[1]) << 1;
    if bits != 0 {
        shooting.hands = bits;
    }
    std::array::from_fn(|hand| {
        fired[hand].then_some(Shot {
            special: None,
            cadence_ms: hands.paces[hand],
        })
    })
}

/// Advances a dual-pistol trigger with feat specials using the default
/// rulebook.
#[inline]
pub fn pull_special(
    shooting: &mut Shooting,
    (main_ms, pool): (&mut i32, &mut i32),
    (special, cost): (Option<Special>, i32),
    trigger: Trigger,
    hands: Hands,
) -> [Option<Shot>; 2] {
    pull_special_with_rules(
        shooting,
        (main_ms, pool),
        (special, cost),
        trigger,
        hands,
        &rules::DEFAULTS,
    )
}

/// [`pull_special`] reading a live [`rules::RuleBook`].
pub fn pull_special_with_rules(
    shooting: &mut Shooting,
    (main_ms, pool): (&mut i32, &mut i32),
    (special, cost): (Option<Special>, i32),
    trigger: Trigger,
    hands: Hands,
    book: &rules::RuleBook,
) -> [Option<Shot>; 2] {
    let press = trigger.alt && !shooting.alt_held;
    let affordable = *pool >= cost;
    let special_on = match special {
        Some(Special::PowerBlast(_) | Special::SniperShot(_)) => {
            shooting.charging_from.is_some() || (trigger.alt && affordable)
        }
        Some(Special::RapidShot(_)) => {
            shooting.burst > 0 || shooting.off_burst || (press && affordable)
        }
        None => false,
    };
    let mut shots = [None; 2];
    if special_on {
        let bursting = shooting.burst > 0;
        weapons::count_down(&mut shooting.off_ms, trigger.msec);
        let main = specials::pull_with_rules(shooting, main_ms, pool, special, cost, trigger, book);
        shots[0] = main;
        match (special, main) {
            (Some(Special::PowerBlast(_) | Special::SniperShot(_)), Some(shot))
                if shot.special.is_some() =>
            {
                let extra = shot.cadence_ms.saturating_sub(hands.paces[0]);
                shots[1] = Some(Shot {
                    cadence_ms: hands.paces[1] + extra,
                    ..shot
                });
                shooting.off_ms = shooting.off_ms.max(0) + hands.refires[1] as i32;
            }
            (Some(rapid @ Special::RapidShot(_)), _) => {
                let begun = !bursting && shooting.burst > 0;
                let special_shot = main.is_some_and(|shot| shot.special.is_some());
                let burst = rapid.burst_with_rules(book);
                let total = burst + 1;
                let lent = burst - total.div_ceil(2);
                let ends_left = total % 2 == 0;
                if begun {
                    shooting.burst -= lent;
                }
                let burst_gap = book.feats.specials.rapid_shot.gap_ms.min(hands.refires[0]);
                if special_shot && shooting.burst == 0 {
                    *main_ms += (u32::from(lent) * burst_gap) as i32;
                }
                if (begun || special_shot) && (shooting.burst > 0 || ends_left) {
                    shooting.off_burst = true;
                    let after = gap_with_rules(burst_gap, book);
                    let first = if main.is_some() { 0 } else { (*main_ms).max(0) };
                    shooting.off_ms = first + after;
                }
            }
            _ => {}
        }
        if shooting.off_burst && shots[0].is_none() && shooting.off_ms <= 0 {
            shooting.off_burst = false;
            shooting.off_ms += hands.refires[1] as i32;
            shots[1] = Some(Shot {
                special,
                cadence_ms: hands.paces[1],
            });
        }
    } else {
        shooting.charging_from = None;
        shooting.steadying = false;
        shooting.burst = 0;
        shooting.off_burst = false;
        let plain = Trigger {
            alt: trigger.alt && (special.is_none() || !affordable),
            ..trigger
        };
        if let Some(hand) = pull_with_rules(shooting, main_ms, plain, hands.refires, book) {
            shots[usize::from(hand)] = Some(Shot {
                special: None,
                cadence_ms: hands.paces[usize::from(hand)],
            });
        }
        shooting.alt_held = trigger.alt;
    }
    let fired = shots
        .iter()
        .enumerate()
        .filter(|(_, shot)| shot.is_some())
        .fold(0, |bits, (hand, _)| bits | 1 << hand);
    if fired != 0 {
        shooting.hands = fired;
    }
    if fired == 1 || fired == 2 {
        shooting.next_off = fired == 1;
    }
    shots
}

#[cfg(test)]
mod own_hands_tests {
    use super::*;

    #[test]
    fn each_gun_fires_by_its_own_trigger_at_its_own_rate() {
        let hands = Hands {
            refires: [400, 200],
            paces: [400, 200],
        };
        let shots = |pulled: [bool; 2]| {
            let (mut shooting, mut main) = (Shooting::default(), 0);
            let mut count = [0; 2];
            for _ in 0..50 {
                let fired = pull_each(&mut shooting, &mut main, pulled, hands, 40);
                for hand in 0..2 {
                    count[hand] += usize::from(fired[hand].is_some());
                }
            }
            count
        };
        assert_eq!(shots([false, false]), [0, 0]);
        assert_eq!(shots([true, false]), [5, 0]);
        assert_eq!(shots([false, true]), [0, 10]);
        assert_eq!(shots([true, true]), [5, 10]);
    }
}
