#!/bin/bash
# Mesa's own NN v8 coefficient streams and NN descriptors for the A733 NPU's first job and the shapes of 2026-12-16, as
# the hex golden vectors of tests/a733_npu_job_host.rs and tests/data/a733_npu_mesa_golden.txt (178-DRV-0155). Fetches three files of Mesa at the pinned commits, checks them, compiles
# their encoder and create_nn_config with stub.h's stand-ins and main.c's inputs, and prints the bytes. Nothing of Mesa
# is kept in this repository. `golden.sh DIRECTORY large`: hashes for layers of real size (tests/data/a733_npu_mesa_large.txt).
set -euo pipefail
HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
WORK="${1:-$(mktemp -d)}"
COMMIT=5ebfd870b9c3fd5b1abe573ad9e7e99df1d08346
# etnaviv_ml_nn.c with merge request 47528 (the depthwise stride of 2), 23 lines from COMMIT's (178-DRV-0183).
STRIDE2=69aed5970669630bc305f8a003dcc0e1298e5845
fetch() { [ -s "$WORK/$(basename "$1")" ] || curl -sSf --max-time 60 -o "$WORK/$(basename "$1")" "https://gitlab.freedesktop.org/mesa/mesa/-/raw/${2:-$COMMIT}/$1"; }
fetch src/gallium/drivers/etnaviv/etnaviv_ml_nn.c "$STRIDE2"
fetch src/gallium/drivers/etnaviv/etnaviv_ml_nn_v8.c
fetch src/gallium/drivers/etnaviv/etnaviv_ml.h
(cd "$WORK" && sha256sum -c --quiet) <<SUMS
63e098325b6dce5f14809e418e02fe310ae0c048af52e492f0741768eaf0e4ee  etnaviv_ml_nn.c
e2bbed04e99f0dbb8b8f4fd2e20cf246256d491b58225a8d357cf1741c7e0556  etnaviv_ml_nn_v8.c
8f303f9ce4a76528ad23a601c838d68e53f1ccdf7254f47baeb770372c649b1f  etnaviv_ml.h
SUMS
{
    cat "$HERE/stub.h"
    sed -n '/^struct etna_operation {/,/^};/p' "$WORK/etnaviv_ml.h"
    sed -n '22,814p' "$WORK/etnaviv_ml_nn_v8.c"
    sed -n '16,296p' "$WORK/etnaviv_ml_nn.c"
    sed -n '358,497p' "$WORK/etnaviv_ml_nn.c"
    sed -n '498,545p;655,876p;890,953p' "$WORK/etnaviv_ml_nn.c"
    echo 'static unsigned etna_ml_calculate_tiling(struct etna_screen *s, const struct etna_operation *o, unsigned *x, unsigned *y) { return etna_ml_calculate_tiling_v8(s, o, x, y); }'
    # The native stride without Mesa's `depthwise` condition (main.c's `shape` says why).
    sed -n '997,1301p' "$WORK/etnaviv_ml_nn.c" | sed 's/operation->pooling_first_pixel && operation->depthwise &&/operation->pooling_first_pixel \&\&/'
    cat "$HERE/main.c"
} > "$WORK/golden.c"
cc -std=gnu11 -O1 -Wno-unused-function -o "$WORK/golden" "$WORK/golden.c" -lm
"$WORK/golden" ${2:+"$2"}
