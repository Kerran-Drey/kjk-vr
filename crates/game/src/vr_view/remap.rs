//! The Controls page (`options_vr_controls`): the control scheme
//! (`scheme`, `vr_controllers/scheme.ini`) changed from the game's menu.
//!
//! Each of the scheme's actions has a row (`ui::screens::options::
//! LineKind::Bind`, key `scheme.<action>`) showing its first binding
//! ("LG+LS< press"). Activating the row listens (`Listening`): once every
//! control is let go, the next one pressed becomes the action's binding,
//! with the grip held as it is pressed (a grip alone binds nothing: it is
//! the layer), and the gesture the action had (`press` if it had none).
//! Left and Right, or the row's arrows, step the first binding's gesture.
//! The page's Default puts the game's own scheme back. Each change rewrites
//! the action's line in scheme.ini, the file's other lines and comments
//! kept, and plays at once (`SchemeFile`). An action's other bindings, and
//! anything more, are scheme.ini's to change by hand.
//!
//! While the page listens, the controllers press nothing in the menu (no A,
//! B or trigger click: `layer_buttons`, `point_and_click`), so the press
//! that binds does not also close the page. It stops listening after
//! `LISTEN_S` with nothing pressed.

use bevy::prelude::*;
use vr::Control;

use super::scheme::{self, Binding, Does, Gesture, Grip, Map};

/// The options' prefix for the scheme's rows (`scheme.<action>`).
const PREFIX: &str = "scheme.";
/// The Controls page.
const PAGE: &str = "options_vr_controls";
/// How long the page listens for a control (seconds).
const LISTEN_S: f32 = 8.0;

/// The scheme as it plays (the game's own with scheme.ini over it), and a
/// count of its changes, by which `play_scheme` takes it up.
#[derive(Resource)]
pub(super) struct SchemeFile {
    pub map: Map,
    pub changes: u32,
}

impl SchemeFile {
    pub(super) fn loaded() -> SchemeFile {
        SchemeFile {
            map: super::load_scheme(),
            changes: 1,
        }
    }
}

/// The action the page listens for a control for, the seconds it has
/// listened, and whether every control was let go since it began.
#[derive(Resource, Default)]
pub(super) struct Listening {
    pub action: Option<Does>,
    waited_s: f32,
    let_go: bool,
}

impl Listening {
    pub(super) fn on(&self) -> bool {
        self.action.is_some()
    }
}

/// The next gesture, round (`on`), or back.
fn stepped(gesture: Gesture, on: bool) -> Gesture {
    const ALL: [Gesture; 5] = [
        Gesture::Hold,
        Gesture::Press,
        Gesture::Tap,
        Gesture::Long,
        Gesture::Double,
    ];
    let at = ALL.iter().position(|g| *g == gesture).unwrap_or(0);
    let next = if on {
        (at + 1) % ALL.len()
    } else {
        (at + ALL.len() - 1) % ALL.len()
    };
    ALL[next]
}

/// The binding for `control` pressed with the grips as they are, played
/// `gesture`.
fn binding_for(
    does: Does,
    control: Control,
    left_grip: bool,
    right_grip: bool,
    gesture: Gesture,
) -> Binding {
    let grip = if left_grip && control != Control::LeftGrip {
        Grip::Left
    } else if right_grip && control != Control::RightGrip {
        Grip::Right
    } else {
        Grip::None
    };
    Binding {
        does,
        grip,
        control,
        gesture,
    }
}

/// The control newly pressed this frame, if one (a grip held alone is the
/// layer, not a control to bind).
fn pressed(controls: &vr::VrControls) -> Option<Control> {
    Control::ALL
        .into_iter()
        .filter(|control| !matches!(control, Control::LeftGrip | Control::RightGrip))
        .find(|control| controls.pressed(*control))
}

/// scheme.ini's text with `does`'s line set to `bindings` (the line
/// replaced where it stands, else added at the end), its other lines kept.
pub(super) fn with_line(text: &str, does: Does, bindings: &[Binding]) -> String {
    let name = scheme::name_of(does);
    let line = format!(
        "{name} = {}",
        bindings
            .iter()
            .map(scheme::written)
            .collect::<Vec<_>>()
            .join(", ")
    );
    let mut out = Vec::new();
    let mut done = false;
    for old in text.lines() {
        let live = old.split('#').next().unwrap_or("");
        let named = live
            .split_once('=')
            .is_some_and(|(key, _)| key.trim().eq_ignore_ascii_case(name));
        if named && !done {
            out.push(line.clone());
            done = true;
        } else if !named {
            out.push(old.to_string());
        }
    }
    if !done {
        out.push(line);
    }
    let mut text = out.join("\n");
    text.push('\n');
    text
}

/// The scheme changed: kept, written to scheme.ini, and played.
fn changed(file: &mut SchemeFile, does: Does, bindings: Vec<Binding>) {
    file.map.0.retain(|binding| binding.does != does);
    file.map.0.extend(bindings.iter().copied());
    file.changes += 1;
    let path = super::scheme_path();
    let text =
        std::fs::read_to_string(&path).unwrap_or_else(|_| scheme::DEFAULT_SCHEME.to_string());
    match std::fs::write(&path, with_line(&text, does, &bindings)) {
        Ok(()) => info!(
            "vr: control scheme: {} = {} (the Controls page; {})",
            scheme::name_of(does),
            bindings
                .iter()
                .map(scheme::written)
                .collect::<Vec<_>>()
                .join(", "),
            path.display()
        ),
        Err(error) => warn!(
            "vr: control scheme: {} not written: {error}",
            path.display()
        ),
    }
}

/// The Controls page's intents, the listening, and the rows' words.
pub(super) fn remap(
    mut intents: ResMut<crate::ui_view::UiIntents>,
    mut file: ResMut<SchemeFile>,
    mut listening: ResMut<Listening>,
    controls: Res<vr::VrControls>,
    time: Res<Time<Real>>,
    open: Option<Res<crate::ui_view::UiOpen>>,
    ui: Option<ResMut<crate::ui_view::Ui>>,
) {
    // The menu closed (Escape on the keyboard) while listening: done.
    if listening.on() && !open.is_some_and(|open| open.0) {
        *listening = Listening::default();
    }
    for intent in &intents.0 {
        if let ui::intent::Intent::Setting(key, value) = intent
            && key == "reset"
            && value == PAGE
        {
            let path = super::scheme_path();
            match std::fs::write(&path, scheme::DEFAULT_SCHEME) {
                Ok(()) => info!(
                    "vr: control scheme: the game's own again ({})",
                    path.display()
                ),
                Err(error) => warn!(
                    "vr: control scheme: {} not written: {error}",
                    path.display()
                ),
            }
            file.map = Map::default();
            file.changes += 1;
            *listening = Listening::default();
        }
    }
    intents.0.retain(|intent| {
        let ui::intent::Intent::Setting(key, value) = intent else {
            return true;
        };
        let Some(does) = key.strip_prefix(PREFIX).and_then(scheme::named) else {
            return true;
        };
        match value.as_str() {
            ui::screens::options::BIND_LISTEN => {
                *listening = Listening {
                    action: Some(does),
                    waited_s: 0.0,
                    let_go: false,
                };
            }
            step @ (ui::screens::options::BIND_GESTURE_ON
            | ui::screens::options::BIND_GESTURE_BACK) => {
                let on = step == ui::screens::options::BIND_GESTURE_ON;
                let mut bindings: Vec<Binding> = file.map.of(does).collect();
                if let Some(first) = bindings.first_mut() {
                    first.gesture = stepped(first.gesture, on);
                    changed(&mut file, does, bindings);
                }
            }
            _ => {}
        }
        false
    });
    if let Some(does) = listening.action {
        listening.waited_s += time.delta_secs();
        let any_held = Control::ALL
            .into_iter()
            .filter(|control| !matches!(control, Control::LeftGrip | Control::RightGrip))
            .any(|control| controls.held(control));
        if !listening.let_go {
            listening.let_go = !any_held;
        } else if let Some(control) = pressed(&controls) {
            let gesture = file
                .map
                .of(does)
                .next()
                .map_or(Gesture::Press, |binding| binding.gesture);
            let binding = binding_for(
                does,
                control,
                controls.held(Control::LeftGrip),
                controls.held(Control::RightGrip),
                gesture,
            );
            changed(&mut file, does, vec![binding]);
            *listening = Listening::default();
        }
        if listening.waited_s > LISTEN_S {
            info!(
                "vr: control scheme: nothing pressed; {} kept",
                scheme::name_of(does)
            );
            *listening = Listening::default();
        }
    }
    let Some(mut ui) = ui else {
        return;
    };
    for (name, does) in scheme::NAMES {
        let key = format!("{PREFIX}{name}");
        let shown = if listening.action == Some(does) {
            "Press a control".to_string()
        } else {
            let bindings: Vec<Binding> = file.map.of(does).collect();
            match bindings.as_slice() {
                [] => "None".to_string(),
                [one] => scheme::compact(one),
                [first, rest @ ..] => format!("{} +{}", scheme::compact(first), rest.len()),
            }
        };
        if ui.vm.settings.get(&key) != Some(&shown) {
            ui.vm.settings.insert(key.clone(), shown);
        }
        #[allow(clippy::map_entry)]
        if !ui.vm.setting_help.contains_key(&key) {
            ui.vm.setting_help.insert(
                key,
                format!(
                    "{}. Choose the row, then press the intended button to assign the control (you can also assign button combinations, such as holding a grip while pressing a button). Left and right change how the assigned button fires: hold (while held), press (at once), tap, long (held half a second), double (two quick taps). Default puts the game's own controls back. You can also edit your controls in vr_controllers/scheme.ini.",
                    scheme::title_of(does)
                ),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Action;

    #[test]
    fn a_line_is_replaced_where_it_stands_and_the_rest_kept() {
        let text = "# mine\njump = right_stick_up hold # up\nuse = x press\n";
        let binding = Binding {
            does: Does::Act(Action::Jump),
            grip: Grip::Left,
            control: Control::A,
            gesture: Gesture::Press,
        };
        let out = with_line(text, Does::Act(Action::Jump), &[binding]);
        assert_eq!(out, "# mine\njump = left_grip+a press\nuse = x press\n");
        let out = with_line("# none\n", Does::Act(Action::Jump), &[]);
        assert_eq!(out, "# none\njump = \n");
        // What it wrote reads back.
        let (map, notes) = Map::over_default(&with_line(text, Does::Act(Action::Jump), &[binding]));
        assert!(notes.is_empty(), "{notes:?}");
        assert_eq!(
            map.of(Does::Act(Action::Jump)).collect::<Vec<_>>(),
            vec![binding]
        );
    }

    #[test]
    fn every_binding_of_the_games_scheme_writes_back_as_itself_and_shows_short() {
        let map = Map::default();
        for binding in &map.0 {
            let line = with_line("", binding.does, &[*binding]);
            let (read, notes) = Map::over_default(&line);
            assert!(notes.is_empty(), "{line}: {notes:?}");
            assert_eq!(
                read.of(binding.does).collect::<Vec<_>>(),
                vec![*binding],
                "{line}"
            );
            assert!(
                scheme::compact(binding).len() <= 12,
                "{}",
                scheme::compact(binding)
            );
        }
        let b = Binding {
            does: Does::NextAction,
            grip: Grip::Left,
            control: Control::LeftStickLeft,
            gesture: Gesture::Double,
        };
        assert_eq!(scheme::compact(&b), "LG+LS< 2x");
        assert_eq!(scheme::title_of(Does::NextAction), "Next action");
        assert_eq!(scheme::named("next_action"), Some(Does::NextAction));
    }

    #[test]
    fn a_pressed_control_binds_with_the_grip_held_and_gestures_step_round() {
        let does = Does::NextAction;
        let b = binding_for(does, Control::RightStickRight, false, true, Gesture::Press);
        assert_eq!((b.grip, b.control), (Grip::Right, Control::RightStickRight));
        let b = binding_for(does, Control::X, false, false, Gesture::Tap);
        assert_eq!(b.grip, Grip::None);
        assert_eq!(stepped(Gesture::Double, true), Gesture::Hold);
        assert_eq!(stepped(Gesture::Hold, false), Gesture::Double);
        assert_eq!(stepped(Gesture::Press, true), Gesture::Tap);
    }
}
