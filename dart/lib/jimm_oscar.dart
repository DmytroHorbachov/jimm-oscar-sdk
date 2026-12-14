/// ICQ (OSCAR) client for Dart and Flutter.
///
/// The protocol runs in the native library libjimm_oscar_c (Rust), loaded
/// through dart:ffi. See docs/en/DART.md.
library;

export 'src/client.dart' show JimmClient, JimmOscar;
export 'src/errors.dart' show ErrorKind, OscarException;
export 'src/types.dart';
