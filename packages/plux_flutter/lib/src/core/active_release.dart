// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

/// The release pages render from (ADR-0021): its bundles mapped from the
/// store (RT-010), each checked against the release record's bundle hash
/// when it is mapped, each section checked on first use (ADR-0029), and a
/// route index built lazily from the plugins' meta sections. Pages hold
/// leases; the mappings are released when the release is replaced and the
/// last lease ends, so a release is never swapped under a page (SYN-004).
library;

import 'dart:io';
import 'dart:isolate';
import 'dart:typed_data';

import 'package:crypto/crypto.dart' show sha256;
import 'package:flutter/foundation.dart' show listEquals;
import 'package:http/http.dart' as http;
import 'package:plux_flutter/src/bundle/container.dart';
import 'package:plux_flutter/src/bundle/fbs/bundle_fbs_generated.dart' as fbs;
import 'package:plux_flutter/src/control/control_snapshot.dart';
import 'package:plux_flutter/src/control/live_control.dart';
import 'package:plux_flutter/src/devtools_api/dev_inspect.dart'
    show sourceMapLookup;
import 'package:plux_flutter/src/devtools_api/dev_nodes.dart'
    show DevSourceMapLookup;
import 'package:plux_flutter/src/errors/plux_exception.dart';
import 'package:plux_flutter/src/experiments/targeting.dart';
import 'package:plux_flutter/src/mmap/mapped_file.dart';
import 'package:plux_flutter/src/render/values.dart' show uuidString;
import 'package:plux_flutter/src/schema/limits.g.dart';
import 'package:plux_flutter/src/store/release_record.dart';
import 'package:plux_flutter/src/store/release_store.dart';
import 'package:plux_flutter/src/sync/api_client.dart' show ApiError;
import 'package:plux_flutter/src/sync/downloader.dart';
import 'package:plux_flutter/src/sync/object_access.dart';
import 'package:plux_flutter/src/verify/bundle_verifier.dart';
import 'package:plux_flutter/src/verify/manifest.dart';
import 'package:plux_flutter/src/verify/ussd.dart';

/// One mapped bundle.
final class MappedBundle {
  MappedBundle._(this.key, this.version, this._file, this.container);

  /// The plugin key; empty for the app bundle.
  final String key;

  /// The plugin version.
  final int version;

  /// The mapping of a plain bundle; null for a confidential one, which is
  /// read from the decrypted buffer in memory (SEC-053).
  final MappedFile? _file;

  /// The container, read in place.
  final BundleContainer container;

  fbs.Meta? _meta;

  void _release() => _file?.release();
}

/// A page's place: its plugin, its section and route.
final class PageRef {
  /// Creates a reference.
  const PageRef({
    required this.plugin,
    required this.pageKey,
    required this.route,
    required this.section,
  });

  /// The plugin key.
  final String plugin;

  /// The page key.
  final String pageKey;

  /// The app-wide route name (SCH-025).
  final String route;

  /// The page section, verified on first use.
  final Section section;

  /// The page's document UUID in canonical text, which a page kill switch
  /// names (REL-060).
  String get id => idOf(section);

  /// The document UUID of a page's [section] in canonical text.
  static String idOf(Section section) {
    final b = ByteData.sublistView(section.id);
    return uuidString((b.getUint64(0), b.getUint64(8)));
  }
}

/// The pins an app bundle's [meta] sets for customer API domains, by host
/// (SEC-042); empty when it sets none.
Map<String, List<String>> domainPinsOf(fbs.Meta meta) => {
  for (final d in meta.capabilities?.networkPins ?? const <fbs.DomainPins>[])
    ?d.host: d.pins ?? const <String>[],
};

/// The active release.
final class ActiveRelease {
  ActiveRelease._(
    this.record,
    this._store,
    this.gate,
    this._control,
    this._live,
    this._facts,
    this._report,
    this._decrypted,
  );

  /// Opens release [record] from [store]: maps the app bundle and checks
  /// its header against the record (ADR-0029). Plugin bundles are mapped
  /// when first used; a bundle that fails its check is passed to [report]
  /// once and fails every later use the same way. [decrypted] holds the
  /// plain containers of the record's confidential bundles by plugin key,
  /// opened beforehand off the UI isolate (SEC-053), or of a kept dev set
  /// verified as it was opened (ADR-0118); the reader works on those
  /// buffers instead of a mapping. [live] gives the control document
  /// in force when a switch is asked about, so a document that arrives
  /// later applies to a release already open (SYN-060). [facts] gives what
  /// the targeting rules of its switches compare, read now (REL-060).
  factory ActiveRelease.open(
    ReleaseStore store,
    ReleaseRecord record,
    VerifierLimits limits, {
    void Function(PluxException error)? report,
    Map<String, Uint8List> decrypted = const {},
    LiveControl Function()? live,
    TargetingFacts Function()? facts,
  }) {
    final r = ActiveRelease._(
      record,
      store,
      SectionGate(limits),
      _controlOf(store, record),
      live ?? () => LiveControl.none,
      facts ?? () => const {},
      report,
      decrypted,
    );
    r.bundle('');
    return r;
  }

  /// The release record.
  final ReleaseRecord record;

  final ReleaseStore _store;

  /// First-use section checks (BND-006).
  final SectionGate gate;

  /// The manifest's control switches in force (RT-022).
  ControlState get control => _control;
  ControlState _control;

  /// Takes the switches the last sync stored for this release (REL-030):
  /// they change without a new release sequence. Returns whether they are
  /// other than before. The switches of another release wait for its
  /// activation.
  bool refreshControl() {
    final next = _store.control();
    if (next == null || next.sequence != sequence) return false;
    final before = _control;
    _control = next;
    return next.appKillSwitch != before.appKillSwitch ||
        next.message != before.message ||
        !listEquals(next.killSwitches, before.killSwitches);
  }

  final LiveControl Function() _live;
  final TargetingFacts Function() _facts;
  final void Function(PluxException error)? _report;
  final Map<String, Uint8List> _decrypted;
  final Map<String, MappedBundle> _bundles = {};
  final Map<String, PluxException> _failed = {};
  Map<String, (String, fbs.PageEntry)>? _routes;
  Map<String, (String, fbs.ComponentEntry)>? _components;
  int _leases = 0;
  bool _retired = false;

  /// The release sequence.
  int get sequence => record.sequence;

  /// What to dial without a data connection, as the newest accepted
  /// manifest said (USSD-036).
  UssdDialling? get ussd => _store.control()?.ussd;

  /// Pages currently holding this release.
  int get leases => _leases;

  static ControlState _controlOf(ReleaseStore store, ReleaseRecord r) {
    final c = store.control();
    if (c != null && c.sequence == r.sequence) return c;
    return ControlState(
      sequence: r.sequence,
      killSwitches: r.killSwitches,
      appKillSwitch: r.appKillSwitch,
      message: r.message,
    );
  }

  /// The digest of the bundle of plugin [key], in hex; empty when the
  /// release has none.
  String digestOf(String key) =>
      record.bundles.where((b) => b.key == key).firstOrNull?.hash ?? '';

  /// The bundle of plugin [key] (empty for the app bundle), mapped and its
  /// header checked on first use; throws [PluxException].
  MappedBundle bundle(String key) {
    final have = _bundles[key];
    if (have != null) return have;
    final failed = _failed[key];
    if (failed != null) throw failed;
    if (_retired) throw StateError('release $sequence has been released');
    final entry = record.bundles.where((b) => b.key == key).firstOrNull;
    if (entry == null) {
      throw PluxException(
        PluxErrorCode.resourceNotFound,
        'release $sequence has no plugin $key',
      );
    }
    final name = key.isEmpty ? 'the app' : key;
    // A bundle held in memory — confidential, or a kept dev bundle opened
    // from its sealed set (ADR-0118) — is read there, never from disk.
    if (entry.confidential || _decrypted.containsKey(key)) {
      return _openDecrypted(key, entry, name);
    }
    final MappedFile file;
    try {
      file = MappedFile.open(_store.objectPath(ObjectKind.bundles, entry.hash));
    } on FileSystemException catch (e) {
      final error = PluxException(
        PluxErrorCode.bundleMalformed,
        'the stored bundle of $name cannot be read: ${e.message}',
      );
      _failed[key] = error;
      _report?.call(error);
      throw error;
    }
    try {
      final c = BundleContainer.parse(file.bytes);
      final expected = hexDecode(entry.hash);
      final actual = bundleHash(file.bytes, c.sections.length);
      var same = expected.length == actual.length;
      for (var i = 0; same && i < actual.length; i++) {
        same = expected[i] == actual[i];
      }
      if (!same) {
        throw PluxException(
          PluxErrorCode.bundleMalformed,
          'the stored bundle of $name is not the signed one',
        );
      }
      return _bundles[key] = MappedBundle._(key, entry.version, file, c);
    } on PluxException catch (e) {
      file.release();
      _failed[key] = e;
      _report?.call(e);
      rethrow;
    } on Object {
      file.release();
      rethrow;
    }
  }

  /// A confidential bundle, read from its decrypted buffer. The ciphertext
  /// was checked against the signed hash before it was decrypted, so there
  /// is no header to compare here; the sections are still checked on first
  /// use like any other.
  MappedBundle _openDecrypted(String key, RecordBundle entry, String name) {
    final plain = _decrypted[key];
    if (plain == null) {
      final error = PluxException(
        PluxErrorCode.confidentialKeyUnavailable,
        'the confidential bundle of $name has not been decrypted',
      );
      _failed[key] = error;
      _report?.call(error);
      throw error;
    }
    try {
      return _bundles[key] = MappedBundle._(
        key,
        entry.version,
        null,
        BundleContainer.parse(plain),
      );
    } on PluxException catch (e) {
      _failed[key] = e;
      _report?.call(e);
      rethrow;
    }
  }

  /// The digest of a bundle, as the signed manifest names it.
  String digest(String key) =>
      'sha256:${record.bundles.firstWhere((b) => b.key == key).hash}';

  /// The meta section of a bundle, checked on first use.
  fbs.Meta meta(String key) {
    final b = bundle(key);
    final existing = b._meta;
    if (existing != null) return existing;
    final s = b.container.ofKind(SectionKind.meta).single;
    gate.check(s);
    return b._meta = fbs.Meta(s.data);
  }

  /// The device module of plugin [key]: the `wasm` section of its bundle,
  /// checked on first use (FN-051), or null when the plugin has none.
  fbs.WasmModule? deviceModule(String key) {
    final sections = bundle(key).container.ofKind(SectionKind.wasm);
    if (sections.isEmpty) return null;
    gate.check(sections.first);
    return fbs.WasmModule(sections.first.data);
  }

  /// The stored file of the release's asset file [hash], or null when the
  /// release does not list it or the store lacks it (AST-001).
  String? assetPath(String hash) {
    if (!record.assets.contains(hash)) return null;
    final path = _store.objectPath(ObjectKind.assets, hash);
    return File(path).existsSync() ? path : null;
  }

  /// The stored file of the asset file [hash] delivered on demand (AST-005),
  /// or null while this device has not fetched it.
  String? onDemandPath(String hash) {
    final path = _store.objectPath(ObjectKind.assets, hash);
    return File(path).existsSync() ? path : null;
  }

  final Map<String, Future<String>> _fetching = {};

  /// The waits of the fetches below, which end when this release is
  /// released: no page is left to show what they would bring.
  final DownloadWaits _waits = DownloadWaits();

  /// Fetches the asset file [hash], delivered on demand, from the object
  /// route of [endpoint] with [client], checks its [size] and SHA-256 on a
  /// background isolate before anything reads it (SEC-052), and keeps it in
  /// the store, so it is fetched once; callers asking at once share one
  /// download (AST-005, ADR-0122). A file that would take the kept releases
  /// past the disk quota — the app bundle's `device.diskQuota` within the
  /// host's [cap] — is refused before it is fetched (SYN-012, LIM-004).
  ///
  /// A file that is not public is asked for as this [device] (DEP-041): at
  /// once in a confidential release (SEC-053), otherwise when the request
  /// without credentials is answered with 404. Without a [device] — a
  /// reconstruction, which is no device — only public files are fetched.
  /// Throws a [PluxException].
  Future<String> fetchOnDemand(
    String hash,
    int size, {
    required Uri endpoint,
    required http.Client client,
    required int cap,
    ObjectAccess? device,
  }) {
    if (!_hexHash.hasMatch(hash)) {
      return Future.error(
        PluxException(PluxErrorCode.bundleMalformed, 'asset hash $hash'),
      );
    }
    final have = onDemandPath(hash);
    if (have != null) return Future.value(have);
    return _fetching[hash] ??=
        _fetchOnDemand(hash, size, endpoint, client, cap, device).whenComplete(
          () {
            // Never returns the removed future: it is this one, and
            // whenComplete would make it wait on itself.
            _fetching.removeWhere((key, _) => key == hash);
          },
        );
  }

  Future<String> _fetchOnDemand(
    String hash,
    int size,
    Uri endpoint,
    http.Client client,
    int cap,
    ObjectAccess? device,
  ) async {
    final declared =
        limits[PluxLimit.deviceDiskQuota.key] ??
        PluxLimit.deviceDiskQuota.defaultValue;
    final quota = declared < cap ? declared : cap;
    final total = _store.keptUsage() + size;
    if (total > quota) {
      throw PluxException(
        PluxErrorCode.diskQuotaExceeded,
        'asset file $hash needs $total bytes with the kept releases, over '
        'the quota of $quota',
      );
    }
    final part = _store.partPath('asset-$hash');
    _deletePart(part);
    final object = (kind: ObjectKind.assets, hash: hash);
    final confidential = record.bundles.any((b) => b.confidential);
    try {
      await Downloader(
        client,
        policy: const RetryPolicy(attempts: 1),
        sleep: _waits.sleep,
      ).fetch(
        confidential && device != null
            ? Download.asDevice(object, part, maxSize: size)
            : Download(
                endpoint.resolve(
                  'v1/objects/assets/${hash.substring(0, 2)}/$hash',
                ),
                part,
                maxSize: size,
                object: object,
              ),
        device: device,
      );
    } on Object catch (e) {
      _deletePart(part);
      throw PluxException(PluxErrorCode.propValueInvalid, switch (e) {
        DownloadFailed(cause: ApiError(:final status)) when status > 0 =>
          'asset file $hash was answered with $status',
        DownloadFailed(:final cause) =>
          'asset file $hash could not be fetched: ${cause.runtimeType}',
        _ => 'asset file $hash could not be fetched: ${e.runtimeType}',
      });
    }
    final got = File(part).lengthSync();
    final sum = got == size ? await Isolate.run(() => _sha256Of(part)) : '';
    if (sum != hash) {
      _deletePart(part);
      throw PluxException(
        PluxErrorCode.assetHashMismatch,
        'asset file $hash arrived as ${got == size ? sum : '$got bytes, not $size'}',
      );
    }
    _store.commitObject(ObjectKind.assets, hash, part);
    return _store.objectPath(ObjectKind.assets, hash);
  }

  /// The telemetry sampling rates the app bundle carries, from 0 to 1 by
  /// event name (ANL-003, ADR-0034).
  Map<String, double> get telemetrySampling => {
    for (final e in meta('').telemetrySampling ?? const <fbs.Sampling>[])
      ?e.event: e.rate / 1000,
  };

  /// The pins the app bundle sets for customer API domains, by host
  /// (SEC-042).
  Map<String, List<String>> get domainPins => domainPinsOf(meta(''));

  /// The limits the app bundle carries (LIM-004).
  Map<String, int> get limits => {
    for (final l in meta('').limits ?? const <fbs.Limit>[]) ?l.key: l.value,
  };

  /// The app's entry route, if it has one.
  String? get entryRoute => meta('').entryRoute;

  /// Resolves an app-wide route name to its page (SCH-025); null when no
  /// plugin has it (NAV-011 from P4).
  PageRef? page(String route) {
    final index = _routes ??= _index();
    final hit = index[route];
    if (hit == null) return null;
    final (plugin, entry) = hit;
    return _pageRef(plugin, entry, route);
  }

  /// Resolves the key of an exported component to its section (NAV-004,
  /// ADR-0023): a [PageRef] whose route is the key; null when no plugin
  /// exports one of that key.
  PageRef? component(String key) {
    final index = _components ??= {
      for (final b in record.bundles)
        if (!b.isApp)
          for (final c
              in meta(b.key).components ?? const <fbs.ComponentEntry>[])
            if (c.key != null && c.id != null) c.key!: (b.key, c),
    };
    final hit = index[key];
    if (hit == null) return null;
    final (plugin, entry) = hit;
    final id = _uuid(entry.id!);
    final section = bundle(plugin).container
        .ofKind(SectionKind.component)
        .where((s) => _same(s.id, id))
        .firstOrNull;
    if (section == null) {
      throw PluxException(
        PluxErrorCode.bundleMalformed,
        'plugin $plugin exports component $key without its section',
      );
    }
    return PageRef(plugin: plugin, pageKey: key, route: key, section: section);
  }

  /// The fallback page plugin [key] declares (RT-022), or null.
  PageRef? fallbackPage(String key) {
    final id = meta(key).fallbackPage;
    if (id == null) return null;
    final want = _uuid(id);
    final entry = (meta(key).pages ?? const <fbs.PageEntry>[])
        .where((p) => p.id != null && _same(_uuid(p.id!), want))
        .firstOrNull;
    if (entry == null) {
      throw PluxException(
        PluxErrorCode.bundleMalformed,
        'plugin $key names a fallback page it does not list',
      );
    }
    return _pageRef(key, entry, entry.route ?? '');
  }

  PageRef _pageRef(String plugin, fbs.PageEntry entry, String route) {
    final id = _uuid(entry.id!);
    final section = bundle(plugin).container
        .ofKind(SectionKind.page)
        .where((s) => _same(s.id, id))
        .firstOrNull;
    if (section == null) {
      throw PluxException(
        PluxErrorCode.bundleMalformed,
        'plugin $plugin lists page ${entry.key} without its section',
      );
    }
    return PageRef(
      plugin: plugin,
      pageKey: entry.key ?? '',
      route: route,
      section: section,
    );
  }

  Map<String, (String, fbs.PageEntry)> _index() {
    final out = <String, (String, fbs.PageEntry)>{};
    for (final b in record.bundles) {
      if (b.isApp) continue;
      for (final p in meta(b.key).pages ?? const <fbs.PageEntry>[]) {
        final route = p.route;
        if (route != null && p.id != null) out[route] = (b.key, p);
      }
    }
    return out;
  }

  /// Whether plugin [key] is switched off (RT-022), by the manifest or by
  /// the control document (REL-060).
  bool disabled(String key) =>
      control.appKillSwitch ||
      control.killSwitches.contains(key) ||
      _live().isOff(SwitchKind.plugin, key, _facts);

  /// Whether the control document switches [page] off (RT-022, REL-060).
  bool pageDisabled(PageRef page) =>
      _live().isOff(SwitchKind.page, page.id, _facts);

  /// Whether the control document switches off the action graph [id], a
  /// document UUID (REL-060).
  bool graphDisabled(String id) =>
      _live().isOff(SwitchKind.actionGraph, id, _facts);

  /// Whether the control document switches off the data source [id], a
  /// document UUID (REL-060).
  bool dataSourceDisabled(String id) =>
      _live().isOff(SwitchKind.dataSource, id, _facts);

  /// Whether the control document switches off the function [name]
  /// (REL-060).
  bool functionDisabled(String name) =>
      _live().isOff(SwitchKind.function, name, _facts);

  /// Takes a lease for a page.
  void acquire() => _leases++;

  /// Returns a lease; the last one of a retired release unmaps it.
  void releaseLease() {
    if (_leases > 0) _leases--;
    if (_retired && _leases == 0) _unmap();
  }

  /// Takes a lease and returns what gives it back, at most once: for an
  /// action run, which reads its graph from the mapped bundles until it
  /// ends (ActionHost.lease).
  void Function() hold() {
    acquire();
    var held = true;
    return () {
      if (!held) return;
      held = false;
      releaseLease();
    };
  }

  /// Marks this release replaced; it unmaps when no page holds it.
  void retire() {
    _retired = true;
    if (_leases == 0) _unmap();
  }

  void _unmap() {
    _waits.cancel();
    for (final b in _bundles.values) {
      b._release();
    }
    _bundles.clear();
    _sourceMaps.clear();
  }

  /// The node lookups of the bundles' source maps, by plugin key; null for a
  /// bundle without one (every release bundle, CMP-041).
  final Map<String, DevSourceMapLookup?> _sourceMaps = {};

  /// The document path of node [index] of section [section] (DEV-030), from
  /// the source maps development bundles carry (CMP-041), for errors and
  /// inspect mode; null when no bundle of the release maps it, as a release
  /// bundle never does (build log row 423).
  String? sourcePointer(String section, int index) {
    if (_retired && _leases == 0) return null;
    for (final entry in record.bundles) {
      final DevSourceMapLookup? lookup;
      if (_sourceMaps.containsKey(entry.key)) {
        lookup = _sourceMaps[entry.key];
      } else {
        try {
          final maps = bundle(entry.key).container
              .ofKind(SectionKind.sourceMap);
          lookup = maps.isEmpty ? null : sourceMapLookup(maps.first.data);
        } on Object {
          continue;
        }
        _sourceMaps[entry.key] = lookup;
      }
      final pointer = lookup?.call(section, index);
      if (pointer != null) return pointer;
    }
    return null;
  }

  static Uint8List _uuid(fbs.Uuid u) {
    final b = ByteData(16)
      ..setUint64(0, u.hi)
      ..setUint64(8, u.lo);
    return b.buffer.asUint8List();
  }

  static bool _same(Uint8List a, Uint8List b) {
    for (var i = 0; i < 16; i++) {
      if (a[i] != b[i]) return false;
    }
    return true;
  }
}

/// A SHA-256 in lower-case hex, as an asset file is named.
final RegExp _hexHash = RegExp(r'^[0-9a-f]{64}$');

/// Deletes the partial download at [path], if there is one.
void _deletePart(String path) {
  final file = File(path);
  if (file.existsSync()) file.deleteSync();
}

/// The SHA-256 of the file at [path], lower-case hex; run off the UI isolate.
String _sha256Of(String path) =>
    sha256.convert(File(path).readAsBytesSync()).toString();
