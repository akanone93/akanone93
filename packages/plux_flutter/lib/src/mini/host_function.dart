// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

/// The functions a host offers to mini apps (HST-020, CR-0008, ADR-0157).
library;

import 'dart:async';
import 'dart:collection';

import 'package:flutter/widgets.dart';
import 'package:plux_flutter/src/actions/action_error.dart';
import 'package:plux_flutter/src/errors/plux_exception.dart';
import 'package:plux_flutter/src/mini/value_schema.dart';
import 'package:plux_flutter/src/native_catalogue/registration.dart';

/// One call of a host function by a mini app.
final class PluxHostCall {
  /// Creates the call.
  const PluxHostCall({
    required this.miniApp,
    required this.miniAppName,
    required this.input,
    this.context,
  });

  /// The identifier of the mini app that calls.
  final String miniApp;

  /// Its name, as the host gave it.
  final String miniAppName;

  /// The input, which fits the function's schema.
  final Map<String, Object?> input;

  /// Of a function that presents a page: the context of the host's page,
  /// which lies above the mini app.
  final BuildContext? context;
}

/// A function the host offers to mini apps under a name. The runtime checks
/// who calls, how often and with what; what the function does it does not
/// know.
final class PluxHostFunction {
  /// Creates a function that shows nothing.
  PluxHostFunction({
    required Map<String, Object?> input,
    required Map<String, Object?> output,
    required FutureOr<Object?> Function(PluxHostCall call) this.handler,
    this.permission = '',
    this.calls = 30,
    this.per = const Duration(minutes: 1),
  }) : input = ValueSchema(input),
       output = ValueSchema(output),
       page = null {
    _bounded();
  }

  /// Creates a function that shows a page of the host above the mini app.
  /// The page closes with `Navigator.pop(context, output)`; one that is
  /// closed without an output cancels the call.
  PluxHostFunction.presents({
    required Map<String, Object?> input,
    required Map<String, Object?> output,
    required Widget Function(PluxHostCall call) this.page,
    this.permission = '',
    this.calls = 30,
    this.per = const Duration(minutes: 1),
  }) : input = ValueSchema(input),
       output = ValueSchema(output),
       handler = null {
    _bounded();
  }

  void _bounded() {
    if (calls < 1 || per <= Duration.zero) {
      throw ArgumentError('a host function needs a rate of at least one call');
    }
  }

  /// What the function takes.
  final ValueSchema input;

  /// What it gives back.
  final ValueSchema output;

  /// The permission a mini app needs, which the host's `allows` decides on.
  final String permission;

  /// The most calls of one mini app within [per].
  final int calls;

  /// The time over which [calls] are counted.
  final Duration per;

  /// Runs the function, or null for one that presents a page.
  final FutureOr<Object?> Function(PluxHostCall call)? handler;

  /// Builds the page, or null for a function that shows nothing.
  final Widget Function(PluxHostCall call)? page;
}

/// What a mini app reaches host functions through: every call is checked in
/// the same order, and one that is refused never reaches the host's code.
final class HostFunctionGate {
  /// Creates the gate of one mini app.
  HostFunctionGate({
    required this.miniApp,
    required this.miniAppName,
    required this.functions,
    required this.allows,
    required this.present,
    this._clock = DateTime.now,
  });

  /// The mini app's identifier.
  final String miniApp;

  /// Its name.
  final String miniAppName;

  /// The functions, by name.
  final Map<String, PluxHostFunction> functions;

  /// The host's decision whether the mini app may call a function now.
  final Future<bool> Function(String function, String permission) allows;

  /// Shows a page of the host above the mini app.
  final Future<Object?> Function(Widget Function(BuildContext context) page)
  present;

  final DateTime Function() _clock;
  final Map<String, Queue<DateTime>> _recent = {};
  bool _closed = false;

  /// The functions as the runtime of the mini app calls them.
  late final Map<String, PluxNativeAction<Object?, Object?>> actions = {
    for (final name in functions.keys)
      name: PluxNativeAction<Object?, Object?>(
        input: (json) => json,
        handler: (json) => call(name, json! as Map<String, Object?>),
      ),
  };

  /// Refuses every later call, also the answer of one that runs.
  void close() => _closed = true;

  /// Calls function [name] with [input].
  Future<Object?> call(String name, Map<String, Object?> input) async {
    final f = functions[name];
    if (f == null) {
      throw ActionError(
        ActionErrorKind.custom,
        PluxErrorCode.nativeActionNotRegistered,
        'the host offers no function "$name"',
      );
    }
    _open();
    // Counted before anything else, so that refused calls are limited too.
    _count(name, f);
    if (f.input.check(input) case final wrong?) {
      throw ActionError.validation('host function $name: $wrong');
    }
    if (!await allows(name, f.permission)) {
      throw ActionError(
        ActionErrorKind.permission,
        PluxErrorCode.functionCapabilityDenied,
        'the host does not let this mini app call "$name"',
      );
    }
    _open();
    PluxHostCall made([BuildContext? context]) => PluxHostCall(
      miniApp: miniApp,
      miniAppName: miniAppName,
      input: input,
      context: context,
    );
    final page = f.page;
    final Object? out;
    if (page == null) {
      out = await f.handler!(made());
    } else {
      out = await present((context) => page(made(context)));
      if (out == null && f.output.check(null) != null) {
        throw const ActionError.cancelled('the page of the host was closed');
      }
    }
    _open();
    if (f.output.check(out) != null) {
      // The host's own mistake: the mini app gets no part of the answer.
      throw ActionError(
        ActionErrorKind.custom,
        PluxErrorCode.hostCodeFailed,
        'the answer of host function $name does not fit its schema',
      );
    }
    return out;
  }

  void _open() {
    if (_closed) throw const ActionError.cancelled('the mini app is closed');
  }

  void _count(String name, PluxHostFunction f) {
    final now = _clock();
    final recent = _recent.putIfAbsent(name, Queue.new);
    while (recent.isNotEmpty && now.difference(recent.first) >= f.per) {
      recent.removeFirst();
    }
    if (recent.length >= f.calls) {
      throw ActionError(
        ActionErrorKind.custom,
        PluxErrorCode.functionRateLimited,
        'host function $name is called too often',
      );
    }
    recent.add(now);
  }
}
