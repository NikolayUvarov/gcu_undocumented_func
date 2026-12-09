#!/usr/bin/env python3
"""Recover the A733 BSP 1.2.3 Gen1 link on the audited Orange Pi 4 Pro."""
import ctypes
import mmap
import os
from pathlib import Path
import time

HOST = Path('/sys/bus/platform/devices/6000000.pcie')
PCI = Path('/sys/bus/pci/devices')
DT = Path('/proc/device-tree')
DBI, APP = 0x06000000, 0x06400000
SPEED_REQUEST, LINK_ENABLE, LINK_STATE = 0x80c, 0xc00, 0xe0c


def main():
    def log(message):
        print('a733-pcie-recover: ' + message, flush=True)

    compatible = (DT / 'compatible').read_bytes().split(b'\0')
    if b'xunlong,orangepi-4-pro' not in compatible and b'orangepi,orangepi-4-pro' not in compatible:
        raise RuntimeError('Board compatible is outside the audited configuration')
    if os.uname().release != '5.15.147-sun60iw2':
        raise RuntimeError('Kernel changed; review this workaround before enabling it')
    devices = sorted(p.name for p in PCI.iterdir())
    if devices != ['0000:00:00.0']:
        log('A PCIe endpoint is already present; leaving the bus untouched')
        return
    node = DT / 'soc@3000000/pcie@6000000'
    if (node / 'max-link-speed').read_bytes() != b'\0\0\0\1':
        raise RuntimeError('The boot-time Gen1 overlay is required')
    if (node / 'compatible').read_bytes().split(b'\0')[0] != b'allwinner,sunxi-pcie-v300-rc':
        raise RuntimeError('PCIe compatible changed')
    if not (HOST / 'driver').is_symlink() or (HOST / 'power/runtime_status').read_text().strip() != 'active':
        raise RuntimeError('The PCIe host must be bound and active')
    control = HOST / 'power/control'
    previous = control.read_text().strip()
    fd = os.open('/dev/mem', os.O_RDWR | os.O_SYNC)
    try:
        with mmap.mmap(fd, 4096, flags=mmap.MAP_SHARED,
                       prot=mmap.PROT_READ | mmap.PROT_WRITE, offset=DBI) as dbi:
            with mmap.mmap(fd, 4096, flags=mmap.MAP_SHARED,
                           prot=mmap.PROT_READ | mmap.PROT_WRITE, offset=APP) as app:
                def read(area, offset):
                    return ctypes.c_uint32.from_buffer(area, offset).value

                def write(area, offset, value):
                    ctypes.c_uint32.from_buffer(area, offset).value = value
                    return read(area, offset)

                if read(dbi, 0) != 0xabcd1f6d or read(dbi, 0xa0) & 15 != 1:
                    raise RuntimeError('Controller ID or target speed differs from the baseline')
                ltssm, speed = read(app, LINK_ENABLE), read(dbi, SPEED_REQUEST)
                if ltssm & 0x71 != 0x41:
                    raise RuntimeError('Expected an enabled root-port LTSSM')
                if read(app, LINK_STATE) & 3 == 3:
                    log('Link is already active; leaving it untouched')
                    return
                control.write_text('on')
                try:
                    # Leave the regulators, PHY and endpoint GPIOs with their drivers.
                    write(dbi, SPEED_REQUEST, speed & ~(1 << 17))
                    write(app, LINK_ENABLE, ltssm & ~1)
                    time.sleep(0.1)
                    write(app, LINK_ENABLE, ltssm)
                    deadline = time.monotonic() + 5
                    while time.monotonic() < deadline:
                        if read(app, LINK_STATE) & 3 == 3:
                            break
                        time.sleep(0.1)
                    else:
                        raise RuntimeError('Link did not recover within 5 seconds')
                    log(f'Link recovered: {read(app, LINK_STATE):#x}; rescanning')
                    (PCI / '0000:00:00.0/rescan').write_text('1')
                    deadline = time.monotonic() + 5
                    while time.monotonic() < deadline:
                        if (PCI / '0000:01:00.0/driver').is_symlink() and list(Path('/sys/class/block').glob('nvme*n*')):
                            log('NVMe driver and namespace are present')
                            return
                        time.sleep(0.1)
                    raise RuntimeError('Link recovered but no NVMe namespace appeared')
                finally:
                    write(app, LINK_ENABLE, ltssm)
                    control.write_text(previous)
    finally:
        os.close(fd)


if __name__ == '__main__':
    main()
