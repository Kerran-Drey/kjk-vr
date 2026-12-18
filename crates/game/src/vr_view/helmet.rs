//! The suit's helmet seen from within (`suit_helmet`): in one of K1's two
//! suits (`first_person::is_suit`) the helmet is kept from the player's
//! eyes whole, as any head is. A see-through copy of it is drawn in its
//! place here, for the look of being inside it. The hidden one stays as it
//! is: it casts the shadow, and other players see it solid, drawn by their
//! own game. The copy hangs where the helmet hangs, on the same bones, so
//! it goes with the suit's chest and the head turns about inside it.

use std::collections::HashSet;

use bevy::camera::visibility::NoFrustumCulling;
use bevy::math::Affine3A;
use bevy::mesh::MeshTag;
use bevy::mesh::skinning::SkinnedMesh;
use bevy::prelude::*;

use super::VrSettings;
use crate::first_person::{HelmetGlass, UnseenMesh};
use crate::material::{OdysseyMaterial, Surface};
use crate::play_view::OwnHeld;

/// `material` as see-through as asked: `solid` of it is left.
///
/// All of its old surface's flags go: a shiny one's (an env map masked by
/// its texture's alpha, `OpaqueEnvMasked`) says its alpha is 1 whatever its
/// tint's is.
fn glass(material: &OdysseyMaterial, solid: f32) -> OdysseyMaterial {
    let mut glass = material.clone().as_surface(Surface::Blend);
    glass.params.tint.w *= solid.clamp(0.0, 1.0);
    glass
}

/// The suit the player looks out of, if it does (`find_suit`): its eyes and
/// the bones its helmet is drawn by (`first_person::suit_eyes`).
#[derive(Resource, Default)]
pub(super) struct Suit {
    /// The body it was found for: its model and its first node.
    of: Option<(usize, Entity)>,
    bones: Vec<(Entity, f32, Mat4)>,
    eyes: Vec3,
    ahead: Vec2,
}

impl Suit {
    pub(super) fn worn(&self) -> bool {
        !self.bones.is_empty()
    }

    /// Where the suit's eyes stand, by where `world` has its bones: as any
    /// body stands before the head (`body_back`), and `suit_back` further
    /// back, always at one place in the drawn helmet.
    pub(super) fn eyes(
        &self,
        settings: &VrSettings,
        world: impl Fn(Entity) -> Option<Affine3A>,
    ) -> Option<Vec3> {
        let ahead = self.ahead * (settings.body_back - settings.suit_back);
        let eyes = self.eyes + ahead.extend(0.0);
        self.through(world, |bone| bone.transform_point3(eyes))
    }

    /// How far (degrees) the helmet leans from upright.
    pub(super) fn lean(&self, world: impl Fn(Entity) -> Option<Affine3A>) -> Option<f32> {
        let up = self.through(world, |bone| bone.transform_vector3(Vec3::Z))?;
        Some(up.angle_between(Vec3::Y).to_degrees())
    }

    /// What `of` says of each bone, as much as it has of the helmet.
    fn through(
        &self,
        world: impl Fn(Entity) -> Option<Affine3A>,
        of: impl Fn(Affine3A) -> Vec3,
    ) -> Option<Vec3> {
        if !self.worn() {
            return None;
        }
        (self.bones.iter())
            .map(|(bone, share, bind)| {
                Some(of(world(*bone)? * Affine3A::from_mat4(*bind)) * *share)
            })
            .sum()
    }
}

/// Keeps `Suit` as the body the player looks out of is.
pub(super) fn find_suit(
    held: Option<Res<OwnHeld>>,
    scene: Option<Res<crate::scene::SceneContent>>,
    mut suit: ResMut<Suit>,
) {
    let held = held.as_deref().and_then(|held| held.kotor.as_ref());
    let of = held.and_then(|(model, nodes)| Some((*model, *nodes.first()?)));
    if suit.of == of {
        return;
    }
    *suit = Suit { of, ..default() };
    let Some(((model, nodes), scene)) = held.zip(scene) else {
        return;
    };
    let Some(ir) = scene.0.models.get(*model).map(|placed| &placed.ir) else {
        return;
    };
    let Some(found) = crate::first_person::suit_eyes(ir, super::EYE_SHARE) else {
        return;
    };
    let named: Vec<String> = (found.bones.iter())
        .map(|(at, share, _)| format!("{} {:.0}%", ir.nodes[*at].name, share * 100.0))
        .collect();
    info!(
        "vr: in a suit ({}): its eyes at {:?} at rest, facing {:?}, its helmet on {named:?}",
        ir.name, found.eyes, found.ahead
    );
    let bones: Option<Vec<_>> = (found.bones.iter())
        .map(|(at, share, bind)| Some((*nodes.get(*at)?, *share, *bind)))
        .collect();
    suit.bones = bones.unwrap_or_else(Vec::new);
    suit.eyes = found.eyes;
    suit.ahead = found.ahead;
}

/// Keeps a see-through copy of each mesh of the helmet the suit's wearer
/// does not see, while `suit_helmet` is over 0; the copies follow the
/// setting and their helmet's material as either changes.
#[allow(clippy::type_complexity)]
pub(super) fn helmet_glass(
    (settings, suit): (Res<VrSettings>, Res<Suit>),
    hidden: Query<
        (
            Entity,
            &Mesh3d,
            &MeshMaterial3d<OdysseyMaterial>,
            &Transform,
            &ChildOf,
            Option<&SkinnedMesh>,
            Option<&MeshTag>,
        ),
        With<UnseenMesh>,
    >,
    copies: Query<(Entity, &HelmetGlass, &MeshMaterial3d<OdysseyMaterial>)>,
    mut changes: MessageReader<AssetEvent<OdysseyMaterial>>,
    mut materials: ResMut<Assets<OdysseyMaterial>>,
    mut solid_was: Local<f32>,
    mut commands: Commands,
) {
    let changed: HashSet<AssetId<OdysseyMaterial>> = changes
        .read()
        .filter_map(|event| match event {
            AssetEvent::Modified { id } => Some(*id),
            _ => None,
        })
        .collect();
    let solid = settings.suit_helmet;
    let worn = solid > 0.0 && suit.worn();
    let mut copied = HashSet::new();
    for (entity, copy, material) in &copies {
        let Some((of, _, theirs, ..)) = hidden.get(copy.0).ok().filter(|_| worn) else {
            commands.entity(entity).try_despawn();
            continue;
        };
        copied.insert(of);
        if (solid - *solid_was).abs() > f32::EPSILON || changed.contains(&theirs.id()) {
            let made = materials.get(&theirs.0).map(|of| glass(of, solid));
            if let (Some(made), Some(mut ours)) = (made, materials.get_mut(&material.0)) {
                *ours = made;
            }
        }
    }
    *solid_was = solid;
    if !worn {
        return;
    }
    let mut count = 0;
    for (of, mesh, material, place, parent, skin, tag) in &hidden {
        if copied.contains(&of) {
            continue;
        }
        let Some(made) = materials.get(&material.0).map(|of| glass(of, solid)) else {
            continue;
        };
        let mut copy = commands.spawn((
            HelmetGlass(of),
            mesh.clone(),
            MeshMaterial3d(materials.add(made)),
            *place,
            NoFrustumCulling,
            ChildOf(parent.parent()),
        ));
        if let Some(skin) = skin {
            copy.insert(skin.clone());
        }
        if let Some(tag) = tag {
            copy.insert(tag.clone());
        }
        count += 1;
    }
    if count > 0 {
        info!(
            "vr: the suit's helmet drawn see-through round the eyes ({count} meshes, {solid:.2} solid)"
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::material::{AreaLight, Lighting};

    /// The suit's eyes stay at one place in a helmet however its bones turn,
    /// `suit_back` behind where they would be.
    #[test]
    fn the_eyes_keep_their_place_in_the_helmet() {
        let bone = Entity::from_raw_u32(3).expect("an entity");
        let suit = Suit {
            of: None,
            bones: vec![(bone, 1.0, Mat4::from_translation(Vec3::NEG_Z))],
            eyes: Vec3::new(0.0, 0.0, 1.7),
            ahead: Vec2::Y,
        };
        let settings = |back: f32| VrSettings {
            body_back: 0.05,
            suit_back: back,
            ..VrSettings::default()
        };
        // The game's space (up Z, ahead Y) in Bevy's (up Y, ahead -Z).
        let space = Affine3A::from_quat(crate::scene::game_to_bevy());
        let at = |lean: f32| {
            let turn = Affine3A::from_rotation_x(-lean.to_radians());
            move |_| Some(space * Affine3A::from_translation(Vec3::Z) * turn)
        };
        let front = Vec3::new(0.0, 0.2, 0.7);
        for lean in [0.0, 20.0, 45.0] {
            let world = at(lean);
            let eyes = suit.eyes(&settings(0.075), world).expect("a suit");
            let glass = world(bone).unwrap().transform_point3(front);
            assert!((glass.distance(eyes) - 0.225).abs() < 1e-4, "{lean}");
            assert!((suit.lean(world).unwrap() - lean).abs() < 0.1);
        }
        let further = suit.eyes(&settings(0.175), at(0.0)).unwrap();
        let nearer = suit.eyes(&settings(0.075), at(0.0)).unwrap();
        assert!((further - nearer).distance(Vec3::Z * 0.1) < 1e-4, "back");
        assert!(Suit::default().eyes(&settings(0.0), at(0.0)).is_none());
    }

    /// The copy is blended, as solid as asked, and the helmet's own
    /// material is left alone.
    #[test]
    fn the_copy_is_see_through() {
        let lighting = Lighting {
            self_illum: [0.0; 3],
            ambient: [1.0; 3],
            diffuse: [1.0; 3],
            alpha: 1.0,
            is_static: false,
            is_room: false,
            room_flat: false,
            fogged: true,
        };
        // A plain one, one with alpha, and a shiny one.
        for surface in [
            Surface::Opaque,
            Surface::OpaqueAlpha,
            Surface::OpaqueEnvMasked,
            Surface::Cutout,
        ] {
            let of = OdysseyMaterial::new(
                Vec4::ONE,
                None,
                None,
                None,
                surface,
                &lighting,
                &AreaLight::ambient([1.0; 3]),
            );
            let was = of.params.tint.w;
            let made = glass(&of, 0.3);
            assert_eq!(made.surface, Surface::Blend);
            assert!(was > 0.0 && (made.params.tint.w - was * 0.3).abs() < 1e-6);
            assert_eq!((of.surface, of.params.tint.w), (surface, was));
            // No flag of the old surface says how solid it is.
            let blend = OdysseyMaterial::new(
                Vec4::ONE,
                None,
                None,
                None,
                Surface::Blend,
                &lighting,
                &AreaLight::ambient([1.0; 3]),
            );
            assert_eq!(made.params.flags, blend.params.flags, "{surface:?}");
        }
    }

    /// A copy comes for a hidden mesh of a suit's only, and goes when the
    /// helmet is shown again.
    #[test]
    fn no_suit_no_copy() {
        assert!(!Suit::default().worn());
    }
}
