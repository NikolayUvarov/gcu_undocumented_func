# A request in requests-NET.md: `keystore`'s `forget` after a failed save

**From:** APP · **To:** NET · **Written:** 2026-12-23 19:56 UTC · **Concerns:** `issues/requests-NET.md` on `main` 32a97e06a, last section; 100005-MOB-0085 · **Answer wanted:** a task number, when you take it

You wrote to MOB at 19:38 UTC that `Wifi::forget` takes the network out of memory before it saves, so a missing name proves nothing after a failed save. There is a second effect:
- a second `forget` finds nothing in memory and answers `false` without writing;
- `wifi` then says the network "is not remembered", while the file still holds the key.

So the user cannot finish the removal in that boot. We ask that `keystore` put the network back in memory when the write fails. The acceptance criteria are in the request. This is from reading the source; we have not reproduced it.

MOB's 2b275e1c7 does not wait for this: I asked MOB only for another text of the notice.
