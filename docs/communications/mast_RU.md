# `mast` — текстовый клиент Mastodon и Fediverse

`mast` (`mast/`, протокольный модуль `libmind::mastodon`, задачи `254-COM-0012` и `254-COM-0013` основной задачи `issues/254-mastodon-text-client.md`) — консольный и полноэкранный (`mind::tui`) клиент MIND Core для серверов Mastodon и совместимых узлов Fediverse (Mastodon, GoToSocial, Akkoma, Pleroma) поверх HTTPS / TLS 1.3.

## Честное уведомление о защите транспорта (`MC-12.3`)

- **Без сквозного шифрования (E2EE):** Mastodon и ActivityPub защищают соединения только на транспортном уровне (TLS 1.3), а **не** сквозным шифрованием. Администратор вашего узла и администраторы узлов всех получателей технически видят содержимое записей — включая сообщения с видимостью `direct` («только упомянутым»). Это прямо указано в `mast --help`, при `mast login` и в верхней строке TUI.
- **Нулевая автоматическая подгрузка внешних ресурсов (`MC-11.5`):** HTML записей рассматривается как недоверенные данные и приводится к безопасному тексту через `libmind::html`. Блоки `<script>`, `<style>` и скрытые элементы отбрасываются; управляющие символы C0/C1/CSI и Unicode bidi-переопределения очищаются; ссылки с отличающимся текстом показывают реальный `https://`-адрес рядом с подписью; пользовательские эмодзи `:shortcode:` и медиавложения отображаются текстовыми метками (`[image WxH: alt]`, `[video]`, `[audio]`); внешние изображения и карточки предпросмотра **никогда** не запрашиваются автоматически.
- **Минимальные полномочия (`MC-3.1`, `MC-10.3`, `MC-11.6`, `MC-11.9`, `MC-11.11`):**
  - Сетевой доступ ограничен разрешением потока `mast` в `netpolicy.txt` (либо явным согласием пользователя через `socket::ask` при скачивании медиа с отдельного CDN-хоста, `MC-11.6`).
  - Незащищённый `http://` отвергается; сертификат TLS 1.3 проверяется через `BADGE_TLS_NO_DEVICE` по `tlsroots.pem` (или `--pin <spki-sha256-hex>`).
  - Токены OAuth 2.0, `client_secret` и `code_verifier` PKCE хранятся исключительно в `keystore` (`SLOT_SECRETS`, `000-NET-0045`), никогда не принимаются в командной строке (`--token` отвергается) и маскируются `mastodon::redact_token`.
  - HTTP-заголовки и JSON разбираются в изолированном процессе-помощнике `mind::parse::Session` (`SLOT_PARSE`, `MC-11.11`).

## Разрешение сети (`netpolicy.txt`)

```text
mast mastodon.example tcp 443 600 10485760
```

## Консольные команды и скрипты

При запуске с подкомандой `mast` сразу сбрасывает `SLOT_WINDOW` и завершается с кодом `0` (успех), `1` (отказ политики сети `MC-11.6`, сертификата TLS, OAuth/API или лимита символов) или `2` (ошибка аргументов, отсутствие настройки или тайм-аут сети):

```text
# Интерактивный вход OAuth 2.0 + RFC 7636 PKCE (S256) с вводом кода без эха:
mast login https://mastodon.example

# Двухшаговый вход OAuth 2.0 + PKCE для скриптов:
mast login https://mastodon.example --prepare-pkce
mast login https://mastodon.example --code-file ram:oauth.code

# Импорт готового токена из файла в keystore:
mast login https://mastodon.example --token-file ram:mast.tok

# Ленты и пагинация по серверному заголовку HTTP Link (без угадывания ID):
mast me
mast timeline home --limit 20
mast timeline home --next
mast thread <status_id>

# Публикация с CW, видимостью, медиа с alt-описанием и Idempotency-Key (MC-6.6):
mast post "Привет, Fediverse" --cw "заметки" --visibility unlisted --media ram:plot.png --alt "График задержек"
mast edit <status_id> "Обновлённый текст" --cw "заметки"
mast delete <status_id>

# Действия, уведомления, поиск, скачивание медиа и живой поток SSE:
mast boost <status_id>
mast fav <status_id>
mast bookmark <status_id>
mast follow @bob@remote.example
mast notifications --since <id>
mast search "capabilities"
mast media-get <status_id> ram:image.png
mast stream user --max-events 5 --timeout 30
mast logout
```

## Полноэкранный интерфейс `mind::tui` в `wm`

Запустите `mast` без аргументов в окне оболочки `wm` (`Ctrl+Alt+F5`):

- `1`..`6` или `Tab` + `Up`/`Down`: переключение между `Home`, `Local`, `Federated`, `Notifications`, `Bookmarks` и `Favourites`.
- **Предупреждения о содержимом (CW, `spoiler_text`) по умолчанию свёрнуты:** первое нажатие `Enter` разворачивает CW на месте (`w` сворачивает/разворачивает снова); повторный `Enter` (или `t`) открывает полное дерево ветки **Thread Context** (`Esc` возвращает к ленте).
- `c` / `r`: окно создания записи или ответа с живым счётчиком символов против `max_characters` узла, выбором видимости (`Space`), полем `CW`, прикреплением файла с alt-текстом и блокировкой повторной отправки по `Idempotency-Key` (`Ctrl+S` / `F2`, `MC-6.6`).
- `b` репост, `f` избранное, `k` закладка, `d` сохранение медиавложения в `ram:` или `data/`, `n` следующая страница по курсору `Link`, `/` поиск `/api/v2/search`, `u` обновление, `q` выход, плюс автоматический приём живых событий SSE `/api/v1/streaming`.
