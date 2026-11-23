//! The agreed VR control scheme (`vr-plan.md`, 2026-11-23): the Touch
//! controllers press the game's own actions (`pad::Actions`), as its keys
//! do, rather than playing pad buttons. The left stick still moves (the
//! virtual pad's), the head looks, the right stick snap-turns.
//!
//! - **Both grips are layers.** A grip alone does nothing (kept for
//!   two-handed grabs later). Right grip + right trigger, or left grip +
//!   left trigger, holds the power wheel open. Right grip + right stick:
//!   up and down choose the target's action, left and right the right and
//!   left hand's weapon. Right grip + Y switches the weapon sets; right
//!   grip + B steps the right active slot.
//! - **Two active action-bar slots, one per hand** (`Scheme::slots`): the
//!   left one holds only Force powers, the right one anything else
//!   (items, mines, feats, stealth). The left trigger with the left hand
//!   empty holds the left slot's key, so its power is cast from the left
//!   hand (`hands`, `sim::Command::left_hand`); a tap of B uses the right
//!   slot. The HUD's bar shows the two by their buttons ("LT", "B";
//!   `pad::ShownAs`).
//! - **Long presses** (`LONG_S`): a button with both fires its tap on
//!   release, if it was short. X: use the target / step the left active
//!   slot. B: the right slot / the next feat attack. Left stick click:
//!   stealth / solo mode. Right stick click: saber style / holster.
//! - Right trigger attacks; the left trigger with something in the left
//!   hand is the weapon's other mode. Right stick up jumps, held down
//!   crouches. Y switches the party leader. A and B together are the
//!   first-person key (F1); while A is held, B does nothing else. The menu
//!   button opens the menu (the pad's Start).
//!
//! While a menu or a conversation has the pointer nothing of this plays:
//! A selects, B goes back, the right trigger clicks (`vr_view::layered`).

use bevy::prelude::*;
use sim::combat::bar::{Content, SLOTS};
use vr::{Control, VrControls};

use crate::settings::{Action, BAR};

/// How long a press lasts before it is a long press (seconds).
pub(super) const LONG_S: f32 = 0.5;
/// How long a tap holds its action (seconds), so that a sim tick sees it.
const PULSE_S: f32 = 0.12;
/// A trigger is pulled past this far, and let go within the second.
const TRIGGER_ON: f32 = 0.6;
const TRIGGER_OFF: f32 = 0.4;
/// The right stick flicked past this far, back within the second.
const FLICK_ON: f32 = 0.7;
const FLICK_OFF: f32 = 0.3;

/// What an action-bar slot holds, for the hands: a Force power (the left
/// hand's) or anything else (the right's).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum SlotKind {
    Force,
    Other,
}

impl SlotKind {
    pub(super) fn of(content: Content) -> SlotKind {
        match content {
            Content::Power(_) => SlotKind::Force,
            _ => SlotKind::Other,
        }
    }
}

/// A button with a tap and a long press.
#[derive(Debug, Default, Clone, Copy)]
struct Press {
    down_s: f32,
    long: bool,
    /// Taken by a chord: neither its tap nor its long press plays.
    spent: bool,
    was: bool,
}

#[derive(Debug, PartialEq, Eq)]
enum Edge {
    Nothing,
    Tap,
    Long,
}

impl Press {
    fn step(&mut self, held: bool, dt: f32) -> Edge {
        let mut edge = Edge::Nothing;
        if held {
            if self.was {
                self.down_s += dt;
            } else {
                *self = Press {
                    was: true,
                    ..Press::default()
                };
            }
            if !self.long && !self.spent && self.down_s >= LONG_S {
                self.long = true;
                edge = Edge::Long;
            }
        } else if self.was {
            if !self.long && !self.spent {
                edge = Edge::Tap;
            }
            self.was = false;
        }
        edge
    }
}

/// The buttons with long presses, in `Scheme::presses`.
const X: usize = 0;
const B: usize = 1;
const LEFT_CLICK: usize = 2;
const RIGHT_CLICK: usize = 3;
const PRESSES: [Control; 4] = [
    Control::X,
    Control::B,
    Control::LeftStickClick,
    Control::RightStickClick,
];

/// What the scheme knows of the game this frame.
#[derive(Debug, Clone, Copy)]
pub(super) struct Context {
    /// A menu or a conversation has the pointer.
    pub pointing: bool,
    /// Nothing in the left hand: its trigger casts.
    pub left_free: bool,
    /// The right stick (x right, y up).
    pub stick: Vec2,
    /// What each action-bar slot holds.
    pub kinds: [Option<SlotKind>; SLOTS],
}

/// The actions the controllers press this frame.
#[derive(Debug, Default, PartialEq)]
pub(super) struct Out {
    pub held: Vec<Action>,
    pub pressed: Vec<Action>,
    /// The target's action moved on (1) or back (-1).
    pub cycle: i8,
    /// The right stick belongs to the right grip's layer (no snap turn).
    pub stick_taken: bool,
}

/// The scheme's state between frames.
#[derive(Debug, Default)]
pub(super) struct Scheme {
    presses: [Press; PRESSES.len()],
    triggers: [bool; 2],
    /// The right stick flicked up, down, left, right under the right grip.
    flicks: [bool; 4],
    /// The active slots: the left hand's (a Force power) and the right's.
    pub slots: [Option<usize>; 2],
    /// Taps holding their action a moment: each with its time left and
    /// whether it was pressed yet.
    pulses: Vec<(Action, f32, bool)>,
}

impl Scheme {
    pub(super) fn step(&mut self, controls: &VrControls, context: &Context, dt: f32) -> Out {
        let mut out = Out::default();
        // The active slots kept on what they are for.
        for (side, kind) in [SlotKind::Force, SlotKind::Other].into_iter().enumerate() {
            let fits = |slot: Option<usize>| {
                slot.is_some_and(|at| context.kinds.get(at).copied().flatten() == Some(kind))
            };
            if !fits(self.slots[side]) {
                self.slots[side] = next_slot(&context.kinds, None, kind);
            }
        }
        if context.pointing {
            // Nothing plays; what is held now plays nothing when let go.
            for (press, control) in self.presses.iter_mut().zip(PRESSES) {
                let held = controls.held(control);
                press.was = held;
                press.spent |= held;
            }
            self.triggers = [false; 2];
            self.flicks = [false; 4];
            self.pulses.clear();
            return out;
        }
        let held = |control| controls.held(control);
        let pressed = |control| controls.pressed(control);
        let value = |control: Control| controls.values[control.index()];
        let (left_grip, right_grip) = (held(Control::LeftGrip), held(Control::RightGrip));
        for (n, control) in [Control::LeftTrigger, Control::RightTrigger]
            .into_iter()
            .enumerate()
        {
            let pull = value(control);
            self.triggers[n] = pull > TRIGGER_ON || (self.triggers[n] && pull > TRIGGER_OFF);
        }
        let [left_trigger, right_trigger] = self.triggers;

        // The triggers.
        let wheeling = (right_trigger && right_grip) || (left_trigger && left_grip);
        if wheeling {
            out.held.push(Action::Wheel);
        } else {
            if right_trigger {
                out.held.push(Action::Attack);
            }
            if left_trigger {
                match (context.left_free, self.slots[0]) {
                    (true, Some(slot)) => out.held.push(BAR[slot]),
                    (true, None) => {}
                    (false, _) => out.held.push(Action::AltAttack),
                }
            }
        }

        // The right grip's layer on the right stick (the wheel's pointer
        // while the wheel is open).
        out.stick_taken = right_grip;
        let layer = right_grip && !wheeling;
        let stick = context.stick;
        let ways = [stick.y, -stick.y, -stick.x, stick.x];
        let mut flicked = [false; 4];
        for (n, along) in ways.into_iter().enumerate() {
            let on = layer && (along > FLICK_ON || (self.flicks[n] && along > FLICK_OFF));
            flicked[n] = on && !self.flicks[n];
            self.flicks[n] = on;
        }
        if flicked[0] {
            out.cycle -= 1;
        }
        if flicked[1] {
            out.cycle += 1;
        }
        if flicked[2] {
            out.pressed.push(Action::LeftHand);
        }
        if flicked[3] {
            out.pressed.push(Action::RightHand);
        }

        // The long presses.
        let edges: Vec<Edge> = (self.presses.iter_mut())
            .zip(PRESSES)
            .map(|(press, control)| press.step(held(control), dt))
            .collect();
        // A and B together: the first-person key. While A is held, B does
        // nothing else; under the right grip it steps the right slot.
        if (pressed(Control::A) && held(Control::B)) || (pressed(Control::B) && held(Control::A)) {
            out.pressed.push(Action::View);
        }
        if held(Control::B) && (held(Control::A) || right_grip) {
            if pressed(Control::B) && right_grip && !held(Control::A) {
                self.slots[1] = next_slot(&context.kinds, self.slots[1], SlotKind::Other);
            }
            self.presses[B].spent = true;
        }
        let mut taps = Vec::new();
        match edges[B] {
            Edge::Tap if !self.presses[B].spent => taps.extend(self.slots[1].map(|at| BAR[at])),
            Edge::Long => taps.push(Action::NextFeat),
            _ => {}
        }
        match edges[X] {
            Edge::Tap => taps.push(Action::Use),
            Edge::Long => {
                self.slots[0] = next_slot(&context.kinds, self.slots[0], SlotKind::Force);
            }
            Edge::Nothing => {}
        }
        for (edge, tap, long) in [
            (&edges[LEFT_CLICK], Action::Stealth, Action::Solo),
            (&edges[RIGHT_CLICK], Action::SaberStyle, Action::Holster),
        ] {
            match edge {
                Edge::Tap => taps.push(tap),
                Edge::Long => taps.push(long),
                Edge::Nothing => {}
            }
        }
        self.pulses
            .extend(taps.into_iter().map(|action| (action, PULSE_S, false)));

        // Y, and the right stick up and down.
        if pressed(Control::Y) {
            out.pressed.push(if right_grip {
                Action::SwitchWeapons
            } else {
                Action::Leader
            });
        }
        if !right_grip {
            if held(Control::RightStickUp) {
                out.held.push(Action::Jump);
            }
            if held(Control::RightStickDown) {
                out.held.push(Action::Crouch);
            }
        }

        // The taps, held a moment.
        for (action, left, was_pressed) in &mut self.pulses {
            out.held.push(*action);
            if !*was_pressed {
                out.pressed.push(*action);
                *was_pressed = true;
            }
            *left -= dt;
        }
        self.pulses.retain(|(_, left, _)| *left > 0.0);
        out
    }
}

/// The next slot after `from` (the first, without one) holding `kind`,
/// round the bar; none if no slot does.
fn next_slot(
    kinds: &[Option<SlotKind>; SLOTS],
    from: Option<usize>,
    kind: SlotKind,
) -> Option<usize> {
    let start = from.map_or(0, |at| at + 1);
    (0..SLOTS)
        .map(|n| (start + n) % SLOTS)
        .find(|&at| kinds[at] == Some(kind))
}

/// The HUD's bar labels for the active slots: the left one "LT", the right
/// one "B", the others none.
pub(super) fn slot_labels(slots: [Option<usize>; 2]) -> crate::pad::ShownAs {
    let label = |words: &str| ui::vm::KeyLabel {
        words: words.as_bytes().to_vec(),
        badge: None,
    };
    crate::pad::ShownAs(
        BAR.iter()
            .enumerate()
            .map(|(at, action)| {
                let shown = if slots[0] == Some(at) {
                    Some(label("LT"))
                } else if slots[1] == Some(at) {
                    Some(label("B"))
                } else {
                    None
                };
                (*action, shown)
            })
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Steps `scheme` through `frames` of 50 ms, each the controls held then
    /// (and their analogue values at 1), with `context`; the actions each
    /// frame pressed and held.
    fn run(
        scheme: &mut Scheme,
        context: &Context,
        frames: &[&[Control]],
    ) -> Vec<(Vec<Action>, Vec<Action>)> {
        let mut controls = VrControls::default();
        frames
            .iter()
            .map(|held| {
                let mut values = [0.0; Control::COUNT];
                for control in held.iter() {
                    values[control.index()] = 1.0;
                }
                controls = with(controls, values);
                let out = scheme.step(&controls, context, 0.05);
                (out.pressed, out.held)
            })
            .collect()
    }

    /// `controls` read with `values` (the next frame).
    fn with(mut controls: VrControls, values: [f32; Control::COUNT]) -> VrControls {
        controls.read(values);
        controls
    }

    fn context() -> Context {
        let mut kinds = [None; SLOTS];
        kinds[1] = Some(SlotKind::Other);
        kinds[3] = Some(SlotKind::Force);
        kinds[5] = Some(SlotKind::Force);
        kinds[6] = Some(SlotKind::Other);
        Context {
            pointing: false,
            left_free: true,
            stick: Vec2::ZERO,
            kinds,
        }
    }

    fn pressed_any(frames: &[(Vec<Action>, Vec<Action>)], action: Action) -> bool {
        frames.iter().any(|(pressed, _)| pressed.contains(&action))
    }

    #[test]
    fn a_tap_plays_on_release_and_a_long_press_while_held() {
        let mut scheme = Scheme::default();
        let x: &[Control] = &[Control::X];
        // A tap of X: use, once it is let go.
        let frames = run(&mut scheme, &context(), &[x, x, &[], &[]]);
        assert!(!pressed_any(&frames[..2], Action::Use));
        assert!(pressed_any(&frames[2..3], Action::Use));
        // Held a second: the left slot steps on (3 to 5), no use.
        let long = vec![x; 12];
        let frames = run(&mut scheme, &context(), &long);
        assert!(!pressed_any(&frames, Action::Use));
        assert_eq!(scheme.slots[0], Some(5));
        let frames = run(&mut scheme, &context(), &[&[], &[]]);
        assert!(
            !pressed_any(&frames, Action::Use),
            "not on its release either"
        );
    }

    #[test]
    fn the_left_trigger_casts_the_left_slot_with_an_empty_hand() {
        let mut scheme = Scheme::default();
        let lt: &[Control] = &[Control::LeftTrigger];
        let frames = run(&mut scheme, &context(), &[lt, lt]);
        assert!(frames[1].1.contains(&BAR[3]), "{frames:?}");
        // With something in the left hand: the weapon's other mode.
        let busy = Context {
            left_free: false,
            ..context()
        };
        let frames = run(&mut scheme, &busy, &[lt]);
        assert!(frames[0].1.contains(&Action::AltAttack));
        assert!(!frames[0].1.contains(&BAR[3]));
    }

    #[test]
    fn a_grip_with_its_trigger_opens_the_wheel_and_does_not_attack() {
        let mut scheme = Scheme::default();
        let frames = run(
            &mut scheme,
            &context(),
            &[
                &[Control::RightGrip, Control::RightTrigger],
                &[Control::RightGrip],
            ],
        );
        assert!(frames[0].1.contains(&Action::Wheel));
        assert!(!frames[0].1.contains(&Action::Attack));
        // A grip alone does nothing.
        assert!(
            frames[1].0.is_empty() && frames[1].1.is_empty(),
            "{frames:?}"
        );
        let frames = run(
            &mut scheme,
            &context(),
            &[&[Control::LeftGrip, Control::LeftTrigger]],
        );
        assert!(frames[0].1.contains(&Action::Wheel));
        let frames = run(&mut scheme, &context(), &[&[Control::RightTrigger]]);
        assert!(frames[0].1.contains(&Action::Attack));
    }

    #[test]
    fn a_and_b_together_switch_the_view_and_b_does_nothing_else() {
        let mut scheme = Scheme::default();
        let frames = run(
            &mut scheme,
            &context(),
            &[
                &[Control::A],
                &[Control::A, Control::B],
                &[Control::A],
                &[],
                &[],
            ],
        );
        assert!(pressed_any(&frames, Action::View));
        assert!(
            !pressed_any(&frames, BAR[1]),
            "B's tap stays quiet: {frames:?}"
        );
        // B alone: the right slot (1), on release.
        let frames = run(&mut scheme, &context(), &[&[Control::B], &[], &[]]);
        assert!(pressed_any(&frames, BAR[1]));
        assert!(!pressed_any(&frames, Action::View));
    }

    #[test]
    fn the_right_grip_takes_the_stick_and_y() {
        let mut scheme = Scheme::default();
        let mut up = context();
        up.stick = Vec2::new(0.0, 0.9);
        let grip: &[Control] = &[Control::RightGrip];
        let mut controls = VrControls::default();
        let mut values = [0.0; Control::COUNT];
        values[Control::RightGrip.index()] = 1.0;
        controls = with(controls, values);
        let out = scheme.step(&controls, &up, 0.05);
        assert!(out.stick_taken);
        assert_eq!(out.cycle, -1);
        // Held there: once.
        assert_eq!(scheme.step(&controls, &up, 0.05).cycle, 0);
        let frames = run(
            &mut scheme,
            &context(),
            &[grip, &[Control::RightGrip, Control::Y]],
        );
        assert!(pressed_any(&frames, Action::SwitchWeapons));
        assert!(!pressed_any(&frames, Action::Leader));
        let frames = run(&mut scheme, &context(), &[&[], &[Control::Y]]);
        assert!(pressed_any(&frames, Action::Leader));
    }

    #[test]
    fn the_wheel_keeps_the_stick_to_itself() {
        let mut scheme = Scheme::default();
        let mut pick = context();
        pick.stick = Vec2::new(0.9, 0.0);
        let mut controls = VrControls::default();
        let mut values = [0.0; Control::COUNT];
        values[Control::RightGrip.index()] = 1.0;
        values[Control::RightTrigger.index()] = 1.0;
        controls.read(values);
        let out = scheme.step(&controls, &pick, 0.05);
        assert!(out.held.contains(&Action::Wheel));
        assert!(!out.pressed.contains(&Action::RightHand), "{out:?}");
    }

    #[test]
    fn the_stick_clicks_have_a_tap_and_a_long_press() {
        let mut scheme = Scheme::default();
        let right: &[Control] = &[Control::RightStickClick];
        let frames = run(&mut scheme, &context(), &[right, &[]]);
        assert!(pressed_any(&frames, Action::SaberStyle));
        let mut long = vec![right; 12];
        long.push(&[]);
        let frames = run(&mut scheme, &context(), &long);
        assert!(pressed_any(&frames, Action::Holster));
        assert!(!pressed_any(&frames, Action::SaberStyle));
        let left: &[Control] = &[Control::LeftStickClick];
        let mut long = vec![left; 12];
        long.push(&[]);
        let frames = run(&mut scheme, &context(), &long);
        assert!(pressed_any(&frames, Action::Solo));
        assert!(!pressed_any(&frames, Action::Stealth));
    }

    #[test]
    fn nothing_plays_while_the_pointer_is_up() {
        let mut scheme = Scheme::default();
        let pointing = Context {
            pointing: true,
            ..context()
        };
        let frames = run(
            &mut scheme,
            &pointing,
            &[&[Control::X, Control::RightTrigger]],
        );
        assert!(frames[0].0.is_empty() && frames[0].1.is_empty());
        // Let go after the menu closed: X's tap does not play.
        let frames = run(&mut scheme, &context(), &[&[Control::X], &[]]);
        assert!(!pressed_any(&frames, Action::Use));
    }

    #[test]
    fn the_active_slots_find_their_kind() {
        let kinds = context().kinds;
        assert_eq!(next_slot(&kinds, None, SlotKind::Force), Some(3));
        assert_eq!(next_slot(&kinds, Some(5), SlotKind::Force), Some(3));
        assert_eq!(next_slot(&kinds, Some(1), SlotKind::Other), Some(6));
        assert_eq!(next_slot(&[None; SLOTS], None, SlotKind::Other), None);
        let labels = slot_labels([Some(3), Some(1)]);
        assert_eq!(labels.0[&BAR[3]].as_ref().unwrap().words, b"LT");
        assert_eq!(labels.0[&BAR[1]].as_ref().unwrap().words, b"B");
        assert_eq!(labels.0[&BAR[0]], None);
    }
}
