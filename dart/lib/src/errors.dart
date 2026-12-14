/// The category of an [OscarException].
enum ErrorKind {
  network('network'),
  loginRefused('login_refused'),
  rejected('rejected'),
  notFound('not_found'),
  alreadyExists('already_exists'),
  invalidArgument('invalid_argument'),
  timeout('timeout'),
  notConnected('not_connected'),
  closed('closed'),
  internal('internal');

  const ErrorKind(this.wire);

  /// The value on the wire.
  final String wire;

  /// The kind for a wire value; unknown values map to [internal].
  static ErrorKind fromWire(String? wire) => values.firstWhere((k) => k.wire == wire, orElse: () => internal);
}

/// Every error of this package. See docs/en/DART.md for what to do about each [kind].
class OscarException implements Exception {
  OscarException(this.kind, this.message);

  final ErrorKind kind;
  final String message;

  /// Whether the same call may succeed later: network failures, timeouts and
  /// calls made while reconnecting.
  bool get isRetryable => kind == ErrorKind.network || kind == ErrorKind.timeout || kind == ErrorKind.notConnected;

  @override
  String toString() => 'OscarException(${kind.wire}): $message';
}
