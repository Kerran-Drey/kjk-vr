//! The forearm HUD on the drawn body's left forearm (`vr::Mount::LeftWrist`):
//! your vitality and Force bars lie on its sleeve, as the Commlink's buttons
//! do, and keep their place there however the arm is held. Without that arm
//! they hang behind the controller (`vr_view::mounts`).

use bevy::prelude::*;

use super::body::{ByBody, WRIST_M};
use super::forearm::{Forearm, Limbs};
use super::settings::VrSettings;

/// How wide the two bars are together, as a share of their length.
const WIDE: f32 = 0.4;

/// The bars' place on `forearm`, in its bone's space: their middle, their
/// top (+Y) towards the hand, their face (+Z) out.
fn on_forearm(forearm: &Forearm, settings: &VrSettings) -> Transform {
    // As far from the wrist on a forearm drawn longer or shorter.
    let back = settings.wrist_back - WRIST_M - forearm.long * (settings.forearm_length - 1.0);
    let long = settings.vitals_length;
    let tilt = settings.wrist_tilt.to_radians();
    // Tipped, their lower end still clears the sleeve.
    let lift = settings.vitals_lift + tilt.sin().abs() * long / 2.0;
    let size = Vec2::new(long, long * WIDE);
    forearm.lay(back, settings.vitals_roll.to_radians(), size, lift)
        * Transform::from_rotation(
            // `Forearm::lay` has the hand to its +X.
            Quat::from_rotation_z(-std::f32::consts::FRAC_PI_2)
                * Quat::from_rotation_x(tilt)
                * Quat::from_rotation_z(settings.vitals_turn.to_radians()),
        )
}

/// Hangs the bars from the drawn forearm's bone, after the panel's own places
/// were set (`vr_view::feed_panel`).
pub(super) fn vitals_on_arm(
    settings: Res<VrSettings>,
    held: Option<Res<crate::play_view::OwnHeld>>,
    arms: Res<super::body::BodyArms>,
    scene: Option<Res<crate::scene::SceneContent>>,
    mut limbs: Local<ByBody<Option<Limbs>>>,
    mut panel: ResMut<vr::VrPanel>,
) {
    let kotor = held.as_ref().and_then(|held| held.kotor.as_ref());
    let found = kotor.filter(|_| arms.shown).and_then(|(model, nodes)| {
        let ir = &scene.as_ref()?.0.models.get(*model)?.ir;
        let limbs = limbs.of(*model, nodes, || Limbs::of(ir))?.as_ref()?;
        let node = *nodes.get(limbs.forearm.node)?;
        Some((node, on_forearm(&limbs.forearm, &settings)))
    });
    // The first of `vr::Mount::HUNG`.
    panel.bones[0] = found.map(|(node, _)| node);
    if let Some((_, place)) = found {
        panel.mounts[0] = place;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bars_lie_on_the_sleeve_their_top_to_the_hand() {
        let arm = super::super::forearm::tests::tapered();
        let settings = VrSettings {
            wrist_back: 0.2,
            vitals_length: 0.08,
            vitals_lift: 0.004,
            wrist_tilt: 0.0,
            forearm_length: 1.0,
            ..VrSettings::default()
        };
        for vitals_roll in [0.0f32, 90.0] {
            let place = on_forearm(
                &arm,
                &VrSettings {
                    vitals_roll,
                    ..settings
                },
            );
            assert!((place.rotation * Vec3::Y).x > 0.95, "{place:?}");
            let out = place.rotation * Vec3::Z;
            let from = place.translation.with_x(0.0);
            assert!(out.dot(from.normalize()) > 0.9, "{place:?}");
            assert!((0.035..0.07).contains(&from.length()), "{place:?}");
        }
        // Tipped to the elbow: further out, its lower end clear.
        let tipped = on_forearm(
            &arm,
            &VrSettings {
                vitals_roll: 0.0,
                wrist_tilt: 30.0,
                ..settings
            },
        );
        assert!((tipped.rotation * Vec3::Z).x < -0.2, "to the elbow");
    }
}
