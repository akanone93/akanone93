# Plux — System Requirements Specification

**Document ID:** `SRS-PLUX-001`
**Version:** 1.43.0
**Status:** Draft — living document, revised as implementation proceeds
**Date:** 2026-12-31
**Applies to:** Plux Schema, Plux Compiler, Plux Server, Plux Functions, `plux_flutter` runtime, Plux Dev app, Plux Studio, Plux CLI, Plux AI

> **Plux — Plugin Experience.** Build native Flutter screens visually, compile them into signed binary plugins, and ship them to every device in seconds — with high-assurance security, zero parse cost, and full control over who changes what.

---

## Table of Contents

1. [Introduction and Goals](#1-introduction-and-goals)
2. [Product Overview](#2-product-overview)
3. [Scope and Non-Goals](#3-scope-and-non-goals)
4. [Document Conventions](#4-document-conventions)
5. [Delivery Phases and Milestones](#5-delivery-phases-and-milestones)
6. [System Architecture](#6-system-architecture)
7. [Plux Document Model](#7-plux-document-model)
8. [Widget Catalogue — the Layered Model](#8-widget-catalogue--the-layered-model)
9. [Compiler and Bundle Format](#9-compiler-and-bundle-format)
10. [Releases, Versioning, Deltas and Device Sync](#10-releases-versioning-deltas-and-device-sync)
11. [Plux Server (Backend)](#11-plux-server-backend)
12. [Flutter Runtime](#12-flutter-runtime)
13. [Navigation and Host Integration](#13-navigation-and-host-integration)
14. [Actions, Expressions, State, Data and Presentation](#14-actions-expressions-state-data-and-presentation)
15. [Security](#15-security)
16. [Plux Functions — the Compute Layer](#16-plux-functions--the-compute-layer)
17. [Localisation and Accessibility](#17-localisation-and-accessibility)
18. [Governance, Rollouts and Experiments](#18-governance-rollouts-and-experiments)
19. [Observability and Analytics](#19-observability-and-analytics)
20. [Plux Dev App and Live Debugging](#20-plux-dev-app-and-live-debugging)
21. [Plux Studio](#21-plux-studio)
22. [Plux CLI, Testing Toolkit and Developer Experience](#22-plux-cli-testing-toolkit-and-developer-experience)
23. [AI Generation](#23-ai-generation)
24. [Payments](#24-payments)
25. [Collaboration](#25-collaboration)
26. [Multi-tenant Operation](#26-multi-tenant-operation)
27. [Deployment and Operations](#27-deployment-and-operations)
28. [Quality Assurance and Verification](#28-quality-assurance-and-verification)
29. [CI/CD and Software Supply Chain](#29-cicd-and-software-supply-chain)
30. [Non-Functional Targets](#30-non-functional-targets)
31. [Standards and Compliance Mapping](#31-standards-and-compliance-mapping)
32. [Architecture Decision Records](#32-architecture-decision-records)
33. [Repository Layout](#33-repository-layout)
34. [Decisions, Editions and Risks](#34-decisions-editions-and-risks)
35. [Glossary](#35-glossary)
36. [Text Channels and USSD](#36-text-channels-and-ussd)
- [Appendix A — Plux Document Example](#appendix-a--plux-document-example)
- [Appendix B — Bundle Container](#appendix-b--bundle-container)
- [Appendix C — Widget Catalogue](#appendix-c--widget-catalogue)
- [Appendix D — Built-in Action Catalogue](#appendix-d--built-in-action-catalogue)
- [Appendix E — Binding Expressions (PXL)](#appendix-e--binding-expressions-pxl)
- [Appendix F — Error Code Catalogue](#appendix-f--error-code-catalogue)
- [Appendix G — Metrics and Telemetry Events](#appendix-g--metrics-and-telemetry-events)
- [Appendix H — Configuration Reference](#appendix-h--configuration-reference)
- [Appendix I — Host Integration API Sketch](#appendix-i--host-integration-api-sketch)
- [Appendix J — Brand](#appendix-j--brand)
- [Appendix K — Requirement Index](#appendix-k--requirement-index)
- [Document Control](#document-control)

---

## 1. Introduction and Goals

### 1.1 Purpose

This document is the authoritative requirements baseline for **Plux**, a server-driven UI and plugin platform for Flutter mobile applications — highly secure, and suitable for financial applications such as banking. It specifies *what* every Plux component must do, how well, and in which delivery phase. The engineering handbook (to be written under `docs/engineering/`) specifies *how* it is built. When this document and any other source disagree, this document wins until it is amended by pull request.

### 1.2 Product vision

Mobile teams lose weeks to app-store release cycles for changes that are "just UI" — a new loan product page, a campaign banner, an onboarding tweak, a regulatory disclosure. Existing answers force a trade-off: code generators still need a store release; JSON-driven UI frameworks are slow to parse and hard to secure; code-push tools patch Dart code and sit uneasily with store policies and security teams.

Plux removes the trade-off:

- Developers design **apps → plugins → pages → actions** in **Plux Studio**, or author them as JSON, or generate them with AI.
- The **Plux Server** validates, compiles and **signs** every published plugin into a **FlatBuffers binary**, and computes **binary deltas against every older version**.
- Teams can build a **complete app without code**: creating an app in Studio generates a ready-to-build Flutter project, and every screen and flow after that is built in Studio (§22.4). Existing apps instead add the package and adopt Plux one screen — or one widget — at a time.
- The **`plux_flutter`** package — added to any new or existing Flutter app with `flutter pub get` — downloads **all plugins at app start** (deltas only), caches them, verifies them, and renders them as **native Flutter widgets with zero parse cost**. Any plugin screen can navigate to any other plugin screen or to any native screen.
- Logic that declarative actions cannot express — a loan amortisation schedule, a fee engine, an eligibility rule — runs as **Plux Functions**: unrestricted Rust code compiled to WebAssembly and executed in a sandbox — on the server for trusted results, or on the device for offline logic.
- Every request from a device is **bound to a hardware-backed key (DPoP)** and **backed by platform attestation**, so an operator can trust that the caller is its genuine, unmodified app on a genuine device.

### 1.3 Design goals

| # | Goal | Consequence for the design |
|---|---|---|
| G1 | **Performance is a feature.** | Binary bundles read zero-copy from memory-mapped files; expressions are pre-compiled bytecode; rebuilds are fine-grained; deltas are tiny. Every performance claim has a benchmark in CI (§30). |
| G2 | **High-assurance security by default.** | Hardware-bound keys, DPoP on every request, Play Integrity / App Attest, signed and anti-rollback updates, sandboxed compute, tamper-evident audit. The `maximum` security profile (§15.12) is one switch. |
| G3 | **Developer joy.** | Ten minutes from `flutter create` to a Studio-built page on a real phone. Typed routes, typed functions, clear errors with fix-its, live device preview with logs and action traces. |
| G4 | **No-code or incremental — the team chooses.** | New apps can be built entirely in Studio from a generated project. Existing apps adopt Plux one screen, one widget slot or one flow at a time, with two-way navigation and two-way embedding between plugin and native content on the same screen. |
| G5 | **Offline-first, resilient and bounded.** | All plugins are cached locally; the last known good release always runs; a broken release is rolled back automatically; a failing page never crashes the host app; every size and resource is governed by configurable limits (§30.4). |
| G6 | **Correct by construction.** | Everything is validated and type-checked at publish time — references, route parameters, expressions, accessibility, performance budgets — so errors are caught in Studio, not on a customer's phone. |
| G7 | **Governed change.** | Immutable versions, four-eyes approvals bound to content hashes, staged rollouts, kill switches, and a full answer to "what exactly did this user see on this date?". |
| G8 | **Self-hosted by design.** | Every capability runs on the operator's own infrastructure, including air-gapped networks, with no dependency on a vendor cloud. |
| G9 | **Standards over invention.** | RFC 9449 DPoP, TUF-style update security, OpenTelemetry, OpenAPI, ICU/CLDR, WCAG 2.2, OWASP MASVS/ASVS, W3C Design Tokens, SLSA. Invent only where no standard exists, and document why in an ADR. |
| G10 | **Readable end to end.** | An experienced engineer can read the repository and understand why each decision was made. Every significant decision has an ADR; every requirement has a test. |

### 1.4 Priority order for trade-offs

When requirements conflict, resolve in this order:

1. **Security and correctness** — never traded away.
2. **Performance** — on the device first, then the server, then Studio.
3. **Developer experience** — ease of use for the developers building with Plux.
4. **Operability** — observability, upgrades, recovery.
5. **Feature breadth.**

### 1.5 Target markets and strategic context

| Market | Why Plux | What they need most |
|---|---|---|
| **Financial services, fintech and payments** | Regulated products change often (rates, fees, disclosures, campaigns) but store releases are slow and risky. | Security (§15), four-eyes governance (§18), audit reconstruction (`SEC-142`), Functions for financial logic (§16), deep localisation (§17), self-hosting (§27). |
| **Quick-commerce, delivery and logistics** | Campaigns, flash sales and rider flows change daily; couriers work on poor networks. | Tiny deltas, offline outbox, real-time tracking, scheduled campaigns, A/B tests, geo targeting (§10, §14, §18). |
| **Enterprises with platform teams** | Many apps, many teams, shared design systems, compliance. | SSO/SCIM, RBAC, approval policies, shared component libraries, GitOps export, SIEM export (§18, §21). |
| **Solo developers and startups** | Ship fast, iterate without resubmitting to stores — or without writing code at all. | Free local stack, generated no-code projects, templates, AI generation, live device preview (§20, §22, §23). |
| **Super-apps** | Host partner mini-apps safely inside one binary — a common pattern in payment and lifestyle apps. | Mini-app mode with isolation and capability grants (`HST-020`). |

### 1.6 Intended audience

- Engineers building any Plux component, human or AI agent.
- Reviewers and maintainers deciding scope.
- Security, risk and compliance reviewers at operator organisations.
- Prospective customers and employers evaluating the engineering quality of the project.

---

## 2. Product Overview

### 2.1 Components

| Component | Technology | Role |
|---|---|---|
| **Plux Schema** | JSON Schema 2020-12, widget descriptors | The versioned document model for apps, plugins, pages, components, actions, state, data, themes and translations. Single source for validation, code generation, Studio panels and AI grounding. |
| **Plux Compiler** | Go library | Validates, type-checks, optimises and encodes documents into signed FlatBuffers bundles. Runs in the server, in the CLI and in CI — same code everywhere. |
| **Plux Server** | Go, ConnectRPC, PostgreSQL, S3-compatible storage | Stores documents, runs the publish pipeline, manages releases, deltas, rollouts, experiments, approvals, devices, telemetry and Functions. One binary, deployable as separate roles (`api`, `worker`, `fnrunner`). |
| **Plux Functions** | Go → WebAssembly | Sandboxed compute for logic that declarative actions cannot express, running on the server (`wazero`) or on the device (interpreter). |
| **`plux_flutter`** | Dart, Flutter, Riverpod, FFI | The runtime package: sync, verification, rendering, navigation, actions, state, local database, animations, security. |
| **Plux Dev app** | Flutter | A ready-made host app that pairs with Studio by QR code, shows drafts live on a real device, and streams logs, action traces, state and network to Studio. |
| **Reference host apps** | Flutter | *Plux Bank* and *Plux Express*: reference integrations demonstrating financial and delivery use cases end to end. |
| **Plux Studio** | Bun, TypeScript, React, shadcn/ui, WebGL canvas | The web workspace: apps grid, plugin graph, a Figma-like design canvas, editors, releases, approvals, experiments, localisation, analytics and administration. |
| **Plux CLI** | Go (single static binary) | `plux create`, `init`, `pull`, `codegen`, `validate`, `publish`, `fn`, `test`, `ai` and more — for developers and CI. |
| **Plux AI** | Provider-agnostic adapter in Go | Generates pages, flows, actions, translations, mock data and function scaffolds as schema-valid JSON. |

The folder `wallet/` holds a separate product, the wallet system, which uses Plux through its published contracts. It has its own specification in [`wallet/docs/`](../wallet/docs/overview.md). Plux never depends on it, and the non-goal that the Plux Server stores no end-user data (§3.2) is unchanged. `coordination/` holds the requests between parallel sessions.

### 2.2 Core concepts

| Concept | Definition |
|---|---|
| **Organization** | A tenant. Owns apps, teams, members, keys, policies. |
| **App** | A product that runs inside one host application (e.g. "CBE Mobile"). Owns plugins, theme, locales, data sources, environments, the native route catalogue and security policy. |
| **Plugin** | A versioned collection of resources — pages, components, assets, translations, state, data bindings, local collections, action flows and function references — that together form one cohesive feature area of an app (e.g. "Loans", "Onboarding", "Campaigns"). The unit of ownership, locking, versioning and delta sync. |
| **Page** (screen) | A navigable screen, dialog or bottom sheet within a plugin, with an app-wide unique route name, typed parameters, state, data sources and a widget tree. |
| **Node** | One widget instance in a page tree. |
| **Component** | A reusable, linked widget subtree with typed props, slots and events. Editing the master updates all instances. |
| **Template** | A saved snapshot of a widget subtree that is copied on insert. Visibility: private, organization or public. |
| **Action graph** | A typed, bounded graph of actions triggered by an event (tap, page enter, state change…). |
| **PXL** | Plux Expression Language — a small, typed, side-effect-free expression language compiled to bytecode (§14.2). |
| **Plugin version** | An immutable, compiled, signed build of a plugin. |
| **App release** | An immutable, validated set of plugin versions plus app-level resources. The unit that devices activate atomically. |
| **Bundle** | The compiled binary of a plugin version (`.pxb`) or of app-level resources. |
| **Manifest** | The signed document describing the current app release for a channel, with hashes and delta availability. |
| **Delta** | A binary patch that transforms an installed bundle into a newer one. |
| **Environment** | An isolated deployment target for an app (development, staging, production, custom). |
| **Channel** | A release stream within an environment (e.g. `production`, `beta`, `internal`). |
| **Native route** | A screen implemented in the host app's own Flutter code and made known to Plux (by router discovery or one-place registration), so plugin pages can navigate to it. |
| **Native slot** | A widget implemented in the host app's own code, placed inside a plugin page and rendered natively on the device. |
| **Generated project** | A complete, ready-to-build Flutter project produced by Plux for no-code apps. |
| **Plux Function** | A versioned, sandboxed Go/WASM function invoked from actions. |
| **Assurance level** | The server's confidence in a device, derived from attestation (AL0–AL3, `SEC-007`). |

### 2.3 End-to-end flow

```mermaid
flowchart LR
    subgraph Author
      S[Plux Studio / CLI / AI] -->|JSON documents| D[(Drafts in PostgreSQL)]
    end
    subgraph Publish
      D --> V[Validate + type-check] --> C[Compile to FlatBuffers] --> G[Sign] --> X[Deltas vs every older version]
      X --> A{Approval policy}
    end
    subgraph Release
      A -->|approved| R[App release] --> RO[Rollout: channel, %, targeting]
    end
    subgraph Device
      RO -->|signed manifest| M[Runtime at app start] --> DL[Download deltas for ALL plugins] --> VE[Verify signature + hashes] --> AC[Atomic activate] --> RE[Render + run actions]
      RE -->|DPoP + attestation| F[Plux Functions]
      RE -->|telemetry| T[Analytics / health]
      T -->|regression| RO
    end
```

### 2.4 Personas and usage models

#### 2.4.1 Solo developer — "Sara ships a side project without code"

Sara runs `docker compose up` for a free local Plux stack, creates an app in Studio and downloads the generated Flutter project, builds it once for the stores, opens Studio, types *"onboarding with three slides and a sign-up form"* into the AI prompt, tweaks it on the canvas, scans a QR code with the Plux Dev app and sees it on her phone. She publishes; her app picks it up on next launch. When she wants a paywall experiment, she clones a template and starts an A/B test. No store release after the first one.

#### 2.4.2 Enterprise platform team — "Many squads, one design system"

The platform team connects Plux to Entra ID via OIDC and SCIM, locks a shared component library built from the corporate design tokens, and defines approval policies: staging needs one reviewer, production needs two approvers from different teams. Each squad owns plugins. Releases are exported to Git for audit, published from CI with OIDC workload identity, and monitored in Grafana through the shipped dashboards.

#### 2.4.3 Financial services — "Launch a new loan product this week, not next quarter"

The product team builds the loan application plugin in Studio. The rate and schedule logic is a Plux Function (`loan.calculateSchedule@v3`) using exact decimal arithmetic. The security profile is `maximum`: hardware-bound DPoP keys, strong device integrity required for the application flow, screenshots blocked, confidential (encrypted) bundles, secure PIN pad with randomised layout, transaction signing bound to biometrics. Compliance approves the release with a WebAuthn step-up; the approval is bound to the exact bundle hash. A staged rollout reaches 5% of customers in one city first. When the regulator asks what a customer saw on 3 March, the audit trail reconstructs the exact release and page.

#### 2.4.4 Quick-commerce — "Flash sale at 18:00, rider flow change at 20:00"

Marketing schedules a campaign plugin to go live at 18:00 and expire at midnight, targeted by city, with two banner variants in an A/B test. Deltas are a few kilobytes, so couriers on 3G get the new proof-of-delivery step within one app start. Order tracking binds to a WebSocket stream; rider actions queue in an offline outbox and replay when the network returns. If crash rate rises, the rollout pauses itself.

### 2.5 Differentiation

| Alternative | Approach | Where Plux is different |
|---|---|---|
| Visual code generators | Generate Flutter source; a store release ships every change. | Plux ships changes without store releases, with governance and staged rollouts. |
| JSON server-driven UI libraries | Download JSON, parse and interpret at runtime. | Plux compiles to FlatBuffers (no parse), type-checks at publish, signs and delta-updates bundles, and ships a full platform (Studio, governance, security, analytics). |
| Flutter Remote Flutter Widgets (RFW) | Low-level widget library format. | Plux provides the full platform around a curated, versioned widget model, plus actions, state, data, security and tooling. |
| Dart code-push | Patches compiled Dart code. | Plux ships data, not code: no executable code is downloaded (store-policy-safe, `SEC-054`), changes are reviewable and governed per plugin. |
| Remote config / in-app messaging tools | Change values or overlay messages. | Plux ships entire screens and flows with navigation, state, data and compute. |

---

## 3. Scope and Non-Goals

### 3.1 In scope

- All components in §2.1, delivered in the phases of §5.
- Android and iOS host applications built with Flutter, including Flutter modules embedded in native apps (add-to-app).
- Self-hosted and air-gapped deployment (§27), and several isolated organisations on one installation (`SRV-022`, §26). Self-service multi-tenant operation is parked (§5.5).
- No-code app generation: complete Flutter projects produced by Plux (§22.4).
- The reference host apps *Plux Bank* and *Plux Express* and a public demonstration environment.

### 3.2 Explicit non-goals

| Non-goal | Rationale |
|---|---|
| Downloading or executing native code, Dart code or JavaScript on the device. | Store policies and security. Plux ships declarative data, PXL bytecode and, optionally, WebAssembly run by a sandboxed interpreter with no direct platform access (`SEC-054`). |
| Changing an app's primary purpose after review. | Store policy. Plux documents responsible use and provides policy lints. |
| Hosting end-user data (a backend-as-a-service). | Plux calls customers' own APIs and Functions. It is not a general database for app users. **One exception:** for text channels an app may choose the Plux-hosted user-data store, which holds only what a phone's own storage would hold (`CHN-016`, ADR-0128). |
| Real-time multi-user editing. | Exclusive per-plugin editing locks are used (`SRV-040`). Co-editing is Phase 14, which is parked (§5.5). |
| Lazy, per-plugin download on first navigation. | By design, **all plugins are synced at app start** so that any screen can reach any screen offline (`SYN-001`). |

---

## 4. Document Conventions

### 4.1 Normative language

The key words **MUST**, **MUST NOT**, **REQUIRED**, **SHALL**, **SHOULD**, **SHOULD NOT**, **MAY** and **OPTIONAL** are to be interpreted as described in [RFC 2119](https://www.rfc-editor.org/rfc/rfc2119) and [RFC 8174](https://www.rfc-editor.org/rfc/rfc8174).

### 4.2 Requirement identifiers

Every normative requirement carries a stable identifier `<AREA>-<NNN>`. Identifiers are **immutable**; a withdrawn requirement is marked `WITHDRAWN` and its number is never reused. Numbers are grouped by subsection in blocks of ten so that related requirements can be added without renumbering.

| Area | Meaning | Section |
|---|---|---|
| `SCH` | Document model and schema | §7 |
| `WGT` | Widget catalogue | §8 |
| `CMP` | Compiler | §9 |
| `BND` | Bundle format | §9 |
| `REL` | Releases, deltas, rollouts, kill switch (server side) | §10, §18 |
| `SYN` | Device sync (runtime side) | §10 |
| `SRV` | Plux Server | §11 |
| `RT` | Flutter runtime | §12 |
| `NAV` | Navigation | §13 |
| `HST` | Host integration | §13 |
| `ACT` | Actions | §14 |
| `PXL` | Expression language | §14 |
| `STA` | State | §14 |
| `DAT` | Data sources | §14 |
| `DB` | Local database | §14 |
| `ANI` | Animation | §14 |
| `THM` | Theming and design tokens | §14 |
| `AST` | Assets | §14 |
| `SEC` | Security | §15 |
| `FN` | Plux Functions | §16 |
| `I18N` | Localisation | §17 |
| `A11Y` | Accessibility | §17 |
| `GOV` | Governance, identity, approvals | §18 |
| `ABT` | Experiments and feature flags | §18 |
| `OBS` | Observability | §19 |
| `ANL` | Analytics and telemetry | §19 |
| `DEV` | Dev app and live debugging | §20 |
| `STU` | Plux Studio | §21 |
| `CLI` | Plux CLI | §22 |
| `TST` | Testing toolkit for Plux users | §22 |
| `DX` | Developer experience and documentation | §22 |
| `GEN` | No-code app generation | §22 |
| `AI` | AI generation | §23 |
| `PAY` | Payments | §24 |
| `COL` | Collaboration | §25 |
| `SAAS` | Multi-tenant operation | §26 |
| `DEP` | Deployment and operations | §27 |
| `QA` | Verification of Plux itself | §28 |
| `CI` | CI/CD and supply chain | §29 |
| `NFR` | Non-functional targets | §30 |
| `LIM` | Limits and quotas | §30 |
| `CHN` | Text channels, independent of the channel | §36 |
| `USSD` | The USSD channel | §36 |

### 4.3 Phase and status tags

Each requirement carries a phase tag `P0`–`P16` (§5) indicating when it becomes binding, and a `Status` from this controlled vocabulary:

| Status | Meaning |
|---|---|
| `SPEC` | Specified, not yet implemented |
| `WIP` | Implementation in progress |
| `DONE` | Implemented and verified by an automated test |
| `WITHDRAWN` | No longer applicable; retained for traceability |

**Parked phases.** A phase marked **to be reviewed** (§5.5) is parked. It is not part of the delivery plan and is not counted among the phases. Its requirements keep their identifier, phase tag, text and `Status`, and bind nothing until the maintainer reinstates the phase. Where another requirement, table or appendix names a parked phase or one of its requirements, that part binds nothing until then either. A single requirement can be parked in the same way; §5.5 lists it and its row says so.

> **Maintenance note.** The `Status` column is the single source of truth for implementation progress and is updated in the same pull request that changes the code. No other document restates implementation status.

### 4.4 Priority

`MUST` requirements are release-blocking for their phase. `SHOULD` requirements may be deferred with a recorded justification in the work log. `MAY` requirements are discretionary.

### 4.5 Requirement table format

All requirement tables use the columns `ID | Phase | Priority | Requirement | Status`. A requirement that spans phases is tagged with the phase in which it first becomes binding; later extensions are separate requirements.

---

## 5. Delivery Phases and Milestones

Plux is delivered in the phases of §5.1; parked phases are listed apart (§5.5). Each phase produces an **independently demonstrable, fully tested increment**; no phase leaves the system partially working. Core engine first, Studio last: the runtime, bundle format and security model are the foundations everything else depends on, and they are the hardest to change later.

```mermaid
flowchart LR
    subgraph M1["M1 — Engine"]
      P0[P0 Foundations] --> P1[P1 Schema + compiler] --> P2[P2 Backend core] --> P3[P3 Runtime rendering] --> P4[P4 Routing + host] --> P5[P5 Actions, state, DB, animation]
    end
    subgraph M2["M2 — High-assurance"]
      P6[P6 Security hardening] --> P7[P7 Plux Functions] --> P8[P8 Localisation + a11y] --> P9[P9 Enterprise + operations]
    end
    subgraph M3["M3 — Plux 1.0"]
      P10[P10 Dev app + debugging] --> P11[P11 Studio] --> P17[P17 Full USSD] --> P12[P12 AI generation]
    end
    subgraph M4["M4 — Growth"]
      P16[P16 Super-app + partner mini-apps]
    end
    P5 --> P6
    P9 --> P10
    P12 --> P16
```

### 5.1 Phase definitions

| Phase | Theme | Deliverables | Exit criteria |
|---|---|---|---|
| **P0** | **Foundations** | Monorepo layout (§33) with Go modules joined by `go.work`, a Dart pub workspace and a Bun workspace; Makefile as the single entry point; CI for Go, Dart and Bun (lint, format, test, build, vulnerability and secret scanning, SBOM, Conventional Commits) behind one required gate; requirement traceability, specification lint and coverage gates (`tools/`); reproducible Go builds; REUSE-compliant licensing (ADR-0022); release workflow; this specification; `AGENTS.md`, `CLAUDE.md`, engineering handbook, ADR process, work log; pre-commit hooks; `CODEOWNERS`. | `make check` is green across all toolchains on a clean clone; CI required checks enforced on `main`. |
| **P1** | **Schema and compiler** | JSON Schema for the document model (§7); widget descriptor registry and generated coverage table (§8); FlatBuffers bundle schema and container format (§9); deterministic Go compiler with validation, PXL type-checking and optimisation; diagnostics with codes and JSON paths; generated types for Go, Dart and TypeScript; conformance test vectors. | Golden tests pass; the same input produces byte-identical output across runs and platforms; every Layer 1 widget in scope for P3 has a descriptor. |
| **P2** | **Backend core** | Plux Server (`api` and `worker` roles); ConnectRPC API (§11); PostgreSQL schema and migrations; object storage; organisations, apps, plugins, pages; drafts with snapshots and per-plugin editing locks; publish pipeline (validate → compile → sign → store); immutable plugin versions and app releases; delta generation against every older version; signed manifest endpoint; CLI `login`, `validate`, `publish`, `pull`; Docker Compose stack; baseline logging, metrics and tracing. | A plugin authored as JSON is published via the CLI; the manifest and deltas are fetched and verified by a test client; compose stack starts with one command. |
| **P3** | **Runtime rendering** | `plux_flutter` package on Riverpod; memory-mapped zero-copy bundle reader; FlatBuffers verifier; signature and hash verification; renderer for P3 widget set; theming and assets; **sync of all plugins at app start** with deltas, manual sync API, atomic activation, last-known-good rollback, baseline bundles; error boundaries; minimal example host app. | Example host app renders published pages offline; render and sync benchmarks recorded; corrupted and tampered bundles are rejected in tests. |
| **P4** | **Routing and host integration** | The action-graph engine core with the navigation and host actions (Appendix D); route addressing; plugin → plugin and plugin → native navigation; native → plugin screen by app-wide route name; **mixed screens**: native slots inside plugin pages and `PluxView` inside native screens, with shared exposed state; typed parameters and results; `go_router`/`auto_route` discovery; deep links; guards; one-place registration of native routes, widgets and actions without changes to existing code; `plux native scan`; `plux codegen` typed routes; **`plux create`** generated projects for no-code apps. | The example host app mixes native and plugin content in both directions — across screens and within one screen — with typed routes; a generated project builds and runs unchanged; unknown routes and bad parameters fail safely. |
| **P5** | **Actions, state, data, local DB, animation** | Action catalogue completion on the P4 engine core (Appendix D); PXL VM; Riverpod-based scoped state with fine-grained rebuilds; forms and validators; data sources (REST, GraphQL, WebSocket, SSE) with caching, pagination and offline outbox; local database adapter layer (Drift default, others pluggable); animations (implicit, timelines, transitions, Hero, Lottie, Rive). | A complete multi-page flow (login → dashboard → form → result) built from JSON alone runs on device with API calls, local persistence and animations, meeting §30 performance targets. |
| **P6** | **Security hardening** | Hardware-backed device keys; Play Integrity, Android Key Attestation and App Attest; device registration and assurance levels; **DPoP (RFC 9449)** on every request with nonces and replay protection; sender-constrained tokens; certificate pinning; TUF-style update metadata and key rotation; confidential (encrypted) bundles; RASP; secure widgets; encrypted local storage; security profiles; audit log; threat model; OWASP MASVS L2 + resilience checklist. | Security test suite passes: replayed, forged, mis-bound and expired requests are rejected; tampered and rolled-back bundles are rejected; MASVS checklist complete with evidence. |
| **P7** | **Plux Functions** | Interface-only Rust SDK crate (`plux-fn`); `wasm32-wasip1` build pipeline with `wasm-opt`, run by the `builder` role from uploaded source and vendored crates, artifacts signed with a function-artifact key; `fnrunner` role on `wazero` with resource limits and deny-by-default capabilities, reaching the network only through the `egress` proxy; **on-device execution** through the WAMR WebAssembly interpreter for functions placed on the device; typed schemas derived from the Rust types for binding; versions and aliases; server invocation protected by DPoP, assurance levels and SCA; `plux fn` CLI. | A loan calculator runs on the device offline and on the server with a trusted result; limit, fuzz and isolation tests pass on both; latency targets met. |
| **P8** | **Localisation and accessibility** | ICU MessageFormat and CLDR; English, German, Arabic and Amharic at launch; non-Gregorian calendar support (Ethiopian first); RTL; runtime locale switch; translation workflow and import/export; WCAG 2.2 AA checks at publish; accessibility report. | One plugin runs in all launch locales and RTL; publish-time accessibility checks pass on reference apps. |
| **P9** | **Enterprise and operations** | Teams, roles and custom roles; SSO (OIDC, SAML) and SCIM; generic approval engine with four-eyes and step-up; break-glass; change freezes; environments and promotion; staged rollouts, targeting, scheduling, health-based auto-pause and rollback; kill switch; experiment and feature-flag engine; telemetry ingestion and dashboards; observability stack; Helm chart; HA; backups; air-gapped install; license files. | A self-hosted HA install passes a scripted regulated-industry audit walkthrough: approvals, rollout, kill switch, rollback, audit export and "what did the user see" reconstruction. |
| **P10** | **Dev app and live debugging** | The ten-minute quick start (`HST-034`, `DX-001`); Plux Dev app; QR pairing; live draft push with incremental compile; streaming of logs, action traces (process flow), state, network, function calls, sync and performance; on-device inspect mode; mocks and network simulation; `plux_devtools` for developers' own host apps (debug builds only). | Edit-to-device latency target met; a Studio-less developer can debug a flow using the CLI viewer; devtools proven absent from release builds. |
| **P11** | **Plux Studio** | Studio shell, design system and themes; **Plux Canvas** (WebGL design surface with a Flutter-compatible layout engine and conformance suite); apps grid; plugin graph with bundled arrows; plugin canvas with ghost screens; no-code project generation and shell-update detection; screen editor with panels, full-screen overlays and bottom drawer; multi-device frames; components and templates; release, approval, experiment, function, localisation, design system, data, analytics, device and admin screens. | A complete app is built in Studio alone, previewed on a paired device, approved and released; Studio performance targets met. |
| **P12** | **AI generation** | Provider-agnostic AI adapter with structured JSON output; prompt → page/plugin/flow; screenshot → page; edit selection; actions, translations, mock data and function scaffolds; review-before-apply; evaluation suite; MCP server. | ≥ 95% of the evaluation prompts produce schema-valid, publishable output with a supported free model (`AI-007`). **Plux 1.0 is tagged at the end of P12.** |
| **P16** | **Super-app and partner mini-apps** | Mini-app mode: one host binary runs several Plux apps and web-based mini-apps, each isolated with its own bundles, state, storage, theme and host-approved capabilities, deeply integrated with the host's plugin system. Partner organisations are invited as accounts with a detailed permission model, build and maintain their own (native-widget or web-based) mini-apps, submit them for the host's review, and publish into the super-app only after the host approves. | A partner organisation builds, submits and, after the host's review, publishes a mini-app into a host super-app, isolated from the host's and other mini-apps' state, storage and events. |
| **P17** | **Full USSD** | Text channels as a second way to use an app, with USSD first: a class for every widget and action per channel; execution of the signed releases on the server; USSD screens, sessions and short codes in the new role `ussd`; adapters for Ethio Telecom, Safaricom Ethiopia and Africa's Talking, and a simulator; a PIN verified by the institution, tokens bound to the session, SIM-swap checks and audited exceptions; the user-data store; USSD push and SMS; the USSD tools in Studio and the CLI. | One signed release of the reference bank app runs a transfer as native screens and as a USSD session on the simulator; every adapter passes the contract suite; the operator onboarding guide is published. No operator contract is assumed. |

P17 has the next free number and **runs after P11 and before P12**; the numbers P12 to P16 stay as they are.

### 5.2 Milestones

| Milestone | Phases | Demonstrates |
|---|---|---|
| **M1 — Engine** | P0–P5 | JSON → signed binary → device rendering with navigation, actions, state, data and animations. The core technical claim. |
| **M2 — High-assurance** | P6–P9 | Security, compute, localisation and governance sufficient for a pilot in a regulated industry. |
| **M3 — Plux 1.0** | P10, P11, P17, P12 | The complete developer product: live device debugging, Studio, USSD from the same design, and AI. |
| **M4 — Growth** | P16 | The super-app with partner mini-apps. |

### 5.3 Definition of Done for a phase

| # | Criterion |
|---|---|
| DoD-1 | All `MUST` requirements tagged with the phase have `Status: DONE`. |
| DoD-2 | Coverage thresholds in `QA-001` are met for every component touched. |
| DoD-3 | Integration and end-to-end suites pass in CI against the Docker Compose stack, and from P9 also against a `kind` cluster using the Helm chart. |
| DoD-4 | Performance benchmarks for the phase (§30) have been executed and the results committed to `docs/benchmarks/` with methodology and device profile. |
| DoD-5 | All ADRs raised during the phase are merged and indexed. |
| DoD-6 | Security review for the phase is complete: threat-model delta, and for P6 onwards the relevant MASVS/ASVS checks with evidence. |
| DoD-7 | User-facing documentation for the phase's features is published in the docs site (`DX-002`). |
| DoD-8 | The reference host apps are updated to demonstrate the phase's features. |
| DoD-9 | An operational runbook covers the failure modes introduced in the phase. |

### 5.4 Forward-compatibility rules

The rules below take effect with the first release, 0.0.1. Until then the bundle format, the document schema and the API **MAY** change incompatibly; every incompatible change is called out in its pull request.

> **BND-000** `P3` **MUST** — From the first release, **0.0.1**, made once the flow from Studio to an app works end to end (plan p7 §2.2 C6), the bundle format and manifest format **MUST** evolve additively only: fields may be added, never removed, renumbered, retyped or given new semantics. Deprecated fields keep their slots. A bundle that needs a capability unknown to an older runtime **MUST** declare it in `required_features` (`BND-008`) so that the older runtime refuses it gracefully and keeps its last compatible release.

> **SCH-000** `P1` **MUST** — The document schema **MUST** carry an explicit `schemaVersion`. Every schema change **MUST** come with an automatic, tested forward migration. Documents are never silently reinterpreted.

> **SRV-000** `P2` **MUST** — The public API contract under `proto/plux/v1/` **MUST** be checked with `buf breaking` against the last release from 0.0.1 on; breaking changes require a new API version package (`v2`) and a deprecation period of at least two minor releases.

Rationale: an app installed from the store today must keep working, unmodified, against every future Plux server and every future bundle — or refuse cleanly and keep running its last good release. This is what makes over-the-air UI safe for regulated industries.

### 5.5 Parked phases — to be reviewed

The maintainer parked these phases on 2026-12-23 (ADR-0132): the product has outgrown them as they were planned. The rules for parked phases are in §4.3. They keep their numbers, which are not reused. Reinstating one starts with a review of its scope and requirements, and needs a new ADR.

| Phase | Theme | Deliverables as planned | Exit criteria as planned |
|---|---|---|---|
| **P13** | **Payments** | Payment action and server-side provider interface; adapters for Telebirr, Chapa, M-Pesa and Stripe; SCA transaction signing; webhooks; reconciliation. | Sandbox payments complete end to end for every adapter with SCA; PCI DSS scope stays at SAQ A. |
| **P14** | **Collaboration** | Real-time co-editing (CRDT), presence, comments, mentions, notifications. | Two editors edit one plugin concurrently without data loss; validation remains authoritative on the server. |
| **P15** | **Multi-tenant operation** | Quotas, usage metering interfaces, self-service organisation creation, public template gallery, status endpoint. | A new organisation is created and ships a plugin on a shared installation without operator involvement. |

Tenant isolation and per-tenant keys (`SAAS-001`) moved from P15 to P16, which needs them for partner organisations.

One requirement of a planned phase is parked on its own: `AI-060`, the MCP server (maintainer, 2026-12-24; ADR-0136). P12 is complete without it.

---

## 6. System Architecture

### 6.1 Context diagram

```mermaid
flowchart TB
    dev([Developer / designer / translator / approver]) -->|HTTPS, OIDC session| studio[Plux Studio<br/>Bun BFF + React SPA]
    ci([CI pipeline]) -->|CLI, OIDC workload identity| api
    studio -->|ConnectRPC| api[plux-server: api]
    api --> pg[(PostgreSQL)]
    api --> s3[(S3-compatible storage)]
    api --> kv[(Valkey — replay cache, rate limits)]
    worker[plux-server: worker<br/>compile, sign, delta, thumbnails] --> pg
    worker --> s3
    worker --> kms[(KMS / HSM / Vault)]
    fnr[plux-server: fnrunner<br/>WASM sandbox] -->|mTLS| api
    api -->|mTLS| fnr
    subgraph Phone
      host[Host Flutter app] --> rt[plux_flutter runtime]
    end
    rt -->|DPoP + attestation, TLS 1.3, pinned| api
    rt -->|immutable bundles| cdn[(CDN / object storage)]
    rt -->|customer APIs| capi[Customer backends]
    api -->|verify| google[Google Play Integrity / Key Attestation roots]
    api -->|verify| apple[Apple App Attest roots]
    api --> idp[Customer IdP — OIDC/SAML]
    api --> ai[AI provider — Ollama / Gemini / Groq / OpenAI-compatible]
    api --> otel[OpenTelemetry Collector → Prometheus, Grafana, SIEM]
```

### 6.2 Technology stack

| Concern | Choice | Notes |
|---|---|---|
| Backend language | Go (latest stable) | `log/slog`, generics. |
| API | ConnectRPC + Protocol Buffers, managed with `buf` | One handler serves gRPC, gRPC-Web and Connect JSON over HTTP/1.1 and HTTP/2. Generated clients for Go, TypeScript (Connect-ES) and Dart. |
| Primary database | PostgreSQL (16+) | `pgx`, `sqlc`, versioned migrations, row-level security as defence in depth. |
| Job queue | PostgreSQL-backed (River) | No extra infrastructure for self-hosters. |
| Object storage | S3 API (any S3-compatible store for self-host; SeaweedFS in the Compose stack) | Bundles, deltas, assets, thumbnails, exports. |
| Shared cache | Valkey (Redis-compatible) | DPoP `jti` replay cache, nonces, rate limits. In-memory fallback for single-node. |
| Function runtime | WebAssembly compiled from Rust (`wasm32-wasip1`) and optimised with `wasm-opt`; `wazero` on the server; the WAMR interpreter on the device | One artifact, two placements (ADR-0011). |
| Mobile runtime | Flutter (latest stable), Dart 3, Riverpod 3 | FFI for `mmap` and `zstd`. Impeller renderer. |
| Bundle format | FlatBuffers | Zero-copy reads, forward-compatible evolution. |
| Local database | Drift on SQLite (SQLCipher) by default | Adapter interface for ObjectBox, Hive CE, Sembast and custom stores. |
| Studio | Bun, TypeScript (strict), React, TanStack Router and Query, shadcn/ui on Base UI, Tailwind CSS, Vite, Monaco, CodeMirror 6 | Built with Vite on the Bun runtime; Bun serves the SPA and acts as backend-for-frontend (BFF). |
| Studio canvas | **Plux Canvas**: a TypeScript WebGL2 scene graph with a Flutter-compatible layout engine | A Figma-like design surface; the device is the source of truth, and a layout conformance suite keeps the canvas faithful (ADR-0013). |
| Observability | OpenTelemetry, Prometheus, Grafana, structured JSON logs | Dashboards and alerts shipped in `deploy/`. |
| Packaging | Distroless multi-arch container images, Helm, Docker Compose | Signed with cosign; SBOMs in CycloneDX. |

### 6.3 Plux Server decomposition

The server is a **modular monolith**: one Go module and one binary, `plux-server`, whose modules communicate through in-process interfaces with the same boundaries a microservice split would have. It runs in one or more **roles**:

| Role | Responsibilities | Network exposure |
|---|---|---|
| `api` | All ConnectRPC services, manifest and control endpoints, device registration, token issuance, telemetry ingestion, dev-session relay. | Public (behind ingress). |
| `worker` | Publish pipeline jobs: compile, sign (via KMS), delta generation, asset processing, thumbnails, visual diffs, exports, scheduled rollouts, experiment statistics, retention jobs. | Internal only. |
| `fnrunner` | Executes Plux Functions in WASM sandboxes. Holds no database credentials. Reaches the network only through the `egress` role. | Internal only, mTLS. |
| `builder` | Builds functions from uploaded source and vendored crates with the pinned Rust toolchain and `wasm-opt`: no network, bounded CPU, memory and time. Holds no database credentials and no signing keys; it hands artifact and provenance to `signing/` through the `worker`. | Internal only, mTLS. |
| `ussd` | Text channels: gateway adapters, sessions, execution of the signed releases, routing of short codes (§36). Holds no signing keys and no upstream credentials (L-8). | Gateway ingress of its own; outbound only to operators; internal mTLS. |
| `egress` | Forward proxy (HTTP and `CONNECT`) and the only route out of `fnrunner`: per-function domain allowlist and refusal of private addresses. | Internal only, mTLS; outbound to the internet. |
| `ai` | Runs AI requests for authors: context, calls to models through the `egress` role, validation and repair, proposals (§23). Holds no signing keys. | None: work arrives as jobs. |

```
internal/
  api/          ConnectRPC handlers — thin; translate to domain calls and errors
  auth/         Studio sessions, PATs, CI OIDC federation, RBAC evaluation
  device/       registration, attestation (android/, ios/), assurance levels
  gateway/      secure gateway: upstream registry, assertions, user-token exchange, SCA verification (SEC-030–SEC-032)
  dpop/         DPoP proof validation, nonces, replay cache
  token/        sender-constrained access tokens, token exchange
  document/     drafts, snapshots, JSON Patch, locks, references graph
  schema/       JSON Schema validation, migrations, widget registry
  pxl/          expression parser, type checker, bytecode emitter
  compiler/     pipeline stages, optimiser, FlatBuffers encoder, diagnostics
  bundle/       container format, hashing, verification
  delta/        section diffing, zstd patching, delta cache
  release/      plugin versions, app releases, channels, promotion, manifests
  rollout/      targeting, bucketing, schedules, health gates, kill switch
  experiment/   assignment, exposure, statistics, feature flags
  function/     function registry, build orchestration, versions and aliases, invocation routing
  builder/      Rust build pipeline: vendored sources, pinned toolchain, wasm-opt, no network
  fnrunner/     wazero host, capabilities, limits
  egress/       forward proxy: per-function allowlist, private-address refusals
  approval/     policy engine, approvals, break-glass, freezes
  audit/        hash-chained audit log, SIEM export
  l10n/         translation keys, workflow, import/export
  telemetry/    ingestion, aggregation, dashboards queries
  devsession/   pairing, live relay between Studio, the CLI and devices
  ai/           provider adapters, structured output, repair loop
  payment/      provider interface and adapters (P13)
  textrt/       executor of signed releases for text channels, and the screen model
  textchan/     channel-neutral session engine
  ussd/         the USSD channel: rendering, routing, adapters, identity, push
  userdata/     user-data store of text channels: Plux-hosted and storage delegate
  messaging/    SMS templates, sending, delivery reports
  runtimes/     server runtimes: enrolment, keys, sync
  signing/      KMS/HSM/Vault abstraction, TUF metadata
  tenancy/      organisations, teams, memberships, apps, environments, channels, access grants, trash
  storage/      PostgreSQL repositories, object storage
  cache/        shared expendable cache (rate limits, single-flight, replay) on Valkey or memory
  httpx/        SSRF-safe outbound client and input size guards
  jobs/         job definitions and scheduling
  config/       configuration loading and validation
  observability/ logging, metrics, tracing
  server/       role wiring, health endpoints, lifecycle
  pluxv1/       code generated from proto/plux/v1 (never edited by hand)
  plxerr/       unified error type and registered reasons
```

### 6.4 Runtime decomposition

```
plux_flutter/lib/src/
  core/         Plux facade, config, lifecycle, Riverpod container integration
  functions/    on-device WASM interpreter bridge (FFI), capability host, limits
  sync/         manifest client, planner, downloader, patcher, verifier, activator, storage GC
  bundle/       mmap reader (FFI), FlatBuffers accessors, verifier, section cache
  security/     device keys, attestation clients, DPoP signer, token manager, pinning, RASP hooks
  render/       node → widget factory, prop decoders, error boundaries, layer registries, native slots
  widgets/      Layer 1 builders; layer2/ Layer 2 components
  nav/          route model, navigator integration, go_router adapter, deep links, guards
  actions/      graph executor, built-in actions, custom action registry, tracing
  pxl/          bytecode VM and standard library
  state/        scoped Riverpod providers, persistence, forms
  data/         REST, GraphQL, WebSocket, SSE clients, cache, outbox
  db/           adapter interface, built-in store; drift adapter lives in plux_db_drift
  anim/         timelines, transitions, gesture- and scroll-linked animation
  theme/        design tokens mapped to Material and Cupertino, white-label overlays
  l10n/         ICU formatter, locale resolution, calendar systems
  telemetry/    event buffer, batching, consent, crash capture
  devtools_api/ hooks consumed by plux_devtools (no-op in release)
```

### 6.5 Publish path

```mermaid
sequenceDiagram
    participant U as Studio / CLI
    participant A as api
    participant W as worker
    participant K as KMS
    participant S as Object storage
    U->>A: Publish(plugin draft @ revision R)
    A->>A: Authorize, freeze snapshot R, enqueue job (idempotency key)
    A-->>U: PublishJob (stream progress)
    W->>W: migrate → validate → type-check → optimise → encode (deterministic)
    W->>W: cross-plugin link validation against candidate app release
    W->>K: sign section hashes + bundle hash
    W->>S: store bundle (content-addressed)
    W->>W: deltas from last K versions + top-N installed versions
    W->>S: store deltas
    W->>A: candidate app release ready
    A->>A: approval policy → pending approvals / auto-approved
    A-->>U: result: version, release candidate, diagnostics
```

### 6.6 Device request path

```mermaid
sequenceDiagram
    participant R as Runtime
    participant HW as Secure hardware
    participant A as api
    participant V as Valkey
    R->>HW: sign DPoP proof (htm, htu, iat, jti, ath, nonce)
    R->>A: request + Authorization: DPoP <token> + DPoP: <proof>
    A->>A: verify token (sig, exp, aud, cnf.jkt)
    A->>A: verify proof (sig, jwk thumbprint == cnf.jkt, htm/htu, iat window, ath, nonce)
    A->>V: SETNX jti (TTL = window)
    V-->>A: new
    A->>A: policy: assurance level ≥ required?
    A-->>R: response (+ DPoP-Nonce when rotated)
```

### 6.7 Layering rules

| # | Rule |
|---|---|
| L-1 | ConnectRPC handlers contain no business logic; they authenticate, authorise, translate and delegate. |
| L-2 | Domain modules depend on interfaces, never on transport or on another module's storage. |
| L-3 | Only `signing/` touches private keys, and only through the KMS abstraction. The `ai` role receives its envelope-encryption half only, never a signer. |
| L-4 | `fnrunner`, `builder` and `egress` never receive database credentials or signing capabilities. |
| L-5 | The compiler is a pure library with no I/O except through injected interfaces, so it runs identically in the server, the CLI and tests. |
| L-6 | In the runtime, nothing on the UI isolate performs network I/O, decompression, patching or hashing of more than 64 KiB. |
| L-7 | Studio never talks to the database or object storage directly; all access goes through the API with the user's permissions. |
| L-8 | The `ussd` role holds no signing capability and no upstream credential: it signs only through `signing/`, calls customer APIs only through the `gateway` role, fetches releases from `api` as a device does, and uses a database role granted only its own tables, audit inserts and configuration reads. |

---

## 7. Plux Document Model

The document model is the contract between every author (Studio, CLI, AI, Git) and every consumer (compiler, Studio panels, validators, AI grounding). It is JSON, strictly validated, and versioned.

### 7.1 Hierarchy

| Level | Contains | Owns |
|---|---|---|
| **Organization** | Apps, teams, members | Keys, policies, limits |
| **App** | Plugins | Theme, locales, environments, data sources, native catalogue, approved capabilities, security and sync policy, app state, shared collections, shared components, feature flags |
| **Plugin** | Pages | Plugin state, local collections, capabilities, fallback page, flows, function references |
| **Page** | Nodes | Route name, parameters, page state, data sources, lifecycle events, route options |
| **Node** | Child nodes or slots | Widget type, props, bindings, events |

### 7.2 General structure

| ID | Phase | Priority | Requirement | Status |
|---|---|---|---|---|
| `SCH-001` | P1 | MUST | The document model **MUST** be defined in JSON Schema 2020-12 under `schema/json/` and **MUST** be the single source of truth for document structure. Types for Go, Dart and TypeScript **MUST** be generated from it and committed. | DONE |
| `SCH-002` | P1 | MUST | Every entity (app, plugin, page, node, component, template, action graph, state entry, data source, collection, translation key, function reference) **MUST** have an immutable identifier (UUIDv7) and, where addressable by humans, a `key` (lower-kebab slug, unique within its parent). All cross-references **MUST** use identifiers, so renaming a key never breaks a reference. | DONE |
| `SCH-003` | P1 | MUST | Documents **MUST** be canonicalised with the JSON Canonicalization Scheme (RFC 8785) before hashing, diffing and storage, so that equal content has equal hashes. | DONE |
| `SCH-004` | P1 | MUST | Authoring validation **MUST** reject unknown properties, except properties prefixed with `x-`, which are preserved but ignored by the compiler. | DONE |
| `SCH-005` | P1 | MUST | Documents **MUST** respect size limits: at most 5,000 nodes per page (warning above 1,000), tree depth at most 64, at most 500 pages per plugin, at most 200 plugins per app, string props at most 64 KiB. These defaults are part of the limits framework of §30.4 and are configurable per installation, organisation, app and plugin. | DONE |
| `SCH-006` | P1 | MUST | The storage and Git export format **MUST** be one JSON file per page, component and action graph, plus one manifest file per plugin and app, so that diffs are reviewable line by line (`GOV-011`). | DONE |

### 7.3 Value types

| ID | Phase | Priority | Requirement | Status |
|---|---|---|---|---|
| `SCH-010` | P1 | MUST | The type system **MUST** include `string`, `int` (64-bit), `double`, `bool`, `decimal` (arbitrary precision, serialised as a string), `money` (`decimal` + ISO 4217 currency), `date`, `dateTime` (ISO 8601 with offset), `duration`, `color`, `enum`, `list<T>`, `map<string,T>`, named object types, `asset`, `route` and nullable variants of each. | DONE |
| `SCH-011` | P1 | MUST | A prop value **MUST** be exactly one of: a literal of the prop's type; a PXL binding (`{"$expr": "…"}`); a design token reference (`{"$token": "color.primary"}`); a translation reference (`{"$t": "<key-id>", "args": {…}}`); an asset reference (`{"$asset": "<asset-id>"}`). | DONE |
| `SCH-012` | P1 | MUST | Fields and state entries **MAY** be tagged `sensitive: true`. Sensitive values **MUST** be excluded from logs, traces, analytics, crash reports and session replay, and persisted only in encrypted storage (`SEC-092`). | DONE |

### 7.4 App, plugin and page documents

| ID | Phase | Priority | Requirement | Status |
|---|---|---|---|---|
| `SCH-020` | P1 | MUST | An **app** document **MUST** declare: key, name, description, icon (uploaded image or generated monogram), default and supported locales, theme reference, entry route, environments with variables, data source definitions, native route catalogue reference, security profile (§15.12), sync policy (§10.4), minimum runtime version and feature flags. | DONE |
| `SCH-021` | P1 | MUST | A **plugin** document **MUST** declare: key, name, description, icon, owning team, entry page, pages, plugin-scoped state, local DB collections, requested capabilities (network domains, functions, device APIs, native routes), tags and an optional fallback page shown when the plugin is disabled by kill switch. | DONE |
| `SCH-022` | P1 | MUST | A **page** document **MUST** declare: key, route name (`SCH-025`), kind (`screen`, `dialog`, `bottomSheet`, `fullscreenDialog`), title (translatable), typed parameters with required/optional and defaults, page state, data sources, lifecycle events (`onInit`, `onEnter`, `onResume`, `onLeave`, `onDispose`), route options (transition, guards) and security flags (`secure` to block screenshots, `requiresAssurance`). | DONE |
| `SCH-023` | P1 | MUST | A **node** **MUST** consist of: `id`, `type` (a registered widget type), `props`, `events` (event name → action graph reference or inline graph), `children` or named `slots` as the widget descriptor allows, optional `visible` (PXL boolean), optional `semantics`, optional `testId`, and optional responsive overrides per breakpoint (`WGT-010`). | DONE |
| `SCH-025` | P1 | MUST | Every page **MUST** have a **route name** that is unique across the whole app (default derived from its key, editable, e.g. `loan-calculator`). Native code, deep links and generated APIs address screens by route name only, never by plugin, so a screen can move between plugins without breaking any caller. | DONE |
| `SCH-024` | P1 | MUST | Page and plugin documents **MUST** declare a design-time mock for each data source and parameter so that Studio and tests can render pages without a live backend (`DAT-080`). | DONE |

### 7.5 Components, templates and the native catalogue

| ID | Phase | Priority | Requirement | Status |
|---|---|---|---|---|
| `SCH-030` | P1 | MUST | A **component** **MUST** declare typed props with defaults, named slots, emitted events, internal state and a version. Instances **MUST** reference a component by ID and version and **MAY** override props and fill slots. Components **MUST** be compiled once per bundle and instantiated by reference (`CMP-021`). | DONE |
| `SCH-031` | P1 | MUST | A **template** **MUST** store a snapshot subtree with name, description, category, tags, thumbnail, exposed parameters, visibility (`private`, `organization`, `public`) and a dependency list (tokens, assets, components). Inserting a template **MUST** copy it with fresh IDs. | DONE |
| `SCH-032` | P1 | MUST | The **native catalogue** **MUST** declare each host-app native route (key, description, typed parameters and result), each native slot widget and each custom action with its descriptor (`WGT-030`, `ACT-060`). It is produced without changing existing host code — by router discovery and static analysis (`HST-031`) — uploaded by the CLI (`CLI-006`) and versioned per host app build. | DONE |

### 7.6 Validation and the reference graph

| ID | Phase | Priority | Requirement | Status |
|---|---|---|---|---|
| `SCH-040` | P1 | MUST | Validation **MUST** run in three tiers — **structural** (JSON Schema), **semantic** (references resolve, types match, PXL type-checks, route parameters are satisfied at every navigate action, keys are unique, no redirect loops on `onEnter`) and **policy** (accessibility, performance budgets, security lints, store-policy lints) — and produce diagnostics with code, severity (`error`, `warning`, `info`), JSON path, message and, where possible, a machine-applicable fix. | DONE |
| `SCH-041` | P1 | MUST | The server and compiler **MUST** derive a **reference graph** from documents: page → page, page → other plugin's page, page → native route, and uses of components, state keys, translation keys, data sources, collections and functions. The graph powers Studio arrows (§21.6), "where used" and deletion protection (`STU-070`). | DONE |
| `SCH-042` | P1 | MUST | Validation of a single edited page **MUST** complete in ≤ 50 ms p95 (incremental), so Studio can show problems as the user types. | DONE |
| `SCH-043` | P1 | MUST | Schema migrations **MUST** be forward-only, deterministic and covered by golden tests from every released `schemaVersion` to the current one. | DONE |

---

## 8. Widget Catalogue — the Layered Model

Plux does **not** mirror all ~400 public Flutter widgets one-to-one. Many are framework plumbing, many properties are live Dart objects (callbacks, controllers, builders, focus nodes) that cannot be expressed as data, and Flutter's API changes every release while the bundle format must stay compatible for years (`BND-000`). Instead Plux uses three layers (ADR-0010):

| Layer | What | Size | Rule |
|---|---|---|---|
| **Layer 1 — Core primitives** | Curated Flutter widgets mirrored with the same name and semantics, plus a few structural primitives (`If`, `ForEach`, `Responsive`, `Slot`, `DataScope`, `FormScope`). | ~95 | Every property expressible as data is supported; callbacks become events, controllers become state bindings, builders become item templates. |
| **Layer 2 — Plux components** | Higher-level components built only from Layer 1 plus runtime services: secure inputs, money, KYC capture, OTP, tracking timelines, carousels, skeletons, charts… | ~50 | Opinionated, accessible, themeable; where financial and delivery teams get ready-made value. |
| **Layer 3 — Native slots** | Widgets from the host app's own Dart code, placed inside plugin pages and rendered natively, with typed props. | Unbounded | The escape hatch that makes mirroring everything unnecessary — and the way native and plugin content share one screen. |

The full catalogue with phases is in Appendix C.

### 8.1 Registry and descriptors

| ID | Phase | Priority | Requirement | Status |
|---|---|---|---|---|
| `WGT-001` | P1 | MUST | Every widget type **MUST** be defined by a **descriptor** under `schema/widgets/`: type name, layer, Flutter counterpart, props (type, default, constraints, since-version, deprecation), events, slots/children rules, platform support, minimum runtime version, accessibility requirements, performance cost hint and Studio metadata (category, icon, documentation). | DONE |
| `WGT-002` | P1 | MUST | Descriptors **MUST** be the single source for compiler validation, runtime prop decoding (generated Dart decoders), Studio property panels and AI grounding. No component may hand-maintain a parallel list. | DONE |
| `WGT-003` | P1 | MUST | A generated **coverage table** **MUST** compare each Layer 1 descriptor with the constructor parameters of its Flutter counterpart in the pinned Flutter SDK, and every excluded parameter **MUST** carry a recorded reason (`callback→event`, `controller→state`, `builder→template`, `non-serialisable`, `deprecated`, `deferred`). CI **MUST** fail when a Flutter upgrade adds a parameter that is neither supported nor excluded. | DONE |
| `WGT-004` | P1 | MUST | Widget schema changes **MUST** be additive. A new prop declares the minimum runtime version that understands it; the compiler **MUST** reject a publish that uses a prop or widget newer than the app's configured minimum runtime version, or it **MUST** raise the release's `required_features` accordingly with an explicit warning listing the affected install base (`REL-080`). | DONE |
| `WGT-005` | P1 | MUST | The pinned Flutter version **MUST** be the latest stable at each phase tag and **SHOULD** be upgraded at least quarterly. | WIP |

### 8.2 Behaviour rules

| ID | Phase | Priority | Requirement | Status |
|---|---|---|---|---|
| `WGT-010` | P1 | MUST | Nodes **MUST** support responsive prop overrides for window size classes `compact` (< 600 dp), `medium` (600–839 dp) and `expanded` (≥ 840 dp), aligned with Material 3. | DONE |
| `WGT-011` | P3 | MUST | Widgets that Flutter pairs with a Cupertino counterpart through an `.adaptive` constructor **MUST** support an `adaptive` prop that, when `true`, renders the platform-appropriate variant (ADR-0031). | DONE |
| `WGT-012` | P3 | MUST | Scrollable collections (`ListView`, `GridView`, sliver lists and grids, `PageView`) **MUST** be driven by an item template bound to a list value or a data source, built lazily, with declared empty, loading and error states and optional pagination. | DONE |
| `WGT-013` | P3 | MUST | Every interactive widget **MUST** accept a `testId` and semantics properties; the compiler derives a semantics label from visible text when none is set and emits a diagnostic when neither exists (`A11Y-002`). | DONE |
| `WGT-014` | P3 | MUST | An unknown or unregistered widget type at runtime **MUST** render a neutral placeholder inside an error boundary, report `PLX-4003` and never throw into the host app. | DONE |

### 8.3 Layer 2 and Layer 3

| ID | Phase | Priority | Requirement | Status |
|---|---|---|---|---|
| `WGT-020` | P3 | MUST | Layer 2 components **MUST** be implemented in Dart inside the Plux packages using only Layer 1 widgets, the theme, and runtime services, and **MUST** each have a descriptor, widget tests, golden tests in light/dark/RTL/200% text, and a screen-reader test script. | DONE |
| `WGT-021` | P3 | SHOULD | Heavy Layer 2 components with third-party dependencies (charts, maps, Lottie, Rive, video, camera, QR scanning) **SHOULD** live in optional packages so that apps pay only for what they use (`RT-060`). | DONE |
| `WGT-030` | P4 | MUST | Host apps **MUST** be able to expose existing widgets as **native slots** (Layer 3) without modifying them: the widget class names are listed in `plux.yaml`, `plux native scan` derives their prop descriptors from constructor parameters using the Dart analyzer, and the builders are registered in one place at startup. Studio **MUST** show native slots in its catalogue with their props. | DONE |
| `WGT-031` | P11 | MUST | On the Studio canvas a native slot **MUST** render as a labelled placeholder at its declared or constrained size, and **SHOULD** show a screenshot of the real widget captured from a paired device (`DEV-033`). | DONE |
| `WGT-033` | P4 | MUST | A native slot **MUST** receive its props from plugin bindings (reactively, like any node), **MUST** be able to emit typed events into the page's action graphs, and **MUST** participate in layout like any other child (constraints in, size out). A failure inside a native slot is contained by the page's error boundary (`RT-020`). | DONE |
| `WGT-032` | P4 | MUST | Publishing a plugin that uses a custom widget or custom action **MUST** be validated against the native catalogues of the host app builds targeted by the release; builds lacking the widget receive the last compatible release (`REL-080`). | DONE |

---

## 9. Compiler and Bundle Format

### 9.1 Compiler

| ID | Phase | Priority | Requirement | Status |
|---|---|---|---|---|
| `CMP-001` | P1 | MUST | The compiler **MUST** be a Go library used unchanged by the server `worker`, the CLI, and tests (layering rule L-5). | DONE |
| `CMP-002` | P1 | MUST | Compilation **MUST** be deterministic: the same canonical input and compiler version **MUST** produce byte-identical output on every platform. No timestamps, map-iteration order or environment data may influence output. | DONE |
| `CMP-003` | P1 | MUST | The pipeline **MUST** run these stages in order: parse → migrate → structural validation → reference resolution → PXL type-checking → semantic validation → policy validation → optimisation → lowering of action graphs → encoding → asset processing → hashing. Each stage **MUST** be independently testable. | DONE |
| `CMP-004` | P1 | MUST | The compiler **MUST** emit diagnostics as structured data (`code`, `severity`, `path`, `range`, `message`, `fix`), human-readable output for the CLI, and **MUST** map PXL errors to the exact character range inside the expression. | DONE |
| `CMP-005` | P1 | MUST | The compiler version, schema version and required runtime features **MUST** be recorded in every bundle header. | DONE |

### 9.2 Optimisation

| ID | Phase | Priority | Requirement | Status |
|---|---|---|---|---|
| `CMP-020` | P1 | MUST | The compiler **MUST** intern strings into per-section string tables, deduplicate identical style objects, and omit props equal to their descriptor default. | DONE |
| `CMP-021` | P1 | MUST | Components **MUST** be compiled once per bundle and instantiated by reference, not inlined per use. | DONE |
| `CMP-022` | P1 | MUST | The compiler **MUST** fold constant PXL expressions, eliminate subtrees whose `visible` is constant `false`, and flatten redundant single-child wrappers where semantics are provably unchanged (e.g. nested `Padding` with additive insets). | DONE |
| `CMP-023` | P1 | MUST | For each PXL expression the compiler **MUST** record the exact state paths it reads, so that the runtime subscribes only to those paths (`STA-010`). | DONE |
| `CMP-024` | P1 | SHOULD | The compiler **SHOULD** insert repaint-boundary hints at page roots, list items and animated subtrees, and precompute static layout hints (fixed sizes, intrinsic-free paths). | DONE |

### 9.3 Assets and budgets

| ID | Phase | Priority | Requirement | Status |
|---|---|---|---|---|
| `CMP-030` | P2 | MUST | Raster images **MUST** be transcoded to WebP (and, for a lossy source such as a photograph, AVIF where the runtime supports it; a lossless source gets lossless WebP only) at 1×, 2× and 3× densities, stripped of metadata, and content-addressed. | DONE |
| `CMP-031` | P2 | MUST | SVGs **MUST** be compiled to Flutter's `vector_graphics` binary format at publish time; raw SVG parsing on the device is not permitted. | DONE |
| `CMP-032` | P2 | SHOULD | Icon fonts **SHOULD** be subset to the glyphs used; text fonts **MAY** be subset by Unicode script ranges declared for the app's locales, never below full coverage of those scripts (Ethiopic, Latin, Arabic…). | DONE |
| `CMP-033` | P2 | MUST | Lottie animations **MUST** be packaged as dotLottie; Rive files are stored as-is. | DONE |
| `CMP-040` | P1 | MUST | The compiler **MUST** compute per-page budgets — node count, depth, estimated build cost (from descriptor cost hints), image bytes, animation count — and **MUST** fail publication when a configured hard budget is exceeded. Defaults are in §30.3; limits are governed by §30.4. | DONE |
| `CMP-041` | P1 | MUST | Development bundles **MUST** include a source map from compiled node and action indices to document JSON paths, used for errors and inspect mode (`DEV-030`). Release bundles **MUST NOT** include source maps; the server retains them for crash symbolication (`ANL-040`). | DONE |

### 9.4 Speed

| ID | Phase | Priority | Requirement | Status |
|---|---|---|---|---|
| `CMP-050` | P1 | MUST | Compiling a 50-page plugin without asset processing **MUST** complete in ≤ 1 s on the CI reference runner. | DONE |
| `CMP-051` | P10 | MUST | Incremental compilation **MUST** recompile only changed pages and their dependants, enabling edit-to-device latency within `DEV-010`. | DONE |
| `CMP-052` | P1 | MUST | The compiler **MUST** be fuzzed continuously (`QA-004`) and **MUST NOT** panic on any input. | DONE |

### 9.5 Bundle format

A **plugin bundle** (`.pxb`) is a small container of independently addressable sections. Each section is an independent FlatBuffers buffer, so changing one page changes one section, and deltas are computed per section (ADR-0002, ADR-0003). The exact FlatBuffers schema lives in `schema/fbs/` and is decided in ADR-0002; this specification fixes the **design principles** (`BND-011`–`BND-018`) rather than an early sketch of the IDL. Appendix B describes the container.

| ID | Phase | Priority | Requirement | Status |
|---|---|---|---|---|
| `BND-001` | P1 | MUST | Bundle schemas **MUST** be defined in FlatBuffers IDL under `schema/fbs/` with a pinned `flatc` version; generated Go and Dart code **MUST** be committed and verified in CI. | DONE |
| `BND-002` | P1 | MUST | The distributable units **MUST** be: one **plugin bundle** per plugin version; one **app bundle** per app release (theme, translations, shared components, shared collections, flags, native catalogue reference); and one **manifest** per channel release (`REL-030`). | DONE |
| `BND-003` | P1 | MUST | The container **MUST** consist of a fixed header (magic `PLUX`, container version, bundle kind, flags), a section directory (section ID, kind, offset, length, SHA-256) and 8-byte-aligned section payloads, so sections can be memory-mapped and read without copying. | DONE |
| `BND-004` | P1 | MUST | Section kinds **MUST** include at least: `meta`, `page` (one per page), `component` (one per component), `actions`, `pxl` (bytecode), `styles`, `strings`, `l10n` (one per locale), `assets-index` and `schemas` (state, data-source and local-collection schemas; Appendix B.2). | DONE |
| `BND-005` | P1 | MUST | Hashes **MUST** be SHA-256. The bundle hash is the hash of the header plus the section directory, which in turn commits to every section hash. | DONE |
| `BND-006` | P3 | MUST | The runtime **MUST** run the FlatBuffers verifier on each section before first use, even after signature verification, and **MUST** reject sections that fail. | DONE |
| `BND-007` | P1 | MUST | Bundles **MUST** be compressed with zstd for transport only; at rest on the device they are stored uncompressed (or encrypted, `SEC-053`) to allow memory mapping. | DONE |
| `BND-008` | P1 | MUST | The header **MUST** list `required_features` (e.g. `pxl.v2`, `widget.SecurePinPad.v3`). A runtime that does not support every listed feature **MUST** refuse the bundle, report `PLX-3010`, and keep its last compatible release. | DONE |
| `BND-009` | P1 | MUST | Bundles **MUST NOT** contain native code, Dart code, JavaScript or any format executable outside the Plux PXL VM and action interpreter (`SEC-054`). | DONE |
| `BND-010` | P1 | MUST | Bundle sizes **MUST** be governed by the limits framework (§30.4), with defaults of 20 MiB per plugin bundle, 1 MiB per page section and 100 MiB per app release. | DONE |

### 9.6 Bundle design principles

| ID | Phase | Priority | Requirement | Status |
|---|---|---|---|---|
| `BND-011` | P1 | MUST | Widget types, props, actions and enum values **MUST** be encoded by **permanent numeric IDs** assigned by the registry; an ID is never reused or reassigned, so registry order can change without breaking installed runtimes. | DONE |
| `BND-012` | P1 | MUST | Each section kind **MUST** have its own root type and FlatBuffers file identifier, so each section is independently verifiable and readable. | DONE |
| `BND-013` | P1 | MUST | All indices and counts inside sections **MUST** be 32-bit; the format **MUST NOT** impose smaller structural caps than the limits in §30.4. | DONE |
| `BND-014` | P1 | MUST | Sections **MUST** reference each other only by stable IDs (never by offsets into another section), so any section can be replaced by a delta independently. | DONE |
| `BND-015` | P1 | MUST | Node trees **MUST** be stored as flat arrays with index references and props as typed values keyed by prop ID, matching the value types of `SCH-010`, so the runtime reads them zero-copy. | DONE |
| `BND-016` | P1 | MUST | Variants — experiment variants, platform variants, responsive overrides and locale overrides — **MUST** be encoded as override layers over a base node, not as duplicated subtrees. | DONE |
| `BND-017` | P1 | MUST | The format **MUST** encode component definitions and instances with overrides and slot fills, animation timelines, action graphs (including parallel and bounded iteration), state and data-source schemas, local collection schemas and device-placed function modules. | DONE |
| `BND-018` | P1 | MUST | Runtimes **MUST** ignore unknown props, sections and fields unless they are listed in `required_features` (`BND-008`), so new optional capabilities never break older runtimes. | DONE |

---

## 10. Releases, Versioning, Deltas and Device Sync

### 10.1 Release model

Publishing freezes a plugin draft into an immutable **plugin version**. Because any plugin page may navigate to any other plugin's page, devices never activate plugin versions individually: they activate an **app release** — a validated, consistent set of plugin versions plus the app bundle. Rollouts, rollbacks, approvals and audit all operate on app releases.

```mermaid
flowchart LR
    D1[Loans draft] -->|publish| V1[Loans v14]
    D2[Cards draft] -->|publish| V2[Cards v9]
    V1 --> R[App release #231<br/>Loans v14, Cards v9, Home v31, … + app bundle]
    V2 --> R
    R -->|promote| DEV[development] --> STG[staging] --> PRD[production / channel]
```

| ID | Phase | Priority | Requirement | Status |
|---|---|---|---|---|
| `REL-001` | P2 | MUST | Plugin versions **MUST** be immutable and numbered with a monotonically increasing integer per plugin; an optional human label (e.g. `2.3.0`) and release notes **MAY** be attached. | DONE |
| `REL-002` | P2 | MUST | An **app release** **MUST** be an immutable set of exactly one version per active plugin plus one app bundle, numbered with a monotonically increasing release sequence per app. | DONE |
| `REL-003` | P2 | MUST | Creating an app release **MUST** validate all cross-plugin links, native route references (against targeted host catalogues), shared state and collection schemas, and function references across the whole set. A release with an unresolved reference **MUST NOT** be created. | DONE |
| `REL-004` | P2 | MUST | Releases **MUST** be built once and **promoted** unchanged between environments (development → staging → production); promotion never recompiles. | DONE |
| `REL-005` | P2 | MUST | Each environment **MUST** support multiple channels (default `production`, plus e.g. `beta`, `internal`); a device follows one channel, selected by host configuration or targeting (`REL-050`). | DONE |
| `REL-006` | P2 | MUST | Rolling back **MUST** be implemented as a new release sequence whose content equals an earlier release, so that device anti-rollback protection (`SEC-055`) is never weakened. Rollback **MUST** take effect with the next manifest check (≤ 60 s for online devices with the control channel, `SYN-060`). | DONE |
| `REL-007` | P2 | MUST | The server **MUST** retain every plugin version and app release referenced by any release in the retention window (default: forever for production, 90 days for development) so any device can delta-update from anything it may have installed. | DONE |

### 10.2 Deltas

| ID | Phase | Priority | Requirement | Status |
|---|---|---|---|---|
| `REL-020` | P2 | MUST | The server **MUST** be able to serve a delta from **every** older version of a bundle to its newest version. | DONE |
| `REL-021` | P2 | MUST | Deltas **MUST** be computed per section: unchanged sections (equal hash) are referenced, new sections are shipped whole, changed sections are shipped as zstd `--patch-from` binary patches against the old section (ADR-0003). | DONE |
| `REL-022` | P2 | MUST | Deltas from the last *K* versions (default 10) and from the *N* versions with most active installs (default 5) **MUST** be precomputed at publish time; all others **MUST** be computed on first request, deduplicated across concurrent requests (single-flight), and cached. | DONE |
| `REL-023` | P2 | MUST | If a delta is larger than 60% of the full compressed bundle, the server **MUST** instruct the device to download the full bundle instead. | DONE |
| `REL-024` | P2 | MUST | Delta artifacts **MUST** be content-addressed, immutable and cacheable indefinitely by CDNs (`Cache-Control: public, max-age=31536000, immutable`), and **MUST** support HTTP range requests. | DONE |
| `REL-025` | P2 | MUST | A property-based test **MUST** prove `apply(delta(a, b), a) == b` byte-for-byte for generated bundle pairs (`QA-002`). | DONE |

### 10.3 Manifest

| ID | Phase | Priority | Requirement | Status |
|---|---|---|---|---|
| `REL-030` | P2 | MUST | The manifest **MUST** contain: app ID, environment, channel, release sequence, issue time, expiry, app bundle descriptor, and for each plugin its key, version, bundle hash, size, required features, minimum runtime version and download locations; plus control flags (kill switches, mandatory update) and the rollout and experiment metadata the device needs. | DONE |
| `REL-031` | P2 | MUST | The manifest **MUST** be signed (§15.5) and **MUST** be served with an ETag so an unchanged manifest costs one conditional request and a `304` (≤ 1 KiB on the wire). | DONE |
| `REL-032` | P2 | MUST | The manifest request **MUST** carry the device's installed release sequence and bundle hashes so the server can return a **sync plan** with the exact deltas to fetch. | DONE |
| `REL-033` | P2 | MUST | Manifest responses **MUST** be tailored per device only through rollout, targeting and experiment rules evaluated server-side; the same inputs **MUST** always yield the same manifest. | DONE |

### 10.4 Device sync

The sync model is deliberately simple: **at app start the runtime brings every plugin up to date**, using deltas; the user or host can trigger the same sync manually at any time; everything is cached so any screen can reach any other screen, even offline.

```mermaid
sequenceDiagram
    participant H as Host app
    participant R as Runtime (background isolate)
    participant A as api
    participant C as CDN / storage
    H->>R: Plux.initialize()
    R->>R: map active release (cache or embedded baseline)
    R-->>H: ready (cached release usable)
    R->>A: GET manifest (If-None-Match, installed hashes) [DPoP]
    A-->>R: 304 — or signed manifest + sync plan
    par for each plugin needing change
      R->>C: GET delta or full bundle (range-resumable)
    end
    R->>R: patch → verify hashes → verify signature chain → verifier
    R->>R: stage new release atomically
    R-->>H: SyncEvent.ready(release #N)
    R->>R: activate per policy (immediate / safe point / next launch)
```

| ID | Phase | Priority | Requirement | Status |
|---|---|---|---|---|
| `SYN-001` | P3 | MUST | On every app start the runtime **MUST** sync **all** plugins of the app: fetch the manifest, download deltas (or full bundles) for every changed or new plugin and the app bundle, verify them, and stage them as one release. Plugins are never fetched lazily on navigation. | DONE |
| `SYN-002` | P3 | MUST | The runtime **MUST** expose `Plux.sync()` for manual sync (returning a progress stream and a result) and **SHOULD** ship an optional ready-made widget (`PluxSyncTile`) that host apps can place in a settings screen or bind to pull-to-refresh. | DONE |
| `SYN-003` | P3 | MUST | Startup behaviour **MUST** be configurable: `useCacheThenSync` (default — render the cached release immediately, sync in background) or `blockUntilSynced(timeout)` (wait up to the timeout, then continue with cache). With no cache and no baseline, the runtime **MUST** block until synced or failed and let the host show its own loading and error UI. | DONE |
| `SYN-004` | P3 | MUST | Activation of a newly staged release **MUST** follow the app's policy: `immediate` (only when no Plux page is on screen), `atSafePoint` (next time the navigation stack has no Plux page or the user returns to the app root), `nextLaunch`, or `forced` (for mandatory updates, `REL-070`). The runtime **MUST NOT** swap a release under a visible page. | DONE |
| `SYN-005` | P3 | MUST | Staging and activation **MUST** be atomic and crash-safe (write to a staging directory, fsync, atomic rename of a pointer file). A crash or power loss at any point **MUST** leave either the old or the new release fully active, never a mixture. | DONE |
| `SYN-006` | P3 | MUST | The runtime **MUST** keep the previous release as **last known good**. If a newly activated release causes ≥ 3 fatal runtime errors or crashes attributable to Plux within its first 2 launches, the runtime **MUST** revert to last known good, pin it until the release sequence changes, and report `PLX-3020`. | DONE |
| `SYN-007` | P3 | MUST | Host apps **MUST** be able to embed a **baseline release** at build time (`plux pull`, `CLI-004`), so the first launch works offline and the first sync is a delta from the baseline. | DONE |
| `SYN-008` | P3 | MUST | All bundles of the active release **MUST** be available locally so that navigation from any plugin page to any plugin page works fully offline. | DONE |
| `SYN-010` | P3 | MUST | Downloads **MUST** run on a background isolate over HTTP/2 with configurable parallelism (default 4), resume with HTTP range requests, retry with exponential backoff and jitter, and honour server `Retry-After`. | WIP |
| `SYN-011` | P3 | MUST | After patching, every section and bundle hash **MUST** match the manifest; on mismatch the runtime **MUST** discard the result and download the full bundle once before failing the sync. | DONE |
| `SYN-012` | P3 | MUST | The runtime **MUST** garbage-collect releases other than active, staged and last known good, enforce the device disk quota of the limits framework (§30.4), and handle low-storage conditions without corrupting the active release. | DONE |
| `SYN-013` | P3 | MUST | The runtime **MUST** publish typed sync events (`checking`, `upToDate`, `downloading(progress)`, `staged`, `activated`, `failed(error)`, `rolledBack`) on `Plux.syncEvents`. | DONE |
| `SYN-014` | P10 | SHOULD | The runtime **SHOULD** offer opt-in background sync (Android WorkManager, iOS BGTaskScheduler) so updates are staged before the next app start. Deferred from P3 to P10 with the other host tooling (P3 closing decisions; P10 plan D-9); the background task verifies and stages a release and never activates it (ADR-0092). | WIP |
| `SYN-015` | P3 | MUST | Sync **MUST** emit telemetry: duration, bytes transferred, delta ratio, number of plugins updated, failures by reason (`ANL-001`). | DONE |
| `SYN-016` | P11 | MUST | A channel nothing has been published to **MUST** be answered as such (`GetManifestResponse.no_release`), not as a missing resource, while a missing app, environment or channel stays an error; the runtime **MUST** report it as `upToDate` when it holds no release, and a runtime that holds one **MUST** keep it and fail the sync with `PLX-3003`, since the answer is not signed (ADR-0115). | DONE |
| `SYN-060` | P9 | MUST | The runtime **MUST** check a lightweight signed **control document** (kill switches, forced rollback, mandatory update) on app resume and at most every 5 minutes while in foreground, and **SHOULD** accept silent push notifications (FCM/APNs) that trigger an immediate check. Target propagation for online devices: ≤ 60 s p95. | DONE |

### 10.5 Compatibility gating

| ID | Phase | Priority | Requirement | Status |
|---|---|---|---|---|
| `REL-080` | P2 | MUST | For each release the server **MUST** compute which installed runtime versions and host app builds (from telemetry and registrations) can use it. Devices that cannot **MUST** receive the newest release compatible with them, and the publisher **MUST** see how many devices are affected before approving. | DONE |
| `REL-081` | P2 | MUST | Releases **MUST** carry an auto-generated changelog (pages added, removed and changed; actions and data sources changed; functions changed; translations changed) plus human notes. | DONE |

---

## 11. Plux Server (Backend)

### 11.1 API and platform

| ID | Phase | Priority | Requirement | Status |
|---|---|---|---|---|
| `SRV-001` | P2 | MUST | The server **MUST** be a single Go binary, `plux-server`, runnable in roles such as `api`, `worker`, `fnrunner`, `ussd` and `ai`, listed in §6.3 (or all roles in one process for single-node installs), selected by configuration. | WIP |
| `SRV-002` | P2 | MUST | All APIs **MUST** be defined in Protocol Buffers under `proto/plux/v1/`, linted with `buf lint`, and served with ConnectRPC (gRPC, gRPC-Web and Connect JSON). An OpenAPI 3.1 description **MUST** be generated for integrators who prefer plain HTTP/JSON. | DONE |
| `SRV-003` | P2 | MUST | The server **MUST** expose at least these services: `OrgService`, `IdentityService`, `AppService`, `PluginService`, `DocumentService`, `ComponentService`, `TemplateService`, `AssetService`, `PublishService`, `ReleaseService`, `ManifestService`, `DeviceService`, `TokenService`, `TelemetryService`, `ControlService`, and later `RolloutService`, `ExperimentService`, `FunctionService`, `LocalisationService`, `ApprovalService`, `AuditService`, `DevSessionService`, `AIService`, `PaymentService`, `AdminService`. | DONE |
| `SRV-004` | P2 | MUST | List endpoints **MUST** use opaque, integrity-protected page tokens, filtering, ordering and field masks; no endpoint may return an unbounded list. | DONE |
| `SRV-005` | P2 | MUST | Mutating endpoints **MUST** accept an idempotency key; retries with the same key within 24 h **MUST** return the original result. | DONE |
| `SRV-006` | P2 | MUST | Errors **MUST** follow one unified model: a typed domain error with a registered reason, translated only at the edge into a Connect code plus `google.rpc.ErrorInfo` (reason, domain `plux.dev`, metadata) and a Plux error code from Appendix F (ADR-0018). | DONE |
| `SRV-007` | P2 | MUST | The server **MUST** implement `/livez`, `/readyz` (checking PostgreSQL, object storage and, where configured, Valkey and KMS) and graceful shutdown that drains in-flight requests and jobs. | DONE |
| `SRV-008` | P2 | MUST | Configuration **MUST** be loaded from a file plus environment variables, reject unknown keys, validate every section at startup, and be checkable offline with `plux-server config validate` (Appendix H). | DONE |

### 11.2 Storage

| ID | Phase | Priority | Requirement | Status |
|---|---|---|---|---|
| `SRV-020` | P2 | MUST | PostgreSQL **MUST** be the system of record. Documents are stored as their canonical JSON bytes (RFC 8785), zstd-compressed and addressed by SHA-256, with relational metadata; queries are written in SQL and type-checked with `sqlc`. | DONE |
| `SRV-021` | P2 | MUST | Schema migrations **MUST** be versioned, applied automatically on start behind an advisory lock, and follow expand/contract so that rolling upgrades never require downtime (`DEP-030`). | DONE |
| `SRV-022` | P2 | MUST | Every table holding tenant data **MUST** carry the organisation ID, and PostgreSQL row-level security **MUST** enforce tenant isolation as defence in depth beneath application-level authorisation. | DONE |
| `SRV-023` | P2 | MUST | Bundles, deltas, assets and exports **MUST** be stored in S3-compatible object storage under content-addressed keys; the server **MUST** issue short-lived signed URLs or serve them itself when no CDN is configured. | DONE |
| `SRV-024` | P2 | MUST | Background work **MUST** run as durable jobs in PostgreSQL with retries, backoff, uniqueness keys and visibility in the admin UI. | WIP |

### 11.3 Documents, drafts and editing locks

Branching is deliberately **not** part of the model (ADR-0015). Each plugin has exactly one **draft**, a linear history of **snapshots**, and immutable **published versions**. One person edits a plugin at a time.

| ID | Phase | Priority | Requirement | Status |
|---|---|---|---|---|
| `SRV-030` | P2 | MUST | Document writes **MUST** use optimistic concurrency with a revision number and **MUST** accept JSON Patch (RFC 6902) for partial updates so that Studio autosave sends only changes. | DONE |
| `SRV-031` | P2 | MUST | Every accepted write **MUST** create an append-only snapshot of the affected documents (compressed, deduplicated); users **MUST** be able to list, compare and restore snapshots. Snapshots are retained for at least 90 days and every published version's source snapshot is retained forever. | DONE |
| `SRV-040` | P2 | MUST | Editing a plugin **MUST** require holding its **editing lock**. Locks are acquired explicitly, renewed by heartbeat (every 30 s), expire after 2 minutes without heartbeat, and show the holder to everyone else. | DONE |
| `SRV-041` | P2 | MUST | Another user **MUST** be able to request the lock (notifying the holder) and a user with `plugin.lock.override` **MUST** be able to take it over; takeovers are audited and the previous holder's unsaved changes are preserved as a snapshot. | DONE |
| `SRV-042` | P2 | MUST | App-level documents (theme, locales, data sources, native catalogue, shared state) **MUST** have their own lock, separate from plugin locks. | DONE |

### 11.4 Publish pipeline

| ID | Phase | Priority | Requirement | Status |
|---|---|---|---|---|
| `SRV-050` | P2 | MUST | Publishing **MUST** be an idempotent, durable job that freezes the draft at a given revision and streams progress (stage, percentage, diagnostics) to the caller. | DONE |
| `SRV-051` | P2 | MUST | A publish **MUST** fail without side effects if any diagnostic has severity `error`; warnings **MUST** be acknowledged explicitly by the publisher or by policy. | DONE |
| `SRV-052` | P2 | MUST | Signing **MUST** happen only in the `worker` role through the signing abstraction (§15.9); the signature and key ID are stored with the version. | DONE |
| `SRV-053` | P2 | MUST | A publish of a 50-page plugin including deltas for the last 10 versions **MUST** complete in ≤ 15 s p95 on the reference deployment (§30). | DONE |

### 11.5 Assets, search, notifications and integrations

| ID | Phase | Priority | Requirement | Status |
|---|---|---|---|---|
| `SRV-060` | P2 | MUST | Asset uploads **MUST** be size-limited, type-sniffed (not trusted by extension), stripped of metadata and deduplicated by hash; an optional malware-scanning hook (e.g. ClamAV) **MUST** be supported. | DONE |
| `SRV-061` | P9 | SHOULD | The server **SHOULD** provide full-text search across apps, plugins, pages, components, templates, translation keys and functions, scoped by the caller's permissions. | DONE |
| `SRV-062` | P9 | MUST | The server **MUST** send notifications (approval requested, release published, rollout paused, lock requested, function failing) via in-app inbox, email (SMTP), and webhooks to Slack, Microsoft Teams and Telegram. | DONE |
| `SRV-063` | P9 | MUST | Outbound webhooks **MUST** follow the Standard Webhooks specification (signed with HMAC, timestamped, with IDs for deduplication) and retry with backoff. | DONE |
| `SRV-064` | P2 | MUST | A public API **MUST** be available to personal access tokens (scoped, expiring, revocable) and to CI via OIDC workload identity federation (e.g. GitHub Actions) without long-lived secrets. | DONE |
| `SRV-065` | P2 | MUST | Rate limits **MUST** apply per principal, per device and per IP, returning `RESOURCE_EXHAUSTED` with retry information. The per-IP limit **MUST** count every call made without a verified credential — a public call, and a call refused for its credential — and **MUST NOT** count a call whose credential is verified, which counts against its principal or device instead, so that callers behind one address do not share one allowance (ADR-0114). | DONE |

---

## 12. Flutter Runtime

### 12.1 Package and platforms

| ID | Phase | Priority | Requirement | Status |
|---|---|---|---|---|
| `RT-001` | P3 | MUST | The runtime **MUST** be published as `plux_flutter` (pub.dev and private registries) with a stable, semantically versioned public API, 100% dartdoc coverage of public members and maximum pub points. | WIP |
| `RT-002` | P3 | MUST | Supported host platforms **MUST** be Android 7.0 (API 24) and later and iOS 15 and later, on the latest stable Flutter and the previous stable, from Flutter 3.47 on: no earlier stable is supported (ADR-0038). | WIP |
| `RT-003` | P3 | MUST | The runtime **MUST** use Riverpod as its state engine and **MUST** work both in host apps that use Riverpod (sharing or nesting the `ProviderContainer`) and in apps that do not (self-contained container). | DONE |
| `RT-004` | P3 | MUST | `Plux.initialize()` **MUST** return in ≤ 50 ms p95 on the mid-tier reference device (§30) when a cached or baseline release exists; all network, decompression, patching and hashing happen on background isolates (layering rule L-6). | WIP |

### 12.2 Rendering

| ID | Phase | Priority | Requirement | Status |
|---|---|---|---|---|
| `RT-010` | P3 | MUST | Bundles **MUST** be read zero-copy from memory-mapped files via FFI; the runtime **MUST NOT** deserialise a whole bundle or page into intermediate object graphs before building widgets. | DONE |
| `RT-011` | P3 | MUST | Widget construction **MUST** be lazy: a page builds only the nodes reachable in the current frame; item templates are instantiated on demand by lazy list and grid builders. | DONE |
| `RT-012` | P3 | MUST | Each node widget **MUST** subscribe only to the state paths its bindings read (`CMP-023`), using Riverpod `select`, so a state change rebuilds only dependent nodes. | DONE |
| `RT-013` | P3 | MUST | Decoded page descriptors and component definitions **MUST** be cached in a bounded LRU keyed by section hash and released on memory-pressure signals. | DONE |
| `RT-014` | P3 | MUST | Network images **MUST** be decoded at their laid-out size (`cacheWidth`/`cacheHeight`) and cached on disk and in memory with bounded sizes; placeholders **SHOULD** use ThumbHash or BlurHash when the document provides one. | DONE |
| `RT-015` | P3 | MUST | The runtime **MUST** emit timeline events for page build, first frame and action execution, visible in Flutter DevTools and aggregated into telemetry (`ANL-001`). | DONE |
| `RT-016` | P3 | MUST | The device is the **source of truth** for rendering. The Studio canvas reproduces layout through a Flutter-compatible engine kept faithful by the layout conformance suite (`STU-005`); interactive behaviour is verified only on devices (§20). | DONE |

### 12.3 Fault isolation

| ID | Phase | Priority | Requirement | Status |
|---|---|---|---|---|
| `RT-020` | P3 | MUST | Every page and every component instance **MUST** be wrapped in an error boundary. A build, decode or PXL error **MUST** render a themed fallback (configurable per app and plugin), log the error with its node path, report it (`ANL-040`), and **MUST NOT** crash the host app or affect other pages. Layout and paint errors are contained by Flutter to the render object that raised them and reach the host's `FlutterError.onError` (ADR-0031). | DONE |
| `RT-021` | P3 | MUST | Uncaught errors in action execution **MUST** be contained to the action run, routed to the nearest `onError` handler (`ACT-020`), and reported. | DONE |
| `RT-022` | P3 | MUST | A plugin disabled by kill switch or failing verification **MUST** render its declared fallback page, or the app-level fallback, for every route into it. | DONE |

### 12.4 Web target (withdrawn)

The Studio canvas no longer uses a Flutter Web build of the runtime (ADR-0013); see §21.1.

| ID | Phase | Priority | Requirement | Status |
|---|---|---|---|---|
| `RT-050` | P11 | — | Withdrawn: the runtime is not compiled to Flutter Web; the Studio canvas is a separate design surface (`STU-003`). | WITHDRAWN |
| `RT-051` | P11 | — | Withdrawn: removed together with `RT-050`. | WITHDRAWN |

### 12.5 Modularity and size

| ID | Phase | Priority | Requirement | Status |
|---|---|---|---|---|
| `RT-060` | P3 | MUST | Optional capabilities **MUST** ship as separate packages so apps pay only for what they use: `plux_flutter` (core), `plux_db_drift`, `plux_lottie`, `plux_rive`, `plux_maps` (with `plux_maps_google`), `plux_charts`, `plux_components` (the Layer 2 components most apps do not use and the Layer 1 widgets that pull large parts of Flutter into a build, Appendix C), `plux_media`, `plux_player`, `plux_markdown`, `plux_scanner`, `plux_location`, `plux_security` (RASP), `plux_payments`, `plux_devtools` (debug only). The on-device function interpreter **MUST** be part of an optional package (`plux_functions`) so apps that do not place functions on the device do not ship it. | WIP |
| `RT-061` | P3 | MUST | The core package **MUST** add, per ABI (arm64-v8a, armeabi-v7a, x86_64), ≤ 5 MiB to what Google Play downloads from a release App Bundle and ≤ 10 MiB to a release APK, and ≤ 5 MiB to an iOS IPA (thinned, arm64), measured in CI against a blank Flutter app (ADR-0036). | DONE |

---

## 13. Navigation and Host Integration

### 13.1 Routes

A Plux screen is addressed by its **app-wide unique route name** with typed parameters, e.g. `loan-calculator?productId=…` — never by plugin (`SCH-025`). Native routes are addressed as `native:<routeKey>`.

**Direction rule:** Plux knows where plugin pages navigate (it compiled the actions), so plugin → plugin and plugin → native links are part of the reference graph and appear as arrows in Studio. Plux does **not** know which native screens open plugin pages — native code can call Plux from anywhere — so native → plugin navigation is supported at runtime but is **not** part of the reference graph and has no arrows in Studio.

| ID | Phase | Priority | Requirement | Status |
|---|---|---|---|---|
| `NAV-001` | P4 | MUST | Any plugin page **MUST** be able to navigate to any page of any plugin in the same app, with typed parameters checked at compile time (`SCH-040`). | DONE |
| `NAV-002` | P4 | MUST | Any plugin page **MUST** be able to navigate to any native route declared in the native catalogue, with typed parameters and an optional typed result. | DONE |
| `NAV-003` | P4 | MUST | Native code **MUST** be able to open any plugin page from anywhere by route name only — `Plux.open(context, 'loan-calculator', params)` — without knowing which plugin contains it, (returning a typed `Future` result when the page pops with a value) and via `PluxScreens` generated by `plux codegen` (`HST-030`). | DONE |
| `NAV-004` | P4 | MUST | Native code **MUST** be able to embed a plugin page or exported component inline inside any native widget tree with `PluxView('<route or component name>')` — again without naming a plugin — with typed inputs, events back to native code, its own error boundary and sizing modes (intrinsic, fixed, expand). | DONE |
| `NAV-005` | P4 | MUST | Navigation operations **MUST** include push, replace, pop (with result), pop until route, clear stack and push, present as dialog / bottom sheet / full-screen dialog, and switch tab in a tabbed shell. | DONE |
| `NAV-006` | P4 | MUST | The runtime **MUST** integrate with Navigator 2.0 and **MUST** ship an adapter for `go_router` (Plux pages as routes, shells with independent tab stacks); an adapter for `auto_route` **SHOULD** be provided. Apps using plain `Navigator` **MUST** also work. | DONE |
| `NAV-007` | P4 | MUST | Parameters **MUST** be validated at runtime on entry; missing or invalid parameters **MUST** render the error fallback and report `PLX-4101`, never crash. | DONE |
| `NAV-008` | P4 | MUST | Deep links (`https://<host>/p/<route-name>?…` and custom schemes) and push-notification payloads **MUST** be resolvable to Plux routes through a documented mapping, with guards applied. | DONE |
| `NAV-009` | P4 | MUST | Route guards **MUST** support: authentication required (delegated to the host, `HST-010`), minimum assurance level (`SEC-007`), feature flag, kill switch and custom PXL conditions, each with a redirect or fallback. | DONE |
| `NAV-010` | P4 | MUST | Page transitions **MUST** be configurable per route (platform default, fade, slide in four directions, scale, shared axis, none, or a custom timeline) and **MUST** support Android predictive back. | DONE |
| `NAV-011` | P4 | MUST | Unknown routes **MUST** resolve to a configurable not-found page and report `PLX-4100`. | DONE |
| `NAV-012` | P4 | MUST | Every navigation **MUST** emit a `screen_view` telemetry event with source and target routes (`ANL-001`). | DONE |
| `NAV-013` | P11 | MUST | A page whose route guards decided its entry in place (a shell tab's first page, an embedded view) **MUST** run them again when the sign-in state changes — the host sets another auth delegate or user context, or calls `Plux.notifyAuthChanged()` after its delegate signed in or out — and show what they decide then: a page a guard had sent to its sign-in page shows itself once the user is signed in, and the sign-in page again once they sign out (`NAV-009`, `HST-010`). | DONE |

### 13.2 Host API

| ID | Phase | Priority | Requirement | Status |
|---|---|---|---|---|
| `HST-001` | P3 | MUST | The host API **MUST** provide: `initialize`, `open`, `PluxView`, `sync`, `syncEvents`, `nativeRoutes`, `nativeSlots` and `nativeActions` registration, `setAuthDelegate`, `setUserContext`, `events` (typed events emitted by plugins), exposed state read/write, `setLocale`, `setThemeMode`, `setConsent` and `dispose` (Appendix I). On text channels the auth delegate supplies the user context and consent (`CHN-021`). | DONE |
| `HST-010` | P4 | MUST | Host apps **MUST** supply an **auth delegate** that provides the end-user access token for data sources and functions, refreshes it on `401`, and receives logout signals. Plux **MUST NOT** implement end-user login itself. On text channels the app's server-side auth delegate takes this part (`USSD-020`). | DONE |
| `HST-011` | P4 | MUST | `setUserContext` **MUST** accept a pseudonymous user ID and targeting attributes (tier, segment, region…) used for rollouts and experiments; attributes are never sent to analytics unless declared non-sensitive. | DONE |
| `HST-012` | P3 | MUST | Plux pages **MUST** inherit the host's `ThemeData` by default and **MAY** override it with the app's Plux theme or a white-label overlay (`THM-003`). | DONE |
| `HST-013` | P5 | MUST | Plugins **MUST** be able to emit typed events to the host (e.g. `loanApplicationSubmitted`) and the host **MUST** be able to send typed events into Plux; event types are declared in the app document and generated as Dart classes (`HST-030`). | DONE |

### 13.3 Registration, code generation and setup

| ID | Phase | Priority | Requirement | Status |
|---|---|---|---|---|
| `HST-020` | P16 | MUST | The runtime **MUST** support a **mini-app mode** in which one host binary runs several Plux apps (e.g. partner mini-apps in a super-app), each with its own bundles, state, storage namespace, theme and capability grants approved by the host; one mini-app **MUST NOT** read another's state, storage or events. *Note: moved to P16 (ADR-0072).* | WIP |
| `HST-030` | P4 | MUST | `plux codegen` **MUST** generate typed Dart APIs from the app document: route builders with typed parameters and results, event classes, exposed-state accessors and feature-flag accessors, so misuse is a compile error in the host app. | DONE |
| `HST-031` | P4 | MUST | Integrating native routes, native slots and custom actions **MUST NOT** require changing existing host code beyond one registration point at startup: apps using `go_router` or `auto_route` have their existing named routes discovered automatically; other apps register routes, slot builders and actions in the `Plux.initialize` configuration; `plux native scan` derives descriptors by static analysis (`WGT-030`) and `plux native sync` uploads the catalogue for a host build. | DONE |
| `HST-021` | P4 | MUST | **Mixed screens** **MUST** be supported in both directions: a plugin page may contain native slots (`WGT-033`), and a native screen may contain any number of `PluxView`s (`NAV-004`). Both sides share state through exposed state entries (`STA-030`), which are observable from native code as streams, so native and plugin content on one screen stay consistent. | DONE |
| `HST-032` | P4 | MUST | `plux init` **MUST** add the dependencies, create configuration, embed the signing root public keys, wire initialisation into `main.dart` where it can do so safely (or print exact instructions), and run `plux doctor`. | DONE |
| `HST-033` | P4 | MUST | The runtime **MUST** work inside Flutter modules embedded in native Android and iOS apps (add-to-app). | DONE |
| `HST-034` | P10 | MUST | Time from `flutter create` to rendering a published Plux page on a device, following the quick-start guide, **MUST** be ≤ 10 minutes for a developer new to Plux (verified by recorded usability sessions, `DX-001`). | WIP |

---

## 14. Actions, Expressions, State, Data and Presentation

### 14.1 Actions

An **action graph** is a small, typed, bounded program attached to a trigger. Nodes are actions from the built-in catalogue (Appendix D), custom host actions or function calls; edges are `next`, `onSuccess`, `onError` and named branches. Later steps can read earlier outputs as `steps.<stepId>.output`.

| ID | Phase | Priority | Requirement | Status |
|---|---|---|---|---|
| `ACT-001` | P5 | MUST | Action graphs **MUST** be directed and acyclic, typed end to end (inputs, outputs, branch conditions), and type-checked at compile time. | DONE |
| `ACT-002` | P5 | MUST | Triggers **MUST** include widget events (tap, long press, double tap, change, submit, focus, scroll end, refresh, swipe, drag end), page lifecycle events, state-change watchers, timers, app lifecycle (resume, pause), push-notification open, host events and data-source events (loaded, failed). | DONE |
| `ACT-003` | P5 | MUST | Each trigger **MUST** declare a concurrency policy — `parallel`, `drop` (ignore while running), `restart` (cancel running), `queue`, `debounce(ms)`, `throttle(ms)` — defaulting to `drop` for taps, so double taps never double-submit. | DONE |
| `ACT-004` | P5 | MUST | Action runs **MUST** be cancellable and **MUST** be cancelled when their owning page or component is disposed, unless marked `detached`. | DONE |
| `ACT-005` | P5 | MUST | Action runs **MUST** be bounded: at most 10,000 executed steps per run, `forEach` bounded by list length and a configurable cap (default 1,000), per-step timeout (default 30 s) and per-run timeout (default 120 s). There are no unbounded loops. | DONE |
| `ACT-006` | P5 | MUST | Steps **MUST** support retry policies (count, exponential backoff, jitter, retryable-error filter). | DONE |
| `ACT-007` | P5 | MUST | Mutating API and function steps **MUST** support **optimistic updates**: apply a state change immediately and roll it back automatically if the step fails. | DONE |
| `ACT-008` | P5 | MUST | Interpreter overhead **MUST** be ≤ 20 µs per step p95 on the mid-tier reference device, excluding the step's own work. | WIP |
| `ACT-020` | P5 | MUST | Errors **MUST** be typed (`network`, `http(status)`, `timeout`, `validation`, `function(code)`, `permission`, `cancelled`, `custom`) and routed to the step's `onError` edge, then the page, plugin and app error handlers in that order; unhandled errors show a themed, localised error message and are reported. | DONE |
| `ACT-030` | P5 | MUST | Every action run **MUST** produce a structured trace (run ID, trigger, steps with start/end, status, redacted inputs/outputs, errors). Traces are streamed to paired Studio sessions in development (`DEV-020`) and sampled into telemetry in production. | DONE |
| `ACT-031` | P5 | MUST | Values tagged `sensitive` **MUST** never appear in traces, logs or telemetry, even in development. | DONE |
| `ACT-060` | P4 | MUST | Host apps **MUST** be able to register custom actions with typed inputs and outputs in the one-place startup registration (`HST-031`), without modifying existing code; Studio lists them in the action catalogue. | DONE |
| `ACT-061` | P5 | MUST | Plugins **MUST** be able to declare reusable named action graphs ("flows") callable from other graphs with typed inputs and outputs, within the plugin or across plugins through declared exports. | DONE |

### 14.2 PXL — Plux Expression Language

PXL is a small, typed, side-effect-free expression language with CEL-like syntax. It is parsed and type-checked by the Go compiler and executed by a bytecode VM in Dart. It is not a general-purpose language: there are no loops, no assignments and no I/O. Appendix E is the reference.

| ID | Phase | Priority | Requirement | Status |
|---|---|---|---|---|
| `PXL-001` | P1 | MUST | PXL **MUST** be pure, deterministic and total: every evaluation terminates within an operation budget (default 10,000 operations) and returns a value or a typed error. | DONE |
| `PXL-002` | P1 | MUST | PXL **MUST** be statically typed against the schemas of state, parameters, data sources, step outputs, flags and environment variables available at each use site. | DONE |
| `PXL-003` | P1 | MUST | PXL **MUST** be compiled to compact bytecode at publish time; the runtime **MUST NOT** parse PXL source. | DONE |
| `PXL-004` | P5 | MUST | The Dart VM **MUST** evaluate a typical binding (≤ 20 operations) in ≤ 2 µs p95 on the mid-tier reference device. | WIP |
| `PXL-005` | P1 | MUST | `decimal` and `money` arithmetic **MUST** be exact, with explicit rounding modes (half-even default, half-up, down, up, ceiling, floor) and currency-aware scale. Floating-point is never used for money. | DONE |
| `PXL-006` | P1 | MUST | PXL **MUST** support null-safe navigation (`a?.b`), null coalescing (`??`), conditional (`c ? a : b`), list/map literals and the standard library in Appendix E. | DONE |
| `PXL-007` | P1 | MUST | A shared conformance suite of expressions, inputs and expected results **MUST** pass identically in the Go evaluator (used for constant folding and server-side validation), the Dart VM and the Studio language service. | DONE |
| `PXL-008` | P11 | MUST | Studio **MUST** provide PXL autocompletion, hover types, inline errors and signature help through a language service (compiled to WASM from the Go implementation). | DONE |

### 14.3 State

| ID | Phase | Priority | Requirement | Status |
|---|---|---|---|---|
| `STA-001` | P5 | MUST | State **MUST** be scoped: `app` (shared by all plugins), `plugin`, `page` (per page instance), `component` (per instance), and `run` (variables within one action run). | DONE |
| `STA-002` | P5 | MUST | Every state entry **MUST** have a declared type, default value and optional validation; writes of the wrong type are compile errors, or typed runtime errors when the value comes from outside (API, host). | DONE |
| `STA-003` | P5 | MUST | State entries **MUST** declare persistence: `memory` (default), `session` (until app kill), `persisted` (local storage), or `secure` (encrypted, keys in Keystore/Keychain). | DONE |
| `STA-004` | P5 | MUST | Computed state (PXL over other state) **MUST** be supported, memoised and recomputed only when its dependencies change. | DONE |
| `STA-010` | P5 | MUST | State **MUST** be implemented with Riverpod providers so that each binding rebuilds only when the exact path it reads changes (`RT-012`). | DONE |
| `STA-020` | P5 | MUST | Forms **MUST** have first-class state: fields, values, validators, dirty/touched flags, submit status and error messages. Built-in validators **MUST** include required, length, range, regex, email, phone number by region (E.164, default region from the device locale), IBAN (with checksum), date range, decimal precision, and custom PXL; asynchronous validators via API or function **MUST** be supported with debouncing. | DONE |
| `STA-030` | P5 | MUST | State entries marked `exposed` **MUST** be readable, writable and observable (as streams) by the host through typed accessors (`HST-030`), so native and plugin content on the same screen stay in sync (`HST-021`). | DONE |
| `STA-040` | P5 | MUST | Persisted state **MUST** be versioned; a release changing the type of persisted state **MUST** provide a migration expression or explicitly reset the value, validated at publish. | DONE |

### 14.4 Data sources

| ID | Phase | Priority | Requirement | Status |
|---|---|---|---|---|
| `DAT-001` | P5 | MUST | Data source definitions **MUST** support REST (JSON), GraphQL, WebSocket, Server-Sent Events, Plux Functions, local database queries and static data. | DONE |
| `DAT-002` | P5 | MUST | REST data sources **MUST** be importable from OpenAPI 3.x and GraphQL data sources from a schema, producing typed operations with request and response schemas usable by PXL and Studio. | DONE |
| `DAT-003` | P5 | MUST | Base URLs and non-secret configuration **MUST** be per environment. Secrets (API keys) **MUST NOT** appear in bundles; calls requiring server-held secrets **MUST** go through a Plux Function, the host's auth delegate (`SEC-107`) or the secure gateway's server-bound values (`DAT-091`). | DONE |
| `DAT-004` | P5 | MUST | Responses **MUST** be mapped to typed models through declared selectors and PXL transforms; mapping failures are typed errors. | DONE |
| `DAT-005` | P5 | SHOULD | A data source **MUST** be able to say that its server writes money as a whole count of the currency's smallest unit. The runtimes **MUST** then read and write it exactly, for currencies with 0 to 4 places, and refuse an amount that would need rounding (ADR-0154). | DONE |
| `DAT-010` | P5 | MUST | Caching policies **MUST** include `networkOnly`, `cacheFirst`, `networkFirst` and `staleWhileRevalidate`, with TTLs, cache keys and optional encrypted persistence. | DONE |
| `DAT-011` | P5 | MUST | Paginated sources (cursor, page, offset) **MUST** bind to lists for infinite scrolling with loading, end and error states. | DONE |
| `DAT-012` | P5 | MUST | WebSocket and SSE sources **MUST** bind streams to state with reconnection, backoff and resubscription, for real-time use cases such as order tracking. | DONE |
| `DAT-020` | P5 | MUST | Mutations **MAY** be marked `offlineCapable`; such mutations **MUST** be persisted in an encrypted **outbox** when offline and replayed in order with idempotency keys when connectivity returns, with success, failure and conflict events available to action graphs. | DONE |
| `DAT-030` | P5 | MUST | Every outbound request **MUST** target a domain in the plugin's declared capabilities; requests to other domains **MUST** be blocked and reported (`SEC-080`). | DONE |
| `DAT-031` | P5 | MUST | File uploads and downloads **MUST** support progress, cancellation and size limits. | DONE |
| `DAT-080` | P5 | MUST | Every data source **MUST** support design-time mocks (static fixtures, generated examples from schemas, or recorded responses) with selectable states (`loading`, `empty`, `error`, `success`) for Studio, the Dev app and tests. | DONE |
| `DAT-090` | P6 | MUST | The server **MUST** hold configuration values per app and environment, typed (string, integer, decimal as a string, boolean), each with a tier (`server-bound` or `live`), a `sensitive` flag and a version that rises with every change. Values **MUST** be created, changed and deleted only through the admin API and CLI, which require the gateway-management permission (`gateway.manage`) on the environment with a step-up (`SEC-103`, ADR-0108) and write an audit entry for each change (`SEC-140`); a sensitive value **MUST** be encrypted at rest (`SEC-106`), never returned after it is set, and never logged, traced or labelled (`SEC-092`); only a `server-bound` value may be sensitive (ADR-0061). | DONE |
| `DAT-091` | P6 | MUST | A gateway operation **MAY** bind server-held values into the request it forwards, at locations its definition declares: a JSON Pointer into a JSON body, a header name, a path parameter or a query parameter. Only `server-bound` values may be bound. A device request that already sets a bound location **MUST** be refused (`PLX-6065`), and devices **MUST NOT** send placeholders or names of values; operations without bindings **MUST** keep streaming their bodies untouched (ADR-0061). | DONE |
| `DAT-092` | P6 | MUST | The gateway **MUST** resolve bound values at the time of the request with no stale read: each replica caches the values of an environment with their epoch, the epoch moves in the shared cache store with every change, and the gateway **MUST** check that epoch on every call that binds a value or carries a configuration version. A call whose epoch cannot be checked **MUST** be refused (`PLX-6069`). | DONE |
| `DAT-093` | P6 | MUST | For a transaction operation (`SEC-027`, `SEC-028`), bound values marked for display (for example the payee) **MUST** be resolved when the challenge is created, returned to the device for the confirmation sheet, and merged into the summary the user signs. If a displayed value has changed when the transaction is executed, the gateway **MUST** refuse the call (`PLX-6066`) and the runtime re-challenges transparently. | DONE |
| `DAT-094` | P6 | MUST | `live` values **MUST** be delivered to a device only over its DPoP-bound channel (`ConfigService.GetLiveConfig`), with the version of the snapshot; a sensitive value is never a `live` value. The runtime **MUST** hold them in memory only, never on disk, in telemetry or in traces. | DONE |
| `DAT-095` | P6 | MUST | Every response to a gateway call **MUST** carry `Plux-Config-Epoch`, the epoch of the app and environment; a device that sees a newer epoch than its own **MUST** refresh its `live` values in the background. | DONE |
| `DAT-096` | P6 | MUST | A device **MUST** send the version of the `live` configuration it holds in `Plux-Config-Version` with every gateway call. If a value marked `strict` has changed since that version, the gateway **MUST** refuse the call (`PLX-6067`) before it reaches the upstream, and the runtime **MUST** refresh the values and repeat the call once with the same idempotency key; the user sees an error only if the repeat fails. | DONE |
| `DAT-097` | P6 | MUST | While a device is offline, or when its `live` values cannot be refreshed, a read of a `strict` value **MUST** fail closed with `PLX-6068`, which a page can handle; a read of a value that is not `strict` returns the last value this process holds, which is never persisted. | DONE |

### 14.5 Local database

| ID | Phase | Priority | Requirement | Status |
|---|---|---|---|---|
| `DB-001` | P5 | MUST | Local persistence **MUST** be accessed only through a `PluxDatabaseAdapter` interface (collections, typed queries, reactive watches, transactions, migrations). The core's built-in store implements `PluxDatabaseAdapter` for persisted state, the key-value store, the response cache and the outbox; collections use `plux_db_drift` by default or a host-supplied adapter (ADR-0049). | DONE |
| `DB-002` | P5 | MUST | The default adapter **MUST** be Drift on SQLite, with SQLCipher encryption available and required under the `strict` and `maximum` profiles. | DONE |
| `DB-003` | P5 | SHOULD | Additional adapters **SHOULD** be provided for ObjectBox, Hive CE and Sembast, and host apps **MUST** be able to supply a custom adapter (e.g. to reuse an existing database). *Note: P5 delivers the custom adapter; the ObjectBox, Hive CE and Sembast adapters are deferred to a later phase (maintainer, 2026-10-04, P5 plan B1).* | WIP |
| `DB-004` | P5 | MUST | Collections **MUST** be declared in documents with typed fields, primary keys, indexes and scope (plugin-private or app-shared); plugin-private collections are namespaced so plugins cannot read each other's private data. | DONE |
| `DB-005` | P5 | MUST | Schema changes **MUST** produce versioned migrations at publish time; destructive changes (dropping a field or collection, narrowing a type) **MUST** require an explicit migration plan and a warning acknowledged by the publisher. | DONE |
| `DB-006` | P5 | MUST | Actions **MUST** support insert, update, upsert, delete, query (filter, sort, limit, offset) and watch; watched queries bind to lists and re-render only changed items. | DONE |
| `DB-007` | P5 | MUST | Database work **MUST** run off the UI isolate; a watched query over 1,000 rows **MUST** deliver updates within one frame budget (16 ms) after a single-row change on the mid-tier device. | WIP |
| `DB-008` | P5 | MUST | The host **MUST** be able to wipe Plux-managed data (per plugin or all) on logout or account switch. | DONE |
| `DB-009` | P5 | MUST | A simple typed key-value store **MUST** be available for small settings without declaring a collection. | DONE |

### 14.6 Animation

| ID | Phase | Priority | Requirement | Status |
|---|---|---|---|---|
| `ANI-001` | P5 | MUST | Animatable props **MUST** support implicit animation (duration, curve, delay) whenever their bound value changes. | DONE |
| `ANI-002` | P5 | MUST | Explicit **timelines** **MUST** support keyframes on transform, opacity, color, size and custom animatable props, with curves, staggering across list items, repeat, reverse, and control from actions (`play`, `pause`, `seek`, `reverse`). | DONE |
| `ANI-003` | P5 | MUST | Nodes **MUST** support enter and exit transitions when inserted or removed (visibility changes, list changes). | DONE |
| `ANI-004` | P5 | MUST | Hero (shared element) transitions between Plux pages, and between Plux and native pages using matching tags, **MUST** be supported. | DONE |
| `ANI-005` | P5 | MUST | Lottie (dotLottie) and Rive **MUST** be supported, with Rive state-machine inputs bindable to Plux state. | DONE |
| `ANI-006` | P5 | SHOULD | Gesture-driven (drag progress) and scroll-linked animations (parallax, collapsing headers) **SHOULD** be supported, including spring physics. | DONE |
| `ANI-007` | P5 | MUST | All animations **MUST** honour the platform's reduce-motion setting by shortening or disabling motion as declared per animation. | DONE |
| `ANI-008` | P5 | MUST | The compiler **MUST** warn about expensive animation patterns (animating layout of large subtrees, opacity over large complex subtrees) and suggest alternatives. | DONE |

### 14.7 Theming and design tokens

| ID | Phase | Priority | Requirement | Status |
|---|---|---|---|---|
| `THM-001` | P3 | MUST | Themes **MUST** be defined as design tokens (color, typography, spacing, radius, elevation, motion, breakpoints) in the W3C Design Tokens Community Group format and mapped to Material 3 and Cupertino themes. | DONE |
| `THM-002` | P3 | MUST | Themes **MUST** provide light and dark modes and follow the system setting by default; high-contrast variants **SHOULD** be supported. | DONE |
| `THM-003` | P3 | MUST | Plux **MUST** inherit the host theme by default, and **MUST** support white-label **brand overlays** selectable at runtime by the host (one app, many brands). | DONE |
| `THM-004` | P3 | MUST | Typography **MUST** define per-script font families with fallbacks (e.g. Latin, Cyrillic, Arabic, Devanagari, Ethiopic) so no text renders as missing glyphs. | DONE |
| `THM-005` | P3 | MUST | Icons **MUST** include Material Symbols and Cupertino icons (subset at compile time) and custom SVG icon sets. | DONE |

### 14.8 Assets

| ID | Phase | Priority | Requirement | Status |
|---|---|---|---|---|
| `AST-001` | P3 | MUST | Bundled assets **MUST** be content-addressed and deduplicated across all plugins of an app release. | DONE |
| `AST-002` | P3 | MUST | Remote images **MUST** be supported with placeholders, error images, caching and optional pinning of their domains. | DONE |
| `AST-003` | P2 | MUST | Per-asset and per-plugin size limits **MUST** be enforced at publish with clear diagnostics. | DONE |
| `AST-004` | P11 | MUST | A plugin **MAY** declare the bundled images an expression may choose (`dynamicAssets`, by asset key). An image source whose URL is `asset:<key>` **MUST** show the declared image of that key, and any other `asset:` key **MUST** fail safely: the image shows its error state and the runtime reports it, with no network request and no asset outside the declared set. The compiler **MUST** reject a declared key that names no raster image of the app, and an `asset:` source written literally that the plugin does not declare. | DONE |
| `AST-005` | P11 | MUST | Video (MP4) and audio (MP4, MP3) **MUST** be accepted as assets, typed from their bytes and stripped of metadata (`SRV-060`). An asset **MAY** be delivered on demand, and video and audio always are: a sync **MUST NOT** download its file, and the runtime **MUST** fetch it from Plux storage when a widget first shows it, check it against the SHA-256 its signed bundle lists before anything reads it (`SEC-052`), and keep it so it is fetched once. The media widgets (`VideoPlayer`, `AudioPlayer`, `LottieView`, `RiveView`) **MUST** accept `asset:<key>` for an asset their plugin lists in `dynamicAssets` (`AST-004`), and the compiler **MUST** reject such a literal URL naming no listed asset of a kind the widget plays. | DONE |

---

## 15. Security

Security is the first priority (§1.4). Plux targets **OWASP MASVS v2 level L2 plus the resilience category (MASVS-RESILIENCE)** on the device, **OWASP ASVS 5.0 level 2** for the server and Studio, and alignment with **PSD2 strong customer authentication** and **PCI DSS 4.0** where payments are involved (§31).

### 15.1 Threat model summary

| Adversary | Goal | Primary controls |
|---|---|---|
| Network attacker | Read or modify traffic; inject UI | TLS 1.3, certificate pinning, signed manifests and bundles, DPoP |
| Token thief (malware, logs, proxy) | Replay a stolen access token | DPoP sender-constraint to a non-exportable hardware key; short token lifetime |
| Repackaged or modified app | Talk to the backend as the genuine app | Play Integrity, Key Attestation, App Attest, signature checks, RASP |
| Compromised or rooted device, hooking frameworks | Extract secrets, bypass checks, automate fraud | Hardware-backed keys, assurance levels, RASP, fail-closed `maximum` profile |
| Update-channel attacker (CDN or storage compromise) | Push malicious UI, freeze or roll back updates | TUF-style signed metadata, anti-rollback, expiry, verify-before-load |
| Malicious or careless insider | Publish harmful changes | RBAC, four-eyes approvals bound to hashes, step-up auth, audit, break-glass review |
| Compromised CI or dependency | Inject code into Plux itself | SLSA provenance, signed artifacts, SBOM, pinned toolchains, reviews |
| Abusive client | Exhaust resources, enumerate data | Rate limits, quotas, sandboxed functions, input limits |

| ID | Phase | Priority | Requirement | Status |
|---|---|---|---|---|
| `SEC-000` | P6 | MUST | A STRIDE threat model **MUST** be maintained in `docs/security/threat-model.md`, reviewed at the end of every phase from P6, and every mitigation **MUST** reference the requirement that implements it. | WIP |

### 15.2 Device identity and attestation

| ID | Phase | Priority | Requirement | Status |
|---|---|---|---|---|
| `SEC-001` | P6 | MUST | On first launch the runtime **MUST** generate a non-exportable P-256 key pair in secure hardware — Android Keystore backed by StrongBox where available, otherwise TEE; iOS Secure Enclave — used for DPoP proofs. The private key **MUST** never exist outside secure hardware. Where the platform reports that no secure hardware can hold the key, the runtime **MAY** use a software key, which it **MUST** flag; the server **MUST** record the key's storage, accept a software key only where the profile's `allowSoftwareKeys` allows it (`standard` by default) and cap such a device at `AL1`, and refuse it otherwise (`PLX-6003`). Whether the DPoP key uses StrongBox is decided by measurement against `NFR-012`; if StrongBox misses it, the DPoP key **MUST** use the TEE and StrongBox holds the SCA key (`SEC-027`) where available (ADR-0012). | WIP |
| `SEC-002` | P6 | MUST | On Android, registration **MUST** verify the **Key Attestation** certificate chain of the DPoP key up to Google's attestation roots, checking the challenge, security level (StrongBox/TEE), verified boot state, bootloader lock, package name and signing certificate digest, and checking the attestation revocation list. | WIP |
| `SEC-003` | P6 | MUST | On Android, registration and token refresh **MUST** include a **Play Integrity** token (standard request) whose request hash binds the server challenge and the thumbprints of the DPoP key and of every other key the device registers (ADR-0012, Revisions 2026-10-11); the server **MUST** verify app integrity (`PLAY_RECOGNIZED`), device integrity verdicts and the request hash, with required verdict levels set by the security profile. | WIP |
| `SEC-004` | P6 | MUST | On iOS, registration **MUST** use **App Attest**: verify the attestation object to Apple's App Attest root, the nonce (hash of the server challenge and the thumbprints of the DPoP key and of every other key the device registers (ADR-0012, Revisions 2026-10-11)), App ID and environment, and store the attested key and counter. Sensitive requests **MUST** carry an App Attest **assertion** whose counter strictly increases. | WIP |
| `SEC-005` | P6 | MUST | Registration **MUST** follow a challenge–response flow: single-use server challenge (TTL ≤ 5 min) → attestation evidence → verification → device record (device ID, DPoP key thumbprint `jkt`, platform, app build, attestation results, assurance level). | DONE |
| `SEC-006` | P6 | MUST | Devices **MUST** re-attest periodically (default every 24 h), on app update, and when risk signals appear (RASP detection, anomaly), and the server **MUST** be able to revoke a device, forcing re-registration. | WIP |
| `SEC-007` | P6 | MUST | Attestation results **MUST** map to an **assurance level**: `AL0` unverified; `AL1` app integrity verified; `AL2` app integrity and hardware-backed key on a device meeting the device-integrity verdict the profile requires (Android `MEETS_BASIC_INTEGRITY` under `standard`, `MEETS_DEVICE_INTEGRITY` under `strict` and `maximum`, setting `androidDeviceVerdictAL2`; iOS a verified App Attest key and a Secure Enclave DPoP key); `AL3` AL2 plus strong device integrity (Play `MEETS_STRONG_INTEGRITY`, or Apple's fraud-metric receipt for the attested key at or below `riskMetricMaxAL3`) and no RASP findings. The server computes the level; the device never claims one. Pages (`requiresAssurance`), routes, data sources and functions **MUST** be able to require a minimum level, refused with `PLX-6002` ([device-trust.md](security/device-trust.md) §1). A text-channel session has no device and is `AL0`; the factors it has verified are stated separately and count only through an exception (`USSD-026`). | WIP |
| `SEC-008` | P6 | MUST | Debug builds, emulators and simulators **MUST** use an explicit development attestation provider that is accepted only by non-production environments; production environments **MUST** reject it. | DONE |
| `SEC-009` | P6 | MUST | The behaviour when an attestation provider is unavailable **MUST** be policy-driven by the setting `attestationOutageGrace`: `0` fails closed (`maximum`, `PLX-6009`); a positive duration grants a grace period with the last known assurance level — 24 h under `standard`, 1 h under `strict`. | DONE |

### 15.3 Tokens and DPoP

Every device → server request is protected by an OAuth 2.0 access token that is **sender-constrained with DPoP (RFC 9449)** to the device's hardware key. A stolen token is useless without the key, and the key cannot leave the device.

| ID | Phase | Priority | Requirement | Status |
|---|---|---|---|---|
| `SEC-020` | P6 | MUST | The server **MUST** issue short-lived access tokens (default 5 min, max 15 min) in the JWT profile of RFC 9068, signed by a server key, containing `cnf.jkt` = JWK SHA-256 thumbprint (RFC 7638) of the device's DPoP key, the device ID, app ID, environment and assurance level. | DONE |
| `SEC-021` | P6 | MUST | Every device request (manifest, control, functions, telemetry, token refresh, dev session) **MUST** carry a DPoP proof: a JWT with header `typ: dpop+jwt`, `alg: ES256` and the public `jwk`, and claims `htm`, `htu`, `iat`, `jti`, `ath` (hash of the access token) and `nonce` when required. | DONE |
| `SEC-022` | P6 | MUST | The server **MUST** reject a request unless: the proof signature verifies with the embedded key; the key's thumbprint equals the token's `cnf.jkt`; `htm` and the normalised `htu` match the request; `iat` is within the configured window (default ±60 s); `ath` matches; the nonce is valid; and `jti` has not been seen within the window. | DONE |
| `SEC-023` | P6 | MUST | The `jti` replay cache **MUST** be shared across all `api` replicas (Valkey, with Sentinel failover and replicas) and **MUST** fail closed if unavailable under the `maximum` profile (`PLX-6015`). Under `standard` and `strict` each replica **MUST** fall back to its own in-memory cache with the narrower window `dpopIatWindowFallback` and raise a distinct alert; a request is never accepted unchecked (setting `replayCacheFallback`). | DONE |
| `SEC-024` | P6 | MUST | The server **MUST** issue DPoP nonces (`DPoP-Nonce` response header, `use_dpop_nonce` error) and rotate them at least every 5 minutes, so proofs cannot be pre-generated. | DONE |
| `SEC-025` | P6 | MUST | Token refresh **MUST** require a fresh DPoP proof; refresh does not use long-lived bearer refresh tokens. On iOS every refresh **MUST** also carry an App Attest assertion. On Android the hardware-bound DPoP key is the proof of possession between re-attestations; a Play Integrity token **MUST** accompany the refresh at re-attestation (every `reattestationInterval`, default 24 h; on app update; on a risk signal; or when the server asks), and on every refresh where `androidRefreshRequiresIntegrity` is set. | DONE |
| `SEC-026` | P6 | MUST | End-user identity **MUST** be kept separate from device identity: when a function or data source needs the user, the host's user token is exchanged or forwarded (OAuth 2.0 Token Exchange, RFC 8693) and verified by the server against the customer's IdP JWKS; functions receive verified user claims (`FN-002`). | DONE |
| `SEC-027` | P6 | MUST | Strong customer authentication **MUST** be supported: a second hardware key created with user-authentication-required (Android `setUserAuthenticationRequired` with biometric/device credential; iOS `.biometryCurrentSet` access control) signs transaction payloads. Its signature proves possession and inherence in one step. On USSD, possession of the SIM and knowledge of the PIN take its place (`USSD-027`). | WIP |
| `SEC-028` | P6 | MUST | Transaction signing **MUST** implement dynamic linking: the signed payload contains the amount, currency and payee (or equivalent transaction summary) exactly as displayed, and the Plux server — and only the Plux server, or the application, where the operation declares `verify: application` — **MUST** verify the signature, the challenge and that the executed operation matches the signed payload before it forwards the operation (`SEC-032`). An operation **MAY** use the general form of codes and values instead of amount, currency and payee; its signature **MUST** also cover the plugin's release, the language and the lines that were shown (ADR-0145). | DONE |
| `SEC-029` | P6 | MUST | A negative test suite **MUST** show rejection of: replayed proofs, reused `jti`, wrong `htu`/`htm`, stale `iat`, missing or stale nonce, token/key mismatch, expired tokens, tokens from another environment, and proofs signed by software keys when hardware keys are required. | DONE |
| `SEC-030` | P6 | MUST | A device request to a data source's API **MUST** travel through the Plux gateway unless the data source opts into direct calls (`route: direct`). The profile setting `allowDirectDataSources` **MUST** be able to refuse direct calls (refused under `maximum` by default, `PLX-6063`); the compiler **MUST** warn when a direct data source requires an assurance level, which the server cannot enforce on a direct call. | DONE |
| `SEC-031` | P6 | MUST | The gateway **MUST** forward only to upstreams registered on the server for the app and environment, refusing other destinations and private addresses unless an upstream allows them (`SEC-105`); it **MUST** authenticate to each upstream (mutual TLS, OAuth 2.0 client credentials, or a key held encrypted, `SEC-106`) and add a signed Plux assertion carrying the device, app, environment, assurance level and verified user; it **MUST NOT** log or store request or response bodies. | DONE |
| `SEC-032` | P6 | MUST | A call that carries a transaction signature **MUST** be accepted only through the gateway: the server verifies the signature, the challenge and the dynamic linking before it forwards (`SEC-028`), and the upstream receives the server's verified assertion, not the device's signature to check (`PLX-6073`) — or the application checks it, where the operation declares `verify: application` and receives the evidence (ADR-0145). An approval given over USSD passes the same checks, and the assertion names the channel and its factors (`USSD-027`). | DONE |
| `SEC-033` | P6 | MUST | A data source or operation **MAY** name a `transport`: `mapped` (default), `direct`, passed on by the gateway unchanged, or `sealed`, encrypted by the runtime with HPKE (RFC 9180) so that only the application can read it. The runtime **MUST** accept the answer and each stream message of a sealed call only if it opens under the key of that call; `minimumTransport` of the security settings and of the host **MUST** refuse a weaker way (`PLX-6077`); the assertion **MUST** cover the body (ADR-0150). | WIP |
| `SEC-034` | P6 | MUST | The runtime **MUST** take the application's keys only from a key document signed by one of two roots built into the host app, for this application and environment, with a number not below the highest it has seen, and with versions and methods it knows; an ended key **MUST NOT** be used (`PLX-6076`, ADR-0150). | WIP |
| `SEC-035` | P6 | MAY | If the host sets a second address, the runtime **MUST** send the same bytes of a sealed call there when the gateway gives no answer in the set time, and only for `sealed`. A decision of the gateway **MUST NOT** be evaded (ADR-0150). | WIP |
| `SEC-036` | P6 | MAY | If the host names the application's list of permitted releases, the runtime **MUST** install a new release only when each of its plugin bundles stands on the newest list, signed by a root of the application, not ended and not older than one seen before. Otherwise it **MUST** keep the release it has and report PLX-6079 (ADR-0151). | WIP |
| `SEC-037` | P6 | MAY | Where an upstream asks for it, the assertion **MUST** name the device's request key and confirmation key by thumbprint, each with whether Apple's or Google's evidence proved that it lies in secure hardware, from the server's record and never from the call. The request key **MUST** be bound and attested like the confirmation key. Without the setting the assertion **MUST** keep its bytes (ADR-0153). | WIP |
| `SEC-038` | P6 | MAY | For an upstream with mutual TLS the gateway **MUST** accept, where they are set, only the named authorities, only a certificate that carries an expected name, and only certificates on both sides up to a longest life, and then use TLS 1.3 (ADR-0150). | WIP |

### 15.4 Transport

| ID | Phase | Priority | Requirement | Status |
|---|---|---|---|---|
| `SEC-040` | P6 | MUST | All external traffic **MUST** use TLS 1.3 (TLS 1.2 with AEAD ciphers only when explicitly allowed by configuration) and HSTS. | DONE |
| `SEC-041` | P6 | MUST | The runtime **MUST** pin the SPKI hashes of the Plux server's certificate chain with at least two pins (one a backup key not in use), taken from `PluxConfig.pins` at build time and updated only through signed update metadata (`SEC-050`); a mismatch **MUST** fail closed and be reported (`PLX-6020`). | WIP |
| `SEC-042` | P6 | SHOULD | Customer API domains **SHOULD** support optional pinning configured in the app document. | WIP |
| `SEC-043` | P6 | MUST | Traffic between `api`, `worker`, `fnrunner`, `builder` and `egress` **MUST** use mutual TLS with certificates from an internal CA or the platform's service mesh, and connections to PostgreSQL and Valkey **MUST** use TLS. P6 delivers TLS 1.3 and HSTS at the edge, TLS to PostgreSQL and Valkey and mutual TLS between `api` and `worker`; `fnrunner`, `builder` and `egress` follow in P7. | DONE |

### 15.5 Update integrity

The update channel follows the design of **The Update Framework (TUF)**: separate keys for separate roles, thresholds, expiry, and protection against rollback, freeze and mix-and-match attacks (ADR-0004).

| ID | Phase | Priority | Requirement | Status |
|---|---|---|---|---|
| `SEC-050` | P6 | MUST | Update metadata **MUST** use four roles: **root** (offline; delegates and rotates the others; threshold of *m* of *n* keys, 2 of 3 by default), **targets** (signs bundle hashes and release contents), **snapshot** (signs the set of current metadata versions) and **timestamp** (short expiry; signs the latest snapshot, preventing freeze attacks). Default expiries are `timestamp` 24 h, `snapshot` 7 days, `targets` 30 days and `root` 1 year, each a server setting. Expiry is enforced when the device syncs; an offline device keeps running its last good release. | DONE |
| `SEC-051` | P3 | MUST | Host apps **MUST** embed the root public keys at build time (`plux init`, `plux pull`); the runtime **MUST** accept root rotations only when signed by the previous root threshold. | DONE |
| `SEC-052` | P3 | MUST | The runtime **MUST** verify, before loading anything: metadata signatures and expiry, the manifest's release against the metadata, every bundle and section hash, and the FlatBuffers verifier (`BND-006`). Nothing unverified is ever parsed beyond the container header. | DONE |
| `SEC-053` | P6 | MUST | **Confidential bundles** **MUST** be supported: each release is encrypted with AES-256-GCM using a per-release content key, delivered only to devices meeting the configured assurance level, wrapped to a device-held key-agreement key (ECDH P-256 in secure hardware). Hashes cover the ciphertext and are verified before decryption (`SEC-052`). Confidential releases are delivered without deltas. On the device, bundles are stored encrypted and decrypted into memory off the UI isolate, once per launch, on first use (ADR-0055). An enrolled server runtime is a recipient of its own kind (`USSD-033`). | WIP |
| `SEC-054` | P1 | MUST | Bundles and manifests **MUST NOT** carry native code, Dart code or scripts. The only executable content permitted is PXL bytecode, action graphs and WebAssembly modules of device-placed functions, and each **MUST** run in a sandboxed interpreter with no direct access to platform APIs — only to host capabilities the plugin declared (`FN-012`). The runtime **MUST NOT** compile downloaded code to native instructions (no JIT, no AOT on device). | WIP |
| `SEC-055` | P3 | MUST | The runtime **MUST** refuse any manifest whose release sequence is lower than the highest sequence it has accepted for that channel (anti-rollback); rollbacks are delivered as new sequences (`REL-006`). | DONE |
| `SEC-056` | P6 | MUST | Signing keys for development environments **MUST** differ from production keys; a production runtime **MUST** reject bundles signed with development keys. | DONE |

### 15.6 On-device protection

| ID | Phase | Priority | Requirement | Status |
|---|---|---|---|---|
| `SEC-070` | P6 | MUST | The `plux_security` package **MUST** detect: root/jailbreak, hooking frameworks (e.g. Frida, Xposed/LSPosed, Substrate), debugger attachment, emulator/simulator, app repackaging (signature mismatch), untrusted installer source, active screen mirroring or recording, overlay (tapjacking) attempts and accessibility services with suspicious capabilities (a common vector for financial malware). | WIP |
| `SEC-071` | P6 | MUST | Each detection **MUST** trigger a policy-defined response — `report`, `warn` (show a message), `degrade` (disable pages or functions requiring `AL3`), or `block` (show a blocking screen) — and be reported to the server, where it lowers the device's assurance level. | WIP |
| `SEC-072` | P6 | MUST | Tokens, keys and secure state **MUST** be stored only in Keystore/Keychain-protected storage; nothing sensitive may be stored in plain shared preferences, files or logs. | WIP |
| `SEC-073` | P6 | MUST | The local database, response cache, outbox, `persisted` state and key-value store **MUST** be encrypted at rest under the `strict` and `maximum` profiles (setting `encryptLocalStores`), with keys wrapped by secure hardware and unwrapped once per launch (ADR-0058). | DONE |
| `SEC-074` | P6 | MUST | Release builds **MUST** contain no Plux dev tooling, verbose logging or source maps; this **MUST** be enforced by compile-time constants and verified by a test inspecting a release build (`DEV-050`). | WIP |
| `SEC-080` | P5 | MUST | Plugins **MUST** only perform operations covered by their declared capabilities (network domains, functions, device APIs such as camera, location, contacts, biometrics, native routes, and on every channel `sms`, `sms.anyRecipient` and `ussd.push`); the host **MUST** approve the capability set per app, and undeclared operations **MUST** be blocked and reported. The approved set is the app document's optional `capabilities`, checked when a release is published; `PluxConfig.allowedCapabilities` lets the host narrow it further at run time. Governance approval of the set arrives with the approval engine in P9 (ADR-0051). | DONE |

### 15.7 Secure UI

| ID | Phase | Priority | Requirement | Status |
|---|---|---|---|---|
| `SEC-090` | P6 | MUST | Secure input widgets **MUST** be provided: `SecureTextField` (no suggestions, autocorrect, clipboard or keyboard learning; obscured), `SecurePinPad` (optional randomised layout, no key-press animation leakage, haptic feedback only) and `OtpInput` (SMS User Consent API on Android, one-time-code autofill on iOS, manual entry, configurable length and alphabet, paste with a format check, and a completion event). | DONE |
| `SEC-091` | P6 | MUST | Pages marked `secure` **MUST** block screenshots and screen recording (Android `FLAG_SECURE`; iOS protection against capture with a covering view when capture is detected) and **MUST** be blurred in the app switcher. | WIP |
| `SEC-092` | P6 | MUST | Fields tagged `sensitive` **MUST** be masked in any display that is not explicitly unmasked by the user, and excluded from telemetry, traces, crash reports and session replay (`SCH-012`). | DONE |
| `SEC-093` | P6 | MUST | Android views on `secure` pages **MUST** filter touches when obscured by overlays. | WIP |
| `SEC-094` | P6 | SHOULD | Secure pages **SHOULD** support an inactivity lock that requires biometric or device-credential re-authentication after a configurable idle time. | DONE |

### 15.8 Server, Studio and API security

| ID | Phase | Priority | Requirement | Status |
|---|---|---|---|---|
| `SEC-100` | P2 | MUST | Studio users **MUST** authenticate via OIDC (any compliant IdP) or built-in accounts with Argon2id password hashing; multi-factor authentication (TOTP or WebAuthn/passkeys) **MUST** be mandatory for roles that can publish, approve, manage keys or manage members. | DONE |
| `SEC-101` | P2 | MUST | Studio **MUST** use a backend-for-frontend: OAuth tokens stay server-side; the browser holds only a `__Host-` prefixed, `HttpOnly`, `Secure`, `SameSite=Strict` session cookie; state-changing requests require a CSRF token; a strict nonce-based Content Security Policy with Trusted Types is enforced. | DONE |
| `SEC-102` | P2 | MUST | Authorisation **MUST** be deny-by-default, evaluated in the service layer for every call against RBAC permissions and resource scope (`GOV-002`), with PostgreSQL row-level security as a second barrier. | DONE |
| `SEC-103` | P9 | MUST | Approving releases, publishing to production, key operations, role changes, secret changes, changes to the gateway's upstreams, trusted user identity providers and configuration values (ADR-0108), and break-glass actions **MUST** require WebAuthn step-up authentication performed within the last 5 minutes. | DONE |
| `SEC-104` | P2 | MUST | All inputs **MUST** be validated with size limits (request body, JSON depth, string length, array length) to prevent resource-exhaustion attacks. | DONE |
| `SEC-105` | P2 | MUST | Every server-side fetch of a user-supplied URL (OpenAPI import, AI providers, function HTTP, webhooks) **MUST** go through an SSRF-safe client that blocks private, link-local and metadata address ranges unless explicitly allowlisted, and re-validates after DNS resolution and redirects. | DONE |
| `SEC-106` | P2 | MUST | Secrets (environment secrets, provider credentials) **MUST** be encrypted with envelope encryption under a KMS key, never returned in full after creation, and accessible only to the components that need them. | DONE |
| `SEC-107` | P2 | MUST | The compiler **MUST** detect secret-like values (API keys, private keys, tokens, by pattern and entropy) in documents and fail publication. | DONE |
| `SEC-108` | P2 | MUST | Containers **MUST** run as non-root on distroless images with a read-only root filesystem, dropped capabilities, and seccomp `RuntimeDefault`. | DONE |
| `SEC-109` | P2 | MUST | The server and Studio **MUST** meet OWASP ASVS 5.0 level 2 and address the OWASP API Security Top 10 (2023), with a checklist and evidence in `docs/security/`. | WIP |
| `SEC-110` | P6 | MAY | If the host switches the request key on, the runtime **MUST** sign the pass of every direct and sealed call with a P-256 key in secure hardware that is not the DPoP key and needs no prompt, and page code **MUST** be able to read only its public key and thumbprint (ADR-0152). | WIP |
| `SEC-111` | P6 | MAY | If the host names the application's session operations, the runtime **MUST** take the token out of their answers, keep it encrypted under a hardware key, renew it before its end, put it only into the pass, and give a plugin only `signedIn`, the role and the named attributes. At the end of a session and at a change of person or role it **MUST** clear state, cache, outbox and stored data of all plugins before the next page (ADR-0152). | WIP |
| `SEC-112` | P6 | MAY | `SecretInput` **MUST** take a secret through a native keypad, seal it natively to a key of the application's key document together with its purpose and the hash of what it is for, and give Dart only the envelope. The secret **MUST NOT** reach Dart memory, state, logs, the clipboard, a screenshot or a foreign keyboard (ADR-0152). | WIP |
| `SEC-113` | P6 | MAY | On request a pass **MUST** state whether a phone call runs, the screen is shared or recorded, and remote control or a foreign overlay is active, each as `yes`, `no` or `unknown` (ADR-0152). | WIP |

### 15.9 Key management

| ID | Phase | Priority | Requirement | Status |
|---|---|---|---|---|
| `SEC-120` | P2 | MUST | All signing and encryption keys **MUST** be accessed through a signing abstraction with backends for PKCS#11 HSMs (through a separate helper process), cloud HSM and KMS products reached through their PKCS#11 libraries (AWS CloudHSM, Google Cloud HSM, Azure Managed HSM), and HashiCorp Vault Transit. File-based keys are allowed only in development (ADR-0060). | DONE |
| `SEC-121` | P6 | MUST | Root keys **MUST** be offline and used only in documented key ceremonies (`docs/runbooks/key-ceremony.md`) with an *m*-of-*n* threshold (2 of 3 by default); online role keys **MUST** be rotatable without an app store release. | DONE |
| `SEC-122` | P6 | MUST | Metadata **MUST** carry algorithm identifiers to allow future algorithm migration (crypto agility), including a path to post-quantum signatures. | DONE |
| `SEC-123` | P7 | MUST | `signing/` **MUST** import externally issued private keys (such as the Apple developer key for the fraud-metric receipt, `SEC-007`) into an imported-key backend; they **MUST** be used only through the signing abstraction and **MUST NOT** leave it in clear (ADR-0065). | DONE |

### 15.10 Audit

| ID | Phase | Priority | Requirement | Status |
|---|---|---|---|---|
| `SEC-140` | P2 | MUST | Every state-changing operation and every security-relevant event **MUST** be recorded in an append-only audit log: actor, action, target, timestamp, source IP, user agent, request ID, and hashes of before and after content. | DONE |
| `SEC-141` | P6 | MUST | Audit entries **MUST** be hash-chained (each entry includes the previous entry's hash), with periodic signed checkpoints, so any deletion or modification is detectable by `plux-server audit verify`. | DONE |
| `SEC-142` | P9 | MUST | Given an app, a device or user identifier, and a timestamp, the server **MUST** reconstruct which release was active, which bundle hashes were loaded, and render the page exactly as the user saw it (from the retained bundle) — "what did the user see". | DONE |
| `SEC-143` | P9 | MUST | Audit logs **MUST** be exportable to SIEMs via syslog (RFC 5424), CEF, OTLP logs and signed webhooks, with configurable retention (default 10 years for production audit data, reflecting financial-sector record-keeping obligations). | DONE |
| `SEC-145` | P6 | SHOULD | An application's independent watch **MUST** be able to read, with a credential that can do nothing else, every manifest and control document signed for an environment, the signed audit checkpoints, at least one each minute while there are entries, and, where the installation publishes them, signed records without a gap of how often each signing key was used (ADR-0155). | DONE |
| `SEC-146` | P6 | SHOULD | An application's owner **MUST** be able to register a public key whose signed order stops the app or a plugin in an environment without a session. An order **MUST** be fresh and work once, and the key **MUST NOT** be able to start anything (ADR-0155). | DONE |

### 15.11 Privacy and data protection

| ID | Phase | Priority | Requirement | Status |
|---|---|---|---|---|
| `SEC-160` | P6 | MUST | Plux **MUST** be designed for compliance with the EU GDPR (DSGVO) and comparable national data-protection laws (§31): data minimisation, purpose limitation, pseudonymous device identifiers, configurable retention, and documented processing activities. | WIP |
| `SEC-161` | P6 | MUST | Telemetry and analytics **MUST** be gated by a host-provided consent state (`setConsent`), with categories (`necessary`, `analytics`, `experiments`, `replay`); only `necessary` operational telemetry is sent without consent, and it contains no personal data. Text channels ask for consent at the first contact (`CHN-021`). | DONE |
| `SEC-162` | P9 | MUST | Administrators **MUST** be able to export and erase all data associated with a device or pseudonymous user ID (data subject requests) and see where personal data is stored. | DONE |
| `SEC-163` | P9 | MUST | By default no data **MUST** leave a self-hosted installation except calls the customer configures (attestation verification, AI provider, push, webhooks); a documented egress list **MUST** be maintained (`DEP-040`). | DONE |

### 15.12 Security profiles

Security profiles bundle settings so that operators do not need to understand fifty switches. Each profile maps to an OWASP MASVS verification level, so the choice is easy to explain to auditors. Profiles are chosen per app and environment and can be tightened, never loosened, per plugin or page — or by an operator (`SEC-182`). Every setting, its unit, bounds, preset per profile and whether it travels to the device is defined in `schema/security/settings.json`; the rows below marked with a setting key are configurable.

| Setting | `standard` (MASVS L1) | `strict` (MASVS L2) | `maximum` (MASVS L2 + R) |
|---|---|---|---|
| DPoP on all requests | ✔ | ✔ | ✔ |
| Minimum assurance for sync (`minAssuranceForSync`) | AL0 | AL1 | AL2 |
| Default `requiresAssurance` for functions (`defaultFunctionAssurance`) | AL1 | AL2 | AL3 |
| Attestation outage (`attestationOutageGrace`) | grace 24 h | grace 1 h | fail closed |
| Server certificate pinning | ✔ | ✔ | ✔ |
| Confidential (encrypted) bundles (`confidentialBundles`) | – | optional | ✔ |
| Encrypted local DB, cache, outbox, `persisted` state, key-value store (`encryptLocalStores`) | optional | ✔ | ✔ |
| RASP response for root/hooking (`raspRootHookingResponse`) | report | degrade | block |
| Screenshot blocking (`screenshotBlockingDefault`) | per page | per page | default on |
| Session replay | opt-in | off | off (cannot enable) |
| Publish approvals, production (`publishApprovals`) | 1 | 2 (four-eyes) | 2 from distinct teams + compliance |
| Accessibility errors block publish (`accessibilityBlocksPublish`) | – | ✔ | ✔ |
| Plux tests and goldens required for release (`requiredTests`, `TST-005`) | – | optional | ✔ |
| Experiment launch approval (`experimentApproval`) | – | – | experiments on `secure` pages or money flows (`ABT-007`) |
| Device-placed functions | ✔ | ✔ | disabled by default |
| Software DPoP keys (`allowSoftwareKeys`, `SEC-001`) | accepted, capped at AL1 | refused | refused |
| Direct data-source calls (`allowDirectDataSources`, `SEC-030`) | allowed | allowed | refused |
| Weakest way of a call (`minimumTransport`, `SEC-033`) | `mapped` | `mapped` | `mapped` |
| Play Integrity verdict for AL2 (`androidDeviceVerdictAL2`) | `MEETS_BASIC_INTEGRITY` | `MEETS_DEVICE_INTEGRITY` | `MEETS_DEVICE_INTEGRITY` |
| Play Integrity on every Android refresh (`androidRefreshRequiresIntegrity`) | – | – | – |
| Re-attestation interval (`reattestationInterval`) | 24 h | 24 h | 24 h |
| Replay-cache outage (`replayCacheFallback`) | in-memory, narrower window | in-memory, narrower window | fail closed |
| Inactivity lock on secure pages (`inactivityLock`, `inactivityLockTimeout`) | – | 5 min | 2 min |

| ID | Phase | Priority | Requirement | Status |
|---|---|---|---|---|
| `SEC-180` | P6 | MUST | The profiles above **MUST** be implemented as presets; every setting **MUST** be visible in the effective configuration of each release, through the API, the CLI and the release's metadata (P6), and in Studio (P11). | DONE |
| `SEC-181` | P6 | MUST | A plugin or page **MUST** be able to tighten, but never loosen, the app's effective security settings. | DONE |
| `SEC-182` | P6 | MUST | Every security setting **MUST** have a built-in default on the device and the server, generated from one source (`schema/security/settings.json`). Operators **MUST** be able to change settings per app and environment, within each setting's hard bounds and only tightening the profile's preset (`PLX-6041`). Changes **MUST** reach the device on the manifest request it already makes, as an RFC 7396 merge patch from the version it holds, bound to the signed manifest by a hash (`PLX-6040`); nothing is sent when nothing changed, and server-only settings never travel to the device (ADR-0053). | DONE |

### 15.13 Security verification

| ID | Phase | Priority | Requirement | Status |
|---|---|---|---|---|
| `SEC-190` | P6 | MUST | The mobile runtime **MUST** be tested against the OWASP MASTG test cases applicable to MASVS L2 and MASVS-RESILIENCE, with results recorded per release. | WIP |
| `SEC-191` | P12 | MUST | An independent penetration test of the server, Studio and runtime **MUST** be completed before Plux 1.0, with findings tracked to closure. *Note: moved to P12, before Plux 1.0 (ADR-0072).* | SPEC |
| `SEC-192` | P0 | MUST | `SECURITY.md` **MUST** define a coordinated vulnerability disclosure process with a response SLA. | DONE |

---
## 16. Plux Functions — the Compute Layer

Declarative actions and PXL bindings cover UI logic. Business logic that needs real computation — a loan amortisation schedule, a fee engine, an eligibility check, a price calculation, data aggregation — runs as **Plux Functions**: **unrestricted Rust**, written in Studio or in a repository, using the full standard library and any crate declared in `Cargo.toml` that compiles for `wasm32-wasip1`. The only restrictions come from the sandbox, not from a limited library.

Functions are compiled to WebAssembly (ADR-0011) for two reasons:

1. **Isolation without containers.** A native binary cannot be sandboxed inside a host process (a dynamically loaded library cannot be unloaded and gives no memory isolation), and running each function as its own process or container costs hundreds of milliseconds per cold start and makes tenant isolation and resource limits harder. WebAssembly gives memory-safe isolation, deny-by-default capabilities, millisecond instantiation and hard CPU and memory limits in one process.
2. **One artifact, two placements.** The same compiled module runs on the server or on the device.

Each function declares exactly one **placement**:

| Placement | Runs in | Use for | Trust |
|---|---|---|---|
| `server` | `fnrunner` role on `wazero` | Trusted results, secrets, calls to external APIs, anything the backend must rely on | Results are authoritative |
| `device` | Sandboxed WebAssembly interpreter (WAMR) inside the runtime | Offline and low-latency logic: live calculators, previews, validation, formatting | Results are for display only; the server never trusts them |

```rust
// functions/loan/src/lib.rs
use plux_fn::{BusinessError, DeviceContext};
use rust_decimal::Decimal;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Deserialize, JsonSchema)]
struct Input {
    principal: Decimal,
    annual_rate: Decimal,
    months: u32,
}

#[derive(Serialize, JsonSchema)]
struct Output {
    monthly_payment: Decimal,
    schedule: Vec<Installment>,
}

fn calculate_schedule(ctx: &DeviceContext, input: Input) -> Result<Output, BusinessError> {
    // Any Rust code: the standard library, rust_decimal, other crates…
    amortise(ctx, input.principal, input.annual_rate, input.months)
}

plux_fn::function!(calculate_schedule);
```

```json
{
  "name": "loan.calculateSchedule",
  "placement": "device"
}
```

### 16.1 Authoring and build

| ID | Phase | Priority | Requirement | Status |
|---|---|---|---|---|
| `FN-001` | P7 | MUST | Functions **MUST** be written in Rust and compiled to WebAssembly for the `wasm32-wasip1` target with a toolchain pinned per release (Rust 1.97.0), and post-processed with `wasm-opt` (Binaryen, pinned) to reduce size (ADR-0011). | DONE |
| `FN-002` | P7 | MUST | The SDK crate `plux-fn` (`github.com/nightCode42/plux3/sdk/fn`) **MUST** be **interface-only**: a typed handler signature and a context exposing logging, verified user claims (`SEC-026`, server placement), device assurance level, app and environment IDs, environment variables, named secrets (server placement), a per-app key-value store, an HTTP client routed through the host (server placement), a clock and input/output schema declaration. The device and server context types differ, so a device handler cannot reach server-only capabilities at compile time. It **MUST NOT** restrict which crates a function may use. | DONE |
| `FN-003` | P7 | MUST | Functions **MUST** be able to use any standard-library item and any crate declared in `Cargo.toml` that compiles for `wasm32-wasip1`; dependencies travel as the `.crate` archives crates.io publishes, each checked against the SHA-256 the required lock file records and stored once per organisation, the builder makes the vendored tree from them, and the lock file and every dependency's verified checksum are recorded in the function's provenance (ADR-0105). | DONE |
| `FN-004` | P7 | MUST | Input and output schemas **MUST** be derived from the Rust types (`schemars`) at build time and published with the function, so that Studio binds inputs and outputs with type checking and the compiler validates `invokeFunction` steps (`ACT-001`). | DONE |
| `FN-005` | P7 | MUST | Builds **MUST** record provenance: source hash, dependency list, toolchain version, build time and builder identity; artifacts are signed. | DONE |
| `FN-006` | P7 | MUST | Function versions **MUST** be immutable and numbered per function across the app, so one number names one signed build in every environment; aliases (e.g. `@prod`, `@stable`) **MAY** point to versions, per environment. A version **MUST** reach another environment only by promotion, which copies it without a rebuild. App releases **MUST** capture the resolved version of every referenced function, so a release's behaviour is reproducible, and promoting a release to an environment **MUST** be refused unless every function version it pins was promoted there first. | DONE |
| `FN-007` | P7 | MUST | Deploying a function to production **MUST** go through the approval engine (`GOV-020`, P9). Until that engine exists, it **MUST** require a dedicated RBAC permission with step-up authentication (the stand-in already used for release promotion); P9 replaces the stand-in. | DONE |
| `FN-008` | P7 | MUST | Each function **MUST** declare exactly one placement, `server` or `device`; the compiler **MUST** reject device-placed functions that request server-only capabilities (secrets, HTTP, user claims). | DONE |
| `FN-009` | P7 | MUST | Only artifacts built by the `builder` role and signed with the function-artifact key **MUST** be deployable; `fnrunner` **MUST** verify the signature before it compiles a module. | DONE |
| `FN-016` | P7 | MUST | The `builder` role **MUST** build with the pinned toolchain and `wasm-opt`, from vendored sources only (`--locked --offline`), with no network and bounded CPU, memory and time, each build in a private view of the filesystem — the toolchain read-only, its own scratch directory writable, a `/proc` of its own PID namespace — restricted to the same by Landlock and holding no capabilities, so that it can neither read nor change another build's files or processes, and refusing to build where the machine cannot provide this (ADR-0106) — except that the builds of one organisation share one cache of the crates.io dependencies they compiled, which no other organisation's build can see and from which no function's own compilation is ever reused (ADR-0107); build scripts and procedural macros run only from an allowlist that pins each crate version to the SHA-256 of its published crates.io archive, and only from crates.io (ADR-0105). It holds no database credentials and no signing keys (L-4). | DONE |
| `FN-017` | P7 | MUST | The `egress` role **MUST** be a standard-library forward proxy (HTTP and `CONNECT`) and the only route out of `fnrunner`, enforcing the function's domain allowlist and the gateway's private-address refusals. | DONE |
| `FN-018` | P7 | MUST | The server key-value store **MUST** be PostgreSQL with one namespace per app, environment and function, under row-level security and bounded by limits from the registry (`function.kv*`); `fnrunner` **MUST** reach it only through host calls served by `api`. Device functions use the plugin's key-value namespace. | DONE |
| `FN-019` | P7 | MUST | Function builds **MUST** be reproducible: the same source, lock file and toolchain give a byte-identical module (`CMP-002`, `CI-006`). | DONE |

### 16.2 Execution and isolation

| ID | Phase | Priority | Requirement | Status |
|---|---|---|---|---|
| `FN-010` | P7 | MUST | Server-placed functions **MUST** execute on `wazero`, with modules compiled ahead of time at deploy and cached, and a fresh instance (fresh linear memory) per invocation, so no state leaks between invocations or tenants. | DONE |
| `FN-011` | P7 | MUST | Each invocation **MUST** be bounded by wall time (default 2 s, max 30 s), memory (default 64 MiB, max 512 MiB), output size (default 1 MiB), outbound HTTP calls (default 10) and nested function calls (depth ≤ 3), within the limits framework (§30.4; registry keys `function.*`). | DONE |
| `FN-012` | P7 | MUST | Capabilities **MUST** be deny-by-default and granted by declaration: HTTP to allowlisted domains, the app's key-value namespace, named secrets and other functions. There is no filesystem, raw socket, process or environment access. | DONE |
| `FN-013` | P7 | MUST | The `fnrunner` role **MUST** hold no database credentials and no signing keys, and **MUST** reach the network only through the `egress` role, which enforces each function's allowlist (layering rule L-4). | DONE |
| `FN-014` | P7 | MAY | Server functions declared `pure` **MAY** have results cached by input hash for a declared TTL. | SPEC |
| `FN-015` | P7 | MUST | The host ABI between the function hosts (server and device) and function modules **MUST** be language-neutral (no language-specific types at the boundary), versioned, identical for both placements, and documented in `docs/functions/abi.md` (ADR-0062). | DONE |

### 16.3 Device placement

| ID | Phase | Priority | Requirement | Status |
|---|---|---|---|---|
| `FN-050` | P7 | MUST | Device-placed functions **MUST** run in WAMR in interpreter mode, embedded through FFI in the optional package `plux_functions` (`RT-060`); `wasmi` is the measured alternative (ADR-0011). Modules are never compiled to native code on the device, consistent with store policies (`SEC-054`). | DONE |
| `FN-051` | P7 | MUST | Device-placed modules **MUST** be delivered inside the plugin bundle, signed and verified like every other section (`SEC-052`), and all device functions of a plugin **MUST** be compiled into one module to share runtime overhead. | DONE |
| `FN-052` | P7 | MUST | Device-placed functions **MUST** have no network, no secrets and no access to device APIs; they receive only their declared input and the capabilities `log`, `clock` and the plugin's key-value namespace. | DONE |
| `FN-053` | P7 | MUST | Device invocations **MUST** run off the UI isolate with the same time and memory limits as server functions (device defaults: 500 ms, 32 MiB) and **MUST** be cancellable. | DONE |
| `FN-054` | P7 | MUST | Results of device-placed functions **MUST NOT** be accepted by the server as evidence for any decision; flows that need a trusted result call a server-placed function (which may run the same code). | DONE |
| `FN-055` | P7 | MUST | Device placement **MUST** be disabled by default under the `maximum` security profile (security setting `deviceFunctions`) and enableable per function; until the approval engine (`GOV-020`, P9) exists, enabling it requires a dedicated RBAC permission with step-up authentication, and P9 replaces that stand-in with approval. | DONE |
| `FN-056` | P7 | MUST | Device module size **MUST** be governed by the limits framework (default 4 MiB per plugin module), and a typical calculation (≤ 10,000 arithmetic operations) **MUST** complete in ≤ 20 ms p95 on the mid-tier reference device. | WIP |

### 16.4 Server invocation

| ID | Phase | Priority | Requirement | Status |
|---|---|---|---|---|
| `FN-020` | P7 | MUST | Devices **MUST** invoke server functions through `FunctionService.Invoke` with DPoP and a valid access token; the server **MUST** enforce the function's required assurance level and, where declared, a fresh App Attest assertion or Play Integrity request binding (`SEC-004`, `SEC-003`) and SCA signature (`SEC-027`). | DONE |
| `FN-021` | P7 | MUST | Invocations **MUST** accept an idempotency key; retries with the same key **MUST** return the same result without re-execution for 24 h. | DONE |
| `FN-022` | P7 | MUST | Errors **MUST** distinguish **business errors** (declared by the function with a code and a localisable message key, surfaced to action graphs) from **system errors** (timeouts, limits, crashes), which are reported and shown generically. | DONE |
| `FN-023` | P7 | MUST | Warm invocation overhead **MUST** be ≤ 1 ms p99 and first invocation after deploy — after the deploy-time compile on `fnrunner` — ≤ 50 ms p99 on the CI reference runner (as `CMP-050`), excluding the function's own work. | DONE |
| `FN-024` | P7 | MUST | Rate limits and quotas **MUST** apply per function, per app and per device. | DONE |
| `FN-025` | P9 | SHOULD | Server functions **SHOULD** also be triggerable by schedules (cron) and by signed inbound webhooks (e.g. payment provider callbacks, `PAY-006`). | DONE |

### 16.5 Testing and operations

| ID | Phase | Priority | Requirement | Status |
|---|---|---|---|---|
| `FN-030` | P7 | MUST | `plux fn test` **MUST** run the function's Rust unit tests natively (`cargo test`) and then run the same test cases against the compiled WASM module — on `wazero` and, for device-placed functions, on an interpreter: the CLI uses `wazero`'s interpreter as the stand-in for the device engine, which the shared ABI conformance vectors keep equivalent (`FN-015`) — failing if results differ. | DONE |
| `FN-031` | P7 | MUST | Test cases (input → expected output or error) **MUST** be storable with the function and runnable in CI and by `plux fn test`; a function with failing tests **MUST NOT** be deployable to production. | DONE |
| `FN-032` | P7 | MUST | Per-function metrics (invocations, errors by kind, latency percentiles, memory peak, cache hits) and logs **MUST** be available through the API, the CLI and Prometheus; server invocation traces **MUST** link to the calling device request. | DONE |
| `FN-033` | P11 | MUST | Studio **MUST** provide a Rust editor (Monaco) with `rust-analyzer`-backed completion, diagnostics and formatting (served through a language-server bridge in the `worker`), starter templates (loan schedule, fee calculator, eligibility, currency conversion), dependency management and a test runner. | DONE |
| `FN-034` | P11 | MUST | Stored test cases **MUST** be runnable in Studio (split from `FN-031`). | DONE |
| `FN-035` | P11 | MUST | Per-function metrics and logs **MUST** be shown in Studio (split from `FN-032`). | DONE |
| `FN-036` | P10 | MUST | Device invocations **MUST** appear in dev-session traces (`DEV-020`; split from `FN-032`). | DONE |
| `FN-040` | P15 | MAY | Go and other languages that compile to WASM **MAY** be supported later, using the language-neutral ABI of `FN-015`. | SPEC |

---

## 17. Localisation and Accessibility

### 17.1 Localisation

**Locale data.** Plural rules, number, currency and date formats and calendar names come from a pinned CLDR release (`cldr-json`), reduced by a generator in `tools/` to one committed file per locale for every locale CLDR rates at `modern` coverage. The compiler places the data of an app's supported locales in its app bundle, beside the messages; the runtime carries only the formatting engines. Flutter's own widget strings (Material, Cupertino, Widgets) come the same way from the pinned Flutter SDK's ARB files, so no locale needs `flutter_localizations` ([ADR-0066](adr/0066-localisation-engine.md)).

**Calendars.** Gregorian, Ethiopian, Islamic Umm al-Qura and Persian share one calendar-system interface in Go and Dart, converting through the Julian day number and checked against shared vectors ([ADR-0067](adr/0067-calendar-systems.md)).

| ID | Phase | Priority | Requirement | Status |
|---|---|---|---|---|
| `I18N-001` | P8 | MUST | Translatable text **MUST** use ICU MessageFormat — `plural` with `offset` and exact (`=n`) matches, `selectordinal`, `select` (gender is a `select` on a gender argument), and `number`, `date` and `time` arguments with CLDR styles and skeletons — and every message **MUST** be validated at publish against its key's declared arguments; plural rules, number, date, time and currency formats **MUST** come from CLDR ([ADR-0066](adr/0066-localisation-engine.md)). | DONE |
| `I18N-002` | P8 | MUST | Launch locales **MUST** be English (`en`), German (`de-DE`), Arabic (`ar`, proving right-to-left layout) and Amharic (`am-ET`, proving a non-Latin script and a non-Gregorian calendar). Any locale in the pinned CLDR data **MUST** be addable without code changes; the data covers every locale CLDR rates at `modern` coverage and grows by regenerating it (§17.1). | DONE |
| `I18N-003` | P8 | MUST | Date display and date pickers **MUST** support **non-Gregorian calendars** alongside the Gregorian calendar (per-app and per-field choice, with conversion) through a calendar-system interface; the Ethiopian, Islamic Umm al-Qura (1300–1600 AH from a pinned table, tabular Islamic arithmetic outside it) and Persian calendars **MUST** ship at launch, and further systems **SHOULD** follow. Latin digits are the default; native numerals **MAY** be rendered where configured ([ADR-0067](adr/0067-calendar-systems.md)). | DONE |
| `I18N-004` | P8 | MUST | Layouts **MUST** mirror automatically for RTL locales; nodes **MAY** override directionality (e.g. for phone numbers and IBANs). | DONE |
| `I18N-005` | P8 | MUST | The runtime **MUST** follow the host's locale by default and switch locale at runtime without restart. | DONE |
| `I18N-006` | P8 | MUST | Missing translations **MUST** fall back along a chain (e.g. `de-AT` → `de` → app default locale) and be reported in development builds and in telemetry as the sampled `l10n_missing` event (Appendix G.2); the key itself is never shown to end users in release builds. | DONE |
| `I18N-007` | P8 | MUST | Text props authored in Studio **MUST** be extracted to translation keys automatically; keys are referenced by ID; unused keys are detected; per-key metadata includes description, screenshot context (captured from the canvas) and maximum length. | DONE |
| `I18N-008` | P8 | MUST | Translation workflow **MUST** track per-locale status (`new`, `translated`, `reviewed`, `approved`) in the translations document, support a translator role (`translations.edit`; approving needs `translations.approve`) editing under a lock per locale separate from the app-level lock of `SRV-042`, and optionally require approval before a release uses a translation (`localisation.requireApprovedTranslations`: unapproved translations are left out and fall back, and the release's localisation report lists them) ([ADR-0068](adr/0068-translation-workflow.md)). | DONE |
| `I18N-009` | P8 | MUST | Translations **MUST** be importable and exportable as XLIFF 2.0, ARB, JSON and CSV. | DONE |
| `I18N-010` | P8 | MUST | Studio **MUST** offer pseudo-localisation (accented, expanded by 30–40%, RTL pseudo-locale) to find truncation and hard-coded text before translation. | DONE |
| `I18N-011` | P8 | MUST | Money **MUST** format per locale and currency (e.g. `EUR` as "1.234,56 €" in German, `USD` as "$1,234.56" in US English). | DONE |
| `I18N-012` | P8 | SHOULD | Assets and layout props **SHOULD** be overridable per locale (images with text, longer labels). | DONE |
| `I18N-013` | P12 | SHOULD | AI-assisted translation suggestions **SHOULD** be offered with an org glossary and a "do not translate" list (`AI-030`). | SPEC |

### 17.2 Accessibility

Plux targets **WCAG 2.2 level AA** and the harmonised European standard **EN 301 549**, which underpins the **European Accessibility Act** obligations for consumer financial and e-commerce services in the EU.

| ID | Phase | Priority | Requirement | Status |
|---|---|---|---|---|
| `A11Y-001` | P8 | MUST | Every Layer 1 and Layer 2 widget **MUST** expose correct semantics (role, label, value, state, actions) to TalkBack and VoiceOver. | DONE |
| `A11Y-002` | P8 | MUST | The compiler **MUST** require an accessible name for every interactive node (explicit or derived from visible text) and an alternative text or `decorative` flag for every image; violations are errors under the `strict` and `maximum` profiles and warnings otherwise. With `accessibilityBlocksPublish` (on under `strict` and `maximum`), an unwaived accessibility error refuses the publish (`PLX-3060`, [ADR-0069](adr/0069-accessibility-checks-and-report.md)). | DONE |
| `A11Y-003` | P8 | MUST | The compiler **MUST** check text/background contrast from theme tokens (4.5:1 for normal text, 3:1 for large text and UI components) in light, dark and high-contrast themes, with `A11Y-002`'s severity; colours unknown before run time are reported as not checked. | DONE |
| `A11Y-004` | P8 | MUST | Touch targets **MUST** be at least 48 × 48 dp on Android and 44 × 44 pt on iOS; smaller fixed targets produce diagnostics with `A11Y-002`'s severity (below 44 × 44 always, below 48 × 48 when the release targets Android). | DONE |
| `A11Y-005` | P8 | MUST | Pages **MUST** remain usable at 200% text scale; the Dev app and Studio **MUST** provide a text-scale preview, and the compiler **SHOULD** flag fixed-height containers holding text. | DONE |
| `A11Y-006` | P8 | MUST | Documents **MUST** support explicit focus order, semantic grouping, headings and live-region announcements for dynamic content (errors, status changes). | DONE |
| `A11Y-007` | P8 | MUST | The runtime **MUST** honour reduce motion, bold text, high contrast and screen-reader-active settings. | DONE |
| `A11Y-008` | P8 | MUST | Each release **MUST** produce an accessibility report (checks run, violations, waivers with justification), exportable as JSON and HTML through the API and the CLI for compliance documentation. A waiver names one check and carries a justification; under `maximum` it needs the `a11y.waive` permission. | DONE |

---

## 18. Governance, Rollouts and Experiments

### 18.1 Organisations, identity and roles

| ID | Phase | Priority | Requirement | Status |
|---|---|---|---|---|
| `GOV-001` | P2 | MUST | The hierarchy **MUST** be Installation → Organization → Teams, with apps owned by an organization and access granted to teams or users per app. | DONE |
| `GOV-002` | P9 | MUST | Predefined roles **MUST** include Owner, Admin, Release Manager, Developer, Designer, Translator, Reviewer, Compliance Officer, Auditor (read-only including audit log) and Viewer. Custom roles **MUST** be composable from a documented permission catalogue (e.g. `plugin.edit`, `release.publish:production`, `approval.grant`, `function.deploy`, `secrets.manage`, `keys.manage`, `members.manage`, `audit.read`). The catalogue **MUST** be fine-grained per feature and grouped as area → feature → action; each entry **MUST** state its area, feature, action, description and whether it can be scoped by app or environment, and a feature's permissions are added in the phase that builds the feature (ADR-0086). The Translator role and the `translations.edit` and `translations.approve` permissions exist from P8 (ADR-0068). Every Studio command **MUST** map to the server permission that guards its RPC; a command no permission covers gets a new permission with its server check in the same change, and an interface-only switch is a setting, not a permission (ADR-0073 Revision). The Studio library adds `library.manage` (manage the organisation's templates and components) and `library.publish` (publish a template or component version to the organisation library) (ADR-0098). | DONE |
| `GOV-003` | P9 | MUST | Permissions **MUST** be scopable by environment (e.g. publish to staging but not production) and by app. Every Studio command maps to the server permission that guards its RPC, and a command no permission covers gets a new permission with its server check in the same change; interface-only switches are settings, not permissions (ADR-0073 Revision). | DONE |
| `GOV-004` | P9 | MUST | Single sign-on **MUST** support OIDC and SAML 2.0, with group-to-role mapping and just-in-time provisioning; SCIM 2.0 **MUST** support provisioning and deprovisioning of users and groups. | DONE |
| `GOV-005` | P9 | MUST | Administrators **MUST** be able to view and revoke active sessions and tokens and set session idle and absolute timeouts. | DONE |
| `GOV-006` | P9 | MUST | **Restriction policies** **MUST** be ceilings that remove permissions whatever the grants say; a restriction always wins over a grant. The Owner sets restrictions for the organisation; Admins set them for a team or a person, optionally scoped to an app and an environment, naming permissions or wildcards over the catalogue's areas and features (`GOV-002`). Effective permissions **MUST** be the grants minus every restriction that applies (organisation, team, person), evaluated deny-by-default in the service layer (`SEC-102`); a restriction on a whole app **MUST** also be enforced by PostgreSQL row-level security. A restriction **MUST NOT** remove the last Owner's ability to manage members, roles and restrictions; nobody may restrict a permission or scope they do not hold; break-glass (`GOV-024`) does not override a restriction. Changing a restriction requires step-up (`SEC-103`), restriction counts come from the limits registry (`LIM-001`), and every change to grants, roles or restrictions and every refused lockout **MUST** be audited (ADR-0086). | DONE |
| `GOV-007` | P9 | MUST | The server **MUST** return a person's effective permissions for an (organisation, app, environment) as one compact, versioned set, and **MUST** push a change notice to connected clients when grants, roles or restrictions change, so that they refetch without polling. An **explain** call **MUST** say why a person can or cannot perform an action, naming the grant or restriction responsible, and **MUST** be able to evaluate a proposed grant or restriction change without saving it. Anyone may explain their own access; explaining or simulating another person's needs `members.manage`; both calls are rate-limited (ADR-0086). | DONE |

### 18.2 Approval engine

Approvals are generic: the same engine governs publishing, function deployment, key rotation, secret and role changes, experiment launches on regulated flows and kill-switch changes.

**Default policies per security profile.** A new app starts with the approval policy of its security profile (§15.12), stored as an ordinary policy document that the organisation can tighten. `maximum` requires four-eyes approval on production publish, function deployment, device-function enablement, security-configuration change, accessibility waiver and golden approval, and requires the Plux tests and goldens of `TST-005` to pass. `standard` requires one approver for production publish. A `development` environment has no default approval. Break-glass (`GOV-024`) needs a written justification and opens a post-hoc review due within a configurable time, 24 hours by default in every profile; an overdue review raises `PLX-8006`.

| ID | Phase | Priority | Requirement | Status |
|---|---|---|---|---|
| `GOV-020` | P9 | MUST | Approval **policies** **MUST** be declarative (stored as documents, editable in Studio, exportable) and match on resource type, environment, action and risk attributes (e.g. "touches a page marked `secure`", "changes a function used by a payment flow"). | DONE |
| `GOV-021` | P9 | MUST | A policy **MUST** be able to require: a number of approvers; approver roles; approvers distinct from the author (**four-eyes**); approvers from distinct teams; named approvers (e.g. compliance); sequential stages or parallel approval; and an expiry. | DONE |
| `GOV-022` | P9 | MUST | An approval **MUST** be bound to the content hash of the artifact it approves (release, function version, policy change). Any change to the artifact **MUST** invalidate existing approvals. | DONE |
| `GOV-023` | P9 | MUST | Approvers **MUST** see the visual diff, JSON diff, validation and accessibility reports, affected install base, changelog and risk summary before deciding, and **MUST** confirm with WebAuthn step-up (`SEC-103`). Each approval is a signed, audited record. | WIP |
| `GOV-024` | P9 | MUST | **Break-glass** **MUST** allow designated roles to perform emergency actions (kill switch, rollback, disabling a function) without prior approval, requiring a written justification, alerting approvers immediately, and opening a mandatory post-hoc review due within a configurable time (default 24 h). | DONE |
| `GOV-025` | P9 | MUST | **Change freezes** **MUST** block production changes during configured windows (e.g. month-end close), overridable only by break-glass. | DONE |
| `GOV-026` | P9 | MUST | Compliance reports **MUST** list, for a period, every production change with author, approvers, timestamps, content hashes and evidence, exportable as signed JSON and PDF. | DONE |

### 18.3 Environments, GitOps and licensing

| ID | Phase | Priority | Requirement | Status |
|---|---|---|---|---|
| `GOV-010` | P2 | MUST | Apps **MUST** have environments (default development, staging, production; custom allowed) with their own variables, secrets, data source URLs, signing keys and device registrations. | DONE |
| `GOV-011` | P9 | SHOULD | Each app **SHOULD** be exportable to a Git repository in the file layout of `SCH-006` on every publish (for review and audit), and **MAY** be imported from Git through the CLI for teams that prefer docs-as-code. | DONE |
| `GOV-030` | P9 | MUST | Self-hosted installations **MUST** validate a signed, offline license file (organisation, limits, features, expiry, grace period) without calling home. | DONE |
| `GOV-031` | P2 | MUST | Deleted apps, plugins and pages **MUST** go to a trash with 30-day restore before permanent deletion, except where retention rules require longer. | DONE |

### 18.4 Rollouts and kill switch

| ID | Phase | Priority | Requirement | Status |
|---|---|---|---|---|
| `REL-050` | P9 | MUST | A release rollout **MUST** support a percentage of devices, with deterministic bucketing by `hash(deviceId or userId, rolloutId)` so a device stays in its bucket as the percentage grows. | DONE |
| `REL-051` | P9 | MUST | Targeting rules **MUST** support app build, runtime version, OS and version, device class, locale, country/region, channel, user attributes from `setUserContext`, named segments and explicit allow/deny lists of devices (for internal testers). | DONE |
| `REL-052` | P9 | MUST | Rollouts **MUST** support scheduled start, scheduled stages (e.g. 1% → 10% → 50% → 100% with durations) and scheduled end (auto-revert to the previous release), for campaigns. | DONE |
| `REL-053` | P9 | MUST | Rollouts **MUST** support **health gates**: automatic pause or rollback when crash-free sessions, Plux error rate, action error rate, function error rate or a custom metric regresses beyond thresholds compared with the previous release. | DONE |
| `REL-060` | P9 | MUST | A **kill switch** **MUST** be able to disable a plugin, a page, an action graph, a data source or a function, per environment and targeting rule, delivered through the control document (`SYN-060`); disabled plugins and pages show their fallback (`RT-022`). | DONE |
| `REL-070` | P9 | MUST | A release **MAY** be marked **mandatory**; devices **MUST** then activate it before showing any Plux page again (e.g. to remove a vulnerable flow), showing a host-customisable update screen while syncing. | DONE |

### 18.5 Experiments and feature flags

| ID | Phase | Priority | Requirement | Status |
|---|---|---|---|---|
| `ABT-001` | P9 | MUST | Experiments **MUST** be definable on a page, a component subtree, a prop value, a flow or a whole plugin version, with a control and one or more variants, allocation percentages, targeting (`REL-051`), schedule, primary metric, guardrail metrics and minimum sample size. | DONE |
| `ABT-002` | P9 | MUST | Variants **MUST** be compiled into the release so no extra download is needed; assignment **MUST** be deterministic and sticky; an **exposure** event **MUST** be recorded only when a variant is actually rendered. | DONE |
| `ABT-003` | P9 | MUST | Analysis **MUST** report effect sizes with confidence intervals using a method that is valid under continuous monitoring (sequential testing), **MUST** detect sample ratio mismatch, and **SHOULD** support variance reduction (CUPED). | DONE |
| `ABT-004` | P9 | MUST | Mutually exclusive experiment layers and global holdouts **MUST** be supported. | DONE |
| `ABT-005` | P9 | MUST | Promoting a winning variant **MUST** create a release in which the winner is the default and the experiment code paths are removed. | DONE |
| `ABT-006` | P9 | MUST | Typed **feature flags** (bool, number, string, JSON) with per-segment values **MUST** be available in PXL as `flags.<key>` and to the host through generated accessors, updated through the control document without a new release. | DONE |
| `ABT-007` | P9 | MUST | Experiments touching pages marked `secure` or flows involving money **MUST** require approval under the `maximum` profile. | DONE |

---

## 19. Observability and Analytics

### 19.1 Platform observability

| ID | Phase | Priority | Requirement | Status |
|---|---|---|---|---|
| `OBS-001` | P2 | MUST | The server **MUST** emit OpenTelemetry traces for every request and job, propagating W3C Trace Context from Studio, the CLI and devices through `api`, `worker` and `fnrunner`. | DONE |
| `OBS-002` | P2 | MUST | The server **MUST** expose Prometheus metrics as catalogued in Appendix G, with bounded label cardinality. | DONE |
| `OBS-003` | P2 | MUST | Logs **MUST** be structured JSON (`log/slog`) with request ID, trace ID, org and app IDs where applicable, and **MUST** redact secrets, tokens and sensitive fields. | DONE |
| `OBS-004` | P9 | MUST | Grafana dashboards, Prometheus alert rules and runbooks for each alert **MUST** ship in `deploy/`. | DONE |
| `OBS-005` | P9 | MUST | Service level objectives **MUST** be defined and measured: manifest endpoint availability 99.95%, function invocation success 99.9% (excluding business errors), publish job success 99.5%, control-document propagation ≤ 60 s p95. | DONE |

### 19.2 Runtime telemetry and analytics

| ID | Phase | Priority | Requirement | Status |
|---|---|---|---|---|
| `ANL-001` | P3 | MUST | The runtime **MUST** emit events for screen views, action runs and errors, data-source calls (timing and status only, never payloads), render performance (build time, first frame, janky frames), sync results, function calls, experiment exposures, RASP detections and custom `trackEvent` calls (Appendix G). Text channels emit the same events, tagged with the channel (`CHN-022`). | DONE |
| `ANL-002` | P3 | MUST | Events **MUST** be batched, compressed, buffered offline with a bounded size, sent with DPoP, and **MUST** cost less than 1% of battery and less than 100 KiB per day of data for a typical user (measured on reference devices). The device budgets do not apply to text channels. | WIP |
| `ANL-003` | P3 | MUST | Telemetry **MUST** respect consent (`SEC-161`), support sampling per event type, and strip sensitive fields. | DONE |
| `ANL-010` | P9 | MUST | Analytics storage **MUST** be pluggable: PostgreSQL by default (time-partitioned event tables with pre-computed rollups) and ClickHouse as the supported alternative, with documented guidance to switch at around 10 million events per day or 1 million active devices. | DONE |
| `ANL-011` | P9 | MUST | Events **MUST** be exportable via OTLP, signed webhooks and periodic Parquet files to object storage, so customers can use their own analytics stack. | DONE |
| `ANL-020` | P9 | MUST | Dashboards **MUST** include: organisation overview; app overview (active devices, sessions, release adoption over time); page and plugin usage; funnels defined from page sequences or events; crash-free sessions and error rates per release, plugin and page; performance (build time and jank percentiles by device class); sync health (success, bytes, delta ratio); function health; security (attestation failures, DPoP rejections, RASP detections by type, assurance-level distribution); experiment results. | DONE |
| `ANL-030` | P9 | MUST | Alerts **MUST** be configurable on any dashboard metric and routed to notification channels (`SRV-062`). | DONE |
| `ANL-040` | P9 | MUST | Errors and crashes **MUST** be grouped by fingerprint and symbolicated to document JSON paths using the retained source maps (`CMP-041`), with a link to open the offending node in Studio. | DONE |
| `ANL-050` | P11 | SHOULD | **Structural session replay** **SHOULD** be offered as opt-in: because pages are declarative, the runtime can record page, node and state changes (not video) and Studio can replay them on the canvas. Sensitive values are never recorded; replay is disabled and cannot be enabled under the `maximum` profile. | DONE |

---

## 20. Plux Dev App and Live Debugging

There is **no play mode in Studio**. Everything interactive runs on a real phone: the **Plux Dev app** (or the developer's own host app with `plux_devtools`) pairs with a dev session and streams everything back — into Studio's bottom drawer from P11, and until then into the terminal through the CLI (`plux dev`), which creates the session, pushes each saved change and reads the stream as Studio's stand-in.

```mermaid
sequenceDiagram
    participant C as Studio (P11) or plux dev (CLI)
    participant A as api (devsession relay)
    participant W as worker (incremental compile)
    participant D as Plux Dev app
    C->>A: create dev session (app, env=development)
    A-->>C: pairing QR (signed token, TTL 2 min)
    D->>A: scan QR → pair (unary RPC, DPoP, dev attestation)
    A-->>D: socket ticket (short-lived, bound to the device key)
    D->>A: open WebSocket (ticket)
    C->>A: document patch
    A->>W: compile changed pages
    W-->>A: dev bundle sections
    A-->>D: sign (development key) and push sections (WebSocket)
    D->>D: hot-apply, keep state where compatible
    D-->>A: logs, action traces, state diffs, network, perf, errors
    A-->>C: stream (Studio drawer tabs, or CLI)
```

**Transport (ADR-0087).** The device channel is a WebSocket: the server serves it with `github.com/coder/websocket`, the runtime uses its existing `dart:io` WebSocket transport. Events travel as `DevEvent` protobuf messages, one per frame — the device sends their canonical proto3 JSON mapping in text frames, as its ConnectRPC calls do — each with a session sequence number, so a reconnecting device or client resumes where it stopped (`DEV-021`). Every command and query — create a session, pair, push a patch, send a command, list devices, end a session, export a trace — is a unary ConnectRPC call, and the CLI reads the stream through a server-streaming call. ConnectRPC bidirectional streaming is not used: the runtime's HTTP clients and the browser's `fetch` cannot stream both ways on one request.

**Device authentication.** A socket authenticates once, at the upgrade. The device therefore first pairs over unary ConnectRPC under DPoP (`SEC-021`); the reply carries a short-lived socket ticket, bound to the session and to the thumbprint of the device's DPoP key, which the device presents once at the upgrade. The socket closes when the session ends, the ticket expires or the device is revoked.

**Trust (ADR-0087, ADR-0109, ADR-0118).** Dev bundles are mini releases — a manifest and its sections — signed with the development targets key of the session's environment (`DEV-003`). Debug host builds pin their environment's development keys at build time; the Dev app pins its organisation's development root when its phone is connected, from the sign-in QR code, and trusts for each app the environment's development key that root certifies when the phone joins a session — development keys only, for that app and environment alone. Both verify every dev bundle before loading it (`SEC-052`) and apply it to a session overlay over the active release, which never writes the production store and uses its own sequence space. A host app's debug build discards the overlay when the session ends. The Dev app keeps it instead (`DEV-004`, ADR-0118): per app, the last dev bundle set it applied stays on the phone, sealed under a key the phone holds and within the app's store quota, and opens without Studio after its signature and hashes are verified again under the development key the phone trusts for that app; it is not a release, and it is deleted with the phone's sign-in. The dev manifest carries an additive `development_session` field that release manifests never carry and release runtimes refuse (`SEC-056`).

**Permissions.** Starting a session, pushing patches and sending commands need `devsession.create` (Developer and above); reading the stream needs `devsession.observe`. Step-up (`SEC-103`) is required for creating a session only when the organisation's policy requires it for the environment (ADR-0075, Revision); this is core, not edition-gated (`GOV-032`). A session exists only for an environment that is not production and that the installation enables for dev sessions (Appendix H).

| ID | Phase | Priority | Requirement | Status |
|---|---|---|---|---|
| `DEV-001` | P10 | MUST | The Plux Dev app **MUST** be a Flutter host app built on `plux_flutter` and `plux_devtools`, installable on Android and iOS, including every first-party optional package so that any plugin can be previewed. `plux_security` **MUST** run in the Dev app in a report-only development mode: its detections appear in the dev stream and a dev command can simulate one, so plugin authors can test how secure pages and strong-customer-authentication steps react, but a detection does not lower the assurance level, and this mode exists only for development environments (ADR-0091). | WIP |
| `DEV-002` | P10 | MUST | Pairing **MUST** use a short-lived (≤ 2 min), single-use, signed pairing token bound to the user who creates the session (in Studio or with the CLI), the app and the development environment, which reaches the device either as a QR code or — for a phone that user signed in to the Plux Dev app — after that user picks on the phone the number their Studio session shows (ADR-0104); several devices **MAY** be paired to one session. | DONE |
| `DEV-003` | P10 | MUST | Dev sessions **MUST** be possible only for non-production environments, and dev bundles **MUST** be signed with development keys that production runtimes reject (`SEC-056`). | DONE |
| `DEV-004` | P11 | MUST | The Plux Dev app **MUST** keep, per app, the last dev bundle set it applied after the dev session ends, and **MUST** open a kept app without Studio on the same runtime as production — persisted state, collections, key-value store, cache, actions, navigation and data sources against the environment's API — after verifying the kept set again (`SEC-052`) under the development key the phone trusts for the app (ADR-0109). A kept set **MUST** be stored sealed under a key the phone holds, within the app's store quota (`LIM-001`) and never in the production store; a kept set **MUST NOT** expire with time — its dev manifest's expiry is checked against when the phone received it; joining a session later **MUST** continue live and replace it; everything kept **MUST** be deleted when the phone signs out, its sign-in is revoked or lapses, or the app's development key is no longer trusted (ADR-0118). | WIP |
| `DEV-005` | P11 | MUST | In a debug build of the Plux Dev app, which has no auth delegate (`HST-010`), a developer **MUST** be able to have a dev session stand in a signed-in user from the Dev app's session controls, so that pages behind an authentication guard (`NAV-009`) can be walked: while it stands in, `user.authenticated` reads true and the user context is not set. It **MUST NOT** supply a token: a data source that needs the user's token **MUST** still fail with `PLX-5107` unless a mock answers for it (`DEV-031`). The Dev app **MUST** show that a stand-in user is signed in while it is; the stand-in **MUST** end when the dev session ends, when the app is left and on the app's `logout`; release and profile builds **MUST** refuse it. It is not end-user login: no credential is asked for and no token exists (ADR-0121). | DONE |
| `DEV-010` | P10 | MUST | Draft edits **MUST** reach paired devices within 500 ms p95 from the edit being saved (Studio's autosave, or a file save in `plux dev`) on a normal broadband/Wi-Fi connection, via incremental compilation (`CMP-051`), and **MUST** be hot-applied while preserving page state where the state schema is compatible. P10 measures from a file save in `plux dev` to the section applied and rendered on the device, over the netsim good-Wi-Fi profile (`NFR-030`); Studio's autosave joins the measurement in P11. | DONE |
| `DEV-011` | P10 | MUST | A paired client — the CLI in P10 — **MUST** be able to open any screen on a chosen paired device with chosen parameters, locale (including the pseudo-locale), theme, text scale and data-source mock state. The device carries out the command and reports the result in the stream. | DONE |
| `DEV-020` | P10 | MUST | Devices **MUST** stream to Studio: runtime logs; **action traces as a process flow** (every run, step, branch, timing, redacted inputs and outputs, errors); state changes; network calls (method, URL, status, timing, redacted headers and bodies); function calls with the server-side function logs merged by trace ID; sync events; frame timings; errors with node paths. | DONE |
| `DEV-021` | P10 | MUST | The stream **MUST** be filterable, searchable, pausable and exportable (a shareable trace file for bug reports), and **MUST** keep working over flaky networks with bounded buffering. | DONE |
| `DEV-030` | P10 | MUST | **Inspect mode** **MUST** let a developer tap any widget on the device and receive the corresponding node, identified by node index and document path, in the stream; a command from a paired client **MUST** highlight a chosen node on the device. | DONE |
| `DEV-031` | P10 | MUST | A paired client **MUST** be able to edit state values, switch data-source mocks and their states, simulate network conditions (offline, 2G, 3G, high latency, packet loss), fake the clock, and trigger lifecycle events on a paired device. | DONE |
| `DEV-032` | P10 | SHOULD | A paired client **SHOULD** be able to evaluate a PXL expression against the live state of a paired device, read-only by default. | DONE |
| `DEV-033` | P10 | SHOULD | A paired client **SHOULD** be able to capture a screenshot of the current page of a paired device; platform views are marked as not captured. | DONE |
| `DEV-034` | P10 | MUST | Performance and accessibility overlays (frame chart, rebuild counters, touch-target and contrast highlights) **MUST** be toggleable on the device. | DONE |
| `DEV-040` | P10 | MUST | Developers **MUST** be able to pair their own host app in debug builds with `plux_devtools`, with the same capabilities as the Dev app. | DONE |
| `DEV-041` | P10 | MUST | A terminal viewer (`plux dev logs`) **MUST** stream the same data for developers who are not using Studio. | DONE |
| `DEV-050` | P10 | MUST | `plux_devtools` **MUST** be excluded from release builds by compile-time constants and tree shaking, verified by a CI test that inspects a release build for devtools symbols (`SEC-074`). | WIP |

---

## 21. Plux Studio

Studio is where developers, designers, translators, reviewers and administrators work. It is inspired by Figma's canvas and zoom levels, and organised around three levels of zoom: **apps → plugins → screens**.

Users sign in (SSO or account with MFA), choose an organisation, and land on Home.

| Area | Purpose |
|---|---|
| **Apps** | Apps grid → app canvas (plugin graph) → plugin canvas (screens) → screen editor |
| **Releases** | Publish, rollouts, rollback, kill switch |
| **Approvals** | Inbox, history, policies |
| **Experiments** | A/B tests and feature flags |
| **Functions** | Rust editor, tests, versions, metrics |
| **Localisation** | Keys × locales, translation workflow |
| **Design system** | Tokens, themes, brands, component library, templates |
| **Data** | API definitions, mocks, local collections |
| **Analytics** | Dashboards, funnels, crashes, performance, security |
| **Devices & security** | Paired dev devices, registered devices, assurance, keys, pins |
| **Admin** | Organisation, teams, members, roles, SSO/SCIM, audit, tokens, limits, license, installation health |

### 21.1 Architecture and technology

| ID | Phase | Priority | Requirement | Status |
|---|---|---|---|---|
| `STU-001` | P11 | MUST | Studio **MUST** be a TypeScript (strict) single-page application built with Vite on the **Bun** runtime and served by the Bun BFF, using React, TanStack Router and Query, shadcn/ui on **Base UI** primitives, Tailwind CSS, Monaco for full-screen editors and CodeMirror 6 for inline PXL fields. API clients **MUST** be generated from the protobuf contract (Connect-ES). | DONE |
| `STU-002` | P11 | MUST | The Bun server **MUST** act as backend-for-frontend (`SEC-101`). The Plux Server performs sign-in (password with TOTP or WebAuthn; OpenID Connect and SAML from P9) and holds the sessions (`__Host-plux_session` and its CSRF token). The BFF keeps no session state: it serves the sign-in pages, hosts the OpenID Connect callback (calling `CompleteOidcLogin`) and the SAML assertion consumer (calling `CompleteSamlLogin`), enforces CSP with nonces, and proxies API calls, passing the session cookie and CSRF token through with the user's identity. No token is held in browser storage (`SEC-101`). | DONE |
| `STU-003` | P11 | MUST | Canvases **MUST** be rendered by **Plux Canvas**, a Figma-like design surface implemented in TypeScript on a WebGL2 scene graph: screens are frames, widgets are items that are placed, moved, resized and nested; selection handles, guides, rulers, ghost regions and arrows are part of the same scene (ADR-0013). No Flutter Web build is used. | DONE |
| `STU-005` | P11 | MUST | Plux Canvas **MUST** lay out widgets with an engine that follows Flutter's layout model (constraints down, sizes up; flex, stack, sliver and text layout) and styles them from widget descriptors and theme tokens. A **layout conformance suite** **MUST** render every Layer 1 and Layer 2 widget in headless Flutter tests and on the canvas across device frames, locales and text scales, and CI **MUST** fail when positions or sizes differ beyond a defined tolerance. | WIP |
| `STU-006` | P11 | MUST | Text on the canvas **MUST** use the same font files as the device and browser text shaping; where exact metrics cannot be guaranteed (e.g. complex scripts), the canvas **MUST** indicate that the device preview is authoritative. Text is shaped and laid out with SkParagraph at the Skia revision of the pinned Flutter. | DONE |
| `STU-004` | P11 | MUST | Studio state **MUST** be split into server state (TanStack Query caches keyed by document revision) and local UI state; document edits **MUST** be applied optimistically and autosaved as JSON Patch (`SRV-030`) with debouncing (default 500 ms). | DONE |

### 21.2 Visual design and shell

| ID | Phase | Priority | Requirement | Status |
|---|---|---|---|---|
| `STU-010` | P11 | MUST | Studio's visual language **MUST** be shadcn/ui as it ships (ADR-0103): its components, layouts and blocks on Base UI in the `nova` style, its `zinc` base colour with the `indigo` theme, Inter and lucide, the shell's surfaces a clear step apart, elevation and frosted glass on what floats, colour in small solid marks rather than washes or glows, light by default with a dark theme, colour used for meaning (selection, status, arrows); users switch between light, dark and system. | DONE |
| `STU-011` | P11 | MUST | Studio **MUST** itself meet WCAG 2.2 AA: full keyboard operability, visible focus, screen-reader labels and sufficient contrast in both themes. | WIP |
| `STU-012` | P11 | MUST | Studio's own UI **MUST** be localised, at least in English and German, with right-to-left support. | WIP |
| `STU-013` | P11 | MUST | A global **command palette** (⌘K / Ctrl+K) **MUST** search and jump to apps, plugins, screens, nodes, components, templates, translation keys, functions and commands; a shortcut sheet (`?`) **MUST** list all keyboard shortcuts. | DONE |
| `STU-014` | P11 | MUST | The shell **MUST** provide an organisation switcher, notifications inbox, help and documentation links, and profile settings (theme, language, density, shortcuts). | DONE |
| `STU-015` | P11 | MUST | First-run onboarding **MUST** offer a guided checklist (create or import a sample app → pair a device → edit → publish) and importable sample apps (*Plux Bank*, *Plux Express*, *Starter*). | DONE |
| `STU-016` | P11 | MUST | Studio **MUST** display the Plux wordmark and use the brand tokens of Appendix J. | DONE |

### 21.3 Apps grid

| ID | Phase | Priority | Requirement | Status |
|---|---|---|---|---|
| `STU-020` | P11 | MUST | Apps **MUST** be shown as a responsive grid of cards (reflowing from one column on narrow screens to many on wide screens), with a list view alternative. | DONE |
| `STU-021` | P11 | MUST | Each card's visual **MUST** be, in order of preference: a live screenshot of the app's plugin canvas, an uploaded image, or a monogram of the app name's first character on a colour derived from the app. | DONE |
| `STU-022` | P11 | MUST | Each card **MUST** show the app's name, description, owning team, environment badges with live release per environment, last publish (who, when), active devices, number of plugins, and a health indicator (crash-free rate and error trend). | DONE |
| `STU-023` | P11 | MUST | The grid **MUST** support search, filters (team, tag, status, my apps), sort (name, last activity, health), pinning favourites, and card actions (open, settings, duplicate, export `.plux` archive, archive). | DONE |
| `STU-024` | P11 | MUST | Creating an app **MUST** offer: blank, from template, from `.plux` import, or from an AI prompt (`AI-010`, arriving with P12); then locales, theme, security profile and environments. An export **MUST** name the app's server-side setup in its manifest without any value — environments, channels, variables, secrets, configuration values, gateway upstreams, identity provider, functions, schedules and hooks — and an import or a duplicate **MUST** list what of it the new app lacks as still to do. Every new app **MUST** start with a default plugin and entry screen, and offer the **generated Flutter project** for download (`GEN-001`): on the app's Native shell page once a release gives it signing keys, which the wizard's last step names. | DONE |
| `STU-025` | P11 | MUST | Each app card and app settings **MUST** show the app's limits usage (release size, plugins, pages, assets, functions) against its configured limits (§30.4). | DONE |

### 21.4 App canvas — the plugin graph

The app canvas shows every plugin of an app as a box on an infinite canvas, with **curved arrows** wherever a page of one plugin navigates to a page of another.

| ID | Phase | Priority | Requirement | Status |
|---|---|---|---|---|
| `STU-030` | P11 | MUST | Each plugin **MUST** be a box showing name, icon, number of screens, draft/published state and version, badges (unpublished changes, locked by *user*, validation errors, disabled by kill switch), and owner. | DONE |
| `STU-031` | P11 | MUST | Hovering or focusing a plugin **MUST** show a detail card: description, a mini-map of its screens, inbound and outbound link counts, functions used, bundle size, last published by and when. | DONE |
| `STU-032` | P11 | MUST | Plugin boxes **MUST** be freely draggable, with multi-select, auto-layout (layered graph layout) and zoom-to-fit; positions are saved per app. | DONE |
| `STU-033` | P11 | MUST | Native routes that plugins navigate to **MUST** appear as distinct native nodes (dashed outline, native icon) that only **receive** arrows. Native → plugin arrows **MUST NOT** be drawn, because Plux cannot know which native screens open plugin pages (§13.1). | DONE |
| `STU-034` | P11 | MUST | Plugins **MUST** be creatable, renamed, duplicated, exported as a `.plux` archive, imported from one into another app, archived and configured from the canvas (context menu and toolbar). Double-clicking a plugin opens its plugin canvas. | DONE |
| `STU-035` | P11 | SHOULD | Frames (labelled groups of plugins, e.g. "Onboarding", "Payments") **SHOULD** be supported for organising large apps. | DONE |

### 21.5 Bundled navigation arrows

These rules apply to arrows on the app canvas (plugin → plugin, plugin → native) and on the plugin canvas (screen → screen, screen → ghost screen, screen → native).

![Bundled navigation arrows: collapsed with a count badge, and expanded on hover into labelled lanes that merge back into single stems at both boxes](assets/requirements/bundled-arrows.svg)

*Figure 21-1. A bundle of three links, collapsed (top) and expanded on hover (bottom).*

| ID | Phase | Priority | Requirement | Status |
|---|---|---|---|---|
| `STU-040` | P11 | MUST | Arrows **MUST** be derived automatically from the reference graph (`SCH-041`): every navigate action produces a link from its source to its target. | DONE |
| `STU-041` | P11 | MUST | All links from one box to another in the same direction **MUST** be drawn as **one bundled arrow** with a count badge at its midpoint. Links in the opposite direction form a separate bundle, drawn parallel and offset. | DONE |
| `STU-042` | P11 | MUST | Each bundle **MUST** attach to the pair of sides (top, right, bottom, left) of its two boxes that gives the **shortest connection**; when several bundles share a side, their anchor points **MUST** be spread along the side and ordered to minimise crossings. Side selection **MUST** use hysteresis so arrows do not flicker when boxes are nearly equidistant. | DONE |
| `STU-043` | P11 | MUST | Bundles **MUST** be drawn as smooth curves (cubic Béziers leaving and entering perpendicular to their sides) and **SHOULD** route around other boxes. | DONE |
| `STU-044` | P11 | MUST | On **hover or keyboard focus**, a bundle **MUST** expand: from a **single entry stem** at the source box, it fans out in the middle into one lane per link with enough spacing for each lane's **title** (e.g. "Apply now → Loan form"), then **merges back** into a single stem that attaches to the target box. Expansion animates in 150–200 ms; the expanded bundle is raised above others and unrelated bundles are dimmed. | DONE |
| `STU-045` | P11 | MUST | While a box is being dragged, all connected bundles **MUST** re-route and re-select their sides live at 60 fps (for up to 200 boxes and 1,000 links). | DONE |
| `STU-046` | P11 | MUST | Clicking a lane **MUST** select that link and offer: open the source widget and its action, open the target, change the trigger, redirect the target, or remove the link. | DONE |
| `STU-047` | P11 | MUST | Users **MUST** be able to create a link by dragging from a box's connection handle to another box; Studio then asks for the trigger (which widget and event) and creates the navigate action with the target's required parameters. | DONE |
| `STU-048` | P11 | MUST | At low zoom levels arrows **MUST** simplify (labels hidden, lanes merged) to keep the canvas readable and fast. | DONE |

### 21.6 Plugin canvas — screens

The plugin canvas shows **all screens of the plugin at the same time**, with arrows between them and **ghost screens** for every connection that leaves or enters the plugin.

| ID | Phase | Priority | Requirement | Status |
|---|---|---|---|---|
| `STU-050` | P11 | MUST | All screens of a plugin **MUST** be laid out on one infinite canvas inside device frames, freely draggable, with auto-layout by navigation flow. | DONE |
| `STU-051` | P11 | MUST | Links between screens of the same plugin **MUST** be drawn with the bundled-arrow rules of §21.5. | DONE |
| `STU-052` | P11 | MUST | For every link between a screen of this plugin and a screen of **another plugin** — in either direction — the other screen **MUST** appear as a **ghost screen**: semi-transparent, dashed outline, showing its plugin name, screen name, thumbnail and link count, placed near the connected screens. | DONE |
| `STU-053` | P11 | MUST | Clicking a ghost screen **MUST** show a confirmation ("Leave *Loans* and open *Cards › Card details*?"), then open the other plugin's canvas, pan and zoom to that screen and highlight it (a pulse lasting about 2 s). | DONE |
| `STU-054` | P11 | MUST | Native routes targeted by this plugin's screens **MUST** appear as native nodes that only receive arrows (`STU-033`). | DONE |
| `STU-055` | P11 | MUST | Screens **MUST** be creatable (blank, from template, and from an AI prompt, which arrives with P12), duplicated (with new IDs and internal links remapped), renamed, moved to another plugin (links updated), set as the plugin's entry screen, and deleted subject to `STU-070`. | DONE |
| `STU-056` | P11 | MUST | Content that extends beyond a screen's viewport (e.g. a long list or scroll view) **MUST** be shown on the canvas in full, so designers see and edit the whole scrollable content: a screen's frame **MUST** grow to hold its page's own scroll content, with its bars below that content and a mark where the device's view ends, and content that overflows a box that does not scroll **MUST** be shown as a translucent **overflow region** below the frame (ADR-0111). | DONE |
| `STU-057` | P11 | MUST | Studio **MUST** support **multiple device frames**: presets (small Android phone 360×800, Pixel, Galaxy A-series, entry-level Android, iPhone SE, iPhone standard and Pro Max, iPad, foldable), custom sizes, orientation, and a **device matrix** mode showing one screen on several devices side by side. | DONE |
| `STU-058` | P11 | MUST | Canvas-wide preview switches **MUST** include theme (light/dark, brand overlay), locale (including RTL and pseudo-locales), text scale, platform style (Material/Cupertino) and data-source mock state (`loading`, `empty`, `error`, `success`). | DONE |

### 21.7 Screen editor

The screen editor is the canvas of §21.6 with a screen selected for editing and the full set of panels.

![Screen editor layout: floating action bar at the top centre, floating left and right panels over the canvas, and the bottom drawer](assets/requirements/screen-editor.svg)

*Figure 21-2. Screen editor layout. Panels float over the canvas; heavy editors open as full-screen overlays.*

| ID | Phase | Priority | Requirement | Status |
|---|---|---|---|---|
| `STU-060` | P11 | MUST | A floating **action bar at the top centre** **MUST** provide: undo/redo, zoom, device frame, theme, locale, text scale, **send to device** (choose paired device), validation status (opens Problems), history, AI assistant (arriving with P12), and **Publish** (primary action, opens the release flow, `STU-100`). | DONE |
| `STU-061` | P11 | MUST | A floating **left panel** **MUST** provide tabs: **Insert** (Layer 1, Layer 2 and custom widgets, components and templates, searchable, drag-and-drop); **Layers** (the plugin's **screens** as the roots of a tree view with drag-to-reorder and reparent, rename, hide, lock and multi-select, and the details of the current **selection** above the tree); **Assets**; and **Data** (app/plugin/page **state** with computed values and forms, and **data sources** with mocks and collections). | DONE |
| `STU-062` | P11 | MUST | A floating **right panel** **MUST** provide tabs: **Properties** (grouped editors generated from widget descriptors: layout, style, content, behaviour, responsive overrides, bindings with PXL autocompletion, token pickers, translation pickers); **Actions** (events of the selection and their action graphs); **JSON** (compact JSON of the selection); **Code** (functions used by the selection); **Localisation** (strings of the selection); **Accessibility**; **Performance** (node count, estimated cost, budget status); and **Docs** (widget documentation). | DONE |
| `STU-063` | P11 | MUST | Heavy editors — **JSON editor**, **Rust function editor**, **action graph editor**, **localisation table**, **state designer**, **data source designer** (with OpenAPI import), **DB schema designer** and **theme editor** — **MUST** be launched from the right panel and open as **full-screen overlays**. Opening an overlay **MUST NOT** unmount or re-render the canvas: the canvas is paused and preserved, and closing the overlay restores zoom, scroll and selection exactly. | DONE |
| `STU-064` | P11 | MUST | The JSON editor **MUST** validate against the schema as the user types, show diagnostics inline, offer a diff against the last published version, and apply edits only when valid. | DONE |
| `STU-065` | P11 | MUST | The action graph editor **MUST** be a node-based editor with typed ports, the action catalogue (built-in, custom, functions, flows), inline PXL editing with autocompletion, and validation of every path. | DONE |
| `STU-066` | P11 | MUST | A resizable, collapsible **bottom drawer** **MUST** provide tabs fed by paired devices (`DEV-020`): **Problems** (validation), **Logs**, **Process flow** (visual timeline and graph of action runs; clicking a step selects the node or action in the editor), **State**, **Network**, **Functions** (with server-side logs), **Sync**, **Performance** and **Console** (PXL against device state). The drawer **MUST** support choosing the source device, filters, search, pause and export. | DONE |
| `STU-067` | P11 | MUST | Canvas interactions **MUST** include: click, shift-click and marquee selection; select parent (Esc) and children (Enter); deep select; drag and drop from the Insert panel onto the canvas or the layer tree with insertion indicators for rows, columns and stacks; reparenting by drag; wrap selection in a layout widget and unwrap; copy, paste and duplicate across screens, plugins and apps (with ID remapping and dependency reporting); keyboard nudging; zoom 10–400%, fit screen and fit all. | DONE |
| `STU-068` | P11 | MUST | The canvas is a design surface: lists and scroll views can be scrolled, tabs and page views switched, text wraps and overflows as laid out by the conformance-tested engine, and animation timelines can be scrubbed. Actions that navigate, call networks or functions are **not** executed on the canvas; interactive testing happens on the device (§20). | DONE |
| `STU-069` | P11 | MUST | Every edit **MUST** be undoable (per-plugin undo history persisted across reloads for the session) and autosaved; the history panel **MUST** list snapshots with author and time, compare any two and restore any one (`SRV-031`). | DONE |

### 21.8 Safety rules

| ID | Phase | Priority | Requirement | Status |
|---|---|---|---|---|
| `STU-070` | P11 | MUST | A plugin **MUST NOT** be deletable while any link enters or leaves it, and a screen **MUST NOT** be deletable while any link enters it. Studio **MUST** list the blocking links and offer assisted fixes: "redirect all incoming links to…" and "remove outgoing links". | DONE |
| `STU-071` | P11 | MUST | The app's entry plugin and each plugin's entry screen **MUST NOT** be deletable until another entry is chosen. | DONE |
| `STU-072` | P11 | MUST | Components, state entries, translation keys, data sources, collections, flows and functions **MUST NOT** be deletable while used; Studio **MUST** show "where used" with navigation to each usage. | DONE |
| `STU-073` | P11 | MUST | Deleting a published plugin **MUST** follow a deprecation flow: it is removed from the next release only when nothing links to it, while earlier releases keep it; deletions go to trash for 30 days (`GOV-031`). | DONE |
| `STU-074` | P11 | MUST | Destructive actions affecting production (disabling a plugin, rolling back, deleting a published plugin) **MUST** require type-to-confirm and are subject to approval policies. | DONE |
| `STU-075` | P11 | MUST | A plugin locked by another user **MUST** open read-only with the lock holder shown and a "request edit" action (`SRV-041`). | DONE |
| `STU-076` | P11 | MUST | Renames **MUST** never break links (references are by ID); key changes that affect deep links or host code **MUST** warn and list the affected generated APIs. | DONE |
| `STU-077` | P11 | MUST | Navigation loops that redirect automatically without user input (e.g. `onEnter` navigate chains) **MUST** be detected and reported as errors; user-driven cycles are allowed. | DONE |

### 21.9 Components and templates

| ID | Phase | Priority | Requirement | Status |
|---|---|---|---|---|
| `STU-080` | P11 | MUST | Selecting one or more nodes (with all nested nodes) **MUST** allow **Save as template** in at most two steps: name, description, category, tags, auto-generated thumbnail, parameters to expose (chosen from props of the selection), and visibility. | DONE |
| `STU-081` | P11 | MUST | Template visibility **MUST** be `private` (only the author can see and reuse it), `organization` (every member of the organization — "Team" in the UI — can see and reuse it) or `public` (everyone on the installation, and, on multi-tenant installations, in the public gallery, `SAAS-006`). Changing visibility to `public` **MUST** run an automated scan (no secrets, no private URLs, no personal data) and **MAY** require moderation. | DONE |
| `STU-082` | P11 | MUST | Saving a template **MUST** capture its dependencies (tokens, assets, components) and convert references to page state into parameters, or flag what cannot be converted. | DONE |
| `STU-083` | P11 | MUST | Inserting a template **MUST** copy it with new IDs and prompt for its parameters; inserted content is independent of the template afterwards. | DONE |
| `STU-084` | P11 | MUST | **Extract to component** **MUST** turn a selection into a linked component with props, slots and events; the original selection is replaced by an instance. Editing the component **MUST** show which instances will change before saving; instances **MAY** override props and **MAY** be detached. | DONE |
| `STU-085` | P11 | MUST | Components **MUST** have the same visibility levels as templates and be versioned; apps choose when to adopt a new component version. | DONE |
| `STU-086` | P11 | MUST | A library browser **MUST** list components and templates with search, filters (visibility, owner, category, tag), previews and usage counts; templates and components **MUST** be exportable and importable as files. | DONE |

### 21.10 Releases, approvals and experiments

| ID | Phase | Priority | Requirement | Status |
|---|---|---|---|---|
| `STU-100` | P11 | MUST | The **publish flow** **MUST** guide the user through: plugins with changes → validation, accessibility and budget reports → **visual diff** (before/after screenshots of every changed screen, rendered server-side on standard devices) and JSON diff → changelog and notes → target environment and channel → approval request → rollout plan. | WIP |
| `STU-101` | P11 | MUST | The **Releases** area **MUST** show a timeline of releases per environment and channel, adoption curves, health against the previous release, rollout controls (pause, resume, advance, schedule), one-click rollback, and the kill-switch panel. | DONE |
| `STU-102` | P11 | MUST | The **Approvals** area **MUST** provide an inbox of pending approvals, a detail view with all evidence (`GOV-023`), approve/reject with comments and WebAuthn, history, break-glass reviews and a policy editor with a policy simulator ("who would need to approve this change?"). | DONE |
| `STU-103` | P11 | MUST | The **Experiments** area **MUST** let users create experiments by selecting a page, subtree or prop on the canvas, define variants visually, set allocation, targeting and metrics, and read results; and manage feature flags. | DONE |

### 21.11 Functions, localisation, design system, data, analytics, devices and admin

| ID | Phase | Priority | Requirement | Status |
|---|---|---|---|---|
| `STU-110` | P11 | MUST | The **Functions** area **MUST** list functions with versions, aliases, required assurance, capabilities, tests and metrics, and open the Rust editor overlay (`FN-033`). | DONE |
| `STU-111` | P11 | MUST | The **Localisation** area **MUST** show a keys × locales grid with status colours, a missing-translation heatmap per plugin, screenshot context per key, filters, bulk actions, import/export and pseudo-localisation. | DONE |
| `STU-112` | P11 | MUST | The **Design system** area **MUST** edit tokens, themes (light, dark, high contrast), brand overlays, typography per script, icon sets, and the organisation's locked component library; it **SHOULD** import tokens from Figma variables exports in DTCG format. | DONE |
| `STU-113` | P11 | MUST | The **Data** area **MUST** manage API definitions per environment (with OpenAPI and GraphQL import), mocks, and local database collections with migration previews. | DONE |
| `STU-114` | P11 | MUST | The **Analytics** area **MUST** present the dashboards of `ANL-020` with drill-down from app to plugin to screen and links from errors to the offending node. | DONE |
| `STU-115` | P11 | MUST | The **Devices & security** area **MUST** show paired dev devices, registered devices with platform, app build, assurance level and last attestation, allow revoking devices, **show** signing keys and certificate pins with their rotation state and link the key-ceremony runbook, and **manage** capability grants and the security profile. | DONE |
| `STU-116` | P11 | MUST | The **Admin** area **MUST** manage organisation settings, teams, members, roles and custom roles, SSO and SCIM, API tokens, environments and secrets, audit log search and export, retention, license, and (for installation administrators) installation health, storage, jobs and backups. | DONE |
| `STU-117` | P11 | MUST | Studio **MUST** let an editor list, add, edit and remove each environment's variables in a form — a name and a value per environment (the app document's environments and their values, `SCH-020`, `DAT-003`) — validated as the server validates them: the name is a variable the app declares, not a sensitive one, set once per environment, and the value fits the variable's type. The JSON editor stays available for the same values. | DONE |

### 21.12 Studio performance

| ID | Phase | Priority | Requirement | Status |
|---|---|---|---|---|
| `STU-120` | P11 | MUST | Canvases **MUST** pan and zoom at 60 fps with 100 screens (plugin canvas) or 200 plugins (app canvas) on the reference laptop (§30). Screens outside the viewport or below a zoom threshold **MUST** be drawn from cached rasterised snapshots and re-rendered only when visible at sufficient zoom. | WIP |
| `STU-121` | P11 | MUST | A property change **MUST** be reflected on the canvas within 50 ms p95. | DONE |
| `STU-122` | P11 | MUST | Studio's initial load **MUST** reach Largest Contentful Paint in ≤ 2.5 s on a typical broadband connection; the initial JavaScript **MUST** stay under 1.5 MiB compressed, with editors, the canvas and overlays code-split and loaded on demand. | DONE |
| `STU-123` | P11 | MUST | Opening a full-screen overlay **MUST** take ≤ 150 ms after its code is loaded. | DONE |

### 21.13 Live debugging in Studio

Studio's side of the live debugging of §20. The device, server and CLI capability of each row is a P10 row (`DEV-`); the Studio interaction is a P11 row, split by ADR-0088.

| ID | Phase | Priority | Requirement | Status |
|---|---|---|---|---|
| `STU-130` | P11 | MUST | Studio **MUST** open any screen on a chosen paired device from the screen editor, with the parameters, locale, theme, text scale and data-source mock state chosen in the action bar (`STU-060`, `DEV-011`). | DONE |
| `STU-131` | P11 | MUST | Inspect mode **MUST** work in both directions in Studio: tapping a widget on the device selects the corresponding node in Studio, and selecting a node in Studio highlights it on the device (`DEV-030`). | DONE |
| `STU-132` | P11 | MUST | Studio **MUST** let a developer edit state values, switch data-source mocks and their states, simulate network conditions (offline, 2G, 3G, high latency, packet loss), fake the clock and trigger lifecycle events on a paired device from the bottom drawer (`STU-066`, `DEV-031`). | DONE |
| `STU-133` | P11 | SHOULD | Studio **SHOULD** offer a PXL console in the bottom drawer that evaluates expressions against the live state of a paired device (`DEV-032`). | DONE |
| `STU-134` | P11 | SHOULD | Studio **SHOULD** capture device screenshots into app and plugin card thumbnails, native slot previews on the canvas (`WGT-031`), translation context and documentation (`DEV-033`). | DONE |

### 21.14 Text channels in Studio

| ID | Phase | Priority | Requirement | Status |
|---|---|---|---|---|
| `STU-135` | P17 | MUST | A **USSD simulator** **MUST** run beside the canvas on the current draft, with an operator profile, the encoding and a budget meter for each screen, and the notice of `USSD-039` on PIN steps. | DONE |
| `STU-136` | P17 | MUST | The Problems tab **MUST** list the blocked elements of each enabled channel by flow (`CHN-005`), each with a one-click **Hide on USSD** and **Add USSD alternative**. | DONE |
| `STU-137` | P17 | MUST | The right panel **MUST** have a channel section for each element: its class and equivalent, and the channel settings of `CHN-006`. | DONE |
| `STU-138` | P17 | MUST | A plugin's settings **MUST** enable a text channel, exclude single pages and mark a page for the channel only (`CHN-007`). | DONE |
| `STU-139` | P17 | MUST | The app's USSD home menu and an organisation's menu for a shared short code **MUST** be edited by drag, with labels per language and a live preview (`USSD-014`). | DONE |
| `STU-140` | P17 | MUST | A page for **short codes** **MUST** register a code, guide through its proof of ownership, show its approval, and edit its routes and sub-codes (`USSD-012`, `USSD-013`). | DONE |
| `STU-141` | P17 | MUST | A page for **gateway adapters** **MUST** configure providers from a profile, store credentials as secrets, run the adapter's connection test, and switch the active provider of a code with approval (`USSD-010`). | DONE |
| `STU-142` | P17 | MUST | A page for **USSD exceptions** **MUST** request, show and revoke the exceptions of `USSD-026`, with their factors, their distinct warning and their approval. | DONE |
| `STU-143` | P17 | MUST | **USSD push** settings **MUST** show each kind of use as a separate switch with its approval, and the limits, quiet hours and consent rules in force (`USSD-029`). | DONE |
| `STU-144` | P17 | MUST | Installation administrators **MUST** see the enrolled **server runtimes** with their status, last sync and keys, and enrol, rotate and revoke them (`USSD-031`). | DONE |
| `STU-145` | P17 | MUST | The installation's **data-residency region** **MUST** be editable, and every endpoint declared outside it carries a warning where it is configured (`USSD-037`). | DONE |
| `STU-146` | P17 | MUST | The app's **user-data store** mode **MUST** be chosen on one page that explains both modes, shows what depends on the choice, and warns that switching moves no data (`CHN-015`). | DONE |
| `STU-147` | P17 | MUST | The app's **auth delegate** and **storage delegate** **MUST** be configured with their endpoint or function, certificate and public key, and checked with a test call that carries no real PIN. | DONE |
| `STU-148` | P17 | MUST | `sendSms` **MUST** have its own entry in the action palette and a quick add on success and failure branches; its template is edited per language with a segment counter (`CHN-027`). | DONE |
| `STU-149` | P17 | MUST | A release request **MUST** show the USSD preview and difference of each changed flow beside the visual comparison of the Flutter channel (`CHN-029`). | DONE |
| `STU-150` | P17 | MUST | A page for **text sessions** **MUST** show usage, drop-off by screen and the metered totals of `CHN-030`, and the live stream of sessions from test numbers (`USSD-038`). | DONE |

---

## 22. Plux CLI, Testing Toolkit and Developer Experience

### 22.1 CLI

| ID | Phase | Priority | Requirement | Status |
|---|---|---|---|---|
| `CLI-001` | P2 | MUST | `plux` **MUST** be a single static Go binary for Linux, macOS and Windows (amd64, arm64), installable via Homebrew, Scoop, a verified install script, container image and `go install`. | DONE |
| `CLI-002` | P2 | MUST | `plux login` **MUST** use the OAuth 2.0 device authorization grant; CI **MUST** authenticate with OIDC workload identity or scoped tokens (`SRV-064`). | DONE |
| `CLI-003` | P2 | MUST | Commands **MUST** include: `login`, `logout`, `whoami`, `init`, `doctor`, `validate`, `build` (local compile), `diff`, `publish`, `pull`, `release list/promote/rollback`, `export`, `import`, `keys`. P4 adds `create`, `codegen`, `native scan` and `native sync`; P7 adds `fn new/build/test/deploy/logs`; P8 adds `l10n pull/push`; P10 adds `dev pair/logs`; P12 adds `ai`. | DONE |
| `CLI-004` | P2 | MUST | `plux pull` **MUST** download the current release for an environment and channel into the host project as a baseline (`SYN-007`), together with the root public keys. | DONE |
| `CLI-005` | P1 | MUST | `validate` and `build` **MUST** work fully offline against a local directory (Git layout, `SCH-006`) so CI can validate changes without a server. | DONE |
| `CLI-006` | P4 | MUST | `plux native scan` **MUST** build the host's native catalogue (native routes from router discovery or startup registration, native slots from `plux.yaml`, custom actions) by static analysis, without changes to host code, and `plux native sync` **MUST** upload it for a host build. | DONE |
| `CLI-007` | P2 | MUST | Every command **MUST** support `--json` output, documented exit codes and a non-interactive mode; interactive prompts **MUST** never block in CI. | DONE |
| `CLI-008` | P2 | SHOULD | Shell completion for bash, zsh, fish and PowerShell **SHOULD** be generated. | DONE |
| `CLI-009` | P17 | MUST | `plux ussd simulate` **MUST** run a local or published app in the simulator, interactively or from a script that checks each screen, with a machine-readable result for CI. | DONE |
| `CLI-010` | P17 | MUST | `plux ussd codes` **MUST** list and register short codes, run the proof of ownership, and show and change routes. | DONE |
| `CLI-011` | P17 | MUST | `plux ussd adapters test` **MUST** run the adapter contract suite against a configured sandbox or live provider and write a report. | DONE |
| `CLI-012` | P17 | MUST | `plux ussd runtimes` **MUST** enrol, list, rotate and revoke server runtimes. | WIP |
| `CLI-013` | P17 | MUST | `plux ussd debug` **MUST** follow the sessions of allowlisted test numbers with the redaction of `DEV-020`. | DONE |
| `CLI-014` | P17 | MUST | `plux sms templates` **MUST** list and check the templates of an app: languages, parameters, encoding and segments. | DONE |

### 22.2 Testing toolkit for Plux users

| ID | Phase | Priority | Requirement | Status |
|---|---|---|---|---|
| `TST-001` | P5 | MUST | **Plux Test** **MUST** let developers define declarative test scenarios per page or flow — given parameters, state and data-source mocks; steps (tap by `testId`, enter text, scroll, wait for, trigger event); expectations (visible, text equals, navigated to route, action or function called with arguments, state value) — in YAML or in Studio. | DONE |
| `TST-002` | P5 | MUST | `plux test` **MUST** run scenarios headlessly in CI using Flutter's test harness with the real runtime, and report results in JUnit XML and to Studio. | DONE |
| `TST-003` | P8 | MUST | Golden (visual regression) tests **MUST** render pages per device frame, locale, theme and text scale with the real runtime (`plux golden`, Linux as the canonical renderer), compare them with approved baselines held by the server, and optionally block publication on unapproved differences (`goldens.blockPublish`, [ADR-0070](adr/0070-golden-tests.md)). | DONE |
| `TST-004` | P5 | SHOULD | Mock servers **SHOULD** be generated from imported OpenAPI definitions for local development and tests. | DONE |
| `TST-005` | P9 | MUST | Release policies **MUST** be able to require passing Plux tests and golden tests before production (mandatory under the `maximum` profile). | DONE |

### 22.3 Developer experience and documentation

| ID | Phase | Priority | Requirement | Status |
|---|---|---|---|---|
| `DX-001` | P10 | MUST | The quick start **MUST** get a new developer from `flutter create` to a published Plux page on a device in ≤ 10 minutes (`HST-034`). | WIP |
| `DX-002` | P3 | MUST | A documentation site **MUST** cover concepts, quick start, guides per use case (financial services, delivery, campaigns, super-app, no-code apps), the widget catalogue (generated from descriptors), the action catalogue, PXL reference, API references (dartdoc, Go doc, protobuf docs), the security whitepaper, the compliance pack and runbooks. | WIP |
| `DX-003` | P1 | MUST | Every error and diagnostic **MUST** have a stable code (Appendix F), a clear message, the likely cause, a suggested fix and a link to its documentation page. | DONE |
| `DX-004` | P5 | MUST | Reference host apps **MUST** be maintained: **Plux Bank** (accounts, transfers with SCA, loan calculator via Functions, KYC capture, secure PIN, English/German/Arabic/Amharic, `maximum` profile) and **Plux Express** (catalogue, cart, scheduled campaign, A/B banners, live order tracking via WebSocket, courier flow with offline outbox), plus a minimal **Starter** app. | DONE |
| `DX-005` | P9 | — | Withdrawn: a VS Code extension is not worth its cost (maintainer, 2026-10-18, ADR-0072). *Original text:* A VS Code extension **MAY** provide schema validation, PXL highlighting and completion, and CLI integration for developers authoring Plux JSON in repositories. | WITHDRAWN |
| `DX-006` | P3 | MUST | Every release of every component **MUST** have release notes and, where needed, an upgrade guide. | DONE |

### 22.4 No-code app generation

Two adoption modes are first-class: **no-code** (Plux generates the whole Flutter project and everything else is built in Studio) and **embedded** (an existing app adds the package). In no-code mode developers never need to open the generated code.

| ID | Phase | Priority | Requirement | Status |
|---|---|---|---|---|
| `GEN-001` | P4 | MUST | Creating an app that has the Flutter channel **MUST** be able to produce a complete, ready-to-build Flutter project — via `plux create` (P4) and Studio download (P11) — containing: app name, bundle and application IDs, icons and splash screen, the Plux runtime wired in with root keys and configuration, an embedded baseline release whose entry is the app's default plugin, platform permissions and usage descriptions derived from the plugins' declared capabilities, push-notification configuration, and build scripts. | DONE |
| `GEN-002` | P4 | MUST | The generated project **MUST** build and run unchanged with the pinned Flutter version on Android and iOS, and **MUST** be verified in CI by generating, building and launching a sample app. | DONE |
| `GEN-003` | P4 | MUST | The generated project **MUST** be deliverable as a zip download, as a push to a Git repository, or into a local directory, and **MUST** include CI templates (GitHub Actions and GitLab CI) for signed release builds. | DONE |
| `GEN-004` | P11 | MUST | Studio **MUST** manage the native shell settings of a no-code app — name, icons, splash, identifiers, version, permissions, optional packages, push configuration — and **MUST** detect when a change requires a new store build ("shell update required"), showing exactly what changed and offering a regenerated project or a patch. | DONE |
| `GEN-005` | P4 | MUST | Everything that does not change the native shell (screens, flows, state, data, functions, translations, themes) **MUST** ship through Plux releases without regenerating or rebuilding the project. | DONE |
| `GEN-006` | P4 | MUST | Generated projects **MUST** remain valid embedded-mode projects: a team **MAY** later add native code to them without losing any Plux capability. | DONE |

---

## 23. AI Generation

AI is a first-class authoring method in Plux 1.0. It is **provider-agnostic**, defaults to **free or local models**, and only ever produces **schema-valid JSON** that a human reviews before it becomes part of a draft.

| ID | Phase | Priority | Requirement | Status |
|---|---|---|---|---|
| `AI-001` | P12 | MUST | AI access **MUST** use the **OpenAI-compatible chat completions API** as its primary interface, because most providers and local servers speak it (Ollama, vLLM, LM Studio, Groq, OpenRouter, Google Gemini's compatibility endpoint and others); native adapters are added only where a needed feature is missing. Providers and models are configured per installation and organisation; AI is disabled until configured. | WIP |
| `AI-007` | P12 | MUST | Documentation and setup **MUST** recommend two free defaults — a local Ollama model (private, no data leaves the installation) and an open-weight model hosted by any OpenAI-compatible provider — while allowing operators to configure any paid provider. In this specification a model is **free** when its weights are open and it can be self-hosted at no licence cost; a host may charge for running it (ADR-0133). | SPEC |
| `AI-002` | P12 | MUST | Requests **MUST** use the provider's structured-output (JSON Schema) mode where available and JSON mode plus schema instructions otherwise. Every response **MUST** be validated by the same structural and semantic validators as human edits. | WIP |
| `AI-003` | P12 | MUST | Invalid output **MUST** trigger an automatic repair loop that sends the validator's diagnostics back to the model, up to 3 attempts, before reporting failure. | WIP |
| `AI-004` | P12 | MUST | Prompts **MUST** be grounded in the organisation's own context: design tokens, available components and templates, state and data-source schemas, translation keys and functions, so that output uses the organisation's design system. The first request **MUST** carry an index of every widget, action and organisation item and the structure rules of the answer, and the server **MUST** then add the full details of exactly the items the model asks for, so that the conversation fits the model's context window (ADR-0017). | WIP |
| `AI-005` | P12 | MUST | AI output **MUST** always land as a proposed change with a visual and JSON diff that the user accepts or rejects in whole or per change; Studio draws the visual diff on Plux Canvas, before and after, with the changed nodes marked (ADR-0135). Accepting **MUST** need the same permission and lock as the edit itself. AI **MUST NOT** publish, approve or change production. AI-generated changes **MUST** be marked in history and audit. | DONE |
| `AI-006` | P12 | SHOULD | Generated trees **SHOULD** stream progressively onto the canvas while the model responds. | DONE |
| `AI-010` | P12 | MUST | Capabilities **MUST** include: prompt → page; prompt → plugin (several pages with navigation); prompt → app skeleton; edit the current selection by instruction ("turn this into a card list with avatars"); prompt → action graph; generate mock data from schemas. | WIP |
| `AI-011` | P12 | SHOULD | Screenshot or sketch → page **SHOULD** be supported with vision-capable models. | SPEC |
| `AI-020` | P12 | MUST | AI **MUST** be able to scaffold a Plux Function from a description, including unit tests, which are compiled and tested before being offered (`FN-030`). | SPEC |
| `AI-030` | P12 | MUST | AI **MUST** offer translation suggestions honouring the organisation's glossary and do-not-translate list (`I18N-013`), and accessibility fix suggestions for diagnostics. | SPEC |
| `AI-040` | P12 | MUST | Before sending context to an external provider, secrets and fields tagged `sensitive` **MUST** be removed; organisations **MUST** be able to restrict AI to local providers only or disable it; the metadata of every AI request (user, provider, model, token counts, purpose) **MUST** be audited. | DONE |
| `AI-041` | P12 | MUST | Quotas and rate limits **MUST** apply per user and organisation, with usage visible in Admin. | DONE |
| `AI-042` | P12 | MUST | A proposal **MUST NOT** change an app's security profile, security settings, approved capabilities, environments, telemetry, push configuration or native catalogue. A change that adds a plugin capability, a network host or a function grant, alters a guard or a required assurance level, or removes a `sensitive` mark **MUST** be marked as security-relevant and accepted individually (ADR-0135). | DONE |
| `AI-043` | P12 | MUST | The prompt and the proposal of an AI request **MUST** be deleted after a configurable time (30 days by default); the conversation with the provider and uploaded images **MUST** be deleted when the request ends. None of them **MUST** ever be logged. | WIP |
| `AI-044` | P12 | MUST | AI **MUST** serve development only: a model is called only for a person who is authoring, through Studio or the CLI. The runtime, device endpoints, gateway, function invocation, publishing, approval and release **MUST NOT** call a model or depend on one. Every AI capability **MUST** therefore be available under every security profile, within what the organisation allows (`AI-040`). | WIP |
| `AI-050` | P12 | MUST | An evaluation suite of at least 100 prompts across page types **MUST** run nightly against configured providers and **MUST** achieve ≥ 95% schema-valid, publishable output after repair on at least one supported free model as `AI-007` defines it; in CI, a hosted API of that model may stand in for a self-hosted copy (ADR-0133). Results are tracked over time. | SPEC |
| `AI-051` | P12 | MUST | Prompt templates **MUST** be versioned in the repository and covered by the evaluation suite. | WIP |
| `AI-060` | P12 | SHOULD | *Parked (§5.5).* Plux **SHOULD** expose a Model Context Protocol (MCP) server so that external AI agents can read apps and propose changes through the same validated, reviewable path. | SPEC |

---

## 24. Payments

> **Parked — to be reviewed** (§5.5, ADR-0132). Nothing in this section is binding or scheduled.

Payments build on the security foundations of §15.

| ID | Phase | Priority | Requirement | Status |
|---|---|---|---|---|
| `PAY-001` | P13 | MUST | A server-side `PaymentProvider` interface **MUST** support creating payment intents, redirects or in-app confirmations, status queries, refunds and webhooks; first-party adapters **MUST** be provided for Stripe and Adyen, and **SHOULD** be provided for PayPal/Braintree; regional providers (e.g. M-Pesa, Flutterwave, Chapa, Telebirr) plug into the same interface. | SPEC |
| `PAY-002` | P13 | MUST | Amounts **MUST** be computed or verified server-side (in a Function or the payment service); the client-supplied amount is never trusted. | SPEC |
| `PAY-003` | P13 | MUST | Card data **MUST** never pass through Plux state, bundles, logs or servers; card entry uses the provider's hosted fields or SDK, keeping Plux deployments in PCI DSS SAQ A scope. | SPEC |
| `PAY-004` | P13 | MUST | Payments above a configurable threshold **MUST** require SCA transaction signing with dynamic linking (`SEC-027`, `SEC-028`); card 3-D Secure is delegated to the provider. | SPEC |
| `PAY-005` | P13 | MUST | Payment state transitions **MUST** be idempotent and recorded in an append-only ledger of payment events; a reconciliation job **MUST** compare the ledger with provider reports and flag mismatches. | SPEC |
| `PAY-006` | P13 | MUST | Inbound provider webhooks **MUST** be verified (signature or provider-specific scheme), deduplicated and protected against replay. | SPEC |
| `PAY-007` | P13 | MUST | Layer 2 payment components **MUST** be provided: payment method selector, amount summary, confirmation sheet with SCA, and receipt. | SPEC |
| `PAY-008` | P13 | MUST | Each environment **MUST** support sandbox or test mode per provider; production credentials are secrets (`SEC-106`). | SPEC |

---

## 25. Collaboration

> **Parked — to be reviewed** (§5.5, ADR-0132). Nothing in this section is binding or scheduled.

One person edits a plugin at a time (`SRV-040`). Phase 14 would add real-time co-editing.

| ID | Phase | Priority | Requirement | Status |
|---|---|---|---|---|
| `COL-001` | P14 | MUST | Plugin documents **MUST** support real-time co-editing using a CRDT (Yjs), with the server remaining the authority for validation and persistence; exclusive locks remain available as an option per plugin. | SPEC |
| `COL-002` | P14 | MUST | Presence **MUST** show collaborators' avatars, cursors and selections on canvases and in the layer tree. | SPEC |
| `COL-003` | P14 | MUST | Comments **MUST** be attachable to nodes, screens, plugins and releases, with threads, resolution and @mentions. | SPEC |
| `COL-004` | P14 | MUST | Notifications for mentions, replies, lock requests, approvals and failures **MUST** be delivered in-app and via email, Slack, Microsoft Teams and Telegram per user preference. | SPEC |
| `COL-005` | P14 | SHOULD | Follow mode and shareable deep links to a specific node or screen **SHOULD** be supported. | SPEC |
| `COL-006` | P14 | SHOULD | An activity feed per app **SHOULD** summarise edits, publishes, approvals and incidents. | SPEC |

---

## 26. Multi-tenant Operation

> **Parked — to be reviewed** (§5.5, ADR-0132), except `SAAS-001`, which is part of P16.

One Plux installation can serve many independent organisations — for example an internal platform team serving many business units, or an operator offering Plux as a service. This section covers the engineering required for that; commercial matters (pricing, billing, contracts) are outside the scope of this specification.

| ID | Phase | Priority | Requirement | Status |
|---|---|---|---|---|
| `SAAS-001` | P16 | MUST | A multi-tenant installation **MUST** isolate organisations with row-level security, per-tenant encryption keys for secrets and confidential bundles, and per-tenant rate limits; isolation **MUST** be verified by automated cross-tenant access tests. *Note: moved to P16, whose partner organisations need it (ADR-0132).* | SPEC |
| `SAAS-002` | P15 | MUST | When enabled by the operator, users **MUST** be able to sign up, verify email, create an organisation and invite members without operator involvement. | SPEC |
| `SAAS-003` | P15 | MUST | Operators **MUST** be able to assign limit profiles (§30.4) to organisations, covering apps, plugins, monthly active devices, function invocations, AI usage, storage and retention. | SPEC |
| `SAAS-004` | P15 | — | Withdrawn: billing is a commercial concern outside this specification. | WITHDRAWN |
| `SAAS-005` | P15 | MUST | Usage metering **MUST** be accurate and auditable, visible to each organisation, and exported through a documented interface that external billing systems can consume. | SPEC |
| `SAAS-006` | P15 | MUST | A public gallery **MUST** list templates and components with visibility `public`, with previews, ratings and moderation. | SPEC |
| `SAAS-007` | P15 | MUST | The installation **MUST** expose a machine-readable status endpoint suitable for a public status page. | SPEC |
| `SAAS-008` | P15 | SHOULD | Operators **SHOULD** be able to run region-specific installations and assign organisations to a data region. | SPEC |
| `SAAS-009` | P15 | — | Withdrawn: legal documents are a commercial concern outside this specification. | WITHDRAWN |

---

## 27. Deployment and Operations

| ID | Phase | Priority | Requirement | Status |
|---|---|---|---|---|
| `DEP-001` | P2 | MUST | Every server component and Studio **MUST** ship as a multi-arch (amd64, arm64) distroless container image, signed with cosign, with an attached CycloneDX SBOM and SLSA provenance (`CI-004`). | WIP |
| `DEP-002` | P2 | MUST | A Docker Compose stack **MUST** start a complete single-node installation with one command: `plux-server` (all roles), Studio, PostgreSQL, an S3-compatible object store (SeaweedFS), Valkey, OpenTelemetry Collector, Prometheus and Grafana, with optional Keycloak and Ollama profiles. | WIP |
| `DEP-003` | P9 | MUST | A Helm chart **MUST** deploy an HA installation on Kubernetes with separate `api`, `worker` and `fnrunner` deployments, a values schema, NetworkPolicies isolating `fnrunner`, Pod Security `restricted`, PodDisruptionBudgets, horizontal autoscaling and topology spread. | DONE |
| `DEP-004` | P9 | MUST | HA **MUST** be supported with ≥ 2 replicas per role, PostgreSQL HA (e.g. CloudNativePG or Patroni), HA object storage and Valkey with replication; rolling upgrades **MUST** cause no downtime. | WIP |
| `DEP-010` | P9 | MUST | Backups **MUST** include point-in-time recovery for PostgreSQL and versioning or replication for object storage, consistent with each other; restore **MUST** be documented and drilled in CI. Enterprise targets: RPO ≤ 5 min, RTO ≤ 1 h. | WIP |
| `DEP-020` | P2 | MUST | `make dev` **MUST** start the full stack locally with hot reload for Go, Bun and Flutter, and seed sample apps. | WIP |
| `DEP-030` | P2 | MUST | Upgrades **MUST** be supported from any N-1 minor version with automatic migrations; release notes **MUST** state upgrade steps and any required actions. | DONE |
| `DEP-040` | P9 | MUST | **Air-gapped** installation **MUST** be supported: an offline bundle (images, charts, docs), no required outbound connections except those the customer enables, a documented egress list (attestation revocation lists and roots, optional Play Integrity verification endpoint, push services) with instructions for mirroring, and local AI via Ollama. | DONE |
| `DEP-041` | P2 | MUST | The server **MUST** serve bundles and deltas itself when no CDN is configured, and **MUST** support any CDN in front of object storage because artifacts are immutable and content-addressed. | DONE |
| `DEP-050` | P9 | SHOULD | Reference infrastructure-as-code modules (OpenTofu/Terraform) **SHOULD** be provided for AWS, Google Cloud and Azure, and an on-premises reference architecture for regulated industries. | DONE |
| `DEP-051` | P9 | MUST | A sizing guide **MUST** document resource needs by active devices, apps and publish frequency, backed by load-test results (`QA-007`). | DONE |
| `DEP-060` | P5 | — | Withdrawn: the maintainer deploys the product for its market, so no public demonstration environment is built (maintainer, 2026-10-18, ADR-0072). *Original text:* A public demonstration environment **SHOULD** run the latest release with the reference apps, reset nightly, with abuse and cost controls. *Note: deferred to P9, which brings HA deployment and cost controls (maintainer, 2026-10-04, P5 plan B1).* | WITHDRAWN |
| `DEP-061` | P17 | MUST | The Helm chart and the Compose stack **MUST** run the `ussd` role as its own deployment, with a gateway ingress separate from the API's and drained sessions on shutdown. | DONE |
| `DEP-062` | P17 | MUST | Network policies **MUST** limit the role to its gateways, Valkey, PostgreSQL and the internal ports of `api`, `gateway` and `fnrunner`; outbound SMPP is allowed only to the configured hosts. | DONE |
| `DEP-063` | P17 | MUST | The role **MUST** use its own database role, granted only the tables L-8 names, created by the migrations and checked in the integration suite. | DONE |
| `DEP-064` | P17 | MUST | The chart **MUST** enrol server runtimes without placing a private key in a Kubernetes secret when the signing backend is Vault or PKCS#11. | DONE |
| `DEP-065` | P17 | MUST | The deployment guide **MUST** state how to keep USSD sessions, user data and backups inside a country, with Ethiopia as the worked example. | DONE |
| `DEP-066` | P17 | MUST | Runbooks **MUST** cover: gateway or provider outage and provider switch, SMPP bind failure, Valkey outage, HSM or Vault outage, runtime revocation, outage of the SIM-swap source, push abuse and SMS cost spikes. | DONE |

---

## 28. Quality Assurance and Verification

This section concerns how Plux itself is verified. §22.2 covers the testing tools Plux gives its users.

| ID | Phase | Priority | Requirement | Status |
|---|---|---|---|---|
| `QA-001` | P0 | MUST | Coverage **MUST** be at least 85% for the compiler, PXL, bundle, delta, sync, security, DPoP and approval packages; at least 80% for the rest of the Go and Dart code; at least 70% for Studio. | DONE |
| `QA-002` | P1 | MUST | Property-based tests **MUST** cover: compiler determinism; delta round-trip (`REL-025`); PXL evaluation laws; JSON canonicalisation; atomic activation under injected crashes. | DONE |
| `QA-003` | P1 | MUST | A cross-language **conformance suite** (in `schema/testdata/`) **MUST** hold shared vectors — documents → expected bundles, PXL expressions → results, DPoP proofs → accept/reject — run by Go, Dart and TypeScript implementations alike. | DONE |
| `QA-004` | P1 | MUST | Fuzzing **MUST** continuously cover the compiler, the bundle container and FlatBuffers verification (Go and Dart), manifest and metadata parsing, DPoP and attestation parsing, and PXL bytecode loading. | WIP |
| `QA-005` | P2 | MUST | Integration tests **MUST** run the server against real PostgreSQL, object storage and Valkey (Testcontainers or Compose). | DONE |
| `QA-006` | P3 | MUST | End-to-end tests **MUST** run the example host apps on Android emulators and iOS simulators in CI (Patrol or `integration_test`), and on a real-device farm nightly including at least one low-end Android device. | WIP |
| `QA-007` | P3 | MUST | Performance benchmarks **MUST** run in CI and fail on regressions beyond 10% (20% for the runtime's size overhead, ADR-0036): runtime (init, page build, first frame, frame times, PXL, action overhead) in profile mode on reference devices; sync (bytes and time on simulated 3G); server (k6 load tests for manifest, functions, telemetry); Studio (Playwright traces with `web-vitals` and canvas frame-time tests). | WIP |
| `QA-008` | P6 | MUST | Security tests **MUST** include the DPoP and attestation negative suite (`SEC-029`), bundle tampering and rollback attacks, MASTG checks (`SEC-190`), OWASP ZAP baseline scans of Studio and the API, and authorisation matrix tests for every role and permission. | WIP |
| `QA-009` | P3 | MUST | Failure-injection tests **MUST** cover network loss mid-download, corrupted and truncated deltas, disk full, process kill during activation, server errors and clock skew, and **MUST** prove the runtime always keeps a working release. | DONE |
| `QA-010` | P3 | MUST | Compatibility tests **MUST** run the last three released runtime versions against the current server and new bundles, and the current runtime against bundles from the last three compiler versions. | WIP |
| `QA-011` | P8 | MUST | Accessibility tests **MUST** run automated semantics checks for all Layer 1 and Layer 2 widgets, and scripted passes over the platform accessibility tree (UiAutomator on Android, XCUITest on iOS) for the reference apps on emulators and simulators in CI; live TalkBack and VoiceOver passes are on the real-device checklist before each release. | DONE |
| `QA-070` | P0 | MUST | Every `MUST` requirement **MUST** be traceable to at least one automated test; a traceability report mapping requirement IDs to tests **MUST** be generated in CI. | DONE |
| `QA-071` | P0 | MUST | Tests **MUST** reference the requirements they verify in their names or a structured comment (e.g. `TestDPoPRejectsReplayedJTI_SEC_022`, `testWidgets('… [SYN-005]')`), so the mapping is generated from code. | DONE |
| `QA-072` | P0 | MUST | A pull request that implements a requirement **MUST** update its `Status` in the same change. | WIP |
| `QA-073` | P0 | SHOULD | A requirement that proves unworkable **SHOULD** be marked `WITHDRAWN` with a rationale rather than deleted. | DONE |

---

## 29. CI/CD and Software Supply Chain

| ID | Phase | Priority | Requirement | Status |
|---|---|---|---|---|
| `CI-001` | P0 | MUST | Required checks on `main` **MUST** include: format and lint (golangci-lint, `dart analyze` with strict rules, Biome or ESLint for TypeScript), unit tests, integration tests, `buf lint` and `buf breaking`, FlatBuffers and JSON Schema compatibility checks, builds for all targets, vulnerability scanning (`govulncheck`, OSV-Scanner), secret scanning (gitleaks), license compliance, and Conventional Commits. | WIP |
| `CI-002` | P0 | MUST | The monorepo **MUST** have a top-level `Makefile` (`make check`, `make test`, `make dev`, `make gen`) delegating to per-component tooling, with path-filtered CI jobs and dependency caching. | DONE |
| `CI-003` | P0 | MUST | Generated code (protobuf, FlatBuffers, JSON Schema types, widget decoders) **MUST** be committed and CI **MUST** fail if regeneration produces a diff. | DONE |
| `CI-004` | P2 | MUST | Release artifacts **MUST** carry SLSA v1.0 Build Level 3 provenance and be signed keylessly with Sigstore cosign via CI OIDC. | DONE |
| `CI-005` | P3 | MUST | Dart packages **MUST** be published to pub.dev by automated publishing with CI OIDC, never with personal credentials. | DONE |
| `CI-006` | P0 | MUST | Go binaries **MUST** be built reproducibly (pinned toolchain, `-trimpath`, fixed build IDs) and CI **MUST** verify reproducibility for release builds. The Studio build (Vite) is reproducible and verified like the Go binaries (ADR-0014). | DONE |
| `CI-007` | P0 | MUST | Dependency updates **MUST** be automated (Renovate or Dependabot) with grouping and required review; new dependencies require justification per the dependency policy in the handbook. | DONE |
| `CI-008` | P0 | MUST | Releases **MUST** be versioned per component with SemVer, generated changelogs and signed tags. | WIP |
| `CI-009` | P0 | MUST | `main` **MUST** be protected: pull requests only, passing required checks, linear history, `CODEOWNERS` review for security-sensitive paths. | WIP |

---

## 30. Non-Functional Targets

### 30.1 Reference environments

| Profile | Definition |
|---|---|
| **Low-end Android** | 2–3 GB RAM, entry-level octa-core SoC, Android 11+ (representative of entry-level devices common in emerging markets) |
| **Mid-tier Android** | Pixel 6a / Galaxy A-series class, Android 14+ |
| **iOS reference** | iPhone 11 / SE (2nd gen) class, iOS 16+ |
| **Slow network** | 750 kbit/s down, 250 kbit/s up, 300 ms RTT, 1% loss ("3G") |
| **Reference deployment** | 3 × `api` (2 vCPU, 4 GiB), 2 × `worker` (4 vCPU, 8 GiB), 2 × `fnrunner` (4 vCPU, 8 GiB), 2 × `ussd` (2 vCPU, 4 GiB), PostgreSQL 4 vCPU / 16 GiB, object storage, Valkey |
| **Reference laptop** | 4-year-old mid-range laptop, integrated GPU, Chromium-based browser |

### 30.2 Targets

| ID | Phase | Priority | Metric | Target | Status |
|---|---|---|---|---|---|
| `NFR-001` | P3 | MUST | `Plux.initialize()` with cached release | ≤ 50 ms p95 (mid-tier); ≤ 120 ms p95 (low-end) | WIP |
| `NFR-002` | P3 | MUST | Tap → first frame of a cached Plux page (≤ 300 nodes) | ≤ 100 ms p95 (mid-tier); ≤ 200 ms p95 (low-end) | WIP |
| `NFR-003` | P3 | MUST | Page build time for 300 nodes | ≤ 8 ms p95 (mid-tier) | WIP |
| `NFR-004` | P5 | MUST | Scrolling a 1,000-item Plux list | ≤ 1% janky frames at 60 Hz (mid-tier); no frame > 32 ms | WIP |
| `NFR-005` | P2 | MUST | Delta size for a single text change in one page | ≤ 2 KiB | DONE |
| `NFR-006` | P3 | MUST | Up-to-date check at app start | 1 manifest request, ≤ 1 KiB of request and response bodies (`304`-style answer); headers and the device-token request are not counted (ADR-0037) | DONE |
| `NFR-007` | P3 | MUST | Sync of a typical update (3 plugins changed) on slow network | ≤ 3 s p95 | DONE |
| `NFR-008` | P3 | MUST | Runtime memory overhead with 50 plugins installed | ≤ 30 MiB (excluding images) | WIP |
| `NFR-009` | P3 | MUST | Core package size | ≤ 5 MiB downloaded on Android (App Bundle) and ≤ 5 MiB on iOS; ≤ 10 MiB in an Android APK (`RT-061`) | DONE |
| `NFR-010` | P5 | MUST | PXL typical binding evaluation | ≤ 2 µs p95 (`PXL-004`) | WIP |
| `NFR-011` | P5 | MUST | Action interpreter overhead | ≤ 20 µs per step p95 (`ACT-008`) | WIP |
| `NFR-012` | P6 | MUST | DPoP proof creation on the device | ≤ 15 ms p95 (mid-tier) (`SEC-021`) | WIP |
| `NFR-013` | P6 | MUST | Decrypting a confidential bundle on the device | ≤ 10 ms per MiB p95 (mid-tier) (`SEC-053`); encrypted local stores within 10% of the plain stores in the P5 database and state benchmarks (`SEC-073`) | WIP |
| `NFR-020` | P2 | MUST | Manifest endpoint throughput | ≥ 5,000 req/s per `api` replica at p99 ≤ 50 ms (cache hit) | DONE |
| `NFR-021` | P2 | MUST | Publish of a 50-page plugin with deltas | ≤ 15 s p95 (`SRV-053`) | DONE |
| `NFR-022` | P7 | MUST | Function invocation overhead | warm ≤ 1 ms p99 (median of five rounds); first after deploy, after the deploy-time compile, ≤ 50 ms p99, on the CI reference runner (`FN-023`) | DONE |
| `NFR-023` | P9 | MUST | Scale of one HA installation (with CDN) | ≥ 1,000,000 active devices, ≥ 100 apps | DONE |
| `NFR-024` | P9 | MUST | Kill-switch / control propagation | ≤ 60 s p95 for online devices | DONE |
| `NFR-025` | P6 | MUST | Gateway overhead and device-request verification at the server | gateway ≤ 5 ms p95 added per request, excluding the upstream's time, at 1,000 req/s per `api` replica (`SEC-031`); DPoP and access-token verification ≤ 1 ms p95 (`SEC-022`) | WIP |
| `NFR-030` | P10 | MUST | Edit → paired device | ≤ 500 ms p95 (`DEV-010`). P10 measures from a file save in `plux dev` to the section applied and rendered on the device, over the netsim good-Wi-Fi profile, and reports the server part separately; Studio's autosave joins the measurement in P11 | DONE |
| `NFR-031` | P11 | MUST | Studio canvas frame rate | 60 fps with 100 screens / 200 plugins (`STU-120`) | WIP |
| `NFR-032` | P11 | MUST | Studio property change → canvas | ≤ 50 ms p95 (`STU-121`) | DONE |
| `NFR-033` | P1 | MUST | Incremental validation of one page | ≤ 50 ms p95 (`SCH-042`) | DONE |
| `NFR-040` | P9 | MUST | Availability of manifest and control endpoints (HA reference deployment) | 99.95% monthly | WIP |
| `NFR-041` | P3 | MUST | Telemetry cost on device | < 1% battery, < 100 KiB/day typical (`ANL-002`) | WIP |
| `NFR-050` | P17 | MUST | USSD throughput per `ussd` instance (reference node) | ≥ 1,000 key presses per second | WIP |
| `NFR-051` | P17 | SHOULD | USSD throughput per `ussd` instance (reference node) | ≥ 2,000 key presses per second | WIP |
| `NFR-052` | P17 | MUST | Plux time per USSD key press, without the institution's and third parties' time | ≤ 150 ms p95 | WIP |
| `NFR-053` | P17 | MUST | Server executor overhead (reference node) | ≤ 20 µs per action step p95 | WIP |
| `NFR-054` | P17 | MUST | Loss of a `ussd` instance during a session | no lost and no repeated step | DONE |

### 30.3 Default compile-time budgets per page

| Budget | Warning | Error (default) |
|---|---|---|
| Nodes | 1,000 | 5,000 |
| Tree depth | 32 | 64 |
| Estimated build cost | 8 ms (mid-tier) | 16 ms |
| Bundled image bytes | 1 MiB | 5 MiB |
| Concurrent animations | 10 | 30 |

### 30.4 Limits and quotas

Every size and resource in Plux is governed by one limits framework. Limits are set hierarchically — installation → organisation → app → plugin — and a lower level can only tighten a limit set above it.

| Scope | Limits (defaults in Appendix H) |
|---|---|
| **Release and bundles** | Total app release size; per-plugin bundle size; per-page section size; total and per-asset bytes; fonts; device function module size |
| **Counts** | Plugins per app; pages per plugin; nodes per page; components; locales; translation keys; functions; data sources; experiments; tags per app or plugin |
| **Device** | Device function time and memory; disk quota for releases; memory cache; local database size; outbox size; telemetry buffer; image cache |
| **Server** | Function time, memory, input and output size, HTTP calls, call depth, key-value store and rate limits; function builds; publish frequency; AI usage; API rate limits; storage and retention |

| ID | Phase | Priority | Requirement | Status |
|---|---|---|---|---|
| `LIM-001` | P2 | MUST | All limits **MUST** be defined in one registry with a key, unit, default, hard maximum and the scopes at which it can be set; the compiler, server, runtime and Studio **MUST** read limits from this registry rather than hard-coding values. A format rule — a bound the form of a value defines, such as the length of a key, name, label, password or link, rather than a quota on size, count or rate — is not a limit and **MAY** stay in code beside its check (ADR-0116). | DONE |
| `LIM-002` | P2 | MUST | Limits **MUST** be configurable at installation, organisation, app and plugin level, and a lower level **MUST NOT** be able to raise a limit set above it. | DONE |
| `LIM-003` | P2 | MUST | Publication **MUST** fail with a clear diagnostic when a release would exceed a limit, and **MUST** warn at 80% of any limit. | DONE |
| `LIM-004` | P3 | MUST | Device-side limits **MUST** be delivered in the signed app bundle and enforced by the runtime, which **MUST** degrade gracefully (evict caches, pause telemetry, refuse new outbox entries with a typed error) rather than fail. | DONE |
| `LIM-005` | P2 | MUST | Current usage against every limit **MUST** be readable through the API and shown in Studio per app and plugin (`STU-025`). | WIP |
| `LIM-006` | P9 | MUST | Changing a limit **MUST** be audited, and raising an organisation-level limit **MUST** be subject to the approval engine when a policy requires it. | DONE |

---

## 31. Standards and Compliance Mapping

Plux is designed to *support* customers' compliance; certification of a customer's app remains the customer's responsibility. This table shows which standards Plux aligns with and where.

| Standard / regulation | Relevance | Plux requirements |
|---|---|---|
| OWASP MASVS v2 (L2 + RESILIENCE), OWASP MASTG | Mobile app security baseline expected in regulated industries | §15.2–15.7, `SEC-190` |
| OWASP ASVS 5.0 (L2), OWASP API Security Top 10 (2023) | Server, API and Studio security | §15.8, `SEC-109` |
| RFC 9449 (DPoP), RFC 9068 (JWT access tokens), RFC 7638 (JWK thumbprint), RFC 8693 (token exchange), RFC 8628 (device authorization grant) | Sender-constrained tokens and identity | §15.3, `CLI-002` |
| Android Key Attestation, Play Integrity API, Apple App Attest | Device and app integrity | `SEC-002`–`SEC-004` |
| The Update Framework (TUF) | Secure software updates | §15.5 |
| PSD2 RTS on SCA (Commission Delegated Regulation (EU) 2018/389) | Strong customer authentication, dynamic linking | `SEC-027`, `SEC-028`, `PAY-004` |
| PCI DSS v4.0.1 | Card payments | `PAY-003` (SAQ A scope) |
| GDPR / DSGVO | Personal data in the EU | §15.11 |
| Other national data-protection laws (e.g. UK GDPR, Brazil's LGPD, Ethiopia's Proclamation No. 1321/2024) | Personal data outside the EU, and where it is kept | §15.11, `USSD-037`, `DEP-065`, mappings in `docs/compliance/` |
| National financial-regulator directives (electronic payments, cyber-risk, outsourcing) | Regulated customers in each jurisdiction | Self-hosting (§27), audit (§15.10), governance (§18) — mappings maintained in `docs/compliance/` |
| DORA (Regulation (EU) 2022/2554) | EU financial entities' ICT third-party risk | Self-hosting, audit export, exit (data export), incident information, documented SLAs — `docs/compliance/dora.md` |
| European Accessibility Act (Directive (EU) 2019/882), EN 301 549, WCAG 2.2 AA | Accessibility of financial and e-commerce apps | §17.2 |
| SLSA v1.0 L3, Sigstore, CycloneDX | Supply-chain integrity | §29, `DEP-001` |
| OpenTelemetry, W3C Trace Context | Observability interoperability | §19 |
| OpenAPI 3.1, GraphQL, Standard Webhooks | Integration | `DAT-002`, `SRV-002`, `SRV-063` |
| ICU MessageFormat, CLDR, XLIFF 2.0 | Localisation | §17.1 |
| W3C Design Tokens (DTCG) | Design system interchange | `THM-001` |
| RFC 8785 (JCS), RFC 6902 (JSON Patch), JSON Schema 2020-12 | Document model | §7 |
| Conventional Commits, SemVer | Engineering process | §29 |
| Apple App Store Review Guidelines (2.5.2), Google Play Device and Network Abuse policy | No downloaded native code; interpreted code only without direct platform access | `SEC-054`, `BND-009`, `FN-050` |

---

## 32. Architecture Decision Records

Significant decisions are recorded as ADRs in `docs/adr/` using MADR. These ADRs are planned; each is written before or alongside the first implementation that depends on it.

| ADR | Decision | Phase |
|---|---|---|
| 0001 | Monorepo with per-component toolchains and a top-level Makefile | P0 |
| 0002 | FlatBuffers for bundles, in a sectioned container | P1 |
| 0003 | Section-level deltas with zstd `--patch-from` (benchmarked against bsdiff and HDiffPatch) | P2 |
| 0004 | TUF-style update security with offline root keys | P2 |
| 0005 | ConnectRPC and Protocol Buffers for all APIs | P2 |
| 0006 | Modular monolith with deployable roles instead of microservices | P2 |
| 0007 | PostgreSQL as system of record and job queue; S3-compatible object storage | P2 |
| 0008 | Riverpod as the runtime state engine | P3 |
| 0009 | PXL: a typed expression language compiled to bytecode instead of embedding a scripting engine | P1 |
| 0010 | Layered widget model instead of one-to-one mirroring of Flutter | P1 |
| 0011 | Plux Functions: Rust compiled to WebAssembly; `wazero` on the server, WAMR interpreted on the device; explicit placement | P7 |
| 0012 | DPoP with hardware-backed keys plus platform attestation for device trust | P6 |
| 0013 | Plux Canvas: TypeScript WebGL2 design surface with a Flutter-compatible layout engine and conformance suite | P11 |
| 0014 | Studio on Bun with a backend-for-frontend; React and shadcn/ui | P11 |
| 0015 | Single draft with snapshots and exclusive plugin locks instead of branching (to be superseded by CRDTs in P14) | P2 |
| 0016 | Local database adapter model with Drift as default (recorded as ADR-0049) | P5 |
| 0017 | AI generation: any OpenAI-compatible model, edit operations and validation-driven repair | P12 |
| 0018 | Unified error model with registered reasons and Plux error codes | P1 |
| 0019 | Approvals bound to artifact content hashes | P9 |
| 0020 | Build-once-promote app releases as the unit of activation | P2 |
| 0021 | Sync all plugins at app start instead of lazy loading | P3 |
| 0022 | Open-core licensing: Apache-2.0 client side, AGPL-3.0 server and Studio, commercial `ee/` | P0 |
| 0023 | Mixed native/plugin screens: native slots and `PluxView` with shared exposed state | P4 |
| 0024 | No-code generated projects and shell-update detection | P4 |
| 0025 | Document schema toolchain: JSON Schema validation library, RFC 8785 canonicalisation and in-house code generation | P1 |
| 0062 | The Plux Functions host ABI (`FN-015`): imports, exports, memory, errors and versioning | P7 |
| 0063 | Function builds, provenance and signing: the `builder` role, vendoring, reproducibility, the function-artifact key | P7 |
| 0064 | Function isolation: `fnrunner`, the `egress` role, limits, key-value host calls, threat-model delta | P7 |
| 0065 | Imported signing keys in `signing/` and the Apple fraud-metric receipt | P7 |
| 0066 | Localisation engine: CLDR data per app locale in the bundle, MessageFormat, Flutter's widget strings without `flutter_localizations` | P8 |
| 0067 | Calendar systems: Gregorian, Ethiopian, Islamic Umm al-Qura and Persian behind one interface | P8 |
| 0068 | Translation workflow: statuses in the document, roles and permissions, XLIFF/ARB/JSON/CSV | P8 |
| 0069 | Accessibility checks at publish, waivers, the report and runtime semantics | P8 |
| 0070 | Golden tests: harness, canonical renderer, server baselines and the publish gate | P8 |
| 0071 | Catalogue completion: the widget catch-up, widget packages and `catalogue-check` | P8 |
| 0072 | P9 scope: Phase P16 for mini-apps; `SEC-191` to P12; `DX-005` and `DEP-060` withdrawn | P9 |
| 0123 | Text channels: one design, a class per element, USSD first, the role `ussd` | P17 |
| 0124 | Execution of signed releases on the server, pinned by action conformance vectors | P17 |
| 0125 | Server runtimes: identity, keys, sync and confidential bundles | P17 |
| 0126 | Identity on USSD: auth delegate, sealed PIN, session-bound tokens, SIM swap, strong customer authentication | P17 |
| 0127 | USSD under the `maximum` profile: audited exceptions and factors | P17 |
| 0128 | The user-data store: Plux-hosted or institution-hosted | P17 |
| 0129 | Gateway adapters, the SMPP client, operator profiles and switching of providers | P17 |
| 0130 | USSD push, SMS and `sendSms` | P17 |
| 0131 | Short codes, routing, menus and the handoff from the app | P17 |
| 0132 | Phases P13, P14 and P15 are parked, to be reviewed; `SAAS-001` to P16 | P11 |
| 0133 | A free model is one with open weights, and what the evaluation gate proves | P12 |
| 0134 | The `ai` role: no listener, no signer, and providers reached only through `egress` | P12 |
| 0135 | AI output is a proposal that a person accepts, change by change | P12 |
| 0136 | The MCP server is a local command that reads and proposes (parked) | – |
| 0145 | A person can confirm any act of an application, and the application can check it itself | P17 |
| 0150 | An application may have its calls passed on unchanged or sealed | P6 |
| 0151 | An application can permit plugin releases itself | P6 |
| 0152 | The runtime keeps the application's session, signs each call and seals a typed secret | P6 |
| 0153 | The assertion can name the proven keys of a device | P6 |
| 0154 | A data source says how its server writes money | P5 |
| 0155 | Signals for an independent watch, and the owner's stop key | P6 |

---

## 33. Repository Layout

```
plux/
├── AGENTS.md                  # working agreement for humans and AI agents
├── CLAUDE.md                  # imports AGENTS.md; Claude Code specifics
├── README.md, CONTRIBUTING.md, SECURITY.md, CODE_OF_CONDUCT.md, LICENSE
├── Makefile                   # single entry point: check, test, gen, build, release-notes (dev from P2)
├── go.work                    # joins the Go modules backend/ and tools/
├── pubspec.yaml, pubspec.lock # Dart pub workspace root (one lockfile for all packages and apps)
├── analysis_options.yaml      # shared strict Dart analysis
├── .golangci.yml              # shared Go lint configuration
├── coverage.json              # coverage floors per toolchain (QA-001)
├── cliff.toml                 # release-note generation per component (CI-008)
├── REUSE.toml, LICENSES/      # licence of every path (ADR-0022), REUSE-checked
├── scripts/                   # commit-message check and other small scripts
├── docs/
│   ├── requirements.md        # this specification — source of truth
│   ├── WORKLOG.md             # current focus and hand-off notes
│   ├── engineering/           # handbook: context, invariants, standards, security, testing, dependencies, workflow, CI
│   ├── adr/                   # architecture decision records
│   ├── legal/                 # contributor licence agreement
│   ├── assets/                # figures and brand assets
│   ├── security/              # threat model, MASVS/ASVS checklists, key ceremonies
│   ├── compliance/            # mapping documents (GDPR, national laws, DORA, EAA, PCI)
│   ├── functions/             # Functions ABI and SDK documentation
│   ├── benchmarks/            # committed benchmark results and methodology
│   └── runbooks/              # operational runbooks per alert and failure mode
├── schema/
│   ├── json/                  # JSON Schemas for documents and the signed manifest (App. B.3)
│   ├── widgets/               # widget descriptors (Layer 1, Layer 2)
│   ├── fbs/                   # FlatBuffers IDL for bundles
│   └── testdata/              # cross-language conformance vectors
├── proto/plux/v1/             # API contract
├── backend/                   # Go module: plux-server, plux CLI, compiler
│   ├── cmd/plux-server/
│   ├── cmd/plux/
│   └── internal/              # modules listed in §6.3
├── sdk/fn/                    # Functions SDK: the Rust crate plux-fn
├── tools/                     # Go module, standard library only: reqtrace (spec lint, traceability), covgate, policy checks
├── packages/                  # Dart packages (pub workspace members)
│   ├── plux_flutter/          # core runtime
│   ├── plux_devtools/  plux_security/  plux_db_drift/
│   ├── plux_lottie/  plux_rive/  plux_maps/  plux_charts/  plux_components/  plux_media/  plux_scanner/  plux_location/  plux_payments/
│   └── plux_functions/        # on-device WASM interpreter (optional)
├── apps/
│   ├── plux_dev/              # Plux Dev companion app
│   ├── plux_bank/             # reference financial host app
│   ├── plux_express/          # reference delivery host app
│   └── starter/               # minimal host app
├── studio/                    # Bun workspace
│   ├── apps/web/              # React SPA
│   ├── apps/bff/              # Bun backend-for-frontend
│   └── packages/              # brand, ui (shadcn), canvas (Plux Canvas + layout engine), api-client, schema types, pxl language service
├── ee/                        # enterprise-edition modules (commercial license)
├── wallet/                    # the wallet system: separate product with its own specification and rules
├── coordination/              # requests between parallel sessions
├── deploy/
│   ├── compose/  helm/  terraform/
│   └── observability/         # Grafana dashboards, Prometheus rules
├── test/
│   ├── e2e/  load/  security/  compat/  layout-conformance/
└── .github/                   # workflows (CI, Scorecard, release), Dependabot, CODEOWNERS, templates
```

---

## 34. Decisions, Editions and Risks

### 34.1 Decisions taken

| Decision | Outcome | Record |
|---|---|---|
| Delta algorithm | Section-level content addressing plus zstd `--patch-from` for changed sections. One small library on the device serves both transport compression and patching; decoding is fast and memory-light; bsdiff is slow, memory-hungry and tuned for executables rather than structured data. Benchmarks against bsdiff and HDiffPatch remain as verification (`QA-007`). | ADR-0003 |
| Functions toolchain | Rust (`wasm32-wasip1`) with `wasm-opt`: modules are far smaller and faster than Go's, as measured in plan p7 §2.3, and the full standard library and the crate ecosystem remain available. Go and TinyGo were rejected for module size and start time. | ADR-0011 |
| Function placement | Each function runs on the `server` or on the `device`, never both implicitly. | ADR-0011 |
| Studio canvas | Plux Canvas: a TypeScript WebGL2 design surface with a Flutter-compatible layout engine and a conformance suite; no Flutter Web build. The device is the source of truth. | ADR-0013 |
| Default AI provider | OpenAI-compatible API as the primary interface; recommended free defaults are a local Ollama model and a hosted open-weight model; any paid provider can be configured. | ADR-0017, ADR-0133 |
| Analytics store | PostgreSQL by default; ClickHouse as the supported alternative above roughly 10 million events per day. | ANL-010 |
| Name and brand | "Plux" with the wordmark and tokens of Appendix J. | Appendix J |

### 34.2 Editions and licensing

Plux is developed in **one public repository**, including this specification, under an **open-core** model (ADR-0022):

| Part | License | Rationale |
|---|---|---|
| Runtime packages, CLI, schema, Functions SDK | Apache-2.0 | Anyone can ship the runtime inside their apps without copyleft obligations, maximising adoption. |
| Server and Studio core | AGPL-3.0 | Free to self-host and modify; a hosted derivative must publish its changes. Organisations that cannot accept AGPL can obtain a commercial license. |
| Enterprise features (`ee/` directory) | Commercial license | Source visible; production use requires a license. |

| ID | Phase | Priority | Requirement | Status |
|---|---|---|---|---|
| `GOV-032` | P0 | MUST | Security capabilities — DPoP, attestation, signed and anti-rollback updates, sandboxing, encryption — **MUST** be part of the open-source core and **MUST NOT** be gated by edition. | WIP |
| `GOV-033` | P9 | MUST | Enterprise-edition code **MUST** live under `ee/` with a clean interface boundary, so the open-source core builds, tests and runs without it; enterprise features **MUST** be enabled only by the offline license file (`GOV-030`). | DONE |
| `GOV-034` | P0 | MUST | Contributions **MUST** be accepted under a Contributor License Agreement that permits dual licensing. | WIP |

Candidate enterprise-edition features are SSO/SCIM, advanced approval policies, SIEM export, the air-gapped installation bundle, mini-app mode for third-party partners, and HA support tooling. The final split is recorded in ADR-0022 before P9, and reviewed legally before the first public release.

### 34.3 Risks

| Risk | Impact | Mitigation |
|---|---|---|
| Store policy interpretation changes regarding server-driven UI | High | Ship data only (`SEC-054`); policy lints; documentation of responsible use; kill switch. |
| Attestation provider changes or outages | Medium | Provider abstraction, policy-driven outage handling (`SEC-009`), monitoring. |
| Scope size for a small team | High | Strict phasing; each phase demonstrable; Studio last; `SHOULD`/`MAY` deferrable. |
| Flutter breaking changes | Medium | Pinned SDK, coverage table, quarterly upgrades, compatibility tests (`QA-010`). |
| Performance claims not met on low-end devices | High | Benchmarks from P3 on real low-end devices; budgets enforced at compile time. |
| A free AI model or its host becomes unavailable | Low | Free means open weights (`AI-007`), so another host or a local copy serves the same model; OpenAI-compatible interface. |
| Canvas layout diverges from device rendering | Medium | Layout conformance suite in CI (`STU-005`); device preview is authoritative. |
| Operators' USSD gateways differ from the assumed interfaces | Medium | Two configurable interfaces (SMPP, HTTP) with a profile per operator, a contract suite, and an onboarding guide (`USSD-004`–`USSD-009`). |
| A PIN typed on USSD is visible on the screen and readable by the operator | High | A property of the channel, stated in the preview (`USSD-039`). The institution verifies the PIN; SIM-swap checks, lockout, risk limits and exceptions limit the damage (`USSD-020`–`USSD-028`). |
| SIM swap takes over the possession factor | High | SIM-swap query and block window; a policy for unknown answers (`USSD-024`); approval in the registered app (`USSD-028`). |
| On-device interpreter too slow for heavy functions | Medium | Performance target `FN-056`; heavy logic stays server-placed. |

---

## 35. Glossary

| Term | Meaning |
|---|---|
| Action graph | A typed, bounded graph of actions run in response to a trigger. |
| App release | An immutable, validated set of plugin versions plus app-level resources; the unit devices activate. |
| Assurance level (AL0–AL3) | The server's confidence in a device based on attestation and risk signals. |
| Baseline release | A release embedded in the host app at build time for offline first launch. |
| Break-glass | An audited emergency action taken without prior approval, followed by mandatory review. |
| Bundle (`.pxb`) | A compiled, signed, sectioned FlatBuffers container for a plugin version or app resources. |
| Channel | A release stream within an environment. |
| Confidential bundle | A bundle encrypted per release and delivered only to sufficiently assured devices. |
| Control document | A small signed document for kill switches, mandatory updates and flags, checked frequently. |
| Delta | A patch transforming an installed bundle into a newer one. |
| DPoP | Demonstrating Proof of Possession (RFC 9449): binds tokens to a client key. |
| Ghost screen | A translucent representation, on a plugin canvas, of a screen in another plugin that is linked to this plugin. |
| Last known good | The previous release kept on the device for automatic rollback. |
| Layer 1 / 2 / 3 | Core mirrored Flutter widgets / Plux components / host-registered custom widgets. |
| Manifest | The signed description of the release a device should run. |
| Native route | A host-app screen known to Plux so plugin pages can navigate to it. |
| Native slot | A host-app widget placed inside a plugin page and rendered natively. |
| Placement | Where a Plux Function runs: `server` or `device`. |
| Plux Canvas | Studio's design surface with a Flutter-compatible layout engine. |
| Route name | A screen's app-wide unique name, used to open it without naming its plugin. |
| PXL | Plux Expression Language. |
| RASP | Runtime application self-protection: on-device detection of tampering and hostile environments. |
| SCA | Strong customer authentication (two of possession, knowledge, inherence). |
| Screen model | What the server executor produces for a text channel: title, text, one input or a list of choices, and whether the session ends. |
| Section | An independently hashed and patchable part of a bundle (e.g. one page). |
| Server runtime | An enrolled `ussd` instance group with keys of its own that receives releases as devices do. |
| Short code | The number a person dials to open an app over USSD, e.g. `*878#`. |
| Text channel | A way to use an app through text and typed replies instead of widgets; USSD is the first. |
| TUF | The Update Framework, a specification for secure software update systems. |

---

## 36. Text Channels and USSD

A **text channel** lets a person use an app through text and typed replies instead of widgets. USSD is the first one: any GSM handset, no data connection, no installation. The design is the same for later channels such as SMS or a messaging service; what is particular to USSD stands in §36.5 to §36.9. Decisions: [ADR-0123](adr/0123-text-channels-and-ussd.md) to [ADR-0131](adr/0131-short-codes-routing-and-handoff.md).

### 36.1 One design, several channels

```mermaid
flowchart LR
  D[Documents: pages, actions, state, data] --> C[Compiler: classes and channel settings]
  C --> R[(One signed release)]
  R --> F[Flutter runtime: widgets]
  R --> X[Server executor in Go]
  X --> M[Screen model]
  M --> U[USSD renderer: numbered text screens]
  U <--> G[Gateway adapter] <--> P[Handset]
  X --> GW[Secure gateway] --> A[Customer APIs]
```

Every widget and action has one class per text channel:

| Class | Behaviour | Examples |
|---|---|---|
| `native` | Runs as it is | `Text`, `TextField`, buttons and lists as numbered choices, `If`, `ForEach`, `FormScope`; `apiCall`, `setState`, `navigate`, `submitForm` |
| `silent` | Dropped; children are kept | Layout and animation widgets, `Image`, `Icon`; `haptic`, `startAnimation`, `sync` |
| `mapped` | An automatic equivalent | `biometricAuth` → PIN step; `openDialog` → its own screen; `TabBar` → menu; `AmountInput` → validated entry; `openUrl` → SMS with the link; `signTransaction` → USSD strong customer authentication |
| `blocked` | A developer decides before the plugin can be published | Camera, files, maps, video, native slots and routes, live streams |

| ID | Phase | Priority | Requirement | Status |
|---|---|---|---|---|
| `CHN-001` | P17 | MUST | One set of documents and one signed release **MUST** serve the Flutter channel and every enabled text channel. Pages, actions, state, data sources, functions and translations are never authored a second time for a channel. | DONE |
| `CHN-002` | P17 | MUST | Every widget and action descriptor **MUST** declare, for each text channel, one class: `native` (runs as it is), `silent` (dropped, children kept), `mapped` (an automatic equivalent, named in the descriptor) or `blocked` (needs a developer decision, with its reason). `make gen` **MUST** fail when a descriptor lacks the class of a registered channel. | DONE |
| `CHN-003` | P17 | MUST | Each `mapped` element **MUST** have one specified equivalent (Appendix C and D), pinned by render vectors. | DONE |
| `CHN-004` | P17 | MUST | `silent` elements **MUST** be dropped with their children kept; `silent` actions **MUST** complete as successful no-ops and appear in traces. | DONE |
| `CHN-005` | P17 | MUST | For each enabled channel the compiler **MUST** report every `blocked` element reachable from the channel's entry points, with its path and the available fixes (`PLX-2400`). Publishing the plugin **MUST** fail until each one is hidden on the channel or has an alternative. | DONE |
| `CHN-006` | P17 | MUST | An element **MAY** carry channel settings: a label, a text form, `hide`, or an alternative that runs only on the channel. They are document fields, validated, compiled and signed with the release; an alternative is type-checked like the element it replaces (`PLX-2401`). | DONE |
| `CHN-007` | P17 | MUST | Text channels **MUST** be opt-in per plugin. An enabled plugin brings all its pages, except pages excluded one by one; a page **MAY** be marked for the channel only, and device runtimes then never open it (`PLX-2404`). | DONE |
| `CHN-008` | P17 | MUST | A route into content that is hidden, excluded or refused by a guard **MUST** end on a configurable "available in the app" screen, optionally with a link sent by SMS, never on an error or an empty screen. | DONE |
| `CHN-028` | P17 | MUST | The session engine, the executor and the classification **MUST** be channel-neutral: a second, test-only text channel runs the conformance and session suites without a change to them. | DONE |
| `CHN-032` | P17 | MUST | Features used only by text channels **MUST** be listed in the manifest separately from `required_features` (`BND-008`), so that they never make a device refuse a release. | DONE |

### 36.2 Execution and sessions

The executor produces a **screen model**, never widgets: a title, text, one input or a list of choices, and whether the session ends. A channel's renderer turns it into what the channel can show.

| ID | Phase | Priority | Requirement | Status |
|---|---|---|---|---|
| `CHN-009` | P17 | MUST | The server **MUST** execute the same signed release as the devices, with an executor whose state, form, navigation and action behaviour equals the runtime's. Shared **action conformance vectors** (`schema/testdata/actions/`) pin the behaviour and run on both engines, as the PXL vectors do (`PXL-007`). | DONE |
| `CHN-010` | P17 | MUST | The executor **MUST** verify a bundle's signature and hashes before it parses anything beyond the container header (`SEC-052`), and **MUST** refuse a release that lists a channel feature it does not support, keeping the last compatible one. | DONE |
| `CHN-011` | P17 | MUST | The action bounds of `ACT-005` and the retry policies of `ACT-006` **MUST** apply on the server. A run is cancelled when its session ends, unless the slow-call policy has detached it (`CHN-020`). | DONE |
| `CHN-012` | P17 | MUST | Live session state **MUST** be held in Valkey, encrypted with a key of the app, expiring with the session, so that a session survives the restart of an instance or a move to another one. When the state cannot be read or written the session **MUST** fail closed (`PLX-4501`); there is no in-memory fallback. | DONE |
| `CHN-013` | P17 | MUST | A session **MUST** stay on the release it started with; a release published meanwhile serves the next session. | DONE |
| `CHN-014` | P17 | MUST | A repeated or retried delivery of a gateway request **MUST** return the stored screen and never run an action again. Mutating calls carry an idempotency key derived from the session, the step and the node. | DONE |
| `CHN-019` | P17 | MUST | On text channels, data sources **MUST** be reached only through the secure gateway (`SEC-030`); a direct route is refused at publish and at run time. | DONE |
| `CHN-020` | P17 | MUST | A call that exceeds the channel's time budget **MUST** follow the app's configured policy (for a shared short code, the organisation's): the run continues in the background and its result goes by SMS, or the session ends with an error screen. The budget comes from the limits registry. | DONE |
| `CHN-025` | P17 | MUST | A function placed on the device (`FN-050`) **MUST** run in `fnrunner` for a text-channel session, with the same input, output and limits. | DONE |
| `CHN-026` | P17 | MUST | Messages, numbers, dates and calendars **MUST** be formatted on the server by the rules of the runtime (§17), pinned by shared vectors. | DONE |
| `CHN-033` | P17 | SHOULD | The executor **SHOULD** keep the most recently used releases decoded in memory, up to a registry limit; confidential ones are kept in memory only. | DONE |

### 36.3 User data

| ID | Phase | Priority | Requirement | Status |
|---|---|---|---|---|
| `CHN-015` | P17 | MUST | Actions on device storage (local database, key-value store, saved state) **MUST** work on text channels through the **user-data store**. A plugin that uses them cannot be enabled on a text channel until its app has chosen a store mode (`PLX-2403`); no mode is a silent default. | DONE |
| `CHN-016` | P17 | MUST | In the **Plux-hosted** mode the store **MUST** hold only what device storage would hold, partitioned and encrypted per app, with versioned writes, retention limits, and export and erasure for data-subject requests (`SEC-162`). No app reads another app's data, even on a shared short code. | DONE |
| `CHN-017` | P17 | MUST | In the **institution-hosted** mode storage actions **MUST** call the storage delegate the app configures (an endpoint or a Plux Function) over mutual TLS through `egress`, with the documented contract: get, list, put and delete per user and collection, with versions, and erase and export per user, to which a data-subject request is handed over (`SEC-162`). Plux keeps none of the data. | DONE |
| `CHN-018` | P17 | MUST | User data **MUST** be keyed by the end-user identity the auth delegate returns, so that it follows the person across channels. Data kept on the phone stays on the phone. | DONE |
| `CHN-031` | P17 | MUST | Concurrent writes to user data **MUST** use optimistic concurrency in both store modes (`PLX-5601`). A person has one text session per app and channel; a new contact ends the old one. | DONE |

### 36.4 Users, governance, messages and measurement

| ID | Phase | Priority | Requirement | Status |
|---|---|---|---|---|
| `CHN-021` | P17 | MUST | On text channels the auth delegate **MUST** supply the user context (`user.*`). When the app requires consent, it is asked at the first contact, stored per user, and respected by telemetry (`SEC-161`). | DONE |
| `CHN-022` | P17 | MUST | Text channels **MUST** emit the runtime's telemetry events (`ANL-001`) tagged with the channel. Sensitive fields are stripped (`ANL-003`), and a phone number appears only as a hash keyed per app. | DONE |
| `CHN-023` | P17 | MUST | Rollouts, experiments and flags **MUST** assign a text-channel user by end-user ID or, before sign-in, by the keyed hash of the number. | DONE |
| `CHN-024` | P17 | MUST | Kill switches **MUST** apply to text channels, and each app **MUST** have a switch that pauses one channel without affecting the others. | DONE |
| `CHN-027` | P17 | MUST | The action `sendSms` **MUST** be available on every channel. It sends a template declared in the plugin through the app's SMS adapter, with consent, limits and an audit entry. It needs the capability `sms`; the recipient is the caller's own verified number, and any other recipient needs the separately approved capability `sms.anyRecipient`. A device never supplies free text. A phone sends only where the SMS settings of the environment allow it (`from_devices`, off by default). | DONE |
| `CHN-029` | P17 | MUST | The approval of a release **MUST** show, for each enabled channel, the preview of the changed flows and their difference to the previous release. | DONE |
| `CHN-030` | P17 | MUST | Sessions, screens, push prompts and SMS **MUST** be metered per app and organisation. | DONE |

### 36.5 The USSD role and its gateways

No operator publishes its gateway specification, and no contract is assumed. What a contract settles is which of the known interfaces the operator uses, and the values it needs: addresses, credentials, field names, limits. The interfaces are implemented completely; an operator is a profile.

| ID | Phase | Priority | Requirement | Status |
|---|---|---|---|---|
| `USSD-001` | P17 | MUST | USSD **MUST** run in the role `ussd` of `plux-server`, deployable and scalable on its own, under the layering rule L-8 (§6.7). | DONE |
| `USSD-002` | P17 | MUST | All gateways **MUST** be reached through one adapter interface: begin, continue, end, abort, push, SMS, delivery reports and SIM-swap queries. Each adapter declares which of them it supports; a missing one is reported with `PLX-3203`, never ignored. | DONE |
| `USSD-003` | P17 | MUST | A **simulator** **MUST** implement the adapter interface with configurable operator profiles (screen limits, timeouts, encodings, push, SMS), and serve tests, the CLI and Studio. | DONE |
| `USSD-004` | P17 | MUST | A configurable **HTTP gateway adapter** **MUST** support JSON, XML and form requests and replies, field mapping, continue and end markers, mutual TLS, HMAC request signatures and an IP allowlist. XML is parsed without external entities, and size and depth are bounded. | DONE |
| `USSD-005` | P17 | MUST | An **SMPP** 3.4 and 5.0 client **MUST** support USSD sessions: `bind_transceiver`, `enquire_link`, `deliver_sm`, `submit_sm`, `data_sm`, the parameters `ussd_service_op` and `its_session_info`, windowing, reconnection with back-off, and TLS where the operator offers it. Its decoder is bounded and fuzzed. | DONE |
| `USSD-006` | P17 | MUST | An **Africa's Talking** adapter **MUST** support USSD and SMS over the provider's public API. | DONE |
| `USSD-007` | P17 | MUST | An **Ethio Telecom** profile **MUST** exist over SMPP and over HTTP, with every operator-specific value configurable, and pass the adapter contract suite. | DONE |
| `USSD-008` | P17 | MUST | A **Safaricom Ethiopia** profile **MUST** exist over SMPP and over HTTP, with every operator-specific value configurable, and pass the adapter contract suite. | DONE |
| `USSD-009` | P17 | MUST | An operator onboarding guide **MUST** state what to request from each operator, how to fill in and test each profile, the acceptance tests to run, and the steps to production. | DONE |
| `USSD-010` | P17 | MUST | A short code **MUST** have exactly one active provider. A standby provider **MAY** be configured; switching is an approved and audited configuration change, never automatic. Adapter instances of one provider stand in for each other. | DONE |
| `USSD-011` | P17 | MUST | Gateway traffic **MUST** be accepted only from an authenticated connection (mutual TLS or SMPP credentials, plus the IP allowlist, plus the provider's signature where it signs; `PLX-3202`). The caller's number is trusted only from such a connection and normalised to E.164. | DONE |
| `USSD-040` | P17 | MUST | The role **MUST** resist abuse and overload: sessions per number and hour, rate limits per code, connection limits per adapter, and back-pressure that ends new sessions with a short message while running ones continue. | DONE |

### 36.6 Short codes, menus and screens

| ID | Phase | Priority | Requirement | Status |
|---|---|---|---|---|
| `USSD-012` | P17 | MUST | Registering a short code **MUST** need a proof of ownership (a verification dial through the adapter, or the provider's confirmation of the route) and the approval of an installation administrator. | DONE |
| `USSD-013` | P17 | MUST | A short code **MUST** open one app or an organisation's menu of apps; sub-codes lead to a plugin or a page through the app. A root code never opens a bare plugin (`PLX-3201`). Routes are run-time configuration: validated, audited, and changed without a new release. | DONE |
| `USSD-014` | P17 | MUST | An app's USSD home menu **MUST** be generated from its enabled plugins, and be reorderable and relabelled; the organisation's menu of a shared code likewise. | DONE |
| `USSD-015` | P17 | MUST | A screen **MUST** show the page title and hold at most one input. Lists become numbered choices; long text and long lists are split across screens with `98 More` and `0 Back`, whose labels the page or app **MAY** change. | DONE |
| `USSD-016` | P17 | MUST | The character budget of a screen **MUST** come from the limits registry, per encoding, and be lowered by the gateway's profile. GSM-7 or UCS-2 is chosen for each screen from its content, no text is transliterated, and no screen exceeds its budget. | DONE |
| `USSD-017` | P17 | MUST | Typed inputs (phone number, amount, IBAN, date, bounded number, choice) **MUST** be validated on the server; an invalid entry shows the same prompt again with an error line. | DONE |
| `USSD-018` | P17 | MUST | When an app has several languages, the language **MUST** be chosen at the first dial, remembered for the user and changeable from the menu. | DONE |
| `USSD-019` | P17 | MUST | Plux's own share of each response **MUST** stay within `ussd.responseBudgetMs`. A critical flow that is interrupted sends an SMS with its state. | DONE |

### 36.7 Identity, PIN and sensitive actions

USSD has no encryption between the handset and the operator, and it shows what is typed. The design assumes that a PIN can be seen on that way, and limits what it is worth: the institution verifies it, the token it yields is useless outside the session, and sensitive actions need further conditions.

| ID | Phase | Priority | Requirement | Status |
|---|---|---|---|---|
| `USSD-020` | P17 | MUST | The caller **MUST** be identified by the number the operator passes. Each app configures an **auth delegate** (an endpoint or a Plux Function) that verifies the PIN and returns the end-user token and the user context. Plux never stores a PIN and implements no end-user login (`HST-010`). The institution's application can end the running sessions of a person (ADR-0146). | DONE |
| `USSD-021` | P17 | MUST | A PIN **MUST** be sealed to the institution's registered public key inside the `ussd` process, bound to the session and a nonce, and sent over mutual TLS — or, where the institution runs its own gateway, inside that gateway, so that the role never holds it (ADR-0146). It is a sensitive value: never logged, traced, persisted or written to Valkey (`SEC-092`). | DONE |
| `USSD-022` | P17 | MUST | End-user tokens on USSD **MUST** be short-lived and bound to the runtime's key and to the session. Every call carries a proof that names the session, signed through `signing/`; a token presented for another session or runtime, or after its expiry, is refused (`PLX-6306`). | DONE |
| `USSD-023` | P17 | MUST | PIN attempts **MUST** be limited and locked out per number and app (`PLX-6300`, `PLX-6301`), and requests rate-limited per number and per code. | DONE |
| `USSD-024` | P17 | MUST | Before a sensitive action the adapter's SIM-swap capability **MUST** be queried. A swap within the block window refuses the action (`PLX-6302`); an unknown answer follows the security setting `ussdSimSwapUnknown` (`PLX-6303`). | DONE |
| `USSD-025` | P17 | MUST | Sensitive actions **MUST** work on USSD only when the app opts in, within the risk limits it sets (amount, number per day; `PLX-6310`), and with a complete audit trail. | DONE |
| `USSD-026` | P17 | MUST | Under the `maximum` profile, and for a guard that needs a higher assurance level than the session has, USSD **MUST** need an **exception** per app, optionally per guard. It is off by default, approved with a WebAuthn step-up, shown with a distinct warning, audited, and effective only for the factors it names (`PLX-6304`, `PLX-6305`). | DONE |
| `USSD-027` | P17 | MUST | `signTransaction` on USSD **MUST** be USSD strong customer authentication: amount and payee are shown and bound into the PIN verification (dynamic linking), the institution approves both together, and the upstream receives the server's verified assertion marked as USSD (`PLX-6307`). | DONE |
| `USSD-028` | P17 | SHOULD | A USSD action of high risk **SHOULD** be able to require the approval of the same person in the registered app at `AL2`. | DONE |
| `USSD-039` | P17 | MUST | The USSD preview **MUST** state on every PIN step that USSD cannot hide what is typed. | DONE |

### 36.8 Push and SMS

| ID | Phase | Priority | Requirement | Status |
|---|---|---|---|---|
| `USSD-029` | P17 | MUST | Network-initiated USSD (**push**) **MUST** have each kind of use off by default and enabled separately, with approval: confirmations of the user's own action, prompts started by the server, and a PIN inside a push. Consent per number, rate limits, quiet hours and the app's registered name on every push screen apply to all; a PIN is asked only within `ussdPushPinWindowSeconds` of an action the user started. Every push is audited (`PLX-6308`). | DONE |
| `USSD-030` | P17 | MUST | Receipts, results of slow calls and links **MUST** go by SMS through the adapter; delivery reports are recorded where the provider sends them. Message bodies are not kept after delivery. | DONE |

### 36.9 Server runtimes, residency and the app

| ID | Phase | Priority | Requirement | Status |
|---|---|---|---|---|
| `USSD-031` | P17 | MUST | **Server runtimes** **MUST** be a type of identity separate from devices: enrolled by an installation administrator with step-up, identified by mutual TLS and workload identity, and revocable (`PLX-6309`). | DONE |
| `USSD-032` | P17 | MUST | A server runtime's keys **MUST** live in the signing backend. The security setting `runtimeKeyBackend` refuses the file backend under `strict` and `maximum`, and requires PKCS#11 under `maximum`. | DONE |
| `USSD-033` | P17 | MUST | Confidential releases (`SEC-053`) **MUST** reach an enrolled runtime with the content key wrapped to that runtime, so that a key wrapped for a device never opens for a runtime, or the reverse. They are decrypted only in memory, every unwrap is audited, and revocation and rotation take effect within the propagation target of the control document. | DONE |
| `USSD-034` | P17 | MUST | Server runtimes **MUST** sync like devices: update metadata, control document, kill switches, rollouts and experiments. | DONE |
| `USSD-035` | P17 | MUST | An app **MAY** have only the USSD channel; no Flutter project is generated for it, and the Flutter channel can be added later without changing its documents. | DONE |
| `USSD-036` | P17 | MUST | An app **MUST** be able to offer, when the phone has no data connection, to continue the current flow over USSD by dialling its sub-code; where the platform does not let an app dial USSD, the runtime shows the code. | DONE |
| `USSD-037` | P17 | MUST | An installation **MUST** be able to declare its data-residency region. Studio and the CLI warn when an adapter, storage delegate or auth delegate endpoint is declared outside it. | DONE |
| `USSD-038` | P17 | MUST | Sessions from allowlisted test numbers **MUST** be able to stream to the dev tools (`DEV-020`) with the same redaction as device sessions. | DONE |

---

## Appendix A — Plux Document Example

A loan calculator page in the `loans` plugin and one of its action graphs, as two files of the Git layout (`SCH-006`). Identifiers are shortened for readability; real identifiers are UUIDv7. The complete, valid project is `schema/testdata/documents/loan-calculator`, and every property is described in `docs/reference/document-schema.md`.

`plugins/loans/pages/calculator.page.json`:

```json
{
  "schemaVersion": "1.0.0",
  "kind": "page",
  "id": "01J…calc",
  "key": "calculator",
  "route": "loan-calculator",
  "pageKind": "screen",
  "title": { "$t": "01J…tk-title" },
  "security": { "secure": false, "requiresAssurance": "AL1" },
  "params": [
    { "id": "01J…p1", "name": "productId", "type": "string", "required": true, "mock": "personal-loan" }
  ],
  "state": [
    { "id": "01J…s1", "name": "amount", "type": "decimal", "default": "50000", "persistence": "memory" },
    { "id": "01J…s2", "name": "months", "type": "int", "default": 12 },
    { "id": "01J…s3", "name": "result", "type": "LoanSchedule?", "default": null }
  ],
  "root": {
    "id": "01J…n1", "type": "Scaffold",
    "slots": {
      "appBar": {
        "id": "01J…n2", "type": "AppBar",
        "slots": { "title": { "id": "01J…n3", "type": "Text", "props": { "data": { "$t": "01J…tk-title" } } } }
      },
      "body": {
        "id": "01J…n4", "type": "Column",
        "props": { "crossAxisAlignment": "stretch", "spacing": { "$token": "space.md" } },
        "children": [
          {
            "id": "01J…n5", "type": "AmountInput", "testId": "amount",
            "props": {
              "label": { "$t": "01J…tk-amount" },
              "currency": "ETB",
              "value": { "$expr": "page.amount" },
              "min": "1000", "max": "5000000"
            },
            "events": { "onChanged": { "$graph": "01J…g-set-amount" } }
          },
          {
            "id": "01J…n6", "type": "Slider", "testId": "months",
            "props": { "min": 3, "max": 60, "divisions": 19, "value": { "$expr": "double(page.months)" } },
            "events": { "onChanged": { "$graph": "01J…g-set-months" } }
          },
          {
            "id": "01J…n7", "type": "FilledButton", "testId": "calculate",
            "slots": { "child": { "id": "01J…n8", "type": "Text", "props": { "data": { "$t": "01J…tk-calculate" } } } },
            "events": { "onPressed": { "$graph": "01J…g-calculate", "concurrency": "drop" } }
          },
          {
            "id": "01J…n9", "type": "If",
            "props": { "condition": { "$expr": "page.result != null" } },
            "slots": {
              "then": {
                "id": "01J…n10", "type": "MoneyText",
                "props": { "value": { "$expr": "page.result.monthlyPayment" }, "style": { "$token": "type.headlineMedium" } }
              }
            }
          }
        ]
      }
    }
  }
}
```

`plugins/loans/actions/calculate.graph.json`:

```json
{
  "schemaVersion": "1.0.0",
  "kind": "actionGraph",
  "id": "01J…g-calculate",
  "key": "calculate",
  "page": "01J…calc",
  "steps": [
    {
      "id": "call", "action": "invokeFunction",
      "input": {
        "function": "loan.calculateSchedule@prod",
        "args": { "principal": { "$expr": "page.amount" }, "annualRate": { "$expr": "flags.loanBaseRate" }, "months": { "$expr": "page.months" } }
      },
      "onSuccess": "store", "onError": "showError"
    },
    { "id": "store", "action": "setState", "input": { "path": "page.result", "value": { "$expr": "steps.call.output" } }, "next": "track" },
    { "id": "track", "action": "trackEvent", "input": { "name": "loan_calculated", "props": { "months": { "$expr": "page.months" } } } },
    { "id": "showError", "action": "showSnackbar", "input": { "message": { "$expr": "steps.call.error.message" } } }
  ]
}
```

---

## Appendix B — Bundle Container

The container layout below is normative. The FlatBuffers schemas of the individual sections are deliberately **not** fixed in this specification: they are designed in P1 under the principles `BND-011`–`BND-018`, recorded in ADR-0002 and maintained in `schema/fbs/`.

### B.1 Container layout

| Offset | Size | Field | Notes |
|---|---|---|---|
| 0 | 4 | `magic` | ASCII `PLUX` |
| 4 | 2 | `container_version` | uint16, little-endian |
| 6 | 2 | `bundle_kind` | 1 = plugin, 2 = app, 3 = development |
| 8 | 4 | `flags` | bit 0 = encrypted, bit 1 = has source map |
| 12 | 4 | `section_count` | uint32 |
| 16 | 32 | `header_hash` | SHA-256 of bytes 0–15 and the section directory |
| 48 | 72 × n | section directory | per entry: section ID (16), kind (2), reserved (2), offset (8), length (8), SHA-256 (32), reserved (4) |
| … | … | section payloads | each 8-byte aligned; each an independent FlatBuffers buffer with its own root type and file identifier |

### B.2 Section kinds

| Kind | Content | One per |
|---|---|---|
| `meta` | App/plugin identity, version, compiler and schema versions, required features, capabilities, limits | bundle |
| `page` | Page declaration, flat node array, override layers, lifecycle bindings | page |
| `component` | Component definition: props, slots, events, internal state, node array | component |
| `actions` | Action graphs and flows | plugin |
| `pxl` | Compiled expression programs and their read sets | plugin |
| `styles` | Deduplicated style objects | plugin |
| `strings` | Interned strings | plugin |
| `l10n` | Translations and locale overrides | locale |
| `timelines` | Animation timelines | plugin |
| `schemas` | State, data-source and local-collection schemas | plugin |
| `assets-index` | Content-addressed asset references | plugin |
| `wasm` | Device-placed function module | plugin (optional) |
| `sourcemap` | Node and action indices → document JSON paths (development bundles only) | bundle (optional) |

### B.3 Manifest (abridged)

```json
{
  "signed": {
    "type": "manifest",
    "app": "app_01J…", "environment": "production", "channel": "production",
    "releaseSequence": 231, "issuedAt": "2026-09-25T10:00:00Z", "expires": "2026-09-26T10:00:00Z",
    "appBundle": { "hash": "sha256:…", "size": 48213 },
    "plugins": [
      { "key": "loans", "version": 14, "hash": "sha256:…", "size": 182334,
        "requiredFeatures": ["pxl.v1"], "minRuntime": "1.2.0" }
    ],
    "control": { "killSwitches": [], "mandatory": false },
    "experiments": [ { "key": "promo-banner", "layer": "home", "variant": "b" } ]
  },
  "signatures": [ { "keyid": "targets-2026-q3", "alg": "ed25519", "sig": "…" } ],
  "sync": { "loans": { "action": "delta", "from": "sha256:…(installed)", "url": "https://…/deltas/…", "size": 1873 } }
}
```

The per-device sync plan (`REL-032`) and download URLs sit outside `signed`: they differ per device and per host, and need no signature, because every bundle the device rebuilds or downloads is verified against the signed hashes (`SYN-011`); signing them would put a signer in the `api` role (ADR-0004).

---

## Appendix C — Widget Catalogue

Phase indicates when the widget must be supported by the runtime. The class of each widget on each text channel (`CHN-002`) is part of its descriptor and listed in the [widget reference](reference/widgets.md). Layer 1 names follow Flutter; all serialisable properties are supported unless the coverage table (`WGT-003`) records an exclusion. Layer 3 (native slots) is not listed: its members are whatever widgets each host app exposes (`WGT-030`).

Layer 1 widgets are built by `plux_flutter` unless their descriptor names a package. Sixteen that pull large parts of the Flutter framework into a build and that most apps do not use are built by the optional package `plux_components` (`RT-060`, `RT-061`): `Table`, `ReorderableListView`, `NestedScrollView`, `DataTable`, `Stepper`, `SearchBar`, `SearchAnchor`, `Autocomplete`, `CalendarDatePicker`, `NavigationRail`, `CupertinoPicker`, `CupertinoDatePicker`, `CupertinoContextMenu`, `Draggable`, `DragTarget` and `InteractiveViewer`. Their phase and props are unchanged.

### C.1 Layer 1 — structural primitives (Plux-specific)

| Widget | Purpose | Phase |
|---|---|---|
| `If` | Conditional rendering with `then` / `else` slots | P3 |
| `Match` | Multi-branch rendering by value (named `Match` because Material's toggle keeps the Flutter name `Switch`, ADR-0010) | P3 |
| `ForEach` | Repeat a template over a list (non-lazy, bounded) | P3 |
| `Responsive` | Different subtrees per window size class | P3 |
| `Slot` | Placeholder filled by a component instance | P3 |
| `DataScope` | Binds a data source and exposes loading/empty/error/success states to its subtree | P5 |
| `NativeSlot` | Places a host-app widget (Layer 3) in the tree with bound props and events | P4 |
| `FormScope` | Form state container with validation and submission | P5 |

### C.2 Layer 1 — layout

| Widget | Phase | Widget | Phase |
|---|---|---|---|
| `Container` | P3 | `Row` | P3 |
| `Padding` | P3 | `Column` | P3 |
| `Align` | P3 | `Flex` | P3 |
| `Center` | P3 | `Stack` | P3 |
| `SizedBox` | P3 | `Positioned` | P3 |
| `ConstrainedBox` | P3 | `IndexedStack` | P3 |
| `LimitedBox` | P3 | `Wrap` | P3 |
| `FractionallySizedBox` | P3 | `Expanded` | P3 |
| `AspectRatio` | P3 | `Flexible` | P3 |
| `FittedBox` | P3 | `Spacer` | P3 |
| `Baseline` | P3 | `Table` | P5 |
| `Transform` | P3 | `SafeArea` | P3 |
| `DecoratedBox` | P3 | `ColoredBox` | P3 |
| `ClipRRect` | P3 | `ClipOval` | P3 |
| `Opacity` | P3 | `BackdropFilter` | P5 |
| `PositionedDirectional` | P11 | | |

### C.3 Layer 1 — scrolling and collections

| Widget | Phase | Widget | Phase |
|---|---|---|---|
| `SingleChildScrollView` | P3 | `CustomScrollView` | P3 |
| `ListView` (item template) | P3 | `SliverList` | P3 |
| `GridView` (item template) | P3 | `SliverGrid` | P3 |
| `PageView` | P3 | `SliverAppBar` | P3 |
| `RefreshIndicator` | P5 | `SliverToBoxAdapter` | P3 |
| `Scrollbar` | P3 | `SliverPadding` | P3 |
| `ReorderableListView` | P5 | `SliverFillRemaining` | P3 |
| `NestedScrollView` | P5 | `SliverPersistentHeader` (pinned header) | P5 |

### C.4 Layer 1 — display

| Widget | Phase | Widget | Phase |
|---|---|---|---|
| `Text` | P3 | `Chip`, `InputChip`, `ChoiceChip`, `FilterChip`, `ActionChip` | P3 |
| `RichText` / `Text.rich` | P3 | `Badge` | P3 |
| `SelectableText` | P3 | `Tooltip` | P3 |
| `Icon` | P3 | `ExpansionTile` | P3 |
| `Image` (asset, network) | P3 | `DataTable` | P5 |
| `CircleAvatar` | P3 | `Stepper` | P5 |
| `Divider`, `VerticalDivider` | P3 | `CircularProgressIndicator` | P3 |
| `Card` | P3 | `LinearProgressIndicator` | P3 |
| `ListTile` | P3 | `MaterialBanner` | P5 |

### C.5 Layer 1 — input and buttons

| Widget | Phase | Widget | Phase |
|---|---|---|---|
| `TextField` / `TextFormField` | P3 | `ElevatedButton` | P3 |
| `Checkbox`, `CheckboxListTile` | P3 | `FilledButton` (incl. tonal) | P3 |
| `Radio`, `RadioListTile` | P3 | `OutlinedButton` | P3 |
| `Switch`, `SwitchListTile` | P3 | `TextButton` | P3 |
| `Slider`, `RangeSlider` | P3 | `IconButton` | P3 |
| `DropdownMenu` | P3 | `FloatingActionButton` (incl. extended) | P3 |
| `SegmentedButton` | P3 | `PopupMenuButton`, `MenuAnchor` | P5 |
| `SearchBar`, `SearchAnchor` | P5 | `BackButton`, `CloseButton` | P3 |
| `Autocomplete` | P5 | `CalendarDatePicker` (inline) | P5 |

### C.6 Layer 1 — structure and navigation

| Widget | Phase | Widget | Phase |
|---|---|---|---|
| `Scaffold` | P3 | `TabBar`, `TabBarView` | P4 |
| `AppBar` | P3 | `NavigationBar` | P4 |
| `BottomAppBar` | P3 | `BottomNavigationBar` | P4 |
| `Drawer`, `NavigationDrawer` | P4 | `NavigationRail` | P4 |

Dialogs, bottom sheets and snack bars are page kinds and actions (Appendix D), not tree widgets.

### C.7 Layer 1 — interaction and animation

| Widget | Phase | Widget | Phase |
|---|---|---|---|
| `GestureDetector` | P3 | `AnimatedContainer` | P5 |
| `InkWell` | P3 | `AnimatedOpacity`, `AnimatedAlign`, `AnimatedPadding` | P5 |
| `Dismissible` | P5 | `AnimatedPositioned`, `AnimatedScale`, `AnimatedRotation`, `AnimatedSlide` | P5 |
| `Draggable`, `DragTarget` | P5 | `AnimatedSwitcher`, `AnimatedCrossFade`, `AnimatedSize` | P5 |
| `InteractiveViewer` | P5 | `FadeTransition`, `SlideTransition`, `ScaleTransition`, `RotationTransition` (timeline-driven) | P5 |
| `Hero` | P5 | `Timeline` (Plux keyframe animation container) | P5 |

### C.8 Layer 1 — Cupertino

| Widget | Phase | Widget | Phase |
|---|---|---|---|
| `CupertinoButton` | P3 | `CupertinoNavigationBar` | P4 |
| `CupertinoSwitch` | P3 | `CupertinoTabBar` | P4 |
| `CupertinoSlider` | P3 | `CupertinoActivityIndicator` | P3 |
| `CupertinoSlidingSegmentedControl` | P3 | `CupertinoTextField` | P3 |
| `CupertinoPicker` | P5 | `CupertinoDatePicker` | P5 |
| `CupertinoListSection`, `CupertinoListTile` | P3 | `CupertinoContextMenu` | P5 |

### C.9 Layer 2 — Plux components

| Component | Purpose | Phase | Package |
|---|---|---|---|
| `SecureTextField` | Hardened text entry (`SEC-090`) | P6 | core |
| `SecurePinPad` | PIN entry with optional randomised layout | P6 | core |
| `OtpInput` | One-time code with platform autofill, configurable length and alphabet (`SEC-090`) | P6 | core |
| `AmountInput` | Money entry with currency, limits, locale formatting | P5 | `plux_components` |
| `MoneyText` | Locale- and currency-correct money display | P5 | `plux_components` |
| `MaskedText` | Masked display (card, account, phone) with reveal | P5 | `plux_components` |
| `PhoneInput` | E.164 entry, default region from the device locale, country picker | P5 | `plux_components` |
| `IbanInput` | IBAN entry with checksum validation and grouping | P5 | `plux_components` |
| `DualCalendarDatePicker` | Date picker in the Gregorian, Ethiopian, Islamic Umm al-Qura or Persian calendar, with an optional second calendar | P8 | core |
| `CountryPicker`, `CurrencyPicker` | Searchable pickers | P5 | `plux_components` |
| `ConsentCheckbox` | Versioned consent with linked legal text, records accepted version | P5 | `plux_components` |
| `TermsViewer`, `MarkdownView` | Rich legal and content text | P5 | `plux_markdown` |
| `BiometricButton` | Triggers biometric step-up (`SEC-027`) | P6 | core |
| `SkeletonLoader` | Shimmer placeholders | P3 | core |
| `EmptyState`, `ErrorState`, `OfflineBanner` | Standard states | P3 | core |
| `SearchField` | Debounced search with suggestions | P5 | `plux_components` |
| `FilterBar`, `SortSheet` | List filtering and sorting | P5 | `plux_components` |
| `InfiniteList` | Paginated list bound to a data source | P5 | `plux_components` |
| `WizardForm` | Multi-step form with progress and validation per step | P5 | `plux_components` |
| `OnboardingPager` | Paged onboarding with indicators | P5 | `plux_components` |
| `SettingsList` | Grouped settings rows | P5 | `plux_components` |
| `ProfileHeader` | Avatar, name, actions | P5 | `plux_components` |
| `AccountCard` / `PaymentCard` | Masked card or account with balance, flip animation | P5 | `plux_components` |
| `TransactionListItem` | Transaction row with amount colouring and status | P5 | `plux_components` |
| `StatusTimeline` | Order or application status steps | P5 | `plux_components` |
| `LiveEtaCard` | Real-time ETA bound to a stream | P5 | `plux_components` |
| `ProductCard`, `PriceTag`, `QuantityStepper`, `CartSummary` | Commerce building blocks | P5 | `plux_components` |
| `Carousel`, `PromoBanner` (with countdown), `CountdownTimer` | Campaign building blocks | P5 | `plux_components` |
| `RatingBar`, `RatingInput` | Ratings | P5 | `plux_components` |
| `ImageGallery` | Swipeable gallery with zoom | P5 | `plux_components` |
| `FileUploader` | Pick, preview and upload files with progress | P5 | `plux_components`; picking needs `plux_media` |
| `PaymentMethodSelector`, `PaymentSummary`, `Receipt` | Payment UI (`PAY-007`) | P13 | `plux_payments` |
| `LineChart`, `BarChart`, `PieChart`, `Sparkline` | Charts | P5 | `plux_charts` |
| `MapView` (markers, routes), `OrderTrackerMap` | Maps with provider abstraction (OpenStreetMap, Mapbox, Google) | P5 | `plux_maps`; Google through `plux_maps_google` |
| `QrScanner`, `BarcodeScanner`, `QrCodeView` | Scanning and display | P5 | `plux_scanner` |
| `KycCameraCapture` | ID document and selfie capture with framing guides and quality checks | P6 | `plux_media` |
| `SignaturePad` | Handwritten signature capture | P5 | `plux_media` |
| `VideoPlayer`, `AudioPlayer` | Media playback | P5 | `plux_player` |
| `LottieView` | dotLottie playback | P5 | `plux_lottie` |
| `RiveView` | Rive with state-machine bindings | P5 | `plux_rive` |

---

## Appendix D — Built-in Action Catalogue

The class of each action on each text channel (`CHN-002`) is part of its descriptor and listed in the [action reference](reference/actions.md).

| Action | Category | Description | Phase |
|---|---|---|---|
| `navigate` | Navigation | Push, replace, pop-until or clear-and-push a Plux route or native route with typed params | P4 |
| `pop` | Navigation | Pop with an optional typed result | P4 |
| `openDialog`, `openBottomSheet` | Navigation | Present a dialog or bottom-sheet page and await its result | P4 |
| `switchTab` | Navigation | Switch tab in a tabbed shell | P4 |
| `openUrl` | Navigation | Open an external URL (allowlisted) or deep link | P5 |
| `showSnackbar`, `showToast` | Feedback | Transient message | P5 |
| `haptic` | Feedback | Haptic feedback pattern | P5 |
| `setState`, `resetState`, `patchState` | State | Write, reset or patch state (with optimistic rollback support) | P5 |
| `validateForm`, `submitForm`, `resetForm` | Forms | Form lifecycle | P5 |
| `apiCall` | Data | Call a REST or GraphQL operation; typed output | P5 |
| `refreshData` | Data | Refresh a data source | P5 |
| `subscribe`, `unsubscribe` | Data | WebSocket / SSE stream control | P5 |
| `readConfig` | Data | Read a live server-held configuration value; strict values fail closed (`DAT-094`, `DAT-097`) | P6 |
| `dbInsert`, `dbUpdate`, `dbUpsert`, `dbDelete`, `dbQuery` | Local DB | Local database operations | P5 |
| `kvGet`, `kvSet`, `kvRemove` | Local DB | Key-value store | P5 |
| `invokeFunction` | Compute | Call a Plux Function with typed input/output — on the device or the server, according to the function's placement | P7 |
| `callFlow` | Control | Call a reusable named action graph | P5 |
| `condition` | Control | Branch on a PXL condition | P4 |
| `switch` | Control | Branch on a PXL value | P5 |
| `forEach` | Control | Bounded iteration over a list | P5 |
| `parallel` | Control | Run branches concurrently and join | P5 |
| `delay` | Control | Wait for a duration | P5 |
| `stop` | Control | End the run with an optional result or error | P4 |
| `trackEvent` | Analytics | Custom telemetry event | P5 |
| `setLocale`, `setThemeMode` | App | Change locale or theme mode | P8 |
| `announce` | App | Announce a translated message through the platform's screen reader (`A11Y-006`) | P8 |
| `copyToClipboard`, `share` | Device | Clipboard (blocked on secure pages) and share sheet | P5 |
| `requestPermission` | Device | Request a declared device permission | P5 |
| `pickImage`, `capturePhoto`, `pickFile` | Device | Media and files | P5 |
| `scanCode` | Device | QR / barcode scan | P5 |
| `getLocation` | Device | One-shot location | P5 |
| `biometricAuth` | Security | Local biometric or device-credential check | P6 |
| `signTransaction` | Security | SCA signing with dynamic linking (`SEC-027`) | P6 |
| `startAnimation`, `controlAnimation` | Animation | Play, pause, seek, reverse timelines | P5 |
| `sendSms` | Messaging | Send a declared template by SMS through the app's adapter (`CHN-027`) | P17 |
| `emitEvent` | Component | Inside a component, emit one of the component's declared events (`SCH-030`) with a payload of its declared type, checked at compile time; the instance's handler or `PluxView.onEvent` receives it | P5 |
| `emitHostEvent` | Host | Send a typed event to the host app | P4 |
| `callNative` | Host | Invoke a host-registered custom action | P4 |
| `sync` | Plux | Trigger a manual sync | P5 |
| `logout` | Host | Signal logout to the host (wipe per policy) | P5 |
| `startPayment` | Payments | Start a server-verified payment (`PAY-002`) | P13 |

---

## Appendix E — Binding Expressions (PXL)

**PXL is not Go.** It is the small expression language used *inside Studio property fields and conditions* so that screens react to data without code — for example:

| Where | Expression | Meaning |
|---|---|---|
| A button's `enabled` prop | `form.loan.valid && page.amount > 0d` | Enable only when the form is valid and an amount is entered |
| A text's `data` prop | `format.money(page.result.monthlyPayment)` | Show a locale-formatted amount |
| A node's `visible` condition | `user.tier == "gold"` | Show only to gold customers |
| A list item's subtitle | `item.status ?? "pending"` | Fallback when a value is missing |

PXL is deliberately small: no loops, no assignments, no I/O, and every evaluation is bounded. Anything that needs real programming is written as a **Plux Function in unrestricted Rust** (§16). The functions below are PXL built-ins available in bindings; they do not limit what Rust functions can do.

### E.1 Grammar (abridged, EBNF)

```ebnf
expr        = cond ;
cond        = or [ "?" expr ":" expr ] ;
or          = and { "||" and } ;
and         = equality { "&&" equality } ;
equality    = relation { ("==" | "!=") relation } ;
relation    = coalesce { ("<" | "<=" | ">" | ">=" | "in") coalesce } ;
coalesce    = additive { "??" additive } ;
additive    = mult { ("+" | "-") mult } ;
mult        = unary { ("*" | "/" | "%") unary } ;
unary       = [ "!" | "-" ] member ;
member      = primary { "." ident | "?." ident | "[" expr "]" | "(" [ args ] ")" } ;
primary     = literal | ident | "(" expr ")" | list | map ;
list        = "[" [ expr { "," expr } ] "]" ;
map         = "{" [ entry { "," entry } ] "}" ;
literal     = number | decimal | string | "true" | "false" | "null" ;
decimal     = number "d" ;            (* 12.50d is a decimal literal *)
```

The complete grammar — including the receiver-style macros `map`, `filter`, `any`, `all` and `sortBy`, literals and escapes — and the language semantics are defined in ADR-0009 and `docs/reference/pxl.md`.

### E.2 Roots available in expressions

| Root | Meaning |
|---|---|
| `app`, `plugin`, `page`, `component` | State of the respective scope |
| `params` | Page parameters |
| `event` | Payload of the widget or lifecycle event that triggered the handler, typed by the event's declared payload (inside event handlers) |
| `props` | Component props (inside components) |
| `item`, `index` | Current item and index inside item templates and `forEach` |
| `steps.<id>.output`, `steps.<id>.error` | Earlier action step results |
| `data.<source>` | Data source value and status (`.value`, `.loading`, `.error`) |
| `form.<name>` | Form values, errors and status |
| `flags.<key>` | Feature flags |
| `env.<key>` | Non-secret environment variables |
| `device` | Platform, OS version, locale (the app's effective locale, a tag the release supports, not the host's), text direction, calendar, text scale, dark mode, window size class, assurance level, and the reduce-motion, bold-text, high-contrast and screen-reader settings (`A11Y-007`) |
| `user` | Host-provided user context attributes, and `user.authenticated`, whether the host's auth delegate has a signed-in user (`HST-010`) |
| `now` | Current time (frozen per evaluation for determinism) |

### E.3 Built-in functions

| Group | Functions |
|---|---|
| Strings | `len`, `upper`, `lower`, `trim`, `contains`, `startsWith`, `endsWith`, `replace`, `split`, `join`, `substring`, `padLeft`, `padRight`, `matches` (RE2 subset, bounded) |
| Numbers | `abs`, `min`, `max`, `round`, `floor`, `ceil`, `clamp`, `int`, `double` |
| Decimal & money | `decimal`, `money`, `add`, `sub`, `mul`, `div(scale, mode)`, `round(scale, mode)`, `currency`, `amount`, `isZero`, `compare` |
| Dates | `date`, `dateTime`, `duration`, `addDays`, `addMonths`, `diffDays`, `startOfDay`, `toCalendar(system)`, `fromCalendar(system)`, `weekday`, `isBefore`, `isAfter` |
| Lists & maps | `size`, `isEmpty`, `first`, `last`, `at`, `slice`, `map`, `filter`, `any`, `all`, `sum`, `sortBy`, `distinct`, `keys`, `values`, `has` (all bounded by the operation budget) |
| Formatting | `format.number`, `format.money`, `format.date`, `format.percent`, `format.compact`, `format.phone`, `format.iban` (all locale-aware) |
| Localisation | `t(keyId, args)` (the key's identifier, `I18N-007`), `plural(n, forms)` |
| Logic | `coalesce`, `ifNull`, `isNull`, `typeOf` |
| Validation | `isEmail`, `isPhone(region)`, `isIban`, `isNumeric`, `luhn` |

---

## Appendix F — Error Code Catalogue

Every error and diagnostic has a stable code `PLX-NNNN` (`DX-003`). Codes are grouped by range; the full catalogue is generated from the registry in `backend/internal/plxerr` and published in the documentation.

| Range | Area | Examples |
|---|---|---|
| `PLX-1000`–`1999` | Schema and validation | `PLX-1001` unknown property · `PLX-1102` unresolved reference · `PLX-1203` route parameter missing at navigate · `PLX-1310` page exceeds node budget · `PLX-1401` interactive node without accessible name · `PLX-1500` secret-like value detected · `PLX-1700`–`1749` policies, experiments, flags, segments and `Variant` |
| `PLX-2000`–`2999` | Compiler and PXL | `PLX-2001` PXL syntax error · `PLX-2002` PXL type mismatch · `PLX-2010` operation budget exceeded at compile-time evaluation · `PLX-2100` asset transcoding failed · `PLX-2300`–`2349` variants and winner promotion · `PLX-2400`–`2499` text channels (`PLX-2400` blocked element reachable on an enabled channel) |
| `PLX-3000`–`3999` | Release and sync | `PLX-3001` manifest signature invalid · `PLX-3002` manifest expired · `PLX-3003` rollback attempt rejected · `PLX-3010` unsupported required feature · `PLX-3011` hash mismatch after patch · `PLX-3020` automatic revert to last known good · `PLX-3030` disk quota exceeded · `PLX-3100`–`3149` control document (`PLX-3100` control signature invalid, `PLX-3103` mandatory update pending) · `PLX-3150`–`3199` rollouts and targeting (`PLX-3150` rollout paused by health gate) · `PLX-3500`–`3509` background sync (`PLX-3500` background sync failed · `PLX-3501` background sync not configured · `PLX-3502` constraints unmet · `PLX-3503` staged release verification failed) · `PLX-3200`–`3299` short codes, routing and gateway adapters |
| `PLX-4000`–`4999` | Runtime rendering and navigation | `PLX-4001` build error in node · `PLX-4003` unknown widget type · `PLX-4100` unknown route · `PLX-4101` invalid route parameters · `PLX-4102` navigation refused by a guard · `PLX-4103` deep link not mapped · `PLX-4200` native route not registered · `PLX-4201` native slot not registered · `PLX-4202` custom action not registered · `PLX-4203` exposed state written with the wrong type · `PLX-4500`–`4699` text-channel sessions, execution and rendering |
| `PLX-5000`–`5999` | Actions, data and local DB | `PLX-5001` action timeout · `PLX-5002` step limit exceeded · `PLX-5100` request to undeclared domain blocked · `PLX-5200` DB migration failed · `PLX-5300` outbox replay conflict · `PLX-5600`–`5699` user-data store and storage delegate |
| `PLX-6000`–`6999` | Security | `PLX-6001` attestation failed · `PLX-6002` assurance level insufficient · `PLX-6003` key not hardware-backed · `PLX-6004` development provider in production · `PLX-6006` device revoked · `PLX-6010` DPoP proof invalid · `PLX-6011` DPoP replay detected · `PLX-6012` DPoP nonce required · `PLX-6013` token binding mismatch · `PLX-6015` replay cache unavailable · `PLX-6020` certificate pin mismatch · `PLX-6040` security configuration hash mismatch · `PLX-6041` setting loosens the profile · `PLX-6050` confidential bundle key unavailable · `PLX-6060`–`6064` gateway refusals · `PLX-6070`–`6073` SCA failures · `PLX-6080` fraud receipt unavailable · `PLX-6081` imported key invalid · `PLX-6100` RASP detection · `PLX-6200`–`6249` step-up, federation and sessions (`PLX-6200` step-up required, `PLX-6230` session revoked) · `PLX-6300`–`6399` identity on text channels, PIN, SIM swap, exceptions, push and server runtimes |
| `PLX-7000`–`7999` | Functions | `PLX-7001` timeout · `PLX-7002` memory limit exceeded · `PLX-7003` capability denied · `PLX-7004` output too large · `PLX-7005` call depth exceeded · `PLX-7010` egress refused · `PLX-7011` idempotency key conflict · `PLX-7014` device functions disabled · `PLX-7100` business error (carries function-defined code) · `PLX-7200` build failed · `PLX-7202` build script refused `PLX-7150`–`7199` function triggers (`PLX-7150` cron expression invalid) · further codes in the registry, ADR-0018 |
| `PLX-8000`–`8999` | Governance | `PLX-8001` approval required · `PLX-8002` approval invalidated by content change · `PLX-8003` approver not eligible · `PLX-8004` approval expired · `PLX-8005` break-glass justification required · `PLX-8006` post-hoc review overdue · `PLX-8010` change freeze active · `PLX-8020` editing lock held by another user · `PLX-8030` permission denied · `PLX-8100`–`8149` roles, scoping and restriction policies · `PLX-8200`–`8249` experiments and flags (admin) · `PLX-8300`–`8349` analytics, telemetry and retention · `PLX-8400`–`8449` notifications and webhooks · `PLX-8500`–`8549` audit export, data-subject requests, reconstruction and Git export · `PLX-8600`–`8649` licence and edition |
| `PLX-9000`–`9999` | Studio, CLI and AI | `PLX-9001`–`9099` AI requests (`PLX-9001` output invalid after repair attempts · `PLX-9002` provider not reachable · `PLX-9003` provider refused the credential · `PLX-9004` provider's own rate limit · `PLX-9005` no model configured for the task · `PLX-9006` AI not allowed · `PLX-9007` quota used up · `PLX-9008` text looks like a credential · `PLX-9009` context too large for the model · `PLX-9010` ability missing in the model · `PLX-9011` proposal expired or decided · `PLX-9012` change conflicts with a newer edit · `PLX-9013` operation not allowed for AI · `PLX-9014` provider answered in an unexpected format) · `PLX-9100` CLI configuration invalid · `PLX-9200`–`9229` dev sessions and pairing, server and CLI (`PLX-9200` session expired · `PLX-9201` pairing token expired · `PLX-9202` pairing token already used · `PLX-9203` environment not allowed for dev sessions · `PLX-9204` device not paired · `PLX-9205` socket ticket invalid · `PLX-9206` command not allowed · `PLX-9207` patch rejected by the compiler · `PLX-9208` session device limit reached · `PLX-9209` event too large · `PLX-9210` number does not match · `PLX-9211` no live Studio session · `PLX-9212` phone request closed) · `PLX-9230`–`9249` device-side devtools (`PLX-9230` dev bundle signature invalid · `PLX-9231` hot apply refused, incompatible state reset · `PLX-9232` command unsupported by this runtime · `PLX-9233` trace file unreadable) · `PLX-9300` golden harness failed · `PLX-9400`–`9499` Studio and its BFF: `PLX-9400`–`9419` BFF (session expired, CSRF, CSP report, upstream unavailable, rate limited, version mismatch) · `PLX-9420`–`9449` editing (lock lost, takeover refused, autosave conflict, replay limit, clipboard too large, paste from an unreadable organisation) · `PLX-9450`–`9469` release requests and visual diffs · `PLX-9470`–`9489` library (scan failed, version not adoptable, override of a removed prop) · `PLX-9490`–`9499` language services · `PLX-9500`–`9599` text channels in Studio and the CLI |

---

## Appendix G — Metrics and Telemetry Events

### G.1 Server metrics (Prometheus)

| Metric | Type | Labels |
|---|---|---|
| `plux_rpc_requests_total` | counter | service, method, code |
| `plux_rpc_duration_seconds` | histogram | service, method |
| `plux_manifest_requests_total` | counter | environment, result (`not_modified`, `updated`, `error`) |
| `plux_delta_bytes` | histogram | kind (`delta`, `full`) |
| `plux_delta_generation_seconds` | histogram | mode (`precomputed`, `on_demand`) |
| `plux_publish_jobs_total` | counter | result |
| `plux_publish_duration_seconds` | histogram | stage |
| `plux_dpop_rejections_total` | counter | reason |
| `plux_attestation_results_total` | counter | platform, verdict |
| `plux_dpop_replay_cache_degraded` | gauge | — (1 while a replica uses its in-memory fallback, `SEC-023`) |
| `plux_dpop_replay_cache_fallback_total` | counter | — |
| `plux_devices_by_assurance` | gauge | app, level |
| `plux_function_requests_total` | counter | result (api role: `ok`, `business_error` or the error's reason) |
| `plux_function_request_seconds` | histogram | — (api role, from the device's request to the answer) |
| `plux_function_replays_total` | counter | — (answers from a stored idempotency key, `FN-021`) |
| `plux_function_prepares_total` | counter | result (deploy-time compiles, `FN-023`) |
| `plux_function_invocations_total` | counter | result (`fnrunner`) |
| `plux_function_duration_seconds` | histogram | — (`fnrunner`) |
| `plux_function_memory_peak_bytes` | histogram | — (`fnrunner`) |
| `plux_function_module_cache_total` | counter | result (`hit`, `miss`, `refused`) |
| `plux_egress_tunnels_total` | counter | result |
| `plux_egress_bytes_total` | counter | direction |
| `plux_ai_requests_total` | counter | task, result (`ready`, `cancelled` or the error's reason; `ai` role) |
| `plux_ai_request_seconds` | histogram | task (`ai` role, from the start of the work to the proposal) |
| `plux_ai_call_seconds` | histogram | result (`ai` role, one call to a model) |
| `plux_ai_tokens_total` | counter | direction |
| `plux_ai_repairs_total` | counter | — (answers sent back to the model with diagnostics, `AI-003`) |
| `plux_approvals_pending` | gauge | app, environment |
| `plux_rollout_health_gate_trips_total` | counter | app, gate |
| `plux_control_propagation_seconds` | histogram | app |
| `plux_jobs_queue_depth` | gauge | queue |
| `plux_audit_chain_verified` | gauge | – |

### G.2 Runtime telemetry events

| Event | Key fields |
|---|---|
| `session_start`, `session_end` | runtime version, host build, release sequence, locale, device class |
| `screen_view` | route, source route, duration on screen |
| `render_perf` | route, build ms, first-frame ms, janky frame %, node count |
| `action_run` | graph ID, trigger, duration, result, failing step |
| `api_call` | data source, operation, status, duration, bytes (no payloads) |
| `function_call` | function, version, status, duration |
| `sync_result` | duration, bytes, delta ratio, plugins updated, outcome |
| `error` | code, node path, route, fingerprint |
| `fatal_error` | code, fingerprint, route, whether the app recovered (Plux errors and uncaught Flutter errors; no payloads) |
| `experiment_exposure` | experiment, variant |
| `flag_evaluated` | flag key, resolved value type, source (sampled) |
| `control_applied` | control document version, kill switches and flags changed, outcome |
| `rasp_detection` | detection type, response taken |
| `attestation_result` | provider, result, assurance level (no device identifiers) |
| `pin_failure` | host, pin set version |
| `custom` (`trackEvent`) | name, declared non-sensitive properties |
| `l10n_missing` | translation key, requested locale, resolved locale (sampled; `I18N-006`) |

Consent categories (`SEC-161`): `experiment_exposure` and `flag_evaluated` are sent only under `experiments`. `session_start`, `session_end`, `fatal_error` and `control_applied` are operational telemetry under `necessary`: they carry no personal data and feed the rollout health gates (§18.4). Events not listed here keep the category of their feature (`analytics` for screen, action and custom events).

---

## Appendix H — Configuration Reference

### H.1 Server (`plux-server.yaml`, abridged)

```yaml
server:
  roles: [api, worker, gateway]      # also fnrunner, egress, builder, ussd; a subset per deployment
  listen: ":8080"
  publicBaseURL: "https://plux.acme.example"
database:
  url: "postgres://plux@db:5432/plux?sslmode=verify-full"
  maxConnections: 50
objectStorage:
  endpoint: "https://s3:8333"
  bucket: "plux"
  cdnBaseURL: ""                     # optional
cache:
  valkeyURL: "rediss://valkey:6379"  # required for multi-replica api; Sentinel: "valkeys+sentinel://s1:26379,s2:26379/plux"
signing:
  backend: "pkcs11"                  # pkcs11 | awskms | gcpkms | azurekv | vault | file (dev only)
  keys:
    targets: "pkcs11:token=plux;object=targets-2026-q3"
    snapshot: "pkcs11:token=plux;object=snapshot-2026-q3"
    timestamp: "pkcs11:token=plux;object=timestamp-2026-q3"
auth:
  studio:
    oidc: { issuer: "https://idp.acme.example", clientID: "plux-studio" }
    mfaRequiredFor: [publish, approve, keys, members]
  device:
    accessTokenTTL: "5m"             # default of accessTokenLifetime (SEC-020)
    dpop: { iatWindow: "60s", nonceRotation: "5m", replayCache: { fallback: "memory" } }  # installation defaults; the replay cache uses cache.valkeyURL
attestation:
  developmentProvider: false         # true only for development and test installations; production environments refuse it regardless (SEC-008)
  android:
    statusListFile: ""               # a copy of Google's attestation status list for installations that cannot reach Google (DEP-040); empty makes the worker fetch https://android.googleapis.com/attestation/status (SEC-002)
  apps:                              # per app, keyed by app ID; moves to the per-app security configuration API (SEC-182)
    "01d0c450-…":
      androidPackages: ["com.acme.app"]
      androidCertDigests: ["…"]      # hex SHA-256 of the signing certificates
      playIntegrityDecryptionKey: "…"     # Play Console keys, verified locally (ADR-0012); secrets
      playIntegrityVerificationKey: "…"
      iosAppID: "ABCDE12345.com.acme.app"
      appAttestProduction: true
securityConfig:                      # installation defaults; per app and environment via the API (SEC-182)
  profile: "strict"                  # standard | strict | maximum
updateMetadata:
  rootThreshold: 2
  expiry: { timestamp: "24h", snapshot: "168h", targets: "720h", root: "8760h" }
# The api role serves the secure gateway, and the gateway role
# serves it alone (server.roles, ADR-0006). Upstreams are registered per app and environment
# through the API (SEC-031); the gateway's sizes, timeout and rate, and the lifetime of an SCA
# challenge, are the limits gateway.* and sca.challengeLifetime (§30.4).
gateway:
  upstreamCAFile: ""                 # PEM of private authorities the gateway trusts for its upstreams, besides the system's (SEC-031)
# Plux Functions (§16, ADR-0063, ADR-0064). The roles fnrunner, egress and builder hold no
# database, cache, object-storage or signing access (L-4) and speak mutual TLS with a
# certificate of the internal CA (SEC-043). A function's own timeout, memory and call limits
# are the limits function.* (§30.4); device placement is the security setting deviceFunctions
# (FN-055).
functions:
  runnerURL: "https://fnrunner:8445" # the api role's route to fnrunner; empty: no server functions
fnrunner:
  listen: ":8445"
  internalTLS: { caFile: "/etc/plux/internal/ca.crt", certFile: "/etc/plux/internal/fnrunner.crt", keyFile: "/etc/plux/internal/fnrunner.key" }
  apiURL: "https://api:8443"         # the api role's server.internalListen (FunctionHostService)
  egressAddr: "egress:8444"
  artifactKeys:                      # public keys of function artifacts, from configuration only (FN-009)
    - { keyID: "function-2026", publicKey: "…" }  # raw Ed25519, base64
  cacheDir: ""                       # empty keeps compiled modules in memory
  maxModules: 64
  maxModuleBytes: 268435456          # 256 MiB of module bytes behind the compiled cache
  maxConcurrent: 64
  maxMemoryBytes: 536870912          # 512 MiB, the registry maximum of function.memory (FN-011)
  httpResponseBytes: 1048576         # body of an outbound response a function reads
egress:                              # CONNECT-only forward proxy with SSRF checks (FN-017)
  listen: ":8444"
  internalTLS: { caFile: "…", certFile: "…", keyFile: "…" }
  connectTimeout: "10s"
  idleTimeout: "60s"
  maxTunnelDuration: "5m"
  maxTunnelBytes: 67108864           # per direction
  maxTunnels: 1024
  ports: [443, 80]
  allowLoopback: false               # tests and development only; production refuses it
  ai:                                # what the ai role may do beyond a function (ADR-0134)
    clientName: "plux-ai"            # the DNS name in the ai role's client certificate
    privateHosts: []                 # local models, such as ["ollama:11434"]; prints a warning. The api and ai roles read it too: a provider on this list is local (AI-040)
builder:                             # compiles Rust sources to WebAssembly (FN-016, FN-019)
  listen: ":8446"                    # read by the builder role
  internalTLS: { caFile: "…", certFile: "…", keyFile: "…" }
  address: "https://builder:8446"    # read by the worker role; empty: this installation cannot build
  sandbox: "namespaces"              # namespaces | none (development only, warns)
  cargo: ""                          # empty: cargo and rustc of the pinned toolchain on PATH
  rustc: ""
  wasmOpt: ["bun", "/opt/binaryen/node_modules/binaryen/bin/wasm-opt"]  # Binaryen 132
  sdkDir: "/opt/plux/sdk/plux-fn"
  concurrency: 1
  workDir: ""
  cacheDir: ""                       # one cache of compiled dependencies per organisation (ADR-0107); empty: none
  cacheBytes: 0                      # all caches together; required with cacheDir
  identity: ""                       # empty: the host name, recorded in provenance (FN-005)
# Text channels (§36, ADR-0123). The role ussd holds no signing key and no upstream credential
# (L-8). Screen budgets, session length, rates and time budgets are the limits ussd.*, sms.* and
# userData.* (§30.4); PIN, SIM-swap and push rules are security settings (SEC-180). Short codes,
# routes, adapters and delegates are configured through the API, not here.
ussd:
  listen: ":8447"                    # HTTP gateways of operators; an ingress of its own (DEP-061)
  tls: { certFile: "…", keyFile: "…", clientCAFile: "…" }  # client certificates of the gateways
  internalTLS: { caFile: "…", certFile: "…", keyFile: "…" }  # to api, gateway and fnrunner
  apiURL: "https://api:8443"         # releases, control document, configuration
  gatewayURL: "https://gateway:8443" # every call to a customer API
  runtimeID: ""                      # the enrolled server runtime this deployment is (USSD-031)
  databaseURL: "postgres://plux_ussd@db:5432/plux?sslmode=verify-full"  # its own restricted role (DEP-063)
  dataResidencyRegion: ""            # ISO 3166-1 code, e.g. "ET"; empty: no region declared (USSD-037)
  allowSimulator: false              # permits connections to the simulator; whoever reaches it can pose as any caller: tests only, refused in production, warns
  drainTimeout: "30s"
# The dev-session relay of the api role (§20, ADR-0087). The lifetime of a pairing token, devices
# per session, session lifetime and idle time, commands per minute, patch size and the relay's
# per-device buffers are the limits devSession.* and devtools.* (§30.4).
devSession:
  enabledEnvironments: ["development"]  # environment keys that may host a dev session; a production environment is refused whatever is listed (DEV-003)
  idleTimeout: "120s"                # a socket that carries no frame, pings included, for this long is closed
  pingInterval: "30s"
  # The Helm chart's ingress for the api role allows the WebSocket upgrade and keeps an idle upgraded connection open at least as long as idleTimeout (DEP-003)
# The Studio BFF (§21, ADR-0014). It holds no session state and no secret. Requests per minute,
# streams per session and telemetry events per minute are the limits bff.requestsPerMinute,
# bff.streamsPerSession and bff.telemetryEventsPerMinute (§30.4).
studioBff:
  publicBaseUrl: "https://studio.example.com"  # used for the OpenID Connect redirect URI and the SAML assertion consumer URL
  apiUpstream: "http://plux-api:8080"           # the api role the BFF proxies to
  maxStreamConnections: 1000                    # open event and device streams, all sessions together
  drainTimeout: "30s"                           # graceful drain: stop accepting, let open streams finish
  telemetry:
    enabled: true
    sampleRate: 1.0                             # fraction of browser telemetry events kept
  # /livez reports the process; /readyz also checks the API upstream
  # The development catalogue page is always off in production builds
ai:
  enabled: false                     # permits AI; providers and models are managed in Admin (AI-001)
  egressAddr: "egress:8444"          # the ai role's only way to a provider
  internalTLS: { … }                 # the ai role's client certificate
telemetry:
  store: "postgres"                  # postgres | clickhouse
  otlpEndpoint: "http://otel-collector:4317"
limits:                              # installation-level defaults (§30.4)
  appReleaseSize: "100MiB"
  pluginBundleSize: "20MiB"
  pageSectionSize: "1MiB"
  deviceFunctionModule: "4MiB"
  pluginsPerApp: 200
  pagesPerPlugin: 500
  nodesPerPage: 5000
  deviceDiskQuota: "200MiB"
retention:
  auditYears: 10
  developmentReleasesDays: 90
  aiProposalDays: 30                 # prompts and proposals (AI-043)
```

### H.2 Runtime (`PluxConfig`)

| Field | Type | Default | Meaning |
|---|---|---|---|
| `appId` | `String` | – | Plux app identifier |
| `endpoint` | `Uri` | – | Plux server base URL |
| `environment` | `String` | `production` | Environment key |
| `channel` | `String` | `production` | Release channel |
| `rootKeys` | `List<String>` | from `plux init` | Embedded root public keys |
| `baseline` | `String?` | asset path | Embedded baseline release |
| `startup` | `StartupPolicy` | `useCacheThenSync` | `SYN-003` |
| `activation` | `ActivationPolicy` | `atSafePoint` | `SYN-004` |
| `downloadParallelism` | `int` | 4 | `SYN-010` |
| `diskQuota` | `int` | 200 MiB | `SYN-012` |
| `authDelegate` | `PluxAuthDelegate?` | – | `HST-010` |
| `router` | `PluxRouterDiscovery?` | – | `HST-031` |
| `nativeRoutes` | `Map<String, PluxRouteBuilder>` | – | `HST-031` |
| `nativeSlots` | `Map<String, PluxSlotBuilder>` | – | `WGT-030` |
| `nativeActions` | `Map<String, PluxActionHandler>` | – | `ACT-060` |
| `databaseAdapter` | `PluxDatabaseAdapter?` | built-in store; collections need `plux_db_drift` or a host adapter | `DB-001`–`DB-003` |
| `allowedCapabilities` | `Set<String>?` | the app's approved set | Narrows the approved capability set at run time (`SEC-080`) |
| `themeMode` | `ThemeMode` | host | `THM-002` |
| `locale` | `Locale?` | host | `I18N-005` |
| `consent` | `PluxConsent` | necessary only | `SEC-161` |
| `backgroundSync` | `BackgroundSyncConfig` | `BackgroundSyncConfig()` (`enabled: false`) | Opt-in background sync that stages a verified release and never activates it (`SYN-014`, ADR-0092). `enabled`, `interval` (the limit `sync.backgroundIntervalMinutes`: default 360 minutes, at least 15), `requiresUnmeteredNetwork`, `requiresCharging`, `requiresBatteryNotLow` |
| `pins` | `List<String>` | – (at least two required from P6) | SPKI SHA-256 pins of the Plux server, one a backup key; later updated only through signed metadata (`SEC-041`) |
| `onError` | callback | – | Host error hook |

---

## Appendix I — Host Integration API Sketch

Illustrative, not final; the generated API reference is authoritative once published. Existing screens and widgets are **not modified**: everything is registered in one place at startup, and apps using `go_router` or `auto_route` have their routes discovered automatically (`HST-031`).

```dart
Future<void> main() async {
  WidgetsFlutterBinding.ensureInitialized();

  await Plux.initialize(PluxConfig(
    appId: 'acme-mobile',
    endpoint: Uri.parse('https://plux.acme.example'),
    environment: 'production',
    startup: const StartupPolicy.useCacheThenSync(),
    activation: ActivationPolicy.atSafePoint,
    authDelegate: AcmeAuthDelegate(),            // supplies and refreshes the user token

    router: PluxRouterDiscovery.goRouter(appRouter), // existing named routes become native routes

    // Apps without a router package register native routes here instead:
    // nativeRoutes: {'kyc': (context, params) => const KycScreen()},

    nativeSlots: {                                // existing widgets usable inside plugin pages
      'AccountCard': (context, props) => AccountCard(account: props.get('account')),
    },
    nativeActions: {
      'openSupportChat': (context, input) => SupportChat.open(context),
    },
  ));

  Plux.setUserContext(PluxUser(id: pseudonymousId, attributes: {'tier': 'gold', 'region': 'north'}));
  Plux.setConsent(const PluxConsent(analytics: true, experiments: true));

  runApp(const ProviderScope(child: AcmeApp()));
}

// Opening a plugin screen from native code — by route name only, no plugin involved
final result = await Plux.open(context, 'loan-calculator', params: {'productId': 'personal-12m'});

// The same, with generated typed APIs (plux codegen)
final typed = await PluxScreens.loanCalculator(productId: 'personal-12m').push(context);

// Mixed screen: plugin content inside a native screen, with inputs and events
class HomeScreen extends StatelessWidget {
  const HomeScreen({super.key});

  @override
  Widget build(BuildContext context) => Column(children: [
        const NativeHeader(),
        PluxView('promo-banner',                       // a plugin screen or exported component
            inputs: {'segment': 'gold'},
            onEvent: (e) => debugPrint('$e'),
            sizing: PluxViewSizing.intrinsic),
        const NativeTransactionsList(),
      ]);
}

// Shared state between native code and plugin content on the same screen
Plux.state<int>('cart.count').watch().listen(updateBadge);
await Plux.state<int>('cart.count').set(3);

// go_router integration for plugin screens
final appRouter = GoRouter(routes: [
  ...existingRoutes,
  ...Plux.goRoutes(prefix: '/p'),                // /p/<route-name>
]);

// Listening to plugin events and sync
Plux.events.on<LoanApplicationSubmitted>((e) => analytics.log(e));
Plux.syncEvents.listen((e) => debugPrint('$e'));
await Plux.sync();                                 // manual sync
```

---

## Appendix J — Brand

![Plux wordmark](assets/brand/plux-wordmark.svg)

| Element | Specification |
|---|---|
| Wordmark | "Plux" set in **Sora SemiBold** (Open Font License), letter spacing −2%. The letters "Plu" are in Ink, the **x** in Plux Violet — the x reads as a connection point between plugins. The SVG files carry the letters as outlines, so they render the same where Sora is not installed. |
| App icon | Plux Violet rounded square (radius 22% of the size), shaded with a subtle diagonal gradient around Plux Violet (`#7257FF` to `#4A2DE6`), with a white "x" drawn as four arms meeting at a central node: plugins docking into one core ([`plux-icon.svg`](assets/brand/plux-icon.svg)). |
| Lockup | The app icon and the wordmark side by side, the wordmark's capitals centred on the icon at about two thirds of its height, one file per theme ([`plux-lockup-light.svg`](assets/brand/plux-lockup-light.svg), [`plux-lockup-dark.svg`](assets/brand/plux-lockup-dark.svg)). |
| Clear space | At least the height of the "x" on every side. |
| Minimum size | 16 px height on screen. |

| Token | Light | Dark | Use |
|---|---|---|---|
| `brand.ink` | `#0F1222` | `#F5F6FA` | Wordmark letters |
| `brand.violet` | `#5B3DF5` | `#8B74FF` | The x, brand accents |
| `brand.violet.subtle` | `#EEEAFE` | `#2A2250` | Brand accents, lane labels |
| `brand.mint` | `#12B886` | `#38D9A9` | Brand accent |
| `brand.amber` | `#F59F00` | `#FFC53D` | Brand accent |
| `brand.surface` | `#F7F8FB` | `#0B0D17` | Brand surface |

The brand tokens are the wordmark and the brand accents; the documentation site and the reference apps use them (`STU-016`). Studio's interface uses shadcn/ui's `zinc` base colour with its `indigo` theme (`STU-010`, ADR-0103); the brand accents remain for the wordmark, Plux Canvas and the sample apps of the sign-in page. The wordmark files live in `docs/assets/brand/`.

---

## Appendix K — Requirement Index

### K.1 Counts by area (active requirements)

| Area | Count | Area | Count | Area | Count |
|---|---|---|---|---|---|
| `SCH` | 22 | `WGT` | 16 | `CMP` | 19 |
| `BND` | 18 | `REL` | 25 | `SYN` | 16 |
| `SRV` | 28 | `RT` | 16 | `NAV` | 13 |
| `HST` | 12 | `ACT` | 13 | `PXL` | 8 |
| `STA` | 8 | `DAT` | 19 | `DB` | 9 |
| `ANI` | 8 | `THM` | 5 | `AST` | 5 |
| `SEC` | 73 | `FN` | 40 | `I18N` | 13 |
| `A11Y` | 8 | `GOV` | 21 | `ABT` | 7 |
| `OBS` | 5 | `ANL` | 9 | `DEV` | 17 |
| `STU` | 105 | `CLI` | 14 | `TST` | 5 |
| `DX` | 5 | `GEN` | 6 | `AI` | 19 |
| `PAY` | 8 | `COL` | 6 | `SAAS` | 7 |
| `DEP` | 17 | `QA` | 15 | `CI` | 9 |
| `NFR` | 30 | `LIM` | 6 | `CHN` | 33 |
| `USSD` | 40 |  |  |  |  |
| | | | | **Total** | **778** |

Six requirements are `WITHDRAWN` (`RT-050`, `RT-051`, `SAAS-004`, `SAAS-009`, `DX-005`, `DEP-060`) and are kept for traceability.

### K.2 Distribution by phase and priority

| Phase | Theme | MUST | SHOULD | MAY | Total |
|---|---|---|---|---|---|
| P0 | Foundations | 14 | 1 | 0 | 15 |
| P1 | Schema and compiler | 71 | 1 | 0 | 72 |
| P2 | Backend core | 84 | 2 | 0 | 86 |
| P3 | Runtime rendering | 66 | 1 | 0 | 67 |
| P4 | Routing, host integration and no-code generation | 29 | 0 | 0 | 29 |
| P5 | Actions, state, data, DB, animation | 55 | 3 | 0 | 58 |
| P6 | Security hardening | 59 | 2 | 0 | 61 |
| P7 | Plux Functions | 35 | 0 | 1 | 36 |
| P8 | Localisation and accessibility | 21 | 1 | 0 | 22 |
| P9 | Enterprise and operations | 53 | 4 | 0 | 57 |
| P10 | Dev app and debugging | 18 | 3 | 0 | 21 |
| P11 | Studio | 100 | 4 | 0 | 104 |
| P12 | AI generation | 17 | 4 | 0 | 21 |
| P17 | Full USSD (runs before P12) | 103 | 3 | 0 | 106 |
| P16 | Super-app and partner mini-apps | 2 | 0 | 0 | 2 |
| | **Total** | **727** | **29** | **1** | **757** |

The parked phases (§5.5) are not in that total. Their 21 requirements are included in K.1:

| Parked phase | Theme | MUST | SHOULD | MAY | Total |
|---|---|---|---|---|---|
| P13 | Payments | 8 | 0 | 0 | 8 |
| P14 | Collaboration | 4 | 2 | 0 | 6 |
| P15 | Multi-tenant operation | 5 | 1 | 1 | 7 |

> **Note.** These tables are indicative; the authoritative counts are those produced by the traceability report (`QA-070`), which supersedes any hand-maintained figure here.

The distribution is deliberate. Phases P1–P3 carry the largest share of the engine's requirements because they fix the contracts everything else depends on and that cannot change later: the document model, the bundle format, the release model, verification and sync. P6 is smaller than its importance suggests because many security properties — signing, anti-rollback, verify-before-load — are already binding from P1–P3; P6 adds the device-trust layer on top. Studio (P11) is the largest single area because it is where developer experience lives, and it comes last so that it is built on a proven engine rather than shaping one.

---

## Document Control

| Field | Value |
|---|---|
| Document ID | `SRS-PLUX-001` |
| Version | 1.43.0 |
| Status | Draft (living document) |
| Date | 2026-12-31 |
| Supersedes | 1.42.0 |
| 1.43.0 | 2026-12-31 | `SEC-033` to `SEC-035` and `SEC-038`, new: direct and sealed calls, the key document of the application, a second address, and strict mutual TLS towards an application (maintainer, 2026-12-31; request CR-0010; ADR-0150). `SEC-110` to `SEC-113`, new: request key, session, secret input and hints of the phone (request CR-0012; ADR-0152). `SEC-145`, `SEC-146`, new: an independent watch and the owner's stop key (task FPL-06; ADR-0155). `DAT-005`, new: money in minor units (task FPL-05; ADR-0154). `SEC-036`, new: permitted releases (request CR-0010; ADR-0151). `SEC-037`, new: the proven keys of a device in the assertion (request CR-0013; ADR-0153). Appendix F gets `PLX-6075` to `PLX-6079`. |
| 1.42.0 | 2026-12-31 | The institution's own gateway for the PIN (maintainer, 2026-12-31; CR-0007, ADR-0146): `USSD-021` lets the secret be sealed there, so that no program of the platform holds a digit; `USSD-020` lets the application end the running sessions of a person. `CLI-012` is `WIP`: the server refuses the command's token (D-34). |
| 1.41.0 | 2026-12-31 | The general confirmation (maintainer, 2026-12-31; CR-0009, ADR-0145): `SEC-028` and `SEC-032` let the application check the signature where an operation declares `verify: application`, and `SEC-028` covers the release, the language and the shown lines of the general form. `SEC-028` is `WIP` until the sheet shows it; the present form is unchanged. The registry of limits (§30.4) gains `sca.contentRows` and `sca.contentBytes`. |
| 1.40.0 | 2026-12-31 | `CHN-017` names all operations of the storage delegate and the hand-over of data-subject requests (ADR-0128 amended). `CHN-027` and `USSD-028` are `DONE`: a phone sends SMS where the SMS settings of the environment allow it, and a person approves in the app what was begun over USSD; both token audiences are off by default (maintainer, 2026-12-31, D-24). |
| 1.39.3 | 2026-12-24 | `AI-005`, `AI-006` and `AI-040` to `AI-042` are `DONE`: Studio asks for a change, draws the proposal while the model answers, shows both diffs, accepts it in whole or in part, marks it in the history, and administers providers, models, policy and use. `AI-043` stays `WIP` until images are supported, the other AI rows until a live model or their milestone (P12 plan, §3). |
| 1.39.2 | 2026-12-24 | Appendix G.1: the metrics of the `ai` role (`OBS-002`). `AI-001` to `AI-006`, `AI-010`, `AI-040` to `AI-044` and `AI-051` are `WIP`: their server part is built and tested with recorded answers; Studio and a live model are open. |
| 1.39.1 | 2026-12-24 | Appendix H.1: `egress.ai` (the `ai` role's certificate name and the local models it may reach, ADR-0134), and `ai.enabled` shows its default, `false`. A clarification. |
| 1.39.0 | 2026-12-24 | P12 plan decisions (maintainer, 2026-12-24; P12 decision record §3; ADR-0017, ADR-0133 to ADR-0136): `AI-004` names the index and the details on request instead of a selection by relevance; `AI-005` says how the visual diff is drawn and that accepting needs the permission and lock of the edit; `AI-042` (new) bounds security-relevant changes, `AI-043` (new) what is stored and for how long, `AI-044` (new) limits AI to development and offers it under every security profile; `AI-060` (MCP) is parked (§4.3, §5.5). `SRV-001`, §6.3 and §6.7 name the `ai` role; Appendix F allocates `PLX-9001` to `9099`; Appendix H drops one fixed provider and model and adds the way out and the retention. |
| 1.38.0 | 2026-12-23 | `AI-007` defines a free AI model as one with open weights that can be self-hosted at no licence cost, and `AI-050` measures on such a model, for which a hosted API may stand in in CI (maintainer, 2026-10-29, P12 decision record OQ-1; ADR-0133). §5.1, §34.1 and §34.3 follow; §32 lists ADR-0017 with its final title and ADR-0133 to ADR-0136. |
| 1.37.0 | 2026-12-23 | Phases P13 (Payments), P14 (Collaboration) and P15 (Multi-tenant operation) are parked, to be reviewed (maintainer, 2026-12-23; ADR-0132): §5.5 (new) lists them, §4.3 says what parking means, and §5, §5.2, §24–§26 and Appendix K no longer count them. P16 follows P12, and `SAAS-001` moves from P15 to P16. No requirement is withdrawn. Version 1.36.0 is Phase P17 (USSD), prepared on its own branch. |
| 1.36.0 | 2026-12-22 | Phase P17, Full USSD (maintainer, 2026-11-02 to 2026-11-11, approved 2026-12-22; [decision record](plans/pre-12-full-ussd-decisions.md) D-1 to D-33; ADR-0123 to ADR-0131). New §36 with the areas `CHN` and `USSD`; new rows `STU-135`–`STU-150` (§21.14), `CLI-009`–`CLI-014`, `DEP-061`–`DEP-066` and `NFR-050`–`NFR-054`. §5 places P17 between P11 and P12. §3.2 has a written exception for the Plux-hosted user-data store. §6 gains the role `ussd` and the layering rule L-8. `SRV-001`, `HST-001`, `HST-010`, `SEC-007`, `SEC-027`, `SEC-032`, `SEC-053`, `SEC-080`, `SEC-161`, `ANL-001`, `ANL-002` and `GEN-001` state their part on text channels. §30.1, §31, §34.3, §35 and the appendices D, F, H and K follow. No `Status` cell of an existing row changes. |
| 1.35.0 | 2026-12-20 | `STU-117` (new): Studio lists, adds, edits and removes each environment's variables in a form, a name and a value per environment, validated as the server validates them; the JSON editor stays available (maintainer, 2026-12-18, build log row 501: an environment's variables could be edited only as JSON). |
| 1.34.0 | 2026-12-16 | `AST-005` (new): video and audio are assets, and an asset may be delivered on demand — fetched from Plux storage when a widget first shows it, verified against its signed hash, kept — instead of with every sync; media widgets take `asset:<key>` (maintainer, 2026-12-16, build log rows 428 and 446; ADR-0122). |
| 1.33.0 | 2026-12-16 | `NAV-013` (new): a page whose guards decided its entry in place runs them again when the sign-in state changes — a new auth delegate or user context, or `Plux.notifyAuthChanged()` — and shows what they decide then (maintainer, 2026-12-16, build log row 495: a shell tab that a guard had sent to sign-in kept the sign-in page after the user signed in). |
| 1.32.0 | 2026-12-16 | `AST-004` (new): a plugin declares the images its expressions may choose (`dynamicAssets`, by asset key), as it declares its `dynamicIcons`, and an image source whose URL is `asset:<key>` shows the declared image; any other key fails safely — the image's error state and a report, never a request and never an undeclared asset (maintainer, option A of build log row 456). No `MUST` changes: remote image URLs stay HTTPS on a declared domain (`SEC-080`, `AST-002`). |
| 1.31.0 | 2026-12-15 | A dev session in the Dev app may stand in a signed-in user (maintainer, 2026-12-15, build log row 417; ADR-0121): `DEV-005` (new) — in a debug build of the Plux Dev app, which has no auth delegate, a developer sets from the Dev app's session controls a stand-in user for whom `user.authenticated` reads true, so pages behind an authentication guard (`NAV-009`) can be walked; it supplies no token, so a source that needs the user's token still fails with `PLX-5107` unless mocked (`DEV-031`); the Dev app shows it while it stands in; it ends with the dev session, when the app is left and on the app's `logout`; release and profile builds refuse it. It is not end-user login (`HST-010`). |
| 1.30.0 | 2026-12-08 | The Dev app keeps the last dev bundles (maintainer, 2026-12-08; ADR-0118, revising ADR-0087 and ADR-0109): `DEV-004` (new) — per app, the last dev bundle set the Dev app applied stays on the phone after the session ends, sealed under a key the phone holds and within the app's store quota, and opens without Studio on the same runtime as production after its signature and hashes are verified again under the development key the phone trusts for the app; joining a session later continues live and replaces it; everything kept is deleted when the phone signs out, its sign-in is revoked or lapses, or the app's key is no longer trusted. The §20 trust paragraph says so: a host app's debug build still discards its overlay. A kept set has no time limit (the maintainer: "keep it forever"; ADR-0118, "Expiry of a kept set", option A): its dev manifest's expiry is checked against when the phone received it. |
| 1.29.2 | 2026-12-08 | Appendix E.2: `device.locale` is the app's effective locale, a tag the release supports — the one `t()`, `format.*`, `device.textDirection` and `device.calendar` follow — and not the host's tag (maintainer, 2026-12-08, option A of build log row 370; ADR-0066 Revision 2026-12-08). A clarification. |
| 1.29.1 | 2026-12-07 | `DAT-001`'s static data is a static source's `config.value`, a literal of its type in the signed bundle; its `mock` stays a design-time fixture (maintainer, 2026-12-06, option C of build log row 360; ADR-0048 Revision 2026-12-07). A clarification; the requirement is unchanged. |
| 1.29.0 | 2026-12-04 | `LIM-001`: a format rule (the length of a key, name, label, password or link) is not a limit and may stay in code; quotas stay in the registry, which gains `notifications.titleBytes`, `notifications.bodyBytes`, `telemetry.fieldBytes` and `telemetry.fieldsPerEvent` (maintainer decision, systematic audit finding AUD-DUP-03; ADR-0116). |
| 1.28.0 | 2026-12-04 | `SYN-016` (new): a channel with no release yet is answered `no_release` and is a sync state, not a failed sync; a device holding a release keeps it (maintainer decision, build log row 272; ADR-0115). |
| 1.27.0 | 2026-11-29 | `SRV-065`: the per-IP limit counts only calls made without a verified credential, public calls and calls refused for their credential; a call whose credential is verified counts against its principal or device and not its address, so the people behind one address do not share one allowance (maintainer decision of 2026-11-29, systematic audit finding AUD-API-01; ADR-0114). |
| 1.26.1 | 2026-11-26 | `GOV-023` is `WIP` again: the visual diff of the publish flow is parked (maintainer, 2026-11-26, build log row 300; ADR-0113) — the diffs step and approval no longer wait for a render, Studio says the visual diff is coming soon, and approvers see the JSON diff of the changed documents. `STU-100` stays `WIP`. |
| 1.26.0 | 2026-11-25 | Appendix C.2 adds `PositionedDirectional` (P11): a child of a `Stack` placed by its start and end edges, which follow the reading direction, as Flutter's widget of that name (build log row 148). |
| 1.25.0 | 2026-11-25 | `STU-024`: an app export names the app's server-side setup in its manifest without any value, and an import or a duplicate lists what the new app lacks as still to do (maintainer decision of 2026-11-24, build log row 178; ADR-0102, Revision 2026-11-25). |
| Change process | Amendments are made by pull request against `docs/requirements.md`. A change to a `MUST` requirement requires a corresponding ADR. The version is incremented per Semantic Versioning: a breaking change to an existing requirement is a major increment, a new requirement is a minor increment, and a clarification is a patch increment. |

### Revision history

| Version | Date | Summary |
|---|---|---|
| 1.0.0 | 2026-09-25 | Initial baseline. |
| 1.1.0 | 2026-09-26 | Functions with explicit `server`/`device` placement and standard Go; no-code app generation; mixed native/plugin screens and route-name addressing without host code changes; Plux Canvas replaces the Flutter Web renderer; limits and quotas framework; bundle design principles replace the IDL sketch; security profiles renamed `standard`/`strict`/`maximum`; multi-tenant operation replaces hosted SaaS; editions and licensing; decisions on delta algorithm, AI provider and analytics store; brand; international positioning. |
| 1.1.1 | 2026-09-26 | Phase 0 delivered: P0 requirement statuses updated; §33 and the P0 deliverables describe the actual workspace layout, tooling and licensing files; `RT-051` withdrawal worded as a rationale (found by `reqtrace lint`). |
| 1.1.2 | 2026-09-26 | Phase 1 clarifications: section-directory entries are 72 bytes, matching their fields (App. B.1); `BND-004` names the `schemas` section as App. B.2 does; the structural primitive `Switch` is renamed `Match` (App. C.1); App. E.1 points to the complete PXL grammar; App. A shows action graphs as their own documents, as `SCH-006` requires, with identifiers on state entries and parameters (`SCH-002`); ADR-0025 added to §32; App. E.2 adds the `event` root that event handlers read (ADR-0002, ADR-0010, ADR-0025). |
| 1.1.3 | 2026-09-27 | Phase 2 clarifications: §6.3 lists the server modules the decomposition needs beyond the original sketch (`tenancy/`, `cache/`, `httpx/`, `server/` and the generated `pluxv1/`); §33 places the manifest's schema with the JSON Schemas, since App. B.3 defines the manifest as signed canonical JSON rather than a FlatBuffers buffer (ADR-0003, ADR-0004, ADR-0005, ADR-0006, ADR-0007, ADR-0015, ADR-0020). |
| 1.1.4 | 2026-09-28 | App. B.3: the per-device sync plan and download URLs are shown outside the signed part of the manifest, as the maintainer confirmed (ADR-0004, implementation notes). |
| 1.1.5 | 2026-09-28 | MinIO no longer publishes container images: §6.2, `DEP-002` and App. H name an S3-compatible store, SeaweedFS in the Compose stack (maintainer decision; ADR-0007, Revision). |
| 1.1.6 | 2026-09-28 | `SRV-020`: documents are stored as their canonical JSON bytes, zstd-compressed and addressed by SHA-256, rather than as `JSONB` (maintainer decision; ADR-0007, Revision). |
| 1.1.7 | 2026-10-01 | `RT-061`, `NFR-009`: the size budget is set per build — ≤ 3 MiB for the App Bundle download per ABI and the thinned IPA, ≤ 6.5 MiB for an APK per ABI, which stores the Dart code uncompressed — replacing ≤ 3 MiB for the arm64 APK (maintainer decision; ADR-0036). |
| 1.1.8 | 2026-10-01 | `NFR-006`: the up-to-date check counts the manifest request's bodies, not headers or the device-token request, which grow with DPoP from P6; the device sends a digest of its installed bundles (maintainer decision; ADR-0037). `RT-002`: Flutter support starts at 3.47, the stable current when P3 closes — the previous stable 3.44 cannot resolve the build-hook stack, and no dependency is downgraded (maintainer decision; ADR-0038). |
| 1.1.9 | 2026-10-01 | Appendix J: the app icon's "x" becomes four arms meeting at a central node on a subtle Plux Violet gradient, a lockup of icon and wordmark is added, and the brand SVGs carry outlined letters (maintainer request: a new README and logo). |
| 1.2.0 | 2026-10-01 | Phase 4 plan (maintainer decisions; ADR-0039, ADR-0042): the action-graph engine core moves into P4, so `condition`, `emitHostEvent` and `stop` are re-tagged P4 in Appendix D (`stop` at R1's review, 2026-10-02, so a guard graph returns its result) and §5.1's P4 and P5 rows say who delivers the engine; `HST-034` and `DX-001`, the ten-minute quick start, move to P10 and its deliverables, so Appendix K counts 29 P4 and 17 P10 `MUST`s; Appendix F lists the navigation and host-integration codes `PLX-4102`, `PLX-4103` and `PLX-4201`–`PLX-4203`; Appendix E.2 adds `user.authenticated`, read from the host's auth delegate (ADR-0040). `CI-002` is `DONE` with affected-only CI and dependency caching (ADR-0043). |
| 1.2.1 | 2026-10-02 | `RT-061`, `NFR-009`: the Android budgets are raised — ≤ 4 MiB for the App Bundle download per ABI and ≤ 10 MiB for an APK per ABI, replacing 3 MiB and 6.5 MiB; the thinned IPA stays ≤ 3 MiB (maintainer decision; ADR-0036, Revision). |
| 1.2.2 | 2026-10-03 | Phase 4 delivered: P4 requirement statuses updated — 23 of its `MUST`s `DONE`; `WGT-030`, `ACT-060`, `NAV-009`, `NAV-010`, `HST-010` and `HST-021` `WIP` until the phases the P4 plan names complete them (§3.2); `RT-021`, `HST-013`, `STA-030` and `NFR-011`, which P4 advances, `WIP`. The header and Document Control carry the latest revision (P4 plan, A21). |
| 1.3.0 | 2026-10-04 | Phase 5 decisions (maintainer, 2026-10-04; P5 plan §2.1, B1–B2): Appendix D adds `emitEvent` (Component, P5), with which a component emits its declared events (ADR-0045); `RT-060` and §33 add the optional package `plux_location` for `getLocation` (ADR-0051); `DB-001` says the core's built-in store implements `PluxDatabaseAdapter` for persisted state, the key-value store, the response cache and the outbox, and collections use `plux_db_drift` or a host adapter, as §6.4's `db/` and Appendix H.2's `databaseAdapter` now say (ADR-0049); `SEC-080` names the approved capability set — the app document's optional `capabilities`, narrowed at run time by `PluxConfig.allowedCapabilities` — and leaves its governance approval to P9, with §7.1 and Appendix H.2 to match (ADR-0051); notes on `DB-003` and `DEP-060` record the deferral of the ObjectBox, Hive CE and Sembast adapters to a later phase and of the demonstration environment to P9. ADRs 0045–0052 record the P5 designs. |
| 1.3.1 | 2026-10-05 | `RT-061`, `NFR-009`: the App Bundle download and the thinned IPA budgets rise to ≤ 5 MiB each, the APK stays ≤ 10 MiB; `QA-007`: the size gate fails on growth beyond 20% over the committed overhead, other benchmarks stay at 10% (maintainer decision, P5 plan §2.1 B7; ADR-0036, Revision 2026-10-05). |
| 1.3.2 | 2026-10-06 | Phase 5 delivered: P5 requirement statuses updated — `ACT-001`–`ACT-007`, `ACT-020`, `ACT-031`, `ACT-061`, `STA-001`–`STA-004`, `STA-010`, `STA-020`, `STA-030`, `STA-040`, `DAT-002`–`DAT-004`, `DAT-010`–`DAT-012`, `DAT-020`, `DAT-030`, `DAT-031`, `DB-001`, `DB-004`–`DB-006`, `DB-008`, `DB-009`, `ANI-001`–`ANI-008`, `HST-013`, `TST-004` `DONE`, with the cross-phase `HST-001`, `HST-021`, `RT-021`, `NAV-010`, `WGT-012`, `WGT-021`, `LIM-004` and `RT-015`; `ACT-008`, `NFR-011`, `PXL-004`, `NFR-010`, `NFR-004` and `DB-007` `WIP` until the reference-device run, and `ACT-030`, `DAT-001`, `DAT-080`, `DB-002`, `DB-003`, `SEC-080`, `TST-001`, `TST-002` and `DX-004` `WIP` until the phases the P5 plan names complete them (§3.2). |
| 1.4.0 | 2026-10-07 | Phase 6 decisions (maintainer, 2026-10-07; P6 plan §2.1 B1–B21 and §2.2 Q1–Q3): `SEC-001` software keys flagged, accepted only where `allowSoftwareKeys` allows and capped at `AL1`, StrongBox for the DPoP key decided by measurement; `SEC-007` the iOS mapping and the Android verdict per profile; `SEC-009` the grace per profile in the text; `SEC-023` the in-memory fallback under `standard` and `strict`; `SEC-025` the refresh evidence per platform; `SEC-028` verification only by the Plux server; new `SEC-030`–`SEC-032` (the secure gateway) and `SEC-182` (remote security configuration); `SEC-041` pins from `PluxConfig` and signed metadata; `SEC-043` the P6 and P7 parts; `SEC-050`, `SEC-121` thresholds and expiries; `SEC-053` no deltas, decryption into memory; `SEC-073` the stores covered; `SEC-090` `OtpInput`'s options, re-tagged P6 in Appendix C; `SEC-120` the backends; `SEC-180` Studio in P11; §15.12 the P6 settings; new `NFR-012`, `NFR-013`, `NFR-025`; Appendices F, G, H and K (ADR-0012, ADR-0053–ADR-0060). The header date now matches the revision history. |
| 1.4.1 | 2026-10-08 | App. H.1: attestation is configured per app (`attestation.apps`) with an installation-wide `developmentProvider` switch, and the replay cache uses `cache.valkeyURL`, which takes a Sentinel URL, instead of a separate Sentinel list (maintainer decisions; ADR-0012, Revision). |
| 1.4.2 | 2026-10-08 | P6 S0–S6 delivered on `feat/p6-s2-device-trust`: `SEC-005`, `SEC-008`, `SEC-020`–`SEC-022`, `SEC-024`, `SEC-025`, `SEC-029`, `SEC-040`, `SEC-050`, `SEC-051`, `SEC-056`, `SEC-120`–`SEC-122`, `SEC-141`, `SEC-182` and `NAV-009` `DONE`; `SEC-000`, `SEC-001`–`SEC-004`, `SEC-006`, `SEC-007`, `SEC-023`, `SEC-041`–`SEC-043`, `SEC-180` and `NFR-012` `WIP` until the milestones, the real-device check (B2 layer 3) or the reference-device run named in plan p6 complete them. |
| 1.4.3 | 2026-10-11 | Server-held configuration (maintainer decision, 2026-10-11; ADR-0061), a follow-on milestone of P6: new `DAT-090`–`DAT-097` (§14.4) — typed configuration values per app and environment in two tiers, `server-bound` values the gateway binds into requests at declared locations and `live` values a device fetches over its DPoP-bound channel, with an epoch and a version on every gateway call so that no value is stale where it takes effect; `DAT-003` also allows the secure gateway's server-bound values for calls that need server-held secrets; the `bundled` tier is the existing environment variables (`GOV-010`) and may lag. |
| 1.5.0 | 2026-10-13 | Phase 7 decisions (maintainer, 2026-10-13; P7 plan §2.1 D1–D9, §2.2 C1 and C6, §2.5): Plux Functions are written in **Rust** (D1) — the §5.1 P7 row, §16 with its example, `FN-001`–`FN-004`, `FN-030`, `FN-033` and `FN-040` rewritten, with the SDK crate `plux-fn` at `github.com/nightCode42/plux3/sdk/fn` (D4), the repository layout (§33), the technology decision (§34) and the Go-editor wording (`STU-063`, `STU-110`) updated; `FN-050` names WAMR in interpreter mode in the optional package `plux_functions` (D2); builds run on the server in a new `builder` role (D3, `FN-016`) with a `wasm-opt` step (D9), only signed builder artifacts are deployable (`FN-009`) and builds are reproducible (`FN-019`); our own `egress` forward proxy (D5, `FN-017`); the server key-value store (D8, `FN-018`); until the approval engine (`GOV-020`, P9) `FN-007` and `FN-055` require a dedicated RBAC permission with step-up (D6); `FN-031` and `FN-032` split (D7) with new `FN-034`, `FN-035` (P11) and `FN-036` (P10); `FN-011` names the registry keys; new `SEC-123` (imported signing keys, C1); `SEC-043` covers `builder` and `egress`; §6.3 gains the `builder` and `egress` roles and L-4 names them; §5.4 anchors additive-only evolution (`BND-000`, `SCH-000`, `SRV-000`) to the first release, 0.0.1 (C6); §30.4, Appendix F (functions range, `PLX-6080`, `PLX-6081`) and Appendix K updated; ADR-0011 accepted for Rust and ADR-0062 (host ABI), ADR-0063 (builds and provenance), ADR-0064 (isolation) and ADR-0065 (imported keys and the Apple receipt) proposed. |
| 1.5.1 | 2026-10-14 | Function versions are numbered per app and reach another environment only by promotion; a release promotion is refused until every function version it pins is promoted there (maintainer, 2026-10-14; `FN-006`; ADR-0063). Appendix H.1 gains the `functions`, `fnrunner`, `egress` and `builder` configuration (P7 plan §2.6 M6). `FN-023` and `NFR-022` measure the first invocation after the deploy-time compile, on the CI reference runner, the warm gate on the median of five rounds (M9, M10; ADR-0064). Appendix G.1 lists the function and egress metrics as implemented: no `function` label, so a tenant's functions add no Prometheus series; per-function numbers come from the stored invocations (`FN-032`) (M11). Statuses at the P7 exit: `FN-001`–`FN-013`, `FN-015`–`FN-024`, `FN-030`–`FN-032`, `FN-050`–`FN-055`, `NFR-022`, `SEC-123`, and the P7 parts of `HST-010` and `SEC-043` → `DONE`; `FN-056` `WIP` until the reference-device run; `FN-014` (`MAY`) not taken. |
| 1.6.0 | 2026-10-16 | Phase 8 decisions (maintainer, 2026-10-16; P8 plan §2.1 D1–D17, §2.4 A1–A2): `I18N-001` names the MessageFormat subset; `I18N-002` covers the pinned CLDR data at `modern` coverage; `I18N-003` names the Ethiopian, Umm al-Qura and Persian calendars and Latin digits by default; `I18N-006` the `l10n_missing` event; `I18N-008` statuses in the document, the translator role and permissions, a lock per locale and approval-only releases; `A11Y-002`–`A11Y-004` severities and `accessibilityBlocksPublish` (§15.12); `A11Y-008` waivers and JSON/HTML reports; `QA-011` accessibility-tree passes in CI and live screen readers on the device checklist; `TST-003` `plux golden` and the optional gate; `GOV-002` notes the P8 translator role; `RT-060` adds `plux_player`, `plux_markdown`, `plux_maps_google`; §17.1 locale data and calendars; Appendix C package columns, Appendix D `announce`, Appendix E `device` fields, Appendix F `PLX-9300`, Appendix G.2 `l10n_missing`; §32 ADRs 0066–0071. The 1.4.1–1.5.1 rows move from the field table into this history, unchanged. |
| 1.6.1 | 2026-10-18 | Size split (maintainer, 2026-10-18; ADR-0071 Revision): the P8 catch-up grew `plux_flutter` past the `RT-061` budgets, so `RT-060` adds the optional package `plux_components`, which builds the Layer 2 components most apps do not use and sixteen Layer 1 widgets that pull large parts of the Flutter framework into a build; Appendix C names the package for each of them, and its Layer 1 note lists the sixteen. No requirement text other than `RT-060`'s package list changes. |
| 1.7.0 | 2026-10-18 | P9 plan decisions (maintainer, 2026-10-18; P9 plan §2.1; ADR-0072): §5 adds Phase P16 "Super-app and partner mini-apps" (M4, after P15), and `HST-020` moves to it; `SEC-191` moves to P12 (before Plux 1.0); `DX-005` and `DEP-060` are `WITHDRAWN`. §15.12 names the settings `publishApprovals`, `requiredTests` and `experimentApproval`; §18.2 states the default approval policy per security profile and the 24 h break-glass review default; Appendix F lists the new P9 ranges; Appendix G.2 adds `fatal_error`, `flag_evaluated` and `control_applied` and states the consent category of the session, health, exposure and control events. |
| 1.8.0 | 2026-10-21 | Restriction policies (maintainer, 2026-10-21; ADR-0086): new `GOV-006` (restrictions as ceilings over grants, deny wins, last-owner guard, row-level security for app-wide restrictions) and `GOV-007` (effective permissions, change notices, explain and simulate); `GOV-002` adds the area → feature → action grouping of the permission catalogue. |
| 1.9.0 | 2026-10-22 | P10 plan decisions (maintainer, 2026-10-22; P10 plan §2.1 D-1 to D-11; ADR-0087 to ADR-0093): the Studio-written rows are split (D-3, ADR-0088) — `DEV-002` binds the pairing token to "the user who creates the session", and `DEV-011`, `DEV-030`, `DEV-031`, `DEV-032` and `DEV-033` state the device, server and CLI capability (P10), each with a new P11 row for the Studio interaction (`STU-130`–`STU-134`, new §21.13); `DEV-010` and `DEV-021` stay whole as properties of the channel. `DEV-010` and `NFR-030` give the P10 measurement method — from a file save in `plux dev` to the section applied and rendered on the device, over the netsim good-Wi-Fi profile — and Studio's autosave joins in P11 (D-4). `DEV-001` runs `plux_security` report-only in development environments, with simulated detections (D-8, ADR-0091, ADR-0057 Revision). §20 states the transport: a WebSocket device channel served with `github.com/coder/websocket`, unary ConnectRPC for every command, a DPoP-bound short-lived socket ticket, development-signed dev bundles verified against pinned development roots, the CLI as a second client in the sequence diagram, the permissions `devsession.create` and `devsession.observe`, and step-up only when the organisation's policy requires it (D-1, D-2, D-5; ADR-0087, ADR-0075 Revision). `SYN-014` is re-tagged from P3 to P10 with its deferral recorded (D-9, ADR-0092). Appendix F lists `PLX-9200`–`9209`, `PLX-9230`–`9233` and `PLX-3500`–`3503`; Appendix H adds the `devSession` configuration and `PluxConfig.backgroundSync`; Appendix K is recounted from the requirement tables after the split and the re-tag, which also corrects figures that had fallen behind the tables and adds Phase P16. §6.3 names the CLI as a client of `devsession/`. No `Status` cell changes. |
| 1.10.0 | 2026-10-24 | P11 plan wording (maintainer, 2026-10-24; P11 plan §2.3 O-5, O-12 to O-14, O-19; ADR-0013, ADR-0014, ADR-0026 Revision, ADR-0073 Revision, ADR-0098, ADR-0100): `STU-001` names shadcn/ui on Base UI, Vite on the Bun runtime and CodeMirror 6 beside Monaco, and the §3 technology table follows (Radix is dropped); `STU-002` has the server sign in and hold the sessions while the BFF keeps no session state, serves the sign-in pages, hosts the OpenID Connect callback and SAML assertion consumer and passes the session cookie and CSRF token through; `STU-006` shapes text with SkParagraph at the pinned Skia revision; `STU-010` replaces the 12–20 px radius tokens with 18–24 px on panels, cards and dialogs, full pills on controls and smaller radii only for small elements; `STU-024`, `STU-055` and `STU-060` mark their AI entry points as arriving with P12; `STU-115` has Studio show signing keys and certificate pins with their rotation state and link the key-ceremony runbook, and manage capability grants and the security profile; the §21 Functions area has a Rust editor; `GOV-002` and `GOV-003` map every Studio command to the server permission that guards its RPC, add a permission with its server check where none covers a command, treat interface-only switches as settings, and name `library.manage` and `library.publish`; `CI-006` extends reproducible builds to the Studio build; `QA-007` replaces Lighthouse CI with Playwright traces with `web-vitals`. Appendix J limits the brand tokens to the wordmark and brand accents and points Studio's interface at the derived UI-language scales (arrows navy at rest, violet when hovered or selected; `navy.900` text, `green.700` and `amber.800` status text, `porcelain.100` canvas). Appendix F allocates `PLX-9400`–`9499` to Studio and its BFF with sub-ranges; Appendix H adds the `studioBff` configuration. Appendix K needs no recount: no requirement row is added or removed. No `Status` cell changes. |
| 1.11.0 | 2026-10-30 | Studio design (maintainer, 2026-10-30; ADR-0103): `STU-010` replaces the Porcelain description (whitish workspace, 18–24 px radii, pill controls, floating panels) with shadcn/ui as it ships — its components, layouts and blocks on Base UI in the `nova` style, its `neutral` theme, Inter and lucide, with light, dark and system themes. Appendix J points Studio's interface at shadcn's theme; the brand accents stay for the wordmark, Plux Canvas and the sign-in sample apps. No `Status` cell changes. |
| 1.12.0 | 2026-10-31 | Studio colour (maintainer, 2026-10-31; ADR-0103 amended): `STU-010` names shadcn's `mist` base colour with its `indigo` theme in place of `neutral`, with elevation and frosted glass on what floats; Appendix J follows. The Document Control table catches up with the header, which 1.11.0 did not update. No `Status` cell changes. |
| 1.13.0 | 2026-11-01 | Studio colour, second pass (maintainer, 2026-11-01; ADR-0103 amended): `STU-010` names shadcn's `zinc` base colour with its `indigo` theme in place of `mist`, the shell's surfaces a clear step apart, and colour in small solid marks rather than washes or glows; Appendix J follows. No `Status` cell changes. |
| 1.14.0 | 2026-11-04 | Studio left panel (maintainer, 2026-11-04; ADR-0103 amended): `STU-061` keeps four tabs — **Layers** holds the screens and the selection with the tree, **Data** holds state and data sources — where it listed seven; a layer's name, hidden and locked are editor-only settings in the node's `x-studio` object (`SCH-004`). No `Status` cell changes. |
| 1.15.0 | 2026-11-11 | Dev app phone sign-in (maintainer, 2026-11-11; ADR-0104): `DEV-002` lets the pairing token reach a phone the session's person signed in to the Plux Dev app, after that person picks on the phone the number their Studio session shows, as well as by QR code; Appendix F adds `PLX-9210` (number does not match), `PLX-9211` (no live Studio session) and `PLX-9212` (phone request closed). |
| 1.16.0 | 2026-11-18 | Function dependencies (maintainer, 2026-11-18; ADR-0105, amending ADR-0063): `FN-003` — dependencies travel as the `.crate` archives crates.io publishes, checked against the lock file's SHA-256 and stored once per organisation, and the builder makes the vendored tree from them; `FN-016` — the allowlist of build scripts and procedural macros pins each version to the SHA-256 of its published archive and accepts them from crates.io only. New registry limit `function.sourceCrates`; `function.sourceArchiveSize` bounds a source with its crate archives. The upload format and the internal builder protocol change incompatibly before 0.0.1 (`SRV-000`). |
| 1.17.0 | 2026-11-19 | Build isolation (maintainer, 2026-11-19; ADR-0106, amending ADR-0063): `FN-016` — each build runs in a private view of the filesystem (the toolchain read-only, its own scratch directory writable, a `/proc` of its own PID namespace), restricted to the same by Landlock and holding no capabilities, so it can neither read nor change another build's files or processes; a machine that cannot provide this refuses to build. The builder's deployment gains seccomp rules for the sandbox's mounts, an unmasked `/proc` for the builder container (a user-namespaced pod in Kubernetes) and an AppArmor profile for hosts with AppArmor. |
| 1.18.0 | 2026-11-19 | Build caches (maintainer, 2026-11-18, build log #161; ADR-0107): `FN-016` — the builds of one organisation share one cache of the crates.io dependencies they compiled, which no other organisation's build can see and from which no function's own compilation is ever reused. New registry limit `function.buildCacheSize`; the builder role's `builder.cacheDir` and `builder.cacheBytes`; the internal builder protocol gains `cache_key`. |
| 1.19.0 | 2026-11-19 | Gateway changes need a step-up (maintainer, 2026-11-19, build log #167; ADR-0108): `SEC-103` adds changes to the gateway's upstreams, trusted user identity providers and configuration values; `DAT-090` — values are changed with the new permission `gateway.manage` (high risk, step-up, environment scope) instead of `app.manage`, which upstreams and identity providers also need. Owner and Admin hold it. |
| 1.20.0 | 2026-11-23 | The Dev app's trust (maintainer, 2026-11-23; ADR-0109, revising ADR-0087, ADR-0093 and ADR-0104): the §20 trust paragraph — the Dev app pins no key at build time; its phone pins the organisation's development root from the sign-in QR code, and each app opens with the development key that root certifies when the phone joins a session, development keys only (`SEC-056`). No requirement's text or status changes. |
| 1.21.0 | 2026-11-24 | No alignment guides or snapping on the canvases (maintainer, 2026-11-24, build log row 225; ADR-0110): `STU-032` no longer names snapping and alignment guides, `STU-050` no longer names snapping, and `STU-067` no longer names smart guides and distance measurement. A dragged box follows the pointer; the insertion indicator, the drop target and the marquee stay. |
| 1.22.0 | 2026-11-24 | A screen's frame grows to hold its content (maintainer, 2026-11-24, build log row 119; ADR-0111): `STU-056` — the frame grows to hold the page's own scroll content, its bars below that content, with a mark where the device's view ends; the translucent overflow region stays for content that overflows a box that does not scroll. |
| 1.22.1 | 2026-11-24 | `STU-024` says where a new app's Flutter project is offered: on the app's Native shell page once a release gives it signing keys, which the creation wizard's last step names instead of a download that cannot work before the first release (maintainer, 2026-11-24, build log row 234). A clarification; the requirement is unchanged. |
| 1.23.0 | 2026-11-25 | `CMP-030`: a lossless source (PNG, GIF, lossless WebP) gets lossless WebP variants only, no lossy AVIF, which the runtime would prefer and show blurred (maintainer, 2026-11-24, build log row 278; ADR-0027 Revision 2026-11-25). |
| 1.24.0 | 2026-11-25 | `STU-034`: a plugin is exported as a `.plux` archive with the translation keys, messages and assets it uses, and imported from one into another app; a plugin archive is manifest version 2 (maintainer decision of 2026-11-24, build log row 264; ADR-0102, Revision 2026-11-25). |
