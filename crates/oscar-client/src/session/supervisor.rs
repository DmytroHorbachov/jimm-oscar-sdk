//! Keeps a session alive: runs it, and after a network failure signs on again
//! with exponential backoff, keeping the status the user had.

use std::sync::{Arc, Mutex};

use oscar_proto::Status;
use tokio::sync::mpsc;
use tracing::{info, warn};

use super::actor::Session;
use super::command::Command;
use crate::config::{Config, Credentials};
use crate::error::{Error, Result};
use crate::event::{DisconnectReason, Event};
use crate::login;

/// Signs on and starts the supervisor task. Fails if the first sign-on fails,
/// so that wrong passwords surface immediately.
pub(crate) async fn spawn(
    config: Arc<Config>,
    credentials: Arc<Mutex<Credentials>>,
    commands: mpsc::Receiver<Command>,
    events: mpsc::UnboundedSender<Event>,
) -> Result<()> {
    let snapshot = lock(&credentials).clone();
    let status = config.initial_status;
    let established =
        login::sign_on(&config, &snapshot, status.to_wire(config.status_flags)).await?;
    let session = Session::new(
        established,
        Arc::clone(&config),
        snapshot.uin,
        status,
        events.clone(),
    );
    tokio::spawn(supervise(session, config, credentials, commands, events));
    Ok(())
}

async fn supervise(
    mut session: Session,
    config: Arc<Config>,
    credentials: Arc<Mutex<Credentials>>,
    mut commands: mpsc::Receiver<Command>,
    events: mpsc::UnboundedSender<Event>,
) {
    loop {
        let end = session.run(&mut commands).await;
        info!(reason = ?end.reason, "session ended");
        let retry = end.reason.allows_reconnect() && config.reconnect.enabled;
        let _ = events.send(Event::Disconnected { reason: end.reason });
        if !retry {
            return;
        }
        match reconnect(&config, &credentials, end.status, &mut commands, &events).await {
            Some(next) => session = next,
            None => return,
        }
    }
}

/// Tries to sign on again until it works, the policy gives up, or the user
/// disconnects. Commands sent meanwhile fail with [`Error::NotConnected`].
async fn reconnect(
    config: &Arc<Config>,
    credentials: &Arc<Mutex<Credentials>>,
    status: Status,
    commands: &mut mpsc::Receiver<Command>,
    events: &mpsc::UnboundedSender<Event>,
) -> Option<Session> {
    let policy = config.reconnect;
    let mut attempt = 0;
    loop {
        attempt += 1;
        if policy.max_attempts.is_some_and(|max| attempt > max) {
            let _ = events.send(Event::Disconnected {
                reason: DisconnectReason::GaveUp,
            });
            return None;
        }
        let delay = policy.delay(attempt);
        let _ = events.send(Event::Reconnecting { attempt, delay });

        let sleep = tokio::time::sleep(delay);
        tokio::pin!(sleep);
        loop {
            tokio::select! {
                () = &mut sleep => break,
                command = commands.recv() => match command {
                    None => return None,
                    Some(Command::Disconnect(reply)) => {
                        let _ = reply.send(Ok(()));
                        let _ = events.send(Event::Disconnected { reason: DisconnectReason::Requested });
                        return None;
                    }
                    Some(command) => command.fail(|| Error::NotConnected),
                },
            }
        }

        let snapshot = lock(credentials).clone();
        match login::sign_on(config, &snapshot, status.to_wire(config.status_flags)).await {
            Ok(established) => {
                return Some(Session::new(
                    established,
                    Arc::clone(config),
                    snapshot.uin,
                    status,
                    events.clone(),
                ));
            }
            Err(Error::LoginRefused(code)) => {
                warn!(?code, "password refused while reconnecting");
                let _ = events.send(Event::Disconnected {
                    reason: DisconnectReason::LoginRefused,
                });
                return None;
            }
            Err(e) => warn!(attempt, error = %e, "reconnect failed"),
        }
    }
}

pub(crate) fn lock(credentials: &Mutex<Credentials>) -> std::sync::MutexGuard<'_, Credentials> {
    // a poisoned lock only means another thread panicked mid-update of a
    // plain value; the data is still usable
    credentials
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}
