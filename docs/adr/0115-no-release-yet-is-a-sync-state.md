<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: Apache-2.0
-->

# 0115. "No release yet" is a sync state, not a failed sync

- **Status:** Accepted (maintainer decision, 2026-11-29; shape approved 2026-12-04)
- **Date:** 2026-12-04
- **Requirements:** SYN-016, SYN-013, SEC-055, SRV-000

## Context and problem

A channel nothing has been published to answered `GetManifest` with 404 `PLX-8031` ("no such manifest"), the code a
wrong app or channel gets too. Every runtime, production included, reported it as a failed sync (`PLX-3050`) and
retried, so a device installed before the first publish, and the Dev app on every open while an app is built, logged an
error that is not one (build log row 272). Treating every 404 as "nothing yet" in the runtime would hide a wrong app or
channel.

## Decision drivers

- Security first: an answer that is not signed must never take a release away from a device.
- A wrong app, environment, channel or host build stays an error.
- No extra cost per device start: the answer is cached like a manifest.
- Additive change only (`SRV-000`).

## Considered options

1. A `no_release` field on `GetManifestResponse`.
2. A new error code for "no release yet", mapped to up to date by the runtime.
3. The runtime treats every 404 from `GetManifest` as up to date.

## Decision

Chosen option: **1**. The server answers `no_release` when the channel exists and holds no manifest at all; a channel
that does not exist, or one whose releases are all for other host builds, still answers 404. The answer is cached for the
manifest cache's lifetime (one second), so devices that start before the first publish do not each read the database.
A runtime that holds no release reports `upToDate` with no sequence. A runtime that holds a release keeps it and fails
the sync with `PLX-3003` (rollback rejected), since the field is outside the signed manifest and could be forged.

## Consequences

- **Positive:** no error before the first publish; a wrong channel is still reported; one cached answer per channel.
- **Negative:** one more response field every client must read; an old runtime still sees an unknown field and a
  missing manifest, which it reports as before.
- **Follow-up:** none.

## Options in detail

### Option 2

Keeps the response unchanged, but an error that is not one stays an error on the wire, in logs and in metrics.

### Option 3

Needs no server change, but hides a misconfigured app or channel behind "up to date".
