//! Sign-on: MD5 login on the auth server, then the BOS handshake.
//!
//! ```text
//! auth server:  hello → ChallengeRequest → LoginRequest → (BOS address, cookie)
//! BOS server:   hello + cookie → HostOnline → ClientVersions → RateParams
//!               → ICBM params → status → Feedbag query + use → ClientOnline
//!               → own info query (its reply means the server set us online)
//! ```

use oscar_proto::consts::{bucp, family, oservice};
use oscar_proto::messages::auth::{
    self, ChallengeRequest, LoginFailureCode, LoginRequest, LoginResponse,
};
use oscar_proto::messages::feedbag::{self, FeedbagReply};
use oscar_proto::messages::icbm::AddParameters;
use oscar_proto::messages::locate::SetAwayMessage;
use oscar_proto::messages::oservice::{
    ClientOnline, ClientVersions, RateParamsQuery, RateParamsSubAdd, SetStatus, SetStatusText,
    UserInfoQuery,
};
use oscar_proto::messages::{Incoming, decode};
use oscar_proto::tlv::{Tlv, TlvList};
use tracing::debug;

use crate::config::{Config, Credentials};
use crate::domain::Roster;
use crate::error::{Error, Result};
use crate::session::command::Appearance;
use crate::transport::{self, Connection, RawSnac};

/// A signed-on BOS connection.
pub(crate) struct Established {
    pub(crate) conn: Connection,
    pub(crate) roster: Roster,
    /// SNACs that arrived during the handshake, to replay in the session.
    pub(crate) stash: Vec<RawSnac>,
}

/// Runs the whole sign-on, giving up with [`Error::Timeout`] if the server
/// stops answering (for example, a plain connection to a TLS port).
///
/// The limit covers two TCP connects plus the request timeout for the
/// exchange itself: 40 seconds with the default settings.
pub(crate) async fn sign_on(
    config: &Config,
    credentials: &Credentials,
    appearance: &Appearance,
    cached: Option<&Roster>,
) -> Result<Established> {
    let limit = config.connect_timeout * 2 + config.request_timeout;
    tokio::time::timeout(limit, run_sign_on(config, credentials, appearance, cached))
        .await
        .map_err(|_| Error::Timeout)?
}

async fn run_sign_on(
    config: &Config,
    credentials: &Credentials,
    appearance: &Appearance,
    cached: Option<&Roster>,
) -> Result<Established> {
    let (bos_address, cookie) = authenticate(config, credentials).await?;
    let (host, port) = split_address(&bos_address, config)?;
    debug!(%host, port, "connecting to BOS");
    let stream = transport::connect(
        &host,
        port,
        config.tls,
        config.connect_timeout,
        &config.traffic,
    )
    .await?;
    let mut conn = Connection::new(stream, config.request_timeout);
    conn.expect_hello().await?;
    conn.writer
        .send_signon(
            &[Tlv::new(bucp::TLV_AUTH_COOKIE, cookie)]
                .into_iter()
                .collect(),
        )
        .await?;
    handshake(conn, config, appearance, cached).await
}

async fn authenticate(config: &Config, credentials: &Credentials) -> Result<(String, Vec<u8>)> {
    let stream = transport::connect(
        &config.host,
        config.port,
        config.tls,
        config.connect_timeout,
        &config.traffic,
    )
    .await?;
    let mut conn = Connection::new(stream, config.request_timeout);
    conn.expect_hello().await?;
    conn.writer.send_signon(&TlvList::new()).await?;

    let screen_name = credentials.uin.to_string();
    let reply = auth_request(
        &mut conn,
        &ChallengeRequest {
            screen_name: screen_name.clone(),
        },
    )
    .await?;
    let auth_key = match decode(&reply.header, &reply.body, config.legacy_charset)? {
        Incoming::ChallengeResponse(c) => c.auth_key,
        Incoming::LoginResponse(LoginResponse::Failure { code, .. }) => {
            return Err(Error::LoginRefused(LoginFailureCode::from(code)));
        }
        Incoming::Error(e) => {
            return Err(Error::Server {
                family: e.family,
                code: e.code,
            });
        }
        _ => return Err(unexpected("challenge")),
    };

    let login = LoginRequest {
        screen_name,
        password_hash: auth::password_hash(credentials.password(), &auth_key),
        client: config.client.clone(),
    };
    let reply = auth_request(&mut conn, &login).await?;
    let result = match decode(&reply.header, &reply.body, config.legacy_charset)? {
        Incoming::LoginResponse(LoginResponse::Success {
            bos_address,
            cookie,
        }) => Ok((bos_address, cookie)),
        Incoming::LoginResponse(LoginResponse::Failure { code, .. }) => {
            Err(Error::LoginRefused(LoginFailureCode::from(code)))
        }
        Incoming::Error(e) => Err(Error::Server {
            family: e.family,
            code: e.code,
        }),
        _ => Err(unexpected("login response")),
    };
    // the auth connection has done its job
    let _ = conn.writer.send_signoff().await;
    result
}

/// Sends a BUCP request and waits for its answer. A refusal can also come
/// unasked: a rate-limited address gets a login response with request id 0
/// right after the hello, and then the server hangs up.
async fn auth_request<M: oscar_proto::messages::Outgoing>(
    conn: &mut Connection,
    message: &M,
) -> Result<RawSnac> {
    let id = conn.next_request_id();
    let sent = conn.writer.send_snac(message, id).await;
    let refusal = |h: &oscar_proto::snac::Header| {
        h.kind() == (family::BUCP, bucp::LOGIN_RESPONSE) || h.request_id == id
    };
    let mut ignored = Vec::new();
    match sent {
        Ok(()) => conn.wait_for(refusal, &mut ignored).await,
        // the server may have closed after refusing; its answer can still
        // be waiting in the receive buffer
        Err(e) => conn.wait_for(refusal, &mut ignored).await.map_err(|_| e),
    }
}

async fn handshake(
    mut conn: Connection,
    config: &Config,
    appearance: &Appearance,
    cached: Option<&Roster>,
) -> Result<Established> {
    let mut stash = Vec::new();
    conn.wait_for(
        |h| h.kind() == (family::OSERVICE, oservice::HOST_ONLINE),
        &mut stash,
    )
    .await?;

    conn.request(&ClientVersions::default(), &mut stash).await?;

    let rates = conn.request(&RateParamsQuery, &mut stash).await?;
    let class_ids = match decode(&rates.header, &rates.body, config.legacy_charset)? {
        Incoming::RateParams(p) => p.class_ids,
        _ => (1..=5).collect(),
    };
    let id = conn.next_request_id();
    conn.writer
        .send_snac(&RateParamsSubAdd { class_ids }, id)
        .await?;

    let id = conn.next_request_id();
    conn.writer.send_snac(&AddParameters::default(), id).await?;
    let id = conn.next_request_id();
    conn.writer
        .send_snac(&appearance.capabilities(&config.profile), id)
        .await?;
    let id = conn.next_request_id();
    let status = SetStatus {
        status: appearance.status.to_wire(config.status_flags),
        dc_info: Some(config.profile.dc_info),
    };
    conn.writer.send_snac(&status, id).await?;
    if !appearance.status_text.is_empty() {
        let id = conn.next_request_id();
        let text = SetStatusText {
            text: appearance.status_text.clone(),
        };
        conn.writer.send_snac(&text, id).await?;
    }
    let away = appearance.published_away_message();
    if !away.is_empty() {
        let id = conn.next_request_id();
        let message = SetAwayMessage {
            text: away.to_owned(),
        };
        conn.writer.send_snac(&message, id).await?;
    }

    let roster = match cached.filter(|r| r.last_update() != 0) {
        Some(cached) => match fetch_if_modified(&mut conn, config, cached, &mut stash).await? {
            Some(fresh) => fresh,
            None => fetch_roster(&mut conn, config, &mut stash).await?,
        },
        None => fetch_roster(&mut conn, config, &mut stash).await?,
    };
    let id = conn.next_request_id();
    conn.writer.send_snac(&feedbag::Use, id).await?;

    let id = conn.next_request_id();
    conn.writer.send_snac(&ClientOnline::default(), id).await?;
    // The server counts the account as online only once it has processed
    // ClientOnline; until then messages to it are stored as offline. It
    // handles one connection's packets in order, so the reply to this query
    // proves ClientOnline is done, and `connect` returns a usable session.
    conn.request(&UserInfoQuery, &mut stash).await?;
    debug!(items = roster.item_count(), "signed on");

    Ok(Established {
        conn,
        roster,
        stash,
    })
}

/// Asks for the list only if it changed after `cached` was downloaded.
/// `None` means the answer does not match the cache, and the list must be
/// asked for in full.
async fn fetch_if_modified(
    conn: &mut Connection,
    config: &Config,
    cached: &Roster,
    stash: &mut Vec<RawSnac>,
) -> Result<Option<Roster>> {
    #[allow(
        clippy::cast_possible_truncation,
        reason = "the protocol counts modulo 256"
    )]
    let count = cached.item_count() as u8;
    // The server answers "not modified" only if its time is before the
    // given one, so ask with a second added.
    let query = feedbag::QueryIfModified {
        last_update: cached.last_update().saturating_add(1),
        count,
    };
    let reply = conn.request(&query, stash).await?;
    match decode(&reply.header, &reply.body, config.legacy_charset)? {
        Incoming::FeedbagNotModified {
            last_update,
            count: server_count,
        } => {
            // a list changed and restored within the same second, or a cache
            // from another account, shows up as a different time or count
            if last_update == cached.last_update() && server_count == count {
                debug!("contact list unchanged; using the cache");
                let mut roster = Roster::from_items(cached.items().cloned());
                roster.set_last_update(last_update);
                Ok(Some(roster))
            } else {
                Ok(None)
            }
        }
        other => roster_from(other).map(Some),
    }
}

async fn fetch_roster(
    conn: &mut Connection,
    config: &Config,
    stash: &mut Vec<RawSnac>,
) -> Result<Roster> {
    let reply = conn.request(&feedbag::Query, stash).await?;
    roster_from(decode(&reply.header, &reply.body, config.legacy_charset)?)
}

fn roster_from(incoming: Incoming) -> Result<Roster> {
    match incoming {
        Incoming::Feedbag(FeedbagReply {
            items, last_update, ..
        }) => {
            let mut roster = Roster::from_items(items);
            roster.set_last_update(last_update);
            Ok(roster)
        }
        Incoming::Error(e) => Err(Error::Server {
            family: e.family,
            code: e.code,
        }),
        _ => Err(unexpected("feedbag")),
    }
}

/// Splits `host:port`, `[ipv6]:port`, or a bare host or IPv6 address,
/// which uses the login port.
fn split_address(address: &str, config: &Config) -> Result<(String, u16)> {
    let parse_port = |port: &str| port.parse().map_err(|_| unexpected("BOS port"));
    if let Some(rest) = address.strip_prefix('[') {
        let (host, after) = rest
            .split_once(']')
            .ok_or_else(|| unexpected("BOS address"))?;
        let port = match after {
            "" => config.port,
            _ => parse_port(
                after
                    .strip_prefix(':')
                    .ok_or_else(|| unexpected("BOS address"))?,
            )?,
        };
        return non_empty(host, port);
    }
    match address.split_once(':') {
        // more than one colon: a bare IPv6 address
        Some((_, rest)) if rest.contains(':') => non_empty(address, config.port),
        Some((host, port)) => non_empty(host, parse_port(port)?),
        None => non_empty(address, config.port),
    }
}

fn non_empty(host: &str, port: u16) -> Result<(String, u16)> {
    if host.is_empty() {
        Err(unexpected("BOS address"))
    } else {
        Ok((host.to_owned(), port))
    }
}

fn unexpected(what: &'static str) -> Error {
    Error::Protocol(oscar_proto::DecodeError::Malformed(what))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_bos_address() {
        let config = Config::new("example", 5190);
        assert_eq!(
            split_address("10.0.0.1:5191", &config).unwrap(),
            ("10.0.0.1".into(), 5191)
        );
        assert_eq!(
            split_address("bos.example", &config).unwrap(),
            ("bos.example".into(), 5190)
        );
        assert!(split_address("", &config).is_err());
        assert_eq!(
            split_address("[::1]:5191", &config).unwrap(),
            ("::1".to_owned(), 5191)
        );
        assert_eq!(
            split_address("[::1]", &config).unwrap(),
            ("::1".to_owned(), config.port)
        );
        assert_eq!(
            split_address("fe80::1", &config).unwrap(),
            ("fe80::1".to_owned(), config.port)
        );
        assert!(split_address("[::1]x", &config).is_err());
        assert!(split_address("host:port", &config).is_err());
    }
}
