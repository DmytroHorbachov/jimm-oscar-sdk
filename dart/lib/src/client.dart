import 'dart:convert';
import 'dart:isolate';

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
/// calls never stop the UI. The connection lives in a background thread of
/// the native library; after a network failure the client reconnects by
/// itself and reports `disconnected` and `reconnecting` events. Every method
/// throws [OscarException] on failure.
class JimmClient {
  JimmClient._(this._handle, this.uin, this._path);

  final int _handle;
  final String? _path;
  bool _closed = false;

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
    final handle = _handle, path = _path;
    final ms = timeout.inMilliseconds.clamp(0, 0x7fffffff);
    final raw = await Isolate.run(() => NativeApi.load(path).poll(handle, ms, maxEvents)) as List<Object?>;
    return [for (final e in raw) OscarEvent(e as Map<String, Object?>)];
  }

  /// Events until the client is closed. Cancel the subscription to stop.
  Stream<OscarEvent> events({Duration pollTimeout = const Duration(milliseconds: 500)}) async* {
    while (!_closed) {
      final List<OscarEvent> batch;
      try {
        batch = await poll(timeout: pollTimeout);
      } on OscarException catch (e) {
        if (e.kind == ErrorKind.closed) return;
        rethrow;
      }
      for (final e in batch) {
        yield e;
      }
    }
  }

  /// Signs off. Safe to call more than once.
  Future<void> close() async {
    if (_closed) return;
    _closed = true;
    final handle = _handle, path = _path;
    await Isolate.run(() => NativeApi.load(path).close(handle));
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

  /// Reports idle time; [Duration.zero] clears it.
  Future<void> setIdle(Duration idle) => call('set_idle', {'seconds': idle.inSeconds});

  /// Sends a text message: up to 8000 bytes as encoded on the wire. On
  /// [ErrorKind.timeout] the message may still have been delivered.
  Future<void> sendMessage(int to, String text) => call('send_message', {'to': to, 'text': text});

  /// Sends a "typing…" notification.
  Future<void> setTyping(int to, TypingState state) => call('set_typing', {'to': to, 'state': state.wire});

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

  /// Changes the password: 6 to 8 bytes.
  Future<void> changePassword(String password) => call('change_password', {'password': password});

  /// Uploads and sets the avatar (JPEG, GIF or PNG up to 64 KiB); returns its reference.
  Future<Map<String, Object?>> setAvatar(List<int> image) async =>
      (await call('set_avatar', {'image': base64Encode(image)})) as Map<String, Object?>;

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
