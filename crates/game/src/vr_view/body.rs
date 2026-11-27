//! The character's own body in a headset's first person (the VR fork's),
//! its arms reaching for the controllers (`full_body`).
//!
//! The body was hidden while the player looked through its eyes; now it
//! shows as flat first person draws it, its head kept from the eye
//! (`first_person::UNSEEN`), stood `body_back` behind where it stands so
//! the collar does not fill the view. After the game posed it (`Drawn`),
//! each arm is turned to reach its controller: the shoulder stays where
//! the pose has it, the wrist goes to where the controller holds the hand
//! (`WRIST_M` behind its aim's point, `arm_scale` of the way out from the
//! shoulder), and the elbow bends down, back and out (`elbow_out`) as a
//! two-bone limb does (`solve`). The hand turns as the controller does,
//! by how the model's hand bone stands in a hand held so at rest
//! (`hand_offset`: the fingers along the forearm, the palm inward). The
//! pose is the game's again next frame; nothing here reaches the sim.
//!
//! KOTOR's arm bones are `lbicep_g`, `lforearm_g`, `lhand_g` (and `r…`),
//! found by the model's node names (the drawn nodes carry none).

use std::collections::HashMap;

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
    offset: Quat,
}

/// The own body's arms (right, left), when the player looks through its
/// eyes and its model has them; and whether the body shows (`full_body`).
#[derive(Resource, Default)]
pub(crate) struct BodyArms {
    pub arms: Option<[Arm; 2]>,
    pub shown: bool,
}

/// An arm's bones by their node indices, and its hand's offset.
#[derive(Clone, Copy)]
pub(super) struct ArmIr {
    nodes: [usize; 3],
    offset: Quat,
}

/// Each arm's bones' names (right, left; bicep, forearm, hand): the skin's
/// bone first, else a model with only the plain name.
const NAMES: [[[&str; 2]; 3]; 2] = [
    [
        ["rbicep_g", "rbicep"],
        ["rforearm_g", "rforearm"],
        ["rhand_g", "rhand"],
    ],
    [
        ["lbicep_g", "lbicep"],
        ["lforearm_g", "lforearm"],
        ["lhand_g", "lhand"],
    ],
];

/// The own body's arms found (by the model's node names, kept per model).
pub(super) fn find_arms(
    held: Option<Res<OwnHeld>>,
    scene: Option<Res<crate::scene::SceneContent>>,
    settings: Res<super::VrSettings>,
    mut arms: ResMut<BodyArms>,
    mut by_model: Local<HashMap<usize, Option<[ArmIr; 2]>>>,
) {
    let found = held
        .as_deref()
        .and_then(|held| held.kotor.as_ref())
        .and_then(|(model, nodes)| {
            let ir = &scene.as_deref()?.0.models.get(*model)?.ir;
            let both = *by_model.entry(*model).or_insert_with(|| arms_of(ir));
            let both = both?;
            let arm = |side: &ArmIr| {
                let [bicep, forearm, hand] = side.nodes.map(|at| nodes.get(at).copied());
                Some(Arm {
                    bicep: bicep?,
                    forearm: forearm?,
                    hand: hand?,
                    offset: side.offset,
                })
            };
            Some([arm(&both[0])?, arm(&both[1])?])
        });
    if arms.arms != found {
        match &found {
            Some(_) => info!("vr: the own body's arms found"),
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
}

/// A model's arms, if it has all six bones, each arm's bicep over its
/// forearm over its hand.
fn arms_of(ir: &asset_odyssey::model::ModelIr) -> Option<[ArmIr; 2]> {
    let side = |n: usize| {
        let nodes = NAMES[n].map(|names| names.iter().find_map(|name| ir.node_index(name)));
        let [bicep, forearm, hand] = [nodes[0]?, nodes[1]?, nodes[2]?];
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
        if !over(forearm, bicep) || !over(hand, forearm) {
            return None;
        }
        let at = |node: usize| crate::scene::to_mat4(&ir.nodes[node].world);
        let offset = hand_offset(at(forearm), at(hand), n == 1)?;
        Some(ArmIr {
            nodes: [bicep, forearm, hand],
            offset,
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

/// Where the body was stood back last (its root, its place as written, how
/// far it was moved in its parent's space): moved back once more only if
/// the game placed it again.
#[derive(Default)]
pub(super) struct StoodBack(Option<(Entity, Transform, Vec3)>);

/// The arms turned to the controllers, the body stood back (`full_body`).
#[allow(clippy::type_complexity)]
pub(super) fn reach(
    held: Option<Res<OwnHeld>>,
    (arms, settings): (Res<BodyArms>, Res<super::VrSettings>),
    aims: Query<
        (Entity, &vr::Tracked, Has<vr::LeftAim>),
        Or<(With<vr::LeftAim>, With<vr::RightAim>)>,
    >,
    parents: Query<&ChildOf>,
    mut transforms: Query<&mut Transform>,
    mut stood: Local<StoodBack>,
) {
    let body = held.as_deref().and_then(|held| held.body);
    // The game's own place again, where we moved it and it did not.
    if let Some((root, written, moved)) = stood.0.take()
        && let Ok(mut place) = transforms.get_mut(root)
        && *place == written
    {
        place.translation -= moved;
    }
    let (Some(body), Some(both), true) = (body, arms.arms, arms.shown) else {
        return;
    };
    // The body's right, from its shoulders.
    let (Some(right_shoulder), Some(left_shoulder)) = (
        world_of(both[0].bicep, &transforms, &parents),
        world_of(both[1].bicep, &transforms, &parents),
    ) else {
        return;
    };
    let right = Vec3::from(right_shoulder.translation - left_shoulder.translation);
    let right = Vec3::new(right.x, 0.0, right.z).normalize_or_zero();
    if right == Vec3::ZERO {
        return;
    }
    let up = Vec3::Y;
    let back = right.cross(up);
    // Stood back along the body's back (in its parent's space).
    if settings.body_back != 0.0
        && let Some(parent) = parents.get(body).ok().map(ChildOf::parent)
        && let Some(over) = world_of(parent, &transforms, &parents)
    {
        let moved = over.inverse().transform_vector3(back * settings.body_back);
        if let Ok(mut place) = transforms.get_mut(body) {
            place.translation += moved;
            stood.0 = Some((body, *place, moved));
        }
    }
    for (aim, tracked, left) in &aims {
        if !tracked.0 {
            continue;
        }
        let side = usize::from(left);
        let Some(aim) = world_of(aim, &transforms, &parents) else {
            continue;
        };
        let (_, aim_turn, _) = aim.to_scale_rotation_translation();
        let mirror = if left { 1.0 } else { -1.0 };
        let wrist = aim.transform_point3(Vec3::new(
            0.0,
            settings.hand_up,
            WRIST_M + settings.hand_back,
        ));
        let turn = aim_turn * Quat::from_rotation_z(mirror * settings.hand_roll.to_radians());
        let outward = right * if left { -1.0 } else { 1.0 };
        let pole = -up + outward * settings.elbow_out + back * 0.5;
        reach_arm(
            &both[side],
            wrist,
            turn,
            pole,
            settings.arm_scale,
            (&mut transforms, &parents),
        );
    }
}

/// `arm` turned so its wrist reaches `wrist` (`scale` of the way from the
/// shoulder), its elbow bent toward `pole`, its hand turned to `turn` (the
/// held hand's frame, `Arm::offset`).
fn reach_arm(
    arm: &Arm,
    wrist: Vec3,
    turn: Quat,
    pole: Vec3,
    scale: f32,
    (transforms, parents): (&mut Query<&mut Transform>, &Query<&ChildOf>),
) -> Option<()> {
    let at = |bone: Entity, transforms: &Query<&mut Transform>| world_of(bone, transforms, parents);
    let over_of = |bone: Entity, transforms: &Query<&mut Transform>| {
        world_of(parents.get(bone).ok()?.parent(), transforms, parents)
    };
    let turn_of = |at: &bevy::math::Affine3A| at.to_scale_rotation_translation().1;
    let shoulder = Vec3::from(at(arm.bicep, transforms)?.translation);
    let elbow_was = Vec3::from(at(arm.forearm, transforms)?.translation);
    let wrist_was = Vec3::from(at(arm.hand, transforms)?.translation);
    let target = shoulder + (wrist - shoulder) * scale.max(0.1);
    let (elbow, wrist) = solve(
        shoulder,
        shoulder.distance(elbow_was),
        elbow_was.distance(wrist_was),
        target,
        pole,
    )?;
    // Each bone turned so the next joint goes where it should, from where
    // the bones above now have it; the hand as the controller holds it.
    for (bone, from, was, now) in [
        (arm.bicep, shoulder, elbow_was, elbow),
        (arm.forearm, elbow, Vec3::ZERO, wrist),
    ] {
        let over = over_of(bone, transforms)?;
        let place = at(bone, transforms)?;
        let was = if bone == arm.forearm {
            Vec3::from(at(arm.hand, transforms)?.translation)
        } else {
            was
        };
        let wanted = turn_toward(turn_of(&place), was - from, now - from);
        transforms.get_mut(bone).ok()?.rotation = (turn_of(&over).inverse() * wanted).normalize();
    }
    let over = over_of(arm.hand, transforms)?;
    transforms.get_mut(arm.hand).ok()?.rotation =
        (turn_of(&over).inverse() * turn * arm.offset).normalize();
    Some(())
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
fn world_of(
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

#[cfg(test)]
mod tests {
    use super::*;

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
            offset,
        };
        let wrist = Vec3::new(0.3, 1.2, -0.35);
        let turn = Quat::from_euler(EulerRot::YXZ, 0.5, -0.3, 0.1);
        world
            .run_system_once(
                move |mut transforms: Query<&mut Transform>, parents: Query<&ChildOf>| {
                    reach_arm(
                        &arm,
                        wrist,
                        turn,
                        Vec3::NEG_Y,
                        1.0,
                        (&mut transforms, &parents),
                    )
                    .unwrap();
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
