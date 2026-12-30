<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-->

# The last tasks before the end

**F1 to F16 were worked through by 2026-12-30.** What is left, with L1 to L8, stands in the
[readiness plan](../../docs/plans/readiness/README.md); this file stays as the record of what was asked for.

Two sessions finish the wallet system. The **building session** (another account) takes the tasks
F1 to F16 one after the other. The **leading session** joins them, and builds what stands under
"Reserved". State when this was written: 2026-12-29, 2,171 of 2,553 rows built (85 %).

## Rules of the building session

1. Branch `feat/m5-finish`, made from `origin/plux3_cld`. Push only there and to `work/…` branches of
   the helpers. Never `main`, `plux3_cld` or the branch of the lead; no force, no `--no-verify`, no
   pull request, no CI files.
2. Begin with F1 and go on by yourself to the next task. Wait for nobody. A task that is blocked is
   noted, and the next one begins.
3. The lead does not answer in between. Search the documents before every question
   ([conventions](../docs/conventions.md) §7); [W-0027](../docs/adr/w-0027-answers-money-and-products.md)
   answers the old ones. What stays open is refused in the code and stands in
   `wallet/notes/m5-handoff.md` with the places that were read.
4. **Never touch** `wallet/guard`, `wallet/watch`, `wallet/proofs`, the sign-in code of `identity` and
   `staff`, `backend/parts/engine`, `backend/tests/moneyrun`, or anything under "Reserved". Who built the engine and the
   modules does not write the side that checks them (`wallet/AGENTS.md` §4). A need there is one line
   in the hand-off.
5. Who may call an operation, its approval, PIN, keys and sessions are never changed, except where
   W-0027 says so in words. No new library outside [W-0013](../docs/adr/w-0013-dependencies.md).
6. A row becomes `WIP` only when a test that names it proves the whole row. A row of which a part is
   missing stays `SPEC`, with one line in the hand-off. No test is skipped, weakened or repeated until green.
7. At most three helpers at once, type `wallet-builder`, the smaller model, one narrow order each,
   each in a worktree and `target` folder of its own. Read their difference before joining it.
8. After every task: `wallet/scripts/orders/check.sh` for the crates that changed (tests, lints of the
   whole workspace, registers, libraries), the hand-off brought up to date, commit, push, and one
   line to the maintainer: `READY F<n> <commit>`, what is built, what is not. Then the next task.
9. Save tokens: read only the sections a task names, no surveys, no long reports.

## Tasks, in this order

| Task | What is built | Rows | Finished when |
|---|---|---|---|
| **F1 Rest of the money engine** | Shortfall accounts and the recovery of debts, the order in which a chargeback takes money, results that contradict a final state, items of a container carried out one by one, mandates of a company, the notice for a payment that waits long, obligations at closing, reading for whoever has to decide (W-0027 no. 7), the cut-off of the network (no. 15) | `MOV-026`, `031`, `056`, `080`, `081`, `091`, `094`, `103`, `104`; `STL-014`; `TRF-024` | Sums hold under random runs and a stop after each step; `MOV-006` uses the calendar |
| **F2 Rest of the partners and rights** | Bills, airtime and claims from the float (W-0027 no. 1; without the stop button, no. 2), refusals that name fields (no. 14), money reported as fraud by a network, end of all other holders (no. 9), rights and options of a company, direct debits of a collection, papers of a shop | `AGT-081` (part), `AGT-082`; `TRF-004`, `007`, `031`, `083`; `BUS-016`, `019`, `084`, `102`; `MER-100`; `PMT-082`; `CRD-066`; `ACC-044` | Every refusal has a test; equal answers for unknown and hidden numbers |
| **F3 Documents as PDF** | Safety check of `krilla`, `parley` and `qrcode` ([W-0013](../docs/adr/w-0013-dependencies.md) §7), then one renderer in the part `worker` behind a port that signs; receipts, statements, letters, posters, contracts, certificates, batches. Right-to-left text, tagged structure, every script of the text packs. Only a test key signs; the real key service belongs to the lead | what `accounts`, `settlement`, `merchants`, `lending`, `savings`, `business`, `agents` refuse today for want of a renderer | If a library fails its check: record it, stop F3, go to F4 |
| **F4 The modules run as programs** | `backend/parts/service` builds one process for each of `accounts`, `transfers`, `payments`, `cards`, `lending`, `savings`, `agents`, `merchants`, `business`, `marketplace` ([architecture](../docs/architecture.md) §4, row `service`), with real adapters for its ports, its jobs and its events through the outbox. No stand-in in a program: a port without the other side refuses | `ARC-105`–`108` ([W-0028](../docs/adr/w-0028-one-running-system.md), [what is missing](../notes/audit-2.md)); also the edge parts `business`, `portal`, `callback` | Each program starts in a test with sealed connections and answers one operation; the module's own suite passes over the network; every event with a receiver arrives, every job runs, `scripts/loose_ends.py` no longer shows 0 programs |
| **F5 Rows between the modules** | Order [o-cross-1](orders/o-cross-1.md), points 1, 2, 4, 5, 7 and 8, without its points about the watch and the portal's sign-in | `QLT-053`, `SCR-123`, `130`, `133`, `162`; `ARC-080`, `096`, `097`, `102`; then `ARC-016`, `058`, `061`, `062`, `073`, `075`; `MKT-125`; `STF-051`; `SCR-061`, `116`; `PLT-022`; `QLT-043`; `RCV-011` | As in the order; for the others a test that names the row |
| **F6 Pages of the app** | The pages of `scripts/plugins/open_rows.txt` until the list is empty, then the rows about pages. The stop code, PIN and payer code only through the declared functions of the platform | `ACC-024`, `063`, `064`, `065`; `ONB-015`; `PLT-023`; `PMT-023`, `067`, `068`, `069`; `TRF-005`, `009`, `032`, `077`; `TRS-004`, `021`, `077`, `078`; `ARC-104`; `RCH-006`, `010`, `034`, `035`, `037`, `041`, `043`, `044` | `make` check of the plugins green; no word of a person in a page |
| **F7 Portals** | Business and operations portal: open pages, faults and empty answers, comparison of pictures, keyboard, training mode, help for each page | `PRT-012`, `023`, `041`, `042`, `062`, `071`, `072`, `073`, `500`–`583`; `OPS-093`, `110`; `STF-007`; `QLT-045`; `VER-102`. Not `PRT-080`, `081`, `520`–`526`, `581` | Unit, type, lint and end-to-end runs green |
| **F8 USSD menus** | Menus for bills, airtime, merchants, sending, claiming and requests, the question of a warning before the PIN, the end of a session after submission | `PMT-070`; `TRF-080`, `081`; `TRS-047`; `ONB-057` | Against the simulator of the gateway; the PIN itself stays with its gateway |
| **F9 Simulators and end-to-end tests** | One simulator for each contract of [testing](../docs/testing.md) §1 with its conformance suite, then the code E of the rows listed in [m2-handoff](../notes/m2-handoff.md), [m3](../notes/m3-handoff.md), [m4](../notes/m4-handoff.md) | `VER-003`, `021`, `022`, `023`, `032`, `113`; `CNX-075`; `ACC-015` | Every row of the lists has its test or one line why not |
| **F10 Attacks and stops** | [parked.md](../notes/parked.md) line by line, `backend/tools/crash/lacking.txt` until empty, then the entries of [open-findings.md](../notes/open-findings.md) that concern modules of this session | `VER-005`, `070`, `071`, `099`; findings closed | A fault of money or access is corrected at once and named in the hand-off |
| **F11 Journeys, fuzzing, changed code** | Journeys of testing.md §7, fuzzing of every reader outside `proofs` and `guard`, mutation runs of `ledger`, `movement`, `pricing-limits` | `VER-060`, `061`, `062`, `092`, `131`, `132`, `133`, `140` (these crates); `QLT-050` | Results recorded with command and numbers |
| **F12 Local cell and tools** | A whole cell with simulators and portals by one command; `walletctl cell create` and `ledger prove`; one recorded day played again with the same result | `ARC-044`, `092`; `CFG-090`; `LED-064`; `VER-054`, `055` | One command from an empty machine to a payment in the simulator |
| **F13 Every setting has an effect** | Readers for the keys and settings listed in [audit-2](../notes/audit-2.md), laws first; formats, checks, trials and forms for every kind of document; the first documents of `XT` and `XU` | `CFG-113`–`116` | A changed value changes the behaviour in a test, for every key |
| **F14 Deceived customers and more care** | The dispute kind `tricked` from report to refund, claims against other institutions, both sides; the mark for more care | `SUP-093`–`099`; `PTY-109`, `110` | The examples of the rows for `XT` and `XU`; no loss paid twice in random runs |
| **F15 Data for networks and authorities** | Data of payer and payee, register of reported accounts, resolution pack, several banks, check of outside models, suppliers, reports, late data, silent modules at closing | `TRF-084`–`086`; `RSK-111`–`113`; `CNX-113`–`115`; `WAL-093`–`096`; `RPT-060`–`062`; `ONB-081` | Sums equal the ledger; the pack is read by a tool outside the system |
| **F16 Hand-over** | Instructions, end of support, package for help | `QLT-063` (text only), `064`; `OPS-112` | No personal value in the package, shown by a test |

**F13 comes directly after F5** if F6 has not begun; a law without effect weighs more than a page.
Operations, errors, events and settings that the rows of F13 to F16 need are added to the module files
and generated (`docs/interfaces-howto.md`). Who may call them and with which approval follows the nearest
existing operation; where none fits, it is refused and stands in the hand-off.

The four products approved in [W-0028](../docs/adr/w-0028-one-running-system.md) have no rows yet and are not
built by this session.

After F16: finish what the hand-off lists as left out, oldest first. Then write the last hand-off and stop.

## Reserved for the leading session

The most critical work. It is done at the end, on top of F1 to F16.

| No. | Work | Rows |
|---|---|---|
| L1 | A customer registers a phone, signs in and sets a PIN through the real programs (`work/frame-22`, CR-0013 with a simulator, point 6 of "Code after W-0026"); how a session counts as fresh | `IDN-001`, `011`, `024`; `PRF-021`; `TRF-033`; `PLT-010`, `073`, `076`–`078` |
| L2 | The list of confirmable changes in `wallet/proofs` equal to all declarations (W-0027 no. 6), an act for `fee`, approvals over the network, linking of a bank account, sign-in to the business portal, rights that end at once; one table of signatures for portals and `staff`; the network address set at the edge | `STF-062`; `SCR-173`; `ACC-011`; `BUS-110`; `SCR-090`, `094`; `PRT-520`–`526` |
| L3 | `settlement` in the program `engine`; money that leaves: instruction, permit, gate and bank through the real programs, with a stop at every step; staff see every proof; the engine's database role cannot invent facts | `MOV-095`, `111`–`120`; `CNX-006`; `GRD-052`, `053` |
| L4 | The person lifts the own stop; a renewed key ceremony makes administrators again; the PIN service stops ceremony keys as the guard does | `TRS-013`, `020`; `GRD-018`; `STF-061` |
| L5 | Independent money model and random runs (`work/model-1`), formal model of the guard | `VER-040`–`046`; `GRD-054` |
| L6 | Intruders in every part, attack programs, console while the cell is stopped | `BRC-001`, `003`, `004`, `008`, `010`, `011`; `VER-096`–`098`; `RCV-013`; `SCR-131`; `PRT-080`, `081`, `581`; `UIX-060`; `SCR-070`, `071` |
| L7 | Register of keys, key service and document key | `SCR-022`, `031`–`033`, `035`, `037`, `038`, `122`, `172` |
| L8 | Independent reviews of every module, then `DONE`; the remaining questions of W-0027; join, last test of everything, request to merge into `main` when the maintainer says so | `VER-154`; `MOV-043`; `GRD-040`, `044`; `VER-124`; `BRC-005`; `DLV-005`, `015`; all |

## What no session can finish by writing code

About 130 rows need real servers, load on the reference installation, drills, custodians, real phones,
a bank or outside testers ([audit-1.md](../notes/audit-1.md), "Missing"). They stay `SPEC`.
