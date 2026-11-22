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

use crate::{XrCamera, wrapped, yaw_of};

/// The render layer the panel is drawn on: give it to the eyes
/// (`XrCamera`), and to no other camera.
pub const PANEL_LAYER: usize = 20;

/// How far below the eyes the panel's middle is (metres); how far before
/// the head it hangs and how wide it is are the player's (`VrTuning`).
const BELOW: f32 = 0.1;

/// The head turned this far from the panel (radians, some 35 degrees)
/// brings it back in front; it swings there at `SWING` of the way a frame.
const FOLLOW: f32 = 0.6;
const SWING: f32 = 0.12;

/// A standard material drawn over everything: no depth test, no depth
/// written (as Bevy's forward decals turn the test off).
#[derive(Asset, AsBindGroup, Reflect, Debug, Clone, Default)]
pub struct OnTop {}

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
        _key: MaterialExtensionKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        if let Some(depth) = descriptor.depth_stencil.as_mut() {
            depth.depth_compare = Some(CompareFunction::Always);
            depth.depth_write_enabled = Some(false);
        }
        Ok(())
    }
}

type PanelMaterial = ExtendedMaterial<StandardMaterial, OnTop>;

fn on_top(base: StandardMaterial) -> PanelMaterial {
    ExtendedMaterial {
        base,
        extension: OnTop {},
    }
}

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
}

impl Piece {
    pub fn whole(image: Handle<Image>) -> Piece {
        Piece {
            image,
            uv: Rect::new(0.0, 0.0, 1.0, 1.0),
            at: Vec2::ZERO,
            size: Vec2::ONE,
            alpha: 1.0,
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
    pub aspect: f32,
    pub focus: bool,
    pub shown: bool,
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

fn piece_place(piece: &Piece, i: usize) -> Transform {
    // Each piece a millimetre nearer than the one before it.
    Transform::from_xyz(piece.at.x, piece.at.y, i as f32 * 0.001).with_scale(Vec3::new(
        piece.size.x,
        piece.size.y,
        1.0,
    ))
}

/// The panel's root, in the play space, and its quads.
#[derive(Component)]
struct Panel {
    quads: Vec<Quad>,
    /// A dark backing behind the images while the panel has focus (a menu
    /// open), so the screens read over a bright world.
    backing: Entity,
    /// Where it faces (radians, as `yaw_of`), and where it swings to.
    yaw: f32,
    toward: f32,
    focused: bool,
    placed: bool,
}

pub(crate) struct PanelPlugin;

impl Plugin for PanelPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<VrPanel>()
            .add_plugins(MaterialPlugin::<PanelMaterial>::default())
            .add_systems(
                PostUpdate,
                (make, rebind, place)
                    .chain()
                    .before(TransformSystems::Propagate)
                    .before(crate::FollowAnchor),
            );
    }
}

/// The quads for the panel's images, made (or remade) when they change.
fn make(
    mut commands: Commands,
    wanted: Res<VrPanel>,
    roots: Query<Entity, With<XrTrackingRoot>>,
    mut panels: Query<(Entity, &mut Panel)>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<PanelMaterial>>,
) {
    let Ok(root) = roots.single() else { return };
    let panel = match panels.single_mut() {
        Ok((entity, panel)) => Some((entity, panel)),
        Err(_) => None,
    };
    // The same images in the same order: the pieces moved or cut anew in
    // place.
    if let Some((_, current)) = &panel
        && current.quads.len() == wanted.pieces.len()
        && current
            .quads
            .iter()
            .zip(&wanted.pieces)
            .all(|(quad, piece)| quad.piece.image == piece.image)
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
            commands.entity(quad.entity).insert(piece_place(&piece, i));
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
                base_color: Color::linear_rgba(0.0, 0.0, 0.0, 0.7),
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
    let quads = wanted
        .pieces
        .iter()
        .enumerate()
        .map(|(i, piece)| {
            let material = materials.add(on_top(StandardMaterial {
                base_color: tint(piece.alpha),
                base_color_texture: Some(piece.image.clone()),
                unlit: true,
                alpha_mode: AlphaMode::Premultiplied,
                cull_mode: None,
                ..default()
            }));
            let mesh = meshes.add(piece_mesh(piece.uv));
            let entity = commands
                .spawn((
                    Mesh3d(mesh.clone()),
                    MeshMaterial3d(material.clone()),
                    ShowsImage {
                        image: piece.image.id(),
                        material: material.clone(),
                    },
                    piece_place(piece, i),
                    RenderLayers::layer(PANEL_LAYER),
                    ChildOf(entity),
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
        yaw: placed.0,
        toward: placed.0,
        focused: false,
        placed: placed.1,
    });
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

#[allow(clippy::type_complexity)]
fn place(
    wanted: Res<VrPanel>,
    eyes: Query<(&XrCamera, &Transform, Option<&RenderLayers>), Without<Panel>>,
    mut panels: Query<(&mut Panel, &mut Transform, &mut Visibility)>,
    mut backings: Query<&mut Visibility, (Without<Panel>, Without<XrCamera>)>,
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
    let (distance, width) = (tuning.panel_distance, tuning.panel_width);
    *place = Transform::from_translation(between + turn * Vec3::new(0.0, -BELOW, -distance))
        .with_rotation(turn)
        .with_scale(Vec3::new(width, width / aspect, 1.0));
    visibility.set_if_neq(if wanted.shown && !panel.quads.is_empty() {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    });
    if let Ok(mut backing) = backings.get_mut(panel.backing) {
        backing.set_if_neq(if wanted.focus {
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

#[cfg(test)]
mod tests {
    use super::*;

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
