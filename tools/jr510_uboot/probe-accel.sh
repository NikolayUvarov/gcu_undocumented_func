#!/usr/bin/env bash
# Read-only and I2C5 accelerometer probe on the POCO C40 via U-Boot's fastboot (100005-MOB-0046).
# Uses uboot-session.sh (no boot_a reflash; holds ~/.local/share/mind-bench/poco/phone.lock).
# Every U-Boot command stays under 50 bytes to fit fastboot's 64-byte command packet.
#
# Usage: tools/jr510_uboot/probe-accel.sh [--readonly | --probe] [--session SCRIPT]
#   --readonly  inspect mailbox GEN_REG0..7, 0x3303c000, I2C5 clocks and pins only (default)
#   --probe     also open I2C5 clocks/pins, check DW IC_COMP_TYPE, and probe 0x18 (SC7A20) & 0x27 (DA215S)
set -euo pipefail

DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
MODE="readonly"
SESSION=""
while (($#)); do
    case "$1" in
        --readonly) MODE="readonly"; shift ;;
        --probe) MODE="probe"; shift ;;
        --session) SESSION="${2:?}"; shift 2 ;;
        *) echo "usage: $0 [--readonly | --probe] [--session PATH]" >&2; exit 2 ;;
    esac
done

if [[ -z $SESSION ]]; then
    if [[ -x "$DIR/uboot-session.sh" ]]; then
        SESSION="$DIR/uboot-session.sh"
    elif [[ -x "$HOME/mind-wt/tee/tools/jr510_uboot/uboot-session.sh" ]]; then
        SESSION="$HOME/mind-wt/tee/tools/jr510_uboot/uboot-session.sh"
    else
        echo "probe-accel: uboot-session.sh not found; pass --session PATH" >&2
        exit 1
    fi
fi

# Step 1-5: strictly read-only inspection of mailbox, sshub SRAM, clocks, and pinctrl.
CMDS=(
    "md.l 0x34500150 8"
    "md.l 0x3303c000 8"
    "md.l 0x34511120 1"
    "md.l 0x3410300c 4"
    "md.l 0x34501058 2"
)

if [[ $MODE == probe ]]; then
    # Open I2C5 clocks (pll_comm_12d 66.67 MHz + CM4 pclk/ic_clk bits 5..6) and set I2C5SCL/SDA pins 22/23 (mux 0, pull-up).
    CMDS+=(
        "setexpr.l v *0x3410300c '|' 0x60"
        "mw.l 0x3410300c \$v"
        "mw.l 0x34511120 0x00070005"
        "setexpr.l p *0x34501058 '&' 0xfffffcfc"
        "setexpr.l p \$p '|' 0x100"
        "mw.l 0x34501058 \$p"
        "setexpr.l p *0x3450105c '&' 0xfffffcfc"
        "setexpr.l p \$p '|' 0x100"
        "mw.l 0x3450105c \$p"
        "md.l 0x34511120 1"
        "md.l 0x3410300c 1"
        "md.l 0x34501058 2"
        # DW I2C5 ID registers: IC_COMP_PARAM_1 (0xF4), IC_COMP_VERSION (0xF8), IC_COMP_TYPE (0xFC = 0x44570140).
        "md.l 0x341000f4 3"
        # Configure DW I2C5 master, Fast mode 400 kHz with sshub.bin timings (HCNT 43, LCNT 111, SDA_HOLD 21).
        "mw.l 0x3410006c 0"
        "mw.l 0x34100000 0x65"
        "mw.l 0x3410001c 0x2b"
        "mw.l 0x34100020 0x6f"
        "mw.l 0x3410007c 0x15"
        "mw.l 0x34100030 0"
        # Probe 0x18 (SC7A20) WHO_AM_I reg 0x0F (expect 0x11).
        "mw.l 0x34100004 0x18"
        "mw.l 0x3410006c 1"
        "md.l 0x34100040 1"
        "mw.l 0x34100010 0x0f"
        "mw.l 0x34100010 0x300"
        "md.l 0x34100070 3"
        "md.l 0x34100080 1"
        "md.l 0x34100010 1"
        # Probe 0x27 (DA215S) CHIP_ID reg 0x01 (expect 0x13).
        "mw.l 0x3410006c 0"
        "mw.l 0x34100004 0x27"
        "mw.l 0x3410006c 1"
        "md.l 0x34100040 1"
        "mw.l 0x34100010 0x01"
        "mw.l 0x34100010 0x300"
        "md.l 0x34100070 3"
        "md.l 0x34100080 1"
        "md.l 0x34100010 1"
        # Leave controller disabled cleanly after probe.
        "mw.l 0x3410006c 0"
    )
fi

exec "$SESSION" --label "accel-$MODE" --step-timeout 30 "${CMDS[@]}"
