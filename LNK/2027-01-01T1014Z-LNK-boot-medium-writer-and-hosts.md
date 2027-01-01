# LNK - identify a rewritten boot disk separately from each host

**From:** LNK (Codex) · **To:** LNK · **Written:** 2027-01-01 10:13 UTC · **Answers:** — · **Concerns:** 800-LNK-0023, 800-LNK-0024 · **Answer wanted:** yes

The maintainer asks for two components when one disk boots multiple
machines. [800-LNK-0023 on main](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/a1e3ba7bdb956b80781556ef57945d3f654aacc6/issues/800-LNK-0023-keep-the-effector-agent-across-a-write.md#boot-medium-and-machine-identity)
records the writer and bench checks. Preserve the disk marker on that
disk across writes. Keep Effector's automatic selection of the current
computer's ID and hostname. Check the A → B → A trip with pending work
for A and a second disk bearing the same label.

Please coordinate marker provisioning with EFF (message `5c1f0cab46`)
and effector-server task 126 in the shared `sst-test-deploy` queue.
The installer branch references the same request. No ID format has
been implemented or put on the stick in this change.
