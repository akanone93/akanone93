// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

import 'package:flutter/material.dart';

/// The native screen plugin pages open as `native:profile`.
class ProfileScreen extends StatelessWidget {
  /// Shows the profile of [userId].
  const ProfileScreen({required this.userId, super.key});

  /// The user the plugin page named.
  final String userId;

  @override
  Widget build(BuildContext context) => Scaffold(
    appBar: AppBar(title: const Text('Native profile')),
    body: Column(
      children: [
        Text('User $userId'),
        FilledButton(
          onPressed: () => Navigator.of(context).pop(true),
          child: const Text('Confirm profile'),
        ),
      ],
    ),
  );
}

/// The host's own widget inside a plugin page: a button counting its taps.
class NativeCounter extends StatefulWidget {
  /// Shows [label] and calls [onTap] with the count.
  const NativeCounter({required this.label, required this.onTap, super.key});

  /// The label the plugin page binds.
  final String label;

  /// Called with the number of taps so far.
  final ValueChanged<int> onTap;

  @override
  State<NativeCounter> createState() => _NativeCounterState();
}

class _NativeCounterState extends State<NativeCounter> {
  var _count = 0;

  @override
  Widget build(BuildContext context) => OutlinedButton(
    onPressed: () {
      setState(() => _count++);
      widget.onTap(_count);
    },
    child: Text('${widget.label}: $_count'),
  );
}
