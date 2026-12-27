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
//! The controllers' buttons follow the agreed scheme (`vr_view::scheme`),
//! not the file: the `bind_<control>` keys of 0020 to 0023 are retired,
//! and skipped without a word where an older file still has them.

use std::path::PathBuf;
use std::time::SystemTime;

use bevy::prelude::*;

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
    pub talk_turn: f32,
    pub talk_alpha: f32,
    pub talk_first_person: f32,
    pub talk_column: f32,
    pub bark_height: f32,
    pub panel_distance: f32,
    pub panel_width: f32,
    pub pointer_steady: f32,
    pub snap_degrees: f32,
    pub aim_laser: f32,
    pub gun_pitch: f32,
    pub saber_angle: f32,
    pub swing_speed: f32,
    pub wrist_hud: f32,
    pub wrist_back: f32,
    pub vitals_lift: f32,
    pub wrist_tilt: f32,
    pub crosshair: f32,
    pub wrist_hidden: f32,
    /// The Commlink's buttons on the left forearm (`commlink`).
    pub commlink: f32,
    pub commlink_rest: f32,
    pub commlink_solid: f32,
    pub commlink_size: f32,
    pub commlink_back: f32,
    pub commlink_lift: f32,
    pub commlink_color: f32,
    pub commlink_beam: f32,
    pub commlink_roll: f32,
    pub commlink_map: f32,
    pub commlink_map_up: f32,
    pub commlink_map_solid: f32,
    pub commlink_drop: f32,
    pub belt: f32,
    pub belt_take: f32,
    pub belt_jab: f32,
    pub belt_out: f32,
    pub belt_up: f32,
    pub shield_buttons: f32,
    pub crosshair_distance: f32,
    pub crosshair_size: f32,
    pub portraits_shown: f32,
    pub blade_marks: f32,
    pub swing_sound: f32,
    pub swing_sound_distance: f32,
    pub saber_sound_gap: f32,
    pub melee_sound_gap: f32,
    pub fist_sound_gap: f32,
    pub eye_offset: f32,
    pub suit_bob: f32,
    pub suit_helmet: f32,
    pub suit_back: f32,
    pub two_hands: f32,
    pub two_hand_pivot: f32,
    pub full_body: f32,
    pub arm_scale: f32,
    pub elbow_out: f32,
    pub forearm_length: f32,
    pub body_back: f32,
    pub world_scale: f32,
    pub gun_out: f32,
    pub elbow_lag: f32,
    pub arm_length: f32,
    pub left_grip_turn: f32,
    pub staff_single_slide: f32,
    pub staff_left_roll: f32,
    pub staff_left_tilt: f32,
    pub staff_single_left_slide: f32,
    pub staff_single_left_out: f32,
    pub staff_grip_in: f32,
    pub melee_hilt_turn: f32,
    pub hilt_turn: f32,
    pub hilt_slide: f32,
    pub gun_down: f32,
    pub torso_twist: f32,
    pub body_follow: f32,
    pub body_scale: f32,
    pub shoulder_width: f32,
    pub forearm_twist: f32,
    pub elbow_follow: f32,
    pub own_hand: f32,
    pub hand_back: f32,
    pub hand_up: f32,
    pub hand_roll: f32,
    pub hand_scale: f32,
    pub force_gestures: f32,
    pub gesture_distance: f32,
    pub flat_scenes: f32,
    pub swoop_view: f32,
    pub swoop_steer: f32,
    pub swoop_hud_spread: f32,
    pub swoop_seat: f32,
    pub swoop_seat_up: f32,
    pub swoop_seat_forward: f32,
    pub swoop_hud_ahead: f32,
    pub swoop_hud_down: f32,
    pub swoop_hud_size: f32,
    pub swoop_seat_hud_spread: f32,
    pub swoop_hud_tilt: f32,
    pub own_idle: f32,
    pub bolt_blocking: f32,
    pub bolt_any: f32,
    pub bolt_width: f32,
    pub bolt_width_adv: f32,
    pub bolt_width_master: f32,
    pub bolt_below: f32,
    pub bolt_reflect_2: f32,
    pub bolt_reflect_3: f32,
    pub bolt_debug: f32,
    pub own_blade_sparks: f32,
    pub eye_msaa: f32,
    pub eye_upscale: f32,
    pub eye_scale: f32,
    pub window_mirror: f32,
    pub eye_effects: f32,
    pub grenade_side: f32,
    pub blades_part_speed: f32,
    pub own_blade_clang: f32,
    pub grenade_out: f32,
    pub enemy_bars: f32,
    pub lock_push: f32,
    pub lock_foe_rate: f32,
    pub lock_delay: f32,
    pub eye_height: f32,
    pub lock_chance: f32,
    pub lock_pose: f32,
    pub lock_view: f32,
    pub blades_collide: f32,
    pub hands_collide: f32,
    pub blades_collide_speed: f32,
    pub lock_pull: f32,
    pub terminal_width: f32,
    pub terminal_angle: f32,
    pub terminal_distance: f32,
    pub terminal_down: f32,
    pub blade_cut_speed: f32,
    pub blade_stroke_gap: f32,
    pub calm_foes: f32,
    pub foe_walk_distance: f32,
    pub foe_circling: f32,
    pub foe_chain: f32,
    pub foe_swing_speed: f32,
    pub foe_retreat_min: f32,
    pub foe_retreat_max: f32,
    pub foe_rest_scale: f32,
    pub foe_rest_min: f32,
    pub saber_throw_speed: f32,
    pub saber_throw_lift: f32,
    pub grenade_full_speed: f32,
    pub grenade_most: f32,
    pub hit_rumble: f32,
    pub grip_draw: f32,
    pub grip_zone: f32,
    pub grip_rumble: f32,
    pub grip_hip_right: f32,
    pub grip_hip_up: f32,
    pub grip_hip_back: f32,
    pub grip_shoulder_right: f32,
    pub grip_shoulder_up: f32,
    pub grip_shoulder_back: f32,
    pub grip_each: f32,
    pub grip_any_hand: f32,
    pub grip_hip2_right: f32,
    pub grip_hip2_up: f32,
    pub grip_hip2_back: f32,
    pub grip_shoulder2_right: f32,
    pub grip_shoulder2_up: f32,
    pub grip_shoulder2_back: f32,
    pub one_to_one: f32,
    pub map_scale: f32,
    pub smooth_turn: f32,
    pub portraits_scale: f32,
    pub bar_shown: f32,
    pub vitals_length: f32,
    pub vitals_turn: f32,
    pub vitals_roll: f32,
}

impl VrSettings {
    /// Whether conversations show through the character's eyes
    /// (`talk_first_person`): not for a player who has scenes on the flat
    /// panel (`flat_scenes`), conversations with them.
    pub(crate) fn own_eyes_talk(&self) -> bool {
        self.talk_first_person >= 0.5 && self.flat_scenes < 0.5
    }
}

/// The most the body's arms stretch to reach the hands (`arm_length`).
const STRETCH: f32 = 2.0;

impl VrSettings {
    /// How far the body's arms may stretch (times their own length): not at
    /// all where they keep the character's own.
    pub(super) fn arm_stretch(&self) -> f32 {
        if self.arm_length < 0.0 { 1.0 } else { STRETCH }
    }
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
            talk_turn: 0.0,
            talk_alpha: 0.0,
            talk_first_person: 0.0,
            talk_column: 0.0,
            bark_height: 0.0,
            panel_distance: 0.0,
            panel_width: 0.0,
            pointer_steady: 0.0,
            snap_degrees: 0.0,
            aim_laser: 0.0,
            gun_pitch: 0.0,
            saber_angle: 0.0,
            swing_speed: 0.0,
            wrist_hud: 0.0,
            wrist_back: 0.0,
            vitals_lift: 0.0,
            wrist_tilt: 0.0,
            crosshair: 0.0,
            wrist_hidden: 0.0,
            commlink: 0.0,
            commlink_rest: 0.0,
            commlink_solid: 0.0,
            commlink_size: 0.0,
            commlink_back: 0.0,
            commlink_lift: 0.0,
            commlink_color: 0.0,
            commlink_beam: 0.0,
            commlink_roll: 0.0,
            commlink_map: 0.0,
            commlink_map_up: 0.0,
            commlink_map_solid: 0.0,
            commlink_drop: 0.0,
            belt: 0.0,
            belt_take: 0.0,
            belt_jab: 0.0,
            belt_out: 0.0,
            belt_up: 0.0,
            shield_buttons: 0.0,
            crosshair_distance: 0.0,
            crosshair_size: 0.0,
            portraits_shown: 0.0,
            blade_marks: 0.0,
            swing_sound: 0.0,
            swing_sound_distance: 0.0,
            saber_sound_gap: 0.0,
            melee_sound_gap: 0.0,
            fist_sound_gap: 0.0,
            eye_offset: 0.0,
            suit_bob: 0.0,
            suit_helmet: 0.0,
            suit_back: 0.0,
            two_hands: 0.0,
            two_hand_pivot: 0.0,
            full_body: 0.0,
            arm_scale: 0.0,
            elbow_out: 0.0,
            forearm_length: 0.0,
            body_back: 0.0,
            world_scale: 0.0,
            gun_out: 0.0,
            elbow_lag: 0.0,
            arm_length: 0.0,
            left_grip_turn: 0.0,
            staff_single_slide: 0.0,
            staff_left_roll: 0.0,
            staff_left_tilt: 0.0,
            staff_single_left_slide: 0.0,
            staff_single_left_out: 0.0,
            staff_grip_in: 0.0,
            melee_hilt_turn: 0.0,
            hilt_turn: 0.0,
            hilt_slide: 0.0,
            gun_down: 0.0,
            torso_twist: 0.0,
            body_follow: 0.0,
            body_scale: 0.0,
            shoulder_width: 0.0,
            forearm_twist: 0.0,
            elbow_follow: 0.0,
            own_hand: 0.0,
            hand_back: 0.0,
            hand_up: 0.0,
            hand_roll: 0.0,
            hand_scale: 0.0,
            force_gestures: 0.0,
            gesture_distance: 0.0,
            flat_scenes: 0.0,
            swoop_view: 0.0,
            swoop_steer: 0.0,
            swoop_hud_spread: 0.0,
            swoop_seat: 0.0,
            swoop_seat_up: 0.0,
            swoop_seat_forward: 0.0,
            swoop_hud_ahead: 0.0,
            swoop_hud_down: 0.0,
            swoop_hud_size: 0.0,
            swoop_seat_hud_spread: 0.0,
            swoop_hud_tilt: 0.0,
            own_idle: 0.0,
            bolt_blocking: 0.0,
            bolt_any: 0.0,
            bolt_width: 0.0,
            bolt_width_adv: 0.0,
            bolt_width_master: 0.0,
            bolt_below: 0.0,
            bolt_reflect_2: 0.0,
            bolt_reflect_3: 0.0,
            bolt_debug: 0.0,
            own_blade_sparks: 0.0,
            eye_msaa: 0.0,
            eye_upscale: 0.0,
            eye_scale: 0.0,
            window_mirror: 0.0,
            eye_effects: 0.0,
            grenade_side: 0.0,
            blades_part_speed: 0.0,
            own_blade_clang: 0.0,
            grenade_out: 0.0,
            enemy_bars: 0.0,
            lock_push: 0.0,
            lock_foe_rate: 0.0,
            lock_delay: 0.0,
            eye_height: 0.0,
            lock_chance: 0.0,
            lock_pose: 0.0,
            lock_view: 0.0,
            blades_collide: 0.0,
            hands_collide: 0.0,
            blades_collide_speed: 0.0,
            lock_pull: 0.0,
            terminal_width: 0.0,
            terminal_angle: 0.0,
            terminal_distance: 0.0,
            terminal_down: 0.0,
            blade_cut_speed: 0.0,
            blade_stroke_gap: 0.0,
            calm_foes: 0.0,
            foe_walk_distance: 0.0,
            foe_circling: 0.0,
            foe_chain: 0.0,
            foe_swing_speed: 0.0,
            foe_retreat_min: 0.0,
            foe_retreat_max: 0.0,
            foe_rest_scale: 0.0,
            foe_rest_min: 0.0,
            saber_throw_speed: 0.0,
            saber_throw_lift: 0.0,
            grenade_full_speed: 0.0,
            grenade_most: 0.0,
            hit_rumble: 0.0,
            grip_draw: 0.0,
            grip_zone: 0.0,
            grip_rumble: 0.0,
            grip_hip_right: 0.0,
            grip_hip_up: 0.0,
            grip_hip_back: 0.0,
            grip_shoulder_right: 0.0,
            grip_shoulder_up: 0.0,
            grip_shoulder_back: 0.0,
            grip_each: 0.0,
            grip_any_hand: 0.0,
            grip_hip2_right: 0.0,
            grip_hip2_up: 0.0,
            grip_hip2_back: 0.0,
            grip_shoulder2_right: 0.0,
            grip_shoulder2_up: 0.0,
            grip_shoulder2_back: 0.0,
            one_to_one: 0.0,
            map_scale: 0.0,
            smooth_turn: 0.0,
            portraits_scale: 0.0,
            bar_shown: 0.0,
            vitals_length: 0.0,
            vitals_turn: 0.0,
            vitals_roll: 0.0,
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

const KEYS: [Key; 181] = [
    Key {
        name: "panel_distance",
        about: "How far before your head the menu panel hangs (metres).",
        default: 1.7,
        range: (0.5, 5.0),
        field: |s| &mut s.panel_distance,
    },
    Key {
        name: "panel_width",
        about: "How wide the menu panel is (metres).",
        default: 2.0,
        range: (0.3, 6.0),
        field: |s| &mut s.panel_width,
    },
    Key {
        name: "pointer_steady",
        about: "How steady the menu pointer is held against your hand's tremble: 0 follows the controller exactly; 1 the steadiest (a quick move still follows at once).",
        default: 1.0,
        range: (0.0, 1.0),
        field: |s| &mut s.pointer_steady,
    },
    Key {
        name: "snap_degrees",
        about: "How far one flick of the right stick turns you, when you turn by snaps (smooth_turn = 0; degrees).",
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
        name: "talk_first_person",
        about: "1: You keep your own view during a conversation. The people in the conversation look at you. This also occurs when a person speaks to you and you cannot reply. The people turn back when the conversation ends. The game's cameras show the scenes that you are not in. 0: The game's cameras show all conversations. This setting has an effect only in first person, and only when Cutscenes is set to Around you.",
        default: 1.0,
        range: (0.0, 1.0),
        field: |s| &mut s.talk_first_person,
    },
    Key {
        name: "talk_column",
        about: "How wide a conversation's text column is, in the game's conversation pixels (narrower is squarer and wraps sooner; a 16:9 window's own layout runs the replies about 1600 across and the spoken line at most 680).",
        default: 480.0,
        range: (200.0, 1600.0),
        field: |s| &mut s.talk_column,
    },
    Key {
        name: "talk_scale",
        about: "How large the conversation box is drawn (1 = its size in the window).",
        default: 1.0,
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
        name: "talk_turn",
        about: "How far the conversation box is turned about its upright middle toward you (degrees; 0 = flat on the panel; more turns its face left, toward you while it stands right of the middle; less turns it right).",
        default: 20.0,
        range: (-80.0, 80.0),
        field: |s| &mut s.talk_turn,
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
        default: 0.0,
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
        about: "How far a lightsaber's or a melee weapon's blade stands up from where the controller points (degrees: 90 = straight up with the controller held level, 60 = up and leaning 30 away from you, 0 = straight ahead like a gun's barrel).",
        default: 60.0,
        range: (-180.0, 180.0),
        field: |s| &mut s.saber_angle,
    },
    Key {
        name: "swing_speed",
        about: "With one_to_one off: how fast the right controller must move (metres a second) for a swing of a lightsaber or melee weapon to make the character swing that way (0 = swings off; the right trigger still attacks).",
        default: 2.0,
        range: (0.0, 10.0),
        field: |s| &mut s.swing_speed,
    },
    Key {
        name: "wrist_hud",
        about: "In play the portraits show only a while when you take another character, the action bar a while when the selected element or the feat attack changes, the minimap only on the power wheel (use the map of the Commlink), the quick menu buttons never, and your vitality and Force bars also on your left forearm (1 = on, 0 = off: all of the HUD on the panel as before).",
        default: 1.0,
        range: (0.0, 1.0),
        field: |s| &mut s.wrist_hud,
    },
    Key {
        name: "wrist_back",
        about: "The distance from your left controller back to the bars, along your forearm (metres). The bars lie on the forearm of your character and move with it.",
        default: 0.2,
        range: (-0.3, 0.5),
        field: |s| &mut s.wrist_back,
    },
    Key {
        name: "vitals_lift",
        about: "The distance between your forearm and the bars on it (metres; 0 = directly on the sleeve). Increase this value if your sleeve hides the bars.",
        default: 0.004,
        range: (-0.03, 0.1),
        field: |s| &mut s.vitals_lift,
    },
    Key {
        name: "wrist_tilt",
        about: "How far the bars tip towards your elbow (degrees: 0 = flat on the sleeve; 90 = facing back along your arm).",
        default: 10.0,
        range: (-90.0, 180.0),
        field: |s| &mut s.wrist_tilt,
    },
    Key {
        name: "wrist_hidden",
        about: "1: the bars and toggles on your forearm hide behind the body's arms (and anything else nearer) like things in the world; 0: they are drawn over everything. If the forearm hides them where it should not, raise vitals_lift a little.",
        default: 1.0,
        range: (0.0, 1.0),
        field: |s| &mut s.wrist_hidden,
    },
    Key {
        name: "commlink",
        about: "Commlink buttons on your left forearm (1 = on; 0 = off). Use this in first person with JA rules or Advanced Combat rules. Your hands must be empty: put your weapons away first. Lift your left arm and look at it, as you look at a watch. The buttons become clear. Push a button with your right index finger. The buttons are: area map, stealth mode and solo mode. The map shows above your forearm. To close the map, push the button again or lower your left arm to your hip.",
        default: 1.0,
        range: (0.0, 1.0),
        field: |s| &mut s.commlink,
    },
    Key {
        name: "commlink_rest",
        about: "How clearly you see the Commlink buttons when you do not look at your forearm (0 = not visible; 1 = solid). A button that is on is always easier to see.",
        default: 0.06,
        range: (0.0, 1.0),
        field: |s| &mut s.commlink_rest,
    },
    Key {
        name: "commlink_solid",
        about: "How clearly you see the Commlink buttons when you lift your left arm and look at it (0.1 = very weak; 1 = solid).",
        default: 0.85,
        range: (0.1, 1.0),
        field: |s| &mut s.commlink_solid,
    },
    Key {
        name: "commlink_size",
        about: "The size of each Commlink button (metres).",
        default: 0.035,
        range: (0.02, 0.08),
        field: |s| &mut s.commlink_size,
    },
    Key {
        name: "commlink_back",
        about: "The distance from your left controller back to the Commlink buttons, along your forearm (metres). Increase this value if your controllers hit each other.",
        default: 0.2,
        range: (0.0, 0.4),
        field: |s| &mut s.commlink_back,
    },
    Key {
        name: "commlink_lift",
        about: "The distance between your forearm and the Commlink buttons (metres; 0 = directly on the sleeve). Increase this value if your sleeve hides the buttons.",
        default: 0.006,
        range: (-0.03, 0.1),
        field: |s| &mut s.commlink_lift,
    },
    Key {
        name: "commlink_roll",
        about: "The position of the Commlink buttons around your forearm (degrees; 0 = the upper side).",
        default: 0.0,
        range: (-180.0, 180.0),
        field: |s| &mut s.commlink_roll,
    },
    Key {
        name: "commlink_map",
        about: "The width of the Commlink map (metres).",
        default: 0.28,
        range: (0.1, 0.8),
        field: |s| &mut s.commlink_map,
    },
    Key {
        name: "commlink_map_up",
        about: "The distance between your forearm and the lower edge of the Commlink map (metres).",
        default: 0.1,
        range: (0.0, 0.5),
        field: |s| &mut s.commlink_map_up,
    },
    Key {
        name: "commlink_map_solid",
        about: "How clearly you see the Commlink map (0.1 = very weak; 1 = solid).",
        default: 0.7,
        range: (0.1, 1.0),
        field: |s| &mut s.commlink_map_solid,
    },
    Key {
        name: "commlink_beam",
        about: "The strength of the light between the map button and the Commlink map (0 = no light; 1 = strong).",
        default: 0.5,
        range: (0.0, 1.0),
        field: |s| &mut s.commlink_beam,
    },
    Key {
        name: "commlink_color",
        about: "The color of the Commlink (0 = the color of the game: blue in KOTOR 1, green in KOTOR 2; 1 = always blue; 2 = always green).",
        default: 0.0,
        range: (0.0, 2.0),
        field: |s| &mut s.commlink_color,
    },
    Key {
        name: "commlink_drop",
        about: "The Commlink map closes when your left controller is this far below your eyes (metres). Decrease this value to close the map earlier.",
        default: 0.55,
        range: (0.3, 1.0),
        field: |s| &mut s.commlink_drop,
    },
    Key {
        name: "belt",
        about: "Utility belt (1 = on; 0 = off). Use this in first person with JA rules or Advanced Combat rules. Grenades, medpacs and stims in action bar slots 6 to 10 hang on the belt of your character. You can use your right hand or your left hand. To take an item, put your hand on it, hold the grip of that hand and pull it away. If that hand holds a weapon, the weapon comes back after the item. To arm a grenade, hold the trigger of that hand until the controller vibrates strongly. To throw it, swing your arm and release the trigger or the grip. To use a medpac or a stim, move your hand very fast to your body. To change the item, put your hand on it and press the trigger of that hand. To put an item back, press the grip at the belt.",
        default: 1.0,
        range: (0.0, 1.0),
        field: |s| &mut s.belt,
    },
    Key {
        name: "belt_take",
        about: "How long (seconds) you must hold the grip before you can pull an item from the belt. Decrease this value to take items faster. Increase it if you take an item by accident.",
        default: 0.35,
        range: (0.0, 1.5),
        field: |s| &mut s.belt_take,
    },
    Key {
        name: "belt_jab",
        about: "How fast (metres per second) you must move your hand to your body to use a medpac or a stim. Increase this value if you use an item by accident.",
        default: 1.5,
        range: (0.5, 5.0),
        field: |s| &mut s.belt_jab,
    },
    Key {
        name: "belt_out",
        about: "Moves the belt items away from your body (metres). Increase this value if you cannot see the items when you look down.",
        default: 0.0,
        range: (-0.1, 0.3),
        field: |s| &mut s.belt_out,
    },
    Key {
        name: "belt_up",
        about: "Moves the belt items up (metres). A value below 0 moves them down.",
        default: 0.0,
        range: (-0.3, 0.4),
        field: |s| &mut s.belt_up,
    },
    Key {
        name: "shield_buttons",
        about: "Energy shields on your upper arms (1 = on; 0 = off). Use this in first person with JA rules or Advanced Combat rules. The icon of the shield is on the biceps of the arm that wears it. Look at your upper arm, or move your other hand near it, to see the icon. For the shield on your left arm, move your right hand to the icon, pull the right trigger and push the icon. Use your left hand for the shield on your right arm. One strong vibration: the shield starts. Red and two vibrations: it cannot start now. An arm without an energy shield shows nothing.",
        default: 1.0,
        range: (0.0, 1.0),
        field: |s| &mut s.shield_buttons,
    },
    Key {
        name: "crosshair",
        about: "1 shows the crosshair with a gun in hand; 0 never shows it, with any weapon, one hand or two.",
        default: 1.0,
        range: (0.0, 1.0),
        field: |s| &mut s.crosshair,
    },
    Key {
        name: "crosshair_distance",
        about: "In play the crosshair floats this far along where your right hand points (metres; 0 = it stays in the middle of the view).",
        default: 5.0,
        range: (0.0, 20.0),
        field: |s| &mut s.crosshair_distance,
    },
    Key {
        name: "crosshair_size",
        about: "How much of the middle of the view goes with the crosshair to your right hand (share of the view's height): large enough to hold a blaster's spread circle.",
        default: 0.3,
        range: (0.01, 0.8),
        field: |s| &mut s.crosshair_size,
    },
    Key {
        name: "portraits_shown",
        about: "How long the party's portraits show when you take another character (seconds; 0 = always shown).",
        default: 3.0,
        range: (0.0, 60.0),
        field: |s| &mut s.portraits_shown,
    },
    Key {
        name: "vitals_roll",
        about: "How far round your left forearm your vitality and Force bars sit from the top (degrees, clockwise as you look down your arm: 90 = its inner side).",
        default: 90.0,
        range: (-180.0, 180.0),
        field: |s| &mut s.vitals_roll,
    },
    Key {
        name: "vitals_turn",
        about: "How far the vitality and Force bars are turned on their face (degrees to the left; 0 = along your forearm, like the hand).",
        default: 0.0,
        range: (-180.0, 180.0),
        field: |s| &mut s.vitals_turn,
    },
    Key {
        name: "vitals_length",
        about: "How large the forearm HUD is: how long the vitality and Force bars are on your forearm (metres; they and the toggles grow with it).",
        default: 0.08,
        range: (0.02, 0.4),
        field: |s| &mut s.vitals_length,
    },
    Key {
        name: "bar_shown",
        about: "How long the action bar shows after you change the selected element or the feat attack (seconds; 0 = always shown).",
        default: 3.0,
        range: (0.0, 60.0),
        field: |s| &mut s.bar_shown,
    },
    Key {
        name: "portraits_scale",
        about: "How large the party's portraits are, about where the HUD draws them (1 = as the rest of the HUD).",
        default: 1.0,
        range: (0.2, 4.0),
        field: |s| &mut s.portraits_scale,
    },
    Key {
        name: "smooth_turn",
        about: "How fast the right stick pushed across turns you smoothly (degrees a second at a full push; 0 = snap turns of snap_degrees instead).",
        default: 120.0,
        range: (0.0, 720.0),
        field: |s| &mut s.smooth_turn,
    },
    Key {
        name: "map_scale",
        about: "How large the minimap is on the power wheel, about where the HUD draws it (1 = as the rest of the HUD).",
        default: 1.5,
        range: (0.2, 4.0),
        field: |s| &mut s.map_scale,
    },
    Key {
        name: "one_to_one",
        about: "Your lightsaber or melee weapon cuts where you hold it, as fast as you swing it (1 = on; 0 = off: a fast swing picks one of the character's own attacks, swing_speed). Bare hands: hold the right trigger and swing your left or right arm. Each swing hits the enemy that your fist touches.",
        default: 1.0,
        range: (0.0, 1.0),
        field: |s| &mut s.one_to_one,
    },
    Key {
        name: "hit_rumble",
        about: "How strongly the right controller rumbles when your blade's blow lands (0 to 1; a parry a little less; 0 = off).",
        default: 0.6,
        range: (0.0, 1.0),
        field: |s| &mut s.hit_rumble,
    },
    Key {
        name: "grip_draw",
        about: "Draw and holster weapons with your hands (1 = on; 0 = off). Use this in first person with JA rules or Advanced Combat rules. To draw a weapon, put your hand on a zone, hold the grip and pull the hand away. To holster, put your hand on a zone and push the grip. When Separate weapons is off, only the right hand draws: the left hip zone draws weapon set 1, and the right shoulder zone draws weapon set 2. When this setting is on, the holster button does not draw or holster. It only turns a lightsaber on or off. The right trigger also turns a lightsaber on.",
        default: 1.0,
        range: (0.0, 1.0),
        field: |s| &mut s.grip_draw,
    },
    Key {
        name: "grip_zone",
        about: "The size of the zones on your hips and shoulders (metres from the center of the zone). A larger zone is easier to find, but you can touch it by accident.",
        default: 0.15,
        range: (0.05, 0.4),
        field: |s| &mut s.grip_zone,
    },
    Key {
        name: "grip_rumble",
        about: "How strongly the controller vibrates when your hand is on a zone (0 to 1; 0 = off).",
        default: 0.2,
        range: (0.0, 1.0),
        field: |s| &mut s.grip_rumble,
    },
    Key {
        name: "grip_hip_right",
        about: "The distance of the left hip zone to the right of your eyes, in metres (a negative value is to the left). To move the zone, hold the right grip in the zone for 3 seconds. Then move your hand and release the grip. The Reset zones button on the Weapons page sets this value back.",
        default: -0.18,
        range: (-0.8, 0.8),
        field: |s| &mut s.grip_hip_right,
    },
    Key {
        name: "grip_hip_up",
        about: "The distance of the left hip zone above your eyes, in metres (a negative value is below). To move the zone, hold the right grip in the zone for 3 seconds. Then move your hand and release the grip. The Reset zones button on the Weapons page sets this value back.",
        default: -0.65,
        range: (-1.5, 0.5),
        field: |s| &mut s.grip_hip_up,
    },
    Key {
        name: "grip_hip_back",
        about: "The distance of the left hip zone behind your eyes, in metres (a negative value is in front). To move the zone, hold the right grip in the zone for 3 seconds. Then move your hand and release the grip. The Reset zones button on the Weapons page sets this value back.",
        default: 0.0,
        range: (-0.8, 0.8),
        field: |s| &mut s.grip_hip_back,
    },
    Key {
        name: "grip_shoulder_right",
        about: "The distance of the right shoulder zone to the right of your eyes, in metres (a negative value is to the left). To move the zone, hold the right grip in the zone for 3 seconds. Then move your hand and release the grip. The Reset zones button on the Weapons page sets this value back.",
        default: 0.15,
        range: (-0.8, 0.8),
        field: |s| &mut s.grip_shoulder_right,
    },
    Key {
        name: "grip_shoulder_up",
        about: "The distance of the right shoulder zone above your eyes, in metres (a negative value is below). To move the zone, hold the right grip in the zone for 3 seconds. Then move your hand and release the grip. The Reset zones button on the Weapons page sets this value back.",
        default: -0.1,
        range: (-1.5, 0.5),
        field: |s| &mut s.grip_shoulder_up,
    },
    Key {
        name: "grip_shoulder_back",
        about: "The distance of the right shoulder zone behind your eyes, in metres (a negative value is in front). To move the zone, hold the right grip in the zone for 3 seconds. Then move your hand and release the grip. The Reset zones button on the Weapons page sets this value back.",
        default: 0.12,
        range: (-0.8, 0.8),
        field: |s| &mut s.grip_shoulder_back,
    },
    Key {
        name: "grip_each",
        about: "Draw each weapon separately (1 = on; 0 = off). Grip draw must be on. Each of the four weapon slots has its own zone, and each hand draws its own weapons. Right hand: the left hip (weapon set 1) and the right shoulder (weapon set 2). Left hand: the right hip (weapon set 1) and the left shoulder (weapon set 2). To draw or holster, use the grip of the hand that you move. Only the weapons in your hands count for damage, hit chance and item bonuses. When the left hand holds a gun, the left trigger fires it and does not use the Force. You cannot hold weapons from different sets at the same time.",
        default: 1.0,
        range: (0.0, 1.0),
        field: |s| &mut s.grip_each,
    },
    Key {
        name: "grip_any_hand",
        about: "Draw with any hand (1 = on; 0 = off). Separate weapons must be on. When this setting is on, each hand can draw a one-handed weapon from each of the four zones: the two hips and the two shoulders. To holster, put your hand on one of the zones and push the grip. The weapon goes back to its own zone. Only the right hand can draw a two-handed weapon, a rifle or a double-bladed weapon. If each hand holds the weapon of the other hand, a lightsaber throw uses the lightsaber in your left hand.",
        default: 0.0,
        range: (0.0, 1.0),
        field: |s| &mut s.grip_any_hand,
    },
    Key {
        name: "grip_hip2_right",
        about: "The distance of the right hip zone to the right of your eyes, in metres (a negative value is to the left). To move the zone, hold the left grip in the zone for 3 seconds. Then move your hand and release the grip. The Reset zones button on the Weapons page sets this value back.",
        default: 0.18,
        range: (-0.8, 0.8),
        field: |s| &mut s.grip_hip2_right,
    },
    Key {
        name: "grip_hip2_up",
        about: "The distance of the right hip zone above your eyes, in metres (a negative value is below). To move the zone, hold the left grip in the zone for 3 seconds. Then move your hand and release the grip. The Reset zones button on the Weapons page sets this value back.",
        default: -0.65,
        range: (-1.5, 0.5),
        field: |s| &mut s.grip_hip2_up,
    },
    Key {
        name: "grip_hip2_back",
        about: "The distance of the right hip zone behind your eyes, in metres (a negative value is in front). To move the zone, hold the left grip in the zone for 3 seconds. Then move your hand and release the grip. The Reset zones button on the Weapons page sets this value back.",
        default: 0.0,
        range: (-0.8, 0.8),
        field: |s| &mut s.grip_hip2_back,
    },
    Key {
        name: "grip_shoulder2_right",
        about: "The distance of the left shoulder zone to the right of your eyes, in metres (a negative value is to the left). To move the zone, hold the left grip in the zone for 3 seconds. Then move your hand and release the grip. The Reset zones button on the Weapons page sets this value back.",
        default: -0.15,
        range: (-0.8, 0.8),
        field: |s| &mut s.grip_shoulder2_right,
    },
    Key {
        name: "grip_shoulder2_up",
        about: "The distance of the left shoulder zone above your eyes, in metres (a negative value is below). To move the zone, hold the left grip in the zone for 3 seconds. Then move your hand and release the grip. The Reset zones button on the Weapons page sets this value back.",
        default: -0.1,
        range: (-1.5, 0.5),
        field: |s| &mut s.grip_shoulder2_up,
    },
    Key {
        name: "grip_shoulder2_back",
        about: "The distance of the left shoulder zone behind your eyes, in metres (a negative value is in front). To move the zone, hold the left grip in the zone for 3 seconds. Then move your hand and release the grip. The Reset zones button on the Weapons page sets this value back.",
        default: 0.12,
        range: (-0.8, 0.8),
        field: |s| &mut s.grip_shoulder2_back,
    },
    Key {
        name: "bolt_blocking",
        about: "1:1 blaster blocking: your lightsaber turns the blaster bolts it is held in the way of and lets the others through (1 = on; 0 = off: the character turns them by its stats, as in the flat game). How near the blade still counts (Block width) and how many go back at the shooter grow with Jedi Defense.",
        default: 1.0,
        range: (0.0, 1.0),
        field: |s| &mut s.bolt_blocking,
    },
    Key {
        name: "bolt_any",
        about: "Turn every blaster bolt that flies through the space around your lightsaber, whether it was coming at you or not; off, only bolts that would have hit you are turned (1 = on).",
        default: 1.0,
        range: (0.0, 1.0),
        field: |s| &mut s.bolt_any,
    },
    Key {
        name: "bolt_width",
        about: "How far either side of your lightsaber a blaster bolt is still turned (metres): the blade's space spreads across it, facing where you look, like a paddle with the blade down its middle; not past the tip. Advanced and Master Jedi Defense add to it (the next two settings), up to a metre in all. 0: only what meets the blade. Every blade has its own: a double-bladed saber's two, both of two sabers.",
        default: rules::sabers::tracked::bolts::WIDTH_M,
        range: (0.0, 1.0),
        field: |s| &mut s.bolt_width,
    },
    Key {
        name: "bolt_width_adv",
        about: "How much wider (metres, either side) Advanced Jedi Defense makes the space that turns blaster bolts, on top of the block width.",
        default: rules::sabers::tracked::bolts::WIDTH_ADV_M,
        range: (0.0, 0.5),
        field: |s| &mut s.bolt_width_adv,
    },
    Key {
        name: "bolt_width_master",
        about: "How much wider again (metres, either side) Master Jedi Defense makes it, on top of Advanced's.",
        default: rules::sabers::tracked::bolts::WIDTH_MASTER_M,
        range: (0.0, 0.5),
        field: |s| &mut s.bolt_width_master,
    },
    Key {
        name: "bolt_below",
        about: "How far past the hilt the space that turns blaster bolts reaches (metres): the hilt itself and below, up to the blade's length.",
        default: 0.0,
        range: (0.0, 1.5),
        field: |s| &mut s.bolt_below,
    },
    Key {
        name: "bolt_reflect_2",
        about: "With Advanced Jedi Defense, the chance (percent) that a bolt you turn goes back at its shooter; the others glance off the way your blade is angled.",
        default: rules::sabers::tracked::bolts::REFLECT[2] as f32,
        range: (0.0, 100.0),
        field: |s| &mut s.bolt_reflect_2,
    },
    Key {
        name: "bolt_reflect_3",
        about: "With Master Jedi Defense, the chance (percent) that a bolt you turn goes back at its shooter.",
        default: rules::sabers::tracked::bolts::REFLECT[3] as f32,
        range: (0.0, 100.0),
        field: |s| &mut s.bolt_reflect_3,
    },
    Key {
        name: "bolt_debug",
        about: "Shows the space around each of your lightsaber blades that turns blaster bolts: its width either side and how far it reaches below the hilt (1 = on). A debug aid; it trails your hand a little.",
        default: 0.0,
        range: (0.0, 1.0),
        field: |s| &mut s.bolt_debug,
    },
    Key {
        name: "blade_marks",
        about: "Sparks and a sizzle where your lightsaber passes through someone not fighting, as against a wall (1 = on, 0 = off).",
        default: 1.0,
        range: (0.0, 1.0),
        field: |s| &mut s.blade_marks,
    },
    Key {
        name: "blade_cut_speed",
        about: "How fast (m/s) a blade in your hand must move to cut (1:1 blades).",
        default: 2.0,
        range: (0.1, 10.0),
        field: |s| &mut s.blade_cut_speed,
    },
    Key {
        name: "blade_stroke_gap",
        about: "Strokes of your blade closer together than this (seconds) are one swing: each swing hurts a foe once.",
        default: 0.35,
        range: (0.0, 3.0),
        field: |s| &mut s.blade_stroke_gap,
    },
    Key {
        name: "calm_foes",
        about: "1: creatures fighting your 1:1 blade pace themselves calmer (the settings below); 0: they fight at the game's own pace.",
        default: 1.0,
        range: (0.0, 1.0),
        field: |s| &mut s.calm_foes,
    },
    Key {
        name: "foe_walk_distance",
        about: "Calm foes walk rather than run within this far of you (metres).",
        default: 9.75,
        range: (0.0, 100.0),
        field: |s| &mut s.foe_walk_distance,
    },
    Key {
        name: "foe_circling",
        about: "Calm foes start to circle you 1 in (this + 1) times they could (0 = whenever they can).",
        default: 3.0,
        range: (0.0, 50.0),
        field: |s| &mut s.foe_circling,
    },
    Key {
        name: "foe_chain",
        about: "Calm foes swing at most this many times in a row.",
        default: 3.0,
        range: (1.0, 10.0),
        field: |s| &mut s.foe_chain,
    },
    Key {
        name: "foe_swing_speed",
        about: "Calm foes' attacks play at this share of their usual speed.",
        default: 0.75,
        range: (0.25, 1.0),
        field: |s| &mut s.foe_swing_speed,
    },
    Key {
        name: "foe_retreat_min",
        about: "After its attacks a calm foe backs away for at least this long (seconds)...",
        default: 0.7,
        range: (0.0, 10.0),
        field: |s| &mut s.foe_retreat_min,
    },
    Key {
        name: "foe_retreat_max",
        about: "...and at most this long (seconds).",
        default: 1.5,
        range: (0.0, 10.0),
        field: |s| &mut s.foe_retreat_max,
    },
    Key {
        name: "foe_rest_scale",
        about: "Calm foes rest this many times as long as usual between attacks.",
        default: 1.2,
        range: (0.0, 10.0),
        field: |s| &mut s.foe_rest_scale,
    },
    Key {
        name: "foe_rest_min",
        about: "Calm foes rest at least this long between attacks (seconds).",
        default: 0.3,
        range: (0.0, 10.0),
        field: |s| &mut s.foe_rest_min,
    },
    Key {
        name: "terminal_width",
        about: "How wide (metres) a console stands before you: a computer's screen (slicing, a terminal), its camera feeds, a pazaak table; it stays where it came up until it closes.",
        default: 0.8,
        range: (0.1, 3.0),
        field: |s| &mut s.terminal_width,
    },
    Key {
        name: "terminal_angle",
        about: "A computer's screen's angle to the floor (degrees: 90 upright, less leaning back with its face up toward you).",
        default: 60.0,
        range: (0.0, 90.0),
        field: |s| &mut s.terminal_angle,
    },
    Key {
        name: "terminal_distance",
        about: "How far before your head a computer's screen stands (metres).",
        default: 0.9,
        range: (0.2, 5.0),
        field: |s| &mut s.terminal_distance,
    },
    Key {
        name: "terminal_down",
        about: "How far below eye level a computer's screen stands (metres).",
        default: 0.25,
        range: (-1.0, 2.0),
        field: |s| &mut s.terminal_down,
    },
    Key {
        name: "lock_chance",
        about: "The chance (0 to 1) that your blade meeting a foe's swing locks the two blades; press the right trigger fast to win the lock (0 = no locks).",
        default: 0.1,
        range: (0.0, 1.0),
        field: |s| &mut s.lock_chance,
    },
    Key {
        name: "blades_collide",
        about: "1: with a blade in each hand (lightsabers, swords, vibroblades, any two), the left hand's blade meets the right's and is turned off it rather than passing through; 0: they pass through each other.",
        default: 1.0,
        range: (0.0, 1.0),
        field: |s| &mut s.blades_collide,
    },
    Key {
        name: "hands_collide",
        about: "1: your body's hands (empty, or holding a blade) stop at walls and at other characters rather than passing into them; 0: they go where your controllers are. Off by default: the level's collision is too coarse for it yet.",
        default: 0.0,
        range: (0.0, 1.0),
        field: |s| &mut s.hands_collide,
    },
    Key {
        name: "blades_collide_speed",
        about: "With blades_collide 1: up to how fast (metres a second) your two blades may swing into each other and still meet rather than pass through between frames. Higher catches faster swings, but blades held near each other may then catch where they did not touch.",
        default: 10.0,
        range: (0.0, 40.0),
        field: |s| &mut s.blades_collide_speed,
    },
    Key {
        name: "lock_pose",
        about: "1: in a saber lock your blades (and the body's arms) go to the flat game's lock pose, meeting the foe's, until it ends; 0: they stay in your hands, drawn onto the foe's blade by lock_pull.",
        default: 1.0,
        range: (0.0, 1.0),
        field: |s| &mut s.lock_pose,
    },
    Key {
        name: "lock_view",
        about: "With lock_pose 1: 1 puts your view in the lock where the lock's animation has your character's head (leaning into the lock); 0 keeps it standing where you stand.",
        default: 1.0,
        range: (0.0, 1.0),
        field: |s| &mut s.lock_view,
    },
    Key {
        name: "lock_pull",
        about: "With lock_pose 0, in a lock, how far (0 to 1) your blade is drawn onto the foe's from where your hand points (1 = held there wholly).",
        default: 0.0,
        range: (0.0, 1.0),
        field: |s| &mut s.lock_pull,
    },
    Key {
        name: "lock_push",
        about: "In a lock, how far each press of the right trigger pushes it (frames of the lock's animation; a lock is some 36 frames end to end, begun halfway).",
        default: 6.0,
        range: (1.0, 50.0),
        field: |s| &mut s.lock_push,
    },
    Key {
        name: "lock_foe_rate",
        about: "In a lock, how many times a second the foe pushes back.",
        default: 8.0,
        range: (0.0, 30.0),
        field: |s| &mut s.lock_foe_rate,
    },
    Key {
        name: "lock_delay",
        about: "How long after a lock begins before presses count (seconds).",
        default: 0.7,
        range: (0.0, 5.0),
        field: |s| &mut s.lock_delay,
    },
    Key {
        name: "eye_height",
        about: "How high your view stands over the character's soles in first person (metres); 0 = from the character's own height (see eye_offset).",
        default: 0.0,
        range: (0.0, 3.0),
        field: |s| &mut s.eye_height,
    },
    Key {
        name: "force_gestures",
        about: "Cast Force powers with your left hand: press and hold the left stick in, then move your left hand forward, back, left, right, up or down by the gesture move; the power set for that way is cast at what you look at (1 = on).",
        default: 1.0,
        range: (0.0, 1.0),
        field: |s| &mut s.force_gestures,
    },
    Key {
        name: "gesture_distance",
        about: "How far (metres) your left hand must move, with the left stick held in, before its way's power is cast. Shorter casts sooner; longer avoids casting by accident.",
        default: 0.25,
        range: (0.05, 1.0),
        field: |s| &mut s.gesture_distance,
    },
    Key {
        name: "flat_scenes",
        about: "1: conversations and cutscenes show flat on the panel, the world around you black (as the main menu); 0: you stand in them.",
        default: 0.0,
        range: (0.0, 1.0),
        field: |s| &mut s.flat_scenes,
    },
    Key {
        name: "swoop_view",
        about: "1: in a swoop race (and the Ebon Hawk's turret) you ride where its camera is, the start lights and gears before you, looking around; 0: the race is shown flat on the panel, as the window shows it.",
        default: 1.0,
        range: (0.0, 1.0),
        field: |s| &mut s.swoop_view,
    },
    Key {
        name: "swoop_steer",
        about: "In a swoop race, how much more the left stick steers than it is pushed (1 = as pushed; 1.6 = full steering at a little over half way).",
        default: 2.0,
        range: (0.5, 4.0),
        field: |s| &mut s.swoop_steer,
    },
    Key {
        name: "swoop_hud_spread",
        about: "In a swoop race, how far its HUD (the start lights above, the gear below) stands from the middle of your view, times the game's.",
        default: 1.1,
        range: (0.5, 4.0),
        field: |s| &mut s.swoop_hud_spread,
    },
    Key {
        name: "swoop_seat",
        about: "1: in a swoop race you sit on the swoop (first person), its HUD small before you over the bike; 0: you ride where the game's chase camera is, behind and above it.",
        default: 1.0,
        range: (0.0, 1.0),
        field: |s| &mut s.swoop_seat,
    },
    Key {
        name: "swoop_seat_up",
        about: "Sitting on the swoop (swoop_seat 1): how high over the swoop your eyes are (metres).",
        default: 1.5,
        range: (0.0, 3.0),
        field: |s| &mut s.swoop_seat_up,
    },
    Key {
        name: "swoop_seat_forward",
        about: "Sitting on the swoop: how far forward along the swoop your eyes are (metres; less than 0 is back).",
        default: 0.3,
        range: (-2.0, 2.0),
        field: |s| &mut s.swoop_seat_forward,
    },
    Key {
        name: "swoop_hud_ahead",
        about: "Sitting on the swoop: how far before your eyes its HUD stands (metres, to the middle of its start lights and gear).",
        default: 0.6,
        range: (0.1, 3.0),
        field: |s| &mut s.swoop_hud_ahead,
    },
    Key {
        name: "swoop_hud_down",
        about: "Sitting on the swoop: how far under your eyes its HUD stands (metres).",
        default: 0.3,
        range: (-1.0, 1.5),
        field: |s| &mut s.swoop_hud_down,
    },
    Key {
        name: "swoop_hud_size",
        about: "Sitting on the swoop: how large its HUD is, times the game's.",
        default: 0.1,
        range: (0.05, 1.5),
        field: |s| &mut s.swoop_hud_size,
    },
    Key {
        name: "swoop_seat_hud_spread",
        about: "Sitting on the swoop: how far apart its HUD's start lights and gear are, times the game's (swoop_hud_spread is the chase camera's).",
        default: 0.1,
        range: (0.1, 3.0),
        field: |s| &mut s.swoop_seat_hud_spread,
    },
    Key {
        name: "swoop_hud_tilt",
        about: "Sitting on the swoop: how far its HUD's top leans away from you (degrees).",
        default: 20.0,
        range: (-60.0, 80.0),
        field: |s| &mut s.swoop_hud_tilt,
    },
    Key {
        name: "own_idle",
        about: "1: the character you play fidgets (its idle animations) when you stand still, as in the flat game; 0: it keeps its stance (your view rides its head in first person).",
        default: 0.0,
        range: (0.0, 1.0),
        field: |s| &mut s.own_idle,
    },
    Key {
        name: "eye_msaa",
        about: "Under Enhanced lighting with eye_effects 0: 1 keeps the headset's anti-aliasing (MSAA); 0 turns it off so see-through layers (haze, glows) blend exactly as on the window, with jagged edges.",
        default: 0.0,
        range: (0.0, 1.0),
        field: |s| &mut s.eye_msaa,
    },
    Key {
        name: "eye_upscale",
        about: "Select how the headset makes its image. Upscaling can make the game run faster. Same as window: the headset uses the setting in Options > Graphics > Anti-aliasing. If that setting does not upscale, the headset does not upscale. Off: the headset does not upscale. kjk's own: the kjk upscaler. It operates on all graphics cards. AMD FSR: the AMD FSR upscaler. Its image is usually sharper than the image of kjk's own. It operates on most graphics cards, also on NVIDIA cards. If your graphics card cannot use AMD FSR, the headset uses kjk's own. (vr.ini: 0 Same as window, 1 Off, 2 kjk's own, 3 AMD FSR.)",
        default: 1.0,
        range: (0.0, 3.0),
        field: |s| &mut s.eye_upscale,
    },
    Key {
        name: "eye_scale",
        about: "Select the size of the image for each eye. The upscaler then makes the image full size. A smaller size makes the game run faster, but the image is less sharp. Full: full size. The upscaler only makes the edges smooth. Quality: two thirds of the width and height. Balanced: 58% of the width and height. Performance: half of the width and height. This setting operates only when Upscaler is kjk's own or AMD FSR. (vr.ini: 0 Full, 1 Quality, 2 Balanced, 3 Performance.)",
        default: 1.0,
        range: (0.0, 3.0),
        field: |s| &mut s.eye_scale,
    },
    Key {
        name: "window_mirror",
        about: "1: while a headset plays, the window shows the right eye's picture instead of drawing the world a third time (faster); 0: the window draws its own view, as without a headset.",
        default: 1.0,
        range: (0.0, 1.0),
        field: |s| &mut s.window_mirror,
    },
    Key {
        name: "eye_effects",
        about: "Under Enhanced lighting: 1 gives the headset the window's ambient occlusion, contact shadows, reflections, volumetrics and traced light in place of its anti-aliasing (MSAA), as on the window (costly at the headset's size); 0 leaves them out (eye_msaa then decides the anti-aliasing).",
        default: 1.0,
        range: (0.0, 1.0),
        field: |s| &mut s.eye_effects,
    },
    Key {
        name: "blades_part_speed",
        about: "With blades_collide, how fast (metres a second) a blade pushed through to the other side of your other blade is still held back on its side; beyond that they part.",
        default: 25.0,
        range: (1.0, 100.0),
        field: |s| &mut s.blades_part_speed,
    },
    Key {
        name: "own_blade_sparks",
        about: "1: sparks where your own two lightsabers touch each other; 0: none (blows against others still spark).",
        default: 0.0,
        range: (0.0, 1.0),
        field: |s| &mut s.own_blade_sparks,
    },
    Key {
        name: "own_blade_clang",
        about: "1: a clang when your own two melee weapons meet; 0: silent (blows against others still sound).",
        default: 1.0,
        range: (0.0, 1.0),
        field: |s| &mut s.own_blade_clang,
    },
    Key {
        name: "grenade_out",
        about: "How far a readied grenade sits out of the body's palm (metres).",
        default: 0.0,
        range: (-0.1, 0.1),
        field: |s| &mut s.grenade_out,
    },
    Key {
        name: "grenade_side",
        about: "Moves a readied grenade along the hand's own X (metres; negative away from the palm).",
        default: -0.02,
        range: (-0.1, 0.1),
        field: |s| &mut s.grenade_side,
    },
    Key {
        name: "enemy_bars",
        about: "The size of the health (and Stamina) bars over enemies' heads, times the game's (0: hidden).",
        default: 0.7,
        range: (0.0, 3.0),
        field: |s| &mut s.enemy_bars,
    },
    Key {
        name: "own_hand",
        about: "With full_body 0, 1: the floating hands are your character's own, cut from its body (they change with the outfit); 0: no hands drawn.",
        default: 1.0,
        range: (0.0, 1.0),
        field: |s| &mut s.own_hand,
    },
    Key {
        name: "hand_back",
        about: "Moves your hands (the body's, or the floating ones without it) back on the controllers (metres; negative forward).",
        default: 0.0,
        range: (-0.3, 0.3),
        field: |s| &mut s.hand_back,
    },
    Key {
        name: "hand_up",
        about: "Moves your hands up on the controllers (metres; negative down).",
        default: 0.0,
        range: (-0.3, 0.3),
        field: |s| &mut s.hand_up,
    },
    Key {
        name: "hand_roll",
        about: "Turns your hands about the controllers' pointing axis (degrees; the right hand the mirror way).",
        default: 0.0,
        range: (-180.0, 180.0),
        field: |s| &mut s.hand_roll,
    },
    Key {
        name: "hand_scale",
        about: "Scales the floating hands (full_body 0).",
        default: 1.0,
        range: (0.5, 2.0),
        field: |s| &mut s.hand_scale,
    },
    Key {
        name: "two_hands",
        about: "1: put the left hand on the weapon in your right hand and hold the left grip to hold it in both hands (it points along both); 0: off.",
        default: 1.0,
        range: (0.0, 1.0),
        field: |s| &mut s.two_hands,
    },
    Key {
        name: "two_hand_pivot",
        about: "A one-bladed lightsaber in both hands points as your right hand does, both hands held fast on the hilt (sliding along it moves nothing). Moving the hands apart across the hilt, it follows the left hand this much (1 = it turns about the left hand, 0 = the right hand alone, 0.5 = between them).",
        default: 0.5,
        range: (0.0, 1.0),
        field: |s| &mut s.two_hand_pivot,
    },
    Key {
        name: "full_body",
        about: "1: in first person your character's body shows (its head hidden), its arms reaching for the controllers and its hands turning with them; 0: no body, you have floating hands that disappear when you are holding a weapon; 2: hands only, you have floating hands that are also visible when you are gripping a weapon.",
        default: 1.0,
        range: (0.0, 2.0),
        field: |s| &mut s.full_body,
    },
    Key {
        name: "arm_scale",
        about: "How far the body's hands go out from its shoulders for your hands' reach (1 = as far as your controllers; more for a character with longer arms than yours).",
        default: 1.0,
        range: (0.3, 3.0),
        field: |s| &mut s.arm_scale,
    },
    Key {
        name: "elbow_out",
        about: "How far the elbows of your character point away from the body (0 = down and back; 1 = as far out as down).",
        default: 1.0,
        range: (0.0, 3.0),
        field: |s| &mut s.elbow_out,
    },
    Key {
        name: "forearm_length",
        about: "How long the body's forearms are (1 = your character's own). Higher = longer forearms and shorter upper arms: the elbows sit nearer to the shoulders. The hands stay where they are.",
        default: 1.15,
        range: (0.7, 1.5),
        field: |s| &mut s.forearm_length,
    },
    Key {
        name: "body_back",
        about: "How far behind your view the body stands (metres), so its collar and shoulders do not fill the view.",
        default: 0.15,
        range: (-0.5, 0.5),
        field: |s| &mut s.body_back,
    },
    Key {
        name: "elbow_follow",
        about: "How much the body's elbows follow the controllers' angle (0 = they hang down and out by elbow_out; 1 = they go where the controller's angle puts the forearm, rising as you raise and turn a hand).",
        default: 0.0,
        range: (0.0, 1.0),
        field: |s| &mut s.elbow_follow,
    },
    Key {
        name: "forearm_twist",
        about: "How much of a hand's turn about the forearm the forearm takes (0 = the wrist alone, which can wring its skin; 1 = the forearm all of it).",
        default: 0.5,
        range: (0.0, 1.0),
        field: |s| &mut s.forearm_twist,
    },
    Key {
        name: "shoulder_width",
        about: "How far apart the body's shoulders are, times the character's own, to match yours.",
        default: 1.0,
        range: (0.5, 2.0),
        field: |s| &mut s.shoulder_width,
    },
    Key {
        name: "body_scale",
        about: "How large your character's body is drawn (1 = its own size); with eye_height, arm_scale and shoulder_width, to fit the body to yours.",
        default: 1.0,
        range: (0.5, 2.0),
        field: |s| &mut s.body_scale,
    },
    Key {
        name: "body_follow",
        about: "How far (metres) the body moves to stay under your head as you lean or step in your room (0 = it stays where the game has it).",
        default: 0.3,
        range: (0.0, 1.5),
        field: |s| &mut s.body_follow,
    },
    Key {
        name: "torso_twist",
        about: "How far (degrees) the body's upper torso turns toward where you look before the character turns (0 = never).",
        default: 45.0,
        range: (0.0, 90.0),
        field: |s| &mut s.torso_twist,
    },
    Key {
        name: "world_scale",
        about: "How large the world shows around you (1 = life size; 1.2 = a fifth larger, you as if smaller; 0.8 = smaller, you as if larger).",
        default: 1.0,
        range: (0.5, 2.0),
        field: |s| &mut s.world_scale,
    },
    Key {
        name: "gun_down",
        about: "How much lower (metres) a gun, and the hand on it, sits than the controller's grip.",
        default: 0.0,
        range: (-0.2, 0.2),
        field: |s| &mut s.gun_down,
    },
    Key {
        name: "gun_out",
        about: "How much further out (metres; to the right for the right hand, the left for the left) a gun, and the hand on it, sits than the controller's grip.",
        default: 0.0,
        range: (-0.2, 0.2),
        field: |s| &mut s.gun_out,
    },
    Key {
        name: "arm_length",
        about: "The length of your character's arms, from the shoulder to the wrist. Automatic (0): the arms become longer when necessary, thus a weapon always stays in the hand. Character's (-1): the arms keep their own length. If your arms are longer, the hands of your character do not go as far as your controllers. Or set the length of your arm in metres; these arms also become longer when necessary.",
        default: 0.0,
        range: (-1.0, 1.5),
        field: |s| &mut s.arm_length,
    },
    Key {
        name: "elbow_lag",
        about: "How slowly (seconds) the elbows follow where they are wanted: steadier arms, less flapping; 0 at once.",
        default: 0.1,
        range: (0.0, 1.0),
        field: |s| &mut s.elbow_lag,
    },
    Key {
        name: "hilt_slide",
        about: "How much further down a blade's hilt (metres, toward its pommel) your hands hold it than the game's hands do.",
        default: 0.045,
        range: (-0.2, 0.2),
        field: |s| &mut s.hilt_slide,
    },
    Key {
        name: "left_grip_turn",
        about: "Your left hand on a one-ended blade's hilt (both hands on it) turned this far (degrees) about the hilt from where the flat stance has it; negative turns it the way that sits better (-80 tried best in play).",
        default: -80.0,
        range: (-180.0, 180.0),
        field: |s| &mut s.left_grip_turn,
    },
    Key {
        name: "hilt_turn",
        about: "A blade's hilt turned this far (degrees) about its blade in your hand, the hand where it is: which way its hilt faces.",
        default: 180.0,
        range: (-180.0, 180.0),
        field: |s| &mut s.hilt_turn,
    },
    Key {
        name: "staff_single_slide",
        about: "A lightsaber staff with one blade lit is held this much further up (metres), toward the lit blade; with both lit, back at its middle.",
        default: 0.08,
        range: (-1.0, 1.0),
        field: |s| &mut s.staff_single_slide,
    },
    Key {
        name: "melee_hilt_turn",
        about: "As hilt_turn, for a melee weapon's (a sword's, a vibroblade's): which way its hilt faces in your hand.",
        default: 0.0,
        range: (-180.0, 180.0),
        field: |s| &mut s.melee_hilt_turn,
    },
    Key {
        name: "staff_grip_in",
        about: "With both hands on a lightsaber staff (both blades lit), your left hand this much nearer its middle than where it took it (metres).",
        default: 0.03,
        range: (-0.5, 0.5),
        field: |s| &mut s.staff_grip_in,
    },
    Key {
        name: "staff_left_roll",
        about: "With both hands on a lightsaber staff your left hand mirrors the right hand's grip (from above, its thumb toward the middle); then it is turned this far about the staff (degrees, any angle).",
        default: 0.0,
        range: (-180.0, 180.0),
        field: |s| &mut s.staff_left_roll,
    },
    Key {
        name: "staff_left_tilt",
        about: "With both hands on a lightsaber staff, your left hand then turned this far (degrees, any angle) about the way its palm faces, tipping the thumb along the staff.",
        default: 0.0,
        range: (-180.0, 180.0),
        field: |s| &mut s.staff_left_tilt,
    },
    Key {
        name: "staff_single_left_slide",
        about: "Both hands on a staff lit at one end only: your left hand this much further from the lit blade along the hilt (metres; negative nearer it).",
        default: 0.05,
        range: (-0.3, 0.3),
        field: |s| &mut s.staff_single_left_slide,
    },
    Key {
        name: "staff_single_left_out",
        about: "Both hands on a staff lit at one end only: your left hand this much further out in front of you, off the hilt (metres; negative nearer you).",
        default: 0.03,
        range: (-0.2, 0.2),
        field: |s| &mut s.staff_single_left_out,
    },
    Key {
        name: "eye_offset",
        about: "How much higher (metres; negative lower) your view stands than the character's standing eye height, in first person.",
        default: 0.0,
        range: (-1.0, 1.0),
        field: |s| &mut s.eye_offset,
    },
    Key {
        name: "suit_bob",
        about: "Your view moves up and down with the body when you walk in a diving suit or a space suit. 1: The view moves as much as the body. 0: The view stays steady. Use a lower value if you feel sick. This setting has no effect in other clothes.",
        default: 1.0,
        range: (0.0, 1.0),
        field: |s| &mut s.suit_bob,
    },
    Key {
        name: "suit_helmet",
        about: "You see the inside of the helmet when you wear a diving suit or a space suit. A low value makes the helmet more transparent. 0.5: The helmet is 50% transparent. 1: The helmet is solid, and you cannot see through it. 0: You do not see the helmet. This setting has an effect only when Body is set to Full body.",
        default: 0.5,
        range: (0.0, 1.0),
        field: |s| &mut s.suit_helmet,
    },
    Key {
        name: "suit_back",
        about: "How far back your view is in the helmet when you wear a diving suit or a space suit (metres). Use a higher value if the front of the helmet is too near. This setting has an effect only when Body is set to Full body.",
        default: 0.075,
        range: (-0.2, 0.3),
        field: |s| &mut s.suit_back,
    },
    Key {
        name: "swing_sound",
        about: "How fast (m/s) a held lightsaber's or melee weapon's tip must move for its swing to be heard (0 = off). Each swing sound plays in full: a swing made meanwhile is skipped. The faster the swing, the shorter the sound picked.",
        default: 2.0,
        range: (0.0, 10.0),
        field: |s| &mut s.swing_sound,
    },
    Key {
        name: "swing_sound_distance",
        about: "How far (metres) a blade's tip must travel one way at swing_sound speed to be heard as a swing.",
        default: 0.4,
        range: (0.05, 3.0),
        field: |s| &mut s.swing_sound_distance,
    },
    Key {
        name: "saber_sound_gap",
        about: "After a lightsaber's swing sound has played, how long (seconds) before another swing is heard.",
        default: 0.0,
        range: (0.0, 3.0),
        field: |s| &mut s.saber_sound_gap,
    },
    Key {
        name: "melee_sound_gap",
        about: "After a melee weapon's swing sound has played, how long (seconds) before another swing is heard (its sounds are short).",
        default: 0.6,
        range: (0.0, 3.0),
        field: |s| &mut s.melee_sound_gap,
    },
    Key {
        name: "fist_sound_gap",
        about: "The pause after the sound of a punch, before you can hear the next punch of the same hand (seconds). This does not change the hits.",
        default: 0.4,
        range: (0.0, 3.0),
        field: |s| &mut s.fist_sound_gap,
    },
    Key {
        name: "saber_throw_speed",
        about: "With a lightsaber, hold the right trigger, swing sideways at least this fast (m/s) and let go of the trigger to throw it (0 = off).",
        default: 2.0,
        range: (0.0, 10.0),
        field: |s| &mut s.saber_throw_speed,
    },
    Key {
        name: "saber_throw_lift",
        about: "A thrown lightsaber flies straight in the direction that you look. This setting moves that direction up by this number of degrees, because you usually look down a little when you throw. If your lightsaber hits the ground, increase the value. If it flies too high, decrease the value. A value below 0 moves the direction down.",
        default: 10.0,
        range: (-30.0, 45.0),
        field: |s| &mut s.saber_throw_lift,
    },
    Key {
        name: "grenade_full_speed",
        about: "With a grenade readied, hold the right trigger, swing and let go: it flies the way you swung, in step with your hand's speed, up to grenade_most when it moved this fast (m/s; lower = farther) (0 = the old way: how long the trigger is held).",
        default: 9.0,
        range: (0.0, 30.0),
        field: |s| &mut s.grenade_full_speed,
    },
    Key {
        name: "grenade_most",
        about: "The hardest a grenade is thrown, as a share of the game's full throw (1 = the game's).",
        default: 0.7,
        range: (0.1, 1.0),
        field: |s| &mut s.grenade_most,
    },
];

/// Keys of older builds, skipped without a word: `melee_turn` (its 180
/// degrees now fixed), `terminal_scale` (now `terminal_width`),
/// `wrist_steady` and `wrist_parallel` (tried and dropped), `commlink_up`
/// (now `commlink_lift`, from the sleeve), `elbow_in` (0023 and 0024: now
/// `forearm_length`), `arm_stretch` (now `arm_length` 0 or below),
/// `wrist_up` (now `vitals_lift`, from the sleeve).
const RETIRED: [&str; 11] = [
    "wrist_up",
    "arm_stretch",
    "elbow_in",
    "commlink_up",
    "wrist_steady",
    "wrist_parallel",
    "melee_turn",
    "terminal_scale",
    "left_fist",
    "staff_left_turn",
    "staff_left_flip",
];

/// Keys kept off the pages, in `vr.ini` alone, and the page whose Default
/// puts them back with its own.
const UNLISTED: [&str; 4] = ["arm_scale", "elbow_follow", "elbow_lag", "forearm_twist"];
const UNLISTED_PAGE: &str = "options_vr_body";

/// The file's first line: a file without it is from before the chapters,
/// and is laid out again (its values kept, the old one kept beside it).
const LAYOUT: &str = "# kjk VR settings (layout 3).";

/// The file's chapters, in order, and their keys (every one of `KEYS` in
/// one chapter; the gestures' words end the last).
const CHAPTERS: [(&str, &[&str]); 23] = [
    (
        "Comfort and view",
        &[
            "eye_height",
            "eye_offset",
            "suit_bob",
            "suit_helmet",
            "suit_back",
            "world_scale",
            "smooth_turn",
            "snap_degrees",
        ],
    ),
    (
        "Scenes and minigames",
        &[
            "flat_scenes",
            "swoop_view",
            "swoop_steer",
            "swoop_hud_spread",
            "swoop_seat",
            "swoop_seat_up",
            "swoop_seat_forward",
            "swoop_hud_ahead",
            "swoop_hud_down",
            "swoop_hud_size",
            "swoop_seat_hud_spread",
            "swoop_hud_tilt",
        ],
    ),
    (
        "Headset graphics (Enhanced lighting)",
        &[
            "eye_effects",
            "eye_msaa",
            "eye_upscale",
            "eye_scale",
            "window_mirror",
        ],
    ),
    (
        "Menu panel and HUD",
        &[
            "panel_distance",
            "panel_width",
            "pointer_steady",
            "hud_scale",
            "hud_edge",
            "hud_shift",
            "bark_height",
            "portraits_shown",
            "portraits_scale",
            "bar_shown",
            "map_scale",
            "enemy_bars",
        ],
    ),
    (
        "Aiming",
        &[
            "crosshair",
            "crosshair_distance",
            "crosshair_size",
            "aim_laser",
        ],
    ),
    (
        "Forearm HUD",
        &[
            "wrist_hud",
            "wrist_back",
            "vitals_lift",
            "wrist_tilt",
            "wrist_hidden",
            "vitals_roll",
            "vitals_turn",
            "vitals_length",
        ],
    ),
    (
        "Commlink (buttons on the forearm)",
        &[
            "commlink",
            "commlink_rest",
            "commlink_solid",
            "commlink_color",
            "commlink_size",
            "commlink_back",
            "commlink_lift",
            "commlink_roll",
            "commlink_map",
            "commlink_map_up",
            "commlink_map_solid",
            "commlink_beam",
            "commlink_drop",
        ],
    ),
    (
        "Utility belt and shield buttons",
        &[
            "belt",
            "belt_take",
            "belt_jab",
            "belt_out",
            "belt_up",
            "shield_buttons",
        ],
    ),
    (
        "Consoles (terminals, slicing, camera feeds, pazaak)",
        &[
            "terminal_width",
            "terminal_distance",
            "terminal_down",
            "terminal_angle",
        ],
    ),
    (
        "Conversations (with flat_scenes = 0)",
        &[
            "talk_first_person",
            "talk_column",
            "talk_scale",
            "talk_right",
            "talk_down",
            "talk_turn",
            "talk_alpha",
        ],
    ),
    (
        "Body",
        &[
            "full_body",
            "own_idle",
            "body_scale",
            "shoulder_width",
            "body_back",
            "body_follow",
            "torso_twist",
        ],
    ),
    (
        "Arms",
        &[
            "arm_scale",
            "arm_length",
            "elbow_lag",
            "elbow_out",
            "forearm_length",
            "elbow_follow",
            "forearm_twist",
        ],
    ),
    (
        "Hands",
        &[
            "own_hand",
            "hand_scale",
            "hand_back",
            "hand_up",
            "hand_roll",
            "hands_collide",
        ],
    ),
    (
        "Two-handed grip and hilts",
        &[
            "two_hands",
            "two_hand_pivot",
            "hilt_slide",
            "hilt_turn",
            "melee_hilt_turn",
            "left_grip_turn",
            "staff_single_slide",
            "staff_grip_in",
            "staff_left_roll",
            "staff_left_tilt",
            "staff_single_left_slide",
            "staff_single_left_out",
        ],
    ),
    (
        "Guns and grenades",
        &[
            "gun_pitch",
            "gun_down",
            "gun_out",
            "grenade_full_speed",
            "grenade_most",
            "grenade_out",
            "grenade_side",
        ],
    ),
    (
        "VR combat",
        &[
            "one_to_one",
            "swing_speed",
            "saber_angle",
            "saber_throw_speed",
            "saber_throw_lift",
            "blade_cut_speed",
            "blade_stroke_gap",
            "hit_rumble",
            "blade_marks",
        ],
    ),
    (
        "Drawing by hand",
        &[
            "grip_draw",
            "grip_zone",
            "grip_rumble",
            "grip_hip_right",
            "grip_hip_up",
            "grip_hip_back",
            "grip_shoulder_right",
            "grip_shoulder_up",
            "grip_shoulder_back",
            "grip_each",
            "grip_any_hand",
            "grip_hip2_right",
            "grip_hip2_up",
            "grip_hip2_back",
            "grip_shoulder2_right",
            "grip_shoulder2_up",
            "grip_shoulder2_back",
        ],
    ),
    (
        "Blaster bolts",
        &[
            "bolt_blocking",
            "bolt_any",
            "bolt_width",
            "bolt_width_adv",
            "bolt_width_master",
            "bolt_below",
            "bolt_reflect_2",
            "bolt_reflect_3",
            "bolt_debug",
        ],
    ),
    (
        "Your own two blades",
        &[
            "blades_collide",
            "blades_collide_speed",
            "blades_part_speed",
            "own_blade_sparks",
            "own_blade_clang",
        ],
    ),
    (
        "Swing sounds",
        &[
            "swing_sound",
            "swing_sound_distance",
            "saber_sound_gap",
            "melee_sound_gap",
            "fist_sound_gap",
        ],
    ),
    (
        "Saber locks",
        &[
            "lock_chance",
            "lock_pose",
            "lock_view",
            "lock_pull",
            "lock_push",
            "lock_foe_rate",
            "lock_delay",
        ],
    ),
    (
        "Calm foes",
        &[
            "calm_foes",
            "foe_walk_distance",
            "foe_circling",
            "foe_chain",
            "foe_swing_speed",
            "foe_retreat_min",
            "foe_retreat_max",
            "foe_rest_scale",
            "foe_rest_min",
        ],
    ),
    ("Force gestures", &["force_gestures", "gesture_distance"]),
];

/// The file as written when missing: every setting at its default, with
/// what it does.
pub fn defaults_file() -> String {
    laid_out(&VrSettings::default(), &ForceGestures::default())
}

/// The whole file in chapters, holding `settings` and `gestures`.
pub fn laid_out(settings: &VrSettings, gestures: &ForceGestures) -> String {
    let mut text = format!(
        "{LAYOUT}\n\
         # Saved changes apply at once, while the game runs.\n\
         # Delete a line to go back to its default; delete the file to get it back whole.\n"
    );
    for (_, line) in key_lines(settings, gestures) {
        text.push_str(&line);
    }
    text
}

/// Each key's name and its lines in the file (a chapter's heading before
/// its first, what it does, then the key and its value), in chapter order;
/// the gestures' last, the powers they may name before them.
fn key_lines(settings: &VrSettings, gestures: &ForceGestures) -> Vec<(String, String)> {
    let mut settings = *settings;
    let mut lines = Vec::new();
    for (title, names) in CHAPTERS {
        for (n, name) in names.iter().enumerate() {
            let Some(key) = KEYS.iter().find(|key| key.name == *name) else {
                continue;
            };
            let mut line = String::new();
            if n == 0 {
                line.push_str(&format!("\n\n[{title}]\n"));
            }
            let value = *(key.field)(&mut settings);
            line.push_str(&format!("\n# {}\n{} = {value}\n", key.about, key.name));
            lines.push((key.name.to_string(), line));
        }
    }
    for (n, (name, _)) in GESTURES.iter().enumerate() {
        let mut line = String::new();
        if n == 0 {
            line.push_str(
                "\n# Which power each gesture casts: hold the left stick pressed in and move\n\
                 # your left hand forward, back, left, right, up or down (the highest tier of\n\
                 # the power your character can use; end the name with ! to keep to that tier\n\
                 # exactly, e.g. shock!; none for nothing). The powers, each family from its\n\
                 # lowest tier up:\n",
            );
            for family in super::powers::listed() {
                line.push_str(&format!("#   {family}\n"));
            }
        }
        line.push_str(&format!(
            "\n# The power a hand moved {} casts.\n{name} = {}\n",
            &name[8..],
            gestures.ways[n]
        ));
        lines.push((name.to_string(), line));
    }
    lines
}

/// The gestures' keys, by way (`ForceGestures::ways`'s order), and the
/// powers they name at first.
pub const GESTURES: [(&str, &str); 6] = [
    ("gesture_forward", "shock"),
    ("gesture_back", "burst of speed"),
    ("gesture_left", "stun"),
    ("gesture_right", "force aura"),
    ("gesture_up", "cure"),
    ("gesture_down", "none"),
];

/// The powers the Force gestures name (`GESTURES`), as the file has them.
#[derive(Resource, Debug, Clone, PartialEq)]
pub struct ForceGestures {
    pub ways: [String; 6],
}

impl Default for ForceGestures {
    fn default() -> Self {
        ForceGestures {
            ways: GESTURES.map(|(_, default)| default.to_string()),
        }
    }
}

/// The gestures `text` names, over their defaults.
pub fn read_gestures(text: &str) -> ForceGestures {
    let mut gestures = ForceGestures::default();
    for line in text.lines() {
        let line = line.split(['#', ';']).next().unwrap_or("").trim();
        let Some((name, value)) = line.split_once('=') else {
            continue;
        };
        if let Some(at) = GESTURES.iter().position(|(key, _)| *key == name.trim()) {
            gestures.ways[at] = value.trim().to_string();
        }
    }
    gestures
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
    key_lines(&VrSettings::default(), &ForceGestures::default())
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
        // The retired button keys (0020 to 0023), and the gestures' words
        // (`read_gestures`).
        if name.starts_with("bind_")
            || RETIRED.contains(&name)
            || GESTURES.iter().any(|(key, _)| *key == name)
        {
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
            .init_resource::<ForceGestures>()
            .insert_resource(Watched {
                path: PathBuf::from(FILE),
                read_at: None,
                // Looked at on the first frame.
                since: LOOK_EVERY,
            })
            .add_systems(PreUpdate, (watch, tune).chain())
            .add_systems(
                Update,
                menu.in_set(Menu)
                    .after(crate::ui_view::Stepped)
                    .before(crate::settings::apply),
            );
    }
}

/// The VR pages' menu system: what reads their intents first (the
/// Controls page) goes before it.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub(super) struct Menu;

/// The options' prefix for vr.ini's keys (`vr.<key>`), and the start of
/// the VR pages' names (`ui::screens::options`, `options_vr*`).
const MENU_PREFIX: &str = "vr.";

/// The Weapons page's Reset zones button (`vr.grip_zones_reset`) and the
/// keys it puts back.
const ZONES_RESET: &str = "grip_zones_reset";
const ZONE_KEYS: [&str; 12] = [
    "grip_hip_right",
    "grip_hip_up",
    "grip_hip_back",
    "grip_shoulder_right",
    "grip_shoulder_up",
    "grip_shoulder_back",
    "grip_hip2_right",
    "grip_hip2_up",
    "grip_hip2_back",
    "grip_shoulder2_right",
    "grip_shoulder2_up",
    "grip_shoulder2_back",
];
const MENU_PAGES: &str = "options_vr";

/// The options' VR pages and vr.ini kept as one, both ways: a change on a
/// page (`Intent::Setting("vr.<key>", value)`, taken before the game's own
/// settings see it) sets the key, clamped to its range, and writes vr.ini
/// whole (laid out, `laid_out`), which the watcher then does not read back;
/// a page's Default puts its keys back. Every key is shown to the pages as
/// `vr.<key>` in the screens' settings, with its words for their
/// description box, whenever it changed (on a page or in vr.ini by hand).
fn menu(
    mut intents: ResMut<crate::ui_view::UiIntents>,
    (mut settings, mut gestures): (ResMut<VrSettings>, ResMut<ForceGestures>),
    mut watched: ResMut<Watched>,
    ui: Option<ResMut<crate::ui_view::Ui>>,
) {
    let mut changed = false;
    intents.0.retain(|intent| {
        let ui::intent::Intent::Setting(key, value) = intent else {
            return true;
        };
        if key == "reset" && value.starts_with(MENU_PAGES) {
            if value == UNLISTED_PAGE {
                for entry in KEYS.iter().filter(|entry| UNLISTED.contains(&entry.name)) {
                    *(entry.field)(&mut settings) = entry.default;
                    changed = true;
                }
            }
            for wanted in ui::screens::options::page_keys(value) {
                if let Some(entry) = wanted
                    .strip_prefix(MENU_PREFIX)
                    .and_then(|name| KEYS.iter().find(|entry| entry.name == name))
                {
                    *(entry.field)(&mut settings) = entry.default;
                    changed = true;
                }
                if let Some(n) = (wanted.strip_prefix(MENU_PREFIX))
                    .and_then(|name| GESTURES.iter().position(|(key, _)| *key == name))
                    && gestures.ways[n] != GESTURES[n].1
                {
                    gestures.ways[n] = GESTURES[n].1.to_string();
                    changed = true;
                }
            }
            return false;
        }
        let Some(name) = key.strip_prefix(MENU_PREFIX) else {
            return true;
        };
        // The Weapons page's Reset zones: the zones of drawing by hand back
        // where they start (`draw_zones`).
        if name == ZONES_RESET {
            for entry in KEYS.iter().filter(|entry| ZONE_KEYS.contains(&entry.name)) {
                if *(entry.field)(&mut settings) != entry.default {
                    *(entry.field)(&mut settings) = entry.default;
                    changed = true;
                }
            }
            return false;
        }
        // A gesture's power: the row steps through the menu's choices.
        if let Some(n) = GESTURES.iter().position(|(key, _)| *key == name) {
            let choice = (value.trim().parse::<usize>().ok())
                .and_then(|at| ui::screens::options::VR_GESTURE_CHOICES.get(at));
            if let Some(word) = choice
                && gestures.ways[n] != *word
            {
                gestures.ways[n] = word.to_string();
                changed = true;
            }
            return false;
        }
        if let (Some(entry), Ok(number)) = (
            KEYS.iter().find(|entry| entry.name == name),
            value.trim().parse::<f32>(),
        ) {
            let number = number.clamp(entry.range.0, entry.range.1);
            if *(entry.field)(&mut settings) != number {
                *(entry.field)(&mut settings) = number;
                changed = true;
            }
        }
        false
    });
    if changed {
        match std::fs::write(&watched.path, laid_out(&settings, &gestures)) {
            Ok(()) => {
                watched.read_at = std::fs::metadata(&watched.path)
                    .and_then(|meta| meta.modified())
                    .ok();
                info!(target: "vr", path = ?watched.path, "settings changed in the menu, written");
            }
            Err(error) => {
                warn!(target: "vr", path = ?watched.path, %error, "settings from the menu not written")
            }
        }
    }
    let Some(mut ui) = ui else {
        return;
    };
    let mut shown = false;
    if !ui.vm.vr {
        ui.vm.vr = true;
    }
    let belt = settings.belt >= 0.5;
    if ui.vm.belt != belt {
        ui.vm.belt = belt;
    }
    let mut now = *settings;
    for entry in &KEYS {
        let key = format!("{MENU_PREFIX}{}", entry.name);
        let value = menu_value(*(entry.field)(&mut now));
        if ui.vm.settings.get(&key) != Some(&value) {
            ui.vm.settings.insert(key.clone(), value);
            shown = true;
        }
        // Looked up first: an entry asked for mutably would mark the
        // screens changed every frame.
        #[allow(clippy::map_entry)]
        if !ui.vm.setting_help.contains_key(&key) {
            ui.vm.setting_help.insert(key, entry.about.to_string());
        }
    }
    for (n, (name, _)) in GESTURES.iter().enumerate() {
        let key = format!("{MENU_PREFIX}{name}");
        let value = gesture_choice(&gestures.ways[n]).to_string();
        if ui.vm.settings.get(&key) != Some(&value) {
            ui.vm.settings.insert(key.clone(), value);
            shown = true;
        }
        #[allow(clippy::map_entry)]
        if !ui.vm.setting_help.contains_key(&key) {
            let way = name.trim_start_matches("gesture_");
            ui.vm.setting_help.insert(
                key,
                format!(
                    "The Force power cast when you hold the left stick in and move your left hand {way}. Your character casts the strongest of that power it knows (Shock: Force Lightning, then Force Storm, once learned); None casts nothing. To cast a weaker one on purpose, write it in vr.ini with \"exact\" before its name (gesture_{way} = exact shock); the menu then shows its power's line."
                ),
            );
        }
    }
    if shown {
        ui.settings_revision = ui.settings_revision.wrapping_add(1);
    }
}

/// The menu's choice (`VR_GESTURE_CHOICES`' index) for a gesture's words:
/// the choice of the same family; 0 (none) for none or an unknown word.
fn gesture_choice(words: &str) -> usize {
    let Some(family) = super::powers::family_of(words) else {
        return 0;
    };
    (ui::screens::options::VR_GESTURE_CHOICES.iter())
        .position(|choice| super::powers::family_of(choice) == Some(family))
        .unwrap_or(0)
}

/// A key's value as the options' pages read it: as short as it goes
/// (`1`, `0.05`, `22.5`).
fn menu_value(value: f32) -> String {
    let rounded = (value * 10_000.0).round() / 10_000.0;
    let text = format!("{rounded}");
    if text == "-0" { "0".into() } else { text }
}

/// The file read again when it changed (written first when missing).
fn watch(
    time: Res<Time>,
    mut watched: ResMut<Watched>,
    mut settings: ResMut<VrSettings>,
    mut gestures: ResMut<ForceGestures>,
) {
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
    // A file from before the chapters, laid out again with its values (the
    // old one kept beside it).
    let text = if text.starts_with(LAYOUT) {
        text
    } else {
        let again = laid_out(&read(&text).0, &read_gestures(&text));
        let old = watched.path.with_extension("ini.old");
        let written =
            std::fs::write(&old, &text).and_then(|()| std::fs::write(&watched.path, &again));
        match written {
            Ok(()) => {
                info!(target: "vr", path = ?watched.path, ?old, "settings laid out in chapters")
            }
            Err(error) => {
                warn!(target: "vr", path = ?watched.path, %error, "settings not laid out again")
            }
        }
        again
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
    let named = read_gestures(&text);
    if *gestures != named {
        info!(target: "vr", ways = ?named.ways, "force gestures read");
        *gestures = named;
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
fn tune(settings: Res<VrSettings>, mut tuning: ResMut<vr::VrTuning>) {
    if !settings.is_changed() {
        return;
    }
    let wanted = vr::VrTuning {
        panel_distance: settings.panel_distance,
        panel_width: settings.panel_width,
        snap_degrees: settings.snap_degrees,
        smooth_degrees: settings.smooth_turn,
        world_scale: settings.world_scale,
        pointer_steady: settings.pointer_steady,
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
    fn every_key_is_in_one_chapter() {
        for key in &KEYS {
            let n = CHAPTERS
                .iter()
                .flat_map(|(_, names)| names.iter())
                .filter(|name| **name == key.name)
                .count();
            assert_eq!(n, 1, "{}", key.name);
        }
        let named = CHAPTERS.iter().map(|(_, names)| names.len()).sum::<usize>();
        assert_eq!(named, KEYS.len());
    }

    #[test]
    fn an_older_file_laid_out_again_keeps_its_values() {
        let older = "panel_distance = 1.7\nmelee_turn = 90\ngesture_up = shock!\n";
        let again = laid_out(&read(older).0, &read_gestures(older));
        assert!(again.starts_with(LAYOUT));
        assert!(again.contains("\n[Menu panel and HUD]\n"), "{again}");
        assert_eq!(read(&again).0.panel_distance, 1.7);
        assert_eq!(read_gestures(&again).ways[4], "shock!");
        assert!(!again.contains("melee_turn"));
        assert!(read(&again).1.is_empty());
        assert!(missing(&again).is_empty());
    }

    #[test]
    fn every_gesture_choice_names_a_power_and_shows_back_as_itself() {
        for (at, choice) in ui::screens::options::VR_GESTURE_CHOICES.iter().enumerate() {
            assert_eq!(gesture_choice(choice), at, "{choice}");
            assert_eq!(
                crate::vr_view::powers::named(choice).is_some(),
                at != 0,
                "{choice}"
            );
        }
        assert_eq!(gesture_choice("force lightning"), gesture_choice("shock"));
        assert_eq!(gesture_choice("exact master heal"), gesture_choice("cure"));
        assert_eq!(gesture_choice("nonsense"), 0);
        for (key, default) in GESTURES {
            let on_page = ui::screens::options::page_keys("options_vr_gestures");
            assert!(
                on_page.contains(&format!("{MENU_PREFIX}{key}").as_str()),
                "{key}"
            );
            assert_ne!(gesture_choice(default) == 0, default != "none", "{key}");
        }
    }

    #[test]
    fn every_key_is_on_a_vr_options_page_and_its_numbers_are_shown_as_written() {
        let on_pages: Vec<&str> = ui::screens::options::vr_pages()
            .into_iter()
            .flat_map(ui::screens::options::page_keys)
            .collect();
        // The zones' places are set by the hand and by Reset zones.
        assert!(on_pages.contains(&"vr.grip_zones_reset"));
        let listed =
            |entry: &&Key| !ZONE_KEYS.contains(&entry.name) && !UNLISTED.contains(&entry.name);
        for name in UNLISTED {
            assert!(KEYS.iter().any(|entry| entry.name == name), "{name}");
            assert!(!on_pages.contains(&format!("{MENU_PREFIX}{name}").as_str()));
        }
        for entry in KEYS.iter().filter(listed) {
            let key = format!("{MENU_PREFIX}{}", entry.name);
            assert!(on_pages.contains(&key.as_str()), "{key} on no page");
        }
        assert_eq!(menu_value(1.0), "1");
        assert_eq!(menu_value(0.05), "0.05");
        assert_eq!(menu_value(22.5), "22.5");
        assert_eq!(menu_value(-0.0), "0");
        assert_eq!(menu_value(0.1 + 0.2), "0.3");
    }

    #[test]
    fn the_arms_stretch_but_where_they_keep_the_characters_length() {
        assert_eq!(read("").0.arm_stretch(), STRETCH);
        // An older build's file: automatic, whatever stretch it had.
        let (older, unread) = read("arm_stretch = 1\narm_length = 0\n");
        assert!(unread.is_empty() && older.arm_stretch() == STRETCH);
        assert_eq!(read("arm_length = -1").0.arm_stretch(), 1.0);
        assert_eq!(read("arm_length = 0.6").0.arm_stretch(), STRETCH);
    }

    #[test]
    fn a_layout_2_file_is_laid_out_again_in_the_new_chapters() {
        let older = "# kjk VR settings (layout 2).\n[View and turning]\nown_idle = 1\nenemy_bars = 0.5\nwrist_parallel = 0\nwrist_steady = 1\n";
        assert!(!older.starts_with(LAYOUT));
        let (settings, unread) = read(older);
        assert!(unread.is_empty(), "{unread:?}");
        let again = laid_out(&settings, &read_gestures(older));
        assert_eq!(read(&again).0.own_idle, 1.0);
        assert_eq!(read(&again).0.enemy_bars, 0.5);
        let body = again.find("\n[Body]\n").unwrap();
        assert!(again.find("own_idle =").unwrap() > body);
    }

    #[test]
    fn the_retired_button_keys_are_skipped_quietly() {
        let (settings, unread) =
            read("bind_a = jump\nbind_b = fly\nmelee_turn = 3\nterminal_scale = 1\n");
        assert_eq!(settings, VrSettings::default());
        assert!(unread.is_empty(), "{unread:?}");
    }

    #[test]
    fn an_older_file_gets_the_keys_it_lacks() {
        let older = "panel_distance = 1.5\n# saber_angle = 3\n";
        let added = missing(older);
        assert!(!added.contains("panel_distance ="), "{added}");
        assert!(added.contains("\nsaber_angle = 60\n"), "{added}");
        assert!(added.contains("\nswing_speed = 2\n"), "{added}");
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
