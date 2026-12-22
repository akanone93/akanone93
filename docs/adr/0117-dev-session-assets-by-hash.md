<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: Apache-2.0
-->

# 0117. A dev session's assets come from the session, by hash, as a release's do

- **Status:** Accepted (maintainer, 2026-12-06: option A; who may download, §Decision, landed with build log row 368, see the revision of 2026-12-22)
- **Date:** 2026-12-06
- **Requirements:** `DEV-010`, `AST-001`, `SEC-052`, `SEC-056`, `DEP-041`, `LIM-001`
- **Revises:** [ADR-0089](0089-incremental-compilation-and-hot-apply.md) (what a hot-applied dev bundle brings with it), [ADR-0091](0091-devtools-in-host-apps-and-release-absence.md) (the overlay's assets)

## Context and problem

The device walk of Apply Register in the Plux Dev app (build log row 359) showed every page without
its icons, and would have shown it without its images and uploaded fonts: the console repeated
"PLX-4002 the material icon font is not stored". A dev session sends a device bundle sections and
nothing else (`DevBundleFrame`), and a dev push stores none of the files its compilation makes. The
runtime's dev overlay (`devtools_api/dev_overlay.dart`) took its asset list from the production
store's active release, which suits the case ADR-0091 added it for — the dev tools inside a
developer's own debug app, which syncs its real releases — but not the Dev app, which holds no
release and must not (ADR-0093, `SEC-056`: it pins no production root). Even in a host app an asset
a draft adds — an upload, or a new icon, which changes the hash of the subset icon font — never
reached the device. Development should not need a publish.

The bundles already say what they need: each bundle's asset table names every asset file by SHA-256
and size (`Asset.hash`, `Asset.size`, its variants and per-locale files), and each bundle is signed
through its hash in the dev manifest. A release's assets reach a device the same way: the sync
engine reads the verified bundles' asset tables, downloads each file it lacks from the server's
content-addressed object route (`/v1/objects/assets/…`, `DEP-041`), and checks the size and the
SHA-256 before it stores the file. Publishing stores the files a compilation made (the icon font
subsets) under their content address before the bundle (`release.storeOutputs`); uploads and their
transcoded forms are stored there by the asset pipeline when they are uploaded.

## Decision drivers

- **Verify before load** (`SEC-052`): no byte reaches the store, or a page, before its size and
  SHA-256 match what a verified bundle names.
- **No release in development**: a draft is enough, in the Dev app and in a host app alike.
- **Edit-to-device latency** (`DEV-010`, 500 ms p95): an edit that adds no asset must cost nothing
  more; held files are never fetched again.
- **No contract change** where the existing contracts already carry what is needed.
- **One verified download path** for releases and dev sessions, not a second implementation.
- **Bounded storage**: the overlay obeys the store's quota (`LIM-001`).

## Considered options

1. **A. The device fetches by hash what its verified bundles name.** The server stores a dev
   compilation's files before it delivers the bundle; the overlay downloads the files it lacks.
2. **B. The frame carries the asset bytes**, as it carries bundle sections.

## Decision

Chosen option: **A** (the maintainer, 2026-12-06).

- **Server.** A dev push stores the files its compilation made (`compiler.Result.Files`, the icon
  font subsets) under their content address before it signs and delivers the bundle, as publishing
  does, so a device holding the bundle finds them. A session stores each file once.
- **Device.** After the overlay has verified a dev frame's bundles and before it activates the
  overlay release, it lists the asset files those bundles index — per asset the file this device
  prefers, and the per-locale files, as sync does — and, for each: keeps it when the overlay store
  holds it; copies it from the production store after checking its SHA-256 again; otherwise
  downloads it with the size the bundle names and commits it only when its SHA-256 matches. A file
  that fails, or a total over the store's quota, refuses the frame and changes nothing. Listing,
  hashing and writing run off the UI isolate (L-6). The overlay release lists exactly these files;
  the production release's other assets are no longer copied into it.
- **Contracts.** Nothing changes in the manifest, the bundle format or `proto/`.
- **Route of the downloads.** For now the server's existing content-addressed object route, which
  releases use (A1): an object is served to whoever names its hash — no sign-in, no permission
  check, no expiry or revocation — immutable and cacheable behind a CDN (`DEP-041`); the device
  verifies what it receives. A hash cannot be guessed, but it works like a key that is never
  revoked, and the route serves every stored asset alike: a draft's uploads and a confidential
  release's assets too (`SEC-053` encrypts the bundles of a confidential release, not its assets).
- **Who may download (the maintainer, 2026-12-06; parked, build log row 368).** Assets are served
  only to whom may have them, by the smallest change that gets there: a dev session's to a device
  paired with the session, with its token and DPoP proof, and only the files the session's current
  draft names (A2); the public route only the assets of a published, non-confidential release; a
  confidential release's assets through the authenticated device path its bundles take. Until that
  lands, A1 stands.

## Consequences

- **Positive:** pages in a dev session show their icons, images and fonts without a publish; an
  added upload or icon reaches the device with the edit; the verification is the release path's;
  no contract changes.
- **Negative:** a frame that adds an asset waits for its download before it applies (a new icon
  costs one small subset font). Until row 368 lands, whoever holds an asset's hash can fetch it: a
  dev session sends the hashes of draft assets only to its paired devices, but a device that left
  the session, or anyone who reads a hash in a log or on a screen, keeps that access.
- **Follow-up:** build log row 368 (who may download); `RUN-IN-DEV-APP.md` needs no step for
  assets.

## Options in detail

### A. Fetch by hash

Uses what exists: the bundles' signed asset tables, the sync engine's verified downloads, the
object route, publishing's storing of compiled files. The cost of an edit that adds no asset is
nil; a held file is reused by hash.

### B. Assets in the frame

The bytes would be verified as sections are. But a first push would carry every image and font of
the app (megabytes) over the session's socket, an edit could wait behind a large image on the same
socket (`DEV-010`), the frame limits would have to grow, and every device would receive every file
again on each fresh connection.

## Revision (2026-12-08: kept dev bundles, ADR-0118)

"The Dev app holds no release" stands. It now keeps, per app, the last dev bundle set it applied and the asset files those bundles index ([ADR-0118](0118-dev-app-keeps-the-last-dev-bundles.md)): the files stay plain in the overlay's store, as a confidential release's assets do, and a kept app opened without Studio uses the files it holds.

## Revision (2026-12-22: who may download, build log row 368)

"Who may download" is in force, and "Until that lands, A1 stands" no longer applies. As built:

1. **Public** is what a release sealed in no environment names: its bundles, the deltas to them and every file of their asset indexes. The current setting decides: a release delivered in an environment whose `confidentialBundles` is `required` is sealed there whatever its own flag says ([ADR-0055](0055-confidential-bundles.md)), and one sealed environment is enough. Sealed copies are ciphertext and stay public. A source map is never served.
2. **A dev session's files** go to a device paired with the live session, under the key it proves, and only those the current draft names; the next push replaces them.
3. **A confidential release's asset files** go to a device of the environment that would be given the release's content key. Its plain bundles and the deltas to them go to no device.
4. **A person** gets the files and bundles of the apps they may read, with the authentication of every other call, CSRF token included. `plux pull` and Studio use this.
5. **The route is the same.** A public object is answered before any credential is looked at. Whoever may not have an object is told what they would be told of one that does not exist, and that answer is not cacheable.
6. **The record** is written in the transaction that publishes, releases, promotes, signs, or changes the setting. The public lookup reads a table of hashes that names no organisation. An upgraded installation enforces once the worker has made the record from its stored bundles ([server.md](../reference/server.md#who-may-download-an-object)); from then on a failing lookup serves nothing.

A CDN must front the server's route: one that reads the bucket directly knows none of this. What was public may stay in a cache after it stops being so.
