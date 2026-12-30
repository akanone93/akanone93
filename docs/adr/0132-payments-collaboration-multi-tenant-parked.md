<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: Apache-2.0
-->

# 0132. Phases P13, P14 and P15 are parked, to be reviewed

- **Status:** Accepted (maintainer decision, 2026-12-23)
- **Date:** 2026-12-23
- **Requirements:** `PAY-001` to `PAY-008`, `COL-001` to `COL-006`, `SAAS-001` to `SAAS-009`, `FN-040`, `RT-060`, `HST-020`

## Context and problem

The delivery plan led from P12 (AI generation) through P13 (Payments), P14 (Collaboration) and P15 (Multi-tenant operation) to P16 (Super-app and partner mini-apps). The maintainer has outgrown the three middle phases: as things stand they will not be part of the product, and this may change later. The specification still counted them as phases, bound their `MUST` requirements to the plan and placed P16 after them.

How is that recorded so that the plan is true, nothing is lost, and the decision can be reversed?

## Decision drivers

- The plan names only what will be built.
- Requirement identifiers are immutable, and phase and requirement numbers are never reused (spec §4.1).
- The decision may be reversed, so the planned content must survive unchanged.
- P16 must stay buildable without the parked phases.
- Phase P17 (USSD) is prepared in another session and must not be disturbed.

## Considered options

1. Withdraw the requirements of the three phases.
2. Park the phases: keep the requirements, take them out of the plan and the counts.
3. Add a new requirement status, such as `PARKED`.

## Decision

Chosen option: **2, park the phases.**

- P13, P14 and P15 are listed as "to be reviewed" in spec §5.5, apart from the phase table, the diagram, the milestones and the phase totals.
- Their requirements keep identifier, phase tag, text and `Status`, and bind nothing until the phase is reinstated. The same holds for the part of any other requirement, table or appendix that names a parked phase or requirement (spec §4.3), such as `plux_payments` in `RT-060` and the public gallery in `STU-081`.
- **`SAAS-001` moves from P15 to P16.** Isolation between organisations, with keys per organisation, is what a super-app with partner organisations rests on. Row-level security, its first part, exists (`SRV-022`).
- **P16 follows P12.** This replaces the placement "after P15" in [ADR-0072](0072-p9-scope-p16-mini-apps.md); the rest of ADR-0072 stands. With P17, which runs between P11 and P12, the order is P11, P17, P12, P16.
- Reinstating a phase starts with a review of its scope and needs a new ADR.

## Consequences

- **Positive:** the plan shows what is left to build; Plux 1.0 (end of P12) is unaffected; P16 no longer waits for three phases.
- **Negative:** P16 grows by `SAAS-001`. Editing stays with exclusive locks (`SRV-040`). There is no payment action, no self-service sign-up and no public gallery.
- **Unchanged:** no code, schema or generated file. `startPayment` keeps its reserved ID and its phase tag P13, and the server still refuses a `payments` configuration section.
- **Follow-up:** the P16 plan covers `SAAS-001`. Request CR-0006 (no payments in the core) concerns P13 and is answered separately.

## Options in detail

### Option 1: withdraw

The clearest signal, but `WITHDRAWN` means "no longer applicable", and the maintainer may take the phases up again. It would also replace the text of 21 requirements with a rationale.

### Option 2: park

Reversible, keeps every text, and needs no change to the tools. The traceability report still lists the three phases, because it groups by phase tag.

### Option 3: a new status

Visible in each row, but it changes what `reqtrace` accepts, which is a CI gate, and the rule belongs to the phase and not to single requirements.
