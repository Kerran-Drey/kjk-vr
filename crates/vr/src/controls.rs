//! The Touch controllers through OpenXR actions, played as a gamepad: a
//! virtual Bevy gamepad (`VirtualPad`) whose buttons and left stick are the
//! controllers', so the game's pad support (play, the screens, the prompts,
//! the power wheel) takes them as it takes any pad.
//!
//! | Touch                 | Pad                       |
//! |-----------------------|---------------------------|
//! | A, B, X, Y            | A (South), B, X, Y        |
//! | left stick (+ click)  | left stick (+ click)      |
//! | right stick click     | right stick click         |
//! | triggers              | triggers (LT2, RT2)       |
//! | grips                 | bumpers (LB, RB)          |
//! | menu (left)           | Start                     |
//!
//! The right stick's axes are not the pad's: flicked across, it snap-turns
//! (`Snap`), unless `SnapHold` (the game's power wheel open, which takes
//! the stick for its pointer through `VrSticks::right`).
//!
//! The bindings are suggested for Meta's Touch profile, which runtimes
//! offer for every Quest controller.

use bevy::input::gamepad::{
    GamepadAxis, GamepadButton, GamepadConnection, GamepadConnectionEvent,
    RawGamepadAxisChangedEvent, RawGamepadButtonChangedEvent, RawGamepadEvent,
};
use bevy::prelude::*;
use bevy_mod_openxr::{
    action_binding::{OxrSendActionBindings, OxrSuggestActionBinding},
    action_set_attaching::OxrAttachActionSet,
    action_set_syncing::{OxrActionSetSyncSet, OxrSyncActionSet},
    openxr_session_running,
    resources::OxrInstance,
    session::OxrSession,
};
use bevy_mod_xr::session::{XrSessionCreated, session_available};
use bevy_mod_xr::spaces::XrSpaceLocationFlags;

const TOUCH: &str = "/interaction_profiles/oculus/touch_controller";

/// Oculus' USB vendor id, for the virtual pad (the game draws an Xbox
/// pad's prompts for it, whose face buttons are lettered as Touch's).
const OCULUS_VENDOR: u16 = 0x2833;

/// A flick counts past this far over, and again once the stick came back
/// within `REARM`.
const FLICK: f32 = 0.7;
const REARM: f32 = 0.3;

/// Under this far from the middle the right stick reads as resting.
const DEAD_ZONE: f32 = 0.15;

/// The sticks this frame: `left` as the runtime reads it, `right` with its
/// dead zone taken out (0 to 1 from the middle). x right, y forward (up).
#[derive(Resource, Debug, Clone, Copy, Default)]
pub struct VrSticks {
    pub left: Vec2,
    pub right: Vec2,
}

/// While true, the right stick does not snap-turn (the game's power wheel
/// has it).
#[derive(Resource, Debug, Clone, Copy, Default)]
pub struct SnapHold(pub bool);

/// The right stick's flick not yet taken (-1 left, 1 right), and whether
/// it has come back to the middle since the last.
#[derive(Resource, Debug, Clone, Copy, Default)]
pub(crate) struct Snap {
    flick: i8,
    armed: bool,
}

impl Snap {
    /// The flick not yet taken, taken.
    pub(crate) fn take(&mut self) -> i8 {
        std::mem::take(&mut self.flick)
    }

    fn read(&mut self, x: f32, held: bool) {
        if held {
            // Back in the middle before it flicks again.
            self.armed = false;
            self.flick = 0;
        }
        if x.abs() < REARM {
            self.armed = true;
        } else if self.armed && x.abs() > FLICK {
            self.flick = if x > 0.0 { 1 } else { -1 };
            self.armed = false;
        }
    }
}

/// The sticks are read in this set, in `PreUpdate`.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct ReadControllers;

/// The virtual gamepad the controllers play as.
#[derive(Resource, Debug, Clone, Copy)]
pub struct VirtualPad(pub Entity);

/// Touch's buttons, each with the pad button it plays and its binding.
const BUTTONS: [(GamepadButton, &str); 7] = [
    (GamepadButton::South, "/user/hand/right/input/a/click"),
    (GamepadButton::East, "/user/hand/right/input/b/click"),
    (GamepadButton::West, "/user/hand/left/input/x/click"),
    (GamepadButton::North, "/user/hand/left/input/y/click"),
    (GamepadButton::Start, "/user/hand/left/input/menu/click"),
    (
        GamepadButton::LeftThumb,
        "/user/hand/left/input/thumbstick/click",
    ),
    (
        GamepadButton::RightThumb,
        "/user/hand/right/input/thumbstick/click",
    ),
];

/// Touch's analogue triggers and grips, each with the pad button it plays.
const SQUEEZES: [(GamepadButton, &str); 4] = [
    (
        GamepadButton::LeftTrigger2,
        "/user/hand/left/input/trigger/value",
    ),
    (
        GamepadButton::RightTrigger2,
        "/user/hand/right/input/trigger/value",
    ),
    (
        GamepadButton::LeftTrigger,
        "/user/hand/left/input/squeeze/value",
    ),
    (
        GamepadButton::RightTrigger,
        "/user/hand/right/input/squeeze/value",
    ),
];

/// While true the right trigger is the pointer's (`panel`'s click on a
/// menu), not the pad's: the pad sees it let go.
#[derive(Resource, Debug, Clone, Copy, Default)]
pub struct PointerClaim(pub bool);

/// The triggers as pulled this frame (0 to 1), whoever has them.
#[derive(Resource, Debug, Clone, Copy, Default)]
pub struct VrTriggers {
    pub left: f32,
    pub right: f32,
}

/// The right controller's aiming pose (OpenXR's `aim` pose: from the
/// controller's front, along where it points), tracked in the play space:
/// its `Transform` is the pose there (`Tracked` says whether it is).
#[derive(Component)]
pub struct RightAim;

/// The left controller's aiming pose, as `RightAim` is the right's.
#[derive(Component)]
pub struct LeftAim;

/// Each controller's grip pose (OpenXR's `grip` pose: in the middle of
/// the closed hand, -Z out of the fist's thumb side along the tunnel the
/// fingers make), tracked in the play space as the aim poses are.
#[derive(Component)]
pub struct RightGrip;
#[derive(Component)]
pub struct LeftGrip;

/// Whether a tracked pose was found this frame.
#[derive(Component, Default)]
pub struct Tracked(pub bool);

#[derive(Resource)]
struct Actions {
    set: openxr::ActionSet,
    aim: openxr::Action<openxr::Posef>,
    left_aim: openxr::Action<openxr::Posef>,
    right_grip: openxr::Action<openxr::Posef>,
    left_grip: openxr::Action<openxr::Posef>,
    walk: openxr::Action<openxr::Vector2f>,
    turn: openxr::Action<openxr::Vector2f>,
    buttons: Vec<(GamepadButton, openxr::Action<bool>)>,
    squeezes: Vec<(GamepadButton, openxr::Action<f32>)>,
}

/// What the virtual pad was last sent, to send only changes.
#[derive(Default)]
struct Sent {
    buttons: Vec<(GamepadButton, f32)>,
    axes: [f32; 2],
}

pub(crate) struct ControlsPlugin;

impl Plugin for ControlsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<VrSticks>()
            .init_resource::<PointerClaim>()
            .init_resource::<VrTriggers>()
            .init_resource::<Snap>()
            .init_resource::<SnapHold>()
            .add_systems(
                Startup,
                (create_actions, connect_pad).run_if(session_available),
            )
            .add_systems(OxrSendActionBindings, suggest_bindings)
            .add_systems(XrSessionCreated, (attach, track_aim))
            .add_systems(PostUpdate, tracked)
            .add_systems(
                PreUpdate,
                (
                    sync.before(OxrActionSetSyncSet),
                    read.after(OxrActionSetSyncSet).in_set(ReadControllers),
                )
                    .run_if(openxr_session_running)
                    .run_if(resource_exists::<Actions>),
            );
    }
}

fn create_actions(instance: Res<OxrInstance>, mut commands: Commands) {
    let made = (|| -> openxr::Result<Actions> {
        let set = instance.create_action_set("kjk", "kjk", 0)?;
        let mut buttons = Vec::new();
        for (button, _) in BUTTONS {
            let name = format!("{button:?}").to_lowercase();
            buttons.push((button, set.create_action(&name, &name, &[])?));
        }
        let mut squeezes = Vec::new();
        for (button, _) in SQUEEZES {
            let name = format!("{button:?}").to_lowercase();
            squeezes.push((button, set.create_action(&name, &name, &[])?));
        }
        Ok(Actions {
            aim: set.create_action("aim", "Aim", &[])?,
            left_aim: set.create_action("left_aim", "Left aim", &[])?,
            right_grip: set.create_action("right_grip", "Right grip", &[])?,
            left_grip: set.create_action("left_grip", "Left grip", &[])?,
            walk: set.create_action("walk", "Walk", &[])?,
            turn: set.create_action("turn", "Turn", &[])?,
            buttons,
            squeezes,
            set,
        })
    })();
    match made {
        Ok(actions) => {
            commands.insert_resource(actions);
        }
        Err(error) => error!("vr: the controllers' actions could not be made: {error}"),
    }
}

/// Connects the virtual pad as a backend (`bevy_gilrs`) does: Bevy's
/// gamepad systems read the raw events (`RawGamepadEvent`) for the input,
/// and the connection event for the `Gamepad` component.
fn connect_pad(
    mut commands: Commands,
    mut connections: MessageWriter<GamepadConnectionEvent>,
    mut raw: MessageWriter<RawGamepadEvent>,
) {
    let pad = commands.spawn_empty().id();
    let connected = GamepadConnectionEvent::new(
        pad,
        GamepadConnection::Connected {
            name: "Quest Touch (VR)".into(),
            vendor_id: Some(OCULUS_VENDOR),
            product_id: None,
        },
    );
    raw.write(connected.clone().into());
    connections.write(connected);
    commands.insert_resource(VirtualPad(pad));
}

fn suggest_bindings(
    actions: Option<Res<Actions>>,
    mut bindings: MessageWriter<OxrSuggestActionBinding>,
) {
    let Some(actions) = actions else { return };
    let mut bind = |action: openxr::sys::Action, path: &'static str| {
        bindings.write(OxrSuggestActionBinding {
            action,
            interaction_profile: TOUCH.into(),
            bindings: vec![path.into()],
        });
    };
    bind(actions.aim.as_raw(), "/user/hand/right/input/aim/pose");
    bind(actions.left_aim.as_raw(), "/user/hand/left/input/aim/pose");
    bind(
        actions.right_grip.as_raw(),
        "/user/hand/right/input/grip/pose",
    );
    bind(
        actions.left_grip.as_raw(),
        "/user/hand/left/input/grip/pose",
    );
    bind(actions.walk.as_raw(), "/user/hand/left/input/thumbstick");
    bind(actions.turn.as_raw(), "/user/hand/right/input/thumbstick");
    for ((_, action), (_, path)) in actions.buttons.iter().zip(BUTTONS) {
        bind(action.as_raw(), path);
    }
    for ((_, action), (_, path)) in actions.squeezes.iter().zip(SQUEEZES) {
        bind(action.as_raw(), path);
    }
}

fn attach(actions: Option<Res<Actions>>, mut attach: MessageWriter<OxrAttachActionSet>) {
    if let Some(actions) = actions {
        attach.write(OxrAttachActionSet(actions.set.clone()));
    }
}

/// The hands' aim and grip poses as entities in the play space (each an
/// `XrSpace`, which the runtime's spaces keep placed).
fn track_aim(actions: Option<Res<Actions>>, session: Res<OxrSession>, mut commands: Commands) {
    let Some(actions) = actions else { return };
    let mut track = |action: &openxr::Action<openxr::Posef>, name: &str| match session
        .create_action_space(action, openxr::Path::NULL, Isometry3d::IDENTITY)
    {
        Ok(space) => Some(commands.spawn((space, Tracked::default())).id()),
        Err(error) => {
            error!("vr: the {name} could not be tracked: {error}");
            None
        }
    };
    let right_aim = track(&actions.aim, "right hand's aim");
    let left_aim = track(&actions.left_aim, "left hand's aim");
    let right_grip = track(&actions.right_grip, "right hand's grip");
    let left_grip = track(&actions.left_grip, "left hand's grip");
    if let Some(pose) = right_aim {
        commands.entity(pose).insert(RightAim);
    }
    if let Some(pose) = left_aim {
        commands.entity(pose).insert(LeftAim);
    }
    if let Some(pose) = right_grip {
        commands.entity(pose).insert(RightGrip);
    }
    if let Some(pose) = left_grip {
        commands.entity(pose).insert(LeftGrip);
    }
}

/// Whether each tracked pose was found this frame.
fn tracked(mut poses: Query<(&XrSpaceLocationFlags, &mut Tracked)>) {
    for (flags, mut tracked) in &mut poses {
        let found = flags.position_tracked && flags.rotation_tracked;
        if tracked.0 != found {
            tracked.0 = found;
        }
    }
}

fn sync(actions: Res<Actions>, mut sync: MessageWriter<OxrSyncActionSet>) {
    sync.write(OxrSyncActionSet(actions.set.clone()));
}

/// `raw`, the stick as the runtime reads it, with its dead zone taken out.
fn rested(raw: Vec2) -> Vec2 {
    let length = raw.length();
    if length < DEAD_ZONE {
        return Vec2::ZERO;
    }
    raw / length * ((length.min(1.0) - DEAD_ZONE) / (1.0 - DEAD_ZONE))
}

#[allow(clippy::too_many_arguments)]
fn read(
    actions: Res<Actions>,
    session: Res<OxrSession>,
    pad: Option<Res<VirtualPad>>,
    hold: Res<SnapHold>,
    claim: Res<PointerClaim>,
    mut triggers: ResMut<VrTriggers>,
    mut sticks: ResMut<VrSticks>,
    mut snap: ResMut<Snap>,
    mut raw: MessageWriter<RawGamepadEvent>,
    mut sent: Local<Sent>,
) {
    let stick = |action: &openxr::Action<openxr::Vector2f>| {
        action
            .state(&session, openxr::Path::NULL)
            .ok()
            .filter(|state| state.is_active)
            .map_or(Vec2::ZERO, |state| {
                Vec2::new(state.current_state.x, state.current_state.y)
            })
    };
    sticks.left = stick(&actions.walk);
    sticks.right = rested(stick(&actions.turn));
    snap.read(sticks.right.x, hold.0);

    let Some(pad) = pad else { return };
    let pressed = actions.buttons.iter().map(|(button, action)| {
        let on = action
            .state(&session, openxr::Path::NULL)
            .is_ok_and(|state| state.is_active && state.current_state);
        (*button, if on { 1.0 } else { 0.0 })
    });
    let squeezed = actions.squeezes.iter().map(|(button, action)| {
        let value = action
            .state(&session, openxr::Path::NULL)
            .ok()
            .filter(|state| state.is_active)
            .map_or(0.0, |state| state.current_state);
        (*button, value)
    });
    let mut now: Vec<(GamepadButton, f32)> = pressed.chain(squeezed).collect();
    for (button, value) in &mut now {
        match button {
            GamepadButton::LeftTrigger2 => triggers.left = *value,
            GamepadButton::RightTrigger2 => {
                triggers.right = *value;
                // The pointer's while it has it: the pad sees it let go.
                if claim.0 {
                    *value = 0.0;
                }
            }
            _ => {}
        }
    }
    for (i, (button, value)) in now.iter().enumerate() {
        if sent.buttons.get(i).is_none_or(|(_, was)| was != value) {
            raw.write(RawGamepadButtonChangedEvent::new(pad.0, *button, *value).into());
        }
    }
    sent.buttons = now;
    for (i, (axis, value)) in [
        (GamepadAxis::LeftStickX, sticks.left.x),
        (GamepadAxis::LeftStickY, sticks.left.y),
    ]
    .into_iter()
    .enumerate()
    {
        if sent.axes[i] != value {
            raw.write(RawGamepadAxisChangedEvent::new(pad.0, axis, value).into());
            sent.axes[i] = value;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_flick_counts_once_until_the_stick_comes_back() {
        let mut snap = Snap::default();
        snap.read(0.0, false);
        snap.read(0.9, false);
        assert_eq!(snap.take(), 1);
        snap.read(0.95, false);
        assert_eq!(snap.take(), 0);
        snap.read(0.1, false);
        snap.read(-0.8, false);
        assert_eq!(snap.take(), -1);
    }

    #[test]
    fn a_stick_held_over_from_the_start_does_not_flick() {
        let mut snap = Snap::default();
        snap.read(0.9, false);
        assert_eq!(snap.take(), 0);
    }

    #[test]
    fn the_wheel_holding_the_stick_flicks_nothing_until_it_rests() {
        let mut snap = Snap::default();
        snap.read(0.0, false);
        snap.read(0.9, true);
        assert_eq!(snap.take(), 0);
        // Let go of the wheel with the stick still over: no flick yet.
        snap.read(0.9, false);
        assert_eq!(snap.take(), 0);
        snap.read(0.0, false);
        snap.read(0.9, false);
        assert_eq!(snap.take(), 1);
    }

    #[test]
    fn the_dead_zone_rests_and_full_stays_full() {
        assert_eq!(rested(Vec2::new(0.1, 0.0)), Vec2::ZERO);
        assert!((rested(Vec2::new(0.0, 1.0)).y - 1.0).abs() < 1e-6);
    }

    /// The virtual pad through Bevy's own gamepad systems: connected, it is
    /// a `Gamepad`, and what is sent as `RawGamepadEvent` reaches it.
    #[test]
    fn the_virtual_pad_is_a_gamepad_bevy_reads() {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, bevy::input::InputPlugin))
            .add_systems(Startup, connect_pad);
        app.update();
        let pad = app.world().resource::<VirtualPad>().0;
        assert!(
            app.world()
                .get::<bevy::input::gamepad::Gamepad>(pad)
                .is_some()
        );

        let world = app.world_mut();
        world.write_message(RawGamepadEvent::from(RawGamepadButtonChangedEvent::new(
            pad,
            GamepadButton::South,
            1.0,
        )));
        world.write_message(RawGamepadEvent::from(RawGamepadAxisChangedEvent::new(
            pad,
            GamepadAxis::LeftStickY,
            0.8,
        )));
        app.update();
        let gamepad = app
            .world()
            .get::<bevy::input::gamepad::Gamepad>(pad)
            .unwrap();
        assert!(gamepad.pressed(GamepadButton::South));
        assert!(gamepad.get(GamepadAxis::LeftStickY).unwrap() > 0.7);
    }

    #[test]
    fn every_action_name_is_a_valid_openxr_name() {
        for (button, _) in BUTTONS.iter().chain(&SQUEEZES) {
            let name = format!("{button:?}").to_lowercase();
            assert!(
                name.chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit()),
                "{name}"
            );
        }
    }
}
