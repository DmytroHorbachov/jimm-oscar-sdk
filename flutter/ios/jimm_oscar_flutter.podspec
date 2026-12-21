# Embeds JimmOscarC.xcframework (built by scripts/build-flutter.sh ios), a
# dynamic framework that package:jimm_oscar opens with dart:ffi.
Pod::Spec.new do |s|
  s.name             = 'jimm_oscar_flutter'
  s.version          = '0.7.1'
  s.summary          = 'Native jimm_oscar library for Flutter on iOS.'
  s.homepage         = 'https://github.com/DmytroHorbachov/jimm-oscar-sdk'
  s.license          = { :type => 'MIT' }
  s.author           = { 'jimm-oscar-sdk' => 'https://github.com/DmytroHorbachov/jimm-oscar-sdk' }
  s.source           = { :path => '.' }
  s.source_files     = 'Classes/**/*'
  s.vendored_frameworks = 'Frameworks/JimmOscarC.xcframework'
  s.dependency 'Flutter'
  s.platform         = :ios, '13.0'
  s.pod_target_xcconfig = { 'DEFINES_MODULE' => 'YES' }
  s.swift_version    = '5.0'
end
