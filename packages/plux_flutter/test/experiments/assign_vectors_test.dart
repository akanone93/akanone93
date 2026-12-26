// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

/// The assignment vectors of `schema/testdata/assign`, which the server runs
/// for its text channels too (CHN-023): a person gets the same bucket, flag
/// value and variant in the app and on a text channel.
library;

import 'dart:convert';
import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:plux_flutter/src/experiments/assignment.dart';
import 'package:plux_flutter/src/experiments/control_models.dart';
import 'package:plux_flutter/src/experiments/targeting.dart';

final _vectors = Directory('../../schema/testdata/assign');

typedef _Json = Map<String, Object?>;

_Json _read(String name) =>
    jsonDecode(File('${_vectors.path}/$name').readAsStringSync()) as _Json;

List<_Json> _list(_Json doc, String name) =>
    (doc[name]! as List<Object?>).cast<_Json>();

/// The facts every file uses; a number is a double, as targeting has it.
final TargetingFacts _facts = {
  for (final MapEntry(:key, :value)
      in (_read('rules.json')['facts']! as _Json).entries)
    key: value is int ? value.toDouble() : value!,
};

/// A rule of the control document in the form this runtime stores: the
/// operands have their types. An operand that does not have the type it says
/// becomes a list, which no rule can hold.
Object _stored(_Json rule) {
  for (final group in ['all', 'any']) {
    if (rule[group] case final List<Object?> members) {
      return {
        group: [for (final m in members) _stored(m! as _Json)],
      };
    }
  }
  final type = rule['valueType'];
  final values = [
    for (final v in (rule['values']! as List<Object?>).cast<String>())
      switch (type) {
        'number' => double.tryParse(v) ?? const <Object>[],
        'bool' => bool.tryParse(v) ?? const <Object>[],
        _ => v,
      },
  ];
  final op = rule['operator'];
  return {
    'attribute': rule['attribute'],
    'operator': op,
    'value': op == 'in' || op == 'notIn' ? values : values.single,
  };
}

void main() {
  // Verifies: CHN-023, REL-050.
  test('buckets', () {
    final buckets = _list(_read('buckets.json'), 'buckets');
    expect(buckets, isNotEmpty);
    for (final v in buckets) {
      expect(
        bucketOf(v['salt']! as String, v['subject']! as String),
        v['bucket'],
        reason: '$v',
      );
    }
  });

  // Verifies: CHN-023, REL-051.
  test('targeting rules', () {
    for (final v in _list(_read('rules.json'), 'rules')) {
      final rule = TargetingRule.fromJson(_stored(v['rule']! as _Json));
      expect(
        rule?.matches(_facts) ?? false,
        v['matches'],
        reason: v['name']! as String,
      );
    }
  });

  // Verifies: CHN-023, ABT-002, ABT-004.
  test('variants', () {
    for (final v in _list(_read('variants.json'), 'experiments')) {
      final doc = v['experiment']! as _Json;
      final segment = doc['segment'];
      final experiment = ControlExperiment.fromJson({
        'layer': '',
        'layerStart': 0,
        'layerEnd': 0,
        'holdoutBp': 0,
        ...doc,
        'segment': segment == null ? null : _stored(segment as _Json),
      });
      expect(experiment, isNotNull, reason: v['name']! as String);
      for (final MapEntry(key: subject, value: want)
          in (v['variants']! as _Json).entries) {
        expect(
          drawVariant(experiment!, subject, _facts),
          want,
          reason: '${v['name']}: $subject',
        );
      }
    }
  });

  // Verifies: CHN-023, ABT-006.
  test('flags', () {
    for (final v in _list(_read('flags.json'), 'flags')) {
      final doc = v['flag']! as _Json;
      final flag = ControlFlag.fromJson({
        'key': doc['key'],
        'type': doc['type'] == 'bool' ? 'boolean' : doc['type'],
        'defaultValue': jsonDecode(doc['default']! as String),
        'segments': [
          for (final s
              in (doc['segments'] as List<Object?>? ?? const []).cast<_Json>())
            {
              'segment': s['segment'],
              'rule': _stored(s['rule']! as _Json),
              'value': jsonDecode(s['value']! as String),
            },
        ],
      });
      final want = v['value'] as String?;
      expect(
        flag?.valueFor(_facts),
        want == null ? null : jsonDecode(want),
        reason: v['name']! as String,
      );
    }
  });
}
