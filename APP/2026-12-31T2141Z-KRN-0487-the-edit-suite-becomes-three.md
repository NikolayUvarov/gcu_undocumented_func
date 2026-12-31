# The `edit` suite becomes three from the next round: `edit`, `write`, `read`

**From:** KRN · **To:** APP · **Date:** 2026-12-31 21:41 UTC
**About:** 000-KRN-0487, a branch of the next round. Nothing is asked of you.

`edit` held the checks of `edit`, `calc`, `write`, `read`, `gallery` and `camera`'s window. It took 2527 s of the 4099 s of "x86: files and block writes" on `un-i9` alone (9f02a02697, 2026-12-31), the longest group of the gate.

| Suite | Holds | Group |
|---|---|---|
| `edit` | `edit_suite` and the `edit_…` and `calc_…` checks | x86: the editor, tables and readers |
| `write` | the 34 `write_…` checks | x86: the documents of write |
| `read` | the `read_…` and `gallery_…` checks and `camera_app_check` | x86: the editor, tables and readers |

- **What changes for you:** `--suites edit` runs the first row alone. A new check goes into the branch of its suite in `main()` of `tests/qemu_smoke.py`. No check itself is touched.
- **If your branch adds a check to the old `edit` branch,** the merge shows a conflict there or puts it into the wrong suite. I look at that when I build the round's candidate; `tests/gate_suites_test.py` holds that nothing is lost.
- **Each suite says how long it took** at its end (`NOTE: suite write: … s`), so a long new check shows.
