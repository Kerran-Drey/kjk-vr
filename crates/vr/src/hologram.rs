//! See-through pictures in one colour that hang from the left forearm
//! (`VrHolograms`): on it, turning with it (`HoloAt::Arm`), or over it,
//! following only its place and always facing the head (`HoloAt::Above`).
//!
//! An image gives only the shape, in its alpha (its colour white); the
//! quad's own colour tints it. Drawn as the panel's pieces are
//! (`panel::on_top_or_tested`), by the headset's eyes alone.

use bevy::camera::visibility::RenderLayers;
use bevy::prelude::*;
use bevy::render::render_resource::Face;
use bevy_mod_xr::session::XrTrackingRoot;

use crate::panel::{PANEL_LAYER, PANEL_TESTED_LAYER, PanelMaterial, on_top_or_tested};
use crate::{LeftAim, XrCamera};

/// What a hologram hangs from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum HoloAt {
    /// The forearm (`VrHolograms::arm`).
    #[default]
    Arm,
    /// Over the forearm, upright and facing the head.
    Above,
}

/// One quad: `place` and `size` in metres where it hangs, its face to +Z.
#[derive(Debug, Clone, PartialEq)]
pub struct Holo {
    pub image: Handle<Image>,
    pub color: LinearRgba,
    pub at: HoloAt,
    pub place: Transform,
    pub size: Vec2,
}

/// The holograms shown, back to front; the game writes them each frame.
#[derive(Resource, Debug, Clone, Default)]
pub struct VrHolograms {
    pub quads: Vec<Holo>,
    /// The forearm's place under the left controller's aim pose.
    pub arm: Transform,
    /// How far over the forearm's place (metres, straight up) the middle
    /// of what hangs `Above` is.
    pub above: f32,
    /// Hidden behind what stands nearer (`Piece::tested`).
    pub tested: bool,
}

/// How fast what hangs over the arm follows it (a share a second, as
/// `1 - exp(-FOLLOWS * dt)`): a hand's tremble is smoothed away.
const FOLLOWS: f32 = 22.0;
/// Farther than this (metres) from where it should be, it is put there.
const JUMP_M: f32 = 0.4;

pub(crate) struct HologramPlugin;

impl Plugin for HologramPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<VrHolograms>().add_systems(
            PostUpdate,
            show.before(TransformSystems::Propagate)
                .before(crate::FollowAnchor),
        );
    }
}

struct Drawn {
    entity: Entity,
    material: Handle<PanelMaterial>,
    holo: Holo,
}

#[derive(Default)]
struct Shown {
    /// The anchors on the arm and over it.
    anchors: Option<[Entity; 2]>,
    quads: Vec<Drawn>,
    tested: bool,
    over: Option<Vec3>,
}

/// The way a picture at `from` faces to look at `eyes`, upright.
pub fn facing(from: Vec3, eyes: Vec3) -> Quat {
    let to = eyes - from;
    if to.length_squared() < 1e-6 {
        return Quat::IDENTITY;
    }
    // Its face is +Z, the way it looks is -Z.
    let up = if to.normalize().y.abs() > 0.99 {
        Vec3::NEG_Z
    } else {
        Vec3::Y
    };
    Transform::from_translation(from)
        .looking_at(from - to, up)
        .rotation
}

fn material(holo: &Holo, n: usize, tested: bool) -> PanelMaterial {
    on_top_or_tested(
        StandardMaterial {
            base_color: holo.color.into(),
            base_color_texture: Some(holo.image.clone()),
            unlit: true,
            alpha_mode: AlphaMode::Blend,
            // Only its face shows: from behind it is on the arm's far side.
            cull_mode: Some(Face::Back),
            // Those in one plane sort in their order.
            depth_bias: n as f32 * 0.02,
            ..default()
        },
        tested,
    )
}

fn placed(holo: &Holo) -> Transform {
    holo.place
        .with_scale(holo.place.scale * holo.size.extend(1.0))
}

#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn show(
    mut commands: Commands,
    wanted: Res<VrHolograms>,
    arms: Query<(Entity, &Transform), (With<LeftAim>, Without<XrCamera>)>,
    roots: Query<Entity, With<XrTrackingRoot>>,
    eyes: Query<&Transform, With<XrCamera>>,
    alive: Query<Entity>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<PanelMaterial>>,
    time: Res<Time>,
    mut mesh: Local<Option<Handle<Mesh>>>,
    mut shown: Local<Shown>,
) {
    let shown = &mut *shown;
    let (Ok((arm, arm_at)), Ok(root)) = (arms.single(), roots.single()) else {
        return;
    };
    // The anchors, made once, and again after a session ended with them.
    let anchors = match shown.anchors {
        Some(anchors) if anchors.iter().all(|anchor| alive.contains(*anchor)) => anchors,
        old => {
            for entity in old.into_iter().flatten().filter(|at| alive.contains(*at)) {
                commands.entity(entity).despawn();
            }
            shown.quads.clear();
            if wanted.quads.is_empty() {
                shown.anchors = None;
                return;
            }
            let mut anchor = |parent| {
                commands
                    .spawn((Transform::default(), Visibility::Inherited, ChildOf(parent)))
                    .id()
            };
            let made = [anchor(arm), anchor(root)];
            shown.anchors = Some(made);
            made
        }
    };
    // Where they are now.
    commands.entity(anchors[0]).insert(wanted.arm);
    let count = eyes.iter().count();
    if count > 0 {
        let head = eyes.iter().map(|eye| eye.translation).sum::<Vec3>() / count as f32;
        let middle = arm_at.transform_point(wanted.arm.translation) + Vec3::Y * wanted.above;
        let any = wanted.quads.iter().any(|holo| holo.at == HoloAt::Above);
        let at = match shown
            .over
            .filter(|was| any && was.distance(middle) < JUMP_M)
        {
            Some(was) => was.lerp(middle, 1.0 - (-FOLLOWS * time.delta_secs()).exp()),
            None => middle,
        };
        shown.over = any.then_some(at);
        commands
            .entity(anchors[1])
            .insert(Transform::from_translation(at).with_rotation(facing(at, head)));
    }
    if shown.tested != wanted.tested {
        shown.tested = wanted.tested;
        for quad in shown.quads.drain(..) {
            commands.entity(quad.entity).despawn();
        }
    }
    for quad in shown
        .quads
        .drain(wanted.quads.len().min(shown.quads.len())..)
    {
        commands.entity(quad.entity).despawn();
    }
    let anchor = |at: HoloAt| anchors[usize::from(at == HoloAt::Above)];
    let mesh = mesh.get_or_insert_with(|| meshes.add(Rectangle::new(1.0, 1.0)));
    for (n, holo) in wanted.quads.iter().enumerate() {
        let Some(quad) = shown.quads.get_mut(n) else {
            let material = materials.add(material(holo, n, wanted.tested));
            let entity = commands
                .spawn((
                    Mesh3d(mesh.clone()),
                    MeshMaterial3d(material.clone()),
                    placed(holo),
                    RenderLayers::layer(if wanted.tested {
                        PANEL_TESTED_LAYER
                    } else {
                        PANEL_LAYER
                    }),
                    ChildOf(anchor(holo.at)),
                ))
                .id();
            shown.quads.push(Drawn {
                entity,
                material,
                holo: holo.clone(),
            });
            continue;
        };
        if quad.holo == *holo {
            continue;
        }
        if quad.holo.at != holo.at {
            commands
                .entity(quad.entity)
                .insert(ChildOf(anchor(holo.at)));
        }
        if (quad.holo.color != holo.color || quad.holo.image != holo.image)
            && let Some(mut material) = materials.get_mut(&quad.material)
        {
            material.base.base_color = holo.color.into();
            material.base.base_color_texture = Some(holo.image.clone());
        }
        commands.entity(quad.entity).insert(placed(holo));
        quad.holo = holo.clone();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_over_the_arm_faces_the_eyes_and_stands_upright() {
        for eyes in [
            Vec3::new(0.0, 1.7, 0.0),
            Vec3::new(0.4, 1.5, 0.3),
            Vec3::new(-0.3, 1.2, -0.9),
        ] {
            let at = Vec3::new(0.0, 1.3, -0.4);
            let turn = facing(at, eyes);
            let to = (eyes - at).normalize();
            assert!((turn * Vec3::Z).distance(to) < 1e-4, "{eyes}");
            assert!((turn * Vec3::X).y.abs() < 1e-4, "level across");
            assert!((turn * Vec3::Y).y > 0.0, "its top up");
        }
        // Straight under the eyes, still a turn.
        assert!(facing(Vec3::ZERO, Vec3::Y).is_finite());
    }

    #[test]
    fn the_quads_are_made_moved_and_let_go() {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default()))
            .init_asset::<Mesh>()
            .init_asset::<PanelMaterial>()
            .init_asset::<Image>()
            .add_plugins(HologramPlugin);
        app.world_mut()
            .spawn((XrTrackingRoot, Transform::default()));
        app.world_mut()
            .spawn((XrCamera(0), Transform::from_xyz(0.0, 1.7, 0.0)));
        app.world_mut()
            .spawn((LeftAim, Transform::from_xyz(0.0, 1.2, -0.3)));
        let holo = |at| Holo {
            image: Handle::default(),
            color: LinearRgba::BLUE,
            at,
            place: Transform::default(),
            size: Vec2::splat(0.1),
        };
        let quads = |app: &mut App| {
            let mut query = app.world_mut().query::<&Mesh3d>();
            query.iter(app.world()).count()
        };
        app.update();
        assert_eq!(quads(&mut app), 0);
        app.world_mut().resource_mut::<VrHolograms>().quads =
            vec![holo(HoloAt::Arm), holo(HoloAt::Above)];
        app.update();
        app.update();
        assert_eq!(quads(&mut app), 2);
        app.world_mut().resource_mut::<VrHolograms>().quads.pop();
        app.update();
        assert_eq!(quads(&mut app), 1);
        // The controller gone with its session and back: made anew.
        let arm = app
            .world_mut()
            .query_filtered::<Entity, With<LeftAim>>()
            .single(app.world())
            .unwrap();
        app.world_mut().entity_mut(arm).despawn();
        app.update();
        app.world_mut()
            .spawn((LeftAim, Transform::from_xyz(0.0, 1.2, -0.3)));
        app.update();
        app.update();
        assert_eq!(quads(&mut app), 1);
    }
}
