// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

/// The keypad of a secret that only the application can read (SEC-112,
/// ADR-0152). The keypad is a native view: it keeps the digits, seals them
/// and overwrites them. This file knows how many digits there are and, at
/// the end, the envelope.
library;

import 'dart:async';
import 'dart:convert';

import 'package:flutter/foundation.dart'
    show TargetPlatform, defaultTargetPlatform;
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:plux_flutter/src/verify/jcs.dart';

/// Whom a secret is sealed to, and what the runtime puts in the envelope.
@immutable
final class SecretReceiver {
  /// Creates the receiver.
  const SecretReceiver({
    required this.label,
    required this.application,
    required this.environment,
    required this.keyId,
    required this.public,
    required this.requestKeyAlias,
    required this.time,
  });

  /// The label of the application's messages.
  final String label;

  /// The application.
  final String application;

  /// Its environment.
  final String environment;

  /// The name of the key.
  final String keyId;

  /// The key: an uncompressed point of P-256.
  final Uint8List public;

  /// The alias of the request key, whose thumbprint the keypad itself reads.
  final String requestKeyAlias;

  /// The time by the application's clock.
  final DateTime time;
}

/// Finds the [SecretReceiver] of now.
typedef FindSecretReceiver = Future<SecretReceiver> Function();

/// Shows the native keypad made with the arguments, and says its channel
/// once it is there.
typedef SecretKeypad = Widget Function(
  Map<String, Object?> arguments,
  ValueChanged<MethodChannel> created,
);

const _viewType = 'dev.plux/secret_input';

/// The keypad of this platform.
Widget platformSecretKeypad(
  Map<String, Object?> arguments,
  ValueChanged<MethodChannel> created,
) {
  void ready(int id) => created(MethodChannel('$_viewType/$id'));
  const codec = StandardMessageCodec();
  return switch (defaultTargetPlatform) {
    TargetPlatform.android => AndroidView(
      viewType: _viewType,
      layoutDirection: TextDirection.ltr,
      creationParams: arguments,
      creationParamsCodec: codec,
      onPlatformViewCreated: ready,
    ),
    TargetPlatform.iOS => UiKitView(
      viewType: _viewType,
      layoutDirection: TextDirection.ltr,
      creationParams: arguments,
      creationParamsCodec: codec,
      onPlatformViewCreated: ready,
    ),
    // No other platform has the keypad, and none gets a weaker one.
    _ => const SizedBox.shrink(),
  };
}

/// `SecretInput`: the number of digits as dots over the native keypad.
final class SecretInputView extends StatefulWidget {
  /// Creates the input.
  const SecretInputView({
    super.key,
    required this.purpose,
    required this.subject,
    required this.nonce,
    required this.party,
    required this.minLength,
    required this.maxLength,
    required this.receiver,
    required this.onSealed,
    required this.onFailed,
    this.mixed = false,
    this.confirmLabel = '',
    this.backLabel = '',
    this.onChanged,
    this.onActivity,
    this.keypad = platformSecretKeypad,
  });

  /// What the secret is used for.
  final String purpose;

  /// The hash of what it is for, base64url of 32 bytes.
  final String subject;

  /// The application's one-time number, base64url of 32 bytes.
  final String nonce;

  /// The person as the application knows them, or empty.
  final String party;

  /// The fewest digits.
  final int minLength;

  /// The most digits; the last one seals the secret.
  final int maxLength;

  /// Whether the digits stand in another order each time.
  final bool mixed;

  /// What a screen reader says for the key that seals a shorter secret.
  final String confirmLabel;

  /// What a screen reader says for the key that takes back a digit.
  final String backLabel;

  /// Finds whom the secret is sealed to; null when the host app names no
  /// application with a request key.
  final FindSecretReceiver? receiver;

  /// Called with the envelope.
  final ValueChanged<String> onSealed;

  /// Called with what went wrong; the digits are gone.
  final ValueChanged<Object> onFailed;

  /// Called with the number of digits.
  final ValueChanged<int>? onChanged;

  /// Called on every key press, for the inactivity lock (SEC-094).
  final VoidCallback? onActivity;

  /// Shows the keypad; another one in tests.
  final SecretKeypad keypad;

  @override
  State<SecretInputView> createState() => _SecretInputViewState();
}

final class _SecretInputViewState extends State<SecretInputView> {
  MethodChannel? _channel;
  var _count = 0;
  var _sealing = false;

  void _created(MethodChannel channel) {
    if (!mounted) return;
    _channel?.setMethodCallHandler(null);
    _channel = channel..setMethodCallHandler(_heard);
  }

  Future<void> _heard(MethodCall call) async {
    if (!mounted) return;
    switch (call.method) {
      case 'count':
        final n = call.arguments as int;
        if (n == _count) return;
        setState(() => _count = n);
        widget.onActivity?.call();
        // The keypad forgets the digits when it seals; that is no input.
        if (!_sealing) widget.onChanged?.call(n);
      case 'done':
        await _seal();
    }
  }

  Future<void> _seal() async {
    final channel = _channel;
    if (channel == null || _sealing) return;
    _sealing = true;
    // One tick later the last dot is drawn.
    try {
      final find = widget.receiver;
      if (find == null) throw StateError('no application with a request key');
      await channel.invokeMethod<void>('enable', false);
      final to = await find();
      if (!mounted) return;
      final bound = <String, Object?>{
        'cell': to.application,
        'env': to.environment,
        'kid': to.keyId,
        'v': '1',
      };
      final sealed = await channel.invokeMapMethod<String, Object?>('seal', {
        'receiver': to.public,
        'info': utf8.encode('${to.label} pin envelope 1'),
        'bound': utf8.encode(canonicalJson(bound)),
        'purpose': widget.purpose,
        'hash': _bytes(widget.subject, 'subject'),
        'party': widget.party,
        'alias': to.requestKeyAlias,
        'nonce': _bytes(widget.nonce, 'nonce'),
        'time': _time(to.time),
      });
      if (!mounted) return;
      widget.onSealed(
        canonicalJson({
          ...bound,
          'ct': _text(sealed!['ct']! as Uint8List),
          'enc': _text(sealed['enc']! as Uint8List),
        }),
      );
    } on Object catch (e) {
      await _clear(channel);
      if (mounted) widget.onFailed(e);
    } finally {
      _sealing = false;
      if (mounted) await _tell(channel, 'enable', true);
    }
  }

  Future<void> _clear(MethodChannel channel) => _tell(channel, 'clear');

  /// Tells the keypad something it may no longer be there for.
  static Future<void> _tell(
    MethodChannel channel,
    String method, [
    Object? arguments,
  ]) async {
    try {
      await channel.invokeMethod<void>(method, arguments);
    } on MissingPluginException {
      // The view went away, and its digits with it.
    }
  }

  static Uint8List _bytes(String text, String name) {
    final Uint8List bytes;
    try {
      bytes = base64Url.decode(base64Url.normalize(text));
    } on FormatException {
      throw ArgumentError('$name is no base64url');
    }
    if (bytes.length != 32) throw ArgumentError('$name has not 32 bytes');
    return bytes;
  }

  static String _text(Uint8List b) => base64Url.encode(b).replaceAll('=', '');

  static String _time(DateTime t) => DateTime.fromMillisecondsSinceEpoch(
    t.millisecondsSinceEpoch,
    isUtc: true,
  ).toIso8601String();

  @override
  void didUpdateWidget(SecretInputView old) {
    super.didUpdateWidget(old);
    // What was typed belongs to what was asked for then.
    final channel = _channel;
    if (channel != null &&
        (old.purpose != widget.purpose ||
            old.subject != widget.subject ||
            old.nonce != widget.nonce ||
            old.party != widget.party)) {
      unawaited(_clear(channel));
    }
  }

  @override
  void dispose() {
    _channel?.setMethodCallHandler(null);
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final ink = theme.colorScheme.onSurface;
    final least = widget.minLength.clamp(4, 12);
    final most = widget.maxLength.clamp(least, 12);
    return Column(
      mainAxisSize: MainAxisSize.min,
      children: [
        Semantics(
          liveRegion: true,
          value: '$_count',
          child: Row(
            mainAxisSize: MainAxisSize.min,
            children: [
              for (var i = 0; i < most; i++)
                Container(
                  margin: const EdgeInsets.all(6),
                  width: 14,
                  height: 14,
                  decoration: BoxDecoration(
                    shape: BoxShape.circle,
                    color: i < _count ? ink : null,
                    border: Border.all(color: ink, width: 1.5),
                  ),
                ),
            ],
          ),
        ),
        const SizedBox(height: 16),
        SizedBox(
          width: 240,
          height: 240,
          // Another order or length makes another keypad.
          child: KeyedSubtree(
            key: ValueKey((least, most, widget.mixed, ink)),
            child: widget.keypad({
              'min': least,
              'max': most,
              'mixed': widget.mixed,
              'confirmLabel': widget.confirmLabel,
              'backLabel': widget.backLabel,
              'textColor': ink.toARGB32(),
              'textSize': theme.textTheme.headlineSmall?.fontSize ?? 24.0,
            }, _created),
          ),
        ),
      ],
    );
  }
}
