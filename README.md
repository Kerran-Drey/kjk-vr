> **This is kjk VR (unofficial)**, a fork of kjk that plays in a PC VR headset.
> Read **[VR.md](VR.md)** for what it does, how to install it and its controls,
> and get it from this repository's Releases. It is not made or supported by the
> kjk maintainers: report its problems here.

<p align="center"><img src="docs/logo/banner.png" alt="kjk: KOTOR 1, KOTOR 2, in co-op with Jedi Academy combat"></p>

# kjk VR - A KOTOR VR project

**kjk VR** is an unofficial fork of [kjk](https://github.com/kjk-engine/kjk) that plays *Star Wars: Knights of the Old Republic* (with Jedi Academy's combat) in a PC VR headset. You see the game through the character's eyes and use the controllers as hands: you swing a lightsaber yourself, aim a blaster with your hand, throw grenades and cast Force powers with gestures.

It is a fan project. It is not made, endorsed or supported by the kjk maintainers, Lucasfilm, Disney, BioWare, Obsidian, Raven, Aspyr or Meta. Please report problems with the VR fork to the fork, not to kjk.

> Status: **first alpha**. Tested end to end on a Meta Quest 3 over Virtual Desktop on Windows. Expect rough edges (see *Known issues*).

A Rust engine (Bevy, wgpu) that plays **KOTOR** and **KOTOR II** with
**Jedi Academy**'s real-time movement, sabers and Force, plus native co-op.
KOTOR 1 comes first.

It reads the games from installs you own. **No game data is included here or
in any release.**

## Start here
- **[The Discord](https://discord.gg/Htk4tTXCbA)** is where players ask for
  help, report bugs and share mods. We have a dedicated channel for the VR Fork.

# How to play

## What you need

- **Windows 10/11 PC** that runs kjk vr well. VR renders the scene twice, so leave headroom. Development used an RTX 5070 Ti.
- **A PC VR headset with an OpenXR runtime**, for example:
  - Meta Quest over Virtual Desktop (VDXR), Air Link or Link;
  - any SteamVR headset.

  The controls are written for Meta Touch controllers. Other controllers work only as far as your runtime maps them to Touch.
- **Your own copies of the games**, the same as for kjk:
  - *Star Wars: Knights of the Old Republic*: the campaign.
  - *Star Wars Jedi Knight: Jedi Academy*: movement, sabers and the Force.
  - *Star Wars: Knights of the Old Republic II*: the menus' look.

  No game data comes with kjk VR.

## Installing and starting

1. Download and unpack the kjk vr zip into a folder of its own, for example `C:\Games\kjk-vr`.
2. Start your headset's PC link (Virtual Desktop, Link or SteamVR), so that its OpenXR runtime is the active one.
3. Run `kjk vr.exe`. The first start asks for the location of your game installs.
4. Put the headset on. The menus float in front of you. Point at them with the right controller and pull the trigger or press A to choose.
5. To switch from third person into first person VR mode, long-press the menu button.

kjk VR uses kjk's settings and saves folder (`%APPDATA%\kjk`). Its own settings are in **`vr.ini`**, next to `kjk vr.exe`, which is written on first start. If you have issues with your game not launching, try first to download the regular [kjk launcher](https://kjkengine.com/) and run it once.


## KJK VR Features

### Playing in first person
- **Head tracking and room scale.** Your head turns the character's view, and you can lean and look around. The view sits at the character's standing eye height, which you can change in the settings.
- **Turning:** smooth turning by default, you can change to snap via the settings.
- **Third person:** a long press of the menu button switches between first and third person. In third person with a gun out, you aim with the right controller.
- **Scenes:** conversations and cutscenes play around you, or on a flat screen if you prefer. Movies always play on a screen. Swoop races and the Ebon Hawk's turret put you in the seat.
- **Conversations through your own eyes:** your view stays your own while you talk, with no camera cuts, and the people you speak with look at you. The game's cameras still show the scenes you are not in. To get the game's cameras back for all conversations, set **Talk view** to Game cameras (VR: Consoles and talk). With cutscenes on the flat panel, conversations stay on the panel too.
- **Diving and space suits** (KOTOR 1's Manaan sea floor and Leviathan space walk): you look out through a see-through helmet, and your view moves with the suit. In a suit you walk forward and back and turn, but do not step sideways. How clear the helmet is, how far back you sit in it and how much the view bobs are in VR: Comfort; turn **Suit view bob** down if you feel sick.

### Player body
Choose one of three body modes:
- **Full body:** in first person you see your character's body, without its head. Its arms reach for the controllers and its hands turn with them.
- **Weapons only:** no body. You have floating hands, which disappear while they hold a weapon.
- **Hands only:** no body. You have floating hands, which stay visible while they grip a weapon.

### Drawing your weapons
- **Drawing weapons by hand** (first person, JA rules or Advanced Combat rules; on by default):
  - Each hand has its own weapons and its own zones. Set 1 is on your hips and set 2 is over your shoulders:

    | | Right hand | Left hand |
    |---|---|---|
    | Set 1 | left hip | right hip |
    | Set 2 | right shoulder | left shoulder |

  - To draw a weapon, put the hand on its zone, hold that hand's grip and pull the hand away. The other weapon of the set stays in its zone until you draw it.
  - To holster a weapon, put the hand that holds it on one of its two zones and press the grip.
  - Only the weapons in your hands count. If you draw one pistol of two, you attack as with one pistol: no two-weapon penalty, and no bonuses from the pistol that you did not draw.
  - The right trigger fires the gun in your right hand and the left trigger fires the gun in your left hand. While your left hand holds a gun, the left trigger does not cast a Force power. Gestures and the power wheel still do.
  - Both weapons in your hands are always from the same set. To change to the other set, holster both weapons first.
  - The controller vibrates softly when your hand is on a zone that it can use.
  - To move a zone, hold the grip in it for 3 seconds. The controller vibrates more strongly. Move your hand to the new position and release the grip. **Reset zones** (VR: Weapons) puts all zones back.
  - To draw a full set with the right hand only, set **Separate weapons** to Off (VR: Weapons). Set 1 is then on the left hip and set 2 over the right shoulder.
  - When drawing by hand is on, the holster button does not draw or holster. It only turns a lightsaber on or off. The right trigger also turns it on. A lightsaber comes out unlit.
  - To use the holster button as before, set **Grip draw** to Off (VR: Weapons).


### VR Combat
- **1:1 lightsabers.** The blade is where your hand holds it, and it cuts wherever you swing it fast enough. Foes block only with their own blade, and you block only by putting yours in the way. Saber staffs work, as do two-handed grips (hold the left grip on the hilt). You can throw your lightsaber, and blades lock together in saber locks. It is recommended to set your combat rules to "JA rules" rather than to "Advanced", since kjk's advanced combat adds a stamina system that can prevent you from landing hits for a lengthy amount of times in VR.
- **Blasters:** aim with your hand. Pistols can be dual-wielded. Rifles take a second hand on the barrel. A crosshair and an aim laser are optional.
- **Grenades:** ready one, then throw it overhand. The harder you throw, the further it flies.
- **The Force:**
  - Your active force power fires from your left hand when you press the left trigger.
  - Force Gestures: hold the left stick in and move your left hand forward, back, left, right, up or down, each for a power you choose. You can configure which force power fires with which gesture in the VR options in the menu, or configure them in the ini. In the ini, you also have the option to fire a force power at a lower level than you currently have.
- **(Optional) More measured duels** The base kjk combat is quite frantic. kjk VR ships with some settings to such as making enemies back off and circle you more frequently, instead of attacking without pause, which suits fighting with your own arms. This can be tuned or turned off.

### VR Interface
- **Menu panel:** menus, the HUD and the map float in front of you.
- **Forearm HUD:** On your left forearm, you find your health and Force bars, as well as pressable buttons to enable stealth mode, solo mode, and bringing up a holo-map of your current area
- **Power Wheel:** pressing right grip and right trigger on any controller opens the power wheel, where you can select any item or force power your character has.
- **Action Wheel:** configure your action bar wheel from the ingame menu (feats), adding feats, force powers or items. While playing, press left grip and left trigger at the same time: Your action wheel opens around your left hand. Move your hand over one of the elements and let go of left grip and trigger. This is now your active element, and pressing left trigger activates it (e.g. firing a force power, using a medpack, readying a grenade)
- **Utility Belt:** in addition to your action wheel, in the same menu you can also put items onto your utility belt. These items will then appear on your belt. To use one, use grip on either hand while hovering over an item and pull it away. Sort through the available items of a type (e.g. grenades) by holding your hand over the belt zone and pressing trigger. You can then use grenades as usual (hold the trigger of the hand that holds the grenade, throw and release), and activate med- and stimpacks by pulling them fast towards your body.
- **Shoulder Shield Activation**: if you have a shield equipped on one or both of your shoulders, you can activate it by hovering your hand over your bicep, and pressing the holo-button that pops up by holding trigger.
- **Consoles:** terminals, slicing, camera feeds and pazaak appear as a console in front of you. You use terminals from where you stand: if one is out of reach, walk up to it.
- **Flat or 3D Scenes & Dialogues:** You have two options when it comes to how you want to see cutscenes and dialogue interactions. The default is to have scenes play around you in 3D, with dialogue showing in a floating box (you have settings to adjust where this box is placed, how translucent it is, text size, etc.). The second option is to have cutscenes and dialogue play out in a flat window in front of you. Movie cutscenes always play in flat.

### Settings
Everything VR-specific (about 175 settings) can be set in the game:
- **Options → Gameplay → Virtual Reality**, in the main menu and in the in-game menu;
- or by editing `vr.ini`. The game picks up changes while running.

The pages are Comfort, Body and hands, Weapons, VR combat, Force Gestures, Foes and locks, Menu panel and HUD, Body Interfaces, Consoles and talk, Scenes and minigames, and Headset image. Each setting is explained in a description box. **Default** puts a page back to its defaults.

## Controls (Meta Touch)

| Action | Controls |
|---|---|
| Look | your head |
| Move | left stick |
| Turn | right stick across (snap, or smooth) |
| Jump / crouch | right stick up / down |
| Attack | right trigger (guns), physical swing (melee) |
| Saber throw | right trigger held, swing sideways, let go |
| Grenade throw | grenade ready: trigger held, throw, let go |
| Saber lock | press the right trigger fast |
| Two-handed grip | left grip on the right hand's weapon |
| Action Bar Wheel | left grip + left trigger |
| Use action bar item (i.e. force power, medpack, etc) | left trigger |
| Force gesture | hold the left stick in and move the left hand |
| Use / interact | A |
| Choose an action on a target | right grip + right stick left / right |
| Feat Attack (e.g. Power Blast) | B |
| Next feat attack | right grip + B |
| Cycle an action bar slot | left grip + X; right grip + A |
| Switch party leader | X (double tap) |
| Solo mode | Y (double tap) |
| Stealth | Y (long press) |
| Ignite Saber | right stick click (tap) |
| Saber style (staff single/double) | right stick click (long press) |
| Power wheel | right grip + right trigger |
| Skip a movie or cutscene line | A |
| Menu | menu button (tap) |
| First / third person | menu button (long press) |
| Aim in third person (gun out) | point the right controller |
| Swoop race | left stick across steers; right trigger, A, right stick up |
| Ebon Hawk turret | right stick turns and tilts; right trigger fires |
| Menus | point with the right controller, A button chooses |
| Change Weapon set (when physical equipping is disabled) | Y (tap) |
| Holster/Unsheath (when physical equipping is disabled) | right stick click (tap) |


## Headset Support & Adjusting your controls
- You can edit the control scheme directly in-game (Options → Gameplay → Virtual Reality), re-mapping each control to your liking: attack, the power wheel, the action bar's slots, feats, use, jump, the menu and more. Any button, trigger, grip or stick direction can be bound, optionally with a grip held, as a hold, press, tap, long press or double tap. Your settings get written to an ini file in vr_controllers/scheme.ini .
- Valve Index, HTC Vive wands, Windows Mixed Reality, HP Reverb G2 and Pico 4 controllers now have their own built-in control layouts. As I do not own any of these headsets, these layouts have not been tested on the actual hardware yet, and I'll have to rely on reports from players with those headsets to make sure they work well. The game writes a vr_controllers folder next to vr.ini, with one file per controller type. Each file sets which physical input plays each of the game's buttons, and ends with a list of every input that controller has. You can edit your button recognition and how it maps to the control scheme here.
- Four spare buttons (extra_1 to extra_4) let you put an otherwise unused input, such as a trackpad press or a thumbstick touch, to work.


## Coop
- kjk VR supports the kjk coop function, for both VR-to-VR and VR-to-Flat
- To host: choose Host on the main menu, then start a new game or load a save. Your friends need your IP address, and port 29170 (UDP) must be open on your router, unless you are on the same network.
- To join: choose Join on the main menu, type the host's IP address, then your name.
- IMPORTANT: All players must use the same version of kjk vr

## Known issues & limitations (alpha)

- Crash in combat if a gamepad is connected: If your PC is connected to a gamepad or virtual gamepad, the game can CTD in combat. [Fixed as of v0.25.0-vr.1, please report if it still occurs]
- Limited advanced graphics support: No raytraced shadows in the headset.
- When loading a save, your player body may be turned in the wrong direction initially. You can reset this quickly by switching to third party camera and back.
- In hands-only and weapons-only modes the hands' lighting may flicker.
- Some story moments are untested in VR: disguises, the Handmaiden's sparring, the suit on KOTOR 2's Peragus asteroid walk (it may show in third person), Malachor's Remote, party splits.
- Scenes that the game stages with its own camera work still use the game's cameras, also with **Talk view** on Own eyes.
- PC only. kjk VR is built for PC VR through OpenXR; there is no standalone Quest version.

## Modding
- Install mods via the kjk launcher (recommended) or via your regular override.
- Most KOTOR and TSL mods (especially those that only change elements such as models or textures) are compatible, but it's best to visit the kjk Discord's modding section to learn about which ones have been play tested already.


## FAQ
*Enemies seem to be blocking me all the time?*
kjk vr is recommended to be played with the combat rules set to "JA rules". If your game's combat is set to "Advanced", enemies in melee combat will use kjk's stamina system, which makes combat a lot more drawn out.
*What do melee feats like Power Attack or Flurry do in VR?*
In regular kjk, these feats unlock the game's different saber styles. In VR first person you're wielding your sabers 1:1, so the feats do not add anything to your VR gameplay experience unless you're playing in VR third person.  


## Credits

- **kjk** by the kjk contributors (MIT License), which this fork builds on. All of kjk's credits apply: see `NOTICE.txt`.
- **bevy_oxr** (OpenXR for Bevy) by its contributors (MIT / Apache-2.0).
- **The Khronos OpenXR loader**, linked into `kjk vr.exe` (Apache-2.0).
- **Jedi Academy VR (JKXR)** by Team Beef was an inspiration and a reference for how VR lightsaber play and Touch controls can work. No code from it is included: see `NOTICE.txt`.
- The VR fork's code was written with Claude (Anthropic) as the programming assistant.

Star Wars, Knights of the Old Republic and Jedi Academy are trademarks of their respective owners. kjk VR is not affiliated with or endorsed by them.

## Future Development & potential standalone
- In the immediate future, we will focus on ironing out any remaining kinks and keeping up with the rapid development of kjk, including its planned mod support
- A standalone version of kjk vr could be technically feasible, and I'll look into it soon. In the meantime, if anyone wants to get started already with a build, please by all means do!

## License

MIT ([`LICENSE`](LICENSE)). No game data, ever; behaviour references are
credited in [`NOTICE`](NOTICE).

Star Wars, Knights of the Old Republic and Jedi Academy are trademarks of
their owners; kjk is not affiliated with or endorsed by them.
