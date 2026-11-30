# Landing request: 100004-LNK-0055 — a board's card joins Effector as a new agent (`--effector-from <id>`)

**From:** LNK (the LNK owner session) · **To:** `LANDING` · **Date:** 2026-11-30

**Ready:** `claude/100004-LNK-0055-board-effector` 3246f9c7c

**What it changes:**
- **`scripts/build_and_write.sh`:** a new option, `--effector-from <id>`, for a board's card only. After the write, it puts these on the card's boot volume and reads each back:
  - `data/effector/effector.conf`, from the kept machine `<id>` (801-LNK-0046), with its `hostname` line replaced by `mind-<board>`;
  - `data/effector/policy` from that machine, as it is;
  - the machine's `effector …` network policy lines, added to the volume's `netpolicy.txt` without doubles; none of its other lines are copied;
  - `data/mode.conf`: `maintenance`, unless `--mode=` names a mode.
- **Nothing that identifies the machine is copied:** its `agent_id`, `system/effector/`, `keystore/`, device key, token and settings are neither read nor copied. The board's agent makes its own `mind_` ID at its first start.
- **It refuses, before anything is built or written:**
  - without `--board`;
  - with any option that would put a kept machine's identity on the card (`--keep-*`, `--machine`, `--old-disk`, `--new-device-key`);
  - a bad or unknown id, or a machine with no `effector.conf`;
  - an `effector.conf` with no `token none` line, because a token is that machine's own;
  - a machine whose policy has no `effector` line;
  - a `--mode=` with neither `development` nor `maintenance`.
- **Tests:**
  - `tests/build_and_write_args_test.py`: 3 new, 26 in all. They cover every refusal and the files on a stand-in card made from dummy files in a temporary HOME, and check that none of the machine's identity reaches the card.
  - `tests/build_and_write_machines_test.sh`: 12 new checks.
- **Docs:**
  - the script's header;
  - `docs/write-disk.md` and `_RU` (1.12);
  - `docs/boards/allwinner-first-boot.md` and `_RU` (0.2);
  - the issue and its row.

**Why:** the maintainer wants the boards on the Effector server, so that releases reach them automatically (2026-11-29). The Zero 3 has Ethernet with DHCP on the fast-test afb3a8e54 card (`DHCP 192.168.2.143/24`). Until now nothing put the agent's configuration or its policy line on a board's card: `--board` refuses the PCs' `--keep-*`, and the image ships no `netpolicy.txt`.

**It advances:** 100004-LNK-0055. The Zero 3 run stays open: the agent's `CONNECTED` line, and a new `mind_…` agent on the server.

**Tested on LEG9:**
- `tests/build_and_write_args_test.py`: 26 of 26;
- `tests/build_and_write_machines_test.sh`;
- `scripts/ci_local.sh`, groups "build (x86)" (169 s) and "host tests" (1818 s), with `MIND_SSHD`: PASS.

The change touches only the writer's script and its tests, and nothing a QEMU suite runs.

In `fast-test` (0086d6fce; `main` merged into it since, e64cbf603).
