//! End-to-end tests against a real open-oscar-server.
//!
//! They are skipped unless `OSCAR_TEST_HOST` is set. Start a disposable server
//! with test accounts first:
//!
//! ```sh
//! scripts/test-server.sh start
//! OSCAR_TEST_HOST=127.0.0.1 OSCAR_TEST_PORT=15190 \
//!     cargo test -p oscar-client --test live
//! scripts/test-server.sh stop
//! ```

use std::time::Duration;

use oscar_client::{
    AddContactOutcome, BasicInfo, Client, Config, Credentials, Error, Event, Events, ListKind,
    LoginFailureCode, MAX_AWAY_MESSAGE_BYTES, MAX_CUSTOM_BYTES, MAX_STATUS_TEXT_BYTES,
    MAX_X_STATUS_TITLE_BYTES, MessageKind, MoreInfo, Presence, PrivacyMode, ReconnectPolicy,
    Roster, SearchQuery, Status, StatusRequest, TypingState, Uin, WhitePagesQuery, WorkInfo,
    XStatus,
};

const WAIT: Duration = Duration::from_secs(10);

/// A 1x1 transparent GIF.
const TINY_GIF: &[u8] = &[
    0x47, 0x49, 0x46, 0x38, 0x39, 0x61, 0x01, 0x00, 0x01, 0x00, 0x80, 0x00, 0x00, 0x00, 0x00, 0x00,
    0xFF, 0xFF, 0xFF, 0x21, 0xF9, 0x04, 0x01, 0x00, 0x00, 0x00, 0x00, 0x2C, 0x00, 0x00, 0x00, 0x00,
    0x01, 0x00, 0x01, 0x00, 0x00, 0x02, 0x02, 0x44, 0x01, 0x00, 0x3B,
];

fn server() -> Option<(String, u16)> {
    let host = std::env::var("OSCAR_TEST_HOST").ok()?;
    let port = std::env::var("OSCAR_TEST_PORT")
        .ok()
        .and_then(|p| p.parse().ok())
        .unwrap_or(5190);
    Some((host, port))
}

fn uin(n: u32) -> Uin {
    Uin::new(n).unwrap()
}

fn config((host, port): &(String, u16)) -> Config {
    Config::new(host.clone(), *port)
        .with_request_timeout(WAIT)
        .with_reconnect(ReconnectPolicy::disabled())
}

async fn login(server: &(String, u16), n: u32, password: &str) -> (Client, Events) {
    Client::connect(config(server), Credentials::new(uin(n), password))
        .await
        .unwrap_or_else(|e| panic!("login {n}: {e}"))
}

/// Waits for the first event `pick` accepts, skipping the others.
async fn wait_for<T>(
    events: &mut Events,
    what: &str,
    mut pick: impl FnMut(Event) -> Option<T>,
) -> T {
    let deadline = tokio::time::Instant::now() + WAIT;
    loop {
        let event = tokio::time::timeout_at(deadline, events.recv())
            .await
            .unwrap_or_else(|_| panic!("timed out waiting for {what}"))
            .unwrap_or_else(|| panic!("event stream closed while waiting for {what}"));
        if let Some(found) = pick(event) {
            return found;
        }
    }
}

/// The tests share accounts, and a second sign-on kicks the first session
/// off, so they must not run at the same time. Each test holds this lock.
static SERIAL: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// Returns the server address and the lock guard, or skips the test.
macro_rules! skip_without_server {
    () => {
        match server() {
            Some(s) => (s, SERIAL.lock().await),
            None => {
                eprintln!("OSCAR_TEST_HOST not set; skipping");
                return;
            }
        }
    };
}

#[tokio::test]
async fn wrong_password_is_refused() {
    let (server, _serial) = skip_without_server!();
    let result = Client::connect(config(&server), Credentials::new(uin(100_001), "wrong!!")).await;
    assert!(
        matches!(
            result,
            Err(Error::LoginRefused(
                LoginFailureCode::InvalidCredentials | LoginFailureCode::InvalidPassword
            ))
        ),
        "{result:?}"
    );
}

#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn full_scenario() {
    let (server, _serial) = skip_without_server!();
    let (alice_uin, bob_uin, carol_uin) = (uin(100_001), uin(100_002), uin(100_003));

    let (alice, mut alice_events) = login(&server, 100_001, "pw100001").await;
    let (bob, mut bob_events) = login(&server, 100_002, "pw100002").await;

    // -- contact list --------------------------------------------------------
    let friends = alice.add_group("Friends").await.expect("add group");
    let roster = alice.roster().await.unwrap();
    assert!(roster.group(friends).is_some(), "group is in the roster");

    let outcome = alice
        .add_contact(bob_uin, friends, Some("Bob"), "hi, it's Alice")
        .await
        .expect("add contact");
    if outcome == AddContactOutcome::AuthorizationRequested {
        let (from, reason) = wait_for(&mut bob_events, "auth request", |e| match e {
            Event::AuthorizationRequested { uin, reason } => Some((uin, reason)),
            _ => None,
        })
        .await;
        assert_eq!(from, alice_uin);
        assert_eq!(reason, "hi, it's Alice");
        bob.respond_authorization(alice_uin, true, "sure")
            .await
            .unwrap();
        let granted = wait_for(&mut alice_events, "auth reply", |e| match e {
            Event::AuthorizationReplied { uin, granted, .. } if uin == bob_uin => Some(granted),
            _ => None,
        })
        .await;
        assert!(granted);
    }
    let contact = alice
        .roster()
        .await
        .unwrap()
        .contact(bob_uin)
        .expect("bob in roster");
    assert_eq!(contact.alias.as_deref(), Some("Bob"));
    assert_eq!(contact.group_id, friends);

    // -- messages ------------------------------------------------------------
    // sign-on alone moved bytes both ways
    let (alice_before, bob_before) = (alice.traffic(), bob.traffic());
    assert!(alice_before.bytes_sent > 0 && alice_before.bytes_received > 0);
    let sent_id = alice
        .send_message(bob_uin, "Привет, Bob 👋")
        .await
        .expect("send");
    let message = wait_for(&mut bob_events, "message", |e| match e {
        Event::MessageReceived(m) if m.from == alice_uin => Some(m),
        _ => None,
    })
    .await;
    assert_eq!(message.text, "Привет, Bob 👋");
    assert_eq!(message.kind, MessageKind::Text);
    assert!(!message.offline);
    // both sides know the message by the same id
    assert_eq!(message.id, Some(sent_id));
    let acked = wait_for(&mut alice_events, "ack", |e| match e {
        Event::MessageAcked { to, id } if to == bob_uin => Some(id),
        _ => None,
    })
    .await;
    assert_eq!(acked, sent_id);
    // the message counts on both sides: at least its text went each way
    let text_len = "Привет, Bob 👋".len() as u64;
    assert!(alice.traffic().bytes_sent >= alice_before.bytes_sent + text_len);
    assert!(bob.traffic().bytes_received >= bob_before.bytes_received + text_len);

    // -- the application's own data -------------------------------------------
    let signal = br#"{"type":"offer","sdp":"v=0"}"#.to_vec();
    let custom_id = alice
        .send_custom(bob_uin, *b"JimmVoiceCalls01", signal.clone())
        .await
        .expect("send custom");
    let (capability, payload, id) = wait_for(&mut bob_events, "custom", |e| match e {
        Event::CustomReceived {
            from,
            capability,
            payload,
            id,
        } if from == alice_uin => Some((capability, payload, id)),
        _ => None,
    })
    .await;
    assert_eq!(&capability, b"JimmVoiceCalls01");
    assert_eq!(payload, signal);
    assert_eq!(id, custom_id);
    // the largest payload gets through the server whole
    let big = vec![0xA5; MAX_CUSTOM_BYTES];
    bob.send_custom(alice_uin, *b"JimmReadReceipt1", big.clone())
        .await
        .expect("send largest custom");
    let received = wait_for(&mut alice_events, "big custom", |e| match e {
        Event::CustomReceived { from, payload, .. } if from == bob_uin => Some(payload),
        _ => None,
    })
    .await;
    assert_eq!(received, big);
    assert!(matches!(
        alice
            .send_custom(bob_uin, *b"x123456789abcdef", vec![0; MAX_CUSTOM_BYTES + 1])
            .await,
        Err(Error::InvalidArgument(_))
    ));
    // the SDK's own relay capability is not for applications
    let relay_cap = [
        0x09, 0x46, 0x13, 0x49, 0x4C, 0x7F, 0x11, 0xD1, 0x82, 0x22, 0x44, 0x45, 0x53, 0x54, 0x00,
        0x00,
    ];
    assert!(matches!(
        alice.send_custom(bob_uin, relay_cap, vec![1]).await,
        Err(Error::InvalidArgument(_))
    ));
    // nobody signed on as 999999: the server refuses, nothing is stored
    assert!(matches!(
        alice
            .send_custom(uin(999_999), *b"JimmVoiceCalls01", vec![1])
            .await,
        Err(Error::Server { .. })
    ));

    bob.send_message(alice_uin, "plain ascii").await.unwrap();
    let reply = wait_for(&mut alice_events, "reply", |e| match e {
        Event::MessageReceived(m) if m.from == bob_uin => Some(m.text),
        _ => None,
    })
    .await;
    assert_eq!(reply, "plain ascii");

    bob.set_typing(alice_uin, TypingState::Typing)
        .await
        .unwrap();
    let typing = wait_for(&mut alice_events, "typing", |e| match e {
        Event::Typing { uin, state } if uin == bob_uin => Some(state),
        _ => None,
    })
    .await;
    assert_eq!(typing, TypingState::Typing);

    // -- presence ------------------------------------------------------------
    bob.set_status(Status::Away).await.unwrap();
    wait_for(&mut alice_events, "bob away", |e| match e {
        Event::PresenceChanged { uin, presence }
            if uin == bob_uin && presence.status() == Some(Status::Away) =>
        {
            Some(())
        }
        _ => None,
    })
    .await;
    assert_eq!(
        alice
            .roster()
            .await
            .unwrap()
            .contact(bob_uin)
            .unwrap()
            .presence
            .status(),
        Some(Status::Away)
    );
    // the ICQ 6 / QIP statuses pass through the server unchanged
    bob.set_status(Status::AtWork).await.unwrap();
    wait_for(&mut alice_events, "bob at work", |e| match e {
        Event::PresenceChanged { uin, presence }
            if uin == bob_uin && presence.status() == Some(Status::AtWork) =>
        {
            Some(())
        }
        _ => None,
    })
    .await;
    bob.set_status(Status::Away).await.unwrap();

    // -- organize ------------------------------------------------------------
    alice
        .rename_contact(bob_uin, Some("Bobby"))
        .await
        .expect("rename");
    let work = alice.add_group("Work").await.unwrap();
    alice.move_contact(bob_uin, work).await.expect("move");
    let roster = alice.roster().await.unwrap();
    let bob_contact = roster.contact(bob_uin).unwrap();
    assert_eq!(bob_contact.group_id, work);
    assert_eq!(bob_contact.alias.as_deref(), Some("Bobby"));
    alice.rename_group(work, "Colleagues").await.unwrap();
    alice
        .remove_group(friends)
        .await
        .expect("remove empty group");
    let roster = alice.roster().await.unwrap();
    assert!(roster.group(friends).is_none());
    assert_eq!(roster.group(work).unwrap().name, "Colleagues");
    assert!(matches!(
        alice.remove_group(work).await,
        Err(Error::InvalidArgument(_))
    ));

    // -- privacy -------------------------------------------------------------
    alice.ignore(carol_uin).await.expect("ignore");
    assert_eq!(
        alice.roster().await.unwrap().list(ListKind::Ignore),
        [carol_uin]
    );
    alice.unignore(carol_uin).await.unwrap();
    assert_eq!(
        alice.roster().await.unwrap().list(ListKind::Ignore),
        Vec::<Uin>::new()
    );
    alice.add_to_list(ListKind::Visible, bob_uin).await.unwrap();
    alice
        .set_privacy_mode(PrivacyMode::AllowVisibleList)
        .await
        .unwrap();
    assert_eq!(
        alice.roster().await.unwrap().privacy_mode(),
        PrivacyMode::AllowVisibleList
    );
    alice.set_privacy_mode(PrivacyMode::AllowAll).await.unwrap();
    alice
        .remove_from_list(ListKind::Visible, bob_uin)
        .await
        .unwrap();

    // -- directory and profile -----------------------------------------------
    alice
        .update_basic_info(BasicInfo {
            nickname: "Алиса".into(),
            first_name: "Alice".into(),
            email: "alice@example.com".into(),
            ..BasicInfo::default()
        })
        .await
        .expect("update basic info");
    alice.update_notes("Люблю ICQ").await.expect("update notes");

    let profile = bob.full_profile(alice_uin).await.expect("full profile");
    assert_eq!(profile.basic.nickname, "Алиса");
    assert_eq!(profile.basic.first_name, "Alice");
    assert_eq!(profile.notes, "Люблю ICQ");

    let short = bob.short_info(alice_uin).await.expect("short info");
    assert_eq!(short.nickname, "Алиса");

    let hits = bob
        .search(SearchQuery::Uin(alice_uin))
        .await
        .expect("search by uin");
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].uin, alice_uin.get());
    assert_eq!(hits[0].nickname, "Алиса");

    let none = bob
        .search(SearchQuery::Uin(uin(999_999)))
        .await
        .expect("empty search");
    assert_eq!(none, Vec::new());

    alice
        .set_auth_required(true, false)
        .await
        .expect("permissions");

    // -- avatar --------------------------------------------------------------
    let avatar = alice
        .set_avatar(TINY_GIF.to_vec())
        .await
        .expect("set avatar");
    assert_eq!(
        alice.roster().await.unwrap().own_avatar(),
        Some(avatar.clone())
    );
    let image = bob
        .fetch_avatar(alice_uin, &avatar)
        .await
        .expect("fetch avatar");
    assert_ne!(image, Vec::<u8>::new());
    alice.clear_avatar().await.expect("clear avatar");
    assert!(
        alice
            .roster()
            .await
            .unwrap()
            .own_avatar()
            .is_some_and(|id| id.is_cleared())
    );

    // -- offline messages ----------------------------------------------------
    bob.disconnect().await.unwrap();
    wait_for(&mut alice_events, "bob offline", |e| match e {
        Event::PresenceChanged { uin, presence } if uin == bob_uin && !presence.is_online() => {
            Some(())
        }
        _ => None,
    })
    .await;
    alice
        .send_message(bob_uin, "пока тебя не было")
        .await
        .expect("offline send");

    let (bob, mut bob_events) = login(&server, 100_002, "pw100002").await;
    let offline = wait_for(&mut bob_events, "offline message", |e| match e {
        Event::MessageReceived(m) if m.offline && m.from == alice_uin => Some(m),
        _ => None,
    })
    .await;
    assert_eq!(offline.text, "пока тебя не было");
    assert!(offline.sent_at.is_some());

    // -- oversized requests fail alone ---------------------------------------
    let long = "я".repeat(5000);
    assert!(matches!(
        alice.send_message(bob_uin, long).await,
        Err(Error::InvalidArgument(_))
    ));
    // larger than one FLAP frame: refused before sending, session goes on
    assert!(matches!(
        alice.set_avatar(vec![0x47; 65_530]).await,
        Err(Error::InvalidArgument(_))
    ));
    alice
        .send_message(bob_uin, "still here")
        .await
        .expect("session survives an oversized request");

    // -- a second login replaces the first -----------------------------------
    let (alice2, _alice2_events) = login(&server, 100_001, "pw100001").await;
    let reason = wait_for(&mut alice_events, "kick", |e| match e {
        Event::Disconnected { reason } => Some(reason),
        _ => None,
    })
    .await;
    assert_eq!(reason, oscar_client::DisconnectReason::SignedOnElsewhere);
    let alice = alice2;

    // -- cleanup -------------------------------------------------------------
    alice.remove_contact(bob_uin).await.expect("remove contact");
    assert!(alice.roster().await.unwrap().contact(bob_uin).is_none());
    alice.disconnect().await.unwrap();
    bob.disconnect().await.unwrap();
    let _ = carol_uin;
}

#[tokio::test]
async fn change_password() {
    let (server, _serial) = skip_without_server!();
    let (carol, _events) = login(&server, 100_003, "pw100003").await;
    // the test server has no TLS
    assert!(matches!(
        carol.change_password("newpw03").await,
        Err(Error::InvalidArgument(_))
    ));
    carol.disconnect().await.unwrap();

    let login_plain = |password: &'static str| {
        Client::connect(
            config(&server).with_password_change_without_tls(true),
            Credentials::new(uin(100_003), password),
        )
    };
    let (carol, _events) = login_plain("pw100003").await.expect("login");
    assert!(matches!(
        carol.change_password("пароль1").await,
        Err(Error::InvalidArgument(_))
    ));
    carol
        .change_password("newpw03")
        .await
        .expect("change password");
    carol.disconnect().await.unwrap();

    let (carol, _events) = login_plain("newpw03").await.expect("login");
    carol
        .change_password("pw100003")
        .await
        .expect("restore password");
    carol.disconnect().await.unwrap();
}

/// A cached contact list is used when the server says the list did not
/// change, and ignored when it did.
///
/// It signs on 4 times; with the other tests that is more than the 10
/// sign-ons a minute the server allows, so `scripts/check.sh` runs it on a
/// server of its own.
#[tokio::test]
async fn roster_cache() {
    let (server, _serial) = skip_without_server!();
    let login_cached = |cache: &[u8]| {
        Client::connect(
            config(&server).with_roster_cache(cache),
            Credentials::new(uin(100_003), "pw100003"),
        )
    };
    let (carol, _events) = login(&server, 100_003, "pw100003").await;
    let group = carol.add_group("Кэш").await.expect("add group");
    carol.disconnect().await.unwrap();

    // a fresh sign-on gives the time of the last change
    let (carol, mut events) = login(&server, 100_003, "pw100003").await;
    let fresh: Roster = loaded_roster(&mut events).await;
    assert_ne!(fresh.last_update(), 0);
    carol.disconnect().await.unwrap();

    // a cache whose group was renamed locally: if sign-on shows the local
    // name, the list was not downloaded again
    let cache = fresh.to_cache();
    let tampered = replace(&cache, "Кэш".as_bytes(), "Хэш".as_bytes());
    let (carol, mut events) = login_cached(&tampered).await.expect("login");
    let used = loaded_roster(&mut events).await;
    assert!(used.groups().iter().any(|g| g.name == "Хэш"), "{used:?}");

    // after a change on the server the cache is ignored
    carol.remove_group(group).await.expect("remove group");
    carol.disconnect().await.unwrap();
    let (carol, mut events) = login_cached(&cache).await.expect("login");
    let fetched = loaded_roster(&mut events).await;
    assert!(
        !fetched.groups().iter().any(|g| g.name.ends_with("эш")),
        "{fetched:?}"
    );
    carol.disconnect().await.unwrap();
}

async fn loaded_roster(events: &mut Events) -> Roster {
    wait_for(events, "roster", |e| match e {
        Event::RosterLoaded(r) => Some(r),
        _ => None,
    })
    .await
}

fn replace(haystack: &[u8], from: &[u8], to: &[u8]) -> Vec<u8> {
    let at = haystack
        .windows(from.len())
        .position(|w| w == from)
        .expect("text in cache");
    [&haystack[..at], to, &haystack[at + from.len()..]].concat()
}

/// Cases `full_scenario` leaves out: the other searches, the remaining profile
/// sections, idle, invisibility and the smaller authorization calls. Runs as
/// carol (100003) so it does not disturb alice's contact list.
#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn extra_cases() {
    let (server, _serial) = skip_without_server!();
    let (bob_uin, carol_uin) = (uin(100_002), uin(100_003));
    let (carol, mut carol_events) = login(&server, 100_003, "pw100003").await;
    let (bob, mut bob_events) = login(&server, 100_002, "pw100002").await;

    // -- profile sections ----------------------------------------------------
    carol
        .update_basic_info(BasicInfo {
            nickname: "Кэрол".into(),
            first_name: "Carol".into(),
            last_name: "Lewis".into(),
            email: "carol@example.com".into(),
            // the server finds by e-mail only users who publish it
            publish_email: true,
            city: "Київ".into(),
            ..BasicInfo::default()
        })
        .await
        .expect("basic info");
    carol
        .update_more_info(MoreInfo {
            age: 30,
            gender: 1,
            homepage: "https://jimm.online".into(),
            birth_date: (1995, 6, 15),
            ..MoreInfo::default()
        })
        .await
        .expect("more info");
    carol
        .update_work_info(WorkInfo {
            company: "Jimm".into(),
            position: "Разработчик".into(),
            city: "Lviv".into(),
            ..WorkInfo::default()
        })
        .await
        .expect("work info");

    let profile = bob.full_profile(carol_uin).await.expect("full profile");
    assert_eq!(profile.basic.last_name, "Lewis");
    assert_eq!(profile.basic.city, "Київ");
    assert_eq!(profile.more.gender, 1);
    assert_eq!(profile.more.homepage, "https://jimm.online");
    assert_eq!(profile.more.birth_date, (1995, 6, 15));
    assert_eq!(profile.work.company, "Jimm");
    assert_eq!(profile.work.position, "Разработчик");

    // -- searches ------------------------------------------------------------
    let by_email = bob
        .search(SearchQuery::Email("carol@example.com".into()))
        .await
        .expect("search by email");
    assert!(
        by_email.iter().any(|h| h.uin == carol_uin.get()),
        "{by_email:?}"
    );

    let by_name = bob
        .search(SearchQuery::Name {
            first_name: "Carol".into(),
            last_name: String::new(),
            nickname: String::new(),
        })
        .await
        .expect("search by name");
    assert!(
        by_name.iter().any(|h| h.uin == carol_uin.get()),
        "{by_name:?}"
    );

    let nobody = bob
        .search(SearchQuery::Email("nobody@example.com".into()))
        .await
        .expect("empty search");
    assert_eq!(nobody, Vec::new());

    // White Pages, as jimmapp searches: several fields at once
    let white_pages = |query: WhitePagesQuery| bob.search(SearchQuery::WhitePages(query));
    let in_kyiv = white_pages(WhitePagesQuery {
        first_name: "carol".into(),
        city: "Київ".into(),
        online_only: true,
        ..WhitePagesQuery::default()
    })
    .await
    .expect("search by name and city");
    let hit = in_kyiv
        .iter()
        .find(|h| h.uin == carol_uin.get())
        .unwrap_or_else(|| panic!("{in_kyiv:?}"));
    assert!(hit.online, "{hit:?}");
    // the server counts the age from the birth date
    assert_eq!(hit.gender, 1);
    assert!(hit.age >= 30, "{hit:?}");
    let elsewhere = white_pages(WhitePagesQuery {
        first_name: "carol".into(),
        city: "Odesa".into(),
        ..WhitePagesQuery::default()
    })
    .await
    .expect("search, another city");
    assert!(elsewhere.iter().all(|h| h.uin != carol_uin.get()));
    let everyone = white_pages(WhitePagesQuery {
        everyone: true,
        ..WhitePagesQuery::default()
    })
    .await
    .expect("everyone");
    assert!(
        everyone.iter().any(|h| h.uin == carol_uin.get()),
        "{everyone:?}"
    );
    let by_keyword = white_pages(WhitePagesQuery {
        uin: Some(carol_uin.get()),
        keyword: "no-such-interest".into(),
        ..WhitePagesQuery::default()
    })
    .await
    .expect("search by keyword");
    assert_eq!(by_keyword, Vec::new());
    assert!(matches!(
        white_pages(WhitePagesQuery {
            online_only: true,
            ..WhitePagesQuery::default()
        })
        .await,
        Err(Error::InvalidArgument(_))
    ));

    // -- authorization -------------------------------------------------------
    bob.pre_authorize(carol_uin).await.expect("pre-authorize");
    let group = carol.add_group("Work").await.expect("add group");
    let outcome = carol
        .add_contact(bob_uin, group, None, "это Кэрол")
        .await
        .expect("add contact");
    if outcome == AddContactOutcome::AuthorizationRequested {
        let reason = wait_for(&mut bob_events, "auth request", |e| match e {
            Event::AuthorizationRequested { uin, reason } if uin == carol_uin => Some(reason),
            _ => None,
        })
        .await;
        assert_eq!(reason, "это Кэрол");
        bob.respond_authorization(carol_uin, true, "ok")
            .await
            .expect("grant");
        wait_for(&mut carol_events, "auth reply", |e| match e {
            Event::AuthorizationReplied {
                uin, granted: true, ..
            } if uin == bob_uin => Some(()),
            _ => None,
        })
        .await;
    }

    // -- idle and invisibility -----------------------------------------------
    bob.set_idle(Duration::from_secs(600)).await.expect("idle");
    wait_for(&mut carol_events, "bob idle", |e| match e {
        Event::PresenceChanged {
            uin,
            presence: Presence::Online(info),
        } if uin == bob_uin && info.idle.is_some() => Some(()),
        _ => None,
    })
    .await;
    bob.set_idle(Duration::ZERO).await.expect("not idle");

    // -- status text, mood and client -----------------------------------------
    bob.set_status_text("на море 🌊")
        .await
        .expect("status text");
    wait_for(&mut carol_events, "bob's status text", |e| match e {
        Event::PresenceChanged {
            uin,
            presence: Presence::Online(info),
        } if uin == bob_uin && info.status_text.as_deref() == Some("на море 🌊") => {
            Some(())
        }
        _ => None,
    })
    .await;
    let music = XStatus::new(10).unwrap();
    bob.set_x_status(Some(music)).await.expect("x-status");
    let info = wait_for(&mut carol_events, "bob's mood", |e| match e {
        Event::PresenceChanged {
            uin,
            presence: Presence::Online(info),
        } if uin == bob_uin && info.x_status == Some(music) => Some(info),
        _ => None,
    })
    .await;
    // the SDK presents itself as Jimm unless told otherwise
    assert_eq!(info.client.map(|c| c.name).as_deref(), Some("Jimm"));
    assert!(matches!(
        bob.set_status_text("x".repeat(MAX_STATUS_TEXT_BYTES + 1))
            .await,
        Err(Error::InvalidArgument(_))
    ));
    // x-status title and description: asked from bob's client, answered by it
    bob.set_x_status_text("Слушаю", "Кино — «Группа крови» & <рок>")
        .await
        .expect("x-status text");
    let text = carol
        .fetch_x_status_text(bob_uin)
        .await
        .expect("fetch x-status text")
        .expect("bob answers");
    assert_eq!(text.title, "Слушаю");
    assert_eq!(text.description, "Кино — «Группа крови» & <рок>");
    wait_for(&mut bob_events, "carol read the x-status", |e| match e {
        Event::StatusRequested {
            uin,
            what: StatusRequest::XStatus,
        } if uin == carol_uin => Some(()),
        _ => None,
    })
    .await;
    assert!(matches!(
        bob.set_x_status_text("x".repeat(MAX_X_STATUS_TITLE_BYTES + 1), "")
            .await,
        Err(Error::InvalidArgument(_))
    ));

    // away message: kept by the server only while bob is away
    bob.set_away_message("ушёл за хлебом 🍞")
        .await
        .expect("away message");
    assert_eq!(
        carol.fetch_away_message(bob_uin).await.expect("fetch"),
        None
    );
    bob.set_status(Status::Away).await.expect("away");
    wait_for(&mut carol_events, "bob away", |e| match e {
        Event::PresenceChanged {
            uin,
            presence: Presence::Online(info),
        } if uin == bob_uin && info.status == Status::Away => Some(()),
        _ => None,
    })
    .await;
    assert_eq!(
        carol.fetch_away_message(bob_uin).await.expect("fetch"),
        Some("ушёл за хлебом 🍞".to_owned())
    );
    bob.set_status(Status::Online).await.expect("online");
    wait_for(&mut carol_events, "bob back online", |e| match e {
        Event::PresenceChanged {
            uin,
            presence: Presence::Online(info),
        } if uin == bob_uin && info.status == Status::Online => Some(()),
        _ => None,
    })
    .await;
    assert_eq!(
        carol.fetch_away_message(bob_uin).await.expect("fetch"),
        None
    );
    assert!(matches!(
        bob.set_away_message("x".repeat(MAX_AWAY_MESSAGE_BYTES + 1))
            .await,
        Err(Error::InvalidArgument(_))
    ));

    bob.set_x_status(None).await.expect("clear x-status");
    bob.set_status_text("").await.expect("clear status text");
    wait_for(&mut carol_events, "bob's status cleared", |e| match e {
        Event::PresenceChanged {
            uin,
            presence: Presence::Online(info),
        } if uin == bob_uin && info.status_text.is_none() && info.x_status.is_none() => Some(()),
        _ => None,
    })
    .await;

    bob.set_status(Status::Invisible).await.expect("invisible");
    wait_for(&mut carol_events, "bob hidden", |e| match e {
        Event::PresenceChanged {
            uin,
            presence: Presence::Offline,
        } if uin == bob_uin => Some(()),
        _ => None,
    })
    .await;
    bob.set_status(Status::Online).await.expect("online");
    wait_for(&mut carol_events, "bob back", |e| match e {
        Event::PresenceChanged {
            uin,
            presence: Presence::Online(_),
        } if uin == bob_uin => Some(()),
        _ => None,
    })
    .await;

    // -- presence without a contact ------------------------------------------
    assert!(bob.roster().await.unwrap().contact(carol_uin).is_none());
    // new accounts require authorization, which hides their presence; the
    // search waits until the server got the grant
    carol.pre_authorize(bob_uin).await.expect("pre-authorize");
    carol
        .search(SearchQuery::Uin(bob_uin))
        .await
        .expect("search");
    bob.watch_presence(&[carol_uin]).await.expect("watch");
    wait_for(
        &mut bob_events,
        "carol, who is not a contact",
        |e| match e {
            Event::PresenceChanged {
                uin,
                presence: Presence::Online(_),
            } if uin == carol_uin => Some(()),
            _ => None,
        },
    )
    .await;
    assert!(bob.roster().await.unwrap().contact(carol_uin).is_none());

    // -- invisible list ------------------------------------------------------
    carol
        .add_to_list(ListKind::Invisible, bob_uin)
        .await
        .expect("invisible list");
    assert_eq!(
        carol.roster().await.unwrap().list(ListKind::Invisible),
        vec![bob_uin]
    );
    assert!(matches!(
        carol.add_to_list(ListKind::Invisible, bob_uin).await,
        Err(Error::AlreadyExists(_))
    ));
    carol
        .remove_from_list(ListKind::Invisible, bob_uin)
        .await
        .expect("leave invisible list");
    assert_eq!(
        carol.roster().await.unwrap().list(ListKind::Invisible),
        Vec::<Uin>::new()
    );

    // -- errors --------------------------------------------------------------
    assert!(matches!(
        carol.remove_contact(uin(424_242)).await,
        Err(Error::NotFound(_))
    ));
    assert!(matches!(
        carol.add_group("Work").await,
        Err(Error::AlreadyExists(_))
    ));
    assert!(matches!(
        carol.remove_group(group).await,
        Err(Error::InvalidArgument(_))
    ));

    // -- cleanup -------------------------------------------------------------
    bob.remove_self_from(carol_uin).await.expect("remove self");
    carol.remove_contact(bob_uin).await.ok();
    carol.remove_group(group).await.expect("remove group");
    // invisible is offline to others; leaving after that is still reported
    carol.set_status(Status::Invisible).await.expect("hide");
    for what in ["carol hides", "carol leaves"] {
        wait_for(&mut bob_events, what, |e| match e {
            Event::PresenceChanged {
                uin,
                presence: Presence::Offline,
            } if uin == carol_uin => Some(()),
            _ => None,
        })
        .await;
        if what == "carol hides" {
            carol.disconnect().await.unwrap();
        }
    }
    bob.disconnect().await.unwrap();
}
