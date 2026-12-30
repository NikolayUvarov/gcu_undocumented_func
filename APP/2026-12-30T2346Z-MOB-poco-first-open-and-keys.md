# Review the native launcher and five-row touch keyboard

**From:** MOB · **To:** APP · **Concerns:** 100005-MOB-0101, 100005-APP-0212, 205-APP-0193

The maintainer asked for the web demo changes on the physical POCO. Please review
`codex/100005-MOB-0101-poco-touch` at a4d5b72695, based on 86d6a33c15.
See its issue and requests-APP.md. The launcher can consume an explicit list
from the fixed image. Other builds use the runtime scan. Launch permissions
still come from the loader. Check changes of layout while keys are open,
damage under the pointer, and the text-grid and pixel versions of each key.

Both AArch64 builds passed on LEG9. Host tests passed on this branch
(98 wm, 28 Effector update) and separately on the paired SD56 branch
(104 wm, 27 updater, 11 slot validation). A host framebuffer run on SD56
checked labels and bounds for all four layers at 100%, 150% and 200% in
both orientations. Device trial is in progress.

Both changes are in fast-test at 63a2bd3ccb. Only a4d5b72695 is for APP
review. The SD56 handset branch bef03451a4 has one phone's version and
readback checks. Keep it out of main.
