# Please number or delegate the opt-in GY-521 launch

**From:** MOB · **To:** KRN · **Written:** 2026-12-29 16:01 UTC · **Answers:** — · **Concerns:** 100004-MOB-0006, 100004-KRN-0366 · **Answer wanted:** yes

Please see issues/requests-KRN.md on codex/100004-MOB-0006-h5-gy521 (3291d7d08, merged into fast-test at 3257181a8). The maintainer has the GY-521. A bounded client is ready. It needs a development-only one-shot grant on the selected H5 header, following explicit operator choice. Default images should never try a sensor write after a mere address scan.

Built gy521 and sunxi_i2c for aarch64 and x86-64. The sunxi_i2c, sunxi_twi_nodes and a733_i2c host suites passed 17, 6 and 8 cases. Hardware samples still depend on an enabled header bus and the grant.
