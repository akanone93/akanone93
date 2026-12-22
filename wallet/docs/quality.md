# Quality Requirements (`QLT`)

Targets for speed, capacity, availability, recovery, observability and maintainability. The quality model follows ISO/IEC 25010. A target without a measurement in CI, on the reference installation or in operation does not count as met.

## 1. Where targets are measured

| Name | Definition |
|---|---|
| **RI-1**, reference installation | Database primary with 16 vCPU, 64 GB memory and solid-state storage of at least 20,000 synchronous writes per second; one synchronous replica in another zone; three nodes with 8 vCPU and 16 GB for `wallet-server`; at most 2 ms between zones |
| **RD-1**, reference data | One institution with 2 million customers, 5 million wallets, 300 million movements and 1.2 billion ledger lines, produced by a seeded generator |
| **RL-1**, reference load | Mix of 70% reads, 12% quotes, 10% internal transfers, 5% payments through networks, 3% other changes; arrival times random; 10% of movements touch the 100 busiest accounts |
| **RP-1**, small phone | Android phone with 2 GB memory and a processor of the lowest class supported by the platform; network of 400 kbit/s, 400 ms round trip, 2% loss |
| **RP-2**, middle phone | Android or iOS phone of the middle class on 4G with 60 ms round trip |

Server times are measured at the edge of `wallet-server`, without the time external systems need. Percentiles are taken over at least 30 minutes of load.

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
| `QLT-010` | A file of 10,000 payments **MUST** be checked within 30 s and executed within 10 min, without raising the latency of other customers above its target. | L | Medium | SPEC |

### 2.2 Capacity

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `QLT-015` | RI-1 with RD-1 **MUST** sustain 500 movements per second for 1 h and 1,500 per second for 10 min with every target of §2.1 met. | L | High | SPEC |
| `QLT-016` | The ledger alone **MUST** post at least 3,000 journals per second on RI-1, and at least 500 credits per second to one single account. | L | High | SPEC |
| `QLT-017` | One installation **MUST** support 200 institutions and 10 million customers by adding nodes, without a change to the software. | L, R | Medium | SPEC |
| `QLT-018` | Tables that grow with use (journals, lines, movements, events, audit) **MUST** be partitioned by month. A closed partition **MUST** be movable to cheaper storage and stay readable. | I, L | Medium | SPEC |
| `QLT-019` | An institution with 100,000 customers **MUST** run on three nodes with 4 vCPU and 16 GB each, including the database. | L | Low | SPEC |

### 2.3 Availability

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `QLT-020` | Sign-in and movement of money **MUST** be available at least 99.95% of each month, all other customer operations at least 99.9%, measured by probes from outside and by the share of failed requests. Planned work counts as unavailability. | L, R | High | SPEC |
| `QLT-021` | Upgrades, schema changes, key changes and configuration changes **MUST** run without interruption of service. | F, E | High | SPEC |
| `QLT-022` | The loss of one process, node or zone **MUST NOT** lose an accepted instruction, and service **MUST** return to its targets within 30 s. | F | High | SPEC |
| `QLT-023` | Each external system **MUST** have its own limits on connections, waiting requests and time. A slow or failed system **MUST NOT** delay operations that do not need it. | F, L | High | SPEC |
| `QLT-024` | Under overload, work **MUST** be shed in this order: exports and reports, insights, search, history, marketplace, new quotes. Approved movements and sign-in are shed last. A shed request receives `WLT-0009` with a retry time. | L, F | High | SPEC |
| `QLT-025` | An institution **MUST** be able to announce maintenance or a fault of a service; the app and USSD show it before the customer starts the action. | E | Medium | SPEC |

### 2.4 Durability and recovery

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `QLT-030` | A movement or journal **MUST** be confirmed to a caller only after it is stored durably on the primary database and the synchronous replica. | F | High | SPEC |
| `QLT-031` | Failover to the replica in another zone **MUST** lose no data and complete within 60 s. | F | High | SPEC |
| `QLT-032` | After the loss of a region, service **MUST** be restored in another region within 60 min with at most 30 s of data lost. A procedure **MUST** find movements lost in that interval by comparing with networks, agents' devices and statements. | F, R | High | SPEC |
| `QLT-033` | Backups **MUST** allow a restore to any second of the last 35 days, be encrypted with the institution's key, and be kept in a second place where they cannot be changed. | F, S | High | SPEC |
| `QLT-034` | Every month an automatic drill **MUST** restore the latest backup of each institution to a separate place, run the full ledger proof on it, and record the result and duration. | F | High | SPEC |
| `QLT-035` | After any restore, the external connectors **MUST** stay closed until staff confirm the comparison with each external system. | F | High | SPEC |

### 2.5 Observability

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `QLT-040` | One trace **MUST** connect the request of the app, the gateway, every module, every database call and every external call of a movement, and be found by the movement reference. | E | Medium | SPEC |
| `QLT-041` | The metrics of §3 **MUST** be exported per institution, with bounded labels and without personal data. | I | Medium | SPEC |
| `QLT-042` | Logs **MUST** be structured, carry trace, institution and movement ID, and contain no personal data, secret or message body. A test **MUST** run the end-to-end suite and scan all logs for the personal data it used. | S, E | High | SPEC |
| `QLT-043` | Every alert **MUST** name its effect on customers and link to a runbook. An alert that needs no action **MUST** be removed. | R | Medium | SPEC |
| `QLT-044` | In `live`, a probe **MUST** send one small transfer per minute between two technical wallets of each institution through the full path. Probe movements **MUST** be marked and excluded from reports and limits. | E | Medium | SPEC |
| `QLT-045` | A service-level page **MUST** show, per institution, the targets of §2.3, the remaining error budget and the age of the last ledger proof, reconciliation and restore drill. | E | Medium | SPEC |

### 2.6 Maintainability

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `QLT-050` | Line coverage **MUST** be at least 80% for each package and 95% for `ledger`, `movement`, `pricing`, `identity` and the shared money types. Floors only rise. | U | Medium | SPEC |
| `QLT-051` | Code **MUST** follow the platform's standards for Go, Dart and TypeScript, checked by the same tools with the same settings. | U | Low | SPEC |
| `QLT-052` | `make wallet-check` **MUST** run every check a change needs before review and finish within 10 min on a machine with 8 cores. | R | Medium | SPEC |
| `QLT-053` | A new movement type, fee, limit, country, biller or brand **MUST** be possible without a change to Go code. A test **MUST** add one of each through configuration only. | E | High | SPEC |
| `QLT-054` | A new connector of an existing type **MUST** need no change outside its own folder and configuration. | C | Medium | SPEC |
| `QLT-055` | Every feature switch **MUST** have an owner and a date for its removal, unless it is a setting for institutions. | U | Low | SPEC |
| `QLT-056` | Builds **MUST** be reproducible, and each release **MUST** carry a list of components, a signature and proof of origin, as the platform's release process already does. | U, S | High | SPEC |

### 2.7 Compatibility

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `QLT-060` | The app **MUST** support every Android and iOS version the platform supports. | E | Medium | SPEC |
| `QLT-061` | The portals **MUST** work in the two latest major versions of Chrome, Edge, Firefox and Safari, from 360 px width; dense work pages are designed for 1,280 px and more. | E | Medium | SPEC |
| `QLT-062` | Crash-free sessions of the app **MUST** be at least 99.8%, and the share of sessions without a frozen screen at least 99.9%. Rollouts stop automatically below these values. | E, R | High | SPEC |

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

## 4. Acceptance examples

| ID | Given | When | Then |
|---|---|---|---|
| `QLT-022/a` | RL-1 runs and 1,000 movements are in progress | One node is switched off | Every accepted movement reaches one final state, no movement is executed twice, and p95 is back within target after 30 s |
| `QLT-024/a` | Load at three times RL-1 | The system sheds work | Exports are refused first; approved movements still complete within 2 s at p95 |
| `QLT-032/a` | A region is lost 20 s after the last replicated write | Service starts in the second region | Connectors are closed, the comparison lists the movements of the last 30 s that networks have confirmed, and staff can restore each one as a linked movement |
| `QLT-042/a` | The end-to-end suite uses the name `Zz-Probe-Name` and a known phone number | The suite has finished | Neither value appears in any log, metric, trace or event |
| `QLT-053/a` | A running installation | A country pack for `XT`, a new fee, a new biller and a new movement type are added as configuration | All four work in the end-to-end suite and the source code is unchanged |
