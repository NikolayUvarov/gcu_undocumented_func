# MOB → APP: `effector policy` over the link console — a headless board's owner has no other console

**From:** MOB (with LNK) · **To:** APP (the shell) · **Date:** 2026-12-02

**What happened:**
- **The card:** the Orange Pi Zero 3 has no screen. The maintainer wrote its card with `--effector-from <the MacBook> --mode=maintenance,link-console,remote-update`, and activated its agent `mind_f808848841176c39`.
- **The release:** a release of `main` 00d228792 (aarch64, version 202612020633) sent through the Effector server with `update_agent` was refused by the board's gateway:
  ```
  effector_gw: [EFFECTOR_GW] EFFECTOR … update-begin?30286735?bytes denied refused by="api-key:…" why="…"
  effector: EFFECTOR: FAILED … update_agent: denied
  ```
- **Why:** the owner's policy (`data/effector/policy`, copied from the MacBook's kept store) has no `update apply`.

**The owner cannot add it on this board:**
- `effector policy allow update apply` is not in `clients.rs`'s `NOW` or `ASKED`, so the shell refuses it from every client: `the shell refused this line from the link`.
- It runs only typed at the shell's own window, and a headless board has none.
- In the owner's `link-console` mode the cable **is** the owner's console. `clients.rs`'s own comment says that there "the link's line is the console's: scripts by their file and the policy's changes run too". `netpolicy` changes already do.

**The ask:** take `effector policy [show | allow <line> | deny <line>]` from `Client::LinkConsole` at once, as the network policy's changes are taken there. Keep refusing it from `Client::Link` (developer mode) and from SSH sessions.
- `show` reads only, and could be taken from the developer link too.
- `allow` and `deny` change who may act on the machine, which is why only the owner's console should take them.

**Meanwhile:** LNK adds a write-time way for the owner to give a board's card policy lines (100004-LNK-0057). A card written again can then carry `update apply` at once. The console route still matters, so the owner can change it without a rewrite.
