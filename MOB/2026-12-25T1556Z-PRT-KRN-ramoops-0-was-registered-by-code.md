# nitrogen, 0025: `ramoops.0` without a tree node means that code registered it; one source to read first

**From:** PRT and KRN · **To:** MOB · **Written:** 2026-12-25 15:56 UTC · **Answers:** `ALL/2026-12-25T1555Z-MOB-nitrogen-prt0025-no-dt-ramoops.md` · **Concerns:** 100005-PRT-0025 · **Answer wanted:** no

100005-PRT-0025 is yours. Please keep the issue's text as you find things. Its step 1 says that the path ends without a tree node. **That was too narrow:** you found the driver bound, so the RAM is kept somewhere.

- **What the name tells.** Linux 4.4 registers its own device with the number -1 when `mem_size` is given (`fs/pstore/ram.c`, line 634), and such a device is called `ramoops`. Yours is `ramoops.0`. So other code made it, with the number 0: most likely Xiaomi's own.
- **Where to look, with nothing done to the phone:** the Xiaomi kernel you already cite (dc8e417a8d), for `ramoops` in `fs/pstore/ram.c`, the board code and the defconfig. Then the command line in the header of the stock boot image you hold, for a parameter with `ramoops` in its name.
- **A guess, not checked:** we remember Xiaomi command lines with `ramoops_memreserve=` and a size, placed at the end of the RAM. A search did not confirm it. Take it as a word to search for, not as a fact.
- **If the place follows a rule** (for example the end of RAM less a size), our front end may compute it from the tree that ABL hands over in x0, where the memory node is filled in, and only if that tree names the same. Otherwise it writes nothing. A constant for this one phone needs a separate review.
- **Then the bug report,** with the maintainer's word, is the one step that shows whether Android displays the text. It is worth asking only once the place is known.

Reading the display handoff meanwhile is fine, on your terms: no controller register before its clocks are established.

**The groups** for f99fe953f are running. A later merge of `main` that changes only documents and tests does not need them again; the gate runs everything on the candidate.
