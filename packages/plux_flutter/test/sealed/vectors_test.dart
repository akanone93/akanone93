// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

// The vectors that the application's side is held to as well.
// Verifies: SEC-033, SEC-034.
library;

import 'dart:convert';
import 'dart:io';

import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:plux_flutter/src/sealed/hpke.dart';
import 'package:plux_flutter/src/sealed/key_document.dart';
import 'package:plux_flutter/src/sealed/permitted_releases.dart';
import 'package:plux_flutter/src/sealed/sealed_call.dart';
import 'package:plux_flutter/src/security/aead.dart';
import 'package:plux_flutter/src/security/software_keys.dart';

typedef _Json = Map<String, Object?>;

final _vectors = jsonDecode(
  File('../../schema/testdata/sealed/vectors.json').readAsStringSync(),
) as _Json;

String _text(_Json m, String name) => m[name]! as String;
Uint8List _bytes(Object? v) => base64Decode(v! as String);

String _compact(Object? v) {
  final m = v! as _Json;
  String part(List<int> b) => base64Url.encode(b).replaceAll('=', '');
  return [
    part(utf8.encode(_text(m, 'header'))),
    part(utf8.encode(_text(m, 'payload'))),
    part(_bytes(m['signature'])),
  ].join('.');
}

final class _Fixed implements Encapsulation {
  @override
  Future<Encapsulated> agree(Uint8List receiver) async => softwareEphemeral(
    receiver,
    scalar: BigInt.parse(_text(_vectors, 'ephemeralPrivate'), radix: 16),
  );
}

CallContent _content() {
  final m = _vectors['inner']! as _Json;
  return CallContent(
    pass: utf8.encode(_text(m, 'pass')),
    language: _text(m, 'language'),
    plugin: _text(m, 'plugin'),
    digest: _text(m, 'digest'),
    appVersion: _text(m, 'appVersion'),
    content: utf8.encode(_text(m, 'content')),
  );
}

Future<SealedCall> _seal() => SealedCall.seal(
  label: _text(_vectors, 'label'),
  application: _text(_vectors, 'application'),
  public: _bytes(_vectors['receiverPublic']),
  content: _content(),
  aead: const DartAead(),
  encapsulation: _Fixed(),
);

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();
  const aead = DartAead();

  test('a direct and a sealed call have the bytes of the vectors', () async {
    expect(_content().write(), _bytes(_vectors['direct']));
    expect((await _seal()).bytes, _bytes(_vectors['call']));
  });

  test('the answer, the refusal and the messages open', () async {
    final opener = (await _seal()).opener;
    final answer = _vectors['answer']! as _Json;
    final got = opener.open(aead, _bytes(answer['bytes']))!;
    expect(got.refused, isFalse);
    expect(utf8.decode(got.content), _text(answer, 'content'));
    expect(opener.open(aead, _bytes(_vectors['refusal']))!.refused, isTrue);
    final messages = _vectors['messages']! as List<Object?>;
    for (final (i, m) in messages.indexed) {
      expect(opener.openMessage(aead, i + 1, _bytes(m)), isNotNull);
      expect(opener.openMessage(aead, i + 2, _bytes(m)), isNull);
    }
  });

  test('every other answer is refused', () async {
    final opener = (await _seal()).opener;
    for (final v
        in (_vectors['refusedAnswers']! as List<Object?>).cast<_Json>()) {
      expect(
        opener.open(aead, _bytes(v['bytes'])),
        isNull,
        reason: _text(v, 'name'),
      );
    }
    expect(opener.open(aead, Uint8List(0)), isNull);
  });

  test('padding follows the steps', () {
    for (final v
        in (_vectors['padding']! as List<Object?>).cast<List<Object?>>()) {
      expect(paddedLength(v[0]! as int), v[1], reason: '${v[0]}');
    }
  });

  test('a context seals one message and prints no secret', () async {
    final c = await HpkeContext.create(
      _bytes(_vectors['receiverPublic']),
      Uint8List(0),
    );
    c.seal(aead, Uint8List(0), Uint8List(1));
    expect(() => c.seal(aead, Uint8List(0), Uint8List(1)), throwsStateError);
    expect('${c.exporter}', contains('redacted'));
    expect('${_content()}', contains('redacted'));
  });

  test('two calls with the same content share no byte of the key', () async {
    Future<Uint8List> once() async => (await SealedCall.seal(
      label: 'example',
      application: 'app_example',
      public: _bytes(_vectors['receiverPublic']),
      content: _content(),
      aead: aead,
    )).bytes;
    expect(await once(), isNot(await once()));
  });

  group('the platform agreement', () {
    const channel = MethodChannel('dev.plux/runtime');
    final messenger =
        TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger;
    final public = _bytes(_vectors['receiverPublic']);
    tearDown(() => messenger.setMockMethodCallHandler(channel, null));

    test('is used where there is one', () async {
      final own = softwareEphemeral(public);
      messenger.setMockMethodCallHandler(channel, (call) async {
        expect(call.method, 'keyEphemeralAgree');
        expect((call.arguments as Map)['peer'], public);
        return {'enc': own.enc, 'dh': own.dh};
      });
      final got = await const PlatformEncapsulation().agree(public);
      expect(got.enc, own.enc);
      expect(got.dh, own.dh);
    });

    test('a malformed reply or a point off the curve is refused', () async {
      messenger.setMockMethodCallHandler(
        channel,
        (_) async => {'enc': Uint8List(65), 'dh': Uint8List(32)},
      );
      await expectLater(
        const PlatformEncapsulation().agree(public),
        throwsStateError,
      );
      await expectLater(
        const PlatformEncapsulation().agree(Uint8List(65)),
        throwsArgumentError,
      );
    });
  });

  group('the list of permitted releases [SEC-036]', () {
    final d = _vectors['keyDocument']! as _Json;
    final lists = _vectors['releaseList']! as _Json;
    PermittedReleases read(Object? document) => PermittedReleases.read(
      _compact(document),
      label: 'example',
      application: 'app_example',
      environment: 'test',
      roots: {
        for (final e in (d['roots']! as _Json).entries) e.key: _bytes(e.value),
      },
      lastNumber: d['lastNumber']! as int,
      now: DateTime.fromMillisecondsSinceEpoch(d['now']! as int),
    );

    test('permits a bundle under its own plugin only', () {
      final list = read(lists['accepted']);
      final [plugin, hash] = (lists['permits']! as List).cast<String>();
      expect(list.number, 8);
      expect(list.permits(plugin, hash), isTrue);
      expect(list.permits('other', hash), isFalse);
      expect(list.permits(plugin, hash.replaceRange(0, 1, 'g')), isFalse);
    });

    for (final v in (lists['refused']! as List<Object?>).cast<_Json>()) {
      test('refused: ${v['name']}', () {
        expect(
          () => read(v['document']),
          throwsA(
            isA<KeyDocumentRefused>().having(
              (e) => e.fault.name,
              'fault',
              v['reason'],
            ),
          ),
        );
      });
    }
  });

  group('key document', () {
    final d = _vectors['keyDocument']! as _Json;
    KeyDocument read(String text) => KeyDocument.read(
      text,
      label: 'example',
      application: 'app_example',
      environment: 'test',
      roots: {
        for (final e in (d['roots']! as _Json).entries) e.key: _bytes(e.value),
      },
      lastNumber: d['lastNumber']! as int,
      now: DateTime.fromMillisecondsSinceEpoch(d['now']! as int),
    );

    test('the accepted one names the key of the calls', () {
      final document = read(_compact(d['accepted']));
      final key = document.key(
        KeyDocument.channel,
        DateTime.fromMillisecondsSinceEpoch(d['now']! as int),
      )!;
      expect(applicationKeyId(key.public), base64Url.decode('${d['keyId']}='));
    });

    for (final v in (d['refused']! as List<Object?>).cast<_Json>()) {
      test('refused: ${v['name']}', () {
        expect(
          () => read(_compact(v['document'])),
          throwsA(
            isA<KeyDocumentRefused>().having(
              (e) => e.fault.name,
              'fault',
              v['reason'],
            ),
          ),
        );
      });
    }

    test('text that is no document has a wrong form', () {
      for (final t in ['', 'a.b', 'a.b.c', '....', 'é.é.é', 'a' * 20000]) {
        expect(
          () => read(t),
          throwsA(
            isA<KeyDocumentRefused>().having(
              (e) => e.fault,
              'fault',
              KeyDocumentFault.form,
            ),
          ),
        );
      }
    });
  });
}
