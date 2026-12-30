#!/usr/bin/env python3
"""Fetch, verify (SHA-256), unpack, and patch the pinned upstream Ladybird snapshot for MIND Core (`264-LBD-0001`).

No upstream Ladybird C/C++/Rust source files are stored in the MIND Core git repository.
The pinned archive is cached outside the repository (default `~/.cache/mind-ladybird`, override with
`MIND_LADYBIRD_CACHE`) and unpacked into gitignored `ports/target/ladybird-src/`.
"""

from __future__ import annotations

import argparse
import hashlib
import os
import pathlib
import shutil
import subprocess
import sys
import tarfile
import urllib.request

UPSTREAM_REPO = "https://github.com/LadybirdBrowser/ladybird"
UPSTREAM_COMMIT = "f6c1af9e2bcf3bbc215c1cf9f3d61661f6b286ca"
UPSTREAM_ARCHIVE_NAME = f"ladybird-{UPSTREAM_COMMIT}.tar.gz"
UPSTREAM_URL = f"{UPSTREAM_REPO}/archive/{UPSTREAM_COMMIT}.tar.gz"
UPSTREAM_SHA256 = "6c9809766cb480cae4b72b5ac40ea17897ad3c1c86e3b995c5a774fa20cfcac4"


def sha256_file(path: pathlib.Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as handle:
        while True:
            chunk = handle.read(1024 * 1024)
            if not chunk:
                break
            digest.update(chunk)
    return digest.hexdigest()


def verify_archive(path: pathlib.Path) -> None:
    if not path.is_file():
        raise RuntimeError(f"archive does not exist: {path}")
    actual = sha256_file(path)
    if actual != UPSTREAM_SHA256:
        raise RuntimeError(
            f"SHA-256 mismatch for {path}: expected {UPSTREAM_SHA256}, got {actual}"
        )


def compute_patch_stamp(patch_dir: pathlib.Path) -> tuple[list[pathlib.Path], str]:
    patches = sorted(patch_dir.glob("*.patch")) if patch_dir.is_dir() else []
    digest = hashlib.sha256()
    digest.update(UPSTREAM_SHA256.encode("ascii"))
    for patch in patches:
        digest.update(b"\0")
        digest.update(patch.name.encode("utf-8"))
        digest.update(b"\0")
        digest.update(patch.read_bytes())
    return patches, digest.hexdigest()


def ensure_cached_archive(cache_dir: pathlib.Path) -> pathlib.Path:
    cache_dir.mkdir(parents=True, exist_ok=True)
    archive_path = cache_dir / UPSTREAM_ARCHIVE_NAME
    if archive_path.is_file():
        try:
            verify_archive(archive_path)
            return archive_path
        except RuntimeError:
            archive_path.unlink(missing_ok=True)

    # Check optional local read-only seed directories before hitting the network.
    seed_dirs = [
        pathlib.Path(os.environ["MIND_LADYBIRD_SEED_CACHE"])
        for _ in [0]
        if os.environ.get("MIND_LADYBIRD_SEED_CACHE")
    ]
    home = pathlib.Path.home()
    seed_dirs.append(home / ".cache" / "mind-ladybird")
    seed_dirs.append(home / "mind-wt" / "lbd-cache")

    for seed_dir in seed_dirs:
        candidate = seed_dir / UPSTREAM_ARCHIVE_NAME
        if candidate.is_file() and candidate.resolve() != archive_path.resolve():
            verify_archive(candidate)
            tmp_copy = archive_path.with_suffix(".tar.gz.tmp")
            shutil.copy2(candidate, tmp_copy)
            verify_archive(tmp_copy)
            tmp_copy.replace(archive_path)
            return archive_path

    tmp_download = archive_path.with_suffix(".tar.gz.part")
    tmp_download.unlink(missing_ok=True)
    print(f"[ladybird-fetch] downloading {UPSTREAM_URL}", file=sys.stderr)
    req = urllib.request.Request(
        UPSTREAM_URL,
        headers={"User-Agent": "mind-core-ladybird-port-fetch/1.0"},
    )
    with urllib.request.urlopen(req, timeout=180) as resp, tmp_download.open("wb") as out:
        shutil.copyfileobj(resp, out, length=1024 * 1024)
    try:
        verify_archive(tmp_download)
    except RuntimeError:
        tmp_download.unlink(missing_ok=True)
        raise
    tmp_download.replace(archive_path)
    return archive_path


def safe_extract_tarball(archive_path: pathlib.Path, out_dir: pathlib.Path) -> pathlib.Path:
    verify_archive(archive_path)
    expected_prefix = f"ladybird-{UPSTREAM_COMMIT}/"
    extracted_root = out_dir / f"ladybird-{UPSTREAM_COMMIT}"
    if extracted_root.exists():
        shutil.rmtree(extracted_root)
    out_dir.mkdir(parents=True, exist_ok=True)
    resolved_out = out_dir.resolve()

    with tarfile.open(archive_path, "r:gz") as tar:
        members = tar.getmembers()
        for member in members:
            name = member.name
            if not (name == f"ladybird-{UPSTREAM_COMMIT}" or name.startswith(expected_prefix)):
                raise RuntimeError(f"unexpected archive entry prefix in {archive_path}: {name}")
            target = (out_dir / name).resolve()
            if target != resolved_out and resolved_out not in target.parents:
                raise RuntimeError(f"unsafe path traversal in archive entry: {name}")
        if shutil.which("tar") is not None:
            subprocess.run(
                ["tar", "-xzf", str(archive_path), "-C", str(out_dir)],
                check=True,
            )
        elif sys.version_info >= (3, 12):
            tar.extractall(path=out_dir, filter="data")
        else:
            tar.extractall(path=out_dir)

    if not extracted_root.is_dir():
        raise RuntimeError(f"extraction did not produce {extracted_root}")
    return extracted_root


def apply_patches(src_root: pathlib.Path, patches: list[pathlib.Path]) -> None:
    for patch in patches:
        res = subprocess.run(
            ["patch", "-p1", "--forward", "--batch", "-d", str(src_root), "-i", str(patch)],
            capture_output=True,
            text=True,
        )
        if res.returncode != 0:
            raise RuntimeError(
                f"failed applying patch {patch.name}:\nstdout:\n{res.stdout}\nstderr:\n{res.stderr}"
            )


def main() -> int:
    port_dir = pathlib.Path(__file__).resolve().parent
    repo_root = port_dir.parent.parent
    default_cache = pathlib.Path(
        os.environ.get("MIND_LADYBIRD_CACHE", str(pathlib.Path.home() / ".cache" / "mind-ladybird"))
    )
    default_out = repo_root / "ports" / "target" / "ladybird-src"

    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--cache-dir", type=pathlib.Path, default=default_cache)
    parser.add_argument("--out-dir", type=pathlib.Path, default=default_out)
    parser.add_argument("--archive", type=pathlib.Path, default=None, help="Explicit archive path to unpack")
    parser.add_argument("--check-archive", type=pathlib.Path, default=None, help="Verify SHA-256 of an archive and exit")
    parser.add_argument("--verify-only", action="store_true", help="Ensure and verify cached archive without extracting")
    parser.add_argument("--print-src-dir", action="store_true", help="Print unpacked source directory path on stdout")
    args = parser.parse_args()

    try:
        if args.check_archive is not None:
            verify_archive(args.check_archive)
            return 0

        archive_path = args.archive if args.archive is not None else ensure_cached_archive(args.cache_dir)
        verify_archive(archive_path)
        if args.verify_only:
            return 0

        patch_dir = port_dir / "patches"
        patches, stamp = compute_patch_stamp(patch_dir)
        src_root = args.out_dir / f"ladybird-{UPSTREAM_COMMIT}"
        stamp_file = src_root / ".mind_patch_stamp"

        if not (src_root.is_dir() and stamp_file.is_file() and stamp_file.read_text().strip() == stamp):
            src_root = safe_extract_tarball(archive_path, args.out_dir)
            apply_patches(src_root, patches)
            stamp_file.write_text(stamp + "\n", encoding="utf-8")

        if args.print_src_dir:
            print(src_root)
        return 0
    except RuntimeError as exc:
        print(f"ladybird fetch error: {exc}", file=sys.stderr)
        return 1


if __name__ == "__main__":
    sys.exit(main())
