#!/usr/bin/env python3
"""Build the experimental A733 UEFI candidate without installing it (205-MOB-0023)."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import struct
import subprocess
import zlib
from display import prepare_display

EDK2 = 'b03a21a63e3bd001f52c527e5a57feddb53a690b'
PLATFORM = '408c9cb091d0aa991b78a20cc8162b4ace385a4d'
BASE = 0x41000000
SIZE = 4 * 1024 * 1024


def prepare_platform(platform):
    """Prepare RAM variables and MIND's framebuffer and halted USB handoff."""
    package_dir = platform / 'Platform/OrangePi/OrangePi4ProPkg'
    dsc = package_dir / 'OrangePi4Pro.dsc'
    fdf = package_dir / 'OrangePi4Pro.fdf'

    def replace_once(text, before, after):
        if text.count(before) != 1:
            raise ValueError('Pinned platform configuration changed: ' + before)
        return text.replace(before, after)

    text = dsc.read_text()
    text = replace_once(text, 'PcdEmuVariableNvModeEnable|FALSE',
                        'PcdEmuVariableNvModeEnable|TRUE')
    text = replace_once(text, '  # FALSE = real NV store on SPI-NOR via SunxiNorFvbDxe (boot-time persistence).',
                        '  # Development image: variables live in RAM and disappear on reset.')
    start = '  MdeModulePkg/Universal/Variable/RuntimeDxe/VariableRuntimeDxe.inf {'
    begin = text.index(start)
    end = text.index('\n  }', begin) + len('\n  }')
    block = text[begin:end]
    if 'NvVarStoreFormattedLib' not in block:
        raise ValueError('Expected the pinned SPI variable dependency')
    text = replace_once(text, block, start[:-2])
    volume = fdf.read_text()
    volume = replace_once(volume,
                          '  0x00302000|0x00040000               # NV_FTW_SPARE (== PcdFlashNvStorageFtwSpareSize)\n',
                          '  0x00302000|0x00040000               # NV_FTW_SPARE (== PcdFlashNvStorageFtwSpareSize)\n'
                          '\n  0x00342000|0x000BE000               # Pad the complete declared 4 MiB volume.\n')
    for module in ('Platform/OrangePi/OrangePi4ProPkg/Drivers/SunxiNorFvbDxe/SunxiNorFvbDxe.inf',
                   'MdeModulePkg/Universal/FaultTolerantWriteDxe/FaultTolerantWriteDxe.inf',
                   'Platform/OrangePi/OrangePi4ProPkg/Drivers/OrangePiLogoDxe/OrangePiLogoDxe.inf'):
        text = replace_once(text, '  ' + module + '\n', '')
        volume = replace_once(volume, '  INF  ' + module + '\n', '')
    hdmi = package_dir / 'Drivers/SunxiHdmiDxe/SunxiHdmiDxe.c'
    display = replace_once(hdmi.read_text(),
                           '  MmioAnd32 (DE_VCH0 + 0x00, ~(UINT32)BIT0);       // layer off: no more framebuffer reads\n'
                           '  MmioWrite32 (DE_BLD + 0x00, 0x00000000);          // blender pipes off\n',
                           '  // MIND uses the reserved GOP framebuffer after ExitBootServices.\n'
                           '  (VOID)Event;\n  (VOID)Context;\n')
    dsc.write_text(text)
    fdf.write_text(volume)
    hdmi.write_text(display)
    usb = package_dir / 'Drivers/SunxiUsbDxe/SunxiUsbDxe.c'
    source = usb.read_text()
    source = replace_once(source, '#include <Library/UefiBootServicesTableLib.h>',
                          '#include <Library/UefiBootServicesTableLib.h>\n'
                          '#include <Library/UefiRuntimeServicesTableLib.h>\n#include <Library/BaseLib.h>\n#include <Library/PrintLib.h>')
    source = replace_once(source, 'STATIC EFI_EVENT  mUsbExitBsEvent;',
                          Path(__file__).with_name('usb_handoff.h').read_text() + '\nSTATIC EFI_EVENT  mUsbExitBsEvent;')
    marker = '  // combo-phy0 (USB 3): hold PHY/PIPE/DP links in reset, stop the PLL clock,\n'
    source = replace_once(source, marker,
                          '  // Retain USB clocks and PHYs only after all three hosts and both companions stop DMA.\n'
                          '  if (MindDwc3Handoff () && MindEhciHandoff (0x04101000) && MindEhciHandoff (0x04200000)) {\n'
                          '    return;\n'
                          '  }\n' + marker)
    source = replace_once(source,
                          '  MmioWrite32 (A733_CCU_BASE + CCU_USB_CLK_REG,        0x00000000);\n}\n',
                          '  MmioWrite32 (A733_CCU_BASE + CCU_USB_CLK_REG,        0x00000000);\n'
                          '  // A failed halt must not hand MIND a gated controller or live firmware DMA.\n'
                          '  DEBUG ((DEBUG_ERROR, "MIND: USB HANDOFF REFUSED; RESET TO THE CONSUMED TRIAL FALLBACK\\n"));\n'
                          '  {\n'
                          '    CHAR16 Text[192];\n'
                          '    UnicodeSPrint (Text, sizeof (Text), L\"\\r\\nMIND USB HANDOFF REFUSED: BASE=%08x STAGE=%u\\r\\nReturning to Ubuntu in 30 seconds.\\r\\n\", (UINT32)mMindUsbBase, mMindUsbStage);\n'
                          '    gST->ConOut->OutputString (gST->ConOut, Text);\n'
                          '    MicroSecondDelay (30000000);\n'
                          '  }\n'
                          '  gRT->ResetSystem (EfiResetCold, EFI_DEVICE_ERROR, 0, NULL);\n'
                          '  CpuDeadLoop ();\n}\n')
    usb.write_text(source)
    usb_inf = usb.with_suffix('.inf')
    usb_inf.write_text(replace_once(usb_inf.read_text(), '  UefiBootServicesTableLib\n',
                                   '  UefiBootServicesTableLib\n  UefiRuntimeServicesTableLib\n  BaseLib\n  PrintLib\n'))
    prepare_display(platform)


def package(fd, timestamp):
    """Check the platform entry and wrap it for the vendor ARM uImage boot command."""
    if len(fd) != SIZE:
        raise ValueError(f'Expected a {SIZE}-byte firmware volume, got {len(fd)}')
    # The full UART 'E' prologue distinguishes entry from later UART checkpoints.
    signature = struct.pack('<5I', 0xd2804a0a, 0xd370bd4a, 0xd28008ab, 0xb900014b, 0xd5033f9f)
    entry = fd.find(signature, 0x40000)
    if entry < 0 or entry % 4 or fd.find(signature, entry + 1) >= 0:
        raise ValueError('The pinned platform entry signature is absent, unaligned or ambiguous')
    if struct.unpack_from('<I', fd, 4)[0] != 0x14000000:
        raise ValueError('Expected the unpatched entry branch from a fresh build')
    fd = bytearray(fd)
    struct.pack_into('<I', fd, 4, 0x14000000 | ((entry - 4) // 4))
    # The BSP bootm entry requires ARM in the container; its payload remains AArch64.
    header = struct.pack('>7I4B32s', 0x27051956, 0, timestamp, len(fd), BASE, BASE,
                         zlib.crc32(fd), 5, 2, 2, 0, b'MIND A733 UEFI candidate')
    header = bytearray(header)
    struct.pack_into('>I', header, 4, zlib.crc32(header))
    return bytes(fd), bytes(header) + fd, entry


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--work', type=Path, required=True, help='New, empty build directory')
    parser.add_argument('--jobs', type=int, default=2)
    args = parser.parse_args()
    if not 1 <= args.jobs <= 16:
        parser.error('--jobs must be between 1 and 16')
    missing = [x for x in ('git', 'make', 'gcc', 'g++', 'aarch64-linux-gnu-gcc',
                          'aarch64-linux-gnu-gcc-ar', 'aarch64-linux-gnu-objcopy') if not shutil.which(x)]
    if missing:
        parser.error('Missing build tools: ' + ', '.join(missing))
    work = args.work.resolve()
    work.mkdir(parents=True, exist_ok=False)
    log = work / 'build.log'
    env = dict(os.environ, LC_ALL='C', TZ='UTC', GCC_AARCH64_PREFIX='aarch64-linux-gnu-')

    def run(command, cwd=work, timeout=1800):
        print('Running: ' + ' '.join(map(str, command)), flush=True)
        with log.open('ab') as output:
            subprocess.run(command, cwd=cwd, env=env, stdout=output,
                           stderr=subprocess.STDOUT, timeout=timeout, check=True)

    def checkout(name, url, commit):
        directory = work / name
        directory.mkdir()
        run(['git', 'init', '-q'], directory)
        run(['git', 'remote', 'add', 'origin', url], directory)
        run(['git', 'fetch', '--depth=1', 'origin', commit], directory)
        run(['git', 'checkout', '--detach', '-q', 'FETCH_HEAD'], directory)
        actual = subprocess.check_output(['git', 'rev-parse', 'HEAD'], cwd=directory, text=True).strip()
        if actual != commit:
            raise RuntimeError(f'{name}: source revision differs from the pin')
        return directory

    try:
        edk2 = checkout('edk2', 'https://github.com/tianocore/edk2.git', EDK2)
        platform = checkout('edk2-a733', 'https://github.com/by-ai-for-ai/edk2-a733.git', PLATFORM)
        # Nested upstream test/fuzz repositories are not EDK2 build dependencies.
        run(['git', 'submodule', 'update', '--init', '--depth=1', '--jobs', str(args.jobs)], edk2)
        for parent, child in (('Platform', 'OrangePi'), ('Silicon', 'Allwinner')):
            (edk2 / parent).mkdir(exist_ok=True)
            (edk2 / parent / child).symlink_to(platform / parent / child, target_is_directory=True)
        patches = sorted((platform / 'patches').glob('*.patch'))
        if len(patches) != 2:
            raise RuntimeError('The pinned overlay must contain exactly two EDK2 patches')
        for patch in patches:
            run(['git', 'apply', '--check', str(patch)], edk2)
            run(['git', 'apply', str(patch)], edk2)
        prepare_platform(platform)
        epoch = int(subprocess.check_output(['git', 'show', '-s', '--format=%ct', 'HEAD'], cwd=platform))
        env['SOURCE_DATE_EPOCH'] = str(epoch)
        run(['make', '-C', 'BaseTools', '-j', str(args.jobs)], edk2)
        command = ('source edksetup.sh BaseTools || exit $?; '
                   'build -p Platform/OrangePi/OrangePi4ProPkg/OrangePi4Pro.dsc '
                   '-a AARCH64 -t GCC -b DEBUG -n ' + str(args.jobs) + '; exit $?')
        run(['bash', '-c', command], edk2)
        source = edk2 / 'Build/OrangePi4Pro/DEBUG_GCC/FV/ORANGEPI4PRO_EFI.fd'
        fd, image, entry = package(source.read_bytes(), epoch)
        out = work / 'artifacts'
        out.mkdir()
        (out / 'ORANGEPI4PRO_EFI.fd').write_bytes(fd)
        (out / 'ORANGEPI4PRO_EFI.uimg').write_bytes(image)
        shutil.copyfile(platform / 'LICENSE', out / 'LICENSE-platform.txt')
        shutil.copyfile(edk2 / 'License.txt', out / 'LICENSE-edk2.txt')
        (out / 'platform-development.patch').write_bytes(
            subprocess.check_output(['git', 'diff', '--', 'Platform'], cwd=platform))
        manifest = dict(status='experimental; not boot-tested with MIND', edk2=EDK2,
                        platform=PLATFORM, entry_offset=entry, load_address=BASE,
                        variable_storage='RAM only; no SPI FVB/FTW driver',
                        artwork='Upstream bitmap logo driver omitted',
                        display_handoff='Reserved GOP scanout retained after ExitBootServices',
                        usb_handoff='DWC3 and both EHCI/OHCI clocks and PHY retained after bounded DMA halt; failure resets before MIND',
                        builder_sha256=hashlib.sha256(Path(__file__).read_bytes()).hexdigest(),
                        local_helpers={name: hashlib.sha256(Path(__file__).with_name(name).read_bytes()).hexdigest()
                                       for name in ('usb_handoff.h', 'display.py', 'display_mode.h')},
                        source_date_epoch=epoch, host=dict(zip(('system', 'node', 'release', 'version', 'machine'), os.uname())),
                        compiler=subprocess.check_output(['aarch64-linux-gnu-gcc', '--version'], text=True).splitlines()[0],
                        patches={p.name: hashlib.sha256(p.read_bytes()).hexdigest() for p in patches},
                        artifacts={p.name: hashlib.sha256(p.read_bytes()).hexdigest() for p in out.iterdir()})
        (out / 'manifest.json').write_text(json.dumps(manifest, indent=2) + '\n')
        print(f'Candidate built in {out}; no card, SPI or boot settings were changed', flush=True)
    except Exception:
        print(f'Build failed; diagnostic log: {log}', flush=True)
        print(log.read_text(errors='replace')[-6000:] if log.exists() else '', flush=True)
        raise


if __name__ == '__main__':
    main()
