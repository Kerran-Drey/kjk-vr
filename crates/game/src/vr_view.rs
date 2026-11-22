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

/// How many times the panel's size the HUD is drawn (`feed_panel`).
const HUD_SPREAD: f32 = 1.45;

/// Our copy of the HUD camera, drawing into the panel's HUD image.
#[derive(Component)]
struct VrHudCamera;

/// The panel's HUD image.
#[derive(Resource)]
struct VrHud(Handle<Image>);

/// The panel's images: our HUD copy, under the screens' image; the HUD
/// camera's view and layers copied onto ours, and our image kept the
/// screens' size (the window's).
#[allow(clippy::type_complexity)]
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
    panel.layers = vec![hud, composite.screens.clone()];
    // The HUD drawn wider than the screens: its corners (the map, the
    // portraits, the action bar) out toward the edges of sight, the middle
    // (where it draws nothing) left to the world.
    panel.spread = vec![HUD_SPREAD, 1.0];
    panel.aspect = size.x as f32 / size.y.max(1) as f32;
    panel.focus = open.is_some_and(|open| open.0);
    panel.shown = !composite.held;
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
