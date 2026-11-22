//! The VR settings a player tunes, in `vr.ini` in the folder the game runs
//! from: written with the defaults (and what each does) when missing, and
//! read again whenever it is saved, while the game runs.
//!
//! The file is `key = value` lines; `#` or `;` starts a comment, a
//! `[section]` line is ignored. A key the file does not name keeps its
//! default, and is added to the file (with what it does) when the game
//! reads it, so a file from an older build learns the newer keys; a value
//! out of its range is brought into it; an unknown key or a value that is
//! no number is logged and skipped.
//!
//! The controllers' buttons are keys too (`bind_<control>`), each set to
//! the action it plays (`BINDINGS`): most play a pad button, which the
//! game's pad layout takes (`pad::PAD`), `first_person` is the game's own
//! first-person key (`Action::View`, F1 on the keyboard).

use std::path::PathBuf;
use std::time::SystemTime;

use bevy::input::gamepad::GamepadButton;
use bevy::prelude::*;
use vr::Control;

/// The file's name, in the folder the game runs from.
pub const FILE: &str = "vr.ini";

/// How often the file is looked at for a change (seconds).
const LOOK_EVERY: f32 = 1.0;

/// The settings (see `DEFAULTS` for what each does).
#[derive(Resource, Debug, Clone, Copy, PartialEq)]
pub struct VrSettings {
    pub hud_edge: f32,
    pub hud_shift: f32,
    pub hud_scale: f32,
    pub talk_scale: f32,
    pub talk_right: f32,
    pub talk_down: f32,
    pub talk_alpha: f32,
    pub talk_column: f32,
    pub bark_height: f32,
    pub panel_distance: f32,
    pub panel_width: f32,
    pub snap_degrees: f32,
    pub aim_laser: f32,
    pub gun_pitch: f32,
    pub saber_angle: f32,
    /// What each of Touch's controls plays (`Control::index`).
    pub bindings: [Binding; Control::COUNT],
}

/// What a controller button plays: a pad button, the first-person key, or
/// nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Binding {
    Pad(GamepadButton),
    FirstPerson,
    Nothing,
}

/// The actions a controller button may play, by their names in the file.
pub const BINDINGS: [(&str, Binding); 16] = {
    use GamepadButton::*;
    [
        ("jump", Binding::Pad(South)),
        ("crouch", Binding::Pad(East)),
        ("use", Binding::Pad(West)),
        ("leader", Binding::Pad(North)),
        ("menu", Binding::Pad(Start)),
        ("inventory", Binding::Pad(Select)),
        ("stealth", Binding::Pad(LeftThumb)),
        ("saber_style", Binding::Pad(RightThumb)),
        ("attack", Binding::Pad(RightTrigger2)),
        ("alt_attack", Binding::Pad(LeftTrigger2)),
        ("block", Binding::Pad(LeftTrigger)),
        ("power_wheel", Binding::Pad(RightTrigger)),
        ("next_feat", Binding::Pad(DPadUp)),
        ("holster", Binding::Pad(DPadDown)),
        ("first_person", Binding::FirstPerson),
        ("none", Binding::Nothing),
    ]
};

/// What each control plays by default (`Control::ALL`'s order).
const DEFAULT_BINDINGS: [&str; Control::COUNT] = [
    "first_person", // a
    "crouch",       // b
    "use",          // x
    "leader",       // y
    "menu",         // menu
    "stealth",      // left_stick_click
    "saber_style",  // right_stick_click
    "alt_attack",   // left_trigger
    "attack",       // right_trigger
    "block",        // left_grip
    "power_wheel",  // right_grip
    "jump",         // right_stick_up
    "none",         // right_stick_down
];

impl Binding {
    fn named(name: &str) -> Option<Binding> {
        BINDINGS
            .iter()
            .find(|(named, _)| named.eq_ignore_ascii_case(name))
            .map(|(_, binding)| *binding)
    }

    /// The pad button it plays, if any.
    pub fn pad(self) -> Option<GamepadButton> {
        match self {
            Binding::Pad(button) => Some(button),
            _ => None,
        }
    }
}

/// A control's key in the file.
fn bind_key(control: Control) -> String {
    format!("bind_{}", control.name())
}

impl Default for VrSettings {
    fn default() -> Self {
        let mut settings = VrSettings {
            hud_edge: 0.0,
            hud_shift: 0.0,
            hud_scale: 0.0,
            talk_scale: 0.0,
            talk_right: 0.0,
            talk_down: 0.0,
            talk_alpha: 0.0,
            talk_column: 0.0,
            bark_height: 0.0,
            panel_distance: 0.0,
            panel_width: 0.0,
            snap_degrees: 0.0,
            aim_laser: 0.0,
            gun_pitch: 0.0,
            saber_angle: 0.0,
            bindings: DEFAULT_BINDINGS.map(|name| Binding::named(name).unwrap_or(Binding::Nothing)),
        };
        for key in KEYS {
            *(key.field)(&mut settings) = key.default;
        }
        settings
    }
}

/// A setting: its key, what it does, its default and range, and its field.
struct Key {
    name: &'static str,
    about: &'static str,
    default: f32,
    range: (f32, f32),
    field: fn(&mut VrSettings) -> &mut f32,
}

const KEYS: [Key; 15] = [
    Key {
        name: "panel_distance",
        about: "How far before your head the menu panel hangs (metres).",
        default: 1.3,
        range: (0.5, 5.0),
        field: |s| &mut s.panel_distance,
    },
    Key {
        name: "panel_width",
        about: "How wide the menu panel is (metres).",
        default: 1.5,
        range: (0.3, 6.0),
        field: |s| &mut s.panel_width,
    },
    Key {
        name: "snap_degrees",
        about: "How far one flick of the right stick turns you (degrees).",
        default: 45.0,
        range: (5.0, 180.0),
        field: |s| &mut s.snap_degrees,
    },
    Key {
        name: "hud_edge",
        about: "In play the HUD is cut in three columns: how wide the left and right ones are (share of the panel's width).",
        default: 0.34,
        range: (0.05, 0.49),
        field: |s| &mut s.hud_edge,
    },
    Key {
        name: "hud_shift",
        about: "How far the left and right HUD columns are pushed out (share of the panel's width).",
        default: 0.24,
        range: (0.0, 1.5),
        field: |s| &mut s.hud_shift,
    },
    Key {
        name: "hud_scale",
        about: "How large the HUD is drawn (1 = the panel's size).",
        default: 1.2,
        range: (0.3, 3.0),
        field: |s| &mut s.hud_scale,
    },
    Key {
        name: "talk_column",
        about: "How wide a conversation's text column is, in the game's conversation pixels (narrower is squarer and wraps sooner; a 16:9 window's own layout runs the replies about 1600 across and the spoken line at most 680).",
        default: 440.0,
        range: (200.0, 1600.0),
        field: |s| &mut s.talk_column,
    },
    Key {
        name: "talk_scale",
        about: "How large the conversation box is drawn (1 = its size in the window).",
        default: 0.9,
        range: (0.2, 3.0),
        field: |s| &mut s.talk_scale,
    },
    Key {
        name: "talk_right",
        about: "Where the conversation box's right edge stands, right of the panel's middle (share of the panel's width).",
        default: 0.45,
        range: (-1.5, 1.5),
        field: |s| &mut s.talk_right,
    },
    Key {
        name: "talk_down",
        about: "How far below the panel's middle the conversation box's middle is (share of the panel's height).",
        default: 0.05,
        range: (-1.0, 1.0),
        field: |s| &mut s.talk_down,
    },
    Key {
        name: "talk_alpha",
        about: "How solid the conversation box's black is (1 = solid, 0.5 = half see-through); its words stay as bright.",
        default: 0.5,
        range: (0.05, 1.0),
        field: |s| &mut s.talk_alpha,
    },
    Key {
        name: "bark_height",
        about: "Where a bark's speech bubble stands, down from the top of the view (share of the panel's height); it stays in the HUD's middle column.",
        default: 0.3,
        range: (0.05, 0.95),
        field: |s| &mut s.bark_height,
    },
    Key {
        name: "aim_laser",
        about: "With a blaster out, a laser shows where it aims (1 = on, 0 = off).",
        default: 1.0,
        range: (0.0, 1.0),
        field: |s| &mut s.aim_laser,
    },
    Key {
        name: "gun_pitch",
        about: "How far a gun in your hand tips its barrel up from where the controller points (degrees; negative tips it down). Shots go where the barrel points.",
        default: 0.0,
        range: (-90.0, 90.0),
        field: |s| &mut s.gun_pitch,
    },
    Key {
        name: "saber_angle",
        about: "How far a lightsaber's or a melee weapon's blade stands up from where the controller points (degrees: 90 = straight up with the controller held level, 0 = straight ahead like a gun's barrel, 60 = up and leaning forward; -90 if it comes out pointing down).",
        default: 90.0,
        range: (-180.0, 180.0),
        field: |s| &mut s.saber_angle,
    },
];

/// The file as written when missing: every setting at its default, with
/// what it does.
pub fn defaults_file() -> String {
    let mut text = String::from(
        "# kjk VR settings. Saved changes apply at once, while the game runs.\n\
         # Delete a line to go back to its default; delete the file to get it back whole.\n",
    );
    for (_, line) in key_lines() {
        text.push_str(&line);
    }
    text
}

/// Each key's name and its lines in the file (what it does, then the key at
/// its default).
fn key_lines() -> Vec<(String, String)> {
    let mut lines: Vec<(String, String)> = KEYS
        .iter()
        .map(|key| {
            let line = format!("\n# {}\n{} = {}\n", key.about, key.name, key.default);
            (key.name.to_string(), line)
        })
        .collect();
    let actions: Vec<&str> = BINDINGS.iter().map(|(name, _)| *name).collect();
    for (control, default) in Control::ALL.into_iter().zip(DEFAULT_BINDINGS) {
        let name = bind_key(control);
        let about = format!(
            "What the controllers' {} does: one of {}.",
            control.name().replace('_', " "),
            actions.join(", ")
        );
        let line = format!("\n# {about}\n{name} = {default}\n");
        lines.push((name, line));
    }
    lines
}

/// The lines to add to `text` for the keys it does not name.
pub fn missing(text: &str) -> String {
    let named: Vec<&str> = text
        .lines()
        .filter_map(|line| {
            let line = line.split(['#', ';']).next()?.trim();
            Some(line.split_once('=')?.0.trim())
        })
        .collect();
    key_lines()
        .into_iter()
        .filter(|(name, _)| !named.contains(&name.as_str()))
        .map(|(_, line)| line)
        .collect()
}

/// `text` read over the defaults: each setting it names, in its range;
/// the lines it could not read, to log.
pub fn read(text: &str) -> (VrSettings, Vec<String>) {
    let mut settings = VrSettings::default();
    let mut unread = Vec::new();
    for line in text.lines() {
        let line = line.split(['#', ';']).next().unwrap_or("").trim();
        if line.is_empty() || line.starts_with('[') {
            continue;
        }
        let Some((name, value)) = line.split_once('=') else {
            unread.push(line.to_string());
            continue;
        };
        let (name, value) = (name.trim(), value.trim());
        if let Some(control) = Control::ALL.into_iter().find(|c| bind_key(*c) == name) {
            match Binding::named(value) {
                Some(binding) => settings.bindings[control.index()] = binding,
                None => unread.push(line.to_string()),
            }
            continue;
        }
        match (
            KEYS.iter().find(|key| key.name == name),
            value.parse::<f32>(),
        ) {
            (Some(key), Ok(value)) if value.is_finite() => {
                *(key.field)(&mut settings) = value.clamp(key.range.0, key.range.1);
            }
            _ => unread.push(line.to_string()),
        }
    }
    (settings, unread)
}

/// Where the file is looked for, and when it was last read.
#[derive(Resource)]
struct Watched {
    path: PathBuf,
    read_at: Option<SystemTime>,
    since: f32,
}

pub struct VrSettingsPlugin;

impl Plugin for VrSettingsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<VrSettings>()
            .insert_resource(Watched {
                path: PathBuf::from(FILE),
                read_at: None,
                // Looked at on the first frame.
                since: LOOK_EVERY,
            })
            .add_systems(PreUpdate, (watch, tune).chain());
    }
}

/// The file read again when it changed (written first when missing).
fn watch(time: Res<Time>, mut watched: ResMut<Watched>, mut settings: ResMut<VrSettings>) {
    watched.since += time.delta_secs();
    if watched.since < LOOK_EVERY {
        return;
    }
    watched.since = 0.0;
    let modified = std::fs::metadata(&watched.path).and_then(|meta| meta.modified());
    let modified = match modified {
        Ok(modified) => modified,
        Err(_) => {
            if watched.read_at.is_none() {
                match std::fs::write(&watched.path, defaults_file()) {
                    Ok(()) => {
                        info!(target: "vr", path = ?watched.path, "settings written with the defaults")
                    }
                    Err(error) => {
                        warn!(target: "vr", path = ?watched.path, %error, "settings not written")
                    }
                }
                watched.read_at = Some(SystemTime::UNIX_EPOCH);
            }
            return;
        }
    };
    if watched.read_at == Some(modified) {
        return;
    }
    watched.read_at = Some(modified);
    let Ok(text) = std::fs::read_to_string(&watched.path) else {
        return;
    };
    // The keys an older file does not name, added with their defaults.
    let added = missing(&text);
    if !added.is_empty() {
        let appended = std::fs::OpenOptions::new()
            .append(true)
            .open(&watched.path)
            .and_then(|mut file| std::io::Write::write_all(&mut file, added.as_bytes()));
        match appended {
            Ok(()) => info!(target: "vr", path = ?watched.path, "settings: the new keys added"),
            Err(error) => {
                warn!(target: "vr", path = ?watched.path, %error, "settings: new keys not added")
            }
        }
    }
    let (read, unread) = read(&text);
    for line in unread {
        warn!(target: "vr", %line, "a settings line not read");
    }
    if *settings != read {
        *settings = read;
        info!(target: "vr", ?read, "settings read");
    }
}

/// The settings the `vr` crate takes, kept up with the file.
fn tune(
    settings: Res<VrSettings>,
    mut tuning: ResMut<vr::VrTuning>,
    mut bindings: ResMut<vr::VrBindings>,
) {
    if !settings.is_changed() {
        return;
    }
    let pad = vr::VrBindings(settings.bindings.map(Binding::pad));
    if *bindings != pad {
        *bindings = pad;
    }
    let wanted = vr::VrTuning {
        panel_distance: settings.panel_distance,
        panel_width: settings.panel_width,
        snap_degrees: settings.snap_degrees,
    };
    if *tuning != wanted {
        *tuning = wanted;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_defaults_file_reads_back_as_the_defaults() {
        let (settings, unread) = read(&defaults_file());
        assert_eq!(settings, VrSettings::default());
        assert!(unread.is_empty(), "{unread:?}");
    }

    #[test]
    fn the_default_buttons_are_the_vr_crates() {
        let pad = VrSettings::default().bindings.map(Binding::pad);
        assert_eq!(vr::VrBindings(pad), vr::VrBindings::default());
    }

    #[test]
    fn a_button_is_bound_by_name() {
        let (settings, unread) = read("bind_a = jump\nbind_right_stick_up = none\nbind_b = fly\n");
        let jump = Binding::Pad(GamepadButton::South);
        assert_eq!(settings.bindings[Control::A.index()], jump);
        assert_eq!(
            settings.bindings[Control::RightStickUp.index()],
            Binding::Nothing
        );
        assert_eq!(unread, ["bind_b = fly"]);
    }

    #[test]
    fn an_older_file_gets_the_keys_it_lacks() {
        let older = "panel_distance = 1.5\n# saber_angle = 3\n";
        let added = missing(older);
        assert!(!added.contains("panel_distance ="), "{added}");
        assert!(added.contains("\nsaber_angle = 90\n"), "{added}");
        assert!(added.contains("\nbind_right_stick_up = jump\n"), "{added}");
        // Together they read as the older file did.
        let whole = format!("{older}{added}");
        assert_eq!(read(&whole).0, read(older).0);
        assert!(missing(&whole).is_empty());
        assert!(missing(&defaults_file()).is_empty());
    }

    #[test]
    fn a_file_names_some_keys_and_keeps_the_rest() {
        let (settings, unread) = read(
            "[vr]\n hud_shift = 0.4 # wider\n; a comment\ntalk_alpha=2\nnonsense = 1\nhud_scale = big\n",
        );
        assert_eq!(settings.hud_shift, 0.4);
        // Brought into its range.
        assert_eq!(settings.talk_alpha, 1.0);
        assert_eq!(settings.hud_edge, VrSettings::default().hud_edge);
        assert_eq!(unread, ["nonsense = 1", "hud_scale = big"]);
    }
}
