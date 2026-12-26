<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: Apache-2.0
-->

# 0124. Signed releases run on the server, pinned by action conformance vectors

- **Status:** Accepted (maintainer, 2026-12-22, with the P17 plan; decision record D-8, D-9, D-22)
- **Date:** 2026-12-22
- **Requirements:** `CHN-009`–`CHN-014`, `CHN-020`, `CHN-025`, `CHN-026`, `CHN-033`, `NFR-053`

## Context and problem

A text channel has no device that could run the app. The server has the PXL virtual machine and
the formatting rules in Go, but nothing that runs pages or actions. What executes an app for a
text channel, and how do its semantics stay equal to the runtime's?

## Decision drivers

- Verify before load (`SEC-052`); the unsigned drafts are never executed for users.
- The same action must do the same on both sides, provably.
- 1,000 key presses per second and instance (`NFR-050`); 20 µs per step (`NFR-053`).

## Considered options

1. **An executor in Go that reads the signed bundles.**
2. A headless Dart runtime on the server.
3. Interpreting the JSON documents.

## Decision

Chosen option: **1**.

- `internal/textrt` loads a verified release, reads its sections with the generated accessors,
  evaluates bindings with `internal/pxl`, and implements state scopes, forms, validators, the
  navigation stack, guards and the action engine (`ACT-001`–`ACT-006`).
- **Vectors.** `schema/testdata/actions/` holds documents, initial state, scripted responses, and
  the expected state, branches, traces and errors. A Go runner and a Dart runner execute the same
  files. An action is implemented on the server only together with its vectors. A difference is a
  defect of the engine that departs from the specification.
- **Sessions.** `internal/textchan` keeps a session's state in Valkey, sealed with AES-256-GCM
  under a key of the app, with the session's identifier, channel and version as additional data.
  Writes are compare-and-set on the version. If Valkey does not answer, the session ends: state may
  hold a half-entered payment, and two versions of it must never exist.
- **Repeated deliveries.** Each step has a sequence number. The reply of the last step is stored
  with the state; the same number again returns it and runs nothing.
- **Sensitive inputs** are held for the one request that forwards them and are never part of the
  stored state.
- **Slow calls.** When the time budget ends, the app's policy decides: the run is detached and
  reports by SMS, or it is cancelled.

## Consequences

- **Positive:** one language on the server; the vectors also document the action semantics and
  find drift in the Dart engine.
- **Negative:** a change to action semantics is made in two engines, with vectors first.
- **Follow-up:** differential tests over generated graphs.

## Options in detail

Option 2 would give equality for free, but brings a second server stack with its own supply chain,
memory profile and isolation. Option 3 breaks the rule that only signed content runs.
