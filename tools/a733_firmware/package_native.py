#!/usr/bin/env python3
"""Package an already-built AArch64 trial image; write files, never devices (205-PRT-0021)."""
import argparse
import hashlib
import json
from pathlib import Path
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / 'scripts'))
import make_iso
import make_usb_image


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--source', required=True, type=Path)
    parser.add_argument('--output', required=True, type=Path)
    parser.add_argument('--wm-config', required=True, type=Path)
    parser.add_argument('--memory-config', type=Path)
    args = parser.parse_args()
    branch = subprocess.check_output(['git', 'branch', '--show-current'], cwd=ROOT, text=True).strip()
    if branch == 'fast-test':
        parser.error('Build and package on the track branch, never fast-test.')
    if args.output.exists():
        parser.error('Output must be a new directory; existing artifacts are not overwritten.')
    payloads = make_usb_image.slots(make_usb_image.read_payloads(args.source, 'aarch64'), 'aarch64')
    configs = {'data/wm.conf': args.wm_config.read_bytes()}
    if args.memory_config:
        configs['data/memory.conf'] = args.memory_config.read_bytes()
    for name, value in configs.items():
        limit = 2048 if name.endswith('memory.conf') else 65536
        if not value or len(value) > limit or b'\0' in value:
            parser.error(f'{name}: empty, oversized or contains NUL')
        value.decode('utf-8')
    # read_payloads selects executables and release data, not the owner's configuration.
    payloads.update(configs)
    payloads.update({'MINDTARGET': b'MIND-A733-VOLUME 1\n', 'link.conf': b'baud=460800 dev\n',
                     'data/mode.conf': b'maintenance\nlink-console\nremote-update\n'})
    args.output.mkdir(parents=True)
    when = make_iso.build_date()
    volume = args.output / 'boot.img'
    make_iso.boot_volume(payloads, volume, when)
    image = args.output / 'mind-a733.iso'
    digest = make_iso.write_iso(volume, image, when, 'aarch64')
    make_iso.check_iso(image)
    # Verify configuration in the final boot volume, not merely in the source directory.
    for name, expected in configs.items():
        offset = make_iso.VOLUME_LBA * make_iso.BLOCK
        found = subprocess.check_output(['mtype', '-i', f'{image}@@{offset}', f'::{name}'])
        if found != expected:
            raise ValueError(f'{name}: final-image readback differs')
    sha = lambda data: hashlib.sha256(data).hexdigest()
    manifest = {'packager_commit': subprocess.check_output(['git', 'rev-parse', 'HEAD'], cwd=ROOT, text=True).strip(),
                'source': str(args.source.resolve()), 'iso_sha256': digest, 'bytes': image.stat().st_size,
                'binary_sha256': {name: sha((args.source / name).read_bytes()) for name in
                                  ('kernel.elf', 'init.elf', 'usb_host.elf', 'link.elf', 'wm.elf', 'EFI/BOOT/BOOTAA64.EFI')},
                'config_sha256': {name: sha(value) for name, value in configs.items()},
                'slots': 'Confirmed A', 'storage': 'read-only Live boot volume in RAM',
                'native_result': 'not tested by packaging'}
    (args.output / 'manifest.json').write_text(json.dumps(manifest, indent=2) + '\n')
    print(json.dumps(manifest, indent=2))


if __name__ == '__main__':
    main()
