// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

/// The JSON Schemas of host functions (HST-020, CR-0008).
library;

/// A JSON Schema of the few keywords a host function needs. A schema with any
/// other keyword is refused when it is read, so that nothing in it is
/// silently left unchecked.
final class ValueSchema {
  /// Reads [schema]; throws [ArgumentError] for one it cannot check in full.
  ValueSchema(Map<String, Object?> schema) : _schema = schema {
    _read(schema, r'$');
  }

  final Map<String, Object?> _schema;

  static const _types = {
    'object',
    'array',
    'string',
    'integer',
    'number',
    'boolean',
    'null',
  };
  static const _bounds = {
    'minLength',
    'maxLength',
    'minItems',
    'maxItems',
    'minimum',
    'maximum',
  };
  static const _notes = {'title', 'description'};

  static void _read(Object? schema, String at) {
    Never bad(String why) => throw ArgumentError('schema $at: $why');
    if (schema is! Map<String, Object?>) bad('is not an object');
    for (final MapEntry(:key, :value) in schema.entries) {
      if (_notes.contains(key)) continue;
      if (_bounds.contains(key)) {
        if (value is! num) bad('$key is not a number');
        continue;
      }
      switch (key) {
        case 'type':
          if (!_types.contains(value)) bad('unknown type $value');
        case 'properties':
          if (value is! Map<String, Object?>) bad('properties is no object');
          value.forEach((k, v) => _read(v, '$at.$k'));
        case 'required':
          if (value is! List || value.any((e) => e is! String)) {
            bad('required is no list of names');
          }
        case 'items':
          _read(value, '$at[]');
        case 'enum':
          if (value is! List || value.isEmpty) bad('enum is empty');
        case 'additionalProperties':
          if (value != false) bad('additionalProperties can only be false');
        default:
          bad('the keyword $key is not supported');
      }
    }
    if (schema['type'] == null && schema['enum'] == null) bad('has no type');
  }

  /// Where [value] first breaks the schema, or null when it fits. An object
  /// may hold only the properties the schema names. The answer names the
  /// place, never the value.
  String? check(Object? value) => _check(_schema, value, r'$', 0);

  static String? _check(
    Map<String, Object?> s,
    Object? v,
    String at,
    int depth,
  ) {
    if (depth > 32) return '$at is nested too deeply';
    final type = s['type'];
    final fits = switch (type) {
      null => true,
      'object' => v is Map<String, Object?>,
      'array' => v is List<Object?>,
      'string' => v is String,
      'integer' => v is int,
      'number' => v is num && v.isFinite,
      'boolean' => v is bool,
      _ => v == null,
    };
    if (!fits) return '$at is not of type $type';
    if (s['enum'] case final List<Object?> allowed) {
      if (!allowed.contains(v)) return '$at is not one of the allowed values';
    }
    bool outside(num n, String least, String most) =>
        n < (s[least] as num? ?? n) || n > (s[most] as num? ?? n);
    switch (v) {
      case final String t:
        if (outside(t.runes.length, 'minLength', 'maxLength')) {
          return '$at has the wrong length';
        }
      case final num n:
        if (outside(n, 'minimum', 'maximum')) return '$at is out of range';
      case final List<Object?> items:
        if (outside(items.length, 'minItems', 'maxItems')) {
          return '$at has the wrong number of items';
        }
        if (s['items'] case final Map<String, Object?> each) {
          for (var i = 0; i < items.length; i++) {
            final wrong = _check(each, items[i], '$at[$i]', depth + 1);
            if (wrong != null) return wrong;
          }
        }
      case final Map<String, Object?> object:
        final known =
            s['properties'] as Map<String, Object?>? ??
            const <String, Object?>{};
        for (final name in s['required'] as List<Object?>? ?? const []) {
          if (!object.containsKey(name)) return '$at.$name is missing';
        }
        for (final MapEntry(:key, :value) in object.entries) {
          final each = known[key];
          if (each is! Map<String, Object?>) {
            return '$at has a property the schema does not name';
          }
          final wrong = _check(each, value, '$at.$key', depth + 1);
          if (wrong != null) return wrong;
        }
    }
    return null;
  }
}
