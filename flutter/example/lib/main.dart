// Minimal chat: sign on, show incoming messages, answer the last sender.
//
//   cd flutter/example && flutter create --platforms=android,ios . && flutter run
import 'dart:async';

import 'package:flutter/material.dart';
import 'package:jimm_oscar_flutter/jimm_oscar_flutter.dart';

void main() => runApp(const MaterialApp(home: ChatPage()));

class ChatPage extends StatefulWidget {
  const ChatPage({super.key});

  @override
  State<ChatPage> createState() => _ChatPageState();
}

class _ChatPageState extends State<ChatPage> {
  final _host = TextEditingController(text: '10.0.2.2'); // the host machine from the Android emulator
  final _port = TextEditingController(text: '5190');
  final _uin = TextEditingController();
  final _password = TextEditingController();
  final _reply = TextEditingController();
  final _log = <String>[];

  JimmClient? _client;
  StreamSubscription<OscarEvent>? _events;
  int? _lastSender;
  String? _error;

  Future<void> _connect() async {
    setState(() => _error = null);
    try {
      final client = await JimmClient.connect(
        _host.text.trim(),
        int.parse(_port.text),
        int.parse(_uin.text),
        _password.text,
      );
      _events = client.events().listen(_onEvent, onError: (Object e) => setState(() => _error = '$e'));
      setState(() => _client = client);
    } on OscarException catch (e) {
      setState(() => _error = '${e.kind.wire}: ${e.message}');
    } on FormatException {
      setState(() => _error = 'port and UIN must be numbers');
    }
  }

  void _onEvent(OscarEvent e) {
    switch (e.type) {
      case EventType.message:
        _lastSender = e.sender;
        setState(() => _log.add('${e.sender}: ${e.text}'));
      case EventType.disconnected:
        setState(() => _log.add('-- disconnected (${e.reason})'));
      case EventType.connected:
        setState(() => _log.add('-- connected'));
    }
  }

  Future<void> _send() async {
    final to = _lastSender;
    final client = _client;
    if (to == null || client == null || _reply.text.isEmpty) return;
    try {
      await client.sendMessage(to, _reply.text);
      setState(() => _log.add('me → $to: ${_reply.text}'));
      _reply.clear();
    } on OscarException catch (e) {
      setState(() => _error = e.message);
    }
  }

  @override
  void dispose() {
    _events?.cancel();
    _client?.close();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final client = _client;
    return Scaffold(
      appBar: AppBar(title: Text(client == null ? 'ICQ' : 'ICQ ${client.uin}')),
      body: Padding(
        padding: const EdgeInsets.all(12),
        child: Column(children: [
          if (_error != null) Text(_error!, style: const TextStyle(color: Colors.red)),
          if (client == null) ...[
            TextField(controller: _host, decoration: const InputDecoration(labelText: 'Host')),
            TextField(controller: _port, decoration: const InputDecoration(labelText: 'Port')),
            TextField(controller: _uin, decoration: const InputDecoration(labelText: 'UIN')),
            TextField(controller: _password, obscureText: true, decoration: const InputDecoration(labelText: 'Password')),
            const SizedBox(height: 12),
            FilledButton(onPressed: _connect, child: const Text('Sign on')),
          ] else ...[
            Expanded(child: ListView(children: [for (final l in _log) Text(l)])),
            Row(children: [
              Expanded(child: TextField(controller: _reply, decoration: const InputDecoration(hintText: 'Reply'))),
              IconButton(onPressed: _send, icon: const Icon(Icons.send)),
            ]),
          ],
        ]),
      ),
    );
  }
}
