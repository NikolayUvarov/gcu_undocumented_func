"""Private POCO build directories and test keys (100005-KRN-0427)."""
import os
from pathlib import Path
import sys

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "scripts"))
import sign_manifest as sm  # noqa: E402

OUT = ROOT / "code_handoff/poco-bench"
MARKER = ".poco-bench"
KEYS = ("MIND_BOOT_SIGNING_KEY", "MIND_ROOT_KEYS", "MIND_KEYS", "MIND_RELEASE_KEY",
        "MIND_TIMESTAMP_KEY", "MIND_RECOVERY_KEY", "MIND_SECURE_BOOT_KEYS")


def test_keys_only():
    if any(name in os.environ for name in KEYS):
        raise ValueError("private POCO bench requires the built-in test keys only")


def create(directory):
    directory.mkdir(mode=0o700, parents=True, exist_ok=False)
    (directory / MARKER).write_bytes(b"private POCO bench\n")


def require_private(directory):
    marker = directory / MARKER
    if marker.is_symlink() or not marker.is_file() or marker.read_bytes() != b"private POCO bench\n":
        raise ValueError("expected a private --poco-bench build")


def build(action):
    test_keys_only()
    if not any(name.startswith("MIND_POCO_") for name in os.environ):
        raise ValueError("--poco-bench needs private MIND_POCO_* build options")
    if action == "prepare":
        create(OUT)
    elif action == "seal":
        require_private(OUT)
        sm._sign_volume(OUT, sm.TEST_SEED)
    else:
        raise ValueError("expected prepare or seal")


if __name__ == "__main__":
    try:
        build(sys.argv[1])
    except (ValueError, OSError) as error:
        sys.exit(str(error))
