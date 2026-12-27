//! Each weapon drawn by itself (`grip_each` in `vr.ini`, with `grip_draw`):
//! where `draw_zones` draws a weapon set from one zone, here each of the
//! four weapon slots has a zone of its own, and each hand its own weapons.
//! - Weapon set 1: the right hand's weapon on the left hip, the left
//!   hand's on the right hip. Set 2: the right hand's over the right
//!   shoulder, the left hand's over the left. Each hand draws only its own
//!   two (`Zone::hand`), with its own grip, and its own controller rumbles.
//! - With `grip_any_hand` either hand draws from any of the four, but a
//!   weapon for both hands only the right one (`one_handed`). The weapons
//!   are then in the hands crossed (`Hold::crossed`): the sim still has each
//!   in its own slot, and gets the aim and the blade of the hand it really is
//!   in (`hands`); the view swaps the hands it shows them in
//!   (`play_view::HandsCrossed`).
//! - Both weapons out are always of one set: with one drawn, the other
//!   set's zones rest. With the hands empty, a draw from the other set
//!   swaps it in first (`Action::SwitchWeapons`).
//! - A hand that holds a weapon puts it away with its grip in either of its
//!   zones; the other hand's stays out.
//! - The left hand's grip on the right hand's weapon (`hands::TwoHanded`)
//!   comes before the zones.
//!
//! What is drawn goes to the sim with every command (`sim::holds::OWN`):
//! only the weapons drawn are worn there, so one pistol of two hits, hurts
//! and is penalized as one pistol, a weapon put away gives nothing, and
//! empty hands are fists. It is held through conversations and menus, and
//! let go in the chase camera and in Classic combat, where the game draws
//! both as ever.
//!
//! Triggers (`Drawn::left_gun`, `vr_view::play_scheme`): a gun in the left
//! hand is fired by the left trigger, which then casts no Force slot; the
//! right trigger fires the right hand's.

use bevy::prelude::*;
use sim::action::Action;

use super::draw_zones::{
    self, Ask, Grip, GripTaken, PULL_M, Sets, Zone, level_forward, spot_of, zone_at,
};
use super::settings::VrSettings;
use crate::holster_view::HandAsk;

/// How long (seconds) a draw from the other set waits for its swap to show,
/// and how long the hands are empty before set 1 swaps back in.
const SWAP_WAIT_S: f32 = 1.5;
const BACK_AFTER_S: f32 = 0.5;

/// The left hand this near the right one (metres), which holds a weapon,
/// takes that weapon too rather than its own from a zone.
pub(super) const BOTH_HANDS_M: f32 = 0.2;

/// What the hands hold now, each drawing by itself: none while they do not.
#[derive(Resource, Default, Debug, PartialEq, Eq, Clone, Copy)]
pub(super) struct Drawn {
    /// The right and the left hand hold their weapon.
    pub hands: Option<[bool; 2]>,
    /// The left hand holds a gun.
    pub left_gun: bool,
    /// Which hands hold a gun.
    pub guns: [bool; 2],
    /// The sim's right hand weapon is in the left hand, or its left hand one
    /// in the right.
    pub crossed: bool,
    /// Which zones (`Zone::EACH`) do anything for each hand now.
    pub takes: [[bool; 4]; 2],
}

impl Drawn {
    /// Only the left hand holds a weapon: the sim's main one.
    pub(super) fn left_alone(&self) -> bool {
        self.hands == Some([false, true])
    }

    /// Both hands hold the other's weapon.
    pub(super) fn both_crossed(&self) -> bool {
        self.crossed && self.hands == Some([true, true])
    }
}

/// A swap of the sets sent and not yet shown: which set was active, and how
/// long it is still waited for (seconds).
#[derive(Debug, Clone, Copy, PartialEq)]
struct Swapping {
    was: bool,
    left: f32,
}

/// Which weapons the hands hold, and the draws that wait for a swap.
#[derive(Debug, Default, Clone, PartialEq)]
struct Hold {
    /// The weapons out, by the sim's hands (`Zone::hand`).
    out: [bool; 2],
    /// Each of them is in the other hand of the player's.
    crossed: bool,
    /// Each one's draw from the other set, and how long it still waits.
    waits: [Option<(Zone, f32)>; 2],
    swapping: Option<Swapping>,
    /// Set 2 was put away by hand: set 1 swaps back in after this.
    back: Option<f32>,
}

impl Hold {
    /// Which of the weapons (`Zone::hand`) is `hand`'s now, out or not.
    fn weapon_of(&self, hand: usize) -> usize {
        hand ^ usize::from(self.crossed)
    }

    /// Whether `hand` of the player's holds a weapon.
    fn holds(&self, hand: usize) -> bool {
        self.out[self.weapon_of(hand)]
    }

    /// Whether `zone` does anything for the player's `hand` now: puts away
    /// what it holds, or draws a weapon of the set the other hand holds.
    /// `any`: either hand may draw it, not only its own.
    fn usable(&self, zone: Zone, hand: usize, any: bool, sets: &Sets) -> bool {
        if self.holds(hand) {
            return any || zone.hand() == hand;
        }
        self.draws(zone, hand, any, sets)
    }

    fn draws(&self, zone: Zone, hand: usize, any: bool, sets: &Sets) -> bool {
        let own = zone.hand();
        !self.holds(hand)
            && (any || own == hand)
            && !self.out[own]
            && self.waits[own].is_none()
            && self.waits[self.weapon_of(hand)].is_none()
            && sets.armed(zone)
            && self.may_draw(zone, sets)
    }

    fn may_draw(&self, zone: Zone, sets: &Sets) -> bool {
        let other = 1 - zone.hand();
        let waiting = self.waits[other].map(|(waited, _)| waited.set());
        waiting.is_none_or(|set| set == zone.set())
            && (!self.out[other] || sets.slots_of(zone) == 0)
    }

    /// The player's `hand` draws from `zone`.
    fn draw(&mut self, zone: Zone, hand: usize, sets: &Sets) {
        if sets.armed(zone) && self.may_draw(zone, sets) {
            // (With the other weapon out, that is in the other hand.)
            self.crossed = zone.hand() != hand;
            self.waits[zone.hand()] = Some((zone, SWAP_WAIT_S));
            self.back = None;
        }
    }

    /// The player's `hand` puts away what it holds.
    fn put_away(&mut self, hand: usize, sets: &Sets) {
        let weapon = self.weapon_of(hand);
        self.out[weapon] = false;
        self.waits[weapon] = None;
        if self.out == [false; 2] && sets.swapped() {
            self.back = Some(BACK_AFTER_S);
        }
    }

    /// Steps the draws under way by `dt` seconds. Whether the sets are to
    /// be swapped now.
    fn step(&mut self, sets: &Sets, dt: f32) -> bool {
        // An item gone (dropped, unequipped, broken) is held no more.
        for zone in Zone::EACH {
            if sets.slots_of(zone) == 0 && !sets.armed(zone) {
                self.out[zone.hand()] = false;
            }
        }
        self.swapping = self
            .swapping
            .filter(|swap| swap.was == sets.swapped() && swap.left > dt)
            .map(|swap| Swapping {
                left: swap.left - dt,
                ..swap
            });
        if self.swapping.is_some() {
            return false;
        }
        let mut swap = false;
        for hand in 0..2 {
            let Some((zone, left)) = self.waits[hand] else {
                continue;
            };
            if sets.slots_of(zone) == 0 {
                self.out[hand] = true;
                self.waits[hand] = None;
            } else {
                self.waits[hand] = (left > dt).then_some((zone, left - dt));
                swap |= self.waits[hand].is_some();
            }
        }
        // Never under a weapon in hand: it would be another one there.
        swap &= self.out == [false; 2];
        if let Some(left) = self.back {
            if !sets.swapped() || self.out != [false; 2] || self.waits != [None; 2] {
                self.back = None;
            } else if left > dt {
                self.back = Some(left - dt);
            } else {
                self.back = None;
                swap = true;
            }
        }
        if swap {
            self.swapping = Some(Swapping {
                was: sets.swapped(),
                left: SWAP_WAIT_S,
            });
        }
        swap
    }
}

/// The zones' state from frame to frame.
#[derive(Default)]
pub(super) struct Each {
    on: bool,
    who: Option<sim::SimId>,
    sets: Sets,
    hold: Hold,
    grips: [Grip; 2],
    /// Each hand's zone that moves with it, and the hand's place from its
    /// middle when it was taken.
    moving: [Option<(Zone, Vec3)>; 2],
    rumble_in: [f32; 2],
    lit: Lit,
}

/// What the body plays as a saber lights or goes out, for the log: a tracked
/// saber's body is to play nothing then.
#[derive(Default)]
struct Lit {
    on: bool,
    /// Logged on for so long (seconds), and what was last.
    left: f32,
    was: String,
}

/// How long after a saber lit or went out the body's poses are logged.
const LIT_LOG_S: f32 = 1.0;

impl Lit {
    fn step(&mut self, on: bool, playing: impl Fn() -> String, dt: f32) {
        self.left -= dt;
        if std::mem::replace(&mut self.on, on) != on {
            self.left = LIT_LOG_S;
            self.was.clear();
        }
        if self.left > 0.0 {
            let now = playing();
            if now != self.was {
                let lit = if on { "lit" } else { "out" };
                info!(target: "weapons", "vr: the saber {lit}: the body plays {now}");
                self.was = now;
            }
        }
    }
}

/// Whether item `id` of `goods` is a lightsaber.
fn lightsaber(goods: &sim::inventory::Goods, level: &sim::Level, id: u32) -> bool {
    let item = goods.items.iter().find(|(of, _)| *of == id);
    let facts = item
        .zip(level.scripts())
        .and_then(|((_, item), library)| goods.facts(library.items(), &item.template));
    facts
        .and_then(|facts| facts.weapon)
        .is_some_and(|weapon| matches!(weapon.delivery, sim::combat::Delivery::Saber(_)))
}

/// Whether item `id` may be held in either hand: the game wears it in the
/// left one too, and it is not of two blades.
fn one_handed(goods: &sim::inventory::Goods, level: &sim::Level, id: u32) -> bool {
    use sim::combat::sheet::build;
    let item = goods.items.iter().find(|(of, _)| *of == id);
    let facts = item
        .zip(level.scripts())
        .and_then(|((_, item), library)| goods.facts(library.items(), &item.template));
    facts.is_some_and(|facts| {
        facts.slots & (1 << sim::inventory::slots::LEFT_WEAPON) != 0
            && facts.weapon.as_ref().is_none_or(|weapon| {
                weapon.build & build::DOUBLE == 0
                    && weapon.delivery
                        != sim::combat::Delivery::Saber(sim::combat::sheet::SaberShape::Staff)
            })
    })
}

/// The four zones, each frame, before the control scheme reads the grips
/// (`draw_zones::draw_zones` stands aside while they are on).
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(super) fn draw_each(
    settings: Res<VrSettings>,
    controls: Res<vr::VrControls>,
    held: Option<Res<crate::play_view::OwnHeld>>,
    (presented, own, swap, classic, taken, both, belt): (
        Option<Res<crate::sim_host::PresentedSnapshot>>,
        Option<Res<crate::sim_host::OwnSeat>>,
        Option<Res<crate::sim_host::SceneSwap>>,
        Res<super::classic::ClassicVr>,
        crate::leader_view::Busy,
        Res<super::hands::TwoHanded>,
        Res<super::belt::Belt>,
    ),
    (heads, grips): (
        Query<&Transform, (With<vr::XrCamera>, Without<super::VrHudCamera>)>,
        Query<
            (&Transform, &vr::Tracked, Has<vr::RightGrip>),
            Or<(With<vr::RightGrip>, With<vr::LeftGrip>)>,
        >,
    ),
    (mut by_hand, mut grip_taken, mut haptics, outgoing, mut intents, mut drawn, aim, crossed): (
        ResMut<crate::holster_view::ByHand>,
        ResMut<GripTaken>,
        ResMut<vr::VrHaptics>,
        Option<ResMut<crate::loot::Outgoing>>,
        ResMut<crate::ui_view::UiIntents>,
        ResMut<Drawn>,
        Option<ResMut<crate::sim_host::CameraAim>>,
        Option<ResMut<crate::play_view::HandsCrossed>>,
    ),
    time: Res<Time>,
    mut each: Local<Each>,
) {
    let each = &mut *each;
    let dt = time.delta_secs();
    let busy = crate::leader_view::busy(taken);
    let first_person = held.as_ref().is_some_and(|held| held.body.is_some());
    let body = presented
        .as_ref()
        .zip(own.as_ref())
        .and_then(|(presented, own)| {
            let current = presented.0.current();
            let entity = current.body(own.0)?;
            let fighter = entity.fighter.as_ref()?;
            let items = draw_zones::set_items(&current.goods, entity.id.0);
            let playing = || {
                let blades = aim.as_ref().map(|aim| aim.3.map(|blade| blade.is_some()));
                let saber = &fighter.saber;
                let parts = entity.player.as_ref().map(|player| {
                    let parts = [&player.legs, &player.torso];
                    parts.map(|part| part.anim.name())
                });
                format!(
                    "{parts:?}, move {:?}, change {:?}, blades sent {blades:?}",
                    saber.current_move, saber.change
                )
            };
            each.lit.step(fighter.saber.on, playing, dt);
            Some((entity.id, fighter, &current.goods, items, current.time_ms))
        });
    // Through a scene or a menu the hands keep what they hold.
    let wanted = chosen(&settings) && !classic.on && (first_person || (busy && each.on));
    let Some((who, fighter, goods, items, now)) = body.filter(|_| wanted) else {
        if each.on {
            info!(target: "weapons", "vr: each weapon by itself: off");
            *each = Each::default();
            grip_taken.0 = [false; 2];
        }
        drawn.set_if_neq(Drawn::default());
        if let Some(mut crossed) = crossed {
            crossed.set_if_neq(crate::play_view::HandsCrossed(false));
        }
        if let Some(mut aim) = aim
            && aim.1 & (sim::holds::OWN | sim::holds::OFF_FIRE) != 0
        {
            aim.1 &= !(sim::holds::OWN | sim::holds::OFF_FIRE);
        }
        return;
    };
    if !each.on || each.who != Some(who) {
        // Whatever the game has out is in the hands.
        let out = !fighter.weapon_away(now);
        info!(target: "weapons", "vr: each weapon by itself: {who:?}, weapons out: {out}");
        *each = Each {
            lit: std::mem::take(&mut each.lit),
            on: true,
            who: Some(who),
            hold: Hold {
                out: [out; 2],
                ..Hold::default()
            },
            ..Each::default()
        };
    }
    each.sets.note(who, items);
    let was = each.hold.out;
    if each.hold.step(&each.sets, dt)
        && let Some(mut outgoing) = outgoing
    {
        info!(target: "weapons", "vr: the weapon sets swap");
        outgoing.0.push(Action::SwitchWeapons);
    }

    // The hands in the zones: not in a menu or a scene, nor while a saber
    // is away or locked with another.
    let head = heads
        .iter()
        .fold((Vec3::ZERO, Vec3::ZERO, 0.0), |(at, way, n), head| {
            (
                at + head.translation,
                way + level_forward(head.rotation),
                n + 1.0,
            )
        });
    let level = swap.as_deref().map(|swap| &swap.level);
    // Which of the four either hand may draw.
    let any = Zone::EACH.map(|zone| {
        settings.grip_any_hand >= 0.5
            && (each.sets.item(zone).zip(level))
                .is_some_and(|(id, level)| one_handed(goods, level, id))
    });
    let any_of = |zone: Zone| (Zone::EACH.into_iter().zip(any)).any(|(of, any)| of == zone && any);
    // A full hand puts its weapon away in any zone then, its own or not.
    let all = settings.grip_any_hand >= 0.5;
    let mut hands = [None; 2];
    for (place, tracked, right) in &grips {
        if tracked.0 {
            hands[usize::from(!right)] = Some(place.translation);
        }
    }
    let tied = fighter.saber.thrown.is_some() || fighter.saber.lock.is_some();
    let rests = busy || tied || head.2 <= 0.0 || !fighter.alive();
    for (n, hand) in hands.into_iter().enumerate() {
        // A hand at the belt takes nothing from here (`belt`).
        // Nor does one whose weapon gave way to an item put that away.
        let at_belt = each.grips[n] == Grip::Free
            && (belt.has_hand(n) || (belt.fills(n) && each.hold.holds(n)));
        let Some(hand) = hand.filter(|_| !rests && !at_belt) else {
            each.grips[n] = Grip::Free;
            each.moving[n] = None;
            continue;
        };
        let (head, forward) = (head.0 / head.2, head.1.normalize_or(Vec3::NEG_Z));
        let moving = each.moving[n];
        let middle = |zone: Zone| match moving {
            Some((moved, grip)) if moved == zone => hand - grip,
            _ => zone_at(zone.spot(&settings), head, forward),
        };
        let from = |zone| hand.distance(middle(zone));
        // The left hand on the right one's weapon holds that.
        let on_the_other = n == 1
            && !each.hold.holds(1)
            && each.hold.holds(0)
            && (both.0 || hands[0].is_some_and(|right| right.distance(hand) < BOTH_HANDS_M));
        let inside = Zone::EACH
            .into_iter()
            .filter(|_| !on_the_other)
            .filter(|zone| from(*zone) <= settings.grip_zone)
            .filter(|zone| {
                let any = any_of(*zone) || (all && each.hold.holds(n));
                each.hold.usable(*zone, n, any, &each.sets)
            })
            .min_by(|a, b| from(*a).total_cmp(&from(*b)));
        let grip = [vr::Control::RightGrip, vr::Control::LeftGrip][n];
        // Every press is logged, also one that does nothing: where the hand
        // is from its two zones, and why they rest.
        if controls.pressed(grip) {
            let zones: Vec<String> = (Zone::EACH.into_iter())
                .filter(|zone| all || zone.hand() == n)
                .map(|zone| {
                    format!(
                        "{zone:?} {:.2} m away, armed {}, usable {}",
                        from(zone),
                        each.sets.armed(zone),
                        each.hold.usable(zone, n, any_of(zone), &each.sets)
                    )
                })
                .collect();
            info!(
                target: "weapons",
                "vr: hand {n} grips at {:.2} from the head, in {inside:?} ({}; on the other hand's weapon: {on_the_other}; {:?}, {:?}; items {items:?})",
                spot_of(hand, head, forward),
                zones.join("; "),
                each.grips[n],
                each.hold,
            );
        }
        let asked = each.grips[n].step(
            inside,
            |zone| from(zone) > settings.grip_zone + PULL_M,
            (controls.pressed(grip), controls.held(grip)),
            each.hold.holds(n),
            dt,
        );
        each.rumble_in[n] -= dt;
        if inside.is_some() && settings.grip_rumble > 0.0 && each.rumble_in[n] <= 0.0 {
            each.rumble_in[n] = draw_zones::RUMBLE_EVERY_S;
            haptics.0.push(draw_zones::hover(n, settings.grip_rumble));
        }
        match asked {
            Some(Ask::Holster) => {
                info!(target: "weapons", "vr: hand {n} puts its weapon away");
                each.hold.put_away(n, &each.sets);
            }
            Some(Ask::Draw(zone)) => {
                info!(target: "weapons", "vr: hand {n} draws from the {zone:?}");
                each.hold.draw(zone, n, &each.sets);
            }
            Some(Ask::Move(zone)) => {
                info!(target: "vr", "vr: the {zone:?} zone moves with the hand");
                each.moving[n] = Some((zone, hand - middle(zone)));
                if settings.grip_rumble > 0.0 {
                    haptics.0.push(draw_zones::moves(n, settings.grip_rumble));
                }
            }
            Some(Ask::Place(zone)) => {
                draw_zones::place(&mut intents, zone, spot_of(middle(zone), head, forward));
                each.moving[n] = None;
            }
            None => {}
        }
    }
    let taken = each.grips.map(Grip::taken);
    if grip_taken.0 != taken {
        grip_taken.0 = taken;
    }

    // What is held, for the holster button, the view and the sim.
    let out = each.hold.out;
    let is_saber = |hand: usize| {
        let item = items[0][hand].filter(|_| out[hand]);
        item.zip(level)
            .is_some_and(|(id, level)| lightsaber(goods, level, id))
    };
    by_hand.on = true;
    by_hand.saber = is_saber(0) || is_saber(1);
    // The first weapon drawn comes out unlit; a second as the first is.
    if was == [false; 2] && out != was {
        by_hand.asked = Some(HandAsk::Low);
    }
    // A weapon gives way a while to an item from the belt: the sim has it put
    // away, and the hand draws it again (`by_hand` keeps it lit or not).
    let holds = [0, 1].map(|hand| each.hold.holds(hand) && !belt.lends(hand));
    let gun = |hand: usize| {
        let held = held.as_ref().and_then(|held| held.hands[hand]);
        holds[hand] && held.is_some_and(|in_hand| in_hand.gun.is_some())
    };
    drawn.set_if_neq(Drawn {
        hands: Some(holds),
        left_gun: gun(1),
        guns: [gun(0), gun(1)],
        crossed: each.hold.crossed,
        takes: [0, 1].map(|hand| {
            Zone::EACH.map(|zone| {
                let any = any_of(zone) || (all && each.hold.holds(hand));
                each.hold.usable(zone, hand, any, &each.sets)
            })
        }),
    });
    if let Some(mut crossed) = crossed {
        crossed.set_if_neq(crate::play_view::HandsCrossed(each.hold.crossed));
    }
    if let Some(mut aim) = aim {
        let bits = own_bits([0, 1].map(|slot| holds[each.hold.weapon_of(slot)]));
        if aim.1 & sim::holds::OWN != bits {
            aim.1 = (aim.1 & !sim::holds::OWN) | bits;
        }
    }
}

/// Whether each weapon is drawn by itself (`grip_draw` and `grip_each`).
pub(super) fn chosen(settings: &VrSettings) -> bool {
    settings.grip_draw >= 0.5 && settings.grip_each >= 0.5
}

/// `out` (right, left) as the commands hold it.
fn own_bits(out: [bool; 2]) -> u16 {
    let bit = |on: bool, bit: u16| if on { bit } else { 0 };
    sim::holds::OWN_HANDS | bit(out[0], sim::holds::OWN_MAIN) | bit(out[1], sim::holds::OWN_OFF)
}

/// What the triggers do while a gun is in the left hand (`Drawn`): the
/// attack button held (from the right trigger's, `attack`), and the left
/// gun's own trigger (`holds::OFF_FIRE`). The left gun alone is the sim's
/// main weapon, fired by its attack button; the empty right hand fires
/// nothing.
pub(super) fn triggers(drawn: &Drawn, attack: bool, left: bool) -> (bool, bool) {
    if drawn.both_crossed() && drawn.guns != [false; 2] {
        // The left hand's is the sim's main weapon, the right hand's the
        // other: each gun by its own hand's trigger.
        (left && drawn.guns[1], attack && drawn.guns[0])
    } else if !drawn.left_gun {
        (attack, false)
    } else if drawn.left_alone() {
        (left, false)
    } else {
        (attack, left)
    }
}

#[cfg(test)]
mod tests {
    use super::draw_zones::SetItems;
    use super::*;

    const DT: f32 = 0.02;
    const PISTOLS: [Option<u32>; 2] = [Some(1), Some(2)];
    const SABERS: [Option<u32>; 2] = [Some(3), Some(4)];
    const WHO: sim::SimId = sim::SimId(7);

    fn sets(now: SetItems) -> Sets {
        let mut sets = Sets::default();
        sets.note(WHO, now);
        sets
    }

    #[test]
    fn one_pistol_of_two_is_drawn_and_put_away_alone() {
        let sets = sets([PISTOLS, SABERS]);
        let mut hold = Hold::default();
        hold.draw(Zone::Hip, Zone::Hip.hand(), &sets);
        assert!(!hold.step(&sets, DT), "its set is the active one");
        assert_eq!(hold.out, [true, false]);
        hold.draw(Zone::HipOff, Zone::HipOff.hand(), &sets);
        hold.step(&sets, DT);
        assert_eq!(hold.out, [true, true]);
        hold.put_away(0, &sets);
        hold.step(&sets, DT);
        assert_eq!(hold.out, [false, true]);
        assert_eq!(
            own_bits(hold.out),
            sim::holds::OWN_HANDS | sim::holds::OWN_OFF
        );
    }

    #[test]
    fn with_one_drawn_the_other_sets_zones_rest() {
        let sets = sets([PISTOLS, SABERS]);
        let mut hold = Hold::default();
        assert!(
            Zone::EACH
                .into_iter()
                .all(|zone| hold.usable(zone, zone.hand(), false, &sets))
        );
        hold.draw(Zone::Hip, Zone::Hip.hand(), &sets);
        hold.step(&sets, DT);
        assert!(hold.usable(Zone::HipOff, Zone::HipOff.hand(), false, &sets));
        assert!(
            !hold.usable(Zone::ShoulderOff, Zone::ShoulderOff.hand(), false, &sets),
            "no mixed sets"
        );
        assert!(
            hold.usable(Zone::Shoulder, Zone::Shoulder.hand(), false, &sets),
            "puts its pistol away"
        );
        hold.draw(Zone::ShoulderOff, Zone::ShoulderOff.hand(), &sets);
        assert!(!hold.step(&sets, DT));
        assert_eq!(hold.out, [true, false]);
    }

    #[test]
    fn the_other_set_swaps_in_once_for_both_hands_and_back_after() {
        let mut sets = sets([PISTOLS, SABERS]);
        let mut hold = Hold::default();
        hold.draw(Zone::Shoulder, Zone::Shoulder.hand(), &sets);
        assert!(hold.step(&sets, DT), "asks for the swap");
        hold.draw(Zone::ShoulderOff, Zone::ShoulderOff.hand(), &sets);
        hold.draw(Zone::HipOff, Zone::HipOff.hand(), &sets);
        assert!(!hold.step(&sets, DT), "once");
        assert_eq!(hold.out, [false; 2]);
        sets.note(WHO, [SABERS, PISTOLS]);
        assert!(!hold.step(&sets, DT));
        assert_eq!(hold.out, [true; 2]);
        hold.put_away(0, &sets);
        assert!(!(0..100).any(|_| hold.step(&sets, DT)), "one is still out");
        hold.put_away(1, &sets);
        assert_eq!((0..100).filter(|_| hold.step(&sets, DT)).count(), 1);
        // The swap back never showing is waited for, then let be.
        assert_eq!(hold.out, [false; 2]);
        sets.note(WHO, [PISTOLS, SABERS]);
        hold.step(&sets, DT);
        assert_eq!(hold.swapping, None);
    }

    #[test]
    fn an_empty_slots_zone_does_nothing_and_an_item_gone_is_let_go() {
        let mut sets = sets([[Some(1), None], [None, None]]);
        let mut hold = Hold::default();
        assert!(
            !hold.usable(Zone::HipOff, Zone::HipOff.hand(), false, &sets)
                && !hold.usable(Zone::Shoulder, Zone::Shoulder.hand(), false, &sets)
        );
        hold.draw(Zone::Hip, Zone::Hip.hand(), &sets);
        hold.step(&sets, DT);
        assert_eq!(hold.out, [true, false]);
        sets.note(WHO, [[None, None], [None, None]]);
        hold.step(&sets, DT);
        assert_eq!(hold.out, [false; 2]);
    }

    #[test]
    fn either_hand_draws_any_weapon_when_it_may() {
        let sets = sets([SABERS, PISTOLS]);
        let mut hold = Hold::default();
        // Not without the setting.
        assert!(!hold.usable(Zone::HipOff, 0, false, &sets));
        // The right hand takes the left one's saber: the sim's left weapon.
        assert!(hold.usable(Zone::HipOff, 0, true, &sets));
        hold.draw(Zone::HipOff, 0, &sets);
        hold.step(&sets, DT);
        assert_eq!((hold.out, hold.crossed), ([false, true], true));
        assert!(hold.holds(0) && !hold.holds(1));
        // Then the left hand the right one's, and not the one that is out.
        assert!(!hold.draws(Zone::HipOff, 1, true, &sets));
        assert!(hold.draws(Zone::Hip, 1, true, &sets));
        hold.draw(Zone::Hip, 1, &sets);
        hold.step(&sets, DT);
        assert_eq!((hold.out, hold.crossed), ([true; 2], true));
        // Put away by the right hand in any zone: its own weapon goes.
        assert!(hold.usable(Zone::Hip, 0, true, &sets));
        hold.put_away(0, &sets);
        assert_eq!(hold.out, [true, false]);
        assert!(!hold.holds(0) && hold.holds(1));
        hold.put_away(1, &sets);
        // The other way round again.
        hold.draw(Zone::Hip, 0, &sets);
        hold.step(&sets, DT);
        assert_eq!((hold.out, hold.crossed), ([true, false], false));
    }

    #[test]
    fn crossed_guns_fire_by_the_hand_that_holds_them() {
        let crossed = Drawn {
            hands: Some([true, true]),
            left_gun: true,
            crossed: true,
            guns: [true, true],
            ..Drawn::default()
        };
        assert_eq!(triggers(&crossed, true, false), (false, true));
        assert_eq!(triggers(&crossed, false, true), (true, false));
        // One alone is the sim's main one, in whichever hand.
        let left = Drawn {
            hands: Some([false, true]),
            guns: [false, true],
            ..crossed
        };
        assert_eq!(triggers(&left, false, true), (true, false));
    }

    #[test]
    fn the_left_trigger_fires_the_left_gun() {
        let drawn = |hands, left_gun| Drawn {
            hands: Some(hands),
            left_gun,
            ..Drawn::default()
        };
        // Both guns: each its own.
        let both = drawn([true, true], true);
        assert_eq!(triggers(&both, true, false), (true, false));
        assert_eq!(triggers(&both, false, true), (false, true));
        // The left alone is the sim's main weapon.
        let left = drawn([false, true], true);
        assert_eq!(triggers(&left, false, true), (true, false));
        assert_eq!(triggers(&left, true, false), (false, false));
        // No gun there: the left trigger is the Force's.
        for other in [
            drawn([true, false], false),
            drawn([true, true], false),
            Drawn::default(),
        ] {
            assert_eq!(triggers(&other, true, true), (true, false));
        }
    }
}
