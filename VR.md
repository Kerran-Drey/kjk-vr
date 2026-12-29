# kjk VR (unofficial)

**kjk VR** is an unofficial fork of [kjk](https://github.com/kjk-engine/kjk) that plays *Star Wars: Knights of the Old Republic* (with Jedi Academy's combat) in a PC VR headset. You see the game through the character's eyes and use the controllers as hands: you swing a lightsaber yourself, aim a blaster with your hand, throw grenades and cast Force powers with gestures.

It is a fan project. It is not made, endorsed or supported by the kjk maintainers, Lucasfilm, Disney, BioWare, Obsidian, Raven, Aspyr or Meta. Please report problems with the VR fork to the fork, not to kjk.

> Status: **first alpha**. Tested end to end on a Meta Quest 3 over Virtual Desktop on Windows. Expect rough edges (see *Known issues*).

## What you need

- **Windows 10/11 PC** that runs kjk well. VR renders the scene twice, so leave headroom. Development used an RTX 5070 Ti.
- **A PC VR headset with an OpenXR runtime**, for example:
  - Meta Quest over Virtual Desktop (VDXR), Air Link or Link;
  - any SteamVR headset.

  The controls are written for Meta Touch controllers. Valve Index, HTC Vive wands, Windows Mixed Reality, HP Reverb G2 and Pico 4 controllers have profiles of their own (see *Other controllers*), untested so far.
- **Your own copies of the games**, the same as for kjk:
  - *Star Wars: Knights of the Old Republic*: the campaign.
  - *Star Wars Jedi Knight: Jedi Academy*: movement, sabers and the Force.
  - *Star Wars: Knights of the Old Republic II*: the menus' look.

  No game data comes with kjk VR.

## Installing and starting

1. Unpack the zip into a folder of its own, for example `C:\Games\kjk-vr`.
   If you update from a version before v0.25.0-vr.2: the program is now `kjk vr.exe`. Delete the old `kjk.exe` from the folder, and change any shortcut (also in SteamVR or Virtual Desktop) to `kjk vr.exe`. Your `vr.ini` stays.
2. Start your headset's PC link (Virtual Desktop, Link or SteamVR), so that its OpenXR runtime is the active one.
3. Run `kjk vr.exe`. The first start asks for your game installs, as kjk does.
4. Put the headset on. The menus float in front of you. Point at them with the right controller and press A to choose.

kjk VR uses kjk's settings and saves folder (`%APPDATA%\kjk`). Its own settings are in **`vr.ini`**, next to `kjk vr.exe`, which is written on first start.

## What it does

### Playing in first person
- **Head tracking and room scale.** Your head turns the character's view, and you can lean and look around. The view sits at the character's standing eye height, which you can change in the settings.
- **Turning:** smooth turning by default (120°/s). Snap turning, in 45° steps by default, is in the settings.
- **Third person:** a long press of the menu button switches between first and third person. In third person with a gun out, you aim with the right controller.
- **Scenes:** conversations and cutscenes play around you, or on a flat screen if you prefer. Movies always play on a screen. Swoop races and the Ebon Hawk's turret put you in the seat.
- **Conversations through your own eyes:** your view stays your own while you talk, with no camera cuts, and the people you speak with look at you. The game's cameras still show the scenes you are not in. To get the game's cameras back for all conversations, set **Talk view** to Game cameras (VR: Consoles and talk). With cutscenes on the flat panel, conversations stay on the panel too.
- **Diving and space suits** (KOTOR 1's Manaan sea floor and Leviathan space walk): you look out through a see-through helmet, and your view moves with the suit. In a suit you walk forward and back and turn, but do not step sideways. How clear the helmet is, how far back you sit in it and how much the view bobs are in VR: Comfort; turn **Suit view bob** down if you feel sick.
- **Loading:** the world stays black until a level has fully loaded.

### Your body
Choose one of three body modes:
- **Full body:** in first person you see your character's body, without its head. Its arms reach for the controllers and its hands turn with them.
- **Weapons only:** no body. You have floating hands, which disappear while they hold a weapon.
- **Hands only:** no body. You have floating hands, which stay visible while they grip a weapon.

### Fighting
- **1:1 lightsabers.** The blade is where your hand holds it, and it cuts wherever you swing it fast enough. Foes block only with their own blade, and you block only by putting yours in the way. Saber staffs work, as do two-handed grips (hold the left grip on the hilt). You can throw your lightsaber, and blades lock together in saber locks.
- **Bare hands** (first person, with 1:1 blades on): put both weapons away, hold the right trigger and swing your left or right arm. Each swing hits the enemy that your fist touches. Fast swings do not add damage: the time between two hits sets it.
- **Blaster blocking.** Your lightsaber turns the bolts you hold it in the way of; bolts you miss get through. Turned bolts fly off away from you at a random angle, or now and then straight back at the shooter. Each blade (both ends of a double-bladed saber, both of two sabers) has a space around it that turns bolts, whether they were coming at you or not: **Block width** (10 cm) either side of the blade, facing where you look, and **Block below hilt** past the hilt. Advanced Jedi Defense adds 10 cm and sends 10% of bolts back at the shooter; Master adds 10 cm more and sends 30% back. Turn it off to block by your stats as in the flat game; **Show bolt cone** draws each blade's space.
- **Calmer foes.** Enemies take turns, back off and circle instead of attacking without pause, which suits fighting with your own arms. This can be tuned or turned off.
- **Blasters:** aim with your hand. Pistols can be dual-wielded. Rifles take a second hand on the barrel. A crosshair and an aim laser are optional.
- **Grenades:** ready one, then throw it overhand. The harder you throw, the further it flies.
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
- **The Force:**
  - Powers come from your left hand.
  - Gestures are optional: hold the left stick in and move your left hand forward, back, left, right, up or down, each for a power you choose.
  - The power wheel opens in front of you.

### Classic KOTOR combat
With **Combat Mode** set to Classic KOTOR, you fight with KOTOR's own rules (rounds, queued actions, pause) in a headset:
- You play in third person. The right stick turns the camera.
- Point the laser from your right controller at a person or an object and pull the right trigger to select it. Pull the trigger again on a selected enemy to attack it. Point at the ground and pull the trigger to walk there (when click-to-move is on, on the Combat options page; it is on by default).
- Pull the right trigger twice quickly on a door, container or person to use it, as a double click does.
- The HUD is laid out as in Jedi Academy combat. The target's menu floats over the target. With the laser on the target's combat options, push the right stick up or down to go through them.
- Force gestures do not work in Classic. Cast powers from the target's menu or the action bar.

### Interface
- **Menu panel:** menus, the HUD and the map float in front of you.
- **Forearm HUD:** health and Force bars on your character's left forearm. They lie on the sleeve and move with the arm.
- **Commlink** (first person, JA rules or Advanced Combat rules; on by default): three hologram buttons on the upper side of your character's left forearm.
  - Lift your left arm and look at it, as you look at a watch. The buttons become clear. Push a button from above with your right index finger. Your hands must be empty: the buttons go away while you hold a weapon or a grenade.
  - From the elbow to the hand: area map, stealth mode, solo mode. A button that is on is brighter. A red flash and two vibrations tell you that the button cannot be used now (for example, no stealth unit, or an area without a map).
  - The map floats above your forearm, in the light of its button, and always points to your head. To close it, push the button again or lower your left arm to your hip.
  - The bright points on the map are the notes of the menu's map. Push a point with your right index finger to see its name. Push it again, or push an empty part of the map, to hide the name.
  - If your controllers hit each other, increase **Buttons back** (VR: Body Interfaces). If your sleeve hides the buttons, increase **Above sleeve**. **Color** makes the Commlink always blue or always green (default: blue in KOTOR 1, green in KOTOR 2). With **Commlink** set to Off, the stealth and solo icons show on your forearm as before.
- **Quick wheel** (JA rules or Advanced Combat rules, first person and third person): select one of the first five elements of the action bar with your left hand.
  - Hold the left grip and pull the left trigger. The five elements float in a circle just above your left hand, clockwise from the top. The circle opens where your hand is when you press the second of the two buttons, and it stays there.
  - Items and feats show their own picture. A Force power also has a cloud: red for the dark side, blue for the light side, grey for neutral powers.
  - Move your hand onto an element. It grows, its name shows and the controller vibrates. Release the trigger or the grip to select it. If you release them at a different place, the selection does not change.
  - The left trigger then uses the selected element: a Force power, a feat, a medpac, a mine or anything else. The selected element has a small bright point below it. A faint element cannot be used now.
  - The left hand releases a two-handed weapon when the wheel opens. Press the left grip on the weapon to hold it again.
- **Utility belt** (first person, JA rules or Advanced Combat rules; on by default): grenades, medpacs and stims in the action bar's slots 6 to 10 hang on your character's belt. Put them there on the action bar page (abilities page → Action bar), in the row **Utility belt**. Each slot holds a kind of item, as in regular kjk.
  - You can use your right hand or your left hand, one hand at a time. Put your hand on an item (the controller vibrates, and its name shows). Hold the grip of that hand and pull the item away. A click tells you that it is in your hand.
  - The hand can hold a weapon. The weapon goes away while the item is in that hand. It comes back when you use the item or put it back on the belt. A lightsaber that was on comes back on. While you hold a grenade, the weapon in your other hand is away too. (For medpacs and stims, **Grip draw** and **Separate weapons** must be on. If not, your hand must be empty.)
  - The items hang across the front of the belt: slot 8 in the middle, slots 6 and 7 to its left, slots 9 and 10 to its right.
  - **Grenades:** hold the trigger of the same hand until the controller vibrates strongly (a third of a second). The grenade is now armed and stays armed, also when you release the trigger. To throw it, swing your arm and release the trigger during the swing, or release the grip. The speed and the direction of your swing set the throw. If you release the grip without a swing, the armed grenade falls to the floor. Put the grenade back on the belt to disarm it.
  - **Medpacs and stims** show their own picture. With one in your hand, move your hand very fast to your body to use it. A red flash and two vibrations tell you that you cannot use it now (for example, a stim is already active).
  - **Change the item:** put your hand on it and press the trigger of that hand. Each press shows the next item of that kind. A light vibration tells you that you have only one kind.
  - **Put it back:** press the grip at the belt.
  - The weapon zones at the hips start beside the outer items. The nearer of the two counts.
  - Cannot see the items when you look down? Increase **Belt away** (VR: Body Interfaces).
- **Arm shields** (on by default): start an energy shield at the arm that wears it.
  - The icon of the shield is in a hologram circle on the arm that wears it, at the lower end of the biceps, just before the elbow, on the side of your body. To see the icon, move your other hand to it: it shows only when that hand is very near. An arm without an energy shield shows nothing.
  - Use your right hand for the shield on your left arm, and your left hand for the shield on your right arm.
  - Pull the trigger of that hand and move the hand to the circle or through it. One strong vibration: the shield starts.
  - A red circle and two vibrations tell you that it cannot start now (for example, a shield is already active).
- **Consoles:** terminals, slicing, camera feeds and pazaak appear as a console in front of you. You use terminals from where you stand: if one is out of reach, walk up to it.
- **Conversation box:** with scenes around you, dialogue shows in a box you can place, turn and make see-through.

### Settings
Everything VR-specific (about 150 settings) can be set in the game:
- **Options → Gameplay → Virtual Reality**, from the main menu and in play;
- or by editing `vr.ini`. The game picks up changes while running.

The pages are Comfort, Body and hands, Weapons, VR combat, Force gestures, Foes and locks, Menu panel and HUD, Body Interfaces, Consoles and talk, Scenes and minigames, and Headset image. Each setting's description box explains it. **Default** puts a page back to its defaults.

**Upscaling** (Headset image page) makes the headset faster on a weaker graphics card: the eyes draw smaller and an upscaler brings them back to the headset's size. **Upscaler**: Off (the default) draws the eyes at full size, as before. Same as window follows Options → Graphics → Anti-aliasing and Upscaling: FSR there is FSR in the headset at the same size, kjk's own upscaler is kjk's own, DLSS is drawn by kjk's own (the eyes cannot use DLSS), Ultra Performance becomes Performance, and MSAA, TAA or DLAA leave the eyes at full size. Off, kjk's own or AMD FSR set the headset apart from the window, at **Eye size** (Quality two thirds of each side, Balanced 58%, Performance half). FSR falls back to kjk's own if it fails. While a headset is in use, the Graphics page's Anti-aliasing help says which of the two the headset follows (the window then shows the headset's view, so the window's own upscaling has nothing to draw). The menus and the HUD stay sharp: they draw after the upscaling. Smaller is faster but softer, and fast head turns can show faint trails.

**Force gestures:** hold the left stick in and move your left hand forward, back, left, right, up or down to cast the power set for that way (Options → Gameplay → Virtual Reality → Force gestures). Your character casts the strongest of that power it knows. To cast a weaker one on purpose, write it in `vr.ini` with `exact` before its name, e.g. `gesture_forward = exact shock`.

### Co-op
Two kjk VR players can play together with the game's own co-op (**Host** and **Join** in the main menu). Both need the same kjk VR release; kjk VR and regular kjk can't join each other.
- Each player sees the other's head turn and arms follow their real hands, with whatever they hold.
- Everyone plays with the host's VR combat settings, so fights stay in step.
- The game has no voice chat: use Discord or similar. With Virtual Desktop, the headset's microphone shows up in Windows as a microphone you can choose there.

To try it on one PC, start a second game flat, without the headset, and join your own game from it (address `127.0.0.1`). Set `KJK_FLAT=1` for that second game, e.g. in Git Bash: `KJK_FLAT=1 ./"kjk vr.exe"`.

## Controls (Meta Touch)

| Action | Controls |
|---|---|
| Look | your head |
| Move | left stick |
| Turn | right stick across (snap, or smooth) |
| Jump / crouch | right stick up / down |
| Attack | right trigger; with 1:1 blades, swing the saber (an unlit one lights) |
| Saber throw | right trigger held, swing sideways, let go (with the lightsaber in the left hand too: swing that hand) |
| Grenade throw | grenade ready: trigger of that hand held, throw, let go |
| Saber lock | press the right trigger fast |
| Two-handed grip | left grip on the right hand's weapon |
| Use the selected element of the action bar (Force power, item, feat…) | left trigger (not while the left hand holds a gun: the trigger fires it) |
| Select an element (quick wheel) | hold left grip + left trigger, move the left hand onto it, release |
| Fire the left hand's gun | left trigger |
| Force gesture | hold the left stick in and move the left hand |
| Use / interact | A |
| Choose an action on a target (open, bash, disarm…) | left grip + left stick left / right, only while the target offers more than one (else the stick walks, two-handed grip or not); A uses it |
| Feat Attack (e.g. Power Blast) | B |
| Next feat attack | right grip + B |
| Switch party leader | X (double tap) |
| Weapon set | Y (tap) |
| Solo mode | Y (double tap), or the Commlink |
| Stealth | Y (long press), or the Commlink |
| Area map | the Commlink (or the menu) |
| Draw / holster | right hand: right grip on the left hip (set 1) or right shoulder (set 2). Left hand: left grip on the right hip (set 1) or left shoulder (set 2). Pull away to draw, press to holster. With **Any hand draws** (VR: Weapons), each hand draws one-handed weapons from all four |
| Lightsaber on / off | right stick click (tap); right trigger turns it on. With Grip draw Off, the tap holsters and draws |
| Saber style (staff single/double) | right stick click (long press) |
| Power wheel | right grip + right trigger |
| Skip a movie or cutscene line | A |
| Menu | menu button (tap) |
| First / third person | menu button (long press) |
| Aim in third person (gun out) | point the right controller |
| Swoop race | left stick across steers; right trigger, A, right stick up |
| Ebon Hawk turret | right stick turns and tilts; right trigger fires |
| Menus | point with the right controller, A button chooses |

### Classic KOTOR combat (Meta Touch)

| Action | Controls |
|---|---|
| Select, attack, walk to a point | point the right controller, right trigger |
| Use a door, container or person | right trigger twice quickly, or A |
| Turn the camera | right stick across |
| Pause | left stick click |
| Next / previous target | left trigger / left grip + left trigger |
| Cancel the next queued action | B |
| Clear the action queue | right grip + B |
| Target menu | left grip + left stick; A chooses |
| Your own menu | right grip + right stick; right grip + A chooses |
| Combat options over the HUD | right stick up / down |

These are on the Controls page under "Classic KOTOR combat".

### Other controllers

The game binds its controls (the buttons named above as on Touch) for each kind of controller in a profile file in the `vr_controllers` folder beside `vr.ini`. It writes the folder the first time it starts with a headset: `touch.ini`, `index.ini`, `vive.ini`, `wmr.ini`, `reverb_g2.ini`, `pico4.ini` and `simple.ini` (any other controller, triggers and menu only). Your runtime picks the profile for your controllers; `kjk.log` names it and its file (`vr: controllers in use`). A runtime can offer controllers it has no profile for as ones it has: SteamVR offers PlayStation VR2's Sense controllers as Touch, so for them it is `touch.ini` that plays. What each button does in play (`scheme.ini`) is the same whatever the runtime.

To change a binding, edit the file: each line is `control = input`, the input an OpenXR path of that profile; leave it empty to unbind, list several a comma apart. The end of each file lists every input its controllers have and which controls each fits (a button or analogue input fits the buttons, triggers and grips; a stick or trackpad fits walk and turn). Four spare buttons, `extra_1` to `extra_4`, are unbound: bind an input you have no use for (a trackpad press, a thumbstick touch) to one and give it an action in `scheme.ini`. A binding that does not fit, or names an input the controllers lack, is left out and the rest of the file kept; `kjk.log` says which. A file for another OpenXR profile can be added beside them (it goes to the runtime unchecked). Restart the game for changes to apply. If the runtime still refuses a file, the game's own profile is used instead, and `kjk.log` says why. Delete a file to get the game's newest version back.

On SteamVR you can also rebind in SteamVR's own controller binding settings, where the game is listed as **kjk vr** (before v0.25.0-vr.2 it was "Bevy": bindings made there for "Bevy" no longer apply). A binding chosen there for kjk vr wins over the game's files, so if editing a file changes nothing on SteamVR, set kjk vr's binding there back to the default one.

**The control scheme** is a file of its own in the same folder, `scheme.ini`, for every controller: which control does what in play (attack, the power wheel, the action bar's slots, feats, use, jump, the menu, the party…). Each line is `action = binding`, a binding being a control (a button, a trigger, a grip, or a stick pushed one way, such as `right_stick_left`), optionally with a grip held first (`left_grip+x`), and a gesture: `hold`, `press`, `tap`, `long` or `double`. For example `jump = a press` makes A jump, `stealth = left_grip+y long` puts stealth on a long press of Y with the left grip held. The file explains every action, control and gesture; an action you leave out keeps the game's default, and kjk.log says which lines it could not read. Menus, conversations and the minigames keep their own buttons. When a new release changes a default, the game puts it into your `scheme.ini` once. Lines that you changed stay as they are.

**The Controls page** (Options → VR → Controls) changes the scheme from the game: one row per action, showing its binding (`LG+LS< press`: left grip held, left stick pushed left, pressed; `+1` when it has more). Choose a row, let go, then press the control to use (hold a grip with it to bind the pair); nothing pressed for eight seconds keeps the old one. Left and right on the row change the gesture. Binding a row replaces all of that action's bindings with the one pressed; several bindings per action are for `scheme.ini` by hand. Each change is written into `scheme.ini` at once (its other lines and comments kept) and plays at once, no restart; the page's Defaults writes the game's own scheme back.

Controllers without buttons the game uses lose those controls by default: Vive wands and Windows Mixed Reality controllers have no Y (Vive wands no stick clicks either), and Vive wands walk and turn by touching their trackpads.

## Known issues (alpha)

- No shadows in the headset (the flat window has them).
- In hands-only and weapons-only modes the hands' lighting may flicker.
- A few of KOTOR 2's terminals move your character onto their spot when used. Your view stays put while the console is open, then catches up when it closes.
- Some story moments are untested in VR: disguises, the Handmaiden's sparring, the suit on KOTOR 2's Peragus asteroid walk (it may show in third person), Malachor's Remote, party splits.
- Scenes that the game stages with its own camera work still use the game's cameras, also with **Talk view** on Own eyes.
- Classic KOTOR combat: co-op is untested. Damage numbers can show a little off their target.
- Drawing by hand is tested with Meta Touch only. With Vive wands, holding the grip can be difficult; set **Grip draw** to Off if it is.
- Comments you add to `vr.ini` by hand are lost when the in-game menu saves it.
- Windows only. kjk VR is built for PC VR through OpenXR; there is no standalone Quest version.

## Credits

- **kjk** by the kjk contributors (MIT License), which this fork builds on. All of kjk's credits apply: see `NOTICE.txt`.
- **bevy_oxr** (OpenXR for Bevy) by its contributors (MIT / Apache-2.0).
- **The Khronos OpenXR loader**, linked into `kjk vr.exe` (Apache-2.0).
- **Jedi Academy VR (JKXR)** by Team Beef was an inspiration and a reference for how VR lightsaber play and Touch controls can work. No code from it is included: see `NOTICE.txt`.
- The VR fork's code was written with Claude (Anthropic) as the programming assistant.

Star Wars, Knights of the Old Republic and Jedi Academy are trademarks of their respective owners. kjk VR is not affiliated with or endorsed by them.

## Licence

The fork is MIT-licensed like kjk (`LICENSE.txt`). The libraries it is built from keep their own licences (`THIRD-PARTY-LICENSES.html`).
