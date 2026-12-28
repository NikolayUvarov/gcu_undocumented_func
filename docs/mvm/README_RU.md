# MindVM, `.mapp` v1, `MindApp` (`.ma`) и `mindvm-web` — Спецификация (Этапы V0–V3)

**Редакция спецификации:** 1.1 (`105000-MVM-0001`..`0006`, этапы `V0`–`V3`).  
**Нормативная основа:** [Конституция MIND CORE v1.6](../../constitution/RU/MIND_CORE_Constitution_v1.6.md), [RFC 002 — MindVM и MindApp v0.1](../../constitution/RU/RFC_002_MindVM_and_MindApp_v0.1.md), [RFC 001 — Marain v0.4](../../constitution/RU/RFC_001_Marain_v0.4.md).  
**Другой язык:** [English](README.md) (поддерживаются строго синхронно; обе редакции меняются вместе, `MC-12.5`).

---

## 1. Область применения и строго дополнительная роль рядом с нативными `.elf`-сборками

`MindVM` (`mindvm.elf` внутри MIND Core, `tools/mindvm` на Linux/Windows/macOS, `tools/mindvm-web` в веб-браузерах и Node.js), формат пакетов `.mapp` v1 и нативный компилятор языка `MindApp` (`.ma`) (`mindc.elf` и `tools/mindvm compile`) реализуют **Путь А** и **Путь Б** из [RFC 002](../../constitution/RU/RFC_002_MindVM_and_MindApp_v0.1.md):

- **Строго дополнительный контур (`RFC 002 §1.1`):** нативные `#![no_std]` Rust static-PIE `.elf`-сборки (`02_build.sh`, `scripts/build_aarch64.sh`, `mbuild`) и внешние порты в `ports/` остаются полностью неизменными по своей роли, TCB и сборочным конвейерам.
- **Непривилегированное пользовательское пространство (`MC-3.1`, `MC-11.1`):** `mindvm.elf` и `mindc.elf` исполняются как обычные непривилегированные программы пользовательского пространства MIND Core (`x86_64` и `aarch64`). Компилятор `mindc.elf` запрашивает только `REQUEST_CONSOLE | REQUEST_FILES | REQUEST_OWN` (`MINDREQ2`, 32 МБ) и не обладает полномочиями сети, сокетов, TLS, хранилища блоков, оконного менеджера или оболочки.
- **100% безопасное ядро исполнения и компиляции:** общее ядро виртуальной машины и компилятора `mindc` (`mindvm/src/`) написано на `#![no_std]` + `alloc`, `#![forbid(unsafe_code)]`, не использует сторонних крейтов и не применяет runtime-JIT на MIND Core (страницы `RWX` никогда не создаются).

---

## 2. Переносимый бинарный контейнер `.mapp` v1 (`MC-12.4`)

Все многобайтовые целые числа в `.mapp` v1 записываются в порядке **little-endian (`LE`)**. Строки (`str`) и байтовые массивы (`bytes`) кодируются как `[len: u32 LE][payload: len байт]`. Любые лишние байты после последней секции детерминированно отвергаются.

### 2.1. Фиксированный заголовок (17 байт)

| Смещение | Поле | Тип | Значение / правило |
|---|---|---|---|
| `0..9` | `magic` | `[u8; 9]` | `"MIND-APP\0"` (`[0x4d, 0x49, 0x4e, 0x44, 0x2d, 0x41, 0x50, 0x50, 0x00]`) |
| `9..11` | `major` | `u16 LE` | `1` |
| `11..13` | `minor` | `u16 LE` | `0` |
| `13..17` | `section_count` | `u32 LE` | `4` (секции `0x01`, `0x02`, `0x03`, `0x04` строго по возрастанию) |

**Явный отказ на чужую версию (`MC-12.4`):** Любой контейнер с сигнатурой `"MIND-APP\0"`, у которого пара `(major, minor)` отличается от `(1, 0)`, отвергается до разбора секций с явным указанием отвергнутой версии:

```text
mapp refused: .mapp version <major>.<minor> is unsupported; expected 1.0 (MC-12.4)
```

Каждая секция оформляется как `[tag: u8][section_len: u32 LE][payload: section_len байт]`. Повторяющиеся, пропущенные или нарушающие порядок теги отвергаются.

### 2.2. Секция `0x01` — Канонический манифест (ноль полномочий, `MC-3.1`)

Манифест описывает идентификатор пакета, потолки ресурсов и логические потребности (`Needs`). **Манифест не даёт никаких прав (`MC-3.1`)**: каждое полномочие должно быть явно выдано планом запуска `LaunchPlan`.

| Поле | Кодирование | Границы и инварианты |
|---|---|---|
| `app_id` | `str` | `1..=32` ASCII-символа из `[A-Za-z0-9._-]` (совместимо с `checkpoint::Names::of`) |
| `title` | `str` | `1..=128` байт корректного UTF-8 |
| `version` | `str` | `1..=32` байта печатных ASCII-символов (`0x21..=0x7e`) |
| `entry_component` | `str` | `1..=64` байта; обязан совпадать с именем компонента из секции `0x02` |
| `entry_export` | `str` | `1..=64` байта; имя экспортируемой точки входа (по умолчанию `"mind_main"`) |
| `module_code_id` | `str` | `mapp1:<64-hex>` или `mrn1:<64-hex>` |
| `has_state_schema` | `u8` | `0` (без хранимого состояния) или `1` (типизированное состояние) |
| `state_schema_ver` | `u16 LE` (если `has_state_schema == 1`) | Ненулевая версия схемы (`>= 1`), проверяемая `MIND-CKP` v4 |
| `state_schema_id` | `str` (если `has_state_schema == 1`) | Контентно-адресуемый `SchemaID` (`mrn1:<64-hex>` или `mapp1:<64-hex>`) |
| `max_memory_pages` | `u32 LE` | `1..=1024` страницы WebAssembly по 64 КБ (`64 КБ .. 64 МБ`) |
| `fuel_limit` | `u64 LE` | `>= 1` максимум единиц топлива инструкций/хост-вызовов на шаг |
| `required_needs` | `u32 LE` (`0..=8`), затем записи `Need` | Каждая запись `Need`: `binding: str` (`1..=32`), `interface: str` (`1..=32`), `major: u8`, `resource: str` (`1..=32`), `mode: u8` (`0 = Refuse`, `1 = Degrade`). Имена `binding` уникальны. |

### 2.3. Секция `0x02` — Компоненты (`1..=16` проверенных модулей `\0asm`)

- `component_count: u32 LE` (`1..=16`).
- Каждая запись: `[name: str (1..=64)][wasm_bytes: bytes]`.
- Имена компонентов уникальны, `entry_component` обязан присутствовать, а каждый модуль `wasm_bytes` проходит однопроходную валидацию `mind.wasm.component` v1.0 или v1.1 (§3).

### 2.4. Секция `0x03` — Таблица ресурсов только для чтения `AssetScope` (`0..=256` файлов)

- `asset_count: u32 LE` (`0..=256`).
- Записи строго отсортированы лексикографически по байтам UTF-8 поля `path` (без дубликатов).
- Каждая запись: `[path: str (1..=128)][sha256: [u8; 32]][data: bytes]`.
- Каждый `path` обязан быть нормализованным относительным путём: непустые сегменты через одиночный `/`, без начального и конечного `/`, без сегментов `.` и `..`, без `\` и управляющих/NUL-символов.
- При разборе пакета `SHA-256(data)` пересчитывается для каждого ресурса и сверяется с `sha256`.

### 2.5. Секция `0x04` — Происхождение и подпись издателя (`ArtifactCID` + Ed25519)

- `artifact_cid: [u8; 32]`:
  `SHA-256("MIND-APP-CID-v1\0" || header_bytes[0..17] || framed_section_0x01 || framed_section_0x02 || framed_section_0x03)`.
- `build_key: str` (`0..=256` байт — опциональная строка рецепта сборки).
- `signature_mode: u8`:
  - `0` = неподписанный пакет (`0` дополнительных байт);
  - `1` = подпись издателя Ed25519: `pubkey: [u8; 32]` + `signature: [u8; 64]`, подписывающая `"MIND-APP-SIG-v1\0" || artifact_cid || (build_key.len() as u32 LE) || build_key_bytes` по RFC 8032 Ed25519.
- При `signature_mode == 1` (а также при передаче `--pubkey <hex>` в `mindvm verify` / `mindvm run`) любое несовпадение `artifact_cid` или `signature` приводит к отказу до инстанцирования модуля (`MV-N04`).

### 2.6. Трейлер автономного исполняемого файла для хост-ОС (`"MIND-BUNDLE\0"`)

Команда `tools/mindvm bundle <pkg.mapp> -o <executable>` дописывает в конец бинарника раннера проверенный пакет `.mapp` и фиксированный 60-байтный трейлер:

```text
[байты бинарника раннера][байты .mapp v1][mapp_offset: u64 LE][mapp_len: u64 LE][mapp_sha256: [u8; 32]][magic: "MIND-BUNDLE\0" (12 байт)]
```

При старте `tools/mindvm` проверяет последние 60 байт `std::env::current_exe()`. При наличии `"MIND-BUNDLE\0"` раннер сверяет `mapp_offset`, `mapp_len` и `SHA-256` встроенного пакета `.mapp`, после чего исполняет его в той же песочнице «запрещено всё, что не выдано».

---

## 3. Байт-кодовый фундамент (`mind.wasm.component` v1.1) и преддекодированный 64-битный IR

### 3.1. Пользовательская секция компонента и профили

Каждый модуль `.wasm` внутри `.mapp` является стандартным бинарным модулем W3C WebAssembly 1.0 (`\0asm\x01\x00\x00\x00`) с пользовательской секцией `"mind.component"`, начинающейся с:

- `magic`: `"mind.wasm.component\0"` (20 байт)
- `abi_major: u16 LE = 1`, `abi_minor: u16 LE` из `{0, 1}`
- `idl_major: u16 LE = 0`, `idl_minor: u16 LE = 2`

Любые иные версии `abi_major.abi_minor` или `idl_major.idl_minor` отвергаются с явным указанием номера версии (`MC-12.4`).

| Профиль | Версия | Типы значений | Правила |
|---|---|---|---|
| `core-det` | `1.0` | `i32` (`0x7f`), `i64` (`0x7e`) | 100% совместимость с `marain compile-wasm` (`RFC 001` M3). Типы и инструкции с плавающей точкой статически отвергаются. |
| `app-fp` | `1.1` | `i32`, `i64`, `f32` (`0x7d`), `f64` (`0x7c`) | Добавляет операции IEEE-754 (`const`, `load`/`store`, `abs`, `neg`, `ceil`, `floor`, `trunc`, `nearest`, `sqrt`, `add`, `sub`, `mul`, `div`, `min`, `max`, `copysign`, сравнения, конвертации int/float, `reinterpret`) с **канонизацией тихого NaN**. |

**Правило канонического тихого NaN (`app-fp` `1.1`):** Каждая операция с плавающей точкой, чей результат удовлетворяет `is_nan()`, записывает единственный канонический битовый шаблон тихого NaN:
- `f32`: `0x7fc0_0000`
- `f64`: `0x7ff8_0000_0000_0000`

Это полностью исключает расхождение знака и payload NaN между `x86_64` SSE, `aarch64` NEON/FP и программной эмуляцией soft-float.

**Запрет неявного WASI (`MC-3.1`):** Любой импорт из модуля `"wasi_snapshot_preview1"` или любого модуля с префиксом `"wasi:"` / `"wasi_"` статически отвергается при валидации с ошибкой `VmError::ProhibitedWasiImport` (`MV-N01`). Любой импорт вне белого списка `mind:app@1.0` / `mind:host@1.0` отвергается с `VmError::UnknownImport` (`MV-N02`).

### 3.2. Преддекодированное 64-битное внутреннее представление (`FastOp`)

При загрузке модуля `mindvm_core` за один проход проверяет типы, структурный поток управления, границы памяти и импорты, одновременно переводя инструкции WebAssembly переменной длины (LEB128) в плоский массив 8-байтных (`64-битных`) команд `FastOp`:

```rust
#[repr(C)]
pub struct FastOp {
    pub op: u8,    // Преддекодированный внутренний код операции
    pub flags: u8, // Флаги выравнивания / арности / памяти
    pub aux: u16,  // Предвычисленная высота стека в точке перехода и бит арности
    pub imm: u32,  // Целевой индекс PC, смещение локального слота, индекс пула или константа i32/f32
}
```

Структурные маркеры (`block`, `loop`, внутренние `end`) устраняются при трансляции; `if`, `else`, `br`, `br_if` и `br_table` содержат готовые индексы переходов `pc` и целевую высоту стека операндов, благодаря чему цикл исполнения работает без декодирования LEB128 и без стека меток блоков во время выполнения.

---

## 4. Системные capability-интерфейсы (`mind:app@1.0`)

Полномочия никогда не хранятся в линейной памяти гостя. Через границу Wasm ABI каждое полномочие передаётся как непрозрачный `i64` вида `(generation: u32) << 32 | (slot: u32)`, адресующий запись в защищённой таблице `HostCapTable` вне памяти гостя (`generation >= 1`).

Каждый хост-вызов проверяет `(slot, occupied, generation, owner_actor, !revoked, expected_kind, remaining_quota)` до выполнения действия. Нарушения целостности дескрипторов (`MV-N05`..`MV-N08`) немедленно завершают шаг ловушкой (`Trap`); штатные отказы предметной области (`..` в пути, запись в `:ro`, отсутствие файла, невыданный `Need` в режиме `Degrade`) возвращают отрицательные коды (`< 0`):

- `ERR_INVALID = -1`
- `ERR_DENIED = -2`
- `ERR_NOT_FOUND = -3`
- `ERR_READ_ONLY = -4`
- `ERR_PATH_TRAVERSAL = -5`
- `ERR_TOO_LARGE = -6`
- `ERR_STATE = -7`
- `ERR_FENCED = -8`
- `ERR_IO = -9`

### 4.1. Сводка WIT-интерфейсов (`mind:app@1.0`)

```wit
package mind:app@1.0;

interface caps {
    // Точка входа, экспортируемая гостем: `mind_main(app_caps: s64) -> s32`
    // Закрывает дескриптор полномочия и увеличивает поколение `generation` слота.
    cap-close: func(handle: s64) -> s32;
}

interface console {
    log: func(caps: s64, ptr: s32, len: s32) -> s32;
    arg-count: func(caps: s64) -> s32;
    arg-read: func(caps: s64, index: s32, dst-ptr: s32, dst-cap: s32) -> s32;
}

interface fs {
    // Открывает примонтированный каталог (`writable = 0` -> FsReadScope, `1` -> FsWriteScope).
    scope-open: func(caps: s64, alias-ptr: s32, alias-len: s32, writable: s32) -> s64;
    // Читает встроенный ресурс только для чтения из секции 0x03 `.mapp` (`AssetScope`).
    asset-read: func(caps: s64, path-ptr: s32, path-len: s32, dst-ptr: s32, dst-cap: s32) -> s32;
    read-file: func(scope: s64, path-ptr: s32, path-len: s32, dst-ptr: s32, dst-cap: s32) -> s32;
    write-file: func(scope: s64, path-ptr: s32, path-len: s32, src-ptr: s32, src-len: s32) -> s32;
    list-dir: func(scope: s64, path-ptr: s32, path-len: s32, dst-ptr: s32, dst-cap: s32) -> s32;
}

interface store {
    open: func(caps: s64) -> s64;
    load-state: func(store: s64, dst-ptr: s32, dst-cap: s32) -> s32;
    save-state: func(store: s64, src-ptr: s32, src-len: s32) -> s32;
    epoch: func(store: s64) -> s64;
}

interface ui {
    open-window: func(caps: s64, title-ptr: s32, title-len: s32, width: s32, height: s32) -> s64;
    clear: func(win: s64, rgb: s32) -> s32;
    fill-rect: func(win: s64, x: s32, y: s32, w: s32, h: s32, rgb: s32) -> s32;
    draw-text: func(win: s64, x: s32, y: s32, text-ptr: s32, text-len: s32, rgb: s32) -> s32;
    present: func(win: s64) -> s32;
    poll-event: func(win: s64) -> s64;
}

interface net {
    connect: func(caps: s64, host-ptr: s32, host-len: s32, port: s32) -> s64;
    send: func(flow: s64, src-ptr: s32, src-len: s32) -> s32;
    recv: func(flow: s64, dst-ptr: s32, dst-cap: s32) -> s32;
}

interface clock {
    monotonic-ns: func(caps: s64) -> s64;
    wall-utc-s: func(caps: s64) -> s64;
}
```

На уровне таблицы импортов Wasm используются имена модулей `"mind:app@1.0"`, `"mind:console@1.0"`, `"mind:fs@1.0"`, `"mind:store@1.0"`, `"mind:ui@1.0"`, `"mind:net@1.0"` и `"mind:clock@1.0"` с именами функций в `snake_case` (`cap_close`, `log`, `arg_count`, `arg_read`, `scope_open`, `asset_read`, `read_file`, `write_file`, `list_dir`, `open`, `load_state`, `save_state`, `epoch`, `open_window`, `clear`, `fill_rect`, `draw_text`, `present`, `poll_event`, `connect`, `send`, `recv`, `monotonic_ns`, `wall_utc_s`), а также `"mind:host@1.0"` для компонентов Marain профиля `core-det` `1.0`.

### 4.2. Переносимые снимки состояния (`MIND-CKP` формата 4 + `MRN-ST01` + CAR v1)

При фиксации состояния через `mind:store@1.0::save_state`:
1. Сырые бинарники Wasm (`\0asm`) и дампы линейной памяти (`WASM-MEM`) отвергаются (`MC-6.10`).
2. Полезные данные упаковываются в канонический типизированный блок `MRN-ST01` с заголовком `state_schema_ver`, `state_schema_id` и `module_code_id`.
3. Манифест `libmind::checkpoint::Manifest` (`"MIND-CKP"`, `FORMAT = 4`) записывает `contract = app_id`, `contract_version = 1`, `schema = state_schema_ver`, `epoch = from + 1`, `sequence`, `state = Cid::raw(mrn_st01)` и описания `Need` пакета (никогда не сохраняя живые полномочия, `MC-6.11`).
4. Оба имени `checkpoint/<store_name>` и `checkpoint/<store_name>/state` публикуются атомарно одной операцией compare-and-swap от эпохи `from` (защита от устаревших экземпляров `MC-6.12`).
5. Команды `mindvm export-car` и `mindvm import-car` выгружают и проверяют оба именованных корня в стандартном формате `libmind::car` (CAR v1), обеспечивая бесшовную миграцию состояния между Linux/Windows/macOS (`tools/mindvm`) и системным `SLOT_BLOCKSTORE` внутри MIND Core (`mindvm.elf`) на `x86_64` и `aarch64`.

---

## 5. Каталог негативных проверок (`MV-N01`..`MV-N12`)

Каждая реализация (`mindvm.elf` через `mindvm check` и хостовый `tools/mindvm` через `tests/mindvm_host.rs`) обязана детерминированно отвергать или перехватывать все двенадцать негативных векторов:

| Вектор | Атака / ошибочное условие | Ожидаемый детерминированный отказ / Trap | Статья |
|---|---|---|---|
| `MV-N01` | Неявный импорт WASI (`wasi_snapshot_preview1::fd_write` или `wasi:io/streams`) | Отказ при загрузке `VmError::ProhibitedWasiImport` | `MC-3.1` |
| `MV-N02` | Неизвестный или неразрешённый импорт (`env::system` или `mind:unknown@9.0::op`) | Отказ при загрузке `VmError::UnknownImport` | `MC-3.1` |
| `MV-N03` | Неверная сигнатура `.mapp` или неподдерживаемая версия (`0.9`, `2.0`) | Отказ разбора с указанием отвергнутой версии (`MappError::UnsupportedVersion`, `MC-12.4`) | `MC-12.4` |
| `MV-N04` | Искажённый байт `ArtifactCID` либо повреждённая подпись Ed25519 / чужой ключ | Отказ до запуска `MappError::ArtifactCidMismatch` / `InvalidSignature` | `MC-9.2` |
| `MV-N05` | Гость передаёт поддельный дескриптор полномочия (`gen == 0` или невыделенный слот) | Ловушка шага `VmTrap::ForgedHandle` | `MC-3.1` |
| `MV-N06` | Гость передаёт валидный дескриптор чужого типа (`UiWindow` в `mind:fs@1.0::read_file`) | Ловушка шага `VmTrap::KindMismatch` | `MC-3.7` |
| `MV-N07` | Повторное использование закрытого дескриптора после `cap_close` (включая ABA на `gen + 1`) | Ловушка шага `VmTrap::StaleGeneration` | `MC-3.4` |
| `MV-N08` | Вызов полномочия, отозванного хостом во время работы (`HostCapTable::revoke`) | Ловушка шага `VmTrap::RevokedCapability` | `MC-3.5` |
| `MV-N09` | Бесконечный цикл гостя с превышением `fuel_limit` | Детерминированная ловушка `VmTrap::OutOfFuel` ровно на границе бюджета | `MC-5.1` |
| `MV-N10` | Расширение `memory.grow` сверх потолка `max_memory_pages` манифеста или `LaunchPlan` | Детерминированный отказ / ловушка потолка памяти `VmTrap::OutOfMemory` | `MC-5.1` |
| `MV-N11` | Глубокая рекурсия сверх лимита `max_call_depth` | Ловушка `VmTrap::StackOverflow` (без переполнения нативного стека потока) | `MC-5.1` |
| `MV-N12` | Выход из каталога (`../`, `/abs`, `\`, симлинк на хосте) или запись в `:ro` область VFS | Детерминированный отказ `ERR_PATH_TRAVERSAL` / `ERR_READ_ONLY` | `MC-3.1` |

---

## 6. Этап V2 — Императивный язык `MindApp` (`.ma`) и компилятор на устройстве `mindc` (`105000-MVM-0005`)

Модуль `mindvm/src/mindc/` реализует детерминированный компилятор (`#![no_std]`, `#![forbid(unsafe_code)]`, ноль сторонних крейтов), побайтово единый между нативным `mindc.elf` внутри MIND Core (`x86_64` и `aarch64`) и командами `tools/mindvm compile` / `check-ma` на Linux, Windows и macOS.

### 6.1. Заголовок программы, многофайловые модули и явные декларации полномочий (`MC-3.1`)

Корневой модуль `.ma` объявляет паспорт пакета, относительные импорты модулей и все категории используемых полномочий:

```text
app "mind.demo.dashboard" version 1
title "MindApp Portable Dashboard"
fuel 1500000
memory_pages 8

import "theme.ma"

require console
require files "docs" ro
require files "out" rw
require store
require ui
```

- **Отсутствие скрытых полномочий (`MC-3.1`):** Любой вызов `std::{console,fs,ckp,ui,net,clock}::*` без соответствующей декларации `require` в корневом модуле отвергается на этапе компиляции (`MC-N01`) с точной диагностикой `файл:строка:столбец`. Каждая декларация `require` транслируется напрямую в записи `MappNeed` секции `0x01` `.mapp` (`Refuse`, либо `Degrade` при модификаторе `optional`).
- **Запрет изменяемых глобальных переменных (`MC-N02`):** Объявления `static` / `var` на уровне модуля запрещены (`MC-3.1`); допускаются только вычислимые на этапе компиляции константы `const` и явная структура состояния `@state(version = <v>) struct`.
- **Детерминированная сборка многофайловых программ:** Относительные директивы `import "<path>.ma"` отвергают `..`, начальный `/` и `\`, обнаруживают циклы импорта и порождают идентичный байт-код независимо от ОС сборки.

### 6.2. Система типов, конечный детерминизм и вычисление `SchemaID` для `@state`

- **Значимые и буферные типы:** `i32`, `i64`, `f32`, `f64`, `bool`, `str` (срез UTF-8), `bytes` (байтовый срез), `[u8; N]` (фиксированный буфер в кадре стека с проверкой границ индексации и методами `.slice(lo, hi)` / `.as_str(len)`), значимые структуры `struct` и непрозрачные дескрипторы полномочий (`AppCaps`, `DirRo`, `DirRw`, `Store`, `Window`, `NetFlow`).
- **Неизменяемость по умолчанию (`MC-N05`):** Связывания `let` неизменяемы; запись (`=`, `+=`, `-=`, `*=`, `/=`, изменение полей и `buf[i] = byte`) требует `let mut`.
- **Конечная глубина стека вызовов (`MC-N04`, `MC-5.1`):** Прямая и взаимная рекурсия (`f -> g -> f`) статически отвергается проверкой циклов графа вызовов, что гарантирует статически ограниченный размер кадров в линейной памяти.
- **Типизированное хранимое состояние (`MC-N03`, `MC-6.10`–`6.11`):** Программа может объявить не более одной структуры `@state(version = V) struct`. Хранение дескрипторов полномочий и временных срезов (`str`/`bytes`) внутри `@state` статически запрещено (`MC-N03`). Из канонической раскладки полей выводится `mapp1:<SHA-256("MINDAPP-STATE-SCHEMA-v1\0" || ...)>`, автоматически сопоставляемый с `MRN-ST01` + `MIND-CKP` формата 4 при вызовах `std::ckp::load` и `std::ckp::save`.
- **Стандартная библиотека (prelude):** `std::console`, `std::fs` (`read_asset`, `open_ro`, `open_rw`, `read`, `write`, `write_str`, `list_dir`, `try_write_ro`), `std::ckp` (`open`, `load`, `save`, `epoch`), `std::ui` (`open_window`, `clear`, `fill_rect`, `draw_text`, `present`, `poll_event`), `std::net` (`connect`, `send`, `recv`), `std::clock` (`monotonic_ns`, `wall_utc_s`), `std::cap` (`close`), `std::fmt` (`i32_to_str`, `i64_to_str`, `concat`, `write_str`, `write_i32`, `write_bytes`) и `std::math` (`sqrt`, `abs`, `min`, `max`, `floor`, `ceil`, `f32_bits`, `f64_bits`).

---

## 7. Этап V3 — Автономный браузерный и Node.js-раннер WebAssembly (`tools/mindvm-web`, `105000-MVM-0006`)

Каталог `tools/mindvm-web/` (`mindvm.js`, `index.html`, `style.css`, `cli.mjs`) исполняет неизменённые пакеты `.mapp` v1 в стандартных веб-браузерах (HTML5 `<canvas>`) и headless Node.js **без единой сторонней зависимости**:

1. **Проверка `.mapp` v1 и Ed25519 на чистом JS:** Проверяет структуру `.mapp` `1.0`, явный отказ на неподдерживаемые версии `MC-12.4` (`MV-N03`), хеши SHA-256 каждого ресурса, `ArtifactCID` и подписи RFC 8032 Ed25519 (`MV-N04`) до компиляции WebAssembly.
2. **Однопроходная детерминированная инструментация Wasm-в-Wasm:** Перед вызовом `WebAssembly.instantiate` функция `validateAndInstrumentWasm` отвергает WASI (`MV-N01`) и неразрешённые импорты (`MV-N02`), проверяет правила `mind.wasm.component` v1.0 / v1.1 (включая запрет float для `core-det`), и дописывает в конец модуля служебные глобалы и функции учёта топлива (`MV-N09`), глубины стека вызовов (`MV-N11`), потолка страниц памяти (`MV-N10`) и нормализации канонического тихого NaN (`0x7fc0_0000` и `0x7ff8_0000_0000_0000`) внутри JIT-движков браузера/V8.
3. **Побайтовая идентичность UI и чекпоинтов CAR v1:** `mindvm.js` реализует идентичный растеризатор шрифта 5x7 `UiCanvas` (`<canvas>` ImageData, экспорт `P6` PPM и ASCII TUI), генерационную таблицу `(generation << 32) | slot` `HostCapTable` (`MV-N05`..`MV-N08`), изоляцию путей/симлинков/`:ro` VFS (`MV-N12`) и побайтово идентичный экспорт/импорт снимков состояния `MIND-CKP` формата 4 + `MRN-ST01` в CAR v1 (`exportCheckpointCar` / `importCheckpointCar`).

---

## 8. Явные границы неаттестации (`MC-12.1`–`12.4`)

1. **Реализовано на этапах `V0`–`V3` (`105000-MVM-0001`..`0006`):**
   - контейнер `.mapp` v1 с проверкой RFC 8032 Ed25519 и явными отказами версий (`MC-12.4`);
   - преддекодированный 64-битный интерпретатор `mindvm_core` (`FastOp`, профили `core-det` `1.0` и `app-fp` `1.1` с канонизацией тихого NaN), генерационная таблица `mind:app@1.0` `HostCapTable` и миграция состояния `MIND-CKP` v4 + `MRN-ST01` через CAR v1;
   - нативные `mindvm.elf` и `mindc.elf` (`MINDREQ2` с минимальными правами, ноль полномочий сети/TLS/blockstore/window/shell) внутри MIND Core на `x86_64` и `aarch64`;
   - кроссплатформенный хост-раннер `tools/mindvm` (`compile`, `check-ma`, `pack`/`unpack`/`info`/`verify`/`run`, `export-car`/`import-car`, `bundle`, офлайн-сборка `build-rust`), гостевой `#![no_std]` Rust SDK и запуск компонентов Marain v1.0 в `.mapp`;
   - императивный многофайловый язык `MindApp` (`.ma`) и его компилятор (`mindvm/src/mindc/`, `mindc/examples/dashboard.ma`);
   - автономный браузерный и Node.js-раннер `tools/mindvm-web`, проверенный на побайтовую идентичность кадрового буфера `P6` PPM и двустороннее восстановление чекпоинтов `MIND-CKP` v4 CAR v1 между `tools/mindvm`, `tools/mindvm-web`, MIND Core `x86_64` (QEMU) и MIND Core `aarch64` (QEMU).
2. **Ещё не реализовано (`MC-12.3`):**
   - Опциональный этап `V4`: Baseline AOT при установке (`Wasm -> x86_64 / aarch64`, отображение `RW -> RX` под `W^X` поверх `264-KRN-0357`);
   - Опциональные межтрековые обёртки удобства в `APP` / `UPD` / `AGT` (прямой псевдоним запуска `.mapp` в `shell` / `wm`, подсветка синтаксиса `.ma` в `edit` и автоматический синтез `.ma` внутри `agent`);
   - Кучные ООП-классы и интерфейсные таблицы с подсчётом ссылок `ARC` сверх детерминированных значимых структур `struct`, срезов и многофайловых модулей этапа `V2`.
3. **Границы переноса свидетельств (`MC-12.1`, `MC-12.2`, `MC-12.9`):** Гейтовые хостовые тесты (`tests/mindvm_host.rs`) безусловно исполняют Rust-набор эталонных/CAR/негативных/многошаговых проверок и структурно-контрактную верификацию `tools/mindvm-web/` без требования Node.js на машинах гейта, тогда как `node tools/mindvm-web/cli.mjs check|verify|run` обеспечивает автономную headless-проверку движка WebAssembly на машинах с установленным Node.js 20+. Хостовые прогоны проверяют логику байт-кода, компилятора, контейнера, адаптера песочницы, инструментации WebAssembly и чекпоинтов только на ОС хоста и не являются свидетельством изоляции ядра MIND Core, сохранности носителей или физических задержек. Прогоны в QEMU (`--suites mindvm` на `x86_64` и `aarch64`) проверяют `mindvm.elf` и `mindc.elf` только на виртуальных машинах профилей `x86-64/QEMU-0` и `aarch64/QEMU-virt-0` — они не являются формальными доказательствами и не переносятся на физические платы.
