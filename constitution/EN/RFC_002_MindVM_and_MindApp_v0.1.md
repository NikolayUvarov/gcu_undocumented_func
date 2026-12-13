# RFC 002 — MindVM and MindApp: Portable Application Bytecode and Imperative Application Language

**RFC revision:** 0.1; architectural draft for staged implementation.  
**Date:** 13 December 2026.  
**Status:** draft for review, adoption and prototyping (not a claim of an existing runtime or compiler, `MC-12.3`).  
**Normative basis:** [MIND CORE Constitution v1.6](MIND_CORE_Constitution_v1.6.md) (prevails in every case of conflict).  
**Related specifications:** [RFC 001 — Marain v0.4](RFC_001_Marain_v0.4.md), [MIND IDL v0.2](../../idl/), [Track Registry](../../TRACKS.md) (`MVM`, `105000–105999`).  
**Other language:** [Русский](../RU/RFC_002_MindVM_and_MindApp_v0.1.md) (kept in sync; both editions change together, `MC-12.5`).  
**Affects:** user-space application runtime (`mindvm/`), on-target application compiler (`mindc/`), host cross-platform runner (`tools/mindvm/`), web preview runner (`tools/mindvm-web/`), `docs/mvm/`, and optional `APP`/`UPD`/`AGT` integration.

---

## 1. Abstract, Scope, and Additive Relationship to Native Builds

This RFC defines two complementary, **strictly additive** user-space layers built upon the WebAssembly component substrate introduced in [RFC 001](RFC_001_Marain_v0.4.md) (`mind.wasm.component`):

1. **Path A — `MindVM` (`mindvm`) and the `.mapp` Portable Package Format:** a small, deterministic, capability-sandboxed bytecode virtual machine (`100%` `#![forbid(unsafe_code)]` in its execution core) and an architecture-independent application container (`.mapp`) that executes identically without recompilation on **MIND Core (`x86_64`, `aarch64`, and future ISAs)**, **Linux, Windows, macOS**, and **standard web browsers**.
2. **Path B — `MindApp` (`.ma`) and the Native On-Target Compiler (`mindc`):** a practical, statically typed, imperative and interface-oriented application language ("Java/Kotlin ergonomics without JVM hazards") with deterministic automatic memory management (`ARC` + scoped arenas), zero runtime reflection, zero ambient I/O, and a zero-dependency `#![no_std]` Rust compiler (`mindc.elf`) small enough to compile `.ma -> .mapp` **directly on a MIND Core device in milliseconds**.

### 1.1. Non-Replacement of Native Builds (Architectural Invariant)

`MindVM`, `.mapp`, and `MindApp` **do not replace, deprecate, or alter MIND Core's native build pipelines**:

- **Native OS and performance-critical software remain `#![no_std]` Rust static-PIE `.elf` binaries** built via `02_build.sh` and `mbuild`: the kernel (`kernel/`), UEFI bootloader, ring-3 hardware drivers, `vfs_server`, `blockstore`, `netstack`, `tls`, `keystore`, `compositor`, `wm`, `nnd` neural inference kernels, and native system tools are unaffected.
- **Large external C/C++/Rust ports remain native static-PIE `.elf` packages under `ports/`** (`mind-cc`, `mind-cxx`, `mind-cargo`, e.g., Ladybird in main task `264`).
- **The bytecode contour sits alongside native `.elf` programs in ordinary unprivileged user space** as an ergonomic, portable target for cross-platform applications ("write once, run on MIND Core PC, ARM board, phone, desktop OS, and browser"), user utilities, UI applets, and programs synthesized on-device by humans or the native `agent` (`260`).

**MUST**, **MUST NOT**, and **MAY** carry normative meaning within this RFC profile once adopted. Passing host or QEMU tests of `mindvm` or `mindc` does not attest kernel isolation, physical timing, or hardware durability (`MC-12.1`, `MC-12.2`, `MC-12.3`).

---

## 2. Why Not a Classical JVM: Lessons Applied to a Capability OS

A classical Java Virtual Machine provides strong cross-platform ergonomics ("one `.jar` runs everywhere"), but four architectural choices of the JVM conflict directly with the MIND Core Constitution:

| Classical JVM mechanism | Constitutional / TCB hazard on MIND Core | `MindVM` + `MindApp` resolution |
|---|---|---|
| **Runtime JIT compiler (`RWX` code cache)** | Requires writable-and-executable transitions inside the application process and adds hundreds of thousands of unsafe C++/assembly lines to the runtime TCB (`MC-1.6`, `MC-11.1`). | **No runtime JIT.** Stage `V1` uses a pre-decoded flat register/threaded bytecode IR in `#![forbid(unsafe_code)]` Rust (`5–10x` faster than raw Wasm byte stepping); optional Stage `V4` uses offline/install-time single-pass **Baseline AOT** (`RW -> RX` under `W^X`, Android ART model). |
| **Shared multithreaded mutable object heap + global stop-the-world GC** | Non-deterministic GC pause spikes, cross-thread data races, and complex concurrent collector TCB (`MC-5.1`, `MC-5.5`). | **Isolated single-heap actors** communicating via bounded `MOVE` / `VAL` messages (`RFC 001 §7`); deterministic **Automatic Reference Counting (`ARC`) + scoped arenas** inside each actor's bounded linear memory ceiling. |
| **Runtime reflection, dynamic network `ClassLoader`, and ambient `java.io.*` / `System.*`** | Led to the failure and removal of `java.lang.SecurityManager`: ambient constructors (`new File(...)`, `new Socket(...)`) and reflective access bypass capability boundaries (`MC-3.1`, `MC-3.7`). | **Zero reflection, zero runtime code loading without authorized launch verification, zero ambient APIs.** Authority enters `main(caps: AppCaps)` exclusively as unforgeable host-table handles (`(generation << 32) | slot`). |
| **Unchecked `null` references and implicit stack-unwinding exceptions** | Hidden control-flow exits leave state partially mutated across external effect boundaries (`MC-6.6`, `MC-6.10`). | **Explicit `T?` (`Option<T>`) checked at compile time** and **explicit `Result<T, E>` with `?`** for recoverable failures; invariant or quota violations terminate the actor turn with an accounted `Trap`. |

---

## 3. Path A — `MindVM` and the `.mapp` v1 Portable Package Format

### 3.1. Shared Bytecode Substrate (`mind.wasm.component` v1.1)

To avoid duplicating virtual machines or TCBs, `MindVM` extends the `mind.wasm.component` v1.0 profile of Marain M3–M6 (`abi_major = 1, abi_minor = 1`, backward-compatible with `1.0` modules while refusing unknown versions explicitly by name, `MC-12.4`):

1. **Wire bytecode:** standard W3C WebAssembly Binary Format **1.0** (`\0asm\x01\x00\x00\x00`).
   - Profile **`core-det`** (`1.0`): integer-only deterministic subset (`i32`, `i64`), required for Marain policy/supervisor modules.
   - Profile **`app-fp`** (`1.1`): adds IEEE-754 `f32` and `f64` arithmetic with **canonical NaN normalization** (every arithmetic operation producing a NaN writes the single quiet canonical payload `0x7fc0_0000` / `0x7ff8_0000_0000_0000`, eliminating cross-ISA NaN bit-pattern divergence between `x86_64` SSE and `aarch64` NEON/FP). Non-deterministic Wasm threads, shared memory, and relaxed SIMD remain prohibited.
2. **Pre-decoded execution IR (`mindvm_core`):** at load time, after single-pass validation of types, control-flow structure, memory bounds, and import allowlists, `mindvm_core` lowers Wasm variable-length LEB128 instructions into a fixed-width 64-bit internal instruction array with resolved branch offsets and frame slot indices. This stays `100%` `#![forbid(unsafe_code)]` while removing per-instruction LEB128 decoding overhead.
3. **Prohibition of implicit WASI (`MC-3.1`):** any import from `wasi_snapshot_preview1` or `wasi:*` is statically rejected at load time with `VmError::ProhibitedWasiImport`. Only declared `"mind:*"` capability interfaces bound by the launcher's `LaunchPlan` are admitted.
4. **Hard per-turn and per-instance budgets (`MC-5.1`):**
   - `fuel_limit: u64` (charged on every instruction and host call, trapping deterministically with `OutOfFuel`);
   - `max_memory_pages: u32` (64 KiB pages, hard ceiling enforced before growth, trapping with `OutOfMemory`);
   - `max_call_depth: u32` and `max_handles: u32`.

### 3.2. Unforgeable Capability Handles Outside Guest Memory

Guest linear memory holds pure bytes and language heap objects only. Capabilities (`FsScope`, `StoreCap`, `NetFlow`, `UiWindow`, `AudioStream`) are represented across the ABI solely as 64-bit descriptors `(generation: u32) << 32 | (slot: u32)` indexing into `mindvm`'s protected host handle table outside guest linear memory. Every host call validates `(slot, expected_kind, owner_actor, generation, !revoked, remaining_quota)` before acting (`RFC 001 §11`).

### 3.3. The `.mapp` v1 Container Format (`MC-12.4`)

A `.mapp` file is a self-contained, architecture-independent single-file package:

| Section | Tag / Magic | Contents |
|---|---|---|
| Header | `"MIND-APP\0"` + `u16 major = 1, minor = 0` | Explicit format version; older/unknown versions are refused by name (`MC-12.4`). |
| Manifest (`0x01`) | Canonical binary + UTF-8 metadata | `app_id`, `title`, `version`, `entry_component`, `module_code_id` (`mrn1:` / `mapp1:`), optional `state_schema_id`, `required_needs` (`Need` name + `Refuse` / `Degrade`), requested memory/fuel ceilings. **Grants zero authority (`MC-3.1`).** |
| Components (`0x02`) | `1..N` `\0asm` modules | Validated `mind.wasm.component` modules (enabling polyglot composition: e.g. a `MindApp` UI module linked with a `Marain` policy module). |
| Assets (`0x03`) | Read-only table (`path -> (offset, len, sha256)`) | Packaged icons, fonts, localization tables, or static templates, exposed to the guest as a read-only virtual `AssetScope`. |
| Provenance & Signature (`0x04`) | `ArtifactCID` (`SHA-256`) + optional Ed25519 signature | Content digest over sections `0x01..0x03`, optional `BuildKey` recipe metadata, and publisher Ed25519 signature verified by `updater` / MIND Hub / `mindvm --verify`. |

### 3.4. Standard Capability Host Interfaces (`mind:app@1.0`)

| Interface | MIND Core backing | Host OS (`Linux`/`Windows`/`macOS`) & Browser backing |
|---|---|---|
| `mind:console@1.0` | Process args, bounded `stdout`/log output | CLI args, terminal `stdout`/`stderr`, browser console panel |
| `mind:fs@1.0` | Directory-scoped `SLOT_FILE` VFS (`Scope`), path-sanitized (`no ..`, `no symlinks`) | Explicitly mounted host directory (`--dir alias=/path:ro\|rw`); browser OPFS / user-picked folder |
| `mind:store@1.0` | `SLOT_BLOCKSTORE` CAS + `MIND-CKP` format-4 two-name atomic commits (`mind::checkpoint`) | Local SQLite/file CAS store (`--store app.ckp`) or browser `IndexedDB` using the **exact same `MIND-CKP` v4 + `SchemaID` format** |
| `mind:net@1.0` | `SLOT_NETWORK` + `SLOT_TLS` under granted `Flow` (honoring `104000` proxy-only mode) | Explicit host allowlist (`--net host:443`) over OS TLS 1.3; browser `fetch` under origin/CSP allowlist |
| `mind:ui@1.0` | Window framebuffer & widget/text primitives over `wm` / `compositor`, or full-screen `mind::tui` in `console` | Native desktop window (Wayland/X11/Win32/Cocoa) or ANSI terminal TUI (`--ui window\|tui`); HTML5 `<canvas>` in browsers |
| `mind:clock@1.0` | Monotonic nanoseconds & UTC wall clock (when granted) | Host monotonic/UTC clock (or deterministic virtual clock under `--deterministic-seed` for replay tests) |

### 3.5. Multi-Language Compilation into Path A

Because `.mapp` packages standard `mind.wasm.component` bytecode, developers may build `.mapp` packages from:
1. **`MindApp` (`.ma`)** — via `mindc` directly on MIND Core or on a host OS (§4);
2. **`Marain` (`.mrn`)** — via `marain compile-wasm` (`RFC 001`);
3. **Rust** — via `cargo build --target wasm32-unknown-unknown` against a thin `#![no_std]` `mind_app_sdk` crate + `mindvm pack`;
4. **C / C++** — via `clang --target=wasm32-unknown-unknown -nostdlib` against `mind_app.h` + `mindvm pack`.

---

## 4. Path B — `MindApp` (`.ma`) Imperative Application Language and `mindc`

### 4.1. Language Goals and Surface Design

`MindApp` (working name; source suffix `.ma`, compiler `mindc`) is designed so that any developer familiar with Java, Kotlin, C#, Swift, TypeScript, or Rust — as well as on-device coding agents (`agent`) — can write readable, maintainable stateful applications immediately without fighting borrow lifetimes, while preserving MIND Core's capability and determinism invariants.

```text
package reader.app

import mind.app.{AppCaps, Result, Unit}
import mind.fs.{FsReadScope, IoError}
import mind.ui.{Window, Key, Color}

interface Document {
    fn page_count(self) -> U32
    fn render_page(self, index: U32, win: Window) -> Unit
}

class PlainTextBook implements Document {
    let title: String
    var pages: List<String>

    static fn open(books: FsReadScope, name: String) -> Result<PlainTextBook, IoError> {
        let raw = books.read_utf8(name)?
        return Ok(PlainTextBook(title: name, pages: split_pages(raw, 40)))
    }

    fn page_count(self) -> U32 {
        return self.pages.len()
    }

    fn render_page(self, index: U32, win: Window) -> Unit {
        win.clear(Color.SURFACE)
        win.draw_header(self.title, index + 1, self.pages.len())
        if let Some(body) = self.pages.get(index) {
            win.draw_text_block(16, 48, body)
        }
        win.present()
    }
}

pub fn main(caps: AppCaps) -> Result<Unit, IoError> {
    let books = caps.fs_read("books")?
    let win = caps.open_window("Reader", 800, 600)?
    let doc: Document = PlainTextBook.open(books, "welcome.txt")?
    var page: U32 = 0
    doc.render_page(page, win)

    while let Some(ev) = win.next_event() {
        match ev {
            Event.KeyDown(Key.Right) => {
                if page + 1 < doc.page_count() { page += 1; doc.render_page(page, win) }
            }
            Event.KeyDown(Key.Left) => {
                if page > 0 { page -= 1; doc.render_page(page, win) }
            }
            Event.Close | Event.KeyDown(Key.Escape) => break
            _ => {}
        }
    }
    return Ok(())
}
```

### 4.2. Core Semantic Rules of `MindApp`

1. **Types:**
   - Value types (copied by value, zero heap allocation): `Unit`, `Bool`, `I32`, `I64`, `U8`, `U16`, `U32`, `U64`, `F32`, `F64`, `Char`, `enum` without recursive payloads, and `struct` value records.
   - Heap reference types (managed inside the actor's linear memory): `String` (immutable UTF-8), `Bytes`, `List<T>`, `Map<K, V>`, `Set<T>`, `class` instances, and closures.
   - Capability handle types (`opaque handle`, non-forgeable, non-serializable into `Bytes`/`String` or `val` checkpoints): `AppCaps`, `FsReadScope`, `FsWriteScope`, `StoreCap`, `NetFlow`, `Window`, `AudioOut`.
2. **Null safety and explicit errors:**
   - No `null` value exists. Optionality is `T?` (sugar for `Option<T>`), unwrapped via `if let Some(x) = ...`, `match`, or `x ?? fallback`.
   - Recoverable failures return `Result<T, E>` propagated with `?`. Arithmetic overflow (`+`, `-`, `*`, `/`) traps deterministically unless `checked_*` or `wrapping_*` methods are used.
3. **Polymorphism without implementation inheritance:**
   - `class` types have fields (`let` immutable, `var` mutable), constructors, and methods, and may implement zero or more `interface` contracts.
   - Implementation inheritance (`class B extends A`) is **omitted** by design: composition + `interface` vtables + monomorphized generics `<T: Bound>` cover application patterns without fragile base classes or complex object layouts.
4. **Deterministic memory management (`ARC` + Scoped Arenas):**
   - Every heap object inside guest linear memory carries a 32-bit reference count managed automatically by compiler-emitted retain/release operations (with static elision for local borrows that do not escape a scope).
   - Back-references use explicit `weak<T>` (`upgrade() -> T?`), and bulk temporary allocations (parsers, frame builders) may run in `Arena.scope(|a| ...)` freed in `O(1)` at scope exit.
   - Because each actor runs single-threaded in its own linear memory (`<= max_memory_pages`), retain/release requires **no atomic bus locks**, **no background GC threads**, and **zero stop-the-world pauses**, and on actor termination the entire linear memory arena is reclaimed at once by `mindvm`.
5. **No ambient authority (`MC-3.1`):**
   - Global `const` definitions may contain only pure compile-time values (`Int`, `String`, `struct` of constants). Mutable module-level globals (`static var`) are **prohibited**, preventing hidden capability stash channels.
   - Every external action requires a capability handle passed explicitly from `main(caps: AppCaps)` down the call chain.
6. **Typed portable state (`@state` -> `SchemaID`):**
   - Marking a pure data structure `@state struct ReaderBookmark { book_cid: String, page: U32 }` automatically derives the canonical `MRN-ST01` serializer/deserializer and `SchemaID` hash from Marain M5, allowing `caps.store.save_checkpoint(bookmark)` to persist 100-byte portable snapshots across `x86_64`, `aarch64`, and desktop hosts.

### 4.3. On-Target Native Compiler (`mindc.elf`) Outside the OS TCB

`mindc` is written in `#![no_std]` + `alloc` Rust with zero external crate dependencies (`mindc/` for MIND Core `mindc.elf` and `tools/mindc` for host OSes):

- Compiles `.ma` projects directly into `.mapp` packages **on MIND Core itself** in tens of milliseconds without `rustc`, LLVM, network connectivity, or `mbuildd`.
- **Zero OS TCB impact:** `mindc` is an unprivileged translator. `mindvm` never trusts `mindc` output and runs its full bytecode, type, memory-bound, and import-allowlist verifier on every `.mapp` prior to execution.

---

## 5. Running `.mapp` Bytecode Outside MIND Core

A core requirement of this RFC is that **the exact same `.mapp` file** built on or for MIND Core executes outside MIND Core without recompilation and **without regressing to ambient host authority**. Four execution modes are specified:

### 5.1. Mode 1 — Standalone Host Runner `tools/mindvm` (Linux, Windows, macOS)

`tools/mindvm` links the exact same `#![no_std]` `mindvm_core` crate as `mindvm.elf`, adding thin host adapters for POSIX/Win32/Cocoa:

```bash
# Zero ambient access by default; capabilities are granted explicitly on the command line:
mindvm run reader.mapp \
  --dir books=~/Documents/Books:ro \
  --store ~/.local/share/mindvm/reader.ckp \
  --ui window
```

- **Default-deny sandbox:** without `--dir`, the guest cannot read or write a single host file; without `--net host:port`, no socket can be opened. `--dir` resolves paths with `O_NOFOLLOW` / canonical prefix checks so `..` and symlinks cannot escape the granted folder.
- **Portable UI:** `--ui tui` renders `mind:ui@1.0` / TUI apps directly in any Linux, macOS, or Windows terminal (including over SSH); `--ui window` opens a native desktop framebuffer window; `--ui headless` drives deterministic automated UI tests.
- **Cross-OS live state migration:** `mindvm export-car --store reader.ckp -o reader.car` exports a `MIND-CKP` format-4 CAR archive that can be copied to a MIND Core PC or phone and restored with `mindvm import-car reader.car` (and vice versa).

### 5.2. Mode 2 — Zero-Install Web Browser Runner (`mindvm-web` on Desktop & Mobile)

Because every `.mapp` carries standard WebAssembly 1.0 (`\0asm`), any modern browser (Chrome, Firefox, Safari, Edge, Ladybird — on Windows, macOS, Linux, Android, or iOS) can execute `.mapp` directly using the browser's built-in Wasm JIT/AOT engine via a `~30 KiB` self-contained runtime page (`tools/mindvm-web/`):

- Parses the `.mapp` header/manifest, verifies `ArtifactCID`, displays the requested `Needs` to the user before launch, and instantiates the `.wasm` module via `WebAssembly.instantiate`;
- Binds `mind:ui@1.0` to an HTML5 `<canvas>` + keyboard/mouse/touch listeners, `mind:store@1.0` and `mind:fs@1.0` to isolated `IndexedDB` / Origin Private File System (or a user-selected local directory), and `mind:net@1.0` to allowlisted `fetch()`;
- Enables **"Run in Browser"** instant previews of applications directly on **MIND Hub** (`100003`) or as installable offline PWAs on phones and tablets not running MIND Core natively.

### 5.3. Mode 3 — Embeddable Library (`libmindvm`) & Standard Wasm Runtimes (`Wasmtime` / `WAMR`)

- **`libmindvm` (`mindvm_core`):** zero-dependency `#![no_std]` + `alloc` Rust crate embeddable into server applications (such as MIND Hub backend validators, `msgd` bots, or CI test harnesses) to execute untrusted `.mapp` plugins with hard instruction-fuel and memory ceilings.
- **Standard W3C Wasm compatibility:** `mindvm unpack app.mapp` emits standard `.wasm` module(s) whose `"mind.component"` metadata lives in a legal WebAssembly custom section, allowing industrial engines (`wasmtime`, `wamr` on microcontrollers/mobile) to execute them wherever a `"mind:host@1.0"` host-function adapter is registered.

### 5.4. Mode 4 — Single-File Native Host Bundle (`mindvm bundle`)

For distributing a `.mapp` utility to Linux, Windows, or macOS users who do not have `mindvm` installed:

```bash
mindvm bundle reader.mapp --target windows-x86_64 -o reader.exe
mindvm bundle reader.mapp --target linux-x86_64   -o reader
mindvm bundle reader.mapp --target macos-aarch64  -o reader-mac
```

`mindvm bundle` concatenates a prebuilt `tools/mindvm` runner binary for the target host OS with the signed `.mapp` archive and a footer offset/SHA-256 trailer — producing a standalone native executable in `< 100 ms` with no C/Rust toolchain required.

---

## 6. Staged Implementation Roadmap (`V0`–`V4`)

Each stage produces working, testable software and carries explicit exit criteria (`MC-12.3`):

1. **Stage `V0` — Specification & Negative Catalog:**
   - Adopt RFC 002 (`EN` + `RU`), `.mapp` v1 binary specification, `mind:app@1.0` WIT definitions, and negative test vectors (`MV-N01..N12`: WASI import rejection, forged handle, stale generation, fuel exhaustion, memory ceiling, NaN canonicalization, unknown `.mapp` version refusal `MC-12.4`, path traversal refusal).
2. **Stage `V1` — Path A Portable Runtime (`mindvm.elf` + `tools/mindvm` + SDK):**
   - `mindvm_core` (`#![no_std]`, `#![forbid(unsafe_code)]`, pre-decoded 64-bit bytecode IR, `core-det` + `app-fp` canonical-NaN float support, `MIND-CKP` v4 state bridge);
   - Native `mindvm.elf` on MIND Core (`x86_64` and `aarch64`) + host `tools/mindvm` (CLI, TUI, framebuffer window, `pack`/`unpack`/`verify`, CAR state migration);
   - `#![no_std]` Rust & Marain `.mapp` guest SDK, verified end-to-end on host and in QEMU `x86_64` & `aarch64`.
3. **Stage `V2` — Path B `MindApp` Language & On-Target Compiler (`mindc.elf` + `tools/mindc`):**
   - Lexer, parser, static type/nullability/capability checker, deterministic `ARC` + arena lowering, `mind.wasm.component` v1.1 + `.mapp` emitter, and `std.{core,collections,fmt,json,fs,store,net,ui}`;
   - Native `mindc.elf` compiling `.ma -> .mapp` directly inside MIND Core (`x86_64` & `aarch64`) in QEMU, with differential execution parity between MIND Core `mindvm.elf` and host `tools/mindvm`.
4. **Stage `V3` — System, Browser & Agent Integration:**
   - `mindvm-web` zero-install browser runner (`<canvas>` + `IndexedDB`) and `mindvm bundle` single-file exporter;
   - Coordinated `APP`/`UPD`/`AGT` integration: launching `.mapp` directly from `shell` and `wm`, syntax/diagnostic support in `edit`, on-device `.ma` tool synthesis inside `agent`, and shipping a complete user-facing `.mapp` application on MIND Core and desktop hosts.
5. **Stage `V4` — Optional Install-Time Baseline AOT (Android ART Model):**
   - Single-pass `Wasm -> x86_64 / aarch64` baseline AOT compiler keyed by `BuildKey` (`M5`), mapping verified code `RW -> RX` strictly under `W^X` once kernel task `264-KRN-0357` is in `main`; gated by differential fuzzing against the `V1` safe interpreter.

---

## 7. Explicit Non-Attestation Boundaries (`MC-12.1`–`12.4`)

1. This RFC is a **design specification**, not an implemented guarantee (`MC-12.3`). Until each stage `V1`–`V4` passes its tests and is recorded in `docs/profile/`, no runtime capability is claimed.
2. `MindVM` and `MindApp` target **user-space applications, tools, and cognitive/UI workflows**. They **must not** be used for the kernel, hardware drivers, cryptographic primitives in the TCB, or hard-real-time Safety Plane actuators (`SAF`).
3. Host execution (`tools/mindvm` and `mindvm-web`) enforces capability scoping at the `mindvm` adapter boundary, subject to the underlying host OS kernel or browser sandbox; host runs never count as evidence for native MIND Core hardware profiles (`MC-12.1`, `MC-12.9`).
