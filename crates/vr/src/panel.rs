//! A floating panel for what the game draws flat (its menus and HUD):
//! images (`VrPanel::layers`, back to front) on quads in front of the
//! head, seen by the headset's eyes alone (`PANEL_LAYER`).
//!
//! The panel hangs in the play space, so it walks and snap-turns with the
//! player. It follows the head lazily: it stays where it is until the head
//! has turned `FOLLOW` away from it, then swings back in front. When the
//! game asks for it (`VrPanel::focus` turning on: a menu opened) it is put
//! straight in front of the head.
//!
//! A material holds the image's texture as it was when the material was
//! made; the game remakes its images' textures when it resizes them (the
//! screens' image is made 1 by 1 and sized to the window after), so a
//! quad's material is touched whenever its image changes (`rebind`), which
//! makes Bevy bind the new texture.
//!
//! The panel draws over the world whatever stands between it and the head
//! (`OnTop`): a character in a conversation's shot, a wall close by.
//!
//! A piece may hang from a controller instead (`Piece::mount`): a wrist
//! or the right hand's aim, placed there as the game asks
//! (`VrPanel::mounts`), drawn over the world too.
//!
//! The images' values are taken as they are (the game's flat images hold
//! encoded values, premultiplied by their alpha, for an encoded target).

use bevy::camera::visibility::RenderLayers;
use bevy::mesh::MeshVertexBufferLayoutRef;
use bevy::pbr::{
    ExtendedMaterial, MaterialExtension, MaterialExtensionKey, MaterialExtensionPipeline,
    MaterialPlugin,
};
use bevy::prelude::*;
use bevy::render::render_resource::{
    AsBindGroup, CompareFunction, RenderPipelineDescriptor, SpecializedMeshPipelineError,
};
use bevy_mod_xr::session::XrTrackingRoot;

use crate::hologram::{HologramsPlaced, on_bone, world_of};
use crate::{LeftAim, RightAim, XrCamera, wrapped, yaw_of};

/// Where a piece hangs: on the panel, or from a controller's aim pose
/// (`VrPanel::mounts` places each there; a mounted piece's `at` and `size`
/// are in metres in that place, its face towards +Z).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub enum Mount {
    #[default]
    Panel,
    /// The left forearm, from the left controller's aim pose.
    LeftWrist,
    /// The left forearm again, a second place on it (its other side).
    LeftOuter,
    /// The right forearm, from the right controller's aim pose.
    RightWrist,
    /// Along the right hand's aim (a crosshair).
    RightAim,
    /// On the panel as seen from between the eyes, but pushed out along
    /// those lines of sight to stand as far as `VrPanel::far` (no nearer
    /// than the panel): a piece of the panel that floats over what is
    /// there, at its depth. Its `at` and `size` are the panel's.
    Far,
}

impl Mount {
    /// The mounts off the panel, in `VrPanel::mounts`' order.
    pub const HUNG: [Mount; 4] = [
        Mount::LeftWrist,
        Mount::LeftOuter,
        Mount::RightWrist,
        Mount::RightAim,
    ];

    fn hung(self) -> Option<usize> {
        Mount::HUNG.iter().position(|mount| *mount == self)
    }
}

/// A mount's place under its controller's aim pose (`Mount::HUNG`).
#[derive(Component)]
struct MountAnchor(usize);

/// The render layer the panel is drawn on: give it to the eyes
/// (`XrCamera`), and to no other camera.
pub const PANEL_LAYER: usize = 20;
/// The layer of the pieces hidden behind what stands nearer (`Piece::
/// tested`: a forearm's HUD behind the arm): drawn by the eyes themselves,
/// which hold the world's depth.
pub const PANEL_TESTED_LAYER: usize = 21;

/// How far below the eyes the panel's middle is (metres); how far before
/// the head it hangs and how wide it is are the player's (`VrTuning`).
const BELOW: f32 = 0.1;

/// The head turned this far from the panel (radians, some 35 degrees)
/// brings it back in front; it swings there at `SWING` of the way a frame.
const FOLLOW: f32 = 0.6;
const SWING: f32 = 0.12;

/// A standard material drawn over everything: no depth test, no depth
/// written (as Bevy's forward decals turn the test off). `tested`, behind
/// what is nearer (a forearm's HUD behind the arm), still writing none.
#[derive(Asset, AsBindGroup, Reflect, Debug, Clone, Default)]
#[bind_group_data(OnTopKey)]
pub struct OnTop {
    pub tested: bool,
}

/// What an `OnTop`'s pipeline depends on: whether it is depth tested.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct OnTopKey {
    tested: bool,
}

impl From<&OnTop> for OnTopKey {
    fn from(material: &OnTop) -> OnTopKey {
        OnTopKey {
            tested: material.tested,
        }
    }
}

impl MaterialExtension for OnTop {
    fn enable_shadows() -> bool {
        false
    }

    fn enable_prepass() -> bool {
        false
    }

    fn specialize(
        _pipeline: &MaterialExtensionPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        _layout: &MeshVertexBufferLayoutRef,
        key: MaterialExtensionKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        if let Some(depth) = descriptor.depth_stencil.as_mut() {
            if !key.bind_group_data.tested {
                depth.depth_compare = Some(CompareFunction::Always);
            }
            depth.depth_write_enabled = Some(false);
        }
        Ok(())
    }
}

pub(crate) type PanelMaterial = ExtendedMaterial<StandardMaterial, OnTop>;

pub(crate) fn on_top(base: StandardMaterial) -> PanelMaterial {
    on_top_or_tested(base, false)
}

/// `on_top`, or depth tested (`Piece::tested`). Never fogged (an area's
/// fog greyed a menu, Kashyyyk's); one on top also drawn after everything
/// see-through nearer than it (grass, smoke, a blade between the panel and
/// the eyes drew over it): its sorting distance `ON_TOP_SORT_M` nearer.
pub(crate) fn on_top_or_tested(mut base: StandardMaterial, tested: bool) -> PanelMaterial {
    base.fog_enabled = false;
    if !tested {
        // On top of the bias it was given: the menu pointer's (laser.rs)
        // keeps it drawn after the panel it points at.
        base.depth_bias += ON_TOP_SORT_M;
    }
    ExtendedMaterial {
        base,
        extension: OnTop { tested },
    }
}

/// How much nearer than it stands a piece drawn on top sorts among what is
/// see-through (metres; Bevy's `depth_bias`, which only sorts it: it writes
/// no depth and tests none).
const ON_TOP_SORT_M: f32 = 1000.0;

/// A piece of an image on the panel: the part `uv` (0 to 1, from the
/// image's top left) of `image`, its middle at `at` and `size` across and
/// up, both in the panel's measure (its width and height 1, its middle
/// 0, up positive). The whole image on the whole panel is `Piece::whole`.
#[derive(Debug, Clone, PartialEq)]
pub struct Piece {
    pub image: Handle<Image>,
    pub uv: Rect,
    pub at: Vec2,
    pub size: Vec2,
    /// How much of the image shows over what is behind (1 all of it; at
    /// one half its black lets half the world through, its words stay as
    /// bright).
    pub alpha: f32,
    /// Where it hangs (the panel unless the game hangs it elsewhere).
    pub mount: Mount,
    /// Shown whole whatever its alpha (a camera's view of the world, whose
    /// alpha is not coverage), under every piece that is not.
    pub opaque: bool,
    /// Hidden behind what stands nearer (a forearm's HUD behind the arm),
    /// not drawn over everything.
    pub tested: bool,
    /// Turned about its own upright middle line (radians; more turns its
    /// face to the right, its right edge away), on the panel.
    pub yaw: f32,
}

impl Piece {
    pub fn whole(image: Handle<Image>) -> Piece {
        Piece {
            image,
            uv: Rect::new(0.0, 0.0, 1.0, 1.0),
            at: Vec2::ZERO,
            size: Vec2::ONE,
            alpha: 1.0,
            mount: Mount::Panel,
            opaque: false,
            tested: false,
            yaw: 0.0,
        }
    }

    /// This piece `factor` times as large about its middle.
    pub fn scaled(self, factor: f32) -> Piece {
        Piece {
            size: self.size * factor,
            ..self
        }
    }

    /// This piece showing `alpha` of itself over what is behind.
    pub fn faded(self, alpha: f32) -> Piece {
        Piece { alpha, ..self }
    }

    /// This piece hung from `mount`, its middle at `at` and `size` across
    /// and up there (metres).
    pub fn hung(self, mount: Mount, at: Vec2, size: Vec2) -> Piece {
        Piece {
            mount,
            at,
            size,
            ..self
        }
    }

    /// The part `uv` of `image`, where it stands on the panel moved by
    /// `shift` (in the panel's measure).
    pub fn part(image: Handle<Image>, uv: Rect, shift: Vec2) -> Piece {
        let middle = uv.center();
        Piece {
            image,
            uv,
            at: Vec2::new(middle.x - 0.5, 0.5 - middle.y) + shift,
            size: uv.size(),
            alpha: 1.0,
            mount: Mount::Panel,
            opaque: false,
            tested: false,
            yaw: 0.0,
        }
    }
}

/// What the panel shows, set by the game: pieces of its images, back to
/// front, on a panel of width over height `aspect`; `focus` while the
/// game wants it in front of the head (a menu open); `shown` false hides
/// it.
#[derive(Resource, Debug, Clone, Default)]
pub struct VrPanel {
    pub pieces: Vec<Piece>,
    /// The image the right controller points into (`VrPointer`): where its
    /// ray meets a piece of it.
    pub pointer_image: Option<Handle<Image>>,
    pub aspect: f32,
    pub focus: bool,
    /// No dark backing behind the pieces while it has focus: they are boxes
    /// with the world between them, not a whole screen.
    pub bare: bool,
    pub shown: bool,
    /// Where each mount off the panel hangs under its controller's aim pose
    /// (`Mount::HUNG`'s order).
    pub mounts: [Transform; 4],
    /// A mount hung from a bone of the drawn body instead: its place
    /// (`mounts`) is in that bone's space, but for the bone's scale.
    pub bones: [Option<Entity>; 4],
    /// The point in the world (Bevy's space) the `Mount::Far` pieces stand
    /// as far as; none, on the panel.
    pub far: Option<Vec3>,
    /// Set, the panel stands as a console instead (a computer's screen):
    /// how far before the head and how wide (metres), how far lower, and
    /// its angle to the floor (degrees: 90 upright, less leaning back).
    pub console: Option<Console>,
}

/// The panel placed as a console (`VrPanel::console`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Console {
    pub distance: f32,
    pub width: f32,
    pub down: f32,
    pub angle: f32,
}

/// Where the right controller's ray meets the panel: the point in the
/// pointer image (`VrPanel::pointer_image`, 0 to 1 from its top left) and
/// how far from the controller (metres); none while it meets no piece of
/// that image or the panel is hidden.
#[derive(Resource, Debug, Clone, Copy, Default)]
pub struct VrPointer {
    pub at: Option<Vec2>,
    pub distance: Option<f32>,
}

/// Where the panel's root stands in the world this frame (after the
/// transforms are propagated: `PanelPointed`), while it shows: a piece's
/// `at` and `size` are in its local measure (its quads under it). None
/// while it is hidden.
#[derive(Resource, Debug, Clone, Copy, Default, PartialEq)]
pub struct PanelRoot(pub Option<GlobalTransform>);

/// The panel's pointer and root found for the frame (`VrPointer`,
/// `PanelRoot`): after the transforms are propagated.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct PanelPointed;

/// Where a ray (`from`, `toward`, world space) meets a unit quad placed by
/// `place` (its local x and y from -0.5 to 0.5, facing +z): the point on
/// it (local x, y) and how far along the ray; none past its edges or
/// behind the ray.
pub fn meets(place: &GlobalTransform, from: Vec3, toward: Vec3) -> Option<(Vec2, f32)> {
    let local = place.affine().inverse();
    let start = local.transform_point3(from);
    let way = local.transform_vector3(toward);
    if way.z.abs() < 1e-6 {
        return None;
    }
    let along = -start.z / way.z;
    if along <= 0.0 {
        return None;
    }
    let hit = start + way * along;
    if hit.x.abs() > 0.5 || hit.y.abs() > 0.5 {
        return None;
    }
    let distance = (place.transform_point(hit) - from).length();
    Some((hit.truncate(), distance))
}

/// A quad's image and the material showing it, touched when the image
/// changes (`rebind`).
#[derive(Component)]
struct ShowsImage {
    image: AssetId<Image>,
    material: Handle<PanelMaterial>,
}

/// A piece's quad, its own mesh (for the piece's part of the image), and
/// the piece it shows.
struct Quad {
    entity: Entity,
    mesh: Handle<Mesh>,
    material: Handle<PanelMaterial>,
    piece: Piece,
}

/// The tint that shows `alpha` of a piece (its image premultiplied: the
/// colour kept, the coverage scaled).
fn tint(alpha: f32) -> Color {
    Color::linear_rgba(1.0, 1.0, 1.0, alpha.clamp(0.0, 1.0))
}

/// A unit quad showing the part `uv` of an image.
fn piece_mesh(uv: Rect) -> Mesh {
    let mut mesh = Mesh::from(Rectangle::new(1.0, 1.0));
    set_uv(&mut mesh, uv);
    mesh
}

/// `mesh`'s (a unit rectangle's) corners mapped onto the part `uv`.
fn set_uv(mesh: &mut Mesh, uv: Rect) {
    let Some(bevy::mesh::VertexAttributeValues::Float32x3(corners)) =
        mesh.attribute(Mesh::ATTRIBUTE_POSITION).cloned()
    else {
        return;
    };
    let uvs: Vec<[f32; 2]> = corners
        .iter()
        .map(|[x, y, _]| {
            [
                uv.min.x + (x + 0.5) * uv.width(),
                uv.min.y + (0.5 - y) * uv.height(),
            ]
        })
        .collect();
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uvs);
}

/// `piece`'s place on a panel `width` metres wide (its root scaled that
/// wide, the depth not), the `i`th drawn.
fn piece_place(piece: &Piece, i: usize, width: f32) -> Transform {
    // Each piece a millimetre nearer than the one before it.
    let place = Transform::from_xyz(piece.at.x, piece.at.y, i as f32 * 0.001);
    if piece.yaw == 0.0 {
        return place.with_scale(Vec3::new(piece.size.x, piece.size.y, 1.0));
    }
    // Turned as it would be unscaled: under the root's stretch across (and
    // not in depth) a turn of `yaw` is one of `turn`, the piece as wide as
    // its turned width stretched back.
    let (sin, cos) = piece.yaw.sin_cos();
    let turn = (width * sin).atan2(cos);
    let across = piece.size.x * (cos * cos + width * width * sin * sin).sqrt();
    place
        .with_rotation(Quat::from_rotation_y(turn))
        .with_scale(Vec3::new(across, piece.size.y, 1.0))
}

/// How wide the panel is (metres), as `place` stands it.
fn panel_width(wanted: &VrPanel, tuning: &crate::VrTuning) -> f32 {
    wanted
        .console
        .map_or(tuning.panel_width, |console| console.width)
}

/// The panel's root, in the play space, and its quads.
#[derive(Component)]
struct Panel {
    quads: Vec<Quad>,
    /// A dark backing behind the images while the panel has focus (a menu
    /// open), so the screens read over a bright world.
    backing: Entity,
    /// Where the `Mount::Far` pieces hang: the panel pushed out from
    /// between the eyes (`place`).
    far: Entity,
    /// Where it faces (radians, as `yaw_of`), and where it swings to.
    yaw: f32,
    toward: f32,
    focused: bool,
    placed: bool,
    /// Where a console stood as it came up: it stays there until it goes.
    console_at: Option<Transform>,
}

pub(crate) struct PanelPlugin;

impl Plugin for PanelPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<VrPanel>()
            .init_resource::<VrPointer>()
            .init_resource::<PanelRoot>()
            .add_plugins(MaterialPlugin::<PanelMaterial>::default())
            .add_systems(
                PostUpdate,
                (anchor, make, rebind, place, place_mounts)
                    .chain()
                    .before(TransformSystems::Propagate)
                    .before(crate::FollowAnchor),
            )
            .add_systems(
                PostUpdate,
                mounts_on_bones
                    .in_set(HologramsPlaced)
                    .after(place_mounts)
                    .after(crate::FollowAnchor)
                    .before(TransformSystems::Propagate),
            )
            .init_resource::<Steady>()
            .add_systems(Update, steady)
            .add_systems(
                PostUpdate,
                point
                    .in_set(PanelPointed)
                    .after(TransformSystems::Propagate),
            );
    }
}

/// The quads for the panel's images, made (or remade) when they change.
/// The mounts' places under the aim poses, made once those are there.
fn anchor(
    mut commands: Commands,
    anchors: Query<&MountAnchor>,
    left: Query<Entity, With<LeftAim>>,
    right: Query<Entity, With<RightAim>>,
) {
    if anchors.iter().count() == Mount::HUNG.len() {
        return;
    }
    let (Ok(left), Ok(right)) = (left.single(), right.single()) else {
        return;
    };
    for (n, mount) in Mount::HUNG.into_iter().enumerate() {
        if anchors.iter().any(|anchor| anchor.0 == n) {
            continue;
        }
        let aim = match mount {
            Mount::LeftWrist | Mount::LeftOuter => left,
            _ => right,
        };
        commands.spawn((
            MountAnchor(n),
            Transform::default(),
            Visibility::Hidden,
            ChildOf(aim),
        ));
    }
}

/// The mounts placed as the game asks, shown while the panel is.
fn place_mounts(
    wanted: Res<VrPanel>,
    mut anchors: Query<(&MountAnchor, &mut Transform, &mut Visibility)>,
) {
    for (anchor, mut place, mut visibility) in &mut anchors {
        let at = wanted.mounts[anchor.0];
        // One on a bone waits for the body's pose (`mounts_on_bones`).
        if wanted.bones[anchor.0].is_none() && *place != at {
            *place = at;
        }
        let shown = if wanted.shown {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        if *visibility != shown {
            *visibility = shown;
        }
    }
}

/// The mounts on the drawn body's bones, once those are posed: still under
/// their controller's aim, put where the bone has them.
fn mounts_on_bones(
    mut commands: Commands,
    wanted: Res<VrPanel>,
    anchors: Query<(Entity, &MountAnchor, &ChildOf)>,
    (transforms, parents): (Query<&Transform>, Query<&ChildOf>),
) {
    for (entity, anchor, aim) in &anchors {
        let Some(bone) = wanted.bones[anchor.0] else {
            continue;
        };
        let world = |entity| world_of(entity, &transforms, &parents);
        let at = world(aim.parent())
            .zip(world(bone))
            .and_then(|(aim, bone)| on_bone(&aim, &bone, &wanted.mounts[anchor.0]));
        if let Some(at) = at {
            commands.entity(entity).insert(at);
        }
    }
}

fn make(
    mut commands: Commands,
    wanted: Res<VrPanel>,
    roots: Query<Entity, With<XrTrackingRoot>>,
    anchors: Query<(Entity, &MountAnchor)>,
    mut panels: Query<(Entity, &mut Panel)>,
    (mut meshes, mut materials, tuning): (
        ResMut<Assets<Mesh>>,
        ResMut<Assets<PanelMaterial>>,
        Res<crate::VrTuning>,
    ),
) {
    let Ok(root) = roots.single() else { return };
    let panel = match panels.single_mut() {
        Ok((entity, panel)) => Some((entity, panel)),
        Err(_) => None,
    };
    // The same images in the same order: the pieces moved or cut anew in
    // place.
    // A mounted piece waits on the panel for its anchor: built again once
    // the anchors are there.
    let anchored = anchors.iter().count() == Mount::HUNG.len()
        || wanted
            .pieces
            .iter()
            .all(|piece| piece.mount.hung().is_none());
    if let Some((_, current)) = &panel
        && anchored
        && current.quads.len() == wanted.pieces.len()
        && current
            .quads
            .iter()
            .zip(&wanted.pieces)
            .all(|(quad, piece)| {
                quad.piece.image == piece.image
                    && quad.piece.mount == piece.mount
                    && quad.piece.opaque == piece.opaque
                    && quad.piece.tested == piece.tested
            })
    {
        let changed: Vec<(usize, Piece)> = current
            .quads
            .iter()
            .zip(&wanted.pieces)
            .enumerate()
            .filter(|(_, (quad, piece))| quad.piece != **piece)
            .map(|(i, (_, piece))| (i, piece.clone()))
            .collect();
        if changed.is_empty() {
            return;
        }
        let Some((_, mut panel)) = panel else { return };
        for (i, piece) in changed {
            let quad = &mut panel.quads[i];
            if quad.piece.uv != piece.uv
                && let Some(mut mesh) = meshes.get_mut(&quad.mesh)
            {
                set_uv(&mut mesh, piece.uv);
            }
            if quad.piece.alpha != piece.alpha
                && let Some(mut material) = materials.get_mut(&quad.material)
            {
                material.base.base_color = tint(piece.alpha);
            }
            commands.entity(quad.entity).insert(piece_place(
                &piece,
                i,
                panel_width(&wanted, &tuning),
            ));
            quad.piece = piece;
        }
        return;
    }
    let (entity, placed) = match panel {
        Some((entity, panel)) => {
            for quad in &panel.quads {
                commands.entity(quad.entity).despawn();
            }
            commands.entity(panel.backing).despawn();
            commands.entity(panel.far).despawn();
            (entity, (panel.yaw, panel.placed))
        }
        None => {
            let entity = commands
                .spawn((Transform::default(), Visibility::Hidden, ChildOf(root)))
                .id();
            (entity, (0.0, false))
        }
    };
    let backing = commands
        .spawn((
            Mesh3d(meshes.add(Rectangle::new(1.0, 1.0))),
            MeshMaterial3d(materials.add(on_top(StandardMaterial {
                // Opaque: a menu's see-through parts showed the world's
                // brightest (smoke, a foe's blade) through a lighter one.
                base_color: Color::linear_rgba(0.0, 0.0, 0.0, 1.0),
                unlit: true,
                alpha_mode: AlphaMode::Blend,
                cull_mode: None,
                ..default()
            }))),
            Transform::from_xyz(0.0, 0.0, -0.001).with_scale(Vec3::splat(1.04)),
            RenderLayers::layer(PANEL_LAYER),
            Visibility::Hidden,
            ChildOf(entity),
        ))
        .id();
    let far = commands
        .spawn((Transform::default(), Visibility::Inherited, ChildOf(entity)))
        .id();
    // A mounted piece's anchor (none yet: on the panel meanwhile).
    let hung_from = |mount: Mount| {
        if mount == Mount::Far {
            return Some(far);
        }
        let n = mount.hung()?;
        anchors
            .iter()
            .find(|(_, anchor)| anchor.0 == n)
            .map(|(at, _)| at)
    };
    let quads = wanted
        .pieces
        .iter()
        .enumerate()
        .map(|(i, piece)| {
            let material = materials.add(on_top_or_tested(
                StandardMaterial {
                    base_color: tint(piece.alpha),
                    base_color_texture: Some(piece.image.clone()),
                    unlit: true,
                    alpha_mode: if piece.opaque {
                        AlphaMode::Opaque
                    } else {
                        AlphaMode::Premultiplied
                    },
                    // A depth-tested piece (a forearm's HUD) shows only its
                    // face, the readable side: turned away, as the arm would
                    // hide it, it is not drawn (where no world's depth is at
                    // hand to hide it: drawn over the finished frame).
                    cull_mode: piece
                        .tested
                        .then_some(bevy::render::render_resource::Face::Back),
                    ..default()
                },
                piece.tested,
            ));
            let mesh = meshes.add(piece_mesh(piece.uv));
            let entity = commands
                .spawn((
                    Mesh3d(mesh.clone()),
                    MeshMaterial3d(material.clone()),
                    ShowsImage {
                        image: piece.image.id(),
                        material: material.clone(),
                    },
                    piece_place(piece, i, panel_width(&wanted, &tuning)),
                    RenderLayers::layer(if piece.tested {
                        PANEL_TESTED_LAYER
                    } else {
                        PANEL_LAYER
                    }),
                    ChildOf(hung_from(piece.mount).unwrap_or(entity)),
                ))
                .id();
            Quad {
                entity,
                mesh,
                material,
                piece: piece.clone(),
            }
        })
        .collect();
    commands.entity(entity).insert(Panel {
        quads,
        backing,
        far,
        yaw: placed.0,
        toward: placed.0,
        focused: false,
        placed: placed.1,
        console_at: None,
    });
}

/// The pointer's direction held steady against a hand's tremble: a
/// one-euro filter (Casiez et al., 2012) on the right controller's aim. Held
/// still, the direction is smoothed hard (cut off at `STEADY_SLOW_HZ`); the
/// faster the aim turns, the less (`STEADY_FAST`), so a deliberate move is
/// not dragged behind. `world` is the direction in the play space;
/// `local` in the aim's own, for the beam (`laser`) and the pointer.
#[derive(Resource, Debug, Clone, Copy, Default)]
pub struct Steady {
    pub world: Option<Vec3>,
    pub local: Option<Vec3>,
    raw: Option<Vec3>,
    speed: f32,
}

/// The cut-off (Hz) of the steadying held still, at `pointer_steady` 1,
/// and with none (the raw aim, all but).
const STEADY_SLOW_HZ: f32 = 0.6;
const STEADY_NONE_HZ: f32 = 30.0;
/// How much the cut-off rises with the aim's speed (Hz per radian a
/// second).
const STEADY_FAST: f32 = 4.0;
/// The cut-off (Hz) the aim's speed itself is smoothed with.
const STEADY_SPEED_HZ: f32 = 1.0;

/// The share of the way to the new reading a first-order filter cut off at
/// `hz` moves in `dt` seconds.
fn smoothing(hz: f32, dt: f32) -> f32 {
    let tau = 1.0 / (std::f32::consts::TAU * hz.max(0.001));
    1.0 / (1.0 + tau / dt.max(1e-4))
}

impl Steady {
    /// The steadied direction after a reading `raw` `dt` seconds on, held
    /// `amount` steady (0 to 1).
    fn step(&mut self, raw: Vec3, dt: f32, amount: f32) -> Vec3 {
        let raw = raw.normalize_or(Vec3::NEG_Z);
        let (Some(was), Some(last)) = (self.world, self.raw) else {
            self.world = Some(raw);
            self.raw = Some(raw);
            self.speed = 0.0;
            return raw;
        };
        let turned = last.angle_between(raw) / dt.max(1e-4);
        self.speed += (turned - self.speed) * smoothing(STEADY_SPEED_HZ, dt);
        let slow = STEADY_NONE_HZ + (STEADY_SLOW_HZ - STEADY_NONE_HZ) * amount.clamp(0.0, 1.0);
        let share = smoothing(slow + STEADY_FAST * self.speed, dt);
        let now = was.lerp(raw, share).normalize_or(raw);
        self.world = Some(now);
        self.raw = Some(raw);
        now
    }
}

/// Keeps `Steady` on the right controller's aim as tracked this frame (its
/// `Transform`, in the play space: a snap turn turns the space, not the
/// steadied aim), before the beam is placed (`laser`) and the pointer meets
/// the panel (`point`), so both take this frame's aim.
pub(crate) fn steady(
    aims: Query<(&Transform, &crate::controls::Tracked), With<crate::controls::RightAim>>,
    time: Res<Time>,
    tuning: Res<crate::VrTuning>,
    mut steady: ResMut<Steady>,
) {
    let Some((aim, _)) = aims.iter().find(|(_, tracked)| tracked.0) else {
        *steady = Steady::default();
        return;
    };
    let play = steady.step(
        aim.rotation * Vec3::NEG_Z,
        time.delta_secs(),
        tuning.pointer_steady,
    );
    steady.local = Some(aim.rotation.inverse() * play);
}

/// Where the right controller points on the panel (`VrPointer`): the
/// nearest piece of the pointer image its steadied ray (`Steady`) meets.
#[allow(clippy::type_complexity)]
fn point(
    wanted: Res<VrPanel>,
    aims: Query<(&GlobalTransform, &crate::controls::Tracked), With<crate::controls::RightAim>>,
    panels: Query<(&Panel, &InheritedVisibility, &GlobalTransform)>,
    quads: Query<&GlobalTransform>,
    steady: Res<Steady>,
    (mut pointer, mut root): (ResMut<VrPointer>, ResMut<PanelRoot>),
) {
    let placed = panels
        .single()
        .ok()
        .filter(|(_, shown, _)| shown.get())
        .map(|(_, _, place)| *place);
    if root.0 != placed {
        root.0 = placed;
    }
    let found = (|| {
        let image = wanted.pointer_image.as_ref()?;
        let (aim, _) = aims.iter().find(|(_, tracked)| tracked.0)?;
        let (panel, shown, _) = panels.single().ok()?;
        if !shown.get() {
            return None;
        }
        let toward = steady
            .local
            .map_or(aim.forward().as_vec3(), |local| aim.rotation() * local);
        let from = aim.translation();
        panel
            .quads
            .iter()
            // Not the crosshair on the ray itself.
            .filter(|quad| quad.piece.image == *image && quad.piece.mount != Mount::RightAim)
            .filter_map(|quad| {
                let (hit, distance) = meets(quads.get(quad.entity).ok()?, from, toward)?;
                let uv = quad.piece.uv;
                let at = uv.min + Vec2::new(hit.x + 0.5, 0.5 - hit.y) * uv.size();
                Some((at, distance))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
    })();
    let now = VrPointer {
        at: found.map(|(at, _)| at),
        distance: found.map(|(_, distance)| distance),
    };
    if pointer.at != now.at || pointer.distance != now.distance {
        *pointer = now;
    }
}

/// Touches the material of each quad whose image changed (resized, made
/// anew), so it binds the image's texture as it is now.
fn rebind(
    mut changes: MessageReader<AssetEvent<Image>>,
    quads: Query<&ShowsImage>,
    mut materials: ResMut<Assets<PanelMaterial>>,
) {
    let changed: Vec<AssetId<Image>> = changes
        .read()
        .filter_map(|change| match change {
            AssetEvent::Modified { id } | AssetEvent::Added { id } => Some(*id),
            _ => None,
        })
        .collect();
    if changed.is_empty() {
        return;
    }
    for quad in &quads {
        if changed.contains(&quad.image)
            && let Some(mut material) = materials.get_mut(&quad.material)
        {
            // Written, so Bevy prepares it (and binds the texture) again.
            material.base.unlit = true;
        }
    }
}

/// Where the panel faces next: `yaw` now, swinging to `toward`, for the
/// head at `head` (radians); `snap` puts it in front of the head at once.
/// Returns (yaw, toward).
fn follow(yaw: f32, toward: f32, head: f32, snap: bool) -> (f32, f32) {
    if snap {
        return (head, head);
    }
    let toward = if wrapped(head - toward).abs() > FOLLOW {
        head
    } else {
        toward
    };
    (wrapped(yaw + wrapped(toward - yaw) * SWING), toward)
}

#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn place(
    wanted: Res<VrPanel>,
    eyes: Query<(&XrCamera, &Transform, Option<&RenderLayers>), Without<Panel>>,
    mut panels: Query<(&mut Panel, &mut Transform, &mut Visibility)>,
    mut backings: Query<&mut Visibility, (Without<Panel>, Without<XrCamera>)>,
    (roots, mut fars): (
        Query<&GlobalTransform, With<XrTrackingRoot>>,
        Query<&mut Transform, (Without<Panel>, Without<XrCamera>)>,
    ),
    time: Res<Time>,
    mut since: Local<f32>,
    tuning: Res<crate::VrTuning>,
) {
    // Every two seconds, the panel as it stands (target `vr`).
    *since += time.delta_secs();
    let report = *since > 2.0;
    if report {
        *since = 0.0;
        let layers: Vec<_> = eyes.iter().map(|(_, _, layers)| layers.cloned()).collect();
        info!(
            target: "vr",
            panels = panels.iter().count(),
            pieces = wanted.pieces.len(),
            shown = wanted.shown,
            focus = wanted.focus,
            aspect = wanted.aspect,
            eyes = ?layers,
            "panel wanted"
        );
    }
    let Ok((mut panel, mut place, mut visibility)) = panels.single_mut() else {
        return;
    };
    let head = eyes
        .iter()
        .min_by_key(|(eye, _, _)| eye.0)
        .map(|(_, t, _)| *t);
    let (sum, n) = eyes.iter().fold((Vec3::ZERO, 0.0), |(sum, n), (_, t, _)| {
        (sum + t.translation, n + 1.0)
    });
    let (Some(head), true) = (head, n > 0.0) else {
        visibility.set_if_neq(Visibility::Hidden);
        return;
    };
    let Some(head_yaw) = yaw_of(head.rotation * Vec3::NEG_Z) else {
        return;
    };
    let snap = !panel.placed || (wanted.focus && !panel.focused);
    let (yaw, toward) = follow(panel.yaw, panel.toward, head_yaw, snap);
    panel.yaw = yaw;
    panel.toward = toward;
    panel.focused = wanted.focus;
    panel.placed = true;
    let turn = Quat::from_rotation_y(yaw);
    let between = sum / n;
    let aspect = if wanted.aspect > 0.0 {
        wanted.aspect
    } else {
        16.0 / 9.0
    };
    let (distance, width, down, lean) = match wanted.console {
        Some(console) => (
            console.distance,
            console.width,
            console.down,
            (console.angle - 90.0).to_radians(),
        ),
        None => (tuning.panel_distance, tuning.panel_width, 0.0, 0.0),
    };
    // Leaning back about its middle's level line: its top away, its face
    // up toward the eyes.
    let here =
        Transform::from_translation(between + turn * Vec3::new(0.0, -BELOW - down, -distance))
            .with_rotation(turn * Quat::from_rotation_x(lean))
            .with_scale(Vec3::new(width, width / aspect, 1.0));
    // A console stays where it came up, whatever the head does, until it
    // goes (its size kept up to date).
    *place = match wanted.console {
        Some(_) => {
            let at = *panel.console_at.get_or_insert(here);
            at.with_scale(here.scale)
        }
        None => {
            panel.console_at = None;
            here
        }
    };
    // The far pieces' place: the panel pushed out from between the eyes
    // to the far point's depth (the play space's: the world's point taken
    // in through the tracking root).
    let far_point = wanted
        .far
        .zip(roots.single().ok())
        .map(|(point, root)| root.affine().inverse().transform_point3(point));
    let far_place = far_place(&place, between, far_point);
    if let Ok(mut far) = fars.get_mut(panel.far)
        && *far != far_place
    {
        *far = far_place;
    }
    visibility.set_if_neq(if wanted.shown && !panel.quads.is_empty() {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    });
    // An opaque piece needs no backing: drawn over everything (`OnTop`)
    // and after the opaque pieces, the backing would darken it.
    let opaque = wanted.pieces.iter().any(|piece| piece.opaque);
    if let Ok(mut backing) = backings.get_mut(panel.backing) {
        backing.set_if_neq(if wanted.focus && !wanted.bare && !opaque {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
    }
    if report {
        info!(
            target: "vr",
            quads = panel.quads.len(),
            at = ?place.translation,
            head = ?between,
            yaw = yaw.to_degrees(),
            visible = ?*visibility,
            "panel placed"
        );
    }
}

/// The furthest the far pieces stand from between the eyes, as a share
/// of the panel's distance.
const FAR_MOST: f32 = 40.0;

/// Where the far pieces' anchor stands under the panel placed at `panel`
/// (the play space), for the eyes between at `eyes` and the far point at
/// `far` (both the play space): the panel grown about the eyes, so that a
/// piece seen from there covers what it covered, as far off as the point
/// stands beyond the panel's plane. Not nearer than the panel; on it with
/// no point, or the eyes behind it.
fn far_place(panel: &Transform, eyes: Vec3, far: Option<Vec3>) -> Transform {
    let to_local = panel.compute_affine().inverse();
    let e = to_local.transform_point3(eyes);
    let Some(t) = far.map(|far| to_local.transform_point3(far)) else {
        return Transform::default();
    };
    if e.z <= 1e-4 {
        return Transform::default();
    }
    let k = ((e.z - t.z) / e.z).clamp(1.0, FAR_MOST);
    Transform::from_translation(e * (1.0 - k)).with_scale(Vec3::splat(k))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A far piece covers, seen from between the eyes, what it covers on
    /// the panel, and stands at the far point's depth.
    #[test]
    fn a_far_piece_is_seen_where_the_panel_would_show_it_at_the_far_depth() {
        let panel = Transform::from_xyz(0.0, 1.5, -1.7)
            .with_rotation(Quat::from_rotation_y(0.3))
            .with_scale(Vec3::new(2.0, 1.125, 1.0));
        let eyes = Vec3::new(0.1, 1.6, 0.0);
        let far = panel.transform_point(Vec3::new(0.1, -0.2, -6.0));
        let anchor = far_place(&panel, eyes, Some(far));
        let on_panel = Vec3::new(0.3, 0.1, 0.0);
        let seen = |at: Vec3| (at - eyes).normalize();
        let pushed = panel.transform_point(anchor.transform_point(on_panel));
        assert!(seen(pushed).distance(seen(panel.transform_point(on_panel))) < 1e-4);
        // As deep as the far point along the panel's face.
        let normal = panel.rotation * Vec3::Z;
        assert!(((pushed - far).dot(normal)).abs() < 1e-3);
        // Nearer than the panel, on it; with none, on it.
        let near = panel.transform_point(Vec3::new(0.0, 0.0, 0.5));
        assert_eq!(far_place(&panel, eyes, Some(near)), Transform::default());
        assert_eq!(far_place(&panel, eyes, None), Transform::default());
    }

    #[test]
    fn the_pointer_holds_still_against_a_tremble_and_follows_a_move() {
        let mut steady = Steady::default();
        let dt = 1.0 / 90.0;
        let ahead = Vec3::NEG_Z;
        steady.step(ahead, dt, 1.0);
        // A tremble of half a degree back and forth at 8 Hz: the pointer
        // moves a small part of it.
        let mut most = 0.0_f32;
        for frame in 0..180 {
            let t = frame as f32 * dt;
            let tremble = (std::f32::consts::TAU * 8.0 * t).sin() * 0.5_f32.to_radians();
            let raw = Quat::from_rotation_y(tremble) * ahead;
            let now = steady.step(raw, dt, 1.0);
            if frame > 30 {
                most = most.max(now.angle_between(ahead));
            }
        }
        assert!(most < 0.1_f32.to_radians(), "{}", most.to_degrees());
        // A turn of 20 degrees: there within a quarter of a second.
        let turned = Quat::from_rotation_y(20.0_f32.to_radians()) * ahead;
        let mut now = ahead;
        for _ in 0..23 {
            now = steady.step(turned, dt, 1.0);
        }
        assert!(
            now.angle_between(turned) < 1.0_f32.to_radians(),
            "{}",
            now.angle_between(turned).to_degrees()
        );
        // At 0 the pointer is the aim.
        let mut raw = Steady::default();
        raw.step(ahead, dt, 0.0);
        let now = raw.step(turned, dt, 0.0);
        assert!(now.angle_between(turned) < 6.0_f32.to_radians());
    }

    #[test]
    fn a_turned_pieces_quad_is_turned() {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default()))
            .init_asset::<Mesh>()
            .init_asset::<Image>()
            .init_asset::<PanelMaterial>()
            .init_resource::<crate::VrTuning>()
            .add_systems(Update, (anchor, make).chain());
        app.world_mut()
            .spawn((XrTrackingRoot, Transform::default()));
        let piece = |yaw| Piece {
            size: Vec2::new(0.3, 0.2),
            yaw,
            ..Piece::whole(Handle::default())
        };
        app.insert_resource(VrPanel {
            pieces: vec![piece(0.5)],
            aspect: 1.78,
            shown: true,
            ..default()
        });
        app.update();
        let turned = |app: &mut App| {
            let mut quads = app.world_mut().query_filtered::<&Transform, With<Mesh3d>>();
            quads
                .iter(app.world())
                .map(|t| t.rotation.angle_between(Quat::IDENTITY))
                .fold(0.0f32, f32::max)
        };
        assert!(turned(&mut app) > 0.3, "{}", turned(&mut app));
        // Turned further in place (the same image).
        app.world_mut().resource_mut::<VrPanel>().pieces = vec![piece(1.0)];
        app.update();
        assert!(turned(&mut app) > 0.8, "{}", turned(&mut app));
    }

    #[test]
    fn a_turned_piece_turns_true_under_the_panels_stretch() {
        let width = 1.6;
        let piece = Piece {
            size: Vec2::new(0.3, 0.2),
            yaw: 0.5,
            ..Piece::whole(Handle::default())
        };
        let root = Mat4::from_scale(Vec3::new(width, width / 1.78, 1.0));
        let world = root * piece_place(&piece, 0, width).to_matrix();
        // Its right edge's middle: half the piece's width out (in metres),
        // turned 0.5 radians away from the viewer.
        let edge = world.transform_point3(Vec3::new(0.5, 0.0, 0.0));
        let half = 0.3 * width / 2.0;
        assert!((edge.length() - half).abs() < 1e-4, "{edge:?}");
        assert!((edge.z + half * 0.5f32.sin()).abs() < 1e-4, "{edge:?}");
    }

    #[test]
    fn the_panel_stays_until_the_head_turns_well_away() {
        let (yaw, toward) = follow(0.0, 0.0, 0.3, false);
        assert_eq!((yaw, toward), (0.0, 0.0));
        let (yaw, toward) = follow(0.0, 0.0, 0.9, false);
        assert_eq!(toward, 0.9);
        assert!(yaw > 0.0 && yaw < 0.9, "swings, not jumps: {yaw}");
    }

    #[test]
    fn swinging_settles_in_front_of_the_head() {
        let (mut yaw, mut toward) = (0.0, 0.0);
        for _ in 0..100 {
            (yaw, toward) = follow(yaw, toward, 1.2, false);
        }
        assert!((yaw - 1.2).abs() < 1e-3);
    }

    #[test]
    fn a_part_stands_where_it_stood_in_the_whole_moved_by_its_shift() {
        let image = Handle::<Image>::default();
        // The left third, pushed a fifth of the panel further left.
        let piece = Piece::part(
            image,
            Rect::new(0.0, 0.0, 1.0 / 3.0, 1.0),
            Vec2::new(-0.2, 0.0),
        );
        assert!((piece.at.x - (1.0 / 6.0 - 0.5 - 0.2)).abs() < 1e-6);
        assert!(piece.at.y.abs() < 1e-6);
        assert!((piece.size - Vec2::new(1.0 / 3.0, 1.0)).abs().max_element() < 1e-6);
        // The top tenth stands at the top.
        let top = Piece::part(Handle::default(), Rect::new(0.0, 0.0, 1.0, 0.1), Vec2::ZERO);
        assert!((top.at.y - 0.45).abs() < 1e-6);
    }

    #[test]
    fn a_quad_shows_its_part_of_the_image() {
        let mesh = piece_mesh(Rect::new(0.25, 0.5, 0.75, 1.0));
        let Some(bevy::mesh::VertexAttributeValues::Float32x2(uvs)) =
            mesh.attribute(Mesh::ATTRIBUTE_UV_0)
        else {
            panic!("no uvs");
        };
        let Some(bevy::mesh::VertexAttributeValues::Float32x3(corners)) =
            mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            panic!("no corners");
        };
        for (corner, uv) in corners.iter().zip(uvs) {
            // The top left corner (x < 0, y > 0) shows the part's top left.
            let want = [
                if corner[0] < 0.0 { 0.25 } else { 0.75 },
                if corner[1] > 0.0 { 0.5 } else { 1.0 },
            ];
            assert!((uv[0] - want[0]).abs() < 1e-6 && (uv[1] - want[1]).abs() < 1e-6);
        }
    }

    #[test]
    fn a_ray_meets_a_quad_where_it_points() {
        // A quad 2 m ahead (along -z), 1 m wide and 0.5 m tall.
        let place = GlobalTransform::from(
            Transform::from_xyz(0.0, 0.0, -2.0).with_scale(Vec3::new(1.0, 0.5, 1.0)),
        );
        let (hit, distance) = meets(&place, Vec3::ZERO, Vec3::NEG_Z).unwrap();
        assert!(hit.abs().max_element() < 1e-6);
        assert!((distance - 2.0).abs() < 1e-5);
        // Up and right: a quarter of the way to its top right corner.
        let toward = Vec3::new(0.25, 0.125, -2.0).normalize();
        let (hit, _) = meets(&place, Vec3::ZERO, toward).unwrap();
        assert!((hit - Vec2::new(0.25, 0.25)).abs().max_element() < 1e-5);
        // Past its edge, and behind.
        assert!(meets(&place, Vec3::ZERO, Vec3::new(1.0, 0.0, -1.0).normalize()).is_none());
        assert!(meets(&place, Vec3::ZERO, Vec3::Z).is_none());
    }

    #[test]
    fn a_menu_opening_puts_it_in_front_at_once() {
        assert_eq!(follow(0.0, 0.0, 0.3, true), (0.3, 0.3));
    }

    #[test]
    fn it_swings_the_short_way_across_behind() {
        let (yaw, toward) = follow(2.8, 2.8, -2.6, false);
        assert_eq!(toward, -2.6);
        // From 2.8 rad to -2.6 rad the short way is up through π.
        assert!(yaw > 2.8, "{yaw}");
    }
}
