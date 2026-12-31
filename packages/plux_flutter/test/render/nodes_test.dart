// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

import 'dart:typed_data';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:http/http.dart' as http;
import 'package:http/testing.dart';
import 'package:plux_flutter/plux_flutter.dart';
import 'package:plux_flutter/src/bundle/container.dart';
import 'package:plux_flutter/src/bundle/fbs/bundle_fbs_generated.dart' as fbs;
import 'package:plux_flutter/src/render/generated/render.g.dart';
import 'package:plux_flutter/src/render/scope.dart';
import 'package:plux_flutter/src/schema/registry.g.dart';

import '../support/harness.dart';

WidgetDescriptor _widget(String type) =>
    widgetDescriptors.firstWhere((d) => d.type == type);

/// The gallery plugin bundle with its `layout` page replaced by a page of
/// [nodes] and [strings] (index 0 must be empty, 1 the route `layout`):
/// runtime cases the compiler never writes, such as a widget from a newer
/// registry or a value of the wrong kind.
Uint8List _galleryWith(
  List<fbs.NodeObjectBuilder> nodes,
  List<String> strings,
) {
  final gallery = Harness.goldens.bundles['widgets/gallery.pxb']!;
  final c = BundleContainer.parse(gallery);
  final sections = <Section>[];
  for (final s in c.sections) {
    if (s.kind == SectionKind.page) {
      final page = fbs.Page(s.data);
      if (page.strings![page.route] == 'layout') {
        final data = fbs.PageObjectBuilder(
          id: fbs.UuidObjectBuilder(hi: page.id!.hi, lo: page.id!.lo),
          key: 1,
          route: 1,
          nodes: nodes,
          strings: strings,
        ).toBytes('PXPG');
        sections.add(Section(s.kind, s.id, s.hash, data));
        continue;
      }
    }
    sections.add(s);
  }
  return encodeBundle(BundleKinds.plugin, sections);
}

/// The requests [_goneClient] answered in this isolate. The client factory
/// is sent to the sync isolate too, so it is a top-level function, and the
/// sync isolate counts in its own copy.
var _imageRequests = 0;

/// A client for which every URL is gone.
http.Client _goneClient() => MockClient((_) async {
  _imageRequests++;
  return http.Response('gone', 404);
});

fbs.ValueObjectBuilder _str(int s) =>
    fbs.ValueObjectBuilder(kind: fbs.ValueKind.String, s: s);

void main() {
  late Harness h;
  setUp(() async => h = await Harness.create());
  tearDown(() => h.close());

  final column = _widget('Column');
  final text = _widget('Text');

  Future<void> show(WidgetTester tester, Uint8List gallery) async {
    await tester.runAsync(
      () => h.startFrom(Harness.goldens.bundles['widgets/widgets.pxb']!, {
        'gallery': gallery,
      }),
    );
    await tester.pumpWidget(
      const MaterialApp(home: PluxScope(child: PluxView('layout'))),
    );
    await settle(tester);
  }

  List<PluxErrorCode> codes() => [
    for (final e in h.errors)
      if (e.code != PluxErrorCode.syncFailed) e.code,
  ];

  testWidgets(
    'PositionedDirectional places its child by start and end, which follow the reading direction [WGT-002]',
    (tester) async {
      final sized = _widget('SizedBox');
      final stack = _widget('Stack');
      final positioned = _widget('PositionedDirectional');
      fbs.ValueObjectBuilder num(double d) =>
          fbs.ValueObjectBuilder(kind: fbs.ValueKind.Double, d: d);
      List<fbs.NodeObjectBuilder> pinned(
        int first,
        fbs.TextDirectionOverride direction,
        int label,
      ) => [
        fbs.NodeObjectBuilder(
          widget: sized.id,
          props: [
            fbs.PropObjectBuilder(id: sized.props['height'], value: num(40)),
          ],
          slots: [
            fbs.SlotFillObjectBuilder(
              id: sized.slots['child'],
              nodes: [first + 1],
            ),
          ],
        ),
        fbs.NodeObjectBuilder(
          widget: stack.id,
          children: [first + 2],
          direction: direction,
        ),
        fbs.NodeObjectBuilder(
          widget: positioned.id,
          props: [
            fbs.PropObjectBuilder(
              id: positioned.props['start'],
              value: num(10),
            ),
            fbs.PropObjectBuilder(id: positioned.props['top'], value: num(0)),
          ],
          slots: [
            fbs.SlotFillObjectBuilder(
              id: positioned.slots['child'],
              nodes: [first + 3],
            ),
          ],
        ),
        fbs.NodeObjectBuilder(
          widget: text.id,
          props: [
            fbs.PropObjectBuilder(id: text.props['data'], value: _str(label)),
          ],
        ),
      ];
      await show(
        tester,
        _galleryWith(
          [
            fbs.NodeObjectBuilder(widget: column.id, children: [1, 5]),
            ...pinned(1, fbs.TextDirectionOverride.Ltr, 2),
            ...pinned(5, fbs.TextDirectionOverride.Rtl, 3),
          ],
          ['', 'layout', 'ltr', 'rtl'],
        ),
      );
      expect(codes(), isEmpty);
      final width = tester.getSize(find.byType(PluxView)).width;
      expect(tester.getTopLeft(find.text('ltr')).dx, 10);
      expect(tester.getTopRight(find.text('rtl')).dx, width - 10);
    },
  );

  testWidgets(
    'unknown widgets, native slots and bad values are contained; testId and semantics apply [WGT-014] [WGT-013] [RT-020]',
    (tester) async {
      await show(
        tester,
        _galleryWith(
          [
            fbs.NodeObjectBuilder(widget: column.id, children: [1, 2, 3, 4]),
            fbs.NodeObjectBuilder(widget: 9999),
            fbs.NodeObjectBuilder(widget: 0, nativeSlot: 3),
            fbs.NodeObjectBuilder(
              widget: text.id,
              props: [
                fbs.PropObjectBuilder(id: text.props['data'], value: _str(2)),
              ],
              testId: 4,
              hints: 1,
            ),
            fbs.NodeObjectBuilder(
              widget: text.id,
              props: [
                fbs.PropObjectBuilder(id: text.props['data'], value: _str(2)),
                // maxLines is an int; a string cannot be decoded.
                fbs.PropObjectBuilder(
                  id: text.props['maxLines'],
                  value: _str(2),
                ),
              ],
            ),
          ],
          ['', 'layout', 'survivor', 'StoreMap', 'survivor-id'],
        ),
      );
      expect(find.text('survivor'), findsNWidgets(2));
      expect(find.textContaining('widget 9999'), findsOneWidget);
      // A native slot the host does not register (ADR-0041).
      expect(find.textContaining('StoreMap'), findsOneWidget);
      expect(
        codes(),
        containsAll([
          PluxErrorCode.unknownWidget,
          PluxErrorCode.nativeSlotNotRegistered,
          PluxErrorCode.propValueInvalid,
        ]),
      );
      expect(codes(), isNot(contains(PluxErrorCode.nodeBuildFailed)));
      expect(
        tester
            .widget<Semantics>(
              find
                  .ancestor(
                    of: find.text('survivor').first,
                    matching: find.byType(Semantics),
                  )
                  .first,
            )
            .properties
            .identifier,
        'survivor-id',
      );
      expect(
        find.ancestor(
          of: find.text('survivor').first,
          matching: find.byType(RepaintBoundary),
        ),
        findsWidgets,
      );
    },
  );

  testWidgets(
    'a property of a newer widget catalogue is ignored without an error [BND-018]',
    (tester) async {
      await show(
        tester,
        _galleryWith(
          [
            fbs.NodeObjectBuilder(widget: column.id, children: [1]),
            fbs.NodeObjectBuilder(
              widget: text.id,
              props: [
                fbs.PropObjectBuilder(id: text.props['data'], value: _str(2)),
                fbs.PropObjectBuilder(id: 9999, value: _str(1)),
              ],
            ),
          ],
          ['', 'from the future', 'as before'],
        ),
      );
      expect(find.text('as before'), findsOneWidget);
      expect(codes(), isEmpty);
      expect(tester.takeException(), isNull);
    },
  );

  testWidgets(
    'a required value that cannot be produced shows the page fallback [RT-020] [SYN-006]',
    (tester) async {
      await show(
        tester,
        _galleryWith(
          [
            fbs.NodeObjectBuilder(widget: column.id, children: [1]),
            fbs.NodeObjectBuilder(
              widget: text.id,
              props: [
                // data is required; an int is not a string.
                fbs.PropObjectBuilder(
                  id: text.props['data'],
                  value: fbs.ValueObjectBuilder(kind: fbs.ValueKind.Int, i: 3),
                ),
              ],
            ),
          ],
          ['', 'layout'],
        ),
      );
      expect(find.text('fallback PLX-4001'), findsOneWidget);
      expect(codes(), contains(PluxErrorCode.nodeBuildFailed));
      expect(
        h.errors.map((e) => e.message),
        contains(contains('gallery/layout/1')),
        reason: 'the report names the node path',
      );
    },
  );

  testWidgets(
    'sections above 64 KiB are checked off the UI isolate before the page builds [SEC-052] [BND-006]',
    (tester) async {
      final big = 'x' * (70 * 1024);
      await show(
        tester,
        _galleryWith(
          [
            fbs.NodeObjectBuilder(
              widget: text.id,
              props: [
                fbs.PropObjectBuilder(id: text.props['data'], value: _str(2)),
              ],
            ),
          ],
          ['', 'layout', 'large page', big],
        ),
      );
      expect(find.text('large page'), findsOneWidget);
    },
  );

  testWidgets(
    'a tap wrapper with an explicit label reads that label once, not its '
    'content as well [A11Y-001] (build log row 382)',
    (tester) async {
      // Apply Register's category tiles read "Education, Education": an
      // InkWell labelled "Education" around the text "Education".
      final inkWell = _widget('InkWell');
      final card = _widget('Card');
      final handle = tester.ensureSemantics();
      await show(
        tester,
        _galleryWith(
          [
            // An InkWell needs a Material above it: the card is one.
            fbs.NodeObjectBuilder(
              widget: card.id,
              slots: [
                fbs.SlotFillObjectBuilder(id: card.slots['child'], nodes: [1]),
              ],
            ),
            fbs.NodeObjectBuilder(
              widget: inkWell.id,
              semantics: fbs.SemanticsObjectBuilder(
                label: _str(2),
                button: true,
              ),
              slots: [
                fbs.SlotFillObjectBuilder(
                  id: inkWell.slots['child'],
                  nodes: [2],
                ),
              ],
            ),
            fbs.NodeObjectBuilder(
              widget: text.id,
              props: [
                fbs.PropObjectBuilder(id: text.props['data'], value: _str(2)),
              ],
            ),
          ],
          ['', 'layout', 'Education'],
        ),
      );
      expect(find.text('Education'), findsOneWidget, reason: 'it is shown');
      expect(
        find.bySemanticsLabel(RegExp('Education.*Education', dotAll: true)),
        findsNothing,
      );
      expect(find.bySemanticsLabel('Education'), findsOneWidget);
      handle.dispose();
    },
  );

  testWidgets('a list builds only the items on screen [RT-011] [WGT-012]', (
    tester,
  ) async {
    final list = _widget('ListView');
    await show(
      tester,
      _galleryWith(
        [
          fbs.NodeObjectBuilder(
            widget: list.id,
            props: [
              fbs.PropObjectBuilder(
                id: list.props['items'],
                value: fbs.ValueObjectBuilder(
                  kind: fbs.ValueKind.List,
                  items: [
                    for (var i = 0; i < 1000; i++)
                      fbs.ValueObjectBuilder(kind: fbs.ValueKind.Int, i: i),
                  ],
                ),
              ),
            ],
            slots: [
              fbs.SlotFillObjectBuilder(id: list.slots['item'], nodes: [1]),
            ],
          ),
          fbs.NodeObjectBuilder(
            widget: text.id,
            props: [
              fbs.PropObjectBuilder(id: text.props['data'], value: _str(2)),
            ],
          ),
        ],
        ['', 'layout', 'row'],
      ),
    );
    final built = find.text('row').evaluate().length;
    expect(built, greaterThan(5));
    expect(built, lessThan(100), reason: 'of 1000 items, only those in view');
  });

  // A page whose root is a [type] collection with no items and [props], its
  // [slot] filled with the text `shown`, below a host RefreshIndicator; the
  // result counts the refreshes.
  Future<int Function()> pullable(
    WidgetTester tester,
    String type,
    String slot, [
    List<fbs.PropObjectBuilder> Function(WidgetDescriptor list)? props,
  ]) async {
    final list = _widget(type);
    var refreshed = 0;
    await tester.runAsync(
      () => h.startFrom(Harness.goldens.bundles['widgets/widgets.pxb']!, {
        'gallery': _galleryWith(
          [
            fbs.NodeObjectBuilder(
              widget: list.id,
              props: props?.call(list) ?? const [],
              slots: [
                fbs.SlotFillObjectBuilder(id: list.slots[slot], nodes: [1]),
              ],
            ),
            fbs.NodeObjectBuilder(
              widget: text.id,
              props: [
                fbs.PropObjectBuilder(id: text.props['data'], value: _str(2)),
              ],
            ),
          ],
          ['', 'layout', 'shown', 'error'],
        ),
      }),
    );
    await tester.pumpWidget(
      MaterialApp(
        home: Scaffold(
          body: RefreshIndicator(
            onRefresh: () async {
              refreshed++;
            },
            child: const PluxScope(child: PluxView('layout')),
          ),
        ),
      ),
    );
    await settle(tester);
    return () => refreshed;
  }

  Future<void> pull(WidgetTester tester) async {
    await tester.fling(find.text('shown'), const Offset(0, 300), 1000);
    // The indicator snaps back over two frames before it starts the refresh.
    await tester.pump(const Duration(seconds: 1));
    await tester.pump(const Duration(seconds: 1));
    await settle(tester);
  }

  for (final type in ['ListView', 'GridView']) {
    testWidgets(
      'a $type with no items stays a scroll view below its empty slot, so '
      'pull to refresh fires (build log row 394) [WGT-012]',
      (tester) async {
        final refreshed = await pullable(tester, type, 'empty');
        expect(find.text('shown'), findsOneWidget);
        await pull(tester);
        expect(refreshed(), 1);
        expect(codes(), isEmpty);
      },
    );
  }

  testWidgets(
    'a ListView showing its error slot stays a scroll view, so pull to '
    'refresh fires (build log row 394) [WGT-012]',
    (tester) async {
      final refreshed = await pullable(
        tester,
        'ListView',
        'error',
        (list) => [
          fbs.PropObjectBuilder(id: list.props['status'], value: _str(3)),
        ],
      );
      expect(find.text('shown'), findsOneWidget);
      await pull(tester);
      expect(refreshed(), 1);
      expect(codes(), isEmpty);
    },
  );

  testWidgets(
    'a slot that holds a scroll view of its own lays out, as it is given '
    'the viewport rather than measured (build log row 394) [WGT-012]',
    (tester) async {
      final list = _widget('ListView');
      await tester.runAsync(
        () => h.startFrom(Harness.goldens.bundles['widgets/widgets.pxb']!, {
          'gallery': _galleryWith(
            [
              fbs.NodeObjectBuilder(
                widget: list.id,
                props: [
                  fbs.PropObjectBuilder(
                    id: list.props['status'],
                    value: _str(2),
                  ),
                ],
                slots: [
                  fbs.SlotFillObjectBuilder(
                    id: list.slots['loading'],
                    nodes: [1],
                  ),
                ],
              ),
              // A list of placeholders while the real one loads.
              fbs.NodeObjectBuilder(widget: list.id),
            ],
            ['', 'layout', 'loading'],
          ),
        }),
      );
      await tester.pumpWidget(
        const MaterialApp(
          home: Scaffold(body: PluxScope(child: PluxView('layout'))),
        ),
      );
      await settle(tester);
      expect(tester.takeException(), isNull);
      expect(find.byType(Scrollable), findsNWidgets(2));
      expect(codes(), isEmpty);
    },
  );

  testWidgets(
    'a ListView\'s empty slot fills the list\'s viewport inside its padding '
    '(build log row 394) [WGT-012]',
    (tester) async {
      fbs.ValueObjectBuilder num(double d) =>
          fbs.ValueObjectBuilder(kind: fbs.ValueKind.Double, d: d);
      await pullable(
        tester,
        'ListView',
        'empty',
        (list) => [
          fbs.PropObjectBuilder(
            id: list.props['padding'],
            value: fbs.ValueObjectBuilder(
              kind: fbs.ValueKind.Object,
              entries: [
                fbs.EntryObjectBuilder(
                  key: EdgeInsetsFields.horizontal,
                  value: num(16),
                ),
                fbs.EntryObjectBuilder(
                  key: EdgeInsetsFields.top,
                  value: num(24),
                ),
                fbs.EntryObjectBuilder(
                  key: EdgeInsetsFields.bottom,
                  value: num(8),
                ),
              ],
            ),
          ),
        ],
      );
      final viewport = tester.getRect(find.byType(Scrollable));
      expect(
        tester.getRect(find.text('shown')),
        Rect.fromLTRB(
          viewport.left + 16,
          viewport.top + 24,
          viewport.right - 16,
          viewport.bottom - 8,
        ),
      );
      expect(codes(), isEmpty);
    },
  );

  testWidgets(
    'an image URL off the plugin\'s domains, or not HTTPS, is blocked and '
    'contained [SEC-080] [AST-002]',
    (tester) async {
      final image = _widget('Image');
      fbs.NodeObjectBuilder img(int url) => fbs.NodeObjectBuilder(
        widget: image.id,
        props: [
          fbs.PropObjectBuilder(
            id: image.props['source'],
            value: fbs.ValueObjectBuilder(
              kind: fbs.ValueKind.Object,
              entries: [
                fbs.EntryObjectBuilder(
                  key: ImageSourceFields.url,
                  value: _str(url),
                ),
              ],
            ),
          ),
          fbs.PropObjectBuilder(
            id: image.props['width'],
            value: fbs.ValueObjectBuilder(kind: fbs.ValueKind.Double, d: 20),
          ),
        ],
      );
      await show(
        tester,
        _galleryWith(
          [
            fbs.NodeObjectBuilder(widget: column.id, children: [1, 2, 3]),
            img(2),
            img(3),
            fbs.NodeObjectBuilder(
              widget: text.id,
              props: [
                fbs.PropObjectBuilder(id: text.props['data'], value: _str(4)),
              ],
            ),
          ],
          [
            '',
            'layout',
            'https://evil.example.net/a.png',
            'http://example.com/a.png',
            'still here',
          ],
        ),
      );
      expect(find.text('still here'), findsOneWidget);
      expect(find.byType(Image), findsNothing);
      expect(
        h.errors.where((e) => e.code == PluxErrorCode.outboundRequestBlocked),
        hasLength(2),
      );
    },
  );

  testWidgets(
    'an image that fails to load is fetched and reported once however often '
    'its page is built, and again once the network is back [AST-002] '
    '[RT-014] (build log row 470)',
    (tester) async {
      _imageRequests = 0;
      final image = _widget('Image');
      fbs.NodeObjectBuilder img(int url) => fbs.NodeObjectBuilder(
        widget: image.id,
        props: [
          fbs.PropObjectBuilder(
            id: image.props['source'],
            value: fbs.ValueObjectBuilder(
              kind: fbs.ValueKind.Object,
              entries: [
                fbs.EntryObjectBuilder(
                  key: ImageSourceFields.url,
                  value: _str(url),
                ),
              ],
            ),
          ),
          fbs.PropObjectBuilder(
            id: image.props['width'],
            value: fbs.ValueObjectBuilder(kind: fbs.ValueKind.Double, d: 20),
          ),
        ],
      );
      await tester.runAsync(
        () => h.startFrom(Harness.goldens.bundles['widgets/widgets.pxb']!, {
          'gallery': _galleryWith(
            [
              fbs.NodeObjectBuilder(widget: column.id, children: [1]),
              img(2),
            ],
            ['', 'layout', 'https://example.com/gone.png'],
          ),
        }, client: _goneClient),
      );
      // The page is shown three times, as a page left and opened again
      // is, and built again on each: a new theme, a new text scale.
      Future<void> showPage(double scale) async {
        await tester.pumpWidget(const SizedBox());
        await tester.pumpWidget(
          MaterialApp(
            theme: ThemeData(useMaterial3: scale > 1),
            home: MediaQuery(
              data: MediaQueryData(textScaler: TextScaler.linear(scale)),
              child: const PluxScope(child: PluxView('layout')),
            ),
          ),
        );
        await settle(tester);
        await tester.pumpWidget(
          MaterialApp(
            theme: ThemeData(useMaterial3: scale <= 1),
            home: MediaQuery(
              data: MediaQueryData(textScaler: TextScaler.linear(scale)),
              child: const PluxScope(child: PluxView('layout')),
            ),
          ),
        );
        await settle(tester);
      }

      Iterable<PluxException> of(PluxErrorCode code) =>
          h.errors.where((e) => e.code == code);

      for (final scale in [1.0, 1.5, 2.0]) {
        await showPage(scale);
      }
      expect(tester.takeException(), isNull);
      expect(_imageRequests, 1, reason: 'a failed URL is not fetched again');
      expect(of(PluxErrorCode.propValueInvalid), hasLength(1));

      // The host says the network is back: the image is tried again.
      Plux.setNetworkAvailable(true);
      await showPage(1);
      expect(_imageRequests, 2);
      expect(of(PluxErrorCode.propValueInvalid), hasLength(2));
    },
  );

  testWidgets('a node outside a page is a programming error', (tester) async {
    await tester.pumpWidget(const SizedBox());
    expect(
      () => RenderScope.of(tester.element(find.byType(SizedBox))),
      throwsStateError,
    );
  });
}
