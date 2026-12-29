//! The VR control scheme (`vr-plan.md`): the controllers press the game's
//! own actions (`pad::Actions`), as its keys do, rather than playing pad
//! buttons. The left stick still moves (the virtual pad's), the head looks,
//! the right stick snap-turns.
//!
//! Which control does what is a table (`Map`): the game's own
//! (`scheme.ini`) with what the player's `vr_controllers/scheme.ini` says
//! over it, line by line. Each action is bound to controls, each with a
//! grip held or none, and a gesture: held (`hold`), at once (`press`), a
//! tap on release, a long press, a double tap (a single tap then waits
//! `DOUBLE_S`). A grip held over a control plays the control's bindings
//! with that grip and not its others (`Scheme::step`). By default:
//!
//! - **Both grips are layers** for other buttons. The right grip with its trigger holds the power
//!   wheel open, the left one the quick wheel: the action bar's first four
//!   slots round the left hand (`quick`). Left grip + left stick left and
//!   right choose the target's
//!   action (the stick does not walk across then); X uses it. Right grip +
//!   Y switches the weapon sets.
//! - **One active action-bar slot** (`Scheme::slot`), of the quick
//!   wheel's (`QUICK_SLOTS`), whatever is in it: the quick wheel chooses
//!   it, left grip + X steps to the next. The left trigger uses it: a Force
//!   power (from the left hand: `hands`, `sim::Command::left_hand`) or a feat
//!   as long as the trigger is held, anything else once for each pull. The
//!   HUD's bar shows it by its button ("LT"; `pad::ShownAs`).
//! - **B is the feat attack**, at once: held as long as B is. Right grip +
//!   B picks the next one.
//! - The menu button: a tap the menu, a long press first person. Y: a tap
//!   the weapon sets, a double tap solo mode, a long press stealth. The
//!   right stick click: a tap holsters, a long press the saber style. A
//!   double tap of A switches the party leader. The right trigger attacks;
//!   the right stick up jumps, held down crouches.
//!
//! While a menu or a conversation has the pointer nothing of this plays:
//! A selects, B goes back, the right trigger clicks (`vr_view::layered`);
//! a control held then plays nothing until let go.
//!
//! **Classic KOTOR combat** (`Context::classic`) plays its own bindings
//! instead (`classic_*`: buttons of the virtual pad, KOTOR's pad layout,
//! `Does::Pad`), and of the others only those KOTOR keeps
//! (`CLASSIC_KEEPS`: the menu, use, the party, the weapon sets, solo
//! mode, stealth). The right trigger is the pointer then (`vr_view::classic`),
//! so nothing bound to it plays. KOTOR's menu by the portrait (the pad's LB
//! with the D-pad) has bindings of its own (`classic_self_*`,
//! `Does::PadShifted`).

use bevy::input::gamepad::GamepadButton;
use bevy::prelude::*;
use sim::combat::bar::{Content, SLOTS};
use vr::{Control, VrControls};

use crate::hud_api::QUICK_SLOTS;
use crate::settings::{Action, BAR};

/// How long a press lasts before it is a long press (seconds).
pub(super) const LONG_S: f32 = 0.5;
/// How soon a second tap must follow the first to be a double tap
/// (seconds).
pub(super) const DOUBLE_S: f32 = 0.35;
/// How long a tap holds its action (seconds), so that a sim tick sees it.
pub(super) const PULSE_S: f32 = 0.12;
/// A trigger is pulled past this far, and let go within the second.
const TRIGGER_ON: f32 = 0.6;
const TRIGGER_OFF: f32 = 0.4;

/// The game's own scheme, and the file it writes for the player.
pub(super) const DEFAULT_SCHEME: &str = include_str!("scheme.ini");

/// How what an action-bar slot holds is used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum SlotKind {
    /// As long as its button is held: a Force power, a feat attack.
    Held,
    /// Once for each press, as a tap: an item, a mine, stealth. (Its button
    /// held would open the pick of another item of the kind.)
    Once,
}

impl SlotKind {
    pub(super) fn of(content: Content) -> SlotKind {
        match content {
            Content::Power(_) | Content::Feat(_) => SlotKind::Held,
            _ => SlotKind::Once,
        }
    }
}

/// What a binding does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Does {
    /// One of the game's actions.
    Act(Action),
    /// The active slot used (`left_slot`: it was the left hand's alone).
    UseSlot,
    /// The quick wheel open while held (`quick`).
    QuickWheel,
    /// The feat attack (held as long as it is).
    FeatAttack,
    NextFeat,
    /// The game's menu (the pad's Start a moment).
    Menu,
    NextAction,
    PreviousAction,
    /// Classic KOTOR combat's: a button of the virtual pad held (KOTOR's
    /// pad layout: `game_rtwp_hud`, `combat_modes::classic_controls`).
    Pad(GamepadButton),
    /// Classic KOTOR combat's: a button of the virtual pad with the pad's
    /// modifier held (LB, `pad::PadMap::modifier`): KOTOR's menu by the
    /// portrait, the medpacs, the mines and the Force powers
    /// (`game_rtwp_hud`'s bar).
    PadShifted(GamepadButton),
}

impl Does {
    /// Whether it plays in Classic KOTOR combat (`Context::classic`): the
    /// pad's buttons and what KOTOR keeps (`CLASSIC_KEEPS`); and only then
    /// for the pad's.
    fn plays_in(self, classic: bool) -> bool {
        match self {
            Does::Pad(_) | Does::PadShifted(_) => classic,
            does => !classic || CLASSIC_KEEPS.contains(&does),
        }
    }
}

/// What still plays in Classic KOTOR combat of the scheme's own actions.
const CLASSIC_KEEPS: [Does; 6] = [
    Does::Menu,
    Does::Act(Action::Use),
    Does::Act(Action::Leader),
    Does::Act(Action::SwitchWeapons),
    Does::Act(Action::Solo),
    Does::Act(Action::Stealth),
];

/// Every action's name in the scheme's file.
pub(super) const NAMES: [(&str, Does); 35] = [
    ("attack", Does::Act(Action::Attack)),
    ("wheel", Does::Act(Action::Wheel)),
    ("quick_wheel", Does::QuickWheel),
    ("left_slot", Does::UseSlot),
    ("feat_attack", Does::FeatAttack),
    ("next_feat", Does::NextFeat),
    ("use", Does::Act(Action::Use)),
    ("next_action", Does::NextAction),
    ("previous_action", Does::PreviousAction),
    ("jump", Does::Act(Action::Jump)),
    ("crouch", Does::Act(Action::Crouch)),
    ("menu", Does::Menu),
    ("first_person", Does::Act(Action::View)),
    ("leader", Does::Act(Action::Leader)),
    ("switch_weapons", Does::Act(Action::SwitchWeapons)),
    ("solo", Does::Act(Action::Solo)),
    ("stealth", Does::Act(Action::Stealth)),
    ("holster", Does::Act(Action::Holster)),
    ("saber_style", Does::Act(Action::SaberStyle)),
    ("right_hand", Does::Act(Action::RightHand)),
    // Classic KOTOR combat: KOTOR's pad layout. RB pauses, RT and LT step
    // through the targets, B cancels the last action queued, X clears the
    // queue, A takes the target menu's choice, the D-pad moves in it.
    ("classic_pause", Does::Pad(GamepadButton::RightTrigger)),
    (
        "classic_next_target",
        Does::Pad(GamepadButton::RightTrigger2),
    ),
    (
        "classic_previous_target",
        Does::Pad(GamepadButton::LeftTrigger2),
    ),
    ("classic_cancel", Does::Pad(GamepadButton::East)),
    ("classic_clear", Does::Pad(GamepadButton::West)),
    ("classic_confirm", Does::Pad(GamepadButton::South)),
    ("classic_menu_left", Does::Pad(GamepadButton::DPadLeft)),
    ("classic_menu_right", Does::Pad(GamepadButton::DPadRight)),
    ("classic_menu_up", Does::Pad(GamepadButton::DPadUp)),
    ("classic_menu_down", Does::Pad(GamepadButton::DPadDown)),
    // KOTOR's menu by the portrait (the pad's LB with the D-pad): the
    // medpacs, the mines, the Force powers; A with LB takes the choice.
    (
        "classic_self_left",
        Does::PadShifted(GamepadButton::DPadLeft),
    ),
    (
        "classic_self_right",
        Does::PadShifted(GamepadButton::DPadRight),
    ),
    ("classic_self_up", Does::PadShifted(GamepadButton::DPadUp)),
    (
        "classic_self_down",
        Does::PadShifted(GamepadButton::DPadDown),
    ),
    (
        "classic_self_confirm",
        Does::PadShifted(GamepadButton::South),
    ),
];

/// Actions of older schemes, their lines skipped without a word: the right
/// hand's own active slot, and the next slot without the quick wheel.
const RETIRED: [&str; 3] = ["right_slot", "step_right_slot", "step_left_slot"];

/// The words by which a file says that it has the defaults of scheme 2, and
/// the lines of those before it that changed: what they were, and are.
const MARK: &str = "# Scheme 2";
const LEADER: (&str, &str) = ("a double", "x double");
const USE: (&str, &str) = ("x press", "a press");
const SETS: (&str, &str) = ("y tap, right_grip+y press", "y tap");
const CHOICE: [(Does, (&str, &str)); 2] = [
    (
        Does::NextAction,
        (
            "left_grip+left_stick_right press",
            "right_grip+right_stick_right press",
        ),
    ),
    (
        Does::PreviousAction,
        (
            "left_grip+left_stick_left press",
            "right_grip+right_stick_left press",
        ),
    ),
];

/// How a binding's control plays it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Gesture {
    Hold,
    Press,
    Tap,
    Long,
    Double,
}

/// A grip held over a binding's control, or none.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Grip {
    None,
    Left,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Binding {
    pub does: Does,
    pub grip: Grip,
    pub control: Control,
    pub gesture: Gesture,
}

/// Which control does what: every binding.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Map(pub Vec<Binding>);

impl Default for Map {
    fn default() -> Self {
        Map::read(DEFAULT_SCHEME).0
    }
}

impl Map {
    /// `does`'s bindings, in order.
    pub(super) fn of(&self, does: Does) -> impl Iterator<Item = Binding> + '_ {
        self.0
            .iter()
            .filter(move |binding| binding.does == does)
            .copied()
    }

    /// The game's own scheme with `text`'s lines over it, action by
    /// action; what in `text` was left out, to log.
    pub(super) fn over_default(text: &str) -> (Map, Vec<String>) {
        let mut map = Map::default();
        let (lines, notes) = parse(text);
        for (does, bindings) in lines {
            map.0.retain(|binding| binding.does != does);
            map.0.extend(bindings);
        }
        // A file from before the quick wheel has the power wheel on its
        // buttons too: the quick wheel's then.
        let quick: Vec<Binding> = map.of(Does::QuickWheel).collect();
        map.0.retain(|binding| {
            binding.does != Does::Act(Action::Wheel)
                || !(quick.iter())
                    .any(|quick| (quick.grip, quick.control) == (binding.grip, binding.control))
        });
        (map, notes)
    }

    /// An older file's `text` with the lines that still say an old default
    /// saying the new one; none for a file that has them. What the player
    /// changed stays, and so do "use" and "leader" both where the player has
    /// another action on their new buttons.
    pub(super) fn renewed(text: &str) -> Option<String> {
        if text.lines().any(|line| line.trim_start().starts_with(MARK)) {
            return None;
        }
        let read = |words: &str| Map::read(words).0.0;
        let own = read(text);
        let of = |map: &[Binding], does: Does| -> Vec<Binding> {
            (map.iter().filter(|binding| binding.does == does).copied()).collect()
        };
        let renew = |text: String, does: Does, (old, new): (&str, &str)| {
            let line = |words: &str| read(&format!("{} = {words}", name_of(does)));
            if of(&own, does) == line(old) {
                super::remap::with_line(&text, does, &line(new))
            } else {
                text
            }
        };
        let text =
            format!("{MARK} (without this line, the game puts its newer defaults in once)\n{text}");
        let text = renew(text, Does::Act(Action::SwitchWeapons), SETS);
        // The target's action, unless the player has another one there.
        let there = |binding: &Binding| {
            binding.grip == Grip::Right
                && matches!(
                    binding.control,
                    Control::RightStickLeft | Control::RightStickRight
                )
                && !matches!(binding.does, Does::Pad(_) | Does::PadShifted(_))
        };
        let text = if own.iter().any(there) {
            text
        } else {
            (CHOICE.into_iter()).fold(text, |text, (does, words)| renew(text, does, words))
        };
        let moves = [Does::Act(Action::Use), Does::Act(Action::Leader)];
        let moved = renew(text.clone(), moves[0], USE);
        let moved = renew(moved, moves[1], LEADER);
        let map = Map::over_default(&moved).0.0;
        // Of the buttons A and X with no grip, in the fight.
        let on = |does: Does| {
            (map.iter()).filter(move |binding| {
                binding.does == does
                    && binding.grip == Grip::None
                    && matches!(binding.control, Control::A | Control::X)
            })
        };
        let clash = map.iter().any(|binding| {
            let others = (moves.into_iter()).filter(|does| *does != binding.does);
            !matches!(binding.does, Does::Pad(_) | Does::PadShifted(_))
                && binding.grip == Grip::None
                && others
                    .flat_map(on)
                    .any(|other| other.control == binding.control)
        });
        Some(if clash { text } else { moved })
    }

    /// `text` read alone.
    fn read(text: &str) -> (Map, Vec<String>) {
        let (lines, notes) = parse(text);
        (
            Map(lines
                .into_iter()
                .flat_map(|(_, bindings)| bindings)
                .collect()),
            notes,
        )
    }

    /// The first binding of `does`'s label on the HUD ("LT", "LG+X").
    fn label(&self, does: Does) -> Option<String> {
        let binding = self.0.iter().find(|binding| binding.does == does)?;
        let grip = match binding.grip {
            Grip::None => "",
            Grip::Left => "LG+",
            Grip::Right => "RG+",
        };
        Some(format!("{grip}{}", short(binding.control)))
    }
}

/// The action a scheme file's name is, if one.
pub(super) fn named(name: &str) -> Option<Does> {
    NAMES
        .iter()
        .find(|(known, _)| known.eq_ignore_ascii_case(name))
        .map(|(_, does)| *does)
}

/// An action's name in the scheme's file.
pub(super) fn name_of(does: Does) -> &'static str {
    NAMES
        .iter()
        .find(|(_, known)| *known == does)
        .map_or("", |(name, _)| name)
}

/// An action's name as words, capitalised ("Next action").
pub(super) fn title_of(does: Does) -> String {
    match does {
        Does::UseSlot => return "Use the selected element of the action bar".into(),
        _ => {}
    }
    let words = name_of(does).replace('_', " ");
    let mut chars = words.chars();
    chars.next().map_or_else(String::new, |first| {
        first.to_ascii_uppercase().to_string() + chars.as_str()
    })
}

/// A gesture's word in the scheme's file.
fn gesture_word(gesture: Gesture) -> &'static str {
    match gesture {
        Gesture::Hold => "hold",
        Gesture::Press => "press",
        Gesture::Tap => "tap",
        Gesture::Long => "long",
        Gesture::Double => "double",
    }
}

fn grip_prefix(grip: Grip, written: bool) -> &'static str {
    match (grip, written) {
        (Grip::None, _) => "",
        (Grip::Left, true) => "left_grip+",
        (Grip::Right, true) => "right_grip+",
        (Grip::Left, false) => "LG+",
        (Grip::Right, false) => "RG+",
    }
}

/// A binding as the scheme's file writes it (`left_grip+x press`).
pub(super) fn written(binding: &Binding) -> String {
    format!(
        "{}{} {}",
        grip_prefix(binding.grip, true),
        binding.control.name(),
        gesture_word(binding.gesture)
    )
}

/// A binding in the few letters a Controls row has room for
/// ("LG+LS< press"; a double tap "2x").
pub(super) fn compact(binding: &Binding) -> String {
    let control = match binding.control {
        Control::RightStickUp => "RS^",
        Control::RightStickDown => "RSv",
        Control::RightStickLeft => "RS<",
        Control::RightStickRight => "RS>",
        Control::LeftStickUp => "LS^",
        Control::LeftStickDown => "LSv",
        Control::LeftStickLeft => "LS<",
        Control::LeftStickRight => "LS>",
        other => short(other),
    };
    let gesture = match binding.gesture {
        Gesture::Double => "2x",
        other => gesture_word(other),
    };
    format!("{}{control} {gesture}", grip_prefix(binding.grip, false))
}

/// A control's short name on the HUD.
fn short(control: Control) -> &'static str {
    match control {
        Control::A => "A",
        Control::B => "B",
        Control::X => "X",
        Control::Y => "Y",
        Control::Menu => "Menu",
        Control::LeftStickClick => "LS",
        Control::RightStickClick => "RS",
        Control::LeftTrigger => "LT",
        Control::RightTrigger => "RT",
        Control::LeftGrip => "LG",
        Control::RightGrip => "RG",
        Control::RightStickUp => "RS up",
        Control::RightStickDown => "RS down",
        Control::LeftStickLeft => "LS left",
        Control::LeftStickRight => "LS right",
        Control::LeftStickUp => "LS up",
        Control::LeftStickDown => "LS down",
        Control::RightStickLeft => "RS left",
        Control::RightStickRight => "RS right",
        Control::Extra1 => "E1",
        Control::Extra2 => "E2",
        Control::Extra3 => "E3",
        Control::Extra4 => "E4",
    }
}

/// A scheme file's lines: each action and its bindings (none: unbound),
/// and what could not be read.
fn parse(text: &str) -> (Vec<(Does, Vec<Binding>)>, Vec<String>) {
    let mut lines = Vec::new();
    let mut notes = Vec::new();
    for (n, line) in text.lines().enumerate() {
        let line = line.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        let at = n + 1;
        let Some((name, value)) = line.split_once('=') else {
            notes.push(format!("line {at}: no `=` in \"{line}\""));
            continue;
        };
        let name = name.trim().to_ascii_lowercase();
        if RETIRED.contains(&name.as_str()) {
            continue;
        }
        let Some(does) = NAMES
            .iter()
            .find(|(known, _)| *known == name)
            .map(|(_, does)| *does)
        else {
            let known: Vec<&str> = NAMES.iter().map(|(known, _)| *known).collect();
            notes.push(format!(
                "line {at}: \"{name}\" is no action (they are: {})",
                known.join(", ")
            ));
            continue;
        };
        let read: Result<Vec<Binding>, String> = value
            .split(',')
            .map(str::trim)
            .filter(|binding| !binding.is_empty())
            .map(|binding| binding_of(does, binding))
            .collect();
        match read {
            Ok(bindings) => lines.push((does, bindings)),
            Err(why) => notes.push(format!("line {at} ({name}) is left out: {why}")),
        }
    }
    (lines, notes)
}

/// One binding's words: `[left_grip+|right_grip+]control gesture`.
fn binding_of(does: Does, words: &str) -> Result<Binding, String> {
    let mut parts = words.split_whitespace();
    let (Some(control), Some(gesture), None) = (parts.next(), parts.next(), parts.next()) else {
        return Err(format!("\"{words}\" is not `control gesture`"));
    };
    let (grip, control) = match control.to_ascii_lowercase() {
        c if c.starts_with("left_grip+") => (Grip::Left, c["left_grip+".len()..].to_string()),
        c if c.starts_with("right_grip+") => (Grip::Right, c["right_grip+".len()..].to_string()),
        c => (Grip::None, c),
    };
    let control = Control::ALL
        .iter()
        .find(|known| known.name() == control)
        .copied()
        .ok_or_else(|| format!("\"{control}\" is no control"))?;
    let gesture = match gesture.to_ascii_lowercase().as_str() {
        "hold" => Gesture::Hold,
        "press" => Gesture::Press,
        "tap" => Gesture::Tap,
        "long" => Gesture::Long,
        "double" => Gesture::Double,
        other => {
            return Err(format!(
                "\"{other}\" is no gesture (hold, press, tap, long, double)"
            ));
        }
    };
    Ok(Binding {
        does,
        grip,
        control,
        gesture,
    })
}

/// A button with a tap and a long press.
#[derive(Debug, Default, Clone, Copy)]
struct Press {
    down_s: f32,
    long: bool,
    /// Taken (held while the pointer was up): neither its tap nor its long
    /// press plays.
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

/// What the scheme knows of the game this frame.
#[derive(Debug, Clone, Copy)]
pub(super) struct Context {
    /// A menu or a conversation has the pointer.
    pub pointing: bool,
    /// What each action-bar slot holds.
    pub kinds: [Option<SlotKind>; SLOTS],
    /// The target offers more than one action to choose among (a door's
    /// open or bash, a mine's disarm or recover): only then do
    /// `next_action` and `previous_action` play, so their controls (the
    /// left stick across, by default) walk otherwise, even with the grip
    /// held for a two-handed weapon.
    pub choices: bool,
    /// Classic KOTOR combat plays (`Does::plays_in`): the right trigger is
    /// the pointer, nothing bound to it plays.
    pub classic: bool,
    /// The right and the left grip draw or holster a weapon in a zone on
    /// the body (`draw_zones::GripTaken`): they play nothing until let go,
    /// not even as a layer.
    pub grip_taken: [bool; 2],
    /// A gun drawn by itself is in the left hand (`draw_each::Drawn`): the
    /// left trigger fires it, and plays nothing else without a grip.
    pub left_gun: bool,
    /// The slot just chosen on the quick wheel.
    pub picked: Option<usize>,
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
    /// The quick wheel is held open.
    pub quick: bool,
    /// The left trigger is still held from the quick wheel: it is nothing
    /// else's until let go.
    pub left_spent: bool,
    /// The active slot or the feat attack changed (the bar shows a while).
    pub stepped: bool,
    /// The sticks' ways a binding plays on now (with the grips as they
    /// are): the left stick does not walk that way, the right stick does
    /// not turn (`vr::SticksTaken`).
    pub sticks_taken: vr::SticksTaken,
    /// The virtual pad's buttons to hold this frame (Classic KOTOR
    /// combat's, `Does::Pad`): a press or a tap held a moment.
    pub pad: Vec<GamepadButton>,
    /// The pad's modifier held with them (`Does::PadShifted`).
    pub shift: bool,
}

/// The controls a held wheel keeps to itself: the wheel's own bindings
/// play on them, nothing else.
const WHEEL_KEEPS: [Control; 4] = [
    Control::LeftTrigger,
    Control::RightTrigger,
    Control::RightStickUp,
    Control::RightStickDown,
];

/// The scheme's state between frames.
#[derive(Debug, Default)]
pub(super) struct Scheme {
    pub map: Map,
    /// The triggers past `TRIGGER_ON` (and not yet back under
    /// `TRIGGER_OFF`).
    triggers: [bool; 2],
    /// Each control down last frame (`Control::index`).
    was: [bool; Control::COUNT],
    /// Held while the pointer was up: nothing until let go.
    blocked: [bool; Control::COUNT],
    presses: [Press; Control::COUNT],
    /// The grip held when each control was pressed.
    pressed_with: [Option<Grip>; Control::COUNT],
    /// A first tap waiting for a second: the time left, the grip.
    waits: [Option<(f32, Grip)>; Control::COUNT],
    /// Each binding playing as held (`Map`'s order).
    holding: Vec<bool>,
    /// The active slot.
    pub slot: Option<usize>,
    /// The controls that hold the quick wheel open: once it closes they play
    /// nothing until let go.
    quick: [bool; Control::COUNT],
    /// Taps holding their action a moment: each with its time left and
    /// whether it was pressed yet.
    pulses: Vec<(Action, f32, bool)>,
    /// The pad's buttons pressed or tapped, held a moment: each with its
    /// time left.
    pad_pulses: Vec<(GamepadButton, f32)>,
    /// The pad's modifier held a moment with them (`Does::PadShifted`):
    /// the time left.
    shift_left: f32,
    /// Each stick way (`SticksTaken`'s order) pushed while it walked or
    /// turned: it keeps on until let go, though a binding wakes for it
    /// meanwhile (a door's choice coming into the target mid-strafe).
    walking: [bool; 3],
}

impl Scheme {
    pub(super) fn new(map: Map) -> Scheme {
        Scheme {
            map,
            ..Scheme::default()
        }
    }

    /// The scheme changed (the Controls page): its bindings anew, the
    /// active slot kept; what was held plays nothing until let go.
    pub(super) fn set_map(&mut self, map: Map) {
        let slot = self.slot;
        *self = Scheme::new(map);
        self.slot = slot;
        self.blocked = [true; Control::COUNT];
    }

    pub(super) fn step(&mut self, controls: &VrControls, context: &Context, dt: f32) -> Out {
        let mut out = Out::default();
        // The active slot kept on one with something in it.
        let filled = |slot: &usize| context.kinds[*slot].is_some();
        if let Some(picked) = context.picked.filter(filled) {
            self.slot = Some(picked);
        }
        if !self.slot.as_ref().is_some_and(filled) {
            self.slot = next_slot(&context.kinds, self.slot);
        }
        for (n, control) in [Control::LeftTrigger, Control::RightTrigger]
            .into_iter()
            .enumerate()
        {
            let pull = controls.values[control.index()];
            self.triggers[n] = pull > TRIGGER_ON || (self.triggers[n] && pull > TRIGGER_OFF);
        }
        let down: [bool; Control::COUNT] = std::array::from_fn(|n| match Control::ALL[n] {
            Control::LeftTrigger => self.triggers[0],
            Control::RightTrigger => self.triggers[1],
            control => controls.held(control),
        });
        self.holding.resize(self.map.0.len(), false);
        if context.pointing {
            // Nothing plays; what is held now plays nothing until let go.
            for (n, &held) in down.iter().enumerate() {
                self.blocked[n] |= held;
                self.presses[n].was = held;
                self.presses[n].spent |= held;
            }
            self.was = down;
            self.waits = [None; Control::COUNT];
            self.holding.iter_mut().for_each(|on| *on = false);
            self.pulses.clear();
            self.pad_pulses.clear();
            self.shift_left = 0.0;
            self.quick = [false; Control::COUNT];
            return out;
        }
        for (blocked, &held) in self.blocked.iter_mut().zip(&down) {
            *blocked &= held;
        }
        for (taken, grip) in context
            .grip_taken
            .into_iter()
            .zip([Control::RightGrip, Control::LeftGrip])
        {
            if taken {
                self.blocked[grip.index()] = true;
            }
        }
        let on: [bool; Control::COUNT] = std::array::from_fn(|n| down[n] && !self.blocked[n]);
        let is_on = |control: Control| on[control.index()];
        let (left_grip, right_grip) = (is_on(Control::LeftGrip), is_on(Control::RightGrip));
        // Each control's grip now: one held that it has bindings for.
        let map = &self.map.0;
        // Choosing the target's action plays only when it has a choice.
        let awake = |binding: &Binding| {
            (context.choices || !matches!(binding.does, Does::NextAction | Does::PreviousAction))
                && binding.does.plays_in(context.classic)
                && !(context.classic && binding.control == Control::RightTrigger)
                && !(context.classic
                    && binding.does == Does::Act(Action::Use)
                    && map.iter().any(|pad| {
                        matches!(pad.does, Does::Pad(_) | Does::PadShifted(_))
                            && (pad.grip, pad.control) == (binding.grip, binding.control)
                    }))
                && !(context.left_gun
                    && binding.control == Control::LeftTrigger
                    && binding.grip == Grip::None)
        };
        let grip_of = |control: Control| {
            let bound = |grip| {
                map.iter().any(|binding| {
                    binding.control == control && binding.grip == grip && awake(binding)
                })
            };
            if left_grip && bound(Grip::Left) {
                Grip::Left
            } else if right_grip && bound(Grip::Right) {
                Grip::Right
            } else {
                Grip::None
            }
        };
        let grips: [Grip; Control::COUNT] = std::array::from_fn(|n| grip_of(Control::ALL[n]));
        let taken = |ways: [Control; 2]| {
            ways.into_iter().any(|control| {
                map.iter().any(|binding| {
                    binding.control == control
                        && binding.grip == grips[control.index()]
                        && awake(binding)
                })
            })
        };
        let ways = [
            [Control::LeftStickLeft, Control::LeftStickRight],
            [Control::LeftStickUp, Control::LeftStickDown],
            [Control::RightStickLeft, Control::RightStickRight],
        ];
        let [left_across, left_along, right_across] = std::array::from_fn(|n| {
            let pushed = ways[n].into_iter().any(is_on);
            let bound = taken(ways[n]);
            self.walking[n] = pushed && (self.walking[n] || !bound);
            bound && !self.walking[n]
        });
        out.sticks_taken = vr::SticksTaken {
            left_across,
            left_along,
            right_across,
        };
        let plays =
            |binding: &Binding| binding.grip == grips[binding.control.index()] && awake(binding);
        let wheeling = map.iter().any(|binding| {
            binding.does == Does::Act(Action::Wheel)
                && binding.gesture == Gesture::Hold
                && plays(binding)
                && on[binding.control.index()]
        });
        let kept = |binding: &Binding| {
            wheeling
                && binding.does != Does::Act(Action::Wheel)
                && WHEEL_KEEPS.contains(&binding.control)
        };
        let mut fired: Vec<Does> = Vec::new();
        let mut held: Vec<Does> = Vec::new();
        let mut quick = [false; Control::COUNT];

        // Held, and at once.
        for (n, binding) in map.iter().enumerate() {
            let index = binding.control.index();
            let live = plays(binding) && !kept(binding);
            match binding.gesture {
                Gesture::Hold => {
                    let now = live && on[index];
                    quick[index] |= now && binding.does == Does::QuickWheel;
                    // The grip let go first: the trigger casts nothing.
                    if self.quick[index] && binding.does != Does::QuickWheel {
                        continue;
                    }
                    if now && !self.holding[n] {
                        fired.push(binding.does);
                    }
                    if now {
                        held.push(binding.does);
                    }
                    self.holding[n] = now;
                }
                Gesture::Press if live && on[index] && !self.was[index] => {
                    fired.push(binding.does);
                }
                _ => {}
            }
        }

        for (n, now) in quick.into_iter().enumerate() {
            if self.quick[n] && !now && on[n] {
                self.blocked[n] = true;
                self.presses[n].spent = true;
            }
        }
        self.quick = quick;
        out.left_spent = self.blocked[Control::LeftTrigger.index()];

        // Taps on release, long presses and double taps.
        for (index, control) in Control::ALL.into_iter().enumerate() {
            if on[index] && !self.was[index] {
                self.pressed_with[index] = Some(grips[index]);
            }
            let edge = self.presses[index].step(on[index], dt);
            let grip = self.pressed_with[index].unwrap_or(Grip::None);
            let of = |gesture: Gesture, grip: Grip| {
                map.iter()
                    .filter(move |binding| {
                        binding.control == control
                            && binding.grip == grip
                            && binding.gesture == gesture
                            && awake(binding)
                    })
                    .map(|binding| binding.does)
            };
            if let Some((left, waited_grip)) = &mut self.waits[index] {
                *left -= dt;
                if *left <= 0.0 {
                    let waited_grip = *waited_grip;
                    self.waits[index] = None;
                    fired.extend(of(Gesture::Tap, waited_grip));
                }
            }
            match edge {
                Edge::Long => fired.extend(of(Gesture::Long, grip)),
                Edge::Tap => {
                    if of(Gesture::Double, grip).next().is_some() {
                        match self.waits[index].take() {
                            Some((_, waited)) if waited == grip => {
                                fired.extend(of(Gesture::Double, grip));
                            }
                            _ => self.waits[index] = Some((DOUBLE_S, grip)),
                        }
                    } else {
                        fired.extend(of(Gesture::Tap, grip));
                    }
                }
                Edge::Nothing => {}
            }
        }
        self.was = on;

        let mut taps = Vec::new();
        for does in fired {
            match does {
                Does::Act(action) => taps.push(action),
                Does::UseSlot => taps.extend(self.slot.map(|at| BAR[at])),
                Does::QuickWheel => {}
                Does::FeatAttack => taps.push(Action::DuelAltAttack),
                Does::NextFeat => {
                    out.pressed.push(Action::NextFeat);
                    out.stepped = true;
                }
                Does::Menu => out.menu = true,
                Does::NextAction => out.cycle += 1,
                Does::PreviousAction => out.cycle -= 1,
                Does::Pad(button) => self.pad_pulses.push((button, PULSE_S)),
                Does::PadShifted(button) => {
                    self.pad_pulses.push((button, PULSE_S));
                    self.shift_left = PULSE_S;
                }
            }
        }
        for does in held {
            match does {
                // A held action: held, its first frame pressed (`taps`).
                Does::Act(action) => {
                    if !out.held.contains(&action) {
                        out.held.push(action);
                    }
                    // Plain holds (the attack, the wheel, a jump) press
                    // nothing of their own.
                    taps.retain(|tapped| *tapped != action);
                }
                Does::UseSlot => out.held.extend(
                    (self.slot)
                        .filter(|at| context.kinds[*at] == Some(SlotKind::Held))
                        .map(|at| BAR[at]),
                ),
                Does::QuickWheel => out.quick = true,
                Does::FeatAttack => out.held.push(Action::DuelAltAttack),
                Does::Pad(button) if !out.pad.contains(&button) => out.pad.push(button),
                Does::PadShifted(button) => {
                    out.shift = true;
                    if !out.pad.contains(&button) {
                        out.pad.push(button);
                    }
                }
                _ => {}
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
        for (button, left) in &mut self.pad_pulses {
            if !out.pad.contains(button) {
                out.pad.push(*button);
            }
            *left -= dt;
        }
        self.pad_pulses.retain(|(_, left)| *left > 0.0);
        if self.shift_left > 0.0 {
            out.shift = true;
            self.shift_left -= dt;
        }
        out
    }
}

/// The next slot after `from` (the first, without one) with something in it,
/// round the quick wheel's; none if they are empty.
fn next_slot(kinds: &[Option<SlotKind>; SLOTS], from: Option<usize>) -> Option<usize> {
    let start = from.map_or(0, |at| at + 1);
    (0..QUICK_SLOTS)
        .map(|n| (start + n) % QUICK_SLOTS)
        .find(|&at| kinds[at].is_some())
}

/// The HUD's bar labels: the active slot by the control that uses it
/// (`Map::label`: "LT" by default), the others none; the feat slot "R" (its
/// attack), no chord.
pub(super) fn slot_labels(slot: Option<usize>, map: &Map) -> crate::pad::ShownAs {
    let label = |words: &str| ui::vm::KeyLabel {
        words: words.as_bytes().to_vec(),
        badge: None,
    };
    let uses = map.label(Does::UseSlot);
    crate::pad::ShownAs(
        BAR.iter()
            .enumerate()
            .map(|(at, action)| {
                let shown = uses.as_deref().filter(|_| slot == Some(at)).map(label);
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
        // Slot 1 empty; the belt's (6 on) are not on the quick wheel.
        kinds[1] = Some(SlotKind::Held);
        kinds[2] = Some(SlotKind::Once);
        kinds[3] = Some(SlotKind::Held);
        kinds[6] = Some(SlotKind::Held);
        Context {
            pointing: false,
            kinds,
            choices: true,
            classic: false,
            grip_taken: [false; 2],
            left_gun: false,
            picked: None,
        }
    }

    #[test]
    fn a_gun_in_the_left_hand_takes_its_trigger_from_the_active_slot() {
        let gun = Context {
            left_gun: true,
            ..context()
        };
        let pulled: &[&[Control]] = &[&[Control::LeftTrigger], &[Control::LeftTrigger]];
        let play = |context: &Context| {
            let mut scheme = Scheme::default();
            let outs = outs(&mut scheme, context, pulled);
            outs.iter()
                .any(|out| !out.held.is_empty() || !out.pressed.is_empty())
        };
        assert!(play(&context()));
        assert!(!play(&gun));
        // With the grip it is the quick wheel's as ever.
        let mut scheme = Scheme::default();
        let wheel = outs(
            &mut scheme,
            &gun,
            &[
                &[Control::LeftGrip],
                &[Control::LeftGrip, Control::LeftTrigger],
            ],
        );
        assert!(wheel[1].quick);
    }

    #[test]
    fn a_right_grip_a_zone_took_plays_nothing_until_let_go() {
        let taken = Context {
            grip_taken: [true, false],
            ..context()
        };
        let mut scheme = Scheme::default();
        let held = outs(
            &mut scheme,
            &taken,
            &[
                &[Control::RightGrip],
                &[Control::RightGrip, Control::RightTrigger],
            ],
        );
        assert!(!held.iter().any(|out| out.held.contains(&Action::Wheel)));
        // Let go, it is a layer again.
        let wheel: &[Control] = &[Control::RightGrip, Control::RightTrigger];
        let free = outs(&mut scheme, &context(), &[&[], wheel]);
        assert!(free[1].held.contains(&Action::Wheel));
    }

    fn pressed_any(frames: &[(Vec<Action>, Vec<Action>)], action: Action) -> bool {
        frames.iter().any(|(pressed, _)| pressed.contains(&action))
    }

    fn held_at(frames: &[(Vec<Action>, Vec<Action>)], n: usize, action: Action) -> bool {
        frames[n].1.contains(&action)
    }

    #[test]
    fn the_left_trigger_uses_the_active_slot_whatever_is_in_it() {
        let mut scheme = Scheme::default();
        let lt: &[Control] = &[Control::LeftTrigger];
        let frames = run(
            &mut scheme,
            &context(),
            &[lt, lt, lt, lt, lt, &[], &[], &[]],
        );
        assert!(pressed_any(&frames[..1], BAR[1]), "the first filled one");
        assert!(held_at(&frames, 4, BAR[1]), "a power held while pulled");
        assert!(!held_at(&frames, 7, BAR[1]), "let go with the trigger");
        // A quick pull still holds it a moment.
        let frames = run(&mut scheme, &context(), &[lt, &[], &[]]);
        assert!(held_at(&frames, 1, BAR[1]));
        // Another picked on the quick wheel: no cast, and no bar shows.
        let pick = |scheme: &mut Scheme, slot: usize| {
            let picked = Context {
                picked: Some(slot),
                ..context()
            };
            let picked = outs(scheme, &picked, &[&[]]);
            assert!(!picked[0].stepped && picked[0].pressed.is_empty());
            assert_eq!(scheme.slot, Some(slot));
        };
        pick(&mut scheme, 2);
        // An item: once for the pull, not held on.
        let frames = run(&mut scheme, &context(), &[lt; 8]);
        assert!(pressed_any(&frames[..1], BAR[2]));
        assert!(!pressed_any(&frames[1..], BAR[2]) && !held_at(&frames, 7, BAR[2]));
        pick(&mut scheme, 1);
        // What it held is gone: the next.
        let mut less = context();
        less.kinds[1] = None;
        outs(&mut scheme, &less, &[&[]]);
        assert_eq!(scheme.slot, Some(2));
    }

    #[test]
    fn the_left_grip_and_trigger_open_the_quick_wheel_and_nothing_else() {
        let both: &[Control] = &[Control::LeftGrip, Control::LeftTrigger];
        let lt: &[Control] = &[Control::LeftTrigger];
        let mut scheme = Scheme::default();
        let open = outs(&mut scheme, &context(), &[&[Control::LeftGrip], both, both]);
        assert!(!open[0].quick && open[1].quick && open[2].quick);
        assert!(open.iter().all(|out| out.held.is_empty()), "{open:?}");
        // The grip let go first: closed, and the trigger casts nothing.
        let closed = outs(&mut scheme, &context(), &[lt, lt]);
        for out in &closed {
            assert!(!out.quick && out.left_spent, "{out:?}");
            assert!(out.held.is_empty() && out.pressed.is_empty(), "{out:?}");
        }
        // The slot chosen is the active one, used by the next pull.
        let picked = Context {
            picked: Some(3),
            ..context()
        };
        assert!(!outs(&mut scheme, &picked, &[&[]])[0].stepped, "no bar");
        let used = outs(&mut scheme, &context(), &[lt]);
        assert!(used[0].pressed.contains(&BAR[3]), "{used:?}");
        // An empty one cannot be.
        let empty = Context {
            picked: Some(0),
            ..context()
        };
        outs(&mut scheme, &empty, &[&[]]);
        assert_eq!(scheme.slot, Some(3));
    }

    #[test]
    fn an_older_file_gives_the_quick_wheel_its_buttons() {
        let older = "wheel = right_grip+right_trigger hold, left_grip+left_trigger hold\nright_slot = a tap\nstep_right_slot = right_grip+a press\n";
        let (map, notes) = Map::over_default(older);
        assert!(notes.is_empty(), "{notes:?}");
        let wheel: Vec<_> = map.of(Does::Act(Action::Wheel)).collect();
        assert_eq!(wheel.len(), 1);
        assert_eq!(wheel[0].control, Control::RightTrigger);
        assert_eq!(map.of(Does::QuickWheel).count(), 1);
        // The quick wheel elsewhere: the power wheel stays on both.
        let moved = format!("{older}quick_wheel = y long\n");
        let (map, _) = Map::over_default(&moved);
        assert_eq!(map.of(Does::Act(Action::Wheel)).count(), 2);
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
    fn x_tapped_does_nothing_and_tapped_twice_switches_the_leader() {
        let mut scheme = Scheme::default();
        let x: &[Control] = &[Control::X];
        let off: &[Control] = &[];
        let once = run(&mut scheme, &context(), &[x, off, off, off, off, off, off]);
        assert!(once.iter().all(|(p, h)| p.is_empty() && h.is_empty()));
        let twice = run(&mut scheme, &context(), &[x, off, x, off, off, off, off]);
        assert!(pressed_any(&twice, Action::Leader));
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
    fn a_uses_the_target_at_once_and_in_classic_only_confirms() {
        let a: &[&[Control]] = &[&[Control::A], &[]];
        let frames = run(&mut Scheme::default(), &context(), a);
        assert!(pressed_any(&frames[..1], Action::Use));
        let classic = Context {
            classic: true,
            ..context()
        };
        let played = outs(&mut Scheme::default(), &classic, a);
        assert!(played.iter().all(|out| out.pressed.is_empty()));
        assert!(played[1].pad.contains(&GamepadButton::South));
        // Moved off that button, it plays there too.
        let (map, _) = Map::over_default("use = x press");
        let frames = run(&mut Scheme::new(map), &classic, &[&[Control::X]]);
        assert!(pressed_any(&frames, Action::Use));
    }

    #[test]
    fn an_older_file_gets_the_new_defaults_once_and_keeps_what_was_changed() {
        let played = |text: &str| {
            let text = Map::renewed(text).expect("an older one");
            assert_eq!(Map::renewed(&text), None, "once");
            let map = Map::over_default(&text).0;
            [Action::Use, Action::Leader, Action::SwitchWeapons].map(|action| {
                let all: Vec<String> = map.of(Does::Act(action)).map(|b| written(&b)).collect();
                all.join(", ")
            })
        };
        let sets = "switch_weapons = y tap, right_grip+y press\n";
        let old = format!(
            "# mine\nuse = x press\nleader = a double\n{sets}step_left_slot = left_grip+x press\n"
        );
        let new = ["a press", "x double", "y tap"];
        assert_eq!(played(&old), new);
        assert!(Map::renewed(&old).unwrap().contains("# mine"));
        // Use on A by the player's own hand, and the right hand's old slot.
        let own = format!("use = a press\nleader = a double\n{sets}right_slot = x tap\n");
        assert_eq!(played(&own), new);
        // Another action on X, or on A: both stay where they are.
        for taken in ["stealth = x long", "jump = a hold"] {
            let kept = played(&format!("{old}{taken}\n"));
            assert_eq!(kept, ["x press", "a double", "y tap"], "{taken}");
        }
        assert_eq!(played("switch_weapons = b long\n")[2], "b long");
        // The target's action goes to the right hand, unless changed, or
        // something else is there.
        let next = |text: &str| {
            let map = Map::over_default(&Map::renewed(text).unwrap()).0;
            map.of(Does::NextAction)
                .map(|b| written(&b))
                .collect::<Vec<_>>()
        };
        let left = "next_action = left_grip+left_stick_right press\nprevious_action = left_grip+left_stick_left press\n";
        assert_eq!(next(left), ["right_grip+right_stick_right press"]);
        assert_eq!(next("next_action = extra_1 press\n"), ["extra_1 press"]);
        let taken = format!("{left}stealth = right_grip+right_stick_left press\n");
        assert_eq!(next(&taken), ["left_grip+left_stick_right press"]);
        assert_eq!(Map::renewed(DEFAULT_SCHEME), None);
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
        let frames = run(&mut scheme, &context(), &[&[Control::RightTrigger]]);
        assert!(held_at(&frames, 0, Action::Attack));
    }

    /// The target's action on the left grip and stick, as before.
    fn left_choice() -> Scheme {
        let text = "next_action = left_grip+left_stick_right press\nprevious_action = left_grip+left_stick_left press\n";
        Scheme::new(Map::over_default(text).0)
    }

    #[test]
    fn with_nothing_to_choose_the_left_grip_leaves_the_stick_walking() {
        let mut scheme = left_choice();
        let mut controls = VrControls::default();
        let mut step = |held: &[Control], choices: bool| {
            let mut values = [0.0; Control::COUNT];
            for control in held {
                values[control.index()] = 1.0;
            }
            controls.read(values);
            let context = Context {
                choices,
                ..context()
            };
            scheme.step(&controls, &context, 0.05)
        };
        // A two-handed weapon's grip, walking sideways: no target's choice.
        let out = step(&[Control::LeftGrip], false);
        assert!(!out.sticks_taken.left_across, "the stick walks across");
        let out = step(&[Control::LeftGrip, Control::LeftStickRight], false);
        assert!(!out.sticks_taken.left_across && out.cycle == 0);
        // A door comes into the target, the stick still across: it walks
        // on, it chooses nothing until pushed anew.
        let out = step(&[Control::LeftGrip, Control::LeftStickRight], true);
        assert!(!out.sticks_taken.left_across && out.cycle == 0);
        let out = step(&[Control::LeftGrip], true);
        assert!(out.sticks_taken.left_across, "let go: the door's choice");
        step(&[Control::LeftGrip], true);
        let out = step(&[Control::LeftGrip, Control::LeftStickRight], true);
        assert_eq!(out.cycle, 1);
    }

    #[test]
    fn the_left_grip_can_choose_the_targets_action_on_the_left_stick_across() {
        let mut scheme = left_choice();
        let mut controls = VrControls::default();
        let mut step = |held: &[Control]| {
            let mut values = [0.0; Control::COUNT];
            for control in held {
                values[control.index()] = 1.0;
            }
            controls.read(values);
            scheme.step(&controls, &context(), 0.05)
        };
        let out = step(&[Control::LeftGrip]);
        assert!(out.sticks_taken.left_across, "the stick walks not across");
        assert!(!out.sticks_taken.left_along && !out.sticks_taken.right_across);
        let out = step(&[Control::LeftGrip, Control::LeftStickRight]);
        assert_eq!(out.cycle, 1);
        assert_eq!(
            step(&[Control::LeftGrip, Control::LeftStickRight]).cycle,
            0,
            "once"
        );
        step(&[Control::LeftGrip]);
        assert_eq!(step(&[Control::LeftGrip, Control::LeftStickLeft]).cycle, -1);
        // Without the grip the stick only walks; A still uses the target.
        let out = step(&[Control::LeftStickRight]);
        assert!(!out.sticks_taken.left_across && out.cycle == 0);
        assert!(step(&[Control::A]).pressed.contains(&Action::Use));
        // The right grip and the right stick up: a jump.
        let out = step(&[Control::RightGrip, Control::RightStickUp]);
        assert_eq!(out.cycle, 0);
        assert!(out.held.contains(&Action::Jump));
        // Nor while the wheel is open (it has the right stick).
        let out = step(&[
            Control::RightGrip,
            Control::RightTrigger,
            Control::RightStickUp,
        ]);
        assert!(out.held.contains(&Action::Wheel));
        assert!(!out.held.contains(&Action::Jump), "{out:?}");
    }

    #[test]
    fn a_scheme_file_rebinds_an_action_and_says_what_it_cannot_read() {
        let text =
            "use = y press\njump = left_grip+b hold\nleader =\nfly = a tap\ncrouch = q hold\n";
        let (map, notes) = Map::over_default(text);
        assert_eq!(notes.len(), 2, "{notes:?}");
        assert!(notes[0].contains("\"fly\" is no action"));
        assert!(notes[1].contains("\"q\" is no control"));
        let of = |does| -> Vec<&Binding> { map.0.iter().filter(|b| b.does == does).collect() };
        let using = of(Does::Act(Action::Use));
        assert_eq!(using.len(), 1);
        assert_eq!(
            (using[0].control, using[0].gesture),
            (Control::Y, Gesture::Press)
        );
        assert_eq!(of(Does::Act(Action::Jump))[0].grip, Grip::Left);
        assert!(of(Does::Act(Action::Leader)).is_empty(), "unbound");
        // Crouch's line was not read: the default stays.
        assert_eq!(
            of(Does::Act(Action::Crouch))[0].control,
            Control::RightStickDown
        );
        // And it plays: Y uses the target at once, A no longer does.
        let mut scheme = Scheme::new(map);
        let frames = run(&mut scheme, &context(), &[&[Control::Y]]);
        assert!(pressed_any(&frames, Action::Use));
        let frames = run(&mut scheme, &context(), &[&[], &[Control::A]]);
        assert!(!pressed_any(&frames, Action::Use));
    }

    #[test]
    fn the_right_grip_and_the_right_stick_across_choose_the_targets_action() {
        let mut scheme = Scheme::default();
        let mut controls = VrControls::default();
        let mut choices = false;
        let mut step = |held: &[Control], choices: bool| {
            let mut values = [0.0; Control::COUNT];
            for control in held {
                values[control.index()] = 1.0;
            }
            controls.read(values);
            let context = Context {
                choices,
                ..context()
            };
            scheme.step(&controls, &context, 0.05)
        };
        // Nothing to choose: the stick turns, the grip held or not.
        let out = step(&[Control::RightGrip, Control::RightStickRight], choices);
        assert!(!out.sticks_taken.right_across && out.cycle == 0);
        step(&[], choices);
        choices = true;
        let mut step = |held: &[Control]| step(held, choices);
        let out = step(&[Control::RightGrip]);
        assert!(out.sticks_taken.right_across, "no turning meanwhile");
        assert!(!out.sticks_taken.left_across, "the left stick walks again");
        assert_eq!(
            step(&[Control::RightGrip, Control::RightStickRight]).cycle,
            1
        );
        step(&[Control::RightGrip]);
        assert_eq!(
            step(&[Control::RightGrip, Control::RightStickLeft]).cycle,
            -1
        );
        // The left grip and stick no longer do.
        step(&[]);
        assert_eq!(step(&[Control::LeftGrip, Control::LeftStickRight]).cycle, 0);
        // Without the grip the right stick turns.
        assert!(!step(&[Control::RightStickRight]).sticks_taken.right_across);
    }

    #[test]
    fn the_game_writes_a_scheme_that_reads_whole() {
        let (map, notes) = Map::read(DEFAULT_SCHEME);
        assert!(notes.is_empty(), "{notes:?}");
        // Every action but the right hand's weapon key is bound.
        for (name, does) in NAMES {
            assert_eq!(
                map.0.iter().any(|binding| binding.does == does),
                name != "right_hand",
                "{name}"
            );
        }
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
    fn the_active_slot_goes_round_the_quick_wheels() {
        let kinds = context().kinds;
        assert_eq!(next_slot(&kinds, None), Some(1));
        assert_eq!(next_slot(&kinds, Some(3)), Some(1));
        assert_eq!(next_slot(&[None; SLOTS], None), None);
        let mut fifth = kinds;
        fifth[4] = Some(SlotKind::Once);
        assert_eq!(next_slot(&fifth, Some(3)), Some(4));
        let labels = slot_labels(Some(3), &Map::default());
        assert_eq!(labels.0[&BAR[3]].as_ref().unwrap().words, b"LT");
        assert_eq!(labels.0[&BAR[1]], None);
    }

    /// Steps `scheme` through `frames` of 50 ms, each the controls held then,
    /// with `context`: each frame's whole output.
    fn outs(scheme: &mut Scheme, context: &Context, frames: &[&[Control]]) -> Vec<Out> {
        let mut controls = VrControls::default();
        frames
            .iter()
            .map(|held| {
                let mut values = [0.0; Control::COUNT];
                for control in held.iter() {
                    values[control.index()] = 1.0;
                }
                controls.read(values);
                scheme.step(&controls, context, 0.05)
            })
            .collect()
    }

    #[test]
    fn the_right_grip_steers_kotors_menu_by_the_portrait_with_the_pads_modifier() {
        let classic = Context {
            classic: true,
            ..context()
        };
        let mut scheme = Scheme::default();
        let left = outs(
            &mut scheme,
            &classic,
            &[&[Control::RightGrip, Control::RightStickLeft], &[]],
        );
        assert!(left[0].pad.contains(&GamepadButton::DPadLeft) && left[0].shift);
        // The stick does not turn meanwhile.
        assert!(left[0].sticks_taken.right_across);
        let pick = outs(
            &mut Scheme::default(),
            &classic,
            &[&[Control::RightGrip, Control::A], &[]],
        );
        assert!(pick[0].pad.contains(&GamepadButton::South) && pick[0].shift);
        // Outside Classic combat, none of it.
        let ja = outs(
            &mut Scheme::default(),
            &context(),
            &[&[Control::RightGrip, Control::RightStickLeft], &[]],
        );
        assert!(!ja[0].shift);
        // The D-pad alone keeps its target menu, unshifted.
        let menu = outs(
            &mut Scheme::default(),
            &classic,
            &[&[Control::LeftGrip, Control::LeftStickLeft], &[]],
        );
        assert!(menu[0].pad.contains(&GamepadButton::DPadLeft) && !menu[0].shift);
    }

    #[test]
    fn classic_combat_plays_kotors_pad_and_keeps_only_what_kotor_keeps() {
        let classic = Context {
            classic: true,
            ..context()
        };
        let mut scheme = Scheme::default();
        // The left stick click pauses (the pad's RB), at once.
        let paused = outs(&mut scheme, &classic, &[&[Control::LeftStickClick], &[]]);
        assert!(paused[0].pad.contains(&GamepadButton::RightTrigger));
        // The left trigger steps to the next target (the pad's RT), and
        // casts no left slot.
        let next = outs(&mut scheme, &classic, &[&[Control::LeftTrigger], &[]]);
        assert!(next[0].pad.contains(&GamepadButton::RightTrigger2));
        assert!(next[0].held.is_empty());
        // The right trigger is the pointer's: no attack.
        let pulled = outs(
            &mut Scheme::default(),
            &classic,
            &[&[Control::RightTrigger], &[]],
        );
        assert!(!pulled[0].held.contains(&Action::Attack));
        assert!(pulled[0].pad.is_empty());
        // A confirms (the pad's A), which uses an object too.
        let used = outs(&mut scheme, &classic, &[&[Control::A], &[]]);
        assert!(used[1].pad.contains(&GamepadButton::South));
        // B cancels (the pad's B), with the right grip it clears (X).
        let cancel = outs(&mut scheme, &classic, &[&[Control::B], &[]]);
        assert!(cancel[0].pad.contains(&GamepadButton::East));
        assert!(!cancel[0].held.contains(&Action::DuelAltAttack));
        let clear = outs(
            &mut scheme,
            &classic,
            &[
                &[Control::RightGrip],
                &[Control::RightGrip, Control::B],
                &[],
            ],
        );
        assert!(clear[1].pad.contains(&GamepadButton::West));
        // The left grip and the left stick move in the target menu, and the
        // stick does not walk that way meanwhile.
        let menu = outs(
            &mut scheme,
            &classic,
            &[
                &[Control::LeftGrip],
                &[Control::LeftGrip, Control::LeftStickLeft],
            ],
        );
        assert!(menu[1].pad.contains(&GamepadButton::DPadLeft));
        assert!(menu[1].sticks_taken.left_across);
    }

    #[test]
    fn jedi_academy_combat_plays_no_pad_buttons() {
        let mut scheme = Scheme::default();
        let frames = outs(
            &mut scheme,
            &context(),
            &[
                &[Control::LeftStickClick],
                &[Control::LeftTrigger],
                &[Control::B],
                &[],
            ],
        );
        assert!(frames.iter().all(|out| out.pad.is_empty()));
        assert!(frames[1].held.iter().any(|action| BAR.contains(action)));
        assert!(frames[2].held.contains(&Action::DuelAltAttack));
    }

    #[test]
    fn every_classic_action_has_a_default_binding() {
        let map = Map::default();
        for (name, does) in NAMES {
            if matches!(does, Does::Pad(_)) {
                assert!(map.of(does).next().is_some(), "{name}");
            }
        }
    }
}
