// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

/// Resumable, retried, parallel downloads for the sync (SYN-010): each
/// object downloads to a `.part` file, resumes with an HTTP range request
/// after a failure, and retries with exponential backoff and full jitter,
/// honouring the server's `Retry-After`.
///
/// A stored object that is not public is asked for as this device, with its
/// token and a DPoP proof (DEP-041, SEC-021, ADR-0117 "Who may download").
/// Each request, each retry and each resume carries a proof of its own, sent
/// to the configured server only and never through a redirect. An answer of
/// 429 means the device's allowance is spent: the download waits and goes
/// on, and the answer is no failed attempt.
library;

import 'dart:async';
import 'dart:io';
import 'dart:math';

import 'package:http/http.dart' as http;
import 'package:plux_flutter/src/sync/api_client.dart';
import 'package:plux_flutter/src/sync/object_access.dart';

/// How downloads retry (SYN-010).
final class RetryPolicy {
  /// Creates a policy.
  const RetryPolicy({
    this.attempts = 5,
    this.base = const Duration(milliseconds: 500),
    this.max = const Duration(seconds: 30),
    this.waits = 10,
  });

  /// Attempts per object, the first included.
  final int attempts;

  /// How often one object waits for the device's allowance (429) before its
  /// download fails. An allowance is back within a minute, so an object that
  /// is told to wait this often is not going to be served.
  final int waits;

  /// The first backoff.
  final Duration base;

  /// The longest backoff.
  final Duration max;

  /// The backoff before retry [attempt] (1 for the first retry): a random
  /// duration between zero and `base × 2^(attempt−1)`, capped at [max]
  /// ("full jitter").
  Duration backoff(int attempt, Random random) {
    final cap = min(
      max.inMicroseconds,
      base.inMicroseconds * pow(2, attempt - 1).toInt(),
    );
    return Duration(microseconds: random.nextInt(cap + 1));
  }
}

/// The waits of a group of downloads, which [cancel] ends: whoever gives the
/// downloads up does not wait out a backoff or a `Retry-After`.
final class DownloadWaits {
  final Completer<void> _cancelled = Completer<void>();

  /// Waits for [duration]; throws [DownloadCancelled] once [cancel] was
  /// called, at once when it was called before.
  Future<void> sleep(Duration duration) async {
    if (!_cancelled.isCompleted) {
      final elapsed = Completer<void>();
      final timer = Timer(duration, elapsed.complete);
      await Future.any([elapsed.future, _cancelled.future]);
      timer.cancel();
    }
    if (_cancelled.isCompleted) throw const DownloadCancelled();
  }

  /// Ends the waits in progress and every later one.
  void cancel() {
    if (!_cancelled.isCompleted) _cancelled.complete();
  }
}

/// A wait that ended because its downloads were given up.
final class DownloadCancelled implements Exception {
  /// Creates the failure.
  const DownloadCancelled();
}

/// One object to download into [part].
final class Download {
  /// The download of [url], asked for without credentials. With [object],
  /// the stored object it serves, a 404 means "not public" rather than
  /// "gone": the object is asked for again as this device (DEP-041).
  const Download(
    Uri this.url,
    this.part, {
    this.expectedSize,
    this.maxSize,
    this.object,
  });

  /// The download of [object] as this device from the first request on, for
  /// what is known not to be public: a confidential release's assets
  /// (SEC-053) and a dev session's files (DEV-010).
  const Download.asDevice(
    StoredObject this.object,
    this.part, {
    this.expectedSize,
    this.maxSize,
  }) : url = null;

  /// Where it is for a request without credentials; null when there is none.
  final Uri? url;

  /// The partial file it is written to and resumed from.
  final String part;

  /// Its size when known, for progress.
  final int? expectedSize;

  /// The size past which the download stops, for a caller whose check of
  /// the size and the hash then refuses it; null for no such bound.
  final int? maxSize;

  /// The stored object to ask the configured server for with the device's
  /// credentials, or null when it is asked for without them only.
  final StoredObject? object;
}

/// A download that failed after its retries.
final class DownloadFailed implements Exception {
  /// Creates the failure.
  const DownloadFailed(this.source, this.cause);

  /// The object: its address, or its kind and hash.
  final Object source;

  /// The last error.
  final Object cause;

  /// Whether the server's last word was 404: it does not serve the object
  /// to whoever asked.
  bool get notFound => switch (cause) {
    ApiError(:final status) => status == 404,
    _ => false,
  };

  @override
  String toString() => 'download of $source failed: $cause';
}

/// Downloads objects with bounded parallelism.
final class Downloader {
  /// Creates a downloader.
  Downloader(
    this._http, {
    this.parallelism = 4,
    this.policy = const RetryPolicy(),
    Future<void> Function(Duration)? sleep,
    Random? random,
  }) : _sleep = sleep ?? Future<void>.delayed,
       _random = random ?? Random.secure();

  final http.Client _http;

  /// Downloads running at once (SYN-010, default 4).
  final int parallelism;

  /// How failures retry.
  final RetryPolicy policy;

  final Future<void> Function(Duration) _sleep;
  final Random _random;

  /// Downloads every item; [onBytes] is called with each chunk's size, for
  /// progress, and [device] authenticates what is not public. Throws
  /// [DownloadFailed] for the first object that fails after its retries; the
  /// others finish or stop first.
  Future<void> fetchAll(
    List<Download> items, {
    void Function(int bytes)? onBytes,
    ObjectAccess? device,
  }) async {
    var next = 0;
    DownloadFailed? failure;
    Future<void> worker() async {
      while (failure == null && next < items.length) {
        final item = items[next++];
        try {
          await fetch(item, onBytes: onBytes, device: device);
        } on DownloadFailed catch (e) {
          failure ??= e;
        }
      }
    }

    await Future.wait([
      for (var i = 0; i < min(parallelism, items.length); i++) worker(),
    ]);
    final f = failure;
    if (f != null) throw f;
  }

  /// Downloads one object, resuming from what [Download.part] holds.
  /// [device] makes the requests with credentials; without it, an object
  /// that is not public fails with the server's 404.
  ///
  /// A 429 is waited out as the server asks, up to [RetryPolicy.waits]
  /// times, and does not count among [RetryPolicy.attempts]. A 404 to a
  /// request with credentials is final. A wait that is cancelled ends the
  /// download.
  Future<void> fetch(
    Download d, {
    void Function(int bytes)? onBytes,
    ObjectAccess? device,
  }) async {
    final object = d.object;
    var asDevice = d.url == null;
    var attempt = 1, waited = 0;
    Object last;
    while (true) {
      final Duration pause;
      try {
        await _attempt(d, onBytes, asDevice ? device : null);
        return;
      } on ApiError catch (e) {
        last = e;
        if (e.status == 404 && !asDevice && object != null && device != null) {
          asDevice = true;
          continue;
        }
        if (e.status == 429) {
          if (++waited > policy.waits) break;
          pause = e.retryAfter ?? policy.backoff(waited, _random);
        } else {
          if (!e.retryable || ++attempt > policy.attempts) break;
          pause = e.retryAfter ?? policy.backoff(attempt - 1, _random);
        }
      } on IOException catch (e) {
        last = e;
        if (++attempt > policy.attempts) break;
        pause = policy.backoff(attempt - 1, _random);
      } on http.ClientException catch (e) {
        last = e;
        if (++attempt > policy.attempts) break;
        pause = policy.backoff(attempt - 1, _random);
      }
      try {
        await _sleep(pause);
      } on DownloadCancelled {
        break;
      }
    }
    throw DownloadFailed(
      asDevice || d.url == null ? _nameOf(object!) : d.url!,
      last,
    );
  }

  static String _nameOf(StoredObject o) => '${o.kind.name}/${o.hash}';

  /// Sends the `GET` of [d] from byte [have] on: to its URL without
  /// credentials, or to the configured server as [device].
  ///
  /// A 401 is answered once per reason (RFC 9449 §9): one that asks for the
  /// server's nonce with a proof that carries it, any other with a new
  /// token. What the repeated request gets is the answer.
  Future<http.StreamedResponse> _send(
    Download d,
    int have,
    ObjectAccess? device,
  ) async {
    final range = {if (have > 0) 'Range': 'bytes=$have-'};
    final url = d.url;
    if (device == null) {
      if (url == null) {
        throw const ApiError(404, 'download', 'served to a device only');
      }
      return _http.send(http.Request('GET', url)..headers.addAll(range));
    }
    var renewed = false, reauthenticated = false;
    while (true) {
      final r = await device.objectRequest(d.object!);
      final res = await _http.send(
        http.Request('GET', r.url)
          // The route redirects nowhere, and a redirect that was followed
          // would take the token and the proof along.
          ..followRedirects = false
          ..headers.addAll({...r.headers, ...range}),
      );
      final refused = res.statusCode == 401;
      final wantsNonce =
          refused &&
          (res.headers['www-authenticate'] ?? '').contains('use_dpop_nonce');
      device.objectAnswered(
        r,
        nonce: res.headers['dpop-nonce'],
        refused: refused && !wantsNonce,
      );
      if (!refused || (wantsNonce ? renewed : reauthenticated)) return res;
      if (wantsNonce) {
        renewed = true;
      } else {
        reauthenticated = true;
      }
      await _discard(res);
    }
  }

  /// Ends [res] without reading its body.
  static Future<void> _discard(http.StreamedResponse res) =>
      res.stream.listen(null).cancel();

  Future<void> _attempt(
    Download d,
    void Function(int)? onBytes,
    ObjectAccess? device,
  ) async {
    final part = File(d.part);
    final have = part.existsSync() ? part.lengthSync() : 0;
    final res = await _send(d, have, device);
    if (!const {200, 206, 416}.contains(res.statusCode)) {
      await _discard(res);
      throw ApiError(
        res.statusCode,
        'download',
        res.reasonPhrase ?? '',
        retryAfter: parseRetryAfter(res.headers['retry-after'], DateTime.now()),
      );
    }
    final append = res.statusCode == 206;
    if (res.statusCode == 416) {
      // The part is complete, or longer than the object: start over.
      await res.stream.drain<void>();
      if (part.existsSync()) part.deleteSync();
      throw ApiError(
        0,
        'range',
        'the partial download does not fit the object',
      );
    }
    if (append && !_rangeStartsAt(res.headers['content-range'], have)) {
      await res.stream.drain<void>();
      if (part.existsSync()) part.deleteSync();
      throw ApiError(0, 'range', 'the server resumed at another offset');
    }
    final sink = part.openWrite(
      mode: append ? FileMode.append : FileMode.write,
    );
    final max = d.maxSize;
    var size = append ? have : 0;
    try {
      await for (final chunk in res.stream) {
        sink.add(chunk);
        onBytes?.call(chunk.length);
        size += chunk.length;
        if (max != null && size > max) break;
      }
      await sink.flush();
    } finally {
      await sink.close();
    }
    if (max != null && size > max) return;
    final length = res.contentLength;
    if (length != null && part.lengthSync() != (append ? have : 0) + length) {
      throw ApiError(0, 'truncated', 'the body ended early');
    }
  }

  static bool _rangeStartsAt(String? contentRange, int offset) {
    final m = RegExp(r'^bytes (\d+)-').firstMatch(contentRange ?? '');
    return m != null && int.parse(m[1]!) == offset;
  }
}
