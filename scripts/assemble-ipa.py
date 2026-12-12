"""Builds a Rusty IPA from a Sunbird-patched Discord IPA.

The base IPA already loads @executable_path/Frameworks/libphoenix.dylib, so swapping
that file for Rusty's loader is enough. Bundled wasm plugins are emptied, the user
installs plugins from inside Rusty. The app icon becomes Rusty's: its PNGs go next to
the binary and Info.plist names them instead of Discord's asset catalog icon, whose
alternate icons stay pickable.

usage: python -I scripts/assemble-ipa.py <base.ipa> <libphoenix.dylib> <out.ipa>
"""

import os
import plistlib
import sys
import zipfile

APP = 'Payload/Discord.app/'
DYLIB = APP + 'Frameworks/libphoenix.dylib'
PLUGINS = APP + 'Frameworks/libplm.plugins.so'
INFO = APP + 'Info.plist'
ASSETS = os.path.join(os.path.dirname(os.path.abspath(__file__)), '..', '.github', 'assets')
# The file iOS looks for, from the PNG it is made of.
ICONS = {
    'RustyIcon60x60@2x.png': 'ios-icon-120.png',
    'RustyIcon60x60@3x.png': 'ios-icon-180.png',
    'RustyIcon76x76@2x~ipad.png': 'ios-icon-152.png',
    'RustyIcon83.5x83.5@2x~ipad.png': 'ios-icon-167.png',
}


def rusty_icons(plist: bytes) -> bytes:
    """Info.plist with Rusty's icon and name as the app's own, in its own format."""
    info = plistlib.loads(plist)
    binary = plist.startswith(b'bplist')
    for key, files in (('CFBundleIcons', ['RustyIcon60x60']),
                       ('CFBundleIcons~ipad', ['RustyIcon60x60', 'RustyIcon76x76', 'RustyIcon83.5x83.5'])):
        icons = info.get(key) or {}
        # Without a name iOS skips the asset catalog and reads the files.
        icons['CFBundlePrimaryIcon'] = {'CFBundleIconFiles': files}
        info[key] = icons
    info.pop('CFBundleIconFile', None)
    info.pop('CFBundleIconFiles', None)
    # Show the app as Rusty on the home screen, not Discord.
    info['CFBundleDisplayName'] = 'Rusty'
    info['CFBundleName'] = 'Rusty'
    return plistlib.dumps(info, fmt=plistlib.FMT_BINARY if binary else plistlib.FMT_XML)


def main(base: str, dylib: str, out: str) -> None:
    loader = open(dylib, 'rb').read()
    if loader[:4] != b'\xcf\xfa\xed\xfe':
        raise SystemExit(f'{dylib} is not an arm64 Mach-O')
    icons = {APP + name: open(os.path.join(ASSETS, png), 'rb').read() for name, png in ICONS.items()}
    seen = set()
    with zipfile.ZipFile(base) as src, zipfile.ZipFile(out, 'w', zipfile.ZIP_DEFLATED) as dst:
        for info in src.infolist():
            if info.filename in icons:
                continue
            if info.filename == DYLIB:
                data = loader
            elif info.filename == PLUGINS:
                data = b'{}'
            elif info.filename == INFO:
                data = rusty_icons(src.read(info))
            else:
                data = src.read(info)
            seen.add(info.filename)
            dst.writestr(info, data, compress_type=info.compress_type)
        for name, data in icons.items():
            dst.writestr(name, data)
    missing = {DYLIB, PLUGINS, INFO} - seen
    if missing:
        raise SystemExit(f'base IPA has no {", ".join(sorted(missing))}')
    print(f'wrote {out}')


if __name__ == '__main__':
    if len(sys.argv) != 4:
        raise SystemExit(__doc__)
    main(*sys.argv[1:])
