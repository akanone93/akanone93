# Operations (`OPS`)

All work of bank staff on customers, payments and the running system goes through one place. It finds a customer, shows the record for a stated reason, holds the work queues, moves money only by a controlled adjustment, keeps the audit log of the wallet system, shows the state of the system and makes every export traceable.

| | |
|---|---|
| Module | `operations` · prefix `OPS` · risk High |
| Depends on | Every module; [staff](staff.md) for sign-in, rights and changes with signatures |
| Used by | `reporting`, `migration`, the operations portal |
| Package and schema | `wallet/backend/modules/operations`, package `ops`, schema `ops` in `core`; own process of the part `staff` |
| Errors | `WLT-2500` to `WLT-2549` |

The module has no rights of its own. Each call to another module carries the pass of the staff person who asks, and that module decides with its own copy of the signed lists ([staff](staff.md) §4.3). Whoever takes this program over can therefore only do what a signed-in person is asking for at that moment, and nothing that needs a signature.

## 1. Scope

**In:** the delivered staff roles and their conflicts, customer search, the customer view, actions on customers, work queues, adjustments, the audit log, system pages, daily checklists and shift notes, announcements to staff, help beside pages, training mode, exports and bulk actions of staff, assisted services in a branch, productivity of the portal.
**Out:** staff persons, security keys, sign-in, assignment of rights, signatures and emergency access ([staff](staff.md)); stops and findings ([watch](watch.md)); payout destinations ([guard](guard.md)); the decisions themselves and their effects (the owner module of each queue); reports and their schedules (`reporting`); movement of data from an old system (`migration`).

## 2. Data

No field of this module holds a name, telephone number, identity number, address or free text of a person. Free text written by staff (reasons, comments, hand-over notes) is stored as a note in `parties` and referred to by `nte_` ID.

### 2.1 Staff link

| Field | Type | Notes |
|---|---|---|
| `person_id` | `stf_` ID | From `staff` |
| `party_id` | `pty_` | Party record of the person or of a relative |
| `kind` | `own`, `relative` | Declared by the staff member, confirmed by a second person |
| `unit` | code | Branch or team of the user |
| `from`, `until` | instant | Period of validity |

### 2.2 Customer view

| Field | Type | Notes |
|---|---|---|
| `id`, `person_id`, `party_id` | | |
| `reason` | `case`, `call`, `review`, `request`, `audit` | |
| `subject_id` | ID or empty | Case, queue item or request that justifies the view |
| `opened_at`, `expires_at`, `closed_at` | instant | |
| `revealed` | list of field codes with time and reason | Never the values |
| `customer_visible` | boolean | Fixed at opening from `ops.customerViewVisibility` |

### 2.3 Queue item

| Field | Type | Notes |
|---|---|---|
| `id` | text | |
| `kind` | code of §18 | |
| `subject_id` | ID | Entity of the owner module |
| `party_id` | `pty_` or empty | Customer concerned |
| `priority` | `critical`, `high`, `normal`, `low` | Given by the owner |
| `deadline_at` | instant | |
| `reason_code` | code | Why the item exists |
| `state` | §3.1 | |
| `claimed_by`, `claimed_at`, `last_activity_at` | | |
| `skills` | list of codes | From the queue configuration |
| `proposal` | decision code, amounts, IDs, `nte_` | Present in `proposed` |
| `decided_by`, `approved_by`, `decision` | | |
| `links` | list of item and entity IDs | |
| `etag` | text | |

### 2.4 Adjustment

| Field | Type | Notes |
|---|---|---|
| `id` | text | |
| `lines` | list of ledger account ID, side, `Money` | At least two, balanced |
| `pair_codes` | list | Rows of `ops.adjustmentPairs` used |
| `amount` | `Money` | Sum of the debit side |
| `reason_code` | `compensation`, `correction`, `difference`, `write_off`, `funding`, `proof_repair` | |
| `evidence` | list of object references | At least one |
| `case_id` | `cas_`, `dsp_`, `cmp_`, `exc_` or queue item | |
| `state` | §3.3 | |
| `change_id` | `chg_` ID | Preparer, signatures, waiting time and end, kept by `staff` |
| `preview_hash` | bytes | Hash of the journal that will be posted; part of the signed content |
| `movement_id` | `mov_` or empty | |

### 2.5 Audit entry

| Field | Type | Notes |
|---|---|---|
| `id` | `aud_` | |
| `seq` | integer | Without gaps per institution |
| `at` | instant | |
| `actor_kind`, `actor_id` | `staff`, `customer`, `system` and its ID | |
| `role`, `session_id`, `device_id`, `channel` | | |
| `action` | operation name | |
| `subject_ids` | list | IDs only |
| `reason_code`, `reason_ref` | code, `nte_` | |
| `result` | `ok`, `refused` with error code | |
| `old_state`, `new_state` | codes | Never values |
| `cause` | `cau_` ID | The transaction of the action ([proofs](../contracts/proofs.md) §11) |
| `previous_hash`, `hash` | bytes | Chain |

### 2.6 Other records

| Record | Content |
|---|---|
| `export` | ID, staff ID, kind, filter codes, record count, reason, state, file reference, SHA-256, expiry, downloads |
| `bulk_job` | Action, file reference, hash, row count, per-row results, change ID, state |
| `checklist_day` | Role, business date, points with result, signer, time |
| `shift_note` | Team, shift, `nte_`, author, acknowledged by |
| `announcement` | Audience roles, texts, start, end, must acknowledge |
| `saved_filter` | Owner staff ID, page, filter codes; no personal values |

## 3. States

### 3.1 Queue item

```mermaid
stateDiagram-v2
  [*] --> new
  new --> claimed
  claimed --> new
  claimed --> waiting
  waiting --> claimed
  claimed --> proposed
  claimed --> decided
  proposed --> decided
  proposed --> returned
  returned --> claimed
  claimed --> escalated
  new --> escalated
  escalated --> claimed
  decided --> [*]
```

| From | To | When |
|---|---|---|
| — | `new` | The owner module puts the item |
| `new`, `returned`, `escalated` | `claimed` | A person claims or takes it |
| `claimed` | `new` | Released, or `ops.claimIdleTimeout` without activity |
| `claimed` | `waiting` | Information from a customer or an outside party is awaited, with a date |
| `waiting` | `claimed` | The answer arrives or the date is reached; the same person, or `new` if absent |
| `claimed` | `proposed` | A decision that needs four eyes is prepared; its change is open in `staff` |
| `claimed` | `decided` | A decision without four eyes is applied |
| `proposed` | `decided` | A second person approves and the owner accepts the decision |
| `proposed` | `returned` | The second person returns it with a reason |
| `new`, `claimed` | `escalated` | By a person, or `ops.escalateBefore` ahead of the deadline |
| any not final | `decided` | The owner withdraws the item because its subject is settled; decision `withdrawn` |

`decided` is final.

### 3.2 Customer view

| From | To | When |
|---|---|---|
| — | `open` | `ops.OpenCustomer` succeeds |
| `open` | `closed` | Closed by the person, or the session ends |
| `open` | `expired` | `ops.customerViewLifetime` has passed |

`closed` and `expired` are final.

### 3.3 Adjustment

| From | To | When |
|---|---|---|
| — | `prepared` | `ops.PrepareAdjustment` |
| `prepared` | `second_approved` | The second signature under an amount above `ops.adjustmentLimit` |
| `prepared`, `second_approved` | `approved` | The last needed signature |
| `prepared`, `second_approved` | `rejected` | A person who may sign objects |
| `prepared`, `second_approved` | `expired` | `staff.changeLife` has passed |
| `prepared` | `withdrawn` | By the preparer |
| `approved` | `posted` | The movement of the type `adjustment` completed |
| `approved` | `failed` | The movement was refused or failed |

`posted`, `failed`, `rejected`, `expired` and `withdrawn` are final.

### 3.4 Export

| From | To | When |
|---|---|---|
| — | `requested` | A person asks |
| `requested` | `approved`, `rejected` | A second person decides, where needed |
| `approved` or `requested` | `ready` | The file is written |
| `ready` | `expired` | `ops.exportFileLifetime` has passed; the file is deleted |

## 4. How it works

**Requests.** The portal is one client of this module. The shared request layer checks the pass of the person and the right for the operation; the module checks the rules of this file, writes the audit entry and calls the owner module with the same pass. The owner module checks pass and right again.

**Decisions.** §17 gives each sensitive action a class. From class `S1` the acting module writes the complete content, opens a change with `staff.PrepareChange`, and the persons sign it with their keys. The operations `ops.Approve…` hand the signed change to the acting module, which checks every signature and the digest itself before it acts ([staff](staff.md) §4.5). This module can lose, delay or repeat a decision, but not invent one.

**Queues.** Owner modules do not call this module: the shared crates declare the interface `StaffQueue` with `Put` and `Withdraw`, which `operations` implements. A call is written to the outbox of the caller in its transaction and delivered at least once. A decision in a queue is carried out by calling the decision operation of the owner module with the pass of the person and, where needed, the signed change.

**Audit log.** The shared audit crate writes each entry into the transaction of the action and into the chain of records of the acting part, which reaches the watch within a second. This module keeps the entries for the search by staff. What it stores is a copy: the evidence is the archive of the watch, which nobody in the cell can change.

## 5. Requirements

### 5.1 Identity, roles and access

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `OPS-001` | The module **MUST** serve a staff request only with a valid pass of a staff session and a right that its own copy of the signed lists gives (`STF-020`). It **MUST** hand the same pass to every module it calls and **MUST NOT** call one without it, except to receive queue items and audit entries. | S, F | High | WIP |
| `OPS-002` | The roles of §14 **MUST** be delivered as content that two access administrators sign at the first start, and an institution **MUST** be able to define further roles from the same rights with a change of class `S4`. | I, C | Medium | WIP |
| `OPS-003` | Conflicts of rights are refused. Replaced by `STF-022` with the list of §15. | S, U | High | WITHDRAWN |
| `OPS-004` | A fresh confirmation with a security key. Replaced by a signature over the content (`STF-030`). | S, E | High | WITHDRAWN |
| `OPS-005` | The preparer does not approve. Replaced by `STF-031`. | S, I | High | WITHDRAWN |
| `OPS-006` | The role `auditor` **MUST** be unable to call any operation that changes state, apart from recording its own customer views and exports. | S | High | WIP |
| `OPS-007` | Administration of access never meets money or customer data. Replaced by `STF-026`. | S | High | WITHDRAWN |

### 5.2 Search and customer view

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `OPS-010` | `ops.SearchCustomers` **MUST** accept exactly one of these exact values: telephone number, identity number, wallet number, card last four digits with a part of the name of at least 3 letters, movement reference, party ID. A search by part of another value **MUST** be refused with `WLT-2503`. | S, U | High | WIP |
| `OPS-011` | A search **MUST** return at most `ops.searchMaxResults` entries, masked, and **MUST NOT** say how many further records match. | S | High | WIP |
| `OPS-012` | Every search **MUST** be written to the audit log with the kind of value and the number of results, never the value, and counted; above `ops.searchDailyMax` for one person the module **MUST** refuse with `WLT-2504` and alert. | S, I | High | WIP |
| `OPS-013` | A customer view **MUST** be opened only with one of the reasons `case`, `call`, `review`, `request` or `audit`, and, for `case` and `review`, with the ID of an open item that concerns this party; otherwise `WLT-2505`. | S, E | High | WIP |
| `OPS-014` | The view **MUST** show masked values and the sections overview, accounts, movements, devices, limits, consents, cases, messages and notes, each only with the right of the owner module. | S, E | High | WIP |
| `OPS-015` | When the view is older than `ops.customerViewLifetime`, further reads **MUST** be refused with `WLT-2506` and the portal **MUST** remove the data from the screen. | S, F | High | WIP |
| `OPS-016` | Full values **MUST** be shown one field at a time, with a reason, through `party.Get`, under the limits of PTY-043, and recorded in the view. | S | High | WIP |
| `OPS-017` | If the party is the staff member's own, that of a declared relative, or that of a colleague of the same unit, then the module **MUST** refuse with `WLT-2507`, on every operation that concerns this party, and alert the compliance officer. | S, I | High | WIP |
| `OPS-018` | If risk marks the party as a person of public interest or the institution marks it as protected, then the module **MUST** refuse with `WLT-2508` without `wallet.ops.view.protected`. | S | High | WIP |
| `OPS-019` | Every customer view **MUST** be recorded, publish `ops.customerOpened`, and, where `ops.customerViewVisibility` says so, be listed to the customer with date, time, role and reason code, never the name of the staff member. | I, E | High | WIP |
| `OPS-020` | Views with the reason `audit`, and views made for a suspicious-activity report, **MUST NOT** be shown to the customer. | S | High | WIP |

### 5.3 Actions on a customer

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `OPS-030` | Every action of staff on a customer **MUST** be offered only from an open customer view or a claimed item, and **MUST** follow the row of §17 for preparer, approver, class, reason and message. | S, E | High | WIP |
| `OPS-031` | An action of §17 **MUST** be carried out by calling the operation of the owner module; this module **MUST NOT** write data of another module. | I, S | High | WIP |
| `OPS-032` | An action of class `S1` or higher **MUST** act only on a change that is signed as its class asks. If the content or the state of the subject has changed since the first signature, then the module **MUST** refuse with `WLT-2509`, let the change end and tell the preparer. | I, S | High | WIP |
| `OPS-034` | If the owner module refuses the action, then the module **MUST** show its error, keep the item open and record the refusal. | I, E | Medium | WIP |
| `OPS-035` | If the answer of the owner module is lost, then the module **MUST** repeat the call with the same idempotency key until it receives an answer, and **MUST NOT** show success before that. | F | High | WIP |
| `OPS-036` | An action that only stops or blocks (class `S0`) **MUST** work at every service level of the cell, also when `staff`, `configuration` or the queue are down and the signed lists are older than `staff.listAge` (`STF-025`). | F, S | High | WIP |

### 5.4 Queues

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `OPS-040` | All items of all kinds of §18 **MUST** use one form with kind, subject, priority, deadline, reason code and the states of §3.1. | U, C | Medium | WIP |
| `OPS-041` | When the same kind, subject and key are put again, the module **MUST** keep one item; a later `Put` with a higher priority or earlier deadline **MUST** update it. | P, I | High | WIP |
| `OPS-042` | At most one person **MUST** hold the claim of an item; a second claim at the same moment **MUST** be refused with `WLT-2510` and name the role of the holder. | P, F | High | WIP |
| `OPS-043` | When a claim has had no activity for `ops.claimIdleTimeout`, the module **MUST** return the item to `new`; drafts of the holder **MUST** be kept. | F, I | Medium | WIP |
| `OPS-044` | A holder **MUST** be able to hand over an item to a named person or back to the queue with a note; the new holder **MUST** pass the same checks as a claim, and comments on the item **MUST NOT** be changed after saving. | I, E | Medium | WIP |
| `OPS-045` | Take next **MUST** give the oldest item of the highest priority whose kind and skills match the person and that the person may decide, ordering by deadline within one priority. | U, P | Medium | WIP |
| `OPS-046` | A person **MUST NOT** be given, claim or approve (also their own proposal) an item about their own party, a relative, a colleague of the same unit, or a decision that the person made before (`WLT-2511`). | S, I | High | WIP |
| `OPS-050` | The module **MUST** show each item as green until `ops.deadlineAmber` before its deadline, amber until the deadline and red after it, and **MUST** raise an alert for every red item. | U, I | Medium | WIP |
| `OPS-051` | Statistics **MUST** show volume, age, time to decision and breaches by kind and team. A page visible to other staff **MUST NOT** rank persons. | S, E | Medium | WIP |

### 5.5 Adjustments

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `OPS-060` | A change of money by staff **MUST** be only a movement of the type `adjustment`, prepared here and submitted to `movement` after approval. | S, I | High | WIP |
| `OPS-061` | The preparation **MUST** be refused with `WLT-2512` unless every line pair is in `ops.adjustmentPairs`, the lines balance, and reason code, evidence and a linked case are present. | U, S | High | WIP |
| `OPS-062` | The preparation **MUST** show the journal that will be posted and the balances before and after. The signatures **MUST** cover exactly this journal. | I, E | High | WIP |
| `OPS-063` | An adjustment **MUST** be a change of class `S2`, above `staff.moneyStep` of class `S3`, and above `ops.adjustmentLimit` **MUST** need a third signature. | S, E | High | WIP |
| `OPS-064` | If a debit would exceed the available balance of an account that may not be overdrawn, then the module **MUST** refuse with `WLT-2513` at preparation and again at approval. | I, P | High | WIP |
| `OPS-065` | If the subject movement can be settled by a return, a refund or a reversal, then the module **MUST** refuse the adjustment with `WLT-2514` and name the fitting operation. | U, E | High | WIP |
| `OPS-066` | A wrong adjustment **MUST** be corrected only by `movement.Reverse` of its movement; a posted adjustment **MUST NOT** be edited. | M, S | High | WIP |
| `OPS-067` | An approval **MUST** have one effect only: a repeat or a second approver at the same time **MUST** receive the state already reached. | P, F | High | WIP |
| `OPS-068` | The module **MUST** produce a daily report of all adjustments prepared, posted, rejected and expired, with persons and reasons, for the finance controller and the auditor. | I | Medium | WIP |
| `OPS-069` | While an adjustment waits for signatures, `ops.GetAdjustment` **MUST** leave out amount, lines and balances for a person who may sign, until this person has entered the same amount from the evidence with `ops.EnterAmount`. The module **MUST** compare the entry itself, **MUST** allow `ops.amountTries` entries, and then **MUST** refuse the signature of this person with `WLT-2520`. The safety console shows the complete content (`SAF-044`). | S, I | High | WIP |

### 5.6 Audit log

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `OPS-070` | Every action of staff, customers and the system that changes state or reads customer data by staff **MUST** produce an audit entry with the fields of §2.5, in the transaction of the action. | I, F | High | WIP |
| `OPS-071` | Entries **MUST** be chained by hash for each cell. The last hash **MUST** go into the root of every minute ([proofs](../contracts/proofs.md) §12), and each entry **MUST** also be in the archive of the watch as a record of the part that acted. | I, S | High | WIP |
| `OPS-072` | A verification **MUST** compare the entries of a period with the roots and the archive, find any changed, removed, added or reordered entry, and name the first minute concerned. | P, S | High | WIP |
| `OPS-073` | No operation, role or database account of the program **MUST** be able to change or delete an entry before the retention period of the country ends. | S | High | WIP |
| `OPS-074` | If an entry cannot be delivered for 60 s, then the module **MUST** alert; the outbox **MUST** keep it until stored, and the chain **MUST** stay without gaps in `seq`. | F | High | WIP |
| `OPS-075` | `ops.ListAudit` **MUST** search by time, actor, role, action, subject, party, result and reason, in pages, and every search by party **MUST** itself be audited. | I, S | High | WIP |
| `OPS-076` | An export of audit entries **MUST** need the class `S3`, a reason and the right `wallet.ops.audit.export`. | S, E | High | WIP |
| `OPS-077` | Entries of customers **MUST** be opened only with a customer view reason. | S, E | Medium | WIP |
| `OPS-078` | Entries about a suspicious-activity report or a case of the kind `aml` or `insider` **MUST** be returned only to holders of the right for them. For everybody else list, number, order and answer time **MUST** give no sign that an entry was left out; `seq` is not part of the answer. | S | High | WIP |

### 5.7 System pages and emergency access

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `OPS-080` | The system pages **MUST** show connectors, failed jobs, failed events, schedules, day closing, proofs, configuration releases, feature switches, capacity and service levels, each with its age. | E | Medium | WIP |
| `OPS-081` | Repeating or stopping a job or event **MUST** need the matching right and a reason, and **MUST** be safe when the job ran meanwhile. | I, F | High | WIP |
| `OPS-082` | If the source of a system value is unreachable, then the page **MUST** show "not known" with the time of the last value and **MUST NOT** show it as healthy. | F | Medium | WIP |
| `OPS-083` | Staff **MUST NOT** have access to any database through this module. | S | High | WIP |
| `OPS-084` | Emergency access with two approvals, scope, end and record. Replaced by `STF-040` and `STF-041`. | S, I | High | WITHDRAWN |
| `OPS-085` | Check of an emergency access afterwards. Replaced by `STF-042`. | I | Medium | WITHDRAWN |

### 5.8 Daily work

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `OPS-090` | Each role with a checklist **MUST** have one per business day, signed by one person with every point marked done or not done with a reason; an unsigned checklist at `ops.checklistDue` **MUST** raise an alert. | I, E | Medium | WIP |
| `OPS-091` | Hand-over notes **MUST** be kept per team and shift and acknowledged by the next shift; a note with customer data **MUST** be refused (`WLT-2516`). | U, E | Medium | WIP |
| `OPS-092` | Announcements to staff **MUST** be shown to the chosen roles for the chosen time, and one marked as required **MUST** be acknowledged before the next claim. | E | Low | WIP |
| `OPS-093` | Every page of the portal **MUST** offer help for that page in the language of the person, from the texts of the release. | E, A | Low | WIP |
| `OPS-094` | Where the environment is `test`, a training mode with generated customers **MUST** be offered and marked on every page; in `live` it **MUST** be refused (`WLT-2517`). | S, E | High | WIP |

### 5.9 Exports, bulk actions and branch service

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `OPS-100` | An export **MUST** need the right, a reason, at most `ops.exportMaxRows` rows, carry the staff ID and time in every file as a watermark, be encrypted and expire after `ops.exportFileLifetime`. | S, E | High | WIP |
| `OPS-101` | An export with personal columns **MUST** need a second person, above `staff.personsStep` persons the class `S3`. | S | High | WIP |
| `OPS-102` | Every download **MUST** be recorded, and a download after expiry or by another person **MUST** be refused (`WLT-2518`). | S, F | High | WIP |
| `OPS-103` | A bulk action **MUST** run only from a prepared file of at most `ops.bulkMaxRows` rows, checked completely before it is signed, with signatures over the file hash and the number of rows, and reported row by row. Above `staff.personsStep` persons it **MUST** need the class `S3`. | I, S | High | WIP |
| `OPS-104` | If a bulk action is interrupted, then it **MUST** continue without applying any row twice. | F, P | High | WIP |
| `OPS-105` | Assisted service in a branch **MUST** need the customer present, shown either by a confirmation in the app or by a checked identity document, recorded with `ops.ConfirmPresence`; without one the action **MUST** be refused (`WLT-2519`). A video call or a phone call **MUST NOT** count as presence. | S, E | High | WIP |
| `OPS-106` | Branch staff **MUST NOT** see or type a PIN, a password or a one-time code of a customer. | S, R | High | WIP |

### 5.10 Productivity

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `OPS-110` | Every queue and search action **MUST** be usable by keyboard alone, with a command palette and saved filters. | E, A | Low | WIP |
| `OPS-111` | The address of a portal page **MUST NOT** contain personal values; it contains only IDs and filter codes. | S | High | WIP |
| `OPS-112` | When the maker is asked for help, the cell **MUST** make a package with versions, digests of the settings, state of the parts, error codes and IDs, without personal data, amounts or secrets, and two staff **MUST** release it. The maker **MUST NOT** need an access to `live`. | S, E | High | WIP |

## 6. Operations

| Operation | Caller | Purpose | Approval |
|---|---|---|---|
| `ops.SearchCustomers` | `staff` | Find by one exact value | `permission` |
| `ops.OpenCustomer`, `CloseCustomer` | `staff` | Start and end a customer view | `permission+reason` |
| `ops.GetCustomerSection`, `RevealValue` | `staff` | Read a section or one full value | `permission+reason` |
| `ops.ConfirmPresence` | `staff` | Record that the customer stands at the counter: code from the app of the customer, or number of the document that was compared; valid for the open view | `permission+reason` |
| `ops.ListViews` | `customer` | Own list of views shown to the customer | `session` |
| `ops.PrepareAction`, `RejectAction` | `staff` | Prepare or reject an action of §17 | `permission+reason` |
| `ops.ApproveAction` | `staff` | Approve an action of §17 | `four-eyes+reason` |
| `ops.ListQueue`, `GetItem`, `GetQueueStats` | `staff` | Read queues and statistics | `permission` |
| `ops.ClaimItem`, `TakeNext`, `ReleaseItem`, `HandOverItem`, `EscalateItem`, `CommentItem`, `LinkItems` | `staff` | Work on items | `permission` |
| `ops.DecideItem` | `staff` | Decide or propose a decision | `permission+reason` |
| `ops.ApproveDecision`, `ReturnItem` | `staff` | Second step of a proposal | `four-eyes+reason` |
| `ops.ListAdjustments`, `GetAdjustment` | `staff` | Adjustments with journal, evidence, signatures and state | `permission` |
| `ops.PrepareAdjustment`, `WithdrawAdjustment` | `staff` | Prepare money correction | `permission+reason` |
| `ops.EnterAmount` | `staff` | Own entry of the amount before signing in the portal; the answer is equal or not equal, with the tries left | `permission` |
| `ops.ApproveAdjustment`, `RejectAdjustment` | `staff` | Approve or refuse | `four-eyes+reason` |
| `ops.ListAudit`, `VerifyAudit` | `staff` | Read and check the audit log | `permission` |
| `ops.ListExports`, `GetExport` | `staff` | Own exports; with the right to approve also those of others, without content | `permission` |
| `ops.RequestExport` | `staff` | Exports | `permission+reason`, `four-eyes+reason` with personal columns or audit entries or the package for the maker (`OPS-076`, `OPS-101`, `OPS-112`) |
| `ops.DownloadExport` | `staff` | Fetch an own export | `permission+reason` |
| `ops.ListBulk`, `GetBulk` | `staff` | Bulk actions with result by row | `permission` |
| `ops.PrepareBulk` | `staff` | Prepare a bulk action | `permission+reason` |
| `ops.ApproveBulk` | `staff` | Approve a bulk action | `four-eyes+reason` |
| `ops.GetSystemState` | `staff` | System pages | `permission` |
| `ops.RepeatJob`, `StopJob` | `staff` | Failed jobs and events | `permission+reason` |
| `ops.SignChecklist`, `WriteShiftNote`, `AcknowledgeShiftNote`, `PublishAnnouncement`, `DeclareStaffLink` | `staff` | Daily work | `permission` |
| `ops.GetDay` | `staff` | Checklists, hand-over notes, announcements and end of the shift for the own roles | `permission` |
| `ops.ListFilters`, `PutFilter`, `EndFilter` | `staff` | Saved filters of the person: name, page and filter codes, no personal value | `permission` |

`four-eyes` means a change with the signatures of its class (§17).

## 7. Events

| Event | When | Content |
|---|---|---|
| `ops.customerOpened` | A customer view was opened | View ID, party ID, role code, reason code, visible to the customer |
| `ops.itemDecided` | A queue item was decided or withdrawn | Item ID, kind, subject ID, decision code |
| `ops.itemOverdue` | A deadline passed | Item ID, kind, subject ID |
| `ops.adjustmentPosted` | The movement of an adjustment completed | Adjustment ID, movement ID, amount, reason code |
| `ops.accessRefused` | A protected or own record was asked for | Staff ID, party ID, error code |
| `ops.exportProduced` | An export file is ready | Export ID, staff ID, row count |

## 8. Errors

| Code | Reason | When | Customer sees |
|---|---|---|---|
| `WLT-2503` | `SEARCH_NOT_EXACT` | Value is not an accepted exact value | — (staff) |
| `WLT-2504` | `SEARCH_LIMIT` | Daily search limit reached | — (staff) |
| `WLT-2505` | `VIEW_REASON_INVALID` | No reason, or no matching open item | — (staff) |
| `WLT-2506` | `VIEW_EXPIRED` | View older than its lifetime | — (staff) |
| `WLT-2507` | `OWN_OR_RELATED_RECORD` | Own, relative or colleague record | — (staff) |
| `WLT-2508` | `PROTECTED_RECORD` | Protected person without the right | — (staff) |
| `WLT-2509` | `PROPOSAL_STALE` | Content or subject changed, or proposal lapsed | — (staff) |
| `WLT-2510` | `ITEM_CLAIMED` | Held by another person | — (staff) |
| `WLT-2511` | `OWN_DECISION` | Own subject, own earlier decision or self-approval | — (staff) |
| `WLT-2512` | `ADJUSTMENT_INVALID` | Pair, balance, evidence or case missing | — (staff) |
| `WLT-2513` | `ADJUSTMENT_FUNDS` | Available balance too low | — (staff) |
| `WLT-2514` | `USE_OTHER_CORRECTION` | Return, refund or reversal fits | — (staff) |
| `WLT-2516` | `NOTE_HAS_CUSTOMER_DATA` | Personal data in a shift note | — (staff) |
| `WLT-2517` | `TRAINING_NOT_HERE` | Training mode asked in `live` | — (staff) |
| `WLT-2518` | `EXPORT_NOT_AVAILABLE` | Expired or another person | — (staff) |
| `WLT-2519` | `CUSTOMER_NOT_PRESENT` | Assisted service without proof of presence | The request needs the person to be present with identification |
| `WLT-2520` | `AMOUNT_NOT_CONFIRMED` | The own entry of the amount is missing, or the tries are used up | — (staff) |

A missing session, right or signature is answered by the shared request layer with the errors of [staff](staff.md) §8. The numbers 2500 to 2502 and 2515 are not used.

## 9. Settings

| Key | Default | Bounds | Set by | Change |
|---|---|---|---|---|
| `ops.customerViewLifetime` | 15 min | 1–60 min | Institution | Four-eyes |
| `ops.customerViewVisibility` | `all` | `all`, `actions_only`, `none`; not below the law | Country, Institution | Four-eyes |
| `ops.searchMaxResults` | 20 | 1–20 | Institution | Four-eyes |
| `ops.searchDailyMax` | 200 per person | 20–2,000 | Institution | Four-eyes |
| `ops.claimIdleTimeout` | 30 min | 5 min–4 h | Institution | Live |
| `ops.deadlineAmber` | 25% of the time to the deadline | 10–60% | Institution, by queue | Live |
| `ops.escalateBefore` | 2 h | 15 min–5 d | Institution, by queue | Live |
| `ops.queueDeadlines` | §18 | within the law of the country | Country, Institution | Four-eyes |
| `ops.adjustmentLimit` | country value | 0 – the country maximum | Country, Institution, by currency | Four-eyes |
| `ops.adjustmentPairs` | §16 | subset of §16 plus country additions | Country, Institution | Four-eyes |
| `ops.amountTries` | 2 | 1–5 | Institution | Four-eyes |
| `ops.auditRetention` | country value | not below the law | Country, Institution | Dated |
| `ops.checklistDue` | 18:00 | any time of the business day | Institution, by role | Live |
| `ops.exportMaxRows` | 10,000 | 1–100,000 | Institution | Four-eyes |
| `ops.exportFileLifetime` | 24 h | 1 h–7 d | Institution | Four-eyes |
| `ops.bulkMaxRows` | 5,000 | 1–100,000 | Institution | Four-eyes |

## 10. Permissions

| Permission | Allows | Operations |
|---|---|---|
| `wallet.ops.search` | Search for customers | `ops.SearchCustomers` |
| `wallet.ops.view` | Open a customer view | `ops.OpenCustomer`, `CloseCustomer`, `GetCustomerSection`, `RevealValue`; a full value also needs `wallet.party.reveal` |
| `wallet.ops.view.protected` | Open protected records | The operations of `wallet.ops.view` for a protected record |
| `wallet.ops.action.prepare` | Prepare actions of §17 | `ops.PrepareAction`; the action itself needs the right of its module |
| `wallet.ops.action.approve` | Approve actions of others | `ops.ApproveAction`, `RejectAction`; the action itself needs the right of its module |
| `wallet.ops.queue.work` | Claim and decide items of the skills of the person | `ops.ListQueue`, `GetItem`, `ClaimItem`, `TakeNext`, `ReleaseItem`, `EscalateItem`, `CommentItem`, `LinkItems`, `DecideItem` |
| `wallet.ops.queue.approve` | Approve proposals | `ops.ListQueue`, `GetItem`, `ApproveDecision`, `ReturnItem` |
| `wallet.ops.queue.manage` | Hand over, reassign, set skills, read statistics | `ops.ListQueue`, `GetItem`, `GetQueueStats`, `HandOverItem` |
| `wallet.ops.adjust.prepare` | Prepare adjustments | `ops.ListAdjustments`, `GetAdjustment`, `PrepareAdjustment`, `WithdrawAdjustment` |
| `wallet.ops.adjust.approve` | First approval | `ops.ListAdjustments`, `GetAdjustment`, `EnterAmount`, `ApproveAdjustment`, `RejectAdjustment` |
| `wallet.ops.adjust.approve_high` | Second approval above the limit | As `wallet.ops.adjust.approve`, for the approval above the limit |
| `wallet.ops.audit.view` | Search the audit log | `ops.ListAudit`, `VerifyAudit` |
| `wallet.ops.audit.export` | Export audit entries | `ops.RequestExport`; only of audit entries |
| `wallet.ops.system.view` | System pages | `ops.GetSystemState` |
| `wallet.ops.system.repeat` | Repeat and stop jobs and events | `ops.RepeatJob`, `StopJob` |
| `wallet.ops.export` | Request exports | `ops.ListExports`, `GetExport`, `RequestExport`, `DownloadExport` |
| `wallet.ops.export.approve` | Approve exports and bulk actions | `ops.ListExports`, `GetExport`, `ApproveBulk`; signs `ops.RequestExport` |
| `wallet.ops.bulk` | Prepare bulk actions | `ops.ListBulk`, `GetBulk`, `PrepareBulk` |
| `wallet.ops.daily` | Checklists, shift notes, staff links | `ops.SignChecklist`, `WriteShiftNote`, `AcknowledgeShiftNote`, `DeclareStaffLink`, `GetDay`, `ListFilters`, `PutFilter`, `EndFilter` |
| `wallet.ops.announce` | Publish announcements | `ops.PublishAnnouncement` |
| `wallet.ops.assist` | Record the presence of a customer and serve the person in a branch | `ops.ConfirmPresence` |

## 11. App pages

| Plugin / page | Purpose | Guard | Special states |
|---|---|---|---|
| `security` / `staff_views` | List of times when staff opened the record | signed in | Empty: "No views recorded" |

The page shows, from the newest, date and time, the role in plain words, the reason and a button to ask a question, which opens a conversation of `support` (`TransactionListItem`, `InfiniteList`). It is not offered on USSD. Where `ops.customerViewVisibility` is `none`, the page is not shown.

## 12. Portal pages

- Customer search and customer view: [operations portal](../ui/operations-portal.md).
- Queues, item detail, statistics: [operations portal](../ui/operations-portal.md).
- Adjustments with preview and approval: [operations portal](../ui/operations-portal.md).
- Audit search and verification: [operations portal](../ui/operations-portal.md).
- System pages, failed jobs: [operations portal](../ui/operations-portal.md).
- Checklists, shift notes, announcements, exports, bulk actions, branch service: [operations portal](../ui/operations-portal.md).

## 13. Acceptance examples

| ID | Given | When | Then |
|---|---|---|---|
| `OPS-011/a` | Card ending `4821` and name part `Alm` match 31 cards | A search is made | 20 masked entries and no total |
| `OPS-001/a` | The program of this module is taken over at 03:00, when no person of finance is signed in | It calls `movement.Reverse` and `party.Get` | Both are refused: there is no pass and no signed change; the watch gets the signals of two modules |
| `OPS-013/a` | A view asked with reason `case` and the ID of a case of another party | It is opened | `WLT-2505`; the refusal is audited |
| `OPS-015/a` | A view opened at 10:00 with a lifetime of 15 min | A section is read at 10:16 | `WLT-2506` and the screen is cleared |
| `OPS-017/a` | A support agent with a declared relative `pty_A` | The agent searches and opens `pty_A` | `WLT-2507`, `ops.accessRefused`, and the compliance officer is alerted |
| `OPS-032/a` | A temporary limit is prepared and signed once; the level of the customer changes before the second signature | The second person signs | `WLT-2509`; the change has ended and must be prepared again |
| `OPS-035/a` | A block call succeeds but the answer is lost | The call is repeated with the same key | One block exists and success is shown once |
| `OPS-042/a` | An item in `new` | Two persons claim it in the same millisecond | One has `claimed`; the other receives `WLT-2510` |
| `OPS-043/a` | A claimed item with no activity | 30 min pass | The item is `new` with the draft kept |
| `OPS-046/a` | A person decided a risk case that is now a complaint | Take next is pressed | The complaint is not given; claiming it gives `WLT-2511` |
| `OPS-063/a` | `ops.adjustmentLimit` 50,000; adjustment of 80,000 | Two persons have signed | State `second_approved`; nothing is posted until a third person signs |
| `OPS-064/a` | A wallet with 300 available | A debit of 500 is prepared | `WLT-2513`; no adjustment exists |
| `OPS-065/a` | A merchant payment within the refund time | An adjustment is prepared for it | `WLT-2514` naming the refund |
| `OPS-067/a` | An adjustment in `prepared` | Two approvers sign at the same moment | One movement exists; the second receives state `approved` or `posted` |
| `OPS-069/a` | An adjustment of ETB 12,000.00; the letter of the customer says ETB 1,200.00 | The second person reads the letter and enters 1,200.00 twice | "Not equal" both times, `WLT-2520` for this person's signature, and the amount was in no answer before |
| `OPS-072/a` | An intruder with the rights of the database removes one audit entry and computes the chain again | Verification runs | The root of the minute differs from the witnessed one; the minute is named and the entry is found in the archive |
| `OPS-094/a` | A `live` environment | Training mode is asked | `WLT-2517` |
| `OPS-102/a` | An export file with a lifetime of 24 h | A download is asked after 25 h | `WLT-2518` and the attempt is audited |
| `OPS-104/a` | A bulk block of 1,000 rows stops after 600 | The job resumes | 400 rows are applied; the report shows 1,000 once each |
| `OPS-105/a` | A customer at a counter without phone and without document | Staff start a change of telephone number | `WLT-2519` |

## 14. Delivered roles

A short form is used: `party`: view, reveal means the rights `wallet.party.view` and `wallet.party.reveal`. Which operations a right opens stands in the permission table of its module. Every role except `access_admin` also holds `wallet.ops.daily`, and every role with `ops`: search also `wallet.party.search`. How a role is given stands in [staff](staff.md) §4.3.

| Role | Rights |
|---|---|
| `support_agent` | `ops`: search, view, action.prepare, queue.work, assist · `party`: view · `account`: view, documents · `movement`: view · `wallet`: view · `message`: view, resend · `consent`: view, withdraw · `trust`: view, stop, report · `identity`: view, end_session, block, unblock, recover, confirm_person · `onboarding`: view, assist · `support`: view, reply, complaints, disputes · `transfer`: view, manage · `payment`: view, support · `pricing`: view · `card`: view, block · `savings`: view |
| `support_lead` | `ops`: search, view, action.prepare, action.approve, queue.work, queue.approve, queue.manage, assist, export · `party`: view, reveal, edit · `account`: view, documents · `movement`: view, cancel · `wallet`: view, release, close · `message`: view, resend, document · `consent`: view, withdraw · `trust`: view, stop, lift, report · `identity`: view, end_session, block, unblock, recover, confirm_person · `onboarding`: view, assist, close · `support`: view, reply, complaints, disputes, approve, lead, notices · `transfer`: view, evidence, manage · `payment`: view, support · `pricing`: view, exception · `card`: view, block · `savings`: view · `business`: view, reset · `insight`: view, recalculate · `migration`: view, match, switch, stop, launch |
| `kyc_reviewer` | `ops`: search, view, queue.work, queue.approve · `party`: view, reveal, edit, history, merge, status, claim · `identity`: view, review · `onboarding`: view, view_documents, assist, decide, approve · `risk`: view · `business`: view |
| `fraud_analyst` | `ops`: search, view, action.prepare, action.approve, queue.work, queue.approve · `risk`: view, decide, lists, rules · `config`: view, activate · `savings`: view, freeze · `party`: view · `account`: view · `movement`: view · `wallet`: view, restrict, release · `trust`: view, stop, lift, report, notice · `identity`: view, end_session, block, unblock · `card`: view, block · `transfer`: view, evidence · `payment`: view · `agent`: view · `merchant`: view · `business`: view, suspend · `pricing`: view, exception · `support`: view |
| `aml_officer` | `ops`: search, view, view.protected, queue.work, queue.approve, export · `risk`: view, decide, screening, aml, rating, lists · `party`: view, reveal, history, status · `account`: view · `movement`: view · `wallet`: view, restrict, release · `transfer`: view, evidence · `agent`: view · `merchant`: view · `business`: view · `report`: view, confidential, suspicious |
| `finance_operator` | `ops`: adjust.prepare, queue.work, export, bulk, system.view · `ledger`: view, export · `movement`: view, resolve, reverse · `wallet`: view, close, estate, safeguard · `settlement`: view, import, prepare · `guard`: view, destination · `pricing`: view, rates · `report`: view, confidential, finance, regulatory.prepare, regulatory.send · `agent`: view · `merchant`: view · `savings`: view, estate · `connector`: view · `migration`: view, run, approve, waves, finance, leave |
| `finance_controller` | `ops`: adjust.approve, adjust.approve_high, queue.approve, audit.view, system.view · `ledger`: view, prove, export · `movement`: view, resolve, reverse · `wallet`: view, estate, safeguard · `settlement`: view, approve · `guard`: view, destination · `pricing`: view, approve · `report`: view, confidential, secret, finance, figures · `agent`: view, suspend, terminate, disputes · `merchant`: view · `lending`: view, writeoff · `savings`: view, estate · `connector`: view, approve · `config`: view · `migration`: view, approve, waves, finance, leave, launch |
| `agent_manager` | `ops`: search, view, action.prepare, queue.work, queue.approve · `agent`: view, review, approve, suspend, terminate, visit, disputes, configure · `identity`: view, confirmers · `party`: view · `movement`: view · `pricing`: view · `config`: view |
| `merchant_manager` | `ops`: search, view, action.prepare, queue.work, queue.approve · `merchant`: view, review, approve, restrict, configure · `market`: view, partner, review, stop, offer · `business`: view, suspend · `party`: view · `movement`: view · `pricing`: view · `settlement`: view · `payment`: view, biller · `config`: view |
| `loan_officer` | `ops`: search, view, action.prepare, queue.work, queue.approve · `lending`: view, decide, arrears, hardship, writeoff · `party`: view · `account`: view · `movement`: view · `pricing`: view |
| `card_operator` | `ops`: search, view, action.prepare, queue.work, queue.approve · `card`: view, block, unblock, manage · `support`: view, disputes · `party`: view · `movement`: view |
| `product_manager` | `ops`: system.view · `config`: view, edit, activate, emergency, maintenance · `pricing`: view, edit · `savings`: view, terms · `onboarding`: view, journeys · `reach`: view, edit, islamic · `insight`: view · `support`: view, content · `message`: view, template · `report`: view, figures · `migration`: view, waves, stop, launch |
| `translator` | `reach`: view · `config`: view · `support`: content · `message`: template |
| `marketing` | `ops`: export · `message`: view, template, campaign · `market`: view, offer · `config`: view · `reach`: view · `insight`: view |
| `compliance_officer` | `ops`: search, view, view.protected, audit.view, audit.export, action.approve, export.approve, queue.approve · `staff`: view, emergency_approve · `consent`: view, request, hold, incident · `message`: view, approve · `config`: view, approve · `pricing`: view, approve · `risk`: view, insider, approve_rules · `report`: view, confidential, secret, personal, regulatory.approve · `onboarding`: view, close · `party`: view, status, export · `identity`: view, confirmers · `merchant`: view, restrict · `market`: view, partner, review · `migration`: view, launch |
| `auditor` | `ops`: search, view, view.protected, audit.view, audit.export, system.view · every module: view · `report`: view, confidential, secret |
| `institution_admin` | `ops`: announce, system.view · `config`: view, institution · `message`: view · `migration`: view, launch, leave · `report`: view, figures |
| `engineer` | `ops`: system.view, system.repeat · `config`: view, emergency · `connector`: view, operate, credential, test, message · `identity`: monitor · `account`: reindex · `staff`: emergency_request, display · `migration`: view, run, stop, launch |
| `unit_head` | `ops`: queue.manage · `staff`: review, display · `risk`: lead |
| `access_admin` | `staff`: view, administer, rights, clients |

`unit_head` is added to another role and counts for the own unit only. `access_admin` holds no other right (`STF-026`).

Three roles are outside the cell and never joined with one of the above (`STF-014`):

| Role | Group | Rights |
|---|---|---|
| `guard_admin` | `guard` | `guard`: view, policy · `connector`: approve; registration of exits and credentials in the gates |
| `safety_officer` | `safety` | `watch`: view, stop, lift, decide, second_look, report, drill · `guard`: view |
| `release_engineer` | `release` | Release line: approval of builds and deployments |

## 15. Rights that never meet in one person

| First right | Second right |
|---|---|
| `wallet.ops.adjust.prepare` | `wallet.ops.adjust.approve`, `wallet.ops.adjust.approve_high` |
| `wallet.settlement.prepare` | `wallet.settlement.approve` |
| `wallet.config.edit` and every right with "Drafts of" | `wallet.config.approve`, `wallet.pricing.approve`, `wallet.risk.approve_rules` |
| `wallet.ops.export`, `wallet.ops.bulk` | `wallet.ops.export.approve` |
| `wallet.report.regulatory.prepare` | `wallet.report.regulatory.approve` |
| `wallet.message.campaign` | `wallet.message.approve` |
| `wallet.connector.operate`, `wallet.connector.credential` | `wallet.connector.approve` |
| `wallet.staff.emergency_request` | `wallet.staff.emergency_approve` |
| `wallet.staff.administer`, `wallet.staff.rights` | Every right that moves money, reads customer data or lifts a stop |
| Every right of a role of the cell | Every right of the groups `guard`, `safety` and `release` |

Where one role holds the right to prepare and to sign, as with merges, identity decisions, agents and merchants, two persons are still needed: who prepared never signs (`STF-031`). Two signatures of one change never come from one person, also not the first and second approval of an adjustment.

## 16. Permitted pairs of an adjustment

A pair allows a debit on one code and a credit on the other. "both" allows both directions.

| Debit | Credit | Use |
|---|---|---|
| `5400` | `2000`, `2100`, `2200`, `2300` | Compensation |
| `2000`, `2100`, `2200`, `2300` | `5400` | Recovery of a wrong compensation |
| `1900`, `2900` | `2000`, `2100`, `2200` (both) | Clear a difference under investigation |
| `1200` | `2000` (both) | Correct money in transit |
| `1000` | `1200` (both) | Correct the settlement of money in transit |
| `2000`, `2100`, `2200` | `1320` | Recover money owed |
| `5400` | `1320` | Write off money owed |
| `2600` | `2000` (both) | Correct unclaimed money |
| `1000` | `3000` (both) | Money of the institution put in or taken out |

A repair of a proof difference (LED-063) carries the reason `proof_repair`, a proof reference as evidence, and any pair, with the second and third approval in every case.

## 17. Sensitive actions

This table is the reference for principle P-11. The classes are defined in [staff](staff.md) §4.4: `S0` a reason, `S1` the signature of one person, `S2` two persons, `S3` two persons of whom the second signs in the safety console, `S4` as `S3` with a waiting time in sight of all who may sign. Where two classes stand, the higher one counts above the step named there (`staff.moneyStep`, `staff.personsStep`), above the threshold of the owner module, or where the change loosens a protection. A reason is recorded for every action. "Message" is the message to the customer.

| Action | Operation | Prepares | Approves | Class | Message |
|---|---|---|---|---|---|
| Block access | `identity.BlockAccess` | support_agent | — | `S0` | Access blocked, how to restore |
| Set an emergency stop for a customer | `trust.SetEmergencyStop` | support_agent | — | `S0` | Stop set, how to end it |
| Unblock access | `identity.UnblockAccess` | support_agent | support_lead | `S2` | Access restored |
| Start recovery | `identity.StartRecovery` | support_agent | — | `S1` | Recovery started, warning |
| Decide a recovery | `identity.DecideRecovery` | kyc_reviewer | second reviewer | `S2` | Result |
| Confirm a person in a branch | `identity.ConfirmPerson` | support_agent | second person of the branch | `S2` | Access restored |
| Name or end a confirmer among agents | `identity.SetConfirmer` | agent_manager | compliance_officer | `S3` | none |
| End sessions | `identity.EndSession` | support_agent | — | `S0` | Signed out |
| Remove device | `identity.RemoveDevice` | support_agent | — | `S0` | Device removed |
| Send a message again | `message.SendAgain` | support_agent | — | `S1` | The message itself |
| Reveal a full value | `party.Get` | holder of `wallet.party.reveal` | — | `S0` | none |
| Correct verified data | `party.Update` | kyc_reviewer | second reviewer | `S2` | Data corrected |
| Change telephone number | `party.ChangePhone` | support_lead | kyc_reviewer | `S2` | Sent to old and new number |
| Decide a number claim | `party.DecideNumberClaim` | kyc_reviewer | second reviewer | `S2` | Result |
| Restrict a party | `party.SetStatus` | aml_officer | — | `S0` | Restricted, or none where the law forbids |
| Release a party | `party.SetStatus` | aml_officer | compliance_officer | `S2` | Released |
| Record a death | `party.SetStatus` | kyc_reviewer | second reviewer | `S2` | To the nominee |
| Merge parties | `party.Merge` | kyc_reviewer | second reviewer | `S3` | Record updated |
| Decide an identity application | `onboarding.DecideApplication` | kyc_reviewer | second reviewer where the pack asks | `S1`, `S2` | Result |
| Link a bank customer | `onboarding.LinkCustomer` | support_agent | support_lead | `S2` | Accounts linked |
| Close a customer | `onboarding.RequestClosure` | support_lead | compliance_officer | `S2` | Closing date and way to object |
| Decide a privacy request | `consent.DecidePrivacyRequest` | compliance_officer | second officer for erasure | `S1`, `S2` | Result |
| Withdraw a consent for a person | `consent.Withdraw` | support_agent | — | `S1` | Consent ended |
| Place a legal hold | `consent.PlaceHold` | compliance_officer | — | `S1` | none |
| Lift a legal hold | `consent.LiftHold` | compliance_officer | second officer | `S2` | none |
| Block a wallet | `wallet.SetRestriction` | fraud_analyst | — | `S0` | Wallet blocked and contact |
| Unblock a wallet | `wallet.LiftRestriction` | fraud_analyst | support_lead or aml_officer | `S2` | Wallet restored |
| Close a wallet | `wallet.Close` | support_lead | finance_operator | `S2` | Closed, where the money went |
| Pay unclaimed money, an estate or a hand-over to an authority | `wallet.DecideClaim`, `wallet.ReleaseEstate`, `wallet.ReleaseHandOver` | finance_operator | finance_controller | `S2`, `S3` | To the owner or heir |
| Start a ledger proof | `ledger.RunProof` | finance_controller | — | `S0` | none |
| Temporary limit for one customer | `pricing.GrantTemporaryLimit` | support_lead | second lead or fraud_analyst | `S2` | New limit and end date |
| Change fees, limits or risk rules; release configuration | `config.Submit`, `config.Activate` | product_manager, fraud_analyst | compliance_officer or holder of `wallet.pricing.approve` | `S2`, `S4` if it loosens | Notice where the law asks |
| Switch a feature off | `config.SetFeature` | product_manager | — | `S0` | none |
| Switch a feature on | `config.SetFeature` | product_manager | second person | `S2` | none |
| Pause a connector | `connector.Pause` | engineer | — | `S0` | none |
| Resume a connector | `connector.Resume` | engineer | finance_controller | `S3` | none |
| Rotate a connector credential | `connector.RotateCredential` | engineer | guard_admin | `S3` | none |
| New connector version or exit | registration at the guard ([guard](guard.md) §4.7) | engineer | guard_admin | `S4` | none |
| Payout destination of the institution | `guard.RegisterDestination` | finance_operator | finance_controller | `S3` | none |
| End a payout destination | `guard.EndDestination` | finance_operator or finance_controller | — | `S1` | To the owner |
| Cancel a movement | `movement.Cancel` | support_lead | — | `S1` | Cancelled |
| Resolve an unknown outcome | `movement.Resolve` | finance_operator | finance_controller | `S2`, `S3` | Result |
| Reverse a movement | `movement.Reverse` | finance_operator | finance_controller | `S2`, `S3` | Reversed, with reason |
| Adjustment | `ops.PrepareAdjustment`, `ops.ApproveAdjustment` | finance_operator | finance_controller, third person above `ops.adjustmentLimit` | `S2`, `S3` | Money credited or debited |
| Approve a settlement batch | `settlement.ApproveBatch` | finance_operator | finance_controller | `S2`, `S3` | none |
| Pay out at once | `settlement.PayOutNow` | finance_operator | finance_controller | `S2`, `S3` | To the merchant or agent |
| Resolve a reconciliation exception | `settlement.ResolveException` | finance_operator | finance_controller | `S2`, `S3` | none |
| Pay a counterparty of the settlement | `settlement.PayCounterparty` | finance_operator | finance_controller | `S3` | none |
| Enter a bank statement by hand | `settlement.ImportStatement` | finance_operator | finance_controller | `S3` | none |
| Enter an exchange rate by hand | `pricing.EnterRate`, `pricing.ConfirmRate` | finance_operator | holder of `wallet.pricing.approve` | `S2`; `S4` outside the permitted deviation | none |
| Release a held payment | `risk.DecideCase` | fraud_analyst | aml_officer above the threshold of `risk` | `S1`, `S2`, `S3` | Sent |
| Reject a held payment | `risk.DecideCase` | fraud_analyst | — | `S1` | Not sent |
| Decide a screening hit | `risk.DecideCase` | aml_officer | second officer | `S2` | none |
| Keep a received amount longer | `risk.KeepAmount` | fraud_analyst | aml_officer | `S2` | To the receiver, or none where the law forbids |
| Return a kept amount to the payer | `risk.ReleaseAmount` | fraud_analyst | aml_officer | `S2`, `S3` | To both sides |
| Decide a dispute | `support.DecideDispute` | card_operator or support_agent | support_lead above `support.fourEyesAmount` and for `not_me` | `S1`, `S2` | Result |
| Answer a complaint | `support.AnswerComplaint` | support_agent | — ; money goes only by an adjustment | `S1` | Answer |
| Block a card | `card.Block` | card_operator | — | `S0` | Card state |
| Unblock a card | `card.Unblock` | card_operator | second person | `S2` | Card state |
| Replace or cancel a card | `card.Replace`, `card.Cancel` | card_operator | — | `S1` | New card or cancelled |
| Decide a loan application | `lending.DecideApplication` | loan_officer | second officer above the product limit | `S1`, `S2` | Offer or refusal |
| Grant hardship terms | `lending.DecideHardship` | loan_officer | loan lead | `S2` | New schedule |
| Write off a loan | `lending.WriteOff` | loan_officer | finance_controller | `S2`, `S3` | Letter |
| Pay the share of a deceased member | `savings.ReleaseDeceasedShare` | finance_operator | finance_controller | `S2`, `S3` | To the heir |
| Decide an agent application | `agent.DecideApplication` | agent_manager | second person | `S2` | Result |
| Decide a disputed hand-over of cash | `agent.DecideHandOver` | agent_manager | finance_controller | `S2` | To customer and agent |
| Suspend an agent or outlet | `agent.SetAgentStatus`, `agent.SetOutletStatus` | agent_manager | — | `S0` | To the agent |
| Lift a suspension of an agent or outlet, end a contract | `agent.SetAgentStatus`, `agent.Terminate` | agent_manager | finance_controller | `S2` | To the agent |
| Decide a merchant application | `merchant.DecideApplication` | merchant_manager | second person | `S2` | Result |
| Restrict or suspend a merchant | `merchant.SetStatus` | merchant_manager | — | `S0` | To the merchant |
| Lift a restriction of a merchant | `merchant.SetStatus` | merchant_manager | compliance_officer | `S2` | To the merchant |
| Restore a company administrator | `business.ResetAdministrator` | support_lead | second lead | `S2` | To all administrators |
| Approve, restore or end a partner; approve a mini app version | `market.DecidePartner`, `market.ReviewVersion` | merchant_manager | compliance_officer | `S2` | To the partner |
| Stop a mini app | `market.StopMiniApp` | merchant_manager | — | `S0` | To the partner |
| Lift an emergency stop for a customer | `trust.LiftEmergencyStop` | support_lead | fraud_analyst | `S2` | Stop lifted |
| Report to an authority | `report.PrepareSubmission`, `report.ApproveSubmission` | finance_operator | compliance_officer | `S2` | none |
| Approve a migration run or wave; change the mode of the wallets | `migration.ApproveRun`, `migration.AdvanceWave`, `migration.ChangeMode` | finance_operator | finance_controller | `S3` | Notice of the plan |
| Sign opening balances; go back; delete the data of an institution | `migration.SignOpeningBalances`, `migration.RollbackRun`, `migration.ConfirmDeletion` | finance_operator | finance_controller | `S3` | none |
| Hand over all data when an institution leaves | `migration.StartFullExport` | finance_operator | finance_controller | `S3` | none |
| Open, pause or end an institution | `config.SetInstitutionStatus` | institution_admin | compliance_officer | `S3` | Notice where the law asks |
| Export customer data | `ops.RequestExport` | support_lead | compliance_officer | `S2`, `S3` | none |
| Object to an open change, or withdraw the own one | `staff.ObjectChange`, `staff.WithdrawChange` | everybody who may prepare or approve it | — | `S0` | none |

An action of staff that is not in this table and changes state has the class that the mapping of [conventions](../conventions.md) §4.2 gives.

## 18. Queue kinds

Deadlines are the defaults of `ops.queueDeadlines`; a country pack may set them shorter. "Four eyes" means a proposal and the signature of a second person.

| Kind | Owner | Deadline | Decision options | Four eyes |
|---|---|---|---|---|
| `identity_review` | `onboarding` | 1 bd | approve, refuse, ask again | where the pack asks |
| `recovery_review` | `identity` | 4 h | allow, refuse | always |
| `held_movements` | `risk` | `risk.reviewDeadline` | release, reject, ask | above the threshold of `risk` |
| `wallet_review` | `wallets` | 1 bd | keep restricted, lift, close | always |
| `aml_alerts` | `risk` | 5 bd | close, open case, report | to close with money moved |
| `screening_hits` | `risk` | 1 bd | true match, false match | always |
| `unknown_movements` | `movement` | 1 bd | completed, failed, keep waiting | always |
| `reconciliation` | `settlement` | `settlement.exceptionDeadline` | match, correct, write off | for correction and write-off |
| `complaints` | `support` | `support.complaintDeadline` | answer, reject, compensate | to compensate |
| `disputes` | `support` | network deadline | accept, reject, ask | always |
| `loan_review` | `lending` | 2 bd | offer, refuse, ask | above the product limit |
| `hardship` | `lending` | 5 bd | grant, refuse, ask | always |
| `agent_review` | `agents` | 5 bd | approve, refuse, ask | always |
| `merchant_review` | `merchants` | 3 bd | approve, refuse, ask | always |
| `partner_review` | `marketplace` | 10 bd | approve, refuse, ask | always |
| `privacy_requests` | `consent` | the legal period | run, refuse, ask | for erasure |
| `fraud_reports` | `risk`, for a report of `trust` | `trust.reportDeadline` | confirm, not confirmed, false report, ask | to dismiss, to give money back, to prolong a kept amount |
| `migration_exceptions` | `migration` | 3 bd | link, keep separate, reject | to link |

## 19. Decisions taken here

| Decision | Reason | How to change it |
|---|---|---|
| `operations` asks two operations as itself: `risk.Decide` and `config.WatchSnapshots`; everything else stands below the pass of a person | [configuration](configuration.md) §6 opens the releases to every part, and `CFG-011` asks every part to follow them; both only read | The list `OPERATIONS_AS_ITSELF` of the request layer |
| While the settings are not known to be those in force, `ops.OpenCustomer` and the actions of class `S0` go on and every other change is refused; after a stop of the program itself it waits for a release | `OPS-036` with `CFG-012` and `CFG-112` | Decision record |
| A business day of `ops.queueDeadlines` counts as a calendar day, and an item whose deadline another module sets is due at once if it comes without one | Earlier is the safe side; nobody waits because a time is unknown | §18 |
| Queue items arrive through the shared interface `StaffQueue` | Modules lower in the order may not call this module | Change the module map |
| The audit log here is a copy for the search; the evidence lies in the archive of the watch | Whoever takes over the cell could change what the cell stores | Decision record |
| Stopping and blocking need one person, releasing needs two | A wrong stop costs an apology, a wrong release costs money | [staff](staff.md) §4.4 |
| "Colleague" means a staff member of the same unit | Staff of the same branch know each other; another unit serves them without an exception | Decision record |
| Views with reason `audit` are hidden from the customer | Showing them would reveal investigations | Country pack |
| The claim timeout is 30 min and the view lifetime 15 min | Short enough to free work and screens, long enough for a call | `ops.claimIdleTimeout`, `ops.customerViewLifetime` |
| A third person is needed above a money limit | Two persons who act together cannot move large sums | `ops.adjustmentLimit` |
| The staff register of own and relative records is declared by staff and confirmed | No source of family relations of staff exists in the wallet system | Connector to the staff system, by decision record |
| `ops.SearchCustomers` and `ops.OpenCustomer` act in their own transactions | A refusal must not take back the count or the record of the attempt | `operations.proto` |
| The day of `ops.searchDailyMax` is the UTC day of the database | The database counts; no caller chooses the time | Business date from `configuration` |
| A search with one closed record among its matches is refused as a whole, and counted | `OPS-017`, `OPS-018` say the module refuses | Decision record |
| A staff member whose unit is not known is shown no record | Colleagues could not be told apart | Keep the unit known in `staff` |
| A repeated `ops.SearchCustomers` searches and counts again; no answer is kept | A kept answer would store personal data | Decision record |
| Only the owner of a queue (§18) puts or withdraws its items; one item for each item ID | Another part may be hostile | §18 |
| `ops.ClaimItem` and `ops.TakeNext` act in their own transactions | The record checks ask other parts and run outside a transaction | `operations.proto` |
| Idle claims end when somebody next claims; a claim is never moved from one person to another, also in the database | No claim is lost to a second person while it may be in use | A timer job; hand-over needs its own database function |
| `ops.TakeNext` looks at the 200 first open items | A request has a bound | Filter closed parties in the database |
| A repeated key with other content is `WLT-0007`; only a keyed mark of a request is kept | A request can hold personal data | `Peers::content_mark` |
| Audit entries about a customer are listed only with that party named and an open view of it | `OPS-077`, taken strictly | Decision record |
| `ops.VerifyAudit` calls nothing intact that no witnessed root covers; it answers unavailable | Unknown stays unknown | Decision record |
| Where §17 names two classes the higher one applies | The thresholds are the owner's | Ask the owner for the class |
| An action of class `S1` is carried out when its preparer repeats it after signing | No operation lets one person approve | An own operation in the declarations |
| The state of a subject is a hash over the members of its record that name a state, a version or a level, and over its stops | Times and balances move although nobody has decided anything; the owner compares the version in the request besides | `RECORDS` in the program |
| A subject whose module has no operation that reads it counts as unchanged | The version that the signed request names is compared by the owner | An operation that reads it |
| The record whose owner is a person may be acted on only from the page of this person | `OPS-031`; a request about another record would be signed on the wrong page | — |
| Roles, units and queues come from the own copy of the signed lists, never from a question to `staff` | `STF-020`; a taken-over `staff` could name a role. The copy counts for `staff.listAge` | — |
| A content says `loosens` always | What it does to the protections only its module knows | An effect in the interface |
| An action that only stops asks nothing of risk again | `OPS-036`; the record was checked when the view or claim began | Decision record |
| Only the holder hands an item over; to nobody else's protected record | `OPS-044`; the other person's right for protected records is not known | Ask `staff` |
| A decision that needs four eyes names a change that is already open | The answer has no field for a new change | `operations.proto` |
| Roles, queues, units and settings are answered by the module's own copies | They are asked inside transactions and must work when `staff` is down | Decision record |
| Full values are also limited per person and hour by this module | The view must not be a way around `PTY-043` | `Peers::reveal_hourly_max` |
| A repeated search, section or reveal is audited again; the interface checks count such an entry once per actor, action, subjects and result | No answer with data is kept | Change the count in the module's checks |
| A call without an answer waits in memory with the person's pass (at most 1000), is asked again, and is told after 60 s; a restart drops it | No job calls an owner without a person (`OPS-001`, `OPS-035`) | Give the module a kept, revocable pass |
| The limit of an adjustment counts the last 24 hours of the same preparer, case or customer (accounts where no customer); an unknown limit asks the third signature, an unknown money step class `S3` | Splitting must not lower the approvals | The window in the migration |
| The refusal of a kind that does not fit does not name the operation that fits | The error carries no value | Add a value to the error |
| Entries of other modules arrive by a module call, not by an operation; the action begins with the module's name | No operation stands in the document | Declare the operation |
| An unsigned checklist is told once; a note is acknowledged once, by a member of the team who did not write it | Stricter reading | The daily work |
| Announcements are shown for their time; acknowledging a required one and holding back the next claim are not built (`OPS-092`) | No operation for it stands in the document | Declare the operation |
| The probe runs once per minute in `live` through a port without wallet and amount (`QLT-044`) | The module must not choose either | The `Daily` port |
| An export is one CSV part of at most 1 MiB, ready at once with the signatures of the request; cells that would begin a formula get a quote mark; audit exports leave out restricted entries | Stricter reading; no new library | The export |
| The package for the maker is an export of the kind `help`, signed by two in class `S2` or higher; it takes no filter. A word with four digits in a row and an ID that is not of an event or a cause stand as `withheld`; a part that does not answer stands as `not_known` | `OPS-112`; an ID of a movement or wallet leads to a person | The export |
| Refused downloads are written to the audit log by the next round of own work and are lost by a restart before it | The refusing transaction rolls back | Let a write operation keep its refusal |
| A bulk action is offered only for actions that have an approver; its change signs the hash of the file and the number of rows; whoever resumes it is checked against every line again | Stricter reading | The bulk action |
| `risk` is asked as `staff_action` before every action above class `S0`, every queue decision and every approval; only `allow` lets it run | `RSK-100`; a further confirmation cannot be asked for here, so `challenge` counts as refused; class `S0` only stops and stays free of risk (`OPS-036`) | A port that asks for the confirmation |
| A filter code, name or page with four digits not parted by a letter, or with @, is refused; the database says the same | `OPS-111`: the stricter reading of a personal value | A closed list of codes per page |
| The delivered roles are `staff/roles.json`, each signed by two with `staff.PutRole`; `release_engineer` has no right of the wallet system and is not in it. A step that offers them at the first start is unbuilt | A role is content until it is signed | `OPS-002` |
