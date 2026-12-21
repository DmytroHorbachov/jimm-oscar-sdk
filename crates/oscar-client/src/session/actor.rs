//! The session actor: the only owner of the connection and the roster.
//!
//! One task runs [`Session::run`]. It reacts to three inputs, one at a time:
//!
//! * frames from the server (read by a helper task);
//! * [`Command`]s from [`crate::Client`] handles;
//! * the keep-alive timer.
//!
//! Because a single task owns all state, there are no locks and no data races:
//! a command and a server message can never modify the roster concurrently.

use std::collections::{HashMap, VecDeque};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use oscar_proto::consts::{feedbag as fb, icbm};
use oscar_proto::flap::{Channel, Frame};
use oscar_proto::identity::caps;
use oscar_proto::messages::bart::{BartId, UploadQuery};
use oscar_proto::messages::feedbag::{
    self as fbm, Delete, EndCluster, Insert, StartCluster, Update,
};
use oscar_proto::messages::icbm::{ClientError, Content, IncomingMessage};
use oscar_proto::messages::icq::{self, OfflineMessage, ReplyKind};
use oscar_proto::messages::locate::{AwayMessageQuery, SetAwayMessage, UserInfoReply};
use oscar_proto::messages::oservice::{RateChange, SetStatus, SetStatusText};
use oscar_proto::messages::relay::{self, XStatusText};
use oscar_proto::messages::{Incoming, decode};
use oscar_proto::{buf::Reader, tlv::TlvList};
use tokio::io::{ReadHalf, WriteHalf};
use tokio::sync::mpsc;
use tokio::task::JoinHandle;
use tracing::{debug, trace, warn};

use super::command::{Appearance, Command, FeedbagOp, FeedbagOutcome, Reply};
use crate::config::Config;
use crate::domain::{FeedbagChange, Message, MessageKind, Presence, Roster, Uin};
use crate::error::{Error, Result};
use crate::event::{DisconnectReason, Event, EventSender, StatusRequest};
use crate::login::Established;
use crate::transport::{BoxStream, FrameReader, FrameWriter, RawSnac, TOO_LARGE};

type FrameResult = Result<Option<Frame>>;

/// How a session ended.
pub(crate) struct SessionEnd {
    pub(crate) reason: DisconnectReason,
    pub(crate) appearance: Appearance,
    /// The list as it was, to check with the server on reconnect.
    pub(crate) roster: Option<Roster>,
}

enum Pending {
    MessageAck {
        to: Uin,
        id: u64,
        reply: Reply<()>,
    },
    /// A [`Command::SendCustom`] waiting for its host ack.
    CustomAck(Reply<()>),
    Icq {
        collected: Vec<ReplyKind>,
        reply: Reply<Vec<ReplyKind>>,
    },
    OfflineFetch,
    BartUpload(Reply<BartId>),
    BartDownload(Reply<Vec<u8>>),
    AwayMessage {
        uin: Uin,
        reply: Reply<Option<String>>,
    },
    Resync,
}

/// A question to another client, answered by that client (or never).
struct PeerQuery {
    cookie: u64,
    request_id: u32,
    uin: Uin,
    deadline: Instant,
    reply: PeerReply,
}

enum PeerReply {
    AwayMessage(Reply<Option<String>>),
    XStatusText(Reply<Option<XStatusText>>),
}

impl PeerReply {
    /// No answer, or one that says nothing.
    fn nothing(self) {
        match self {
            Self::AwayMessage(r) => drop(r.send(Ok(None))),
            Self::XStatusText(r) => drop(r.send(Ok(None))),
        }
    }

    fn fail(self, error: Error) {
        match self {
            Self::AwayMessage(r) => drop(r.send(Err(error))),
            Self::XStatusText(r) => drop(r.send(Err(error))),
        }
    }

    fn answer(self, answer: relay::Reply) {
        match (self, answer) {
            (Self::AwayMessage(r), relay::Reply::AwayMessage(text)) => {
                drop(r.send(Ok(non_empty(text))));
            }
            (Self::XStatusText(r), relay::Reply::XStatus(text)) => {
                let empty = text.title.is_empty() && text.description.is_empty();
                drop(r.send(Ok((!empty).then_some(text))));
            }
            (other, _) => other.nothing(),
        }
    }
}

/// How long to wait for another client to answer. Many never do.
const PEER_WAIT: Duration = Duration::from_secs(5);

struct Tracked {
    pending: Pending,
    since: Instant,
}

struct InFlight {
    request_id: u32,
    change: FeedbagChange,
    expected: usize,
    codes: Vec<u16>,
    new_group_id: Option<u16>,
    reply: Reply<FeedbagOutcome>,
    since: Instant,
}

pub(crate) struct Session {
    config: Arc<Config>,
    uin: Uin,
    writer: FrameWriter<WriteHalf<BoxStream>>,
    frames: mpsc::Receiver<FrameResult>,
    reader_task: JoinHandle<()>,
    roster: Roster,
    appearance: Appearance,
    events: EventSender,
    pending: HashMap<u32, Tracked>,
    feedbag_queue: VecDeque<(FeedbagOp, Reply<FeedbagOutcome>)>,
    feedbag_in_flight: Option<InFlight>,
    stash: Vec<RawSnac>,
    next_request_id: u32,
    icq_seq: u16,
    relay_seq: u16,
    peer_queries: Vec<PeerQuery>,
}

impl Drop for Session {
    fn drop(&mut self) {
        self.reader_task.abort();
    }
}

impl Session {
    pub(crate) fn new(
        established: Established,
        config: Arc<Config>,
        uin: Uin,
        appearance: Appearance,
        events: EventSender,
    ) -> Self {
        let Established {
            conn,
            roster,
            stash,
        } = established;
        let (frames_tx, frames) = mpsc::channel(64);
        let reader_task = tokio::spawn(read_frames(conn.reader, frames_tx));
        Self {
            config,
            uin,
            writer: conn.writer,
            frames,
            reader_task,
            roster,
            appearance,
            events,
            pending: HashMap::new(),
            feedbag_queue: VecDeque::new(),
            feedbag_in_flight: None,
            stash,
            next_request_id: 0x0001_0000,
            icq_seq: 1,
            relay_seq: 0xFFFF,
            peer_queries: Vec::new(),
        }
    }

    /// What the user has set: status, status text, mood.
    pub(crate) const fn appearance(&self) -> &Appearance {
        &self.appearance
    }

    pub(crate) async fn run(mut self, commands: &mut mpsc::Receiver<Command>) -> SessionEnd {
        let reason = self.drive(commands).await;
        self.fail_everything();
        SessionEnd {
            reason,
            appearance: self.appearance.clone(),
            roster: Some(core::mem::take(&mut self.roster)),
        }
    }

    /// Sends the signoff frame, then reads until the server closes the
    /// connection. Closing a socket with unread data resets it, and the
    /// server would see an error instead of a clean sign-off.
    async fn sign_off(&mut self) {
        if self.writer.send_signoff().await.is_err() {
            return;
        }
        let drain = async { while let Some(Ok(Some(_))) = self.frames.recv().await {} };
        let _ = tokio::time::timeout(SIGN_OFF_DRAIN, drain).await;
    }

    async fn drive(&mut self, commands: &mut mpsc::Receiver<Command>) -> DisconnectReason {
        self.emit(Event::Connected {
            uin: self.uin,
            status: self.appearance.status,
        });
        self.emit(Event::RosterLoaded(self.roster.clone()));

        for snac in std::mem::take(&mut self.stash) {
            if let Err(reason) = self.on_snac(snac).await {
                return reason;
            }
        }
        if self.config.fetch_offline_messages
            && let Err(e) = self
                .send_icq(&icq::Request::OfflineMessages, Pending::OfflineFetch)
                .await
        {
            return network(&e);
        }

        let period = self.config.keepalive_interval.max(Duration::from_secs(1));
        let mut keepalive = tokio::time::interval_at(tokio::time::Instant::now() + period, period);

        loop {
            let peer_deadline = self.peer_queries.iter().map(|q| q.deadline).min();
            let peer_timer =
                tokio::time::sleep_until(peer_deadline.unwrap_or_else(Instant::now).into());
            tokio::select! {
                () = peer_timer, if peer_deadline.is_some() => self.expire_peer_queries(),
                frame = self.frames.recv() => match frame {
                    Some(Ok(Some(frame))) => {
                        if let Err(reason) = self.on_frame(frame).await {
                            return reason;
                        }
                    }
                    Some(Ok(None)) | None => return DisconnectReason::ServerClosed,
                    Some(Err(e)) => return network(&e),
                },
                command = commands.recv() => match command {
                    None => {
                        self.sign_off().await;
                        return DisconnectReason::Requested;
                    }
                    Some(Command::Disconnect(reply)) => {
                        self.sign_off().await;
                        let _ = reply.send(Ok(()));
                        return DisconnectReason::Requested;
                    }
                    Some(command) => {
                        if let Err(e) = self.on_command(command).await {
                            return network(&e);
                        }
                    }
                },
                _ = keepalive.tick() => {
                    if let Err(e) = self.writer.send_keepalive().await {
                        return network(&e);
                    }
                    if let Err(e) = self.expire_stale().await {
                        return network(&e);
                    }
                }
            }
        }
    }

    // ---- server input -----------------------------------------------------

    async fn on_frame(&mut self, frame: Frame) -> Result<(), DisconnectReason> {
        match frame.channel {
            Channel::Data => match RawSnac::from_frame(&frame) {
                Ok(snac) => self.on_snac(snac).await,
                Err(e) => {
                    warn!(error = %e, "undecodable SNAC header");
                    Ok(())
                }
            },
            Channel::Signoff => Err(signoff_reason(&frame.payload)),
            Channel::Signon | Channel::Error | Channel::KeepAlive => Ok(()),
        }
    }

    async fn on_snac(&mut self, snac: RawSnac) -> Result<(), DisconnectReason> {
        let header = snac.header;
        let incoming = match decode(&header, &snac.body, self.config.legacy_charset) {
            Ok(incoming) => incoming,
            Err(e) => {
                warn!(family = header.family, subtype = header.subtype, error = %e, "skipping undecodable SNAC");
                return Ok(());
            }
        };
        self.on_incoming(incoming, header.request_id, header.more_to_come())
            .await
            .map_err(|e| network(&e))
    }

    #[allow(clippy::too_many_lines)]
    async fn on_incoming(&mut self, incoming: Incoming, request_id: u32, more: bool) -> Result<()> {
        match incoming {
            Incoming::Error(e) => self.on_error(request_id, e.family, e.code).await?,
            Incoming::HostAck(_) => match self.take_pending(request_id) {
                Some(Pending::MessageAck { to, id, reply }) => {
                    let _ = reply.send(Ok(()));
                    self.emit(Event::MessageAcked { to, id });
                }
                Some(Pending::CustomAck(reply)) => drop(reply.send(Ok(()))),
                Some(_) | None => {}
            },
            Incoming::Message(message) => self.on_message(message).await?,
            Incoming::ClientError(e) => self.on_client_error(&e),
            Incoming::UserInfo(info) => self.on_user_info(request_id, info).await?,
            Incoming::Typing(t) => {
                if let Ok(uin) = t.screen_name.parse() {
                    self.emit(Event::Typing {
                        uin,
                        state: t.state,
                    });
                }
            }
            Incoming::BuddyArrived(info) => {
                if let Ok(uin) = info.screen_name.parse() {
                    self.update_presence(uin, Presence::from_user_info(&info));
                }
            }
            Incoming::BuddyDeparted(info) => {
                if let Ok(uin) = info.screen_name.parse() {
                    // of a watched user who was invisible, leaving is the
                    // only sign the server gives
                    if self.roster.contact(uin).is_none()
                        && self.roster.presence(uin) == Presence::Offline
                    {
                        self.emit(Event::PresenceChanged {
                            uin,
                            presence: Presence::Offline,
                        });
                    }
                    self.update_presence(uin, Presence::Offline);
                }
            }
            Incoming::Warned(w) => self.emit(Event::Warned { level: w.level }),
            Incoming::RateChange(RateChange { code, .. }) if code == RateChange::LIMITED => {
                self.emit(Event::RateLimited);
            }
            Incoming::FeedbagStatus(codes) => self.on_feedbag_status(request_id, codes).await?,
            Incoming::FeedbagInserted(items) | Incoming::FeedbagUpdated(items) => {
                self.apply_remote(&FeedbagChange {
                    updates: items,
                    ..FeedbagChange::default()
                });
            }
            Incoming::FeedbagDeleted(items) => {
                self.apply_remote(&FeedbagChange {
                    deletes: items,
                    ..FeedbagChange::default()
                });
            }
            Incoming::Feedbag(reply) => {
                if matches!(self.take_pending(request_id), Some(Pending::Resync)) {
                    self.roster.replace_items(reply.items);
                    self.roster.set_last_update(reply.last_update);
                    self.emit(Event::RosterChanged(self.roster.clone()));
                }
            }
            Incoming::AuthRequest(r) => {
                if let Ok(uin) = r.screen_name.parse() {
                    self.emit(Event::AuthorizationRequested {
                        uin,
                        reason: r.reason,
                    });
                }
            }
            Incoming::AuthReply(r) => {
                if let Ok(uin) = r.screen_name.parse() {
                    self.emit(Event::AuthorizationReplied {
                        uin,
                        granted: r.granted,
                        reason: r.reason,
                    });
                    if r.granted {
                        // the server cleared the "awaiting authorization" flag
                        self.resync().await?;
                    }
                }
            }
            Incoming::BuddyAdded(b) => {
                if let Ok(uin) = b.screen_name.parse() {
                    self.emit(Event::AddedBy { uin });
                }
            }
            Incoming::Icq(reply) => self.on_icq(request_id, reply.kind, more).await?,
            Incoming::BartUploaded(r) => {
                if let Some(Pending::BartUpload(reply)) = self.take_pending(request_id) {
                    let result = if r.code == oscar_proto::messages::bart::UploadReply::SUCCESS {
                        Ok(r.id)
                    } else {
                        Err(Error::Rejected)
                    };
                    let _ = reply.send(result);
                }
            }
            Incoming::BartDownloaded(r) => {
                if let Some(Pending::BartDownload(reply)) = self.take_pending(request_id) {
                    let _ = reply.send(Ok(r.data));
                }
            }
            other => trace!(?other, "ignored"),
        }
        Ok(())
    }

    async fn on_error(&mut self, request_id: u32, family: u16, code: u16) -> Result<()> {
        debug!(request_id, family, code, "server error");
        if self
            .feedbag_in_flight
            .as_ref()
            .is_some_and(|f| f.request_id == request_id)
        {
            if let Some(job) = self.feedbag_in_flight.take() {
                let _ = job.reply.send(Err(Error::Server { family, code }));
            }
            self.resync().await?;
            return self.pump_feedbag().await;
        }
        if let Some(at) = self
            .peer_queries
            .iter()
            .position(|q| q.request_id == request_id)
        {
            // the other user is offline or blocks this one
            self.peer_queries.swap_remove(at).reply.nothing();
            return Ok(());
        }
        let error = || Error::Server { family, code };
        match self.take_pending(request_id) {
            Some(Pending::AwayMessage { reply, .. }) => drop(reply.send(Ok(None))),
            Some(Pending::MessageAck { reply, .. } | Pending::CustomAck(reply)) => {
                drop(reply.send(Err(error())));
            }
            Some(Pending::Icq { reply, .. }) => drop(reply.send(Err(error()))),
            Some(Pending::BartUpload(reply)) => drop(reply.send(Err(error()))),
            Some(Pending::BartDownload(reply)) => drop(reply.send(Err(error()))),
            Some(Pending::OfflineFetch | Pending::Resync) | None => {}
        }
        Ok(())
    }

    async fn on_message(&mut self, message: IncomingMessage) -> Result<()> {
        let Ok(from) = message.sender.screen_name.parse::<Uin>() else {
            return Ok(());
        };
        let sent_at = message
            .sent_at
            .map(|s| UNIX_EPOCH + Duration::from_secs(u64::from(s)));
        let id = Some(message.cookie);
        let event = match message.content {
            Content::Text {
                text,
                auto_response,
            } => Event::MessageReceived(Message {
                from,
                text,
                kind: if auto_response {
                    MessageKind::AutoReply
                } else {
                    MessageKind::Text
                },
                sent_at,
                // the server stamps the send time only on stored messages
                offline: sent_at.is_some(),
                id,
            }),
            Content::Icq { kind, text } => {
                match icq_message_event(from, kind, text, sent_at, sent_at.is_some(), id) {
                    Some(event) => event,
                    None => return Ok(()),
                }
            }
            Content::Rendezvous { data } => {
                return self.on_relay(from, message.cookie, &data).await;
            }
            Content::Other { .. } => return Ok(()),
        };
        self.emit(event);
        Ok(())
    }

    /// A message relayed from another client: text, or a question about
    /// this user's away message or x-status.
    async fn on_relay(&mut self, from: Uin, cookie: u64, data: &[u8]) -> Result<()> {
        let legacy = self.config.legacy_charset;
        let Some(incoming) = relay::decode_incoming(data, legacy) else {
            if let Some((capability, payload)) = relay::decode_custom(data) {
                self.emit(Event::CustomReceived {
                    from,
                    capability,
                    payload,
                    id: cookie,
                });
            }
            return Ok(());
        };
        let ack = |seq, kind, answer| relay::Ack {
            cookie,
            to: from.to_string(),
            seq,
            kind,
            status: self.appearance.status.code(),
            answer,
        };
        match incoming {
            relay::Incoming::Text { seq, text } => {
                let receipt = ack(seq, relay::TYPE_PLAIN, relay::Answer::Received);
                self.emit(Event::MessageReceived(Message {
                    from,
                    text,
                    kind: MessageKind::Text,
                    sent_at: None,
                    offline: false,
                    id: Some(cookie),
                }));
                self.send_unanswered(&receipt).await?;
            }
            relay::Incoming::AwayRequest { seq, kind } => {
                let text = legacy.encode(self.appearance.published_away_message());
                let answer = ack(seq, kind, relay::Answer::AwayMessage(text));
                self.emit(Event::StatusRequested {
                    uin: from,
                    what: StatusRequest::AwayMessage,
                });
                self.send_unanswered(&answer).await?;
            }
            relay::Incoming::XtrazQuery { seq } => {
                self.emit(Event::StatusRequested {
                    uin: from,
                    what: StatusRequest::XStatus,
                });
                let Some(x_status) = self.appearance.x_status else {
                    return Ok(());
                };
                let XStatusText { title, description } = self.appearance.x_status_text.clone();
                let title = if title.is_empty() && description.is_empty() {
                    x_status.label().to_owned()
                } else {
                    title
                };
                let index = x_status.id().saturating_add(1);
                if let Some(seq) = seq {
                    let answer = ack(
                        seq,
                        relay::TYPE_PLUGIN,
                        relay::Answer::XStatus {
                            uin: self.uin.to_string(),
                            index,
                            title,
                            description,
                        },
                    );
                    self.send_unanswered(&answer).await?;
                } else {
                    let reply = relay::ShortXtrazReply {
                        cookie: rand::random(),
                        to: from.to_string(),
                        uin: self.uin.to_string(),
                        index,
                        title,
                        description,
                    };
                    self.send_unanswered(&reply).await?;
                }
            }
            relay::Incoming::XtrazReply(text) => {
                let found = self
                    .peer_queries
                    .iter()
                    .position(|q| q.uin == from && matches!(q.reply, PeerReply::XStatusText(_)));
                if let Some(at) = found {
                    let query = self.peer_queries.swap_remove(at);
                    query.reply.answer(relay::Reply::XStatus(text));
                }
            }
        }
        Ok(())
    }

    /// An answer from another client, or its refusal of a message.
    fn on_client_error(&mut self, e: &ClientError) {
        let Some(at) = self.peer_queries.iter().position(|q| q.cookie == e.cookie) else {
            return;
        };
        let query = self.peer_queries.swap_remove(at);
        if e.code == relay::ACK_CODE {
            let answer = relay::decode_reply(&e.data, self.config.legacy_charset);
            query.reply.answer(answer);
        } else {
            query.reply.nothing();
        }
    }

    /// The server's answer to an away message query. ICQ clients keep the
    /// message to themselves, so if the server has none and the user is
    /// away in a client that answers relayed questions, ask that client.
    async fn on_user_info(&mut self, request_id: u32, info: UserInfoReply) -> Result<()> {
        let Some(Pending::AwayMessage { uin, reply }) = self.take_pending(request_id) else {
            return Ok(());
        };
        let legacy = self.config.legacy_charset;
        if let Some(text) = info.away_message.and_then(|b| non_empty(legacy.decode(&b))) {
            let _ = reply.send(Ok(Some(text)));
            return Ok(());
        }
        let (status, _) = info.user.status();
        let relays = info.user.capabilities().contains(&caps::SERVER_RELAY);
        let Some(kind) = relay::away_request_kind(status).filter(|_| relays) else {
            let _ = reply.send(Ok(None));
            return Ok(());
        };
        let cookie = rand::random();
        let request = relay::Request {
            cookie,
            to: uin.to_string(),
            seq: self.next_relay_seq(),
            status: self.appearance.status.code(),
            payload: relay::Payload::AwayRequest(kind),
        };
        let id = self.request_id();
        self.writer.send_snac(&request, id).await?;
        self.peer_queries.push(PeerQuery {
            cookie,
            request_id: id,
            uin,
            deadline: Instant::now() + self.peer_wait(),
            reply: PeerReply::AwayMessage(reply),
        });
        Ok(())
    }

    /// Sends a message nobody answers; there is nothing to track.
    async fn send_unanswered<M: oscar_proto::messages::Outgoing>(
        &mut self,
        message: &M,
    ) -> Result<()> {
        let id = self.request_id();
        match self.writer.send_snac(message, id).await {
            // too large for a frame: skip it, the session goes on
            Err(Error::InvalidArgument(TOO_LARGE)) => Ok(()),
            other => other,
        }
    }

    /// Stays below the caller's own timeout, so that it gets "no answer"
    /// rather than a timeout error.
    fn peer_wait(&self) -> Duration {
        PEER_WAIT.min(self.config.request_timeout / 5 * 4)
    }

    fn expire_peer_queries(&mut self) {
        let now = Instant::now();
        let (expired, waiting) = core::mem::take(&mut self.peer_queries)
            .into_iter()
            .partition(|q| q.deadline <= now);
        self.peer_queries = waiting;
        for query in expired {
            query.reply.nothing();
        }
    }

    async fn fetch_away_message(&mut self, uin: Uin, reply: Reply<Option<String>>) -> Result<()> {
        let id = self.request_id();
        self.track(id, Pending::AwayMessage { uin, reply });
        let query = AwayMessageQuery {
            screen_name: uin.to_string(),
        };
        let sent = self.writer.send_snac(&query, id).await;
        self.settle_send(id, sent)
    }

    async fn fetch_x_status_text(
        &mut self,
        uin: Uin,
        reply: Reply<Option<XStatusText>>,
    ) -> Result<()> {
        let cookie = rand::random();
        let query = relay::XtrazQuery {
            cookie,
            to: uin.to_string(),
            from: self.uin.to_string(),
            seq: self.next_relay_seq(),
            status: self.appearance.status.code(),
        };
        let id = self.request_id();
        self.writer.send_snac(&query, id).await?;
        self.peer_queries.push(PeerQuery {
            cookie,
            request_id: id,
            uin,
            deadline: Instant::now() + self.peer_wait(),
            reply: PeerReply::XStatusText(reply),
        });
        Ok(())
    }

    async fn publish_away_message(&mut self) -> Result<()> {
        let message = SetAwayMessage {
            text: self.appearance.published_away_message().to_owned(),
        };
        let id = self.request_id();
        self.writer.send_snac(&message, id).await
    }

    async fn on_icq(&mut self, request_id: u32, kind: ReplyKind, more: bool) -> Result<()> {
        let is_offline_fetch = match self.pending.get(&request_id) {
            Some(Tracked {
                pending: Pending::OfflineFetch,
                ..
            }) => true,
            Some(Tracked {
                pending: Pending::Icq { .. },
                ..
            }) => false,
            _ => return Ok(()),
        };

        if is_offline_fetch {
            match kind {
                ReplyKind::OfflineMessage(m) => self.emit_offline(&m),
                ReplyKind::OfflineMessagesDone => {
                    self.pending.remove(&request_id);
                    // delivered: let the server forget them
                    let id = self.request_id();
                    let body = icq::Request::DeleteOfflineMessages
                        .to_body(self.uin.get(), self.next_icq_seq());
                    self.writer
                        .send_raw_snac(icq::Request::FAMILY, icq::Request::SUBTYPE, &body, id)
                        .await?;
                }
                ReplyKind::Meta { .. } | ReplyKind::Other { .. } => {}
            }
            return Ok(());
        }

        let done = match &kind {
            ReplyKind::OfflineMessagesDone => true,
            ReplyKind::OfflineMessage(_) => false,
            _ => !more,
        };
        if let Some(Tracked {
            pending: Pending::Icq { collected, .. },
            ..
        }) = self.pending.get_mut(&request_id)
        {
            collected.push(kind);
        }
        if done && let Some(Pending::Icq { collected, reply }) = self.take_pending(request_id) {
            let _ = reply.send(Ok(collected));
        }
        Ok(())
    }

    fn emit_offline(&self, m: &OfflineMessage) {
        let Some(from) = Uin::new(m.sender_uin) else {
            return;
        };
        let (y, mo, d, h, mi) = m.sent;
        let sent_at = utc_to_system_time(y, mo, d, h, mi);
        let text = m.text(self.config.legacy_charset);
        if let Some(event) = icq_message_event(from, m.kind, text, sent_at, true, None) {
            self.emit(event);
        }
    }

    fn update_presence(&mut self, uin: Uin, presence: Presence) {
        if self.roster.presence(uin) == presence {
            return;
        }
        self.roster.set_presence(uin, presence.clone());
        self.emit(Event::PresenceChanged { uin, presence });
    }

    fn apply_remote(&mut self, change: &FeedbagChange) {
        self.roster.apply(change);
        self.emit(Event::RosterChanged(self.roster.clone()));
    }

    // ---- commands ---------------------------------------------------------

    #[allow(clippy::too_many_lines, reason = "one arm per command")]
    async fn on_command(&mut self, command: Command) -> Result<()> {
        if command.is_abandoned() {
            // the caller timed out while the command waited in the queue;
            // running it now would act behind their back
            return Ok(());
        }
        match command {
            Command::Send(out, reply) => {
                let id = self.request_id();
                let sent = self
                    .writer
                    .send_raw_snac(out.family, out.subtype, &out.body, id)
                    .await;
                match sent {
                    Err(Error::InvalidArgument(what)) => {
                        let _ = reply.send(Err(Error::InvalidArgument(what)));
                    }
                    other => {
                        other?;
                        let _ = reply.send(Ok(()));
                    }
                }
            }
            Command::SendMessage(message, reply) => {
                let Ok(to) = message.to.parse() else {
                    let _ = reply.send(Err(Error::InvalidArgument("recipient")));
                    return Ok(());
                };
                let id = self.request_id();
                let cookie = message.cookie;
                self.track(
                    id,
                    Pending::MessageAck {
                        to,
                        id: cookie,
                        reply,
                    },
                );
                let sent = self.writer.send_snac(&message, id).await;
                self.settle_send(id, sent)?;
            }
            Command::SendCustom(request, reply) => {
                let id = self.request_id();
                self.track(id, Pending::CustomAck(reply));
                let sent = self.writer.send_snac(&request, id).await;
                self.settle_send(id, sent)?;
            }
            Command::SetStatus(status, reply) => {
                let id = self.request_id();
                let message = SetStatus {
                    status: status.to_wire(self.config.status_flags),
                    dc_info: None,
                };
                self.writer.send_snac(&message, id).await?;
                let before = self.appearance.published_away_message().to_owned();
                self.appearance.status = status;
                if self.appearance.published_away_message() != before {
                    self.publish_away_message().await?;
                }
                let _ = reply.send(Ok(()));
            }
            Command::SetAwayMessage(text, reply) => {
                let before = self.appearance.published_away_message().to_owned();
                self.appearance.away_message = text;
                if self.appearance.published_away_message() != before {
                    self.publish_away_message().await?;
                }
                let _ = reply.send(Ok(()));
            }
            Command::SetXStatusText(text, reply) => {
                self.appearance.x_status_text = text;
                let _ = reply.send(Ok(()));
            }
            Command::FetchAwayMessage(uin, reply) => self.fetch_away_message(uin, reply).await?,
            Command::FetchXStatusText(uin, reply) => self.fetch_x_status_text(uin, reply).await?,
            Command::SetStatusText(text, reply) => {
                let id = self.request_id();
                let message = SetStatusText { text };
                self.writer.send_snac(&message, id).await?;
                self.appearance.status_text = message.text;
                let _ = reply.send(Ok(()));
            }
            Command::SetXStatus(x_status, reply) => {
                self.appearance.x_status = x_status;
                let id = self.request_id();
                let message = self.appearance.capabilities(&self.config.profile);
                self.writer.send_snac(&message, id).await?;
                let _ = reply.send(Ok(()));
            }
            Command::Feedbag(op, reply) => {
                self.feedbag_queue.push_back((op, reply));
                self.pump_feedbag().await?;
            }
            Command::Icq(request, reply) => {
                let request = *request;
                self.send_icq(
                    &request,
                    Pending::Icq {
                        collected: Vec::new(),
                        reply,
                    },
                )
                .await?;
            }
            Command::BartUpload { kind, data, reply } => {
                if data.is_empty() {
                    let _ = reply.send(Err(Error::InvalidArgument("image is empty")));
                    return Ok(());
                }
                let id = self.request_id();
                self.track(id, Pending::BartUpload(reply));
                let sent = self.writer.send_snac(&UploadQuery { kind, data }, id).await;
                self.settle_send(id, sent)?;
            }
            Command::BartDownload(query, reply) => {
                let id = self.request_id();
                self.track(id, Pending::BartDownload(reply));
                let sent = self.writer.send_snac(&query, id).await;
                self.settle_send(id, sent)?;
            }
            Command::Roster(reply) => {
                let _ = reply.send(Ok(self.roster.clone()));
            }
            Command::Disconnect(_) => unreachable!("handled by the run loop"),
        }
        Ok(())
    }

    async fn send_icq(&mut self, request: &icq::Request, pending: Pending) -> Result<()> {
        let id = self.request_id();
        let body = request.to_body(self.uin.get(), self.next_icq_seq());
        self.track(id, pending);
        let sent = self
            .writer
            .send_raw_snac(icq::Request::FAMILY, icq::Request::SUBTYPE, &body, id)
            .await;
        self.settle_send(id, sent)
    }

    /// Handles the result of sending a tracked request. A message too large
    /// for a frame was not sent: only that request fails, the session goes
    /// on. Any other error is a broken connection.
    fn settle_send(&mut self, id: u32, sent: Result<()>) -> Result<()> {
        match sent {
            Err(Error::InvalidArgument(TOO_LARGE)) => {
                if let Some(pending) = self.take_pending(id) {
                    fail_pending(pending, || Error::InvalidArgument(TOO_LARGE));
                }
                Ok(())
            }
            other => other,
        }
    }

    // ---- contact list changes ---------------------------------------------

    /// Starts the next queued change if none is in flight. Changes run one
    /// at a time so that each is planned against a confirmed roster.
    async fn pump_feedbag(&mut self) -> Result<()> {
        while self.feedbag_in_flight.is_none() {
            let Some((op, reply)) = self.feedbag_queue.pop_front() else {
                return Ok(());
            };
            let (change, new_group_id) = match self.plan(op) {
                Ok(planned) => planned,
                Err(e) => {
                    let _ = reply.send(Err(e));
                    continue;
                }
            };
            let expected = change.operation_count();
            if expected == 0 {
                let _ = reply.send(Ok(FeedbagOutcome::Applied { new_group_id }));
                continue;
            }
            let id = self.request_id();
            self.send_change(&change, id).await?;
            self.feedbag_in_flight = Some(InFlight {
                request_id: id,
                change,
                expected,
                codes: Vec::new(),
                new_group_id,
                reply,
                since: Instant::now(),
            });
        }
        Ok(())
    }

    fn plan(&mut self, op: FeedbagOp) -> Result<(FeedbagChange, Option<u16>)> {
        let r = &mut self.roster;
        Ok(match op {
            FeedbagOp::AddContact {
                uin,
                group_id,
                alias,
                pending,
            } => (
                r.plan_add_contact(uin, group_id, alias.as_deref(), pending)?,
                None,
            ),
            FeedbagOp::RemoveContact(uin) => (r.plan_remove_contact(uin)?, None),
            FeedbagOp::RenameContact { uin, alias } => {
                (r.plan_rename_contact(uin, alias.as_deref())?, None)
            }
            FeedbagOp::MoveContact { uin, group_id } => (r.plan_move_contact(uin, group_id)?, None),
            FeedbagOp::AddGroup(name) => {
                let (change, id) = r.plan_add_group(&name)?;
                (change, Some(id))
            }
            FeedbagOp::RenameGroup { id, name } => (r.plan_rename_group(id, &name)?, None),
            FeedbagOp::RemoveGroup(id) => (r.plan_remove_group(id)?, None),
            FeedbagOp::AddToList(kind, uin) => (r.plan_add_to_list(kind, uin)?, None),
            FeedbagOp::RemoveFromList(kind, uin) => (r.plan_remove_from_list(kind, uin)?, None),
            FeedbagOp::SetPrivacy(mode) => (r.plan_set_privacy(mode), None),
            FeedbagOp::SetIcon(id) => (r.plan_set_icon(&id), None),
        })
    }

    async fn send_change(&mut self, change: &FeedbagChange, id: u32) -> Result<()> {
        self.writer.send_snac(&StartCluster, id).await?;
        if !change.deletes.is_empty() {
            self.writer
                .send_snac(&Delete(change.deletes.clone()), id)
                .await?;
        }
        if !change.inserts.is_empty() {
            self.writer
                .send_snac(&Insert(change.inserts.clone()), id)
                .await?;
        }
        if !change.updates.is_empty() {
            self.writer
                .send_snac(&Update(change.updates.clone()), id)
                .await?;
        }
        self.writer.send_snac(&EndCluster, id).await
    }

    async fn on_feedbag_status(&mut self, request_id: u32, codes: Vec<u16>) -> Result<()> {
        let Some(job) = self
            .feedbag_in_flight
            .as_mut()
            .filter(|j| j.request_id == request_id)
        else {
            return Ok(());
        };
        job.codes.extend(codes);
        job.expected -= 1;
        if job.expected > 0 {
            return Ok(());
        }
        let Some(job) = self.feedbag_in_flight.take() else {
            return Ok(());
        };

        let failure = job.codes.iter().copied().find(|&c| c != fb::STATUS_OK);
        match failure {
            None => {
                self.roster.apply(&job.change);
                let _ = job.reply.send(Ok(FeedbagOutcome::Applied {
                    new_group_id: job.new_group_id,
                }));
                self.emit(Event::RosterChanged(self.roster.clone()));
            }
            Some(fb::STATUS_AUTH_REQUIRED) => {
                let _ = job.reply.send(Ok(FeedbagOutcome::AuthorizationRequired));
                // the server may have applied part of the change (the group
                // order) without the contact; reload to match it
                self.resync().await?;
            }
            Some(code) => {
                let _ = job.reply.send(Err(Error::FeedbagRejected(code)));
                self.resync().await?;
            }
        }
        self.pump_feedbag().await
    }

    /// Reloads the roster from the server after a partial failure.
    async fn resync(&mut self) -> Result<()> {
        let id = self.request_id();
        self.track(id, Pending::Resync);
        self.writer.send_snac(&fbm::Query, id).await
    }

    // ---- bookkeeping ------------------------------------------------------

    fn request_id(&mut self) -> u32 {
        let id = self.next_request_id;
        // stay below 0x8000_0000, which marks server-initiated SNACs
        self.next_request_id = if id >= 0x7FFF_FFFF {
            0x0001_0000
        } else {
            id + 1
        };
        id
    }

    fn next_relay_seq(&mut self) -> u16 {
        let seq = self.relay_seq;
        self.relay_seq = seq.wrapping_sub(1).max(1);
        seq
    }

    fn next_icq_seq(&mut self) -> u16 {
        let seq = self.icq_seq;
        self.icq_seq = seq.wrapping_add(1).max(1);
        seq
    }

    fn track(&mut self, id: u32, pending: Pending) {
        self.pending.insert(
            id,
            Tracked {
                pending,
                since: Instant::now(),
            },
        );
    }

    fn take_pending(&mut self, id: u32) -> Option<Pending> {
        self.pending.remove(&id).map(|t| t.pending)
    }

    /// Fails requests the server never answered.
    async fn expire_stale(&mut self) -> Result<()> {
        let limit = self.config.request_timeout.saturating_mul(2);
        let stale: Vec<u32> = self
            .pending
            .iter()
            .filter(|(_, t)| t.since.elapsed() > limit)
            .map(|(&id, _)| id)
            .collect();
        for id in stale {
            if let Some(pending) = self.take_pending(id) {
                fail_pending(pending, || Error::Timeout);
            }
        }
        if self
            .feedbag_in_flight
            .as_ref()
            .is_some_and(|j| j.since.elapsed() > limit)
        {
            if let Some(job) = self.feedbag_in_flight.take() {
                let _ = job.reply.send(Err(Error::Timeout));
            }
            self.resync().await?;
            self.pump_feedbag().await?;
        }
        Ok(())
    }

    fn fail_everything(&mut self) {
        for (_, tracked) in self.pending.drain() {
            fail_pending(tracked.pending, || Error::NotConnected);
        }
        for query in self.peer_queries.drain(..) {
            query.reply.fail(Error::NotConnected);
        }
        if let Some(job) = self.feedbag_in_flight.take() {
            let _ = job.reply.send(Err(Error::NotConnected));
        }
        for (_, reply) in self.feedbag_queue.drain(..) {
            let _ = reply.send(Err(Error::NotConnected));
        }
        self.roster.clear_presence();
    }

    fn emit(&self, event: Event) {
        // no receiver: the app dropped the event stream; keep running
        let _ = self.events.send(event);
    }
}

fn fail_pending(pending: Pending, error: impl Fn() -> Error) {
    match pending {
        Pending::MessageAck { reply, .. } | Pending::CustomAck(reply) => {
            drop(reply.send(Err(error())));
        }
        Pending::Icq { reply, .. } => drop(reply.send(Err(error()))),
        Pending::BartUpload(reply) => drop(reply.send(Err(error()))),
        Pending::BartDownload(reply) => drop(reply.send(Err(error()))),
        Pending::AwayMessage { reply, .. } => drop(reply.send(Err(error()))),
        Pending::OfflineFetch | Pending::Resync => {}
    }
}

fn non_empty(text: String) -> Option<String> {
    (!text.trim().is_empty()).then_some(text)
}

/// How long [`Session::sign_off`] waits for the server to close.
const SIGN_OFF_DRAIN: Duration = Duration::from_secs(2);

async fn read_frames(mut reader: FrameReader<ReadHalf<BoxStream>>, tx: mpsc::Sender<FrameResult>) {
    loop {
        let result = reader.next().await;
        let last = !matches!(result, Ok(Some(_)));
        if tx.send(result).await.is_err() || last {
            return;
        }
    }
}

fn network(error: &Error) -> DisconnectReason {
    DisconnectReason::Network(error.to_string())
}

/// Reads the reason code a server puts in a signoff frame.
///
/// The server writes the code as one byte; older servers used two.
fn signoff_reason(payload: &[u8]) -> DisconnectReason {
    const TLV_DISCONNECT_REASON: u16 = 0x0009;
    const REASON_OTHER_LOGIN: u32 = 0x0001;
    let code = TlvList::decode_rest(&mut Reader::new(payload))
        .ok()
        .and_then(|t| t.get_uint(TLV_DISCONNECT_REASON));
    if code == Some(REASON_OTHER_LOGIN) {
        DisconnectReason::SignedOnElsewhere
    } else {
        DisconnectReason::ServerClosed
    }
}

/// Maps a channel 4 (ICQ) message to an event.
fn icq_message_event(
    from: Uin,
    kind: u8,
    text: String,
    sent_at: Option<SystemTime>,
    offline: bool,
    id: Option<u64>,
) -> Option<Event> {
    let message = |kind| {
        Event::MessageReceived(Message {
            from,
            text: text.clone(),
            kind,
            sent_at,
            offline,
            id,
        })
    };
    Some(match kind {
        icbm::MSG_TYPE_PLAIN => message(MessageKind::Text),
        icbm::MSG_TYPE_URL => message(MessageKind::Url),
        icbm::MSG_TYPE_AUTH_REQ => Event::AuthorizationRequested {
            uin: from,
            reason: auth_reason(&text),
        },
        icbm::MSG_TYPE_AUTH_OK | icbm::MSG_TYPE_AUTH_DENY => Event::AuthorizationReplied {
            uin: from,
            granted: kind == icbm::MSG_TYPE_AUTH_OK,
            reason: text,
        },
        icbm::MSG_TYPE_ADDED => Event::AddedBy { uin: from },
        _ => return None,
    })
}

/// Legacy auth requests pack nick, names and e-mail before the reason,
/// separated by `0xFE`; the reason is the last field.
fn auth_reason(text: &str) -> String {
    text.rsplit('\u{FE}').next().unwrap_or(text).to_owned()
}

/// Converts a UTC calendar time to [`SystemTime`].
fn utc_to_system_time(year: u16, month: u8, day: u8, hour: u8, minute: u8) -> Option<SystemTime> {
    if year < 1970 || !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    // days since 1970-01-01, from Howard Hinnant's `days_from_civil`
    let (y, m) = if month <= 2 {
        (i64::from(year) - 1, i64::from(month) + 9)
    } else {
        (i64::from(year), i64::from(month) - 3)
    };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * m + 2) / 5 + i64::from(day) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    let secs = days * 86_400 + i64::from(hour) * 3_600 + i64::from(minute) * 60;
    u64::try_from(secs)
        .ok()
        .map(|s| UNIX_EPOCH + Duration::from_secs(s))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_calendar_time() {
        let t = utc_to_system_time(2024, 3, 1, 12, 30).unwrap();
        assert_eq!(
            t.duration_since(UNIX_EPOCH).unwrap().as_secs(),
            1_709_296_200
        );
        assert!(utc_to_system_time(0, 0, 0, 0, 0).is_none());
    }

    #[test]
    fn auth_reason_is_last_field() {
        assert_eq!(
            auth_reason("nick\u{FE}first\u{FE}last\u{FE}mail\u{FE}0\u{FE}please"),
            "please"
        );
        assert_eq!(auth_reason("please"), "please");
    }

    #[test]
    fn reads_signoff_reason() {
        use oscar_proto::tlv::Tlv;
        // open-oscar-server sends the code as one byte (wire.OServiceDiscErrNewLogin)
        for tlv in [Tlv::new(9, [1]), Tlv::u16(9, 1)] {
            let mut w = oscar_proto::buf::Writer::new();
            tlv.encode(&mut w);
            Tlv::new(0x0B, "https://example").encode(&mut w);
            assert_eq!(
                signoff_reason(w.as_ref()),
                DisconnectReason::SignedOnElsewhere
            );
        }
        assert_eq!(signoff_reason(&[]), DisconnectReason::ServerClosed);
    }
}
