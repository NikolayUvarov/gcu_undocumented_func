# Агентный модуль: `libmind::llm`, `ask` и `agent`

**Трек:** `AGT` ([260](../../issues/260-ai-agents-on-the-platform.md), [docs/communications-and-agents.md](../communications-and-agents.md)) · **Задачи:** [260-AGT-0001](../../issues-done/260-AGT-0001-llm-provider-interface.done), [260-AGT-0002](../../issues/260-AGT-0002-ask-console-client.md), [260-AGT-0003](../../issues/260-AGT-0003-terminal-coding-agent.md), [260-AGT-0004](../../issues/260-AGT-0004-models-token-count-nnd-and-webfetch.md), [260-AGT-0005](../../issues-done/260-AGT-0005-effect-journal-and-checkpoint-sessions.done), [260-AGT-0006](../../issues-done/260-AGT-0006-read-only-subagents-and-mcp-tools.done), [260-AGT-0007](../../issues-done/260-AGT-0007-bilingual-docs-and-authority-profile.done) · **Профиль полномочий:** [docs/profile/agents.md](../profile/agents.md) · **Конституция:** [v1.6](../../constitution/RU/MIND_CORE_Constitution_v1.6.md) MC-3.1, MC-3.4, MC-3.8, MC-3.9, MC-6.6, MC-6.10, MC-6.11, MC-6.12, Приложение Б.4, RFC 001 §9, MC-8.1, MC-10.3, MC-11.4, MC-11.5, MC-11.6, MC-11.9, MC-11.11, MC-12.1, MC-12.3, MC-12.4 · **Английская версия:** [README.md](README.md) (поддерживается синхронно; эталон — английский текст)

## Обзор

Агентный модуль даёт пользовательским программам MIND Core единый интерфейс `no_std` + `alloc` к провайдерам языковых моделей поверх HTTPS + Server-Sent Events и к локальной службе исполнения моделей `nnd` (`SLOT_NN`):

1. **`libmind::llm` (`libmind/src/llm/`):** единое представление сообщений, системных инструкций, маркеров кеширования префикса (`cache_control`), описаний инструментов на JSON Schema, параллельных блоков `tool_use` и `tool_result`, потоковой сборки дельт SSE + JSON, причин остановки, расхода токенов, классификации ошибок HTTP и вычисления `Retry-After`, обнаружения моделей через Models API (`list_models`, `get_model`), предварительного подсчёта токенов (`count_tokens` и явно помеченная оценка `estimate_request_tokens`), а также моста к локальной службе `nnd` (`mind:nn@1.0.0`).
2. **`ask` (`ask/`):** одношаговая консольная утилита для вопросов с консоли и из конвейеров, просмотра списка моделей (`ask models`) и предварительного подсчёта входных токенов (`ask count`).
3. **`agent` (`agent/`):** интерактивный (`mind::tui` на экране консоли и в окне `wm`) и пакетный (`-p`) терминальный агент разработки и эксплуатации с сужением области видимости VFS внутри процесса (`Dir::scope`), просмотром правок в виде построчного diff перед применением, исполнением команд через одолженного клиента оболочки, чтением текста веб-страниц по согласию (`fetch_url`), параллельными подагентами только для чтения (`spawn_readers`, `MC-3.8`), инструментальными HTTPS-серверами Model Context Protocol (`MCP`) с явно заявленными полномочиями, автоматическим определением окна контекста и предварительным подсчётом токенов, сжатием истории, двухфазным журналом побочных эффектов (`MC-6.10`, Приложение Б.4) и сохранением сессий в контрольных точках `mind::checkpoint` формата 4 с отсечением устаревших экземпляров по эпохе (`MC-6.12`) и переносом в архивах CAR v1 между хранилищами и виртуальными машинами ([313](../../issues-done/313-persistent-actors.done)).

Ни `ask`, ни `agent` не являются системным «Разумом» (Mind) статьи 8: обе программы работают как непривилегированные пользовательские приложения в ring 3 и располагают только теми capabilities, которые им явно передали запускающая программа и загрузчик (MC-3.1, MC-8.1).

## `libmind::llm`

### Поддерживаемые провайдеры и закреплённые версии (MC-12.4)

| `ProviderKind` | Токен конфигурации | Путь по умолчанию / IPC | Аутентификация | Закреплённая версия | Охватываемые провайдеры |
|---|---|---|---|---|---|
| `Remote(AnthropicMessages)` | `anthropic` | `/v1/messages` (`/v1/models`, `/v1/messages/count_tokens`) | `x-api-key` | `2023-06-01` | Anthropic Claude (Messages API) |
| `Remote(OpenAiChat)` | `openai-chat` | `/v1/chat/completions` (`/v1/models`) | `Authorization: Bearer` (необязателен для локальных) | `v1` | OpenAI, xAI (Grok), Mistral, DeepSeek, OpenRouter, Ollama, vLLM, llama.cpp |
| `Remote(OpenAiResponses)` | `openai-responses` | `/v1/responses` (`/v1/models`) | `Authorization: Bearer` (необязателен для локальных) | `v1` | OpenAI / Codex Responses API |
| `Remote(Gemini)` | `gemini` | `/v1beta/models/{model}:streamGenerateContent?alt=sse` (`/v1beta/models`, `:countTokens`) | `x-goog-api-key` | `v1beta` | Google Gemini API |
| `Nnd` | `nnd` | `SLOT_NN` (`idl/nn.wit`, без сети) | значок (badge) capability | `1.0` | Локальная служба `nnd` в MIND Core (`mind:nn@1.0.0`, [262](../../issues/262-model-runtime-on-the-machines-full-hardware.md)) |

- **Никаких зашитых в код имён моделей:** `Request` требует непустое поле `model`, заданное пользователем в конфигурации или флагами командной строки; пустое имя модели отклоняется с `Error::MissingModel`.
- **Обнаружение моделей через Models API (`llm::models`):** `list_models` (`GET /v1/models`, `GET /v1beta/models`) и `get_model` (`GET /v1/models/{id}`, `GET /v1beta/models/{id}`) разбирают идентификаторы моделей, отображаемые имена, размер окна контекста `context_window` (`max_input_tokens` / `inputTokenLimit` / `context_length`) и `max_output_tokens` через изолированную службу разбора `SLOT_PARSE` (`MC-11.11`).
- **Предварительный подсчёт токенов (`TokenCountSource`, `MC-12.3`):** `count_tokens` вызывает `POST /v1/messages/count_tokens` у Anthropic и `POST /v1beta/models/{id}:countTokens` у Gemini, помечая результат как точный ответ провайдера `provider-exact` (`TokenCountSource::ProviderExact`). Если OpenAI-совместимый сервер не предоставляет точки подсчёта токенов, `count_tokens` возвращает ограниченную оценку `estimate_request_tokens`, явно помеченную как `estimated` со ссылкой на `(MC-12.3)` (`TokenCountSource::Estimated`), чтобы оценка никогда не выдавалась за точное число токенов.
- **Мост к локальной службе `nnd` (`llm::nnd`, `MC-12.3`):** `inspect_nnd` запрашивает живое состояние `nn::status` (квота, занятые байты, активные и максимальные рабочие потоки, загруженные модели, активные сессии) и `nn::models` (имена и SHA-256 пакетов `nrl.model/0`) через `SLOT_NN` **без сетевых разрешений**. Поскольку сегодня `nnd` (`mind:nn@1.0.0`) исполняет проверенные числовые графы `nrl.model/0` над строками `f64`, а не авторегрессионную генерацию текста и вызовов инструментов, генеративные запросы к `format = nnd` возвращают явный честный отказ со ссылкой на `(MC-12.3)`, называющий то, что `nnd` реально обслуживает сегодня, вместо имитации локальной LLM.
- **Явные версии протоколов (MC-12.4):** каждый адаптер и `Nnd` сверяет версию из профиля со своей именованной константой до отправки запроса и отклоняет любую иную версию с сообщением, ссылающимся на `(MC-12.4)`.
- **Защита секретов (MC-10.3, MC-11.9):**
  - `SecretKey` скрывает значение в `Debug` (`SecretKey([REDACTED])`), не реализует `Display`, отвергает пробельные и управляющие байты (исключая инъекцию HTTP-заголовков) и затирает свой буфер volatile-записями при освобождении.
  - Ключи Gemini передаются исключительно в заголовке `x-goog-api-key` и никогда не попадают в строку URL.
  - Копии заголовков в `PreparedRequest` затираются сразу после записи заголовка HTTP-запроса в транспорт.
  - Любое вхождение сырого ключа, отражённое удалённым сервером в теле ошибки HTTP или событии SSE `error`, заменяется на `[REDACTED]` до конструирования `Error`.
- **Изолированный разбор (MC-11.11):** заголовки ответов HTTP разбираются через `mind::http::Parser` (`mind::parse::Service(Endpoint(SLOT_PARSE))` в MIND Core), а полезная нагрузка JSON внутри SSE — через `llm::JsonParser` (`llm::ParseService(Endpoint(SLOT_PARSE))` в MIND Core, `llm::LocalJson` в хост-тестах).
- **Проверка полноты потока (MC-11.5, MC-6.6):** `StreamDecoder::finish` проверяет приход корректного завершающего события и причины остановки (`end_turn`, `tool_use`, `max_tokens`, `pause_turn`, `refusal`, `stop_sequence`) перед возвратом `TurnResponse`; оборванный поток завершается ошибкой `Error::IncompleteStream`.

## `ask`

### Полномочия и хранение данных

`ask` запрашивает `REQUEST_CONSOLE | REQUEST_NETWORK | REQUEST_PARSE | REQUEST_TLS | REQUEST_OWN | REQUEST_SECRETS | REQUEST_SECRET_LINE | REQUEST_NN` и **не** запрашивает `REQUEST_FILES`, `REQUEST_SHELL` или `REQUEST_LIFECYCLE` (`SLOT_NN` сбрасывается сразу при работе с удалённым HTTPS-профилем, а `SLOT_NETWORK` и `SLOT_TLS` сбрасываются сразу при обращении к локальному `nnd`):

- **Секреты (`SLOT_SECRETS`, [000-NET-0045](../../issues-done/000-NET-0045-secrets-per-program-in-keystore.done)):** ключи API хранятся в `keystore` (`system/keystore/secrets/ask.kept`) и доступны на чтение только самой программе `ask`. Передача сырого ключа в командной строке отклоняется (`(MC-10.3, MC-11.9)`); ключ вводится через защищённую строку оболочки без эха (`secret-line`, `SLOT_SHELL` со значком `BADGE_SHELL_SECRET`) или через стандартный ввод конвейера.
- **Конфигурация (`SLOT_OWN`, [000-KRN-0170](../../issues-done/000-KRN-0170-a-programs-own-data-directory.done)):** несекретные профили провайдеров (`format`, `url`, `model`, имя секрета `key`, `version`, `max_tokens`, `default`) хранятся в `system/own/ask/ask.conf`.
- **Сеть и TLS (`SLOT_NETWORK`, `SLOT_TLS`):** открытый `http://` отклоняется (`(MC-11.6)`). `ask` использует клиент TLS со значком `BADGE_TLS_NO_DEVICE` (проверка сертификатов сервера по `tlsroots.pem`) и своё разрешение на сетевой поток; если хост и порт не перечислены заранее в `netpolicy.txt`, `ask` запрашивает согласие пользователя во время выполнения через `socket.wit` 2.8 ([000-NET-0049](../../issues-done/000-NET-0049-a-flow-grant-asked-at-run-time.done)).

### Примеры использования

```text
# 1. Сохранить ключ API в keystore (ввод без эха на консоли или через конвейер stdin):
ask key set anthropic

# 2. Настроить профиль провайдера (модель не зашита в код — укажите выбранную):
ask config set claude --format anthropic \
    --url https://api.anthropic.com/v1/messages \
    --model <выбранная-модель> --key anthropic --default

# 3. Просмотреть модели, подсчитать входные токены, проверить локальный nnd или задать вопрос:
ask models
ask models <id-модели>
ask count "Объясни значки capability в трёх предложениях."
ask models -f nnd
ask "Объясни значки capability в трёх предложениях."
cat notes.txt | ask -p claude "Кратко резюмируй заметки:"
```

## `agent`

### Полномочия, изоляция каталога VFS и недоверенные выходы инструментов

`agent` запрашивает `REQUEST_LINE | REQUEST_FILE | REQUEST_SHELL | REQUEST_NETWORK | REQUEST_PARSE | REQUEST_TLS | REQUEST_OWN | REQUEST_SECRETS | REQUEST_SECRET_LINE | REQUEST_LOG | REQUEST_NN | REQUEST_BLOCKSTORE` и никогда не запрашивает `REQUEST_FILES`, `REQUEST_LIFECYCLE`, `REQUEST_AUTHORITY` или `REQUEST_FIRMWARE` (`SLOT_NN` сбрасывается сразу для удалённых профилей и команд управления, а `SLOT_NETWORK` + `SLOT_TLS` сбрасываются сразу для `format = nnd` и операций переноса CAR `--move` / `--import`):

- **Сужение области видимости VFS внутри процесса (`MC-3.1`, `MC-3.4`, `MC-3.8`):** до формирования любого запроса к модели `agent` открывает выбранный каталог `<dir>` (`ram:` по умолчанию; `<dir>` передаётся первым аргументом, чтобы правило `REQUEST_FILE` в оболочке ограничило `SLOT_FILE` его томом и родителем), создаёт суженную capability `vfs.wit` `scope` непосредственно в `SLOT_VFS` вызовом `Dir::scope(mode != PermissionMode::Plan, SLOT_VFS)` и немедленно сбрасывает `SLOT_FILE`, `SLOT_STOREFS` и прежний `SLOT_VFS`. И `agent data/proj`, и `agent data/proj/` ограничивают `SLOT_VFS` одним каталогом `data/proj` (для самого корня `data/` указывается `agent data/`, чтобы правило родительского каталога в оболочке выбрало `data`, а не доступный только для чтения корень загрузочного тома). Относительные пути инструментов дополнительно отвергают `..`, префиксы томов (`:`), ведущие `/` и `\`.
- **Режимы разрешений и журнал аудита (`MC-10.3`):**
  - `ask` (по умолчанию): каждый меняющий состояние вызов (`write_file`, `edit_file`, `make_dir`, `run_command`, изменяющий MCP-инструмент) показывает построчный unified diff или предпросмотр команды в модальном окне `mind::tui` и ждёт ответа пользователя: `Y` (разрешить один раз), `A` (разрешить инструмент на текущую сессию) или `N` / `Esc` (отказать). В пакетном режиме `-p` меняющие состояние инструменты отклоняются, если они явно не перечислены в `--allow <tool,...>`.
  - `allow` (`--mode allow` или `F2` / `/mode allow`): разрешает меняющие состояние инструменты в пределах выбранного каталога проекта на текущую сессию.
  - `plan` (`--mode plan` или `F2` / `/mode plan`): режим только для чтения; любые изменяющие инструменты отклоняются (а при запуске с `--mode plan` сама capability области VFS создаётся только для чтения).
  - Каждая попытка изменения и решение пользователя записываются в системный журнал `logd` (`dmesg`) строкой `[AGENT] AUDIT <tool> ... (MC-10.3)`, тогда как обычный вывод `println!` остаётся локальным (`mind::log::keep_output_local()`).
- **Недоверенные данные от инструментов (`MC-3.9`, `MC-11.5`):** содержимое файлов, списки каталогов, вывод команд оболочки, текст веб-страниц `fetch_url` и ответы MCP-серверов трактуются строго как недоверенные данные; политика `PermissionPolicy` может быть изменена только флагами запуска или прямым вводом пользователя с клавиатуры.
- **Чтение текста веб-страниц по согласию (`fetch_url`, `MC-11.5`, `MC-11.6`, `MC-11.11`):** загружает один URL `https://` только для чтения через `BADGE_TLS_NO_DEVICE`, разбирает заголовки HTTP в `SLOT_PARSE`, проходит до 5 перенаправлений только по HTTPS (отклоняя открытый `http://` и понижение HTTPS -> HTTP со ссылкой на `(MC-11.6)`), распаковывает `gzip`/`deflate` объёмом до 256 КиБ, не загружает никаких подресурсов или изображений и приводит HTML или текст к ограниченному UTF-8 с видимыми ссылками (вырезая `<script>`, `<style>`, комментарии, элементы с `hidden` / `aria-hidden="true"` / `display:none` / `visibility:hidden`, ссылки `javascript:`/`data:` и управляющие/bidi-символы Unicode). Требует одобрения пользователя в режимах `ask` и `plan` (или `--allow fetch_url` в пакетном `-p`), соблюдает статическое разрешение `netpolicy` либо интерактивный запрос `socket::ask` (`--no-ask` запрещает интерактивные сетевые запросы) и пишет `[AGENT] AUDIT fetch_url ... (MC-10.3)`.
- **Автоматическое определение окна контекста и предварительный подсчёт токенов (`MC-12.3`):** при старте сессии с окном по умолчанию `agent` один раз запрашивает `GET /v1/models/{id}` (или `/v1beta/models/{id}`), принимая заявленный моделью предел `max_input_tokens` / `inputTokenLimit`; когда оценка заполнения контекста достигает 50 % активного окна, `agent` вызывает предварительный `count_tokens` (`[preflight] input_tokens=... (provider-exact)` или `(estimated — ..., MC-12.3)`) и при заполнении >= 80 % сжимает ранние ходы перед отправкой запроса.
- **Команды оболочки (`SLOT_SHELL`):** `run_command` передаёт одну строку длиной до 240 байт через `shell.wit` `run`, когда `agent` запущен из окна оболочки в `wm` (`Ctrl+Alt+F5`), наследуя собственное правило оболочки с подтверждением команд, меняющих состояние машины.
- **Параллельные подагенты только для чтения (`spawn_readers`, `MC-3.8`):** позволяет модели делегировать от 1 до 4 ограниченных исследовательских подзадач (`MAX_SUBAGENT_TURNS = 6`, глубина = 1) внутри суженной области `Dir::scope` со строго читающим набором инструментов (`read_file`, `list_dir`, `find_files`, `grep_files` / `grep_search`). Любой подделанный моделью вызов записи, оболочки, сети, диалога, вложенного `spawn_readers` или MCP внутри подагента немедленно отклоняется со ссылкой на `(MC-3.8)`. Расход токенов подагентов суммируется в общий счётчик родительской сессии, а промежуточные чтения файлов не засоряют родительский контекст.
- **HTTPS-серверы инструментов Model Context Protocol (`MCP`, `agent/src/mcp.rs`, `MC-10.3`, `MC-11.5`, `MC-11.6`, `MC-11.11`, `MC-12.4`):** настраиваются командой `agent --line mcp add <имя> <https://хост[:порт]/путь> <read-only|mutating> "<заявленные_полномочия>"` (хранятся в `agent.conf`; открытый `http://` отклоняется со ссылкой на `MC-11.6`). При старте сессии `agent` выполняет рукопожатие MCP JSON-RPC 2.0 `initialize` (проверяя закреплённые версии протокола `"2025-03-26"` или `"2024-11-05"` по `MC-12.4`), `notifications/initialized` и `tools/list` через `BADGE_TLS_NO_DEVICE` и `SLOT_PARSE`, публикуя обнаруженные инструменты как `mcp__<сервер>__<инструмент>` с указанием заявленных полномочий. Изменяющие (`mutating`) MCP-серверы отклоняются в режиме `plan` и проводятся через журнал эффектов (`MC-6.10`); любой вызов MCP требует подтверждения пользователя в `ask` (с показом URL сервера, заявленных полномочий и JSON-аргументов) либо `--allow`, очищается от управляющих и bidi-байтов (`MC-11.5`) и фиксируется записью `[AGENT] AUDIT mcp__... (MC-10.3)` в `logd`.
- **Двухфазный журнал эффектов и контрольные точки `mind::checkpoint` формата 4 (`SLOT_BLOCKSTORE`, `MC-6.10`, `MC-6.11`, `MC-6.12`, Приложение Б.4, [313](../../issues-done/313-persistent-actors.done)):**
  - Перед исполнением любого одобренного изменяющего инструмента (`write_file`, `edit_file`, `make_dir`, `run_command` или `mutating` MCP) `agent` записывает `Outcome::Pending` (с блоком `tool_use` в `session.messages` без `tool_result`) и немедленно сохраняет контрольную точку; сразу после завершения вызова прикрепляет `tool_result`, фиксирует `Outcome::Done` или `Outcome::Failed` и сохраняет контрольную точку повторно.
  - При восстановлении (`--resume`) любой прерванный вызов с `Outcome::Pending` или без `tool_result` **никогда** не запускается повторно вслепую: `agent` прикрепляет `tool_result` с `is_error: true` и текстом `"outcome unknown: interrupted during tool execution; inspect state before repeating (MC-6.10, Appendix B.4)"` и выводит заметное уведомление `[reconciled]`.
  - При наличии `SLOT_BLOCKSTORE` сессии хранятся как контрольные точки `mind::checkpoint` формата 4 (`CONTRACT = "agent"`, `VERSION = 1`, `SCHEMA = 1`) под именами `checkpoint/agent.<id>` и `checkpoint/agent.<id>/state` с разбиением состояний > 16 КиБ на проверенные блоки `mind::dag`, описанием логических потребностей `Need` для `checkpoint::rebind` (`MC-6.11`), немедленным коммитом захвата эпохи при `--resume` для отсечения устаревших параллельных экземпляров (`EXIT_FENCED = 75`, `MC-6.12`) и поддержкой освобождения/экспорта в архив CAR v1 (`agent <путь.car> --line --move <id>`) и импорта (`agent <путь.car> --line --import`) между хранилищами и ВМ (при отсутствии `SLOT_BLOCKSTORE` используется резервное хранение в `system/own/agent/sessions/<id>.json`). Ключи API хранятся исключительно в `keystore` (`system/keystore/secrets/agent.kept`) и никогда не попадают в контрольные точки, архивы CAR или файлы сессий (`MC-10.3`, `MC-11.9`).

### Примеры использования

```text
# 1. Сохранить ключ API в keystore (без эха) и настроить профиль:
agent --line key set anthropic
agent --line config set claude --format anthropic \
    --url https://api.anthropic.com/v1/messages \
    --model <выбранная-модель> --key anthropic \
    --context-window 200000 --default

# 2. Интерактивный TUI (на экране консоли или в изменяемом окне при запуске из окна оболочки в wm):
agent data/proj/
agent data/proj/ --resume

# 3. Настроить HTTPS MCP-сервер (с заявленными полномочиями), просмотреть модели или выполнить задачу в пакетном режиме:
agent --line mcp add tracker https://mcp.example.com/rpc read-only "Читает трекер задач проекта"
agent --line mcp list
agent --line models
agent --line models -f nnd
agent data/proj/ --line -p "Кратко опиши hello.txt"
agent data/proj/ --line --allow edit_file,write_file,fetch_url -p "Обнови статус в hello.txt" --json

# 4. Список сессий, освобождение/перенос (`MC-6.12`) и импорт контрольных точек формата 4 между хранилищами (`313`):
agent --line sessions
agent data/s0001.car --line --move s0001
agent data/s0001.car --line --import
```

Клавиши и команды в TUI: `Enter` отправляет запрос, `Esc` отменяет текущий потоковый ответ (или завершает программу при пустой строке ввода в состоянии покоя), `F2` (или `/mode ask|allow|plan`) переключает режим разрешений, `PgUp`/`PgDn` прокручивает историю, `/models` выводит список моделей активного провайдера (или `nnd`), `/count` выполняет предварительный подсчёт токенов текущей сессии, `/compact` сжимает ранние ходы, а `/quit` сохраняет сессию и выходит.

## Свидетельства испытаний и текущие границы (MC-12.1, MC-12.3)

Полная сводка полномочий, доверенной вычислительной базы (TCB) и неподтверждённых свойств приведена в профиле платформы [docs/profile/agents.md](../profile/agents.md).

- **Проверено на хосте (`scripts/host_tests.sh`):**
  - `tests/llm_host.rs` (12 тестов): потоковая сборка SSE + JSON при разрезе потока на каждой позиции байта (`1..len`) и подаче по 1 байту для Anthropic Messages, OpenAI Chat Completions, OpenAI Responses и Google Gemini; параллельные вызовы инструментов и ответы в одном сообщении; `max_tokens`, `pause_turn`, `refusal`, оборванные потоки и события SSE `error`; классификация кодов HTTP (`429`, `529`, `503`, `500`, `400`, `401`, `404`) и `Retry-After` (секунды и HTTP-дата); Models API (`list_models`, `get_model`) для Anthropic, OpenAI и Gemini; предварительный подсчёт токенов (`ProviderExact` и `Estimated` со ссылкой на `MC-12.3`); мост к локальному `NndBackend` и честный отказ `(MC-12.3)` на генеративный запрос; проверка закреплённых версий (`MC-12.4`); редактирование и зачистка секретов (`MC-10.3`, `MC-11.9`).
  - `tests/ask_host.rs` (5 тестов): разбор аргументов CLI `ask` (`key`, `config`, `models`, `count`, `-f nnd`), отказ на передачу сырых ключей в командной строке и чтение/запись профилей `ask.conf`.
  - `tests/agent_host.rs` (16 тестов): разбор CLI и конфигурации `agent` (`models`, `mcp`, `--move`, `--import`, `--no-ask`, `-f nnd`), точная замена текста и построчный unified diff, изоляция относительных путей (`..`, `:`, `/`, `\`), режимы разрешений (`ask`, `allow`, `plan`, пакетный `--allow`), все встроенные инструменты (включая очистку HTML/текста в `fetch_url`, удаление `<script>`/`<style>`/`hidden`/`display:none`/bidi, перенаправления HTTPS и отказ на понижение до `http://`), параллельные читающие подагенты `spawn_readers` (отказ на подделанные изменяющие и рекурсивные вызовы со ссылкой на `MC-3.8` и учёт токенов), MCP JSON-RPC 2.0 `initialize`/`tools/list`/`tools/call` (проверка версии `MC-12.4`, правила `plan`/`ask` и журналирование изменяющих вызовов), прерывание на каждом шаге до и после изменяющего инструмента со сверкой `"outcome unknown"` (`MC-6.10`, Приложение Б.4), многоблочное сохранение/восстановление DAG в `mind::checkpoint` формата 4 + `rebind` (`MC-6.11`) + отсечение по эпохе двух экземпляров (`MC-6.12`) + перенос CAR `--move`/`--import` между хранилищами (`313`), автоопределение окна контекста + `count_tokens` + сжатие, чтение `AGENTS.md` и маркеры `CacheControl::Ephemeral`, отсутствие секретов в файлах сессий, защита от повышения привилегий через prompt injection и отрисовка `mind::tui`.
- **Проверено в QEMU (`x86-64/QEMU-0`, `tests/qemu_smoke.py --suites ask,agent` против `tests/llm_stub.py` и живого `nnd`; сборка проверена для `x86_64` и `aarch64`):**
  - `--suites ask`: сквозной HTTPS + TLS 1.3 с проверкой тестового УЦ из `tlsroots.pem`, изолированная служба `parse` для заголовков HTTP и JSON, хранение секретов в `keystore` через `secret-line` (без эха) и конвейер stdin, хранение профилей в `SLOT_OWN`, потоковые ответы Anthropic / OpenAI Chat / OpenAI Responses / Gemini, `ask models` и `ask models <id>`, `ask count` (`provider-exact` и `estimated` по `MC-12.3`), `ask models -f nnd` через `SLOT_NN` в сценарии `.msh` без сети (`requires: console nn`) и честный отказ `ask -f nnd` `(MC-12.3)`, конвейерные запросы, восстановление после `429` + `Retry-After`, отказ на `http://` и недоверенный сертификат, интерактивное разрешение на поток (`N` — отказ, `O` — один раз) и отсутствие сырых ключей в логах консоли и `dmesg`.
  - `--suites agent`: сужение VFS внутри процесса (`Dir::scope`) для `data/proj` и `data/proj/`, загрузка `AGENTS.md` и маркеры `cache_control` на проводе, автоопределение окна контекста через `GET /v1/models/{id}`, интерактивное ревью diff в TUI (`N` оставляет `data/proj/hello.txt` без изменений на диске; повтор `N` -> `Y` обновляет файл и список задач `update_tasks`), запуск в окне `wm` с исполнением `run_command` (`hostname`) через `shell.wit` `run` и блокировкой инъекций из `untrusted.txt` (`../escaped.txt`, `system:keystore/secrets`, несанкционированный `injected.txt`), `agent --line models`, `agent --line models -f nnd` и отказ `agent -f nnd` `(MC-12.3)`, предварительный `POST /v1/messages/count_tokens`, `fetch_url` по согласию (отказ без `--allow fetch_url`, распаковка gzip HTML после редиректа с удалением `<script>` и `display:none`, отказ на понижение HTTPS -> HTTP со ссылкой на `MC-11.6`, блокировка инъекций из видимого HTML), читающие подагенты `spawn_readers` (`MC-3.8`), HTTPS MCP-серверы `read-only` и `mutating` (отказ `mutating` в `plan` + аудит в `dmesg`), контрольные точки формата 4 в `SLOT_BLOCKSTORE` (`checkpoint/agent.s0001` и `/state`), реальное уничтожение процесса (`kill`) посреди изменяющего вызова MCP со сверкой `"outcome unknown"` при `--resume` без повторного вызова (`MC-6.10`, Приложение Б.4), отсечение устаревшего фонового экземпляра по эпохе (`FENCED`, `MC-6.12`), освобождение и перенос через CAR (`--move`) в изолированный домен хранилища (`blocks domain new` + `run -d 1 agent ... --import` + `--resume`, `313`), пакетные режимы `-p` / `--mode plan` / `--allow` / `--json`, аудит в `dmesg` (`MC-10.3`) и отсутствие утечек секретов.
- **Ещё не проверено (MC-12.1, MC-12.3):**
  - Живые сеансы `ask` и `agent` (потоковые ответы, Models API, `count_tokens` и `fetch_url` реальных публичных HTTPS-страниц) через физическую сеть на реальной машине (включая MacBook Pro) с ключом сопровождающего; задачи `260-AGT-0002`, `260-AGT-0003` и `260-AGT-0004` остаются открытыми для этой проверки, а локальная авторегрессионная генерация текста в `nnd` ждёт рантайма декодерных трансформеров из [262](../../issues/262-model-runtime-on-the-machines-full-hardware.md).
  - Прогон наборов `--suites ask,agent` под `aarch64/QEMU-virt-0` (для `aarch64` проверена чистая сборка образов `ARCH=aarch64 ./02_build.sh`; свидетельства исполнения в QEMU записаны для `x86-64/QEMU-0`, MC-12.1).
  - Запуск `agent <dir>` из файлового менеджера `fm` с передачей области каталога и выделенный пункт меню в `wm` относятся к треку `APP` (`issues/requests-APP.md`).
