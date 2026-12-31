// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

/// A person confirms "Delete archive" on the runtime's own sheet, and the
/// application checks the signature with nothing but the public key read on
/// the phone and its own knowledge.
library;

import 'dart:convert';
import 'dart:typed_data';

import 'package:crypto/crypto.dart';
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:http/http.dart' as http;
import 'package:http/testing.dart';
import 'package:plux_flutter/src/data/client.dart';
import 'package:plux_flutter/src/data/failure.dart';
import 'package:plux_flutter/src/data/gateway.dart';
import 'package:plux_flutter/src/data/services.dart';
import 'package:plux_flutter/src/data/spec.dart';
import 'package:plux_flutter/src/data/transport.dart';
import 'package:plux_flutter/src/errors/plux_exception.dart';
import 'package:plux_flutter/src/l10n/locale_controller.dart';
import 'package:plux_flutter/src/security/confirmation_guard.dart';
import 'package:plux_flutter/src/security/confirmation_sheet.dart';
import 'package:plux_flutter/src/security/content_authoriser.dart';
import 'package:plux_flutter/src/security/device_keys.dart';
import 'package:plux_flutter/src/security/p256.dart';
import 'package:plux_flutter/src/security/sca.dart';
import 'package:plux_flutter/src/security/software_keys.dart';

import '../security/confirmation_support.dart';

const _release =
    'sha256:0a1b2c3d4e5f60718293a4b5c6d7e8f90a1b2c3d4e5f60718293a4b5c6d7e8f9';
const _caller = DataCaller(
  pluginKey: 'archive',
  domains: ['api.archive.example'],
);

/// The screen, the server's challenges and the gateway of the test.
final class _Phone
    implements ConfirmationGuard, ChallengeSource, GatewayTransport {
  bool watching = false;
  final List<String> guard = [];
  final List<Uint8List> challenged = [];
  final List<GatewayRequest> gateway = [];
  List<DisplayedValue> displayed = const [];

  @override
  Future<void> start() async => guard.add('start');

  @override
  Future<void> stop() async => guard.add('stop');

  @override
  Future<bool> watched() async => watching;

  @override
  Future<TransactionChallenge> challenge({
    required String dataSource,
    required String operation,
    required Uint8List summaryJcs,
  }) async {
    challenged.add(summaryJcs);
    return TransactionChallenge(
      id: 'ch-1',
      bytes: Uint8List.fromList(List.generate(32, (i) => i)),
      expiresAt: DateTime.utc(2100),
      displayed: displayed,
    );
  }

  @override
  Future<bool> ensureEnrolled() async => true;

  @override
  Future<DataResponse> call(GatewayRequest request) async {
    gateway.add(request);
    return const DataResponse(200, {'ok': true}, 2);
  }

  @override
  Object? noSuchMethod(Invocation invocation) => super.noSuchMethod(invocation);
}

/// What the application does before it acts: rebuild, recompute, compare.
bool _applicationAccepts(
  Map<String, Object?> evidence,
  EcPublicKey key, {
  String? content,
  String release = _release,
  String language = 'en',
}) {
  Uint8List bytes(String member) =>
      base64Url.decode(base64Url.normalize(evidence[member]! as String));
  final mine = utf8.encode(content ?? contentText(archiveContent));
  if (evidence['content'] != utf8.decode(mine)) return false;
  final shown = evidence['shown']! as String;
  final said = jsonDecode(shown) as Map<String, Object?>;
  if (said['release'] != release || said['language'] != language) return false;
  final challenge = sha256.convert([
    ...utf8.encode('archive.confirmation.v1'),
    0,
    ...utf8.encode('archive-test'),
    0,
    ...mine,
  ]).bytes;
  if (base64Url.encode(challenge) != base64Url.encode(bytes('challenge'))) {
    return false;
  }
  return evidence['key'] == key.thumbprint &&
      p256Verify(
        [4, ...key.x, ...key.y],
        [
          ...challenge,
          ...sha256.convert(mine).bytes,
          ...sha256.convert(utf8.encode(shown)).bytes,
        ],
        bytes('signature'),
      );
}

// Verifies: SEC-028, SEC-027.
void main() {
  late _Phone phone;
  late SoftwareScaKeys keys;
  late List<http.Request> sent;
  late List<int> answers;
  late PluxLocaleState locale;
  late BuildContext screen;
  late DateTime now;

  setUp(() {
    phone = _Phone();
    keys = SoftwareScaKeys();
    sent = [];
    answers = [];
    locale = localeState('en');
    now = DateTime.utc(2027);
  });

  Future<void> pump(
    WidgetTester tester, {
    Size size = const Size(400, 800),
    double scale = 1,
  }) async {
    tester.view
      ..physicalSize = size
      ..devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    await tester.pumpWidget(
      MaterialApp(
        builder: (context, child) => MediaQuery(
          data: MediaQuery.of(context)
              .copyWith(textScaler: TextScaler.linear(scale)),
          child: child!,
        ),
        home: Builder(
          builder: (c) {
            screen = c;
            return const Scaffold();
          },
        ),
      ),
    );
  }

  DataClient client({
    PluxConfirmationIdentity? identity = const PluxConfirmationIdentity(
      purpose: 'archive.confirmation.v1',
      application: 'archive-test',
    ),
  }) => DataServices(
    transport: ClientTransport(
      MockClient((r) async {
        sent.add(r);
        return http.Response(
          '{"ok":true}',
          answers.isEmpty ? 200 : answers.removeAt(0),
        );
      }),
    ),
    authDelegate: () => null,
    environment: 'production',
    record: (name, {fields = const {}, route = '', pluginKey = ''}) {},
    report: (_) {},
    gateway: phone,
    allowDirect: () => true,
    contentAuthoriser: ScaContentAuthoriser(
      challenges: phone,
      keys: keys,
      signer: keys,
      confirmer: SheetContentConfirmer(guard: phone),
      alias: 'sca',
      context: () => screen,
      locale: () => locale,
      limits: () => (rows: 12, bytes: 8192),
      identity: identity,
      clock: () => now,
    ),
  ).client;

  DataSourceSpec source({
    DataRoute route = DataRoute.direct,
    Map<String, Object?> change = const {},
  }) => DataSourceSpec(
    id: 'archive-id',
    name: 'archive',
    kind: DataKind.rest,
    type: 'json',
    route: route,
    release: _release,
    confirmation: archiveSpec(change),
    baseUrls: const {'production': 'https://api.archive.example'},
    operations: const {
      'delete': OperationSpec(name: 'delete', path: '/deletions', auth: false),
      'read': OperationSpec(
        name: 'read',
        method: 'GET',
        path: '/archives',
        auth: false,
      ),
      'byPath': OperationSpec(
        name: 'byPath',
        path: '/deletions/{content}',
        auth: false,
      ),
    },
  );

  Future<Object?> run(
    DataSourceSpec spec, {
    String operation = 'delete',
    Map<String, Object?>? input,
    PluxConfirmationIdentity? identity = const PluxConfirmationIdentity(
      purpose: 'archive.confirmation.v1',
      application: 'archive-test',
    ),
  }) => client(identity: identity)
      .call(
        spec,
        spec.operations[operation]!,
        _caller,
        input ?? {'content': contentText(archiveContent)},
      )
      .then<Object?>((v) => v, onError: (Object e) => e);

  Matcher fails(PluxErrorCode code) =>
      isA<DataFailure>().having((f) => f.code, 'code', code);

  for (final (tag, title, value, button) in [
    ('en', 'Delete archive', 'In use', 'Confirm'),
    ('ar', 'حذف الأرشيف', 'قيد الاستخدام', 'تأكيد'),
  ]) {
    testWidgets('confirms in $tag, and the application checks it alone', (
      tester,
    ) async {
      locale = localeState(tag);
      await pump(tester);
      final result = run(source());
      await tester.pumpAndSettle();
      expect(find.text(title), findsOneWidget);
      expect(find.text(value), findsOneWidget);
      expect(
        Directionality.of(tester.element(find.text(title))),
        tag == 'ar' ? TextDirection.rtl : TextDirection.ltr,
      );
      await tester.tap(find.byType(FilledButton));
      await tester.pumpAndSettle();
      expect(await result, {'ok': true});
      expect(phone.guard, ['start', 'stop']);
      expect(phone.challenged, isEmpty, reason: 'the server takes no part');

      final body = jsonDecode(sent.single.body) as Map<String, Object?>;
      final evidence = body['evidence']! as Map<String, Object?>;
      final key = (await keys.confirmationKey('sca'))!;
      bool accepts({
        Map<String, Object?> change = const {},
        String? content,
        String release = _release,
        String? language,
      }) => _applicationAccepts(
        {...evidence, ...change},
        key.publicKey,
        content: content,
        release: release,
        language: language ?? tag,
      );
      expect(accepts(), isTrue);

      // One changed byte of the content, the language or the release.
      final other = contentText(archiveContent).replaceFirst('1284', '1285');
      expect(accepts(content: other), isFalse);
      expect(accepts(content: other, change: {'content': other}), isFalse);
      final shown = evidence['shown']! as String;
      final otherTag = tag == 'en' ? 'ar' : 'en';
      expect(
        accepts(
          language: otherTag,
          change: {
            'shown': shown.replaceFirst(
              '"language":"$tag"',
              '"language":"$otherTag"',
            ),
          },
        ),
        isFalse,
      );
      final otherRelease = _release.replaceFirst('0a1b', '0a1c');
      expect(
        accepts(
          release: otherRelease,
          change: {'shown': shown.replaceFirst(_release, otherRelease)},
        ),
        isFalse,
      );
      expect(button, isNotEmpty);
    });
  }

  testWidgets('opens the button only after the last line was visible', (
    tester,
  ) async {
    await pump(tester, size: const Size(320, 420), scale: 2);
    final result = run(source());
    await tester.pumpAndSettle();
    FilledButton button() => tester.widget(find.byType(FilledButton));
    expect(button().onPressed, isNull);
    expect(find.text('Read to the end to confirm'), findsOneWidget);
    await tester.drag(
      find.byType(SingleChildScrollView).last,
      const Offset(0, -2000),
    );
    await tester.pumpAndSettle();
    expect(button().onPressed, isNotNull);
    expect(tester.takeException(), isNull);
    await tester.tap(find.text('Cancel'));
    await tester.pumpAndSettle();
    expect(await result, fails(PluxErrorCode.actionCancelled));
    expect(sent, isEmpty);
  });

  testWidgets('warns once while somebody may watch, then lets confirm', (
    tester,
  ) async {
    await pump(tester);
    final result = run(source());
    await tester.pumpAndSettle();
    phone.watching = true;
    await tester.tap(find.byType(FilledButton));
    await tester.pump();
    expect(find.textContaining('Another app may see'), findsOneWidget);
    expect(sent, isEmpty);
    await tester.tap(find.byType(FilledButton));
    await tester.pumpAndSettle();
    expect(await result, {'ok': true});
  });

  testWidgets('refuses while somebody may watch, where it is asked to', (
    tester,
  ) async {
    phone.watching = true;
    await pump(tester);
    final result = run(source(change: {'obscured': 'refuse'}));
    await tester.pumpAndSettle();
    expect(
      tester.widget<FilledButton>(find.byType(FilledButton)).onPressed,
      isNull,
    );
    phone.watching = false;
    await tester.pump(const Duration(seconds: 1));
    await tester.pumpAndSettle();
    await tester.tap(find.byType(FilledButton));
    await tester.pumpAndSettle();
    expect(await result, {'ok': true});
  });

  testWidgets('has the server check its own challenge through the gateway', (
    tester,
  ) async {
    await pump(tester);
    final spec = source(
      route: DataRoute.plux,
      change: {'challenge': null, 'verify': null, 'evidence': null},
    );
    final result = run(spec);
    await tester.pumpAndSettle();
    await tester.tap(find.byType(FilledButton));
    await tester.pumpAndSettle();
    expect(await result, {'ok': true});
    final content = utf8.encode(contentText(archiveContent));
    expect(phone.challenged.single, content);
    final request = phone.gateway.single;
    expect(jsonDecode(utf8.decode(request.body!)), {
      'content': utf8.decode(content),
    });
    final proof = request.content!;
    final key = (await keys.confirmationKey('sca'))!.publicKey;
    expect(proof.challengeId, 'ch-1');
    expect(
      p256Verify(
        [4, ...key.x, ...key.y],
        [
          for (var i = 0; i < 32; i++) i,
          ...sha256.convert(content).bytes,
          ...sha256.convert(proof.shown).bytes,
        ],
        proof.signature,
      ),
      isTrue,
    );

    phone.displayed = const [DisplayedValue('Owner', 'somebody')];
    expect(
      await run(spec),
      fails(PluxErrorCode.scaDynamicLinkingMismatch),
      reason: 'the server cannot add what the person does not sign',
    );
  });

  testWidgets('asks for nothing it could not show or send', (tester) async {
    await pump(tester);
    const mismatch = PluxErrorCode.scaDynamicLinkingMismatch;
    final text = contentText(archiveContent);
    expect(await run(source(), input: {}), fails(mismatch));
    expect(await run(source(), input: {'content': '$text '}), fails(mismatch));
    expect(
      await run(source(), input: {'content': text, 'evidence': 'mine'}),
      fails(mismatch),
      reason: 'a plugin cannot bring its own evidence',
    );
    expect(await run(source(), operation: 'byPath'), fails(mismatch));
    expect(await run(source(), identity: null), fails(mismatch));
    locale = localeState('de');
    expect(await run(source()), fails(mismatch));
    locale = localeState('en');
    now = DateTime.utc(2099, 12, 31, 12);
    expect(await run(source()), fails(PluxErrorCode.scaChallengeInvalid));
    expect(find.byType(FilledButton), findsNothing);
    expect(sent, isEmpty);

    expect(await run(source(), operation: 'read', input: {}), {'ok': true});
  });

  testWidgets('does not open a second sheet above the first', (tester) async {
    await pump(tester);
    final service = client();
    final spec = source();
    Future<Object?> once() => service
        .call(spec, spec.operations['delete']!, _caller, {
          'content': contentText(archiveContent),
        })
        .then<Object?>((v) => v, onError: (Object e) => e);
    final first = once();
    await tester.pumpAndSettle();
    expect(await once(), fails(PluxErrorCode.actionCancelled));
    await tester.tap(find.byType(FilledButton));
    await tester.pumpAndSettle();
    expect(await first, {'ok': true});
    expect(sent, hasLength(1));
  });
}
