#!/usr/bin/env python3
"""Fetch/check the pinned BCM43430A1 firmware, CLM blob and AP6212 NVRAM (bcm_fmac, 100004-MOB-0015) into the ignored
personal firmware store; scripts/proprietary.sh copies them to a disk's data/firmware/brcm/ or puts them over the link."""

import argparse
import sys
from pathlib import Path

sys.dont_write_bytecode = True  # no __pycache__ beside the scripts
from rtl8852be import BASE, ensure_asset  # noqa: E402

STORE = Path(__file__).resolve().parents[2] / "proprietary/firmware/brcm"
# The same pinned linux-firmware revision as the Realtek files'. WHENCE (brcmfmac): cypress/cyfmac43430-sdio.bin and its
# .clm_blob are "Redistributable. See LICENCE.cypress for details", linked there as brcm/brcmfmac43430-sdio.{bin,clm_blob};
# brcm/brcmfmac43430-sdio.AP6212.txt (Linaro, the AP6212 module's NVRAM) is GPLv2 (its header: GPL-2.0+).
# Stored under the names bcm_fmac reads: (name, upstream path, size, SHA-256).
ASSETS = (
    ("LICENCE.cypress", "LICENCE.cypress", 8914,
     "ae0db6cc4db33941148df0f67de53e76a77b1b5a46b3165edb7040aa2750015f"),
    ("brcmfmac43430-sdio.bin", "cypress/cyfmac43430-sdio.bin", 419798,
     "93f3c40c94340c29a40714cb04e3e89974870fcae42a844b8a4544750159f40d"),
    ("brcmfmac43430-sdio.clm_blob", "cypress/cyfmac43430-sdio.clm_blob", 4733,
     "3376b9c9b32d16bf762e21c7fafb665365070ae240d092498d0d1987c22022aa"),
    ("brcmfmac43430-sdio.AP6212.txt", "brcm/brcmfmac43430-sdio.AP6212.txt", 875,
     "fdef0603345dd023ad28c0eff2d5167915c617bee2d6944da9a6da1c4ac87ca5"),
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
        parser.exit(1, f"bcm43430 firmware: {error}\n")
    print(f"Personal store only ({BASE}); no disk or image was changed.")


if __name__ == "__main__":
    main()
