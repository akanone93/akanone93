<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: Apache-2.0
-->

# Calls that only your application can read

By default the gateway maps each call and can read it. An application with higher needs, such as a bank, switches on
more, one part at a time. All of it is off unless you set `PluxConfig.application`.

```dart
PluxConfig(
  // …
  application: PluxApplicationSecurity(
    application: 'app_example',   // its name in the key document
    label: 'example',             // separates its messages from other protocols
    environment: 'production',
    roots: {'root-1': '…', 'root-2': '…'}, // two public keys, built into the app
    keysPath: '/keys',
    minimumTransport: PluxTransport.sealed,
    requestKey: true,
    session: PluxApplicationSession(
      start: {'example.SignIn'},
      renew: 'example.Renew',
      end: 'example.SignOut',
      person: '/person',
      role: '/role',
      endedCodes: {'session_ended'},
    ),
    hints: {PluxPhoneHint.call, PluxPhoneHint.screen, PluxPhoneHint.remote},
  ),
);
```

| Part | What it does | Decision |
|---|---|---|
| `transport` of a data source | `mapped`; `direct`, passed on unchanged; `sealed`, encrypted on the phone so that neither the gateway nor Plux can read it | [ADR-0150](../adr/0150-direct-and-sealed-calls.md) |
| `roots`, `keysPath` | The runtime takes your keys only from a document that one of the two roots signed, and never an older one | ADR-0150 |
| `secondAddress` | Where a sealed call goes when the gateway does not answer | ADR-0150 |
| `requestKey` | Signs every call with a key in secure hardware | [ADR-0152](../adr/0152-application-session-and-secret-input.md) |
| `session` | Keeps your token encrypted, renews it, and never shows it to a page. Pages read `user.signedIn`, the role and the attributes you name | ADR-0152 |
| `hints` | Each call says whether a phone call runs, the screen is recorded, or the phone is controlled from afar: `yes`, `no` or `unknown` | ADR-0152 |
| `permittedReleases` | New pages are installed only when your own list names them | [ADR-0151](../adr/0151-permitted-releases.md) |

**Test your server** against `schema/testdata/sealed/vectors.json` and `session.json`: the same files test the runtime.

**When the person changes,** or the role, or the session ends, the runtime clears state, cache, waiting writes and stored
data of all plugins before the next page reads `user`.

**A PIN** goes through the widget [`SecretInput`](secure-ui.md): its digits are sealed by the phone's own keypad and
never reach Dart.

**Hints are hints.** A phone that is under somebody's control can lie about them. Use them to ask again or to wait, never
as the only reason to allow something.
