// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

// The Dart client reads and writes the sample that Rust and TypeScript read and write too.
// A program without packages: it ends with a fault at the first thing that is wrong.

import 'dart:convert';
import 'dart:io';

import '../gen/errors.dart';

typedef Entry = Map<String, Object?>;

void check(bool holds, String what) {
  if (!holds) throw StateError(what);
}

bool same(Object? a, Object? b) => switch ((a, b)) {
  (final Map<String, Object?> a, final Map<String, Object?> b) =>
    a.length == b.length &&
        a.keys.every((key) => b.containsKey(key) && same(a[key], b[key])),
  (final List<Object?> a, final List<Object?> b) =>
    a.length == b.length &&
        Iterable<int>.generate(a.length).every((i) => same(a[i], b[i])),
  _ => a == b,
};

WalletError read(List<Entry> valid, String name) {
  final entry = valid.firstWhere((entry) => entry['name'] == name);
  final error = WalletError.read(entry['answer']);
  return error ?? (throw StateError('not read: $name'));
}

// Verifies: ARC-060, ARC-063.
void everyValidAnswerIsReadAndWrittenAgain(List<Entry> valid) {
  check(valid.isNotEmpty, 'no valid answers');
  for (final entry in valid) {
    final name = entry['name']! as String;
    final written = entry['written'] ?? entry['answer'];
    final again = jsonDecode(jsonEncode(read(valid, name).toJson()));
    check(same(again, written), 'written differently: $name');
  }
}

// Verifies: ARC-060, ARC-063.
void everyMalformedAnswerIsRefused(List<Entry> refused) {
  check(refused.isNotEmpty, 'no malformed answers');
  for (final entry in refused) {
    final error = WalletError.read(entry['answer']);
    check(error == null, 'not refused: ${entry['name']}');
  }
}

// Verifies: ARC-063.
void anUnknownOutcomeNamesItsMovement(List<Entry> valid) {
  final error = read(valid, 'unknown outcome');
  check(error.code == WalletErrorCode.connectorsOutcomeUnknown, 'wrong code');
  final movement = switch (error.retry) {
    WalletRetryReadState(:final movementId) => movementId,
    WalletRetryReadRecord() ||
    WalletRetryNo() ||
    WalletRetryAfter() ||
    WalletRetryNewIntention() => '',
  };
  check(movement.startsWith('mov_'), 'no movement');
}

// Verifies: ARC-063.
void anUnknownOutcomeOutsideAMovementNamesItsRecord(List<Entry> valid) {
  final record = switch (read(valid, 'unknown outcome of a record').retry) {
    WalletRetryReadRecord(:final recordId) => recordId,
    _ => '',
  };
  check(record.startsWith('crd_'), 'no record');
}

// Verifies: ARC-060.
void aCodeOfALaterReleaseIsNotTakenForAKnownOne(List<Entry> valid) {
  final error = read(valid, 'code and field of a later release');
  check(error.code == null && error.codeText == 'WLT-9999', 'wrong code');
}

void main() {
  final file = File.fromUri(Platform.script.resolve('../sample/errors.json'));
  final sample = jsonDecode(file.readAsStringSync()) as Entry;
  final valid = (sample['valid']! as List).cast<Entry>();
  final refused = (sample['refused']! as List).cast<Entry>();
  everyValidAnswerIsReadAndWrittenAgain(valid);
  everyMalformedAnswerIsRefused(refused);
  anUnknownOutcomeNamesItsMovement(valid);
  anUnknownOutcomeOutsideAMovementNamesItsRecord(valid);
  aCodeOfALaterReleaseIsNotTakenForAKnownOne(valid);
  stdout.writeln('${valid.length} answers read, ${refused.length} refused');
}
