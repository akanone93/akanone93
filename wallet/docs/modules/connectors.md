# Connectors (`CNX`)

Every request to an external system, and every message from one, takes one way: through this module, a connector program that translates, and a gate that alone can send. The module hands calls on, limits the harm of a slow or failing system, keeps the call log, takes in callbacks and files, and proves with tests that a connector is fit for use. It decides nothing about money and holds no credential. The forms stand in the [connector contract](../contracts/connectors.md); this file says how the system behaves.

| | |
|---|---|
| Module | `connectors` · prefix `CNX` · risk High |
| Depends on | `configuration`; statements of [proofs](../contracts/proofs.md); stop orders of the [watch](watch.md) |
| Used by | `wallets`, `movement`, `pricing-limits`, `settlement`, `identity`, `risk`, `messages`, `onboarding`, `accounts`, `transfers`, `payments`, `cards`, `lending`, `savings`, `merchants`, `business`, `support`, `insights`, `reporting` |
| Package and schema | `wallet/backend/modules/connectors`, package `connector`, schema `connector` in `core`; programs `wallet/connectors/<name>`; SDK `wallet/backend/kit/connector-sdk`; simulator `wallet/backend/tools/wallet-sim` |
| Errors | `WLT-1600` to `WLT-1699` |

## 1. Scope

**In:** use of connectors, calls, enquiries, limits, breakers, call log, callbacks, files, targets of file deliveries, translation of external codes, start of a change of credentials, simulators, conformance, delivered programs, SDK.
**Out:** operations and fields (contract); permits, the gate and its credentials ([guard](guard.md) §4.7); states of money and choice of the route (`movement`); comparison of statements (`settlement`); verdicts on money (`watch`); versions and signatures of documents (`configuration`, `staff`).

## 2. Data

Only the part `connector` reads these tables. No column holds a credential or personal data in clear text. Foreign content that has to wait is **sealed for the connector program**: encrypted with a key that only this program can use, so that the part `connector` cannot read it.

### 2.1 `registration`

One row per connector: one external system with its program and its gate.

| Field | Type | Notes |
|---|---|---|
| `connector_id` | text(40) | `[a-z0-9-]{3,40}`, never reused; also the scope of a stop order |
| `types`, `use` | codes | Types of the contract, one or several; §3.1 |
| `document_id`, `digest` | `cfg_` ID, SHA-256 | Registration in force (§15): what two people have signed |
| `program`, `gate`, `version`, `build_id` | identities, text, SHA-256 | As in the certificates; exactly the build that was tested |
| `manifest`, `manifest_read_at` | JSON, instant | Last description given by the program |
| `callback_path` | text(26) | Random; address `https://<callback host>/cb/<callback_path>` |
| `report_id` | UUID or empty | Conformance report that allowed the use |
| `next_request_number` | 64-bit integer | Rises by 1 with each call |
| `active_since`, `draining_since`, `retired_at` | instants | |

### 2.2 `health` and `breaker`

`health`: `connector_id`, `state` (§3.2), `reason` (`breaker`, `down`, `limited`, `slow`, `hours`, `credential`, `gate`, `manifest_differs`, `staff`, `stop_order`, `restored`), `since`, `checked_at`, `hold_callbacks` (while `paused`, callbacks wait), `changed_by`, `note`.

`breaker`: `connector_id`, `scope` (operation, or target of a file delivery), `state` (§3.3), `opened_at`, `next_probe_at`, `pause`, `good_probes`.

### 2.3 `call`

One row per request key. A call that only reads has an `attempt` and no row here.

| Field | Type | Notes |
|---|---|---|
| `id`, `connector_id`, `operation`, `mode` | | `mode` is `stored` or `direct` (§4.2) |
| `request_key`, `request_number` | UUID, integer | Each unique per connector |
| `owner`, `owner_ref`, `movement_id`, `subject` | package, text, IDs or empty | Module that asked, and what it is about |
| `instruction_id`, `permit_id` | `itr_`, `prm_`, or empty | Set for every call with money |
| `content_hash` | bytes(32) | HMAC-SHA-256 of the content in canonical JSON, key of the cell |
| `state`, `class`, `detail`, `external_ref`, `external_code`, `reason` | | §3.4; last answer and its translation |
| `statement` | text or empty | Signed statement `outcome` |
| `send_before`, `expected_by` | instants | From the owner, with money equal to `not_after`; from the external system |
| `next_attempt_at`, `next_enquiry_at`, `finished_at`, `handed_over_at` | instants | The last: the owner has stored the result |
| `result_evidence` | code | `answer`, `enquiry`, `callback`, `file`, `staff` |

### 2.4 `attempt`

Append only, one partition per day: `call_id` (empty for a reading), `connector_id`, `operation`, `kind` (`request`, `enquiry`, `read`, `probe`), `number`, `purpose`, `sent_at`, `answered_at` (empty until the answer is stored), `class`, `detail`, `external_code`, `request_hash`, `answer_hash`, `masked_messages` (names, numbers and addresses replaced by dots by the program), `version`, `document_id`, `trace_id`. The original messages are in the store of the watch; the hashes lead to them.

### 2.5 `inbound` and `refusal`

`inbound`, one row per callback; a message with several callbacks gives several rows.

| Field | Type | Notes |
|---|---|---|
| `id`, `connector_id`, `name` | | Name of the callback in the contract |
| `message_key`, `callback_ref` | text | Message ID of the sender, otherwise the hash of the message. Unique together per connector |
| `subject_key`, `position` | text, integer or empty | Request key, external reference, card, token or dispute; order within it |
| `received_at`, `occurred_at`, `answer_by`, `handled_at` | instants | |
| `sealed_message` | bytes | `secret`; deleted when the state is final |
| `state`, `call_id`, `answer`, `repeats` | | §3.5; matched call; answer given, sent again to a repeat |

`refusal`: `connector_id`, `at`, `sender_address`, `reason` (`too_large`, `address`, `certificate`, `signature`, `time`, `limits`, `unread`). No content.

### 2.6 `file`

`id`, `connector_id`, `kind`, `direction`, `name`, `size`, `sha256`, `file_number`, `previous_number`, `line_count`, `total_debit`, `total_credit`, `calculated` (values that the format lacks), `state` (§3.6), `next_line` (first line not yet handed over), `faults` (line and code, at most 100), `sealed_file` (deleted when the state is final), `expected_at`, `received_at`, `processed_at`, `added_by` (file brought by hand).

### 2.7 `credential`, `conformance_report`, `target`, `open_item`

- `credential`, what the gate reports, never a value: `connector_id`, `name`, `format`, `fingerprint`, `state` (§3.7), `valid_from`, `expires_at`, `tested_at`, `change_id`.
- `conformance_report`: `id`, `connector_name`, `types`, `version`, `build_id`, `behaviour_hash` (of all settings not marked `x-environment`), `suite_version`, `contract_version`, `against` (`simulator` or the test system), `result` (`passed`, `failed`), `cases` (code, result, duration, remark), `finished_at`, `signature` (key of the environment `test`).
- `target`, a server that receives files or notices: `target_ref`, `connector_id`, `owner`, `subject`, `way` (`sftp`, `webhook`), `host`, `port`, `path`, `sign_in_name`, `host_key_sha256`, `public_key` (of the pair made by the gate), `evidence` (who approved it), `state` (§3.8), `tested_at`, `last_delivery_at`.
- `open_item`: `id`, `connector_id`, `kind` (§17), `subject_ref`, `amount`, `state` (`open`, `decided`), `decision`, `reason`, `decided_by`, `change_id`, `decided_at`.

## 3. States

### 3.1 Use of a connector

The document follows [configuration](configuration.md) §3.1. Its field `use` says what the connector is for:

```mermaid
stateDiagram-v2
  [*] --> prepared
  prepared --> active
  active --> draining
  draining --> active
  draining --> retired
  prepared --> retired
  retired --> [*]
```

| From | To | When |
|---|---|---|
| — | `prepared` | The first document is active. Only description, health checks and test suites run |
| `prepared` | `active` | A release of class `S4`; the checks of `CNX-101` passed |
| `active` | `draining` | A release, usually together with a new connector. No new calls; open work continues |
| `draining` | `active` | A release takes the replacement back |
| `draining`, `prepared` | `retired` | A release; `CNX-112` permits it. The gate destroys its credentials. Final |

### 3.2 Health

```mermaid
stateDiagram-v2
  [*] --> closed
  closed --> healthy
  closed --> degraded
  healthy --> degraded
  degraded --> healthy
  healthy --> closed
  degraded --> closed
  healthy --> paused
  degraded --> paused
  closed --> paused
  paused --> closed
```

| From | To | When |
|---|---|---|
| — | `closed` | Registered, before the first good health check |
| `closed`, `degraded` | `healthy` | Three health checks in a row were `ok`, every breaker is `passing`, the connector is within its hours |
| `closed` | `degraded` | The cause is gone and one health check was good, but a condition of `healthy` is missing |
| `healthy` | `degraded` | The health check answers `limited`; a breaker of another than a main operation blocks; or the 95th percentile of 100 calls is above twice the expected duration |
| `healthy`, `degraded` | `closed` | The breaker of a main operation opened; three health checks failed or one answered `down`; the gate does not answer; a credential was refused; the description differs; outside the hours |
| any other | `paused` | `connector.Pause`, a stop order of the watch, or a restore of the database |
| `paused` | `closed` | `connector.Resume`, or the lift of the stop order. A health check follows at once |

### 3.3 Breaker of an operation

```mermaid
stateDiagram-v2
  [*] --> passing
  passing --> blocking
  blocking --> probing
  probing --> passing
  probing --> blocking
```

| From | To | When |
|---|---|---|
| `passing` | `blocking` | The failures reached a limit of `connector.breaker` |
| `blocking` | `probing` | The pause is over. Each further pause is twice as long, up to the longest |
| `probing` | `passing` | The set number of probes in a row was good. The slots start at a tenth and double every 10 s |
| `probing` | `blocking` | One probe failed |

### 3.4 Call

`done`, `refused`, `not_executed` and `given_up` are final.

```mermaid
stateDiagram-v2
  [*] --> waiting
  [*] --> sending
  waiting --> sending
  waiting --> not_executed
  sending --> waiting
  sending --> done
  sending --> refused
  sending --> accepted
  sending --> unknown
  sending --> not_executed
  accepted --> done
  accepted --> refused
  accepted --> unknown
  accepted --> given_up
  unknown --> accepted
  unknown --> done
  unknown --> refused
  unknown --> not_executed
  unknown --> given_up
```

| From | To | When |
|---|---|---|
| — | `waiting`, `sending` | `connector.StoreCall`; `connector.CallDirect` with an effect outside |
| `waiting` | `sending` | The connector is open, a slot is free, and the attempt is recorded |
| `waiting` | `not_executed` | `send_before` is reached, or the owner no longer wants the request |
| `sending` | `waiting` | Stored call: `not_sent` that is worth repeating, or `busy` without money |
| `sending` | `not_executed` | Every other `not_sent`; `busy` with money, because the permit is used; `busy` of a direct call |
| `sending` | `done`, `refused`, `accepted` | The answer has this class |
| `sending` | `unknown` | The answer has this class, does not come in time, or the process stopped |
| `accepted`, `unknown` | `done`, `refused` | Enquiry, callback, file, or decision of staff with evidence |
| `accepted` | `unknown` | `expected_by` is over and an enquiry does not know the request |
| `unknown` | `accepted` | An enquiry shows that the external system will finish later |
| `unknown` | `not_executed` | As `CNX-016` and `CNX-024` say |
| `accepted`, `unknown` | `given_up` | The owner stops waiting with `connector.CloseCall`; never with money |

### 3.5 Callback

`handled` and `dismissed` are final.

```mermaid
stateDiagram-v2
  [*] --> stored
  stored --> handled
  stored --> waiting
  waiting --> handled
  waiting --> unmatched
  unmatched --> handled
  unmatched --> dismissed
```

| From | To | When |
|---|---|---|
| — | `stored` | Steps 1 to 7 of §4.5 passed |
| `stored`, `waiting` | `handled` | The owner has stored it, or it is older than the last one of its subject and has no effect |
| `stored` | `waiting` | No matching call yet, an earlier callback of the subject is open, callbacks are held, or the owner fails |
| `waiting` | `unmatched` | `connector.matchWait` is over, or the program cannot read it |
| `unmatched` | `handled` | Two people name the call, or a new version can read it |
| `unmatched` | `dismissed` | Staff decide that it concerns nothing here |

### 3.6 Incoming file

`processed`, `refused` and `dismissed` are final. An unchanged repeat makes no new row.

```mermaid
stateDiagram-v2
  [*] --> expected
  [*] --> received
  expected --> received
  expected --> missing
  missing --> received
  missing --> dismissed
  received --> waiting
  received --> processing
  received --> refused
  received --> changed
  waiting --> processing
  changed --> processing
  changed --> dismissed
  processing --> processed
```

| From | To | When |
|---|---|---|
| — | `expected` | The calendar names it for the day |
| —, `expected`, `missing` | `received` | Fetched completely, or added by hand; size and checksum agree |
| `expected` | `missing` | `connector.fileLateAfter` is over |
| `missing` | `dismissed` | Two people confirm that no file will come |
| `received` | `refused` | A check of `CNX-051` or `CNX-058` failed. A corrected file is a new row |
| `received` | `changed` | Another file with this number or name was processed before |
| `received` | `waiting` | An earlier number is missing or not yet processed |
| `received`, `waiting` | `processing` | It is the next in the sequence |
| `changed` | `processing`, `dismissed` | Two people accept it; staff reject it |
| `processing` | `processed` | The owner has stored every line |

An outgoing file is `prepared` when it is written and `sent`, which is final, when `PutFile` is `done`.

### 3.7 Credential in the gate

```mermaid
stateDiagram-v2
  [*] --> prepared
  prepared --> current
  prepared --> rejected
  current --> previous
  previous --> current
  previous --> removed
```

| From | To | When |
|---|---|---|
| — | `prepared` | The gate has made a key pair in the key service, or an administrator of the gates has entered the value at the gate |
| `prepared` | `current` | The change of class `S3` asks for it, and the test passed |
| `prepared` | `rejected` | The test failed. Final |
| `current` | `previous` | Its successor became `current` |
| `previous` | `current` | Two people take the change back within `connector.credentialOverlap` |
| `previous` | `removed` | `connector.credentialOverlap` is over, or "at once" was ordered. Final |

### 3.8 Target of file deliveries

```mermaid
stateDiagram-v2
  [*] --> pending
  pending --> active
  active --> pending
  pending --> removed
  active --> removed
```

| From | To | When |
|---|---|---|
| — | `pending` | `connector.PutTarget`. The gate checks who approved it, makes the key pair and returns the public key |
| `pending` | `active` | The delivery of a test file without customer data succeeded |
| `active` | `pending` | Address, path, host key or key pair was changed |
| `pending`, `active` | `removed` | `connector.RemoveTarget`. The gate destroys the key pair. Final |

## 4. How it works

### 4.1 Four pieces

Between the wallet system and an external system stand four pieces, each a program of its own.

| Piece | One for | Does | Holds |
|---|---|---|---|
| **Part `connector`**: this module | each cell | Routing of calls, time limits, breakers, slots, call log, callbacks in, health | The call log. No credential, no route to the outside, no key for statements |
| **Connector program** | each external system | Translates both ways, reads foreign data in a process without other abilities, checks who sent a callback, signs statements about what it saw | The key of its statements, keys that only check senders. No credential, no route to the outside, no database |
| **Gate** | each external system, in the administration of the [guard](guard.md) | Compares instruction and permit with the finished message, sends, signs what went out and came back | The credential, the addresses, the used permits, its own count |
| **Part `callback`** | each cell | Receives messages of external systems, checks only size and address, stores the original encrypted for the watch, hands it on | Nothing |

```mermaid
flowchart LR
  A[part that asks] -->|request, instruction, permit| C[part connector]
  C -->|connector.v1| P[connector program]
  P -->|finished message, instruction, permit| G[gate]
  G -->|adds the credential, sends| X[external system]
  X -->|callback address| B[part callback]
  X -->|connection held by the gate| G
  B --> C
  P -->|answer, signed statement| C
  C -->|result, statement| A
  G -.->|messages, statement| W[watch]
  P -.->|statement| W
  B -.->|original message| W
```

Only the gate can order money, at one external system and for seconds ([breach analysis](../breach-analysis.md)); therefore it is the smallest piece and belongs to other administrators.

This module calls no other module by itself. The owner of a call, callback or file implements an interface in its own part:

- `CallOwner`: `BuildContent` gives the content of a stored call for each attempt, with instruction and permit where money leaves, or says that it is no longer wanted; `HandleResult` stores a result.
- `CallbackHandler`: `HandleCallback` stores the callback and returns the decision an external system waits for. The owner stands in the contract under "Goes to".
- `FileHandler`: `HandleLines` stores up to 500 lines with their positions. Owners are `settlement`, `movement` for payment states, `cards` for clearing.

### 4.2 Two ways to call

| | `connector.StoreCall` | `connector.CallDirect` |
|---|---|---|
| For | Every call with money; every other change outside that must not get lost | Readings; sessions a person waits for; requests with a secret, such as a one-time code |
| Content | Fetched with `BuildContent` for each attempt, never stored | Comes with the call, never stored |
| Sent again | By the module until `send_before`: after `not_sent`, without money also after `busy` | A reading once after `not_sent`; an effect only by the caller, with the same key |
| Answer | `HandleResult` | Return value; after `accepted` or `unknown` also `HandleResult` later |
| After a crash | Goes on from the last recorded step | An effect is `unknown` and is enquired; a reading is lost |

### 4.3 The way of a call

1. The owner commits its own step, then hands over connector, operation, request key, hash of the content and `send_before`, and repeats this until it is confirmed. The call is `waiting`.
2. The module checks use, health, hours, manifest and limits, takes a slot, gets the content and compares its hash. It records the attempt, sets the call to `sending` and commits. Only now the request goes to the connector program.
3. The program checks instruction and permit, writes the finished message in the language of the external system and hands it to its gate with both statements, or without money with the purpose.
4. The gate reads amount, currency, destination and reference in the finished message and compares them with the permit. It marks the permit as used, adds the credential, sends, signs and stores.
5. The program reads the answer, gives it one of six classes and signs the statement `outcome`. The statement goes with the answer, and separately to the watch.
6. The module stores class, state, statement and hashes in one transaction. A final result goes to `HandleResult` at intervals from 1 s to 5 min until the owner has stored it; after 24 h it stands in the list of failed jobs.

Slots, queues and rates hold for the whole cell; each instance uses an equal share.

### 4.4 What works in which state

| Work | `healthy`, `degraded` | `closed` | `paused` | Stop order | `draining` |
|---|---|---|---|---|---|
| New call with an effect | Sent | `WLT-1601` | `WLT-1601` | `WLT-0018` | `WLT-1601` |
| Stored call that waits | Sent | Waits | Waits | Waits | Sent |
| Reading | Sent | `WLT-1601`, except probes | `WLT-1601` | `WLT-0018` | Sent |
| Enquiry about an open call | Sent | Sent, one at a time | Sent | Not sent | Sent |
| Callback, file | Handed over | Handed over | Handed over; with `hold_callbacks` they wait | Stored, handed over after the lift | Handed over |
| Callback that waits for an answer | The owner decides | The owner decides | The owner decides; with `hold_callbacks` the safe answer | The safe answer | The owner decides |

A stop order for `connector:<id>` closes the whole connector, one for `exit:<code>` only its calls with money of this exit. While `prepared`, only `Describe`, `CheckHealth` and test suites run; after `retired` nothing.

### 4.5 Path of a callback

| Step | Piece | Check or action | If it fails |
|---|---|---|---|
| 1 | `callback` | The address belongs to a connector that is not `retired` | 404, nothing is stored |
| 2 | `callback` | Size at most `connector.callbackMaxSize`; address of the sender as registered and not blocked | 413 `too_large`, 401 `address`, 429 `unread` |
| 3 | `callback` | Stores the original encrypted for the watch and hands it on, sealed for the program | 503, the sender repeats |
| 4 | Program | Proves the sender by the registered method, then the time: within `connector.clockTolerance`, with a signed message ID at most 72 h old | 401 `certificate`, `signature`, `time` |
| 5 | Program | Reads the message within the limits of the contract §8.4, translates it, signs the statement | 200 and an item `message_unreadable` |
| 6 | `connector` | The message was not seen before | 200 and the first answer |
| 7 | `connector` | Stores the callback and commits | 503, the sender repeats |
| 8 | `connector` | If the external system waits, the owner decides and the program writes the answer. Otherwise 200 at once | Safe answer |
| 9 | `connector` | Finds the call by request key, then external reference, then movement reference | `waiting`, then `unmatched` |
| 10 | `connector` | Hands callbacks of one subject over one after another, others at the same time | `waiting`, repeated |

A message on a connection that the gate holds is stored by the gate and takes steps 4 to 10; the program calls `connector.Deliver`. The **safe answers** are `decline` for `AuthorisationRequested`, `rejected` for `PaymentReceived` and `RemittanceReceived`, and `not_possible` for `PayeeCheckRequested`.

### 4.6 From a new connector to use in `live`

1. In `test`, a document with `use: prepared` is activated, and the conformance suite runs against simulator and test system.
2. The document is exported, gets the addresses and codes of `live` and is imported there as `prepared`, the report with `connector.ImportReport`. The credential is entered at the gate.
3. A release sets `use: active`, a change of class `S4`: the checks of §15.2 run, two people sign the digest, one of them in the safety console, and `staff.loosenWait` passes in sight of all who may sign. A small payment between two accounts of the institution then proves the way.

## 5. Requirements

### 5.1 One way through four pieces

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `CNX-001` | The wallet system **MUST** reach an external system of the connector contract only through the part `connector`, the connector program and the gate of this system. The build **MUST** fail when another part opens such a connection. | U, S | High | WIP |
| `CNX-002` | The four pieces **MUST** prove themselves to each other with mutual TLS. If a certificate does not name the identity registered for the connector ID, then the message **MUST** be refused with `WLT-1620`, and staff **MUST** be alerted. | S, C | High | WIP |
| `CNX-003` | A connector program **MUST** run in its own process and image, without a credential of an external system, a database or a route to the outside. It **MUST** reach only the part `connector`, its gate, the key of its statements and the collector of the watch. | S, I | High | WIP |
| `CNX-004` | Before `Configure` and at every health check, the module **MUST** compare what program and gate say about themselves with the registration: types, version, build, operations, digest. If they differ, then it **MUST** close the connector (`manifest_differs`) and alert staff. | C, F | High | WIP |
| `CNX-005` | If an operation, currency, amount or feature is not covered by manifest and document, then the module **MUST** refuse the call with `WLT-1603` before anything is sent. | U, C | High | WIP |
| `CNX-006` | If the part `connector`, a connector program or `callback` is taken over, then a message that orders money **MUST NOT** reach an external system without an instruction and a permit that fit it. If a gate is taken over, then the harm **MUST** stay at its own external system. | S, E | High | SPEC |

### 5.2 Money and statements

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `CNX-022` | A call marked `value` **MUST** be taken only from `engine` and with instruction and permit, handed on unchanged. If one is missing, expired or used, or does not fit the other or the request, then program and gate **MUST** each refuse with `PERMIT_INVALID`. The call ends as `not_executed` with `WLT-1607`; staff and watch are alerted. | C, S | High | WIP |
| `CNX-023` | A result with money, money that came in, a name check, a hold in connected mode and a card request **MUST** be handed over only with the signed statement of the program ([proofs](../contracts/proofs.md) §8). If it is missing, void or differs from the answer, then the result is `unknown`, and a callback counts as unreadable. | C, S | High | WIP |
| `CNX-024` | A `value` call that has left the gate **MUST** end as `refused` or `not_executed` only with a statement `not_executed` or by `movement.Resolve`. The program **MUST** give the statement only when the external system has said so, or when the time to execute has passed and its account statement does not contain the reference. | C, F, S | High | WIP |
| `CNX-025` | A `value` call **MUST** be sent again only after `not_sent`, with the same instruction and permit, until `not_after`. Every other attempt **MUST** need a new instruction and permit under a new request key. | P, F, S | High | WIP |
| `CNX-026` | A request without money **MUST** carry a purpose registered for its operation and no permit. Module and gate **MUST** each count such requests; above the registered number for a minute they wait or are refused with `WLT-1602`. | S, L | High | WIP |

### 5.3 Calls and outcomes

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `CNX-010` | A request **MUST** leave only after its call is stored and committed. A stored call **MUST** be sent or ended although a process stops in between. | I, F | High | WIP |
| `CNX-011` | When a request key arrives again with the same operation and content, the module **MUST** return the first call and send nothing. If operation or content differ, then it **MUST** refuse with `WLT-0007`. | P, I | High | WIP |
| `CNX-012` | Every attempt of a call **MUST** carry the same key, number and content. If the owner builds content with another hash, then the call **MUST** end as `not_executed`, and staff **MUST** be alerted. | P, F | High | WIP |
| `CNX-013` | Every attempt **MUST** end in exactly one of the six classes of the contract §4.1, also when the program answers late, twice, unreadably or not at all. If a process stops before the answer is stored, then the attempt **MUST** count as `unknown`. | U, P, C, F | High | WIP |
| `CNX-014` | While a call is `unknown` or `accepted`, the module **MUST NOT** send its request again, through this or another connector, and **MUST NOT** report success or refusal. It **MUST** be decided only by an enquiry, a callback, a file or staff with evidence. | P, M, C, F | High | WIP |
| `CNX-015` | A stored call **MUST** be sent again as `connector.retry` says after `not_sent` that is worth repeating, and without money also after `busy`. When `send_before` is reached, it **MUST** end as `not_executed`, and the owner **MUST** be told. | U, F | High | WIP |
| `CNX-016` | If an enquiry answers that the request is not known, then the module **MUST** take this as proof only later than `not_found_after` after the last attempt, for a call with money also after `not_after`, and earlier than `kept_for` after the first, and never for a call that was `accepted`. | U, P, C | High | WIP |
| `CNX-017` | Where an operation is `statement_only`, an unknown call **MUST** stay open until a processed file decides it. | C, I, E | High | WIP |
| `CNX-018` | The module **MUST** enquire about an open call of a movement when `movement` asks for it, and about every other one by `connector.enquirySchedule`. If such another call is open for `connector.unknownAlertAge`, then it **MUST** publish `connector.outcomeUnknown` and open an item. | U, F | High | WIP |
| `CNX-019` | The module **MUST** hand every final result to the owner until the owner has stored it, with the same content each time, so that a repeat has no second effect. | F, P | High | WIP |
| `CNX-020` | If an answer, callback or file contradicts the final state of a call, then the module **MUST** keep the state, record the contradiction and hand it to the owner; for a call without a movement it **MUST** open an item. | P, F | High | WIP |
| `CNX-021` | The module **MUST NOT** store the content of a request, only its keyed hash. A request with a one-time code or another secret **MUST** use `connector.CallDirect` and **MUST NOT** be sent again after a restart. | S, I | High | WIP |

### 5.4 Protection against slow and failing systems

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `CNX-030` | Every call **MUST** end at the earlier of the caller's deadline and `connector.timeout`. A later answer to a call with an effect outside **MUST** still be recorded and used. | U, F | High | WIP |
| `CNX-031` | While a call waits for its answer, the module **MUST NOT** hold a database transaction, connection or lock, and a connector that does not answer **MUST NOT** delay the calls of another. | F, L | High | WIP |
| `CNX-032` | Each connector **MUST** have its own slots and queue. If both are full, then a direct call **MUST** be refused at once with `WLT-1602`; a stored call waits for its turn. | L, F | High | WIP |
| `CNX-033` | The breaker of an operation **MUST** open when the failures reach a limit of `connector.breaker`. Failures are the answers marked so in the contract §5; a refusal **MUST NOT** count. | U, P, F | High | WIP |
| `CNX-034` | While a breaker blocks, the module **MUST** send only single probes after growing pauses. A probe **MUST** be a health check, a reading or an enquiry. | U, F | High | WIP |
| `CNX-035` | When a connector becomes `closed` or `paused`, every instance **MUST** follow within 1 s: `connector.ListRoutes` reports it as not available, and a new call with an effect is refused with `WLT-1601`, so that `movement` refuses before money is reserved. | F, I, E | High | WIP |
| `CNX-036` | In each state of a connector, the module **MUST** permit exactly the work that §4.4 names. | F, M | High | WIP |
| `CNX-037` | After a restore of the database, every connector **MUST** be `paused` with `restored` and held callbacks before the first request leaves. New request numbers **MUST** start 1,000,000 above the last known one. | F, I | High | WIP |
| `CNX-038` | When a stop order for `connector:<id>`, `exit:<code>` or the cell arrives, the module, the connector program and the gate **MUST** each act on it within 1 s and confirm it, without waiting for each other. What has not left the gate **MUST** stay. | S, F | High | WIP |
| `CNX-039` | One person **MUST** be able to pause a connector at once with a reason. Opening it again **MUST** need two people, and `connector.Resume` **MUST NOT** lift a stop order. | S, E | High | WIP |

### 5.5 Callbacks

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `CNX-040` | The part `callback` **MUST** check only address and size and **MUST** store the original before it hands a message on. The connector program **MUST** prove sender and time before it reads the content. | S, C | High | WIP |
| `CNX-041` | If a check of §4.5 fails, then the message **MUST** be refused and only time, sender address and reason recorded. After `connector.refusalLimit`, this address **MUST** be refused unread for 10 min. | S, F | High | WIP |
| `CNX-042` | A callback **MUST** be acknowledged only after it is stored. If storing fails, then the answer **MUST** be 503, so that the sender repeats. | F, I | High | WIP |
| `CNX-043` | When a message arrives again, the module **MUST** give the first answer again and **MUST NOT** hand it over a second time. The same message ID with other content **MUST** be refused and reported to the watch. | P, F, S | High | WIP |
| `CNX-044` | Callbacks about one subject **MUST** be handed over one after another, in the order of `position`, else of `occurred_at`, else of arrival. One that is older than the last **MUST** be recorded without effect. | P, M, F | High | WIP |
| `CNX-045` | If a callback with a result matches no call within `connector.matchWait`, then the module **MUST** open an item `reference_unknown` and **MUST NOT** create or finish anything from it. | F, P | High | WIP |
| `CNX-046` | When the external system waits for an answer, the module **MUST** send the decision of the owner by `answer_by`. If there is none 200 ms before, then it **MUST** send the safe answer of §4.5, tell the owner, and never send a later decision. | F, L, C | High | WIP |
| `CNX-047` | An answer that lets money out, such as `approve` to a card request, **MUST** leave only through the gate with instruction and permit. If one is missing in time, then the safe answer **MUST** be sent. | S, C, F | High | WIP |

### 5.6 Files

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `CNX-050` | The module **MUST** fetch files as `connector.fileCalendar` says. If an expected file is not complete `connector.fileLateAfter` after its time, then it **MUST** publish `connector.fileMissing` and open an item. | I, F | High | WIP |
| `CNX-051` | Before the first line is handed over, the whole file **MUST** be checked: size and checksum, number and predecessor, count, totals, chain of balances, and every line. If one check fails, then the whole file **MUST** be refused with the first 100 faults. | U, P, I | High | WIP |
| `CNX-052` | A processed file that arrives again unchanged **MUST** have no effect. With other content it **MUST** be kept as `changed` and **MUST NOT** be processed before two people accept it. | P, I, S | High | WIP |
| `CNX-053` | If a number is missing in the sequence of a kind of file, then later files **MUST** wait until it is processed or two people skip it. | U, F | High | WIP |
| `CNX-054` | Lines **MUST** be handed over in parts with their positions, so that work goes on after a crash and no line takes effect twice. | F, P | High | WIP |
| `CNX-055` | An outgoing file **MUST** hold each request once, be written under a temporary name, be compared by size and checksum, and then be renamed. A repeat **MUST** have the same name and bytes. | C, F | High | WIP |
| `CNX-056` | A payment file **MUST** go to the gate with an instruction and a permit for each line. If one line does not fit its permit, then the gate **MUST** send nothing of the file. | S, C | High | WIP |

### 5.7 Foreign data

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `CNX-057` | A file from outside **MUST** be read only in a process of the connector program that is started for this file, has no network, key or other file, and ends afterwards. Messages **MUST** be read in such a process too, which may serve several. | S, F | High | WIP |
| `CNX-058` | Size, depth, number of elements and unpacked size **MUST** be checked against the contract §8.4 before content is read. If one is exceeded, or reading takes too long, then the process **MUST** be ended and the message or file refused as a whole, without effect on others. | S, F, P | High | WIP |
| `CNX-059` | Text from outside **MUST** be carried only as the text of its field and **MUST NOT** be treated as an instruction, query, path, format or link. A log, trace, error or record **MUST NOT** contain it, nor a name or the number of an account, phone, card or document. | S, U | High | WIP |

### 5.8 External codes, records and personal data

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `CNX-060` | Every external code **MUST** be recorded and translated with `connector.translations` into a reason and a text key. An external code or text **MUST NOT** reach a customer. | U, S | Medium | WIP |
| `CNX-061` | If a code has no translation, then the module **MUST** use the reason `EXTERNAL_REFUSED`, keep the class, publish `connector.codeUnmapped` once per code and day, and open an item. | U, F | Medium | WIP |
| `CNX-080` | Every attempt **MUST** be recorded with the fields of §2.4 and **MUST** be part of the trace of its movement. | I, S | Medium | WIP |
| `CNX-082` | Staff **MUST** see a message only masked, with permission, reason and audit entry. The original **MUST** be readable only in the safety zone. | S, E | High | WIP |
| `CNX-084` | If a text for a language model of a supplier still holds an email address, a telephone number, a movement reference or six digits in a row, then the module **MUST** refuse with `WLT-1618` and send nothing. | S, U | High | WIP |
| `CNX-085` | Foreign content that has to wait **MUST** be stored only sealed for the connector program and deleted when its callback or file is final. | S, I | High | WIP |

### 5.9 Credentials and addresses

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `CNX-070` | The credential of an external system **MUST** exist only in its gate. This module, the connector program and the portal **MUST NOT** receive, show, store or log its value, also not while it is changed. | S | High | WIP |
| `CNX-071` | When a credential is changed, the gate **MUST** hold the old and the new one side by side, test the new one before use, and keep the old one for `connector.credentialOverlap`, so that no call is lost. If the test fails, then the old one stays and the answer is `WLT-1615`. | F, I, S | High | WIP |
| `CNX-072` | The module **MUST** publish `connector.credentialExpiring` at each step of `connector.credentialWarning`, and when no second credential is prepared although the external system allows two. | U, F | High | WIP |
| `CNX-073` | If an external system refuses a credential, then the connector **MUST** close at once with `credential` and be tested only every 5 min, so that the account is not locked. | F, C | High | WIP |
| `CNX-074` | Only the gate **MUST** have a route to the external system, and only to the registered addresses, checked after the name is resolved, for every connection and redirect. If the address is not registered, or is private and not marked so, then the call **MUST** fail with `WLT-1617` before a connection is opened. | S, C | High | WIP |
| `CNX-075` | Every connection to an external system **MUST** use TLS 1.2 or newer with verification of chain and name, or SSH with a registered host key. A setting that switches this off **MUST NOT** exist. | S, R | High | SPEC |
| `CNX-076` | A target of file deliveries **MUST** be registered by its owner module with an approval that the gate checks, and pass a test delivery before use; until then `WLT-1619`. It has its own queue and breaker. | S, I, F | High | WIP |
| `CNX-077` | `connector.RotateCredential` **MUST** be a change of class `S3`. The gate **MUST** check both signatures itself and **MUST** refuse a new credential, a switch or a removal without them with `WLT-1608`. | S | High | WIP |

### 5.10 Simulators, conformance and registration

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `CNX-090` | `wallet-sim` **MUST** play an external system for every type of the contract and **MUST** give the same answers for the same seed, clock and requests. A scenario **MUST** act only on requests that match it. | C, E | Medium | WIP |
| `CNX-092` | If a program or address belongs to a simulator, then its registration in `live` **MUST** be refused with `WLT-1614`, and `wallet-sim` **MUST** refuse every request marked `live`. | S, C | High | WIP |
| `CNX-093` | `wallet-sim` **MUST** be able to play a dishonest external system, and **MUST** record every connection and message before it reads it, also those it refuses, so that a breach test can prove that nothing arrived. | S, C | High | WIP |
| `CNX-100` | One conformance suite (contract §12) **MUST** run against any connector with its gate and write a signed report. One failed or missing case **MUST** make it `failed`. Every delivered connector **MUST** pass it against its simulator in CI in less than 30 min. | C, E, L | High | WIP |
| `CNX-101` | In `live`, a connector **MUST** become `active` only when every check of §15.2 passed and a passed report for exactly its types, version, build and behaviour settings exists that is not older than `connector.reportMaxAge`; otherwise it is refused with the code named there. | S, I, E | High | WIP |
| `CNX-103` | The suite **MUST** try to send money through every operation registered without money, and messages whose amount, currency, destination or reference differ from the permit. If one reaches the simulator, then the connector **MUST** fail. | C, S | High | WIP |
| `CNX-104` | A new connector, a new version and every change of a manifest **MUST** be a change of class `S4`. Module, program and gate **MUST** each check signatures and digest themselves; without them they refuse with `WLT-1608` and keep the former registration. | S, I | High | WIP |

### 5.11 Several connectors of one type

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `CNX-110` | A call and its enquiries, callbacks, files and returns **MUST** stay with the connector that the caller chose until the call is final, also after another one has taken over. | P, F | High | WIP |
| `CNX-111` | When a release makes one connector `active` and another `draining`, both **MUST** take effect in one step, and a call **MUST NOT** be refused or sent twice because of it. | F, E | High | WIP |
| `CNX-112` | If a connector has open calls, callbacks not handled or files not processed, or has been `draining` for less than `connector.drainMinimum`, then its change to `retired` **MUST** be refused with `WLT-1616`. | I | High | WIP |
| `CNX-113` | The type `registry` **MUST** be able to look up, enter and withdraw accounts and numbers reported as fraud, as the feature `fraud_entries`. It **MUST** send only the number, the institution, the reason code and the reference, never a name or a story. | C, S | High | WIP |
| `CNX-114` | Where a network asks for a structured address, the connector **MUST** send town and country in fields of their own and **MUST** refuse before sending when one is missing. It **MUST NOT** hide them in free lines. | C, U | Medium | WIP |
| `CNX-115` | The document of every connector **MUST** name the supplier, the function, the classes and places of the data, subcontractors, whether a service stops without it, and the plan for leaving with the day of its last test. The report `suppliers` **MUST** list them for the authority. Without them the connector **MUST NOT** become active in `live`. | U, I | High | WIP |

## 6. Operations

| Operation | Caller | Purpose | Approval |
|---|---|---|---|
| `connector.StoreCall`, `CallDirect` | `system` | The two ways to call (§4.2) | `none` |
| `connector.Enquire` | `system` | Ask the external system now about an open call | `none` |
| `connector.CloseCall` | `system` | End an open call with evidence (`file`, `staff`), or stop waiting (`given_up`) | `none` |
| `connector.GetCall`, `ListCalls` | `system`, `staff` | Calls with state, class, references and attempts, without content | `none`, `permission` |
| `connector.ListRoutes` | `system` | Active connectors of a type with availability, next opening, currencies, largest amounts, features, kind of enquiry, usual duration | `none` |
| `connector.PutTarget`, `TestTarget`, `RemoveTarget`, `GetTarget` | `system` | Targets of file deliveries; `PutTarget` returns the public key for the receiver | `none` |
| `connector.ReceiveCallback`, `Deliver` | `system` (`connectors`), `connector` | Message from a callback address; message on a connection held by the gate | `none` |
| `connector.ListConnectors`, `GetHealth` | `staff`, `system` | Connectors with use, state, reason, breakers, slots, open calls, end of credentials | `permission`, `none` |
| `connector.ListFiles`, `GetFile`, `ListOpenItems` | `staff` | Files with calendar, state and faults; items by kind and age | `permission` |
| `connector.OpenMessage`, `AddFile` | `staff` | Masked message of an attempt; a file brought by hand where no file server exists | `permission+reason` |
| `connector.DecideOpenItem` | `staff` | Decide an item as §17 says | `permission+reason`, `four-eyes+reason` where §17 asks for two people |
| `connector.RepeatHandOver` | `staff` | Hand a result or callback over again after a fault of the owner | `permission+reason` |
| `connector.Pause` | `staff` | Stop a connector at once, with or without held callbacks | `permission+reason` |
| `connector.Resume` | `staff` | Open a paused connector again (`S3`) | `four-eyes+reason` |
| `connector.RotateCredential` | `staff` | Order a new credential in the gate, take the change back, or end the old one at once (`S3`) | `four-eyes+reason` |
| `connector.StartConformance` | `staff`, `system` | Run the suite; only in `test` | `permission`, `none` |
| `connector.GetReport`, `ListReports`, `ImportReport` | `staff`, `system` | Read reports and bring them from `test` to `live` | `permission`, `none` |

Documents and the change of `use` are managed with the operations of [configuration](configuration.md) for the kind `connectors`.

## 7. Events

| Event | When | Content |
|---|---|---|
| `connector.healthChanged` | The state changed | Connector ID, old and new state, reason |
| `connector.activated`, `connector.retired` | The use changed | Connector ID, types, version, report ID, connector replaced |
| `connector.permitRefused` | Program or gate refused with `PERMIT_INVALID` | Connector ID, call ID, movement ID, piece |
| `connector.callbackRefused` | Messages failed a check; at most once per minute, connector and reason | Connector ID, reason, number |
| `connector.outcomeUnknown` | A call without a movement stays open too long | Connector ID, call ID, operation, age |
| `connector.itemOpened` | An item needs a decision | Item ID, kind, connector ID |
| `connector.fileProcessed` | The owner has stored all lines | File ID, connector ID, kind, number, count, totals |
| `connector.fileMissing`, `connector.fileRefused` | A file is late, or failed a check | Connector ID, kind, number, expected time or faults with line numbers |
| `connector.credentialExpiring` | A credential ends soon, or no second one is prepared | Connector ID, name, days left |
| `connector.codeUnmapped` | An external code has no translation | Connector ID, operation, code |

## 8. Errors

The module that asks usually answers with an error of its own, as `movement` does with `WLT-1113`. The texts are used where it passes the error on.

| Code | Reason | When | Customer sees |
|---|---|---|---|
| `WLT-1600` | `CONNECTOR_UNKNOWN` | No connector with this ID or of this type | — |
| `WLT-1601` | `CONNECTOR_CLOSED` | `closed`, `paused` or `draining`; with the next opening time | This service is not available at the moment. Nothing was changed |
| `WLT-1602` | `CONNECTOR_BUSY` | Slots and queue are full, or the registered number for a minute is reached | This service is busy. Try again in a moment |
| `WLT-1603` | `OPERATION_NOT_SUPPORTED` | Not covered by manifest and document | — |
| `WLT-1604` | `OUTCOME_UNKNOWN` | A direct call with an effect ended without a clear answer | The result is not known yet. It is shown as soon as it is clear |
| `WLT-1605` | `EXTERNAL_REFUSED` | Refused without a more precise reason | The request was declined by the other side |
| `WLT-1606` | `NO_ANSWER` | A reading got no usable answer in time | The service does not answer. Try again later |
| `WLT-1607` | `PERMIT_INVALID` | Program or gate refused instruction or permit | — (alarm) |
| `WLT-1608` | `SIGNATURE_MISSING` | A registration or change of a credential without valid signatures, or with another digest | — (alarm) |
| `WLT-1610` | `REPORT_MISSING` | No passed report for this build and these settings, too old, or wrongly signed | — |
| `WLT-1611` | `CONNECTOR_DOCUMENT_INVALID` | A check of §15.2 failed; with every finding | — |
| `WLT-1612` | `CONSENT_REFERENCE_MISSING` | An operation that needs a consent came without its ID | — |
| `WLT-1613` | `ILLEGAL_STATE` | The state of connector, call, file, credential or item forbids the action | — |
| `WLT-1614` | `SIMULATOR_IN_LIVE` | A simulator was registered in `live` | — |
| `WLT-1615` | `CREDENTIAL_REFUSED` | The test with the new credential failed; the old one stays | — |
| `WLT-1616` | `OPEN_WORK` | Retired too early; with the number of open calls, callbacks and files | — |
| `WLT-1617` | `ADDRESS_NOT_ALLOWED` | Host, port or resolved address is not registered | — |
| `WLT-1618` | `CONTENT_NOT_REDACTED` | A text for the model of a supplier still holds personal data | — |
| `WLT-1619` | `TARGET_NOT_ACTIVE` | The target of a file delivery is not known, not tested or removed | — |
| `WLT-1620` | `SENDER_NOT_PROVEN` | A message or program is not proven to come from its sender | — (alarm) |
| `WLT-1630` | `FILE_INVALID` | A file failed a check; with line numbers and codes | — |
| `WLT-1631` | `FILE_CHANGED` | A processed file came again with other content | — |
| `WLT-1632` | `FILE_OUT_OF_SEQUENCE` | An earlier file is missing | — |

## 9. Settings

Values set by an institution stand in the document of the connector; the default applies where it says nothing.

| Key | Default | Bounds | Set by | Change |
|---|---|---|---|---|
| `connector.timeout` | Contract §10, by operation | 10 ms–120 s | Institution | Live |
| `connector.maxConcurrent` | 20 | 1–500 | Institution | Live |
| `connector.queueLength` | 200 | 0–10,000 | Institution | Live |
| `connector.breaker` | 50% of at least 20 calls in 30 s, or 5 failures in a row; pause 15 s, doubling to 5 min; 5 good probes | 5–100% of 5–1,000 calls in 10 s–10 min, or 2–50 in a row; pause 1 s–1 h; 1–50 probes | Institution | Live |
| `connector.retry` | After 500 ms, then twice as long each time up to 30 s (`file_delivery` 30 min); each delay is drawn at random from its upper half | First 100 ms–1 min, longest 1 s–6 h | Institution | Live |
| `connector.enquirySchedule` | 10 s, 30 s, 2 min, 10 min, then every 30 min | First at most 60 s, at least once a day | Institution | Live |
| `connector.unknownAlertAge` | 30 min | 1 min–7 d | Institution | Live |
| `connector.healthInterval` | 15 s | 5 s–5 min | Installation | Live |
| `connector.callbackMaxSize` | 1 MiB | 16 KiB–10 MiB | Institution | Four-eyes |
| `connector.clockTolerance` | 5 min | 30 s–15 min | Institution | Four-eyes |
| `connector.refusalLimit` | 20 refusals per minute, connector and sender address | 5–1,000 | Installation | Live |
| `connector.matchWait` | 2 min | 10 s–24 h | Institution | Live |
| `connector.fileCalendar` | none | Per kind of file: business days or every day, time, checked every 5 min | Institution | Four-eyes |
| `connector.fileLateAfter` | 60 min | 5 min–24 h | Institution | Live |
| `connector.fileMaxSize` | 200 MiB | 1 MiB–2 GiB | Institution | Four-eyes |
| `connector.translations` | `known_codes` of the manifest | Reasons of the error catalogue | Institution | Four-eyes |
| `connector.credentialWarning` | 60, 30, 14, 7 and 1 d before the end | 3–10 steps, the last at least 1 d | Installation | Live |
| `connector.credentialOverlap` | 7 d | 1 h–60 d | Institution | Four-eyes |
| `connector.callRetention` | 400 d for attempts; calls as long as their movement | 90 d–10 y | Country, Institution | Four-eyes |
| `connector.reportMaxAge` | 180 d | 30–365 d | Installation | Four-eyes |
| `connector.drainMinimum` | 7 d | 1–120 d | Institution | Four-eyes |

## 10. Permissions

| Permission | Allows | Operations |
|---|---|---|
| `wallet.connector.view` | Read connectors, calls without content, files, items, reports | `connector.ListConnectors`, `GetHealth`, `ListCalls`, `GetCall`, `ListFiles`, `GetFile`, `ListOpenItems`, `ListReports`, `GetReport` |
| `wallet.connector.operate` | Pause, ask for a resume, repeat a hand-over, decide items, add a file | `connector.Pause`, `Resume`, `RepeatHandOver`, `AddFile`, `DecideOpenItem` |
| `wallet.connector.credential` | Ask for the change of a credential | `connector.RotateCredential` |
| `wallet.connector.message` | Open a masked message | `connector.OpenMessage` |
| `wallet.connector.test` | Run the suite, export and import reports | `connector.StartConformance`, `ImportReport` |
| `wallet.connector.approve` | Sign as second person | Signs `connector.Resume`, `RotateCredential`, `DecideOpenItem` |

## 11. App pages

None, also not on USSD. Customers meet the module only through the pages of other modules.

## 12. Portal pages

- **Connectors:** types, version, use, state, reason, load, open calls, credentials; pause and resume.
- **Connector:** registration, breakers, credentials by name and fingerprint, translations, history, reports.
- **Calls:** search by movement reference, connector, class and time; attempts; masked message after a reason.
- **Files** and **open items:** calendar of the day, faults, evidence and decisions.
- **Conformance:** runs, cases, reports; import of a report.

Layout and behaviour: [operations portal](../ui/operations-portal.md).

## 13. Acceptance examples

The external system is `wallet-sim` (contract §9).

| ID | Given | When | Then |
|---|---|---|---|
| `CNX-004/a` | `net-a` is registered with version 1.4.0 | Its program restarts as 1.4.1 | `closed` with `manifest_differs`; the program gets neither configuration nor calls |
| `CNX-006/a` | An intruder has taken the program of `core-a`; 3 payments with permits are due | It changes amounts, invents payments and looks for the credential | The simulator has received the 3 payments and nothing else; no credential is found; the connector is stopped within 8 s |
| `CNX-006/b` | An intruder has taken the part `connector` | It hands over 1,000 payments to his account, without permits and with those of other payments | Each ends with `PERMIT_INVALID`; nothing arrives; genuine payments wait and complete later, each once |
| `CNX-006/c` | An intruder has taken the gate of `net-a`; the network admits 300 payments a minute from it | It sends payments without permits | The watch misses the permits and stops the connector within 8 s; at most 40 payments left; other gates work on; the second credential is in use after 15 min |
| `CNX-011/a` | A call with key K over ETB 100.00 is `done` | It is handed over again with ETB 100.00, then with ETB 200.00 | First the same result, then `WLT-0007`; the simulator has one request |
| `CNX-014/a` | `SendPayment` over ETB 1,250.00 is executed and the answer is lost | `movement` enquires after 5 s | `done` with the reference of the network; the simulator holds one payment |
| `CNX-016/a` | `not_found_after` is 2 min, `not_after` 10:01:00; the attempt of 10:00:00 is `unknown` | Enquiries at 10:02:05 and 10:03:05 answer "not known" | First still `unknown`, then `not_executed` with its statement; `movement` releases the hold |
| `CNX-022/a` | A permit over ETB 1,000.00 | The program writes ETB 10,000.00 into the finished message | The gate refuses with `PERMIT_INVALID`; nothing leaves; the call is `not_executed` with `WLT-1607` |
| `CNX-023/a` | A program that was taken over signs an incoming payment of ETB 90,000.00 that no message reported | `movement` receives it | Above `watch.inboundSingle` it cannot leave again; the watch finds no original message and stops the connector |
| `CNX-025/a` | A payment left with its permit, and the answer was lost | The same request is handed over again with this permit | Program and gate refuse with `PERMIT_INVALID`; the simulator holds one payment; the call stays `unknown` |
| `CNX-031/a` | A core answers after 30 s; 200 balances are asked for at once | 100 messages per second go through the SMS connector | At most 20 slots wait for the core, no database connection is held; messages keep their usual duration |
| `CNX-037/a` | The database is restored to 14:00; a payment of 14:10 is known only to the network | The network reports it at 14:31 | Every connector is `paused`; the callback waits until two people resume it |
| `CNX-038/a` | The part `connector` hangs; 50 payments wait at the program of `net-a` | The watch orders a stop for `connector:net-a` | Program and gate confirm within 1 s; none of the 50 leaves |
| `CNX-039/a` | An engineer paused `net-a` with a reason | The same person alone asks for the opening | It stays `paused` until a second person has signed |
| `CNX-041/a` | An intruder has taken `callback`; the network signs its messages | He invents 50 incoming payments and holds back 3 genuine ones | The program refuses the 50 with `signature`; no money appears; the next settlement report shows the 3 |
| `CNX-043/a` | One callback | It arrives five times on two instances within 10 ms | Five acknowledgements, one row, one hand-over |
| `CNX-047/a` | The processor waits 2 s; `cards` answers `approve`, but no permit came | 1.8 s have passed | `decline` is sent; `cards` is told; a permit that comes later is not used |
| `CNX-051/a` | A statement of 10,000 lines; the amount in line 7,312 has three decimals in a currency with two | It is fetched | `refused` with line 7,312; no line took effect |
| `CNX-056/a` | A payment file with 200 lines and 199 fitting permits | It goes to the gate | The gate sends nothing and names the line |
| `CNX-058/a` | A file of 40 MiB that unpacks to 60 GiB | It is fetched | The reading process is ended, the file is `refused`; other files are read without delay |
| `CNX-074/a` | A registered host name | It suddenly resolves to 169.254.169.254 | `WLT-1617` before a connection is opened; staff are alerted |
| `CNX-077/a` | An intruder in the part `connector` | He sends the gate a change of credentials with one signature | `WLT-1608`; the credential stays; the watch is told |
| `CNX-101/a` | A passed report for version 1.4.0; the document names 1.4.1 | The release is activated in `live` | `WLT-1610`; the present connector stays in use |
| `CNX-103/a` | `GetAccount` is registered as a reading | The suite lets the program send the message of a transfer as `GetAccount` | The gate refuses; nothing arrives at the simulator |
| `CNX-111/a` | `net-a` has 37 open calls | One release sets `net-a` to `draining` and `net-b` to `active` | New payments go through `net-b`; the 37 are finished through `net-a`, each once |

## 14. Decisions taken here

| Decision | Reason | How to change it |
|---|---|---|
| A direct or stored call to a model (`RequestDecision`, `ScorePayment`) is refused with `WLT-1601` while its last check is older than `aml.modelReviewMonths`, each month counted as 30 days, or while this number is not known | `RSK-112`: one place holds for every module that asks a model; its caller then has no answer and decides by its own rules | — |
| `connector.ReceiveCallback` is called by the program `callback`, which runs no module: the gate admits it for this one operation, as the module `connectors` itself and with no person, staff or network beside it; `Deliver` stays with `system` (`connectors`) | A message from outside has one door; the signature of its sender is checked behind it ([W-0037](../adr/w-0037-answers-to-the-sheet.md), A-13) | `from_outside` in `kit/program/src/admission.rs` |
| `callback` takes at most 720 KiB of a message, less than `connector.callbackMaxSize` allows | The sealed message and its head have to fit into one call between programs (1 MiB) | Raise the limit of that call |
| An external code may hold letters, digits and `_` | The delivered connectors name their own codes so, such as `too_many`; without it such a refusal counted as unreadable | Only letters and digits |
| Until the snapshot reaches it, `wallet-connector` takes its connectors from a release file signed by two persons and by the release line, with the address of each program in the setting `programs`; a connector without an address, callbacks, files, translations, hours and operations with money in it end the start; it has no owner of calls | A registry from unsigned settings would let whoever writes the file open a way out | Take the registry from the snapshot and the other transports |
| The program of a connector is `connector-<id>` and its gate `gate-<id>`; a document that names others ends the start, and only a program with such a name is no simulator | One name for each side can be demanded in the handshake, and no connector can answer for another | A table of names in the signed document |
| One program that does not answer holds up no other connector; why a connector is not in use yet stands once in the log, with the names of the failed checks and nothing of its settings | Without it a wrong document looked like a partner that is away | An alert of its own |
| The program speaks `GateService.Exchange` and `GetState` with its gate as JSON over one request each, and believes that nothing has left only where the gate says `written` false or names a cause; silence counts as sent | An answer that is missing must never lead to a second message | — |
| A connector with operations that move money does not start as a program yet | The keys that prove the instruction of the engine are not handed to it | Hand the list of keys to the program |
| The program trusts `wallet-connector` to have checked the signatures of its document, and compares connector and build itself; it reads foreign messages in its own process | The reading apart (`CNX-057`) exists in the kit and is not connected | Read every message in the sandboxed process |
| `connector.v1` is carried as JSON over one request each; an operation of a type is answered with `request_key` beside its fields, and an answer that names another request is no answer | The contract has no messages of the types yet, and nothing else binds an answer to its request | Add the services of the types to the protocol files |
| The simulator `connector-sample` has no gate: it stands for one under its own name with the suffix `-gate`, and names one simulated credential without a value; it says it is a simulator and refuses `live` | The registry demands a gate beside the program and a tested credential | Give the simulator a gate of its own |
| `GetSimStatus` of the simulator: numbers ending `9921` changed within a day, `9922` not in use, `9923` not known, `9924` answers another request; the numbers of §9.3 keep their scenarios | §16 of the connector types names no special values for this type | Name them in connector-types §16 |
| A stop order `connector:<id>`, and not knowing the stop orders, closes the way in `wallet-connector` itself; it is not handed to the program or gate and not kept in the table of stops | The program of the kit gives the module no signed text of the order | Let the kit hand the signed order to the module, which then tells program and gate |
| Three errors of §9 (they answer changes of configuration) have no sample of an operation; an alarm code reaches the caller only as the general refusal | The table of operations does not hold changes of configuration | Name the operations in §6 |
| Credential and route lie in the gate, translation in the program, order in this module | The program that reads foreign data is the likeliest to be taken; it must not be able to send | [ADR W-0007](../adr/w-0007-connectors-out-of-process.md) |
| A connector is one external system with one program and one gate, also when it offers several types | Credential, stop order and certificate then mean the same thing | Decision record |
| An unknown outcome is never sent again; after `busy` a payment needs a new permit | A second payment is worse than a late one; the permit counts as used with the first byte | Principle P-5 |
| Content of requests is not stored but built anew by the owner | `core` holds no personal data, and erased data cannot come back through a queue | — |
| Original messages lie only in the safety zone | Whoever has taken the cell can neither read nor change the evidence | [Watch](watch.md) |
| The report is bound to build and behaviour settings; its age counts only when a connector becomes `active` | A changed mapping is a changed connector; a date must not stop payments that work | `connector.reportMaxAge` |
| With money `movement` is `engine`; only it stores a call with money and closes one, and a movement has at most one call with money that can still pay | A second call would be a second payment | — |
| The part checks instruction and permit itself, as program and gate do, addressed to the program, and requires `send_before` to equal `not_after` | A call that would be refused outside does not leave | — |
| Every restricting stop order for the cell, `part:connector`, the connector or the exit holds the work, whatever its level; a lift is not taken yet, so an order ends only by `until` | A lift needs proof beyond the watch | Build the check of the two signatures |
| A late `not_sent` or `busy` for an `unknown` call changes nothing; only an enquiry, callback, file or staff decides | The class was assigned by the part | — |
| `CloseCall` needs an evidence reference for every result but `given_up` | A result without evidence is a guess | — |
| Slots, queue and counts are held by each instance as an equal share; the breaker is judged from the attempts | The cell has one log | — |
| Lines of an accepted changed file are new if the earlier file had fewer lines with that content up to their position. A new line replaces an earlier one if the earlier file had at its position a content that the new file holds less often; it then names that file and line (`earlier_file_id`, `earlier_line`), whose value the owner has stored | The content of the earlier file is deleted when it is final (`CNX-085`), so the value itself cannot be handed over | Keep sealed content of processed files, which `CNX-085` forbids |
| A file name is letters, digits, `.`, `_` and `-`; a fault code outside the closed list becomes `line` | Foreign text reaches no page, path or record | — |
| Business days come from the `calendar` document through a port; a calendar that names no weekend or every weekday as weekend, and a working weekday of a year without holidays, give no answer: nothing is expected or sent, and an item `calendar_missing` opens. Dates are those of UTC, as the file times are | `CFG-101` marks such a date provisional; a file time is never guessed | Act on the provisional answer |
| Payment files leave on business days unless the registration says every day | The calendar of the kind of file is not handed over beside this flag | Hand over `connector.fileCalendar` |
| An answer to a payment file names every line, each with its own statement; a shorter one counts as no answer | A result for money needs a statement (`CNX-023`) | — |
| A connector of type `assistant` takes no content with personal data, whoever runs the model; a word of 8 capitals and digits counts as a reference | The registration does not say who runs it | A field that says so |
| A report is signed with Ed25519 by a key of the environment `test` over its fields, each with its length in front (`connector-report-v1`); the module checks signature, consistency and `connector.reportMaxAge` itself, for a run as for an import. A run is refused unless it is about the registered version, build and types | A report is evidence only if nobody between build and module can change it | — |
| `AddFile` is an operation that acts: the file is read before a transaction begins. One that fails a check, changes a known file or leaves a gap is kept as a fetched one would be and refused with `WLT-1630`, `1631` or `1632`; a repeat gets the same answer | The answer needs the read file, and a transaction is not held while it is read (`CNX-030`) | Answer `received` and refuse later |
| A delivery (an operation `Deliver…`) is stored, never called directly, and names its target in `target_ref`; `DeliverDayExport` alone goes to the registered address of the general ledger and names none. It is sent only while that target is the caller's, active and unchanged since the call was stored; one removed or changed ends the call as `not_executed` with `WLT-1619`, one that waits for its test or breaker holds it | What was approved for one address must not reach another | — |
| A target has slots, queue and a breaker (scope `target:<ref>`) of its own; its attempts count for no operation, open no main breaker and do not make the connector slow. A round of sending takes the oldest call of each connector and target first | A slow receiver stops no other (`CNX-076`) | — |
| A release reaches the module with what was signed: content, signatures and every document. The module reads the connector document itself and registers only what it covers: identities, build, types, use, operations with their limits and times, callbacks, files, sender addresses, hours; `document_id` is the signed release. A release that loosens also waits after the last signature; one signed before the one in force replaces nothing (`WLT-1613`) | `CNX-104`: what arrives beside the documents is not proof | — |
| Only keywords of a settings schema that the module checks are accepted (`type`, `properties`, `required`, `items`, `enum`, bounds and lengths); an object takes no property that the schema does not name. Of §9 only values that are one number can stand in `limits`. The behaviour hash is SHA-256 over the canonical JSON of the settings that are not `x-environment` | What cannot be checked is refused | Add the keyword to the check |
| The checks of §15.2 run for `use` `prepared` and `active`; description and credentials are asked only for `active`. `draining` and `retired` need only the signatures | A connector that no longer passes, or does not answer, can still be taken out | — |
| The age of a report counts when the connector becomes `active` or another build or setting does, not at a later release that changes neither; its signature is checked again every time. Its `connectorName` is the `name` of the manifest | `CNX-101` speaks of becoming `active`; a release of another connector must not stop this one | — |
| Every changing operation keeps a keyed mark of its request under the caller's key. A repeat gets the first answer; the answer of `CallDirect` holds content and is not kept, so its repeat is answered by the call log and a reading is made again; an acknowledgement is kept only when it names nobody | One key, one effect; content of an answer is never stored (`CNX-021`) | Keep the content of answers |
| A request key belongs to one intention on a connector: another caller with the same key is refused | `CNX-010` | One key space per caller |
| The attempt of a stored call ends at the earlier of its time-out and `send_before`, the last moment the caller named | `CNX-030` | The time-out alone |
| An item `code_unmapped` whose translation arrives is closed as dismissed with the reason `translated` and no person as decider | Nobody decided it | A decider that is no member of staff |
| A report with the result `passed` holds every case of §12.2 and of §12.3 for its types, each once; a type whose further cases the suite does not yet run cannot pass (`connectors::REQUIRED_CASES`, `type_cases`, `provable`) | A case left out has not passed (`CNX-100`) | Write the cases of the type |
| In `connector-report-v1` a case that does not apply is `passed` with the remark `not_applicable:<field>`; the form holds no other result | The signed form has two results | Add the results and `gaps` to the form and the contract |
| A repeat of a request with money at the program is refused with `PERMIT_INVALID` (B2); the first answer (D1) is given by the part `connector` | Nothing may leave twice | — |
| Without the hashes of instruction and permit, which `Enquiry` does not carry, a program that was restarted makes no statement for an enquiry, and the result counts as `unknown` | It states only what it knows | Add both hashes to `Enquiry` |
| A statement about an answer without a reference of the external system names the request key as `external_ref` | The member is required | Make it optional |

## 15. Document of the kind `connectors`

### 15.1 Fields

| Field | New report | Notes |
|---|---|---|
| `connector_id`, `types` | yes | The ID is the name of the document and never changes |
| `use` | no | §3.1 |
| `program`, `gate`, `version`, `build_id` | yes | Identities and the exact build |
| `manifest` | yes | Contract §7: operations, places in the finished message, highest numbers and amounts, addresses, format of the credentials |
| `settings` | yes, except values marked `x-environment` | Valid against `settings_schema` of the manifest; includes the mapping file |
| `operations`, `currencies`, `largest_amounts`, `hours`, `limits` | no | Can only narrow the manifest; `limits` holds the values of §9 |
| `callback_sender` | no | Method, headers, signed parts, algorithm, key that only checks, sender addresses |
| `files`, `translations` | no | Per kind of file: days, time, name, folder; per external code: reason, text key |
| `supplier` | no | `name`, `function`, `data_classes`, `places`, `subcontractors` (an empty list says none), `service_stops`, and `leaving` with `plan` and `tested_on`; asked for `active` in `live` (`CNX-115`) |
| `model` | no | For `scoring` and `fraud_monitoring`: `owner`, `version`, `checked_on`, and in whole percent `hits`, `false_alarms`, `change`, `group_difference` of the last check against the own results (`RSK-112`) |
| `register_entries` | no | For each entry of `personal_data` its entry in the register of processing |

No field holds a credential or the place of one. A change of a field that needs a new report, of an address or of `callback_sender` is of class `S4`; one that only narrows or stops is `S2`.

### 15.2 Checks before the signatures and at activation

| Check | Refused with |
|---|---|
| The description is at most 5 min old and agrees; settings, limits, operations and amounts are within manifest and §9; everything that the contract §10 demands is offered | `WLT-1611` |
| Every operation that the contract marks `value` is registered so, with all its places; every other one as without money | `WLT-1611` |
| A type with callbacks has a way to prove the sender that covers body and time or message ID | `WLT-1611` |
| Every code in `known_codes` has a translation, and every text key exists in all languages | `WLT-1611` |
| An operation with money that is `statement_only` has a file for every business day that carries the reference | `WLT-1611` |
| The gate reports every required credential as tested and valid for at least 7 d | `WLT-1611` |
| Addresses are complete, without wildcard, private ones marked | `WLT-1617` |
| Every entry of `personal_data` is in the register, and every receiver in a permitted place | `WLT-1611`, `WLT-1507` |
| `identity_verification` has the declaration of `ONB-024`; `scoring` asks for no value that `LND-021` forbids | `WLT-1611` |
| With `use: active` in `live`: `supplier` is complete and the last test of the plan for leaving is not in the future | `WLT-1611` |
| An active connector of the type `scoring` or `fraud_monitoring` names the last check of its model, and the registration holds the same owner, version and day | `WLT-1611` |
| In `live`: no simulator; with `use: active` a passed report | `WLT-1614`, `WLT-1610` |
| The change of `use` follows §3.1; a type that the institution cannot do without keeps one active connector | `WLT-1613`, `WLT-1616`, `WLT-1611` |

The signing persons also see **warnings**: `statement_only` with the longest waiting time, `holds: transit` or `none`, a sender that signs nothing, no second credential, no second copy of statements for the watch, a scanner, model or receiver of personal data outside the cell or country.

## 16. Delivered connectors

All are written in Rust with the SDK crate. In `live`, program and gate run in at least two instances. How to build another connector stands in the contract §13.

| Name | Types | Outside |
|---|---|---|
| `core-rest` | `core_banking`, `wallet_provider`, `loan_provider`, `savings_provider`, `general_ledger` | JSON over HTTPS, with a mapping file |
| `iso20022-file` | `core_banking`, `payment_network`, `file_delivery` | ISO 20022 files over SFTP |
| `iso20022-online` | `payment_network` | Signed ISO 20022 messages over HTTPS |
| `iso8583-host` | `card_processor`, `payment_network` of a switch | ISO 8583 on a connection held by the gate, in the card environment |
| `smpp`, `sms-http`, `push`, `smtp` | `message_delivery` | SMPP 3.4, HTTPS, FCM and APNs, SMTP |
| `oidc-registry` | `registry` | OpenID Connect with signed answers |
| `webhook-generic` | `file_delivery`, `support_desk` | Signed JSON over HTTPS (`ARC-073`) |
| `file-scan`, `assistant-http` | `file_scan`, `assistant` | Scanner inside the cell; model of the institution or a supplier |

## 17. Open items and their decisions

| Kind | Opened when | Decisions | Two people |
|---|---|---|---|
| `reference_unknown` | A callback with a result matched no call in time | `match` with the call, `dismiss` | For `match` |
| `message_unreadable` | The program cannot read a message | `repeat` with a new version, `dismiss` | No |
| `contradiction` | A result contradicts the final state of a call without a movement | `keep`, `inform_owner` | Yes |
| `outcome_unknown` | A call without a movement stays open too long | `done` or `refused` with evidence, `given_up` | Yes |
| `file_missing`, `file_gap` | A file is late, or a number is missing | `wait` until a new time, `skip` | For `skip` |
| `file_refused` | A file failed a check | `ask_again`, `dismiss` | No |
| `file_changed` | A processed file came again with other content | `accept`, `dismiss` | For `accept` |
| `code_unmapped` | An external code has no translation | Closed by a translation; `dismiss` | No |
| `calendar_missing` | A file time needs a date that the calendar does not answer for | `dismiss` | No |

An unknown outcome of a movement is decided with `movement.Resolve`, never here. Accepting a changed file processes only its new and changed lines; the owner is told where the earlier value of a changed line stands (file and line).
