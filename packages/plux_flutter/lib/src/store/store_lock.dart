// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

/// The lock under which a release store changes its pointer (SYN-014).
///
/// Background sync runs in the app's own process, in a second Flutter engine
/// with its own release store on the same directory. The two share no Dart
/// memory, and a `dart:io` file lock does not keep one part of a process
/// from another, so the lock is one number in `plux_native`, which the
/// process loads once. It is held for one short synchronous change, unlike
/// the sync lock, which a whole sync holds and a control check does not
/// wait for.
library;

import 'dart:io';
import 'dart:math';

import 'package:plux_flutter/src/native/plux_native.dart';

/// Sets the lock's number to `desired` if it is `expected`, as one atomic
/// step, and returns what it was before.
typedef LockSwap = int Function(int expected, int desired);

/// Runs changes one at a time across every isolate and engine of the process.
final class StoreLock {
  /// Creates a handle on the process's one lock, which looks every [poll]
  /// whether the lock is free and takes over a lock that one holder has kept
  /// for [takeover]. Only a plain `dart` process, which has no native library
  /// and one isolate, passes a [swap] of its own.
  StoreLock({
    this.poll = const Duration(milliseconds: 2),
    this.takeover = const Duration(seconds: 10),
    LockSwap swap = nativeStoreLockSwap,
  }) : _swap = swap; // ignore: prefer_initializing_formals

  /// The pause between two attempts.
  final Duration poll;

  /// How long one holder may keep the lock. A change takes milliseconds, so
  /// a holder that is still there after this long is an isolate that was
  /// killed inside its change.
  final Duration takeover;

  final LockSwap _swap;
  final Random _random = Random.secure();

  /// Runs [change] while holding the lock, and releases it whether [change]
  /// returns or throws. Blocks the isolate until the lock is free, so it
  /// belongs on the sync isolate. It is not reentrant.
  T run<T>(T Function() change) {
    final token = _acquire();
    try {
      return change();
    } finally {
      // A lock that was taken over belongs to another holder and stays.
      _swap(token, 0);
    }
  }

  int _acquire() {
    final mine = _newToken();
    // The wait is counted in attempts, not read from a clock: the system can
    // freeze the whole process inside a change, and the time it was frozen
    // must not count against the holder.
    final patience = takeover.inMicroseconds ~/ poll.inMicroseconds;
    var holder = _swap(0, mine);
    var attempts = 0;
    while (holder != 0) {
      if (attempts >= patience) {
        // Only one waiter's swap finds the abandoned token.
        final found = _swap(holder, mine);
        if (found == holder) return mine;
      }
      sleep(poll);
      final now = _swap(0, mine);
      attempts = now == holder ? attempts + 1 : 0;
      holder = now;
    }
    return mine;
  }

  /// A new token for every change, so that a waiter can tell one long change
  /// from many short ones.
  int _newToken() {
    while (true) {
      final token = (_random.nextInt(1 << 31) << 32) | _random.nextInt(1 << 32);
      if (token != 0) return token;
    }
  }
}
