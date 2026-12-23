// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

// On the phone Apply Register's home page and its tab bar drew empty boxes
// where icons go and their icons ~300 ms after the page's first frame: the
// icon font began loading only when the first icon built, then waited behind
// the page's frames. The fonts of the bundles a start shows first — the
// app's, the entry route's plugin's and each shell tab's — start loading
// when the release becomes active (THM-005, NFR-002).

import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:plux_flutter/src/render/renderer.dart';

import '../support/harness.dart';

void main() {
  final g = Harness.goldens;
  late Harness h;
  setUp(() async => h = await Harness.create());
  tearDown(() => h.close());

  /// The golden icon fonts the active release stores, by hash.
  List<String> storedIconFonts() {
    final release = h.runtime.active.value!;
    return [
      for (final f in Directory(
        '../../schema/testdata/bundles',
      ).listSync(recursive: true))
        if (f is File && f.path.contains('/icons/'))
          if (f.uri.pathSegments.last.split('.').first case final hash
              when release.assetPath(hash) != null)
            hash,
    ];
  }

  testWidgets(
    "the icon fonts of the app's and the entry page's bundles start loading when the release becomes active [THM-005] [NFR-002]",
    (tester) async {
      await tester.runAsync(
        () => h.startFrom(g.bundles['widgets/widgets.pxb']!, {
          'gallery': g.bundles['widgets/gallery.pxb']!,
        }),
      );
      final fonts = (h.runtime.renderer! as PluxRenderer).iconFonts;
      final stored = storedIconFonts();
      expect(stored, hasLength(2), reason: 'the app and the gallery plugin');
      // No page has been built: nothing asked for an icon yet.
      for (final hash in stored) {
        expect(fonts.started(hash), isTrue, reason: hash);
      }
    },
  );
}
