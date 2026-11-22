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
//! A bark's bubble stands where the screens' layout puts it, not over its
//! speaker (`bubbles_in_place`).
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

use crate::lifecycle_view::SceneCamera;
use crate::pad::Actions;

pub struct VrViewPlugin;

impl Plugin for VrViewPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(vr::VrPlugin)
            .add_systems(
                PreUpdate,
                into_actions
                    .in_set(crate::pad::Sampled)
                    .after(crate::pad::sample)
                    .after(vr::Turned),
            )
            .add_systems(Update, (dress_eyes, feed_panel))
            .add_systems(
                Update,
                bubbles_in_place
                    .after(crate::bark_view::show)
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
                    .before(vr::FollowAnchor)
                    .before(TransformSystems::Propagate),
            );
    }
}

/// The head's turn, as a pad's right stick's; the right stick as the power
/// wheel's pointer while it is open, which holds the snap turn.
fn into_actions(
    turn: Res<vr::HeadTurn>,
    sticks: Res<vr::VrSticks>,
    wheel: Option<Res<crate::wheel_view::Wheel>>,
    mut hold: ResMut<vr::SnapHold>,
    mut actions: ResMut<Actions>,
) {
    actions.turn += turn.0;
    let wheeling = wheel.is_some_and(|wheel| wheel.open);
    hold.0 = wheeling;
    if wheeling && sticks.right != Vec2::ZERO {
        actions.aim = sticks.right;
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
/// (as wide as `HUD_EDGE` of the panel: the map, the action bar) pushed
/// `HUD_SHIFT` of the panel's width further left, the right one (the
/// portraits, the menu buttons) as far right, the middle (the crosshair,
/// the target block, a bark's bubble) left where it is; each drawn
/// `HUD_SCALE` times as large about its middle. `KJK_VR_HUD=edge,shift,scale`
/// sets them (the scale may be left out).
const HUD_EDGE: f32 = 0.34;
const HUD_SHIFT: f32 = 0.24;
const HUD_SCALE: f32 = 1.2;

/// The HUD's columns: their edge, their shift and their scale
/// (`HUD_EDGE`, `HUD_SHIFT`, `HUD_SCALE`, or `KJK_VR_HUD`).
fn hud_columns() -> (f32, f32, f32) {
    let defaults = (HUD_EDGE, HUD_SHIFT, HUD_SCALE);
    let Ok(value) = std::env::var("KJK_VR_HUD") else {
        return defaults;
    };
    let numbers: Vec<f32> = value
        .split(',')
        .filter_map(|n| n.trim().parse().ok())
        .collect();
    match numbers[..] {
        [edge, shift] if edge > 0.0 && edge < 0.5 => (edge, shift, HUD_SCALE),
        [edge, shift, scale] if edge > 0.0 && edge < 0.5 && scale > 0.0 => (edge, shift, scale),
        _ => defaults,
    }
}

/// Each image cut in the HUD's three columns, the outer two pushed out,
/// all three scaled.
fn hud_pieces(images: &[Handle<Image>], (edge, shift, scale): (f32, f32, f32)) -> Vec<vr::Piece> {
    images
        .iter()
        .flat_map(|image| {
            [
                (Rect::new(0.0, 0.0, edge, 1.0), -shift),
                (Rect::new(edge, 0.0, 1.0 - edge, 1.0), 0.0),
                (Rect::new(1.0 - edge, 0.0, 1.0, 1.0), shift),
            ]
            .map(|(uv, shift)| {
                vr::Piece::part(image.clone(), uv, Vec2::new(shift, 0.0)).scaled(scale)
            })
        })
        .collect()
}

/// How far (in the conversation's frame pixels) the text box reaches past
/// the replies' left and right.
const TALK_MARGIN: f32 = 12.0;

/// The conversation's box: drawn `TALK_SCALE` times its size in the
/// window, its right edge `TALK_RIGHT` of the panel's width right of the
/// panel's middle, its middle `TALK_DOWN` of the panel's height below the
/// panel's, and showing `TALK_ALPHA` over the world (its black half see
/// through, its words as bright). `KJK_VR_TALK=scale,right,alpha` sets
/// the three.
const TALK_SCALE: f32 = 0.75;
const TALK_RIGHT: f32 = 0.7;
const TALK_DOWN: f32 = 0.05;
const TALK_ALPHA: f32 = 0.5;

/// The conversation box's scale, right edge and alpha (`TALK_*`, or
/// `KJK_VR_TALK`).
fn talk_look() -> (f32, f32, f32) {
    let defaults = (TALK_SCALE, TALK_RIGHT, TALK_ALPHA);
    let Ok(value) = std::env::var("KJK_VR_TALK") else {
        return defaults;
    };
    let numbers: Vec<f32> = value
        .split(',')
        .filter_map(|n| n.trim().parse().ok())
        .collect();
    match numbers[..] {
        [scale, right, alpha] if scale > 0.0 && (0.0..=1.0).contains(&alpha) => {
            (scale, right, alpha)
        }
        _ => defaults,
    }
}

/// In a conversation, of each image only its two bars (the line, the
/// replies: `ui::screens::dialog::Placed::bars`) cut down to the text's
/// width and stacked as one box, the line over the replies, off to the
/// right of sight, half see-through: no bars framing the world.
fn talk_pieces(images: &[Handle<Image>], placed: &ui::screens::dialog::Placed) -> Vec<vr::Piece> {
    let extent = placed.gui.extent;
    let (wide, tall) = (extent.width.max(1) as f32, extent.height.max(1) as f32);
    let [left, right] = placed.across;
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
    stacked(images, &boxes, talk_look())
}

/// `boxes` (parts of each image) stacked one over the next, `scale`d,
/// right-aligned at `right` and centred `TALK_DOWN` below the panel's
/// middle, faded to `alpha`.
fn stacked(
    images: &[Handle<Image>],
    boxes: &[Rect],
    (scale, right, alpha): (f32, f32, f32),
) -> Vec<vr::Piece> {
    let height: f32 = boxes.iter().map(|uv| uv.height() * scale).sum();
    let mut top = height / 2.0 - TALK_DOWN;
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
    open: Option<Res<crate::ui_view::UiOpen>>,
    (mut ui_state, windows): (
        Option<ResMut<crate::ui_view::Ui>>,
        Query<&Window, With<PrimaryWindow>>,
    ),
    mut panel: ResMut<vr::VrPanel>,
) {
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
    let talk = if menu {
        None
    } else {
        windows.single().ok().and_then(|window| {
            ui_state
                .as_deref_mut()?
                .dialog_placed((window.width(), window.height()))
        })
    };
    // A menu whole; a conversation's two boxes of words; in play the HUD's
    // columns spread.
    panel.pieces = if menu {
        images.iter().cloned().map(vr::Piece::whole).collect()
    } else if let Some(placed) = &talk {
        talk_pieces(&images, placed)
    } else {
        hud_pieces(&images, hud_columns())
    };
    panel.aspect = size.x as f32 / size.y.max(1) as f32;
    panel.focus = menu;
    panel.shown = !composite.held;
}

/// A bark's bubble where the screens' layout puts it, not over its
/// speaker's head: that place is where the window's camera sees the head,
/// which the headset's eyes do not share, and across the HUD's columns the
/// bubble would be cut where they part.
fn bubbles_in_place(ui: Option<ResMut<crate::ui_view::Ui>>) {
    if let Some(mut ui) = ui
        && let Some(bark) = ui.vm.bark.as_mut()
        && bark.over.is_some()
    {
        bark.over = None;
    }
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

fn anchor_to_camera(
    cameras: Query<&Transform, SceneCamera>,
    eyes: Option<Res<crate::first_person::Eyes>>,
    mut anchor: ResMut<vr::VrAnchor>,
) {
    let Ok(camera) = cameras.single() else {
        anchor.present = false;
        return;
    };
    anchor.present = true;
    anchor.eye = camera.translation;
    anchor.rotation = camera.rotation;
    anchor.first_person = eyes.is_some_and(|eyes| eyes.0.is_some());
}
