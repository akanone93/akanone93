// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

import 'dart:convert';
import 'dart:io';

import 'package:flutter/foundation.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:plux_flutter/plux_flutter.dart';
import 'package:plux_flutter/src/core/ussd_offer.dart';
import 'package:plux_flutter/src/store/release_record.dart';
import 'package:plux_flutter/src/verify/ussd.dart';

import '../support/compile.dart';
import '../support/harness.dart';
import '../sync/fake_server.dart';

const _code = '*847*2#';

const _start = '01a0c450-6c00-7012-8000-00000000f847';

/// A page without parameters, which a home menu can open.
const Map<String, Object?> _page = {
  'schemaVersion': '1.0.0',
  'kind': 'page',
  'id': _start,
  'key': 'start',
  'route': 'start',
  'pageKind': 'screen',
  'title': {r'$t': '01a0c450-6c00-7002-8000-000000003dde'},
  'root': {
    'id': '01a0c450-6c00-7014-8000-00000000f848',
    'type': 'Text',
    'props': {'data': 'Welcome'},
  },
};

/// Gives the loan calculator settings for USSD that need channel features
/// no device knows.
void _addChannel(String dir) {
  editJson('$dir/app.json', (d) {
    d['channels'] = {
      'ussd': {'handoff': true, 'consent': true, 'userData': 'institution'},
    };
  });
  for (final f in Directory('$dir/plugins').listSync()) {
    editJson('${f.path}/plugin.json', (d) {
      d['channels'] = {
        'ussd': {'enabled': true, 'entryPage': _start},
      };
    });
  }
}

/// What the page shows: every widget with the text of those that have one.
List<String> _tree(WidgetTester tester) => [
  for (final w in tester.widgetList(
    find.descendant(of: find.byType(PluxView), matching: find.byType(Widget)),
  ))
    w is Text ? 'Text ${w.data}' : '${w.runtimeType}',
];

void main() {
  const channel = MethodChannel('dev.plux/runtime');

  group('the dial strings', () {
    test('are stars, digits and one closing hash only [USSD-036]', () {
      for (final bad in [
        '*847;2#',
        '*847*a#',
        '*847##',
        '847#',
        '*847',
        '*#06#',
        'tel:*847#',
        '*847#\n',
      ]) {
        expect(
          UssdDialling.tryParse({'dial': bad, 'pages': <Object?>[]}),
          isNull,
          reason: bad,
        );
      }
    });

    test('are kept with the release for use offline [USSD-036]', () {
      final state = ControlState(
        sequence: 6,
        ussd: UssdDialling.tryParse({
          'dial': '*847#',
          'pages': [
            {'plugin': 'loans', 'page': '', 'dial': _code},
          ],
        }),
      );
      final read = ControlState.decode(state.encode())!;
      expect(read.ussd!.forPage('x', 'loans'), _code);
      expect(read.ussd!.forPage('x', 'other'), '*847#');
    });
  });

  group('the offer', () {
    final dialled = <Object?>[];
    final observed = <String>[];
    final failures = ValueNotifier(0);

    setUp(() {
      dialled.clear();
      observed.clear();
      TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
          .setMockMethodCallHandler(channel, (call) async {
            dialled.add(call.arguments);
            return true;
          });
    });
    tearDown(
      () => TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
          .setMockMethodCallHandler(channel, null),
    );

    Future<void> show(
      WidgetTester tester, {
      String language = 'en',
      String? code = _code,
      bool offline = true,
    }) async {
      await tester.pumpWidget(
        MaterialApp(
          home: PluxUssdOffer(
            failures: failures,
            dialString: () => code,
            language: () => language,
            offlineNow: () => offline,
            observe: observed.add,
            child: const Scaffold(body: Text('page')),
          ),
        ),
      );
      await tester.pump();
    }

    testWidgets('opens the dialler on Android, once [USSD-036]', (
      tester,
    ) async {
      await show(tester);
      expect(find.text('page'), findsOneWidget);
      await tester.tap(find.text('Dial \u2066$_code\u2069'));
      await tester.pump();
      expect(dialled, [
        {'code': _code},
      ]);
      expect(observed, ['shown', 'dialled']);
      failures.value++;
      await tester.pump();
      expect(find.byType(FilledButton), findsNothing);
    }, variant: TargetPlatformVariant.only(TargetPlatform.android));

    testWidgets('shows the code with a copy button on iOS [USSD-036]', (
      tester,
    ) async {
      String? copied;
      TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
          .setMockMethodCallHandler(SystemChannels.platform, (call) async {
            if (call.method == 'Clipboard.setData') {
              copied = (call.arguments as Map)['text'] as String;
            }
            return null;
          });
      addTearDown(
        () => TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
            .setMockMethodCallHandler(SystemChannels.platform, null),
      );
      await show(tester);
      expect(find.text(_code), findsOneWidget);
      await tester.tap(find.text('Copy code'));
      await tester.pump();
      expect(copied, _code);
      expect(dialled, isEmpty);
      expect(observed, ['shown', 'copied']);
    }, variant: TargetPlatformVariant.only(TargetPlatform.iOS));

    testWidgets('waits for a failure when online, and Not now closes it '
        '[USSD-036]', (tester) async {
      await show(tester, offline: false);
      expect(find.text('Not now'), findsNothing);
      failures.value++;
      await tester.pump();
      await tester.tap(find.text('Not now'));
      await tester.pump();
      expect(find.text('Not now'), findsNothing);
      expect(observed, ['shown', 'dismissed']);
    });

    testWidgets('is absent without a dial string [USSD-036]', (tester) async {
      await show(tester, code: null);
      failures.value++;
      await tester.pump();
      expect(find.byType(FilledButton), findsNothing);
      expect(observed, isEmpty);
    });

    testWidgets('is translated and right to left in Arabic [USSD-036]', (
      tester,
    ) async {
      for (final language in ['am', 'ar', 'de', 'en']) {
        expect(ussdOfferStrings[language]!.keys, ussdOfferStrings['en']!.keys);
      }
      await show(tester, language: 'ar');
      final later = find.text(ussdOfferStrings['ar']!['later']!);
      expect(Directionality.of(tester.element(later)), TextDirection.rtl);
    });
  });

  group('in the runtime', () {
    late Harness h;
    setUp(() async => h = await Harness.create());
    tearDown(() => h.close());

    Future<Map<String, Uint8List>> start(
      WidgetTester tester, {
      bool withChannel = true,
    }) async {
      final bundles = (await tester.runAsync(
        () => compileDocuments('loan-calculator', (dir) {
          addPage(dir, 'loans', _page);
          if (withChannel) _addChannel(dir);
        }),
      ))!;
      await tester.runAsync(
        () => h.startFrom(bundles['']!, {'loans': bundles['loans']!}),
      );
      return bundles;
    }

    Future<void> open(WidgetTester tester) async {
      await tester.pumpWidget(
        const MaterialApp(home: PluxScope(child: PluxView('start'))),
      );
      await settle(tester);
    }

    testWidgets('a page offers what the verified manifest names when a '
        'request finds no connection, and tells the host [USSD-036]', (
      tester,
    ) async {
      final bundles = await start(tester);
      h.server.release = FakeRelease(
        6,
        bundles['']!,
        {'loans': bundles['loans']!},
        ussd: {
          'dial': '*847#',
          'pages': [
            {'plugin': 'loans', 'page': '', 'dial': _code},
          ],
        },
      );
      await tester.runAsync(Plux.sync);
      final events = <PluxHostEvent>[];
      final sub = h.runtime.hostEvents.listen(events.add);
      addTearDown(sub.cancel);
      await open(tester);
      h.runtime.reportProblem(
        const PluxException(PluxErrorCode.dataNetworkFailed, 'no connection'),
      );
      await settle(tester);
      expect(find.text(_code, findRichText: true), findsNothing);
      expect(find.text('Dial \u2066$_code\u2069'), findsOneWidget);
      expect(events.single.name, 'pluxUssdOffer');
      expect(jsonEncode(events.single.payload), isNot(contains('847')));
    }, variant: TargetPlatformVariant.only(TargetPlatform.android));

    testWidgets('accepts channel features it does not know, and channel '
        'settings change nothing in the tree [CHN-032]', (tester) async {
      await start(tester, withChannel: false);
      await open(tester);
      final plain = _tree(tester);
      await tester.pumpWidget(const SizedBox.shrink());
      await tester.runAsync(h.close);
      h = (await tester.runAsync(Harness.create))!;
      await start(tester);
      await open(tester);
      // The offline start reports only that the server has no release.
      expect(
        h.errors.where((e) => e.code != PluxErrorCode.syncFailed),
        isEmpty,
      );
      expect(_tree(tester), plain);
    });
  });
}
