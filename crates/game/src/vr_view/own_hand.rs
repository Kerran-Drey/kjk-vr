//! The character's own hands on the controllers (the VR fork's), drawn
//! while the body itself is not (the left while it holds nothing, the right
//! while it holds no weapon out: none, or holstered): cut from the body's own
//! skinned meshes at the left wrist, so it is the outfit's hand (a glove
//! with gloved armour) and changes as the outfit or the character does.
//!
//! The body (hidden in first person) is skinned to its bones; a hand is
//! the part of its skin that leans to the `lhand_g` bone (or `lhand`, the
//! right's `rhand_g`/`rhand`; found
//! by the model's node names, `body::find_arms`: the drawn bones have none) and
//! the bones under it (the fingers), parted from the rest as a severed limb is
//! (`ragdoll::cut`, `severing`) and closed at the wrist. It is posed once,
//! as the body's bones stand when it is cut, into the hand bone's frame,
//! and drawn as a plain mesh under its controller's aim: the fingers
//! along the forearm reaching forward (-Z), the palm inward (the left's
//! +X, the right's -X), the wrist `WRIST_M` behind the aim's point. It is
//! cut again when the body's meshes change (an outfit, another character).
//! No hand bone, or nothing of the skin on it (a droid's body): no hand
//! is drawn.

use std::collections::BTreeSet;

use bevy::mesh::skinning::{SkinnedMesh as Skin, SkinnedMeshInverseBindposes};
use bevy::mesh::{Indices, VertexAttributeValues};
use bevy::prelude::*;
use ragdoll::cut::{Cut, Wound};

use crate::material::OdysseyMaterial;
use crate::play_view::OwnHeld;

/// How far behind the aim's point the wrist sits (metres): the palm in the
/// controller's grip, the fingers reaching to the aim.
const WRIST_M: f32 = 0.1;
/// How far from the wrist the hand's open loop may lie to be closed.
const WOUND_REACH: f32 = 0.12;

/// An own hand drawn on a controller (`own_hand`): its side (0 the right,
/// 1 the left, as `BodyArms::arms`).
#[derive(Component)]
pub(super) struct OwnHand(usize);

/// Whether the body had each hand to cut (right, left).
#[derive(Resource, Default)]
pub(crate) struct HasOwnHand(pub [bool; 2]);

/// How often a hand that could not be cut yet is tried again (s), and how
/// many times in all, before it is taken to have none.
const CUT_RETRY_S: f32 = 0.25;
const CUT_TRIES: u32 = 40;

/// The tries at cutting a hand from a body not posed yet (`CUT_RETRY_S`).
#[derive(Default)]
pub(super) struct Retry {
    wait: f32,
    tries: u32,
}

/// What the hand was cut from: the body and its meshes.
#[derive(Default, PartialEq)]
pub(super) struct CutFrom {
    body: Option<Entity>,
    meshes: Vec<AssetId<Mesh>>,
}

/// One own hand: `SIDE` 0 the right, 1 the left (`BodyArms::arms`).
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(super) fn own_hand<const SIDE: usize>(
    mut commands: Commands,
    (held, settings, claim, open, two_handed, arms): (
        Option<Res<OwnHeld>>,
        Res<super::VrSettings>,
        Res<vr::PointerClaim>,
        Option<Res<crate::ui_view::UiOpen>>,
        Res<super::hands::TwoHanded>,
        Res<super::body::BodyArms>,
    ),
    every_aim: Query<
        (Entity, &vr::Tracked, Has<vr::LeftAim>),
        Or<(With<vr::LeftAim>, With<vr::RightAim>)>,
    >,
    (children, parents, places): (Query<&Children>, Query<&ChildOf>, Query<&GlobalTransform>),
    skins: Query<(
        &Mesh3d,
        &Skin,
        &MeshMaterial3d<OdysseyMaterial>,
        Option<&bevy::mesh::MeshTag>,
    )>,
    (mut meshes, bindposes, mut materials): (
        ResMut<Assets<Mesh>>,
        Res<Assets<SkinnedMeshInverseBindposes>>,
        ResMut<Assets<OdysseyMaterial>>,
    ),
    mut hands: Query<(Entity, &OwnHand, &mut Visibility, &mut Transform)>,
    mut has: ResMut<HasOwnHand>,
    (mut cut_from, mut retry, time): (Local<CutFrom>, Local<Retry>, Res<Time>),
) {
    let body = held
        .as_deref()
        .and_then(|held| held.body)
        .filter(|_| settings.own_hand >= 0.5);
    // The body's skinned meshes, to see whether they changed.
    let mut under = Vec::new();
    if let Some(body) = body {
        let mut stack = vec![body];
        while let Some(at) = stack.pop() {
            under.push(at);
            stack.extend(children.get(at).into_iter().flatten().copied());
        }
    }
    let skinned: Vec<Entity> = under
        .iter()
        .copied()
        .filter(|e| skins.contains(*e))
        .collect();
    let left = SIDE == 1;
    let aims = || every_aim.iter().filter(|(.., is_left)| *is_left == left);
    // The hand bone, by the model's names (`body::find_arms`).
    let lhand = arms.arms.map(|arms| arms[SIDE].hand);
    let now = CutFrom {
        body: body.filter(|_| lhand.is_some()),
        meshes: skinned
            .iter()
            .filter_map(|e| skins.get(*e).ok())
            .map(|(mesh, ..)| mesh.0.id())
            .collect(),
    };
    let ready = now.meshes.iter().all(|id| meshes.get(*id).is_some());
    retry.wait -= time.delta_secs();
    if *cut_from != now && ready && retry.wait <= 0.0 {
        for (hand, side, ..) in &hands {
            if side.0 == SIDE {
                commands.entity(hand).despawn();
            }
        }
        has.0[SIDE] = false;
        let aim = aims().next().map(|(aim, ..)| aim);
        if let (Some(body), Some(aim), Some(lhand)) = (body, aim, lhand) {
            let found = cut_hand(
                (body, lhand, left),
                &under,
                &skinned,
                (&parents, &places, &skins),
                (&mut meshes, &bindposes),
            );
            match found {
                Some(parts) => {
                    let hand = commands
                        .spawn((
                            OwnHand(SIDE),
                            hand_place(&settings, left),
                            Visibility::Hidden,
                            ChildOf(aim),
                        ))
                        .id();
                    let count = parts.len();
                    let test = hand_test();
                    for (mesh, material, tag) in parts {
                        let material = test.material(material, &mut materials);
                        if test.attrs
                            && let Some(mut mesh) = meshes.get_mut(&mesh)
                        {
                            with_body_attributes(&mut mesh);
                        }
                        let mut part = commands.spawn((
                            Mesh3d(mesh),
                            material,
                            Transform::IDENTITY,
                            bevy::camera::visibility::NoFrustumCulling,
                            ChildOf(hand),
                        ));
                        if let Some(tag) = tag.filter(|_| !test.untag) {
                            part.insert(tag);
                        }
                    }
                    has.0[SIDE] = true;
                    let side = if left { "left" } else { "right" };
                    info!(
                        "vr: the character's own {side} hand cut from its body ({count} meshes, try {})",
                        retry.tries + 1
                    );
                    *retry = Retry::default();
                }
                // Not posed yet (its bones all in one place the first
                // frames): tried again shortly, a few times.
                None if retry.tries + 1 < CUT_TRIES => {
                    retry.tries += 1;
                    retry.wait = CUT_RETRY_S;
                    return;
                }
                None => {
                    let side = if left { "left" } else { "right" };
                    info!(
                        "vr: no {side} hand to cut from the body after {CUT_TRIES} tries: none drawn"
                    );
                    *retry = Retry::default();
                }
            }
        } else if body.is_some() && lhand.is_some() {
            // No controller to hang it from yet: tried again.
            retry.wait = CUT_RETRY_S;
            return;
        }
        *cut_from = now;
    }
    // Shown with that hand empty (the right's weapon none or holstered),
    // no menu up and, for the left, not on the right's weapon.
    let menu = claim.0 || open.is_some_and(|open| open.0);
    let empty = held
        .as_deref()
        .is_some_and(|held| held.body.is_some() && held.hands[SIDE].is_none());
    let tracked = aims().next().is_some_and(|(_, tracked, _)| tracked.0);
    // The left hand on the right's weapon (any: a hilt or a gun) shows
    // neither: the weapon is held.
    let gripping = left && two_handed.0;
    let shown = if empty && tracked && !menu && !gripping && !arms.shown {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    };
    let place = hand_place(&settings, left);
    for (_, side, mut visibility, mut transform) in &mut hands {
        if side.0 != SIDE {
            continue;
        }
        visibility.set_if_neq(shown);
        if *transform != place {
            *transform = place;
        }
    }
}

/// Where the hand's wrist stands under the aim (`WRIST_M`, `hand_*`; the
/// right's roll mirrored).
fn hand_place(settings: &super::VrSettings, left: bool) -> Transform {
    let roll = if left {
        settings.hand_roll
    } else {
        -settings.hand_roll
    };
    Transform::from_xyz(0.0, settings.hand_up, WRIST_M + settings.hand_back)
        .with_rotation(Quat::from_rotation_z(roll.to_radians()))
        .with_scale(Vec3::splat(settings.hand_scale.max(0.1)))
}

/// The hand's meshes cut from `body`'s skinned meshes, posed in the hand's
/// frame (`own_hand`), each with its material and tag.
#[allow(clippy::type_complexity)]
fn cut_hand(
    (body, lhand, left): (Entity, Entity, bool),
    under: &[Entity],
    skinned: &[Entity],
    (parents, places, skins): (
        &Query<&ChildOf>,
        &Query<&GlobalTransform>,
        &Query<(
            &Mesh3d,
            &Skin,
            &MeshMaterial3d<OdysseyMaterial>,
            Option<&bevy::mesh::MeshTag>,
        )>,
    ),
    (meshes, bindposes): (&mut Assets<Mesh>, &Assets<SkinnedMeshInverseBindposes>),
) -> Option<
    Vec<(
        Handle<Mesh>,
        MeshMaterial3d<OdysseyMaterial>,
        Option<bevy::mesh::MeshTag>,
    )>,
> {
    // The hand's bones: it and those under it (the fingers).
    let hand_bones: BTreeSet<Entity> = under
        .iter()
        .copied()
        .filter(|&e| {
            let mut at = Some(e);
            while let Some(now) = at {
                if now == lhand {
                    return true;
                }
                if now == body {
                    return false;
                }
                at = parents.get(now).ok().map(ChildOf::parent);
            }
            false
        })
        .collect();
    let forearm = parents.get(lhand).ok().map(ChildOf::parent)?;
    let wrist = places.get(lhand).ok()?.to_matrix();
    let elbow = places.get(forearm).ok()?.translation();
    let middle = places.get(body).ok()?.translation();
    let into_hand = hand_frame(wrist.w_axis.truncate(), elbow, middle, left)?.inverse();
    let mut parts = Vec::new();
    for &entity in skinned {
        let Ok((mesh, skin, material, tag)) = skins.get(entity) else {
            continue;
        };
        let Some(whole) = meshes.get(&mesh.0).and_then(piece) else {
            continue;
        };
        let Some(inverse) = bindposes.get(&skin.inverse_bindposes) else {
            continue;
        };
        let on_limb = |slot: u16| {
            skin.joints
                .get(usize::from(slot))
                .is_some_and(|joint| hand_bones.contains(joint))
        };
        let slot_of = |bone: Entity| {
            skin.joints
                .iter()
                .position(|&joint| joint == bone)
                .map(|slot| slot as u16)
        };
        let Some(root) =
            slot_of(lhand).or_else(|| (0..skin.joints.len() as u16).find(|&s| on_limb(s)))
        else {
            continue;
        };
        let Some(stump) = slot_of(forearm)
            .filter(|&slot| !on_limb(slot))
            .or_else(|| whole.blended(&on_limb))
        else {
            continue;
        };
        let (_, hand) = whole.cut(&Cut {
            limb: &on_limb,
            stump,
            root,
        });
        if hand.indices.is_empty() {
            continue;
        }
        // Each bone's skinning now (world space).
        let skinning: Vec<Mat4> = skin
            .joints
            .iter()
            .zip(inverse.iter())
            .map(|(joint, bind)| {
                places
                    .get(*joint)
                    .map_or(Mat4::IDENTITY, |place| place.to_matrix() * *bind)
            })
            .collect();
        // Closed at the wrist: the hand bone's place in the mesh's space.
        let wrist_in_mesh = inverse
            .get(usize::from(root))
            .map_or(Vec3::ZERO, |bind| bind.inverse().w_axis.truncate());
        let caps = hand.caps(&Wound {
            at: wrist_in_mesh.to_array(),
            within: WOUND_REACH,
            slot: root,
        });
        for piece in [hand, caps] {
            if piece.indices.is_empty() {
                continue;
            }
            let posed = pose(&piece, &skinning, into_hand);
            parts.push((
                meshes.add(plain_mesh(&posed)),
                material.clone(),
                tag.cloned(),
            ));
        }
    }
    (!parts.is_empty()).then_some(parts)
}

/// The hand's frame (hand space to the world's) from the wrist, the elbow
/// and the body's middle: inward (the palm toward the middle) +X for the
/// left hand, -X for the right, -Z along the forearm to the fingers, +Y up
/// over them alike; `None` if the three are in a line.
fn hand_frame(wrist: Vec3, elbow: Vec3, middle: Vec3, left: bool) -> Option<Mat4> {
    let along = (wrist - elbow).normalize_or_zero();
    let toward = middle - wrist;
    let inward = (toward - along * toward.dot(along)).normalize_or_zero();
    if along == Vec3::ZERO || inward == Vec3::ZERO {
        return None;
    }
    let x = if left { inward } else { -inward };
    let up = (-along).cross(x);
    Some(Mat4::from_cols(
        x.extend(0.0),
        up.extend(0.0),
        (-along).extend(0.0),
        wrist.extend(1.0),
    ))
}

/// A hand drawn in hands-only mode (`full_body` 2): a piece of the body's
/// skin cut at the wrist, skinned to the body's bones still.
#[derive(Component)]
pub(super) struct BodyHand;

/// In hands-only mode (`full_body` 2), the posed body's two hands drawn
/// while the body itself is hidden: each skinned mesh's hands cut from it
/// at the wrists (`ragdoll::cut`, closed there), kept skinned to the same
/// bones, so they stand, turn and close their fingers as the posed body's
/// would; drawn whatever the hidden body (`Visibility::Visible`). Cut again
/// when the body's meshes change.
#[allow(clippy::type_complexity)]
pub(super) fn hands_only(
    mut commands: Commands,
    (held, arms): (Option<Res<OwnHeld>>, Res<super::body::BodyArms>),
    (children, parents): (Query<&Children>, Query<&ChildOf>),
    skins: Query<(
        &Mesh3d,
        &Skin,
        &MeshMaterial3d<OdysseyMaterial>,
        Option<&bevy::mesh::MeshTag>,
    )>,
    (mut meshes, bindposes, mut materials): (
        ResMut<Assets<Mesh>>,
        Res<Assets<SkinnedMeshInverseBindposes>>,
        ResMut<Assets<OdysseyMaterial>>,
    ),
    drawn: Query<Entity, With<BodyHand>>,
    (mut cut_from, mut retry, time): (Local<CutFrom>, Local<Retry>, Res<Time>),
) {
    let body = held
        .as_deref()
        .and_then(|held| held.body)
        .filter(|_| arms.shown && !arms.drawn);
    let hands = arms.arms.map(|both| [both[0].hand, both[1].hand]);
    let mut under = Vec::new();
    if let Some(body) = body {
        let mut stack = vec![body];
        while let Some(at) = stack.pop() {
            under.push(at);
            stack.extend(children.get(at).into_iter().flatten().copied());
        }
    }
    let skinned: Vec<Entity> = under
        .iter()
        .copied()
        .filter(|e| skins.contains(*e))
        .collect();
    let now = CutFrom {
        body: body.filter(|_| hands.is_some()),
        meshes: skinned
            .iter()
            .filter_map(|e| skins.get(*e).ok())
            .map(|(mesh, ..)| mesh.0.id())
            .collect(),
    };
    let ready = now.meshes.iter().all(|id| meshes.get(*id).is_some());
    retry.wait -= time.delta_secs();
    if *cut_from == now || !ready || retry.wait > 0.0 {
        return;
    }
    for piece in &drawn {
        commands.entity(piece).try_despawn();
    }
    let (Some(body), Some(hands)) = (now.body, hands) else {
        *cut_from = now;
        return;
    };
    // Each hand's bones: it and those under it (the fingers).
    let bones_of = |hand: Entity| -> BTreeSet<Entity> {
        under
            .iter()
            .copied()
            .filter(|&e| {
                let mut at = Some(e);
                while let Some(now) = at {
                    if now == hand {
                        return true;
                    }
                    if now == body {
                        return false;
                    }
                    at = parents.get(now).ok().map(ChildOf::parent);
                }
                false
            })
            .collect()
    };
    let sides = hands.map(|hand| {
        (
            hand,
            bones_of(hand),
            parents.get(hand).ok().map(ChildOf::parent),
        )
    });
    let mut count = 0;
    for &entity in &skinned {
        let Ok((mesh, skin, material, tag)) = skins.get(entity) else {
            continue;
        };
        let Some(mut rest) = meshes.get(&mesh.0).and_then(piece) else {
            continue;
        };
        let Some(inverse) = bindposes.get(&skin.inverse_bindposes) else {
            continue;
        };
        let slot_of = |bone: Entity| {
            skin.joints
                .iter()
                .position(|&joint| joint == bone)
                .map(|slot| slot as u16)
        };
        for (hand, bones, forearm) in &sides {
            let on_limb = |slot: u16| {
                skin.joints
                    .get(usize::from(slot))
                    .is_some_and(|joint| bones.contains(joint))
            };
            let Some(root) =
                slot_of(*hand).or_else(|| (0..skin.joints.len() as u16).find(|&s| on_limb(s)))
            else {
                continue;
            };
            let Some(stump) = forearm
                .and_then(slot_of)
                .filter(|&slot| !on_limb(slot))
                .or_else(|| rest.blended(&on_limb))
            else {
                continue;
            };
            let (kept, cut) = rest.cut(&Cut {
                limb: &on_limb,
                stump,
                root,
            });
            rest = kept;
            if cut.indices.is_empty() {
                continue;
            }
            let wrist_in_mesh = inverse
                .get(usize::from(root))
                .map_or(Vec3::ZERO, |bind| bind.inverse().w_axis.truncate());
            let caps = cut.caps(&Wound {
                at: wrist_in_mesh.to_array(),
                within: WOUND_REACH,
                slot: root,
            });
            for piece in [cut, caps] {
                if piece.indices.is_empty() {
                    continue;
                }
                let test = hand_test();
                let mut mesh = skinned_mesh(&piece);
                if test.attrs {
                    with_body_attributes(&mut mesh);
                }
                let mut part = commands.spawn((
                    BodyHand,
                    Mesh3d(meshes.add(mesh)),
                    skin.clone(),
                    test.material(material.clone(), &mut materials),
                    Transform::IDENTITY,
                    Visibility::Visible,
                    bevy::camera::visibility::NoFrustumCulling,
                    ChildOf(entity),
                ));
                if let Some(tag) = tag.filter(|_| !test.untag) {
                    part.insert(tag.clone());
                }
                count += 1;
            }
        }
    }
    // None cut (the body not posed yet): tried again shortly, a few times.
    if count == 0 && retry.tries + 1 < CUT_TRIES {
        retry.tries += 1;
        retry.wait = CUT_RETRY_S;
        return;
    }
    info!("vr: hands only: the body's two hands cut from it ({count} meshes)");
    *retry = Retry::default();
    *cut_from = now;
}

/// A trial of the drawn hands' look (`KJK_VR_HANDS`, words joined by
/// commas), to find what makes their light flicker without the body
/// (modes 0 and 2): `untag` draws them without the body's tag (its probe
/// light, shadows and tiles), `copy` with a copy of its material, `attrs`
/// with the vertex attributes the body's meshes have (`UV_1`, colours).
#[derive(Clone, Copy, Default, Debug)]
pub(super) struct HandTest {
    untag: bool,
    copy: bool,
    attrs: bool,
}

impl HandTest {
    /// The material a hand is drawn with: the body's, or a copy.
    fn material(
        self,
        body: MeshMaterial3d<OdysseyMaterial>,
        materials: &mut Assets<OdysseyMaterial>,
    ) -> MeshMaterial3d<OdysseyMaterial> {
        match materials.get(&body.0).filter(|_| self.copy).cloned() {
            Some(copy) => MeshMaterial3d(materials.add(copy)),
            None => body,
        }
    }
}

/// `KJK_VR_HANDS`, read once (and logged when set).
fn hand_test() -> HandTest {
    static TEST: std::sync::OnceLock<HandTest> = std::sync::OnceLock::new();
    *TEST.get_or_init(|| {
        let words = std::env::var("KJK_VR_HANDS").unwrap_or_else(|_| String::new());
        let has = |word: &str| {
            words
                .split(',')
                .any(|w| w.trim().eq_ignore_ascii_case(word))
        };
        let test = HandTest {
            untag: has("untag"),
            copy: has("copy"),
            attrs: has("attrs"),
        };
        if !words.is_empty() {
            info!("vr: the hands drawn as a trial: {test:?} (KJK_VR_HANDS={words})");
        }
        test
    })
}

/// The vertex attributes a body's mesh has and a cut piece lacks: the
/// second UVs (zero) and the colours (white).
fn with_body_attributes(mesh: &mut Mesh) {
    let count = mesh.count_vertices();
    if mesh.attribute(Mesh::ATTRIBUTE_UV_1).is_none() {
        mesh.insert_attribute(Mesh::ATTRIBUTE_UV_1, vec![[0.0f32; 2]; count]);
    }
    if mesh.attribute(Mesh::ATTRIBUTE_COLOR).is_none() {
        mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, vec![[1.0f32; 4]; count]);
    }
}

/// A skinned Bevy mesh of `piece` (its joints and weights kept).
fn skinned_mesh(piece: &ragdoll::cut::SkinnedMesh) -> Mesh {
    use bevy::mesh::VertexAttributeValues;
    let mut mesh = plain_mesh(piece);
    mesh.insert_attribute(
        Mesh::ATTRIBUTE_JOINT_INDEX,
        VertexAttributeValues::Uint16x4(piece.joints.clone()),
    );
    mesh.insert_attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT, piece.weights.clone());
    mesh
}

/// A plain (unskinned) Bevy mesh of `piece`.
fn plain_mesh(piece: &ragdoll::cut::SkinnedMesh) -> Mesh {
    use bevy::asset::RenderAssetUsages;
    use bevy::mesh::{Indices, PrimitiveTopology};
    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    );
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, piece.positions.clone());
    if piece.normals.len() == piece.positions.len() {
        mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, piece.normals.clone());
    }
    if piece.uvs.len() == piece.positions.len() {
        mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, piece.uvs.clone());
    }
    mesh.insert_indices(Indices::U32(piece.indices.clone()));
    mesh
}

/// `piece` posed by `skinning` (each slot's matrix) into hand space
/// (`into_hand`), its skin dropped (a plain mesh).
fn pose(
    piece: &ragdoll::cut::SkinnedMesh,
    skinning: &[Mat4],
    into_hand: Mat4,
) -> ragdoll::cut::SkinnedMesh {
    let skin_of = |v: usize| -> Mat4 {
        let (joints, weights) = (piece.joints[v], piece.weights[v]);
        let total: f32 = weights.iter().sum();
        let mut matrix = Mat4::ZERO;
        for i in 0..4 {
            if weights[i] > 0.0 {
                let bone = skinning
                    .get(usize::from(joints[i]))
                    .copied()
                    .unwrap_or(Mat4::IDENTITY);
                matrix += bone * (weights[i] / total.max(f32::EPSILON));
            }
        }
        if total > 0.0 {
            into_hand * matrix
        } else {
            into_hand
        }
    };
    let matrices: Vec<Mat4> = (0..piece.positions.len()).map(skin_of).collect();
    let positions = piece
        .positions
        .iter()
        .zip(&matrices)
        .map(|(p, m)| m.transform_point3(Vec3::from_array(*p)).to_array())
        .collect();
    let normals = if piece.normals.len() == piece.positions.len() {
        piece
            .normals
            .iter()
            .zip(&matrices)
            .map(|(n, m)| {
                m.transform_vector3(Vec3::from_array(*n))
                    .normalize_or_zero()
                    .to_array()
            })
            .collect()
    } else {
        Vec::new()
    };
    ragdoll::cut::SkinnedMesh {
        positions,
        normals,
        uvs: piece.uvs.clone(),
        joints: Vec::new(),
        weights: Vec::new(),
        indices: piece.indices.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_hand_frame_reaches_forward_palm_inward() {
        // A left arm hanging at the body's left side (Bevy: +Y up), the
        // body's middle to its right (+X).
        let (wrist, elbow, middle) = (
            Vec3::new(-0.3, 0.9, 0.0),
            Vec3::new(-0.3, 1.2, 0.0),
            Vec3::new(0.0, 1.0, 0.0),
        );
        let into_hand = hand_frame(wrist, elbow, middle, true).unwrap().inverse();
        // A fingertip below the wrist: ahead (-Z) in hand space.
        let tip = into_hand.transform_point3(wrist + Vec3::NEG_Y * 0.1);
        assert!((tip - Vec3::new(0.0, 0.0, -0.1)).length() < 1e-5, "{tip:?}");
        // The palm's side, toward the middle: +X.
        let palm = into_hand.transform_vector3(Vec3::X);
        assert!((palm - Vec3::X).length() < 1e-5, "{palm:?}");
        assert!(hand_frame(wrist, elbow, wrist + Vec3::NEG_Y, true).is_none());
    }

    #[test]
    fn the_right_hand_frame_mirrors_the_left() {
        // A right arm hanging at the body's right side, the middle to its
        // left (-X): the palm toward it is -X in hand space, a right-handed
        // frame (no mirror: the mesh keeps its winding).
        let (wrist, elbow, middle) = (
            Vec3::new(0.3, 0.9, 0.0),
            Vec3::new(0.3, 1.2, 0.0),
            Vec3::new(0.0, 1.0, 0.0),
        );
        let frame = hand_frame(wrist, elbow, middle, false).unwrap();
        assert!(frame.determinant() > 0.0);
        let into_hand = frame.inverse();
        let tip = into_hand.transform_point3(wrist + Vec3::NEG_Y * 0.1);
        assert!((tip - Vec3::new(0.0, 0.0, -0.1)).length() < 1e-5, "{tip:?}");
        let palm = into_hand.transform_vector3(Vec3::NEG_X);
        assert!((palm - Vec3::NEG_X).length() < 1e-5, "{palm:?}");
        // The left's frame for the mirrored arm: up alike.
        let left = hand_frame(
            Vec3::new(-0.3, 0.9, 0.0),
            Vec3::new(-0.3, 1.2, 0.0),
            middle,
            true,
        )
        .unwrap();
        assert!(left.determinant() > 0.0);
        assert!((frame.y_axis - left.y_axis).length() < 1e-5);
    }

    #[test]
    fn a_piece_is_posed_by_its_bones() {
        let piece = ragdoll::cut::SkinnedMesh {
            positions: vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
            normals: vec![[0.0, 0.0, 1.0]; 3],
            uvs: vec![[0.0, 0.0]; 3],
            joints: vec![[0, 0, 0, 0], [1, 0, 0, 0], [0, 1, 0, 0]],
            weights: vec![
                [1.0, 0.0, 0.0, 0.0],
                [1.0, 0.0, 0.0, 0.0],
                [0.5, 0.5, 0.0, 0.0],
            ],
            indices: vec![0, 1, 2],
        };
        let bones = [Mat4::IDENTITY, Mat4::from_translation(Vec3::X * 2.0)];
        let posed = pose(&piece, &bones, Mat4::IDENTITY);
        assert_eq!(posed.positions[0], [0.0, 0.0, 0.0]);
        assert_eq!(posed.positions[1], [3.0, 0.0, 0.0]);
        assert_eq!(posed.positions[2], [1.0, 1.0, 0.0]);
        assert!(posed.joints.is_empty());
        assert!(
            plain_mesh(&posed)
                .attribute(Mesh::ATTRIBUTE_JOINT_INDEX)
                .is_none()
        );
    }
}

/// A skinned Bevy mesh as a cut piece; `None` if it is not one (the body's
/// meshes that the hands are cut from).
fn piece(mesh: &Mesh) -> Option<ragdoll::cut::SkinnedMesh> {
    let floats3 = |attribute| match mesh.attribute(attribute)? {
        VertexAttributeValues::Float32x3(values) => Some(values.clone()),
        _ => None,
    };
    let joints = match mesh.attribute(Mesh::ATTRIBUTE_JOINT_INDEX)? {
        VertexAttributeValues::Uint16x4(values) => values.clone(),
        _ => return None,
    };
    let weights = match mesh.attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT)? {
        VertexAttributeValues::Float32x4(values) => values.clone(),
        _ => return None,
    };
    let uvs = match mesh.attribute(Mesh::ATTRIBUTE_UV_0) {
        Some(VertexAttributeValues::Float32x2(values)) => values.clone(),
        _ => Vec::new(),
    };
    let indices = match mesh.indices()? {
        Indices::U32(values) => values.clone(),
        Indices::U16(values) => values.iter().map(|&i| u32::from(i)).collect(),
    };
    Some(ragdoll::cut::SkinnedMesh {
        positions: floats3(Mesh::ATTRIBUTE_POSITION)?,
        normals: floats3(Mesh::ATTRIBUTE_NORMAL).unwrap_or_else(Vec::new),
        uvs,
        joints,
        weights,
        indices,
    })
}
