import 'dart:async';
import 'dart:convert';
import 'dart:isolate';
import 'dart:typed_data';

import 'errors.dart';
import 'native.dart';
import 'types.dart';

/// Library-wide settings.
abstract final class JimmOscar {
  /// Path of libjimm_oscar_c. Null searches: `JIMM_OSCAR_LIB`, then the
  /// system loader (the Flutter plugin bundles the library for Android and
  /// iOS). Set it before the first [JimmClient.connect].
  static String? libraryPath;

  /// Version of the native library.
  static Future<String> version() {
    final path = libraryPath;
    return Isolate.run(() => NativeApi.load(path).version());
  }

  /// Clients to present as: maps with `key` and `name`.
  static Future<List<Map<String, Object?>>> clientProfiles() => _static('client_profiles');

  /// Every mood, by id: maps with `id` and `label`.
  static Future<List<Map<String, Object?>>> xStatuses() => _static('x_statuses');

  static Future<List<Map<String, Object?>>> _static(String method) async {
    final path = libraryPath;
    final list = await Isolate.run(() => NativeApi.load(path).call(0, method, const {}));
    return (list as List<Object?>).cast<Map<String, Object?>>();
  }
}

/// A signed-on ICQ account.
///
/// ```dart
/// final client = await JimmClient.connect('127.0.0.1', 5190, 100001, 'secret');
/// await for (final e in client.events()) {
///   if (e.type == EventType.message) await client.sendMessage(e.sender, 'echo: ${e.text}');
/// }
/// ```
///
/// Every call runs on a helper isolate, so the native library's blocking
/// calls never stop the UI; [poll] and [events] use one long-lived isolate
/// per client. The connection lives in a background thread of the native
/// library; after a network failure the client reconnects by itself and
/// reports `disconnected` and `reconnecting` events. Every method throws
/// [OscarException] on failure.
///
/// Close every client. One that is dropped without [close] is signed off
/// when the garbage collector finds it, which may be much later or never.
class JimmClient {
  JimmClient._(this._handle, this.uin, this._path) {
    _finalizer.attach(this, _Native(_handle, _path, _poller), detach: this);
  }

  final int _handle;
  final String? _path;
  final _Poller _poller = _Poller();
  bool _closed = false;

  static final _finalizer = Finalizer<_Native>((n) => n.release());

  /// Own UIN.
  final int uin;

  /// Signs on and completes when the contact list is loaded.
  static Future<JimmClient> connect(String host, int port, int uin, String password,
      [ConnectOptions options = const ConnectOptions()]) async {
    final path = JimmOscar.libraryPath;
    final args = <String, Object?>{
      ...options.toJson(),
      'host': host,
      'port': port,
      'uin': uin,
      'password': password,
    };
    final ok = await Isolate.run(() => NativeApi.load(path).connect(args)) as Map<String, Object?>;
    return JimmClient._(ok['handle'] as int, ok['uin'] as int, path);
  }

  /// Whether [close] was called.
  bool get isClosed => _closed;

  /// Returns the events that arrived, waiting up to [timeout] for the first.
  /// An empty list means nothing happened. Throws [ErrorKind.closed] once
  /// the client has stopped for good.
  Future<List<OscarEvent>> poll({Duration timeout = const Duration(seconds: 1), int maxEvents = 100}) async {
    _ensureOpen();
    final ms = timeout.inMilliseconds.clamp(0, 0x7fffffff);
    final raw = await _poller.poll(_path, _handle, ms, maxEvents) as List<Object?>;
    return [for (final e in raw) OscarEvent(e as Map<String, Object?>)];
  }

  /// Events until the client is closed. Cancel the subscription to stop:
  /// the cancel completes within [pollTimeout], with or without events.
  Stream<OscarEvent> events({Duration pollTimeout = const Duration(milliseconds: 500)}) {
    var cancelled = false;
    Completer<void>? resumed;
    Future<void>? loop;
    late final StreamController<OscarEvent> controller;

    Future<void> run() async {
      try {
        while (!_closed && !cancelled) {
          if (controller.isPaused) {
            await (resumed = Completer<void>()).future;
            continue;
          }
          final List<OscarEvent> batch;
          try {
            batch = await poll(timeout: pollTimeout);
          } on OscarException catch (e) {
            if (e.kind == ErrorKind.closed) break;
            rethrow;
          }
          for (final e in batch) {
            if (cancelled) break;
            controller.add(e);
          }
        }
      } catch (e, st) {
        if (!cancelled) controller.addError(e, st);
      }
      // not awaited: delivering done cancels the subscription, and that
      // waits for this loop to return
      if (!cancelled) unawaited(controller.close());
    }

    void wake() {
      final r = resumed;
      resumed = null;
      if (r != null && !r.isCompleted) r.complete();
    }

    controller = StreamController<OscarEvent>(
      onListen: () => loop = run(),
      onResume: wake,
      onCancel: () {
        cancelled = true;
        wake();
        return loop;
      },
    );
    return controller.stream;
  }

  /// Signs off. Safe to call more than once.
  Future<void> close() async {
    if (_closed) return;
    _closed = true;
    _finalizer.detach(this);
    final handle = _handle, path = _path;
    try {
      await Isolate.run(() => NativeApi.load(path).close(handle));
    } finally {
      _poller.stop();
    }
  }

  /// Calls a native method by name, for methods this class does not wrap.
  /// Method names and result shapes: docs/en/PHP.md.
  Future<Object?> call(String method, [Map<String, Object?> args = const {}]) {
    _ensureOpen();
    final handle = _handle, path = _path;
    return Isolate.run(() => NativeApi.load(path).call(handle, method, args));
  }

  void _ensureOpen() {
    if (_closed) throw OscarException(ErrorKind.closed, 'client is closed');
  }

  // ---- presence and messages ---------------------------------------------

  /// Changes the online status.
  Future<void> setStatus(Status status) => call('set_status', {'status': status.wire});

  /// Sets the status text others see; empty clears it. At most 251 bytes of
  /// UTF-8.
  Future<void> setStatusText(String text) => call('set_status_text', {'text': text});

  /// Sets the mood by id, 0 to 35; null clears it.
  Future<void> setXStatus(int? id) => call('set_x_status', {'id': id});

  /// Sets the text others get when they ask while the user is away, not
  /// available, occupied or in do-not-disturb mode; empty clears it. At most
  /// 1024 bytes of UTF-8.
  Future<void> setAwayMessage(String text) => call('set_away_message', {'text': text});

  /// Sets the x-status title (at most 128 bytes) and description (at most
  /// 1024 bytes) given to clients that ask while an x-status is set.
  Future<void> setXStatusText(String title, String description) =>
      call('set_x_status_text', {'title': title, 'description': description});

  /// Asks for a contact's away message: from the server, then from the
  /// contact's client. Null if there is none or no answer came.
  Future<String?> fetchAwayMessage(int uin) async => (await call('fetch_away_message', {'uin': uin})) as String?;

  /// Asks a contact's client for its x-status text: `title` and
  /// `description`, or null if there is none or no answer came.
  Future<Map<String, Object?>?> fetchXStatusText(int uin) async =>
      (await call('fetch_x_status_text', {'uin': uin})) as Map<String, Object?>?;

  /// The contact list as bytes to keep for the next run; pass them as
  /// [ConnectOptions.rosterCache].
  Future<Uint8List> rosterCache() async => base64Decode((await call('roster_cache'))! as String);

  /// Bytes sent and received since [connect], over every connection and
  /// reconnect, TLS included. Storing and showing them is up to the app; for
  /// one session, subtract the value read at sign-on.
  Future<({int bytesSent, int bytesReceived})> traffic() async {
    final t = (await call('traffic'))! as Map<String, Object?>;
    return (bytesSent: t['bytes_sent']! as int, bytesReceived: t['bytes_received']! as int);
  }

  /// Reports idle time; [Duration.zero] clears it.
  Future<void> setIdle(Duration idle) => call('set_idle', {'seconds': idle.inSeconds});

  /// Sends a text message: up to 8000 bytes as encoded on the wire. On
  /// [ErrorKind.timeout] the message may still have been delivered.
  ///
  /// Returns the message's id: its OSCAR cookie as 16 hex digits. The
  /// recipient sees it as [OscarEvent.id], and `message_acked` carries it
  /// too. Use it to tie your own data to the message (read receipts, edits).
  Future<String> sendMessage(int to, String text) async =>
      (await call('send_message', {'to': to, 'text': text})) as String;

  /// Sends a "typing…" notification.
  Future<void> setTyping(int to, TypingState state) => call('set_typing', {'to': to, 'state': state.wire});

  /// Reports the presence of users who are not contacts, as
  /// [EventType.presenceChanged], until the connection ends: call it again
  /// after a reconnect. The contact list does not change.
  Future<void> watchPresence(List<int> uins) => call('watch_presence', {'uins': uins});

  // ---- contact list ------------------------------------------------------

  /// The contact list: groups, contacts, visible, invisible, ignored,
  /// privacy_mode, own_avatar.
  Future<Map<String, Object?>> roster() async => (await call('roster')) as Map<String, Object?>;

  /// Adds a contact. Returns `added`, or `authorization_requested` when the
  /// user requires authorization and a request was sent.
  Future<String> addContact(int uin, int groupId, {String? alias, String authMessage = ''}) async =>
      (await call('add_contact', {'uin': uin, 'group_id': groupId, 'alias': alias, 'auth_message': authMessage}))
          as String;

  Future<void> removeContact(int uin) => call('remove_contact', {'uin': uin});

  /// Sets an alias; null clears it.
  Future<void> renameContact(int uin, String? alias) => call('rename_contact', {'uin': uin, 'alias': alias});

  Future<void> moveContact(int uin, int groupId) => call('move_contact', {'uin': uin, 'group_id': groupId});

  /// Creates a group and returns its id.
  Future<int> addGroup(String name) async => (await call('add_group', {'name': name})) as int;

  Future<void> renameGroup(int id, String name) => call('rename_group', {'id': id, 'name': name});

  /// Deletes a group. It must be empty.
  Future<void> removeGroup(int id) => call('remove_group', {'id': id});

  // ---- authorization -----------------------------------------------------

  Future<void> requestAuthorization(int uin, [String message = '']) =>
      call('request_authorization', {'uin': uin, 'message': message});

  /// Answers an `authorization_requested` event.
  Future<void> respondAuthorization(int uin, bool grant, [String message = '']) =>
      call('respond_authorization', {'uin': uin, 'grant': grant, 'message': message});

  /// Lets [uin] add this account without asking first.
  Future<void> preAuthorize(int uin) => call('pre_authorize', {'uin': uin});

  /// Removes this account from [uin]'s contact list.
  Future<void> removeSelfFrom(int uin) => call('remove_self_from', {'uin': uin});

  // ---- privacy -----------------------------------------------------------

  Future<void> addToList(PrivacyList list, int uin) => call('add_to_list', {'list': list.wire, 'uin': uin});

  Future<void> removeFromList(PrivacyList list, int uin) => call('remove_from_list', {'list': list.wire, 'uin': uin});

  Future<void> setPrivacyMode(PrivacyMode mode) => call('set_privacy_mode', {'mode': mode.wire});

  /// Whether others must ask before adding this account.
  Future<void> setAuthRequired(bool required, {bool webAware = false}) =>
      call('set_auth_required', {'auth_required': required, 'web_aware': webAware});

  // ---- directory and profile ---------------------------------------------

  Future<List<Map<String, Object?>>> searchByUin(int uin) => _list(call('search_by_uin', {'uin': uin}));

  /// Finds users who published their e-mail.
  Future<List<Map<String, Object?>>> searchByEmail(String email) => _list(call('search_by_email', {'email': email}));

  /// Finds users by name; empty strings are ignored.
  Future<List<Map<String, Object?>>> searchByName(
          {String firstName = '', String lastName = '', String nickname = ''}) =>
      _list(call('search_by_name', {'first_name': firstName, 'last_name': lastName, 'nickname': nickname}));

  /// Finds users matching every set criterion at once, as jimmapp searches.
  /// Empty strings are left out; at least one criterion must be set, or
  /// [everyone] (with no [nickname]: everyone). [onlineOnly] keeps only
  /// users online now and is not a criterion alone.
  Future<List<Map<String, Object?>>> searchWhitePages({
    int? uin,
    String nickname = '',
    String firstName = '',
    String lastName = '',
    String email = '',
    String city = '',
    String keyword = '',
    bool onlineOnly = false,
    bool everyone = false,
  }) =>
      _list(call('search_white_pages', {
        if (uin != null) 'uin': uin,
        'nickname': nickname,
        'first_name': firstName,
        'last_name': lastName,
        'email': email,
        'city': city,
        'keyword': keyword,
        'online_only': onlineOnly,
        'everyone': everyone,
      }));

  /// Every section of a user's profile: basic, more, work, notes.
  Future<Map<String, Object?>> profile(int uin) async => (await call('profile', {'uin': uin})) as Map<String, Object?>;

  /// Replaces the basic section of own profile. Missing fields become empty:
  /// start from `(await profile(uin))['basic']`.
  Future<void> updateBasicInfo(Map<String, Object?> basic) => call('update_basic_info', basic);

  /// Replaces the personal section (age, gender, birthday, homepage).
  Future<void> updateMoreInfo(Map<String, Object?> more) => call('update_more_info', more);

  Future<void> updateWorkInfo(Map<String, Object?> work) => call('update_work_info', work);

  /// Sets "about me".
  Future<void> updateNotes(String notes) => call('update_notes', {'notes': notes});

  /// Changes the password: 6 to 8 ASCII characters. Needs TLS, or
  /// [ConnectOptions.allowPasswordChangeWithoutTls]: the new password is
  /// sent in clear text.
  Future<void> changePassword(String password) => call('change_password', {'password': password});

  /// Uploads and sets the avatar (JPEG, GIF or PNG up to 64 KiB); returns its reference.
  Future<Map<String, Object?>> setAvatar(List<int> image) async =>
      (await call('set_avatar', {'image': base64Encode(image)})) as Map<String, Object?>;

  /// Sends the application's own data to another client: a call signal, a
  /// read receipt, anything the application defines. It goes in a channel 2
  /// message under [capability], 16 bytes of the application's choosing such
  /// as `ascii.encode('JimmVoiceCalls01')`, byte for byte as jimmapp sends
  /// it. The recipient gets an [EventType.custom] event. The SDK gives the
  /// data no meaning and does not split it: up to 8000 bytes.
  ///
  /// Returns the message id once the server accepted it. The server does not
  /// store such messages: an offline recipient gives an error.
  Future<String> sendCustom(int to, List<int> capability, List<int> payload) async {
    if (capability.length != 16) {
      throw ArgumentError.value(capability, 'capability', 'must be 16 bytes');
    }
    final hex = capability.map((b) => (b & 0xff).toRadixString(16).padLeft(2, '0')).join();
    return (await call('send_custom', {'to': to, 'capability': hex, 'payload': base64Encode(payload)}))
        as String;
  }

  /// Removes the avatar: contacts stop seeing it.
  Future<void> clearAvatar() => call('clear_avatar');

  /// Downloads a contact's avatar; take [avatar] from the contact's presence.
  Future<List<int>> fetchAvatar(int uin, Map<String, Object?> avatar) async {
    final b64 = (await call('fetch_avatar', {'uin': uin, 'avatar': avatar})) as String;
    try {
      return base64Decode(b64);
    } on FormatException {
      throw OscarException(ErrorKind.internal, 'invalid image encoding from the native library');
    }
  }

  static Future<List<Map<String, Object?>>> _list(Future<Object?> f) async =>
      [for (final e in (await f) as List<Object?>) e as Map<String, Object?>];
}

/// What the finalizer needs to sign off a dropped client; must not refer to
/// the client.
class _Native {
  _Native(this.handle, this.path, this.poller);

  final int handle;
  final String? path;
  final _Poller poller;

  void release() {
    final handle = this.handle, path = this.path;
    poller.stop();
    Isolate.run(() => NativeApi.load(path).close(handle)).ignore();
  }
}

/// One helper isolate that runs `jimm_poll` for a client, so listening does
/// not start a new isolate every half second. Started on the first poll.
class _Poller {
  Future<SendPort>? _worker;
  RawReceivePort? _replies;
  final _pending = <int, Completer<Object?>>{};
  var _nextId = 0;
  var _stopped = false;

  Future<Object?> poll(String? path, int handle, int timeoutMs, int max) async {
    if (_stopped) throw OscarException(ErrorKind.closed, 'client is closed');
    final worker = await (_worker ??= _start(path));
    final id = _nextId++;
    final done = Completer<Object?>();
    _pending[id] = done;
    _replies!.keepIsolateAlive = true;
    worker.send((id, handle, timeoutMs, max));
    return done.future;
  }

  Future<SendPort> _start(String? path) {
    final started = Completer<SendPort>();
    final replies = RawReceivePort();
    _replies = replies;
    replies.handler = (Object? message) {
      if (message is SendPort) {
        started.complete(message);
        return;
      }
      if (message == null) {
        // the helper isolate stopped; every poll sent before was answered
        _failPending();
        replies.close();
        return;
      }
      final (id, ok, value) = message as (int, bool, Object?);
      final done = _pending.remove(id);
      if (_pending.isEmpty) replies.keepIsolateAlive = false;
      if (done == null) return;
      if (ok) {
        done.complete(value);
      } else {
        done.completeError(value!);
      }
    };
    Isolate.spawn(_pollerMain, (replies.sendPort, path), errorsAreFatal: false).then((_) {}, onError: (Object e) {
      replies.close(); // an open port would keep the program running
      if (!started.isCompleted) started.completeError(e);
    });
    return started.future;
  }

  /// Ends the helper isolate once the polls in flight finish.
  void stop() {
    if (_stopped) return;
    _stopped = true;
    final worker = _worker;
    if (worker == null) return;
    worker.then((port) => port.send(null), onError: (_) {
      _failPending();
      _replies?.close();
    });
  }

  void _failPending() {
    for (final done in _pending.values) {
      done.completeError(OscarException(ErrorKind.closed, 'client is closed'));
    }
    _pending.clear();
  }
}

void _pollerMain((SendPort, String?) start) {
  final (replies, path) = start;
  final requests = RawReceivePort();
  requests.handler = (Object? message) {
    if (message == null) {
      requests.close();
      replies.send(null);
      return;
    }
    final (id, handle, timeoutMs, max) = message as (int, int, int, int);
    try {
      replies.send((id, true, NativeApi.load(path).poll(handle, timeoutMs, max)));
    } on Object catch (e) {
      replies.send((id, false, e));
    }
  };
  replies.send(requests.sendPort);
}
