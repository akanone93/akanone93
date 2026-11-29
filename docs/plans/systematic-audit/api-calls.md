<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: Apache-2.0
-->

# C1 — API calls and data fetching

Category C1 of the [systematic audit](README.md). State: **in progress** (2026-11-29). The bar for a finding is the
README's: it fails someone now, it grows with the project, or it breaks a stated rule.

**Next:** fill *Measured* from the census, judge each page's idle calls, then decide which findings to fix.

## The budget the calls spend

The server limits calls three ways (`SRV-065`, registry `api.requestsPerMinute*`):

| Limit | Default | Counts |
|---|---|---|
| `api.requestsPerMinutePerAddress` | 300 | every call from one client address, **signed in or not** (`server.addressLimit`) |
| `api.requestsPerMinute` | 600 | the calls of one principal (a user or a token), and an organisation's ceiling |
| `api.requestsPerMinutePerDevice` | 120 | the calls of one registered device |

Studio reaches the server through the BFF, which forwards the person's address (`x-forwarded-for`) and makes no call
of its own per request. Row 336's refusal, "more than 300 calls in 1m0s", was the **address** limit, not the person's.

## Method

1. **Inventory** (static): every RPC Studio calls, from how many files, under which cache keys
   (`rpc-inventory.py`, `shapes.py`, kept in the session's scratchpad; the commands are below so they can be run
   again). 249 of the 420 RPCs in `proto/plux/v1` are called from `studio/apps/web/src`.
2. **Polls:** every `refetchInterval`, `setInterval` and periodic timer, with its interval and whether an event stream
   carries the same change.
3. **Loops:** RPCs called inside loops in Studio, and database reads inside `for … range` loops in
   `backend/internal` (outside generated code).
4. **Measured:** on the local stack with Apply Register (17 plugins), each main page opened in Chromium, its calls
   counted by RPC over the first 8 s and over 30 s (60 s for the canvases) idle, then five plugin canvases opened 6 s
   apart.

The inventory, again: in `studio/apps/web/src`, list each `.<rpcName>(` call of an RPC named in `proto/plux/v1`
(test files left out), and for each `queryKey: [ "…", … ], queryFn:` the first `list|get|search|read` RPC its function
calls; an RPC that appears under more than one literal key is cached more than once.

## Findings

| # | Finding | Bar | State |
|---|---|---|---|
| AUD-API-01 | **The address limit counts signed-in calls.** Every call counts against its client address's 300 a minute, so a team behind one office address (one NAT) shares 300 calls a minute between all its members; the per-person limit (600) never comes into play for them. Measured on Apply Register: the app canvas alone makes 31 calls when it opens and 36 a minute idle, so about eight people with an app canvas open, or a few people opening plugin canvases, reach the shared limit and every one of them is refused. | fails someone now (a team of a few people) | decision — a limit and a security control (`AGENTS.md` §7) |
| AUD-API-02 | **Studio idles at tens of calls a minute per open canvas.** *(Measured: see below.)* | grows with the number of people | open |
| AUD-API-03 | **One list cached under several keys.** `listAssets` is read under `["assets", app]` (five sites, shared), `["l10n-context-assets", app]`, `["shell-icon-assets", app]`, `["app-visual", app]` and by four sites outside the query cache (`assets-tab.tsx`, `device-fonts.ts`, `host-fonts.ts`, `use-ghost-layer.ts:312`); `listDocuments` under `["plugin-documents", app, plugin]`, `["project-documents", app]` and `["segments", app]`; `listEnvironments` from ten files; `listApps` under `["nav-apps", org]`, `["apps"]`, `["apps", org, "first"]` and three admin pages; `listLibraryComponents`, `listPluginSummaries` and `listPlugins` under two keys each. Row 336 measured 32 calls for opening one plugin canvas. | grows with the number of features open at once | open: judged per page from *Measured* |
| AUD-API-04 | **Two list endpoints read the database once per row.** `document.ListPlugins` reads each plugin's draft (`GetDraft` per row) and `release.ListReleases` each release's versions (`ListReleaseVersions` per row); `analytics.Overview` reads alert states per app. Each is bounded by its page size. | — | not needed: a page is at most `api.pageSize` rows of indexed reads, and none of them is called in a loop or on a timer by Studio |
| AUD-API-05 | **Whole-cache invalidations.** After sign-in (`shell-layout.tsx`, right: a new session) and after creating an experiment (`experiments/author.ts`, three places). | — | not needed: one-off actions; only active queries refetch |
| AUD-API-06 | **RPCs in loops in Studio.** Paging loops (`listApps`, `listAppSummaries`, `getProjectJob` until done), one write per changed page when an experiment wraps nodes, one read per restored document in History. | — | not needed: none runs per screen or on a timer |
| AUD-API-07 | **The runtime's sync.** One manifest call, answered "up to date" by itself when nothing changed, then the changed bundles downloaded with bounded parallelism. | — | not needed |

## Polls

| Where | Interval | Event stream for it | Judgement |
|---|---|---|---|
| `devices/dev-link.tsx` join requests | 15 s live, 3 s while the stream is down | yes (row 336) | fixed by row 336 |
| `devices/dev-link.tsx` devices | 30 s live, 5 s while down | yes | fixed by row 336 |
| `devices/device-drawer.tsx` devices (when the drawer is not on the canvas's dev link) | 5 s | its own `useDeviceEvents` | to judge (AUD-API-02) |
| `app-canvas/app-lock.ts` the app lock | 30 s | no | to judge |
| `editor/lock-controller.ts` heartbeat, per editor | 30 s (renew while held, `GetLock` while free) | no | to judge: one per open editor |
| `publish/use-publish.ts` publish jobs | 2 s until every job ends | no | right: bounded by the job |
| `profile/phones.tsx` | while a phone pairs | no | right: bounded |

## Measured (local stack, Apply Register, 2026-11-29)

*(Filled from the census.)*
