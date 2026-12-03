#!/usr/bin/env python3
"""Fetch/check the pinned GC 9.3 microcode of the Ryzen's GPU (Cezanne, "green_sardine"; gfx9_compute, 178-DRV-0128)
into the ignored personal firmware store."""

import argparse
import sys
from pathlib import Path

sys.dont_write_bytecode = True  # no __pycache__ beside the scripts
from rtl8852be import BASE, ensure_asset  # noqa: E402

STORE = Path(__file__).resolve().parents[2] / "proprietary/firmware/amdgpu"
# The same pinned linux-firmware revision as the Realtek files; WHENCE's amdgpu section: "Redistributable. See
# LICENSE.amdgpu", which forbids reverse engineering. What the PSP loads for GC 9.3 (Linux v7.0 gfx_v9_0.c and
# amdgpu_psp.c): the CP's CE, PFP and ME, the MEC (MEC2 is not loaded on GC 9.3), and the RLC with its save-restore lists.
ASSETS = (
    ("LICENSE.amdgpu", "LICENSE.amdgpu", 2938,
     "572872598565dc3513470de971a32bf9db301f47afeef3636345eadae33b2eee"),
    ("green_sardine_ce.bin", "amdgpu/green_sardine_ce.bin", 36608,
     "1ec7ad3699430e8c0e35938717b5bc60ed2482164653deae321d8d8f6e798c99"),
    ("green_sardine_pfp.bin", "amdgpu/green_sardine_pfp.bin", 85760,
     "a8233f8f31e26aaa392efbaba0a049542b973fab7d318c833fe6f1136d56fd16"),
    ("green_sardine_me.bin", "amdgpu/green_sardine_me.bin", 69376,
     "ff12d18e5075c921aba595e2becc01ee4f62830f2e66edcdcf583986c09ed22f"),
    ("green_sardine_mec.bin", "amdgpu/green_sardine_mec.bin", 268224,
     "9945c15465f0eab90a9d54dcb8fa9555f1f2d0d1d1be9d6393dbfbd88ebb061c"),
    ("green_sardine_rlc.bin", "amdgpu/green_sardine_rlc.bin", 39928,
     "66f4397c2e9d19af245f9da290c8678eb1a51cc815fa7864a9383c2cd0db319d"),
)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("action", choices=("fetch", "check"))
    args = parser.parse_args()
    try:
        for asset in ASSETS:
            path = ensure_asset(STORE, asset, args.action == "fetch")
            print(f"verified {asset[3]}  {path}")
    except (OSError, ValueError) as error:
        parser.exit(1, f"green_sardine firmware: {error}\n")
    print(f"Personal store only ({BASE}); no disk or image was changed.")


if __name__ == "__main__":
    main()
