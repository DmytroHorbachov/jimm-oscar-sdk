//! Keeps a session alive: runs it, and after a network failure signs on again
//! with exponential backoff, keeping the status the user had.

use std::future::Future;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll};
use std::time::Duration;

use oscar_proto::messages::auth::LoginFailureCode;
use tokio::sync::mpsc;
use tracing::{error, info, warn};

use super::actor::{Session, SessionEnd};
use super::command::{Appearance, Command};
use crate::config::{Config, Credentials};
use crate::error::{Error, Result};
use crate::event::{DisconnectReason, Event, EventSender};
use crate::login::{self, Established};

/// How long to wait after the server rate-limited our logins. Its limiter
/// gives back one login per minute.
const RATE_LIMIT_PAUSE: Duration = Duration::from_secs(65);

/// Signs on and starts the supervisor task. Fails if the first sign-on fails,
/// so that wrong passwords surface immediately.
pub(crate) async fn spawn(
    config: Arc<Config>,
    credentials: Arc<Mutex<Credentials>>,
    commands: mpsc::Receiver<Command>,
    events: EventSender,
) -> Result<()> {
    let snapshot = lock(&credentials).clone();
    let appearance = Appearance::initial(&config);
    let established = login::sign_on(
        &config,
        &snapshot,
        &appearance,
        config.roster_cache.as_ref(),
    )
    .await?;
    let session = Session::new(
        established,
        Arc::clone(&config),
        snapshot.uin,
        appearance,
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
    events: EventSender,
) {
    loop {
        let appearance = session.appearance().clone();
        // A bug in the session must not kill the client silently: callers
        // would only ever see `Closed`. Report it and sign on afresh.
        let end = match CatchUnwind(Box::pin(session.run(&mut commands))).await {
            Ok(end) => end,
            Err(message) => {
                error!(%message, "session panicked");
                SessionEnd {
                    reason: DisconnectReason::Network(format!("internal error: {message}")),
                    appearance,
                    roster: None,
                }
            }
        };
        info!(reason = ?end.reason, "session ended");
        let retry = end.reason.allows_reconnect() && config.reconnect.enabled;
        let _ = events.send(Event::Disconnected {
            reason: end.reason.clone(),
        });
        if !retry {
            return;
        }
        match reconnect(&config, &credentials, end, &mut commands, &events).await {
            Some(next) => session = next,
            None => return,
        }
    }
}

/// What to do with a command that arrives while there is no session.
enum Interrupt {
    Continue,
    Stop,
}

/// Answers a command received between sessions: everything fails with
/// [`Error::NotConnected`] at once, except a disconnect, which stops
/// reconnecting.
fn between_sessions(command: Option<Command>, events: &EventSender) -> Interrupt {
    match command {
        None => Interrupt::Stop,
        Some(Command::Disconnect(reply)) => {
            let _ = reply.send(Ok(()));
            let _ = events.send(Event::Disconnected {
                reason: DisconnectReason::Requested,
            });
            Interrupt::Stop
        }
        Some(command) => {
            command.fail(|| Error::NotConnected);
            Interrupt::Continue
        }
    }
}

/// Tries to sign on again until it works, the policy gives up, or the user
/// disconnects. Commands sent meanwhile, also during a sign-on attempt, fail
/// at once with [`Error::NotConnected`].
async fn reconnect(
    config: &Arc<Config>,
    credentials: &Arc<Mutex<Credentials>>,
    end: SessionEnd,
    commands: &mut mpsc::Receiver<Command>,
    events: &EventSender,
) -> Option<Session> {
    let SessionEnd {
        appearance, roster, ..
    } = end;
    let cached = roster.or_else(|| config.roster_cache.clone());
    let policy = config.reconnect;
    let mut attempt = 0;
    let mut extra_pause = Duration::ZERO;
    loop {
        attempt += 1;
        if policy.max_attempts.is_some_and(|max| attempt > max) {
            let _ = events.send(Event::Disconnected {
                reason: DisconnectReason::GaveUp,
            });
            return None;
        }
        let delay = policy.delay(attempt).max(extra_pause);
        let _ = events.send(Event::Reconnecting { attempt, delay });

        let sleep = tokio::time::sleep(delay);
        tokio::pin!(sleep);
        loop {
            tokio::select! {
                () = &mut sleep => break,
                command = commands.recv() => {
                    if let Interrupt::Stop = between_sessions(command, events) {
                        return None;
                    }
                }
            }
        }

        let snapshot = lock(credentials).clone();
        let sign_on = login::sign_on(config, &snapshot, &appearance, cached.as_ref());
        tokio::pin!(sign_on);
        let result: Result<Established> = loop {
            tokio::select! {
                result = &mut sign_on => break result,
                command = commands.recv() => {
                    if let Interrupt::Stop = between_sessions(command, events) {
                        return None;
                    }
                }
            }
        };
        extra_pause = Duration::ZERO;
        match result {
            Ok(established) => {
                lock(credentials).forget_unconfirmed();
                return Some(Session::new(
                    established,
                    Arc::clone(config),
                    snapshot.uin,
                    appearance.clone(),
                    events.clone(),
                ));
            }
            Err(Error::LoginRefused(LoginFailureCode::RateLimited)) => {
                warn!(attempt, "login rate-limited; waiting before the next try");
                extra_pause = RATE_LIMIT_PAUSE;
            }
            Err(Error::LoginRefused(_)) if lock(credentials).try_unconfirmed() => {
                // a password change whose reply never came did go through
                info!("old password refused; trying the new one");
                attempt -= 1;
                extra_pause = Duration::ZERO;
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

/// Runs a future and turns a panic inside it into an error with the panic
/// message.
struct CatchUnwind<F>(Pin<Box<F>>);

impl<F: Future> Future for CatchUnwind<F> {
    type Output = Result<F::Output, String>;

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        let inner = &mut self.get_mut().0;
        match catch_unwind(AssertUnwindSafe(|| inner.as_mut().poll(cx))) {
            Ok(Poll::Ready(value)) => Poll::Ready(Ok(value)),
            Ok(Poll::Pending) => Poll::Pending,
            Err(payload) => Poll::Ready(Err(payload
                .downcast_ref::<&str>()
                .map(|s| (*s).to_owned())
                .or_else(|| payload.downcast_ref::<String>().cloned())
                .unwrap_or_else(|| "panic".to_owned()))),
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

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn catches_a_panic() {
        let ok = CatchUnwind(Box::pin(async { 1 })).await;
        assert_eq!(ok, Ok(1));
        let failed = CatchUnwind(Box::pin(async { panic!("boom") })).await;
        assert_eq!(failed, Err::<(), _>("boom".to_owned()));
    }
}
