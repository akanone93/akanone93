// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

import 'dart:convert';

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:plux_flutter/src/secure/secret_input.dart';

const _channel = MethodChannel('dev.plux/secret_input/7');
final _hash = base64Url.encode(List.filled(32, 1)).replaceAll('=', '');
final _nonce = base64Url.encode(List.filled(32, 2)).replaceAll('=', '');

void main() {
  late List<MethodCall> calls;
  late List<String> sealed;
  late List<Object> failed;
  late List<int> counts;
  Map<String, Object?>? shown;

  final messenger =
      TestWidgetsFlutterBinding.ensureInitialized().defaultBinaryMessenger;

  setUp(() {
    calls = [];
    sealed = [];
    failed = [];
    counts = [];
    messenger.setMockMethodCallHandler(_channel, (call) async {
      calls.add(call);
      if (call.method != 'seal') return null;
      return {
        'enc': Uint8List.fromList([4, 5]),
        'ct': Uint8List.fromList([6, 7]),
      };
    });
  });
  tearDown(() => messenger.setMockMethodCallHandler(_channel, null));

  Future<void> hear(String method, [Object? arguments]) =>
      messenger.handlePlatformMessage(
        _channel.name,
        _channel.codec.encodeMethodCall(MethodCall(method, arguments)),
        (_) {},
      );

  Future<void> show(
    WidgetTester tester, {
    String? nonce,
    FindSecretReceiver? receiver,
  }) => tester.pumpWidget(
    MaterialApp(
      home: SecretInputView(
        purpose: 'sign_in',
        subject: _hash,
        nonce: nonce ?? _nonce,
        party: '',
        minLength: 4,
        maxLength: 6,
        receiver: receiver,
        onSealed: sealed.add,
        onFailed: failed.add,
        onChanged: counts.add,
        keypad: (arguments, created) {
          shown = arguments;
          return _Keypad(() => created(_channel));
        },
      ),
    ),
  );

  Future<SecretReceiver> found() async => SecretReceiver(
    label: 'app',
    application: 'app_example',
    environment: 'test',
    keyId: 'pin-1',
    public: Uint8List(65),
    requestKeyAlias: 'request.a',
    time: DateTime.utc(2026, 12, 31, 6, 0, 0, 0, 9),
  );

  testWidgets('the envelope is what the keypad sealed, bound to the '
      "application's key [SEC-112]", (tester) async {
    await show(tester, receiver: found);
    expect(shown, containsPair('min', 4));
    await hear('count', 6);
    await hear('done');
    await tester.pumpAndSettle();
    final args = calls.singleWhere((c) => c.method == 'seal').arguments as Map;
    expect(utf8.decode(args['info'] as Uint8List), 'app pin envelope 1');
    expect(
      utf8.decode(args['bound'] as Uint8List),
      '{"cell":"app_example","env":"test","kid":"pin-1","v":"1"}',
    );
    expect(args['time'], '2026-12-31T06:00:00.000Z');
    expect(args['alias'], 'request.a');
    expect(args['nonce'], List.filled(32, 2));
    expect(sealed, [
      '{"cell":"app_example","ct":"Bgc","enc":"BAU","env":"test",'
          '"kid":"pin-1","v":"1"}',
    ]);
    expect(counts, [6]);
    expect(failed, isEmpty);
  });

  testWidgets('without an application, or with a wrong nonce, the digits are '
      'cleared and nothing is sealed [SEC-112]', (tester) async {
    await show(tester);
    await hear('done');
    await tester.pumpAndSettle();
    await show(tester, nonce: 'AAAA', receiver: found);
    await hear('done');
    await tester.pumpAndSettle();
    expect(failed, hasLength(2));
    expect(sealed, isEmpty);
    expect(calls.where((c) => c.method == 'seal'), isEmpty);
    expect(calls.where((c) => c.method == 'clear'), hasLength(3));
  });

  testWidgets('digits typed for one request are not sealed for another '
      '[SEC-112]', (tester) async {
    await show(tester, receiver: found);
    await hear('count', 3);
    await show(
      tester,
      nonce: base64Url.encode(List.filled(32, 3)),
      receiver: found,
    );
    await tester.pump();
    expect(calls.single.method, 'clear');
  });

  testWidgets('a platform without the native keypad shows none [SEC-112]', (
    tester,
  ) async {
    await tester.pumpWidget(platformSecretKeypad(const {}, (_) {}));
    expect(find.byType(SizedBox), findsOneWidget);
  }, variant: TargetPlatformVariant.only(TargetPlatform.linux));
}

class _Keypad extends StatefulWidget {
  const _Keypad(this.created);
  final VoidCallback created;
  @override
  State<_Keypad> createState() => _KeypadState();
}

class _KeypadState extends State<_Keypad> {
  @override
  void initState() {
    super.initState();
    widget.created();
  }

  @override
  Widget build(BuildContext context) => const SizedBox.expand();
}
