//! The Touch controllers through OpenXR actions, played as a gamepad: a
//! virtual Bevy gamepad (`VirtualPad`) whose buttons and left stick are the
//! controllers', so the game's pad support (play, the screens, the prompts,
//! the power wheel) takes them as it takes any pad.
//!
//! The left stick is always the pad's. Each of Touch's controls (`Control`)
//! plays the pad button the game binds it to (`VrBindings`), or none: by
//! default only the menu button, Start; the game sets the rest as it needs
//! (its own scheme presses its actions from `VrControls`, which has every
//! control's state).
//!
//! The right stick's axes are not the pad's: flicked across, it snap-turns
//! (`Snap`), pushed up or down it is a button each way, unless `SnapHold`
//! (the game's power wheel open, which takes the stick for its pointer
//! through `VrSticks::right`).
//!
//! The bindings are suggested for every controller profile in
//! `vr_controllers` (`profiles`): Touch, which runtimes offer for every
//! Quest controller, Index, Vive, Windows Mixed Reality, HP Reverb G2,
//! Pico 4 and the simple controller, each a file a player may edit.

use crate::profiles;
use bevy::input::gamepad::{
    GamepadAxis, GamepadButton, GamepadConnection, GamepadConnectionEvent,
    RawGamepadAxisChangedEvent, RawGamepadButtonChangedEvent, RawGamepadEvent,
};
use bevy::prelude::*;
use bevy_mod_openxr::{
    action_binding::OxrSendActionBindings,
    action_set_attaching::OxrAttachActionSet,
    action_set_syncing::{OxrActionSetSyncSet, OxrSyncActionSet},
    openxr_session_running,
    resources::OxrInstance,
    session::OxrSession,
};
use bevy_mod_xr::session::{XrSessionCreated, session_available};
use bevy_mod_xr::spaces::XrSpaceLocationFlags;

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

/// How much the left stick's across is made more of, for the pad (the
/// game's: a swoop's steering), at most full.
#[derive(Resource, Clone, Copy, Debug)]
pub struct LeftStickGain(pub f32);

impl Default for LeftStickGain {
    fn default() -> Self {
        Self(1.0)
    }
}

/// The sticks' ways the control scheme has this frame (a grip held over
/// `left_stick_left`, as the target's actions are chosen): the left
/// stick's across and along do not move the character then, the right
/// stick's across does not turn.
#[derive(Resource, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SticksTaken {
    pub left_across: bool,
    pub left_along: bool,
    pub right_across: bool,
}

/// How far across the right stick must be pushed to turn smoothly.
const SMOOTH_DEAD: f32 = 0.2;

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
    /// The stick's push across now (right positive), none while held.
    across: f32,
}

impl Snap {
    /// The flick not yet taken, taken.
    pub(crate) fn take(&mut self) -> i8 {
        std::mem::take(&mut self.flick)
    }

    /// The stick's push across now (right positive), for a smooth turn: none
    /// while held or inside `SMOOTH_DEAD`.
    pub(crate) fn across(&self) -> f32 {
        if self.across.abs() < SMOOTH_DEAD {
            0.0
        } else {
            self.across
        }
    }

    fn read(&mut self, x: f32, held: bool) {
        self.across = if held { 0.0 } else { x };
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

/// One of Touch's controls, as a button.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Control {
    A,
    B,
    X,
    Y,
    Menu,
    LeftStickClick,
    RightStickClick,
    LeftTrigger,
    RightTrigger,
    LeftGrip,
    RightGrip,
    RightStickUp,
    RightStickDown,
    LeftStickLeft,
    LeftStickRight,
    LeftStickUp,
    LeftStickDown,
    RightStickLeft,
    RightStickRight,
    Extra1,
    Extra2,
    Extra3,
    Extra4,
}

impl Control {
    pub const COUNT: usize = 23;
    pub const ALL: [Control; Control::COUNT] = [
        Control::A,
        Control::B,
        Control::X,
        Control::Y,
        Control::Menu,
        Control::LeftStickClick,
        Control::RightStickClick,
        Control::LeftTrigger,
        Control::RightTrigger,
        Control::LeftGrip,
        Control::RightGrip,
        Control::RightStickUp,
        Control::RightStickDown,
        Control::LeftStickLeft,
        Control::LeftStickRight,
        Control::LeftStickUp,
        Control::LeftStickDown,
        Control::RightStickLeft,
        Control::RightStickRight,
        Control::Extra1,
        Control::Extra2,
        Control::Extra3,
        Control::Extra4,
    ];

    /// Its name in the settings.
    pub fn name(self) -> &'static str {
        match self {
            Control::A => "a",
            Control::B => "b",
            Control::X => "x",
            Control::Y => "y",
            Control::Menu => "menu",
            Control::LeftStickClick => "left_stick_click",
            Control::RightStickClick => "right_stick_click",
            Control::LeftTrigger => "left_trigger",
            Control::RightTrigger => "right_trigger",
            Control::LeftGrip => "left_grip",
            Control::RightGrip => "right_grip",
            Control::RightStickUp => "right_stick_up",
            Control::RightStickDown => "right_stick_down",
            Control::LeftStickLeft => "left_stick_left",
            Control::LeftStickRight => "left_stick_right",
            Control::LeftStickUp => "left_stick_up",
            Control::LeftStickDown => "left_stick_down",
            Control::RightStickLeft => "right_stick_left",
            Control::RightStickRight => "right_stick_right",
            Control::Extra1 => "extra_1",
            Control::Extra2 => "extra_2",
            Control::Extra3 => "extra_3",
            Control::Extra4 => "extra_4",
        }
    }

    pub fn index(self) -> usize {
        Control::ALL
            .iter()
            .position(|control| *control == self)
            .unwrap_or(0)
    }
}

/// The pad button each control plays (`Control::index`), if any.
#[derive(Resource, Debug, Clone, Copy, PartialEq)]
pub struct VrBindings(pub [Option<GamepadButton>; Control::COUNT]);

/// Pad buttons the game holds down itself, besides what the controls
/// bound to them press (a tap of a control played as a pad button for a
/// moment: the menu button's).
#[derive(Resource, Debug, Clone, Default, PartialEq, Eq)]
pub struct PadHeld(pub Vec<GamepadButton>);

impl Default for VrBindings {
    fn default() -> Self {
        let mut pad = [None; Control::COUNT];
        pad[Control::Menu.index()] = Some(GamepadButton::Start);
        VrBindings(pad)
    }
}

/// Every control this frame: how far it is pressed (0 to 1), whether it is
/// held (past half) and whether it was pressed this frame.
#[derive(Resource, Debug, Clone, Copy, Default)]
pub struct VrControls {
    pub values: [f32; Control::COUNT],
    held: u32,
    pressed: u32,
}

impl VrControls {
    pub fn held(&self, control: Control) -> bool {
        self.held & 1 << control.index() != 0
    }

    pub fn pressed(&self, control: Control) -> bool {
        self.pressed & 1 << control.index() != 0
    }

    /// Without `control`: as if it were not touched.
    pub fn leave_out(&mut self, control: Control) {
        let bit = 1 << control.index();
        self.values[control.index()] = 0.0;
        self.held &= !bit;
        self.pressed &= !bit;
    }

    /// `values` as this frame reads them, `held` and `pressed` from them
    /// (against the frame before).
    pub fn read(&mut self, values: [f32; Control::COUNT]) {
        let held = (0..Control::COUNT)
            .filter(|&n| values[n] >= 0.5)
            .fold(0, |bits, n| bits | 1 << n);
        self.pressed = held & !self.held;
        self.held = held;
        self.values = values;
    }
}

/// The controls read as buttons (`profiles` binds them).
const BUTTONS: [Control; 11] = [
    Control::A,
    Control::B,
    Control::X,
    Control::Y,
    Control::Menu,
    Control::LeftStickClick,
    Control::RightStickClick,
    Control::Extra1,
    Control::Extra2,
    Control::Extra3,
    Control::Extra4,
];

/// The controls read as analogue squeezes (0 to 1).
const SQUEEZES: [Control; 4] = [
    Control::LeftTrigger,
    Control::RightTrigger,
    Control::LeftGrip,
    Control::RightGrip,
];

/// The pose and stick actions' names (each action's name, and its
/// localized name, must differ from every other's, the controls' included,
/// or the runtime makes none of them: `action_names_are_all_different`).
const POSES: [&str; 4] = [
    "right_aim_pose",
    "left_aim_pose",
    "right_grip_pose",
    "left_grip_pose",
];
const STICKS: [&str; 2] = ["walk", "turn"];
/// The controllers' rumble, right then left.
const HAPTICS: [&str; 2] = ["right_haptic", "left_haptic"];

/// Every action's name.
#[cfg(test)]
fn action_names() -> Vec<&'static str> {
    let controls = BUTTONS
        .iter()
        .chain(&SQUEEZES)
        .map(|control| control.name());
    controls.chain(POSES).chain(STICKS).chain(HAPTICS).collect()
}

/// The pad buttons the controls may play.
const PAD_BUTTONS: [GamepadButton; 16] = {
    use GamepadButton::*;
    [
        South,
        East,
        West,
        North,
        Start,
        Select,
        LeftThumb,
        RightThumb,
        LeftTrigger2,
        RightTrigger2,
        LeftTrigger,
        RightTrigger,
        DPadUp,
        DPadDown,
        DPadLeft,
        DPadRight,
    ]
};

/// The right stick pushed up or down past this far is held, until it comes
/// back within `STICK_LET_GO`.
const STICK_PRESS: f32 = 0.6;
const STICK_LET_GO: f32 = 0.4;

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
    buttons: Vec<(Control, openxr::Action<bool>)>,
    squeezes: Vec<(Control, openxr::Action<f32>)>,
    haptics: Vec<openxr::Action<openxr::Haptic>>,
}

/// A rumble the game asks of a controller: which hand (0 right, 1 left),
/// how strong (0 to 1) and how long (seconds).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pulse {
    pub hand: usize,
    pub amplitude: f32,
    pub seconds: f32,
}

/// The rumbles asked for this frame, played and cleared by the controls.
#[derive(Resource, Debug, Clone, Default)]
pub struct VrHaptics(pub Vec<Pulse>);

/// What the virtual pad was last sent (`PAD_BUTTONS`), to send only
/// changes.
#[derive(Default)]
struct Sent {
    buttons: [f32; PAD_BUTTONS.len()],
    axes: [f32; 2],
}

pub(crate) struct ControlsPlugin;

impl Plugin for ControlsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<VrSticks>()
            .init_resource::<LeftStickGain>()
            .init_resource::<SticksTaken>()
            .init_resource::<PointerClaim>()
            .init_resource::<VrTriggers>()
            .init_resource::<VrBindings>()
            .init_resource::<PadHeld>()
            .init_resource::<VrHaptics>()
            .init_resource::<VrControls>()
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
                    buzz.after(OxrActionSetSyncSet),
                    log_profile.after(OxrActionSetSyncSet),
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
        for control in BUTTONS {
            let name = control.name();
            buttons.push((control, set.create_action(name, name, &[])?));
        }
        let mut squeezes = Vec::new();
        for control in SQUEEZES {
            let name = control.name();
            squeezes.push((control, set.create_action(name, name, &[])?));
        }
        Ok(Actions {
            aim: set.create_action(POSES[0], POSES[0], &[])?,
            left_aim: set.create_action(POSES[1], POSES[1], &[])?,
            right_grip: set.create_action(POSES[2], POSES[2], &[])?,
            left_grip: set.create_action(POSES[3], POSES[3], &[])?,
            walk: set.create_action(STICKS[0], STICKS[0], &[])?,
            turn: set.create_action(STICKS[1], STICKS[1], &[])?,
            haptics: HAPTICS
                .iter()
                .map(|name| set.create_action(name, name, &[]))
                .collect::<openxr::Result<_>>()?,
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

/// Suggests every controller profile's bindings (`profiles`: the files
/// in `vr_controllers`, else the game's own), straight to the runtime so
/// that a file it refuses can give way to the game's own profile.
fn suggest_bindings(actions: Option<Res<Actions>>, instance: Res<OxrInstance>) {
    let Some(actions) = actions else { return };
    let (profiles, notes) = profiles::load(std::path::Path::new(profiles::FOLDER));
    for note in notes {
        warn!("vr: controllers: {note}");
    }
    for profile in profiles {
        match suggest(&instance, &actions, &profile) {
            Ok(count) => info!(
                "vr: controllers: {} from {} ({count} bindings)",
                profile.profile, profile.from
            ),
            Err(why) => {
                warn!(
                    "vr: controllers: {} from {} refused: {why}",
                    profile.profile, profile.from
                );
                let Some(own) =
                    profiles::default_for(&profile.profile).filter(|own| own.from != profile.from)
                else {
                    continue;
                };
                match suggest(&instance, &actions, &own) {
                    Ok(count) => info!(
                        "vr: controllers: {} from {} instead ({count} bindings)",
                        own.profile, own.from
                    ),
                    Err(why) => warn!("vr: controllers: {} refused: {why}", own.profile),
                }
            }
        }
    }
}

/// One profile's bindings suggested to the runtime: how many, or why not.
fn suggest(
    instance: &openxr::Instance,
    actions: &Actions,
    profile: &profiles::Profile,
) -> Result<usize, String> {
    let path = |input: &str| {
        instance
            .string_to_path(input)
            .map_err(|error| format!("{input}: {error}"))
    };
    let mut bindings = Vec::new();
    for (control, action) in &actions.buttons {
        for input in profile.inputs(control.name()) {
            bindings.push(openxr::Binding::new(action, path(input)?));
        }
    }
    for (control, action) in &actions.squeezes {
        for input in profile.inputs(control.name()) {
            bindings.push(openxr::Binding::new(action, path(input)?));
        }
    }
    for (slot, action) in [(STICKS[0], &actions.walk), (STICKS[1], &actions.turn)] {
        for input in profile.inputs(slot) {
            bindings.push(openxr::Binding::new(action, path(input)?));
        }
    }
    for (slot, action) in [
        (POSES[0], &actions.aim),
        (POSES[1], &actions.left_aim),
        (POSES[2], &actions.right_grip),
        (POSES[3], &actions.left_grip),
    ] {
        for input in profile.inputs(slot) {
            bindings.push(openxr::Binding::new(action, path(input)?));
        }
    }
    for (slot, action) in HAPTICS.iter().zip(&actions.haptics) {
        for input in profile.inputs(slot) {
            bindings.push(openxr::Binding::new(action, path(input)?));
        }
    }
    if bindings.is_empty() {
        return Err("it binds nothing".into());
    }
    instance
        .suggest_interaction_profile_bindings(path(&profile.profile)?, &bindings)
        .map_err(|error| error.to_string())?;
    Ok(bindings.len())
}

/// The profile the runtime uses for the player's controllers, logged when
/// it changes (looked at every `PROFILE_LOOK_S`): what a report needs to
/// tell which file plays.
fn log_profile(
    session: Res<OxrSession>,
    instance: Res<OxrInstance>,
    time: Res<Time>,
    mut since: Local<f32>,
    mut was: Local<Option<[String; 2]>>,
) {
    *since += time.delta_secs();
    if *since < PROFILE_LOOK_S && was.is_some() {
        return;
    }
    *since = 0.0;
    let profile = |hand: &str| {
        instance
            .string_to_path(hand)
            .and_then(|hand| session.current_interaction_profile(hand))
            .ok()
            .filter(|profile| *profile != openxr::Path::NULL)
            .and_then(|profile| instance.path_to_string(profile).ok())
            .unwrap_or_else(|| "none".to_string())
    };
    let now = [profile("/user/hand/left"), profile("/user/hand/right")];
    if was.as_ref() != Some(&now) {
        // Which file plays: a runtime may offer other controllers as one
        // it knows (SteamVR offers PS VR2's as Touch, so touch.ini plays).
        let (loaded, _) = profiles::load(std::path::Path::new(profiles::FOLDER));
        let from = |profile: &str| {
            loaded
                .iter()
                .find(|known| known.profile == profile)
                .map_or_else(|| "none".to_string(), |known| known.from.to_string())
        };
        info!(
            "vr: controllers in use: left {} ({}), right {} ({})",
            now[0],
            from(&now[0]),
            now[1],
            from(&now[1])
        );
        *was = Some(now);
    }
}

/// How often `log_profile` looks (seconds).
const PROFILE_LOOK_S: f32 = 2.0;

/// Plays the rumbles asked for (`VrHaptics`) on their controllers.
fn buzz(actions: Res<Actions>, session: Res<OxrSession>, mut asked: ResMut<VrHaptics>) {
    for pulse in asked.0.drain(..) {
        let Some(action) = actions.haptics.get(pulse.hand) else {
            continue;
        };
        let vibration = openxr::HapticVibration::new()
            .amplitude(pulse.amplitude.clamp(0.0, 1.0))
            .duration(openxr::Duration::from_nanos(
                (pulse.seconds.max(0.0) * 1e9) as i64,
            ))
            .frequency(openxr::FREQUENCY_UNSPECIFIED);
        if let Err(error) = action.apply_feedback(&session, openxr::Path::NULL, &vibration) {
            warn!("vr: a rumble could not be played: {error}");
        }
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
        // Shown, so what the game hangs from it shows as it says.
        Ok(space) => Some(
            commands
                .spawn((space, Tracked::default(), Visibility::Visible))
                .id(),
        ),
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
    (bindings, held, gain, across): (
        Res<VrBindings>,
        Res<PadHeld>,
        Res<LeftStickGain>,
        Res<SticksTaken>,
    ),
    mut controls: ResMut<VrControls>,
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
    snap.read(sticks.right.x, hold.0 || across.right_across);

    let mut values = [0.0; Control::COUNT];
    for (control, action) in &actions.buttons {
        let on = action
            .state(&session, openxr::Path::NULL)
            .is_ok_and(|state| state.is_active && state.current_state);
        values[control.index()] = if on { 1.0 } else { 0.0 };
    }
    for (control, action) in &actions.squeezes {
        values[control.index()] = action
            .state(&session, openxr::Path::NULL)
            .ok()
            .filter(|state| state.is_active)
            .map_or(0.0, |state| state.current_state);
    }
    // The right stick up and down, unless the power wheel has it.
    let was = [Control::RightStickUp, Control::RightStickDown].map(|c| controls.held(c));
    let [up, down] = stick_buttons(sticks.right.y, was, hold.0);
    values[Control::RightStickUp.index()] = if up { 1.0 } else { 0.0 };
    values[Control::RightStickDown.index()] = if down { 1.0 } else { 0.0 };
    // The sticks' other ways, as buttons (the control scheme's to use; the
    // left stick still walks and the right one turns, but not while
    // `SticksTaken` says the scheme has them).
    for ((more, less), along, holds) in [
        (
            (Control::LeftStickRight, Control::LeftStickLeft),
            sticks.left.x,
            false,
        ),
        (
            (Control::LeftStickUp, Control::LeftStickDown),
            sticks.left.y,
            false,
        ),
        (
            (Control::RightStickRight, Control::RightStickLeft),
            sticks.right.x,
            hold.0,
        ),
    ] {
        let was = [more, less].map(|c| controls.held(c));
        let [on_more, on_less] = stick_buttons(along, was, holds);
        values[more.index()] = if on_more { 1.0 } else { 0.0 };
        values[less.index()] = if on_less { 1.0 } else { 0.0 };
    }
    controls.read(values);
    triggers.left = values[Control::LeftTrigger.index()];
    triggers.right = values[Control::RightTrigger.index()];

    let Some(pad) = pad else { return };
    // The pointer has the right trigger while it claims it: the pad sees
    // that control let go.
    if claim.0 {
        values[Control::RightTrigger.index()] = 0.0;
    }
    let mut now = pad_buttons(&bindings, &values);
    for (n, button) in PAD_BUTTONS.iter().enumerate() {
        if held.0.contains(button) {
            now[n] = 1.0;
        }
    }
    for (n, (button, value)) in PAD_BUTTONS.iter().zip(now).enumerate() {
        if sent.buttons[n] != value {
            raw.write(RawGamepadButtonChangedEvent::new(pad.0, *button, value).into());
            sent.buttons[n] = value;
        }
    }
    for (i, (axis, value)) in [
        (
            GamepadAxis::LeftStickX,
            if across.left_across {
                0.0
            } else {
                (sticks.left.x * gain.0).clamp(-1.0, 1.0)
            },
        ),
        (
            GamepadAxis::LeftStickY,
            if across.left_along {
                0.0
            } else {
                sticks.left.y
            },
        ),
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

/// The right stick's up and down as buttons, from its `y` (up positive)
/// and whether each `was` held: held past `STICK_PRESS`, let go within
/// `STICK_LET_GO`; neither while the power wheel `holds` the stick.
fn stick_buttons(y: f32, was: [bool; 2], holds: bool) -> [bool; 2] {
    if holds {
        return [false; 2];
    }
    [y, -y]
        .into_iter()
        .zip(was)
        .map(|(along, was)| along > STICK_PRESS || (was && along > STICK_LET_GO))
        .collect::<Vec<_>>()
        .try_into()
        .unwrap_or([false; 2])
}

/// Each of `PAD_BUTTONS` as the controls bound to it press it: the most of
/// them.
fn pad_buttons(bindings: &VrBindings, values: &[f32; Control::COUNT]) -> [f32; PAD_BUTTONS.len()] {
    PAD_BUTTONS.map(|button| {
        (0..Control::COUNT)
            .filter(|&n| bindings.0[n] == Some(button))
            .map(|n| values[n])
            .fold(0.0, f32::max)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_stick_turns_smoothly_as_far_as_it_is_pushed_unless_held() {
        let mut snap = Snap::default();
        snap.read(0.1, false);
        assert_eq!(snap.across(), 0.0, "inside the dead zone");
        snap.read(-0.6, false);
        assert_eq!(snap.across(), -0.6);
        snap.read(0.9, true);
        assert_eq!(snap.across(), 0.0, "the wheel or the right grip has it");
    }

    #[test]
    fn the_profiles_bind_every_action_by_its_name() {
        let mut names = action_names();
        names.sort_unstable();
        let mut slots = crate::profiles::SLOTS.to_vec();
        slots.sort_unstable();
        assert_eq!(names, slots);
    }

    #[test]
    fn action_names_are_all_different() {
        let names = action_names();
        let mut unique = names.clone();
        unique.sort_unstable();
        unique.dedup();
        assert_eq!(unique.len(), names.len(), "{names:?}");
        // OpenXR's well-formed names: lower case, digits, '-', '_', '.'.
        for name in names {
            assert!(
                name.chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "-_.".contains(c)),
                "{name}"
            );
        }
    }

    #[test]
    fn the_stick_up_jumps_until_it_comes_back() {
        assert_eq!(stick_buttons(0.7, [false; 2], false), [true, false]);
        // Held while it stays over most of the way.
        assert_eq!(stick_buttons(0.5, [true, false], false), [true, false]);
        assert_eq!(stick_buttons(0.5, [false; 2], false), [false; 2]);
        assert_eq!(stick_buttons(0.3, [true, false], false), [false; 2]);
        assert_eq!(stick_buttons(-0.9, [false; 2], false), [false, true]);
        // Not while the power wheel has the stick.
        assert_eq!(stick_buttons(0.9, [false; 2], true), [false; 2]);
    }

    #[test]
    fn controls_play_the_buttons_they_are_bound_to() {
        let mut bindings = VrBindings::default();
        let mut values = [0.0; Control::COUNT];
        values[Control::Menu.index()] = 1.0;
        values[Control::A.index()] = 1.0;
        let at = |button| PAD_BUTTONS.iter().position(|b| *b == button).unwrap();
        let pressed = pad_buttons(&bindings, &values);
        // By default only the menu button plays: Start.
        assert_eq!(pressed[at(GamepadButton::Start)], 1.0);
        assert_eq!(pressed.iter().sum::<f32>(), 1.0);
        // Bound, A plays South.
        bindings.0[Control::A.index()] = Some(GamepadButton::South);
        assert_eq!(
            pad_buttons(&bindings, &values)[at(GamepadButton::South)],
            1.0
        );
    }

    #[test]
    fn a_control_is_pressed_the_frame_it_goes_down() {
        let mut controls = VrControls::default();
        let mut values = [0.0; Control::COUNT];
        values[Control::A.index()] = 1.0;
        controls.read(values);
        assert!(controls.pressed(Control::A) && controls.held(Control::A));
        controls.read(values);
        assert!(!controls.pressed(Control::A) && controls.held(Control::A));
    }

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
        for button in BUTTONS.iter().chain(&SQUEEZES) {
            let name = format!("{button:?}").to_lowercase();
            assert!(
                name.chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit()),
                "{name}"
            );
        }
    }
}
