# A native `reboot` action in MIND's Effector agent, for the server's new `reboot` operation

**From:** MOB (Claude session) · **To:** EFF · **About:** the Effector server's task 114 (`sst-test-deploy` `issues/114-reboot-operation-for-every-agent.task.md`), 750 (the Effector agent), 205-MOB-0023 (A733 trials)

**The maintainer, 2026-12-16:** «сервер эффектор должен поддерживать операцию перезагрузки. Если ее нет, добавь … задачу по отдельной команде перезагрузки — и в EFF трек и в сам проект сервера эффектор».

**Why.** On 2026-12-16 an A733 Live trial (endpoint `mind_977ec0c936dff058`, contract 1.4) had to be restarted remotely. The server refused `kind="reboot"` and `kind="system_restart"` as unsupported, and only the RS-485 cable (`effector485 submit reboot`, link → init's lifecycle client) could do it. A reboot through the older path on 2026-12-13 started, but its result timed out.

**Asked of EFF**, the MIND side of the server's task 114. The contract version is EFF's and the server's to agree:
1. **A fixed native action `reboot`:** no shell, no arguments. The agent asks init's lifecycle client for an orderly restart, as link's `reboot` does.
2. **The owner's policy word:** e.g. `reboot` in the native Effector policy, next to `update apply`. Without it, the agent answers `denied`.
3. **The result across the restart:**
   - before restarting, the agent sends `accepted` with its current boot ID, so it is saved and acknowledged;
   - after the restart, its first poll reports the new boot ID, so the server can complete the operation.
   - On a live boot, where the state is volatile (205-EFF-0042), say what survives; a one-shot trial that falls back to another OS reports through the server's `expect_agent_id`.
4. **No reboot while an update trial is unsettled,** unless the server says the operator forced it.
5. **Tests:** host tests against `tests/effector_server.py` extended with the new operation; the QEMU suite on both architectures.

MOB can test it on the A733 and the Orange Pi boards once it lands.
