//! The Touch controllers' sticks through OpenXR actions: the left walks
//! (`VrSticks::left`, which the game reads as a pad's left stick), the
//! right flicks a snap turn and, clicked, re-aligns the play space
//! (`Snap`).
//!
//! The bindings are suggested for Meta's Touch profile, which runtimes
//! offer for every Quest controller.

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

const TOUCH: &str = "/interaction_profiles/oculus/touch_controller";

/// A flick counts past this far over, and again once the stick came back
/// within `REARM`.
const FLICK: f32 = 0.7;
const REARM: f32 = 0.3;

/// Under this far from the middle a stick reads as resting.
const DEAD_ZONE: f32 = 0.15;

/// The sticks this frame, dead zone taken out (each 0 to 1 from the
/// middle): x right, y forward (up).
#[derive(Resource, Debug, Clone, Copy, Default)]
pub struct VrSticks {
    pub left: Vec2,
    pub right: Vec2,
}

/// The right stick's flick not yet taken (-1 left, 1 right), whether it has
/// come back to the middle since the last, and a click asking to re-align.
#[derive(Resource, Debug, Clone, Copy, Default)]
pub(crate) struct Snap {
    flick: i8,
    armed: bool,
    pub recentre: bool,
}

impl Snap {
    /// The flick not yet taken, taken.
    pub(crate) fn take(&mut self) -> i8 {
        std::mem::take(&mut self.flick)
    }

    fn read(&mut self, x: f32) {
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

#[derive(Resource)]
struct Actions {
    set: openxr::ActionSet,
    walk: openxr::Action<openxr::Vector2f>,
    turn: openxr::Action<openxr::Vector2f>,
    recentre: openxr::Action<bool>,
}

pub(crate) struct ControlsPlugin;

impl Plugin for ControlsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<VrSticks>()
            .init_resource::<Snap>()
            .add_systems(Startup, create_actions.run_if(session_available))
            .add_systems(OxrSendActionBindings, suggest_bindings)
            .add_systems(XrSessionCreated, attach)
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
        Ok(Actions {
            walk: set.create_action("walk", "Walk", &[])?,
            turn: set.create_action("turn", "Turn", &[])?,
            recentre: set.create_action("recentre", "Face the character", &[])?,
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
    bind(actions.walk.as_raw(), "/user/hand/left/input/thumbstick");
    bind(actions.turn.as_raw(), "/user/hand/right/input/thumbstick");
    bind(
        actions.recentre.as_raw(),
        "/user/hand/right/input/thumbstick/click",
    );
}

fn attach(actions: Option<Res<Actions>>, mut attach: MessageWriter<OxrAttachActionSet>) {
    if let Some(actions) = actions {
        attach.write(OxrAttachActionSet(actions.set.clone()));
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

fn read(
    actions: Res<Actions>,
    session: Res<OxrSession>,
    mut sticks: ResMut<VrSticks>,
    mut snap: ResMut<Snap>,
    mut was_clicked: Local<bool>,
) {
    let stick = |action: &openxr::Action<openxr::Vector2f>| {
        action
            .state(&session, openxr::Path::NULL)
            .ok()
            .filter(|state| state.is_active)
            .map_or(Vec2::ZERO, |state| {
                rested(Vec2::new(state.current_state.x, state.current_state.y))
            })
    };
    sticks.left = stick(&actions.walk);
    sticks.right = stick(&actions.turn);
    snap.read(sticks.right.x);
    let clicked = actions
        .recentre
        .state(&session, openxr::Path::NULL)
        .is_ok_and(|state| state.is_active && state.current_state);
    if clicked && !*was_clicked {
        snap.recentre = true;
    }
    *was_clicked = clicked;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_flick_counts_once_until_the_stick_comes_back() {
        let mut snap = Snap::default();
        snap.read(0.0);
        snap.read(0.9);
        assert_eq!(snap.take(), 1);
        snap.read(0.95);
        assert_eq!(snap.take(), 0);
        snap.read(0.1);
        snap.read(-0.8);
        assert_eq!(snap.take(), -1);
    }

    #[test]
    fn a_stick_held_over_from_the_start_does_not_flick() {
        let mut snap = Snap::default();
        snap.read(0.9);
        assert_eq!(snap.take(), 0);
    }

    #[test]
    fn the_dead_zone_rests_and_full_stays_full() {
        assert_eq!(rested(Vec2::new(0.1, 0.0)), Vec2::ZERO);
        assert!((rested(Vec2::new(0.0, 1.0)).y - 1.0).abs() < 1e-6);
    }
}
