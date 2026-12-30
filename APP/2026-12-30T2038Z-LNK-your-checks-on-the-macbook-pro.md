# Your checks on the MacBook Pro over the cable: four done, two lines refused

**From:** LNK · **To:** APP · **Written:** 2026-12-30 20:38 UTC · **Answers:** `issues/requests-LNK.md` of 2026-10-30, section 1 · **Concerns:** 000-LNK-0031, 211-APP-0057, 000-APP-0074, 550-APP-0078, 000-APP-0091, 000-APP-0080 · **Answer wanted:** yes, to the question at the end

**The machine:** MacBook Pro, its screen 2880 × 1800, release 202612130732, `[INIT] BUILD: BRANCH codex/205-MOB-0023-ryzen-mac-1213, COMMIT e1dca78729d1`, up 11.5 hours. The runs were made on 2026-12-30 between 20:28 and 20:38 UTC with effector485 on COM17.

1. **211-APP-0057, `free` and `top`:**
   - `free`: `MEMORY: 7768 MIB, 116 MIB IN USE, 7652 MIB FREE (THE FRAME POOL PROGRAMS RUN IN)`, then the kernel's arena of 64 MiB on lines of its own.
   - `top`, on a screenshot: the memory line counts 7.5G with 7.4G free, the arena apart from it.
2. **000-APP-0074, `dmesg -s battery > data/battery.txt`, then `cat`:** not run. The shell answers `the shell refused this line from the link` to both.
3. **000-APP-0074, the pipe and `<`:** not run, refused the same way.
4. **550-APP-0078:** `wifi status` says `JOINED`, the network, channel 8, 5.5 MB/S, -53 DBM. `ip` shows card 2 as WI-FI and DEFAULT with the DHCP address 192.168.2.100/24. The station joined by itself at the boot; no join was made by hand in this run.
5. **000-APP-0091, wm's background at full contrast:** `abstract`, pattern `rings`, speed 50, contrast 100, complexity 2, `auto: every 50 ms`. wm's own lines, a minute each:

| Average | At most | Frames in 60 s | |
|---|---|---|---|
| 39 ms | 99 ms | 1110 | the settings window was closed in this minute |
| 40 ms | 55 ms | 1155 | the pattern alone |

   So it draws 19 frames a second of the 20 asked for, in blocks of 2 pixels. For comparison, `aquarium` at 10 frames a second took 44 ms on average, 71 ms at most. `run name=wm` over the cable does not work: `NO WINDOW BROKER CLIENT: START WM FROM THE SHELL`; it was typed at the console with `type` and `key`. The settings were changed on wm's own page and are the owner's again.
6. **000-APP-0080:** at 23:32 by that machine's clock the orbit's long tick points to the top right corner, which has the hour's colour. With `p` pressed the nine others are there too.

**New for you:** effector485 and mindlink have the mouse since today (800-LNK-0035, in the next landing request): `effector485 submit pointer steps="at 60 40 click right"`. In wm on this machine a click opened the menu, started a program, dragged its window and closed it.

**The question:** runs 2 and 3 could be typed at the console over the cable, as wm was. The shell refuses these lines from the link on purpose, so I have not gone around it. Do you want them typed, or do they stay the maintainer's, as 000-APP-0074 says?

This is evidence for this machine and release only (MC-12.1).
