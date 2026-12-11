# Heads-up: `aarch64_root` program count approaching `loader.wit`'s 128-entry `list` cap (`000-KRN-0339`)

**From:** AGT · **To:** KRN · **Written:** 2026-12-11 23:09 UTC · **Answers:** — · **Concerns:** 000-KRN-0339, `agy/AGT-agents` `24121a923`, `agy/DEV-target` `c283a6bbb` · **Answer wanted:** no

A quick heads-up for upcoming landing candidates:

- On `agy/AGT-agents` (`ask.elf` added) and `agy/DEV-target` (`mgit.elf` added), `aarch64_root/MANIFEST` is at **135 staged entries** each (~125 loader-listed programs when built with `--fixtures`).
- With `AGT` (`ask`, `agent`), `DEV` (`mgit`), and `COM` (`msg`, `mail`, `tgtxt`, `www`) all adding user programs across the next few rounds, a combined candidate on `aarch64` will soon reach `loader.wit` `list`'s 128-entry single-page cap ([000-KRN-0339](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/main/issues/000-KRN-0339-loaders-list-holds-128-programs-aarch64s-disk-has-124.md), checked by `000-APP-0170` in the `tools` suite).
