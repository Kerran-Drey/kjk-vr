//! Which controller input plays each of the game's controls, for every
//! kind of controller we know: a profile each (an OpenXR interaction
//! profile and its bindings). The runtime picks the one for the player's
//! controllers (Touch for every Quest, Index, Vive wands, Windows Mixed
//! Reality, HP Reverb G2, Pico 4, else the simple controller).
//!
//! The profiles are text files, `vr_controllers/<name>.ini` in the folder
//! the game runs in (`FOLDER`), which the game writes from its own copies
//! (`crates/vr/controllers`) where one is missing. A player may edit one,
//! or add one for another profile; a file that cannot be read, or that the
//! runtime refuses, gives way to the game's own copy (`controls` suggests
//! it then).

use std::path::Path;

/// The profiles' folder, beside vr.ini.
pub const FOLDER: &str = "vr_controllers";

/// The control scheme's file in the folder (the game reads it, not a
/// controller profile).
pub const SCHEME_FILE: &str = "scheme.ini";

/// The game's own profiles: their file names and texts.
pub const DEFAULTS: [(&str, &str); 7] = [
    ("touch.ini", include_str!("../controllers/touch.ini")),
    ("index.ini", include_str!("../controllers/index.ini")),
    ("pico4.ini", include_str!("../controllers/pico4.ini")),
    (
        "reverb_g2.ini",
        include_str!("../controllers/reverb_g2.ini"),
    ),
    ("wmr.ini", include_str!("../controllers/wmr.ini")),
    ("vive.ini", include_str!("../controllers/vive.ini")),
    ("simple.ini", include_str!("../controllers/simple.ini")),
];

/// Every name a profile binds: the controls (`Control::name`), then the
/// sticks', poses' and rumbles' actions (`controls`' action names).
pub const SLOTS: [&str; 19] = [
    "a",
    "b",
    "x",
    "y",
    "menu",
    "left_stick_click",
    "right_stick_click",
    "left_trigger",
    "right_trigger",
    "left_grip",
    "right_grip",
    "walk",
    "turn",
    "right_aim_pose",
    "left_aim_pose",
    "right_grip_pose",
    "left_grip_pose",
    "right_haptic",
    "left_haptic",
];

/// One profile: its OpenXR interaction profile and, by slot (`SLOTS`),
/// the inputs bound (none: unbound).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Profile {
    pub profile: String,
    pub bindings: Vec<(&'static str, Vec<String>)>,
    /// Where it came from: a file's path, or the game's own.
    pub from: String,
}

impl Profile {
    /// The inputs bound to `slot`.
    pub fn inputs(&self, slot: &str) -> &[String] {
        self.bindings
            .iter()
            .find(|(name, _)| *name == slot)
            .map_or(&[], |(_, inputs)| inputs.as_slice())
    }
}

/// A profile's text read: `profile = <path>` and `slot = input, input`
/// lines, `#` comments; what is wrong with it, else.
pub fn parse(text: &str, from: &str) -> Result<Profile, String> {
    let mut profile = None;
    let mut bindings: Vec<(&'static str, Vec<String>)> = Vec::new();
    for (n, line) in text.lines().enumerate() {
        let line = line.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            return Err(format!("line {}: no `=` in \"{line}\"", n + 1));
        };
        let (key, value) = (key.trim().to_ascii_lowercase(), value.trim());
        if key == "profile" {
            if !value.starts_with("/interaction_profiles/") {
                return Err(format!(
                    "line {}: the profile \"{value}\" is no /interaction_profiles/ path",
                    n + 1
                ));
            }
            profile = Some(value.to_string());
            continue;
        }
        let Some(slot) = SLOTS.iter().find(|slot| **slot == key) else {
            return Err(format!(
                "line {}: \"{key}\" is no control (they are: {})",
                n + 1,
                SLOTS.join(", ")
            ));
        };
        let inputs: Vec<String> = value
            .split(',')
            .map(str::trim)
            .filter(|input| !input.is_empty())
            .map(str::to_string)
            .collect();
        if let Some(bad) = inputs.iter().find(|input| !input.starts_with("/user/")) {
            return Err(format!(
                "line {}: \"{bad}\" is no input path (they start /user/)",
                n + 1
            ));
        }
        match bindings.iter_mut().find(|(name, _)| name == slot) {
            Some((_, was)) => was.extend(inputs),
            None => bindings.push((slot, inputs)),
        }
    }
    let profile =
        profile.ok_or_else(|| "no `profile = /interaction_profiles/...` line".to_string())?;
    Ok(Profile {
        profile,
        bindings,
        from: from.to_string(),
    })
}

/// The game's own profiles.
pub fn defaults() -> Vec<Profile> {
    DEFAULTS
        .iter()
        .filter_map(|(name, text)| parse(text, &format!("kjk's {name}")).ok())
        .collect()
}

/// The game's own profile for `profile`, if it has one.
pub fn default_for(profile: &str) -> Option<Profile> {
    defaults().into_iter().find(|own| own.profile == profile)
}

/// The profiles to suggest: the files in `folder` (written from the
/// game's own where one is missing), each that reads well; the game's own
/// for every profile no file gave. With what went wrong on the way, to log.
pub fn load(folder: &Path) -> (Vec<Profile>, Vec<String>) {
    let mut notes = Vec::new();
    if let Err(error) = std::fs::create_dir_all(folder) {
        notes.push(format!("{} could not be made: {error}", folder.display()));
    }
    for (name, text) in DEFAULTS {
        let path = folder.join(name);
        if !path.exists()
            && let Err(error) = std::fs::write(&path, text)
        {
            notes.push(format!("{} could not be written: {error}", path.display()));
        }
    }
    let mut files: Vec<_> = std::fs::read_dir(folder)
        .map(|entries| {
            entries
                .filter_map(Result::ok)
                .map(|entry| entry.path())
                .filter(|path| {
                    path.extension()
                        .is_some_and(|ext| ext.eq_ignore_ascii_case("ini"))
                        && !path
                            .file_name()
                            .is_some_and(|name| name.eq_ignore_ascii_case(SCHEME_FILE))
                })
                .collect()
        })
        .unwrap_or_else(|_| Vec::new());
    files.sort();
    let mut profiles: Vec<Profile> = Vec::new();
    for path in files {
        let from = path.display().to_string();
        let read = std::fs::read_to_string(&path)
            .map_err(|error| error.to_string())
            .and_then(|text| parse(&text, &from));
        match read {
            Ok(profile) => {
                if let Some(was) = profiles.iter().find(|was| was.profile == profile.profile) {
                    notes.push(format!(
                        "{from}: {} is in {} already; this one is left out",
                        profile.profile, was.from
                    ));
                } else {
                    profiles.push(profile);
                }
            }
            Err(why) => notes.push(format!("{from} is left out: {why}")),
        }
    }
    for own in defaults() {
        if !profiles
            .iter()
            .any(|profile| profile.profile == own.profile)
        {
            profiles.push(own);
        }
    }
    (profiles, notes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_default_profile_reads_and_binds_the_poses_and_the_menu() {
        let own = defaults();
        assert_eq!(own.len(), DEFAULTS.len());
        for profile in &own {
            for slot in [
                "right_aim_pose",
                "left_aim_pose",
                "right_grip_pose",
                "left_grip_pose",
                "menu",
                "left_trigger",
                "right_trigger",
            ] {
                assert_eq!(profile.inputs(slot).len(), 1, "{} {slot}", profile.from);
            }
            // Every input of the profile's own hands.
            for (_, inputs) in &profile.bindings {
                for input in inputs {
                    assert!(
                        input.starts_with("/user/hand/left/")
                            || input.starts_with("/user/hand/right/"),
                        "{input}"
                    );
                }
            }
        }
        let names: std::collections::HashSet<_> = own.iter().map(|p| p.profile.clone()).collect();
        assert_eq!(names.len(), own.len(), "one file a profile");
        assert!(names.contains("/interaction_profiles/oculus/touch_controller"));
    }

    #[test]
    fn the_touch_file_binds_as_the_game_always_did() {
        let touch = default_for("/interaction_profiles/oculus/touch_controller").unwrap();
        let one = |slot: &str| {
            touch
                .inputs(slot)
                .first()
                .cloned()
                .unwrap_or_else(String::new)
        };
        assert_eq!(one("a"), "/user/hand/right/input/a/click");
        assert_eq!(one("y"), "/user/hand/left/input/y/click");
        assert_eq!(one("left_grip"), "/user/hand/left/input/squeeze/value");
        assert_eq!(one("walk"), "/user/hand/left/input/thumbstick");
        assert_eq!(one("turn"), "/user/hand/right/input/thumbstick");
    }

    #[test]
    fn a_profile_reads_several_inputs_and_unbound_controls() {
        let text = "# mine\nprofile = /interaction_profiles/x/y\na = /user/hand/right/input/a/click, /user/hand/right/input/b/click\ny =\n";
        let profile = parse(text, "mine").unwrap();
        assert_eq!(profile.profile, "/interaction_profiles/x/y");
        assert_eq!(profile.inputs("a").len(), 2);
        assert!(profile.inputs("y").is_empty());
        assert!(profile.inputs("b").is_empty());
    }

    #[test]
    fn a_wrong_profile_says_what_is_wrong() {
        assert!(
            parse("a = /user/hand/right/input/a/click", "f")
                .unwrap_err()
                .contains("profile")
        );
        assert!(
            parse("profile = /interaction_profiles/x/y\njump = /user/x", "f")
                .unwrap_err()
                .contains("\"jump\" is no control")
        );
        assert!(
            parse("profile = /interaction_profiles/x/y\na = a/click", "f")
                .unwrap_err()
                .contains("no input path")
        );
        assert!(parse("profile = /interaction_profiles/x/y\nnonsense", "f").is_err());
    }

    #[test]
    fn missing_files_are_written_and_an_edited_one_wins() {
        let folder = std::env::temp_dir().join(format!("kjk-vr-profiles-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let (profiles, notes) = load(&folder);
        assert!(notes.is_empty(), "{notes:?}");
        assert_eq!(profiles.len(), DEFAULTS.len());
        for (name, _) in DEFAULTS {
            assert!(folder.join(name).exists(), "{name}");
        }
        // Touch's A edited to B; a broken file; another profile's file.
        let touch = folder.join("touch.ini");
        let edited = std::fs::read_to_string(&touch).unwrap().replace(
            "a = /user/hand/right/input/a/click",
            "a = /user/hand/right/input/b/click",
        );
        std::fs::write(&touch, edited).unwrap();
        std::fs::write(folder.join("broken.ini"), "profile = nowhere\n").unwrap();
        std::fs::write(
            folder.join("other.ini"),
            "profile = /interaction_profiles/someone/else\nmenu = /user/hand/left/input/menu/click\n",
        )
        .unwrap();
        let (profiles, notes) = load(&folder);
        assert_eq!(profiles.len(), DEFAULTS.len() + 1);
        assert!(
            notes.iter().any(|note| note.contains("broken.ini")),
            "{notes:?}"
        );
        let touch = profiles
            .iter()
            .find(|p| p.profile.ends_with("oculus/touch_controller"))
            .unwrap();
        assert_eq!(touch.inputs("a"), ["/user/hand/right/input/b/click"]);
        let _ = std::fs::remove_dir_all(&folder);
    }
}
