// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

/// One store directory shared by several [ReleaseStore]s, as the foreground
/// runtime and background sync share it (SYN-014).
library;

import 'dart:io';
import 'dart:isolate';

import 'package:flutter_test/flutter_test.dart';
import 'package:plux_flutter/src/native/plux_native.dart';
import 'package:plux_flutter/src/store/directory_sync.dart';
import 'package:plux_flutter/src/store/metadata_state.dart';
import 'package:plux_flutter/src/store/release_store.dart';
import 'package:plux_flutter/src/verify/update_metadata.dart';

import 'store_test_support.dart';

/// Thrown by a step hook to stop a change at that step.
final class _Crash implements Exception {}

/// Adds one to the highest accepted sequence [times] times, on the calling
/// isolate, in a store of its own.
void _count(String root, int times) {
  final store = ReleaseStore.open(root);
  for (var i = 0; i < times; i++) {
    store.exclusively(
      () => store.accept(store.pointer.highestAccepted + 1, '"$i"'),
    );
  }
}

/// Raises the control document's version floor by one [times] times.
void _raise(String root, int times) {
  final releases = ReleaseStore.open(root);
  final store = MetadataStore(root, exclusively: releases.exclusively);
  for (var i = 0; i < times; i++) {
    store.update(
      (latest) => latest.copyWith(
        floor: latest.floor.raisedTo(
          MetadataFloor(control: latest.floor.control + 1),
        ),
      ),
    );
  }
}

void main() {
  late String root;
  setUp(() => root = Directory.systemTemp.createTempSync('plux_shared').path);
  tearDown(() => Directory(root).deleteSync(recursive: true));

  ReleaseStore open({StepHook? onStep}) =>
      ReleaseStore.open(root, syncDirectory: syncDirectory, onStep: onStep);

  /// Releases 1 and 2 installed: 2 is active, 1 the last known good.
  void installTwo() {
    final store = open();
    for (var s = 1; s <= 2; s++) {
      writeRelease(store, s);
      store
        ..accept(s, '"$s"')
        ..activate();
    }
  }

  test('a rollback survives a sync that opened the store before it [SYN-014] [REL-006]', () {
    installTwo();
    final foreground = open(), background = open();
    expect(foreground.rollbackTo(1), isTrue);

    background.accept(3, '"3"');
    var stored = open().pointer;
    expect(stored.active, 1);
    expect(stored.pinned, 1);
    expect(stored.rejected, isNull);
    expect(stored.highestAccepted, 3);

    writeRelease(background, 3);
    stored = open().pointer;
    expect(stored.active, 1);
    expect(stored.rejected, isNull);
    expect(stored.staged, 3);
    expect(background.pointer.active, 1);
    expect(checkComplete(root), 1);
  });

  test(
    'a release staged by one store is activated by another [SYN-014] [SYN-005]',
    () {
      installTwo();
      final foreground = open(), background = open();
      writeRelease(background, 3);
      foreground
        ..collectGarbage()
        ..markHealthy()
        ..activate();
      expect(open().pointer.active, 3);
      expect(open().pointer.lastKnownGood, 2);
      expect(checkComplete(root), 3);
    },
  );

  test('isolates that change the pointer at the same time lose no change [SYN-014] [SYN-005]', () async {
    // Every change is four fsyncs, slow on a busy disk; store_lock_test.dart
    // contends for the lock many more times.
    const isolates = 4, times = 60;
    final path = root;
    await Future.wait([
      for (var i = 0; i < isolates; i++) Isolate.run(() => _count(path, times)),
    ]);
    expect(open().pointer.highestAccepted, isolates * times);
  }, timeout: const Timeout(Duration(minutes: 2)));

  test('isolates that raise a metadata version at the same time lose no '
      'version [SEC-050] [SYN-014]', () async {
    const isolates = 4, times = 50;
    final path = root;
    await Future.wait([
      for (var i = 0; i < isolates; i++) Isolate.run(() => _raise(path, times)),
    ]);
    expect(MetadataStore(root).read().floor.control, isolates * times);
  }, timeout: const Timeout(Duration(minutes: 2)));

  test('a change that crashes at a durable step lets the next store change the pointer [SYN-014] [SYN-005]', () {
    installTwo();
    for (final step in ['pointer.written', 'pointer.renamed']) {
      final crashing = open(
        onStep: (s) {
          if (s == step) throw _Crash();
        },
      );
      expect(
        () => crashing.accept(3, '"3"'),
        throwsA(isA<_Crash>()),
        reason: step,
      );
      expect(nativeStoreLockSwap(0, 0), 0, reason: '$step: the lock is free');
    }
    final next = open()..accept(4, '"4"');
    expect(next.pointer.highestAccepted, 4);
    expect(next.pointer.active, 2);
  });

  test('a store nests its changes and reads the pointer once for them [SYN-014] [SYN-005]', () {
    installTwo();
    final store = open();
    open().accept(7, '"7"');
    final seen = store.exclusively(() {
      final outer = store.pointer;
      store.exclusively(() => expect(store.pointer, same(outer)));
      expect(nativeStoreLockSwap(0, 0), isNot(0), reason: 'still held');
      store.accept(8, '"8"');
      expect(nativeStoreLockSwap(0, 0), isNot(0), reason: 'still held');
      return outer.highestAccepted;
    });
    expect(seen, 7);
    expect(nativeStoreLockSwap(0, 0), 0);
    expect(open().pointer.highestAccepted, 8);
  });

  test('a missing or corrupt pointer file is the empty store for the next change [SYN-005]', () {
    installTwo();
    final store = open();
    File('$root/state').writeAsStringSync('torn');
    expect(store.exclusively(() => store.pointer.active), isNull);
    installTwo();
    File('$root/state').deleteSync();
    expect(store.exclusively(() => store.pointer.active), isNull);
  });

  test(
    'refuses an asynchronous change, which would outlive the lock [SYN-014]',
    () {
      final store = open();
      expect(
        () => store.exclusively(() async {}),
        throwsA(isA<AssertionError>()),
      );
      expect(nativeStoreLockSwap(0, 0), 0);
    },
  );
}
