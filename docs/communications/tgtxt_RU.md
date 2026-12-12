# `tgtxt` — клиент Telegram Bot API и MTProto 2.0 User API (консоль и полноэкранный `mind::tui`)

**Статус:** клиент Bot API (этап 1) + MTProto 2.0 User API со схемой TL слоя 195 (этап 2) + несколько учётных записей с переключением `Ctrl+N` (этап 3) (`253-COM-0006`, `253-COM-0007`, `253-COM-0010`, `253-COM-0015`; основная задача [253](../../issues/253-telegram-and-whatsapp-text-client.md)) · **Английская версия:** [tgtxt.md](tgtxt.md) · **Конституция:** MC-3.1, MC-10.3, MC-11.5, MC-11.6, MC-11.9, MC-11.11, MC-12.1, MC-12.3

Программа `tgtxt` обменивается сообщениями и файлами как через **Telegram Bot API** (HTTPS / TLS 1.3), так и через пользовательский **Telegram User API** (бинарный протокол **MTProto 2.0** поверх TCP, слой TL-схемы `195`) в режиме консольной утилиты / `msh` и в полноэкранном окне `mind::tui` в `wm` (используя общий виджет `ChatScreen` с `msg` и переключаясь на лету между несколькими учётными записями ботов и пользователей по `Ctrl+N`).

## Объём реализации и честные границы (`MC-12.3`)

- **Этап 1 — Bot API (HTTPS / TLS 1.3):** `getMe`, длинный опрос `getUpdates` с сохранением `update_offset`, `sendMessage`, `editMessageText`, `sendDocument` (`multipart/form-data`), `getFile` и `answerCallbackQuery` с автоматической выдержкой `retry_after` при HTTP 429 и разбором в изолированном процессе `parse` (`MC-11.11`).
- **Этап 2 — User API (`mtproto/`, бинарный MTProto 2.0 поверх TCP, слой TL `195`):**
  - Генератор TL-схемы на хосте `scripts/tl_gen.py` компилирует `mtproto/schema/{mtproto,api}.tl` в зафиксированный в репозитории `#![no_std]` + `alloc`, `#![forbid(unsafe_code)]` модуль `mtproto/src/tl_generated.rs` (`tgtxt --version` выводит `layer 195`).
  - Реализованы кадрирование TCP intermediate (`0xeeeeeeee`) и padded-intermediate (`0xdddddddd`), создание 2048-битного ключа авторизации Диффи — Хеллмана (`req_pq_multi` с разложением Полларда, RSA-2048 `p_q_inner_data_dc`, `AES-256-IGE` `server_DH_inner_data` и **все обязательные клиентские проверки MTProto 2.0**: совпадение `nonce`, размер простого числа 2048 бит, проверка Миллера — Рабина для `p` и `(p-1)/2`, условия подгруппы генератора `g`, границы `2^{2048-64} < g_a, g_b < p - 2^{2048-64}` и расхождение часов), зашифрованные сессии `SHA-256` `msg_key` + `AES-256-IGE` (`x = 0` клиент->сервер, `x = 8` сервер->клиент), проверка чётности `msg_id`, `msgs_ack`, `msg_container`, автоматическая повторная отправка при `bad_server_salt` и `bad_msg_notification`, вход по номеру и коду, двухфакторный облачный пароль SRP-6a (`account.getPassword` / `auth.checkPassword`), экспорт QR-токена (`auth.exportLoginToken`), диалоги/история/отправка/редактирование/удаление, `updates.getDifference`, загрузка файлов по частям `upload.saveFilePart` + `messages.sendMedia` и скачивание `upload.getFile` с автоматическим переходом на вторичный дата-центр по `FILE_MIGRATE_X`.
  - **Облачные чаты без E2EE и явные исключения этапа 2 (`MC-12.3`):** Как чаты Bot API, так и обычные облачные чаты MTProto 2.0 хранятся на серверах Telegram без сквозного шифрования. На этапе 2 намеренно не реализованы (о чём прямо сказано в `tgtxt --help` и заголовке TUI): **секретные чаты** (слой сквозного шифрования MTProto), **звонки**, **истории (stories)** и **администрирование каналов**.
- **Этап 3 — Несколько учётных записей и живое переключение `Ctrl+N`:** `tgtxt` хранит произвольный набор профилей ботов и пользователей MTProto. Несекретные данные каждого профиля изолированы в подкаталоге `accounts/<имя>/` в `SLOT_OWN`, а секрет (`tg.<имя>` токен бота либо `mt.<имя>` 256-байтный `auth_key` + `api_hash`) хранится отдельно в `keystore` (`SLOT_SECRETS`). Нажатие `Ctrl+N` в полноэкранном окне `wm` переключает активную учётную запись на лету (затирая токен предыдущего бота в памяти).
- **Доказательная база (`MC-12.1`):** проверено в хост-тестах (`python3 scripts/tl_gen.py --check`, `tests/mtproto_host.rs` на векторах FIPS-197 / OpenSSL IGE / MTProto 2.0 KDF + побайтовой нарезке кадров + реальном TCP-обмене и `tests/telegram_host.rs`) и в QEMU (`x86_64` и `aarch64`) против `tests/telegram_bot_stub.py` и `tests/mtproto_stub.py`. Прогоны против живого `api.telegram.org` и дата-центров Telegram с `api_id` сопровождающего остаются открытыми до запуска на машине сопровождающего (`MC-12.1`).

## Полномочия и секреты (`MC-3.1`, `MC-10.3`, `MC-11.6`, `MC-11.9`, `MC-11.11`)

- **Сеть (`SLOT_NETWORK`):** доступ только к узлам HTTPS Bot API и TCP дата-центрам MTProto, разрешённым `tgtxt` в `netpolicy.txt` (отказ — код `4`, `MC-11.6`).
- **TLS (`SLOT_TLS`):** соединения Bot API идут через клиент TLS 1.3 с меткой `BADGE_TLS_NO_DEVICE` (проверка по `tlsroots.pem` или `--pin <spki-sha256>`).
- **Секреты (`SLOT_SECRETS`, `000-NET-0045`):** токены ботов, `api_hash`, коды входа, облачные пароли 2FA и 256-байтные `auth_key` никогда не принимаются в аргументах командной строки (`MC-10.3`) и запечатываются в `keystore`.
- **Собственный каталог (`SLOT_OWN`, `000-KRN-0170`):** хранит реестр `accounts.tsv`, `active` и изолированные подкаталоги `accounts/<имя>/`.
- **Пользовательские файлы (`SLOT_FILE`):** включается только при скачивании файлов строго в пределах `ram:` и `data/`.

## Команды, полноэкранный TUI и коды возврата

```text
tgtxt [--account <имя>]                      # полноэкранный TUI в wm (Ctrl+N переключает учётные записи на лету!)
tgtxt --version                              # версия tgtxt и номер слоя TL-схемы MTProto (195)
tgtxt accounts                               # список настроенных учётных записей Bot API и MTProto User API
tgtxt [--account <имя>] setup [--server <https://узел[:порт]>] [--token-file <путь>] [--pin <spki-sha256>]
tgtxt [--account <имя>] me | chats | send | edit | doc | get-file | read | wait
tgtxt [--account <имя>] user login --dc <узел:порт> [--dc-id <n>] [--padded] --rsa-key-file <путь> --creds-file <путь>
tgtxt [--account <имя>] user qr --dc <узел:порт> [--dc-id <n>] [--padded] --rsa-key-file <путь> --creds-file <путь>
tgtxt [--account <имя>] user dialogs | history <peer_id> [--limit <n>]
tgtxt [--account <имя>] user send <peer_id> [<текст|->] [--text-file <путь>] [--reply <msg_id>]
tgtxt [--account <имя>] user edit <peer_id> <msg_id> <текст>
tgtxt [--account <имя>] user delete <msg_id>...
tgtxt [--account <имя>] user upload <peer_id> <путь_к_файлу> [--caption <текст>]
tgtxt [--account <имя>] user download <doc_spec> <путь_назначения>
tgtxt [--account <имя>] user read | wait [<peer_id>] [--timeout <сек>]
```

Клавиши TUI (`tgtxt` без подкоманды в `wm`): `Ctrl+N` — переключение на следующую учётную запись (Bot API или MTProto 2.0 User), `↑`/`↓` — выбор чата (со счётчиками непрочитанных `[N]`), `Enter` — переход к строке ввода (`Enter` отправляет, `Shift+Enter` вставляет перевод строки, `/send <путь> [подпись]` отправляет файл), `1`..`9` — активация встроенной кнопки, `d` — скачивание вложения в `ram:` или `data/`, `/` (`n`/`N`) — поиск, `o` — открыть чат по ID, `r` — синхронизация, `q` — выход.

Коды возврата: `0` — успех, `2` — ошибка аргументов/проверки, `3` — ошибка локального состояния/файла/`keystore`, `4` — отказ сетевой политики (`MC-11.6`), `5` — отказ проверки сертификата TLS, SPKI-пина, RSA-ключа, безопасного простого DH или SRP-доказательства, `6` — ошибка транспорта/кадрирования/`parse`, `7` — отказ Bot API или MTProto RPC, `8` — превышено время ожидания.
