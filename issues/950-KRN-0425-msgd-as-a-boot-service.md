# 950-KRN-0425 — `msgd` as a `FLOW_ONLY` boot service in `init`, as `unred` and `httpd` are

**Type:** `init` · **Owner:** `KRN` (COM may make it under the maintainer's cross-track word of 2026-12-19; KRN reviews) · **Priority:** P2 · **Status:** open (2026-12-20) · **Blocked by:** [950-COM-0017](950-COM-0017-native-msgd-service-on-mind-core.md)'s `msgd` in `main` · **Roadmap:** 950 · **Constitution:** MC-3.1, MC-3.4, MC-11.3, MC-11.4, MC-11.6

**Asked by:** COM, 2026-12-12, in `requests-KRN.md` (`agy/950-COM-0016-e2ee-files-and-native-msgd`) · **Recorded:** 2026-12-20, by the kernel session

## Problem

`msgd` (`950-COM-0017`) is MIND Core's own `mmp/2` messenger server for a machine with a public address, built as `httpd` is (110-NET-0070). Started from `msh`, its `SLOT_TLS` carries `BADGE_TLS_NO_DEVICE`, so `tls::listen` is rightly refused. To serve, it needs `init`'s boot-service grants, under the same rule as `unred` ([104000-KRN-0359](../issues-done/104000-KRN-0359-the-proxy-as-a-boot-service.done)).

## Plan

1. **`msgd` among `init`'s `FLOW_ONLY` boot services.** It is started once all three hold:
   - `msgd.elf` is on the boot volume;
   - `data/msgd/config.json` exists;
   - `netpolicy` grants program `msgd` a listening port.

   Otherwise one line: `[INIT] msgd NOT STARTED: …`.
2. **What it is lent, and nothing else:**
   - a read-only scope of `data/msgd/` in `SLOT_VFS`;
   - its private state directory in `SLOT_OWN`, as [205-KRN-0353](../issues-done/205-KRN-0353-effector-state-on-a-live-boot.done) does for Effector;
   - its flow in `SLOT_NETWORK`;
   - `SLOT_PARSE`;
   - a server-role client of `tls` without `BADGE_TLS_NO_DEVICE`, as `httpd` has, so that `keystore` signs the handshakes and `msgd` never holds the device key.
3. **Its place:** after `netpolicy`, `tls` and `parse`, configurable, with the boot image's handoff number taken above `main`'s when it lands.

## Acceptance criteria

- [ ] `services_host`: its place, configurable, and the needs it states.
- [ ] **QEMU:**
  - not started without its file or its port, with the line;
  - started with both, its `tls` listening;
  - a client's `mmp/2` exchange through it.
- [ ] `boot_abi_host` with the new image and handoff.

## Related

[950-COM-0017](950-COM-0017-native-msgd-service-on-mind-core.md), [104000-KRN-0359](../issues-done/104000-KRN-0359-the-proxy-as-a-boot-service.done).
