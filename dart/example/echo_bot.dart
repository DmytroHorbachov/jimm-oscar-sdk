// Echo bot: signs on, answers every message with its own text, and stops on
// Ctrl+C.
//
//   JIMM_OSCAR_LIB=/path/to/libjimm_oscar_c.so \
//     dart run example/echo_bot.dart <host> <port> <uin> <password>
//
// Reconnects by itself after network failures.

import 'dart:io';

import 'package:jimm_oscar/jimm_oscar.dart';

Future<void> main(List<String> args) async {
  if (args.length != 4) {
    stderr.writeln('usage: dart run example/echo_bot.dart <host> <port> <uin> <password>');
    exit(2);
  }
  final client = await JimmClient.connect(args[0], int.parse(args[1]), int.parse(args[2]), args[3]);
  print('signed on as ${client.uin}');
  ProcessSignal.sigint.watch().first.then((_) => client.close());

  // the stream ends when the client is closed
  await for (final e in client.events()) {
    switch (e.type) {
      case EventType.message when e.kind != 'auto_reply': // never answer automatic replies
        try {
          await client.sendMessage(e.sender, 'echo: ${e.text}');
        } on OscarException catch (err) {
          stderr.writeln('reply to ${e.sender}: $err');
        }
      case EventType.disconnected:
        stderr.writeln('disconnected: ${e.reason}');
      default:
    }
  }
}
