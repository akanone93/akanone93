<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: Apache-2.0
-->

# Stage 1: features of the wallet system, and the one running test system

All of this belongs to gate **G1** and may begin as soon as BAS-03 is done. The modules of the wallet are built. What is left is to connect them: the
person's phone, the money that leaves, the programs among each other, and the pages with the running system. The
documents in `wallet/docs` decide every detail; `wallet/notes/m5-handoff.md` holds what was found while building.

## The core: sign-in, approvals, money that leaves

| ID | Task | Owner | After | Size | State | Rows |
|---|---|---|---|---|---|---|
| FWA-01 | Sheet of open questions, and the rows for four approved products | W-CORE | — | M | done | — |
| FWA-02 | Build the four products | W-CORE | FWA-01 D-11 FWA-10 | XL | doing | CRD-080–086 PMT-090–096 PMT-100–106 PTY-120–127 |
| FWA-03 | Registration of the phone, sign-in and PIN through the real programs | W-ENGINE | FPL-01 FPL-02 FPL-03 FPL-04 | XL | open | IDN-001 IDN-011 IDN-024 PLT-010 PLT-073 PLT-076–078 TRF-033 |
| FWA-04 | PIN service: enrolment bound to the phone's key | W-GUARD | BAS-03 D-11 | M | open | PRF-021 |
| FWA-05 | Approvals over the network, rights that end at once, sign-in to the business portal | W-ENGINE | FWA-03 FWA-04 | XL | open | ACC-011 BUS-110 PRT-520–526 SCR-090 SCR-094 SCR-173 STF-062 |
| FWA-06 | Money leaves, side of the engine | W-ENGINE | BAS-03 | XL | open | CNX-006 MOV-095 MOV-111–120 |
| FWA-07 | Money leaves, side of guard and gates | W-GUARD | BAS-03 | L | open | CNX-075 GRD-052 GRD-053 |
| FWA-08 | The person's own emergency stop, and its lifting | W-ENGINE | FWA-05 FWA-09 D-11 | L | open | TRS-013 TRS-020 |
| FWA-09 | The watch runs in the cell, with its console | W-GUARD | BAS-03 | L | open | PRT-080 PRT-081 UIX-060 |

## The programs among each other

| ID | Task | Owner | After | Size | State | Rows |
|---|---|---|---|---|---|---|
| FWA-10 | Give every call between programs its other side | W-CORE | BAS-03 | XL | doing | ARC-102 ARC-105 |
| FWA-11 | Events, jobs and messages reach everybody they should | W-CORE | FWA-10 D-11 | L | doing | ARC-061 ARC-106–108 MOV-031 MOV-091 |
| FWA-12 | The missing programs at the edge | W-CORE | FWA-10 D-11 | XL | doing | ARC-062 ARC-073 ARC-075 ARC-080 MKT-125 SCR-004 SCR-061 SCR-070 SCR-071 |
| FWA-13 | Every setting has an effect | W-CORE | FWA-10 D-11 | L | doing | BUS-016 CFG-113–115 QLT-053 |
| FWA-14 | Refund after a deception, and claims between institutions | W-CORE | FWA-10 | L | doing | MOV-026 MOV-043 PTY-110 SUP-093 SUP-095–099 |
| FWA-15 | Payments through networks: data of the parties, registers, reports | W-CORE | FWA-06 FWA-10 | L | doing | CNX-114 CNX-115 RPT-061 RPT-062 RSK-111 TRF-024 TRF-083–086 |
| FWA-16 | Open points of single products | W-CORE | FWA-10 D-10 D-11 | L | doing | AGT-081 AGT-082 BUS-102 CRD-066 MER-100 |
| FWA-17 | Connector programs that speak the real formats | W-CORE | FWA-06 FWA-07 | XL | doing | ACC-015 |
| FWA-18 | Papers with seal, fonts and words; the pack for a failed institution | W-CORE | FWA-11 | M | doing | WAL-093 WAL-095 |
| FWA-19 | Helpers for staff that use a model, and where data may lie | W-CORE | FWA-12 | M | doing | SCR-116 SCR-162 SCR-163 STF-051 |
| FWA-20 | The same input gives the same books; code shared with the phone | W-ENGINE | FWA-06 | M | open | ARC-092 ARC-096 |
| FWA-21 | Procedures: replace, roll back, restore, replay, compare, change of version | W-CORE | FWA-10 D-11 | L | doing | ARC-013 RCV-013 |

## App, portals and USSD

| ID | Task | Owner | After | Size | State | Rows |
|---|---|---|---|---|---|---|
| FWA-22 | The wallet app | W-APP | FPL-05 FWA-03 FWA-08 | XL | open | ACC-024 ACC-063–065 ARC-104 ONB-015 PLT-022 PLT-023 PMT-023 PMT-067–069 SCR-062 SCR-073 SCR-074 SCR-080–085 TRF-005 TRF-009 TRF-032 TRF-077 TRS-004 TRS-021 TRS-077 TRS-078 |
| FWA-23 | The app for everyone: languages, large text, simple and light mode | W-APP | FWA-22 | L | open | RCH-006 RCH-010 RCH-013 RCH-032 RCH-034–037 RCH-040 RCH-041 RCH-043–045 RCV-011 |
| FWA-24 | Both portals against the running programs | W-APP | FWA-05 FWA-12 | XL | open | OPS-093 OPS-110 OPS-112 PRT-023 PRT-041 PRT-042 PRT-071 PRT-072 PRT-500 PRT-533 PRT-541 PRT-542 PRT-551 PRT-552 PRT-565 PRT-570 PRT-571 PRT-580 PRT-582 PRT-583 QLT-045 STF-007 |
| FWA-25 | The wallet over USSD | W-APP | FPL-24 FWA-03 | L | open | ONB-057 PLT-089 |
| FWA-26 | Releasing and switching off services of the app | W-APP | FPL-06 FWA-22 | M | open | PLT-035 PLT-036 PLT-038 PLT-075 |

## One running test system

| ID | Task | Owner | After | Size | State | Rows |
|---|---|---|---|---|---|---|
| RUN-01 | The whole cell with one command | W-ENGINE | FWA-05 FWA-07 FWA-08 FWA-11 FWA-12 | L | open | ARC-044 CFG-116 VER-113 |
| RUN-02 | Persons and data for tests | W-CORE | RUN-01 | L | doing | VER-003 VER-021–023 |
| RUN-03 | The 83 journeys by machine | TEST-AI | RUN-02 CAS-08 FWA-02 FWA-13 FWA-14 FWA-15 FWA-16 FWA-18 FWA-24 FWA-25 | XL | open | VER-060–062 |
| RUN-04 | The test system: wallet, platform, portals and simulators together | P-OPS | RUN-01 FPL-46 | L | open | — |
| RUN-05 | App builds for the tester | W-APP | FWA-23 RUN-04 | M | open | — |
| RUN-06 | Accounts, keys and a reset button for the tester | W-ENGINE | RUN-02 RUN-04 | M | open | — |

## Details

### FWA-01 — Sheet of open questions, and the rows for four approved products

The sheet: [questions-1.md](../../../wallet/notes/questions-1.md).

**Now:** four products are approved but have no requirement yet
([W-0028](../../../wallet/docs/adr/w-0028-one-running-system.md)): cash from a machine without a card, one payment
for several sellers, an adult acting for another adult, and a program that pays by itself. The notes of the building
sessions name questions that waited for the maintainer. **Do:** write about 30 rows. Search all documents for each
question first, drop what they answer, and put the rest on one sheet, each with a recommendation:

- **Access rights:** `config.PutTrial` for `risk`; `connector.ReceiveCallback` for the program `callback`; `movement.Replay`; an operation with
  two persons for the change of mode (`MIG-080`); the purpose `permit`; callers of `consent.SubmitPart`; how often a purpose may read (`ARC-088`).
- **PIN, stop, keys:** removing the old reading of an enrolment in the PIN service; the menu "Change PIN" on USSD; who checks that a person lifts the
  own stop; the stop code on the stop page of a company (BP-94 against `PRT-561`); the delivery of stop orders under `read_only` and `closed`
  (`OPS-036`); the key of the portals for browser sessions; the HPKE steps that `api` and the PIN service calculate themselves.
- **Money:** who decides about money that a network asks back (`TRF-083`); the way to the tax authority (`MER-100`); the source of the card margin
  (`CRD-066`); the check of an heir's outside account (`WAL-072`); who sells paid places (`MKT-060`).
- **Data:** names of suppliers in reports (`CNX-115`, `RPT-061`); encryption and the insurer's file (`WAL-094`, `WAL-095`); two events that name
  personal data; undoing a wrongly recorded death (`PTY-093`); what happens to entries after the legal time; the largest size of the guard (`GRD-044`).

**Done when:** the maintainer has the sheet, and every new row has a task here.

### FWA-02 — Build the four products

The new rows from FWA-01. **Done when:** each product has its journey beside J-01 to J-83.

### FWA-03 — Registration of the phone, sign-in and PIN

**Now:** the modules answer, and the platform's side is missing (FPL-01 to FPL-04). Unfinished work on sign-in by SMS lies in `work/frame-22`.
The gateway's calls can be answered in tests by `gateway-sim`.
**Do:** connect registration, sign-in, session, request key, sealed calls and confirmation from the phone to
`identity`, first against the simulator, then with the runtime; the pick-up code on its secure page.
**Done when:** a new phone registers, signs in, sends money and changes its PIN through the running programs; each
refusal of [testing.md §10.1](../../../wallet/docs/testing.md) has a test.

### FWA-04 — PIN service

**Do:** the PIN service refuses an enrolment that names another phone key than the envelope; it stops its ceremony
keys after use. **Done when:** a compromised `identity` cannot enrol a PIN for a phone it chose.

### FWA-05 — Approvals, rights, portal sign-in

**Now:** the list of changes that a person can approve lacks entries (among them two of company mandates), the act for
the kind `fee` is missing, and approvals do not travel between programs. **Do:** complete the list
in `wallet/proofs` together with `W-GUARD`; one table of all signatures that portals, console and module read; rights and sessions
that end within 60 seconds; the address of a caller set by the edge itself; a bank account that only its proven owner links.
**Done when:** the business portal opens by QR code from the app, and an approval given on the phone is executed once.

### FWA-06 and FWA-07 — Money leaves

**Now:** no money leaves a cell. The guard judges and the gates exist, but the engine does not sign instructions,
and a gate opens no connection. **Do, engine:** one signed instruction for each exit, the permit asked for
before anything leaves, waiting while an exit is closed, a stop order looked at before every step, all inputs stored before use. **Do, guard:**
decisions while its database is restored, a refusal whenever it is not reachable, the only program with outside connections.
**Done when:** a payment to another bank leaves once and only once under stops at every step, and
the simulator of the bank receives exactly what the customer confirmed.

### FWA-08 — The person's own emergency stop

**Do:** the app shows a stop as confirmed only after it has checked the order of the watch; the lifting after the
waiting time; schedules continue without paying twice. **Done when:** J-57 and J-83 pass.

### FWA-09 — The watch runs

**Now:** `watch` refuses to start: its own place, its key and the list of staff keys have no source yet. **Do:** start it with the change stream,
the records of guard and gates and the signals; build the 12 pages of the console from its own copy of the kit; report overdue jobs. **Done when:** a planted
false movement is found within the time of the documents, and the console works while every other program is down.

### FWA-10 — Every call has its other side

**Now:** 195 calls are refused with "absent" in `wallet/backend/parts/service/src`: lending 33, cards 28, business 23,
marketplace 23, savings 22, agents 21, merchants 17, transfers 13, payments 11, accounts 4. More stand in
`people`, `identity` and `connector`. `settlement`, `ledger` and `pricing-limits` offer nothing over the network, so
the app cannot show fees or limits. **Do:** one slice for each called module, not for each caller; a new access right is
asked for on one list. **Done when:** no port answers in the place of another part (`ARC-105`), and the suites of the modules run over the network.

### FWA-11 — Events, jobs and messages

**Now:** 280 of 330 events have no receiver; `messages` receives none, so no customer is told anything. **Do:** the rules
and texts of an institution for `messages`; deliveries from the engine and `identity`; one register of all jobs, with an alarm for staff and watch.
**Done when:** a receiver of money is told in the own language within the time of `MSG-013`.

### FWA-12 — Programs at the edge

**Do:** `callback` (answers of banks and networks), `portal`, `business`, and the partner interface with the FAPI 2.0
profile; signed webhooks; the stream to the app that continues after an interruption; files from outside on an address of their own.
**Done when:** [architecture.md §4](../../../wallet/docs/architecture.md) names no program that is missing.

### FWA-13 — Every setting has an effect

**Now:** 67 of 151 keys of a country pack and 50 of 598 settings are read by no program; the lists in
`wallet/registers/readers` hold 314 and 308 names and may only shrink. **Do:** a reader and a test for each; validation that names a
key without effect; the values that a company chooses itself. **Done when:** both lists are empty, and J-73 works without a change of code.

### FWA-14 — Refund after a deception

**Do:** the dispute "tricked" from report to money, shares between institutions, the clearer warnings for people who
asked for care, a contradiction from outside handled by a person. **Done when:** J-56 passes, also with the other institution silent.

### FWA-15 — Payments through networks

**Do:** the data of payer and payee travel with the payment; missing data is treated as the setting says; registers
of reported accounts are asked; structured addresses; the yearly statement of fees and the list of suppliers.
**Done when:** a payment without the required data is stopped before it leaves.

### FWA-16 — Open points of single products

After D-10 and D-11. The payment by a company's own software (`BUS-102`) needs a rule in the guard: a request to `W-GUARD`.

### FWA-17 — Connector programs

**Now:** the frame and simulators exist, but no program reads `pain.002`, `pacs`, `camt.053`, ISO 8583 or MT940, and the
folder `wallet/connectors` does not exist. **Do:** one program for each kind of partner, against a simulator that speaks the real format: bank and
its core, instant payments, card processor, SMS, sanctions lists. **Done when:** each passes the suite of its type; the
connection to a real partner is PRE-10.

### FWA-18 — Papers

**Do:** fonts for each script outside the repository's size limit, the seal with a key for each module, names in place of
references; the pack that an authority needs if an institution fails. **Done when:** a statement in Amharic and in Arabic prints correctly and its seal is checked by an outsider (J-25).

### FWA-19 — Models for staff, places of data

**Do:** a model sees no personal value and can start nothing; before data is written, copied or sent, the table of places is
asked; the officer is told before a permit ends. **Done when:** a store in a country that is not permitted is refused.

### FWA-20 — The same input, the same books

**Do:** all times come from the engine, so that a replayed day is equal in every byte; the shared crates for the phone build as
WebAssembly. **Done when:** a day of 200,000 steps replays without a difference.

### FWA-21 — Procedures

**Now:** `walletctl` creates a cell and proves the ledger. **Do:** the rest of the list in
[recovery.md §6](../../../wallet/docs/recovery.md) and [migration.md](../../../wallet/docs/modules/migration.md), each as a program that checks its own result.
**Done when:** no step of `wallet/docs/instructions.md` says **Open** for want of a program.

### FWA-22 — The wallet app

**Now:** 17 plugins with 158 pages are built and checked, but the app that carries them (`wallet/app/superapp`)
does not exist, and no page has run on a phone. **Do:** the host app with the platform's runtime; sign-in, home, navigation, the plugins; stored data encrypted; pages for
PIN and codes closed while the screen is shared; stop and fraud report within two steps. **Done when:** J-01, J-06, J-12, J-30 and J-57 pass on
an Android phone and an iPhone against the running programs.

### FWA-23 — The app for everyone

**Do:** change of language without restart, right to left, line heights for each script, 200 % text, screen readers, read aloud,
simple mode, light mode; the texts of each service level on the phone; native speakers read the texts in PRE-18. **Done when:** the automatic rules pass on all 158 pages; people test it in ONE-01 and TST-03.

### FWA-24 — Both portals

**Now:** 132 operations pages and 78 business pages work against a stand-in. **Do:** run them against the programs; sign-in with
security keys and by QR code; amounts, lists and files in forms; training mode; wall display; help in every language; the package for support; the rules of each page in a browser test.
**Done when:** each page has run once against the running programs, with its answers and its refusals.

### FWA-25 — The wallet over USSD

**Do:** the menus as a USSD plugin of the platform; the gateway as part `ussd` of the cell; the number from the operator; J-02, J-14, J-28, J-36, J-46.
**Done when:** these journeys pass on the platform's simulator.

### FWA-26 — Releasing and switching off services

**Do:** two approvals and the digest of a plugin before it reaches phones; a rollout that goes back by itself when payments fail; a
service that is off within 10 seconds. **Done when:** a planted bad release goes back without a person.

### RUN-01 — The whole cell with one command

**Now:** `wallet/scripts/cell/up.sh` starts four programs and makes one payment. **Do:** all programs, guard, gates, watch,
both portals and the simulators, first documents for each example country, `make wallet-dev`; the makefile parts for plugins, models and plan are not
included in the root `Makefile` yet. **Done when:** an empty machine reaches a payment made in the portal and in the app with one command.

### RUN-02 — Persons and data for tests

**Do:** a generator with all kinds of persons of `testing.md` §4: customers of each level, a child, a company, agent, merchant, partner, each staff duty; planted marker values that are
searched in every place afterwards. **Done when:** a new set of persons is made with one command, and no real person's data is anywhere.

### RUN-03 — The 83 journeys by machine

**Do:** J-01 to J-83 as programs with the test client of CAS-08; each ends with the check of money, states and messages.
**Done when:** all pass three times in a row on the whole system. This is the condition for calling in the tester.

### RUN-04 — The test system

It runs on the maintainer's computer until a server is there (D-13, parked). **Do:** wallet cell, platform stack, portals, simulators, a mailbox for messages, on one machine with names and
certificates; restart and update with one command; no way out to the internet except the platform's own needs.
**Done when:** Studio, both portals and the app's server answer for the tester and the connected phone, and for nobody else.

### RUN-05 — App builds for the tester

**Do:** an Android package, installed by a link; the stores and the iPhone come with PRE-13; the version shown in the app.
**Done when:** the tester installs without a cable and updates by themselves.

### RUN-06 — Accounts and reset

**Do:** one sheet with every test person, their phone, PIN and role; security keys for the staff accounts; a button that sets
everything back; the simulated clock for cases over days. **Done when:** the tester carries out the first ten cases alone.
