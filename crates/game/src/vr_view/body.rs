//! The character's own body in a headset's first person (the VR fork's),
//! its arms reaching for the controllers (`full_body`).
//!
//! The body was hidden while the player looked through its eyes; now it
//! shows as flat first person draws it, its head kept from the eye
//! (`first_person::UNSEEN`). After the game posed it (`Drawn`), each
//! frame (`reach`):
//! - it is drawn `body_scale` times as large about its soles, its
//!   shoulders `shoulder_width` times as far apart;
//! - it is moved, as drawn only, so its shoulders stand under the headset
//!   (`body_back` behind it), at most `body_follow` from where the game
//!   has it: leaning or stepping in the room, it stays with you;
//! - its upper torso turns toward where the head looks, at most
//!   `torso_twist` degrees;
//! - each arm is turned to reach its controller: the shoulder where the
//!   pose has it, the wrist where the controller holds the hand
//!   (`WRIST_M` behind its aim's point, `arm_scale` of the way out from
//!   the shoulder), the elbow bent as a two-bone limb does (`solve`)
//!   toward down, back and out (`elbow_out`) and, `elbow_follow` of the
//!   way, toward where the controller's angle puts the forearm (so a
//!   raised, turned hand lifts the elbow); out of its reach the arm is
//!   drawn out to it, up to `arm_stretch` times its length, so a hand
//!   holding a weapon keeps it whatever the character's arms;
//! - the hand turns as the controller does, by how the model's hand bone
//!   stands in a hand held so at rest (`hand_offset`), `forearm_twist` of
//!   its turn about the forearm taken by the forearm, so the wrist's skin
//!   does not wring.
//!
//! Knocked down, downed or dead, held in a grapple's finisher or thrown by
//! a push, the body is the game's again, blended over `BLEND_S`, and comes
//! back to the hands as it gets up. What we changed is put back each frame
//! before we change it again (`Changed`), so a pose the game did not write
//! again is not changed twice; nothing here reaches the sim.
//!
//! KOTOR's arm bones are `lbicep_g`, `lforearm_g`, `lhand_g` (and `r…`),
//! its upper torso `torsoupr_g`, found by the model's node names (the
//! drawn nodes carry none).

use std::collections::HashMap;

use bevy::math::Affine3A;
use bevy::prelude::*;

use crate::play_view::OwnHeld;

/// How far behind the aim's point the wrist sits (metres): the palm in the
/// controller's grip, the fingers reaching to the aim.
pub(super) const WRIST_M: f32 = 0.1;

/// An arm's bones as drawn, and how its hand bone stands in a held hand's
/// frame (`hand_offset`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Arm {
    pub bicep: Entity,
    pub forearm: Entity,
    pub hand: Entity,
    /// The hook under the hand a weapon hangs from (`lhand`, `rhand`).
    pub hook: Option<Entity>,
    offset: Quat,
    /// Every node from the shoulder down to the hand, the hand last, the
    /// shoulder left out (a droid's arm has more than the forearm between
    /// them): what an arm drawn in or out moves, each in step.
    chain: [Option<Entity>; CHAIN],
    /// An arm of rigid pieces (HK-47's), not skin: never drawn out (its
    /// pieces would part).
    rigid: bool,
}

/// The most nodes an arm's chain holds (`Arm::chain`).
const CHAIN: usize = 6;

/// The own body's arms (right, left), when the player looks through its
/// eyes and its model has them, and its upper torso; and whether the body
/// shows (`full_body`).
#[derive(Resource, Default)]
pub(crate) struct BodyArms {
    pub arms: Option<[Arm; 2]>,
    pub torso: Option<Entity>,
    /// The left hand's fingers and their rest turns (open).
    pub fingers: Vec<(Entity, Quat)>,
    /// The right hand's so (open round a readied grenade).
    pub right_fingers: Vec<(Entity, Quat)>,
    /// The left hand's fingers round the right's hilt held in both hands
    /// (`Cast::ready_fingers`): on a one-ended blade, on a staff, on a gun.
    pub gripping: [Vec<(Entity, Quat)>; 3],
    /// The body posed (its arms reaching for the controllers, `full_body`
    /// 1 or 2), whether drawn or not.
    pub shown: bool,
    /// The whole body drawn (`full_body` 1); posed but only its hands drawn
    /// (2, `own_hand::hands_only`) leaves it hidden.
    pub drawn: bool,
}

/// The empty right hand points (`commlink`): its index finger's joints with
/// their rest turns, and how far it is opened to them (0 to 1).
#[derive(Resource, Default)]
pub(crate) struct Pointing(pub Vec<(Entity, Quat)>, pub f32);

/// A model's arms and upper torso by their node indices, and its left
/// hand's fingers with their rest turns.
#[derive(Clone)]
pub(super) struct BodyIr {
    arms: [ArmIr; 2],
    torso: Option<usize>,
    /// The fingers at rest (open), the left hand's then the right's.
    fingers: [Vec<(usize, Quat)>; 2],
}

/// How far the drawn body moves in a lock to bring its blade onto the
/// foe's (`LockNudge`), at most (metres).
const LOCK_NUDGE_M: f32 = 0.4;
/// How near the two blades are brought (metres): touching.
const LOCK_TOUCH_M: f32 = 0.02;
/// How quickly the nudge closes the gap, and lets go after (s).
const LOCK_NUDGE_S: f32 = 0.2;

/// How far the own body is drawn moved in a saber lock so its blade meets
/// the foe's as the two lock animations mean (Bevy's space): the view
/// moves with it (`anchor_to_camera`). The two animations meet only with
/// both bodies just where the game stands them; the drawn own body is not
/// quite there, by up to a quarter metre as logged.
#[derive(Resource, Default)]
pub(crate) struct LockNudge(pub Vec3);

/// The upper torso's names: the skin's bone, else the torso's.
const TORSO: [&str; 3] = ["torsoupr_g", "torso_g", "torso"];

/// An arm's bones by their node indices, and its hand's offset.
#[derive(Clone, Copy)]
pub(super) struct ArmIr {
    pub(super) nodes: [usize; 3],
    hook: Option<usize>,
    pub(super) offset: Quat,
    chain: [Option<usize>; CHAIN],
    rigid: bool,
}

/// Each arm's bones' names (right, left; bicep, forearm, hand): the skin's
/// bone first, else a model with only the plain name.
/// Each hand's hook (right, left): the node a weapon hangs from.
const HOOKS: [&str; 2] = ["rhand", "lhand"];

/// Each arm's bones by name, the first found (KOTOR's humans, then HK-47's
/// `p_hk47`: `r_upper_arm`, `r_lower_arm`, `r_hand`, else its `rhand`).
const NAMES: [[&[&str]; 3]; 2] = [
    [
        &["rbicep_g", "rbicep", "r_upper_arm"],
        &["rforearm_g", "rforearm", "r_lower_arm"],
        // HK-47's right hand piece is named `l_hand01` (under his right
        // forearm, his `rhand` hook under it); found under the forearm only.
        &["rhand_g", "r_hand", "l_hand01", "rhand"],
    ],
    [
        &["lbicep_g", "lbicep", "l_upper_arm"],
        &["lforearm_g", "l_lower_arm", "lforearm"],
        &["lhand_g", "l_hand", "lhand"],
    ],
];

/// What `find_arms` last logged of a rigid arm: the model, what its right
/// weapon hangs from, its ready pose's turns under each hand.
type RigidLogged = (usize, Option<String>, Option<[usize; 2]>);

/// What was read of each body's model, kept by its model's index and its
/// first node. The index alone says nothing: each area's scene counts its
/// models anew, so one index is a companion here and the player there, and
/// what was kept for the one gave the other wrong bones (arms torn from
/// their shoulders, a saber that did not follow its hand).
pub(super) struct ByBody<T>(HashMap<(usize, Entity), T>);

impl<T> Default for ByBody<T> {
    fn default() -> Self {
        ByBody(HashMap::new())
    }
}

/// Over this many bodies kept, those of scenes long gone are let go.
const BODIES_KEPT: usize = 64;

impl<T> ByBody<T> {
    /// What is kept of the body of model `model` drawn by `nodes`, `read`
    /// the first time.
    pub(super) fn of(
        &mut self,
        model: usize,
        nodes: &[Entity],
        read: impl FnOnce() -> T,
    ) -> Option<&mut T> {
        let body = (model, *nodes.first()?);
        if self.0.len() >= BODIES_KEPT && !self.0.contains_key(&body) {
            self.0.clear();
        }
        Some(self.0.entry(body).or_insert_with(read))
    }
}

/// The own body's arms found (by the model's node names, kept per body).
pub(super) fn find_arms(
    held: Option<Res<OwnHeld>>,
    scene: Option<Res<crate::scene::SceneContent>>,
    settings: Res<super::VrSettings>,
    mut arms: ResMut<BodyArms>,
    mut by_body: Local<ByBody<Option<BodyIr>>>,
    mut logged: Local<Option<RigidLogged>>,
) {
    let found = held
        .as_deref()
        .and_then(|held| held.kotor.as_ref())
        .and_then(|(model, nodes)| {
            let ir = &scene.as_deref()?.0.models.get(*model)?.ir;
            let found = by_body
                .of(*model, nodes, || {
                    let Some(arms) = arms_of(ir) else {
                        // What it has instead, to name them by.
                        let armish: Vec<&str> = (ir.nodes.iter())
                            .map(|node| node.name.as_str())
                            .filter(|name| {
                                let name = name.to_ascii_lowercase();
                                ["arm", "bicep", "elbow", "hand", "wrist", "shoulder", "clav"]
                                    .iter()
                                    .any(|part| name.contains(part))
                            })
                            .collect();
                        info!(
                            "vr: the own body ({}) has no arms by their names; its arm-like nodes: {armish:?}",
                            ir.name
                        );
                        return None;
                    };
                    Some(BodyIr {
                        arms,
                        torso: TORSO.iter().find_map(|name| ir.node_index(name)),
                        fingers: ['l', 'r'].map(|side| {
                            (ir.nodes.iter().enumerate())
                                .filter(|(_, node)| {
                                    crate::viewer_rig::is_finger(&node.name)
                                        && node.name.to_ascii_lowercase().starts_with(side)
                                })
                                .map(|(at, node)| {
                                    let [x, y, z, w] = node.rotation;
                                    (at, Quat::from_xyzw(x, y, z, w).normalize())
                                })
                                .collect()
                        }),
                    })
                })?
                .clone();
            let found = found?;
            let both = found.arms;
            // A rigid arm (HK-47's): its nodes under each forearm, what the
            // weapon hangs from and how many of its own ready pose's turns
            // fall under each hand, once for each body and what it holds.
            if both[0].rigid {
                let name = |at: usize| ir.nodes.get(at).map_or("?", |node| node.name.as_str());
                let index = |entity: Entity| nodes.iter().position(|e| *e == entity);
                let under = |top: usize| {
                    let mut out = Vec::new();
                    for node in &ir.nodes {
                        let mut up = node.parent;
                        while let Some(now) = up {
                            if now == top {
                                out.push(format!("{} (under {})", node.name, name(node.parent.unwrap_or(top))));
                                break;
                            }
                            up = ir.nodes[now].parent;
                        }
                    }
                    out
                };
                let hung = held
                    .as_deref()
                    .and_then(|held| held.hands[0])
                    .and_then(|in_hand| index(in_hand.hand))
                    .map(name);
                let ready = held.as_deref().map(|held| {
                    both.map(|side| {
                        held.own_ready
                            .iter()
                            .filter_map(|(entity, _)| index(*entity))
                            .filter(|at| {
                                let mut up = ir.nodes[*at].parent;
                                while let Some(now) = up {
                                    if now == side.nodes[2] {
                                        return true;
                                    }
                                    up = ir.nodes[now].parent;
                                }
                                false
                            })
                            .count()
                    })
                });
                let key = (*model, hung.map(str::to_string), ready);
                if logged.as_ref() != Some(&key) {
                    info!(
                        "vr: rigid arms of {}: right hand {} under its forearm: {:?}; left hand {}: {:?}; the right weapon hangs from {:?}; its own ready pose's turns under each hand: {:?}",
                        ir.name,
                        name(both[0].nodes[2]),
                        under(both[0].nodes[1]),
                        name(both[1].nodes[2]),
                        under(both[1].nodes[1]),
                        key.1,
                        key.2,
                    );
                    *logged = Some(key);
                }
            }
            let torso = found.torso.and_then(|at| nodes.get(at).copied());
            let fingers: [Vec<(Entity, Quat)>; 2] = found.fingers.each_ref().map(|fingers| {
                (fingers.iter())
                    .filter_map(|(at, rest)| Some((*nodes.get(*at)?, *rest)))
                    .collect()
            });
            let arm = |side: &ArmIr| {
                let [bicep, forearm, hand] = side.nodes.map(|at| nodes.get(at).copied());
                Some(Arm {
                    bicep: bicep?,
                    forearm: forearm?,
                    hand: hand?,
                    hook: side.hook.and_then(|at| nodes.get(at).copied()),
                    offset: side.offset,
                    chain: side.chain.map(|at| at.and_then(|at| nodes.get(at).copied())),
                    rigid: side.rigid,
                })
            };
            Some(([arm(&both[0])?, arm(&both[1])?], torso, fingers))
        });
    let (found, torso, [fingers, right_fingers]) = match found {
        Some((arms, torso, fingers)) => (Some(arms), torso, fingers),
        None => (None, None, Default::default()),
    };
    if arms.fingers != fingers {
        arms.fingers = fingers;
    }
    if arms.right_fingers != right_fingers {
        arms.right_fingers = right_fingers;
    }
    let gripping: [Vec<(Entity, Quat)>; 3] = match held.as_deref() {
        Some(OwnHeld {
            kotor: Some((_, nodes)),
            two_handed_fingers,
            ..
        }) => two_handed_fingers.clone().map(|fingers| {
            fingers
                .iter()
                .filter_map(|(at, turn)| Some((*nodes.get(*at)?, *turn)))
                .collect()
        }),
        _ => Default::default(),
    };
    if arms.gripping != gripping {
        arms.gripping = gripping;
    }
    if arms.torso != torso {
        arms.torso = torso;
    }
    if arms.arms != found {
        match &found {
            Some(both) => info!(
                "vr: the own body's arms found (rigid: {}; open fingers {} and {}; its own ready pose's nodes: {})",
                both[0].rigid,
                arms.fingers.len(),
                arms.right_fingers.len(),
                held.as_deref().map_or(0, |held| held.own_ready.len()),
            ),
            None if held.as_deref().is_some_and(|held| held.body.is_some()) => {
                info!("vr: the own body has no arms to reach with")
            }
            None => {}
        }
        arms.arms = found;
    }
    let shown = found.is_some() && settings.full_body >= 0.5;
    if arms.shown != shown {
        arms.shown = shown;
    }
    let drawn = shown && settings.full_body < 1.5;
    if arms.drawn != drawn {
        arms.drawn = drawn;
    }
}

/// The own body's meshes never culled while it shows: right before the
/// eyes, culling saves nothing, and a skinned arm drawn out or across the
/// body stands far from where its mesh's bounds were taken.
pub(super) fn uncull(
    mut commands: Commands,
    (arms, held): (Res<BodyArms>, Option<Res<OwnHeld>>),
    children: Query<&Children>,
    meshes: Query<
        (),
        (
            With<Mesh3d>,
            Without<bevy::camera::visibility::NoFrustumCulling>,
        ),
    >,
) {
    let Some(body) = held.and_then(|held| held.body).filter(|_| arms.shown) else {
        return;
    };
    for entity in children.iter_descendants(body) {
        if meshes.contains(entity) {
            commands
                .entity(entity)
                .insert(bevy::camera::visibility::NoFrustumCulling);
        }
    }
}

/// A model's arms, if it has all six bones, each arm's bicep over its
/// forearm over its hand.
pub(super) fn arms_of(ir: &asset_odyssey::model::ModelIr) -> Option<[ArmIr; 2]> {
    let side = |n: usize| {
        // By name, any case (a droid's skeleton may write them otherwise).
        let named = |name: &str| {
            ir.node_index(name).or_else(|| {
                ir.nodes
                    .iter()
                    .position(|node| node.name.eq_ignore_ascii_case(name))
            })
        };
        let over = |child: usize, parent: usize| {
            let mut at = ir.nodes[child].parent;
            while let Some(now) = at {
                if now == parent {
                    return true;
                }
                at = ir.nodes[now].parent;
            }
            false
        };
        // Each bone the first of its names found under the one before.
        let bicep = NAMES[n][0].iter().find_map(|name| named(name))?;
        let forearm = (NAMES[n][1].iter())
            .filter_map(|name| named(name))
            .find(|at| over(*at, bicep))?;
        let hand = (NAMES[n][2].iter())
            .filter_map(|name| named(name))
            .find(|at| over(*at, forearm))?;
        let at = |node: usize| crate::scene::to_mat4(&ir.nodes[node].world);
        let offset = hand_offset(at(forearm), at(hand), n == 1)?;
        let hook = ir
            .node_index(HOOKS[n])
            .filter(|at| *at != hand && over(*at, hand));
        // The nodes from the hand up to the shoulder, the shoulder left out.
        let mut chain = [None; CHAIN];
        let mut at = Some(hand);
        for slot in chain.iter_mut() {
            match at.filter(|at| *at != bicep) {
                Some(now) => {
                    *slot = Some(now);
                    at = ir.nodes[now].parent;
                }
                None => break,
            }
        }
        // A skeleton without skin bones (`_g`) is rigid pieces: HK-47's.
        let rigid = !ir.nodes[bicep].name.to_ascii_lowercase().ends_with("_g")
            && ir.nodes[bicep].name.contains('_');
        Some(ArmIr {
            nodes: [bicep, forearm, hand],
            hook,
            offset,
            chain,
            rigid,
        })
    };
    Some([side(0)?, side(1)?])
}

/// How a hand bone stands (`hand`, at rest, the model's space) in the
/// frame of a hand held on a controller, built from the rest pose: -Z the
/// forearm's way to the fingers, the palm toward the model's middle (its
/// origin, under it): +X for a left hand, -X for a right one; +Y above.
fn hand_offset(forearm: Mat4, hand: Mat4, left: bool) -> Option<Quat> {
    let wrist = hand.w_axis.truncate();
    let along = (wrist - forearm.w_axis.truncate()).normalize_or_zero();
    let toward = -wrist;
    let inward = (toward - along * toward.dot(along)).normalize_or_zero();
    if along == Vec3::ZERO || inward == Vec3::ZERO {
        return None;
    }
    let side = if left { inward } else { -inward };
    let back = -along;
    let up = back.cross(side);
    let frame = Quat::from_mat3(&Mat3::from_cols(side, up, back));
    let (_, bone, _) = hand.to_scale_rotation_translation();
    Some(frame.inverse() * bone.normalize())
}

/// The elbow and the wrist of a two-bone limb from `shoulder` (bones
/// `upper` and `lower` long) reaching for `target`, its elbow bent toward
/// `pole`; out of reach, straight toward it.
fn solve(shoulder: Vec3, upper: f32, lower: f32, target: Vec3, pole: Vec3) -> Option<(Vec3, Vec3)> {
    let to = target - shoulder;
    let reach = to.length();
    if reach < 1e-4 || upper < 1e-4 || lower < 1e-4 {
        return None;
    }
    let way = to / reach;
    let d = reach.clamp((upper - lower).abs() + 1e-3, upper + lower - 1e-3);
    let a = (upper * upper - lower * lower + d * d) / (2.0 * d);
    let h = (upper * upper - a * a).max(0.0).sqrt();
    let bend = (pole - way * pole.dot(way))
        .try_normalize()
        .unwrap_or_else(|| way.any_orthonormal_vector());
    Some((shoulder + way * a + bend * h, shoulder + way * d))
}

/// A controller this near the other arm's drawn elbow (metres) for this long
/// (seconds) is logged with it.
const ELBOW_NEAR_M: f32 = 0.25;
const ELBOW_LOG_S: f32 = 1.0;

/// The furthest a flat stance's left hand may stand from its right to hold
/// by (metres): a hilt's or a gun's, not a staff's ends.
const MAX_GRIP_M: f32 = 0.6;
/// How long the arms take to go to the game's pose and back (seconds).
pub(super) const BLEND_S: f32 = 0.3;
/// A push's throw keeps the body the game's this long (sim ms).
const THROWN_MS: u64 = 2500;
/// How much of the elbow's pull goes back, against down and out.
const ELBOW_BACK: f32 = 0.5;

/// The bones we changed last frame: each one's place before we changed it
/// and as we left it. One the game did not place again is put back first.
#[derive(Default)]
pub(super) struct Changed(Vec<(Entity, Transform, Transform)>);

impl Changed {
    /// Each bone the game left as we left it, as it was before.
    pub(super) fn put_back(&mut self, transforms: &mut Query<&mut Transform>) {
        for (bone, before, left) in self.0.drain(..) {
            let Ok(mut now) = transforms.get_mut(bone) else {
                continue;
            };
            if *now == left {
                *now = before;
            }
        }
    }

    /// `bone`'s place before we change it this frame.
    pub(super) fn note(&mut self, bone: Entity, transforms: &Query<&mut Transform>) {
        if !self.0.iter().any(|(at, ..)| *at == bone)
            && let Ok(place) = transforms.get(bone)
        {
            self.0.push((bone, *place, *place));
        }
    }

    /// Each changed bone's place as we left it.
    pub(super) fn left(&mut self, transforms: &Query<&mut Transform>) {
        for (bone, _, left) in &mut self.0 {
            if let Ok(place) = transforms.get(*bone) {
                *left = *place;
            }
        }
    }
}

/// Whether the game has the own body to itself now: knocked down, downed
/// or dead, in a grapple's finisher, thrown by a push; in a saber lock
/// with `locked` (`lock_pose`).
pub(super) fn the_games(
    presented: Option<&crate::sim_host::PresentedSnapshot>,
    who: Option<sim::SimId>,
    locked: bool,
) -> bool {
    let (Some(presented), Some(who)) = (presented, who) else {
        return false;
    };
    let snapshot = presented.0.current();
    let Some(fighter) = snapshot.get(who).and_then(|body| body.fighter.as_ref()) else {
        return false;
    };
    fighter.life != sim::combat::fighter::Life::Alive
        || fighter.grapple.is_some()
        || (locked && fighter.saber.lock.is_some())
        || fighter.saber.hand == sim::combat::saber::Hand::Knockdown
        || (fighter.blasted_ms > 0 && snapshot.time_ms < fighter.blasted_ms + THROWN_MS)
}

/// Whether the own character is in a saber lock now.
fn in_lock(
    presented: Option<&crate::sim_host::PresentedSnapshot>,
    who: Option<sim::SimId>,
) -> bool {
    presented.zip(who).is_some_and(|(presented, who)| {
        presented
            .0
            .current()
            .get(who)
            .and_then(|body| body.fighter.as_ref())
            .is_some_and(|fighter| fighter.saber.lock.is_some())
    })
}

/// The farthest a suit is moved to have its helmet round the player's head
/// (metres), over what any body is (`body_follow`): how far its walk leans.
const SUIT_FOLLOW_M: f32 = 0.5;
/// How often a suit's lean is logged (seconds).
const SUIT_LOG_S: f32 = 2.0;

/// The body scaled, moved under the head, its torso turned, its arms
/// reaching for the controllers (`full_body`).
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(super) fn reach(
    held: Option<Res<OwnHeld>>,
    (arms, settings, presented, time, places, two_handed): (
        Res<BodyArms>,
        Res<super::VrSettings>,
        Option<Res<crate::sim_host::PresentedSnapshot>>,
        Res<Time>,
        Res<super::hands::HeldPlaces>,
        Res<super::hands::TwoHanded>,
    ),
    aims: Query<
        (Entity, &vr::Tracked, Has<vr::LeftAim>),
        Or<(With<vr::LeftAim>, With<vr::RightAim>)>,
    >,
    eyes: Query<Entity, With<vr::XrCamera>>,
    parents: Query<&ChildOf>,
    mut transforms: Query<&mut Transform>,
    (mut changed, mut blend, mut pulled, mut staff_log, mut short_log, mut suit_log, mut elbow_log): (
        Local<Changed>,
        Local<f32>,
        Local<[Option<Vec3>; 2]>,
        Local<f32>,
        Local<f32>,
        Local<f32>,
        Local<[f32; 2]>,
    ),
    mut nudge: ResMut<LockNudge>,
    (swap, doors, heights, console_hold, suit): (
        Option<Res<crate::sim_host::SceneSwap>>,
        Option<Res<crate::sim_host::PresentedDoors>>,
        Option<Res<crate::cast::BodyHeights>>,
        Res<super::ConsoleHold>,
        Res<super::helmet::Suit>,
    ),
    (pointing, stills): (Res<Pointing>, Res<super::shoulders::Shoulders>),
) {
    changed.put_back(&mut transforms);
    let who = held.as_deref().and_then(|held| held.who);
    let body = held.as_deref().and_then(|held| held.body);
    let (Some(body), Some(both), true) = (body, arms.arms, arms.shown) else {
        *blend = 0.0;
        nudge.0 = Vec3::ZERO;
        return;
    };
    // A grenade readied in the own character's hand (`sim`'s pack).
    let grenade = presented
        .as_deref()
        .zip(who)
        .and_then(|(presented, who)| {
            crate::cast::entity(presented.0.current(), who)?
                .fighter
                .as_ref()
        })
        .is_some_and(|fighter| fighter.pack.readied == sim::combat::items::Readied::On);
    // In a lock, the body moved along what still parts the blades, a share
    // a frame, until they touch; after, back.
    let rate = (time.delta_secs() / LOCK_NUDGE_S).min(1.0);
    nudge.0 = match places.lock_gap {
        Some(gap) => {
            let short = gap.length() - LOCK_TOUCH_M;
            let step = gap.normalize_or_zero() * short.max(0.0) * rate;
            (nudge.0 + step).clamp_length_max(LOCK_NUDGE_M)
        }
        None => nudge.0 * (1.0 - rate),
    };
    let wanted = if the_games(presented.as_deref(), who, settings.lock_pose >= 0.5) {
        0.0
    } else {
        1.0
    };
    let step = time.delta_secs() / BLEND_S;
    *blend = if wanted > *blend {
        (*blend + step).min(wanted)
    } else {
        (*blend - step).max(wanted)
    };
    let w = *blend;
    let world =
        |entity: Entity, transforms: &Query<&mut Transform>| world_of(entity, transforms, &parents);
    let at = |entity: Entity, transforms: &Query<&mut Transform>| {
        world(entity, transforms).map(|place| Vec3::from(place.translation))
    };
    let up = Vec3::Y;
    // The body's right, from its shoulders, level.
    let right_of = |transforms: &Query<&mut Transform>| {
        let right = at(both[0].bicep, transforms)? - at(both[1].bicep, transforms)?;
        Vec3::new(right.x, 0.0, right.z).try_normalize()
    };
    // Its size; the character's own while the game has it (a lock's
    // animations meet only at the size they were made for).
    changed.note(body, &transforms);
    if let Ok(mut root) = transforms.get_mut(body) {
        root.scale *= 1.0 + (settings.body_scale - 1.0) * w;
    }
    // Under the head, as the head stands (the eyes' middle).
    let head: Vec<_> = eyes
        .iter()
        .filter_map(|eye| world(eye, &transforms))
        .collect();
    let head_at = (!head.is_empty()).then(|| {
        head.iter()
            .map(|eye| Vec3::from(eye.translation))
            .sum::<Vec3>()
            / head.len() as f32
    });
    let head_yaw = head
        .first()
        .and_then(|eye| vr::yaw_of(eye.to_scale_rotation_translation().1 * Vec3::NEG_Z));
    let Some(right) = right_of(&transforms) else {
        changed.left(&transforms);
        return;
    };
    let back = right.cross(up);
    let shoulders = at(both[0].bicep, &transforms)
        .zip(at(both[1].bicep, &transforms))
        .map(|(a, b)| (a + b) / 2.0);
    if let (Some(head_at), Some(shoulders), Some(parent)) = (
        head_at,
        shoulders,
        parents.get(body).ok().map(ChildOf::parent),
    ) && let Some(over) = world(parent, &transforms)
    {
        let wanted = head_at + back * settings.body_back - shoulders;
        // A console holding the eyes back (`ConsoleHold`): the body held
        // with them, not left where the game put the character.
        let wanted = Vec3::new(wanted.x, 0.0, wanted.z)
            .clamp_length_max(settings.body_follow + settings.body_back.abs())
            + console_hold.0;
        let moved = over.inverse().transform_vector3(wanted * w + nudge.0);
        if let Ok(mut root) = transforms.get_mut(body) {
            root.translation += moved;
        }
    }
    // The upper torso toward the head's look.
    if let (Some(torso), Some(head_yaw), Some(body_yaw)) =
        (arms.torso, head_yaw, vr::yaw_of(up.cross(right)))
        && settings.torso_twist > 0.0
        && let Some(parent) = parents.get(torso).ok().map(ChildOf::parent)
        && let (Some(over), Some(place)) = (world(parent, &transforms), world(torso, &transforms))
    {
        let limit = settings.torso_twist.to_radians() * (1.0 - stills.still);
        let twist = wrapped(head_yaw - body_yaw).clamp(-limit, limit) * w;
        let turned = Quat::from_rotation_y(twist) * place.to_scale_rotation_translation().1;
        changed.note(torso, &transforms);
        if let Ok(mut local) = transforms.get_mut(torso) {
            local.rotation =
                (over.to_scale_rotation_translation().1.inverse() * turned).normalize();
        }
    }
    // A suit's helmet round the head, however the suit leans and twists:
    // its own eyes under the player's, where a body has its shoulders.
    let in_helmet = suit.eyes(&settings, |bone| world(bone, &transforms));
    if let (Some(now), Some(head_at), Some(over)) = (
        in_helmet,
        head_at,
        (parents.get(body).ok()).and_then(|parent| world(parent.parent(), &transforms)),
    ) {
        let apart = head_at + console_hold.0 - now;
        let across = Vec3::new(apart.x, 0.0, apart.z);
        let off = across.clamp_length_max(SUIT_FOLLOW_M);
        // Up or down as far as the player's eye height is set off the
        // character's (`eye_height`, `eye_offset`): the helmet goes with it.
        let lift = super::standing_eyes(heights.as_deref(), who, &settings)
            .map_or(0.0, |(own, wanted)| wanted - own);
        // Each `SUIT_LOG_S`, what it took: for tuning from a player's log.
        *suit_log += time.delta_secs();
        if *suit_log >= SUIT_LOG_S {
            *suit_log = 0.0;
            info!(
                "vr: in a suit: the helmet leans {:.0} degrees; moved {:.2} m back and {:.2} m right to the head, {:.2} m short; the head {:.2} m over its eyes",
                (suit.lean(|bone| world(bone, &transforms))).unwrap_or(0.0),
                off.dot(back),
                off.dot(right),
                (across - off * w).length(),
                apart.y - lift,
            );
        }
        if let Ok(mut root) = transforms.get_mut(body) {
            root.translation += over.inverse().transform_vector3((off + up * lift) * w);
        }
    }
    // The shoulders as far apart as asked.
    let shoulder_width = 1.0 + (settings.shoulder_width - 1.0) * w;
    if (shoulder_width - 1.0).abs() > 1e-3
        && let (Some(r), Some(l)) = (
            at(both[0].bicep, &transforms),
            at(both[1].bicep, &transforms),
        )
    {
        let middle = (r + l) / 2.0;
        for (arm, shoulder) in [(both[0], r), (both[1], l)] {
            let Some(over) = parents
                .get(arm.bicep)
                .ok()
                .and_then(|parent| world(parent.parent(), &transforms))
            else {
                continue;
            };
            let wanted = middle + (shoulder - middle) * shoulder_width;
            changed.note(arm.bicep, &transforms);
            if let Ok(mut local) = transforms.get_mut(arm.bicep) {
                local.translation = over.inverse().transform_point3(wanted);
            }
        }
    }
    let right = right_of(&transforms).unwrap_or(right);
    let back = right.cross(up);
    // The arms: the right first, the left's grip on the right's weapon
    // going by how the right hand holds it.
    let mut controllers: [Option<(Quat, Vec3)>; 2] = [None; 2];
    for (aim, tracked, left) in &aims {
        if tracked.0
            && let Some(aim) = world(aim, &transforms)
        {
            let (_, turn, at) = aim.to_scale_rotation_translation();
            controllers[usize::from(left)] = Some((turn, at));
        }
    }
    let mut right_held: Option<Quat> = None;
    let mut right_holds = false;
    // In a lock (`lock_pose`) with one weapon, a blade, in the right hand:
    // the left hand on its hilt as the flat stance holds it with two, the
    // right hand (and the blade) the lock's animation's.
    let lock_grip = settings.lock_pose >= 0.5
        && in_lock(presented.as_deref(), who)
        && held.as_deref().is_some_and(|held| {
            held.hands[1].is_none()
                && held.hands[0]
                    .as_ref()
                    .is_some_and(|hand| hand.gun.is_none())
        });
    // The right hand's blade as it is placed: a point on its hilt's axis,
    // and its way.
    let mut right_hilt: Option<(Vec3, Vec3)> = None;
    for side in 0..2 {
        let left = side == 1;
        // How much of the arm is ours: the left's wholly on the hilt in a
        // lock.
        let weight = if left && lock_grip { 1.0 } else { w };
        let Some((aim_turn, aim_at)) = controllers[side].filter(|_| weight > 0.0) else {
            continue;
        };
        let on_blade = two_handed.1.blade || lock_grip;
        let arm = both[side];
        let mirror = if left { 1.0 } else { -1.0 };
        let turn = aim_turn * Quat::from_rotation_z(mirror * settings.hand_roll.to_radians());
        let free = (turn * arm.offset).normalize();
        // How a hook under this hand stands off it (the hand bone's world,
        // the hook's relative to it).
        let hooked = |hook: Entity, transforms: &Query<&mut Transform>| {
            let hand_at = world(arm.hand, transforms)?;
            Some((hand_at, hand_at.inverse() * world(hook, transforms)?))
        };
        // A weapon in this hand: the hand where it holds the weapon as the
        // game hangs it (its hook where the weapon has it), the weapon's
        // hilt turned about its blade so that hand is as near the
        // controller's as it can be (a blade's turn about itself is free).
        let holding = places.hooks[side].and_then(|held| {
            let (_, off) = hooked(held.hook, &transforms)?;
            let hand_of = |place: Affine3A| place * held.local.inverse() * off.inverse();
            let mut place = held.place;
            if let Some((point, way)) = held.roll {
                let (_, as_hung, _) = hand_of(place).to_scale_rotation_translation();
                let roll = twist_about(free * as_hung.inverse(), way);
                place = Affine3A::from_translation(point)
                    * Affine3A::from_quat(roll)
                    * Affine3A::from_translation(-point)
                    * place;
            }
            // The weapon so turned (under its grip, where it hangs now).
            if held.roll.is_some()
                && parents.get(held.root).map(ChildOf::parent).ok() == Some(held.grip)
                && let Some(grip_at) = world(held.grip, &transforms)
                && let Ok(mut local) = transforms.get_mut(held.root)
            {
                *local = Transform::from_matrix((grip_at.inverse() * place).into());
            }
            let (_, turned, at) = hand_of(place).to_scale_rotation_translation();
            // On a blade, the hand `hilt_slide` further down the hilt (toward
            // its pommel) than the game hangs it: the weapon slid up through
            // it (`slid`, its blade's way in its own space).
            let slid = held.roll.map(|(_, way)| {
                held.place
                    .inverse()
                    .transform_vector3(way)
                    .normalize_or_zero()
            });
            // A staff lit at one end held `staff_single_slide` further up,
            // toward its lit blade.
            let slide = settings.hilt_slide
                - if held.single_staff {
                    settings.staff_single_slide
                } else {
                    0.0
                };
            let at = match held.roll {
                Some((_, way)) => at - way * slide,
                None => at,
            };
            Some((
                at,
                turned,
                held.roll.is_some(),
                slid.map(|slid| (slid, slide)),
            ))
        });
        if !left {
            right_held = holding
                .filter(|(_, _, blade, _)| *blade)
                .map(|(_, turned, _, _)| turned);
            right_holds = holding.is_some();
        }
        // The left hand on the right's weapon. On a blade it takes the hilt
        // as the flat view's two-handed stance has it against the right
        // hand (the strong style's, a staff's: `OwnHeld::two_handed_grip`),
        // wherever on the hilt the controller took it; else (on a gun, or a
        // body without the stance) its hook (its palm) where it took it, on
        // a blade turned as the right hand holds it, on a gun as the
        // controller is.
        // The flat stance's grip: a blade's (not a staff's, whose hands
        // stand a staff apart: there it takes the staff where it took it),
        // a gun's. Only a grip within reach of a hand (an odd stance
        // measured on an odd body, not).
        let stance = held
            .as_deref()
            .filter(|_| (right_holds || lock_grip) && !(on_blade && places.left_staff))
            .and_then(|held| held.two_handed_grip[usize::from(!on_blade)])
            .filter(|(_, place)| place.length() < MAX_GRIP_M);
        let as_flat = stance.and_then(|(turn, place)| {
            let right_at = world(both[0].hand, &transforms)?;
            let mut left_at = right_at * Affine3A::from_rotation_translation(turn, place);
            // On a blade turned `left_grip_turn` about the hilt.
            if on_blade && let Some((point, way)) = right_hilt {
                left_at = Affine3A::from_translation(point)
                    * Affine3A::from_quat(Quat::from_axis_angle(
                        way,
                        -settings.left_grip_turn.to_radians(),
                    ))
                    * Affine3A::from_translation(-point)
                    * left_at;
            }
            let (_, turned, at) = left_at.to_scale_rotation_translation();
            // A staff lit at one end (held as a one-ended blade): the left
            // hand `staff_single_left_slide` further from its lit blade,
            // `staff_single_left_out` further out in front.
            let single = places.hooks[0].is_some_and(|held| held.single_staff);
            let at = match right_hilt.filter(|_| single) {
                Some((_, way)) => {
                    let forward = Vec3::new(-back.x, 0.0, -back.z).normalize_or_zero();
                    at - way * settings.staff_single_left_slide
                        + forward * settings.staff_single_left_out
                }
                None => at,
            };
            // Nothing out of reach or not a number (the stance measured on an
            // odd body): the hand where it took the weapon instead.
            let joint = |bone: Entity| Some(Vec3::from(world(bone, &transforms)?.translation));
            let (shoulder, elbow, wrist) =
                (joint(arm.bicep)?, joint(arm.forearm)?, joint(arm.hand)?);
            let reach =
                (shoulder.distance(elbow) + elbow.distance(wrist)) * settings.arm_stretch.max(1.0);
            let sane =
                at.is_finite() && turned.is_finite() && at.distance(shoulder) <= reach * 1.25;
            sane.then_some((at, turned))
        });
        // On a gun the flat view's aim holds with both hands (a rifle's, a
        // repeater's), the left hand where that aim puts it
        // (`GunAxes::support`, `asset_ja::rig`'s support hand): the palm
        // under the gun there, the hand along it slanting across, as
        // `support_turns` turns it; better seated than the ready stance's.
        let aimed_grip = (left && !on_blade && right_holds)
            .then_some(())
            .and_then(|()| {
                let gun = held.as_deref()?.hands[0]?;
                let axes = gun.gun?;
                let support = axes.support?;
                let place = world(gun.root, &transforms)?;
                let (barrel, up) = (
                    place.transform_vector3(axes.barrel).normalize_or_zero(),
                    place.transform_vector3(axes.up).normalize_or_zero(),
                );
                let along = (barrel * 0.5 + barrel.cross(up) * 0.85).try_normalize()?;
                let face = up.reject_from_normalized(along).try_normalize()?;
                // The held hand's frame (`hand_offset`): +X the left palm's
                // face, -Z to the fingers.
                let back = -along;
                let frame = Quat::from_mat3(&Mat3::from_cols(face, back.cross(face), back));
                let turned = (frame * arm.offset).normalize();
                let palm = place.transform_point3(support);
                let at = palm - along * AIMED_PALM.0 - face * AIMED_PALM.1;
                (at.is_finite() && turned.is_finite()).then_some((at, turned))
            });
        let as_flat = aimed_grip.or(as_flat);
        let gripping = (left && (two_handed.0 || lock_grip) && holding.is_none())
            .then_some(())
            .and_then(|()| {
                as_flat.or_else(|| {
                    let (on, hook) = places.left_on.zip(arm.hook)?;
                    // Where the left hand took a staff (`left_on`) is found
                    // on the staff as the controllers hold it; it is drawn
                    // from the body's right hand, short of the right
                    // controller when that is out of the arm's reach. The
                    // hand takes the drawn staff, nearest that place.
                    let on = match right_hilt.filter(|_| places.left_staff) {
                        Some((point, way)) => {
                            let drawn = point + way * (on - point).dot(way);
                            *staff_log += time.delta_secs();
                            if *staff_log >= 1.0 {
                                *staff_log = 0.0;
                                info!(
                                    "vr: left hand on the staff: {:.3} m from the drawn staff, moved onto it",
                                    on.distance(drawn)
                                );
                            }
                            drawn
                        }
                        None => on,
                    };
                    // On a staff, `staff_grip_in` nearer its middle (where
                    // the right hand holds it), never past it.
                    let middle =
                        world(both[0].hand, &transforms).map(|at| Vec3::from(at.translation));
                    let on = match right_hilt.filter(|_| places.left_staff).zip(middle) {
                        Some(((_, way), middle)) => {
                            let along = (middle - on).dot(way);
                            let step = settings.staff_grip_in.min(along.abs());
                            on + way * along.signum() * step
                        }
                        None => on,
                    };
                    // Beyond the left arm's reach (a wheel strike brings the
                    // staff's far end up and away), the hand slides along the
                    // staff toward the shoulder, rather than leaving it.
                    let on = match right_hilt.filter(|_| places.left_staff) {
                        Some((_, way)) => {
                            let joint = |bone| {
                                world(bone, &transforms).map(|at| Vec3::from(at.translation))
                            };
                            match (joint(arm.bicep), joint(arm.forearm), joint(arm.hand)) {
                                (Some(shoulder), Some(elbow), Some(wrist)) => {
                                    let own = shoulder.distance(elbow) + elbow.distance(wrist);
                                    let length = if settings.arm_length > 0.0 {
                                        settings.arm_length / settings.world_scale.max(0.1)
                                    } else {
                                        own
                                    };
                                    let most = length * settings.arm_stretch.max(1.0) * REACH_SHARE;
                                    on + way * within_reach(on - shoulder, way, most)
                                }
                                _ => on,
                            }
                        }
                        None => on,
                    };
                    let (hand_at, off) = hooked(hook, &transforms)?;
                    let (size, _, _) = hand_at.to_scale_rotation_translation();
                    let turned = right_held
                        .map(|right| (right * both[0].offset.inverse() * arm.offset).normalize())
                        .unwrap_or(free);
                    // On a staff the right hand's grip mirrored across the
                    // staff (from above as the right hand, the thumb toward
                    // the middle), then turned `staff_left_roll` about the
                    // staff and `staff_left_tilt` about the palm's facing
                    // (across the staff and the hand), any angle.
                    let turned = match right_hilt.filter(|_| places.left_staff).zip(right_held) {
                        Some(((_, way), right)) => {
                            let turned =
                                mirrored_grip(right * both[0].offset.inverse(), way, arm.offset)
                                    .unwrap_or(turned);
                            let turned =
                                (Quat::from_axis_angle(way, settings.staff_left_roll.to_radians())
                                    * turned)
                                    .normalize();
                            let hand = -(turned * Vec3::from(off.translation));
                            match way.cross(hand).try_normalize() {
                                Some(palm) => (Quat::from_axis_angle(
                                    palm,
                                    settings.staff_left_tilt.to_radians(),
                                ) * turned)
                                    .normalize(),
                                None => turned,
                            }
                        }
                        None => turned,
                    };
                    Some((on - turned * (size * Vec3::from(off.translation)), turned))
                })
            });
        // An empty left hand open (its fingers at rest); on the right's
        // weapon closed round it as KOTOR's two-handed stance closes it;
        // holding its own weapon, as the game's grip closes it.
        let fingers = match (holding.is_some(), gripping.is_some()) {
            (false, false) => Some(&arms.fingers),
            // On a gun, as KOTOR's rifle stance holds it (else as the
            // game holds the hand: a run's fist).
            (false, true) if !on_blade => Some(&arms.gripping[2]).filter(|f| !f.is_empty()),
            // On a blade, the flat view's (`g4r1`'s on a one-ended blade,
            // `g3r1`'s on a staff).
            (false, true) => Some(&arms.gripping[usize::from(places.left_staff)]),
            _ => None,
        };
        // A rigid hand (HK-47's), its parts not skin fingers: round a weapon
        // it holds, or the right's it grips, posed as its own ready stance
        // stands (`OwnHeld::own_ready`), each part under the hand.
        if arm.rigid
            && (holding.is_some() || gripping.is_some())
            && let Some(ready) = held.as_deref().map(|held| &held.own_ready)
        {
            let under_hand = |mut at: Entity| {
                for _ in 0..8 {
                    match parents.get(at).map(ChildOf::parent) {
                        Ok(parent) if parent == arm.hand => return true,
                        Ok(parent) => at = parent,
                        Err(_) => return false,
                    }
                }
                false
            };
            for &(part, turn) in ready.iter().filter(|(part, _)| under_hand(*part)) {
                changed.note(part, &transforms);
                if let Ok(mut local) = transforms.get_mut(part) {
                    local.rotation = local.rotation.slerp(turn, weight);
                }
            }
        }
        // A readied grenade (from when it is chosen, before the trigger arms
        // it): the right hand open, the grenade in its palm (not the game's
        // fist round it).
        let fingers = match fingers {
            _ if !left && grenade && !arms.right_fingers.is_empty() => Some(&arms.right_fingers),
            fingers => fingers.filter(|_| left),
        };
        if let Some(fingers) = fingers {
            for (finger, turn) in fingers {
                changed.note(*finger, &transforms);
                if let Ok(mut local) = transforms.get_mut(*finger) {
                    local.rotation = local.rotation.slerp(*turn, weight);
                }
            }
        }
        // Pointing at the Commlink: the index finger straight.
        if !left && holding.is_none() && !grenade && pointing.1 > 0.0 {
            for (finger, turn) in &pointing.0 {
                changed.note(*finger, &transforms);
                if let Ok(mut local) = transforms.get_mut(*finger) {
                    local.rotation = local.rotation.slerp(*turn, weight * pointing.1);
                }
            }
        }
        let (wrist, hand, scale) = match holding.map(|(at, turned, ..)| (at, turned)).or(gripping) {
            Some((at, turned)) => (at, turned, 1.0),
            None => {
                let wrist = aim_at
                    + aim_turn * Vec3::new(0.0, settings.hand_up, WRIST_M + settings.hand_back);
                // The free left hand kept out of the right hand's gun.
                let wrist = match places.gun.filter(|_| left) {
                    Some(gun) => wrist + out_of(gun, [wrist, aim_at], right),
                    None => wrist,
                };
                (wrist, free, settings.arm_scale)
            }
        };
        // A free hand, or one holding a blade (which is placed from it),
        // kept out of walls and other characters (`hands_collide`); not a
        // gun's (its aim is the controller's) nor a hand on another's grip.
        let blade_or_free = match places.hooks[side] {
            Some(held) => held.roll.is_some(),
            None => gripping.is_none(),
        };
        // A hand on a staff's grip may stretch further than another (a
        // strike far to one side takes the staff out of the other arm's
        // reach): the upper arm, out of sight, takes it.
        let stretch = if gripping.is_some() && places.left_staff {
            settings.arm_stretch.max(STAFF_STRETCH)
        } else {
            settings.arm_stretch
        };
        let wrist = match (
            settings.hands_collide >= 0.5 && blade_or_free,
            world(arm.bicep, &transforms).map(|at| Vec3::from(at.translation)),
            presented.as_deref(),
        ) {
            (true, Some(shoulder), Some(presented)) => {
                let middle = wrist + hand * arm.offset.inverse() * Vec3::NEG_Z * WRIST_M;
                let mut push = Vec3::ZERO;
                if let Some(swap) = swap.as_ref() {
                    let states = doors
                        .as_deref()
                        .and_then(|doors| doors.of(&presented.0, swap));
                    let hit = |from: Vec3, to: Vec3| {
                        let to_game = crate::scene::game_to_bevy().inverse();
                        let (from, to) = (to_game * from, to_game * to);
                        let trace = swap.level.with_unremembered(states.as_deref(), |world| {
                            world.trace(
                                (from * UNIT).to_array(),
                                (to * UNIT).to_array(),
                                &collision::Extents::POINT,
                                collision::Contents::SOLID,
                            )
                        });
                        (trace.fraction < 1.0 && !trace.start_solid).then_some(trace.fraction)
                    };
                    push += short_of_walls(shoulder, middle, hit);
                }
                let others = presented
                    .0
                    .current()
                    .entities
                    .iter()
                    .filter(|entity| {
                        Some(entity.id) != who && entity.fighter.as_ref().is_some_and(|f| f.alive())
                    })
                    .map(|entity| {
                        let height = heights
                            .as_deref()
                            .and_then(|heights| heights.0.get(&entity.id).copied())
                            .unwrap_or(1.8);
                        let foot = crate::scene::game_to_bevy() * Vec3::from(entity.position);
                        (foot, height)
                    });
                push += out_of_bodies(middle + push, others);
                wrist + push
            }
            _ => wrist,
        };
        let outward = right * -mirror;
        let posed = -up + outward * settings.elbow_out + back * ELBOW_BACK;
        let bones = [arm.bicep, arm.forearm, arm.hand];
        let before: Vec<Quat> = bones
            .iter()
            .filter_map(|bone| transforms.get(*bone).ok().map(|place| place.rotation))
            .collect();
        for bone in bones {
            changed.note(bone, &transforms);
        }
        let hold = Hold {
            wrist,
            turn,
            hand,
            posed,
            follow: settings.elbow_follow,
            inward: mirror * -settings.elbow_in.to_radians(),
            scale,
            twist: settings.forearm_twist,
            stretch,
            // The player's arm in the world (drawn 1 / `world_scale` as
            // large as it is).
            length: (settings.arm_length > 0.0)
                .then(|| settings.arm_length / settings.world_scale.max(0.1)),
            steady: if settings.elbow_lag > 0.0 {
                1.0 - (-time.delta_secs() / settings.elbow_lag).exp()
            } else {
                1.0
            },
            frame: (right, back),
        };
        if reach_arm(&arm, &hold, (&mut transforms, &parents), &mut pulled[side]).is_none()
            || before.len() != 3
        {
            continue;
        }
        // A left hand on a staff its arm could not bring to it (out of
        // even the stretched reach): how far short, now and then.
        *short_log += time.delta_secs();
        if left
            && gripping.is_some()
            && places.left_staff
            && *short_log >= 0.5
            && let (Some(at), Some(shoulder)) = (
                world(arm.hand, &transforms).map(|at| Vec3::from(at.translation)),
                world(arm.bicep, &transforms).map(|at| Vec3::from(at.translation)),
            )
            && at.distance(wrist) > 0.03
        {
            *short_log = 0.0;
            info!(
                "vr: left hand {:.3} m short of the staff (the grip {:.2} m from the shoulder, stretch {stretch:.1})",
                at.distance(wrist),
                wrist.distance(shoulder),
            );
        }
        // Part of the way, blending in or out.
        if weight < 1.0 {
            for (bone, was) in bones.into_iter().zip(before) {
                if let Ok(mut local) = transforms.get_mut(bone) {
                    local.rotation = was.slerp(local.rotation, weight);
                }
            }
        }
        // A weapon in this hand sits where the hand now has it (as the game
        // hangs it from the hook), whether or not the arm reached where the
        // controller held it: out of even a stretched reach, too near the
        // shoulder, or blending, it stays in the hand.
        // (A gun stays where its aim and crosshair take it from; a rigid
        // arm's, which cannot be drawn out to it, is held in the hand.)
        if let Some(held) = places.hooks[side]
            .filter(|held| holding.is_some() && (held.roll.is_some() || arm.rigid))
            && parents.get(held.root).map(ChildOf::parent).ok() == Some(held.grip)
            && let Some((hand_at, off)) = hooked(held.hook, &transforms)
            && let Some(grip_at) = world(held.grip, &transforms)
            && let Ok(mut local) = transforms.get_mut(held.root)
        {
            let mut weapon = hand_at * off * held.local;
            if let Some(Some((slid, slide))) = holding.map(|(.., slid)| slid) {
                let way = weapon.transform_vector3(slid).normalize_or_zero();
                // The hilt turned `hilt_turn` about its blade in the hand
                // (the hand where it is; a melee weapon's `melee_hilt_turn`),
                // then slid up through it.
                let point = Vec3::from(weapon.translation);
                let turn = if held.melee {
                    settings.melee_hilt_turn
                } else {
                    settings.hilt_turn
                };
                weapon = Affine3A::from_translation(point)
                    * Affine3A::from_quat(Quat::from_axis_angle(way, turn.to_radians()))
                    * Affine3A::from_translation(-point)
                    * weapon;
                weapon = Affine3A::from_translation(way * slide) * weapon;
                if !left {
                    right_hilt = Some((Vec3::from(weapon.translation), way));
                }
            }
            let placed = Transform::from_matrix((grip_at.inverse() * weapon).into());
            if placed.is_finite() {
                *local = placed;
            }
        }
    }
    // A controller held at the other arm's elbow: where the player's own
    // elbow is, against the drawn one, for tuning from a player's log.
    for side in 0..2 {
        let joint = |bone: Entity| at(bone, &transforms);
        let touch = controllers[side].zip(controllers[1 - side]);
        let bones = both[side];
        let found = touch.zip(joint(bones.bicep).zip(joint(bones.forearm)));
        let near = found.filter(|((_, (_, by)), (_, elbow))| by.distance(*elbow) < ELBOW_NEAR_M);
        let Some((((_, own), (_, by)), (shoulder, elbow))) = near else {
            elbow_log[side] = 0.0;
            continue;
        };
        elbow_log[side] += time.delta_secs();
        if elbow_log[side] >= ELBOW_LOG_S {
            elbow_log[side] = 0.0;
            let seen = |at: Vec3| {
                let from = at - shoulder;
                let out = from.dot(right) * if side == 1 { -1.0 } else { 1.0 };
                format!("{out:.2} out, {:.2} up, {:.2} back", from.y, from.dot(back))
            };
            info!(
                "vr: a hand at the {} elbow; from its shoulder: the drawn elbow {}; the touching hand {}; the arm's own controller {}",
                ["right", "left"][side],
                seen(elbow),
                seen(by),
                seen(own),
            );
        }
    }
    changed.left(&transforms);
}

/// Where a hand is held: its wrist, the controller's turn (the held hand's
/// frame, for the elbow) and the hand bone's own turn (`hand`),
/// the elbow's pull from the pose (`posed`: down, back, out) and how far it
/// follows the controller's angle instead (`follow`), the reach's `scale`
/// from the shoulder, and the share of the hand's turn about the forearm
/// the forearm takes (`twist`); out of the arm's reach, it stretches to it,
/// up to `stretch` times its length (the elbow and the wrist moved out
/// along their bones, the skin between them drawn out).
struct Hold {
    wrist: Vec3,
    turn: Quat,
    hand: Quat,
    posed: Vec3,
    follow: f32,
    /// How far the elbow is turned about the line from the shoulder to the
    /// hand (radians, about that way), over all the rest: a right arm's
    /// positive, a left arm's negative, from out to down to in (`elbow_in`).
    inward: f32,
    scale: f32,
    twist: f32,
    /// How far the arm may stretch to reach (times its own length).
    stretch: f32,
    /// How long the arm is drawn from shoulder to wrist (the world's
    /// metres): the player's own (`arm_length`), or the character's (None).
    length: Option<f32>,
    /// How much of the way the elbow's pull goes to where it is wanted this
    /// frame (1 at once; less, steadier: `elbow_lag`), and the body's right
    /// and back it is kept against.
    steady: f32,
    frame: (Vec3, Vec3),
}

/// `arm` turned to `hold`.
fn reach_arm(
    arm: &Arm,
    hold: &Hold,
    (transforms, parents): (&mut Query<&mut Transform>, &Query<&ChildOf>),
    pulled: &mut Option<Vec3>,
) -> Option<()> {
    let at = |bone: Entity, transforms: &Query<&mut Transform>| world_of(bone, transforms, parents);
    let over_of = |bone: Entity, transforms: &Query<&mut Transform>| {
        world_of(parents.get(bone).ok()?.parent(), transforms, parents)
    };
    let turn_of = |at: &bevy::math::Affine3A| at.to_scale_rotation_translation().1;
    let shoulder = Vec3::from(at(arm.bicep, transforms)?.translation);
    let elbow_was = Vec3::from(at(arm.forearm, transforms)?.translation);
    let wrist_was = Vec3::from(at(arm.hand, transforms)?.translation);
    let (upper, lower) = (shoulder.distance(elbow_was), elbow_was.distance(wrist_was));
    let target = shoulder + (hold.wrist - shoulder) * hold.scale.max(0.1);
    if !target.is_finite() {
        return None;
    }
    // The arm as long as the player's (a Wookiee's drawn in, a short arm
    // out): an arm much longer than the reach bends hard at the elbow, and
    // the elbow swings with every small move of the hand.
    let fit = hold.length.map_or(1.0, |length| {
        (length / (upper + lower).max(1e-4)).clamp(0.5, 2.0)
    });
    // Each node of the arm moved in step (`Arm::chain`; else the forearm
    // and the hand).
    let chain: Vec<Entity> = if arm.chain.iter().any(Option::is_some) {
        arm.chain.iter().flatten().copied().collect()
    } else {
        vec![arm.forearm, arm.hand]
    };
    // A rigid arm (pieces, not skin) is neither drawn in nor out: its
    // pieces would part, and sized whole it looked wrong. It reaches as far
    // as it is long.
    let fit = if arm.rigid { 1.0 } else { fit };
    if (fit - 1.0).abs() > 1e-3 {
        for &bone in &chain {
            if let Ok(mut local) = transforms.get_mut(bone) {
                local.translation *= fit;
            }
        }
    }
    let (upper, lower) = (upper * fit, lower * fit);
    // Out of reach: the arm drawn out to it, as far as it may, each part
    // in step (the upper arm alone drawn out bent it inward oddly).
    let most = if arm.rigid {
        1.0
    } else {
        hold.stretch.max(1.0)
    };
    let stretch =
        (shoulder.distance(target) / ((upper + lower) * 0.998).max(1e-4)).clamp(1.0, most);
    if stretch > 1.0 {
        for &bone in &chain {
            if let Ok(mut local) = transforms.get_mut(bone) {
                local.translation *= stretch;
            }
        }
    }
    let (upper, lower) = (upper * stretch, lower * stretch);
    // The elbow pulled down, back and out, and toward where the forearm
    // runs from the held hand (the held frame's +Z, back from the fingers).
    let forearm_guess = target + hold.turn * Vec3::Z * lower;
    // Near full reach (an arm hanging, an arm held out) the controller's
    // angle says little of where the elbow should be: the pose's pull takes
    // over.
    let out = shoulder.distance(target) / (upper + lower).max(1e-4);
    let follow = hold.follow.clamp(0.0, 1.0) * (1.0 - smoothstep(0.85, 0.98, out));
    let pole = hold.posed.normalize_or_zero() * (1.0 - follow)
        + (forearm_guess - shoulder).normalize_or_zero() * follow;
    // Steadied: the pull kept against the body (its right, up and back),
    // moving `steady` of the way to this frame's.
    let (right, back) = hold.frame;
    let up = back.cross(right);
    let against = Vec3::new(pole.dot(right), pole.dot(up), pole.dot(back));
    let against = match *pulled {
        Some(was) if against.is_finite() => was.lerp(against, hold.steady.clamp(0.0, 1.0)),
        _ => against,
    };
    *pulled = against.is_finite().then_some(against);
    let pole = right * against.x + up * against.y + back * against.z;
    // A pull along the arm's own line (an arm hanging, pulled down) leaves
    // the elbow free to fall any way: its level part (back and out) added
    // the more, the more nearly along the line it lies.
    let pole = match ((target - shoulder).try_normalize(), pole.try_normalize()) {
        (Some(line), Some(way)) => {
            let across = (way - line * way.dot(line)).length();
            // More back than out: an arm that hangs bends behind the body.
            let level = hold.posed - up * hold.posed.dot(up);
            let level = (level - right * level.dot(right) * 0.5).normalize_or_zero();
            way + level * (1.0 - smoothstep(0.2, 0.5, across)) * 2.0
        }
        _ => pole,
    };
    let pole = match (target - shoulder).try_normalize() {
        Some(line) => Quat::from_axis_angle(line, hold.inward) * pole,
        None => pole,
    };
    let (elbow, wrist) = solve(shoulder, upper, lower, target, pole)?;
    // Each bone turned so the next joint goes where it should, from where
    // the bones above now have it.
    for (bone, from, next, now) in [
        (arm.bicep, shoulder, arm.forearm, elbow),
        (arm.forearm, elbow, arm.hand, wrist),
    ] {
        let over = over_of(bone, transforms)?;
        let place = at(bone, transforms)?;
        let was = Vec3::from(at(next, transforms)?.translation);
        let wanted = turn_toward(turn_of(&place), was - from, now - from);
        let local = (turn_of(&over).inverse() * wanted).normalize();
        if !local.is_finite() {
            return None;
        }
        transforms.get_mut(bone).ok()?.rotation = local;
    }
    // The hand as the controller holds it, the forearm taking a share of
    // its turn about the forearm.
    let hand = hold.hand;
    if !hand.is_finite() || !wrist.is_finite() {
        return None;
    }
    let forearm = turn_of(&at(arm.forearm, transforms)?);
    if let Some(axis) = (wrist - elbow).try_normalize()
        && hold.twist > 0.0
    {
        let twist = twist_about(forearm.inverse() * hand, forearm.inverse() * axis);
        let shared = Quat::IDENTITY.slerp(twist, hold.twist.clamp(0.0, 1.0));
        let over = over_of(arm.forearm, transforms)?;
        transforms.get_mut(arm.forearm).ok()?.rotation =
            (turn_of(&over).inverse() * forearm * shared).normalize();
    }
    let over = over_of(arm.hand, transforms)?;
    transforms.get_mut(arm.hand).ok()?.rotation = (turn_of(&over).inverse() * hand).normalize();
    Some(())
}

/// The left hand bone's turn holding as the right controller's `right`
/// does, mirrored across the plane square to `way`: the left controller's
/// frame is the right's mirrored, its own x (across the palm) flipped too,
/// then the left bone's `offset` from it.
fn mirrored_grip(right: Quat, way: Vec3, offset: Quat) -> Option<Quat> {
    let way = way.try_normalize()?;
    let across = Mat3::IDENTITY - Mat3::from_cols(way * way.x, way * way.y, way * way.z) * 2.0;
    let own = Mat3::from_diagonal(Vec3::new(-1.0, 1.0, 1.0));
    let left = Quat::from_mat3(&(across * Mat3::from_quat(right) * own)).normalize();
    left.is_finite().then(|| (left * offset).normalize())
}

/// A hand's reach into a wall: its middle is kept this far short of it
/// (metres).
const WALL_MARGIN_M: f32 = 0.05;
/// Another character, to a hand: a standing column this wide (metres) as
/// tall as it is.
const BODY_RADIUS_M: f32 = 0.18;
/// Game units a metre (`asset_ja::UNIT`).
const UNIT: f32 = asset_ja::UNIT;

/// How far a hand whose middle is at `middle` must come back toward the
/// shoulder to stay `WALL_MARGIN_M` short of a wall between them: `hit`
/// traces the level from one to the other (a little past) and says how far
/// along it met it.
fn short_of_walls(shoulder: Vec3, middle: Vec3, hit: impl Fn(Vec3, Vec3) -> Option<f32>) -> Vec3 {
    let way = middle - shoulder;
    let Some(along) = way.try_normalize() else {
        return Vec3::ZERO;
    };
    let past = middle + along * WALL_MARGIN_M;
    match hit(shoulder, past) {
        Some(fraction) => {
            let wall = shoulder + (past - shoulder) * fraction;
            let wanted = wall - along * WALL_MARGIN_M;
            // Never back past the shoulder.
            let back = (middle - wanted).dot(along).clamp(0.0, way.length());
            -along * back
        }
        None => Vec3::ZERO,
    }
}

/// How far a hand at `middle` must move to keep out of other characters
/// (`(feet, height)`, Bevy's space, Y up): straight out of each one's
/// column it is inside, by the deepest.
fn out_of_bodies(middle: Vec3, others: impl Iterator<Item = (Vec3, f32)>) -> Vec3 {
    let clear = BODY_RADIUS_M + HAND_RADIUS_M;
    others
        .filter(|(feet, height)| middle.y >= feet.y && middle.y <= feet.y + height)
        .map(|(feet, _)| {
            let off = Vec3::new(middle.x - feet.x, 0.0, middle.z - feet.z);
            let distance = off.length();
            off.try_normalize().unwrap_or(Vec3::X) * (clear - distance).max(0.0)
        })
        .max_by(|a, b| a.length().total_cmp(&b.length()))
        .unwrap_or(Vec3::ZERO)
}

/// Where a support hand's palm lies from its wrist on a gun (`aimed_grip`):
/// along the hand, and out toward the palm's face (metres; JA's `PALM`, a
/// hand 9 cm to the knuckles).
const AIMED_PALM: (f32, f32) = (0.045, 0.02);

/// How far a hand on a staff's grip may draw its arm out at least (times
/// its length).
const STAFF_STRETCH: f32 = 3.0;

/// How much of the arm's whole reach a hand on a staff may ask for.
const REACH_SHARE: f32 = 0.95;
/// How far along a staff a hand slides to stay in reach, at most (metres).
const MOST_SLIDE_M: f32 = 0.6;
/// A held gun's thickness about its barrel, and a hand's (metres).
const GUN_RADIUS_M: f32 = 0.04;
const HAND_RADIUS_M: f32 = 0.045;

/// How far along `way` from a point `off` from the shoulder a hand must
/// slide to be within `most` of it: none when it is; else the nearer of
/// the two places at `most`, or the nearest place there is when none is
/// that near; at most `MOST_SLIDE_M` either way.
fn within_reach(off: Vec3, way: Vec3, most: f32) -> f32 {
    let way = way.normalize_or_zero();
    if off.length() <= most || way == Vec3::ZERO {
        return 0.0;
    }
    let along = off.dot(way);
    let spare = along * along - off.length_squared() + most * most;
    let slide = if spare < 0.0 {
        -along
    } else {
        let root = spare.sqrt();
        let (a, b) = (-along - root, -along + root);
        if a.abs() < b.abs() { a } else { b }
    };
    slide.clamp(-MOST_SLIDE_M, MOST_SLIDE_M)
}

/// How far the hand at `points` (its wrist, its middle) must move to keep
/// out of a gun lying from `gun.0` to `gun.1`: the deepest of them pushed
/// straight off its barrel (toward the body's left when it is on it).
fn out_of(gun: (Vec3, Vec3), points: [Vec3; 2], right: Vec3) -> Vec3 {
    let clear = GUN_RADIUS_M + HAND_RADIUS_M;
    points
        .into_iter()
        .filter(|point| point.is_finite())
        .map(|point| {
            let on = nearest_on(gun, point);
            let off = point - on;
            let distance = off.length();
            let way = off.try_normalize().unwrap_or(-right);
            way * (clear - distance).max(0.0)
        })
        .max_by(|a, b| a.length().total_cmp(&b.length()))
        .unwrap_or(Vec3::ZERO)
}

/// The point of the segment `(a, b)` nearest `p`.
fn nearest_on((a, b): (Vec3, Vec3), p: Vec3) -> Vec3 {
    let ab = b - a;
    let t = if ab.length_squared() > 1e-9 {
        ((p - a).dot(ab) / ab.length_squared()).clamp(0.0, 1.0)
    } else {
        0.0
    };
    a + ab * t
}

/// 0 below `from`, 1 above `to`, eased between.
fn smoothstep(from: f32, to: f32, x: f32) -> f32 {
    let t = ((x - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The part of `turn` about `axis` (both in one space; the swing-twist
/// split's twist).
fn twist_about(turn: Quat, axis: Vec3) -> Quat {
    let along = axis * Vec3::new(turn.x, turn.y, turn.z).dot(axis);
    let twist = Quat::from_xyzw(along.x, along.y, along.z, turn.w);
    if twist.length_squared() < 1e-12 {
        Quat::IDENTITY
    } else {
        twist.normalize()
    }
}

/// `angle` (radians) brought into -π..π.
pub(super) fn wrapped(angle: f32) -> f32 {
    (angle + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI
}

/// `turn` turned on so its way `was` points along `now`.
fn turn_toward(turn: Quat, was: Vec3, now: Vec3) -> Quat {
    match (was.try_normalize(), now.try_normalize()) {
        (Some(was), Some(now)) => Quat::from_rotation_arc(was, now) * turn,
        _ => turn,
    }
}

/// Where `entity` stands this frame (the world), from its and its
/// ancestors' transforms as they stand now.
pub(super) fn world_of(
    entity: Entity,
    transforms: &Query<&mut Transform>,
    parents: &Query<&ChildOf>,
) -> Option<bevy::math::Affine3A> {
    let mut place = transforms.get(entity).ok()?.compute_affine();
    let mut at = entity;
    while let Ok(parent) = parents.get(at) {
        at = parent.parent();
        place = transforms.get(at).ok()?.compute_affine() * place;
    }
    Some(place)
}

/// The head's names: the skin's bone, else a creature's.
const HEAD: [&str; 2] = ["head_g", "head"];

/// Another character's arms, upper torso and head by the model's node
/// indices (`rig_of`), for a co-op player's tracked pose (`coop`).
#[derive(Clone, Copy)]
pub(super) struct Rig {
    arms: [ArmIr; 2],
    torso: Option<usize>,
    head: Option<usize>,
}

/// A rig's bones as drawn (`Rig::on`).
#[derive(Clone, Copy)]
pub(super) struct RigOn {
    pub arms: [Arm; 2],
    pub torso: Option<Entity>,
    pub head: Option<Entity>,
}

/// A model's rig, if it has both arms (`arms_of`).
pub(super) fn rig_of(ir: &asset_odyssey::model::ModelIr) -> Option<Rig> {
    Some(Rig {
        arms: arms_of(ir)?,
        torso: TORSO.iter().find_map(|name| ir.node_index(name)),
        head: HEAD.iter().find_map(|name| ir.node_index(name)),
    })
}

impl Rig {
    /// Its bones among a drawn body's node entities.
    pub(super) fn on(&self, nodes: &[Entity]) -> Option<RigOn> {
        let node = |at: usize| nodes.get(at).copied();
        let arm = |side: &ArmIr| {
            let [bicep, forearm, hand] = side.nodes.map(node);
            Some(Arm {
                bicep: bicep?,
                forearm: forearm?,
                hand: hand?,
                hook: side.hook.and_then(node),
                offset: side.offset,
                chain: side.chain.map(|at| at.and_then(node)),
                rigid: side.rigid,
            })
        };
        Some(RigOn {
            arms: [arm(&self.arms[0])?, arm(&self.arms[1])?],
            torso: self.torso.and_then(node),
            head: self.head.and_then(node),
        })
    }
}

/// Another character's arm reaching for a co-op player's tracked hand
/// (`coop::others_posed`): its wrist at `wrist`, the held hand's frame
/// `turn` (-Z to the fingers, as `reach` has a controller's), the elbow
/// pulled as the own arms' are, `weight` of the way from the game's pose.
/// Every bone it moves is noted in `changed` first.
#[allow(clippy::too_many_arguments)]
pub(super) fn reach_other(
    arm: &Arm,
    (wrist, turn): (Vec3, Quat),
    left: bool,
    frame: (Vec3, Vec3),
    settings: &super::VrSettings,
    (steady, weight): (f32, f32),
    pulled: &mut Option<Vec3>,
    (transforms, parents, changed): (&mut Query<&mut Transform>, &Query<&ChildOf>, &mut Changed),
) -> Option<()> {
    let (right, back) = frame;
    let mirror = if left { 1.0 } else { -1.0 };
    let posed = -Vec3::Y + right * -mirror * settings.elbow_out + back * ELBOW_BACK;
    let mut bones = vec![arm.bicep, arm.forearm, arm.hand];
    for bone in arm.chain.iter().flatten() {
        if !bones.contains(bone) {
            bones.push(*bone);
        }
    }
    let before: Vec<(Entity, Transform)> = bones
        .iter()
        .filter_map(|bone| Some((*bone, *transforms.get(*bone).ok()?)))
        .collect();
    for (bone, _) in &before {
        changed.note(*bone, transforms);
    }
    let hold = Hold {
        wrist,
        turn,
        hand: (turn * arm.offset).normalize(),
        posed,
        follow: settings.elbow_follow,
        inward: mirror * -settings.elbow_in.to_radians(),
        scale: 1.0,
        twist: settings.forearm_twist,
        stretch: settings.arm_stretch,
        length: None,
        steady,
        frame,
    };
    let reached = reach_arm(arm, &hold, (transforms, parents), pulled);
    if reached.is_none() || weight < 1.0 {
        let weight = if reached.is_some() { weight } else { 0.0 };
        for (bone, was) in before {
            if let Ok(mut local) = transforms.get_mut(bone) {
                local.translation = was.translation.lerp(local.translation, weight);
                local.rotation = was.rotation.slerp(local.rotation, weight);
            }
        }
    }
    reached
}

#[cfg(test)]
mod tests {
    use super::*;
    use asset_odyssey::model::ModelIr;

    /// A person's arms after `before` other nodes: where its arms stand in
    /// the node list is its own.
    fn person(name: &str, before: usize) -> ModelIr {
        use asset_odyssey::model::{IDENTITY, NodeIr};
        let node = |name: String, parent: Option<usize>, at: [f32; 3]| {
            let mut world = IDENTITY;
            for (row, at) in at.into_iter().enumerate() {
                world[row][3] = at;
            }
            NodeIr {
                name,
                parent,
                translation: [0.0; 3],
                rotation: [0.0, 0.0, 0.0, 1.0],
                world,
                animated: true,
            }
        };
        let mut nodes = vec![node("root".into(), None, [0.0; 3])];
        for n in 0..before {
            nodes.push(node(format!("other{n}"), Some(0), [0.0; 3]));
        }
        for (side, x) in [("r", 0.2), ("l", -0.2)] {
            for (part, (bone, up)) in [("bicep_g", 1.4), ("forearm_g", 1.1), ("hand_g", 0.9)]
                .into_iter()
                .enumerate()
            {
                let parent = if part == 0 { 0 } else { nodes.len() - 1 };
                nodes.push(node(format!("{side}{bone}"), Some(parent), [x, 0.0, up]));
            }
        }
        ModelIr {
            id: 0,
            name: name.into(),
            supermodel: None,
            nodes,
            meshes: vec![],
            lights: vec![],
            emitters: vec![],
            animations: vec![],
            animation_scale: 1.0,
            affected_by_fog: true,
            refusals: vec![],
            folded: vec![],
        }
    }

    /// A scene with `ir` as its one model.
    fn scene_of(ir: ModelIr) -> crate::scene::SceneContent {
        crate::scene::SceneContent(Box::new(crate::viewer::LoadedScene {
            models: vec![crate::viewer::Placed::at(ir, [0.0; 3])],
            ..default()
        }))
    }

    /// Another area's scene has another body under the same model index: the
    /// arms are that body's, not those of the one before.
    #[test]
    fn the_arms_are_the_body_s_in_each_scene() {
        let mut app = App::new();
        app.init_resource::<BodyArms>()
            .init_resource::<super::super::VrSettings>()
            .add_systems(Update, find_arms);
        for (name, before) in [("pfbim", 2), ("pmbim", 7), ("pfbim", 2)] {
            let ir = person(name, before);
            let nodes: Vec<Entity> = (ir.nodes.iter())
                .map(|_| app.world_mut().spawn_empty().id())
                .collect();
            let at = |bone: &str| nodes[ir.node_index(bone).expect(bone)];
            let wanted = [
                ["rbicep_g", "rforearm_g", "rhand_g"].map(at),
                ["lbicep_g", "lforearm_g", "lhand_g"].map(at),
            ];
            app.insert_resource(scene_of(ir)).insert_resource(OwnHeld {
                kotor: Some((0, nodes)),
                ..default()
            });
            app.update();
            let arms = app.world().resource::<BodyArms>().arms.clone();
            let found = arms.expect("a person's arms");
            let found = [0, 1].map(|n| [found[n].bicep, found[n].forearm, found[n].hand]);
            assert_eq!(found, wanted, "{name}");
        }
    }

    #[test]
    fn an_arm_out_of_reach_stretches_to_the_hand() {
        use bevy::ecs::system::RunSystemOnce;
        let mut world = World::new();
        let torso = world.spawn(Transform::default()).id();
        let bicep = world.spawn((Transform::default(), ChildOf(torso))).id();
        let forearm = world
            .spawn((Transform::from_xyz(0.0, 0.0, -0.3), ChildOf(bicep)))
            .id();
        let hand = world
            .spawn((Transform::from_xyz(0.0, 0.0, -0.25), ChildOf(forearm)))
            .id();
        let arm = Arm {
            bicep,
            forearm,
            hand,
            hook: None,
            offset: Quat::IDENTITY,
            chain: [None; CHAIN],
            rigid: false,
        };
        // 0.7 m off: past its 0.55 m, within 1.6 times it.
        let wrist = Vec3::new(0.0, -0.3, -0.63);
        world
            .run_system_once(
                move |mut transforms: Query<&mut Transform>, parents: Query<&ChildOf>| {
                    let hold = Hold {
                        wrist,
                        turn: Quat::IDENTITY,
                        hand: Quat::IDENTITY,
                        posed: Vec3::NEG_Y,
                        follow: 0.0,
                        inward: 0.0,
                        scale: 1.0,
                        twist: 0.0,
                        stretch: 1.6,
                        length: None,
                        steady: 1.0,
                        frame: (Vec3::X, Vec3::Z),
                    };
                    reach_arm(&arm, &hold, (&mut transforms, &parents), &mut None).unwrap();
                    let at = world_of(hand, &transforms, &parents).unwrap();
                    assert!(Vec3::from(at.translation).distance(wrist) < 2e-3, "{at:?}");
                },
            )
            .unwrap();
    }

    #[test]
    fn an_arm_drawn_to_the_players_length_still_reaches() {
        use bevy::ecs::system::RunSystemOnce;
        let mut world = World::new();
        let torso = world.spawn(Transform::default()).id();
        let bicep = world.spawn((Transform::default(), ChildOf(torso))).id();
        // A Wookiee's arm, 0.9 m long.
        let forearm = world
            .spawn((Transform::from_xyz(0.0, 0.0, -0.5), ChildOf(bicep)))
            .id();
        let hand = world
            .spawn((Transform::from_xyz(0.0, 0.0, -0.4), ChildOf(forearm)))
            .id();
        let arm = Arm {
            bicep,
            forearm,
            hand,
            hook: None,
            offset: Quat::IDENTITY,
            chain: [None; CHAIN],
            rigid: false,
        };
        let wrist = Vec3::new(0.0, -0.2, -0.45);
        world
            .run_system_once(
                move |mut transforms: Query<&mut Transform>, parents: Query<&ChildOf>| {
                    let hold = Hold {
                        wrist,
                        turn: Quat::IDENTITY,
                        hand: Quat::IDENTITY,
                        posed: Vec3::NEG_Y,
                        follow: 0.0,
                        inward: 0.0,
                        scale: 1.0,
                        twist: 0.0,
                        stretch: 1.6,
                        length: Some(0.6),
                        steady: 1.0,
                        frame: (Vec3::X, Vec3::Z),
                    };
                    reach_arm(&arm, &hold, (&mut transforms, &parents), &mut None).unwrap();
                    let at = |bone| {
                        Vec3::from(world_of(bone, &transforms, &parents).unwrap().translation)
                    };
                    assert!(at(hand).distance(wrist) < 2e-3);
                    let length = at(bicep).distance(at(forearm)) + at(forearm).distance(at(hand));
                    assert!((length - 0.6).abs() < 2e-3, "{length}");
                },
            )
            .unwrap();
    }

    #[test]
    fn a_hand_stops_short_of_a_wall() {
        // A wall half way from the shoulder to past the hand.
        let shoulder = Vec3::ZERO;
        let middle = Vec3::new(0.0, 0.0, -0.6);
        let back = short_of_walls(shoulder, middle, |_, _| Some(0.5));
        let ended = middle + back;
        let wall = -(0.6 + WALL_MARGIN_M) * 0.5;
        assert!((ended.z - (wall + WALL_MARGIN_M)).abs() < 1e-5, "{ended:?}");
        // No wall: nothing.
        assert_eq!(short_of_walls(shoulder, middle, |_, _| None), Vec3::ZERO);
    }

    #[test]
    fn a_hand_keeps_out_of_another_body() {
        let feet = Vec3::new(0.1, 0.0, 0.0);
        let push = out_of_bodies(Vec3::new(0.0, 1.0, 0.0), [(feet, 1.8)].into_iter());
        assert!(push.x < 0.0);
        assert!((push.length() - (BODY_RADIUS_M + HAND_RADIUS_M - 0.1)).abs() < 1e-5);
        // Above its head: nothing.
        assert_eq!(
            out_of_bodies(Vec3::new(0.0, 2.0, 0.0), [(feet, 1.8)].into_iter()),
            Vec3::ZERO
        );
    }

    #[test]
    fn a_hand_slides_along_a_staff_into_reach() {
        // In reach: stays.
        assert_eq!(within_reach(Vec3::new(0.0, 0.0, -0.5), Vec3::X, 0.6), 0.0);
        // 0.7 m out along the staff's line, the shoulder 0.3 off it: slides
        // back toward the shoulder until 0.6 away.
        let off = Vec3::new(0.7, 0.0, -0.3);
        let slide = within_reach(off, Vec3::X, 0.6);
        assert!(slide < 0.0);
        assert!(((off + Vec3::X * slide).length() - 0.6).abs() < 1e-4);
        // Never further than MOST_SLIDE_M.
        assert!(within_reach(Vec3::new(2.0, 0.0, -0.3), Vec3::X, 0.6) >= -MOST_SLIDE_M);
    }

    #[test]
    fn a_free_hand_keeps_out_of_a_gun() {
        let gun = (Vec3::ZERO, Vec3::new(0.0, 0.0, -0.3));
        // A hand 2 cm off the barrel: pushed out to clear it, sideways.
        let push = out_of(
            gun,
            [Vec3::new(0.02, 0.0, -0.15), Vec3::new(0.5, 0.0, 0.0)],
            Vec3::X,
        );
        assert!((push.length() - (GUN_RADIUS_M + HAND_RADIUS_M - 0.02)).abs() < 1e-5);
        assert!(push.x > 0.0);
        // Clear of it: nothing.
        assert_eq!(
            out_of(gun, [Vec3::new(0.3, 0.0, 0.0); 2], Vec3::X),
            Vec3::ZERO
        );
    }

    #[test]
    fn a_mirrored_grip_is_the_right_hands_reflected() {
        // A right controller turned a quarter about up; mirrored across the
        // plane square to x, its forward (-z) keeps, its sideways turn
        // reverses, and the result is a true turn.
        let right = Quat::from_rotation_y(0.4) * Quat::from_rotation_x(0.3);
        let left = mirrored_grip(right, Vec3::X, Quat::IDENTITY).unwrap();
        let mirror = |v: Vec3| Vec3::new(-v.x, v.y, v.z);
        // Its y and z axes are the right's mirrored; its x the mirror's
        // flipped (a left hand's x points the other way across its palm).
        assert!((left * Vec3::Y - mirror(right * Vec3::Y)).length() < 1e-5);
        assert!((left * Vec3::Z - mirror(right * Vec3::Z)).length() < 1e-5);
        assert!((left * Vec3::X + mirror(right * Vec3::X)).length() < 1e-5);
    }

    #[test]
    fn the_twist_about_an_axis_is_split_out() {
        let axis = Vec3::new(0.0, 0.0, 1.0);
        let twist = Quat::from_axis_angle(axis, 0.8);
        let swing = Quat::from_axis_angle(Vec3::X, 0.4);
        let found = twist_about(swing * twist, axis);
        assert!(found.angle_between(twist) < 1e-4, "{found:?}");
        assert!(twist_about(swing, axis).angle_between(Quat::IDENTITY) < 1e-4);
    }

    #[test]
    fn a_limb_keeps_its_lengths_and_bends_toward_the_pole() {
        let shoulder = Vec3::ZERO;
        let target = Vec3::new(0.0, 0.0, -0.4);
        let (elbow, wrist) = solve(shoulder, 0.3, 0.25, target, Vec3::NEG_Y).unwrap();
        assert!((elbow.distance(shoulder) - 0.3).abs() < 1e-4);
        assert!((wrist.distance(elbow) - 0.25).abs() < 1e-4);
        assert!(wrist.distance(target) < 1e-4);
        assert!(elbow.y < -0.1, "{elbow:?}");
        // Out of reach: straight toward it.
        let (elbow, wrist) =
            solve(shoulder, 0.3, 0.25, Vec3::new(0.0, 0.0, -2.0), Vec3::NEG_Y).unwrap();
        assert!(
            elbow.y.abs() < 0.02 && wrist.z < -0.54,
            "{elbow:?} {wrist:?}"
        );
    }

    #[test]
    fn a_hand_held_as_at_rest_stands_as_at_rest() {
        // A left arm hanging at the model's side (game space, Z up), the
        // hand bone turned somehow.
        let forearm = Mat4::from_translation(Vec3::new(0.25, 0.0, 1.0));
        let bone = Quat::from_euler(EulerRot::XYZ, 0.3, -0.7, 1.1);
        let hand = Mat4::from_rotation_translation(bone, Vec3::new(0.25, 0.0, 0.75));
        let offset = hand_offset(forearm, hand, true).unwrap();
        // Held as the arm hangs: fingers down (-Z of the frame = -Z of the
        // model), palm inward (-X of the model, toward its middle).
        let held = Quat::from_mat3(&Mat3::from_cols(Vec3::NEG_X, Vec3::NEG_Y, Vec3::Z));
        // That frame's own axes: side = inward = -X, back = +Z, up = back × side.
        let up = Vec3::Z.cross(Vec3::NEG_X);
        assert_eq!(up, Vec3::NEG_Y);
        assert!((held * offset).angle_between(bone) < 1e-4);
    }

    #[test]
    fn elbows_in_brings_each_elbow_to_its_side_and_leaves_the_hand() {
        // As `reach_arm` turns the pull: out to down to in, for each arm;
        // for one that hangs, out to back.
        let turned = |mirror: f32, line: Vec3, degrees: f32| {
            let out = Vec3::X * -mirror;
            let pole = out + Vec3::NEG_Y;
            let pole = Quat::from_axis_angle(line, mirror * -degrees.to_radians()) * pole;
            let (elbow, wrist) = solve(Vec3::ZERO, 0.3, 0.25, line * 0.4, pole).unwrap();
            assert!(wrist.distance(line * 0.4) < 1e-4);
            (elbow.dot(out), elbow)
        };
        for mirror in [-1.0, 1.0] {
            let ahead = |degrees| turned(mirror, Vec3::NEG_Z, degrees).0;
            assert!(ahead(20.0) < ahead(0.0) - 0.02);
            assert!(ahead(45.0).abs() < 1e-3, "straight down");
            assert!(ahead(-20.0) > ahead(0.0));
            let (out, hangs) = turned(mirror, Vec3::NEG_Y, 60.0);
            assert!(hangs.z > 0.05 && out < 0.15, "behind the body: {hangs:?}");
        }
    }

    #[test]
    fn an_arm_reaches_the_wrist_and_its_hand_turns_as_held() {
        use bevy::ecs::system::RunSystemOnce;
        let mut world = World::new();
        // Game space under Bevy's (Z up turned to Y up), a torso, an arm
        // hanging down its side, an extra node over the hand.
        let scene = world
            .spawn(Transform::from_rotation(crate::scene::game_to_bevy()))
            .id();
        let torso = world
            .spawn((Transform::from_xyz(0.0, 0.0, 1.4), ChildOf(scene)))
            .id();
        let bicep = world
            .spawn((
                Transform::from_xyz(0.2, 0.0, 0.0).with_rotation(Quat::from_rotation_y(0.3)),
                ChildOf(torso),
            ))
            .id();
        let forearm = world
            .spawn((Transform::from_xyz(0.0, 0.0, -0.3), ChildOf(bicep)))
            .id();
        let link = world
            .spawn((Transform::from_xyz(0.0, 0.0, -0.1), ChildOf(forearm)))
            .id();
        let hand = world
            .spawn((Transform::from_xyz(0.0, 0.0, -0.15), ChildOf(link)))
            .id();
        let offset = Quat::from_euler(EulerRot::XYZ, 0.2, 0.4, -0.6);
        let arm = Arm {
            bicep,
            forearm,
            hand,
            hook: None,
            offset,
            chain: [None; CHAIN],
            rigid: false,
        };
        let wrist = Vec3::new(0.3, 1.2, -0.35);
        let turn = Quat::from_euler(EulerRot::YXZ, 0.5, -0.3, 0.1);
        world
            .run_system_once(
                move |mut transforms: Query<&mut Transform>, parents: Query<&ChildOf>| {
                    let hold = Hold {
                        wrist,
                        turn,
                        hand: (turn * offset).normalize(),
                        posed: Vec3::NEG_Y,
                        follow: 0.0,
                        inward: 0.0,
                        scale: 1.0,
                        twist: 0.5,
                        stretch: 1.0,
                        length: None,
                        steady: 1.0,
                        frame: (Vec3::X, Vec3::Z),
                    };
                    reach_arm(&arm, &hold, (&mut transforms, &parents), &mut None).unwrap();
                    let hand_at = world_of(hand, &transforms, &parents).unwrap();
                    assert!(
                        Vec3::from(hand_at.translation).distance(wrist) < 1e-3,
                        "{hand_at:?}"
                    );
                    let (_, held, _) = hand_at.to_scale_rotation_translation();
                    assert!(held.angle_between(turn * offset) < 1e-3);
                    // The elbow below the line from shoulder to wrist.
                    let shoulder =
                        Vec3::from(world_of(bicep, &transforms, &parents).unwrap().translation);
                    let elbow = Vec3::from(
                        world_of(forearm, &transforms, &parents)
                            .unwrap()
                            .translation,
                    );
                    assert!(elbow.y < shoulder.lerp(wrist, 0.5).y, "{elbow:?}");
                },
            )
            .unwrap();
    }
}
