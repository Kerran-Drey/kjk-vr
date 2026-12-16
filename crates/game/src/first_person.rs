//! The first-person camera (`CameraMode::First`): the eye in the player's
//! own head as drawn, looking along the player's view, and the head kept
//! from the eye (`UNSEEN`) so the body, arms and weapons show below it. The
//! head still casts its shadow. JA had the like (`cg_fpls`,
//! left disabled): a headless body with the view at its head's bolt. JA's
//! first-person eye otherwise stands at the eye height over the origin;
//! here the head's eyes are measured from that point and the offset eased
//! (up and down slower, damping the stride's bob), so the view keeps the
//! body's sway without its animations' jolts. A step up or down eases out
//! as JA's client eases it, if quicker (`step_lag`).

use std::collections::{BTreeMap, HashSet};
use std::sync::Arc;

use asset_odyssey::hooks;
use asset_odyssey::model::{MeshIr, ModelIr};
use bevy::camera::visibility::RenderLayers;
use bevy::math::Affine3A;
use bevy::prelude::*;

use sim::{SimId, Snapshot, motion};

use crate::cast;
use crate::scene::{SceneModel, game_to_bevy, to_mat4};
use crate::viewer::LoadedScene;

/// How long the eye takes to close most (63%) of a change in where the
/// head has it from the eye height (seconds): across, and up and down.
const SETTLE_S: f32 = 0.06;
const SETTLE_UP_S: f32 = 0.15;
/// How long a step's rise takes to ease out (seconds): JA's `STEP_TIME` is
/// 0.2, which leaves the eye in the drawn chest on a flight of stairs.
const STEP_S: f32 = 0.12;
/// The most of the steps left to ease out (metres): half JA's
/// `MAX_STEP_CHANGE` (32 units), for the same reason.
const MOST_STEP_M: f32 = 16.0 * collision::UNIT;
/// The farthest the eye strays from the eye height over the origin
/// (metres): a roll's or a knockdown's head goes farther, the eye stays.
const STRAY_M: f32 = 0.5;
/// Where the eyes are in a head model's box: across its middle, this far
/// behind its front (metres), this share of its height up (tuning, the
/// owner's approved look, as are the distances below).
const EYES_BEHIND_FRONT: f32 = 0.05;
const EYES_UP: f32 = 0.6;
/// How far the eye leans out looking straight down (metres): past the
/// chest, so the legs and feet show.
const LEAN_M: f32 = 0.3;
/// How far the eye stands back along the view with a blade in hand
/// (metres): a swing's arm passes before the eyes, not through them.
const BLADE_BACK_M: f32 = 0.12;
/// A head of the body's own (`head_g`, no head model): the eyes this far
/// over its node (metres).
const EYES_OVER_NODE: f32 = 0.1;

/// The render layer that no camera draws. The meshes of the own head go on
/// it in first person, so the eye does not see the inside of the head. The
/// shadow passes draw every shown mesh whatever its layer, so the whole
/// body, head included, still casts its shadow (a hidden `Visibility` took
/// the head out of the shadow too).
const UNSEEN: usize = 13;

/// On a part of the own head that the eye does not see (`FirstPerson::hide`):
/// its meshes, and those of everything under it, go on `UNSEEN`.
#[derive(Component)]
pub(crate) struct Unseen;

/// On the head sub-mesh split out of a mixed head+body skinned mesh
/// (`split_mixed_head_mesh`, e.g. K1 `n_tusken` or TSL `p_mandalorebb`).
#[derive(Component)]
pub(crate) struct SplitHeadMesh;

/// On a body node whose `SplitHeadMesh` descendants are kept from the eye
/// while its sibling body sub-mesh remains visible.
#[derive(Component)]
pub(crate) struct HideSplitHead;

/// On a mesh that `unseen_layers` put on `UNSEEN`.
#[derive(Component)]
pub(crate) struct UnseenMesh;

/// A see-through copy of a helmet's mesh kept from the eye (that mesh),
/// drawn for the eye in its place (`vr_view::helmet`): never hidden itself.
#[derive(Component)]
pub(crate) struct HelmetGlass(pub Entity);

/// Puts the meshes under each `Unseen` part (and `SplitHeadMesh` meshes under
/// each `HideSplitHead` node) on `UNSEEN`, a mesh spawned there later too, and
/// takes back the ones no longer hidden.
#[allow(clippy::type_complexity)]
pub(crate) fn unseen_layers(
    mut commands: Commands,
    parts: Query<Entity, With<Unseen>>,
    split_parents: Query<Entity, With<HideSplitHead>>,
    children: Query<&Children>,
    meshes: Query<(Has<UnseenMesh>, Has<SplitHeadMesh>), (With<Mesh3d>, Without<HelmetGlass>)>,
    marked: Query<Entity, With<UnseenMesh>>,
) {
    let mut under = HashSet::new();
    for part in &parts {
        for entity in std::iter::once(part).chain(children.iter_descendants(part)) {
            let Ok((already, _)) = meshes.get(entity) else {
                continue;
            };
            under.insert(entity);
            if !already {
                commands
                    .entity(entity)
                    .try_insert((UnseenMesh, RenderLayers::layer(UNSEEN)));
            }
        }
    }
    for parent in &split_parents {
        for entity in children.iter_descendants(parent) {
            let Ok((already, is_split_head)) = meshes.get(entity) else {
                continue;
            };
            if !is_split_head {
                continue;
            }
            under.insert(entity);
            if !already {
                commands
                    .entity(entity)
                    .try_insert((UnseenMesh, RenderLayers::layer(UNSEEN)));
            }
        }
    }
    for entity in &marked {
        if !under.contains(&entity) {
            commands
                .entity(entity)
                .try_remove::<(UnseenMesh, RenderLayers)>();
        }
    }
}

/// How much smaller the own muzzle flashes play before the eyes than JA
/// plays them (its flashes are sized to be seen from its camera).
pub const FLASH_SCALE: f32 = 0.4;

/// Whose eyes the camera looks through this frame, if anyone's.
#[derive(Resource, Default)]
pub struct Eyes(pub Option<SimId>);

/// The eye's state from frame to frame.
#[derive(Default)]
pub(crate) struct FirstPerson {
    /// The eye's eased offset from the eye height over the origin (game
    /// space, metres), and where the eye was from it last frame, all told.
    offset: Option<Vec3>,
    shown: Option<Vec3>,
    /// The steps' rise still eased out (metres), and how long ago the
    /// last came (seconds).
    step: (f32, f32),
    /// What of the head is hidden.
    hidden: Vec<Entity>,
    /// Nodes whose split head sub-meshes are hidden (`HideSplitHead`).
    hidden_splits: Vec<Entity>,
    /// Each head model's eyes in its root's space, by scene model.
    eyes: BTreeMap<usize, Option<HungEyes>>,
    /// Each body's head, by scene model.
    heads: BTreeMap<usize, Option<Head>>,
    /// The body whose head was last logged (`head_report`), by scene model.
    reported: Option<usize>,
}

/// What the eye follows this frame.
pub(crate) struct Looking<'a> {
    /// The body: its scene model and its node entities.
    pub body: (usize, &'a [Entity]),
    /// The eye height over the origin (game space, metres).
    pub eye_height: Vec3,
    /// The view angles (degrees).
    pub angles: [f32; 3],
    /// The hand grips a blade.
    pub blade: bool,
    /// How far the player stepped up (or down) since the last frame
    /// (metres, `stepped`).
    pub stepped: f32,
    /// The seconds since the last frame.
    pub dt: f32,
}

/// The scene as drawn this frame: where an entity is (`place`), the head
/// models hung on a node (`hung`), and the models.
pub(crate) struct Drawn<'a> {
    pub place: &'a dyn Fn(Entity) -> Option<Affine3A>,
    pub hung: &'a dyn Fn(Entity) -> Vec<(Entity, usize)>,
    pub scene: &'a LoadedScene,
}

/// Where `entity` is drawn this frame (game space, metres), from its and
/// its ancestors' transforms as posed now (`GlobalTransform` is the last
/// frame's until they propagate).
pub(crate) fn place(
    entity: Entity,
    transforms: &Query<&mut Transform>,
    parents: &Query<&ChildOf>,
) -> Option<Affine3A> {
    let mut place = transforms.get(entity).ok()?.compute_affine();
    let mut at = entity;
    while let Ok(parent) = parents.get(at) {
        at = parent.parent();
        place = transforms.get(at).ok()?.compute_affine() * place;
    }
    Some(Affine3A::from_quat(game_to_bevy().inverse()) * place)
}

/// The models hung on `node` (a body's `headhook`), by their roots and
/// scene models.
pub(crate) fn hung(
    node: Entity,
    children: &Query<&Children>,
    models: &Query<(Entity, &SceneModel)>,
) -> Vec<(Entity, usize)> {
    children
        .get(node)
        .into_iter()
        .flatten()
        .filter_map(|&child| Some((child, models.get(child).ok()?.1.index)))
        .collect()
}

/// A body's head by its nodes: the `headhook` a head model hangs on, and
/// the head it has of its own; either or both.
#[derive(Debug, Clone, PartialEq)]
struct Head {
    hook: Option<usize>,
    own: Option<OwnHead>,
    /// A helmet cut from a body with neither (`helmet_cut`): the nodes that
    /// draw it whole, and those whose meshes are split.
    helmet: Option<(Vec<usize>, Vec<usize>)>,
}

/// Where a helmet begins over the shoulders' joints (metres), and how far
/// over them its wearer's own head reaches.
const COLLAR_M: f32 = 0.08;
const HEAD_M: f32 = 0.35;
/// The shoulders' share of a suit's whole height, for one whose arms have
/// other names.
const SHOULDERS: f32 = 0.76;

/// The suits, whose helmets are modelled on the torso: K1's on Manaan's sea
/// floor and the Leviathan's space walk (`appearance.2da` rows 181 and 279).
/// What this file does for a suit, it does for these two models only.
const SUITS: [&str; 2] = ["watersuit", "spacesuit01"];

/// Whether `body` is a suit (`SUITS`).
pub(crate) fn is_suit(body: &ModelIr) -> bool {
    SUITS
        .iter()
        .any(|suit| body.name.eq_ignore_ascii_case(suit))
}

/// The shoulders' height at rest (metres over its root) of a suit
/// (`is_suit`) without a head by name. None for any other body.
fn headless_shoulders(body: &ModelIr) -> Option<f32> {
    let has = |name: &str| body.node_index(name).is_some();
    if !is_suit(body) || has(hooks::HEAD_HOOK) || has(hooks::HEAD) || has("head") {
        return None;
    }
    let shoulder = ["rbicep_g", "lbicep_g", "rbicep", "lbicep"]
        .iter()
        .filter_map(|name| Some(body.node(name)?.world))
        .map(|world| to_mat4(&world).w_axis.z)
        .reduce(f32::max);
    shoulder.or_else(|| {
        let top = (body.meshes.iter())
            .flat_map(|mesh| rest_points(body, mesh))
            .map(|at| at.z)
            .reduce(f32::max)?;
        Some(top * SHOULDERS)
    })
}

/// How tall the wearer of a body without a head of its own stands (metres):
/// the helmet's top says nothing of where its eyes are. None for a body
/// with a head.
pub(crate) fn wearer_height(body: &ModelIr) -> Option<f32> {
    headless_shoulders(body).map(|shoulders| shoulders + HEAD_M)
}

/// Where a suit's wearer has its eyes, and what its helmet goes with
/// (`suit_eyes`).
#[derive(Debug, Clone, Default)]
pub(crate) struct SuitEyes {
    /// The bones the helmet hangs on: the node, its share of the helmet,
    /// and what takes a place at rest (over the body's root) into its space.
    pub bones: Vec<(usize, f32, Mat4)>,
    /// The eyes at rest, over the middle of the shoulders.
    pub eyes: Vec3,
    /// The way it faces at rest, by its toes.
    pub ahead: Vec2,
}

/// The eyes of the wearer of one of the two suits, `share` of its height
/// up, and the bones its helmet is drawn by: the skin's own, as much as
/// they have of the helmet's corners, so a place taken through them stays
/// where it is in the drawn helmet. None for any other body.
pub(crate) fn suit_eyes(body: &ModelIr, share: f32) -> Option<SuitEyes> {
    let shoulders = headless_shoulders(body)?;
    let at = |name: &str| {
        let node = &body.nodes[body.node_index(name)?];
        Some(to_mat4(&node.world).w_axis.truncate())
    };
    let middle = (at("rbicep_g")? + at("lbicep_g")?) / 2.0;
    let way = |toe: &str, foot: &str| Some((at(toe)? - at(foot)?).truncate());
    let ahead = way("lfoott_g", "lfoot_g")
        .zip(way("rfoott_g", "rfoot_g"))
        .and_then(|(l, r)| (l + r).try_normalize())
        .unwrap_or(Vec2::Y);
    // A mesh that names no texture is not drawn: it counts only when the
    // whole helmet names none.
    let textured = |mesh: &MeshIr| mesh.texture.is_some();
    let helmet = |mesh: &MeshIr| helmet_triangles(body, mesh, shoulders).1;
    let any = (body.meshes.iter()).any(|mesh| textured(mesh) && !helmet(mesh).is_empty());
    let mut bones: Vec<(usize, f32, Mat4)> = Vec::new();
    for mesh in (body.meshes.iter()).filter(|mesh| textured(mesh) || !any) {
        let rest = to_mat4(&body.nodes.get(mesh.node)?.world).inverse();
        // Two meshes may bind a bone each its own way: kept apart.
        let first = bones.len();
        let mut add = |node: usize, weight: f32, bind: Mat4| match bones[first..]
            .iter_mut()
            .find(|(at, ..)| *at == node)
        {
            Some((_, sum, _)) => *sum += weight,
            None => bones.push((node, weight, bind * rest)),
        };
        for corner in helmet(mesh) {
            let corner = corner as usize;
            let skin = mesh.skin.as_ref().and_then(|skin| {
                let slots = skin.vertex_joints.get(corner)?;
                Some((skin, slots, skin.vertex_weights.get(corner)?))
            });
            let Some((skin, slots, weights)) = skin else {
                add(mesh.node, 1.0, Mat4::IDENTITY);
                continue;
            };
            for (&slot, &weight) in slots.iter().zip(weights) {
                let slot = usize::from(slot);
                if weight > 0.0
                    && let (Some(&node), Some(bind)) =
                        (skin.joints.get(slot), skin.inverse_binds.get(slot))
                {
                    add(node, weight, to_mat4(bind));
                }
            }
        }
    }
    let whole: f32 = bones.iter().map(|(_, weight, _)| weight).sum();
    if whole <= 0.0 {
        return None;
    }
    for (_, weight, _) in &mut bones {
        *weight /= whole;
    }
    bones.sort_by(|a, b| b.1.total_cmp(&a.1));
    Some(SuitEyes {
        bones,
        eyes: (middle.truncate()).extend((shoulders + HEAD_M) * share),
        ahead,
    })
}

/// Where `mesh`'s vertices stand at rest (metres over the body's root).
fn rest_points(body: &ModelIr, mesh: &MeshIr) -> Vec<Vec3> {
    let Some(node) = body.nodes.get(mesh.node) else {
        return Vec::new();
    };
    let world = to_mat4(&node.world);
    (mesh.positions.iter())
        .map(|p| world.transform_point3(Vec3::from_array(*p)))
        .collect()
}

/// `mesh`'s triangles below the collar and those of the helmet over it, of
/// a body whose shoulders stand at `shoulders` (metres): a triangle is the
/// helmet's when its middle is over the collar.
fn helmet_triangles(body: &ModelIr, mesh: &MeshIr, shoulders: f32) -> (Vec<u32>, Vec<u32>) {
    let points = rest_points(body, mesh);
    let (mut below, mut over) = (Vec::new(), Vec::new());
    for tri in mesh.indices.as_chunks::<3>().0 {
        let middle = (tri.iter())
            .filter_map(|&at| points.get(at as usize))
            .map(|at| at.z)
            .sum::<f32>()
            / 3.0;
        let side = if middle > shoulders + COLLAR_M {
            &mut over
        } else {
            &mut below
        };
        side.extend_from_slice(tri);
    }
    (below, over)
}

/// Two of `mesh`'s vertices' skin slots and weights blended, `t` of the way
/// from the first: the four heaviest, whole again.
fn blended_skin(
    (a, aw): ([u16; 4], [f32; 4]),
    (b, bw): ([u16; 4], [f32; 4]),
    t: f32,
) -> ([u16; 4], [f32; 4]) {
    let mut slots: Vec<(u16, f32)> = Vec::new();
    let parts =
        (a.into_iter().zip(aw.map(|w| w * (1.0 - t)))).chain(b.into_iter().zip(bw.map(|w| w * t)));
    for (slot, weight) in parts.filter(|(_, weight)| *weight > 0.0) {
        match slots.iter_mut().find(|(at, _)| *at == slot) {
            Some((_, sum)) => *sum += weight,
            None => slots.push((slot, weight)),
        }
    }
    slots.sort_by(|a, b| b.1.total_cmp(&a.1));
    slots.truncate(4);
    let sum: f32 = slots.iter().map(|(_, weight)| weight).sum();
    let (mut joints, mut weights) = ([0; 4], [0.0; 4]);
    for (at, (slot, weight)) in slots.into_iter().enumerate() {
        joints[at] = slot;
        weights[at] = weight / sum;
    }
    (joints, weights)
}

/// A suit's `mesh` with each triangle that crosses the collar cut along it,
/// so the helmet comes off in a clean ring: a triangle taken or left whole
/// tears holes into the chest and leaves shards before the eyes. None for a
/// mesh that does not cross the collar, and for any body but a suit.
pub(crate) fn cut_at_collar(body: &ModelIr, mesh: &MeshIr) -> Option<MeshIr> {
    /// A vertex this near the collar (metres) is on it.
    const ON_M: f32 = 1e-4;
    let collar = headless_shoulders(body)? + COLLAR_M;
    if mesh.dangly.is_some() {
        return None;
    }
    let count = mesh.positions.len();
    let over: Vec<f32> = (rest_points(body, mesh).iter())
        .map(|at| at.z - collar)
        .map(|up| if up.abs() < ON_M { 0.0 } else { up })
        .collect();
    let crosses = |tri: &[u32; 3]| {
        let ups = tri.map(|at| over.get(at as usize).copied().unwrap_or(0.0));
        ups.iter().any(|up| *up > 0.0) && ups.iter().any(|up| *up < 0.0)
    };
    let triangles = mesh.indices.as_chunks::<3>().0;
    if over.len() != count || !triangles.iter().any(crosses) {
        return None;
    }
    let mut out = mesh.clone();
    out.indices.clear();
    let mut made: BTreeMap<(u32, u32), u32> = BTreeMap::new();
    for tri in triangles {
        if !crosses(tri) {
            out.indices.extend_from_slice(tri);
            continue;
        }
        // The corners of the part over the collar and of the one below it.
        let mut parts: [Vec<u32>; 2] = Default::default();
        for n in 0..3 {
            let (from, to) = (tri[n], tri[(n + 1) % 3]);
            let (up, next) = (over[from as usize], over[to as usize]);
            if up >= 0.0 {
                parts[0].push(from);
            }
            if up <= 0.0 {
                parts[1].push(from);
            }
            if up * next < 0.0 {
                // The same point for both triangles on an edge.
                let (a, b) = (from.min(to), from.max(to));
                let at = *made.entry((a, b)).or_insert_with(|| {
                    let (a, b) = (a as usize, b as usize);
                    let t = over[a] / (over[a] - over[b]);
                    let mix = |a: f32, b: f32| a + (b - a) * t;
                    let at = out.positions.len() as u32;
                    let point = |of: &[[f32; 3]]| std::array::from_fn(|i| mix(of[a][i], of[b][i]));
                    out.positions.push(point(&mesh.positions));
                    if mesh.normals.len() == count {
                        let normal = Vec3::from_array(point(&mesh.normals));
                        out.normals.push(normal.normalize_or_zero().to_array());
                    }
                    for (uv, was) in [(&mut out.uv1, &mesh.uv1), (&mut out.uv2, &mesh.uv2)] {
                        if was.len() == count {
                            uv.push(std::array::from_fn(|i| mix(was[a][i], was[b][i])));
                        }
                    }
                    if let (Some(skin), Some(was)) = (&mut out.skin, &mesh.skin)
                        && was.vertex_joints.len() == count
                        && was.vertex_weights.len() == count
                    {
                        let of = |v: usize| (was.vertex_joints[v], was.vertex_weights[v]);
                        let (joints, weights) = blended_skin(of(a), of(b), t);
                        skin.vertex_joints.push(joints);
                        skin.vertex_weights.push(weights);
                    }
                    at
                });
                parts.iter_mut().for_each(|part| part.push(at));
            }
        }
        for part in parts {
            for n in 1..part.len().saturating_sub(1) {
                out.indices.extend([part[0], part[n], part[n + 1]]);
            }
        }
    }
    Some(out)
}

/// The helmet's least and most at rest (metres, over the body's root).
fn helmet_reach(body: &ModelIr) -> Option<([f32; 3], [f32; 3])> {
    let shoulders = headless_shoulders(body)?;
    (body.meshes.iter())
        .flat_map(|mesh| {
            let points = rest_points(body, mesh);
            let (_, over) = helmet_triangles(body, mesh, shoulders);
            over.into_iter()
                .filter_map(|at| points.get(at as usize).copied())
                .collect::<Vec<_>>()
        })
        .map(|at| (at, at))
        .reduce(|(a, b), (c, d)| (a.min(c), b.max(d)))
        .map(|(least, most)| (least.to_array(), most.to_array()))
}

/// The helmet of a body without a head by name (`headless_shoulders`): the
/// nodes whose every mesh, and those under them, is over the collar, and
/// the nodes whose mesh the collar cuts.
fn helmet_cut(body: &ModelIr) -> Option<(Vec<usize>, Vec<usize>)> {
    let shoulders = headless_shoulders(body)?;
    // As they are drawn (`Spawner::mesh`): cut along the collar.
    let meshes: Vec<MeshIr> = (body.meshes.iter())
        .map(|mesh| cut_at_collar(body, mesh).unwrap_or_else(|| mesh.clone()))
        .collect();
    let whole = |mesh: &MeshIr| {
        let (below, over) = helmet_triangles(body, mesh, shoulders);
        below.is_empty() && !over.is_empty()
    };
    let (mut parts, mut split) = (Vec::new(), Vec::new());
    for mesh in &meshes {
        let all_over = (meshes.iter())
            .filter(|other| node_under(body, other.node, mesh.node))
            .all(whole);
        if all_over {
            parts.push(mesh.node);
        } else if split_mixed_head_mesh(body, mesh).is_some() {
            split.push(mesh.node);
        }
    }
    for nodes in [&mut parts, &mut split] {
        nodes.sort_unstable();
        nodes.dedup();
    }
    Some((parts, split))
}

impl Head {
    fn of(body: &ModelIr) -> Option<Head> {
        let hook = body.node_index(hooks::HEAD_HOOK);
        let own = own_head(body);
        let helmet = helmet_cut(body);
        (hook.is_some() || own.is_some() || helmet.is_some()).then_some(Head { hook, own, helmet })
    }
}

/// The head a body has of its own, modelled on it rather than hung on its
/// `headhook` (a helmet's, as a disguise's `N_SithSoldier`, a companion's
/// face, HK-47's): its head bone (`head_g`, else a creature's `head`), the
/// nodes that draw it, and where its eyes are in the bone's space. A node
/// draws the head when every mesh on it and under it does: one under the
/// bone, or one skinned mostly to the bone and what hangs under it.
#[derive(Debug, Clone, PartialEq)]
struct OwnHead {
    bone: usize,
    parts: Vec<usize>,
    split_nodes: Vec<usize>,
    eyes: Option<Vec3>,
}

/// What first person makes of `body`'s head, for the log (the VR fork's, to
/// see why a suit's helmet shows or the view stays behind it): the hook and
/// the bone found, what is kept from the eye, and how high each mesh that
/// still shows reaches at rest (metres, the highest first): one as high as
/// the whole body is a helmet left before the eyes.
fn head_report(body: &ModelIr, head: Option<&Head>) -> String {
    let name = |node: usize| body.nodes.get(node).map_or("?", |node| node.name.as_str());
    let own = head.and_then(|head| head.own.as_ref());
    let hidden = |node: usize| {
        (own.map_or(&[][..], |own| &own.parts).iter())
            .chain(
                head.and_then(|head| head.helmet.as_ref())
                    .map_or(&[][..], |(whole, _)| whole),
            )
            .any(|&part| node_under(body, node, part))
    };
    let mut shown: Vec<(&str, f32)> = body
        .meshes
        .iter()
        .filter(|mesh| !hidden(mesh.node))
        .filter_map(|mesh| {
            let world = to_mat4(&body.nodes.get(mesh.node)?.world);
            let top = (mesh.positions.iter())
                .map(|p| world.transform_point3(Vec3::from_array(*p)).z)
                .reduce(f32::max)?;
            Some((name(mesh.node), top))
        })
        .collect();
    shown.sort_by(|a, b| b.1.total_cmp(&a.1));
    let shown: Vec<String> = (shown.iter())
        .map(|(mesh, top)| format!("{mesh} {top:.2} m"))
        .collect();
    let names = |nodes: &[usize]| nodes.iter().map(|&node| name(node)).collect::<Vec<_>>();
    let Some(head) = head else {
        return format!(
            "first person: {} has no head by its nodes' names, so the chase camera keeps the view; its meshes: {shown:?}",
            body.name
        );
    };
    if let Some((whole, split)) = &head.helmet {
        let nodes: Vec<&str> = body.nodes.iter().map(|node| node.name.as_str()).collect();
        // How far the helmet reaches about the body's middle: how near the
        // eyes its see-through copy comes (`vr_view::helmet`).
        let (least, most) = helmet_reach(body).unwrap_or(([0.0; 3], [0.0; 3]));
        return format!(
            "first person: {} has no head by its nodes' names: a helmet over its shoulders ({:.2} m; a person's limbs: {}) kept from the eye, whole: {:?}, cut at the collar: {:?}; its other meshes (a cut one's helmet still counted): {shown:?}; the helmet from {least:.2?} to {most:.2?} m; its nodes: {nodes:?}",
            body.name,
            headless_shoulders(body).unwrap_or(0.0),
            asset_ja::rig::is_humanoid(body),
            names(whole),
            names(split),
        );
    }
    format!(
        "first person: {}: head hook {:?}, head bone {:?}, its own eyes found: {}; kept from the eye: {:?}, split: {:?}; its other meshes (a split one's head still counted): {shown:?}",
        body.name,
        head.hook.map(name),
        own.map(|own| name(own.bone)),
        own.is_some_and(|own| own.eyes.is_some()),
        own.map_or_else(Vec::new, |own| names(&own.parts)),
        own.map_or_else(Vec::new, |own| names(&own.split_nodes)),
    )
}

fn node_under(body: &ModelIr, mut node: usize, above: usize) -> bool {
    loop {
        if node == above {
            return true;
        }
        match body.nodes[node].parent {
            Some(parent) => node = parent,
            None => return false,
        }
    }
}

/// If `part` is a skinned mesh on `body` that mixes head-weighted triangles
/// (weighted to `head_g`/`head` or its descendants) with body triangles (e.g.
/// K1 `n_tusken` `Torso`, `n_darthrevan` `torso`, TSL `p_mandalorebb` `tubes`),
/// partitions its index buffer into `(body_indices, head_indices)`. One of a
/// body without a head by name is parted at the collar (`helmet_triangles`),
/// skinned or not.
pub(crate) fn split_mixed_head_mesh(body: &ModelIr, part: &MeshIr) -> Option<(Vec<u32>, Vec<u32>)> {
    if let Some(shoulders) = headless_shoulders(body) {
        let (below, over) = helmet_triangles(body, part, shoulders);
        return (!below.is_empty() && !over.is_empty()).then_some((below, over));
    }
    let bone = [hooks::HEAD, "head"]
        .iter()
        .find_map(|name| body.node_index(name))?;
    let skin = part.skin.as_ref()?;
    if skin.vertex_joints.len() != part.positions.len()
        || skin.vertex_weights.len() != part.positions.len()
    {
        return None;
    }
    let head_joint: Vec<bool> = skin
        .joints
        .iter()
        .map(|&joint| node_under(body, joint, bone))
        .collect();
    if !head_joint.iter().any(|&h| h) {
        return None;
    }
    let vert_head: Vec<bool> = skin
        .vertex_joints
        .iter()
        .zip(&skin.vertex_weights)
        .map(|(joints, weights)| {
            let w: f32 = joints
                .iter()
                .zip(weights)
                .filter_map(|(&slot, &weight)| {
                    head_joint
                        .get(usize::from(slot))
                        .copied()
                        .unwrap_or(false)
                        .then_some(weight)
                })
                .sum();
            w > 0.01
        })
        .collect();
    let mut body_tris = Vec::new();
    let mut head_tris = Vec::new();
    for tri in part.indices.as_chunks::<3>().0 {
        let is_head = tri
            .iter()
            .any(|&idx| vert_head.get(idx as usize).copied().unwrap_or(false));
        if is_head {
            head_tris.extend_from_slice(tri);
        } else {
            body_tris.extend_from_slice(tri);
        }
    }
    (!body_tris.is_empty() && !head_tris.is_empty()).then_some((body_tris, head_tris))
}

fn vertex_head_eyes(body: &ModelIr, bone: usize) -> Option<HungEyes> {
    let (mut min, mut max) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
    for mesh in &body.meshes {
        let Some(skin) = &mesh.skin else {
            continue;
        };
        if skin.vertex_joints.len() != mesh.positions.len()
            || skin.vertex_weights.len() != mesh.positions.len()
        {
            continue;
        }
        let head_joint: Vec<bool> = skin
            .joints
            .iter()
            .map(|&joint| node_under(body, joint, bone))
            .collect();
        if !head_joint.iter().any(|&h| h) {
            continue;
        }
        let world = to_mat4(&body.nodes[mesh.node].world);
        for ((p, joints), weights) in mesh
            .positions
            .iter()
            .zip(&skin.vertex_joints)
            .zip(&skin.vertex_weights)
        {
            let w: f32 = joints
                .iter()
                .zip(weights)
                .filter_map(|(&slot, &weight)| {
                    head_joint
                        .get(usize::from(slot))
                        .copied()
                        .unwrap_or(false)
                        .then_some(weight)
                })
                .sum();
            if w > 0.5 {
                let v = world.transform_point3(Vec3::from_array(*p));
                min = min.min(v);
                max = max.max(v);
            }
        }
    }
    (min.x <= max.x).then(|| HungEyes {
        at: Vec3::new(
            (min.x + max.x) / 2.0,
            max.y - EYES_BEHIND_FRONT,
            min.z + EYES_UP * (max.z - min.z),
        ),
        size: (max - min).length(),
    })
}

fn own_head(body: &ModelIr) -> Option<OwnHead> {
    let bone = [hooks::HEAD, "head"]
        .iter()
        .find_map(|name| body.node_index(name))?;
    let under = |node: usize, above: usize| node_under(body, node, above);
    let draws_head = |mesh: &MeshIr| match &mesh.skin {
        Some(skin) => {
            let (mut head, mut all) = (0.0, 0.0);
            for (joints, weights) in skin.vertex_joints.iter().zip(&skin.vertex_weights) {
                for (&slot, &weight) in joints.iter().zip(weights) {
                    all += weight;
                    if skin
                        .joints
                        .get(usize::from(slot))
                        .is_some_and(|&joint| under(joint, bone))
                    {
                        head += weight;
                    }
                }
            }
            head > all / 2.0
        }
        None => under(mesh.node, bone),
    };
    let mut parts = vec![bone];
    for mesh in body.meshes.iter().filter(|mesh| draws_head(mesh)) {
        let node = mesh.node;
        let whole = body
            .meshes
            .iter()
            .filter(|other| under(other.node, node))
            .all(draws_head);
        if whole && !under(node, bone) && !parts.contains(&node) {
            parts.push(node);
        }
    }
    let mut split_nodes = Vec::new();
    for mesh in &body.meshes {
        if split_mixed_head_mesh(body, mesh).is_some()
            && !parts.contains(&mesh.node)
            && !split_nodes.contains(&mesh.node)
        {
            split_nodes.push(mesh.node);
        }
    }
    let eyes = box_eyes(body, |mesh| draws_head(mesh))
        .or_else(|| vertex_head_eyes(body, bone))
        .map(|eyes| {
            let bone_world = to_mat4(&body.nodes[bone].world);
            bone_world.inverse().transform_point3(eyes.at)
        });
    Some(OwnHead {
        bone,
        parts,
        split_nodes,
        eyes,
    })
}

/// How far `id` stepped up or down (metres) as drawn between `after` and
/// `until` (ms): its rise over the ticks its movement stepped, as far as
/// the view has blended into each.
pub(crate) fn stepped(history: &[Arc<Snapshot>], id: SimId, (after, until): (f64, f64)) -> f32 {
    let rise = |pair: &[Arc<Snapshot>]| {
        let [was, now] = pair else { return None };
        let (from, to) = (was.time_ms as f64, now.time_ms as f64);
        if to <= after || from >= until {
            return None;
        }
        let (was, now) = (
            cast::entity(was, id)?.player?,
            cast::entity(now, id)?.player?,
        );
        let shown = |ms: f64| ((ms - from) / (to - from).max(1.0)).clamp(0.0, 1.0) as f32;
        (now.events & motion::events::STEP != 0)
            .then(|| (now.origin[2] - was.origin[2]) * (shown(until) - shown(after)))
    };
    history.windows(2).filter_map(rise).sum::<f32>() * collision::UNIT
}

/// Where a model hung on a head's hook has its eyes, and how big it is
/// (the box's diagonal, metres): the head is the biggest of those hung
/// there (a mask or a hat is smaller).
#[derive(Debug, Clone, Copy)]
struct HungEyes {
    at: Vec3,
    size: f32,
}

/// Where a head model's eyes are in its root's space: from the box its
/// meshes fill at rest (models face +Y, Z up).
fn eyes_of(ir: &ModelIr) -> Option<HungEyes> {
    box_eyes(ir, |_| true)
}

/// Where the eyes are in the box `ir`'s meshes that `head` takes fill at
/// rest, in its root's space.
fn box_eyes(ir: &ModelIr, head: impl Fn(&MeshIr) -> bool) -> Option<HungEyes> {
    let (mut min, mut max) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
    for mesh in ir.meshes.iter().filter(|mesh| head(mesh)) {
        let world = to_mat4(&ir.nodes[mesh.node].world);
        for p in &mesh.positions {
            let v = world.transform_point3(Vec3::from_array(*p));
            min = min.min(v);
            max = max.max(v);
        }
    }
    (min.x <= max.x).then(|| HungEyes {
        at: Vec3::new(
            (min.x + max.x) / 2.0,
            max.y - EYES_BEHIND_FRONT,
            min.z + EYES_UP * (max.z - min.z),
        ),
        size: (max - min).length(),
    })
}

impl FirstPerson {
    /// The eye this frame (game space, metres): the eyes of the body's
    /// head, the biggest model hung on its `headhook`, else its own (stood
    /// back with a blade in hand), eased as an offset from the eye height,
    /// its steps eased out, and leant out along the view as it looks down.
    /// The head, hung and its own, is kept from the eye. None for a body
    /// with no head.
    pub fn eye(
        &mut self,
        looking: &Looking,
        drawn: &Drawn,
        commands: &mut Commands,
    ) -> Option<Vec3> {
        let &Looking {
            body: (model, nodes),
            eye_height,
            angles,
            blade,
            stepped,
            dt,
        } = looking;
        let head = self
            .heads
            .entry(model)
            .or_insert_with(|| Head::of(&drawn.scene.models.get(model)?.ir))
            .clone();
        if self.reported != Some(model)
            && let Some(placed) = drawn.scene.models.get(model)
        {
            info!("{}", head_report(&placed.ir, head.as_ref()));
            self.reported = Some(model);
        }
        let head = head?;
        let node = |index: usize| nodes.get(index).copied();
        let hook = head.hook.and_then(node);
        let hung = hook.map_or_else(Vec::new, |hook| (drawn.hung)(hook));
        let eyes = hung
            .iter()
            .filter_map(|&(root, model)| {
                let local = (*self
                    .eyes
                    .entry(model)
                    .or_insert_with(|| eyes_of(&drawn.scene.models.get(model)?.ir)))?;
                Some((root, local))
            })
            .max_by(|a, b| a.1.size.total_cmp(&b.1.size))
            .and_then(|(root, local)| Some((drawn.place)(root)?.transform_point3(local.at)));
        let own = head.own.as_ref();
        let bone = own.and_then(|own| node(own.bone));
        let eyes = eyes
            .or_else(|| Some((drawn.place)(bone?)?.transform_point3(own?.eyes?)))
            .or_else(|| {
                let at = (drawn.place)(hook.or(bone)?)?.translation;
                Some(Vec3::from(at) + Vec3::Z * EYES_OVER_NODE)
            });
        let mut parts: Vec<Entity> = hung.iter().map(|&(root, _)| root).collect();
        parts.extend(
            own.into_iter()
                .flat_map(|own| own.parts.iter().filter_map(|&n| node(n))),
        );
        let mut splits: Vec<Entity> = own
            .into_iter()
            .flat_map(|own| own.split_nodes.iter().filter_map(|&n| node(n)))
            .collect();
        if let Some((whole, split)) = &head.helmet {
            parts.extend(whole.iter().filter_map(|&n| node(n)));
            splits.extend(split.iter().filter_map(|&n| node(n)));
        }
        self.hide(parts, splits, commands);
        let (pitch, yaw) = (angles[0].to_radians(), angles[1].to_radians());
        let ahead = Vec3::new(yaw.cos(), yaw.sin(), 0.0);
        let back = if blade { BLADE_BACK_M } else { 0.0 };
        let wanted = eyes.map_or(Vec3::ZERO, |eyes| {
            (eyes - eye_height).clamp_length_max(STRAY_M) - ahead * back
        });
        let offset = match self.offset {
            Some(was) if dt > 0.0 => {
                let closed = |settle: f32| 1.0 - (-dt / settle).exp();
                let (across, up) = (closed(SETTLE_S), closed(SETTLE_UP_S));
                was + (wanted - was) * Vec3::new(across, across, up)
            }
            _ => wanted,
        };
        self.offset = Some(offset);
        let lag = step_lag(&mut self.step, stepped, dt);
        // Looking down, the eye leans out over the chest, so the legs and
        // feet show past it.
        let lean = LEAN_M * pitch.sin().max(0.0);
        let shown = offset - Vec3::Z * lag + ahead * lean;
        self.shown = Some(shown);
        Some(eye_height + shown)
    }

    /// Where the eye was last frame from the eye height over the origin
    /// (metres), while the player looks through it.
    pub fn shown(&self) -> Option<Vec3> {
        self.shown
    }

    /// Keeps `parts` (`Unseen`) and `splits` (`HideSplitHead`) from the eye,
    /// showing again what was kept from it and is not among them.
    fn hide(&mut self, parts: Vec<Entity>, splits: Vec<Entity>, commands: &mut Commands) {
        if parts == self.hidden && splits == self.hidden_splits {
            return;
        }
        self.show(commands);
        for &part in &parts {
            commands.entity(part).try_insert(Unseen);
        }
        for &split in &splits {
            commands.entity(split).try_insert(HideSplitHead);
        }
        self.hidden = parts;
        self.hidden_splits = splits;
    }

    /// Starts over in a new world, what it hid still known (a body kept
    /// from the last is shown again when another camera takes the view).
    pub fn restart(&mut self) {
        *self = FirstPerson {
            hidden: std::mem::take(&mut self.hidden),
            hidden_splits: std::mem::take(&mut self.hidden_splits),
            ..FirstPerson::default()
        };
    }

    /// The head shown again and the eye let go: another camera has the
    /// view.
    pub fn show(&mut self, commands: &mut Commands) {
        for part in self.hidden.drain(..) {
            commands.entity(part).try_remove::<Unseen>();
        }
        for split in self.hidden_splits.drain(..) {
            commands.entity(split).try_remove::<HideSplitHead>();
        }
        self.offset = None;
        self.shown = None;
        self.step = (0.0, 0.0);
    }
}

/// The first-person eye's lag behind a step up or down, caught up over
/// `STEP_S`. `step` is the step being caught up (its change in metres and
/// the seconds since it was taken); `stepped` is how far the player
/// stepped since the last frame (0 for none) and `dt` the frame's seconds.
/// A new step adds to what is left of the one before, within the most a
/// step can be; returns how far the eye lags this frame.
fn step_lag(step: &mut (f32, f32), stepped: f32, dt: f32) -> f32 {
    let (change, since) = *step;
    *step = if stepped == 0.0 {
        (change, since + dt)
    } else {
        let left = change * (1.0 - since / STEP_S).max(0.0);
        ((left + stepped).clamp(-MOST_STEP_M, MOST_STEP_M), 0.0)
    };
    let (change, since) = *step;
    change * (1.0 - since / STEP_S).max(0.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use asset_odyssey::model::{IDENTITY, NodeIr};

    /// A body of `nodes` (name, parent, height over the root) and one
    /// triangle a listed height, by its node.
    fn body(
        name: &str,
        nodes: &[(&str, Option<usize>, f32)],
        meshes: &[(usize, &[f32])],
    ) -> ModelIr {
        ModelIr {
            name: name.into(),
            supermodel: None,
            nodes: (nodes.iter())
                .map(|&(name, parent, up)| {
                    let mut world = IDENTITY;
                    world[2][3] = up;
                    NodeIr {
                        name: name.into(),
                        parent,
                        translation: [0.0; 3],
                        rotation: [0.0, 0.0, 0.0, 1.0],
                        world,
                        animated: true,
                    }
                })
                .collect(),
            meshes: (meshes.iter())
                .map(|&(node, heights)| MeshIr {
                    node,
                    positions: (heights.iter())
                        .flat_map(|&up| {
                            let z = up - nodes[node].2;
                            [[0.0, 0.0, z], [0.1, 0.0, z], [0.0, 0.1, z]]
                        })
                        .collect(),
                    normals: vec![],
                    uv1: vec![],
                    uv2: vec![],
                    indices: (0..heights.len() as u32 * 3).collect(),
                    texture: None,
                    lightmap: None,
                    transparency_hint: 0,
                    skinned: false,
                    shadow: true,
                    self_illum: [0.0; 3],
                    alpha: 1.0,
                    ambient: [1.0; 3],
                    diffuse: [1.0; 3],
                    uv_scroll: None,
                    skin: None,
                    dangly: None,
                    referenced: false,
                })
                .collect(),
            lights: vec![],
            emitters: vec![],
            animations: vec![],
            animation_scale: 1.0,
            affected_by_fog: true,
            refusals: vec![],
            folded: vec![],
        }
    }

    const SUIT: [(&str, Option<usize>, f32); 5] = [
        ("root", None, 0.0),
        ("torso_up", Some(0), 1.2),
        ("glass", Some(1), 1.6),
        ("rbicep_g", Some(1), 1.45),
        ("rarm", Some(3), 1.45),
    ];

    /// A suit without a head: its helmet is cut at the collar, what is all
    /// over it goes whole, its chest and arms stay, and its wearer stands a
    /// person's height.
    #[test]
    fn a_suits_helmet_is_cut_from_its_torso() {
        let suit = body(
            "watersuit",
            &SUIT,
            &[(1, &[1.2, 1.4, 1.8, 1.9]), (2, &[1.7]), (4, &[1.0, 1.5])],
        );
        let head = Head::of(&suit).expect("a helmet is found");
        assert_eq!(head.helmet, Some((vec![2], vec![1])));
        let (least, most) = helmet_reach(&suit).expect("its reach");
        assert!(
            least[2] > 1.45 && (most[2] - 1.9).abs() < 1e-4,
            "{least:?} {most:?}"
        );
        let (below, over) = split_mixed_head_mesh(&suit, &suit.meshes[0]).expect("it is cut");
        assert_eq!((below.len(), over.len()), (6, 6));
        assert!(split_mixed_head_mesh(&suit, &suit.meshes[2]).is_none());
        let height = wearer_height(&suit).expect("a height");
        assert!((height - 1.8).abs() < 0.01, "{height}");
    }

    /// A suit's eyes go with the bones its helmet is drawn by, as much as
    /// each has of it, not with what is below the collar; no other body has
    /// any.
    #[test]
    fn a_suits_eyes_go_with_its_helmets_bones() {
        use asset_odyssey::model::SkinIr;
        let nodes = [
            ("root", None, 0.0),
            ("torso_g", Some(0), 1.0),
            ("torsoupr_g", Some(1), 1.2),
            ("rbicep_g", Some(2), 1.49),
            ("lbicep_g", Some(2), 1.49),
        ];
        // One triangle on the chest, four of the helmet.
        let mut suit = body("watersuit", &nodes, &[(0, &[1.2, 1.7, 1.8, 1.9, 1.9])]);
        // A mesh without a skin goes with its node.
        let rigid = suit_eyes(&suit, 0.93).expect("a suit");
        assert_eq!(rigid.bones.len(), 1);
        assert_eq!((rigid.bones[0].0, rigid.bones[0].1), (0, 1.0));
        let height = (1.49 + HEAD_M) * 0.93;
        assert!(rigid.eyes.distance(Vec3::new(0.0, 0.0, height)) < 1e-4);
        assert_eq!(rigid.ahead, Vec2::Y);
        // Skinned: the chest to one bone, a quarter of the helmet to
        // another, the rest to the lower torso.
        let down = |up: f32| {
            let mut bind = IDENTITY;
            bind[2][3] = -up;
            bind
        };
        let joints = [2, 1, 1, 1, 0].map(|slot| [[slot, 0, 0, 0]; 3]).concat();
        suit.meshes[0].skin = Some(SkinIr {
            joints: vec![2, 1, 0],
            inverse_binds: vec![down(1.2), down(1.0), down(0.0)],
            rest_inverse_binds: vec![],
            vertex_joints: joints,
            vertex_weights: vec![[1.0, 0.0, 0.0, 0.0]; 15],
        });
        let skinned = suit_eyes(&suit, 0.93).expect("a suit");
        let shares: Vec<(usize, f32)> = (skinned.bones.iter())
            .map(|(node, share, _)| (*node, *share))
            .collect();
        assert_eq!(shares, [(1, 0.75), (2, 0.25)]);
        // At rest the bones put the eyes where they are.
        let there: Vec3 = (skinned.bones.iter())
            .map(|(node, share, bind)| {
                (to_mat4(&suit.nodes[*node].world) * *bind).transform_point3(skinned.eyes) * *share
            })
            .sum();
        assert!(there.distance(skinned.eyes) < 1e-4, "{there}");
        assert!(suit_eyes(&body("pmbim", &nodes, &[]), 0.93).is_none());
    }

    /// A body with a head, and one that is no person, are left as they were.
    #[test]
    fn only_a_suit_is_cut() {
        let mut nodes = SUIT.to_vec();
        nodes.push(("head_g", Some(1), 1.6));
        let headed = body("watersuit", &nodes, &[(1, &[1.2, 1.9])]);
        assert!(headless_shoulders(&headed).is_none());
        // The very same limbs and meshes under any other name.
        for name in ["c_drdg", "n_jawa", "pmbim", "mysuit"] {
            let other = body(name, &SUIT, &[(1, &[1.2, 1.9])]);
            assert!(Head::of(&other).is_none(), "{name}");
            assert!(wearer_height(&other).is_none(), "{name}");
            assert!(split_mixed_head_mesh(&other, &other.meshes[0]).is_none());
            assert!(cut_at_collar(&other, &other.meshes[0]).is_none());
        }
        assert!(is_suit(&body("SpaceSuit01", &SUIT, &[])));
    }

    /// A triangle across the collar is parted along it: nothing is lost,
    /// nothing below reaches over it, and the new corners' skin is whole.
    #[test]
    fn a_suits_chest_ends_in_a_clean_ring() {
        use asset_odyssey::model::SkinIr;
        let mut suit = body("watersuit", &SUIT, &[(1, &[1.2])]);
        // From 1.0 to 2.0 m up, two triangles of a square.
        suit.meshes[0].positions = vec![
            [0.0, 0.0, -0.2],
            [1.0, 0.0, -0.2],
            [1.0, 0.0, 0.8],
            [0.0, 0.0, 0.8],
        ];
        suit.meshes[0].uv1 = vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
        suit.meshes[0].indices = vec![0, 1, 2, 0, 2, 3];
        suit.meshes[0].skin = Some(SkinIr {
            joints: vec![0, 1],
            inverse_binds: vec![],
            rest_inverse_binds: vec![],
            vertex_joints: vec![[0, 0, 0, 0], [0, 0, 0, 0], [1, 0, 0, 0], [1, 0, 0, 0]],
            vertex_weights: vec![[1.0, 0.0, 0.0, 0.0]; 4],
        });
        let cut = cut_at_collar(&suit, &suit.meshes[0]).expect("it crosses the collar");
        // Three edges cross: the diagonal's point is shared.
        assert_eq!(cut.positions.len(), 7);
        assert_eq!(cut.uv1.len(), 7);
        let skin = cut.skin.as_ref().unwrap();
        assert_eq!(
            (skin.vertex_joints.len(), skin.vertex_weights.len()),
            (7, 7)
        );
        for weights in &skin.vertex_weights {
            assert!((weights.iter().sum::<f32>() - 1.0).abs() < 1e-5);
        }
        let at = |index: &u32| Vec3::from_array(cut.positions[*index as usize]);
        let area = |indices: &[u32]| -> f32 {
            (indices.as_chunks::<3>().0.iter())
                .map(|[a, b, c]| (at(b) - at(a)).cross(at(c) - at(a)))
                // Each piece still faces as the whole did.
                .inspect(|normal| assert!(normal.y <= 1e-6, "{normal:?}"))
                .map(|normal| normal.length() / 2.0)
                .sum()
        };
        let (below, over) = split_mixed_head_mesh(&suit, &cut).expect("two parts");
        let collar = 1.45 + COLLAR_M;
        assert!((area(&below) - (collar - 1.0)).abs() < 1e-4);
        assert!((area(&over) - (2.0 - collar)).abs() < 1e-4);
        assert!(below.iter().all(|i| at(i).z + 1.2 <= collar + 1e-4));
        assert!(over.iter().all(|i| at(i).z + 1.2 >= collar - 1e-4));
    }
}
