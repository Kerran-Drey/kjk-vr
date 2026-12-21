//! Weapons drawn and put away by hand (`grip_draw` in `vr.ini`): in first
//! person, under JA rules or Advanced Combat rules (not in Classic KOTOR
//! combat), two zones on the body hold the two weapon sets.
//! - The left hip holds weapon set 1, the right shoulder (above and a little
//!   behind it) weapon set 2. Each is a ball `grip_zone` across from its
//!   middle, placed from the head and the way it faces (`zone_at`).
//! - The right controller rumbles softly while the right hand is in a zone
//!   (`grip_rumble`).
//! - With the weapons away, the right grip pressed in a zone and held while
//!   the hand pulls out of it draws that zone's set (`PULL_M` past the
//!   zone). Set 2 swaps in first when it is not the active set
//!   (`Action::SwitchWeapons`), and the draw waits for the swap to show.
//!   Two weapons in a set come out together, as the game's draw has them.
//! - With a weapon out, the right grip pressed in either zone puts away all
//!   that is in hand.
//!
//! The draws and holsters go through the holster key's system
//! (`holster_view::ByHand`): a draw comes out in the low ready, so a
//! lightsaber comes out unlit. While drawing by hand is on, the holster
//! button lights or puts out a lightsaber only (and does nothing with any
//! other weapon), and the right trigger lights it.
//!
//! The sets keep their zones when they swap: the game swaps a set's
//! weapons into the active set's slots, so the view follows the swaps it
//! sees (`Sets`). A swap the player makes another way (the weapon-set
//! button) moves set 1 to the shoulder's slots, and the hip still draws it.
//! A loaded game starts again from the active set at the hip.
//!
//! A right grip pressed in a zone is the zone's until let go: it shows no
//! action bar or minimap, and its buttons (the power wheel with the
//! trigger) play nothing (`GripTaken`, `scheme::Context::grip_taken`).

use bevy::prelude::*;
use sim::action::Action;
use sim::inventory::slots;

use super::settings::VrSettings;

/// How far (metres) past its zone's edge the right hand must pull, the grip
/// held, to draw.
pub(super) const PULL_M: f32 = 0.08;

/// The left hip's place from the head (metres): down, and to the left.
const HIP: (f32, f32) = (0.65, 0.18);
/// The right shoulder's place from the head (metres): down, to the right,
/// and back.
const SHOULDER: (f32, f32, f32) = (0.1, 0.15, 0.12);

/// How often (seconds) the hover's rumble is asked again, and how long each
/// lasts: a little longer, so it plays on without a break.
const RUMBLE_EVERY_S: f32 = 0.1;
const RUMBLE_S: f32 = 0.12;

/// How long (seconds) a draw of set 2 waits for its swap to show.
const SWAP_WAIT_S: f32 = 1.5;

/// A zone on the body.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Zone {
    /// The left hip: weapon set 1.
    Hip,
    /// Over the right shoulder: weapon set 2.
    Shoulder,
}

impl Zone {
    pub(super) const ALL: [Zone; 2] = [Zone::Hip, Zone::Shoulder];

    /// The weapon set it holds (0 the first).
    fn set(self) -> usize {
        match self {
            Zone::Hip => 0,
            Zone::Shoulder => 1,
        }
    }
}

/// The middle of `zone` for a head at `head` facing `forward` (level, of
/// length 1), in the head's space.
pub(super) fn zone_at(zone: Zone, head: Vec3, forward: Vec3) -> Vec3 {
    let right = forward.cross(Vec3::Y).normalize_or_zero();
    match zone {
        Zone::Hip => head - Vec3::Y * HIP.0 - right * HIP.1,
        Zone::Shoulder => head - Vec3::Y * SHOULDER.0 + right * SHOULDER.1 - forward * SHOULDER.2,
    }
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
}

/// The right grip's work in the zones.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub(super) enum Grip {
    /// Not in a zone's work.
    #[default]
    Free,
    /// Pressed in a zone with the weapons away: it draws once the hand
    /// pulls out.
    Drawing(Zone),
    /// Its work done, or let go of only, until the grip is let go.
    Taken,
}

impl Grip {
    /// Steps the grip: `inside` is the zone the hand is in, `pulled_out`
    /// whether the hand is past a zone's pull distance, `pressed` and
    /// `held` the grip this frame, `away` whether the weapons are away.
    pub(super) fn step(
        &mut self,
        inside: Option<Zone>,
        pulled_out: impl Fn(Zone) -> bool,
        (pressed, held): (bool, bool),
        away: bool,
    ) -> Option<Ask> {
        if !held {
            *self = Grip::Free;
            return None;
        }
        match *self {
            Grip::Free if pressed => match inside {
                Some(_) if !away => {
                    *self = Grip::Taken;
                    Some(Ask::Holster)
                }
                Some(zone) => {
                    *self = Grip::Drawing(zone);
                    None
                }
                None => None,
            },
            Grip::Drawing(zone) if pulled_out(zone) => {
                *self = Grip::Taken;
                away.then_some(Ask::Draw(zone))
            }
            _ => None,
        }
    }

    /// Whether the grip is the zones' now.
    pub(super) fn taken(self) -> bool {
        self != Grip::Free
    }
}

/// The right grip is the zones' until let go (`Grip::taken`): the control
/// scheme plays nothing of it.
#[derive(Resource, Default, Debug)]
pub(super) struct GripTaken(pub bool);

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
    /// (an empty set too). Another body starts again with set 1 active.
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
            if now[0] == self.last[1] && now[1] == self.last[0] {
                self.swapped = !self.swapped;
            }
            self.last = now;
        }
    }

    /// The slots (`slots::SETS`) that hold `zone`'s set now.
    pub(super) fn slots_of(&self, zone: Zone) -> usize {
        zone.set() ^ usize::from(self.swapped)
    }

    /// Whether `zone`'s set holds a weapon.
    pub(super) fn armed(&self, zone: Zone) -> bool {
        self.last[self.slots_of(zone)].iter().any(Option::is_some)
    }
}

/// `body`'s weapon sets' items in `goods`.
fn set_items(goods: &sim::inventory::Goods, body: u32) -> SetItems {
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
    rumble_in: f32,
}

/// The zones, each frame, before the control scheme reads the grip.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(super) fn draw_zones(
    settings: Res<VrSettings>,
    controls: Res<vr::VrControls>,
    held: Option<Res<crate::play_view::OwnHeld>>,
    (presented, own, classic, taken): (
        Option<Res<crate::sim_host::PresentedSnapshot>>,
        Option<Res<crate::sim_host::OwnSeat>>,
        Res<super::classic::ClassicVr>,
        crate::leader_view::Busy,
    ),
    (heads, grips): (
        Query<&Transform, (With<vr::XrCamera>, Without<super::VrHudCamera>)>,
        Query<(&Transform, &vr::Tracked), With<vr::RightGrip>>,
    ),
    (mut hands, mut grip_taken, mut haptics, outgoing): (
        ResMut<crate::holster_view::ByHand>,
        ResMut<GripTaken>,
        ResMut<vr::VrHaptics>,
        Option<ResMut<crate::loot::Outgoing>>,
    ),
    time: Res<Time>,
    mut zones: Local<Zones>,
) {
    let dt = time.delta_secs();
    let first_person = held.as_ref().is_some_and(|held| held.body.is_some());
    let on = settings.grip_draw >= 0.5 && first_person && !classic.on;
    hands.on = on;
    hands.saber = held.as_ref().is_some_and(|held| {
        held.hands
            .iter()
            .flatten()
            .any(|in_hand| in_hand.blade_spec.is_some())
    });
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
    let hand = grips
        .iter()
        .find(|(_, tracked)| tracked.0)
        .map(|(place, _)| place.translation);
    let (Some((_, away, _)), Some(hand), true, false) = (
        body,
        hand,
        on && head.2 > 0.0,
        crate::leader_view::busy(taken),
    ) else {
        zones.grip = Grip::Free;
        zones.swap = None;
        grip_taken.0 = false;
        return;
    };
    let (head, forward) = (head.0 / head.2, head.1.normalize_or(Vec3::NEG_Z));
    let radius = settings.grip_zone;
    let from = |zone| hand.distance(zone_at(zone, head, forward));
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
        .step(inside, |zone| from(zone) > radius + PULL_M, grip, away);
    grip_taken.0 = zones.grip.taken();
    // The hover's soft rumble.
    zones.rumble_in -= dt;
    if inside.is_some() && settings.grip_rumble > 0.0 && zones.rumble_in <= 0.0 {
        zones.rumble_in = RUMBLE_EVERY_S;
        haptics.0.push(vr::Pulse {
            hand: 0,
            amplitude: settings.grip_rumble,
            seconds: RUMBLE_S,
        });
    }
    let mut outgoing = outgoing;
    match asked {
        Some(Ask::Holster) => {
            info!(target: "weapons", "vr: holstered by hand");
            zones.swap = None;
            hands.asked = Some(crate::holster_view::HandAsk::Holster);
        }
        Some(Ask::Draw(zone)) if zones.sets.armed(zone) => {
            if zones.sets.slots_of(zone) == 0 {
                info!(target: "weapons", "vr: drawn by hand from the {zone:?}");
                hands.asked = Some(crate::holster_view::HandAsk::Draw);
            } else if let Some(outgoing) = outgoing.as_mut() {
                info!(target: "weapons", "vr: the {zone:?}'s set swaps in to be drawn");
                outgoing.0.push(Action::SwitchWeapons);
                zones.swap = Some((zone, SWAP_WAIT_S));
            }
        }
        _ => {}
    }
    // A draw that waits for its set's swap: drawn once the swap shows.
    if let Some((zone, left)) = zones.swap {
        if !away {
            zones.swap = None;
        } else if zones.sets.slots_of(zone) == 0 {
            info!(target: "weapons", "vr: drawn by hand from the {zone:?}");
            hands.asked = Some(crate::holster_view::HandAsk::Draw);
            zones.swap = None;
        } else {
            zones.swap = (left > dt).then_some((zone, left - dt));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PRESS: (bool, bool) = (true, true);
    const HOLD: (bool, bool) = (false, true);
    const LET_GO: (bool, bool) = (false, false);

    #[test]
    fn a_grip_pressed_in_a_zone_and_pulled_out_draws_that_zones_set() {
        let mut grip = Grip::default();
        let inside = Some(Zone::Shoulder);
        assert_eq!(grip.step(inside, |_| false, PRESS, true), None);
        assert!(grip.taken());
        assert_eq!(grip.step(inside, |_| false, HOLD, true), None);
        assert_eq!(
            grip.step(None, |_| false, HOLD, true),
            None,
            "not far enough"
        );
        assert_eq!(
            grip.step(None, |_| true, HOLD, true),
            Some(Ask::Draw(Zone::Shoulder))
        );
        assert_eq!(grip.step(None, |_| true, HOLD, true), None, "once");
        assert!(grip.taken());
        assert_eq!(grip.step(None, |_| true, LET_GO, true), None);
        assert!(!grip.taken());
    }

    #[test]
    fn a_grip_let_go_in_the_zone_draws_nothing() {
        let mut grip = Grip::default();
        assert_eq!(grip.step(Some(Zone::Hip), |_| false, PRESS, true), None);
        assert_eq!(grip.step(Some(Zone::Hip), |_| false, LET_GO, true), None);
        assert_eq!(
            grip.step(None, |_| true, HOLD, true),
            None,
            "held, not pressed"
        );
    }

    #[test]
    fn a_grip_pressed_in_any_zone_with_a_weapon_out_holsters_once() {
        for zone in Zone::ALL {
            let mut grip = Grip::default();
            assert_eq!(
                grip.step(Some(zone), |_| false, PRESS, false),
                Some(Ask::Holster)
            );
            assert_eq!(grip.step(Some(zone), |_| true, HOLD, false), None);
            assert_eq!(grip.step(None, |_| true, HOLD, true), None, "no draw after");
        }
    }

    #[test]
    fn a_grip_pressed_out_of_the_zones_is_not_theirs() {
        let mut grip = Grip::default();
        assert_eq!(grip.step(None, |_| true, PRESS, true), None);
        assert!(!grip.taken());
        assert_eq!(grip.step(Some(Zone::Hip), |_| false, HOLD, true), None);
        assert!(!grip.taken(), "a hand moved into a zone with the grip held");
    }

    #[test]
    fn the_zones_sit_at_the_left_hip_and_behind_the_right_shoulder() {
        let head = Vec3::new(0.0, 1.6, 0.0);
        // Facing -Z: right is +X, back is +Z.
        let hip = zone_at(Zone::Hip, head, Vec3::NEG_Z);
        assert!(hip.x < 0.0 && hip.y < 1.0, "{hip}");
        let shoulder = zone_at(Zone::Shoulder, head, Vec3::NEG_Z);
        assert!(
            shoulder.x > 0.0 && shoulder.z > 0.0 && shoulder.y > 1.4,
            "{shoulder}"
        );
        // Turned to face +X: the hip goes to -Z.
        let turned = zone_at(Zone::Hip, head, Vec3::X);
        assert!(turned.z < 0.0 && turned.x.abs() < 1e-5, "{turned}");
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
        // A new weapon put in a hand is no swap.
        sets.note(who, [[Some(4), Some(3)], saber]);
        assert_eq!(sets.slots_of(Zone::Hip), 1);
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
}
