//! The main material's answers to what the views ask of a material
//! (`view_material::ViewMaterial`).

use bevy::prelude::*;

use crate::material::OdysseyMaterial;
use kjk_game::lights::{AreaLight, Lighting};
use kjk_game::surface::Surface;
use kjk_game::view_material::ViewMaterial;

impl ViewMaterial for OdysseyMaterial {
    fn overlay(tint: Vec4, texture: Option<Handle<Image>>) -> Self {
        let mut material = OdysseyMaterial::new(
            tint,
            texture,
            None,
            None,
            Surface::Blend,
            &Lighting {
                self_illum: [0.0; 3],
                ambient: [1.0; 3],
                diffuse: [1.0; 3],
                alpha: 1.0,
                is_static: false,
                is_room: true,
                room_flat: false,
                fogged: false,
            },
            &AreaLight::ambient([1.0; 3]),
        );
        material.set_on_top();
        material
    }

    fn tint(&self) -> Vec4 {
        self.params.tint
    }

    fn set_tint(&mut self, tint: Vec4) {
        self.params.tint = tint;
    }

    fn fadeable(&self) -> Self {
        // A lasting copy, so it takes the material's own look, also while
        // a creature made in play is drawn with a substitute (`substitute`).
        let mut faded = self.own_look();
        if faded.surface.is_opaque() {
            faded.surface = Surface::Blend;
        }
        faded
    }
}

/// The main material as the headset draws it (the VR fork's
/// `vr_view::VrMaterial`).
#[cfg(feature = "vr")]
impl kjk_game::vr_view::VrMaterial for OdysseyMaterial {
    /// All of its old surface's flags go: a shiny one's (an env map masked
    /// by its texture's alpha, `OpaqueEnvMasked`) says its alpha is 1
    /// whatever its tint's is.
    fn glass(&self, solid: f32) -> Self {
        let mut glass = self.clone().as_surface(Surface::Blend);
        glass.params.tint.w *= solid.clamp(0.0, 1.0);
        glass
    }
}

#[cfg(all(test, feature = "vr"))]
mod vr_tests {
    use super::*;
    use kjk_game::vr_view::VrMaterial;

    /// The helmet's copy is blended, as solid as asked, and the helmet's
    /// own material is left alone.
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
            let made = of.glass(0.3);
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
}
