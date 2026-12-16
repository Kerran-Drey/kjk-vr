//! The suit's helmet seen from within (`suit_helmet`): in one of K1's two
//! suits (`first_person::is_suit`) the helmet is kept from the player's
//! eyes whole, as any head is. A see-through copy of it is drawn in its
//! place here, for the look of being inside it. The hidden one stays as it
//! is: it casts the shadow, and other players see it solid, drawn by their
//! own game. The copy hangs where the helmet hangs, on the same bones, so
//! it goes with the suit's chest and the head turns about inside it.

use std::collections::HashSet;

use bevy::camera::visibility::NoFrustumCulling;
use bevy::mesh::MeshTag;
use bevy::mesh::skinning::SkinnedMesh;
use bevy::prelude::*;

use super::VrSettings;
use crate::first_person::{HelmetGlass, UnseenMesh};
use crate::material::OdysseyMaterial;
use crate::play_view::OwnHeld;

/// `material` as see-through as asked: `solid` of it is left.
fn glass(material: &OdysseyMaterial, solid: f32) -> OdysseyMaterial {
    let mut glass = crate::going_view::blended(material);
    glass.params.tint.w *= solid.clamp(0.0, 1.0);
    glass
}

/// Whether the player looks out of a suit.
pub(super) fn suited(held: Option<&OwnHeld>, scene: Option<&crate::scene::SceneContent>) -> bool {
    held.and_then(|held| held.kotor.as_ref())
        .and_then(|(model, _)| scene?.0.models.get(*model))
        .is_some_and(|placed| crate::first_person::is_suit(&placed.ir))
}

/// Keeps a see-through copy of each mesh of the helmet the suit's wearer
/// does not see, while `suit_helmet` is over 0; the copies follow the
/// setting and their helmet's material as either changes.
#[allow(clippy::type_complexity)]
pub(super) fn helmet_glass(
    (settings, held, scene): (
        Res<VrSettings>,
        Option<Res<OwnHeld>>,
        Option<Res<crate::scene::SceneContent>>,
    ),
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
    let worn = solid > 0.0 && suited(held.as_deref(), scene.as_deref());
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
    use crate::material::{AreaLight, Lighting, Surface};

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
        let of = OdysseyMaterial::new(
            Vec4::ONE,
            None,
            None,
            None,
            Surface::Opaque,
            &lighting,
            &AreaLight::ambient([1.0; 3]),
        );
        let was = of.params.tint.w;
        let made = glass(&of, 0.3);
        assert_eq!(made.surface, Surface::Blend);
        assert!((made.params.tint.w - was * 0.3).abs() < 1e-6);
        assert_eq!((of.surface, of.params.tint.w), (Surface::Opaque, was));
        assert!(was > 0.0);
    }

    /// A copy comes for a hidden mesh of a suit's only, and goes when the
    /// helmet is shown again.
    #[test]
    fn no_suit_no_copy() {
        assert!(!suited(None, None));
        assert!(!suited(Some(&OwnHeld::default()), None));
    }
}
