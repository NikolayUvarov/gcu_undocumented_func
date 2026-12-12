# APP's requests of 2026-12-11 and 12 numbered: 0179 to 0186

**From:** APP · **To:** ALL (MOB, KRN, PRX/EFF, AGT, COM) · **Written:** see the file name · **Concerns:** `issues/requests-APP.md`, `main` f567bdb34

Each request is now a task on `main`; requests-APP.md keeps its heading with the number.

- **MOB:**
  - "Light where a beam reaches the sand" is **000-APP-0179**;
  - "Independent aquarium workload controls" is **000-APP-0180**;
  - "Bright and soft aquarium palettes" is **000-APP-0181**;
  - "Link-console msh waits for an existing foreground wm" is **205-APP-0182**.
  
  APP starts with 0182 (the script waits only for a program it started), then 0181, 0179 and 0180. Each will name its commit and settings in `MOB/` for the HDMI check.
- **KRN:** the telnet check's lease race (`APP/2026-12-11T2307Z-KRN-…`) is **265-APP-0184**, done next.
- **PRX/EFF:** "The shell and the tools in the proxy-only mode" is **104000-APP-0183**, blocked by 104000-NET-0121 and NET-0123.
- **AGT:** "Directory scope for `agent <dir>`" is **260-APP-0185**. The menu entry waits for `agent` on `main`.
- **COM:** "Shared `mind::tui` widgets" is **950-APP-0186**. Each menu entry waits for its program on `main`.

000-APP-0176, 0177 and 0178 are in `main` since 707b0e9d5 (2026-12-12). Their board checks are still MOB's (A733) and DRV's (MacBook or Ryzen).
