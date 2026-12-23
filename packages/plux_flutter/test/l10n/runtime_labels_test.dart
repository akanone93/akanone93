// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

import 'dart:convert';
import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:plux_flutter/src/l10n/runtime_strings.dart';
import 'package:plux_flutter/src/secure/inactivity_lock.dart';
import 'package:plux_flutter/src/secure/kyc.dart';
import 'package:plux_flutter/src/secure/masking.dart';
import 'package:plux_flutter/src/secure/otp.dart';
import 'package:plux_flutter/src/secure/secure_ui.dart';
import 'package:plux_flutter/src/secure/widgets.dart';
import 'package:plux_flutter/src/security/security_config.dart';

import '../secure/secure_pages_test.dart' show FakeBiometrics, FakeClock;

/// The labels the runtime's own widgets show and speak, in the locale of the
/// page (I18N-004, A11Y-001). Under German the German walk heard and saw
/// "One-time code", "0 of 6 digits entered", "Delete" and the lock screen in
/// English (build log rows 477 and 479).
void main() {
  final german = () {
    final raw = jsonDecode(
      File('../../schema/l10n/plux/de.json').readAsStringSync(),
    ) as Map<String, Object?>;
    return RuntimeStrings({for (final e in raw.entries) e.key: '${e.value}'});
  }();

  Widget app(Widget child) => MaterialApp(
    home: PluxRuntimeStringsScope(
      strings: german,
      child: Scaffold(body: Center(child: child)),
    ),
  );

  testWidgets('a one-time code field is labelled in the locale [I18N-004]', (
    tester,
  ) async {
    final controller = TextEditingController();
    addTearDown(controller.dispose);
    await tester.pumpWidget(
      app(
        OtpInputView(
          controller: controller,
          format: const OtpFormat(length: 6),
          autofill: false,
          onCompleted: (_) {},
        ),
      ),
    );
    expect(find.text('Einmalcode'), findsOneWidget);
    expect(find.text('One-time code'), findsNothing);
    await tester.enterText(find.byType(TextField), 'ab');
    await tester.pump();
    expect(find.text('Das ist kein gültiger Code.'), findsOneWidget);
  });

  testWidgets('a PIN pad speaks in the locale [I18N-004] [A11Y-001]', (
    tester,
  ) async {
    final handle = tester.ensureSemantics();
    await tester.pumpWidget(
      app(SecurePinPadView(length: 6, onCompleted: (_) {})),
    );
    expect(
      find.bySemanticsLabel('Löschen'),
      findsOneWidget,
      reason: 'the delete key',
    );
    final pin = tester.getSemantics(find.bySemanticsLabel('PIN'));
    expect(pin.value, '0 von 6 Ziffern eingegeben');
    handle.dispose();
  });

  testWidgets('a secure field and a masked value toggle in the locale '
      '[I18N-004]', (tester) async {
    final controller = TextEditingController();
    addTearDown(controller.dispose);
    final handle = tester.ensureSemantics();
    await tester.pumpWidget(
      app(
        Column(
          children: [
            SecureTextFieldView(controller: controller),
            const MaskedNode(revealed: Text('4111')),
          ],
        ),
      ),
    );
    expect(find.byTooltip('Anzeigen'), findsOneWidget);
    expect(find.byTooltip('Wert anzeigen'), findsOneWidget);
    expect(find.bySemanticsLabel('Verborgener Wert'), findsOneWidget);
    handle.dispose();
  });

  // vf-id and vf-selfie showed "Fit the whole document inside the frame.",
  // "Take photo" and "Use photo" under German (build log row 478).
  testWidgets('a KYC capture step is in the locale [I18N-004]', (tester) async {
    await tester.pumpWidget(
      app(
        SingleChildScrollView(
          child: KycCameraCaptureView(
            mode: 'document',
            capture: () async => const KycShot(
              path: '/private/a.jpg',
              reference: 'pf-1',
              problems: ['blurry'],
            ),
            onCaptured: (_) {},
          ),
        ),
      ),
    );
    expect(
      find.text('Bringen Sie das ganze Dokument in den Rahmen.'),
      findsWidgets,
    );
    await tester.tap(find.text('Foto aufnehmen'));
    await tester.pump();
    expect(
      find.text(
        'Das Foto ist unscharf. Halten Sie die Kamera ruhig und nehmen Sie '
        'es erneut auf.',
      ),
      findsOneWidget,
    );
    expect(find.text('Erneut aufnehmen'), findsOneWidget);
    expect(find.text('Foto verwenden'), findsOneWidget);
  });

  testWidgets('the lock screen is in the locale [I18N-004]', (tester) async {
    final bio = FakeBiometrics();
    final lock = InactivityLock(
      settings: ValueNotifier(
        SecuritySettings.fromDocument({
          'overrides': {'inactivityLock': true, 'inactivityLockTimeout': 120},
        }),
      ),
      clock: FakeClock(),
      biometrics: bio,
    );
    addTearDown(lock.dispose);
    await tester.pumpWidget(app(LockScreen(lock: lock)));
    await tester.pump();
    expect(find.text('Gesperrt'), findsOneWidget);
    expect(find.text('Entsperren'), findsOneWidget);
    expect(bio.asked, ['Zum Fortfahren entsperren']);
  });
}
