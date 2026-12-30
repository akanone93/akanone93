# Work Log

Current focus, hand-off notes and open decisions. This file lets any contributor — or an AI agent starting a fresh session — pick up the work exactly where it stopped.

Per-requirement implementation status is **not** tracked here; it lives only in the `Status` column of [requirements.md](requirements.md) (spec §4.3).

---

## Current focus

| Item | Value |
|---|---|
| Plan for both products | **[plans/readiness/README.md](plans/readiness/README.md)** (asked for by the maintainer on 2026-12-30; the lead coordinates, the other accounts build; D-02 to D-23 wait for answers): every task that is left until pre-production, with owner, order and gates; `make readiness` shows what can start. P17 and P12 go on inside it with their own plans |
| Phase | **P17 — Full USSD, in progress (approved 2026-12-22)**. P11 is merged to `main` ([#45](https://github.com/nightCode42/plux3/pull/45)); its open rows and the Apply Register fixes continue in the maintainer's own sessions |
| Active branch | `claude/magical-goldberg-isfxbm`, cut from `claude/e2e-testing` (`1855c6a4`); `plux3_cld` is the central branch: finished work is merged, checked and pushed there (maintainer, 2026-12-23; [coordination/README.md](../coordination/README.md)) |
| Active work | Waves 3 to 7 in parallel: the executor, the sync service, identity, the gateway, the storage delegate, SMS, Studio, the CLI and the deployment ([plans/pre-12-full-ussd.md](plans/pre-12-full-ussd.md) §6) |
| Beside it | **P12 — AI generation, on `plux3_cld`: in progress; the server part and Studio's assistant (A0 to A5) are built; A6 (more tasks) is begun**, [plans/p12.md](plans/p12.md) §6.1 |
| Requirement IDs | P17: the plan's §3 (`CHN-001`–`033`, `USSD-001`–`040` and rows in `STU`, `CLI`, `DEP`, `NFR`) |

## Next up

**Both products (current):** stage 0 of the [readiness plan](plans/readiness/README.md): save the unfinished work of the AI and the USSD session, make every check green on one commit. The first features are the five functions the wallet app waits for (`FPL-01` to `FPL-05`).

**P17 (current):** [plans/pre-12-full-ussd.md](plans/pre-12-full-ussd.md) with its decision record [plans/pre-12-full-ussd-decisions.md](plans/pre-12-full-ussd-decisions.md); milestones U0–U16 in the seven waves of §6.2. The texts below belong to earlier phases.

**After P17:** P12 (AI generation, [plans/p12.md](plans/p12.md); in progress on `plux3_cld` beside P17), then P16 (super-app and partner mini-apps). P13, P14 and P15 are parked, to be reviewed ([ADR-0132](adr/0132-payments-collaboration-multi-tenant-parked.md)).

**P11 (in progress):** [plans/p11.md](plans/p11.md) on `feat/phase-11`; agents per [sub-agents.md](engineering/sub-agents.md) with the model tiers of M-10; the latest hand-off note says what is merged and what runs.

**P9 CI (current):** continue from [plans/p9-handoff/ci-handoff.md](plans/p9-handoff/ci-handoff.md) (2026-10-23): the CI state, the method, what is done and what is left. The earlier P9 hand-off follows.

**P9:** continue from [plans/p9-handoff/README.md](plans/p9-handoff/README.md) (hand-off 2,
2026-10-21): §6 says how to start a session and run the agents, §5 lists the next agents in
order, §7 the lead's own work, §9 the decisions waiting for the maintainer. The plan is
[plans/p9.md](plans/p9.md). The P8 text below is history.

**P8 (current):** delivered on `feat/phase-8`; the exit gate and the maintainer's review remain
(latest hand-off note). [plans/p8.md](plans/p8.md) holds the decisions and the hand-offs to later
phases (§9).
The P7 text below is history.

**P7 (current):** follow [plans/p7.md](plans/p7.md) from §0. Functions are written in Rust
(plan §2.1 D1, measured in §2.3); the decisions of §2 are final. Milestones F0–F9 (§6), each
ending at the milestone exit gate (§11). The text below is the P4–P6 history of this section.

P4 is delivered as milestones R0–R11 ([plans/p4.md](plans/p4.md) §6), each ending at
the milestone exit gate below; R0 and the following milestones merge together on the
session branch (plan §2.1, A10).

**Milestone exit gate** (maintainer, 2026-09-29): a milestone ends only when (1) every
`make` gate passes locally with its exit code checked, not its output; (2) the end-to-end
test passes repeatedly (at least 40 runs, with the race detector) and every intermittent
failure is root-caused, never retried away; (3) a dispatched CI run is green in every job,
including the image checks on amd64 and arm64; (4) the milestone's open items are fixed or
put to the maintainer as decisions; (5) the hand-off note and the report list what was
verified and how.

1. **R0 — Fast CI** (done, reviewed): affected-only selection, Makefile fragments, the
   runtime benchmark in three parts, device builds during boot, caches (ADR-0043).
2. **R1 — Decisions and contracts** (done, reviewed; A16–A18 applied).
3. **R2 — Action engine core** and **R3 — Routing core** (done, reviewed; A19–A21 applied).
4. **R4 — guards, deep links, push, auth and user context**, **R5 — router adapters** and
   **R6 — native catalogue** (done; their shared exit gate passed 2026-10-02, A25–A29
   decided).
5. **R7 — mixed screens and the host API**, **R8 — codegen and init**, **R9 — `plux
   create`**, **R10 — add-to-app** and **R11 — close the phase** (done, with one exit gate
   at R11; the maintainer decided its open items, A34–A39).
6. **P5 — Actions, state, data, local database and animation** (delivered 2026-10-06, R0–R12,
   [plans/p5.md](plans/p5.md)): batch 1 (R0–R4), wave A (R5–R8), R9 (tooling), R10
   (reference apps), R11 (gates, benchmarks) and R12 (guides, references, threat model,
   runbook, statuses). Next: the maintainer's review of the pull request, the
   reference-device run (D3) and the open items of the first hand-off note.

### P4 approvals (maintainer, 2026-10-01)

The plan is approved, with the approvals recorded in its §2.1: R0's gate changes; no new
CI action (caches use `actions/cache`); Android 26 narrowed to `main`, the daily and manual
runs and Android-specific changes; `analyzer` widened to `plux_native_scan`; the §4.3
contract additions; coverage floors of new packages at the repository defaults. The
maintainer aims to handle as much as possible in this phase.

At R0's review the maintainer accepted its recommendations (plan §2.1 A8–A10): the iOS
device job runs on pull requests for the runtime, the starter and iOS-specific files, not
for server-only changes; plan §7.2 records what R0 did; `CI-002` is `DONE` with R0. R0
merges together with the following milestones, on the same branch.

At the start of R1 the maintainer settled five gaps in the plan's contracts (plan §2.1
A11–A15): the app document's `hostEvents` (`HST-013`'s declaration; P4 delivers the
plugin-to-host half); `NAV-010`'s custom timeline deferred to P5 and documented; an
optional `result` type on pages; a registry `GuardResult` with its enum `GuardDecision`;
PXL's built-in `user.authenticated`.

At R1's review (2026-10-02) the maintainer accepted its three recommendations (plan §2.1
A16–A18): `stop` moves to P4, so a guard graph returns its `GuardResult` with it
(ADR-0039 and ADR-0040 accepted); the R1 notes of plan §4.3 stand; `plux_flutter` becomes
0.2.0 with R2. R2 and R3 follow together.

At R2 and R3's exit gate (2026-10-02), with CI measuring the armeabi-v7a APK at 6.61 MiB,
the maintainer raised the Android size budgets (plan §2.1 A19): ≤ 10 MiB per APK and
≤ 4 MiB per App Bundle download, per ABI; the IPA stays ≤ 3 MiB (spec 1.2.1, ADR-0036
Revision, [size journey](benchmarks/size.md) round 2). The runtime is not trimmed to fit.

At R2 and R3's review (2026-10-02) the maintainer accepted their recommendations (plan
§2.1 A20, A21) and asked that documents always match what is implemented: time waiting
for the user in a dialog or sheet counts against no action bound, as implemented; the
specification's version header stays at 1.1.9 until R11 sets it to the latest revision
(R11 set it to 1.2.2).

During R4–R6 (2026-10-02) the maintainer decided (plan §2.1 A22, A23): router adapters
wrap the host's router, `PluxConfig(router: PluxGoRouter(myGoRouter))`, through a core
`PluxRouterAdapter` interface; a kill switch's declared fallback page that is guarded
gives way to the generic fallback; the app bundle carries the native catalogue's
declarations (A24).

At R4–R6's exit gate (2026-10-02) the maintainer decided (plan §2.1 A25–A29): starter
flavours per router are deferred to P10, each adapter keeping its `example/main.dart`; the
CI licence allowlist's new entries are confirmed; `PluxConfig.hostBuild` has no default
while the CLI defaults to the `pubspec.yaml` version; `plux.yaml` stays on the CLI's
standard-library parser; the three new packages stay unpublished for now.

During R7–R11 (2026-10-02) the maintainer decided A30–A33 (plan §2.1): `plux init` detects
a host app by its directory; `plux codegen` reads a local project in P4; component events
as built; the add-to-app hosts' dependencies. At P4's close (2026-10-03) the maintainer
decided R11's open items (plan §2.1 A34–A39): JUnit 4 accepted for the Kotlin host's tests
only ([ADR-0044](adr/0044-junit-4-for-the-android-host-tests.md)); a custom action named
like a built-in action is a compile error (`PLX-1124`); Dependabot for the Android host is
deferred; the iOS host project stays committed as before `pod install`; `plux create --git`
validates its remote and branch now; the size baseline moves to round 3.

### P3 scope decisions (maintainer, 2026-09-28, approving the P3 plan)

- **Scope boundary.** P3 renders; it does not act or navigate. Events are wired as no-ops reporting `PLX-4010` in debug builds; bindings read parameters, declared initial page state, translations and the theme; `Plux.open` pushes one page on the host navigator. `nativeRoutes`, `nativeSlots`, `nativeActions`, `events` and exposed-state writes arrive in P4/P5, so `HST-001` stays `WIP`. DPoP (P6) means the DPoP part of `ANL-002` stays open; root rotation (P6) keeps `SEC-051` `WIP`; `QA-010`'s "last three runtimes" starts with the first tag.
- **Dependencies approved:** `flutter_riverpod` (ADR-0008); `cryptography` for Ed25519 and `crypto` for SHA-256 (ADR-0029); vendored zstd C decoder built by a Dart build hook (ADR-0030); `http` with `cronet_http` and `cupertino_http` (ADR-0021); `vector_graphics` on the device and a Dart helper in the publish worker for `CMP-031` (option (a); ADR-0027 Revision); Starlight on Bun for the docs site (ADR-0033). The maintainer asked for the worker helper and its C dependency to be built optimised, with its size reported: see the R1 note below.
- **Decisions of 2026-09-29** (maintainer, on the open questions of R5): a publish waits for the app's pending assets (option 4; ADR-0027 § Publish); icon fonts by an in-house Go subsetter with Material Symbols and Cupertino icons embedded in the server (option (a); ADR-0032 § Icons); one server image for all roles (ADR-0027 Revision); layout and paint errors are left to Flutter's containment and the host's `FlutterError.onError` (option A; ADR-0031 Revision, `RT-020` reworded); `adaptive` is a prop on the eight widgets with `.adaptive` constructors (option A; ADR-0031 Revision, `WGT-011` reworded); the two P1 compiler bugs found in R5 are fixed; the legal review and CLA automation stay open. After the R6 hardening: `OfflineBanner.visible` true (the default) shows the banner only while the device is offline, false hides it; the check-added-large-files exception for the server-only Material Symbols font and `plux-svgc`'s transitive `xml` and `petitparser` are approved. Later the same day: computed state stays in P5 with every other state feature (option B), so the loan calculator's `calculator` page shows its fallback in P3 (noted in ADR-0031 § What P3 does not do); wazero's version-cache race is worked around in `internal/wasmrt`.
- **Device testing:** no paid service and no local emulators. Android emulator and iOS simulator tests and the benchmarks run only in GitHub Actions on free runners; cloud sessions never download or start emulators; reference-device `NFR` numbers are recorded later from manual runs by the maintainer, so those `NFR`s stay `WIP` until then.
- **Publishing:** `CI-005` through pub.dev automated publishing with GitHub OIDC (the maintainer enables it in the pub.dev admin); the docs site deploys to GitHub Pages.
- **AVIF:** the runtime asks for WebP variants and uses AVIF only where the device reports support (Android 12+, iOS 16+); if AVIF is never used after this, the AVIF encoder is revisited (P2 note).

### P3 closing decisions (maintainer, 2026-10-01)

- **Size (`RT-061`, `NFR-009`):** ≤ 3 MiB added to what a device downloads (App Bundle split per ABI, thinned IPA), ≤ 6.5 MiB per APK; all seven builds gated ([ADR-0036](adr/0036-size-budgets-per-build.md), [size journey](benchmarks/size.md)). Raised on 2026-10-02 to ≤ 4 MiB per App Bundle download and ≤ 10 MiB per APK, the IPA unchanged (P4 approvals above, A19). No reduction that adds work for developers; Cronet stays; optimization is parked for a later round.
- **Up-to-date check (`NFR-006`):** one manifest request, ≤ 1 KiB of bodies; the device sends a digest of its installed bundles ([ADR-0037](adr/0037-up-to-date-check-installed-digest.md)).
- **Flutter support (`RT-002`):** the latest stable and the previous one, from 3.47 on; nothing is downgraded to reach 3.44 ([ADR-0038](adr/0038-flutter-support-window.md)). When the next stable is released, CI gains a job on the previous stable.
- **Pub points (`RT-001`):** published packages declare caret ranges, except `flat_buffers`, pinned with `flatc` (ADR-0002); the policy check enforces it, the lockfile fixes what we build.
- **Cross-phase `MUST`s stay `WIP`:** each is marked `DONE` only when the phase that completes it does — `HST-001` (native routes, slots: P4; actions, events: P5), `RT-015` and `ANL-001` (action and data-source events: P5; RASP: P6; functions: P7; experiments: P9), `RT-021` (actions: P5), `ANL-002` (DPoP: P6), `SEC-051` (root rotation: P6), `WGT-012` (data sources: P5), `LIM-004` (outbox: P5), `RT-060` (optional packages, with their features), `DX-002` (action catalogue: P5; whitepaper and compliance pack: P6/P9; use-case guides: P4), `RT-016` (Studio canvas: P11), and the reference-device numbers (`RT-004`, `NFR-001`–`003`, `NFR-008`, `NFR-041`). Their P3 parts are implemented and tested. Each later phase's plan lists the ones it completes.
- **Deferred `SHOULD`s (spec §4.4):** `SYN-014`, opt-in background sync, is deferred to P10 with the other host tooling: it needs WorkManager and BGTaskScheduler native code, a second entry point and a new dependency or platform code. `WGT-021`, heavy Layer 2 components in optional packages, is met by construction while none exists and is checked in P5, when Lottie and Rive arrive.
- **Device farm (`QA-006`, stays `WIP`):** Firebase Test Lab on the no-cost Spark plan, in a later phase, not a P3 priority. Spark allows 10 virtual and 5 physical device runs a day (up to four devices each; reset at midnight Pacific). It needs a Google Cloud project and a service-account secret, an Android instrumentation wrapper for the flows (the iOS XCTest bundle of `ios/RunnerTests` runs there as it is), and a staging server the farm's devices can reach, since the CI runner's server is local. A nightly workflow then covers a low-end Android and API 24.
- **Device tests in CI:** Android 26 and 35, and one iOS job on the newest simulator under XCTest ([ADR-0035](adr/0035-device-tests-in-ci.md)).

### Cross-phase items P3 finishes (or finishes its part of)

`SEC-052` and `BND-006` (Dart verifier); `BND-008`, `BND-018` (runtime refuses unknown required features, tolerates unknown sections); `SEC-054`, `SCH-012` (runtime part); `QA-002` (activation half); `QA-004` (Dart manifest and bundle parsers fuzzed); `LIM-001`, `LIM-004` (runtime reads limits from the signed app bundle); `REL-080` (device features from telemetry); `CMP-031` (SVG to `vector_graphics`); `DEP-020` (Flutter hot reload in `make dev`).

### P2 scope decisions (maintainer, 2026-09-27; revised 2026-09-28)

- **Signing backends (2026-09-28)**: all of PKCS#11 (a separate helper process, so the server binary stays cgo-free for `CI-006`), AWS KMS, Google Cloud KMS and Azure Key Vault are supported, arriving in P6 with the key ceremonies of `SEC-121`; P2 ships Vault Transit and the development file backend, so `SEC-120` stays `WIP`.

- **Asset transcoding**: libwebp and libavif compiled to WebAssembly and run on `wazero` (no cgo, so the reproducible distroless build is kept); dotLottie written directly in Go. `CMP-031` (SVG → `vector_graphics`) is deferred to P3, where the Dart side that consumes it exists; `CMP-032` (a `SHOULD`) to P8, where the locales that decide the script ranges exist. Both stay `SPEC` with the reason recorded here.
- **Studio-side security**: P2 delivers the server half of `SEC-100` and `SEC-101` — built-in accounts with Argon2id, OpenID Connect sign-in, TOTP and WebAuthn second factors, sessions and CSRF tokens; the browser half (nonce CSP, Trusted Types) and the Studio service in the compose stack stay `WIP` until P11. At the phase review ADR-0026 proposed moving OIDC and WebAuthn to P9; the maintainer declined on 2026-09-28 and kept them in P2 (ADR-0026, Revision). SAML, provisioning and group mapping (`GOV-004`) and WebAuthn step-up (`SEC-103`) remain P9.
- **Cross-phase parts**: `REL-003` validates every reference kind that exists (function references arrive in P7, native routes in P4), `REL-080` computes compatibility from registrations until device telemetry arrives in P3, and `LIM-005` is readable through the API but shown in Studio only from P11. All three stay `WIP`.
- **ADR-0004 in P2**: the whole design is recorded now; P2 implements the `targets` role only — one Ed25519 key per environment behind the signing abstraction, signing bundle hashes and manifests. Roles, thresholds, rotation and confidential bundles arrive in P6, so `SEC-050`, `SEC-051`, `SEC-053` and `SEC-055` stay `SPEC`.

## Open decisions

| Decision | Owner | Notes |
|---|---|---|
| P11 design-gate rules off for the approved design | Maintainer (review later) | **2026-10-26: accepted for now, to be revisited.** The design gate (O-4, gating from S3) ignores three Impeccable rules by rule because they flag approved Porcelain tokens: `undersized-ui-text` (the 10px `type.tag`, U7), `dark-glow` (`shadow-primary`, U7), `pulsing-dot` (the live-device dot, U10). The detector has no value-scoped ignore on URL scans. Revisit if the tokens change (spec Appendix J) or the detector gains value ignores; config `studio/.impeccable/config.json`, reason in `studio/scripts/design-gate.ts`. |
| P9 open items | Maintainer | **2026-10-21: the recommendations of hand-off 2 §9 items 1–5 are accepted** (to apply: README §9); the limit-key defaults, the ADR-0066 rule and the `ee/LICENSE` legal review stay open. Listed with the lead's recommendations in [plans/p9-handoff/README.md](plans/p9-handoff/README.md) §9: SCIM deprovisioning and user-wide sessions (ADR-0074); the chart's `networkPolicy.externalHTTPS.enabled` default (`true` today; recommend `false`, a security default); CI jobs for IaC and the air-gapped kind install; `skopeo` and `registry:2` for `make airgap-kind` (`dependencies.md`); the smaller items the lead accepted; the P9 limit-key defaults; the ADR-0066 native-slot locale rule; legal review of the draft `ee/LICENSE`. |
| P8 open items | Maintainer | All planning and review decisions are taken (plan §2, D1–D17, A1–A3; 2026-10-17/18 decisions recorded in the hand-off notes and ADRs 0051, 0053, 0068–0070). Open: the device evidence of plan §3.2 (live TalkBack/VoiceOver, native-speaker review of `ar` and `am-ET`, device locale switching, ML Kit vs ZXing and per-ABI scanner sizes), listed in the real-device checklist's P8 section. |
| P7 real-device run | Maintainer | [real-device-checklist.md](security/real-device-checklist.md) P7 items: F1 the Plux Bank fee function's success path (SCA, App Attest/Play Integrity evidence, tier claim; CI only checks the refusal of a development device), F2 the Express loan timings that decide WAMR against `wasmi` (`FN-056`, M8), F3–F4 device confirmations; plus the P6 items carried in the same file. |
| Legal review of ADR-0022 and the CLA | Maintainer | Before accepting external contributions and before the first public release. |
| CLA signing automation | Maintainer | e.g. CLA Assistant with signatures stored in a separate branch; needed before external pull requests are merged (`GOV-034`). |
| Android hosts need `android.uniquePackageNames=false` | Maintainer (follow-up) | Needed on Android Gradle plugin 9 while Play Services Cronet ships `cronet-api` and `cronet-shared` with one namespace, `org.chromium.net`; documented in the host guide, set in the starter and size apps. Agreed: report it upstream to `cronet_http` (dart-lang/http) and drop the line when it is fixed. |
| Baseline format | Maintainer (informational) | `plux pull` will also write each bundle's signature and the asset files the release uses into the baseline (additive), so the runtime can verify baseline bundles (ADR-0029) and render assets offline (ADR-0027 Revision). |
| Dependabot for the Android add-to-app host | Maintainer (deferred, plan p4 §2.1 A36) | Dependabot does not watch `apps/add_to_app/android_host`'s Gradle files, so its androidx.test and Kotlin Gradle versions get no update pull requests; add the `gradle` ecosystem for that directory when the maintainer asks. |

## Hand-off notes

Newest first. Keep the latest ten; move older notes to [worklog-archive.md](worklog-archive.md) unchanged.

- 2026-12-30 (Plan until pre-production for both products, on `plux3_cld`) — **Everything that is left has one task, one owner and one place in the order.** *Built:* [plans/readiness/](plans/readiness/README.md) with 146 tasks in six stages (base, features, security, documents, final tests, pre-production), the decisions only the maintainer can take, the order and start text of each session, and the handbook of the human tester with sample cases; `make readiness` (`tools/cmd/readiness`) checks it against both specifications: every open requirement in exactly one task, every section of the wallet's open findings with a task, no task before its gate, each session with its own tasks. *Found:* CR-0005, CR-0006, CR-0008 and CR-0011 have no question in their decision tables; only eight early steps of the wallet had an independent review, 2,208 built rows wait for one. *Verified:* tests, race detector and lint of the new tool, `make readiness`, `make spec-lint`, `make reuse-lint`, the relative links of the plan. *Not run:* `make check` on the joined tree (task BAS-05). *With it* the finished tasks F1 to F16 of the wallet came to `plux3_cld`. *Not run on the joined state:* the whole test run of the wallet. *Next:* the maintainer gives the roles to accounts (D-21) and answers D-02 to D-07; each session starts with its text in [sessions.md](plans/readiness/sessions.md).
- 2026-12-24, late night (P12 AI generation: A6 begun, on `plux3_cld`) — **One request makes the pages of a plugin; action graphs and mock data can be asked for too, in the CLI and in Studio.** *Built:* the task `plugin` with its prompt (a first page that is still empty is filled, the pages lead to each other); `plux ai plugin`, `graph` and `mock`, and `--document` to change what exists; in Studio's assistant **Several screens**, **Flow** and **Mock data** beside **New screen** and **Change**, with entries in the new-plugin dialog, the list of flows, the Data pane and the command palette; the model per task in **Administration › AI**; German and Arabic; the guides. *Contract:* one additive enum value, `AI_TASK_PLUGIN`. *Changed on the way:* a proposed change of a flow, a component, a plugin or the app names it as such, not as "the screen"; an earlier request comes back with its kind. *Verified:* every task replayed in strict and JSON mode, at once and after one repair; an integration test from a starter plugin to accepted pages; Studio's gates and the assistant's Playwright tests; a live model is still open. *Next:* the app skeleton with the new-app wizard ([plans/p12.md](plans/p12.md) §6.1), then images.
- 2026-12-24, night (P12 AI generation: A5, Studio, on `plux3_cld`) — **A person can ask for a screen or a change on the plugin canvas, see it drawn while the model answers, compare and accept it in whole or in part; administrators connect models in Studio.** *Built:* the pane **AI** with requests, progress, both diffs, acceptance per change and earlier requests; its entries in the action bar, the menus, the command palette and the new-screen dialog; **Made with AI** in the history; **Administration › AI** (policy, providers, models with their test, a model per task, use) and **Installation › AI**; German and Arabic; [guides/ai.md](guides/ai.md), the Studio part of [guides/ai-setup.md](guides/ai-setup.md) and the manual check L2-STU-054. *Contract:* one additive field, `ApplyProposalRequest.app_session_id`. *Changed on the way:* **Arrange** in the canvas's action bar has the icon `flow-arrow`, because the sparkle now means AI; a screen's own actions wait while a proposal is shown; the canvas hint is centred, it was cut off in Arabic; the red status badge is a little fainter in dark, where its text was under 4.5 to 1 on a card. *Specification 1.39.3:* `AI-005`, `AI-006`, `AI-040` to `AI-042` `DONE`. *Verified:* `make studio-lint`, `studio-bounds`, `studio-typecheck`, `studio-cover` (5,391 tests), `studio-build`, `studio-size`; all 264 browser tests, with axe in light, dark and Arabic; `make spec-lint`, `trace`, `reuse-lint`, `docs-site`. *Corrected:* the full run found what the quick ones had not: a type error in `e2e/upstream.ts`, already pushed with 8fa9fcc8, and five texts with a count that lacked a plural, three of them from P17; the test of the sidebar on every page is split per page, because it had grown to its time limit. *Decided by the maintainer:* A11 (USSD) starts only when P17 is finished. *Not verified:* a live model; `make check` as a whole. *For the maintainer:* [plans/p12.md](plans/p12.md) §6.2. *Next:* A6 (plugins, app skeletons, action flows, mock data, images).
- 2026-12-24, later (P12 AI generation: the server part, on `plux3_cld`) — **A person can ask for a page and accept the proposal, through the API and with `plux ai`; Studio's side is next.** *Built:* the management of providers, models, tasks and policies with the test of a model; quotas and usage; proposals from the start to the decision, with cancel, watch, refine, conflicts and the changes that are accepted only by name; the `ai` role with its queue; `AiService` and `AiProviderService` with their permissions; five metrics (Appendix G.1, spec 1.39.2); the Compose profile `ai`; the Helm role with a Vault token of its own; [guides/ai-setup.md](guides/ai-setup.md); `plux ai` in the CLI, for pages, their review, usage and the set-up of providers. A test keeps every package but the API and the server's wiring away from the AI packages (`AI-044`). *Corrected:* two processes that started together on a new database could collide in the job queue's migration, and one exited (`SRV-021`): it now holds a lock. *Verified:* the Go tests of all packages touched, the new ones also with `-race`; the linter, clean but for five older findings in `backend/internal/compiler`; `make trace`, `spec-lint`, `reuse-lint`, the proto and SQL checks, Studio's type check and lint, the chart's rendering; server, egress and ai as three processes with the shipped Compose configuration against a stand-in model; the real `plux` binary against a real server, from the prompt to the accepted change. *Not verified:* a live model; the images and the chart in a real cluster (no Docker daemon here); `make check` as a whole. *Seen, not changed:* nothing serves `observability.metricsListen`, so processes without the `api` role have no metrics; `plux_jobs_queue_depth` is never recorded; gosec and staticcheck findings in `backend/internal/compiler/media/av.go`, its test and `media_ondemand_test.go`. *For the maintainer:* the ten points of [plans/p12.md](plans/p12.md) §6.2. *Next:* A5, Studio; a live model needs a key.
- 2026-12-24 (P12 AI generation: the engine, on `plux3_cld`) — **Development started and was paused by the maintainer.** (The hand-off page this note linked to is gone since the next note; [plans/p12.md](plans/p12.md) §6.1 has the state.) *Decided by the maintainer:* AI is for development only and works under every security profile (`AI-044`), the MCP server is parked (`AI-060`, ADR-0136), the rest of Q-1 to Q-10 as recommended; the rule of five nights (Q-8) still needs an answer. *Built:* contracts, configuration and error codes; the generated frame and prompts; the operations with their acceptance rules; the loop with repair and refinement, against recorded answers; the provider client; the `ai` way through `egress`; migration `0075_ai.sql`; the mark of a proposal in the history; the limit `ai.modelsPerProvider`. *In a patch, not in the tree:* the API contract, the permissions, provider and model management, quotas and the start of the proposals, because the authorisation tests demand the handlers that are still to be written. *Corrected:* accepting changes in several documents left a stale index (`internal/ai/ops`); the personal-data map lists `ai_proposals` and `ai_usage`, which go with the account (`SEC-162`); four tests of the loop cited `AI-008`, which does not exist; `go.work.sum` had slipped into 6ea653bc and is removed. *Verified:* the Go tests and the linter of the changed packages, the full Go suite in the push hook, `make spec-lint`, `make trace` (no violations) and `make reuse-lint`. *Not verified:* no live model has been called; `make check` as a whole was not run; Studio's type check stops at the validator's WebAssembly build, which this container lacks. *Seen, not changed:* gosec G101 in `backend/internal/compiler/media_ondemand_test.go:19` (from e98408a1); `TestExecCommanderReportsAFailedStepUp` in `tools/internal/walkthrough` failed once with "text file busy": it runs a script it has just written while a parallel test forks. *Next:* apply the patch and build §3 of the hand-off.
- 2026-12-23, later (P12 AI generation: decisions and plan, on `plux3_cld`) — **The P12 documents are complete; ten decisions wait for the maintainer.** *Found:* the full decision record (D-1 to D-9, OQ-1) existed only on `feat/phase-12`, whose other commits are not needed; it is brought over. Since October three of its assumptions changed: DeepSeek retired `deepseek-v4-flash` and forwards the name to a moving checkpoint, so the 1.0 gate cannot be pinned there; `AI-004` still says what D-5 rejected; `egress` cannot tell its callers apart, which an exemption for local models needs. *Written:* [plans/p12-decisions.md](plans/p12-decisions.md) (22 further decisions of the lead, §2; Q-1 to Q-10 with recommendations, §3), [plans/p12.md](plans/p12.md) (milestones A0–A12), [ADR-0017](adr/0017-ai-generation.md) and [ADR-0133](adr/0133-free-models-and-the-evaluation-gate.md) (accepted; two points of 0133 proposed), [ADR-0134](adr/0134-the-ai-role-and-the-way-to-providers.md) to [ADR-0136](adr/0136-mcp-server-as-a-local-command.md) (proposed). *Specification 1.38.0:* only what the maintainer had decided, the meaning of a free model (`AI-007`, `AI-050`); the rest is plan §4.1, applied as 1.39.0 once answered. Documents only; no code, schema or contract changed. *Verified:* `make spec-lint`, `make reuse-lint`, `make docs-site` pass; `make trace` reports the same two violations as before. *Next:* the maintainer answers §3 of the record, engages a firm for the penetration test (`SEC-191`) and opens the evaluation account; P12 starts with A0 after P17.
- 2026-12-23 (Row 525, on `plux3_cld`; build log row 525; REL-006, REL-060, SYN-014, SYN-060) — **A forced rollback holds: a release it withdraws is not installed again, an order is not followed twice, and background sync cannot undo it.** The maintainer decided it on 2026-12-23, with one additive field in the signed control document (`ForcedRollback.withdrawn_through`, `schema/control.fbs`) and a lock around the store's pointer. *Server:* an order states the newest release a device of the channel can have been offered, started rollouts included; the same order given again is a new document only when something newer was offered. *Runtime:* while the newest verified document carries the order, releases above the one it names and up to that number are not staged, a staged one is dropped, a running one is left, and one embedded in a newer host app is not imported; a newer release is installed as usual. A mandatory update to a withdrawn release does not block the pages. Every change of the pointer reads it again under an in-process lock in `plux_native`. Recorded in ADR-0077 and ADR-0021 (revisions of 2026-12-23). Two security reviews of it found further cases, fixed the same day and listed in row 525. *Also:* the e2e session's work is merged; a `Stepper`'s number is whole at 200 % text (row 516); Studio's canvas draws a grid whose columns are an expression at once (row 520); the slow project check is measured but not fixed (row 524). *Next:* the tester session's full suites, then the maintainer's review.
- 2026-12-23 (Phases P13, P14 and P15 parked, on `plux3_cld`) — **Payments, collaboration and multi-tenant operation are out of the plan, to be reviewed (maintainer, 2026-12-23; [ADR-0132](adr/0132-payments-collaboration-multi-tenant-parked.md)).** *Changed:* specification 1.37.0 (§3, §4.3, §5, new §5.5, §24–§26, §32, Appendix K); `SAAS-001` moves from P15 to P16; P16 follows P12; README, product context and the `RT-060` manual check follow. Documents only. *Numbers:* ADR-0123 to ADR-0131 and specification 1.36.0 belong to P17 on `claude/magical-goldberg-isfxbm`, so this change skips them; whichever branch merges second resolves the version header, the §5.2 table and the revision history. *Verified:* `make spec-lint` passes; `make trace` reports the same two violations as before the change (`grid_test.go:13` cites `CMP-011`, `screen.test.ts:1856` cites `CMPN-010`, neither defined). *Next:* `RT-060` no longer waits for `plux_payments` and can be checked by hand; the P16 plan must cover `SAAS-001`; ADR-0123's follow-up on P13's payment actions falls away while P13 is parked.
- 2026-12-23 (P17, Full USSD, U0 to U11 in part, on `claude/magical-goldberg-isfxbm`; plan [plans/pre-12-full-ussd.md](plans/pre-12-full-ussd.md), decisions taken while building in its §2.5) — **The specification, the compiler, the renderer, the session engine, the adapters, short codes and the `ussd` role are merged; the executor, runtimes, user data and adapter settings are being built.** *Merged:* U0 (spec 1.36.0, ADR-0123 to ADR-0131, limits, settings, error codes, permissions), U1 and U2 (channel classes; the compiler reports blocked elements per flow and refuses a form with two sensitive fields on USSD, `PLX-2404`), U3 first part (`internal/textrt`: loading, state, seams), U4 (`internal/ussd/render`), U5 engine (`internal/textchan`), U6 (`internal/ussd`, migrations 0075 and 0076, the database role `plux_ussd`), U7a (runtime keys in the file, Vault and PKCS#11 backends), U8a (PIN envelope and auth-delegate client), U10a and U11 (HTTP profiles, Africa's Talking, the simulator, SMPP). *In worktrees under `.claude/worktrees/`, one branch `p17/<slice>` each:* the view and the runner of the executor, host actions, adapters as configuration (0077), runtime enrolment (0078), the role's release sync. The contract between the `ussd` and `api` roles is `proto/plux/internal/runtime/v1/runtime.proto`. *Verified:* the pre-push hook's full Go run passed on `06289b3e` (2026-12-23). Not run on the merged tree yet: `make trace`, `make check`, the Dart and Studio suites. *Fixed on the way:* the server tests hung for ten minutes when a test port was lost (`06289b3e`); USSD's outbound destinations were not registered (`SEC-163`). *Left:* the rest of U3, U5, U7 to U10, then U12 to U16; coverage floors for the new packages; the `Status` column. *Open for the maintainer:* whether to accept CR-0007 ([decision record](plans/pre-12-full-ussd-decisions.md)) (wallet to platform USSD), of which nothing is built; that a new PIN and its confirmation cannot be one form on USSD; a native speaker's review of the Amharic notices.
- 2026-12-22 (wallet system, branch `claude/cool-cerf-suik3f`) — **The wallet system is specified in [../wallet/](../wallet/README.md); requests to the platform sessions are in [../coordination/](../coordination/README.md).** *Changed:* new folders `wallet/` (documents only) and `coordination/`; entries for both in the root `AGENTS.md`, `REUSE.toml` and `LICENSES/`. No code, specification, contract or ADR of the platform changed. *Verified:* `make reuse-lint`, `make docs-site`, the consistency check of the wallet documents. *Open:* the maintainer decides on requests CR-0001 to CR-0008. *Next for the platform:* nothing until a request is accepted. The state of the wallet system is kept in [../wallet/WORKLOG.md](../wallet/WORKLOG.md).
