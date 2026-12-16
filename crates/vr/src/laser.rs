//! Thin beams from the controllers along their aim (`RightAim`,
//! `LeftAim`), seen by the eyes alone, shown while the game asks: a menu to
//! point at (`VrLaser::shown`, the right hand's pointer), up to where it
//! meets the panel (`VrPointer`), drawn over everything as the panel is
//! (so the panel, drawn so, does not hide it) in the game's own colour
//! (`VrLaser::tint`); or a gun to aim in either hand (`VrLaser::aims`), from
//! its muzzle along its barrel, their whole length, hidden by what stands
//! in their way.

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
    /// The pointer's colour, as the eyes draw it (gamma-encoded values, as
    /// the screens' images hold theirs): the game's own screens' colour.
    pub tint: Option<[f32; 3]>,
    /// The right beam goes its whole length, through the panel: it points
    /// past the HUD into the world.
    pub through: bool,
}

/// The pointer's colour without a game's.
const POINTER: [f32; 3] = [1.0, 0.1, 0.05];
/// How much nearer than it is the pointer counts in the transparent
/// pass's back-to-front order (metres): the panel's pieces, no nearer
/// than it is, are all drawn before it in either eye, so none covers it.
const POINTER_FIRST: f32 = 1000.0;
/// How much of what is behind the beams shows through them.
const BEAM_ALPHA: f32 = 0.6;
const POINTER_ALPHA: f32 = 0.8;

/// A gun's beam, a child of a hand's aim: 0 the right's, 1 the left's.
#[derive(Component)]
struct Beam(usize);

/// The right hand's pointer at the panel, a child of its aim.
#[derive(Component)]
struct Pointer(Handle<crate::panel::PanelMaterial>);

pub(crate) struct LaserPlugin;

impl Plugin for LaserPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<VrLaser>()
            .add_systems(Update, (make, show).chain().after(crate::panel::steady));
    }
}

#[allow(clippy::type_complexity)]
fn make(
    mut commands: Commands,
    aims: Query<(Entity, Has<LeftAim>), Or<(Added<RightAim>, Added<LeftAim>)>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut over: ResMut<Assets<crate::panel::PanelMaterial>>,
) {
    for (aim, left) in &aims {
        let mesh = meshes.add(Cuboid::new(THICK, THICK, LENGTH));
        if !left {
            let material = over.add(crate::panel::on_top(StandardMaterial {
                depth_bias: POINTER_FIRST,
                ..beam_material(POINTER, POINTER_ALPHA)
            }));
            commands.spawn((
                Mesh3d(mesh.clone()),
                MeshMaterial3d(material.clone()),
                Transform::from_xyz(0.0, 0.0, -LENGTH / 2.0),
                RenderLayers::layer(PANEL_LAYER),
                Visibility::Hidden,
                Pointer(material),
                ChildOf(aim),
            ));
        }
        commands.spawn((
            Mesh3d(mesh),
            MeshMaterial3d(materials.add(beam_material(POINTER, BEAM_ALPHA))),
            // Along the aim's forward (-Z), starting at the controller.
            Transform::from_xyz(0.0, 0.0, -LENGTH / 2.0),
            RenderLayers::layer(PANEL_LAYER),
            Visibility::Hidden,
            Beam(usize::from(left)),
            ChildOf(aim),
        ));
    }
}

/// A beam's look: `colour` (as the eyes draw it), `alpha` of it over what
/// is behind.
fn beam_material(colour: [f32; 3], alpha: f32) -> StandardMaterial {
    StandardMaterial {
        base_color: Color::linear_rgba(colour[0], colour[1], colour[2], alpha),
        unlit: true,
        alpha_mode: AlphaMode::Blend,
        ..default()
    }
}

/// A beam's place along its aim: from `from`, `length` long.
fn along(from: Transform, length: f32) -> Transform {
    from * Transform::from_xyz(0.0, 0.0, -length / 2.0).with_scale(Vec3::new(
        1.0,
        1.0,
        length / LENGTH,
    ))
}

#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn show(
    wanted: Res<VrLaser>,
    pointer: Res<crate::panel::VrPointer>,
    aims: Query<(&Tracked, Has<LeftAim>), Or<(With<RightAim>, With<LeftAim>)>>,
    mut beams: Query<(&Beam, &mut Visibility, &mut Transform), Without<Pointer>>,
    mut pointers: Query<(&Pointer, &mut Visibility, &mut Transform), Without<Beam>>,
    mut over: ResMut<Assets<crate::panel::PanelMaterial>>,
    mut tint: Local<Option<[f32; 3]>>,
    tuning: Res<crate::VrTuning>,
    steady: Res<crate::panel::Steady>,
) {
    let mut tracked = [false; 2];
    for (found, left) in &aims {
        tracked[usize::from(left)] |= found.0;
    }
    // The pointer, up to where it meets the panel, in the game's colour.
    let colour = wanted.tint.unwrap_or(POINTER);
    for (ours, mut visibility, mut place) in &mut pointers {
        let shown = if wanted.shown && tracked[0] {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        visibility.set_if_neq(shown);
        // The meeting's distance is the world's; the beam hangs in the
        // play space, drawn at 1 / `world_scale`.
        let reach = pointer
            .distance
            .filter(|_| !wanted.through)
            .map_or(LENGTH, |distance| distance * tuning.world_scale.max(0.1));
        // Along the steadied aim (`panel::Steady`), as the pointer meets.
        let turn = steady.local.map_or(Quat::IDENTITY, |local| {
            Quat::from_rotation_arc(Vec3::NEG_Z, local)
        });
        let now = along(Transform::from_rotation(turn), reach.min(LENGTH));
        if *place != now {
            *place = now;
        }
        if *tint != Some(colour)
            && let Some(mut material) = over.get_mut(&ours.0)
        {
            material.base.base_color =
                Color::linear_rgba(colour[0], colour[1], colour[2], POINTER_ALPHA);
            *tint = Some(colour);
        }
    }
    for (beam, mut visibility, mut place) in &mut beams {
        let hand = beam.0;
        let pointing = hand == 0 && wanted.shown;
        // Along a gun, its whole length (not while the pointer shows).
        let along_gun = match (pointing, wanted.aims[hand]) {
            (false, Some(from)) => Some((from, LENGTH)),
            _ => None,
        };
        let shown = if along_gun.is_some() && tracked[hand] {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        visibility.set_if_neq(shown);
        let (from, length) = along_gun.unwrap_or((Transform::IDENTITY, LENGTH));
        let now = along(from, length);
        if *place != now {
            *place = now;
        }
    }
}
