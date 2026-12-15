//! First-person conversations (the VR fork's, `talk_first_person`): the
//! player keeps its own eyes through a conversation it takes part in, in
//! place of the game's cut cameras, and those who take part look at it.
//!
//! Told apart from a scene the player only watches, where the game's cameras
//! stay, by what the conversation and the world say (`Immersive::decide`):
//! - once, as a conversation first shows: a staged one (`Dlg::staged`: an
//!   animated cut, or bodies moved onto a stunt's marks) is a film; so is
//!   one with no reply with words ahead, whatever its conditions, since the
//!   player has nothing to say in it. Every conversation has a "PC", also
//!   the scenes the player is far from, so that alone says nothing;
//! - at each line: the player's body must be there. It is alive and not
//!   hidden, one of the line's other two (speaker, listener) is near it,
//!   and the game's own camera does not film a place far from it. A
//!   conversation that cuts away to somewhere else is filmed for that line
//!   and comes back to the player's eyes after it.
//!
//! The player is whom the player controls: a companion while it leads.
//! Computers keep their own way (`ComputersKeepTheEyes`). Drawn only:
//! nothing here reaches the sim.

use std::collections::HashSet;

use bevy::prelude::*;
use fmt_odyssey::dlg::{Dlg, Node};
use script_ncs::vm::ObjectId;
use sim::script::dialogue::{Conversation, says_nothing};
use sim::{Instances, SimId, Snapshot};

use crate::cast;

/// How near (metres across, and up or down) one of a line's other two
/// stands for the player to be in its scene.
const NEAR_M: f32 = 12.0;
const NEAR_UP_M: f32 = 5.0;
/// The game's own camera filming from farther than this (metres) from the
/// player shows another place.
const FILMED_M: f32 = 30.0;

/// First-person conversations: present with a headset (`vr_view`).
#[derive(Resource, Default)]
pub struct Immersive {
    /// The player wants them (`talk_first_person`).
    pub wanted: bool,
    /// A conversation is seen through the player's own eyes this frame.
    pub on: bool,
    /// Where the headset's eyes are (game space, metres): what those who
    /// look at the player look at.
    pub eyes: Option<Vec3>,
    /// Who takes part but not in the line now (`onlookers`), as of the line
    /// (its conversation, when it showed, the replies up) it was read at.
    pub(crate) onlookers: Vec<SimId>,
    line: Option<(u32, u64, bool)>,
    /// The conversation last judged: its id, and why it is a film.
    talk: Option<(u32, Option<&'static str>)>,
    /// What was last logged of it: its id and why it is filmed now.
    logged: Option<(u32, Option<&'static str>)>,
}

/// Whether a reply with words may come from entry `from` on, whatever the
/// links' conditions (`silent`: a reply says nothing, and is taken by
/// itself).
fn offers_replies(dlg: &Dlg, from: u32, silent: &dyn Fn(&Node) -> bool) -> bool {
    let (mut seen, mut entries) = (HashSet::new(), vec![from]);
    while let Some(entry) = entries.pop() {
        if !seen.insert(entry) {
            continue;
        }
        let Some(node) = dlg.entries.get(entry as usize) else {
            continue;
        };
        for link in &node.links {
            let Some(reply) = dlg.replies.get(link.index as usize) else {
                continue;
            };
            if !silent(reply) {
                return true;
            }
            entries.extend(reply.links.iter().map(|link| link.index));
        }
    }
    false
}

/// Why a conversation is a film from entry `entry` on, whoever is there;
/// none for one the player has a part in.
fn film(dlg: Option<&Dlg>, entry: u32, silent: &dyn Fn(&Node) -> bool) -> Option<&'static str> {
    match dlg {
        None => Some("its file is not here"),
        Some(dlg) if dlg.staged() => Some("a staged cutscene"),
        Some(dlg) if !offers_replies(dlg, entry, silent) => Some("no replies to choose"),
        Some(_) => None,
    }
}

/// Whether `there` is near enough to `me` to share a scene (metres).
fn near(me: Vec3, there: Vec3) -> bool {
    me.truncate().distance(there.truncate()) <= NEAR_M && (me.z - there.z).abs() <= NEAR_UP_M
}

/// Why a line is filmed with the player at `me`: `others` are where its
/// other bodies stand (none known: no reason), `camera` where the game's
/// own camera would stand (metres, game space).
fn away(me: Vec3, others: &[Vec3], camera: Option<Vec3>) -> Option<&'static str> {
    if !others.is_empty() && !others.iter().any(|&there| near(me, there)) {
        return Some("its speakers are somewhere else");
    }
    camera
        .is_some_and(|camera| camera.distance(me) > FILMED_M)
        .then_some("the game films another place")
}

/// Where `id` stands (metres, game space).
fn stands(snapshot: &Snapshot, id: SimId) -> Option<Vec3> {
    let player = cast::entity(snapshot, id)?.player?;
    Some(Vec3::from_array(player.origin) * collision::UNIT)
}

impl Immersive {
    /// Whether `talk` is seen through the eyes of `me` this frame (this
    /// module's account says how it tells); `camera` is where the game's own
    /// camera would stand. Logged as it starts and as it changes.
    pub(crate) fn decide(
        &mut self,
        (snapshot, level): (&Snapshot, &sim::Level),
        talk: &Conversation,
        me: SimId,
        camera: Option<Vec3>,
    ) -> bool {
        if !self.wanted {
            return false;
        }
        let always = match self.talk {
            Some((id, why)) if id == talk.id => why,
            _ => {
                let scripts = level.scripts();
                let dlg = scripts.and_then(|scripts| scripts.dialogue(&talk.dialog));
                let silent = |reply: &Node| {
                    scripts
                        .map_or_else(|| reply.is_silent(), |scripts| says_nothing(scripts, reply))
                };
                let why = film(dlg, talk.entry, &silent);
                self.talk = Some((talk.id, why));
                why
            }
        };
        let why = always.or_else(|| {
            let there = cast::entity(snapshot, me)
                .and_then(|body| body.fighter.as_ref())
                .is_none_or(|fighter| fighter.alive() && !fighter.hidden);
            let Some(at) = stands(snapshot, me).filter(|_| there) else {
                return Some("your character is not there");
            };
            let pair = cast::line_pair(snapshot, talk);
            let others: Vec<Vec3> = [pair.speaker, pair.listener]
                .into_iter()
                .filter(|&id| id != me)
                .filter_map(|id| stands(snapshot, id))
                .collect();
            away(at, &others, camera)
        });
        if self.logged != Some((talk.id, why)) {
            self.logged = Some((talk.id, why));
            match why {
                None => info!(
                    "first-person conversation: {} through your own eyes",
                    talk.dialog
                ),
                Some(why) => info!(
                    "first-person conversation: {} entry {} filmed by the game: {why}",
                    talk.dialog, talk.entry
                ),
            }
        }
        let line = why
            .is_none()
            .then_some((talk.id, talk.shown_ms, talk.until_ms == u64::MAX));
        if self.line != line {
            self.line = line;
            self.onlookers = line.map_or_else(Vec::new, |_| onlookers(snapshot, level, talk, me));
        }
        why.is_none()
    }

    /// No conversation shows: the next is judged afresh.
    pub(crate) fn over(&mut self) {
        self.talk = None;
        self.logged = None;
        self.line = None;
        self.onlookers.clear();
    }
}

/// Those who take part in `talk` but not in its line now, to look at the
/// player `me` meanwhile: its owner and whoever its lines name as a speaker
/// or a listener, near the player and not of the party (companions look
/// where they do without this). The line's two look at each other
/// (`head_look::looks`).
fn onlookers(
    snapshot: &Snapshot,
    level: &sim::Level,
    talk: &Conversation,
    me: SimId,
) -> Vec<SimId> {
    let Some(dlg) = level
        .scripts()
        .and_then(|scripts| scripts.dialogue(&talk.dialog))
    else {
        return Vec::new();
    };
    let Some(at) = stands(snapshot, me) else {
        return Vec::new();
    };
    let tags: HashSet<String> = (dlg.entries.iter().chain(&dlg.replies))
        .flat_map(|node| [&node.speaker, &node.listener])
        .filter(|tag| !tag.is_empty())
        .map(|tag| tag.to_ascii_lowercase())
        .collect();
    let objects = Instances::in_snapshot(level, snapshot);
    let pair = cast::line_pair(snapshot, talk);
    (snapshot.entities.iter())
        .filter(|entity| {
            let id = entity.id;
            id != me
                && id != pair.speaker
                && id != pair.listener
                && !talk.lock_head.contains(&ObjectId(id.0))
                && !snapshot.in_party(entity)
                && (talk.owner == ObjectId(id.0)
                    || objects
                        .of_entity(entity)
                        .is_some_and(|data| tags.contains(&data.tag.to_ascii_lowercase())))
                && stands(snapshot, id).is_some_and(|there| near(at, there))
        })
        .map(|entity| entity.id)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use fmt_odyssey::dlg::{Call, Kind, Link, NodeFade};
    use fmt_odyssey::gff::LocString;

    fn link(index: u32) -> Link {
        Link {
            index,
            active: Call::default(),
            active2: Call::default(),
            logic: 0,
            not: false,
            not2: false,
            is_child: false,
        }
    }

    fn node(text: &str, links: &[u32]) -> Node {
        Node {
            text: LocString {
                strref: u32::MAX,
                strings: vec![(0, text.as_bytes().to_vec())],
            },
            speaker: String::new(),
            listener: String::new(),
            script: Call::default(),
            script2: Call::default(),
            vo: String::new(),
            sound: String::new(),
            delay: None,
            wait_flags: 0,
            camera_angle: 0,
            camera_id: 0,
            camera_animation: 0,
            camera_fov: 0.0,
            cam_height: 0.0,
            target_height: 0.0,
            cam_vid_effect: -1,
            fade: NodeFade::default(),
            quest: String::new(),
            quest_entry: 0,
            plot_index: -1,
            plot_xp: 0.0,
            anims: Vec::new(),
            unskippable: false,
            alien_race: 0,
            emotion: 0,
            links: links.iter().map(|&index| link(index)).collect(),
        }
    }

    fn dlg(entries: Vec<Node>, replies: Vec<Node>) -> Dlg {
        Dlg {
            entries,
            replies,
            starts: vec![link(0)],
            kind: Kind::Cinematic,
            computer: 0,
            skippable: true,
            on_end: String::new(),
            on_abort: String::new(),
            camera_model: String::new(),
            animated_cut: false,
            old_hit_check: false,
            unequip_items: false,
            unequip_headgear: false,
            stunts: Vec::new(),
            alien_race_owner: 0,
            ambient_track: String::new(),
        }
    }

    fn why(dlg: &Dlg, entry: u32) -> Option<&'static str> {
        film(Some(dlg), entry, &Node::is_silent)
    }

    /// A talk with replies later on is the player's from its first line; one
    /// whose replies are all silent, round in a loop too, is a film.
    #[test]
    fn a_conversation_with_replies_ahead_is_the_players() {
        let talk = dlg(
            vec![node("Hello.", &[0]), node("Well?", &[1])],
            vec![node("", &[1]), node("Yes.", &[])],
        );
        assert_eq!(why(&talk, 0), None);
        let looped = dlg(
            vec![node("My lord.", &[0]), node("Report.", &[1])],
            vec![node("", &[1]), node("", &[0])],
        );
        assert_eq!(why(&looped, 0), Some("no replies to choose"));
        assert!(film(None, 0, &Node::is_silent).is_some());
    }

    /// A staged scene is a film though it offers replies: its bodies are
    /// moved onto marks for its cameras.
    #[test]
    fn a_staged_scene_is_a_film() {
        let mut talk = dlg(vec![node("Wake up.", &[0])], vec![node("What?", &[])]);
        talk.stunts = vec![("player".into(), "stunt".into())];
        assert_eq!(why(&talk, 0), Some("a staged cutscene"));
        talk.stunts.clear();
        talk.animated_cut = true;
        assert_eq!(why(&talk, 0), Some("a staged cutscene"));
    }

    /// Where the line's others stand, and the game's camera, tell whether
    /// the player is in the scene.
    #[test]
    fn the_player_must_be_in_the_scene() {
        let me = Vec3::new(10.0, 10.0, 0.0);
        let by = me + Vec3::X * 2.0;
        let far = me + Vec3::X * 80.0;
        let below = me - Vec3::Z * 9.0;
        assert_eq!(away(me, &[by], Some(by)), None);
        assert_eq!(away(me, &[by, far], None), None);
        assert_eq!(away(me, &[], None), None);
        assert!(away(me, &[far], Some(by)).is_some());
        assert!(away(me, &[below], None).is_some());
        assert!(away(me, &[by], Some(far)).is_some());
    }

    /// An onlooker turns its head as far as it goes, not for a player
    /// behind it.
    #[test]
    fn an_onlooker_is_not_wrung_round() {
        let turns = |to: Vec3| crate::head_look::onlooker_turns(Vec3::ZERO, 0.0, to, 60.0);
        assert!(turns(Vec3::X * 2.0));
        assert!(turns(Vec3::Y * 2.0));
        assert!(!turns(-Vec3::X * 2.0));
    }
}
