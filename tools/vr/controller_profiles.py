#!/usr/bin/env python3
"""Writes kjk VR's controller profiles from the OpenXR registry.

    python3 tools/vr/controller_profiles.py path/to/xr.xml

xr.xml is the OpenXR registry (KhronosGroup/OpenXR-SDK,
specification/registry/xr.xml). For each profile kjk knows this writes
crates/vr/controllers/<name>.ini (the game's bindings, then every input the
profile has, with what it fits) and crates/vr/src/components.rs (the same
inputs, by which the game checks a player's bindings).
"""

import sys
import xml.etree.ElementTree as ET
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
L = '/user/hand/left/input/'
R = '/user/hand/right/input/'

# The game's slots, in the files' order, and the kind of action each is.
BUTTONS = ['a', 'b', 'x', 'y', 'menu', 'left_stick_click', 'right_stick_click']
SQUEEZES = ['left_trigger', 'right_trigger', 'left_grip', 'right_grip']
EXTRAS = ['extra_1', 'extra_2', 'extra_3', 'extra_4']
STICKS = ['walk', 'turn']
POSES = ['right_aim_pose', 'left_aim_pose', 'right_grip_pose', 'left_grip_pose']
HAPTICS = ['right_haptic', 'left_haptic']

POSE_BINDINGS = {
    'right_aim_pose': R + 'aim/pose',
    'left_aim_pose': L + 'aim/pose',
    'right_grip_pose': R + 'grip/pose',
    'left_grip_pose': L + 'grip/pose',
    'right_haptic': '/user/hand/right/output/haptic',
    'left_haptic': '/user/hand/left/output/haptic',
}

STANDARD = {
    'left_stick_click': L + 'thumbstick/click',
    'right_stick_click': R + 'thumbstick/click',
    'left_trigger': L + 'trigger/value',
    'right_trigger': R + 'trigger/value',
    'left_grip': L + 'squeeze/value',
    'right_grip': R + 'squeeze/value',
    'walk': L + 'thumbstick',
    'turn': R + 'thumbstick',
}
FACE = {
    'a': R + 'a/click',
    'b': R + 'b/click',
    'x': L + 'x/click',
    'y': L + 'y/click',
    'menu': L + 'menu/click',
}

# name: (title, profile, note, bindings)
PROFILES = {
    'touch': (
        'Meta Quest Touch (and controllers runtimes offer as Touch)',
        '/interaction_profiles/oculus/touch_controller',
        'OpenXR 1.0',
        {**STANDARD, **FACE},
    ),
    'index': (
        'Valve Index',
        '/interaction_profiles/valve/index_controller',
        'OpenXR 1.0; both hands have A and B, the left hand\'s play X and Y; '
        'the menu is a firm press on the left trackpad',
        {
            **STANDARD,
            'a': R + 'a/click',
            'b': R + 'b/click',
            'x': L + 'a/click',
            'y': L + 'b/click',
            'menu': L + 'trackpad/force',
        },
    ),
    'pico4': (
        'Pico 4',
        '/interaction_profiles/bytedance/pico4_controller',
        'XR_BD_controller_interaction',
        {**STANDARD, **FACE},
    ),
    'reverb_g2': (
        'HP Reverb G2',
        '/interaction_profiles/hp/mixed_reality_controller',
        'XR_EXT_hp_mixed_reality_controller',
        {**STANDARD, **FACE},
    ),
    'wmr': (
        'Windows Mixed Reality',
        '/interaction_profiles/microsoft/motion_controller',
        'OpenXR 1.0; no face buttons: A and X are the trackpads\' clicks, B the '
        'right menu button; Y is unbound; grips are buttons',
        {
            **STANDARD,
            'left_grip': L + 'squeeze/click',
            'right_grip': R + 'squeeze/click',
            'a': R + 'trackpad/click',
            'b': R + 'menu/click',
            'x': L + 'trackpad/click',
            'menu': L + 'menu/click',
        },
    ),
    'vive': (
        'HTC Vive wands',
        '/interaction_profiles/htc/vive_controller',
        'OpenXR 1.0; trackpads, no sticks: walk and turn by touch, A and X their '
        'clicks, B the right menu button; Y and the stick clicks are unbound; '
        'grips are buttons',
        {
            'left_trigger': L + 'trigger/value',
            'right_trigger': R + 'trigger/value',
            'left_grip': L + 'squeeze/click',
            'right_grip': R + 'squeeze/click',
            'walk': L + 'trackpad',
            'turn': R + 'trackpad',
            'a': R + 'trackpad/click',
            'b': R + 'menu/click',
            'x': L + 'trackpad/click',
            'menu': L + 'menu/click',
        },
    ),
    'simple': (
        'any other controller (Khronos simple controller)',
        '/interaction_profiles/khr/simple_controller',
        'OpenXR 1.0; only a select and a menu button a hand: the triggers and '
        'the menu, no sticks; a last resort',
        {
            'left_trigger': L + 'select/click',
            'right_trigger': R + 'select/click',
            'menu': L + 'menu/click',
        },
    ),
}

KINDS = {
    'XR_ACTION_TYPE_BOOLEAN_INPUT': ('Button', 'button (on/off)'),
    'XR_ACTION_TYPE_FLOAT_INPUT': ('Analogue', 'analogue'),
    'XR_ACTION_TYPE_VECTOR2F_INPUT': ('Stick', 'stick or trackpad (2D)'),
    'XR_ACTION_TYPE_POSE_INPUT': ('Pose', 'pose'),
    'XR_ACTION_TYPE_VIBRATION_OUTPUT': ('Rumble', 'rumble'),
}

FITS = {
    'Button': 'buttons, extra_*, triggers, grips',
    'Analogue': 'buttons, extra_*, triggers, grips',
    'Stick': 'walk, turn',
    'Pose': 'the poses',
    'Rumble': 'the rumbles',
}

HEAD = """# kjk VR controller profile: {title}.
# The game writes this file when it is missing; delete it to get the
# newest default back. Edit it to bind the game's controls to other
# inputs of these controllers. A line is `control = input`; several
# inputs a comma apart; nothing after `=` leaves the control unbound.
# Inputs are OpenXR paths of this profile ({note}); the end of the file
# lists every one, and which controls it fits. A binding that does not fit
# is left out, the rest kept; if the runtime refuses the file even so, the
# game's own profile plays (kjk.log says why). What each control does in
# play is scheme.ini's. Changes take effect the next time the game starts.

profile = {profile}
"""

GROUPS = [
    ('# Buttons', BUTTONS),
    ('# Triggers and grips (pulled 0 to 1)', SQUEEZES),
    ('# Spare buttons: unbound; bind an input here and give it an action in '
     'scheme.ini', EXTRAS),
    ('# Sticks: walk (left), turn (right); each way of each is a control of '
     'scheme.ini too', STICKS),
    ('# Poses and rumble', POSES + HAPTICS),
]


def components(root, profile):
    for p in root.iter('interaction_profile'):
        if p.get('name') == profile and p.find('component') is not None:
            hands = [u.get('path') for u in p.findall('user_path')]
            out = []
            for c in p.findall('component'):
                if c.get('system'):
                    continue
                only = c.get('user_path')
                out.append((c.get('subpath'), c.get('type'), [only] if only else hands))
            return out
    raise SystemExit(f'{profile} is not in the registry')


def ini(name, root):
    title, profile, note, bindings = PROFILES[name]
    lines = [HEAD.format(title=title, profile=profile, note=note)]
    every = {**POSE_BINDINGS, **bindings}
    for heading, keys in GROUPS:
        lines.append('')
        lines.append(heading)
        lines.extend(f'{key} = {every.get(key, "")}'.rstrip() for key in keys)
    lines.append('')
    lines.append('# Every input of this profile (the OpenXR registry; the system')
    lines.append('# button is the runtime\'s), as /user/hand/<left or right> then')
    lines.append('# the path, the kind of input, and the controls it fits:')
    found = components(root, profile)
    for hand in ['/user/hand/left', '/user/hand/right']:
        side = hand.rsplit('/', 1)[1]
        lines.append(f'#')
        lines.append(f'#   {side} hand ({hand}...):')
        for subpath, kind, hands in found:
            if hand not in hands:
                continue
            short, words = KINDS[kind]
            lines.append(f'#     {subpath:<24} {words:<24} {FITS[short]}')
    return '\n'.join(lines) + '\n'


def rust(root):
    out = [
        '//! Every input of each controller profile kjk knows, from the OpenXR',
        '//! registry (xr.xml), by which a player\'s bindings are checked',
        '//! (`profiles::checked`). Written by tools/vr/controller_profiles.py;',
        '//! do not edit.',
        '',
        '/// What kind of input a component is.',
        '#[derive(Debug, Clone, Copy, PartialEq, Eq)]',
        'pub enum Kind {',
        '    Button,',
        '    Analogue,',
        '    Stick,',
        '    Pose,',
        '    Rumble,',
        '}',
        '',
        '/// A component: its path under the hand, its kind, and whether the left',
        '/// and the right hand have it.',
        'pub type Component = (&\'static str, Kind, bool, bool);',
        '',
        '/// Each profile and its components (the system button left out: the',
        '/// runtime\'s).',
        f'pub const PROFILES: [(&str, &[Component]); {len(PROFILES)}] = [',
    ]
    for name, (_, profile, _, _) in PROFILES.items():
        out.append(f'    (')
        out.append(f'        "{profile}",')
        out.append('        &[')
        for subpath, kind, hands in components(root, profile):
            left = '/user/hand/left' in hands
            right = '/user/hand/right' in hands
            out.append(
                f'            ("{subpath}", Kind::{KINDS[kind][0]}, {str(left).lower()}, {str(right).lower()}),'
            )
        out.append('        ],')
        out.append('    ),')
    out.append('];')
    return '\n'.join(out) + '\n'


def main():
    if len(sys.argv) != 2:
        raise SystemExit(__doc__)
    root = ET.parse(sys.argv[1]).getroot()
    for name in PROFILES:
        path = ROOT / 'crates/vr/controllers' / f'{name}.ini'
        path.write_text(ini(name, root))
    (ROOT / 'crates/vr/src/components.rs').write_text(rust(root))


if __name__ == '__main__':
    main()
