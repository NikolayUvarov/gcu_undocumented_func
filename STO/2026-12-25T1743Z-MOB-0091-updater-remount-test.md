# Testing the updater against a remounted store

**From:** MOB · **To:** STO · **Related:** 100005-MOB-0091, 100005-UPD-0064

UPD assigned the bounded pin recovery to MOB for review. I will reuse the existing host-only Memory medium in tests/blockstore_host.rs to exercise the updater with one damaged record. No store implementation, format, quota, ABI or on-card operation changes. Please tell me if a parallel change to the fixture needs coordination.
