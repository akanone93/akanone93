// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

import 'dart:convert';
import 'dart:io';
import 'dart:typed_data';

import 'package:flutter_test/flutter_test.dart';
import 'package:plux_flutter/src/errors/plux_exception.dart';
import 'package:plux_flutter/src/security/confirmation.dart';

typedef _Json = Map<String, Object?>;

// Written by the server's implementation (backend/internal/confirm).
final _vectors = jsonDecode(
  File('../../schema/testdata/confirmation/vectors.json').readAsStringSync(),
) as _Json;

List<_Json> _list(String key) => (_vectors[key]! as List).cast<_Json>();

ConfirmationContent _parse(String content) => ConfirmationContent.parse(
  utf8.encode(content),
  maxRows: _vectors['maxRows']! as int,
  maxBytes: _vectors['maxBytes']! as int,
);

final Matcher _refused = throwsA(
  isA<PluxException>().having(
    (e) => e.code,
    'code',
    PluxErrorCode.scaDynamicLinkingMismatch,
  ),
);

String _hex(List<int> bytes) =>
    bytes.map((b) => b.toRadixString(16).padLeft(2, '0')).join();

// Verifies: SEC-028.
void main() {
  test('accepts and refuses the contents the server does (SEC-028)', () {
    expect(_list('contents'), isNotEmpty);
    for (final v in _list('contents')) {
      final name = v['name']! as String;
      final content = v['content']! as String;
      if (v['ok']! as bool) {
        expect(_parse(content).words, v['words'], reason: name);
        expect(utf8.decode(_parse(content).bytes), content, reason: name);
      } else {
        expect(() => _parse(content), _refused, reason: name);
      }
    }
  });

  test('accepts and refuses the values the server does (SEC-028)', () {
    final types = <String>{};
    for (final v in _list('values')) {
      if (v['needsNormalForm'] == true) continue;
      final type = ConfirmationType.values.byName(v['type']! as String);
      types.add(type.name);
      expect(
        type.accepts(v['value']! as String),
        v['ok'],
        reason: '${type.name} ${jsonEncode(v['value'])}',
      );
    }
    expect(types, {for (final t in ConfirmationType.values) t.name});
  });

  test('makes the bytes that are signed (SEC-028)', () {
    for (final v in _list('evidence')) {
      final name = v['name']! as String;
      final content = _parse(v['content']! as String).bytes;
      final seen = jsonDecode(v['shown']! as String) as _Json;
      final shownBytes = confirmationShown(
        release: seen['release']! as String,
        language: seen['language']! as String,
        title: v['title']! as String,
        rows: [
          for (final row in (v['rows']! as List).cast<_Json>())
            (row['label']! as String, row['value']! as String),
        ],
      );
      expect(utf8.decode(shownBytes), v['shown'], reason: name);
      final challenge = base64Url.decode('${v['challenge']}=');
      if (v['purpose'] case final String purpose) {
        expect(
          confirmationChallenge(
            purpose: purpose,
            application: v['application']! as String,
            content: content,
          ),
          challenge,
          reason: name,
        );
      }
      final signed = confirmationSignedBytes(
        challenge: challenge,
        content: content,
        shown: shownBytes,
      );
      expect(_hex(signed), v['signedBytesHex'], reason: name);
      expect(confirmationSignedHash(signed), v['signedHash'], reason: name);
    }
  });

  test('signs nothing it cannot name (SEC-028)', () {
    expect(
      () => confirmationShown(
        release: '',
        language: 'en',
        title: 'T',
        rows: const [],
      ),
      _refused,
    );
    expect(
      () => confirmationSignedBytes(
        challenge: Uint8List(31),
        content: Uint8List(1),
        shown: Uint8List(1),
      ),
      _refused,
    );
  });

  test('prints nothing of what is confirmed (SEC-092)', () {
    final content = _parse(
      _list('contents').firstWhere((v) => v['name'] == 'three rows')['content']!
          as String,
    );
    expect('$content ${content.rows}', isNot(contains('Reports')));
  });
}
