<!-- SPDX-FileCopyrightText: 2026 Plux contributors -->
<!-- SPDX-License-Identifier: Apache-2.0 -->

# Action conformance vectors

Shared by the server's executor and the Flutter runtime (`CHN-009`, L-7). Both
runners read every `*.json` here:

- `backend/internal/textrt/vectors_test.go`
- `packages/plux_flutter/test/actions/vectors_test.dart`

A difference is a defect of the engine that departs from the specification.

## Files

A file has one document project, its compiled bundles and the vectors that use
them.

| Member | Contents |
|---|---|
| `project` | Documents by path. |
| `bundle` | `app` and `plugins`, each with `hash` and `data` (base64). Both engines read these bytes. Written by `go test ./internal/textrt -run Vector -update-vectors`; the Go test fails when they are stale. |
| `vectors` | The cases, each in a new session. |

A vector has:

| Member | Contents |
|---|---|
| `id`, `requirement` | Its name and the requirements it pins. |
| `channel` | `text` for what only a text channel does; the Dart runner leaves it out. |
| `engine` | `server` for what the Dart runner cannot drive; the reason is below. |
| `start` | `page`, and `params`. |
| `script` | Answers by step ID, taken in order: `output` or `error` (`kind`, `code`), after `delayMs` of a fake clock. A scripted step is a `kvGet` whose `key` is its ID. An answer later than the step's bound is a timeout. |
| `events` | `fire` (the test ID of a button on the page on top) or `back`, after `afterMs`. |
| `expect` | `trace`: `step`, `attempt`, `outcome` and the `redacted` input names, by run in the order runs end. `state`: the listed entries of `app` and `plugin`. `navigation`: the pages, bottom first. `errors`: of failed runs. `problems`: the codes reported. |

Both runners fail on an unknown member, a scripted step with no answer left and
an answer nothing used. A branch taken shows in the steps that ran. There is no
wall clock and no randomness; retries declare no jitter.

## Differs on purpose

| Difference | Requirement |
|---|---|
