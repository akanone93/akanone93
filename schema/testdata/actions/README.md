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
| When one lane of `parallel` fails, the device has already started the later lanes and keeps what they did before being cancelled; the server, which runs lanes in turn, does not start them. Vectors fail only the last lane. | `ACT-001`, `CHN-009` |
| After an invalid submit the server's form status is `failed`; the device's stays `idle`. No vector compares it. | `STA-020` names a submit status, not its values |
| The server also bounds the steps of one reply (`ussd.stepsPerKeypress`), so a run stops there before `action.stepsPerRun`. The `step-bound` vector compares only what both record. | `ACT-005`, `CHN-011` |
| The server runs a page's lifecycle graphs after the graph that navigated. Vectors navigate only from graphs that do not wait. | `ACT-002` |
| The server ends a run whose page is gone when it would next wait; the device cancels it when the page is disposed. | `ACT-004` |

The device runner does not drive `run-timeout` (`engine: server`): the engine
times a run with a `Stopwatch` that a test cannot move.

Neither engine opens the `run` variables a flow declares, so no vector reads
them (`STA-001`).
