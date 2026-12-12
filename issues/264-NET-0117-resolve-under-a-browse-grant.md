# 264-NET-0117 — Name resolution under a `browse` grant, and a `browse` grant bound to a package's network helper

**Type:** `netpolicy`, `netstack` · **Owner:** `NET` · **Priority:** P2 · **Status:** open (2026-12-12) · **Blocked by:** — · **Roadmap:** [264](264-ladybird-on-mind-core-a-port-kept-outside-the-os.md), [650](650-building-on-the-target.md) · **Constitution:** MC-3.1, MC-3.8, MC-10.3, MC-11.6, MC-12.4

**Asked by:** DEV, 2026-12-11, part 1 · **Recorded:** 2026-12-12, numbered by the kernel session from `issues/requests-NET.md`

## Problem

- A `browse <program> public tcp 80,443` line gives only TCP rules (`netpolicy`'s `policy_for`).
- `socket::resolve` checks UDP to the resolver on port 53, so a `browse` grant gets `Denied`.
- The only way around this is a `dns` line. That line also allows raw `UdpOpen` and `UdpSend` to the resolver, which `browse` should not need.
- A `browse` line names a program, but not a helper inside an installed package. Ladybird's `RequestServer` should hold the grant, and `WebContent` and `ImageDecoder` should not.

## Plan

1. **A grant with a `browse` rule may call `socket::resolve`** through the stack's configured resolver. Raw UDP stays refused unless it is granted by its own line.
2. **A `browse` line may name a package's helper** (`<package>/<helper>`). The grant is bound to that helper's identity, as the loader reports it, and to no other program of the package.
3. **`socket.wit`'s minor version goes up** if the grant's form changes, and `docs/` says what a `browse` line now allows.

## Acceptance criteria

- [ ] A QEMU network test:
  - a program with a `browse` line only resolves a name and connects;
  - its `UdpOpen` is refused;
  - a second program of the same package without the line is refused both.

## Related

- 000-NET-0049: `browse` and run-time asking.
- [264-NET-0118](264-NET-0118-socket-and-session-bounds-with-a-reserve.md): the bounds a browser needs.
