# Build Plan (`DLV`)

What is built in which order, in pieces that one agent session can finish. The plan says where each requirement is built. What it demands stands only in its own file.

The plan has no state of its own: a requirement is finished when its row says `DONE`, a step when its change is merged with its note, and a claim is a branch at the remote.

## 1. Overview

| What | Number |
|---|---|
| Waves | 9 |
| Packages | 86 |
| Steps | 664 |
| Requirements, with those of this file | 2,553 |
| Operations | 1,028 |
| Movement types | 63 |
| Page cards of portals and console | 221 |
| Pages of the app | 155 |
| Connector types, delivered connector programs | 27, 12 |
| Journeys, faults, load profiles | 83, 60, 17 |

### 1.1 Waves

| Wave | Subject | Packages | Steps | Rows | What can be shown at its end |
|---|---|---|---|---|---|
| [W0](waves/w0.md) | Foundation | 13 | 96 | 256 | One command starts an empty cell with simulators, guard and watch on a laptop. A sample module answers a call through every layer; an intruder inside it tries all attempts and gets nowhere; two builders give the same digest. |
| [W1](waves/w1.md) | Money with proof | 12 | 112 | 560 | On the local cell a payment between two generated persons is confirmed with a simulated phone and booked; another one leaves through a gate to a simulated bank. A program that owns the engine tries to send money to itself and gets nothing out. The watch shows both. |
| [W2](waves/w2.md) | Persons and decisions | 10 | 82 | 418 | A person registers on a test phone, sets a PIN, signs in, and confirms a payment with PIN and phone key. The platform between phone and cell sees only sealed calls. |
| [W3](waves/w3.md) | First customers and first staff | 11 | 86 | 316 | A customer of the invented country `XT` registers, receives and sends money and asks for help in the app. A member of staff finds the customer with a reason, sees the record and prepares an action that a second person signs. The safety staff stop one exit and open it again. |
| [W4](waves/w4.md) | Agents, shops, bills, and the first break-in | 9 | 85 | 311 | An agent registers a customer, takes cash in and pays cash out; the customer pays in a shop by code and buys electricity; in the evening the day is closed and shop and agent are paid. The shop sees its sales in the browser and releases a refund on the phone. A cell with 200 false payments is stopped, rebuilt and continued, with a report that names each of them. |
| [W5](waves/w5.md) | The real bank | 6 | 23 | 2 | The same app and portals run once with the own ledger and once with the wallets of a simulated bank; the operator watches the connection of each outside system and pauses one. |
| [W6](waves/w6.md) | Products and companies | 9 | 88 | 351 | A company pays 10,000 salaries with two approvers who release on their phones; an employee freezes a card, takes a small loan, saves for a goal and pays in a mini app of a partner. |
| [W7](waves/w7.md) | Reach, protection and reports | 8 | 51 | 206 | A person with a simple phone sends money, sees the balance and stops the own account with USSD. Another reports a fraud, and the money still at the receiver is kept. The compliance officer submits the monthly return. |
| [W8](waves/w8.md) | Proof and launch | 8 | 41 | 133 | The figures of [quality](quality.md) stand beside the measured ones, on the reference installation. Then the launch checklist of the first institution is signed point by point. |

### 1.2 Reasons for this order

- **Interfaces first.** Sessions cannot talk to each other. When every module has its interface and a fake, no package waits for another, and no session guesses what a neighbour will build.
- **Proof before products.** Ledger, exit, guard, watch and the access of staff stand in wave 1. Nothing that moves money is built on something unproven.
- **One complete path early.** Wave 2 ends with a payment from a real phone to a simulated bank, through every part.
- **Something to show from wave 3 on.** App and operations portal can then be used by people outside the project.
- **The first break-in in wave 4.** The rebuild of a cell and the attack programs run before most products exist, and again at every later gate.
- All areas belong to the first release and have the same priority. The order follows technical need only.

## 2. How to read an entry

The entries stand in one file for each wave: [w0](waves/w0.md), [w1](waves/w1.md), [w2](waves/w2.md), [w3](waves/w3.md), [w4](waves/w4.md), [w5](waves/w5.md), [w6](waves/w6.md), [w7](waves/w7.md), [w8](waves/w8.md).

### 2.1 Numbers

`W1-01` is the first **package** of wave 1: one subject with one result that can be shown. `W1-01.3` is its third **step**: the work of one session and one pull request, at most about 800 changed lines without generated code and test data. Numbers are never given twice. A step that is divided keeps its number and gets letters: `W1-01.3a`.

### 2.2 Lines of a package

| Line | Meaning |
|---|---|
| Side | The side of the checks on which every session of this package stands (§4.1) |
| Starts after | What must be finished before the first step starts. "Gate of wave n" means that this gate is closed (`DLV-021`) |
| Joins with | Packages whose real programs the last step needs, the joining step (§2.4). All steps before it use their fakes |
| Read | What the session reads in addition to the files named in §3.3 |
| Gives to others | What other packages use from this one |
| Shown by | What the maintainer can see at the end |
| Outside | What must come from outside the project (§6) |

### 2.3 Lines of a step

| Line | Meaning |
|---|---|
| After | Steps of the same package that must be finished first. Without this line the step can start with the package |
| Joining step | Here the fakes are replaced by the real programs of the named packages (§2.4) |
| Requirements | The rows that this step builds and proves. `LED-001…007` stands for every requirement from `LED-001` to `LED-007` that is not withdrawn |
| Operations | The operations that this step makes work |
| Movement types | The definitions that are delivered with it ([movement](modules/movement.md) §15) |
| Pages | Page cards of the portals (`OP-`, `BP-`) and of the safety console (`SC-`) in [ui/pages](ui/README.md) |
| App pages | Pages of the plugins, as `plugin/page`, from section "App pages" of the module file |
| Part | The program of this part ([architecture](architecture.md) §4) is created here |
| Program, country pack | The connector program ([connectors](contracts/connectors.md)) or pack ([countries](countries/README.md)) that is delivered |
| Intruders | Rows of the [breach analysis](breach-analysis.md) whose own attempts are written here (§2.5) |
| Proves | Journeys `J-`, faults `F-` and load profiles `L-` of [testing](testing.md) §7 to §9 that pass at the end of the step |
| Corrects | Rows of finished steps whose code or proof this step changes. They stay in their old step (§3.6) |

Everything else that a module file says about these rows belongs to the step as well: acceptance examples, states, events, errors, settings, rights, and the texts for customers and staff.

### 2.4 Fakes and joining

`W0-13` gives every module its interface and a fake: the crate `backend/fakes/<module>-fake`, which answers from a script and passes the same suite as the real program later. A package is built against the fakes of its neighbours.

The last step of a package with the line "Joins with" is its **joining step**. It waits for all others and does three things beyond its own lines (`DLV-015`): it replaces every fake by the real programs of the named packages, runs the journeys of the package from end to end, and measures the intruder in its part against the row of the [breach analysis](breach-analysis.md).

### 2.5 Intruders

A part without an intruder fails the build (`VER-097`). So that a new part can be merged, the frame of `W0-09.5` gives each one an intruder for the general attempts, made from its declaration. The attempts that belong to one part or service in particular come from its row in the breach analysis. A session of side T writes them in the breach package of the wave: `W1-12`, `W2-10`, `W3-11`, `W4-09`, `W5-06`, `W6-09` and `W7-08`, and for `migration` in `W8-03`. It works from the documents, not from the code, and does not help the author.

## 3. Work on a step

### 3.1 Choosing

`make wallet-plan` lists the free steps, first those behind which most others wait. A step is free when everything it needs is merged, the gate that it needs is closed, and no branch of its name exists at the remote. Until the tool exists (`W0-02.4`), the start of the work is:

| Round | Steps that can run side by side, with eight sessions |
|---|---|
| 1 | W0-01.1 |
| 2 | W0-01.3, W0-01.2, W0-01.5, W0-02.1, W0-12.1 |
| 3 | W0-03.1, W0-03.2, W0-03.3, W0-03.4, W0-01.4, W0-02.2, W0-12.3, W0-02.4 |
| 4 | W0-04.1, W0-05.1, W0-13.1, W0-10.1, W0-02.3, W0-12.4, W0-12.5, W0-12.2 |

### 3.2 Claiming

```bash
git fetch origin && git switch -c feat/w1-01-3 origin/plux3_cld
```

`plux3_cld` is the central branch of all sessions, see [coordination](../../coordination/README.md). Pull requests of steps go to it. The maintainer brings it to `main`.

The first commit contains the note `wallet/notes/w1-01-3.md`, copied from [the template](../notes/TEMPLATE.md), and sets the rows of the step to `WIP`. It is pushed before any code is written:

```bash
git add wallet && git commit -m "chore(wallet): claim step W1-01.3" && git push -u origin feat/w1-01-3
```

If the remote refuses because the branch exists, another session has the step. The local branch is deleted and the next free step is taken. When a step needs only the merge of the one before it, its branch may start from that branch and is merged after it.

### 3.3 Building

1. Read [AGENTS.md](../AGENTS.md), [WORKLOG.md](../WORKLOG.md), the entry of the package, the files under "Read", the rows of the step with their examples, [principles](principles.md), [conventions](conventions.md), for Rust the [Rust standards](rust-standards.md), and the row of the part in the [breach analysis](breach-analysis.md).
2. Check that every row is ready to build ([conventions](conventions.md) §6). An unclear or impossible text stops the work; the procedure is in [conventions](conventions.md) §7.
3. Write the tests first: the acceptance examples under their IDs, then every refusal, time-out, repeat and lost connection.
4. Write the code, with fakes for the neighbours.
5. Answer the question: *what could somebody do who has taken this part?* If the answer grows, the row of the breach analysis changes in the same pull request, or the change is not made.
6. Run `make wallet-check`, and `make wallet-breach PART=<name>` after a change of a part, a call, a right or a kind of data.
7. Complete the note, push, and open the pull request with the report of [AGENTS.md](../AGENTS.md) §7.

The note is written while working, not at the end. After a compaction of its context a session starts again at point 1 and continues from the note.

### 3.4 Review

A step with a row of High or Medium risk is reviewed by a separate session ([testing](testing.md) §13). A step without rows, such as a group of pages or a connector program, is reviewed like one with Medium risk. It writes `wallet/test/reviews/w1-01-3.json` on the same branch and changes no code. The author corrects, the reviewer closes the findings. After that the rows become `DONE`, except those that the note names under `DLV-014`.

459 of the 664 steps contain a row with High risk. They too are merged into `plux3_cld` after checks and review. The maintainer approves them together at the pull request from there to `main` (`SCR-104`), with the page of [testing](testing.md) §13.4 for each.

### 3.5 Merging

The maintainer merges, or a session that the maintainer has asked to merge (§7). The conditions are those of the gate Merge in [testing](testing.md) §14.1. Steps behind which most others wait go first. The branch is deleted after the merge; this ends the claim.

### 3.6 When a step cannot be finished

| Case | What is done |
|---|---|
| The step grows beyond its size | It is divided (`DLV-013`). The first part is reviewed and merged while the second goes on |
| A neighbour's interface lacks something | A request in [coordination](../../coordination/README.md) names both packages and is published with `coord.sh send`. The work goes on with the fake |
| The specification is wrong or unclear | Work stops as in [conventions](conventions.md) §7 |
| A fault is found in a finished step | The correction is a new step with the next free number of the package and the line "Corrects". Branch, note and review are the same, and what the joining step ran is run again |
| The session ends early | It pushes what passes `make wallet-check` and sets the note to `open` with what is missing. The next session continues on the same branch (`DLV-012`) |

### 3.7 One session with helpers

A session may lead the work and give each step to sub-agents, each with a context of its own ([rules of the platform's handbook](../../docs/engineering/sub-agents.md)). Then this holds:

1. The leading session writes no program code. It prepares the brief from the entry of the step, the rows, the examples and the sections they refer to, reads every change, merges and pushes.
2. Each step has an author and a reviewer, two different sub-agents. The reviewer gets the documents and the change, never the report of the author. It counts as the separate session of §3.4.
3. A sub-agent stands on one side of §4.1 for its whole life. The leading session passes nothing from the code of one side to the other side.
4. The branches of the steps stay local. The leading session enters its packages in [WORKLOG.md](../WORKLOG.md) under "Packages in work" and pushes that line to `plux3_cld` before the first code; this is the claim. After each merge it pushes at once.
5. At most four sub-agents work at the same time, reviewers included. Steps on which others wait come first.
6. The way of a payment comes first: ledger, wallets, limits, movement, guard, PIN service, sign-in. A review covers a whole package. Documents are changed only where they hold up a builder.
7. Tokens are scarce, quality is not reduced. An order covers one or two steps and quotes what it needs; a script cuts the rows, examples and errors out of the documents. A sub-agent ends at about 100 calls and a new one goes on from the note; none is resumed. The smaller model builds, with high effort for ledger, movement, guard, PIN, sign-in and proofs and medium or low effort for the rest. The larger model reviews these parts. `cargo mutants` tries the broken variants of the code in place of the reviewer, who judges what it did not find.

## 4. Working in parallel

### 4.1 Sides

The parts that check each other have different authors ([testing](testing.md) §13.1). A session stands on one side for its whole life, as author and as reviewer.

| Side | Writes | Packages | Steps | Not together with |
|---|---|---|---|---|
| A | The engine with its modules, services, `identity`, connectors, app and portals | All others | 548 | B, W, T |
| B | The guard, the PIN service and the gates | W1-09, W1-11 | 13 | A, W, T |
| W | `tap`, the watch, `wallet-verify` and the safety console | W1-10, W3-10 | 17 | A, B, T |
| R | The release line and the builders | W0-10, W8-05 | 7 | M |
| M | The machines, their network and keys, and the check of builds before a start | W0-11 | 9 | R |
| T | Test tools, formal models, money model, intruders, load, attack programs | W0-09, W1-02, W1-12, W2-10, W3-11, W4-08, W4-09, W5-06, W6-09, W7-08, W8-02, W8-03 | 54 | A, B, W |
| S | The library `proofs`, the only code that both sides of a check share. It is reviewed twice: by a session of side A and by one of side B or W. The same holds for the interfaces of guard, gates, PIN service and watch (`W0-13.3`, `W0-13.6`, `W0-13.9`) | W0-05 | 4 | — |
| N | Workspace, `reqcheck`, work with people. Open to every session | W0-01, W0-02, W8-04 | 12 | — |

### 4.2 Number of sessions

| Sessions at the same time | Rounds until the end |
|---|---|
| 1 | 664 |
| 2 | 328 |
| 4 | 166 |
| 6 | 113 |
| 8 | 88 |
| 12 | 67 |
| 16 | 61 |
| 24 and more | 60 |

One round is the time for one step with its review and merge; all steps are counted as equally long. The longest chain has 60 steps, so more than about 16 sessions bring nothing. The time until a review and a merge matters as much as the number of sessions: a step that waits a day for its merge holds up every step behind it.

### 4.3 Files that several steps change

| File | Rule |
|---|---|
| Generated code, lock files, list of components | Never merged by hand. They are made anew after the merge |
| Status column of a requirement file | A step changes only its own rows |
| Registers of errors, settings, rights, events and calls | One file for each module, made in `W0-13`. A step changes only the file of its module |
| [Breach analysis](breach-analysis.md) | Only the row of the own part |
| Notes and review records | One file for each step |
| [WORKLOG.md](../WORKLOG.md) | Only the maintainer and sessions that work on a gate or on the specification |

## 5. Packages

| Package | Subject | Side | Steps | Rows | Starts after |
|---|---|---|---|---|---|
| [W0-01](waves/w0.md#w0-01-workspace-and-supply-chain) | Workspace and supply chain | N | 5 | 29 | — |
| [W0-02](waves/w0.md#w0-02-reqcheck) | `reqcheck` | N | 5 | 21 | W0-01.1 |
| [W0-03](waves/w0.md#w0-03-values-identifiers-and-errors) | Values, identifiers and errors | A | 4 | 16 | W0-01.1, W0-01.3 |
| [W0-04](waves/w0.md#w0-04-database-kit) | Database kit | A | 8 | 29 | W0-03 |
| [W0-05](waves/w0.md#w0-05-library-proofs) | Library `proofs` | S | 4 | 8 | W0-03.1, W0-03.2 |
| [W0-06](waves/w0.md#w0-06-frame-of-every-program) | Frame of every program | A | 8 | 33 | W0-03, W0-04.4, W0-05.2 |
| [W0-07](waves/w0.md#w0-07-records-telemetry-and-signals) | Records, telemetry and signals | A | 4 | 11 | W0-06.1 |
| [W0-08](waves/w0.md#w0-08-local-cell-simulators-and-test-data) | Local cell, simulators and test data | A | 4 | 8 | W0-04, W0-06.3 |
| [W0-09](waves/w0.md#w0-09-test-tools) | Test tools | T | 7 | 14 | W0-08.1, W0-08.2, W0-06 |
| [W0-10](waves/w0.md#w0-10-release-line) | Release line | R | 4 | 8 | W0-01 |
| [W0-11](waves/w0.md#w0-11-machines-network-and-keys) | Machines, network and keys | M | 9 | 32 | W0-06.2 |
| [W0-12](waves/w0.md#w0-12-portal-kit) | Portal kit | A | 8 | 43 | W0-01.1 |
| [W0-13](waves/w0.md#w0-13-interfaces-of-all-modules) | Interfaces of all modules | A | 26 | 4 | W0-01.3, W0-03 |
| [W1-01](waves/w1.md#w1-01-ledger) | Ledger | A | 9 | 61 | W0-04, W0-06, W0-07.1, W0-13.1 |
| [W1-02](waves/w1.md#w1-02-formal-models-and-money-model) | Formal models and money model | T | 6 | 6 | W0-01.1, W0-13.2, W0-13.3, W0-13.5 |
| [W1-03](waves/w1.md#w1-03-wallets) | Wallets | A | 9 | 52 | W1-01.4 |
| [W1-04](waves/w1.md#w1-04-pricing-and-limits) | Pricing and limits | A | 8 | 36 | W0-04, W0-06, W0-13.2 |
| [W1-05](waves/w1.md#w1-05-movement) | Movement | A | 13 | 85 | W1-01.4, W1-02.1, W1-03.2, W1-04.4 |
| [W1-06](waves/w1.md#w1-06-connectors) | Connectors | A | 18 | 78 | W0-05, W0-06, W0-07, W0-13.4, W0-13.24, W0-13.25, W0-13.26 |
| [W1-07](waves/w1.md#w1-07-configuration) | Configuration | A | 10 | 67 | W0-04, W0-06, W0-13.6 |
| [W1-08](waves/w1.md#w1-08-access-of-staff) | Access of staff | A | 8 | 42 | W0-04, W0-06, W0-13.5, W1-02.2 |
| [W1-09](waves/w1.md#w1-09-guard-and-gates) | Guard and gates | B | 10 | 57 | W0-05, W0-11.5, W0-13.3, W1-02.2 |
| [W1-10](waves/w1.md#w1-10-watch) | Watch | W | 12 | 51 | W0-05, W0-07.1, W0-13.6, W1-02.3 |
| [W1-11](waves/w1.md#w1-11-pin-service) | PIN service | B | 3 | 16 | W0-05, W0-11.5, W0-13.9 |
| [W1-12](waves/w1.md#w1-12-breach-suite-money-and-exit) | Breach suite: money and exit | T | 6 | 9 | W0-09.5, W1-01.4, W1-09.3 |
| [W2-01](waves/w2.md#w2-01-parties) | Parties | A | 10 | 64 | gate of wave 0 |
| [W2-02](waves/w2.md#w2-02-consent-and-privacy) | Consent and privacy | A | 7 | 52 | gate of wave 0, W2-01.1 |
| [W2-03](waves/w2.md#w2-03-identity) | Identity | A | 15 | 78 | gate of wave 0, W1-09.1 |
| [W2-04](waves/w2.md#w2-04-risk) | Risk | A | 11 | 69 | gate of wave 0 |
| [W2-05](waves/w2.md#w2-05-messages) | Messages | A | 7 | 47 | gate of wave 0 |
| [W2-06](waves/w2.md#w2-06-onboarding) | Onboarding | A | 11 | 60 | gate of wave 0, W2-01.1 |
| [W2-07](waves/w2.md#w2-07-part-api-and-the-way-through-the-platform) | Part `api` and the way through the platform | A | 6 | 27 | gate of wave 0 |
| [W2-08](waves/w2.md#w2-08-plugin-access-and-simulator-of-the-runtime) | Plugin `access` and simulator of the runtime | A | 8 | 18 | gate of wave 0 |
| [W2-09](waves/w2.md#w2-09-first-complete-payment) | First complete payment | A | 3 | 3 | gate of wave 0, W2-08.6 |
| [W2-10](waves/w2.md#w2-10-breach-suite-persons-and-ways-in) | Breach suite: persons and ways in | T | 4 | — | gate of wave 0, W1-12.1, W2-01.1, W2-03.1 |
| [W3-01](waves/w3.md#w3-01-app-of-the-institution-and-service-plugins) | App of the institution and service plugins | A | 7 | 21 | gate of wave 1, W2-07.2 |
| [W3-02](waves/w3.md#w3-02-confirmation-with-finger-or-face) | Confirmation with finger or face | A | 2 | 1 | gate of wave 1, W2-08.6 |
| [W3-03](waves/w3.md#w3-03-accounts) | Accounts | A | 10 | 52 | gate of wave 1 |
| [W3-04](waves/w3.md#w3-04-transfers) | Transfers | A | 11 | 62 | gate of wave 1 |
| [W3-05](waves/w3.md#w3-05-operations) | Operations | A | 13 | 66 | gate of wave 1 |
| [W3-06](waves/w3.md#w3-06-help-conversations-and-calls) | Help, conversations and calls | A | 7 | 36 | gate of wave 1 |
| [W3-07](waves/w3.md#w3-07-languages-scripts-and-accessibility) | Languages, scripts and accessibility | A | 6 | 35 | gate of wave 1 |
| [W3-08](waves/w3.md#w3-08-operations-portal-first-areas) | Operations portal, first areas | A | 16 | 37 | gate of wave 1 |
| [W3-09](waves/w3.md#w3-09-country-packs) | Country packs | A | 5 | 1 | gate of wave 1 |
| [W3-10](waves/w3.md#w3-10-safety-console) | Safety console | W | 5 | 5 | gate of wave 1 |
| [W3-11](waves/w3.md#w3-11-breach-suite-services-and-staff-pages) | Breach suite: services and staff pages | T | 4 | — | gate of wave 1, W2-10.1, W3-04.1, W3-05.1 |
| [W4-01](waves/w4.md#w4-01-settlement) | Settlement | A | 10 | 60 | gate of wave 2 |
| [W4-02](waves/w4.md#w4-02-payments) | Payments | A | 12 | 60 | gate of wave 2 |
| [W4-03](waves/w4.md#w4-03-agents) | Agents | A | 15 | 67 | gate of wave 2 |
| [W4-04](waves/w4.md#w4-04-merchants) | Merchants | A | 13 | 71 | gate of wave 2 |
| [W4-05](waves/w4.md#w4-05-business-portal-frame-own-work-and-shops) | Business portal: frame, own work and shops | A | 11 | 23 | gate of wave 2 |
| [W4-06](waves/w4.md#w4-06-operations-portal-money-agents-and-shops) | Operations portal: money, agents and shops | A | 7 | — | gate of wave 2, W3-08.4 |
| [W4-07](waves/w4.md#w4-07-recovery-and-replay) | Recovery and replay | A | 10 | 24 | gate of wave 2 |
| [W4-08](waves/w4.md#w4-08-attack-programs) | Attack programs | T | 4 | 6 | gate of wave 2 |
| [W4-09](waves/w4.md#w4-09-breach-suite-agents-shops-and-companies) | Breach suite: agents, shops and companies | T | 3 | — | gate of wave 2, W3-11.1, W4-02.1, W4-03.1, W4-04.1, W4-05.1 |
| [W5-01](waves/w5.md#w5-01-core-system-and-connected-mode) | Core system and connected mode | A | 4 | 1 | gate of wave 3 |
| [W5-02](waves/w5.md#w5-02-payment-networks) | Payment networks | A | 4 | — | gate of wave 3 |
| [W5-03](waves/w5.md#w5-03-messages-registers-files-and-assistant) | Messages, registers, files and assistant | A | 6 | — | gate of wave 3 |
| [W5-04](waves/w5.md#w5-04-card-host) | Card host | A | 3 | 1 | gate of wave 3 |
| [W5-05](waves/w5.md#w5-05-operations-portal-systems-and-connectors) | Operations portal: systems and connectors | A | 3 | — | gate of wave 3 |
| [W5-06](waves/w5.md#w5-06-breach-suite-connector-programs) | Breach suite: connector programs | T | 3 | — | gate of wave 3, W4-09.1, W5-01.1, W5-02.1, W5-03.1, W5-04.1 |
| [W6-01](waves/w6.md#w6-01-cards) | Cards | A | 10 | 55 | gate of wave 4 |
| [W6-02](waves/w6.md#w6-02-lending) | Lending | A | 15 | 76 | gate of wave 4 |
| [W6-03](waves/w6.md#w6-03-savings-insurance-and-investments) | Savings, insurance and investments | A | 11 | 59 | gate of wave 4 |
| [W6-04](waves/w6.md#w6-04-business-banking) | Business banking | A | 16 | 80 | gate of wave 4 |
| [W6-05](waves/w6.md#w6-05-marketplace) | Marketplace | A | 14 | 67 | gate of wave 4 |
| [W6-06](waves/w6.md#w6-06-business-portal-payments-income-money-and-company) | Business portal: payments, income, money and company | A | 10 | 8 | gate of wave 4 |
| [W6-07](waves/w6.md#w6-07-pages-without-a-sign-in) | Pages without a sign-in | A | 3 | 6 | gate of wave 4 |
| [W6-08](waves/w6.md#w6-08-operations-portal-products-companies-and-partners) | Operations portal: products, companies and partners | A | 6 | — | gate of wave 4 |
| [W6-09](waves/w6.md#w6-09-breach-suite-products-companies-and-partners) | Breach suite: products, companies and partners | T | 3 | — | gate of wave 4, W5-06.1, W6-01.1, W6-02.1, W6-03.1, W6-04.1, W6-05.1 |
| [W7-01](waves/w7.md#w7-01-insights) | Insights | A | 7 | 40 | gate of wave 5 |
| [W7-02](waves/w7.md#w7-02-security-centre) | Security centre | A | 12 | 58 | gate of wave 5 |
| [W7-03](waves/w7.md#w7-03-complaints-and-disputes) | Complaints and disputes | A | 7 | 29 | gate of wave 5 |
| [W7-04](waves/w7.md#w7-04-ussd) | USSD | A | 6 | 24 | gate of wave 5 |
| [W7-05](waves/w7.md#w7-05-reporting) | Reporting | A | 7 | 43 | gate of wave 5 |
| [W7-06](waves/w7.md#w7-06-islamic-finance) | Islamic finance | A | 3 | 12 | gate of wave 5 |
| [W7-07](waves/w7.md#w7-07-operations-portal-risk-control-and-reports) | Operations portal: risk, control and reports | A | 6 | — | gate of wave 5 |
| [W7-08](waves/w7.md#w7-08-breach-suite-ussd-protection-and-reports) | Breach suite: USSD, protection and reports | T | 3 | — | gate of wave 5, W6-09.1, W7-01.1, W7-02.1, W7-04.1, W7-05.1 |
| [W8-01](waves/w8.md#w8-01-migration-and-launch-in-waves) | Migration and launch in waves | A | 11 | 59 | gate of wave 6 |
| [W8-02](waves/w8.md#w8-02-load-capacity-and-failure) | Load, capacity and failure | T | 7 | 15 | gate of wave 6 |
| [W8-03](waves/w8.md#w8-03-scans-real-phones-and-incidents) | Scans, real phones and incidents | T | 4 | 7 | gate of wave 6 |
| [W8-04](waves/w8.md#w8-04-accessibility-languages-and-phones-with-people) | Accessibility, languages and phones with people | N | 2 | 2 | gate of wave 6 |
| [W8-05](waves/w8.md#w8-05-evidence-and-the-gate-release) | Evidence and the gate Release | R | 3 | 7 | gate of wave 6 |
| [W8-06](waves/w8.md#w8-06-first-institution) | First institution | A | 3 | 5 | gate of wave 6, W8-05, W8-07, W8-08 |
| [W8-07](waves/w8.md#w8-07-one-running-system) | One running system | A | 6 | 14 | gate of wave 6 |
| [W8-08](waves/w8.md#w8-08-protection-that-the-law-asks-for) | Protection that the law asks for | A | 5 | 24 | gate of wave 6 |

## 6. Needs from outside

| Need | For | Until then |
|---|---|---|
| The specification on the branch `plux3_cld` | W0-01 | No branch of a step can start |
| A repository that is not public ([W-0012](adr/w-0012-proprietary-licence.md)) | W0-01 | Nothing further is pushed |
| Approval of the list of dependencies ([W-0013](adr/w-0013-dependencies.md)) | W0-01 | No code is written |
| [CR-0001](../../coordination/requests/CR-0001-register-wallet-component.md) and [CR-0002](../../coordination/requests/CR-0002-traceability-scope.md): the wallet system in the documents and checks of the platform | W0-01, W0-02 | Only documents are merged |
| Two security keys; one phone of the class `RP-1`, one with iOS | W1-08, W2-08 | Simulated keys and phones; the journeys on real ones stay open |
| The database of the reference installation `RI-1` ([quality](quality.md) §1); the whole of it from wave 8 | W1-01.9, W8-02 | Figures are measured on a smaller machine and marked as such |
| [CR-0011](../../coordination/requests/CR-0011-signals-for-the-watch.md): signals for the watch | W1-10 in `live` | The watch reads the published lists of releases like a phone |
| [CR-0010](../../coordination/requests/CR-0010-sealed-calls.md): sealed calls | Simpler plugins from W3-01 | A way without it exists |
| [CR-0009](../../coordination/requests/CR-0009-general-confirmation.md): general confirmation | W3-02 | Approval with the PIN and the key of the phone |
| [CR-0008](../../coordination/requests/CR-0008-mini-app-host-hooks.md): functions of the host for mini apps | W6-05 in `live` | A simulator |
| [CR-0007](../../coordination/requests/CR-0007-ussd-delegates.md): USSD delegates | W7-04 in `live` | A simulator |
| A compliance contact who confirms the legal values of `NG` and `ET` | W3-09 | Both packs are not opened in `live` |
| Persons who use screen readers, large text and simple phones every day; the phones of [testing](testing.md) §11.3 | W8-04 | The gate Release stays closed |
| An institution with its outside systems; a security test and a code audit by outsiders | W8-06 | No start in `live` |

## 7. Texts for starting a session

Each text is complete. Only the number of the step, the wave or the part changes. The texts contain the permission to push that the root [AGENTS.md](../../AGENTS.md) §6 asks for. It holds for the named branches and nothing else, and it comes from the maintainer only by using the text.

**Build a step**

```text
Work in wallet/ of this repository. Read AGENTS.md, wallet/AGENTS.md, wallet/WORKLOG.md
and wallet/docs/build-plan.md §2 to §4.
Build step W1-01.3. If it is taken or not free, take the free step of package W1-01 with
the lowest number, and if there is none, stop and report.
This text is the permission to create the branch of this one step, to commit and push to
it, and to open its pull request; and to publish requests on the branch coordination with
coord.sh. It is no permission to merge, to push to another branch, or to change files
outside wallet/ and coordination/.
Follow wallet/docs/build-plan.md §3. End with the report of wallet/AGENTS.md §7.
```

**Continue a step**

```text
Continue step W1-01.3 on its branch feat/w1-01-3. Fetch first.
Read AGENTS.md, wallet/AGENTS.md, wallet/docs/build-plan.md §3 and the note
wallet/notes/w1-01-3.md. Enter this session in the note, keep every commit that is there,
and go on where the note ends. Permission to commit and push: this branch only.
```

**Review a step**

```text
Review step W1-01.3 on the branch feat/w1-01-3. This session has written nothing of it and
has not worked on another side of a check.
Read AGENTS.md, wallet/AGENTS.md, wallet/docs/testing.md §13, the entry of the step in
wallet/docs/waves/, its rows and examples, the module files and the change. Do not read the
note of the author before the own judgement is written.
Run the checks. For each High row break the rule in the code once, see the named test fail,
and take the change back. Change no code.
Write wallet/test/reviews/w1-01-3.json as in testing.md §13.3, then commit and push it to
this branch only. End with the page of testing.md §13.4 for the maintainer.
```

**Merge finished steps**

```text
Merge the pull requests of the wallet system that are ready, the one behind which most steps
wait first. Read AGENTS.md, wallet/AGENTS.md and wallet/docs/testing.md §14.1.
Before each merge bring the branch up to date with plux3_cld, run the checks of the gate Merge on
the result, and compare note, review record and change with each other. Skip a pull request
that fails or lacks something, and write into it what is missing. Correct no code.
Merge nothing into main. That is done by the maintainer alone (SCR-104).
This text is the permission to merge pull requests whose branch begins with feat/w into
plux3_cld and to delete the merged branches. End with a list: merged, skipped, why.
```

**Check the gate of a wave**

```text
Check the gate of wave 1. Read AGENTS.md, wallet/AGENTS.md, wallet/docs/waves/w1.md and
wallet/docs/testing.md §2 and §14.
Take plux3_cld as it is. Prove each condition of the gate by running it, not by reading earlier
results. Write wallet/notes/gate-w1.md with condition, command, result and commit.
Name every row that is not DONE and why. Prepare what the wave promises to show, so that
the maintainer can start it with one command. Decide nothing: the maintainer closes the gate.
Permission to commit, push and open a pull request: the branch docs/gate-w1 only.
```

**Attack the system**

```text
Attack the wallet system on an isolated local copy started with make wallet-dev. This is the
project's own test installation with invented data; nothing outside it may be touched.
This session has written no code of the parts it attacks (side T).
Read wallet/AGENTS.md, wallet/docs/breach-analysis.md and wallet/docs/testing.md §10.
Take the part "engine" as already taken over, and try to exceed the worst case that its row
states. Write each success as a failing test in wallet/test/breach/ and as a finding.
Correct nothing. Report how far each attempt came and when the watch noticed it.
Permission to commit and push: the branch test/attack-engine only. It is merged together
with the correction, which another session writes.
```

## 8. Requirements

### 8.1 The plan

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `DLV-001` | Every requirement that is not withdrawn, every operation, movement type, part, page card and page of the app, every delivered connector program and country pack, every row of the [breach analysis](breach-analysis.md) that names a program, and every journey, fault and load profile **MUST** belong to exactly one step. | U | Medium | WIP |
| `DLV-002` | The needs of packages and steps **MUST NOT** contain a circle, and a package **MUST NOT** need a package of a later wave. | U | Medium | WIP |
| `DLV-003` | `make wallet-plan` **MUST** print for every step whether it is finished, claimed, free or waiting, and for what it waits. It **MUST** fail when a number stated in the plan differs from the counted one. | U | Low | WIP |

### 8.2 Interfaces

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `DLV-004` | The interface of a module, with its errors, settings, rights, sample events and fake, **MUST** be merged before any behaviour of the module. | U, R | Medium | WIP |
| `DLV-005` | An interface **MUST** only grow. If a name, a field or a meaning has to change, then the module file **MUST** be changed first, the new form is added beside the old one, and the old form **MUST** be removed only when no caller is left. Callers on the other side of a check are changed by a session of that side. | U, R | Medium | SPEC |
| `DLV-006` | The fake and the real program of an interface **MUST** pass the same suite. | C | Medium | WIP |
| `DLV-007` | A program of a release **MUST NOT** contain a fake. A crate whose name ends in `-fake` in the list of components **MUST** fail the build of the release. | U, S | High | WIP |

### 8.3 Steps

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `DLV-010` | A session **MUST** claim a step before it writes code: it creates the branch `feat/w<wave>-<package>-<step>` and pushes a first commit with the note of the step, which names side, branch and session. If the branch exists at the remote, then the step is taken. | U, R | Medium | SPEC |
| `DLV-011` | The merge gate **MUST** refuse the branch of a step if its note is missing or incomplete, if the change touches a row of another step without a reason in the note, or if author and reviewer break `VER-123`. | U, S | High | WIP |
| `DLV-012` | If a branch has had no new commit for 3 d, then another session **MAY** continue it. It **MUST** first enter itself in the note and **MUST** keep every commit that is there. | R | Low | SPEC |
| `DLV-013` | If a step grows beyond about 800 changed lines, then it **MUST** be divided into parts with the letters a, b, c. Each part **MUST** pass `make wallet-check`, and the note **MUST** name the rows of each part. | R | Low | SPEC |
| `DLV-014` | A row **MAY** be merged as `WIP` only if the note names the missing code and the step that brings it. When all steps of a package are merged, every row of the package **MUST** be `DONE`, except for a code that a step of wave 8 brings. | U | Medium | WIP |
| `DLV-015` | Where a package names others under "Joins with", its last step **MUST** wait for all its other steps, replace every fake by their real programs, run the journeys of the package from end to end, and measure the intruder in its part against the row of the [breach analysis](breach-analysis.md). | U, E, S | High | SPEC |

### 8.4 Waves and sessions

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `DLV-020` | A wave **MUST** count as closed only when all its steps are finished, every condition of its gate has a result on the merged state, and the maintainer has entered the decision in [WORKLOG.md](../WORKLOG.md). | U, R | High | SPEC |
| `DLV-021` | A step **MUST NOT** start before the gate of the wave two before its own is closed. | U | Medium | SPEC |
| `DLV-022` | The review of a step with a High-risk row **SHOULD** be done by a session with another model than the author's, where one is available. The note **MUST** say whether it was. | R | Medium | SPEC |

## 9. Acceptance examples

| ID | Given | When | Then |
|---|---|---|---|
| `DLV-001/a` | A new row is added to the ledger and to no step | `reqcheck` runs | It fails with RC-11 and names the row |
| `DLV-002/a` | A change lets `W1-01` start after `W1-05` | `reqcheck` runs | It fails and prints the circle `W1-01.1` > `W1-05.1` > `W1-01.4` > `W1-01.2` > `W1-01.1` |
| `DLV-003/a` | `W1-01.1` is finished, the branch `feat/w1-01-2` exists | `make wallet-plan` runs | `W1-01.2` is claimed, and `W1-01.4` waits for `W1-01.2` |
| `DLV-007/a` | A program of a candidate that contains the crate `risk-fake` | The release is built | The build fails and names program and crate |
| `DLV-010/a` | Two sessions choose `W1-06.3` in the same minute | Both push the branch | The remote refuses the second one. That session deletes its local branch and takes the next free step |
| `DLV-011/a` | The session that wrote `W1-05.6` has reviewed `W1-09.3` | The branch `feat/w1-09-3` is to be merged | Refused: the reviewer stands on side A, the step on side B |
| `DLV-014/a` | A step whose row has the codes U and E; the end-to-end test needs a part that is still a fake | The step is merged | The row stays `WIP`; the note names the code E and the joining step of the package |
| `DLV-021/a` | The gate of wave 1 is open; everything else that `W3-04.1` needs is finished | `make wallet-plan` runs | `W3-04.1` waits for the gate of wave 1 |

## 10. Decisions taken here

| Decision | Reason | How to change it |
|---|---|---|
| The interfaces of all modules are written before any behaviour | It is the only thing that parallel sessions need from each other, and mistakes between modules appear before code depends on them | Move the steps of `W0-13` into the wave of their module; `DLV-004` stays |
| One step is one session, one branch, one pull request | The context of a session and the attention of a review are limited | `DLV-013` |
| The pushed branch is the claim | It is atomic at the remote, seen by all at once, and needs no file that several sessions change | `DLV-010` |
| One note for each step instead of a common log | No conflicts between branches; a session continues from it after a compaction or a take-over | — |
| Work goes at most one wave ahead of a closed gate | Little is built on ground that later proves wrong. With 8 sessions it costs almost no time | `DLV-021` |
| Guard, PIN service, gates and watch stand in wave 1, recovery and attack programs in wave 4 | Protection that is added at the end changes everything before it | — |
| The plan is checked by `reqcheck` instead of being generated | It is changed by hand when requirements change, and the check finds what was forgotten | `DLV-001` |
