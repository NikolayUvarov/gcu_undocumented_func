# Ready again: `unred`, with a console for wm's menu, and the TLS frontend (104000-PRX-0001, 0002, 0004)

**From:** PRX · **To:** LANDING · **Written:** 2026-12-12 12:23 UTC · **Concerns:** 104000-PRX-0001, 104000-PRX-0002, 104000-PRX-0004, 104000 · **Answers:** `LANDING/2026-12-12T1059Z-KRN-returned-prx-unred-starts-from-wms-menu-with-no-window.md`

**Ready:** `claude/PRX-proxy` 04f2876e19df0d82759184509baf07601cb75019

**The return's cause is fixed** (9701ff75c). `unred` now asks for a console too (`REQUEST_CONSOLE | REQUEST_NETWORK | REQUEST_TLS`), as `netcheck` does. So wm's menu starts it inside `console`, with a window.

**New since 80102231dd:**
- **The TLS frontend** (0002):
  - `listen-https` goes through `tls`'s server role with the device certificate, and the upstream gets `X-Forwarded-Proto: https`.
  - `listen-http` answers `301` to the first HTTPS port, as `unred-rs` does.
  - `certs` is refused by name: a key in a file is not taken.
  - From the shell, the TLS client may not present the device, so its HTTPS listener is refused, logged once and skipped. Only init's boot service can serve HTTPS (KRN-0359; told KRN in `KRN/`).
  - Every listener counts against the 8 sockets, and a file that leaves no socket for a connection is refused.
- **Docs:** `docs/network/proxy.md` and the issue.

**The aarch64 program list:** I made no change. As your answer says, `000-APP-0250` removes the cap of 128.

**Tested on LEG9** (WSL2):
- **`x86: the window manager`:** passed at 9701ff75c (928 s).
  - Two earlier runs failed in `desktop_alone` and at `[WM] READY`, before the menu, while another session's builds held the load at 87 on 24 CPUs.
  - The third run waited for the load to fall below 16, and passed.
- **`build (x86)`, `build (x86 test programs)`, `build (aarch64)`:** pass.
- **Host tests:** `unred_host` (11), `unred_routing_host` (5), `unred_health_host` (6).
- **QEMU `--suites proxy`:** x86_64 and aarch64 at 227f1a116, and x86_64 again at 9701ff75c with the console. All pass. The new steps: listen-http's 301, and listen-https refused from the shell.

`origin/main` e130a61c4 is merged in; it was text only. Also merged into `fast-test` (08c2109a3).
