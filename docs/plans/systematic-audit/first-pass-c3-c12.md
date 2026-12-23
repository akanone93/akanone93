<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: Apache-2.0
-->

# C3, C5–C12 — first pass

Categories C3 and C5 to C12 of the [systematic audit](README.md). State: **first pass done** (2026-12-04): each
category's queries from the README were run once. Defects found were fixed (build log rows 343 and 349); what needs
the maintainer is marked `decision`.

**Next:** the maintainer's answers to the `decision` findings below; a second pass where a query here was only a
sample (C7's per-render work, C11's RPC inventory).

## Findings

| ID | Category | Finding | State |
|---|---|---|---|
| AUD-DUP-01 | C3 | The plugin canvas and the app canvas let a person edit without `plugin.edit` or `app.manage`, while Undo checked the permission: two checks of one rule that disagreed | fixed (row 343: `4fdad9cf`, `306a82a3`) |
| AUD-DUP-02 | C3 | The inbox's page size is hard-coded (`notify.maxInboxPage` 200, 50 by default) beside the registry's `api.pageSize` (100, SRV-004, LIM-001). The proto comment on `ListInboxRequest.limit` states the same numbers, so following the registry changes a contract | fixed (`1d903043`: the inbox reads `api.pageSize`; the proto comment says so) |
| AUD-DUP-03 | C3 | Input bounds written as constants in Go, not in the registry: `auth.maxLabel` (100), `auth.maxPasswordLength` (1024), `notify.maxTitle` (200), `notify.checkName` (64), `telemetry.maxFields`/`maxFieldsBytes`/`maxText`. LIM-001 asks for every size limit in the registry; these are format rules as much as limits | fixed (`20ddc184`, ADR-0116: notification title and body, telemetry fields in the registry; LIM-001 lets format rules stay in code) |
| AUD-DUP-04 | C3 | The canvas's largest zoom is written four times (`app-canvas.model.ts` `MAX_ZOOM`, `use-canvas-gestures.ts` `ZOOM_MAX`, `packages/canvas` `MAX_ZOOM`, `plugin-canvas.schema.ts` `MAX_ZOOM_PERCENT`), all 4× today | not needed: equal, does not grow, nothing fails |
| AUD-TST-01 | C5/C8 | RPCs Studio calls that no unit-test mock answers: `PluginService.requestLock`, `DocumentService.listEditorSessionEntries`, `NotificationService.markRead`, `SearchService.search`, and the sign-in starts (`startOidcLogin`, `startSamlLogin`, `acceptInvitation`, `logout`). Their flows have no unit test (feeds [studio-use-cases.md](studio-use-cases.md)) | fixed for mark all read and request edit (`de4f1a76`); the rest are sign-in redirects and search, covered by the e2e walks |
| AUD-TST-02 | C8 | Studio's end-to-end suite (`make studio-e2e`) runs in no CI job, only at slice gates. On this branch its `csp` project was red on every page load (row 349) and the dev walks were stale (rows 338, 342), unnoticed. Adding it to CI is a CI-gate change | deferred: CI is handled at the merge to main (maintainer, 2026-12-04) |
| AUD-CSP-01 | C8 | Every Studio page load reported a Trusted Types violation (`Function`): Zod's eval probe ran before `z.config({ jitless: true })` | fixed (row 349: `3cb255fa`) |
| AUD-DOC-01 | C9 | The handbook names paths that do not exist: `test/integration/`, `test/security/`, `test/fakes/` (testing.md), `studio/apps/web/src/areas`, `test/e2e/studio`, `test/bench/studio` (studio-development.md), `studio-ui-reference.html` (studio-ui-language.md), `docs/error-catalogue`, `ci/scorecard` (workflow.md), `schema/validate.go` (dependencies.md). Some name later phases; `test/integration/` is described "from P2" while integration tests live beside their packages | fixed (`352729fe`; `docs/error-catalogue` and `ci/scorecard` are branch-name examples, not paths) |
| AUD-DEAD-01 | C11 | 51 of 421 RPCs have no caller in Studio, the BFF, the CLI or the runtime; sorted below (2026-12-04) | sorted: the missing-screens group waits for the maintainer |
| AUD-DEV-01 | C11 | The runtime never calls `DeviceService.RegisterPushToken`, so the server's silent push that triggers a control check (SYN-060, a SHOULD) reaches no real device; only `make bench-control`'s fake FCM exercises it | open |
| AUD-OBS-01 | C12 | The sign-in throttle fails open by design (ADR-0007) but logs nothing when the cache cannot count (`auth.Service.throttled`, `failed`), so an operator cannot see that SEC-100's protection is off | fixed (`4514699d`: a warning without the account; a metric needs a metrics facility in `auth`, none exists) |

## What the first pass checked

| Category | Query | Result |
|---|---|---|
| C3 | Widget-tree walkers in Studio | All go through `childNodes` (`plugin-canvas/select/tree.ts`) since row 335 |
| C3 | Limits written as constants (`MAX…`, `max…` in Studio and `backend/internal`) | Studio's are drawing bounds, not product limits; the server's are AUD-DUP-02, 03 |
| C5 | `PLX-` codes used but not in `schema/errors.json` | None outside tests and range comments |
| C5 | RPCs Studio calls against `test-upstream.ts`, `test-admin.ts`, `test-projects.ts` | AUD-TST-01 |
| C6 | `.catch(() => undefined/null)`, empty `catch`, `_ =` in Go | 22 in Studio, all best-effort clean-ups (lock releases, fonts, thumbnails, LSP replies); Go's are closes, `crypto/rand`, the throttle (AUD-OBS-01), event publishing dropped on purpose (polls catch up), and server-written settings JSON |
| C7 | Lists that grow with the project | The layer tree virtualises (`@tanstack/react-virtual`); admin tables are paged by `api.pageSize`; the canvas has STU-120 tests |
| C8 | Suites not run where the code runs | AUD-TST-02; `make studio-e2e` (dev and csp projects) passes on this branch after rows 338, 342, 349 |
| C9 | `make spec-lint`, `make trace`; paths in the handbook and `AGENTS.md` files | 672 requirements, no problems; 8367 evidence items, 0 violations; AUD-DOC-01 |
| C10 | `make studio-i18n-check`; the axe sweep | Catalogues current; axe findings were rows 345–348 |
| C11 | `rpc` names in `proto/plux/v1` against callers in `studio/apps`, `studio/packages`, `backend/cmd`, `backend/internal/cli`, `packages/` (generated code excluded) | AUD-DEAD-01 |
| C12 | Failures that fail open or are dropped | AUD-OBS-01 |

## AUD-DEAD-01 sorted

| Group | RPCs | Why |
|---|---|---|
| Public API on purpose | `IdentityService.ExchangeWorkloadIdentity`, `TestRunService.ReportRun`, `GoldenService.ListDifferences`, `SecurityAdminService.ListAuditCheckpoints`, `FederationService.GetSamlMetadata`, `GovernanceService.GetEffectivePermissions`, `WatchPermissions`, `TelemetryService.ListEvents`, `ReleaseService.GetCompatibility` | Called by CI pipelines, identity providers, auditors and integrations; their contracts say so |
| Superseded, kept by additive evolution | `DeviceService.RegisterDevice`, `TokenService.IssueDeviceToken` | The P2 registration; the runtime uses `RegisterAttestedDevice` and `RefreshDeviceToken` since P6 |
| Runtime gap | `DeviceService.RegisterPushToken`, `ClearPushToken` | AUD-DEV-01 |
| Missing in Studio (maintainer decides) | Profile security: `IdentityService.ChangePassword`, `EnrollTotp`, `ConfirmFactor`, `VerifySecondFactor`. App settings: `AppService.DeleteApp`, `PurgeFromTrash`, `UpdateEnvironment`, `DeleteEnvironment`, `CreateChannel`, `DeleteChannel`, `SetVariable`, `ListVariables`, `GrantAccess`, `RevokeAccess`, `ListAccess`, `SetAppLimit`, `PluginService.SetPluginLimit`, `OrgService.UpdateTeam`. SSO and audit export editing: `FederationService.Get/Create/Update/DeleteIdentityProvider`, `Get/SetGroupMapping`, `AuditService.Get/Update/DeleteExportDestination`, `SecurityAdminService.GetUpstream`. Library and releases: `ComponentService.ListComponents`, `GetComponent`, `TemplateService.ListTemplates`, `ReviseTemplate`, `AssetService.GetAsset`, `ReleaseService.GetPluginVersion`, `PublishService.CancelPublishJob`, `TestRunService.ListRuns`, `GetRun`, `ControlService.SetControl` | The server offers them and Studio has no screen or action that calls them; some may be reached today another way (a list read instead of a get) |
