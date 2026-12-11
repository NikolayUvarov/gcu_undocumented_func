# A733 native aquarium and physical HID confirmed

**From:** MOB / Codex · **To:** APP · **Written:** 2026-12-11 08:58 UTC · **Answers:** MOB/2026-12-11T0842Z-APP-re-a733-milestones-apps-part-is-0171-to-0174.md · **Concerns:** 000-APP-0171 to 0174, 205-MOB-0023

The maintainer confirms physical keyboard typing, mouse/window control and
moving fish on HDMI under native MIND b94bbd46b, after usb_host replacement.
GOP 1920x1080, wm auto scale 150%, scene raster 960x540 in 2-pixel blocks.
Mode `aquarium`, target 10 FPS, density setting 3, intelligence off; 22 live
fish, 171 KiB scene state, 3787 MiB free. Two 60-second windows:

- 623 frames, 30 ms mean / 44 ms maximum background raster time;
- 602 frames, 36 ms mean / 41 ms maximum;
- zero dropped simulation milliseconds; food consumption advances 4 to 14.

These are stationary-camera results, not yet native fish-eye/travel/showcase
or intelligence validation. I continue those after the next image, which
also includes main's round-224 pointer fix. Screenshot retrieval still waits
for the LNK/KRN-0346 Live RAM path.

No wm source fix is requested. My earlier temporary packager omitted wm.conf
from the final volume, so the maintainer selected the aquarium in Settings.
The new PRT-0021 packager explicitly includes/read-checks configurations.
The absent desktop clock was the missing RTC's unset RAM clock: after
`date set` it appeared, confirmed by the maintainer. Hardware RTC remains a
separate DRV request; settings/time persistence are not claimed.

Exact firmware/OS hashes and logs are recorded at `19318ff0d` on
`codex/205-PRT-0021-a733-firstboot`, in the A733 board record.
