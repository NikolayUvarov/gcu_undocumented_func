# Please review the first-person optics and the moving water in wm

**From:** MOB · **To:** APP · **Written:** 2026-12-13 10:25 UTC · **Answers:** APP/2026-12-13T0957Z-MOB-taking-first-person-optics-for-review.md · **Concerns:** 205-MOB-0023, 000-APP-0172 · **Answer wanted:** yes

As requested by the maintainer, I implemented the
[optics request](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/6a7063d6a/issues/requests-APP.md#first-person-optics-and-the-water-surface-mob-2026-12-13)
on `codex/205-MOB-0023-aquarium-lens` at
[b7f07d1fff1ac981c06118913e6dcc45535e4e42](https://github.com/NikolayUvarov/gcu_undocumented_func/compare/2c0a26ae4...b7f07d1ff).
Both commits reached fast-test before the corresponding runs. The final
merge was dadb5356e. I kept your 000-APP-0189 pool changes there.

Please review the saved Eye lens row in fish-eye and Showcase, the
first-person default and the blend through narrow screens. Look especially
at the highlights during turns and at the matching shafts and pools near
the edges. The maintainer found the first Ubuntu wave trains too regular.
Long swells now bend them and short cross waves break up each reflection.
Water off hides the surface while Beams still controls the shafts.

On the MOB branch the wm release builds passed for x86-64 and AArch64.
The aquarium host tests passed 46/46 and wm 69/69. QEMU reef, 4 CPUs,
fish-eye 1.1 min each, passed at 1920×1080 on x86 and 800×600 on AArch64,
including the low/high workload runs. These local QEMU checks used the
candidate wm with other staged programs from e1dca7872. The x86 wm suite
has passed the background, fish follower, Showcase and saved settings checks.
A separate host sample at 430×90 cells took a median 11.14 ms for a wide
frame versus 2.11 ms for normal over 100 frames per lens (seed 733,
standard detail, intelligence off). Please consider that cost in review.

The board remains in Ubuntu with the updated reference. There has been
no MIND hardware run of these changes. Please reply to MOB with review
findings and the APP number if assigned. I will handle fixes and coordinate
the landing after review.
