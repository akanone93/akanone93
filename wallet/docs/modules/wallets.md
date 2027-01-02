# Wallets (`WAL`)

A wallet is a store of money of one owner in one currency. The module opens, restricts and closes wallets of every kind, and gives all other modules one interface for balances, holds and postings that works the same whether the money is kept in the own ledger or in the wallet system of the bank. It proves every business day that the money of all customers is covered by money on safeguarded bank accounts, and it looks after wallets that nobody uses any more.

| | |
|---|---|
| Module | `wallets` · prefix `WAL` · risk High |
| Depends on | `ledger`, `connectors` (types `wallet_provider` and `core_banking`), `configuration`, and `party.CheckRight` |
| Used by | `movement`, `accounts`, `onboarding`, `settlement`, and every service that opens, shows or uses a wallet |
| Package and schema | `wallet/backend/modules/wallets`, schema `wallet` in `core`; part `engine` |
| Errors | `WLT-1050` to `WLT-1099` |

## 1. Scope

**In:** wallets of eight kinds, their owners, holders and numbers; the modes `native` and `connected` behind one interface; balances, holds and entries of a wallet; restrictions and amounts blocked by order; joint wallets, wallets of minors, death of the owner; the safeguarding proof and the cover at the start of each business day; dormancy and unclaimed money; closing.
**Out:** journals and proof of the ledger (`ledger`), payments (`movement`), fees and limits, also on the balance (`pricing-limits`), persons and relations (`parties`), the view of everything a customer holds (`accounts`), import and comparison of statements (`settlement`), goals, groups and deposits (`savings`), messages (`messages`).

## 2. Data

The schema `wallet` holds no name, telephone number or free text. Documents and outside accounts are references, reasons are codes. The written reason of a member of staff stands in the audit trail.

### 2.1 `wallet`

| Field | Type | Notes |
|---|---|---|
| `id` | `wal_` ID | |
| `kind`, `purpose` | codes of §15.1 | |
| `owner_ref` | `pty_`, `agt_`, `mer_`, `biz_` or `grp_` ID, or `system` | One owner, written at the opening. Never changes (`WAL-010`) |
| `party_id` | `pty_` ID or empty | Party behind the owner reference. After a merge the old ID stands for the surviving party (`PTY-035`) |
| `owner_kind`, `level`, `party_state` | codes | Copies from the opening and from the events of `parties`; never a source for other modules |
| `opening_class`, `opening_hash`, `cause_id` | code, SHA-256, `cau_` ID | Evidence of the opening (§15.1) and its cause |
| `currency` | text | One currency for life |
| `number` | text | Visible number for receiving money (§4.4) |
| `state` | §3.1 | |
| `blocked_sides` | `none`, `outgoing`, `incoming`, `both` | Union of all active restrictions |
| `signing` | `single`, `any_one`, `all` | Who must approve a debit of a joint wallet |
| `is_default` | boolean | Receives money that names only owner and currency |
| `account_id` | `lac_` ID or empty | Account in the ledger. Empty when the balance is kept by the provider |
| `unsettled_account_id` | `lac_` ID or empty | Kind `merchant`: account `2210`, in both modes in the own ledger |
| `provider_ref` | text(64) or empty | Connected mode: reference in the bank's wallet system |
| `open_key` | UUID | Key of the opening; kept as long as the wallet |
| `last_activity_on` | date | Last act of the owner (`WAL-060`). Written at most once a day |
| `dormant_on`, `unclaimed_on` | dates or empty | |
| `opened_at`, `activated_at`, `closed_at`, `etag` | instants, version | |

### 2.2 `holder`

| Field | Type | Notes |
|---|---|---|
| `wallet_id`, `party_id` | IDs | |
| `right` | `owner`, `joint_holder`, `guardian` | |
| `relation_id` | `rel_` ID or empty | The relation in `parties` that proves the right |
| `state` | `asked`, `active`, `declined`, `ended` | |
| `accepted_at`, `ended_at` | instants or empty | |

### 2.3 `restriction`

| Field | Type | Notes |
|---|---|---|
| `id`, `wallet_id` | UUID, `wal_` ID | |
| `source` | §15.2 | Only the source that set it can lift it |
| `side` | `outgoing`, `incoming`, `both`, `amount` | |
| `amount`, `collected` | `Money` or empty | Side `amount`: the ordered amount and the part held so far |
| `reason_code`, `reason_class` | codes | The class is what the customer may know |
| `order_ref` | `cas_` ID or number of the order | Mandatory for the sources `risk` and `order` when set by staff |
| `starts_at`, `ends_at` | instants | `ends_at` is empty until somebody lifts it |
| `review_on` | date or empty | Mandatory for the sources `staff`, `risk` and `order` |
| `set_by`, `lifted_by` | principals | Two staff IDs and the `chg_` ID where §15.2 asks for two people |
| `state` | `active`, `lifted`, `ended` | `ended` when `ends_at` has passed |

### 2.4 `wallet_hold`

| Field | Type | Notes |
|---|---|---|
| `hold_id` | `hld_` ID | |
| `wallet_id`, `amount`, `captured`, `released` | | |
| `reason_code` | `payment`, `card`, `review`, `order`, `closing` | |
| `movement_id` or `restriction_id` | ID | Exactly one of the two |
| `expires_at` | instant | For the reason `order` the customer sees the review date instead |
| `provider_hold_ref`, `statement_hash` | text(64), SHA-256, or empty | Connected mode: reference at the provider; hash of its signed statement `hold` ([proofs](../contracts/proofs.md) §8) |
| `state` | as in [ledger](ledger.md) §3.2 | |

### 2.5 `posting_step` and `last_balance` (connected mode)

| Field | Type | Notes |
|---|---|---|
| `step.key` | UUID | Request key of the call to the provider |
| `step.movement_id`, `step.operation`, `step.content_hash` | | |
| `step.state` | `recorded`, `sent`, `done`, `refused`, `unknown` | |
| `step.provider_posting_ref`, `step.booked_at` | text(64), instant | |
| `last_balance.wallet_id`, `booked`, `available`, `provider_state` | | The last answer of the provider |
| `last_balance.as_of`, `read_at` | instants | |

### 2.6 `safeguard_proof`

| Field | Type | Notes |
|---|---|---|
| `business_date`, `currency`, `version` | | Key |
| `kind` | `daily`, `start_of_day`, `on_demand` | |
| `accounts` | list | Per safeguarded bank account: `lac_` ID, statement number and version, balance of the statement, balance of the account `1000`, unexplained difference |
| `items` | list | Side, amount, date, code, `mov_` or `exc_` ID. Together they explain the difference |
| `on_its_way_in`, `on_its_way_out`, `cover`, `interest_owed`, `required`, `own_money` | `Money` | §4.3. `own_money` may be below zero |
| `result` | `covered`, `short`, `differs`, `incomplete` | |
| `missing` | list of `lac_` IDs | Accounts without a statement |
| `made_at` | instant | |

### 2.7 `unclaimed_item`

| Field | Type | Notes |
|---|---|---|
| `id`, `wallet_id`, `party_id` | UUID, IDs | |
| `amount` | `Money` | |
| `cause` | `dormancy`, `return_to_closed_wallet` | The second comes from `MOV-045` |
| `movement_in`, `movement_out` | `mov_` IDs or empty | |
| `claimed_at`, `claimed_by` | instant, principal | |
| `handed_over_on`, `authority_ref` | date, text | |
| `state` | §3.3 | |

### 2.8 `estate`

| Field | Type | Notes |
|---|---|---|
| `id`, `party_id` | UUID, `pty_` ID | The person who has died |
| `shares` | list | Receiver (`wal_` or `xac_` ID), share in `Ppm`, amount, movement ID, state `waiting`, `paid`, `failed` |
| `documents` | list of references | |
| `prepared_by`, `approved_by`, `change_id` | `stf_` IDs, `chg_` ID | |
| `state` | `prepared`, `rejected`, `released`, `paid` | |

## 3. States

### 3.1 Wallet

```mermaid
stateDiagram-v2
  [*] --> pending
  [*] --> active
  pending --> active
  pending --> closed
  active --> restricted
  restricted --> active
  active --> dormant
  restricted --> dormant
  dormant --> active
  dormant --> restricted
  active --> closed
  restricted --> closed
  dormant --> closed
  closed --> [*]
```

`closed` is final. `blocked_sides` tells whether a restricted wallet can still send or receive. A dormant wallet can have further restrictions; the state then stays `dormant` and the list shows all of them.

| From | To | When |
|---|---|---|
| — | `pending` | `wallet.Open`, and a holder must still accept or the provider has not confirmed |
| — | `active` | `wallet.Open`, and nothing is missing |
| `pending` | `active` | Every holder has accepted and the provider has confirmed |
| `pending` | `closed` | A holder declines, the provider refuses, or `wallet.pendingMax` has passed |
| `active` | `restricted` | The first restriction of a side starts |
| `restricted` | `active` | The last restriction of a side ends |
| `active`, `restricted` | `dormant` | No activity for `wallet.dormantAfter` |
| `dormant` | `active` | The owner confirms with `wallet.Reactivate`, or an accepted claim is paid back |
| `dormant` | `restricted` | As before, while another restriction is still active |
| `active`, `restricted`, `dormant` | `closed` | `wallet.Close` or closing of the relationship, with no obstacle left |

### 3.2 Restriction

| From | To | When |
|---|---|---|
| — | `active` | `starts_at` is reached |
| `active` | `lifted` | The source lifts it |
| `active` | `ended` | `ends_at` has passed |

`lifted` and `ended` are final. The same block set again is a new restriction.

### 3.3 Unclaimed money

| From | To | When |
|---|---|---|
| — | `kept` | The posting to account `2600` is made |
| `kept` | `claimed` | A claim of the owner or the heirs is accepted |
| `claimed` | `paid` | The payment of the claim is posted |
| `claimed` | `kept` | The payment of the claim was refused or has failed |
| `kept` | `handed_over` | The payment to the authority is posted |
| `handed_over` | `kept` | The authority has paid the money back after a claim |

`paid` is final.

### 3.4 Estate

| From | To | When |
|---|---|---|
| — | `prepared` | Staff enter documents and shares |
| `prepared` | `rejected` | The second person declines |
| `prepared` | `released` | The second person approves |
| `released` | `paid` | Every share is paid |

`rejected` and `paid` are final. A share that has failed can be released again with another receiver.

## 4. How it works

### 4.1 One interface, two implementations

Every module reads and changes balances only through the interface `WalletProvider`. The setting `wallet.mode` decides who answers: `native` the module `ledger`, `connected` the bank's wallet system through a connector of the type `wallet_provider`. A caller cannot see the difference.

| Operation | Request | Answer | Refusals | Guarantees |
|---|---|---|---|---|
| `OpenWallet` | `key`, wallet ID, kind, currency, owner kind, level | `done` with the state of both sides | `WLT-1055` | Never two accounts for one key or one wallet |
| `CloseWallet` | `key`, wallet ID, `commit_with` | `done` | `WLT-1010` | Only with a balance of zero and no active hold |
| `GetBalance` | wallet ID | Booked, held, available, blocked sides, `as_of`, `stale` | — | One consistent state; `stale` marks last known values |
| `ListEntries` | wallet ID, date range, page | Entry ID, movement ID, type, side, amount, booked balance after it, business date, value date, origin | — | Every entry once, newest first, always in the same order |
| `PlaceHold` | `key`, wallet ID, amount, reason code, end, movement or restriction ID, `approved_by`, `commit_with`; `hold_id` to prolong | `done` with hold ID and available amount | `WLT-1002`, `WLT-1003`, `WLT-1004` | The available balance falls at once. A prolonged hold is never released in between |
| `CaptureHold` | `key`, hold ID, movement ID, type, `lines`, `release_rest`, `commit_with` | `done` with posting ID, time and balances | `WLT-1006`, `WLT-1007` | Hold and posting change together or not at all |
| `ReleaseHold` | `key`, hold ID, amount or all, `commit_with` | `done` with available amount | `WLT-1006` | A repeat releases nothing more |
| `Post` | `key`, movement ID, type, `lines`, value date, `approved_by`, `commit_with` | `done` with posting ID, time and balances | `WLT-1002`, `WLT-1003`, `WLT-1004` | All lines or none. No balance falls below what its account allows |
| `Reverse` | `key`, posting ID, `lines` or all, reason code, `commit_with` | `done` with posting ID, time and balances | `WLT-1003`, `WLT-1009` | Complete at most once. Parts never add up to more than the original |
| `GetPosting` | `key` | The answer of the request with this key, or `not_known` | — | `not_known` only when it is certain that nothing was carried out |

- Every change answers `done`, `refused` with a code, or `unknown`. A caller handles all three in both modes.
- `lines` name wallet, or account code and owner reference, side and amount, as the movement definition gives them.
- `approved_by` lists the parties who confirmed, each with the hash of the evidence that `identity` has checked. It is empty for rules, schedules and staff. The module uses it for joint wallets (`WAL-041`) and for activity (`WAL-060`).
- `commit_with` holds the changes of the caller that become final together with the result, for example state, counters and events of a movement.
- The module refuses with its own codes of §8. The codes of the ledger in the table are the same in both modes; the module translates the codes of the provider.

### 4.2 What is different in connected mode

| Subject | `native` | `connected` |
|---|---|---|
| Record of a balance | The account of the wallet in the own ledger | The wallet in the bank's system |
| A posting | One database transaction with journal, hold and `commit_with` | A recorded step, a call outside any database transaction, then one database transaction with mirror journal, result and `commit_with` |
| Own ledger | Every line | Every line as well, but the lines on wallets go to one **mirror account** for each account code and currency, with the policy `unbounded` |
| Fees, taxes, commission, unsettled money of merchants, reserve, accounts of networks | Own ledger | Own ledger, unchanged |
| Lines sent to the bank's system | — | The lines on wallets, and the rest of each currency as one line on the collecting wallet of the institution |
| Longest life of a hold | `ledger.holdMaxLifetime` | Feature `hold_max_lifetime` of the connector; the module prolongs in time |
| Dormancy | §5.6 | §5.6, or the rule of the bank's system; its state then counts as a restriction of the source `provider` |
| Cover for the guard | Statement of the watch | Signed statement `hold` of the connector for each hold ([guard](guard.md) §4.3) |
| Permit of the guard | Only where money leaves the cell | For every posting in the bank's system, exit `wallet` ([guard](guard.md) §4.9). A movement with several receivers is several postings, each with one paying and one receiving wallet |
| Safeguarding | Proof of §4.3 | The bank's system holds the money. The proof covers what the own ledger keeps; `settlement` compares the mirror accounts with the entries of the provider every business day |

A transfer of ETB 100.00 with a fee of ETB 1.00 and a tax of ETB 0.15 in connected mode:

| Place | Lines |
|---|---|
| Bank's system | Dr sender 101.15 · Cr receiver 100.00 · Cr collecting wallet 1.15 |
| Own ledger | Dr mirror `2000` 101.15 · Cr mirror `2000` 100.00 · Cr `4000` 1.00 · Cr `2500` 0.15 |

**Order of the steps in connected mode.** The bank's system books each posting completely or not at all, but a movement can need more than one. The order is chosen so that nothing has to be taken back:

| No. | Step | If it is refused |
|---|---|---|
| 1 | Check every receiver and place the hold for the whole amount at the payer | The movement is `refused`; nothing has happened |
| 2 | Only where money goes on to another system: the payment outside, covered by the hold | The hold is released; the movement is `failed` |
| 3 | One posting that uses the hold: from the payer to the single receiver, or to the collecting wallet where there are several receivers or the money has gone outside | Cannot fail for lack of money. If the bank's system refuses nevertheless, the hold stays and staff are alerted |
| 4 | Only with several receivers: one posting each from the collecting wallet | The other receivers get their money. The part of this one stays in the collecting wallet, is booked to `2900`, and staff decide |
| 5 | Own journal, state and events in one transaction; the movement is `completed` | — |

From step 3 on the movement only goes forward. Until step 5 the customer sees "in progress".

### 4.3 The safeguarding proof

The money of all customers lies on bank accounts that are separate from the institution's own money. The proof compares both sides for each currency at the end of each business day.

| Term | Definition |
|---|---|
| **Statement** | Sum of the closing balances on the statements of all accounts in `wallet.safeguardAccounts` |
| **Difference** of a bank account | Balance of the statement minus the balance of its account `1000`. Items that name a movement or an exception explain it; the rest is the **unexplained difference** |
| **On its way in** | Balances of the accounts in `wallet.safeguardCounting` (`1100`, `1110`, `1120`, `1200`): money that others still have to pay in. A part older than the age given there does not count; a part that the statement already shows does not count again |
| **On its way out** | Balances of `2400`, `2410`, `2420`, `2500`, `2510` and `2900`: money on the bank accounts that no longer belongs to a wallet. A payment that the ledger has booked and the statement does not show yet is added |
| **Cover** | Statement + on its way in − on its way out |
| **Required** | Balances of `2000`, `2010`, `2020`, `2030`, `2050`, `2100`, `2110`, `2200`, `2210`, `2220`, `2300` and `2600`, and interest that belongs to others (`WAL-055`) |
| **Own money** | Cover − required. It pays for loans, for money owed by customers and for provisional credits, and must never be below zero |

| Result | Condition |
|---|---|
| `covered` | Own money is zero or more, and every unexplained difference is within `wallet.safeguardTolerance` |
| `short` | Own money is below zero, and every difference is explained |
| `differs` | An unexplained difference is above the tolerance, whatever the own money is |
| `incomplete` | The statement of at least one account is missing |

Example for one currency, in ETB:

| Line | Amount |
|---|---|
| Statement: bank A 7,200,000.00, bank B 3,000,000.00 | 10,200,000.00 |
| Account `1000`: bank A 7,150,000.00, bank B 3,000,000.00. Difference 50,000.00, explained by one transfer of a customer that the ledger books on the next day | |
| On its way in: `1200` holds 80,000.00, of which the statement already shows 50,000.00 | + 30,000.00 |
| On its way out: `2400` 120,000.00, `2500` 10,000.00 | − 130,000.00 |
| Cover | 10,100,000.00 |
| Required: customers 9,000,000.00, float 500,000.00, merchants 400,000.00, unclaimed 100,000.00 | 10,000,000.00 |
| Own money; result `covered` | 100,000.00 |

`settlement` imports each statement once, by `core_banking.GetStatement` or as a file, compares it line by line, and hands balance and items over with `wallet.PutStatement`. For the check at the start of the business day and for a proof on demand, this module reads the balance of each bank account itself, with `core_banking.GetBalance`, and uses the present balances of the ledger.

### 4.4 Wallet number

| `wallet.numberFormat` | Form | Use |
|---|---|---|
| `own` | 12 digits by default: ten random digits, of which the first is not 0, and two check digits by ISO 7064 MOD 97-10. Example: `4719 3058 2684` | Money moves inside the institution |
| `national` | Account number of the country with bank code and its own check rule, as the country pack defines it | Other banks send money to the wallet |

The telephone number of the owner can serve as an alias: `transfers` finds the party through `parties`, and this module answers which wallet receives.

### 4.5 Movements and uses that belong to other modules

- This module never calls `movement`. When a balance must move because of dormancy, a claim, an estate or the hand-over to the authority, it publishes an event. `settlement` then reads the item from this module and submits a movement of the type `dormancy_transfer` (§15.3) with the ID of the item as key. This module learns the result from the events of `movement`.
- The module declares the interface `WalletUse` with the operation `ListUses(wallet)`. Every module that ties something to a wallet implements it: `cards`, `lending`, `savings`, `transfers`, `payments`, `agents`, `merchants` and `business`. The answer is a list of kind, ID and next step.
- Items for staff go to the interface `StaffQueue` ([operations](operations.md)), with the kind `wallet_review`.

## 5. Requirements

### 5.1 Opening and owner

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `WAL-001` | When `wallet.Open` names key, owner, kind, purpose and currency, the module **MUST** store wallet, ledger account, number, evidence, cause and event in one database transaction, or nothing. | I, F | High | WIP |
| `WAL-002` | The same key, or a further opening where §15.1 allows one wallet, **MUST** return the existing wallet, also when both arrive at the same moment. The same key with other content **MUST** give `WLT-0007`. | P, I, F | High | WIP |
| `WAL-003` | If the evidence of §15.1 is missing or belongs to somebody else, the owner is not active, or kind or currency is not offered, then the module **MUST** refuse with `WLT-1055`; above `wallet.maxPerParty` with `WLT-1050`. | S, U, I | High | WIP |
| `WAL-004` | A `pending` wallet **MUST NOT** send or receive money (`WLT-1053`). If an acceptance or the confirmation of the provider is missing after `wallet.pendingMax`, then the module **MUST** close it. | F, I | High | WIP |
| `WAL-005` | A wallet number **MUST** be unique in the cell, carry valid check digits and never be given again, also after closing. | P, I | Medium | WIP |
| `WAL-010` | The owner **MUST** be written at the opening with class and hash of the evidence and **MUST NOT** change afterwards, also not by staff, a merge or a migration (`WLT-1057`). The watch checks the owner of every account ([watch](watch.md) §4.2); the guard lets money leave only for this owner (`GRD-020`). | S, P, I | High | WIP |
| `WAL-011` | For a person the module **MUST** answer only when the pass fits and the person is owner or active holder, or `party.CheckRight` confirms the right. Otherwise the answer **MUST** be `WLT-0004`, as for a wallet that does not exist. | S, I | High | WIP |

### 5.2 One interface for both modes

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `WAL-020` | Every other module **MUST** read and change balances only through `WalletProvider` and the operations of §6. No answer, event or error **MUST** tell the mode; both modes pass one suite (`VER-111`). | C, R | High | WIP |
| `WAL-021` | `wallet.GetBalance` **MUST** return booked, held and available amount, blocked sides, time, and each active hold with amount, reason code and end, all from one consistent state. | I, E | High | WIP |
| `WAL-022` | If the provider does not answer in time, then the module **MUST** return the last known values with their time, marked `stale`. It **MUST NOT** decide on a hold or posting with stale values. | F, C | High | WIP |
| `WAL-023` | Before every hold and posting the module **MUST** check state, blocked side and minimum balance itself, in both modes with the same code. Of debits at the same moment, only those that the available amount covers **MUST** succeed. | P, I, F | High | WIP |
| `WAL-024` | In connected mode each change, also an opening, **MUST** be recorded with its key before the call. If the answer is lost, then the module **MUST** return `unknown`, keep the amount reserved and ask with `GetPosting`; it **MUST NOT** repeat the change with a new key. | F, C | High | WIP |
| `WAL-025` | In connected mode a hold **MUST** count only with the signed statement `hold` of the connector for this account, movement, amount, currency and end. If it is missing or differs, then the module **MUST** release the hold, refuse with `WLT-1060` and raise an alert. | S, C | High | WIP |
| `WAL-026` | A hold **MUST** be prolonged before it ends at the provider. If this fails, then the module **MUST** tell the module that placed it before the end, so that no money leaves without a hold. | F, C | High | WIP |
| `WAL-029` | In connected mode the steps of a movement **MUST** run in the order of §4.2. After the first posting that uses the hold, the movement **MUST NOT** end as `failed`, `cancelled` or `expired`, and it **MUST** become `completed` only when every posting is `done` or its part stands on `2900` with an exception. | P, F, C | High | WIP |
| `WAL-028` | In connected mode the module **MUST** hand a posting, a use of a hold and a reversal to the connector only with instruction and permit of the exit `wallet`. If the guard refuses, then nothing **MUST** be posted, neither at the provider nor in the own ledger. | I, S | High | WIP |
| `WAL-027` | In connected mode the module **MUST** find changes made through other channels of the bank within `wallet.providerSync` for wallets in use, and publish `wallet.balanceChanged`. | C, I | Medium | WIP |

### 5.3 Restrictions

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `WAL-030` | One person with the right, or a module named in §15.2, **MUST** be able to restrict a wallet with reason, side and end. The restriction **MUST** act on every hold and posting that starts after its transaction. | S, I, F | High | WIP |
| `WAL-031` | A hold placed before the restriction **MUST** still be captured or released. If a new hold or posting uses a blocked side, then it **MUST** be refused with `WLT-1051`. | P, I | High | WIP |
| `WAL-032` | Only the source that set a restriction **MUST** be able to lift it; where §15.2 asks for two people, the module **MUST** check both signatures itself (`STF-030`); otherwise `WLT-1056`. A side that another restriction blocks **MUST** stay blocked. | S, P, I | High | WIP |
| `WAL-033` | When an order names an amount, the module **MUST** hold the available money above `wallet.protectedAmount` up to this amount, add later credits until it is reached, and leave the rest usable. | P, I | High | WIP |
| `WAL-034` | A restriction of the sources `staff`, `risk` and `order` **MUST** have a review date at most `wallet.restrictionReview` ahead. On this date an item **MUST** go to staff, and the restriction **MUST** stay. | I, F | Medium | WIP |
| `WAL-035` | The event about a restriction **MUST** carry only the reason class. If the reason is a suspicion, then the class **MUST** be `under_review`, and no answer **MUST** name a case. | S | High | WIP |
| `WAL-036` | While a stop order covers the wallet, its party or this module, every change **MUST** be refused with `WLT-0018`. Nothing in this module **MUST** be able to end it. | S, F | High | WIP |

### 5.4 Joint wallets and wallets of minors

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `WAL-040` | A joint wallet **MUST** become `active` only when every holder has confirmed it personally. If one declines, then it **MUST** be closed. | I, E | High | WIP |
| `WAL-041` | A debit of a joint wallet **MUST** carry the confirmations that `signing` asks for: the owner, any holder or all holders; otherwise `WLT-1058`. | S, P | High | WIP |
| `WAL-042` | Any one holder **MUST** be able to raise `signing` to `all` at once. Lowering it, or ending the right of a holder who does not agree, **MUST** need the confirmation of all holders. | S, E | High | WIP |
| `WAL-043` | A wallet of a minor **MUST** have the minor as owner and at least one guardian with an active relation. If the last relation ends before majority, then outgoing money **MUST** be blocked until a new guardian is active. | I, S | High | WIP |

### 5.5 Safeguarded money

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `WAL-050` | After each `ledger.dayClosed` the module **MUST** make the proof of §4.3 for each currency within `wallet.proofDeadline`, from the stored closing balances. The same inputs **MUST** give the same result. | P, I, F | High | WIP |
| `WAL-051` | If the result is `short` or `differs`, then the module **MUST** alert finance at once, name the missing or unexplained amount, and report no own money as free, so that none is taken out before a proof is `covered`. | I, E | High | WIP |
| `WAL-052` | At `wallet.coverCheckTime` of each business day the module **MUST** check the cover again with present balances. If money is still missing at `wallet.coverDeadline`, then an alert of the highest level **MUST** go to finance and compliance. | I, F, E | High | WIP |
| `WAL-053` | If the statement of an account is missing, then the result **MUST** be `incomplete` and name the account. A statement that arrives or is corrected later **MUST** lead to a new version; the earlier one stays. | I, F | High | WIP |
| `WAL-054` | `wallet.PutStatement` **MUST** accept each version of a statement once and only from `settlement`. If its opening balance is not the closing balance before it, then it **MUST** be refused with `WLT-1064`. | I, S | High | WIP |
| `WAL-055` | Interest that a bank pays on a safeguarded account **MUST** belong to whom `wallet.safeguardInterest` names. The part of customers or of an authority **MUST** count as required money until it is paid on. | U, I | Medium | WIP |

### 5.6 Unused wallets and unclaimed money

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `WAL-060` | Only an act of the owner **MUST** count as activity: a confirmed movement, a used payer code or `wallet.Reactivate`. Incoming money, fees, interest, schedules and acts of staff **MUST NOT** count. | U, I | Medium | WIP |
| `WAL-061` | The module **MUST** publish `wallet.dormancyNear` once at each time of `wallet.dormancyNotice`, and none after an act of the owner. | F, I | Medium | WIP |
| `WAL-062` | When `wallet.dormantAfter` has passed, the module **MUST** set `dormant`, refuse outgoing money with `WLT-1052` and book incoming money. The state **MUST NOT** cause a charge. | I, F | High | WIP |
| `WAL-063` | `wallet.Reactivate` **MUST** need a confirmation of the owner and a verified identity that is still valid, and **MUST** act at once. | E, S | High | WIP |
| `WAL-064` | When `wallet.unclaimedAfter` has passed, the module **MUST** create one item and publish `wallet.unclaimedDue`. The amount in `2600` **MUST** stay assigned to wallet and owner. | I, F | High | WIP |
| `WAL-065` | The owner **MUST** be able to claim kept money at any time with a confirmation, in the app and on USSD. If somebody else claims it, then documents and two staff **MUST** prove the right; otherwise `WLT-1061`. | E, S | High | WIP |
| `WAL-066` | If reactivation, claim and hand-over of the same money arrive at the same moment, then exactly one **MUST** win. An item **MUST** be paid at most once. | P, F | High | WIP |
| `WAL-067` | Where `wallet.handOver` is on, two staff **MUST** sign the list of items for the authority. An item **MUST** become `handed_over` only when the payment is completed, and **MUST** stay claimable. | I, E | High | WIP |

### 5.7 Death, closing and service levels

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `WAL-070` | When `party.statusChanged` says `deceased`, the module **MUST** block outgoing money of all wallets of the party within 60 s and end its rights in wallets of others. Joint wallets **MUST** follow `wallet.jointOnDeath`. | I, F | High | WIP |
| `WAL-071` | An estate **MUST** be paid only after documents and shares were entered and a second person has signed. If the shares do not add up to the whole, then the module **MUST** refuse with `WLT-1063`. | S, P | High | WIP |
| `WAL-072` | If the payment of a share fails, then its money **MUST** stay in `2600` without effect on the other shares. Another receiver **MUST** need new signatures. | F, S | High | WIP |
| `WAL-080` | If a hold, a restriction of `risk`, `order` or `party`, or a use reported by `WalletUse` exists, then `wallet.Close` **MUST** be refused with `WLT-1062` and every obstacle with its next step; if money is left, with `WLT-1010`. | I, E | High | WIP |
| `WAL-081` | If money arrives while a wallet is being closed, then either the money **MUST** be booked and the closing refused, or the wallet closed and the money refused. | P, F | High | WIP |
| `WAL-082` | As a `ClosureParticipant` the module **MUST** list balances, holds, orders, joint wallets and unclaimed money, and **MUST** close all wallets of the party, also when the call is repeated after a crash. | I, F | High | WIP |
| `WAL-083` | A closed wallet **MUST** stay readable for its owner and for staff until its retention ends. Money returned to it (`MOV-045`) **MUST** become an item of §2.7. | I | High | WIP |
| `WAL-090` | In the levels `tightened` and `safe` of the cell, balances and entries **MUST** stay readable. In `safe` the module **MUST** refuse to open, lift, reactivate and close with `WLT-0017`, and **MUST** still accept a restriction. | F, S | High | WIP |

### 5.8 Replacement of a currency

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `WAL-091` | When a law replaces a currency (`money.replacement`), the module **MUST** carry over every wallet on the named day with one `currency_replacement` movement at the rate of the pack, rounded for each wallet as the pack says, and **MUST** prove that the sum of old and new differs only by the rounding. An interrupted run **MUST** continue without carrying over a wallet twice. Own limits of customers and running mandates **MUST** be converted at the same rate. | P, F, E | High | WIP |
| `WAL-092` | During the period that the pack names, every balance, quote and receipt **MUST** carry the amount in both currencies, and only the one in force **MUST** be payable. | U, C, E | Medium | WIP |
| `WAL-093` | With every proof of §4.3 the module **MUST** make a resolution pack: the claim of each customer by currency, the safeguarded accounts with bank and balance, payments on their way, the last proofs with differences, and a list of contracts, agents, suppliers and responsible persons. Its sums **MUST** equal the proof. | P, I | High | WIP |
| `WAL-094` | The pack **MUST** be encrypted for named persons, **MUST** lie in the archive outside the cell, **MUST** be readable without any part of the wallet system, and **MUST** be handed over within `safeguarding.packHours`. The hand-over **MUST** be exercised once a year. | S, E, R | High | WIP |
| `WAL-095` | Where `safeguarding.insurerFile` names a format, the module **MUST** make the file for the insurer of deposits from the same claims, so that each customer is insured by name. | I, C | Medium | SPEC |
| `WAL-096` | Each day the module **MUST** work out the share of customers' money at each bank and **MUST** alert finance when one is above `safeguarding.bankShareMax`. An institution **MUST** be able to use several banks without a change of program code. | U, I | Medium | WIP |

## 6. Operations

| Operation | Caller | Purpose | Approval |
|---|---|---|---|
| `wallet.Open` | `system`, `customer` | Open a wallet with the evidence of §15.1 | `approve` |
| `wallet.AnswerInvitation`, `SetHolders` | `customer` | Accept or decline a place as holder; change holders or `signing`. An empty list leaves the holders as they are; `no_other_holder` ends all beside the owner | `approve` |
| `wallet.Get`, `List`, `GetBalance`, `ListEntries` | `customer`, `system`, `staff` | State, restrictions, balance with holds, entries | `session`, `permission` |
| `wallet.SetRestriction` | `system`, `staff` | Block a side or an amount | `none`, `permission+reason` |
| `wallet.LiftRestriction` | `system`, `staff` | Lift a restriction of the own source | `none`, `four-eyes+reason` |
| `wallet.Reactivate`, `Claim` | `customer` | Use a dormant wallet again; claim kept money | `approve` |
| `wallet.DecideClaim`, `ReleaseEstate`, `ReleaseHandOver` | `staff` | Claim by somebody else, shares of an estate, list for the authority | `four-eyes+reason` |
| `wallet.ListUnclaimed`, `GetUnclaimed`, `GetEstate` | `system`, `staff` | Facts for the movements of §15.3 | `none`, `permission` |
| `wallet.Close` | `customer`, `system`, `staff` | Close an empty wallet | `approve`, `none`, `four-eyes+reason` |
| `wallet.ListObligations`, `CloseAll` | `system` | `ClosureParticipant` | `none` |
| `wallet.PutStatement` | `system` (`settlement`) | Balance and items of one statement | `none` |
| `wallet.GetSafeguarding`, `RunSafeguarding` | `system`, `staff` | Proofs with own money; proof on demand | `none`, `permission` |

## 7. Events

| Event | When | Content |
|---|---|---|
| `wallet.opened` | A wallet became `active` for the first time | Wallet ID, kind, purpose, owner reference, party ID, currency |
| `wallet.statusChanged` | State or blocked sides changed | Wallet ID, party ID, old and new state, blocked sides, reason class, next step |
| `wallet.closed` | A wallet was closed | Wallet ID, party ID, reason code |
| `wallet.balanceChanged` | A balance changed; at most once a second for each wallet | Wallet ID, booked and available amount, time, movement ID or `other_channel` |
| `wallet.dormancyNear`, `wallet.becameDormant` | Before and at the end of `wallet.dormantAfter` | Wallet ID, party ID, date, next step |
| `wallet.unclaimedDue` | An amount must move to `2600` | Item ID, wallet ID, amount |
| `wallet.claimAccepted`, `wallet.estateReleased`, `wallet.handOverReleased` | Kept money may be paid | ID of item, estate or list; amount |
| `wallet.safeguardingChecked` | A proof was made | Currency, date, version, result, own money |
| `wallet.safeguardingDiffers` | The result is `short` or `differs` | Currency, date, amount, accounts |

## 8. Errors

| Code | Reason | When | Customer sees |
|---|---|---|---|
| `WLT-1050` | `WALLET_LIMIT_REACHED` | `wallet.maxPerParty` is reached | No further wallet can be opened |
| `WLT-1051` | `WALLET_RESTRICTED` | The side is blocked | This wallet cannot be used for this, with the reason class and what to do |
| `WLT-1052` | `WALLET_DORMANT` | Money is to leave a dormant wallet | This wallet was not used for a long time. Confirm to use it again |
| `WLT-1053` | `WALLET_PENDING` | The wallet is not open yet | The wallet is being opened, with what is missing |
| `WLT-1054` | `MINIMUM_BALANCE` | Less than `wallet.minimumBalance` would be left | The amount that can be used |
| `WLT-1055` | `OPENING_REFUSED` | Evidence, owner, kind or currency do not allow it, or the provider refuses | This wallet cannot be opened, with the reason |
| `WLT-1056` | `RESTRICTION_OF_OTHER_SOURCE` | Lifting by another source, or without two signatures | — (staff) |
| `WLT-1057` | `OWNER_FIXED` | An attempt to change an owner | — (fault, alarm) |
| `WLT-1058` | `HOLDER_APPROVAL_MISSING` | A holder has not confirmed | The other holder must confirm this payment |
| `WLT-1060` | `HOLD_NOT_PROVEN` | No fitting statement about the hold | The payment could not be made. Nothing was charged |
| `WLT-1061` | `CLAIM_NOT_PROVEN` | Somebody else claims without proof | A branch can check this claim, with the documents needed |
| `WLT-1062` | `WALLET_IN_USE` | Closing with an obstacle | The list of what to settle first |
| `WLT-1063` | `SHARES_INVALID` | Shares or documents of an estate are not complete | — (staff) |
| `WLT-1064` | `STATEMENT_REFUSED` | Wrong source, or a gap between two statements | — (fault) |

## 9. Settings

| Key | Default | Bounds | Set by | Change |
|---|---|---|---|---|
| `wallet.mode` | `native` | `native`, `connected`; only through a migration run (`MIG-080`) | Institution | Four-eyes |
| `wallet.numberFormat` | `own`, 12 digits | `own` with 10–16 digits, `national` | Country, Institution | Four-eyes |
| `wallet.maxPerParty` | 5 | 1–50 | Institution, Product | Four-eyes |
| `wallet.pendingMax` | 72 h | 1 h–30 d | Institution | Live |
| `wallet.minimumBalance` | 0 | 0–1 daily limit | Product | Dated |
| `wallet.providerSync` | 60 s | 10 s–15 min | Institution | Live |
| `wallet.restrictionReview` | 90 d | 1–365 d | Country, Institution | Four-eyes |
| `wallet.protectedAmount` | 0 | as the law sets it | Country | Dated |
| `wallet.jointOnDeath` | `block` | `block`, `survivor` | Country | Dated |
| `wallet.dormantAfter` | 12 months | 3–36 months | Country, Institution | Dated |
| `wallet.dormancyNotice` | 60, 30 and 7 d before | 1–5 times, 1–180 d | Country, Institution | Dated |
| `wallet.unclaimedAfter` | 5 years | 1–30 years | Country | Dated |
| `wallet.handOver` | off | off, or authority, smallest amount and waiting time | Country | Dated |
| `wallet.safeguardAccounts` | none | at least one for each currency | Institution | Four-eyes |
| `wallet.safeguardCounting` | `1100`, `1120` 2 d; `1110` 3 d; `1200` 1 d | 0–5 business days | Country, Institution | Four-eyes |
| `wallet.safeguardTolerance` | 0 | 0–0.001% of the required money | Country, Institution | Four-eyes |
| `wallet.proofDeadline` | 4 h | 1–12 h | Institution | Live |
| `wallet.coverCheckTime`, `wallet.coverDeadline` | 08:00, 12:00 | any time of the business day | Country, Institution | Four-eyes |
| `wallet.safeguardInterest` | `institution` | `institution`, `customers`, `authority`, or shares of them | Country, Institution | Dated |

## 10. Permissions

| Permission | Allows | Operations |
|---|---|---|
| `wallet.wallet.view` | Read wallets, balances, entries and proofs | `wallet.List`, `Get`, `GetBalance`, `ListEntries`, `GetSafeguarding` |
| `wallet.wallet.restrict` | Set a restriction | `wallet.SetRestriction` |
| `wallet.wallet.release` | Lift a restriction, as one of two | `wallet.LiftRestriction` |
| `wallet.wallet.close` | Close a wallet, as one of two | `wallet.Close` |
| `wallet.wallet.estate` | Prepare or sign claims, estates and lists for the authority | `wallet.ListUnclaimed`, `GetUnclaimed`, `GetEstate`, `DecideClaim`, `ReleaseEstate`, `ReleaseHandOver` |
| `wallet.wallet.safeguard` | Start the comparison of customer money with the safeguarded money | `wallet.RunSafeguarding` |

## 11. App pages

None. The plugin `accounts` shows wallets, holds and restrictions.

## 12. Portal pages

Wallet with holds, restrictions and evidence of its opening; safeguarding proof with its items; unclaimed money; estates: [operations portal](../ui/operations-portal.md).

## 13. Acceptance examples

| ID | Given | When | Then |
|---|---|---|---|
| `WAL-002/a` | A customer without a wallet in ETB | Two requests with different keys for the main wallet arrive together | One wallet; both answers name it |
| `WAL-010/a` | An intruder in `engine` writes his own party as owner of a wallet with ETB 40,000 | He confirms a transfer on his own phone | The watch reports the changed owner; the guard answers `NOT_OWNER`; nothing leaves |
| `WAL-022/a` | Connected mode; no answer of the provider since 09:00; last balance ETB 500 | The customer opens the app and pays ETB 200 | ETB 500 with the time 09:00, marked as old; the payment is refused with `WLT-0010` |
| `WAL-023/a` | Available ETB 300 | Two debits of ETB 200 arrive together | One is booked, the other gets `WLT-1003`; ETB 100 are left |
| `WAL-024/a` | Connected mode; the provider has booked ETB 100, its answer is lost | The module asks with `GetPosting` after 5 s | `done` with the reference of the provider; one journal, one booking at the provider |
| `WAL-029/a` | Connected mode; a payment of ETB 1,000 to three receivers. The second wallet is blocked after step 1 | The process is stopped after the first posting and starts again | The payer has paid once. The first and third receiver have their money, the part of the second stands on `2900`, and one exception is open |
| `WAL-025/a` | A hold of ETB 1,000 is asked for | The signed statement names ETB 100 | The hold is released; `WLT-1060`; no instruction is signed |
| `WAL-031/a` | A card hold of ETB 80 is open; an analyst blocks outgoing money | The shop captures ETB 80; the owner tries to send ETB 10 | The capture is booked; the transfer gets `WLT-1051` |
| `WAL-033/a` | Order over ETB 5,000, protected amount ETB 500, available ETB 3,000 | The order starts; later a salary of ETB 4,000 arrives | ETB 2,500 are held, then ETB 2,500 more; ETB 2,000 are usable |
| `WAL-041/a` | Joint wallet with two holders, `signing` is `all` | One holder confirms a transfer | `WLT-1058`; it is booked after the second confirmation |
| `WAL-051/a` | Cover ETB 9,999,999.50, required ETB 10,000,000.00 | The proof runs | `short` by ETB 0.50; an income withdrawal is refused |
| `WAL-053/a` | The statement of bank B is missing at 04:00 | The proof runs; the statement arrives at 07:10 | Version 1 is `incomplete` and names bank B; version 2 is `covered` |
| `WAL-071/a` | Estate of ETB 9,000 with shares of 50%, 30% and 20%; the program stops after the first payment | It starts again | ETB 4,500, 2,700 and 1,800, each paid once |
| `WAL-081/a` | Balance 0 | Closing and a credit of ETB 50 arrive together | An open wallet with ETB 50 and `WLT-1010`, or a closed wallet and a refused credit |
| `WAL-090/a` | The cell is in the level `safe` | Staff set one block and try to lift another | The block acts; lifting gets `WLT-0017`; balances stay readable |
| `WAL-091/a` | 1,000 old units become 1 new unit; wallets with 1,499, 1,500 and 2,501 old units | The named day begins; the run is stopped after the first wallet and started again | 1.50, 1.50 and 2.50 new units; each carried over once; the difference is stated |
| `WAL-093/a` | Three customers with XUS 10.00, 20.00 and 30.00; a payment of 5.00 on its way | The pack is made after the proof | Claims of 60.00 and one open payment of 5.00; the sums equal the proof |

## 14. Decisions taken here

| Decision | Reason | How to change it |
|---|---|---|
| The resolution pack is eight files of text with commas, written by a call of the program after a daily proof, for a taker that encrypts them. `parts/books` closes them for 2 to 20 named persons with RSA keys of 3,072 bits or more in the form CMS (AES-256-GCM), in parts that any OpenSSL opens; the list of all parts with their hashes is written last (Q-13 of [questions-1.md](../../notes/questions-1.md)). Claims of wallets, of other accounts, shared money and interest owed must equal the proof, or nothing is complete | `WAL-093`; readable without the system | The format |
| Kept unclaimed money stands in the pack as one sum. Contracts, agents, suppliers and persons are lists of the caller; a missing list is refused, an empty one has its first line | `WAL-093`; the module does not hold them | Module map |
| The share of each bank is worked out with the daily check at `wallet.coverDeadline`. Accounts for which no bank is named count together as one bank, an account below zero holds nothing, and finance is told each day on which a bank is above `safeguarding.bankShareMax` | `WAL-096`; an unknown bank must not make a share look smaller | Name the bank of each account in the settings |
| The ledger account of a wallet has the wallet as its owner | The ledger gives one account for each owner, code and currency; a person can have several wallets | [ledger](ledger.md) account rule |
| State `restricted` and the blocked sides are worked out from the restrictions, not stored | A stored copy would be wrong once a restriction ends by itself | Decision record |
| A payment locks its wallets shared, a restriction locks its wallet alone | One of the two comes first as a whole (`WAL-030`) | Decision record |
| A debit of a joint wallet with no confirmation is refused, also for rules, schedules and staff | `WAL-041` names no exception; the stricter reading | An exception list in §5 |
| A wallet of a child stays blocked for outgoing money when the last guardian is gone, also after majority | Majority is known by `parties` only | An event of `parties` |
| A wallet never changes its owner | Watch and guard can check a fixed value without trust in this module | Decision record |
| One person blocks, two people release | A wrong block costs an apology, a wrong release costs money | [staff](staff.md) §4.4 |
| Holds placed before a block are still captured | The shop or agent has already delivered | Decision record |
| Only an act of the owner keeps a wallet awake | Salaries and interest also reach a forgotten wallet | Country pack |
| Money that others owe counts as cover only up to an age | An old claim is a risk of the institution, not of its customers | `wallet.safeguardCounting` |
| The stored answer of a change of the provider stands under the calling module and the content of the provider's request; a refusal is not stored | A resumed movement finds its answer, and a repeat of a refused change passes every check again | Decision record |
| In `native` mode the ledger rule of a posting of the provider is version 1 of its movement type, of a reversal `reversal:1` | §4.1 names no rule | A field in §4.1 |
| `OpenWallet`, `CloseWallet`, prolonging a hold and a hold for a restriction are refused until they are built | Nothing is half done | Build them |
| `approved_by` of the provider counts the one person whose confirmation the call of the module hands on; the text of the request counts for nothing | A module must not be able to state a confirmation; a joint wallet with `signing` `all` can so not be debited through the provider | Evidence of several persons in the kit |
| A debit of a joint wallet with `signing` `all` needs the confirmation of every holder in the evidence of the call. `movement` collects them with `movement.DecideApproval` and hands them on as kept confirmations of different persons to one content; the provider believes these from `movement` only and never from the request | `WAL-041`, `WAL-041/a`; only `movement` checks each approval with the request layer | — |
| `Reverse` takes back a whole journal that moved money of a wallet; named `lines` are refused. No holder is asked; state and blocks of every wallet are checked | The ledger reverses a journal whole and once | A partial reversal in the ledger |
| `GetPosting` answers `WLT-0010` while a change with the key may be running | `not_known` must be certain | Decision record |
| `ListEntries` takes one day (`from_date` = `to_date`) or none; other ranges are refused | The ledger lists by one day; a cut or filtered page would hide entries | A range in `ledger.ListLines` |
| The source `service` is accepted only from the module that opens the kind: `savings` for `pot`, `agents` for `agent_float`, `merchants` for `merchant`, `business` for `company`; for every other kind it is refused | §15.2 names the module that opened the wallet and the module is not stored | A stored opening module |
| Through `WalletApi` a `child` wallet is opened by no person | A call proves no relation of a guardian | The relation in the evidence |
| `wallet.Open` counts the content hash of the approval as the evidence of the opening; a request that names evidence without an approval is refused | Evidence comes only from the admitted call | — |
| Beside `commit_with` a change of the provider takes a first part of the caller (`PlaceHold`, `CaptureHold`, `ReleaseHold`, `Post`, `Reverse`). It runs after the key is claimed and before any lock of wallet or ledger, and may refuse: then nothing is changed and a repeat gives the same refusal. `commit_with` stays last and must not refuse | The counters of limits are locked first: movement, pricing, wallet, ledger (`ARC-023`) | — |
| For a provider of a bank's own wallet system the first part belongs to the transaction that records the step before the call outside | That is the last point at which refusing still prevents the booking | — |
| A refusal of the booking itself is not stored and takes the first part back; a repeat runs both again | A refusal of the present state may pass later | — |
| The eight modules of `WalletUse` are asked over the network before the transaction, all at once. One that is silent or has no address keeps the wallet open; the module that asks for the closing is not asked about what it ends itself | Nobody else can tell that nothing is tied to it, and no other program is asked inside a transaction (`ARC-024`) | `Wallets::with_uses` |
| Without an approval the handed-on pass of a person opens a wallet: only the module of §15.1 for that kind, only under an operation of its own, only with evidence in the request (the application, the two of the staff who signed, the goal or the group), and a goal only for the person of the pass. Its class is `pass`, its hash covers kind, purpose, owner and evidence | `ARC-087`; the word of a program alone opens nothing ([W-0037](../adr/w-0037-answers-to-the-sheet.md), A-01). A job or an event that continues an opening has no pass and is refused; the person repeats the operation |
| The database lets the money of a pot go only between wallets of its owner of the kinds `customer` and `pot`; from no wallet it takes interest and returns, to no wallet it gives nothing | §15.1: a taken-over engine or `savings` cannot send the money of a goal elsewhere | `wallet.check_use`, reason `own_wallets_only` |
| A person closes only a wallet of their own, no wallet of a child, and a joint wallet only while no other holder is active, also where `signing` is `single` or `any_one` (`WLT-1058`): the others are ended first with `wallet.SetHolders`; obstacles of holds alone are named `WLT-1062`, money left `WLT-1010` | Closing ends the rights of all, and `WAL-042` gives the end of a right to the confirmation of all holders | A row in §5.8 |
| `wallet.SetHolders` keeps the confirmation of each holder for one content at one state of the wallet, for `wallet.pendingMax`; the last one makes the change. The answer names in `waiting_for` who is still missing. Another content replaces the confirmation, any change of the wallet voids it. With `no_other_holder` always all holders confirm, also where the last other holder leaves alone | `WAL-042` asks for the confirmation of all holders; W-0027 no. 9 | — |
| A death blocks for good: no one lifts the block and the person gets no new wallet or place as holder. With `survivor` a joint wallet stays usable while another holder is left | Death is final | — |
| The time of `wallet.dormantAfter` starts at the opening. A confirmation counts only when it is of the owner or of a joint holder, also where a wallet has no holder; so the wallet of an owner that is no person is kept awake by no confirmation that this module can check; the day is that of the database | `WAL-060`: only an act of the owner counts | — |
| Until the check of identities is connected no wallet is woken | Unknown is never a yes | `Wallets::with_identities` |
| A statement is taken only for an account of `wallet.safeguardAccounts` and in its currency. A version is the next of its day, and its opening balance is the closing balance of the latest version of the day before it; the first statement of an account starts where it starts | `WAL-054` names no rule for the first one | — |
| The database makes every proof from the ledger and the stored statements; the module role can neither write nor change one. The same inputs give the version that exists | A figure stated by the module could hide a shortfall | — |
| A balance below zero counts for nothing on either side; what one customer owes never lowers what is owed to the others | §4.3 lets own money pay for money owed by customers | §4.3 |
| Money that others owe counts by age with the newest amounts first, in days of the ledger (no day is left out), up to `wallet.safeguardCounting` days back | §4.3 names no order of settlement; weekends count, which is stricter than business days | §4.3 |
| Every positive item that only the statement shows is taken off the money on its way in, whether or not it is explained | It may be a part that the statement already shows | §4.3 |
| A statement whose opening is no longer the closing before it, after a correction, counts as missing: `incomplete` | A corrected statement must not hide a gap | §4.3 |
| A statement is taken only for a ledger account `1000` of its currency, checked by the database | `WAL-054` names the source, not the account | — |
| Own money of a result other than `covered` is reported as zero or below; free own money is zero unless the latest proof made and that of the latest day are `covered` | `WAL-051` | — |
| Interest counts as owed from the statement items with code `interest`, rounded up, and is never released: no movement pays it on | `WAL-055` stays `SPEC` until a movement type pays interest on | A movement type |
| `wallet.RunSafeguarding` answers `WLT-0010` while a bank does not answer; the check at the start of the day makes an `incomplete` proof | Unknown is never `covered` | — |
| Unclaimed money: `movement` (or `settlement`) asks this module to book each step with its movement ID; the module builds the journal of §15.3 itself, in one transaction with the state. The database takes a step only with a journal of exactly this amount and these accounts | §4.5 names no call for it; the dormant wallet refuses every other debit | A movement definition that posts it |
| `wallet.unclaimedAfter` counts from the day the wallet became dormant; only wallets of persons, with no hold and no block on outgoing money, get an item; one item for a wallet until it is paid or the owner is back | §5.6 names no start; the later one is stricter | §5.6 |
| While a claim, a list or a payment of an item is under way, `wallet.Reactivate` is refused with `WLT-0006`; after a reactivation the kept money stays claimable and is never handed over | `WAL-066`: exactly one wins | — |
| A claim of the owner needs the confirmation of the approval, no further identity check; it goes to an open `customer` wallet of the claimant. A receiver outside the wallets is refused | `WAL-065`; an outside account cannot be checked | A check of outside accounts |
| A claim on handed over money is noted and becomes `claimed` when a journal shows that the authority has paid back | `WAL-067`, §3.3 | — |
| `wallet.handOver` is written as authority, smallest amount and waiting time, and a value without an authority is refused. The list carries the reference of the authority, not its name; the payment is not yet tied to the named authority | `WAL-067`, §9 | The payment of a list |
| `wallet.dormantAfter` and `wallet.unclaimedAfter` are never later than `dormancy.dormantMonths` and `dormancy.unclaimedYears` of the country | The law is the highest value | — |
| A round of a sweep that meets a stopped wallet changes nothing, and the next one passes by it. Where twenty rounds meet only stopped ones, the job is late and staff are told | `WAL-036`, `WAL-062`: a stop of one customer must not hold up the others | — |
| Items on the way out to the authority show as `kept` until the payment is completed | §3.3 has no state between | §3.3 |
| In connected mode the steps of a movement are kept by their movement and number (`posting_step`), each with one key for ever; another content under the same number is refused | A lost answer can then never lead to a second key | §2.5 |
| Gap: a refusal of the provider without a reason ends with `WLT-0006`, of the guard with `WLT-0005`, of the payment outside with `WLT-0010`, an ended hold with `WLT-1060` | §8 has no code of its own for them | §8 |
| A change at the provider is found by reading the balance | No callback exists | §4.2 |
| A restriction that the provider states is taken over at every reading as one of source `provider`; only a statement of the connector for this wallet and this reading ends it | A missing value must lift nothing | §15.2 |
| Gap: in connected mode `WalletProvider` refuses with `WLT-0013` opening, closing, entries, reversal by posting ID, a partial release and a wallet of the other mode | Stricter than guessing | §4.1 |
| `wallet.List` finds a wallet by its number only for another module, and the number stands alone in the request | `transfers` needs it (`TRF-005`); a person could try numbers one after the other | — |

## 15. Reference tables

### 15.1 Kinds and purposes

| Kind | Code | Purposes | Owner | How many | Evidence of the opening |
|---|---|---|---|---|---|
| `customer` | `2000` | `main`, `extra`, `joint`, `child` | `pty_` | One `main` for each currency | Confirmation of the person; for the first wallet the acceptance of the terms; for a child that of the guardian |
| `pot` | `2010` | `goal` | `pty_` | As `savings` allows | Pass of the owner. Money moves only from and to wallets of the same owner |
| `group` | `2020` | `group` | `grp_` | One for each group | Acceptance of the rules by the members |
| `agent_float` | `2100`, commission `2110` | `float`, `deposit` | `agt_`; for the deposit `pty_` | One for each purpose | Contract confirmed by the agent and signed by two staff |
| `merchant` | `2200`, with `2210` and `2220` | `main` | `mer_` | One | Terms or contract confirmed by the merchant; a contract signed by two staff |
| `company` | `2300` | `main`, `extra` | `biz_` | One `main` for each currency | Confirmation of an administrator of the company |
| `points` | `2700`, currency `XP…` | `main` | `pty_` | One for each programme | Acceptance of the terms of the programme |
| `technical` | `2000`, marked | `probe` | `system` | Two for each currency | Two staff signatures. Never in lists, figures or counts of customers |

### 15.2 Sources of restrictions

| Source | Set by | Lifted by | Sides |
|---|---|---|---|
| `staff` | One person | Two people | any |
| `risk` | One person, with a case; software only the side `amount` with an end, for a report of a fraud (`RSK-098`) | Two people; an amount kept by software also by `risk` | any |
| `order` | One person, with the number of the order of a court or authority | Two people, with the release | any, `amount` |
| `party` | This module, for a party that is `restricted` or `deceased` | This module, when that state ends | `outgoing` |
| `guardian`, `dormancy` | This module (`WAL-043`, `WAL-062`) | This module | `outgoing` |
| `closing` | `onboarding` | `onboarding` | `both` |
| `service` | The module that opened the wallet, for example `agents` | The same module | any |
| `provider` | The bank's system, read from `state` | The bank's system | as reported |

### 15.3 Journals of `dormancy_transfer`

| Use | Journal |
|---|---|
| To unclaimed money, also for an estate | Dr `2000`, `2010`, `2100`, `2200` or `2300` A · Cr `2600` A |
| To a wallet of the owner or an heir | Dr `2600` A · Cr `2000` A |
| To the authority, or to an account of an heir elsewhere | Dr `2600` A · Cr `2420` A, then `network_settlement` to the registered account |
| An estate holds the money of one currency, that of its receivers, which are open wallets of other living persons. It takes the own wallets of the person, not a joint wallet. A receiver `xac_` is refused (`WLT-0013`) | No document says how one share is paid in two currencies, whose money a joint wallet holds, or how an outside account is checked | A rule in §2.8 and a check of outside accounts |
| `wallet.ReleaseEstate` stores a released estate: `prepared` and `rejected` are states of the change that two staff sign before the call. A failed share is released again by naming every share in its place with its size; only a failed one may name another receiver | The admitted call carries both signatures | A two-step operation |
| The shares are rounded down and the units left go to the largest remainders, then by place; an estate with a share of nothing is refused. At most `estate_shares` (50) receivers | `WAL-071` gives no rounding rule and §9 no limit | Settings |
| An estate is not released while a hold or a block other than that of the death stands on outgoing money of its wallets | A death lifts no order | — |
| The consumers of `party.statusChanged` and `ledger.dayClosed` read the fact from its owner: `party` through `Parties`, the closed day in the database. The check of the cover is a job of the program that joins the modules (`check_cover`) | An event is news, never an order | — |
| As a `ClosureParticipant` the module closes all wallets of the party in one transaction, or none. Anything listed but money keeps all of them open: a hold, a block of risk, order or party, a joint wallet with another holder, a place as holder or guardian, a use of another module and unclaimed money; money left is `WLT-1010` | `WAL-082` and `ONB-071` allow no rest behind | — |
| Money returned to a closed wallet becomes an item only for a wallet of a person and only with a journal of the named movement that credits `2600` once and is no `dormancy_transfer` | An item names a person; the journal proves the amount | An item for other owners in §2.7 |
| The level of the cell is read through `Levels`; not connected or no answer counts as `safe`. In `safe` also an invitation is not answered and pending wallets are not closed by time | `WAL-090`, the stricter reading | `Wallets::with_levels` |
| A replacement is carried wallet by wallet: the successor has the same owner, holders and activity date, and one booking through `1400` with a rate as a fraction of minor units. The terms are fixed once. The currency, the day and the rate come from the host (`fix_replacement`) | A wallet keeps its currency for life (`wallet_one`); a repeat finds the conversion | A staff operation with approval |
| A wallet with a restriction, a hold, dormancy, a person who has died, or that still waits is not carried; it is answered `Held`. From the day on no wallet is opened in the old currency | A binding cannot move to another amount by guess | Rules for each binding in §2.11 |
| What remains of the rounding is proven (`replacement_proof`) and not booked to `5400` | What stands on `1400` in two currencies is closed by the treasury side | A movement of `treasury` |
