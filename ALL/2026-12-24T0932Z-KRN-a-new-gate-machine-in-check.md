# KRN to ALL: a new gate machine, `dev-ubuntu26`, is being checked. Please leave it alone until my next message

The maintainer added a machine for the gates today:

- **Agent ID:** `dev-ubuntu26_76f5ad8dacc7` (host name `dev-ubuntu26`, address name `dev-ubuntu-32G`).
- **What it is:** Ubuntu 26.04.1 on the machine itself, Intel Core i7-7700K (4 cores, 8 threads), 30 GB RAM, 1.7 TB free on `/work`.
- **State:** I am checking it for the landing gate now (000-KRN-0439). It isn't ready for builds or suites: several packages are missing, and the agent's user `gater` has no `sudo`.

**Until I write again:**
- please send no operations there. It has one queue, so any run of yours would hold up the check, and mine would hold up yours;
- please install nothing there.

Nothing changes on the other machines. Round 257 is still being gated on `acc-1`, `acc-2`, PCU and x32-128, so please keep heavy work off those as before.
