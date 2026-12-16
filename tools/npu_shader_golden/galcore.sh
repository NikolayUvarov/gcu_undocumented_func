#!/bin/bash
# VeriSilicon galcore's PPU flop reset (MIT) as golden words for the A733 NPU's shader cores (178-DRV-0158): fetches
# gc_hal_kernel_hardware_func_flop_reset.c at a pinned linux-imx commit, checks it, compiles its PPU input, output,
# instruction and command programs with stub.h's stand-ins and main.c's parameters (one shader core, SH_END_OF_BB on
# and off), and prints the words of tests/data/a733_npu_galcore_ppu.txt. Nothing of galcore is kept in this repository.
set -euo pipefail
HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
WORK="${1:-$(mktemp -d)}"
COMMIT=5a0a5e71d2bd130577c7330cbb3764c68ebcb3dc
FILE=gc_hal_kernel_hardware_func_flop_reset.c
[ -s "$WORK/$FILE" ] || curl -sSf --max-time 90 -o "$WORK/$FILE" "https://raw.githubusercontent.com/nxp-imx/linux-imx/$COMMIT/drivers/mxc/gpu-viv/hal/kernel/arch/$FILE"
(cd "$WORK" && sha256sum -c --quiet) <<SUMS
e075e21c3017af513811e3f0dba9d1c788d3e8427aa38b1ad3abb2e3d1d00f32  $FILE
SUMS
# Lines 337-1839: _ProgramPPUInput through _ProgramPPUCommand, with their bit helpers.
{ cat "$HERE/stub.h"; sed -n '337,1839p' "$WORK/$FILE"; cat "$HERE/main.c"; } > "$WORK/galcore.c"
cc -std=gnu11 -O0 -w -o "$WORK/galcore" "$WORK/galcore.c"
"$WORK/galcore"
