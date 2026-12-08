//! The debug drawing of 1:1 blaster blocking (`bolt_debug` in `vr.ini`):
//! each lightsaber held in a tracked hand, as the sim's last authority step
//! had it (`sim::vr_tuning::shown_blades`), with the space around it that
//! turns a bolt: the blade's own reach at the hilt, widening by its
//! holder's cone to the tip. Drawn as lines: rings at the hilt, the middle
//! and the tip, and lines between them. It lags the hand a little, as the
//! sim's step does. Each bolt a tracked blade turns is logged too ("vr:
//! bolt turned …"). Only the game that runs the world draws and logs them
//! (the host, or a game of one).

use bevy::asset::RenderAssetUsages;
use bevy::light::NotShadowCaster;
use bevy::mesh::PrimitiveTopology;
use bevy::prelude::*;

use super::settings::VrSettings;
use crate::scene::game_to_bevy;

/// The lines' colour: a pale blue, see-through.
const COLOUR: Color = Color::srgba(0.4, 0.85, 1.0, 0.55);
/// Points around each ring, and the rings along the blade.
const AROUND: usize = 12;
const RINGS: usize = 3;

/// The entity the lines are drawn with.
#[derive(Component)]
pub(super) struct ConeLines;

/// The lines of one blade's space (Bevy's space, metres): `muzzle` to
/// `tip`, `reach` wide at the muzzle, widening by `cone` degrees.
fn lines(muzzle: Vec3, tip: Vec3, reach: f32, cone: f32, out: &mut Vec<[f32; 3]>) {
    let axis = tip - muzzle;
    let length = axis.length();
    let Some(way) = axis.try_normalize() else {
        return;
    };
    let turn = Quat::from_rotation_arc(Vec3::Z, way);
    let widen = cone.clamp(0.0, 45.0).to_radians().tan() * length;
    let ring = |share: f32| -> Vec<Vec3> {
        let centre = muzzle + axis * share;
        let radius = reach + widen * share;
        (0..AROUND)
            .map(|n| {
                let angle = n as f32 / AROUND as f32 * std::f32::consts::TAU;
                centre + turn * Vec3::new(angle.cos(), angle.sin(), 0.0) * radius
            })
            .collect()
    };
    let rings: Vec<Vec<Vec3>> = (0..RINGS)
        .map(|n| ring(n as f32 / (RINGS - 1) as f32))
        .collect();
    for points in &rings {
        for n in 0..AROUND {
            out.push(points[n].to_array());
            out.push(points[(n + 1) % AROUND].to_array());
        }
    }
    for n in (0..AROUND).step_by(3) {
        out.push(rings[0][n].to_array());
        out.push(rings[RINGS - 1][n].to_array());
    }
}

/// Draws the blades' spaces while `bolt_debug` is on; takes the lines
/// away when it goes off.
pub(super) fn bolt_cones(
    mut commands: Commands,
    settings: Res<VrSettings>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    drawn: Query<(Entity, &Mesh3d), With<ConeLines>>,
) {
    if settings.bolt_debug < 0.5 {
        for (entity, _) in &drawn {
            commands.entity(entity).despawn();
        }
        return;
    }
    for turned in sim::vr_tuning::take_turned() {
        info!(
            "vr: bolt turned at {:?} (units), {} {:?}",
            turned.at.map(|v| v.round()),
            if turned.back {
                "back at its shooter,"
            } else {
                "away,"
            },
            turned.way.map(|v| (v * 100.0).round() / 100.0),
        );
    }
    let unit = asset_ja::UNIT;
    let to_bevy = |p: [f32; 3]| game_to_bevy() * (Vec3::from_array(p) * unit);
    let mut points = Vec::new();
    for blade in sim::vr_tuning::shown_blades() {
        lines(
            to_bevy(blade.muzzle),
            to_bevy(blade.tip),
            blade.reach * unit,
            blade.cone,
            &mut points,
        );
    }
    // A mesh of lines needs a line: one of no length, nowhere seen.
    if points.is_empty() {
        points = vec![[0.0; 3]; 2];
    }
    if let Some((_, mesh)) = drawn.iter().next()
        && let Some(mut mesh) = meshes.get_mut(&mesh.0)
    {
        mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, points);
        return;
    }
    let mesh = Mesh::new(PrimitiveTopology::LineList, RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, points);
    let material = StandardMaterial {
        base_color: COLOUR,
        unlit: true,
        alpha_mode: AlphaMode::Blend,
        fog_enabled: false,
        ..default()
    };
    commands.spawn((
        ConeLines,
        Mesh3d(meshes.add(mesh)),
        MeshMaterial3d(materials.add(material)),
        Transform::IDENTITY,
        NotShadowCaster,
        // Its bounds change each frame: never culled.
        bevy::camera::visibility::NoFrustumCulling,
        Name::new("vr: bolt blocking cones"),
    ));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_blade_with_no_cone_is_as_wide_at_the_tip_as_at_the_hilt() {
        let mut out = Vec::new();
        lines(Vec3::ZERO, Vec3::Y, 0.1, 0.0, &mut out);
        let far = |at: [f32; 3]| Vec3::new(at[0], 0.0, at[2]).length();
        assert!(out.iter().all(|at| (far(*at) - 0.1).abs() < 1e-4));
        let mut wide = Vec::new();
        lines(Vec3::ZERO, Vec3::Y, 0.1, 10.0, &mut wide);
        let tip = wide
            .iter()
            .filter(|at| (at[1] - 1.0).abs() < 1e-4)
            .map(|at| far(*at));
        let most = tip.fold(0.0, f32::max);
        assert!(
            (most - (0.1 + 10f32.to_radians().tan())).abs() < 1e-3,
            "{most}"
        );
    }
}
