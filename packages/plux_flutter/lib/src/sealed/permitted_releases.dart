// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

/// The plugin releases that an application permits (SEC-036, ADR-0151): a
/// list that one of its roots signed. The Plux server passes it on and
/// cannot change it, so nobody at Plux alone can bring other code onto a
/// phone.
library;

import 'dart:convert';
import 'dart:typed_data';

import 'package:plux_flutter/src/sealed/key_document.dart';
import 'package:plux_flutter/src/verify/jcs.dart';

/// A checked list.
final class PermittedReleases {
  const PermittedReleases._(this.number, this._releases);

  /// Checks and reads [text].
  ///
  /// Throws [KeyDocumentRefused] with the first check that is not passed.
  factory PermittedReleases.read(
    String text, {
    required String label,
    required String application,
    required String environment,
    required Map<String, Uint8List> roots,
    required int lastNumber,
    required DateTime now,
  }) {
    Never refuse(KeyDocumentFault f) => throw KeyDocumentRefused(f);
    final payload = openSigned(text, type: '$label-releases', roots: roots);
    final Object? m;
    try {
      final read = utf8.decode(payload);
      m = jsonDecode(read);
      // Exactly one text for one list: canonical, no member twice.
      if (canonicalJson(m) != read) refuse(KeyDocumentFault.form);
    } on FormatException {
      refuse(KeyDocumentFault.form);
    }
    if (m
        case {
          'cell': final String cell,
          'end': final String end,
          'env': final String env,
          'number': final String number,
          'releases': final List<Object?> releases,
        }
        when m.length == 5) {
      if (cell != application || env != environment) {
        refuse(KeyDocumentFault.application);
      }
      if (!_whole.hasMatch(number) ||
          !_whole.hasMatch(end) ||
          !releases.every((r) => r is String && _release.hasMatch(r))) {
        refuse(KeyDocumentFault.form);
      }
      if (int.parse(number) < lastNumber) refuse(KeyDocumentFault.older);
      if (int.parse(end) <= now.millisecondsSinceEpoch) {
        refuse(KeyDocumentFault.ended);
      }
      return PermittedReleases._(int.parse(number), {...releases.cast()});
    }
    refuse(KeyDocumentFault.form);
  }

  static final _whole = RegExp(r'^(0|[1-9][0-9]{0,17})$');

  /// The plugin's key and the SHA-256 of its bundle, in hex.
  static final _release = RegExp(r'^[^ ]{1,128} [0-9a-f]{64}$');

  /// Its number, which only goes up.
  final int number;

  final Set<String> _releases;

  /// Whether the bundle of [plugin] with [hash], in hex, is permitted.
  bool permits(String plugin, String hash) =>
      _releases.contains('$plugin $hash');
}
