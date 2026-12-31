# Нативный компилятор подмножества Rust на целевой системе и детерминированный компоновщик static-PIE ELF64: `mrc` и `tools/mrc`

**Версия:** 1.0 (2026-12-30) · **Трек:** `DEV` ([TRACKS.md](../../TRACKS.md)), главная задача [650](../../issues/650-building-on-the-target.md) (первый рубеж этапа 4, [650-DEV-0022](../../issues-done/650-DEV-0022-on-target-native-compiler-and-reproducible-elf.done)) · **Английская версия:** [mrc.md](mrc.md) (эталонный текст)

Этап 4 главной задачи [650](../../issues/650-building-on-the-target.md) (*«4. The Rust toolchain»*) определяет первый рубеж нативной компиляции непосредственно внутри MIND Core:

> *«First goal and acceptance: `libmind` and one program built on the target, cross-built tools first. The program runs, and its image is compared with the host's build.»*

`mrc` (`mrc/` внутри MIND Core и `tools/mrc/` на сборочном хосте) реализует этот рубеж как автономный `#![no_std]` + `alloc` (`#![forbid(unsafe_code)]`) нативный компилятор подмножества Rust и детерминированный компоновщик `static-PIE` ELF64 + `PT_NOTE` `MINDREQ2` с кодогенерацией для **`x86_64` и `aarch64`**. Поскольку целевая программа `mrc.elf` и хостовый CLI `tools/mrc` используют один и тот же `#![no_std]` библиотечный крейт компилятора, сборка базового исходного модуля `libmind` (`libmind.rs`) и многофайловой программы на Rust полностью автономно внутри MIND Core порождает **побайтово идентичный `.elf`-образ** (разница `0` байт, одинаковый `SHA-256`, `MC-9.1`) со сборкой на хосте.

---

## Честные границы реализации этапа 4 (`MC-12.1`, `MC-12.2`, `MC-12.3`)

В строгом соответствии с `MC-12.3` (запрет выдавать промежуточный шаг или подмножество за полную гарантию):

- **Что реализовано в `mrc` сейчас (`650-DEV-0022`):**
  - **Полностью автономная компиляция на целевой машине (`MC-3.1`):** `mrc.elf` запрашивает только `REQUEST_CONSOLE | REQUEST_FILES` (`memory: 64` МиБ), **не имеет возможностей `SLOT_NETWORK`, `SLOT_TLS` или `SLOT_SSH`** и не требует сервера `mbuildd`.
  - **Компилируемый из исходного кода базовый модуль `libmind` (`mrc/libmind_core/libmind.rs`):** на целевой системе разбираются, проверяются по типам и компилируются в машинный код `mind::abi` (`ABI_VERSION = 57`), `mind::sys` (системные вызовы через `SyscallMailbox` `int 0x80` / `svc #0`, стартовая проверка `check_abi()` по `MC-11.1`, `uptime_ms`, `clock_ns`, `sleep_ms`, `copy_args`, `stdin_read`, `exit`), `mind::console` (вывод через `SYSCALL_LOG` + зеркалирование 15-байтовыми сообщениями в `SLOT_CONSOLE` + форматирование чисел) и `mind::vfs` (чтение и запись файлов `read_file` / `write_file` по протоколу `mind:vfs@2` с обязательным отзывом буферной возможности `CAP_REVOKE` `MC-2.6` и занулением буфера перед `SYSCALL_FREE`).
  - **Многофайловое подмножество Rust:** `#![no_std]`, `#![no_main]`, встроенные `mod name { ... }` и файловые модули `mod name;`, импорты `use path::item;` / `use path::*;`, `mind::request!(...)`, `mind::about!(...)`, константные выражения `const`, структуры `struct` и ссылки `&` / `&mut`, массивы фиксированной длины `[T; N]`, байтовые и строковые срезы (`&[u8]`, `&mut [u8]`, `&str`) с проверкой границ во время выполнения (`MRC PANIC` + код выхода `101`), рекурсивные функции `fn`, `let` / `let mut`, `if` / `else`, `while`, `loop`, `break`, `continue`, `return`, знаковая и беззнаковая целочисленная арифметика (`u8`, `u16`, `u32`, `u64`, `usize`, `i32`, `i64`, `isize`) с защитой от деления на ноль, побитовые операции, ленивые `&&` / `||` и приведения `as`.
  - **Детерминированный `static-PIE` ELF64 + `PT_NOTE` `MINDREQ2` (`MC-3.3`, `MC-9.1`):** полностью позиционно-независимый PC-relative машинный код (`ET_DYN`, непересекающиеся выровненные по 4 КиБ сегменты `PT_LOAD` со строгим соблюдением `W^X` `R--` / `R-X` / `RW-`, неисполняемый стек `PT_GNU_STACK` 256 КиБ, 40-байтовая заметка `PT_NOTE` `MIND\0` `MINDREQ2`, секция `.mind_about` и обход ошибки Cortex-A53 erratum 843419 на границах страниц `0xFF8`/`0xFFC` для `aarch64`, проверяемый `scripts/check_a53.py`).
- **Чем `mrc` НЕ является (`MC-12.3`):**
  - `mrc` — это **не** полный апстримный компилятор `rustc` и не `cargo`. Он не включает обобщённые типы (generics), типажи (traits), проверку времён жизни borrow checker, замыкания, процедурные макросы и раскрутку стека DWARF, а также компилирует автономный базовый модуль `libmind.rs`, а не весь 190-модульный крейт `libmind/` с внешними зависимостями.
  - Запуск полного `rustc` (`rustc + LLVM + ld.lld` или `rustc + rustc_codegen_cranelift`) и `cargo` непосредственно на MIND Core остаётся предметом следующих шагов этапов 4–5 и требует квот памяти задачи свыше текущих `APP_MEMORY_MAX = 1024 МиБ`, постоянного раздела данных ([211](../../issues/211-intel-pc-from-a-sata-ssd.md)) на несколько гигабайт под sysroot и кэш крейтов, а также многопроцессного драйвера `cargo` через `posix_spawn` поверх `ports/posix/`. Подробная инженерная оценка трёх путей этапа 4 зафиксирована в [knowledge/64-stage4-on-target-rust-compiler-and-reproducible-elf.md](../../knowledge/64-stage4-on-target-rust-compiler-and-reproducible-elf.md).

---

## Использование из командной строки (одинаково в MIND Core и на хосте)

### 1. Сводка состояния и проверка офлайн-полномочий

```text
MIND> mrc
MRC: READY ABI=57 DEFAULT_ARCH=x86_64 OFFLINE=true (SLOT_NETWORK EMPTY)
MRC: COMMANDS: build, inspect, dump-libmind (mrc --help for options)
```

### 2. Извлечение `libmind.rs` и сборка многофайловой программы внутри MIND Core

```text
MIND> mrc dump-libmind -o ram:src/libmind.rs
MIND> edit ram:src/math.rs
MIND> edit ram:src/app.rs
MIND> mrc build --lib ram:src/libmind.rs ram:src/app.rs ram:src/math.rs -o ram:out/app.elf
MIND> mrc inspect ram:out/app.elf
MIND> sha256 < ram:out/app.elf
MIND> run ram:out/app.elf hello-stage4
```

- Без ключа `--lib` используется идентичный встроенный модуль `LIBMIND_CORE_SOURCE`; с ключом `--no-prelude` код собирается без `mind::*`.
- Ключ `--arch x86_64` или `--arch aarch64` явно задаёт целевую архитектуру (обе архитектуры поддерживают кросс-компиляцию друг в друга как на хосте, так и внутри MIND Core).

### 3. Сборка и побайтовое сравнение на хосте (`tools/mrc`)

```bash
cargo run --release --manifest-path tools/mrc/Cargo.toml -- \
    dump-libmind -o /tmp/libmind.rs

cargo run --release --manifest-path tools/mrc/Cargo.toml -- \
    build --arch x86_64 --lib /tmp/libmind.rs app.rs math.rs -o /tmp/app-x86_64.elf

cargo run --release --manifest-path tools/mrc/Cargo.toml -- \
    build --arch aarch64 --lib /tmp/libmind.rs app.rs math.rs -o /tmp/app-aarch64.elf

sha256sum /tmp/app-x86_64.elf /tmp/app-aarch64.elf
```

Поскольку `mrc` не записывает в выходной ELF пути к файлам, временные метки, адреса указателей или порядок хеш-таблиц (используется только `BTreeMap`), `/tmp/app-<arch>.elf` на хосте и `ram:out/app.elf`, собранный внутри MIND Core, имеют одинаковый размер в байтах и идентичный `SHA-256` (`MC-9.1`).

---

## Свидетельства проверки (`MC-12.1`, `MC-12.2`)

- **Хостовые тесты:**
  - `tests/mrc_host.rs`: компиляция для `x86_64` и `aarch64` программ `hello` и многофайловой связки `libmind.rs + app.rs + math.rs`, проверка `W^X` (`MC-3.3`), проверка `PT_NOTE` `MINDREQ2` и `.mind_about` через `libmind::elf_requests`, побайтовая воспроизводимость между хостовыми путями и путями VFS (`MC-9.1`), проверка `> 12 КиБ` многостраничного `.text` на `aarch64` скриптом `scripts/check_a53.py` (`000-KRN-0454`) и 16 проверок отказов на некорректном исходном коде и повреждённых ELF (`MINDREQ1` `MC-12.4`, `W+X` `MC-3.3`).
  - `tools/mrc/tests/cli.rs`: проверка CLI `dump-libmind`, побайтового совпадения `--lib` и встроенного `libmind` на обеих архитектурах и `mrc inspect`.
- **Сквозной прогон в QEMU (`tests/qemu_smoke.py --suites mrc` на 4 CPU `x86_64` и `aarch64`):** загрузка полностью изолированной от сети виртуальной машины MIND Core (`-nic none`), проверка `SLOT_NETWORK EMPTY` и диагностики ошибок на целевой системе, запись `ram:src/libmind.rs` (`15 885` Б, SHA-256 `bf226d80f6f61e03d9c3b2c92a5505cffec9bd5e796b93c4935750ca8b440e2e`), офлайн-сборка `libmind.rs + app.rs + math.rs` в нативный и кросс-архитектурный `.elf` (`x86_64`: `41 464` Б, SHA-256 `6763e277b1cb9e183373917d5a13c85d1db569dbc54caf06329d8fc5baa65702`; `aarch64`: `45 560` Б, SHA-256 `b2b4e39e10ddb4bcba59feb6787683975a5fd80f2dd1e9c266d4795a1a234ecb`), сверка побайтового совпадения `SHA-256` (разница `0` байт) со сборкой `tools/mrc` на хосте и живой запуск собранного на цели `ram:out/app.elf` через `shell` и `loader` (`ABI=57`, аргументы командной строки, чтение/запись VFS по `mind:vfs@2`, `uptime_ms`, код выхода `0`, `0` сбоев в `faults`).
- Результаты тестов являются свидетельством только для проверенных конфигураций, а не доказательством (`MC-12.1`, `MC-12.2`, `MC-12.9`).
