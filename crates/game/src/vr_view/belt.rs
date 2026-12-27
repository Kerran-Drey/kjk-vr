//! The utility belt (`belt` in `vr.ini`): the grenades, medpacs and stims in
//! the action bar's slots 6 to 10 (`hud_api::BeltStock`) hang on the drawn
//! body's belt, in first person, one place for each slot from the left.
//!
//! - The grenade its slot uses now is its own model (`grenade_view::OnBelt`);
//!   a medpac or a stim, which have none, its icon as a button of the
//!   Commlink's looks. An empty hand over one feels it, and reads its name.
//!   Either hand works here, one at a time (`Belt::side`).
//! - That hand's grip held on it (`Reach`): pulled away once held `belt_take`
//!   seconds, it is in the hand. Moved to the side before that, the slot
//!   uses the next of its kind (to the left, the one before), as holding its
//!   key and turning the wheel does.
//! - A grenade in the hand is a readied one: that hand's trigger held a moment
//!   arms it (`gestures::Armed`), and it flies as the trigger is let go in a
//!   swing, or the grip. A medpac
//!   or a stim is used by a fast move of the hand to the body (`Jab`,
//!   `belt_jab`).
//! - The grip at the belt with one of them in the hand puts it back,
//!   and so does a weapon drawn into that hand.
//!
//! The grip on the belt is the belt's (`Belt::has_grip`): it draws no weapon
//! and shows no action bar.

use bevy::ecs::system::SystemParam;
use bevy::platform::collections::HashMap;
use bevy::prelude::*;
use sim::action::{Action, GrenadeOrder};
use sim::combat::items::{Readied, Shelf};

use super::commlink::{Label, RED, Scheme, picture, plate_image, tinted};
use super::draw_zones::{self, level_forward, zone_at};
use super::settings::VrSettings;
use super::waist::{self, PLACES, Waist};
use crate::hud_api::BeltStock;

/// The hand this near an item (metres) takes it, and this near any of the
/// belt's places puts one back.
const REACH_M: f32 = 0.09;
const BACK_M: f32 = 0.11;
/// What takes an item is the palm, not the controller's middle: this from
/// the right grip pose (its +X into the palm, its -Y to the fingers; the
/// left one's mirrored).
pub(super) const PALM: Vec3 = Vec3::new(-0.05, -0.03, 0.0);
/// The hand moved this far (metres) has a way: to the side, or off.
const WAY_M: f32 = 0.05;
/// To the side: this many times as far across as any other way.
const ACROSS: f32 = 1.5;
/// How far off (metres) an item is pulled to be taken.
const PULL_M: f32 = 0.08;

/// A jab ends this near the body's middle line (metres), and none counts
/// for this long after the item was taken (seconds).
const JAB_NEAR_M: f32 = 0.4;
const JAB_AFTER_S: f32 = 0.3;
/// The hand's speed is steadied over this long (seconds).
const STEADY_S: f32 = 0.025;
/// The body's middle line, under the eyes (metres).
const BODY_M: [f32; 2] = [0.25, 0.75];

/// How large an icon is on the belt and in the hand (metres).
const ICON_M: f32 = 0.05;
const HAND_ICON_M: f32 = 0.055;
/// How far before the palm's middle it is, to the eyes (metres), so that the
/// palm does not cut it.
const IN_HAND_M: f32 = 0.015;
/// A grenade's size on the belt, times its own (10 cm), and under the hand.
const GRENADE_SIZE: [f32; 2] = [0.75, 0.88];
/// A name's line (metres), and how long it stays over what was taken.
pub(super) const LINE_M: f32 = 0.013;
const NAMED_S: f32 = 2.0;
/// How long a refusal is red (seconds), and its second rumble after the
/// first.
pub(super) const REFUSED_S: f32 = 0.5;
pub(super) const AGAIN_S: f32 = 0.14;
/// How long a grenade just taken may need to show as readied (seconds).
const COMES_S: f32 = 1.0;
/// Each hand's grip and trigger (right, left).
pub(super) const GRIPS: [vr::Control; 2] = [vr::Control::RightGrip, vr::Control::LeftGrip];
pub(super) const TRIGGERS: [vr::Control; 2] = [vr::Control::RightTrigger, vr::Control::LeftTrigger];
/// How long an item's button is held down for the sim to see it (seconds).
const PRESS_S: f32 = 0.1;

/// The pictures the belt and the shoulders show, by name, and the plate
/// under them.
#[derive(Resource, Default)]
pub(super) struct Pictures {
    game: Option<vfs::Game>,
    plate: Handle<Image>,
    icons: HashMap<String, Handle<Image>>,
}

impl Pictures {
    /// `icon`'s picture as a hologram's.
    pub(super) fn icon(
        &mut self,
        icon: &str,
        (assets, images): (&mut ui::assets::GuiAssets, &mut Assets<Image>),
    ) -> Handle<Image> {
        if self.game != Some(assets.game) {
            self.icons.clear();
            self.plate = images.add(plate_image());
            self.game = Some(assets.game);
        }
        if let Some(shown) = self.icons.get(icon) {
            return shown.clone();
        }
        let made = picture(assets, icon).unwrap_or_else(|| {
            warn!("vr: the icon {icon} is not in the game's files");
            plate_image()
        });
        let made = images.add(made);
        self.icons.insert(icon.into(), made.clone());
        made
    }

    /// `icon`'s picture on a plate, `side` metres, at `at` facing the head,
    /// `before` it (metres).
    pub(super) fn button(
        &mut self,
        icon: &str,
        at: vr::Near,
        (side, before): (f32, f32),
        color: LinearRgba,
        (assets, images): (&mut ui::assets::GuiAssets, &mut Assets<Image>),
    ) -> [vr::Holo; 2] {
        let shown = self.icon(icon, (assets, images));
        let quad = |image: Handle<Image>, side: f32, before: f32| vr::Holo {
            image,
            color,
            at: vr::HoloAt::Near(at),
            place: Transform::from_xyz(0.0, 0.0, before),
            size: Vec2::splat(side),
        };
        [
            quad(self.plate.clone(), side, before),
            quad(shown, side * 1.1, before + 0.001),
        ]
    }
}

/// An item's button pressed for the player (`buttons::MEDPAC` and so on),
/// after `wait` seconds: a pick sent with it must be there first.
#[derive(Resource, Default, Debug)]
pub(super) struct ItemUse {
    button: u16,
    wait: f32,
    left: f32,
}

impl ItemUse {
    pub(super) fn press(&mut self, shelf: Shelf, wait: f32) {
        *self = ItemUse {
            button: shelf.button(),
            wait,
            left: PRESS_S,
        };
    }

    /// The buttons held now, `dt` seconds on.
    fn step(&mut self, dt: f32) -> u16 {
        if self.left <= 0.0 {
            return 0;
        }
        if self.wait > 0.0 {
            self.wait -= dt;
            return 0;
        }
        self.left -= dt;
        self.button
    }
}

/// Holds the item's button down, after the action bar wrote its own.
pub(super) fn press_items(
    time: Res<Time>,
    mut using: ResMut<ItemUse>,
    bar: Option<ResMut<crate::hud_api::BarUse>>,
) {
    let held = using.step(time.delta_secs());
    if let Some(mut bar) = bar.filter(|_| held != 0) {
        bar.buttons |= held;
    }
}

/// What the grip does at the belt (`Reach::step`).
#[derive(Debug, Clone, Copy, PartialEq)]
enum Act {
    /// The item is in the hand.
    Take(usize),
    /// The slot uses the next of its kind, or the one before.
    Next(usize, bool),
}

/// The grip's work at the belt.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
enum Reach {
    #[default]
    Free,
    /// Pressed on an item `held` seconds ago with the hand at `from`;
    /// `off`: the hand goes away with it.
    On {
        slot: usize,
        from: Vec3,
        held: f32,
        off: bool,
    },
    /// Done until the grip is let go.
    Done,
}

/// What `Reach::step` goes by: the item under the hand, the hand, the way
/// to its right (level), the grip (pressed now, held), and how long a take
/// needs (seconds).
struct Feel {
    over: Option<usize>,
    hand: Vec3,
    right: Vec3,
    grip: (bool, bool),
    take_s: f32,
    dt: f32,
}

impl Reach {
    fn step(&mut self, feel: &Feel, kinds: impl Fn(usize) -> usize) -> Option<Act> {
        if !feel.grip.1 {
            *self = Reach::Free;
            return None;
        }
        match *self {
            Reach::Free if feel.grip.0 => {
                *self = Reach::On {
                    slot: feel.over?,
                    from: feel.hand,
                    held: 0.0,
                    off: false,
                };
                None
            }
            Reach::On {
                slot,
                from,
                held,
                off,
            } => {
                let held = held + feel.dt;
                let moved = feel.hand - from;
                let long = held >= feel.take_s;
                let mut off = off || long;
                if !off && moved.length() >= WAY_M {
                    let across = moved.dot(feel.right);
                    let rest = (moved - feel.right * across).length();
                    if across.abs() > rest * ACROSS && kinds(slot) > 1 {
                        *self = Reach::Done;
                        return Some(Act::Next(slot, across > 0.0));
                    }
                    off = true;
                }
                if off && long && moved.length() >= PULL_M {
                    *self = Reach::Done;
                    return Some(Act::Take(slot));
                }
                *self = Reach::On {
                    slot,
                    from,
                    held,
                    off,
                };
                None
            }
            _ => None,
        }
    }
}

/// The hand's fast move to the body.
#[derive(Debug, Default, Clone, Copy)]
struct Jab {
    /// The hand from the head as last seen, and how fast it moved.
    was: Option<Vec3>,
    speed: Vec3,
}

impl Jab {
    /// The hand at `hand` from the head (so walking and leaning are none):
    /// whether it strikes the body now, at least `least` metres a second.
    fn step(&mut self, hand: Vec3, least: f32, dt: f32) -> bool {
        let was = self.was.replace(hand);
        let Some(was) = was.filter(|_| dt > 1e-4) else {
            return false;
        };
        let share = 1.0 - (-dt / STEADY_S).exp();
        self.speed = self.speed.lerp((hand - was) / dt, share);
        let near = Vec3::new(0.0, hand.y.clamp(-BODY_M[1], -BODY_M[0]), 0.0);
        let to = near - hand;
        to.length() <= JAB_NEAR_M && self.speed.dot(to.normalize_or_zero()) >= least
    }
}

#[derive(Resource, Default)]
pub(super) struct Belt {
    who: Option<sim::SimId>,
    reach: Reach,
    over: Option<usize>,
    /// The hand at work may take an item now.
    free: bool,
    /// The hand at work here (0 right, 1 left): the one over an item, at it
    /// or with one from here in it. The right one without any, which holds a
    /// grenade readied otherwise.
    pub side: usize,
    /// A grenade is in that hand (readied).
    pub grenade: bool,
    /// One was just taken and does not show as readied yet (seconds left).
    comes: f32,
    /// The medpac or stim in the hand, and for how long (seconds).
    pub holds: Option<(Shelf, f32)>,
    jab: Jab,
    refused: f32,
    again: Option<f32>,
    rumble_in: f32,
    /// A grenade is held out, its trigger held or the grenade armed,
    /// and its grip was let go: the throw, whatever the trigger does
    /// (`play_scheme`).
    pub let_go: bool,
    /// The readied grenade goes back on the belt, unarmed.
    pub stows: bool,
    gripped: [bool; 2],
    /// The grenade just taken is named for this long (seconds).
    words: Option<(Vec<u8>, Label)>,
}

impl Belt {
    /// `hand`'s grip (0 right, 1 left) is the belt's now: on an item, or
    /// until let go.
    pub(super) fn has_grip(&self, hand: usize) -> bool {
        self.side == hand && self.reach != Reach::Free
    }

    /// Nothing else at `hand`'s place is taken by its grip.
    pub(super) fn has_hand(&self, hand: usize) -> bool {
        self.side == hand && (self.has_grip(hand) || self.over.is_some())
    }

    /// The left hand holds something from here, so its grip is not the
    /// control scheme's, and with a grenade neither is its trigger.
    pub(super) fn left_full(&self) -> bool {
        self.side == 1 && (self.grenade || self.holds.is_some())
    }
}

/// What the belt and the shoulders both go by.
#[derive(SystemParam)]
pub(super) struct Stage<'w, 's> {
    pub settings: Res<'w, VrSettings>,
    presented: Option<Res<'w, crate::sim_host::PresentedSnapshot>>,
    own: Option<Res<'w, crate::sim_host::OwnSeat>>,
    pub held: Option<Res<'w, crate::play_view::OwnHeld>>,
    classic: Res<'w, super::classic::ClassicVr>,
    claim: Res<'w, vr::PointerClaim>,
    pub two_handed: Res<'w, super::hands::TwoHanded>,
    replies: Option<Res<'w, crate::dialogue_view::ReplyInput>>,
    movie: Option<Res<'w, crate::movie_view::Showing>>,
    eyes: Query<'w, 's, &'static Transform, (With<vr::XrCamera>, Without<super::VrHudCamera>)>,
    scene: Option<Res<'w, crate::scene::SceneContent>>,
    pub swap: Option<Res<'w, crate::sim_host::SceneSwap>>,
    arms: Res<'w, super::body::BodyArms>,
    places: Query<'w, 's, &'static GlobalTransform>,
    roots: Query<'w, 's, Entity, With<vr::XrTrackingRoot>>,
    waists: Local<'s, super::body::ByBody<Option<Waist>>>,
    /// Where a grenade is held in the drawn hand.
    palm: Option<Res<'w, crate::grenade_view::HeldInHand>>,
    pub ui: Option<ResMut<'w, crate::ui_view::Ui>>,
    pub images: ResMut<'w, Assets<Image>>,
    pub haptics: ResMut<'w, vr::VrHaptics>,
    pub time: Res<'w, Time>,
}

/// The player's head (the play space): its place, its level way ahead, and
/// where it looks.
#[derive(Debug, Clone, Copy)]
pub(super) struct Head {
    pub at: Vec3,
    pub ahead: Vec3,
    pub look: Vec3,
}

impl Stage<'_, '_> {
    /// Whether a menu, a conversation or a movie has the hands.
    pub(super) fn busy(&self) -> bool {
        self.claim.0
            || self.ui.as_ref().is_some_and(|ui| ui.stack.is_open())
            || self.replies.as_ref().is_some_and(|replies| replies.active)
            || self.movie.as_ref().is_some_and(|movie| movie.0)
    }

    /// Classic KOTOR combat plays.
    pub(super) fn classic(&self) -> bool {
        self.classic.on
    }

    /// Whether the player looks through the character's eyes, in a fight
    /// the hands fight.
    pub(super) fn through_eyes(&self) -> bool {
        !self.classic.on && self.held.as_ref().is_some_and(|held| held.body.is_some())
    }

    /// The own character, alive, in the world shown.
    pub(super) fn body(&self) -> Option<(&sim::Snapshot, sim::SimId, &sim::combat::Fighter)> {
        let snapshot = self.presented.as_ref()?.0.current();
        let body = snapshot.body(self.own.as_ref()?.0)?;
        let fighter = body.fighter.as_ref().filter(|fighter| fighter.alive())?;
        Some((snapshot, body.id, fighter))
    }

    pub(super) fn head(&self) -> Option<Head> {
        let count = self.eyes.iter().count();
        (count > 0).then(|| {
            let sum = |of: &dyn Fn(&Transform) -> Vec3| self.eyes.iter().map(of).sum::<Vec3>();
            Head {
                at: sum(&|eye| eye.translation) / count as f32,
                ahead: sum(&|eye| level_forward(eye.rotation)).normalize_or(Vec3::NEG_Z),
                look: sum(&|eye| eye.rotation * Vec3::NEG_Z).normalize_or(Vec3::NEG_Z),
            }
        })
    }

    /// The drawn body's waist and its bones' nodes; none without the whole
    /// body, or KOTOR's bones.
    pub(super) fn waist(&mut self) -> Option<(Waist, Vec<Entity>)> {
        if !self.arms.drawn {
            return None;
        }
        let (model, nodes) = self.held.as_ref()?.kotor.as_ref()?;
        let ir = &self.scene.as_ref()?.0.models.get(*model)?.ir;
        let waist = self.waists.of(*model, nodes, || Waist::of(ir))?.as_ref()?;
        Some((waist.clone(), nodes.clone()))
    }

    /// `place` under the bone `node`, in the play space, as last drawn.
    pub(super) fn on_bone(&self, node: Entity, place: &Transform) -> Option<Transform> {
        let root = self.places.get(self.roots.single().ok()?).ok()?;
        vr::on_bone(&root.affine(), &self.places.get(node).ok()?.affine(), place)
    }

    pub(super) fn buzz(&mut self, hand: usize, amplitude: f32, seconds: f32) {
        self.haptics.0.push(vr::Pulse {
            hand,
            amplitude,
            seconds,
        });
    }

    /// The holograms' colours, as the Commlink's.
    pub(super) fn scheme(&self) -> Option<Scheme> {
        let assets = self.ui.as_ref()?.assets.as_ref()?;
        Some(Scheme::of(self.settings.commlink_color, assets.game))
    }
}

/// The belt each frame, before the weapons' zones and the control scheme
/// read the grips.
#[allow(clippy::type_complexity)]
pub(super) fn belt(
    mut stage: Stage,
    controls: Res<vr::VrControls>,
    (stock, mut grenade, weapons_near): (
        Res<BeltStock>,
        ResMut<super::gestures::Armed>,
        Res<super::draw_each::Drawn>,
    ),
    grips: Query<
        (Entity, &Transform, &vr::Tracked, Has<vr::RightGrip>),
        Or<(With<vr::RightGrip>, With<vr::LeftGrip>)>,
    >,
    (mut belt, mut on_belt, mut holograms, mut pictures): (
        ResMut<Belt>,
        ResMut<crate::grenade_view::OnBelt>,
        ResMut<vr::VrHolograms>,
        ResMut<Pictures>,
    ),
    (mut using, mut outgoing): (ResMut<ItemUse>, Option<ResMut<crate::loot::Outgoing>>),
) {
    let belt = &mut *belt;
    let dt = stage.time.delta_secs();
    let settings = *stage.settings;
    if !holograms.belt.is_empty() || !holograms.words.is_empty() {
        holograms.belt.clear();
        holograms.words.clear();
    }
    let on = settings.belt >= 0.5 && stage.through_eyes();
    let body = stage.body().map(|(_, who, fighter)| {
        let pack = &fighter.pack;
        let readied = pack.readied == Readied::On;
        // What a medpac or a stim must wait for.
        (who, readied, [pack.using.is_some(), pack.stim.is_some()])
    });
    let found = body.zip(stage.head()).filter(|_| on);
    let Some(((who, readied, [using_one, stim]), head)) = found else {
        if !stage.busy() {
            belt.holds = None;
        }
        belt.reach = Reach::Free;
        belt.over = None;
        belt.let_go = false;
        belt.grenade &= stage.busy();
        if !stage.busy() {
            belt.side = 0;
            grenade.side = 0;
        }
        on_belt.set_if_neq(default());
        return;
    };
    if belt.who != Some(who) {
        *belt = Belt {
            who: Some(who),
            ..Belt::default()
        };
    }
    let busy = stage.busy();
    belt.grenade = readied;
    belt.comes = if readied {
        0.0
    } else {
        (belt.comes - dt).max(0.0)
    };
    // Taken with the grip, a grenade is thrown by opening the hand too.
    let grips_now = GRIPS.map(|grip| controls.held(grip));
    let gripped = std::mem::replace(&mut belt.gripped, grips_now);
    let opened = gripped[belt.side] && !grips_now[belt.side];
    belt.stows &= readied;
    let live = controls.held(TRIGGERS[belt.side]) || (grenade.on && readied);
    belt.let_go = live && (belt.let_go || (readied && opened && !busy));

    // Each place: what it hangs from, and where that is now.
    let spread = [settings.belt_out, settings.belt_up];
    let drawn = stage.waist().and_then(|(waist, nodes)| {
        let node = *nodes.get(waist.node)?;
        let hung = waist.places(settings.body_back, spread);
        let places: Option<Vec<_>> = (0..PLACES)
            .map(|n| Some((hung[n], stage.on_bone(node, &hung[n])?.translation)))
            .collect();
        Some((Some(node), places?))
    });
    let (node, places) = drawn.unwrap_or_else(|| {
        let place = |n| {
            let at = zone_at(waist::from_head(n, spread), head.at, head.ahead);
            let turn = Transform::from_translation(at).looking_to(head.ahead, Vec3::Y);
            let turned = turn.rotation * crate::scene::game_to_bevy();
            (turn.with_rotation(turned), at)
        };
        (None, (0..PLACES).map(place).collect())
    });

    // The hands: each one's grip pose and palm, and whether a weapon is in it.
    let mut hands: [Option<(Entity, Vec3)>; 2] = [None; 2];
    let mut middles = [Vec3::ZERO; 2];
    for (entity, place, tracked, right) in &grips {
        if tracked.0 {
            let mirror = Vec3::new(if right { 1.0 } else { -1.0 }, 1.0, 1.0);
            let hand = usize::from(!right);
            hands[hand] = Some((entity, place.transform_point(PALM * mirror)));
            middles[hand] = place.translation;
        }
    }
    let weapons = (stage.held.as_ref()).map_or([false; 2], |held| held.hands.map(|h| h.is_some()));
    // The hand at work stays so until it is done; else the one nearer an
    // item, if it is free for one: empty, not on the other's weapon, and no
    // weapon of its own to draw hangs nearer.
    let working = belt.reach != Reach::Free || belt.holds.is_some() || readied || belt.comes > 0.0;
    if !working {
        let near = |hand: usize| -> Option<f32> {
            let (_, palm) = hands[hand].filter(|_| !weapons[hand] && !busy)?;
            let other = weapons[1 - hand] && hands[1 - hand].is_some();
            let on_other = hand == 1
                && (stage.two_handed.0
                    || (other && middles[0].distance(middles[1]) < super::draw_each::BOTH_HANDS_M));
            let weapon = (draw_zones::Zone::EACH
                .into_iter()
                .zip(weapons_near.takes[hand]))
            .filter(|(_, takes)| *takes)
            .map(|(zone, _)| zone_at(zone.spot(&settings), head.at, head.ahead))
            .map(|zone| zone.distance(middles[hand]))
            .fold(f32::MAX, f32::min);
            (0..PLACES)
                .filter(|n| stock.0[*n].is_some())
                .map(|n| places[n].1.distance(palm))
                .filter(|away| *away <= REACH_M && *away < weapon && !on_other)
                .min_by(f32::total_cmp)
        };
        let side = match [near(0), near(1)] {
            [Some(right), Some(left)] => usize::from(left < right),
            [None, Some(_)] => 1,
            _ => 0,
        };
        if belt.side != side {
            belt.side = side;
            belt.over = None;
            belt.rumble_in = 0.0;
        }
        belt.free = [near(0), near(1)][side].is_some();
    }
    let side = belt.side;
    if grenade.side != side {
        grenade.side = side;
    }
    let grip = hands[side];
    let hand = grip.map(|(_, palm)| palm);
    let armed = weapons[side];
    let item_of = |shelf: Shelf| stock.0.iter().flatten().find(|item| item.shelf == shelf);
    belt.holds = belt
        .holds
        .filter(|(shelf, _)| !armed && item_of(*shelf).is_some());
    let away = |n: usize| hand.map_or(f32::MAX, |hand| hand.distance(places[n].1));
    let nearest = |among: &mut dyn Iterator<Item = usize>, within: f32| {
        among
            .filter(|n| away(*n) <= within)
            .min_by(|a, b| away(*a).total_cmp(&away(*b)))
    };
    let full = armed || readied || belt.holds.is_some();
    let was_over = belt.over;
    belt.over = nearest(&mut (0..PLACES).filter(|n| stock.0[*n].is_some()), REACH_M)
        .filter(|_| !full && !busy && belt.free);
    let grip_now = (controls.pressed(GRIPS[side]), controls.held(GRIPS[side]));
    let mut send = |action: Action| {
        if let Some(outgoing) = outgoing.as_mut() {
            outgoing.0.push(action);
        }
    };
    if let Some(left) = belt.again {
        belt.again = (left > dt).then_some(left - dt);
        if belt.again.is_none() {
            stage.buzz(side, 0.6, 0.06);
        }
    }
    belt.refused = (belt.refused - dt).max(0.0);
    if hand.is_none() || busy {
        belt.reach = Reach::Free;
        belt.jab = Jab::default();
    } else if (readied || belt.holds.is_some())
        && belt.reach == Reach::Free
        && grip_now.0
        && nearest(&mut (0..PLACES), BACK_M).is_some()
    {
        // Put back.
        info!(target: "vr", "vr: belt: put back");
        if belt.holds.take().is_none() {
            send(Action::Grenade(GrenadeOrder::PutAway));
            belt.stows = true;
        }
        belt.reach = Reach::Done;
        stage.buzz(side, 0.5, 0.05);
    } else if let Some(hand) = hand {
        let feel = Feel {
            over: belt.over,
            hand,
            right: head.ahead.cross(Vec3::Y),
            grip: grip_now,
            take_s: settings.belt_take,
            dt,
        };
        let kinds = |n: usize| stock.0[n].as_ref().map_or(0, |item| item.kinds.len());
        let act = belt.reach.step(&feel, kinds);
        let item = |n: usize| stock.0[n].as_ref();
        match act {
            Some(Act::Take(n)) => {
                if let Some(item) = item(n) {
                    info!(target: "vr", "vr: belt: {:?} {} taken by hand {side}", item.shelf, item.row);
                    if item.shelf == Shelf::Grenade {
                        send(Action::PickItem { row: item.row });
                        belt.comes = COMES_S;
                    } else {
                        belt.holds = Some((item.shelf, 0.0));
                        belt.jab = Jab::default();
                    }
                    stage.buzz(side, 0.8, 0.07);
                }
            }
            Some(Act::Next(n, on)) => {
                if let Some(item) = item(n) {
                    let row = next_of(&item.kinds, item.row, on);
                    info!(target: "vr", "vr: belt: {:?} {} now {row}", item.shelf, item.row);
                    send(Action::PickItem { row });
                    // A grenade picked is readied: not from here.
                    if item.shelf == Shelf::Grenade {
                        send(Action::Grenade(GrenadeOrder::PutAway));
                    }
                    stage.buzz(side, 0.35, 0.03);
                }
            }
            None => {}
        }
        // The hand's fast move to the body with a medpac or a stim in it.
        let jabs = belt.jab.step(hand - head.at, settings.belt_jab, dt);
        if let Some((shelf, since)) = &mut belt.holds {
            *since += dt;
            let (shelf, since) = (*shelf, *since);
            if jabs && since >= JAB_AFTER_S && belt.refused <= 0.0 {
                let ready = item_of(shelf).is_some_and(|item| item.ready)
                    && !using_one
                    && !(shelf == Shelf::Stim && stim);
                info!(target: "vr", "vr: belt: {shelf:?} used, done: {ready}");
                if ready {
                    using.press(shelf, 0.0);
                    belt.holds = None;
                    stage.buzz(side, 1.0, 0.12);
                } else {
                    belt.refused = REFUSED_S;
                    belt.again = Some(AGAIN_S);
                    stage.buzz(side, 0.6, 0.06);
                }
            }
        }
    }
    // Over an item: the hand feels it, as over a weapon's place.
    belt.rumble_in -= dt;
    if belt.over.is_some() && settings.grip_rumble > 0.0 {
        let comes = belt.over != was_over;
        if comes || belt.rumble_in <= 0.0 {
            belt.rumble_in = draw_zones::RUMBLE_EVERY_S;
            let strong = settings.grip_rumble * if comes { 2.0 } else { 1.0 };
            let pulse = draw_zones::hover(side, strong.min(1.0));
            stage.haptics.0.push(pulse);
        }
    }

    // What is shown.
    let mut grenade = None;
    let (mut quads, mut words) = (Vec::new(), Vec::new());
    let scheme = stage.scheme();
    let gripped = match belt.reach {
        Reach::On { slot, .. } => Some(slot),
        _ => None,
    };
    let marked = gripped.or(belt.over);
    let taken = belt.holds.map(|(shelf, _)| shelf);
    let taken = taken.or(readied.then_some(Shelf::Grenade));
    let named = {
        let over = marked.and_then(|n| stock.0[n].as_ref());
        let fresh = belt.holds.filter(|(_, since)| *since < NAMED_S);
        over.or_else(|| fresh.and_then(|(shelf, _)| item_of(shelf)))
            .map(|item| item.name.clone())
    };
    if let (Some(scheme), Some(ui)) = (scheme, stage.ui.as_deref_mut())
        && !busy
        && let Some(assets) = ui.assets.as_mut()
    {
        let images = &mut *stage.images;
        let near = |n: usize| vr::Near {
            node,
            at: match node {
                Some(_) => places[n].0.translation,
                None => places[n].1,
            },
        };
        for (n, item) in stock.0.iter().enumerate() {
            let Some(item) = item else { continue };
            // The last of its kind is in the hand.
            if taken == Some(item.shelf) && item.left <= 1 {
                continue;
            }
            let lit = marked == Some(n);
            if item.shelf == Shelf::Grenade {
                let place = places[n].0;
                let place = place.with_scale(Vec3::splat(GRENADE_SIZE[usize::from(lit)]));
                let on = node.or_else(|| stage.roots.single().ok());
                grenade = on.map(|on| (item.row, on, place));
                continue;
            }
            let color = if lit { scheme.lit } else { scheme.base };
            let color = tinted(color, settings.commlink_solid);
            let side = ICON_M * if lit { 1.2 } else { 1.0 };
            quads.extend(pictures.button(
                &item.icon,
                near(n),
                (side, 0.0),
                color,
                (assets, images),
            ));
        }
        let mut words_at = marked.map(|n| (near(n), ICON_M));
        if let (Some((shelf, _)), Some((entity, _))) = (belt.holds, grip)
            && let Some(item) = item_of(shelf)
        {
            // In the drawn palm, where a grenade is held; else in the fist
            // round the controller.
            let (node, at) = (stage.palm.as_ref())
                .and_then(|palm| palm.0.as_ref()?.3)
                .unwrap_or((entity, Vec3::ZERO));
            let at = vr::Near {
                node: Some(node),
                at,
            };
            let red = (belt.refused / REFUSED_S).min(1.0);
            let color = tinted(scheme.lit.lerp(RED, red), 1.0);
            quads.extend(pictures.button(
                &item.icon,
                at,
                (HAND_ICON_M, IN_HAND_M),
                color,
                (assets, images),
            ));
            words_at = Some((at, HAND_ICON_M));
        }
        // Its name over it.
        if belt.words.as_ref().map(|(words, _)| words) != named.as_ref() {
            belt.words = named.and_then(|name| {
                let label = Label::of(&name, assets, images)?;
                Some((name, label))
            });
        }
        if let (Some((_, label)), Some((at, side))) = (&belt.words, words_at) {
            let up = side * 0.7 + label.tall(LINE_M) / 2.0;
            let middle = Vec3::new(0.0, up, 0.004);
            words.extend(label.panel(vr::HoloAt::Near(at), middle, LINE_M, scheme, 0.95));
        }
    }
    on_belt.set_if_neq(crate::grenade_view::OnBelt(grenade));
    if !quads.is_empty() {
        holograms.belt = quads;
    }
    if !words.is_empty() {
        holograms.words = words;
    }
}

/// The row after `now` in `kinds` (`on`), or the one before, round.
fn next_of(kinds: &[u16], now: u16, on: bool) -> u16 {
    let count = kinds.len();
    let Some(at) = kinds.iter().position(|row| *row == now) else {
        return kinds.first().copied().unwrap_or(now);
    };
    kinds[(at + if on { 1 } else { count - 1 }) % count]
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f32 = 1.0 / 72.0;
    const TAKE_S: f32 = 0.35;

    /// The grip pressed on item 2 at the origin, then the hand along `way`
    /// (metres a second) for `seconds`, held; what came of it.
    fn pulled(way: Vec3, seconds: f32, kinds: usize) -> Vec<Act> {
        let mut reach = Reach::default();
        let mut acts = Vec::new();
        for n in 0..=(seconds / DT) as usize {
            let feel = Feel {
                over: Some(2),
                hand: way * n as f32 * DT,
                right: Vec3::X,
                grip: (n == 0, true),
                take_s: TAKE_S,
                dt: DT,
            };
            acts.extend(reach.step(&feel, |_| kinds));
        }
        acts
    }

    #[test]
    fn an_item_pulled_off_is_taken_once_the_grip_was_held() {
        let off = Vec3::new(0.1, 0.5, -0.4);
        assert_eq!(pulled(off, 0.2, 3), [], "too short");
        assert_eq!(pulled(off, 1.0, 3), [Act::Take(2)]);
        assert_eq!(pulled(off * 4.0, 0.5, 3), [Act::Take(2)], "fast");
        assert_eq!(pulled(Vec3::ZERO, 2.0, 3), [], "held still");
    }

    #[test]
    fn a_short_move_to_the_side_changes_the_item() {
        assert_eq!(pulled(Vec3::X * 0.6, 0.3, 3), [Act::Next(2, true)]);
        assert_eq!(pulled(Vec3::NEG_X * 0.6, 1.0, 3), [Act::Next(2, false)]);
        // With nothing to change to, or slowly: taken, as any other way.
        assert_eq!(pulled(Vec3::X * 0.6, 1.0, 1), [Act::Take(2)]);
        assert_eq!(pulled(Vec3::X * 0.12, 1.5, 3), [Act::Take(2)]);
    }

    #[test]
    fn the_kinds_go_round_both_ways() {
        let kinds = [7, 9, 12];
        assert_eq!(next_of(&kinds, 12, true), 7);
        assert_eq!(next_of(&kinds, 7, false), 12);
        assert_eq!(next_of(&kinds, 9, true), 12);
        assert_eq!(next_of(&[], 5, true), 5);
        assert_eq!(next_of(&kinds, 5, true), 7);
    }

    #[test]
    fn only_a_fast_move_to_the_body_uses_the_item() {
        let jabbed = |from: Vec3, way: Vec3, seconds: f32| {
            let mut jab = Jab::default();
            (0..=(seconds / DT) as usize)
                .filter(|n| jab.step(from + way * *n as f32 * DT, 1.5, DT))
                .count()
        };
        let out = Vec3::new(0.2, -0.45, -0.5);
        let to = Vec3::new(-0.2, 0.0, 0.5).normalize();
        assert!(jabbed(out, to * 2.5, 0.15) > 0, "a jab");
        assert_eq!(jabbed(out, to * 0.8, 0.5), 0, "the hand brought in");
        assert_eq!(jabbed(out + to * 0.3, -to * 3.0, 0.2), 0, "away");
        assert_eq!(jabbed(out, Vec3::X * 3.0, 0.2), 0, "past the body");
    }

    #[test]
    fn an_items_button_waits_for_its_pick() {
        let mut using = ItemUse::default();
        assert_eq!(using.step(DT), 0);
        using.press(Shelf::Shield, 0.1);
        let held: Vec<_> = (0..40).map(|_| using.step(DT)).collect();
        let first = held.iter().position(|held| *held != 0).unwrap();
        assert!((6..=9).contains(&first), "{first}");
        assert!(
            held.iter()
                .filter(|held| **held == sim::buttons::SHIELD)
                .count()
                >= 7
        );
        assert_eq!(held.last(), Some(&0));
    }
}
