<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: Apache-2.0
-->

# Stage 1: features of the platform

All of this belongs to gate **G1** and may begin as soon as BAS-03 is done. The first block is the critical path:
without it no payment in the wallet app works. The blocks run side by side.

## Functions the wallet waits for, and mini apps

| ID | Task | Owner | After | Size | State | Rows |
|---|---|---|---|---|---|---|
| FPL-01 | Sealed calls: the runtime encrypts for the application (CR-0010) | P-RUNTIME | BAS-03 D-05 | L | doing | SEC-033 SEC-034 SEC-035 SEC-036 SEC-038 |
| FPL-02 | Confirmation sheet for any application (CR-0009) | P-USSD | BAS-03 D-05 | L | doing | SEC-028 |
| FPL-03 | Session, secret input, request key, face picture (CR-0012) | P-RUNTIME | FPL-01 | L | doing | SEC-110 SEC-111 SEC-112 SEC-113 |
| FPL-04 | Proven keys in the assertion (CR-0013) | P-RUNTIME | FPL-03 | M | doing | SEC-037 |
| FPL-05 | A form for money, and a file from a page | P-RUNTIME | BAS-03 | M | doing | DAT-005 |
| FPL-06 | Signals and release records for an outside watch (CR-0011) | P-RUNTIME | FPL-01 D-07 | M | doing | SEC-145 SEC-146 |
| FPL-07 | Rest of the runtime: push token, kept Dev app, packages, sync in the background | P-RUNTIME | BAS-03 | M | doing | DEV-004 RT-060 SYN-014 |
| FPL-08 | Data sources and local databases complete | P-RUNTIME | BAS-03 D-09 | M | doing | DAT-001 DB-002 DB-003 |
| FPL-09 | Early contracts proven across languages and versions | P-RUNTIME | BAS-03 | M | doing | BND-008 BND-018 PXL-006 QA-003 QA-010 REL-003 REL-080 |
| FPL-10 | Mini apps: one host runs apps of several partners (P16, CR-0008) | P-RUNTIME | FPL-04 FPL-05 D-07 | XL | doing | HST-020 |
| FPL-11 | Organisations kept apart on one installation (P16) | P-STUDIO | FPL-43 | L | open | SAAS-001 |
| FPL-12 | Optional row: results of pure functions kept for a time | P-RUNTIME | FPL-10 | S | doing | FN-014 |

## Full USSD (P17), by the USSD session

| ID | Task | Owner | After | Size | State | Rows |
|---|---|---|---|---|---|---|
| FPL-21 | Small gateway for a PIN typed over USSD (CR-0007) | P-USSD | D-06 | L | done | — |
| FPL-22 | Studio's part of USSD (rest of U14) | P-USSD | BAS-02 | XL | done | CHN-029 STU-135–150 USSD-039 |
| FPL-23 | Evidence for every row whose code is merged | P-USSD | BAS-02 D-24 D-25 | L | done | CHN-002–028 CHN-030–033 CLI-009–011 CLI-013 USSD-001–006 USSD-008 USSD-010–036 USSD-038 |
| FPL-24 | Close the phase: deployment, chaos test, runbooks, reference app (U16) | P-USSD | FPL-21 FPL-22 FPL-23 | L | done | DEP-061 DEP-063 DEP-064 NFR-054 USSD-037 USSD-040 |
| FPL-25 | Server runtimes from the command line | P-USSD | FPL-24 D-34 | S | open | CLI-012 |

## AI generation (P12), by the AI session

| ID | Task | Owner | After | Size | State | Rows |
|---|---|---|---|---|---|---|
| FPL-31 | App skeleton from a prompt, and a page from a picture (rest of A6) | P-AI | BAS-01 | L | doing | AI-010 AI-011 |
| FPL-32 | Translations and accessibility (A7) | P-AI | FPL-31 | M | open | AI-030 I18N-013 |
| FPL-33 | Functions with tests from a description (A8) | P-AI | FPL-31 | L | open | AI-020 |
| FPL-34 | Evaluation with real models (A9) | P-AI | FPL-31 D-08 | L | open | AI-001–004 AI-050 AI-051 |
| FPL-35 | AI for USSD plugins (A11) | P-AI | FPL-24 FPL-34 | M | open | — |
| FPL-36 | Close the phase (A12) | P-AI | FPL-32 FPL-33 FPL-35 | L | open | AI-007 AI-043 AI-044 |

## Studio, server and developer stack

| ID | Task | Owner | After | Size | State | Rows |
|---|---|---|---|---|---|---|
| FPL-41 | Carry out the decisions of the end-to-end audit | P-STUDIO | BAS-03 D-09 | L | open | GOV-023 |
| FPL-42 | The canvas looks like the device and stays fast | P-STUDIO | BAS-03 | L | open | NFR-031 STU-005 STU-120 |
| FPL-43 | Missing screens: usage and limits, publishing, security of the profile, app settings | P-STUDIO | FPL-41 | L | open | LIM-005 STU-100 |
| FPL-44 | Studio in German and Arabic, and links to an outside portal (CR-0005) | P-STUDIO | FPL-43 D-07 | M | open | STU-012 |
| FPL-45 | Server: metrics of every role, visible jobs | P-OPS | BAS-03 D-08 | M | open | SRV-001 SRV-024 |
| FPL-46 | One command starts the full stack, for work and for a single machine | P-OPS | BAS-03 | M | open | DEP-002 DEP-020 |
| FPL-47 | The gaps no walk has touched yet | P-STUDIO | FPL-41 | L | open | — |

## Details

### FPL-01 — Sealed calls

**What:** a call from a page to the application can be sealed on the phone, so that neither gateway nor platform
reads it. Today's way stays; `direct` and `sealed` are additions, and a sealed call may use a second address.
**Do:** follow [CR-0010](https://github.com/akanone93/akanone93/tree/coordination/coordination/requests) and the
answers of D-05; test vectors shared with the wallet (`wallet/proto`); refusals for a changed, repeated, foreign and
late answer.
**Done when:** a page of `wallet/plugins` reads a balance through a sealed call on a device, and
`wallet/plugins/platform/sealed-calls.json` says `available`.

### FPL-02 — Confirmation sheet

**What:** the runtime draws a sheet itself: the application sends codes and values, the words come from the
translations, every line is shown completely, and the device key signs exactly what was shown.
**Do:** CR-0009 with D-05. The form of the content and its test vectors are pushed first, because the secret input (FPL-03)
and the PIN gateway (FPL-21) use the same form; the method `secret` is joined when FPL-03 is there. Android and iOS; refusal while another app draws over the sheet or the screen is shared;
long texts, right to left, 200 % text size.
**Done when:** the acceptance list of the request passes and a wallet payment is confirmed on a real phone.

### FPL-03 — Session, secret input, request key, face picture

**What:** a PIN is typed only into a field of the runtime that seals it at once; the application gets a session with
the person's number; each request is signed by a key of its own; a picture for a face check comes from the runtime.
**Do:** CR-0012 with D-05. Everything is off by default. **Done when:** no page, log or memory picture shows a digit, and
the wallet's sign-in runs with it.

### FPL-04 — Proven keys in the assertion

**What:** the application learns which keys the phone has proven to the platform. **Do:** CR-0013 with D-05, before
the first release, because the binding value changes. **Done when:** a key that was not proven is refused.

### FPL-05 — A form for money, and a file from a page

**What:** the platform reads money as amount and currency, the wallet sends currency and minor units; until both
agree, every plugin that shows money is refused for `live`. **Do:** `P-RUNTIME` agrees the form with `W-APP` through a request; the runtime reads whole minor units without
rounding, for currencies with 0, 2 and 3 places. The dispute page of merchants needs a file from the phone: `DAT-031` is closed, so first
check whether it already serves, and ask only for what is missing. **Done when:** `money-form.json` can be deleted.

### FPL-06 — Signals and release records

**What:** an outside watch receives which plugin releases are published and what the platform has noticed. **Do:**
CR-0011 with D-07. **Done when:** a published plugin that differs from the approved digest is found by the wallet's watch.

### FPL-07 — Rest of the runtime

**Do:** the runtime registers its push token, which it never does today (`AUD-DEV-01`), so that a silent push can
trigger a check; the Dev app keeps the last bundle after a session; the optional packages named in the
specification exist or the row is corrected by decision; updates in the background as an option.
**Done when:** a control check arrives by push on a real phone.

### FPL-08 — Data sources and local databases

**Do:** a data source of the kind `function` compiles but is never loaded (point 14 of the audit's decisions):
define and build it. Check the adapters for local databases, and encryption under the strict profiles.
**Done when:** every kind of `DAT-001` runs in the end-to-end app.

### FPL-09 — Early contracts

**Now:** these rows from P1 and P2 are built, but their proof across Go, Dart and older runtimes is not complete.
**Do:** shared vectors for each contract; a runtime that lacks a feature refuses the bundle and keeps the old one;
three versions back against the present server. **Done when:** each row names its test and is closed.

### FPL-10 — Mini apps

**What:** one app on the phone runs several apps with separate identity, storage and permissions.
**Do:** plan P16 first (it has no plan yet): rows, borders, threats, CR-0008. The wallet's market (`marketplace`) is
the first user. **Done when:** two partner apps run side by side and neither reads the other's data, also when one is hostile.

### FPL-11 — Organisations kept apart

**Do:** check what exists (row-level security, keys for each tenant) against `SAAS-001`, build the rest, and test with
two hostile organisations. P15 stays parked. **Done when:** the authorisation matrix covers every call with a foreign organisation.

### FPL-12 — Optional row

`FN-014` is a MAY. Recommended: decide at the end of stage 1 whether it is worth building; otherwise withdraw it by decision.

### FPL-21 — Small gateway for a PIN over USSD

It needed only the form of the content from FPL-02 (ADR-0145), which is delivered; FPL-02 itself waits for a real phone.

**What:** a program of the platform that takes a typed PIN from the operator, seals it for the application and
forgets it. **Now:** nothing of it is built. **Do:** CR-0007 with D-06, contract first; the content that is confirmed has the form of FPL-02. **Done when:** the wallet runs it as the part `ussd` of its own
cell (FWA-25), and no log or trace of any other program holds a digit.

### FPL-22 — Studio's part of USSD

**Done on 2026-12-30** with its browser tests ([exit report](../pre-12-full-ussd.md), §14). It was done when a designer builds, checks, tests and
publishes a USSD plugin in Studio without the command line.

### FPL-23 — Evidence for every row

**Now (2026-12-31):** two rows are left. `USSD-028`: the approval in the app is built on `claude/magical-goldberg-isfxbm` and not
merged; `CHN-027`: `sendSms` from a phone is refused. Both need a new use of the token exchange (D-24). **Do:** join them with
migration 0090; the text of ADR-0128; private addresses per connection; the command-line tool without AGPL code (D-25).
**Done when:** `make trace` is green and each row has the status its evidence allows.

### FPL-24 — Close the phase

**Do:** plan §8 to §10: deployment, benchmarks, chaos test, the operator document, runbooks, threat model,
the transfer flow of Plux Bank on USSD, the full gate. `NFR-050` to `NFR-053` are measured on the reference machine in PRE-05 and do not hold this task. The check against a
real operator is PRE-11. **Done when:** the exit criteria X1 to X8 of the plan hold.

### FPL-25 — Server runtimes from the command line

**Do:** the server refuses every token on `ServerRuntimeService`, so `plux ussd runtimes` never works against it; its test used a
stand-in. Carry out D-34. **Done when:** a test runs `plux ussd runtimes enrol` against a real server. Until then Studio enrols.

### FPL-31 — App skeleton and pictures

**Do:** finish A6.3: the assistant on the app canvas, "From an AI prompt" in the new-app wizard, texts in three
languages, tests, documents (D-32); then A6.4: a page from a picture for models that read images.
**Done when:** each task replays in both output modes, and the end-to-end test of Studio passes.

### FPL-32 — Translations and accessibility

A7 of [the plan](../p12.md#6-milestones). **Done when:** a suggestion that breaks a placeholder or a glossary term is never offered.

### FPL-33 — Functions with tests

A8. **Done when:** a scaffold with a failing test never counts as ready, and a check build carries no signature.

### FPL-34 — Evaluation with real models

**Now:** no live model has answered yet. **Do:** the live "hello" with a hosted and a local model; 110 prompts each
night; prompts with versions; failures sorted by cause. **Done when:** the first full night is recorded and the
targets of `AI-050` are met.

### FPL-35 — AI for USSD plugins

A11. It waits for the end of P17, by order of the maintainer. **Done when:** a page made for USSD has no blocked element.

### FPL-36 — Close the phase

A12 without the penetration test, which is PRE-20: threat model, privacy, the setup guide with two free defaults,
runbook, manual checks, reference app, load test, five nights (D-08). **Done when:** X1 to X7 hold.

### FPL-41 — Decisions of the end-to-end audit

**Do:** build what D-09 answers, the points marked "before 0.0.1" first (generated class name, stage of a rollout,
search rights). Then the open canvas findings E-A-L7, E-A-O3-01 and E-A-O3-02. **Done when:** the table of
decisions has no row without a commit.

### FPL-42 — Canvas

**Do:** build log rows 131, 146, 214, 270, 293, 295 and 524 (the check of a large app takes minutes); second look
at the categories C2, C4, C7 and C11 of the [systematic audit](../systematic-audit/README.md); a proposal for the three rules of the design gate that are switched off. **Done when:** 100
screens and 200 plugins pan at 60 frames a second on the reference laptop.

### FPL-43 — Missing screens

**Do:** the briefs `s81-usage.md` and `s81-wizard-finish.md`; the screens that D-09 names. **Done when:** each of the 51
calls without a caller has a screen, a command or a written reason.

### FPL-44 — Languages of Studio, links to a portal

**Do:** every text through the catalogue; read by native speakers in PRE-18; a link and sign-in with OpenID
Connect to an outside portal, no shared session. **Done when:** a walk through Studio in German and in Arabic finds no
untranslated and no broken text.

### FPL-45 — Server

**Do:** a role without `api` serves no metrics today, and the depth of the job queue is never recorded; repair both
(opening a port is part of D-08, point 10); jobs with their failures in the admin pages; the lint findings in
`compiler/media/av.go`; limits of the render worker above their default values; the follow-ups in §10 of the P9 hand-off, each checked and then built or closed. **Done when:** each role shows its metrics on the dashboards.

### FPL-46 — One command

**Do:** `make dev` with all three languages reloading, and the single-machine stack with every role that exists now
(`ussd`, `ai`), each with example apps. **Done when:** a person with an empty machine reaches Studio with one command.

### FPL-47 — Gaps no walk has touched

**Do:** the open cells of the [audit's matrix](../e2e-audit/README.md): a function called live and leaving through
`egress`, functions on a phone, a restore drill, confidential releases, migrations of collections, sign-in with a
company's identity provider and automatic user import against a real one. **Done when:** no cell says "not run".
