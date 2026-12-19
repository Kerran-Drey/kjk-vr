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
//! - **The right stick orbits KOTOR's camera**: its snap or smooth turn
//!   as a pad's right stick turns it (`combat_modes::read_rig_input`).
//! - **The right hand is the pointer** (`point_and_click`): its beam on
//!   the HUD is the mouse there; anywhere else it passes the panel
//!   (`vr::VrLaser::through`), the world picks follow it
//!   (`hud_api::PointerRay`), and the cursor stands where the eyes see the
//!   point it aims at. The right trigger is the left mouse button: an enemy
//!   pulled at is selected, pulled at again attacked; the floor walked to.
//! - **The HUD as in Jedi Academy combat** (`feed_panel`): its parts where
//!   the HUD settings put them, always shown, no crosshair.
//! - **What floats over the world on the HUD stands over it in the
//!   headset** (`sight`): the target block, Classic's reticles, placed as
//!   the eyes see their points through the panel (`hud_api::HeadSight`),
//!   not as the window's camera does. The HUD is one piece there, not
//!   three columns, hung as deep as the target stands
//!   (`vr_view::hud_pieces`, `vr::Mount::Far`): the action boxes float over
//!   the target at its depth, whole.
//! - **A double pull of the trigger on an object** acts as a double click
//!   does (`ConfirmPulse`): a container opens, a terminal starts. **The
//!   right stick up or down over the HUD** turns the mouse wheel: over the
//!   target's action boxes, the next or the last action.
//! - **KOTOR's own menu by the portrait** (the pad's LB with the D-pad:
//!   medpacs, mines, Force powers) with the right grip and the right
//!   stick, A taking its choice (`scheme::Does::PadShifted`).

use bevy::prelude::*;

/// Whether Classic KOTOR combat plays (`ModeCaps::KOTOR_CONTROLS`), and
/// (`play`, set by `point_and_click`) the right hand points in play: no
/// menu, no conversation.
#[derive(Resource, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct ClassicVr {
    pub on: bool,
    pub play: bool,
}

/// A double pull of the trigger on an object in the world, as a double
/// click is in the window (`vr_view::point_and_click`): KOTOR's confirm
/// held a moment on the virtual pad (A, the selected target's default
/// action: a container opens, a terminal starts). The time left.
#[derive(Resource, Debug, Default)]
pub(super) struct ConfirmPulse(pub f32);

/// The most time (seconds) between two pulls of the trigger that make a
/// double pull.
pub(super) const DOUBLE_PULL_S: f64 = 0.45;

/// How far the right stick goes up or down (a share of its reach) to turn
/// the mouse wheel once over the HUD (`vr_view::point_and_click`): over
/// the target's action boxes, the next action, as the wheel does there.
pub(super) const WHEEL_STICK: f32 = 0.6;

/// How far along the right hand's beam (metres) the point stands that the
/// cursor goes to when the beam is not on the HUD.
const CURSOR_ALONG_M: f32 = 10.0;

/// The mode watched, and what it holds: the third person, the tracked
/// hands off.
#[allow(clippy::type_complexity)]
pub(super) fn watch(
    caps: Option<Res<crate::combat_modes::ActiveModeCapabilities>>,
    mut classic: ResMut<ClassicVr>,
    (third_only, camera_aim): (
        Option<ResMut<crate::play_view::ThirdOnly>>,
        Option<ResMut<crate::sim_host::CameraAim>>,
    ),
) {
    let on = caps.is_some_and(|caps| caps.has(sim::hooks::ModeCaps::KOTOR_CONTROLS));
    let now = ClassicVr {
        on,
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

/// Where on the window (logical pixels, `window` its size) the point
/// `CURSOR_ALONG_M` along the beam `ray` shows: as the eyes see it through
/// the panel (`sight`), else as the window's camera (`camera`) sees it;
/// none behind them.
pub(super) fn cursor_along(
    (camera, sight): (
        Option<&session::view_rig::ViewCamera>,
        Option<&crate::hud_api::SightMap>,
    ),
    ray: ([f32; 3], [f32; 3]),
    window: Vec2,
) -> Option<Vec2> {
    let (from, toward) = ray;
    let point: [f32; 3] = std::array::from_fn(|i| from[i] + toward[i] * CURSOR_ALONG_M);
    if let Some(sight) = sight {
        let at = crate::scene::game_to_bevy() * Vec3::from_array(point);
        return sight.share(at).map(|share| share * window);
    }
    let shown = camera?.project(point)?;
    (shown.flags & mod_abi::view::screen_flags::IN_FRONT != 0)
        .then(|| Vec2::new(shown.nx, shown.ny) * window)
}

/// The eyes' sight through the panel (`hud_api::HeadSight`) while Classic
/// KOTOR combat plays: from between the eyes, through the panel's middle
/// column (the piece of the pointer's image across the image's middle,
/// where what floats over the world stands), onto the window's image.
pub(super) fn sight(
    classic: Res<ClassicVr>,
    (root, panel): (Res<vr::PanelRoot>, Res<vr::VrPanel>),
    eyes: Query<&GlobalTransform, With<vr::XrCamera>>,
    mut sight: ResMut<crate::hud_api::HeadSight>,
    mut last: Local<String>,
) {
    let (map, why) = sight_map_of(&classic, &root, &panel, &eyes);
    if sight.0 != map {
        sight.0 = map;
    }
    // The VR fork's diagnosis (while the Classic reticles stand off their
    // target): which sight the HUD had, logged when it changes.
    if *last != why {
        info!("vr: classic sight: {why}");
        *last = why;
    }
}

/// The eyes' sight through the panel while Classic KOTOR combat plays, and
/// a stable description of the outcome for the log: why there is none, or
/// the piece the map is built from.
fn sight_map_of(
    classic: &ClassicVr,
    root: &vr::PanelRoot,
    panel: &vr::VrPanel,
    eyes: &Query<&GlobalTransform, With<vr::XrCamera>>,
) -> (Option<crate::hud_api::SightMap>, String) {
    if !classic.play {
        return (
            None,
            format!("none: not in play (classic on: {})", classic.on),
        );
    }
    let Some(root) = root.0 else {
        return (None, "none: no panel root".to_string());
    };
    let Some(image) = panel.pointer_image.as_ref() else {
        return (None, "none: no pointer image".to_string());
    };
    let middle = panel
        .pieces
        .iter()
        .filter(|piece| {
            piece.image == *image
                // The far pieces are the panel's, pushed out along the
                // eyes' lines: seen the same (`vr::Mount::Far`).
                && matches!(piece.mount, vr::Mount::Panel | vr::Mount::Far)
                && piece.yaw == 0.0
                && piece.uv.min.x <= 0.5
                && piece.uv.max.x >= 0.5
        })
        .max_by(|a, b| a.uv.height().total_cmp(&b.uv.height()));
    let Some(middle) = middle else {
        return (
            None,
            "none: no middle piece of the pointer image".to_string(),
        );
    };
    let (sum, n) = eyes.iter().fold((Vec3::ZERO, 0.0), |(sum, n), eye| {
        (sum + eye.translation(), n + 1.0)
    });
    if n <= 0.0 {
        return (None, "none: no eyes".to_string());
    }
    let map = sight_map(Mat4::from(root.affine()), sum / n, middle);
    let why = if map.is_some() {
        format!(
            "some: {n} eyes, piece mount {:?}, uv {:?}, at {:?}, size {:?}",
            middle.mount, middle.uv, middle.at, middle.size
        )
    } else {
        "none: the eyes are behind the panel".to_string()
    };
    (map, why)
}

/// Where the eye at `eye` (world space) sees the world's points on the
/// window's image, through `piece` of the panel whose root stands at
/// `root` (world space; the piece's `at` and `size` in its measure). None
/// with the eye behind the panel.
pub(super) fn sight_map(
    root: Mat4,
    eye: Vec3,
    piece: &vr::Piece,
) -> Option<crate::hud_api::SightMap> {
    let to_local = root.inverse();
    let e = to_local.transform_point3(eye);
    if e.z <= 1e-4 || piece.size.x.abs() < 1e-6 || piece.size.y.abs() < 1e-6 {
        return None;
    }
    // On the panel's plane (local z 0) along the line from the eye: the
    // point (X / W, Y / W), each linear in the point (local).
    let x = Vec4::new(-e.z, 0.0, e.x, 0.0);
    let y = Vec4::new(0.0, -e.z, e.y, 0.0);
    let w = Vec4::new(0.0, 0.0, 1.0, -e.z);
    // The piece's place there to the image's shares.
    let (uv, at, size) = (piece.uv, piece.at, piece.size);
    let across = (
        uv.width() / size.x,
        uv.min.x + uv.width() * (0.5 - at.x / size.x),
    );
    let down = (
        -uv.height() / size.y,
        uv.min.y + uv.height() * (0.5 + at.y / size.y),
    );
    // In front of the eye W is below 0: turned, so the map's w is above.
    let local = [
        -(x * across.0 + w * across.1),
        -(y * down.0 + w * down.1),
        -w,
    ];
    let to_world = to_local.transpose();
    Some(crate::hud_api::SightMap(local.map(|row| to_world * row)))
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
        let at = cursor_along((Some(&camera()), None), (from, toward), window).expect("in front");
        assert!(at.distance(window / 2.0) < 30.0, "{at:?}");
    }

    #[test]
    fn a_beam_behind_the_camera_puts_no_cursor() {
        let window = Vec2::new(1280.0, 720.0);
        let at = cursor_along(
            (Some(&camera()), None),
            ([0.0, 0.0, 1.5], [-1.0, 0.0, 0.0]),
            window,
        );
        assert_eq!(at, None);
    }

    /// A panel 2 m wide and 1.125 m high, 1.7 m before an eye at the
    /// origin (Bevy's -Z ahead), its whole image on it.
    fn panel() -> (Mat4, vr::Piece) {
        let root = Mat4::from_scale_rotation_translation(
            Vec3::new(2.0, 1.125, 1.0),
            Quat::IDENTITY,
            Vec3::new(0.0, 0.0, -1.7),
        );
        (root, vr::Piece::whole(Handle::default()))
    }

    #[test]
    fn the_eyes_see_a_point_where_their_line_to_it_meets_the_panel() {
        let (root, piece) = panel();
        let map = sight_map(root, Vec3::ZERO, &piece).expect("in front of the panel");
        // Straight ahead, however far: the middle.
        let ahead = map.share(Vec3::new(0.0, 0.0, -10.0)).expect("ahead");
        assert!(ahead.distance(Vec2::splat(0.5)) < 1e-4, "{ahead:?}");
        // Twice the panel's distance, 1 m right and 0.5 m up: the line
        // meets the panel 0.5 m right (a quarter of its width) and 0.25 m
        // up (of its 1.125 m).
        let off = map.share(Vec3::new(1.0, 0.5, -3.4)).expect("ahead");
        assert!((off.x - 0.75).abs() < 1e-4, "{off:?}");
        assert!((off.y - (0.5 - 0.25 / 1.125)).abs() < 1e-4, "{off:?}");
        // Behind the eye: nowhere.
        assert_eq!(map.share(Vec3::new(0.0, 0.0, 5.0)), None);
    }

    #[test]
    fn a_column_moved_and_grown_on_the_panel_is_seen_through_where_it_hangs() {
        let (root, whole) = panel();
        // The image's middle third, its middle 0.1 of the panel to the
        // right and grown by half: what stands at the panel's middle line
        // of sight is the image's point left of its middle.
        let piece = vr::Piece {
            uv: Rect::new(1.0 / 3.0, 0.0, 2.0 / 3.0, 1.0),
            at: Vec2::new(0.1, 0.0),
            size: Vec2::new(0.5, 1.5),
            ..whole
        };
        let map = sight_map(root, Vec3::ZERO, &piece).expect("in front");
        let ahead = map.share(Vec3::new(0.0, 0.0, -10.0)).expect("ahead");
        // Local x 0 is 0.1 left of the piece's middle: 0.2 of its width,
        // which spans a third of the image.
        assert!((ahead.x - (0.5 - 0.2 / 3.0)).abs() < 1e-4, "{ahead:?}");
        assert!((ahead.y - 0.5).abs() < 1e-4, "{ahead:?}");
    }

    #[test]
    fn an_eye_behind_the_panel_sees_nothing_through_it() {
        let (root, piece) = panel();
        assert_eq!(sight_map(root, Vec3::new(0.0, 0.0, -3.0), &piece), None);
    }
}
