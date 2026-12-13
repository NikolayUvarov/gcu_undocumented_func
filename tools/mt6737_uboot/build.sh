#!/usr/bin/env bash
# Builds U-Boot for the X-Prime A15 Max (MT6737M) and the boot image that starts it from RAM (100005-MOB-0026).
# Usage: tools/mt6737_uboot/build.sh [--out <dir>] [--work <dir>] [--no-check]
#   --out <dir>   where u-boot.bin and uboot-a32to64.img go (default: dist/mt6737)
#   --work <dir>  where the U-Boot sources are fetched and built (default: ~/.cache/mind/mt6737-uboot)
#   --no-check    do not compare u-boot.bin's SHA-256 with the one recorded below (a new toolchain, a changed patch)
# The sources are fetched at the pinned commit, never stored in this repository: the port's tree, mind.patch on top,
# then the files under files/ (our board code, tree, configuration and environment).
set -euo pipefail

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO="$(cd "$HERE/../.." && pwd)"

# The port: alifilhan0's U-Boot for mt6735 (GPL-2.0+), branch mt6735-master, on v2025.07-rc2 (THIRD_PARTY.md).
UBOOT_URL="https://gitlab.com/alifilhan0/u-boot.git"
UBOOT_BRANCH="mt6735-master"
UBOOT_COMMIT="1144734c36e70b4c102317f6df4b7f514f8bbc1f"
DEFCONFIG="mt6735_xprime_a15max_defconfig"
# u-boot.bin from the pinned commit, mind.patch and files/, built with Ubuntu 24.04's gcc-aarch64-linux-gnu 13.3.0.
UBOOT_SHA256="259ac39d2418940f8e1bc68be4761dd18413a96d8ba3f8fe6319d02fb39fcfb4"
CROSS="${CROSS_COMPILE:-aarch64-linux-gnu-}"

OUT="$REPO/dist/mt6737"
WORK="${HOME}/.cache/mind/mt6737-uboot"
CHECK=1
while (($#)); do
    case "$1" in
        --out) OUT="$(realpath -m "${2:?--out <dir>}")"; shift 2 ;;
        --work) WORK="$(realpath -m "${2:?--work <dir>}")"; shift 2 ;;
        --no-check) CHECK=0; shift ;;
        *) echo "build.sh: unknown option $1 (the usage is at the top of the script)" >&2; exit 1 ;;
    esac
done

SRC="$WORK/src"
BUILD="$WORK/build"
mkdir -p "$WORK" "$OUT"

# Fetch the pinned commit into a clean tree; a tree at another commit or with other changes is made again.
if [[ ! -d $SRC/.git ]]; then
    git init -q "$SRC"
    git -C "$SRC" remote add origin "$UBOOT_URL"
fi
if ! git -C "$SRC" cat-file -e "$UBOOT_COMMIT^{commit}" 2>/dev/null; then
    echo ">>> Fetching $UBOOT_URL $UBOOT_BRANCH"
    git -C "$SRC" fetch -q --depth 1 origin "$UBOOT_COMMIT" 2>/dev/null ||
        git -C "$SRC" fetch -q origin "$UBOOT_BRANCH"
fi
git -C "$SRC" cat-file -e "$UBOOT_COMMIT^{commit}" || { echo "The pinned commit $UBOOT_COMMIT is not on $UBOOT_URL" >&2; exit 1; }
git -C "$SRC" checkout -q --force --detach "$UBOOT_COMMIT"
git -C "$SRC" clean -q -fdx
[[ "$(git -C "$SRC" rev-parse HEAD)" == "$UBOOT_COMMIT" ]] || { echo "The tree is not at $UBOOT_COMMIT" >&2; exit 1; }

echo ">>> Applying mind.patch and files/"
git -C "$SRC" apply --whitespace=nowarn "$HERE/mind.patch"
cp -r "$HERE/files/." "$SRC/"

echo ">>> Building $DEFCONFIG"
export SOURCE_DATE_EPOCH
SOURCE_DATE_EPOCH="$(git -C "$SRC" log -1 --format=%ct)"
rm -rf "$BUILD"
make -s -C "$SRC" O="$BUILD" CROSS_COMPILE="$CROSS" "$DEFCONFIG"
make -s -C "$SRC" O="$BUILD" CROSS_COMPILE="$CROSS" -j"$(nproc)" u-boot.bin

# The checks: linked where the stub puts it, the PRIOR_STAGE build, no environment on a disk, and the hash.
grep -q '^CONFIG_MT6735_PRIOR_STAGE=y' "$BUILD/.config"
grep -q '^CONFIG_TEXT_BASE=0x40200000' "$BUILD/.config"
grep -q '^CONFIG_ENV_IS_NOWHERE=y' "$BUILD/.config"
if grep '^CONFIG_ENV_IS_IN_MMC=y\|^CONFIG_CMD_SAVEENV=y\|^CONFIG_FAT_WRITE=y\|^CONFIG_WDT=y' "$BUILD/.config"; then
    echo "The configuration may write a disk or arm the watchdog: refused" >&2
    exit 1
fi
cp "$BUILD/u-boot.bin" "$OUT/u-boot.bin"
SUM="$(sha256sum "$OUT/u-boot.bin" | cut -d' ' -f1)"
echo ">>> u-boot.bin: $(stat -c %s "$OUT/u-boot.bin") bytes, SHA-256 $SUM"
if [[ $CHECK == 1 && $SUM != "$UBOOT_SHA256" ]]; then
    echo "u-boot.bin's SHA-256 is not the recorded $UBOOT_SHA256 (another toolchain? --no-check builds it anyway)" >&2
    exit 1
fi

echo ">>> The boot image: tools/mt6737_probe's A32 stub with U-Boot as its AArch64 payload"
python3 "$REPO/tools/mt6737_probe/build.py" --out "$OUT" --uboot "$OUT/u-boot.bin" > "$OUT/images.json"
python3 - "$OUT/images.json" <<'EOF'
import json, sys
m = json.load(open(sys.argv[1]))
for name, info in m["images"].items():
    print(f"    {name}: {info['size']} bytes, SHA-256 {info['sha256']}")
EOF
echo ">>> Run it (fastboot mode, RAM only): sudo fastboot boot $OUT/uboot-a32to64.img"
