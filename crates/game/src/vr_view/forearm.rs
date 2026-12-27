//! The drawn body's left forearm, for what lies on it (`commlink`), and its
//! right index finger, for what pushes that: read once from a body's model.
//!
//! The forearm's surface is its skin's own (a sleeve's, a bracer's), in
//! its bone's space: what lies on it keeps its place there
//! however the arm is held, long or short.

use asset_odyssey::model::ModelIr;
use bevy::prelude::*;

use super::body::arms_of;
use crate::scene::to_mat4;

/// A skin's vertex is the bone's with this much of its weight.
const MOSTLY: f32 = 0.5;
/// The surface's height where the model gives no vertex there (metres).
const HIGH_M: f32 = 0.045;
/// No more of a wide sleeve than this is stood on (metres).
const HIGHEST_M: f32 = 0.14;
/// The most what lies on it tips with it (its slope).
const STEEPEST: f32 = 0.35;
/// How close together the surface's points are (metres), and the most of
/// them along a triangle's side.
const CLOSE_M: f32 = 0.008;
const MOST_STEPS: usize = 24;
/// The finger's end past its last joint where the model gives none.
const FINGERTIP_M: f32 = 0.022;

/// The forearm (its node), in its bone's space.
#[derive(Debug, Clone)]
pub(super) struct Forearm {
    pub node: usize,
    /// From the elbow to the wrist, and how far.
    along: Vec3,
    pub long: f32,
    /// Its upper side: up as a controller is held (`body::hand_offset`).
    up: Vec3,
    points: Vec<Vec3>,
}

/// The right index finger: its joints' nodes with their rest turns (open),
/// the last the finger's end hangs from, and that end in its space.
#[derive(Debug, Clone)]
pub(super) struct Finger {
    pub joints: Vec<(usize, Quat)>,
    pub end: Vec3,
}

#[derive(Debug, Clone)]
pub(super) struct Limbs {
    pub forearm: Forearm,
    pub finger: Option<Finger>,
}

/// Whether node `at` hangs under `top`, itself too.
fn under(ir: &ModelIr, mut at: usize, top: usize) -> bool {
    loop {
        if at == top {
            return true;
        }
        match ir.nodes.get(at).and_then(|node| node.parent) {
            Some(parent) => at = parent,
            None => return false,
        }
    }
}

/// The surface that goes with node `bone`, in its space, as points close
/// together (`CLOSE_M`): the triangles of a skin's vertices that are mostly
/// the bone's, and of the rigid pieces under it (but not under `but`).
pub(super) fn points_of(ir: &ModelIr, bone: usize, but: Option<usize>) -> Vec<Vec3> {
    let into = to_mat4(&ir.nodes[bone].world).inverse();
    let mut points = Vec::new();
    for mesh in &ir.meshes {
        let vertices: Vec<Option<Vec3>> = if let Some(skin) = &mesh.skin {
            let Some(joint) = skin.joints.iter().position(|node| *node == bone) else {
                continue;
            };
            let Some(bind) = skin.inverse_binds.get(joint).map(to_mat4) else {
                continue;
            };
            let weighed = skin.vertex_joints.iter().zip(&skin.vertex_weights);
            (mesh.positions.iter().zip(weighed))
                .map(|(at, (joints, weights))| {
                    let weight: f32 = (joints.iter().zip(weights))
                        .filter(|(of, _)| usize::from(**of) == joint)
                        .map(|(_, weight)| weight)
                        .sum();
                    (weight >= MOSTLY).then(|| bind.transform_point3(Vec3::from_array(*at)))
                })
                .collect()
        } else if under(ir, mesh.node, bone) && but.is_none_or(|but| !under(ir, mesh.node, but)) {
            let place = into * to_mat4(&ir.nodes[mesh.node].world);
            let at = |at: &[f32; 3]| Some(place.transform_point3(Vec3::from_array(*at)));
            mesh.positions.iter().map(at).collect()
        } else {
            continue;
        };
        for corners in mesh.indices.as_chunks::<3>().0 {
            let at = corners.map(|n| vertices.get(n as usize).copied().flatten());
            let [Some(a), Some(b), Some(c)] = at else {
                continue;
            };
            let longest = (a.distance(b)).max(b.distance(c)).max(c.distance(a));
            let steps = ((longest / CLOSE_M).ceil() as usize).clamp(1, MOST_STEPS);
            for i in 0..=steps {
                for j in 0..=steps - i {
                    let (u, v) = (i as f32 / steps as f32, j as f32 / steps as f32);
                    points.push(a + (b - a) * u + (c - a) * v);
                }
            }
        }
    }
    points.retain(|point| point.is_finite());
    points
}

impl Limbs {
    /// Read from a body's model; none without KOTOR's arms (`arms_of`).
    pub(super) fn of(ir: &ModelIr) -> Option<Limbs> {
        let [right, left] = arms_of(ir)?;
        let world = |node: usize| to_mat4(&ir.nodes[node].world);
        let turn = |node: usize| world(node).to_scale_rotation_translation().1.normalize();
        // The held hand's up in the model, as it stands at rest.
        let up_of = |hand: usize, offset: Quat| turn(hand) * offset.inverse() * Vec3::Y;
        let [_, forearm, hand] = left.nodes;
        let wrist = (world(forearm).inverse()).transform_point3(world(hand).w_axis.truncate());
        let along = wrist.try_normalize()?;
        let up = turn(forearm).inverse() * up_of(hand, left.offset);
        let up = (up - along * up.dot(along)).try_normalize()?;
        Some(Limbs {
            forearm: Forearm {
                node: forearm,
                along,
                long: wrist.length(),
                up,
                points: points_of(ir, forearm, Some(hand)),
            },
            finger: index_of(ir, up_of(right.nodes[2], right.offset)),
        })
    }
}

/// The right hand's index finger: of its fingers (`viewer_rig::is_finger`,
/// not the thumb) the one furthest to the thumb's side, `up`.
fn index_of(ir: &ModelIr, up: Vec3) -> Option<Finger> {
    let named = |name: &str| {
        let name = name.to_ascii_lowercase();
        (crate::viewer_rig::is_finger(&name)
            && name.starts_with('r')
            && !name[1..].starts_with("thumb"))
        .then(|| name.as_bytes()[1])
    };
    let at = |node: usize| to_mat4(&ir.nodes[node].world).w_axis.truncate();
    let fingers: Vec<(usize, u8)> = (ir.nodes.iter().enumerate())
        .filter_map(|(n, node)| Some((n, named(&node.name)?)))
        .collect();
    let (_, letter) = fingers
        .iter()
        .filter(|(n, letter)| {
            // Each finger by its first joint.
            let over = ir.nodes[*n].parent.and_then(|up| named(&ir.nodes[up].name));
            over != Some(*letter)
        })
        .copied()
        .max_by(|(a, _), (b, _)| at(*a).dot(up).total_cmp(&at(*b).dot(up)))?;
    let mut joints: Vec<usize> = fingers
        .iter()
        .filter(|(_, of)| *of == letter)
        .map(|(n, _)| *n)
        .collect();
    // From the hand out: a joint after the one it hangs from.
    joints.sort_by_key(|n| joints_over(ir, *n));
    let (first, last) = (*joints.first()?, *joints.last()?);
    let into = to_mat4(&ir.nodes[last].world).inverse();
    let from = into.transform_point3(at(first));
    let end = points_of(ir, last, None)
        .into_iter()
        .max_by(|a, b| a.distance(from).total_cmp(&b.distance(from)))
        .unwrap_or_else(|| -from.normalize_or_zero() * FINGERTIP_M);
    let rest = |n: usize| {
        let [x, y, z, w] = ir.nodes[n].rotation;
        (n, Quat::from_xyzw(x, y, z, w).normalize())
    };
    Some(Finger {
        joints: joints.into_iter().map(rest).collect(),
        end,
    })
}

fn joints_over(ir: &ModelIr, mut node: usize) -> usize {
    let mut over = 0;
    while let Some(parent) = ir.nodes[node].parent {
        node = parent;
        over += 1;
    }
    over
}

impl Forearm {
    /// Where something flat lies on it, in its bone's space: its middle
    /// `back` from the wrist, `roll` (radians) round the arm from its upper
    /// side (clockwise looking from the elbow to the hand), `size` along and
    /// across the arm, `lift` over the surface (metres). Its +X is towards
    /// the hand, its face (+Z) out; it tips as the surface under it does.
    pub(super) fn lay(&self, back: f32, roll: f32, size: Vec2, lift: f32) -> Transform {
        let half = (size.x / 2.0).min(self.long / 2.0);
        let middle = (self.long - back).clamp(half, self.long - half);
        let out = Quat::from_axis_angle(self.along, roll) * self.up;
        let side = out.cross(self.along);
        // The surface's height under it: (along from the middle, height).
        let under: Vec<(f32, f32)> = self
            .points
            .iter()
            .map(|point| {
                (
                    point.dot(self.along) - middle,
                    point.dot(side),
                    point.dot(out),
                )
            })
            .filter(|(along, across, height)| {
                along.abs() <= half + 0.01 && across.abs() <= size.y / 2.0 + 0.005 && *height > 0.0
            })
            .map(|(along, _, height)| (along, height.min(HIGHEST_M)))
            .collect();
        let highest = |of: &dyn Fn(f32) -> bool| {
            (under.iter())
                .filter(|(along, _)| of(*along))
                .map(|(_, height)| *height)
                .reduce(f32::max)
        };
        let slope = match (highest(&|at| at > 0.0), highest(&|at| at <= 0.0)) {
            (Some(hand), Some(elbow)) if half > 0.01 => {
                ((hand - elbow) / half).clamp(-STEEPEST, STEEPEST)
            }
            _ => 0.0,
        };
        // Tipped so, over all of it.
        let height = (under.iter())
            .map(|(along, height)| height - slope * along)
            .reduce(f32::max)
            .unwrap_or(HIGH_M);
        let forward = (self.along + out * slope).normalize();
        let face = forward.cross(side).normalize() * -1.0;
        let face = if face.dot(out) < 0.0 { -face } else { face };
        let turn = Quat::from_mat3(&Mat3::from_cols(forward, face.cross(forward), face));
        Transform::from_translation(self.along * middle + out * height + face * lift)
            .with_rotation(turn.normalize())
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    /// A forearm along +X, its top +Z, thicker at the elbow.
    pub(in super::super) fn tapered() -> Forearm {
        let mut points = Vec::new();
        for step in 0..=25 {
            let along = step as f32 * 0.01;
            let radius = 0.06 - along * 0.12;
            for turn in 0..24 {
                let (sin, cos) = (turn as f32 / 24.0 * std::f32::consts::TAU).sin_cos();
                points.push(Vec3::new(along, sin * radius, cos * radius));
            }
        }
        Forearm {
            node: 0,
            along: Vec3::X,
            long: 0.25,
            up: Vec3::Z,
            points,
        }
    }

    #[test]
    fn a_row_lies_flat_on_the_arm_and_clear_of_it() {
        let arm = tapered();
        let size = Vec2::new(0.12, 0.035);
        for roll in [0.0f32, 0.7, -1.2] {
            let place = arm.lay(0.1, roll, size, 0.005);
            assert!((place.translation.x - 0.15).abs() < 0.01);
            let face = place.rotation * Vec3::Z;
            assert!((place.rotation * Vec3::X).x > 0.97, "towards the hand");
            assert!(face.x > 0.05, "it tips with the taper: {face}");
            // Every point of the arm under it is behind its face.
            let into = place.compute_affine().inverse();
            for point in &arm.points {
                let at = into.transform_point3(*point);
                if at.x.abs() <= size.x / 2.0 && at.y.abs() <= size.y / 2.0 {
                    assert!(at.z < 0.0, "{at}");
                }
            }
            // And near it.
            let over = Vec2::new(place.translation.y, place.translation.z).length();
            assert!((0.035..0.065).contains(&over), "{over}");
        }
        // Rolled clockwise looking to the hand: from the top to the right.
        let rolled = arm.lay(0.1, std::f32::consts::FRAC_PI_2, size, 0.0);
        assert!(rolled.translation.y < -0.03, "{}", rolled.translation);
    }

    #[test]
    fn it_stays_between_the_elbow_and_the_wrist() {
        let arm = tapered();
        for back in [-0.1, 0.0, 0.3] {
            let x = arm
                .lay(back, 0.0, Vec2::new(0.12, 0.035), 0.0)
                .translation
                .x;
            assert!((0.055..=0.195).contains(&x), "{x}");
        }
    }
}
