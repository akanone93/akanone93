<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: Apache-2.0
-->

# Mini apps

A host app can run Plux apps of others inside its own frame. Each has a runtime of its own: releases, state, stored data,
keys, theme and grants are separate ([ADR-0157](../adr/0157-mini-apps.md)).

```dart
final app = await PluxMiniApp.open(
  PluxMiniAppConfig(
    appId: 'app_partner',
    name: 'Partner',
    endpoint: Uri.parse('https://plux.partner.example'),
    rootKeys: partnerKeys,
    user: PluxUser(id: idForPartner),
    functions: {
      'askConsent': PluxHostFunction.presents(
        permission: 'consent',
        input: const {
          'type': 'object',
          'required': ['scope'],
          'properties': {
            'scope': {'type': 'string', 'maxLength': 40},
          },
        },
        output: const {'type': 'boolean'},
        page: (call) => ConsentPage(call),
      ),
    },
    allows: (function, permission) => partnerMay(permission),
  ),
);

// In a page of the host:
PluxMiniAppView(app: app, onEnded: (why) => Navigator.pop(context));
```

- **User ID.** Compute a different one for each mini app, for example with an HMAC of the user and the app ID on your
  server. Never pass your own ID.
- **Functions.** A document of the mini app calls one with the step `callNative`. The runtime checks name, rate (30 calls a
  minute unless you set it) and input, asks `allows`, runs your code and checks the output. The schema knows `type`,
  `properties`, `required`, `items`, `enum`, `minLength`, `maxLength`, `minItems`, `maxItems`, `minimum` and `maximum`; any
  other keyword is refused when the function is made.
- **A page of the host** lies above the mini app and shows its name. Close it with `Navigator.pop(context, output)`; closing
  it without an output cancels the call.
- **Device APIs.** None, unless you name them in `capabilities`.
- **Stop.** Set a kill switch of the scope `plugin` in your own app with the mini app's identifier as the target. An open
  mini app closes within 60 seconds and does not start again until you remove the switch.
- **Closing.** `close()` keeps what the mini app stored. `PluxMiniApp.erase(appId)` removes it.
