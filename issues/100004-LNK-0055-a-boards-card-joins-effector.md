# 100004-LNK-0055 — `build_and_write.sh --effector-from`: a board's card joins Effector as a new agent

**Type:** tooling (`scripts/build_and_write.sh`) · **Owner:** `LNK` · **Priority:** P1 · **Status:** in progress (2026-11-30; the writer's part on `claude/100004-LNK-0055-board-effector`, the board run left) · **Blocked by:** — (the run on the Zero 3 needs a card the maintainer writes) · **Main task:** [100004](100004-two-allwinner-boards-before-the-phone.md) · **Roadmap:** track H · **Constitution:** MC-7.5, MC-12.1, MC-12.3

## Problem

The maintainer wants the two Orange Pi boards on the Effector server, so that releases reach them by themselves (2026-11-30). The Zero 3 has a network now. Its card from `fast-test` afb3a8e54 showed:
- `[NETSTACK] DHCP 192.168.2.143/24 …` over its Ethernet ([100004-DRV-0120](100004-DRV-0120-sun8i-emac-the-zero-3s-gigabit-ethernet.md));
- `[TLS] READY … RANDOM FROM SEED`;
- a device key made by keystore.

Nothing puts an Effector agent on a board's card:
- **`--board` refuses the PCs' options,** `--keep-effector` among them (100004-MOB-0011). A board has no old disk with an agent to keep anyway.
- **The image ships no `netpolicy.txt`:** `[NETPOLICY] REFUSED updater: NO POLICY`.
- **The agent needs more** ([docs/effector/README.md](../docs/effector/README.md), "Running the session"):
  - it runs only in the development or maintenance mode (`data/mode.conf`);
  - it reads `data/effector/effector.conf` and the owner's `data/effector/policy`;
  - it needs a policy line `effector <address> tcp 443 <term> <volume>` ([docs/network/policy.md](../docs/network/policy.md)).

The maintainer's server asks no agent token: no kept machine holds one. So a new agent needs no secret of its own. With no `agent_id`, it makes `mind_` and 16 hex digits from the random source at its first start.

What must not go on the card is a kept machine's identity: its agent ID, its journal and `system/effector`, its keystore and device key (801-LNK-0046). With those, one agent would answer for two machines, and the server's commands for one would reach the other (MC-7.5). The configuration's `hostname` line names its own machine too. One kept machine's `machine.txt` shows this: it names the host `mind-macbook-pro` beside an Intel N100's print, so its `effector.conf` was written for the MacBook.

## Plan

1. **`--effector-from <id>`,** with `--board`. `<id>` is a machine kept in `~/.config/mind/machines/<id>/` (`--list-machines`). After the write it puts on the card's boot volume:
   - its `effector/data/effector.conf` in `data/effector/`, with the `hostname` line made the card's own, `mind-<board>`;
   - its `effector/data/policy` in `data/effector/`, nothing else of that directory;
   - the `effector` lines of its `netpolicy/changed.txt` (else `shipped.txt`), added to the image's `netpolicy.txt` at the volume's root, which the broker reads while no policy was changed on the card;
   - `data/mode.conf` saying `maintenance`, unless `--mode=` names `development` or `maintenance` itself.

   Each is read back.
2. **Refused before anything is built:**
   - without `--board`;
   - with `--keep-*`, `--machine`, `--old-disk` or `--new-device-key`, which put a kept machine's identity on a disk;
   - for a machine not kept, or with no `effector.conf` kept;
   - for one whose `effector.conf` lacks `token none`: its server asks an agent token, which is that machine's agent's own and never copied;
   - for one whose policy has no `effector` line;
   - with a `--mode=` holding neither `development` nor `maintenance`.

   No file of the machine's is printed.
3. **`--mode=` with `--board`:** already allowed. 100004-MOB-0011 kept it out of the PCs' options, and the writer's tests write `--mode=development` on a board's card.
4. **The steps after the write on a board's card:** the volume is found by the aarch64 build's `MANIFEST`, as for `link.conf` (100004-LNK-0054). It is mounted through WSL, as `--keep-effector` mounts it, and unmounted at once.
5. **Tests:**
   - `tests/build_and_write_args_test.py`: the refusals, the files on a stand-in card, nothing of the machine's identity there, the kept files unchanged;
   - `tests/build_and_write_machines_test.sh`: the writer's functions on plain directories.
6. **Docs:** the script's header, `docs/write-disk.md` and `docs/boards/allwinner-first-boot.md`, each with its Russian version.
7. **On the Zero 3** (MC-12.1): a card written with it joins the server.

## Acceptance criteria

- [x] The writer's tests: every refusal, before anything is built or written; the card's `effector.conf` with its own host name, the owner's policy, and `netpolicy.txt` with the image's lines and the agent's; no `agent_id`, token, journal, keystore or settings of the machine on the card; the kept machine's files unchanged; the agent's line not doubled when put twice.
- [x] The docs, in English and Russian.
- [ ] **On the Zero 3,** a card written with `--board orangepi-zero3 --slots --link-dev --mmc-write --effector-from <id>`:
  - the boot log shows `EFFECTOR: CONNECTED TO … (PINNED)`;
  - the server lists a new agent `mind_…`, named `mind-orangepi-zero3`, beside the machine whose server it took, which stays as it was.

  The maintainer writes the card.

## Related

- [100004-LNK-0057](100004-LNK-0057-a-boards-card-keeps-its-agent.md): a card written again keeps the board's own agent. With `--keep-effector` or `--keep-settings`, `--effector-from` no longer refuses them: it gives a new agent only to a card with no agent of its own. `--machine`, `--old-disk` and `--new-device-key` stay refused with it.
- [100004-MOB-0016](100004-MOB-0016-the-boards-clock-so-their-updates-apply.md): the boards' clock. Until they have one, the updater refuses every release as expired, through Effector too. Releases through Effector also need `remote-update` in the mode and `update apply` in the owner's policy (751).
- [100004-DRV-0120](100004-DRV-0120-sun8i-emac-the-zero-3s-gigabit-ethernet.md): the Zero 3's Ethernet.
- [801-LNK-0046](801-LNK-0046-each-machines-settings-kept-onto-any-new-disk.md): the machines' stores.
- [800-LNK-0023](800-LNK-0023-keep-the-effector-agent-across-a-write.md): `--keep-effector`, a machine's own agent kept across a write.
- [100004-LNK-0054](../issues-done/100004-LNK-0054-mmc-write-on-a-boards-card.done): `--mmc-write`.
- [100004-MOB-0004](100004-MOB-0004-effector-to-the-boards-over-their-uart.md): Effector to the boards over their UART.
