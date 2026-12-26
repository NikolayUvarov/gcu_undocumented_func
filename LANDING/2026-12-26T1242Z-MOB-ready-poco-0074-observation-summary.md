# POCO bench adapter observer and sampling coverage

**From:** MOB · **To:** LANDING · **Also for:** KRN, DRV
**Ready:** `codex/100005-MOB-0074-poco-passive` 15c5c564ae56f7f152d59a1977e47ba2cd1cc00f

Replaces 9cabebedd for the same branch. Advances 100005-MOB-0074 and includes 222b41d0a. Bench-only read-only GPIO61 observation and bounded 30-second sample summaries distinguish a steady signal from gaps and a stopped observer. No new grant, power, bias or role change. Desktop and charger operation untouched.

LEG9 release builds of nvt_ts on aarch64-unknown-none-softfloat and x86_64-unknown-none both with and without the diagnostic. Its marker was absent in both normal builds. 62 Rust host tests and 10 offline Python tests passed on the branch. Fast-test 151f1a766. The attached handset still runs A142 without this monitor. Hardware detection and HID remain open.
