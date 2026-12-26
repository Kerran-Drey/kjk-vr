//! The Commlink (`commlink` in `vr.ini`): three hologram buttons on the
//! upper side of the left forearm, in first person: the area's map, stealth
//! mode and solo mode. All but unseen until the arm is held up and looked
//! at, as a watch is; then the right hand's finger pushes them.
//!
//! - A push goes in from above (`touch`), once for each time the finger
//!   comes. Its hand feels a click, the arm a lighter one; what cannot be
//!   done now (no stealth unit, not the host's seat, an area without a map)
//!   flashes red and rumbles twice.
//! - The map (`map_view::page`: the map page's own, not the minimap) floats
//!   over the forearm, follows it, and faces the head. It closes by its
//!   button, or with the arm lowered (`commlink_drop`).
//! - The map's notes can be touched, as the map page's are clicked: the one
//!   nearest the finger grows, a push on it (`poke`) shows its words beside
//!   it (`Label`), and another push, or one beside every note, hides them.
//! - It lies on the drawn body's forearm (`forearm`), in one place there
//!   however the arm is held; without that body, behind the controller.
//! - All of it is one colour, the game's own or the player's choice
//!   (`commlink_color`): the pictures give only their brightness
//!   (`outline`, `hologram`). Light fans out from the map's button to the
//!   map (`rays`, `vr::Beam`).
//!
//! It rests with both hands on a weapon, and is gone in menus,
//! conversations, minigames, the chase camera and Classic combat.

use bevy::asset::RenderAssetUsages;
use bevy::image::ImageSampler;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use ui::draw::Textures;
use ui::raster::Pixels;
use ui::skin::Source;
use ui::vm::{FogView, MapNoteView, MapView};

use super::forearm::Limbs;
use super::settings::VrSettings;

/// The hologram's colour, and that of its lit parts.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Scheme {
    pub base: Vec3,
    pub lit: Vec3,
}

/// KOTOR 1's blue, and KOTOR 2's green.
const BLUE: Scheme = Scheme {
    base: Vec3::new(0.18, 0.62, 1.0),
    lit: Vec3::new(0.72, 0.93, 1.0),
};
const GREEN: Scheme = Scheme {
    base: Vec3::new(0.2, 1.0, 0.76),
    lit: Vec3::new(0.78, 1.0, 0.92),
};
/// A refusal's.
pub(super) const RED: Vec3 = Vec3::new(1.0, 0.2, 0.15);

impl Scheme {
    /// As `commlink_color` says: 0 the game's own, 1 blue, 2 green.
    pub(super) fn of(color: f32, game: vfs::Game) -> Scheme {
        match color.round() as i32 {
            1 => BLUE,
            2 => GREEN,
            _ if game == vfs::Game::Kotor2 => GREEN,
            _ => BLUE,
        }
    }
}

/// How an item's icon is lifted: the power its brightness is taken to.
const ITEM_LIFT: f32 = 0.6;

/// The gap between two buttons, as a share of a button.
const GAP: f32 = 0.2;
/// How much of its button an icon takes.
const ICON: f32 = 0.74;

/// The arm is looked at: its upper side turned to the head, and the head to
/// it, each as a cosine: none below the first, all from the second.
const TURNED: [f32; 2] = [0.35, 0.65];
const LOOKED: [f32; 2] = [0.68, 0.85];
/// How fast the buttons show and go (a share a second, `1 - exp(-x dt)`).
const SHOWS: f32 = 12.0;
/// Shown this much, they can be pushed.
const READY: f32 = 0.6;

/// How far before the right controller's aim point the finger's tip is
/// (metres): the hand open, and closed round a weapon.
const TIP_OPEN_M: f32 = 0.07;
const TIP_CLOSED_M: f32 = 0.03;
/// A push: from over the first height above the button (metres) to under
/// the second; no deeper than the third, where the finger came through the
/// arm from below.
const FROM_M: f32 = 0.018;
const PUSHED_M: f32 = 0.004;
const DEEPEST_M: f32 = -0.1;
/// The finger this near (metres) shows its mark on the button under it.
const NEAR_M: f32 = 0.09;
/// The most a button sinks (metres).
const SINKS_M: f32 = 0.005;

/// How far behind the aim point the wrist is (`body::WRIST_M`), from which
/// the drawn forearm's places count.
const WRIST_M: f32 = super::body::WRIST_M;
/// How far over the controller's middle the arm's surface is taken to be
/// without a drawn body (metres).
const NO_ARM_UP_M: f32 = 0.055;
/// The empty right hand this near the buttons (metres) points.
const POINTS_M: f32 = 0.3;

/// How long a push flashes, and a refusal (seconds).
const FLASH_S: f32 = 0.3;
const REFUSED_S: f32 = 0.5;
/// The second rumble of a refusal comes this long after the first.
const AGAIN_S: f32 = 0.14;
/// After a push no other counts for this long (seconds).
const NEXT_S: f32 = 0.35;

/// The arm is down once it was for this long (seconds).
const DOWN_S: f32 = 0.15;
/// How long the map takes to open or close (seconds).
const OPENS_S: f32 = 0.2;
/// How often (seconds) the map's marks are read again.
const READ_S: f32 = 0.1;
/// The map's picture is at most this many pixels across.
const ACROSS: u32 = 512;
/// The marks' sizes, as shares of the map's width.
const ARROW: f32 = 0.075;
const MEMBER: f32 = 0.045;
const NOTE: f32 = 0.04;

/// A push on the map: from over the first height before it (metres) to under
/// the second, no deeper than the third.
const POKE_FROM_M: f32 = 0.012;
const POKED_M: f32 = 0.001;
const POKE_DEEPEST_M: f32 = -0.07;
/// The finger chooses the note nearest it within this (metres), shown grown
/// once the finger is this near the map.
const NOTE_REACH_M: f32 = 0.024;
const NOTE_NEAR_M: f32 = 0.07;
/// How much larger the note under the finger is, and the chosen one.
const NOTE_NEAR: f32 = 1.35;
const NOTE_CHOSEN: f32 = 1.6;

/// A note's words: a line's height and the room round them (shares of the
/// map's width and of a line), the widest line and the most lines, and how
/// many pixels a line is drawn with.
const LINE: f32 = 0.042;
const ROOM: f32 = 0.45;
const WIDEST: f32 = 11.0;
const LINES: usize = 4;
const LINE_PX: f32 = 48.0;

/// The buttons, from the elbow to the hand.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Button {
    Map,
    Stealth,
    Solo,
}

const BUTTONS: [Button; 3] = [Button::Map, Button::Stealth, Button::Solo];

/// What the pictures are drawn with: a button's plate, the three icons, the
/// map's marks, and the finger's.
struct Art {
    game: vfs::Game,
    plate: Handle<Image>,
    glow: Handle<Image>,
    rays: Handle<Image>,
    icons: [Handle<Image>; 3],
    arrow: Handle<Image>,
    member: Handle<Image>,
    note: Handle<Image>,
}

/// The map as last read, and its picture.
#[derive(Default)]
struct Chart {
    view: Option<MapView>,
    picture: Option<Handle<Image>>,
    /// Height over width.
    tall: f32,
    read_in: f32,
}

#[derive(Resource, Default)]
pub(super) struct Commlink {
    art: Option<Art>,
    /// How far the buttons show (0 to 1).
    shown: f32,
    /// The finger was over a button's front since it last came.
    ready: [bool; 3],
    flash: [f32; 3],
    refused: [f32; 3],
    next_in: f32,
    /// A refusal's second rumble (seconds left).
    again: Option<f32>,
    open: bool,
    opened: f32,
    down_for: f32,
    who: Option<sim::SimId>,
    chart: Chart,
    /// The finger was before the map since it last came.
    poke_ready: bool,
    /// The note under the finger (`MapView::notes`).
    near_note: Option<usize>,
    chosen: Option<Label>,
    /// The drawn right index finger's end (the play space), as last known.
    pub(super) tip: Option<Vec3>,
    /// The empty right hand is to point this frame, for another's button
    /// (`shoulders`).
    pub(super) asked: bool,
}

/// Words drawn on dark glass: a map note's, an item's name.
pub(super) struct Label {
    note: MapNoteView,
    words: Handle<Image>,
    pane: Handle<Image>,
    /// How large the words are, in lines' heights.
    size: Vec2,
}

/// 0 at `from`, 1 at `to`, smooth between.
pub(super) fn between([from, to]: [f32; 2], at: f32) -> f32 {
    let t = ((at - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// How far the forearm at `arm` (its face +Z) is held up and looked at, by
/// a head at `head` facing `forward`.
fn looked_at(arm: &Transform, head: Vec3, forward: Vec3) -> f32 {
    let Some(to_head) = (head - arm.translation).try_normalize() else {
        return 0.0;
    };
    let turned = (arm.rotation * Vec3::Z).dot(to_head);
    let looked = forward.dot(-to_head);
    between(TURNED, turned) * between(LOOKED, looked)
}

/// The forearm's place under the left controller's aim pose: `commlink_back`
/// behind it, `commlink_roll` round the arm (clockwise looking down it from
/// behind) and `commlink_lift` out from it, facing out. Its +X is towards
/// the hand: the way a watch's face is read with the arm across the chest.
/// For a body with no arm drawn (else `Forearm::lay`).
fn on_arm(settings: &VrSettings) -> Transform {
    let up = NO_ARM_UP_M + settings.commlink_lift;
    let top = Transform::from_xyz(0.0, up, settings.commlink_back).with_rotation(
        Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2)
            * Quat::from_rotation_z(std::f32::consts::FRAC_PI_2),
    );
    Transform::from_rotation(Quat::from_rotation_z(-settings.commlink_roll.to_radians())) * top
}

/// Button `n`'s middle along the arm (metres), each `size` across.
fn along(n: usize, size: f32) -> f32 {
    (n as f32 - (BUTTONS.len() as f32 - 1.0) / 2.0) * size * (1.0 + GAP)
}

/// The finger's tip at `tip` (the arm's space, its middle 0) against button
/// `n`: whether it pushes it now, coming from over it (`ready`).
fn touch(ready: &mut bool, tip: Vec3, n: usize, size: f32) -> bool {
    let reach = size * (1.0 + GAP) / 2.0;
    let over = (tip.x - along(n, size)).abs() <= reach && tip.y.abs() <= reach;
    pushed(ready, over, tip.z, [FROM_M, PUSHED_M, DEEPEST_M])
}

/// A finger `height` before something, `over` it: whether it pushes it now,
/// from over the first of the heights to under the second and no deeper than
/// the third; once until it comes again.
fn pushed(ready: &mut bool, over: bool, height: f32, [from, to, deepest]: [f32; 3]) -> bool {
    if !over || height < deepest {
        *ready = false;
        return false;
    }
    if height >= from {
        *ready = true;
    }
    let pushes = *ready && height <= to;
    if pushes {
        *ready = false;
    }
    pushes
}

/// The finger at `tip` (the map's space, its middle 0) on a map `size`
/// large: whether it pushes the map now.
fn poke(ready: &mut bool, tip: Vec3, size: Vec2) -> bool {
    let half = size / 2.0 + NOTE_REACH_M;
    let over = tip.x.abs() <= half.x && tip.y.abs() <= half.y;
    pushed(ready, over, tip.z, [POKE_FROM_M, POKED_M, POKE_DEEPEST_M])
}

/// The map's point `at` (shares across and down) on a map `size` large, from
/// its middle; none outside it.
fn on_map([across, down]: [f32; 2], size: Vec2) -> Option<Vec2> {
    let inside = (0.0..=1.0).contains(&across) && (0.0..=1.0).contains(&down);
    inside.then(|| Vec2::new(across - 0.5, 0.5 - down) * size)
}

/// The note nearest `at` within a finger's reach.
fn note_at(notes: &[MapNoteView], at: Vec2, size: Vec2) -> Option<usize> {
    (notes.iter().enumerate())
        .filter_map(|(n, note)| Some((n, on_map(note.at, size)?.distance(at))))
        .filter(|(_, away)| *away <= NOTE_REACH_M)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(n, _)| n)
}

fn image(width: u32, height: u32, alpha: impl Fn(u32, u32) -> f32) -> Image {
    let mut rgba = Vec::with_capacity((width * height * 4) as usize);
    for y in 0..height {
        for x in 0..width {
            let shade = (alpha(x, y).clamp(0.0, 1.0) * 255.0).round() as u8;
            rgba.extend([255, 255, 255, shade]);
        }
    }
    let mut image = Image::new(
        Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        rgba,
        TextureFormat::Rgba8Unorm,
        RenderAssetUsages::RENDER_WORLD,
    );
    image.sampler = ImageSampler::linear();
    image
}

/// A picture of 128 by 128 from a shape over -1 to 1 (right, up).
fn shape(alpha: impl Fn(f32, f32) -> f32) -> Image {
    const SIDE: u32 = 128;
    let at = |n: u32| (n as f32 + 0.5) / SIDE as f32 * 2.0 - 1.0;
    image(SIDE, SIDE, |x, y| alpha(at(x), -at(y)))
}

/// Inside where `by` is above 0, its edge a texel or two soft.
fn edge(by: f32) -> f32 {
    (by * 40.0 + 0.5).clamp(0.0, 1.0)
}

/// How far (`x`, `y`) is outside a square to `half` with corners `round`.
fn square(x: f32, y: f32, half: f32, round: f32) -> f32 {
    let from = Vec2::new(x.abs(), y.abs()) - Vec2::splat(half - round);
    from.max(Vec2::ZERO).length() + from.max_element().min(0.0) - round
}

/// A button's plate: a faint pane, a bright rim, a glow inside it.
pub(super) fn plate_image() -> Image {
    shape(plate)
}

fn plate(x: f32, y: f32) -> f32 {
    let out = square(x, y, 0.92, 0.28);
    let pane = edge(-out) * 0.16;
    let glow = edge(-out) * 0.3 * (1.0 + out * 4.0).max(0.0);
    let rim = edge(0.05 - (out + 0.05).abs()) * 0.85;
    (pane + glow).max(rim)
}

/// A soft spot: where the map's light comes from.
fn glow(x: f32, y: f32) -> f32 {
    let near = (1.0 - x.hypot(y)).max(0.0);
    near * near * (0.55 + 0.45 * near)
}

/// The map's light (256 by 64: across, repeating; and from its point to the
/// map): rays of different strengths, brightest at the point, gone at the
/// map's middle.
fn rays() -> Image {
    let mut image = image(256, 64, |x, y| {
        let u = (x as f32 + 0.5) / 256.0 * std::f32::consts::TAU;
        let v = (y as f32 + 0.5) / 64.0;
        // Whole waves round, so that it repeats without a seam.
        let waves = [
            (3.0, 0.4, 0.5),
            (7.0, 1.9, 0.6),
            (13.0, 4.2, 0.5),
            (23.0, 0.7, 0.35),
        ];
        let sum: f32 = waves
            .iter()
            .map(|(times, from, strong)| (u * times + from).sin() * strong)
            .sum();
        let ray = 0.3 + 0.7 * (0.5 + sum * 0.42).clamp(0.0, 1.0).powf(1.6);
        let fade = 1.0 - v;
        ray * fade.powf(1.3) * (v * 24.0).min(1.0)
    });
    image.sampler = ImageSampler::Descriptor(bevy::image::ImageSamplerDescriptor {
        address_mode_u: bevy::image::ImageAddressMode::Repeat,
        ..bevy::image::ImageSamplerDescriptor::linear()
    });
    image
}

/// The player's arrow, pointing up.
fn arrow(x: f32, y: f32) -> f32 {
    let across = (0.85 - y) * 0.42;
    let notch = y - (-0.35 - x.abs() * 0.9);
    edge((across - x.abs()).min(notch).min(y + 0.95) * 0.6)
}

/// A party member's ring, and a map note's diamond.
fn ring(x: f32, y: f32) -> f32 {
    let from = x.hypot(y);
    edge(0.16 - (from - 0.7).abs()).max(edge(0.86 - from) * 0.25)
}

fn diamond(x: f32, y: f32) -> f32 {
    let from = x.abs() + y.abs();
    edge(0.12 - (from - 0.8).abs()).max(edge(0.32 - from))
}

/// The brightness of a texel (0 to 1), with what it covers.
fn bright(rgba: &[u8]) -> f32 {
    let [r, g, b, a] = [0, 1, 2, 3].map(|n| f32::from(rgba[n]) / 255.0);
    (r * 0.299 + g * 0.587 + b * 0.114) * a
}

/// An icon's picture as its brightness, the brightest all there. None of
/// one that is all dark.
fn outline(pixels: &Pixels) -> Option<Image> {
    let shades: Vec<f32> = pixels.rgba.chunks_exact(4).map(bright).collect();
    let most = shades.iter().copied().fold(0.0, f32::max);
    if most < 0.05 || shades.len() != (pixels.width * pixels.height) as usize {
        return None;
    }
    Some(image(pixels.width, pixels.height, |x, y| {
        shades[(y * pixels.width + x) as usize] / most
    }))
}

/// The game's icon `name` as a hologram's picture.
pub(super) fn picture(assets: &mut ui::assets::GuiAssets, name: &str) -> Option<Image> {
    let id = assets.texture(Source::Campaign, name)?;
    let mut image = outline(assets.pixels(id)?)?;
    // An item's icon is dark for the most: its darker parts lifted.
    for texel in image
        .data
        .iter_mut()
        .flat_map(|data| data.chunks_exact_mut(4))
    {
        texel[3] = ((f32::from(texel[3]) / 255.0).powf(ITEM_LIFT) * 255.0) as u8;
    }
    Some(image)
}

/// How much of the map's point `at` (shares across and down) the party has
/// explored, from cell to cell smoothly.
fn explored(fog: Option<&FogView>, at: Vec2) -> f32 {
    let Some(fog) = fog else { return 1.0 };
    let [columns, rows] = fog.cells;
    if columns == 0 || rows == 0 {
        return 1.0;
    }
    let point = at * Vec2::new(columns as f32, rows as f32) - 0.5;
    let base = point.floor();
    let part = point - base;
    let cell = |dx: f32, dy: f32| {
        let column = (base.x + dx).clamp(0.0, columns as f32 - 1.0) as usize;
        let row = (base.y + dy).clamp(0.0, rows as f32 - 1.0) as usize;
        f32::from(u8::from(
            fog.explored.get(row * columns + column) == Some(&true),
        ))
    };
    let top = cell(0.0, 0.0).lerp(cell(1.0, 0.0), part.x);
    let bottom = cell(0.0, 1.0).lerp(cell(1.0, 1.0), part.x);
    top.lerp(bottom, part.y)
}

/// The map's picture as a hologram: the part `used` of its width, its
/// brightness spread over what it has of dark and light, nothing of what is
/// not explored but a faint pane, and fine lines across; it fades out at
/// its edges.
fn hologram(pixels: &Pixels, used: f32, fog: Option<&FogView>) -> Option<Image> {
    let from_wide = ((pixels.width as f32 * used).round() as u32).clamp(1, pixels.width.max(1));
    let tall = pixels.height.max(1);
    if pixels.rgba.len() < (pixels.width * tall * 4) as usize {
        return None;
    }
    let width = from_wide.min(ACROSS);
    let height = (tall * width).div_ceil(from_wide).max(1);
    let shades: Vec<f32> = (0..height)
        .flat_map(|y| (0..width).map(move |x| (x, y)))
        .map(|(x, y)| {
            let (x, y) = (x * from_wide / width, y * tall / height);
            let at = ((y * pixels.width + x) * 4) as usize;
            bright(&pixels.rgba[at..at + 4])
        })
        .collect();
    let mut sorted = shades.clone();
    sorted.sort_by(f32::total_cmp);
    let share = |of: f32| sorted[((sorted.len() - 1) as f32 * of) as usize];
    let (dark, light) = (share(0.05), share(0.98));
    let spread = (light - dark).max(0.05);
    Some(image(width, height, |x, y| {
        let at = Vec2::new(
            (x as f32 + 0.5) / width as f32,
            (y as f32 + 0.5) / height as f32,
        );
        let shade = ((shades[(y * width + x) as usize] - dark) / spread).clamp(0.0, 1.0);
        let seen = explored(fog, at);
        let line = if y % 4 == 3 { 0.8 } else { 1.0 };
        let side = at.min(Vec2::ONE - at) * Vec2::new(width as f32 / height as f32, 1.0);
        let edge = between([0.0, 0.14], side.min_element());
        (0.012 + seen * (0.03 + 0.88 * shade.powf(0.8))) * line * edge
    }))
}

/// The first of `tags`' pictures in layout `name` that shows anything.
fn icon(assets: &mut ui::assets::GuiAssets, name: &str, tags: &[&str]) -> Option<Image> {
    let (gui, source) = assets.screen_layout(name).ok()?;
    let fills: Vec<String> = tags
        .iter()
        .filter_map(|tag| gui.find(tag))
        .flat_map(|control| {
            [
                &control.selected,
                &control.hilight_selected,
                &control.border,
                &control.hilight,
            ]
        })
        .flatten()
        .map(|border| border.fill.clone())
        .filter(|fill| !fill.is_empty())
        .collect();
    fills.iter().find_map(|fill| {
        let id = assets
            .texture(source, fill)
            .or_else(|| assets.texture(Source::Campaign, fill))?;
        let image = outline(assets.pixels(id)?)?;
        info!(target: "vr", "vr: Commlink: {}'s picture is {fill}", tags[0]);
        Some(image)
    })
}

impl Art {
    fn new(assets: &mut ui::assets::GuiAssets, images: &mut Assets<Image>) -> Art {
        let hud = ui::screens::hud::LAYOUT;
        let found = [
            icon(assets, ui::screens::tabs::BAR, &["LBLH_MAP", "BTN_MAP"])
                .or_else(|| icon(assets, hud, &["BTN_MAP"])),
            icon(assets, hud, &["TB_STEALTH"]),
            icon(assets, hud, &["TB_SOLO"]),
        ];
        // The game without one: a shape of the Commlink's own.
        let own: [fn(f32, f32) -> f32; 3] = [diamond, ring, arrow];
        let mut own = own.into_iter();
        let icons = found.map(|found| {
            let own = own.next().unwrap_or(ring);
            images.add(found.unwrap_or_else(|| {
                warn!("vr: Commlink: a button's picture is not in the game's files");
                shape(own)
            }))
        });
        Art {
            game: assets.game,
            plate: images.add(shape(plate)),
            glow: images.add(shape(glow)),
            rays: images.add(rays()),
            icons,
            arrow: images.add(shape(arrow)),
            member: images.add(shape(ring)),
            note: images.add(shape(diamond)),
        }
    }
}

impl Chart {
    /// The map read again: its picture made anew where that, or what is
    /// explored of it, changed. Whether there is one.
    fn read(
        &mut self,
        view: Option<MapView>,
        assets: &mut ui::assets::GuiAssets,
        images: &mut Assets<Image>,
    ) -> bool {
        let Some((view, name)) = view.and_then(|view| {
            let name = view.picture.clone()?;
            Some((view, name))
        }) else {
            *self = Chart::default();
            return false;
        };
        let same = self.picture.is_some()
            && self.view.as_ref().is_some_and(|was| {
                was.picture == view.picture && was.used == view.used && was.fog == view.fog
            });
        if !same {
            let made = assets
                .texture(Source::Campaign, &name)
                .and_then(|id| hologram(assets.pixels(id)?, view.used, view.fog.as_ref()));
            let Some(made) = made else {
                *self = Chart::default();
                return false;
            };
            self.tall = made.height() as f32 / made.width().max(1) as f32;
            self.picture = Some(images.add(made));
        }
        self.view = Some(view);
        true
    }
}

impl Label {
    /// `words` alone.
    pub(super) fn of(
        words: &[u8],
        assets: &mut ui::assets::GuiAssets,
        images: &mut Assets<Image>,
    ) -> Option<Label> {
        let note = MapNoteView {
            text: words.to_vec(),
            ..MapNoteView::default()
        };
        Label::new(&note, assets, images)
    }

    /// How tall its pane is with lines `line` metres high.
    pub(super) fn tall(&self, line: f32) -> f32 {
        (self.size.y + 2.0 * ROOM) * line
    }

    /// Its pane and words, their middle at `middle` where `at` is, showing
    /// `alpha`.
    pub(super) fn panel(
        &self,
        at: vr::HoloAt,
        middle: Vec3,
        line: f32,
        scheme: Scheme,
        alpha: f32,
    ) -> [vr::Holo; 2] {
        let words = self.size * line;
        let quad = |image: &Handle<Image>, before: f32, size: Vec2, color| vr::Holo {
            image: image.clone(),
            color,
            at,
            place: Transform::from_translation(middle + Vec3::Z * before),
            size,
        };
        [
            // Dark glass in the hologram's colour: the words are read over
            // bright parts too.
            quad(
                &self.pane,
                0.0,
                words + 2.0 * ROOM * line,
                tinted(scheme.base * 0.16, alpha * 0.85),
            ),
            quad(&self.words, 0.002, words, tinted(scheme.lit, alpha)),
        ]
    }

    /// `note`'s words in the map page's own font; none without any.
    fn new(
        note: &MapNoteView,
        assets: &mut ui::assets::GuiAssets,
        images: &mut Assets<Image>,
    ) -> Option<Label> {
        let page = assets.screen_layout("map").ok();
        let source = page
            .as_ref()
            .map_or(ui::skin::Source::Campaign, |page| page.1);
        let name = (page.as_ref())
            .and_then(|(gui, _)| gui.find("LBL_MapNote"))
            .and_then(|label| Some(label.text.as_ref()?.font.clone()))
            .filter(|font| !font.is_empty())
            .unwrap_or_else(|| "dialogfont16x16".into());
        let mut painter = ui::paint::Painter::new(assets, ui::paint::Palette::k1());
        painter.source = source;
        // As large as it is drawn, the larger letters read where there are any.
        let own = painter.font_at(&name, 1.0)?.1.line_height().max(1.0);
        let large = LINE_PX / own;
        let (_, font) = painter.font_at(&name, large)?;
        let line = font.line_height().max(1.0);
        let lines = ui::paint::wrap(&font, &note.text, line * WIDEST);
        let wide = (lines.iter().take(LINES))
            .map(|words| font.measure(words))
            .fold(0.0, f32::max);
        if wide <= 0.0 {
            return None;
        }
        let size = Vec2::new(wide.ceil() + 2.0, line * lines.len().min(LINES) as f32);
        let mut list = ui::draw::DrawList {
            size: (size.x, size.y),
            ..ui::draw::DrawList::default()
        };
        let (left, top) = (1, 8);
        painter.text_sized(
            (&name, large),
            &note.text,
            [1.0, 0.0, size.x, size.y + 0.5],
            left | top,
            [1.0; 4],
            &mut list,
        );
        let (width, height) = (size.x.ceil() as u32, size.y.ceil() as u32);
        let assets: &ui::assets::GuiAssets = assets;
        let drawn = ui::raster::raster(&list, &|id| assets.pixels(id), width, height, [0; 4]);
        let pixels = Pixels {
            width,
            height,
            rgba: drawn,
            shape: true,
        };
        let size = size / line;
        Some(Label {
            note: note.clone(),
            words: images.add(outline(&pixels)?),
            pane: images.add(pane(size + 2.0 * ROOM)),
            size,
        })
    }

    /// Its quads beside the note's mark at `at` on a map `map` large, its
    /// words and pane `alpha` there: towards the map's middle, never over
    /// its upper or lower edge.
    fn quads(&self, at: Vec2, map: Vec2, scheme: Scheme, alpha: f32) -> [vr::Holo; 2] {
        let line = map.x * LINE;
        let pane = (self.size + 2.0 * ROOM) * line;
        let away = map.x * NOTE * NOTE_CHOSEN / 2.0 + line * 0.25 + pane.x / 2.0;
        let side = if at.x > 0.0 { -1.0 } else { 1.0 };
        let room = ((map.y - pane.y) / 2.0).max(0.0);
        let middle = Vec3::new(at.x + side * away, at.y.clamp(-room, room), 0.006);
        self.panel(vr::HoloAt::Above, middle, line, scheme, alpha)
    }
}

/// A pane `size` large (in lines' heights), its corners round.
fn pane(size: Vec2) -> Image {
    const LINE: f32 = 32.0;
    let pixels = (size * LINE).max(Vec2::ONE).ceil();
    let half = pixels / 2.0;
    let round = (LINE * 0.35).min(half.min_element());
    image(pixels.x as u32, pixels.y as u32, |x, y| {
        let from = (Vec2::new(x as f32, y as f32) + 0.5 - half).abs() - (half - round);
        let out = from.max(Vec2::ZERO).length() + from.max_element().min(0.0) - round;
        (0.5 - out).clamp(0.0, 1.0)
    })
}

/// `color` showing `alpha` of itself.
pub(super) fn tinted(color: Vec3, alpha: f32) -> LinearRgba {
    LinearRgba::new(color.x, color.y, color.z, alpha.clamp(0.0, 1.0))
}

/// The map's quads, `width` metres across, showing `alpha` of itself.
fn chart_quads(
    art: &Art,
    chart: &Chart,
    scheme: Scheme,
    (width, alpha): (f32, f32),
    (near, chosen): (Option<usize>, Option<&Label>),
) -> Vec<vr::Holo> {
    let (Some(view), Some(picture)) = (&chart.view, &chart.picture) else {
        return Vec::new();
    };
    let size = Vec2::new(width, width * chart.tall);
    let quad = |image: &Handle<Image>, at: Vec2, size: Vec2, spin: f32, color| vr::Holo {
        image: image.clone(),
        color,
        at: vr::HoloAt::Above,
        place: Transform::from_translation(at.extend(0.0))
            .with_rotation(Quat::from_rotation_z(-spin)),
        size,
    };
    let on = |at: [f32; 2]| on_map(at, size);
    let mark = |image: &Handle<Image>, at: Vec2, share: f32, spin: f32, color: Vec3| {
        let color = tinted(color, (alpha * 1.4).min(1.0));
        quad(image, at, Vec2::splat(width * share), spin, color)
    };
    let mut quads = vec![quad(
        picture,
        Vec2::ZERO,
        size,
        0.0,
        tinted(scheme.base, alpha),
    )];
    for (n, note) in view.notes.iter().enumerate() {
        let Some(at) = on(note.at) else { continue };
        let grown = if chosen.is_some_and(|chosen| chosen.note == *note) {
            NOTE_CHOSEN
        } else if near == Some(n) {
            NOTE_NEAR
        } else {
            1.0
        };
        quads.push(mark(&art.note, at, NOTE * grown, 0.0, scheme.lit));
    }
    let party = view.party.iter().filter_map(|at| on(*at));
    quads.extend(party.map(|at| mark(&art.member, at, MEMBER, 0.0, scheme.lit)));
    if let Some((at, spin)) = view.player
        && let Some(at) = on(at)
    {
        quads.push(mark(&art.arrow, at, ARROW, spin, scheme.lit));
    }
    if let Some(chosen) = chosen
        && let Some(at) = on(chosen.note.at)
    {
        quads.extend(chosen.quads(at, size, scheme, (alpha * 1.4).min(1.0)));
    }
    quads
}

/// The Commlink each frame: whether the arm is looked at, the finger on its
/// buttons, what they do, and what is drawn.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(super) fn commlink(
    settings: Res<VrSettings>,
    (held, classic, claim, two_handed, replies, movie): (
        Option<Res<crate::play_view::OwnHeld>>,
        Res<super::classic::ClassicVr>,
        Res<vr::PointerClaim>,
        Res<super::hands::TwoHanded>,
        Option<Res<crate::dialogue_view::ReplyInput>>,
        Option<Res<crate::movie_view::Showing>>,
    ),
    (eyes, aims): (
        Query<&Transform, (With<vr::XrCamera>, Without<super::VrHudCamera>)>,
        Query<
            (&Transform, &vr::Tracked, Has<vr::RightAim>),
            Or<(With<vr::RightAim>, With<vr::LeftAim>)>,
        >,
    ),
    (presented, own, swap, scene): (
        Option<Res<crate::sim_host::PresentedSnapshot>>,
        Option<Res<crate::sim_host::OwnSeat>>,
        Option<Res<crate::sim_host::SceneSwap>>,
        Option<Res<crate::scene::SceneContent>>,
    ),
    (arms, places, roots, mut limbs, mut pointing): (
        Res<super::body::BodyArms>,
        Query<&GlobalTransform>,
        Query<Entity, With<vr::XrTrackingRoot>>,
        Local<super::body::ByBody<Option<Limbs>>>,
        ResMut<super::body::Pointing>,
    ),
    (mut stealth, mut solo, mut haptics, mut holograms, over): (
        ResMut<crate::combat_modes::StealthToggleLatch>,
        ResMut<crate::leader_view::SoloAsked>,
        ResMut<vr::VrHaptics>,
        ResMut<vr::VrHolograms>,
        Res<vr::HologramOver>,
    ),
    mut ui: Option<ResMut<crate::ui_view::Ui>>,
    mut images: ResMut<Assets<Image>>,
    time: Res<Time>,
    mut link: ResMut<Commlink>,
) {
    let link = &mut *link;
    let dt = time.delta_secs();
    let asked = std::mem::take(&mut link.asked);
    link.tip = None;
    // As `leader_view::busy` has it, whose `Ui` is taken here for its assets.
    let busy = claim.0
        || ui.as_ref().is_some_and(|ui| ui.stack.is_open())
        || replies.is_some_and(|replies| replies.active)
        || movie.is_some_and(|showing| showing.0);
    let first_person = held.as_ref().is_some_and(|held| held.body.is_some());
    let on = settings.commlink >= 0.5 && !classic.on;
    let body = presented.as_ref().zip(own.as_ref()).and_then(|(at, own)| {
        let snapshot = at.0.current();
        let body = snapshot.body(own.0)?;
        body.fighter
            .as_ref()?
            .alive()
            .then_some((snapshot, own.0, body.id))
    });
    let (Some((snapshot, seat, who)), Some(ui)) = (body, ui.as_deref_mut()) else {
        link.open = false;
        clear(&mut holograms);
        return;
    };
    // A menu or a conversation only hides it; anything else that takes the
    // character's eyes away closes the map too, and so does another leader.
    if !on || !(first_person || busy) || link.who != Some(who) {
        link.open = false;
        link.opened = 0.0;
        link.shown = 0.0;
        link.who = Some(who);
    }
    if !on || !first_person || busy {
        link.ready = [false; 3];
        clear(&mut holograms);
        return;
    }
    let mut hands = [None; 2];
    for (pose, tracked, right) in &aims {
        if tracked.0 {
            hands[usize::from(!right)] = Some(*pose);
        }
    }
    let count = eyes.iter().count();
    if count == 0 {
        clear(&mut holograms);
        return;
    }
    let head = eyes.iter().map(|eye| eye.translation).sum::<Vec3>() / count as f32;
    let forward = eyes
        .iter()
        .map(|eye| eye.rotation * Vec3::NEG_Z)
        .sum::<Vec3>()
        .normalize_or(Vec3::NEG_Z);

    // The drawn body's forearm and index finger, as last drawn: the arms
    // are posed after this, and both a frame old they still fit together.
    let kotor = held.as_ref().and_then(|held| held.kotor.as_ref());
    let limbs = kotor.filter(|_| arms.shown).and_then(|(model, nodes)| {
        let ir = &scene.as_ref()?.0.models.get(*model)?.ir;
        let limbs = limbs.of(*model, nodes, || Limbs::of(ir))?.as_ref()?;
        Some((limbs, nodes))
    });
    let root = roots.single().ok().and_then(|root| places.get(root).ok());
    let bone = |nodes: &[Entity], node: usize| {
        let entity = *nodes.get(node)?;
        Some((entity, root?, places.get(entity).ok()?))
    };
    let size = settings.commlink_size;
    let row = Vec2::new(along(2, size) * 2.0 + size, size);
    let back = settings.commlink_back - WRIST_M;
    let on_body = limbs.and_then(|(limbs, nodes)| {
        let forearm = &limbs.forearm;
        // As far from the wrist on a forearm drawn longer or shorter.
        let back = back - forearm.long * (settings.forearm_length - 1.0);
        let roll = settings.commlink_roll.to_radians();
        let place = forearm.lay(back, roll, row, settings.commlink_lift);
        let (entity, root, at) = bone(nodes, forearm.node)?;
        let now = vr::on_bone(&root.affine(), &at.affine(), &place)?;
        let node = Some(entity);
        Some((vr::ArmPlace { node, place }, now))
    });
    // The arm looked at, and lowered. One lost from sight keeps what it had.
    let (place, arm) = match on_body {
        Some((place, now)) => (place, hands[1].map(|_| now)),
        None => {
            let place = on_arm(&settings);
            let arm = hands[1].map(|aim| aim * place);
            (vr::ArmPlace { node: None, place }, arm)
        }
    };
    if let Some(arm) = &arm {
        let wanted = if two_handed.0 {
            0.0
        } else {
            looked_at(arm, head, forward)
        };
        link.shown += (wanted - link.shown) * (1.0 - (-SHOWS * dt).exp());
    }
    let low = hands[1].is_some_and(|aim| head.y - aim.translation.y > settings.commlink_drop);
    link.down_for = if low { link.down_for + dt } else { 0.0 };
    if link.open && link.down_for >= DOWN_S {
        info!(target: "vr", "vr: Commlink: the arm lowered closes the map");
        link.open = false;
    }

    // What each button may do and shows.
    let hud = ui.vm.hud.as_ref();
    let hidden = hud.is_some_and(|hud| hud.stealth);
    let may_hide = hidden || hud.is_some_and(|hud| hud.can_stealth);
    let lit = [link.open, hidden, snapshot.solo];

    let Some(assets) = ui.assets.as_mut() else {
        clear(&mut holograms);
        return;
    };
    if link.art.as_ref().is_none_or(|art| art.game != assets.game) {
        link.art = Some(Art::new(assets, &mut images));
    }
    let scheme = Scheme::of(settings.commlink_color, assets.game);
    let mut read = |chart: &mut Chart, images: &mut Assets<Image>| {
        let map = scene.as_ref().and_then(|scene| scene.0.map.as_ref());
        let view = swap
            .as_ref()
            .and_then(|swap| crate::map_view::page(assets, map, &swap.level, snapshot, seat));
        chart.read_in = READ_S;
        chart.read(view, assets, images)
    };

    // The finger.
    link.next_in = (link.next_in - dt).max(0.0);
    for n in 0..BUTTONS.len() {
        link.flash[n] = (link.flash[n] - dt).max(0.0);
        link.refused[n] = (link.refused[n] - dt).max(0.0);
    }
    let mut buzz = |hand, amplitude, seconds| {
        haptics.0.push(vr::Pulse {
            hand,
            amplitude,
            seconds,
        });
    };
    if let Some(left) = link.again {
        link.again = (left > dt).then_some(left - dt);
        if link.again.is_none() {
            buzz(0, 0.6, 0.06);
        }
    }
    let holds = held.as_ref().is_some_and(|held| held.hands[0].is_some());
    // The drawn index finger's end, and closed round a weapon whichever of
    // its joints is lowest over the arm; else where a finger would be.
    let finger = limbs.and_then(|(limbs, nodes)| {
        let finger = limbs.finger.as_ref()?;
        let joints: Option<Vec<_>> = (finger.joints.iter())
            .map(|(node, rest)| Some((bone(nodes, *node)?, *rest)))
            .collect();
        let joints = joints?;
        let ((_, root, last), _) = *joints.last()?;
        let into = root.affine().inverse();
        let mut points = vec![into.transform_point3(last.transform_point(finger.end))];
        if holds {
            let at = |((_, _, at), _): &((_, _, &GlobalTransform), _)| at.translation();
            points.extend(joints.iter().map(at).map(|at| into.transform_point3(at)));
        }
        let turns: Vec<(Entity, Quat)> = (joints.iter())
            .map(|((entity, ..), rest)| (*entity, *rest))
            .collect();
        Some((points, turns))
    });
    // Against something at `to`, its face +Z: the finger's lowest point.
    let against = |to: Transform| {
        let aim = hands[0]?;
        let reach = if holds { TIP_CLOSED_M } else { TIP_OPEN_M };
        let points = match &finger {
            Some((points, _)) => points.clone(),
            None => vec![aim.transform_point(Vec3::NEG_Z * reach)],
        };
        points
            .into_iter()
            .map(|at| to.rotation.inverse() * (at - to.translation))
            .min_by(|a, b| a.z.total_cmp(&b.z))
    };
    let tip = arm.and_then(against);
    let chart_tip = (over.0)
        .filter(|_| link.open && link.opened >= 1.0 && arm.is_some() && !two_handed.0)
        .and_then(against);
    // The empty hand near the buttons, or the map, points.
    let near = |to: Option<Vec3>| {
        (hands[0].zip(to)).is_some_and(|(aim, to)| aim.translation.distance(to) < POINTS_M)
    };
    let near_map = link.open && near(over.0.map(|over| over.translation));
    let near_arm = link.shown > 0.3 && near(arm.map(|arm| arm.translation));
    let points = !holds && (near_arm || near_map || asked);
    link.tip = finger.as_ref().map(|(points, _)| points[0]);
    let wanted = if points { 1.0 } else { 0.0 };
    let turn = pointing.1 + (wanted - pointing.1) * (1.0 - (-SHOWS * dt).exp());
    pointing.1 = if turn < 0.01 { 0.0 } else { turn };
    pointing.0 = finger.map_or_else(Vec::new, |(_, turns)| turns);
    let tip = tip.filter(|_| link.shown >= READY);
    if tip.is_none() {
        link.ready = [false; 3];
    }
    for (n, button) in BUTTONS.into_iter().enumerate() {
        let Some(tip) = tip else { continue };
        if !touch(&mut link.ready[n], tip, n, size) || link.next_in > 0.0 {
            continue;
        }
        link.next_in = NEXT_S;
        let done = match button {
            Button::Map if link.open => {
                link.open = false;
                true
            }
            Button::Map => {
                link.open = read(&mut link.chart, &mut images);
                link.open
            }
            Button::Stealth => {
                if may_hide {
                    stealth.request_toggle();
                }
                may_hide
            }
            // The host's alone (`leader_view`).
            Button::Solo => {
                let may = seat == sim::Seat(0);
                solo.0 |= may;
                may
            }
        };
        info!(target: "vr", "vr: Commlink: {button:?} pushed, done: {done}");
        if done {
            link.flash[n] = FLASH_S;
            buzz(0, 0.8, 0.05);
            buzz(1, 0.3, 0.05);
        } else {
            link.refused[n] = REFUSED_S;
            link.again = Some(AGAIN_S);
            buzz(0, 0.6, 0.06);
        }
    }

    // The map read again now and then, for as long as it shows.
    link.chart.read_in -= dt;
    if link.open && link.chart.read_in <= 0.0 && !read(&mut link.chart, &mut images) {
        link.open = false;
    }
    // The finger on the map's notes.
    let map = Vec2::new(1.0, link.chart.tall) * settings.commlink_map;
    let notes = (link.chart.view.as_ref()).map_or(&[][..], |view| &view.notes[..]);
    if !link.open
        || link
            .chosen
            .as_ref()
            .is_some_and(|was| !notes.contains(&was.note))
    {
        link.chosen = None;
    }
    let near_note = chart_tip
        .filter(|tip| (POKE_DEEPEST_M..NOTE_NEAR_M).contains(&tip.z))
        .and_then(|tip| note_at(notes, tip.truncate(), map));
    if near_note != link.near_note {
        link.near_note = near_note;
        if near_note.is_some() {
            buzz(0, 0.15, 0.01);
        }
    }
    match chart_tip {
        Some(tip) if poke(&mut link.poke_ready, tip, map) => {
            let note = near_note.map(|n| notes[n].clone());
            let was = link.chosen.take().map(|was| was.note);
            // The one shown pushed again, or no note pushed: none shown.
            let next = note.filter(|note| was.as_ref() != Some(note));
            if next.is_some() || was.is_some() {
                buzz(0, 0.6, 0.04);
            }
            link.chosen = next.and_then(|note| Label::new(&note, assets, &mut images));
        }
        Some(_) => {}
        None => link.poke_ready = false,
    }
    let step = dt / OPENS_S;
    link.opened = if link.open {
        (link.opened + step).min(1.0)
    } else {
        (link.opened - step).max(0.0)
    };

    let Some(art) = &link.art else { return };
    let mut quads = Vec::new();
    // The buttons, where the left hand is seen.
    let clear_of = settings
        .commlink_rest
        .lerp(settings.commlink_solid, link.shown);
    for (n, on) in lit.into_iter().enumerate() {
        if arm.is_none() || two_handed.0 {
            break;
        }
        let at = along(n, size);
        let over = tip.filter(|tip| {
            (tip.x - at).abs() <= size * 0.6 && tip.y.abs() <= size * 0.6 && tip.z > DEEPEST_M
        });
        let near = over.map_or(0.0, |tip| 1.0 - (tip.z / NEAR_M).clamp(0.0, 1.0));
        let sunk = over.map_or(0.0, |tip| (FROM_M - tip.z).clamp(0.0, SINKS_M));
        let flash = link.flash[n] / FLASH_S;
        let refused = link.refused[n] / REFUSED_S;
        let glow = flash.max(near * 0.6).max(if on { 0.75 } else { 0.0 });
        let color = (scheme.base.lerp(scheme.lit, glow)).lerp(RED, refused.min(1.0));
        let alpha = if on { clear_of.max(0.3) } else { clear_of };
        let alpha = alpha + (1.0 - alpha) * flash.max(refused) * 0.8;
        let quad = |image: &Handle<Image>, side: f32, up: f32, alpha: f32| vr::Holo {
            image: image.clone(),
            color: tinted(color, alpha),
            at: vr::HoloAt::Arm,
            place: Transform::from_xyz(at, 0.0, up - sunk),
            size: Vec2::splat(side),
        };
        quads.push(quad(&art.plate, size, 0.0, alpha));
        quads.push(quad(&art.icons[n], size * ICON, 0.001, alpha));
        // Where the finger comes down: a ring that closes as it nears.
        if let Some(tip) = over.filter(|tip| (0.0..NEAR_M).contains(&tip.z)) {
            quads.push(vr::Holo {
                image: art.member.clone(),
                color: tinted(scheme.lit, near * 0.7),
                at: vr::HoloAt::Arm,
                place: Transform::from_xyz(tip.x, tip.y, 0.002),
                size: Vec2::splat(size * (0.25 + tip.z / NEAR_M)),
            });
        }
    }
    let mut beam = None;
    if link.opened > 0.0 && arm.is_some() && !two_handed.0 {
        // The light from the map's button, with a slight unrest.
        let now = time.elapsed_secs_wrapped();
        let unrest = 0.94 + 0.04 * (now * 9.1).sin() + 0.02 * (now * 23.7).sin();
        let strong = settings.commlink_beam * link.opened * unrest;
        let from = Vec3::new(along(0, size), 0.0, 0.002);
        if strong > 0.0 && link.chart.picture.is_some() {
            quads.push(vr::Holo {
                image: art.glow.clone(),
                color: tinted(scheme.lit, strong * 1.3),
                at: vr::HoloAt::Arm,
                place: Transform::from_translation(from),
                size: Vec2::splat(size * 1.5),
            });
            beam = Some(vr::Beam {
                image: art.rays.clone(),
                color: tinted(scheme.base, strong),
                from,
                width: settings.commlink_map * 0.96,
            });
        }
        let look = (
            settings.commlink_map,
            settings.commlink_map_solid * link.opened * unrest,
        );
        let marked = (link.near_note, link.chosen.as_ref());
        quads.extend(chart_quads(art, &link.chart, scheme, look, marked));
    }
    let above = settings.commlink_map_up + settings.commlink_map * link.chart.tall / 2.0;
    holograms.quads = quads;
    holograms.arm = place;
    holograms.beam = beam;
    holograms.above = above;
    holograms.tested = settings.wrist_hidden >= 0.5;
}

fn clear(holograms: &mut ResMut<vr::VrHolograms>) {
    if !holograms.quads.is_empty() || holograms.beam.is_some() {
        holograms.quads.clear();
        holograms.beam = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: f32 = 0.035;

    fn pushes(way: &[Vec3], n: usize) -> usize {
        let mut ready = false;
        way.iter()
            .filter(|tip| touch(&mut ready, **tip, n, SIZE))
            .count()
    }

    #[test]
    fn a_push_counts_once_and_only_from_above() {
        let at = |z| Vec3::new(along(1, SIZE), 0.0, z);
        let down = [at(0.05), at(0.02), at(0.01), at(0.0), at(-0.02), at(-0.01)];
        assert_eq!(pushes(&down, 1), 1);
        assert_eq!(pushes(&down, 0), 0, "the button beside it is not pushed");
        // Fast: from over it to under it between two frames.
        assert_eq!(pushes(&[at(0.06), at(-0.04)], 1), 1);
        // Lifted and pushed again.
        let twice = [at(0.05), at(0.0), at(0.01), at(0.0), at(0.03), at(0.0)];
        assert_eq!(pushes(&twice, 1), 2);
        // Up through the arm from below, or in from the side: none.
        assert_eq!(pushes(&[at(-0.2), at(-0.05), at(0.0), at(0.01)], 1), 0);
        let side = Vec3::new(along(1, SIZE), 0.2, 0.0);
        assert_eq!(pushes(&[side, at(0.0)], 1), 0);
    }

    #[test]
    fn the_buttons_show_with_the_arm_held_as_a_watch_is_read() {
        let settings = VrSettings::default();
        let head = Vec3::new(0.0, 1.7, 0.0);
        // The left arm across the chest, the back of the hand up: the
        // controller points to the right.
        let aim = Transform::from_xyz(0.1, 1.35, -0.32)
            .with_rotation(Quat::from_rotation_y(-std::f32::consts::FRAC_PI_2));
        let arm = aim * on_arm(&settings);
        let looking = (arm.translation - head).normalize();
        assert!(looked_at(&arm, head, looking) > 0.9);
        // Read upright: its right to the player's right, its top away.
        assert!((arm.rotation * Vec3::X).x > 0.99);
        assert!((arm.rotation * Vec3::Y).z < -0.99);
        assert!((arm.rotation * Vec3::Z).y > 0.99);
        // Looked past, or the arm turned over: gone.
        assert!(looked_at(&arm, head, Vec3::NEG_Z) < READY / 2.0);
        let over = aim.with_rotation(aim.rotation * Quat::from_rotation_z(std::f32::consts::PI));
        assert_eq!(looked_at(&(over * on_arm(&settings)), head, looking), 0.0);
        // Hanging at the side.
        let side = Transform::from_xyz(-0.25, 0.95, 0.0)
            .with_rotation(Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2 * 0.8));
        assert!(looked_at(&(side * on_arm(&settings)), head, Vec3::NEG_Z) < 0.05);
    }

    fn shade(image: &Image, x: u32, y: u32) -> u8 {
        image.data.as_ref().unwrap()[((y * image.width() + x) * 4 + 3) as usize]
    }

    #[test]
    fn the_maps_picture_keeps_only_its_brightness_and_what_is_explored() {
        // Dark on the left, a bright yellow room on the right.
        let (width, height) = (512, 256);
        let rgba = (0..width * height)
            .flat_map(|n| {
                if n % width > 220 {
                    [220, 200, 40, 255]
                } else {
                    [10, 12, 20, 255]
                }
            })
            .collect();
        let pixels = Pixels {
            width,
            height,
            rgba,
            shape: false,
        };
        let whole = hologram(&pixels, 440.0 / 512.0, None).unwrap();
        assert_eq!((whole.width(), whole.height()), (440, 256));
        assert!(shade(&whole, 330, 100) > 200);
        assert!(shade(&whole, 100, 100) < 60);
        let data = whole.data.as_ref().unwrap();
        assert!(
            data.chunks_exact(4).all(|p| p[..3] == [255; 3]),
            "one colour"
        );
        // Only the upper half explored.
        let fog = FogView {
            cells: [4, 2],
            explored: vec![true, true, true, true, false, false, false, false],
        };
        let half = hologram(&pixels, 440.0 / 512.0, Some(&fog)).unwrap();
        assert!(shade(&half, 330, 30) > 200);
        assert!(shade(&half, 330, 230) < 30);
    }

    #[test]
    fn a_push_on_the_map_takes_the_nearest_note() {
        let map = Vec2::new(0.28, 0.16);
        let note = |at| MapNoteView {
            at,
            text: b"Shadowlands".to_vec(),
        };
        let notes = [note([0.5, 0.5]), note([0.6, 0.5]), note([1.2, 0.5])];
        assert_eq!(note_at(&notes, Vec2::new(0.004, 0.0), map), Some(0));
        assert_eq!(note_at(&notes, Vec2::new(0.02, 0.0), map), Some(1));
        assert_eq!(note_at(&notes, Vec2::new(-0.1, 0.0), map), None);
        let pokes = |way: &[Vec3]| {
            let mut ready = false;
            (way.iter())
                .filter(|tip| poke(&mut ready, **tip, map))
                .count()
        };
        let at = |z| Vec3::new(0.05, 0.02, z);
        assert_eq!(pokes(&[at(0.05), at(0.01), at(-0.01), at(-0.02)]), 1);
        assert_eq!(pokes(&[at(-0.1), at(-0.02), at(0.0)]), 0, "from behind");
        assert_eq!(pokes(&[at(0.05) + Vec3::X * 0.3, at(-0.01)]), 0);
    }

    #[test]
    fn a_notes_words_stand_beside_it_within_the_maps_height() {
        let label = Label {
            note: MapNoteView::default(),
            words: Handle::default(),
            pane: Handle::default(),
            size: Vec2::new(8.0, 2.0),
        };
        let map = Vec2::new(0.28, 0.16);
        for at in [[0.05, 0.02], [0.95, 0.98], [0.4, 0.5]] {
            let mark = on_map(at, map).unwrap();
            let [pane, words] = label.quads(mark, map, BLUE, 1.0);
            let away = (pane.place.translation.x - mark.x).abs() - pane.size.x / 2.0;
            assert!(away > map.x * NOTE / 2.0, "clear of its mark: {away}");
            let edge = pane.place.translation.y.abs() + pane.size.y / 2.0;
            assert!(edge <= map.y / 2.0 + 1e-6);
            assert!(words.size.x < pane.size.x && words.size.y < pane.size.y);
            assert!(words.place.translation.z > pane.place.translation.z);
        }
    }

    #[test]
    fn the_map_has_no_rim() {
        let pixels = Pixels {
            width: 512,
            height: 256,
            rgba: [200, 200, 200, 255].repeat(512 * 256),
            shape: false,
        };
        let map = hologram(&pixels, 1.0, None).unwrap();
        for (x, y) in [(0, 100), (511, 100), (200, 0), (200, 255)] {
            assert!(shade(&map, x, y) < 12, "{x} {y}");
        }
    }

    #[test]
    fn the_colour_is_the_games_own_or_the_one_chosen() {
        use vfs::Game::{Kotor1, Kotor2};
        assert_eq!(Scheme::of(0.0, Kotor1), BLUE);
        assert_eq!(Scheme::of(0.0, Kotor2), GREEN);
        for game in [Kotor1, Kotor2] {
            assert_eq!(Scheme::of(1.0, game), BLUE);
            assert_eq!(Scheme::of(2.0, game), GREEN);
        }
    }

    #[test]
    fn the_light_repeats_across_and_ends_at_the_map() {
        let light = rays();
        let row = |y: u32| {
            (0..256)
                .map(|x| u32::from(shade(&light, x, y)))
                .sum::<u32>()
        };
        assert!(row(8) > row(30) && row(30) > row(55));
        assert!(row(63) < 256 * 4, "{}", row(63));
        assert!(
            shade(&light, 0, 8).abs_diff(shade(&light, 255, 8)) < 20,
            "no seam"
        );
    }

    #[test]
    fn an_icon_all_dark_is_no_icon() {
        let icon = |rgba: [u8; 4]| Pixels {
            width: 2,
            height: 1,
            rgba: [rgba, [0, 0, 0, 255]].concat(),
            shape: false,
        };
        assert!(outline(&icon([0, 0, 0, 255])).is_none());
        assert!(outline(&icon([255, 255, 255, 0])).is_none(), "seen through");
        let lit = outline(&icon([120, 120, 40, 255])).unwrap();
        assert_eq!((shade(&lit, 0, 0), shade(&lit, 1, 0)), (255, 0));
    }

    #[test]
    fn the_systems_parameters_do_not_clash() {
        let mut world = World::new();
        IntoSystem::into_system(commlink).initialize(&mut world);
    }

    #[test]
    fn the_shapes_are_there() {
        for (name, shape) in [
            ("plate", shape(plate)),
            ("arrow", shape(arrow)),
            ("ring", shape(ring)),
            ("diamond", shape(diamond)),
        ] {
            let data = shape.data.unwrap();
            let covered = data.chunks_exact(4).filter(|p| p[3] > 100).count();
            assert!((400..14_000).contains(&covered), "{name}: {covered}");
            assert_eq!(data[3], 0, "{name}: its corner is clear");
        }
    }

    /// The map's marks lie where the map page has them.
    #[test]
    fn the_maps_marks_lie_on_their_places() {
        let art = Art {
            game: vfs::Game::Kotor1,
            plate: Handle::default(),
            glow: Handle::default(),
            rays: Handle::default(),
            icons: Default::default(),
            arrow: Handle::default(),
            member: Handle::default(),
            note: Handle::default(),
        };
        let chart = Chart {
            view: Some(MapView {
                player: Some(([1.0, 0.0], 0.5)),
                party: vec![[0.5, 0.5], [1.4, 0.5]],
                ..MapView::default()
            }),
            picture: Some(Handle::default()),
            tall: 0.5,
            read_in: 0.0,
        };
        let quads = chart_quads(&art, &chart, BLUE, (0.4, 0.7), (None, None));
        assert_eq!(quads.len(), 3, "the picture, one member on it, the arrow");
        assert_eq!(quads[0].size, Vec2::new(0.4, 0.2));
        assert_eq!(quads[1].place.translation, Vec3::ZERO);
        let arrow = quads[2].place;
        assert!(arrow.translation.distance(Vec3::new(0.2, 0.1, 0.0)) < 1e-6);
        // Turned clockwise, as the page's.
        assert!((arrow.rotation * Vec3::Y).x > 0.0);
    }
}
