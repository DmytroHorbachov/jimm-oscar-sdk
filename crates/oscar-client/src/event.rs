use std::collections::VecDeque;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use oscar_proto::Status;
pub use oscar_proto::messages::icbm::TypingState;
use tokio::sync::Notify;

use crate::domain::{Message, Presence, Roster, Uin};

/// What another client asked for, see [`Event::StatusRequested`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum StatusRequest {
    /// The away message.
    AwayMessage,
    /// The x-status title and description.
    XStatus,
}

/// Something that happened. Read them with [`Events::recv`].
#[derive(Debug, Clone)]
#[non_exhaustive]
pub enum Event {
    /// Signed on (first time or after a reconnect).
    Connected {
        /// Own UIN.
        uin: Uin,
        /// Status in effect.
        status: Status,
    },
    /// The whole contact list, sent after every sign-on.
    RosterLoaded(Roster),
    /// The contact list changed, by this client or another session.
    RosterChanged(Roster),
    /// A contact came online, went offline or changed status.
    PresenceChanged {
        /// Who.
        uin: Uin,
        /// New presence.
        presence: Presence,
    },
    /// A message arrived.
    MessageReceived(Message),
    /// Another client asked for this user's away message or x-status text
    /// (the SDK answers by itself). Clients show it as "read your status".
    StatusRequested {
        /// Who asked.
        uin: Uin,
        /// What.
        what: StatusRequest,
    },
    /// A message this client sent was delivered to the server.
    MessageAcked {
        /// Recipient.
        to: Uin,
        /// The id [`Client::send_message`](crate::Client::send_message)
        /// returned for it.
        id: u64,
    },
    /// Another client sent its own data in a channel 2 message (see
    /// [`Client::send_custom`](crate::Client::send_custom)): a call signal, a
    /// read receipt or anything else an application defines. The SDK does
    /// not interpret it; tell applications apart by `capability`.
    CustomReceived {
        /// Sender.
        from: Uin,
        /// The capability the sender put on the data.
        capability: [u8; 16],
        /// The data, as sent.
        payload: Vec<u8>,
        /// The message cookie, what `send_custom` returned to the sender.
        id: u64,
    },
    /// Someone started or stopped typing.
    Typing {
        /// Who.
        uin: Uin,
        /// State.
        state: TypingState,
    },
    /// Someone asks to add this user to their list.
    AuthorizationRequested {
        /// Who asks.
        uin: Uin,
        /// Their message.
        reason: String,
    },
    /// Someone answered this user's authorization request.
    AuthorizationReplied {
        /// Who answered.
        uin: Uin,
        /// Granted or denied.
        granted: bool,
        /// Their message.
        reason: String,
    },
    /// Someone added this user to their list.
    AddedBy {
        /// Who.
        uin: Uin,
    },
    /// Someone warned this user.
    Warned {
        /// New warning level, in tenths of a percent.
        level: u16,
    },
    /// The server throttles this client; slow down.
    RateLimited,
    /// The connection ended.
    Disconnected {
        /// Why.
        reason: DisconnectReason,
    },
    /// The SDK will try to reconnect after `delay`.
    Reconnecting {
        /// Attempt number, from 1.
        attempt: u32,
        /// Wait before the attempt.
        delay: Duration,
    },
    /// Events were not read in time and the oldest `count` of them were
    /// thrown away: at most [`EVENT_QUEUE_LIMIT`] wait to be read. Reload
    /// whatever state you keep (the roster, for one).
    EventsDropped {
        /// How many events were lost.
        count: u64,
    },
}

/// Why a connection ended.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum DisconnectReason {
    /// [`crate::Client::disconnect`] was called or every handle was dropped.
    Requested,
    /// The same account signed on somewhere else.
    SignedOnElsewhere,
    /// The server closed the connection.
    ServerClosed,
    /// Network failure.
    Network(String),
    /// The password was refused while reconnecting.
    LoginRefused,
    /// Reconnecting failed too many times.
    GaveUp,
}

impl DisconnectReason {
    pub(crate) const fn allows_reconnect(&self) -> bool {
        matches!(self, Self::ServerClosed | Self::Network(_))
    }
}

/// How many unread events are kept. When the queue is full the oldest
/// event is dropped and [`Event::EventsDropped`] reports how many were lost.
pub const EVENT_QUEUE_LIMIT: usize = 10_000;

/// Creates the event queue of one client.
pub(crate) fn queue(limit: usize) -> (EventSender, Events) {
    let shared = Arc::new(Shared {
        state: Mutex::new(State {
            queue: VecDeque::new(),
            dropped: 0,
            senders: 1,
            receiver: true,
        }),
        limit,
        notify: Notify::new(),
        ready: Condvar::new(),
        waker: Mutex::new(None),
    });
    (EventSender(Arc::clone(&shared)), Events(shared))
}

/// Called after an event is queued and when the queue finishes.
type Waker = Arc<dyn Fn() + Send + Sync>;

struct Shared {
    state: Mutex<State>,
    limit: usize,
    /// Wakes [`Events::recv`].
    notify: Notify,
    /// Wakes [`Events::blocking_recv`].
    ready: Condvar,
    /// Set by [`Events::set_waker`].
    waker: Mutex<Option<Waker>>,
}

impl std::fmt::Debug for Shared {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Shared")
            .field("state", &self.state)
            .field("limit", &self.limit)
            .finish_non_exhaustive()
    }
}

#[derive(Debug)]
struct State {
    queue: VecDeque<Event>,
    /// Events dropped since the last [`Event::EventsDropped`] was read.
    dropped: u64,
    senders: usize,
    receiver: bool,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        // the state stays consistent even if a holder panicked
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn wake(&self) {
        self.notify.notify_one();
        self.ready.notify_all();
        let waker = self
            .waker
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        if let Some(waker) = waker {
            waker();
        }
    }
}

impl State {
    /// Takes the next event, if any.
    fn take(&mut self) -> Option<Event> {
        if self.dropped > 0 {
            let count = std::mem::take(&mut self.dropped);
            return Some(Event::EventsDropped { count });
        }
        self.queue.pop_front()
    }

    const fn finished(&self) -> bool {
        self.senders == 0
    }
}

/// Sending side of the event queue; never blocks.
#[derive(Debug)]
pub(crate) struct EventSender(Arc<Shared>);

impl EventSender {
    /// Queues `event`, dropping the oldest one if the queue is full.
    /// Returns `false` if nobody reads events any more.
    pub(crate) fn send(&self, event: Event) -> bool {
        let mut state = self.0.lock();
        if !state.receiver {
            return false;
        }
        if state.queue.len() >= self.0.limit {
            state.queue.pop_front();
            state.dropped += 1;
        }
        state.queue.push_back(event);
        drop(state);
        self.0.wake();
        true
    }
}

impl Clone for EventSender {
    fn clone(&self) -> Self {
        self.0.lock().senders += 1;
        Self(Arc::clone(&self.0))
    }
}

impl Drop for EventSender {
    fn drop(&mut self) {
        let mut state = self.0.lock();
        state.senders -= 1;
        let last = state.senders == 0;
        drop(state);
        if last {
            self.0.wake();
        }
    }
}

/// Stream of [`Event`]s for one client.
///
/// Read it steadily: at most [`EVENT_QUEUE_LIMIT`] events wait, and older
/// ones are dropped (reported by [`Event::EventsDropped`]).
#[derive(Debug)]
pub struct Events(Arc<Shared>);

impl Events {
    /// Waits for the next event. `None` means the client shut down for good.
    pub async fn recv(&mut self) -> Option<Event> {
        loop {
            {
                let mut state = self.0.lock();
                if let Some(event) = state.take() {
                    return Some(event);
                }
                if state.finished() {
                    return None;
                }
            }
            // a wake-up between the check and here leaves a permit, so
            // this does not miss it
            self.0.notify.notified().await;
        }
    }

    /// Waits for the next event, blocking the thread. For a dedicated thread
    /// outside the async runtime.
    pub fn blocking_recv(&mut self) -> Option<Event> {
        let mut state = self.0.lock();
        loop {
            if let Some(event) = state.take() {
                return Some(event);
            }
            if state.finished() {
                return None;
            }
            state = self
                .0
                .ready
                .wait(state)
                .unwrap_or_else(PoisonError::into_inner);
        }
    }

    /// Takes an event if one is waiting.
    pub fn try_recv(&mut self) -> Option<Event> {
        self.0.lock().take()
    }

    /// Calls `waker` after every queued event and when the queue finishes,
    /// on the thread that queued it. Lets one thread watch many clients and
    /// read each with [`Events::try_recv`] only when it has something. The
    /// waker must be quick and must not read events itself.
    pub fn set_waker(&self, waker: impl Fn() + Send + Sync + 'static) {
        *self.0.waker.lock().unwrap_or_else(PoisonError::into_inner) = Some(Arc::new(waker));
    }
}

impl Drop for Events {
    fn drop(&mut self) {
        let mut state = self.0.lock();
        state.receiver = false;
        state.queue = VecDeque::new();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn waker_runs_on_every_event_and_at_the_end() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let (tx, rx) = queue(4);
        let calls = Arc::new(AtomicUsize::new(0));
        let seen = Arc::clone(&calls);
        rx.set_waker(move || {
            seen.fetch_add(1, Ordering::SeqCst);
        });
        assert!(tx.send(Event::Warned { level: 1 }));
        assert!(tx.send(Event::Warned { level: 2 }));
        assert_eq!(calls.load(Ordering::SeqCst), 2);
        drop(tx);
        assert_eq!(calls.load(Ordering::SeqCst), 3);
    }

    #[test]
    fn drops_the_oldest_and_says_so() {
        let (tx, mut rx) = queue(2);
        for level in 1..=5 {
            assert!(tx.send(Event::Warned { level }));
        }
        assert!(matches!(
            rx.try_recv(),
            Some(Event::EventsDropped { count: 3 })
        ));
        assert!(matches!(rx.try_recv(), Some(Event::Warned { level: 4 })));
        assert!(matches!(rx.try_recv(), Some(Event::Warned { level: 5 })));
        assert!(rx.try_recv().is_none());
    }

    #[test]
    fn ends_when_every_sender_is_gone() {
        let (tx, mut rx) = queue(8);
        let tx2 = tx.clone();
        tx.send(Event::RateLimited);
        drop(tx);
        let reader = std::thread::spawn(move || {
            let first = rx.blocking_recv();
            let second = rx.blocking_recv();
            (first.is_some(), second.is_none())
        });
        drop(tx2);
        assert_eq!(reader.join().unwrap(), (true, true));
    }

    #[tokio::test]
    async fn recv_wakes_up() {
        let (tx, mut rx) = queue(8);
        let reader = tokio::spawn(async move { rx.recv().await });
        tokio::task::yield_now().await;
        tx.send(Event::RateLimited);
        assert!(matches!(reader.await.unwrap(), Some(Event::RateLimited)));
    }

    #[test]
    fn stops_queueing_without_a_reader() {
        let (tx, rx) = queue(8);
        drop(rx);
        assert!(!tx.send(Event::RateLimited));
    }
}
