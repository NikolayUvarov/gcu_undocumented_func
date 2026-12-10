#!/usr/bin/env python3
"""Run the EFI probe on QEMU with a synthetic A733-shaped tree, not A733 hardware."""
import argparse
from pathlib import Path
import re
import struct
import subprocess


def tree(extra_base=0x49342000):
    strings = bytearray()
    body = bytearray()
    def word(value): body.extend(struct.pack('>I', value))
    def align():
        while len(body) % 4: body.append(0)
    def begin(name): word(1); body.extend(name.encode() + b'\0'); align()
    def prop(name, value):
        offset = len(strings); strings.extend(name.encode() + b'\0')
        word(3); word(len(value)); word(offset); body.extend(value); align()
    begin('')
    prop('compatible', b'xunlong,orangepi-4-pro\0arm,sun60iw2p1\0')
    begin('cpus')
    prop('#address-cells', struct.pack('>I', 1)); prop('#size-cells', struct.pack('>I', 0))
    for i in range(8):
        begin(f'cpu@{i << 8:x}')
        prop('device_type', b'cpu\0'); prop('enable-method', b'psci\0')
        prop('reg', struct.pack('>I', i << 8)); word(2)
    word(2); word(2); word(9)
    reservations = struct.pack('>6Q', 0x48000000, 0x1000000, extra_base, 0xcbd600, 0, 0)
    offset = 40 + len(reservations)
    size = offset + len(body) + len(strings)
    return struct.pack('>10I', 0xd00dfeed, size, offset, offset + len(body), 40, 17, 16, 0, len(strings), len(body)) + reservations + body + strings


def run_case(work, efi, firmware, label, dtb, expected, el=1):
    here = work / label; here.mkdir()
    disk = here / 'esp.img'
    with disk.open('wb') as f: f.truncate(64 * 1024 * 1024)
    subprocess.run(['mkfs.vfat', '-F', '32', str(disk)], check=True, stdout=subprocess.DEVNULL)
    subprocess.run(['mmd', '-i', str(disk), '::EFI', '::EFI/BOOT'], check=True)
    files = {'BOARD.DTB': dtb, 'TRIAL.MODE': b'probe\n', 'TRIAL.LOG': b' ' * 65536}
    for name, data in files.items():
        path = here / name; path.write_bytes(data)
        subprocess.run(['mcopy', '-i', str(disk), str(path), '::' + name], check=True)
    subprocess.run(['mcopy', '-i', str(disk), str(efi), '::EFI/BOOT/BOOTAA64.EFI'], check=True)
    machine = 'virt,virtualization=' + ('on' if el == 2 else 'off')
    cmd = ['qemu-system-aarch64', '-machine', machine, '-cpu', 'cortex-a57', '-smp', '4', '-m', '1024',
           '-bios', str(firmware), '-drive', f'file={disk},format=raw,if=none,id=boot',
           '-device', 'virtio-blk-pci,drive=boot', '-device', 'ramfb', '-display', 'none',
           '-monitor', 'none', '-serial', 'file:' + str(here / 'serial.log'), '-no-reboot', '-net', 'none']
    with (here / 'qemu.log').open('wb') as log:
        subprocess.run(cmd, check=True, timeout=90, stdout=log, stderr=subprocess.STDOUT)
    subprocess.run(['mcopy', '-o', '-i', str(disk), '::TRIAL.LOG', str(here / 'result.log')], check=True)
    result = (here / 'result.log').read_text().rstrip()
    if expected not in result: raise AssertionError(f'{label}: missing {expected!r}: {result[-2000:]}')
    registers = re.search(r'MMU: EL([12]) SCTLR=(0x[0-9a-f]+) TCR=(0x[0-9a-f]+) TTBR0=(0x[0-9a-f]+) MAIR=(0x[0-9a-f]+) MMFR0=(0x[0-9a-f]+)', result)
    if registers is None: raise AssertionError(f'{label}: no MMU snapshot')
    level, sctlr, tcr, ttbr0, mair, _ = (int(value, 0) for value in registers.groups())
    if level != el or not sctlr & 1 or not ttbr0 or not mair or not 16 <= tcr & 63 <= 32:
        raise AssertionError(f'{label}: unexpected AAVMF MMU snapshot: {registers.group(0)}')
    valid_case = label in ('valid', 'valid-el2')
    if valid_case and ('REFUSED' in result or 'protected before MIND=true' not in result):
        raise AssertionError(result[-2000:])
    if not valid_case and 'FDT INSTALLED' in result: raise AssertionError('Refused DT installed')
    print(f'PASS {label}: EFI ran at EL{el}, MMU snapshot persisted, expected result recorded, reset completed', flush=True)


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('--efi', required=True, type=Path)
    p.add_argument('--firmware', type=Path, default=Path('/usr/share/AAVMF/AAVMF_CODE.fd'))
    p.add_argument('--output', required=True, type=Path)
    a = p.parse_args(); a.output.mkdir(parents=True, exist_ok=False)
    valid = tree()
    run_case(a.output, a.efi, a.firmware, 'valid', valid, 'FDT INSTALLED; PROBE COMPLETE')
    run_case(a.output, a.efi, a.firmware, 'valid-el2', valid, 'FDT INSTALLED; PROBE COMPLETE', el=2)
    run_case(a.output, a.efi, a.firmware, 'invalid', b'bad\0' + valid[4:], 'REFUSED: COMPROMISED_DATA')
    run_case(a.output, a.efi, a.firmware, 'unmapped', tree(0x20000000), 'REFUSED: COMPROMISED_DATA')


if __name__ == '__main__': main()
