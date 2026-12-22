"""Package two private --poco-bench builds for this phone with the public test keys, offline."""
import argparse
import hashlib
from pathlib import Path
import shutil
import sys

import bench
import ramvol

sys.path.insert(0, str(ramvol.ROOT / "scripts"))
import make_usb_image as usb
import release
import sign_manifest


def configure_card(initial, *, allow_install=False, allow_reboot=False):
    """The card owner grants standalone restart independently of installation."""
    policy = "data/effector/policy"
    if allow_install:
        initial["data/mode.conf"] = b"maintenance\nremote-update\n"
        initial[policy] = b"effector-policy 1\nagent on\nlog ring\nupdate apply\nmax-bytes 67108864\n"
    if allow_reboot:
        initial[policy] += b"reboot on\n"


def build(out, endpoint, base, candidate, *, allow_install=False, allow_reboot=False):
    sign_manifest.require_release()
    bench.test_keys_only()
    for source in (base, candidate):
        bench.require_private(source)
        reason = sign_manifest.verify_volume(source, sign_manifest.public_key(sign_manifest.TEST_SEED))
        if reason:
            raise ValueError(reason)
        manifest = (source / "MANIFEST").read_bytes()
        signed = [name for name, _, _ in release.manifest_files(manifest)]
        if signed != sign_manifest.shipped(source):
            raise ValueError("private build has unsigned or missing payloads")
        if "init.elf" not in signed or b"usb-net" not in (source / "init.elf").read_bytes():
            raise ValueError("expected the private USB network profile")
    bench.create(out)
    server = out / "releases"
    bench.create(server)
    for version, source in [(1, base), (2, candidate)]:
        dest = out / f"v{version}"
        bench.create(dest)
        # Only the private builds verified above can reach the test signer.
        for path, data in usb._read_payloads(source, "aarch64").items():
            f = dest / path
            f.parent.mkdir(parents=True, exist_ok=True)
            f.write_bytes(data)
        original = (dest / "MANIFEST").read_text().splitlines()
        inputs = tuple(next(line.split(" ", 1)[1] for line in original if line.startswith(k + " "))
                       for k in ("commit", "toolchain", "inputs"))
        if any("CHANGES" in item for item in inputs):
            raise ValueError("use a clean build")
        sign_manifest._sign_volume(dest, sign_manifest.TEST_SEED, inputs, version)
        stage = out / f"stage{version}"
        bench.create(stage)
        release._stage(version, stage, {"aarch64": dest})
        release._publish(stage, server)
        problem = release.check(server)
        if problem:
            raise ValueError(problem)
        if version == 1:
            initial = usb.slots(usb._read_payloads(dest, "aarch64"), "aarch64",
                                (server / "channels/stable").read_bytes(), (server / "keys/current").read_bytes())
    bundle = out / "release2.zip"
    release._bundle(server, bundle, arches=["aarch64"])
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
    configure_card(initial, allow_install=allow_install, allow_reboot=allow_reboot)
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
    parser.add_argument("--allow-reboot", action="store_true", help="allow a standalone Effector reboot on this test card")
    args = parser.parse_args()
    build(args.out, args.endpoint, args.base, args.candidate, allow_install=args.allow_install,
          allow_reboot=args.allow_reboot)
