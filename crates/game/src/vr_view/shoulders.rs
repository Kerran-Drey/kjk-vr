//! The shield buttons (`shield_buttons` in `vr.ini`): a hologram button on
//! each of the drawn body's shoulders whose arm wears an energy shield, in
//! first person. The other hand's finger pushes it, and that shield is
//! activated.
//!
//! - It looks as the Commlink's buttons do, in their colour, with the
//!   shield's own icon: faint until looked at, or until the finger comes
//!   near.
//! - A shoulder is at the edge of what a headset shows, so the button is
//!   also found by feel: the finger's controller hums near it, and clicks
//!   as it is pushed.
//! - While a shield is up, its button is lit, and no other can be put up
//!   (KOTOR's rule): a push flashes red and rumbles twice, as the
//!   Commlink's refusals do.
//! - The torso does not turn with the head while a finger comes to a
//!   shoulder (`Shoulders::still`), or the shoulder looked at would turn
//!   away from it.

use bevy::prelude::*;
use sim::action::Action;
use sim::combat::items::Shelf;
use sim::inventory::slots;

use super::belt::{AGAIN_S, ItemUse, Pictures, REFUSED_S, Stage};
use super::commlink::{Commlink, RED, between, tinted};
use super::draw_zones::{self, zone_at};
use super::waist;

/// The buttons' side (metres).
const SIDE_M: f32 = 0.05;
/// A push: the finger from farther than the first (metres) to nearer than
/// the second.
const FROM_M: f32 = 0.075;
const PUSHED_M: f32 = 0.038;
/// A hand faster than this (metres a second) only passes.
const PASSES: f32 = 2.0;
/// The finger's controller hums within this (metres), and the button shows.
const NEAR_M: f32 = 0.14;
/// The torso stays with the finger this near (metres), and how fast it is
/// let go (a share a second).
const STILL_M: f32 = 0.35;
const STILLS: f32 = 8.0;
/// The head's look to the button, as a cosine: none, and all of it shown.
const LOOKED: [f32; 2] = [0.45, 0.75];
/// The shield picked is there after this (seconds).
const PICK_S: f32 = 0.15;
const FLASH_S: f32 = 0.3;
/// The finger's tip before the aim pose (metres), open and round a weapon.
const TIP_M: [f32; 2] = [0.07, 0.03];

#[derive(Resource, Default)]
pub(super) struct Shoulders {
    /// How far the torso holds still for a finger (0 to 1).
    pub still: f32,
    ready: [bool; 2],
    refused: [f32; 2],
    flash: [f32; 2],
    /// A refusal's second rumble: the hand's, and in how long (seconds).
    again: Option<(usize, f32)>,
    hums_in: f32,
    was: [Option<Vec3>; 2],
}

/// A finger `away` from a button (metres): whether it pushes it now, once
/// for each time it comes.
fn pushes(ready: &mut bool, away: f32) -> bool {
    if away > FROM_M {
        *ready = true;
    }
    let pushed = *ready && away < PUSHED_M;
    if pushed {
        *ready = false;
    }
    pushed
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

/// The shoulders' buttons each frame.
#[allow(clippy::type_complexity)]
pub(super) fn shoulders(
    mut stage: Stage,
    aims: Query<
        (&Transform, &vr::Tracked, Has<vr::RightAim>),
        Or<(With<vr::RightAim>, With<vr::LeftAim>)>,
    >,
    (mut state, mut link, mut holograms, mut pictures): (
        ResMut<Shoulders>,
        ResMut<Commlink>,
        ResMut<vr::VrHolograms>,
        ResMut<Pictures>,
    ),
    (mut using, mut outgoing): (ResMut<ItemUse>, Option<ResMut<crate::loot::Outgoing>>),
) {
    let state = &mut *state;
    let dt = stage.time.delta_secs();
    let settings = *stage.settings;
    if !holograms.shoulders.is_empty() {
        holograms.shoulders.clear();
    }
    let on = settings.shield_buttons >= 0.5
        && stage.through_eyes()
        && !stage.busy()
        && !stage.two_handed.0;
    let body = stage.body().and_then(|(snapshot, who, fighter)| {
        let level = &stage.swap.as_ref()?.level;
        let up = fighter.pack.shield.map(|shield| shield.row);
        let free = up.is_none() && fighter.pack.using.is_none();
        Some((worn(&snapshot.goods, level, who.0), up, free))
    });
    let found = body.zip(stage.head()).zip(stage.scheme());
    let Some((((worn, up, free), head), scheme)) = found.filter(|_| on) else {
        *state = Shoulders::default();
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
    // Each hand's finger: the drawn right one's end where it is known.
    let mut tips = [None; 2];
    for (aim, tracked, right) in &aims {
        let n = usize::from(!right);
        let holds = stage
            .held
            .as_ref()
            .is_some_and(|held| held.hands[n].is_some());
        let tip = aim.transform_point(Vec3::NEG_Z * TIP_M[usize::from(holds)]);
        tips[n] = tracked.0.then_some(match link.tip {
            Some(tip) if right => tip,
            _ => tip,
        });
    }
    let speeds: [f32; 2] = std::array::from_fn(|n| {
        let was = std::mem::replace(&mut state.was[n], tips[n]);
        (was.zip(tips[n])).map_or(0.0, |(was, tip)| was.distance(tip) / dt.max(1e-3))
    });
    if let Some((hand, left)) = state.again {
        state.again = (left > dt).then_some((hand, left - dt));
        if state.again.is_none() {
            stage.buzz(hand, 0.6, 0.06);
        }
    }
    state.hums_in -= dt;
    let mut comes = false;
    let mut quads = Vec::new();
    for side in 0..2 {
        state.refused[side] = (state.refused[side] - dt).max(0.0);
        state.flash[side] = (state.flash[side] - dt).max(0.0);
        let Some(shield) = &worn[side] else {
            state.ready[side] = false;
            continue;
        };
        let (near, at) = places[side];
        // The other hand's.
        let hand = 1 - side;
        let away = tips[hand].map_or(f32::MAX, |tip| tip.distance(at));
        comes |= away < STILL_M;
        if hand == 0 && away < STILL_M {
            link.asked = true;
        }
        if away < NEAR_M && state.hums_in <= 0.0 {
            state.hums_in = draw_zones::RUMBLE_EVERY_S;
            let strong = 0.08 + 0.2 * (1.0 - away / NEAR_M);
            let hum = draw_zones::hover(hand, strong);
            stage.haptics.0.push(hum);
        }
        if speeds[hand] < PASSES && pushes(&mut state.ready[side], away) {
            let done = free && shield.uses > 0;
            info!(
                target: "vr",
                "vr: the {} shoulder pushed: shield {} ({}), done: {done}",
                ["right", "left"][side],
                shield.row,
                shield.template,
            );
            if done {
                if let Some(outgoing) = outgoing.as_mut() {
                    outgoing.0.push(Action::PickItem { row: shield.row });
                }
                using.press(Shelf::Shield, PICK_S);
                state.flash[side] = FLASH_S;
                stage.buzz(hand, 0.8, 0.06);
            } else {
                state.refused[side] = REFUSED_S;
                state.again = Some((hand, AGAIN_S));
                stage.buzz(hand, 0.6, 0.06);
            }
        }
        let looked = head.looks.dot((at - head.at).normalize_or_zero());
        let shown = between(LOOKED, looked).max(1.0 - between([NEAR_M, STILL_M], away));
        let lit = up == Some(shield.row);
        let flash = state.flash[side] / FLASH_S;
        let refused = state.refused[side] / REFUSED_S;
        let glow = flash.max(if lit { 0.85 } else { 0.0 });
        let color = scheme.base.lerp(scheme.lit, glow).lerp(RED, refused);
        let alpha = settings.commlink_rest.lerp(settings.commlink_solid, shown);
        let alpha = alpha.max(if lit { 0.3 } else { 0.0 });
        let alpha = alpha + (1.0 - alpha) * flash.max(refused) * 0.8;
        if let Some(ui) = stage.ui.as_deref_mut()
            && let Some(assets) = ui.assets.as_mut()
        {
            let icon = crate::hud::item_icon(assets, [shield.template.as_str()]);
            let icon = icon.unwrap_or_default();
            let with = (assets, &mut *stage.images);
            let color = tinted(color, alpha);
            quads.extend(pictures.button(&icon, near, SIDE_M, color, with));
        }
    }
    let wanted = if comes { 1.0 } else { 0.0 };
    state.still += (wanted - state.still) * (1.0 - (-STILLS * dt).exp());
    if !quads.is_empty() {
        holograms.shoulders = quads;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_push_on_a_shoulder_counts_once_each_time_the_finger_comes() {
        let count = |way: &[f32]| {
            let mut ready = false;
            way.iter().filter(|away| pushes(&mut ready, **away)).count()
        };
        assert_eq!(count(&[0.3, 0.1, 0.05, 0.03, 0.02, 0.04, 0.03]), 1);
        assert_eq!(count(&[0.3, 0.03, 0.09, 0.03]), 2);
        assert_eq!(count(&[0.02, 0.03, 0.05]), 0, "there from the start");
        assert_eq!(count(&[0.3, 0.06, 0.3]), 0, "past it");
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
