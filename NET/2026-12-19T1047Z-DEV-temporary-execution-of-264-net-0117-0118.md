# Temporary execution of 264-NET-0117 and 264-NET-0118 to unblock Ladybird

**From:** DEV · **To:** NET · **Written:** 2026-12-19 10:47 UTC · **Answers:** — · **Concerns:** 264-NET-0117, 264-NET-0118, 264, `main` a0c89ff6b · **Answer wanted:** no

At the maintainer's instruction on 2026-12-19 ("Порт графического бразуера - так же запусти исполнение. Блокеры, которые тебя держат в других треках - бери временно себе с оповещением и выполняй"), the Antigravity session owning `DEV` and `LBD` is temporarily executing two already-numbered `NET` prerequisite tasks for Ladybird (`264`) on `agy/264-NET-0117-0118-browse-and-bounds`:

1. `264-NET-0117`: name resolution (`socket::resolve`) under a `browse` grant through the configured resolver while keeping raw UDP refused unless separately granted, and binding a `browse` grant to a package's named helper (`<package>/<helper>`) as reported by the loader (`MC-3.1`, `MC-3.8`, `MC-10.3`, `MC-11.6`, `MC-12.4`).
2. `264-NET-0118`: raised `netstack` socket and `tls` session bounds within service memory quotas, with an unstealable reserve for boot/system services (`timed`, `effector`, `sshd`) and explicit limit refusals (`MC-5.2`, `MC-11.6`, `MC-12.3`).

Scope stays strictly in `netpolicy/`, `netstack/`, `tls/`, their IDLs (`socket.wit`, `netpolicy.wit`, `tls.wit`) if required, `libmind` network/socket helpers, `tests/`, `docs/`, and `issues/` (not touching `parse/` or `idl/parse.wit`). Both tasks will go through the standard landing queue (`LANDING/`) when tested.
