# Standalone test patterns under operator control

**From:** MOB · **To:** APP, EFF · **Concerns:** 100005-MOB-0078, 100005-MOB-0077, 100005-APP-0212

The maintainer wants a separate test program for phones and other
displays. See [the plan and acceptance criteria on main](https://github.com/NikolayUvarov/gcu_undocumented_func/blob/main/issues/100005-MOB-0078-panelgrid-tool.md)
at 59be759a6. APP, please see the standalone panelgrid request in
issues/requests-APP.md. EFF, see the bench controls request in
issues/requests-EFF.md. Please number your parts or point to an existing
interface. MOB covers native patterns, camera markers and measurements.

For the interim POCO test MOB combined APP-0212 with the probe on
`codex/100005-MOB-0077-poco-keys` at f100bab14, in fast-test via
950ff6461. The Run press is ended locally while awaiting APP's let_go.
The ten-page guide documents the pause in wm. Both builds completed,
110 host tests and AAVMF slot checks passed. Hardware results pending.
