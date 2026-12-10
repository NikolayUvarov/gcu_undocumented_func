#!/usr/bin/env python3
"""The size of the suites' images with slots (scripts/boot_slots.py, 000-UPD-0056, 000-UPD-0057): an image holds its
files, and one with slots room for the updater to stage one more release, slot A's files again in the other slot and in
its blob store."""
import pathlib
import sys
import tempfile

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent.parent / "scripts"))
import boot_slots  # noqa: E402

MIB = 1 << 20


def tree(root, files):
    for name, size in files.items():
        (root / name).parent.mkdir(parents=True, exist_ok=True)
        with (root / name).open("wb") as f:
            f.truncate(size)
    return root


def test_without_slots():
    with tempfile.TemporaryDirectory() as temp:
        assert boot_slots.needed_megabytes(tree(pathlib.Path(temp), {"EFI/BOOT/BOOTX64.EFI": 100_000})) == 64
    with tempfile.TemporaryDirectory() as temp:
        # 70 MiB, a quarter more and 4 MiB: 91.5, rounded up to 128 (000-UPD-0056).
        assert boot_slots.needed_megabytes(tree(pathlib.Path(temp), {"big.bin": 70 * MIB})) == 128


def test_slot_a_alone_leaves_room_to_stage():
    with tempfile.TemporaryDirectory() as temp:
        # 40 MiB in slot A, 80 more to stage: 150 MiB with FAT's quarter and 4 MiB, rounded up to 192.
        root = tree(pathlib.Path(temp), {"MIND/A/kernel.elf": 30 * MIB, "MIND/A/shell.elf": 10 * MIB, "MIND/BOOT0": 512})
        assert boot_slots.needed_megabytes(root) == 192


def test_both_slots_leave_the_same_room():
    with tempfile.TemporaryDirectory() as temp:
        # 40 MiB in each slot and 80 to stage: 204 MiB, rounded up to 256.
        root = tree(pathlib.Path(temp), {"MIND/A/kernel.elf": 40 * MIB, "MIND/B/kernel.elf": 40 * MIB})
        assert boot_slots.needed_megabytes(root) == 256


if __name__ == "__main__":
    for name, test in list(globals().items()):
        if name.startswith("test_"):
            test()
            print(f"ok {name}")
    print("boot_slots_test: all passed")
