// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

/// The device's push token, by which the server wakes the app for a control
/// check (SYN-060, Q22).
library;

import 'package:flutter/foundation.dart';

/// The token a push service gave this installation of the app. The host's
/// push SDK obtains it; Plux ships none.
@immutable
final class PluxPushToken {
  /// The registration token of Firebase Cloud Messaging.
  const PluxPushToken.fcm(this.value) : provider = 'PUSH_PROVIDER_FCM';

  /// The device token of Apple's push service, in hexadecimal.
  const PluxPushToken.apns(this.value) : provider = 'PUSH_PROVIDER_APNS';

  /// The token itself.
  final String value;

  /// The service, as the server's contract names it.
  @internal
  final String provider;

  @override
  bool operator ==(Object other) =>
      other is PluxPushToken &&
      other.value == value &&
      other.provider == provider;

  @override
  int get hashCode => Object.hash(value, provider);

  /// Never the token: it addresses this device.
  @override
  String toString() => 'PluxPushToken($provider)';
}
