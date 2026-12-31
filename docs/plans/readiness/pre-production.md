<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: Apache-2.0
-->

# Stage 5: pre-production

Pre-production is the complete system on real machines, in the place and the form of `live`, with invented people and with
the test systems of banks and networks. Much of it can be prepared early, because it changes no feature; the runs that
count happen on the final release. This stage ends with gate **G5**.

| ID | Task | Owner | After | Size | State | Rows |
|---|---|---|---|---|---|---|
| PRE-01 | Choose the place: provider, two sites, separate accounts, key hardware | MAINTAINER | early D-13 D-15 D-16 | M | open | — |
| PRE-02 | Images and machines that run one program and nothing else | P-OPS | early G1 | XL | open | ARC-082 ARC-083 ARC-085 SCR-043 SCR-044 SCR-046 SCR-092 |
| PRE-03 | The installation of the wallet as code | P-OPS | early PRE-01 PRE-02 | XL | open | ARC-010 ARC-014–017 ARC-086 ARC-094 GRD-041 SAF-060 SCR-047 SCR-048 |
| PRE-04 | The platform on more than one machine, with backups | P-OPS | early G1 PRE-01 | L | open | DEP-001 DEP-004 DEP-010 NFR-040 |
| PRE-05 | Speed and load of the servers | P-OPS | early PRE-03 PRE-04 | XL | open | ARC-072 GRD-050 INS-071 LED-087 MIG-050 MOV-082 MSG-013 NFR-025 NFR-050–053 QLT-001–005 QLT-010 QLT-012–017 VER-080–082 |
| PRE-06 | Speed on phones and in browsers | P-RUNTIME | early G1 D-14 | L | open | ACT-008 ANL-002 DB-007 FN-056 NFR-001–004 NFR-008 NFR-010–013 NFR-041 PXL-004 QA-007 QLT-006–009 QLT-011 RCH-046 RT-004 SYN-010 |
| PRE-07 | Failure and recovery, measured | P-OPS | G4 PRE-03 PRE-04 | XL | open | QLT-019–022 QLT-030–034 RCV-001 RCV-002 RCV-012 RCV-014 RCV-015 RCV-017–019 SCR-170 SCR-171 |
| PRE-08 | Key ceremony, rehearsed with the real custodians | W-GUARD | G4 PRE-03 | M | open | — |
| PRE-09 | Eyes on the system: figures, alarms, people on duty | P-OPS | early PRE-03 PRE-04 | M | open | — |
| PRE-10 | First country and first partners | W-CORE | early D-16 G1 | XL | open | — |
| PRE-11 | USSD with a real operator, in its test network | P-USSD | early D-16 G1 | M | open | — |
| PRE-12 | Law: licences, contributors, privacy, terms | MAINTAINER | early D-20 | L | open | GOV-034 |
| PRE-13 | The app in the stores, for testers | W-APP | early D-14 G1 | M | open | — |
| PRE-14 | The first release: version, notes, signatures, packages | P-OPS | G4 PRE-12 | M | open | CI-008 RT-001 WGT-005 |
| PRE-15 | Rehearsal of the start, with every measurement again | P-OPS | PRE-05 PRE-06 PRE-07 PRE-08 PRE-09 PRE-10 PRE-11 PRE-13 PRE-14 PRE-18 PRE-19 PRE-20 | L | open | BRC-009 VER-152 VER-160–162 |
| PRE-16 | People: help line, training, contact list | MAINTAINER | G4 | M | open | — |
| PRE-17 | Decision | MAINTAINER | PRE-12 PRE-15 PRE-16 | S | open | — |
| PRE-20 | Penetration test by an outside firm, and correction of what it finds | MAINTAINER | G4 D-17 HRD-16 HRD-20 HRD-21 | L | open | SCR-150 SEC-191 |
| PRE-18 | Native speakers read the texts on the screens and in the manuals | MAINTAINER | G4 D-22 | M | open | — |
| PRE-19 | All other phones and browsers: iPhone, without Google Play, small and old | TESTER | early G2 D-14 | M | open | DEV-001 QA-006 QLT-060–062 RT-002 VER-103 |

## Details

### PRE-01 — Choose the place

**To decide:** one provider or an own data centre; two sites and a third place for the copies; accounts for `test` and `live` that do not know each other; guard and watch in accounts of their own; hardware for keys;
what the law of the first country says about the place of data. **Done when:** a drawing with names and prices is approved.

### PRE-02 — Images and machines

**Do:** each image holds one program and its data, no shell and no package manager; a machine proves its start before a program gets an identity; programs and machines are replaced after a fixed time; nobody can
sign in to a machine. **Done when:** an image with one more file is refused.

### PRE-03 — Installation as code

**Do:** `wallet/deploy` with everything a cell needs, one cell for each environment, one administration for each zone, a small variant for 100,000 customers on three machines. **Done when:** a second cell is built from nothing without typing on a
machine, and a stop of one cell is not felt in the other.

### PRE-04 — The platform on more than one machine

**Do:** two of each program, a database that fails over, storage that is copied, backups to any second and a restore that was tried; all images signed. The chart and three cloud templates exist
(`deploy/`). **Done when:** a rolling change of version is not noticed by a phone that is syncing.

### PRE-05 — Load of the servers

**Do:** the profiles L-01 to L-17 of `testing.md` §9 with 2 million customers and 300 million movements; 1,000 payments a second for an hour; 24 hours without growth of memory; the platform's
load test on its reference deployment. The first run comes early, so that there is time to repair; the run that counts is repeated in PRE-15. **Done when:** each number of
`quality.md` §2 and spec §30 is measured, printed and met.

### PRE-06 — Speed on phones

**Do:** start, first page, jank, memory, battery and data on the reference phones of spec §30.1 and on the small phone of `quality.md` §1; pages of the portals. **Done when:** each row has a number from a real device, not from an emulator.

### PRE-07 — Failure and recovery

**Do:** the drills of [recovery.md §9](../../../wallet/docs/recovery.md): end a machine, a zone, a whole place; rebuild a cell with replay; the clean room from the distant copy; lose nothing that was confirmed. The same for the
platform. **Targets:** another zone within 60 seconds, another place within 2 hours. **Done when:** the drill runs by itself each month and writes its times.

### PRE-08 — Key ceremony

The people who will hold the parts do it once with test keys, by the written instruction, with a record. **Done when:** two of three can open the distant copy, and one alone cannot.

### PRE-09 — Eyes on the system

**Do:** figures for service, money and safety on one page each; an alarm for each runbook and a runbook for each alarm; a rota; a test alarm that wakes somebody. **Done when:** a planted fault is noticed by the person on duty, not by the tester.

### PRE-10 — First country and partners

**Do:** the pack of the country with fees, limits, holidays, retention and reports, confirmed by the contact for compliance; connections to the test systems of one bank, one network, one card processor, one SMS provider; their conformance tests; limits on their
side as well (`BRC-009`). **Done when:** a payment reaches the bank's test system and comes back in its statement.

### PRE-11 — USSD with a real operator

By [ussd-operators.md](../../guides/ussd-operators.md): interface, test numbers, certificates; the two checks of a live network of P17. **Done when:** a simple phone checks a balance and sends money.

### PRE-12 — Law

**List:** the six licence reviews of [P11](../p11-handoff/open.md); the draft of `ee/LICENSE`; ADR-0022 and the contributor agreement with its automation; the licence of the wallet; privacy notice and terms of the app; the
assessment of data protection; the declaration of accessibility; names and marks. **Done when:** each point has the lawyer's answer.

### PRE-13 — Stores

**Google:** account of an organisation, [declaration of financial features](https://support.google.com/googleplay/android-developer/answer/13849271) (needed for closed tests too), its [rules for loans](https://support.google.com/googleplay/android-developer/answer/9876821), data safety form, internal and closed track. **Apple:** the legal entity itself submits a banking app; a test account and a running server for the reviewers;
privacy labels. **Done when:** a build for testers comes from both stores.

### PRE-14 — The release

**Do:** the first release, 0.0.1, as the documents say: only after the licence reviews of PRE-12 (ADR-0013, ADR-0014). From then on interfaces and formats only grow. The newest stable Flutter; packages published; both products signed by two builders; an update over the version before and back within five minutes. Version 1.0 is given after PRE-17. **Done when:** an outsider checks digests and signatures with the
written instruction.

### PRE-15 — Rehearsal

Beside the own checklist, the one of [Google's site reliability engineers](https://sre.google/sre-book/launch-checklist/) is read once for what is missing.

**Do:** one week as if live: ceremony, installation, the 50 points of the [launch checklist](../../../wallet/docs/modules/migration.md) each with its proof, staff on duty, invented customers, a day closing each evening, one planned failure, one false alarm, one
attack, the monthly drill, a change of version. All measurements of PRE-05 to PRE-07 again on this release. **Done when:** five day closings in a row without a difference, and no point of the list is empty.

### PRE-16 — People

Help line trained with the manual and tested; branch, agents and duty rota; contact list for an incident with deputies; films and texts. **Done when:** a trainee solves ten drawn cases.

### PRE-17 — Decision

The lead puts four pages on the table: the acceptance, the security, the rehearsal, the open points with their risk. The maintainer decides: start with a small group, wait, or change.

### PRE-20 — Penetration test by an outside firm

Moved here from stage 2 by the maintainer on 2026-12-31. **Scope:** public interfaces, both portals, Studio, the app, USSD, recovery by staff, and from inside each zone with the
source code; plus an audit of the code of guard, gates, PIN service, engine, sign-in and watch ([security.md §9](../../../wallet/docs/security.md)). What it finds is corrected here, and
manuals and tests that change with it are repeated. **Done when:** the second report says that every critical and high finding is closed.

### PRE-18 — Native speakers

German, Arabic and Amharic: every text about money, security and law, in the app, the portals, Studio and the manuals. Until then those texts count as drafts. **Done when:** each language has the name of its reader and no open remark.

### PRE-19 — Phones, systems, browsers

The list of `testing.md` §11.3 for the wallet; Android 7 and iOS 15 upwards for the runtime; the two latest versions of four browsers for portals and Studio; the
security checks of HRD-20 and HRD-21 that need another phone. A device farm is a decision of cost. **Done when:** each line of the list has a result.
