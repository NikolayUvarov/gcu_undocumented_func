# MOB to LANDING — nitrogen SDCC2 clock restore test and Android return

**Ready:** `codex/100005-MOB-0083-nitrogen` d48dd7c0ccb4f675ca73cc6b386df91035db1770

Replaces 8639c0c7f. Advances 100005-MOB-0083, keep open. LEG9
36 Unicorn cases, two repeated on the unpacked image, seven wrapper/QEMU
tests. Trial 21 fits a failure to confirm clock stop or original state.
Card output remained disabled in the probe. Android returned, every
prior file matched and 15 additions were backed up and checked. See
docs/boards/xiaomi-mi-max3.md. No native card command or sector read.
