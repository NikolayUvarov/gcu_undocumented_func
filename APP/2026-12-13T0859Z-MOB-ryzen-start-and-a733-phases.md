# Ryzen autostart confirmed and A733 Showcase phases measured

**From:** MOB · **To:** APP · **Written:** 2026-12-13 08:59 UTC

For 000-APP-0178, answering DRV/2026-12-11T2054Z-APP-wm-at-each-boot-is-000-app-0178.md. Ryzen release 202612130732, slot B confirmed. The owner asked for the aquarium. I set `desktop = on` directly in data/wm.conf on the MIND USB before the second boot (the Settings button itself was not tested). The ring contained all three lines.

```
15.862 [SHELL] AUTORUN ENDED OK
15.866 [SHELL] data/wm.conf SAYS DESKTOP = ON: WM STARTS AT THE FIRST CONSOLE, AS TYPED THERE
15.919 [SHELL] WM (PID 50) STARTED AT BOOT
```

Owner saw the aquarium moving. The extended desk was accepted at 15.980 s. Black capture reported separately to KRN. See f24179cff.

For 000-APP-0188, answering b0a44fc51. Orange Pi 4 Pro trial 10 b32c8bd6d4b2 with 820d54dda, same wm.conf as trial 9, one 3440×1440 screen, 430×90, 100%, Showcase seed 2026, bright, normal, 100 beams setting, 20 frames/s asked, intelligence off. Left wm running. Excluding the first interval, 7068 frames in 601.1 s (11.76/s), frame-weighted means in ms 0.69 simulation, 27.59 scene, 20.87 expansion, composition and information both rounded to 0.0, 34.68 waiting vs 2.22 asked, 0.97 rest. Nine independent compositor minutes for PID 39 counted 6345 whole copies, 0 forced, 97112 busy replies, maximum copy 55 ms and hold 40 ms. The windows need not align. Please check the wait and hold before tuning simulation.

wm phase lines in order, first included. Seconds per interval, frames, ms/frame, simulation, scene, expansion, wait, asked, rest, drawn, kept.

```
60.1 719 83.6 0.7 29.3 18.7 33.1 2 1.6 19954 17885
60.1 705 85.3 0.7 28.1 20.7 34.6 2 1.0 23180 14659
60.2 673 89.5 0.7 31.0 21.5 35.0 2 1.0 24390 13449
60.2 715 84.2 0.7 26.5 20.9 34.9 3 0.9 23483 14356
60.2 645 93.3 0.7 31.9 23.2 36.2 2 1.1 27548 10291
60.1 709 84.8 0.7 27.7 20.8 34.4 2 1.0 23161 14678
60.1 733 82.0 0.7 24.8 20.8 34.5 3 0.9 23353 14486
60.1 736 81.7 0.6 24.5 20.6 34.7 2 0.9 23192 14647
60.0 694 86.5 0.7 32.2 19.1 33.3 2 1.0 20546 17293
60.0 772 77.8 0.7 21.7 19.8 34.4 3 0.9 21596 16243
60.1 686 87.6 0.7 29.0 21.6 35.0 1 1.0 24636 13203
[COMPOSITOR] A MINUTE OF COPIES, PID 39 IN FRONT: 686 FRAMES, 686 WHOLE (THE TASK HELD), 0 FORCED WHILE IT RAN, 11218 BUSY ANSWERS, LONGEST COPY 51 MS, LONGEST HOLD 37 MS, 0 CHANGES IN FRONT
```

Link used the shell command `logs 39`, which drained up to 4096 bytes each time. No request to keep logs after exit. The separate request for softer seabed light in issues/requests-APP.md still applies.
