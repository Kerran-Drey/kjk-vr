//! The VR control scheme (`vr-plan.md`): the Touch controllers press the
//! game's own actions (`pad::Actions`), as its keys do, rather than playing
//! pad buttons. The left stick still moves (the virtual pad's), the head
//! looks, the right stick snap-turns.
//!
//! - **Both grips are layers.** A grip held shows the action bar and the
//!   minimap (`Out::layer`). Right grip + right trigger, or left grip +
//!   left trigger, holds the power wheel open. Right grip + right stick
//!   up and down choose the target's action (across it still turns).
//!   Right grip + Y switches the weapon sets. The right and left hand's
//!   weapon keys have no button.
//! - **Two active action-bar slots, one per hand** (`Scheme::slots`): the
//!   left one holds only Force powers, the right one items, mines and
//!   stealth (feats have their own button, B). The left trigger casts the
//!   left slot's power, held as long as the trigger is (from the left
//!   hand: `hands`, `sim::Command::left_hand`); left grip + X steps it. A
//!   tap of A uses the right slot; right grip + A steps it. The HUD's bar
//!   shows the two by their buttons ("LT", "A"; `pad::ShownAs`).
//! - **B is the feat attack**, at once: held as long as B is (R: a Power
//!   Blast charges and a Sniper Shot steadies until let go; the saber
//!   throw with a lightsaber). Right grip + B picks the next one (T).
//! - **Taps on release** where a button does more: the menu button (long:
//!   first person, F1), Y (a tap the weapon sets, a double tap solo mode, a
//!   long press stealth; a single tap waits `DOUBLE_S` for a second), the
//!   right stick click (tap: holster, long: saber style), A (a double tap
//!   within `DOUBLE_S` switches the party leader, so a single tap waits that
//!   long to use the slot).
//! - X uses the target. Right trigger attacks. Right stick up jumps, held
//!   down crouches. The left stick click does nothing. A menu tap opens the
//!   menu (the pad's Start, `Out::menu`); in a menu the button is the pad's
//!   Start at once.
//!
//! While a menu or a conversation has the pointer nothing of this plays:
//! A selects, B goes back, the right trigger clicks (`vr_view::layered`).

use bevy::prelude::*;
use sim::combat::bar::{Content, SLOTS};
use vr::{Control, VrControls};

use crate::settings::{Action, BAR};

/// How long a press lasts before it is a long press (seconds).
pub(super) const LONG_S: f32 = 0.5;
/// How soon a second tap of A must follow the first to be a double tap
/// (seconds).
pub(super) const DOUBLE_S: f32 = 0.35;
/// How long a tap holds its action (seconds), so that a sim tick sees it.
pub(super) const PULSE_S: f32 = 0.12;
/// A trigger is pulled past this far, and let go within the second.
const TRIGGER_ON: f32 = 0.6;
const TRIGGER_OFF: f32 = 0.4;
/// The right stick flicked past this far, back within the second.
const FLICK_ON: f32 = 0.7;
const FLICK_OFF: f32 = 0.3;

/// What an action-bar slot holds, for the hands: a Force power (the left
/// hand's), a feat attack (B's, never an active slot) or anything else (the
/// right's).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum SlotKind {
    Force,
    Feat,
    Other,
}

impl SlotKind {
    pub(super) fn of(content: Content) -> SlotKind {
        match content {
            Content::Power(_) => SlotKind::Force,
            Content::Feat(_) => SlotKind::Feat,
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

/// The buttons with taps on release, in `Scheme::presses`.
const A: usize = 0;
const MENU: usize = 1;
const Y: usize = 2;
const RIGHT_CLICK: usize = 3;
const PRESSES: [Control; 4] = [
    Control::A,
    Control::Menu,
    Control::Y,
    Control::RightStickClick,
];

/// What the scheme knows of the game this frame.
#[derive(Debug, Clone, Copy)]
pub(super) struct Context {
    /// A menu or a conversation has the pointer.
    pub pointing: bool,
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
    /// The menu button tapped: the pad's Start to press a moment (the
    /// game's menu).
    pub menu: bool,
    /// An active slot or the feat attack changed (the bar shows a while).
    pub stepped: bool,
    /// A grip is held (the bar and the minimap show).
    pub layer: bool,
}

/// The scheme's state between frames.
#[derive(Debug, Default)]
pub(super) struct Scheme {
    presses: [Press; PRESSES.len()],
    triggers: [bool; 2],
    /// The right stick flicked up, down under the right grip.
    flicks: [bool; 2],
    /// The active slots: the left hand's (a Force power) and the right's.
    pub slots: [Option<usize>; 2],
    /// A first tap of A waiting for a second: the time left to wait.
    a_waits: Option<f32>,
    /// A first tap of Y waiting for a second (solo mode).
    y_waits: Option<f32>,
    /// The left trigger casting the left slot (held since it was pulled
    /// without the left grip).
    casting: bool,
    /// B holding the feat attack (held since it was pressed without the
    /// right grip).
    feating: bool,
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
            self.flicks = [false; 2];
            self.a_waits = None;
            self.y_waits = None;
            self.casting = false;
            self.feating = false;
            self.pulses.clear();
            return out;
        }
        let held = |control| controls.held(control);
        let pressed = |control| controls.pressed(control);
        let value = |control: Control| controls.values[control.index()];
        let (left_grip, right_grip) = (held(Control::LeftGrip), held(Control::RightGrip));
        out.layer = left_grip || right_grip;
        for (n, control) in [Control::LeftTrigger, Control::RightTrigger]
            .into_iter()
            .enumerate()
        {
            let pull = value(control);
            self.triggers[n] = pull > TRIGGER_ON || (self.triggers[n] && pull > TRIGGER_OFF);
        }
        let [left_trigger, right_trigger] = self.triggers;
        let mut taps = Vec::new();

        // The triggers: with their grip the wheel; the right one attacks,
        // the left one casts the Force slot while pulled.
        let wheeling = (right_trigger && right_grip) || (left_trigger && left_grip);
        if wheeling {
            out.held.push(Action::Wheel);
        } else if right_trigger {
            out.held.push(Action::Attack);
        }
        if left_trigger && !self.casting && !left_grip && !wheeling {
            if let Some(slot) = self.slots[0] {
                self.casting = true;
                // Held at least a moment, so a quick pull casts too.
                taps.push(BAR[slot]);
            }
        }
        self.casting &= left_trigger && !wheeling;
        if self.casting
            && let Some(slot) = self.slots[0]
        {
            out.held.push(BAR[slot]);
        }

        // The right grip's layer on the right stick, up and down (the
        // wheel's pointer while the wheel is open); across it still turns.
        let layer = right_grip && !wheeling;
        let stick = context.stick;
        let ways = [stick.y, -stick.y];
        let mut flicked = [false; 2];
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

        // X uses the target at once; with the left grip the Force slot
        // steps on instead.
        if pressed(Control::X) {
            if left_grip {
                self.slots[0] = next_slot(&context.kinds, self.slots[0], SlotKind::Force);
                out.stepped = true;
            } else {
                taps.push(Action::Use);
            }
        }

        // The taps on release.
        let edges: Vec<Edge> = (self.presses.iter_mut())
            .zip(PRESSES)
            .map(|(press, control)| press.step(held(control), dt))
            .collect();
        // The menu button: a tap the game's menu, a long press the
        // first-person key.
        match edges[MENU] {
            Edge::Tap => out.menu = true,
            Edge::Long => taps.push(Action::View),
            Edge::Nothing => {}
        }
        // Right grip + A steps the right slot; A does nothing else then.
        if pressed(Control::A) && right_grip {
            self.slots[1] = next_slot(&context.kinds, self.slots[1], SlotKind::Other);
            self.presses[A].spent = true;
            out.stepped = true;
        }
        // B: the feat attack (R) at once, held as long as B is (a Power
        // Blast charges, a Sniper Shot steadies, and leaves when let go);
        // right grip + B the next feat attack (T).
        if pressed(Control::B) {
            if right_grip {
                out.pressed.push(Action::NextFeat);
                out.stepped = true;
            } else {
                self.feating = true;
                taps.push(Action::DuelAltAttack);
            }
        }
        self.feating &= held(Control::B);
        if self.feating {
            out.held.push(Action::DuelAltAttack);
        }
        // A: a tap waits for a second one; two switch the leader, one uses
        // the right slot.
        if let Some(left) = &mut self.a_waits {
            *left -= dt;
            if *left <= 0.0 {
                self.a_waits = None;
                taps.extend(self.slots[1].map(|at| BAR[at]));
            }
        }
        if edges[A] == Edge::Tap && !self.presses[A].spent {
            if self.a_waits.take().is_some() {
                taps.push(Action::Leader);
            } else {
                self.a_waits = Some(DOUBLE_S);
            }
        }
        // Right grip + Y: the weapon sets switch; Y does nothing else then.
        if pressed(Control::Y) && right_grip {
            out.pressed.push(Action::SwitchWeapons);
            self.presses[Y].spent = true;
        }
        // Y: a tap switches the weapon sets (once the wait for a second is
        // over), a double tap solo mode, a long press stealth.
        if let Some(left) = &mut self.y_waits {
            *left -= dt;
            if *left <= 0.0 {
                self.y_waits = None;
                taps.push(Action::SwitchWeapons);
            }
        }
        match edges[Y] {
            Edge::Tap if !self.presses[Y].spent => {
                if self.y_waits.take().is_some() {
                    taps.push(Action::Solo);
                } else {
                    self.y_waits = Some(DOUBLE_S);
                }
            }
            Edge::Long => taps.push(Action::Stealth),
            _ => {}
        }
        match edges[RIGHT_CLICK] {
            Edge::Tap => taps.push(Action::Holster),
            Edge::Long => taps.push(Action::SaberStyle),
            Edge::Nothing => {}
        }

        // The right stick up and down.
        if !right_grip {
            if held(Control::RightStickUp) {
                out.held.push(Action::Jump);
            }
            if held(Control::RightStickDown) {
                out.held.push(Action::Crouch);
            }
        }

        // The taps, held a moment.
        self.pulses
            .extend(taps.into_iter().map(|action| (action, PULSE_S, false)));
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
/// one "A", the others none; the feat slot "R" (its attack), no chord.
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
                    Some(label("A"))
                } else {
                    None
                };
                (*action, shown)
            })
            .chain([
                (Action::DuelAltAttack, Some(label("R"))),
                (Action::NextFeat, None),
            ])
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
                controls.read(values);
                let out = scheme.step(&controls, context, 0.05);
                (out.pressed, out.held)
            })
            .collect()
    }

    fn context() -> Context {
        let mut kinds = [None; SLOTS];
        kinds[1] = Some(SlotKind::Other);
        kinds[3] = Some(SlotKind::Force);
        kinds[5] = Some(SlotKind::Force);
        kinds[6] = Some(SlotKind::Other);
        Context {
            pointing: false,
            stick: Vec2::ZERO,
            kinds,
        }
    }

    fn pressed_any(frames: &[(Vec<Action>, Vec<Action>)], action: Action) -> bool {
        frames.iter().any(|(pressed, _)| pressed.contains(&action))
    }

    fn held_at(frames: &[(Vec<Action>, Vec<Action>)], n: usize, action: Action) -> bool {
        frames[n].1.contains(&action)
    }

    #[test]
    fn the_left_trigger_casts_the_force_slot_while_pulled_and_y_steps_it() {
        let mut scheme = Scheme::default();
        let lt: &[Control] = &[Control::LeftTrigger];
        let frames = run(
            &mut scheme,
            &context(),
            &[lt, lt, lt, lt, lt, &[], &[], &[]],
        );
        assert!(pressed_any(&frames[..1], BAR[3]));
        assert!(held_at(&frames, 4, BAR[3]), "held while pulled");
        assert!(!held_at(&frames, 7, BAR[3]), "let go with the trigger");
        // A quick pull still holds it a moment.
        let frames = run(&mut scheme, &context(), &[lt, &[], &[]]);
        assert!(held_at(&frames, 1, BAR[3]));
        // Left grip + X: the next Force slot, no cast, no use; the bar
        // shows.
        let mut controls = VrControls::default();
        let mut stepped = false;
        for held in [
            &[Control::LeftGrip][..],
            &[Control::LeftGrip, Control::X],
            &[],
        ] {
            let mut values = [0.0; Control::COUNT];
            for control in held {
                values[control.index()] = 1.0;
            }
            controls.read(values);
            let out = scheme.step(&controls, &context(), 0.05);
            assert_eq!(out.layer, !held.is_empty());
            assert!(!out.pressed.contains(&BAR[3]) && !out.pressed.contains(&Action::Use));
            stepped |= out.stepped;
        }
        assert!(stepped);
        assert_eq!(scheme.slots[0], Some(5));
        // Right grip + Y: the weapon sets.
        let frames = run(
            &mut scheme,
            &context(),
            &[&[Control::RightGrip], &[Control::RightGrip, Control::Y]],
        );
        assert!(pressed_any(&frames, Action::SwitchWeapons));
        assert!(!pressed_any(&frames, BAR[5]));
    }

    #[test]
    fn b_fires_the_feat_at_once_held_while_held_and_the_right_grip_picks_the_next() {
        let mut scheme = Scheme::default();
        let b: &[Control] = &[Control::B];
        let frames = run(
            &mut scheme,
            &context(),
            &[b, b, b, b, b, b, &[], &[], &[], &[]],
        );
        assert!(pressed_any(&frames[..1], Action::DuelAltAttack), "at once");
        assert!(
            held_at(&frames, 5, Action::DuelAltAttack),
            "held while held"
        );
        assert!(!held_at(&frames, 9, Action::DuelAltAttack), "let go with B");
        assert!(!pressed_any(&frames, Action::Attack));
        let frames = run(
            &mut scheme,
            &context(),
            &[
                &[Control::RightGrip],
                &[Control::RightGrip, Control::B],
                &[],
            ],
        );
        assert!(pressed_any(&frames, Action::NextFeat));
        assert!(!pressed_any(&frames, Action::DuelAltAttack));
    }

    #[test]
    fn a_uses_the_right_slot_steps_it_with_the_right_grip_and_twice_switches_the_leader() {
        let mut scheme = Scheme::default();
        let a: &[Control] = &[Control::A];
        // One tap: the right slot, once the wait for a second is over.
        let frames = run(
            &mut scheme,
            &context(),
            &[a, &[], &[], &[], &[], &[], &[], &[], &[], &[]],
        );
        assert!(!pressed_any(&frames[..2], BAR[1]));
        assert!(pressed_any(&frames, BAR[1]));
        assert!(!pressed_any(&frames, Action::Leader));
        // Two quick taps: the leader, no slot.
        let frames = run(
            &mut scheme,
            &context(),
            &[a, &[], a, &[], &[], &[], &[], &[], &[], &[]],
        );
        assert!(pressed_any(&frames, Action::Leader));
        assert!(!pressed_any(&frames, BAR[1]));
        // Right grip + A: the next slot that is not a power or a feat.
        let mut feats = context();
        feats.kinds[4] = Some(SlotKind::Feat);
        let frames = run(
            &mut scheme,
            &feats,
            &[
                &[Control::RightGrip],
                &[Control::RightGrip, Control::A],
                &[Control::RightGrip],
                &[],
                &[],
                &[],
                &[],
                &[],
                &[],
                &[],
            ],
        );
        assert!(!pressed_any(&frames, BAR[1]) && !pressed_any(&frames, BAR[6]));
        assert_eq!(scheme.slots[1], Some(6));
    }

    #[test]
    fn the_menu_button_opens_the_menu_on_a_tap_and_switches_the_view_on_a_long_press() {
        let mut scheme = Scheme::default();
        let menu: &[Control] = &[Control::Menu];
        let mut controls = VrControls::default();
        let mut step = |held: &[Control]| {
            let mut values = [0.0; Control::COUNT];
            for control in held {
                values[control.index()] = 1.0;
            }
            controls.read(values);
            scheme.step(&controls, &context(), 0.05)
        };
        assert!(!step(menu).menu, "on release");
        assert!(step(&[]).menu);
        let mut outs: Vec<Out> = (0..12).map(|_| step(menu)).collect();
        outs.push(step(&[]));
        assert!(outs.iter().any(|out| out.pressed.contains(&Action::View)));
        assert!(outs.iter().all(|out| !out.menu));
    }

    #[test]
    fn x_uses_the_target_at_once() {
        let mut scheme = Scheme::default();
        let frames = run(&mut scheme, &context(), &[&[Control::X]]);
        assert!(pressed_any(&frames, Action::Use));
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
        assert!(held_at(&frames, 0, Action::Wheel));
        assert!(!held_at(&frames, 0, Action::Attack));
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
        assert!(held_at(&frames, 0, Action::Wheel));
        assert!(!pressed_any(&frames, BAR[3]), "the wheel, no cast");
        let frames = run(&mut scheme, &context(), &[&[Control::RightTrigger]]);
        assert!(held_at(&frames, 0, Action::Attack));
    }

    #[test]
    fn the_right_grip_cycles_actions_on_the_stick_but_not_while_the_wheel_is_open() {
        let mut scheme = Scheme::default();
        let mut up = context();
        up.stick = Vec2::new(0.0, 0.9);
        let mut controls = VrControls::default();
        let mut values = [0.0; Control::COUNT];
        values[Control::RightGrip.index()] = 1.0;
        controls.read(values);
        let out = scheme.step(&controls, &up, 0.05);
        assert_eq!(out.cycle, -1);
        assert!(!out.held.contains(&Action::Jump));
        assert_eq!(scheme.step(&controls, &up, 0.05).cycle, 0, "once");
        let mut pick = context();
        pick.stick = Vec2::new(0.9, 0.0);
        values[Control::RightTrigger.index()] = 1.0;
        controls.read(values);
        let out = scheme.step(&controls, &pick, 0.05);
        assert!(out.held.contains(&Action::Wheel));
        assert!(!out.pressed.contains(&Action::RightHand), "{out:?}");
        // Across under the right grip: nothing (it turns).
        values[Control::RightTrigger.index()] = 0.0;
        controls.read(values);
        let out = scheme.step(&controls, &pick, 0.05);
        assert!(out.pressed.is_empty() && out.cycle == 0, "{out:?}");
    }

    #[test]
    fn the_stick_clicks_have_a_tap_and_a_long_press() {
        let mut scheme = Scheme::default();
        let right: &[Control] = &[Control::RightStickClick];
        let frames = run(&mut scheme, &context(), &[right, &[]]);
        assert!(pressed_any(&frames, Action::Holster));
        let mut long = vec![right; 12];
        long.push(&[]);
        let frames = run(&mut scheme, &context(), &long);
        assert!(pressed_any(&frames, Action::SaberStyle));
        assert!(!pressed_any(&frames, Action::Holster));
        // The left stick click does nothing.
        let left: &[Control] = &[Control::LeftStickClick];
        let mut long = vec![left; 12];
        long.push(&[]);
        let frames = run(&mut scheme, &context(), &long);
        assert!(frames.iter().all(|(p, h)| p.is_empty() && h.is_empty()));
    }

    #[test]
    fn y_switches_weapon_sets_twice_is_solo_mode_and_held_is_stealth() {
        let mut scheme = Scheme::default();
        let y: &[Control] = &[Control::Y];
        let frames = run(
            &mut scheme,
            &context(),
            &[y, &[], &[], &[], &[], &[], &[], &[], &[]],
        );
        assert!(
            !pressed_any(&frames[..5], Action::SwitchWeapons),
            "waits for a second tap"
        );
        assert!(
            pressed_any(&frames, Action::SwitchWeapons),
            "one tap: the weapon sets"
        );
        assert!(!pressed_any(&frames, Action::Solo));
        let frames = run(
            &mut scheme,
            &context(),
            &[y, &[], y, &[], &[], &[], &[], &[], &[], &[]],
        );
        assert!(pressed_any(&frames, Action::Solo));
        assert!(!pressed_any(&frames, Action::SwitchWeapons));
        assert!(!pressed_any(&frames, Action::Stealth));
        let mut long = vec![y; 12];
        long.push(&[]);
        let frames = run(&mut scheme, &context(), &long);
        assert!(pressed_any(&frames, Action::Stealth));
        assert!(!pressed_any(&frames, Action::Solo));
        // Right grip + Y: the weapon sets alone.
        let frames = run(
            &mut scheme,
            &context(),
            &[
                &[Control::RightGrip],
                &[Control::RightGrip, Control::Y],
                &[],
                &[],
                &[],
                &[],
                &[],
                &[],
                &[],
            ],
        );
        let switched = frames
            .iter()
            .filter(|(pressed, _)| pressed.contains(&Action::SwitchWeapons))
            .count();
        assert_eq!(switched, 1, "once, no tap after");
        assert!(!pressed_any(&frames, Action::Solo) && !pressed_any(&frames, Action::Stealth));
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
            &[&[Control::B, Control::RightTrigger]],
        );
        assert!(frames[0].0.is_empty() && frames[0].1.is_empty());
        // Let go after the menu closed: B's tap does not play.
        let mut controls = VrControls::default();
        let mut values = [0.0; Control::COUNT];
        values[Control::B.index()] = 1.0;
        controls.read(values);
        scheme.step(&controls, &pointing, 0.05);
        controls.read(values);
        scheme.step(&controls, &context(), 0.05);
        controls.read([0.0; Control::COUNT]);
        let out = scheme.step(&controls, &context(), 0.05);
        assert!(!out.pressed.contains(&Action::DuelAltAttack), "{out:?}");
    }

    #[test]
    fn the_active_slots_find_their_kind() {
        let kinds = context().kinds;
        assert_eq!(next_slot(&kinds, None, SlotKind::Force), Some(3));
        assert_eq!(next_slot(&kinds, Some(5), SlotKind::Force), Some(3));
        assert_eq!(next_slot(&kinds, Some(1), SlotKind::Other), Some(6));
        assert_eq!(next_slot(&[None; SLOTS], None, SlotKind::Other), None);
        let mut feats = kinds;
        feats[2] = Some(SlotKind::Feat);
        assert_eq!(
            next_slot(&feats, Some(1), SlotKind::Other),
            Some(6),
            "skips feats"
        );
        let labels = slot_labels([Some(3), Some(1)]);
        assert_eq!(labels.0[&BAR[3]].as_ref().unwrap().words, b"LT");
        assert_eq!(labels.0[&BAR[1]].as_ref().unwrap().words, b"A");
        assert_eq!(labels.0[&BAR[0]], None);
    }
}
