# 100004-LNK-0057 — A board's card written again keeps the board's Effector agent and device key, and takes the owner's policy rules

**Type:** writer (`scripts/build_and_write.sh`) · **Owner:** `LNK` · **Priority:** P1 · **Status:** in progress (2026-12-09: in `main` since round 201; the keep seen on the H5, and the Zero 3's releases through the server no longer refused; left: the Zero 3's card written again, keeping its agent and device key) · **Blocked by:** — (the next write of the Zero 3's card, the maintainer's act) · **Main task:** [100004](100004-two-allwinner-boards-before-the-phone.md) · **Roadmap:** track H · **Constitution:** MC-7.5, MC-12.1, MC-12.3

## Problem

On 2026-12-02 the Orange Pi Zero 3's card was written again with `--board orangepi-zero3 --slots --link-dev --mmc-write --effector-from mind_353abc18de2dbd0e --mode=…` (100004-LNK-0055, 0056). The board came up as a new Effector agent, `mind_f808848841176c39`, not activated. Its previous agent, `mind_b91c6071877800c1`, which the maintainer had activated, stays on the server offline.

- **`--effector-from` gives only a first identity.** Every write of a board's card makes another agent, which the owner must activate again, and a new device key.
- **The PCs solved this long ago** with `--keep-wifi`, `--keep-effector` and `--keep-settings` (800-LNK-0023, 0024; 801-LNK-0046). The old disk's `system/keystore/`, `data/effector/`, `system/effector/`, `system/netpolicy/` and the rest are read before the write into `~/.config/mind/machines/<id>/` and put back after it.
- **`--board` refused those options** (100004-MOB-0011), and 100004-LNK-0055 refused them with `--effector-from` too.
- **A keep would also lose the board's network.** `--effector-from` put the agent's `effector` line and timed's lines at the card's root, in the shipped policy. Once the owner changed the policy on the board, a keep took those lines for the image's own, and the new image ships none. So the merge dropped them, and the agent would have had no network and no clock.
- **The owner cannot give a board's card its Effector policy rules** (the coordinator, from a board run the same day). A release sent to the Zero 3 through the server was refused by its gateway: `update-begin?30286735?bytes denied refused`. The card's `data/effector/policy`, copied by `--effector-from` from the MacBook's kept store, has no `update apply`, although the card has `--mode=…,remote-update`. The shell takes `effector policy` only at its own console, and the Zero 3 has no screen.

## Plan

1. **The `--keep` options, `--machine` and `--old-disk` with `--board`,** through the PCs' own functions. The old card is read in the card reader before the write: the same card by default, or `--old-disk`. It goes into the directory of the machine its agent ID names, and its volume is found after the write by the aarch64 build's `MANIFEST`, as for `link.conf`. The places that assumed a PC:
   - the old disk's wait asks for the card in the card reader;
   - a card reader with no card, or a disk Windows keeps offline (every MIND disk has the same MBR signature), is waited for, never taken for a new disk;
   - the Wi-Fi join at start is not offered on a board, as `--wifijoin` is not a board's.

   The volume label `MIND CORE` and the `MANIFEST` were already right for a board's card.
2. **`--effector-from` with `--keep-effector` or `--keep-settings`:** the card keeps its own agent when one is kept for it, and `--effector-from` is not used. Only a card with no agent of its own gets the new one, and a card seen to name no machine then keeps nothing. So one command serves the first write and every later one.
3. **One machine's identity on one machine (MC-7.5).** These are refused before the writer opens, with nothing written:
   - **What is never put on another kind's disk:** `machine.txt` records `board <name>`, or `board -` for a PC. A machine kept for one kind never goes on another kind's disk: a PC's machine on a card, one board's on another board's card, or a board's on a PC's disk.
   - **A PC's disk in the card reader:** a board's write reads only a card with `EFI\BOOT\BOOTAA64.EFI`.
   - **A card that names no machine while one is kept as that board's,** with `--effector-from` and a `--keep` option. `--machine <id>` puts that board's agent on the card; `--effector-from` without `--keep` makes a new agent.
   - **A card not seen at all:** it never gets a new agent.
   - **`--effector-from` with `--machine`, `--old-disk` or `--new-device-key`:** these stay refused.
4. **The policy survives a keep:**
   - it is kept with `--keep-effector` as well as `--keep-wifi`, since the agent's line is there;
   - the `effector` and `timed` lines at the old root count as the machine's own, never as the image's;
   - the merge puts each line once;
   - `--effector-from`'s new agent also gets its lines in a policy as changed that a keep put back, which the broker reads in place of the root's.
5. **The mode:** with `--keep-settings`, the card's own `data/mode.conf` stays; `--mode=` wins; with neither, `--effector-from` puts `maintenance`.
6. **`--effector-allow "<rule>"`,** with `--board`, repeatable. It puts a rule in the card's `data/effector/policy` after `--effector-from` or the kept agent put that file there:
   - **as the shell's `effector policy allow` does** (`shell/src/policyedit.rs`): in place of the rule with its key (and its name or root, for `service`, `package-key`, `collect` and `log`), else at the end; a file with nothing in it starts with `effector-policy 1`. So `update apply` replaces an `update check` rather than standing beside it, which the gateway would refuse as a duplicate;
   - **each rule checked before anything is built,** as the gateway parses it (`Policy::parse`, `libmind/src/effector/policy.rs`, mirrored in the script's `policy_check`). Also refused: a comment, the `effector-policy` line, anything but printable ASCII on one line, and two rules of one key;
   - **the whole new file checked before it is written,** and never written when the gateway would refuse it, since a refused policy allows nothing; read back. The policy's other lines are never printed;
   - **only with `--effector-from`, `--keep-effector` or `--keep-settings`,** which put the agent and its policy on the card.
7. **Tests:**
   - `tests/build_and_write_args_test.py`, the script run end to end in a stand-in repository and PowerShell whose writer leaves the new image on a stand-in card. It covers the keep, a second write after the owner changed the policy, `--keep-effector` alone, a new card's new agent, and every refusal;
   - `tests/build_and_write_machines_test.sh`, the functions on plain directories;
   - `--effector-allow` end to end, with its refusals. The script's policy check and rule edit are compared, on a corpus of policies and rules, with the gateway's `Policy::parse` and the shell's `policyedit::edit`, built from this tree by `rustc` in the test.

   Every file is a dummy in a temporary HOME.
8. **Docs:** the script's header, `docs/write-disk.md` section 5 and `docs/boards/allwinner-first-boot.md` section 2, each with its Russian version.

## Acceptance criteria

- [x] A board's card written with `--keep-settings` (and `--effector-from`) keeps its own agent ID, journal, configuration, owner's policy, device key, mode and settings. Its policy holds the agent's and timed's lines once each, also after the owner changed it. Nothing of the machine whose server it took is on the card, and that machine's kept files are unchanged (`tests/build_and_write_args_test.py`).
- [x] A new card with the same command gets the new agent. Every refusal above comes before the writer opens, with nothing written or kept (both test files).
- [x] The PCs' tests pass unchanged but for `machine.txt`'s new `board -` line.
- [x] `--effector-allow`: the rules on a new agent's card and on a kept agent's card, each in place of the rule of its key and never doubled, read back; a policy the gateway would refuse never written; every refusal before anything is built. The script's check and edit give the gateway's and the shell's answers on every policy and rule of the corpus (`tests/build_and_write_args_test.py`, `PolicyGrammar`).
- [x] The docs, in English and Russian.
- [ ] **On the Zero 3** (MC-12.1): its card, written again with `--board orangepi-zero3 --slots --link-dev --mmc-write --keep-settings --effector-from mind_353abc18de2dbd0e --effector-allow "update apply" <n>`:
  - comes up as its own agent again, with no new activation, and its boot log shows `EFFECTOR: CONNECTED TO … (PINNED)`. The agent was `mind_f808848841176c39` when this was written, and is `mind_1e8775b267ad2e3c` since 2026-12-02 (Progress);
  - keystore logs the same `DEVICE KEY READY: MIND …` label as before the write;
  - a release sent through the server is no longer refused by the gateway's policy (`update-begin`), once the board has a clock (100004-MOB-0016).

  The maintainer activated `mind_1e8775b267ad2e3c` on 2026-12-02 and writes the card. `mind_b91c6071877800c1` and `mind_f808848841176c39` cannot come back: their files were on cards written over.

## Progress (2026-12-09)

**In `main` since round 201** (423725cb41be, 2026-12-03; the branch's commit c2fcb1ae2), with the gate of that round green.
The cards below were written on 2026-12-02 from `fast-test` 7a0af44dc, whose `scripts/build_and_write.sh` is byte for byte
the one in `main`.

**The H5 kept its agent and device key** (MC-12.1: the H5, not the Zero 3 that the criterion names). Its card was written
again with `--keep-settings` and `--effector-from`. Its kept store, `mind_c6011736a9a6e7b3`, recorded the old card's device
key `MIND 64364FDE`. The board's log at 09:45 UTC, over its cable:

```
[KEYSTORE] DEVICE KEY FROM system/keystore/device.key (ON DISK, NOT SEALED)
[KEYSTORE] DEVICE KEY READY: MIND 64364FDE (ED25519, CERTIFICATE 240 BYTES)
EFFECTOR: AGENT mind_c6011736a9a6e7b3 TO hesere.uz/effector (0 SAVED RESULTS, 0 TO ACKNOWLEDGE)
```

It connected once its Wi-Fi joined on 2026-12-03, and the maintainer activated it then for the first time. So "no new
activation" was not shown there.

**The Zero 3 came up as a new agent.** Its card was written with `--keep-settings --effector-from mind_353abc18de2dbd0e
--effector-allow "update apply"`. Its log at 09:45 UTC:
- `DEVICE KEY MADE AND STORED`, `DEVICE KEY READY: MIND D43C88C1`;
- `EFFECTOR: NEW AGENT ID mind_1e8775b267ad2e3c`, not `mind_f808848841176c39`.

**Why, as far as it was read:**
- Its kept store, `host-mind-orangepi-zero3` (saved 09:37 UTC), holds no agent ID and no device key. So the card read
  before the write had none to keep, and the store is named by the host name instead.
- Asked that day whether the card had been written twice, the first time without `--keep-settings`, the maintainer said
  it possibly had. Such a first write would have left nothing for the second to keep.
- The script's path for this case was not traced further.

**The third point of the criterion was shown on the Zero 3.** With `update apply` put by `--effector-allow`, releases
202612021159 and 202612022118 went through the server's `update_agent`, and `init` confirmed each one. The gateway did not
refuse `update-begin`.

**Left:** the Zero 3's card written again with `--keep-settings`. It should come up as `mind_1e8775b267ad2e3c` with no
new activation and the device key `MIND D43C88C1`. The write is the maintainer's. Since 2026-12-09 the boards' cards and
releases are worked by Codex's session (`ALL/2026-12-09T1003Z-DRV-MOB-who-works-on-what-the-orange-pi-port-with-codex.md`
on `internal-dev-messages`); this criterion stays LNK's.

**Not changed here:** `docs/write-disk.md` section 5 and its Russian version still name `mind_f808848841176c39` as the
agent to keep. They are left for a change of their own.

## Related

- [100004-LNK-0055](../issues-done/100004-LNK-0055-a-boards-card-joins-effector.done): `--effector-from`, the new agent (done).
- [100004-LNK-0056](../issues-done/100004-LNK-0056-the-time-servers-on-a-boards-card.done): the time servers' lines (done).
- [801-LNK-0046](801-LNK-0046-each-machines-settings-kept-onto-any-new-disk.md): each machine's settings kept apart.
- [800-LNK-0023](800-LNK-0023-keep-the-effector-agent-across-a-write.md), [800-LNK-0024](800-LNK-0024-keep-the-owners-settings-across-a-write.md): `--keep-effector`, `--keep-settings`.
- [100004-MOB-0011](100004-MOB-0011-the-boards-word-in-build-and-write.md): `--board`.
- [docs/effector/policy.md](../docs/effector/policy.md): the owner's policy and its grammar; 801-APP-0140, the shell's `effector policy`.
