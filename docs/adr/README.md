# Architecture Decision Records

Significant design decisions are recorded here in the [MADR](https://adr.github.io/madr/) format ([template](template.md)). An ADR is immutable once accepted; reversing a decision means writing a new ADR that supersedes it.

Write an ADR when a decision is hard to reverse, affects more than one component, adds or replaces a dependency ([dependencies.md](../engineering/dependencies.md)), changes a `MUST` requirement, or chooses between reasonable alternatives that a future reader would question.

Files are named `NNNN-short-title.md` with a four-digit, never-reused number. The numbers and phases below match spec §32; ADRs from 0026 on record decisions taken during the phases.

## Index

| ADR | Decision | Phase | Status |
|---|---|---|---|
| [0001](0001-monorepo-and-toolchains.md) | Monorepo with per-component toolchains and a top-level Makefile | P0 | Accepted |
| [0002](0002-flatbuffers-sectioned-bundles.md) | FlatBuffers sections in a hashed container for bundles | P1 | Accepted |
| [0003](0003-section-level-deltas.md) | Section-level deltas with zstd `--patch-from` | P2 | Accepted |
| [0004](0004-tuf-style-update-security.md) | TUF-style update security with offline root keys | P2 | Accepted |
| [0005](0005-connectrpc-and-protobuf.md) | ConnectRPC and Protocol Buffers for all APIs | P2 | Accepted |
| [0006](0006-modular-monolith-with-roles.md) | Modular monolith with deployable roles instead of microservices | P2 | Accepted |
| [0007](0007-postgresql-and-object-storage.md) | PostgreSQL as system of record and job queue; S3-compatible object storage | P2 | Accepted |
| [0008](0008-riverpod-runtime-state-engine.md) | Riverpod as the runtime state engine | P3 | Accepted |
| [0009](0009-pxl-typed-expression-language.md) | PXL: a typed expression language compiled to bytecode | P1 | Accepted |
| [0010](0010-layered-widget-model.md) | Layered widget model with a descriptor registry | P1 | Accepted |
| [0011](0011-plux-functions-rust-wasm.md) | Plux Functions: Rust compiled to WebAssembly; explicit placement | P7 | Accepted |
| [0012](0012-dpop-hardware-keys-and-attestation.md) | DPoP with hardware-backed keys plus platform attestation | P6 | Accepted |
| [0013](0013-plux-canvas.md) | Plux Canvas: CanvasKit, a port of Flutter's layout, and one canvas worker | P11 | Accepted |
| [0014](0014-studio-stack.md) | The Studio stack | P11 | Accepted |
| [0015](0015-single-draft-with-snapshots-and-locks.md) | Single draft with snapshots and exclusive plugin locks | P2 | Accepted |
| 0016 | Local database adapter model with Drift as default | P5 | Covered by [ADR-0049](0049-local-persistence.md) |
| [0017](0017-ai-generation.md) | AI generation: any OpenAI-compatible model, edit operations and validation-driven repair | P12 | Accepted |
| [0018](0018-unified-error-model.md) | Unified error model with registered codes and reasons | P1 | Accepted |
| 0019 | Approvals bound to artifact content hashes | P9 | Planned |
| [0020](0020-build-once-promote-releases.md) | Build-once-promote app releases as the unit of activation | P2 | Accepted |
| [0021](0021-sync-all-plugins-at-start.md) | Sync all plugins at app start instead of lazy loading | P3 | Accepted |
| [0022](0022-open-core-licensing.md) | Open-core licensing: Apache-2.0 client side, AGPL-3.0 server and Studio, commercial `ee/` | P0 | Accepted |
| [0023](0023-mixed-screens-slots-and-plux-view.md) | Mixed native/plugin screens: native slots and `PluxView` with shared exposed state | P4 | Accepted |
| [0024](0024-no-code-generated-projects.md) | No-code generated projects: a deterministic Go generator over a versioned shell spec | P4 | Accepted |
| [0025](0025-document-schema-toolchain.md) | Document schema toolchain: validation, canonicalisation and code generation | P1 | Accepted |
| [0026](0026-identity-tenancy-and-access.md) | Built-in accounts with TOTP, org-bound credentials and row-level scopes | P2 | Accepted |
| [0027](0027-asset-pipeline.md) | Asset pipeline: uploads, WebAssembly image codecs and dotLottie | P2 | Accepted |
| [0028](0028-cli-credential-storage.md) | The CLI keeps its token in the OS keychain | P2 | Accepted |
| [0029](0029-on-device-verification.md) | On-device verification of manifests and bundles | P3 | Accepted |
| [0030](0030-native-code-in-plux-flutter.md) | Native code in `plux_flutter`: memory maps and zstd over FFI | P3 | Accepted |
| [0031](0031-rendering-model.md) | Rendering model: generated node builders over mapped sections | P3 | Accepted |
| [0032](0032-design-tokens-to-material-and-cupertino.md) | Design tokens mapped to Material 3 and Cupertino themes | P3 | Accepted |
| [0033](0033-documentation-site.md) | Documentation site: Starlight on Bun, published to GitHub Pages | P3 | Accepted |
| [0034](0034-runtime-telemetry.md) | Runtime telemetry: consent-gated events buffered and sent by the sync isolate | P3 | Accepted |
| [0035](0035-device-tests-in-ci.md) | Device end-to-end tests in CI: emulators and simulators on GitHub's free runners | P3 | Accepted |
| [0036](0036-size-budgets-per-build.md) | Size budgets per build: what a device downloads, and the APK file | P3 | Accepted |
| [0037](0037-up-to-date-check-installed-digest.md) | Up-to-date check: a digest of the installed bundles, and a budget on bodies | P3 | Accepted |
| [0038](0038-flutter-support-window.md) | Flutter support window: from 3.47 on, the latest stable and the previous one | P3 | Accepted |
| [0039](0039-action-engine-core.md) | Action engine core in P4, the action catalogue in P5 | P4 | Accepted |
| [0040](0040-navigation-delegate-and-router-adapters.md) | Navigation: plain `Navigator` by default, router adapters as packages | P4 | Accepted |
| [0041](0041-native-catalogue-and-host-builds.md) | Native catalogue and host builds: one registration, a static scanner, validation per build | P4 | Accepted |
| [0042](0042-quick-start-moves-to-p10.md) | The ten-minute quick start is measured in P10 | P4 | Accepted |
| [0043](0043-affected-only-ci.md) | Affected-only CI: a pull request runs what it can affect, `main` runs everything | P4 | Accepted |
| [0044](0044-junit-4-for-the-android-host-tests.md) | JUnit 4 is accepted for the Android add-to-app host's tests only | P4 | Accepted |
| [0045](0045-action-engine-completion.md) | Action engine completion: triggers, policies, errors, flows and traces on the P4 core | P5 | Accepted |
| [0046](0046-state-engine.md) | State engine: scoped providers, typed writes, computed entries, persistence and migrations | P5 | Accepted |
| [0047](0047-forms-validators-regex-and-phone.md) | Forms and validators, with one regex engine and one phone table for Go and Dart | P5 | Accepted |
| [0048](0048-data-layer.md) | Data layer: own clients on the runtime's HTTP stack, an encrypted outbox, no new dependency | P5 | Accepted |
| [0049](0049-local-persistence.md) | Local persistence: one adapter interface, a built-in store in the core, Drift with SQLCipher for collections | P5 | Accepted |
| [0050](0050-animation-engine.md) | Animation: Flutter's animation framework driven by the bundle, Lottie and Rive in optional packages | P5 | Accepted |
| [0051](0051-device-actions-packages-and-capabilities.md) | Device actions, optional device packages and the capability model | P5 | Accepted |
| [0052](0052-plux-test-and-import-tools.md) | Plux Test and the import tools: generated Flutter tests, YAML scenarios, OpenAPI and GraphQL libraries | P5 | Accepted |
| [0053](0053-remote-security-configuration.md) | Remote security configuration: one settings source, versions and signed deltas | P6 | Accepted |
| [0054](0054-update-metadata-roles.md) | Update metadata completed: root, targets, snapshot and timestamp | P6 | Accepted |
| [0055](0055-confidential-bundles.md) | Confidential bundles: content keys wrapped to device keys, no deltas | P6 | Accepted |
| [0056](0056-secure-gateway-and-sca.md) | The secure gateway and strong customer authentication | P6 | Accepted |
| [0057](0057-plux-security-rasp.md) | `plux_security`: runtime application self-protection | P6 | Accepted |
| [0058](0058-encryption-at-rest-native-aes-gcm.md) | Encryption at rest and native AES-GCM | P6 | Accepted |
| [0059](0059-secure-ui.md) | Secure UI: secure widgets, secure pages, overlay filtering and inactivity lock | P6 | Accepted |
| [0060](0060-signing-backends-and-audit-checkpoints.md) | Signing backends and audit checkpoints | P6 | Accepted |
| [0061](0061-server-held-configuration.md) | Server-held configuration: server-bound and live values, the epoch and the version check | P6 | Accepted |
| [0062](0062-function-host-abi.md) | The function host ABI: one JSON-based interface for both placements | P7 | Proposed |
| [0063](0063-function-builds-provenance.md) | Function builds on the server: the builder role, provenance and versions | P7 | Proposed |
| [0064](0064-function-isolation.md) | Function isolation: runner, egress, key-value store and limits | P7 | Proposed |
| [0065](0065-imported-signing-keys-apple-receipt.md) | Imported signing keys and Apple's fraud-metric receipt | P7 | Proposed |
| [0066](0066-localisation-engine.md) | Localisation engine: CLDR data per app locale in the bundle, MessageFormat, Flutter's widget strings | P8 | Proposed |
| [0067](0067-calendar-systems.md) | Calendar systems: Gregorian, Ethiopian, Umm al-Qura and Persian behind one interface | P8 | Proposed |
| [0068](0068-translation-workflow.md) | Translation workflow: statuses in the document, roles, formats | P8 | Proposed |
| [0069](0069-accessibility-checks-and-report.md) | Accessibility checks at publish, waivers, report and runtime semantics | P8 | Proposed |
| [0070](0070-golden-tests.md) | Golden tests: harness, canonical renderer, server baselines, publish gate | P8 | Proposed |
| [0071](0071-catalogue-completion.md) | Catalogue completion: the widget catch-up, widget packages and `catalogue-check` | P8 | Proposed |
| [0072](0072-p9-scope-p16-mini-apps.md) | P9 scope: Phase P16 for mini-apps; `SEC-191` to P12; `DX-005` and `DEP-060` withdrawn | P9 | Accepted |
| [0073](0073-roles-permissions-and-scoping.md) | Roles, the permission catalogue, custom roles and scoping | P9 | Accepted |
| [0074](0074-identity-federation.md) | Identity federation: OIDC providers, SAML 2.0, SCIM 2.0, JIT provisioning, group mapping | P9 | Accepted |
| [0075](0075-webauthn-step-up.md) | WebAuthn step-up and the CLI's browser step-up | P9 | Accepted |
| [0076](0076-approval-engine.md) | The approval engine: policies as documents, content-hash binding, signed approval records, break-glass, change freezes | P9 | Accepted |
| [0077](0077-signed-control-document.md) | The signed control document, kill switches, mandatory updates and silent push | P9 | Accepted |
| [0078](0078-rollouts-and-health-gates.md) | Rollouts: bucketing, server-side targeting, schedules and health gates | P9 | Accepted |
| [0079](0079-flags-and-experiments.md) | Feature flags and experiments: `Variant` nodes, assignment, exposure and sequential analysis | P9 | Accepted |
| [0080](0080-telemetry-and-analytics-storage.md) | Telemetry ingestion and analytics storage: PostgreSQL rollups, ClickHouse, retention, exports | P9 | Accepted |
| [0081](0081-notifications-webhooks-and-function-triggers.md) | Notifications, Standard Webhooks and function triggers | P9 | Accepted |
| [0082](0082-audit-export-reconstruction-and-egress.md) | Audit export, reconstruction releases, data-subject requests and the egress list | P9 | Accepted |
| [0083](0083-kubernetes-ha-backups-and-air-gap.md) | Kubernetes: the Helm chart, HA components, backups, air-gapped bundles and IaC modules | P9 | Accepted |
| [0084](0084-enterprise-edition-and-licence-files.md) | Enterprise edition boundary and licence files | P9 | Accepted |
| [0085](0085-slos-dashboards-and-alert-rules.md) | Service level objectives, dashboards and alert rules | P9 | Accepted |
| [0086](0086-restriction-policies-and-effective-permissions.md) | Restriction policies, effective permissions and explain | P9 | Accepted |
| [0087](0087-dev-session-transport-trust-and-pairing.md) | Dev-session transport, trust and pairing: WebSocket device channel, development-signed dev bundles, pairing token, socket ticket | P10 | Accepted |
| [0088](0088-splitting-the-studio-clauses.md) | Splitting the Studio clauses of the dev-session requirements | P10 | Accepted |
| [0089](0089-incremental-compilation-and-hot-apply.md) | Incremental compilation and hot apply | P10 | Accepted |
| [0090](0090-dev-stream-events-redaction-and-trace-file.md) | Dev stream event schema, redaction and the trace file | P10 | Accepted |
| [0091](0091-devtools-in-host-apps-and-release-absence.md) | Devtools in host apps, release absence and the `plux_security` development mode | P10 | Accepted |
| [0092](0092-background-sync.md) | Background sync | P10 | Accepted |
| [0093](0093-dev-app-and-host-kit.md) | The Dev app and the host kit | P10 | Accepted |
| [0094](0094-studio-localisation-and-direction.md) | Studio localisation and direction | P11 | Accepted |
| [0095](0095-studio-editing-model.md) | Studio editing model: locks, autosave, undo, change sets, clipboard and canvas | P11 | Accepted |
| [0096](0096-studio-live-channels.md) | Studio live channels and the shared stream layer | P11 | Accepted |
| [0097](0097-release-requests-and-visual-diffs.md) | Release requests and visual diffs | P11 | Accepted |
| [0098](0098-library-templates-and-components.md) | Library: templates and components authored in Studio | P11 | Accepted |
| [0099](0099-studio-language-services.md) | Studio language services: Wasm validator and the Rust editor bridge | P11 | Accepted |
| [0100](0100-p11-scope-changes.md) | P11 changes to MUST requirements in specification 1.10.0 | P11 | Accepted |
| [0101](0101-structural-session-replay.md) | Structural session replay: consent-gated, redacted, bounded, kept per app with retention | P11 | Proposed |
| [0103](0103-shadcn-stock-design.md) | Studio uses shadcn/ui as it ships: Base UI, base-nova, its neutral theme, Inter and lucide | P11 | Accepted |
| [0104](0104-dev-app-phone-sign-in.md) | The Dev app signs a phone in once and joins Studio sessions with a number match | P11 | Accepted |
| [0105](0105-function-dependencies-as-verified-crates.md) | Function dependencies travel as verified crate archives, stored once, and the allowlist pins their contents | P11 | Accepted |
| [0106](0106-builds-isolated-by-a-private-view-and-landlock.md) | Each build runs in a private view of the filesystem, restricted by Landlock, with no capabilities | P11 | Accepted |
| [0107](0107-per-organisation-build-caches.md) | Server builds reuse the compiled dependencies of their own organisation, and never a compiled function | P11 | Accepted |
| [0108](0108-gateway-changes-need-a-step-up.md) | Changes to the gateway need their own permission and a step-up | P11 | Accepted |
| [0109](0109-organisation-development-root-for-the-dev-app.md) | The Dev app trusts each app's development key through its organisation's development root | P11 | Accepted |
| [0110](0110-no-alignment-guides-or-snapping-on-the-canvases.md) | The canvases have no alignment guides, distance labels or snapping | P11 | Accepted |
| [0111](0111-screen-frames-grow-to-hold-their-content.md) | A screen's frame grows to hold its page's scroll content | P11 | Accepted |
| [0112](0112-design-time-pxl-evaluation-on-the-canvas.md) | The canvas evaluates design-time expressions with the PXL engine, in the background | P11 | Accepted |
| [0113](0113-visual-diff-parked.md) | The visual diff of the publish flow is parked | P11 | Accepted |
| [0114](0114-signed-in-calls-are-limited-per-principal.md) | Signed-in calls are limited per principal, not per address | P11 | Accepted |
| [0115](0115-no-release-yet-is-a-sync-state.md) | "No release yet" is a sync state, not a failed sync | P11 | Accepted |
| [0116](0116-format-rules-are-not-registry-limits.md) | Format rules are not registry limits | P11 | Accepted |
| [0117](0117-dev-session-assets-by-hash.md) | A dev session's assets come from the session, by hash, as a release's do | P11 | Accepted |
| [0119](0119-pages-rebuild-only-for-what-they-read.md) | Pages build again only for what they read; shells build tabs when shown; first icons load with the release | P11 | Accepted |
| [0118](0118-dev-app-keeps-the-last-dev-bundles.md) | The Dev app keeps each app's last dev bundles and opens them without Studio | P11 | Accepted |
| [0120](0120-bundle-the-cupertino-icon-font.md) | `plux_flutter` bundles the Cupertino icon font through `cupertino_icons` | P11 | Accepted |
| [0121](0121-dev-session-stand-in-signed-in-user.md) | A dev session in the Dev app may stand in a signed-in user, with no token | P11 | Accepted |
| [0122](0122-media-assets-on-demand.md) | Media assets come from Plux storage, fetched when shown | P11 | Accepted |
| [0123](0123-text-channels-and-ussd.md) | Text channels: one design, a class per element, USSD first | P17 | Accepted |
| [0124](0124-server-execution-of-signed-releases.md) | Signed releases run on the server, pinned by action conformance vectors | P17 | Accepted |
| [0125](0125-server-runtimes.md) | Server runtimes: an identity of their own, keys in the signing backend, releases as devices get them | P17 | Accepted |
| [0126](0126-identity-on-ussd.md) | Identity on USSD: auth delegate, sealed PIN, session-bound tokens and strong customer authentication | P17 | Accepted |
| [0127](0127-ussd-under-the-maximum-profile.md) | USSD under the maximum profile needs an audited exception that names its factors | P17 | Accepted |
| [0128](0128-user-data-store.md) | The user-data store of text channels: hosted by Plux or by the institution | P17 | Accepted |
| [0129](0129-gateway-adapters-and-smpp.md) | Gateway adapters: two complete interfaces, a profile per operator, an SMPP client of our own | P17 | Accepted |
| [0130](0130-ussd-push-and-sms.md) | USSD push, SMS and `sendSms`: off by default, templates only | P17 | Accepted |
| [0131](0131-short-codes-routing-and-handoff.md) | Short codes belong to organisations, open apps, and can continue a flow from the app | P17 | Accepted |
| [0132](0132-payments-collaboration-multi-tenant-parked.md) | Phases P13, P14 and P15 are parked, to be reviewed; `SAAS-001` moves to P16 | P11 | Accepted |
| [0133](0133-free-models-and-the-evaluation-gate.md) | A free model is one with open weights, and what the evaluation gate proves | P12 | Accepted (the rule of five nights proposed) |
| [0134](0134-the-ai-role-and-the-way-to-providers.md) | The `ai` role: no listener, no signer, and providers reached only through `egress` | P12 | Accepted |
| [0135](0135-ai-output-is-a-reviewed-proposal.md) | AI output is a proposal that a person accepts, change by change | P12 | Accepted |
| [0136](0136-mcp-server-as-a-local-command.md) | The MCP server is a local command that reads and proposes | – | Proposed, parked |
| [0145](0145-general-confirmation.md) | A person can confirm any act of an application, and the application can check it itself | P17 | Accepted |
| [0146](0146-ussd-gateway-of-an-institution.md) | An institution can take a typed secret itself, before the ussd role | P17 | Accepted |
| [0150](0150-direct-and-sealed-calls.md) | An application may have its calls passed on unchanged or sealed | P6 | Accepted |
| [0151](0151-permitted-releases.md) | An application can permit plugin releases itself | P6 | Accepted |
| [0152](0152-application-session-and-secret-input.md) | The runtime keeps the application's session, signs each call and seals a typed secret | P6 | Accepted |
| [0153](0153-proven-keys-in-the-assertion.md) | The assertion can name the proven keys of a device | P6 | Accepted |
| [0154](0154-money-in-minor-units.md) | A data source says how its server writes money | P5 | Accepted |
| [0155](0155-signals-for-a-watch.md) | Signals for an independent watch, and the owner's stop key | P6 | Accepted |
| [0156](0156-a-function-as-a-data-source.md) | A Plux Function as a data source | P5 | Accepted |
| [0157](0157-mini-apps.md) | Mini apps run in a runtime of their own | P16 | Accepted |

The decisions for planned ADRs are summarised in spec §32 and §34.1. Each is written in full before or alongside the first implementation that depends on it, and its status is updated here.
