// Unit tests, plus a live test against a local open-oscar-server:
//
//   scripts/test-server.sh start
//   JIMM_OSCAR_LIB=$PWD/target/release/libjimm_oscar_c.dylib \
//   OSCAR_TEST_HOST=127.0.0.1 OSCAR_TEST_PORT=15190 dart test   # in dart/
import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'package:jimm_oscar/jimm_oscar.dart';
import 'package:test/test.dart';

void main() {
  test('options encode to the wire names', () {
    final json = const ConnectOptions(
      tls: true,
      initialStatus: Status.away,
      requestTimeout: Duration(seconds: 5),
    ).toJson();
    expect(json, {'tls': true, 'initial_status': 'away', 'request_timeout_ms': 5000});
  });

  test('events expose typed fields', () {
    final e = OscarEvent({
      'type': 'message',
      'sender': 100002,
      'text': 'Привет',
      'kind': 'text',
      'sent_at': 60,
      'offline': true,
    });
    expect(e.type, EventType.message);
    expect(e.sender, 100002);
    expect(e.sentAt, DateTime.utc(1970, 1, 1, 0, 1));
    expect(e.offline, isTrue);
  });

  test('error kinds map from the wire', () {
    expect(ErrorKind.fromWire('not_found'), ErrorKind.notFound);
    expect(ErrorKind.fromWire('???'), ErrorKind.internal);
    expect(OscarException(ErrorKind.timeout, 'x').isRetryable, isTrue);
  });

  final host = Platform.environment['OSCAR_TEST_HOST'] ?? '';
  final port = int.tryParse(Platform.environment['OSCAR_TEST_PORT'] ?? '') ?? 0;

  test('live', () async {
    expect(await JimmOscar.version(), matches(RegExp(r'^\d+\.\d+\.\d+')));

    final profiles = await JimmOscar.clientProfiles();
    expect(profiles.first['key'], 'jimm');
    final moods = await JimmOscar.xStatuses();
    expect([moods.length, moods[10]['label']], [36, 'Listening to music']);
    Matcher kind(ErrorKind k) => throwsA(isA<OscarException>().having((e) => e.kind, 'kind', k));
    await expectLater(
        JimmClient.connect(host, port, 100002, 'pw100002', const ConnectOptions(clientProfile: 'nope')),
        kind(ErrorKind.invalidArgument));

    final alice = await JimmClient.connect(host, port, 100001, 'pw100001');
    final bob = await JimmClient.connect(host, port, 100002, 'pw100002',
        ConnectOptions(
            initialStatus: Status.away,
            clientProfile: 'qip_infium',
            capabilities: [ascii.encode('JimmVoiceCalls01')],
            statusText: 'из Dart',
            xStatus: 5,
            awayMessage: 'отошёл из Dart',
            xStatusTitle: 'Думаю',
            xStatusDescription: 'о Dart'));
    addTearDown(alice.close);
    addTearDown(bob.close);
    expect([alice.uin, bob.uin], [100001, 100002]);

    Future<OscarEvent> waitFor(JimmClient c, bool Function(OscarEvent) match) =>
        c.events().firstWhere(match).timeout(const Duration(seconds: 10));

    final connected = await waitFor(bob, (e) => e.type == EventType.connected);
    expect(connected.status, Status.away);

    final roster = await alice.roster();
    expect(roster.keys, containsAll(['groups', 'contacts', 'privacy_mode']));
    final cache = await alice.rosterCache();
    expect(String.fromCharCodes(cache.take(4)), 'JRC1');
    expect(await alice.fetchAwayMessage(100002), 'отошёл из Dart');
    final read = waitFor(bob, (e) => e.type == EventType.statusRequested);
    expect(await alice.fetchXStatusText(100002), {'title': 'Думаю', 'description': 'о Dart'});
    expect((await read).data['what'], 'x_status');
    await bob.setAwayMessage('');
    expect(await alice.fetchAwayMessage(100002), isNull);
    // new accounts require authorization, which hides them; the search waits until the server got that
    await bob.preAuthorize(100001);
    await bob.searchByUin(100001);
    await alice.watchPresence([100002]);
    final watched = await waitFor(alice, (e) => e.type == EventType.presenceChanged && e.uin == 100002);
    expect((watched.data['presence'] as Map)['capabilities'], contains('4a696d6d566f69636543616c6c733031'));
    await bob.setStatusText('снова из Dart');
    await bob.setXStatus(null);
    await expectLater(bob.setXStatus(36), kind(ErrorKind.invalidArgument));

    final text = 'Привет из Dart 👋 ${DateTime.now().microsecondsSinceEpoch}';
    final id = await alice.sendMessage(100002, text);
    final msg = await waitFor(bob, (e) => e.type == EventType.message && e.text == text);
    expect([msg.sender, msg.kind, msg.offline], [100001, 'text', false]);
    expect(id, hasLength(16));
    expect(msg.id, id);

    final signal = utf8.encode('{"type":"offer"}');
    final customId = await alice.sendCustom(100002, ascii.encode('JimmVoiceCalls01'), signal);
    final custom = await waitFor(bob, (e) => e.type == EventType.custom);
    expect([custom.sender, custom.id, custom.capability], [100001, customId, '4a696d6d566f69636543616c6c733031']);
    expect(custom.payload, signal);

    await bob.setTyping(100001, TypingState.typing);
    final typing = await waitFor(alice, (e) => e.type == EventType.typing && e.uin == 100002);
    expect(typing.typingState, TypingState.typing);

    final hits = await alice.searchByUin(100002);
    expect(hits.single['uin'], 100002);
    final wp = await alice.searchWhitePages(uin: 100002, onlineOnly: true);
    expect(wp.single['online'], true);
    await expectLater(alice.searchWhitePages(onlineOnly: true), kind(ErrorKind.invalidArgument));
    final traffic = await alice.traffic();
    expect(traffic.bytesSent, greaterThan(0));
    expect(traffic.bytesReceived, greaterThan(0));

    await alice.updateNotes('Dart test notes');
    expect((await alice.profile(100001))['notes'], 'Dart test notes');

    await expectLater(alice.removeContact(999999), kind(ErrorKind.notFound));
    await expectLater(alice.sendMessage(0, 'x'), kind(ErrorKind.invalidArgument));
    await expectLater(alice.call('no_such_method'), kind(ErrorKind.invalidArgument));
    await expectLater(JimmClient.connect(host, port, 100003, 'wrong-pw', const ConnectOptions(autoReconnect: false)),
        kind(ErrorKind.loginRefused));

    // cancelling a subscription with no events coming returns promptly and
    // leaves the client working
    final quiet = bob.events(pollTimeout: const Duration(milliseconds: 200)).listen((_) {});
    await Future<void>.delayed(const Duration(seconds: 1));
    final sw = Stopwatch()..start();
    await quiet.cancel().timeout(const Duration(seconds: 2));
    expect(sw.elapsed, lessThan(const Duration(seconds: 1)));
    final next = waitFor(bob, (e) => e.type == EventType.message && e.text == 'after cancel');
    await alice.sendMessage(100002, 'after cancel');
    await next;

    // close ends the stream
    final ended = bob.events().drain<void>();
    await bob.close();
    await ended.timeout(const Duration(seconds: 3));
    await bob.close();
    expect(() => bob.sendMessage(100001, 'x'), kind(ErrorKind.closed));
  }, skip: host.isEmpty || port == 0 ? 'set OSCAR_TEST_HOST and OSCAR_TEST_PORT' : false);
}
