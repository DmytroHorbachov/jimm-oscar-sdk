import 'dart:convert';
import 'dart:typed_data';

/// An online status.
enum Status {
  online('online'),
  away('away'),
  notAvailable('not_available'),
  occupied('occupied'),
  doNotDisturb('do_not_disturb'),
  freeForChat('free_for_chat'),
  invisible('invisible'),

  // The five ICQ 6 / QIP statuses. Older clients see lunch as away and the
  // other four as online.
  lunch('lunch'),
  evil('evil'),
  depression('depression'),
  atHome('at_home'),
  atWork('at_work');

  const Status(this.wire);
  final String wire;

  /// The status for a wire value, or null.
  static Status? fromWire(Object? wire) => values.where((s) => s.wire == wire).firstOrNull;
}

/// A "typing…" notification state.
enum TypingState {
  stopped('stopped'),
  paused('paused'),
  typing('typing');

  const TypingState(this.wire);
  final String wire;

  static TypingState? fromWire(Object? wire) => values.where((s) => s.wire == wire).firstOrNull;
}

/// A server-side privacy list.
enum PrivacyList {
  visible('visible'),
  invisible('invisible'),
  ignore('ignore');

  const PrivacyList(this.wire);
  final String wire;
}

/// Who sees this account online.
enum PrivacyMode {
  allowAll('allow_all'),
  blockAll('block_all'),
  allowVisibleList('allow_visible_list'),
  blockInvisibleList('block_invisible_list'),
  allowContactList('allow_contact_list');

  const PrivacyMode(this.wire);
  final String wire;
}

/// Optional sign-on settings. Null values keep the library defaults.
class ConnectOptions {
  const ConnectOptions({
    this.tls,
    this.initialStatus,
    this.clientName,
    this.legacyCharset,
    this.autoReconnect,
    this.requestTimeout,
    this.fetchOfflineMessages,
    this.allowPasswordChangeWithoutTls,
    this.clientProfile,
    this.capabilities,
    this.statusText,
    this.xStatus,
    this.awayMessage,
    this.xStatusTitle,
    this.xStatusDescription,
    this.rosterCache,
  });

  final bool? tls;
  final Status? initialStatus;
  final String? clientName;

  /// `windows1251` (default) or `latin1`.
  final String? legacyCharset;
  final bool? autoReconnect;
  final Duration? requestTimeout;
  final bool? fetchOfflineMessages;

  /// Allow `changePassword` without TLS, where the new password is sent in
  /// clear text.
  final bool? allowPasswordChangeWithoutTls;

  /// Client to present as: a key from [JimmOscar.clientProfiles], such as
  /// `qip_2005`. Default: Jimm.
  final String? clientProfile;

  /// The application's own 16-byte tags, announced on top of the profile's,
  /// at most 16, such as `ascii.encode('JimmVoiceCalls01')`. They tell other
  /// clients what this one understands (calls sent with
  /// [JimmClient.sendCustom], for one); others see them in the presence
  /// `capabilities` as hex. Start a tag with the application's name so it
  /// does not clash with another application's.
  final List<List<int>>? capabilities;

  /// Status text from sign-on on.
  final String? statusText;

  /// Mood id (0 to 35) from sign-on on.
  final int? xStatus;

  /// Away message from sign-on on, given to those who ask while away.
  final String? awayMessage;

  /// X-status title from sign-on on.
  final String? xStatusTitle;

  /// X-status description from sign-on on.
  final String? xStatusDescription;

  /// What [JimmClient.rosterCache] returned in an earlier run. If the
  /// contact list has not changed since, sign-on does not download it again.
  final List<int>? rosterCache;

  Map<String, Object?> toJson() => {
        if (tls != null) 'tls': tls,
        if (initialStatus != null) 'initial_status': initialStatus!.wire,
        if (clientName != null) 'client_name': clientName,
        if (legacyCharset != null) 'legacy_charset': legacyCharset,
        if (autoReconnect != null) 'auto_reconnect': autoReconnect,
        if (requestTimeout != null) 'request_timeout_ms': requestTimeout!.inMilliseconds,
        if (fetchOfflineMessages != null) 'fetch_offline_messages': fetchOfflineMessages,
        if (allowPasswordChangeWithoutTls != null) 'allow_password_change_without_tls': allowPasswordChangeWithoutTls,
        if (clientProfile != null) 'client_profile': clientProfile,
        if (capabilities != null)
          'capabilities': [
            for (final c in capabilities!) c.map((b) => (b & 0xff).toRadixString(16).padLeft(2, '0')).join(),
          ],
        if (statusText != null) 'status_text': statusText,
        if (xStatus != null) 'x_status': xStatus,
        if (awayMessage != null) 'away_message': awayMessage,
        if (xStatusTitle != null) 'x_status_title': xStatusTitle,
        if (xStatusDescription != null) 'x_status_description': xStatusDescription,
        if (rosterCache != null) 'roster_cache': base64Encode(rosterCache!),
      };
}

/// Event types; see [OscarEvent.type].
abstract final class EventType {
  static const connected = 'connected';
  static const rosterLoaded = 'roster_loaded';
  static const rosterChanged = 'roster_changed';
  static const presenceChanged = 'presence_changed';
  static const message = 'message';
  static const messageAcked = 'message_acked';

  /// Another client's own data, sent with [JimmClient.sendCustom].
  static const custom = 'custom';

  /// Another client read the away message (`what`: `away_message`) or
  /// x-status text (`x_status`).
  static const statusRequested = 'status_requested';
  static const typing = 'typing';
  static const authorizationRequested = 'authorization_requested';
  static const authorizationReplied = 'authorization_replied';
  static const addedBy = 'added_by';
  static const warned = 'warned';
  static const rateLimited = 'rate_limited';
  static const disconnected = 'disconnected';
  static const reconnecting = 'reconnecting';
  static const eventsDropped = 'events_dropped';
}

/// One event. [type] is an [EventType] constant; the fields per type are
/// listed in docs/en/DART.md and are in [data].
class OscarEvent {
  OscarEvent(this.data);

  /// All fields as decoded JSON.
  final Map<String, Object?> data;

  String get type => data['type'] as String;

  /// `message`: the sender's UIN.
  int get sender => (data['sender'] as int?) ?? 0;

  /// `message`: the text.
  String get text => (data['text'] as String?) ?? '';

  /// `message`: `text`, `auto_reply` or `url`.
  String? get kind => data['kind'] as String?;

  /// `message`: whether it arrived while we were offline.
  bool get offline => data['offline'] == true;

  /// `message`, `message_acked`, `custom`: the message's OSCAR cookie as 16 hex
  /// digits, what [JimmClient.sendMessage] returned to its sender. Null for
  /// messages from the ICQ offline store, which keeps no cookie.
  String? get id => data['id'] as String?;

  /// `custom`: the 16-byte capability the sender put on the data, as 32 hex
  /// digits.
  String? get capability => data['capability'] as String?;

  /// `custom`: the data, as sent.
  Uint8List? get payload {
    final p = data['payload'];
    return p is String ? base64Decode(p) : null;
  }

  /// `message`: when it was sent, or null if it just arrived.
  DateTime? get sentAt {
    final t = data['sent_at'];
    return t is int ? DateTime.fromMillisecondsSinceEpoch(t * 1000, isUtc: true) : null;
  }

  /// The `uin` field of presence, typing and authorization events.
  int get uin => (data['uin'] as int?) ?? 0;

  /// `connected`: own status.
  Status? get status => Status.fromWire(data['status']);

  /// `typing`: the state.
  TypingState? get typingState => TypingState.fromWire(data['state']);

  /// `disconnected` and authorization events.
  String? get reason => data['reason'] as String?;

  @override
  String toString() => 'OscarEvent($data)';
}
