// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

import 'package:flutter_test/flutter_test.dart';
import 'package:plux_rive/plux_rive.dart';
import 'package:rive/rive.dart' as rive;

/// The `dataBind` of a controller whose file has, or lacks, a default view
/// model instance, and a default view model to make a blank one of.
final class _Binder {
  _Binder(this.instance, {this.blank});

  final rive.ViewModelInstance? instance;
  final rive.ViewModelInstance? blank;
  final List<rive.DataBind> asked = [];

  rive.ViewModelInstance call(rive.DataBind bind) {
    asked.add(bind);
    final vmi = bind == rive.DataBind.auto() ? instance : blank;
    if (vmi == null) {
      throw rive.RiveDataBindException('no view model instance');
    }
    return vmi;
  }
}

final class _Instance implements rive.ViewModelInstance {
  @override
  dynamic noSuchMethod(Invocation invocation) => super.noSuchMethod(invocation);
}

void main() {
  test('a file with a default view model instance is bound to it, so what '
      'the file binds to it runs as in Rive\'s player [ANI-005]', () {
    final vmi = _Instance();
    final c = _Binder(vmi);
    expect(bindDefaultViewModel(c.call), same(vmi));
    expect(c.asked, [rive.DataBind.auto()]);
  });

  test('a file whose view model has no exported instance is bound to a '
      'blank one, as Rive\'s player does [ANI-005]', () {
    final blank = _Instance();
    final c = _Binder(null, blank: blank);
    expect(bindDefaultViewModel(c.call), same(blank));
    expect(c.asked, [rive.DataBind.auto(), rive.DataBind.empty()]);
  });

  test('a file without a view model plays its inputs alone [ANI-005]', () {
    final c = _Binder(null);
    expect(bindDefaultViewModel(c.call), isNull);
    expect(c.asked, [rive.DataBind.auto(), rive.DataBind.empty()]);
  });
}
