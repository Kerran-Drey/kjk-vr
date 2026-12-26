//! Where things hang on the drawn body's waist and shoulders: read once from
//! a body's model, in the space of the bones they go with.
//! - Six places round the belt, from its front to its right side
//!   (`Waist::place`), just out from the clothes, those at the front as far
//!   out as the chest over them leaves them seen from the player's eyes.
//! - A place before each shoulder (`Waist::shoulders`).

use asset_odyssey::model::ModelIr;
use bevy::prelude::*;

use super::body::arms_of;
use super::forearm::points_of;
use crate::scene::to_mat4;

/// How many places the belt has.
pub(super) const PLACES: usize = 6;
/// The belt from a little left of the front to behind the right hip, where
/// the right hand comes without turning the body: ways round it, from the
/// front to the right (degrees), read at so many of them.
const FROM_DEG: f32 = -18.0;
const TO_DEG: f32 = 107.0;
const READS: usize = 26;

/// The way round the body from its front, to the right, a `share` along.
fn way_of(share: f32) -> Vec2 {
    let (sin, cos) = (FROM_DEG + share * (TO_DEG - FROM_DEG))
        .to_radians()
        .sin_cos();
    Vec2::new(sin, cos)
}

/// Read `n`'s share of the way.
fn read_at(n: usize) -> f32 {
    n as f32 / (READS - 1) as f32
}

/// The belt's height: this much of the pelvis's own under it (KOTOR's bone
/// is above the hips).
const UNDER: f32 = 0.09;
/// The belt's band (metres up and down), and how far a place is out from it.
const BAND_M: f32 = 0.03;
const OUT_M: f32 = 0.045;
/// The body's half thickness where the model gives no surface, and the most.
const THICK_M: f32 = 0.12;
const THICKEST_M: f32 = 0.24;
/// The eyes over the shoulders, as a share of the shoulders' height.
const EYES_OVER: f32 = 0.15;
/// The most a place is moved out to be seen past the chest (metres).
const PAST_CHEST_M: f32 = 0.12;
const CLEAR_M: f32 = 0.02;

/// A shoulder's place: its way from the joint (out, ahead, up), how far
/// over the surface (metres), and then so far in, ahead and down: before the
/// shoulder, where the eyes see it and a real one is not in the way.
const SHOULDER_WAY: Vec3 = Vec3::new(0.35, 0.65, 0.67);
const SHOULDER_LIFT_M: f32 = 0.02;
const SHOULDER_M: f32 = 0.08;
const BEFORE_M: Vec3 = Vec3::new(-0.02, 0.13, -0.03);

#[derive(Debug, Clone)]
pub(super) struct Waist {
    /// The bone the belt hangs from.
    pub node: usize,
    /// The model's space into that bone's, and its turn.
    into: Mat4,
    turn: Quat,
    /// The belt's height, and the surface's distance each way round
    /// (`read_at`; the model's space: +X right, +Y ahead, +Z up).
    height: f32,
    round: [f32; READS],
    /// The shoulders' middle, and the front over the belt: how far ahead
    /// (at each height).
    shoulder: Vec3,
    front: Vec<Vec2>,
    /// The bone the shoulders' places go with, and the right and the left
    /// one there.
    pub upper: usize,
    pub shoulders: [Vec3; 2],
}

impl Waist {
    /// Read from a body's model; none without KOTOR's bones.
    pub(super) fn of(ir: &ModelIr) -> Option<Waist> {
        let world = |node: usize| to_mat4(&ir.nodes[node].world);
        let at = |node: usize| world(node).w_axis.truncate();
        let named = |names: &[&str]| names.iter().find_map(|name| ir.node_index(name));
        let node = named(&["pelvis_g", "torso_g"])?;
        let upper = named(&["torsoupr_g", "torso_g"])?;
        let biceps = arms_of(ir)?.map(|arm| arm.nodes[0]);
        let [right, left] = biceps.map(at);
        let shoulder = (right + left) / 2.0;
        // The surface of each bone's skin, in the model's space.
        let surface = |bones: &[usize]| -> Vec<Vec3> {
            let of = |bone: &usize| {
                let place = world(*bone);
                (points_of(ir, *bone, Some(*bone)).into_iter())
                    .map(move |point| place.transform_point3(point))
            };
            bones.iter().flat_map(of).collect()
        };
        let middle = ["pelvis_g", "torso_g", "torsoupr_g", "rthigh_g", "lthigh_g"];
        let mut bones: Vec<usize> = middle.iter().filter_map(|n| ir.node_index(n)).collect();
        let points = surface(&bones);
        let height = at(node).z * (1.0 - UNDER);
        let band = |point: &&Vec3| (point.z - height).abs() < BAND_M;
        let read: [f32; READS] = std::array::from_fn(|n| {
            let way = way_of(read_at(n));
            let side = Vec2::new(way.y, -way.x);
            let far = (points.iter().filter(band))
                .filter(|point| point.truncate().dot(side).abs() < 0.03)
                .map(|point| point.truncate().dot(way))
                .fold(0.0, f32::max);
            let far = if far > 0.05 { far } else { THICK_M };
            far.min(THICKEST_M)
        });
        // A pouch or a fold evened out.
        let round = std::array::from_fn(|n| {
            let near = &read[n.saturating_sub(2)..(n + 3).min(READS)];
            near.iter().sum::<f32>() / near.len() as f32
        });
        // The furthest ahead in each step of height.
        let steps = ((shoulder.z - height - 0.08) / 0.02).clamp(0.0, 60.0) as usize;
        let front = (0..steps)
            .filter_map(|step| {
                let low = height + 0.08 + step as f32 * 0.02;
                (points.iter())
                    .filter(|at| at.x.abs() < 0.16 && (low..low + 0.02).contains(&at.z))
                    .map(|at| Vec2::new(at.y, at.z))
                    .max_by(|a, b| a.x.total_cmp(&b.x))
            })
            .collect();
        bones.extend(biceps);
        let upper_points = surface(&bones);
        let into_upper = world(upper).inverse();
        let shoulders = [(right, 1.0), (left, -1.0)].map(|(joint, side)| {
            let way = (SHOULDER_WAY * Vec3::new(side, 1.0, 1.0)).normalize();
            let far = (upper_points.iter())
                .map(|point| *point - joint)
                .filter(|from| from.reject_from_normalized(way).length() < 0.025)
                .map(|from| from.dot(way))
                .fold(0.0, f32::max);
            let far = if far > 0.02 { far } else { SHOULDER_M };
            let at = joint + way * (far.min(0.16) + SHOULDER_LIFT_M);
            into_upper.transform_point3(at + BEFORE_M * Vec3::new(side, 1.0, 1.0))
        });
        let into = world(node).inverse();
        let turn = into.to_scale_rotation_translation().1.normalize();
        let sane = into.is_finite() && shoulders.iter().all(|at| at.is_finite());
        sane.then_some(Waist {
            node,
            into,
            turn,
            height,
            round,
            shoulder,
            front,
            upper,
            shoulders,
        })
    }

    /// The belt's places, from the player's left to the right, as far from
    /// one another each along the body, in its bone's space, turned as the
    /// model stands, their ahead (+Y) out from the body. The body stands
    /// `back` behind the eyes (`body_back`); `out` and `up` move the whole
    /// belt (metres).
    pub(super) fn places(&self, back: f32, [out, up]: [f32; 2]) -> [Transform; PLACES] {
        let eyes = Vec2::new(self.shoulder.y + back, self.shoulder.z * (1.0 + EYES_OVER));
        let slope = (self.front.iter())
            .map(|front| (front.x - eyes.x) / (eyes.y - front.y).max(0.05))
            .fold(0.0, f32::max);
        let line: [Vec3; READS] = std::array::from_fn(|n| {
            let way = way_of(read_at(n));
            let mut at = (way * (self.round[n] + OUT_M)).extend(self.height + up);
            // As far ahead as it is seen from the eyes past the chest, which
            // is over the front; at the side less and less of it.
            let seen = eyes.x + slope * (eyes.y - at.z) + CLEAR_M;
            let under = (way.y * 1.5).clamp(0.0, 1.0);
            at.y += (seen - at.y).clamp(0.0, PAST_CHEST_M) * under;
            at + way.extend(0.0) * out
        });
        let mut long = [0.0; READS];
        for n in 1..READS {
            long[n] = long[n - 1] + line[n - 1].distance(line[n]);
        }
        std::array::from_fn(|place| {
            let wanted = long[READS - 1] * place as f32 / (PLACES - 1) as f32;
            let n = (1..READS - 1)
                .find(|n| long[*n] >= wanted)
                .unwrap_or(READS - 1);
            let part = (wanted - long[n - 1]) / (long[n] - long[n - 1]).max(1e-5);
            let at = line[n - 1].lerp(line[n], part);
            let way = way_of(read_at(n - 1).lerp(read_at(n), part));
            let turned = Quat::from_rotation_z(-way.x.atan2(way.y));
            Transform::from_translation(self.into.transform_point3(at))
                .with_rotation((self.turn * turned).normalize())
        })
    }
}

/// The belt's place `n` without a drawn body: from the head (right, up,
/// back; `draw_zones::zone_at`).
pub(super) fn from_head(n: usize, [out, up]: [f32; 2]) -> Vec3 {
    let way = way_of(n as f32 / (PLACES - 1) as f32) * (0.21 + out);
    Vec3::new(way.x, -0.66 + up, 0.05 - way.y)
}

/// A shoulder's place so (0 right, 1 left).
pub(super) fn shoulder_from_head(side: usize) -> Vec3 {
    let out = if side == 0 { 0.18 } else { -0.18 };
    Vec3::new(out, -0.2, -0.08)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn waist(chest: f32) -> Waist {
        Waist {
            node: 0,
            into: Mat4::IDENTITY,
            turn: Quat::IDENTITY,
            height: 1.0,
            round: [0.15; READS],
            shoulder: Vec3::new(0.0, 0.0, 1.45),
            front: vec![Vec2::new(chest, 1.3)],
            upper: 0,
            shoulders: [Vec3::ZERO; 2],
        }
    }

    #[test]
    fn the_belts_places_go_from_left_to_right_and_face_out() {
        let waist = waist(0.0);
        let places = waist.places(0.1, [0.0; 2]);
        let apart: Vec<f32> = (places.windows(2))
            .map(|pair| pair[0].translation.distance(pair[1].translation))
            .collect();
        // Wider apart than a grenade there is wide (`belt::GRENADE_SIZE`).
        assert!(apart.iter().all(|apart| *apart > 0.08), "{apart:?}");
        assert!(places[0].translation.x < 0.0 && places[5].translation.x > 0.15);
        for (n, place) in places.iter().enumerate() {
            let ahead = (place.rotation * Vec3::Y).truncate();
            let out = place.translation.truncate().normalize();
            assert!(ahead.dot(out) > 0.95, "{n}: {place:?}");
        }
    }

    #[test]
    fn a_place_is_seen_past_the_chest() {
        let (flat, broad) = (waist(0.0), waist(0.16));
        let ahead = |waist: &Waist, back| waist.places(back, [0.0; 2])[1].translation.y;
        assert!(ahead(&broad, 0.05) > ahead(&flat, 0.05) + 0.05);
        // The body well behind the eyes: nothing in the way.
        assert!((ahead(&broad, 0.2) - ahead(&flat, 0.2)).abs() < 1e-5);
    }
}
