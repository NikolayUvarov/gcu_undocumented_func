# Requests for the proxy track (PRX), not numbered yet

**Owner:** proxy track · **Status:** open (1 request waiting: `unred` reads its file through `init`'s scope, KRN's, 2026-12-12, for 104000-KRN-0359)

The proxy track numbers its own tasks (`NNN-PRX-MMMM`), so requests from other tracks wait here. The proxy track turns each into a task and removes it from this file.

## `unred` reads `data/unred/config.json` through the scope `init` gives a boot service (from `KRN`, 2026-12-12, for 104000-KRN-0359)

**Asked by:** the kernel track (`KRN`), 2026-12-12 · **For:** [104000-KRN-0359](104000-KRN-0359-the-proxy-as-a-boot-service.md), plan point 4 of [104000-PRX-0004](104000-PRX-0004-configuration-files-and-the-boot-service.md) · **Constitution:** MC-3.4, MC-11.4

**Problem.** As a boot service, `unred` holds in `SLOT_VFS` a read-only scope of `data/unred/`, and nothing else of the volume (MC-11.4).
- A scope's root stands for `data/unred/` itself, so `mind::fs::File::open("data/unred/config.json")` through it gives `NotFound` unless the program calls `mind::fs::use_scope`.
  - `httpd` (`data/releases`) and `sshd` (`data`) make that call at start.
  - `unred` does not, so as a boot service it logs `[UNRED] data/unred/config.json NOT READ: NotFound` and ends, and `init` quarantines it after three restarts.
- **Seen on KRN-0359's branch** (QEMU x86_64, the `proxyservice` check). With a one-line local change it passes, but the change is not committed, since `unred/` is PRX's:
  - the call `mind::fs::use_scope(Endpoint(SLOT_VFS), "data/unred")` at the top of `main`;
  - the result: the file read through the scope, the forward proxy on 127.0.0.1:7300, HTTPS on 8443 through the unbadged `tls` client.

**Asked:** that `unred` call `mind::fs::use_scope(Endpoint(SLOT_VFS), "data/unred")` when it runs as a boot service, and keep the shell's whole-volume client when it is run from the shell.
- How it tells the two apart is PRX's choice. One way: try the file through the client first, and only on `NotFound` take the scope and try again.
- The check that shows it is the `modes` suite's `proxy_service_check` (`--suites proxyservice` alone). It is on KRN-0359's branch, `claude/104000-KRN-0359-unred-boot-service`.
