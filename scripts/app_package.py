#!/usr/bin/env python3
"""Builds, signs and checks a signed application package (750-UPD-0019, 264-UPD-0058).

A package is a directory: the application's files, MANIFEST (format 2: `MIND-APP-MANIFEST 2`, checked by the device's
`apppkg`, with format 1 refused explicitly per MC-12.4) and MANIFEST.SIG, an Ed25519 signature over
"MIND application package 2\\0" and MANIFEST's bytes, so it never passes as a boot manifest's or a channel's. The key's
role is "application": it signs nothing else. Optional `helper <path>` lines after `file` lines name the package's own
helper programs that 264-KRN-0358 may start; they describe and grant nothing (MC-3.11).

Usage: app_package.py build DIR NAME VERSION ARCH SYSTEM [--helper PATH ...]
                                                           write DIR/MANIFEST and DIR/MANIFEST.SIG for DIR's other files,
                                                           signed with the key in $MIND_APP_KEY, or with the test key
       app_package.py check DIR PUBLIC_HEX [ARCH SYSTEM]   check a package as the device does
       app_package.py --public [KEY]                       print the public key (hex) of KEY or of the test key
The test key is public: it is derived from a fixed text, so anyone can sign with it. It is never on a device's list of
trusted application keys; a package signed with it is checked for accidental change, not for an attacker. A real key
is a file outside the repository holding the 32-byte seed in hex.
"""
import hashlib
import os
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from sign_manifest import public_key, requests, sign, verify  # noqa: E402

FORMAT_LINE = "MIND-APP-MANIFEST 2"
OBSOLETE_FORMAT_V1 = "MIND-APP-MANIFEST 1"
PREFIX = b"MIND application package 2\0"
TEST_SEED = hashlib.sha256(b"MIND Core test application key: public, never for a real package").digest()
MANIFEST_MAX, FILES_MAX, HELPERS_MAX, NAME_MAX, PATH_MAX = 512 * 1024, 4096, 64, 32, 128
ARCHES = ("x86_64", "aarch64")
NAME = re.compile(r"[a-z0-9][a-z0-9-]{0,31}")
PATH = re.compile(r"[a-z0-9._/-]{1,128}")
DECIMAL = re.compile(r"0|[1-9][0-9]{0,19}")


def signing_seed():
    """The seed of $MIND_APP_KEY (a file of 64 hex digits), or the test seed."""
    path = os.environ.get("MIND_APP_KEY")
    if not path:
        return TEST_SEED
    seed = bytes.fromhex(Path(path).read_text().strip())
    if len(seed) != 32:
        raise ValueError(f"{path}: a key is 32 bytes in hex")
    return seed


def path_ok(path):
    return PATH.fullmatch(path) is not None and all(part not in ("", ".", "..") for part in path.split("/"))


def _file_digest_and_requests(file_path):
    """Streams SHA-256 and file size without holding large files whole in RAM; inspects ELF requests from header/sections."""
    size = file_path.stat().st_size
    digest = hashlib.sha256()
    head = bytearray()
    with file_path.open("rb") as handle:
        while chunk := handle.read(65536):
            digest.update(chunk)
            if len(head) < 4096:
                head.extend(chunk[:4096 - len(head)])
    if head[:4] == b"\x7fELF":
        flags, memory = requests(file_path.read_bytes())
    else:
        flags, memory = 0, 0
    return size, digest.hexdigest(), flags, memory


def manifest(directory, name, version, arch, system, public, helpers=()):
    """MANIFEST's bytes for every file under `directory` but MANIFEST and MANIFEST.SIG, sorted by path, plus sorted helpers."""
    directory = Path(directory)
    if not NAME.fullmatch(name) or not 1 <= version < 2 ** 64 or arch not in ARCHES or not 0 <= system < 2 ** 64:
        raise ValueError("a name of a-z, 0-9 and '-', a version of 1 or more, x86_64 or aarch64, a system of 0 or more")
    lines = [FORMAT_LINE, f"key {hashlib.sha256(public).hexdigest()[:16]}", f"name {name}", f"version {version}", f"arch {arch}", f"system {system}"]
    paths = sorted(p.relative_to(directory).as_posix() for p in directory.rglob("*") if p.is_file() and p.name not in ("MANIFEST", "MANIFEST.SIG"))
    if not paths or len(paths) > FILES_MAX:
        raise ValueError(f"1 to {FILES_MAX} files")
    path_set = set(paths)
    for path in paths:
        if not path_ok(path):
            raise ValueError(f"{path}: a path of a-z, 0-9, '.', '_', '-' and '/', at most {PATH_MAX} bytes")
        size, digest_hex, flags, memory = _file_digest_and_requests(directory / path)
        lines.append(f"file {path} {size} {digest_hex} {flags:08x} {memory}")
    helper_list = sorted(helpers)
    if len(helper_list) > HELPERS_MAX or len(set(helper_list)) != len(helper_list):
        raise ValueError(f"at most {HELPERS_MAX} distinct helpers")
    for hpath in helper_list:
        if not path_ok(hpath) or hpath not in path_set:
            raise ValueError(f"helper {hpath}: must name a file in the package")
        lines.append(f"helper {hpath}")
    text = ("\n".join(lines) + "\n").encode()
    if len(text) > MANIFEST_MAX:
        raise ValueError(f"MANIFEST over {MANIFEST_MAX} bytes")
    return text


def build(directory, name, version, arch, system, seed=None, helpers=()):
    """Writes the package's MANIFEST and MANIFEST.SIG; returns the manifest."""
    directory, seed = Path(directory), seed or signing_seed()
    text = manifest(directory, name, version, arch, system, public_key(seed), helpers=helpers)
    (directory / "MANIFEST").write_bytes(text)
    (directory / "MANIFEST.SIG").write_bytes(sign(seed, PREFIX + text))
    return text


def check(directory, public, arch=None, system=None):
    """What is wrong with a package, as the device would say, or None."""
    directory = Path(directory)
    try:
        text, signature = (directory / "MANIFEST").read_bytes(), (directory / "MANIFEST.SIG").read_bytes()
    except OSError as error:
        return f"UNREADABLE: {error}"
    if len(text) > MANIFEST_MAX:
        return "TOO LARGE"
    lines = text.decode("ascii", "replace").split("\n")
    if lines[-1] != "" or any(not line or any(not 0x20 <= ord(c) < 0x7F for c in line) for line in lines[:-1]):
        return "MALFORMED: not lines of printable ASCII, each ended by LF"
    lines = lines[:-1]
    if lines and lines[0] == OBSOLETE_FORMAT_V1:
        return "UNSUPPORTED VERSION: MIND-APP-MANIFEST 1 (MIND-APP-MANIFEST 2 is required, MC-12.4)"
    header = [FORMAT_LINE, "key ", "name ", "version ", "arch ", "system "]
    if len(lines) < 7 or lines[0] != FORMAT_LINE or any(not lines[i].startswith(header[i]) for i in range(1, 6)):
        return "MALFORMED: the header"
    key, name, version, built_for, needs = (lines[i].split(" ", 1)[1] for i in range(1, 6))
    if key != hashlib.sha256(public).hexdigest()[:16]:
        return "UNTRUSTED: another key"
    if not verify(public, PREFIX + text, signature):
        return "SIGNATURE"
    if not NAME.fullmatch(name) or not DECIMAL.fullmatch(version) or version == "0" or built_for not in ARCHES or not DECIMAL.fullmatch(needs):
        return "MALFORMED: a header field"
    body = lines[6:]
    file_lines = []
    helper_lines = []
    in_helpers = False
    for line in body:
        if not in_helpers and file_lines and line.startswith("helper "):
            in_helpers = True
        if not in_helpers:
            file_lines.append(line)
        else:
            helper_lines.append(line)
    if not file_lines:
        return "MALFORMED: no file lines"
    if len(file_lines) > FILES_MAX or len(helper_lines) > HELPERS_MAX:
        return "TOO LARGE"
    previous = None
    file_paths = set()
    for line in file_lines:
        words = line.split(" ")
        if len(words) != 6 or words[0] != "file" or not path_ok(words[1]) or not DECIMAL.fullmatch(words[2]) or not re.fullmatch(r"[0-9a-f]{64}", words[3]) \
                or not re.fullmatch(r"[0-9a-f]{8}", words[4]) or not DECIMAL.fullmatch(words[5]) or (previous is not None and previous >= words[1]):
            return f"MALFORMED: {line[:60]}"
        previous = words[1]
        file_paths.add(words[1])
        try:
            size, digest_hex, _, _ = _file_digest_and_requests(directory / words[1])
        except OSError:
            return f"MISSING: {words[1]}"
        if size != int(words[2]) or digest_hex != words[3]:
            return f"CHANGED: {words[1]}"
    prev_helper = None
    for line in helper_lines:
        words = line.split(" ")
        if len(words) != 2 or words[0] != "helper" or not path_ok(words[1]) or (prev_helper is not None and prev_helper >= words[1]):
            return f"MALFORMED: {line[:60]}"
        prev_helper = words[1]
        if words[1] not in file_paths:
            return f"MISSING HELPER: {words[1]}"
    if arch is not None and built_for != arch:
        return "ANOTHER ARCHITECTURE"
    if system is not None and int(needs) > system:
        return "NEEDS A NEWER RELEASE"
    return None


def main(argv):
    if argv[:1] == ["--public"]:
        seed = bytes.fromhex(Path(argv[1]).read_text().strip()) if len(argv) > 1 else TEST_SEED
        print(public_key(seed).hex())
    elif argv[:1] == ["build"] and len(argv) >= 6:
        rest = argv[6:]
        helpers = []
        i = 0
        while i < len(rest):
            if rest[i] == "--helper" and i + 1 < len(rest):
                helpers.append(rest[i + 1])
                i += 2
            else:
                print(__doc__)
                return 2
        seed = signing_seed()
        text = build(argv[1], argv[2], int(argv[3]), argv[4], int(argv[5]), seed, helpers=helpers)
        files, key = text.count(b"\nfile "), hashlib.sha256(public_key(seed)).hexdigest()[:16]
        hcount = text.count(b"\nhelper ")
        htext = f", {hcount} HELPERS" if hcount else ""
        print(f"SIGNED {argv[1]}/MANIFEST: {argv[2]} {argv[3]} {argv[4]}, {files} FILES{htext}, KEY {key}" + (" (THE TEST KEY)" if seed == TEST_SEED else ""))
    elif argv[:1] == ["check"] and len(argv) in (3, 5):
        reason = check(argv[1], bytes.fromhex(argv[2]), *((argv[3], int(argv[4])) if len(argv) == 5 else ()))
        print(reason or "VERIFIED")
        return 1 if reason else 0
    else:
        print(__doc__)
        return 2
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
