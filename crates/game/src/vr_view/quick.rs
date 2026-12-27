//! The quick wheel: the action bar's first four slots float round the left
//! hand while its grip and trigger are held (`scheme::Does::QuickWheel`).
//!
//! - It opens where the hand is then and stays there: the hand moves onto one
//!   of the four. They stand as in the HUD's cross (slot 1 below, 2 right,
//!   3 left, 4 above), across the line from the hand to the eyes.
//! - The one under the hand grows and says its name, and the hand feels it.
//!   Let go there, it is the active slot (`scheme::Scheme::slot`), which the
//!   left trigger uses; let go anywhere else, nothing changes.
//! - The active one has a bright rim, one that cannot be used now is faint,
//!   an empty slot is an empty rim.

use bevy::prelude::*;

use super::belt::{LINE_M, PALM, Pictures, Stage};
use super::commlink::{Label, shape, tinted};
use super::shoulders::circle;
use crate::hud_api::QuickStock;
use crate::settings::PAD_BAR;

/// How far each is from the middle, and how near one the hand must be
/// (metres). Towards the eyes and away counts half.
const AROUND_M: f32 = 0.15;
const ON_IT_M: f32 = 0.08;
/// How large each is with its rim (metres), its icon, and the hand's one.
const RIM_M: f32 = 0.085;
const ICON_M: f32 = 0.055;
const GROWS: f32 = 1.35;
/// How long they take to spread out (seconds), how fast one grows (a share a
/// second).
const OPENS_S: f32 = 0.12;
const FOLLOWS: f32 = 18.0;
/// How clear one that cannot be used now is, an empty slot, the middle.
const FAINT: f32 = 0.35;
const EMPTY: f32 = 0.18;

/// Each slot's way from the middle (right, up), as in the HUD's cross.
const WAYS: [Vec2; PAD_BAR] = [Vec2::NEG_Y, Vec2::X, Vec2::NEG_X, Vec2::Y];

/// Where the wheel stands (the play space).
#[derive(Debug, Clone, Copy, PartialEq)]
struct Place {
    middle: Vec3,
    right: Vec3,
    up: Vec3,
}

impl Place {
    /// Round a hand at `hand`, seen from a head at `head` whose level way is
    /// `ahead`.
    fn round(hand: Vec3, head: Vec3, ahead: Vec3) -> Place {
        let to_head = (head - hand).normalize_or(-ahead);
        // Its top: up, or ahead for a hand looked down at.
        let top = Vec3::Y * (1.0 - to_head.y.abs()) + ahead * to_head.y;
        let right = top.cross(to_head).normalize_or(ahead.cross(Vec3::Y));
        Place {
            middle: hand,
            right,
            up: to_head.cross(right),
        }
    }

    fn of(&self, slot: usize, open: f32) -> Vec3 {
        let way = WAYS[slot] * AROUND_M * open;
        self.middle + self.right * way.x + self.up * way.y
    }

    /// The slot under a hand at `hand`.
    fn under(&self, hand: Vec3) -> Option<usize> {
        let out = self.right.cross(self.up);
        let far = |slot: usize| {
            let off = hand - self.of(slot, 1.0);
            let deep = off.dot(out);
            (off - out * deep).length().hypot(deep / 2.0)
        };
        (0..PAD_BAR)
            .map(|slot| (slot, far(slot)))
            .filter(|(_, far)| *far <= ON_IT_M)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(slot, _)| slot)
    }
}

#[derive(Resource, Default)]
pub(super) struct Quick {
    /// Its buttons are held, and the active slot (`play_scheme`).
    pub asked: bool,
    pub slot: Option<usize>,
    /// The slot chosen, for `play_scheme` to take.
    pub picked: Option<usize>,
    place: Option<Place>,
    opened: f32,
    over: Option<usize>,
    grown: [f32; PAD_BAR],
    /// The words shown, and their picture.
    words: Option<(Vec<u8>, Label)>,
    rim: Option<Handle<Image>>,
}

impl Quick {
    pub(super) fn open(&self) -> bool {
        self.place.is_some()
    }

    fn close(&mut self) {
        self.place = None;
        self.opened = 0.0;
        self.over = None;
        self.grown = [0.0; PAD_BAR];
    }
}

/// The quick wheel each frame, after the scheme read its buttons.
pub(super) fn quick(
    mut stage: Stage,
    grips: Query<(&Transform, &vr::Tracked), With<vr::LeftGrip>>,
    (mut quick, mut stock): (ResMut<Quick>, ResMut<QuickStock>),
    (mut holograms, mut pictures): (ResMut<vr::VrHolograms>, ResMut<Pictures>),
) {
    let quick = &mut *quick;
    let dt = stage.time.delta_secs();
    let may = !stage.busy() && stage.body().is_some();
    let head = stage.head().filter(|_| may);
    if !(quick.asked && may) {
        // Let go: the one under the hand, but not where a menu closed it.
        if let Some(slot) = quick.over.filter(|_| may) {
            info!(target: "vr", "vr: quick wheel: slot {} selected", slot + 1);
            quick.picked = Some(slot);
            stage.buzz(1, 0.8, 0.06);
        }
        if quick.open() || stock.wanted {
            quick.close();
            *stock = QuickStock::default();
        }
        return;
    }
    if !stock.wanted {
        stock.wanted = true;
    }
    let Some(head) = head else { return };
    let palm = PALM * Vec3::new(-1.0, 1.0, 1.0);
    let hand = (grips.iter())
        .find(|(_, tracked)| tracked.0)
        .map(|(grip, _)| grip.transform_point(palm));
    let Some(place) = quick
        .place
        .or_else(|| Some(Place::round(hand?, head.at, head.ahead)))
    else {
        return;
    };
    if quick.place.is_none() {
        quick.place = Some(place);
        stage.buzz(1, 0.4, 0.03);
    }
    quick.opened = (quick.opened + dt / OPENS_S).min(1.0);
    let over = hand
        .and_then(|hand| place.under(hand))
        .filter(|slot| stock.items[*slot].is_some());
    if over != quick.over {
        quick.over = over;
        if over.is_some() {
            stage.buzz(1, 0.45, 0.025);
        }
    }
    for (slot, grown) in quick.grown.iter_mut().enumerate() {
        let wanted = if over == Some(slot) { 1.0 } else { 0.0 };
        *grown += (wanted - *grown) * (1.0 - (-FOLLOWS * dt).exp());
    }

    // What is shown.
    let Some(scheme) = stage.scheme() else { return };
    let rim = (quick.rim)
        .get_or_insert_with(|| stage.images.add(shape(circle)))
        .clone();
    let Some(assets) = stage.ui.as_deref_mut().and_then(|ui| ui.assets.as_mut()) else {
        return;
    };
    let images = &mut *stage.images;
    let ring = |at: vr::Near, side: f32, color| vr::Holo {
        image: rim.clone(),
        color,
        at: vr::HoloAt::Near(at),
        place: Transform::IDENTITY,
        size: Vec2::splat(side),
    };
    let near = |at: Vec3| vr::Near { node: None, at };
    let middle = near(place.middle);
    let mut quads = vec![ring(middle, RIM_M * 0.4, tinted(scheme.base, EMPTY))];
    for (slot, item) in stock.items.iter().enumerate() {
        let at = near(place.of(slot, quick.opened));
        let Some(item) = item else {
            quads.push(ring(at, RIM_M * 0.8, tinted(scheme.base, EMPTY)));
            continue;
        };
        let grown = quick.grown[slot];
        let size = 1.0 + (GROWS - 1.0) * grown;
        let solid = if item.ready { 1.0 } else { FAINT };
        let color = tinted(scheme.base.lerp(scheme.lit, grown), solid);
        let active = quick.slot == Some(slot);
        let edge = if active { scheme.lit } else { scheme.base };
        let edge = tinted(edge, if active { 1.0 } else { solid * 0.6 });
        quads.push(ring(at, RIM_M * size, edge));
        if item.icon.is_empty() {
            continue;
        }
        let icon = pictures.icon(&item.icon, (assets, images));
        quads.push(vr::Holo {
            image: icon,
            color,
            at: vr::HoloAt::Near(at),
            place: Transform::from_xyz(0.0, 0.0, 0.002),
            size: Vec2::splat(ICON_M * size),
        });
    }
    // The name of the one under the hand, over it.
    let named = over.and_then(|slot| Some((slot, stock.items[slot].as_ref()?.name.clone())));
    if let Some((slot, name)) = named {
        if quick.words.as_ref().is_none_or(|(words, _)| *words != name) {
            quick.words = Label::of(&name, assets, images).map(|label| (name, label));
        }
        if let Some((_, label)) = &quick.words {
            let up = RIM_M * GROWS / 2.0 + 0.004 + label.tall(LINE_M) / 2.0;
            let at = vr::HoloAt::Near(near(place.of(slot, 1.0)));
            quads.extend(label.panel(at, Vec3::new(0.0, up, 0.006), LINE_M, scheme, 0.95));
        }
    }
    holograms.words.extend(quads);
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEAD: Vec3 = Vec3::new(0.0, 1.65, 0.0);

    #[test]
    fn the_four_stand_as_in_the_huds_cross_before_the_eyes() {
        for hand in [
            Vec3::new(-0.1, 1.4, -0.4),
            Vec3::new(-0.25, 0.9, -0.1),
            Vec3::new(0.0, 1.0, 0.0),
        ] {
            let place = Place::round(hand, HEAD, Vec3::NEG_Z);
            let to_head = (HEAD - hand).normalize();
            assert!(place.right.x > 0.6, "{place:?}");
            assert!(place.up.y > 0.3 || place.up.z < -0.6, "{place:?}");
            for slot in 0..PAD_BAR {
                let at = place.of(slot, 1.0);
                assert!((at.distance(hand) - AROUND_M).abs() < 1e-4);
                assert!((at - hand).dot(to_head).abs() < 1e-4);
                assert_eq!(place.under(at), Some(slot));
            }
            assert_eq!(place.under(hand), None, "where it opened, none");
        }
    }

    #[test]
    fn a_hand_reaches_one_a_little_nearer_or_farther_too() {
        let hand = Vec3::new(0.0, 1.4, -0.4);
        let place = Place::round(hand, HEAD, Vec3::NEG_Z);
        let out = place.right.cross(place.up);
        let right = place.of(1, 1.0);
        assert_eq!(place.under(right + out * 0.1), Some(1));
        assert_eq!(place.under(right - out * 0.1), Some(1));
        assert_eq!(place.under(right + out * 0.3), None);
        // Half way there, and between two: none.
        assert_eq!(place.under(hand.lerp(right, 0.4)), None);
        assert_eq!(
            place.under(hand + (right - hand + place.up * AROUND_M)),
            None
        );
    }

    #[test]
    fn its_system_can_run() {
        let mut world = World::new();
        IntoSystem::into_system(quick).initialize(&mut world);
    }
}
