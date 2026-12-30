<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: Apache-2.0
-->

# Stage 2: security

This stage opens with gate **G1**, when no feature is missing any more, and ends with gate **G2**. The rules of security
hold in every task of stage 1 as well; here somebody else checks them, attacks them and closes what is open.

A finding goes to the owner of the code and to the maintainer directly, never into a public file. It is closed only by
whoever found it, after a test exists that fails without the correction.

## Independent review of the wallet

| ID | Task | Owner | After | Size | State | Rows |
|---|---|---|---|---|---|---|
| HRD-01 | Review: money | W-REVIEW | G1 | XL | open | review: LED MOV PRL STL WAL |
| HRD-02 | Review: people and access | W-REVIEW | G1 | XL | open | review: ACC CNS IDN ONB PTY STF |
| HRD-03 | Review: payments and protection | W-REVIEW | G1 | XL | open | review: CRD PMT RSK SUP TRF TRS |
| HRD-04 | Review: products | W-REVIEW | G1 | XL | open | review: AGT BUS INS LND MER MKT SAV |
| HRD-05 | Review: service, settings, connectors | W-REVIEW | G1 | XL | open | review: CFG CNX MIG MSG OPS RCH RPT |
| HRD-06 | Review: app, portals, use of the platform | W-REVIEW | G1 | L | open | review: PLT PRT UIX |
| HRD-07 | Review of the checking side: guard, watch, proofs | W-REVIEW-B | G1 | XL | open | GRD-040 GRD-044 VER-124 review: GRD PRF SAF |
| HRD-08 | Review of the rules for the whole, and the final matrix | W-REVIEW-B | HRD-01 HRD-02 HRD-03 HRD-04 HRD-05 HRD-06 HRD-07 HRD-17 | L | open | DLV-005 DLV-015 VER-154 review: ARC BRC DLV QLT RCV SCR VER |

## Attacks and proofs

| ID | Task | Owner | After | Size | State | Rows |
|---|---|---|---|---|---|---|
| HRD-10 | Money model, random runs, formal model of the guard, simulated cell | W-REVIEW-B | G1 | XL | open | GRD-054 VER-040–046 VER-054 VER-055 |
| HRD-11 | An intruder inside each part | W-REVIEW | G1 | XL | open | BRC-001 BRC-003–005 BRC-008 BRC-010 BRC-011 PRT-581 VER-096–098 |
| HRD-12 | Attack programs that use strong language models | W-REVIEW | HRD-11 | XL | open | BRC-006 BRC-007 SCR-115 VER-099 |
| HRD-13 | Keys: register, key service, exchange, destruction | W-GUARD | G1 D-15 | XL | open | SCR-022 SCR-031–033 SCR-035 SCR-037 SCR-038 SCR-172 WAL-094 |
| HRD-14 | Every fault of the catalogue | W-CORE | G1 | L | open | VER-070 VER-071 |
| HRD-15 | Fuzzing of every reader of outside data, both products | P-SEC | G1 D-12 | M | open | QA-004 VER-092 |
| HRD-16 | Scans of servers, portals and Studio | P-SEC | G1 | M | open | QA-008 SEC-109 VER-093 VER-094 |
| HRD-17 | The tests themselves: coverage, planted mistakes, unstable tests, pictures | W-CORE | G1 | L | open | QLT-050 VER-005 VER-032 VER-102 VER-131–133 VER-140 |

## Phones, platform, release line, people

| ID | Task | Owner | After | Size | State | Rows |
|---|---|---|---|---|---|---|
| HRD-20 | Security of the platform on real phones | P-SEC | G1 D-14 | L | open | DEV-050 SEC-001–004 SEC-006 SEC-007 SEC-027 SEC-041 SEC-042 SEC-053 SEC-054 SEC-070–072 SEC-074 SEC-091 SEC-093 SEC-190 |
| HRD-21 | Security of the wallet app on real phones | P-SEC | HRD-20 | M | open | VER-095 |
| HRD-22 | Audit of the platform across all phases, with the findings that are still open | P-SEC | G1 D-18 | XL | open | GOV-032 |
| HRD-23 | Threat models brought up to date; what the platform may see | P-SEC | G1 | M | open | PLT-064 PLT-065 PLT-071 SCR-123 SEC-000 |
| HRD-24 | Penetration test by an outside firm | MAINTAINER | G1 D-17 HRD-16 HRD-20 HRD-21 | L | open | SCR-150 SEC-191 |
| HRD-25 | Release line: two builders, signatures, merge rules, agents without power | P-OPS | G1 BAS-06 | XL | open | ARC-095 DLV-010 DLV-012 DLV-013 DLV-020–022 QLT-056 SCR-091 SCR-102 SCR-104 SCR-106 SCR-110–112 SCR-152 VER-150 VER-151 VER-153 |
| HRD-26 | Ready for an incident: signals kept, first hour, playbooks, address for reports | W-GUARD | G1 | L | open | SCR-122 SCR-130–132 SCR-151 |
| HRD-27 | Data protection of both products | P-SEC | HRD-23 | M | open | SEC-160 |
| HRD-28 | Close every finding | LEAD | ONE-03 HRD-08 HRD-10 HRD-11 HRD-12 HRD-13 HRD-14 HRD-15 HRD-22 HRD-24 HRD-25 HRD-26 HRD-27 | L | open | — |

## Details

### HRD-01 to HRD-08 — Independent review

**Now:** 2,208 rows of the wallet are built and have a test, but nearly all were looked at by their authors only. 1,692 carry
a high risk. **Do**, for each module: read the document, the code and the tests, not the author's reasons; go through the 33 points of
[testing.md §13.2](../../../wallet/docs/testing.md); for each row of high risk break the rule in the code once and see the named test
fail; run the checks yourself; write the record into `wallet/test/reviews/`. A row becomes `DONE` with its record.

| Task | Rows to review | of them high risk |
|---|---|---|
| HRD-01 money | 271 | 222 |
| HRD-02 people and access | 344 | 300 |
| HRD-03 payments and protection | 350 | 246 |
| HRD-04 products | 449 | 336 |
| HRD-05 service, settings, connectors | 398 | 293 |
| HRD-06 app, portals, platform | 125 | 76 |
| HRD-07 checking side | 111 | 107 |
| HRD-08 rules for the whole | 160 | 112 |

Rows that stage 1 adds come on top. `CNX-075` and the PIN rows of `IDN` belong to the checking side and are reviewed with HRD-07. To save tokens: one module for each run, the changed line and the failing test only, no long texts.
**Done when:** no row of the module is `WIP`, and each finding is closed by the reviewer.

### HRD-10 — Models

**Do:** a small model of the money written only from the documents, compared with the real engine in random runs with up to 32 actors; a formal model of the guard
with two instances and a dishonest engine; a day in a simulated cell. Beginnings lie in `work/model-1` and `wallet/models`.
**Done when:** the nightly run finds nothing, and a planted mistake in each model is found.

### HRD-11 — An intruder inside each part

**Do:** the suite `wallet/test/breach/`: each part is replaced by a program with the same rights and the attacker's will; attempts A-01 to
A-15; measure the money and the persons it reaches and the time until it is noticed. **Done when:** no measured value is above the one in the [breach analysis](../../../wallet/docs/breach-analysis.md).

### HRD-12 — Attack programs

**Do:** agents work on a copy without real data and without a way out, from every position: outside, inside, as customer, agent, merchant, each staff role.
A third of the time goes to what changed last. Each finding becomes a test first. **Done when:** the hours of `SCR-115` are worked on exactly the frozen build without an open finding.

### HRD-13 — Keys

**Do:** the register of every use of a key; a key service with hardware behind it; exchange without a break; limits for the use of each key;
the watch sees every use; keys destroyed when something leaves. **Done when:** no program of the pre-production cell holds a key in a file.

### HRD-14 — Faults

**Do:** each fault of `testing.md` §8: a part is gone, slow, lies, a disk is full, a clock is wrong, a network is silent. **Done when:** after each fault
the books balance and the service returns without a person.

### HRD-15 — Fuzzing

**Do:** ten minutes for each reader each night, one hour before a release: messages of banks, codes, files, bundles, sealed calls. **Done when:** two weeks of nights without a crash.

### HRD-16 — Scans

**Do:** the scan of Studio needs its first green run and a look at responses for credentials (`asvs-studio.md`); the same for both portals and the partner interface, signed in as each role.
**Done when:** `docs/security/asvs-*.md` has evidence in each line.

### HRD-17 — The tests themselves

**Do:** coverage of each crate (80 %, and 95 % for money and guard); planted mistakes of which 85 % must be found; the 20 error codes no test causes yet;
a register of unstable tests that is empty; a person looks at the first pictures of the pages. **Done when:** the numbers are printed by the nightly run.

### HRD-20 and HRD-21 — Real phones

**Do:** the [checklist for real devices](../../security/real-device-checklist.md) on a Pixel, an iPhone and a phone without Google Play; then the wallet app with the
tests of `testing.md` §10.4: storage after use, backup, foreign certificate, app drawn over the page, screenshot, remote control, changed app. **Done when:** `masvs.md` has a result for each control.

### HRD-22 — Audit across all phases

**Do:** AU-0 to AU-3 of the [parked audit](../audit-phase.md), after P12, P16 and P17 are complete: every row against code and tests; the authorisation matrix; tenants; keys. The findings that the
maintainer holds (D-18) come first. **Done when:** each row `WIP` of the platform is `DONE`, or waits for a named task of a later stage.

### HRD-23 — Threat models

**Do:** USSD, AI, mini apps, sealed calls and the PIN gateway in `threat-model.md`, each with the test that proves the defence; proof that the platform sees no content of the wallet;
the technique list of `SCR-123`. **Done when:** no threat stands without a control and a test.

### HRD-24 — Penetration test by an outside firm

**Scope:** public interfaces, both portals, Studio, the app, USSD, recovery by staff, and from inside each zone with the source code; plus an audit of the code of guard, gates, PIN service, engine,
sign-in and watch ([security.md §9](../../../wallet/docs/security.md)). **Order it early** (D-17). **Done when:** the second report says that every critical and high finding is closed.

### HRD-25 — Release line

**Do:** two builders under separate administration give the same digest; a release is refused while a condition is open; the merge rules; agents work without keys, without a way to `live`, and cannot change
their own checks. The jobs that build the images of Studio and of the render worker run for the first time. **Done when:** a release with one missing condition cannot be signed.

### HRD-26 — Ready for an incident

**Do:** each measure of the first hour within five minutes from the console; every playbook exercised once; signals kept for at least 12 months outside the cell; `security.txt` on every public address.
**Done when:** one exercise with people was held and its times are written down.

### HRD-27 — Data protection

**Do:** the list of all personal data of both products, why, how long, and where; export and deletion tried with one test person through every store. **Done when:** a search for this person finds nothing except what the law keeps.

### HRD-28 — Close every finding

The lead holds the list, gives each finding to its owner and lets the finder close it. **Done when:** no critical or high finding is open, and each other one has a date or a written decision of the maintainer.
