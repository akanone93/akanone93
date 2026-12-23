// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

/// The kept dev bundles of the Plux Dev app (`DEV-004`, ADR-0118).
///
/// Per app, the last dev bundle set the phone applied stays on the phone
/// after the session ends, under `<storeRoot>/dev-session/kept`:
///
/// - `set`, a sealed record of the signed dev manifest exactly as received,
///   its sequence, when the phone received and verified it, and the hashes
///   of the bundles it names;
/// - `bundles/<hash>`, a sealed record of each bundle container;
/// - `about.json`, in the clear, what the app list shows: the app, its
///   environment and channel, its name, the sequence and when the set was
///   last updated. Nothing in it is trusted: opening a set verifies it again.
///
/// Records are in the format of the encrypted local stores (ADR-0058),
/// AES-256-GCM bound to the app and to the record's name, under a 256-bit
/// data key made on the phone for that app and held by the platform's secret
/// store. The asset files the bundles index stay in the overlay's store, in
/// the clear, as a confidential release's assets do (`SEC-053`).
///
/// Writing and reading run on a background isolate (L-6); the data key is
/// read on the UI isolate, where the platform's secret store answers.
/// Everything here sits behind `kPluxDevtools`.
library;

import 'dart:convert';
import 'dart:io';
import 'dart:math';

import 'package:flutter/foundation.dart';
import 'package:plux_flutter/src/errors/plux_exception.dart';
import 'package:plux_flutter/src/security/platform_aead.dart';
import 'package:plux_flutter/src/security/record_cipher.dart';
import 'package:plux_flutter/src/store/kv_store.dart';

/// The directory of the session overlay inside the store root.
const String devOverlayDirectory = 'dev-session';

/// The directory of the kept set inside the overlay's.
const String devKeptDirectory = 'kept';

/// The length of a kept set's data key, in bytes.
const int _keyLength = 32;

/// The name of the secret that holds the data key of the kept set of
/// [appId] in [environment]: one per app and environment, as the runtime's
/// other data keys.
String devKeptKeyName(String appId, String environment) =>
    'dk-dev-kept.${_safe(appId)}.${_safe(environment)}'.toLowerCase();

String _safe(String s) => s.replaceAll(RegExp('[^A-Za-z0-9._-]'), '_');

/// An app whose last dev bundles the Dev app keeps, as its kept set
/// describes itself; for the app list only (ADR-0118).
@immutable
final class PluxKeptDevApp {
  /// Creates the description.
  const PluxKeptDevApp({
    required this.appId,
    required this.environment,
    required this.channel,
    required this.name,
    required this.sequence,
    required this.updatedAt,
  });

  /// The app.
  final String appId;

  /// The environment the dev bundles were signed for.
  final String environment;

  /// The channel.
  final String channel;

  /// The app's name, as the Dev app knew it when it kept the set.
  final String name;

  /// The kept dev bundle's number in its session's sequence space.
  final int sequence;

  /// When the kept set was last updated.
  final DateTime updatedAt;

  static PluxKeptDevApp? _fromJson(Object? json) {
    if (json is! Map<String, Object?>) return null;
    final (app, env, channel, name, seq, at) = (
      json['app'],
      json['environment'],
      json['channel'],
      json['name'],
      json['sequence'],
      json['updatedAt'],
    );
    if (app is! String || env is! String || channel is! String) return null;
    if (seq is! int || at is! String) return null;
    final updated = DateTime.tryParse(at);
    if (updated == null) return null;
    return PluxKeptDevApp(
      appId: app,
      environment: env,
      channel: channel,
      name: name is String && name.isNotEmpty ? name : app,
      sequence: seq,
      updatedAt: updated,
    );
  }

  Map<String, Object?> _toJson() => {
    'app': appId,
    'environment': environment,
    'channel': channel,
    'name': name,
    'sequence': sequence,
    'updatedAt': updatedAt.toUtc().toIso8601String(),
  };
}

/// The data key of a kept set: the one [secrets] holds under [name], or,
/// with [create], a new one it then holds; null when there is none.
Future<Uint8List?> devKeptKey(
  SecretStore secrets,
  String name, {
  required bool create,
  Random? random,
}) async {
  final stored = await secrets.read(name);
  if (stored != null) {
    try {
      final key = base64.decode(stored);
      if (key.length == _keyLength) return key;
    } on FormatException {
      // Not a key: a new one replaces it, and the old set no longer opens.
    }
  }
  if (!create) return null;
  final r = random ?? Random.secure();
  final key = Uint8List.fromList([
    for (var i = 0; i < _keyLength; i++) r.nextInt(256),
  ]);
  await secrets.write(name, base64.encode(key));
  return key;
}

/// What keeping writes; every field can be sent to a background isolate.
@immutable
final class DevKeptWrite {
  /// Creates the write.
  const DevKeptWrite({
    required this.overlayRoot,
    required this.key,
    required this.about,
    required this.envelope,
    required this.receivedAt,
    required this.bundles,
  });

  /// The overlay's directory, whose store holds the plain bundles.
  final String overlayRoot;

  /// The data key.
  final Uint8List key;

  /// The app, its name, the sequence and the time of the update.
  final PluxKeptDevApp about;

  /// The signed dev manifest, as received.
  final Uint8List envelope;

  /// When the phone received and verified it.
  final DateTime receivedAt;

  /// The hashes of the bundles the manifest names, in the overlay's store.
  final List<String> bundles;
}

/// A kept set, opened: the manifest as received and the plain bundles.
@immutable
final class DevKeptSet {
  /// Creates the set.
  const DevKeptSet({
    required this.sequence,
    required this.envelope,
    required this.receivedAt,
    required this.bundles,
  });

  /// The sequence the set record names.
  final int sequence;

  /// The signed dev manifest, as received; not yet verified.
  final Uint8List envelope;

  /// When the phone received and verified it.
  final DateTime receivedAt;

  /// The bundles by hash; not yet verified.
  final Map<String, Uint8List> bundles;
}

/// The additional data every record of [about]'s kept set is bound to.
String _label(PluxKeptDevApp about) =>
    _labelOf(about.appId, about.environment, about.channel);

String _labelOf(String app, String environment, String channel) =>
    'plux-dev-kept/$app/$environment/$channel';

/// Seals the bundles and the set record of [w] into its overlay's kept
/// set: the bundles first, then the set record by a rename, then deletes
/// the sealed bundles the new set does not name, so a crash leaves the
/// previous set or the new one. Runs off the UI isolate.
void writeDevKept(DevKeptWrite w, {RecordCipher? cipher}) {
  final c = cipher ?? RecordCipher(platformAead);
  final dir = '${w.overlayRoot}/$devKeptDirectory';
  Directory('$dir/bundles').createSync(recursive: true);
  final label = _label(w.about);
  for (final hash in w.bundles) {
    final target = File('$dir/bundles/$hash');
    if (target.existsSync()) continue;
    final plain = File('${w.overlayRoot}/objects/bundles/$hash')
        .readAsBytesSync();
    _writeDurably(target.path, c.seal(w.key, label, 'bundle/$hash', plain));
  }
  final record = utf8.encode(
    jsonEncode({
      'sequence': w.about.sequence,
      'manifest': base64.encode(w.envelope),
      'receivedAt': w.receivedAt.toUtc().toIso8601String(),
      'bundles': w.bundles,
    }),
  );
  _writeDurably(
    '$dir/set',
    c.seal(w.key, label, 'set', Uint8List.fromList(record)),
  );
  _writeDurably(
    '$dir/about.json',
    Uint8List.fromList(utf8.encode(jsonEncode(w.about._toJson()))),
  );
  final named = w.bundles.toSet();
  for (final f in Directory('$dir/bundles').listSync().whereType<File>()) {
    if (!named.contains(f.uri.pathSegments.last)) f.deleteSync();
  }
}

/// Reads and opens the kept set of [overlayRoot] for [app], [environment]
/// and [channel] under [key]; null when nothing is kept. Throws a
/// [PluxException] (`PLX-9230`) when a record does not open — no key, a
/// record altered or moved — or the set is not whole. Runs off the UI
/// isolate; nothing it returns is verified yet.
DevKeptSet? readDevKept(
  String overlayRoot, {
  required Uint8List? key,
  required String app,
  required String environment,
  required String channel,
  RecordCipher? cipher,
}) {
  final dir = '$overlayRoot/$devKeptDirectory';
  final setFile = File('$dir/set');
  if (!setFile.existsSync()) return null;
  if (key == null) throw _unreadable('the key of the kept set is gone');
  final c = cipher ?? RecordCipher(platformAead);
  final label = _labelOf(app, environment, channel);
  final opened = c.open(key, label, 'set', setFile.readAsBytesSync());
  if (opened == null) throw _unreadable('the kept set does not open');
  final int sequence;
  final Uint8List envelope;
  final DateTime receivedAt;
  final List<String> hashes;
  try {
    final json = jsonDecode(utf8.decode(opened)) as Map<String, Object?>;
    sequence = json['sequence']! as int;
    envelope = base64.decode(json['manifest']! as String);
    receivedAt = DateTime.parse(json['receivedAt']! as String);
    hashes = (json['bundles']! as List<Object?>).cast<String>();
  } on Object {
    throw _unreadable('the kept set record is not whole');
  }
  final bundles = <String, Uint8List>{};
  for (final hash in hashes) {
    final file = File('$dir/bundles/$hash');
    if (!file.existsSync()) throw _unreadable('kept bundle $hash is missing');
    final plain = c.open(key, label, 'bundle/$hash', file.readAsBytesSync());
    if (plain == null) throw _unreadable('kept bundle $hash does not open');
    bundles[hash] = plain;
  }
  return DevKeptSet(
    sequence: sequence,
    envelope: envelope,
    receivedAt: receivedAt,
    bundles: bundles,
  );
}

PluxException _unreadable(String message) =>
    PluxException(PluxErrorCode.devBundleSignatureInvalid, message);

/// The bytes the kept set of [overlayRoot] takes on disk.
int devKeptBytes(String overlayRoot) {
  final dir = Directory('$overlayRoot/$devKeptDirectory');
  if (!dir.existsSync()) return 0;
  return dir
      .listSync(recursive: true)
      .whereType<File>()
      .fold(0, (n, f) => n + f.lengthSync());
}

/// Deletes the kept set of [overlayRoot].
void deleteDevKept(String overlayRoot) {
  final dir = Directory('$overlayRoot/$devKeptDirectory');
  if (dir.existsSync()) dir.deleteSync(recursive: true);
}

/// What the kept set of [overlayRoot] says about itself, or null when it
/// says nothing readable; for display only.
PluxKeptDevApp? readDevKeptAbout(String overlayRoot) {
  final f = File('$overlayRoot/$devKeptDirectory/about.json');
  if (!f.existsSync()) return null;
  try {
    return PluxKeptDevApp._fromJson(
      jsonDecode(utf8.decode(f.readAsBytesSync())),
    );
  } on Object {
    return null;
  }
}

/// The kept apps under the runtime's storage directory [base], whose stores
/// are laid out `<base>/<app>/<environment>/<channel>`, by name.
Future<List<PluxKeptDevApp>> keptDevAppsIn(String base) async {
  final out = <PluxKeptDevApp>[];
  for (final channel in _storeRoots(base)) {
    final overlay = '${channel.path}/$devOverlayDirectory';
    if (!File('$overlay/$devKeptDirectory/set').existsSync()) continue;
    // Unreadable: listed as nothing; opening it would refuse it anyway.
    final kept = readDevKeptAbout(overlay);
    if (kept != null) out.add(kept);
  }
  return out..sort((a, b) {
    final byName = a.name.toLowerCase().compareTo(b.name.toLowerCase());
    return byName != 0 ? byName : a.appId.compareTo(b.appId);
  });
}

/// Deletes everything the Dev app keeps for [appId] — its kept sets, the
/// data keys that seal them and the app's local stores — or for every app
/// when [appId] is null (ADR-0118): the phone signed out, its sign-in was
/// revoked, it was connected again. No runtime of those apps may be
/// running.
Future<void> forgetDevAppsIn(
  String base,
  SecretStore secrets, {
  String? appId,
}) async {
  final root = Directory(base);
  if (!root.existsSync()) return;
  for (final app in root.listSync().whereType<Directory>()) {
    final name = app.uri.pathSegments.where((s) => s.isNotEmpty).last;
    if (appId != null && name != _safe(appId)) continue;
    for (final env in app.listSync().whereType<Directory>()) {
      final envName = env.uri.pathSegments.where((s) => s.isNotEmpty).last;
      await secrets.delete(devKeptKeyName(name, envName));
    }
    app.deleteSync(recursive: true);
  }
}

Iterable<Directory> _storeRoots(String base) sync* {
  final root = Directory(base);
  if (!root.existsSync()) return;
  for (final app in root.listSync().whereType<Directory>()) {
    for (final env in app.listSync().whereType<Directory>()) {
      yield* env.listSync().whereType<Directory>();
    }
  }
}

void _writeDurably(String path, Uint8List bytes) {
  final part = File('$path.part');
  final f = part.openSync(mode: FileMode.write);
  try {
    f
      ..writeFromSync(bytes)
      ..flushSync();
  } finally {
    f.closeSync();
  }
  part.renameSync(path);
}
