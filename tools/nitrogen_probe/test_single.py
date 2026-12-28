"""Validate both nitrogen trees using the same readers as the MIND kernel."""
import os
from pathlib import Path
import subprocess
import tempfile

import build


def main():
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        env = os.environ.copy()
        for name, file in (("FULL", "nitrogen-board.dts"), ("SINGLE", "nitrogen-single.dts")):
            tree = root / (name + ".dtb")
            subprocess.run(["dtc", "-Wno-unit_address_vs_reg", "-I", "dts", "-O", "dtb",
                            "-o", tree, build.HERE / file], check=True)
            env["NITROGEN_" + name] = str(tree)
        subprocess.run(["rustc", "--edition=2021", build.HERE / "test_single.rs",
                        "-o", root / "check"], env=env, check=True)
        subprocess.run([root / "check"], check=True)


if __name__ == "__main__":
    main()
