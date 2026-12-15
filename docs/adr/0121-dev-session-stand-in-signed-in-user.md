<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: Apache-2.0
-->

# 0121. A dev session in the Dev app may stand in a signed-in user, with no token

- **Status:** Accepted (maintainer, 2026-12-15, build log row 417: "a dev-session stand-in signed-in user", debug builds only, never a token, visible while active, ending with the session)
- **Date:** 2026-12-15
- **Requirements:** `DEV-005` (new), `DEV-001`, `HST-010`, `NAV-009`, `SEC-074`, `DEV-050`
- **Clarifies:** [ADR-0040](0040-navigation-delegate-and-router-adapters.md) ("`user.authenticated` … is the host auth delegate's answer") for the Plux Dev app, [ADR-0093](0093-dev-app-and-host-kit.md) (the Dev app has no host code)

## Context and problem

A page behind an authentication guard (`NAV-009`) opens only when `user.authenticated` is true,
and `user.authenticated` is the host auth delegate's answer (`HST-010`, ADR-0040). The Plux Dev app
is a host with no host code (ADR-0093): it has no auth delegate, and an app's sign-in is a native
route of the app's own build, which the Dev app cannot open (build log row 416). So in the Dev app
no signed-in user can exist, and every page behind a sign-in guard redirects to a sign-in that
does nothing. The walk of 2026-12-09 met it on `profile`, `ac-edit`, `ac-privacy` and
`ac-security` (build log row 417): a developer cannot see those pages on the phone at all.

The maintainer approved on 2026-12-15 a stand-in signed-in user for a dev session, under four
constraints: debug builds only, refused in release and profile builds, with a test of the refusal;
it never fakes a token, so a source with `auth: true` still fails with `PLX-5107`, with a test; it
is visible in the Dev app while active and set from the Dev app's session controls; and it ends
with the dev session, with a test. An additive `proto/` change only if truly needed; no other
security control changes.

## Decision drivers

- Plux does not implement end-user login (`HST-010`): no credential is asked for or held, and no
  token exists that a server could accept.
- Release builds hold no dev tooling (`SEC-074`, `DEV-050`); the stand-in is not even in a
  profile build, which keeps the dev channel (`plux.devtools`, ADR-0119).
- No runtime, server, contract or guard change: the guard, the data layer and the gateway behave
  exactly as for a host's signed-in user without a token.
- A developer always knows a page shows because of a stand-in, not a real user.
- Nothing outlives the session it was set in.

## Considered options

1. **A stand-in auth delegate in the Dev app**: the Dev app, as the host, sets an auth delegate
   that says a user is signed in and has no token, from its sheet, for the session alone.
2. **A stand-in in the runtime**: `PluxRenderer.userRoot` reads a dev-session flag beside the
   delegate, set by a new dev command (Studio and the Dev app).
3. **Walk such pages in the host's debug build** with `PluxDevHost` (row 417's option B).
4. **The app's owners skip the guard in development** (row 417's option C).

## Decision

Chosen option: **1**.

- **What stands in.** `DevStandInUser` (`apps/plux_dev/lib/src/stand_in.dart`) implements
  `PluxAuthDelegate`: `isAuthenticated` is true, `accessToken()` and `refresh()` answer null, always.
  The Dev app sets it with `Plux.setAuthDelegate`, the host API every host has (`HST-010`); the
  runtime is unchanged. `user.authenticated` reads true, so a sign-in guard allows the page. The
  user context (`user.<name>`, `HST-011`) is not set: an attribute reads null, as for a host that
  sets none.
- **No token.** A data source with `auth: true` asks the delegate for a token, gets none, and fails
  with `PLX-5107` before any request is sent, through the gateway or not (`DataClient`, "no
  signed-in user"). A data-source mock (`DEV-031`) still answers in its place, as it does for any
  source. Nothing reaches a server that it could take for a user.
- **Debug builds only.** `DevStandIn.start` returns at once unless `kDebugMode`: in release and
  profile builds the constant is false and what follows is compiled out, and the sheet offers no
  control. A test takes the release path through the `debugBuild` parameter.
- **For the session alone.** It can start only while the phone is paired with a session whose link
  has not ended. It ends — the delegate is cleared — when the pairing ends (Leave, Join again, a
  session Studio ended or that expired), when the app is left, and when the app's own `logout`
  action tells the delegate (`onLogout`). A later session starts without it.
- **Visible.** While it stands in, a chip reading "Stand-in user" sits beside the status button
  over the app, and the sheet's Connection tab shows the switch on with what it does and does not do.
- **No contract change.** Studio does not set it: the control is the Dev app's own, so `proto/`
  stays as it is.

## Consequences

- **Positive:** pages behind a sign-in guard can be walked in the Dev app; the data they need comes
  from mocks, and a source left unmocked says why it fails (`PLX-5107`). The runtime and its
  security rules are untouched; a host's debug build keeps its own delegate.
- **Negative:** a page that reads `user.<name>` attributes shows them empty; a page whose data
  needs the token shows its error state unless its sources are mocked. Studio cannot switch the
  stand-in from its drawer.
- **Follow-up:** stand-in attributes (`user.<name>`) and a Studio control, if walks need them;
  either would be a further decision (the second needs an additive dev command).

## Options in detail

### Option 1: a stand-in auth delegate in the Dev app

The Dev app is the host; supplying an auth delegate is what a host does. The delegate is honest
about having no token, so every rule that needs a real user — the data layer, the gateway's token
exchange (`SEC-026`) — refuses as for a signed-out user. Smallest change: one Dev app file, the
sheet and the overlay; no runtime, server or contract change.

### Option 2: a stand-in in the runtime

Would let Studio switch it and host debug builds use it too, but changes how the runtime computes
`user.authenticated` — a security-relevant rule every host ships — and needs a new dev command in
`proto/`. Host debug builds do not need it: they have their own delegate and sign-in.

### Option 3: the host's debug build

Works today with no change, and remains the way to test a real sign-in and real tokens. It does
not help a developer who walks an app's plugins in the Dev app, which is the Dev app's purpose
(`DEV-001`).

### Option 4: skip the guard in development

Moves a platform gap into every app's content, and a guard that depends on the environment is a
guard that can be wrong in production.
