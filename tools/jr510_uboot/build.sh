#!/usr/bin/env bash
# Builds U-Boot for the POCO C40 (JLQ JR510) and the boot image its bootloader starts from boot_a (100005-MOB-0027).
# Usage: tools/jr510_uboot/build.sh [--out <dir>] [--work <dir>] [--no-check] [--sd-trial | --sd-autoboot ROOT.EFI | --sd-touch ROOT.EFI | --sd-radio-install ROOT.EFI | --sd-wcn ROOT.EFI --radio-pin FILE | --sd-wcn-touch ROOT.EFI --radio-pin FILE | --sd-wcn-touch-dsi ROOT.EFI --radio-pin FILE | --sd-wcn-touch-dsi-accel ROOT.EFI --radio-pin FILE]
#   --out <dir>   where u-boot.bin and uboot-jr510.img go (default: dist/jr510)
#   --work <dir>  where the U-Boot sources are fetched and built (default: ~/.cache/mind/jr510-uboot)
#   --no-check    do not compare u-boot.bin's SHA-256 with the one recorded below (a new toolchain, a changed patch)
# The sources are fetched at the pinned release, never stored in this repository: mainline U-Boot,
# mind.patch on top, then the files under files/ (our board code, tree, SD host glue, configuration, environment).
set -euo pipefail

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO="$(cd "$HERE/../.." && pwd)"

# Mainline U-Boot v2026.10 (GPL-2.0+, THIRD_PARTY.md).
UBOOT_URL="https://source.denx.de/u-boot/u-boot.git"
UBOOT_TAG="v2026.10"
UBOOT_COMMIT="5508406582f6f7120dce0c4b3059819a41788db2"
DEFCONFIG="jr510_frost_defconfig"
# u-boot.bin from the pinned release, mind.patch and files/ (100005-MOB-0041), built with Ubuntu 24.04's gcc-aarch64-linux-gnu 13.3.0.
UBOOT_SHA256="27eb89d4c8fbb7b548bd08c92f91cf40ec9c15b4c85a49a68745c8568ce8ff3e"
CROSS="${CROSS_COMPILE:-aarch64-linux-gnu-}"

OUT="$REPO/dist/jr510"
WORK="${HOME}/.cache/mind/jr510-uboot"
CHECK=1
SD_TRIAL=0
AUTO_ROOT=""
TOUCH=0
INSTALL=0
RADIO=0
PAIRED_TOUCH=0
DSI=0
ACCEL=0
PIN=""
while (($#)); do
    case "$1" in
        --out) OUT="$(realpath -m "${2:?--out <dir>}")"; shift 2 ;;
        --work) WORK="$(realpath -m "${2:?--work <dir>}")"; shift 2 ;;
        --no-check) CHECK=0; shift ;;
        --sd-trial) SD_TRIAL=1; shift ;;
        --sd-autoboot|--sd-touch|--sd-radio-install|--sd-wcn|--sd-wcn-touch|--sd-wcn-touch-dsi|--sd-wcn-touch-dsi-accel)
            [[ -z $AUTO_ROOT ]] || { echo "Choose one SD profile" >&2; exit 1; }
            [[ $1 != --sd-touch ]] || TOUCH=1
            if [[ $1 == --sd-radio-install ]]; then TOUCH=1; INSTALL=1; fi
            [[ $1 != --sd-wcn ]] || RADIO=1
            if [[ $1 == --sd-wcn-touch* ]]; then RADIO=1; PAIRED_TOUCH=1; fi
            [[ $1 != --sd-wcn-touch-dsi* ]] || DSI=1
            [[ $1 != --sd-wcn-touch-dsi-accel ]] || ACCEL=1
            AUTO_ROOT="$(realpath "${2:?missing ROOT.EFI}")"
            shift 2 ;;
        --radio-pin) PIN="${2:?missing private radio pin}"; shift 2 ;;
        *) echo "build.sh: unknown option $1 (the usage is at the top of the script)" >&2; exit 1 ;;
    esac
done

if ((SD_TRIAL)); then
    [[ $OUT != "$REPO/dist/jr510" ]] || { echo "Use a separate --out for the SD trial" >&2; exit 1; }
    UBOOT_SHA256="72dec31d9d5df696fef9c54e98406e4b9f3cd6f71650e3a37cea95e713441ed6"
fi
if [[ -n $AUTO_ROOT ]]; then
    (( !SD_TRIAL )) && [[ $OUT != "$REPO/dist/jr510" && -f $AUTO_ROOT ]] ||
        { echo "Use --sd-autoboot ROOT.EFI alone and a separate --out" >&2; exit 1; }
    [[ $(stat -c %s "$AUTO_ROOT") == 161280 &&
       $(sha256sum "$AUTO_ROOT" | cut -d' ' -f1) == 1b6b801ad3287f7e6c30a715c63994aca954dafa8b0cbb3a984495e5be74cad6 ]] ||
        { echo "This loader is not the pinned POCO SD root EFI" >&2; exit 1; }
    SD_TRIAL=1
    UBOOT_SHA256="25377cf145f9743e2a971bd45dc9a301e70056d762c518238386c1bbde002cc8"
fi
if ((TOUCH)); then
    UBOOT_SHA256="2b9f1dd84f51537f708afb2b3bb697c02d242e6121b659f6f127b5e1fc16cdc7"
fi
if ((INSTALL)); then
    UBOOT_SHA256="63eb58d0507f5f8cae833627d7e1165f33c13b7b80cef2e38bb055119a451f24"
fi
if ((RADIO)); then
    umask 077
    [[ -n $PIN && $CHECK == 1 && $OUT != "$WORK/"* && $WORK != "$OUT/"* && $OUT != "$WORK" ]] ||
        { echo "Use a separate private --out and --radio-pin FILE with checks enabled" >&2; exit 1; }
    UBOOT_SHA256="02a9129ae678413d62d5ef55d4e1f4968411788b260d03a54f85276f0fdaf63c"
    if ((PAIRED_TOUCH)); then
        UBOOT_SHA256="0d670f57a6775389edaad0c6da3f88daee8ab93de06287dcc085cf4b05b9ef95"
    fi
    if ((DSI)); then
        UBOOT_SHA256="e053f4a9e6df38257bc5928cc01f45a859920aaa552b648cd2702352abdab806"
    fi
    if ((ACCEL)); then
        UBOOT_SHA256="453966960dec83f99a95dc1b9911a2595e8c0d8b653b4b4b59b03eac9da96b1b"
    fi
elif [[ -n $PIN ]]; then
    echo "Only the --sd-wcn profiles can use --radio-pin" >&2
    exit 1
fi
SRC="$WORK/src"
BUILD="$WORK/build"
mkdir -p "$WORK" "$OUT"

# Fetch the pinned release into a clean tree; a tree at another commit or with other changes is made again.
if [[ ! -d $SRC/.git ]]; then
    git init -q "$SRC"
    git -C "$SRC" remote add origin "$UBOOT_URL"
fi
if ! git -C "$SRC" cat-file -e "$UBOOT_COMMIT^{commit}" 2>/dev/null; then
    echo ">>> Fetching $UBOOT_URL $UBOOT_TAG"
    git -C "$SRC" fetch -q --depth 1 origin tag "$UBOOT_TAG"
fi
git -C "$SRC" cat-file -e "$UBOOT_COMMIT^{commit}" || { echo "$UBOOT_TAG is not $UBOOT_COMMIT on $UBOOT_URL" >&2; exit 1; }
git -C "$SRC" checkout -q --force --detach "$UBOOT_COMMIT"
git -C "$SRC" clean -q -fdx
[[ "$(git -C "$SRC" rev-parse HEAD)" == "$UBOOT_COMMIT" ]] || { echo "The tree is not at $UBOOT_COMMIT" >&2; exit 1; }

echo ">>> Applying mind.patch and files/"
git -C "$SRC" apply --whitespace=nowarn "$HERE/mind.patch"
cp -r "$HERE/files/." "$SRC/"
if ((!SD_TRIAL)); then
    cat "$HERE/files/board/jlq/jr510/live-touch.dtsi" >> "$SRC/arch/arm/dts/jr510-frost.dts"
elif ((TOUCH || PAIRED_TOUCH)); then
    cat "$HERE/files/board/jlq/jr510/touch.dtsi" >> "$SRC/arch/arm/dts/jr510-frost.dts"
fi
if ((DSI)); then
    cat "$HERE/files/board/jlq/jr510/backlight.dtsi" >> "$SRC/arch/arm/dts/jr510-frost.dts"
fi
if ((ACCEL)); then
    cat "$HERE/files/board/jlq/jr510/accel.dtsi" >> "$SRC/arch/arm/dts/jr510-frost.dts"
fi
if ((TOUCH)); then
    git -C "$SRC" apply --unidiff-zero "$HERE/touch-usb.patch"
fi
# Use the same CE, service and shadow tables as MIND without embedding firmware.
rustc --edition=2021 "$HERE/wlfw_requests.rs" -o "$WORK/wlfw_requests"
"$WORK/wlfw_requests" > "$SRC/board/jlq/jr510/wlfw_requests.h"

if [[ ${MIND_W7_BENCH:-0} == 1 ]]; then
    UBOOT_SHA256="5326062417aa514bc7fe0689b1dfd587a79b96387c3a8f9c14ace31b1e2081cf"
    (source "$HERE/build-wcn-bench.sh")
fi

echo ">>> Building $DEFCONFIG"
export SOURCE_DATE_EPOCH
SOURCE_DATE_EPOCH="$(git -C "$SRC" log -1 --format=%ct)"
rm -rf "$BUILD"
make -s -C "$SRC" O="$BUILD" CROSS_COMPILE="$CROSS" "$DEFCONFIG"
if ((SD_TRIAL)); then
    "$SRC/scripts/config" --file "$BUILD/.config" -e MMC_WRITE -e FAT_WRITE -d CMD_MMC_SWRITE
    if [[ -n $AUTO_ROOT ]]; then
        "$SRC/scripts/config" --file "$BUILD/.config" -e MIND_SD_AUTOBOOT
    fi
    if ((TOUCH)); then
        "$SRC/scripts/config" --file "$BUILD/.config" -e MIND_SD_TOUCH -d FASTBOOT_OEM_RUN \
            -d FASTBOOT_CMD_OEM_CONSOLE --set-val FASTBOOT_BUF_SIZE 0x3A000
    fi
    if ((INSTALL)); then
        "$SRC/scripts/config" --file "$BUILD/.config" -e MIND_SD_RADIO_FILES --set-val FASTBOOT_BUF_SIZE 0x302E000
    fi
    if ((RADIO)); then
        "$SRC/scripts/config" --file "$BUILD/.config" -e MIND_SD_WCN -d CMD_FASTBOOT -d FASTBOOT_OEM_RUN \
            -d FASTBOOT_OEM_BOARD -d FASTBOOT_CMD_OEM_CONSOLE -d USB_FUNCTION_FASTBOOT -d USB_GADGET_DOWNLOAD
    fi
    if ((PAIRED_TOUCH)); then
        "$SRC/scripts/config" --file "$BUILD/.config" -e MIND_SD_WCN_TOUCH
    fi
    if ((DSI)); then
        "$SRC/scripts/config" --file "$BUILD/.config" -e MIND_SD_WCN_DSI
    fi
    if ((ACCEL)); then
        "$SRC/scripts/config" --file "$BUILD/.config" -e MIND_SD_WCN_ACCEL
    fi
    make -s -C "$SRC" O="$BUILD" CROSS_COMPILE="$CROSS" olddefconfig
fi
make -s -C "$SRC" O="$BUILD" CROSS_COMPILE="$CROSS" -j"$(nproc)" u-boot.bin

if [[ -n $AUTO_ROOT ]]; then
    grep -q '^CONFIG_MIND_SD_AUTOBOOT=y' "$BUILD/.config"
elif grep -q '^CONFIG_MIND_SD_AUTOBOOT=y' "$BUILD/.config"; then
    echo "Unexpected automatic SD start" >&2
    exit 1
fi
# Check the boot address and isolate the removable-card writer from the ordinary build.
grep -q '^CONFIG_TARGET_JR510=y' "$BUILD/.config"
grep -q '^CONFIG_TEXT_BASE=0xC0080000' "$BUILD/.config"
grep -q '^CONFIG_POSITION_INDEPENDENT=y' "$BUILD/.config"
grep -q '^CONFIG_LINUX_KERNEL_IMAGE_HEADER=y' "$BUILD/.config"
grep -q '^CONFIG_ENV_IS_NOWHERE=y' "$BUILD/.config"
# vendor_boot_a's volume as a RAM disk (100005-MOB-0029): blkmap, El Torito partitions, its SHA-256.
grep -q '^CONFIG_BLKMAP=y' "$BUILD/.config"
grep -q '^CONFIG_ISO_PARTITION=y' "$BUILD/.config"
grep -q '^CONFIG_SHA256=y' "$BUILD/.config"
if ((SD_TRIAL)); then
    grep -q '^CONFIG_MMC_WRITE=y' "$BUILD/.config"
    grep -q '^CONFIG_FAT_WRITE=y' "$BUILD/.config"
    grep -q '^CONFIG_EFI_VARIABLE_NO_STORE=y' "$BUILD/.config"
    if grep -Eq '^CONFIG_(SUPPORT_EMMC_BOOT|SUPPORT_EMMC_RPMB|MMC_HW_PARTITIONING)=y' "$BUILD/.config"; then exit 1; fi
    mapfile -t hosts < <("$BUILD/scripts/dtc/dtc" -q -I dtb -O dts "$BUILD/dts/dt.dtb" | awk '/^[[:space:]]*(mmc|sdhci)@/ {print $1}')
    [[ ${#hosts[@]} == 1 && ${hosts[0]} == mmc@34456000 ]] || { echo "Unexpected MMC hosts" >&2; exit 1; }
elif grep -Eq '^CONFIG_(FAT_WRITE|MMC_WRITE)=y' "$BUILD/.config"; then
    echo "The ordinary build may write to MMC: refused" >&2
    exit 1
fi
if grep '^CONFIG_ENV_IS_IN_MMC=y\|^CONFIG_CMD_SAVEENV=y\|^CONFIG_WDT=y\|^CONFIG_CMD_MMC_SWRITE=y\|^CONFIG_FASTBOOT_FLASH=y\|^CONFIG_USB_STORAGE=y\|^CONFIG_CMD_UMS=y' "$BUILD/.config"; then
    echo "The configuration may write a disk or arm the watchdog: refused" >&2
    exit 1
fi
if ((TOUCH)); then
    grep -qx 'CONFIG_MIND_SD_TOUCH=y' "$BUILD/.config"
    if ((INSTALL)); then
        grep -qx 'CONFIG_MIND_SD_RADIO_FILES=y' "$BUILD/.config"
        grep -iqx 'CONFIG_FASTBOOT_BUF_SIZE=0x302e000' "$BUILD/.config"
        grep -aq 'radio-files' "$BUILD/u-boot.bin"
        if grep -aEq 'mind_(emmc_ro|wcn|tee|rpmb)|touch-files|live-modem|sd-enroll' "$BUILD/u-boot.bin"; then
            echo "Unexpected diagnostic command in the file installer" >&2
            exit 1
        fi
        if grep -Eq '^CONFIG_(MIND_SD_WCN|FASTBOOT_OEM_RUN|FASTBOOT_CMD_OEM_CONSOLE)=y' "$BUILD/.config"; then exit 1; fi
    else
        grep -iqx 'CONFIG_FASTBOOT_BUF_SIZE=0x3a000' "$BUILD/.config"
    fi
    grep -aq 'novatek,NVT-ts-spi' "$BUILD/u-boot.bin"
elif grep -q '^CONFIG_MIND_SD_TOUCH=y' "$BUILD/.config"; then
    echo "Unexpected touch provisioning mode" >&2
    exit 1
fi
if ((PAIRED_TOUCH)); then
    grep -qx 'CONFIG_MIND_SD_WCN_TOUCH=y' "$BUILD/.config"
    grep -aq 'novatek,NVT-ts-spi' "$BUILD/u-boot.bin"
    if grep -aEq 'mind_(release_files|touch_files)|radio-files|touch-files|sd-enroll|fastboot usb' "$BUILD/u-boot.bin"; then
        echo "Unexpected provisioning command in the paired profile" >&2
        exit 1
    fi
elif grep -q '^CONFIG_MIND_SD_WCN_TOUCH=y' "$BUILD/.config"; then
    echo "Unexpected private touch profile" >&2
    exit 1
fi
if ((DSI)); then
    grep -qx 'CONFIG_MIND_SD_WCN_DSI=y' "$BUILD/.config"
    grep -aq 'jlq,dw-mipi-dsi' "$BUILD/u-boot.bin"
elif grep -qx 'CONFIG_MIND_SD_WCN_DSI=y' "$BUILD/.config"; then
    echo "Unexpected DSI profile" >&2
    exit 1
fi
if ((ACCEL)); then
    grep -qx 'CONFIG_MIND_SD_WCN_ACCEL=y' "$BUILD/.config"
    grep -aq 'jlq,jr510-i2c5' "$BUILD/u-boot.bin"
elif grep -qx 'CONFIG_MIND_SD_WCN_ACCEL=y' "$BUILD/.config"; then
    echo "Unexpected accelerometer profile" >&2
    exit 1
fi
if ((RADIO)); then
    grep -qx 'CONFIG_MIND_SD_WCN=y' "$BUILD/.config"
    if grep -Eq '^CONFIG_(FASTBOOT|CMD_FASTBOOT|USB_FUNCTION_FASTBOOT|USB_GADGET_DOWNLOAD|FASTBOOT_OEM_BOARD|FASTBOOT_OEM_RUN|FASTBOOT_CMD_OEM_CONSOLE)=y' "$BUILD/.config" ||
       grep -aEq 'mind_emmc_ro|six WCN windows for the staged ISO|private input refused|live-modem|wcn-input$' "$BUILD/u-boot.bin"; then
        echo "Unexpected diagnostic access in the private profile" >&2
        exit 1
    fi
    SUM="$(sha256sum "$BUILD/u-boot.bin" | cut -d' ' -f1)"
    echo ">>> unbound U-Boot template SHA-256 $SUM"
    [[ $SUM == "$UBOOT_SHA256" ]] || { echo "Refused unrecognized WCN template" >&2; exit 1; }
    [[ ! -e $OUT/uboot-jr510.img && ! -L $OUT/uboot-jr510.img ]] || { echo "Use a fresh private --out" >&2; exit 1; }
    python3 -IB "$HERE/radio_pin.py" bind "$BUILD/u-boot.bin" "$OUT/u-boot.bin" --pin "$PIN"
    python3 -IB "$REPO/tools/jr510_probe/build.py" --out "$OUT" --uboot "$OUT/u-boot.bin" >/dev/null
    echo ">>> Owner-only radio profile ready. Use only on the paired, enrolled POCO."
    exit 0
elif grep -q '^CONFIG_MIND_SD_WCN=y' "$BUILD/.config"; then
    echo "Unexpected SD radio handoff" >&2
    exit 1
fi
cp "$BUILD/u-boot.bin" "$OUT/u-boot.bin"
SUM="$(sha256sum "$OUT/u-boot.bin" | cut -d' ' -f1)"
echo ">>> u-boot.bin: $(stat -c %s "$OUT/u-boot.bin") bytes, SHA-256 $SUM"
if [[ $CHECK == 1 && $SUM != "$UBOOT_SHA256" ]]; then
    echo "u-boot.bin's SHA-256 is not the recorded $UBOOT_SHA256 (another toolchain? --no-check builds it anyway)" >&2
    exit 1
fi

echo ">>> The boot image: gzip'd, Android header v3, as tools/jr510_probe wraps its Image"
python3 "$REPO/tools/jr510_probe/build.py" --out "$OUT" --uboot "$OUT/u-boot.bin"
echo ">>> Write it (fastboot mode): sudo fastboot flash boot_a $OUT/uboot-jr510.img && sudo fastboot reboot"
