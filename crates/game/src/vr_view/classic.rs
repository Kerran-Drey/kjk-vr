//! Classic KOTOR combat in a headset (Options > Gameplay > Combat Mode:
//! Classic KOTOR, `combat_rtwp`): it plays as KOTOR does, in the third
//! person, with KOTOR's pad, a pointer and KOTOR's HUD.
//!
//! - **The third person only** (`play_view::ThirdOnly`): the player's own
//!   choice of first person comes back when the mode ends.
//! - **No tracked hands, blades or throws** reach the sim
//!   (`sim_host::CameraAim::tracked`): the dice decide the blows. The Force
//!   gestures rest (`force_gestures`).
//! - **The controls**: the scheme's `classic_*` bindings press the virtual
//!   pad's buttons in KOTOR's pad layout (`scheme::Does::Pad`).
//! - **The right hand is the pointer** (`point_and_click`): its beam on
//!   the HUD is the mouse there; anywhere else the world picks follow it
//!   (`hud_api::PointerRay`), and the cursor stands where the window's
//!   camera sees the point it aims at. The right trigger is the left mouse
//!   button: an enemy pulled at is selected, pulled at again attacked; the
//!   floor walked to.
//! - **KOTOR's HUD whole on the panel** (`pieces`), `classic_hud_scale` as
//!   large and `classic_hud_down` lower in play; full size and in the
//!   middle while the game is paused.

use bevy::prelude::*;

use super::settings::VrSettings;

/// Whether Classic KOTOR combat plays (`ModeCaps::KOTOR_CONTROLS`), the
/// game is paused, and (`play`, set by `point_and_click`) the right hand
/// points in play: no menu, no conversation.
#[derive(Resource, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct ClassicVr {
    pub on: bool,
    pub paused: bool,
    pub play: bool,
}

/// How far along the right hand's beam (metres) the point stands that the
/// cursor goes to when the beam is not on the HUD.
const CURSOR_ALONG_M: f32 = 10.0;

/// The mode watched, and what it holds: the third person, the tracked
/// hands off.
#[allow(clippy::type_complexity)]
pub(super) fn watch(
    caps: Option<Res<crate::combat_modes::ActiveModeCapabilities>>,
    presented: Option<Res<crate::sim_host::PresentedSnapshot>>,
    mut classic: ResMut<ClassicVr>,
    (third_only, camera_aim): (
        Option<ResMut<crate::play_view::ThirdOnly>>,
        Option<ResMut<crate::sim_host::CameraAim>>,
    ),
) {
    let on = caps.is_some_and(|caps| caps.has(sim::hooks::ModeCaps::KOTOR_CONTROLS));
    let paused = on
        && presented
            .as_deref()
            .is_some_and(|presented| presented.0.current().paused_by.is_some());
    let now = ClassicVr {
        on,
        paused,
        play: classic.play && on,
    };
    if *classic != now {
        if classic.on != on {
            info!("vr: Classic KOTOR combat: {on}");
        }
        *classic = now;
    }
    if let Some(mut third_only) = third_only
        && third_only.0 != on
    {
        third_only.0 = on;
    }
    if let Some(mut camera_aim) = camera_aim
        && camera_aim.5 != on
    {
        camera_aim.5 = on;
    }
}

/// The right hand's beam in the game's space (metres): where it starts and
/// its direction.
pub(super) fn game_ray(aim: &GlobalTransform) -> ([f32; 3], [f32; 3]) {
    let to_game = crate::scene::game_to_bevy().inverse();
    let from = to_game * aim.translation();
    let toward = (to_game * aim.forward().as_vec3()).normalize_or_zero();
    (from.to_array(), toward.to_array())
}

/// Where on the window (logical pixels, `window` its size) the window's
/// camera (`camera`) sees the point `CURSOR_ALONG_M` along the beam `ray`;
/// none behind it.
pub(super) fn cursor_along(
    camera: &session::view_rig::ViewCamera,
    ray: ([f32; 3], [f32; 3]),
    window: Vec2,
) -> Option<Vec2> {
    let (from, toward) = ray;
    let point: [f32; 3] = std::array::from_fn(|i| from[i] + toward[i] * CURSOR_ALONG_M);
    let shown = camera.project(point)?;
    (shown.flags & mod_abi::view::screen_flags::IN_FRONT != 0)
        .then(|| Vec2::new(shown.nx, shown.ny) * window)
}

/// KOTOR's HUD on the panel: each image whole, `classic_hud_scale` as
/// large and its middle `classic_hud_down` of the panel's height lower; at
/// full size and in the middle while the game is paused.
pub(super) fn pieces(
    images: &[Handle<Image>],
    settings: &VrSettings,
    paused: bool,
) -> Vec<vr::Piece> {
    let (scale, down) = if paused {
        (1.0, 0.0)
    } else {
        (settings.classic_hud_scale, settings.classic_hud_down)
    };
    images
        .iter()
        .cloned()
        .map(|image| vr::Piece {
            at: Vec2::new(0.0, -down),
            ..vr::Piece::whole(image).scaled(scale)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn camera() -> session::view_rig::ViewCamera {
        session::view_rig::ViewCamera {
            pos: [0.0, 0.0, 1.5],
            yaw_deg: 0.0,
            pitch_deg: 0.0,
            fov_deg: 60.0,
            viewport: [1280.0, 720.0],
        }
    }

    #[test]
    fn a_beam_from_beside_the_camera_toward_its_middle_puts_the_cursor_there() {
        // The camera looks along the game's +X. A beam from a little to its
        // right and below, aimed at the point 10 m straight ahead of it.
        let window = Vec2::new(1280.0, 720.0);
        let from = [0.0, -0.3, 1.2];
        let to = [CURSOR_ALONG_M, 0.0, 1.5];
        let mut toward: [f32; 3] = std::array::from_fn(|i| to[i] - from[i]);
        let length = toward.iter().map(|n| n * n).sum::<f32>().sqrt();
        toward.iter_mut().for_each(|n| *n /= length);
        let at = cursor_along(&camera(), (from, toward), window).expect("in front");
        // Within a few pixels of the middle (the beam's point is a little
        // short of 10 m ahead, along it).
        assert!(at.distance(window / 2.0) < 30.0, "{at:?}");
    }

    #[test]
    fn a_beam_behind_the_camera_puts_no_cursor() {
        let window = Vec2::new(1280.0, 720.0);
        let at = cursor_along(&camera(), ([0.0, 0.0, 1.5], [-1.0, 0.0, 0.0]), window);
        assert_eq!(at, None);
    }

    #[test]
    fn the_hud_is_whole_lower_and_smaller_in_play_and_full_while_paused() {
        let settings = VrSettings {
            classic_hud_scale: 0.8,
            classic_hud_down: 0.2,
            ..VrSettings::default()
        };
        let images = [Handle::<Image>::default()];
        let play = pieces(&images, &settings, false);
        assert_eq!(play.len(), 1);
        assert_eq!(play[0].uv, Rect::new(0.0, 0.0, 1.0, 1.0));
        assert_eq!(play[0].size, Vec2::splat(0.8));
        assert_eq!(play[0].at, Vec2::new(0.0, -0.2));
        let paused = pieces(&images, &settings, true);
        assert_eq!(paused[0].size, Vec2::ONE);
        assert_eq!(paused[0].at, Vec2::ZERO);
    }
}
