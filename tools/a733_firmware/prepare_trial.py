#!/usr/bin/env python3
"""Prepare an opt-in A733 U-Boot trial; never install files or write a device."""
import argparse
import hashlib
import json
from pathlib import Path
import struct
import zlib


def checked_config(text):
    required = ('HUSH_PARSER', 'CMD_BOOTM', 'CMD_FDT', 'CMD_MEMORY', 'CMD_ITEST',
                'CMD_SOURCE', 'CMD_MISC', 'CMD_EXT4', 'CMD_EXT4_WRITE', 'CMD_FS_GENERIC')
    enabled = set(text.splitlines())
    missing = [name for name in required if 'CONFIG_' + name + '=y' not in enabled]
    if missing:
        raise ValueError('U-Boot lacks required commands: ' + ', '.join(missing))


def checked_image(data, kind):
    if len(data) < 64:
        raise ValueError('Truncated uImage')
    magic, crc, _, length, load, entry, payload_crc = struct.unpack_from('>7I', data)
    header = bytearray(data[:64]); header[4:8] = bytes(4)
    if magic != 0x27051956 or zlib.crc32(header) != crc or length != len(data) - 64 or zlib.crc32(data[64:]) != payload_crc:
        raise ValueError('Invalid uImage length or CRC')
    if data[30] != kind or data[31] != 0:
        raise ValueError('Unexpected uImage type or compression')
    if kind == 2 and (length != 4 * 1024 * 1024 or load != 0x41000000 or entry != load or data[29] != 2):
        raise ValueError('Not the checked A733 firmware container')


def compact_dtb(data):
    if len(data) < 40 or len(data) > 1024 * 1024:
        raise ValueError('Invalid DTB length')
    magic, total, structure, strings, reservations, version, compat, _, strings_size, structure_size = struct.unpack_from('>10I', data)
    if magic != 0xd00dfeed or total != len(data) or version < 17 or compat > 17 or reservations < 40 or reservations % 8:
        raise ValueError('Invalid DTB header')
    r_end = reservations
    while True:
        if r_end + 16 > len(data): raise ValueError('Unterminated DTB reservations')
        address, size = struct.unpack_from('>QQ', data, r_end); r_end += 16
        if address == size == 0: break
    spans = sorted([(0, 40), (reservations, r_end), (structure, structure + structure_size), (strings, strings + strings_size)])
    if structure % 4 or any(a < end for (_, end), (a, _) in zip(spans, spans[1:])) or spans[-1][1] > len(data):
        raise ValueError('Overlapping or out-of-bounds DTB blocks')
    end = spans[-1][1]
    if end > 256 * 1024:
        raise ValueError('DTB exceeds the firmware header space')
    # Unreferenced tail space may contain stale bytes; every declared block is retained unchanged.
    result = bytearray(data[:end]); struct.pack_into('>I', result, 4, end)
    return bytes(result)


def script():
    return '''# MIND A733 trial v1; ordinary Ubuntu remains the default.
setenv mind_mode none
setenv mind_request none
if load ${devtype} ${devnum}:1 0x45000000 /boot/mind-a733/state; then
  if test "${filesize}" = "200"; then
    if itest.b *0x45000000 == 0x57; then setenv mind_request watchdog; fi
    if itest.b *0x45000000 == 0x45; then setenv mind_request firmware; fi
  fi
fi
if test "${mind_request}" != "none"; then
  mw.b 0x45000000 0 1
  if ext4write ${devtype} ${devnum}:1 0x45000000 /boot/mind-a733/state 0x200; then
    mw.b 0x45000000 0xff 1
    if load ${devtype} ${devnum}:1 0x45000000 /boot/mind-a733/state; then
      if test "${filesize}" = "200"; then
        if itest.b *0x45000000 == 0; then
          setenv mind_mode ${mind_request}
          echo MIND-A733 trial consumed, next boot selects Ubuntu
        fi
      fi
    fi
  fi
fi
if test "${mind_mode}" = "firmware"; then
  if load ${devtype} ${devnum}:1 0x42000000 /boot/mind-a733/uefi.uimg; then
    if test "${filesize}" = "400040"; then
      if load ${devtype} ${devnum}:1 0x44000000 /boot/mind-a733/board.dtb; then
        if fdt addr 0x44000000; then
          setenv verify yes
        else
          setenv mind_mode none
        fi
      else
        setenv mind_mode none
      fi
    else
      setenv mind_mode none
    fi
  else
    setenv mind_mode none
  fi
fi
if test "${mind_mode}" != "none"; then
  mw.l 0x02050014 0x16aa00b0 1
  mw.l 0x0205000c 0x14af 1
  mw.l 0x02050010 0x16aa0001 1
  mw.l 0x02050014 0x16aa00b1 1
  mw.l 0x0205000c 0x14af 1
  if test "${mind_mode}" = "watchdog"; then
    echo MIND-A733: waiting for the 16-second watchdog reset
    sleep 24
  else
    echo MIND-A733: entering the experimental UEFI firmware
    bootm 0x42000000 - 0x44000000
  fi
  mw.l 0x02050014 0x16aa0000 1
  mw.b 0x45000000 0x46 1
  ext4write ${devtype} ${devnum}:1 0x45000000 /boot/mind-a733/state 0x200
  echo MIND-A733 trial returned or watchdog failed, starting Ubuntu
fi
if load ${devtype} ${devnum}:1 0x43100000 /boot/mind-a733/ubuntu.scr; then
  source 0x43100000
else
  echo MIND-A733: saved Ubuntu script missing
fi
'''


def wrap_script(text):
    data = text.encode('ascii')
    payload = struct.pack('>II', len(data), 0) + data
    header = bytearray(struct.pack('>7I4B32s', 0x27051956, 0, 0, len(payload), 0, 0, zlib.crc32(payload), 5, 2, 6, 0, b'MIND A733 one-shot trial v1'))
    struct.pack_into('>I', header, 4, zlib.crc32(header))
    return bytes(header) + payload


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('--ubuntu-script', type=Path, required=True)
    p.add_argument('--firmware', type=Path, required=True)
    p.add_argument('--dtb', type=Path, required=True)
    p.add_argument('--uboot-config', type=Path, required=True)
    p.add_argument('--output', type=Path, required=True)
    a = p.parse_args()
    checked_config(a.uboot_config.read_text())
    ubuntu, firmware, captured = a.ubuntu_script.read_bytes(), a.firmware.read_bytes(), a.dtb.read_bytes()
    checked_image(ubuntu, 6)
    checked_image(firmware, 2)
    dtb = compact_dtb(captured)
    if b'xunlong,orangepi-4-pro\0' not in dtb:
        raise ValueError('The DTB does not name this board')
    a.output.mkdir(parents=True, exist_ok=False)
    for name, data in [('ubuntu.scr', ubuntu), ('uefi.uimg', firmware), ('board.dtb', dtb), ('state', bytes(512))]:
        (a.output / name).write_bytes(data)
    (a.output / 'trial.cmd').write_text(script())
    (a.output / 'trial.scr').write_bytes(wrap_script(script()))
    checked_image((a.output / 'trial.scr').read_bytes(), 6)
    manifest = {'format': 1, 'status': 'unarmed; not installed', 'uboot_config_sha256': hashlib.sha256(a.uboot_config.read_bytes()).hexdigest(), 'captured_dtb_sha256': hashlib.sha256(captured).hexdigest(),
                'files': {f.name: hashlib.sha256(f.read_bytes()).hexdigest() for f in a.output.iterdir()}}
    (a.output / 'manifest.json').write_text(json.dumps(manifest, indent=2) + '\n')


if __name__ == '__main__':
    main()
