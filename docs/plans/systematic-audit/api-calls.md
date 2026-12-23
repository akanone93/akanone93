<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: Apache-2.0
-->

# C1 — API calls and data fetching

Category C1 of the [systematic audit](README.md). State: **done** (2026-11-29): every finding fixed or judged not needed. The bar for a finding is the
README's: it fails someone now, it grows with the project, or it breaks a stated rule.

**Next:** nothing in C1; the audit continues with [C2](security.md). Row 340 (a telemetry call answered `internal` once under the full server suite) is open.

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
| AUD-API-01 | **The address limit counts signed-in calls.** Every call counts against its client address's 300 a minute, so a team behind one office address (one NAT) shares 300 calls a minute between all its members; the per-person limit (600) never comes into play for them. Measured on Apply Register with row 336: an idle canvas makes 10–12 calls a minute and a full load of one 28–29, so about thirty idle canvases, or ten canvases opened in new tabs within a minute by a few people, reach the shared limit, and then every one of them is refused (PLX-8040) until the minute passes. | fails someone now (a team of a few people) | fixed: the maintainer chose to count only calls without a verified credential (2026-11-29); `api.AddressAllowance`, `SRV-065` revised, ADR-0114 |
| AUD-API-12 | **A Helm install trusts no BFF by default.** The chart deploys Studio (`studio.enabled: true`, two BFF replicas proxying the api service) but `server.trustedProxies` defaults to `[]` (`values.yaml`, whose comment says to list the BFF pods' range; row 194). Left as it is, the server sees every Studio user as a BFF pod: all of them share that pod's 300 calls a minute, sign-in limits by address lump them together, and the audit log records the pod's address as every Studio action's source (`SEC-140`). The compose stack trusts its BFF's fixed address; the chart has no way to know the pods' range and does not warn. | fails a default Helm install with more than a few Studio users; a security default (`AGENTS.md`: an unsafe setting is never a default and always warns) | fixed: the maintainer chose to warn loudly (2026-11-29) — the chart's install notes warn while Studio is enabled and no proxy is trusted, the server warns at start-up when `server.behindTLSProxy` is set and `server.trustedProxies` is empty, and the operations guide says what to list; after ADR-0114 what an empty list still costs is the anonymous calls' shared limit and the audit log's source address |
| AUD-API-02 | **Idle canvases polled the dev session every few seconds.** Before row 336 an open app or plugin canvas made 36–38 calls a minute idle (`ListJoinRequests` every 3 s, `ListDevices` every 5 s, `GetLock`). Measured again on a Studio image with row 336: 10–12 a minute (join requests every 15 s and devices every 30 s while the event stream is live, and one lock heartbeat per lock). | grows with the number of people | fixed (row 336, commit `534ca1dc`) |
| AUD-API-03 | **One list cached under several keys, or read outside the cache.** `listAssets` is read under `["assets", app]` (five sites, shared), `["l10n-context-assets", app]`, `["shell-icon-assets", app]`, `["app-visual", app]` and by four sites outside the query cache (`assets-tab.tsx`, `device-fonts.ts`, `host-fonts.ts`, `use-ghost-layer.ts:312`); `listHostBuilds` by three queries (`native-actions`, `native-routes`, `native-widgets`), each taking the newest build itself; `listEnvironments` inside three composite queries (`studioSessionKey`, `validator-functions`, `production-release`) besides `["environments", app]`; `getApp` once outside `["app", app]` (`plugin-canvas/host-fonts.ts`); `listDocuments`, `listApps`, `listLibraryComponents`, `listPluginSummaries` and `listPlugins` under two or three keys. The measured cost is AUD-API-08. | grows with the features on a page (the same concept done several times, C3) | fixed with AUD-API-08 |
| AUD-API-08 | **A full load of a canvas makes 28–29 calls, about a third of them repeats.** Plugin canvas: `ListDocuments` ×4 (the plugin's documents, then the whole project's in three pages of 100, read again on every full load), `ListAssets` ×4, `ListEnvironments` ×3, `ListHostBuilds` ×3, `GetLock` ×3 (three different locks: the plugin's, the app's, the locale's), `GetApp` ×2, `GetCurrentUser` ×2 (one per organisation scope, by design). Five canvases opened by full loads 6 s apart made 145 calls in 30 s, about 290 a minute against the address's 300: row 336's refusals came from full loads. **Switching canvases inside Studio costs 2–3 calls each** (the plugin's documents and its editor-session entries), because the app-wide lists stay cached while the canvas page stays mounted. | fails someone who opens many canvases in new tabs or reloads; otherwise grows with features (C3) | fixed (maintainer's choice, 2026-11-29): `lib/app-queries.ts` holds one query each for the app's assets, environments, the app and the native catalogue of its newest host build; the canvas's font loaders, the Assets tab, the three native hooks, three composite queries and three differently keyed asset readers go through it. Test: `lib/app-queries.test.tsx` (the parts of a canvas read each once; on the old code `listEnvironments` was read twice, the assets three times, the host builds three times) |
| AUD-API-09 | **Studio ignores the events its stream already carries.** `StudioEventsService/Watch` delivers `DocumentChanged` and `LockChanged`, but Studio handles only `InboxChanged` (`use-studio-events.ts`). So each open lock is polled every 30 s while it is free (`GetLock`), and the project's documents (used by the validator and for references between plugins) show another person's saved change only when the tab is focused again or reloaded. | the documents half fails someone in a team (a teammate's change missing from validation until refocus); the lock half is a poll where an event exists | fixed (maintainer's choice, 2026-11-29: "careful with the performance and other implications"): `plugin-canvas/document-follower.ts` brings each saved document into the cached project and plugin lists — nothing happens unless such a list is cached; a save a list already holds (this tab's own, confirmed into its plugin's list) is copied across without a read; a document's saves within 3 s are read once with `GetDocument`, one read in flight per document; a stream reset reads the lists again. The lock poll is not needed (6 calls a minute) and stays |
| AUD-API-10 | **The publish start page writes when opened.** Opening `/publish` resumes the open release request or creates one, and asks for a step-up. | — | not needed: it is the Publish action's own page (step A1 of `STU-100`), it resumes rather than duplicates, and the step-up is the request's confirmation |
| AUD-API-11 | **The organisation home reads assets per app card.** `card-visual.tsx` calls `ListAssets` for each app card. | — | not needed: only for cards on screen, cached 5 minutes |
| AUD-API-04 | **Two list endpoints read the database once per row.** `document.ListPlugins` reads each plugin's draft (`GetDraft` per row) and `release.ListReleases` each release's versions (`ListReleaseVersions` per row); `analytics.Overview` reads alert states per app. Each is bounded by its page size. | — | not needed: a page is at most `api.pageSize` rows of indexed reads, and none of them is called in a loop or on a timer by Studio |
| AUD-API-05 | **Whole-cache invalidations.** After sign-in (`shell-layout.tsx`, right: a new session) and after creating an experiment (`experiments/author.ts`, three places). | — | not needed: one-off actions; only active queries refetch |
| AUD-API-06 | **RPCs in loops in Studio.** Paging loops (`listApps`, `listAppSummaries`, `getProjectJob` until done), one write per changed page when an experiment wraps nodes, one read per restored document in History. | — | not needed: none runs per screen or on a timer |
| AUD-API-07 | **The runtime's sync.** One manifest call, answered "up to date" by itself when nothing changed, then the changed bundles downloaded with bounded parallelism. | — | not needed |

## Polls

| Where | Interval | Event stream for it | Judgement |
|---|---|---|---|
| `devices/dev-link.tsx` join requests | 15 s live, 3 s while the stream is down | yes (row 336) | fixed by row 336 |
| `devices/dev-link.tsx` devices | 30 s live, 5 s while down | yes | fixed by row 336 |
| `devices/device-drawer.tsx` devices (when the drawer is not on the canvas's dev link) | 5 s | its own `useDeviceEvents` | not needed: only while that drawer is open outside a canvas |
| `app-canvas/app-lock.ts` the app lock | 30 s | `LockChanged` exists, unused (AUD-API-09) | not needed: 2 a minute |
| `editor/lock-controller.ts` heartbeat, per lock | 30 s (renew while held, `GetLock` while free) | `LockChanged` exists, unused (AUD-API-09) | not needed: the plugin canvas holds three locks, 6 a minute |
| `publish/use-publish.ts` publish jobs | 2 s until every job ends | no | right: bounded by the job |
| `profile/phones.tsx` | while a phone pairs | no | right: bounded |

## Measured (local stack, Apply Register, 2026-11-29)

Chromium on the local stack, signed in as the walk's owner; 17 plugins, about 250 documents. Calls per page: over the
first 8 s after a full load, then idle. The canvases were measured twice: on the Studio image built at 02:06 (before
row 336) and on one built at 07:05 (with it).

| Page | Opening | Idle | Repeats at opening |
|---|---|---|---|
| Organisation home | 13 | 0 / 30 s | `ListAssets` ×3 (one per app card on screen), `GetCurrentUser` ×2 |
| App canvas (before → after row 336) | 31 → 28 | 36 → 10 / min | `ListDocuments` ×4, `ListEnvironments` ×3, `ListAssets` ×3, `GetApp` ×2, `GetLock` ×2 |
| Plugin canvas, Partner (before → after) | 32 → 29 | 38 → 12 / min | `ListDocuments` ×4, `ListAssets` ×4, `ListEnvironments` ×3, `ListHostBuilds` ×3, `GetLock` ×3, `GetApp` ×2 |
| App settings | 13 | 0 | `GetCurrentUser` ×2 |
| Assets | 16 | 1 / 30 s | `ListDocuments` ×4, `ListAssets` ×2 |
| Publish (start) | 15 | 0 | `ListPluginSummaries` ×2 (two keys) |
| Releases (staging) | 12 | 0 | — |
| Flags | 12 | 0 | — |
| Segments | 11 | 0 | — |
| Approvals | 14 | 0 | `ListApprovals` ×4 (one per app), `ListApps` ×3 |
| Admin › Members | 10 | 0 | — |
| Five plugin canvases, full loads 6 s apart | 145 in 30 s | — | everything above, five times |
| Five plugin canvases, switched inside Studio | 2–3 each | — | none |

After the fixes (Studio image built at 09:33 with AUD-API-03/08 and 09; the same pages and order):

| Page | Opening | Idle | Repeats left at opening |
|---|---|---|---|
| App canvas | 28 → 25 | 10 / min | `ListDocuments` ×4 (the plugin's documents and the project's three pages), `GetCurrentUser` ×2, `GetLock` ×2 (two locks), `ListDevices` ×2, `ListJoinRequests` ×2 |
| Plugin canvas, Partner | 29 → 21 | 12 / min | `ListDocuments` ×4, `GetLock` ×3 (three locks), `GetCurrentUser` ×2 |
| Five plugin canvases, full loads 6 s apart | 145 → 105 in 30 s (about 210 a minute) | — | as above, five times |

Every page makes `GetCurrentUser` twice on a full load: once without an organisation (signed in?) and once for the
organisation's permissions (`lib/guards.ts`, one cache entry per organisation) — by design, and cached afterwards.
