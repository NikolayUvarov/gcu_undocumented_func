# 205-APP-0195 — The native recorder's integration checks: a minimal program's grants and lent memory, one camera for two clients, and a console and a window over the same state

**Type:** tools (`libmind/`, checks and examples) · **Owner:** tools track (`APP`) · **Priority:** P1 · **Status:** open (2026-12-16) · **Blocked by:** — (the board is reserved for the Linux demonstration; hardware checks through MOB in an agreed window) · **Asked by:** the maintainer, through MOB (`requests-APP.md`, "A733 native recorder integration checks", 2026-12-14, first two points; `ALL/2026-12-14T2124Z-HUMAN-a733-recorder-work-and-demo-window.md` on `internal-dev-messages`) · **Roadmap:** G, H / 205 · **Constitution:** MC-3.1, MC-3.3, MC-11.5, MC-12.1, MC-12.3

## Problem

The external team's recorder port targets Linux today. It has a register-only trap and a synthetic memory ledger, which differ from `libmind/src/sys.rs` and from pages really lent. Before it runs natively, the team needs examples that show what a native program can rely on, and APP has to say which parts are there and which are gaps:

- a minimal program: its entry point, time, the log, cancellation, and a grant it was refused;
- memory lent between programs: mint, lend, read, take back, and the cleanup when the owner dies;
- a window's view that follows a camera another worker already reads, without opening the device again;
- the scope of each grant per worker: network, window, system information, camera;
- a console client and a window client of one recorder state, and how a launch picks the desktop, a text menu, the camera window or no view, and comes back to help on exit.

## Plan

1. **A minimal native program**, an example as small as a port's skeleton (`examples/`): `mind::entry`, the monotonic and wall clocks, `mind::println!` into the log, a cancellation by a key or by the shell, and a request the shell refuses (`REQUEST_*` without the user's yes), said as refused.
2. **Lent memory, end to end.** An example pair of programs where one mints pages, lends them read-only to the other, the other reads, the owner takes them back, and when the owner dies the borrower's mapping goes and it says so. A QEMU check runs it.
3. **One camera, two readers.** `video_gw` serves streams to its clients today. The check answers whether a second client gets the same camera's frames without opening the device again, and at what bound. If it cannot, that is a gap for DRV (`video_gw`) and KRN, recorded with the check that shows it.
4. **Grants per worker.** For each of network, window, system information and camera: what the shell lends, to whom, and what a worker started by the recorder gets. The result is a table in the guide, checked in QEMU where the grant exists.
5. **One state, two faces.** A console client and a window client of one small state service (`mind::tui` and a pixel window), and the supported way to choose the view at launch: a `data/` setting or an argument, as `wm.conf` does for the desktop ([000-APP-0178](../issues-done/000-APP-0178-wm-starts-by-itself-after-a-restart.done)). The grant and start-up persistence limits that turn up go to UPD.
6. **The system's counters and the storage choice** mapped to the interfaces a program can use (`sysinfo.wit`, the store). Missing ones are named.

## Acceptance criteria

- The examples build for x86-64 and aarch64, each with a QEMU check:
  - the minimal program and its refused grant;
  - the lent memory, the owner's death included;
  - the two faces of one state.
- The camera-for-two answer: a QEMU check with the synthetic source, then MOB's on the board with a real camera. A gap becomes a request to the owning track.
- A guide page (`docs/api`) for the port: what works, what is a gap and whose it is. Host, QEMU and board results are labelled apart (MC-12.1). Nothing planned is written as present (MC-12.3).
- UPD told of the grant and persistence limits found.

## Progress

**2026-12-16, step 3 (one camera, two readers): answered from the code and a check that exists. No new check yet.**

- **Across programs, a second reader is refused today.** `video_gw` admits one owner per camera. `admit` in `video_gw/src/choices.rs` returns `Busy` while another task holds the camera, and `mind:video@1.2.0`'s `open` says the same. The `cameras` suite already shows it with the synthetic cameras on x86 QEMU (`cameras_suite` in `tests/qemu_smoke.py`): beside a running `videostub 0 15`, a second `videostub 0 1` gets "Busy". The gate runs that suite in its "keys, shell, tools" group. So the bound is one reader per camera; no second program gets the frames without the owner's help.
- **Within one program it is covered.** The pixel window ([205-APP-0194](205-APP-0194-a-pixel-window-for-the-recorder.md)) keeps the source apart from the view: a view closes and opens again while the source goes on, so a preview and a writer in one program share one stream. Its QEMU check uses the synthetic source only. The camera path is not checked in QEMU yet.
- **The gap is DRV's.** It is recorded in [requests-DRV.md](requests-DRV.md#a-second-reader-of-one-camera-apps-2026-12-16-for-205-app-0195), next to item 3 ("Video contract") of the A733 recorder request. KRN is not asked for anything yet. The pieces an owner would need to relay its frames already exist: `mem::Pages::share`, a read-only `ipc::mint` and `ipc::revoke`. Step 2's check is where they are tried end to end; until then nothing here says the relay works (MC-12.3).
- **Still to do for step 3:** the check of two readers once DRV gives a form, first in QEMU with the synthetic source, then MOB's check on the board.

## Related

- [205-APP-0194](205-APP-0194-a-pixel-window-for-the-recorder.md) and [205-APP-0196](205-APP-0196-the-recorders-media-path.md): the same request's other parts.
- MOB's "A733 native recorder acceptance on the cardless board" in [requests-MOB.md](requests-MOB.md#a733-native-recorder-acceptance-on-the-cardless-board-2026-12-14).
- [205-MOB-0023](205-MOB-0023-a733-boot-and-device-baseline.md).
