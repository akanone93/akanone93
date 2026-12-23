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
| Stage | Specification written, implementation not started |
| Next | Points 1 to 4 below, then step `W0-01.1` of the [build plan](docs/build-plan.md) |

## Waiting for the maintainer

| # | Point | Where | Holds up |
|---|---|---|---|
| 1 | The repository is public, and the specification can be read there. Decide: make the repository private, or move the wallet system into a private one | [ADR W-0012](docs/adr/w-0012-proprietary-licence.md) | Nothing; the longer it stays public, the more is known |
| 2 | Give each running platform session the text of [START](../coordination/START.md) once | [Coordination](../coordination/README.md) | Every request to the platform |
| 3 | Open the pull request from `plux3_cld` to `main` when the state is right | [Coordination](../coordination/README.md) | Nothing; steps start from `plux3_cld` |
| 4 | Approve the list of dependencies for Rust, tests, services and portals | [ADR W-0013](docs/adr/w-0013-dependencies.md) | `W0-01.2` |
| 5 | Accept CR-0001 and CR-0002, which make the wallet system known to the documents and checks of the platform | [Requests](../coordination/README.md) | `W0-01`, `W0-02` |
| 6 | How often the maintainer approves changes with High risk, see below | [Security](docs/security.md) `SCR-104` | The first merge, `W0-01.1` |
| 7 | Decide on the other requests to the platform sessions. CR-0009 changes a signing rule of the platform (`SEC-028`, `SEC-032`), CR-0006 the purpose of its payments phase | [Requests](../coordination/README.md) | `W3-02`; the others only simplify or are needed for `live` |
| 8 | Name a compliance contact who confirms the legal values of both countries. The values for Ethiopia were not read at their source | [Countries](docs/countries/README.md) | Opening the packs `NG` and `ET` in `live` |
| 9 | Legal review of the licence text | [ADR W-0012](docs/adr/w-0012-proprietary-licence.md) | Delivery to a first institution |

**Point 6.** `SCR-104` demands the approval of the maintainer for every change with a High row. That is 446 of 650 steps.

| Option | Approvals | Consequence |
|---|---|---|
| A: as written | 446, one for each step | The strictest rule. With several sessions the approval becomes the slowest part of the work, and many approvals in a row are given without reading |
| B, recommended: each step in the 28 packages of the core, once for each other package | 197 and 44 | The core gets the whole attention. In the other 44 packages with High rows the maintainer sees one page for the whole package at its last step; a mistake there is noticed later, but these modules cannot let money out without guard and gate |

The separate review session for each step stays in both options. The core: `W0-01`, `W0-02`, `W0-04` to `W0-07`, `W0-10`, `W0-11`, `W1-01`, `W1-03` to `W1-12`, `W2-01`, `W2-03`, `W2-07` to `W2-09`, `W3-10`, `W4-01`, `W4-07`, `W8-05`. Until a decision is entered here, option A holds.

## Closed waves

| Wave | Date | Evidence | Decision |
|---|---|---|---|

## Notes

Latest ten, newest first; older notes move unchanged to `WORKLOG-archive.md`.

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
