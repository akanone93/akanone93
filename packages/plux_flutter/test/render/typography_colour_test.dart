// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

// A typography token sets a text's type, not its colour (THM-001, build
// log row 465). On the phone every filled button whose label used a
// `typography.*` token read navy on indigo, about 2.8:1: the role's style
// came from the theme's text theme, which carries onSurface, and that
// colour overrode the button's onPrimary foreground.

import 'package:flutter/material.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:plux_flutter/plux_flutter.dart';

import '../support/compile.dart';
import '../support/harness.dart';

String _uuid(int n) =>
    '01c0c450-6c00-7000-8f53-${n.toRadixString(16).padLeft(12, '0')}';

Map<String, Object?> _label(int id, String data, Object style) => {
  'id': _uuid(id),
  'type': 'Text',
  'props': {'data': data, 'style': style},
};

/// A press handler; the test never presses.
const Map<String, Object?> _onPressed = {
  'onPressed': {
    'steps': [
      {'id': 'done', 'action': 'pop'},
    ],
  },
};

/// mt-buttons' and mt-k-dialog's labels: a FilledButton and a filled
/// CupertinoButton whose labels use typography tokens, a text on the
/// surface with one, and one that sets its own colour over a token.
final Map<String, Object?> _buttons = {
  'id': _uuid(1),
  'key': 'buttons',
  'kind': 'page',
  'pageKind': 'screen',
  'route': 'buttons',
  'schemaVersion': '1.0.0',
  'title': 'buttons',
  'root': {
    'id': _uuid(2),
    'type': 'Scaffold',
    'slots': {
      'body': {
        'id': _uuid(3),
        'type': 'Column',
        'children': [
          {
            'id': _uuid(4),
            'type': 'FilledButton',
            'events': _onPressed,
            'slots': {
              'child': _label(5, 'filled', {
                r'$token': 'typography.labelMedium',
              }),
            },
          },
          {
            'id': _uuid(6),
            'type': 'CupertinoButton',
            'props': {
              'color': {r'$token': 'color.primary'},
              'foregroundColor': {r'$token': 'color.onPrimary'},
            },
            'events': _onPressed,
            'slots': {
              'child': _label(7, 'cupertino', {
                r'$token': 'typography.bodyMedium',
              }),
            },
          },
          _label(8, 'surface', {r'$token': 'typography.bodyLarge'}),
          _label(9, 'own colour', {
            'base': {r'$token': 'typography.bodyLarge'},
            'color': '#FF0000',
          }),
        ],
      },
    },
  },
};

/// The maintainers app's colours, and typography tokens with no colour,
/// as a W3C typography token has none.
void _maintainersTheme(Map<String, Object?> theme) {
  final tokens = theme['tokens']! as Map<String, Object?>;
  Map<String, Object?> value(Object v) => {r'$value': v};
  tokens['color'] = {
    r'$type': 'color',
    'primary': value('#4F46E5'),
    'onPrimary': value('#FFFFFF'),
    'surface': value('#F8FAFC'),
    'onSurface': value('#0F172A'),
  };
  Map<String, Object?> type(int size, int weight) => value({
    'fontSize': {'unit': 'px', 'value': size},
    'fontWeight': weight,
  });
  tokens['typography'] = {
    r'$type': 'typography',
    'labelMedium': type(12, 500),
    'bodyMedium': type(14, 400),
    'bodyLarge': type(16, 400),
  };
}

/// The WCAG 2 contrast ratio of two opaque colours.
double _contrast(Color a, Color b) {
  final la = a.computeLuminance(), lb = b.computeLuminance();
  final (hi, lo) = la > lb ? (la, lb) : (lb, la);
  return (hi + 0.05) / (lo + 0.05);
}

void main() {
  late Harness h;
  setUp(() async => h = await Harness.create());
  tearDown(() => h.close());

  testWidgets(
    "a filled button's label in a typography token takes the button's "
    'foreground, at 4.5:1 or more, and a style that sets a colour keeps it '
    '[THM-001] (build log row 465)',
    (tester) async {
      final bundles = await tester.runAsync(
        () => compileDocuments('widgets', (dir) {
          // The `base` form of a text style is TextStyle revision 2.
          editJson('$dir/app.json', (d) => d['minRuntimeVersion'] = '0.6.0');
          editJson('$dir/theme.json', _maintainersTheme);
          addPage(dir, 'gallery', _buttons);
        }),
      );
      await tester.runAsync(
        () => h.startFrom(bundles!['']!, {
          'gallery': bundles['gallery']!,
        }, themeSource: PluxThemeSource.plux),
      );
      await tester.pumpWidget(
        const MaterialApp(home: PluxScope(child: PluxView('buttons'))),
      );
      await settle(tester);
      expect(tester.takeException(), isNull);

      Color colourOf(String text) => tester
          .renderObject<RenderParagraph>(find.text(text))
          .text
          .style!
          .color!;
      final scheme = Theme.of(tester.element(find.text('filled'))).colorScheme;

      final filled = colourOf('filled');
      expect(filled, scheme.onPrimary);
      expect(_contrast(filled, scheme.primary), greaterThanOrEqualTo(4.5));

      final cupertino = colourOf('cupertino');
      expect(cupertino, scheme.onPrimary);
      expect(_contrast(cupertino, scheme.primary), greaterThanOrEqualTo(4.5));

      final surface = colourOf('surface');
      expect(surface, scheme.onSurface);
      expect(_contrast(surface, scheme.surface), greaterThanOrEqualTo(4.5));

      expect(colourOf('own colour'), const Color(0xFFFF0000));
      // The token still sets the type.
      final body = Theme.of(tester.element(find.text('surface'))).textTheme;
      expect(
        tester
            .renderObject<RenderParagraph>(find.text('filled'))
            .text
            .style!
            .fontSize,
        body.labelMedium!.fontSize,
      );
      expect(
        h.errors.where((e) => e.code != PluxErrorCode.syncFailed),
        isEmpty,
      );
    },
  );
}
