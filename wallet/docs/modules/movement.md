# Money Movement Engine (`MOV`)

Every instruction that moves money, whoever gives it and whichever way it travels, is one movement with one life cycle. The engine prices it, checks it, reserves the money, sends it, finds out what happened, and records the result in the ledger. All services use this one path, so limits, risk checks, repeats, reversals and receipts work the same everywhere.

| | |
|---|---|
| Module | `movement` · prefix `MOV` · risk High |
| Depends on | `wallets`, `ledger`, `pricing-limits`, `risk`, `connectors`, `identity` (check of confirmations), `guard` (permits), `parties` (outside accounts) |
| Used by | Every service, `settlement`, `operations` |
| Package and schema | `wallet/backend/modules/movement`, schema `movement` in `core`; part `engine` |
| Errors | `WLT-1100` to `WLT-1199` |

## 1. Scope

**In:** quotes, movement types and their definitions, life cycle, instructions to the exits, steps with external systems, unknown outcomes, cancelling, returns, reversals, links between movements, containers for many movements.
**Out:** the meaning of a service (payees, bills, loans), fee and limit rules (`pricing-limits`), decisions on risk (`risk`), permission for money to leave (`guard`), comparison with statements (`settlement`).

## 2. Data

### 2.1 `quote`

| Field | Type | Notes |
|---|---|---|
| `id` | `qte_` ID | |
| `type` | movement type | §15 |
| `party_id`, `acting_for`, `device_id`, `channel` | | From the principal; the quote can be used only by them |
| `source`, `destination` | endpoint (§2.3) | |
| `amount_mode` | `send`, `receive` | Whether the amount is what leaves or what arrives |
| `amount`, `received` | `Money` | Equal unless currencies or receiver-paid fees differ |
| `charges` | list | Fee and tax lines with code, amount and payer |
| `total` | `Money` | What leaves the source |
| `rate` | `Rate` or empty | |
| `route`, `arrival` | code, time range | Chosen network and expected arrival |
| `approval_level` | `session`, `approve`, `approve+` | |
| `content` | object | The content that the customer confirms, in codes and values, made only by the function `content` ([proofs](../contracts/proofs.md) §2.1) for the channel of the quote |
| `commission` | `Money` or empty | Expected commission; returned only to the agent and to staff |
| `second_person` | object or empty | Rule reference, number of approvers, who set it: the definition or a company rule handed over by `business`. It can only be added, never removed |
| `service_step` | `true`, `false` | `true` where the module that owns the service must first say that it was given (§3.1). Only for the types marked ‡ in §15 |
| `structured_reference` | text of up to 35 characters `A`–`Z`, `0`–`9`, `/`, `-` | Invoice, payer or order number; carried to the receiver and in events; no personal data |
| `warnings` | list of codes | `possible_duplicate`, `new_payee`, `name_mismatch`, `next_business_day`, `risk_hint_<name>` |
| `versions` | list | Versions of definition, fees, limits and country pack used |
| `expires_at` | instant | |

### 2.2 `movement`

| Field | Type | Notes |
|---|---|---|
| `id`, `reference` | `mov_` ID, movement reference | |
| `type`, `definition_version` | | |
| `state`, `reason` | see §3 | Reason is a code from the error catalogue |
| `outcome` | `known`, `unknown` | `unknown` while an external system has not given a clear answer |
| `initiator` | principal without personal data | Person, role, party acted for, device, channel; or staff; or system |
| `source`, `destination`, `amount`, `received`, `total`, `charges`, `rate` | | Copied from the quote |
| `quote_id`, `approval_id`, `hold_id` | | |
| `proof_class`, `proof_hash` | code, text | Whose word the movement rests on, and the hash of the evidence ([proofs](../contracts/proofs.md) §13) |
| `mandate_id`, `execution` | `mnd_` ID, number | For repeated payments |
| `route`, `network_ref` | | Reference given by the network |
| `parent_id`, `relation` | `mov_` ID, code | §2.4 |
| `idempotency_key` | UUID | Unique with the principal, for ever |
| `note_ref` | reference | A customer's note is stored in the vault, not here |
| `created_at`, `submitted_at`, `final_at`, `deadline_at` | instants | |

`transition` records every change of state with time, cause and actor. `step` records every attempt to do something and its result: request, instruction (`itr_`), permit (`prm_`), statements of connector and gate, `not_after`.

### 2.3 Endpoint

A source or destination is one of: `wallet`, `linked_account` (at the institution), `external_account` (bank code and number), `alias` (phone, e-mail or national alias, resolved before the quote), `outlet` (cash at an agent), `biller`, `merchant` (shop, till, QR or link), `partner`, `card`, `loan`, `savings`, `group`, `points`, `system` (an account of the institution). Content and instruction name an endpoint in the machine form of [proofs](../contracts/proofs.md) §1.3. Names and account numbers of outsiders are stored in the vault with `party.PutExternalAccount` and referred to by their `xac_` ID; they are read only when the instruction for the connector is built.

### 2.4 Links

| `relation` | Meaning |
|---|---|
| `returns` | The network sent the money of the parent back |
| `reverses` | The institution undid the parent |
| `refunds` | The receiver gave back all or part of the parent |
| `charges_back` | A card scheme or decision took the money of the parent back |
| `charges` | A fee taken apart from the parent |
| `item_of` | One item of a container |
| `corrects` | An adjustment that repairs the effect of the parent |

### 2.5 `mandate`

The permission for repeated payments ([proofs](../contracts/proofs.md) §5). The module that offers the service keeps its plan, for example the next date of a standing order; the engine keeps what the person confirmed.

| Field | Type | Notes |
|---|---|---|
| `id` | `mnd_` ID | |
| `party_id`, `acting_for` | | From the principal who confirmed it |
| `owner` | module | `transfers`, `payments`, `savings`, `lending`, `marketplace`; only this module may use it |
| `content` | object | `to_name`, `to_account`, `most`, `rhythm`, number and end, as confirmed |
| `approval_id`, `proof_hash` | | For a company the approvals of all approvers |
| `state` | `waiting`, `active`, `ended` | `waiting`: another person must approve. Final: `ended` |
| `last_execution` | number | |

## 3. States

```mermaid
stateDiagram-v2
  [*] --> received
  received --> checking
  checking --> awaiting_approval
  awaiting_approval --> checking
  checking --> held
  held --> checking
  checking --> authorised
  authorised --> dispatched
  authorised --> completed
  dispatched --> pending
  dispatched --> completed
  dispatched --> failed
  pending --> completed
  pending --> failed
  checking --> refused
  held --> refused
  awaiting_approval --> cancelled
  awaiting_approval --> expired
  authorised --> failed
  authorised --> cancelled
  authorised --> expired
  completed --> [*]
  failed --> [*]
  refused --> [*]
  cancelled --> [*]
  expired --> [*]
```

| State | Meaning | Final | Customer sees |
|---|---|---|---|
| `received` | Stored with its key; nothing checked yet | no | Sending |
| `checking` | Rights, limits, risk and funds are being checked | no | Sending |
| `awaiting_approval` | Another person must approve, accept or claim | no | Waiting for approval |
| `held` | Stopped for a decision by staff; the money is reserved | no | Being reviewed |
| `authorised` | All checks passed; the money is reserved. Where money leaves, the permit of the guard is asked now | no | Sending; "will be sent shortly" if an exit is closed |
| `dispatched` | Given to an external system; no answer yet | no | Sending |
| `pending` | The external system has it, or the outcome is unknown | no | Pending, with the expected time |
| `completed` | The money has moved and the journal is posted | yes | Completed |
| `refused` | A rule, limit or decision said no; no money moved | yes | Not sent, with reason |
| `failed` | It could not be carried out; reserved money is free again | yes | Failed, with reason |
| `cancelled` | Stopped by a person before it was sent out | yes | Cancelled |
| `expired` | Time for the approval, the claim or the second step ran out; reserved money is free again | yes | Expired |

A returned, refunded or reversed movement stays `completed`. The display adds "Returned", "Refunded" or "Reversed" from the linked movement.

| From | To | When |
|---|---|---|
| — | `received` | The instruction is stored |
| `received` | `checking` | At once, in the same request |
| `checking` | `awaiting_approval` | The definition or a company rule needs another person |
| `checking` | `held` | Risk decides `hold`, or screening is unclear |
| `checking` | `refused` | Any check refuses |
| `checking` | `authorised` | Every check passed and the hold is placed |
| `awaiting_approval` | `checking` | Approved; all checks run again |
| `awaiting_approval` | `cancelled` | Declined or withdrawn |
| `awaiting_approval` | `expired` | `movement.approvalLifetime` has passed |
| `held` | `checking` | Released by staff; risk accepts the release, other checks run again |
| `held` | `refused` | Rejected by staff, or the deadline for review has passed |
| `authorised` | `completed` | Internal: journal and state in one transaction. Cash: the same, with the permit. With `service_step`: after the report of the module |
| `authorised` | `dispatched` | Outside: the permit is there, the request is recorded, then sent |
| `authorised` | `failed` | The guard refuses the permit, or `not_after` has passed while the exit was closed |
| `authorised` | `cancelled` | Cancelled before sending, or released by the second party |
| `authorised` | `expired` | Two-step type: the second step did not arrive in time |
| `dispatched` | `pending` | Accepted without a final answer, or no answer in time |
| `dispatched`, `pending` | `completed` | Final success from the external system |
| `dispatched`, `pending` | `failed` | Final failure from the external system, or proof that it never received the request |

### 3.1 Two-step types

The first step reserves, the second step completes. The definition names what the second step is and how long the first is valid.

| Second step | Waits in | Reserved by | Completed by | Without it |
|---|---|---|---|---|
| Capture: a shop clears a card payment | `authorised` | Hold | `movement.ReportResult` with `captured` | `expired`, hold released |
| Service: the module that asked for the quote has given or bought what is paid for | `authorised` | Hold | `movement.ReportResult` of this module with `captured` | The hold stays and staff are alerted; `released` by the module ends it as `cancelled` |
| Claim: the receiver accepts the money | `awaiting_approval` | Reserve journal to `2050` | `movement.DecideApproval` by the claimant | `expired`, reserve journal mirrored; charges as the fee rule says |

## 4. Definitions

A movement type is described by a file `wallet/movements/<type>.json`, checked against a schema and versioned. It contains no code.

| Part | Content |
|---|---|
| `flow` | `internal`, `outbound`, `inbound`, `two_step` (reserve now, take later) or `container` |
| `roles`, `channels` | Who may start it and where |
| `source`, `destination` | Allowed kinds of endpoint |
| `approval` | Level by amount and circumstance; at least `approve` where the proof class needs the word of a person (`person`, `company`, `code`) |
| `proof` | Permitted proof classes ([proofs](../contracts/proofs.md) §13) |
| `exit` | Way on which the money leaves, or none |
| `charges`, `limits`, `risk` | Names of the fee schedule, limit groups and risk profile |
| `postings` | Lines: account code, owner (`source`, `destination`, `network`, `biller`, `tax`, `agent`, …), side, amount name |
| `amounts` | Only these names: `amount`, `received`, `total`, `fee.*`, `tax.*`, `commission.*`, `discount`, `margin`, `principal`, `interest`, `penalty` |
| `hold` | Whether and how long money is reserved |
| `second_step` | For two-step types: `capture`, `claim` or `service`, its lifetime, and by how much a captured amount may exceed the reserved one |
| `shortfall` | Account that takes the missing part where a booking cannot be refused; only for the types marked in §15 |
| `finality` | `immediate`, or the network's rule |
| `cancel`, `reverse`, `refund` | Who may, until when |
| `whenDecisionMissing` | `refuse` or `hold` if risk cannot answer |
| `receipt`, `category` | Receipt template and reporting category |
| `examples` | At least one worked example with every journal line; run as a test |

## 5. Requirements

### 5.1 Quotes

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `MOV-001` | When a principal asks for a quote, the engine **MUST** return all charges, the total, the received amount, the rate, the expected arrival, the approval level and the warnings of §2.1, or the first refusal that applies. | U, C, E | High | WIP |
| `MOV-002` | A quote **MUST** be fixed: charges, rate and total stay valid until `expires_at`, whatever changes in configuration meanwhile. | I | High | WIP |
| `MOV-003` | A quote **MUST** be usable once, only by the same party, role, device and session, and only until it expires; otherwise `WLT-1102`. | S, I | High | WIP |
| `MOV-004` | A quote **MUST NOT** reserve money, change a counter or contact an external system other than for the payee check and the rate. | I | Medium | WIP |
| `MOV-005` | If a movement with the same source, destination and amount was submitted within `movement.duplicateWindow`, then the quote **MUST** carry the warning `possible_duplicate`, and submission **MUST** require `confirm_duplicate`. | I, E | Medium | WIP |
| `MOV-006` | Where the movement cannot be executed today because of a cut-off time or holiday, the quote **MUST** say so and give the date of execution. | U, E | Medium | WIP |

### 5.2 Submission

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `MOV-010` | Submission **MUST** need a valid quote, an idempotency key and, where the quote says so, the evidence of a confirmation of exactly this quote. | S, I | High | WIP |
| `MOV-011` | When the same principal submits the same key again, the engine **MUST** return the first movement in its present state, at any time, for ever. | P, I, F | High | WIP |
| `MOV-012` | The movement **MUST** be stored in the state `received` before any check with an effect or any external call is made. | F | High | WIP |
| `MOV-013` | Checks **MUST** run in this order: feature and channel; state of parties and endpoints; approval; limits; screening and risk; funds. The first refusal ends the movement with its reason. | U, I | High | WIP |
| `MOV-014` | If a check cannot run, then the movement **MUST** be refused or held as `whenDecisionMissing` says. It **MUST NOT** continue. | F | High | WIP |
| `MOV-015` | An internal movement **MUST** go from `authorised` to `completed` in the same database transaction as its journal, its limit counters and its events. | I, F | High | WIP |
| `MOV-016` | Every change of state **MUST** follow §3. Any other change **MUST** be impossible, also for staff and for migrations. | M, I | High | WIP |
| `MOV-017` | A movement in a final state **MUST NOT** change its state, amount, parties or reason. | M, S | High | WIP |
| `MOV-018` | The answer to a submission **MUST** be given at once with the present state when the final state is not reached within `movement.submitWait`. The final state then arrives by event. | E, F | Medium | WIP |

### 5.3 Two-step types and unavoidable bookings

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `MOV-100` | When a two-step movement enters its waiting state, the engine **MUST** place the hold or post the reserve journal in the same transaction. | I, F | High | WIP |
| `MOV-101` | When a capture arrives, the engine **MUST** book the captured amount, keep the rest reserved if further captures are announced, and release it otherwise. The sum of captures **MUST NOT** exceed the reserved amount by more than the definition allows; a larger amount is booked by a linked movement of its own. | P, I | High | WIP |
| `MOV-102` | If the second step and the end of its lifetime, or the second step and a cancellation, happen at the same time, then exactly one **MUST** win. | P, F | High | WIP |
| `MOV-103` | Where a type has a `shortfall` account and the source has too little money, the engine **MUST** book what is available, book the rest to that account, and name both parts in the event. For every other type, an uncovered booking **MUST** be refused. | P, I | High | WIP |
| `MOV-104` | A debt on a shortfall account **MUST** be recovered only by movements of the type `debt_recovery`, never below a zero balance of the payer and never twice. | P, I | High | WIP |
| `MOV-105` | Where the quote carries `service_step`, the engine **MUST** place the hold, leave the movement `authorised`, and book only when the module that asked for the quote reports `captured`. A report of any other part **MUST** be refused. | S, I, F | High | WIP |
| `MOV-106` | While a service is being given, the hold **MUST NOT** end by time. At the end of its lifetime the engine **MUST** ask the module, prolong the hold and alert staff. | F | High | WIP |
| `MOV-107` | A cancellation of a movement with `service_step` **MUST** go to the module that owns the service. The module **MUST** report `released` only when it is certain that the service was not and will not be given. | F, P | High | WIP |

### 5.4 Money sent through external systems

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `MOV-020` | The engine **MUST** place a hold for the total before the external request, and **MUST** record request, instruction and permit with the unique key before sending. | I, F | High | WIP |
| `MOV-021` | When the external system confirms, the engine **MUST** capture the hold, post the journal and complete the movement in one transaction. | I, F | High | WIP |
| `MOV-022` | If the external system refuses, or proves by the rule of [connectors](../contracts/connectors.md) §6 that it does not know the request, then the engine **MUST** release the hold and set `failed`. | I, C | High | WIP |
| `MOV-023` | If no clear answer arrives in time, then the movement **MUST** become `pending` with `outcome: unknown`. The hold **MUST** stay, and the engine **MUST NOT** send the instruction by another route. | F, C | High | WIP |
| `MOV-024` | While the outcome is unknown, the engine **MUST** ask for the state after each interval of `movement.enquirySchedule` and accept the first clear answer from an enquiry, a callback or a statement, each with the signed statement of the connector. | F, C | High | WIP |
| `MOV-025` | A movement whose outcome stays unknown for `movement.unknownAlertAge` **MUST** appear in the staff queue. Staff **MUST** only be able to resolve it with evidence from the external system and the signatures of two people. | I, E | High | WIP |
| `MOV-026` | If an external system reports a result that contradicts a final state, then the engine **MUST** leave the movement as it is, open a reconciliation exception and alert staff. | F, C | High | WIP |
| `MOV-027` | A repeated or late callback **MUST** have no second effect. | P, C | High | WIP |
| `MOV-028` | When several routes can carry a movement, the engine **MUST** choose by the route rules of the institution: availability, cost, speed, amount. The choice and its reason **MUST** be stored. | U, I | Medium | WIP |
| `MOV-029` | The hold of a movement **MUST** outlive its `deadline_at`. If the deadline passes without a clear outcome, the hold **MUST** be extended and staff alerted; it **MUST NOT** expire. Holds of movements are placed with the ending `decision` ([ledger](ledger.md) `LED-037`). | F | High | WIP |

### 5.5 Money received from external systems

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `MOV-034` | An incoming payment **MUST** be booked only with a signed statement `inbound` of the connector that belongs to the account it arrives at. A payment without one **MUST NOT** be booked, whoever reports it. | S, C | High | WIP |
| `MOV-030` | An incoming payment **MUST** create one movement per network reference, however often it is reported. | P, C | High | WIP |
| `MOV-031` | If the receiver exists and may receive the amount, then the wallet **MUST** be credited and the receiver informed within the time the network prescribes. | E, C | High | WIP |
| `MOV-032` | If the receiver is unknown, closed or blocked, or would exceed a limit, then the engine **MUST** reject the payment towards the network where its rules allow, and otherwise book it to `2900` and open an exception. | C, I | High | WIP |
| `MOV-033` | An incoming payment that screening holds **MUST** be booked to a held state in which neither the receiver nor staff can use the money until a decision. | I | High | WIP |

### 5.6 Changing course

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `MOV-040` | The initiator **MUST** be able to cancel while the movement is `awaiting_approval` or `authorised`, in connected mode only before the first posting that uses the hold (`WAL-029`). If it was already sent, then the answer is `WLT-1108`, with the option of a recall where the network offers one. | I, E, F | Medium | WIP |
| `MOV-041` | If cancelling and sending happen at the same time, then exactly one **MUST** win. | P, F | High | WIP |
| `MOV-042` | A reversal by the institution **MUST** be a new movement of the type `reversal`, linked to the original, signed by two people, and posted from the journals of the original. | I, S | High | WIP |
| `MOV-043` | If the receiver no longer has enough money for a reversal, then the engine **MUST NOT** create a negative balance. It offers a partial reversal, a block of the rest, or a claim, and staff choose. | I, E | High | WIP |
| `MOV-044` | The sum of refunds, returns and reversals of a movement **MUST NOT** exceed what the receiver got; charges are given back as the fee rule says. | P, I | High | WIP |
| `MOV-045` | A return from a network **MUST** be linked to the original by the network reference and credited to the original source. If that wallet is closed, the money goes to `2600`. | C, I | High | WIP |

### 5.7 Approval

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `MOV-050` | The approval level **MUST** come from `movement.approvalRules`: by type, amount, payee known or new, channel and risk hint. A definition sets the minimum, which a rule can only raise; for a type of the class `person`, `company` or `code` the minimum **MUST** be at least `approve`. | U | High | WIP |
| `MOV-051` | The engine **MUST** write the content again from the movement it is about to authorise and have `identity` compare it with the evidence: signature or PIN proof, person, method for the level, every byte of the content, not used before. | S, P | High | WIP |
| `MOV-052` | When a second person must approve, that person **MUST** see the same content, **MUST** differ from the initiator, and the approval **MUST** be recorded with both. | S, E | High | WIP |
| `MOV-054` | A need for a second person handed over with the quote **MUST** be added to what the definition asks and **MUST NOT** be removed or lowered later. Where a company rule set it, the engine **MUST** accept the decision only from `business`, which checks who decided. | S, I | High | WIP |
| `MOV-053` | A movement started by a schedule, by automatic payment or by a permission to a partner **MUST** name its mandate and the number of the execution, and **MUST** stay within amount, payee, rhythm, number and end of the mandate the person confirmed ([proofs](../contracts/proofs.md) §5). | S, I | High | WIP |
| `MOV-055` | A mandate **MUST** be taken over only with `movement.PutMandate`, after `identity` has accepted the evidence for its content. It **MUST** become `active` only when the guard has entered it (`guard.RegisterMandate`). A change of payee, largest amount, rhythm or end **MUST** be a new mandate that ends the former one. | S, I | High | WIP |
| `MOV-056` | The mandate of a company **MUST** wait until as many persons have approved it as the company rule asks for its largest amount, and **MUST** be decided like a payment under `MOV-054`. | S, I | High | WIP |
| `MOV-057` | `movement.EndMandate` **MUST** end a mandate at once, here and at the guard (`guard.EndMandate`), and **MUST** never be refused. An execution that is not yet authorised, or that does not fit the mandate, **MUST** be refused with `WLT-1121`. | S, P, I | High | WIP |
| `MOV-058` | When a mandate became `active` or ended, the module **MUST** publish `movement.mandateChanged`, whichever module has asked for it, and the person **MUST** be told of it. A mandate **MUST NOT** become `active` without this event in the same transaction. | I, S | High | WIP |

### 5.8 Proof and permit

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `MOV-110` | Every movement **MUST** have one proof class that its definition permits, and **MUST** name the hash of its proof in the cause of the transaction that authorises it. A definition without a class **MUST** be refused. | U, I | High | WIP |
| `MOV-111` | Where money leaves, the engine **MUST** sign exactly one instruction for each exit concerned, ask the guard for a permit with the evidence, and hand the request to the connector only together with both. In connected mode this includes every posting in the bank's wallet system ([guard](guard.md) §4.9). | I, S | High | SPEC |
| `MOV-112` | If the guard refuses, then the engine **MUST** release the hold and end the movement as `failed` with `WLT-1120`. It **MUST NOT** ask again with the same confirmation. | I, S | High | WIP |
| `MOV-113` | While guard, gate or exit are closed, the movement **MUST** stay `authorised` with its hold, the customer **MUST** see that it will be sent later and **MUST** be able to cancel. When `not_after` passes before anything was sent or posted with the hold, it **MUST** end as `failed` with `WLT-1113`. | F, E | High | WIP |
| `MOV-114` | `not_after` **MUST** be at most `movement.sendWindow` after the authorisation and **MUST NOT** be moved. A further attempt **MUST** need a new instruction and the proof that the first was not executed (`GRD-006`). | P, F | High | WIP |
| `MOV-115` | For the exit `cash` the movement **MUST** complete with the permit, and the permit **MUST** be part of the answer to the agent's phone, which checks it before it shows that cash may be handed over; for an outlet on USSD it goes with the message of `MSG-034`. | E, S | High | SPEC |
| `MOV-116` | The engine **MUST** treat stop orders and the service level of the cell as the first check of every step, also for movements that are already running: what has not left stays, with its hold. | F, S | High | SPEC |
| `MOV-117` | Time, IDs, random values, rates, decisions and statements that a movement uses **MUST** be stored before they are used, so that the same movement can be computed again with the same result (`ARC-092`). | P, M | High | SPEC |
| `MOV-119` | `movement.ApproveOnlineCard` **MUST** check the evidence of the holder, sign the instruction `online_approval`, get the permit and have the connector send the approval, without posting anything. A refusal of the guard **MUST** be handed to `cards`, which declines. | I, S | High | SPEC |
| `MOV-120` | The database role of the engine **MUST NOT** be able to record an answer of an outside system, a claim, an incoming payment or a return without the signed statement on which it rests. The database **MUST** check that the statement is stored, fits this movement, amount and account, and was not used before; the watch **MUST** check its signature again. | S, P | High | SPEC |
| `MOV-118` | `movement.Replay` **MUST** apply a movement from its stored inputs and genuine proof with its old ID, reference, times and state, exactly once, and **MUST** be possible only while the cell is `closed` and only for the procedure `cell.replay` of [recovery](../recovery.md) §6. | P, F, S | High | SPEC |

### 5.9 Working reliably

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `MOV-060` | At any time at most one task **MUST** work on a movement. A task that has lost its claim **MUST NOT** be able to store a result. | F | High | WIP |
| `MOV-061` | After a crash at any point, the engine **MUST** continue from the last recorded step within 30 s, and the result **MUST** be the same as without the crash. | F | High | WIP |
| `MOV-062` | A test **MUST** stop the process at every step boundary of every flow and check the final state, the ledger and the messages sent. | F | High | WIP |
| `MOV-063` | Every movement **MUST** reach a final state or be visible in a staff queue. A daily check **MUST** list any movement that is neither. | I | High | WIP |
| `MOV-064` | The engine **MUST** support flows with a simulated clock, so that time-outs of days can be tested in seconds. | U | Low | DONE |

### 5.10 Definitions

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `MOV-070` | A definition **MUST** be refused unless it fits the schema, every posting balances for all amounts, every account code exists, and its examples give the stated journals. | P, U | High | WIP |
| `MOV-071` | A movement **MUST** use the definition version of its quote to the end, also when a new version becomes active. | I | High | WIP |
| `MOV-072` | All types of §15 **MUST** be delivered as definitions with examples. | U | High | WIP |
| `MOV-073` | An institution **MUST** be able to switch a type off, restrict roles, channels and endpoints, and raise approval levels. It **MUST NOT** be able to change postings of a delivered type. | I, S | High | WIP |

### 5.11 Containers

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `MOV-080` | A container **MUST** hold many movements with one confirmation over their number, total and the root of all items ([proofs](../contracts/proofs.md) §5). Changing an item afterwards **MUST** make its execution impossible. | S, P | High | WIP |
| `MOV-081` | Items **MUST** succeed or fail independently. The container **MUST** report the number and sum per state at any time. | I, E | Medium | WIP |
| `MOV-082` | Items of one container **MUST** be sent at a rate that leaves the latency of other movements within target. | L | Medium | SPEC |

### 5.12 Information

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `MOV-090` | The engine **MUST** return for each movement its state, reason, history, charges, links and expected time, for the parties involved and for staff with the right. The receiver **MUST NOT** see the sender's charges or balance. | S, C | High | WIP |
| `MOV-091` | A movement that stays `pending` for more than `movement.pendingNoticeAge` **MUST** cause a message to the customer with the expected time and what to do. | E | Medium | WIP |
| `MOV-092` | Movements **MUST** be found by ID, reference, quote ID, structured reference, network reference, party, endpoint, type, state, amount range and time range. | I | Medium | WIP |
| `MOV-093` | Every event of a movement **MUST** carry the movement ID, the quote ID where the movement has one (an incoming payment and a reversal have none), the type, the state, the channel and the structured reference, so that the module that asked for the quote finds its own record without a look-up. | C, I | High | WIP |
| `MOV-094` | As a `ClosureParticipant`, the module **MUST** list as obligations every movement of the party that is not final and every debt on a shortfall account. | I | High | WIP |
| `MOV-095` | For staff, `movement.Get` **MUST** return the proofs of the movement in their order: confirmation, instruction, permit or refusal, statement of the gate, statement of the bank or network, and the answer of `watch.GetVerdicts`, each with time, key thumbprint and result. A missing or unreachable one **MUST** be named as missing and never left out. | I, E, F | High | SPEC |
| `MOV-096` | `movement.GetState` **MUST** answer a module only about movements whose quote it asked for, from the primary database, with state, outcome and reason. For a key or quote without a movement it **MUST** answer that there is none and that none can follow, once the quote has ended. | S, I, F | High | WIP |

## 6. Operations

| Operation | Caller | Purpose | Approval |
|---|---|---|---|
| `movement.Quote` | `customer`, `agent`, `merchant`, `business`, `system` | Price and check a planned movement. `system` stands for a module acting under a schedule, mandate or permission (`MOV-053`); no partner calls this module directly | `session` |
| `movement.Submit` | `customer`, `agent`, `merchant`, `business`, `system` | Carry out a quote with the evidence of its confirmation | `session`; `approve` or `approve+` where the quote says so (`MOV-050`) |
| `movement.ApproveWithPin` | `customer`, `agent`, `merchant`, `business`, `system` | Submit with a sealed PIN instead of finished evidence, from USSD with content and `shown` of [proofs](../contracts/proofs.md) §2.5; `identity` has the PIN service open it | `approve` |
| `movement.Get`, `movement.GetByReference` | `customer`, `agent`, `merchant`, `business`, `staff` | State and details, for the parties of the movement (`MOV-090`) | `session`, `permission` |
| `movement.GetState` | `system` (`transfers`, `payments`, `cards`, `lending`, `savings`, `accounts`, `agents`, `merchants`, `business`, `marketplace`, `support`, `migration`) | State, outcome and reason of a movement whose quote the module asked for, by movement, quote or key | `none` |
| `movement.GetMandate` | `system` (`transfers`, `payments`, `lending`, `savings`, `business`) | State of a mandate that the module owns | `none` |
| `movement.GetForCase` | `system` (`support`, `trust`) | Type, amount, time, state, both parties and whether the money went back, for a case or a report of fraud; below the pass of a person only a movement of this person, a receiver only once the money has arrived (W-0037) | `none` |
| `movement.GetForMerchant` | `system` (`merchants`) | A payment to a shop or its refund: merchant, place, amount, fee, tax, state and payer, for the record of the merchant (`MER-050`) | `none` |
| `movement.List` | `customer`, `agent`, `merchant`, `business`, `staff` | Movements of a principal, for staff by one filter of `MOV-092` | `session`, `permission` |
| `movement.Cancel` | `customer`, `agent`, `merchant`, `business`, `staff`, `system` (`trust`) | Stop before sending: the initiator, staff, or `trust` with the emergency stop of the person | `session`, `permission+reason` |
| `movement.DecideApproval` | `customer`, `agent`, `merchant`, `business`, `system` (`business`) | Approve, decline or claim: the second person or the claimant | `approve`, `session` to decline |
| `movement.Resolve` | `staff` | Settle an unknown outcome with evidence | `four-eyes+reason` |
| `movement.Reverse` | `staff` | Undo a completed movement | `four-eyes+reason` |
| `movement.SubmitContainer` | `business`, `system` | Many movements at once | `approve+` |
| `movement.GetContainer` | `business`, `system` | Number and sum of the items by state (`MOV-081`) | `session` |
| `movement.PutMandate` | `system` (`transfers`, `payments`, `savings`, `lending`, `marketplace`) | Take over a mandate with the evidence of its confirmation | `approve` |
| `movement.EndMandate` | `system` (`transfers`, `payments`, `savings`, `lending`, `marketplace`, `trust`) | End a mandate at once | `none` |
| `movement.ReportResult` | `connector`, `system` (`cards`, `savings`, `lending`, `accounts`) | Result of an external system: `confirmed`, `refused`, `unknown`, `captured` (amount, final or not), `released` (amount) | `none` |
| `movement.ReceivePayment` | `connector` | Incoming payment with its signed statement | `none` |
| `movement.ApproveOnlineCard` | `system` (`cards`) | Send the approval of an online card payment with instruction and permit; no posting | `approve` |
| `movement.Replay` | `system` (`movement`) | Applies a proven movement again | `four-eyes+reason` for `system` |

## 7. Events

Every event carries the fields of `MOV-093` in addition to the content below.

| Event | When | Content |
|---|---|---|
| `movement.completed` | Final success | Movement ID, quote ID, movement type, state, channel, structured reference, Type, amounts, parties as IDs, charges, route, parent, relation, shortfall |
| `movement.failed`, `movement.refused` | Final without money moved | Movement ID, quote ID, movement type, state, channel, structured reference, Type, amounts, reason |
| `movement.cancelled`, `movement.expired` | Ended by a person or by time | Movement ID, quote ID, movement type, state, channel, structured reference, Type, amounts, who |
| `movement.awaitingApproval` | Another person must act | Movement ID, quote ID, movement type, state, channel, structured reference, Type, amounts, who may approve, approver ID, deadline |
| `movement.mandateChanged` | A mandate became `active` or `ended`, or was declined by a second person | Mandate ID, party ID, owner module, receiver as a masked text, largest amount, rhythm, state |
| `movement.held` | Waiting for staff | Movement ID, quote ID, movement type, state, channel, structured reference, Type, amounts, reason class |
| `movement.pending` | Outcome not yet final | Movement ID, quote ID, movement type, state, channel, structured reference, Type, route, expected time, whether unknown, whether the notice is due |
| `movement.received` | An incoming payment was credited | Movement ID, quote ID, movement type, state, channel, structured reference, Type, amount, network |
| `movement.linked` | A return, refund or reversal of a movement was completed | Movement ID, quote ID, movement type, state, channel, structured reference, Movement IDs, relation, amount, claim on the receiver |

## 8. Errors

| Code | Reason | When | Customer sees |
|---|---|---|---|
| `WLT-1101` | `TYPE_NOT_AVAILABLE` | Type switched off for this role, channel or endpoint | This service is not available here |
| `WLT-1102` | `QUOTE_EXPIRED` | Quote too old, used, or of someone else | The price has expired. A new one is shown |
| `WLT-1104` | `SAME_ENDPOINT` | Source and destination are the same | Choose another account |
| `WLT-1105` | `SOURCE_NOT_USABLE` | Source blocked, closed or not allowed | This account cannot be used for this payment |
| `WLT-1106` | `DESTINATION_NOT_USABLE` | Receiver cannot receive this payment | This receiver cannot receive this payment |
| `WLT-1107` | `DUPLICATE_SUSPECTED` | Same payment a short time ago, not confirmed | The same payment was made at the time shown. Send again? |
| `WLT-1108` | `NOT_CANCELLABLE` | Already sent or final | The payment has already been sent, with the option of a recall |
| `WLT-1109` | `ILLEGAL_TRANSITION` | A change of state outside §3 | — (fault) |
| `WLT-1110` | `REFUSED_FOR_SAFETY` | Risk or screening refused | This payment could not be made. Contact the bank and give the reference |
| `WLT-1112` | `NETWORK_REFUSED` | The external system refused, with its reason translated | Text for the network's reason |
| `WLT-1113` | `NETWORK_UNAVAILABLE` | No route available before sending | The network is not available. Nothing was charged |
| `WLT-1114` | `APPROVAL_INVALID` | Wrong person, device, method, content or used before | The approval did not work. Please approve again |
| `WLT-1115` | `NOT_REVERSIBLE` | Type or time does not allow it, or the money is gone | — (staff) |
| `WLT-1116` | `AMOUNT_OUT_OF_RANGE` | Below the minimum or above the maximum of the type | The allowed range |
| `WLT-1117` | `REFUND_EXCEEDS_PAYMENT` | More than the rest of the original | The largest possible refund |
| `WLT-1118` | `DEFINITION_INVALID` | A definition failed its checks | — (configuration) |
| `WLT-1120` | `PERMIT_REFUSED` | The guard did not permit the payment to leave | This payment could not be sent. Nothing was charged. Contact the bank and give the reference |
| `WLT-1121` | `MANDATE_NOT_VALID` | The mandate has ended, belongs to another module, or the execution does not fit it | This standing order is no longer valid. Set it up again |
| `WLT-1122` | `NOT_FOR_HELPER` | The acting person may not pay this payee, this type or this amount for the other person | This payment is not part of what you may do for this person |
| `WLT-1119` | `EVIDENCE_MISSING` | Resolving without proof from the external system | — (staff) |

## 9. Settings

| Key | Default | Bounds | Set by | Change |
|---|---|---|---|---|
| `movement.quoteLifetime` | 2 min | 30 s–15 min | Institution | Live |
| `movement.duplicateWindow` | 10 min | 0–24 h | Institution | Live |
| `movement.submitWait` | 5 s | 1–20 s | Institution | Live |
| `movement.approvalRules` | §5.7 with `approve` for every payment to others, `approve+` above the country's threshold | not below the definition | Country, Institution | Four-eyes |
| `movement.approvalLifetime` | 24 h; `claim_transfer`: `transfer.claimLifetime`; company payments: `business.approvalLifetime` | 5 min–30 d | Institution, by type | Live |
| `movement.sendWindow` | 15 min; instant networks 2 min; files with a cut-off time: the cut-off | 30 s–24 h | Institution, by exit | Four-eyes |
| `movement.enquirySchedule` | 5 s, 15 s, 1 min, 5 min, 15 min, then every 30 min | first ≤ 60 s | Institution, by network | Live |
| `movement.unknownAlertAge` | 15 min | 1 min–24 h | Institution, by network | Live |
| `movement.pendingNoticeAge` | 60 s | 10 s–1 h | Institution | Live |

Route rules, switched-off types and restrictions by role or channel are configuration documents of the kinds `routes`, `features` and `products` ([configuration](configuration.md#15-kinds-of-documents)), not settings of this module.

## 10. Permissions

| Permission | Allows | Operations |
|---|---|---|
| `wallet.movement.view` | Find and read movements | `movement.Get`, `GetByReference`, `List` |
| `wallet.movement.cancel` | Cancel before sending, with a reason | `movement.Cancel` |
| `wallet.movement.resolve` | Prepare or approve the outcome of an unknown movement | `movement.Resolve` |
| `wallet.movement.reverse` | Prepare or approve a reversal | `movement.Reverse` |

## 11. App pages

None of its own. The service plugins use three shared components, delivered once in `wallet/plugins/_shared/`:

| Component | Purpose | Special states |
|---|---|---|
| Review sheet | Amount, payee, charges, total, rate, arrival, warnings. The button opens the confirmation of the platform with finger, face or PIN, which shows the content again, line by line | Quote expired (new price shown), limit reached, name differs, possible duplicate |
| Progress and result | From "Sending" to the final state, with the reference and next steps | Pending with time, will be sent shortly (with "Cancel"), being reviewed, failed with reason, connection lost |
| Movement details | History, charges, links, receipt, "Report a problem", "Send again" | Returned, refunded, reversed |

## 12. Portal pages

Movement search, movement detail (with confirmation, instruction, permit or refusal, statements and the verdict of the watch), unknown outcomes, reversals: [operations portal](../ui/operations-portal.md).

## 13. Acceptance examples

| ID | Given | When | Then |
|---|---|---|---|
| `MOV-002/a` | A quote with a fee of ETB 5.00, valid for 2 min | The fee schedule changes to ETB 6.00 and the customer submits after 1 min | The customer pays ETB 5.00 |
| `MOV-011/a` | A transfer was completed 200 days ago | The app sends the same key again | The completed movement is returned; no money moves |
| `MOV-013/a` | A transfer above both the daily limit and the balance | It is submitted | The reason is the limit, and no risk check with an effect has run |
| `MOV-015/a` | An internal transfer | The process is killed at each of its step boundaries in turn | Every time, the restarted system ends with one journal and one `completed`, or with none and `refused` or `failed` |
| `MOV-023/a` | A network simulator that accepts the request and never answers | A transfer is sent | State `pending`, outcome `unknown`, hold active; no second request leaves; the customer sees "Pending" with a time |
| `MOV-024/a` | The same transfer | The third enquiry answers "completed" | One capture, one journal, `completed`; the message to the customer is sent once |
| `MOV-026/a` | A movement that is `failed` after a clear refusal | The network later reports success | The movement stays `failed`, an exception is opened, staff are alerted |
| `MOV-030/a` | An incoming payment reported three times, twice as callback and once in the statement | All three arrive | One movement, one credit |
| `MOV-041/a` | A movement in `authorised` | Cancel and send are started in the same millisecond, 10,000 times | In each run either the request left and cancel answered `WLT-1108`, or no request left and the state is `cancelled` |
| `MOV-105/a` | An insurance premium of ETB 300 with `service_step`; the insurer has not answered for 20 min | The customer looks at the payment and tries to cancel | "In progress, ETB 300 reserved"; the cancellation goes to `savings`, which enquires first; nothing is booked |
| `MOV-103/a` | A card payment cleared at ETB 80.00 while the wallet has ETB 50.00 | The capture is reported | ETB 50.00 is taken from the wallet, ETB 30.00 stands on `1320`, and the event names both parts |
| `MOV-102/a` | A claim transfer in its last second | Claim and end of lifetime are started in the same millisecond, 10,000 times | Every run ends with either one claimed journal or one mirrored reserve journal, never both |
| `MOV-043/a` | A wrong transfer of ETB 500, of which the receiver has ETB 120 left | Staff start a reversal | The system offers ETB 120 now and a block for ETB 380; no balance is negative |
| `MOV-058/a` | A taken-over service has shown a customer a false page and got a confirmation for a weekly payment | The mandate becomes `active` | The customer reads on all phones "New standing payment: up to ETB 500 each week to …" with the way to end it, although the service says nothing |
| `MOV-051/a` | An approval signed for ETB 100 to payee A | A submission uses it with a quote for payee B | `WLT-1114`, a security event, no money moves |
| `MOV-070/a` | A definition in which the tax line is missing | It is loaded | `WLT-1118` naming the amounts for which it does not balance |
| `MOV-080/a` | A container of 1,000 items confirmed by its root | One account number is changed afterwards | The path of this item no longer leads to the root; it is refused with `WLT-1114`, the other 999 are executed |
| `MOV-034/a` | A taken-over service calls `movement.ReceivePayment` for ETB 50,000 without a statement | The engine checks | Refused, nothing is booked, the watch gets a signal |
| `MOV-112/a` | An intruder in the engine changed the destination after the confirmation | The guard answers `CONTENT_DIFFERS` | The movement is `failed` with `WLT-1120`, the hold is released, the exit is stopped by the watch |
| `MOV-113/a` | The guard is off for 90 s while 50 payments to other banks are submitted | It returns | All 50 are sent once; in the meantime each customer saw "will be sent shortly"; three cancelled and got their money back at once |
| `MOV-118/a` | 1,000 movements of all states with their proofs, and 10 without | They are replayed into an empty cell, twice | The 1,000 exist once with their old references and states; the 10 do not exist |
| `MOV-120/a` | An intruder holds the database role of the engine | It records "paid" for a waiting transfer, once without and once with the statement of another transfer | Both are refused; nothing is booked; a signal exists |

## 14. Decisions taken here

| Decision | Reason | How to change it |
|---|---|---|
| The stored code of a charge that is a tax starts with `tax:`; answers show the name alone. A booking whose taxes by name do not add up to the tax of the movement books nothing | Each tax has its own account, also after the rules have changed since the quote | A column of its own |
| An adult who pays for another adult acts as the payer's customer: prices, limits and messages are those of the payer, sign-in, phone and approval those of the acting person. The content names the payer in `for` and by name in the row `from`. What the relation allows is asked of `parties` before the quote and again before the payment, outside every transaction; without an answer nothing is paid | `PTY-123`, `PTY-125`, `PTY-126` | A rule of `parties` §15.1 |
| The sum of a month is counted in the transaction that stores the movement, under a lock of the relation, with the charges, and by the month of the institution's business day. Nothing is counted back by hand: a movement that ended without money no longer counts, a return does not give the room back. A movement of such an offer without its entry is refused at the end of the transaction by the database itself | `PTY-127`; a counter beside the movement can disagree with it after a crash, a sum over the movements cannot | — |
| `movement.completed` names the acting person in `actedBy`; the initiator of a movement is the acting person with the payer in `acting_for` | `PTY-123` | — |
| `movement.Replay` is open to `system` (`movement`): the recovery procedures call it inside the module that holds the movements | Recovery is no module; no other module may replay | Teach the generator the callers of the release line, then name them |
| `movement.Replay` stays refused until a module can show the two signatures and the reason of the recovery procedure: the request layer of a `system` caller carries no `four-eyes+reason`, and no lighter approval is accepted in its place | Failing closed; a replay without two persons could forge history | Let the request layer hand on the signatures of staff with a call of a module |
| `risk` without an answer: the movement is refused for safety, as `MOV-014` allows; no outcome is assumed | Refusing is the stricter reading | — |
| The question to `risk` carries one key made from the movement (`screen_movement`), so a repeat has one effect; it is asked inside the transaction of the movement with a time limit of 2 s | A step stored before the question (`ARC-098`) needs a change of the flow | Store the step before the question |
| `wallet-engine` asks `party.GetMasked` about both owners before the transaction of each quote, submission and second decision; an answer counts 5 s; no answer, another person, a state other than `active` or `level0` refuses. A level counts as the lowest one answered within 15 min | `PTY-061` for the age; 15 min is the longest quote life, so no rise lifts the limits of a quote | Keep the level with the quote |
| In `wallet-engine` every customer counts as resident of the home country | No operation gives `movement` a residence: `party.GetMasked` has none and the register gives `movement` no field of it | Register `residence_country` for `movement` |
| Without `identity`, the PIN service and the guard the program accepts no PIN and no mandate, and movements wait for what has ended; without a source of legal stops no booking passes a wallet | Unknown stays unknown | Give the program their addresses |
|
| A quote is always required, also when there is no fee | One path; the customer always sees what will happen; the approval has something exact to bind to | — |
| The final states are never reopened | Reports, receipts and other systems can rely on them | Decision record |
| An unknown outcome keeps the money reserved, however long it takes | Releasing it could pay twice | — |
| No event broker and no workflow product | PostgreSQL with recorded steps is enough and can be tested completely | [ADR W-0002](../adr/w-0002-modular-monolith-roles.md) |
| A refusal by the guard ends the movement | The person has confirmed one payment; what the guard refuses is either a fault or an attack, and neither gets better by asking again | — |
| The engine carries out `own_transfer` and `p2p_transfer` for a customer in the app only; every other type, caller, channel, amount mode with another received amount, second person, service step, mandate, parent and structured reference is refused with `WLT-1101` or as a malformed request | Refusing what is not built is safer than a part of its rules | Build the rules of the type, then open it |
| A payment between wallets places no hold: the journal is posted in the transaction that authorises it, and the ledger takes the money from what is available | The ledger locks accounts in one order, so a hold and its capture cannot stand in one transaction; nothing can come between them | A change of the ledger that places and captures in one call |
| A submission without the approval of exactly the content of its quote stores nothing and is refused with `WLT-1114`; the content is written again and compared when the movement is authorised | A wrong approval must not use up the quote or the key | — |
| The proof hash of a movement is the hash of the approved content | The request layer hands on no hash of the whole evidence | Hand it on, then store it |
| A second equal payment counts every movement with the same source, destination and amount in the window, also a refused one | Asking once more costs the customer one confirmation; a missed duplicate costs money | Count only movements that moved money |
| A restriction of the receiver of a payment to another person is found when it is posted, not at the quote | Wallets offer no check of a wallet of somebody else | A check of the receiver in wallets |
| A fee rule with a free allowance is refused | Nobody counts the free movements yet, and a guessed count would misprice | A count in pricing |
| A limit that asks to hold a payment, and a screening that does not clear it, refuse it | There is no queue of staff yet | Build `held` |
| A payment between wallets is booked with `WalletProvider.Post` only, after a first part of the engine: standing and approval are checked, the counters of the limits are locked and confirmed and the movement becomes `authorised` before any lock of wallet or ledger; `completed` and its event follow the booking. Only the provider of `native` mode is wired. A second person is waited for before that call | `MOV-015`, `ARC-023`, one way to balances (`WAL-020`) | Make the engine generic over the provider when `connected` mode is built |
| The key of the booking is the ID of the movement. Its type is the movement type, which is also the kind of the journal, and its rule is version 1 of the type; a definition of another version books nothing | The provider names no rule | A rule in `Post` |
| The value date is the business date of the creation, by the zone and the closing time that the program gives the engine. While the ledger has not opened that day nothing is booked and the job takes the movement up again. A movement older than the value date window of the ledger stays `received` and needs a person | The same content at every repeat of a key | — |
| Where all holders had to confirm, the movement keeps the approval of the payer and of each of them (person, approval, hash of the content) and hands them to the provider, also when the job books it: as kept confirmations, which are no approval and which `wallets` believes only from `movement`. Else the payer's confirmation is handed on only by a call that carries their approval of exactly the content; the job and an execution of a mandate hand on none, so a joint wallet is then refused with `WLT-1058` | `wallets.md` §4.1, `WAL-041`; the engine does not make up an approval | — |
| The cause of the authorisation names the proof and, as principal, the module `movement`; the customer stands in the movement and in the causes before | The provider keeps its answers under the calling module | — |
| A refusal of the first part is stored under the key of the booking as `WLT-0005`; the reason stands at the movement | A stored code cannot be turned back into the error of another module | A constructor in `kit/errors` |
| `ApproveWithPin` hands the sealed PIN to a port of the module, which the program fills through `identity`, the only caller of the PIN service; it serves a customer in the app, needs the signature of the phone key in the evidence (`PRF-015`) and the approval of the call as well, and stores nothing while the service does not answer. The page of USSD is refused | Two checks over the same bytes cannot pay more than one does | Build the content of USSD; let `identity` answer the whole check |
| `GetState` answers the module that owns the mandate of a quote, the only quotes that modules make; for an unused key it never says that none can follow. A quote that it has told as ended is closed in the database | The quote of an unused key is not known; a submission under way must not contradict the answer | Record the asker of further quotes |
| `GetMandate` answers the module that owns the mandate, from the primary database. For every other mandate the answer is the same as for an unknown one | An automatic payment starts only while its mandate is in force (`PMT-070`, `TRF-062`); an event can be late | Events alone, if a module keeps the state itself |
| `GetForMerchant` answers `merchants` about payments to shops and their refunds, and about every other movement as about an unknown one. The place is what the quote named, so it is never proof of an amount: `merchants` compares the amount with its own code or link | `MER-050`: amount, place and state come from `movement`; anybody can name a code in a quote | Facts inside the event, which more modules can read |
| A mandate is taken over for a person who confirms for themself; a company, somebody acting for another and a second person are refused. The guard is a port: without its answer the mandate stays `waiting`; an ended one is ended here at once, and the job tells the guard until it answers | `MOV-055`, `MOV-057` | Build company rules |
| An execution is quoted and submitted by the owner of the mandate only, with `own_transfer` or `p2p_transfer`, and counts under the limits of the payer as in the app. One that would need the stronger approval is refused | Nobody is there to give it | — |
| The database counts each execution under the lock of the mandate: one in each period of the rhythm, taken as the shortest it can have (1, 7, 14, 28, 365 days), `once` one ever, `any` without a period; the last day is compared in UTC; `most` is the amount without charges, which are the fee rule's | Never more often than confirmed | A business date and calendar periods in the decision |
| A second person is asked for where the quote carries it with one approver and a rule that is not of `business` (`Directory` says who may decide, and nobody may unless it does), and where the source is a joint wallet with `signing` `all`: then every other holder is named with the quote (rule `wallet.signing_all`, set by `wallets`) and each decides once, from a phone that no other confirmer used; one decline cancels. Both needs at once, a decision of `business`, a claim and a second person for a mandate are refused | Deny by default | Build company rules |
| Holders and `signing` are read again before booking: a named holder who is no holder any more, or a holder who has not approved, ends the movement `refused` with `WLT-1058`; nothing is added to the need afterwards. What all holders confirm is booked only before the end of its content, else it is `expired`. A mandate from a wallet that needs every holder is refused with `WLT-1058` | A change of the wallet makes it refuse, never pass; a new payment is a new confirmation | — |
| The second person signs the content of the quote, so their time ends with its `until`, earlier than `movement.approvalLifetime`; the content has no member `for` because its message has none | Both sign the same bytes; the earlier end is the stricter one | Add the member to the contract, then use the setting |
| Nothing is reserved while a movement waits for the second person; all checks run again, and the ledger refuses what is no longer there | No money is held that the person has not yet been allowed to send | A hold with the approval |
| `Get`, `GetByReference` and `List` answer a customer only; a receiver sees a movement once it is completed; staff are off | A refusal tells of the payer's money; staff need the proofs of `MOV-095` | Build the views |
| A submission that fails after the movement is stored is answered as unknown, with the movement to read | It may still be carried out by the job | — |
| The program that joins the modules reads the owner of a wallet with `party.GetMasked` at every check and keeps nothing: only a party in the state `active` pays or is paid, so a restricted one is not paid either, and after a restart the job goes on with what it finds | `MOV-013` asks for the state of parties; a kept name would leave a restarted program unable to finish | Let a restricted party receive where its restriction allows it |
| `Directory` of that program has database connections of its own | The engine asks it from inside its transaction; one shared pool runs dry under load with every connection waiting for another | Hand the facts to the engine before its transaction |
| Before a movement is authorised or waits for a second person, the engine reads the stream of `identity.WatchEnded` from the position that the database keeps, and the database refuses to authorise a movement of which a confirmer is named there. A blocked or closed person ends it with `WLT-1430`, an ended session with `WLT-1380`, an ended key of the phone with `WLT-1370`; without an answer it stays `received` | `IDN-054`; the codes that `identity` gives for each | — |
| A movement whose confirmation is older than the first reading of the stream stays `received` and needs a person | Nothing can be said of the time before; unknown is never a yes | — |
| The stream names no unblocking: the end of a person counts for every confirmation given before it, so a mandate confirmed before a block executes nothing more after it, also when the access was opened again. An execution of a mandate ends with the person only, never with a session or a phone | The stricter reading; a new mandate is a new confirmation | A stream that names an opened access |
| `bank_transfer_out`, `instant_out`, `bill_payment`, `airtime_purchase` and `prepaid_purchase` are carried out for a customer in the app, to an account that the vault gives for that customer; a second person, a joint wallet that needs every holder, a PIN submission, a mandate and every module are refused for them. Without the payee vault, the settings of sending and a clear screening of the payee nothing is quoted or authorised | Each of these needs rules that are not built | Build and open one by one |
| The hold is placed in the transaction that authorises. Before anything leaves, the request is recorded with connector, instruction, permit and key and the movement is `dispatched`; the engine sends once and never again, also after a stop, after which only enquiries follow. A request that was recorded but never arrived ends by the proof of "not known" | Nothing can leave twice; a lost sending costs the customer a new payment, never money | — |
| Before sending the engine reads what has ended, reads the payee again and screens again. If the payee differs from the confirmed content, or nothing clear comes, nothing leaves and the movement stays `authorised` with its hold and an entry for the staff. It can be cancelled. An authorised movement whose permit never comes keeps its hold | Unknown is never a yes | Build `Cancel` and the end of the time for sending |
| One verdict is stored for a request, the first clear one; a final state of a movement that left rests on it, by a trigger. "Not known" counts from an enquiry only, `not_found_after` after the later of sending and `not_after`, within `kept_for`, and never after an acceptance. A "not known" names no amount | `connectors.md` §6 | — |
| A hold of a movement ends by a capture or a release only. After `deadline_at` without a verdict the job prolongs it by the time of the deadline again, counted from the deadline, and makes an entry for the staff | `MOV-029`; the hold never ends by time | — |
| Unknown outcomes, passed deadlines, contradictions and answers of another request are kept in `movement.alert`, a contradiction also with its answer. It is offered to `settlement` through a port until taken, at least once, and the port opens one exception for each movement. No operation reads the queue of unknown outcomes yet | No staff views are built; a call that leaves the transaction can only be repeated | Build the queue and fill the port with `settlement` |
| `movement.Resolve` needs two persons, a reason, the age `movement.unknownAlertAge` and, behind its first reference, a statement or line of the connector for exactly this request with this result. It stores the verdict and answers the movement as it stands; the job books it at once, so the answer is not yet in the final state | One way of booking, through the provider and outside the transaction of the call | Let the provider book in the transaction of a caller |
| `movement.ReportResult` believes a connector only with its own genuine statement for the recorded request. A module reports on its services through its handle only | Deny by default | With the card and claim types |
| The account of `bill_payment`, `airtime_purchase` and `prepaid_purchase` is a saved one, given by the payee port of the vault for that customer only: a telephone number for airtime, a biller and a customer number for the others. Without that port method the types are refused | A wrong form would be signed under a wrong label | Fill the port with the vault |
| The discount D of airtime is a setting, at least 0 and below the whole, rounded half to even once, fixed with the quote; without the setting airtime is refused, and it takes no fee | The person sees and the books take what was agreed at the quote | — |
| The reference of the external system for a `prepaid_purchase` is not kept, in no record and no event | It may be the token, which is personal data of the payer; reconciliation then matches by the request key | Keep and show the token when a place for the personal data of the payer is agreed |
| What may still fail keeps its counters of the limits reserved until its end; `failed`, `cancelled`, `expired` and `refused` give them back once in the transaction of the end, an unknown outcome gives nothing back. The database refuses a transaction after which state, reservation and hold do not agree | A payment that was not made must not count, and one that may have been made must | — |
| `movement.Cancel` is carried out for the customer who started the movement, in the app; a cancelled one is answered as cancelled again, `received` is refused with `WLT-1108`, no recall is offered; staff and `trust` answer as not built | The reason of staff and the stop order of `trust` have no check yet | Build both; offer a recall with the networks that have one |
| Captures of any type but a service or `card_withdrawal` with a code, and clearings that end a hold on a card stay refused | Not built | With the holds of `cards` |
| A module that hands on the pass of a customer gets the offer that this customer would get in the app, with the same checks; without a pass it needs a mandate. Submitting stays with the customer | An offer changes nothing, and only the customer confirms it. Otherwise no product module could ask for one over the network | `Customer::behind` |
| `savings_contribution` and `savings_withdrawal` start only when `savings` asks; a pot is no wallet of a customer for any other type, so no transfer takes money past the lock of a goal. The content shows the number of the pot and the name of its owner | `savings` alone knows whether a goal is locked | The name of the goal in the content |
| `card_payment`, `dispute_credit`, `dispute_credit_back` and `chargeback` are asked for by `cards`, `debt_recovery` by `cards` and `settlement`, each between the accounts of its row in §15 only; the database holds the same table. They carry no charges and count against no limit. A clearing and a chargeback need the genuine statement of the connector with this type and amount, one movement for each reference, compared without case; the others need a rule with the code of the type | [proofs](../contracts/proofs.md) §13.2: nothing is taken on the word of a module | — |
| What a payer lacks is found when the movement is booked, in one transaction with its journal: every earlier payer is empty up to what is held or kept as its minimum, or the database refuses and it is drawn again, five times. `1320` and `1330` have one account for each owner, which is never below zero | A debt that was not needed would take money twice | — |
| `debt_recovery` takes the least of what is asked, what is owed and what is free; with nothing to take it is refused with the amount zero. A merchant pays its debt from `2210` only | `MOV-104`: never below what the merchant holds; reserve and wallet stay for new chargebacks | — |
| All chargebacks and credits of one original, together with what was given back in other ways, stay within its amount. A chargeback of a payment that was credited names the credit and ends it on `1330`; the holder gets nothing twice | `MOV-044` | — |
| `movement.pending` is written when a payment becomes `pending` and once more, with `noticeDue`, when it has waited longer than `movement.pendingNoticeAge` since it left. Only the second causes the message | Other modules must know the movement at once; a customer whose payment ends in seconds is not alarmed (`MOV-091`) | — |
| Closing a customer: the engine lists every movement that is not final and every debt on `1320` of the person, also as a merchant. It has nothing to end, so `Close` only refuses with `WLT-1108` while anything is listed | `MOV-094`; the records stay | — |
| The part of the engine program that reads statements answers nothing for clearings and chargebacks yet, so both are refused there | Deny by default | Its method `stated` |
| `claim_transfer`: the destination is a saved payee of the kind `alias` with a phone number; the claimant sends `claim` with their own wallet and an approval of the act `payment_claim` over the movement ID, the amount, their wallet and name, charges zero, valid until the claim ends | [proofs](../contracts/proofs.md) has the act, this names its values | — |
| Who the claimant is says the port of `transfers`, asked inside the claim; without the port there is no such type. The charges stay with the institution only where the fee rule gives nothing back; the limits of the sender are freed at an end without a claim | Deny by default | — |
| The limits of the claimant's wallet, with its largest balance, are checked at the claim and not counted: two claims of one person at the same moment are each checked alone | The reservation of the limits has no receiver | Count the receiving side at the claim |
| Only the handle of a module (`accounts`, `cards`, `lending`, `savings`, made once each) asks for a quote with `service_step`; the person submits it, and only that module reports through the same handle. What a module may charge for, with the name shown, the lifetime and the most captures, comes from a register; without a row there is no such quote | The engine takes no module and no payee from a request | — |
| `card_withdrawal` with a code starts only when `cards` asks with `service_step`, for the partner whose machines give the cash. The customer confirms amount, charges, total and the end of the order; what `cards` reports as given is captured, and the rest is freed. With a card it stays refused | The customer is not at a terminal of ours, so the order itself is confirmed (`CRD-080`) | — |
| `fee` stays refused: [proofs](../contracts/proofs.md) has no `act` for it and gives it the proof class `rule`, while `ACC-056` and `CRD-013` show it before approval | A person cannot sign what has no act | Give `fee` an act and the class `person`, or book it by rule |
| A capture names a part of the amount. The charges follow in proportion, rounded down, and the last part completes them; the movement completed in part shows the captured amount and its charges. Limits keep the whole amount counted | Never more than approved, and no way to lose a charge by splitting | — |
| A claim asks the same of the sender as a booking does: it is refused once their access, session or key has ended, and the money comes back at the end of the lifetime | The stricter reading of `IDN-054` | Decide which end of the sender stops a claim |
| `fx_conversion`: the margin line is the margin share of the given amount rounded down, what arrives is the rate (margin in it, rounded down) times the amount rounded down; no charges; only `send`; the quote ends no later than the rate. Submitting with a PIN is not built and is refused | Never in favour of repeated small amounts | Show the margin in money (`PRL-020`): content and quote have no row for it |
| `account_transfer` stays refused | Who may debit a linked account is an access right | Name the port that says who may debit |
| `released` is of the whole rest only; `movement.cancelled` of a released service names the payer as who ended it, also when the module released on its own | The event has no member for a module | An event member for the module |
| A service is never `failed` or `expired` once reserved, and a payment from a joint wallet or with a second person is refused | No rule says how these end a service | — |
| An incoming payment with other facts under a known reference of its connector (compared without case) is kept, opens a case and is answered `IllegalTransition` | One reference is one movement; a second booking is never safe | Change `movement.receive_payment` |
| Money that cannot be credited is rejected where the network allows it, else held on `2900` with the movement `held` and no event; screening that does not answer, or refuses, always holds it there | Money that has arrived is in the books, and nobody can use it | A decision operation, which is not built |
| A receiver whose limits cannot be checked (type switched off) cannot be credited | What is not known is refused | Give the type its rules |
| A `return` is credited only for a completed movement that the same connector sent under the given reference, to its source, in the currency that left, and in all not above what left; anything else is rejected where the network allows it, else held in `2900` | What cannot be linked is not known | — |
| A `return` passes the same screening, block and limit checks as other money received; a closed source wallet sends it to `2600` | Stricter than crediting unchecked | Exempt returns from receive limits |
| A `return` gives back the amount that the network gives back and no charges; the sum row counts what is credited or unclaimed | No fee rule for giving charges back exists | A fee rule in `pricing-limits` |
| A `merchant_payment` is booked only where the merchant pays fee and tax out of the amount; any other fee rule is refused | The row of §15.4 takes F and T from the amount | A row of §15.4 for a fee of the payer |
| A refund takes at most what the merchant got (amount less charges) and gives no charges back; it takes its part of the sum row when it is stored, and frees it when it ends without a booking | Never above what the receiver got (`MOV-044`); no fee rule for giving charges back exists | A fee rule in `pricing-limits` |
| Only the person who is the merchant refunds, from the merchant wallet, and names no destination; cashiers with the right `refund` are refused | Who may act for a merchant is an access right that is not decided here | The right `refund` of `MER-061` |
| A refund takes the unsettled money `2210` first and the merchant wallet for the rest, in one journal, whatever account the port names; an outbound refund is not built | §15.4 | — |
| The wallet that the port names is used only if `wallets` calls it of the kind `merchant`; a refund reads its balance without asking for a holder | No person holds a merchant wallet in `wallets`; `merchants` says who the merchant is | Holders on merchant wallets |
| A reversal of the whole with all charges is the mirror of the one journal; every other one is a new journal of kind `partial_reversal` on the opposite sides, without the ledger's `reverses`; its movement has `received` = `amount` + charges given back, with no fee or tax | `LED-022` reverses only whole; the kind `reversal` is kept for the ledger's mirrors | A partial reversal in the ledger |
| `rest` with `CLAIM` takes back what the receiver still has and names the rest as `claim` in `movement.linked`; `support` keeps it as a case without a booking, one for each original. Where nothing is left, the reversal is refused with the possible part 0, and no claim begins. `rest` with `BLOCK` is refused (`MOV-043`) | W-0037, Q-11; a movement over nothing does not exist; no port blocks money to come | The port that blocks; a claim without a movement |
| What a fee rule gives back is kept with the quote; a movement with charges and without it is not reversed; a refund still gives no charges back | What is not known is refused; the refund part is not built | Refunds read the kept rule |
| The time of refunds is `merchant.refundPeriod` from the settings; without it there are no refunds; the refusal is the general one of the type | A time limit is never assumed | A code of `merchants` for `MER-062` |
| The port `Merchants` is asked at the quote and again before the booking; no answer, another merchant, not active, or another account or wallet refuses | No answer is no | — |
| A mandate whose payee is a saved account outside of the payer carries only `network_debit` for `payments` and only `bank_transfer_out` or `instant_out` for `transfers`; no other module gets one, and a mandate for a wallet carries nothing out. The database holds the same rule. A bank account as source of a debit is refused | A mandate names no type, so its module and the kind of its payee bind it | A type in the mandate terms |
| The `structured_reference` of a `network_debit` pays at most once, across all mandates, also when that movement failed | A new mandate must not pay the same debit again | Free it after a failure |
| The approval rules, what is barred and `movement.submitWait` are mandatory parts of the rules of a type (`Rules`). A rule names amount, known payee, channel and hint; it applies where all that it names fits. `session` and `approve` leave the definition's minimum, every other word, also an unreadable one, asks for `approve+`, as does a threshold in another currency. A payee is known where this source has completed a payment to it | A program that forgets a rule does not build; a rule never lowers, and nothing unknown lowers either | — |
| Restrictions and the level are asked again at the booking: a restriction or a level above the quote's ends the movement `refused`. Restrictions and rules are not asked for money received | The person confirms anew | Decide restrictions for incoming money |
| The staff queue of `MOV-063` is: state `held`, or `dispatched`/`pending` with the alarm `unknown`. The daily check lists everything else that is not final, also what waits for a person, and raises `stranded`; the job says up to which time of creation | Any other state is not looked at by staff | Say which waits are a queue |
| The engine takes every time from its clock; the database takes its own for the end of ledger holds and its history columns | A hold is judged where it is kept | — |
| Only a quote of money that leaves asks the calendar (`Configuration::execution_day`), and it asks for the network of the route that the rules choose (`Route::network`); no answer or a past day refuses it (`NetworkUnavailable`). Between wallets nothing has a cut-off | `W-0027` no. 15; never a guessed date | Name the network in the route rules |
| Money received that is decided and not booked, as after a crash, is booked by the job from what is stored, without another report. Everything that may have changed is asked again, what cannot be credited is set aside and never sent back, and a booking counts only for the decision that stands | A network that reports a payment once would leave the money in the air (`MOV-031`, `MOV-061`) | Keep the whole statement |
| After `movement.submitWait` the request leaves the work as at any stop, and the recovery job carries it on | Nothing is lost, and the answer is not held | Run it on a task of its own |
| A refund of a charged payment: the merchant gives the amount; the charge accounts give back what the fee rule of the payment says, shown as `received`, never more than is left; a quote that no longer fits is refused as expired | Order money-16 | Order money-16 |
| Once the reserve journal of a claim is posted, a session or a key of the sender that has ended holds no claim back; only their block as a person does, and the money then waits and ends as always. For the claimant all three count, from the moment the money was sent | The sender's act is carried out; the claimant acts now | — |
| A claim judges and counts the limits of the claimant in its transaction, under an ID of its own. The counters of two persons cannot be locked one after the other, so the sender's reservation, which counts the same, is confirmed right after the booking, or by the job; the database lets a claimed movement be `completed` with a reserved counter only until then | No limit is passed and no lock order broken | A call of pricing that locks both |
| The quote of an exchange shows its margin as a charge line `margin` of the source, which is part of the amount and adds nothing to the total; the confirmed content keeps its rows | `PRL-020`; the rows of the act are fixed by the contract | — |
| The database computes the amounts of an exchange again from the newest usable rate of the pair and the margin in parts of a million that the engine names, with its own table of decimals that a test compares with the money library | The role cannot quote more than the stored rate gives; the margin itself is a rule of configuration that the database does not hold | Read the margin from a register of the database |
| An exchange is booked only while the pair still has a usable rate: a pair stopped since the quote books nothing | A stop only refuses; the stricter reading of `PRL-021` | Book quoted rates through a stop |
| `remit_out` is carried out like money sent out, for a customer in the app: the quote exchanges into the currency in which the vault says the receiver is paid, the partner is asked for and must confirm exactly that amount and currency, the amounts of the routes are read in that currency, and one capture books both currencies. A receiver now paid in another currency, or a stopped pair, sends nothing. Country, method, purpose and source of funds stay with `transfers` | One movement; what was confirmed is what leaves | — |
| A container is kept only whole: every item is the one of its number and leads to the root, and number and sum are the confirmed ones. Each item is checked against the root again when it is taken, so one changed afterwards is refused alone (`MOV-080/a`) | A sum that only the root hides would let a smaller total be confirmed than the items take | Keep what leads to the root and refuse the rest at the start |
| Only `business` submits a container or decides about a mandate of a company. It says how many persons the rule asks; the engine checks every confirmation again through `identity`, counts each person and each key once, wants the same bytes from all, and asks the directory whether each may confirm for this company. One person alone is enough only if the directory says so for them | A module that was taken over cannot lower a need by itself (`MOV-054`, `MOV-056`) | Trust the count of `business` |
| The content of a mandate or a container of a company names the company in `for`. Everything in it is written by the engine; only the name of the file and the end of the confirmation are taken from what the persons were shown | What is signed is what is paid (`MOV-080`) | Take the content as `business` sends it |
| A person of the company who has ended holds back the executions of its mandate; for the items of a container their key counts too | A mandate outlives a phone, a file does not | Count neither |
| The container is one movement of the type `bulk_payment` without a journal, a fee or an event. It stays `authorised` while its items are paid, and ends `completed` when all are final, or `cancelled` if it was stopped before one began. Every item is a movement of its own with its own fees, limits and events | The items move the money (`MOV-081`) | Book the total first |
| An item is quoted when its turn comes. If the receiver has another number or name by then than the leaf says, it is refused with `WLT-1114`; an item refused before it has a movement keeps its reason in the container | The company has confirmed who is paid | Pay the number alone |
| A person of the company stops a container with `movement.Cancel` on its movement: what waits is never sent, what has begun goes on (`BUS-045`) | One way to stop a payment | An operation of its own |
| Whoever is asked to decide reads a movement that waits: with `movement.Get`, which then has the content to confirm, and with `to_decide` in `movement.List`, which goes with no other filter. A second person, each other holder of a joint wallet, and the holder of the number of a claim see it, without what is the payer's alone; before and after it does not exist for them | `W-0027` no. 7; nobody confirms what they cannot read (`MOV-052`, `TRF-024`) | Send the content with the message |
| A movement at the counter of an outlet carries the outlet with its number and name and the agent: `cash_in`, `cash_out` and `float_transfer` only for `agents`, bills, prepaid and airtime only for `payments`, `claim_transfer` only for `transfers`. The float must be the one of exactly this outlet, and the movement is the agent's, with the person who stood there as `actor`. Nothing else ever takes or fills a float, a return apart | `AGT-050`, `AGT-060`, `AGT-081`, `AGT-082`; deny by default | Another module in the list of `counter.rs` |
| The limits of a float are those of its agent, which the program names; without them nothing is quoted at a counter | `AGT-071` | — |
| A charge says whether it is a tax; the margin of an exchange is none | Whoever serves shows fee and tax apart (`AGT-070`) | — |
| Definitions are checked with their examples when they are read; one that does not balance, or whose example gives other amounts, is refused with `WLT-1118`, and only checked ones are used | A wrong definition moves money wrongly for everybody (`MOV-070`, `MOV-110`) | Check in the build only |
| The quote names the warnings `possible_duplicate`, `new_payee`, `next_business_day` and the hint of `risk`; a name that does not match is a warning of the module that checked it | The engine compares no names (`TRF-011`) | — |
| The structured reference has letters, digits, `/` and `-`, at most 35 characters, is kept with the quote and goes into every event and answer of its movement | The longest that the networks carry; free text would let personal data in | Free text |
| The state of a mandate changes only in a transaction that also writes `movement.mandateChanged` with this state; a deferred trigger of the database holds it | `MOV-058`: a module that was taken over cannot start a mandate silently | Trust the code |
| A partial reversal is a new linked journal, never above the original; charges go back as the fee rule says. What is gone is named as `rest`; a person with `wallet.wallet.restrict` blocks it with `wallet.SetRestriction`. `BLOCK` is refused with `WLT-1115` before money moves; `CLAIM` opens a case of `support` | Finance may not block a wallet | The reversal blocks by itself |
| The types of §15 that no build starts are definitions of their own list, one for each journal the table gives them, checked like the others with an example; the engine and `configuration` look only at the types that are started, so a designed one is refused | `MOV-072` without a type that half works | The module that builds the flow moves its type to the started ones |
| `account_transfer` books F and T from the transit account `1200`: the core takes them from the bank account with the amount, and its statement clears them as with `bank_transfer_in` | The source pays the charges, and it is no wallet | Charge a wallet of the customer |

## 15. Movement types

The permitted proof classes and the exit of each type stand in [proofs](../contracts/proofs.md) §13.2.

Amount names: A amount, F fee, T tax on the fee, C commission, W tax kept back from a commission, D discount, M margin, P principal, I interest, R refund. "Dr" debit, "Cr" credit; codes from the [chart of accounts](ledger.md#15-default-chart-of-accounts). Where the source pays the fee, `total = A + F + T`.

`2000` stands for the wallet of the party: `2300` for a company, `2200` for a merchant, `2100` for an agent where the type allows it. A commission line reads Dr 5000 C · Cr 2110 (C − W) · Cr 2500 W. Types marked ° have the shortfall account `1320`. Types marked ‡ can wait for a service (`service_step`).

### 15.1 Between wallets

| Type | Flow | From → to | Journal when completed | Defined with |
|---|---|---|---|---|
| `own_transfer` | internal | own wallet → own wallet or pot | Dr 2000 A · Cr 2000 A | transfers |
| `p2p_transfer` | internal | customer → customer | Dr 2000 total · Cr 2000 A · Cr 4000 F · Cr 2500 T | transfers |
| `claim_transfer` | two_step | customer, or an agent for a sender without a wallet → phone number without a wallet | Reserve: Dr 2000 or 2100 total · Cr 2050 A · Cr 4000 F · Cr 2500 T. Claimed: Dr 2050 A · Cr 2000 A | transfers |
| `fx_conversion` | internal | own wallet → own wallet in another currency | Dr 2000 A · Cr 1400 (A − M) · Cr 4100 M; Dr 1400 received · Cr 2000 received | transfers |
| `fee` ‡ | internal | wallet → institution | Dr 2000 total · Cr 4000 F · Cr 2500 T | pricing-limits |
| `debt_recovery` | internal | wallet, float or unsettled money → institution | Dr 2000, 2100, 2200 or 2210 A · Cr 1320 A | cards |
| `currency_replacement` | internal | wallet in the old → wallet in the new currency, at the rate of the law | Dr 2000 old · Cr 1400 old; Dr 1400 new · Cr 2000 new; what remains of the rounding goes from 1400 to 5400 | wallets |
| `dormancy_transfer` | internal | wallet ↔ unclaimed money | Dr 2000 A · Cr 2600 A, and back | wallets |

### 15.2 To and from other institutions

| Type | Flow | From → to | Journal when completed | Defined with |
|---|---|---|---|---|
| `bank_transfer_out` | outbound | wallet → bank account | Dr 2000 total · Cr 2400 A · Cr 4000 F · Cr 2500 T | transfers |
| `bank_transfer_in` | inbound | linked bank account → wallet | Dr 1200 A · Cr 2000 A; settled: Dr 1000 A · Cr 1200 A | accounts |
| `instant_out` | outbound | wallet → account or shop on the instant network | as `bank_transfer_out`, network account | transfers |
| `instant_in` | inbound | instant network → wallet | Dr 1100 A · Cr 2000 A | transfers |
| `account_transfer` | outbound | bank account → any bank account, executed by the core | None in the ledger except F and T | transfers |
| `remit_out` | outbound | wallet → person abroad | Dr 2000 total · Cr 1400 (A − M) · Cr 4100 M · Cr 4000 F · Cr 2500 T; Dr 1400 received · Cr 2420 received | transfers |
| `remit_in` | inbound | partner abroad → wallet | Dr 1120 A · Cr 2000 A | transfers |
| `network_debit` | outbound | wallet or bank account → payee who charges it through a network | as `bank_transfer_out`, network account | payments |
| `debit_collect` | inbound | account at another institution → company, shop or lender of the institution | Dr 1100 A · Cr 2210 A until the money is final for the network; then as `merchant_payment_in` or to the wallet of the company | business, merchants, lending |
| `return` | inbound | network → original source | Dr 2400 or 1100 A · Cr 2000 A | movement |

### 15.3 Cash and agents

| Type | Flow | From → to | Journal when completed | Defined with |
|---|---|---|---|---|
| `cash_in` | internal | cash at agent → customer | Dr 2100 A · Cr 2000 A; commission | agents |
| `cash_out` | internal | customer → cash at agent | Dr 2000 total · Cr 2100 A · Cr 4000 F · Cr 2500 T; commission | agents |
| `float_topup` | inbound | agent's deposit at the bank → float | Dr 1000 A · Cr 2100 A | agents |
| `float_withdrawal` | outbound | float → agent's bank account | Dr 2100 total · Cr 2400 A · Cr 4000 F · Cr 2500 T | agents |
| `float_transfer` | internal | float → float | Dr 2100 A · Cr 2100 A | agents |
| `commission_credit` | internal | institution → agent or partner, for work without a movement, such as a registration | Commission line | agents |
| `commission_payout` | internal | commission → float or wallet | Dr 2110 C · Cr 2100 or 2000 C | agents |

### 15.4 Bills, shops and partners

| Type | Flow | From → to | Journal when completed | Defined with |
|---|---|---|---|---|
| `bill_payment` | outbound | wallet → biller | Dr 2000 total · Cr 2410 A · Cr 4000 F · Cr 2500 T | payments |
| `airtime_purchase` | outbound | wallet → mobile operator | Dr 2000 A · Cr 2410 (A − D) · Cr 4000 D | payments |
| `prepaid_purchase` | outbound | wallet → supplier, returns a token | as `bill_payment` | payments |
| `merchant_payment` | internal | customer → merchant | Dr 2000 A · Cr 2200 or 2210 (A − F − T) · Cr 4000 F · Cr 2500 T | merchants |
| `merchant_payment_in` | inbound | card or instant network → merchant | Dr 1110 or 1100 A · Cr 2200 or 2210 (A − F − T) · Cr 4000 F · Cr 2500 T | merchants |
| `refund` | internal or outbound | merchant → payer | Dr 2210, then 2200 R · Cr 2000 R, or Cr 2400 or 1110 R where the payer used another network; charges as the fee rule says | merchants |
| `settlement_payout` | internal or outbound | unsettled → merchant wallet or bank account | Dr 2210 A · Cr 2200 or 2400 A | settlement |
| `partner_payment` ‡ | internal | customer → partner, for example an insurance premium; the money goes to the partner with the settlement | Dr 2000 total · Cr 2420 A · Cr 4000 F · Cr 2500 T | marketplace, savings |
| `partner_payout` | inbound | partner → customer, for example a claim paid by an insurer | Dr 2420 A · Cr 2000 A | marketplace, savings |
| `bulk_payment` | container | — | Items carry the journals | business |

### 15.5 Cards

| Type | Flow | From → to | Journal when completed | Defined with |
|---|---|---|---|---|
| `card_topup` | inbound | card → wallet | Dr 1110 A · Cr 2000 (A − F − T) · Cr 4000 F · Cr 2500 T | cards |
| `card_payment` ° | two_step | wallet → shop, by card | Hold A. Captured: Dr 2000 A · Cr 1110 A | cards |
| `card_withdrawal` ° | two_step | wallet → cash machine | as `card_payment` with F and T | cards |
| `dispute_credit` | internal | institution → holder, while a dispute is open | Dr 1330 A · Cr 2000 A | cards |
| `dispute_credit_back` ° | internal | holder → institution, after a lost dispute | Dr 2000 A · Cr 1330 A | cards |
| `chargeback` ° | inbound | Card scheme or decision → payer | Holder of the institution: Dr 1110 A · Cr 2000 A, or Cr 1330 A where it was credited before. Merchant of the institution: Dr 2210, 2220 or 2200 A · Cr 1110 or 2000 A | cards |

### 15.6 Loans

| Type | Flow | From → to | Journal when completed | Defined with |
|---|---|---|---|---|
| `loan_disbursement` | internal or outbound | institution → borrower, or shop for a purchase | Dr 1300 P · Cr 2000, 2200, 2210 or 2400 (P − F) · Cr 4200 F. Loan kept by a lender outside: Dr 2420 P · Cr 2000 P | lending |
| `loan_repayment` ‡ | internal | borrower or another payer → institution | Dr 2000 total · Cr 1310 interest, costs and penalty · Cr 1300 principal. Loan kept by a lender outside: Dr 2000 total · Cr 2420 total | lending |
| `loan_cancellation` | internal | borrower → institution, within the right to cancel | Dr 2000 (P − F + I) · Dr 4200 F · Cr 1300 P · Cr 1310 I | lending |
| `loan_provision` | internal | institution ↔ allowance, at day-end | Dr 5200 · Cr 1390, or back | lending |
| `loan_writeoff` | internal | loan → loss | Dr 1390 or 5200 · Cr 1300, 1310 | lending |
| `loan_recovery` | internal | borrower → institution, after a write-off | Dr 2000 A · Cr 5200 A | lending |

### 15.7 Savings, interest and loyalty

| Type | Flow | From → to | Journal when completed | Defined with |
|---|---|---|---|---|
| `savings_contribution` | internal | wallet → goal | Dr 2000 A · Cr 2010 A | savings |
| `savings_withdrawal` | internal | goal → wallet | Dr 2010 A · Cr 2000 A | savings |
| `deposit_open` ‡ | internal | wallet → term deposit | Dr 2000 A · Cr 2030 A | savings |
| `deposit_close` | internal | term deposit → wallet | Dr 2030 A · Dr 5500 I · Cr 2000 (A + I − T) · Cr 2500 T | savings |
| `group_contribution` | internal | wallet → group | Dr 2000 A · Cr 2020 A | savings |
| `group_payout` | internal | group → member | Dr 2020 A · Cr 2000 A | savings |
| `interest` | internal | institution ↔ account | Loan: Dr 1310 I · Cr 4200 I; late-payment amount of an Islamic product: Cr 2510. Savings: Dr 5500 I · Cr 2010, 2020 or 2030 (I − T) · Cr 2500 T | lending, savings |
| `promotion_credit` | internal | institution → customer | Dr 5300 A · Cr 2000 A | marketplace |
| `points_earn` | internal | institution → customer, in points | Dr 2710 · Cr 2700 | marketplace |
| `points_redeem` | internal | customer → institution, in points | Dr 2700 · Cr 2710; money part: Dr 5300 · Cr 2000 | marketplace |

### 15.8 The institution

| Type | Flow | From → to | Journal when completed | Defined with |
|---|---|---|---|---|
| `network_settlement` | inbound or outbound | network, biller, partner ↔ bank account | Dr 2400, 2410 or 2420 · Cr 1000, or Dr 1000 · Cr 1100, 1110 or 1120 | settlement |
| `network_cost` | outbound | institution → network, biller or partner | Dr 5100 · Cr 2400, 2410, 2420, 1110 or 1000 | settlement |
| `income_withdrawal` | outbound | safeguarded account → own account of the institution | Dr 3000 A · Cr 1000 A, at most the own money the proof shows | settlement |
| `reversal` | internal | receiver → sender | Mirror of the original journals | movement |
| `adjustment` | internal | any → any | Lines entered by staff from permitted pairs; two people | operations |
| `probe` | internal | technical wallet → technical wallet | Dr 2000 A · Cr 2000 A, marked | operations |
