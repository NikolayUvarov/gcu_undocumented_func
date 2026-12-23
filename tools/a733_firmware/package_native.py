#!/usr/bin/env python3
"""Package an already-built AArch64 trial image; write files, never devices (205-PRT-0021)."""
import argparse
import hashlib
import ipaddress
import json
from pathlib import Path
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / 'scripts'))
import make_iso
import make_usb_image


def bench_peer(value):
    host, sep, port = value.partition(':')
    ip = ipaddress.IPv4Address(host)
    if ip.packed[0] == 0 or ip.packed[0] >= 224 or ip.is_loopback:
        raise ValueError('expected a unicast peer')
    if not sep or not port.isascii() or not port.isdecimal() or not 1 <= int(port) <= 65535:
        raise ValueError('expected IPv4:port')
    return str(ip), int(port)


# link.conf words a bench image may carry: bring-up steps that init reads, each opt-in, never a write policy
# (205-MOB-0023). `npu-job` lends the NPU to a733_npu (178-KRN-0341 part B); `a733-720p`: sunxi_display re-times the HDMI
# output to 1280x720 (205-DRV-0142). `aic8800` went with 205-KRN-0389: the radio starts on rails MIND reads.
LINK_WORDS = ('npu-identity', 'npu-job', 'a733-720p')


def link_conf(words):
    if len(set(words)) != len(words) or any(word not in LINK_WORDS for word in words):
        raise ValueError(f'link.conf words: only {", ".join(LINK_WORDS)}, each once')
    return ' '.join(('baud=460800 dev',) + tuple(words)).encode('ascii') + b'\n'


def time_server(value):
    ip = ipaddress.IPv4Address(value)
    if not ip.is_global or ip.is_multicast:
        raise ValueError('expected a public unicast NTP server')
    return str(ip)


def agent_files(path):
    with path.open('rb') as source:
        data = source.read(2049)
    with tempfile.TemporaryDirectory() as temp:
        check = Path(temp) / 'live_endpoint'
        subprocess.run(['rustc', '--edition=2021', 'tools/a733_firmware/live_endpoint.rs', '-o', check],
                       cwd=ROOT, check=True)
        result = subprocess.run([check], input=data, capture_output=True)
    if result.returncode:
        raise ValueError('Effector requires the active diagnostic policy and a pinned, unicast, token-none endpoint')
    endpoint, policy = result.stdout.split(b'\0')
    grant, config = endpoint.split(b'\n', 1)
    return {'data/effector/effector.conf': config,
            'data/effector/policy': policy}, grant + b'\n'


def network_files(effector=None, bench=None, time_servers=()):
    files, grants = agent_files(effector) if effector else ({}, b'')
    if len(time_servers) > 4 or len(set(time_servers)) != len(time_servers):
        raise ValueError('at most four distinct time servers')
    # timed sets the calendar clock that TLS needs when the board's RTC holds no valid time (trial 16).
    for server in time_servers:
        grants += f'timed {server} udp 123 4294967295\n'.encode('ascii')
    if bench:
        host, port = bench
        for protocol in ('tcp', 'udp'):
            grants += f'netbench {host} {protocol} {port} 3600 67108864\n'.encode('ascii')
    if grants:
        files['netpolicy.txt'] = grants
    return files


def trial_modes(link_only, effector):
    if link_only and effector:
        raise ValueError('--link-only cannot start a network Effector service')
    if link_only:
        return b'link-console\n'
    if not effector:
        raise ValueError('A733 tests require --effector-config PATH. Use --link-only for an explicit offline recovery.')
    return b'maintenance\nlink-console\n'


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--source', required=True, type=Path)
    parser.add_argument('--output', required=True, type=Path)
    parser.add_argument('--wm-config', required=True, type=Path)
    parser.add_argument('--memory-config', type=Path)
    parser.add_argument('--effector-config', type=Path, help='pinned endpoint for Live diagnostics and reboot')
    parser.add_argument('--bench-peer', type=bench_peer, metavar='IPv4:PORT', help='one TCP/UDP netbench peer')
    parser.add_argument('--time-server', type=time_server, action='append', default=[], metavar='IPv4',
                        help='an NTP server for timed, up to four; two that agree set the clock')
    parser.add_argument('--link-word', action='append', default=[], metavar='WORD',
                        help='a bring-up word for link.conf that init reads: ' + ', '.join(LINK_WORDS))
    parser.add_argument('--link-only', action='store_true', help='cable console without maintenance or remote updates')
    parser.add_argument('--trial', action='store_true',
                        help='slot A on trial with one try: unless the Effector server accepts the agent, the kernel or init restarts the board')
    args = parser.parse_args()
    branch = subprocess.check_output(['git', 'branch', '--show-current'], cwd=ROOT, text=True).strip()
    if branch == 'fast-test':
        parser.error('Build and package on the track branch, never fast-test.')
    if args.output.exists():
        parser.error('Output must be a new directory; existing artifacts are not overwritten.')
    try:
        modes = trial_modes(args.link_only, args.effector_config)
        network = network_files(args.effector_config, args.bench_peer, args.time_server)
        link = link_conf(args.link_word)
    except ValueError as error:
        parser.error(str(error))
    payloads = make_usb_image.slots(make_usb_image.read_payloads(args.source, 'aarch64'), 'aarch64')
    if args.trial:
        if args.effector_config is None:
            parser.error('--trial waits for the Effector server: it needs --effector-config')
        import boot_slots
        # One try and no fallback: the restart after a refused or unconfirmed trial leaves the one-shot spent (Ubuntu).
        payloads['MIND/BOOT0'] = boot_slots.record(1, 'A', tries=1, confirmed=False)
    configs = {'data/wm.conf': args.wm_config.read_bytes()}
    if args.memory_config:
        configs['data/memory.conf'] = args.memory_config.read_bytes()
    for name, value in configs.items():
        limit = 2048 if name.endswith('memory.conf') else 65536
        if not value or len(value) > limit or b'\0' in value:
            parser.error(f'{name}: empty, oversized or contains NUL')
        value.decode('utf-8')
    # read_payloads selects executables and release data, not the owner's configuration.
    configs.update(network)
    configs.update({'MINDTARGET': b'MIND-A733-VOLUME 1\n', 'link.conf': link,
                    'data/mode.conf': modes})
    payloads.update(configs)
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
                'binary_sha256': {name: sha(payloads['MIND/A/' + name]) for name in
                                  ('kernel.elf', 'init.elf', 'usb_host.elf', 'link.elf', 'wm.elf', 'a733_gmac.elf',
                                   'netstack.elf', 'netpolicy.elf', 'effector.elf', 'effector_gw.elf')},
                'config_sha256': {name: sha(value) for name, value in configs.items()},
                'slots': 'A on trial, one try' if args.trial else 'Confirmed A', 'storage': 'read-only Live boot volume in RAM',
                'native_result': 'not tested by packaging'}
    loader = 'EFI/BOOT/BOOTAA64.EFI'
    manifest['binary_sha256'][loader] = sha(payloads[loader])
    (args.output / 'manifest.json').write_text(json.dumps(manifest, indent=2) + '\n')
    print(json.dumps(manifest, indent=2))


if __name__ == '__main__':
    main()
