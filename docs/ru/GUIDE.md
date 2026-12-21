# Руководство разработчика

Здесь описан каждый сценарий клиента: что вызвать, что придёт в ответ, какие
бывают ошибки. Примеры на Rust; для Kotlin и Swift имена те же, только в
camelCase (`send_message` → `sendMessage`), а UIN — просто число.

- [1. Главная идея](#1-главная-идея)
- [2. Подключение](#2-подключение)
- [3. События](#3-события)
- [4. Статус](#4-статус)
- [5. Сообщения](#5-сообщения)
- [6. Контакт-лист](#6-контакт-лист)
- [7. Авторизация](#7-авторизация)
- [8. Приватность и игнор](#8-приватность-и-игнор)
- [9. Поиск и анкеты](#9-поиск-и-анкеты)
- [10. Свой профиль и пароль](#10-свой-профиль-и-пароль)
- [11. Аватары](#11-аватары)
- [12. Обрывы связи](#12-обрывы-связи)
- [13. Ошибки](#13-ошибки)
- [14. Kotlin и Swift](#14-kotlin-и-swift)
- [15. Частые вопросы](#15-частые-вопросы)

## 1. Главная идея

У клиента есть две части:

| Что | Для чего |
|---|---|
| `Client` | **команды**: отправить, добавить, удалить. Каждая команда — `async`-метод, который ждёт ответа сервера и возвращает `Result`. |
| `Events` | **события**: всё, что случилось само (пришло сообщение, контакт вышел в сеть, связь пропала). |

`Client` можно копировать (`clone()`) и отдавать в разные части приложения: все
копии работают с одним подключением. Блокировок нет: внутри одна задача владеет
сокетом и контакт-листом, а копии `Client` шлют ей команды.

```text
 UI / ViewModel ──команды──▶ Client ──▶ [сессия] ◀──▶ сервер OSCAR
       ▲                                   │
       └──────────── Events ◀──────────────┘
```

Правило: **команда вернула `Ok` — сервер подтвердил изменение**. Контакт-лист
внутри SDK меняется только после подтверждения, поэтому он всегда совпадает с
сервером.

## 2. Подключение

```rust
use oscar_client::{Client, Config, Credentials, Status};
use std::time::Duration;

let config = Config::new("jimm.online", 5190)
    .with_initial_status(Status::Online)
    .with_request_timeout(Duration::from_secs(20));

let credentials = Credentials::new("100001".parse()?, "secret");
let (client, mut events) = Client::connect(config, credentials).await?;
```

`connect` завершается, когда клиент полностью вошёл: контакт-лист загружен,
статус выставлен, офлайн-сообщения запрошены. Если пароль неверный, вернётся
`Error::LoginRefused`.

Настройки `Config`:

| Метод | По умолчанию | Что делает |
|---|---|---|
| `with_tls(true)` | выкл. | TLS (нужна фича `tls`) |
| `with_initial_status(s)` | `Online` | статус сразу после входа |
| `with_client(ClientIdentity)` | «jimm-oscar-sdk 0.7.4» | имя и версия клиента, которые видит сервер |
| `with_legacy_charset(c)` | `Windows1251` | кодировка старых клиентов (Jimm на J2ME, QIP 2005) |
| `with_request_timeout(d)` | 20 с | сколько ждать ответа на команду |
| `with_keepalive_interval(d)` | 60 с | как часто слать пинг |
| `with_offline_messages(bool)` | вкл. | забирать офлайн-сообщения после входа |
| `with_reconnect(ReconnectPolicy)` | вкл., 1 с → 1 мин | переподключение, см. [раздел 12](#12-обрывы-связи) |
| `with_password_change_without_tls(bool)` | выкл. | разрешить `change_password` без TLS |
| `with_profile(ClientProfile)` | Jimm | каким клиентом представляться, см. [раздел 4](#4-статус) |
| `with_status_text(text)` | пусто | текстовый статус сразу после входа |
| `with_x_status(Option<XStatus>)` | нет | x-статус (настроение) сразу после входа |
| `with_x_status_text(title, description)` | пусто | заголовок и описание x-статуса, см. [раздел 4](#4-статус) |
| `with_away_message(text)` | пусто | away-сообщение, см. [раздел 4](#4-статус) |
| `with_roster_cache(&[u8])` | нет | контакт-лист из прошлого запуска, см. [раздел 6](#6-контакт-лист) |

Пароль в `Credentials` не попадает в логи: `Debug` выводит `<redacted>`.

**Вне тестового стенда включайте TLS.** Без него сам пароль не передаётся, но
тот, кто записал трафик, может подобрать пароль из 6–8 символов по обмену при
входе, а по куки, которая идёт открыто, — перехватить сессию. Сообщения тоже
идут незашифрованными.

Порт и TLS задаются отдельно: `Config::new(host, 5190)` подключается без
шифрования, `Config::new(host, 5193).with_tls(true)` — по TLS (на 5193
open-oscar-server за nginx обычно принимает TLS). После проверки пароля сервер
называет адрес сервера сообщений (BOS), и SDK идёт туда с той же настройкой
`tls`. Сервер, к которому пришли по TLS, называет свой TLS-адрес
(`OSCAR_ADVERTISED_LISTENERS_SSL`), так что вся сессия остаётся зашифрованной;
если этот адрес ведёт на порт без TLS, вход падает после проверки пароля.

Выход:

```rust
client.disconnect().await?;   // придёт Event::Disconnected { reason: Requested }
```

## 3. События

```rust
use oscar_client::Event;

while let Some(event) = events.recv().await {
    match event {
        Event::Connected { uin, status } => {}
        Event::RosterLoaded(roster) => show_roster(&roster),
        Event::RosterChanged(roster) => show_roster(&roster),
        Event::PresenceChanged { uin, presence } => update_dot(uin, &presence),
        Event::MessageReceived(msg) => show_message(&msg),
        Event::MessageAcked { to, id } => mark_delivered(to, id),
        Event::StatusRequested { uin, what } => note_reader(uin, what),
        Event::CustomReceived { from, capability, payload, id } => on_custom(from, &payload),
        Event::Typing { uin, state } => show_typing(uin, state),
        Event::AuthorizationRequested { uin, reason } => ask_user(uin, &reason),
        Event::AuthorizationReplied { uin, granted, reason } => {}
        Event::AddedBy { uin } => {}
        Event::Warned { level } => {}
        Event::RateLimited => slow_down(),
        Event::Reconnecting { attempt, delay } => show_banner(),
        Event::Disconnected { reason } => {}
        _ => {}  // перечисление может пополняться
    }
}
```

| Событие | Когда приходит |
|---|---|
| `Connected` | после входа и после каждого переподключения |
| `RosterLoaded` | сразу после входа: весь контакт-лист |
| `RosterChanged` | список изменился: своя команда или изменение с другого устройства |
| `PresenceChanged` | контакт вошёл, вышел, сменил статус или аватар |
| `MessageReceived` | новое сообщение; `msg.offline == true` — пришло, пока вы были не в сети |
| `MessageAcked` | сервер принял ваше сообщение |
| `StatusRequested` | другой клиент прочитал ваше away-сообщение или описание x-статуса (`what`); SDK уже ответил |
| `CustomReceived` | другой клиент прислал свои данные через `send_custom` (см. [Свои данные](#свои-данные)) |
| `Typing` | собеседник печатает, остановился или стёр текст |
| `AuthorizationRequested` | кто-то хочет добавить вас |
| `AuthorizationReplied` | ответ на ваш запрос |
| `AddedBy` | вас добавили в список без запроса |
| `RateLimited` | вы шлёте слишком часто, сервер начинает тормозить |
| `Reconnecting` | SDK переподключается, следующая попытка через `delay` |
| `EventsDropped` | события не успели прочитать: хранится не больше `EVENT_QUEUE_LIMIT` (10 000), самые старые `count` выброшены; перечитайте контакт-лист |
| `Disconnected` | связь разорвана; причина в `reason` |

Не делайте в цикле событий долгую работу: пока он стоит, события копятся в
очереди. Долгие вызовы выносите в `tokio::spawn`.

## 4. Статус

```rust
client.set_status(Status::Away).await?;
client.set_status(Status::Invisible).await?;
client.set_idle(Duration::from_secs(300)).await?;   // «неактивен 5 минут»
client.set_idle(Duration::ZERO).await?;             // снова активен
```

Статусы: `Online`, `Away`, `NotAvailable`, `Occupied`, `DoNotDisturb`,
`FreeForChat`, `Invisible` и пять статусов из ICQ 6 и QIP: `Lunch` («Обедаю»),
`Evil` («Злой»), `Depression` («Депрессия»), `AtHome` («Дома»), `AtWork`
(«На работе»). Клиенты старше них видят «Обедаю» как «Отошёл», а остальные
четыре как «В сети». Последний выбранный статус сохраняется после
переподключения.

Статус контакта:

```rust
use oscar_client::Presence;

match contact.presence {
    Presence::Offline => "не в сети",
    Presence::Online(info) => match info.status { /* ... */ },
}
```

В `OnlineInfo` также есть `idle` (сколько неактивен), `online_since`,
`avatar` и то, что описано ниже.

### Текстовый статус и x-статус

```rust
use oscar_client::XStatus;

client.set_status_text("на море 🌊").await?;            // "" — убрать
client.set_x_status(XStatus::new(10)).await?;            // «Слушаю музыку»; None — убрать
```

Текст — до 251 байта UTF-8 (`MAX_STATUS_TEXT_BYTES`), длиннее даёт
`InvalidArgument`. X-статус — одна из 36 иконок настроения, как в Jimm, QIP и
Miranda: `XStatus::new(id)` для id от 0 до 35, `XStatus::all()` — весь список,
`label()` — английское название. Оба сохраняются после переподключения.

У контакта: `info.status_text: Option<String>` и `info.x_status: Option<XStatus>`.

### Заголовок и описание x-статуса

QIP, Miranda и ICQ 5 показывают под иконкой настроения заголовок и описание.
В присутствие они не входят: клиент спрашивает их, когда пользователь
открывает контакт, а клиент собеседника отвечает.

```rust
client.set_x_status_text("Слушаю", "Кино — «Группа крови»").await?;
let text = client.fetch_x_status_text(uin).await?;   // Option<XStatusText>
```

Пока x-статус установлен, SDK отвечает на такие вопросы сам. Если заголовка
и описания нет, он отвечает названием настроения. Заголовок до 128 байт
(`MAX_X_STATUS_TITLE_BYTES`), описание до 1024 (`MAX_X_STATUS_DESCRIPTION_BYTES`).
`fetch_x_status_text` возвращает `None`, если текста нет, контакт не в сети
или его клиент не ответил за 5 секунд. Многие клиенты не отвечают никогда.

### Away-сообщение

Текст, который получают те, кто спросил, пока вы отошли:

```rust
client.set_away_message("Вернусь в пять").await?;   // "" очищает
client.set_status(Status::Away).await?;
let theirs = client.fetch_away_message(uin).await?;   // Option<String>
```

Его отдают только в статусах «Отошёл», «Недоступен», «Занят» и «Не
беспокоить». В «В сети», «Готов поболтать» и «Невидимый» сервер его не
хранит: иначе AIM-клиенты видели бы вас отошедшим. До 1024 байт
(`MAX_AWAY_MESSAGE_BYTES`).

`fetch_away_message` сначала спрашивает сервер. Старые ICQ-клиенты (QIP,
Miranda, Jimm, &RQ) держат сообщение у себя. Если собеседник отошёл в таком
клиенте, SDK спрашивает этот клиент и ждёт ответа до 5 секунд. На такие же
вопросы от них SDK отвечает сам.

`Event::StatusRequested { uin, what }` сообщает, кто прочитал ваше
away-сообщение или описание x-статуса. В Jimm это называлось «волшебный глаз».

### Клиент собеседника

`info.client: Option<ClientInfo>` — с какого клиента сидит контакт: `name`
(`QIP`, `Miranda`, `Jimm`, `ICQ 6`, `Kopete`, …) и `version`, если клиент её
сообщает. Определяется по capabilities и «отпечаткам» в данных прямого
соединения, по правилам Jimm. Официальные клиенты часто сообщают о себе
слишком мало — тогда `None`. Сырые capabilities — в `info.capabilities`.

### Каким клиентом представляться

```rust
use oscar_client::KnownClient;

let config = Config::new("jimm.online", 5190)
    .with_profile(KnownClient::Qip2005.profile());
```

По умолчанию SDK представляется как Jimm. Пресеты `KnownClient`: Jimm,
Miranda, QIP 2005, QIP Infium, QIP PDA (Symbian и Windows), ICQ 5.1, ICQ 6,
&RQ, R&Q, Kopete, Mac ICQ, StICQ, VmICQ, mChat; `KnownClient::ALL` — весь
список, `key()` — короткое имя (`qip_2005`) для настроек. Свой вариант —
`ClientProfile { capabilities, dc_info }`.

## 5. Сообщения

```rust
let bob: Uin = "100002".parse()?;
let id = client.send_message(bob, "Привет 👋").await?;
```

- `Ok(id)` значит, что сервер принял сообщение. Если получатель не в сети,
  сервер сохранит его как офлайн-сообщение.
- `id` — это cookie сообщения в OSCAR, случайное `u64`, которое выбирает SDK.
  Получатель видит то же число в `msg.id`, и его же несёт `MessageAcked`. SDK
  не придаёт ему смысла: на нём можно строить свои функции, например
  подтверждения прочтения, правку или удаление. В C-библиотеке и обёртках это
  строка из 16 шестнадцатеричных цифр: PHP, Dart и JavaScript теряют цифры
  больших чисел в JSON.
- Текст отправляется в лучшей кодировке: ASCII как есть, остальное UTF-16, так
  что кириллица и эмодзи доходят без потерь.
- Текст длиннее `MAX_MESSAGE_BYTES` (8000 байт в кодировке отправки: ~8000
  латинских букв или ~4000 символов кириллицы) SDK не отправит и вернёт
  `Error::InvalidArgument`. Старые клиенты могут не показать и меньшее,
  поэтому длинный текст лучше резать на части самим.

Входящие:

```rust
Event::MessageReceived(msg) => {
    msg.from;      // Uin
    msg.text;      // String, уже раскодирован
    msg.kind;      // Text | AutoReply | Url
    msg.sent_at;   // Some(время) для офлайн-сообщений
    msg.offline;   // true, если сообщение ждало на сервере
    msg.id;        // Some(cookie), как его выбрал отправитель; None из офлайн-хранилища ICQ
}
```

Кодировку разбирать не нужно: SDK понимает UTF-16, UTF-8 и cp1251 от старых
клиентов.

«Печатает…»:

```rust
use oscar_client::TypingState;
client.set_typing(bob, TypingState::Typing).await?;
client.set_typing(bob, TypingState::Stopped).await?;
```

### Свои данные

Звонки, подтверждения прочтения и другие функции вашего приложения ходят
между клиентами как свои данные. SDK переносит байты и не придаёт им смысла:
что внутри, решает приложение.

```rust
const CALLS: [u8; 16] = *b"JimmVoiceCalls01"; // 16-байтная метка вашего приложения
let id = client.send_custom(bob, CALLS, signal_json).await?;

// на другой стороне
Event::CustomReceived { from, capability, payload, id } if capability == CALLS => {
    handle_call_signal(from, &payload);
}
```

- В протоколе это сообщение канала 2 (rendezvous) с вашей меткой и данными в
  TLV `0x2711`: байт в байт так, как jimmapp шлёт звонки и подтверждения
  прочтения. Клиенты, не знающие метку, его пропускают.
- `Ok(id)` значит, что сервер принял сообщение. Сервер такие сообщения не
  хранит: если получатель не в сети, `send_custom` вернёт `Error::Server`.
- Не больше `MAX_CUSTOM_BYTES` (8000) байт, и SDK их не режет. Данные
  побольше приложение режет само, как jimmapp режет сигналы звонков.
- Метки server relay и Xtraz принадлежат SDK, с ними отправка запрещена.
- Объявите метки, которые понимает ваш клиент, чтобы другие знали, кому
  предлагать функцию: в Rust добавьте их в `config.profile.capabilities` до
  подключения; в C-библиотеке и обёртках передайте опцию входа
  `capabilities` (не больше `MAX_OWN_CAPABILITIES`, 16). Другие видят их в
  присутствии контакта (`OnlineInfo::capabilities`, в JSON —
  `presence.capabilities` в hex). При смене статуса или настроения они
  сохраняются.
- Начинайте метку с названия своего приложения (`Jimm…`, `MyApp…`): два
  приложения с одинаковой меткой примут данные друг друга за свои.
- Подтверждение прочтения — это тогда ваши данные, где сообщение указано по
  его `msg.id`.

В C-библиотеке и обёртках метка — 32 шестнадцатеричные цифры, данные — base64
в JSON; обёртки принимают и отдают байты.

## 6. Контакт-лист

```rust
let roster = client.roster().await?;   // снимок, без запроса к серверу

for group in roster.groups() {
    println!("{} ({})", group.name, group.id);
    for uin in &group.contacts {
        let c = roster.contact(*uin).unwrap();
        println!("  {} {:?}", c.display_name(), c.presence);
    }
}
```

| Действие | Вызов | Ошибки |
|---|---|---|
| создать группу | `add_group("Работа") -> u16` | `AlreadyExists` |
| переименовать группу | `rename_group(id, "Новое")` | `NotFound` |
| удалить группу | `remove_group(id)` | `NotFound`, `InvalidArgument`, если в группе есть контакты |
| добавить контакт | `add_contact(uin, group_id, Some("Боб"), "Добавь меня")` | `AlreadyExists`, `NotFound` (нет группы) |
| удалить контакт | `remove_contact(uin)` | `NotFound` |
| алиас | `rename_contact(uin, Some("Боб"))`, `None` — убрать | `NotFound` |
| переместить | `move_contact(uin, group_id)` | `NotFound` |

`add_contact` сам разбирается с авторизацией:

```rust
use oscar_client::AddContactOutcome;

match client.add_contact(bob, group, None, "Привет, добавь меня").await? {
    AddContactOutcome::Added => {}
    AddContactOutcome::AuthorizationRequested => {
        // контакт в списке с пометкой «ждёт авторизации»,
        // запрос с текстом уже отправлен
    }
}
```

У такого контакта `awaiting_authorization == true`, пока он не ответит.

### Кэш контакт-листа

Чтобы не качать весь список при каждом входе (на мобильном это заметный
трафик), сохраните его и отдайте при следующем запуске:

```rust
// после Event::RosterLoaded или в любой момент
let cache: Vec<u8> = client.roster().await?.to_cache();
// ... сохранить в файл, отдельно для каждого аккаунта ...

let config = Config::new("jimm.online", 5190).with_roster_cache(&cache);
```

При входе SDK спрашивает сервер, менялся ли список с момента кэша. Если нет —
берёт список из кэша, если да — скачивает заново. Повреждённый кэш молча
игнорируется. При переподключении SDK так же сверяет текущий список сам.

### Люди не из контакт-листа

Узнать, в сети ли человек, которого нет в контакт-листе (например, собеседник
в открытом чате):

```rust
client.watch_presence(&[uin]).await?;
```

`PresenceChanged` приходит сразу, если человек в сети, и потом при каждой
смене статуса. Контакт-лист не меняется. Сервер забывает запрос вместе с
соединением: после переподключения повторите его на `Event::Connected`. Кто
требует авторизацию (у новых аккаунтов она включена) и не дал её, остаётся
скрытым.

## 7. Авторизация

```rust
// вас просят добавить
Event::AuthorizationRequested { uin, reason } => {
    client.respond_authorization(uin, true, "Добро пожаловать").await?;
    // или false и причина отказа
}

// ответ на ваш запрос
Event::AuthorizationReplied { uin, granted, reason } => {}
```

Другие вызовы:

| Вызов | Что делает |
|---|---|
| `request_authorization(uin, "текст")` | повторить запрос |
| `pre_authorize(uin)` | разрешить заранее, до запроса |
| `remove_self_from(uin)` | убрать себя из чужого списка |
| `set_auth_required(true, web_aware)` | требовать авторизацию, чтобы вас добавили |

## 8. Приватность и игнор

```rust
use oscar_client::{ListKind, PrivacyMode};

client.ignore(spammer).await?;            // сообщения от него не приходят
client.unignore(spammer).await?;

client.add_to_list(ListKind::Visible, friend).await?;
client.add_to_list(ListKind::Invisible, boss).await?;
client.remove_from_list(ListKind::Invisible, boss).await?;

client.set_privacy_mode(PrivacyMode::BlockInvisibleList).await?;
```

| Режим | Кто вас видит |
|---|---|
| `AllowAll` | все |
| `BlockAll` | никто |
| `AllowVisibleList` | только видимый список |
| `BlockInvisibleList` | все, кроме невидимого списка |
| `AllowContactList` | только контакты |

Текущее состояние: `roster.list(ListKind::Ignore)` и `roster.privacy_mode()`.

## 9. Поиск и анкеты

```rust
use oscar_client::SearchQuery;

let hits = client.search(SearchQuery::Uin(uin)).await?;
let hits = client.search(SearchQuery::Email("bob@mail.ru".into())).await?;
let hits = client.search(SearchQuery::Name {
    first_name: "Боб".into(),
    last_name: String::new(),
    nickname: String::new(),
}).await?;
```

Несколько условий сразу, как ищет jimmapp (White Pages): должны совпасть все
заданные поля, пустые не передаются.

```rust
use oscar_client::WhitePagesQuery;

let hits = client.search(SearchQuery::WhitePages(WhitePagesQuery {
    first_name: "Боб".into(),
    city: "Київ".into(),
    online_only: true,
    ..WhitePagesQuery::default()
})).await?;
// все подряд: без условий, но с `everyone: true`
```

Поля: `uin`, `nickname`, `first_name`, `last_name`, `email`, `city`,
`keyword` (этот сервер сверяет его с интересами пользователей), `online_only`
(сам по себе не условие) и `everyone`. Запрос без условий — это
`Error::InvalidArgument`. В C-библиотеке и обёртках — `search_white_pages` /
`SearchWhitePages` / `searchWhitePages`.

Пустой результат — это `Ok(vec![])`, а не ошибка. По e-mail находятся только
те, кто разрешил его показывать (`publish_email: true` в своей анкете).
Возраст в результате сервер считает по дате рождения. В `SearchHit` есть ник,
имена, e-mail, пол, возраст, онлайн ли пользователь и нужна ли авторизация.

Анкеты:

```rust
let short = client.short_info(uin).await?;     // ник, имя, e-mail
let full = client.full_profile(uin).await?;    // всё сразу
full.basic.city; full.more.age; full.work.company; full.notes;
```

## 10. Свой профиль и пароль

```rust
use oscar_client::BasicInfo;

let mut basic = client.full_profile(client.uin()).await?.basic;
basic.nickname = "Алиса".into();
basic.city = "Киев".into();
client.update_basic_info(basic).await?;

client.update_more_info(more).await?;    // возраст, пол, день рождения, сайт
client.update_work_info(work).await?;    // компания, должность
client.update_notes("Пишу на Rust").await?;
```

Сначала прочитайте анкету и потом меняйте поля: обновление перезаписывает
раздел целиком.

Пароль:

```rust
client.change_password("newpass").await?;
```

ICQ-сервер принимает пароли из 6–8 символов ASCII. Новый пароль сразу
используется для переподключения.

Новый пароль идёт открытым текстом, поэтому без TLS `change_password`
возвращает `InvalidArgument`, если не разрешить это через
`with_password_change_without_tls(true)`. Если ответ не пришёл (например,
`Timeout`), сервер мог всё же сменить пароль: SDK помнит оба и, если при
переподключении старый не подойдёт, войдёт с новым.

## 11. Аватары

```rust
let png = std::fs::read("me.png")?;
let id = client.set_avatar(png).await?;          // JPEG, GIF или PNG, до 64 КБ
client.clear_avatar().await?;                    // убрать аватар

// чужой аватар
if let Presence::Online(info) = &contact.presence {
    if let Some(avatar) = &info.avatar {
        let bytes = client.fetch_avatar(contact.uin, avatar).await?;
        // кешируйте по avatar.hash_hex()
    }
}
```

Смена аватара у контакта приходит как `PresenceChanged` с новым `avatar`.

## 12. Обрывы связи

По умолчанию SDK переподключается сам: через 1 с, 2 с, 4 с и так далее до
1 минуты, без ограничения попыток.

```text
Disconnected{Network} → Reconnecting{1, 1s} → Reconnecting{2, 2s} → Connected → RosterLoaded
```

После переподключения SDK сверяет контакт-лист (скачивает его, только если он
изменился), восстанавливает статус, текстовый статус, x-статус и away-сообщение и забирает
офлайн-сообщения. Пока связи нет, в том числе во время попытки
входа, команды сразу возвращают `Error::NotConnected`: покажите пользователю
«нет связи» и повторите позже. Если сервер ответил, что входов с этого IP
слишком много, следующая попытка будет не раньше чем через 65 секунд.

`Disconnected` приходит при каждом разрыве. По `reason` видно, будет ли
переподключение:

| `reason` | Что случилось | Что делать |
|---|---|---|
| `Network(_)`, `ServerClosed` | сеть или сервер | ничего, дальше придёт `Reconnecting` |
| `Requested` | вы вызвали `disconnect()` | ничего |
| `SignedOnElsewhere` | вход с другого устройства | сообщить пользователю |
| `LoginRefused` | пароль сменили на другом устройстве | спросить пароль |
| `GaveUp` | закончились попытки | предложить «переподключиться» |

Свои настройки:

```rust
use oscar_client::ReconnectPolicy;

let policy = ReconnectPolicy {
    max_attempts: Some(10),
    ..ReconnectPolicy::default()
};
let config = Config::new(host, port).with_reconnect(policy);
// без переподключения:
let config = Config::new(host, port).with_reconnect(ReconnectPolicy::disabled());
```

На мобильных телефонах при уходе в фон вызовите `disconnect()`, а при возврате
— снова `connect()`. Push-уведомления о сообщениях шлёт сервер jimm, а не SDK.

### Трафик

`client.traffic()` возвращает, сколько байт отправлено и принято после
`connect`, по всем соединениям: сервер входа, основное соединение и каждое
переподключение. TLS считается так, как идёт по сети; заголовки TCP/IP — нет.
SDK только считает: хранить итоги между запусками и показывать их — дело
приложения. Для одной сессии запомните значение при входе и вычтите его.

```rust
let t = client.traffic();
println!("отправлено {} Б, принято {} Б", t.bytes_sent, t.bytes_received);
```

Обёртки: Go `Traffic()`, Dart `traffic()` (запись `bytesSent`,
`bytesReceived`), Java `traffic()`, PHP `traffic()`, C `traffic`.

## 13. Ошибки

Все методы возвращают `oscar_client::Result<T>`.

| Ошибка | Что значит | Что показать |
|---|---|---|
| `LoginRefused(code)` | неверный UIN или пароль, либо блокировка | «Неверный пароль» |
| `NotFound(what)` | нет такого контакта или группы | обновить список |
| `AlreadyExists(what)` | уже есть | ничего |
| `InvalidArgument(msg)` | неверные данные (пустое имя группы и т. п.) | подсказку |
| `Rejected`, `Server{..}`, `FeedbagRejected(_)` | сервер отказал | «Не удалось» |
| `Timeout` | сервер не ответил вовремя | «Попробуйте ещё раз» |
| `NotConnected` | идёт переподключение | «Нет связи» |
| `Closed` | клиент закрыт | — |
| `Io`, `Protocol`, `Tls` | сеть или повреждённые данные | «Ошибка сети» |

## 14. Kotlin и Swift

Библиотека одна и та же, обёртку генерирует UniFFI. Сборка описана в
[BINDINGS.md](BINDINGS.md).

Kotlin:

```kotlin
import uniffi.jimm_oscar.*

class Listener(private val scope: CoroutineScope) : EventListener {
    override fun onEvent(event: SdkEvent) {
        scope.launch(Dispatchers.Main) {
            when (event) {
                is SdkEvent.MessageReceived -> chat.add(event.message)
                is SdkEvent.PresenceChanged -> roster.update(event.uin, event.presence)
                is SdkEvent.Disconnected -> showOffline(event.reason)
                else -> {}
            }
        }
    }
}

val client = JimmClient.connect(
    ConnectOptions(host = "jimm.online", port = 5190u, uin = 100001u, password = "secret"),
    Listener(viewModelScope),
)
try {
    client.sendMessage(100002u, "Привет")
} catch (e: SdkException.NotConnected) {
    showOffline()
}
```

Swift:

```swift
import jimm_oscar   // имя модуля из jimm_oscarFFI.modulemap

final class Listener: EventListener {
    func onEvent(event: SdkEvent) {
        Task { @MainActor in
            if case let .messageReceived(message) = event {
                chat.append(message)
            }
        }
    }
}

let client = try await JimmClient.connect(
    options: ConnectOptions(host: "jimm.online", port: 5190, uin: 100001, password: "secret"),
    listener: Listener()
)
try await client.sendMessage(to: 100002, text: "Привет")
```

Отличия от Rust-API:

- UIN — обычное число (`UInt32`), а не тип `Uin`;
- `onEvent` вызывается в фоновом потоке, поэтому интерфейс обновляйте через
  главный поток;
- поиск разбит на четыре метода: `searchByUin`, `searchByEmail`, `searchByName`
  и `searchWhitePages(WhitePagesQuery(...))`;
- `profile(uin)` возвращает плоскую запись со всеми полями анкеты; свою анкету
  меняют `updateBasicProfile(BasicProfile)` (ник, имя, фамилия, e-mail, город
  и остальные основные поля) и `updateNotes(text)`, разделы «дополнительно» и
  «работа» здесь недоступны;
- игнор — это `addToList(PrivacyList.IGNORE, uin)`;
- профиль клиента, текстовый статус, x-статус и кэш списка задаются в
  `ConnectOptions` (`clientProfile = "qip_2005"`, `statusText`, `xStatus` —
  номер 0–35, `xStatusTitle`, `xStatusDescription`, `awayMessage`,
  `rosterCache`); кэш берётся из `client.rosterCache()`, списки
  пресетов и x-статусов — `clientProfiles()` и `xStatuses()`;
- `fetchXStatusText(uin)` возвращает запись `XStatusText` (`title`,
  `description`) или null, `fetchAwayMessage(uin)` — строку или null;
  у `SdkEvent.StatusRequested` есть `uin` и `what` (`AWAY_MESSAGE`,
  `X_STATUS`);
- у контакта в `PresenceInfo` есть `statusText`, `xStatus` (`id`, `label`) и
  `client` (`name`, `version`).

## 15. Частые вопросы

**Нужно ли хранить контакт-лист в своей базе?**
Нет, он хранится на сервере. Кешировать можно для быстрого первого экрана, но
после `RosterLoaded` правдой считается то, что пришло.

**Почему `add_contact` вернул `AuthorizationRequested`, хотя контакт в списке?**
Так и должно быть: контакт добавлен с пометкой «ждёт авторизации», и ему ушёл
запрос.

**Можно ли войти одним UIN с двух устройств?**
Сервер оставит только последнее подключение. Первое получит
`Disconnected { reason: SignedOnElsewhere }`.

**Работает ли SDK с другими OSCAR-серверами?**
Да, с любым сервером на open-oscar-server. Возможности jimm (push, история)
идут через HTTP API jimm и в этот SDK не входят.
