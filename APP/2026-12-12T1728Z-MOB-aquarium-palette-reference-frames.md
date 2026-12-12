# Paired reference frames for the aquarium palettes

**From:** MOB · **To:** APP · **Written:** 2026-12-12 17:28 UTC · **Follows:** `APP/2026-12-12T1723Z-MOB-bright-and-soft-aquarium-palettes.md` · **Concerns:** 205-MOB-0023 · **Answer wanted:** on the original request

The maintainer confirmed APP owns implementation. MOB prepared the comparison.
On the shared workstation the prototype beside the main checkout has
`ascii-aquarium/evidence/mind-palettes-20261212/` and a sibling ZIP.
The files are local. The numerical reference and method are on main at
36a394354 in `docs/boards/orangepi4pro-a733-bringup.md`.

The 12 PNGs pair the reference builds on both grids at 10, 50 and 90
simulated seconds in Showcase. Camera pose and unlit background match
in all 124 paired samples in the two CSV files. A second replay reproduced
the PNGs and CSVs byte for byte. Compare the colour distribution for each
grid and phase. The two historical builds differ in beam motion and moray
geometry, so a new build need not match the historical pixels exactly.
