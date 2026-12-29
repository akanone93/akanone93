// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

import 'dart:async';

import 'package:e2e_native/src/host.dart';
import 'package:flutter/material.dart';
import 'package:plux_flutter/plux_flutter.dart';

/// The app: a native home screen around Plux pages. `Plux.initialize` has
/// run with [host] in its configuration before it is built.
class NativeApp extends StatelessWidget {
  /// Creates the app; [link] is the deep link it was entered by.
  const NativeApp({required this.host, this.link, super.key});

  /// The host's side of Plux.
  final NativeHost host;

  /// The deep link to open over the home screen, if any.
  final Uri? link;

  @override
  Widget build(BuildContext context) => MaterialApp(
    title: 'Plux e2e native',
    navigatorKey: host.navigatorKey,
    builder: (context, child) => PluxScope(child: child!),
    home: NativeHome(host: host, link: link),
  );
}

/// The native home screen.
class NativeHome extends StatefulWidget {
  /// Creates the screen.
  const NativeHome({required this.host, this.link, super.key});

  /// The host's side of Plux.
  final NativeHost host;

  /// The deep link to open once the screen is up.
  final Uri? link;

  @override
  State<NativeHome> createState() => _NativeHomeState();
}

class _NativeHomeState extends State<NativeHome> {
  final _subscriptions = <StreamSubscription<Object?>>[];
  var _result = 'none';
  var _event = 'none';
  var _sync = 'none';

  NativeHost get _host => widget.host;

  @override
  void initState() {
    super.initState();
    _subscriptions
      ..add(
        Plux.events.listen(
          (e) => setState(() => _event = '${e.name} ${e.payload}'),
        ),
      )
      ..add(Plux.syncEvents.listen((e) => setState(() => _sync = '$e')));
    final link = widget.link;
    if (link != null) {
      WidgetsBinding.instance.addPostFrameCallback(
        (_) => unawaited(Plux.handleDeepLink(link)),
      );
    }
  }

  @override
  void dispose() {
    for (final s in _subscriptions) {
      unawaited(s.cancel());
    }
    super.dispose();
  }

  Future<void> _open(
    String route, [
    Map<String, Object?> params = const {},
  ]) async {
    final result = await Plux.open<Object>(context, route, params: params);
    if (mounted) setState(() => _result = '$route returned $result');
  }

  void _show(Widget screen) => unawaited(
    Navigator.of(context).push<void>(MaterialPageRoute(builder: (_) => screen)),
  );

  @override
  Widget build(BuildContext context) {
    final counter = Plux.state<int>('counter');
    Widget button(String label, VoidCallback onPressed) =>
        TextButton(onPressed: onPressed, child: Text(label));
    return Scaffold(
      appBar: AppBar(title: const Text('Native home')),
      body: ListView(
        children: [
          Text('Result: $_result'),
          Text('Event: $_event'),
          Text('Sync: $_sync'),
          Text(_host.isAuthenticated ? 'Signed in' : 'Signed out'),
          button('Open plugin home', () => unawaited(_open('home'))),
          button(
            'Open detail 7',
            () => unawaited(_open('detail', {'itemId': '7'})),
          ),
          button('Open confirm', () => unawaited(_open('confirm'))),
          button('Open slots', () => unawaited(_open('slots'))),
          button('Open second', () => unawaited(_open('second'))),
          button('Open account', () => unawaited(_open('account'))),
          button('Open tabs', () => _show(const PluxShell('main'))),
          button('Open embedded', () => _show(EmbeddedScreen(host: _host))),
          button('Sign in', () => setState(_host.signIn)),
          button('Sign out', () => setState(_host.signOut)),
          button('Add one', () {
            unawaited(counter.set((counter.value ?? 0) + 1));
          }),
          button('Sync now', () => unawaited(Plux.sync().then((_) {}))),
        ],
      ),
    );
  }
}

/// A native screen with plugin content inside it (NAV-004, HST-021): the
/// component `counter-card`, sharing `counter` with the button below, and
/// the guarded page `account`.
class EmbeddedScreen extends StatelessWidget {
  /// Creates the screen.
  const EmbeddedScreen({required this.host, super.key});

  /// The host's side of Plux.
  final NativeHost host;

  @override
  Widget build(BuildContext context) {
    final counter = Plux.state<int>('counter');
    return Scaffold(
      appBar: AppBar(title: const Text('Native embedded')),
      body: Column(
        children: [
          const PluxView('counter-card', inputs: {'label': 'Shared'}),
          TextButton(
            onPressed: () => unawaited(counter.set((counter.value ?? 0) + 1)),
            child: const Text('Add one natively'),
          ),
          TextButton(onPressed: host.signIn, child: const Text('Sign in here')),
          TextButton(
            onPressed: host.signOut,
            child: const Text('Sign out here'),
          ),
          const Expanded(
            child: PluxView('account', sizing: PluxViewSizing.expand),
          ),
        ],
      ),
    );
  }
}
