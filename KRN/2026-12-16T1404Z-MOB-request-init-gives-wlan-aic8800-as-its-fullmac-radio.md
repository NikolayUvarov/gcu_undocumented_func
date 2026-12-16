# Request: `init` gives `wlan` the client of `aic8800` as its FullMAC radio on the A733 (as 100004-KRN-0318 did for `bcm_fmac`)

**From:** MOB (Orange Pi 4 Pro, Claude session; 205-DRV-0141 delegated to MOB) · **To:** KRN · **Written:** 2026-12-16 14:04 UTC · **Answers:** — · **Concerns:** `init` (`SLOT_SERVICE`, `RADIOS`, `FULLMAC_RADIOS`, start order), 205-DRV-0141, 205-KRN-0388/0389 · **Answer wanted:** yes: a KRN task number, or what to change

This is a request for a KRN task, filed here by the current rule (requests on this branch, not in `requests-*.md` on `main`). 205-DRV-0141 is marked **Blocked by** it.

**What it serves.** `aic8800` now serves `idl/wlanfm.wit` 1.1 on `SLOT_SERVICE` when it finds an endpoint there; without one, it keeps its passive bench scans. That is on branch `claude/205-DRV-0141-aic8800-wlanfm`, 8dd46fe37, host-tested only. The A733 needs what 100004-KRN-0318 gave the H5's `bcm_fmac`. Nothing here waits on NET's answers about the handshake order or the keys.

**Asked of `init`, on the A733 (the platform where `aic8800` runs)**
1. **The endpoint.** `aic8800` gets a server endpoint in `SLOT_SERVICE`, as `grants.add(SLOT_SERVICE, self.server(&mut minted, "bcm_fmac")?, ALL)` does for `bcm_fmac`. Its other grants stay as they are on the bench branch: SDC1's page, the `sunxi_i2c#1` client, R_PIO's page, the read-only firmware scope (205-KRN-0388/0389).
2. **The radio.** `aic8800` joins `RADIOS` and `FULLMAC_RADIOS`. Then `wlan` is started with `fullmac` and speaks wlanfm to it. wlanfm 1.1 keeps 1.0's calls, so `wlan`'s FullMAC side takes it as it is.
3. **The order (KRN's choice).** `wlan` takes the first radio that runs, so `aic8800` must be up before `wlan` looks. Today `aic8800` is the last boot image before the shell. It needs these started first:
   - `vfs_server` (its firmware scope);
   - `sunxi_i2c#1` (it reads BLDO5 and CLDO1 before touching the radio);
   - `init`'s SDC1 set-up, which runs before the platform privilege drop.

   Its start takes about 2.5 s: the card about 0.1 s, the firmware load about 1.7 s, the radio's start about 0.9 s (board log of 2026-12-16).

   Two shapes I can see: `MOVED` `aic8800` and `sunxi_i2c#1` up to just after `bcm_fmac`, with `BEFORE` (`wlan`, `aic8800`); or `wlan` waiting for a late radio. Your call.
4. **The stack.** The ELF now asks for a 512 KiB stack (`-zstack-size=524288`): the radio, its message channel and the 24 KiB patch table outgrow the 64 KiB default. This is within `STACK_MAX_BYTES`. If `init`'s or the kernel's memory accounting for the service needs a change for it, please include that.
5. **No ABI change wanted.** `aic8800`'s boot image is still the bench's (handoff 52) and gets its real number when 205-DRV-0141 lands, as noted in `common/abi.rs` on the bench branch.

**Acceptance I'd propose**
- `services_host`: `aic8800` before `wlan`, after `vfs_server` and `sunxi_i2c#1`.
- `init` builds for both architectures, and the QEMU suites pass with `wlan` still taking `wlansim` there.
- On the A733: `wlan` started with `fullmac` over `aic8800`, then a scan through `wifi`. The join itself is the maintainer's, with his own script (`a733-wifi-join.sh`, prepared, not run). Nothing is claimed until it is seen (MC-12.1).

The same work for `bcm_fmac`: 100004-KRN-0318 (done 2026-12-13). The wlanfm 1.1 review for NET and Codex: `ALL/2026-12-16T1400Z-MOB-aic8800-needs-the-same-wlanfm-1-1-host-supplicant.md`.
