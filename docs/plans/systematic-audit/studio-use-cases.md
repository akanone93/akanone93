<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: Apache-2.0
-->

# Studio use cases and action flows: what has been run through

Part of the [systematic audit](README.md), asked for by the maintainer on 2026-11-29:

> Identify use cases and action flows that are not covered until now. We tried a full flow with Apply Register, but I
> am sure there are things in the Studio that didn't get a run-through and we don't even know if they work. Identify
> those, so that I can say every bit of the Studio is covered by use cases and be more confident. Document them all to
> survive session loss.

State: **map done** (2026-11-29); the walks of the gaps are not yet made. **Next:** the maintainer chooses which gaps
to walk first (the order below is a proposal); each walk is a script on the local stack whose result is logged in the
build log.

## How coverage was judged

Every route of `studio/apps/web/src/router.tsx` (25 routes and 77 pages built by the area helpers) was matched against
four sources:

- **Live walks on the local stack**: the Apply Register walk §J1–§J6 (build log rows 317–331), the bug hunts (rows
  332–341) and the census of the systematic audit ([api-calls.md](api-calls.md)), and the earlier sessions' recorded
  walks (the Dev app run, rows 248–288; the maintainer's Studio findings, rows 199–247).
- **Findings**: a build-log row about a page shows someone used it, but not that its use cases were walked.
- **e2e specs** in `studio/e2e/`: most render pages for the accessibility and CSP sweeps (`a11y-sweep.spec.ts`,
  `csp.spec.ts`); a few drive a flow (`plugin-canvas-interaction`, `keyboard`, `s3-flow`, the three editors' CSP
  specs). The two plugin-canvas walks pass again since rows 338 and 339 (2026-12-04).
- **Unit tests**: nearly every page has them, with a mocked server.

The levels: **L** walked live end to end (with where); **F** a finding there was fixed, no recorded walk of its use
cases; **E** an e2e spec drives a flow there; **R** only rendered by the sweeps; **U** unit tests only.

One fact shapes the whole map: Apply Register was **imported** as a project, not built in Studio. So the authoring
flows the build sheet describes (creating plugins and screens, inserting widgets, extracting components, saving
templates, editing tokens and themes, designing data, state and actions) were not walked as authoring; the bug hunts
edited an existing project, and the e2e walks edit a small fixture.

## The map

### Shell and account

| Page | Use cases | Level |
|---|---|---|
| `/signin` | sign in with a password, a passkey, OIDC, SAML; a second factor | L (every walk) |
| `/invite/$token` | accept an invitation, set a password | L (§J2, the second Release Manager) |
| `/signed-out`, `/unsupported` | the session ended; an old browser | R |
| `/device` | approve a CLI's device sign-in | L (CLI step-up during §J3) |
| `/me` | profile, name, sessions of one's own | R |
| `/me/security-keys` | add, rename, remove a passkey | L (the walks' second factor) |
| `/me/phones` | pair a phone for the Dev app | F (the Dev app run, rows 253–256) |
| `/me/appearance`, `/me/notifications`, `/me/shortcuts` | theme, density, language; notification channels; the shortcut sheet | R |
| `/o/$org` (home), `/` | the apps grid, onboarding, organisation switch | L (census) |
| `/o/$org/notifications` | read, mark read, follow a link | R and U — the links reach Studio's pages since row 341 (checked against the router); never walked live |

### Apps

| Page | Use cases | Level |
|---|---|---|
| `/o/$org/apps/new` | the new-app wizard: blank, template, `.plux` import, locales, theme, security profile | L (the import of Apply Register) |
| `/o/$org/apps/$app/settings` | name, description, limits usage, host fonts, delete | L (census; host fonts F) |
| `/o/$org/apps/$app/settings/shell` | native shell settings, app icon, shell update required, download project or patch | U |
| `/o/$org/apps/$app/assets` | upload, replace, delete, find uses | L (census; §C4 earlier) |

### The canvases

| Page | Use cases | Level |
|---|---|---|
| App canvas `/o/$org/apps/$app` | plugin graph, links and arrows, create, rename, archive, restore a plugin; Overview: JSON editor, app state, app logic; validation | L (census, §J walks) and E (`s3-flow`, `keyboard`) — creating plugins and drawing links: not walked |
| Plugin canvas `/o/$org/apps/$app/plugins/$plugin` | screens (new, duplicate, rename, move, delete); select, drill, reorder, resize, move; insert from the palette; inspector properties, bindings, expressions; Layers; undo, redo, history; copy, paste, styles; experiments from a prop or a screen; localisation marks, accessibility marks; devices, pairing, send; console | L (bug hunt rows 332–337: inspector, Layers, screens menu, undo; rows 321–331: experiments) and E (two walks, green again: rows 338, 339) — building a screen from nothing, extracting a component, saving a template: not walked |
| Full-screen editors | JSON, action graph, Rust, PXL, state designer | E (JSON, action graph, Rust open under the CSP); state designer U; PXL U |

### Library and design

| Page | Use cases | Level |
|---|---|---|
| `/o/$org/library` | the organisation's components and templates | F (§J5) |
| `/o/$org/library/components/$id` | versions, usage, adopt a new version | L (§J5, `OrgCard` v2) |
| `/o/$org/library/templates/$id` | a template's details, insert | R |
| `…/design` (tokens) | colour, spacing, radius tokens; light, dark, high contrast | F (rows 199–247) |
| `…/design/themes` | themes and brand overlays | F |
| `…/design/typography` | type scale, host fonts | R |
| `…/design/icons` | the app's SVG icons, upload | R |
| `…/design/library` | the design library | R |

### Content and logic

| Page | Use cases | Level |
|---|---|---|
| `…/localisation`, `…/localisation/heatmap` | keys, messages, review states, import and export (XLIFF); coverage | F (rows 222, 316) |
| `…/data`, `…/data/sources/$id`, `…/data/collections`, `…/data/collections/$id` | data sources and collections, schemas, a renamed field | F (row 316) |
| `…/functions`, `…/functions/$id`, `…/functions/$id/edit` | functions, versions, deploy, promote, triggers; the Rust editor and its tests | F (rows 111, 130, 160) and E (the Rust editor opens) |

### Release work

| Page | Use cases | Level |
|---|---|---|
| `…/publish`, `…/publish/$requestId` | the publish flow: select, build, reports, diffs, changelog, target, approval, rollout, release | L (§J1) |
| `…/releases`, `…/releases/$releaseId` | the timeline per environment, promote, roll back | L (§J1, §J3) |
| `…/releases/kill-switch` | switch a plugin or the app off, mandatory update | L (§J3) |
| `…/experiments`, `…/experiments/new`, `…/experiments/$id` | create, start, stop, results; subtree, prop and page scopes | L (§J4, rows 329–330) |
| `…/experiments/flags`, `…/experiments/segments` | flags per environment; segments | L (§J4) |
| `/o/$org/approvals`, `…/approvals/$requestId` | the inbox, review, approve, reject | L (§J2) |
| `…/approvals/policies`, `…/approvals/policies/$id` | create, simulate, change a policy | L (§J2) |
| `…/approvals/history` | decided requests | R |
| `…/approvals/break-glass` | invoke, review | L (§J2) |
| `…/tests`, `…/tests/$runId` | Plux Test scenarios and runs | R — **never walked** |

### Devices, security and the gateway (per app)

| Page | Use cases | Level |
|---|---|---|
| `…/devices`, `…/devices/$deviceId` | the fleet, one device, revoke | F (the Dev app run) / R |
| `…/security` | the security profile and its settings | R |
| `…/security/keys`, `…/security/pins`, `…/security/capabilities` | signing keys and rotation; certificate pins; capabilities | R |
| `…/gateway`, `…/gateway/config`, `…/gateway/identity` | upstreams; configuration values; the trusted identity provider | U — **not even rendered by the sweeps** |

### Analytics (per app)

| Page | Use cases | Level |
|---|---|---|
| `…/analytics`, `…/analytics/usage` | overview, usage | R — **never walked** |
| `…/analytics/funnels`, `…/analytics/funnels/$id` | funnels | R / U |
| `…/analytics/errors`, `…/analytics/errors/$fingerprint` | errors | R / U |
| `…/analytics/performance` | performance | U |
| `…/analytics/replays`, `…/analytics/replays/$id` | session replays | R / U |

### Organisation administration

| Page | Use cases | Level |
|---|---|---|
| `/o/$org/admin` | organisation settings | R |
| `…/admin/members`, `…/admin/members/$userId` | invite, roles, remove | L (§J2) |
| `…/admin/teams`, `…/admin/teams/$teamId` | teams | R |
| `…/admin/roles`, `…/admin/roles/$roleId` | custom roles | F (row 173) |
| `…/admin/restrictions`, `…/admin/access` | restriction policies; explain access | F |
| `…/admin/sso` | identity providers, SAML, SCIM, group mappings | R — **never walked** |
| `…/admin/environments` | environments | F (row 305) |
| `…/admin/tokens`, `…/admin/sessions` | access tokens; members' sessions | R |
| `…/admin/audit` | the audit log, export | F (rows 170–171) |
| `…/admin/compliance` | compliance reports | F (row 173) |
| `…/admin/retention` | retention | R |
| `…/admin/license` | the licence | R |
| `…/admin/limits` | limits per organisation, app | L (§J6) |

### Installation administration

| Page | Use cases | Level |
|---|---|---|
| `/installation` and `organisations`, `storage`, `jobs`, `backups`, `issuers`, `audit` | health; organisations; storage; jobs; backups and restore; trusted CI issuers; the installation audit log | R — **never walked** |

## The gaps, in a proposed order

What has never been run end to end, most exposed first:

1. **Analytics** — all of it: no walk ever sent telemetry and read it back (needs a device or the load generator).
2. **Gateway** — upstreams, configuration values, the identity provider: never walked in Studio, and the sweeps do
   not even render these pages (they were added after the sweep's route list, row 199).
3. **Plux Test** — scenarios and runs (§I1 of the build sheet).
4. **Authoring from nothing** — a plugin and a screen built in Studio (palette, inspector, bindings, actions), a
   component extracted and a template saved (§D1, §D2), tokens and themes edited (§C1, §C2), a data source designed,
   the state designer and the PXL editor: the import of Apply Register skipped every one.
5. **Devices and security** — the security profile, keys and rotation, pins, capabilities, one device's page.
6. **Organisation administration** — SSO (OIDC, SAML, SCIM), teams, tokens, sessions, retention, licence, settings.
7. **Installation administration** — health, organisations, storage, jobs, backups, issuers, audit.
8. **Notifications** — the inbox and following a link (the links were fixed in row 341, not yet walked live: the local stack has no notification rows).
9. **Smaller ones** — shell settings and the project download, typography, icons, the design library, a template's
   page, approvals history, the profile's appearance and notification settings, the signed-out and unsupported pages.

Each gap becomes a walk: a script on the local stack (`scratchpad/ar/` holds the driver the walks so far used) that
performs the use cases of its pages and checks a visible result; what it finds is logged in the build log, and this
map's level is raised to **L** with the row.
