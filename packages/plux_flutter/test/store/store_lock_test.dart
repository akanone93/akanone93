// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

import 'dart:io';
import 'dart:isolate';

import 'package:flutter_test/flutter_test.dart';
import 'package:plux_flutter/src/native/plux_native.dart';
import 'package:plux_flutter/src/store/store_lock.dart';

/// The token that holds the lock now, or zero.
int _holder() => nativeStoreLockSwap(0, 0);

/// Takes the lock over once and counts itself in and out of the change;
/// returns whether another isolate was inside at the same time.
bool _overlaps() {
  final lock = StoreLock(takeover: const Duration(milliseconds: 500));
  return lock.run(() {
    final mine = _holder();
    final until = Stopwatch()..start();
    while (until.elapsedMilliseconds < 10) {
      if (_holder() != mine) return true;
    }
    return false;
  });
}

/// Adds one to the number in the file at [path] [times] times.
void _count(String path, int times) {
  final lock = StoreLock();
  final file = File(path);
  for (var i = 0; i < times; i++) {
    lock.run(
      () => file.writeAsStringSync('${int.parse(file.readAsStringSync()) + 1}'),
    );
  }
}

void main() {
  tearDown(() {
    final left = _holder();
    if (left != 0) nativeStoreLockSwap(left, 0);
  });

  test('holds the process-wide lock for the change and returns its result [SYN-014]', () {
    final lock = StoreLock();
    final tokens = <int>{};
    for (var i = 0; i < 3; i++) {
      tokens.add(lock.run(_holder));
      expect(_holder(), 0);
    }
    expect(tokens, hasLength(3), reason: 'every change has its own token');
    expect(tokens.every((t) => t > 0), isTrue);
  });

  test('releases the lock when the change throws [SYN-014] [SYN-005]', () {
    expect(
      () => StoreLock().run<void>(() => throw StateError('x')),
      throwsStateError,
    );
    expect(_holder(), 0);
  });

  test('waits for a change that another isolate is making [SYN-014]', () async {
    expect(nativeStoreLockSwap(0, 7), 0);
    final waiting = Isolate.run(() => StoreLock().run(_holder));
    final early = await Future.any([
      waiting.then((_) => true),
      Future<bool>.delayed(const Duration(milliseconds: 200), () => false),
    ]);
    expect(early, isFalse, reason: 'the lock is held');
    expect(_holder(), 7);
    expect(nativeStoreLockSwap(7, 0), 7);
    expect(await waiting, isNot(anyOf(0, 7)));
    expect(_holder(), 0);
  });

  test(
    'isolates that change a file at the same time lose no change [SYN-014]',
    () async {
      const isolates = 4, times = 500;
      final dir = Directory.systemTemp.createTempSync('plux_lock');
      addTearDown(() => dir.deleteSync(recursive: true));
      final path = '${dir.path}/number';
      File(path).writeAsStringSync('0');
      await Future.wait([
        for (var i = 0; i < isolates; i++)
          Isolate.run(() => _count(path, times)),
      ]);
      expect(File(path).readAsStringSync(), '${isolates * times}');
    },
  );

  test('takes over the lock of an isolate killed inside its change, not before the wait is over [SYN-014] [SYN-005]', () {
    const abandoned = 7;
    expect(nativeStoreLockSwap(0, abandoned), 0);
    final waited = Stopwatch()..start();
    final token = StoreLock(takeover: const Duration(milliseconds: 100))
        .run(_holder);
    expect(waited.elapsedMilliseconds, greaterThanOrEqualTo(100));
    expect(token, isNot(anyOf(0, abandoned)));
    expect(_holder(), 0);
  });

  test(
    'only one of several waiters takes an abandoned lock over [SYN-014]',
    () async {
      expect(nativeStoreLockSwap(0, 7), 0);
      final overlapped = await Future.wait([
        for (var i = 0; i < 4; i++) Isolate.run(_overlaps),
      ]);
      expect(overlapped, everyElement(isFalse));
      expect(_holder(), 0);
    },
  );

  test(
    'a holder that lost the lock does not release the next one [SYN-014]',
    () {
      StoreLock().run(() {
        final mine = _holder();
        expect(nativeStoreLockSwap(mine, 7), mine);
      });
      expect(_holder(), 7);
    },
  );
}
