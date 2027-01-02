<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: Apache-2.0
-->

# The way to pre-production

One plan for both products in this repository: the plugin platform (Plux) and the wallet system. It holds every
task that is left, who does it, what it waits for and when it counts as done. The lead coordinates and builds nothing;
every other session works from this plan.

| File | Content |
|---|---|
| This file | Goal, order, roles, rules, decisions of the maintainer |
| [base.md](base.md) | Stage 0: one common, green base |
| [features-platform.md](features-platform.md) | Stage 1: what the platform still needs, with AI and USSD |
| [features-wallet.md](features-wallet.md) | Stage 1: what the wallet still needs, and the one running test system |
| [security.md](security.md) | Stage 2: reviews, attacks, keys, devices, release line |
| [documentation.md](documentation.md) | Stage 3: manuals and the presentable set of documents |
| [testing.md](testing.md) | Stage 4: tests by a person on the screens, tests by machine and agent on the interfaces |
| [test-cases.md](test-cases.md) | The form of a test case, with samples, and the handbook of the tester |
| [pre-production.md](pre-production.md) | Stage 5: hosting, load, recovery, stores, launch |
| [findings.md](findings.md) | Which task closes which open finding |
| [sessions.md](sessions.md) | For each session: its tasks in order, its borders, and the text to start it |

## 1. Goal

A release of both products that runs on a pre-production installation, is safe, is explained to everybody who uses
it, and was tested by people and by machines. After that an institution can decide about going live.

**In:** AI generation (P12), Full USSD (P17), mini apps (P16), everything still open from P0 to P11, and the whole
wallet system: app, portals, engine, guard, watch, connectors.

**Out:**

| Parked rows | Why |
|---|---|
| PAY-001–008 | Payments inside the platform (P13), parked by [ADR-0132](../../adr/0132-payments-collaboration-multi-tenant-parked.md). The wallet system moves the money |
| COL-001–006 | Collaboration (P14), same decision |
| FN-040 SAAS-002 SAAS-003 SAAS-005–008 | Many organisations on one hosted installation (P15), same decision |
| AI-060 | The MCP server for outside agents, parked in the P12 plan |

## 2. Where we stand

Counted on 2026-12-31. `make readiness` counts again at any time. The state of a single requirement stands only in
the two specifications, never here.

| Requirements | Platform | Wallet |
|---|---|---|
| All | 784 | 2,574 |
| Proven and closed (`DONE`) | 646 | 3 |
| Built, but proof or independent review is missing (`WIP`) | 99 | 2,208 |
| Not built, or not proven as a whole (`SPEC`) | 33 | 342 |
| Withdrawn | 6 | 21 |

What the numbers do not show:

- **The wallet is built in parts, not yet as one system.** Its modules work and are tested one by one. The app does
  not exist, `watch` refuses to start, no program sends money out of a cell, and 195 calls between programs are
  refused because the other side is missing.
- **The platform lacks five functions that every payment in the app waits for:** the confirmation sheet, sealed
  calls, the secret input for the PIN, proven keys, and a form for money. This is the critical path.
- **USSD:** 100 of 106 rows are closed. Two wait for D-24, four for the reference machine. The gateway that keeps the wallet's PIN away from
  the USSD server (CR-0007) is not begun, and no real operator was connected.
- **AI:** A0 to A5 are done with a stand-in for the model. No real model has answered yet. The session has stood still since 2026-12-24, and its
  last work exists only there.
- **Almost nothing in the wallet was checked by somebody else.** Eight early steps had an independent review; all others
  were put off until the functions exist (maintainer, 2026-12-24). The review of 2,208 rows is the largest single piece
  of work in this plan.

## 3. Order: one gate after the other

```mermaid
flowchart LR
  S0[Stage 0<br/>one green base] --> G0{G0}
  G0 --> S1[Stage 1<br/>all features] --> G1{G1<br/>feature freeze}
  G1 --> S2[Stage 2<br/>security] --> G2{G2}
  G2 --> S3[Stage 3<br/>documents] --> G3{G3}
  G3 --> S4[Stage 4<br/>final test round] --> G4{G4}
  G4 --> S5[Stage 5<br/>rehearsal] --> G5{G5<br/>ready to decide}
  G1 -.-> R1[first test round] -.-> S2
```

| Gate | It opens when all of this holds |
|---|---|
| **G0** Common base | All finished work is on `plux3_cld`; every check of both products is green on one commit; no session holds work that is not pushed; the decisions D-01 to D-07 and D-21 are answered |
| **G1** Features complete | Every task of stage 0 and 1 is done, the test cases are written. No call between programs is refused because its other side is missing. One command starts the whole system. The 83 journeys pass by machine. From here on only faults are corrected, and the forms of bundles, documents and interfaces only grow; a new feature needs a decision of the maintainer |
| **G2** Security closed | The first test round is corrected. Every row was reviewed by somebody who did not write it. No critical or high finding is open |
| **G3** Documents complete | Every manual was followed from start to end by a person who did not write it, on the frozen release |
| **G4** Accepted | The final round passed: all cases of priority 1 and 2 by the tester, and the suite for the interfaces on seven nights in a row |
| **G5** Ready | The outside penetration test is passed. Load, failover and recovery met their targets, the rehearsal passed, and the launch checklist has a proof for each point. The maintainer decides |

**Starting early.** A task marked `early` may begin before its gate, because it changes no code under test: planning
the manuals, ordering servers and accounts, building the installation. Test cases and the test client are part of
stage 1, so that the first test round can run right after G1, beside the reviews. Everything else waits. `make
readiness` refuses a plan that breaks this order.

## 4. Who does what

A role is one session, or one person. One session may hold two roles, except where the last column forbids it.

| Role | Holds | Works on | Must never |
|---|---|---|---|
| `LEAD` | The session that wrote this plan | Coordination only: this plan, the order, questions to the maintainer, gates, reports | Build, test or review the products |
| `W-ENGINE` | A wallet session | Sign-in, approvals, money that leaves, emergency stop, the whole cell with one command | Write or review guard, PIN service, gates, watch |
| `W-CORE` | A new wallet session, the next one to start | The sheet of questions, modules, services, connectors, settings, procedures | The same |
| `W-GUARD` | A wallet session that never worked on engine or modules | Guard, PIN service, gates, watch, console, keys | Write or review engine, modules, connectors |
| `W-APP` | A wallet session for Flutter and TypeScript | The wallet app, its pages on real phones, both portals | Guard side |
| `W-REVIEW` | A session that wrote nothing in the wallet | Reviews of the engine side, attack suites | Write product code |
| `W-REVIEW-B` | A second session that wrote nothing in the wallet | Reviews of guard, watch and proofs; money model, formal model | Write product code; review the engine side |
| `P-RUNTIME` | A new session on the maintainer's computer, where the phone is; it follows the Apply Register session | Runtime and server functions the wallet needs, mini apps | — |
| `P-USSD` | The present USSD session | P17 to its end, the confirmation sheet, the PIN gateway | — |
| `P-AI` | The present AI session | P12 to its end | — |
| `P-STUDIO` | A platform session | Studio and server, open findings of the audits | — |
| `P-OPS` | A platform session | CI, images, servers, load, recovery | Weaken a check to make it pass |
| `P-SEC` | A session that wrote little of the platform | Platform audit, devices, scans, threat models | Close findings against its own code |
| `DOCS` | A writing session | Manuals, documents site | — |
| `TEST-AI` | An AI agent for tests | Cases for the tester, test client, suites, exploring runs | Correct product code; soften an expectation |
| `TESTER` | A person | Test rounds on the screens | — |
| `MAINTAINER` | You | Decisions, accounts, contracts, merges into `main` | — |

The strict lines between the wallet roles come from [testing.md §13.1](../../../wallet/docs/testing.md): the parts
that check each other have different authors, so that one mistake does not stand on both sides.

**What decides the pace.** The longest chain of stage 1 is D-05, FPL-01, FPL-03, FPL-04, FWA-03, FWA-05, FWA-08, RUN-01,
RUN-02, RUN-03: the phone's functions in the platform, sign-in, approvals, emergency stop, the whole cell, test persons,
journeys. Whatever is done beside it does not make the plan shorter. The chain begins with a decision of the maintainer.

**With more accounts.** `W-CORE`, `TEST-AI` and `W-ENGINE` carry the most in stage 1, the reviews in stage 2. A second session for
each of these roles helps more than a new role.

**Who starts next.** `W-CORE` and `P-RUNTIME`, then in this order `W-ENGINE`, `W-GUARD`, `TEST-AI`, `P-OPS`, `P-STUDIO`: each of them has a task
that waits for nobody.

**With fewer accounts.** In stage 1 six sessions beside the lead are enough: `W-ENGINE`, `W-CORE`, `W-GUARD`, `P-RUNTIME`,
`P-USSD` and `P-AI`. `W-APP` follows when `P-RUNTIME` delivers its first function; `P-STUDIO` and `P-OPS` can share a session.
The former leading session of the wallet had both sides written by its helpers. It fits `W-ENGINE`, `W-CORE` or `W-APP`, not
`W-GUARD` and not a review. `W-GUARD` and the reviews need sessions that are new to the wallet.

## 5. How the plan is used

1. **The register is the tables** in the stage files. A task has an ID, one owner, what it waits for (`After`), a
   size, a state and the requirements it closes. `S` is one reviewable slice, `M` two to four, `L` five to ten; an
   `XL` task is split into parts by its owner before the first line of code.
2. **States:** `open`, `doing`, `done`. A session sets `doing` when it starts and `done` in the same commit as the
   last piece of evidence. Nobody else changes the line, except the lead.
3. **Only the copy on `plux3_cld` counts.** Before starting a task, fetch it and look at the line.
4. **Take the first task whose `After` is fulfilled.** `make readiness OWNER=P-AI` prints the list for one role. Parts
   that need nothing of it may begin earlier; `done` waits for all of it.
5. **Done means proven:** code, tests of refusals, limits, repeats, races and crashes, the row's status in the
   specification, and the documents that describe the behaviour. The rules of `AGENTS.md` and `wallet/AGENTS.md`
   apply to every task and are not repeated here.
6. **Blocked?** Write the question with a recommendation into the letter box (`coordination/README.md`), take the
   next task, and say so in the report. Questions of access, signing, PIN, sessions, approvals, limits of security
   and new libraries go to the maintainer.
7. **A need between products** is a request in the letter box, never a change in the other's area.
8. **Findings of security** never go into a public file. They are given to the maintainer and to the owner directly.
9. **Every requirement that is open belongs to exactly one task** or to the parked list, and every section of the
   wallet's open findings to a task in [findings.md](findings.md). A new one without a task makes `make readiness` fail.
10. **Numbers for work side by side:**

| Session | ADR | Server migrations | Wallet |
|---|---|---|---|
| `P-AI` | 0137–0144 | 0088–0089 | — |
| `P-USSD` | 0145–0149 | 0090–0094 | — |
| `P-RUNTIME` | 0150–0159 | 0095–0099 | — |
| `P-STUDIO`, `P-OPS`, `P-SEC` | 0160–0179 | 0100–0109 | — |
| `LEAD` | 0180–0184 | — | — |
| `W-ENGINE` | — | — | Decisions W-0029 to W-0034, migrations 0468–0499 |
| `W-CORE` | — | — | Decisions W-0035 to W-0044, migrations 0500–0579 |
| `W-GUARD` | — | — | Decisions W-0045 to W-0049, own databases |

Migrations are applied in the order of their numbers, so whoever joins later checks that no lower number is
missing on an existing database.

## 6. Decisions only the maintainer can take

Each has a recommendation, so that "as recommended" is a full answer. The state changes to `answered` when the
answer stands in this table or in the file it names.

| No. | Question | Recommendation | Needed for | State |
|---|---|---|---|---|
| D-01 | May this plan, with the finished work of `feat/m5-finish` below it, go to `plux3_cld`? | Yes. Until then no other session sees it on the common branch | G0 | answered: yes, 2026-12-30 |
| D-02 | The repository is public. It holds the wallet system, which is not open source, and its list of open points. Make it private? | Yes, now. The open part of the platform can be published later from a clean export | G0 | open |
| D-03 | May CI run for `plux3_cld`, and may the wallet get its own workflow? | Yes to both. A private repository pays for its minutes, so a runner of your own is worth it | G0 | open |
| D-04 | When does `plux3_cld` go to `main`? | Once at G0, then once at each gate. `main` is more than 2,200 commits behind | G0 | open |
| D-05 | Confirmation, sealed calls, secret input, proven keys: nine questions, listed below | As recommended, and before all other features. No payment in the app works without them | G0 | answered: yes, 2026-12-31 |
| D-06 | Who receives a PIN typed over USSD: three questions, listed below | As recommended: a small gateway program that only passes it on sealed | G0 | answered: yes, 2026-12-31 |
| D-07 | Links between Studio and portals, mini apps, signals for the watch: three requests, listed below | As recommended | G0 | open |
| D-08 | The ten points in [p12.md §6.2](../p12.md), and an account with a key for the evaluation (`PLUX_AI_EVAL_KEY`) | Confirm the ten points; one hosted model with an open licence and one local model | FPL-34 FPL-45 | open |
| D-09 | The 24 points of the [end-to-end audit](../e2e-audit/README.md), the missing Studio screens (`AUD-DEAD-01`), the language of native parts (ADR-0066), open since P9, and three points of the Apply Register session: the visual comparison of releases (build log row 300), the app canvas's Send dialog (row 395), 120 calls a minute for a device | As recommended there. Row 300: switch it on again, the five faults of the runtime are corrected and two compiler rules are left. Row 395: the dialog says that the screen opens with live data. The limit stays; an app that needs more sets its own | FPL-08 FPL-41 | open |
| D-10 | May `payments` and `transfers` ask `agents` whether an outlet may serve a customer in cash (`AGT-081`, `AGT-082`)? | Yes, one new operation, `agent.ServeFromFloat` | FWA-16 | answered: [W-0037](../../../wallet/docs/adr/w-0037-answers-to-the-sheet.md), 2027-01-01 |
| D-11 | One sheet with the last open questions of the wallet: access rights, PIN, stop orders, gaps of the documents. `W-CORE` prepares it in FWA-01, each question with a recommendation; the lead brings it to you | Answer the sheet in one sitting | FWA-02 FWA-04 FWA-08 FWA-11 FWA-12 FWA-13 FWA-16 FWA-21 | answered: [W-0037](../../../wallet/docs/adr/w-0037-answers-to-the-sheet.md), 2027-01-01 |
| D-12 | `libfuzzer-sys` as a library for tests only (`VER-092`) | Yes. It reaches no product | HRD-15 | open |
| D-13 | A server on which the tester and the agents work | One Linux machine: 8 vCPU, 32 GB memory, 200 GB disk, a public name, reachable only for named people | PRE-01 | open |
| D-14 | Test phones and store accounts | A Pixel 6a or newer, an iPhone with iOS 17 or newer, a phone without Google Play, a small phone with 2 GB; accounts of an organisation at Google and Apple | PRE-13 PRE-19 PRE-06 | open |
| D-15 | Where pre-production runs: provider, two places, key hardware | Decide with D-16, because the law of the country says where data may lie | PRE-01 | open |
| D-16 | The first institution and country, and a person who answers for its rules | One country first. Without it the country pack stays the example `XT` | PRE-10 | open |
| D-17 | The firm for the outside penetration test, its budget and its dates | Choose now, start after G1. Good firms are booked for months | PRE-20 | open |
| D-18 | Security findings of the end-to-end audit were given to you directly. Will you hand them to `P-SEC`? | Yes, in its own conversation, not in a file | HRD-22 | open |
| D-19 | Where the wallet's manuals are published, and in which languages | A site of its own with sign-in; English first, then Amharic, Arabic and German | DOC-01 | open |
| D-20 | Legal work: licence texts, contributor agreement, privacy notice, terms | One lawyer for all; the list stands in PRE-12 | PRE-12 | open |
| D-21 | Which account takes which role? Decided on 2026-12-30: the lead only coordinates, everything else is done by the other accounts | Six in stage 1 (see §4); each gets the start text of [sessions.md](sessions.md) | G0 | open |
| D-22 | People who speak the languages and read the texts: German, Arabic, Amharic | One for each language, for the screens in stage 1 and the manuals in stage 3 | PRE-18 | open |
| D-23 | May the review of a module begin before G1, once no open task touches it? | Yes. It keeps your order for each module and shortens the longest stage. The plan does not assume it | — | open |
| D-24 | Three questions of the USSD session: (a) may the token exchange serve two more uses, `plux:messaging` (an SMS from the phone) and `plux:approval` (approve in the app what was begun over USSD); (b) may ADR-0128 name `list`, `erase`, `export` and the hand-over of personal-data requests; (c) may an institution stand at a private address? | (a) Yes, off by default: the token of the institution stays the only proof of the person. (b) Yes, the code already does it. (c) Yes, off by default, per connection, by an administrator, as the gateway has it (`allowPrivateAddresses`) | FPL-23 | answered: yes, 2026-12-31 |
| D-25 | The command-line tool is Apache-2.0 but links AGPL code: the USSD adapters and simulator, and with them the executor (`textrt`), `textchan` and the renderer; older: `httpx`, `netsim`. ADR-0022 forbids it. Relicense or separate? | Separate: `plux ussd simulate` and `contract` become a small AGPL program that the tool starts. Under Apache-2.0 anybody could offer the executor as a closed service. Only the general helpers `httpx` and `netsim` become Apache-2.0. A test keeps the border | FPL-23 | answered: yes, 2026-12-31 |
| D-34 | `plux ussd runtimes` (`CLI-012`) never works: the server takes the management of server runtimes only from a browser session, never from a token. Which gives way? | Let the token of `plux login` do it, when its person is an installation administrator and the step-up is fresh; personal access tokens and CI tokens stay refused. The step-up needs the security key either way. The alternative is to drop the command and enrol only in Studio | FPL-25 | open |

**What "as recommended" means for D-05 to D-07.** The rules of the letter box ask for a yes in the conversation of the
session that builds it; the start texts in [sessions.md](sessions.md) therefore carry a line for it.

| Request | Question | Recommended |
|---|---|---|
| [CR-0009](https://github.com/akanone93/akanone93/blob/coordination/coordination/requests/CR-0009-general-confirmation.md) D1 | May the application check the signature of a confirmation itself, not only the platform? | Yes, as an addition; today's way stays the default |
| CR-0009 D2 | Does the signature also cover the release of the plugin and the lines that were shown? | Yes |
| [CR-0010](https://github.com/akanone93/akanone93/blob/coordination/coordination/requests/CR-0010-sealed-calls.md) D1 | Does the runtime encrypt itself, instead of a hook for code of the application? | Yes: one well tested form for everybody |
| CR-0010 D2 | Are `direct` and `sealed` allowed in every security profile, and may `maximum` demand `sealed`? | Yes |
| CR-0010 D3 | May a sealed call use a second address that does not pass the gateway? | Yes, only if the application sets it |
| [CR-0012](https://github.com/akanone93/akanone93/blob/coordination/coordination/requests/CR-0012-session-secret-input-and-device-key.md) D1 | Does the runtime get session, secret input and request key, switched off by default? | Yes |
| CR-0012 D2 | Is the request key a key of its own beside the DPoP key? | Yes: one key, one purpose |
| [CR-0013](https://github.com/akanone93/akanone93/blob/coordination/coordination/requests/CR-0013-proven-keys-in-the-assertion.md) D1 | May the assertion name the keys that the phone has proven? | Yes, as an addition |
| CR-0013 D2 | Does the request key become part of the binding value? | Yes, before the first release |
| [CR-0007](https://github.com/akanone93/akanone93/blob/coordination/coordination/requests/CR-0007-ussd-delegates.md) D1 | Does a small gateway of the institution receive the PIN, instead of the role `ussd`? | Yes, as an option; without it today's way stays |
| CR-0007 D2 | Does it belong to the present USSD phase? | Yes, its contract first |
| CR-0007 D3 | Is the text pack a published format of the platform? | Yes |
| [CR-0005](https://github.com/akanone93/akanone93/blob/coordination/coordination/requests/CR-0005-portal-shell-and-look.md) | A link and one sign-in between Studio and the portals. Does Studio also take over their look? | Link and sign-in: yes. The look: not before the release |
| [CR-0008](https://github.com/akanone93/akanone93/blob/coordination/coordination/requests/CR-0008-mini-app-host-hooks.md) | May the host app offer functions to mini apps, each with its form, permission and rate? | Yes, with the plan of P16 |
| [CR-0011](https://github.com/akanone93/akanone93/blob/coordination/coordination/requests/CR-0011-signals-for-the-watch.md) | Does an outside watch receive releases, marks of the audit log and the use of keys, and may a key of the application's owner stop a plugin, but never start one? | Yes |

CR-0006 belongs to the parked phase P13 and needs no answer now.

## 7. Parked until stage 5

By decision of the maintainer on 2026-12-31 everything that needs other people, contracts or money waits until its stage: D-13 to D-17, D-20 and D-22. No task
of the stages 0 to 4 waits for it. Until then the maintainer's computer and Android phone serve for the tests. The price: these waiting
times then count in full, so the lead reminds of them when G2 opens.

| What | Who | What to know |
|---|---|---|
| Accounts at Google and Apple in the name of an organisation | MAINTAINER | Apple takes banking apps only from the legal entity behind the service ([guideline 5.1.1(ix)](https://developer.apple.com/app-store/review/guidelines/)). A new personal account at Google must first run a closed test with at least 12 people for 14 days ([rule](https://support.google.com/googleplay/android-developer/answer/14151465)) |
| Penetration test firm | MAINTAINER | Long waiting lists; it needs scope, accounts and a frozen release |
| Test phones, test server, key hardware | MAINTAINER | Nothing on a real phone is proven yet |
| Contact for compliance in the first country | MAINTAINER | Fees, limits, retention and reports come from the country pack |
| Access to a test network of one USSD operator and one SMS provider | MAINTAINER | `docs/guides/ussd-operators.md` says what to ask for |
| Native readers | MAINTAINER | Texts of money and security must not be machine translations |
| At least five people with disabilities for TST-03 | MAINTAINER | They are found through associations, not in a week |
| Lawyer | MAINTAINER | Six reviews of licences are a condition of the first release (ADR-0013, ADR-0014) |

## 8. Risks

| Risk | What we do |
|---|---|
| The five missing platform functions come late, and with them the app | They are the first tasks of `P-RUNTIME`; the wallet side is built beside them against the agreed form |
| Parallel sessions break each other's work | Small joins into `plux3_cld`, checks of the changed areas before each push, number ranges in §5, no shared files |
| The review finds deep faults late | First test round right after G1; money, guard and sign-in are reviewed first |
| Usage limits stop a session in the middle of a task | Commit and push after each slice. Work that exists in one container only counts as not done |
| The code changes while manuals are written | Manuals start after G2; pictures are made by a script and can be made again |
| Results on small machines are taken for proof | Speed counts only on the reference machines and phones (`quality.md` §1, spec §30.1) |
| One person tests alone | Cases have priorities; round 1 measures how many cases a day are realistic, and the plan of round 2 follows from it |
