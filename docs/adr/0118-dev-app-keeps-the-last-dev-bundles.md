<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: Apache-2.0
-->

# 0118. The Dev app keeps each app's last dev bundles and opens them without Studio

- **Status:** Accepted (maintainer, 2026-12-08), with no time limit on a kept set (option A of "Expiry of a kept set": "keep it forever").
- **Date:** 2026-12-08
- **Requirements:** `DEV-004` (new), `DEV-001`, `DEV-003`, `DEV-010`, `SEC-052`, `SEC-053`, `SEC-055`, `SEC-056`, `SEC-073`, `BND-007`, `SYN-012`, `LIM-001`
- **Revises:** [ADR-0087](0087-dev-session-transport-trust-and-pairing.md) (the overlay "is discarded when the session ends"), [ADR-0109](0109-organisation-development-root-for-the-dev-app.md) (what forgetting the phone's keys forgets); clarifies [ADR-0093](0093-dev-app-and-host-kit.md) and [ADR-0117](0117-dev-session-assets-by-hash.md) ("the Dev app holds no release")

## Context and problem

The Plux Dev app shows an app only while a live Studio session streams it dev bundles. When the
session ends the runtime discards the session overlay (`DevOverlayApplier.discard`, called by the
channel when the session closes and by the pairing when it ends), the pages fall back to the active
release — which the Dev app never has — and the app list says "Not open in Studio". A developer who
built three plugins, connected the phone once and let it pull them, cannot try those plugins again
on the train, or after the app restarts, without Studio.

The maintainer decided on 2026-12-08: whatever was streamed to the Dev app last, while it was
connected and under development, stays accessible — no deleting. The app runs with its states, data
and actions after the connection is lost and after the Dev app is opened again; developers
experiment with plugins and screens without connecting to Studio — without compromising security.
This is not about releases: the Dev app still holds no release (ADR-0093, ADR-0117), and it keeps
the last dev bundles it received, per app.

The constraints: verify before load (`SEC-052`), development keys only (`SEC-056`, ADR-0109), the
production store never written (ADR-0087), a draft may hold what a confidential release encrypts
(`SEC-053`), storage bounded by the registry (`LIM-001`, `SYN-012`), and nothing on the UI isolate
hashes, decrypts or writes large data (L-6).

## Decision drivers

- Security first: a kept set is no easier to forge, read or replay than a live dev bundle.
- Verify before load on every open, under the key the phone trusts for that app and nothing else.
- What the developer saw last is what opens; a crash or a killed app does not lose it.
- The same runtime as production: state, collections, key-value store, cache, outbox, actions,
  navigation and data sources behave as in a live session.
- Edit-to-device latency (`DEV-010`, 500 ms p95) unchanged.
- Host apps' debug builds (`DEV-040`) unchanged: their production release shows again after a
  session.
- No contract change: the manifest, the bundle format and `proto/` stay as they are.

## Considered options

1. **A sealed kept set per app**, written after each applied dev bundle, opened and verified again
   without Studio, wiped with the phone's sign-in.
2. **Keep the live overlay as it is**, plain on disk, and open it again.
3. **Store the last dev bundles as a release** in the production store.
4. **Fetch the last dev bundles from the server** when the app opens.

## Decision

Chosen option: **1**.

- **What is kept.** Per app — the runtime's store of one app, environment and channel — the last
  dev bundle set the phone applied: the signed dev manifest exactly as received, the bundles it
  names and the asset files they index. One set per app; a newer applied set replaces it. A kept
  set is not a release: it is never in the production store, never synced or activated by the
  sync engine, still signed with the environment's development key and still carrying
  `development_session`, which release runtimes refuse (`SEC-056`).
- **Who keeps.** A host asks for it when it pairs (`keepAs`, the app's name). The Dev app does; a
  developer's own debug host app (`DEV-040`) does not, so its overlay is still discarded when the
  session ends and its production release shows again, as ADR-0087 has it.
- **When.** After each dev bundle the overlay applied, once its result is reported, off the UI
  isolate (L-6), and before the next bundle is applied. The sealed bundles are written first, the
  sealed set record replaces the previous one by a rename, and only then are sealed bundles the set
  no longer names deleted, so a crash leaves the previous set or the new one. The edit-to-device
  path (`DEV-010`) does no more work than before.
- **At rest.** While a session is live the overlay keeps plain bundles, which it maps
  (`BND-007`), as before. The kept set is sealed: the set record and each bundle are AES-256-GCM
  records in the format of the encrypted local stores (`RecordCipher`, ADR-0058), bound to the app
  and to their name, under a 256-bit data key made on the phone for that app. The key is held by
  the platform's secret store — wrapped by secure hardware under the `strict` and `maximum`
  profiles (`SEC-073`) — as the secure state store's key is; it never touches the file system in
  the clear. A draft can hold what a confidential release encrypts (`SEC-053` seals releases
  marked confidential, and a dev session never is), so the kept set is always sealed. Asset files
  stay plain, as a confidential release's do (`SEC-053`, ADR-0117). When a session ends or the
  pairing closes, the app switches to the kept set — decrypted into memory, as confidential
  bundles are (ADR-0055) — and the overlay's plain bundles are deleted: plain bundles exist on
  disk only while a session is live, or until the next open after a crash.
- **Opening without Studio.** The runtime starts for the app with the configuration a join would
  give it and with the development key the phone trusts for that app (ADR-0109) as its only key.
  The kept set is read and opened off the UI isolate and verified in the order of every release
  (ADR-0029) before anything beyond a container header is parsed: the manifest's signature under
  that key, a development manifest (`development_session`), its app, environment and channel, the
  sequence the set names, and each bundle's size and hash against the manifest; sections are
  checked on first use as always. The verified set becomes the overlay release in memory; the
  production store is not written. A set that does not open or verify — its key gone, a record
  altered, the app's trusted key replaced — refuses the app and is deleted.
- **No time limit (the maintainer, 2026-12-08: "keep it forever"; option A below).** A dev
  manifest expires with its session: the server signs `expires` as the session's end, at most
  `devSession.lifetimeMinutes` (24 h) after it was created. The open checks that expiry against
  the time the phone received and verified the set — sealed with it, so it cannot be moved without
  the phone's key — rather than the wall clock: the set was valid when it was delivered, and it
  stays usable until it is wiped (below), however long that is. The phone's sign-in and the app's
  key, not a clock, bound how long it is kept.
- **Runs like production.** The kept app runs on the same runtime and configuration as when
  joined: its `persisted` and `secure` state, collections, key-value store, response cache and
  outbox live in the app's own store as before and survive between opens; actions, navigation,
  device functions and data sources run against the environment's API, which authorises each call
  on its own.
- **Joining later.** Tapping a kept app that is open in Studio joins as before; the kept set shows
  at once and the session's first verified dev bundle replaces it, as a fresh session's always
  does. A kept app opened without Studio joins from its status button ("Join again"); the link
  status says it is not live meanwhile.
- **Bounded.** The live overlay and the kept set together stay within the app's store quota — the
  app bundle's `device.diskQuota` within `PluxConfig.diskQuota` (`SYN-012`, `LIM-001`): a frame
  that would exceed it is refused (`PLX-3030`) and the kept set stays as it was.
- **Wiped.** Everything kept for every app — the kept sets, their data keys and the apps' local
  stores — is deleted when the phone signs out, when the server answers that its sign-in is
  revoked or lapsed, and when the phone is connected again (which pins a new root and forgets the
  trusted keys, ADR-0109). One app's is deleted when the phone trusts no key for it, when its set
  does not verify under the key it trusts (the environment's key replaced or revoked, learned at
  the next join), and when the server's list of the person's apps no longer names it. A phone
  learns of a revocation at its next contact with the server; until then it opens only what it
  was already given.
- **The Dev app.** The app list shows each kept app with when it was last updated, also when the
  server cannot be reached; tapping a kept app that is not open in Studio, or while the server is
  unreachable, opens it without Studio, marked as not live.
- **Unchanged.** The production store, the release path, `SEC-056`, the device channel and its
  tickets, the dev manifest and bundle formats, and host apps' discarding overlay. The Dev app
  still holds no release (ADR-0093, ADR-0117): it holds the last dev bundles of each app.

## Consequences

- **Positive:** a developer opens what Studio sent last, on the train, after a restart or a lost
  connection, with its data and state, and continues live when Studio is open again. The kept set
  is sealed under a key the phone holds and verified again on every open, so it is no weaker than
  a live dev bundle; a killed app keeps the last applied set.
- **Negative:** each applied dev bundle is sealed once more after it is reported (a few
  milliseconds per changed bundle, off the UI isolate); a kept app costs storage until the phone
  signs out; a revocation reaches an offline phone only at its next contact.
- **Follow-up:** the device walk of `RUN-IN-DEV-APP.md` §6 on a phone, offline, after which
  `DEV-004` can be `DONE` (walked on 2026-12-08 but for sign-out's wipe, which needs a re-pairing).

## Options in detail

### 1. A sealed kept set per app

Described above. It costs one sealing step per applied bundle and an open path that decrypts into
memory, which the runtime already has for confidential bundles.

### 2. Keep the live overlay, plain

The least code: stop deleting the overlay. But a draft of an app whose releases are confidential
would stay in the clear for as long as the phone is signed in, which `SEC-053` exists to prevent
for the same content, and the overlay's store would have to be opened again without being
re-sealed or bounded. Rejected.

### 3. Store the last dev bundles as a release

The production store would hold development-signed material, which `SEC-056` and the trust
boundary of ADR-0093 rule out, and the sync engine would have to tell a kept dev set from a
release. Rejected.

### 4. Fetch the last dev bundles from the server

Needs the server, which is exactly what the decision removes. Rejected.

### Expiry of a kept set

- **A. Check the expiry against the time the set was received (chosen, implemented).** No
  contract or server change; the verification order and every other check stay. A kept set stays
  usable as long as the phone is signed in and trusts the app's key; offline, that is until its
  next contact with the server.
- **B. A longer expiry signed by the server.** The server signs a dev manifest's `expires` as the
  later of the session's end and a new registry limit, say `devSession.keptDays`, and the phone
  checks the wall clock as for every manifest. It bounds offline use even when the phone never
  reaches the server again, at the cost of a new limit (`schema/limits.json`, `make gen`), a
  change to what the server signs (AGENTS.md §7) and a kept app that stops opening after that many
  days until it joins again.
- **C. Keep the wall-clock check unchanged.** A kept app would stop opening at most 24 hours after
  its session was created, which does not meet the decision.

The maintainer chose **A** (2026-12-08: "no, keep it forever"): a kept set has no time limit. B was
not taken because it stops a kept app after a number of days, which is what the decision removes.
