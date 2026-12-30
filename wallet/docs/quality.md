# Quality Requirements (`QLT`)

Targets for speed, capacity, availability, recovery, observability and maintainability. The quality model follows ISO/IEC 25010. A target without a measurement in CI, on the reference installation or in operation does not count as met.

## 1. Where targets are measured

| Name | Definition |
|---|---|
| **RI-1**, reference installation | One cell of the level `own`. Database `core`: primary with 16 vCPU, 64 GB memory and solid-state storage of at least 20,000 synchronous writes per second, one synchronous replica in another zone. Database `vault`: 4 vCPU, 16 GB, with replica. Three machines with 8 vCPU and 16 GB for edge, work, persons, money and connectors. Two machines with 2 vCPU and 4 GB for guard, PIN service, gates and their database. Two machines with 4 vCPU and 16 GB for the watch. At most 2 ms between zones |
| **RD-1**, reference data | One institution with 2 million customers, 5 million wallets, 300 million movements and 1.2 billion ledger lines, produced by a seeded generator |
| **RL-1**, reference load | Mix of 70% reads, 12% quotes, 10% internal transfers, 5% payments through networks, 3% other changes; arrival times random; 10% of movements touch the 100 busiest accounts |
| **RP-1**, small phone | Android phone with 2 GB memory and a processor of the lowest class supported by the platform; network of 400 kbit/s, 400 ms round trip, 2% loss |
| **RP-2**, middle phone | Android or iOS phone of the middle class on 4G with 60 ms round trip |

Server times are measured at the part of the edge that receives the call, with sealing and unsealing, without the time external systems need. Percentiles are taken over at least 30 minutes of load.

### 1.1 Where the time of a payment goes

The targets of §2.1 are divided among the parts. Each part has a benchmark for its share; a change that makes a part slower than its share fails in CI, before the whole becomes slow.

| Step of an internal payment | Share at p95 |
|---|---|
| Open the sealed call, check the pass | 2 ms |
| Six calls between parts | 3 ms |
| Check of the confirmation (`identity`, and PIN service where used) | 15 ms |
| Limits, charges, funds, hold (one transaction) | 25 ms |
| Risk | 60 ms |
| Journal, state, cause, events (one transaction, with the replica in another zone) | 25 ms |
| Seal the answer | 1 ms |
| Reserve | 169 ms |
| **Submission to final state** | **300 ms** |

A payment that leaves needs in addition at most 15 ms for the guard and 5 ms for the gate.

## 2. Requirements

### 2.1 Speed

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `QLT-001` | Reads of balances, history pages and details **MUST** take at most 150 ms at p95 and 400 ms at p99 under RL-1. | L | Medium | SPEC |
| `QLT-002` | A quote **MUST** take at most 250 ms at p95, without external checks. | L | Medium | SPEC |
| `QLT-003` | Submitting an internal movement **MUST** reach its final state within 300 ms at p95 and 800 ms at p99. | L | High | SPEC |
| `QLT-004` | Posting a journal of up to 10 lines **MUST** take at most 25 ms at p99 inside the database. | L | High | SPEC |
| `QLT-005` | A risk decision **MUST** take at most 60 ms at p95; after `risk.decisionDeadline` the rule of the movement type for a missing decision applies. | L, F | High | SPEC |
| `QLT-006` | On RP-1, the time from the customer's approval to the visible final state of an internal transfer **MUST** be at most 2 s at p95. | E, L | Medium | SPEC |
| `QLT-007` | On RP-1, a page **MUST** show its last known content within 500 ms and current content within 2.5 s at p95. | E | Medium | SPEC |
| `QLT-008` | Signing in, seeing the balance and sending one transfer **MUST** use at most 100 kB of mobile data in total, without plugin updates. | E | Medium | SPEC |
| `QLT-009` | A portal page **MUST** show its main content within 2.5 s on a 10 Mbit/s connection and answer an input within 200 ms at p75; tables of 10,000 rows **MUST** scroll without dropped frames on a computer with 4 cores. | E, L | Medium | SPEC |
| `QLT-011` | Opening a sealed call and sealing its answer **MUST** take at most 2 ms at p95 together on RI-1, and at most 40 ms at p95 together on RP-1. | L, E | Medium | SPEC |
| `QLT-012` | Guard and gate together **MUST** add at most 20 ms at p95 to a payment that leaves. | L | High | SPEC |
| `QLT-013` | Causes, records, proofs and the change stream **MUST** together raise the p95 of a movement by at most 10% and the write volume of the database by at most 40%, measured with and without them. | L | Medium | SPEC |
| `QLT-014` | Every program **MUST** need at most 64 MB of memory at rest and be ready within 1 s after its start. | L, U | Medium | SPEC |
| `QLT-010` | A file of 10,000 payments **MUST** be checked within 30 s and executed within 10 min, without raising the latency of other customers above its target. | L | Medium | SPEC |

### 2.2 Capacity

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `QLT-015` | RI-1 with RD-1 **MUST** sustain 1,000 movements per second for 1 h and 3,000 per second for 10 min with every target of §2.1 met. | L | High | SPEC |
| `QLT-016` | The ledger alone **MUST** post at least 10,000 journals per second on RI-1, and at least 2,000 credits per second to one single account. | L | High | SPEC |
| `QLT-017` | One installation **MUST** support 200 cells with 10 million customers together by adding machines, without a change to the software. Load of one cell **MUST NOT** change the latency of another. | L, R | Medium | SPEC |
| `QLT-018` | Tables that grow with use (journals, lines, movements, events, audit) **MUST** be partitioned by month. A closed partition **MUST** be movable to cheaper storage and stay readable. | I, L | Medium | WIP |
| `QLT-019` | A cell with 100,000 customers **MUST** run on three machines with 4 vCPU and 16 GB each, including its databases, and two machines with 2 vCPU and 4 GB for guard, PIN service and gates, at one tenth of RL-1 with every target of §2.1 met. | L | Medium | SPEC |

### 2.3 Availability

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `QLT-020` | Sign-in and movement of money **MUST** be available at least 99.95% of each month, all other customer operations at least 99.9%, measured by probes from outside and by the share of failed requests. Planned work counts as unavailability. | L, R | High | SPEC |
| `QLT-021` | Upgrades, schema changes, key changes and configuration changes **MUST** run without interruption of service. | F, E | High | SPEC |
| `QLT-022` | The loss of one process, machine or zone **MUST NOT** lose an accepted instruction, and service **MUST** return to its targets within 30 s. | F | High | SPEC |
| `QLT-023` | Each external system **MUST** have its own limits on connections, waiting requests and time. A slow or failed system **MUST NOT** delay operations that do not need it. | F, L | High | WIP |
| `QLT-024` | Under overload, work **MUST** be shed in this order: exports and reports, insights, search, history, marketplace, new quotes. Approved movements and sign-in are shed last. A shed request receives `WLT-0009` with a retry time. | L, F | High | WIP |
| `QLT-025` | An institution **MUST** be able to announce maintenance or a fault of a service; the app and USSD show it before the customer starts the action. | E | Medium | WIP |

### 2.4 Durability and recovery

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `QLT-030` | A movement or journal **MUST** be confirmed to a caller only after it is stored durably on the primary database and at least one replica in another zone. Where three zones exist, two replicas **MUST** exist, so that the loss of one zone does not stop commits. If no replica can confirm, then the engine **MUST** refuse new movements instead of confirming without one. | F | High | SPEC |
| `QLT-031` | Failover to the replica in another zone **MUST** lose no data and complete within 60 s. | F | High | SPEC |
| `QLT-032` | After the loss of all zones of a cell, service **MUST** be restored at another place within 2 h, and nothing that had a proof 5 s before the loss **MUST** be missing. Movements of these last seconds **MUST** be found by comparison with networks, gates, agents' devices and statements ([recovery](recovery.md) §4). | F, R | High | SPEC |
| `QLT-033` | The archive **MUST** allow a restore to any second of the last 35 days, be encrypted with the institution's key, and lie at a second place under another administration where nothing can be changed or deleted. | F, S | High | SPEC |
| `QLT-034` | Every month an automatic drill **MUST** restore the archive of each cell to an empty cell, replay the movements after the point of trust, run the full ledger proof, compare with the watch, and record result and duration. | F | High | SPEC |
| `QLT-035` | After any restore, every exit **MUST** stay closed until two staff have confirmed the comparison with its external system. | F | High | WIP |

### 2.5 Observability

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `QLT-040` | One trace **MUST** connect the request of the app, every part, every database call and every external call of a movement, and be found by the movement reference. The trace ID travels inside the seal; the platform sees only a number that differs for each call. | E | Medium | WIP |
| `QLT-041` | The metrics of §3 **MUST** be exported per cell, with bounded labels and without personal data. | I | Medium | WIP |
| `QLT-042` | Logs **MUST** be structured, carry trace, institution and movement ID, and contain no personal data, secret or message body. A test **MUST** run the end-to-end suite and scan all logs for the personal data it used. | S, E | High | WIP |
| `QLT-043` | Every alert **MUST** name its effect on customers and link to a runbook. An alert that needs no action **MUST** be removed. | R | Medium | SPEC |
| `QLT-044` | In `live`, a probe **MUST** send one small transfer per minute between two technical wallets of each institution through the full path. Probe movements **MUST** be marked and excluded from reports and limits. | E | Medium | WIP |
| `QLT-046` | Telemetry and the records of the watch **MUST** be separate in program, way and store. The loss of one **MUST NOT** affect the other, and nothing **MUST** be decided about security from telemetry alone. | F, S | High | WIP |
| `QLT-045` | A service-level page **MUST** show, per institution, the targets of §2.3, the remaining error budget and the age of the last ledger proof, reconciliation and restore drill. | E | Medium | SPEC |

### 2.6 Maintainability

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `QLT-050` | Line coverage **MUST** be at least 80% for each crate and 95% for `ledger`, `movement`, `pricing`, `identity`, `guard`, the bookkeeping of the watch, `proofs` and the shared money types. In these crates at least 90% of the faults planted by a mutation tool **MUST** be found by a test. Floors only rise. | U | Medium | SPEC |
| `QLT-051` | Rust code **MUST** follow [rust-standards.md](rust-standards.md), and Dart and TypeScript code the standards of the platform, each checked by tools with settings that are part of the repository. | U | Low | WIP |
| `QLT-052` | `make wallet-check` **MUST** run every check a change needs before review and finish within 10 min on a machine with 8 cores and compiled libraries. A change in one module **MUST** build and run its unit tests within 60 s. | R | Medium | WIP |
| `QLT-053` | A new movement type, fee, limit, country, biller or brand **MUST** be possible without a change to program code. A test **MUST** add one of each through configuration only. | E | High | SPEC |
| `QLT-054` | A new connector of an existing type **MUST** need no change outside its own folder and configuration. | C | Medium | WIP |
| `QLT-055` | Every feature switch **MUST** have an owner and a date for its removal, unless it is a setting for institutions. | U | Low | WIP |
| `QLT-056` | Two builders under different administration **MUST** produce the same digest for every program and image. Each release **MUST** carry a list of components, proof of origin and the signatures of both builders. A program without them **MUST NOT** start in `live`. | U, S | High | SPEC |

### 2.7 Compatibility

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `QLT-060` | The app **MUST** support every Android and iOS version the platform supports. | E | Medium | SPEC |
| `QLT-061` | The portals **MUST** work in the two latest major versions of Chrome, Edge, Firefox and Safari, from 360 px width; dense work pages are designed for 1,280 px and more. | E | Medium | SPEC |
| `QLT-062` | Crash-free sessions of the app **MUST** be at least 99.8%, and the share of sessions without a frozen screen at least 99.9%. Rollouts stop automatically below these values. | E, R | High | SPEC |
| `QLT-063` | Every release **MUST** carry the instructions for installation, daily work, key ceremony, change of version, recovery and leaving the product. A person who did not write them **MUST** have carried out each one with the text alone on the reference installation. | R, E | High | SPEC |
| `QLT-064` | Every release **MUST** name the day until which it gets security corrections. The operations portal **MUST** warn staff from 180 d before this day. | U, R | Medium | SPEC |

## 3. Metrics that matter

| Metric | Meaning | Alert |
|---|---|---|
| `wallet_movement_final_seconds` by type, route | Time from submission to final state | p95 above target for 10 min |
| `wallet_movement_result_total` by type, route, state, reason | Results; the basis of the success rate | Success rate falls by more than 5 points against the same hour of the last 4 weeks |
| `wallet_movement_unknown` by route, age | Movements with an unknown outcome | Any older than `movement.unknownAlertAge` |
| `wallet_ledger_proof_age_seconds` | Age of the last successful proof | Above 26 h |
| `wallet_ledger_difference` | Difference found by a proof | Any value other than 0: page at once |
| `wallet_safeguard_difference` | Wallet balances against safeguarded money | Any unexplained difference |
| `wallet_hold_age_seconds` | Age of open holds | Older than their limit |
| `wallet_reconciliation_open` by source, age | Differences without a decision | Older than `settlement.exceptionDeadline` |
| `wallet_connector_health` by connector | 0 closed, 1 degraded, 2 healthy | Closed for 2 min |
| `wallet_signin_result_total` by method, result | Sign-in success and refusals | Refusals 3 times above normal |
| `wallet_queue_oldest_seconds` by queue | Waiting time of staff work | Above the queue's deadline |
| `wallet_event_lag_seconds` by subscriber | Delay of event delivery | Above 30 s for 5 min |
| `wallet_guard_result_total` by exit, result | Permits and refusals | Any `EVIDENCE_INVALID`, `CONTENT_DIFFERS` or `NOT_OWNER`: page at once |
| `wallet_guard_seconds` | Time of the guard's answer | p95 above 15 ms for 10 min |
| `wallet_cover_lag_seconds` | Age of the last cover | Above 3 s for 1 min |
| `wallet_program_age_seconds` by part | Age of the oldest instance | Above `cell.programLife` |

## 4. Acceptance examples

| ID | Given | When | Then |
|---|---|---|---|
| `QLT-022/a` | RL-1 runs and 1,000 movements are in progress | One machine is switched off | Every accepted movement reaches one final state, no movement is executed twice, and p95 is back within target after 30 s |
| `QLT-024/a` | Load at three times RL-1 | The system sheds work | Exports are refused first; approved movements still complete within 2 s at p95 |
| `QLT-032/a` | All zones of a cell are lost at 10:00:00 | The cell is rebuilt at another place | Every movement confirmed until 09:59:55 exists with its reference. Exits are closed; the comparison lists the payments of the last 5 s that networks have executed, and each is booked with the network's statement as proof |
| `QLT-042/a` | The end-to-end suite uses the name `Zz-Probe-Name` and a known phone number | The suite has finished | Neither value appears in any log, metric, trace or event |
| `QLT-013/a` | RL-1 for 30 min, first with evidence, then with a test build without it | The results are compared | p95 of movements differs by at most 10% |
| `QLT-053/a` | A running installation | A country pack for `XT`, a new fee, a new biller and a new movement type are added as configuration | All four work in the end-to-end suite and the source code is unchanged |

## 5. How the numbers were chosen

The numbers of §2.2 are design targets, twice the need of the largest institution expected in the first two years. The first load test of the ledger (wave W1 of the [build plan](build-plan.md)) confirms them or leads to a decision record with measured values. They are not lowered in silence.
