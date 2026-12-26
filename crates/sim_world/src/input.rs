//! Per-seat commands and button/hold bit flags shared across `sim` and combat crates.

/// A party slot, from 0.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Seat(pub u8);

/// How many seats there can be: every value of a `Seat`.
pub const SEATS: usize = 256;

/// One seat's command for one tick, shaped like JA's user command
/// (`usercmd_t`): where the player looks, signed axes from -127 to 127
/// (up jumps, down crouches) and button bits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Command {
    /// Pitch, yaw and roll as JA sends them: 65 536 to the turn, pitch
    /// positive looking down, yaw positive turning left (from +X).
    pub angles: [i16; 3],
    pub forward: i8,
    pub right: i8,
    pub up: i8,
    pub buttons: u16,
    /// Which weapon to hold (JA's `weapon`): 0 the right hand's, 1 the left
    /// hand's (or a second saber).
    pub weapon: u8,
    /// Which power the force button uses (JA's `forcesel`): a `spells.2da`
    /// row the character knows, or 0 for none.
    pub force: u16,
    /// The player's answer to its conversation (`script::dialogue::answer`):
    /// held until the next one; the authority answers when its count moves.
    pub reply: u8,
    /// Where the line through the middle of the player's screen runs, off
    /// the third-person one (`combat::mind::crosshair`), across the view,
    /// in `mind::AIM_STEP`s along x, y and z: none for JA's third-person
    /// camera, the eyes' drawn place for the player's own eyes
    /// (`mind::aim_for`). Its shots go where that line meets.
    pub aim: [i8; 3],
    /// Bits held beyond `buttons` (`holds`): the duel modes' block and
    /// kick (`saber::duel`), and a blaster's aim and feat attack.
    pub holds: u16,
    /// The aiming hand of a player who aims with a tracked hand (VR):
    /// where it is and where it points (`HandAim`). None for everyone
    /// else, whose shots go along the view. Live only: neither snapshots
    /// nor replays keep it yet (the fork's prototype, `docs` of the VR
    /// fork: `vr-6dof-combat.md`).
    pub hand: Option<HandAim>,
    /// The left hand's, as `hand` is the right's: a pair of pistols fires
    /// the left one's shots from it (`combat_action::fire`).
    pub left_hand: Option<HandAim>,
    /// The blades of a player who holds them in tracked hands (VR's 1:1
    /// blades), by the holder's blade slots (`saber::blades::slots`: the
    /// first the right hand's, or a staff's first; the second a staff's
    /// other end, or the left hand's): each blade's start and the way it
    /// runs. A blade sent is placed there, not where the animation holds it,
    /// and cuts as fast as it moves (`combat_action::sabers`). Live only, as
    /// `hand`.
    pub blades: [Option<HandAim>; 2],
    /// A throw made by a tracked hand's swing (the VR fork's gesture
    /// grenade or saber throw): the grenade the attack button lets go
    /// leaves from its point along its way, at its strength rather than the
    /// charge's. Live only, as `hand`.
    pub throw: Option<Throw>,
    /// Extra held input bits (Phase 2B.2): bits 0..16 are reserved for
    /// first-party inputs (Phase 2C vehicles), and bits 16..64 (48 bits) are
    /// assigned to mods' `held` inputs at profile mount.
    pub extra: u64,
}

/// A thrown grenade's start, way and strength (`Command::throw`): the
/// hand's point and the swing's way as a `HandAim`, and the strength of the
/// throw out of 255 (the charge's 0 to 1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Throw {
    pub aim: HandAim,
    pub strength: u8,
}

impl Throw {
    /// Its strength as a charge's (0 to 1).
    pub fn charge(&self) -> f32 {
        f32::from(self.strength) / 255.0
    }
}

/// A tracked aiming hand: its point off the crosshair point in
/// `muzzle::AIM_STEP`s along the game's x, y and z, and its pitch and yaw
/// as the command's angles are (65 536 to the turn, pitch positive looking
/// down, yaw positive turning left from +X). A player's shots leave from
/// that point along those angles.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct HandAim {
    pub from: [i8; 3],
    pub angles: [i16; 2],
}

impl HandAim {
    /// Its pitch and yaw, degrees, as a view (no roll).
    pub fn view(&self) -> [f32; 3] {
        let degrees = |short: i16| f32::from(short) * 360.0 / 65_536.0;
        [degrees(self.angles[0]), degrees(self.angles[1]), 0.0]
    }

    /// Its point, off `crosshair` (units).
    pub fn point(&self, crosshair: [f32; 3]) -> [f32; 3] {
        let step = crate::muzzle::AIM_STEP;
        std::array::from_fn(|i| crosshair[i] + f32::from(self.from[i]) * step)
    }
}

impl Command {
    /// This command's view, view-state flags (`KEEP_OUT`, `LOWERED`, `EYES`)
    /// and selections (weapon, power, answer) with nothing moved or pressed:
    /// a seat that is there but sends nothing.
    #[inline]
    pub fn idle(&self) -> Command {
        Command {
            angles: self.angles,
            weapon: self.weapon,
            force: self.force,
            reply: self.reply,
            aim: self.aim,
            holds: self.holds & (holds::KEEP_OUT | holds::LOWERED | holds::EYES | holds::OWN),
            ..Command::default()
        }
    }

    /// Presses the weapon's other mode, whatever is in hand: the alternate
    /// attack and a blaster's feat attack.
    #[inline]
    pub fn other_mode(&mut self) {
        self.buttons |= buttons::ALT_ATTACK;
        self.holds |= holds::FEAT;
    }

    /// Whether this command holds an attack: [Attack], [Alt attack], a
    /// blaster's [Feat attack], or a bare-handed [Grab].
    #[inline]
    pub fn attacks(&self) -> bool {
        self.buttons & (buttons::ATTACK | buttons::ALT_ATTACK) != 0
            || self.holds & (holds::FEAT | holds::GRAB | holds::OFF_FIRE) != 0
    }

    /// Lets go of every attack: [Attack] and [Alt attack], a blaster's
    /// [Feat attack], a bare-handed [Grab], and [Aim], which raises the gun.
    #[inline]
    pub fn drop_attacks(&mut self) {
        self.buttons &= !(buttons::ATTACK | buttons::ALT_ATTACK);
        self.holds &= !(holds::FEAT | holds::AIM | holds::GRAB);
    }

    /// Turns this command into a walk. It holds the walking button, and its
    /// axes are cut to the walk axis JA's client sends with it
    /// (`minds.tasks.walk_axis`). JA's movement lets the button go with
    /// fuller axes.
    #[inline]
    pub fn walk(&mut self) {
        self.walk_with_rules(&rules::DEFAULTS);
    }

    /// [`Self::walk`] reading a live [`rules::RuleBook`].
    #[inline]
    pub fn walk_with_rules(&mut self, book: &rules::RuleBook) {
        let most = book.minds.tasks.walk_axis;
        self.buttons |= buttons::WALKING;
        self.forward = self.forward.clamp(-most, most);
        self.right = self.right.clamp(-most, most);
    }
}

/// Button bits of `Command::buttons`, JA's where JA has them.
pub mod buttons {
    /// Fire, or swing (`BUTTON_ATTACK`).
    pub const ATTACK: u16 = 1;
    /// The weapon's other mode (`BUTTON_ALT_ATTACK`).
    pub const ALT_ATTACK: u16 = 1 << 7;
    /// Walk instead of run (`BUTTON_WALKING`; JA's client sends it with
    /// axes of 64).
    pub const WALKING: u16 = 1 << 4;
    /// Use what the player looks at (`BUTTON_USE`): open a door, go
    /// through one that leads out.
    pub const USE: u16 = 1 << 5;
    /// Use held without using what it faces: what revives a downed party
    /// member ahead (`world::falls`; `USE` alone does not). A revive
    /// chosen in the target block holds it (`target::Reviving`), as does
    /// `--moves`' `use` (`moves::USE`). The use key's press is the
    /// target's chosen action (`Action::Use`,
    /// `docs/UI.md`).
    pub const USE_HELD: u16 = 1 << 8;
    /// Grip (`BUTTON_FORCEGRIP`).
    pub const FORCE_GRIP: u16 = 1 << 6;
    /// The selected power (`BUTTON_FORCEPOWER`).
    pub const FORCE_POWER: u16 = 1 << 9;
    /// Lightning (`BUTTON_FORCE_LIGHTNING`).
    pub const FORCE_LIGHTNING: u16 = 1 << 10;
    /// Drain (`BUTTON_FORCE_DRAIN`).
    pub const FORCE_DRAIN: u16 = 1 << 11;
    /// The next saber style, on a press: JA's `saberAttackCycle` console
    /// command, carried with the command so it replays and predicts.
    pub const SABER_STYLE: u16 = 1 << 12;
    /// Charge a grenade while held, throw it on release (JA throws its
    /// thermal detonator as a weapon; here grenades are KOTOR's items, on a
    /// button of their own).
    pub const GRENADE: u16 = 1 << 13;
    /// Use a healing item: an antidote while poisoned or weakened, else
    /// the first medpac (a droid: repair kit) or squad stim carried (JA's
    /// bacta is a holdable item; KOTOR's are consumables, `combat::items`).
    pub const MEDPAC: u16 = 1 << 14;
    /// Put up the first energy shield carried.
    pub const SHIELD: u16 = 1 << 15;
    /// Take the first stim carried.
    pub const STIM: u16 = 1 << 3;
    /// Turn stealth mode on or off, on a press (`world::covert`, spec S11).
    pub const STEALTH: u16 = 1 << 1;
    /// Lay the best trap kit the party carries that the character can set
    /// at the character's feet, on a press (`traps::best_kit`, spec S9).
    pub const LAY_MINE: u16 = 1 << 2;
}

/// Bits of `Command::holds`: the buttons beyond JA's. The duel modes add
/// block and kick (`saber::duel`). Blasters add aim and the feat attack.
pub mod holds {
    /// Hold the blade up to block (the duel modes' block button); held
    /// with attack, the block faces the way the player moves. Held while
    /// running, it blocks at the normal run speed.
    pub const BLOCK: u16 = 1;
    /// Kick with any weapon in hand, on a press (the duel modes).
    pub const KICK: u16 = 1 << 1;
    /// Hold a blaster up to aim.
    pub const AIM: u16 = 1 << 2;
    /// A blaster's feat attack.
    pub const FEAT: u16 = 1 << 3;
    /// Fire a wrist launcher's dart or rocket.
    pub const LAUNCHER: u16 = 1 << 4;
    /// Grab the enemy in front with bare hands.
    pub const GRAB: u16 = 1 << 5;
    /// A creature fights an enemy whose blade is held in a tracked hand
    /// (the VR fork's): its attacks play slower and chain less
    /// (`ai.blades.calm`). A mind's, never a player's.
    pub const CALM: u16 = 1 << 6;
    /// Keep the weapon in hand out. The view holds this for its player's
    /// own character, in first and in third person. A weapon that is out
    /// then stays out after a fight, as if its player had drawn it
    /// (`combat::Sheath::Drawn`), until the holster key puts it away.
    pub const KEEP_OUT: u16 = 1 << 8;
    /// Hold the weapon in hand low (the low ready). The view holds this for
    /// its player's own character from a tap of the draw or holster key
    /// until the player aims, attacks, blocks or taps the key again
    /// (`game::holster_view`). A gun is held low before the body (the view's
    /// pose). A blade stays in hand unlit: a lightsaber turns off, and any
    /// other blade is held as it is before a fight. A press of an attack
    /// lights the blade at once, as in Stealth Mode (`motion::weapon`).
    pub const LOWERED: u16 = 1 << 9;
    /// The player looks through the character's own eyes, in first person.
    /// The view holds this in every command of its player's own character
    /// while it does (`game::play_view`). A gun raised to the eye then fires
    /// from the line through the middle of the screen, under which the view
    /// holds the gun, rather than from beside the eyes
    /// (`sim_world::muzzle::shot_muzzle`).
    pub const EYES: u16 = 1 << 10;
    /// The player draws each hand's weapon by itself (the VR fork's
    /// `vr_view::draw_each`). Only the weapons drawn (`OWN_MAIN`, `OWN_OFF`)
    /// are then in hand: the others count as an unworn weapon does
    /// (`script::items::State::hold_own`), and a hand with none is empty.
    pub const OWN_HANDS: u16 = 1 << 11;
    /// With `OWN_HANDS`: the active set's right hand weapon is drawn.
    pub const OWN_MAIN: u16 = 1 << 12;
    /// With `OWN_HANDS`: the active set's left hand weapon is drawn. Drawn
    /// alone, it fights as the main weapon.
    pub const OWN_OFF: u16 = 1 << 13;
    /// With `OWN_HANDS` and two guns drawn: fire the left one. The attack
    /// button fires the right one only.
    pub const OFF_FIRE: u16 = 1 << 14;
    /// The player's bare hands fight as they really move (the VR fork's
    /// `vr_view::gestures`): the attack button throws no punch of the
    /// character's. While it is held, each hand that swings is sent as a
    /// blade (`Command::blades`: where it is and the way it goes), and hits
    /// whom it meets (`combat_action::strikes`).
    pub const OWN_FISTS: u16 = 1 << 15;
    /// What `OWN_HANDS` says is drawn.
    pub const OWN: u16 = OWN_HANDS | OWN_MAIN | OWN_OFF;

    /// The weapons a player who draws each by itself has drawn, right and
    /// left; none for everyone else.
    #[inline]
    pub fn own_hands(holds: u16) -> Option<[bool; 2]> {
        (holds & OWN_HANDS != 0).then_some([holds & OWN_MAIN != 0, holds & OWN_OFF != 0])
    }
}

#[cfg(test)]
mod hand_tests {
    use super::*;

    #[test]
    fn a_hand_points_where_its_angles_say_from_its_offset() {
        let hand = HandAim {
            from: [2, -4, 6],
            angles: [-8_192, 16_384],
        };
        let [pitch, yaw, roll] = hand.view();
        assert!((pitch + 45.0).abs() < 1e-3, "looks up 45: {pitch}");
        assert!((yaw - 90.0).abs() < 1e-3, "turned left 90: {yaw}");
        assert_eq!(roll, 0.0);
        let step = crate::muzzle::AIM_STEP;
        assert_eq!(
            hand.point([10.0, 20.0, 30.0]),
            [10.0 + 2.0 * step, 20.0 - 4.0 * step, 30.0 + 6.0 * step]
        );
    }
}
