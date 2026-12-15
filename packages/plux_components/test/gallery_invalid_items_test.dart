// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

import 'dart:convert';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:plux_components/src/components_b.dart';
import 'package:plux_components/src/ids.dart';
import 'package:plux_flutter/plux_flutter.dart';

final _png = base64Decode(
  'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA'
  '60e6kgAAAABJRU5ErkJggg==',
);

/// A node whose props are given by permanent ID; resolves the asset `ok` only.
final class _Node implements NodeContext {
  _Node(this.context, this.props);

  @override
  final BuildContext context;
  final Map<int, Object?> props;
  final reports = <Object>[];

  @override
  T? decode<T>(int id, T? Function(Decoding d, Object? v) decoder) {
    final v = props[id];
    return v == null ? null : decoder(this, v);
  }

  @override
  Never missing(String name) => throw DecodeError('$name is missing');

  @override
  ImageProvider<Object>? image({String? asset, String? url}) =>
      asset == 'ok' ? MemoryImage(_png) : null;

  @override
  bool handles(int id) => false;

  @override
  void imageFailed(Object error) => reports.add(error);

  @override
  dynamic noSuchMethod(Invocation invocation) => super.noSuchMethod(invocation);
}

void main() {
  final gallery = componentIds['ImageGallery']!;

  Future<_Node> build(WidgetTester tester, Object? images) async {
    late _Node node;
    await tester.pumpWidget(
      MaterialApp(
        home: Scaffold(
          body: Builder(
            builder: (context) {
              node = _Node(context, {
                gallery.p('images'): images,
                gallery.p('initialPage'): 1,
              });
              return buildImageGallery(node);
            },
          ),
        ),
      ),
    );
    return node;
  }

  // Verifies: WGT-020.
  testWidgets('an item that does not decode is a placeholder page [WGT-020]', (
    tester,
  ) async {
    final node = await build(tester, [
      {'asset': 'ok'},
      {'asset': 'unknown'},
    ]);
    expect(tester.takeException(), isNull);
    expect(
      tester.widget<PageView>(find.byType(PageView)).childrenDelegate,
      isA<SliverChildBuilderDelegate>(),
    );
    expect(
      (tester.widget<PageView>(find.byType(PageView)).childrenDelegate
              as SliverChildBuilderDelegate)
          .estimatedChildCount,
      2,
    );
    expect(find.byIcon(Icons.broken_image_outlined), findsOneWidget);
    expect(node.reports, hasLength(1));
  });

  // Verifies: WGT-020.
  testWidgets('a value that is not a list is still missing [WGT-020]', (
    tester,
  ) async {
    await build(tester, 'nope');
    expect(tester.takeException(), isA<DecodeError>());
  });
}
