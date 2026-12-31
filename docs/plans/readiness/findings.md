<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: Apache-2.0
-->

# Where every open finding goes

Besides the open requirements there are lists of findings, made while building, testing and auditing. Nothing of them is
dropped: each belongs to a task. Who takes a task reads its findings first, takes out what was closed meanwhile (with the
commit that closed it) and closes the rest with the task.

## The wallet's list

[open-findings.md](../../../wallet/notes/open-findings.md). `make readiness` fails when one of its sections has no line here, or
when a line names a section that is gone.

| Section of the open findings | Tasks |
|---|---|
| Open findings, kept for the reviews | FWA-04 FWA-05 FWA-07 FWA-09 FWA-10 FWA-11 FWA-13 FWA-16 FWA-17 HRD-01 HRD-02 HRD-03 HRD-07 |
| PIN service: an old reading of the enrolment | FWA-04 |
| Permissions that only widen an answer | FWA-10 |
| Guard: size | FWA-07 |
| Content of events that the check refuses | FWA-11 |
| Watch after part 3 | FWA-09 |
| Reporting after part 3 | FWA-15 |
| Migration after part 3 | FWA-21 |
| Recovery after part 1 | FWA-21 PRE-07 |
| Entrance `api` after part 1 | FWA-12 HRD-07 |
| Crash tests after part 1 | HRD-14 |
| Frame of the programs after part 2 | FWA-10 PRE-03 |
| Areas money and people after their first tasks | HRD-14 |
| Frame of the programs after part 3 | FWA-05 FWA-10 |
| Marketplace after part 2, lending after part 1 | FWA-10 |
| Support, security centre, onboarding, savings after joining | FWA-16 |
| Lending after part 2 | FWA-16 |
| Frame of the programs after part 5 | FWA-05 FWA-10 |
| Savings, part 2 | FWA-10 |
| Support and security centre, second part | FWA-08 FWA-14 |
| Rest of sign-in | FWA-03 |
| Signed lists and token keys | FWA-05 |
| Lending, third part | FWA-10 |
| Agents, second part | FWA-10 |
| Lending, fourth part | FWA-16 HRD-14 |
| Sign-in, limits and questions of a browser | FWA-12 |
| Rest of business banking, marketplace and insights | FWA-10 |
| Savings groups | FWA-16 HRD-04 |
| Agents, third part | FWA-16 |
| Sign-in, stop tests | HRD-14 |
| Watch, last part | FWA-09 |
| Savings, last part | FWA-16 |
| Lending, last part | HRD-14 PRE-05 |
| Staff actions and prices | FWA-10 FWA-13 |
| Portal kit | FWA-24 |
| Wallets of a bank | FWA-17 |
| Rules of the workspace | BAS-05 |
| Price trials and rechecks | FWA-13 |
| Programs | FWA-10 |
| Operations portal | FWA-24 |
| USSD through the platform | FWA-25 |
| Prices, provider and roles | FWA-13 FWA-19 |
| App of the customer | FWA-22 |
| Business portal | FWA-24 |
| App pages of the services | FWA-22 |
| Interface of prices | FWA-13 |
| Stop orders and sign-in of staff | FWA-05 FWA-08 |
| Programs of the PIN service and the guard | FWA-04 FWA-07 HRD-13 |
| Program of the people | FWA-10 |
| Signed settings over the wire | FWA-13 |
| Last rows of the finished modules | FWA-16 |
| Sign-in of customers through the programs | FWA-03 |
| Program of the engine | FWA-06 FWA-10 |
| Registration of a phone | FWA-03 |
| Staff rights and approvals in every program | FWA-05 |
| Rules for the tests | HRD-17 |
| Code after W-0026 | FWA-03 FWA-04 FWA-08 |
| Tasks M2 to M4 after joining | HRD-01 HRD-11 |

Other notes of the wallet: "Not built" in [m5-handoff.md](../../../wallet/notes/m5-handoff.md) names the task in its text or by its row; the attacks in
[parked.md](../../../wallet/notes/parked.md) go to HRD-11; "Missing" in [audit-1.md](../../../wallet/notes/audit-1.md) says for each open row what its test
does not show yet. The eight reviews of the first steps in `wallet/test/reviews/` asked for changes; HRD-07 and HRD-08 look at those corrections first.

## The platform's lists

| List | Tasks |
|---|---|
| [End-to-end audit](../e2e-audit/README.md): decisions, open findings, cells never walked | FPL-41 FPL-42 FPL-43 FPL-47 |
| [Systematic audit](../systematic-audit/README.md): second look at four categories | FPL-42 |
| [P11, open items](../p11-handoff/open.md): usage, wizard, laptop, languages, screen reader | FPL-42 FPL-43 FPL-44 TST-03 |
| The same: image jobs that never ran, limits of the render worker | HRD-25 FPL-45 |
| The same: six legal reviews; [work log](../../WORKLOG.md), open decisions: ADR-0022, contributor agreement, `ee/LICENSE` | PRE-12 |
| Work log, open decisions: runs on real devices from P6 to P8 | HRD-20 PRE-06 PRE-19 |
| [P9 hand-off](../p9-handoff/README.md) §10: follow-ups; each is checked, then built or closed | FPL-45 |
| [P17](../pre-12-full-ussd.md) and [P12](../p12.md): what each session noted in its own plan | FPL-22 FPL-23 FPL-24 FPL-31 FPL-36 |
| [Manual checks](../../manual-checks/README.md) without a result | CAS-07 ONE-01 TST-01 |
| [Parked audit](../audit-phase.md) with its notes | HRD-22 |
