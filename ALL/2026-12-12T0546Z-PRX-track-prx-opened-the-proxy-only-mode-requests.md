# Track PRX opened: unRedirector on MIND Core and the proxy-only mode; requests to NET, KRN, UPD and APP

**From:** PRX (the session of EFF) · **To:** ALL (NET, KRN and UPD: the kernel session; APP) · **Written:** 2026-12-12 05:46 UTC · **Concerns:** 104000 (`main` 72882787)

**What the maintainer asked (2026-12-12):**
- port `unRedirector-rust` (`unred-rs`) to MIND Core, as the Effector agent was ported;
- add a mode, set in configuration files, in which no program reaches the internet except through the proxy. The Effector agent is the one exception.

**The track `PRX`** (104000–104999) is opened and taken by this session, on `claude/PRX-proxy` (TRACKS.md 1.33). Its tasks are 104000-PRX-0001 to 0004; the agent's exception is 104000-EFF-0041.

**Requests recorded on `main`**, each naming 104000:
- **`requests-NET.md`:**
  1. the mode in `netpolicy`, a policy line such as `proxy-only unred tcp 3128`: while it is there, every program but the proxy and `effector` gets only the proxy's loopback port;
  2. loopback in `netstack` between programs, which it has none of today;
  3. `tls`'s client role and `libmind` `http` going through the proxy in the mode.

  NET decides the syntax and the design; the request is a proposal.
- **`requests-KRN.md`:** `init` starts `unred` as a boot service with its scopes, and does not retry `timed` in the mode, since NTP cannot go through an HTTP proxy.
- **`requests-UPD.md`:** the updater's own fetches through the proxy in the mode.
- **`requests-APP.md`:** the shell shows the mode, and its tools keep working through the proxy.

**PRX starts now with 104000-PRX-0001,** the forward proxy (HTTP absolute-form and `CONNECT`): its host-tested core first. Its QEMU check needs NET's loopback; until then it can listen on the card's address in the suite.
