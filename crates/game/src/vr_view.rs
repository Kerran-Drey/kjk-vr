//! The headset in play (`vr` feature).
//!
//! The play space stands at the scene camera, which in first person (F1)
//! is the player's eyes (in third person the headset floats at the chase
//! camera). It faces where the character faces whenever the camera cuts
//! (a load, an area's start, F1) or the runtime recentres (the Meta button
//! held), and otherwise turns only by the right stick's snap turn
//! (`vr::PlaySpace`).
//!
//! The head leads the character: what the headset turns each frame comes
//! into `Actions` as a pad's right stick would (`Actions::turn`), so the
//! view, and with it where the keys and the left stick walk, follows the
//! head. In first person the character's look is also drawn onto the
//! head's, its pitch too (where blasters aim), so nothing the game turns
//! on its own leaves them apart (`vr::keep_up`). The controllers play as a gamepad (`vr::VirtualPad`); while the
//! power wheel is open, the right stick is its pointer and does not
//! snap-turn.
//!
//! The mouse does not turn the character in VR: the window never holds the
//! cursor (`free_cursor`), and the mouse turns the view only while it does
//! (`sim_host::PlayerInput::read`). It would turn the character away from
//! the head, which nothing turns back.
//!
//! What the window shows flat over the world, the screens (menus, the
//! conversation) and the HUD, hangs on a panel before the head
//! (`vr::VrPanel`): the screens' own image (`ui_composite::UiComposite`)
//! over a copy of the HUD a camera of ours draws into an image of its own
//! (`VrHudCamera`, the HUD camera's view and layers each frame). The panel
//! comes in front of the head when a screen opens.
//!
//! The eyes draw as the window's cameras do (`scene::encoded_view`: encoded
//! values, no tonemapping), and see the panel's layer too.
//!
//! While a menu or a conversation is up, the right controller points and
//! its trigger clicks (`point_and_click`).
//!
//! A bark's bubble stands at the top middle of the view, not over its
//! speaker (`bubbles_in_place`); a conversation is laid out in one
//! left-aligned column (`talk_in_a_column`).
//!
//! The settings a player tunes are in `vr.ini` (`settings`).
//!
//! In first person the body is hidden and the weapons in hand hang from
//! the controllers; a gun in either hand aims its shots; an empty left
//! hand shows as the character's own (`own_hand`; none for a droid) and
//! casts the Force (`hands`).
//!
//! The controllers follow the agreed scheme (`scheme`): in play they press
//! the game's actions (grip layers, long presses, a Force slot for the
//! left hand and a slot for the right); a blade in the right hand swings
//! the way the controller swings (`swings`). While a menu or a
//! conversation has the pointer, A selects and B goes back (`layered`).
//!
//! The rooms' occlusion queries are off in a VR build (`room_queries`):
//! they are made from the window's camera, which the headset looks past.
//!
//! The headset's own views are not scene cameras (`SceneCamera` leaves
//! `XrCamera` out), so every view that reads "the" camera keeps reading the
//! window's.

use bevy::camera::RenderTarget;
use bevy::camera::visibility::RenderLayers;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureFormat};
use bevy::window::{CursorGrabMode, CursorOptions, PrimaryWindow};

mod belt;
mod body;
mod bolt_cones;
mod classic;
mod commlink;
mod coop;
mod draw_each;
mod draw_zones;
mod forearm;
mod gestures;
mod hands;
mod helmet;
mod own_hand;
mod powers;
mod quick;
mod remap;
mod scheme;
mod settings;
mod shoulders;
mod swings;
mod vitals;
mod waist;

use settings::VrSettings;

use crate::lifecycle_view::SceneCamera;
use crate::pad::Actions;

/// The rendering hub's material as the headset draws it: the own hands'
/// copies (`own_hand`) and the suit's see-through helmet (`helmet`). The
/// hub (`game_render`) gives it, as it gives the other views theirs
/// (`model_spawn::RenderHub`).
pub trait VrMaterial: crate::view_material::ViewMaterial {
    /// A see-through copy, `solid` of its alpha left: blended, with none of
    /// its old surface's flags (a shiny one's says its alpha is 1).
    fn glass(&self, solid: f32) -> Self;
}

/// The headset's view, drawn with the hub's material `M` (`VrMaterial`).
pub struct VrViewPlugin<M: VrMaterial>(std::marker::PhantomData<M>);

impl<M: VrMaterial> Default for VrViewPlugin<M> {
    fn default() -> Self {
        VrViewPlugin(std::marker::PhantomData)
    }
}

impl<M: VrMaterial> Plugin for VrViewPlugin<M> {
    fn build(&self, app: &mut App) {
        app.add_plugins((vr::VrPlugin, settings::VrSettingsPlugin))
            .add_systems(
                PreUpdate,
                into_actions
                    .in_set(crate::pad::Sampled)
                    .after(crate::pad::sample)
                    .after(vr::Turned),
            )
            .init_resource::<Theatre>()
            .init_resource::<PanelOver>()
            .add_systems(PostUpdate, window_mirror)
            .add_systems(
                PostUpdate,
                no_reticle
                    .after(crate::target_view::TargetViewProjected)
                    .before(crate::ui_view::Floated),
            )
            .add_systems(
                Last,
                log_timings
                    .run_if(|| std::env::var("KJK_GPU_TIMES").is_ok_and(|value| value == "1")),
            )
            .add_systems(
                Update,
                (
                    dress_eyes,
                    choose_eye_upscaling.before(light_eyes),
                    light_eyes,
                    mirror_eye_effects.after(light_eyes),
                    upscale_eyes.after(mirror_eye_effects),
                    theatre.before(feed_panel),
                    feed_panel,
                    vitals::vitals_on_arm.after(feed_panel),
                ),
            )
            .init_resource::<classic::ClassicVr>()
            .init_resource::<classic::ConfirmPulse>()
            .add_systems(PreUpdate, classic::watch.before(point_and_click))
            .add_systems(
                PostUpdate,
                classic::sight
                    .after(vr::PanelPointed)
                    .before(crate::target_view::TargetViewProjected),
            )
            .add_systems(PreUpdate, point_and_click.after(bevy::input::InputSystems))
            .add_systems(PreUpdate, layer_buttons.after(point_and_click))
            .init_resource::<commlink::Commlink>()
            .init_resource::<body::Pointing>()
            .configure_sets(PostUpdate, vr::HologramsPlaced.after(body::reach))
            .add_systems(
                Update,
                commlink::commlink.run_if(resource_exists::<vr::VirtualPad>),
            )
            .init_resource::<EyeUpscaling>()
            .add_systems(Update, (log_menus, headset_upscaling_note))
            .insert_resource(remap::SchemeFile::loaded())
            .init_resource::<remap::Listening>()
            .add_systems(
                Update,
                remap::remap
                    .after(crate::ui_view::Stepped)
                    .before(settings::Menu)
                    .before(crate::settings::apply),
            )
            .init_resource::<crate::pad::ShownAs>()
            .init_resource::<HudFlash>()
            .init_resource::<TriggerHeld>()
            .init_resource::<own_hand::HasOwnHand>()
            .init_resource::<body::BodyArms>()
            .init_resource::<body::LockNudge>()
            .init_resource::<hands::OwnClash>()
            .init_resource::<crate::cast::HeldAway>()
            .insert_resource(crate::minigame_view::HudSpread(1.0))
            .init_resource::<crate::minigame_view::SwoopSeat>()
            .init_resource::<crate::minigame_view::SeatAt>()
            .add_systems(
                PreUpdate,
                // In the set, so before the command is made (`sim_host`).
                force_gestures
                    .in_set(crate::hud_api::BarUsed)
                    .after(crate::hud_api::ActionBarUsed)
                    .after(gestures)
                    .run_if(resource_exists::<vr::VirtualPad>),
            )
            .init_resource::<crate::dialogue_view::ComputersKeepTheEyes>()
            .init_resource::<crate::immersive_talk::Immersive>()
            .add_systems(Update, (immersive_talks, helmet::helmet_glass::<M>))
            .init_resource::<crate::target_view::UseWhereStanding>()
            .init_resource::<crate::target_view::UsesLogged>()
            .init_resource::<helmet::Suit>()
            .init_resource::<ConsoleHold>()
            .insert_resource(crate::target_view::CycleHint(
                ui::icons::VR_CYCLE.map(String::from),
            ))
            .add_systems(
                Update,
                (
                    coop::tune_combat,
                    minigame_tuning,
                    no_pad_hints,
                    bolt_cones::bolt_cones,
                ),
            )
            .add_systems(
                Update,
                (coop::own_pose, coop::others_logged).run_if(resource_exists::<crate::coop::Coop>),
            )
            .init_resource::<hands::TwoHanded>()
            .init_resource::<hands::HeldPlaces>()
            .init_resource::<hands::GunLine>()
            .init_resource::<hands::AimTurn>()
            .init_resource::<crate::play_view::AimFromHand>()
            .init_resource::<crate::scene::BladesFollowHilts>()
            .init_resource::<crate::grenade_view::HeldInHand>()
            .add_systems(
                PreUpdate,
                gestures
                    .in_set(crate::pad::Sampled)
                    .after(play_scheme)
                    .run_if(resource_exists::<vr::VirtualPad>),
            )
            .add_systems(
                PreUpdate,
                play_scheme
                    .in_set(crate::pad::Sampled)
                    .after(into_actions)
                    .after(point_and_click),
            )
            .init_resource::<draw_zones::GripTaken>()
            .init_resource::<belt::Belt>()
            .init_resource::<gestures::Armed>()
            .init_resource::<crate::play_view::HandsCrossed>()
            .init_resource::<gestures::LastFist>()
            .init_resource::<belt::ItemUse>()
            .init_resource::<belt::Pictures>()
            .init_resource::<shoulders::Shoulders>()
            .init_resource::<crate::hud_api::BeltStock>()
            .init_resource::<crate::hud_api::QuickStock>()
            .init_resource::<quick::Quick>()
            .init_resource::<quick::Pictures>()
            .add_systems(
                PreUpdate,
                quick::quick
                    .in_set(crate::pad::Sampled)
                    .after(play_scheme)
                    .run_if(resource_exists::<vr::VirtualPad>),
            )
            .init_resource::<crate::grenade_view::OnBelt>()
            .add_systems(
                PreUpdate,
                belt::press_items
                    .in_set(crate::hud_api::BarUsed)
                    .after(crate::hud_api::ActionBarUsed)
                    .run_if(resource_exists::<vr::VirtualPad>),
            )
            .init_resource::<draw_each::Drawn>()
            .add_systems(
                PreUpdate,
                (
                    belt::belt,
                    shoulders::shoulders,
                    draw_zones::draw_zones,
                    draw_each::draw_each,
                )
                    .chain()
                    .in_set(crate::pad::Sampled)
                    .after(into_actions)
                    .before(play_scheme),
            )
            .add_systems(
                Update,
                (
                    bubbles_in_place.after(crate::bark_view::show),
                    talk_in_a_column.after(crate::dialogue_view::show),
                )
                    .before(crate::ui_view::Stepped),
            )
            .add_systems(
                Update,
                free_cursor
                    .after(crate::sim_host::grab_cursor)
                    .run_if(resource_exists::<vr::VirtualPad>),
            )
            .add_systems(
                PostUpdate,
                // After the play view placed the camera (`play_view::draw`,
                // which also says whose eyes it is): before it, the camera
                // still has the free camera's turn (`scene::fly`, in
                // `Update`), which never moves in play.
                (helmet::find_suit, anchor_to_camera)
                    .chain()
                    .after(crate::play_view::Drawn)
                    // A minigame places the camera at its rig after the play
                    // view placed it at the parked character's eyes.
                    .after(crate::minigame_view::draw)
                    .after(crate::play_view::OwnHeldSet)
                    .before(vr::FollowAnchor)
                    .before(TransformSystems::Propagate),
            )
            .add_systems(
                PostUpdate,
                // The other co-op players' tracked poses on their bodies,
                // after the game posed them (a flat game draws them too).
                coop::others_posed
                    .after(crate::play_view::OwnHeldSet)
                    .before(TransformSystems::Propagate)
                    .before(bevy::camera::visibility::VisibilitySystems::VisibilityPropagate)
                    .run_if(resource_exists::<crate::coop::Coop>),
            )
            .add_systems(
                PostUpdate,
                // The controllers placed in the play space, the weapons in
                // hand known, before the places and visibility propagate.
                (
                    body::find_arms.before(hands::hold),
                    hands::hold,
                    hands::own_clash_fx.after(hands::hold),
                    own_hand::own_hand::<M, 0>,
                    own_hand::own_hand::<M, 1>,
                    own_hand::hands_only::<M>.after(body::find_arms),
                    hands::feedback,
                    body::reach
                        .after(hands::hold)
                        .after(own_hand::own_hand::<M, 0>)
                        .after(own_hand::own_hand::<M, 1>),
                    body::uncull.after(body::find_arms),
                )
                    .after(crate::play_view::OwnHeldSet)
                    .after(vr::FollowAnchor)
                    .before(TransformSystems::Propagate)
                    .before(bevy::camera::visibility::VisibilitySystems::VisibilityPropagate)
                    .run_if(resource_exists::<vr::VirtualPad>),
            );
    }
}

/// The pad buttons the controllers play: in play none, the scheme
/// pressing the game's actions itself (`scheme`) and the pad's Start on a
/// tap of the menu button; while a menu or a conversation has the pointer,
/// the menu button is Start, A selects (South) and B goes back (East).
fn layered(pointing: bool) -> vr::VrBindings {
    let mut pad = vr::VrBindings::default();
    // In play the menu button is the scheme's (a tap the menu, a long
    // press the view: `scheme::Out::menu`).
    if !pointing {
        pad.0[vr::Control::Menu.index()] = None;
    }
    if pointing {
        pad.0[vr::Control::A.index()] = Some(GamepadButton::South);
        pad.0[vr::Control::B.index()] = Some(GamepadButton::East);
    }
    pad
}

/// After a menu opens, how long the controllers' going back (the menu
/// button's Start, B's East) waits: a press in that time does not close
/// the menu it just opened (a container's window gone at once, PS VR2
/// through SteamVR), however it came.
const MENU_GRACE_S: f32 = 0.75;

/// The going-back controls `MENU_GRACE_S` holds off.
const GOING_BACK: [vr::Control; 2] = [vr::Control::Menu, vr::Control::B];

/// `layered`, kept up every frame; for `MENU_GRACE_S` after a menu opens
/// the going-back controls press nothing, nor after until let go. An A
/// held as the pointer comes presses nothing until let go (`HeldOver`).
fn layer_buttons(
    (claim, classic): (Res<vr::PointerClaim>, Res<classic::ClassicVr>),
    listening: Res<remap::Listening>,
    open: Option<Res<crate::ui_view::UiOpen>>,
    controls: Res<vr::VrControls>,
    time: Res<Time<Real>>,
    mut bindings: ResMut<vr::VrBindings>,
    (mut grace, mut held_over): (Local<MenuGrace>, Local<HeldOver>),
) {
    // In Classic KOTOR combat's play the pointer is the right hand's,
    // and A and B are the scheme's (`classic`).
    let pointing = claim.0 && !classic.play;
    // The Controls page listening for a control: the press binds, and
    // presses nothing in the menu.
    let mut wanted = if listening.on() {
        vr::VrBindings([None; vr::Control::COUNT])
    } else {
        layered(pointing)
    };
    if held_over.step(pointing, controls.held(vr::Control::A)) {
        wanted.0[vr::Control::A.index()] = None;
    }
    for control in grace.step(
        open.is_some_and(|open| open.0),
        time.elapsed_secs(),
        |control| controls.held(control),
    ) {
        wanted.0[control.index()] = None;
    }
    if *bindings != wanted {
        *bindings = wanted;
    }
}

/// `layer_buttons`' hold on an A already down as a menu or a conversation
/// takes the pointer. With `use` bound to A (`scheme.ini`), the press that
/// opened a terminal also took the reply its list's cursor was on (the
/// first, or the one under the beam). Where that was "End Access", the
/// terminal closed at once: Kashyyyk's supply station (`kas22_droid1_01`),
/// whose offline page has no other reply. A page without replies only
/// skips, which the sim refuses for `dialogue.lines.skip_after_ms`, so
/// Dantooine's stayed open.
#[derive(Default)]
struct HeldOver {
    was_pointing: bool,
    blocked: bool,
}

impl HeldOver {
    /// Whether A presses nothing this frame: from the pointer's coming
    /// with A `held` until it is let go.
    fn step(&mut self, pointing: bool, held: bool) -> bool {
        if pointing && !self.was_pointing {
            self.blocked = true;
        }
        self.was_pointing = pointing;
        self.blocked &= pointing && held;
        self.blocked
    }
}

/// `layer_buttons`' hold on going back after a menu opens.
#[derive(Default)]
struct MenuGrace {
    was_open: bool,
    opened_at: f32,
    blocked: [bool; GOING_BACK.len()],
    said: [bool; GOING_BACK.len()],
}

impl MenuGrace {
    /// This frame's going-back controls held off: all of them for
    /// `MENU_GRACE_S` after a menu opened, then each until let go.
    fn step(
        &mut self,
        open: bool,
        now: f32,
        held: impl Fn(vr::Control) -> bool,
    ) -> Vec<vr::Control> {
        if open && !self.was_open {
            self.opened_at = now;
            self.blocked = [true; GOING_BACK.len()];
            self.said = [false; GOING_BACK.len()];
        }
        self.was_open = open;
        let mut off = Vec::new();
        for ((blocked, said), control) in self
            .blocked
            .iter_mut()
            .zip(self.said.iter_mut())
            .zip(GOING_BACK)
        {
            if !*blocked {
                continue;
            }
            let waiting = now - self.opened_at < MENU_GRACE_S;
            if !open || (!waiting && !held(control)) {
                *blocked = false;
                continue;
            }
            if held(control) && !*said {
                *said = true;
                info!(
                    "vr: {} held {:.2} s after a menu opened: it does not close it",
                    control.name(),
                    now - self.opened_at
                );
            }
            off.push(control);
        }
        off
    }
}

/// How fast the right stick turns and tilts the Hawk's turret at its edge
/// (degrees a second; up tilts up).
const TURRET_TURN: f32 = 90.0;

/// Whether the Hawk's turret has the view now (a minigame of
/// `Kind::Turret`).
fn in_turret(
    presented: Option<&crate::sim_host::PresentedSnapshot>,
    own: Option<&crate::sim_host::OwnSeat>,
    swap: Option<&crate::sim_host::SceneSwap>,
) -> bool {
    in_minigame(presented, own)
        && swap
            .and_then(|swap| swap.level.minigame())
            .is_some_and(|rules| rules.kind == sim::minigame::Kind::Turret)
}

/// The head's turn, as a pad's right stick's; the right stick as the power
/// wheel's pointer while it is open, which holds the snap turn, its
/// highlight always on the entry nearest the pointer (`Wheel::loose`). The left
/// trigger does not hold the aim (the shoulder camera's zoom and the
/// raised gun's tighter spread): the hands aim.
#[allow(clippy::type_complexity)]
fn into_actions(
    (turn, aimed): (Res<vr::HeadTurn>, Res<hands::AimTurn>),
    (time, presented, own, swap): (
        Res<Time>,
        Option<Res<crate::sim_host::PresentedSnapshot>>,
        Option<Res<crate::sim_host::OwnSeat>>,
        Option<Res<crate::sim_host::SceneSwap>>,
    ),
    sticks: Res<vr::VrSticks>,
    wheel: Option<ResMut<crate::hud_api::ActionWheelState>>,
    mut hold: ResMut<vr::SnapHold>,
    mut actions: ResMut<Actions>,
    classic: Res<classic::ClassicVr>,
) {
    // Classic KOTOR combat: the right stick's snap or smooth turn turns
    // KOTOR's camera rig, as a pad's right stick does there
    // (`combat_modes::read_rig_input`); the hands aim at nothing.
    if classic.on {
        actions.turn += turn.0;
        hold.0 = false;
        actions.set_held(crate::settings::Action::Aim, false);
        return;
    }
    actions.turn += turn.0 + aimed.0;
    // The Hawk's turret: the right stick turns and tilts the guns (the
    // view, which the turret follows), no snap turn meanwhile.
    let turret = in_turret(presented.as_deref(), own.as_deref(), swap.as_deref());
    if turret {
        let dt = time.delta_secs();
        actions.turn.x += sticks.right.x * TURRET_TURN * dt;
        actions.turn.y -= sticks.right.y * TURRET_TURN * dt;
    }
    actions.set_held(crate::settings::Action::Aim, false);
    // The wheel's highlight is the entry nearest its dot, held by no margin.
    let wheeling = wheel.is_some_and(|mut wheel| {
        if !wheel.loose {
            wheel.loose = true;
        }
        wheel.open
    });
    hold.0 = wheeling || turret;
    if wheeling && sticks.right != Vec2::ZERO {
        actions.aim = sticks.right;
    }
}

/// The game's reticle round the target (KOTOR's ring or square, on people
/// and things to use as on foes) only in Classic KOTOR combat: in a
/// headset under JA rules or Advanced Combat rules the hands and the
/// beam aim, and the ring floats on the HUD's panel away from what it is
/// round. After `target_view::project` places it, before the HUD draws.
fn no_reticle(classic: Res<classic::ClassicVr>, ui: Option<ResMut<crate::ui_view::Ui>>) {
    let Some(mut ui) = ui else {
        return;
    };
    if classic.on {
        return;
    }
    let drawn = ui.vm.reticle_fading.is_some()
        || ui.vm.target.as_ref().is_some_and(|target| target.reticle.is_some());
    if drawn {
        ui.vm.reticle_fading = None;
        if let Some(target) = ui.vm.target.as_mut() {
            target.reticle = None;
        }
    }
}

/// The controllers as the game's actions: the agreed scheme (`scheme`)
/// and, with a blade in the right hand in first person, its swings
/// (`swings`). The HUD's bar shows the active slot by its button.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn play_scheme(
    file: Res<remap::SchemeFile>,
    controls: Res<vr::VrControls>,
    claim: Res<vr::PointerClaim>,
    held: Option<Res<crate::play_view::OwnHeld>>,
    settings: Res<VrSettings>,
    (presented, own, swap, showing, ui): (
        Option<Res<crate::sim_host::PresentedSnapshot>>,
        Option<Res<crate::sim_host::OwnSeat>>,
        Option<Res<crate::sim_host::SceneSwap>>,
        Option<Res<crate::movie_view::Showing>>,
        Option<Res<crate::ui_view::Ui>>,
    ),
    time: Res<Time>,
    (heads, right_aims): (
        Query<&Transform, (With<vr::XrCamera>, Without<VrHudCamera>)>,
        Query<(&Transform, &vr::Tracked), With<vr::RightAim>>,
    ),
    mut actions: ResMut<Actions>,
    mut shown: ResMut<crate::pad::ShownAs>,
    (mut scheme, mut swing, mut loaded, mut across): (
        Local<scheme::Scheme>,
        Local<swings::Swing>,
        Local<u32>,
        ResMut<vr::SticksTaken>,
    ),
    (mut pad_held, mut start_left, mut skip_left): (ResMut<vr::PadHeld>, Local<f32>, Local<f32>),
    (mut flash, mut trigger): (ResMut<HudFlash>, ResMut<TriggerHeld>),
    (classic, open, pad_map, mut confirm): (
        Res<classic::ClassicVr>,
        Option<Res<crate::ui_view::UiOpen>>,
        Option<Res<crate::pad::PadMap>>,
        ResMut<classic::ConfirmPulse>,
    ),
    (grip_taken, belt, mut grenade, shoulders, drawn, aim, mut quick): (
        Res<draw_zones::GripTaken>,
        Res<belt::Belt>,
        ResMut<gestures::Armed>,
        Res<shoulders::Shoulders>,
        Res<draw_each::Drawn>,
        Option<ResMut<crate::sim_host::CameraAim>>,
        ResMut<quick::Quick>,
    ),
) {
    let dt = time.delta_secs();
    // Classic KOTOR combat in play: the right hand points (`classic`), and
    // the rest of the scheme plays all the same.
    let menu = open.is_some_and(|open| open.0);
    let talking = ui.as_deref().is_some_and(|ui| ui.vm.dialog.is_some());
    let classic_play = classic.on && !menu && !talking;
    // No game yet (the main menu): no bar.
    let kinds = presented
        .as_deref()
        .zip(own.as_deref())
        .zip(swap.as_deref())
        .and_then(|((presented, own), swap)| {
            let (_, sheet) = crate::cast::body_sheet(presented.0.current(), own.0, &swap.level)?;
            Some(
                sheet
                    .bar
                    .slots()
                    .map(|content| content.map(scheme::SlotKind::of)),
            )
        })
        .unwrap_or([None; sim::combat::bar::SLOTS]);
    if *loaded != file.changes {
        *loaded = file.changes;
        scheme.set_map(file.map.clone());
    }
    // The target's actions to choose among (the HUD's target box).
    let choices = ui.as_deref().is_some_and(|ui| {
        ui.vm
            .target
            .as_ref()
            .is_some_and(|target| target.actions.len() > 1 && !target.busy)
    });
    let context = scheme::Context {
        pointing: claim.0 && !classic_play,
        kinds,
        choices,
        classic: classic.on,
        grip_taken: [
            grip_taken.0[0] || belt.has_grip(0),
            grip_taken.0[1] || belt.has_grip(1) || belt.left_full(),
        ],
        left_gun: drawn.left_gun,
        picked: quick.picked.take(),
    };
    // A trigger pulled at a shoulder's button is that button's.
    let mut controls = *controls;
    for (hand, control) in [vr::Control::RightTrigger, vr::Control::LeftTrigger]
        .into_iter()
        .enumerate()
    {
        if shoulders.takes(hand) || belt.pulls(hand) {
            controls.leave_out(control);
        }
    }
    // A grenade in the left hand: the left trigger arms and throws it, and
    // the right one does not.
    let left_grenade = belt.side == 1 && belt.grenade;
    let left_throws = left_grenade && controls.held(vr::Control::LeftTrigger);
    if left_grenade {
        controls.leave_out(vr::Control::LeftTrigger);
    }
    let mut out = scheme.step(&controls, &context, dt);
    quick.asked = out.quick;
    quick.slot = scheme.slot;
    // A gun in the left hand is fired by the left trigger (`draw_each`),
    // but with the grip held, which has the quick wheel.
    let left_pulled = !context.pointing
        && !out.left_spent
        && !classic.on
        && controls.held(vr::Control::LeftTrigger)
        && !controls.held(vr::Control::LeftGrip);
    let attack = crate::settings::Action::Attack;
    // A medpac or a stim in the hand: no fist.
    // A grenade let go with the grip: the trigger counts as let go.
    if belt.let_go || left_grenade || (belt.holds.is_some() && belt.side == 0 && !drawn.left_gun) {
        out.held.retain(|action| *action != attack);
        out.pressed.retain(|action| *action != attack);
    }
    let (fires, off_fires) = draw_each::triggers(&drawn, out.held.contains(&attack), left_pulled);
    if fires != out.held.contains(&attack) {
        out.held.retain(|action| *action != attack);
        out.pressed.retain(|action| *action != attack);
        if fires {
            out.held.push(attack);
        }
    }
    if left_throws && !belt.let_go && !context.pointing && !menu {
        out.held.push(attack);
    }
    if let Some(mut aim) = aim {
        let bit = if off_fires { sim::holds::OFF_FIRE } else { 0 };
        if aim.1 & sim::holds::OFF_FIRE != bit {
            aim.1 = (aim.1 & !sim::holds::OFF_FIRE) | bit;
        }
    }
    if *across != out.sticks_taken {
        *across = out.sticks_taken;
    }
    // An armed grenade stays so with the trigger let go: its button is held
    // on for the player until the hand throws it, by letting go of the
    // trigger in a swing or of the grip (`gestures`).
    let pulled = out.held.contains(&attack);
    let thrown = grenade.pulled && !pulled && grenade.swings;
    if grenade.on && !pulled && !thrown && !belt.let_go && !context.pointing && !menu {
        out.held.push(attack);
    }
    grenade.pulled = pulled;
    trigger.0 = out.held.contains(&attack);
    for action in &out.held {
        actions.set_held(*action, true);
    }
    for action in &out.pressed {
        actions.set_pressed(*action);
    }
    // The target's action stepped on or back (`target_view` reads the
    // Next and Previous Interaction presses).
    match out.cycle.signum() {
        1 => actions.set_pressed(crate::settings::Action::NextInteraction),
        -1 => actions.set_pressed(crate::settings::Action::PreviousInteraction),
        _ => {}
    }
    if out.stepped {
        flash.bar = settings.bar_shown;
    }
    // A menu tap: the pad's Start held a moment, so the game sees it.
    if out.menu {
        *start_left = scheme::PULSE_S;
    }
    let start = *start_left > 0.0;
    *start_left -= dt;
    // A skips: a movie, or a line of a conversation the player has no
    // reply to pick in (a cutscene's), as a pad's A does (`movie_view`,
    // `dialogue_view`): the pad's A held a moment.
    let movie = showing.is_some_and(|showing| showing.0);
    let cutscene = presented
        .as_deref()
        .zip(own.as_deref())
        .and_then(|(presented, own)| presented.0.current().talk_for(own.0))
        .is_some_and(|talk| {
            !(talk.until_ms == u64::MAX
                && !talk.auto
                && !talk.replies.is_empty()
                && talk.chosen.is_none())
        });
    if (movie || cutscene) && controls.pressed(vr::Control::A) {
        *skip_left = scheme::PULSE_S;
    }
    let skip = *skip_left > 0.0;
    *skip_left -= dt;
    let mut wanted: Vec<GamepadButton> = match (start, skip) {
        (true, true) => vec![GamepadButton::Start, GamepadButton::South],
        (true, false) => vec![GamepadButton::Start],
        (false, true) => vec![GamepadButton::South],
        (false, false) => Vec::new(),
    };
    // Classic KOTOR combat's buttons (`scheme::Does::Pad`), with the pad's
    // modifier for KOTOR's menu by the portrait (`scheme::Does::PadShifted`).
    let modifier = out.shift.then(|| {
        pad_map
            .as_deref()
            .map_or(GamepadButton::LeftTrigger, crate::pad::PadMap::modifier)
    });
    // A double pull on an object: KOTOR's confirm (`classic::ConfirmPulse`).
    let confirming = confirm.0 > 0.0;
    if confirming {
        confirm.0 -= dt;
    }
    let confirm_button = confirming.then_some(GamepadButton::South);
    for button in modifier.iter().chain(&out.pad).chain(&confirm_button) {
        if !wanted.contains(button) {
            wanted.push(*button);
        }
    }
    if pad_held.0 != wanted {
        pad_held.0 = wanted;
    }
    let labels = scheme::slot_labels(scheme.slot, &scheme.map);
    if shown.0 != labels.0 {
        *shown = labels;
    }

    // Classic KOTOR combat: no blade's rules, no swings (the dice decide).
    if classic.on {
        return;
    }
    // A minigame: the right trigger (as the scheme has it) and A fire, a
    // swoop's gear shift; no blade's rules.
    if in_minigame(presented.as_deref(), own.as_deref()) {
        if controls.held(vr::Control::A) {
            actions.set_held(crate::settings::Action::Attack, true);
        }
        if controls.pressed(vr::Control::A) {
            actions.set_pressed(crate::settings::Action::Attack);
        }
        return;
    }
    // A grenade readied: the right trigger throws it (`gestures`), whatever
    // is in hand.
    let fighter = presented
        .as_deref()
        .zip(own.as_deref())
        .and_then(|(presented, own)| presented.0.current().body(own.0)?.fighter.as_ref());
    let readied = fighter.is_some_and(|f| f.pack.readied == sim::combat::items::Readied::On);
    // In a lock the right trigger presses to push it, as the mouse does.
    let locked = fighter.is_some_and(|f| f.saber.lock.is_some());
    // A blade in the right hand, in first person: its swings.
    let blade = !readied
        && held.as_ref().is_some_and(|held| {
            held.body.is_some() && held.hands[0].is_some_and(|in_hand| in_hand.gun.is_none())
        });
    // 1:1 blades cut where they are held: no attack of the character's own
    // (the right trigger's or a swing's) with a blade in the right hand.
    // Unlit, the right trigger held lights it (the sim drops a lit tracked
    // blade's attack, `world::command`): held, not pressed only, so a staff
    // whose draw waits a moment still lights.
    let lit = fighter.is_some_and(|f| f.saber.on);
    if blade && settings.one_to_one >= 0.5 && !locked {
        if lit {
            actions.set_held(crate::settings::Action::Attack, false);
        }
        return;
    }
    let at = right_aims
        .iter()
        .find(|(_, tracked)| tracked.0)
        .map(|(place, _)| place.translation)
        .filter(|_| blade && !claim.0);
    let forward = heads
        .iter()
        .map(|head| head.rotation * Vec3::NEG_Z)
        .sum::<Vec3>();
    if let Some((keys, starts)) = swing.step(at, forward, dt, settings.swing_speed) {
        for action in swings::swing_actions(keys) {
            actions.set_held(action, true);
        }
        if starts {
            actions.set_pressed(crate::settings::Action::Attack);
        }
    }
}

/// How long a power the Force button casts is held down for a gesture
/// (seconds): long enough for the sim to see it.
const GESTURE_HOLD_S: f32 = 0.3;

/// The Force gestures (`gesture_*` in `vr.ini`, `powers`): the left stick
/// held in and the left hand moved `gesture_distance` forward, back, left,
/// right, up or down (as the head faces) casts that way's power: the best
/// of its family the character can use, or the very one named with `!`.
/// Once a press; a power the Force button casts (a push, a grip) is held
/// down a moment as the bar's would be, any other goes as the bar's cast,
/// at the target for a hostile one.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn force_gestures(
    (settings, ways, controls): (
        Res<VrSettings>,
        Res<settings::ForceGestures>,
        Res<vr::VrControls>,
    ),
    (presented, own, swap, targeted, gesture_cast): (
        Option<Res<crate::sim_host::PresentedSnapshot>>,
        Option<Res<crate::sim_host::OwnSeat>>,
        Option<Res<crate::sim_host::SceneSwap>>,
        Option<Res<crate::target_view::Targeted>>,
        Option<Res<crate::hud_api::GestureCast>>,
    ),
    (claim, open, classic): (
        Res<vr::PointerClaim>,
        Option<Res<crate::ui_view::UiOpen>>,
        Res<classic::ClassicVr>,
    ),
    lefts: Query<(&Transform, &vr::Tracked), With<vr::LeftAim>>,
    eyes: Query<(&vr::XrCamera, &Transform)>,
    (mut bar_use, outgoing, mut haptics): (
        ResMut<crate::hud_api::BarUse>,
        Option<ResMut<crate::loot::Outgoing>>,
        ResMut<vr::VrHaptics>,
    ),
    time: Res<Time>,
    (mut start, mut fired, mut holding): (
        Local<Option<Vec3>>,
        Local<bool>,
        Local<Option<(u16, f32)>>,
    ),
) {
    let dt = time.delta_secs();
    if let Some((row, left)) = *holding {
        bar_use.force = Some(row);
        bar_use.buttons |= sim::buttons::FORCE_POWER;
        *holding = (left > dt).then_some((row, left - dt));
    }
    // Classic KOTOR combat: no gestures (its left stick click pauses).
    let menu = claim.0 || open.is_some_and(|open| open.0) || classic.on;
    let hand = lefts
        .iter()
        .next()
        .filter(|(_, tracked)| tracked.0)
        .map(|(place, _)| place.translation);
    let held = settings.force_gestures >= 0.5
        && !menu
        && controls.held(vr::Control::LeftStickClick)
        && hand.is_some();
    if !held {
        *start = None;
        *fired = false;
        return;
    }
    let Some(hand) = hand else { return };
    let Some(from) = *start else {
        *start = Some(hand);
        return;
    };
    let moved = hand - from;
    if *fired || moved.length() < settings.gesture_distance {
        return;
    }
    *fired = true;
    // The way, as the head faces (level).
    let facing = eyes
        .iter()
        .min_by_key(|(eye, _)| eye.0)
        .map(|(_, place)| place.rotation * Vec3::NEG_Z)
        .map(|ahead| Vec3::new(ahead.x, 0.0, ahead.z).normalize_or(Vec3::NEG_Z))
        .unwrap_or(Vec3::NEG_Z);
    let side = facing.cross(Vec3::Y);
    let (ahead, across, up) = (moved.dot(facing), moved.dot(side), moved.y);
    let way = if up.abs() >= ahead.abs() && up.abs() >= across.abs() {
        if up > 0.0 { 4 } else { 5 }
    } else if ahead.abs() >= across.abs() {
        if ahead > 0.0 { 0 } else { 1 }
    } else if across < 0.0 {
        2
    } else {
        3
    };
    let names = ["forward", "back", "left", "right", "up", "down"];
    let Some(named) = powers::named(&ways.ways[way]) else {
        info!(
            "vr: a Force gesture {}: no power named ({:?})",
            names[way], ways.ways[way]
        );
        return;
    };
    let (Some(presented), Some(own), Some(swap)) = (presented, own, swap) else {
        return;
    };
    let snapshot = presented.0.current();
    let cast = gesture_cast.as_deref().and_then(|cast| {
        (cast.0)(snapshot, own.0, &swap.level, targeted.as_deref(), &named.rows)
    });
    let Some((row, by_button, target)) = cast else {
        info!(
            "vr: a Force gesture {}: none of {:?} usable",
            names[way], named.rows
        );
        return;
    };
    if by_button {
        *holding = Some((row, GESTURE_HOLD_S));
        bar_use.force = Some(row);
        bar_use.buttons |= sim::buttons::FORCE_POWER;
    } else if let (Some(target), Some(mut outgoing)) = (target, outgoing) {
        outgoing.0.push(sim::action::Action::Cast { row, target });
    } else {
        info!(
            "vr: a Force gesture {}: power {row} has no target",
            names[way]
        );
        return;
    }
    info!("vr: a Force gesture {} casts power {row}", names[way]);
    if settings.hit_rumble > 0.0 {
        haptics.0.push(vr::Pulse {
            hand: 1,
            amplitude: settings.hit_rumble,
            seconds: 0.08,
        });
    }
}

/// A swing sound's length before the bank has said it (seconds).
const UNKNOWN_SWING_S: f32 = 0.6;

/// Whether the right trigger is held as the play scheme read it this
/// frame (its attack, whether or not a 1:1 blade passes it on).
#[derive(Resource, Default)]
struct TriggerHeld(bool);

/// What the hands' motion does beyond cutting (`gestures`): a held
/// lightsaber's swing sound, and the throws of a lightsaber or a grenade
/// by a swing with the right trigger held.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn gestures(
    settings: Res<VrSettings>,
    trigger: Res<TriggerHeld>,
    held: Option<Res<crate::play_view::OwnHeld>>,
    (presented, own, open, swap): (
        Option<Res<crate::sim_host::PresentedSnapshot>>,
        Option<Res<crate::sim_host::OwnSeat>>,
        Option<Res<crate::ui_view::UiOpen>>,
        Option<Res<crate::sim_host::SceneSwap>>,
    ),
    (claim, classic, belt, mut grenade, aim, drawn, kotor): (
        Res<vr::PointerClaim>,
        Res<classic::ClassicVr>,
        Res<belt::Belt>,
        ResMut<gestures::Armed>,
        Option<Res<crate::play_view::Aim>>,
        Option<Res<crate::scene::DrawnBlades>>,
        Option<Res<crate::weapon_sounds::WeaponSounds>>,
    ),
    hands: Query<
        (
            &Transform,
            &GlobalTransform,
            &vr::Tracked,
            Has<vr::RightAim>,
        ),
        Or<(With<vr::RightAim>, With<vr::LeftAim>)>,
    >,
    grips: Query<
        (Entity, &GlobalTransform, &vr::Tracked, Has<vr::RightGrip>),
        Or<(With<vr::RightGrip>, With<vr::LeftGrip>)>,
    >,
    (mut camera_aim, cues, grenade_hand, mut haptics, lengths): (
        Option<ResMut<crate::sim_host::CameraAim>>,
        Option<ResMut<crate::sound::Cues>>,
        Option<ResMut<crate::grenade_view::HeldInHand>>,
        ResMut<vr::VrHaptics>,
        Option<ResMut<crate::sound::ClipLengths>>,
    ),
    (body_arms, bones, mut last_fist, each): (
        Res<body::BodyArms>,
        Query<&GlobalTransform>,
        ResMut<gestures::LastFist>,
        Res<draw_each::Drawn>,
    ),
    time: Res<Time>,
    (mut motion, mut other_motion, mut threw, mut tips, mut whooshes): (
        Local<gestures::Motion>,
        Local<gestures::Motion>,
        Local<usize>,
        Local<[gestures::Motion; 2]>,
        Local<[gestures::Whoosh; 2]>,
    ),
    (mut throw, mut left, mut rolled, mut primed_s, mut held_out): (
        Local<gestures::Throw>,
        Local<(f32, f32)>,
        Local<u32>,
        Local<f32>,
        Local<bool>,
    ),
) {
    let dt = time.delta_secs();
    let menu = claim.0 || open.is_some_and(|open| open.0);
    let (who, in_hands) = held.map_or((None, [None; 2]), |held| {
        (held.who.filter(|_| held.body.is_some()), held.hands)
    });
    let mut places = [None; 2];
    for (local, global, tracked, right) in &hands {
        if tracked.0 {
            places[usize::from(!right)] = Some((*local, *global));
        }
    }
    let snapshot = presented.as_deref().map(|presented| presented.0.current());
    let fighter = snapshot
        .zip(own.as_deref())
        .and_then(|(snapshot, own)| snapshot.body(own.0)?.fighter.as_ref());
    let readied = fighter.is_some_and(|f| f.pack.readied == sim::combat::items::Readied::On);

    // A lock: the blades grind (a low rumble), each press of the trigger
    // pushes (a strong one).
    if fighter.is_some_and(|f| f.saber.lock.is_some()) && settings.hit_rumble > 0.0 {
        let pressed = trigger.0 && !throw.held();
        let amplitude = if pressed {
            settings.hit_rumble
        } else {
            settings.hit_rumble * 0.3
        };
        haptics.0.push(vr::Pulse {
            hand: 0,
            amplitude,
            seconds: dt.max(0.02) * 1.5,
        });
    }

    // A readied grenade in the hand (`grenade_view` draws it there, and
    // launches a throw from there): the right one, or the left one that took
    // it from the belt.
    let side = grenade.side;
    if let Some(mut grenade_hand) = grenade_hand {
        let to_game = crate::scene::game_to_bevy().inverse();
        // With the body shown, in its hand where weapons hang (its
        // `rhand` hook, as the arm reached last frame; else its hand bone);
        // else at the controller.
        // Hung from the hook itself (`grenade_view`), so it moves with the
        // hand as the arm is posed this frame.
        let body_hand = body_arms.arms.filter(|_| body_arms.shown).and_then(|both| {
            let bone = both[side].hook.unwrap_or(both[side].hand);
            let (size, turn, at) = bones.get(bone).ok()?.to_scale_rotation_translation();
            // `grenade_out` out of the palm: on from the hand bone
            // through its hook, in the hook's own frame.
            let hook = both[side].hook.map(|hook| {
                let out = bones
                        .get(both[side].hand)
                        .ok()
                        .and_then(|hand| (at - hand.translation()).try_normalize())
                        .map_or(Vec3::ZERO, |way| {
                            turn.inverse() * way * settings.grenade_out / size.x.max(1e-3)
                        })
                        // And `grenade_side` along the hook's own X (off the
                        // palm's face; the left hook's X runs into it).
                        + Vec3::X * if side == 0 { 1.0 } else { -1.0 } * settings.grenade_side
                            / size.x.max(1e-3);
                (hook, out)
            });
            Some((at, turn, hook))
        });
        let wanted = who.filter(|_| !menu).and_then(|who| {
            if let Some((at, turn, hook)) = body_hand {
                return Some((who, to_game * at, to_game * turn, hook));
            }
            let (entity, grip, tracked, _) =
                grips.iter().find(|(.., right)| *right == (side == 0))?;
            tracked.0.then(|| {
                let (size, turn, at) = grip.to_scale_rotation_translation();
                // Held in the fist, a little out of the palm; hung from the
                // grip pose itself, so it moves with the controller in the
                // same frame (not a frame behind, placed in the scene).
                let off = Vec3::new(0.0, 0.0, -0.04);
                let at = at + turn * off;
                let hung = (entity, off / size.x.max(1e-3));
                (who, to_game * at, to_game * turn, Some(hung))
            })
        });
        if grenade_hand.0 != wanted {
            grenade_hand.0 = wanted;
        }
    }

    // The swing sounds: each hand's lit lightsaber or melee weapon, by its
    // tip in the play space (so walking and turning are not swings).
    let saber_lit = |n: usize| {
        let spec = in_hands[n]?.blade_spec?;
        let [from, tip] = (*drawn.as_deref()?.0.get(spec)?)?;
        (from.distance(tip) >= 0.3).then_some(())
    };
    // Which sound a hand's swing makes: a saber's (`None`) or a melee
    // weapon's, its `weaponsounds.2da` row.
    let swings = |n: usize| -> Option<Option<usize>> {
        let in_hand = in_hands[n]?;
        if in_hand.gun.is_some() || readied {
            return None;
        }
        if in_hand.blade_spec.is_some() {
            return saber_lit(n).map(|()| None);
        }
        let (snapshot, swap, kotor) = (snapshot?, swap.as_deref()?, kotor.as_deref()?);
        let body = snapshot.body(own.as_deref()?.0)?;
        let objects = sim::Instances::in_snapshot(&swap.level, snapshot);
        Some(Some(kotor.row(body, snapshot, &objects)?))
    };
    let blade_way = Quat::from_rotation_x(settings.saber_angle.to_radians()) * Vec3::NEG_Z;
    // Both hands bare: they fight as they really move, while the right
    // trigger is held (`sim::holds::OWN_FISTS`).
    let fists = in_hands.iter().all(Option::is_none)
        && who.is_some()
        && !menu
        && !readied
        && settings.one_to_one >= 0.5
        && !classic.on;
    let mut punches = [None; 2];
    let mut heard = Vec::new();
    for n in 0..2 {
        let sound = places[n]
            .filter(|_| who.is_some() && !menu)
            .and_then(|_| if fists { Some(Some(0)) } else { swings(n) });
        let tip = places[n].filter(|_| sound.is_some()).map(|(local, _)| {
            let out = if fists { Vec3::ZERO } else { blade_way };
            local.translation + local.rotation * out
        });
        let velocity = tips[n].step(tip, dt);
        let (start, distance) = if fists {
            (gestures::FIST_SPEED, gestures::FIST_SWING_M)
        } else {
            (settings.swing_sound, settings.swing_sound_distance)
        };
        let swinging = whooshes[n].swinging();
        let mut swung = whooshes[n].step(velocity, start, distance, dt);
        if fists {
            // Each swing's, heard or not.
            if trigger.0 && !swinging && whooshes[n].swinging() {
                last_fist.0 = n;
            }
            swung = swung.filter(|_| trigger.0 && settings.swing_sound > 0.0);
            // Into the world's axes: the play space's turn.
            punches[n] = (places[n].zip(velocity))
                .filter(|_| trigger.0 && whooshes[n].swinging())
                .map(|((local, global), velocity)| {
                    let turn = global.rotation() * local.rotation.inverse();
                    (global.translation(), turn * velocity)
                });
        }
        if let (Some(speed), Some((_, global)), Some(sound)) = (swung, places[n], sound) {
            heard.push((n, global.translation(), sound, speed));
        }
    }
    if let (Some(mut cues), Some(snapshot), Some(who), Some(mut lengths)) =
        (cues, snapshot, who, lengths)
    {
        let to_game = crate::scene::game_to_bevy().inverse();
        for (n, at, sound, speed) in heard {
            // The sounds this blade swings with: a saber's eight, a melee
            // weapon's short and long ones.
            let pool: Vec<String> = match sound {
                None => (1..=8)
                    .map(|n| format!("sound/weapons/saber/saberhup{n}.wav"))
                    .collect(),
                Some(row) => kotor
                    .as_deref()
                    .map_or_else(Vec::new, |kotor| kotor.swings(row)),
            };
            let seconds: Vec<f32> = pool
                .iter()
                .map(|name| match lengths.known.get(name) {
                    Some(seconds) => *seconds,
                    None => {
                        lengths.wanted.insert(name.clone());
                        UNKNOWN_SWING_S
                    }
                })
                .collect();
            *rolled = rolled.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            let roll = ((*rolled >> 16) % 1000) as f32 / 1000.0;
            let Some(at_pool) = gestures::by_speed(&seconds, speed, settings.swing_sound, roll)
            else {
                continue;
            };
            // Played whole: nothing else in its slot cuts it, and no swing
            // sounds over it (`Whoosh::busy`).
            // A melee weapon's sounds are short: a rest after each
            // (`melee_sound_gap`) keeps it from sounding every flick, and a
            // fist (`fist_sound_gap`), over whose sound the other hand's is
            // not heard either.
            let gap = if fists {
                let other = &mut whooshes[1 - n].busy;
                *other = other.max(seconds[at_pool]);
                settings.fist_sound_gap
            } else if sound.is_some() {
                settings.melee_sound_gap
            } else {
                settings.saber_sound_gap
            };
            whooshes[n].busy = seconds[at_pool] + gap;
            cues.0.push(crate::sound::Cue {
                entity: Some(who),
                channel: audio::Channel::Auto,
                follows: true,
                ..crate::sound::Cue::at(
                    pool[at_pool].clone(),
                    to_game * at / asset_ja::UNIT,
                    snapshot.time_ms as f32,
                )
            });
        }
    }

    if let Some(camera_aim) = camera_aim.as_mut() {
        let bit = if fists { sim::holds::OWN_FISTS } else { 0 };
        if camera_aim.1 & sim::holds::OWN_FISTS != bit {
            camera_aim.1 = (camera_aim.1 & !sim::holds::OWN_FISTS) | bit;
        }
        if fists {
            let crosshair = aim.as_deref().and_then(|aim| aim.0).map(|look| look.from);
            camera_aim.3 = punches.map(|punch| {
                let ((at, way), crosshair) = punch.zip(crosshair)?;
                Some(hands::hand_aim(at, way, crosshair))
            });
        }
    }

    // The throws: the hand's swing as its trigger is let go: the right one's,
    // or the left one's with a grenade in it.
    // A lightsaber flies from the hand that holds the sim's main weapon: the
    // left one with that alone, or with the two crossed (`draw_each`). Then
    // the other hand's swing throws it too: players throw with either.
    let main = usize::from(each.left_alone() || each.both_crossed());
    let throws = if readied { side } else { main };
    if std::mem::replace(&mut *threw, throws) != throws {
        *motion = gestures::Motion::default();
    }
    let right = places[throws].filter(|_| who.is_some() && !menu);
    let velocity = motion.step(right.map(|(local, _)| local.translation), dt);
    let other = places[1 - throws].filter(|_| {
        !readied && who.is_some() && !menu && each.both_crossed()
    });
    let other = other_motion.step(other.map(|(local, _)| local.translation), dt);
    let velocity = match (velocity, other) {
        (Some(one), Some(other)) if other.length() > one.length() => Some(other),
        _ => velocity,
    };
    let swing = throw.step(trigger.0, velocity, dt);
    // A grenade is armed once the trigger was held `ARM_S`, and stays so
    // until it is thrown or put back; the hand feels both.
    let by_swing = readied && settings.grenade_full_speed > 0.0 && !belt.stows;
    let held_for = *primed_s;
    let holds = trigger.0 && by_swing && right.is_some();
    *primed_s = if holds { held_for + dt } else { 0.0 };
    let was_armed = grenade.on;
    grenade.on = by_swing && (was_armed || *primed_s >= gestures::ARM_S);
    grenade.swings = throw.swings();
    let cue = if holds && held_for == 0.0 && !was_armed {
        Some((0.25, 0.03))
    } else {
        (grenade.on && !was_armed).then_some((0.9, 0.1))
    };
    if let Some((amplitude, seconds)) = cue {
        haptics.0.push(vr::Pulse {
            hand: throws,
            amplitude,
            seconds,
        });
    }
    let saber = in_hands[main].is_some_and(|in_hand| in_hand.blade_spec.is_some());
    let send_left = &mut left.1;
    if let (Some(swing), Some((local, global))) = (swing, right) {
        // Into the world's axes: the play space's turn.
        let turn = global.rotation() * local.rotation.inverse();
        let swing = gestures::Swing {
            fastest: turn * swing.fastest,
            release: turn * swing.release,
            grenade: turn * swing.grenade,
        };
        if by_swing {
            let crosshair = aim.as_deref().and_then(|aim| aim.0).map(|look| look.from);
            let (way, strength) = gestures::grenade_throw(
                swing.grenade,
                (settings.grenade_full_speed, settings.grenade_most),
            );
            // Not armed yet: it stays in the hand (no strength).
            let armed = std::mem::take(&mut grenade.on);
            let sent = match (strength * 255.0).round() as u8 {
                strength if armed => strength.max(1),
                _ => 0,
            };
            if let (Some(mut camera_aim), Some(crosshair)) = (camera_aim, crosshair) {
                camera_aim.4 = Some(sim::Throw {
                    aim: hands::hand_aim(global.translation(), way, crosshair),
                    strength: sent,
                });
                *send_left = gestures::THROW_SEND_S;
            }
            info!(
                "vr: a grenade let go after {held_for:.2} s by the {}, armed: {armed}: thrown by {:.1} m/s, way {way:?}, strength {sent} of 255; as it let go {:?}",
                if belt.let_go { "grip" } else { "trigger" },
                swing.grenade.length(),
                swing.release,
            );
        } else if saber
            && !readied
            && settings.one_to_one >= 0.5
            && gestures::throws_saber(swing.fastest, settings.saber_throw_speed)
        {
            // Thrown as the sim's gesture throw (`Command::throw`, no
            // grenade readied): any lightsaber, a staff with both blades.
            // It flies where the head looks (the swing goes sideways),
            // lifted by `saber_throw_lift`: the gaze is most often a little
            // down, on the floor ahead. The sim flies it straight along
            // that way, unsteered (`world::sabers`).
            let look = aim.as_deref().and_then(|aim| aim.0);
            if let (Some(mut camera_aim), Some(look)) = (camera_aim, look) {
                let gaze = crate::scene::game_to_bevy() * Vec3::from_array(look.forward);
                let way = lifted(gaze.normalize_or(Vec3::NEG_Z), settings.saber_throw_lift);
                camera_aim.4 = Some(sim::Throw {
                    aim: hands::hand_aim(global.translation(), way, look.from),
                    strength: u8::MAX,
                });
                *send_left = gestures::THROW_SEND_S;
            }
            info!(
                "vr: a lightsaber thrown by a swing of {:.1} m/s",
                swing.fastest.length()
            );
        }
        return;
    }
    // While a grenade is in the hand, the sim knows that only the hand throws
    // it: with some strength it is armed, with none it is not (and a menu
    // that takes the trigger throws nothing).
    if by_swing && *send_left <= 0.0 {
        let look = aim.as_deref().and_then(|aim| aim.0);
        if let (Some(camera_aim), Some(look)) = (camera_aim.as_mut(), look) {
            let at = right.map_or(Vec3::ZERO, |(_, global)| global.translation());
            camera_aim.4 = Some(sim::Throw {
                aim: hands::hand_aim(at, Vec3::NEG_Y, look.from),
                strength: u8::from(grenade.on && holds),
            });
            *held_out = true;
        }
        return;
    }
    if std::mem::take(&mut *held_out) && *send_left <= 0.0 {
        *send_left = f32::EPSILON;
    }
    if *send_left > 0.0 {
        *send_left -= dt;
        if *send_left <= 0.0
            && let Some(mut camera_aim) = camera_aim
        {
            camera_aim.4 = None;
        }
    }
}

/// `way` turned `degrees` upward (Bevy's +Y), its heading kept, short of
/// straight up or down. A way straight up or down is kept.
fn lifted(way: Vec3, degrees: f32) -> Vec3 {
    let flat = Vec3::new(way.x, 0.0, way.z);
    let Some(ahead) = flat.try_normalize() else {
        return way;
    };
    let pitch = (way.y.clamp(-1.0, 1.0).asin() + degrees.to_radians())
        .clamp(-89f32.to_radians(), 89f32.to_radians());
    ahead * pitch.cos() + Vec3::Y * pitch.sin()
}

/// The flat view on the panel, the world around black (`theatre`): what
/// it shows now, and the image our camera draws it into.
#[derive(Resource, Default)]
struct Theatre {
    on: bool,
    image: Option<Handle<Image>>,
    /// The eyes' clear colour while they see the world, kept while they
    /// clear to black.
    kept: Option<ClearColorConfig>,
    /// The world hidden while an area loads (logged as it changes).
    dark: bool,
}

/// Our camera drawing the theatre's view into its image.
#[derive(Component)]
struct VrTheatreCamera;

/// A movie, or (with `flat_scenes`) a conversation or cutscene that takes
/// the camera from the character's eyes, shows flat on the panel as the
/// window shows it, the world around black, as the main menu: our camera
/// copies the movie's camera or the scene's into an image the panel shows
/// whole, and the eyes see only the panel's layer meanwhile.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn theatre(
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    (settings, anchor, taken, showing): (
        Res<VrSettings>,
        Res<vr::VrAnchor>,
        Option<Res<crate::play_view::CameraTaken>>,
        Option<Res<crate::movie_view::Showing>>,
    ),
    (presented, own, loading, hold): (
        Option<Res<crate::sim_host::PresentedSnapshot>>,
        Option<Res<crate::sim_host::OwnSeat>>,
        Option<Res<crate::sim_host::Loading>>,
        Option<Res<crate::lifecycle_view::SceneHold>>,
    ),
    movies: Query<
        (&Projection, &Transform, &RenderLayers),
        (
            With<crate::movie_view::MovieCamera>,
            Without<VrTheatreCamera>,
            Without<vr::XrCamera>,
        ),
    >,
    scenes: Query<
        (&Projection, &Transform, Option<&RenderLayers>),
        (
            With<Camera3d>,
            Without<crate::lifecycle_view::OverlayCamera>,
            Without<vr::XrCamera>,
            Without<VrTheatreCamera>,
        ),
    >,
    mut ours: Query<
        (
            &mut Camera,
            &mut Projection,
            &mut Transform,
            &mut RenderLayers,
        ),
        (With<VrTheatreCamera>, Without<vr::XrCamera>),
    >,
    mut eyes: Query<
        (&mut RenderLayers, &mut Camera),
        (
            With<vr::XrCamera>,
            Without<VrTheatreCamera>,
            Without<PanelEye>,
        ),
    >,
    windows: Query<&Window, With<PrimaryWindow>>,
    (mut theatre, over): (ResMut<Theatre>, Res<PanelOver>),
) {
    let movie = showing.is_some_and(|showing| showing.0);
    let minigame = in_minigame(presented.as_deref(), own.as_deref());
    // A terminal's camera feed (`CameraTaken::1`): the window's view on the
    // console, the world round it as it is.
    let feed = !movie && taken.as_deref().is_some_and(|taken| taken.1);
    let scene = (settings.flat_scenes >= 0.5
        && anchor.present
        && !anchor.first_person
        && taken.as_deref().is_some_and(|taken| taken.0))
        || (minigame && settings.swoop_view < 0.5)
        || feed;
    let source = if movie {
        movies
            .iter()
            .next()
            .map(|(projection, place, layers)| (projection.clone(), *place, layers.clone()))
    } else if scene {
        scenes.iter().next().map(|(projection, place, layers)| {
            (
                projection.clone(),
                *place,
                layers.cloned().unwrap_or_else(|| RenderLayers::layer(0)),
            )
        })
    } else {
        None
    };
    let on = source.is_some();
    if theatre.on != on {
        info!("vr: flat on the panel: {on} (a movie: {movie}, a camera feed: {feed})");
        theatre.on = on;
    }
    // Until an area is loaded and its pipelines are ready (the window's
    // scene camera held, `lifecycle_view::hold_scene`), black round the
    // panel as round a flat view.
    let dark = loading.as_deref().is_some_and(|loading| loading.active)
        || hold.as_deref().is_some_and(|hold| hold.0);
    if theatre.dark != dark {
        info!("vr: the world hidden while it loads: {dark}");
        theatre.dark = dark;
    }
    let hidden = (on && !feed) || dark;
    // The eyes see the world, or only the panel (nothing while the panel
    // eyes draw all of it: `PanelOver`).
    let wanted = match (hidden, over.0) {
        (true, false) => RenderLayers::from_layers(&[vr::PANEL_LAYER, vr::PANEL_TESTED_LAYER]),
        (true, true) => RenderLayers::layer(31),
        (false, over) => eye_layers(over),
    };
    for (mut layers, mut camera) in &mut eyes {
        if *layers != wanted {
            *layers = wanted.clone();
        }
        // Black round the panel, whatever the scene's sky or fog.
        if hidden {
            if !matches!(camera.clear_color, ClearColorConfig::Custom(color) if color == Color::BLACK)
            {
                theatre.kept.get_or_insert(camera.clear_color);
                camera.clear_color = ClearColorConfig::Custom(Color::BLACK);
            }
        } else if let Some(kept) = theatre.kept {
            camera.clear_color = kept;
        }
    }
    if !hidden {
        theatre.kept = None;
    }
    let size = windows
        .single()
        .ok()
        .map(|window| UVec2::new(window.physical_width(), window.physical_height()))
        .filter(|size| size.x > 0 && size.y > 0)
        .unwrap_or(UVec2::new(1920, 1080));
    // Our camera and its image, made once and kept the window's size.
    match theatre.image.clone() {
        Some(image) => {
            if let Some(mut picture) = images.get_mut(&image)
                && picture.size() != size
            {
                picture.resize(Extent3d {
                    width: size.x,
                    height: size.y,
                    depth_or_array_layers: 1,
                });
            }
        }
        None => {
            let image = images.add(Image::new_target_texture(
                size.x,
                size.y,
                TextureFormat::Rgba8Unorm,
                None,
            ));
            commands.spawn((
                Camera3d::default(),
                Camera {
                    order: 13,
                    is_active: false,
                    clear_color: ClearColorConfig::Custom(Color::BLACK),
                    ..default()
                },
                RenderTarget::Image(image.clone().into()),
                Msaa::Off,
                encoded_into_image(),
                Projection::default(),
                Transform::default(),
                RenderLayers::none(),
                crate::lifecycle_view::OverlayCamera,
                VrTheatreCamera,
            ));
            theatre.image = Some(image);
        }
    }
    for (mut camera, mut projection, mut place, mut layers) in &mut ours {
        if camera.is_active != on {
            camera.is_active = on;
        }
        if let Some((from, at, seen)) = &source {
            *projection = from.clone();
            *place = *at;
            if *layers != *seen {
                *layers = seen.clone();
            }
        }
    }
}

/// How our cameras drawing into an image the panel shows draw (the
/// theatre's, the HUD's): the world's values gamma-encoded as
/// `scene::encoded_view` keeps them, and stored so in the image. Under sRGB
/// compositing Bevy's last pass decodes them on the way out; the panel,
/// which the eyes draw as encoded values (as the HUD's own images are),
/// decoded them again, the picture far darker than on the window. Linear
/// compositing into an `Rgba8Unorm` image keeps that format for the main
/// texture and passes the values through as they are.
fn encoded_into_image() -> impl Bundle {
    (
        bevy::core_pipeline::tonemapping::Tonemapping::None,
        bevy::core_pipeline::tonemapping::DebandDither::Disabled,
        bevy::camera::CompositingSpace::Linear,
    )
}

/// The headset's eyes draw as the window's cameras do, and see the panel.
/// Each gets a panel eye beside it (`PanelEye`).
///
/// Like the window's camera (`scene::camera_view`), an eye has
/// `ScreenSpaceTransmission`: heat haze, glow shells, refraction and the
/// modern water draw in the transmissive pass. Without it Bevy draws them in
/// the opaque pass, whose pipelines must carry the shading-normal target
/// when the eye has the normal prepass (`detail_normals`), and theirs do
/// not: wgpu stops the game.
#[allow(clippy::type_complexity)]
fn dress_eyes(
    mut commands: Commands,
    eyes: Query<
        (Entity, &vr::XrCamera, &bevy::camera::RenderTarget),
        (Added<vr::XrCamera>, Without<PanelEye>),
    >,
) {
    for (eye, index, target) in &eyes {
        commands
            .entity(eye)
            .insert((
                crate::scene::encoded_view(),
                eye_layers(false),
                bevy::pbr::ScreenSpaceTransmission::default(),
                crate::heat_haze::KeepTransmission,
            ));
        commands.spawn((
            PanelEye,
            vr::XrCamera(index.0),
            Projection::custom(vr::XrProjection::default()),
            target.clone(),
            Camera3d::default(),
            panel_camera(),
            crate::scene::encoded_view(),
            Msaa::Sample4,
            RenderLayers::layer(31),
        ));
    }
}

/// A second camera for each eye (its `XrCamera` index, so the headset
/// poses it as the eye, late as the eye): under Enhanced lighting it draws
/// the panel over the eye's finished frame, after the roll-off and bloom,
/// as the window's screens are composited (`ui_composite`), so the menus
/// and the HUD keep their colours. Under Classic the eyes draw the panel
/// themselves (blended in gamma, as the games did) and it draws nothing.
#[derive(Component)]
struct PanelEye;

/// Whether the panel eyes draw the panel now (Enhanced lighting), not the
/// eyes (`light_eyes` sets it, `theatre` sets the eyes' layers by it).
#[derive(Resource, Default)]
struct PanelOver(bool);

/// How a panel eye draws: after its eye (a later order), from a clear
/// frame of its own, laid over the eye's frame by its alpha.
fn panel_camera() -> Camera {
    Camera {
        order: 10,
        clear_color: ClearColorConfig::Custom(Color::NONE),
        output_mode: bevy::camera::CameraOutputMode::Write {
            blend_state: Some(
                bevy::render::render_resource::BlendState::PREMULTIPLIED_ALPHA_BLENDING,
            ),
            clear_color: ClearColorConfig::None,
        },
        ..default()
    }
}

/// What an eye draws: the world, and the panel unless a panel eye draws
/// it (`over`: the depth-tested pieces too, shown by their face alone).
fn eye_layers(over: bool) -> RenderLayers {
    if over {
        RenderLayers::layer(0)
    } else {
        RenderLayers::from_layers(&[0, vr::PANEL_LAYER, vr::PANEL_TESTED_LAYER])
    }
}

/// An eye's lighting parts (`light_eyes`' log): its MSAA, float target,
/// roll-off, bloom, decode before bloom, legacy blend.
type EyeLit = (Option<Msaa>, bool, bool, bool, bool, bool);

/// The headset's eyes lit as the window's scene camera is (`rolloff::mark`):
/// under Enhanced lighting the shaders write linear light into a float
/// target and the roll-off pass brings it back to what the screen shows
/// (with bloom, and the blend that pass wants for the eyes' MSAA); without
/// them the eyes showed the linear values as they were, far darker.
#[allow(clippy::type_complexity)]
fn light_eyes(
    lighting: Option<Res<crate::rolloff::LightingMode>>,
    visual: Option<Res<crate::visual_settings::VisualSettings>>,
    eyes: Query<
        (
            Entity,
            Option<&Msaa>,
            (
                Has<bevy::camera::Hdr>,
                Has<crate::rolloff::RollOff>,
                Has<bevy_post_process::bloom::Bloom>,
                Has<crate::rolloff::DecodeBeforeBloom>,
                Has<crate::passes::LinearLegacyBlend>,
            ),
        ),
        (With<vr::XrCamera>, Without<PanelEye>),
    >,
    (mut layers, mut over, eye_upscaling_now): (
        Query<&mut RenderLayers, (With<vr::XrCamera>, With<PanelEye>)>,
        ResMut<PanelOver>,
        Res<EyeUpscaling>,
    ),
    (window, settings, theatres): (
        Query<&Msaa, crate::lifecycle_view::SceneCamera>,
        Res<VrSettings>,
        Query<
            (
                Entity,
                Has<bevy::camera::Hdr>,
                Has<crate::rolloff::RollOff>,
                Has<crate::passes::LinearLegacyBlend>,
            ),
            With<VrTheatreCamera>,
        >,
    ),
    mut commands: Commands,
    mut seen: Local<Option<(Option<crate::rolloff::LightingMode>, Vec<EyeLit>)>>,
) {
    let enhanced = lighting
        .as_deref()
        .is_some_and(|lighting| lighting.enhanced());
    // The shaders write linear light when the window's camera is
    // single-sample (`rolloff::linear_main_active`), but a multisampled
    // view's main pass stays gamma-encoded (`odyssey`'s and `grass`'s
    // `MULTISAMPLED`): eyes with MSAA are decoded before their bloom, as a
    // window with MSAA is (`rolloff::mark`); left undecoded, the world went
    // grey and washed out under Enhanced lighting (Effects off, no
    // upscaler). Without MSAA they blend the old transparents as the
    // window does.
    let linear = crate::rolloff::linear_main_active(lighting.as_deref(), &window);
    // The panel drawn over the finished frame under Enhanced (`PanelEye`),
    // by the eyes under Classic (their layers: `theatre`); over the frame
    // too while an upscaler draws the eyes (`upscale_eyes`), so the menus'
    // and the HUD's text stays sharp and does not trail.
    let panel_over = enhanced || eye_upscaling_now.0.is_some();
    if over.0 != panel_over {
        over.0 = panel_over;
    }
    for mut seen in &mut layers {
        let wanted = if panel_over {
            RenderLayers::from_layers(&[vr::PANEL_LAYER, vr::PANEL_TESTED_LAYER])
        } else {
            RenderLayers::layer(31)
        };
        if *seen != wanted {
            *seen = wanted;
        }
    }
    // The window's effects on the eyes (`eye_effects`) need them
    // single-sample, as the window's do: they take MSAA's place.
    // An upscaler (`upscale_eyes`) resolves its own edges, single-sample.
    let keep_msaa = ((settings.eye_msaa >= 0.5 && settings.eye_effects < 0.5) || !linear)
        && eye_upscaling_now.0.is_none();
    // FSR writes a float frame.
    let float_frame = enhanced || matches!(eye_upscaling_now.0, Some((EyeUpscaler::Fsr, _)));
    // The theatre's flat image (a conversation's or a cutscene's shot) lit
    // as the window is under a linear main pass: a float target and the
    // roll-off, single-sample with the window's blend; else the shaders'
    // linear light went into it as it was, dark.
    for (camera, hdr, rolled, legacy) in &theatres {
        let mut camera = commands.entity(camera);
        if linear && !(hdr && rolled && legacy) {
            camera.try_insert((
                bevy::camera::Hdr,
                crate::rolloff::RollOff,
                crate::passes::LinearLegacyBlend,
            ));
        } else if !linear && (hdr || rolled || legacy) {
            camera.try_remove::<(
                bevy::camera::Hdr,
                crate::rolloff::RollOff,
                crate::passes::LinearLegacyBlend,
            )>();
        }
    }
    let visual = crate::visual_settings::active(visual.as_deref());
    // What the eyes are lit for, and with what, as either changes.
    let states: Vec<EyeLit> = eyes
        .iter()
        .map(|(_, msaa, (hdr, rolled, bloomed, decoded, legacy))| {
            (msaa.copied(), hdr, rolled, bloomed, decoded, legacy)
        })
        .collect();
    let now = (lighting.as_deref().copied(), states);
    if seen.as_ref() != Some(&now) {
        info!(
            "vr: lighting {:?}; the eyes (msaa, hdr, roll-off, bloom, decode, legacy blend): {:?}",
            now.0, now.1
        );
        *seen = Some(now);
    }
    for (eye, msaa, (hdr, rolled, bloomed, decoded, legacy)) in &eyes {
        let mut eye = commands.entity(eye);
        // MSAA off only for `eye_msaa` 0 under a linear main pass; back on
        // (4x, the eyes' own) otherwise.
        let wanted_msaa = if keep_msaa { Msaa::Sample4 } else { Msaa::Off };
        if msaa.copied() != Some(wanted_msaa) {
            eye.try_insert(wanted_msaa);
        }
        let multi = wanted_msaa != Msaa::Off;
        // (Not `enhanced`: FSR keeps the float frame under Classic lighting,
        // and it was logged each frame.)
        if float_frame != hdr {
            info!("vr: the eyes' float frame: {float_frame} (Enhanced lighting: {enhanced})");
        }
        match (float_frame, hdr) {
            (true, false) => {
                eye.try_insert(bevy::camera::Hdr);
            }
            (false, true) => {
                eye.try_remove::<bevy::camera::Hdr>();
            }
            _ => {}
        }
        match (enhanced, rolled) {
            (true, false) => {
                eye.try_insert(crate::rolloff::RollOff);
            }
            (false, true) => {
                eye.try_remove::<crate::rolloff::RollOff>();
            }
            _ => {}
        }
        let bloom = enhanced && visual.bloom_strength > 0.0;
        match (bloom, bloomed) {
            (true, false) => {
                eye.try_insert(crate::rolloff::bloom(visual.bloom_strength, visual.tonemap));
            }
            (false, true) => {
                eye.try_remove::<bevy_post_process::bloom::Bloom>();
            }
            _ => {}
        }
        match (enhanced && multi, decoded) {
            (true, false) => {
                eye.try_insert(crate::rolloff::DecodeBeforeBloom);
            }
            (false, true) => {
                eye.try_remove::<crate::rolloff::DecodeBeforeBloom>();
            }
            _ => {}
        }
        match (enhanced && !multi, legacy) {
            (true, false) => {
                eye.try_insert(crate::passes::LinearLegacyBlend);
            }
            (false, true) => {
                eye.try_remove::<crate::passes::LinearLegacyBlend>();
            }
            _ => {}
        }
    }
}

/// The window's scene camera's effects that need a single-sample view:
/// ambient occlusion, the prepasses and their coverage, screen-space
/// reflections, volumetrics, the traced direct light and global
/// illumination (`scene::attach_camera_features`, kept up by their own
/// systems on the scene camera).
type WindowEffects = (
    Option<&'static bevy::pbr::ScreenSpaceAmbientOcclusion>,
    Option<&'static crate::prepasses::DepthCoverage>,
    (
        Has<bevy::core_pipeline::prepass::DepthPrepass>,
        Has<bevy::core_pipeline::prepass::NormalPrepass>,
        Has<bevy::core_pipeline::prepass::MotionVectorPrepass>,
    ),
    (
        Has<crate::passes::SsrEnabled>,
        Has<crate::passes::VolumetricsEnabled>,
        Has<crate::passes::RtDirectEnabled>,
        Has<crate::passes::RtGiEnabled>,
    ),
);

/// The eyes given the window's effects (`WindowEffects`) when they draw
/// single-sample (`eye_msaa` 0 under Enhanced) and `eye_effects` is on, as
/// those change: the shadows, the darker corners and the reflections the
/// window shows. With MSAA (or `eye_effects` 0) they go without.
#[allow(clippy::type_complexity)]
fn mirror_eye_effects(
    eye_upscaling_now: Res<EyeUpscaling>,
    window: Query<WindowEffects, crate::lifecycle_view::SceneCamera>,
    eyes: Query<(Entity, Option<&Msaa>, WindowEffects), (With<vr::XrCamera>, Without<PanelEye>)>,
    settings: Res<VrSettings>,
    mut commands: Commands,
    mut logged: Local<Option<String>>,
) {
    let wanted = window.iter().next();
    // What the window has and what the eyes are given, as either changes.
    let report = format!(
        "window: occlusion {}, coverage {:?}, prepasses {:?}, passes (reflections, volumetrics, traced direct, traced GI) {:?}; eyes (msaa, occlusion, prepasses, passes): {:?}",
        wanted.is_some_and(|w| w.0.is_some()),
        wanted.and_then(|w| w.1.copied()),
        wanted.map(|w| w.2),
        wanted.map(|w| w.3),
        eyes.iter()
            .map(|(_, msaa, (ao, _, prepasses, passes))| (
                msaa.copied(),
                ao.is_some(),
                prepasses,
                passes
            ))
            .collect::<Vec<_>>(),
    );
    if logged.as_ref() != Some(&report) {
        info!("vr: effects: {report}");
        *logged = Some(report);
    }
    for (eye, msaa, (ao, coverage, prepasses, passes)) in &eyes {
        let single = msaa.is_some_and(|msaa| *msaa == Msaa::Off);
        let on = single && settings.eye_effects >= 0.5;
        let (w_ao, w_coverage, w_prepasses, w_passes) = match wanted.filter(|_| on) {
            Some((ao, coverage, prepasses, passes)) => {
                (ao.cloned(), coverage.copied(), prepasses, passes)
            }
            None => (
                None,
                None,
                (false, false, false),
                (false, false, false, false),
            ),
        };
        let mut eye = commands.entity(eye);
        match (w_ao, ao) {
            (Some(want), Some(have)) if want.quality_level == have.quality_level => {}
            (Some(want), _) => {
                eye.try_insert(want);
            }
            (None, Some(_)) => {
                eye.try_remove::<bevy::pbr::ScreenSpaceAmbientOcclusion>();
            }
            (None, None) => {}
        }
        match (w_coverage, coverage.copied()) {
            (Some(want), have) if have != Some(want) => {
                eye.try_insert(want);
            }
            (None, Some(_)) => {
                eye.try_remove::<crate::prepasses::DepthCoverage>();
            }
            _ => {}
        }
        macro_rules! mirror {
            ($want:expr, $have:expr, $component:expr, $ty:ty) => {
                match ($want, $have) {
                    (true, false) => {
                        eye.try_insert($component);
                    }
                    (false, true) => {
                        eye.try_remove::<$ty>();
                    }
                    _ => {}
                }
            };
        }
        use bevy::core_pipeline::prepass::{DepthPrepass, MotionVectorPrepass, NormalPrepass};
        // An upscaler reads the depth and the motion (`upscale_eyes`).
        let upscaling = eye_upscaling_now.0.is_some();
        mirror!(
            w_prepasses.0 || upscaling,
            prepasses.0,
            DepthPrepass,
            DepthPrepass
        );
        mirror!(w_prepasses.1, prepasses.1, NormalPrepass, NormalPrepass);
        mirror!(
            w_prepasses.2 || upscaling,
            prepasses.2,
            MotionVectorPrepass,
            MotionVectorPrepass
        );
        mirror!(
            w_passes.0,
            passes.0,
            crate::passes::SsrEnabled,
            crate::passes::SsrEnabled
        );
        mirror!(
            w_passes.1,
            passes.1,
            crate::passes::VolumetricsEnabled,
            crate::passes::VolumetricsEnabled
        );
        // Not the traced light: its passes keep one grid for one view (the
        // window's: `rt_direct`'s fixed buffers, which the materials read
        // through one binding, `odyssey.wgsl` using it only on that view)
        // and one probe volume round the window's camera that every view
        // reads already (`rt_gi`). The eyes running them traced over the
        // window's.
        let _ = (w_passes.2, w_passes.3);
        mirror!(
            false,
            passes.2,
            crate::passes::RtDirectEnabled,
            crate::passes::RtDirectEnabled
        );
        mirror!(
            false,
            passes.3,
            crate::passes::RtGiEnabled,
            crate::passes::RtGiEnabled
        );
    }
}

/// Which upscaler draws the eyes (`eye_upscale`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EyeUpscaler {
    /// kjk's own temporal upscaler (`upscale`).
    Own,
    /// AMD FSR 3.1 (`fsr_pass`), a context for each eye.
    Fsr,
}

/// The eyes' upscaler and size (`eye_upscale`, `eye_scale`), if any. At
/// `eye_upscale` 0 the eyes follow the window's anti-aliasing (`window`,
/// the options' Graphics page): its upscaler at its size (DLSS, which the
/// eyes cannot use, by kjk's own; Ultra Performance as Performance, the
/// smallest a headset stands), and none under MSAA, TAA or DLAA.
fn eye_upscaling(
    settings: &VrSettings,
    window: crate::temporal::Antialias,
) -> Option<(EyeUpscaler, crate::temporal::Scale)> {
    use crate::temporal::{Antialias, Scale, Upscaler};
    let fsr = |scale| {
        if cfg!(feature = "fsr") {
            (EyeUpscaler::Fsr, scale)
        } else {
            (EyeUpscaler::Own, scale)
        }
    };
    let own_size = match settings.eye_scale.round() as i32 {
        0 => Scale::Full,
        2 => Scale::Balanced,
        3 => Scale::Performance,
        _ => Scale::Quality,
    };
    match settings.eye_upscale.round() as i32 {
        2 => Some((EyeUpscaler::Own, own_size)),
        3 => Some(fsr(own_size)),
        1 => None,
        _ => {
            let (upscaler, scale) = match window {
                Antialias::Upscale(upscaler, scale) if scale != Scale::Full => (upscaler, scale),
                _ => return None,
            };
            let scale = match scale {
                Scale::UltraPerformance => Scale::Performance,
                other => other,
            };
            Some(match upscaler {
                Upscaler::Fsr => fsr(scale),
                Upscaler::Taa | Upscaler::Dlss => (EyeUpscaler::Own, scale),
            })
        }
    }
}

/// The key of the note the Graphics page's anti-aliasing rows show while a
/// headset is in use (`ui::screens::graphics`, from `setting_help`).
const HEADSET_NOTE: &str = "vr.headset_upscaling";

/// While a headset is in use, the Graphics page's anti-aliasing says what
/// the headset makes of it (`eye_upscale`); none without one.
fn headset_upscaling_note(
    settings: Res<VrSettings>,
    eyes: Query<(), With<vr::XrCamera>>,
    ui: Option<ResMut<crate::ui_view::Ui>>,
) {
    let Some(mut ui) = ui else {
        return;
    };
    let note = (!eyes.is_empty()).then(|| {
        match settings.eye_upscale.round() as i32 {
            1..=3 => "VR headset in use: the headset has a different upscaling setting (VR > Headset image > Upscaler). This setting does not change the image in the headset.",
            _ => "VR headset in use: the headset also uses this upscaler and size, because VR > Headset image > Upscaler is set to Same as window. In the headset, kjk's own upscaler replaces DLSS, and Performance replaces Ultra Performance.",
        }
    });
    if ui.vm.setting_help.get(HEADSET_NOTE).map(String::as_str) != note {
        match note {
            Some(note) => {
                ui.vm.setting_help.insert(HEADSET_NOTE.into(), note.into());
            }
            None => {
                ui.vm.setting_help.remove(HEADSET_NOTE);
            }
        }
    }
}

/// The eyes' upscaler and size this frame (`choose_eye_upscaling`), which
/// every eye system reads alike.
#[derive(Resource, Default)]
struct EyeUpscaling(Option<(EyeUpscaler, crate::temporal::Scale)>);

/// The eyes' upscaler and size from their settings and the window's
/// anti-aliasing (`eye_upscaling`); FSR failing (or not built in) falls
/// back to kjk's own.
fn choose_eye_upscaling(
    settings: Res<VrSettings>,
    display: Option<Res<crate::display::Display>>,
    fsr_status: Option<Res<crate::fsr_pass::FsrStatus>>,
    mut chosen: ResMut<EyeUpscaling>,
) {
    let fsr_failed = fsr_status
        .as_deref()
        .is_some_and(|status| status.now() == crate::fsr_pass::FsrNow::Failed);
    let window = crate::temporal::chosen(display.as_deref().unwrap_or(&Default::default()));
    let wanted = eye_upscaling(&settings, window).map(|(upscaler, scale)| match upscaler {
        EyeUpscaler::Fsr if fsr_failed => (EyeUpscaler::Own, scale),
        other => (other, scale),
    });
    if chosen.0 != wanted {
        info!(
            "vr: the eyes' upscaler (upscaler, size): {wanted:?}{}",
            if settings.eye_upscale.round() as i32 == 0 {
                " (as the window's anti-aliasing)"
            } else {
                ""
            }
        );
        chosen.0 = wanted;
    }
}

/// The eyes drawn smaller and brought up to the headset's size
/// (`eye_upscale`, `eye_scale`), as the window's camera is under the
/// options' upscalers (`temporal`): kjk's own (`Upscale`) or FSR (`Fsr`,
/// each eye with a context of its own: slot 1 and 2), with the jitter, the
/// mip bias and the sharpening; single-sample, with the depth and motion
/// prepasses (`light_eyes`, `mirror_eye_effects`). FSR failing (or not
/// built in) falls back to kjk's own.
#[allow(clippy::type_complexity)]
fn upscale_eyes(
    eye_upscaling_now: Res<EyeUpscaling>,
    display: Option<Res<crate::display::Display>>,
    mut eyes: Query<
        (
            Entity,
            &vr::XrCamera,
            Option<&crate::upscale::Upscale>,
            Option<&crate::fsr_pass::Fsr>,
            Has<bevy::render::camera::TemporalJitter>,
            Option<&crate::sharpen::Sharpen>,
            &mut bevy::camera::CameraMainTextureUsages,
        ),
        (With<vr::XrCamera>, Without<PanelEye>),
    >,
    mut commands: Commands,
) {
    use crate::temporal::{Antialias, Upscaler};
    let wanted = eye_upscaling_now.0;
    let sharpen = wanted.and_then(|(upscaler, scale)| {
        let used = Antialias::Upscale(
            match upscaler {
                EyeUpscaler::Own => Upscaler::Taa,
                EyeUpscaler::Fsr => Upscaler::Fsr,
            },
            scale,
        );
        crate::sharpen::wanted(used, display.as_deref().unwrap_or(&Default::default()))
    });
    for (eye, index, upscale, fsr, jittered, sharpened, mut usages) in &mut eyes {
        let mut camera = commands.entity(eye);
        // FSR writes its frame into the eye's main texture.
        let storage = matches!(wanted, Some((EyeUpscaler::Fsr, _)));
        let wanted_usages = if storage {
            bevy::camera::CameraMainTextureUsages::default()
                .with(bevy::render::render_resource::TextureUsages::STORAGE_BINDING)
        } else {
            bevy::camera::CameraMainTextureUsages::default()
        };
        if usages.0 != wanted_usages.0 {
            usages.0 = wanted_usages.0;
        }
        let own = wanted
            .filter(|(upscaler, _)| *upscaler == EyeUpscaler::Own)
            .map(|(_, scale)| scale);
        match (own, upscale) {
            (Some(scale), Some(upscale)) if upscale.scale == scale.share() => {}
            (Some(scale), _) => {
                camera.try_insert((
                    crate::upscale::Upscale {
                        scale: scale.share(),
                        reset: true,
                    },
                    bevy::render::camera::TemporalJitter::default(),
                    scale.mip_bias(),
                ));
            }
            (None, Some(_)) => {
                camera.try_remove::<crate::upscale::Upscale>();
            }
            (None, None) => {}
        }
        let by_fsr = wanted
            .filter(|(upscaler, _)| *upscaler == EyeUpscaler::Fsr)
            .map(|(_, scale)| scale);
        let slot = 1 + index.0.min(1) as u8;
        match (by_fsr, fsr) {
            (Some(scale), Some(fsr)) if fsr.scale == scale && fsr.slot == slot => {}
            (Some(scale), _) => {
                camera.try_insert((
                    crate::fsr_pass::Fsr {
                        scale,
                        reset: true,
                        slot,
                    },
                    bevy::render::camera::TemporalJitter::default(),
                    scale.mip_bias(),
                ));
            }
            (None, Some(_)) => {
                camera.try_remove::<crate::fsr_pass::Fsr>();
            }
            (None, None) => {}
        }
        match (sharpen, sharpened) {
            (Some(want), Some(had)) if *had == want => {}
            (Some(want), _) => {
                camera.try_insert(want);
            }
            (None, Some(_)) => {
                camera.try_remove::<crate::sharpen::Sharpen>();
            }
            (None, None) => {}
        }
        if wanted.is_none() && jittered {
            camera.try_remove::<(
                bevy::render::camera::TemporalJitter,
                bevy::render::camera::MipBias,
            )>();
        }
    }
}

/// In play the HUD is cut in three columns down the panel: the left one
/// (as wide as `hud_edge` of the panel: the map, the action bar) pushed
/// `hud_shift` of the panel's width further left, the right one (the
/// portraits, the menu buttons) as far right, the middle (the crosshair,
/// the target block, a bark's bubble) left where it is; each drawn
/// `hud_scale` times as large about its middle (`settings`).
/// Each image cut in the HUD's three columns, the outer two pushed out,
/// all three scaled.
///
/// Classic KOTOR combat's (`classic`): one column, the whole image, as the
/// middle one stands, and hung past the panel at the target's depth
/// (`vr::Mount::Far`): what it floats over the world (the target's action
/// boxes, the enemies' bars) stays whole and over what it is drawn over,
/// at its depth; cut in columns, the boxes were cut where they part.
fn hud_pieces(
    images: &[Handle<Image>],
    settings: &VrSettings,
    (bubble, kept): (Option<Rect>, &[Rect]),
    holes: &[Rect],
    classic: bool,
) -> Vec<vr::Piece> {
    let scale = settings.hud_scale;
    let columns: Vec<(Rect, f32)> = if classic {
        vec![(Rect::new(0.0, 0.0, 1.0, 1.0), 0.0)]
    } else {
        columns(settings).to_vec()
    };
    let mount = if classic {
        vr::Mount::Far
    } else {
        vr::Mount::Panel
    };
    let middle = columns
        .iter()
        .copied()
        .find(|(column, _)| (column.min.x..=column.max.x).contains(&0.5))
        .unwrap_or(columns[0]);
    let screens = images.last();
    let mut pieces: Vec<vr::Piece> = images
        .iter()
        .flat_map(|image| {
            // The bubble is the screens' image's: its columns leave it out;
            // what hangs elsewhere (`holes`) both images leave out.
            let cut: Vec<Rect> = (holes.iter().copied())
                .chain(bubble.filter(|_| Some(image) == screens))
                .chain(kept.iter().copied())
                .collect();
            columns.iter().flat_map(move |(column, shift)| {
                without_all(*column, &cut).into_iter().map(move |part| vr::Piece {
                    mount,
                    ..column_piece(image, *column, *shift, scale, part)
                })
            })
        })
        .collect();
    // The bubble whole, where the middle column would draw it.
    if let (Some(bubble), Some(screens)) = (bubble, screens) {
        pieces.push(column_piece(screens, middle.0, 0.0, scale, bubble));
    }
    // The kept whole, so too, each where the column its middle stands in
    // would draw it (from both images, as the columns are).
    for &part in kept {
        let (column, shift) = columns
            .iter()
            .copied()
            .find(|(column, _)| (column.min.x..=column.max.x).contains(&part.center().x))
            .unwrap_or(middle);
        pieces.extend(
            images
                .iter()
                .map(|image| column_piece(image, column, shift, scale, part)),
        );
    }
    pieces
}

/// The part `part` of `column` as that column draws it: pushed `shift`
/// across and scaled `scale` about the column's middle.
fn column_piece(
    image: &Handle<Image>,
    column: Rect,
    shift: f32,
    scale: f32,
    part: Rect,
) -> vr::Piece {
    let whole = vr::Piece::part(image.clone(), column, Vec2::new(shift, 0.0));
    let off = (part.center() - column.center()) * Vec2::new(1.0, -1.0) * scale;
    vr::Piece {
        uv: part,
        at: whole.at + off,
        size: part.size() * scale,
        ..whole
    }
}

/// `grown` (a margin round `tight`) cut back on each side so that it stops
/// at whatever of `beside` stands outside `tight` there: wholly to its
/// left, right, above or below. What overlaps `tight` itself (a backing
/// under the icons) is left be.
fn room_short_of(tight: Rect, grown: Rect, beside: &[Rect]) -> Rect {
    let mut room = grown;
    for other in beside {
        if !other.intersect(tight).is_empty() {
            continue;
        }
        let across = other.min.y < tight.max.y && other.max.y > tight.min.y;
        let along = other.min.x < tight.max.x && other.max.x > tight.min.x;
        if across && other.max.x <= tight.min.x {
            room.min.x = room.min.x.max(other.max.x);
        } else if across && other.min.x >= tight.max.x {
            room.max.x = room.max.x.min(other.min.x);
        } else if along && other.max.y <= tight.min.y {
            room.min.y = room.min.y.max(other.max.y);
        } else if along && other.min.y >= tight.max.y {
            room.max.y = room.max.y.min(other.min.y);
        }
    }
    room
}

/// `rects` with each two that meet made one (the box round both), so
/// what is kept whole is drawn once and in one place.
fn merged(rects: impl IntoIterator<Item = Rect>) -> Vec<Rect> {
    let mut out: Vec<Rect> = Vec::new();
    for mut rect in rects {
        while let Some(i) = out
            .iter()
            .position(|other| !other.intersect(rect).is_empty())
        {
            rect = rect.union(out.swap_remove(i));
        }
        out.push(rect);
    }
    out
}

/// `whole` without each of `holes`.
fn without_all(whole: Rect, holes: &[Rect]) -> Vec<Rect> {
    holes.iter().fold(vec![whole], |parts, hole| {
        parts
            .into_iter()
            .flat_map(|part| without(part, Some(*hole)))
            .filter(|part| part.width() > 0.0 && part.height() > 0.0)
            .collect()
    })
}

/// `boxes` (shares of the view) of the screens' image `screens`, each where
/// it stands on the panel, and nothing twice where they overlap (what is
/// drawn there would darken the world twice).
fn box_pieces(screens: &Handle<Image>, boxes: &[Rect]) -> Vec<vr::Piece> {
    (boxes.iter().enumerate())
        .flat_map(|(at, part)| without_all(*part, &boxes[..at]))
        .map(|part| vr::Piece::part(screens.clone(), part, Vec2::ZERO))
        .collect()
}

/// How long a HUD part shown a while takes to fade in or out (seconds).
const FADE_S: f32 = 0.3;

/// When the HUD's parts shown a while were last asked for: the action bar's
/// time left (`bar_shown`, set when the feat attack changes:
/// `scheme::Out::stepped`).
#[derive(Resource, Default)]
struct HudFlash {
    bar: f32,
}

/// How much is kept whole round the lit status icons (share of the view).
const STATUS_MARGIN: f32 = 0.008;

/// How much is kept round each part hung on a forearm (share of the view).
const WRIST_MARGIN: f32 = 0.004;

/// The room round the action bar cut out of the HUD (share of the view).
const BAR_MARGIN: f32 = 0.012;

/// The middle of the view a crosshair is drawn in: `size` of its height
/// tall, as wide (a square) in a view `aspect` wide to its height.
fn crosshair_rect(aspect: f32, size: f32) -> Rect {
    Rect::from_center_size(Vec2::splat(0.5), Vec2::new(size / aspect.max(0.01), size))
}

/// The HUD's three columns (`hud_edge`) and how far each is pushed out
/// (`hud_shift`).
fn columns(settings: &VrSettings) -> [(Rect, f32); 3] {
    let (edge, shift) = (settings.hud_edge, settings.hud_shift);
    [
        (Rect::new(0.0, 0.0, edge, 1.0), -shift),
        (Rect::new(edge, 0.0, 1.0 - edge, 1.0), 0.0),
        (Rect::new(1.0 - edge, 0.0, 1.0, 1.0), shift),
    ]
}

/// The part `part` of each image where the panel's HUD draws it (its
/// columns spread and scaled), without `cut`, `grow` times as large about
/// its middle, showing `alpha` of itself: a part shown only a while (the
/// portraits, the action bar, the minimap).
fn panel_part(
    images: &[Handle<Image>],
    settings: &VrSettings,
    part: Rect,
    cut: &[Rect],
    (grow, alpha): (f32, f32),
) -> Vec<vr::Piece> {
    let columns = columns(settings);
    let scale = settings.hud_scale;
    images
        .iter()
        .flat_map(|image| {
            columns.iter().flat_map(move |(column, shift)| {
                let inside = column.intersect(part);
                let parts = if inside.is_empty() {
                    Vec::new()
                } else {
                    without_all(inside, cut)
                };
                let middle = column_piece(image, *column, *shift, scale, inside).at;
                parts.into_iter().map(move |piece| {
                    let piece = column_piece(image, *column, *shift, scale, piece);
                    vr::Piece {
                        at: middle + (piece.at - middle) * grow,
                        size: piece.size * grow,
                        ..piece
                    }
                    .faded(alpha)
                })
            })
        })
        .collect()
}

/// Where the mounts hang under the aim poses (`vr::Mount::HUNG`): the
/// vitality and Force bars (`vitals_*`) on the left forearm (its drawn one:
/// `vitals`; else as follows), `wrist_back` behind the controller and
/// `vitals_lift` out from where a sleeve would be, facing out and tipped
/// `wrist_tilt` towards the player (their top towards the hand), turned
/// `vitals_turn` on their face and rolled `vitals_roll` round the forearm;
/// nothing on the forearms' other places; the crosshair
/// `crosshair_distance` along the right hand's aim, facing back.
fn mounts(settings: &VrSettings) -> [Transform; 4] {
    // Rolled round the forearm (the aim's Z, clockwise looking down it
    // from behind), turned on its face (to the left).
    let wrist = |roll: f32, turn: f32| {
        let up = NO_ARM_UP_M + settings.vitals_lift;
        let top = Transform::from_xyz(0.0, up, settings.wrist_back).with_rotation(
            Quat::from_rotation_x(-(90.0 - settings.wrist_tilt).to_radians())
                * Quat::from_rotation_z(turn.to_radians()),
        );
        Transform::from_rotation(Quat::from_rotation_z(-roll.to_radians())) * top
    };
    [
        wrist(settings.vitals_roll, settings.vitals_turn),
        wrist(0.0, 0.0),
        wrist(0.0, 0.0),
        Transform::from_xyz(0.0, 0.0, -settings.crosshair_distance),
    ]
}

/// How far out from the controller's middle the bars are without a drawn
/// forearm (metres).
const NO_ARM_UP_M: f32 = 0.006;
/// The gap between the vitality and the Force bar on the forearm (metres).
const VITALS_GAP: f32 = 0.006;
/// A lit toggle on the forearm (stealth, solo mode): its side, as a share of
/// the bars' length.
const TOGGLE_SHARE: f32 = 0.3;

/// The HUD's parts hung from the controllers: on the left forearm copies
/// of the vitality and Force bars, `vitals_length` long, side by side
/// (the vitality bar on the left as the face is turned); along the right
/// hand's aim the crosshair, as large to the eye as on the panel; the lit
/// `toggles` (stealth, solo mode) further up the forearm than the bars, one
/// after the other towards the elbow, `TOGGLE_SHARE` of the bars' length
/// across. Each from both images.
fn hung_pieces(
    images: &[Handle<Image>],
    (vitality, force, crosshair): (Option<Rect>, Option<Rect>, Option<Rect>),
    toggles: &[Rect],
    aspect: f32,
    settings: &VrSettings,
) -> Vec<vr::Piece> {
    use vr::Mount;
    // A part's shape and size in metres, `vitals_length` tall.
    let shape = |uv: Rect| Vec2::new(uv.width() * aspect, uv.height());
    let bar = |uv: Rect| shape(uv) * (settings.vitals_length / shape(uv).y.max(1e-4));
    let mut placed: Vec<(Rect, Mount, Vec2, Vec2)> = Vec::new();
    for (part, side) in [(vitality, -1.0), (force, 1.0)] {
        if let Some(part) = part {
            let size = bar(part);
            let at = Vec2::new(side * (size.x + VITALS_GAP) / 2.0, 0.0);
            placed.push((part, Mount::LeftWrist, at, size));
        }
    }
    // Towards the elbow is down the bars' face (their top towards the hand).
    let side = settings.vitals_length * TOGGLE_SHARE;
    let mut from = -settings.vitals_length / 2.0 - VITALS_GAP;
    for &toggle in toggles {
        let size = shape(toggle) * (side / shape(toggle).y.max(1e-4));
        placed.push((
            toggle,
            Mount::LeftWrist,
            Vec2::new(0.0, from - size.y / 2.0),
            size,
        ));
        from -= size.y + VITALS_GAP;
    }
    if let Some(crosshair) = crosshair {
        // As tall to the eye as on the panel (`panel_width` across at
        // `panel_distance`, the middle column `hud_scale` times as large).
        let panel_tall = settings.panel_width / aspect.max(0.01);
        let tall =
            crosshair.height() * panel_tall * settings.hud_scale * settings.crosshair_distance
                / settings.panel_distance.max(0.1);
        placed.push((crosshair, Mount::RightAim, Vec2::ZERO, Vec2::splat(tall)));
    }
    images
        .iter()
        .flat_map(|image| {
            placed.iter().map(|(uv, mount, at, size)| {
                // On a forearm, behind the body's arm (`wrist_hidden`).
                let tested = settings.wrist_hidden >= 0.5 && *mount != Mount::RightAim;
                vr::Piece {
                    tested,
                    ..vr::Piece::part(image.clone(), *uv, Vec2::ZERO).hung(*mount, *at, *size)
                }
            })
        })
        .collect()
}

/// `whole` without `hole`: up to four parts (above, below, left and right
/// of it), or `whole` itself where they do not meet.
fn without(whole: Rect, hole: Option<Rect>) -> Vec<Rect> {
    let Some(hole) = hole else {
        return vec![whole];
    };
    let cut = whole.intersect(hole);
    if cut.is_empty() {
        return vec![whole];
    }
    [
        Rect::new(whole.min.x, whole.min.y, whole.max.x, cut.min.y),
        Rect::new(whole.min.x, cut.max.y, whole.max.x, whole.max.y),
        Rect::new(whole.min.x, cut.min.y, cut.min.x, cut.max.y),
        Rect::new(cut.max.x, cut.min.y, whole.max.x, cut.max.y),
    ]
    .into_iter()
    .filter(|part| part.width() > 1e-4 && part.height() > 1e-4)
    .collect()
}

/// How far round the bark bubble (share of the window) is kept whole with it.
const BUBBLE_MARGIN: f32 = 0.006;

/// How far (in the conversation's frame pixels) the text box reaches past
/// the line's and the replies' left and right.
const TALK_MARGIN: f32 = 12.0;

/// In a conversation, of each image only its two bars (the line, the
/// replies: `ui::screens::dialog::Placed::bars`) cut down to the text's
/// width and stacked as one box, the line over the replies, off to the
/// right of sight, half see-through: no bars framing the world. A bar
/// with no words (`worded`: the top one's, the bottom one's) is left out,
/// so an empty box shows nothing.
fn talk_pieces(
    images: &[Handle<Image>],
    placed: &ui::screens::dialog::Placed,
    worded: [bool; 2],
    settings: &VrSettings,
) -> Vec<vr::Piece> {
    let extent = placed.gui.extent;
    let (wide, tall) = (extent.width.max(1) as f32, extent.height.max(1) as f32);
    // Across the line's and the replies' controls both (the replies stand
    // a little in from the column's edges, the line does not).
    let controls = placed.gui.controls.iter().map(|control| control.extent);
    let left = controls.clone().map(|e| e.left).min().unwrap_or(0) as f32;
    let right = controls
        .map(|e| e.left + e.width)
        .max()
        .unwrap_or(extent.width) as f32;
    let (left, right) = (
        ((left - TALK_MARGIN) / wide).clamp(0.0, 1.0),
        ((right + TALK_MARGIN) / wide).clamp(0.0, 1.0),
    );
    let boxes: Vec<Rect> = placed
        .bars
        .iter()
        .zip(worded)
        .filter(|([_, _, _, height], worded)| *height > 1.0 && *worded)
        .map(|(bar, _)| bar)
        .map(|[_, top, _, height]| Rect::new(left, top / tall, right, (top + height) / tall))
        .collect();
    stacked(images, &boxes, settings)
}

/// `boxes` (parts of each image, all as wide) stacked one over the next,
/// drawn `talk_scale` times as large, right-aligned at `talk_right` and
/// centred `talk_down` below the panel's middle, faded to `talk_alpha`,
/// turned `talk_turn` about their shared upright middle (`settings`).
fn stacked(images: &[Handle<Image>], boxes: &[Rect], settings: &VrSettings) -> Vec<vr::Piece> {
    {
        use std::sync::Mutex;
        static TURN: Mutex<Option<f32>> = Mutex::new(None);
        let mut seen = TURN.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if *seen != Some(settings.talk_turn) {
            info!(
                "vr: the conversation box turned {}° toward you",
                settings.talk_turn
            );
            *seen = Some(settings.talk_turn);
        }
    }
    let (scale, right, alpha) = (
        settings.talk_scale,
        settings.talk_right,
        settings.talk_alpha,
    );
    let height: f32 = boxes.iter().map(|uv| uv.height() * scale).sum();
    let mut top = height / 2.0 - settings.talk_down;
    let placed: Vec<(Rect, Vec2, Vec2)> = boxes
        .iter()
        .map(|uv| {
            let size = uv.size() * scale;
            let at = Vec2::new(right - size.x / 2.0, top - size.y / 2.0);
            top -= size.y;
            (*uv, at, size)
        })
        .collect();
    images
        .iter()
        .flat_map(|image| {
            placed.iter().map(|(uv, at, size)| vr::Piece {
                image: image.clone(),
                uv: *uv,
                at: *at,
                size: *size,
                alpha,
                mount: vr::Mount::Panel,
                opaque: false,
                tested: false,
                yaw: -settings.talk_turn.to_radians(),
            })
        })
        .collect()
}

/// Our copy of the HUD camera, drawing into the panel's HUD image.
#[derive(Component)]
struct VrHudCamera;

/// The panel's HUD image.
#[derive(Resource)]
struct VrHud(Handle<Image>);

/// The panel's images: our HUD copy, under the screens' image; the HUD
/// camera's view and layers copied onto ours, and our image kept the
/// screens' size (the window's).
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn feed_panel(
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    ui: Query<
        (
            &crate::ui_composite::UiComposite,
            &Projection,
            &Transform,
            Option<&RenderLayers>,
        ),
        (With<crate::ui_view::UiCamera>, Without<VrHudCamera>),
    >,
    mut copies: Query<(&mut Projection, &mut Transform, &mut RenderLayers), With<VrHudCamera>>,
    hud: Option<Res<VrHud>>,
    (open, wheel, classic, targeted): (
        Option<Res<crate::ui_view::UiOpen>>,
        Option<Res<crate::hud_api::ActionWheelState>>,
        Res<classic::ClassicVr>,
        Option<Res<crate::target_view::Targeted>>,
    ),
    settings: Res<VrSettings>,
    (mut ui_state, windows): (
        Option<ResMut<crate::ui_view::Ui>>,
        Query<&Window, With<PrimaryWindow>>,
    ),
    (mut panel, theatre, two_handed, gun_line): (
        ResMut<vr::VrPanel>,
        Res<Theatre>,
        Res<hands::TwoHanded>,
        Res<hands::GunLine>,
    ),
    (held, time, mut portraits, mut flash, mut status_seen): (
        Option<Res<crate::play_view::OwnHeld>>,
        Res<Time>,
        Local<(Option<sim::SimId>, f32)>,
        ResMut<HudFlash>,
        Local<Option<Rect>>,
    ),
) {
    let dt = time.delta_secs();
    // The portraits show a while when another character is taken.
    let who = held.as_ref().and_then(|held| held.who);
    // A gun in hand: the crosshair along the right hand shows. Not for a
    // blade, lit or not (a companion cannot holster one, its blade only
    // off: the game's own crosshair shows then, which is not for it).
    let armed = held.as_ref().is_some_and(|held| {
        held.third_gun
            || held
                .hands
                .iter()
                .any(|hand| hand.is_some_and(|in_hand| in_hand.gun.is_some()))
    });
    if portraits.0 != who {
        *portraits = (who, settings.portraits_shown);
    }
    portraits.1 -= dt;
    flash.bar -= dt;
    // Shown a while, fading at the end (0 seconds: always).
    let shown_for = |left: f32, seconds: f32| {
        if seconds <= 0.0 {
            1.0
        } else {
            (left / FADE_S).clamp(0.0, 1.0)
        }
    };
    let portraits_alpha = shown_for(portraits.1, settings.portraits_shown);
    let bar_alpha = shown_for(flash.bar, settings.bar_shown);
    let Ok((composite, projection, place, layers)) = ui.single() else {
        panel.shown = false;
        return;
    };
    let Some(size) = images.get(&composite.screens).map(Image::size) else {
        return;
    };
    let layers = layers.cloned().unwrap_or(RenderLayers::none());
    let hud = match hud {
        Some(hud) => {
            if let Some(mut image) = images.get_mut(&hud.0)
                && image.size() != size
            {
                image.resize(Extent3d {
                    width: size.x,
                    height: size.y,
                    depth_or_array_layers: 1,
                });
            }
            for (mut ours, mut our_place, mut our_layers) in &mut copies {
                *ours = projection.clone();
                *our_place = *place;
                if *our_layers != layers {
                    *our_layers = layers.clone();
                }
            }
            hud.0.clone()
        }
        None => {
            let image = images.add(Image::new_target_texture(
                size.x.max(1),
                size.y.max(1),
                TextureFormat::Rgba8Unorm,
                None,
            ));
            commands.spawn((
                Camera3d::default(),
                Camera {
                    order: 14,
                    clear_color: ClearColorConfig::Custom(Color::NONE),
                    ..default()
                },
                RenderTarget::Image(image.clone().into()),
                Msaa::Off,
                encoded_into_image(),
                projection.clone(),
                *place,
                layers,
                crate::lifecycle_view::OverlayCamera,
                VrHudCamera,
            ));
            commands.insert_resource(VrHud(image.clone()));
            image
        }
    };
    let images = [hud, composite.screens.clone()];
    let menu = open.is_some_and(|open| open.0);
    // The power wheel is drawn into the HUD's image across its columns: cut
    // and spread, its ring would stand away from its pointer.
    let wheeling = wheel.is_some_and(|wheel| wheel.open);
    let window = windows
        .single()
        .ok()
        .map(|window| (window.width(), window.height()));
    let talk = if menu {
        None
    } else {
        window.and_then(|window| ui_state.as_deref_mut()?.dialog_placed(window))
    };
    // The bark bubble's place, a little grown, to keep whole.
    let bubble = window
        .and_then(|window| ui_state.as_deref_mut()?.bark_rect(window))
        .map(|[left, top, right, bottom]| {
            Rect::new(left, top, right, bottom)
                .inflate(BUBBLE_MARGIN)
                .intersect(Rect::new(0.0, 0.0, 1.0, 1.0))
        });
    // The area transition panel's, kept whole as the bubble is (it stands
    // across the middle column's edges), in the HUD's image.
    let label = window
        .and_then(|window| ui_state.as_deref_mut()?.transition_rect(window))
        .map(|[left, top, right, bottom]| {
            Rect::new(left, top, right, bottom)
                .inflate(BUBBLE_MARGIN)
                .intersect(Rect::new(0.0, 0.0, 1.0, 1.0))
        });
    // The status summaries' (an experience gain's notice by the minimap),
    // kept whole so too: else the minimap's and the columns' cuts slice it.
    let summary = window
        .and_then(|window| ui_state.as_deref_mut()?.summary_rect(window))
        .map(|[left, top, right, bottom]| {
            Rect::new(left, top, right, bottom)
                .inflate(BUBBLE_MARGIN)
                .intersect(Rect::new(0.0, 0.0, 1.0, 1.0))
        });
    let aspect = size.x as f32 / size.y.max(1) as f32;
    // Where the HUD draws its minimap, action bar, portraits, quick menu
    // and the own bars (none on a menu's screen or with `wrist_hud` off).
    let parts = (settings.wrist_hud > 0.5 && !menu)
        .then(|| window.and_then(|window| ui_state.as_deref_mut()?.hud_parts(window, classic.on)))
        .flatten()
        .map(|parts| {
            parts.map(|part| {
                part.map(|[left, top, right, bottom]| Rect::new(left, top, right, bottom))
            })
        })
        .unwrap_or([None; 9]);
    // A margin round what is cut out of the panel; the bars copied to the
    // forearm taken exactly (a margin would show the portrait beside them).
    let grown = |part: Option<Rect>| {
        part.map(|part| {
            part.inflate(WRIST_MARGIN)
                .intersect(Rect::new(0.0, 0.0, 1.0, 1.0))
        })
    };
    let [
        map,
        bar,
        portraits,
        quick,
        vitality,
        force,
        stealth,
        solo,
        status,
    ] = parts;
    // The status icons kept whole with room round them (an icon's art
    // may stand a little past its control), but the room stopping short of
    // what stands beside them (else a sliver of it shows with the icons
    // wherever it is meant to hide).
    let status_room = status.map(|part| {
        part.inflate(STATUS_MARGIN)
            .intersect(Rect::new(0.0, 0.0, 1.0, 1.0))
    });
    let neighbours = match (status_room, window) {
        (Some(room), Some(window)) => ui_state
            .as_deref_mut()
            .map(|ui| ui.hud_neighbours(window, [room.min.x, room.min.y, room.max.x, room.max.y]))
            .unwrap_or_else(Vec::new),
        _ => Vec::new(),
    };
    let status = status.zip(status_room).map(|(tight, grown)| {
        let beside: Vec<Rect> = neighbours
            .iter()
            .map(|(_, [l, t, r, b])| Rect::new(*l, *t, *r, *b))
            .collect();
        room_short_of(tight, grown, &beside)
    });
    if *status_seen != status {
        *status_seen = status;
        let lit = ui_state
            .as_deref()
            .and_then(|ui| ui.vm.hud.as_ref())
            .map(|hud| hud.lit.clone());
        let beside: Vec<&str> = neighbours.iter().map(|(tag, _)| tag.as_str()).collect();
        info!(
            "vr: status icons lit {lit:?}, kept whole at {status:?} (share of the view), beside {beside:?}"
        );
    }
    // The lit stealth and solo toggles, on the forearm past the bars.
    let toggles: Vec<Rect> = [stealth, solo].into_iter().flatten().collect();
    let [map, portraits, quick] = [map, portraits, quick].map(grown);
    // The action bar with more room: its slots' frames stand a little past
    // their controls, and a sliver of one stayed on the HUD when the bar
    // hid (seen on the ground, lower left).
    let bar = bar.map(|part| {
        part.inflate(BAR_MARGIN)
            .intersect(Rect::new(0.0, 0.0, 1.0, 1.0))
    });
    // The boxes of the popups over play: a container's, a message's
    // (`box_pieces`).
    let boxes: Vec<Rect> = window
        .filter(|_| menu)
        .zip(ui_state.as_deref())
        .map(|(window, ui)| ui.popup_boxes(window))
        .unwrap_or_default()
        .into_iter()
        .map(|[left, top, right, bottom]| Rect::new(left, top, right, bottom))
        .collect();
    // Popups' boxes alone, the HUD and the dark round them left out; any
    // other menu whole; the power wheel whole but for the quick menu's
    // buttons; a conversation's two boxes of words; in play the HUD's
    // columns spread.
    let flat = theatre.on.then(|| theatre.image.clone()).flatten();
    panel.pieces = if let Some(flat) = &flat {
        // Flat as the window shows it: the view under the screens.
        std::iter::once(vr::Piece {
            opaque: true,
            ..vr::Piece::whole(flat.clone())
        })
        .chain(images.iter().cloned().map(vr::Piece::whole))
        .collect()
    } else if !boxes.is_empty() {
        box_pieces(&composite.screens, &boxes)
    } else if menu {
        images.iter().cloned().map(vr::Piece::whole).collect()
    } else if wheeling {
        // The minimap cut out and put back `map_scale` times as large. The
        // lit status icons (the journal's, an item's) and the area label
        // stay where they are, whole, whatever is cut round them.
        let whole = merged(label.into_iter().chain(status).chain(summary));
        let holes: Vec<Rect> = quick
            .into_iter()
            .chain(map)
            .flat_map(|hole| without_all(hole, &whole))
            .collect();
        let kept = without_all(Rect::new(0.0, 0.0, 1.0, 1.0), &holes);
        let mut pieces: Vec<vr::Piece> = images
            .iter()
            .flat_map(|image| {
                kept.iter()
                    .map(|part| vr::Piece::part(image.clone(), *part, Vec2::ZERO))
            })
            .collect();
        if let Some(map) = map {
            pieces.extend(images.iter().map(|image| {
                vr::Piece::part(image.clone(), map, Vec2::ZERO).scaled(settings.map_scale)
            }));
        }
        pieces
    } else if let Some(placed) = &talk {
        // While the line plays it stands in the bottom bar and the top one
        // is empty; once the replies show, the line moves to the top bar
        // and the replies (and the Leave row) fill the bottom one
        // (`ui::screens::dialog`).
        let dialog = ui_state.as_deref().and_then(|ui| ui.vm.dialog.as_ref());
        let said =
            dialog.is_some_and(|dialog| dialog.said.iter().any(|b| !b.is_ascii_whitespace()));
        let answering = dialog.is_some_and(|dialog| !dialog.replies.is_empty());
        talk_pieces(
            &images,
            placed,
            [said && answering, said || answering],
            &settings,
        )
    } else {
        // The crosshair along the right hand; the quick menu's buttons
        // nowhere (the menu button opens them all); the portraits, the
        // action bar where they were, only a while; the minimap nowhere;
        // the own bars also copied on the left forearm.
        // Off (`crosshair` 0): the middle cut out all the same, shown nowhere.
        // Classic KOTOR combat: no crosshair (the pointer aims), the
        // portraits, the bar and the minimap always shown (`classic`).
        let shows_crosshair = settings.crosshair >= 0.5 && !classic.on;
        let crosshair = (!classic.on
            && (settings.crosshair_distance > 0.0 || !shows_crosshair))
            .then(|| crosshair_rect(aspect, settings.crosshair_size));
        let (portraits_alpha, bar_alpha, map_alpha) = if classic.on {
            (1.0, 1.0, 1.0)
        } else {
            // The minimap: the Commlink's map, and the power wheel's.
            (portraits_alpha, bar_alpha, 0.0)
        };
        let holes: Vec<Rect> = [map, bar, portraits, quick]
            .into_iter()
            .flatten()
            .chain(crosshair)
            .chain(toggles.iter().copied())
            .collect();
        // Kept whole, each in the column it stands in: the area
        // transition panel (across the middle column's edges), the status
        // icons (over the minimap's corner, which hangs elsewhere).
        let kept = merged(label.into_iter().chain(status).chain(summary));
        let mut pieces = hud_pieces(&images, &settings, (bubble, &kept), &holes, classic.on);
        // The kept parts drawn last (over the minimap, the bar and the
        // portraits, which stand by them).
        let kept_pieces = pieces.split_off(pieces.len() - kept.len() * images.len());
        let cut: Vec<Rect> = crosshair
            .into_iter()
            .chain(toggles.iter().copied())
            .collect();
        for (part, grow, alpha) in [
            (portraits, settings.portraits_scale, portraits_alpha),
            (bar, 1.0, bar_alpha),
            (map, settings.map_scale, map_alpha),
        ] {
            if let Some(part) = part.filter(|_| alpha > 0.0) {
                pieces.extend(panel_part(&images, &settings, part, &cut, (grow, alpha)));
            }
        }
        pieces.extend(kept_pieces);
        pieces.extend(hung_pieces(
            &images,
            // Both hands on a weapon: the forearm's bars hide.
            (
                vitality.filter(|_| !two_handed.0),
                force.filter(|_| !two_handed.0),
                crosshair.filter(|_| armed && shows_crosshair),
            ),
            // The Commlink's buttons show them there instead.
            if settings.commlink >= 0.5 && !classic.on {
                &[]
            } else {
                &toggles
            },
            aspect,
            &settings,
        ));
        pieces
    };
    panel.mounts = mounts(&settings);
    // Classic KOTOR combat's floating HUD at the target's depth
    // (`hud_pieces`): its menu point, where its action boxes stand.
    let far = targeted
        .as_deref()
        .filter(|_| classic.play)
        .and_then(crate::target_view::Targeted::menu_point)
        .map(|point| crate::scene::game_to_bevy() * Vec3::from_array(point));
    if panel.far != far {
        panel.far = far;
    }
    // Both hands on a gun: the crosshair along its barrel, the way both
    // hands point it, not the right controller's.
    if two_handed.0
        && let Some(line) = gun_line.0
    {
        panel.mounts[3] = line * Transform::from_xyz(0.0, 0.0, -settings.crosshair_distance);
    }
    panel.pointer_image = Some(composite.screens.clone());
    panel.aspect = size.x as f32 / size.y.max(1) as f32;
    panel.focus = menu || flat.is_some();
    panel.bare = flat.is_none() && !boxes.is_empty();
    panel.shown = !composite.held || flat.is_some();
    // A computer's screen stands before the player as a console, smaller
    // and leaning back (`terminal_*`), while the view stays its eyes'; its
    // camera feed shows in the same place, and so does a pazaak table.
    let computer = ui_state
        .as_deref()
        .is_some_and(|ui| ui.vm.computer.is_some() || ui.vm.camera_feed || ui.vm.pazaak.is_some());
    let console = computer.then(|| vr::Console {
        distance: settings.terminal_distance,
        width: settings.terminal_width,
        down: settings.terminal_down,
        angle: settings.terminal_angle,
    });
    if panel.console != console {
        panel.console = console;
    }
}

/// A bark's bubble at the top middle of the view (`bark_height` down),
/// not over its speaker's head: that place is where the window's camera
/// sees the head, which the headset's eyes do not share, and across the
/// HUD's columns the bubble would be cut where they part. At the middle it
/// stays inside the middle column.
fn bubbles_in_place(ui: Option<ResMut<crate::ui_view::Ui>>, settings: Res<VrSettings>) {
    let Some(mut ui) = ui else {
        return;
    };
    let wanted = Some([0.5, settings.bark_height]);
    if let Some(bark) = ui.vm.bark.as_mut()
        && bark.over != wanted
    {
        bark.over = wanted;
    }
    // The floating target block follows its target, never held under the
    // beam's pointer (`ui_view::Ui::float_free`).
    if !ui.float_free {
        ui.float_free = true;
    }
    // The bars over enemies' heads sized `enemy_bars` (0: hidden).
    if ui.overhead_scale != settings.enemy_bars {
        ui.overhead_scale = settings.enemy_bars;
    }
    let hidden = settings.enemy_bars <= 0.0;
    if ui.vm.target_bars_hidden != hidden {
        ui.vm.target_bars_hidden = hidden;
    }
}

/// A conversation laid out in one column (`talk_column` wide), its line
/// and replies left-aligned together (`ui::vm::DialogView::column`): a
/// squarer box, its words lined up.
fn talk_in_a_column(
    ui: Option<ResMut<crate::ui_view::Ui>>,
    settings: Res<VrSettings>,
    theatre: Res<Theatre>,
) {
    // Flat on the panel, the conversation is laid out as the window has it.
    let wanted = (!theatre.on).then(|| settings.talk_column.round() as i32);
    if let Some(mut ui) = ui
        && let Some(dialog) = ui.vm.dialog.as_mut()
        && dialog.column != wanted
    {
        dialog.column = wanted;
    }
}

/// A menu closed within this long of opening (seconds) is logged with the
/// controls held as it did (`log_menus`).
const QUICK_CLOSE_S: f32 = 2.0;

/// Each menu or screen opening and closing in kjk.log, and with a close
/// that came at once (`QUICK_CLOSE_S`) the controls held then: what a
/// report of a window shutting by itself needs (the pad's presses are in
/// the log beside it).
fn log_menus(
    open: Option<Res<crate::ui_view::UiOpen>>,
    controls: Res<vr::VrControls>,
    time: Res<Time<Real>>,
    mut was: Local<Option<(bool, f32)>>,
) {
    let now = open.is_some_and(|open| open.0);
    let at = time.elapsed_secs();
    let (before, since) = was.unwrap_or((false, at));
    if now == before {
        if was.is_none() {
            *was = Some((now, at));
        }
        return;
    }
    let held: Vec<&str> = vr::Control::ALL
        .iter()
        .filter(|control| controls.held(**control))
        .map(|control| control.name())
        .collect();
    if now {
        info!("vr: a menu opened (held: {held:?})");
    } else if at - since < QUICK_CLOSE_S {
        info!(
            "vr: a menu closed {:.2} s after it opened (held: {held:?})",
            at - since
        );
    } else {
        info!("vr: a menu closed");
    }
    *was = Some((now, at));
}

/// How far the beam moves (a share of the window's height) before the
/// cursor follows it: under a hand's tremble.
const STILL_SHARE: f32 = 0.003;
/// After a stick moved a menu's cursor, how far the beam must move (a
/// share of the window's height) before it is the cursor again.
const NAV_SHARE: f32 = 0.05;
/// A stick pushed this far moves a menu's cursor (`ui_input::STICK`).
const NAV_STICK: f32 = 0.5;

/// How far the right trigger is pulled to click, and let go to let go.
const CLICK_AT: f32 = 0.6;
const LET_GO_AT: f32 = 0.4;

/// While a menu or a conversation is up, the right controller is the
/// mouse: the cursor goes where its beam meets the panel (`vr::VrPointer`,
/// in the screens' image, which is laid out as the window is), and the
/// right trigger is the left button (the pad does not see it then:
/// `vr::PointerClaim`). The beam shows meanwhile. So too in Classic KOTOR
/// combat's play (`classic`), but there the cursor follows the beam to
/// the world wherever it is not on the HUD.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn point_and_click(
    pointer: Res<vr::VrPointer>,
    triggers: Res<vr::VrTriggers>,
    open: Option<Res<crate::ui_view::UiOpen>>,
    mut ui: Option<ResMut<crate::ui_view::Ui>>,
    (mut classic, right_aims, last_camera, pointer_ray, sight): (
        ResMut<classic::ClassicVr>,
        Query<(&GlobalTransform, &vr::Tracked), With<vr::RightAim>>,
        Option<Res<crate::hud_api::LastSceneCamera>>,
        Option<ResMut<crate::hud_api::PointerRay>>,
        Option<Res<crate::hud_api::HeadSight>>,
    ),
    mut claim: ResMut<vr::PointerClaim>,
    mut laser: ResMut<vr::VrLaser>,
    mut windows: Query<&mut Window, With<PrimaryWindow>>,
    (mut mouse, mut swallowed): (
        ResMut<ButtonInput<MouseButton>>,
        Option<ResMut<crate::swallow::Swallowed>>,
    ),
    sticks: Res<vr::VrSticks>,
    (mut held, mut still, mut nav_from): (Local<bool>, Local<Option<Vec2>>, Local<Option<Vec2>>),
    listening: Res<remap::Listening>,
    (time, mod_cursor, mut confirm, controls, mut wheel, window_ids, mut last_pull, mut wheeled): (
        Res<Time>,
        Option<Res<crate::view_mods::ModCursor>>,
        ResMut<classic::ConfirmPulse>,
        Res<vr::VrControls>,
        MessageWriter<bevy::input::mouse::MouseWheel>,
        Query<Entity, With<PrimaryWindow>>,
        Local<Option<(f64, bool)>>,
        Local<bool>,
    ),
) {
    let menu = open.is_some_and(|open| open.0);
    let talking = ui.as_deref().is_some_and(|ui| ui.vm.dialog.is_some());
    // Classic KOTOR combat in play: the right hand is the pointer (`classic`).
    let classic_play = classic.on && !menu && !talking;
    if classic.play != classic_play {
        classic.play = classic_play;
    }
    let wanted = menu || talking || classic_play;
    // The world picks follow the right hand's beam then.
    let beam = right_aims
        .iter()
        .find(|(_, tracked)| tracked.0)
        .map(|(aim, _)| classic::game_ray(aim))
        .filter(|_| classic_play);
    if let Some(mut pointer_ray) = pointer_ray
        && pointer_ray.0 != beam
    {
        pointer_ray.0 = beam;
    }
    if claim.0 != wanted {
        claim.0 = wanted;
    }
    if laser.shown != wanted {
        laser.shown = wanted;
    }
    // The pointer in the game's own screens' colour: KOTOR's blue, KOTOR
    // II's green.
    let tint = ui
        .as_deref()
        .and_then(|ui| ui.assets.as_ref())
        .map(|assets| ui::paint::Palette::of(assets.game).base);
    if laser.tint != tint {
        laser.tint = tint;
    }
    // The cursor follows the beam, but not its tremble: a hand's (or a
    // tracker's) shake moved the mouse every frame, and every move of the
    // mouse put the list's cursor back on the row under it, undoing the
    // stick's moves down the list. It moves once the beam is
    // `STILL_SHARE` of the window's height away, and after the sticks move
    // a menu's cursor (or scroll), only once the beam is `NAV_SHARE` away
    // from where it was then.
    if !wanted {
        *still = None;
        *nav_from = None;
    }
    // Where the cursor goes: where the beam meets the panel; in Classic
    // play only there on the HUD, else where the window's camera sees what
    // the beam aims at.
    let size = windows.single().map(|window| window.size()).ok();
    let mut on_hud = false;
    let aimed = size.and_then(|size| {
        let on_panel = pointer.at.map(|at| at * size);
        if !classic_play {
            return on_panel;
        }
        let hud = on_panel.filter(|point| {
            ui.as_deref_mut()
                .is_some_and(|ui| ui.captures_hud_point(point.to_array()))
        });
        on_hud = hud.is_some();
        hud.or_else(|| {
            let camera = last_camera
                .as_deref()
                .and_then(crate::hud_api::view_camera_of);
            let sight = sight.as_deref().and_then(|sight| sight.0);
            classic::cursor_along((camera.as_ref(), sight.as_ref()), beam?, size)
        })
    });
    // Off the HUD the beam passes the panel into the world.
    let through = classic_play && !on_hud;
    if laser.through != through {
        laser.through = through;
    }
    if wanted
        && let Some(point) = aimed
        && let Ok(mut window) = windows.single_mut()
    {
        let height = window.height().max(1.0);
        if !classic_play && (sticks.left.length() > NAV_STICK || sticks.right.length() > NAV_STICK)
        {
            *nav_from = Some(point);
        }
        if nav_from.is_some_and(|from| from.distance(point) > NAV_SHARE * height) {
            *nav_from = None;
        }
        let moves = nav_from.is_none()
            && still.is_none_or(|was| was.distance(point) > STILL_SHARE * height);
        if moves {
            *still = Some(point);
            if window.cursor_position() != Some(point) {
                window.set_cursor_position(Some(point));
            }
        }
    }
    // Classic play: the right stick up or down over the HUD turns the
    // mouse wheel once a push (over the target's action boxes: the next
    // action, as the wheel does there); not with the right grip held (its
    // menu by the portrait, `scheme`'s `classic_self_*`).
    let wheel_y = (classic_play
        && on_hud
        && !controls.held(vr::Control::RightGrip)
        && sticks.right.y.abs() > sticks.right.x.abs())
    .then_some(sticks.right.y)
    .filter(|y| y.abs() > classic::WHEEL_STICK);
    if let Some(y) = wheel_y.filter(|_| !*wheeled)
        && let Ok(window) = window_ids.single()
    {
        wheel.write(bevy::input::mouse::MouseWheel {
            unit: bevy::input::mouse::MouseScrollUnit::Line,
            x: 0.0,
            y: y.signum(),
            window,
            phase: bevy::input::touch::TouchPhase::Moved,
        });
    }
    *wheeled = wheel_y.is_some();
    // The Controls page listening: the trigger binds, and clicks nothing.
    let pulled =
        wanted && !listening.on() && triggers.right > if *held { LET_GO_AT } else { CLICK_AT };
    // A press something took (`swallow`: the one that closed a menu or
    // picked a reply) is over with the trigger let go or pulled anew. No
    // mouse event says so, and the trigger clicked nothing more until then.
    if pulled != *held
        && let Some(swallowed) = swallowed.as_deref_mut()
    {
        swallowed.forget_button(MouseButton::Left);
    }
    // Classic play: a second pull soon after one on an object in the world
    // is a double click: KOTOR's confirm on the selected target (a
    // container opens), not a second click (by then its target block may
    // float under the beam).
    let now = time.elapsed_secs_f64();
    let double = pulled
        && !*held
        && classic_play
        && last_pull.is_some_and(|(at, on_object)| on_object && now - at < classic::DOUBLE_PULL_S);
    if double {
        confirm.0 = scheme::PULSE_S;
        *last_pull = None;
        *held = pulled;
        return;
    }
    if pulled && !*held {
        use mod_abi::view::pick_kind;
        let on_object = classic_play
            && !on_hud
            && mod_cursor
                .as_deref()
                .and_then(|cursor| cursor.pick)
                .is_some_and(|pick| {
                    matches!(
                        pick.hit_kind,
                        pick_kind::ACTOR | pick_kind::DOOR | pick_kind::PLACEABLE
                    ) && pick.entity_id != mod_abi::NO_ID
                });
        *last_pull = Some((now, on_object));
        // A click is where the beam is, still or not.
        if let Some(point) = aimed
            && let Ok(mut window) = windows.single_mut()
        {
            *still = Some(point);
            *nav_from = None;
            if window.cursor_position() != Some(point) {
                window.set_cursor_position(Some(point));
            }
        }
        mouse.press(MouseButton::Left);
    } else if !pulled && *held {
        mouse.release(MouseButton::Left);
    }
    *held = pulled;
}

/// Lets go of the cursor `sim_host::grab_cursor` takes, while a headset
/// plays (an OpenXR session came up, so the virtual pad is there).
fn free_cursor(mut windows: Query<&mut CursorOptions, With<PrimaryWindow>>) {
    for mut cursor in &mut windows {
        if cursor.grab_mode != CursorGrabMode::None {
            cursor.grab_mode = CursorGrabMode::None;
            cursor.visible = true;
        }
    }
}

/// How slowly a first-person eye follows its body's head (seconds): the
/// head's bob in a swing or a step is smoothed away, a crouch comes through.
const STEADY_S: f32 = 0.3;
/// An eye this far from its steadied place (metres) is taken at once (a
/// new body, a cut).
const STEADY_JUMP_M: f32 = 0.6;

/// The eyes stand this share of the body's model's height over its soles
/// (`cast::BodyHeights`), standing.
const EYE_SHARE: f32 = 0.93;
/// The animated eye below this share of the standing eye height crouches
/// (or rolls, or lies), and the view goes down with it.
const CROUCH_SHARE: f32 = 0.8;
/// The farthest the view stands off the body's root across (metres).
const ACROSS_M: f32 = 0.12;

/// The first-person eye's place off its body's root, smoothed, and the
/// body it is off.
#[derive(Default)]
struct Steady(Option<(Entity, Vec3)>);

/// How high the eyes stand in a suit: with the suit's own (`helmet::eyes`),
/// which go down as it leans forward and up and down with its steps. Of
/// the steps, only `suit_bob` is ridden: the rest is left about the height
/// averaged over `BOB_MEAN_S`.
#[derive(Default)]
struct SuitBob {
    /// The body, its eyes' height over its root averaged, and the height
    /// last given.
    mean: Option<(Entity, f32, f32)>,
}

/// How long the eyes' average height is taken over (seconds): longer than
/// a step in a suit, so the step stands out from it.
const BOB_MEAN_S: f32 = 2.0;

impl SuitBob {
    /// The eyes' height (metres) over the root of `body` this frame, the
    /// suit's own at `up`; held where it was while `held` (a conversation).
    fn step(&mut self, (body, up): (Entity, f32), bob: f32, held: bool, dt: f32) -> f32 {
        let (mean, last) = match self.mean {
            Some((was, mean, last)) if was == body => (mean, last),
            _ => (up, up),
        };
        if held {
            self.mean = Some((body, mean, last));
            return last;
        }
        let mean = mean + (up - mean) * (dt / BOB_MEAN_S).min(1.0);
        let height = mean + (up - mean) * bob;
        self.mean = Some((body, mean, height));
        height
    }
}

/// The play space's anchor: the game camera. In first person its eye is
/// the body's head, which bobs with every swing and step of the animation;
/// the headset's view keeps to the body's root exactly but follows the
/// eye's place off it slowly (`STEADY_S`), so the bob does not shake it.
/// Standing, the view stays at the standing eye height (`EYE_SHARE` of the
/// body's height, plus `eye_offset`) and near over the root (`ACROSS_M`),
/// whatever the body plays (a stance, a grenade's throw, a swing); it goes
/// down with the eye only as the body crouches (`CROUCH_SHARE`).
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn anchor_to_camera(
    cameras: Query<&Transform, SceneCamera>,
    eyes: Option<Res<crate::first_person::Eyes>>,
    (heights, settings, open, ui, presented): (
        Option<Res<crate::cast::BodyHeights>>,
        Res<VrSettings>,
        Option<Res<crate::ui_view::UiOpen>>,
        Option<Res<crate::ui_view::Ui>>,
        Option<Res<crate::sim_host::PresentedSnapshot>>,
    ),
    own: Option<Res<crate::sim_host::OwnSeat>>,
    held: Option<Res<crate::play_view::OwnHeld>>,
    (places, parents): (Query<&Transform>, Query<&ChildOf>),
    time: Res<Time>,
    mut anchor: ResMut<vr::VrAnchor>,
    (mut steady, mut was_first, mut in_lock, mut lock_head, mut bob): (
        Local<Steady>,
        Local<Option<bool>>,
        Local<f32>,
        Local<Option<Vec3>>,
        Local<SuitBob>,
    ),
    (nudge, immersive, suit): (
        Res<body::LockNudge>,
        Option<Res<crate::immersive_talk::Immersive>>,
        Res<helmet::Suit>,
    ),
    swap: Option<Res<crate::sim_host::SceneSwap>>,
    (mut recent, mut console_eye, mut console_hold): (
        Local<std::collections::VecDeque<(f32, Vec3)>>,
        Local<Option<Vec3>>,
        ResMut<ConsoleHold>,
    ),
    seat: Option<Res<crate::minigame_view::SeatAt>>,
) {
    let Ok(camera) = cameras.single() else {
        anchor.present = false;
        return;
    };
    anchor.present = true;
    // A terminal's camera feed films from the area's camera: the play
    // space stays where the player stood (the feed shows on the console).
    if ui.as_deref().is_some_and(|ui| ui.vm.camera_feed) {
        anchor.held = true;
        return;
    }
    // A lock turns the character to its foe whatever the head does.
    let who = held.as_deref().and_then(|held| held.who);
    let locked = presented
        .as_deref()
        .zip(who)
        .is_some_and(|(presented, who)| {
            presented
                .0
                .current()
                .get(who)
                .and_then(|body| body.fighter.as_ref())
                .is_some_and(|f| f.saber.lock.is_some())
        });
    let console = ui.as_deref().is_some_and(|ui| ui.vm.computer.is_some());
    // A conversation seen through the character's eyes: its lines turn the
    // character about, not the view.
    let in_talk = immersive.is_some_and(|immersive| immersive.on);
    anchor.turned_about = in_talk;
    anchor.held = open.is_some_and(|open| open.0)
        || locked
        || in_talk
        || ui.is_some_and(|ui| {
            ui.vm.computer.is_some() || ui.vm.camera_feed || ui.vm.pazaak.is_some()
        });
    // A swoop ridden in first person (`swoop_seat`): on its seat, facing
    // where it heads, level.
    // Only in a minigame: a seat left from a race is no place for the eyes.
    let seat = seat
        .and_then(|seat| seat.0)
        .filter(|_| in_minigame(presented.as_deref(), own.as_deref()));
    anchor.rotation = seat.map_or(camera.rotation, |(_, facing)| facing);
    // A minigame's camera (a swoop's rig) is no character's eyes: the play
    // space rides and turns with it, as with a cutscene's.
    let minigame = in_minigame(presented.as_deref(), own.as_deref());
    anchor.first_person = eyes.is_some_and(|eyes| eyes.0.is_some()) && !minigame;
    if *was_first != Some(anchor.first_person) {
        info!("vr: through the character's eyes: {}", anchor.first_person);
        *was_first = Some(anchor.first_person);
    }
    // In one of the two suits (`first_person::is_suit`) the eyes stay in
    // the helmet, however the suit leans; in anything else they stand.
    let in_helmet = suit
        .eyes(&settings, |bone| placed_at(bone, &places, &parents))
        .filter(|_| anchor.first_person);
    let body = held
        .and_then(|held| held.body)
        .filter(|_| anchor.first_person);
    let root = body.and_then(|body| Some((body, placed(body, &places, &parents)?)));
    // The character's own standing eye height (it crouches below a share
    // of it), and where the view stands instead: a height of its own set,
    // and the offset.
    let standing = standing_eyes(heights.as_deref(), who, &settings);
    // In a lock (`lock_view`, with the body the game's, `lock_pose`), the
    // eyes go where the lock's animation has the head (and the body's
    // nudge), not kept standing: else the body leans out before them.
    let step = time.delta_secs() / LOCK_VIEW_S;
    let leaning = locked && settings.lock_view >= 0.5 && settings.lock_pose >= 0.5;
    *in_lock = if leaning {
        (*in_lock + step).min(1.0)
    } else {
        (*in_lock - step).max(0.0)
    };
    anchor.eye = match root {
        Some((body, root)) => {
            let raw = camera.translation - root;
            // The head's place held steady (`LOCK_HEAD_S`): the lock's push
            // and give is seen, not ridden.
            let head = match *lock_head {
                Some(was) if *in_lock > 0.0 => {
                    was.lerp(raw, (time.delta_secs() / LOCK_HEAD_S).min(1.0))
                }
                _ => raw,
            };
            *lock_head = Some(head);
            let off = upright(raw, standing).lerp(head + nudge.0, *in_lock);
            let kept = match steady.0 {
                // In a conversation the eyes keep their place over the body,
                // whatever it plays and however it turns; only a crouch or
                // getting up moves them, up and down.
                Some((was, kept)) if was == body && in_talk => {
                    let off = Vec3::new(kept.x, off.y, kept.z);
                    kept.lerp(off, (time.delta_secs() / STEADY_S).min(1.0))
                }
                Some((was, kept)) if was == body && kept.distance(off) < STEADY_JUMP_M => {
                    kept.lerp(off, (time.delta_secs() / STEADY_S).min(1.0))
                }
                _ => off,
            };
            steady.0 = Some((body, kept));
            // As high as the suit's own eyes. Across, they stay over the
            // root, and the drawn suit is moved to have its helmet round
            // them (`body::reach`): the view does not swing as it leans.
            let height = in_helmet.filter(|_| !locked).map(|eyes| {
                let up = bob.step(
                    (body, eyes.y - root.y),
                    settings.suit_bob,
                    in_talk,
                    time.delta_secs(),
                );
                up + standing.map_or(0.0, |(own, wanted)| wanted - own)
            });
            root + Vec3::new(kept.x, height.unwrap_or(kept.y), kept.z)
        }
        None => {
            steady.0 = None;
            *bob = SuitBob::default();
            // The Hawk's turret: the eyes a little forward of the rig's
            // camera, past the cockpit's edges the headset's wide view
            // shows round it.
            let turret = in_turret(presented.as_deref(), own.as_deref(), swap.as_deref());
            let forward = if turret {
                camera.rotation * Vec3::NEG_Z * TURRET_FORWARD_M
            } else {
                Vec3::ZERO
            };
            seat.map_or(camera.translation + forward, |(eyes, _)| eyes)
        }
    };
    // A console (a computer's conversation through the character's eyes)
    // holds the eyes where they stood just before it: KOTOR 2 moves the
    // player onto a terminal's use point as its conversation starts (a
    // jump of up to 2 m, seen as a pull), and the character's use
    // animation sways its head meanwhile. Let go when it closes.
    let now = time.elapsed_secs();
    while recent
        .front()
        .is_some_and(|(at, _)| now - at > CONSOLE_EYE_BEFORE_S)
    {
        recent.pop_front();
    }
    let actual = anchor.eye;
    match (console && anchor.first_person, *console_eye) {
        (true, Some(held)) => anchor.eye = held,
        (true, None) => {
            let held = recent.front().map_or(anchor.eye, |(_, eye)| *eye);
            info!(
                "vr: a console's eyes held where they stood, {:.2} m from where the character's are now",
                held.distance(anchor.eye)
            );
            *console_eye = Some(held);
            anchor.eye = held;
        }
        (false, _) => {
            *console_eye = None;
            recent.push_back((now, anchor.eye));
        }
    }
    // The drawn body goes with the held eyes (`body::reach`), not ahead of
    // them where the game put the character.
    let offset = anchor.eye - actual;
    if console_hold.0 != offset {
        console_hold.0 = offset;
    }
}

/// First-person conversations (`talk_first_person`, `immersive_talk`): told
/// whether the player wants them, and where the headset's eyes are, which
/// those in the conversation look at.
fn immersive_talks(
    settings: Res<VrSettings>,
    eyes: Query<&GlobalTransform, With<vr::XrCamera>>,
    mut immersive: ResMut<crate::immersive_talk::Immersive>,
) {
    let wanted = settings.own_eyes_talk();
    if immersive.wanted != wanted {
        immersive.wanted = wanted;
    }
    let (sum, count) = eyes.iter().fold((Vec3::ZERO, 0.0), |(sum, n), eye| {
        (sum + eye.translation(), n + 1.0)
    });
    let between = (immersive.on && count > 0.0)
        .then(|| crate::scene::game_to_bevy().inverse() * (sum / count));
    if immersive.eyes != between {
        immersive.eyes = between;
    }
}

/// How far the eyes are held from where the character's are while a
/// console is up (`anchor_to_camera`; zero otherwise): the drawn own body
/// is moved by as much (`body::reach`).
#[derive(Resource, Default)]
pub(crate) struct ConsoleHold(pub Vec3);

/// How long before a console opens the eyes it holds were (s): before the
/// jump onto the terminal's use point, which comes the frame its
/// conversation starts (or a frame before it shows).
const CONSOLE_EYE_BEFORE_S: f32 = 0.2;

/// How far forward of the turret rig's camera the eyes stand (metres).
const TURRET_FORWARD_M: f32 = 0.1;

/// Seconds between two timing lines in kjk.log (`log_timings`).
const TIMINGS_EVERY_S: f32 = 10.0;

/// Passes named in a timing line, the costliest first.
const TIMINGS_PASSES: usize = 8;

/// What `log_timings` adds up between two lines: the frames and their
/// seconds, and each pass's GPU ms (summed over every view) per frame.
#[derive(Default)]
struct Timings {
    seconds: f32,
    frames: u32,
    passes: std::collections::HashMap<String, (Option<std::time::Instant>, f64, u32)>,
}

/// With `KJK_GPU_TIMES=1`, every `TIMINGS_EVERY_S` a line in kjk.log: the
/// frame time, the GPU's milliseconds a frame (Bevy's render diagnostics,
/// each pass summed over every view: both eyes and the window) and the
/// costliest passes, and whether the window mirrors the headset, to
/// compare the window's cost (`window_mirror` on and off).
fn log_timings(
    store: Option<Res<bevy::diagnostic::DiagnosticsStore>>,
    time: Res<Time<Real>>,
    mirroring: Option<Res<vr::Mirroring>>,
    mut timings: Local<Timings>,
) {
    timings.seconds += time.delta_secs();
    timings.frames += 1;
    if let Some(store) = store {
        for diagnostic in store.iter() {
            let path = diagnostic.path().as_str();
            let Some(pass) = path
                .strip_prefix("render/")
                .and_then(|inner| inner.strip_suffix("/elapsed_gpu"))
            else {
                continue;
            };
            let Some(newest) = diagnostic.measurements().map(|m| m.time).max() else {
                continue;
            };
            let entry = timings
                .passes
                .entry(pass.to_string())
                .or_insert((None, 0.0, 0));
            if entry.0 == Some(newest) {
                continue;
            }
            entry.0 = Some(newest);
            entry.1 += diagnostic
                .measurements()
                .filter(|m| m.time == newest)
                .map(|m| m.value)
                .sum::<f64>();
            entry.2 += 1;
        }
    }
    if timings.seconds < TIMINGS_EVERY_S {
        return;
    }
    let frame_ms = timings.seconds * 1000.0 / timings.frames.max(1) as f32;
    let mut passes: Vec<(String, f64)> = timings
        .passes
        .iter()
        .filter(|(_, (_, _, n))| *n > 0)
        .map(|(pass, (_, sum, n))| (pass.clone(), sum / f64::from(*n)))
        .collect();
    // The top-level passes add up to the frame; their inner ones are in them.
    let total: f64 = passes
        .iter()
        .filter(|(pass, _)| !pass.contains('/'))
        .map(|(_, ms)| ms)
        .sum();
    passes.sort_by(|a, b| b.1.total_cmp(&a.1));
    let most: Vec<String> = passes
        .iter()
        .filter(|(pass, _)| !pass.contains('/'))
        .take(TIMINGS_PASSES)
        .map(|(pass, ms)| format!("{pass} {ms:.2}"))
        .collect();
    info!(
        "vr: timings over {:.0} s: frame {frame_ms:.2} ms ({:.0} fps); GPU {total:.2} ms a frame; window mirrors the eye: {}; costliest (ms): {}",
        timings.seconds,
        1000.0 / frame_ms.max(0.001),
        mirroring.is_some_and(|m| m.0),
        most.join(", ")
    );
    // A pass's newest measurement is kept: a pass that has stopped (FSR
    // after the upscaler is turned off) keeps its last one in the store,
    // and was counted again in every later report, in the GPU time too.
    let newest: Vec<(String, Option<std::time::Instant>)> = timings
        .passes
        .iter()
        .map(|(pass, (newest, _, _))| (pass.clone(), *newest))
        .collect();
    *timings = Timings::default();
    for (pass, newest) in newest {
        timings.passes.insert(pass, (newest, 0.0, 0));
    }
}

/// The window camera's few pixels while the window mirrors the headset
/// (`vr::Mirroring`): its frame is drawn over, so it draws next to none.
const MIRRORED_WIDTH: f32 = 160.0;

/// The window mirrors the headset's right eye (`window_mirror`) while a
/// headset session runs: the game's window camera then draws only a few
/// pixels in the corner (`MIRRORED_WIDTH`), its schedule still running for
/// what every view reads; back to the whole window when it stops.
fn window_mirror(
    settings: Res<VrSettings>,
    mut wanted: ResMut<vr::WindowMirror>,
    mirroring: Res<vr::Mirroring>,
    windows: Query<&Window, With<PrimaryWindow>>,
    mut cameras: Query<(&mut Camera, &RenderTarget), SceneCamera>,
    mut composites: Query<&mut crate::ui_composite::UiComposite>,
) {
    // The window's own HUD stays off the eye's picture.
    for mut composite in &mut composites {
        if composite.mirrored != mirroring.0 {
            composite.mirrored = mirroring.0;
        }
    }
    let want = settings.window_mirror >= 0.5;
    if wanted.0 != want {
        wanted.0 = want;
    }
    let small = windows
        .single()
        .ok()
        .and_then(|window| mirrored_viewport(window.physical_size()));
    for (mut camera, target) in &mut cameras {
        if !matches!(
            target,
            RenderTarget::Window(bevy::window::WindowRef::Primary)
        ) {
            continue;
        }
        let now = camera
            .viewport
            .as_ref()
            .map(|v| (v.physical_position, v.physical_size));
        let ours = small
            .as_ref()
            .map(|v| (v.physical_position, v.physical_size));
        if mirroring.0 {
            if now != ours {
                camera.viewport = small.clone();
            }
        } else if now.is_some()
            && now.map(|(at, _)| at) == Some(UVec2::ZERO)
            && now.is_some_and(|(_, size)| size.x == MIRRORED_WIDTH as u32)
        {
            camera.viewport = None;
        }
    }
}

/// The window camera's viewport while mirrored: `MIRRORED_WIDTH` wide in
/// the corner, the window's shape.
fn mirrored_viewport(window: UVec2) -> Option<bevy::camera::Viewport> {
    if window.x == 0 || window.y == 0 {
        return None;
    }
    let width = (MIRRORED_WIDTH as u32).min(window.x);
    let height =
        ((width as f32 * window.y as f32 / window.x as f32).round() as u32).clamp(1, window.y);
    Some(bevy::camera::Viewport {
        physical_position: UVec2::ZERO,
        physical_size: UVec2::new(width, height),
        ..default()
    })
}

/// A minigame's controls and its HUD for a headset: the left stick's
/// across `swoop_steer` times (a swoop's steering), the rig's HUD
/// `swoop_hud_spread` times as far from the middle, and a swoop ridden from
/// its seat (`swoop_seat`, its HUD before you, small); else as they are,
/// but that in a suit's helmet (`helmet::Suit`) the left stick's across does
/// not walk.
#[allow(clippy::type_complexity)]
fn minigame_tuning(
    settings: Res<VrSettings>,
    (presented, own, swap): (
        Option<Res<crate::sim_host::PresentedSnapshot>>,
        Option<Res<crate::sim_host::OwnSeat>>,
        Option<Res<crate::sim_host::SceneSwap>>,
    ),
    (mut gain, open, suit, anchor): (
        ResMut<vr::LeftStickGain>,
        Option<Res<crate::ui_view::UiOpen>>,
        Res<helmet::Suit>,
        Res<vr::VrAnchor>,
    ),
    mut spread: ResMut<crate::minigame_view::HudSpread>,
    (mut seat, mut seat_at): (
        ResMut<crate::minigame_view::SwoopSeat>,
        ResMut<crate::minigame_view::SeatAt>,
    ),
) {
    let minigame = in_minigame(presented.as_deref(), own.as_deref());
    // The turret is the right stick's: the left stick's across turns it not.
    let turret = in_turret(presented.as_deref(), own.as_deref(), swap.as_deref());
    let seated = minigame && !turret && settings.swoop_seat >= 0.5;
    // A menu over a race reads the stick as it is: steering's gain made a
    // resting stick's drift move the first row of the page it opened.
    let menu = open.is_some_and(|open| open.0);
    let (steer, hud) = if turret {
        (if menu { 1.0 } else { 0.0 }, settings.swoop_hud_spread)
    } else if seated && menu {
        (1.0, settings.swoop_seat_hud_spread)
    } else if menu && minigame {
        (1.0, settings.swoop_hud_spread)
    } else if seated {
        (settings.swoop_steer, settings.swoop_seat_hud_spread)
    } else if minigame {
        (settings.swoop_steer, settings.swoop_hud_spread)
    } else if suit.worn() && anchor.first_person && !menu {
        // Out of a suit's helmet there are no steps aside: its body swings
        // round them. The stick's along still walks.
        (0.0, 1.0)
    } else {
        (1.0, 1.0)
    };
    if gain.0 != steer {
        gain.0 = steer;
    }
    if spread.0 != hud {
        spread.0 = hud;
    }
    // A swoop race on the seat; the turret keeps its rig's view.
    let asked = seated.then(|| crate::minigame_view::SeatAsked {
        up: settings.swoop_seat_up,
        forward: settings.swoop_seat_forward,
        ahead: settings.swoop_hud_ahead,
        down: settings.swoop_hud_down,
        size: settings.swoop_hud_size,
        tilt_degrees: settings.swoop_hud_tilt,
    });
    if seat.0 != asked {
        seat.0 = asked;
    }
    // Out of the race the seat is gone: else the eyes stayed where the
    // swoop was last, in third person (the minigame's view no longer
    // runs to say so).
    if !seated && seat_at.0.is_some() {
        seat_at.0 = None;
    }
}

/// The screens' pad hint bar ("B Back") never drawn: the controllers are
/// no pad it could name.
fn no_pad_hints(ui: Option<ResMut<crate::ui_view::Ui>>) {
    if let Some(mut ui) = ui
        && !ui.vm.pad_hints_hidden
    {
        ui.vm.pad_hints_hidden = true;
    }
}

/// How long the view takes to go to the head in a lock, and back (s).
const LOCK_VIEW_S: f32 = 0.3;
/// How slowly the view follows the head in a lock (s): its lean, not the
/// lock's back and forth.
const LOCK_HEAD_S: f32 = 1.2;

/// The control scheme (`scheme::Map`): the game's own with the player's
/// `vr_controllers/scheme.ini` over it, the file written from the game's
/// own where it is missing.
/// Where the control scheme's file is.
fn scheme_path() -> std::path::PathBuf {
    std::path::Path::new(vr::profiles::FOLDER).join(vr::profiles::SCHEME_FILE)
}

fn load_scheme() -> scheme::Map {
    let path = scheme_path();
    if !path.exists() {
        let written = std::fs::create_dir_all(vr::profiles::FOLDER)
            .and_then(|()| std::fs::write(&path, scheme::DEFAULT_SCHEME));
        if let Err(error) = written {
            warn!(
                "vr: control scheme: {} could not be written: {error}",
                path.display()
            );
        }
    }
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) => {
            warn!(
                "vr: control scheme: {} unread ({error}); the game's own",
                path.display()
            );
            return scheme::Map::default();
        }
    };
    let text = match scheme::Map::renewed(&text) {
        Some(renewed) => {
            let written = std::fs::write(&path, &renewed);
            info!(
                "vr: control scheme: the newer defaults put into {}, written: {written:?}",
                path.display()
            );
            renewed
        }
        None => text,
    };
    let (map, notes) = scheme::Map::over_default(&text);
    for note in notes {
        warn!("vr: control scheme: {}: {note}", path.display());
    }
    info!(
        "vr: control scheme from {} ({} bindings)",
        path.display(),
        map.0.len()
    );
    map
}

/// Whether a minigame (a swoop race, the Hawk's turret) has the view now
/// (`minigame_view::takes_view`).
fn in_minigame(
    presented: Option<&crate::sim_host::PresentedSnapshot>,
    own: Option<&crate::sim_host::OwnSeat>,
) -> bool {
    presented.zip(own).is_some_and(|(presented, own)| {
        crate::minigame_view::takes_view(presented.0.current(), own.0)
    })
}

/// The eye's place off the body's root (Bevy's space, metres), kept at the
/// standing eye height asked for and near over the root; `standing` is the
/// character's own standing eye height and the one asked for. Below
/// `CROUCH_SHARE` of its own the body crouches (or rolls, or lies): the
/// view goes down with its eye, in proportion to the height asked for.
fn upright(off: Vec3, standing: Option<(f32, f32)>) -> Vec3 {
    let Some((own, wanted)) = standing else {
        return off;
    };
    let across = Vec3::new(off.x, 0.0, off.z).clamp_length_max(ACROSS_M);
    let up = if off.y < own * CROUCH_SHARE {
        off.y * wanted / own.max(0.1)
    } else {
        wanted
    };
    Vec3::new(across.x, up, across.z)
}

/// `who`'s own standing eye height, and the one asked for (`eye_height`,
/// `eye_offset`).
fn standing_eyes(
    heights: Option<&crate::cast::BodyHeights>,
    who: Option<sim::SimId>,
    settings: &VrSettings,
) -> Option<(f32, f32)> {
    let own = heights?.0.get(&who?).copied()? * EYE_SHARE;
    let wanted = if settings.eye_height > 0.0 {
        settings.eye_height
    } else {
        own
    };
    Some((own, (wanted + settings.eye_offset).max(0.1)))
}

/// Where `entity` stands this frame (Bevy's space), from its and its
/// ancestors' transforms as they stand now.
fn placed(entity: Entity, places: &Query<&Transform>, parents: &Query<&ChildOf>) -> Option<Vec3> {
    placed_at(entity, places, parents).map(|place| Vec3::from(place.translation))
}

/// `entity`'s place so, with its turn.
fn placed_at(
    entity: Entity,
    places: &Query<&Transform>,
    parents: &Query<&ChildOf>,
) -> Option<bevy::math::Affine3A> {
    let mut place = places.get(entity).ok()?.compute_affine();
    let mut at = entity;
    while let Ok(parent) = parents.get(at) {
        at = parent.parent();
        place = places.get(at).ok()?.compute_affine() * place;
    }
    Some(place)
}

#[cfg(test)]
mod piece_tests {
    use super::*;

    /// A material for the systems' checks, standing in for the hub's.
    type TestMaterial = StandardMaterial;

    impl crate::view_material::ViewMaterial for StandardMaterial {
        fn overlay(tint: Vec4, texture: Option<Handle<Image>>) -> Self {
            StandardMaterial {
                base_color: Color::srgba(tint.x, tint.y, tint.z, tint.w),
                base_color_texture: texture,
                ..default()
            }
        }
        fn tint(&self) -> Vec4 {
            self.base_color.to_srgba().to_vec4()
        }
        fn set_tint(&mut self, tint: Vec4) {
            self.base_color = Color::srgba(tint.x, tint.y, tint.z, tint.w);
        }
        fn fadeable(&self) -> Self {
            self.clone()
        }
    }

    impl VrMaterial for StandardMaterial {
        fn glass(&self, _: f32) -> Self {
            self.clone()
        }
    }

    #[test]
    fn a_thrown_saber_is_lifted_and_keeps_its_heading() {
        let level = lifted(Vec3::NEG_Z, 10.0);
        assert!(
            (level.y - 10f32.to_radians().sin()).abs() < 1e-5,
            "{level:?}"
        );
        assert!(level.x.abs() < 1e-6 && level.z < 0.0, "{level:?}");
        let down = Vec3::new(1.0, -1.0, 0.0).normalize();
        let raised = lifted(down, 10.0);
        assert!(
            (raised.y.asin().to_degrees() + 35.0).abs() < 1e-3,
            "{raised:?}"
        );
        assert!(raised.z.abs() < 1e-6 && raised.x > 0.0, "{raised:?}");
        assert_eq!(lifted(Vec3::Y, 10.0), Vec3::Y);
        assert!((lifted(Vec3::NEG_Z, 0.0) - Vec3::NEG_Z).length() < 1e-6);
    }

    #[test]
    fn the_screens_3d_views_keep_off_the_headsets_layers() {
        for layer in [vr::PANEL_LAYER, vr::PANEL_TESTED_LAYER, 31] {
            assert!(
                crate::gui_scene::RESERVED_LAYERS.contains(&layer),
                "{layer}"
            );
        }
    }

    #[test]
    fn the_room_round_the_icons_stops_short_of_their_neighbours() {
        let tight = Rect::new(0.5, 0.1, 0.55, 0.2);
        let grown = tight.inflate(0.01);
        // A bar just left of the icons, a backing under them.
        let bar = Rect::new(0.48, 0.1, 0.495, 0.2);
        let backing = Rect::new(0.45, 0.05, 0.6, 0.25);
        let room = room_short_of(tight, grown, &[bar, backing]);
        assert_eq!(room.min.x, 0.495);
        assert_eq!(room.max.x, grown.max.x);
        assert_eq!((room.min.y, room.max.y), (grown.min.y, grown.max.y));
    }

    #[test]
    fn kept_parts_that_meet_are_kept_as_one() {
        let icon = Rect::new(0.7, 0.1, 0.75, 0.16);
        let notice = Rect::new(0.74, 0.12, 0.95, 0.15);
        let label = Rect::new(0.3, 0.4, 0.6, 0.45);
        let kept = merged([icon, notice, label]);
        assert_eq!(kept.len(), 2);
        assert!(kept.contains(&Rect::new(0.7, 0.1, 0.95, 0.16)));
        assert!(kept.contains(&label));
    }

    #[test]
    fn the_eye_height_asked_for_holds_and_crouches_in_proportion() {
        // Own standing eye 1.6 m; 0.5 m higher asked for.
        let standing = Some((1.6, 2.1));
        let stood = upright(Vec3::new(0.0, 1.62, 0.0), standing);
        assert!((stood.y - 2.1).abs() < 1e-5, "{stood:?}");
        // Crouched to 1.0 m: the view goes down in proportion.
        let crouched = upright(Vec3::new(0.0, 1.0, 0.0), standing);
        assert!((crouched.y - 1.0 * 2.1 / 1.6).abs() < 1e-4, "{crouched:?}");
    }

    #[test]
    fn going_back_waits_after_a_menu_opens_and_until_let_go() {
        use vr::Control;
        let mut grace = MenuGrace::default();
        let none = |_: Control| false;
        let menu = |control: Control| control == Control::Menu;
        assert!(grace.step(false, 0.0, none).is_empty());
        // Opened: going back holds off, pressed or not.
        assert_eq!(grace.step(true, 1.0, none), GOING_BACK.to_vec());
        assert_eq!(grace.step(true, 1.3, menu), GOING_BACK.to_vec());
        // Past the grace: B free, the menu button held through it still off.
        assert_eq!(grace.step(true, 1.9, menu), vec![Control::Menu]);
        // Let go: free; pressed anew, it goes back.
        assert!(grace.step(true, 2.0, none).is_empty());
        assert!(grace.step(true, 2.1, menu).is_empty());
        // Closed and opened again: held off anew.
        assert!(grace.step(false, 3.0, none).is_empty());
        assert_eq!(grace.step(true, 4.0, none), GOING_BACK.to_vec());
    }

    #[test]
    fn an_a_held_as_the_pointer_comes_chooses_nothing_until_let_go() {
        let mut over = HeldOver::default();
        // Pressed in play (it uses a terminal), held as the terminal opens.
        assert!(!over.step(false, true));
        assert!(over.step(true, true));
        assert!(over.step(true, true));
        // Let go, and pressed anew: it chooses.
        assert!(!over.step(true, false));
        assert!(!over.step(true, true));
        // The next one opened with A held off anew.
        assert!(!over.step(false, true));
        assert!(over.step(true, true));
        // Opened with A up (the trigger, X): the first press chooses.
        let mut over = HeldOver::default();
        assert!(!over.step(true, false));
        assert!(!over.step(true, true));
    }

    #[test]
    fn a_and_b_play_the_pad_only_while_pointing() {
        use vr::Control;
        let menu = layered(true);
        assert_eq!(menu.0[Control::A.index()], Some(GamepadButton::South));
        assert_eq!(menu.0[Control::B.index()], Some(GamepadButton::East));
        assert_eq!(menu.0[Control::Menu.index()], Some(GamepadButton::Start));
        // In play nothing plays the pad (the menu button's tap is the
        // scheme's).
        assert!(layered(false).0.iter().all(Option::is_none));
    }

    #[test]
    fn a_popups_box_shows_alone_and_no_part_of_it_twice() {
        let item_box = Rect::new(0.31, 0.23, 0.69, 0.77);
        let asked = Rect::new(0.22, 0.24, 0.58, 0.56);
        let screens = Handle::<Image>::default();
        let pieces = box_pieces(&screens, &[item_box]);
        assert_eq!(pieces, [vr::Piece::part(screens.clone(), item_box, Vec2::ZERO)]);
        // The number box over it: only what stands out is added.
        let pieces = box_pieces(&screens, &[item_box, asked]);
        let area = |rect: Rect| rect.width() * rect.height();
        let shown: f32 = pieces.iter().map(|piece| area(piece.uv)).sum();
        let both = area(item_box) + area(asked) - area(item_box.intersect(asked));
        assert!((shown - both).abs() < 1e-5, "{shown} {both}");
        assert!(box_pieces(&screens, &[]).is_empty());
    }

    #[test]
    fn the_hud_parts_leave_the_panel_or_hang_from_the_hands() {
        let image = Handle::<Image>::default();
        let settings = VrSettings::default();
        let aspect = 16.0 / 9.0;
        let vitality = Rect::new(0.85, 0.8, 0.86, 0.98);
        let force = Rect::new(0.95, 0.8, 0.96, 0.98);
        let crosshair = crosshair_rect(aspect, settings.crosshair_size);
        let hung = hung_pieces(
            &[image.clone()],
            (Some(vitality), Some(force), Some(crosshair)),
            &[],
            aspect,
            &settings,
        );
        assert_eq!(hung.len(), 3);
        // A lit toggle, past the bars towards the elbow.
        let stealth = Rect::new(0.80, 0.9, 0.82, 0.94);
        let with = hung_pieces(
            &[image.clone()],
            (Some(vitality), None, None),
            &[stealth],
            aspect,
            &settings,
        );
        assert_eq!(with.len(), 2);
        assert!(with[1].at.y + with[1].size.y / 2.0 < -settings.vitals_length / 2.0);
        let bars: Vec<_> = hung
            .iter()
            .filter(|piece| piece.mount == vr::Mount::LeftWrist)
            .collect();
        assert_eq!(bars.len(), 2);
        for bar in &bars {
            assert!((bar.size.y - settings.vitals_length).abs() < 1e-5);
            assert!(bar.size.y > bar.size.x, "along the forearm");
        }
        assert!(bars[0].at.x < 0.0 && bars[1].at.x > 0.0, "side by side");
        assert!(hung.iter().any(|piece| piece.mount == vr::Mount::RightAim));
        // The panel keeps none of the holes.
        let map = Rect::new(0.02, 0.02, 0.2, 0.3);
        let holes = [map, crosshair];
        let pieces = hud_pieces(&[image.clone()], &settings, (None, &[]), &holes, false);
        for piece in &pieces {
            assert_eq!(piece.mount, vr::Mount::Panel);
            for hole in holes {
                assert!(
                    piece.uv.intersect(hole).is_empty(),
                    "{piece:?} meets {hole:?}"
                );
            }
        }
        // A part shown a while: where the panel drew it, faded, grown about
        // its middle.
        let portraits = Rect::new(0.8, 0.75, 0.99, 0.99);
        let shown = panel_part(&[image.clone()], &settings, portraits, &[], (1.0, 0.4));
        let grown = panel_part(&[image], &settings, portraits, &[], (2.0, 0.4));
        assert!(!shown.is_empty());
        for (piece, big) in shown.iter().zip(&grown) {
            assert_eq!(piece.alpha, 0.4);
            assert!(portraits.contains(piece.uv.center()));
            assert!((big.size - piece.size * 2.0).length() < 1e-5);
        }
        // The crosshair far along the aim; the bars on the forearm's inner
        // side (+X, towards the body), their top towards the hand.
        let [bars_at, _, _, aim] = mounts(&settings);
        assert!(aim.translation.z < -1.0);
        let face = bars_at.rotation * Vec3::Z;
        assert!(
            face.x > 0.5 && face.z > 0.0 && face.y.abs() < 1e-4,
            "{face}"
        );
        let up = bars_at.rotation * Vec3::Y;
        assert!(up.z < -0.5, "{up}");
    }

    /// The eyes go down with a suit that leans, ride its steps as far as
    /// asked, and stay where they are through a conversation.
    #[test]
    fn the_eyes_go_with_the_suit() {
        let body = Entity::from_raw_u32(7).expect("an entity");
        let dt = 1.0 / 72.0;
        let step = |n: i32| 0.03 * (n as f32 * dt * std::f32::consts::TAU).sin();
        // All of it: exactly the suit's own, with no lag.
        let mut bob = SuitBob::default();
        for n in 0..300 {
            let up = if n < 100 { 1.71 } else { 1.5 } + step(n);
            assert!((bob.step((body, up), 1.0, false, dt) - up).abs() < 1e-5);
        }
        let last = bob.step((body, 1.5), 1.0, false, dt);
        assert_eq!(bob.step((body, 1.2), 1.0, true, dt), last, "held");
        // None of it: the lean is followed, the steps are not.
        let mut steady = SuitBob::default();
        steady.step((body, 1.71), 0.0, false, dt);
        let (mut low, mut high) = (f32::MAX, f32::MIN);
        for n in 0..1440 {
            let at = steady.step((body, 1.5 + step(n)), 0.0, false, dt);
            if n >= 1080 {
                (low, high) = (low.min(at), high.max(at));
            }
        }
        assert!(high - low < 0.008, "{low} to {high}");
        assert!((low - 1.5).abs() < 0.01, "{low}");
    }

    /// Every VR system's parameters can be taken together (a clash, as two
    /// queries of `Transform` one of them writes, stops the app at start).
    #[test]
    fn the_systems_parameters_do_not_clash() {
        fn check<M>(system: impl IntoSystem<(), (), M>) {
            let mut world = World::new();
            let mut system = IntoSystem::into_system(system);
            system.initialize(&mut world);
        }
        check(layer_buttons);
        check(into_actions);
        check(play_scheme);
        check(gestures);
        check(coop::tune_combat);
        check(immersive_talks);
        check(helmet::helmet_glass::<TestMaterial>);
        check(bolt_cones::bolt_cones);
        check(coop::own_pose);
        check(coop::others_logged);
        check(coop::others_posed);
        check(minigame_tuning);
        check(force_gestures);
        check(dress_eyes);
        check(light_eyes);
        check(mirror_eye_effects);
        check(feed_panel);
        check(theatre);
        check(bubbles_in_place);
        check(talk_in_a_column);
        check(point_and_click);
        check(free_cursor);
        check(anchor_to_camera);
        check(helmet::find_suit);
        check(hands::hold);
        check(own_hand::own_hand::<TestMaterial, 0>);
        check(own_hand::own_hand::<TestMaterial, 1>);
        check(own_hand::hands_only::<TestMaterial>);
        check(hands::feedback);
        check(body::find_arms);
        check(body::reach);
        check(body::uncull);
    }

    /// A trigger pull that something took (`swallow`: it closed a menu while
    /// held) does not hold up the pulls after it: no mouse event ever says
    /// that a headset's trigger was let go.
    #[test]
    fn a_taken_pull_does_not_stop_the_trigger_clicking() {
        #[derive(Resource, Default)]
        struct Clicks(u32);
        fn count(mouse: Res<ButtonInput<MouseButton>>, mut clicks: ResMut<Clicks>) {
            clicks.0 += u32::from(mouse.just_pressed(MouseButton::Left));
        }
        fn take(
            mouse: Res<ButtonInput<MouseButton>>,
            mut swallowed: ResMut<crate::swallow::Swallowed>,
            mut taken: Local<bool>,
        ) {
            if !*taken && mouse.pressed(MouseButton::Left) {
                swallowed.button(MouseButton::Left, &mouse);
                *taken = true;
            }
        }
        // Whichever of the two reads the frame first.
        for swallow_first in [false, true] {
            let mut app = App::new();
            app.init_resource::<vr::VrPointer>()
                .init_resource::<vr::VrTriggers>()
                .init_resource::<vr::VrSticks>()
                .init_resource::<vr::VrControls>()
                .init_resource::<vr::PointerClaim>()
                .init_resource::<vr::VrLaser>()
                .init_resource::<classic::ClassicVr>()
                .init_resource::<classic::ConfirmPulse>()
                .init_resource::<remap::Listening>()
                .init_resource::<Time>()
                .init_resource::<ButtonInput<MouseButton>>()
                .init_resource::<ButtonInput<KeyCode>>()
                .init_resource::<crate::swallow::Swallowed>()
                .init_resource::<Clicks>()
                .insert_resource(crate::ui_view::UiOpen(true))
                .add_message::<bevy::input::mouse::MouseWheel>()
                .add_message::<bevy::input::mouse::MouseButtonInput>()
                .add_message::<bevy::input::keyboard::KeyboardInput>()
                .add_message::<bevy::input::keyboard::KeyboardFocusLost>()
                .add_systems(
                    First,
                    |mut mouse: ResMut<ButtonInput<MouseButton>>| mouse.clear(),
                )
                .add_systems(Update, (count, take).chain());
            if swallow_first {
                app.add_systems(
                    PreUpdate,
                    (crate::swallow::hold_up, point_and_click).chain(),
                );
            } else {
                app.add_systems(
                    PreUpdate,
                    (point_and_click, crate::swallow::hold_up).chain(),
                );
            }
            for _ in 0..4 {
                for pull in [1.0, 1.0, 0.0, 0.0] {
                    app.world_mut().resource_mut::<vr::VrTriggers>().right = pull;
                    app.update();
                }
            }
            assert_eq!(app.world().resource::<Clicks>().0, 4, "{swallow_first}");
        }
    }

    #[test]
    fn a_column_without_the_bubble_leaves_four_parts_round_it() {
        let column = Rect::new(0.0, 0.0, 0.34, 1.0);
        let bubble = Rect::new(0.3, 0.2, 0.7, 0.3);
        let parts = without(column, Some(bubble));
        assert_eq!(parts.len(), 3, "above, below, left of it: {parts:?}");
        let area: f32 = parts.iter().map(|part| part.width() * part.height()).sum();
        let cut = column.intersect(bubble);
        assert!((area + cut.width() * cut.height() - 0.34).abs() < 1e-5);
        assert_eq!(without(column, None), vec![column]);
        assert_eq!(
            without(column, Some(Rect::new(0.5, 0.5, 0.6, 0.6))),
            vec![column]
        );
    }

    #[test]
    fn a_part_of_a_column_stands_where_the_whole_column_draws_it() {
        let image = Handle::<Image>::default();
        let column = Rect::new(0.0, 0.0, 0.34, 1.0);
        let whole = column_piece(&image, column, -0.2, 1.2, column);
        let expected = vr::Piece::part(image.clone(), column, Vec2::new(-0.2, 0.0)).scaled(1.2);
        assert_eq!(whole, expected);
        // Its top half stands in the top half of where the column stands.
        let top = column_piece(&image, column, -0.2, 1.2, Rect::new(0.0, 0.0, 0.34, 0.5));
        assert!((top.at.y - (whole.at.y + 0.25 * 1.2)).abs() < 1e-6);
        assert!((top.size.y - 0.6).abs() < 1e-6);
    }
}

#[cfg(test)]
mod eye_upscaling_tests {
    use super::*;
    use crate::temporal::Scale;

    #[test]
    fn the_eyes_upscaler_and_size_follow_their_settings() {
        use crate::temporal::{Antialias, Upscaler};
        let window = Antialias::Msaa(4);
        let mut settings = VrSettings::default();
        // Off by default: the eyes at full size, whatever the window does.
        assert_eq!(settings.eye_upscale, 1.0);
        assert_eq!(
            eye_upscaling(
                &settings,
                Antialias::Upscale(Upscaler::Fsr, Scale::Performance)
            ),
            None
        );
        settings.eye_upscale = 1.0;
        assert_eq!(eye_upscaling(&settings, window), None);
        settings.eye_upscale = 2.0;
        settings.eye_scale = 3.0;
        assert_eq!(
            eye_upscaling(&settings, window),
            Some((EyeUpscaler::Own, Scale::Performance))
        );
        settings.eye_upscale = 3.0;
        settings.eye_scale = 0.0;
        let fsr = if cfg!(feature = "fsr") {
            EyeUpscaler::Fsr
        } else {
            EyeUpscaler::Own
        };
        assert_eq!(eye_upscaling(&settings, window), Some((fsr, Scale::Full)));
        settings.eye_scale = 1.0;
        assert_eq!(
            eye_upscaling(&settings, window).map(|(_, s)| s),
            Some(Scale::Quality)
        );
        // Same as the window: its upscaler and size, whatever eye_scale is.
        settings.eye_upscale = 0.0;
        assert_eq!(eye_upscaling(&settings, Antialias::Msaa(4)), None);
        assert_eq!(eye_upscaling(&settings, Antialias::Taa), None);
        assert_eq!(
            eye_upscaling(
                &settings,
                Antialias::Upscale(Upscaler::Fsr, Scale::Balanced)
            ),
            Some((fsr, Scale::Balanced))
        );
        assert_eq!(
            eye_upscaling(
                &settings,
                Antialias::Upscale(Upscaler::Taa, Scale::UltraPerformance)
            ),
            Some((EyeUpscaler::Own, Scale::Performance))
        );
        assert_eq!(
            eye_upscaling(
                &settings,
                Antialias::Upscale(Upscaler::Dlss, Scale::Quality)
            ),
            Some((EyeUpscaler::Own, Scale::Quality))
        );
        assert_eq!(
            eye_upscaling(&settings, Antialias::Upscale(Upscaler::Dlss, Scale::Full)),
            None
        );
    }
}
