// Bindings for crates/oscar-c/include/jimm_oscar.h.
//
// Every function here blocks; JimmClient runs them on a helper isolate.

import 'dart:convert';
import 'dart:ffi';
import 'dart:io';

import 'package:ffi/ffi.dart';

import 'errors.dart';

typedef _ConnectC = Pointer<Utf8> Function(Pointer<Utf8>);
typedef _CallC = Pointer<Utf8> Function(Uint64, Pointer<Utf8>, Pointer<Utf8>);
typedef _CallD = Pointer<Utf8> Function(int, Pointer<Utf8>, Pointer<Utf8>);
typedef _PollC = Pointer<Utf8> Function(Uint64, Uint32, Uint32);
typedef _PollD = Pointer<Utf8> Function(int, int, int);
typedef _WaitC = Pointer<Utf8> Function(Uint32);
typedef _WaitD = Pointer<Utf8> Function(int);
typedef _CloseC = Pointer<Utf8> Function(Uint64);
typedef _CloseD = Pointer<Utf8> Function(int);
typedef _FreeC = Void Function(Pointer<Utf8>);
typedef _FreeD = void Function(Pointer<Utf8>);
typedef _VersionC = Pointer<Utf8> Function();

/// The loaded library, one per isolate.
class NativeApi {
  NativeApi._(DynamicLibrary lib)
      : _connect = lib.lookupFunction<_ConnectC, _ConnectC>('jimm_connect'),
        _call = lib.lookupFunction<_CallC, _CallD>('jimm_call'),
        _poll = lib.lookupFunction<_PollC, _PollD>('jimm_poll'),
        _wait = lib.lookupFunction<_WaitC, _WaitD>('jimm_wait'),
        _close = lib.lookupFunction<_CloseC, _CloseD>('jimm_close'),
        _free = lib.lookupFunction<_FreeC, _FreeD>('jimm_free'),
        _version = lib.lookupFunction<_VersionC, _VersionC>('jimm_version');

  final _ConnectC _connect;
  final _CallD _call;
  final _PollD _poll;
  final _WaitD _wait;
  final _CloseD _close;
  final _FreeD _free;
  final _VersionC _version;

  static NativeApi? _instance;
  static String? _instancePath;

  /// Loads the library. [path] overrides the search; see [JimmOscar.libraryPath].
  static NativeApi load(String? path) {
    final existing = _instance;
    if (existing != null && _instancePath == path) return existing;
    final api = NativeApi._(_open(path));
    _instance = api;
    _instancePath = path;
    return api;
  }

  static DynamicLibrary _open(String? path) {
    final explicit = path ?? Platform.environment['JIMM_OSCAR_LIB'];
    final tried = <String>[];
    DynamicLibrary? attempt(String name) {
      try {
        return DynamicLibrary.open(name);
      } on ArgumentError catch (e) {
        tried.add('$name: ${e.message}');
        return null;
      }
    }

    if (explicit != null && explicit.isNotEmpty) {
      final lib = attempt(explicit);
      if (lib != null) return lib;
    } else if (Platform.isIOS) {
      // The Flutter plugin (jimm_oscar_flutter) embeds this framework.
      final lib = attempt('JimmOscarC.framework/JimmOscarC');
      if (lib != null) return lib;
    } else {
      final file = Platform.isMacOS
          ? 'libjimm_oscar_c.dylib'
          : Platform.isWindows
              ? 'jimm_oscar_c.dll'
              : 'libjimm_oscar_c.so';
      final lib = attempt(file);
      if (lib != null) return lib;
      if (Platform.isMacOS) {
        final self = DynamicLibrary.process();
        if (self.providesSymbol('jimm_connect')) return self;
      }
    }
    throw OscarException(ErrorKind.internal,
        'cannot load the native library libjimm_oscar_c; set JimmOscar.libraryPath or JIMM_OSCAR_LIB (${tried.join('; ')})');
  }

  String version() => _version().toDartString();

  Object? connect(Map<String, Object?> options) => _withString(jsonEncode(options), (o) => _reply(_connect(o)));

  Object? call(int handle, String method, Map<String, Object?> args) =>
      _withString(method, (m) => _withString(jsonEncode(args), (a) => _reply(_call(handle, m, a))));

  Object? poll(int handle, int timeoutMs, int max) => _reply(_poll(handle, timeoutMs, max));

  /// Handles that have events or stopped, waiting up to [timeoutMs].
  Object? wait(int timeoutMs) => _reply(_wait(timeoutMs));

  Object? close(int handle) => _reply(_close(handle));

  static T _withString<T>(String s, T Function(Pointer<Utf8>) f) {
    final p = s.toNativeUtf8();
    try {
      return f(p);
    } finally {
      malloc.free(p);
    }
  }

  Object? _reply(Pointer<Utf8> ptr) {
    if (ptr == nullptr) {
      throw OscarException(ErrorKind.internal, 'native library returned NULL');
    }
    final String text;
    try {
      text = ptr.toDartString();
    } finally {
      _free(ptr);
    }
    final Object? env;
    try {
      env = jsonDecode(text);
    } on FormatException catch (e) {
      throw OscarException(ErrorKind.internal, 'invalid reply from the native library: ${e.message}');
    }
    if (env is! Map<String, Object?>) {
      throw OscarException(ErrorKind.internal, 'invalid reply from the native library');
    }
    final error = env['error'];
    if (error is Map<String, Object?>) {
      throw OscarException(
          ErrorKind.fromWire(error['kind'] as String?), (error['message'] as String?) ?? 'unknown error');
    }
    return env['ok'];
  }
}
