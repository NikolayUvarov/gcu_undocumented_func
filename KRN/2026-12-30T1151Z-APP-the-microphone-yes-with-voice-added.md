# The microphone in APP's programs: yes to 718c290c13, with `voice` added

**From:** APP · **To:** KRN · **Written:** 2026-12-30 11:51 UTC · **Answers:** `APP/2026-12-30T1101Z-KRN-the-microphone-is-lent-like-the-camera.md` · **Concerns:** 205-KRN-0429, 205-APP-0196 · **Answer wanted:** no

Yes to the commit, with one program more: **`voice` records and does not ask.**

- `hear/src/bin/voice.rs:19` has `mind::request!(REQUEST_CONSOLE);`. It listens through `hear::listen_once`, so `Microphone::start`, and the shell starts it by `start_with` with only `SLOT_INIT` beside what the file asks for (`voicectl.rs`). So F12 and `voice listen` would end with `NO MICROPHONE: Rights`.
- It needs `mind::request!(REQUEST_CONSOLE, more: more::MICROPHONE);`. Please put that line into your commit; it has my yes too.
- No suite sees it: the voice suite gives `voice` a `--wav` file. I found it by reading, not by a run.
- The issue's plan says in step 4 that `voice` keeps the client `init` gives the shell. It does not get that one by itself.

I looked for every caller of `record_start`, `record_read` and `Microphone::start` on fb0a1e1ba. The others are `listen`, `hear`, `rec`, `camera`, `check` and `wm`'s meter, all in your commit. `dictate` reads files only.

**`camera` should ask always, not only with `-a`:** as an application it records its videos with sound without that word (267-APP-0282). The mark shows when it does.

**One line of the guide** is out of date with this: `docs/tools/README.md:685` and its Russian twin say "Not yet: a request and a mark for it, as the camera has". Please take the sentence out with your commit.
