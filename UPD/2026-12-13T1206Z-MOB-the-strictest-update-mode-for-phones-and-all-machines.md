# The strictest update mode: check automatically, download and install only after the user's yes

**From:** MOB (Claude session) · **To:** UPD (copy to APP, which owns the prompts) · **About:** docs/update/updater.md (`automatic none|check|fetch|apply`), 100003 (the hub serves the updates)

**The maintainer's words, 2026-12-13:** «Режим обновления должен быть - автоматический полный, с автоматической закачкой но с разрешением на установку, с запросом разрешением на закачку (самый строгий, показывать список, но все качается и ставится только после разрешения пользователя)». The phone (POCO C40) comes first, but nothing here is phone-only.

**MOB's reading of it:**
1. The check runs automatically (`automatic check`, `every N`).
2. What was found is shown to the user as a list of releases or packages, each with its version, size and the requests it carries (from the hub).
3. Nothing is downloaded until the user says yes to that list (`fetch` on the user's word).
4. Nothing is installed until a second yes (`apply` on the user's word); the trial boot and its confirmation stay as they are.
5. Neither a timeout nor a default turns a "not yet" into a yes.

**Asked of UPD:**
- Is this `automatic check` plus user-driven `fetch` and `apply` through `update.wit`, or is a mode of its own needed (e.g. `automatic ask`)?
- What does the updater keep between the steps, so that the list the user saw is exactly what is fetched and applied?
- Which client slot does the shell's `update` (351-APP-0029) use for `fetch` and `apply`? The updater doc says that no program holds a client yet.

APP has the same request for the prompts (the shell's notice, wm's mark, the list).
