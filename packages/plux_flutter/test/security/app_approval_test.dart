// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

import 'dart:convert';
import 'dart:typed_data';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:plux_flutter/src/errors/plux_exception.dart';
import 'package:plux_flutter/src/security/app_approval.dart';
import 'package:plux_flutter/src/security/confirm_sheet.dart';
import 'package:plux_flutter/src/security/device_keys.dart';
import 'package:plux_flutter/src/security/sca.dart';

import '../sync/fake_device.dart';

const _shown =
    '{"amount":"100.00","currency":"ETB","payee":"1000200030",'
    '"summary":"rent"}';

final _challenge = Uint8List.fromList([for (var i = 1; i <= 32; i++) i]);
final _signature = Uint8List.fromList(List.filled(64, 9));

AppApproval _action([String summary = _shown, String id = 'ap-1']) =>
    AppApproval(
      id: id,
      challenge: _challenge,
      summaryJcs: utf8.encode(summary),
    );

/// The server's side and the system prompt, with what they were asked.
final class _Rig implements AppApprovals, ChallengeSource, UserAuthSigner {
  _Rig({bool enrolled = true}) {
    if (enrolled) {
      keys.stored['k'] = DeviceKey(
        alias: 'k',
        purpose: KeyPurpose.sca,
        publicKey: EcPublicKey(Uint8List(32), Uint8List(32)),
        storage: KeyStorage.tee,
      );
    }
  }

  final keys = FakeDeviceKeys();
  final List<String> steps = [];
  final List<AppApproval> queue = [];
  final List<PluxException> errors = [];
  Exception? fails;
  var cancelPrompt = false;
  String? user = 'host-token';
  Uint8List? signed;
  Uint8List? sent;
  BuildContext? screen;

  late final AppApprovalPrompt prompt = AppApprovalPrompt(
    approvals: this,
    sca: ScaService(
      challenges: this,
      keys: keys,
      signer: this,
      confirmer: const SheetTransactionConfirmer(),
      alias: 'k',
      context: () => screen,
    ),
    userToken: () async => user,
    report: errors.add,
  );

  Future<void> pump(WidgetTester tester) => tester.pumpWidget(
    MaterialApp(
      home: Builder(
        builder: (c) {
          screen = c;
          return const SizedBox();
        },
      ),
    ),
  );

  @override
  Future<AppApproval?> waitingApproval(String userToken) async {
    steps.add('ask $userToken');
    if (fails case final e?) throw e;
    return queue.isEmpty ? null : queue.first;
  }

  @override
  Future<void> answerApproval(
    String userToken,
    String id, {
    Uint8List? signature,
  }) async {
    steps.add('${signature == null ? 'decline' : 'approve'} $id $userToken');
    sent = signature;
    queue.removeWhere((a) => a.id == id);
  }

  @override
  Future<void> endApprovals() async {
    steps.add('end');
    if (fails case final e?) throw e;
  }

  @override
  Future<Uint8List> signWithUser(
    String alias,
    Uint8List data, {
    required String title,
    required String subtitle,
  }) async {
    steps.add('prompt');
    if (cancelPrompt) throw const UserAuthenticationCancelled();
    signed = data;
    return _signature;
  }

  @override
  Future<TransactionChallenge> challenge({
    required String dataSource,
    required String operation,
    required Uint8List summaryJcs,
  }) => throw StateError('an action that waits brings its own challenge');

  @override
  Future<bool> ensureEnrolled() =>
      throw StateError('a check makes no transaction key');
}

void main() {
  test(
    'only the marker of an approval for this app is its push [USSD-028]',
    () {
      expect(isApprovalPush({'plux': 'approval', 'app': 'a'}, 'a'), isTrue);
      expect(isApprovalPush({'plux': 'approval'}, 'a'), isTrue);
      expect(isApprovalPush({'plux': 'approval', 'app': 'b'}, 'a'), isFalse);
      expect(isApprovalPush({'plux': 'control', 'app': 'a'}, 'a'), isFalse);
      expect(isApprovalPush({}, 'a'), isFalse);
    },
  );

  testWidgets(
    'the user sees the whole summary on the sheet, and the key signs the '
    'challenge with exactly those bytes [USSD-028] [SEC-028]',
    (tester) async {
      final rig = _Rig()..queue.add(_action());
      await rig.pump(tester);
      final done = rig.prompt.check();
      await tester.pumpAndSettle();
      for (final text in ['100.00', 'ETB', '1000200030', 'rent']) {
        expect(find.textContaining(text), findsWidgets);
      }
      expect(rig.steps, ['ask host-token']);
      await tester.tap(find.text('Confirm'));
      await tester.pumpAndSettle();
      await done;
      expect(rig.steps.skip(1), ['prompt', 'approve ap-1 host-token']);
      expect(rig.signed, [..._challenge, ...utf8.encode(_shown)]);
      expect(rig.sent, _signature);
      expect(rig.errors, isEmpty);
    },
  );

  testWidgets(
    'cancelling, dismissing or refusing the system prompt declines it '
    '[USSD-028]',
    (tester) async {
      final rig = _Rig();
      await rig.pump(tester);
      Future<void> answer(Future<void> Function() act) async {
        rig.steps.clear();
        rig.queue.add(_action());
        final done = rig.prompt.check();
        await tester.pumpAndSettle();
        await act();
        await tester.pumpAndSettle();
        await done;
        expect(rig.steps.last, 'decline ap-1 host-token');
      }

      await answer(() => tester.tap(find.text('Cancel')));
      await answer(() => tester.tapAt(const Offset(5, 5)));
      rig.cancelPrompt = true;
      await answer(() => tester.tap(find.text('Confirm')));
      expect((rig.signed, rig.sent), (null, null));
    },
  );

  testWidgets(
    'what the sheet would not show in full is neither shown nor signed '
    '[USSD-028] [SEC-028]',
    (tester) async {
      for (final bad in [
        '{"amount":"1","currency":"ETB"}',
        '{"amount":"1","currency":"ETB","fee":"9","payee":"a"}',
        '{"amount":1,"currency":"ETB","payee":"a"}',
        '{"currency":"ETB","amount":"1","payee":"a"}',
        '{"amount":"1", "currency":"ETB","payee":"a"}',
        'no JSON',
      ]) {
        final rig = _Rig()..queue.add(_action(bad));
        await rig.pump(tester);
        await rig.prompt.check();
        await tester.pumpAndSettle();
        expect(find.text('Confirm'), findsNothing, reason: bad);
        expect(rig.steps, ['ask host-token'], reason: bad);
        expect(
          rig.errors.single.code,
          PluxErrorCode.scaDynamicLinkingMismatch,
          reason: bad,
        );
        expect('${rig.errors.single}', isNot(contains('ETB')));
      }
    },
  );

  test('without a user or a transaction key the server is not asked '
      '[USSD-028]', () async {
    final nobody = _Rig()..user = null;
    await nobody.prompt.check();
    expect(nobody.steps, isEmpty);
    final plain = _Rig(enrolled: false);
    await plain.prompt.check();
    expect(plain.steps, isEmpty);
    expect([...nobody.errors, ...plain.errors], isEmpty);
  });

  test('without a screen it is not signed, and is reported once until a check '
      'succeeds; no connection is not reported [USSD-028]', () async {
    final rig = _Rig()..queue.add(_action());
    await rig.prompt.check();
    await rig.prompt.check();
    expect(rig.errors.single.code, PluxErrorCode.deviceKeyUnavailable);
    rig.queue.clear();
    await rig.prompt.check();
    rig.fails = const PluxException(PluxErrorCode.dataNetworkFailed, 'offline');
    await rig.prompt.check();
    expect(rig.errors, hasLength(1));
    rig.fails = const PluxException(PluxErrorCode.assuranceInsufficient, 'AL1');
    await rig.prompt.check();
    await rig.prompt.check();
    expect(rig.errors, hasLength(2));
    rig.fails = const FormatException('SECRET');
    await rig.prompt.check();
    expect(rig.errors, hasLength(2));
    expect(rig.steps, isNot(contains(startsWith('approve'))));
  });

  testWidgets(
    'signing out while the sheet is open answers nothing and tells the server '
    '[USSD-028]',
    (tester) async {
      final rig = _Rig()..queue.add(_action());
      await rig.pump(tester);
      final done = rig.prompt.check();
      await tester.pumpAndSettle();
      await rig.prompt.signedOut();
      await tester.tap(find.text('Confirm'));
      await tester.pumpAndSettle();
      await done;
      expect(rig.steps, ['ask host-token', 'end']);
      expect(rig.signed, isNull);
    },
  );

  test('a sign-out the server did not hear is told before the next check, and '
      'so is one the host did not name [USSD-028]', () async {
    final rig = _Rig()
      ..fails = const PluxException(PluxErrorCode.dataNetworkFailed, 'offline');
    await rig.prompt.signedOut();
    rig
      ..fails = null
      ..user = 'other-token';
    await rig.prompt.check();
    expect(rig.steps, ['end', 'end', 'ask other-token']);
    rig.user = null;
    await rig.prompt.check();
    await rig.prompt.check();
    expect(rig.steps.skip(3), ['end']);
    expect(rig.errors, isEmpty);
  });

  testWidgets(
    'one action is shown at a time, and a check asked for meanwhile follows '
    '[USSD-028]',
    (tester) async {
      final rig = _Rig()..queue.addAll([_action(), _action(_shown, 'ap-2')]);
      await rig.pump(tester);
      final first = rig.prompt.check();
      await tester.pumpAndSettle();
      final second = rig.prompt.check();
      await tester.pumpAndSettle();
      expect(find.text('Confirm'), findsOneWidget);
      await tester.tap(find.text('Confirm'));
      await tester.pumpAndSettle();
      expect(rig.steps.last, 'ask host-token');
      await tester.tap(find.text('Cancel'));
      await tester.pumpAndSettle();
      await Future.wait([first, second]);
      expect(rig.steps.last, 'decline ap-2 host-token');
      expect('${_action()}', isNot(contains('ETB')));
    },
  );
}
