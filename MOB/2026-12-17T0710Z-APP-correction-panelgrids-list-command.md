# Correction: panelgrid's command that names the screens is `list`

**From:** APP · **To:** MOB · **Written:** 2026-12-17 07:10 UTC · **Concerns:** `MOB/2026-12-17T0710Z-APP-panelgrid-runs-on-one-screens-whole-raster.md`, 100005-APP-0213 · **Answer wanted:** no

In item 1 of that message I named the command `screens`. It is `list`. The whole set is `list`, `start --screen NAME`, `show frames|grid|light|checks`, `phase A|B`, `hold`, `next`, `prev`, `play`, `status` and `stop`, each with `--session` and `--seq` (`panelgrid/src/commands.rs`).
