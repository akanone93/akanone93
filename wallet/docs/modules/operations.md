# Operations (`OPS`)

All work of bank staff on customers, payments and the running system goes through one place. It finds a customer, shows the record for a stated reason, holds the work queues, moves money only by a controlled adjustment, keeps the audit log of the wallet system, shows the state of the system and makes every export traceable.

| | |
|---|---|
| Module | `operations` · prefix `OPS` · risk High |
| Depends on | Every module; `StaffIdentity` of [platform integration](../platform-integration.md) §8 |
| Used by | `reporting`, `migration`, the operations portal |
| Package and schema | `wallet/backend/internal/ops`, schema `ops` in `core` |
| Errors | `WLT-2500` to `WLT-2549` |

It is served by the role `portal`.

## 1. Scope

**In:** staff roles and their conflicts, customer search, the customer view, actions on customers, work queues, adjustments, the audit log, system pages, emergency access, daily checklists and shift notes, announcements to staff, help beside pages, training mode, exports and bulk actions of staff, assisted services in a branch, productivity of the portal.
**Out:** staff accounts, sign-in, second factor and the approval engine for configuration (platform); the decisions themselves and their effects (the owner module of each queue); reports and their schedules (`reporting`); movement of data from an old system (`migration`).

## 2. Data

No field of this module holds a name, telephone number, identity number, address or free text of a person. Free text written by staff (reasons, comments, hand-over notes) is stored as a note in `parties` and referred to by `nte_` ID.

### 2.1 Staff link

| Field | Type | Notes |
|---|---|---|
| `user_id` | staff user ID | From the platform |
| `party_id` | `pty_` | Party record of the person or of a relative |
| `kind` | `own`, `relative` | Declared by the staff member, confirmed by a second person |
| `unit` | code | Branch or team of the user |
| `from`, `until` | instant | Period of validity |

### 2.2 Customer view

| Field | Type | Notes |
|---|---|---|
| `id`, `user_id`, `party_id` | | |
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
| `prepared_by`, `approved_by`, `approved_high_by` | user ID | |
| `preview_hash` | bytes | Hash of the lines shown to the approver |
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
| `previous_hash`, `hash` | bytes | Chain |

### 2.6 Other records

| Record | Content |
|---|---|
| `block` | Block number, first and last `seq`, hash, signature, place of the second copy |
| `export` | ID, user ID, kind, filter codes, record count, reason, state, file reference, SHA-256, expiry, downloads |
| `bulk_job` | Action, file reference, hash, row count, per-row results, preparer, approver, state |
| `emergency_access` | Engineer, scope, reason, two approvers, start, end, commands recorded, reviewer |
| `checklist_day` | Role, business date, points with result, signer, time |
| `shift_note` | Team, shift, `nte_`, author, acknowledged by |
| `announcement` | Audience roles, texts, start, end, must acknowledge |
| `saved_filter` | Owner user ID, page, filter codes; no personal values |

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
| `claimed` | `proposed` | A decision that needs four eyes is prepared |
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
| `prepared` | `second_approved` | First approval of an amount above `ops.adjustmentLimit` |
| `prepared`, `second_approved` | `approved` | The last needed approval |
| `prepared`, `second_approved` | `rejected` | An approver refuses |
| `prepared`, `second_approved` | `expired` | `ops.adjustmentApprovalLifetime` has passed |
| `prepared` | `withdrawn` | By the preparer |
| `approved` | `posted` | The movement of the type `adjustment` completed |
| `approved` | `failed` | The movement was refused or failed |

`posted`, `failed`, `rejected`, `expired` and `withdrawn` are final.

### 3.4 Export and emergency access

| Entity | From | To | When |
|---|---|---|---|
| Export | — | `requested` | A person asks |
| Export | `requested` | `approved`, `rejected` | A second person decides, where needed |
| Export | `approved` or `requested` | `ready` | The file is written |
| Export | `ready` | `expired` | `ops.exportFileLifetime` has passed; the file is deleted |
| Emergency access | — | `requested` | An engineer asks |
| Emergency access | `requested` | `active` | Two persons approve |
| Emergency access | `active` | `ended` | Time is up or it is ended |
| Emergency access | `ended` | `reviewed` | A person reviews it |

## 4. How it works

The portal is one client of this module. For each request the module asks `StaffIdentity` for the session and rights of the person, checks the role, writes the audit entry and calls the owner module. Owner modules do not call this module: the shared packages declare the interface `StaffQueue` with `Put` and `Withdraw`, which `operations` implements. A call is written to the caller's outbox in the caller's transaction and delivered at least once. A decision in a queue is carried out by calling the decision operation of the owner module, with the staff member and, where needed, the second person as principals.

The audit log works the same way. The shared audit package writes each entry into the outbox of the acting module in the transaction of the action. This module stores the entries, chains them and seals them in blocks.

## 5. Requirements

### 5.1 Identity, roles and access

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `OPS-001` | The module **MUST** accept a staff request only with a session and rights obtained through `StaffIdentity`, and **MUST** refuse with `WLT-2500` when they cannot be confirmed. | S, F | High | SPEC |
| `OPS-002` | The installation **MUST** be delivered with the roles of §14 as registration data, and an institution **MUST** be able to define further roles from the same rights. | I, C | Medium | SPEC |
| `OPS-003` | If a role definition, or the sum of the roles of one person, joins two rights listed as a conflict in §15, then the module **MUST** refuse the rights of that pair with `WLT-2501` and alert staff administration. | S, U | High | SPEC |
| `OPS-004` | When an operation is marked with a security key in §17, the module **MUST** refuse with `WLT-2502` unless the confirmation is not older than `ops.stepUpLifetime`. | S, E | High | SPEC |
| `OPS-005` | The person who prepares a change **MUST NOT** approve it, also through a second account linked to the same staff identity. | S, I | High | SPEC |
| `OPS-006` | The role `auditor` **MUST** be unable to call any operation that changes state, apart from recording its own customer views and exports. | S | High | SPEC |
| `OPS-007` | The role `institution_admin` **MUST NOT** receive a right that reads customer data or that moves money. | S | High | SPEC |

### 5.2 Search and customer view

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `OPS-010` | `ops.SearchCustomers` **MUST** accept exactly one of these exact values: telephone number, identity number, wallet number, card last four digits with a part of the name of at least 3 letters, movement reference, party ID. A search by part of another value **MUST** be refused with `WLT-2503`. | S, U | High | SPEC |
| `OPS-011` | A search **MUST** return at most `ops.searchMaxResults` entries, masked, and **MUST NOT** say how many further records match. | S | High | SPEC |
| `OPS-012` | Every search **MUST** be written to the audit log with the kind of value and the number of results, never the value, and counted; above `ops.searchDailyMax` for one person the module **MUST** refuse with `WLT-2504` and alert. | S, I | High | SPEC |
| `OPS-013` | A customer view **MUST** be opened only with one of the reasons `case`, `call`, `review`, `request` or `audit`, and, for `case` and `review`, with the ID of an open item that concerns this party; otherwise `WLT-2505`. | S, E | High | SPEC |
| `OPS-014` | The view **MUST** show masked values and the sections overview, accounts, movements, devices, limits, consents, cases, messages and notes, each only with the right of the owner module. | S, E | High | SPEC |
| `OPS-015` | When the view is older than `ops.customerViewLifetime`, further reads **MUST** be refused with `WLT-2506` and the portal **MUST** remove the data from the screen. | S, F | High | SPEC |
| `OPS-016` | Full values **MUST** be shown one field at a time, with a reason, through `party.Get`, under the limits of PTY-043, and recorded in the view. | S | High | SPEC |
| `OPS-017` | If the party is the staff member's own, that of a declared relative, or that of a colleague of the same unit, then the module **MUST** refuse with `WLT-2507`, on every operation that concerns this party, and alert the compliance officer. | S, I | High | SPEC |
| `OPS-018` | If risk marks the party as a person of public interest or the institution marks it as protected, then the module **MUST** refuse with `WLT-2508` without `wallet.ops.view.protected`. | S | High | SPEC |
| `OPS-019` | Every customer view **MUST** be recorded, publish `ops.customerOpened`, and, where `ops.customerViewVisibility` says so, be listed to the customer with date, time, role and reason code, never the name of the staff member. | I, E | High | SPEC |
| `OPS-020` | Views with the reason `audit`, and views made for a suspicious-activity report, **MUST NOT** be shown to the customer. | S | High | SPEC |

### 5.3 Actions on a customer

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `OPS-030` | Every action of staff on a customer **MUST** be offered only from an open customer view or a claimed item, and **MUST** follow the row of §17 for preparer, approver, security key, reason and message. | S, E | High | SPEC |
| `OPS-031` | An action of §17 **MUST** be carried out by calling the operation of the owner module; this module **MUST NOT** write data of another module. | I, S | High | SPEC |
| `OPS-032` | When an action needs a second person, the module **MUST** keep it as a proposal with its content hash, and **MUST** refuse a decision or approval with `WLT-2509` if the content or the subject has changed, or if `ops.proposalLifetime` has passed, telling the preparer. | I, S | High | SPEC |
| `OPS-034` | If the owner module refuses the action, then the module **MUST** show its error, keep the item open and record the refusal. | I, E | Medium | SPEC |
| `OPS-035` | If the answer of the owner module is lost, then the module **MUST** repeat the call with the same idempotency key until it receives an answer, and **MUST NOT** show success before that. | F | High | SPEC |

### 5.4 Queues

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `OPS-040` | All items of all kinds of §18 **MUST** use one form with kind, subject, priority, deadline, reason code and the states of §3.1. | U, C | Medium | SPEC |
| `OPS-041` | When the same kind, subject and key are put again, the module **MUST** keep one item; a later `Put` with a higher priority or earlier deadline **MUST** update it. | P, I | High | SPEC |
| `OPS-042` | At most one person **MUST** hold the claim of an item; a second claim at the same moment **MUST** be refused with `WLT-2510` and name the role of the holder. | P, F | High | SPEC |
| `OPS-043` | When a claim has had no activity for `ops.claimIdleTimeout`, the module **MUST** return the item to `new`; drafts of the holder **MUST** be kept. | F, I | Medium | SPEC |
| `OPS-044` | A holder **MUST** be able to hand over an item to a named person or back to the queue with a note; the new holder **MUST** pass the same checks as a claim, and comments on the item **MUST NOT** be changed after saving. | I, E | Medium | SPEC |
| `OPS-045` | Take next **MUST** give the oldest item of the highest priority whose kind and skills match the person and that the person may decide, ordering by deadline within one priority. | U, P | Medium | SPEC |
| `OPS-046` | A person **MUST NOT** be given, claim or approve (also their own proposal) an item about their own party, a relative, a colleague of the same unit, or a decision that the person made before (`WLT-2511`). | S, I | High | SPEC |
| `OPS-050` | The module **MUST** show each item as green until `ops.deadlineAmber` before its deadline, amber until the deadline and red after it, and **MUST** raise an alert for every red item. | U, I | Medium | SPEC |
| `OPS-051` | Statistics **MUST** show volume, age, time to decision and breaches by kind and team. A page visible to other staff **MUST NOT** rank persons. | S, E | Medium | SPEC |

### 5.5 Adjustments

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `OPS-060` | A change of money by staff **MUST** be only a movement of the type `adjustment`, prepared here and submitted to `movement` after approval. | S, I | High | SPEC |
| `OPS-061` | The preparation **MUST** be refused with `WLT-2512` unless every line pair is in `ops.adjustmentPairs`, the lines balance, and reason code, evidence and a linked case are present. | U, S | High | SPEC |
| `OPS-062` | The preparation **MUST** show the journal that will be posted and the balances before and after, and the approver **MUST** approve exactly this preview hash. | I, E | High | SPEC |
| `OPS-063` | An adjustment **MUST** need a second person with a fresh security key; above `ops.adjustmentLimit` it **MUST** need a third. | S, E | High | SPEC |
| `OPS-064` | If a debit would exceed the available balance of an account that may not be overdrawn, then the module **MUST** refuse with `WLT-2513` at preparation and again at approval. | I, P | High | SPEC |
| `OPS-065` | If the subject movement can be settled by a return, a refund or a reversal, then the module **MUST** refuse the adjustment with `WLT-2514` and name the fitting operation. | U, E | High | SPEC |
| `OPS-066` | A wrong adjustment **MUST** be corrected only by `movement.Reverse` of its movement; a posted adjustment **MUST NOT** be edited. | M, S | High | SPEC |
| `OPS-067` | An approval **MUST** have one effect only: a repeat or a second approver at the same time **MUST** receive the state already reached. | P, F | High | SPEC |
| `OPS-068` | The module **MUST** produce a daily report of all adjustments prepared, posted, rejected and expired, with persons and reasons, for the finance controller and the auditor. | I | Medium | SPEC |

### 5.6 Audit log

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `OPS-070` | Every action of staff, customers and the system that changes state or reads customer data by staff **MUST** produce an audit entry with the fields of §2.5, in the transaction of the action. | I, F | High | SPEC |
| `OPS-071` | Entries **MUST** be chained by hash per institution and sealed in signed blocks every `ops.auditSealInterval`, with a copy to a second place where they cannot be changed. | I, S | High | SPEC |
| `OPS-072` | A verification **MUST** find any changed, removed, added or reordered entry, and name the first block concerned. | P, S | High | SPEC |
| `OPS-073` | No operation, role or database account of the program **MUST** be able to change or delete an entry before the retention period of the country ends. | S | High | SPEC |
| `OPS-074` | If an entry cannot be delivered for 60 s, then the module **MUST** alert; the outbox **MUST** keep it until stored, and the chain **MUST** stay without gaps in `seq`. | F | High | SPEC |
| `OPS-075` | `ops.ListAudit` **MUST** search by time, actor, role, action, subject, party, result and reason, in pages, and every search by party **MUST** itself be audited. | I, S | High | SPEC |
| `OPS-076` | An export of audit entries **MUST** need a second person, a reason and the right `wallet.ops.audit.export`. | S, E | High | SPEC |
| `OPS-077` | Entries of customers **MUST** be opened only with a customer view reason, and the portal **MUST** show the platform's audit log beside them without copying either. | S, E | Medium | SPEC |
| `OPS-078` | Entries about a suspicious-activity report **MUST** be returned only to the authorised group of `reporting`. | S | High | SPEC |

### 5.7 System pages and emergency access

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `OPS-080` | The system pages **MUST** show connectors, failed jobs, failed events, schedules, day closing, proofs, configuration releases, feature switches, capacity and service levels, each with its age. | E | Medium | SPEC |
| `OPS-081` | Repeating or stopping a job or event **MUST** need the matching right and a reason, and **MUST** be safe when the job ran meanwhile. | I, F | High | SPEC |
| `OPS-082` | If the source of a system value is unreachable, then the page **MUST** show "not known" with the time of the last value and **MUST NOT** show it as healthy. | F | Medium | SPEC |
| `OPS-083` | Staff **MUST NOT** have access to any database through this module. | S | High | SPEC |
| `OPS-084` | Emergency access for an engineer **MUST** need approval by two persons, be limited to a named scope and at most `ops.emergencyAccessMax`, record every command, end by itself, and be reviewed by the next business day. | S, I | High | SPEC |
| `OPS-085` | If an emergency access is not reviewed by the end of the next business day, then the module **MUST** alert and refuse new requests of that engineer (`WLT-2515`). | I | Medium | SPEC |

### 5.8 Daily work

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `OPS-090` | Each role with a checklist **MUST** have one per business day, signed by one person with every point marked done or not done with a reason; an unsigned checklist at `ops.checklistDue` **MUST** raise an alert. | I, E | Medium | SPEC |
| `OPS-091` | Hand-over notes **MUST** be kept per team and shift and acknowledged by the next shift; a note with customer data **MUST** be refused (`WLT-2516`). | U, E | Medium | SPEC |
| `OPS-092` | Announcements to staff **MUST** be shown to the chosen roles for the chosen time, and one marked as required **MUST** be acknowledged before the next claim. | E | Low | SPEC |
| `OPS-093` | Every page of the portal **MUST** offer help for that page in the language of the person, from the texts of the release. | E, A | Low | SPEC |
| `OPS-094` | Where the environment is `test`, a training mode with generated customers **MUST** be offered and marked on every page; in `live` it **MUST** be refused (`WLT-2517`). | S, E | High | SPEC |

### 5.9 Exports, bulk actions and branch service

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `OPS-100` | An export **MUST** need the right, a reason, at most `ops.exportMaxRows` rows, carry the staff ID and time in every file as a watermark, be encrypted and expire after `ops.exportFileLifetime`. | S, E | High | SPEC |
| `OPS-101` | An export with personal columns **MUST** need a second person. | S | High | SPEC |
| `OPS-102` | Every download **MUST** be recorded, and a download after expiry or by another person **MUST** be refused (`WLT-2518`). | S, F | High | SPEC |
| `OPS-103` | A bulk action **MUST** run only from a prepared file of at most `ops.bulkMaxRows` rows, checked completely before approval, approved by a second person on the file hash, and reported row by row. | I, S | High | SPEC |
| `OPS-104` | If a bulk action is interrupted, then it **MUST** continue without applying any row twice. | F, P | High | SPEC |
| `OPS-105` | Assisted service in a branch **MUST** need the customer present, shown either by a confirmation in the app or by a checked identity document; without one the action **MUST** be refused (`WLT-2519`). | S, E | High | SPEC |
| `OPS-106` | Branch staff **MUST NOT** see or type a PIN, a password or a one-time code of a customer. | S, R | High | SPEC |

### 5.10 Productivity

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `OPS-110` | Every queue and search action **MUST** be usable by keyboard alone, with a command palette and saved filters. | E, A | Low | SPEC |
| `OPS-111` | The address of a portal page **MUST NOT** contain personal values; it contains only IDs and filter codes. | S | High | SPEC |

## 6. Operations

| Operation | Caller | Purpose | Approval |
|---|---|---|---|
| `ops.SearchCustomers` | `staff` | Find by one exact value | `permission` |
| `ops.OpenCustomer`, `CloseCustomer` | `staff` | Start and end a customer view | `permission+reason` |
| `ops.GetCustomerSection`, `RevealValue` | `staff` | Read a section or one full value | `permission+reason` |
| `ops.ListViews` | `customer` | Own list of views shown to the customer | `session` |
| `ops.PrepareAction`, `ApproveAction`, `RejectAction` | `staff` | Actions of §17 | `permission+reason`, `four-eyes+reason` |
| `ops.ListQueue`, `GetItem`, `GetQueueStats` | `staff` | Read queues and statistics | `permission` |
| `ops.ClaimItem`, `TakeNext`, `ReleaseItem`, `HandOverItem`, `EscalateItem`, `CommentItem`, `LinkItems` | `staff` | Work on items | `permission` |
| `ops.DecideItem` | `staff` | Decide or propose a decision | `permission+reason` |
| `ops.ApproveDecision`, `ReturnItem` | `staff` | Second step of a proposal | `four-eyes+reason` |
| `ops.PrepareAdjustment`, `WithdrawAdjustment` | `staff` | Prepare money correction | `permission+reason` |
| `ops.ApproveAdjustment`, `RejectAdjustment` | `staff` | Approve or refuse | `four-eyes+reason` |
| `ops.ListAudit`, `VerifyAudit` | `staff` | Read and check the audit log | `permission` |
| `ops.RequestExport`, `GetExport`, `DownloadExport` | `staff` | Exports | `permission+reason`, `four-eyes+reason` |
| `ops.PrepareBulk`, `ApproveBulk` | `staff` | Bulk actions | `permission+reason`, `four-eyes+reason` |
| `ops.GetSystemState` | `staff` | System pages | `permission` |
| `ops.RepeatJob`, `StopJob` | `staff` | Failed jobs and events | `permission+reason` |
| `ops.RequestEmergencyAccess`, `ApproveEmergencyAccess`, `EndEmergencyAccess`, `ReviewEmergencyAccess` | `staff` | Engineer access | `permission+reason`, `four-eyes+reason` |
| `ops.SignChecklist`, `WriteShiftNote`, `AcknowledgeShiftNote`, `PublishAnnouncement`, `DeclareStaffLink` | `staff` | Daily work | `permission` |

## 7. Events

| Event | When | Content |
|---|---|---|
| `ops.customerOpened` | A customer view was opened | View ID, party ID, role code, reason code, visible to the customer |
| `ops.itemDecided` | A queue item was decided or withdrawn | Item ID, kind, subject ID, decision code |
| `ops.itemOverdue` | A deadline passed | Item ID, kind, subject ID |
| `ops.adjustmentPosted` | The movement of an adjustment completed | Adjustment ID, movement ID, amount, reason code |
| `ops.accessRefused` | A protected or own record was asked for | User ID, party ID, error code |
| `ops.exportProduced` | An export file is ready | Export ID, user ID, row count |
| `ops.emergencyAccessStarted`, `ops.emergencyAccessEnded` | Engineer access began or ended | Access ID, scope code |

## 8. Errors

| Code | Reason | When | Customer sees |
|---|---|---|---|
| `WLT-2500` | `STAFF_NOT_CONFIRMED` | Session or rights cannot be confirmed | — (staff) |
| `WLT-2501` | `ROLE_CONFLICT` | Conflicting rights | — (staff) |
| `WLT-2502` | `STEP_UP_REQUIRED` | Security key confirmation missing or old | — (staff) |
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
| `WLT-2515` | `EMERGENCY_REVIEW_DUE` | Earlier access not reviewed | — (staff) |
| `WLT-2516` | `NOTE_HAS_CUSTOMER_DATA` | Personal data in a shift note | — (staff) |
| `WLT-2517` | `TRAINING_NOT_HERE` | Training mode asked in `live` | — (staff) |
| `WLT-2518` | `EXPORT_NOT_AVAILABLE` | Expired or another person | — (staff) |
| `WLT-2519` | `CUSTOMER_NOT_PRESENT` | Assisted service without proof of presence | The request needs the person to be present with identification |

## 9. Settings

| Key | Default | Bounds | Set by | Change |
|---|---|---|---|---|
| `ops.stepUpLifetime` | 5 min | 1–15 min | Institution | Four-eyes |
| `ops.customerViewLifetime` | 15 min | 1–60 min | Institution | Four-eyes |
| `ops.customerViewVisibility` | `all` | `all`, `actions_only`, `none`; not below the law | Country, Institution | Four-eyes |
| `ops.searchMaxResults` | 20 | 1–20 | Institution | Four-eyes |
| `ops.searchDailyMax` | 200 per person | 20–2,000 | Institution | Four-eyes |
| `ops.claimIdleTimeout` | 30 min | 5 min–4 h | Institution | Live |
| `ops.deadlineAmber` | 25% of the time to the deadline | 10–60% | Institution, by queue | Live |
| `ops.escalateBefore` | 2 h | 15 min–5 d | Institution, by queue | Live |
| `ops.proposalLifetime` | 24 h | 1 h–7 d | Institution | Four-eyes |
| `ops.queueDeadlines` | §18 | within the law of the country | Country, Institution | Four-eyes |
| `ops.adjustmentLimit` | country value | 0 – the country maximum | Country, Institution, by currency | Four-eyes |
| `ops.adjustmentPairs` | §16 | subset of §16 plus country additions | Country, Institution | Four-eyes |
| `ops.adjustmentApprovalLifetime` | 24 h | 1 h–5 bd | Institution | Four-eyes |
| `ops.auditSealInterval` | 10 s | 1–60 s | Installation | Restart |
| `ops.auditRetention` | country value | not below the law | Country, Institution | Dated |
| `ops.emergencyAccessMax` | 2 h | 15 min–8 h | Installation | Four-eyes |
| `ops.checklistDue` | 18:00 | any time of the business day | Institution, by role | Live |
| `ops.exportMaxRows` | 10,000 | 1–100,000 | Institution | Four-eyes |
| `ops.exportFileLifetime` | 24 h | 1 h–7 d | Institution | Four-eyes |
| `ops.bulkMaxRows` | 5,000 | 1–100,000 | Institution | Four-eyes |

## 10. Permissions

| Permission | Allows |
|---|---|
| `wallet.ops.search` | Search for customers |
| `wallet.ops.view` | Open a customer view |
| `wallet.ops.view.protected` | Open protected records |
| `wallet.ops.action.prepare` | Prepare actions of §17 |
| `wallet.ops.action.approve` | Approve actions of others |
| `wallet.ops.queue.work` | Claim and decide items of the skills of the person |
| `wallet.ops.queue.approve` | Approve proposals |
| `wallet.ops.queue.manage` | Hand over, reassign, set skills, read statistics |
| `wallet.ops.adjust.prepare` | Prepare adjustments |
| `wallet.ops.adjust.approve` | First approval |
| `wallet.ops.adjust.approve_high` | Second approval above the limit |
| `wallet.ops.audit.view` | Search the audit log |
| `wallet.ops.audit.export` | Export audit entries |
| `wallet.ops.system.view` | System pages |
| `wallet.ops.system.repeat` | Repeat and stop jobs and events |
| `wallet.ops.emergency.request` | Ask for emergency access |
| `wallet.ops.emergency.approve` | Approve and review emergency access |
| `wallet.ops.export` | Request exports |
| `wallet.ops.export.approve` | Approve exports and bulk actions |
| `wallet.ops.bulk` | Prepare bulk actions |
| `wallet.ops.daily` | Checklists, shift notes, staff links |
| `wallet.ops.announce` | Publish announcements |
| `wallet.ops.assist` | Assisted services in a branch |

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
- System pages, failed jobs, emergency access: [operations portal](../ui/operations-portal.md).
- Checklists, shift notes, announcements, exports, bulk actions, branch service: [operations portal](../ui/operations-portal.md).

## 13. Acceptance examples

| ID | Given | When | Then |
|---|---|---|---|
| `OPS-003/a` | A role with `wallet.ops.adjust.prepare` and `wallet.ops.adjust.approve` | It is assigned | Both rights are refused with `WLT-2501` and administration is alerted |
| `OPS-004/a` | `ops.stepUpLifetime` 5 min; last key confirmation 6 min ago | An adjustment is approved | `WLT-2502`; after a new confirmation it succeeds |
| `OPS-011/a` | Card ending `4821` and name part `Alm` match 31 cards | A search is made | 20 masked entries and no total |
| `OPS-013/a` | A view asked with reason `case` and the ID of a case of another party | It is opened | `WLT-2505`; the refusal is audited |
| `OPS-015/a` | A view opened at 10:00 with a lifetime of 15 min | A section is read at 10:16 | `WLT-2506` and the screen is cleared |
| `OPS-017/a` | A support agent with a declared relative `pty_A` | The agent searches and opens `pty_A` | `WLT-2507`, `ops.accessRefused`, and the compliance officer is alerted |
| `OPS-032/a` | A temporary limit is proposed; the customer's level changes before approval | The second person approves | `WLT-2509`; the proposal stays for a new preparation |
| `OPS-035/a` | A block call succeeds but the answer is lost | The call is repeated with the same key | One block exists and success is shown once |
| `OPS-042/a` | An item in `new` | Two persons claim it in the same millisecond | One has `claimed`; the other receives `WLT-2510` |
| `OPS-043/a` | A claimed item with no activity | 30 min pass | The item is `new` with the draft kept |
| `OPS-046/a` | A person decided a risk case that is now a complaint | Take next is pressed | The complaint is not given; claiming it gives `WLT-2511` |
| `OPS-063/a` | `ops.adjustmentLimit` 50,000; adjustment of 80,000 | A first approver approves | State `second_approved`; nothing is posted until a third person approves |
| `OPS-064/a` | A wallet with 300 available | A debit of 500 is prepared | `WLT-2513`; no adjustment exists |
| `OPS-065/a` | A merchant payment within the refund time | An adjustment is prepared for it | `WLT-2514` naming the refund |
| `OPS-067/a` | An adjustment in `prepared` | Two approvers confirm at the same moment | One movement exists; the second receives state `approved` or `posted` |
| `OPS-072/a` | A copy of the database in which one audit entry was removed | Verification runs | It names the first block concerned |
| `OPS-084/a` | Emergency access of 2 h granted at 01:00 | 03:00 passes | Access is ended; a review is due by the next business day |
| `OPS-094/a` | A `live` environment | Training mode is asked | `WLT-2517` |
| `OPS-102/a` | An export file with a lifetime of 24 h | A download is asked after 25 h | `WLT-2518` and the attempt is audited |
| `OPS-104/a` | A bulk block of 1,000 rows stops after 600 | The job resumes | 400 rows are applied; the report shows 1,000 once each |
| `OPS-105/a` | A customer at a counter without phone and without document | Staff start a change of telephone number | `WLT-2519` |

## 14. Delivered roles

Every role also holds `wallet.ops.daily`. "Read" below means the view rights of the named modules.

| Role | Rights of this module | Rights in other modules |
|---|---|---|
| `support_agent` | search, view, action.prepare, queue.work, assist | `wallet.party.view`, `wallet.account.view`, `wallet.movement.view`, `wallet.message.view`, `wallet.consent.view`; conversations and complaints of `support` |
| `support_lead` | As support agent, plus action.approve, queue.approve, queue.manage, export | As support agent, plus `wallet.party.reveal`, `wallet.movement.cancel`; disputes of `support` |
| `kyc_reviewer` | search, view, queue.work, queue.approve | `wallet.onboarding.view`, `wallet.onboarding.view_documents`, `wallet.onboarding.decide`, `wallet.onboarding.approve`, `wallet.party.view`, `wallet.party.claim`, `wallet.party.merge` |
| `fraud_analyst` | search, view, action.prepare, queue.work | Rules and cases of `risk`; reports of `trust`; `wallet.movement.view` |
| `aml_officer` | search, view, view.protected, queue.work, queue.approve, export | Cases, screening and ratings of `risk`; suspicious-activity reports of `reporting`; `wallet.party.reveal` |
| `finance_operator` | adjust.prepare, queue.work, export, system.view | `wallet.ledger.view`, `wallet.ledger.export`, `wallet.movement.view`, `wallet.movement.resolve`; batches and reconciliation of `settlement`; `wallet.pricing.rates` |
| `finance_controller` | adjust.approve, adjust.approve_high, queue.approve, audit.view | `wallet.ledger.view`, `wallet.ledger.prove`, `wallet.ledger.export`, `wallet.movement.resolve`, `wallet.movement.reverse`; approval of batches of `settlement` |
| `agent_manager` | search, view, action.prepare, queue.work | Agent outlets of `agents`; `wallet.party.view`, `wallet.pricing.view` |
| `merchant_manager` | search, view, action.prepare, queue.work | Merchants of `merchants`; partners of `marketplace`; `wallet.party.view` |
| `loan_officer` | search, view, action.prepare, queue.work, queue.approve | Products, applications and hardship of `lending`; `wallet.party.view` |
| `card_operator` | search, view, action.prepare, queue.work | Cards and card disputes of `cards`; `wallet.movement.view` |
| `product_manager` | system.view | `wallet.config.view`, `wallet.config.edit`, `wallet.pricing.view`, `wallet.pricing.edit` |
| `marketing` | export | `wallet.message.campaign`, `wallet.message.template`; offers of `marketplace` (no customer view) |
| `compliance_officer` | search, view, view.protected, audit.view, audit.export, emergency.approve, action.approve | `wallet.message.approve`, `wallet.consent.view`, `wallet.consent.request`, `wallet.consent.hold`, `wallet.consent.incident`, `wallet.config.approve`; approval of regulatory reports of `reporting` |
| `auditor` | search, view, view.protected, audit.view, audit.export, system.view | Every `view` right of every module; no other right |
| `institution_admin` | announce, system.view | `wallet.config.view`, `wallet.config.institution`; staff accounts and roles in the platform |
| `engineer` | system.view, system.repeat, emergency.request | `wallet.config.view`; connectors of `connectors` |

## 15. Rights that never meet in one role

| First right | Second right |
|---|---|
| Prepare an adjustment | Approve an adjustment |
| First approval of an adjustment | Second approval of the same adjustment |
| Staff administration and role definition | Any right that moves money, or reads customer data |
| Prepare a configuration release | Approve that release |
| Propose a party merge | Approve that merge |
| Decide an identity case | Approve the same case as second person |
| Request emergency access | Approve emergency access |
| Request an export | Approve that export |
| Prepare a report | Approve that report |
| Prepare or repeat opening balances | Sign opening balances |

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

"Key" means a fresh security key (OPS-004). "Message" is the message to the customer. This table is the reference for principle P-11.

| Action | Operation | Prepares | Approves | Key | Reason | Message |
|---|---|---|---|---|---|---|
| Block access | `identity.BlockAccess` | support_agent | — | no | yes | Access blocked, how to restore |
| Unblock access | `identity.UnblockAccess` | support_agent | support_lead | yes | yes | Access restored |
| Start recovery | `identity.StartRecovery` | support_agent | — | no | yes | Recovery started, warning |
| Decide a recovery | recovery review of `identity` | kyc_reviewer | second reviewer | yes | yes | Result |
| End sessions | `identity.EndSession` | support_agent | — | no | yes | Signed out |
| Remove device | `identity.RemoveDevice` | support_agent | — | no | yes | Device removed |
| Resend message | `message.Send` | support_agent | — | no | yes | The message itself |
| Reveal a full value | `party.Get` | holder of `wallet.party.reveal` | — | no | yes | none |
| Correct verified data | `party.Update` | kyc_reviewer | second reviewer | yes | yes | Data corrected |
| Change telephone number | `party.ChangePhone` | support_lead | kyc_reviewer | yes | yes | Sent to old and new number |
| Decide a number claim | `party.DecideNumberClaim` | kyc_reviewer | second reviewer | yes | yes | Result |
| Restrict or release a party | `party.SetStatus` | aml_officer | compliance_officer | yes | yes | Restricted, or none where the law forbids |
| Record a death | `party.SetStatus` | kyc_reviewer | second reviewer | yes | yes | To the nominee |
| Merge parties | `party.Merge` | kyc_reviewer | second reviewer | yes | yes | Record updated |
| Decide an identity application | `onboarding.DecideApplication` | kyc_reviewer | second reviewer where the pack asks | yes | yes | Result |
| Link a bank customer | `onboarding.LinkCustomer` | support_agent | support_lead | yes | yes | Accounts linked |
| Close a customer | `onboarding.RequestClosure` | support_lead | compliance_officer | yes | yes | Closing date and objection way |
| Run or refuse a privacy request | `consent.DecidePrivacyRequest` | compliance_officer | — | yes | yes | Result |
| Withdraw a consent for a person | `consent.Withdraw` | support_agent | — | no | yes | Consent ended |
| Place a legal hold | `consent.PlaceHold` | compliance_officer | — | yes | yes | none |
| Lift a legal hold | `consent.LiftHold` | compliance_officer | second officer | yes | yes | none |
| Block a wallet | `wallet.SetRestriction` | fraud_analyst | — | no | yes | Wallet blocked and contact |
| Unblock a wallet | `wallet.LiftRestriction` | fraud_analyst | support_lead or aml_officer | yes | yes | Wallet restored |
| Close a wallet | `wallet.Close` | support_lead | finance_operator | yes | yes | Closed, where the money went |
| Start a ledger proof | `ledger.RunProof` | finance_controller | — | no | no | none |
| Temporary limit | `pricing.GrantTemporaryLimit` | support_lead | second lead or fraud_analyst | yes | yes | New limit and end date |
| Change fees or limits | `config.PutDraft`, `pricing.TrialRules` | product_manager | approver of `wallet.pricing.approve` | yes | yes | Notice where the law asks |
| Release or activate configuration | `config.Activate` | product_manager | compliance_officer | yes | yes | none |
| Switch a feature | `config.SetFeature` | product_manager | second person to switch on | yes | yes | none |
| Pause or resume a connector | `connector.Pause`, `connector.Resume` | engineer | finance_controller to resume | yes | yes | none |
| Rotate a connector credential | `connector.RotateCredential` | engineer | second engineer | yes | yes | none |
| Cancel a movement | `movement.Cancel` | support_lead | — | no | yes | Cancelled |
| Resolve an unknown outcome | `movement.Resolve` | finance_operator | finance_controller | yes | yes | Result |
| Reverse a movement | `movement.Reverse` | finance_operator | finance_controller | yes | yes | Reversed, with reason |
| Adjustment | `ops.PrepareAdjustment` | finance_operator | finance_controller, third above the limit | yes | yes | Money credited or debited |
| Approve a settlement batch | `settlement.ApproveBatch` | finance_operator | finance_controller | yes | yes | none |
| Pay out at once | `settlement.PayOutNow` | finance_operator | finance_controller | yes | yes | To the merchant or agent |
| Resolve a reconciliation exception | `settlement.ResolveException` | finance_operator | finance_controller | yes | yes | none |
| Release or reject a held payment | `risk.DecideCase` | fraud_analyst | aml_officer above the threshold of `risk` | yes | yes | Sent, or not sent |
| Decide a screening hit | `risk.DecideCase` | aml_officer | second officer | yes | yes | none |
| Activate risk rules | `risk.ActivateRules` | fraud_analyst | compliance_officer | yes | yes | none |
| Decide a dispute | `support.DecideDispute` | card_operator or support_agent | support_lead | yes | yes | Result |
| Answer a complaint | complaint operation of `support` | support_agent | support_lead where money is offered | no | yes | Answer |
| Freeze or unfreeze a card | `card.Freeze`, `card.Unfreeze` | card_operator | — | no | yes | Card state |
| Replace or cancel a card | `card.Replace`, `card.Cancel` | card_operator | — | yes | yes | New card or cancelled |
| Decide a loan application | `lending.DecideApplication` | loan_officer | second officer above the product limit | yes | yes | Offer or refusal |
| Grant hardship terms | decision operation of `lending` | loan_officer | loan lead | yes | yes | New schedule |
| Write off a loan | write-off of `lending` | loan_officer | finance_controller | yes | yes | Letter |
| Correct a savings instance | correction through `savings` | finance_operator | finance_controller | yes | yes | Correction |
| Decide an agent application | decision of `agents` | agent_manager | second person | yes | yes | Result |
| Set outlet status | `agent.SetOutletStatus` | agent_manager | finance_controller where float is blocked | yes | yes | To the agent |
| Decide a merchant application | decision of `merchants` | merchant_manager | second person | yes | yes | Result |
| Suspend a merchant | status operation of `merchants` | merchant_manager | compliance_officer | yes | yes | To the merchant |
| Change company users or rules | operations of `business` | support_lead | second lead | yes | yes | To company administrators |
| Decide a partner or mini app | `market.DecidePartner` | merchant_manager | compliance_officer | yes | yes | To the partner |
| Correct an insight category | operation of `insights` | support_agent | — | no | no | none |
| Lift an emergency stop for a customer | `trust.LiftEmergencyStop` | support_lead | fraud_analyst | yes | yes | Stop lifted |
| Publish a language or USSD text | `config.Submit` of the kind of `reach` | product_manager | product_manager (another) | no | yes | none |
| Submit a report | `report.SubmitReport` | finance_operator | compliance_officer | yes | yes | none |
| Run a migration or change a wave | `migration.StartRun` | finance_operator | finance_controller | yes | yes | Notice of the plan |
| Export customer data | `ops.RequestExport` | support_lead | compliance_officer | yes | yes | none |

## 18. Queue kinds

Deadlines are the defaults of `ops.queueDeadlines`; a country pack may set them shorter. "Four eyes" means a proposal and a second person.

| Kind | Owner | Deadline | Decision options | Four eyes |
|---|---|---|---|---|
| `identity_review` | `onboarding` | 1 bd | approve, refuse, ask again | where the pack asks |
| `recovery_review` | `identity` | 4 h | allow, refuse | always |
| `held_movements` | `risk` | `risk.reviewDeadline` | release, reject, ask | above the threshold of `risk` |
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
| `fraud_reports` | `trust` | 2 h | block, dismiss, recall | to dismiss |
| `migration_exceptions` | `migration` | 3 bd | link, keep separate, reject | to link |

## 19. Decisions taken here

| Decision | Reason | How to change it |
|---|---|---|
| Queue items arrive through the shared interface `StaffQueue` | Modules lower in the order may not call this module | Change the module map |
| Audit entries travel through the outbox and are chained here | A module writes only its own schema, and the action and its record stay in one transaction | Decision record |
| "Colleague" means a staff member of the same unit | Staff of the same branch know each other; another unit serves them without an exception | Decision record |
| Views with reason `audit` are hidden from the customer | Showing them would reveal investigations | Country pack |
| The claim timeout is 30 min and the view lifetime 15 min | Short enough to free work and screens, long enough for a call | `ops.claimIdleTimeout`, `ops.customerViewLifetime` |
| A third person is needed above a money limit | One colluding pair cannot move large sums | `ops.adjustmentLimit` |
| The staff register of own and relative records is declared by staff and confirmed | No source of family relations of staff exists in the wallet system | Connector to the staff system, by decision record |
