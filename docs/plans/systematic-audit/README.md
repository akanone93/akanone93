<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: Apache-2.0
-->

# Systematic audit by issue category

The maintainer's request (2026-11-29), on build log row 336 (opening plugins quickly reached the server's call limit
because several features read the same lists):

> You are thinking narrow. Let's research more on this type of issues. When projects get big, context shortage creates
> similar issues. So first prepare what to query — what issues to identify, as a category — and then try to find a lot
> more issues. Take API calls as one category and find redundancies, optimisations needed etc. I don't want you to
> over-optimise things, only the needed ones. Then take security as next. […] Document them all to survive session
> loss.

The same request asks for a map of Studio's use cases and action flows, with which have been walked through and which
not: [studio-use-cases.md](studio-use-cases.md).

This audit feeds the cross-phase audit phase that follows P11 ([audit-phase-notes.md](../audit-phase-notes.md)).
Findings that are defects also get a row in the build log
([all-in-one-build.md](../handoff-studio-fixes/all-in-one-build.md)) when they are fixed or need a decision.

## Resuming after a session loss

1. Read this file: the categories, the bar, and the status table at the end.
2. Open the category file marked *in progress* and continue from its **Next** line.
3. A finding is numbered `AUD-<category>-<nn>` (for example `AUD-API-03`), never with a requirement prefix such as
   `SEC-`. Its state is `open`, `fixed (<commit or row>)`, `decision` (needs the maintainer) or `not needed` (with
   the reason).

## Why a growing project gets these issues

The project is built in many sessions, by people and agents, none of whom holds the whole codebase in mind. The typical
result is not one wrong line but the same concept done several times, each copy a little different: nine tree walkers
of which none knew a Variant has arms (row 335); four features reading the same asset list under four query keys (row
336); a test mock that no longer answers what the app now asks (row 339). The categories below name these patterns
and say how to find them by searching, not by remembering.

## The bar: only what is needed

A finding is worth fixing when at least one of these holds:

- **It fails someone now:** an error, a refused call, a lost change, a security gap, a wrong result.
- **It grows with the project:** its cost rises with the number of screens, plugins, documents, devices or users
  (an `O(n)` of calls, renders or queries where `O(1)` is natural), so a large project will hit it.
- **It breaks a stated rule:** the specification, an ADR or `AGENTS.md` (for example deny by default, limits from the
  registry, nothing secret logged).

Not worth fixing: a cheap repeated read that is cached anyway, a micro-optimisation, a style preference. These are
recorded as `not needed`, with the reason, so they are not looked at again.

## The categories and what to query

Each category lists the questions to ask and the searches or measurements that answer them. The searches are the
point: they find every copy, not only the ones someone remembers.

### C1 — API calls and data fetching (Studio, CLI, runtime, server) — [api-calls.md](api-calls.md)

- **The same resource under several cache entries:** one RPC called from several features with different query keys,
  so nothing is shared. *Query:* every `createClient(…)` and `client.<method>(` in `studio/apps/web/src`, grouped by
  RPC with its query key.
- **Polling where an event exists, or polling too often:** `refetchInterval`, `setInterval`, timers around a fetch.
  *Query:* list each with its interval and whether a stream already carries the same change.
- **Calls that grow with the project:** an RPC per screen, per plugin, per document or per row (`for`/`map`/
  `Promise.all` around a call; a server handler that queries the database once per item). *Query:* calls inside loops
  in Studio; `Queries.` calls inside loops in `backend/internal/**`.
- **Over-fetching:** a whole list, or whole documents, read to use one item or one field. *Query:* list calls whose
  result is filtered to one entry at the call site.
- **Refetch storms:** broad `invalidateQueries` (a prefix that matches every key of an area), refetch on window
  focus for heavy lists, effects that refetch on every render. *Query:* every `invalidateQueries` and its key.
- **Waterfalls:** requests made one after another that do not depend on each other.
- **Unbounded reads:** list calls without paging on lists that grow (documents, releases, audit entries, devices).
- **Measured, not guessed:** open each main Studio page on the local stack and count its calls by RPC, at opening
  and per idle minute, against the server's call limit (300 a minute per user, PLX-8040).

### C2 — Security — [security.md](security.md)

- **Every RPC checks a permission:** each handler maps to a permission of the catalogue (`GOV-002`), deny by default
  (`SEC-102`). *Query:* handlers in `backend/internal/api` without a permission check; Studio commands without the
  permission of their RPC.
- **Tenant isolation:** every table with tenant data has row-level security (`plux_tenant_policy`); every query runs
  under the tenant. *Query:* migrations' `CREATE TABLE` against the policy calls.
- **Step-up where the specification asks for it** (`SEC-103`): key, policy, restriction, gateway, approval, release
  operations. *Query:* the step-up list against the handlers.
- **Nothing secret leaves:** keys, tokens, DPoP proofs, secrets and `sensitive` fields are never logged, traced,
  returned or stored unencrypted (`SEC-092`, `SCH-012`). *Query:* logging calls that take request or response objects
  whole; responses that echo secret fields.
- **Inputs are bounded by the limits registry** (`LIM-001`): sizes and counts on every write. *Query:* hard-coded
  sizes; writes without a limit check.
- **Outbound requests go through the SSRF guard and egress** (`httpx`, egress). *Query:* `http.Get`, `http.Client{}`
  and `net.Dial` outside them.
- **Studio and the BFF:** CSP and COEP, CSRF on state-changing routes, cookie flags, HTML injection
  (`dangerouslySetInnerHTML`, Markdown rendering), `postMessage` origins, open redirects.
- **Dependencies:** `govulncheck`, the npm and Dart advisories, Dependabot's alerts. Known now: GO-2026-6859 (Go
  1.27.3, fixed in 1.27.4), found on main's scheduled CI; left to the maintainer with CI (2026-11-29).
- **Audit coverage:** every state-changing operation writes an audit entry (`SEC-140`). *Query:* mutating handlers
  without an audit call.
- **Errors that leak internals,** and internal errors that should be Plux codes (row 270).

### C3 — The same concept implemented several times

The same walk, rule, constant or text implemented in several places that drift apart. *Query:* functions walking the
widget tree (`slots`, `children`, `variants`); limits written as numbers instead of read from the registry; the same
validation in Go, TypeScript and Dart; message strings with the same text. *Example:* row 335.

### C4 — Lifecycle and concurrency

Effects whose cleanup breaks a second mount (React StrictMode, row 339); subscriptions, timers, workers and channels
never disposed; races between a stream and a poll; stale closures; goroutines without cancellation. *Query:* objects
made in `useState` or `useRef` initialisers that subscribe or start work; `dispose` in effect cleanups of objects
created outside the effect; `go func` without a context.

### C5 — Contracts drifting apart

A field or code added in one layer and not the others: schema against Go, TypeScript and Dart; error codes against
Appendix F; test mocks against the real services (`test-upstream.ts` answered `unimplemented` to
`ListEditorSessionEntries`). *Query:* schema properties unread by a layer; RPCs the mock does not implement; error
codes used but not catalogued.

### C6 — Failures handled silently

Errors swallowed (`.catch(() => undefined)`, `_ = err`), edits dropped without a word, retries without back-off,
internal errors where a Plux code belongs. *Query:* those patterns, each judged: deliberate and commented, or a
hidden failure.

### C7 — Performance at scale

Behaviour on a large project (40 screens, 5,000 nodes a screen, many plugins, `STU-120`): render storms, unvirtualised
lists, work repeated per render. *Query:* the Studio benchmarks and the row 214 profile; components that render per
screen or per node without memoisation.

### C8 — Tests that do not test what runs

Suites not run where the code runs (the e2e walks red on this branch, row 338), tests that never render under
StrictMode, mocks that drift (C5), flaky tests. Feeds [studio-use-cases.md](studio-use-cases.md).

### C9 — Documents drifting from the code

Specification rows, ADRs, guides and component `AGENTS.md` files that say something the code no longer does.

### C10 — Accessibility and localisation

Untranslated strings, controls without a name, right-to-left breakage. *Query:* the axe sweep and the Lingui checks;
strings in JSX outside the catalogue.

### C11 — Dead and orphaned code

RPCs no client calls, routes no link reaches, settings nothing reads. *Query:* RPCs against their callers; routes
against links.

### C12 — Observability

Failures with no log line or one without the context to act on it (row 270); metrics that nothing graphs.

## Status

| Category | State | File |
|---|---|---|
| C1 API calls | done (2026-11-29): AUD-API-01, 02, 03/08, 09 and 12 fixed; the rest not needed | [api-calls.md](api-calls.md) |
| C2 Security | done for this pass (2026-11-29): AUD-SEC-01 to 04 fixed; 05, 06 with the maintainer; 07 open | [security.md](security.md) |
| Studio use cases and flows | map done (2026-11-29); the gaps' walks wait for the maintainer's order | [studio-use-cases.md](studio-use-cases.md) |
| C4 Lifecycle and concurrency | first pass done (2026-12-04): rows 339 and 342 fixed, nothing else found | [lifecycle.md](lifecycle.md) |
| C3, C5–C12 | not started; C5's one finding from C2's scans fixed (row 341), C8's red e2e walks green again (rows 338, 342), C3's permission gap logged (row 343: undo and editing check plugin.edit in two places that disagree), C10's contrast defects fixed (rows 345, 346) and two axe findings logged for the maintainer (rows 347, 348), 2026-12-04 | — |
