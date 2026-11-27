//! The character's own left hand on the left controller (the VR fork's),
//! in place of the plain one (`hands::open_hand`): cut from the body's own
//! skinned meshes at the left wrist, so it is the outfit's hand (a glove
//! with gloved armour) and changes as the outfit or the character does.
//!
//! The body (hidden in first person) is skinned to its bones; the hand is
//! the part of its skin that leans to the `lhand_g` bone (or `lhand`) and
//! the bones under it (the fingers), parted from the rest as a severed limb is
//! (`ragdoll::cut`, `severing`) and closed at the wrist. It is posed once,
//! as the body's bones stand when it is cut, into the hand bone's frame,
//! and drawn as a plain mesh under the left controller's aim: the fingers
//! along the forearm reaching forward (-Z), the palm inward (+X), the back
//! of the hand up (+Y), the wrist `WRIST_M` behind the aim's point. It is
//! cut again when the body's meshes change (an outfit, another character).
//! No hand bone, or nothing of the skin on it: the plain hand stays.

use std::collections::BTreeSet;

use bevy::mesh::skinning::{SkinnedMesh as Skin, SkinnedMeshInverseBindposes};
use bevy::prelude::*;
use ragdoll::cut::{Cut, Wound};

use crate::material::OdysseyMaterial;
use crate::play_view::OwnHeld;

/// How far behind the aim's point the wrist sits (metres): the palm in the
/// controller's grip, the fingers reaching to the aim.
const WRIST_M: f32 = 0.1;
/// How far from the wrist the hand's open loop may lie to be closed.
const WOUND_REACH: f32 = 0.12;

/// The own hand drawn on the left controller (`own_hand`).
#[derive(Component)]
pub(super) struct OwnHand;

/// Whether an own hand is drawn now: the plain one hides then.
#[derive(Resource, Default)]
pub(crate) struct HasOwnHand(pub bool);

/// What the hand was cut from: the body and its meshes.
#[derive(Default, PartialEq)]
pub(super) struct CutFrom {
    body: Option<Entity>,
    meshes: Vec<AssetId<Mesh>>,
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(super) fn own_hand(
    mut commands: Commands,
    (held, settings, claim, open, two_handed): (
        Option<Res<OwnHeld>>,
        Res<super::VrSettings>,
        Res<vr::PointerClaim>,
        Option<Res<crate::ui_view::UiOpen>>,
        Res<super::hands::TwoHanded>,
    ),
    aims: Query<(Entity, &vr::Tracked), With<vr::LeftAim>>,
    (children, names, parents, places): (
        Query<&Children>,
        Query<&Name>,
        Query<&ChildOf>,
        Query<&GlobalTransform>,
    ),
    skins: Query<(
        &Mesh3d,
        &Skin,
        &MeshMaterial3d<OdysseyMaterial>,
        Option<&bevy::mesh::MeshTag>,
    )>,
    (mut meshes, bindposes): (
        ResMut<Assets<Mesh>>,
        Res<Assets<SkinnedMeshInverseBindposes>>,
    ),
    mut hands: Query<(Entity, &mut Visibility, &mut Transform), With<OwnHand>>,
    mut has: ResMut<HasOwnHand>,
    mut cut_from: Local<CutFrom>,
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
    let now = CutFrom {
        body,
        meshes: skinned
            .iter()
            .filter_map(|e| skins.get(*e).ok())
            .map(|(mesh, ..)| mesh.0.id())
            .collect(),
    };
    let ready = now.meshes.iter().all(|id| meshes.get(*id).is_some());
    if *cut_from != now && ready {
        for (hand, ..) in &hands {
            commands.entity(hand).despawn();
        }
        has.0 = false;
        let aim = aims.iter().next().map(|(aim, _)| aim);
        if let (Some(body), Some(aim)) = (body, aim) {
            let found = cut_hand(
                body,
                &under,
                &skinned,
                (&names, &parents, &places, &skins),
                (&mut meshes, &bindposes),
            );
            match found {
                Some(parts) => {
                    let hand = commands
                        .spawn((
                            OwnHand,
                            hand_place(&settings),
                            Visibility::Hidden,
                            ChildOf(aim),
                        ))
                        .id();
                    let count = parts.len();
                    for (mesh, material, tag) in parts {
                        let mut part = commands.spawn((
                            Mesh3d(mesh),
                            material,
                            Transform::IDENTITY,
                            bevy::camera::visibility::NoFrustumCulling,
                            ChildOf(hand),
                        ));
                        if let Some(tag) = tag {
                            part.insert(tag);
                        }
                    }
                    has.0 = true;
                    info!("vr: the character's own left hand cut from its body ({count} meshes)");
                }
                None => info!("vr: no left hand to cut from the body: the plain hand"),
            }
        }
        *cut_from = now;
    }
    // Shown as the plain hand would be.
    let menu = claim.0 || open.is_some_and(|open| open.0);
    let empty = held
        .as_deref()
        .is_some_and(|held| held.body.is_some() && held.hands[1].is_none());
    let tracked = aims.iter().next().is_some_and(|(_, tracked)| tracked.0);
    let gripping = two_handed.0 && two_handed.1.blade;
    let shown = if empty && tracked && !menu && !gripping {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    };
    let place = hand_place(&settings);
    for (_, mut visibility, mut transform) in &mut hands {
        visibility.set_if_neq(shown);
        if *transform != place {
            *transform = place;
        }
    }
}

/// Where the hand's wrist stands under the aim (`WRIST_M`, `hand_*`).
fn hand_place(settings: &super::VrSettings) -> Transform {
    Transform::from_xyz(0.0, settings.hand_up, WRIST_M + settings.hand_back)
        .with_rotation(Quat::from_rotation_z(settings.hand_roll.to_radians()))
        .with_scale(Vec3::splat(settings.hand_scale.max(0.1)))
}

/// The hand's meshes cut from `body`'s skinned meshes, posed in the hand's
/// frame (`own_hand`), each with its material and tag.
#[allow(clippy::type_complexity)]
fn cut_hand(
    body: Entity,
    under: &[Entity],
    skinned: &[Entity],
    (names, parents, places, skins): (
        &Query<&Name>,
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
    let named = |entity: &Entity, name: &str| {
        names
            .get(*entity)
            .is_ok_and(|named| named.as_str().eq_ignore_ascii_case(name))
    };
    // KOTOR's skin bone is `lhand_g` (`lhand` its hook under it); a model
    // with only `lhand` has it.
    let lhand = *under
        .iter()
        .find(|e| named(e, "lhand_g"))
        .or_else(|| under.iter().find(|e| named(e, "lhand")))?;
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
    let into_hand = hand_frame(wrist.w_axis.truncate(), elbow, middle)?.inverse();
    let mut parts = Vec::new();
    for &entity in skinned {
        let Ok((mesh, skin, material, tag)) = skins.get(entity) else {
            continue;
        };
        let Some(whole) = meshes.get(&mesh.0).and_then(crate::severing::piece) else {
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
/// and the body's middle: +X inward (the palm toward the middle), -Z along
/// the forearm to the fingers, +Y the back of the hand; `None` if the
/// three are in a line.
fn hand_frame(wrist: Vec3, elbow: Vec3, middle: Vec3) -> Option<Mat4> {
    let along = (wrist - elbow).normalize_or_zero();
    let toward = middle - wrist;
    let inward = (toward - along * toward.dot(along)).normalize_or_zero();
    if along == Vec3::ZERO || inward == Vec3::ZERO {
        return None;
    }
    let up = inward.cross(along);
    Some(Mat4::from_cols(
        inward.extend(0.0),
        up.extend(0.0),
        (-along).extend(0.0),
        wrist.extend(1.0),
    ))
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
        let into_hand = hand_frame(wrist, elbow, middle).unwrap().inverse();
        // A fingertip below the wrist: ahead (-Z) in hand space.
        let tip = into_hand.transform_point3(wrist + Vec3::NEG_Y * 0.1);
        assert!((tip - Vec3::new(0.0, 0.0, -0.1)).length() < 1e-5, "{tip:?}");
        // The palm's side, toward the middle: +X.
        let palm = into_hand.transform_vector3(Vec3::X);
        assert!((palm - Vec3::X).length() < 1e-5, "{palm:?}");
        assert!(hand_frame(wrist, elbow, wrist + Vec3::NEG_Y).is_none());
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
