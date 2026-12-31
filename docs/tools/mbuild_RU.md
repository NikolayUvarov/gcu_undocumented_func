# Сборка по запросу с целевой машины без нативного компилятора: `mbuild` и `tools/mbuildd`

**Версия:** 1.1 (2026-12-28): `tools/mbuildd` записывает `store <n>` из `blockstore/src/store.rs` в подписываемые манифесты ([310-DEV-0019](../../issues-done/310-DEV-0019-mbuildd-store-layout.done)); 1.0 (2026-12-13) · **Трек:** `DEV` ([TRACKS.md](../../TRACKS.md)), основная задача [650](../../issues/650-building-on-the-target.md) (этап 2, [650-DEV-0014](../../issues-done/650-DEV-0014-remote-target-build-and-trial-update.done)) · **English:** [mbuild.md](mbuild.md)

Этап 2 задачи [650](../../issues/650-building-on-the-target.md) позволяет вносить правки в исходный код непосредственно на целевой машине MIND Core (в дерево, полученное через `mgit`), отправлять их на сборочный сервер с зафиксированным тулчейном, подписывать собранный образ (`350`) и устанавливать его **исключительно через штатный механизм самообновления MIND Core (`351`) — пробную загрузку (trial boot) с откатом к последнему исправному слоту (last-known-good)** без единого ручного действия на хосте.

Решение состоит из двух компонентов на чистом Rust:

1. **`mbuild` (`mbuild/`):** консольная `#![no_std]`-программа для MIND Core (`x86_64` и `aarch64`), анализирующая рабочее дерево `mgit` (`status`, `diff`) и отправляющая `base_commit` и локальные изменения на закреплённый по ключу сервер `mbuildd` поверх TLS 1.3.
2. **`tools/mbuildd` (`tools/mbuildd/`):** аутентифицированный TLS 1.3 сервер сборки и публикации релизов на Linux-хосте, который извлекает `base_commit` в изолированный временный каталог, проверяет фиксацию версии компилятора в `rust-toolchain.toml` (`MC-9.1`), применяет проверенный патч, выполняет сборку, читает `pub const LAYOUT: u16` из `blockstore/src/store.rs` собранного дерева (завершая сборку ошибкой при его отсутствии, `310-DEV-0019`), подписывает `MIND-MANIFEST 1` (`version <n>` и следом `store <n>`, `350`) и метаданные канала/метки времени (`351`) и раздаёт стандартное дерево обновлений `351` по HTTPS неизменённой службе `updater`.

---

## Модель доверия, границы полномочий и роли ключей (`MC-3.1`, `MC-9.1..9.6`, `MC-12.3`)

- **`mbuild` никогда не пишет в загрузочные разделы и системные слоты.** В MIND Core право записи в неактивный слот и загрузочные записи (`BADGE_UPDATE`, [351-UPD-0008](../../issues-done/351-UPD-0008-update-zone-in-vfs.done)) принадлежит только службе `updater`. `mbuild` не запрашивает ни `BADGE_UPDATE`, ни `SLOT_UPDATE`; его полномочия ограничены набором:
  `REQUEST_CONSOLE | REQUEST_FILES | REQUEST_NETWORK | REQUEST_TLS | REQUEST_PARSE | REQUEST_SECRETS | REQUEST_OWN | REQUEST_UPDATE_READ`.
- **Сужение полномочий VFS до сетевого обмена (`MC-3.1`, `MC-3.4`).** До открытия сетевых соединений и чтения `.mgit` `mbuild` сужает доступ к файловой системе до read-only `Dir::scope` целевого каталога `<worktree>` и сбрасывает `SLOT_FILE`, `SLOT_VFS` и `SLOT_STOREFS`.
- **Только закреплённый TLS 1.3 (`MC-11.6`).** `mbuild` подключается исключительно через `tls::connect_pinned` (с клиентским бейджем `BADGE_TLS_NO_DEVICE`) с проверкой 64-символьного SHA-256 отпечатка `SubjectPublicKeyInfo` (SPKI) сервера. Нешифрованный `http://` и серверы без `--pin` отвергаются с явной ссылкой на `MC-11.6`.
- **Изоляция разбора внешних данных (`MC-11.11`).** Все HTTP-заголовки и JSON-ответы `mbuildd` разбираются исключительно изолированной службой `SLOT_PARSE` (`mind::parse::Service` и `mind::idl::parse::json`).
- **Аутентификация без раскрытия секретов (`MC-10.3`).** Каждый запрос к `/mbuild/1/...` подписывается заголовком `Mbuild-Auth: hmac-sha256 <64-hex>` над строкой `"mbuild/1\n<METHOD>\n<PATH>\n<body_sha256>\n"` с использованием 32-байтного ключа, запечатанного в `keystore` (`SLOT_SECRETS`, `mbuild-token`) или прочитанного из `--token-file`. Ни `mbuild`, ни `mbuildd` никогда не выводят и не логируют секретные токены.
- **Явные переходы версий протокола (`MC-12.4`).** `mbuild` и `tools/mbuildd` поддерживают только протокол `mbuild/1`. Обращения к `/mbuild/0/...`, `/mbuild/2/...` или JSON с иной версией протокола отвергаются с указанием отвергнутой версии и `MC-12.4`.
- **Разделение ролей ключей (`351-UPD-0009`, `MC-9.4`, `MC-9.6`, `MC-12.3`).** TLS-пиннинг и HMAC-токен авторизуют только *запуск сборки* на `mbuildd`, но не делают собранный образ доверенным для загрузчика. `updater` и UEFI-загрузчик проверяют `keys/current` по порогу корневых ключей, `timestamps/<channel>` — ключом метки времени, `channels/<channel>` — релизным ключом, `MANIFEST.SIG` — загрузочным ключом (`boot`), а каждый файл — по размеру и SHA-256 ([keys_RU.md](../update/keys_RU.md)).
  - Разделение официальных релизных ключей и ключей пробных сборок разработчика определяется задачей [351-UPD-0009](../../issues/351-UPD-0009-rollback-policy-and-key-roles.md).
  - Флаг `--test-keys` в `mbuildd` использует публичные тестовые ключи `scripts/sign_manifest.py` и `scripts/release.py` исключительно для разработки и проверок в QEMU (с явным предупреждением в журнале запуска) и никогда не применяется для официальных релизов (`MC-12.3`).

---

## Запуск `tools/mbuildd` на сборочном хосте

```bash
cd tools/mbuildd && cargo build --release
target/release/mbuildd serve /var/lib/mbuildd \
    --repo /srv/mind-core.git \
    --releases /var/lib/mbuildd/releases \
    --token-file /etc/mbuildd/token.hex \
    --listen 0.0.0.0:8455 \
    --cert /etc/mbuildd/chain.pem \
    --key /etc/mbuildd/key.pem \
    --boot-key /etc/mbuildd/boot.seed \
    --release-key /etc/mbuildd/release.seed \
    --timestamp-key /etc/mbuildd/timestamp.seed \
    --keys-file /etc/mbuildd/KEYS
```

При старте `mbuildd` выводит SPKI SHA-256 ключа TLS (`MBUILDD: TLS 1.3, SPKI SHA-256 <64-hex>`), который указывается в `mbuild setup --pin <64-hex>` и в `update.txt` на устройстве.

### Маршруты и ограничения

| Маршрут | Метод | Аутентификация | Назначение и ограничения |
|---|---|---|---|
| `/mbuild/1/submit` | `POST` | `Mbuild-Auth` | Ставит в очередь сборку `base_commit` (40 hex SHA-1) + списка `changes` (`add`, `modify`, `delete`) для архитектуры `arch` (`x86_64` или `aarch64`). Не более 256 файлов и 1 МиБ суммарного патча; только относительные пути (отвергаются `..`, `/`, `\`, `:`, `.git`, `.mgit`, симлинки и управляющие байты, `MC-11.5`). Возвращает `202 Accepted` с `job_id`. |
| `/mbuild/1/jobs/<id>` | `GET` | `Mbuild-Auth` | Возвращает статус задания (`queued`, `building`, `ready`, `failed`), зафиксированный `toolchain`, `channel`, подписанный `release_version`, `manifest_sha256` и очищенную сводку журнала `log_summary` (`<= 2048` Б). |
| `/mbuild/<иная>/...` | любой | — | Отвергается с `400 Bad Request` (`unsupported_version`), именем версии и ссылкой на `MC-12.4`. |
| `/keys/...`, `/channels/...`, `/timestamps/...`, `/releases/...`, `/blobs/...` (и `/updates/...`) | `GET`, `HEAD` | формат `351` | Стандартное дерево [scripts/release.py](../../scripts/release.py) с поддержкой докачки `Range: bytes=...` (`206 Partial Content`) через валидаторы `tools/httpd` для прямого чтения службой `updater`. |

---

## Работа с `mbuild` в MIND Core

### 1. Проверка и редактирование дерева `mgit` на целевой машине

```text
MIND> mgit clone --depth 1 https://git.example/mind.git data/src
MIND> edit data/src/uptime/src/main.rs
MIND> mbuild status data/src
MIND> mbuild diff data/src
```

- `mbuild status <worktree>` читает `.mgit/HEAD`, `.mgit/index` и `.mgit/objects/` (поддерживаются несжатые loose-объекты `mgit`, сжатые zlib loose-объекты Git и архивы Packfile v2 `.pack` с `OFS_DELTA`/`REF_DELTA`) и выводит добавленные (`A`), изменённые (`M`) и удалённые (`D`) файлы с их Git SHA-1 и SHA-256.
- `mbuild diff <worktree>` формирует unified diff (`--- a/...`, `+++ b/...`, `@@ ... @@`) локально на устройстве.
- Запуск `mbuild` без аргументов (в том числе из меню `Other > mbuild` оконного менеджера `wm`) выводит текущий загрузочный слот и версию релиза (`SLOT_UPDATE_READ`), сохранённый адрес/пин сервера (`SLOT_OWN`), статус токена в `keystore` (`SLOT_SECRETS`) и краткую справку, завершаясь с кодом `0`.

### 2. Настройка пина, отправка сборки и пробная загрузка (`351`)

Укажите HTTPS-адрес и SPKI-пин `mbuildd` в `update.txt` ([updater_RU.md](../update/updater_RU.md)), затем сохраните токен в `keystore` и запустите сборку с целевой машины:

```text
MIND> mbuild setup --server https://10.0.2.2:8455 --pin <64-hex-spki> --token-file data/token.txt
MIND> rm data/token.txt
MIND> mbuild submit data/src --wait
MIND> update check
MIND> update fetch
MIND> update apply
```

1. `mbuild submit data/src --wait` передаёт `base_commit` и локальный патч по закреплённому TLS 1.3 и опрашивает `/mbuild/1/jobs/<id>` до готовности подписанного релиза.
2. `update fetch` показывает релиз, спрашивает и после согласия скачивает и проверяет `KEYS`, `timestamps/stable`, `channels/stable`, `MANIFEST`, `MANIFEST.SIG` и изменённые блобы в неактивный слот (`MIND/B/` или `MIND/A/`).
3. `update apply` спрашивает и записывает неподтверждённую загрузочную запись пробного пуска (с откатом на текущий исправный слот) и запрашивает перезагрузку у `init`.
4. Загрузчик проверяет цепочку ключей и подпись манифеста перед стартом; после проверок готовности `init` подтверждает пробную загрузку (`BOOT_CONFIRM`), а `updater` фиксирует подтверждение на диске (`MC-9.3`). При сбое или истечении тайм-аута (`120 с`) машина автоматически возвращается на предыдущий исправный слот.

---

## Свидетельства проверки (`MC-12.1`, `MC-12.2`)

- **Хост-тесты:**
  - `tests/mbuild_host.rs`: вычисление `status` и unified `diff` поверх loose-хранилища `.mgit/objects` и реальных дельта-архивов `git pack-objects`; локальные отказы при патче `> 1 МиБ`, обходе путей, `http://`, отсутствии пина (`MC-11.6`) и версии `mbuild/0` (`MC-12.4`); вектор RFC 4231 HMAC-SHA256.
  - `tools/mbuildd` (`cargo test --manifest-path tools/mbuildd/Cargo.toml`): отказы версий протокола (`MC-12.4`), проверка путей/управляющих символов/размера патча (`MC-11.5`), проверка фиксации `rust-toolchain.toml` (`MC-9.1`), а также полный цикл TLS 1.3 `submit -> build -> 350/351` с проверкой результата штатным `scripts/release.py check` и `206 Partial Content`.
- **Сквозной QEMU-стенд (`tests/qemu_smoke.py --suites mbuild`):** загрузка образа со слотами A/B, отказ `updater` на поддельную подпись канала (`MC-9.2`), клонирование исходников через `mgit` по TLS, правка/добавление/удаление файлов на целевой машине, проверка `mbuild status` и `mbuild diff`, проверка отказов на `http://` / отсутствие пина / неверный пин (`MC-11.6`) и неверный токен (`MC-10.3`), запечатывание секрета через `mbuild setup`, реальная компиляция `cargo build --release` на `mbuildd` по `mbuild submit --wait`, установка релиза 6 исключительно через `update check` / `update fetch` / `update apply`, перезагрузка в пробный слот B, подтверждение слота B и живой запуск изменённой программы без ручных действий на хосте.
- Тесты являются свидетельством только для проверенных конфигураций, а не математическим доказательством; результаты в QEMU не заменяют проверок на физическом оборудовании (`MC-12.1`, `MC-12.2`, `MC-12.9`).
