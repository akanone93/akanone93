<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: Apache-2.0
-->

# P12 hand-off — paused on 2026-12-24

The maintainer paused P12. This page says where the work stands and how to go on. The plan is
[p12.md](../p12.md), the decisions are in [p12-decisions.md](../p12-decisions.md). Delete this
folder when the patch below is applied and its design is built.

## 1. Where it stands

| Milestone | State |
|---|---|
| A0 Decisions and contracts | Done, except that the API contract waits in the patch |
| A1 Generated frame | Done (`internal/ai/frame`, `internal/ai/prompts`) |
| A2 Role, providers, `egress` | Configuration and `egress` done; provider and model management in the patch; role, quotas and API to do |
| A3 The loop | Done with recorded answers (`internal/ai/loop`, `ops`, `brief`, `provider`); `plux ai page` and a live model to do |
| A4 Proposals | Storage (migration `0075_ai.sql`) and the mark in the history done; the first part of `internal/ai/proposal` in the patch |
| A5 to A9, A11, A12 | Not started |

No live model has been tried yet.

## 2. The patch

[ai-service.patch](ai-service.patch) holds finished and half-finished code that cannot be in the
tree yet: the tests of the authorisation matrix demand a handler for every RPC and an RPC for every
permission, and rightly so. It contains:

- `proto/plux/v1/ai.proto` (`AiService`, `AiProviderService`);
- the permissions `ai.use` and `ai.manage`, with their roles and tests;
- `internal/ai/setup`: providers, models, the model per task, the policy, the capability test.
  Finished; its integration tests cover 84 % and the linter is clean;
- `internal/ai/usage`: counting and quotas. Written, without tests;
- `internal/ai/proposal`: types, access rules, reading. The rest is §3.

To go on:

```bash
git apply docs/plans/p12-handoff/ai-service.patch
```

```bash
make gen
```

Until the handlers and their matrix rows exist, `TestEveryPermissionGuardsAnRPC` and
`TestEveryRPCHasAnAuthorisationEntry` in `internal/api` fail; nothing else does.

## 3. The design of what is left of the server

**Start.** `ai.use` on the app, and the permission of the edit itself: `plugin.edit`, or
`app.manage` for the app's own documents. Only people (`KindUser`, `KindToken`), `AI-044`. A prompt
that holds a credential is refused (`PLX-9008`). Under the lock of the organisation's requests: the
requests per hour, the waiting requests, the tokens. The row, the job and the audit entry are one
transaction.

**Run.** A job on the queue `ai`, served by the `ai` role only. A request that is over the number of
concurrent ones waits two seconds and tries again. The process claims the request for 30 seconds and
renews three times as often; no row means that somebody cancelled it or took it over. The person's
rights are resolved anew. Every answer is stored, so that another process goes on from there while
the drafts are unchanged. The quota is checked before each call and the use counted after it. A
provider that cannot be reached, refuses the credential or limits the rate (`PLX-9002` to `9004`)
sends the request to the fallback model. At the end the answers are deleted, and a refinement marks
the proposal it follows as replaced. A process that stops hands its requests back.

**Watch.** The progress travels in the shared cache's log `ai:<organisation>:<proposal>`, at most
every 400 ms, as whole documents. The log may lose entries: a watcher also reads the database every
two seconds, refreshes the person's rights with the heartbeat, and gets the proposal as the last
message. A watcher or the maintenance sweep that finds a lease run out queues the request again.

**Review.** People see only their own requests. Choosing a change takes its whole group. "Accept
all" leaves out the changes marked security-relevant; they are accepted only by name. Applying is one
change set with the revisions the proposal was made against, and the decision is stored in the same
transaction, which needs a variant of `document.Service.ApplyChangeSet` that runs a function in it.
Nothing fits any more: `PLX-9012`. Decided or expired already: `PLX-9011`.

**Wiring.** `internal/server/ai.go`; a queue of its own in `internal/jobs`, with leader election off
for a process that is only the `ai` role; that role gets the encryption key for credentials and never
a signer. Retention and revival in the maintenance sweep. Then the handlers with their matrix rows,
the metrics, the import-boundary test of `AI-044`, the Compose profile, the Helm role (off by
default), `docs/reference/server.md` and `docs/operations/ai-setup.md`.

## 4. For the maintainer to confirm

1. The rule of five nights (`p12-decisions.md`, Q-8). Needed at A12 only.
2. The model's text is rendered when the server starts, not by `make gen`.
3. Losing a page's screenshot protection also counts as security-relevant.
4. `ai.jobSeconds` became `ai.jobDuration`, in milliseconds like the other durations.
5. An organisation's policy is "off" until an administrator chooses.
6. A further limit, `ai.modelsPerProvider` (20, at most 200).
7. A provider that is moved to another host needs its credential again.
8. People see only their own proposals.
