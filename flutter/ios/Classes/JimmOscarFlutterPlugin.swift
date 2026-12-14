// The plugin has no platform-channel code: Dart talks to JimmOscarC through
// dart:ffi. This file only gives CocoaPods something to compile.
import Flutter

public class JimmOscarFlutterPlugin: NSObject, FlutterPlugin {
  public static func register(with registrar: FlutterPluginRegistrar) {}
}
