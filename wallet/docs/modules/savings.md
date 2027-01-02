# Savings, Groups and Insurance (`SAV`)

The module lets a customer put money aside in goals with automatic rules, open term deposits, save together in groups with written rules and shared control, buy insurance of licensed insurers through the institution, and see investments held elsewhere. It calculates interest on savings. Money moves only through `movement`.

| | |
|---|---|
| Module | `savings` · prefix `SAV` · risk High |
| Depends on | `movement`, `wallets`, `ledger`, `connectors`, `parties`, `messages`, `configuration` |
| Used by | `support`, `onboarding` (closing), `operations`, `insights`, `reporting` |
| Package and schema | `wallet/backend/modules/savings`, schema `savings` in `core` |
| Errors | `WLT-2000` to `WLT-2049` |

## 1. Scope

**In:** goals in pots, saving rules, interest and its calculation, term deposits (native or held by an external system), savings groups of three kinds, insurance sale, policy and claim, a view of investments, deposit protection information, savings for a child, USSD for goals, groups and deposits.
**Out:** loans (`lending`); fees and limits (`pricing-limits`); wallets and pots themselves (`wallets`); journals (`ledger`); disputes and complaints (`support`); investment orders and advice; rules of Islamic products (`reach`); underwriting and claim decisions (insurer).

## 2. Data

No field of this module is personal. Names and written texts of customers stay with `parties`.

### 2.1 `goal`

| Field | Type | Notes |
|---|---|---|
| `id` | `sav_` ID | |
| `owner_party_id`, `controller_party_id` | `pty_` ID | Controller is the guardian for a child, else empty |
| `pot_wallet_id` | `wal_` ID | Wallet of kind `pot` |
| `name_ref`, `picture_code` | `nte_`, code | |
| `target`, `target_date` | `Money`, date or empty | |
| `floor` | `Money` | Balance of the source wallet that rules leave untouched |
| `lock_until` | date, `target`, or empty | |
| `exit_requested_at` | instant | Emergency way out |
| `product_code`, `terms_version` | text, integer | |
| `state` | code | §3.1 |

### 2.2 `rule`

| Field | Type | Notes |
|---|---|---|
| `id`, `goal_id` | | |
| `kind` | `fixed_plan`, `round_up`, `income_share`, `month_end_surplus` | |
| `amount`, `share`, `period`, `day`, `threshold`, `rounding_unit` | by kind | `share` in `Ppm` |
| `max_per_run`, `max_per_month` | `Money` | Bounds of the standing approval |
| `approval_id` | `apr_` ID | Approval given when set up |
| `state` | code | §3.2 |

`rule_run` holds rule, period key (unique with the rule), amount, result code and `mov_` ID.

### 2.3 `interest_day` and `interest_posting`

| Field | Type | Notes |
|---|---|---|
| `subject_id`, `business_date` | ID, date | Unique together |
| `balance` | `Money` | Closing booked balance |
| `terms_version`, `tier_code`, `rate` | | |
| `accrued` | decimal, 12 places | |
| `posting_id`, `gross`, `tax`, `net`, `mov_id` | | Of the posting that includes the day |

### 2.4 `deposit`

| Field | Type | Notes |
|---|---|---|
| `id` | `sav_` ID | |
| `owner_party_id`, `source_wallet_id` | | |
| `mode` | `native`, `connected` | Fixed at opening |
| `external_ref` | text | Of `savings_provider` |
| `amount`, `remaining` | `Money` | |
| `rate`, `terms_version`, `opened_on`, `matures_on` | | Fixed at opening |
| `maturity_choice` | `pay_out`, `renew_principal`, `renew_all` | |
| `certificate_ref`, `verification_code` | | |
| `state` | code | §3.3 |

### 2.5 `group` and `member`

| Field | Type | Notes |
|---|---|---|
| `group.id` | `grp_` ID | |
| `kind` | `rotating`, `shared`, `mutual_aid` | |
| `wallet_id` | `wal_` ID | Group wallet, account `2020` |
| `name_ref` | `nte_` | |
| `rules_version`, `rules` | integer, object | Contribution, period, start date, payout order (`fixed`, `agreed`, `drawn`), grace time, late fee, approvals for payout, votes needed, leaving, solidarity rule, death rule, end date |
| `seed_commitment`, `seed` | bytes | Seed revealed after the draw |
| `state` | code | §3.4 |
| `member.party_id`, `group_id` | | |
| `member.role` | `chair`, `treasurer`, `member` | |
| `member.draw_number` | bytes | Random number given at acceptance |
| `member.position` | integer | In a rotating group |
| `member.accepted_rules_version`, `role_since` | | |
| `member.state` | code | §3.5 |

`group_due` holds group, period, member, amount due, paid, late fee, state `open`, `paid`, `late`, `missed`, `covered`. `vote` holds group, subject, choices per member, needed number, deadline, result.

### 2.6 `group_request`

| Field | Type | Notes |
|---|---|---|
| `id`, `group_id` | | |
| `kind` | `rotation_payout`, `aid`, `share_out`, `refund` | |
| `receiver_party_id`, `amount` | | |
| `reason_ref` | `nte_` | |
| `decisions` | list of member, decision, approval, time | |
| `state` | code | §3.6 |

### 2.7 `policy` and `claim`

| Field | Type | Notes |
|---|---|---|
| `policy.id` | `sav_` ID | |
| `holder_party_id`, `insured_party_id` | | |
| `insurer_code`, `product_code`, `external_ref`, `quote_ref` | | |
| `premium`, `frequency`, `cover_from`, `cover_to`, `auto_renew` | | |
| `document_refs`, `disclosure_version` | | |
| `policy.state` | code | §3.7 |
| `claim.id`, `policy_id`, `external_ref` | | |
| `answers_ref`, `photo_refs` | `nte_`, document references | |
| `claim.state` | code | §3.8 |

`holding_view` holds party, provider, instrument code, quantity, value, value date, source; it is a cache of `investments.ListHoldings`.

## 3. States

### 3.1 Goal

```mermaid
stateDiagram-v2
  [*] --> open
  open --> reached
  reached --> open
  open --> closed
  reached --> closed
  closed --> [*]
```

| From | To | When |
|---|---|---|
| — | `open` | `savings.CreateGoal` |
| `open` | `reached` | Balance reaches the target |
| `reached` | `open` | Target raised or money taken out |
| `open`, `reached` | `closed` | Closed by the owner with balance zero; final |

### 3.2 Saving rule

```mermaid
stateDiagram-v2
  [*] --> active
  active --> paused
  paused --> active
  active --> ended
  paused --> ended
  ended --> [*]
```

| From | To | When |
|---|---|---|
| — | `active` | Approved |
| `active` | `paused` | Owner, or `savings.ruleFailureLimit` failures in a row |
| `paused` | `active` | Owner |
| `active`, `paused` | `ended` | Owner, or goal closed; final |

### 3.3 Term deposit

```mermaid
stateDiagram-v2
  [*] --> opening
  opening --> open
  opening --> failed
  open --> closing
  closing --> open
  closing --> closed
  open --> matured
  matured --> renewed
  matured --> paid_out
  failed --> [*]
  closed --> [*]
  renewed --> [*]
  paid_out --> [*]
```

| From | To | When |
|---|---|---|
| — | `opening` | Opening approved and movement submitted |
| `opening` | `open` | Money booked; if connected, after the provider has confirmed |
| `opening` | `failed` | The provider refuses and the reservation has ended, or the movement is `failed`, `refused`, `cancelled` or `expired` |
| `open` | `closing` | Early closing approved |
| `closing` | `closed` | Money is back |
| `closing` | `open` | Partial closing booked, or closing failed |
| `open` | `matured` | The end date is reached |
| `matured` | `renewed`, `paid_out` | The choice is carried out |

Final: `failed`, `closed`, `renewed`, `paid_out`.

### 3.4 Group

```mermaid
stateDiagram-v2
  [*] --> forming
  forming --> active
  forming --> cancelled
  active --> closing
  closing --> closed
  closing --> active
  cancelled --> [*]
  closed --> [*]
```

| From | To | When |
|---|---|---|
| — | `forming` | `savings.CreateGroup` |
| `forming` | `active` | All invited members accepted the rules, at least 2, roles filled |
| `forming` | `cancelled` | Chair cancels, or `savings.groupFormingLifetime` passes |
| `active` | `closing` | End date, last rotation, or vote to close |
| `closing` | `closed` | Wallet is empty and every share paid |
| `closing` | `active` | Vote to continue before any share is paid |

### 3.5 Member

```mermaid
stateDiagram-v2
  [*] --> invited
  invited --> accepted
  invited --> declined
  accepted --> active
  accepted --> left
  active --> leaving
  leaving --> left
  active --> expelled
  active --> deceased
  leaving --> deceased
  declined --> [*]
  left --> [*]
  expelled --> [*]
  deceased --> [*]
```

| From | To | When |
|---|---|---|
| — | `invited` | `savings.InviteMember` |
| `invited` | `accepted`, `declined` | Answer, or `declined` after `savings.invitationLifetime` |
| `accepted` | `active` | Group starts, or vote admits a later member |
| `accepted` | `left` | Leaves before the start |
| `active` | `leaving` | Asks to leave |
| `leaving` | `left` | Settlement of the share is paid |
| `active` | `expelled` | Vote |
| `active`, `leaving` | `deceased` | `party.statusChanged` to `deceased` |

### 3.6 Group request

```mermaid
stateDiagram-v2
  [*] --> approving
  approving --> executing
  approving --> refused
  approving --> expired
  executing --> paid
  executing --> failed
  refused --> [*]
  expired --> [*]
  paid --> [*]
  failed --> [*]
```

| From | To | When |
|---|---|---|
| — | `approving` | Requested or created by the schedule |
| `approving` | `executing` | All required approvals given |
| `approving` | `refused` | A required approver declines or a vote fails |
| `approving` | `expired` | `savings.payoutApprovalLifetime` passes |
| `executing` | `paid`, `failed` | `movement.completed`; or `movement.failed`, `refused`, `cancelled` or `expired` |

### 3.7 Policy

```mermaid
stateDiagram-v2
  [*] --> buying
  buying --> active
  buying --> rejected
  active --> lapsed
  active --> cancelled
  active --> ended
  rejected --> [*]
  lapsed --> [*]
  cancelled --> [*]
  ended --> [*]
```

| From | To | When |
|---|---|---|
| — | `buying` | Sale approved and premium reserved |
| `buying` | `active` | The insurer confirms the cover, and the premium is booked |
| `buying` | `rejected` | The insurer refuses and the reservation has ended, or the premium cannot be reserved |
| `active` | `lapsed` | Premium unpaid after the grace time of the insurer |
| `active` | `cancelled` | Holder or insurer cancels |
| `active` | `ended` | Cover end without renewal |

### 3.8 Claim

```mermaid
stateDiagram-v2
  [*] --> sending
  sending --> received
  received --> information_needed
  information_needed --> received
  received --> accepted
  received --> declined
  accepted --> paid
  information_needed --> closed
  declined --> [*]
  paid --> [*]
  closed --> [*]
```

| From | To | When |
|---|---|---|
| — | `sending` | Holder files |
| `sending` | `received` | Insurer confirms |
| `received` | `information_needed` | Insurer asks |
| `information_needed` | `received` | Holder answers |
| `received` | `accepted`, `declined` | Insurer decides |
| `accepted` | `paid` | Insurer reports payment |
| `information_needed` | `closed` | Insurer closes without an answer |

## 4. How it works

- A goal is a pot; its money is in account `2010`. Every change is a movement `savings_contribution` or `savings_withdrawal`.
- Interest is accrued per business date after `ledger.dayClosed`, kept with 12 decimals, and posted with movement `interest`.
- A group's money is in one group wallet. Contributions are `group_contribution`, payouts `group_payout`. Members see every line.
- The draw of a rotating group: the module publishes a hash of a secret seed with the proposed rules. Each member adds a random number when accepting. After all have accepted, members are ordered by HMAC-SHA-256 with the key of the seed over the member ID followed by all numbers in the order of the member IDs, and the seed is revealed. Anyone in the group can repeat the calculation.
- Approval of standing rules follows `MOV-053`.

## 5. Requirements

### 5.1 Goals and saving rules

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `SAV-001` | When a customer creates a goal, the module **MUST** open a wallet of kind `pot` with `wallet.Open`, with the same key for every repeat, and **MUST** refuse more than `savings.maxGoals` with `WLT-2000`. | I, F | Medium | WIP |
| `SAV-002` | A saving rule **MUST** be approved with its kind, amounts and bounds, and every run **MUST** stay within `max_per_run` and `max_per_month` of that approval. A change that raises a bound **MUST** need a new approval; pausing **MUST** need only a session; ending for good **MUST** need an approval. The rule **MUST** be a mandate (`movement.PutMandate`) and end with `movement.EndMandate`. | S, I | High | WIP |
| `SAV-003` | A fixed plan **MUST** run once per period on its day; on a day that the month lacks, on the last day of the month. | U, P | Medium | WIP |
| `SAV-004` | A round-up rule **MUST** add the differences between each completed payment of the source wallet and the next multiple of the rounding unit, and collect them once a day in one movement; a payment that is returned or reversed **MUST** be left out if not yet collected. | U, P | Medium | WIP |
| `SAV-005` | An income-share rule **MUST** move its share once for each completed incoming movement from outside the own wallets and pots, and never for a return, reversal or own transfer. | I, P | High | WIP |
| `SAV-006` | A month-end rule **MUST** move, after the last business date of the month, the available balance above the threshold, up to its bound. | U | Medium | WIP |
| `SAV-007` | A rule run **MUST** be unique per rule and period, so that repeated events, restarts and two replicas give at most one movement. | P, F | High | WIP |
| `SAV-008` | If a run would take the source below the floor, below zero or past a limit, then the module **MUST** skip it wholly, record `skipped` and publish `savings.ruleSkipped`; it **MUST NOT** move a part. | U, I | Medium | WIP |
| `SAV-009` | After `savings.ruleFailureLimit` skipped or failed runs in a row, the module **MUST** pause the rule and inform the owner. | U | Low | WIP |
| `SAV-010` | While a goal is locked, the module **MUST** refuse a withdrawal with `WLT-2001`, naming the date or target and the emergency way out. A lock **MUST** be extended but not shortened by the owner. | S, U | High | WIP |
| `SAV-011` | When the owner asks for the emergency way out, the module **MUST** allow withdrawal only after `savings.emergencyExitDelay`, without penalty unless the terms state one, shown before approval; the owner **MUST** be able to cancel the request. | E, F | High | WIP |
| `SAV-012` | A withdrawal from an unlocked goal **MUST** be offered at once, to the owner's own wallet only. | S, E | High | WIP |
| `SAV-013` | A goal **MUST** show a forecast month from the average net saving of the last `savings.forecastWindow`; with no positive saving it **MUST** show none. On reaching the target the module **MUST** publish `savings.goalReached` once per target. | U | Low | WIP |

### 5.2 Interest

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `SAV-020` | Terms of a savings product **MUST** be configuration documents with day count (`actual_365`, `actual_360` or `actual_actual`), balance tiers, posting frequency and tax; a term with a gap or overlap between tiers **MUST** be refused. | U | High | WIP |
| `SAV-021` | For each business date the module **MUST** accrue on the closing booked balance, with 12 decimals, tier by tier, the rate divided by the days of the day count, and **MUST** record the day once only. | P, U | High | WIP |
| `SAV-022` | At the posting date and at closing, the module **MUST** round the sum once, keep back the tax of the country pack as its own line, and post one `interest` movement per account and period, however often the job runs. | I, P, F | High | WIP |
| `SAV-023` | The calculation **MUST** be shown line by line (date, balance, rate, amount) and a recalculation from the stored inputs **MUST** give the same result. | P, E | High | WIP |
| `SAV-024` | A lower rate **MUST** take effect only after the notice period of the country pack and after the customer was informed with `savings.rateChanged`; a higher rate may start at once. | U, I | High | WIP |
| `SAV-025` | If days were missed or a balance was corrected by a later value date, then the module **MUST** recalculate and post the difference with the next posting, never silently. | F, I | High | WIP |
| `SAV-026` | Where the product is of the Islamic type, the module **MUST NOT** accrue, show or post interest; any share follows the terms of `reach`. | U, E | High | WIP |

### 5.3 Term deposits

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `SAV-030` | Before approval the module **MUST** show amount, term, rate, expected interest, tax, end date, protection text and the loss on early closing; the rate **MUST** be fixed at opening. | E | High | WIP |
| `SAV-031` | Where `savings.mode` is `native`, opening **MUST** move the money to account `2030` with `deposit_open`. Where it is `connected`, the module **MUST** have the amount reserved with `service_step`, call `savings_provider.OpenDeposit` with the deposit ID as unique key, and have the money booked when the provider has confirmed. | I, C | High | WIP |
| `SAV-032` | If the provider gives no clear answer, then the deposit **MUST** stay `opening` or `closing`, be enquired with `savings_provider.GetDeposit`, and **MUST NOT** be opened or paid a second time. If the provider refuses the opening, then the reservation **MUST** end. At a closing the provider **MUST** have closed before `deposit_close` is booked. | F, C | High | WIP |
| `SAV-033` | When a deposit is `open`, the module **MUST** obtain a PDF certificate with a verification code, made in the part `worker`; a check of the code **MUST** reveal only status, amount and dates. | S, E | Medium | WIP |
| `SAV-034` | The maturity choice **MUST** be changeable with an approval until the end of the business day before the end date; later changes **MUST** be refused with `WLT-2003`. Without a choice the default of the terms applies, which **MUST** be `pay_out` unless the customer chose renewal at opening. | U, S | High | WIP |
| `SAV-035` | The module **MUST** publish `savings.depositMaturing` 14, 3 and 0 days before the end date, once each. | F, U | Medium | WIP |
| `SAV-036` | An end date on a non-business day **MUST** be carried out on the next business day, with interest counted to that day. | U | High | WIP |
| `SAV-037` | At maturity the module **MUST** carry out the choice once: pay principal and net interest with `deposit_close`, or renew at the rate of that day, paying interest out for `renew_principal`; if the source wallet cannot receive, the deposit **MUST** stay `matured` and staff **MUST** be informed. | I, F, P | High | WIP |
| `SAV-038` | Before early closing is approved, the module **MUST** show the interest earned, the interest lost and the amount received. A partial closing **MUST** be refused with `WLT-2004` unless the terms allow it, and the rest **MUST NOT** fall below the minimum. | U, E | High | WIP |
| `SAV-039` | Every deposit, goal and group **MUST** show the protection text and limit of the country pack for that product, including the statement that there is no protection. | E | High | WIP |
| `SAV-070` | Within `products.coolingOffDays` after opening, a customer **MUST** be able to end a deposit or savings contract without giving a reason and **MUST** get back the whole amount paid in, without loss and without a charge. | U, E | High | WIP |

### 5.4 Savings groups

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `SAV-040` | A group **MUST** have 2 to `savings.groupMaxMembers` members, one chair and one treasurer, who are different persons, and written rules with every field of §2.5; otherwise `WLT-2010`. | U | High | WIP |
| `SAV-041` | A group **MUST** start only after every member has accepted the same rules version with an approval. Any change before the start **MUST** discard the acceptances. | S, M | High | WIP |
| `SAV-042` | After the start, rules **MUST** change only by a vote with the number of the rules; the order of rotation already paid **MUST NOT** change, and no rule **MUST** change while a payout is `approving` or `executing` (`WLT-2012`). | S, P | High | WIP |
| `SAV-043` | A drawn order **MUST** follow §4, the commitment **MUST** be shown before acceptance, and every member **MUST** be able to see seed, numbers and result. | P, U | High | WIP |
| `SAV-044` | Every member **MUST** see the balance and every line of the group wallet with the member it concerns, masked as `party.GetMasked` gives it; a person who is not a member **MUST** get `WLT-0004`. | S, E | High | WIP |
| `SAV-045` | No money **MUST** leave a group wallet except through a `group_request` that has the approvals of the rules, default chair, treasurer and one other member. The receiver's approval **MUST NOT** count. | S, P | High | WIP |
| `SAV-046` | When approvals arrive together or a payout is repeated, the module **MUST** execute it once, and two requests **MUST NOT** together exceed the group balance. | P, F, I | High | WIP |
| `SAV-047` | A request that is not approved within `savings.payoutApprovalLifetime` **MUST** expire; in a rotating group the module **MUST** create a new one and alert the members. | F | Medium | WIP |
| `SAV-048` | In a rotating group, when the contributions of a period are complete or the grace time ends, the module **MUST** request the payout of the collected amount to the member of that period. | I | High | WIP |
| `SAV-049` | When a contribution is unpaid on its due date, the module **MUST** remind, then after the grace time mark it `late`, charge the late fee of the rules, apply the solidarity rule (cover by group money or a smaller payout), and mark it `missed` or `covered`. | U, F | High | WIP |
| `SAV-050` | A member who asks to leave **MUST** receive the share given by the rules, less what is owed, through a `refund` request; in a rotating group a member who has already received **MUST** stay liable for the remaining contributions. | U, I | High | WIP |
| `SAV-051` | A member **MUST** be expelled only by a vote with the number of the rules, the expelled member not voting; the share is settled as for leaving. | S | High | WIP |
| `SAV-052` | When a member is reported `deceased`, the module **MUST** end the dues, apply the death rule, and keep the share for the heirs or the named nominee until staff confirm the receiver. It **MUST NOT** pay it on a member's request. | S, E | High | WIP |
| `SAV-053` | When a group closes, the module **MUST** pay every share through one `share_out` request with the approvals of the rules, so that the shares add up to the balance, and **MUST** close the wallet only at zero. | P, I | High | WIP |
| `SAV-054` | A member **MUST** be able to open a dispute on a group line or decision; the module **MUST** pass it to `support` and **MUST** show payouts under dispute as such. | E | Medium | WIP |
| `SAV-055` | A new chair or treasurer **MUST** not approve payouts for `savings.newOfficerWaiting`; meanwhile a further member's approval **MUST** stand in. | S | High | WIP |
| `SAV-056` | The module **MUST** refuse a contribution that would take the group balance above the maximum of the country pack (`WLT-2015`), and **MUST** ask `risk` through the movement for every payout. | U, I | High | WIP |
| `SAV-057` | Every group action **MUST** be checked with `party.CheckRight`; a restricted, closed or unaccepted person **MUST** be refused (`WLT-2011`). | S | High | WIP |

### 5.5 Insurance, investments, children, closing

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `SAV-060` | Before a sale the module **MUST** show insurer, the statement that the institution only arranges, cover, exclusions, premium, renewal, cancellation period and the complaint way, and **MUST** require an approval that binds that document version and quote. | E, S | High | WIP |
| `SAV-061` | If a quote of `insurance.GetQuote` has expired, then the sale **MUST** be refused with `WLT-2020` and no premium taken. | U, C | Medium | WIP |
| `SAV-062` | The premium **MUST** be reserved with `partner_payment` and `service_step` before `insurance.BuyPolicy` is called with the policy ID as unique key, and booked when the insurer confirms the cover. If the insurer refuses, then the reservation **MUST** end; if the answer is unclear, then the module **MUST** enquire and **MUST NOT** pay or buy twice. | F, C | High | WIP |
| `SAV-063` | A premium **MUST** renew automatically only with a mandate (`movement.PutMandate`) approved separately at sale or later, which can be ended at any time with a session; a failed premium **MUST** be announced before the policy lapses. | S, E | High | WIP |
| `SAV-064` | A holder **MUST** be able to cancel within the cancellation period with full return of premium as the insurer's terms state, and later as the terms allow (`WLT-2021` otherwise). | U, E | High | WIP |
| `SAV-065` | A claim **MUST** take answers and photographs, be sent once with `insurance.FileClaim`, show its states, be enquired every `savings.claimEnquiryInterval`, and publish `savings.claimChanged` on change. Money for a claim or a returned premium **MUST** arrive as one `partner_payout` per payment reference of the insurer. | C, E, F | Medium | WIP |
| `SAV-066` | Investments **MUST** be shown from `investments.ListHoldings` and `ListTransactions` with value, value date, source and documents and a notice on risk; the module **MUST NOT** offer orders or recommendations. A value older than `savings.holdingMaxAge` **MUST** be marked as old. | E, U | Medium | WIP |
| `SAV-067` | Where the holder is a child, only the guardian, checked with `party.CheckRight`, **MUST** create, lock and withdraw, the child seeing the goals; at full age the module **MUST** move control to the holder and end the guardian's rights and rules approved by the guardian. | S, F | High | WIP |
| `SAV-068` | As `ClosureParticipant`, the module **MUST** list goals with money, open deposits, groups with membership or dues, active policies and open claims. At closing it **MUST** end rules, close empty goals and end renewal of policies. | I, E | High | WIP |
| `SAV-069` | Where USSD is on, the module **MUST** offer goal balance, put in and take out, group contribute, balance and vote, and deposit balance, so that a member without a smartphone can take part. Balances **MUST** be private pages (`IDN-111`), and each payment and vote **MUST** need a PIN of its own ([proofs](../contracts/proofs.md) §2.5). | E | Medium | WIP |

## 6. Operations

| Operation | Caller | Purpose | Approval |
|---|---|---|---|
| `savings.CreateGoal`, `UpdateGoal`, `CloseGoal` | `customer` | Manage goals | `session` |
| `savings.GetGoal`, `ListGoals` | `customer`, `staff` | Read | `session`, `permission` |
| `savings.PutRule` | `customer` | Create, change, pause and resume a saving rule | `session`, `approve` to create or raise |
| `savings.EndRule` | `customer` | End a saving rule for good | `approve` |
| `savings.PrepareContribution`, `PrepareWithdrawal` | `customer` | Quote a movement | `session` |
| `savings.RequestEmergencyExit` | `customer` | Open a locked goal | `approve` |
| `savings.CancelEmergencyExit` | `customer` | Take the request back | `session` |
| `savings.GetInterestStatement` | `customer`, `staff` | Calculation line by line | `session`, `permission` |
| `savings.ListDepositTerms`, `GetDeposit`, `ListDeposits` | `customer`, `staff` | Read | `session`, `permission` |
| `savings.OpenDeposit`, `CloseDeposit`, `SetMaturityChoice` | `customer` | Term deposits | `approve` |
| `savings.VerifyCertificate` | `public` | Check a code | `none` |
| `savings.CreateGroup`, `ProposeRules` | `customer` | Start a group | `session` |
| `savings.InviteMember`, `CancelGroup`, `LeaveGroup` | `customer` | Membership | `session`, `approve` to leave an active group |
| `savings.AcceptInvitation` | `customer` | Accept the rules | `approve` |
| `savings.GetGroup`, `ListGroups`, `ListGroupEntries` | `customer`, `staff` | Read | `session`, `permission` |
| `savings.PrepareGroupContribution` | `customer` | Quote a contribution | `session` |
| `savings.RequestGroupPayout`, `DecideGroupRequest` | `customer` | Payout and decisions | `approve` |
| `savings.OpenVote` | `customer` | Start a vote | `session` |
| `savings.CastVote` | `customer` | Vote | `approve` |
| `savings.SetNominee` | `customer` | Receiver on death | `approve` |
| `savings.ReleaseDeceasedShare` | `staff` | Pay a share to the heir | `four-eyes+reason` |
| `savings.FreezeGroup` | `staff` | Stop payouts on suspicion | `permission+reason` |
| `savings.UnfreezeGroup` | `staff` | Allow payouts again | `four-eyes+reason` |
| `savings.ListInsuranceProducts`, `QuotePolicy`, `ListPolicies`, `GetClaim` | `customer`, `staff` | Insurance read and quote | `session`, `permission` |
| `savings.BuyPolicy`, `CancelPolicy` | `customer` | Sale and end | `approve` |
| `savings.SetAutoRenew` | `customer` | Renewal consent | `session`, `approve` to give |
| `savings.FileClaim`, `AnswerClaim` | `customer` | Claims | `session` |
| `savings.ListHoldings` | `customer` | Investments view | `session` |

## 7. Events

| Event | When | Content |
|---|---|---|
| `savings.goalCreated`, `savings.goalReached` | Goal made, target reached | Goal ID, amount, party IDs |
| `savings.ruleSkipped`, `savings.rulePaused` | Run skipped, rule paused | Rule ID, reason, party IDs |
| `savings.exitRequested` | Emergency way out asked | Goal ID, time, party IDs |
| `savings.interestPosted` | Interest posted | Subject ID, gross, tax, net, party IDs |
| `savings.rateChanged` | A rate change is announced | Product code, date, rate |
| `savings.depositOpened`, `savings.depositMaturing`, `savings.depositMatured`, `savings.depositClosed` | Deposit life | Deposit ID, amount, date, party IDs |
| `savings.groupInvited` | Member invited | Group ID, party ID |
| `savings.groupChanged` | Group or member state changed | Group ID, state, party ID, party IDs |
| `savings.groupContributionDue`, `savings.groupContributionMissed` | Due or unpaid | Group ID, party ID, amount |
| `savings.groupVoteOpened` | A vote starts | Group ID, vote ID, deadline, party IDs |
| `savings.groupWithdrawalRequested`, `savings.groupPayoutDecided` | Payout asked, decided or paid | Group ID, request ID, amount, state, party IDs |
| `savings.policyBought`, `savings.policyChanged` | Policy life | Policy ID, state, party IDs |
| `savings.premiumFailed` | Premium not paid | Policy ID, amount, last date, party IDs |
| `savings.claimChanged` | Claim state | Claim ID, state, party IDs |

The reason `stopped` of `savings.ruleSkipped` says that a stop order held the run back; such a run counts as no failure and pauses nothing (`TRS-020`).

## 8. Errors

| Code | Reason | When | Customer sees |
|---|---|---|---|
| `WLT-2000` | `GOAL_COUNT` | Too many goals | The largest number |
| `WLT-2001` | `GOAL_LOCKED` | Withdrawal while locked | Until when it is locked, and the emergency way out |
| `WLT-2002` | `GOAL_NOT_EMPTY` | Closing with money | Take out the money first |
| `WLT-2003` | `MATURITY_TOO_LATE` | Choice after the last day | The choice can no longer change |
| `WLT-2004` | `PARTIAL_NOT_ALLOWED` | Terms forbid or minimum breached | Only full closing, or the largest amount |
| `WLT-2005` | `DEPOSIT_STATE` | State does not allow the action | This is not possible for this deposit now |
| `WLT-2006` | `TERMS_NOT_AVAILABLE` | Product, amount or term not offered | The offered amounts and terms |
| `WLT-2010` | `GROUP_RULES_INVALID` | Members, roles or rules missing | What is missing |
| `WLT-2011` | `NOT_GROUP_ALLOWED` | Person may not do this in the group | This is not possible for this member |
| `WLT-2012` | `GROUP_PAYOUT_RUNNING` | Change while a payout is open | Try after the payout is finished |
| `WLT-2013` | `GROUP_STATE` | State does not allow the action | This is not possible for the group now |
| `WLT-2014` | `GROUP_FUNDS` | Request above what is free | The free amount |
| `WLT-2015` | `GROUP_LIMIT` | Group balance maximum | The largest amount the group may hold |
| `WLT-2016` | `GROUP_FROZEN` | Staff stopped payouts | Payouts are stopped; contact the bank |
| `WLT-2020` | `INSURANCE_QUOTE_EXPIRED` | Quote too old | The price has expired. A new one is shown |
| `WLT-2021` | `POLICY_NOT_CANCELLABLE` | Terms do not allow | When and how the policy ends |
| `WLT-2022` | `CLAIM_NOT_ALLOWED` | Policy not covering the date | This event is not covered by an active policy |
| `WLT-2023` | `PROVIDER_PENDING` | A request with the provider is open | Still being confirmed |

## 9. Settings

| Key | Default | Bounds | Set by | Change |
|---|---|---|---|---|
| `savings.mode` | `native` | `native`, `connected` | Institution | Restart |
| `savings.terms` | delivered examples | checks of `SAV-020` | Institution, Product | Dated |
| `savings.maxGoals` | 10 | 1–50 | Institution, Product | Live |
| `savings.ruleFailureLimit` | 3 | 1–10 | Institution | Live |
| `savings.emergencyExitDelay` | 24 h | 0–72 h | Institution, Product | Four-eyes |
| `savings.forecastWindow` | 90 d | 30–365 d | Institution | Live |
| `savings.rateNotice` | country value | country minimum – 90 d | Country | Four-eyes |
| `savings.groupMaxMembers` | 100 | 2–100 | Institution | Four-eyes |
| `savings.groupFormingLifetime` | 30 d | 1–90 d | Institution | Live |
| `savings.invitationLifetime` | 7 d | 1–30 d | Institution | Live |
| `savings.payoutApprovalLifetime` | 72 h | 1 h–14 d | Institution | Four-eyes |
| `savings.newOfficerWaiting` | 7 d | 0–30 d | Institution | Four-eyes |
| `savings.groupGraceDefault` | 3 d | 0–30 d | Institution | Live |
| `savings.groupBalanceMax` | country value | not above the country pack | Country, Institution | Four-eyes |
| `savings.claimEnquiryInterval` | 6 h | 1–72 h | Installation | Restart |
| `savings.holdingMaxAge` | 7 d | 1–60 d | Institution | Live |

## 10. Permissions

| Permission | Allows | Operations |
|---|---|---|
| `wallet.savings.view` | Read goals, deposits, groups, policies, calculations | `savings.ListGoals`, `GetGoal`, `GetInterestStatement`, `ListDepositTerms`, `ListDeposits`, `GetDeposit`, `ListGroups`, `GetGroup`, `ListGroupEntries`, `ListInsuranceProducts`, `QuotePolicy`, `ListPolicies`, `GetClaim` |
| `wallet.savings.terms` | Prepare product terms | Drafts of `savings_products` |
| `wallet.savings.freeze` | Freeze or unfreeze a group | `savings.FreezeGroup`, `UnfreezeGroup` |
| `wallet.savings.estate` | Prepare or approve release of a share of a deceased member | `savings.ReleaseDeceasedShare` |

## 11. App pages

| Plugin / page | Purpose | Guard | Special states |
|---|---|---|---|
| `save` / `home` | Goals, deposits, groups, insurance, investments | signed in, feature `save` | Nothing yet: offers to start |
| `save` / `goal` | One goal and its rules | signed in, owner or guardian | Locked, exit waiting, reached |
| `save` / `deposit` | Open and view a deposit | signed in | Opening pending, matured |
| `save` / `group` | One group | signed in, member | Forming, frozen, payout waiting, dispute |
| `save` / `group_setup` | Rules and invitations | signed in | — |
| `save` / `insurance` | Products, sale, policies, claims | signed in | Quote expired, claim needs information |
| `save` / `investments` | Holdings and movements | signed in | Value old, provider down |

**`goal`.** Picture, name with its six characters ([proofs](../contracts/proofs.md) §1.3), `MoneyText` saved of target, progress chart, forecast line; buttons put in and take out; rules as `SettingsList` with pause; lock with `DualCalendarDatePicker`; interest lines; protection text.

**`group`.** Name with its six characters, balance and next due date; period and order with draw check; `InfiniteList` of `TransactionListItem` with the member; dues per member with state; waiting requests with approve and decline (approval screen) and a `StatusTimeline`; votes; rules in `TermsViewer`.

**`deposit`.** `WizardForm`: amount (`AmountInput`), term, maturity choice, summary with rate, interest, tax, end date, early-closing loss and protection, `ConsentCheckbox`, approval. The view shows the six characters of the deposit, certificate and choice.

**`insurance`.** Product cards; `WizardForm` of questions; insurer and arranger statement, exclusions before price, `TermsViewer`; policy documents; claim with `FileUploader` and `StatusTimeline`.

**USSD:** goals (balance, put in, take out), group (contribute, balance, vote), deposit balance.

## 12. Portal pages

Terms, goals and interest lines, deposits, groups with freeze and estate release, policies and claims: [operations portal](../ui/operations-portal.md).

## 13. Acceptance examples

| ID | Given | When | Then |
|---|---|---|---|
| `SAV-004/a` | Rounding unit 10, payments of 43.20 and 58.00 in a day | The day ends | One contribution of 8.80 |
| `SAV-007/a` | A fixed plan of 50 | The same period is run by two replicas | One movement of 50 |
| `SAV-008/a` | Balance 120, floor 100, plan 50 | The run is due | Nothing moves; `savings.ruleSkipped` |
| `SAV-011/a` | A goal locked until July | The exit is asked at 10:00 | Withdrawal is refused with `WLT-2001` until 10:00 next day, then allowed without penalty |
| `SAV-021/a` | Balance 10,000.00, rate 7.3%, `actual_365` | 30 days are accrued | Accrued 60.000000000000; recalculation gives the same |
| `SAV-022/a` | Accrued 60.00, tax 5% | The posting job runs twice | One `interest` movement: gross 60.00, tax 3.00, net 57.00 |
| `SAV-032/a` | A connected deposit opening with no answer; the money is reserved | The enquiry finds it open | State `open`; money booked once |
| `SAV-034/a` | A deposit ending on 10 May | The choice is changed on 10 May | `WLT-2003` |
| `SAV-036/a` | An end date on a holiday | The day passes | Paid on the next business day with one more day of interest |
| `SAV-038/a` | Terms forbid partial closing | Half is asked for | `WLT-2004`; deposit `open` |
| `SAV-041/a` | 4 of 5 members accepted | The chair changes the contribution | All acceptances are discarded; group `forming` |
| `SAV-045/a` | A request where the chair is the receiver | Treasurer and one member approve | Still `approving`; a second member's approval is needed |
| `SAV-046/a` | Balance 1,000; two requests of 700 | Both are approved at once | One is `paid`, the other `failed` with `WLT-2014` |
| `SAV-042/a` | A payout is `approving` | A change of the order is voted | `WLT-2012` |
| `SAV-049/a` | A due of 100 unpaid, grace 3 d, late fee 5 | 4 days pass | Due `late`, fee 5 charged, solidarity rule applied |
| `SAV-052/a` | A member dies with a share of 300 | Another member asks to receive it | Refused; kept until staff release it |
| `SAV-061/a` | An insurance quote past its end | The sale is approved | `WLT-2020`; nothing charged |
| `SAV-062/a` | The premium is reserved and `BuyPolicy` times out | The enquiry shows the policy | State `active`; the premium is booked once |
| `SAV-067/a` | A child's goal with a guardian rule | The child reaches majority | Control moves to the holder; the rule is `ended` |
| `SAV-069/a` | A member with a basic phone | The member votes by USSD with PIN | The vote counts |

## 14. Decisions taken here

| Decision | Reason | How to change it |
|---|---|---|
| Interest is posted monthly for goals and at closing or maturity for deposits, or as the terms say | Matches delivered movement journals | Product terms |
| A rule moves the whole amount or nothing | A part surprises the customer | `SAV-008` |
| The draw uses a server commitment and one number per member | Neither the server nor a member can steer the result | `SAV-043` |
| The receiver's approval never counts and officers cannot be one person | Protects against pressure and self-dealing | `SAV-045` |
| Premiums use `partner_payment`, and money from the insurer arrives as `partner_payout` | An insurer is a partner with an account of its own, not a biller | — |
| Deposits end on the next business day with interest for the extra day | No loss to the customer | `SAV-036` |
| `OpenDeposit` is confirmed as `savings_put_in`, `CloseDeposit` as `savings_take_out`, `BuyPolicy` as `payment_partner` | The act of a payment follows from its movement type | [proofs](../contracts/proofs.md) §2.1 |
| The interface treats every operation of a row "`session`, `approve` to …" as content-dependent; the module demands the approval only for what the words name, never to pause or cancel | Pausing stays as easy as `SAV-002` demands | §6 |
| A rule names its source wallet; a deposit is opened with the terms version and rate that were shown, and other values are refused (`WLT-2006`) | `SAV-004`, `SAV-005` and `SAV-030` need both | §2.2, §2.4 |
| Only the guardian changes a child's goal, checked again with `party.CheckRight`; a person who acts for a company has no right on any goal | Nobody else is named | `SAV-067` |
| Goals go to the child after `party.relationEnded` of a guardian with the reason `majority`, and only once `parties` names no guardian any more; any other end of a guardianship changes nothing | An event alone gives no right (`ARC-077`); a child with a new guardian is still a child | `SAV-067` |
| A lock until a date is never exchanged for a lock until the target; a target-locked goal opens once the target was reached, and a raised target locks it again | An exchange or a lower target would shorten the lock | `SAV-010` |
| `UpdateGoal` and both exit operations are declared with steps outside (`ACTS`), so rights and balance are asked before the transaction; the database checks person, state and lock again | No module is asked inside a transaction | proto |
| Resuming a paused rule needs an approval, as creating does | It lets money move again | `SAV-002` |
| Ending a rule needs an approval, pausing it a session: whoever wants the money to stop at once pauses, also with a locked PIN | Some countries demand a second factor for the withdrawal of a standing payment ([W-0023](../adr/w-0023-ending-a-saving-rule.md)) | — |
| A plan missed on its day runs later in the same period, never for a day before the rule was made; a month end moves at most `max_per_run`; differences of a skipped round-up are not collected later | A rule moves what was approved, at most once | `SAV-003`, `SAV-006`, `SAV-008` |
| A connected deposit does not renew; cooling off pays the principal without interest; a deposit has the one rate of the band of its amount | The provider port names no renewal; the whole amount paid in | `SAV-037`, `SAV-070` |
| Accrued interest is cut off after the twelfth decimal; gross and tax are rounded half to even; rates and tax are refused below zero and above the whole | Never pays more than earned on a day; no negative interest | `SAV-021`, `SAV-022` |
| A posting is the rounded sum of all days to its date less the gross already posted; a difference below zero waits for the next posting | Daily accrual, postings and corrections add up exactly | `SAV-025` |
| Which approvals count for a group payout (`SAV-045`): Only `DecideGroupRequest` approvals, all over the same content; the approval of `RequestGroupPayout` does not count. Needed: the larger of 3 and the rules, never more than the other active members; restricted or newly appointed persons do not lower it | Stricter reading of a gap | Change this row and the code |
| Votes (`SAV-042`, `SAV-051`): The number of the rules, never less than a majority of the voters. A vote on rules cannot change period, start date or payout order | Stricter reading of a gap | Change this row and the code |
| `InviteMember`, `CancelGroup`: when `approve` is demanded: Once another member has accepted, and for `InviteMember` in an active group | Stricter reading of a gap | Change this row and the code |
| Drawn order (`SAV-043`): HMAC-SHA-256 over the 16 bytes of the party ID, then all numbers in ID order; the secret is made by the database side and shown after the start only | Stricter reading of a gap | Change this row and the code |
| Rotation: Only the member whose turn it is can be the receiver | Stricter reading of a gap | Change this row and the code |
| Leaving share (`SAV-050`): `leavingShare` of what the member paid in, without late fees and payouts, less what is owed, never above the free money | Stricter reading of a gap | Change this row and the code |
| Dispute (`SAV-054`): §6 has no operation to open one: the module only marks a line when `support` says so | Stricter reading of a gap | `operations` of §6 |
| A sale never gives the consent to renew: `autoRenew` of `BuyPolicy` is not acted on; only `SetAutoRenew` with its own approval does | "Approved separately" | `SAV-063` |
| A product with one premium or a yearly one cannot be sold: the interface has no such frequency | Unknown stays unknown | proto |
| A payment of an insurer passes by itself once for a claim at the decided amount, and once for a cancelled policy up to the premiums paid; every other is held for staff | A claim paid twice or with another amount | `SAV-065` |
| An insurer that confirms another price gets nothing booked; staff are informed | Only the price shown was approved | `SAV-062` |
| A claim is taken for an active or ended policy, for a day within the paid cover and not after today | `WLT-2022` | `SAV-065` |
| At closing, a goal with money stays open (its rules end); nothing is paid out or cancelled for the person, it is listed as owed | Closing moves no money and asks no consent | `SAV-068` |
| Goal charts, forecast line and draw check are not on the pages; a new goal is not offered | The phone computes nothing and no operation gives a reference for a goal name | Name the operation that stores a name |
| `SAV-069`: on the channel USSD every read of a goal, group or deposit balance asks `identity` whether the PIN opened the private pages, and `savings.CastVote` whether the PIN of this approval was verified; until that port is joined both are refused. Put in, take out and contribute carry the PIN of `movement`. The menu belongs to the USSD gateway | `IDN-111` | Join the port with `identity` |
| Each product is a document `savings_products` of its own name with all its versions; numbers and first days rise. One fault refuses the release for this module | The terms of a running deposit must stay readable | `SAV-020` |
