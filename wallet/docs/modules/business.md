# Business Banking (`BUS`)

A company uses one account together with several people, each with their own rights. This module holds the company account, the users and their rights, the rules that say who must approve what, the approval of single payments and of payment files, suppliers, invoices, collections, the expected cash position and the exports for accounting. Money moves only through `movement`.

| | |
|---|---|
| Module | `business` · prefix `BUS` · risk High |
| Depends on | `movement`, `wallets`, `parties`, `identity`, `transfers`, `payments`, `guard` (rules of companies), `messages`, `configuration` |
| Used by | The business portal, the plugin `business_tools`, company software through the interface of the module, `support`, `operations` |
| Package and schema | `wallet/backend/modules/business`, schema `business` in `core` |
| Errors | `WLT-2150` to `WLT-2199` |

## 1. Scope

**In:** company account, users and rights, approval rules, substitutes, single payments waiting for approval, payment files (suppliers, salaries, refunds, collections), suppliers, invoices and credit notes, collections from many payers, statements and exports, cash position, technical users for company software, closing and change of owner.
**Out:** onboarding of the organisation (`onboarding`), person records and relations (`parties`), sign-in, devices and approval proof (`identity`), life cycle and execution of money (`movement`), fees and limits (`pricing-limits`), payees of private customers (`transfers`), bills (`payments`), shop acceptance (`merchants`), delivery of messages and documents (`messages`).

## 2. Data

No field of this module is marked personal. Names, account numbers, addresses of suppliers, employees and invoice customers are stored in the vault by `parties` through `party.PutExternalAccount`, and free text through `party.PutNote`. This module keeps the reference, a masked display value and a keyed hash for comparison.

### 2.1 `account`

| Field | Type | Notes |
|---|---|---|
| `id` | `biz_` ID | |
| `party_id` | `pty_` | The organisation |
| `mode` | `single_owner`, `team` | §4.1 |
| `state` | §3.1 | |
| `wallet_ids` | list of `wal_` | Company wallets, native or connected |
| `owner_ids` | list of `pty_` | From `parties` relations `owner_of`, `director_of` |
| `alert_floor` | `Money` or empty | Cash position alert |
| `etag` | integer | |

### 2.2 `user`

| Field | Type | Notes |
|---|---|---|
| `account_id`, `party_id` | | One row per person and company |
| `relation_id` | `rel_` of kind `business_user_of` | |
| `state` | §3.2 | |
| `group` | `A`, `B`, empty | Approval group |
| `rights` | list of `right` | §2.3 |
| `administer` | boolean | Right to change users and rules; in the relation it is the code `manage` |
| `external` | boolean | Outside accountant |
| `last_review_at` | instant | |

### 2.3 `right`

| Field | Type | Notes |
|---|---|---|
| `service` | `payments`, `files`, `salary`, `suppliers`, `invoices`, `collections`, `statements`, `position`, `loans`, `partner` | `partner`: work of the company as a partner of the [marketplace](marketplace.md) |
| `actions` | set of `view`, `create`, `approve`, `export` | `salary` with `view` shows names and amounts of salary files |
| `account_scope` | list of `wal_` or all | |
| `max_amount` | `Money` or empty | Largest payment or file line the person may create or approve; empty means no own ceiling |

Service and action together are the name of the right, for example `company.payments.create`. §10.2 says which operation each right opens.

### 2.4 `rule`

| Field | Type | Notes |
|---|---|---|
| `id`, `account_id`, `version` | | The version in force is also in the register of the guard with the evidence of the administrators |
| `when.payment_type` | list of movement types or all | |
| `when.account` | list of `wal_` or all | |
| `when.amount_from`, `when.amount_to` | `Money` | Band; upper bound included |
| `when.new_supplier` | yes, no, any | `yes`: the receiver is not an `active` supplier of the company. Own accounts, bills and airtime are never new |
| `when.file` | yes, no, any | |
| `required` | total number and minimum per group `A`, `B` | |
| `order` | `free`, `fixed` | `fixed`: group `A` before group `B` |
| `technical_auto` | boolean | Allows payments of a technical user without a person under §5.11 |

### 2.5 `substitution`

| Field | Type | Notes |
|---|---|---|
| `from_party`, `to_party` | `pty_` | The absent person and the substitute |
| `from_date`, `to_date` | calendar date | Both days included, time zone of the institution |

### 2.6 `order`

| Field | Type | Notes |
|---|---|---|
| `id` | UUID | Shown with the movement reference |
| `account_id`, `creator_id` | | |
| `kind` | `payment`, `file`, `mandate` | `mandate`: standing order, automatic payment and every other permission for repeated payments |
| `movement_id`, `file_id` or `mandate_id` | `mov_`, `blk_`, `mnd_` | |
| `content_hash`, `content_version` | hash, integer | Hash of the content that every approver confirms: the `content` of the movement or container |
| `requirement` | copy of the required approvers and order | Fixed when the order enters `waiting` |
| `state`, `result` | §3.3 | `result`: `completed`, `failed`, `refused`, `partly` |
| `urgent` | boolean | |
| `expires_at` | instant | |

### 2.7 `vote` and `comment`

| Field | Type | Notes |
|---|---|---|
| `order_id`, `party_id`, `group` | | |
| `decision` | `approved`, `declined` | |
| `approval_id` | `apr_` | Used approval in `identity`, with its evidence |
| `content_hash`, `on_behalf_of` | hash, `pty_` or empty | |
| `comment_ref` | note reference | Comments are `party.PutNote` references with author and time |

### 2.8 `file` and `line`

| Field | Type | Notes |
|---|---|---|
| `file.id` | `blk_` ID | |
| `file.kind` | `suppliers`, `salaries`, `refunds`, `collections` | |
| `file.format` | `template_csv`, `spreadsheet_csv`, `pain001` | |
| `file.file_hash`, `file.items_hash` | hash | Of the upload; of the normalised lines |
| `file.source_wallet`, `file.execute_on` | `wal_`, calendar date or empty | |
| `file.number`, `file.total`, `file.fee_total` | integer, `Money` | |
| `file.state` | §3.4 | |
| `line.row` | integer | Row in the upload |
| `line.target` | `xac_` or `pty_` ID, masked value, keyed hash | |
| `line.amount`, `line.reference` | `Money`, text of up to 35 characters | |
| `line.check` | `good`, `warning`, `faulty`, with codes | `name_mismatch`, `name_unavailable`, `account_invalid`, `amount_invalid`, `limit`, `duplicate_in_file`, `paid_recently`, `details_differ` |
| `line.note_ref`, `line.left_out` | note reference, boolean | |
| `line.movement_id`, `line.state` | `mov_`, `not_sent`, `sending`, `pending`, `completed`, `failed`, `refused`, `cancelled` | |

The uploaded file itself is deleted when the check ends. Only the hashes, the lines and the references remain.

### 2.9 `supplier`

| Field | Type | Notes |
|---|---|---|
| `id`, `account_id` | | |
| `external_ref`, `masked`, `hash` | `xac_`, text, keyed hash | |
| `name_check` | `match`, `close`, `no_match`, `not_available` | |
| `proposed_by`, `confirmed_by` | `pty_` | |
| `usable_from` | instant | End of the waiting time |
| `state` | §3.5 | |

### 2.10 `invoice` and `credit_note`

| Field | Type | Notes |
|---|---|---|
| `id` | `inv_` ID | |
| `number` | integer per company and series | Given at sending, without gaps |
| `customer_ref` | `xac_` or `pty_` | |
| `lines` | list of description, quantity, unit price, tax share in `Ppm` | |
| `net`, `tax`, `gross`, `paid` | `Money` | |
| `due_date` | calendar date | |
| `reference` | 12 characters with a check character | Payment reference |
| `state` | §3.6 | |
| `reminder_plan`, `reminders_sent` | code, integer | |
| `credit_note.number`, `credit_note.amount`, `credit_note.reason_ref` | | Own gap-free series |

### 2.11 `collection`

| Field | Type | Notes |
|---|---|---|
| `id`, `account_id`, `title_ref` | | |
| `payer_ref`, `amount`, `reference`, `paid` | per payer | |
| `due_date`, `state` | | §3.7 |

### 2.12 `technical_user`, `delivery`, `download`, `audit`, `option`

| Field | Type | Notes |
|---|---|---|
| `technical_user.id`, `key_fingerprint`, `rights`, `allowed_addresses`, `state` | | Credentials as for the merchant interface |
| `delivery.target`, `format`, `kind` | `sftp` or `webhook`; format; daily | Target address and key are stored as secrets references |
| `download.party_id`, `file_kind`, `period`, `at` | | |
| `audit.actor`, `action`, `subject`, `at` | | Records of the audit log, listed per company |
| `option.key`, `value`, `set_by`, `at` | | Own values of the company for the settings of §9 that name `Customer` |

## 3. States

### 3.1 Company account

```mermaid
stateDiagram-v2
  [*] --> active
  active --> suspended
  suspended --> active
  active --> closing
  suspended --> closing
  closing --> closed
  closing --> active
  closed --> [*]
```

| From | To | When |
|---|---|---|
| — | `active` | `onboarding.completed` with kind `business` |
| `active` | `suspended` | The party is `restricted` or `deceased`, or no administrator remains usable |
| `suspended` | `active` | The cause has ended |
| `active`, `suspended` | `closing` | Closing was asked for (`BUS-120`) |
| `closing` | `active` | The request was withdrawn while obligations remain |
| `closing` | `closed` | All obligations are settled (final) |

### 3.2 User

```mermaid
stateDiagram-v2
  [*] --> invited
  invited --> active
  invited --> expired
  invited --> removed
  active --> suspended
  suspended --> active
  active --> removed
  suspended --> removed
  expired --> [*]
  removed --> [*]
```

| From | To | When |
|---|---|---|
| — | `invited` | Two administrators (or the single owner) add a person |
| `invited` | `active` | The person accepts with an approval |
| `invited` | `expired` | `business.inviteLifetime` has passed (final) |
| `active` | `suspended` | One administrator suspends (`BUS-003`), or the yearly review was not done in time |
| `suspended` | `active` | A change under `BUS-015` is in force |
| `invited`, `active`, `suspended` | `removed` | A removal under `BUS-015` is in force, the person gives up the access, or the relation ends (final) |

### 3.3 Order

```mermaid
stateDiagram-v2
  [*] --> draft
  draft --> waiting
  draft --> withdrawn
  waiting --> draft
  waiting --> approved
  waiting --> declined
  waiting --> expired
  waiting --> withdrawn
  approved --> executing
  approved --> withdrawn
  approved --> declined
  executing --> done
  done --> [*]
  declined --> [*]
  expired --> [*]
  withdrawn --> [*]
```

| From | To | When |
|---|---|---|
| — | `draft` | Created, not yet sent for approval |
| `draft` | `waiting` | The creator sends it, or `movement.awaitingApproval` arrives |
| `waiting` | `draft` | Content is changed; all votes are discarded |
| `waiting` | `approved` | The requirement is met |
| `waiting` | `declined` | An eligible approver declines (final) |
| `waiting` | `expired` | `expires_at` has passed (final) |
| `draft`, `waiting`, `approved` | `withdrawn` | The creator or an administrator withdraws before execution (final) |
| `approved` | `declined` | A check at execution refuses the whole order (final) |
| `approved` | `executing` | At once, or on the execution date |
| `executing` | `done` | Every movement reached a final state (final) |

### 3.4 Payment file

```mermaid
stateDiagram-v2
  [*] --> uploaded
  uploaded --> checking
  checking --> rejected
  checking --> checked
  checked --> checking
  checked --> submitted
  checked --> discarded
  submitted --> approved
  submitted --> checked
  submitted --> discarded
  approved --> scheduled
  approved --> executing
  scheduled --> executing
  scheduled --> discarded
  executing --> finished
  executing --> stopped
  rejected --> [*]
  finished --> [*]
  stopped --> [*]
  discarded --> [*]
```

| From | To | When |
|---|---|---|
| — | `uploaded` | The upload is complete |
| `uploaded` | `checking` | Virus and format check start |
| `checking` | `rejected` | Virus, unknown format, over a limit of size or lines, or no readable line (final) |
| `checking` | `checked` | Every line has a result |
| `checked` | `checking` | A line was corrected online |
| `checked` | `submitted` | The creator sends it for approval; the order is `waiting` |
| `submitted` | `checked` | A line is changed or the order expires |
| `submitted` | `approved` | The order is `approved` |
| `approved` | `scheduled` | An execution date lies ahead |
| `approved`, `scheduled` | `executing` | The container is submitted |
| `scheduled`, `submitted`, `checked` | `discarded` | Withdrawn or declined (final) |
| `executing` | `finished` | Every line is final |
| `executing` | `stopped` | Stopped by a person; unsent lines are `cancelled` (final) |

### 3.5 Supplier

```mermaid
stateDiagram-v2
  [*] --> proposed
  proposed --> waiting_period
  proposed --> removed
  waiting_period --> active
  waiting_period --> removed
  active --> proposed
  active --> removed
  removed --> [*]
```

| From | To | When |
|---|---|---|
| — | `proposed` | A user adds a supplier |
| `proposed` | `waiting_period` | A second person confirms after the name check |
| `waiting_period` | `active` | `business.supplierWait` has passed |
| `active` | `proposed` | Bank details are changed |
| `proposed`, `waiting_period`, `active` | `removed` | A user with the right removes it (final) |

### 3.6 Invoice

```mermaid
stateDiagram-v2
  [*] --> draft
  draft --> sent
  draft --> cancelled
  sent --> seen
  sent --> partly_paid
  sent --> paid
  seen --> partly_paid
  seen --> paid
  sent --> overdue
  seen --> overdue
  partly_paid --> overdue
  partly_paid --> paid
  overdue --> paid
  overdue --> cancelled
  sent --> cancelled
  seen --> cancelled
  paid --> [*]
  cancelled --> [*]
```

| From | To | When |
|---|---|---|
| — | `draft` | Created |
| `draft` | `sent` | Number given, PDF made, link or message issued |
| `sent` | `seen` | The customer opens the link or the inbox entry |
| `sent`, `seen`, `overdue` | `partly_paid` | A payment below the open amount arrives; an overdue invoice stays `overdue` |
| `sent`, `seen`, `partly_paid`, `overdue` | `paid` | Paid plus credit notes reach the gross amount (final) |
| `sent`, `seen`, `partly_paid` | `overdue` | The due date has passed and an amount is open |
| `draft`, `sent`, `seen`, `overdue` | `cancelled` | Cancelled with a credit note where a number exists and nothing is paid (final) |

### 3.7 Collection

```mermaid
stateDiagram-v2
  [*] --> open
  open --> closed
  open --> cancelled
  closed --> [*]
  cancelled --> [*]
```

| From | To | When |
|---|---|---|
| — | `open` | The list is published |
| `open` | `closed` | All payers are paid, or a user closes it (final) |
| `open` | `cancelled` | A user cancels before any payment (final) |

## 4. How it works

### 4.1 Single payment

1. The creator prepares a payment (`business.PreparePayment`, or a preparation of `transfers` or `payments` while acting for the company). The module finds the matching rules and calls `movement.Quote` with `second_person` (rule and number of approvers), which `movement` can add to but not remove (`MOV-054`).
2. The creator submits with `movement.Submit` or `movement.ApproveWithPin`. Where a second person is needed, the movement enters `awaiting_approval` and the module creates the order from `movement.awaitingApproval`.
3. Each approver sees the content of the movement itself, confirms it with finger or face, with the PIN, or in the portal with the key of the own phone, and calls `business.DecideApproval` with the evidence.
4. When the requirement is met, the module calls `movement.DecideApproval` with the evidence of all approvers. All checks run again in `movement`. Where the money leaves, the guard counts the approvers a second time against the rule and the keys in its own register ([guard](guard.md) §4.2, class `company`).
5. In `single_owner` mode the owner's submission with `approve+` is the only approval.

This module helps persons to agree. It cannot replace one: an order that it declares approved without the evidence is worth nothing to `movement` and the guard.

### 4.2 Strictest rule

All rules whose conditions match are combined: the required total is the largest total, the minimum per group is the largest minimum of that group, and the order is `fixed` if any matching rule says so. If no rule matches, two approvers of any group are required.

## 5. Requirements

### 5.1 Company account and users

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `BUS-001` | When `onboarding.completed` of kind `business` arrives, the module **MUST** create one company account, open its first wallet with `wallet.Open`, and make the owners named in the application administrators, once, however often the event is delivered. | I, F | High | WIP |
| `BUS-002` | The module **MUST** give a user only the rights of §2.3 for the company, per service, account and amount, and **MUST** refuse every action outside them with `WLT-2150`. The module **MUST** call `party.CheckRight` at every action made for a company, and **MUST** refuse with the error it returns. | U, I, S | High | WIP |
| `BUS-003` | One administrator **MUST** be able to suspend a user at once with `business.SuspendUser`, and every user **MUST** be able to give up the own access with `business.RemoveUser`. Both **MUST** end the access as in `BUS-008` and **MUST NOT** lower the number of approvers that a rule asks for. The last administrator **MUST NOT** be suspended (`WLT-2152`). | S, E | High | WIP |
| `BUS-004` | A person **MUST** be able to be a user of several companies, and **MUST** act for one of them per session, changed only with `identity.SwitchRole`; data of another company **MUST NOT** appear in any list, export or message. | S, E | High | WIP |
| `BUS-005` | When an administrator adds a user, the module **MUST** invite the person with `business.AddUser`, and **MUST** give no access before the person accepts with an approval within `business.inviteLifetime`. | E, S | High | WIP |
| `BUS-006` | An outside accountant **MUST** get only `view` and `export`; an attempt to give `create`, `approve` or `administer` to an `external` user **MUST** be refused with `WLT-2151`. | U | High | WIP |
| `BUS-007` | While exactly one person of a company has had `approve` rights, the module **MUST** use `single_owner` mode, in which that person creates and approves a payment in one step with `approve+`. When a second such person becomes active, the mode **MUST** change to `team`. The way back **MUST** be a change of its own under `BUS-015`, or part of `business.ResetAdministrator`. It **MUST NOT** follow from a suspension or a removal. | U, S, E | High | WIP |
| `BUS-008` | When an administrator removes a user, the module **MUST** end the relation, end the company sessions of the person within 10 s, discard the person's votes on orders that are not yet executing, and recalculate each such order. | I, E, S | High | WIP |
| `BUS-009` | If a change would leave a company without an active administrator, then the module **MUST** refuse it with `WLT-2152`, also when two removals arrive at the same time. | P, I | High | WIP |

### 5.2 Approval rules and changes

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `BUS-010` | The module **MUST** determine the required approvers of an order from the rules of §2.4 by combining all matching rules as in §4.2; with no matching rule it **MUST** require two approvers. | P, U | High | WIP |
| `BUS-011` | The creator of an order **MUST NOT** count as an approver, except in `single_owner` mode. A second vote of one person **MUST NOT** count. | P, S | High | WIP |
| `BUS-012` | A vote **MUST** count only from an active user with `approve` for the service and account and with a ceiling of at least the amount; for a file the amount is the file total. | U, S | High | WIP |
| `BUS-013` | Where the order is `fixed`, a vote of group `B` before the group `A` minimum is met **MUST** be refused with `WLT-2156`. | U | Medium | WIP |
| `BUS-014` | An administrator **MUST** be able to name a substitute with dates; the substitute **MUST** count in the group and with the ceiling of the absent person only within those dates, and never for an order the substitute created. | U, E | High | WIP |
| `BUS-015` | A change of rules, users, rights or substitutes **MUST** need a second administrator, both approving the same content; in `single_owner` mode it **MUST** need `approve+` of the owner and takes effect after `business.ownerChangeDelay`, during which it can be withdrawn. When a change of rules or users is asked for, takes effect or is withdrawn, the module **MUST** announce it to all administrators. | I, S | High | WIP |
| `BUS-016` | An administrator **MUST** be able to choose the own values of the company for the settings of §9 that name `Customer`, within their bounds, with `business.SetOptions`. A longer `business.approvalLifetime`, a shorter `business.supplierWait` and a higher `business.technicalDailyLimit` loosen a protection and **MUST** be changes under `BUS-015`. | U, S | Medium | WIP |
| `BUS-018` | When rules, approvers or their keys change, the module **MUST** hand the new version with the evidence of the administrators to the guard (`guard.RegisterCompanyRule`) before it takes effect. If the guard refuses it, then the old version **MUST** stay in force and the administrators **MUST** be told. | I, S | High | WIP |
| `BUS-019` | Which right opens which operation **MUST** be taken from §10.2, for the operations of all modules that a company or a partner may call. An operation that no row names **MUST** be refused to every user with `WLT-2150`. The map in the programs **MUST** be generated from the table. | C, S | High | WIP |
| `BUS-017` | If a company has too few eligible approvers for the requirement of an order, then the module **MUST** refuse sending it for approval with `WLT-2153` and name what is missing. | U, E | Medium | WIP |
| `BUS-025` | `business.TryRules` **MUST** say for proposed rules, users and rights: for each payment of the last 90 days whether more or fewer approvers would have been asked for; for each band of amounts the smallest number of persons who can release a payment together, and who they are; and every person who can both enter a supplier and pay it without another person. The proposal **MUST** show this answer to the second administrator. | U, P, E | Medium | WIP |

### 5.3 Orders

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `BUS-020` | Every approver **MUST** confirm the same content, which `movement` wrote, with an own key or PIN. The evidence **MUST** go unchanged to `movement`, and **MUST NOT** be usable for another order or version. | S, P | High | WIP |
| `BUS-021` | If anything in the content of an order changes after the first approval, then the module **MUST** discard all votes, raise the content version, return the order to `draft` and tell the earlier approvers. A change of rules **MUST NOT** alter the requirement of an order that is already `waiting`, unless the new requirement is stricter; then the order **MUST** return to `draft`. | U, M, I | High | WIP |
| `BUS-022` | When two approvers decide at the same time, the module **MUST** apply the votes one after another, meet the requirement at most once and call `movement.DecideApproval` or submit the container exactly once. If a decline and the last approval arrive at the same time, then exactly one **MUST** win; a decline after `executing` **MUST** be refused with `WLT-2154`. | P, I, F | High | WIP |
| `BUS-023` | A standing order, an automatic payment and every other mandate of a company **MUST** be an order of the kind `mandate` with the approvers that the rules ask for its largest amount (`MOV-056`). Its executions need no further approval. When the rules become stricter, the administrators **MUST** be told which mandates would not be approved under them. | I, S | High | WIP |
| `BUS-024` | If an order is not fully approved within `business.approvalLifetime`, or the movement expires first, then the module **MUST** set it `expired`, cancel the movement and tell the creator. When an approval given for an order that was withdrawn, expired or declined is presented, the module **MUST** refuse it with `WLT-2154` and **MUST NOT** move money. | I, S, F | High | WIP |
| `BUS-026` | The module **MUST** list per user the orders waiting for that person's decision, urgent first, then by expiry, and **MUST** hide orders on which the person cannot decide. An order created in the portal **MUST** be shown and decidable in the app with the same content, and an order created in the app **MUST** be decidable in the portal. | E | Medium | WIP |
| `BUS-027` | A creator **MUST** be able to mark an order urgent; users **MUST** be able to add comments; the module **MUST** remind eligible approvers after `business.reminderAfter` and again for urgent orders after `business.urgentReminderAfter`. | E | Low | WIP |
| `BUS-029` | If the module or `movement` crashes between the last vote and execution, then the module **MUST** continue from the stored votes, and each movement **MUST** be executed once. | F | High | WIP |

### 5.4 Upload and check of files

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `BUS-030` | The module **MUST** accept payment files of the kinds and formats of §2.8, in the portal, up to `business.maxFileLines` lines and `business.maxFileSize`; above either limit the upload **MUST** be refused with `WLT-2160`. | C, I | High | WIP |
| `BUS-031` | If a file fails the virus check or does not parse as one of the formats, then the module **MUST** set it `rejected`, delete it and name the first faults with their rows (`WLT-2161`, `WLT-2162`). | S, U | High | WIP |
| `BUS-032` | A cell that a spreadsheet would read as a formula **MUST** be made harmless on import and in every export, without changing its visible text. | S, P | High | WIP |
| `BUS-033` | The module **MUST** check every line for account format, name with a result per line through `transfer.CheckPayee`, amount, limits, currency and supplier details, and give it `good`, `warning` or `faulty`. If the name check is unavailable, then the line **MUST** be a `warning` with `name_unavailable`, never `good`. | I, C, F | High | WIP |
| `BUS-035` | The module **MUST** mark a line that repeats account and amount within the file, or that matches a completed or waiting payment of the company in the last `business.similarPaymentDays` days. | U, I | High | WIP |
| `BUS-036` | If a file with the same items hash and source wallet was submitted before, then the module **MUST** refuse submission with `WLT-2163` and name the earlier file, unless the creator confirms it with a reason and the approvers are shown that warning. | I, E | High | WIP |
| `BUS-037` | A user **MUST** be able to correct a line online or leave it out with a note; each correction **MUST** run the checks of the line again. A file with a `faulty` line that is neither corrected nor left out **MUST NOT** be submitted (`WLT-2164`). | U, E | High | WIP |
| `BUS-039` | Before submission the module **MUST** show the number of lines, total, fee total calculated with `movement.Quote`, number of warnings and lines left out. | E | High | WIP |

### 5.5 Execution of files

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `BUS-040` | When the order of a file is approved, the module **MUST** submit one container with `movement.SubmitContainer`, with one idempotency key per file, at once or on the execution date. | I, F | High | WIP |
| `BUS-041` | If at execution a line, limit, supplier state or content differs from what was approved, or the fee total is higher, then the module **MUST NOT** submit; the file returns to `checked`, the votes are discarded and the creator is told. | I | High | WIP |
| `BUS-042` | If the source wallet cannot cover the total plus fees at execution, then the module **MUST NOT** submit any line, **MUST** keep the file `scheduled`, tell the creator, and try again until the end of the execution day, then set it `discarded` with `WLT-2165`. | I, F | High | WIP |
| `BUS-043` | The module **MUST** show the state of each line and the number and sum per state at any time, from `movement` events. When a file finishes, the module **MUST** produce the answer in the format of the upload, `pain.002` for `pain001` and CSV otherwise, with the state and reason of every line. | I, C, E | Medium | WIP |
| `BUS-044` | When lines fail or are refused, the module **MUST** offer one action that creates a new file from exactly those lines, which needs a new check and approval. | E | Medium | WIP |
| `BUS-045` | A user with `create` or `approve` **MUST** be able to stop a file before or during execution; lines not yet sent **MUST** be `cancelled`, sent lines follow `movement` and the result names both numbers. | E, F | High | WIP |

### 5.6 Salaries

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `BUS-050` | Names and amounts of a salary file **MUST** be shown only to users with `view` of the service `salary`; others, also approvers without it, **MUST** see only number of lines and total. An approver **MUST** hold that right to approve a salary file. | S, E | High | WIP |
| `BUS-051` | The statement text of a salary payment **MUST** be a neutral text of the company with no amount of others and no word on the content of the file, and push messages **MUST NOT** name it salary on a locked screen. | U, S | Medium | WIP |
| `BUS-052` | The module **MUST** be able to make the next salary file from the last finished one, marking lines whose account or name check changed since. If a salary line names a person without a wallet, then the module **MUST** let a user with `create` invite the person by message, and **MUST NOT** pay until the person has a wallet or the line names a bank account. | E | Medium | WIP |

### 5.7 Suppliers

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `BUS-060` | The module **MUST** keep one supplier list per company; a new supplier or changed bank details **MUST** need a name check, confirmation by a second person with `approve+` rights or, in `single_owner` mode, `approve+` of the owner, and `business.supplierWait` before the first payment. If the name check answers `no_match`, then the second person **MUST** be shown the warning and give a reason before confirming. | I, E, S | High | WIP |
| `BUS-061` | If a payment is prepared to a supplier in `proposed` or `waiting_period`, then the module **MUST** refuse it with `WLT-2170` and name the time from which it is usable. | U | High | WIP |
| `BUS-062` | If bank details typed, read from a file or read from an invoice differ from the saved details of that supplier, then the module **MUST** warn with both masked values and the date of the last change, and **MUST** treat the line as a new supplier for the rules. | I, E | High | WIP |
| `BUS-063` | A user with `company.suppliers.create` **MUST** be able to remove a supplier at once with `business.RemoveSupplier`. Orders to this supplier that are not yet `executing` **MUST** return to `draft`. A new entry of the same supplier **MUST** start again under `BUS-060`. | I, E | Medium | WIP |

### 5.8 Invoices

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `BUS-070` | The module **MUST** create invoices with customer, lines, tax, currency, due date and number without gaps per company and series, given in the same transaction that sends it, also when many are sent at once. | P, I, F | High | WIP |
| `BUS-071` | A sent invoice **MUST NOT** be changed or deleted; it is corrected only by a credit note with its own gap-free series. | U, S | High | WIP |
| `BUS-072` | The module **MUST** have a PDF in the company's look made in the part `worker`, and send it by link, QR code or to the inbox of a customer of the institution. | E | Medium | WIP |
| `BUS-073` | When an incoming payment carries the invoice reference, the module **MUST** set the invoice `partly_paid` or `paid` and publish `business.invoicePaid`, once per movement. If a payment with an unknown or wrong reference arrives, then the module **MUST** keep it unmatched and let a user match it by hand, with the record of who did so. | I, E, F | High | WIP |
| `BUS-074` | If more is paid than is open, then the module **MUST** keep the excess as received money of the company, mark the invoice `paid` with the excess amount and offer a refund; it **MUST NOT** pay back by itself. If a payment is returned or reversed, then the module **MUST** reopen the amount and set the state by the due date. | U, I, E | High | WIP |
| `BUS-075` | A draft **MUST** be changeable with `business.ChangeInvoice` until it is sent. `business.ListUnmatched` **MUST** list every incoming payment that no invoice and no line of a collection claims, with the open items that are close in amount or reference. The module **MUST NOT** book one of them by itself. | U, E | Medium | WIP |
| `BUS-076` | The link of an invoice **MUST** carry at least 128 random bits and end 90 days after the invoice is `paid` or `cancelled`, or at once when the company sends the invoice again. `business.OpenInvoice` **MUST** return the invoice as it was sent, its state and the open amount, and **MUST** answer an unknown link like one that has ended. | S, E | High | WIP |
| `BUS-077` | The module **MUST** send reminders by the reminder plan of the company, never more than one per day and invoice, none after `paid` or `cancelled`, and **MUST** list open amounts by age in bands of 30 days. | I, E | Medium | WIP |

### 5.9 Collections from many payers

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `BUS-080` | The module **MUST** make a collection from a list of payers, each with amount and reference, entered or uploaded, and show one page with paid, open and overdue counts and sums. | E | Medium | WIP |
| `BUS-081` | When a payment carries the reference of a payer, the module **MUST** book it to that payer only, once, including partial and excess amounts as for invoices. | I, F | High | WIP |
| `BUS-082` | Reminders **MUST** go only to payers with an open amount, and a payer **MUST** be able to see only the own line. If a user removes a payer who has paid, then the module **MUST** refuse with `WLT-2175`; money received stays recorded. | U, E, S | High | WIP |
| `BUS-083` | A user with `company.collections.create` **MUST** be able to add payers, and to change or remove lines on which nothing was paid, with `business.ChangeCollection`. A payer whose line changed **MUST** be told. | U, E | Medium | WIP |
| `BUS-084` | Where `debits.allowed` and the feature `direct_debit` are on, a company **MUST** be able to charge the payers of a collection through a network with `payment_network.CollectDebit`, only on a mandate that it has uploaded or that the payer has confirmed, announced `debits.noticeDays` before the day. The file **MUST** need the same approvals as a payment file. | E, S | High | WIP |
| `BUS-085` | Money of a debit **MUST** stay reserved in the amount that `business.debitReserve` sets, until the payer can no longer take it back; a debit that comes back **MUST** be booked against the reserve first, then against the wallet of the company, and reopen the line with the reason of the network. | P, F | High | WIP |
| `BUS-086` | An invoice or receipt of a kind that `taxes.documents` names **MUST** be registered through `tax_documents` before it is handed out, or within the period of the pack where the law allows it afterwards, and **MUST** carry the number, signature and code of the authority. While the authority is not reachable, the module **MUST** act as the pack says and register later, once each. | F, E | High | WIP |

### 5.10 Statements, exports and cash position

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `BUS-090` | The module **MUST** produce statements and exports of company wallets as `camt.053`, MT940, CSV with accounting columns and PDF, complete for the chosen period and consistent with `wallet.ListEntries`. | C, I | High | WIP |
| `BUS-091` | Where delivery is set up, the module **MUST** deliver each business day's statement to the company's SFTP address or webhook through a connector of the type `file_delivery`, signed, retried for `business.deliveryRetry`, after which administrators are told; it **MUST NOT** skip a day. A statement **MUST** also be fetchable through the interface by period, and each download or delivery **MUST** be recorded per user or technical user. | I, C, F | Medium | WIP |
| `BUS-093` | The module **MUST** show all accounts, expected income from open invoices and collections, planned payments and a line for 90 days with the scenarios `expected`, `late` (income shifted by `business.lateShift`) and `cautious` (no unpaid income). If the line of a scenario falls below the alert floor, then the module **MUST** alert users with `view` of `position`, at most once per day and account. | U, I, E | Medium | WIP |

### 5.11 Interface for company software

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `BUS-100` | Company software **MUST** be authenticated with the same means as the merchant interface: a key held by the company, signed requests, allowed addresses, idempotency keys and replay refusal (`WLT-2180`). | S, C | High | WIP |
| `BUS-101` | A technical user **MUST** have own rights per service and account with a ceiling, **MUST NOT** approve or administer, and every payment it creates **MUST** need the approvals of persons, except under `BUS-102`. | S, U | High | WIP |
| `BUS-102` | Where a rule with `technical_auto` matches, a payment of a technical user below its amount band to an `active` supplier **MUST** be allowed without a person, up to `business.technicalDailyLimit`. The request **MUST** carry the statement `wallet-software` of the technical user ([proofs](../contracts/proofs.md) §2.6), and rule, key, suppliers and daily amount **MUST** be in the register of the guard with the evidence of the administrators. A new supplier, changed details or a file **MUST NOT** use this way. | S, I | High | SPEC |

### 5.12 Security

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `BUS-110` | Sign-in to the business portal **MUST** be by a QR code confirmed in the app or by a passkey; a session **MUST** end after `business.sessionIdle` without action. | S, E | High | SPEC |
| `BUS-111` | Every release of money **MUST** need a new approval; an earlier approval or a signed-in session **MUST NOT** be enough. | S | High | WIP |
| `BUS-113` | Once per `business.userReviewPeriod` the module **MUST** ask administrators to confirm each user; users not confirmed within `business.userReviewGrace` **MUST** be `suspended`, never the last administrator. | I, F | Medium | WIP |
| `BUS-114` | The module **MUST** record every action of users and technical users with actor, content and time, show it to administrators and export it; nobody **MUST** be able to change or delete it. Administrators **MUST** see for each user the places and kinds of device of the sign-ins for this company (`business.ListSignIns`), never a web address or an ID of a device. | I, E, S | High | WIP |
| `BUS-115` | `business.ConfirmUsers` **MUST** confirm the access of users for the review of `BUS-113`. Nobody **MUST** be able to confirm the own access while another administrator is active. | U, S | Medium | WIP |
| `BUS-116` | For a user with `company.manage`, `business.GetAccount` **MUST** also name what needs attention, most important first, each as a code with its values and one action: a requirement that too few persons can meet (`BUS-017`), a person who can pay an own new supplier alone (`BUS-025`), a sign-in of the last 7 days from a country that is new for the user, a user without a sign-in for 90 days, a review that is due, a key of company software that is unused for 90 days or older than a year, a statement that was not delivered. It **MUST NOT** return a score. | U, E | Medium | WIP |

### 5.13 Closing, owner and access by phone

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `BUS-120` | As a `ClosureParticipant`, the module **MUST** list as obligations waiting and executing orders, files, invoices and collections with open amounts, and wallet balances; at closing it **MUST** withdraw waiting orders, stop deliveries, revoke technical users and users, and keep records for the retention time. | I, E | High | WIP |
| `BUS-121` | When an owner changes, the module **MUST** apply the new relations only after `onboarding` confirms them, remove the rights of the former owner, and return every waiting order created or approved by that person to `draft`. | I | High | WIP |
| `BUS-122` | On USSD the module **MUST** let an eligible approver approve or decline a waiting payment, on the page of [proofs](../contracts/proofs.md) §2.5 and with a PIN proof for this payment alone (`IDN-111`); files and salary orders **MUST NOT** be decidable there. If a USSD session ends before the PIN is verified, then no vote **MUST** be stored. | E, S, F | High | WIP |

## 6. Operations

| Operation | Caller | Purpose | Approval |
|---|---|---|---|
| `business.ListAccounts` | `staff` | Company accounts by state, mode and region, with the number of users and of waiting orders | `permission` |
| `business.GetAccount`, `ListUsers`, `GetAudit` | `business`, `staff` | Company with its mode, own values, version of its rules and, for administrators, what needs attention; team with rights, group and last review; record of actions | `session`, `permission` |
| `business.ListSignIns` | `business` | Sign-ins of one user for this company: time, city, country, kind of device | `session` |
| `business.AddUser`, `ChangeUser`, `RemoveUser`, `SetSubstitute` | `business` | Manage users; the second administrator confirms through `business.DecideChange`. The own access is given up without a second person | `approve+` |
| `business.SuspendUser` | `business` | End the access of a user at once | `approve` |
| `business.ConfirmUsers` | `business` | Confirm users in the yearly review | `approve` |
| `business.SetOptions` | `business` | Own values of the company (`BUS-016`) | `approve`, `approve+` for a change under `BUS-015` |
| `business.AcceptInvitation` | `customer` | Join a company | `approve` |
| `business.TryRules` | `business` | What proposed rules would have asked for, and who could release money under them | `session` |
| `business.SetRules` | `business` | Propose approval rules | `approve+` |
| `business.DecideChange` | `business` | Second administrator, or owner during the wait | `approve+`, `session` to refuse |
| `business.WithdrawChange` | `business` | Withdraw an own change | `session` |
| `business.PreparePayment` | `business` | Resolve rules and supplier, return a quote | `session` |
| `business.ListWaiting` | `business` | Orders that wait for this person | `session` |
| `business.ListOrders`, `GetOrder` | `business`, `staff` | Orders with content, votes and comments; for staff with masked names | `session`, `permission` |
| `business.ListChanges` | `business` | Changes of users, rules, suppliers and delivery that wait for a second person, and those of the last 90 days | `session` |
| `business.DecideApproval` | `business` | Approve or decline an order | `approve`, `session` to decline |
| `business.WithdrawOrder`, `AddComment` | `business` | Withdraw or comment | `session` |
| `business.UploadFile`, `CheckFile`, `CorrectLine` | `business` | Upload a file or start the next salary file from the last one; check it; correct a line, leave it out or invite its person (`BUS-052`) | `session` |
| `business.SubmitFile` | `business` | Send a checked file for approval | `approve` |
| `business.StopFile`, `RepeatFailedLines` | `business` | Manage a file | `session` |
| `business.ListFiles`, `GetFile` | `business`, `staff` | Files with checks, lines and results; for staff without names and accounts | `session`, `permission` |
| `business.ListSuppliers` | `business` | Suppliers with state and masked account | `session` |
| `business.AddSupplier`, `ChangeSupplier`, `RemoveSupplier` | `business` | Supplier list | `approve` |
| `business.ConfirmSupplier` | `business` | Second person | `approve+` |
| `business.ListMandates` | `business`, `customer` | Debit mandates that the company uploaded; a payer sees the own ones | `session` |
| `business.GetMandate` | `business` | One uploaded mandate with its signed document | `session` |
| `business.AddMandate` | `business` | Upload a signed debit mandate of a payer (`BUS-084`) | `approve` |
| `business.ConfirmMandate` | `business` | Second person, or the sole owner, who waits | `approve+` |
| `business.EndMandate` | `business`, `customer` | End a mandate, by the company or by the payer | `session` |
| `business.ListInvoices`, `GetInvoice`, `ListUnmatched` | `business` | Invoices and credit notes with open amounts; payments that no invoice claims | `session` |
| `business.CreateInvoice`, `ChangeInvoice`, `SendInvoice`, `CancelInvoice`, `CreateCreditNote`, `MatchPayment` | `business` | Invoices | `session` |
| `business.OpenInvoice` | `public` | Read an invoice through its link | `none` |
| `business.CreateCollection`, `ChangeCollection`, `CloseCollection`, `ListCollections`, `GetCollection` | `business` | Collections | `session` |
| `business.RequestExport`, `GetExport` | `business` | Statements and exports | `session` |
| `business.SetDelivery`, `CreateTechnicalUser` | `business` | Delivery and interface | `approve+` |
| `business.RevokeTechnicalUser` | `business` | End the access of company software at once | `approve` |
| `business.ListDeliveries`, `ListTechnicalUsers` | `business` | Targets with their last result; technical users with fingerprint, rights and last use | `session` |
| `business.ApiCreatePayment`, `ApiUploadFile`, `ApiGetStatus` | `business` | Interface for company software, with the technical user as principal | `session` |
| `business.GetPosition`, `SetAlertFloor` | `business` | Cash position | `session` |
| `business.RequestClosure` | `business` | Close the company account | `approve+` |
| `business.SetAccountStatus` | `staff` | Suspend a company account at once; restore it | `permission+reason`, `four-eyes+reason` to restore |
| `business.ResetAdministrator` | `staff` | Name an administrator after proof from the organisation, where none is left, or where a change needs a second one and there is only one | `four-eyes+reason` |
| `business.ListObligations`, `Close` | `system` | `ClosureParticipant` | `none` |

## 7. Events

| Event | When | Content |
|---|---|---|
| `business.userInvited` | A person was invited | Company ID, party ID |
| `business.userRemoved` | A user was removed or suspended | Company ID, party ID, reason code |
| `business.changeRequested`, `business.changeApplied` | Change of rules or users asked for or in force | Company ID, change ID, kind, effective time, party IDs |
| `business.changeNotApplied` | A change was withdrawn, or the guard did not take it | Company ID, change ID, kind, reason code |
| `business.reviewDue` | Administrators are asked to confirm users (`BUS-113`) | Company ID, party IDs |
| `business.approvalNeeded` | An order waits for persons, also on reminders | Company ID, order ID, eligible party IDs, total, number, deadline, urgent |
| `business.orderDecided` | Approved, declined, expired or withdrawn | Order ID, outcome, party IDs |
| `business.bulkChecked` | Lines of a file have results | File ID, counts per result, party IDs |
| `business.bulkFinished` | A file is finished or stopped | File ID, counts and sums per state, party IDs |
| `business.fileNotCovered` | An approved file waits for cover | File ID |
| `business.debitShort` | A debit came back and was not covered, or more came back than was debited | Company ID, file ID, row, debt, excess |
| `business.supplierChanged` | Supplier added, confirmed, changed or removed | Company ID, supplier ID, state, party IDs |
| `business.invoicePaid` | A payment matched an invoice or collection line | Invoice or collection ID, amount, open amount, movement ID, party IDs |
| `business.positionWarning` | A scenario falls below the floor | Company ID, wallet ID, date, scenario, party IDs |
| `business.orderReturned` | An order is a draft again and its votes are gone | Company ID, order ID, earlier approvers |
| `business.mandatesOutdated` | New rules would not allow mandates that are given | Company ID, order IDs, administrator party IDs |
| `business.accountClosed` | Company account closed | Company ID, party IDs |

## 8. Errors

| Code | Reason | When | Customer sees |
|---|---|---|---|
| `WLT-2150` | `RIGHT_MISSING` | Service, account or amount outside the rights | The rights of this user do not allow this |
| `WLT-2151` | `EXTERNAL_USER_LIMITED` | Outside accountant given more than view and export | An outside accountant can only view and export |
| `WLT-2152` | `LAST_ADMINISTRATOR` | Removal or change of the last administrator | A company needs at least one administrator |
| `WLT-2153` | `APPROVERS_MISSING` | Not enough eligible approvers | The missing approvers, by group |
| `WLT-2154` | `ORDER_NOT_OPEN` | Order is decided, expired, withdrawn or executing | This payment can no longer be decided, with its state |
| `WLT-2155` | `CONTENT_CHANGED` | Vote on an old content version | The payment has changed. Please check it again |
| `WLT-2156` | `ORDER_OF_APPROVAL` | Fixed order not respected | Another approver has to approve first |
| `WLT-2157` | `OWN_ORDER` | Creator votes on an own order | A second person has to approve this payment |
| `WLT-2158` | `CHANGE_WAITING` | A change of the same item is open | A change is already waiting, with its date |
| `WLT-2159` | `INVITATION_INVALID` | Expired, used or wrong person | The invitation is no longer valid |
| `WLT-2160` | `FILE_TOO_LARGE` | Above lines or size | The largest number of lines and size |
| `WLT-2161` | `FILE_UNSAFE` | Virus check failed | This file cannot be accepted |
| `WLT-2162` | `FILE_UNREADABLE` | Format not recognised or invalid | The first faults with their rows |
| `WLT-2163` | `FILE_ALREADY_SENT` | Same items hash and source wallet | A file with the same payments was sent on the date shown |
| `WLT-2164` | `FAULTY_LINES` | Faulty lines not corrected or left out | Correct or leave out the marked lines |
| `WLT-2165` | `FILE_NOT_COVERED` | No cover on the execution day | The file was not paid. Nothing was sent |
| `WLT-2166` | `FILE_NOT_STOPPABLE` | All lines already sent | All payments of this file have been sent |
| `WLT-2170` | `SUPPLIER_NOT_USABLE` | Proposed or waiting supplier | This supplier can be paid from the time shown |
| `WLT-2171` | `SUPPLIER_SAME_PERSON` | Confirmation of a supplier or debit mandate by the proposer | A second person has to confirm |
| `WLT-2175` | `PAYER_HAS_PAID` | Removal of a payer with money | This payer has already paid |
| `WLT-2176` | `INVOICE_LOCKED` | Change of a sent invoice | A sent invoice can be corrected only with a credit note |
| `WLT-2177` | `CREDIT_TOO_HIGH` | Credit note above the invoice | The largest credit amount |
| `WLT-2180` | `API_REQUEST_REFUSED` | Signature, address, time or replay | — (software) |
| `WLT-2181` | `TECHNICAL_USER_LIMIT` | Payment outside the technical rights or daily limit | — (software) |
| `WLT-2185` | `OBLIGATIONS_OPEN` | Closing with open items | The list of open items |

## 9. Settings

| Key | Default | Bounds | Set by | Change |
|---|---|---|---|---|
| `business.approvalLifetime` | 24 h | 1 h–30 d | Institution, Customer | Live |
| `business.ownerChangeDelay` | 24 h | 24 h–7 d | Country, Institution | Four-eyes |
| `business.supplierWait` | 24 h | 0–7 d | Institution, Customer | Four-eyes |
| `business.inviteLifetime` | 7 d | 1 d–30 d | Institution | Live |
| `business.reminderAfter` | 4 h | 30 min–72 h | Institution, Customer | Live |
| `business.urgentReminderAfter` | 1 h | 15 min–24 h | Institution, Customer | Live |
| `business.maxFileLines` | 10,000 | 100–100,000 | Institution | Four-eyes |
| `business.maxFileSize` | 10 MB | 1 MB–100 MB | Installation, Institution | Four-eyes |
| `business.similarPaymentDays` | 7 d | 1–90 d | Institution | Live |
| `business.sessionIdle` | 15 min | 5–30 min | Country, Institution | Four-eyes |
| `business.userReviewPeriod` | 365 d | 90–365 d | Country, Institution | Four-eyes |
| `business.userReviewGrace` | 30 d | 7–90 d | Institution | Four-eyes |
| `business.deliveryRetry` | 48 h | 1 h–7 d | Institution | Live |
| `business.lateShift` | 14 d | 1–90 d | Customer | Live |
| `business.technicalDailyLimit` | zero | zero to the country limit | Institution, Customer | Four-eyes |
| `business.softwareClockSkew` | 60 s | 10–60 s | Installation | Four-eyes |
| `business.reminderPlan` | 3, 10 and 20 days after due date | 0–5 reminders | Institution, Customer | Live |
| `business.debitReserve` | 10% of the debits that can still come back | 0–100% | Country, Institution | Four-eyes |

A company (role Customer) may only make a setting stricter than the institution. The approval rules of one company are data of §2.4, not a setting.

## 10. Permissions

### 10.1 Rights of staff

| Permission | Allows | Operations |
|---|---|---|
| `wallet.business.view` | Read company accounts, users, orders, files and actions, with personal values masked | `business.ListAccounts`, `GetAccount`, `ListUsers`, `GetAudit`, `ListOrders`, `GetOrder`, `ListFiles`, `GetFile` |
| `wallet.business.suspend` | Suspend or restore a company account with a reason | `business.SetAccountStatus` |
| `wallet.business.reset` | Restore an administrator after proof from the organisation, with a second person | `business.ResetAdministrator` |

### 10.2 Rights inside a company

Given to a user by the administrators (§2.3), for named accounts and up to an amount. They hold for the operations of every module. What no row names is refused to all users (`BUS-019`). `company.user` is held by every active user. `company.owner` belongs to the relations `owner_of` and `director_of` and cannot be given.

| Right | Allows | Operations |
|---|---|---|
| `company.user` | See the company, what waits for the own person, messages, help; report fraud | `business.GetAccount`, `ListWaiting`, `AddComment`, `RemoveUser`, `config.GetBrand`, `GetCapabilities`, `party.GetMasked`, `ListRelations`, `message.ListInbox`, `GetMessage`, `MarkRead`, `GetDocument`, `GetPreferences`, `SetPreferences`, `RegisterPushAddress`, `ReportShown`, `reach.GetPreferences`, `SetPreferences`, `support.StartConversation`, `SendMessage`, `support.UploadFile`, `SolveConversation`, `ListConversations`, `GetConversation`, `StartCall`, `RequestCallback`, `GetCallState`, `ListOwnCases`, `OpenComplaint`, `ReopenComplaint`, `WithdrawComplaint`, `AnswerQuestion`, `GetComplaint`, `OpenDispute`, `AppealDispute`, `WithdrawDispute`, `GetDispute`, `trust.ReportFraud`, `AddToReport`, `WithdrawReport`, `GetReport`, `ListReports`, `GetEmergencyStop`, `KeepStop` |
| `company.payments.view` | Accounts, entries, orders, standing orders, payees, limits | `account.List`, `Get`, `ListEntries`, `GetEntry`, `Search`, `GetReceipt`, `business.ListOrders`, `GetOrder`, `transfer.ListPayees`, `ListSchedules`, `ListRequests`, `ListRecalls`, `payment.ListBillers`, `ListProducts`, `ListSavedBillers`, `pricing.GetRemainingLimits` |
| `company.debits` | See who may charge the account; confirm, block, allow, take back | `payment.ListDebits`, `AnswerDebitMandate`, `BlockDebits`, `AllowDebits`, `ReclaimDebit` |
| `company.payments.create` | Prepare payments, standing orders, bills and requests for money; withdraw the own ones | `business.PreparePayment`, `WithdrawOrder`, `ApiCreatePayment`, `ApiGetStatus`, `movement.Quote`, `Submit`, `ApproveWithPin`, `transfer.ResolveReceiver`, `CheckPayee`, `Prepare`, `AddPayee`, `RemovePayee`, `CreateSchedule`, `ChangeSchedule`, `PauseSchedule`, `ResumeSchedule`, `CancelSchedule`, `CreateRequest`, `AnswerRequest`, `RemindRequest`, `CancelRequest`, `RequestRecall`, `AnswerRecall`, `EscalateRecall`, `payment.GetBill`, `ReportBillMismatch`, `PrepareBill`, `PrepareAirtime`, `PrepareMerchant`, `SaveBiller`, `RemoveBiller`, `SaveFavourite`, `RemoveFavourite`, `SetAutoPay`, `SkipAutoPay`, `PauseAutoPay`, `ResumeAutoPay`, `CancelAutoPay`, `trust.GetWarning`, `AnswerWarning`, `movement.Cancel` |
| `company.payments.approve` | Decide on payments and standing orders | `business.DecideApproval`, `GetOrder`, `trust.GetWarning`, `AnswerWarning` |
| `company.files.view` | Files for suppliers, refunds and collections, and debit mandates | `business.ListFiles`, `GetFile`, `ListMandates`, `GetMandate`, `movement.GetContainer` |
| `company.files.create` | Upload, correct, send, stop and repeat such files | `business.UploadFile`, `CheckFile`, `CorrectLine`, `SubmitFile`, `StopFile`, `RepeatFailedLines`, `AddMandate`, `EndMandate`, `ApiUploadFile`, `ApiGetStatus`, `movement.SubmitContainer`, `movement.Cancel` |
| `company.files.approve` | Decide on such files and confirm debit mandates | `business.DecideApproval`, `StopFile`, `ConfirmMandate`, `EndMandate` |
| `company.salary.view` | Salary files with names and amounts | `business.ListFiles`, `GetFile`, `movement.GetContainer` |
| `company.salary.create` | The same work for salary files | `business.UploadFile`, `CheckFile`, `CorrectLine`, `SubmitFile`, `StopFile`, `RepeatFailedLines`, `ApiUploadFile`, `ApiGetStatus`, `movement.SubmitContainer`, `movement.Cancel` |
| `company.salary.approve` | Decide on salary files, together with `company.salary.view` | `business.DecideApproval`, `StopFile` |
| `company.suppliers.view` | Supplier list | `business.ListSuppliers` |
| `company.suppliers.create` | Add, change and remove suppliers | `business.AddSupplier`, `ChangeSupplier`, `RemoveSupplier` |
| `company.suppliers.approve` | Confirm a supplier as second person | `business.ConfirmSupplier` |
| `company.invoices.view` | Invoices, credit notes, payments without an invoice | `business.ListInvoices`, `GetInvoice`, `ListUnmatched` |
| `company.invoices.create` | Write, send and cancel invoices, match payments | `business.CreateInvoice`, `ChangeInvoice`, `SendInvoice`, `CancelInvoice`, `CreateCreditNote`, `MatchPayment` |
| `company.collections.view` | Collections with their payers | `business.ListCollections`, `GetCollection` |
| `company.collections.create` | Start, change and close collections | `business.CreateCollection`, `ChangeCollection`, `CloseCollection` |
| `company.statements.view` | Statements and letters | `account.RequestStatement`, `GetStatement`, `PrepareDocument`, `business.ListDeliveries` |
| `company.statements.export` | Files for accounting | `business.RequestExport`, `GetExport` |
| `company.position.view` | Cash position with its scenarios | `business.GetPosition` |
| `company.loans.view` | Offers, applications, loans | `lending.ListProducts`, `CheckEligibility`, `GetApplication`, `ListLoans`, `GetLoan` |
| `company.loans.create` | Prepare applications and repayments | `lending.StartApplication`, `SaveStep`, `SubmitApplication`, `WithdrawApplication`, `OpenOffer`, `RequestReview`, `PrepareRepayment`, `RequestHardship` |
| `company.partner.view` | Versions, payments, data requests, health, statement of the partner | `market.GetPartner`, `ListVersions`, `GetVersion`, `ListPayments`, `ListDataRequests`, `GetHealth`, `GetStatement`, `GetTestArea` |
| `company.partner.create` | Put up versions, work in the test area, keep contacts | `market.PutMiniApp`, `SubmitVersion`, `ResetTestArea`, `PutContacts` |
| `company.partner.approve` | Start a rollout, stop a version, change keys | `market.StartRollout`, `StopMiniApp`, `RotateKey`, `EndMandate` |
| `company.manage` | Users, rules, technical users, delivery, own values, record of actions, protection of the company | `business.ListUsers`, `ListSignIns`, `GetAudit`, `AddUser`, `ChangeUser`, `SuspendUser`, `RemoveUser`, `SetSubstitute`, `ConfirmUsers`, `TryRules`, `SetRules`, `ListChanges`, `DecideChange`, `WithdrawChange`, `SetOptions`, `SetAlertFloor`, `SetDelivery`, `CreateTechnicalUser`, `RevokeTechnicalUser`, `ListTechnicalUsers`, `trust.GetSecurityOverview`, `PutOffPoint`, `SetEmergencyStop`, `LiftEmergencyStop`, `GetProtection`, `SetProtection`, `party.AddRelation`, `AcceptRelation`, `EndRelation` |
| `company.owner` | Contracts and the end of the company account | `business.RequestClosure`, `market.ApplyAsPartner`, `merchant.Apply`, `Upgrade`, `AcceptContract`, `lending.AcceptOffer`, `CancelLoan`, `SetAutoRepayment`, `AcceptHardshipOption`, `risk.GetInformationRequest`, `AnswerInformationRequest` |

With `company.user`, `business.RemoveUser` ends only the own access (`BUS-003`); removing another person needs `company.manage`. The operations whose name begins with `Api` are open to technical users alone. A technical user holds rights of the same names and reaches only `business.ApiCreatePayment`, `ApiUploadFile`, `ApiGetStatus` and `ListDeliveries`. For shops the rights of [merchants](merchants.md) §10.2 hold.

## 11. App pages

The main place is the business portal. The plugin `business_tools` covers approvals, balances, file states, simple invoices and the team.

| Plugin / page | Purpose | Guard | Special states |
|---|---|---|---|
| `business_tools` / `home` | Balances, waiting count, alerts, company switch | signed in, business role | Company suspended |
| `business_tools` / `approvals` | Waiting for me | signed in, `approve` right | Nothing waiting |
| `business_tools` / `order` | One payment or file summary; approve or decline | signed in, `approve` to decide | Changed, expired, already decided |
| `business_tools` / `files` | State of files and lines | signed in, `session` | Executing with progress |
| `business_tools` / `invoices` | List, create simple invoice, send | signed in, `invoices` right | No invoice |
| `business_tools` / `team` | Users and rights, remove | signed in, `administer` | Change waiting |

**Approvals.** A tab bar "Waiting" and "Done"; an `InfiniteList` of cards with amount (`MoneyText`), masked receiver, creator, urgency mark and time left. A tap opens the order.

**Order.** Amount, receiver (`MaskedText`), charges, warnings, comments, approvers so far on a `StatusTimeline`. Actions "Approve" (confirmation of the platform) and "Decline" with a reason. A changed or expired order shows its state and no actions. A salary file without the `salary` right shows only number and total.

**Invoices.** `WizardForm` with customer, lines and due date (`DualCalendarDatePicker`); then a preview and "Send" with a `QrCodeView` and a link.

**Team.** `SettingsList` of users with rights and last sign-in. "Suspend now" asks for the approval of this administrator only; "Remove" names the second person it needs.

On USSD: list waiting payments, approve or decline one by PIN (`BUS-122`).

## 12. Portal pages

- Overview and cash position
- Payments, waiting for me, order details
- Payment files: upload, check results, execution
- Suppliers
- Invoices, credit notes and open amounts
- Collections
- Statements, exports and delivery
- Team, rights, substitutes and approval rules
- Technical users and interface keys
- Record of actions

Specification: [business portal](../ui/business-portal.md). Staff pages: [operations portal](../ui/operations-portal.md).

## 13. Acceptance examples

| ID | Given | When | Then |
|---|---|---|---|
| `BUS-010/a` | Rules "above ETB 100,000: two approvers, one of group A" and "new supplier: one of group B" | A payment of ETB 250,000 to a new supplier is sent | Two approvers are required, at least one A and at least one B |
| `BUS-010/b` | No rule matches a payment of ETB 500 | It is sent for approval | Two approvers are required |
| `BUS-011/a` | The creator holds `approve` | The creator calls `business.DecideApproval` on the own order in `team` mode | `WLT-2157`, no vote |
| `BUS-007/a` | A company with one owner | The owner submits ETB 1,000 with `approve+` | The movement completes without a second person |
| `BUS-007/b` | Two administrators; the phone of one is in the hands of a thief who knows the PIN | He suspends the other and sends ETB 90,000 | The rule still asks for two approvers: `WLT-2153`. The mode stays `team` |
| `BUS-021/a` | An order of ETB 40,000 with one of two votes | The creator changes the amount to ETB 45,000 | Votes are discarded, state `draft`, the earlier approver is told |
| `BUS-020/a` | An intruder in this module sets an order of ETB 900,000 to `approved` without votes | It calls `movement.DecideApproval` | `WLT-1114`; the guard is not even asked; the watch gets a signal |
| `BUS-018/a` | An intruder lowers the rule of a company from two approvers to one in this module | A payment of ETB 200,000 with one approver is sent | The guard still knows two and refuses; the company is told that its rule differs |
| `BUS-022/a` | One vote is missing | Two approvers send their vote in the same millisecond | One becomes the last vote, `movement.DecideApproval` is called once, the other gets `WLT-2154` |
| `BUS-024/a` | An order with one of two votes and a lifetime of 24 h | 24 h pass | State `expired`, the movement is cancelled, the creator is told |
| `BUS-008/a` | A user voted on a waiting order | The user is removed | The vote no longer counts, the sessions end within 10 s and the order waits again |
| `BUS-009/a` | Two administrators remove each other at the same time | Both requests arrive | One succeeds, the other gets `WLT-2152` |
| `BUS-030/a` | A limit of 10,000 lines | A file with 10,001 lines is uploaded | `WLT-2160`, nothing is stored |
| `BUS-032/a` | A cell contains `=HYPERLINK("x")` | The file is imported and exported as CSV | The cell is exported as harmless text, not a formula |
| `BUS-036/a` | A file of 120 lines was submitted yesterday | The same lines are uploaded again | Submission answers `WLT-2163` with the date of the first file |
| `BUS-040/a` | A file of 500 lines approved, the process stops after 200 | It restarts | Each line has at most one movement, all 500 reach a final state |
| `BUS-042/a` | A scheduled file of ETB 900,000 and a balance of ETB 500,000 on the date | Execution starts | No line is sent; the creator is told; at day end `discarded` with `WLT-2165` |
| `BUS-044/a` | 3 of 100 lines failed | "Pay failed lines again" is chosen | A new file with exactly 3 lines needs a new approval |
| `BUS-050/a` | An approver without the `salary` right | The salary order is opened | Only 80 lines and ETB 1,200,000 are shown; a vote is refused with `WLT-2150` |
| `BUS-061/a` | A supplier confirmed at 09:00 with a wait of 24 h | A payment is prepared at 15:00 | `WLT-2170` naming 09:00 of the next day |
| `BUS-062/a` | An invoice shows another account than saved | It is entered as a payment | A warning with both masked values; the rules treat it as new supplier |
| `BUS-070/a` | Two users send invoices at the same moment | Both are sent | Numbers 41 and 42, no gap, none twice |
| `BUS-073/a` | An invoice of ETB 1,000 | ETB 400 arrives with its reference, reported twice | State `partly_paid`, open ETB 600, one `business.invoicePaid` |
| `BUS-074/a` | ETB 600 open | ETB 700 arrives | State `paid`, excess ETB 100 kept, refund offered |
| `BUS-101/a` | A technical user creates a payment and no `technical_auto` rule matches | It is submitted | The order waits for persons |
| `BUS-102/a` | A rule lets the software pay up to ETB 5,000.00 to active suppliers; the statement names ETB 4,000.00 for supplier A | A taken-over `business` submits the payment with the account of supplier B | Refused by the engine, and by the guard if the engine is taken over as well; the statement stays usable for supplier A until `exp` |
| `BUS-122/a` | A waiting payment of ETB 2,000 | The approver enters a wrong PIN on USSD | No vote; the PIN error of `identity` is shown |
| `BUS-015/a` | The single owner changes a rule at 10:00 | A payment is made at 11:00 | The old rule applies; the new one from 10:00 the next day |
| `BUS-003/a` | An accountant leaves in anger at 16:00 | One administrator chooses "Suspend now" | Sessions end within 10 s; the removal waits for the second administrator; rules are unchanged |
| `BUS-019/a` | A user with only `company.invoices.create` | Calls `transfer.Prepare` for the company | `WLT-2150` |
| `BUS-025/a` | Rules ask for two approvers above ETB 50,000; one person has `company.suppliers.approve`, `company.payments.create` and `company.payments.approve` | The rules are tried | The answer names this person: below ETB 50,000 the payment needs one other person, and a supplier needs none. The second administrator sees it before confirming |
| `BUS-023/a` | A rule "above ETB 50,000: two approvers" | A standing order of ETB 60,000 a month is set up | It waits for two persons; after that each month runs without a question |

## 14. Decisions taken here

| Decision | Reason | How to change it |
|---|---|---|
| Only the state `active` of the organisation ends its restriction; every other one, also an unknown one, begins it. The right itself stays with `parties`, whose `CheckRight` asks the state of both sides each time | An event is news and never an order | §3.1, `parts/service/src/news.rs` |
| The order and its votes live in this module; `movement` receives one final `movement.DecideApproval` | The company rules with several approvers belong here; the engine needs only yes or no | Change `movement` to hold the rules |
| Matching rules are combined by maximum, not chosen by order | No user can weaken a rule by adding another | Decision record |
| Without a matching rule two approvers are needed | Missing configuration must not make payment easier | Decision record |
| A file is approved as one content; a higher fee at execution stops it | Approvers see the total they approve | `BUS-041` |
| The uploaded file is deleted after the check | It holds names and account numbers that belong in the vault | `consent.retention` |
| Files and salary orders are not decidable on USSD | The screen cannot show what is approved | `BUS-122` |
| One administrator can stop a user, two are needed for everything that gives access or lowers a rule | A taken phone can disturb, not steal | `BUS-003`, `BUS-015` |
| Only the invoice reference matches payments automatically | Matching by amount alone books money to the wrong invoice | `BUS-073` |
| §10.2 names `support.UploadFile` with its module | Written bare after `support.SendMessage`, the table reads it as `business.UploadFile`, which would open the upload of payment files to every active user | Write the module in the row |
| §10.2 names `movement.Cancel` in the three rows of `create`: who may order may stop what has not left. `movement` cannot tell a salary file from another one, so one of the three is enough. `movement.Get`, `GetByReference`, `List` and `DecideApproval` stay without a row and are refused to users of a company | Stopping moves no money; the operations of this module show orders and files and take the votes | The table in §10.2 |
| `company.debits` has no service in §2.3 | Nothing grants a right that the table cannot express | Refused to every user; question to the lead |
| `BUS-007`: who asks and who decides while one person approves | A thief with one phone must not change the team at once | Only an owner proposes; the change waits `business.ownerChangeDelay`; nobody shortens it; taking back is allowed |
| `BUS-007`: the way back to `single_owner` has no operation of its own | A mode that nobody can set back is the stricter one | The mode stays `team`; only `ResetAdministrator` acts; question to the lead |
| `BUS-009`: a user who was removed or expired is added again | A person may return | A new invitation, which the person accepts again |
| `ResetAdministrator` and rights | Staff must not give a right to move money | It gives `administer` only, to a person who then has to accept |
| A suspended company | Nobody may change it, its users need to see why | Changes are refused, reads are allowed |
| Where the order is `fixed`, a decline of group `B` before the group `A` minimum is refused like an approval | The samples of the interface ask for it | Change `business.cast_vote` |
| A substitute holds the right to approve on the account and counts in the group and with the ceiling of the absent person; the dates are days in UTC | §10.2 opens `DecideApproval` to that right only | `BUS-014` |
| An order whose evidence has gone to `movement` is neither withdrawn nor changed, also without an answer | What may have been carried out is not taken back | Change the guard of the table |
| A user whose rights or group change loses all votes on orders that are not yet carried out; an `approved` order then waits again | `BUS-003`, `BUS-008` | Change `business.member_lost` |
| `PreparePayment` does not know the type of the movement: every rule with types counts, and two are asked unless a rule without types matches | The stricter reading | `BUS-010` |
| An own value above that of the institution is refused; `business.technicalDailyLimit` can only be zero while `BUS-102` is not built | The limit of the country is not known here; `BUS-016` stays `SPEC` | `BUS-102` |
| An own `business.reminderPlan` is `none` or up to five rising days from 1 to 365 joined by `-`, applies at once and is bounded by §9 alone, not by the plan of the institution; it holds for invoices and collections of the company | The maintainer decided the bounds of §9; `BUS-016` names it as no loosening | Question to the lead: must it be stricter than the institution? |
| An invoice and a collection belong to the first account that the right of the person covers | No field of the interface names an account; scope and ceiling need one | A field `wallet_id` in the request |
| A sent invoice of a cancelled or paid state stays open through its link for 90 days; only a replaced link ends at once | `BUS-076` says so | Decision record |
| The link secret follows from a key of the module and the key of the request; only its keyed hash is stored | A repeat gives the same link and nothing secret is kept | `BUS-076` |
| The module gives payment references; a given one on a new line is refused | A chosen reference could claim another item | `BUS-080` |
| A reminder plan of an invoice other than `none` means `business.reminderPlan` of the company; due dates and ages are counted in UTC | No plan for one invoice and no business zone are built | `business.SetOptions` |
| A delivery target is a change of kind `delivery` that needs a second administrator | It sends the statements outside | `BUS-015` |
| A statement is delivered for every calendar day; after a failure nothing later of that account and target goes | No day is passed over | `BUS-091` |
| An export covers at most 367 days; the position line is over the accounts in the currency of the first | An answer has one currency per point and a bounded size | `BUS-090`, `BUS-093` |
| A file that was sent for approval cannot be corrected or changed online | An approved content never changes; `submitted` to `checked` of §3.4 happens only by expiry or at execution | `BUS-037` |
| `pain001` is read by a strict reader of its own: no document type, comment or processing instruction, five entities, depth 12; a requested execution day after that of the upload rejects the file | A file is input of an attacker; nothing is paid earlier than the file asks | Decision record |
| `spreadsheet_csv`: byte order mark, comma or semicolon, the five columns in any order, empty rows; a decimal comma is no amount | A guessed amount is worse than a refused one | `BUS-030` |
| The faulty rows of a rejected file are the value `rows` of `WLT-2162`, at most ten, told to every later check | The file has no currency, so no file can be shown | `BUS-031` |
| The answer file comes in parts with `GetFile`, field `answerPart`; a transaction is named by its row; receivers are masked and references are IDs of the vault | No operation returns a file; account numbers and references stay in the vault | `BUS-043` |
| Added to the interface: `answerPart`, `BusinessLine.reasonCode`, `BusinessOrder.lineCount`, the event `business.fileNotCovered` | `BUS-042`, `BUS-043`, `BUS-050` | Decision record |
| A file on its way is stopped only after `movement` has taken the container, and only the rows that it names as never sent are cancelled | A stopped line was provably not sent | `BUS-045` |
| Failed lines are paid again by one living new file; a new file is checked line by line again and a changed receiver is faulty | Nothing is paid twice or to a receiver who changed | `BUS-044`, `BUS-052` |
| All work on a salary file needs the right on `salary`; to see or change a line needs `view` as well; a finished salary file reports no sums in its event | A sum of one line is one salary | `BUS-050` |
| A salary container carries no reference and asks for the neutral text of the company | A reference could name the content of the file | `BUS-051` |
| An order of a file that expires discards the file; it is uploaded again | An old approval can never meet a new content | Change the trigger of the order and the index of the order content |
| Only the creator of a file sends it for approval, and the ceiling of a user is checked against the largest line | Who uploaded must not approve the own lines as a second person | Decision record |
| The same payments are the same targets and amounts; references do not count | A new reference must not make a second payment look new | Decision record |
| The record of `GetAudit` holds each kept change of a person with the hash of its content; its pages are the export. An actor or subject that is no entity is shown as the account | No operation of the interface exports it | A field or operation |
| An answer of `RequestClosure` with open items of other parts leaves the state; an open item of this module is `WLT-2185` | Nothing closes while anything is open | `BUS-120` |
| `Close` of a company with open items is refused and the company stays `closing`; no operation withdraws a closing | A way back was not named | Question to the lead |
| A closing by a `suspended` company is possible; while `closing` or `closed` nothing new begins | §3.1 names it; the database holds it | Change `business.not_closing` |
| New owners take effect only as `onboarding` answers for the application; `business.ownerChangeDelay` does not apply to them | `BUS-121` | Question to the lead |
| The last administrator who misses the review stays active and keeps being asked | `BUS-113` | — |
| A changed content returns the order to `draft`; it is sent again when `movement.awaitingApproval` arrives again. An `approved` order whose approvals were not handed over counts as `waiting` for new rules | The stricter reading of `BUS-021` | Change `business.create_order`, `business.carry_out` |
| The creator marks an order urgent with a comment (`urgent` in `AddComment`) | No operation is added | `BUS-027` |
| Another account than the saved one is paid only if `parties` can show it masked | An absent answer is never a yes | `BUS-062` |
| `TryRules` names the fewest persons over every account of the company, known and new receivers, payments and files, and only persons whose ceiling covers the band | A warning must show the weakest case | `BUS-025` |
| On USSD only single payments are listed and decided, not mandates; a decline needs the PIN too. `identity` is asked through `ussd_proof`; unjoined it refuses | The stricter reading | `BUS-122` |
| Company software holds `create` on payments, files and salary, each with a ceiling, and `view` on statements; it reaches the four operations of §10.2 and no operation of persons. Every payment waits for persons; `BUS-102` is not built | §10.2 names what software reaches | `BUS-101`, `BUS-102` |
| A file of company software is uploaded and can be checked by a person, but nobody can send it for approval: the database refuses | The document does not say who sends it; a person who sends it could approve it as well | Question to the lead |
| `ApiGetStatus` of a salary file gives the state only | A sum of one line is one salary | `BUS-050` |
| Attention: a requirement is asked for payments, for every account, the start of every band and known and new receivers; a person who holds rights to add suppliers and to pay is named as in `TryRules`; a user without any known sign-in counts as unused; sign-ins of at most 100 users are asked, and where one is not answered both codes are left out | The stricter reading; `identity` is asked per person | `BUS-116` |
| A draft that is sent again takes the supplier of that moment; a file whose supplier changed is not released, also between its last check and the release | A removed or changed receiver is never paid by an old judgement | `BUS-063` |
| A signed call is verified through `verifies` and the engine submits the payment through `submit`; unjoined both refuse. The time may be off by `business.softwareClockSkew` | Another module keeps the key code and the engine | Question to the lead |
| Revoking software ends its access; orders it has made still wait for persons, who may decline them | No money moves without them | `BUS-101` |
| The database itself refuses: no decision (`NULL`), a wallet of another company, a proposer or confirmer of a supplier who is no user with that right, a comment of a non-user, a file order of another than the uploader, a right given by staff, a draft sent while suspended or closing | A program that was taken over gets no further than a person | Change the functions of 0340 to 0349 |
| Days and delays are those of the database: a substitution is judged by its clock, a caller cannot make an execution day come earlier, a single owner waits 24 h at least and the review keeps the lowest bounds of §9 | A caller could name any day or zero | `BUS-007`, `BUS-028`, `BUS-113` |
| A substitute's vote counts only if the dates still hold when the order is carried out; otherwise the order waits again | The stricter reading of "only within those dates" | `BUS-014`; question to the lead |
| A restriction of the organisation is kept while the account is suspended for another reason | Ending that reason must not lift it | §3.1 |
| A return that is heard before the payment is booked is kept; the payment is never booked | Reports may arrive out of order | `BUS-074` |
| `TryRules` names the least that any type of payment would ask, also a type that no rule names; a single owner is one person | The trial showed more persons than an order then asked | `BUS-025` |
| An own value that is lowered holds for orders made after it; a waiting order keeps its expiry | The document names no effect on what waits | `BUS-016`; question to the lead |
| The worker removes, 100 at a time, calls of software older than 1800 s (twice the greatest skew the database accepts) and finished uploads as old, whose file then answers a repeat; an unfinished upload goes `business.approvalLifetime` after its last part | What can be repeated keeps one effect | `business.clear_old` |
| `business.RemoveUser` of the own party ID opens with `company.user` and the approval of the operation, acts at once and asks no other module; an invited, suspended or external user may leave, software may not | The maintainer decided it for `BUS-003` | Decision record |
| The last owner who is an active user does not leave (`WLT-2152`), as the last administrator does not | No company is left without who answers for it | Change `business.give_up` |
| Removing a user ends the substitutions from and to the person for good and takes back the waiting changes of rights or substitutes that name the person | A person who returns starts with nothing left over | Change `business.member_lost` |
| A charge is a file of kind `collections` in `template_csv` with the columns `account,name,amount,currency,reference,mandate,signed`; `reference` is that of the line of the collection, `executeOn` is required, and rights and approvals are those of a payment file. The database sends nothing of it as a payment | The maintainer decided it for `BUS-084` | Decision record |
| Debits are on only while the trait says so (`debits.allowed` and `direct_debit`); it is asked at upload, check, sending for approval and before each line; no answer is off (`WLT-0013`) | `BUS-084` | — |
| The content that approvers confirm is made by the database from every line with its mandate, collection line, day and account; only the fee is asked | A charge changed after the approval is not carried out | `business.debit_content` |
| A line is sent on its day only, after an announcement `debits.noticeDays` before it; else it is refused and never sent | Never early and never to a surprised payer | `business.begin_debit` |
| A line needs an open line of a collection of the paying-in account that still owes the amount, and no other living debit of it | Nothing is taken twice or above what is owed | `business.debit_open` |
| A mandate is held by company, reference, payer account hash, currency, signing day and largest amount; it can only end. `business.AddMandate` uploads one with its largest amount and signed document (one part, PDF, JPEG or PNG, checked for viruses and kept in the vault); it holds only after another person confirmed the hash of that document, or the sole owner and `business.ownerChangeDelay`, and after the yes of the payer or bank where the network can ask. No answer is not a yes | [W-0024](../adr/w-0024-answers-business.md) no. 43 | `BUS-084` |
| The reference of a mandate that ended is not used again for another one | A line of an old file could rest on a new mandate | `BUS-084` |
| The payer is told once a mandate holds and ends it with `business.EndMandate`; a payer never sees who works for the company. Another person's mandate and an unknown one get the same answer | Equal answers tell nothing | `BUS-084` |
| A line that was marked and never answered stays `sending` and is only read again by `<file>.<row>` | A line goes at most once to the network | — |
| A charge is neither corrected online nor repeated: it is uploaded again | A changed or copied line would lose its mandate | `business.correct_line`, `business.copy_file` |
| `business.debitReserve` is a share of each debit, rounded up; share and `debits.refundDays` are fixed by the database at the settlement; a settlement heard while debits are off or unanswered takes the refund days of the sending | `BUS-085` | — |
| A return is booked once by the reference of the debit: the line of the collection is open again at once, the holds trait takes the reserve first and then the account, never above what came back; the rest is `debt_minor` | Nothing is invented | `business.debit_booked` |
| A return heard before the settlement records the settlement first; a second report with another amount books nothing more and is told to staff with `business.debitShort` (added event) | Nothing is lost and nothing is booked twice | `business.debit_returned` |
| Closing waits while a reserve runs, a return is not booked or a debt stands; no operation settles a debt yet | The stricter reading of `BUS-085` | Question to the lead |
