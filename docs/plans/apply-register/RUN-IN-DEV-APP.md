<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: Apache-2.0
-->

# Apply Register on your phone, live from Studio

Run the imported app in the **Plux Dev app** (`apps/plux_dev`) and watch every Studio edit arrive on the
phone as you make it. It assumes the stack, Studio and the app of [RECREATE-LOCALLY.md](RECREATE-LOCALLY.md)
are running. Reference: [Dev app README](../../../apps/plux_dev/README.md), [run-locally guide](../../guides/run-locally.md) §6–§7.

## 1. What you need once

- Flutter at the version pinned in the `Makefile` (`FLUTTER_VERSION`), and an Android phone with USB debugging (or an emulator).
No keys and no release are needed: the Dev app is built with none. When the phone is connected it pins your
organisation's development root, and every app opens with the development key that root certifies
([ADR-0109](../../adr/0109-organisation-development-root-for-the-dev-app.md)).

## 2. Build the Dev app

From the repository root:

```bash
make dev-app-defines DEV_APP_CA=deploy/compose/.secrets/ca/ca.crt
```

```bash
cd apps/plux_dev && flutter run --debug --dart-define-from-file=dev-defines.json
```

`dev-defines.json` holds the stack's certificate authority; it is ignored by git. With the checkout on a
Windows drive (`D:\…` in Windows, `/mnt/d/…` in WSL), run `make dev-app-defines` in WSL (where `make` and
the stack's `ca.crt` are) and `flutter run` in Windows: both see the same folder, so nothing needs copying.

## 3. Let the phone reach the stack

The development certificate is valid for `localhost` only, so the phone reaches the server through adb:

```bash
adb reverse tcp:8080 tcp:8080
```

`make dev` does this for you when it sees the phone; run it yourself if adb lives on another system (Windows
with the stack in WSL), and again after every reconnect of the cable.

## 4. Connect the phone, once

In Studio, first open a page of the app's organisation (Apply Register's, not the seeded `acme`), then
**Profile › Phones › Connect a phone** from the account menu (your security key first). The phone joins the
organisation Studio has open: Profile loaded on its own, after a reload, uses your first organisation, and the
phone then lists that one's apps (build log row 352). In the Dev app: scan the code, then tap the number Studio
shows. The code also carries your organisation's development root, which the phone keeps. A phone connected with
an older Studio asks to be connected again.

## 5. The live loop

1. In Studio, open a plugin of Apply Register (app canvas › double-click a plugin).
2. In the Dev app, tap **Apply Register** (marked live): the first time in that Studio session, tap the number
   Studio shows. The app opens at its entry screen.
3. Edit in Studio: every saved change reaches the phone (the canvas shows the autosave-to-device time).
   **Send** in the plugin canvas opens a chosen screen with a language, theme and text scale.
4. The Dev app's floating status button shows Live, Connecting, Reconnecting or Offline, with Reconnect,
   diagnostics and Leave. Studio's **Developer console** shows the phone's logs, state, network and sync.

## 6. If it does not connect, or without Studio

The Dev app keeps what Studio sent last, per app ([ADR-0118](../../adr/0118-dev-app-keeps-the-last-dev-bundles.md)).
Once Apply Register has opened live once, it stays in the list with when it was last updated ("Kept, updated
8 Dec, 14:05"), also when Studio is closed, the stack is down or the phone is offline. Tap it: it opens at its
entry screen without Studio, with the state and data it had; its data screens still call `ar-api`. The status
button says **Offline** and the sheet says which version it shows; **Join again** continues live once Studio
has a plugin of the app open, and the first edit Studio sends replaces the kept version. **More › Sign this
phone out** deletes every kept app, as does connecting the phone again (§4).

| You see | Do |
|---|---|
| "… could not open its kept version" | the kept version no longer verifies (its key was replaced at a later join, or the phone's keys were reset) and was deleted: open the app in Studio and tap it again |
| "Connect this phone again from Studio" | §4 again: the phone was connected before it kept your organisation's development root |
| "… was not opened: its key isn't certified …" | the app's key does not come from your organisation's root (another server, or a root replaced in the signing backend): connect the phone again (§4) |
| A certificate error | `DEV_APP_CA` must be the stack's `ca.crt`; rebuild after `make dev` created a new one |
| The app never goes Live | `adb reverse tcp:8080 tcp:8080` again; the phone must reach `https://localhost:8080` |
| The app is not in the list | open one of its plugins in Studio first; the list shows apps open in Studio and apps kept on the phone |
| The list names another organisation (`Developer · acme`) | the phone joined the organisation Studio had open: More › Sign this phone out, then §4 again from a page of the app's organisation |
| Data screens show errors | the local `ar-api` (`GOWORK=off go run .` in the kit's `ar-api`) must be running |
