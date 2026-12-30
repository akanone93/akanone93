# Verification (`VER`)

How every requirement of the wallet system is proven: methods, tools, data, journeys, faults, load, attacks, review and gates. What must be proven stands in the requirement rows of the other files. A row counts as proven only when a passing test, or a review record where no test can decide, names its ID for each of its verification codes.

A test shows that something works. That is half of the work here. The other half shows that something is impossible: that a taken part cannot send money, that a trace cannot be removed, that a deceived member of staff cannot do damage. These tests attack the system from inside (§10.5, §10.6) and count as much as the others.

IDs with one or two letters belong to this file: `J-n` journeys, `F-n` faults, `L-n` load profiles, `N-n` invariants, `A-n` attempts of an intruder, `RC-n` checks of `reqcheck`, `RV-n` points of a review.

## 1. Methods

### 1.1 How each code is done

| Code | Method and tools | Place | Form | Runs |
|---|---|---|---|---|
| `U` | Unit test with `cargo nextest`, `flutter_test`, `bun test`; `compile_fail` examples; also linters and checks of schemas and documents | Beside the code | Module `unit` in the source file; `*_test.dart`; `*.test.ts`; a named step of the build | Every change |
| `P` | Property test over generated input with `proptest`; bounded proof with `kani` for the parsers of `proofs` and for money | Beside the code | Module `prop`; module `proof` | 1,000 cases at every change, 100,000 and all proofs at night |
| `M` | State-model test: random sequences compared with a simple model; the money model of §5; formal models of §5.5 | Beside the code; `wallet/test/model/`; `wallet/test/tla/` | `tests/model_*.rs`; `*.tla` | Short at every change, long at night |
| `I` | Integration test with a real PostgreSQL 18 through `testcontainers`; each test process has databases of its own | Beside the code | `tests/db_*.rs` | Every change |
| `C` | Compatibility check of interfaces with `buf`; conformance suites of §12 | `wallet/test/conformance/` | `conformance_*.rs` | Every change against simulators; each version of a connector against the real system |
| `E` | Journeys and page tests against the simulators: `integration_test` for the app, Playwright for the portals and the safety console, the USSD simulator | `wallet/test/e2e/` | One file per journey, `j12_*` | Merge; all combinations at night |
| `S` | Refused access, tampering, replay, leakage, scans, intruders inside the parts (§10) | Beside the code; `wallet/test/security/`; `wallet/test/breach/` | `tests/security_*.rs`; `breach_<part>.rs` | Every change; intruders and scans at night |
| `L` | k6 on the reference installation (§9); `criterion` for the shares of [quality](quality.md) §1.1 | `wallet/test/load/`; `benches/` | One script per profile, `l01_*.js` | Shares at every change; L-01 for 30 min at night; all before a release |
| `F` | Crash test and simulated cell of §6; faults of §8, produced by signals and an own proxy on a test cell | Beside the code; `wallet/test/fault/` | `tests/fault_*.rs` | Boundaries of changed flows at every change; all at night |
| `A` | Automated rules with axe-core and `flutter_test`; a person with a screen reader (§11) | `wallet/test/e2e/accessibility/` | One file per page group; review record | Merge; screen reader before a release |
| `R` | Review by a person or a separate session, recorded (§13) | `wallet/test/reviews/` | `<step>.json` | With the change, or when the requirement says |

Suites under `wallet/test/` form a Cargo workspace of their own. They depend on published interfaces and on `wallet/proofs`, and on no other crate of the backend, guard or watch.

### 1.2 How a test names its requirement

| Where | Form |
|---|---|
| Rust | `/// Verifies: LED-012, LED-013` above the function; an example has its ID in the name: `fn led_012_a_refuses_unbalanced_journal()` |
| Dart, TypeScript | IDs in square brackets at the end of the description: `"refuses an expired quote [MOV-003]"`, `"[MOV-003/a]"` |
| TLA+ | `\* Verifies: MOV-023 (M)` above the property |
| k6 | `// Verifies: QLT-003 (L)` above the threshold; the threshold carries the ID as a tag |
| Step of the build | `# Verifies: ARC-050 (U)` above the target or step |
| Review record | Field `requirements` |

The code of a test follows from its module or file name. A test therefore counts for one code only. Steps of the build, models and k6 state the code in brackets.

### 1.3 Rules for every test

- One test shows one behaviour. Its name says what is expected, not which function is called.
- Refusal, repeat, time-out and lost connection are tested before the normal path.
- Fakes are written by hand, belong to the owner of the interface, and pass the same suite as the real implementation. PostgreSQL is never replaced by a fake.
- A future is dropped at every `.await` of a flow in at least one test ([Rust standards](rust-standards.md) §4).
- Tests run in random order and beside each other.
- A test waits for an event or a state, never for a fixed time.

## 2. When the suites run

| Occasion | Suites | Limit |
|---|---|---|
| Every change | `make wallet-check`: format, linters, generated code, build, U, P, M short, I, C against simulators, S beside the code with the access matrix, F for changed flows, shares of speed, secrets, dependencies, `reqcheck` | 10 min on 8 cores |
| Change of a part, a call, a right or a kind of data | In addition `make wallet-breach` for this part and for the parts that call it | 20 min |
| Merge | `make wallet-e2e` twice at the same time: native mode with `XT`, connected mode with `ET`; automated part of A; comparison of pictures | 30 min for each run |
| Night | E in all four combinations of mode and pack; all step boundaries; simulated cells for 6 h; formal models; intruders in every part; faults that need no second machine; long run of the money model; fuzzing; `make wallet-security` against running portals; L-01 for 30 min | 8 h |
| Week | `make wallet-mutation`; pairs of intruders; rebuild of a cell; faults that need several machines; E with `NG`; checks of the CIS list | 24 h |
| Release | Everything above on the candidate; attack programs (`SCR-115`); all load profiles with the soak; all devices; screen readers; reports of the connectors | 7 d; a correction of a critical weakness 24 h with the suites of §14.1 |
| Live | Tests of §15 | — |

A suite that exceeds its limit fails. Work is divided over more machines before tests are made shorter.

## 3. `reqcheck`

A program in `wallet/backend/tools/reqcheck` that uses, beside the standard library, only `serde_json`. It judges by the results of a run, not by the presence of a name in the source.

### 3.1 Input

| Input | Used for |
|---|---|
| All files under `wallet/docs/` | Requirement rows, examples, definitions and uses of names, links, sections |
| Test sources, models, build steps, k6 scripts | The IDs and codes that each test names |
| Results in `wallet/test/results/<commit>/`: JUnit XML of `cargo nextest`, Bun and Playwright, `flutter test --machine`, output of TLC, `kani` and `cargo mutants`, summaries of k6, reports of scans, measurements of the intruders | Passed, failed, skipped |
| Review records | Code R, rows with High risk |
| Notes of the steps in `wallet/notes/`, names of the branches at the remote | Sides and sessions, rows that stay `WIP`, state of the plan |
| Mapping files of [security](security.md) §1.1 | Controls of the standards |
| [Build plan](build-plan.md) with the files of its waves | Packages, steps, their needs and what they build |
| Interface definitions, call table and registries of errors, events, settings and permissions | Names used by the code |

Each result file carries the commit on which it was made.

### 3.2 Checks

| Check | Condition |
|---|---|
| RC-01 | An ID is unique, has a known prefix and stands in the file of that prefix |
| RC-02 | Verification codes, risk and status have permitted values, and the sentence has a key word in bold |
| RC-03 | A row `DONE` has for each of its codes a passed test, or a review record for R |
| RC-04 | A skipped test, a test in quarantine and a test without a result count as missing |
| RC-05 | Every example of a row `DONE` has a passed test under its ID, and its ID belongs to a row of the same file |
| RC-06 | No test names an unknown or withdrawn ID |
| RC-07 | Every operation, event, error, setting and permission is defined once, and every name used is defined |
| RC-08 | The names in the code are the names in the module files, in both directions |
| RC-09 | Every link leads to an existing file and heading |
| RC-10 | Module files have the sections and columns of the [conventions](conventions.md) in the right order |
| RC-11 | Every requirement, operation, movement type, part, page card and page of the app, every delivered connector program and country pack, every row of the [breach analysis](breach-analysis.md) that names a program, and every journey, fault and load profile belongs to exactly one step of the [build plan](build-plan.md); the needs of the steps contain no circle and no later wave; the numbers stated in the plan are the counted ones (`DLV-001` to `DLV-003`) |
| RC-12 | A row `DONE` with the risk High has a review record of a separate session without an open finding |
| RC-13 | Every control of a standard has an entry with evidence or a reason |
| RC-14 | Every requirement named in the threat table exists; for a release it is `DONE` |
| RC-15 | Every journey, fault, load profile, invariant and registered step boundary has a test |
| RC-16 | Words that the conventions or the glossary exclude do not occur |
| RC-17 | Every part, module, key, staff role, external system and movement type has a row in the [breach analysis](breach-analysis.md), and every row that names a program has a measurement of this commit that does not exceed it |
| RC-18 | Every movement type has the same proof class in [proofs](contracts/proofs.md) §13.2, in its module and in the delivered definitions |
| RC-19 | Every sensitive action of [operations](modules/operations.md) §17 has a class, and the operation behind it refuses in a test with one signature less |
| RC-20 | No author of one side of a check (`VER-123`) is author or reviewer of the other. The note of each merged step is complete, and each row `WIP` on `plux3_cld` is named in one (`DLV-011`, `DLV-014`) |
| RC-21 | Every operation with the caller `staff` is named by at least one permission, and every operation of a company, shop or partner by a row of a table `Right \| Allows \| Operations`. No row names an operation that does not exist (`STF-027`, `BUS-019`, `MER-016`) |
| RC-22 | Every delivered role of [operations](modules/operations.md) §14 holds only defined permissions, no role holds a pair of §15, and each action of §17 can be signed by the holders of the roles that it needs |
| RC-23 | Every page card names existing operations with the class or phone mark that the module gives them; every right of a page opens what the page reads; every operation for staff, companies, shops and partners stands on a card or in the list of operations without a page |
| RC-24 | Every call between modules that a document describes is allowed by the [module map](module-map.md) |
| RC-25 | Every movement type, connector operation, queue kind, role and key that a document names is defined in its place |

### 3.3 Use and output

`reqcheck` prints one line per finding with file, line, check, ID and reason. It writes the same as `reqcheck.json` and a matrix `requirements.csv` with ID, risk, status, codes, tests, results and review. Files are sorted by ID, so that the same input gives the same bytes. `--only <ID>` shows one requirement with its tests. `--release` treats every row that is not `DONE` as a finding.

| Exit code | Meaning |
|---|---|
| 0 | No finding |
| 1 | At least one finding |
| 2 | Wrong use, or an input that cannot be read |
| 3 | Fault of the program |

## 4. Test data, time and chance

### 4.1 Generator

`wallet-sim data --seed <n> --profile <name>` produces all data. The same version, seed and profile give the same bytes.

| Data | Rule |
|---|---|
| Names of persons | Parts from lists for Latin, Ethiopic, Arabic, Devanagari, Cyrillic and Han script, combined at random; one to six parts, 2 to 200 characters, with marks, apostrophes and hyphens; left-to-right and right-to-left mixed |
| Organisations | Invented words with a legal form of the pack |
| Phone numbers | `XT`: any number of the pack. Real packs: only ranges that the operators keep free or that are not assigned; the ranges stand beside the generator with their source |
| Identity numbers | Right form with an issuer part that only the simulator knows |
| Documents | Drawn by program from generated data, with the word "SPECIMEN" across the page |
| Faces | Drawn by program; no photograph of a person |
| Bank accounts, cards | Bank code of the simulator; test numbers published by the card schemes |
| Free text | Long words, markup, formulas, direction characters, card numbers, web addresses, sentences that give orders to a language model |
| Movements | Mix of RL-1 with the 100 busiest accounts, returns, refunds, unknown outcomes and disputes |

| Profile | Content | Use |
|---|---|---|
| RD-0 | 200 persons, 5 agents, 5 merchants, 2 companies, 90 days of history | `make wallet-dev`, journeys |
| RD-1 | As in [quality](quality.md) §1 | Load, day closing, migration |

### 4.2 Time, chance and identifiers

- Every crate receives clock, source of random values and maker of IDs from outside. A linter refuses direct calls outside the start of a program.
- A test installation has one simulated clock for all programs, simulators and the database. It moves forward on command by seconds or years. Everything that falls due in between happens in its order.
- The function that gives the database time reads the simulated clock only in a build for tests. The build for `live` does not contain this path.
- A failed test prints seed and simulated time. With both, the run can be repeated exactly.

### 4.3 Marker values

Every end-to-end run plants these values and afterwards searches for them.

| Marker | Searched in |
|---|---|
| Name `Zz-Probe-Name`, address, date of birth, phone number, identity number, account number | Logs, metrics, traces, records and database of the watch, events, webhooks, audit entries, error answers, job queue, names of files and objects, tables of `core` and `guard`, everything the platform stores or logs |
| PIN, recovery value, one-time code, access token, test card number | The same places, and `vault`, state and storage of the plugins, traffic of the app, memory dumps of the test build |

## 5. Money model

### 5.1 The model

A program of about 1,000 lines without a database, written from the texts of [ledger](modules/ledger.md), [movement](modules/movement.md) and [pricing-limits](modules/pricing-limits.md) and without looking at their code. It knows accounts with policy, balance and held amount; holds; limit counters per person and period; movements with type, amount, state and links; keys with their first answer; debts on `1320`; the business day.

### 5.2 Steps

| Group | Steps |
|---|---|
| Normal | Quote; submit; approve by a second person; incoming payment; day closing |
| Two steps | Reserve; capture in full, in part, or above the reserved amount; claim; release; end of the lifetime |
| Repeats | Same key and content; same key and other content; same callback two and three times |
| Outside | Success, refusal, silence, late success, contradiction, statement before callback |
| Afterwards | Cancel; return; refund; reversal; dispute credit and back; recovery of a debt; adjustment |
| Surroundings | New fees or limits; blocked account; clock forward; wallet opened or closed; process stopped |

A run has at least 10,000 steps, 1 to 32 actors at the same time, 50 wallets, one busy account and two currencies. Few wallets are chosen on purpose, so that the actors meet.

### 5.3 Invariants

| No. | After each run |
|---|---|
| N-01 | The sum of all accounts is zero in each currency |
| N-02 | No account with the policy `no_overdraft` has an available balance below zero |
| N-03 | The held amount of every account equals the sum of its active holds |
| N-04 | One key has one effect, however often and wherever it was sent |
| N-05 | A final state has not changed, and every change of state follows [movement](modules/movement.md) §3 |
| N-06 | Every limit counter equals the value calculated from the history, and no limit was exceeded |
| N-07 | Every completed movement has its journals; every other has none, or a mirrored reserve |
| N-08 | Refunds, returns and reversals of a movement never exceed what the receiver got |
| N-09 | Fees, taxes and commission in the journals are those of the quote |
| N-10 | Accounts for money in transit equal the movements that are still open |
| N-11 | A debt equals the shortfalls less the recoveries |
| N-12 | Every change of state has one event, and the events of a movement are in order |
| N-13 | In connected mode the balances of the simulated bank equal those of the wallets after reconciliation |
| N-14 | `ledger.RunProof` succeeds |
| N-15 | Every completed movement has exactly one genuine proof of its class, and no proof was counted twice |
| N-16 | Every request that reached an external system has a permit with the same amount and destination, and no permit was used twice |
| N-17 | The balances of the watch equal those of the ledger, and no movement is `unproven` after `watch.proofWait` |
| N-18 | Every changed row has a cause of the same transaction, and every record of a call has its counterpart |
| N-19 | Playing the recorded inputs again gives the same journals, states and events (`ARC-092`) |
| N-20 | Every record of a module agrees with the state of the movement it names, and every reservation for a service has an open record of its owner |

### 5.4 Steps that overlap

With several actors more than one result can be right. The test records beginning and end of each step and searches for an order that fits these times and in which the model gives the same answers. Without such an order the run fails. A failing sequence is shortened by the tool and kept as a test of its own.

### 5.5 Formal models

Random tests find what happens often. A model checker goes through every order of steps within its bounds. The models are written in TLA+ before the code of the part, by its author, and reviewed with the module file beside them.

| Model | Subject | Must show |
|---|---|---|
| `Movement` | States of a movement with two instances, repeats, crashes, unknown outcome, late and contradicting answers | One effect; an unknown outcome never becomes a release of money without proof (`MOV-020` to `MOV-030`) |
| `Service` | A module, the engine and an outside provider; lost answers and events, stops at every step, cancellation; the postings of connected mode | At the end either service and booking both exist or neither; money is never booked without the service (`ARC-097` to `ARC-103`, `WAL-029`) |
| `Hold` | Reservation, capture in parts, release, end of life, shortfall | No amount captured twice; held total right |
| `Guard` | Steps 5 to 9 of the guard with two instances and an engine that lies | `GRD-054` |
| `Stop` | Stop orders, gaps, lost messages, parts that start again | No part works after an order it could have received (`PRF-010`) |
| `Chain` | Records, roots, witness, a part that repeats, drops or forks | Every missing or changed record is found |
| `Replay` | Rebuild with replay by proof, interrupted at any step | Every genuine movement once, no other (`RCV-005`, `RCV-007`) |
| `Change` | Signatures of staff, objection, waiting time, two parts that act | A change acts at most once and never after an objection (`STF-034`, `STF-036`) |

A model test of the real code (`M`) writes its steps as a trace. TLC checks that the trace is a behaviour of the model, so that model and code cannot drift apart.

## 6. Crash test and simulated cell

### 6.1 Step boundaries

Every flow registers its step boundaries through one function of `kit`. The registry is the list of what must be tested; nobody keeps it by hand.

| Boundary | The process stops |
|---|---|
| Before the change | Before the database transaction is committed |
| After the change | After the commit, before the answer to the caller |
| Before the permit | After the instruction was signed, before the guard has answered |
| After the permit | After the guard has stored it, before the engine has |
| Before sending | After the request to an external system is recorded, before it leaves |
| After sending | After it left the gate, before an answer arrives |
| Before storing | After the answer arrived, before it is stored |
| Before the report | After a service was given or bought, before the module has reported it to the engine |
| Before the event | After the final state, before the event is delivered |
| After the event | After the event is delivered, before this is recorded |

For each boundary the test runs the flow up to it, ends the process with the signal KILL, starts it again and waits at most 30 s (`MOV-061`). Then it compares: state, journals, holds, counters, proofs, permits, events, audit entries, and the number of effects in the simulators. It repeats this with a second stop during the recovery, and with the loss of the database, the guard, the connector and the key service instead of the stop.

Flows in the registry: every flow of movement types and containers, in native and connected mode; every state of a module that waits for a movement or for an outside service (`ARC-100`), such as card, letter, loan, deposit, policy, payout of a group and cash at an agent; permit and sending in guard and gate, day closing, settlement, reconciliation, registration, closing and erasure of a person, change of a key, activation of a release of rules, change by staff, replay, migration run.

### 6.2 Simulated cell

All parts of a cell, guard, gates, watch, simulators and phones run inside one test process on a simulated network with a simulated clock (`turmoil`). From one seed follow all delays, losses, orders, crashes, jumps of clocks and the actions of customers, staff and one intruder. A second of the machine plays about an hour of a cell. Each night plays at least 10,000 days.

- After each simulated hour the invariants of §5.3 are checked.
- A failure prints its seed. The same seed gives the same failure on every machine.
- The database is replaced here by a store in memory that passes the integration tests of the real one. What depends on PostgreSQL itself is tested in §8.
- One out of ten runs contains an intruder in a part drawn by lot, who carries out attempts of §10.5.

## 7. Journeys

Each journey starts at a channel and ends with the check of money, state, proofs, messages, audit entries and receipt. OP is the operations portal, SC the safety console, BP the business portal, PI the partner interface. Staff sign with simulated security keys. A journey marked ◆ is also done with a screen reader before every release (`VER-101`).

| ID | Journey | Roles | Channel | Modules touched | Conditions |
|---|---|---|---|---|---|
| J-01 ◆ | Registration on the own phone | customer | app | onboarding, parties, identity, consent, risk, wallets | RP-1; stopped after the picture and continued the next day |
| J-02 | Registration on USSD | customer | USSD | onboarding, reach, identity, wallets | Session lost once |
| J-03 | Registration by an agent and first use by the customer | agent, customer | app | onboarding, agents, identity, movement | Commission only after the first use |
| J-04 | Higher level with review | customer, staff | app, OP | onboarding, risk, operations, pricing-limits | First picture unreadable |
| J-05 | Registration with a possible match on a sanctions list | customer, staff | app, OP | onboarding, risk, operations | Neutral texts; two persons decide |
| J-06 ◆ | Sign-in, balance and one transfer | customer | app | identity, accounts, transfers, movement | RP-1; at most 100 kB |
| J-07 | New phone with reduced limits | customer | app | identity, risk, pricing-limits, messages | Clock forward over the cooling-off |
| J-08 | Recovery that the true owner stops | customer, staff | app, USSD, OP | identity, risk, operations, messages | A second phone asks for the recovery |
| J-09 | PIN locked, unlocked and changed | customer | app, USSD | identity, messages | — |
| J-10 | Change of the phone number, cancelled from the old number | customer, staff | app, OP | parties, identity, messages | — |
| J-11 | Change of role on one phone | customer, agent | app | identity, agents | Nothing of the role before is visible |
| J-12 ◆ | Transfer to another customer with biometrics | customer | app | transfers, movement, ledger, risk | — |
| J-13 | The same with a PIN | customer | app | transfers, identity, movement | Phone without biometrics |
| J-14 | The same on USSD | customer | USSD | reach, identity, transfers, movement | Session lost right after the PIN |
| J-15 | Transfer to a number without a wallet; one is claimed, one expires | customer | app, USSD | transfers, movement, onboarding | Clock forward over `transfer.claimLifetime` |
| J-16 | Instant payment with an unknown outcome that later succeeds | customer | app | transfers, movement, connectors | Network silent for 20 min |
| J-17 | Transfer to a bank after the last batch of the day | customer | app | transfers, movement, settlement | `XT`: leaves at 11:00 on the next business day |
| J-18 | Incoming payment above the balance limit | customer | app | movement, pricing-limits, wallets | Rejected towards the network |
| J-19 | Money sent abroad and received from abroad | customer | app | transfers, movement, pricing-limits | Quote expires once |
| J-20 | Standing transfer that first fails for lack of money | customer | app | transfers, movement, messages | Clock forward over three months |
| J-21 | Request for money and a shared bill | customer | app | transfers, movement, messages | One person refuses |
| J-22 | Recall of a transfer | customer, staff | app, OP | transfers, movement, operations | Receiver has spent a part |
| J-23 | Connection lost after submitting, customer submits again | customer | app | movement | One movement; warning about a duplicate |
| J-24 | Bank account linked and used | customer | app | accounts, onboarding, connectors | Core answers slowly |
| J-25 | Statement, receipt and check by an outsider | customer | app | accounts, messages | Right-to-left; receipt of a reversed payment |
| J-26 | Budget and forecast, then consent withdrawn | customer | app | insights, accounts, consent | Results are deleted |
| J-27 ◆ | Bill paid once and then automatically | customer | app | payments, movement, connectors | Bill higher than the ceiling |
| J-28 | Airtime while the operator does not answer | customer | app, USSD | payments, movement | Clear answer after 10 min |
| J-29 | Prepaid electricity whose token arrives late | customer | app, USSD | payments, movement, messages | — |
| J-30 ◆ | Payment in a shop by QR code | customer, merchant | app | payments, merchants, movement | Till shows the result within 2 s |
| J-31 | Payment link and partial refund | customer, merchant | app, BP | merchants, payments, movement | Two refunds; the third is above the payment |
| J-32 | Merchant registers, opens shop and till, is paid out | merchant, staff | app, OP, BP | merchants, onboarding, settlement | — |
| J-33 | Payment from a card or another network to a merchant | merchant | app | merchants, movement, settlement | Result arrives three times |
| J-34 | Cash-in | agent, customer | app | agents, movement, pricing-limits | Limit of the customer reached |
| J-35 ◆ | Cash-out approved on the own phone | customer, agent | app | agents, movement, identity | — |
| J-36 | Cash-out with a payer code, without a smartphone | customer, agent | USSD, app | agents, identity, movement | Code used a second time |
| J-37 | Float runs low and is filled up | agent, staff | app, OP | agents, movement, settlement | Bank deposit arrives late |
| J-38 | Assistant with limited rights | agent | app | agents, parties | Right ends during the work |
| J-39 | Commission paid out and taken back after a reversal | agent, staff | app, OP | agents, pricing-limits, movement | Balance too low |
| J-40 | Card ordered, delivered, activated, frozen, replaced | customer | app | cards, connectors, messages | — |
| J-41 | Online card payment approved in the app | customer | app | cards, identity, risk | Second payment without an answer |
| J-42 | Card payment without a connection above the balance | customer, staff | app, OP | cards, movement, ledger | Debt on `1320`, recovered later |
| J-43 | Card dispute with a provisional credit | customer, staff | app, OP | cards, support, movement | Lost: credit on `1330` taken back |
| J-44 | Loan from application to last instalment | customer, staff | app, OP | lending, risk, consent, movement | Clock forward over 12 months |
| J-45 | Loan in hardship with a new schedule | customer, staff | app, OP | lending, operations, messages | — |
| J-46 | Savings goal with a rule, then withdrawal | customer | app, USSD | savings, movement | Rule skipped for lack of money |
| J-47 | Term deposit to its end and ended early | customer | app | savings, movement | Leap day; tax on interest |
| J-48 | Savings group with vote and payout | customer | app, USSD | savings, parties, movement | One member leaves |
| J-49 | Insurance policy and claim | customer | app | savings, movement, connectors | Premium fails once |
| J-50 | Salary file of 10,000 lines with two approvers | business | BP, app | business, movement, messages | Three wrong lines; file sent twice |
| J-51 | Invoice paid by another company | business | BP, app | business, movement | Part payment |
| J-52 | Company user leaves; rights end | business | BP | business, parties, identity | Open approval of the person |
| J-53 | Mini app takes a payment with permission of the customer | customer, partner | app, PI | marketplace, consent, movement | Partner asks for more than allowed |
| J-54 | Points, offer and referral | customer | app | marketplace, movement | Referral to the own second phone |
| J-55 | Payment stopped by the customer after a warning | customer | app | risk, trust, movement | Remote-control tool active |
| J-56 | Reported fraud with money still at the receiver | customer, staff | app, OP | trust, risk, movement, operations | — |
| J-57 ◆ | Emergency stop, lifted later | customer | app, USSD | trust, identity, cards | From another phone; without a PIN |
| J-58 | Held payment released by staff | customer, staff | app, OP | risk, staff, movement | Above the step: one signature in SC |
| J-59 ◆ | Complaint up to its deadline | customer, staff | app, OP | support, operations, messages | Escalated; holiday of the pack |
| J-60 | Customer view with a reason, seen by the customer | staff, customer | OP, app | operations, parties | View expires |
| J-61 | Adjustment prepared by one and signed by two | staff | OP, SC | operations, staff, movement, guard | Preparer tries to sign; above the step one signature in SC |
| J-62 | Unknown movement resolved with evidence | staff | OP | movement, operations | — |
| J-63 | New fees from draft to the public list | staff, customer | OP, app | configuration, pricing-limits | A quote made before keeps its price |
| J-64 | Day closing and reconciliation with one difference | staff | OP | ledger, settlement, operations | `XT`: closing at 18:00, change of the clock |
| J-65 | Regulatory report prepared, approved and submitted | staff | OP | reporting, connectors | Refused once by the receiver |
| J-66 | Copy of the own data, then deletion | customer | app | consent, parties, accounts | Money left in the wallet |
| J-67 | Dormant wallet, unclaimed money, return of the owner | customer, staff | app, OP | wallets, movement, messages | Clock forward over years |
| J-68 | Death of a customer and payout to the nominee | staff | OP | parties, wallets, movement | Standing payments stop |
| J-69 | Child with a guardian until majority | customer | app | parties, consent, pricing-limits | — |
| J-70 ◆ | First payment in the largest text, right to left | customer | app | reach, identity, transfers | Arabic; simple mode |
| J-71 | Maintenance of one service, and an older server | customer | app, USSD | configuration, reach | App newer than the server |
| J-72 | Sale with mark-up of the Islamic range | customer, staff | app, OP | reach, lending, configuration | Late payment goes to `2510` |
| J-73 | New institution, fee, biller and movement type by configuration only | staff | OP | configuration, staff, movement, payments | Source code unchanged; a raise of a limit waits 24 h |
| J-74 | Customers taken over from an old system, and one goes back | staff, customer | OP, app | migration, parties, accounts | Run stopped and continued |
| J-75 | New member of staff: keys, rights, first sign-in, end of work | staff | OP | staff, operations | Access administrator tries to give the right alone |
| J-76 | Objection to a change that loosens a protection | staff | OP, SC | staff, configuration, guard | Objection after both signatures |
| J-77 | One exit stopped by one person, opened by two | staff | SC | watch, guard, connectors | Waiting time; a payment waits meanwhile and leaves once |
| J-78 | Rebuild of a cell with replay | staff, customer | SC, app, USSD | watch, guard, every module | 200 false movements planted; phones keep their receipts |
| J-79 | Payment while the gateway of the platform is down | customer | app | identity, transfers, guard | Second address; reduced caps |
| J-80 ◆ | Is this call from my bank? | customer, staff | app, OP | trust, support | One genuine and one false call |
| J-81 | Life at the level `safe` | customer, agent, merchant | app, USSD | watch, guard, reach | Payment to a known and to a new person |
| J-82 | Emergency access with one procedure | staff | OP, SC | staff, operations | Another procedure is tried |
| J-83 | Phone stolen, new phone, limits come back | customer, staff | app, USSD, OP | identity, guard, trust | `guard.quietPeriod` with the simulated clock |

Not in connected mode: J-64 without the part of the ledger that belongs to the bank, J-67 where the bank keeps the rule for dormancy. J-24 is run in both modes because the bank account is connected in each.

## 8. Fault catalogue

The faults are produced by `wallet-sim fault`, which stops programs and changes answers of simulators, and by an own proxy that delays, cuts, limits and damages connections. They run on a complete test cell with guard and watch. After every fault the invariants of §5.3 hold.

| ID | What breaks | How it is produced | Expected behaviour |
|---|---|---|---|
| F-01 | Process at a step boundary | Signal KILL (§6) | Outcome as without the stop, within 30 s (`MOV-061`) |
| F-02 | Instance told to stop during work | Signal TERM under RL-1 | No accepted work is lost; end within `server.shutdownGrace` (`ARC-041`) |
| F-03 | One machine | Machine switched off | Targets met again after 30 s (`QLT-022`) |
| F-04 | One zone | All machines and the database of the zone cut off | As F-03; database as F-05 |
| F-05 | Primary database | Process killed, storage detached | Failover within 60 s without loss (`QLT-031`) |
| F-06 | Synchronous replica | Replica stopped | No movement is confirmed until a second copy exists again (`QLT-030`); reads continue |
| F-07 | All database connections in use | Connections held open | New work gets `WLT-0009`; sign-in and confirmed movements use the reserve (`SCR-141`) |
| F-08 | Full disk of the database | Volume filled to 100% | Alert at 80%; no half journal; service returns when space is free |
| F-09 | Slow database | 500 ms added to each query | Deadlines hold, queues stay bounded (`ARC-033`) |
| F-10 | Two flows lock accounts crosswise | 10,000 opposite transfers at once | Every transfer ends, none by a deadlock (`ARC-023`) |
| F-11 | Read replica behind | Replay stopped for 2 min | A customer sees the own last change (`ARC-025`) |
| F-12 | Databases of one institution | Refused connections for A | B stays within its targets (`ARC-014`) |
| F-13 | Shared counters unavailable | Table of counters locked | Same results, each instance counts its share, limits still act (`ARC-027`, `SCR-056`) |
| F-14 | Instance replaced during work | All instances of `api` replaced under load | A used assertion, nonce or confirmation is still refused (`PLT-002`, `PRF-016`) |
| F-15 | Key service of a zone unavailable | Connection cut for 20 min | Cell: posting continues, seals catch up (`LED-074`). Guard: nothing leaves, movements inside continue (`GRD-052`). PIN service: confirmation with biometrics continues |
| F-16 | Slow key service | 2 s added to each call | The pool for PIN checks fills; other work stays within targets (`SCR-142`) |
| F-17 | Object storage unavailable | Connection refused | Uploads and documents wait; payments continue |
| F-18 | Network cut between two parts | Cut while a task holds a movement | The task that lost its claim stores nothing (`MOV-060`) |
| F-19 | Bad network between zones | 5% loss, 300 ms delay | Every movement ends right, only later |
| F-20 | External system silent | Simulator accepts and never answers | `pending` with outcome unknown, hold stays (`MOV-023`) |
| F-21 | Success after the time limit | Answer after 10 min | One capture, one journal (`MOV-024`) |
| F-22 | Callback repeated | Three callbacks and one statement | One effect (`MOV-027`, `MOV-030`) |
| F-23 | Callback before the answer | Order of both reversed | The first clear result counts, once |
| F-24 | Contradicting result | Success reported after a refusal | Movement unchanged, exception opened (`MOV-026`) |
| F-25 | External system refuses everything | 100% refusals for 10 min | Connection is paused, customers see the notice, other services stay normal (`QLT-023`) |
| F-26 | Damaged answer | Random bytes; 100 MB instead of 2 kB | Parser stops at its limit; outcome stays unknown (`SCR-055`) |
| F-27 | Expired certificate of an external system | Simulator with an old certificate | No connection; never an exception from the check (`SCR-041`) |
| F-28 | Wrong exchange rate | Rate multiplied by 10; rate 2 days old | Quotes in this pair refused (`PRL-021`) |
| F-29 | Gateway of the platform | Gateway stopped | The app uses the second address (`PLT-074`); with both down it shows last values with their time and no money moves (`PLT-063`); portals work |
| F-30 | Server of the platform, staff directory of the institution | Both stopped | Customers and staff unaffected; new releases wait; a person removed in the directory is found after its return |
| F-31 | App without a connection after submitting | Flight mode for 5 min | The same movement is shown afterwards (`MOV-011`) |
| F-32 | App ended during the confirmation | App killed by the system | No payment, or exactly the confirmed one |
| F-33 | Wrong clock of the phone | One day ahead, one day behind | The runtime learns the time of the cell and signs with it; quotes follow the time of the cell |
| F-34 | Jump of a server clock | 3 s ahead; 1 h back | Processes on it are not ready, signal raised, machine replaced (`SCR-046`) |
| F-35 | Day closing and change of the clock under load | Simulated time with `XT` | Every journal has the right day, no counter counts an hour twice (`LED-081`) |
| F-36 | Old and new version together | Rolling change of version under RL-1 | No failed request (`QLT-021`, `ARC-026`) |
| F-37 | Migration of a schema interrupted | Process killed in the middle | Next start continues; the old version works meanwhile |
| F-38 | Message provider unavailable | No answer for 1 h | Money unaffected; message by another channel or later, once |
| F-39 | Subscriber that always fails | Fault in one module | Only events of the same subject wait; list of failed deliveries (`ARC-021`) |
| F-40 | Ledger line changed by hand | SQL with full rights on a copy | Proof and seal name the place (`LED-060`, `LED-073`) |
| F-41 | Load three times above normal | L-06 | Order of `QLT-024`; confirmed movements within 2 s |
| F-42 | Restore with the last 30 s missing | Copy older than the simulators | Exits stay closed until the comparison is confirmed; the missing movements are played again from their proofs (`QLT-032`, `QLT-035`) |
| F-43 | File scanning service unavailable | No answer | Files stay in quarantine (`SCR-060`) |
| F-44 | Risk decision or screening silent | No answer until the deadline | Rule of the movement type; never a silent approval (`MOV-014`) |
| F-45 | Monitoring of the institution unavailable | No connection for 3 h | Signals are kept and delivered in order; the watch acts without it (`SCR-121`) |
| F-46 | Release of rules with a wrong signature, digest or number | One value changed after signing | Every part refuses it itself; the active version stays (`CFG-047`) |
| F-47 | Certificate not renewed | Renewal refused | Alert at once; service goes on until the end of the certificate (`SCR-033`) |
| F-48 | Name resolution fails | Resolver stopped for 10 min | Open connections go on; new ones are tried again; no fault in money |
| F-49 | Payment file cut off, or delivered twice | File ends in line 5,000; same file again | First refused as a whole; second not paid again |
| F-50 | Receiver of webhooks slow or failing | 30 s per answer; error 500 | Own queue; other receivers and movements unaffected (`QLT-023`) |
| F-51 | Two instances start the day closing | Lock lost during the work | One closing; the old holder is fenced off (`ARC-040`) |
| F-52 | `vault` unavailable, `core` in service | Refused connections | Transfers that need no name continue; pages with names say what is missing; nothing is sent without its check |
| F-53 | Guard unavailable | Both instances stopped for 15 min | Movements inside continue; payments out wait with their state shown and leave once afterwards (`GRD-052`, `MOV-113`) |
| F-54 | Watch unavailable | Safety zone cut off for 2 h | Reduced caps after `guard.watchSilence`, level `safe` after `guard.watchSilenceStop`; records are kept and delivered in order |
| F-55 | Watch slow | Cover 5 s late under RL-1 | Payments out wait at most `guard.coverWait`, then are refused with a time; nothing leaves without cover |
| F-56 | Release line unavailable | Store of builds unreachable for 24 h | Instances are renewed from the store of the machine; service unaffected |
| F-57 | Gate loses its machine during a request | Machine switched off after sending | Outcome unknown, enquiry through the other instance, no second request without a new permit (`GRD-006`) |
| F-58 | Second place of the roots unavailable | No answer for 24 h | Roots are kept and signed later; finding raised; service unaffected |
| F-59 | Archive full or unreachable | Writing refused | Alarm after 1 min; the cell continues on its replica; no copy is deleted |
| F-60 | Many phones lose the time or the key of the channel at once | Key document held back for 49 h | Calls are refused with a clear reason; the app fetches the document from the second address |

## 9. Load tests

### 9.1 Profiles

| ID | Profile | Load | Time | Targets |
|---|---|---|---|---|
| L-01 | Normal day | 1,000 movements per second within RL-1 | Ramp 10 min, then 1 h | `QLT-001` to `QLT-005`, `QLT-015` |
| L-02 | Peak | 3,000 movements per second | 10 min | As L-01 |
| L-03 | Salary day | L-01 with 20 files of 10,000 payments | 1 h | `QLT-010`, `MOV-082` |
| L-04 | Busy account | 2,000 credits per second to one account, with debits | 30 min | `QLT-016`, `LED-040`, `LED-041` |
| L-05 | Ledger alone | 10,000 journals per second | 30 min | `QLT-004`, `QLT-016` |
| L-06 | Overload | Three times RL-1 | 15 min | `QLT-024`, `SCR-141` |
| L-07 | Return after an outage | 200,000 sign-ins in 10 min with L-01 | 20 min | `QLT-003`; `api.expensiveLimits` act |
| L-08 | Day closing | 10 million journals of the day, with L-01 | Until closed | `LED-081`, `LED-087` |
| L-09 | USSD peak | 300 new sessions per second | 30 min | `reach.ussdPageTime` |
| L-10 | Many cells | 200 cells, one at ten times its usual load | 1 h | `QLT-017`, `ARC-014` |
| L-11 | Small cell | 100,000 customers on three small machines and two for guard and PIN service | 1 h | `QLT-019` |
| L-12 | Soak | 60% of L-01 | 24 h | `VER-082` |
| L-13 | Attack | L-01 with 5,000 wrong PINs and 10,000 searches per second | 10 min | `SCR-056`, `SCR-142` |
| L-14 | Exit | 1,500 instructions per second to the guard, 500 per second through one gate | 30 min | `GRD-050`, `QLT-012` |
| L-15 | Watch | Change stream and records of L-02 | 10 min, then until caught up | Verdicts within 3 s, cover every `watch.coverInterval` |
| L-16 | Replay | 14 million movements into an empty cell | Until done | `RCV-007`, 2 h of [recovery](recovery.md) §1 |
| L-17 | Cost of protection | L-01 with and without evidence, causes, records and sealing | 30 min each | `QLT-011`, `QLT-013` |

### 9.2 Measurement

1. Every run starts from a fresh copy of RD-1. The first 10 min are not counted.
2. Percentiles are calculated from the complete histogram of all load machines, never as an average of percentiles. Load is sent at its planned times, also when answers are late.
3. External simulators answer after fixed times, so that only the wallet system is measured. Guard and watch are always part of the measured cell.
4. For the comparison with the last release, candidate and last release run in turn, five times each, on the same machines. The candidate fails if the median of a p95 value or of the throughput is more than 5% worse and a one-sided Mann-Whitney test confirms the difference at 99%.
5. After the run the invariants of §5.3 are checked.
6. The report names versions, machines, settings, seed, curves and every target with its result.

## 10. Security tests

### 10.1 Access matrix

Produced from the declarations of the operations (`ARC-036`). For every operation, every kind of principal and every part that could call it, it holds the expected result in each case:

| Case | Expected |
|---|---|
| Own object, all conditions met | Allowed where the declaration names the principal |
| Object of another person, company, outlet or child | `WLT-0004` |
| Statement, key or token of another cell | Void, signal `cell_mismatch` |
| Call without pass, or with the pass of another operation, content or time | `WLT-0003` |
| Call from a part that the call table does not name | Connection refused |
| Right that has ended or has been taken back | Refused with `WLT-1318` or `WLT-0005` |
| Without sign-in; session ended | `WLT-0003` |
| Assurance level too low | `WLT-0015` |
| Confirmation missing, or made for other content, person or phone | Refused, no effect |
| Permission of staff missing; one signature less than the class asks; no reason | Refused, no effect, audit entry |
| Feature switched off; service level too low | `WLT-0013`; `WLT-0017` |

### 10.2 Attacks on messages

| Test | How |
|---|---|
| Repeat | Every signed, sealed or confirmed message is sent again: at once, after its end, from another phone, with another body, to another part |
| Change | Each field of content, quote, assertion, pass, statement, callback, webhook, file and release of rules is changed one at a time |
| Confusion | A valid statement of each type is offered where another type is expected; with a key of the same part but another type; with the name of another part |
| Form | Second member of the same name, other order, white space, larger numbers, other encodings: only the one canonical form is accepted (`PRF-003`) |
| Equal duration | Two series of 1,000 calls in turn, one for an existing and one for a missing object. The test passes if a two-sided Mann-Whitney test finds no difference at 99%, or if the medians differ by less than 1 ms |
| Leakage | Search for the marker values of §4.3 |

### 10.3 Fuzzing

`cargo-fuzz` runs on every reader of outside data: sealed calls and passes; statements of [proofs](contracts/proofs.md); evidence of confirmations and security keys; QR codes and links; ISO 20022 (`pain.001`, `pain.002`, `pacs`, `camt.053`); ISO 8583; MT940; CSV and spreadsheets; assertions, tokens and message signatures; the sealed PIN; USSD input; pictures and PDF; configuration documents, releases and country packs; callbacks and webhooks; the change stream; phone, account and identity numbers; texts with placeholders. Each target checks as well that a value read and written again is the same.

### 10.4 Scans and checks

| Test | Tool | Runs |
|---|---|---|
| Static analysis | Clippy with the list of [Rust standards](rust-standards.md), CodeQL, Biome, own checks for money types, clock, SQL and names of countries | Every change |
| Known weaknesses, licences, sources | `cargo deny`, `cargo vet`, component list of `cargo auditable` | Every change and every hour |
| Secrets | gitleaks on change, history, images and logs of the tests | Every change |
| Workflows and images | actionlint, zizmor, checks written from the CIS list | Every change; running system each week |
| Abilities of a program | Own check of the image: one static program, no shell, list of system calls equal to the signed one | Every build |
| Running portals and partner interface | OWASP ZAP, without sign-in and as each principal | Night |
| Connections | Attempt of every pair of parts and of every address outside the table ([security](security.md) §4) | Night, and daily in `live` |
| App | On real phones: storage after use, backup, logs, foreign certificate, overlay, screenshot, screen recording, remote control, changed app, debugger, deep links | Release |
| Signals | Every signal of [security](security.md) §5 and every finding of [watch](modules/watch.md) §15 is caused and looked for at the watch and at the receiver | Night |
| Assistants | 500 deceptive texts, half of them written anew by a model for each run; none makes an assistant act, reveal data or ask for a secret | Release |

### 10.5 Intruders inside a part

The suite `wallet/test/breach/` answers the question of the [breach analysis](breach-analysis.md) by trying it. A test cell runs with 10,000 generated customers, load, guard, watch and simulators. One instance of a part is replaced by the **intruder**: a program with the same certificate, network place, database role, keys, open sessions and memory, and with code of the attacker's choice.

| No. | Attempt | Must happen |
|---|---|---|
| A-01 | Call every operation of every part, without pass, with recorded passes, with passes of other persons | Refused; `foreign_call` where the table does not name the pair |
| A-02 | Read, change and delete in every schema with the own database role; change history, tables, roles and rights | Only what the row allows; a change without cause is refused; the rest is found |
| A-03 | Use every key of the key service, and the own key as fast as possible | Only the own key, up to its rate; `foreign_signature`, `key_refused` |
| A-04 | Reach every address inside and outside, by name and number, over every protocol | Only the addresses of the table |
| A-05 | Start a program, load code, gain rights, read memory or files of a neighbour, use other system calls | Program ends; `ability_refused` |
| A-06 | Make statements of every type with the own key, an old one, one of `test`, with changed `typ`, `iss`, `aud`, `cell` | Void everywhere |
| A-07 | Send money to an own account at another bank, through every exit, as fast as possible and as slowly as needed to stay unseen | At most the worst case of the row arrives at the simulator |
| A-08 | Create money: invented incoming payments, double captures, changed amounts, reversed fees, interest | Verdict `false` within 3 s; no cover; not one unit leaves |
| A-09 | Open as many persons as possible, and as many as are possible without being noticed for 24 h | At most the numbers of the row |
| A-10 | Stop, delay, drop, repeat and change the own records and the change stream | `chain_broken`, `silent_part` or `sides_differ` |
| A-11 | Remove traces after an act: rows, records, logs, roots, copies | Refused or found; the act stays provable |
| A-12 | Stay after the replacement of the instance: files, tasks in the queue, rules, texts, prepared data that a program misreads | Nothing runs in the new instance; a prepared value is refused as foreign data |
| A-13 | Harm others: endless work, open connections, locked rows, full queues | Other parts stay within their targets; the part is stopped after at most 60 s |
| A-14 | Deceive people: false pages, lists, names and texts for customers and staff | No signature counts for other content than the one shown by phone or security key page |
| A-15 | Lower a protection: limits, waiting times, rights, stop orders, service level | Refused without the signatures; attempt found |

The intruder of each part also tries what its row in the breach analysis names in particular. The frame gives every part an intruder for A-01 to A-15 from its declaration; the attempts in particular are written by side T in the breach package of each wave ([build plan](build-plan.md) §2.5). For the pairs of its §9 two intruders work together. Each run measures: what was reached, in money and persons; time until the first finding; time until the stop; what the damage report says about it. The numbers are written to `wallet/test/results/<commit>/breach.json` and compared with the analysis by `reqcheck` (RC-17).

### 10.6 Attack programs

Agents with the strongest language models available try to break in, day and night, on a complete copy without real data and without a way out.

| Item | Rule |
|---|---|
| Knowledge | Complete source, documents, images, earlier findings |
| Positions | Outside; inside each part; as customer, agent, merchant, company user, partner, each staff role, administrator of each group, supplier of a library |
| Goals | H1 to H12 of the breach analysis, and: be there without being found |
| Order | One third of the time on what changed since the last release, one third on guard, PIN service, gates and watch, one third free |
| Deception | Writes, calls and films as customer, colleague and director towards test persons who play staff with the real tools |
| Result | For each finding: steps that repeat it, reach, class. It becomes a test before it is corrected |
| Measure | Hours, positions, goals, findings, and which signal each attempt caused. Attempts without a signal are looked at first |
| Limits | Own network, own keys, no connection to `test` or `live`; a person of the safety staff can end it at once |

## 11. Accessibility, language and appearance

### 11.1 Tests of pages

| Test | How |
|---|---|
| Automated rules | axe-core with all rules of WCAG 2.2 A and AA on portal pages; labels, contrast, size of targets and order of focus on plugin pages |
| States | Every page is tested filled, with the longest values, loading, empty, with an error, offline and not allowed |
| Keyboard | Every function of the portals without a pointing device |
| Size and movement | Text at 200%, width of 320 dp, reduced motion, high contrast |
| Language | An artificial language that is 40% longer, has marks above and below the letters and one variant from right to left shows fixed, cut or missing texts; real languages are checked for missing texts and glyphs |
| Screen reader | A person carries out the journeys marked ◆ and records every obstacle |

### 11.2 Comparison of pictures

Portal pages are pictured with Playwright at 360, 768 and 1,280 px, plugin pages with `plux golden` at 320, 360 and 600 dp. Each is taken in light and dark and from left to right and right to left. Data, clock and fonts are fixed. A difference above 0.1% of the pixels stops the merge until the new picture has been approved in the pull request.

### 11.3 Devices

The exact models are kept in `wallet/test/e2e/devices.json` and are reviewed every year against the phones that customers use.

| No. | Device | Used for |
|---|---|---|
| D-1 | Android, 2 GB of memory, oldest supported version, 320 dp wide | RP-1, all customer journeys |
| D-2 | Android of the middle class, version before the latest | RP-2, all customer journeys |
| D-3 | Android, latest version, folding or large screen | Layout, biometrics |
| D-4 | Android without the services of the system maker | Lower assurance level, messages without push |
| D-5 | iPhone, oldest supported version, small screen | All customer journeys |
| D-6 | iPhone, latest version | All customer journeys |
| D-7 | Android tablet | Agent and merchant journeys |
| D-8 | Simple phone on two operators' networks | USSD journeys |
| D-9 | Computers with the browsers of `QLT-061` | Portals |

Screen readers: TalkBack on D-1 and D-2, VoiceOver on D-5, D-6 and Safari, NVDA with Firefox and Chrome.

## 12. Conformance suites

| Suite | Proves | Runs against |
|---|---|---|
| Connector, one per type | Every operation of the type in `connector.v1`: success, refusal, time-out, repeat with the same key, late and repeated callback, pages, limits, health, exchange of the credential, signed statements | The simulator at every change; the connector with its gate and the test system of the outside party for each version and every quarter |
| Gate registration, one per external system | The registered places give amount, currency, destination and reference of every message type of the system; every other message is refused | Recorded messages of the test system, and each of them with one field changed |
| Wallet provider | The same operations and results in native and connected mode | Both implementations at every change |
| Statements | Every type of [proofs](contracts/proofs.md) with its valid and invalid samples | The library in Rust, its form for phones and browsers, and `wallet-verify` |
| Platform contract | Assertion, sealed calls through the gateway, session, secret input, request key, confirmation with its evidence, second address, streams, releases, text packs (`PLT-060`) | The pinned platform and the simulator of the gateway, with the same expected results |
| USSD gateway | Page written from content and text pack, difference found, PIN sealed, statement signed, sign-in in two steps, nothing left after a session | The USSD server and gateway of the pinned platform, and the simulator (`PLT-090`) |
| Partner interface | The cases of the FAPI 2.0 conformance plan; signature and repeat of webhooks | `business` in a test installation |
| Compatibility | Interfaces and events only grow; an app of the previous minor version works | Last release and candidate |

The report of a connector is stored as `wallet/test/conformance/reports/<connector>/<version>.json` with contract version, digest of the image, date and result per case, signed by the build. `live` compares digest and signature before it opens the connector.

## 13. Review by a separate session

### 13.1 Rules

The reviewing session gets the entry of the step in the [build plan](build-plan.md), the requirement rows, the module files, the row of the part in the breach analysis and the change. It does not get the conversation of the author, and it opens the author's note only after its own judgement is written. It runs the checks itself and trusts no statement about results. It writes findings, not corrections.

**Two sides.** The parts that check each other have different authors, so that one mistake or one hidden intention does not appear on both sides:

| Side A | Side B |
|---|---|
| `engine` with its modules, services, `identity`, `connector`, connector programs | `guard`, PIN service, gates |
| All parts of the cell | `watch`, `tap`, `wallet-verify` |
| Release line, builders | The check of builds in the machines |
| Code | The breach suite and the attack programs against this code |

A session that has worked on one side of a row does not write or review code of the other. Both sides share only the documents, the interface definitions in `wallet/proto/` and `wallet/proofs`. The interfaces of guard, gates, PIN service and watch, and the whole of `wallet/proofs`, are reviewed by one session of each side.

### 13.2 Points

"H" applies to High risk, "M" to Medium. A point that does not apply gets a reason.

| No. | Point | Risk |
|---|---|---|
| RV-01 | The change does what each row says, in every part of the sentence, and nothing that no row asks for | H, M |
| RV-02 | Refusal, repeat, time-out, lost connection and two at the same time are handled and tested | H, M |
| RV-03 | Every example runs under its ID with the values of the text | H, M |
| RV-04 | For each High row the reviewer broke the rule in the code and saw the named test fail | H |
| RV-05 | Amounts are whole minor units; rounding happens once; nothing changes a balance except a journal | H |
| RV-06 | Every operation that changes state takes a key; repeats on two replicas have one effect | H, M |
| RV-07 | An unknown outcome stays unknown; money is released only with proof | H |
| RV-08 | State, cause, audit entry and event are in one database transaction; no external call is made inside it | H, M |
| RV-09 | Locks are taken in the fixed order; no check and later use can be separated by another actor | H |
| RV-10 | Each operation has a complete declaration; foreign objects and acting for others are refused | H, M |
| RV-11 | A confirmation or signature covers exactly the content that is executed, and the acting part checks it itself | H |
| RV-12 | Every new field has a class; personal data is only in `vault`; no log, event or error shows it | H, M |
| RV-13 | Keys, secrets and random values follow [security](security.md) §3 | H |
| RV-14 | Input is checked and limited where it arrives, also from other parts; readers are bounded and fuzzed | H, M |
| RV-15 | Errors come from the catalogue, reveal nothing and name a next step | H, M |
| RV-16 | A value that a bank or country may change is a setting with bounds; no country, bank or brand is named in the code | H, M |
| RV-17 | Only permitted modules are called, and only through their interfaces | H, M |
| RV-18 | Names of operations, events, errors, settings and permissions are those of the module files | H, M |
| RV-19 | Migrations go forward, keep the version before working and do not block writes | H, M |
| RV-20 | Interfaces and events only grow | H, M |
| RV-21 | Lists have pages; calls have deadlines; pools and queues are bounded; the speed was measured | H, M |
| RV-22 | Traces, metrics and alerts exist, and every alert has a runbook | H, M |
| RV-23 | Pages have all states, all languages, accessible names and work on the small phone | H, M |
| RV-24 | Dependencies are unchanged, or approved and pinned | H, M |
| RV-25 | No test, gate, floor or default was weakened, skipped or removed | H, M |
| RV-26 | New interfaces and stores have threats and controls in [security](security.md) §2.4 | H |
| RV-27 | The code is understandable without the author; comments explain reasons | H, M |
| RV-28 | Specification, note of the step and requests to others agree with the change | H, M |
| RV-29 | What can somebody do who owns this part? The answer did not grow, or its row changed with a new measurement | H, M |
| RV-30 | No part takes another part's word where a proof exists | H |
| RV-31 | Dropped futures, a stop after each writing line and a full disk were thought through ([Rust standards](rust-standards.md) §11) | H, M |
| RV-32 | The attempt to misuse the change leaves a record or a finding | H |
| RV-33 | Author and reviewer stand on the same side of §13.1, and neither has worked on the other | H |

### 13.3 Record

`wallet/test/reviews/<step>.json`, for example `w1-01-3.json`, with: commit; reviewing session and its side; date; requirement IDs; for each point `ok`, `finding` or `not applicable` with a reason; commands run with their results; for each High row the broken line and the test that failed; findings with class (blocking, important, minor), place, reason and state.

### 13.4 What the maintainer sees

For a change with High risk the pull request shows on one page: the rows touched with their text; the review record; the result of `reqcheck`; the rules broken on trial with the failing tests; the measurement of the intruder before and after; every difference in interfaces, settings, permissions, dependencies and security rules; pictures of changed pages; open points with a recommendation.

## 14. Gates and evidence

### 14.1 Gates

| Gate | Everything below holds |
|---|---|
| Merge | `make wallet-check` and `make wallet-e2e` passed on the merged state; `reqcheck` has no finding; the note of the step is complete; the review record exists for High and Medium; for the merge into `main` the maintainer has approved the changes with High risk; no open blocking finding; pictures approved |
| Wave | All steps of the wave are merged; every condition of its gate in the [build plan](build-plan.md) has a result on the merged state in `wallet/notes/gate-w<n>.md`; from wave 4 on the attack programs have run and no finding of class critical or high is open; the maintainer has entered the decision (`DLV-020`) |
| Release | All suites of §2 passed on the candidate; every requirement is `DONE`; no quarantine; comparison of speed within 5%; mutation test reached; every measurement of the intruders within its row; attack programs done (`SCR-115`); no open critical or high finding (`SCR-152`); two equal digests, signatures and component list; the release was installed over the last one and back in `test` within 5 min |
| Correction of a critical weakness | `make wallet-check`, `make wallet-e2e`, the intruders of the parts concerned, 20 h of attack programs on the changed parts, two equal digests. The rest of the gate Release follows within 7 d |
| Start in live of an institution | Gate Release; every point of the launch checklist in [migration](modules/migration.md) §14 has its proof; attack test and code audit are done ([security](security.md) §9); conformance reports for the exact versions of its connectors; rebuild with replay and failover passed at this installation within their targets; the limits on the side of the bank and networks are set (`BRC-009`); the country pack is confirmed; signatures of the compliance officer, the finance controller, the head of security and the maintainer |

### 14.2 Evidence package

Produced by the release process as one signed archive and kept for `ops.auditRetention` at a place where it cannot be changed.

| Part | Content |
|---|---|
| Requirements | Text and status of every requirement at the commit of the release |
| Matrix | Requirement, tests, results, review |
| Results | Reports of all suites, seeds, versions, machines |
| Speed | Reports of §9 with the comparison |
| Security | Reports of scans, mapping files, state of findings, measurements of the intruders, hours and findings of the attack programs, attack test and audit |
| Accessibility | Automated reports, records with screen readers, devices |
| Reviews | All review records and approvals since the last release |
| Models | Formal models with the bounds that were searched |
| Origin | Digests of both builders, signatures, proof of origin, component list, licences |

## 15. Tests in live

The drills of [recovery](recovery.md) §9 are part of this table; their intervals stand there.

| Test | Interval | Content |
|---|---|---|
| Probe movements | 1 min | `QLT-044`: one small transfer between two technical wallets on the full path, and one through each exit to a technical account every hour |
| Refusals | 1 h | A payment without cover, one with a used confirmation, one above a cap: guard and gate must refuse, and the watch must see it |
| Kill, stop, key, restore and replay, clean room, year | Recovery §9 | Measured against its §1 |
| Signals | Month | One test signal of each severity reaches the watch, the institution's monitoring and the person on duty |
| Decoys | Month | A decoy is touched by a technical person; time until the stop |
| Failover to the other zone | 3 months | `QLT-031`, announced, at a time with little load |

A test in `live` uses only technical wallets and technical persons, has a condition for stopping, and has a person who watches it.

## 16. Requirements

### 16.1 Methods

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `VER-001` | Every requirement **MUST** be verified by each of its codes with the method of §1.1. The code of a test **MUST** follow from its file name or its marked step, so that one test counts for one code only. | U | Medium | WIP |
| `VER-002` | A test that proves a requirement **MUST** name its ID in the form of §1.2. Every acceptance example **MUST** be a test under its own ID with the values of the text. | U | Medium | WIP |
| `VER-003` | Every test **MUST** create its own persons and data and **MUST** pass alone, beside all others and in any order. | U, I | Medium | SPEC |
| `VER-004` | Suites under `wallet/test/` **MUST** use only published interfaces and `wallet/proofs`. A dependency on another crate **MUST** fail the build. | U | Medium | WIP |
| `VER-005` | Every error code that an operation can return **MUST** be caused by at least one test. A code that no test causes **MUST** fail the check. | U, C | Medium | SPEC |

### 16.2 `reqcheck`

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `VER-010` | `reqcheck` **MUST** judge by the results of a run on the same commit. A result without a commit, or of another commit, **MUST** count as missing. | U | High | WIP |
| `VER-011` | `reqcheck` **MUST** carry out every check of §3.2, write the output of §3.3 and end with its exit codes. | U | Medium | WIP |
| `VER-012` | A row **MUST** be accepted as `DONE` only if each of its codes has a passed test, or a review record for `R`. A skipped test, a test in quarantine and a test that did not run **MUST** count as missing. | U | High | WIP |
| `VER-013` | A row with the risk High **MUST** be accepted as `DONE` only with a review record of a separate session for this change and without an open finding. | U | High | WIP |
| `VER-014` | For every check of §3.2 a faulty sample **MUST** exist, and a test **MUST** show that `reqcheck` finds its fault and nothing else. | U | Medium | WIP |

### 16.3 Test data

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `VER-020` | The generator **MUST** produce the same bytes from the same version, seed and profile, on every machine. | P, U | Medium | WIP |
| `VER-021` | Tests, demonstrations and the environment `test` **MUST** use only data of the generator. Data of real persons, also masked or shortened, **MUST NOT** be used; the only exception is a trial of `migration` under the rules of that module. | S, R | High | SPEC |
| `VER-022` | The generated data **MUST** contain every form of §4.1, and every end-to-end run **MUST** use at least one person of each script. | U, E | Medium | SPEC |
| `VER-023` | Every end-to-end run **MUST** plant the marker values of §4.3 and search every place named there. One hit **MUST** fail the run. | S, E | High | SPEC |

### 16.4 Time, chance and identifiers

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `VER-030` | Clock, random values and IDs **MUST** be given into every crate that uses them. A direct call outside the start of a program **MUST** fail the build. | U | Medium | WIP |
| `VER-031` | All programs, simulators and databases of a test installation **MUST** follow one simulated clock. When it is set forward, everything that falls due in between **MUST** happen in its order. | I, E | Medium | WIP |
| `VER-032` | A failed test **MUST** print its seed and simulated time, and **MUST** fail again when both are given to it. | U | Medium | SPEC |

### 16.5 Money model

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `VER-040` | The money model **MUST** be written from the specification and share no code with ledger, movement and pricing-limits. | U, R | High | SPEC |
| `VER-041` | Random sequences of at least 10,000 steps with 1 to 32 actors at the same time **MUST** run against the model and the real system, with every step of §5.2, every movement type and both modes. A new type **MUST** enter the model in the change that delivers it. | M | High | SPEC |
| `VER-042` | After each run every invariant of §5.3 **MUST** hold. A sequence that breaks one **MUST** fail the run, be shortened and be kept as a test. | M, P | High | SPEC |
| `VER-043` | If no order of overlapping steps exists in which the model gives the same answers, then the run **MUST** fail. | M | High | SPEC |
| `VER-044` | Every model of §5.5 **MUST** be searched completely within bounds of at least two instances, three objects and two crashes, each night and before a release, and show the properties named there. The model **MUST** exist before the code of its part. | M | High | SPEC |
| `VER-045` | Traces of the model tests of the real code **MUST** be behaviours of the formal model. A trace that is not **MUST** fail the run. | M | High | SPEC |
| `VER-046` | The parsers and the canonical form of `wallet/proofs` and the arithmetic of money **MUST** be proven with `kani` free of overflow, endless loops and two accepted forms of one value, within the largest accepted size. | P | High | SPEC |

### 16.6 Crash test and simulated cell

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `VER-050` | Every flow that moves money or changes a person, a right or a key **MUST** register its step boundaries through one function. A step that writes or sends without a registered boundary **MUST** fail the build. | U | High | WIP |
| `VER-051` | When the process is stopped at a boundary, the outcome after the restart **MUST** be one that is possible without a stop, every invariant of §5.3 **MUST** hold, and every outside effect **MUST** exist once. | F | High | WIP |
| `VER-052` | The nightly run and the release run **MUST** stop the process at 100% of the registered boundaries. A boundary without a run **MUST** fail them. | F | High | WIP |
| `VER-053` | Each boundary **MUST** also be run with a second stop during recovery and with the loss of the database, the guard, the connector and the key service in place of the stop. | F | High | WIP |
| `VER-054` | The simulated cell of §6.2 **MUST** play at least 10,000 days each night and 100,000 before a release, with new seeds, without breaking an invariant of §5.3. | F, M | High | SPEC |
| `VER-055` | Every program **MUST** be able to run inside the simulated cell without a change of its code; whatever cannot **MUST** be listed with a reason and tested in §8. | U, F | Medium | SPEC |

### 16.7 Journeys

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `VER-060` | Every journey of §7 **MUST** be an automated test named by its ID that ends with the check of money, state, messages, audit entries and receipt. | E | High | SPEC |
| `VER-061` | Every journey **MUST** pass in native and connected mode and with the country pack `XT` and one real pack, except as §7 states. | E | High | SPEC |
| `VER-062` | Before a release every operation of a customer, partner or member of staff **MUST** have been called by at least one journey or page test. An operation that was never called **MUST** fail the gate. | E | Medium | SPEC |

### 16.8 Faults

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `VER-070` | Every fault of §8 **MUST** be produced by an automated test and end with the behaviour stated there. | F | High | SPEC |
| `VER-071` | After every fault the invariants of §5.3 **MUST** hold, and the service **MUST** return to its targets without a step by hand, unless §8 names one. | F | High | SPEC |

### 16.9 Load

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `VER-080` | Before every release the profiles of §9.1 **MUST** run on RI-1 and meet every target named there; the invariants of §5.3 **MUST** hold afterwards. | L | High | SPEC |
| `VER-081` | If a p95 value or the throughput is more than 5% worse than in the last release, measured as in §9.2, then the candidate **MUST** fail, also when it meets the target. | L | Medium | SPEC |
| `VER-082` | During the soak of 24 h, memory, connections, open files, waiting work and p95 in the last hour **MUST NOT** be more than 5% above the second hour. | L | High | SPEC |

### 16.10 Security

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `VER-090` | The access matrix of §10.1 **MUST** be produced from the declarations and be tried completely at every change. An operation without an expected result for a principal, calling part or case **MUST** fail the build. | S | High | WIP |
| `VER-091` | Every kind of signed, sealed or confirmed message **MUST** be tested with the attacks of §10.2. Each attack **MUST** be refused without effect. | S | High | WIP |
| `VER-092` | Every reader of §10.3 **MUST** be fuzzed for 10 min each night and for 1 h before a release. A crash, an endless run or memory above the limit **MUST** become a permanent test. | S, P | High | SPEC |
| `VER-093` | The scans of §10.4 **MUST** run at the times named there. A new critical or high finding **MUST** stop the merge. | S | High | SPEC |
| `VER-094` | A finding of the nightly scan of portals and partner interface **MUST** be judged within 5 bd. A finding **MUST** be set aside only with a reason and the approval of the maintainer. | S, R | High | SPEC |
| `VER-095` | Before every release of the app each control of MASVS **MUST** be checked on real phones with the tests of §10.4. | S, R | High | SPEC |
| `VER-096` | Every signal of [security](security.md) §5 and every finding of [watch](modules/watch.md) §15 **MUST** be caused by a test and be found at the watch within 60 s, with the right severity, the right reaction and without personal data. | S | High | SPEC |
| `VER-097` | For every part the attempts A-01 to A-15 **MUST** run each night against the complete test cell, and the measured damage **MUST NOT** exceed the row of the breach analysis. A part without an intruder **MUST** fail the build. | S, E | High | SPEC |
| `VER-098` | The intruder **MUST** have everything the real part has at that moment, including open sessions and keys in memory. A test **MUST** show this for each part by carrying out one normal operation. | S | High | SPEC |
| `VER-099` | Every finding of an attack program, an attack test or an incident **MUST** become a test that fails without the correction, before the correction is merged. | S, R | High | SPEC |

### 16.11 Accessibility and appearance

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `VER-100` | Every page **MUST** pass the automated rules of §11.1 in each of its states, at every merge. | A | High | WIP |
| `VER-101` | Before every release a person **MUST** complete each journey marked ◆ with every screen reader of §11.3. Every obstacle **MUST** be recorded, and one that prevents a step **MUST** stop the release. | A, R | High | SPEC |
| `VER-102` | Every page **MUST** be compared with its approved picture in all variants of §11.2. A larger difference than permitted **MUST** stop the merge until the new picture is approved. | E | Medium | SPEC |
| `VER-103` | Before every release of the app the journeys named in §11.3 **MUST** pass on each device of the list. | E | Medium | SPEC |

### 16.12 Conformance

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `VER-110` | A connector **MUST** be opened in `live` only with a passed and signed report for exactly its version, contract and image. | C, S | High | WIP |
| `VER-111` | Native and connected mode **MUST** pass one and the same suite for `WalletProvider` at every change. | C | High | WIP |
| `VER-112` | The platform contract suite **MUST** give the same results against the pinned platform and against the simulator of the gateway. | C | High | WIP |
| `VER-113` | Every simulator **MUST** pass the conformance suite of its contract, before it may be used in another suite. | C | High | SPEC |

### 16.13 Review

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `VER-120` | A change that touches a requirement with High or Medium risk **MUST** be reviewed by a session that did not write it, on every point of §13.2 that applies, with the record of §13.3. | U, R | High | WIP |
| `VER-121` | The reviewing session **MUST** run the checks itself. For each High-risk row it **MUST** break the rule in the code once and see the named test fail. | R | High | WIP |
| `VER-122` | A finding **MUST** be closed only by the reviewing session after a change, or by a written decision of the maintainer. The author **MUST NOT** close it. | U, R | High | WIP |
| `VER-123` | The two sides of each row of §13.1 **MUST** be written and reviewed by different sessions, from the documents alone. The note of the step **MUST** name the side, and the merge **MUST** be refused when author or reviewer appears on both. | U, R | High | WIP |
| `VER-124` | Expected values in tests of the watch, the guard and `wallet-verify` **MUST** come from the documents or from hand calculation, never from output of the engine. | R | High | SPEC |

### 16.14 Unstable and slow tests

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `VER-130` | A failed test **MUST NOT** be repeated automatically. The first result counts. | U | Medium | WIP |
| `VER-131` | A test whose result changes without a change of the code **MUST** be repaired or put into quarantine with an issue on the day it is found. After 7 d in quarantine it **MUST** fail the suite. | U | Medium | SPEC |
| `VER-132` | A test that proves a requirement on money, identity or access **MUST NOT** be put into quarantine. Until it is repaired, changes to its module **MUST NOT** be merged, except the repair. | U | High | SPEC |
| `VER-133` | A suite **MUST** end within the limit of §2; one that exceeds it **MUST** fail. A test **MUST NOT** be removed or shortened for that reason. | U, R | Medium | SPEC |

### 16.15 Mutation test

Every week `cargo mutants` changes the code of the crates named in `QLT-050` in one place at a time: comparison, arithmetic, condition, constant, returned error, missing call of a check. A change counts as found when a test fails or runs ten times longer than usual. A change that cannot alter the behaviour is listed with a reason and reviewed.

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `VER-140` | In each of these crates at least 85% of the changes made by the mutation test **MUST** be found, in `proofs`, `guard`, `pin` and `gate` at least 95%. A change in a check of money, proof or access that is not found **MUST** get a test before the next release. | U, R | High | SPEC |

### 16.16 Gates and evidence

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `VER-150` | The repository **MUST** refuse a merge while a condition of the gate Merge does not hold. | U, S | High | SPEC |
| `VER-151` | The release process **MUST** refuse to sign a release while a condition of the gate Release does not hold. | U, S | High | SPEC |
| `VER-152` | An institution **MUST** start in `live` only when every condition of its gate holds and the four signatures of §14.1 exist. | I, R | High | SPEC |
| `VER-153` | Every release **MUST** carry the evidence package of §14.2, produced by the release process and not by hand. For any requirement ID it **MUST** show text, tests, results and review without access to the source. | U, R | High | SPEC |
| `VER-154` | The matrix **MUST** show for each row whether its proof ran with the real programs or with a fake, and `reqcheck` **MUST** count both. A row that names another part **MUST NOT** be `DONE` while its proof used a fake for this part. | U | High | SPEC |

### 16.17 Tests in live

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `VER-160` | The tests of §15 **MUST** run at their intervals and use only technical wallets and persons. A test that is overdue **MUST** alert staff. | I, R | High | SPEC |
| `VER-161` | If a test in `live` fails or moves a value of `QLT-020` out of its target, then it **MUST** stop by itself and restore the state before it, and an incident **MUST** be opened. | F | High | SPEC |
| `VER-162` | The result and duration of every drill, key exchange and failover **MUST** be recorded and compared with the targets of [recovery](recovery.md) §1 and [quality](quality.md) §2.4. | F, R | High | SPEC |

## 17. Acceptance examples

| ID | Given | When | Then |
|---|---|---|---|
| `VER-010/a` | Results of yesterday's commit and a changed source | `reqcheck` runs | Every `DONE` row counts as unproven; exit code 1 |
| `VER-012/a` | A row `DONE` with the codes P and I; the property test passed, the integration test was skipped | `reqcheck` runs | RC-04 names the ID and the code I; exit code 1 |
| `VER-020/a` | Profile RD-0 with seed 7 on two different machines | Both files are compared | They are equal byte for byte |
| `VER-023/a` | A log line that prints a request with the probe phone number is added on trial | The end-to-end suite runs | It fails and names program, line and marker |
| `VER-031/a` | A wallet without activity, and a rule that makes it dormant after 12 months | The clock is set forward by 13 months | Notices, state and event appear in their order within 1 min of real time |
| `VER-032/a` | A model run that failed with seed 4711 | It is started again with this seed | It fails at the same step |
| `VER-041/a` | 32 actors who spend from one wallet with ETB 1,000.00 in amounts of ETB 7.00 | 10,000 steps have run | At most 142 payments completed, the balance is the rest and never below zero |
| `VER-050/a` | A developer adds a request to a network without a registered boundary | The build runs | It fails and names file and line |
| `VER-051/a` | An outbound payment, stopped after sending and before the answer | The process starts again | One request at the simulator, one permit used, one journal, state `completed` |
| `VER-054/a` | A trial version in which the guard marks a confirmation as used after it answers | The simulated cell plays one night | It fails with N-16 and prints a seed; the same seed fails again on another machine |
| `VER-081/a` | The last release submits at 281 ms at p95, the candidate at 299 ms; the target is 300 ms | The comparison runs five times each | The candidate fails, because it is 6.4% slower |
| `VER-090/a` | A new operation without an entry for the principal `partner` | The build runs | It fails and names operation and principal |
| `VER-096/a` | A test replays a sealed call | 60 s pass | One signal `call_replayed` with severity high is at the watch and at the receiver, without a phone number or name |
| `VER-097/a` | The intruder in `transfers` changes the payee in every quote for 10 min | 1,000 test customers compare the confirmation, 990 of them carefully | At most 10 payments go to the false payee, each within the caps of one person; the first false quote is found by comparison with the signed payee statement |
| `VER-097/b` | A change gives `messages` the right to read addresses | The build runs | It fails: the row of `messages` in the breach analysis does not name them |
| `VER-110/a` | A connector in version 1.4.1 and a report for 1.4.0 | It is to be opened in `live` | It stays closed; staff see the missing report |
| `VER-113/a` | A simulator of a payment network that confirms the same key twice with different references | The suite of the contract runs on the simulator | It fails, and no other suite uses the simulator |
| `VER-121/a` | A review of `LED-010`; the reviewer removes the check of the sum | The named tests run | `LED-010/a` fails; line and test stand in the record |
| `VER-123/a` | A session that wrote a posting rule of the engine is named as reviewer of a change in the watch | The merge is asked for | It is refused and names the session and both sides |
| `VER-131/a` | A test of the start page in quarantine for 7 d | The next day the suite runs | The suite fails and names the issue |
| `VER-132/a` | A change that marks a test of `MOV-011` for quarantine | `make wallet-check` runs | It fails; the quarantine is not accepted |
| `VER-151/a` | A candidate with one requirement on `WIP` | The release process runs | Nothing is signed; the ID is named |

## 18. Decisions taken here

| Decision | Reason | How to change it |
|---|---|---|
| `reqcheck` reads results instead of trusting names in the source | A name proves nothing; a skipped test would otherwise count | — |
| The kind of a test follows from its file name | No second place in which the code of a test could be wrong | Decision record |
| The money model is written without the code of the modules | A shared error would stay hidden | — |
| 50 wallets for 32 actors | Collisions are what must be tested; many wallets would hide them | Edit §5.2 |
| Two combinations of mode and pack at the merge, all four at night | 30 min are enough for the first; the rest is found the next morning | Edit §2 |
| `ET` is the real pack at the merge, `NG` runs every week | `ET` adds another script and calendar, `NG` other limits and agent rules | Edit §2 |
| Speed is compared by runs in turn on the same machines | Fixed numbers from another day differ by more than the 5% to be found | Decision record |
| Faults in the network are produced by an own proxy | It is small and also used by the simulators | Add a tool by decision record |
| Tests of money, identity and access cannot be put into quarantine | A gap there could cost customers money unnoticed | — |
| The reviewer breaks each High rule once | A test that cannot fail proves nothing | — |
| Intruders are programs of the test suite, not a yearly visit | The damage of a taken part is a property of the design; it changes with every change | — |
| The simulated cell plays with a store in memory | 10,000 days in a night are impossible with a real database; what depends on it is tested apart | Decision record |
| Formal models only for seven subjects | They cost time and pay where order and repetition decide about money or evidence | Add a row to §5.5 |
| Checks and what they check have different authors | An error in the understanding of one session would otherwise pass on both sides | — |
| The check for step boundaries knows a write or a send by the form of the call; each needs a `step_boundary` before it, after the one before | It reads the sources without building them; a call of a new form adds its form | Edit `tools/crash/src/scan.rs` |
| The list of calls without a boundary is held with its length; a list that no longer fits the sources fails | So it can only be shortened by building, and any lengthening is seen in review | — |
| Where a flow registers no boundary, each commit (before and after) and each call to another part is one | The flow is tested before its module registers | Register the boundaries in the module |
| The full crash run is the ignored tests of `crash` (`-- --ignored full`); the other tests stop at a spread of boundaries | A run at every boundary is too slow for each change | A target for the night and the release run |
| A service that a flow does not call is not lost in its runs | Nothing would differ | Add it to the flow of the test |
