//! A thin beam from the right controller along its aim (`RightAim`), seen
//! by the eyes alone, shown while the game asks (`VrLaser::shown`: a menu
//! to point at), up to where it meets the panel (`VrPointer`).

use bevy::camera::visibility::RenderLayers;
use bevy::prelude::*;

use crate::controls::{RightAim, Tracked};
use crate::panel::PANEL_LAYER;

/// How long the beam is, and how thick (metres).
const LENGTH: f32 = 6.0;
const THICK: f32 = 0.003;

/// Whether the beam shows, set by the game.
#[derive(Resource, Debug, Clone, Copy, Default)]
pub struct VrLaser {
    pub shown: bool,
}

/// The beam, a child of the right aim.
#[derive(Component)]
struct Beam;

pub(crate) struct LaserPlugin;

impl Plugin for LaserPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<VrLaser>()
            .add_systems(Update, (make, show).chain());
    }
}

fn make(
    mut commands: Commands,
    aims: Query<Entity, Added<RightAim>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    for aim in &aims {
        commands.spawn((
            Mesh3d(meshes.add(Cuboid::new(THICK, THICK, LENGTH))),
            MeshMaterial3d(materials.add(StandardMaterial {
                base_color: Color::linear_rgba(1.0, 0.1, 0.05, 0.6),
                unlit: true,
                alpha_mode: AlphaMode::Blend,
                ..default()
            })),
            // Along the aim's forward (-Z), starting at the controller.
            Transform::from_xyz(0.0, 0.0, -LENGTH / 2.0),
            RenderLayers::layer(PANEL_LAYER),
            Visibility::Hidden,
            Beam,
            ChildOf(aim),
        ));
    }
}

fn show(
    wanted: Res<VrLaser>,
    pointer: Res<crate::panel::VrPointer>,
    aims: Query<&Tracked, With<RightAim>>,
    mut beams: Query<(&mut Visibility, &mut Transform), With<Beam>>,
) {
    let tracked = aims.iter().any(|tracked| tracked.0);
    let shown = if wanted.shown && tracked {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    };
    // Up to where it meets the panel, else its whole length.
    let length = pointer.distance.unwrap_or(LENGTH).min(LENGTH);
    for (mut beam, mut place) in &mut beams {
        beam.set_if_neq(shown);
        let wanted = Transform::from_xyz(0.0, 0.0, -length / 2.0).with_scale(Vec3::new(
            1.0,
            1.0,
            length / LENGTH,
        ));
        if *place != wanted {
            *place = wanted;
        }
    }
}
