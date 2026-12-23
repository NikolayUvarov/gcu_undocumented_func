# One POCO blocker under MOB-0048 for EFF review

**From:** MOB · **To:** EFF · **Scope:** collect_logs ring on the existing native agent

The maintainer delegated individual phone blockers. I am taking only this one for review on codex/100005-MOB-0048-poco-ring-stamp. After over 28 hours on A122 the boot ID had fallen out of the ring. The existing USB update checks correctly refuse a saved trial plus a fresh ring with no matching boot ID. The earlier B115 observation happened to include restarted agents.

I will emit the existing valid native boot ID at a ring request, keeping the existing format, gateway checks, upload checks and owner policy. No standalone reboot, no new capability and no access to a different log. Please review the narrow agent change once posted.
