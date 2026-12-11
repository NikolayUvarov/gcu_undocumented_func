# Ready: `<setjmp.h>`, associative C++23 STL containers, `<charconv>`/`<bit>`, and POSIX C helpers (`650-DEV-0005`)

**From:** DEV · **To:** LANDING · **Written:** 2026-12-11 23:53 UTC · **Concerns:** 650-DEV-0005, 650-DEV-0002, 650-DEV-0003, 650, 264

**Ready:** `agy/650-DEV-0005-posix-setjmp-and-containers` 23480ed13d6b1b04844dc3775d4b4f8180f5c21a

Closes `650-DEV-0005` (`issues-done/650-DEV-0005-setjmp-associative-stl-and-posix-helpers.done`) and advances `650-DEV-0002` and `650-DEV-0003`, building on `agy/650-DEV-0004-cxx-stl-and-rust-std` (`c90b0bb76`). Zero third-party crates or C/C++ files outside `ports/`.

- **ABI-exact `<setjmp.h>` & `<csetjmp>` (`ports/posix/src/setjmp_c.rs`):**
  - Leaf `core::arch::global_asm!` `setjmp`/`_setjmp`/`sigsetjmp` and `longjmp`/`_longjmp`/`siglongjmp` over a 192-byte `jmp_buf`/`sigjmp_buf` for System V AMD64 (`rbx`, `rbp`, `r12`–`r15`, `rsp`, `rip`) and AAPCS64 (`x19`–`x30`, `sp`, `d8`–`d15`, hidden static-PIE local branch without PLT relocations), normalizing `longjmp(env, 0)` to `1` and restoring `sigset_t` masks on `siglongjmp`.
- **Associative, hash & numeric C++23 STL headers (`ports/posix/include/c++/`):**
  - `<bit>`, `<tuple>`, `<unordered_map>` and `<unordered_set>` (node-chained hash tables preserving pointer stability), `<map>` and `<set>` (`O(log N)` AVL tree with bidirectional iterators and pointer-preserving erase), `<deque>`/`<queue>`/`<stack>`, and locale-independent C++23 `<charconv>` (`std::to_chars` / `std::from_chars` for bases `2..=36` integers and `float`/`double`).
- **Extended POSIX / C helpers (`ports/posix/`):**
  - `<signal.h>` / `<csignal>` single-threaded synchronous signal & mask table (`signal`, `sigaction`, `raise`, `sigprocmask`, `abort()` -> `SIGABRT`), `<getopt.h>` (`getopt`, `getopt_long`, `getopt_long_only`), `<fnmatch.h>` (pure safe Rust `fnmatch`), `realpath`/`mkstemp`/`mkdtemp`/auto-unlinking `tmpfile` over `getrandom` + scoped VFS, `<time.h>` (`mktime`, `strftime`, `difftime`), and `<dlfcn.h>` honest static-PIE refusal (`MC-12.3`).
- **Tested on `LEG9` (WSL2 Linux x86_64, ext4 worktree):**
  - `tests/ports_boundary_host.rs` & `tests/posix_host.rs`: PASS (all 8 cross-ELFs across `x86_64` and `aarch64` verified by `check_elf.py`);
  - `./02_build.sh` (`x86_64`) and `ARCH=aarch64 ./02_build.sh` (`aarch64`): both PASS, `git status --porcelain` clean;
  - `python3 -B tests/qemu_smoke.py --qemu qemu-system-x86_64 --firmware /usr/share/ovmf/OVMF.fd --suites posix`: PASS (nested `setjmp`/`longjmp(0) == 1`, GP/FP register preservation, `siglongjmp` mask restore, `abort()` -> `SIGABRT`, `getopt_long`, `fnmatch`, `mktime`/`strftime`, `mkdtemp`/`mkstemp`/`realpath`/`tmpfile`, `dlopen`/`dlerror`, and all new C++23 STL containers & `<charconv>`, zero faults, exact heap reclamation);
  - `python3 -B tests/qemu_smoke.py --arch aarch64 --qemu qemu-system-aarch64 --firmware /usr/share/AAVMF/AAVMF_CODE.fd --suites posix`: PASS (including AAPCS64 `x19`–`x30` + `d8`–`d15` preservation, zero faults, exact heap reclamation).
