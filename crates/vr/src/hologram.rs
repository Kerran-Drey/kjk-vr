//! See-through pictures in one colour that hang from the left forearm
//! (`VrHolograms`): on it, turning with it (`HoloAt::Arm`), or over it,
//! following only its place and always facing the head (`HoloAt::Above`);
//! and the light that carries what is over it up from the arm (`Beam`).
//!
//! The forearm is the drawn body's bone where the game names one
//! (`ArmPlace::node`), else the left controller's aim pose.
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
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum HoloAt {
    /// The forearm (`VrHolograms::arm`).
    #[default]
    Arm,
    /// Over the forearm, upright and facing the head.
    Above,
    /// Anywhere else, always facing the head.
    Near(Near),
    /// Flat on a part of the drawn body, going with it.
    On(On),
}

/// A place on a bone `node`: `place` in its space (its scale left out but for
/// the place), the face out (+Z). What lies there tips from it towards the
/// head by no more than `tips` (radians), its top to the head's.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct On {
    pub node: Entity,
    pub place: Transform,
    pub tips: f32,
}

/// A place that goes with something, for what hangs there facing the head:
/// `at` (metres) in the space of a bone or a controller's pose `node` (its
/// scale left out but for the place), or without one in the play space.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Near {
    pub node: Option<Entity>,
    pub at: Vec3,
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

/// Where the forearm is: `place` under the bone `node` (its scale left
/// out), or without one under the left controller's aim pose.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ArmPlace {
    pub node: Option<Entity>,
    pub place: Transform,
}

/// Light fanning out from a point on the arm to the middle of the picture
/// over it, as a projector's.
#[derive(Debug, Clone, PartialEq)]
pub struct Beam {
    /// Its strength across (repeating) and along it (from the point, v 0,
    /// to the picture), in the alpha.
    pub image: Handle<Image>,
    pub color: LinearRgba,
    /// The point (the arm's space), and the picture's width (metres).
    pub from: Vec3,
    pub width: f32,
}

/// The holograms shown, back to front; the game writes them each frame.
#[derive(Resource, Debug, Clone, Default)]
pub struct VrHolograms {
    pub quads: Vec<Holo>,
    pub arm: ArmPlace,
    pub beam: Option<Beam>,
    /// How far over the forearm's place (metres, straight up) the middle
    /// of what hangs `Above` is.
    pub above: f32,
    /// Hidden behind what stands nearer (`Piece::tested`).
    pub tested: bool,
    /// What the belt shows, drawn after `quads`: these stand in the world
    /// itself, hidden behind the body and all else before them. (What the
    /// panel's layers show is drawn over the eyes' finished frame while an
    /// upscaler makes that, and nothing can stand before it.)
    pub belt: Vec<Holo>,
    /// The belt's words, over everything.
    pub words: Vec<Holo>,
}

impl VrHolograms {
    /// Each with how it is drawn.
    fn all(&self) -> impl Iterator<Item = (&Holo, Drawing)> {
        let arm = if self.tested {
            Drawing::Tested
        } else {
            Drawing::OnTop
        };
        let quads = self.quads.iter().map(move |holo| (holo, arm));
        let belt = self.belt.iter().map(|holo| (holo, Drawing::World));
        let words = self.words.iter().map(|holo| (holo, Drawing::OnTop));
        quads.chain(belt).chain(words)
    }
}

/// Where what hangs over the arm was last placed (the play space), its face
/// +Z; none while nothing hangs there. The game reads what touches it.
#[derive(Resource, Debug, Clone, Copy, Default, PartialEq)]
pub struct HologramOver(pub Option<Transform>);

/// How fast what hangs over the arm follows it (a share a second, as
/// `1 - exp(-FOLLOWS * dt)`): a hand's tremble is smoothed away.
const FOLLOWS: f32 = 22.0;
/// Farther than this (metres) from where it should be, it is put there.
const JUMP_M: f32 = 0.4;

/// The holograms are placed in this set (`PostUpdate`), after the play
/// space is; the game puts it after what poses the body's arms.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct HologramsPlaced;

pub(crate) struct HologramPlugin;

impl Plugin for HologramPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<VrHolograms>()
            .init_resource::<HologramOver>()
            .add_systems(
                PostUpdate,
                show.in_set(HologramsPlaced)
                    .after(crate::FollowAnchor)
                    .before(TransformSystems::Propagate),
            );
    }
}

/// Where a quad is drawn: over everything, among the panel's tested pieces,
/// or in the world.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Drawing {
    OnTop,
    Tested,
    World,
}

impl Drawing {
    fn layer(self) -> usize {
        match self {
            Drawing::OnTop => PANEL_LAYER,
            Drawing::Tested => PANEL_TESTED_LAYER,
            Drawing::World => 0,
        }
    }
}

struct Drawn {
    drawing: Drawing,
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
    beam: Option<DrawnBeam>,
}

struct DrawnBeam {
    entity: Entity,
    mesh: Handle<Mesh>,
    material: Handle<PanelMaterial>,
}

/// The beam's fans, one before the other, how far apart they are at the
/// picture (metres), and how each is cut.
const FANS: usize = 3;
const FANS_APART_M: f32 = 0.035;
const ACROSS: usize = 20;
const ALONG: usize = 6;
/// How fast the rays drift across (shares of the image a second).
const DRIFTS: f32 = 0.035;
/// How much of its width at each side the beam fades over.
const SIDE_FADE: f32 = 0.22;

/// The beam's mesh in the play space: `from` its point, `over` the picture's
/// place, `width` across; its rays drifted by `at` seconds.
fn beam_mesh(from: Vec3, over: &Transform, width: f32, at: f32) -> Mesh {
    use bevy::mesh::{Indices, PrimitiveTopology};
    let (mut positions, mut normals, mut uvs, mut colors) =
        (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let mut indices = Vec::new();
    let facing = over.rotation * Vec3::Z;
    let wide = ACROSS as u32 + 1;
    for fan in 0..FANS {
        let side = fan as f32 - (FANS as f32 - 1.0) / 2.0;
        let first = positions.len() as u32;
        // Each drifts its own way.
        let drift = at * DRIFTS * if fan % 2 == 0 { 1.0 } else { -1.4 } + fan as f32 * 0.37;
        for row in 0..=ALONG {
            let v = row as f32 / ALONG as f32;
            for column in 0..=ACROSS {
                let u = column as f32 / ACROSS as f32;
                let end = over.translation
                    + over.rotation * Vec3::X * (u - 0.5) * width
                    + facing * side * FANS_APART_M;
                positions.push(from.lerp(end, v).to_array());
                normals.push(facing.to_array());
                uvs.push([u + drift, v]);
                let edge = (u.min(1.0 - u) / SIDE_FADE).clamp(0.0, 1.0);
                colors.push([1.0, 1.0, 1.0, edge * edge * (3.0 - 2.0 * edge)]);
            }
        }
        for row in 0..ALONG as u32 {
            for column in 0..ACROSS as u32 {
                let a = first + row * wide + column;
                indices.extend([a, a + 1, a + wide, a + 1, a + wide + 1, a + wide]);
            }
        }
    }
    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        bevy::asset::RenderAssetUsages::RENDER_WORLD,
    );
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uvs);
    mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
    mesh.insert_indices(Indices::U32(indices));
    mesh
}

/// `entity`'s place in the world as its parents' transforms have it now,
/// before they propagate.
pub(crate) fn world_of(
    entity: Entity,
    transforms: &Query<&Transform>,
    parents: &Query<&ChildOf>,
) -> Option<bevy::math::Affine3A> {
    let mut place = transforms.get(entity).ok()?.compute_affine();
    let mut at = entity;
    while let Ok(parent) = parents.get(at) {
        at = parent.parent();
        place = transforms.get(at).ok()?.compute_affine() * place;
    }
    Some(place)
}

/// `place` under a bone at `bone` (the world), in the play space of a root
/// at `root`: turned and placed with it, never scaled.
pub fn on_bone(
    root: &bevy::math::Affine3A,
    bone: &bevy::math::Affine3A,
    place: &Transform,
) -> Option<Transform> {
    let at = root.inverse() * *bone * place.compute_affine();
    let (_, turn, middle) = at.to_scale_rotation_translation();
    (turn.is_finite() && middle.is_finite())
        .then(|| Transform::from_translation(middle).with_rotation(turn.normalize()))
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

/// As `facing`, its top towards the top of a head turned `head`: what is
/// looked down at reads upright however the head is turned.
pub fn facing_head(from: Vec3, eyes: Vec3, head: Quat) -> Quat {
    let to = eyes - from;
    let up = head * Vec3::Y;
    if to.length_squared() < 1e-6 || to.normalize().cross(up).length() < 0.05 {
        return facing(from, eyes);
    }
    Transform::from_translation(from)
        .looking_at(from - to, up)
        .rotation
}

/// How what lies `flat` (its face +Z) on the body stands for a head at `eyes`
/// turned `head`: tipped towards it by no more than `tips` (radians).
pub fn tipped(flat: &Transform, tips: f32, eyes: Vec3, head: Quat) -> Transform {
    let out = flat.rotation * Vec3::Z;
    let to = (eyes - flat.translation).normalize_or(out);
    let far = out.angle_between(to);
    let axis = out.cross(to).try_normalize();
    let out = match axis.filter(|_| far > 1e-4) {
        Some(axis) => Quat::from_axis_angle(axis, far.min(tips)) * out,
        None => out,
    };
    Transform::from_translation(flat.translation).with_rotation(facing_head(
        flat.translation,
        flat.translation + out,
        head,
    ))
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
    (wanted, mut hung): (Res<VrHolograms>, ResMut<HologramOver>),
    arms: Query<&Transform, With<LeftAim>>,
    (transforms, parents): (Query<&Transform>, Query<&ChildOf>),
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
    let (Ok(aim), Ok(root)) = (arms.single(), roots.single()) else {
        return;
    };
    // The anchors, made once, and again after a session ended with them.
    let anchors = match shown.anchors {
        Some(anchors) if anchors.iter().all(|anchor| alive.contains(*anchor)) => anchors,
        old => {
            for entity in old.into_iter().flatten().filter(|at| alive.contains(*at)) {
                commands.entity(entity).despawn();
            }
            // What hung from them went with them.
            shown.quads.clear();
            shown.beam = None;
            if wanted.all().next().is_none() {
                hung.0 = None;
                shown.anchors = None;
                return;
            }
            let mut anchor = || {
                commands
                    .spawn((Transform::default(), Visibility::Inherited, ChildOf(root)))
                    .id()
            };
            let made = [anchor(), anchor()];
            shown.anchors = Some(made);
            made
        }
    };
    // Where they are now.
    let place = wanted.arm.place;
    let on_node = |node| {
        let root = world_of(root, &transforms, &parents)?;
        on_bone(&root, &world_of(node, &transforms, &parents)?, &place)
    };
    let arm = (wanted.arm.node.and_then(on_node)).unwrap_or_else(|| *aim * place);
    commands.entity(anchors[0]).insert(arm);
    let mut over = None;
    let count = eyes.iter().count();
    let head = eyes.iter().map(|eye| eye.translation).sum::<Vec3>() / count.max(1) as f32;
    let turn = eyes
        .iter()
        .next()
        .map_or(Quat::IDENTITY, |eye| eye.rotation);
    // Where a quad is in the play space, if it hangs near something.
    let play = world_of(root, &transforms, &parents);
    let near = |near: Near| -> Option<Transform> {
        let at = match near.node {
            Some(node) => {
                let node = world_of(node, &transforms, &parents)?;
                (play?.inverse() * node).transform_point3(near.at)
            }
            None => near.at,
        };
        at.is_finite()
            .then(|| Transform::from_translation(at).with_rotation(facing_head(at, head, turn)))
    };
    let on = |on: On| -> Option<Transform> {
        let node = world_of(on.node, &transforms, &parents)?;
        let flat = on_bone(&play?, &node, &on.place)?;
        Some(tipped(&flat, on.tips, head, turn))
    };
    if count > 0 {
        let middle = arm.translation + Vec3::Y * wanted.above;
        let any = wanted.quads.iter().any(|holo| holo.at == HoloAt::Above);
        let at = match shown
            .over
            .filter(|was| any && was.distance(middle) < JUMP_M)
        {
            Some(was) => was.lerp(middle, 1.0 - (-FOLLOWS * time.delta_secs()).exp()),
            None => middle,
        };
        shown.over = any.then_some(at);
        let place = Transform::from_translation(at).with_rotation(facing(at, head));
        commands.entity(anchors[1]).insert(place);
        over = any.then_some(place);
    }
    hung.0 = over;
    // The beam, its mesh made anew each frame: both its ends move.
    if let Some((beam, over)) = wanted.beam.as_ref().zip(over) {
        let from = arm.transform_point(beam.from);
        let made = beam_mesh(from, &over, beam.width, time.elapsed_secs_wrapped());
        if let Some(drawn) = &shown.beam {
            let _ = meshes.insert(&drawn.mesh, made);
            if let Some(mut material) = materials.get_mut(&drawn.material) {
                material.base.base_color = beam.color.into();
                material.base.base_color_texture = Some(beam.image.clone());
            }
        } else {
            let mesh = meshes.add(made);
            let material = materials.add(on_top_or_tested(
                StandardMaterial {
                    base_color: beam.color.into(),
                    base_color_texture: Some(beam.image.clone()),
                    unlit: true,
                    alpha_mode: AlphaMode::Add,
                    cull_mode: None,
                    // Under the buttons and the picture.
                    depth_bias: -0.5,
                    ..default()
                },
                wanted.tested,
            ));
            let layer = if wanted.tested {
                PANEL_TESTED_LAYER
            } else {
                PANEL_LAYER
            };
            let entity = commands
                .spawn((
                    Mesh3d(mesh.clone()),
                    MeshMaterial3d(material.clone()),
                    Transform::default(),
                    bevy::camera::visibility::NoFrustumCulling,
                    RenderLayers::layer(layer),
                    ChildOf(root),
                ))
                .id();
            shown.beam = Some(DrawnBeam {
                entity,
                mesh,
                material,
            });
        }
    } else if let Some(drawn) = shown.beam.take() {
        commands.entity(drawn.entity).try_despawn();
    }
    if shown.tested != wanted.tested {
        shown.tested = wanted.tested;
        for quad in shown.quads.drain(..) {
            commands.entity(quad.entity).despawn();
        }
        // Made anew next frame.
        if let Some(drawn) = shown.beam.take() {
            commands.entity(drawn.entity).try_despawn();
        }
    }
    // From the first drawn elsewhere now, all made anew.
    let same = (shown.quads.iter().zip(wanted.all()))
        .take_while(|(quad, (_, drawing))| quad.drawing == *drawing)
        .count();
    for quad in shown.quads.drain(same..) {
        commands.entity(quad.entity).despawn();
    }
    for quad in shown
        .quads
        .drain(wanted.all().count().min(shown.quads.len())..)
    {
        commands.entity(quad.entity).despawn();
    }
    let anchor = |at: HoloAt| match at {
        HoloAt::Arm => anchors[0],
        HoloAt::Above => anchors[1],
        HoloAt::Near(_) | HoloAt::On(_) => root,
    };
    // Gone for a frame with what it hangs from: nowhere to be seen.
    let placed = |holo: &Holo| match holo.at {
        HoloAt::Near(at) => {
            near(at).map_or(Transform::from_scale(Vec3::ZERO), |at| at * placed(holo))
        }
        HoloAt::On(at) => {
            on(at).map_or(Transform::from_scale(Vec3::ZERO), |at| at * placed(holo))
        }
        _ => placed(holo),
    };
    let mesh = mesh.get_or_insert_with(|| meshes.add(Rectangle::new(1.0, 1.0)));
    for (n, (holo, drawing)) in wanted.all().enumerate() {
        let Some(quad) = shown.quads.get_mut(n) else {
            let material = materials.add(material(holo, n, drawing != Drawing::OnTop));
            let entity = commands
                .spawn((
                    Mesh3d(mesh.clone()),
                    MeshMaterial3d(material.clone()),
                    placed(holo),
                    RenderLayers::layer(drawing.layer()),
                    ChildOf(anchor(holo.at)),
                ))
                .id();
            shown.quads.push(Drawn {
                drawing,
                entity,
                material,
                holo: holo.clone(),
            });
            continue;
        };
        if quad.holo == *holo {
            if matches!(holo.at, HoloAt::Near(_) | HoloAt::On(_)) {
                commands.entity(quad.entity).insert(placed(holo));
            }
            continue;
        }
        if anchor(quad.holo.at) != anchor(holo.at) {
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
    fn what_lies_on_the_body_tips_to_the_head_a_little() {
        // On the front of an arm that hangs, facing ahead (-Z).
        let flat = Transform::from_xyz(0.2, 1.3, -0.1).looking_to(Vec3::Z, Vec3::Y);
        let eyes = Vec3::new(0.0, 1.65, -0.1);
        let to = (eyes - flat.translation).normalize();
        let tips = 0.6;
        let out = tipped(&flat, tips, eyes, Quat::IDENTITY).rotation * Vec3::Z;
        assert!((out.angle_between(Vec3::NEG_Z) - tips).abs() < 1e-3, "{out}");
        assert!(out.dot(to) > 0.4);
        // Already to the head: as it is.
        let flat = Transform::from_xyz(0.0, 1.3, -0.1).with_rotation(facing(Vec3::ZERO, Vec3::Y));
        let eyes = Vec3::new(0.0, 1.65, -0.1);
        let out = tipped(&flat, tips, eyes, Quat::IDENTITY).rotation * Vec3::Z;
        assert!(out.y > 0.999, "{out}");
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
        // The play space gone with its session and back: made anew.
        let root = app
            .world_mut()
            .query_filtered::<Entity, With<XrTrackingRoot>>()
            .single(app.world())
            .unwrap();
        app.world_mut().entity_mut(root).despawn();
        app.update();
        assert_eq!(quads(&mut app), 0);
        app.world_mut()
            .spawn((XrTrackingRoot, Transform::default()));
        app.update();
        app.update();
        assert_eq!(quads(&mut app), 1);
        // The beam comes with the picture over the arm, and goes.
        {
            let mut wanted = app.world_mut().resource_mut::<VrHolograms>();
            wanted.quads.push(holo(HoloAt::Above));
            wanted.above = 0.2;
            wanted.beam = Some(Beam {
                image: Handle::default(),
                color: LinearRgba::BLUE,
                from: Vec3::ZERO,
                width: 0.3,
            });
        }
        app.update();
        app.update();
        assert_eq!(quads(&mut app), 3);
        let over = app.world().resource::<HologramOver>().0.unwrap();
        assert!((over.translation.y - 1.4).abs() < 1e-5, "{over:?}");
        app.world_mut().resource_mut::<VrHolograms>().beam = None;
        app.update();
        assert_eq!(quads(&mut app), 2);
    }

    #[test]
    fn what_hangs_near_a_controller_goes_with_it_and_faces_the_head() {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default()))
            .init_asset::<Mesh>()
            .init_asset::<PanelMaterial>()
            .init_asset::<Image>()
            .add_plugins(HologramPlugin);
        let root = app
            .world_mut()
            .spawn((XrTrackingRoot, Transform::from_xyz(3.0, 0.0, 0.0)))
            .id();
        let head = Vec3::new(0.0, 1.7, 0.0);
        app.world_mut()
            .spawn((XrCamera(0), Transform::from_translation(head)));
        let aim = Transform::from_xyz(0.1, 1.0, -0.3);
        let hand = app.world_mut().spawn((LeftAim, aim, ChildOf(root))).id();
        app.world_mut().resource_mut::<VrHolograms>().belt = vec![Holo {
            image: Handle::default(),
            color: LinearRgba::BLUE,
            at: HoloAt::Near(Near {
                node: Some(hand),
                at: Vec3::new(0.0, 0.05, 0.0),
            }),
            place: Transform::default(),
            size: Vec2::splat(0.1),
        }];
        for x in [0.1, 0.4] {
            let mut place = app.world_mut().entity_mut(hand);
            place.get_mut::<Transform>().unwrap().translation.x = x;
            app.update();
            app.update();
            let mut query = app.world_mut().query::<(&Mesh3d, &Transform)>();
            let (_, at) = query.single(app.world()).unwrap();
            let wanted = Vec3::new(x, 1.05, -0.3);
            assert!(at.translation.distance(wanted) < 1e-5, "{at:?}");
            let to = (head - wanted).normalize();
            assert!((at.rotation * Vec3::Z).distance(to) < 1e-4);
        }
    }

    #[test]
    fn the_belt_stands_in_the_world_and_its_words_over_it() {
        let holo = || Holo {
            image: Handle::default(),
            color: LinearRgba::BLUE,
            at: HoloAt::Arm,
            place: Transform::default(),
            size: Vec2::ONE,
        };
        let mut wanted = VrHolograms {
            quads: vec![holo()],
            belt: vec![holo()],
            words: vec![holo()],
            ..default()
        };
        let layers = |wanted: &VrHolograms| -> Vec<usize> {
            wanted.all().map(|(_, drawing)| drawing.layer()).collect()
        };
        assert_eq!(layers(&wanted), [PANEL_LAYER, 0, PANEL_LAYER]);
        wanted.tested = true;
        assert_eq!(layers(&wanted), [PANEL_TESTED_LAYER, 0, PANEL_LAYER]);
    }

    #[test]
    fn the_beam_runs_from_its_point_to_the_pictures_middle() {
        let from = Vec3::new(0.0, 1.0, -0.3);
        let over = Transform::from_xyz(0.05, 1.25, -0.3);
        let mesh = beam_mesh(from, &over, 0.4, 0.0);
        let Some(bevy::mesh::VertexAttributeValues::Float32x3(at)) =
            mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            panic!("positions");
        };
        assert_eq!(at.len(), FANS * (ACROSS + 1) * (ALONG + 1));
        let low = at.iter().filter(|p| p[1] < 1.0 + 1e-5).count();
        assert_eq!(low, FANS * (ACROSS + 1), "each fan's first row, its point");
        let wide = at.iter().map(|p| p[0]).fold(f32::MIN, f32::max);
        assert!((wide - 0.25).abs() < 1e-5);
        assert!(at.iter().all(|p| p[1] <= 1.25 + 1e-5));
    }

    #[test]
    fn what_hangs_from_a_bone_goes_with_it_unscaled() {
        let root = Transform::from_xyz(5.0, 0.0, 2.0).with_rotation(Quat::from_rotation_y(1.0));
        let bone = Transform::from_xyz(5.0, 1.0, 1.0)
            .with_rotation(Quat::from_rotation_z(0.4))
            .with_scale(Vec3::splat(1.3));
        let place = Transform::from_xyz(0.1, 0.05, 0.0);
        let at = on_bone(&root.compute_affine(), &bone.compute_affine(), &place).unwrap();
        assert_eq!(at.scale, Vec3::ONE);
        let world = root.transform_point(at.translation);
        assert!(world.distance(bone.transform_point(place.translation)) < 1e-5);
    }
}
