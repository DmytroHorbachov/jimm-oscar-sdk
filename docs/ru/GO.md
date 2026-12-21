# Go

Пакет `github.com/DmytroHorbachov/jimm-oscar-sdk/go` (Go 1.23+, cgo). Это
обёртка над C-библиотекой `libjimm_oscar_c` (`crates/oscar-c`). Библиотека
загружается во время работы через `dlopen`, поэтому для сборки программы на Go
она не нужна.

## Требования

- Go 1.23 или новее с cgo: `CGO_ENABLED=1` и компилятор C.
- macOS или Linux (x86_64, aarch64).
- `libjimm_oscar_c.so` / `.dylib`: из релиза на GitHub, из
  `php/lib/<os>-<arch>/` или собрать самому:
  `cargo build --release -p oscar-c --features tls`.

## Установка

```sh
go get github.com/DmytroHorbachov/jimm-oscar-sdk/go@v0.7.4
```

Библиотека ищется в таком порядке:

1. `jimmoscar.Load(path)`, вызванный до `Connect`;
2. переменная окружения `JIMM_OSCAR_LIB`;
3. папка исполняемого файла;
4. системные пути загрузчика (`LD_LIBRARY_PATH`, `DYLD_LIBRARY_PATH`,
   `/usr/local/lib`, ...).

## Пример: эхо-бот

```go
import jimmoscar "github.com/DmytroHorbachov/jimm-oscar-sdk/go"

client, err := jimmoscar.Connect("127.0.0.1", 5190, 100001, os.Getenv("JIMM_PASSWORD"),
    &jimmoscar.Options{TLS: false})
if err != nil {
    log.Fatal(err)
}
defer client.Close()

for ev, err := range client.Events(ctx) {
    if err != nil {
        log.Fatal(err)
    }
    if ev.Type == jimmoscar.EventMessage && ev.Kind != "auto_reply" {
        _ = client.SendMessage(ev.Sender, "echo: "+ev.Text)
    }
}
```

Полная программа с обработкой сигналов: `go/examples/echobot`.

## Как это работает

`Connect` входит в сеть и возвращается, когда загружен контакт-лист.
Соединение живёт в фоновом потоке нативной библиотеки: события копятся там,
пока их не заберут `Poll` или `Events`. После сбоя сети клиент сам
переподключается и сообщает об этом событиями `disconnected` и `reconnecting`.

`Client` можно использовать из нескольких горутин: одна читает события,
другие отправляют. Каждый вызов блокирует свою горутину до ответа сервера.

Ожидание событий ничего не стоит. Одна горутина пакета следит за всеми
клиентами процесса одним нативным вызовом (`jimm_wait`) и просыпается, только
когда у кого-то есть события. Поэтому процесс с сотнями клиентов в простое
спит: ни потока на клиента, ни периодических пробуждений.

Всегда вызывайте `Close`. Клиент, брошенный без `Close`, выйдет из сети,
когда его найдёт сборщик мусора, а это может быть сильно позже. До тех пор он
остаётся онлайн и хранит до 10 000 непрочитанных событий (дальше самые старые
выбрасываются, и событие `events_dropped` сообщает, сколько).

`Load(path)` вызывайте до первого `Connect`; когда библиотека уже загружена,
`Load` с другим путём вернёт `ErrInvalidArgument`.

## Настройки

| Поле | По умолчанию | Что значит |
|---|---|---|
| `TLS` | `false` | подключаться по TLS |
| `InitialStatus` | `online` | статус после входа |
| `ClientName` | `jimm-oscar-sdk` и версия библиотеки | имя клиента, которое видит сервер |
| `LegacyCharset` | `windows1251` | кодировка старых клиентов: `windows1251` или `latin1` |
| `AutoReconnect` | `true` | переподключаться после сбоев сети; задаётся как `jimmoscar.Bool(false)` |
| `RequestTimeoutMs` | `20000` | сколько ждать ответа сервера; не меньше 100 |
| `FetchOfflineMessages` | `true` | загружать офлайн-сообщения после входа |
| `AllowPasswordChangeWithoutTLS` | `false` | разрешить `ChangePassword` без TLS, когда новый пароль идёт открытым текстом |
| `ClientProfile` | Jimm | каким клиентом представляться: `Key` из `jimmoscar.ClientProfiles()`, например `qip_2005` |
| `Capabilities` | нет | свои 16-байтные метки приложения (`[][16]byte`, до 16): по ним другие узнают, что понимает ваш клиент; они видят их в `Presence.Capabilities` в hex |
| `StatusText` | пусто | текстовый статус после входа |
| `XStatus` | нет | x-статус 0–35 после входа; задаётся через `jimmoscar.Int(10)`; список — `jimmoscar.XStatuses()` |
| `XStatusTitle`, `XStatusDescription` | пусто | заголовок и описание x-статуса для тех, кто спросит |
| `AwayMessage` | пусто | отдаётся тем, кто спросит, пока вы отошли |
| `RosterCache` | нет | `Client.RosterCache()` из прошлого запуска: неизменившийся контакт-лист не скачивается заново |

Вне тестового стенда включайте TLS: без него записанный вход можно подобрать
офлайн и перехватить сессию ([PHP.md](PHP.md#подключение)).

## События

`Poll(timeout, max)` возвращает `[]Event`; `Events(ctx)` выдаёт события, пока
не закончится контекст или не остановится клиент (range-over-func из Go 1.23).
`Event.Type` — одна из констант `Event*`. Поля для каждого типа те же, что в
[PHP.md](PHP.md#события): `connected` (`UIN`, `Status`), `message` (`Sender`,
`Text`, `Kind`, `SentAt`, `Offline`), `typing` (`UIN`, `State`),
`disconnected` (`Reason`, `Message`), `reconnecting` (`Attempt`, `DelayMs`),
`events_dropped` (`Count`),
`roster_loaded`/`roster_changed` (`Roster`), `presence_changed` (`UIN`,
`Presence`) и так далее. В `Event.Raw` лежит весь JSON-объект.

## Методы

| Метод | Что делает |
|---|---|
| `UIN() uint32` | свой UIN |
| `SetStatus(Status)`, `SetIdle(seconds)` | присутствие |
| `SetStatusText(text)`, `SetXStatus(id *int)` | текстовый статус (до 251 байта) и x-статус; `""` и `nil` убирают |
| `SetXStatusText(title, description)`, `SetAwayMessage(text)` | описание x-статуса и away-сообщение, см. [PHP.md](PHP.md#методы) |
| `FetchAwayMessage(uin) (*string, error)`, `FetchXStatusText(uin) (*XStatusText, error)` | away-сообщение и описание x-статуса контакта; `nil`, если нет или нет ответа за 5 с. Событие `EventStatusRequested` (`UIN`, `What`) — кто прочитал ваши |
| `RosterCache() ([]byte, error)` | контакт-лист для `Options.RosterCache` |
| `Traffic() (Traffic, error)` | сколько байт отправлено и принято после `Connect` (`BytesSent`, `BytesReceived`), все соединения и переподключения, с TLS |
| `SendMessage(to, text)` | отправить сообщение; до 8000 байт в закодированном виде |
| `SendCustom(to, capability [16]byte, payload) (string, error)` | отправить свои данные приложения (звонки, подтверждения прочтения); получатель получит `EventCustom` с `Capability` (hex) и `Payload` ([GUIDE.md](GUIDE.md#свои-данные)) |
| `SendMessageWithID(to, text) (string, error)` | то же и возвращает id сообщения (16 шестнадцатеричных цифр), который получатель видит в `Event.ID` |
| `SetTyping(to, TypingState)` | «печатает…» |
| `WatchPresence(uins...)` | статусы людей не из контакт-листа, пока живо соединение: после переподключения вызвать снова на `EventConnected` |
| `Roster() (*Roster, error)` | контакт-лист со статусами |
| `AddContact(uin, groupID, alias, authMessage) (string, error)` | возвращает `added` или `authorization_requested` |
| `RemoveContact`, `RenameContact`, `MoveContact` | контакты |
| `AddGroup(name) (int, error)`, `RenameGroup`, `RemoveGroup` | группы |
| `RequestAuthorization`, `RespondAuthorization`, `PreAuthorize`, `RemoveSelfFrom` | авторизация |
| `AddToList`, `RemoveFromList`, `SetPrivacyMode`, `SetAuthRequired` | приватность |
| `SearchByUIN`, `SearchByEmail`, `SearchByName` | поиск |
| `SearchWhitePages(WhitePagesQuery{FirstName: "Боб", City: "Київ", OnlineOnly: true})` | несколько условий сразу, как в jimmapp; `Everyone: true` — все подряд; `Keyword` сверяется с интересами |
| `Profile(uin) (*Profile, error)` | `Basic`, `More`, `Work`, `Notes` |
| `UpdateBasicInfo`, `UpdateMoreInfo`, `UpdateWorkInfo`, `UpdateNotes` | свой профиль |
| `ChangePassword(password)` | 6–8 символов ASCII; нужен TLS или `AllowPasswordChangeWithoutTLS` |
| `SetAvatar(image) (*AvatarRef, error)`, `ClearAvatar()`, `FetchAvatar(uin, ref)` | аватары |
| `Call(method, args, out)` | любой метод библиотеки по имени (см. [PHP.md](PHP.md#методы)) |
| `Close()` | выйти из сети; можно вызывать дважды |

## Ошибки

Каждый метод возвращает `*jimmoscar.Error` с полем `Kind`. Проверяйте через
`errors.Is(err, jimmoscar.ErrNotFound)` и другие `Err*`.
`jimmoscar.Retryable(err)` даёт `true` для `network`, `timeout` и
`not_connected`. Все виды ошибок и что с ними делать — в
[PHP.md](PHP.md#ошибки).

## В продакшне

- Держите один `Client` на аккаунт всё время работы процесса; не
  подключайтесь заново на каждый запрос.
- Читайте события постоянно (горутина с `Events`), иначе они копятся в памяти.
- Если `SendMessage` вернул `ErrTimeout`, сообщение всё равно может дойти; не
  отправляйте его повторно вслепую.
- После `disconnected` с причиной `signed_on_elsewhere`, `login_refused` или
  `gave_up` клиент останавливается, и `Events` завершается. При необходимости
  создайте новый клиент.
- Сервер ограничивает число входов с одного IP: процесс, который падает и
  переподключается каждую секунду, получит `login_refused` («too many logins»).

## Тесты

```sh
cd go && CGO_ENABLED=1 go test ./...                 # unit-тесты
scripts/test-server.sh start
CGO_ENABLED=1 JIMM_OSCAR_LIB=$PWD/../target/release/libjimm_oscar_c.dylib \
  OSCAR_TEST_HOST=127.0.0.1 OSCAR_TEST_PORT=15190 go test -run TestLive ./...
```
