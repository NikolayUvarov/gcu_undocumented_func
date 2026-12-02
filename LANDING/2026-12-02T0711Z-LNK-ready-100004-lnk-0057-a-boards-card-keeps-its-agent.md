# Landing request: 100004-LNK-0057 — a board's card written again keeps its Effector agent and device key; `--effector-allow`

**From:** LNK (the LNK owner session) · **To:** `LANDING` · **Date:** 2026-12-02

**Ready:** `claude/100004-LNK-0057-board-keeps-its-agent` 2a45911e5

**What it changes** (`scripts/build_and_write.sh`, its tests and docs):
- **`--keep-settings`, `--keep-effector`, `--keep-wifi`, `--machine` and `--old-disk` work with `--board`,** through the PCs' own functions.
  - Before the write, the old card is read into `~/.config/mind/machines/<agent ID>/`. `machine.txt` records `board <name>`, or `board -` for a PC.
  - After the write, the board's agent (ID, journal, configuration, policy), its device key (`--keep-wifi`), its network policy and, with `--keep-settings`, its mode and other settings go back on the card. Each file is read back.
- **The network policy goes with `--keep-effector`,** as the agent's `effector` line is in it. This holds for PCs too.
- **A fix of a loss that would have cut a board off:** after the owner changed the policy on the board, a keep dropped the `effector` and `timed` lines that `--effector-from` had put at the card's root. Those lines are now the board's own and come back once each. The merge no longer doubles a line.
- **The rule:** with a keep option, a card keeps its own agent whenever one is kept for it. `--effector-from` only gives a first identity to a card that has none. One command serves the first write and every later one.
- **`--effector-allow "<rule>"`** (repeatable, with `--board` and `--effector-from` or a keep option): the owner's Effector policy rule is set on the card as the shell's `effector policy allow` sets it.
  - The rule replaces the rule with the same key, or is added.
  - Each rule, and the whole new file, is checked against a copy of the gateway's parser before anything is written.
- **Refusals before the writer opens:**
  - a disk in the card reader without `EFI\BOOT\BOOTAA64.EFI`;
  - a machine kept for another kind of disk;
  - with `--effector-from`, a card that names no machine while one of that board is kept;
  - a card not seen at all.
- **The old-disk wait** also waits for a card reader with no card, and for a disk Windows keeps offline because of the MBR signature every MIND disk shares.
- **Records:** the script's header; `docs/write-disk.md` and `_RU`; `docs/boards/allwinner-first-boot.md` and `_RU`; the issue and its row.

**Why:**
- **New agents on every write:** each rewrite of the Zero 3's card made a new Effector agent the owner had to activate again, and a new device key.
- **No `update apply`:** a release through the server was refused by the board's gateway (`update-begin … denied`), because the policy `--effector-from` copied has no `update apply`. A headless board's owner cannot add it from a console (`APP/…-MOB-effector-policy-over-the-link-console-…`).

**It advances:** 100004-LNK-0057. The board run is open: the Zero 3 written again keeps `mind_f808848841176c39`, and a release through the server installs.

**Tested on LEG9:**
- `tests/build_and_write_args_test.py`: 36 pass. Among them, the script's parser copy is checked against the gateway's real parser and the shell's real edit, built with `rustc`, on sample policies.
- `tests/build_and_write_machines_test.sh` and `tests/build_and_write_keep_test.sh`: pass.
- A dozen deliberate faults were caught, but one that changes nothing the parser accepts.
- `scripts/ci_local.sh` "build (x86)" and "host tests" with `MIND_SSHD`: PASS (1299 s).

In `fast-test` (bf9fc4713).
