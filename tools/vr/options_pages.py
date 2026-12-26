# Generates crates/ui/src/screens/options_vr.rs (run from anywhere): the VR fork's options pages.
def fmt(v, dec):
    s = f"{v:.{dec}f}"
    return s
def canon(v):
    # the value as the game writes it (VrSettings mirrored with `{}`)
    r = repr(float(v))
    if r.endswith('.0'): r = r[:-2]
    if r == '-0': r = '0'
    return r
def rng(lo, hi, step):
    out=[]; n=0
    while True:
        v = round(lo + n*step, 6)
        if v > hi + 1e-9: break
        out.append(v); n+=1
    return out
T = 'toggle'
def num(key,label,lo,hi,step,unit,dec,extra=()):
    vals = sorted(set([round(v,6) for v in rng(lo,hi,step)] + list(extra)))
    return (key,label,[(canon(v), (fmt(v,dec)+(' '+unit if unit else '')).strip()) for v in vals])
def named(key,label,pairs):
    return (key,label,[(canon(v),l) for v,l in pairs])
def tog(key,label):
    return (key,label,[('0','Off'),('1','On')])
# Plain ASCII only: KOTOR's fonts lack the degree sign, the times sign and
# the ellipsis (drawn as "?").
def deg(key,label,lo,hi,step): return num(key,label,lo,hi,step,'deg',0 if step>=1 else 1)
def m(key,label,lo,hi,step,dec=2): return num(key,label,lo,hi,step,'m',dec)
def x(key,label,lo,hi,step,dec=2): return num(key,label,lo,hi,step,'x',dec)
def s(key,label,lo,hi,step,dec=2): return num(key,label,lo,hi,step,'s',dec)
def ms(key,label,lo,hi,step,dec=2): return num(key,label,lo,hi,step,'m/s',dec)
def share(key,label,lo,hi,step,dec=2): return num(key,label,lo,hi,step,'',dec)

# The longest "<label>: <value>" a row may show before it runs into its
# minus and plus arrows (characters).
LONGEST = 26

# The powers a Force gesture may name in the menu (each family by its first
# power: the character casts the best it knows of that family), "none"
# first. The game reads them from VR_GESTURE_CHOICES (`vr_view::settings`).
GESTURE_CHOICES = ["none", "force push", "shock", "stun", "cure", "burst of speed",
    "force aura", "force valor", "wound", "drain life", "slow", "fear", "affect mind",
    "stun droid", "force resistance", "energy resistance", "force suppression",
    "throw lightsaber", "drain force", "force scream", "fury", "revitalize",
    "force barrier", "force body", "force crush", "force sight", "force repulsion",
    "force redirection", "battle meditation", "mind trick"]
# A control-scheme binding's row (the Controls page): the game shows and
# changes `scheme.<action>` (`vr_view::remap`).
def bind(action, label):
    assert len(label) <= 12, label
    return ("bind", action, label)
def gesture(key, label):
    return (key, label, [(str(n), word[0].upper() + word[1:]) for n, word in enumerate(GESTURE_CHOICES)])

PAGES = [
 ("options_vr","VR_TITLE","Virtual Reality",[
   ("->","Comfort","options_vr_comfort"),
   ("->","Controls","options_vr_controls"),
   ("->","Body and hands","options_vr_body"),
   ("->","Weapons","options_vr_weapons"),
   ("->","VR combat","options_vr_blades"),
   ("->","Force gestures","options_vr_gestures"),
   ("->","Foes and locks","options_vr_foes"),
   ("->","Menu panel and HUD","options_vr_hud"),
   ("->","Forearm HUD","options_vr_wrist"),
   ("->","Consoles and talk","options_vr_talk"),
   ("->","Scenes and minigames","options_vr_scenes"),
   ("->","Headset image","options_vr_image"),
 ]),
 ("options_vr_comfort","VR_COMFORT","VR: Comfort",[
   ("#","Turning"),
   named("smooth_turn","Turning",[(0,"Snap"),(45,"45 deg/s"),(60,"60 deg/s"),(90,"90 deg/s"),(120,"120 deg/s"),(180,"180 deg/s"),(240,"240 deg/s"),(360,"360 deg/s")]),
   named("snap_degrees","Snap",[(15,"15 deg"),(22.5,"22.5 deg"),(30,"30 deg"),(45,"45 deg"),(60,"60 deg"),(90,"90 deg")]),
   ("#","View"),
   x("world_scale","World scale",0.8,1.25,0.05),
   named("eye_height","Eye height",[(0,"Character's")]+[(round(v,2),f"{v:.2f} m") for v in rng(1.4,2.0,0.05)]),
   m("eye_offset","Eye offset",-0.3,0.3,0.05),
   ("#","Diving and space suits"),
   named("suit_helmet","Helmet",[(0,"Off"),(0.1,"90% clear"),(0.2,"80% clear"),(0.3,"70% clear"),(0.4,"60% clear"),(0.5,"50% clear"),(0.6,"40% clear"),(0.7,"30% clear")]),
   named("suit_back","View back",[(round(v/100,3),f"{v} cm") for v in (-5,0,2.5,5,7.5,10,12.5,15,20)]),
   named("suit_bob","Suit view bob",[(0,"Off"),(0.25,"25%"),(0.5,"50%"),(0.75,"75%"),(1,"100%")]),
 ]),
 ("options_vr_body","VR_BODY","VR: Body and hands",[
   ("#","Body"),
   named("full_body","Body",[(0,"Weapons only"),(1,"Full body"),(2,"Hands only")]),
   tog("own_idle","Idle moves"),
   x("body_scale","Body size",0.5,2.0,0.05),
   x("shoulder_width","Shoulders",0.5,2.0,0.05),
   m("body_back","Body back",-0.3,0.3,0.05),
   m("body_follow","Body follow",0.0,1.5,0.1,1),
   deg("torso_twist","Torso twist",0,90,5),
   ("#","Arms"),
   named("arm_length","Arm length",[(0,"Character's")]+[(round(v,2),f"{v:.2f} m") for v in rng(0.45,0.8,0.01)]),
   x("arm_scale","Reach",0.5,2.0,0.05),
   x("arm_stretch","Max stretch",1.0,3.0,0.1,1),
   share("elbow_out","Elbows out",0.0,3.0,0.1,1),
   x("forearm_length","Forearms",0.7,1.5,0.05),
   s("elbow_lag","Elbow lag",0.0,0.3,0.01),
   share("elbow_follow","Elbow follow",0.0,1.0,0.1,1),
   share("forearm_twist","Forearm twist",0.0,1.0,0.1,1),
   ("#","Floating hands"),
   tog("own_hand","Floating hands"),
   x("hand_scale","Hand size",0.5,2.0,0.05),
   m("hand_back","Hands back",-0.1,0.1,0.01),
   m("hand_up","Hands up",-0.1,0.1,0.01),
   deg("hand_roll","Hand roll",-90,90,5),
   tog("hands_collide","Stop at walls"),
 ]),
 ("options_vr_weapons","VR_WEAPONS","VR: Weapons",[
   ("#","Blades in hand"),
   deg("saber_angle","Blade angle",-180,180,5),
   deg("hilt_turn","Hilt turn",-180,180,15),
   m("hilt_slide","Hilt slide",-0.1,0.1,0.005,3),
   deg("melee_hilt_turn","Melee turn",-180,180,15),
   tog("two_hands","Two hands"),
   share("two_hand_pivot","2-hand pivot",0.0,1.0,0.1,1),
   deg("left_grip_turn","Left grip",-180,180,5),
   ("#","Lightsaber staffs"),
   m("staff_single_slide","1 lit: up",-0.5,0.5,0.01),
   m("staff_grip_in","Left in",-0.2,0.2,0.01),
   deg("staff_left_roll","Left roll",-180,180,15),
   deg("staff_left_tilt","Left tilt",-180,180,15),
   m("staff_single_left_slide","1 lit: along",-0.3,0.3,0.01),
   m("staff_single_left_out","1 lit: out",-0.2,0.2,0.005,3),
   ("#","Guns"),
   deg("gun_pitch","Barrel tilt",-45,45,5),
   m("gun_down","Gun lower",-0.1,0.1,0.005,3),
   m("gun_out","Gun out",-0.1,0.1,0.005,3),
   tog("aim_laser","Aim laser"),
   tog("crosshair","Crosshair"),
   m("crosshair_distance","Cross. distance",0.0,10.0,0.5,1),
   share("crosshair_size","Cross. size",0.05,0.6,0.05),
   ("#","Grenades"),
   ms("grenade_full_speed","Full throw",3,20,1,0),
   share("grenade_most","Hardest",0.1,1.0,0.05),
   m("grenade_out","Out of palm",-0.1,0.1,0.01),
   m("grenade_side","Sideways",-0.1,0.1,0.01),
   ("#","Drawing by hand"),
   tog("grip_draw","Grip draw"),
   tog("grip_each","Separate weapons"),
   m("grip_zone","Zone size",0.05,0.4,0.01),
   share("grip_rumble","Zone rumble",0.0,1.0,0.1,1),
   ("press","grip_zones_reset","Reset zones","Put all weapon zones back to their start positions. To move a zone, hold the grip of the hand that uses it in the zone for 3 seconds. Then move your hand and release the grip."),
 ]),
 ("options_vr_blades","VR_BLADES","VR: Combat",[
   ("#","1:1 blades"),
   tog("one_to_one","1:1 blades"),
   ms("swing_speed","Swing (1:1 off)",0.0,6.0,0.25),
   ms("blade_cut_speed","Cuts from",0.5,6.0,0.25),
   s("blade_stroke_gap","Stroke gap",0.0,1.0,0.05),
   ms("saber_throw_speed","Throw swing",0.0,6.0,0.25),
   deg("saber_throw_lift","Throw lift",-30,45,5),
   share("hit_rumble","Hit rumble",0.0,1.0,0.1,1),
   tog("blade_marks","Blade sparks"),
   ("#","Blaster bolts"),
   tog("bolt_blocking","1:1 bolt blocking"),
   tog("bolt_any","Turn passing bolts"),
   m("bolt_width","Block width",0.0,1.0,0.01),
   m("bolt_width_adv","Width + (Advanced)",0.0,0.5,0.01),
   m("bolt_width_master","Width + (Master)",0.0,0.5,0.01),
   m("bolt_below","Block below hilt",0.0,1.5,0.05),
   share("bolt_reflect_2","Send back % (Adv.)",0,100,5,0),
   share("bolt_reflect_3","Send back % (Master)",0,100,5,0),
   tog("bolt_debug","Show bolt cone"),
   ("#","Your two blades"),
   tog("blades_collide","Blades meet"),
   ms("blades_collide_speed","Caught to",0.0,40.0,2,0),
   ms("blades_part_speed","Push through",5,60,5,0),
   tog("own_blade_sparks","Touch sparks"),
   tog("own_blade_clang","Clang"),
   ("#","Swing sounds"),
   ms("swing_sound","Sound from",0.0,6.0,0.25),
   m("swing_sound_distance","Sound travel",0.1,1.5,0.05),
   s("saber_sound_gap","Saber gap",0.0,1.5,0.05),
   s("melee_sound_gap","Melee gap",0.0,1.5,0.05),
 ]),
 ("options_vr_gestures","VR_GESTURES","VR: Force gestures",[
   ("#","Casting"),
   tog("force_gestures","Gestures"),
   m("gesture_distance","Gesture move",0.05,0.6,0.05),
   ("#","Powers by hand move"),
   gesture("gesture_forward","Forward"),
   gesture("gesture_back","Back"),
   gesture("gesture_left","Left"),
   gesture("gesture_right","Right"),
   gesture("gesture_up","Up"),
   gesture("gesture_down","Down"),
 ]),
 ("options_vr_foes","VR_FOES","VR: Foes and locks",[
   ("#","Saber locks"),
   named("lock_chance","Locks",[(0,"Never"),(0.05,"5%"),(0.1,"10%"),(0.2,"20%"),(0.3,"30%"),(0.5,"50%"),(1,"Always")]),
   tog("lock_pose","Lock pose"),
   tog("lock_view","Lock view"),
   share("lock_pull","Pull (no pose)",0.0,1.0,0.1,1),
   share("lock_push","Push a press",1,20,1,0),
   share("lock_foe_rate","Foe pushes/s",0,20,1,0),
   s("lock_delay","Presses after",0.0,3.0,0.1,1),
   ("#","Calm foes"),
   tog("calm_foes","Calm foes"),
   m("foe_walk_distance","Walk within",0,30,1,0),
   share("foe_circling","Circling",0,10,1,0),
   share("foe_chain","Swings in row",1,10,1,0),
   share("foe_swing_speed","Attack speed",0.25,1.0,0.05),
   s("foe_retreat_min","Back off min",0.0,5.0,0.1,1),
   s("foe_retreat_max","Back off max",0.0,5.0,0.1,1),
   x("foe_rest_scale","Rest",0.0,5.0,0.1,1),
   s("foe_rest_min","Rest min",0.0,5.0,0.1,1),
 ]),
 ("options_vr_hud","VR_HUD","VR: Menu panel and HUD",[
   ("#","Menu panel"),
   m("panel_distance","Distance",0.5,4.0,0.1,1),
   m("panel_width","Width",0.5,4.0,0.1,1),
   share("pointer_steady","Pointer steady",0.0,1.0,0.1,1),
   ("#","HUD"),
   x("hud_scale","HUD size",0.5,2.5,0.05),
   share("hud_edge","Side width",0.1,0.45,0.01),
   share("hud_shift","Sides out",0.0,1.0,0.02),
   share("bark_height","Bubble height",0.05,0.9,0.05),
   s("portraits_shown","Portraits",0,20,1,0),
   x("portraits_scale","Portrait size",0.5,3.0,0.1,1),
   s("bar_shown","Action bar",0,20,1,0),
   x("map_scale","Minimap",0.5,3.0,0.1,1),
   named("enemy_bars","Foe bars",[(0,"Hidden")]+[(round(v,2),f"{v:.2f} x") for v in rng(0.25,3.0,0.05)]),
 ]),
 ("options_vr_wrist","VR_WRIST","VR: Forearm HUD",[
   ("#","Forearm HUD"),
   tog("wrist_hud","Forearm HUD"),
   m("vitals_length","Size",0.04,0.3,0.01),
   m("wrist_back","Along arm",-0.1,0.4,0.01),
   m("wrist_up","Up",-0.1,0.1,0.01),
   deg("wrist_tilt","Tilt",-90,180,5),
   deg("vitals_roll","Around arm",-180,180,5),
   deg("vitals_turn","Turn",-180,180,5),
   tog("wrist_hidden","Behind arm"),
   ("#","Commlink"),
   tog("commlink","Commlink"),
   named("commlink_color","Color",[(0,"As the game"),(1,"Blue"),(2,"Green")]),
   share("commlink_rest","At rest",0.0,1.0,0.02),
   share("commlink_solid","Looked at",0.1,1.0,0.05),
   m("commlink_size","Button size",0.02,0.08,0.005,3),
   m("commlink_back","Buttons back",0.0,0.4,0.01),
   m("commlink_lift","Above sleeve",-0.03,0.1,0.002,3),
   deg("commlink_roll","Around arm",-180,180,5),
   m("commlink_map","Map width",0.1,0.8,0.02),
   m("commlink_map_up","Map above arm",0.0,0.5,0.02),
   share("commlink_map_solid","Map clearness",0.1,1.0,0.05),
   share("commlink_beam","Map light",0.0,1.0,0.05),
   m("commlink_drop","Map closes at",0.3,1.0,0.05),
   ("#","Belt and shoulders"),
   tog("belt","Utility belt"),
   s("belt_take","Hold to take",0.0,1.5,0.05),
   ms("belt_jab","Use from",0.5,5.0,0.25),
   m("belt_out","Belt away",-0.1,0.3,0.01),
   m("belt_up","Belt up",-0.3,0.4,0.01),
   tog("shield_buttons","Shoulder shields"),
 ]),
 ("options_vr_talk","VR_TALK","VR: Consoles and talk",[
   ("#","Consoles"),
   m("terminal_width","Width",0.3,1.5,0.05),
   m("terminal_distance","Distance",0.4,2.0,0.05),
   m("terminal_down","Below eyes",-0.2,1.0,0.05),
   deg("terminal_angle","Angle",0,90,5),
   ("#","Conversations"),
   named("talk_first_person","Talk view",[(0,"Game cameras"),(1,"Own eyes")]),
   ("#","Conversation box"),
   share("talk_column","Text width",300,1200,20,0),
   x("talk_scale","Size",0.3,2.0,0.05),
   share("talk_right","Right edge",-1.5,1.5,0.05),
   share("talk_down","Down",-1.0,1.0,0.05),
   deg("talk_turn","Turn",-80,80,5),
   share("talk_alpha","Solidity",0.1,1.0,0.05),
 ]),
 ("options_vr_scenes","VR_SCENES","VR: Scenes and minigames",[
   ("#","Scenes"),
   named("flat_scenes","Cutscenes",[(0,"Around you"),(1,"Flat panel")]),
   ("#","Minigames"),
   named("swoop_view","Minigames",[(0,"Flat panel"),(1,"Ride along")]),
   x("swoop_steer","Steering",0.5,4.0,0.25),
   x("swoop_hud_spread","HUD spread",0.5,3.0,0.1,1),
   ("#","Swoop seat"),
   named("swoop_seat","Swoop view",[(0,"Chase camera"),(1,"On the seat")]),
   m("swoop_seat_up","Seat height",0.0,3.0,0.05),
   m("swoop_seat_forward","Seat forward",-2.0,2.0,0.05),
   m("swoop_hud_ahead","HUD distance",0.1,3.0,0.05),
   m("swoop_hud_down","HUD down",-1.0,1.5,0.05),
   x("swoop_hud_size","HUD size",0.05,1.5,0.05),
   x("swoop_seat_hud_spread","Seat HUD spread",0.1,3.0,0.05),
   deg("swoop_hud_tilt","HUD tilt",-60,80,5),
 ]),
 ("options_vr_controls","VR_CONTROLS","VR: Controls",[
   ("#","Fighting"),
   bind("attack","Attack"),
   bind("wheel","Power wheel"),
   bind("feat_attack","Feat attack"),
   bind("next_feat","Next feat"),
   ("#","Action bar"),
   bind("left_slot","Left slot"),
   bind("step_left_slot","Step left"),
   bind("right_slot","Right slot"),
   bind("step_right_slot","Step right"),
   ("#","Target"),
   bind("use","Use"),
   bind("next_action","Next action"),
   bind("previous_action","Prev action"),
   ("#","Moving and view"),
   bind("jump","Jump"),
   bind("crouch","Crouch"),
   bind("menu","Menu"),
   bind("first_person","1st person"),
   ("#","Party and weapons"),
   bind("leader","Leader"),
   bind("switch_weapons","Weapon sets"),
   bind("solo","Solo mode"),
   bind("stealth","Stealth"),
   bind("holster","Holster"),
   bind("saber_style","Saber style"),
   bind("right_hand","Right hand"),
   ("#","Classic KOTOR combat"),
   bind("classic_pause","Pause"),
   bind("classic_next_target","Next target"),
   bind("classic_previous_target","Prev target"),
   bind("classic_cancel","Cancel last"),
   bind("classic_clear","Clear queue"),
   bind("classic_confirm","Confirm"),
   bind("classic_menu_left","Menu left"),
   bind("classic_menu_right","Menu right"),
   bind("classic_menu_up","Menu up"),
   bind("classic_menu_down","Menu down"),
   bind("classic_self_left","Self left"),
   bind("classic_self_right","Self right"),
   bind("classic_self_up","Self up"),
   bind("classic_self_down","Self down"),
   bind("classic_self_confirm","Self select"),
 ]),
 ("options_vr_image","VR_IMAGE","VR: Headset image",[
   ("#","Enhanced lighting"),
   tog("eye_effects","Effects"),
   tog("eye_msaa","Smooth edges"),
   ("#","Upscaling"),
   named("eye_upscale","Upscaler",[(0,"Same as window"),(1,"Off"),(2,"kjk's own"),(3,"AMD FSR")]),
   named("eye_scale","Eye size",[(0,"Full"),(1,"Quality"),(2,"Balanced"),(3,"Performance")]),
   ("#","Window"),
   named("window_mirror","Window",[(0,"Own view"),(1,"Right eye")]),
 ]),
]

def rs_str(t): return '"' + t.replace('\\','\\\\').replace('"','\\"') + '"'
out=[]
out.append("// Generated by tools/vr/options_pages.py (the VR fork's options pages): included by\n// `options.rs`. Each row's help is its key's own words from vr.ini\n// (`Help::Setting`, `ViewModel::setting_help`).\n")
allkeys=[]
for name,const,title,rows in PAGES:
    lines=[]
    for row in rows:
        if row[0]=="#":
            lines.append(f"    section({rs_str(row[1])}),")
        elif row[0]=="bind":
            lines.append(f"    bind_row({rs_str(row[2])}, \"scheme.{row[1]}\"),")
        elif row[0]=="press":
            lines.append(f"    Line {{ name: Ours({rs_str(row[2])}), help: Ours({rs_str(row[3])}), kind: LineKind::Press(\"vr.{row[1]}\", \"1\") }},")
        elif row[0]=="->":
            lines.append(f"    Line {{ name: Ours({rs_str(row[1])}), help: Ours(\"\"), kind: LineKind::Open({rs_str(row[2])}) }},")
        else:
            key,label,vals=row
            allkeys.append(key)
            for _,shown in vals:
                text=f"{label}: {shown}"
                assert len(text)<=LONGEST, text
                assert text.isascii(), text
            vs=", ".join(f"({rs_str(v)}, {rs_str(l)})" for v,l in vals)
            lines.append(f"    vr_row({rs_str(label)}, \"vr.{key}\", &[{vs}]),")
    out.append(f"const {const}: [Line; {len(lines)}] = [\n"+"\n".join(lines)+"\n];\n")
out.append(f"/// The VR fork's pages: its main page and its subpages.\nconst VR_PAGES: [Spec; {len(PAGES)}] = [")
for name,const,title,rows in PAGES:
    out.append(f"""    Spec {{
        name: {rs_str(name)},
        layout: "optfeedback",
        roles: &[
            ("LBL_TITLE", Text({rs_str(title)})),
            ("LB_OPTIONS", List(&{const})),
            ("BTN_DEFAULT", {"Hidden" if name=="options_vr" else "Defaults"}),
            ("BTN_BACK", Back),
        ],
        first: "LB_OPTIONS",
        help: &[],
    }},""")
out.append("];\n")
out.append(f"/// The powers a Force gesture may name, by the number its row steps\n/// through (`vr.gesture_*`).\npub const VR_GESTURE_CHOICES: [&str; {len(GESTURE_CHOICES)}] = [" + ", ".join(rs_str(w) for w in GESTURE_CHOICES) + "];\n")
open(__import__('os').path.join(__import__('os').path.dirname(__file__), '../../crates/ui/src/screens/options_vr.rs'),'w').write("\n".join(out))
import collections
print(len(allkeys), [k for k,c in collections.Counter(allkeys).items() if c>1])
pass
