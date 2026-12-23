<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: Apache-2.0
-->

# C2 — Security

Category C2 of the [systematic audit](README.md). State: **done** (2026-11-29) for this pass: AUD-SEC-01 to 04 fixed; 05 and 06 with the maintainer; 07 open. The bar is the README's; a
change to a security control or default waits for the maintainer (`AGENTS.md` §7), and so does a dependency upgrade
beyond a patch release.

**Next:** a second pass when the maintainer has read the Dependabot alerts (AUD-SEC-07): the Dart packages, and the audit
log's coverage beyond the packages the first pass flagged.

## What already holds, and how it is checked

These questions of the README's list are answered by tests or by the code's single path, so they are the baseline
and not findings:

| Question | Answered by |
|---|---|
| Every RPC checks a permission, deny by default | `authz_matrix_integration_test.go`: `TestEveryRPCHasAnAuthorisationEntry` fails for an RPC without an entry, `TestAuthorisationMatrix_QA_008` calls each with and without its permission |
| Every tenant table has forced row-level security | `storage/db_integration_test.go`, `TestEveryTenantTableIsProtected` |
| Step-up where `SEC-103` asks for it | the permission catalogue marks 26 permissions `StepUp` (`auth/catalogue_gen.go`), and every category `SEC-103` names maps to one: approvals (`approvals.decide`), publishing and promotion (`release.publish`, `release.promote`), keys (`keys.manage`), roles (`members.manage`, `roles.manage`), secrets (`secrets.manage`), gateway upstreams, trusted identity providers and configuration values (`gateway.manage`), break-glass (`breakglass.invoke`) |
| Outbound requests go through the SSRF guard or egress | every `http.Client` of the server uses `httpx.NewTransport` or the egress transport (function runner, gateway, push, audit export); the Vault client reaches the operator's own address |
| Nothing secret is logged | no logging call takes a request, header or token; the logger redacts secret attributes (`TestLoggerRedactsSecrets`); sensitive values are sealed and never shown (`TestSensitiveValuesAreSealed`, `TestSensitiveValuesAreNotDisplayed`, the compiler's sensitive-field tests) |
| Studio: HTML injection, messages, windows | no `dangerouslySetInnerHTML`, `innerHTML` or `document.write`; the only message listeners are a same-origin broadcast channel and a private message port; `window.open` opens Studio's own sign-in or a help page with `noopener` |
| Sessions and CSRF | the session cookie is `__Host-`, `Secure`, `HttpOnly`, `SameSite=Strict`; a call with it needs the matching `X-CSRF-Token`, except `GetCurrentUser`, which reads and returns that token; the BFF's state cookie is `HttpOnly`, `SameSite=Lax`, `Secure` over HTTPS |
| Notification links | built by one server package from identifiers, path-escaped (`studiolink`); since row 341 they name the organisation and open a page Studio has, checked against Studio's router through `schema/testdata/studio-links/links.json` |

## Findings

| # | Finding | Bar | State |
|---|---|---|---|
| AUD-SEC-01 | **Release requests are not in the audit log.** `releasereq` writes no audit entry: creating a request, advancing its steps, refreezing it, cancelling it, asking for its approval and completing it leave no record (`SEC-140`: every state-changing operation). The release, the promotion and the approval it leads to are recorded by their own services. Seen on the local stack: five release requests, and the audit log has `release.created`, `release.promoted`, `approval.requested`, `approval.approved` but no entry for a request. | breaks a stated rule (`SEC-140`), in the publish flow regulated teams are audited on | fixed (maintainer's choice, 2026-11-29): eight actions `release_request.created`, `advanced`, `refrozen`, `approval_requested`, `released`, `cancelled`, `ended` and `updated`, each with the actor, the request and the content hash before and after, written in the transaction that stores the change; the action is read from the request before and after in the one place every change goes through, and a replay writes nothing. Test: `TestReleaseRequestChangesAreAudited_SEC_140` (fails with recording off) |
| AUD-SEC-02 | **The BFF's Hono has four moderate advisories, fixed in a patch release.** `hono` 4.13.13 (`studio/apps/bff`): RegExpRouter skips wildcard middleware for some route sets and for paths with an encoded line terminator (GHSA-h7mg-cq63-vhpq) — the BFF builds `new Hono()`, whose default router picks the RegExpRouter, and its security headers and CSP are wildcard middleware; three others concern `mount()`, `csrf()` and `validator('form')`, which the BFF does not use. Fixed in 4.13.16. `bun audit` also names five low advisories of `dompurify` 3.4.15, which `monaco-editor` 0.57.0 brings. | fails someone now if a crafted path skips the BFF's headers | fixed (maintainer's choice, 2026-11-29): `hono` 4.13.16; `bun audit` now names only `dompurify`'s five low advisories, which wait for a `monaco-editor` release |
| AUD-SEC-03 | **Editing commands name no permission.** Of Studio's 24 commands with `permission: null`, the interface-only ones are right (navigation, theme, palette, sign-out), but the screen commands (new, duplicate, rename, move, delete), arrange, wrap, unwrap, duplicate, paste style, delete, undo and redo write documents, *Create experiment* writes an experiment, and *Pair a device* and *Send to device* act on dev sessions. `GOV-002`: every Studio command maps to the server permission that guards its RPC. The server refuses them without the permission, so nothing leaks; but the command palette offers them enabled to a viewer, where they do nothing or are refused. | breaks a stated rule (`GOV-002`) | fixed (maintainer's choice, 2026-11-29). The cause was in the command system: a page-scoped command that named a permission was disabled for everyone (`commands-context.tsx` enabled it only when it named none), so every editing command named none. Scoped commands are now checked against the person's permissions as global ones are, the canvas layout passes them, and each command names its RPC's permission: `plugin.edit` for document edits (undo and redo take `plugin.edit` on the plugin canvas and `app.manage` on the app canvas, as the server's document rule does), `experiments.manage` for *Create experiment*, `devsession.create` for pairing and sending. Four test fixtures and the e2e walk granted `plugin.write`, which is no permission, where `plugin.edit` was meant. Test: `commands.test.tsx` (a page command runs for whoever holds its permission and says what is missing otherwise; it fails on the old provider) |
| AUD-SEC-04 | **The gateway's caps on what a device sends are written in the code.** `gateway/usertoken.go` `maxUserTokenSize` (8 KiB), `gateway/exchange.go` `maxSubjectToken` (8 KiB) and `maxForwardedBytes` (2 KiB). `LIM-001`: no size or count limit is hard-coded. An identity provider's token with many group claims can pass 8 KiB, and an installation cannot raise the cap. The other constants the scan found are caps on answers from Vault, OIDC and JWKS endpoints and on internal envelopes, which no one using Plux meets. | breaks a stated rule (`LIM-001`); can fail an enterprise identity provider's large tokens | fixed (maintainer's choice, 2026-11-29): registry limits `gateway.subjectTokenBytes` (8 KiB, up to 64 KiB), `gateway.userTokenBytes` (8 KiB, up to 64 KiB) and `gateway.forwardedClaimBytes` (2 KiB, up to 16 KiB), installation-wide, with the old sizes as defaults; the server sets them on the exchanger and the user-token verifier. Test: `TestExchangeSizesComeFromTheRegistry` (a 9 KiB token is refused by default and accepted when the limit is raised; fails with the sizes fixed) |
| AUD-SEC-05 | **Go 1.27.3's `net/http` has GO-2026-6859** (an HTTP/1 server crash, fixed in 1.27.4), found by main's scheduled `govulncheck`. | — | left to the maintainer with CI (2026-11-29) |
| AUD-SEC-06 | **The scheduled secret scan reports the test fixtures again** under the squash commit `5dbc83a7` of #45 (the four fingerprints `.gitleaksignore` already allows for the pull request's own commits). | — | left to the maintainer with CI (2026-11-29) |
| AUD-SEC-07 | **GitHub reports 9 Dependabot alerts on main** (2 high, 5 moderate, 2 low). This session cannot list them; `bun audit` covers Studio's (AUD-SEC-02), and `govulncheck` says the Go code calls none of its three module advisories. | — | open: the maintainer reads the alerts; the Dart packages are not yet checked |
| AUD-SEC-08 | **Preferences are not audited.** `preferences.Update` writes a person's own display settings without an audit entry. | — | not needed: a person's own theme, language and density, nobody else's data |
| — | Address limit and trusted proxies | — | see [AUD-API-01 and AUD-API-12](api-calls.md), fixed (ADR-0114) |

## How the scans were made

- Audit coverage: packages under `backend/internal` that export state-changing methods (`Create…`, `Update…`,
  `Delete…`, `Set…`, `Revoke…`, `Cancel…` and the like) but never write an `audit.Entry`; each flagged package read
  (`releasereq`, `localisation`, `preferences`; the rest are infrastructure: cache, function host and runner, push,
  load generator). Localisation saves through the document service, which records them.
- Outbound requests: `http.Client{`, `http.Get(`, `net.Dial(` outside `httpx` and `egress`.
- Secrets in logs: `slog` attributes named token, secret, password, key, authorisation, cookie, proof, request,
  header or body.
- Hard-coded sizes: `<< 10`, `<< 20`, `* 1024 * 1024` outside the generated registry.
- Studio: raw HTML insertion, message listeners, `window.open`, links built from data; the commands' permissions.
- Dependencies: `bun audit` in `studio/`; main's scheduled `govulncheck` and secret scan.
