//! The shields on the shoulders (`shield_buttons` in `vr.ini`): the other
//! hand before a shoulder of the drawn body, its grip held, pushes a button
//! there that activates the energy shield worn on that arm, in first person.
//!
//! - The button is a hologram's circle, shown only as that hand comes near,
//!   and over everything, so the hand does not hide it. It sinks as it is
//!   pushed (`Press`): by the hand going on in, or by its staying there. A
//!   real shoulder may well stop a hand before it is all the way in.
//! - The hand's controller hums near it. An arm without an energy shield has
//!   an empty, dimmer circle, while the other arm has one: a push on it, and
//!   any while a shield is up (KOTOR's rule), is refused in red with two
//!   rumbles, as the Commlink's are.
//! - The torso does not turn with the head while a hand comes to a shoulder
//!   (`Shoulders::still`), or it would turn away from it.

use bevy::prelude::*;
use sim::action::Action;
use sim::combat::items::Shelf;
use sim::inventory::slots;

use super::belt::{AGAIN_S, ItemUse, PALM, REFUSED_S, Stage};
use super::commlink::{RED, between, edge, shape, tinted};
use super::draw_zones::{self, zone_at};
use super::waist;

/// A hand's palm this near a button's middle (metres) may push it, and lets
/// go of it this much farther off.
const ZONE_M: f32 = 0.15;
const LEAVES_M: f32 = 0.05;
/// All the way in: so far on (metres) from where the grip was pressed, or
/// held there so long (seconds).
const PUSH_M: f32 = 0.035;
const HOLD_S: f32 = 0.35;
/// How fast a button comes back out (a share a second).
const RISES: f32 = 14.0;
/// A hand faster than this (metres a second) only passes.
const PASSES: f32 = 1.2;
/// The circle shows from the first of these on (metres), all from the
/// second; a hand with a weapon in it brings it only from `ZONE_M`.
const SHOWS_M: [f32; 2] = [0.32, 0.18];
/// The hand's controller hums within this (metres).
const NEAR_M: f32 = 0.2;
/// The torso stays with the hand this near (metres), and how fast it is
/// let go (a share a second).
const STILL_M: f32 = 0.4;
const STILLS: f32 = 8.0;
/// The circle across, and the shield's sign in it (metres); how much
/// smaller both are pushed in, and how far they go in (metres).
const CIRCLE_M: f32 = 0.13;
const SIGN_M: f32 = 0.07;
const SHRINKS: f32 = 0.28;
const SINKS_M: f32 = 0.03;
/// An empty circle's clearness, times the others'.
const EMPTY: f32 = 0.45;
/// How long a shield's start flashes (seconds).
const FLASH_S: f32 = 0.35;
/// The shield picked is there after this (seconds).
const PICK_S: f32 = 0.15;

/// One shoulder's button.
#[derive(Debug, Default, Clone, Copy)]
struct Press {
    /// The grip holds it: how far off the hand was as the grip was pressed
    /// there (none of a grip brought along), and for how long.
    held: Option<(Option<f32>, f32)>,
    /// Pushed since the grip was pressed.
    done: bool,
    /// How far in it is (0 to 1).
    sunk: f32,
}

impl Press {
    /// The hand `away` (metres) at `speed`, its grip (pressed now, held):
    /// whether the button is all the way in now, once for each grip.
    fn step(&mut self, away: f32, speed: f32, grip: (bool, bool), dt: f32) -> bool {
        if !grip.1 {
            self.held = None;
            self.done = false;
        } else if self.held.is_none() && away <= ZONE_M && !self.done {
            self.held = Some((grip.0.then_some(away), 0.0));
        } else if self.held.is_some() && away > ZONE_M + LEAVES_M {
            self.held = None;
        }
        let Some((from, long)) = &mut self.held else {
            self.sunk *= (-RISES * dt).exp();
            return false;
        };
        if speed < PASSES {
            *long += dt;
        }
        let pushed = from.map_or(0.0, |from| (from - away) / PUSH_M);
        self.sunk = self.sunk.max(pushed.max(*long / HOLD_S)).clamp(0.0, 1.0);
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
    was: [Option<Vec3>; 2],
    /// The circle's and the sign's pictures.
    art: Option<[Handle<Image>; 2]>,
}

impl Shoulders {
    /// Whether `hand`'s grip (0 right, 1 left) is a button's: the right
    /// hand's at the left shoulder, the left one's at the right.
    pub(super) fn takes(&self, hand: usize) -> bool {
        self.press[1 - hand].held.is_some()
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
fn circle(x: f32, y: f32) -> f32 {
    let from = x.hypot(y);
    let line = |at: f32, wide: f32| edge(wide - (from - at).abs());
    let pane = edge(0.9 - from) * (0.05 + 0.16 * from * from);
    line(0.88, 0.045).max(line(0.72, 0.012) * 0.6).max(pane)
}

/// A shield's sign: its outline round a fainter field.
fn sign(x: f32, y: f32) -> f32 {
    // Its half width at each height: straight sides, then in to a point.
    let half = if y > 0.05 {
        0.62
    } else {
        0.62 * (1.0 - ((0.05 - y) / 0.85).clamp(0.0, 1.0).powi(2))
    };
    let inside = (half - x.abs()).min(0.72 - y).min(y + 0.8);
    edge(inside) * 0.3 + edge(0.055 - (inside - 0.055).abs()) * 0.7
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

/// The shoulders' buttons each frame, before the weapons' zones and the
/// control scheme read the grips.
#[allow(clippy::type_complexity)]
pub(super) fn shoulders(
    mut stage: Stage,
    controls: Res<vr::VrControls>,
    grips: Query<
        (&Transform, &vr::Tracked, Has<vr::RightGrip>),
        Or<(With<vr::RightGrip>, With<vr::LeftGrip>)>,
    >,
    (mut state, mut holograms): (ResMut<Shoulders>, ResMut<vr::VrHolograms>),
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
        // Nothing to find at the shoulders without any.
        worn.iter().any(Option::is_some).then_some((worn, up, free))
    });
    let found = body.zip(stage.head());
    let Some(((worn, up, free), head)) = found.filter(|_| on) else {
        state.rest();
        return;
    };
    // Where each button is now, and what it hangs from.
    let drawn = stage.waist().and_then(|(waist, nodes)| {
        let node = *nodes.get(waist.upper)?;
        let [right, left] = waist.shoulders.map(|at| {
            let now = stage.on_bone(node, &Transform::from_translation(at))?;
            let near = vr::Near {
                node: Some(node),
                at,
            };
            Some((near, now.translation))
        });
        Some([right?, left?])
    });
    let places = drawn.unwrap_or_else(|| {
        [0, 1].map(|side| {
            let at = zone_at(waist::shoulder_from_head(side), head.at, head.ahead);
            (vr::Near { node: None, at }, at)
        })
    });
    // Each hand's palm.
    let mut palms = [None; 2];
    for (place, tracked, right) in &grips {
        let palm = PALM * Vec3::new(if right { 1.0 } else { -1.0 }, 1.0, 1.0);
        palms[usize::from(!right)] = tracked.0.then(|| place.transform_point(palm));
    }
    let speeds: [f32; 2] = std::array::from_fn(|n| {
        let was = std::mem::replace(&mut state.was[n], palms[n]);
        (was.zip(palms[n])).map_or(0.0, |(was, palm)| was.distance(palm) / dt.max(1e-3))
    });
    if let Some((hand, left)) = state.again {
        state.again = (left > dt).then_some((hand, left - dt));
        if state.again.is_none() {
            stage.buzz(hand, 0.6, 0.06);
        }
    }
    state.hums_in -= dt;
    let scheme = stage.scheme();
    let art = state.art.get_or_insert_with(|| {
        let images = &mut *stage.images;
        [images.add(shape(circle)), images.add(shape(sign))]
    });
    let [ring, mark] = art.clone();
    let mut comes = false;
    for side in 0..2 {
        state.flash[side] = (state.flash[side] - dt).max(0.0);
        state.refused[side] = (state.refused[side] - dt).max(0.0);
        let (near, at) = places[side];
        // The other hand's.
        let hand = 1 - side;
        let away = palms[hand].map_or(f32::MAX, |palm| palm.distance(at));
        let armed = (stage.held.as_ref()).is_some_and(|held| held.hands[hand].is_some());
        comes |= away < if armed { ZONE_M } else { STILL_M };
        let hums = !armed && away < NEAR_M && !state.press[side].done;
        if hums && state.hums_in <= 0.0 {
            state.hums_in = draw_zones::RUMBLE_EVERY_S;
            let strong = 0.08 + 0.2 * (1.0 - away / NEAR_M);
            stage.haptics.0.push(draw_zones::hover(hand, strong));
        }
        let control = [vr::Control::RightGrip, vr::Control::LeftGrip][hand];
        let grip = (controls.pressed(control), controls.held(control));
        let was = state.press[side].held.is_some();
        let pushed = state.press[side].step(away, speeds[hand], grip, dt);
        if !was && state.press[side].held.is_some() {
            info!(
                target: "vr",
                "vr: hand {hand} grips {away:.2} m from the {} shoulder's button",
                ["right", "left"][side],
            );
            stage.buzz(hand, 0.35, 0.03);
        }
        let shield = worn[side].as_ref();
        if pushed {
            let ready = shield.filter(|shield| free && shield.uses > 0);
            info!(
                target: "vr",
                "vr: the {} shoulder pushed: shield {:?}, one up: {up:?}, done: {}",
                ["right", "left"][side],
                shield.map(|shield| (shield.row, shield.uses, &shield.template)),
                ready.is_some(),
            );
            if let Some(shield) = ready {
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
        let from = if armed {
            [ZONE_M, ZONE_M - 0.05]
        } else {
            SHOWS_M
        };
        let shown = between(from, away)
            .max(state.flash[side] / FLASH_S)
            .max(state.refused[side] / REFUSED_S);
        let Some(scheme) = scheme.filter(|_| shown > 0.01) else {
            continue;
        };
        let sunk = state.press[side].sunk;
        let lit = shield.is_some_and(|shield| up == Some(shield.row));
        let bright = if lit {
            1.0
        } else {
            sunk.max(state.flash[side] / FLASH_S)
        };
        let red = (state.refused[side] / REFUSED_S * 2.0).min(1.0);
        let color = scheme.base.lerp(scheme.lit, bright).lerp(RED, red);
        let clear = shown
            * if shield.is_some() || red > 0.0 {
                1.0
            } else {
                EMPTY
            };
        let size = 1.0 - SHRINKS * sunk;
        let quad = |image: &Handle<Image>, side: f32, before: f32| vr::Holo {
            image: image.clone(),
            color: tinted(color, clear),
            at: vr::HoloAt::Near(near),
            place: Transform::from_xyz(0.0, 0.0, before - SINKS_M * sunk),
            size: Vec2::splat(side * size),
        };
        holograms.words.push(quad(&ring, CIRCLE_M, 0.0));
        if shield.is_some() {
            holograms.words.push(quad(&mark, SIGN_M, 0.002));
        }
    }
    let wanted = if comes { 1.0 } else { 0.0 };
    state.still += (wanted - state.still) * (1.0 - (-STILLS * dt).exp());
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f32 = 1.0 / 72.0;

    /// The hand along `way` (metres off, each for 1/72 s), its grip held
    /// from the `n`th on: how often the button was pushed.
    fn pushes(way: &[f32], n: usize) -> usize {
        let mut press = Press::default();
        let mut was = way[0];
        (way.iter().enumerate())
            .filter(|(at, away)| {
                let speed = (std::mem::replace(&mut was, **away) - **away).abs() / DT;
                press.step(**away, speed, (*at == n, *at >= n), DT)
            })
            .count()
    }

    #[test]
    fn a_shoulders_button_goes_in_by_a_push_or_by_staying() {
        let push = [0.12, 0.11, 0.10, 0.09, 0.08, 0.07, 0.07, 0.07];
        assert_eq!(pushes(&push, 0), 1, "pushed in");
        assert_eq!(pushes(&push, 99), 0, "without the grip");
        let stays = [0.1; 72];
        assert_eq!(pushes(&stays, 0), 1, "held there, once");
        assert_eq!(pushes(&stays[..12], 0), 0, "let go at once");
        assert_eq!(pushes(&[0.3; 72], 0), 0, "too far off");
        // Swept by with the grip held.
        let by: Vec<f32> = (0..40).map(|n| (0.5 - n as f32 * 0.025).abs()).collect();
        assert_eq!(pushes(&by, 0), 0, "past it");
    }

    #[test]
    fn a_button_comes_back_out() {
        let mut press = Press::default();
        for n in 0..40 {
            press.step(0.1, 0.0, (n == 0, true), DT);
        }
        assert!(press.sunk >= 1.0 && press.held.is_some());
        for _ in 0..40 {
            press.step(0.1, 0.0, (false, false), DT);
        }
        assert!(press.sunk < 0.01 && !press.done);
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
