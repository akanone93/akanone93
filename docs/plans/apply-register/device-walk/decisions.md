# Three open decisions (build log rows 360, 370, 352)

Priorities applied: security, then device performance, then developer experience (AGENTS.md §1).
Paths are relative to `plux3/`. Each fact below was checked by reading the file it cites.

## 1. Row 360: where a static data source's data lives

**Facts**
- `DAT-001` (WIP, docs/requirements.md:1072) requires "static data". ADR-0048 (Clients and configuration) says static sources read "the bundle's data". It does not say where that data sits in the document.
- ADR-0048 §Mocks and `DAT-080` (DONE, :1082): mocks are design-time fixtures, and a release runtime never selects one. The compiler strips mocks from release bundles (backend/internal/compiler/data.go:613, "a release bundle carries none").
- Schema (schema/json/common.schema.json:518 `dataSource`): `mock` is required. `config` is a raw object, "validated from P5 (DAT-001)" (docs/reference/document-schema.md:348). The bundle's `DataSource` carries only `config: Value` and has no mock field (schema/fbs/bundle.fbs:176).
- Compiler: `runsData` covers rest, graphql and streams only (data.go:134). For any other kind, `checkSources` copies `config` into the bundle unchecked (semantic.go:241-249, `u.inferred`). Secret linting (policy.go:56-74, PLX-1500) walks node props and graph inputs, not source config or mocks.
- Runtime: `static` (and `function`) decode as `DataKind.other` (packages/plux_flutter/lib/src/data/spec.dart:350). `load` throws `unavailable`, which is PLX-5108 (source.dart:218).
- Studio writes nothing kind-specific for static. source-page.tsx has a raw JSON `config` editor (:235). data-source-overlay.tsx edits only kind, type and mock.
- `config.items` is a count, not a list: Apply Register has `{"items": 8}`, and the fixture schema/testdata/documents/features/app.json:33 has `{"items": 3, "label": "catalog"}`. Static sources are not always lists: one is an `int` (features/plugins/tasks/pages/list.page.json), and Apply Register's `race` is an object (docs/plans/apply-register/README.md:875).

**Options and cost**
- A. **The mock is the data.** Apply Register needs no document change. Cost: the compiler must keep the static source's mock in release bundles (data.go/semantic.go), and the runtime decodes it (spec.dart, source.dart). ADR-0048 and DAT-080 need amending, because a "never ships" fixture becomes shipped data. Risks: editing an "empty" or "error" preview changes production data, and fixtures with test personal data go to devices.
- B. **`config.items` is the list.** Cost: the same as C. It also breaks existing documents, because `items: 8` becomes a type error, and the name is wrong for `int` or object sources.
- C. **A new `config.value`: a literal of the source's `type`, compiled into the bundle** (recommended). Compiler: add a `checkStaticSource` that refuses unknown properties (PLX-1170), checks `value` against `type` (as the mock is checked, semantic.go:236), lints it for PLX-1500 and counts it in `bundle.pluginSize`; add tests in invalid_test.go and update goldens. Fix the fixture features/app.json. Bundle: no fbs change, because `config: Value` already carries it. Runtime: add `DataKind.static` in spec.dart. In source.dart the value is resolved once and loads synchronously, with no network, no domain check and no isolate hop; `refreshData` does nothing. Add tests in test/data/spec_test.dart and data_test.dart. Docs: amend ADR-0048 with one bullet, add a static section to docs/reference/data-sources.md, update the PLX-1170 cause in docs/reference/errors.md and add a requirements changelog row. Optionally, Studio adds "Use the mock as the data" on source-page.tsx. Apply Register: copy its 8 items into `config.value` and drop `items`.

**Recommendation: C.** Shipped data and design fixtures stay separate, so the line that mocks never ship stays true and checkable. The data is signed with the bundle, linted for secrets and appears on the first frame with no loading state. Trade-off: each static source carries its data twice (value and mock), and one migration step is needed.
`DAT-001` stays WIP until function sources (P7) are done.

## 2. Row 370: what `device.locale` holds

**Facts**
- docs/requirements.md Appendix E.2 (:2715) lists `device` as "Platform, OS version, locale, text direction, calendar, …" and does not define `locale`. docs/reference/pxl*.md say nothing about `device.locale`.
- The compiler types it as a `string` (backend/internal/compiler/types.go:74).
- ADR-0066 (Runtime bullet) calls what `LocaleController` holds "the effective locale". That is `PluxConfig.locale`, `Plux.setLocale`, the `setLocale` action, or else the host's. Its state has `tag` ("the resolved locale: a supported one of the release") and `requestedTag` (l10n/locale_controller.dart:227-235).
- The runtime has two paths that disagree:
  - Page roots: `env.locale ?? Localizations.maybeLocaleOf(context) ?? locales.locale` (render/renderer.dart:1575-1578).
  - Guard roots: `env.locale ?? PlatformDispatcher.locale` (renderer.dart:750).
  - In both, `textDirection` and `calendar` already follow the effective locale (:1599-1603). A host in en-US therefore gives `"en-US"`, which matches none of `en`, `de-DE`, `ar`, `am-ET` until `setLocale` runs (the action handler is actions/a11y_handlers.dart:69).
- Rollout targeting's `locale` is separate and server-side: "the device's locale tag" (backend/internal/rollout/targeting.go:36). It is not affected by this choice.

**Options and cost**
- A. **`device.locale` is the app's effective locale, one of its supported tags** (recommended). Runtime: both call sites pass `locales.tag`. Add tests: host en-US with app `en` gives `"en"`; after `setLocale("de-DE")` it gives `"de-DE"`; guard and page roots give the same value (test/sync/device_context_runtime_test.dart or a render test). Spec: one clause in E.2 plus a changelog row, and one sentence in ADR-0066. No compiler or bundle change. Optional extra: the compiler types `device.locale` as an enum of the app's supported tags, so `== "en-US"` fails at compile time (types.go plus a test).
- B. **The device's tag, plus a new field for the effective locale** (for example `device.appLocale`). Cost: a new PluxDevice field (types.go), `deviceRoot`, E.2, PXL conformance vectors, and the picker moves to the new field. `device` then mixes host and app meanings next to `textDirection` and `calendar`.
- C. **Document it as the host's tag and change nothing.** Pages must then compare language prefixes, which is error-prone (`de-AT` and `de-DE`) and leaves the guard and page paths different.

**Recommendation: A.** It is what a page can compare, it matches `t()`, `format.*`, `textDirection` and `calendar`, and it removes the guard/page mismatch. It also exposes less device detail to plugins than a full region tag. Trade-off: pages cannot read the phone's own region or variant. Add `device.region` later if a requirement asks for it.

## 3. Row 352: which organisation a phone joins from Profile › Phones

**Facts**
- `DevPhoneService` is a "personal" service. Off an organisation's pages its calls carry the home organisation (studio/apps/web/src/lib/session.ts:47-64). After a reload, `keepHome` sets home to `memberships[0]` (router.tsx:113).
- So on /me/phones both the list and **Connect a phone** use the home organisation, which nothing on screen names. The server binds the grant and the organisation's development root (ADR-0109) to `p.OrganizationID` (backend/internal/api/devphone.go:64-85).
- The phone sees the organisation name (`ClaimPhoneSignInResponse.organization_name`, proto/plux/v1/devphone.proto:225). Studio does not: `CreatePhoneSignInResponse` has no name, and `Member` has no organisation name (proto/plux/v1/org.proto:60).
- Studio already gets names through `OrgService.listOrganizations` (query key `["organisations"]`, features/app-canvas/canvas-chrome.tsx:98-102).
- Dialog: `ConnectPhoneDialog` in studio/apps/web/src/features/profile/phones.tsx:166. Strings: features/profile/phones.messages.ts. Translations: studio/apps/web/src/locales/{en,de,ar}/messages.po (48 `profile.phones` entries each). Tests: features/profile/phones.test.tsx. ADR-0104 does not mention organisations.
- The guide is already updated (docs/plans/apply-register/RUN-IN-DEV-APP.md:48-52, :74).

**Options and cost**
- A. **Name the organisation on the card and in the dialog** (recommended). Use `session.home()` plus the cached `listOrganizations`. Add two messages: "Phones in {organisation}" and "The phone joins {organisation}. For another organisation, open one of its pages first." Files: phones.tsx, phones.messages.ts, the three .po files (lingui extract, then translate de and ar), and one test in phones.test.tsx. No proto, spec or ADR change. A variant takes the name from the server by adding `organization_name` to `CreatePhoneSignInResponse` (proto, devphone.go, generated Go and TS, an API test). It is more authoritative but shows only after the step-up.
- B. **Let the person choose.** Add an organisation select to the card, defaulting to home. On a change, call `setHome`, and key the `dev-phones` query by organisation. Cost: A plus the select, query invalidation, label and help messages in three locales, and switching tests. Side effect: the sidebar follows home. No proto change, because the server already checks membership on the header.
- C. **Guide only.** No cost. The trap stays for anyone who does not read the guide, and the list still shows only the home organisation's phones without saying so.

**Recommendation: A, done in Studio.** The person sees which organisation will receive the phone's token and development root before the step-up, at the cost of two strings and one test. Trade-off: switching organisations still takes a detour through an organisation page. Add B if people in several organisations ask for it; it reuses A's strings.
