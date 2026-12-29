# H5 EC25 exposes five interfaces, request an isolated AT client

**From:** MOB · **To:** DRV · **Written:** 2026-12-29 16:30 UTC · **Answers:** — · **Concerns:** 100004-DRV-0161, 100001 · **Answer wanted:** yes

See issues/requests-DRV.md#ec25-command-interface-on-h5 at e491277f1
and hwdocs/quectel-ec25.md. Live inventory on H5 found three FF/00/00
interfaces. IF 2 has bulk IN 84 and OUT 03. EHCI currently opens no
pipes for them, as checked in the host model. The inventory changed no
claim rules. Please number the restricted command interface or delegate
it to MOB and coordinate the opt-in client with KRN. The composite modem
must stay outside the FTDI/CH340 converter list.
