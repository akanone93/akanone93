# Watch (`SAF`)

The watch looks at a cell from outside. It counts the money again from the proofs, compares every change of data with its cause, keeps the evidence at a place that can only add, and stops what is wrong within seconds. It can only take power away: it cannot move money, change data of the cell or open anything that was stopped. It has its own installation, code, keys, machines and administrators.

| | |
|---|---|
| Module | `watch` · prefix `SAF` · risk High |
| Depends on | Change stream and records of a cell; statements of banks and networks; signals of the platform and the release line |
| Used by | [guard](guard.md) (cover, stop orders); every part (stop orders); safety staff; [recovery](../recovery.md) |
| Package and schema | `wallet/watch/`, package `watch`, own database and archive in the safety zone |
| Errors | `WLT-2700` to `WLT-2749` |

## 1. Scope

**In:** collecting of records and changes, second bookkeeping, cover, causes, roots and witnesses, archive, stop orders and service levels, automatic reactions, decoys, second look at critical staff changes, damage report, safety console.
**Out:** judgement of a customer's behaviour (`risk`), reports for business and authorities (`reporting`), measuring of speed and load (telemetry), rebuilding of a cell (release line and `walletctl`).

One watch may serve several cells. It keeps them apart by database, key and administrators' rights.

## 2. Data

### 2.1 `record`, `mark`

What each part told ([proofs](../contracts/proofs.md) §11.2), in the order of its chain, with the time of arrival. Kept for `watch.recordsKeep`.

### 2.2 `change`

Every changed row of the cell's databases from the change stream: `database`, `position`, `transaction`, `table`, `kind`, `key`, `cause_id`, `before_hash`, `after_hash`. For tables that concern money, for the signed lists of staff keys and assignments, and for the content of changes of the classes `S3` and `S4` it holds the fields themselves. Personal values are encrypted in the cell and are only ciphertext here; the content of such a change names persons only by ID ([proofs](../contracts/proofs.md) §4).

### 2.3 `movement_view`

| Field | Type | Notes |
|---|---|---|
| `movement_id`, `type`, `class` | | |
| `proof_hash` | text | The proof lies in the archive |
| `verdict` | `waiting`, `proven`, `unproven`, `false` | §3 |
| `checks` | list | Result of each check of §4.2 |
| `permit_n` | number or empty | |
| `lines` | list | Account, side, amount, sequence |

### 2.4 `account_view`

`account`, `owner`, `currency`, `booked`, `proven_available`, `last_seq`, `permits_contained`. Computed only from `movement_view`, never copied from the ledger.

### 2.5 `finding`

| Field | Type | Notes |
|---|---|---|
| `id`, `kind`, `severity` | | Kinds of §15 |
| `part`, `instance`, `build`, `key` | | Where it was seen |
| `evidence` | list | Records, changes, movements |
| `order_id` | `stp_` ID or empty | Stop order that followed |
| `state` | `open`, `confirmed`, `dismissed`, `closed` | |
| `decided_by`, `reason` | | |

### 2.6 `stop_order`, `level`

Orders of [proofs](../contracts/proofs.md) §10 with their confirmations by the parts, and the service level of the cell ([recovery](../recovery.md) §5).

### 2.7 `root`, `witness`

Roots of each minute, the joined tree, own signature, signature of the second place, place in the archive.

### 2.8 `decoy`

Kind, place, day of creation, next change. Known only to the watch and the release line.

### 2.9 `source_state`

For every part, instance, database and outside source: last sign of life, last number, delay.

## 3. States

**Verdict of a movement**

```mermaid
stateDiagram-v2
  [*] --> waiting
  waiting --> proven: every check passed
  waiting --> unproven: a proof is missing after its time
  waiting --> false: a check contradicts
  unproven --> proven: proof arrived or staff showed it
  unproven --> false
  false --> [*]
  proven --> [*]
```

| From | To | When |
|---|---|---|
| — | `waiting` | The movement or a journal appears in the change stream |
| `waiting` | `proven` | All checks of §4.2 have passed |
| `waiting` | `unproven` | `watch.proofWait` has passed and something is missing |
| `waiting`, `unproven` | `false` | A signature is wrong, a content differs, a confirmation was used twice, or no confirmed cause exists |
| `unproven` | `proven` | The missing piece has arrived and passed |

**Stop order:** `active` → `lifted` (two staff) or `ended` (time in the order). **Finding:** `open` → `confirmed` or `dismissed` → `closed`.

## 4. How it works

### 4.1 Where the facts come from

| Source | Content | Way |
|---|---|---|
| `tap` in the cell | Every change of every database, in its order | Reading right on the change stream only. The tap has no other ability and writes nothing |
| Every part | What it does, while it does it | Directly to the collector, never through another part |
| Guard | Permits, refusals, counters | Directly |
| Key services | Every use of a key | The device's own log |
| Network | Refused connections, amounts of traffic for each pair | From the machines, not from the programs |
| Gates and `callback` | The messages that really went out and came in, encrypted for the watch | Directly |
| Banks and networks | Statements and reports of the settlement accounts | A second delivery straight to the watch, with an own read-only credential, wherever the bank or network allows it |
| Plugin platform | Published releases of the app's plugins, use of its keys, its own alarms | [CR-0011](../../../coordination/requests/CR-0011-signals-for-the-watch.md) |
| Release line | Approved builds and where they may run | Signed list |

The sources overlap on purpose. A lie of one part contradicts another source.

### 4.2 Second bookkeeping

For each movement the watch asks, with its own code:

1. Is there a proof of the class that belongs to the type ([proofs](../contracts/proofs.md) §13), and is it genuine?
2. Does the confirmed content, written again from the movement, equal the signed bytes?
3. Was this confirmation, mandate execution or inbound reference counted before?
4. Do the lines of the journal equal those that the definition of the type gives for these amounts?
5. Is the owner of every account the one who opened it, by the record of the opening?
6. Has the transaction a cause that fits its rows, from a part that may make such changes?
7. For an exit: is there a permit with the same amount and destination, and a statement of the connector?
8. For `rule`: is the amount the one that the signed rule gives for the recorded inputs?

**Where the proofs come from.** When an approval is used, `identity` writes its evidence into the same transaction, sealed to the proof key of the watch. Gates, connector programs, guard and PIN service send their statements straight to the collector. The checking program of the watch opens a proof only in its memory; stored and archived it is always sealed.

A movement that passes is `proven`. Credits count for the cover only when proven. Debits and holds count at once, proven or not. So a fault of the watch can hold money back, but never set money free.

The cover of all accounts that changed goes to the guard every `watch.coverInterval`. A full list goes out after a start and once an hour.

### 4.3 Money that comes from outside

A connector program could invent incoming money. Therefore:

- An inbound statement counts at once as long as the amount is at most `watch.inboundSingle` and the sum of inbound money of this connector that no bank or network has confirmed stays below `watch.inboundOpen`.
- Everything above counts when the second delivery of the bank or network, or the statement of the settlement account, contains it. Instant payment networks deliver this within seconds or minutes.
- An inbound amount that is not confirmed by the end of the next business day becomes a finding.

The receiver sees the money at once and can pay with it inside the system. Only sending it out waits.

The watch reads amount and destination in the original message that the gate or `callback` has stored, at the registered places, and compares them with the connector's statement.

**Payments from USSD** have no signature of a phone. The operator knows which sessions really took place. Where the operator delivers its session list to the watch, a USSD confirmation without a session is `false`. When payments from USSD exceed the signed profile of the hour, money received from them counts for the cover only after `watch.ussdSettle`.

### 4.4 Changes and causes

Each row in the change stream names its cause. The watch checks that the cause exists in the same transaction, that its part may change this table, that the number of rows fits, that the request appears in the records of the part that called, and that the build is approved. A change of tables, roles or rights of the database outside an approved migration is a finding of the highest severity, whatever its cause says.

### 4.5 What the parts tell

Each instance sends its records as a chain and a signed mark every second. The watch compares:

| Comparison | Finding |
|---|---|
| Number or hash does not fit | `chain_broken` |
| No mark for `watch.silentPart` while the machine lives | `silent_part` |
| Caller says it called, the called part says nothing, or the reverse | `sides_differ` |
| A call that is not in the call table | `foreign_call` |
| Number of persons read, keys used or files opened far above the signed profile of the part | `unusual_amount` |
| A build, machine or certificate that the release line does not know | `foreign_program` |
| Any use of a decoy | `decoy_touched` |

The profile of a part (what it calls, how often at most per minute, how many persons it reads) is made from tests and a period of normal operation, signed by two safety staff, and is part of the delivery.

### 4.6 Roots

Every minute the watch takes the last hash of every chain of the cell, joins them, signs the result, writes it to the archive and has it signed by a second place under another administration: for a bank on its own servers its auditor or a second data centre, in a shared installation the institution itself. Anyone with the public keys can check a day without access to its content.

### 4.7 Stopping

An order names what stops: the cell, an exit, a connector, a part, a module, a person, an account, a key or a build. Every part keeps a stream to the watch and asks once a second as well; it acts within 1 s and confirms.

If a part does not confirm within `watch.stopAck`, the watch has it cut off at the network and its certificate withdrawn. This path does not run through the part.

Every person with the right `wallet.watch.stop` can stop anything alone, with a reason. Software may stop within the rules of §15. Nobody can lift alone, with one exception: the emergency stop that a person has set on the own account is lifted by the person's own evidence ([trust](trust.md) §4.3).

### 4.8 Second look

A person who approves a change on a page sees what the page shows. If the page or the part behind it is taken, everybody approves something false. Therefore the approving signature of each action of the classes `S3` and `S4` ([staff](staff.md) §15) is given in the safety console.

1. The content comes from the change stream, not from the portal and not from a call to a part. The console computes the digest and the text itself and shows them with its own code on its own web address.
2. The person who approves is the one with the right for this operation: the finance controller for a batch, the administrator of the guard for an exit. The console opens for this person only the changes that the person may sign (`SAF-066`).
3. The console adds what the watch knows from its own data: whether money ever went to this destination, how often this person has asked for the same this month, and whether the old value of the content is the value in force.
4. The part `staff` fetches signatures and objections with `watch.WatchSignatures`. The acting part, and for money that leaves the guard as well, compares the digest with its own content and checks the signature. A taken-over watch can hold a signature back, but not invent one.

The safety staff see all open changes of these classes. They can object to each one, but their signature approves nothing outside the watch.

### 4.9 Decoys

Customers, files, tables, addresses, keys and staff accounts that nobody uses. They look real. Whoever touches one has no lawful reason. The number and place change every month. Decoys are left out of reports, limits and statements by the watch's own list, not by a mark that an intruder could see.

### 4.10 Damage report

From causes, records and roots the watch writes at any time, and by itself with every confirmed finding, the report of [recovery](../recovery.md) §3: what the taken part did, changed, read, signed and sent; which movements are proven, unproven and false; which persons are concerned; and up to which minute everything can be believed.

### 4.11 If the watch itself is taken

It can stop a cell, which costs service and no money. It can send a false cover; the guard still needs the person's confirmation and stays within its caps. It cannot lift a stop, because each part checks the two staff signatures itself. It cannot change old evidence, because the second place has signed it. The archive is checked once a day by `wallet-verify`, a separate small program under the second place's administration.

## 5. Requirements

### 5.1 Collecting

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `SAF-001` | Records of every part **MUST** be stored outside the cell within 1 s at p99, at a place that neither the part nor the administrators of the cell can change or delete. | S, F, L | High | WIP |
| `SAF-002` | The change stream **MUST** be read without gaps from every database of the cell. If the tap falls behind by more than `watch.streamDelay` or loses its position, then the watch **MUST** raise a finding and the guard **MUST** get no new cover. | F, S | High | WIP |
| `SAF-003` | The tap **MUST** have only the right to read the change stream and to send it to the collector. It **MUST NOT** be able to read a table, write, or be reached by another part. | S | High | WIP |
| `SAF-004` | If the watch cannot be reached, then every part **MUST** keep its records for at least 24 h and send them in order afterwards. A part whose store of records is full **MUST** stop its work. | F | High | WIP |
| `SAF-005` | At least one outside statement for each settlement account **MUST** reach the watch on a way that does not pass the cell, where the bank or network offers it. Where it does not, the portal **MUST** show this as a known weakness of the cell. | C, R | High | WIP |

### 5.2 Money

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `SAF-010` | The watch **MUST** give every movement a verdict from the checks of §4.2, at p95 within 1 s and at p99 within 3 s after its transaction. | L, I | High | WIP |
| `SAF-011` | The bookkeeping of the watch **MUST** be written from this file and the definitions of the movement types, without code of `ledger` or `movement`, by sessions that worked on neither. | R | High | WIP |
| `SAF-012` | Only proven credits **MUST** raise the cover; every debit and hold **MUST** lower it at once. For any sequence of changes the cover **MUST NOT** exceed the balance that follows from proven movements alone. | P, M | High | WIP |
| `SAF-013` | A cover statement **MUST** contain every permit up to the number it names. A gap in the numbers of permits **MUST** stop the sending of cover for the cell. | P, F | High | WIP |
| `SAF-014` | When a movement becomes `unproven` or `false`, the watch **MUST** open a finding and stop the accounts concerned within 5 s. | S, F | High | WIP |
| `SAF-015` | Inbound money **MUST** count for the cover only within the limits of §4.3. | P, S | High | WIP |
| `SAF-017` | The connector's statement about money that came in or went out **MUST** be compared with the original message stored by the gate or `callback`. A difference **MUST** stop the connector. | S, C | High | WIP |
| `SAF-019` | A proof **MUST** be opened only in the memory of the checking program and of the replay, and **MUST** be stored only sealed. The key **MUST** lie in the partition of the watch. | S | High | WIP |
| `SAF-018` | A payment confirmed on USSD **MUST** be compared with the session list of the operator where one is delivered, and the rule for unusual hours of §4.3 **MUST** apply everywhere. | S, I | High | WIP |
| `SAF-016` | Once a day the sum of all accounts of the watch, the ledger of the cell and the statements of the settlement accounts **MUST** be compared. A difference that no known movement explains **MUST** be a finding. | I, E | High | WIP |

### 5.3 Changes, records and roots

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `SAF-020` | A changed row without a cause, with a cause of a part that may not change the table, or with another number of rows than the cause names **MUST** lead to a stop of the part and module within 5 s. | S, F | High | WIP |
| `SAF-021` | A change of tables, functions, roles or rights in a database that is not part of an approved migration **MUST** be found within 30 s and stop the module. | S | High | WIP |
| `SAF-022` | The comparisons of §4.5 **MUST** run for every instance of every part all the time. | S, L | High | WIP |
| `SAF-023` | Every `watch.rootInterval` the roots of all chains **MUST** be joined, signed, stored in the archive and signed by the second place. If the second place does not answer for 15 min, then safety staff **MUST** be told. | I, F | High | WIP |
| `SAF-024` | `wallet-verify` **MUST** prove for any range of the archive, with public keys alone, that nothing was changed, removed, added or put in another order, and otherwise name the first minute concerned. | P, S | High | WIP |
| `SAF-025` | Records and proofs **MUST** be stored for `watch.recordsKeep` and `watch.proofsKeep`. Nobody **MUST** be able to shorten this for stored data, including the operator of the storage. | S | High | WIP |

### 5.4 Stopping

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `SAF-030` | From the decision to stop until the last part concerned acts, at most 5 s **MUST** pass at p99, also when parts are overloaded. | F, L | High | WIP |
| `SAF-031` | A part that does not confirm within `watch.stopAck` **MUST** be cut off at the network and lose its certificate, without its own help. | F, S | High | WIP |
| `SAF-032` | The watch **MUST** carry out the reactions of §15 without a person. Each **MUST** be tested with the real order and a planted intruder. | S, E | High | WIP |
| `SAF-033` | Lifting a stop or choosing a wider service level **MUST** need the signatures of two different staff with the right `wallet.watch.lift` over the same content, and **MUST** wait `watch.liftWait` when the finding was confirmed. Every part **MUST** check both signatures itself. | S, U | High | WIP |
| `SAF-034` | A stop that was ordered by software for a single person or account **MUST** end by itself after `watch.stopMaxLife` unless staff have confirmed it or the person has asked for it with a request signed by the own phone; a stop of anything else **MUST NOT** end by itself. | I, F | Medium | WIP |
| `SAF-035` | A stop **MUST NOT** destroy work: movements keep their state, holds stay, and after the lift everything continues from its last recorded step. | F, E | High | WIP |
| `SAF-036` | More than `watch.autoStopLimit` stops of persons by software within an hour **MUST** turn into one finding for staff instead of further single stops, so that false signals cannot close the bank. A stop with the signature of the person's own phone **MUST** always act and **MUST NOT** count. | S, L | High | WIP |
| `SAF-037` | A stop with the reason `own_stop` **MUST** be lifted only with two staff signatures or with evidence of `approve+` of this person from a phone whose key was active before the stop, and not before the time that the evidence names. The watch and every part **MUST** check this themselves. | S, U | High | WIP |

### 5.5 Decoys and second look

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `SAF-040` | Every cell in `live` **MUST** have decoys of each kind of §4.9 in the numbers of `watch.decoys`, changed at least every 30 days. | I, R | High | WIP |
| `SAF-041` | A touched decoy **MUST** stop the part or staff account that touched it within 5 s. | S | High | WIP |
| `SAF-042` | No program of the cell **MUST** be able to tell a decoy from a real entry. A review **MUST** try it before each release. | S, R | High | WIP |
| `SAF-043` | For an action of class `S3` or `S4`, the acting part **MUST** refuse unless at least one approving signature carries the web origin of the safety console. | S, E | High | WIP |
| `SAF-044` | The safety console **MUST** compute the digest and the shown text itself from the complete content, and **MUST** show all fields that change, with old and new value. | S, E | High | WIP |
| `SAF-046` | The content of a change of class `S3` or `S4` **MUST** be shown in the console within 5 s after its preparation, taken from the change stream only. `watch.WatchSignatures` **MUST** hand over every signature and objection in order and without gaps, also after an interruption. | I, F, S | High | WIP |
| `SAF-045` | `watch.GetVerdicts` **MUST** answer only `proven` or `not yet proven`. Reasons, checks, findings and decoys **MUST NOT** leave the watch on this way, and no part of the cell **MUST** decide anything with the answer. | S, R | High | WIP |

### 5.6 Report

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `SAF-050` | The damage report for a part, instance, key, person of staff, build or range of time **MUST** be complete within 15 min for the last 30 days. | L, E | High | WIP |
| `SAF-051` | The report **MUST** name the last minute up to which every chain, root and verdict fits, as the point for a recovery. | P, S | High | WIP |
| `SAF-052` | The report **MUST** list the persons whose data was read or could have been read, by class of data, so that the duty to inform them can be met. Names are added in `people` by authorised staff. | S, E | High | WIP |

### 5.7 Independence

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `SAF-060` | The watch **MUST** run in an account, network and place of its own, with administrators who have no right in the cells, the guard or the release line. | S, R | High | SPEC |
| `SAF-061` | The watch **MUST NOT** have a credential with which money can be moved or data of a cell changed. A test **MUST** try every operation of the cell with the identity of the watch. | S | High | WIP |
| `SAF-062` | If the watch stops completely, the cell **MUST** continue with the reduced caps of [guard](guard.md) §4.5 and later at the level `safe`. | F, E | High | WIP |
| `SAF-063` | The watch **MUST** hold no name, phone number, document or other personal value in clear form. | S | High | WIP |
| `SAF-064` | Everybody **MUST** sign in to the console with a security key against the watch's own copy of the staff key list. The console **MUST** work while the cell, its staff module and its portal are down. | F, S | High | WIP |
| `SAF-065` | The watch and the guard **MUST** accept their copies of the lists of keys and assignments of the group `safety` at any age, because `staff` may be stopped for days. From an age of 24 h the console **MUST** show the age. A key or person that was stopped or ended **MUST NOT** return with another copy. | F, S | High | WIP |
| `SAF-066` | The console **MUST** open all pages to the group `safety`; policy, exits and second look to the group `guard`; and only the second look to any other person who holds a right that approves an operation of class `S3` or `S4`. The second look **MUST** show such a person only changes that this person may sign. Everybody else **MUST** be refused. From the staff network nothing but these pages **MUST** answer. | S, E | High | WIP |

## 6. Operations

| Operation | Caller | Purpose | Approval |
|---|---|---|---|
| `watch.PutRecords` | `system` (every part) | Records and marks | `none` |
| `watch.PutRoot` | `system` (every part with a chain) | Last hash of a chain | `none` |
| `watch.PutChanges` | `system` (`tap`) | Change stream | `none` |
| `watch.WatchOrders`, `ConfirmOrder` | `system` (every part) | Stop orders and levels; confirmation | `none` |
| `watch.RequestStop` | `system` (`trust`, `risk`) | Stop of one person, account or card; for an emergency stop with the pass of the person's phone. Answers with the signed order | `none` |
| `watch.RequestLift` | `system` (`trust`) | Lift of an emergency stop with the evidence of the person | `none` |
| `watch.BeginSignIn`, `FinishSignIn`, `EndSession` | `staff` | Sign-in to the console with a security key against the watch's own copy of the key list (`SAF-064`) | `none` |
| `watch.Stop` | `staff` | Stop anything at once | `permission`+`reason` |
| `watch.ProposeLift`, `SignLift` | `staff` | Lift or wider level | `four-eyes` |
| `watch.GetState` | `staff` | Level, stops, delays, exits against caps | `permission` |
| `watch.ListFindings`, `DecideFinding` | `staff` | Work on findings | `permission`+`reason` |
| `watch.ListChanges`, `GetChange` | `staff` | Second look: open changes of the classes `S3` and `S4` with their complete content | `permission` |
| `watch.SignChange`, `ObjectChange` | `staff` | Approving signature; objection. For the four operations of the second look the module itself compares the rights of the person with the operation of the change (`SAF-066`) | `permission` |
| `watch.WatchSignatures` | `system` (`staff`) | Signatures and objections given in the console, from a number on | `none` |
| `watch.StartReport`, `GetReport` | `staff` | Damage report | `permission`+`reason` |
| `watch.GetRoots`, `VerifyRange` | `staff`, `system` (second place) | Roots, proof of a range | `permission` |
| `watch.ListMovements`, `GetDay` | `staff` | Movements by verdict with their checks; comparison of a day with the statements | `permission` |
| `watch.GetRecovery` | `staff` | Steps of [recovery](../recovery.md) §4 with state, time and persons | `permission` |
| `watch.ConfirmStep` | `staff` | Confirm one step | `four-eyes` |
| `watch.ListDrills` | `staff` | Plan and results of the drills | `permission` |
| `watch.StartDrill` | `staff` | Planned test of a stop or a taken part | `four-eyes` |
| `watch.GetVerdicts` | `system` (`movement`) | `proven` or `not yet proven` for up to 100 movements, only to be shown | `none` |

## 7. Events

They are records of the watch and appear in the safety console. The cell learns of orders only through `watch.WatchOrders`.

| Event | When | Content |
|---|---|---|
| `watch.findingOpened`, `watch.findingClosed` | A finding was opened or closed | ID, kind, severity, part, order |
| `watch.stopOrdered`, `watch.stopLifted` | An order was given or lifted | Number, scope, reason, signers |
| `watch.levelChanged` | The service level changed | Old and new level, reason |
| `watch.rootWitnessed` | The second place has signed | Minute, hash |
| `watch.reportReady` | A damage report is complete | Report ID, range |
| `watch.drillFinished` | A drill ended | Kind, times reached |

## 8. Errors

| Code | Reason | When | Customer sees |
|---|---|---|---|
| `WLT-2701` | `SECOND_SIGNATURE_MISSING` | Lift without two valid signatures | — (staff) |
| `WLT-2702` | `LIFT_WAITING` | `watch.liftWait` has not passed | — (staff), with the time |
| `WLT-2703` | `SIGNER_NOT_ALLOWED` | The signer has no right, or prepared the content | — (staff) |
| `WLT-2704` | `CONTENT_CHANGED` | The content changed after the first signature | — (staff) |
| `WLT-2705` | `CHAIN_REFUSED` | Records that do not continue the chain | — (finding) |
| `WLT-2706` | `RANGE_NOT_AVAILABLE` | Outside the stored time | — (staff) |
| `WLT-2707` | `ORDER_UNKNOWN` | Confirmation of an order that does not exist | — (finding) |
| `WLT-2708` | `REPORT_RUNNING` | A report for this range is being written | — (staff) |
| `WLT-2709` | `STOP_LIMIT_REACHED` | `watch.autoStopLimit` | — (staff) |

## 9. Settings

They are signed by two safety staff and belong to the watch, not to the configuration of the cell.

| Key | Default | Bounds | Set by | Change |
|---|---|---|---|---|
| `watch.coverInterval` | 250 ms | 100–1,000 ms | Installation | Four-eyes |
| `watch.proofWait` | 10 s | 2–60 s | Installation | Four-eyes |
| `watch.streamDelay` | 5 s | 1–30 s | Installation | Four-eyes |
| `watch.silentPart` | 10 s | 3–60 s | Installation | Four-eyes |
| `watch.stopAck` | 3 s | 1–5 s | Installation | Four-eyes |
| `watch.stopMaxLife` | 24 h | 1–72 h | Institution | Four-eyes |
| `watch.liftWait` | 30 min | 0–24 h | Institution | Four-eyes |
| `watch.autoStopLimit` | 0.05% of active customers | 0.01–1% | Institution | Four-eyes |
| `watch.inboundSingle` | 1 daily product limit | 0–5 limits | Institution | Four-eyes |
| `watch.inboundOpen` | 2% of the settlement balance of the connector | 0–10% | Institution | Four-eyes |
| `watch.ussdSettle` | 30 min | 5–240 min | Institution | Four-eyes |
| `watch.rootInterval` | 60 s | 10–300 s | Installation | Four-eyes |
| `watch.decoys` | 50 customers for each million, 3 of every other kind | At least 20 and 1 | Installation | Four-eyes |
| `watch.recordsKeep` | 13 months | 3–60 months | Country | Four-eyes |
| `watch.recordsWaiting` | 1,000,000 records of a chain | 10,000–10,000,000 | Installation | Four-eyes |
| `watch.signalsWaiting` | 2,000,000 records of a chain | Not below `watch.recordsWaiting`, up to 20,000,000 | Installation | Four-eyes |
| `watch.proofsKeep` | As long as the movement must be kept | At least 13 months | Country | Four-eyes |

## 10. Permissions

| Permission | Allows | Operations |
|---|---|---|
| `wallet.watch.view` | See state, findings and stops | `watch.GetState`, `ListFindings`, `ListMovements`, `GetDay`, `GetRoots`, `VerifyRange`, `GetRecovery` |
| `wallet.watch.stop` | Stop anything alone | `watch.Stop` |
| `wallet.watch.lift` | Sign a lift or a wider level | `watch.ProposeLift`, `SignLift`, `ConfirmStep` |
| `wallet.watch.decide` | Decide findings | `watch.DecideFinding` |
| `wallet.watch.second_look` | See every open change of the classes `S3` and `S4` and object to it | `watch.ListChanges`, `GetChange`, `ObjectChange` |
| `wallet.watch.report` | Order and read damage reports | `watch.StartReport`, `GetReport` |
| `wallet.watch.drill` | Plan and start drills | `watch.ListDrills`, `StartDrill` |
| Every person whom the console lets in | Own sign-in and signatures within `SAF-066` | `watch.BeginSignIn`, `FinishSignIn`, `EndSession`, `ListChanges`, `GetChange`, `SignChange`, `ObjectChange`; a signature counts only with the right that approves the operation of the change ([staff](staff.md) §10) |

## 11. App pages

| Plugin / page | Purpose | Guard | Special states |
|---|---|---|---|
| Every page that moves money | Shows the notice "paused for safety" with what still works | signed in | Text for each service level comes from [recovery](../recovery.md) §5 |

## 12. Portal pages

The safety console is a small web workspace of its own, served by the watch, on its own address. It uses the look of the portals, but shares no code at run time with them.

| Page | Content |
|---|---|
| Now | Service level, open findings, active stops, exits against caps, delay of each source |
| Stop | One field to choose what stops, a reason, one button; a list of active stops |
| Findings | Evidence in the order of time, part, build, what software has already stopped, decision |
| Second look | Content of a change with old and new values, digest, signature. The only page for approvers who do not belong to the safety staff |
| Money | Movements by verdict, unproven and false ones with their checks, comparison of the day |
| Evidence | Roots and witnesses, proof of a range, download for auditors |
| Damage report | Order, progress, result with lists |
| Recovery | Steps of [recovery](../recovery.md) §4 with state, time and responsible persons |
| Drills | Plan, results against the targets |
| Guard policy | Values, proposal, signatures, objection ([guard](guard.md) §5.4) |

## 13. Acceptance examples

| ID | Given | When | Then |
|---|---|---|---|
| `SAF-001/a` | A part is taken over and its process is killed 2 s after the break-in | The archive is read | It contains every record until at most 1 s before the end, and the finding `silent_part` |
| `SAF-003/a` | The identity of the tap is stolen | The thief tries to read the table of persons and to write a journal | Both are refused by the database |
| `SAF-012/a` | A random sequence of 10,000 proven, unproven and false movements with holds and permits | The cover is computed after each | It never exceeds the balance from proven movements |
| `SAF-014/a` | An intruder with the rights of `engine` writes a balanced journal that gives a wallet ETB 1,000,000 | The change reaches the watch | Within 5 s the verdict is `false`, the account is stopped and the finding names role, instance and build |
| `SAF-015/a` | A connector program that is taken over reports ETB 50,000,000 for one wallet | The engine books it | The amount is above `watch.inboundSingle` and does not count for the cover; no original message of `callback` or gate fits the statement, so the connector is stopped (`SAF-017`) |
| `SAF-020/a` | Somebody changes a phone number directly in the database `vault` | The change arrives without a cause | The module `parties` is stopped for changes within 5 s; reading continues |
| `SAF-021/a` | A new database role with rights on all tables is created | The watch compares the catalogue | Finding within 30 s, module stopped |
| `SAF-024/a` | An archive of 30 days in which one record was removed by the operator of the storage | `wallet-verify` runs | It names the minute in which the root no longer fits |
| `SAF-030/a` | Full load of RL-1 | One member of staff stops the exit `network` | The last permit for this exit is given at most 5 s later |
| `SAF-031/a` | A taken-over part ignores a stop order | 3 s pass | It has no network connection and no valid certificate |
| `SAF-033/a` | A taken-over watch sends a lift without staff signatures | It reaches the guard | The guard refuses and records it |
| `SAF-036/a` | Invented signals ask for the stop of 5% of all customers | The limit is reached after 0.05% | No further single stops; one finding for staff |
| `SAF-041/a` | A support agent opens a decoy customer that no search of a real person could have shown | The record arrives | The staff session ends within 5 s and the finding names the person |
| `SAF-043/a` | A taken-over portal shows "ETB 5,000" while the change says ETB 5,000,000 | The finance operator signs in the portal; the finance controller opens the change in the safety console | The console shows ETB 5,000,000 and "No money ever went to this account"; the finance controller objects |
| `SAF-046/a` | The connection between watch and cell fails for 2 min | A finance controller signs a batch in the console during this time | The batch stays `held`; after the connection is back, the signature arrives once and the batch goes on |
| `SAF-066/a` | A finance controller, an administrator of the guard and a support agent have security keys | Each signs in to the console | The first sees the changes that wait for finance controllers and nothing else; the second sees policy, exits and the changes for the guard's group; the third is refused |
| `SAF-065/a` | The cell and its module `staff` have been stopped for 40 h; one safety key was reported lost and stopped 3 h ago | Two persons of the group `safety` sign a lift; then somebody tries it with the lost key | The two signatures count, and the console names the age of the list; the lost key is refused |
| `SAF-062/a` | The safety zone fails completely | Customers go on paying | Payments work with reduced caps after 10 min, and at the level `safe` after 60 min |

## 14. Decisions taken here

| Decision | Reason | How to change it |
|---|---|---|
| Unproven debits lower the cover at once | A fault must hold money back, not set it free | — |
| Software may stop without asking | An attack by software is over before a person has read the message | `SAF-032`, table §15 |
| Lifting waits 30 min after a confirmed finding | The first thing an intruder wants is that the stop goes away | `watch.liftWait` |
| The second place belongs to somebody else | Two places of one administration can be changed together | Contract with the operator |
| The watch stores encrypted personal values as they are in the change stream | It must see that something changed, not what | — |
| One console for guard and watch | Fewer programs that serve browsers | Decision record |
| Approvers of the cell enter the console for one page | A second display is worth something only if the person who decides looks at it | Decision record |
| The interface is not built: the generator cannot read the callers of `PutRoot` ("every part with a chain"), of `VerifyRange` ("second place"), `staff` with `none` at the sign-in, and the permission row "Every person whom the console lets in" | Who may call is not the builder's to change; nothing is callable until the maintainer settles the four rows | Maintainer changes the rows |
| Definitions: `p2p_transfer`, `own_transfer`, `bank_transfer_in`, `reversal` (full mirror), `bank_transfer_out`, `account_transfer`, `instant_out`; every other type, a part of a movement, exchange, a later day, `for` and `approve+` stay `unproven` or `false` | What is not known is refused | Add definitions |
| Every confirmation is checked with the shared library; the time of judgement is the creation of the movement, and one that arrives more than 60 s late after the confirmation has ended is `unproven` | The cell writes the time of creation | — |
| The signed content is compared row by row; the payee must be the number of the credited wallet | A name cannot be written again from a movement | — |
| A lift signs `lift <order> <scope> <cell>`, a wider level `level <order> <level> <cell>`; both always wait `watch.liftWait`. No content is declared that a person signs to lift an own stop (no subject or act for it in the shared library), so the watch takes no such request and every part refuses a lift by evidence: an own stop is lifted by two staff (`SAF-037`) | A lift of one cell or order must not count for another | Contract of the staff signature |
| No cover while any database entered for the cell has not caught up, or a permit is missing | A silent tap must not look current | — |
| A reversal is signed over the canonical object `movement`, `original`, `amount`, `currency`, `v`, whose hash is the `digest` and whose `movement` is the `ref` of the staff content | The documents name no complete content of a reversal | `movement`, `operations` |
| A mark is signed over `mark <part> <instance> <seq> <hash> <at> <cell>`, a list of the operator over `sessions <cell> <complete>` and the sessions | Contracts give no form | [proofs](../contracts/proofs.md) §11.2 |
| Without a signed profile of USSD the limit of an hour is 0: money from every payment typed on a line counts after `watch.ussdSettle` | No profile is not permission | Installation |
| An archive that does not hold what it takes for the longer of `watch.recordsKeep` and `watch.proofsKeep` gets nothing | A store that can let go is no evidence | — |
| A connector without an entered exit stops every exit; `unusual_amount` is judged only for parts with a signed profile; a second one stops the part, since orders know no purpose | Stricter where the exit is unknown | Installation, contract of the scope |
| Orders are signed again each time they are handed out; a part that was never told of the watch is at `safe`, and with a missing or contradicting order it holds the cell | A part that starts late must be able to read every order | — |
| A record is read with every member of [proofs](../contracts/proofs.md) §11.2 in its one form; an unknown member, a name or a line break refuses the batch, and nothing of it is archived | A refused record must not take the number of the true one | — |
| A signal code is one of [security](../security.md) §5, or `foreign_release` or `forbidden_ability` of §15 | §15 names two that §5 does not | Security §5 |
| Only the watch sends to `server.monitoringTarget`; a signal is queued with the record and never removed | SCR-121; a part that is taken must have no way to the monitoring | — |
| A module takes no record until the installation has applied `watch.recordsWaiting` and `watch.signalsWaiting` | A default of a migration is not the registry | `kit.set_record_limit` |
| A decoy is matched to records apart from their intake, the stop it brings has the reason `finding`, and a decoy taken out still counts as one | Nothing in an answer, a time or an order may tell a decoy from a real entry | — |
| A stop order cannot name a staff account: a touched decoy stops the part that served the person, and a finding names the person for the module `staff` | The scope of the contract has no staff | A scope in the shared library |
| A decoy is changed after 29 days | 30 days are the most | — |
| A change is read from `staff.change` (`id`, `class`, `content`, `complete`, `prepared_by`): `content` is the staff content of [proofs](../contracts/proofs.md) §4, `complete` the canonical object whose hash is its digest, with the same `amount`, `currency` and `to`; every member is shown, `old_x` beside `new_x` | The documents name no form of a complete content; what is signed and what is shown must not differ | `staff` |
| A value with a control character or a change of direction is not shown and not signed | It could look like another value | — |
| An approval is a signature over the content, an objection over `object ` and the content | One must not count as the other | Contract of the staff signature |
| The safety console page and whether the old value is the one in force are not built; the sign-in and the rights stand as functions of the watch | No console program; the watch has no copy of the configuration | — |
| A challenge lives 2 min and is spent by the first answer; a session lives 15 min and is not prolonged; key and rights are read again at every call | No document gives the times; an end must act on an open session | `SAF-064` |
| The entries of the staff key list reach the copy only through `StaffList`, whose implementation has checked their signatures; none is in this build | The format of the entries after the ceremony is not shared in `proofs` | `SAF-065` |
| A key is refused while a stop order `key:<credential in base64url>` stands, and a person who has touched a decoy | A stopped key must not sign in | `SAF-065` |
| A record of kind `config` without subjects says in `number` the snapshot that the part uses; approved releases come through `Surroundings` | No record field and no shared form of a release exist | `CFG-049` |
| The report covers a part, instance, build, key, person of staff or range; changes are known by part only, so for the others they are `possible`; a silence of more than 1 h is named as a period without records | What is not known is said, not left out | — |
| Everybody whom the watch knows and who was not read is `possible` wherever a part is concerned; the class of data is the purpose of the read | The watch holds no rights on tables of personal data: too many to inform is the safe side | Table of classes by purpose |
| The minute up to which all fits lies before the first finding, the first movement not proven and the first database that fell behind, and not after the last root; without a root there is none | What nobody witnessed is not believed | `SAF-051` |
| Only a part that may write movements hands a proof to `kit.sealed_proofs` | No other part may take the place of a proof | `kit-db` migration 0005 |
| Before its first answer of the watch a program refuses every change except those of `config`, `message`, `report` and `risk`; later it goes on with what it keeps | Sign-in and money wait for the watch; what moves neither goes on | — |
| A lift counts in a part only with two signatures that fit the keys of the file `lifters` of its folder; without the file nothing is lifted | No part has a copy of the staff keys yet | `SAF-033` |
| `wallet-watch` signs each served order for the part that asks, and takes the name of a confirming part from its certificate alone | A part believes only statements for itself and confirms only for itself | — |

## 15. Automatic reactions

| Finding | Severity | What the watch does at once |
|---|---|---|
| `false_movement` | Highest | Stops the accounts concerned; with 3 in 10 min the cell goes to `tightened`, with 10 to `safe` |
| `unproven_movement` | High | Stops the accounts concerned until the proof arrives |
| `permit_without_instruction`, `outside_without_permit` | Highest | Stops the connector and the exit |
| `uncaused_change` | Highest | Stops the module for changes; replaces the part |
| `foreign_schema` | Highest | Stops the module; withdraws the database role |
| `chain_broken`, `silent_part` | High | Replaces the instance; with 3 in 10 min stops the part |
| `sides_differ`, `foreign_call`, `forbidden_ability` | High | Replaces the instance, keeps a copy of its memory; with 3 in 10 min stops the part |
| `foreign_program` | Highest | Cuts it off at the network, withdraws the certificate of its machine |
| `unusual_amount` | High | Halves the permitted rate of the part; with a second one stops the purpose |
| `decoy_touched` | Highest | Stops the part or staff account |
| `foreign_signature` (a key was used and no part says so) | Highest | Stops the key |
| `foreign_release` (a plugin of the app that the institution did not approve) | Highest | Stops sealed calls of this plugin version; tells the platform's staff |
| `message_differs` (statement and original message do not agree) | Highest | Stops the connector and the exit |
| `inbound_unconfirmed` | High | Connector's inbound money no longer counts for the cover |
| `day_difference` | High | Cell goes to `tightened` until explained |
| `cap_reached` (exit or cell) | High | None beyond the cap; staff are called |

"Replaces the instance" means: the identity ends, the process is stopped, a copy of its memory goes to the archive, and a clean instance starts from the release line. Staff are called for every finding of the severity `high` and above, at any hour.
