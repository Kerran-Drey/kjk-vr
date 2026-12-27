//! The quick wheel: the action bar's first five slots float in a circle round
//! the left hand while its grip and trigger are held
//! (`scheme::Does::QuickWheel`), in first person and in the chase camera.
//!
//! - It opens as the second of the two is pressed, a little over where the
//!   hand is then (`RAISED_M`), and stays there: the hand moves onto one of
//!   them. They stand clockwise from the top, as on the HUD, turned to the
//!   eyes but more upright (`TIPS`).
//! - The one under the hand grows and says its name, and the hand feels it.
//!   Let go there, it is the active slot (`scheme::Scheme::slot`), which the
//!   left trigger uses; let go anywhere else, nothing changes.
//! - Each is the game's own picture. A Force power's has a cloud of its side
//!   wavering round it (`Clouds`), as a character has behind it on the
//!   character sheet: red for the dark side, blue for the light, grey-white
//!   for neither.
//! - The active one has a small bright point under it, one that cannot be
//!   used now is faint, an empty slot a small faint ring.

use bevy::asset::RenderAssetUsages;
use bevy::platform::collections::HashMap;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use sim::combat::sheet::Side;
use ui::draw::Textures;
use ui::skin::Source;

use super::belt::{LINE_M, PALM, Stage};
use super::commlink::{Label, shape, tinted};
use super::shoulders::circle;
use crate::hud_api::{QUICK_SLOTS, QuickLook, QuickStock};

/// How far each is from the middle, and how near one the hand must be
/// (metres). Towards the eyes and away counts half.
const AROUND_M: f32 = 0.16;
const ON_IT_M: f32 = 0.08;
/// How far its middle is over the hand (metres).
const RAISED_M: f32 = 0.08;
/// More upright than square to the eyes: this much of their way up counts,
/// and for a hand under them so much of the way back to the player.
const TIPS: f32 = 0.7;
const BACK: f32 = 0.3;
/// How large a power's or a feat's picture is (metres), any other's (whose picture has
/// more empty room round it), the cloud round a power, an empty slot's ring;
/// and how much larger the hand's one.
const POWER_M: f32 = 0.055;
const ICON_M: f32 = 0.085;
const CLOUD_M: f32 = 0.125;
const RIM_M: f32 = 0.05;
const GROWS: f32 = 1.35;
/// The active one's point: how large, and how far under the middle.
const POINT_M: f32 = 0.012;
const POINT_UNDER_M: f32 = 0.047;
/// How long they take to spread out (seconds), how fast one grows (a share a
/// second).
const OPENS_S: f32 = 0.12;
const FOLLOWS: f32 = 18.0;
/// How clear one that cannot be used now is, an empty slot, the middle.
const FAINT: f32 = 0.35;
const EMPTY: f32 = 0.18;

/// Slot `slot`'s way from the middle (right, up): clockwise from the top.
fn way_to(slot: usize) -> Vec2 {
    let round = std::f32::consts::TAU * slot as f32 / QUICK_SLOTS as f32;
    let (sin, cos) = round.sin_cos();
    Vec2::new(sin, cos)
}

/// A cloud's picture is this many texels a side.
const CLOUD_PX: u32 = 128;

/// A smooth hash of a lattice point, 0 to 1.
fn hashed(x: i32, y: i32, seed: u32) -> f32 {
    let mut n = (x as u32).wrapping_mul(0x9E37_79B1)
        ^ (y as u32).wrapping_mul(0x85EB_CA77)
        ^ seed.wrapping_mul(0xC2B2_AE3D);
    n = (n ^ (n >> 15)).wrapping_mul(0x2C1B_3C6D);
    n = (n ^ (n >> 12)).wrapping_mul(0x297A_2D39);
    ((n ^ (n >> 15)) & 0xFFFF) as f32 / 65_535.0
}

/// Soft noise at `x`, `y`, 0 to 1.
fn noise(x: f32, y: f32, seed: u32) -> f32 {
    let (left, top) = (x.floor(), y.floor());
    let ease = |t: f32| t * t * (3.0 - 2.0 * t);
    let (u, v) = (ease(x - left), ease(y - top));
    let at = |dx: i32, dy: i32| hashed(left as i32 + dx, top as i32 + dy, seed);
    let upper = at(0, 0).lerp(at(1, 0), u);
    let lower = at(0, 1).lerp(at(1, 1), u);
    upper.lerp(lower, v)
}

/// How thick a cloud is at `x`, `y` (-1 to 1 across it): billows, gone well
/// before its edge.
fn billows(x: f32, y: f32, seed: u32) -> f32 {
    let of = |x: f32, y: f32, seed: u32| {
        (0..4)
            .map(|n| {
                let fine = 2.2 * f32::powi(2.0, n);
                noise(x * fine + 40.0, y * fine + 40.0, seed + n as u32) * f32::powi(0.5, n)
            })
            .sum::<f32>()
            / 1.875
    };
    // Its own shape bent by another, as smoke curls.
    let (dx, dy) = (of(x, y, seed + 11) - 0.5, of(x, y, seed + 23) - 0.5);
    let thick = of(x + dx * 1.1, y + dy * 1.1, seed);
    let from = x.hypot(y) + (0.5 - thick) * 0.55;
    let round = 1.0 - ((from - 0.3) / 0.62).clamp(0.0, 1.0);
    let edge = 1.0 - ((x.hypot(y) - 0.8) / 0.18).clamp(0.0, 1.0);
    (round * round * (3.0 - 2.0 * round) * (0.35 + 0.95 * thick)).min(1.0) * edge
}

/// A cloud's picture, white, as thick as it is clear.
fn cloud_image(seed: u32) -> Image {
    let side = CLOUD_PX as f32;
    let data = (0..CLOUD_PX * CLOUD_PX)
        .flat_map(|n| {
            let at = |n: u32| (n as f32 + 0.5) / side * 2.0 - 1.0;
            let thick = billows(at(n % CLOUD_PX), at(n / CLOUD_PX), seed);
            [255, 255, 255, (thick * 255.0) as u8]
        })
        .collect();
    let size = Extent3d {
        width: CLOUD_PX,
        height: CLOUD_PX,
        depth_or_array_layers: 1,
    };
    let format = TextureFormat::Rgba8UnormSrgb;
    let usages = RenderAssetUsages::default();
    Image::new(size, TextureDimension::D2, data, format, usages)
}

/// One of a cloud's layers: its picture, its colour and how clear it is, its
/// size, how fast it turns (radians a second), how it swells (its share, and
/// how fast) and how far it drifts (metres).
struct Layer {
    image: usize,
    color: [f32; 4],
    size: f32,
    turns: f32,
    swells: (f32, f32),
    drifts: f32,
}

/// The layers of a power of `side`'s cloud, the deepest first: a wide dark
/// one, the colour itself, and a bright thinner one, each on its own way.
fn layers(side: Side) -> [Layer; 3] {
    let [deep, body, bright] = match side {
        Side::Dark => [
            [0.07, 0.002, 0.002, 0.95],
            [0.34, 0.008, 0.006, 0.88],
            [0.85, 0.1, 0.04, 0.3],
        ],
        Side::Light => [
            [0.01, 0.05, 0.3, 0.9],
            [0.06, 0.26, 0.95, 0.85],
            [0.6, 0.85, 1.0, 0.55],
        ],
        Side::Neutral => [
            [0.1, 0.105, 0.115, 0.85],
            [0.27, 0.28, 0.3, 0.8],
            [0.8, 0.82, 0.86, 0.42],
        ],
    };
    let layer = |image, color, size, turns, swells, drifts| Layer {
        image,
        color,
        size,
        turns,
        swells,
        drifts,
    };
    [
        layer(0, deep, 1.12, 0.22, (0.05, 0.9), 0.002),
        layer(1, body, 1.0, -0.34, (0.07, 1.3), 0.003),
        layer(0, bright, 0.86, 0.55, (0.1, 1.7), 0.004),
    ]
}

/// The cloud of a power of `side` on slot `slot`, `size` times its own size
/// and as clear as `solid`, `clock` seconds on.
fn cloud(
    side: Side,
    (slot, at): (usize, vr::Near),
    (size, solid): (f32, f32),
    images: &[Handle<Image>; 2],
    clock: f32,
) -> [vr::Holo; 3] {
    let own = slot as f32 * 1.7;
    let mut before = -0.004;
    layers(side).map(|layer| {
        let (share, fast) = layer.swells;
        let swells = 1.0 + share * (clock * fast + own * 2.3).sin();
        let drift = Vec2::new(
            (clock * fast * 0.7 + own).sin(),
            (clock * fast * 0.53 + own * 1.9).cos(),
        ) * layer.drifts;
        let [r, g, b, a] = layer.color;
        before += 0.001;
        vr::Holo {
            image: images[layer.image].clone(),
            color: LinearRgba::new(r, g, b, a * solid),
            at: vr::HoloAt::Near(at),
            place: Transform::from_translation(drift.extend(before))
                .with_rotation(Quat::from_rotation_z(own + clock * layer.turns)),
            size: Vec2::splat(CLOUD_M * layer.size * swells * size),
        }
    })
}

/// The game's own pictures of what stands on the wheel and hangs on the belt
/// (`belt`), by name (none: the game has none); the wheel's two clouds, a ring
/// and a point.
#[derive(Resource, Default)]
pub(super) struct Pictures {
    game: Option<vfs::Game>,
    icons: HashMap<String, Option<Handle<Image>>>,
    drawn: Option<([Handle<Image>; 2], [Handle<Image>; 2])>,
}

impl Pictures {
    pub(super) fn icon(
        &mut self,
        name: &str,
        assets: &mut ui::assets::GuiAssets,
        images: &mut Assets<Image>,
    ) -> Option<Handle<Image>> {
        if self.game != Some(assets.game) {
            self.icons.clear();
            self.game = Some(assets.game);
        }
        if let Some(known) = self.icons.get(name) {
            return known.clone();
        }
        let made = original(assets, name).map(|image| images.add(image));
        if made.is_none() && !name.is_empty() {
            warn!("vr: the icon {name} is not in the game's files");
        }
        self.icons.insert(name.into(), made.clone());
        made
    }

    /// The clouds; the ring and the point.
    fn drawn(&mut self, images: &mut Assets<Image>) -> ([Handle<Image>; 2], [Handle<Image>; 2]) {
        self.drawn
            .get_or_insert_with(|| {
                let clouds = [7, 101].map(|seed| images.add(cloud_image(seed)));
                let point = |x: f32, y: f32| (1.0 - x.hypot(y)).clamp(0.0, 0.4) * 2.5;
                (
                    clouds,
                    [images.add(shape(circle)), images.add(shape(point))],
                )
            })
            .clone()
    }
}

/// `name`'s picture as the game draws it.
fn original(assets: &mut ui::assets::GuiAssets, name: &str) -> Option<Image> {
    let id = assets.texture(Source::Campaign, name)?;
    let pixels = assets.pixels(id)?;
    let size = Extent3d {
        width: pixels.width,
        height: pixels.height,
        depth_or_array_layers: 1,
    };
    let whole = (pixels.width * pixels.height * 4) as usize;
    let data = pixels.rgba.get(..whole).filter(|data| !data.is_empty())?;
    let format = TextureFormat::Rgba8UnormSrgb;
    let usages = RenderAssetUsages::default();
    Some(Image::new(
        size,
        TextureDimension::D2,
        data.to_vec(),
        format,
        usages,
    ))
}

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
        let rise = to_head.y;
        let face = to_head * Vec3::new(1.0, TIPS, 1.0) - ahead * BACK * rise.abs();
        let face = face.normalize_or(-ahead);
        // Its top: up, or ahead for a hand looked down at.
        let top = Vec3::Y * (1.0 - rise.abs()) + ahead * rise;
        let right = top.cross(face).normalize_or(ahead.cross(Vec3::Y));
        let up = face.cross(right);
        Place {
            middle: hand + up * RAISED_M,
            right,
            up,
        }
    }

    fn of(&self, slot: usize, open: f32) -> Vec3 {
        let way = way_to(slot) * AROUND_M * open;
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
        (0..QUICK_SLOTS)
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
    grown: [f32; QUICK_SLOTS],
    /// The words shown, and their picture.
    words: Option<(Vec<u8>, Label)>,
}

impl Quick {
    pub(super) fn open(&self) -> bool {
        self.place.is_some()
    }

    fn close(&mut self) {
        self.place = None;
        self.opened = 0.0;
        self.over = None;
        self.grown = [0.0; QUICK_SLOTS];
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
    let on = !stage.classic();
    if stock.on != on {
        stock.on = on;
    }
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
            *stock = QuickStock {
                on: stock.on,
                ..QuickStock::default()
            };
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
    let clock = stage.time.elapsed_secs_wrapped();
    let Some(assets) = stage.ui.as_deref_mut().and_then(|ui| ui.assets.as_mut()) else {
        return;
    };
    let images = &mut *stage.images;
    let (clouds, [rim, point]) = pictures.drawn(images);
    let flat = |image: &Handle<Image>, at: vr::Near, place: Vec3, side: f32, color| vr::Holo {
        image: image.clone(),
        color,
        at: vr::HoloAt::Near(at),
        place: Transform::from_translation(place),
        size: Vec2::splat(side),
    };
    let near = |at: Vec3| vr::Near { node: None, at };
    let faint = tinted(scheme.base, EMPTY);
    let mut quads = vec![flat(
        &rim,
        near(place.middle),
        Vec3::ZERO,
        RIM_M * 0.7,
        faint,
    )];
    for (slot, item) in stock.items.iter().enumerate() {
        let at = near(place.of(slot, quick.opened));
        let Some(item) = item else {
            quads.push(flat(&rim, at, Vec3::ZERO, RIM_M, faint));
            continue;
        };
        let size = 1.0 + (GROWS - 1.0) * quick.grown[slot];
        let solid = if item.ready { 1.0 } else { FAINT };
        let side = match item.look {
            QuickLook::Power(of) => {
                quads.extend(cloud(of, (slot, at), (size, solid), &clouds, clock));
                POWER_M
            }
            QuickLook::Feat => POWER_M,
            QuickLook::Plain => ICON_M,
        };
        if let Some(icon) = pictures.icon(&item.icon, assets, images) {
            let color = LinearRgba::new(1.0, 1.0, 1.0, solid);
            quads.push(flat(&icon, at, Vec3::Z * 0.002, side * size, color));
        }
        if quick.slot == Some(slot) {
            let under = Vec3::new(0.0, -POINT_UNDER_M * size, 0.003);
            quads.push(flat(&point, at, under, POINT_M, tinted(scheme.lit, 1.0)));
        }
    }
    // The name of the one under the hand, over it.
    let named = over.and_then(|slot| Some((slot, stock.items[slot].as_ref()?.name.clone())));
    if let Some((slot, name)) = named {
        if quick.words.as_ref().is_none_or(|(words, _)| *words != name) {
            quick.words = Label::of(&name, assets, images).map(|label| (name, label));
        }
        if let Some((_, label)) = &quick.words {
            let up = POINT_UNDER_M * GROWS + 0.008 + label.tall(LINE_M) / 2.0;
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
    fn the_slots_stand_clockwise_from_the_top_before_the_eyes() {
        for hand in [
            Vec3::new(-0.1, 1.4, -0.4),
            Vec3::new(-0.25, 0.9, -0.1),
            Vec3::new(0.0, 1.0, 0.0),
        ] {
            let place = Place::round(hand, HEAD, Vec3::NEG_Z);
            let to_head = (HEAD - hand).normalize();
            assert!(place.right.x > 0.6, "{place:?}");
            assert!(place.up.y > 0.3 || place.up.z < -0.6, "{place:?}");
            for slot in 0..QUICK_SLOTS {
                let at = place.of(slot, 1.0);
                assert!((at.distance(place.middle) - AROUND_M).abs() < 1e-4);
                assert_eq!(place.under(at), Some(slot));
            }
            assert_eq!(place.under(hand), None, "where it opened, none");
            // Over the hand, and more upright than square to the eyes.
            assert!((place.middle - hand).dot(place.up) > 0.05);
            let face = place.right.cross(place.up);
            assert!(face.dot(to_head) > 0.85 || to_head.y > 0.95, "{face}");
            assert!(face.y < to_head.y, "{face} {to_head}");
            let up = (place.of(0, 1.0) - place.middle).normalize();
            assert!(up.dot(place.up) > 0.999, "the first on top");
            assert!((place.of(1, 1.0) - hand).dot(place.right) > 0.1);
            assert!((place.of(4, 1.0) - hand).dot(place.right) < -0.1);
        }
    }

    #[test]
    fn a_hand_reaches_one_a_little_nearer_or_farther_too() {
        let hand = Vec3::new(0.0, 1.4, -0.4);
        let place = Place::round(hand, HEAD, Vec3::NEG_Z);
        let hand = place.middle;
        let out = place.right.cross(place.up);
        let right = place.of(1, 1.0);
        assert_eq!(place.under(right + out * 0.1), Some(1));
        assert_eq!(place.under(right - out * 0.1), Some(1));
        assert_eq!(place.under(right + out * 0.3), None);
        // Half way there, and between two: none.
        assert_eq!(place.under(hand.lerp(right, 0.4)), None);
        assert_eq!(
            place.under(hand + (right - hand).lerp(place.of(2, 1.0) - hand, 0.5) * 0.6),
            None
        );
    }

    #[test]
    fn a_cloud_wavers_and_is_gone_at_its_pictures_edge() {
        for seed in [7, 101] {
            for n in 0..64 {
                let (sin, cos) = (n as f32 * 0.1).sin_cos();
                assert!(billows(sin, cos, seed) < 1e-3);
            }
            let middle = (0..64)
                .map(|n| (n as f32 * 0.1).sin_cos())
                .map(|(sin, cos)| billows(sin * 0.4, cos * 0.4, seed));
            assert!(middle.sum::<f32>() / 64.0 > 0.3, "thick round the picture");
        }
        let at = vr::Near::default();
        let images = [Handle::default(), Handle::default()];
        let of = |clock| cloud(Side::Dark, (1, at), (1.0, 1.0), &images, clock);
        assert!(of(0.0)[0].place.rotation != of(1.0)[0].place.rotation);
        assert!(of(0.0)[1].size != of(1.0)[1].size);
        // All behind the picture.
        assert!(of(0.0).iter().all(|holo| holo.place.translation.z < 0.0));
    }

    #[test]
    fn its_system_can_run() {
        let mut world = World::new();
        IntoSystem::into_system(quick).initialize(&mut world);
    }
}
