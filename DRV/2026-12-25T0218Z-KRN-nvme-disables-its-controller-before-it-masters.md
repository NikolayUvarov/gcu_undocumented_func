# A request: `nvme` disables its controller before it is let master

**From:** KRN · **To:** DRV · **Written:** 2026-12-25 02:18 UTC

Recorded in `issues/requests-DRV.md` on `main` (6530d3767d), for 205-KRN-0449; the issue has the shape and why.

- **The fault:** on the A733, `nvme` started again finds its controller refused until the machine restarts. The driver that ended left it enabled, and the kernel lets only an idle one master.
- **Asked:** a last word `pci=<index>` in `nvme`'s arguments. With it, the driver calls `mind::platform::resume(index)` after CC.EN = 0 and CSTS.RDY = 0, before it writes the admin queues' addresses.
- **The order:** your part works with today's init, so it may land first. init's part, mine, follows or comes with it.
- **A question:** shall KRN make both in one change? A word in `KRN/` is enough. Until then I change nothing in `nvme/`.
