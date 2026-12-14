// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

import 'dart:typed_data';

import 'package:flutter/material.dart';
import 'package:flutter/semantics.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:plux_flutter/plux_flutter.dart';
import 'package:plux_flutter/src/bundle/container.dart';
import 'package:plux_flutter/src/bundle/fbs/bundle_fbs_generated.dart' as fbs;
import 'package:plux_flutter/src/l10n/locale_controller.dart';
import 'package:plux_flutter/src/schema/registry.g.dart';

import '../support/harness.dart';
import '../support/locale_bundle.dart';

WidgetDescriptor _widget(String type) =>
    widgetDescriptors.firstWhere((d) => d.type == type);

/// The gallery plugin bundle with its `layout` page replaced by [nodes] and
/// [strings] (index 0 must be empty, 1 the route `layout`).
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

fbs.ValueObjectBuilder _num(double d) =>
    fbs.ValueObjectBuilder(kind: fbs.ValueKind.Double, d: d);

void main() {
  late Harness h;
  setUp(() async => h = await Harness.create());
  tearDown(() => h.close());

  final column = _widget('Column');
  final slider = _widget('Slider');
  final linear = _widget('LinearProgressIndicator');
  final circular = _widget('CircularProgressIndicator');
  final range = _widget('RangeSlider');

  /// Shows [nodes] as the `layout` page; [german] gives the release
  /// German and switches the runtime to it, else the release has no locale
  /// data at all.
  Future<void> show(
    WidgetTester tester,
    List<fbs.NodeObjectBuilder> nodes, {
    bool german = false,
  }) async {
    final widgets = Harness.goldens.bundles['widgets/widgets.pxb']!;
    await tester.runAsync(
      () => h.startFrom(german ? withLocales(widgets, {'de': {}}) : widgets, {
        'gallery': _galleryWith(nodes, ['', 'layout', '55']),
      }),
    );
    await tester.pumpWidget(
      const MaterialApp(
        home: Scaffold(body: PluxScope(child: PluxView('layout'))),
      ),
    );
    await settle(tester);
    if (german) {
      await tester.runAsync(() async {
        Plux.setLocale(const Locale('de'));
        await Plux.container.read(localeControllerProvider.notifier).settled();
      });
      await settle(tester);
    }
  }

  List<fbs.NodeObjectBuilder> page({int? documentValue}) => [
    fbs.NodeObjectBuilder(widget: column.id, children: [1, 2, 3, 4]),
    fbs.NodeObjectBuilder(
      widget: slider.id,
      props: [
        fbs.PropObjectBuilder(id: slider.props['value'], value: _num(.27)),
      ],
    ),
    fbs.NodeObjectBuilder(
      widget: linear.id,
      props: [
        fbs.PropObjectBuilder(id: linear.props['value'], value: _num(.4)),
        if (documentValue != null)
          fbs.PropObjectBuilder(
            id: linear.props['semanticsValue'],
            value: fbs.ValueObjectBuilder(
              kind: fbs.ValueKind.String,
              s: documentValue,
            ),
          ),
      ],
    ),
    fbs.NodeObjectBuilder(
      widget: range.id,
      props: [
        fbs.PropObjectBuilder(
          id: range.props['values'],
          value: fbs.ValueObjectBuilder(
            kind: fbs.ValueKind.Object,
            entries: [
              fbs.EntryObjectBuilder(key: 1, value: _num(.2)),
              fbs.EntryObjectBuilder(key: 2, value: _num(.6)),
            ],
          ),
        ),
      ],
    ),
    fbs.NodeObjectBuilder(
      widget: circular.id,
      props: [
        fbs.PropObjectBuilder(id: circular.props['value'], value: _num(.18)),
      ],
    ),
  ];

  /// The values of every semantics node on the page, in tree order: the
  /// slider, the linear indicator, the range slider's two thumbs, the
  /// circular indicator.
  List<String> spoken(WidgetTester tester) {
    final out = <String>[];
    void walk(SemanticsNode n) {
      if (n.value.isNotEmpty) out.add(n.value);
      n.visitChildren((c) {
        walk(c);
        return true;
      });
    }

    walk(tester.getSemantics(find.byType(Column)));
    return out;
  }

  testWidgets('a slider and progress indicators read their percent in the '
      'locale\'s format, German "27 %" with a no-break space [I18N-011]', (
    tester,
  ) async {
    final handle = tester.ensureSemantics();
    await show(tester, page(), german: true);
    expect(spoken(tester), [
      '27\u00a0%',
      '40\u00a0%',
      '20\u00a0%',
      '60\u00a0%',
      '18\u00a0%',
    ]);
    handle.dispose();
  });

  testWidgets(
    'a release without locale data speaks the plain percent [I18N-011]',
    (tester) async {
      final handle = tester.ensureSemantics();
      await show(tester, page());
      expect(spoken(tester), ['27%', '40%', '20%', '60%', '18%']);
      handle.dispose();
    },
  );

  testWidgets('a value the document sets itself is kept [I18N-011]', (
    tester,
  ) async {
    final handle = tester.ensureSemantics();
    await show(tester, page(documentValue: 2), german: true);
    expect(spoken(tester), [
      '27\u00a0%',
      '55',
      '20\u00a0%',
      '60\u00a0%',
      '18\u00a0%',
    ]);
    handle.dispose();
  });
}
