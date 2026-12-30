# Work Log of the Wallet System

Decisions, closed waves and the state of the specification. This file is changed by the maintainer and by sessions that work on a gate or on the specification. A session that builds writes only the note of its step.

| Question | Where the answer is |
|---|---|
| Status of a requirement | Column `Status` of its row, and nowhere else |
| Which steps are finished, claimed or free | `make wallet-plan`; until it exists, the notes on `plux3_cld` and the branches `feat/w…` at the remote |
| What was done in a step and how it was proven | [notes/](notes/TEMPLATE.md), one file for each step |
| Requests between packages and to the platform | [../coordination/](../coordination/README.md) |

## Focus

| Item | Value |
|---|---|
| Stage | Tasks F1 to F16 of [areas/finish.md](areas/finish.md) are worked through; what was blocked stands in [m5-handoff](notes/m5-handoff.md). **Go on with the [readiness plan](../docs/plans/readiness/README.md)** of both products: it holds every open row of the wallet, also what stood under "Reserved" |
| Next | `make readiness` at the root of the repository; first the sheet of open questions (`FWA-01`) and the money that leaves (`FWA-06`) |
| Built | On 2026-12-30: 2,211 of 2,553 rows (87 %), three of them `DONE`; `make readiness` counts again |

## Packages in work

| Packages | Session | Since |
|---|---|---|
| `W0-01` to `W0-05`, `W0-10`, `W0-12`, `W0-13`, `W1-02` | Leading session with sub-agents, `claude/cool-cerf-suik3f` | 2026-12-23 |

## Decisions of the maintainer

| Date | Decision | Consequence |
|---|---|---|
| 2026-12-30 | The session that built the modules coordinates both products until they are ready for pre-production and builds nothing more; the other accounts take the tasks. Order: features, then security, then the documents for people, then the final tests. Payments and collaboration inside the platform stay out | [Readiness plan](../docs/plans/readiness/README.md) with tasks, owners, gates and open decisions |
| 2026-12-29 | Four more products are approved: cash from a machine without a card, one payment for several sellers, an adult who acts for another adult, a program that pays for a person. Their requirements are written later, on the word of the maintainer | [W-0028](docs/adr/w-0028-one-running-system.md), "Approved, rows to follow"; nothing is built before its rows exist |
| 2026-12-29 | The missing requirements that finish the system are looked for and added; products beyond that are decided by the maintainer | [W-0028](docs/adr/w-0028-one-running-system.md), [audit-2](notes/audit-2.md) |
| 2026-12-29 | One building session gets a fixed list of scoped tasks and works through it alone; the most critical work stays with the leading session and is done at the end | [finish.md](areas/finish.md), [W-0027](docs/adr/w-0027-answers-money-and-products.md) |
| 2026-12-27 | Every session searches all documents before it asks, and asks only what they leave open; the platform's server checks the hardware proof of a phone | [Conventions](docs/conventions.md) §7, [W-0026](docs/adr/w-0026-answers-from-the-documents.md), CR-0013 |
| 2026-12-25 | Four open accesses are decided by the leading session after an analysis | [W-0021](docs/adr/w-0021-four-open-accesses.md) |
| 2026-12-23 | The list of libraries is approved, but only safe ones may be used | Safety check of each library before its first use, [ADR W-0013](docs/adr/w-0013-dependencies.md) §7 |
| 2026-12-23 | Steps are merged into `plux3_cld` after checks and a separate review; the maintainer approves at the merge into `main` | `SCR-104`, [build plan](docs/build-plan.md) §3.4, §3.7 |
| 2026-12-23 | The wallet sessions make the small entries in platform files themselves | CR-0001; CR-0002 without its part about CI |
| 2026-12-23 | No CI for the wallet system until the maintainer says so | All checks run through `make`. Rows and parts of `W0-01.4` that need CI stay `WIP` |
| 2026-12-24 | At most four sub-agents at the same time, as few tokens as possible, the smaller model with varied effort; quality comes first, above all security, then performance | [Build plan](docs/build-plan.md) §3.7 points 5 to 7 |
| 2026-12-23 | (replaced on 2026-12-24) At most seven sub-agents at the same time | [Build plan](docs/build-plan.md) §3.7 |
| 2026-12-23 | The paths of the wallet system and of the letter box may stand in the list of files that start no CI job | `ci/affected.json`; nothing else in CI |
| 2026-12-23 | On USSD a small separate gateway, run by the institution, receives the typed PIN and encrypts it at once | [ADR W-0019](docs/adr/w-0019-functions-of-the-platform.md) point 4, CR-0007 |
| 2026-12-23 | `hpke`, `typst` and `russh` are replaced by safer ways; the helper libraries and two licences are added; each still needs its safety check | [ADR W-0013](docs/adr/w-0013-dependencies.md) |
| 2026-12-23 | The library `proofs` may use `icu_normalizer`, after its safety check | [ADR W-0013](docs/adr/w-0013-dependencies.md) §1, §5; until then names that need several marks on a letter are refused |
| 2026-12-23 | The system must be usable in every country of Africa, America, Asia and Europe, by configuration, and acceptable to their supervisors; partners abroad are looked for as soon as it is finished | [ADR W-0020](docs/adr/w-0020-every-country.md): places and regions, direct debits, rights set by law, replacement of a currency, tax papers; second test country [Unionland](docs/countries/xu.md) |
| 2026-12-23 | Faster: code first | A sub-agent builds a whole module instead of one step; the way of a payment first; documents are changed only where they hold up a builder ([build plan](docs/build-plan.md) §3.7) |
| 2026-12-23 | A signed statement may be dated up to 1 s ahead | [Proofs](docs/contracts/proofs.md) §1.1 |
| 2026-12-23 | One entry for `wallet/portal` in `.github/dependabot.yml` | The push is possible again; nothing else in CI |
| 2026-12-23 | Texts for customers come only from the translations of the platform; no package of the wallet system in the app | [ADR W-0019](docs/adr/w-0019-functions-of-the-platform.md), CR-0007, CR-0009, CR-0010, CR-0012 |

## Settled while building

Small gaps and contradictions of the documents that the leading session has closed. Each stands until the maintainer objects.

| Date | Point | Settled |
|---|---|---|
| 2026-12-23 | `ARC-063` asks for the movement ID in an error, the form of errors had no field for it | Field `movement_id` and the value `read_state` of `retry` ([errors](docs/contracts/errors.md) §1) |
| 2026-12-23 | The tables of errors name no retry advice, class and next step for each code | Each module must state them in code; the compiler refuses a forgotten one |
| 2026-12-23 | Codes for the watch would tell a caller which check has failed (`ARC-064`) | They never leave a program by name |
| 2026-12-23 | The form `async \|tx\|` cannot be used in a server with several threads | `transaction_boxed` and `read_boxed` ([Rust standards](docs/rust-standards.md) §5) |
| 2026-12-23 | The generator for ConnectRPC writes about 700 lines of code for each message, together more than a million for all modules | Modules have plain types of their own; code for the transport is generated only for the shared types until `W0-06.2` decides what carries the calls |
| 2026-12-23 | Statements: escapes, left-out members and the form of a hash were not written down; a signature had two valid forms; keys were not checked at registration; a gate without an answer could not sign; the evidence for lifting an own stop had no place | Closed in [proofs](docs/contracts/proofs.md) §1.1, §8.5 and §10, always with the stricter form |
| 2026-12-23 | Large files had no way into a module; one event gave away a date of birth; `party.SetLevel` did not name its caller in the column for it | Files in parts ([types](docs/contracts/types.md) §5.1); the event carries no date; caller named |
| 2026-12-23 | Callers written as words ("anyone", "parties involved") could not be read by the checker; `settlement.PayOutNow` had no act that shows amount, charge, account and day; the way from `test` to `live` and the origin of the checklist were not said | Caller `public`; act `payout_now` ([proofs](docs/contracts/proofs.md) §2.1); package made by `config.Export`, taken in by `config.Promote`; the checklist is worked out and never set by hand |
| 2026-12-23 | Consent and messages: no operation showed what a deletion removes; quiet hours of a person had no field; a count of wrong codes would have been lost with the refusal | `consent.PreviewDeletion`; fields in `preference`; such operations are declared as `acts` ([Rust standards](docs/rust-standards.md) §5.1) |
| 2026-12-23 | Guard: no operation brought it a changed phone number; one person's objection stood as `four-eyes`; a masked account was shown but not kept | `guard.ReportPhoneChange`; `guard.ObjectPolicy` with `permission+reason`; the last four characters of a payout account are kept ([guard](docs/modules/guard.md) §4.4, §6, `GRD-062`) |
| 2026-12-23 | Closing times after midnight, the rest of a split, the check character and the layout of a till code were open; several entities had no prefix for their ID | Fixed in [types](docs/contracts/types.md) §1 to §3; entities without a prefix are named by a UUIDv7 |
| 2026-12-23 | A session token is shown with every request, but every `jti` was to count once; one key was to sign requests and payments of company software; the list of a key ceremony had no form; nothing said where the subjects of a change stand | The nonce of the pass counts once, not the token; two keys; form fixed; `act` in the declaration of the operation ([proofs](docs/contracts/proofs.md) §1.1, §2.1, §2.6, §4) |
| 2026-12-23 | The interfaces did not say whether an operation changes something, whether it joins the transaction of its caller, and what an unknown result looks like | Three effects: reads, writes in one transaction, acts outside ([Rust standards](docs/rust-standards.md) §5.1) |
| 2026-12-23 | 40 rows of operations named several approvals for one caller without saying which counts when | Rows divided, words added from the requirements and from [operations](docs/modules/operations.md) §17; where nothing was said, the stricter one: ending a block or watch entry needs two persons. Rule in [conventions](docs/conventions.md) §4 |
| 2026-12-23 | 45 operations are opened by one of several rights; a declaration could hold only one | `permission` is a list; the function checks which one fits the content ([Rust standards](docs/rust-standards.md) §5.1) |
| 2026-12-23 | `ClosureParticipant` was declared by `onboarding`, on which its users would then depend in a circle; a mini statement, the list of documents and the accounts that can be linked had no operation | Declared in a shared crate; `account.RequestMiniStatement`, `ListDocuments`, `ListBankAccounts` |
| 2026-12-23 | Direct debits where a scheme obliges the institution to pay without a mandate of the customer | Class `debit` at the guard: off by default, own ceiling, block by the customer, money back ([proofs](docs/contracts/proofs.md) §3, `GRD-078`) |
| 2026-12-23 | The formal model of a movement found a hole: "the network does not know the payment" counted as proof although the gate could still let it out; and a hold could end by time while the outcome was unknown. Money could have left with nothing reserved | The waiting time counts from the last moment at which the payment can leave ([connectors](docs/contracts/connectors.md) §6 rule 5, `CNX-016`); holds of movements end only by a decision (`LED-037`); no `cancelled` or `failed` after the first posting in connected mode (`MOV-040`, `MOV-113`) |
| 2026-12-23 | The second test country showed gaps: a pack with a base cannot hold every key; the country of a phone number; deadlines in different units; amounts in settings when a currency is replaced; a code to a new number where codes by SMS are forbidden | Closed in [country packs](docs/countries/README.md) §2.1 and §3, `IDN-131`, `WAL-091`, `TRF-074`, `SUP-091` |
| 2026-12-23 | `SCR-003` masks 65% of account numbers with 16 digits when somebody writes them into a free text | Stays as it is: a note keeps the last four digits, and no card number is ever stored |
| 2026-12-23 | A program fault had no class; an outside call without a movement could not state an unknown outcome; three evidence codes told which check failed | Class `internal` with status 500; field `record_id` beside `movement_id`; alarms reach a person as `WLT-0012` and a program as `WLT-0003`; the codes of the guard about the own phone keep their names, because they tell the person the next step ([errors](docs/contracts/errors.md) §2, §4) |
| 2026-12-23 | `tokio` 1.55 is younger than 14 days | 1.54 until 2027-01-03 |

## Waiting for the maintainer

| # | Point | Where | Holds up |
|---|---|---|---|
| 1 | The repository is public, and the specification can be read there. Decide: make the repository private, or move the wallet system into a private one | [ADR W-0012](docs/adr/w-0012-proprietary-licence.md) | Nothing; the longer it stays public, the more is known |
| 2 | Give each running platform session the text of [START](../coordination/START.md) once | [Coordination](../coordination/README.md) | Every request to the platform |
| 3 | Name a compliance contact who confirms the legal values of both countries. The values for Ethiopia were not read at their source | [Countries](docs/countries/README.md) | Opening the packs `NG` and `ET` in `live` |
| 4 | Legal review of the licence text | [ADR W-0012](docs/adr/w-0012-proprietary-licence.md) | Delivery to a first institution |
| 5 | The host reports 11 known weaknesses, one critical, on the default branch; the leading session cannot read that list | Security page of the repository | Release |

## Closed waves

| Wave | Date | Evidence | Decision |
|---|---|---|---|

## Notes

Latest ten, newest first; older notes move unchanged to `WORKLOG-archive.md`.

### 2026-12-29 — M2, M3 and M4 joined, the last tasks divided

- Joined: transfers, payments, movement, agents, merchants, settlement, lending, savings, pricing-limits and accounts from `feat/m4-products`, which contains the other two. No row of a requirement was reworded, no new outside library, nothing in guard, watch or `proofs`.
- The questions of these tasks are answered from the documents: W-0027. Five stay open and refused.
- Left out by nobody any more: every open row stands in F1 to F12, in L1 to L8 or needs the real world.

### 2026-12-27 — Four questions answered from the documents

- The four questions of the handover are answered by the documents themselves: W-0026. Changed with it: identity, staff, proofs, types, platform integration, breach analysis, conventions §7, `AGENTS.md` §2. New request to the platform: CR-0013.
- Code: guard, PIN service and watch no longer use `x509-parser`; the check of the libraries is green and `plux3_cld` is up to date again. What is left stands in [open findings](notes/open-findings.md) under "Code after W-0026".
- Code: the reason of a stop decides (own stop: sign-in, reading and reports stay open; any other: nothing), at the door of every program and in `identity`. The persons of the key ceremony are the first access administrators, in `staff` (migration 0432) and in the check of every part.

### 2026-12-27 — Leading session stops, handover written

- Joined since 2026-12-24: areas P1 to P3, and the programs watch, guard, PIN service, people, identity, services, staff, risk, connector and engine, which run as real processes with sealed connections. Decisions W-0021 to W-0025.
- Shown by tests: a transfer completes with the real fraud check and the real level of the customer; every program checks the rights of staff itself; a SIM question reaches a simulated operator and comes back.
- Not there: sign-in of a customer from end to end, approvals at the engine, registration of a phone, any run on real servers.
- Unfinished and saved: `work/model-1`, `work/frame-22`. State, questions, next steps: [notes/handover.md](notes/handover.md); weaknesses: [notes/open-findings.md](notes/open-findings.md).

### 2026-12-23 — Wave 0: first steps built and reviewed

- Merged here, not yet in `plux3_cld`: `W0-01.1` to `.3`, `W0-02.1` to `.5`, `W0-03.1` to `.4`, `W0-04.1` to `.3`, `W0-05.1`, `.2`, `W0-12.1`, `W0-13.1`; the corrections after the reviews of `W0-01.1` and `W0-03.3`.
- Reviews with blocking findings: `W0-05.2` (order `fix-4`, after `W0-05.3`) and `W0-13.1` (order `fix-5`, running). No row is `DONE`.
- `make wallet-check` fails in the merged state until `fix/w0-13-1` is merged: `kit-contract` still uses the older form of `kit-errors`.
- Next: hand-written parts of all interfaces (`W0-13.2` to `.26`), then their fakes from the corrected generator; findings of `reqcheck check` in the documents (note of `W0-02.3`).

### 2026-12-23 — Half-finished work, letter box for the sessions

- Question of the maintainer: can a payment that runs through several modules stop halfway? Checked: every state of every module that waits for another part.
- Sound already: inside the engine reservation, journal, limits, state and events are one transaction; an approval, a permit and an outside request can be repeated without a second effect; an unknown outcome stays unknown.
- Found and closed: a module could not ask the engine for the true state when an event was lost; money for a card, letter, deposit, insurance or outside loan was booked before the service was certain; some modules did not handle every final state of a movement; the order of several postings in the bank's own wallet system was open; a stop of `identity` could cost the customer a second PIN entry. New: architecture §10.1, `ARC-097` to `ARC-104`, `MOV-096`, `MOV-105` to `MOV-107`, `WAL-029`, invariant N-20, model `Service`.
- `IDN-003` changed: the PIN service answers a repeat of the same call with its stored answer. This touches the PIN and needs the word of the maintainer.
- New way of talking between sessions: the branch `coordination` with the tool `coord.sh`. Tried with two simulated sessions.
- Decided by the maintainer: `plux3_cld` is the central branch to which all sessions bring their latest state; from there one pull request goes to `main` on the word of the maintainer.
- Next, decided by the maintainer: texts only from the platform's translations; no package `wallet_identity`, its functions become optional functions of the platform; one strict contract for the way between platform and wallet system. CR-0007, CR-0009 and CR-0010 have to be rewritten first, because a platform session is about to start on the sign-in of USSD.

### 2026-12-23 — Review along the critical paths

- Followed through all documents: a payment, a change by staff, a new phone, a recovery, USSD, cash at an agent, a payout to a merchant.
- Found and closed: what exactly a confirmation signs; who gives the second look; the text behind a PIN on USSD, its purpose and its maker; a new PIN tied to the present one; the exact amount with a payer code; two signatures at the guard for large payouts; the form of every code for a camera; payments by company software; the hand-over of a trial to `configuration`.
- Every caller named in a table of operations is now compared with the [module map](docs/module-map.md) by computation; two entries were missing there, four callers were left over from an earlier design.
- Reading test: six steps drawn at random name everything that is needed to build them, and all of it is defined.
- Not proven: anything about running code.

### 2026-12-23 — Pages of all portals, build plan, consistency

- Written: portal standard with extensions and a working sample, page cards of the operations portal, the business portal, the pages without a sign-in and the safety console; rights of staff, companies and shops tied to single operations; build plan with 9 waves, 84 packages and 649 steps.
- Changed: a session claims a step by pushing its branch and writes one note for each step. This file no longer holds claims or requests.
- Proven by computation: every row, operation, movement type, part, page, connector program, pack, intruder, journey, fault and load profile belongs to exactly one step; no circle; each package that joins others ends with a step that waits for all its own; every operation for staff and companies stands on a page and behind a right; every link leads somewhere.
- Not proven: anything about running code, because none exists. The figures of [quality](docs/quality.md) are targets until `W1-01.9` and `W8-02`.

### 2026-12-22 — Whole system designed against a break-in

- Decisions of the maintainer: the new backend is written in Rust; the plugin platform stays in Go and is a neutral tool; device trust and confirmation on the phone stay in the platform; everything else is new and part of the wallet system; an uploaded architecture of a payment switch is the measure for security.
- Written: ADR W-0014 to W-0018, architecture, proofs, guard, watch, staff, breach analysis, recovery, contract with the platform, Rust standards; all other files adapted.
- Changed requests to the platform: CR-0003 and CR-0004 withdrawn, CR-0005 to CR-0008 made neutral, CR-0009 to CR-0011 new.

### 2026-12-22 — Specification version 0.1.0

- Written: overview, principles, architecture, conventions, module map, contracts, all module files, country packs, quality, security, testing, portal standard with extensions, build plan, decision records, requests to the platform.
- Nothing is implemented. All requirement rows are `SPEC`.
- Values for the two countries come from public sources where the table says so. None has been confirmed by a compliance officer.
