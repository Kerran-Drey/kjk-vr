//! The headset in play (`vr` feature).
//!
//! The play space stands at the scene camera, which in first person (F1)
//! is the player's eyes (in third person the headset floats at the chase
//! camera). It faces where the character faces whenever the camera cuts
//! (a load, an area's start, F1) or the runtime recentres (the Meta button
//! held), and otherwise turns only by the right stick's snap turn
//! (`vr::PlaySpace`).
//!
//! The head leads the character: what the headset turns each frame comes
//! into `Actions` as a pad's right stick would (`Actions::turn`), so the
//! view, and with it where the keys and the left stick walk, follows the
//! head. In first person the character's look is also drawn onto the
//! head's, its pitch too (where blasters aim), so nothing the game turns
//! on its own leaves them apart (`vr::keep_up`). The controllers play as a gamepad (`vr::VirtualPad`); while the
//! power wheel is open, the right stick is its pointer and does not
//! snap-turn.
//!
//! The mouse does not turn the character in VR: the window never holds the
//! cursor (`free_cursor`), and the mouse turns the view only while it does
//! (`sim_host::PlayerInput::read`). It would turn the character away from
//! the head, which nothing turns back.
//!
//! What the window shows flat over the world, the screens (menus, the
//! conversation) and the HUD, hangs on a panel before the head
//! (`vr::VrPanel`): the screens' own image (`ui_composite::UiComposite`)
//! over a copy of the HUD a camera of ours draws into an image of its own
//! (`VrHudCamera`, the HUD camera's view and layers each frame). The panel
//! comes in front of the head when a screen opens.
//!
//! The eyes draw as the window's cameras do (`scene::encoded_view`: encoded
//! values, no tonemapping), and see the panel's layer too.
//!
//! While a menu or a conversation is up, the right controller points and
//! its trigger clicks (`point_and_click`).
//!
//! A bark's bubble stands at the top middle of the view, not over its
//! speaker (`bubbles_in_place`); a conversation is laid out in one
//! left-aligned column (`talk_in_a_column`).
//!
//! The settings a player tunes are in `vr.ini` (`settings`).
//!
//! In first person the body is hidden and the weapons in hand hang from
//! the controllers; a gun in either hand aims its shots; an empty left
//! hand shows as a plain hand and casts the Force (`hands`).
//!
//! The controllers follow the agreed scheme (`scheme`): in play they press
//! the game's actions (grip layers, long presses, a Force slot for the
//! left hand and a slot for the right); a blade in the right hand swings
//! the way the controller swings (`swings`). While a menu or a
//! conversation has the pointer, A selects and B goes back (`layered`).
//!
//! The rooms' occlusion queries are off in a VR build (`room_queries`):
//! they are made from the window's camera, which the headset looks past.
//!
//! The headset's own views are not scene cameras (`SceneCamera` leaves
//! `XrCamera` out), so every view that reads "the" camera keeps reading the
//! window's.

use bevy::camera::RenderTarget;
use bevy::camera::visibility::RenderLayers;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureFormat};
use bevy::window::{CursorGrabMode, CursorOptions, PrimaryWindow};

mod hands;
mod scheme;
mod settings;
mod swings;

use settings::VrSettings;

use crate::lifecycle_view::SceneCamera;
use crate::pad::Actions;

pub struct VrViewPlugin;

impl Plugin for VrViewPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((vr::VrPlugin, settings::VrSettingsPlugin))
            .add_systems(
                PreUpdate,
                into_actions
                    .in_set(crate::pad::Sampled)
                    .after(crate::pad::sample)
                    .after(vr::Turned),
            )
            .add_systems(Update, (dress_eyes, feed_panel))
            .add_systems(PreUpdate, point_and_click.after(bevy::input::InputSystems))
            .add_systems(PreUpdate, layer_buttons.after(point_and_click))
            .init_resource::<crate::pad::ShownAs>()
            .add_systems(
                PreUpdate,
                play_scheme
                    .in_set(crate::pad::Sampled)
                    .after(into_actions)
                    .after(point_and_click),
            )
            .add_systems(
                Update,
                (
                    bubbles_in_place.after(crate::bark_view::show),
                    talk_in_a_column.after(crate::dialogue_view::show),
                )
                    .before(crate::ui_view::Stepped),
            )
            .add_systems(
                Update,
                free_cursor
                    .after(crate::sim_host::grab_cursor)
                    .run_if(resource_exists::<vr::VirtualPad>),
            )
            .add_systems(
                PostUpdate,
                // After the play view placed the camera (`play_view::draw`,
                // which also says whose eyes it is): before it, the camera
                // still has the free camera's turn (`scene::fly`, in
                // `Update`), which never moves in play.
                anchor_to_camera
                    .after(crate::play_view::Drawn)
                    .after(crate::play_view::OwnHeldSet)
                    .before(vr::FollowAnchor)
                    .before(TransformSystems::Propagate),
            )
            .add_systems(
                PostUpdate,
                // The controllers placed in the play space, the weapons in
                // hand known, before the places and visibility propagate.
                (hands::hold, hands::open_hand)
                    .after(crate::play_view::OwnHeldSet)
                    .after(vr::FollowAnchor)
                    .before(TransformSystems::Propagate)
                    .before(bevy::camera::visibility::VisibilitySystems::VisibilityPropagate)
                    .run_if(resource_exists::<vr::VirtualPad>),
            );
    }
}

/// The pad buttons the controllers play: in play none, the scheme
/// pressing the game's actions itself (`scheme`) and the pad's Start on a
/// tap of the menu button; while a menu or a conversation has the pointer,
/// the menu button is Start, A selects (South) and B goes back (East).
fn layered(pointing: bool) -> vr::VrBindings {
    let mut pad = vr::VrBindings::default();
    // In play the menu button is the scheme's (a tap the menu, a long
    // press the view: `scheme::Out::menu`).
    if !pointing {
        pad.0[vr::Control::Menu.index()] = None;
    }
    if pointing {
        pad.0[vr::Control::A.index()] = Some(GamepadButton::South);
        pad.0[vr::Control::B.index()] = Some(GamepadButton::East);
    }
    pad
}

/// `layered`, kept up every frame.
fn layer_buttons(claim: Res<vr::PointerClaim>, mut bindings: ResMut<vr::VrBindings>) {
    let wanted = layered(claim.0);
    if *bindings != wanted {
        *bindings = wanted;
    }
}

/// The head's turn, as a pad's right stick's; the right stick as the power
/// wheel's pointer while it is open, which holds the snap turn. The left
/// trigger does not hold the aim (the shoulder camera's zoom and the
/// raised gun's tighter spread): the hands aim.
fn into_actions(
    turn: Res<vr::HeadTurn>,
    sticks: Res<vr::VrSticks>,
    wheel: Option<Res<crate::wheel_view::Wheel>>,
    mut hold: ResMut<vr::SnapHold>,
    mut actions: ResMut<Actions>,
) {
    actions.turn += turn.0;
    actions.set_held(crate::settings::Action::Aim, false);
    let wheeling = wheel.is_some_and(|wheel| wheel.open);
    hold.0 = wheeling;
    if wheeling && sticks.right != Vec2::ZERO {
        actions.aim = sticks.right;
    }
}

/// The controllers as the game's actions: the agreed scheme (`scheme`)
/// and, with a blade in the right hand in first person, its swings
/// (`swings`). The HUD's bar shows the two active slots by their buttons.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn play_scheme(
    controls: Res<vr::VrControls>,
    sticks: Res<vr::VrSticks>,
    claim: Res<vr::PointerClaim>,
    held: Option<Res<crate::play_view::OwnHeld>>,
    settings: Res<VrSettings>,
    (presented, own, swap): (
        Option<Res<crate::sim_host::PresentedSnapshot>>,
        Option<Res<crate::sim_host::OwnSeat>>,
        Option<Res<crate::sim_host::SceneSwap>>,
    ),
    time: Res<Time>,
    (heads, right_aims): (
        Query<&Transform, With<vr::XrCamera>>,
        Query<(&Transform, &vr::Tracked), With<vr::RightAim>>,
    ),
    mut hold: ResMut<vr::SnapHold>,
    mut actions: ResMut<Actions>,
    mut shown: ResMut<crate::pad::ShownAs>,
    (mut scheme, mut swing): (Local<scheme::Scheme>, Local<swings::Swing>),
    (mut pad_held, mut start_left): (ResMut<vr::PadHeld>, Local<f32>),
) {
    let dt = time.delta_secs();
    // No game yet (the main menu): no bar.
    let kinds = presented
        .zip(own)
        .zip(swap)
        .and_then(|((presented, own), swap)| {
            let (_, sheet) = crate::cast::body_sheet(presented.0.current(), own.0, &swap.level)?;
            Some(
                sheet
                    .bar
                    .slots()
                    .map(|content| content.map(scheme::SlotKind::of)),
            )
        })
        .unwrap_or([None; sim::combat::bar::SLOTS]);
    let context = scheme::Context {
        pointing: claim.0,
        stick: sticks.right,
        kinds,
    };
    let out = scheme.step(&controls, &context, dt);
    for action in &out.held {
        actions.set_held(*action, true);
    }
    for action in &out.pressed {
        actions.set_pressed(*action);
    }
    actions.cycle += out.cycle;
    // A menu tap: the pad's Start held a moment, so the game sees it.
    if out.menu {
        *start_left = scheme::PULSE_S;
    }
    let start = *start_left > 0.0;
    *start_left -= dt;
    let wanted: &[GamepadButton] = if start { &[GamepadButton::Start] } else { &[] };
    if pad_held.0 != wanted {
        pad_held.0 = wanted.to_vec();
    }
    if out.stick_taken {
        hold.0 = true;
    }
    let labels = scheme::slot_labels(scheme.slots);
    if shown.0 != labels.0 {
        *shown = labels;
    }

    // A blade in the right hand, in first person: its swings.
    let blade = held.as_ref().is_some_and(|held| {
        held.body.is_some() && held.hands[0].is_some_and(|in_hand| in_hand.gun.is_none())
    });
    let at = right_aims
        .iter()
        .find(|(_, tracked)| tracked.0)
        .map(|(place, _)| place.translation)
        .filter(|_| blade && !claim.0);
    let forward = heads
        .iter()
        .map(|head| head.rotation * Vec3::NEG_Z)
        .sum::<Vec3>();
    if let Some((keys, starts)) = swing.step(at, forward, dt, settings.swing_speed) {
        for action in swings::swing_actions(keys) {
            actions.set_held(action, true);
        }
        if starts {
            actions.set_pressed(crate::settings::Action::Attack);
        }
    }
}

/// The headset's eyes draw as the window's cameras do, and see the panel.
fn dress_eyes(mut commands: Commands, eyes: Query<Entity, Added<vr::XrCamera>>) {
    for eye in &eyes {
        commands.entity(eye).insert((
            crate::scene::encoded_view(),
            RenderLayers::from_layers(&[0, vr::PANEL_LAYER]),
        ));
    }
}

/// In play the HUD is cut in three columns down the panel: the left one
/// (as wide as `hud_edge` of the panel: the map, the action bar) pushed
/// `hud_shift` of the panel's width further left, the right one (the
/// portraits, the menu buttons) as far right, the middle (the crosshair,
/// the target block, a bark's bubble) left where it is; each drawn
/// `hud_scale` times as large about its middle (`settings`).
/// Each image cut in the HUD's three columns, the outer two pushed out,
/// all three scaled.
fn hud_pieces(
    images: &[Handle<Image>],
    settings: &VrSettings,
    bubble: Option<Rect>,
    holes: &[Rect],
) -> Vec<vr::Piece> {
    let (edge, shift, scale) = (settings.hud_edge, settings.hud_shift, settings.hud_scale);
    let columns = [
        (Rect::new(0.0, 0.0, edge, 1.0), -shift),
        (Rect::new(edge, 0.0, 1.0 - edge, 1.0), 0.0),
        (Rect::new(1.0 - edge, 0.0, 1.0, 1.0), shift),
    ];
    let screens = images.last();
    let mut pieces: Vec<vr::Piece> = images
        .iter()
        .flat_map(|image| {
            // The bubble is the screens' image's: its columns leave it out;
            // what hangs elsewhere (`holes`) both images leave out.
            let cut: Vec<Rect> = (holes.iter().copied())
                .chain(bubble.filter(|_| Some(image) == screens))
                .collect();
            columns.iter().flat_map(move |(column, shift)| {
                without_all(*column, &cut)
                    .into_iter()
                    .map(move |part| column_piece(image, *column, *shift, scale, part))
            })
        })
        .collect();
    // The bubble whole, where the middle column would draw it.
    if let (Some(bubble), Some(screens)) = (bubble, screens) {
        pieces.push(column_piece(screens, columns[1].0, 0.0, scale, bubble));
    }
    pieces
}

/// The part `part` of `column` as that column draws it: pushed `shift`
/// across and scaled `scale` about the column's middle.
fn column_piece(
    image: &Handle<Image>,
    column: Rect,
    shift: f32,
    scale: f32,
    part: Rect,
) -> vr::Piece {
    let whole = vr::Piece::part(image.clone(), column, Vec2::new(shift, 0.0));
    let off = (part.center() - column.center()) * Vec2::new(1.0, -1.0) * scale;
    vr::Piece {
        uv: part,
        at: whole.at + off,
        size: part.size() * scale,
        ..whole
    }
}

/// `whole` without each of `holes`.
fn without_all(whole: Rect, holes: &[Rect]) -> Vec<Rect> {
    holes.iter().fold(vec![whole], |parts, hole| {
        parts
            .into_iter()
            .flat_map(|part| without(part, Some(*hole)))
            .filter(|part| part.width() > 0.0 && part.height() > 0.0)
            .collect()
    })
}

/// How long the portraits take to fade at the end of `portraits_shown`
/// (seconds).
const PORTRAITS_FADE_S: f32 = 0.5;

/// How much is kept round each part hung on a forearm (share of the view).
const WRIST_MARGIN: f32 = 0.004;

/// The middle of the view a crosshair is drawn in: `size` of its height
/// tall, as wide (a square) in a view `aspect` wide to its height.
fn crosshair_rect(aspect: f32, size: f32) -> Rect {
    Rect::from_center_size(Vec2::splat(0.5), Vec2::new(size / aspect.max(0.01), size))
}

/// Where the mounts hang under the aim poses (`vr::Mount::HUNG`): each
/// forearm's `wrist_back` behind its controller and `wrist_up` above it,
/// facing up and tipped `wrist_tilt` towards the player (its top towards
/// the hand), turned `wrist_turn_*` on its face and rolled `wrist_roll_*`
/// round the forearm; the crosshair `crosshair_distance` along the right hand's
/// aim, facing back.
fn mounts(settings: &VrSettings) -> [Transform; 3] {
    // Rolled round the forearm (the aim's Z, clockwise looking down it
    // from behind), turned on its face (to the left).
    let wrist = |roll: f32, turn: f32| {
        let top = Transform::from_xyz(0.0, settings.wrist_up, settings.wrist_back).with_rotation(
            Quat::from_rotation_x(-(90.0 - settings.wrist_tilt).to_radians())
                * Quat::from_rotation_z(turn.to_radians()),
        );
        Transform::from_rotation(Quat::from_rotation_z(-roll.to_radians())) * top
    };
    [
        wrist(settings.wrist_roll_left, settings.wrist_turn_left),
        wrist(settings.wrist_roll_right, settings.wrist_turn_right),
        Transform::from_xyz(0.0, 0.0, -settings.crosshair_distance),
    ]
}

/// The HUD's parts hung from the controllers: on the left forearm the
/// action bar `wrist_width` across with the minimap above it (towards the
/// hand) at six tenths of that; on the right forearm the portraits
/// `wrist_width` across; along the right hand's aim the crosshair, as
/// large to the eye as on the panel. Each from both images.
fn hung_pieces(
    images: &[Handle<Image>],
    [map, bar, portraits]: [Option<Rect>; 3],
    crosshair: Option<Rect>,
    aspect: f32,
    settings: &VrSettings,
) -> Vec<vr::Piece> {
    use vr::Mount;
    // A part `width` metres across, its shape kept.
    let sized = |uv: Rect, width: f32| {
        let shape = Vec2::new(uv.width() * aspect, uv.height());
        shape * (width / shape.x.max(1e-4))
    };
    let width = settings.wrist_width;
    let mut placed: Vec<(Rect, Mount, Vec2, Vec2)> = Vec::new();
    let bar_tall = bar.map_or(0.0, |bar| {
        let size = sized(bar, width);
        placed.push((bar, Mount::LeftWrist, Vec2::ZERO, size));
        size.y
    });
    if let Some(map) = map {
        let size = sized(map, width * 0.6);
        let up = if bar.is_some() {
            bar_tall / 2.0 + 0.01 + size.y / 2.0
        } else {
            0.0
        };
        placed.push((map, Mount::LeftWrist, Vec2::new(0.0, up), size));
    }
    if let Some(portraits) = portraits {
        placed.push((
            portraits,
            Mount::RightWrist,
            Vec2::ZERO,
            sized(portraits, width),
        ));
    }
    if let Some(crosshair) = crosshair {
        // As tall to the eye as on the panel (`panel_width` across at
        // `panel_distance`, the middle column `hud_scale` times as large).
        let panel_tall = settings.panel_width / aspect.max(0.01);
        let tall =
            crosshair.height() * panel_tall * settings.hud_scale * settings.crosshair_distance
                / settings.panel_distance.max(0.1);
        placed.push((crosshair, Mount::RightAim, Vec2::ZERO, Vec2::splat(tall)));
    }
    images
        .iter()
        .flat_map(|image| {
            placed.iter().map(|(uv, mount, at, size)| {
                vr::Piece::part(image.clone(), *uv, Vec2::ZERO).hung(*mount, *at, *size)
            })
        })
        .collect()
}

/// `whole` without `hole`: up to four parts (above, below, left and right
/// of it), or `whole` itself where they do not meet.
fn without(whole: Rect, hole: Option<Rect>) -> Vec<Rect> {
    let Some(hole) = hole else {
        return vec![whole];
    };
    let cut = whole.intersect(hole);
    if cut.is_empty() {
        return vec![whole];
    }
    [
        Rect::new(whole.min.x, whole.min.y, whole.max.x, cut.min.y),
        Rect::new(whole.min.x, cut.max.y, whole.max.x, whole.max.y),
        Rect::new(whole.min.x, cut.min.y, cut.min.x, cut.max.y),
        Rect::new(cut.max.x, cut.min.y, whole.max.x, cut.max.y),
    ]
    .into_iter()
    .filter(|part| part.width() > 1e-4 && part.height() > 1e-4)
    .collect()
}

/// How far round the bark bubble (share of the window) is kept whole with it.
const BUBBLE_MARGIN: f32 = 0.006;

/// How far (in the conversation's frame pixels) the text box reaches past
/// the line's and the replies' left and right.
const TALK_MARGIN: f32 = 12.0;

/// In a conversation, of each image only its two bars (the line, the
/// replies: `ui::screens::dialog::Placed::bars`) cut down to the text's
/// width and stacked as one box, the line over the replies, off to the
/// right of sight, half see-through: no bars framing the world.
fn talk_pieces(
    images: &[Handle<Image>],
    placed: &ui::screens::dialog::Placed,
    settings: &VrSettings,
) -> Vec<vr::Piece> {
    let extent = placed.gui.extent;
    let (wide, tall) = (extent.width.max(1) as f32, extent.height.max(1) as f32);
    // Across the line's and the replies' controls both (the replies stand
    // a little in from the column's edges, the line does not).
    let controls = placed.gui.controls.iter().map(|control| control.extent);
    let left = controls.clone().map(|e| e.left).min().unwrap_or(0) as f32;
    let right = controls
        .map(|e| e.left + e.width)
        .max()
        .unwrap_or(extent.width) as f32;
    let (left, right) = (
        ((left - TALK_MARGIN) / wide).clamp(0.0, 1.0),
        ((right + TALK_MARGIN) / wide).clamp(0.0, 1.0),
    );
    let boxes: Vec<Rect> = placed
        .bars
        .iter()
        .filter(|[_, _, _, height]| *height > 1.0)
        .map(|[_, top, _, height]| Rect::new(left, top / tall, right, (top + height) / tall))
        .collect();
    stacked(images, &boxes, settings)
}

/// `boxes` (parts of each image) stacked one over the next, drawn
/// `talk_scale` times as large, right-aligned at `talk_right` and centred
/// `talk_down` below the panel's middle, faded to `talk_alpha`
/// (`settings`).
fn stacked(images: &[Handle<Image>], boxes: &[Rect], settings: &VrSettings) -> Vec<vr::Piece> {
    let (scale, right, alpha) = (
        settings.talk_scale,
        settings.talk_right,
        settings.talk_alpha,
    );
    let height: f32 = boxes.iter().map(|uv| uv.height() * scale).sum();
    let mut top = height / 2.0 - settings.talk_down;
    let placed: Vec<(Rect, Vec2, Vec2)> = boxes
        .iter()
        .map(|uv| {
            let size = uv.size() * scale;
            let at = Vec2::new(right - size.x / 2.0, top - size.y / 2.0);
            top -= size.y;
            (*uv, at, size)
        })
        .collect();
    images
        .iter()
        .flat_map(|image| {
            placed.iter().map(|(uv, at, size)| vr::Piece {
                image: image.clone(),
                uv: *uv,
                at: *at,
                size: *size,
                alpha,
                mount: vr::Mount::Panel,
            })
        })
        .collect()
}

/// Our copy of the HUD camera, drawing into the panel's HUD image.
#[derive(Component)]
struct VrHudCamera;

/// The panel's HUD image.
#[derive(Resource)]
struct VrHud(Handle<Image>);

/// The panel's images: our HUD copy, under the screens' image; the HUD
/// camera's view and layers copied onto ours, and our image kept the
/// screens' size (the window's).
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn feed_panel(
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    ui: Query<
        (
            &crate::ui_composite::UiComposite,
            &Projection,
            &Transform,
            Option<&RenderLayers>,
        ),
        (With<crate::ui_view::UiCamera>, Without<VrHudCamera>),
    >,
    mut copies: Query<(&mut Projection, &mut Transform, &mut RenderLayers), With<VrHudCamera>>,
    hud: Option<Res<VrHud>>,
    (open, wheel): (
        Option<Res<crate::ui_view::UiOpen>>,
        Option<Res<crate::wheel_view::Wheel>>,
    ),
    settings: Res<VrSettings>,
    (mut ui_state, windows): (
        Option<ResMut<crate::ui_view::Ui>>,
        Query<&Window, With<PrimaryWindow>>,
    ),
    mut panel: ResMut<vr::VrPanel>,
    (held, time, mut portraits): (
        Option<Res<crate::play_view::OwnHeld>>,
        Res<Time>,
        Local<(Option<sim::SimId>, f32)>,
    ),
) {
    // The portraits show a while when another character is taken.
    let who = held.and_then(|held| held.who);
    if portraits.0 != who {
        *portraits = (who, settings.portraits_shown);
    }
    portraits.1 -= time.delta_secs();
    let portraits_alpha = if settings.portraits_shown <= 0.0 {
        1.0
    } else {
        (portraits.1 / PORTRAITS_FADE_S).clamp(0.0, 1.0)
    };
    let Ok((composite, projection, place, layers)) = ui.single() else {
        panel.shown = false;
        return;
    };
    let Some(size) = images.get(&composite.screens).map(Image::size) else {
        return;
    };
    let layers = layers.cloned().unwrap_or(RenderLayers::none());
    let hud = match hud {
        Some(hud) => {
            if let Some(mut image) = images.get_mut(&hud.0)
                && image.size() != size
            {
                image.resize(Extent3d {
                    width: size.x,
                    height: size.y,
                    depth_or_array_layers: 1,
                });
            }
            for (mut ours, mut our_place, mut our_layers) in &mut copies {
                *ours = projection.clone();
                *our_place = *place;
                if *our_layers != layers {
                    *our_layers = layers.clone();
                }
            }
            hud.0.clone()
        }
        None => {
            let image = images.add(Image::new_target_texture(
                size.x.max(1),
                size.y.max(1),
                TextureFormat::Rgba8Unorm,
                None,
            ));
            commands.spawn((
                Camera3d::default(),
                Camera {
                    order: 14,
                    clear_color: ClearColorConfig::Custom(Color::NONE),
                    ..default()
                },
                RenderTarget::Image(image.clone().into()),
                Msaa::Off,
                crate::scene::encoded_view(),
                projection.clone(),
                *place,
                layers,
                crate::lifecycle_view::OverlayCamera,
                VrHudCamera,
            ));
            commands.insert_resource(VrHud(image.clone()));
            image
        }
    };
    let images = [hud, composite.screens.clone()];
    let menu = open.is_some_and(|open| open.0);
    // The power wheel is drawn into the HUD's image across its columns: cut
    // and spread, its ring would stand away from its pointer.
    let wheeling = wheel.is_some_and(|wheel| wheel.open);
    let window = windows
        .single()
        .ok()
        .map(|window| (window.width(), window.height()));
    let talk = if menu {
        None
    } else {
        window.and_then(|window| ui_state.as_deref_mut()?.dialog_placed(window))
    };
    // The bark bubble's place, a little grown, to keep whole.
    let bubble = window
        .and_then(|window| ui_state.as_deref_mut()?.bark_rect(window))
        .map(|[left, top, right, bottom]| {
            Rect::new(left, top, right, bottom)
                .inflate(BUBBLE_MARGIN)
                .intersect(Rect::new(0.0, 0.0, 1.0, 1.0))
        });
    // A menu or the power wheel whole; a conversation's two boxes of words;
    // in play the HUD's columns spread.
    panel.pieces = if menu || wheeling {
        images.iter().cloned().map(vr::Piece::whole).collect()
    } else if let Some(placed) = &talk {
        talk_pieces(&images, placed, &settings)
    } else {
        let aspect = size.x as f32 / size.y.max(1) as f32;
        // The minimap, the bar and the portraits to the forearms, the
        // crosshair along the right hand: cut out of the panel's HUD.
        let parts = (settings.wrist_hud > 0.5)
            .then(|| window.and_then(|window| ui_state.as_deref_mut()?.hud_parts(window)))
            .flatten()
            .map(|parts| {
                parts.map(|part| {
                    part.map(|[left, top, right, bottom]| {
                        Rect::new(left, top, right, bottom)
                            .inflate(WRIST_MARGIN)
                            .intersect(Rect::new(0.0, 0.0, 1.0, 1.0))
                    })
                })
            })
            .unwrap_or([None; 4]);
        let crosshair = (settings.crosshair_distance > 0.0)
            .then(|| crosshair_rect(aspect, settings.crosshair_size));
        let holes: Vec<Rect> = parts.iter().flatten().copied().chain(crosshair).collect();
        let mut pieces = hud_pieces(&images, &settings, bubble, &holes);
        // The quick menu's buttons are left out (`menu` opens them all).
        let [map, bar, portraits, _] = parts;
        let portraits = portraits.filter(|_| portraits_alpha > 0.0);
        pieces.extend(
            hung_pieces(&images, [map, bar, portraits], crosshair, aspect, &settings)
                .into_iter()
                .map(|piece| match piece.mount {
                    vr::Mount::RightWrist => piece.faded(portraits_alpha),
                    _ => piece,
                }),
        );
        pieces
    };
    panel.mounts = mounts(&settings);
    panel.pointer_image = Some(composite.screens.clone());
    panel.aspect = size.x as f32 / size.y.max(1) as f32;
    panel.focus = menu;
    panel.shown = !composite.held;
}

/// A bark's bubble at the top middle of the view (`bark_height` down),
/// not over its speaker's head: that place is where the window's camera
/// sees the head, which the headset's eyes do not share, and across the
/// HUD's columns the bubble would be cut where they part. At the middle it
/// stays inside the middle column.
fn bubbles_in_place(ui: Option<ResMut<crate::ui_view::Ui>>, settings: Res<VrSettings>) {
    let wanted = Some([0.5, settings.bark_height]);
    if let Some(mut ui) = ui
        && let Some(bark) = ui.vm.bark.as_mut()
        && bark.over != wanted
    {
        bark.over = wanted;
    }
}

/// A conversation laid out in one column (`talk_column` wide), its line
/// and replies left-aligned together (`ui::vm::DialogView::column`): a
/// squarer box, its words lined up.
fn talk_in_a_column(ui: Option<ResMut<crate::ui_view::Ui>>, settings: Res<VrSettings>) {
    let wanted = Some(settings.talk_column.round() as i32);
    if let Some(mut ui) = ui
        && let Some(dialog) = ui.vm.dialog.as_mut()
        && dialog.column != wanted
    {
        dialog.column = wanted;
    }
}

/// How far the right trigger is pulled to click, and let go to let go.
const CLICK_AT: f32 = 0.6;
const LET_GO_AT: f32 = 0.4;

/// While a menu or a conversation is up, the right controller is the
/// mouse: the cursor goes where its beam meets the panel (`vr::VrPointer`,
/// in the screens' image, which is laid out as the window is), and the
/// right trigger is the left button (the pad does not see it then:
/// `vr::PointerClaim`). The beam shows meanwhile.
#[allow(clippy::too_many_arguments)]
fn point_and_click(
    pointer: Res<vr::VrPointer>,
    triggers: Res<vr::VrTriggers>,
    open: Option<Res<crate::ui_view::UiOpen>>,
    ui: Option<Res<crate::ui_view::Ui>>,
    mut claim: ResMut<vr::PointerClaim>,
    mut laser: ResMut<vr::VrLaser>,
    mut windows: Query<&mut Window, With<PrimaryWindow>>,
    mut mouse: ResMut<ButtonInput<MouseButton>>,
    mut held: Local<bool>,
) {
    let menu = open.is_some_and(|open| open.0);
    let talking = ui.is_some_and(|ui| ui.vm.dialog.is_some());
    let wanted = menu || talking;
    if claim.0 != wanted {
        claim.0 = wanted;
    }
    if laser.shown != wanted {
        laser.shown = wanted;
    }
    if wanted
        && let Some(at) = pointer.at
        && let Ok(mut window) = windows.single_mut()
    {
        let point = at * window.size();
        if window.cursor_position() != Some(point) {
            window.set_cursor_position(Some(point));
        }
    }
    let pulled = wanted && triggers.right > if *held { LET_GO_AT } else { CLICK_AT };
    if pulled && !*held {
        mouse.press(MouseButton::Left);
    } else if !pulled && *held {
        mouse.release(MouseButton::Left);
    }
    *held = pulled;
}

/// Lets go of the cursor `sim_host::grab_cursor` takes, while a headset
/// plays (an OpenXR session came up, so the virtual pad is there).
fn free_cursor(mut windows: Query<&mut CursorOptions, With<PrimaryWindow>>) {
    for mut cursor in &mut windows {
        if cursor.grab_mode != CursorGrabMode::None {
            cursor.grab_mode = CursorGrabMode::None;
            cursor.visible = true;
        }
    }
}

/// How slowly a first-person eye follows its body's head (seconds): the
/// head's bob in a swing or a step is smoothed away, a crouch comes through.
const STEADY_S: f32 = 0.3;
/// An eye this far from its steadied place (metres) is taken at once (a
/// new body, a cut).
const STEADY_JUMP_M: f32 = 0.6;

/// The first-person eye's place off its body's root, smoothed, and the
/// body it is off.
#[derive(Default)]
struct Steady(Option<(Entity, Vec3)>);

/// The play space's anchor: the game camera. In first person its eye is
/// the body's head, which bobs with every swing and step of the animation;
/// the headset's view keeps to the body's root exactly but follows the
/// eye's place off it slowly (`STEADY_S`), so the bob does not shake it.
fn anchor_to_camera(
    cameras: Query<&Transform, SceneCamera>,
    eyes: Option<Res<crate::first_person::Eyes>>,
    held: Option<Res<crate::play_view::OwnHeld>>,
    (places, parents): (Query<&Transform>, Query<&ChildOf>),
    time: Res<Time>,
    mut anchor: ResMut<vr::VrAnchor>,
    mut steady: Local<Steady>,
) {
    let Ok(camera) = cameras.single() else {
        anchor.present = false;
        return;
    };
    anchor.present = true;
    anchor.rotation = camera.rotation;
    anchor.first_person = eyes.is_some_and(|eyes| eyes.0.is_some());
    let body = held
        .and_then(|held| held.body)
        .filter(|_| anchor.first_person);
    let root = body.and_then(|body| Some((body, placed(body, &places, &parents)?)));
    anchor.eye = match root {
        Some((body, root)) => {
            let off = camera.translation - root;
            let kept = match steady.0 {
                Some((was, kept)) if was == body && kept.distance(off) < STEADY_JUMP_M => {
                    kept.lerp(off, (time.delta_secs() / STEADY_S).min(1.0))
                }
                _ => off,
            };
            steady.0 = Some((body, kept));
            root + kept
        }
        None => {
            steady.0 = None;
            camera.translation
        }
    };
}

/// Where `entity` stands this frame (Bevy's space), from its and its
/// ancestors' transforms as they stand now.
fn placed(entity: Entity, places: &Query<&Transform>, parents: &Query<&ChildOf>) -> Option<Vec3> {
    let mut place = places.get(entity).ok()?.compute_affine();
    let mut at = entity;
    while let Ok(parent) = parents.get(at) {
        at = parent.parent();
        place = places.get(at).ok()?.compute_affine() * place;
    }
    Some(place.translation.into())
}

#[cfg(test)]
mod piece_tests {
    use super::*;

    #[test]
    fn a_and_b_play_the_pad_only_while_pointing() {
        use vr::Control;
        let menu = layered(true);
        assert_eq!(menu.0[Control::A.index()], Some(GamepadButton::South));
        assert_eq!(menu.0[Control::B.index()], Some(GamepadButton::East));
        assert_eq!(menu.0[Control::Menu.index()], Some(GamepadButton::Start));
        // In play nothing plays the pad (the menu button's tap is the
        // scheme's).
        assert!(layered(false).0.iter().all(Option::is_none));
    }

    use std::f32::consts::FRAC_PI_2;

    #[test]
    fn the_wrist_parts_and_the_crosshair_leave_the_panel_and_hang_from_the_hands() {
        let image = Handle::<Image>::default();
        let settings = VrSettings::default();
        let aspect = 16.0 / 9.0;
        let bar = Rect::new(0.02, 0.85, 0.3, 0.97);
        let map = Rect::new(0.02, 0.02, 0.2, 0.3);
        let portraits = Rect::new(0.75, 0.8, 0.98, 0.98);
        let crosshair = crosshair_rect(aspect, settings.crosshair_size);
        let parts = [Some(map), Some(bar), Some(portraits)];
        let hung = hung_pieces(&[image.clone()], parts, Some(crosshair), aspect, &settings);
        assert_eq!(hung.len(), 4);
        let on = |mount| hung.iter().filter(move |piece| piece.mount == mount);
        let bar_piece = on(vr::Mount::LeftWrist).find(|p| p.uv == bar).unwrap();
        assert!((bar_piece.size.x - settings.wrist_width).abs() < 1e-5);
        let map_piece = on(vr::Mount::LeftWrist).find(|p| p.uv == map).unwrap();
        assert!(map_piece.at.y > bar_piece.at.y, "the map nearer the hand");
        assert_eq!(on(vr::Mount::RightWrist).count(), 1);
        assert_eq!(on(vr::Mount::RightAim).count(), 1);
        // The panel keeps none of them.
        let holes = [map, bar, portraits, crosshair];
        let pieces = hud_pieces(&[image], &settings, None, &holes);
        for piece in &pieces {
            assert_eq!(piece.mount, vr::Mount::Panel);
            for hole in holes {
                assert!(
                    piece.uv.intersect(hole).is_empty(),
                    "{piece:?} meets {hole:?}"
                );
            }
        }
        // The crosshair far along the aim, the forearms behind the hands
        // facing up and towards the player.
        let [left, right, aim] = mounts(&settings);
        assert!(aim.translation.z < -1.0);
        let face = right.rotation * Vec3::Z;
        assert!(face.y > 0.5 && face.z > 0.0, "{face}");
        // The left one rolled to the forearm's inner side (+X, towards the
        // body), its face turned a quarter to the left.
        let face = left.rotation * Vec3::Z;
        assert!(
            face.x > 0.5 && face.z > 0.0 && face.y.abs() < 1e-4,
            "{face}"
        );
        assert!(left.translation.x > 0.0 && left.translation.y.abs() < 1e-4);
        let up = left.rotation * Vec3::Y;
        let unturned = Quat::from_rotation_z(-FRAC_PI_2)
            * Quat::from_rotation_x(-(90.0 - settings.wrist_tilt).to_radians());
        assert!(up.abs_diff_eq(unturned * Vec3::NEG_X, 1e-4), "{up}");
    }

    #[test]
    fn a_column_without_the_bubble_leaves_four_parts_round_it() {
        let column = Rect::new(0.0, 0.0, 0.34, 1.0);
        let bubble = Rect::new(0.3, 0.2, 0.7, 0.3);
        let parts = without(column, Some(bubble));
        assert_eq!(parts.len(), 3, "above, below, left of it: {parts:?}");
        let area: f32 = parts.iter().map(|part| part.width() * part.height()).sum();
        let cut = column.intersect(bubble);
        assert!((area + cut.width() * cut.height() - 0.34).abs() < 1e-5);
        assert_eq!(without(column, None), vec![column]);
        assert_eq!(
            without(column, Some(Rect::new(0.5, 0.5, 0.6, 0.6))),
            vec![column]
        );
    }

    #[test]
    fn a_part_of_a_column_stands_where_the_whole_column_draws_it() {
        let image = Handle::<Image>::default();
        let column = Rect::new(0.0, 0.0, 0.34, 1.0);
        let whole = column_piece(&image, column, -0.2, 1.2, column);
        let expected = vr::Piece::part(image.clone(), column, Vec2::new(-0.2, 0.0)).scaled(1.2);
        assert_eq!(whole, expected);
        // Its top half stands in the top half of where the column stands.
        let top = column_piece(&image, column, -0.2, 1.2, Rect::new(0.0, 0.0, 0.34, 0.5));
        assert!((top.at.y - (whole.at.y + 0.25 * 1.2)).abs() < 1e-6);
        assert!((top.size.y - 0.6).abs() < 1e-6);
    }
}
