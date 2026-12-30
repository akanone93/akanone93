<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: Apache-2.0
-->

# Stage 4: tests by a person, by machine and by an agent

Three testers look at the same system from three sides:

| Who | From where | Finds |
|---|---|---|
| **The tester**, a person | The app on a phone, both portals, Studio, USSD | What is wrong, missing, slow, ugly or not understood |
| **The suites**, programs | Every call of both products from outside, as a phone, a browser or a partner would make it | Every refusal, limit, repeat and race, each night, always the same |
| **The exploring agent**, an AI | The same calls, but free: it invents the next attempt from the last answer | What nobody thought of. Each find becomes a fixed test |

An agent alone would not do: it does not repeat itself exactly, so it cannot prove that something still works. That
is why the suites carry the proof and the agent searches.

## Preparation, part of stage 1 (gate G1)

| ID | Task | Owner | After | Size | State | Rows |
|---|---|---|---|---|---|---|
| CAS-01 | Handbook for the tester and the form of a case | LEAD | — | S | done | — |
| CAS-02 | Cases: customer, in the app and over USSD | TEST-AI | CAS-01 BAS-03 | XL | open | — |
| CAS-03 | Cases: agent and merchant | TEST-AI | CAS-02 | L | open | — |
| CAS-04 | Cases: company, in the app and the business portal | TEST-AI | CAS-02 | L | open | — |
| CAS-05 | Cases: staff in the operations portal | TEST-AI | CAS-02 | XL | open | — |
| CAS-06 | Cases: administrator and safety console | TEST-AI | CAS-05 | M | open | — |
| CAS-07 | Cases: Studio, AI, USSD and the runtime (layer 3 of the manual checks) | TEST-AI | CAS-02 FPL-24 FPL-36 | XL | open | — |
| CAS-08 | The test client: a phone without a screen | TEST-AI | BAS-03 | L | open | — |
| CAS-09 | Suite: every call of the wallet | TEST-AI | CAS-08 RUN-01 | XL | open | — |
| CAS-10 | Suite: every call of the platform | TEST-AI | CAS-08 | L | open | — |
| CAS-11 | The exploring agent: tools, borders, tasks | TEST-AI | CAS-09 | M | open | — |

## First round, part of stage 2 (gate G2)

| ID | Task | Owner | After | Size | State | Rows |
|---|---|---|---|---|---|---|
| ONE-01 | First round by the tester: does it work, is it understood | TESTER | G1 | L | open | — |
| ONE-02 | First round of the suites and the exploring agent | TEST-AI | G1 | L | open | — |
| ONE-03 | Correct what the first round found | LEAD | ONE-01 ONE-02 | L | open | — |

## Final round, stage 4 (gate G4)

| ID | Task | Owner | After | Size | State | Rows |
|---|---|---|---|---|---|---|
| TST-01 | Final round by the tester, with the manuals in hand | TESTER | G3 | XL | open | — |
| TST-02 | Final round of the suites, seven nights in a row, and of the agent | TEST-AI | G3 | L | open | — |
| TST-03 | People with disabilities, and screen readers | TESTER | G3 | M | open | RCH-031 RCH-038 STU-011 VER-101 |
| TST-04 | List of phones, systems and browsers | TESTER | G3 D-14 | M | open | DEV-001 QA-006 QLT-060–062 RT-002 VER-103 |
| TST-05 | Report of the acceptance | LEAD | TST-01 TST-02 TST-03 TST-04 | S | open | — |

## Details

### CAS-01 — Handbook and form

**Done:** [test-cases.md](test-cases.md). What the tester does not understand in the first round is changed in ONE-01.

### CAS-02 to CAS-06 — Cases for the screens of the wallet

**Source:** the 83 journeys in [testing.md §7](../../../wallet/docs/testing.md), the page cards in `wallet/docs/ui/pages`, the 17 plugins in `wallet/plugins`, the rules of each module.
Never the code: a case says what the document promises. Staff of the institution work only in the portals; the app has pages for customers, agents, merchants and the employees of a company. **Three layers:** first each journey as one case; then each page once with its states (filled, empty, wrong
input, no connection, not allowed); then variants (language, large text, small phone). Places: `wallet/test/cases/<suite>.md`.

| Suite | Pages | Journeys |
|---|---|---|
| Customer, app and USSD (CAS-02) | 133 in 14 plugins | 57 |
| Agent and merchant (CAS-03) | 19 in the app, shop pages of the portal | 13 |
| Company (CAS-04) | 6 in the app, 78 in the portal | 3 |
| Staff (CAS-05) | 132 | 9, and the staff side of 23 others |
| Administrator and console (CAS-06) | 12 | J-77, and the console side of J-58, J-61, J-76, J-78 and J-82 |

**Done when:** each journey, each page and each action with an approval has a case, and a second reader could follow ten cases drawn by lot.

### CAS-07 — Cases for the platform

**Now:** 80 checks of layer 1 and 267 of layer 2 exist; none has a recorded result. **Do:** write layer 3 as its
[README](../../manual-checks/layer-3-confidence/README.md) outlines, with AI, USSD and mini apps; mark the 100 checks that matter most.
**Done when:** each screen of Studio and each command of the CLI has a check.

### CAS-08 — The test client

**What:** a program that behaves like a phone: keys of its own, registration in the environment `test`, sign-in, sealed calls, confirmation with exactly the content shown, repeat and time-out on
purpose. A second face of it is a browser with a staff key, a third a partner with its certificate. **Do:** build it on the platform's test tools and on `gateway-sim`; it is refused by any cell that is not `test`.
Commands such as `as amina send 500 to kofi` make cases short. **Done when:** registration, sign-in and one payment run with it through the front door, without a shortcut into a module.

### CAS-09 and CAS-10 — Every call

**Now:** 1,053 calls of the wallet and 492 of the platform. Modules test them inside; nobody tests them from outside as a whole. **Do:** the suite is made from the registers
(`wallet/registers`, `backend` permissions, the interface files), so a new call without a test fails the build. For each call:

| Check | Expected |
|---|---|
| Right person, right content | The answer of the document |
| Nobody signed in; session ended; key of another phone | Refused as not signed in |
| Object of somebody else, or one that does not exist | The same answer for both, in the same time |
| Right missing; feature off; service level too low | Refused, no effect |
| Approval missing, made for other content, by another person, used twice | Refused, no effect |
| Same key and same content again; same key and other content | The same answer once more; refused |
| Two at the same moment | One effect |
| Each limit: one below, equal, one above | Allowed, allowed, refused |
| Field missing, unknown, too long, wrong kind, script from another language | Refused with the name of the field |
| Connection cut before and after the answer | Nothing, or exactly one effect; the books balance |

**Done when:** each call has every check that applies, a table shows it, and a run ends in under an hour.

### CAS-11 — The exploring agent

**Tools:** only the test client, the mailbox of the test persons, the clock of the test cell, and the question "do the books balance?". No source code in the first pass, so that
it thinks like a stranger; with source in the second. **Borders:** the test network only, no real data, no internet, a budget for each run, everything recorded with its seed. **Tasks:** one goal for
each run, for example "get more money out than you put in", "use a right that was taken away a minute ago", "confuse the end of the month", "be two people at once". **A find** counts when a script repeats it. The script joins the suite before the
correction. **Done when:** ten planted mistakes were given to it and at least eight were found.

### ONE-01 — First round by the tester

**Order:** the journeys of priority 1, then those of priority 2, then the pages, and the 100 marked checks of the platform. The first two days measure how many cases a day are realistic. **Done when:** all cases of
priority 1 and 2 were tried once, also those that failed.

### ONE-02 — First round on the interfaces

All suites on the test server, then 20 tasks of the exploring agent. **Done when:** every failure is a fault with an owner, or a corrected expectation with the place in the document.

### ONE-03 — Correct what was found

The lead gives each fault to the owner of the code and follows it up. The owner writes a test that fails, then the correction; then the tester repeats the case. Faults of class A and B close before G2; C before G4; D gets a decision.

### TST-01 and TST-02 — Final round

The frozen release and the final manuals. The tester takes every case of priority 1 and 2, a third of priority 3 drawn by lot, and the checks of layer 1 to 3 of the platform. The suites run seven nights in a row.
**Done when:** no fault of class A or B, and at most ten of class C, each with a date.

### TST-03 — People with disabilities

The journeys marked ◆ with TalkBack, VoiceOver and the screen readers of the portals; at least five people who are blind, see badly, move with difficulty or read little; Studio by keyboard and screen reader. **Done when:** each obstacle is
removed or has a decision.

### TST-04 — Phones, systems, browsers

The list of `testing.md` §11.3 for the wallet; Android 7 and iOS 15 upwards for the runtime; the two latest versions of four browsers for portals and Studio. A device farm is a decision of cost.

### TST-05 — Report

One page: what was tested, on which release, the numbers, what is still open, and the recommendation.
