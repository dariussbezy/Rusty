"""Builds a Rusty IPA from a Sunbird-patched Discord IPA.

The base IPA already loads @executable_path/Frameworks/libphoenix.dylib, so swapping
that file for Rusty's loader is enough. Bundled wasm plugins are emptied, the user
installs plugins from inside Rusty.

usage: python -I scripts/assemble-ipa.py <base.ipa> <libphoenix.dylib> <out.ipa>
"""

import sys
import zipfile

DYLIB = 'Payload/Discord.app/Frameworks/libphoenix.dylib'
PLUGINS = 'Payload/Discord.app/Frameworks/libplm.plugins.so'


def main(base: str, dylib: str, out: str) -> None:
    loader = open(dylib, 'rb').read()
    if loader[:4] != b'\xcf\xfa\xed\xfe':
        raise SystemExit(f'{dylib} is not an arm64 Mach-O')
    seen = set()
    with zipfile.ZipFile(base) as src, zipfile.ZipFile(out, 'w', zipfile.ZIP_DEFLATED) as dst:
        for info in src.infolist():
            if info.filename == DYLIB:
                data = loader
            elif info.filename == PLUGINS:
                data = b'{}'
            else:
                data = src.read(info)
            seen.add(info.filename)
            dst.writestr(info, data, compress_type=info.compress_type)
    missing = {DYLIB, PLUGINS} - seen
    if missing:
        raise SystemExit(f'base IPA has no {", ".join(sorted(missing))}')
    print(f'wrote {out}')


if __name__ == '__main__':
    if len(sys.argv) != 4:
        raise SystemExit(__doc__)
    main(*sys.argv[1:])
