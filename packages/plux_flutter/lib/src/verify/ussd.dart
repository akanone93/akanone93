// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

/// The manifest's `ussd` member (USSD-036): what to dial to reach the app
/// over USSD when the phone has no data connection.
library;

/// A dial string is stars, digits and one closing hash. Anything else could
/// make a phone do more than open a USSD session.
final _dialForm = RegExp(r'^\*[0-9]+(\*[0-9]+)*#$');

/// Whether [code] is a dial string.
bool isDialString(String code) => _dialForm.hasMatch(code);

/// The dial strings of an app.
final class UssdDialling {
  const UssdDialling._(this.dial, this._plugins, this._pages);

  /// Reads the member, or null when it is not one or any of its strings is
  /// not a dial string: the member is then ignored as a whole.
  static UssdDialling? tryParse(Object? json) {
    if (json is! Map<String, Object?>) return null;
    final dial = json['dial'];
    final list = json['pages'];
    if (list is! List<Object?> ||
        (dial != null && (dial is! String || !isDialString(dial)))) {
      return null;
    }
    final plugins = <String, String>{};
    final pages = <String, String>{};
    for (final p in list) {
      if (p
          case {
            'plugin': final String plugin,
            'page': final String page,
            'dial': final String code,
          }
          when isDialString(code)) {
        if (page.isEmpty) {
          plugins[plugin] = code;
        } else {
          pages[page] = code;
        }
      } else {
        return null;
      }
    }
    return UssdDialling._(dial as String?, plugins, pages);
  }

  /// What reaches the app itself, if anything does.
  final String? dial;

  /// Dial strings by plugin key, for the plugin's entry.
  final Map<String, String> _plugins;

  /// Dial strings by page route.
  final Map<String, String> _pages;

  /// What to dial for the page [route] of [plugin]: the page's own string,
  /// else the plugin's, else the app's.
  String? forPage(String route, String plugin) =>
      _pages[route] ?? _plugins[plugin] ?? dial;

  /// The member as it is stored with the release.
  Map<String, Object?> toJson() => {
    'dial': ?dial,
    'pages': [
      for (final e in _plugins.entries)
        {'plugin': e.key, 'page': '', 'dial': e.value},
      for (final e in _pages.entries)
        {'plugin': '', 'page': e.key, 'dial': e.value},
    ],
  };
}
