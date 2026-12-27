//! The shields on the upper arms (`shield_buttons` in `vr.ini`): the other
//! hand on the biceps of the drawn body's arm pushes a button there that
//! activates the energy shield worn on that arm, in first person.
//!
//! - The button is a hologram's circle round the shield's own icon, lying on
//!   the arm model's biceps and going with it (`vr::HoloAt::On`), tipped a
//!   little to the eyes. It shows as the player looks at it or that hand comes
//!   near; none for an arm without an energy shield.
//! - Its push (`Press`): that hand's trigger pulled there, and the hand then
//!   moved on to the circle or through it. The motion counts, not a place
//!   reached: the player's own arm may be a little elsewhere than the drawn
//!   one. The circle sinks with it. That pull is the button's alone
//!   (`Shoulders::takes`).
//! - While a shield is up no other can be put up (KOTOR's rule): refused in
//!   red with two rumbles, as the Commlink's are.
//! - The torso does not turn with the head while a hand comes to an arm
//!   (`Shoulders::still`), or it would turn away from it.

use bevy::prelude::*;
use sim::action::Action;
use sim::combat::items::Shelf;
use sim::inventory::slots;

use super::belt::{AGAIN_S, ItemUse, PALM, Pictures, REFUSED_S, Stage};
use super::commlink::{RED, between, edge, shape, tinted};
use super::draw_zones::{self, zone_at};
use super::waist;

/// A hand this near a circle's middle (metres) may push it, and this much
/// farther off a push begun is none.
const ZONE_M: f32 = 0.14;
const LEAVES_M: f32 = 0.08;
/// So far on (metres) and it is all the way in.
const PUSH_M: f32 = 0.03;
/// A hand nearer than this (metres) has no clear way to the middle.
const AT_IT_M: f32 = 0.04;
/// How fast a button comes back out (a share a second).
const RISES: f32 = 12.0;
/// The circle shows from the first of these on (metres), all from the
/// second; and so with a weapon in the hand.
const SHOWS_M: [f32; 2] = [0.34, 0.22];
const SHOWS_ARMED_M: [f32; 2] = [0.15, 0.12];
/// It shows too as the head looks at it and it is turned to the head, each as
/// a cosine (none below the first, all from the second), this much of it; not
/// with a weapon or an item in the hand.
const LOOKED: [f32; 2] = [0.84, 0.94];
const TURNED: [f32; 2] = [0.0, 0.25];
const LOOKED_SHOWS: f32 = 0.8;
/// How far the button tips from the arm to the eyes (radians).
const TIPS: f32 = 0.6;
/// The fingers from the grip pose (the right hand's, as `PALM`).
const FINGERS: Vec3 = Vec3::new(-0.03, -0.1, -0.02);
/// The torso stays with the hand this near (metres), and how fast it is
/// let go (a share a second).
const STILL_M: f32 = 0.28;
const STILLS: f32 = 8.0;
/// The circle across, and the icon in it (metres); how much smaller both
/// are pushed in, and how far they go in (metres).
const CIRCLE_M: f32 = 0.08;
const ICON_M: f32 = 0.058;
const SHRINKS: f32 = 0.3;
const SINKS_M: f32 = 0.02;
/// How long a shield's start flashes (seconds).
const FLASH_S: f32 = 0.35;
/// The shield picked is there after this (seconds).
const PICK_S: f32 = 0.15;

/// One arm's button.
#[derive(Debug, Default, Clone, Copy)]
struct Press {
    /// The trigger was pulled here and is held: it is the button's.
    pulled: bool,
    /// The two ways in from there (into the arm, and to the circle's middle),
    /// and the least the hand was along each since.
    ways: Option<[(Vec3, f32); 2]>,
    /// Pushed since the trigger was pulled.
    done: bool,
    /// How far in it is (0 to 1).
    sunk: f32,
}

/// What `Press::step` goes by: the hand and its point nearest the circle's
/// middle, both from that middle; the way the circle faces; the trigger
/// (pulled now, held).
struct Touch {
    hand: Vec3,
    nearest: Vec3,
    out: Vec3,
    trigger: (bool, bool),
}

impl Press {
    /// Whether the button is all the way in now, once for each pull.
    fn step(&mut self, touch: &Touch, dt: f32) -> bool {
        let away = touch.nearest.length();
        if !touch.trigger.1 {
            self.pulled = false;
            self.ways = None;
            self.done = false;
        } else if touch.trigger.0 && away <= ZONE_M {
            self.pulled = true;
            let to = if away > AT_IT_M {
                -touch.nearest / away
            } else {
                -touch.out
            };
            self.ways = Some([-touch.out, to].map(|way| (way, touch.hand.dot(way))));
        } else if away > ZONE_M + LEAVES_M {
            self.ways = None;
        }
        let Some(ways) = &mut self.ways else {
            self.sunk *= (-RISES * dt).exp();
            return false;
        };
        let mut on = 0.0f32;
        for (way, least) in ways {
            let now = touch.hand.dot(*way);
            *least = least.min(now);
            on = on.max(now - *least);
        }
        // In as far as it went, until the trigger is let go.
        self.sunk = self.sunk.max((on / PUSH_M).min(1.0));
        let all = self.sunk >= 1.0 && !self.done;
        self.done |= all;
        all
    }
}

#[derive(Resource, Default)]
pub(super) struct Shoulders {
    /// How far the torso holds still for a hand (0 to 1).
    pub still: f32,
    press: [Press; 2],
    flash: [f32; 2],
    refused: [f32; 2],
    /// A refusal's second rumble: the hand's, and in how long (seconds).
    again: Option<(usize, f32)>,
    hums_in: f32,
    /// The circle's picture.
    art: Option<Handle<Image>>,
}

impl Shoulders {
    /// Whether `hand`'s trigger (0 right, 1 left) is a button's until it is
    /// let go: the right hand's at the left arm, the left one's at the right.
    pub(super) fn takes(&self, hand: usize) -> bool {
        self.press[1 - hand].pulled
    }

    /// All but its pictures as at first.
    fn rest(&mut self) {
        *self = Shoulders {
            art: self.art.take(),
            ..Shoulders::default()
        };
    }
}

/// The circle's picture (-1 to 1, right and up): a bright rim, a thinner one
/// inside it, a faint pane.
pub(super) fn circle(x: f32, y: f32) -> f32 {
    let from = x.hypot(y);
    let line = |at: f32, wide: f32| edge(wide - (from - at).abs());
    let pane = edge(0.9 - from) * (0.05 + 0.16 * from * from);
    line(0.88, 0.045).max(line(0.72, 0.012) * 0.6).max(pane)
}

/// An energy shield worn: its `spells.2da` row, its uses left, its template.
struct Worn {
    row: u16,
    uses: u16,
    template: String,
}

/// The energy shields on `body`'s right and left arm.
fn worn(goods: &sim::inventory::Goods, level: &sim::Level, body: u32) -> [Option<Worn>; 2] {
    [slots::RIGHT_ARM, slots::LEFT_ARM].map(|slot| {
        let library = level.scripts()?;
        let (_, item) = (goods.items.iter())
            .find(|(_, item)| item.holder == body && item.slot == Some(slot))?;
        let facts = goods.facts(library.items(), &item.template)?;
        Some(Worn {
            row: facts.combat_row().filter(|_| facts.shield)?,
            uses: item.uses(facts),
            template: item.template.to_string(),
        })
    })
}

/// How far the button at `at`, facing `out`, shows for being looked at.
fn looked_at(at: Vec3, out: Vec3, head: &super::belt::Head) -> f32 {
    let Some(to_head) = (head.at - at).try_normalize() else {
        return 0.0;
    };
    LOOKED_SHOWS * between(LOOKED, head.look.dot(-to_head)) * between(TURNED, out.dot(to_head))
}

/// The shoulders' buttons each frame, before the weapons' zones and the
/// control scheme read the triggers.
#[allow(clippy::type_complexity)]
pub(super) fn shoulders(
    mut stage: Stage,
    controls: Res<vr::VrControls>,
    grips: Query<
        (&Transform, &vr::Tracked, Has<vr::RightGrip>),
        Or<(With<vr::RightGrip>, With<vr::LeftGrip>)>,
    >,
    (mut state, mut holograms, mut pictures): (
        ResMut<Shoulders>,
        ResMut<vr::VrHolograms>,
        ResMut<Pictures>,
    ),
    (mut using, mut outgoing): (ResMut<ItemUse>, Option<ResMut<crate::loot::Outgoing>>),
) {
    let state = &mut *state;
    let dt = stage.time.delta_secs();
    let settings = *stage.settings;
    let on = settings.shield_buttons >= 0.5
        && stage.through_eyes()
        && !stage.busy()
        && !stage.two_handed.0;
    let body = stage.body().and_then(|(snapshot, who, fighter)| {
        let level = &stage.swap.as_ref()?.level;
        let up = fighter.pack.shield.map(|shield| shield.row);
        let free = up.is_none() && fighter.pack.using.is_none();
        let worn = worn(&snapshot.goods, level, who.0);
        // Nothing to find on the arms without any.
        worn.iter().any(Option::is_some).then_some((worn, up, free))
    });
    let found = body.zip(stage.head());
    let Some(((worn, up, free), head)) = found.filter(|_| on) else {
        state.rest();
        return;
    };
    // Where each button is now, the way it faces, and what it hangs from.
    let drawn = stage.waist().and_then(|(waist, nodes)| {
        let of = |side: usize| {
            let arm = waist.arms[side];
            let node = *nodes.get(arm.node)?;
            let now = stage.on_bone(node, &arm.place)?;
            let on = vr::On {
                node,
                place: arm.place,
                tips: TIPS,
            };
            let out = now.rotation * Vec3::Z;
            Some((vr::HoloAt::On(on), now.translation, out))
        };
        Some([of(0)?, of(1)?])
    });
    let places = drawn.unwrap_or_else(|| {
        [0, 1].map(|side| {
            let at = zone_at(waist::arm_from_head(side), head.at, head.ahead);
            let near = vr::Near { node: None, at };
            (vr::HoloAt::Near(near), at, head.ahead)
        })
    });
    // Each hand, and its points: the controller's middle, palm, fingers.
    let mut hands = [None; 2];
    for (place, tracked, right) in &grips {
        let mirror = Vec3::new(if right { 1.0 } else { -1.0 }, 1.0, 1.0);
        let points = [Vec3::ZERO, PALM, FINGERS].map(|at| place.transform_point(at * mirror));
        hands[usize::from(!right)] = tracked.0.then_some(points);
    }
    if let Some((hand, left)) = state.again {
        state.again = (left > dt).then_some((hand, left - dt));
        if state.again.is_none() {
            stage.buzz(hand, 0.6, 0.06);
        }
    }
    state.hums_in -= dt;
    let scheme = stage.scheme();
    let ring = (state.art)
        .get_or_insert_with(|| stage.images.add(shape(circle)))
        .clone();
    let mut comes = false;
    for side in 0..2 {
        state.flash[side] = (state.flash[side] - dt).max(0.0);
        state.refused[side] = (state.refused[side] - dt).max(0.0);
        let (hangs, at, out) = places[side];
        // The other hand's.
        let hand = 1 - side;
        let points = hands[hand].map(|points| points.map(|point| point - at));
        let nearest = points.and_then(|points| {
            (points.into_iter()).min_by(|a, b| a.length().total_cmp(&b.length()))
        });
        let Some(shield) = &worn[side] else {
            state.press[side] = Press::default();
            continue;
        };
        let away = nearest.map_or(f32::MAX, Vec3::length);
        let armed = (stage.held.as_ref()).is_some_and(|held| held.hands[hand].is_some());
        comes |= away < if armed { ZONE_M } else { STILL_M };
        let trigger = [vr::Control::RightTrigger, vr::Control::LeftTrigger][hand];
        let trigger = (controls.pressed(trigger), controls.held(trigger));
        if away < ZONE_M && !trigger.1 && state.hums_in <= 0.0 {
            state.hums_in = draw_zones::RUMBLE_EVERY_S;
            let strong = 0.08 + 0.2 * (1.0 - away / ZONE_M);
            stage.haptics.0.push(draw_zones::hover(hand, strong));
        }
        let was = state.press[side].pulled;
        let pushed = points.zip(nearest).is_some_and(|(points, nearest)| {
            let touch = Touch {
                hand: points[0],
                nearest,
                out,
                trigger,
            };
            state.press[side].step(&touch, dt)
        });
        if points.is_none() {
            state.press[side].ways = None;
        }
        let named = ["right", "left"][side];
        if !was && state.press[side].pulled {
            info!(target: "vr", "vr: hand {hand}'s trigger {away:.2} m from the {named} arm's shield");
            stage.buzz(hand, 0.35, 0.03);
        }
        if pushed {
            let done = free && shield.uses > 0;
            info!(
                target: "vr",
                "vr: the {named} arm's shield pushed: {} ({}), uses {}, one up: {up:?}, done: {done}",
                shield.row,
                shield.template,
                shield.uses,
            );
            if done {
                if let Some(outgoing) = outgoing.as_mut() {
                    outgoing.0.push(Action::PickItem { row: shield.row });
                }
                using.press(Shelf::Shield, PICK_S);
                state.flash[side] = FLASH_S;
                stage.buzz(hand, 1.0, 0.09);
            } else {
                state.refused[side] = REFUSED_S;
                state.again = Some((hand, AGAIN_S));
                stage.buzz(hand, 0.6, 0.06);
            }
        }
        // The circle.
        let from = if armed { SHOWS_ARMED_M } else { SHOWS_M };
        let looked = if armed {
            0.0
        } else {
            looked_at(at, out, &head)
        };
        let shown = between(from, away)
            .max(looked)
            .max(state.flash[side] / FLASH_S)
            .max(state.refused[side] / REFUSED_S);
        let Some(scheme) = scheme.filter(|_| shown > 0.01) else {
            continue;
        };
        let assets = stage.ui.as_deref_mut().and_then(|ui| ui.assets.as_mut());
        let icon = assets.and_then(|assets| {
            let name = crate::hud::item_icon(assets, [shield.template.as_str()])?;
            Some(pictures.icon(&name, (assets, &mut stage.images)))
        });
        let sunk = state.press[side].sunk;
        let lit = up == Some(shield.row);
        let bright = if lit {
            1.0
        } else {
            sunk.max(state.flash[side] / FLASH_S)
        };
        let red = (state.refused[side] / REFUSED_S * 2.0).min(1.0);
        let color = scheme.base.lerp(scheme.lit, bright).lerp(RED, red);
        let size = 1.0 - SHRINKS * sunk;
        let quad = |image: &Handle<Image>, side: f32, before: f32| vr::Holo {
            image: image.clone(),
            color: tinted(color, shown),
            at: hangs,
            place: Transform::from_xyz(0.0, 0.0, before - SINKS_M * sunk),
            size: Vec2::splat(side * size),
        };
        holograms.words.push(quad(&ring, CIRCLE_M, 0.0));
        if let Some(icon) = icon {
            holograms.words.push(quad(&icon, ICON_M, 0.002));
        }
    }
    let wanted = if comes { 1.0 } else { 0.0 };
    state.still += (wanted - state.still) * (1.0 - (-STILLS * dt).exp());
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f32 = 1.0 / 72.0;

    /// The hand along `way` (from the circle's middle, which faces +Z, each
    /// for a frame), its trigger pulled at the `n`th: how often it pushed.
    fn pushes(way: &[Vec3], n: usize) -> usize {
        let mut press = Press::default();
        (way.iter().enumerate())
            .filter(|(at, hand)| {
                let touch = Touch {
                    hand: **hand,
                    nearest: **hand,
                    out: Vec3::Z,
                    trigger: (*at == n, *at >= n),
                };
                press.step(&touch, DT)
            })
            .count()
    }

    #[test]
    fn a_shield_is_pushed_by_the_trigger_and_a_motion_on() {
        let line = |from: Vec3, step: Vec3| -> Vec<Vec3> {
            (0..20).map(|n| from + step * n as f32).collect()
        };
        let high = Vec3::Z * 0.1;
        let into = line(high, Vec3::NEG_Z * 0.005);
        assert_eq!(pushes(&into, 0), 1, "to it, once");
        assert_eq!(pushes(&into, 99), 0, "without the trigger");
        assert_eq!(
            pushes(&line(Vec3::ZERO, Vec3::NEG_Z * 0.005), 0),
            1,
            "through it"
        );
        assert_eq!(pushes(&line(high, Vec3::ZERO), 0), 0, "held still");
        assert_eq!(pushes(&line(high, Vec3::Z * 0.005), 0), 0, "away");
        assert_eq!(
            pushes(&line(Vec3::X * 0.1, Vec3::NEG_X * 0.005), 0),
            1,
            "from its side"
        );
        assert_eq!(
            pushes(&line(Vec3::Z * 0.3, Vec3::NEG_Z * 0.01), 0),
            0,
            "pulled too far off"
        );
        // Out a little first, then in.
        let mut back = line(high, Vec3::Z * 0.002);
        back.extend(line(Vec3::Z * 0.138, Vec3::NEG_Z * 0.004));
        assert_eq!(pushes(&back, 0), 1);
    }

    #[test]
    fn a_button_comes_back_out_and_the_trigger_is_its_until_let_go() {
        let mut press = Press::default();
        let touch = |z: f32, trigger| Touch {
            hand: Vec3::Z * z,
            nearest: Vec3::Z * z,
            out: Vec3::Z,
            trigger,
        };
        press.step(&touch(0.1, (true, true)), DT);
        press.step(&touch(0.05, (false, true)), DT);
        assert!(press.sunk >= 1.0 && press.pulled);
        press.step(&touch(0.5, (false, true)), DT);
        assert!(press.pulled, "gone off with it held");
        for _ in 0..40 {
            press.step(&touch(0.1, (false, false)), DT);
        }
        assert!(press.sunk < 0.01 && !press.done && !press.pulled);
    }

    #[test]
    fn a_button_shows_as_it_is_looked_at() {
        let at = Vec3::new(-0.2, 1.35, 0.02);
        let eyes = Vec3::new(0.0, 1.65, -0.08);
        let head = |look: Vec3| super::super::belt::Head {
            at: eyes,
            ahead: Vec3::NEG_Z,
            look: look.normalize(),
        };
        // Raised ahead, its upper side up.
        assert!(looked_at(at, Vec3::Y, &head(at - eyes)) > 0.7);
        assert!(looked_at(at, Vec3::Y, &head(Vec3::NEG_Z)) < 0.01, "ahead");
        assert!(looked_at(at, Vec3::NEG_Y, &head(at - eyes)) < 0.01, "away");
    }

    /// Each system's parameters go together (none asks for one thing twice).
    #[test]
    fn the_belts_and_the_shoulders_systems_can_run() {
        use super::super::{belt, commlink, draw_each, draw_zones};
        let mut world = World::new();
        IntoSystem::into_system(shoulders).initialize(&mut world);
        IntoSystem::into_system(belt::belt).initialize(&mut world);
        IntoSystem::into_system(belt::press_items).initialize(&mut world);
        IntoSystem::into_system(commlink::commlink).initialize(&mut world);
        IntoSystem::into_system(draw_each::draw_each).initialize(&mut world);
        IntoSystem::into_system(draw_zones::draw_zones).initialize(&mut world);
    }
}
