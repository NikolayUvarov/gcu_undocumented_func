#!/usr/bin/env python3
"""Packages Ladybird (`ladybird.elf` + `requestserver.elf` + `webcontent.elf` + `imagedecoder.elf`)
as a signed `MIND-APP-MANIFEST 2` Effector `.zip` bundle (`264-LBD-0003`, `264-UPD-0058`).

Verifies `MANIFEST` and `MANIFEST.SIG` with `scripts/app_package.py` (`helper imagedecoder.elf`,
`helper requestserver.elf`, `helper webcontent.elf`) and writes a `mind-package-1` `.zip` archive
ready for streamed `effector_gw` installation onto `apps:ladybird/` and clean deinstallation.
"""
import argparse
import hashlib
import json
import sys
import zipfile
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(REPO_ROOT / "scripts"))
import app_package  # noqa: E402
import sign_manifest  # noqa: E402

REQUIRED_BINARIES = (
    "ladybird.elf",
    "requestserver.elf",
    "webcontent.elf",
    "imagedecoder.elf",
)
PACKAGE_HELPERS = (
    "imagedecoder.elf",
    "requestserver.elf",
    "webcontent.elf",
)


def beat_arch_for(arch: str) -> str:
    if arch == "x86_64":
        return "x64"
    if arch == "aarch64":
        return "arm64"
    raise ValueError(f"unsupported arch: {arch}")


def build_bundle(
    stage_dir: Path,
    out_zip: Path,
    arch: str,
    version: int = 1,
    system: int = 0,
    compress: bool = True,
) -> dict:
    stage_dir = stage_dir.resolve()
    for req in REQUIRED_BINARIES:
        p = stage_dir / req
        if not p.is_file():
            raise FileNotFoundError(f"missing required package binary: {p}")

    # Remove stale MANIFEST/MANIFEST.SIG before rebuilding.
    for meta in ("MANIFEST", "MANIFEST.SIG"):
        mp = stage_dir / meta
        if mp.exists():
            mp.unlink()

    seed = app_package.signing_seed()
    public = sign_manifest.public_key(seed)
    manifest_bytes = app_package.build(
        stage_dir,
        "ladybird",
        version,
        arch,
        system,
        seed=seed,
        helpers=PACKAGE_HELPERS,
    )
    reason = app_package.check(stage_dir, public, arch, system)
    if reason is not None:
        raise RuntimeError(f"app_package.check failed on {stage_dir}: {reason}")

    manifest_text = manifest_bytes.decode("ascii")
    for h in PACKAGE_HELPERS:
        if f"\nhelper {h}\n" not in manifest_text:
            raise RuntimeError(f"missing helper line `helper {h}` in MANIFEST")

    beat_arch = beat_arch_for(arch)
    pkg_rel = f"mindcore/{arch}"
    entry = {"when": {"os": "mindcore", "arch": beat_arch}, "package": pkg_rel}
    manifest_json = json.dumps(
        {
            "manifest_version": 1,
            "package": {"name": "ladybird", "version": str(version)},
            "entrypoints": {"install": [entry], "deinstall": [entry]},
        },
        indent=2,
    ).encode("utf-8")

    out_zip.parent.mkdir(parents=True, exist_ok=True)
    mode = zipfile.ZIP_DEFLATED if compress else zipfile.ZIP_STORED
    files = sorted(p for p in stage_dir.rglob("*") if p.is_file())
    with zipfile.ZipFile(out_zip, "w", compression=mode) as zf:
        zf.writestr("manifest.json", manifest_json)
        for file_path in files:
            rel = file_path.relative_to(stage_dir).as_posix()
            zf.write(file_path, arcname=f"{pkg_rel}/{rel}")

    sha = hashlib.sha256()
    with out_zip.open("rb") as fh:
        while chunk := fh.read(65536):
            sha.update(chunk)

    return {
        "zip_path": str(out_zip),
        "zip_bytes": out_zip.stat().st_size,
        "zip_sha256": sha.hexdigest(),
        "public_key_hex": public.hex(),
        "arch": arch,
        "version": version,
        "files": len(files) - 2,
        "helpers": list(PACKAGE_HELPERS),
    }


def main(argv=None) -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--arch", required=True, choices=("x86_64", "aarch64"))
    ap.add_argument("--stage-dir", required=True, type=Path)
    ap.add_argument("-o", "--output", required=True, type=Path)
    ap.add_argument("--version", type=int, default=1)
    ap.add_argument("--system", type=int, default=0)
    ap.add_argument("--compress", action="store_true", default=True)
    ap.add_argument("--no-compress", dest="compress", action="store_false")
    args = ap.parse_args(argv)

    info = build_bundle(
        stage_dir=args.stage_dir,
        out_zip=args.output,
        arch=args.arch,
        version=args.version,
        system=args.system,
        compress=args.compress,
    )
    print(
        f"[ladybird-package:{info['arch']}] SIGNED MIND-APP-MANIFEST 2 -> {info['zip_path']} "
        f"({info['zip_bytes']} bytes, {info['files']} files, helpers={','.join(info['helpers'])}, "
        f"sha256={info['zip_sha256'][:16]}...)"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
