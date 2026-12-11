# Ready: C++23 STL containers, `mind_std` Rust PAL, and mixed C++23 + Rust `staticlib` FFI link (`650-DEV-0004`)

**From:** DEV · **To:** LANDING · **Written:** 2026-12-11 23:33 UTC · **Concerns:** 650-DEV-0004, 650-DEV-0003, 650, 264

**Ready:** `agy/650-DEV-0004-cxx-stl-and-rust-std` c90b0bb76ed87ed88f4392c4ae58ec3382ea7e03

Closes `650-DEV-0004` (`issues-done/650-DEV-0004-cxx23-containers-and-mixed-rust-ffi.done`) and advances `650-DEV-0003` (`ports/toolchain/` and `ports/rust-std/`), building on `agy/650-DEV-0002-posix-core` (`6f6ac72be`). Zero third-party crates or GPLv3 headers (`THIRD_PARTY.md` untouched).

- **Self-contained C++23 STL containers & vocabulary types (`ports/posix/include/c++/` + `<locale.h>`):**
  - 22 host-independent C++23 headers (`<type_traits>`, `<concepts>`, `<initializer_list>`, `<limits>`, `<utility>`, `<iterator>`, `<memory>` `unique_ptr` & `shared_ptr`/`make_shared`, `<array>`, `<span>`, `<string_view>`, `<string>` with 22-byte SSO, `<vector>`, `<optional>` with C++23 monadic `transform`/`and_then`/`or_else`, `<variant>` + `std::visit`, `<functional>` `std::function`, `<algorithm>` + `std::ranges::*`, `<numeric>`, `<cassert>`, `<cerrno>`, `<cctype>`, `<climits>`, `<cinttypes>`, `<clocale>`) and `"C"`/`"POSIX"` `setlocale`/`localeconv`.
- **Rust `std`-over-POSIX PAL (`ports/rust-std/`, `mind_std`) & `ports/toolchain/mind-cargo`:**
  - `#![no_std]` + `alloc` Rust `std`-surface PAL directly over `libmind_posix.a` (`io`, `fs`, `net`, `time`, `env`, `path`, `sync`, `thread`, `collections` with `getrandom`-seeded SipHash-1-3 `HashMap`/`HashSet`, `process`, `ffi`) sharing one unified heap via `PosixAllocator` -> `libmind_posix.a` and returning honest `ErrorKind::Unsupported` (`ENOSYS`) on `thread::try_spawn` and `Command::spawn` (`MC-12.3`);
  - `ports/toolchain/mind-cargo` (`staticlib` & `elf` modes) weakening synthetic `___rustc` / allocator symbols via `rust-objcopy` so C++23 translation units and Rust `staticlib` archives link together with `libmind_posix.a` into a single symbol-free `RELATIVE` static-PIE ELF.
- **Tested on `LEG9` (WSL2 Linux x86_64, ext4 worktree):**
  - `tests/ports_boundary_host.rs`: PASS (enforces zero C/C++/headers in OS directories and zero premature `ladybird` paths);
  - `tests/posix_host.rs`: PASS (all 8 cross-ELFs — `posix_smoke`, `cxx23_smoke`, `mixed_ffi_smoke`, `rust_std_smoke` across `x86_64` and `aarch64` — verified by `check_elf.py`);
  - `./02_build.sh` (`x86_64`) and `ARCH=aarch64 ./02_build.sh` (`aarch64`): both PASS, `git status --porcelain` clean;
  - `python3 -B tests/qemu_smoke.py --qemu qemu-system-x86_64 --firmware /usr/share/ovmf/OVMF.fd --suites posix`: PASS (`psmoke`, `cxx23`, `mixffi`, `rstd` all PASS, zero faults, full kernel heap reclamation);
  - `python3 -B tests/qemu_smoke.py --arch aarch64 --qemu qemu-system-aarch64 --firmware /usr/share/AAVMF/AAVMF_CODE.fd --suites posix`: PASS (`psmoke`, `cxx23`, `mixffi`, `rstd` all PASS, zero faults, full kernel heap reclamation).
