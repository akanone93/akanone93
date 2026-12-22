<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: Apache-2.0
-->

# e2e_native

A native Flutter app, apart from Plux's own apps, that tests the boundary between host
screens and Plux pages: pages opened by name from native screens and native screens opened
from pages, with params and results both ways; the one back stack; a native widget inside a
page; plugin content inside a native screen; the host API, the auth delegate and
`Plux.notifyAuthChanged()`; background, resume and restart; deep-link entry; and an update
arriving while the app runs.

Its content is the [routing conformance project](../../schema/testdata/documents/routing).
`lib/src/host.dart` is the host's one registration point: the native route `profile`, the
slot `Counter`, the action `scan` and the auth delegate.

`lib/plux/plux.g.dart` is the typed API `plux codegen` writes from that project (`make gen`
regenerates it).

## Tests

```bash
flutter test   # in this directory; builds the plux CLI with Go for the update test
```

The tests run the real runtime from signed bundles against the runtime's test server on the
loopback interface (`packages/plux_flutter/test/support`); they need no Plux server.

## Running it

The app has no platform folders. To run it on a device, create them in a scratch copy
(`flutter create --platforms=android .`) and pass the build settings listed in
`lib/src/config.dart` as `--dart-define`s. A deep link to enter by is `PLUX_LINK`, or the
first argument of a desktop build.
