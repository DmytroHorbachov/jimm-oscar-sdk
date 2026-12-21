//! The safe core: client registry, event polling and method dispatch.
//!
//! The host never sees a pointer. `connect` returns a numeric handle, and
//! every other call looks the client up by it. A stale or made-up handle
//! gives a `closed` error instead of a crash.

use std::collections::{BTreeSet, HashMap};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, LazyLock, Mutex, OnceLock, PoisonError};
use std::time::Duration;

use oscar_client as sdk;
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use tokio::runtime::Runtime;

use crate::error::{ApiError, ErrorKind};
use crate::json::{self, Event};

type Result<T> = core::result::Result<T, ApiError>;

/// One runtime for every client in the process. Two worker threads are
/// plenty: the work is network-bound and each client is one task.
static RUNTIME: LazyLock<Runtime> = LazyLock::new(|| {
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .thread_name("jimm-oscar")
        .enable_all()
        .build()
        .expect("failed to start the tokio runtime")
});

/// The process that started the runtime. After `fork()` the child inherits
/// the runtime's memory but not its threads, so it must not touch it.
static OWNER_PID: OnceLock<u32> = OnceLock::new();

/// Fails in a process forked from the one that started the runtime.
fn same_process() -> Result<()> {
    let pid = std::process::id();
    if *OWNER_PID.get_or_init(|| pid) == pid {
        Ok(())
    } else {
        Err(ApiError::new(
            ErrorKind::Closed,
            "client used after fork(): connect in the process that uses it",
        ))
    }
}

static CLIENTS: LazyLock<Mutex<HashMap<u64, Arc<Session>>>> = LazyLock::new(Mutex::default);
static NEXT_HANDLE: AtomicU64 = AtomicU64::new(1);

/// Handles that queued an event or stopped since the last `wait`. Lets a
/// host watch every client with one blocked thread instead of one each.
static READY: Mutex<BTreeSet<u64>> = Mutex::new(BTreeSet::new());
static READY_CHANGED: Condvar = Condvar::new();

fn mark_ready(handle: u64) {
    READY
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .insert(handle);
    READY_CHANGED.notify_all();
}

/// A connected client and its event queue.
struct Session {
    client: sdk::Client,
    events: Mutex<sdk::Events>,
}

fn session(handle: u64) -> Result<Arc<Session>> {
    same_process()?;
    CLIENTS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get(&handle)
        .cloned()
        .ok_or_else(ApiError::closed)
}

fn uin(value: u32) -> Result<sdk::Uin> {
    sdk::Uin::new(value).ok_or_else(|| ApiError::invalid("UIN must not be 0"))
}

fn parse<T: DeserializeOwned>(args: &str) -> Result<T> {
    let args = if args.trim().is_empty() { "{}" } else { args };
    Ok(serde_json::from_str(args)?)
}

// ---- connect -----------------------------------------------------------------

fn default_true() -> bool {
    true
}

fn default_timeout() -> u64 {
    20_000
}

/// Arguments of `connect`.
#[derive(Deserialize)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "independent on/off options of the JSON API"
)]
struct ConnectOptions {
    host: String,
    port: u16,
    uin: u32,
    password: String,
    #[serde(default)]
    tls: bool,
    initial_status: Option<json::Status>,
    client_name: Option<String>,
    #[serde(default)]
    legacy_charset: json::LegacyCharset,
    #[serde(default = "default_true")]
    auto_reconnect: bool,
    #[serde(default = "default_timeout")]
    request_timeout_ms: u64,
    #[serde(default = "default_true")]
    fetch_offline_messages: bool,
    #[serde(default)]
    allow_password_change_without_tls: bool,
    /// Preset key, see `KnownClient::key`.
    client_profile: Option<String>,
    /// The application's own capabilities, 32 hex digits each, announced on
    /// top of the profile's: tells other clients what this one understands
    /// (see `send_custom`).
    #[serde(default)]
    capabilities: Vec<String>,
    #[serde(default)]
    status_text: String,
    x_status: Option<u8>,
    #[serde(default)]
    away_message: String,
    #[serde(default)]
    x_status_title: String,
    #[serde(default)]
    x_status_description: String,
    /// Base64 of `roster_cache` from an earlier run.
    roster_cache: Option<String>,
}

/// Signs on and registers the client. Returns `{"handle": n, "uin": n}`.
pub fn connect(options: &str) -> Result<Value> {
    same_process()?;
    let o: ConnectOptions = parse(options)?;
    if o.request_timeout_ms < 100 {
        return Err(ApiError::invalid("request_timeout_ms must be at least 100"));
    }
    let mut config = sdk::Config::new(o.host, o.port)
        .with_tls(o.tls)
        .with_request_timeout(Duration::from_millis(o.request_timeout_ms))
        .with_offline_messages(o.fetch_offline_messages)
        .with_password_change_without_tls(o.allow_password_change_without_tls)
        .with_legacy_charset(match o.legacy_charset {
            json::LegacyCharset::Windows1251 => sdk::LegacyCharset::Windows1251,
            json::LegacyCharset::Latin1 => sdk::LegacyCharset::Latin1,
        });
    if let Some(status) = o.initial_status {
        config = config.with_initial_status(status.into());
    }
    if let Some(name) = o.client_name {
        config = config.with_client(sdk::ClientIdentity {
            name,
            ..sdk::ClientIdentity::default()
        });
    }
    if let Some(key) = o.client_profile {
        let preset = sdk::KnownClient::from_key(&key)
            .ok_or_else(|| ApiError::invalid("unknown client_profile"))?;
        config = config.with_profile(preset.profile());
    }
    if o.capabilities.len() > sdk::MAX_OWN_CAPABILITIES {
        return Err(ApiError::invalid("too many capabilities: at most 16"));
    }
    for capability in &o.capabilities {
        config
            .profile
            .capabilities
            .push(json::decode_capability(capability)?);
    }
    config = config
        .with_status_text(o.status_text)
        .with_x_status(o.x_status.map(x_status).transpose()?)
        .with_away_message(o.away_message)
        .with_x_status_text(o.x_status_title, o.x_status_description);
    if let Some(cache) = o.roster_cache {
        config = config.with_roster_cache(&json::decode_bytes(&cache)?);
    }
    if !o.auto_reconnect {
        config = config.with_reconnect(sdk::ReconnectPolicy::disabled());
    }
    let credentials = sdk::Credentials::new(uin(o.uin)?, o.password);

    let (client, events) = RUNTIME.block_on(sdk::Client::connect(config, credentials))?;
    let own_uin = client.uin().get();
    let handle = NEXT_HANDLE.fetch_add(1, Ordering::Relaxed);
    events.set_waker(move || mark_ready(handle));
    // events queued during sign-on came before the waker
    mark_ready(handle);
    let session = Arc::new(Session {
        client,
        events: Mutex::new(events),
    });
    CLIENTS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .insert(handle, session);
    Ok(json!({ "handle": handle, "uin": own_uin }))
}

// ---- events ------------------------------------------------------------------

/// Returns up to `max` events, waiting at most `timeout` for the first one.
///
/// An empty list means nothing happened. A `closed` error means the client
/// has stopped for good and no more events will come.
pub fn poll(handle: u64, timeout: Duration, max: usize) -> Result<Value> {
    let session = session(handle)?;
    let mut events = session
        .events
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    let max = max.max(1);
    let mut out = Vec::new();

    let mut closed = false;
    if !timeout.is_zero() {
        // Wait only when nothing is queued, so a busy bot never blocks.
        match events.try_recv() {
            Some(event) => out.extend(Event::from_sdk(event)),
            None => match RUNTIME
                .block_on(async { tokio::time::timeout(timeout, events.recv()).await })
            {
                Ok(Some(event)) => out.extend(Event::from_sdk(event)),
                Ok(None) => closed = true,
                Err(_elapsed) => {}
            },
        }
    }
    while out.len() < max {
        match events.try_recv() {
            Some(event) => out.extend(Event::from_sdk(event)),
            None => break,
        }
    }

    if out.is_empty() && closed {
        return Err(ApiError::closed());
    }
    to_value(out)
}

/// Waits up to `timeout` until some client queued an event or stopped, and
/// returns those handles (each once). Read them with `poll` and a zero
/// timeout. An empty list means the time ran out.
pub fn wait(timeout: Duration) -> Result<Value> {
    same_process()?;
    let ready = READY.lock().unwrap_or_else(PoisonError::into_inner);
    let (mut ready, _) = READY_CHANGED
        .wait_timeout_while(ready, timeout, |r| r.is_empty())
        .unwrap_or_else(PoisonError::into_inner);
    let handles: Vec<u64> = std::mem::take(&mut *ready).into_iter().collect();
    to_value(handles)
}

/// Signs off and forgets the handle. Closing twice is not an error.
pub fn close(handle: u64) -> Result<Value> {
    if same_process().is_err() {
        // After fork() the lock may have been copied held by a thread that
        // does not exist here, and dropping the client would wake the
        // parent's runtime through inherited descriptors. Touch nothing;
        // the process exit cleans up.
        return Ok(Value::Null);
    }
    let removed = CLIENTS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .remove(&handle);
    if let Some(session) = removed {
        // Already disconnected is fine: the goal is reached either way.
        match RUNTIME.block_on(session.client.disconnect()) {
            Ok(()) | Err(sdk::Error::Closed | sdk::Error::NotConnected) => {}
            Err(e) => return Err(e.into()),
        }
    }
    Ok(Value::Null)
}

// ---- methods -----------------------------------------------------------------

#[derive(Deserialize)]
struct UinArg {
    uin: u32,
}

#[derive(Deserialize)]
struct UinsArg {
    uins: Vec<u32>,
}

#[derive(Deserialize)]
struct StatusArgs {
    status: json::Status,
}

#[derive(Deserialize)]
struct StatusTextArgs {
    text: String,
}

#[derive(Deserialize)]
struct XStatusTextArgs {
    #[serde(default)]
    title: String,
    #[serde(default)]
    description: String,
}

#[derive(Deserialize)]
struct XStatusArgs {
    id: Option<u8>,
}

fn x_status(id: u8) -> Result<sdk::XStatus> {
    sdk::XStatus::new(id).ok_or_else(|| ApiError::invalid("x_status id must be 0 to 35"))
}

#[derive(Deserialize)]
struct IdleArgs {
    seconds: u64,
}

#[derive(Deserialize)]
struct MessageArgs {
    to: u32,
    text: String,
}

#[derive(Deserialize)]
struct CustomArgs {
    to: u32,
    /// 32 hex digits.
    capability: String,
    /// Base64.
    payload: String,
}

#[derive(Deserialize)]
struct TypingArgs {
    to: u32,
    state: json::TypingState,
}

#[derive(Deserialize)]
struct AddContactArgs {
    uin: u32,
    #[serde(default)]
    group_id: u16,
    alias: Option<String>,
    #[serde(default)]
    auth_message: String,
}

#[derive(Deserialize)]
struct RenameContactArgs {
    uin: u32,
    alias: Option<String>,
}

#[derive(Deserialize)]
struct MoveContactArgs {
    uin: u32,
    group_id: u16,
}

#[derive(Deserialize)]
struct NameArg {
    name: String,
}

#[derive(Deserialize)]
struct GroupIdArg {
    id: u16,
}

#[derive(Deserialize)]
struct RenameGroupArgs {
    id: u16,
    name: String,
}

#[derive(Deserialize)]
struct AuthRequestArgs {
    uin: u32,
    #[serde(default)]
    message: String,
}

#[derive(Deserialize)]
struct AuthReplyArgs {
    uin: u32,
    grant: bool,
    #[serde(default)]
    message: String,
}

#[derive(Deserialize)]
struct ListArgs {
    list: json::List,
    uin: u32,
}

#[derive(Deserialize)]
struct PrivacyArgs {
    mode: json::PrivacyMode,
}

#[derive(Deserialize)]
struct AuthRequiredArgs {
    auth_required: bool,
    #[serde(default)]
    web_aware: bool,
}

#[derive(Deserialize)]
struct EmailArg {
    email: String,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct NameSearchArgs {
    first_name: String,
    last_name: String,
    nickname: String,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct WhitePagesArgs {
    uin: Option<u32>,
    nickname: String,
    first_name: String,
    last_name: String,
    email: String,
    city: String,
    keyword: String,
    online_only: bool,
    everyone: bool,
}

#[derive(Deserialize)]
struct NotesArg {
    notes: String,
}

#[derive(Deserialize)]
struct PasswordArg {
    password: String,
}

#[derive(Deserialize)]
struct AvatarUpload {
    /// Image bytes, base64.
    image: String,
}

#[derive(Deserialize)]
struct AvatarFetch {
    uin: u32,
    avatar: json::Avatar,
}

fn to_value(value: impl serde::Serialize) -> Result<Value> {
    serde_json::to_value(value).map_err(|e| ApiError::new(ErrorKind::Internal, e.to_string()))
}

/// Runs one client method. `args` is a JSON object; see `docs/en/PHP.md`.
///
/// Handle 0 runs the methods that need no connection: `client_profiles`
/// and `x_statuses`.
pub fn call(handle: u64, method: &str, args: &str) -> Result<Value> {
    if handle == 0 {
        return static_call(method);
    }
    let session = session(handle)?;
    RUNTIME.block_on(dispatch(&session.client, method, args))
}

fn static_call(method: &str) -> Result<Value> {
    Ok(match method {
        "client_profiles" => sdk::KnownClient::ALL
            .into_iter()
            .map(|c| json!({ "key": c.key(), "name": c.name() }))
            .collect(),
        "x_statuses" => to_value(
            sdk::XStatus::all()
                .map(json::XStatus::from)
                .collect::<Vec<_>>(),
        )?,
        _ => return Err(ApiError::invalid("unknown method for handle 0")),
    })
}

// One flat table of methods reads better than splitting it up.
#[allow(clippy::too_many_lines)]
async fn dispatch(c: &sdk::Client, method: &str, args: &str) -> Result<Value> {
    let done = Value::Null;
    Ok(match method {
        "uin" => json!(c.uin().get()),
        "set_status" => {
            let a: StatusArgs = parse(args)?;
            c.set_status(a.status.into()).await?;
            done
        }
        "set_status_text" => {
            let a: StatusTextArgs = parse(args)?;
            c.set_status_text(a.text).await?;
            done
        }
        "set_x_status" => {
            let a: XStatusArgs = parse(args)?;
            c.set_x_status(a.id.map(x_status).transpose()?).await?;
            done
        }
        "set_away_message" => {
            let a: StatusTextArgs = parse(args)?;
            c.set_away_message(a.text).await?;
            done
        }
        "set_x_status_text" => {
            let a: XStatusTextArgs = parse(args)?;
            c.set_x_status_text(a.title, a.description).await?;
            done
        }
        "fetch_away_message" => {
            let a: UinArg = parse(args)?;
            json!(c.fetch_away_message(uin(a.uin)?).await?)
        }
        "fetch_x_status_text" => {
            let a: UinArg = parse(args)?;
            match c.fetch_x_status_text(uin(a.uin)?).await? {
                Some(t) => json!({"title": t.title, "description": t.description}),
                None => Value::Null,
            }
        }
        "set_idle" => {
            let a: IdleArgs = parse(args)?;
            c.set_idle(Duration::from_secs(a.seconds)).await?;
            done
        }
        "watch_presence" => {
            let a: UinsArg = parse(args)?;
            let uins = a.uins.into_iter().map(uin).collect::<Result<Vec<_>>>()?;
            c.watch_presence(&uins).await?;
            done
        }
        "send_message" => {
            let a: MessageArgs = parse(args)?;
            json!(json::message_id(c.send_message(uin(a.to)?, a.text).await?))
        }
        "send_custom" => {
            let a: CustomArgs = parse(args)?;
            let capability = json::decode_capability(&a.capability)?;
            let payload = json::decode_bytes(&a.payload)?;
            json!(json::message_id(
                c.send_custom(uin(a.to)?, capability, payload).await?
            ))
        }
        "set_typing" => {
            let a: TypingArgs = parse(args)?;
            c.set_typing(uin(a.to)?, a.state.into()).await?;
            done
        }
        "roster" => to_value(json::Roster::from(&c.roster().await?))?,
        "roster_cache" => json!(json::encode_bytes(&c.roster().await?.to_cache())),
        "traffic" => {
            let t = c.traffic();
            json!({"bytes_sent": t.bytes_sent, "bytes_received": t.bytes_received})
        }
        "add_contact" => {
            let a: AddContactArgs = parse(args)?;
            let outcome = c
                .add_contact(uin(a.uin)?, a.group_id, a.alias.as_deref(), &a.auth_message)
                .await?;
            json!(match outcome {
                sdk::AddContactOutcome::Added => "added",
                sdk::AddContactOutcome::AuthorizationRequested => "authorization_requested",
            })
        }
        "remove_contact" => {
            let a: UinArg = parse(args)?;
            c.remove_contact(uin(a.uin)?).await?;
            done
        }
        "rename_contact" => {
            let a: RenameContactArgs = parse(args)?;
            c.rename_contact(uin(a.uin)?, a.alias.as_deref()).await?;
            done
        }
        "move_contact" => {
            let a: MoveContactArgs = parse(args)?;
            c.move_contact(uin(a.uin)?, a.group_id).await?;
            done
        }
        "add_group" => {
            let a: NameArg = parse(args)?;
            json!(c.add_group(&a.name).await?)
        }
        "rename_group" => {
            let a: RenameGroupArgs = parse(args)?;
            c.rename_group(a.id, &a.name).await?;
            done
        }
        "remove_group" => {
            let a: GroupIdArg = parse(args)?;
            c.remove_group(a.id).await?;
            done
        }
        "request_authorization" => {
            let a: AuthRequestArgs = parse(args)?;
            c.request_authorization(uin(a.uin)?, &a.message).await?;
            done
        }
        "respond_authorization" => {
            let a: AuthReplyArgs = parse(args)?;
            c.respond_authorization(uin(a.uin)?, a.grant, &a.message)
                .await?;
            done
        }
        "pre_authorize" => {
            let a: UinArg = parse(args)?;
            c.pre_authorize(uin(a.uin)?).await?;
            done
        }
        "remove_self_from" => {
            let a: UinArg = parse(args)?;
            c.remove_self_from(uin(a.uin)?).await?;
            done
        }
        "add_to_list" => {
            let a: ListArgs = parse(args)?;
            c.add_to_list(a.list.into(), uin(a.uin)?).await?;
            done
        }
        "remove_from_list" => {
            let a: ListArgs = parse(args)?;
            c.remove_from_list(a.list.into(), uin(a.uin)?).await?;
            done
        }
        "set_privacy_mode" => {
            let a: PrivacyArgs = parse(args)?;
            c.set_privacy_mode(a.mode.into()).await?;
            done
        }
        "set_auth_required" => {
            let a: AuthRequiredArgs = parse(args)?;
            c.set_auth_required(a.auth_required, a.web_aware).await?;
            done
        }
        "search_by_uin" => {
            let a: UinArg = parse(args)?;
            search(c, sdk::SearchQuery::Uin(uin(a.uin)?)).await?
        }
        "search_by_email" => {
            let a: EmailArg = parse(args)?;
            search(c, sdk::SearchQuery::Email(a.email)).await?
        }
        "search_by_name" => {
            let a: NameSearchArgs = parse(args)?;
            search(
                c,
                sdk::SearchQuery::Name {
                    first_name: a.first_name,
                    last_name: a.last_name,
                    nickname: a.nickname,
                },
            )
            .await?
        }
        "search_white_pages" => {
            let a: WhitePagesArgs = parse(args)?;
            let uin = a.uin.map(uin).transpose()?.map(sdk::Uin::get);
            search(
                c,
                sdk::SearchQuery::WhitePages(sdk::WhitePagesQuery {
                    uin,
                    nickname: a.nickname,
                    first_name: a.first_name,
                    last_name: a.last_name,
                    email: a.email,
                    city: a.city,
                    keyword: a.keyword,
                    online_only: a.online_only,
                    everyone: a.everyone,
                }),
            )
            .await?
        }
        "profile" => {
            let a: UinArg = parse(args)?;
            to_value(json::Profile::from(c.full_profile(uin(a.uin)?).await?))?
        }
        "update_basic_info" => {
            let a: json::BasicInfo = parse(args)?;
            c.update_basic_info(a.into()).await?;
            done
        }
        "update_more_info" => {
            let a: json::MoreInfo = parse(args)?;
            c.update_more_info(a.into()).await?;
            done
        }
        "update_work_info" => {
            let a: json::WorkInfo = parse(args)?;
            c.update_work_info(a.into()).await?;
            done
        }
        "update_notes" => {
            let a: NotesArg = parse(args)?;
            c.update_notes(&a.notes).await?;
            done
        }
        "change_password" => {
            let a: PasswordArg = parse(args)?;
            c.change_password(&a.password).await?;
            done
        }
        "set_avatar" => {
            let a: AvatarUpload = parse(args)?;
            let id = c.set_avatar(json::decode_bytes(&a.image)?).await?;
            to_value(json::Avatar::from(id))?
        }
        "clear_avatar" => {
            c.clear_avatar().await?;
            done
        }
        "fetch_avatar" => {
            let a: AvatarFetch = parse(args)?;
            let id = a.avatar.try_into()?;
            json!(json::encode_bytes(&c.fetch_avatar(uin(a.uin)?, &id).await?))
        }
        other => return Err(ApiError::invalid(format!("unknown method `{other}`"))),
    })
}

async fn search(c: &sdk::Client, query: sdk::SearchQuery) -> Result<Value> {
    let hits: Vec<json::SearchHit> = c.search(query).await?.into_iter().map(Into::into).collect();
    to_value(hits)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wait_times_out_empty_and_reports_marked_handles() {
        let started = std::time::Instant::now();
        // other tests may mark handles; only check this one comes back
        mark_ready(u64::MAX);
        let got = wait(Duration::from_millis(50)).unwrap();
        assert!(
            got.as_array()
                .unwrap()
                .iter()
                .any(|h| h.as_u64() == Some(u64::MAX))
        );
        assert!(started.elapsed() < Duration::from_secs(1));
    }

    #[test]
    fn unknown_handle_is_closed() {
        assert_eq!(
            call(999_999, "uin", "{}").unwrap_err().kind,
            ErrorKind::Closed
        );
        assert_eq!(
            poll(999_999, Duration::ZERO, 10).unwrap_err().kind,
            ErrorKind::Closed
        );
        assert!(close(999_999).is_ok());
    }

    #[test]
    fn bad_options_are_invalid_argument() {
        let e = connect(r#"{"host": "x"}"#).unwrap_err();
        assert_eq!(e.kind, ErrorKind::InvalidArgument);
        let e = connect(r#"{"host":"x","port":1,"uin":0,"password":"p"}"#).unwrap_err();
        assert_eq!(e.kind, ErrorKind::InvalidArgument);
    }

    #[test]
    fn unreachable_server_is_network_error() {
        // Port 1 on localhost refuses connections right away.
        let e = connect(
            r#"{"host":"127.0.0.1","port":1,"uin":100001,"password":"secret","auto_reconnect":false}"#,
        )
        .unwrap_err();
        assert_eq!(e.kind, ErrorKind::Network);
    }

    #[test]
    fn avatar_hash_round_trips() {
        let id = sdk::AvatarId {
            kind: 1,
            flags: 0,
            hash: vec![0x00, 0xab, 0xff],
        };
        let json = json::Avatar::from(id.clone());
        assert_eq!(json.hash, "00abff");
        let back: sdk::AvatarId = json.try_into().unwrap();
        assert_eq!(back, id);
        let bad = json::Avatar {
            kind: 1,
            flags: 0,
            hash: "abc".into(),
        };
        assert!(sdk::AvatarId::try_from(bad).is_err());
    }
}
