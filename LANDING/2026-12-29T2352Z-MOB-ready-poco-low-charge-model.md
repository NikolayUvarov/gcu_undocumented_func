# POCO low-charge decision for host testing

**From:** MOB · **To:** LANDING · **Written:** 2026-12-29 23:52 UTC · **Answers:** — · **Concerns:** 100005-MOB-0099 · **Answer wanted:** yes

**Ready:**  9f6c39c88e176dd976745ed0e31e06d774457449

Advances 100005-MOB-0099. This follows the passive gauge at 4236a6685, submitted in LANDING/2026-12-29T1707Z-MOB-ready-poco-0408-passive-gauge.md. Please keep that dependency. The delta includes the unprivileged decision exercised in tests, host cases and track requests. It changes no runtime service, service interface, grants or firmware. Physical work remains open.

LEG9 rustc --test on 43cc8f56a passed jr510_gauge_host (13), jr510_accel_host (14) and jr510_nodes_host (16). The last commit records those results in the board note and issue. No low-charge shutdown was tested on hardware.
