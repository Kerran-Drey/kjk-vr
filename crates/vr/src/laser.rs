//! Thin beams from the controllers along their aim (`RightAim`,
//! `LeftAim`), seen by the eyes alone, shown while the game asks: a menu to
//! point at (`VrLaser::shown`, the right beam), up to where it meets the
//! panel (`VrPointer`); or a gun to aim in either hand (`VrLaser::aims`),
//! from its muzzle along its barrel, their whole length.

use bevy::camera::visibility::RenderLayers;
use bevy::prelude::*;

use crate::controls::{LeftAim, RightAim, Tracked};
use crate::panel::PANEL_LAYER;

/// How long a beam is, and how thick (metres).
const LENGTH: f32 = 6.0;
const THICK: f32 = 0.003;

/// Whether the beams show, set by the game.
#[derive(Resource, Debug, Clone, Copy, Default)]
pub struct VrLaser {
    /// The right beam points at the menu panel.
    pub shown: bool,
    /// Each hand's gun (right, left): its muzzle and barrel (-Z) in that
    /// hand's aim space, while a beam shows along it; `shown` wins for the
    /// right.
    pub aims: [Option<Transform>; 2],
}

/// A beam, a child of a hand's aim: 0 the right's, 1 the left's.
#[derive(Component)]
struct Beam(usize);

pub(crate) struct LaserPlugin;

impl Plugin for LaserPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<VrLaser>()
            .add_systems(Update, (make, show).chain());
    }
}

#[allow(clippy::type_complexity)]
fn make(
    mut commands: Commands,
    aims: Query<(Entity, Has<LeftAim>), Or<(Added<RightAim>, Added<LeftAim>)>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    for (aim, left) in &aims {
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
            Beam(usize::from(left)),
            ChildOf(aim),
        ));
    }
}

#[allow(clippy::type_complexity)]
fn show(
    wanted: Res<VrLaser>,
    pointer: Res<crate::panel::VrPointer>,
    aims: Query<(&Tracked, Has<LeftAim>), Or<(With<RightAim>, With<LeftAim>)>>,
    mut beams: Query<(&Beam, &mut Visibility, &mut Transform)>,
) {
    let mut tracked = [false; 2];
    for (found, left) in &aims {
        tracked[usize::from(left)] |= found.0;
    }
    for (beam, mut visibility, mut place) in &mut beams {
        let hand = beam.0;
        let pointing = hand == 0 && wanted.shown;
        // Pointing, up to where it meets the panel; along a gun, its whole
        // length.
        let along = match (pointing, wanted.aims[hand]) {
            (true, _) => Some((
                Transform::IDENTITY,
                pointer.distance.unwrap_or(LENGTH).min(LENGTH),
            )),
            (false, Some(from)) => Some((from, LENGTH)),
            (false, None) => None,
        };
        let shown = if along.is_some() && tracked[hand] {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        visibility.set_if_neq(shown);
        let (from, length) = along.unwrap_or((Transform::IDENTITY, LENGTH));
        let now = from
            * Transform::from_xyz(0.0, 0.0, -length / 2.0).with_scale(Vec3::new(
                1.0,
                1.0,
                length / LENGTH,
            ));
        if *place != now {
            *place = now;
        }
    }
}
