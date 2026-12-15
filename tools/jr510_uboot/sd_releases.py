"""Build a dedicated POCO SD test image, two signed releases and a metadata-only Live catalog."""
import argparse
import hashlib
from pathlib import Path
import shutil
import sys

import ramvol

sys.path.insert(0, str(ramvol.ROOT / "scripts"))
import make_usb_image as usb
import release
import sign_manifest


def build(out, endpoint, base, candidate, *, allow_install=False):
    out.mkdir(mode=0o700, parents=True, exist_ok=False)
    server = out / "releases"
    for version, source in [(1, base), (2, candidate)]:
        dest = out / f"v{version}"
        # Select only the build's distributable payloads before signing.
        for path, data in usb.read_payloads(source, "aarch64").items():
            f = dest / path
            f.parent.mkdir(parents=True, exist_ok=True)
            f.write_bytes(data)
        if b"usb-net" not in (dest / "init.elf").read_bytes():
            raise ValueError("build both volumes with MIND_POCO_USB_NET=1")
        original = (dest / "MANIFEST").read_text().splitlines()
        inputs = tuple(next(line.split(" ", 1)[1] for line in original if line.startswith(k + " "))
                       for k in ("commit", "toolchain", "inputs"))
        if any("CHANGES" in item for item in inputs):
            raise ValueError("use a clean build")
        sign_manifest.sign_volume(dest, inputs=inputs, version=version)
        stage = release.stage(version, out / f"stage{version}", {"aarch64": dest})
        release.publish(stage, server)
        problem = release.check(server)
        if problem:
            raise ValueError(problem)
        if version == 1:
            initial = usb.slots(usb.read_payloads(dest, "aarch64"), "aarch64",
                                (server / "channels/stable").read_bytes(), (server / "keys/current").read_bytes())
    bundle = out / "release2.zip"
    release.bundle(server, bundle, arches=["aarch64"])
    for name in ("keys/current", "timestamps/stable", "channels/stable"):
        path = out / "catalog" / name
        path.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(server / name, path)
        initial["data/catalog/" + name] = path.read_bytes()
    profile = {name: initial["MIND/A/" + name] for name in ramvol.LIVE_SERVICES}
    ramvol.live_effector(profile, endpoint, out)
    for name in profile.keys() - ramvol.LIVE_SERVICES:
        initial[name] = profile[name]
    conf = "data/effector/effector.conf"
    initial[conf] = initial[conf].replace(b"hostname mind-poco-c40-live\n", b"hostname mind-poco-c40-sd\n")
    if allow_install:
        initial["data/mode.conf"] = b"maintenance\nremote-update\n"
        initial["data/effector/policy"] = b"effector-policy 1\nagent on\nlog ring\nupdate apply\nmax-bytes 67108864\n"
    initial["link.conf"] = b"mmc-write\n"
    initial["update.txt"] = ramvol.CHECK_SOURCE
    initial["autorun.msh"] = ramvol.autorun(20)
    (out / "root.efi").write_bytes(initial["EFI/BOOT/BOOTAA64.EFI"])
    digest = usb.pack(initial, out / "card.img", usb.find_qemu_img(None), "aarch64")
    print("card", digest.hexdigest())
    print("bundle", bundle.stat().st_size, hashlib.sha256(bundle.read_bytes()).hexdigest())


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("out", type=Path)
    parser.add_argument("endpoint", type=Path)
    parser.add_argument("base", type=Path)
    parser.add_argument("candidate", type=Path)
    parser.add_argument("--allow-install", action="store_true", help="set owner remote-update and update apply on this test card")
    args = parser.parse_args()
    build(args.out, args.endpoint, args.base, args.candidate, allow_install=args.allow_install)
