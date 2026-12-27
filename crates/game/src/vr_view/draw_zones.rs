//! Weapons drawn and put away by hand (`grip_draw` in `vr.ini`): in first
//! person, under JA rules or Advanced Combat rules (not in Classic KOTOR
//! combat), two zones on the body hold the two weapon sets.
//! - The left hip holds weapon set 1 (the equip screen's first set), the
//!   right shoulder (above and a little behind it) weapon set 2. Each is a
//!   ball `grip_zone` across from its middle, placed from the head and the
//!   way it faces (`zone_at`), where `grip_hip_*` and `grip_shoulder_*` put
//!   it.
//! - The right controller rumbles softly while the right hand is in a zone
//!   (`grip_rumble`).
//! - With the weapons away, the right grip pressed in a zone and held while
//!   the hand pulls out of it draws that zone's set (`PULL_M` past the
//!   zone). Set 2 swaps in first when it is not the active set
//!   (`Action::SwitchWeapons`), and the draw waits for the swap to show.
//!   Two weapons in a set come out together, as the game's draw has them.
//! - With a weapon in hand, the right grip pressed in either zone puts away
//!   all that is in hand. Set 2 put away so swaps back, so set 1 is the
//!   active set again while the weapons are away.
//! - The right grip held in a zone for `MOVE_S` takes the zone along with
//!   the hand (a stronger rumble says so); let go, it stays there, written
//!   to `vr.ini` (as the menu's changes are). The menu's Reset zones puts
//!   both back.
//!
//! The draws and holsters go through the holster key's system
//! (`holster_view::ByHand`): a draw comes out in the low ready, so a
//! lightsaber comes out unlit. While drawing by hand is on, the holster
//! button lights or puts out a lightsaber only (and does nothing with any
//! other weapon), and the right trigger lights it.
//!
//! A weapon in hand is one the view shows there (`OwnHeld`) or one the
//! game has out: a melee weapon kept out after a fight is in the hand
//! while the game counts it put away (`Sheath::Fight` with the fight
//! over). Its holster key would draw it, so it is drawn first and put away
//! as soon as the game has it out (`Zones::holster_after`).
//!
//! The sets keep their zones when they swap: the game swaps a set's
//! weapons into the other set's slots, so the view follows the swaps it
//! sees (`Sets`). Any other change of the sets' weapons (the equip screen)
//! starts again from the slots: the first set's at the hip.
//!
//! With `grip_each` too, each weapon is drawn by itself, by its own hand:
//! `draw_each` plays instead, with this module's zones, grips and sets.
//!
//! A right grip pressed in a zone is the zone's until let go: it shows no
//! action bar or minimap, and its buttons (the power wheel with the
//! trigger) play nothing (`GripTaken`, `scheme::Context::grip_taken`).

use bevy::prelude::*;
use sim::action::Action;
use sim::inventory::slots;

use super::settings::VrSettings;
use crate::holster_view::HandAsk;

/// How far (metres) past its zone's edge the right hand must pull, the grip
/// held, to draw.
pub(super) const PULL_M: f32 = 0.08;

/// How long (seconds) the right grip held in a zone takes it along.
pub(super) const MOVE_S: f32 = 3.0;

/// How often (seconds) the hover's rumble is asked again, and how long each
/// lasts: a little longer, so it plays on without a break.
pub(super) const RUMBLE_EVERY_S: f32 = 0.1;
const RUMBLE_S: f32 = 0.12;
/// The rumble that says a zone moves with the hand: this many times the
/// hover's (at most full), this long.
const MOVE_RUMBLE: f32 = 3.0;
const MOVE_RUMBLE_S: f32 = 0.25;

/// How long (seconds) a draw of set 2 waits for its swap to show, a
/// holster for the weapon to be out, and set 1's swap back for the
/// weapons to be away.
const SWAP_WAIT_S: f32 = 1.5;
const HOLSTER_WAIT_S: f32 = 1.5;
const BACK_WAIT_S: f32 = 4.0;

/// A zone on the body.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Zone {
    /// The left hip: weapon set 1 (`draw_each`: its right hand's weapon).
    Hip,
    /// Over the right shoulder: weapon set 2 (its right hand's).
    Shoulder,
    /// The right hip: set 1's left hand's weapon (`draw_each` only).
    HipOff,
    /// Over the left shoulder: set 2's left hand's (`draw_each` only).
    ShoulderOff,
}

impl Zone {
    /// The zones of whole sets.
    pub(super) const ALL: [Zone; 2] = [Zone::Hip, Zone::Shoulder];
    /// The zones of each weapon by itself (`draw_each`).
    pub(super) const EACH: [Zone; 4] = [Zone::Hip, Zone::Shoulder, Zone::HipOff, Zone::ShoulderOff];

    /// The weapon set it holds (0 the first).
    pub(super) fn set(self) -> usize {
        match self {
            Zone::Hip | Zone::HipOff => 0,
            Zone::Shoulder | Zone::ShoulderOff => 1,
        }
    }

    /// Whose weapon it holds, by itself: 0 the right hand's, 1 the left's.
    pub(super) fn hand(self) -> usize {
        match self {
            Zone::Hip | Zone::Shoulder => 0,
            Zone::HipOff | Zone::ShoulderOff => 1,
        }
    }

    /// Its place from the head in `settings`: to the right, up, and back
    /// (metres).
    pub(super) fn spot(self, settings: &VrSettings) -> Vec3 {
        match self {
            Zone::Hip => Vec3::new(
                settings.grip_hip_right,
                settings.grip_hip_up,
                settings.grip_hip_back,
            ),
            Zone::Shoulder => Vec3::new(
                settings.grip_shoulder_right,
                settings.grip_shoulder_up,
                settings.grip_shoulder_back,
            ),
            Zone::HipOff => Vec3::new(
                settings.grip_hip2_right,
                settings.grip_hip2_up,
                settings.grip_hip2_back,
            ),
            Zone::ShoulderOff => Vec3::new(
                settings.grip_shoulder2_right,
                settings.grip_shoulder2_up,
                settings.grip_shoulder2_back,
            ),
        }
    }

    /// Its `vr.ini` keys: to the right, up, and back.
    pub(super) fn keys(self) -> [&'static str; 3] {
        match self {
            Zone::Hip => ["grip_hip_right", "grip_hip_up", "grip_hip_back"],
            Zone::Shoulder => [
                "grip_shoulder_right",
                "grip_shoulder_up",
                "grip_shoulder_back",
            ],
            Zone::HipOff => ["grip_hip2_right", "grip_hip2_up", "grip_hip2_back"],
            Zone::ShoulderOff => [
                "grip_shoulder2_right",
                "grip_shoulder2_up",
                "grip_shoulder2_back",
            ],
        }
    }
}

/// The head's right for a head facing `forward` (level, of length 1).
fn right_of(forward: Vec3) -> Vec3 {
    forward.cross(Vec3::Y).normalize_or_zero()
}

/// The middle of a zone at `spot` (`Zone::spot`) for a head at `head`
/// facing `forward` (level, of length 1), in the head's space.
pub(super) fn zone_at(spot: Vec3, head: Vec3, forward: Vec3) -> Vec3 {
    head + right_of(forward) * spot.x + Vec3::Y * spot.y - forward * spot.z
}

/// The spot (`Zone::spot`) of a zone with its middle `at`, as `zone_at`
/// places it.
pub(super) fn spot_of(at: Vec3, head: Vec3, forward: Vec3) -> Vec3 {
    let from = at - head;
    Vec3::new(from.dot(right_of(forward)), from.y, -from.dot(forward))
}

/// The way the head faces, level (of length 1): where its front points,
/// or where its top points when it looks straight down or up.
pub(super) fn level_forward(turn: Quat) -> Vec3 {
    let front = (turn * Vec3::NEG_Z).with_y(0.0);
    let top = (turn * Vec3::Y).with_y(0.0) * -(turn * Vec3::NEG_Z).y.signum();
    let way = if front.length() > 0.2 { front } else { top };
    way.normalize_or(Vec3::NEG_Z)
}

/// What the right grip asks this frame (`Grip::step`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Ask {
    /// Draw the zone's set.
    Draw(Zone),
    /// Put away all that is in hand.
    Holster,
    /// The zone moves with the hand from now.
    Move(Zone),
    /// The zone moved stays where the hand let go.
    Place(Zone),
}

/// The right grip's work in the zones.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub(super) enum Grip {
    /// Not in a zone's work.
    #[default]
    Free,
    /// Pressed in a zone `held` seconds ago, the hand still in its reach:
    /// it draws once the hand pulls out (when it `draws`: the weapons were
    /// away), and moves the zone once held `MOVE_S`.
    Pressed { zone: Zone, held: f32, draws: bool },
    /// The zone moves with the hand.
    Moving(Zone),
    /// Its work done until the grip is let go.
    Taken,
}

impl Grip {
    /// Steps the grip by `dt` seconds: `inside` is the zone the hand is in,
    /// `pulled_out` whether the hand is past a zone's pull distance,
    /// `pressed` and `held` the grip this frame, `out` whether a weapon is
    /// in hand.
    pub(super) fn step(
        &mut self,
        inside: Option<Zone>,
        pulled_out: impl Fn(Zone) -> bool,
        (pressed, held): (bool, bool),
        out: bool,
        dt: f32,
    ) -> Option<Ask> {
        if !held {
            let was = std::mem::take(self);
            return match was {
                Grip::Moving(zone) => Some(Ask::Place(zone)),
                _ => None,
            };
        }
        match *self {
            Grip::Free if pressed => {
                let zone = inside?;
                *self = Grip::Pressed {
                    zone,
                    held: 0.0,
                    draws: !out,
                };
                out.then_some(Ask::Holster)
            }
            Grip::Pressed { zone, draws, .. } if pulled_out(zone) => {
                *self = Grip::Taken;
                (draws && !out).then_some(Ask::Draw(zone))
            }
            Grip::Pressed { zone, held, draws } => {
                let held = held + dt;
                if held >= MOVE_S {
                    *self = Grip::Moving(zone);
                    return Some(Ask::Move(zone));
                }
                *self = Grip::Pressed { zone, held, draws };
                None
            }
            _ => None,
        }
    }

    /// Whether the grip is the zones' now.
    pub(super) fn taken(self) -> bool {
        self != Grip::Free
    }
}

/// The right and the left grip are the zones' until let go
/// (`Grip::taken`): the control scheme plays nothing of them.
#[derive(Resource, Default, Debug)]
pub(super) struct GripTaken(pub [bool; 2]);

/// The rumble of `hand` (0 right, 1 left) over a zone, `strong` of full.
pub(super) fn hover(hand: usize, strong: f32) -> vr::Pulse {
    vr::Pulse {
        hand,
        amplitude: strong,
        seconds: RUMBLE_S,
    }
}

/// The rumble that says a zone moves with `hand` now.
pub(super) fn moves(hand: usize, strong: f32) -> vr::Pulse {
    vr::Pulse {
        hand,
        amplitude: (strong * MOVE_RUMBLE).min(1.0),
        seconds: MOVE_RUMBLE_S,
    }
}

/// `zone` stays at `spot` (`Zone::spot`), kept in `vr.ini` as a change in
/// the menu is.
pub(super) fn place(intents: &mut crate::ui_view::UiIntents, zone: Zone, spot: Vec3) {
    info!(target: "vr", "vr: the {zone:?} zone placed at {spot}");
    for (key, value) in zone.keys().into_iter().zip(spot.to_array()) {
        intents.0.push(ui::intent::Intent::Setting(
            format!("vr.{key}"),
            format!("{value:.3}"),
        ));
    }
}

/// The weapon sets' slots: each set's right and left hand's items.
pub(super) type SetItems = [[Option<u32>; 2]; 2];

/// Which slots hold which zone's set, as the swaps seen say.
#[derive(Debug, Default, Clone, PartialEq)]
pub(super) struct Sets {
    who: Option<sim::SimId>,
    last: SetItems,
    /// Set 1 is in the second set's slots.
    swapped: bool,
}

impl Sets {
    /// Notes `who`'s sets `now`: a swap is the two sets changed places
    /// (an empty set too). Any other change, or another body, starts again
    /// with the first set's slots at the hip.
    pub(super) fn note(&mut self, who: sim::SimId, now: SetItems) {
        if self.who != Some(who) {
            *self = Sets {
                who: Some(who),
                last: now,
                swapped: false,
            };
            return;
        }
        if now != self.last {
            let swap = now[0] == self.last[1] && now[1] == self.last[0];
            self.swapped = swap && !self.swapped;
            self.last = now;
        }
    }

    /// The slots (`slots::SETS`) that hold `zone`'s set now.
    pub(super) fn slots_of(&self, zone: Zone) -> usize {
        zone.set() ^ usize::from(self.swapped)
    }

    /// Whether `zone`'s own slot holds a weapon (`Zone::hand`).
    pub(super) fn armed(&self, zone: Zone) -> bool {
        self.item(zone).is_some()
    }

    /// The item in `zone`'s own slot.
    pub(super) fn item(&self, zone: Zone) -> Option<u32> {
        self.last[self.slots_of(zone)][zone.hand()]
    }

    /// Whether `zone`'s set holds any weapon.
    pub(super) fn any_armed(&self, zone: Zone) -> bool {
        self.last[self.slots_of(zone)].iter().any(Option::is_some)
    }

    /// Whether set 2 is the active set.
    pub(super) fn swapped(&self) -> bool {
        self.swapped
    }
}

/// `body`'s weapon sets' items in `goods`.
pub(super) fn set_items(goods: &sim::inventory::Goods, body: u32) -> SetItems {
    let mut sets = SetItems::default();
    for (id, item) in goods.items.iter().filter(|(_, item)| item.holder == body) {
        for (set, hands) in slots::SETS.iter().enumerate() {
            if let Some(hand) = hands.iter().position(|slot| item.slot == Some(*slot)) {
                sets[set][hand] = Some(*id);
            }
        }
    }
    sets
}

/// The zones' state from frame to frame.
#[derive(Default)]
pub(super) struct Zones {
    grip: Grip,
    sets: Sets,
    /// A draw of this zone waits for its set's swap (seconds left).
    swap: Option<(Zone, f32)>,
    /// A weapon in hand the game counts put away was drawn, to be put away
    /// once the game has it out (seconds left).
    holster_after: Option<f32>,
    /// Set 1 swaps back in once the weapons are away (seconds left), and
    /// whether the swap was sent.
    back: Option<(f32, bool)>,
    /// The zone that moves with the hand, and the hand's place from its
    /// middle when it was taken.
    moving: Option<(Zone, Vec3)>,
    rumble_in: f32,
}

/// The zones, each frame, before the control scheme reads the grip.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(super) fn draw_zones(
    settings: Res<VrSettings>,
    controls: Res<vr::VrControls>,
    held: Option<Res<crate::play_view::OwnHeld>>,
    (presented, own, classic, taken, belt): (
        Option<Res<crate::sim_host::PresentedSnapshot>>,
        Option<Res<crate::sim_host::OwnSeat>>,
        Res<super::classic::ClassicVr>,
        crate::leader_view::Busy,
        Res<super::belt::Belt>,
    ),
    (heads, grips): (
        Query<&Transform, (With<vr::XrCamera>, Without<super::VrHudCamera>)>,
        Query<(&Transform, &vr::Tracked), With<vr::RightGrip>>,
    ),
    (mut hands, mut grip_taken, mut haptics, mut outgoing, mut intents): (
        ResMut<crate::holster_view::ByHand>,
        ResMut<GripTaken>,
        ResMut<vr::VrHaptics>,
        Option<ResMut<crate::loot::Outgoing>>,
        ResMut<crate::ui_view::UiIntents>,
    ),
    time: Res<Time>,
    mut zones: Local<Zones>,
) {
    // Each weapon by itself: `draw_each` has the zones, and all below.
    if super::draw_each::chosen(&settings) {
        hands.on = false;
        *zones = Zones::default();
        return;
    }
    let dt = time.delta_secs();
    let first_person = held.as_ref().is_some_and(|held| held.body.is_some());
    let on = settings.grip_draw >= 0.5 && first_person && !classic.on;
    hands.on = on;
    let in_hand = || held.iter().flat_map(|held| held.hands.iter().flatten());
    hands.saber = in_hand().any(|in_hand| in_hand.blade_spec.is_some());
    let shown = in_hand().next().is_some();
    let body = presented
        .as_ref()
        .zip(own.as_ref())
        .and_then(|(presented, own)| {
            let current = presented.0.current();
            let entity = current.body(own.0)?;
            let away = entity
                .fighter
                .as_ref()
                .is_none_or(|fighter| fighter.weapon_away(current.time_ms));
            Some((entity.id, away, set_items(&current.goods, entity.id.0)))
        });
    if let Some((who, _, items)) = &body {
        zones.sets.note(*who, *items);
    }
    let head = heads
        .iter()
        .fold((Vec3::ZERO, Vec3::ZERO, 0.0), |(at, way, n), head| {
            (
                at + head.translation,
                way + level_forward(head.rotation),
                n + 1.0,
            )
        });
    // The right hand at the belt takes nothing from here (`belt`).
    let at_belt = zones.grip == Grip::Free && belt.has_hand(0);
    let hand = grips
        .iter()
        .find(|(_, tracked)| tracked.0 && !at_belt)
        .map(|(place, _)| place.translation);
    let (Some((_, away, _)), Some(hand), true, false) = (
        body,
        hand,
        on && head.2 > 0.0,
        crate::leader_view::busy(taken),
    ) else {
        zones.grip = Grip::Free;
        zones.swap = None;
        zones.holster_after = None;
        zones.moving = None;
        grip_taken.0 = [false; 2];
        return;
    };
    let out = shown || !away;
    let (head, forward) = (head.0 / head.2, head.1.normalize_or(Vec3::NEG_Z));
    let radius = settings.grip_zone;
    let moving = zones.moving;
    let middle = |zone: Zone| match moving {
        Some((moved, grip)) if moved == zone => hand - grip,
        _ => zone_at(zone.spot(&settings), head, forward),
    };
    let from = |zone| hand.distance(middle(zone));
    let inside = Zone::ALL
        .into_iter()
        .filter(|zone| from(*zone) <= radius)
        .min_by(|a, b| from(*a).total_cmp(&from(*b)));
    let grip = (
        controls.pressed(vr::Control::RightGrip),
        controls.held(vr::Control::RightGrip),
    );
    let asked = zones
        .grip
        .step(inside, |zone| from(zone) > radius + PULL_M, grip, out, dt);
    grip_taken.0 = [zones.grip.taken(), false];
    // The hover's soft rumble.
    zones.rumble_in -= dt;
    if inside.is_some() && settings.grip_rumble > 0.0 && zones.rumble_in <= 0.0 {
        zones.rumble_in = RUMBLE_EVERY_S;
        haptics.0.push(hover(0, settings.grip_rumble));
    }
    match asked {
        Some(Ask::Holster) if !away => {
            info!(target: "weapons", "vr: holstered by hand");
            zones.swap = None;
            hands.asked = Some(HandAsk::Holster);
            zones.back = Some((BACK_WAIT_S, false));
        }
        Some(Ask::Holster) => {
            // In hand, but the game counts it away: drawn first.
            info!(target: "weapons", "vr: a weapon kept out is drawn to be holstered");
            zones.swap = None;
            hands.asked = Some(HandAsk::Draw);
            zones.holster_after = Some(HOLSTER_WAIT_S);
        }
        Some(Ask::Draw(zone)) if zones.sets.any_armed(zone) => {
            zones.back = None;
            if zones.sets.slots_of(zone) == 0 {
                info!(target: "weapons", "vr: drawn by hand from the {zone:?}");
                hands.asked = Some(HandAsk::Draw);
            } else if let Some(outgoing) = outgoing.as_mut() {
                info!(target: "weapons", "vr: the {zone:?}'s set swaps in to be drawn");
                outgoing.0.push(Action::SwitchWeapons);
                zones.swap = Some((zone, SWAP_WAIT_S));
            }
        }
        Some(Ask::Move(zone)) => {
            info!(target: "vr", "vr: the {zone:?} zone moves with the hand");
            zones.moving = Some((zone, hand - middle(zone)));
            if settings.grip_rumble > 0.0 {
                haptics.0.push(moves(0, settings.grip_rumble));
            }
        }
        Some(Ask::Place(zone)) => {
            place(&mut intents, zone, spot_of(middle(zone), head, forward));
            zones.moving = None;
        }
        _ => {}
    }
    // A draw that waits for its set's swap: drawn once the swap shows.
    if let Some((zone, left)) = zones.swap {
        if !away {
            zones.swap = None;
        } else if zones.sets.slots_of(zone) == 0 {
            info!(target: "weapons", "vr: drawn by hand from the {zone:?}");
            hands.asked = Some(HandAsk::Draw);
            zones.swap = None;
        } else {
            zones.swap = (left > dt).then_some((zone, left - dt));
        }
    }
    // A weapon kept out, drawn to be put away: put away once out.
    if let Some(left) = zones.holster_after {
        if !away && hands.asked.is_none() {
            info!(target: "weapons", "vr: holstered by hand");
            hands.asked = Some(HandAsk::Holster);
            zones.holster_after = None;
            zones.back = Some((BACK_WAIT_S, false));
        } else {
            zones.holster_after = (left > dt).then_some(left - dt);
        }
    }
    // Set 2 put away by hand: set 1 swaps back in once the weapons are
    // away, so the equip screen's first set is the active one again.
    if let Some((left, sent)) = zones.back {
        if !zones.sets.swapped() || zones.swap.is_some() {
            zones.back = None;
        } else if !sent && away && !shown {
            if let Some(outgoing) = outgoing.as_mut() {
                info!(target: "weapons", "vr: set 1 swaps back in");
                outgoing.0.push(Action::SwitchWeapons);
            }
            zones.back = Some((left - dt, true));
        } else {
            zones.back = (left > dt).then_some((left - dt, sent));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PRESS: (bool, bool) = (true, true);
    const HOLD: (bool, bool) = (false, true);
    const LET_GO: (bool, bool) = (false, false);
    const DT: f32 = 0.1;

    #[test]
    fn a_grip_pressed_in_a_zone_and_pulled_out_draws_that_zones_set() {
        let mut grip = Grip::default();
        let inside = Some(Zone::Shoulder);
        assert_eq!(grip.step(inside, |_| false, PRESS, false, DT), None);
        assert!(grip.taken());
        assert_eq!(grip.step(inside, |_| false, HOLD, false, DT), None);
        assert_eq!(
            grip.step(None, |_| false, HOLD, false, DT),
            None,
            "not far enough"
        );
        assert_eq!(
            grip.step(None, |_| true, HOLD, false, DT),
            Some(Ask::Draw(Zone::Shoulder))
        );
        assert_eq!(grip.step(None, |_| true, HOLD, true, DT), None, "once");
        assert!(grip.taken());
        assert_eq!(grip.step(None, |_| true, LET_GO, true, DT), None);
        assert!(!grip.taken());
    }

    #[test]
    fn a_grip_let_go_in_the_zone_draws_nothing() {
        let mut grip = Grip::default();
        assert_eq!(
            grip.step(Some(Zone::Hip), |_| false, PRESS, false, DT),
            None
        );
        assert_eq!(
            grip.step(Some(Zone::Hip), |_| false, LET_GO, false, DT),
            None
        );
        assert_eq!(
            grip.step(None, |_| true, HOLD, false, DT),
            None,
            "held, not pressed"
        );
    }

    #[test]
    fn a_grip_pressed_in_any_zone_with_a_weapon_in_hand_holsters_once() {
        for zone in Zone::ALL {
            let mut grip = Grip::default();
            assert_eq!(
                grip.step(Some(zone), |_| false, PRESS, true, DT),
                Some(Ask::Holster)
            );
            assert_eq!(grip.step(Some(zone), |_| false, HOLD, false, DT), None);
            assert_eq!(
                grip.step(None, |_| true, HOLD, false, DT),
                None,
                "no draw after"
            );
        }
    }

    #[test]
    fn a_grip_pressed_out_of_the_zones_is_not_theirs() {
        let mut grip = Grip::default();
        assert_eq!(grip.step(None, |_| true, PRESS, false, DT), None);
        assert!(!grip.taken());
        assert_eq!(grip.step(Some(Zone::Hip), |_| false, HOLD, false, DT), None);
        assert!(!grip.taken(), "a hand moved into a zone with the grip held");
    }

    #[test]
    fn a_grip_held_in_a_zone_moves_it_and_places_it_when_let_go() {
        let mut grip = Grip::default();
        let inside = Some(Zone::Hip);
        assert_eq!(grip.step(inside, |_| false, PRESS, false, DT), None);
        let mut asked = None;
        let mut held = 0.0;
        while asked.is_none() && held < MOVE_S + 1.0 {
            asked = grip.step(inside, |_| false, HOLD, false, DT);
            held += DT;
        }
        assert_eq!(asked, Some(Ask::Move(Zone::Hip)));
        assert!(held >= MOVE_S - DT, "{held}");
        // Moving, a hand far away draws nothing.
        assert_eq!(grip.step(None, |_| true, HOLD, false, DT), None);
        assert_eq!(
            grip.step(None, |_| true, LET_GO, false, DT),
            Some(Ask::Place(Zone::Hip))
        );
        assert!(!grip.taken());
        // Holstered first, it moves the same.
        let mut grip = Grip::default();
        assert_eq!(
            grip.step(inside, |_| false, PRESS, true, DT),
            Some(Ask::Holster)
        );
        let moved = (0..40).find_map(|_| grip.step(inside, |_| false, HOLD, false, DT));
        assert_eq!(moved, Some(Ask::Move(Zone::Hip)));
    }

    #[test]
    fn the_zones_sit_at_the_left_hip_and_behind_the_right_shoulder() {
        let settings = super::super::settings::read("").0;
        let head = Vec3::new(0.0, 1.6, 0.0);
        // Facing -Z: right is +X, back is +Z.
        let hip = zone_at(Zone::Hip.spot(&settings), head, Vec3::NEG_Z);
        assert!(hip.x < 0.0 && hip.y < 1.0, "{hip}");
        let shoulder = zone_at(Zone::Shoulder.spot(&settings), head, Vec3::NEG_Z);
        assert!(
            shoulder.x > 0.0 && shoulder.z > 0.0 && shoulder.y > 1.4,
            "{shoulder}"
        );
        // Turned to face +X: the hip goes to -Z.
        let turned = zone_at(Zone::Hip.spot(&settings), head, Vec3::X);
        assert!(turned.z < 0.0 && turned.x.abs() < 1e-5, "{turned}");
    }

    #[test]
    fn a_zone_placed_is_where_it_was_let_go() {
        let head = Vec3::new(0.3, 1.5, -0.2);
        for forward in [Vec3::NEG_Z, Vec3::X, Vec3::new(0.6, 0.0, 0.8)] {
            let at = Vec3::new(0.1, 0.9, 0.05);
            let spot = spot_of(at, head, forward);
            assert!(
                (zone_at(spot, head, forward) - at).length() < 1e-5,
                "{forward}"
            );
        }
    }

    #[test]
    fn the_head_looking_down_still_faces_forward() {
        let level = level_forward(Quat::from_rotation_y(0.5));
        assert!((level - Quat::from_rotation_y(0.5) * Vec3::NEG_Z).length() < 1e-5);
        let down = level_forward(Quat::from_rotation_x(-1.55));
        assert!(down.dot(Vec3::NEG_Z) > 0.99, "{down}");
        let up = level_forward(Quat::from_rotation_x(1.55));
        assert!(up.dot(Vec3::NEG_Z) > 0.99, "{up}");
    }

    #[test]
    fn the_sets_keep_their_zones_across_swaps() {
        let who = sim::SimId(7);
        let (saber, pistols) = ([Some(1), None], [Some(2), Some(3)]);
        let mut sets = Sets::default();
        sets.note(who, [saber, pistols]);
        assert_eq!(
            (sets.slots_of(Zone::Hip), sets.slots_of(Zone::Shoulder)),
            (0, 1)
        );
        sets.note(who, [pistols, saber]);
        assert_eq!(
            (sets.slots_of(Zone::Hip), sets.slots_of(Zone::Shoulder)),
            (1, 0)
        );
        assert!(sets.armed(Zone::Hip) && sets.armed(Zone::Shoulder));
        sets.note(who, [saber, pistols]);
        assert_eq!(sets.slots_of(Zone::Hip), 0, "swapped back");
        // An empty set swaps too.
        let mut sets = Sets::default();
        sets.note(who, [saber, [None, None]]);
        assert!(!sets.armed(Zone::Shoulder));
        sets.note(who, [[None, None], saber]);
        assert_eq!(sets.slots_of(Zone::Hip), 1);
        assert!(!sets.armed(Zone::Shoulder));
        // Another body starts again.
        sets.note(sim::SimId(8), [pistols, saber]);
        assert_eq!(sets.slots_of(Zone::Hip), 0);
    }

    #[test]
    fn the_equip_screen_puts_the_first_set_at_the_hip() {
        let who = sim::SimId(7);
        let (saber, pistol, rifle) = ([Some(1), None], [Some(2), None], [Some(3), None]);
        let mut sets = Sets::default();
        sets.note(who, [saber, pistol]);
        sets.note(who, [pistol, saber]);
        assert!(sets.swapped());
        // All taken off, then a pistol in the first set and a rifle in the
        // second.
        sets.note(who, [[None, None], saber]);
        sets.note(who, [[None, None], [None, None]]);
        sets.note(who, [pistol, [None, None]]);
        sets.note(who, [pistol, rifle]);
        assert_eq!(
            (sets.slots_of(Zone::Hip), sets.slots_of(Zone::Shoulder)),
            (0, 1)
        );
        // A new weapon in a swapped set's hand starts again too.
        sets.note(who, [rifle, pistol]);
        sets.note(who, [[Some(4), None], pistol]);
        assert_eq!(sets.slots_of(Zone::Hip), 0);
    }
}
