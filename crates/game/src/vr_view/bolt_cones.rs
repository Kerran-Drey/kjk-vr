//! The debug drawing of 1:1 blaster blocking (`bolt_debug` in `vr.ini`):
//! each lightsaber blade held in a tracked hand, as the sim's last
//! authority step had it (`sim::vr_tuning::shown_blades`), with the space
//! around it that turns a bolt: a flat paddle across the blade, facing
//! where its holder looks, `bolt_width` (grown by Jedi Defense) either side
//! and `bolt_below` on past the hilt. Drawn as lines: the paddle's edge,
//! the blade's own width inside it, and rungs across. It lags the hand a
//! little, as the sim's step does. Each bolt a tracked blade turns is
//! logged too ("vr: bolt turned ..."). Only the game that runs the world
//! draws and logs them (the host, or a game of one).

use bevy::asset::RenderAssetUsages;
use bevy::light::NotShadowCaster;
use bevy::mesh::PrimitiveTopology;
use bevy::prelude::*;

use super::settings::VrSettings;
use crate::scene::game_to_bevy;

/// The lines' colour: a pale blue, see-through.
const COLOUR: Color = Color::srgba(0.4, 0.85, 1.0, 0.55);
/// Rungs across the paddle, between its ends.
const RUNGS: usize = 4;

/// The entity the lines are drawn with.
#[derive(Component)]
pub(super) struct ConeLines;

/// The lines of one blade's space (Bevy's space, metres): `muzzle` to
/// `tip`, `reach` either side along `side` for the blade itself and
/// `width` more for its space, which reaches `below` on past the muzzle.
fn lines(
    (muzzle, tip, side): (Vec3, Vec3, Vec3),
    (reach, width, below): (f32, f32, f32),
    out: &mut Vec<[f32; 3]>,
) {
    let Some(way) = (tip - muzzle).try_normalize() else {
        return;
    };
    let Some(side) = side.try_normalize() else {
        return;
    };
    let mut line = |a: Vec3, b: Vec3| {
        out.push(a.to_array());
        out.push(b.to_array());
    };
    let start = muzzle - way * below;
    let outer = reach + width;
    let corners = [
        start - side * outer,
        start + side * outer,
        tip + side * outer,
        tip - side * outer,
    ];
    for n in 0..4 {
        line(corners[n], corners[(n + 1) % 4]);
    }
    // The blade's own width.
    line(muzzle - side * reach, tip - side * reach);
    line(muzzle + side * reach, tip + side * reach);
    for n in 1..RUNGS {
        let at = start.lerp(tip, n as f32 / RUNGS as f32);
        line(at - side * outer, at + side * outer);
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
        let side = game_to_bevy() * Vec3::from_array(blade.side);
        lines(
            (to_bevy(blade.muzzle), to_bevy(blade.tip), side),
            (blade.reach * unit, blade.width * unit, blade.below * unit),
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
    fn the_paddle_spreads_across_the_blade_and_below_the_hilt() {
        let mut out = Vec::new();
        lines((Vec3::ZERO, Vec3::Y, Vec3::X), (0.02, 0.3, 0.2), &mut out);
        let most_x = out.iter().map(|at| at[0].abs()).fold(0.0, f32::max);
        let lowest = out.iter().map(|at| at[1]).fold(f32::MAX, f32::min);
        let highest = out.iter().map(|at| at[1]).fold(f32::MIN, f32::max);
        assert!((most_x - 0.32).abs() < 1e-4, "{most_x}");
        assert!((lowest + 0.2).abs() < 1e-4, "{lowest}");
        assert!((highest - 1.0).abs() < 1e-4, "{highest}");
        assert!(out.iter().all(|at| at[2].abs() < 1e-5), "flat");
    }
}
