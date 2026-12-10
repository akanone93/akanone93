// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

import 'dart:async';
import 'dart:convert';
import 'dart:io';
import 'dart:typed_data';

import 'package:crypto/crypto.dart';
import 'package:flutter/painting.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:http/http.dart' as http;
import 'package:http/testing.dart';
import 'package:plux_flutter/src/assets/avif_probe.dart';
import 'package:plux_flutter/src/assets/image_providers.dart';
import 'package:plux_flutter/src/errors/plux_exception.dart';
import 'package:plux_flutter/src/runtime_info.dart';

/// Loads [provider]'s first frame, or fails with its error.
Future<ImageInfo> load<T extends Object>(ImageProvider<T> provider) {
  final stream = provider.resolve(ImageConfiguration.empty);
  final done = Completer<ImageInfo>();
  late final ImageStreamListener listener;
  listener = ImageStreamListener(
    (info, _) {
      if (!done.isCompleted) done.complete(info);
      stream.removeListener(listener);
    },
    onError: (e, _) {
      if (!done.isCompleted) done.completeError(e);
      stream.removeListener(listener);
    },
  );
  stream.addListener(listener);
  return done.future;
}

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();
  final logo = File(
    '../../schema/testdata/documents/loan-calculator/assets/images/logo.png',
  ).readAsBytesSync();
  final logoHash = sha256.convert(logo).toString();
  late Directory dir;
  setUp(() => dir = Directory.systemTemp.createTempSync('plux_images'));
  tearDown(() => dir.deleteSync(recursive: true));

  test('an asset file shows once it matches its hash, checked once per '
      'process, large files off the UI isolate [AST-001] [SEC-052]', () async {
    final path = '${dir.path}/$logoHash';
    File(path).writeAsBytesSync(logo);
    final verified = VerifiedAssets();
    final info = await load(PluxAssetImage(path, logoHash, verified));
    expect(info.image.width, greaterThan(0));
    expect(
      PluxAssetImage(path, logoHash, verified),
      PluxAssetImage(path, 'x', verified),
    );
    final wrong = '${dir.path}/wrong';
    File(wrong).writeAsBytesSync(logo);
    await expectLater(
      load(PluxAssetImage(wrong, sha256.convert([0]).toString(), verified)),
      throwsA(
        isA<PluxException>().having(
          (e) => e.code,
          'code',
          PluxErrorCode.assetHashMismatch,
        ),
      ),
    );
    final big = Uint8List(uiIsolateHashLimit + 1);
    await verified.check('big', sha256.convert(big).toString(), big);
    await expectLater(
      verified.check('big2', logoHash, big),
      throwsA(isA<PluxException>()),
    );
  });

  test('a remote image is fetched once, then served from the disk cache '
      '[AST-002] [RT-014]', () async {
    var requests = 0;
    final client = MockClient((req) async {
      requests++;
      return http.Response.bytes(logo, 200);
    });
    final cache = ImageDiskCache('${dir.path}/cache', maxBytes: 1 << 20);
    final url = Uri.parse('https://cdn.example.com/logo.png');
    PluxNetworkImage image(http.Client c) =>
        PluxNetworkImage(url, cache: cache, client: c, maxBytes: 1 << 20);
    expect((await load(image(client))).image.width, greaterThan(0));
    final down = MockClient((_) async => throw const SocketException('down'));
    expect((await load(image(down))).image.width, greaterThan(0));
    expect(requests, 1);
    expect(image(client), image(down));
  });

  test('a remote image that fails, or is larger than runtime.imageSize, '
      'is refused [AST-002]', () async {
    final cache = ImageDiskCache('${dir.path}/cache', maxBytes: 1 << 20);
    Future<void> refused(http.Client c, Matcher m) => expectLater(
      load(
        PluxNetworkImage(
          Uri.parse('https://cdn.example.com/${c.hashCode}.png'),
          cache: cache,
          client: c,
          maxBytes: 16,
        ),
      ),
      throwsA(m),
    );
    await refused(
      MockClient((_) async => http.Response('gone', 404)),
      isA<NetworkImageLoadException>(),
    );
    final tooBig = isA<PluxException>().having(
      (e) => e.code,
      'code',
      PluxErrorCode.limitExceeded,
    );
    await refused(
      MockClient((_) async => http.Response.bytes(logo, 200)),
      tooBig,
    );
    await refused(
      MockClient.streaming(
        (req, _) async => http.StreamedResponse(Stream.value(logo), 200),
      ),
      tooBig,
    );
  });

  test('the disk cache drops the least recently used files over its bound '
      '[RT-014]', () async {
    final cache = ImageDiskCache('${dir.path}/cache', maxBytes: 10);
    final a = Uri.parse('https://x/a'), b = Uri.parse('https://x/b');
    await cache.put(a, Uint8List(4));
    await cache.put(b, Uint8List(4));
    File old(Uri u) =>
        File('${dir.path}/cache/${sha256.convert(utf8.encode('$u'))}');
    old(a).setLastModifiedSync(DateTime(2020));
    old(b).setLastModifiedSync(DateTime(2019));
    expect(await cache.get(a), hasLength(4), reason: 'a use refreshes a');
    await cache.put(Uri.parse('https://x/c'), Uint8List(4));
    expect(await cache.get(b), isNull);
    expect(await cache.get(a), isNotNull);
    await cache.put(Uri.parse('https://x/huge'), Uint8List(11));
    expect(await cache.get(Uri.parse('https://x/huge')), isNull);
  });

  test('declared domains match exactly or under a wildcard [SEC-080]', () {
    const domains = ['example.com', '*.cdn.example.org'];
    expect(domainAllowed('example.com', domains), isTrue);
    expect(domainAllowed('EXAMPLE.com', domains), isTrue);
    expect(domainAllowed('img.cdn.example.org', domains), isTrue);
    expect(domainAllowed('cdn.example.org', domains), isFalse);
    expect(domainAllowed('evil-example.com', domains), isFalse);
    expect(domainAllowed('sub.example.com', domains), isFalse);
    expect(domainAllowed('x.evilcdn.example.org', domains), isFalse);
  });

  test('a ThumbHash placeholder decodes through the image cache, a bad one '
      'is not shown [RT-014]', () async {
    expect(ThumbHashImage.tryParse(null), isNull);
    expect(ThumbHashImage.tryParse('not base64!'), isNull);
    expect(ThumbHashImage.tryParse(base64.encode([1, 2])), isNull);
    const hash = '1QcSHQRnh493V4dIh4eXh1h4kJUI';
    final p = ThumbHashImage.tryParse(hash)!;
    expect(p, const ThumbHashImage(hash));
    final info = await load(p);
    expect(info.image.width, greaterThan(0));
  });

  test('a vector_graphics file loads once it matches its hash [CMP-031] '
      '[AST-001]', () async {
    final vec = File('../../schema/testdata/bundles/widgets/variants/check.vec')
        .readAsBytesSync();
    final hash = sha256.convert(vec).toString();
    final path = '${dir.path}/$hash';
    File(path).writeAsBytesSync(vec);
    final verified = VerifiedAssets();
    final bytes = await PluxVectorLoader(path, hash, verified).loadBytes(null);
    expect(bytes.lengthInBytes, vec.length);
    expect(
      PluxVectorLoader(path, hash, verified),
      PluxVectorLoader(path, 'x', verified),
    );
    final wrong = '${dir.path}/wrong';
    File(wrong).writeAsBytesSync(vec);
    await expectLater(
      PluxVectorLoader(wrong, logoHash, verified).loadBytes(null),
      throwsA(isA<PluxException>()),
    );
  });

  test('the AVIF probe answers without throwing', () async {
    expect(await decodesAvif(), isA<bool>());
  });

  // Decoding the probe allocates a platform decoder: about 200 ms of every
  // Plux.initialize on a Galaxy A34, for an answer that does not change
  // while the process runs.
  test('the AVIF probe decodes once in a process [NFR-001]', () {
    expect(decodesAvif(), same(decodesAvif()));
  });

  group('the AVIF answer kept for the next launch [NFR-001]', () {
    late String dir;
    var probes = 0;
    Future<bool> Function() probeSaying(bool avif) => () async {
      probes++;
      return avif;
    };
    Object? kept() =>
        jsonDecode(File('$dir/$avifAnswerFile').readAsStringSync());

    setUp(() {
      dir = Directory.systemTemp.createTempSync('plux_avif').path;
      probes = 0;
    });
    tearDown(() => Directory(dir).deleteSync(recursive: true));

    test('is found by the probe at the first launch, and kept', () async {
      expect(
        await keptDecodesAvif(dir, 'e1', probe: probeSaying(true)),
        isTrue,
      );
      expect(probes, 1);
      expect(kept(), {'engine': 'e1', 'avif': true});
    });

    test('is read at a later launch without decoding the probe', () async {
      await keptDecodesAvif(dir, 'e1', probe: probeSaying(true));
      expect(
        await keptDecodesAvif(dir, 'e1', probe: probeSaying(false)),
        isTrue,
      );
      expect(probes, 1);
    });

    test(
      'is found again once the engine, the OS or the host build differ',
      () async {
        await keptDecodesAvif(dir, 'e1', probe: probeSaying(true));
        expect(
          await keptDecodesAvif(dir, 'e2', probe: probeSaying(false)),
          isFalse,
        );
        expect(probes, 2);
        expect(kept(), {'engine': 'e2', 'avif': false});
      },
    );

    test('is found again when what was kept is not an answer', () async {
      for (final text in [
        '',
        'not json',
        '[]',
        '{"engine":"e1"}',
        '{"engine":"e1","avif":"yes"}',
      ]) {
        File('$dir/$avifAnswerFile').writeAsStringSync(text);
        expect(
          await keptDecodesAvif(dir, 'e1', probe: probeSaying(true)),
          isTrue,
          reason: text,
        );
        expect(kept(), {'engine': 'e1', 'avif': true}, reason: text);
      }
      expect(probes, 5);
    });

    test('is still answered where it cannot be kept', () async {
      final missing = '$dir/missing';
      expect(
        await keptDecodesAvif(missing, 'e1', probe: probeSaying(true)),
        isTrue,
      );
      expect(Directory(missing).existsSync(), isFalse);
    });

    test('depends on the host build', () {
      expect(avifEngine('1'), isNot(avifEngine('2')));
      expect(avifEngine('1'), avifEngine('1'));
      expect(avifEngine('1'), contains(PluxRuntimeInfo.version));
    });
  });
}
