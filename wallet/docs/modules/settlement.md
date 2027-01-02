# Settlement (`STL`)

Settlement pays what the institution owes to merchants, agents, billers, partners and networks, collects what they owe, and proves with their statements that every payment outside is the same as inside. It builds batches from completed movements, keeps reserves, watches how much each counterparty owes, compares movement, ledger and outside statement line by line, and leads every difference to a decision of two people.

| | |
|---|---|
| Module | `settlement` · prefix `STL` · risk High |
| Depends on | `movement`, `wallets`, `ledger`, `connectors` (statements), `configuration` |
| Used by | `merchants`, `agents`, `operations`; by events `lending`, `support`, `reporting` |
| Package and schema | `wallet/backend/modules/settlement`, schema `settlement` in `core`; part `engine` |
| Errors | `WLT-1250` to `WLT-1299` |

## 1. Scope

**In:** agreements and schedules; batches, reserve and debts of merchants; payout at the end of a period and at once; payout accounts; statements for merchants and agents; payments with networks, processors, billers, partners and authorities; positions, prefunding and cut-off; import of outside statements; comparison of three sides; exceptions and their resolution; the movements for unclaimed money.
**Out:** journals (`ledger`), states of a movement (`movement`), calculation of fees, taxes and commission (`pricing-limits`), payout of commission (`agents`), contract and terms of a merchant (`merchants`), decision of a dispute (`support`), fetching and checking of files (`connectors`), proof of the safeguarded money (`wallets`), registers and caps of payout accounts (`guard`), general ledger of the bank (`reporting`).

## 2. Data

The schema `settlement` holds IDs, references, codes and amounts. Names and account numbers in a statement are not stored; they stay in the encrypted file that `connectors` keeps.

### 2.1 `agreement`

| Field | Type | Notes |
|---|---|---|
| `id`, `version`, `valid_from` | UUID, integer, instant | A new version acts on lines posted after `valid_from` |
| `counterparty`, `party_id` | `mer_`, `bil_`, `ptn_` or `pty_` ID, or code of network, processor or authority | §15.1 |
| `profile` | code | Entry of the document `settlement_agreements`. For merchants and agents the event of the owner module names it with their own terms |
| `currency`, `schedule`, `delay_days` | code, list of times, integer | Times on business days; delay for the timing `delayed`. A time is `daily_HHMM`, `weekly_D_HHMM` (Monday is 1), `monthly_DD_HHMM` (at most the 28th) or `monthly_end_HHMM`, in local time; up to eight are joined with `_and_`. On a day without business the next business day counts |
| `minimum` | `Money` | A smaller result is carried forward |
| `reserve_share`, `reserve_days`, `reserve_max` | `Ppm`, days, `Money` | |
| `pay_to`, `destination_id` | `wallet` or `account`, ID | Entry in the register of the guard ([guard](guard.md) §2.5) |
| `instant` | boolean | Whether payout at once is offered |
| `cap`, `refill_days` | `Money`, integer | §4.5 |

### 2.2 `batch`

| Field | Type | Notes |
|---|---|---|
| `id` | `stb_` ID | |
| `agreement_id`, `agreement_version`, `counterparty`, `party_id`, `currency` | | |
| `kind` | `regular`, `instant`, `closing` | |
| `account_id`, `seq_from`, `seq_to` | `lac_` ID, integers | Range of `account_seq` in the ledger account of the counterparty. The ranges of two batches in a row have no gap and no overlap |
| `cut_at`, `business_date` | instant, date | |
| `gross`, `fees`, `taxes`, `refunds`, `chargebacks`, `corrections` | `Money` | Sums of the lines |
| `carried_in`, `reserve_released`, `debt_recovered`, `reserve_kept`, `charge`, `payout`, `carried_out` | `Money` | §4.2. `payout` is never below zero |
| `line_count`, `lines_hash` | integer, SHA-256 | Over the canonical form (RFC 8785) of the list of all lines in the order of `account_seq`; each line with `seq`, `kind`, `movement`, `amount` with its sign and `currency`, all as strings |
| `warnings`, `change_id` | codes, `chg_` ID or empty | §4.4 |
| `attempt`, `movement_id` | integer, `mov_` ID or empty | |
| `state`, `closed_at`, `paid_at` | §3.1, instants | |

### 2.3 `batch_line`

| Field | Type | Notes |
|---|---|---|
| `batch_id`, `account_seq` | | Key |
| `movement_id`, `relates_to` | `mov_` IDs | `relates_to`: the original payment of a refund, return or chargeback |
| `kind` | `payment`, `refund`, `chargeback`, `return`, `fee`, `commission`, `correction`, `own` | `own`: reserve, debt and payout of the batch itself |
| `reference`, `order_reference` | text | Human-readable reference; `structured_reference` of the movement |
| `shop_id` | `sto_` ID or empty | |
| `gross`, `fee`, `tax`, `net` | `Money` | Copied from the journals, never calculated again |

### 2.4 `reserve_item`

`batch_id`, `amount`, `used` (by chargebacks), `release_on`, `released_in` (batch ID or empty).

### 2.5 `statement` and `statement_line`

| Field | Type | Notes |
|---|---|---|
| `statement.id`, `source`, `account_id` | UUID, connector ID, `lac_` ID | |
| `kind`, `number`, `version`, `business_date` | | `account_statement`, `settlement_report`, `card_clearing` or `provider_entries`. Unique together with `source` and `account_id` |
| `opening_balance`, `closing_balance`, `total_debit`, `total_credit`, `line_count`, `calculated` | | `calculated` names the values that the external format does not have |
| `origin`, `raw_hash`, `state` | `file`, `call` or `hand`; SHA-256; §3.2 | |
| `line.position`, `external_ref`, `request_key`, `movement_reference`, `structured_reference` | | |
| `line.side`, `amount`, `fee`, `booked_at`, `value_date`, `entry_code`, `reverses_entry_ref` | | |
| `line.result`, `line.match_id` | `open`, `matched`, `cancelled_out`, `exception` | |

### 2.6 `match` and `run`

| Field | Type | Notes |
|---|---|---|
| `match.id`, `rule` | UUID, number of §15.3 or `hand` | |
| `match.lines`, `movements`, `difference` | lists of IDs, `Money` | One to one, or many to one |
| `run.id`, `source`, `business_date` | `rec_` ID | One run for each source and day; a repeat continues it |
| `run.matched`, `open`, `exceptions` | numbers and sums | |
| `run.state` | `waiting`, `running`, `finished` | `waiting`: a statement is missing |

### 2.7 `exception`

| Field | Type | Notes |
|---|---|---|
| `id`, `kind` | `exc_` ID, code of §15.2 | |
| `source`, `business_date`, `amount` | | |
| `movement_id`, `line`, `batch_id`, `counterparty` | IDs or empty | What it is about |
| `customer_charged` | boolean | Money left a customer without a completed payment |
| `opened_at`, `due_at` | instants | |
| `resolution`, `resolved_by`, `change_id` | code, `mov_` IDs, `chg_` ID | |
| `state` | §3.3 | |

### 2.8 `position`

| Field | Type | Notes |
|---|---|---|
| `counterparty`, `currency` | | Key |
| `owed_to_us`, `owed_by_us`, `in_flight`, `exposure`, `cap` | `Money` | §4.5 |
| `state`, `changed_at` | `normal`, `warned`, `cut_off`; instant | |

## 3. States

### 3.1 Batch

```mermaid
stateDiagram-v2
  [*] --> open
  open --> closed
  closed --> approved
  closed --> held
  closed --> carried
  held --> approved
  held --> carried
  approved --> held
  approved --> paying
  paying --> paid
  paying --> failed
  failed --> approved
  failed --> carried
  paid --> [*]
  carried --> [*]
```

| From | To | When |
|---|---|---|
| — | `open` | The batch before it was closed, or the first line of the counterparty was posted |
| `open` | `closed` | The time of the schedule, `settlement.PayOutNow`, or the end of the contract. Range and sums are fixed |
| `closed` | `carried` | Nothing to pay, or less than the minimum |
| `closed` | `approved` | The rule of §4.4 lets it go without a person |
| `closed` | `held` | §4.4 asks for people, or the sums differ from the ledger |
| `held` | `approved` | Two people have signed |
| `held` | `carried` | Two people send the amount to the next batch |
| `approved` | `held` | A person or the state of the merchant stops it before the payout starts |
| `approved` | `paying` | Destination active, exit open: the payout is submitted |
| `paying` | `paid` | The movement is `completed` |
| `paying` | `failed` | The movement ended as `failed` or `refused` |
| `failed` | `approved` | The cause is gone; a new attempt with a new movement |
| `failed` | `carried` | The payout account cannot be used; the amount goes to the next batch |

`paid` and `carried` are final.

### 3.2 Statement

| From | To | When |
|---|---|---|
| — | `received` | The first part of its lines is stored |
| `received` | `compared` | All lines are stored, and each is matched, cancelled out or an exception |
| `received`, `compared` | `replaced` | A corrected version was accepted; final |

### 3.3 Exception

| From | To | When |
|---|---|---|
| — | `open` | A difference is found |
| `open` | `proposed` | One person proposes a resolution with evidence |
| `proposed` | `open` | The second person declines, the change expires or its movement fails |
| `proposed` | `resolved` | The second person has signed and the movement is completed |
| `open`, `proposed` | `resolved` | A later statement explains the difference |

`resolved` is final. A new difference about the same subject is a new exception.

### 3.4 Position

| From | To | When |
|---|---|---|
| `normal` | `warned` | The exposure reaches the first share of `settlement.exposureWarn` |
| `normal`, `warned` | `cut_off` | The exposure reaches the cap |
| `warned`, `cut_off` | `normal` | Money of the counterparty is booked and the exposure is below the first share |

## 4. How it works

### 4.1 From the cut-off to the payout

1. At the cut-off, one job for each agreement notes the last `account_seq` of the ledger account of the counterparty. All lines since the last batch up to this number belong to the batch; every later line belongs to the next one.
2. In the same database transaction reserve that is due is released, debts on `1320` are recovered, the new reserve is kept, sums and hash of the lines are fixed, and a hold is placed over the payout. From now on no refund or chargeback can use this money.
3. The table of §4.4 says whether the rule is enough or two people must sign.
4. The module submits `settlement_payout` with the proof class `rule`: version of the agreement, batch ID, range, sums and hash of the lines. Where two people had to sign, their signatures travel with it, for a list also the path of the batch ([proofs](../contracts/proofs.md) §5). The watch computes the amount again from these inputs.
5. A payout to the merchant wallet stays inside and is completed at once. A payout to an account needs the permit of the guard and goes only to the registered destination.
6. When the movement is completed, the batch is `paid`, and `settlement.batchPaid` tells it once.

### 4.2 One batch in numbers

`payout = gross − fees − taxes − refunds − chargebacks ± corrections + carried_in + reserve_released − debt_recovered − reserve_kept − charge`. If the result is below the minimum, then the payout is zero and the result is `carried_out`.

| Line of a day, reserve share 5% | ETB |
|---|---|
| 214 payments, gross | 86,400.00 |
| Fees 1.5% and tax 15% on them | − 1,490.40 |
| Net of the payments, posted to `2210` | 84,909.60 |
| 2 refunds, 1 chargeback | − 2,150.00 |
| Debt recovered to `1320` | − 400.00 |
| Reserve kept: 5% of 84,909.60, to `2220` | − 4,245.48 |
| Reserve of 90 days ago released | + 3,100.00 |
| Payout | 81,214.12 |

### 4.3 Payout accounts

A merchant or agent gives an account in the own module and confirms it with the content of the change. This module hands account and confirmation to the register of the guard. The account waits `guard.destinationWait`, and the owner is told at every known address. Until then the account before it stays in use, unless the owner ended it. Without an active account, batches are built and wait; the owner can take the money into the merchant wallet instead, because that needs no exit. Accounts of networks, billers, partners, authorities and of the institution itself are registered by two staff (class `S3`).

### 4.4 Who decides about a payment

| Payment | Decision |
|---|---|
| `settlement_payout` up to `staff.moneyStep`, without a warning | The rule; no person |
| The same with a warning of `settlement.warnings` | Two staff, class `S2` |
| Above `staff.moneyStep` | Two staff, one of them in the safety console, class `S3` |
| Payout at once, asked for by the merchant | The confirmation of its owner, and then as above |
| `network_settlement`, `network_cost`, `income_withdrawal` | Always two staff: `S2`, above the step `S3` |
| Between two bank accounts of the institution | Always `S3` |

Several batches can be signed as one list with number, total and root of its items; the class follows the total.

### 4.5 Positions and caps

| Term | Definition |
|---|---|
| **Owed to us** | Balances of `1100`, `1110` and `1120` of the counterparty, also money paid to it in advance |
| **Owed by us** | Balances of `2400`, `2410` and `2420`, also money that it has paid in advance |
| **Net position** | Owed to us − owed by us |
| **Exposure** | The net position with the movements in flight, at least zero: what is lost if the counterparty fails now |
| **Cap** | Daily amount × (refill days + 1) |

A remittance partner pays in ETB 2,000,000.00 on a usual day, and its money arrives after two business days: the cap is 2,000,000.00 × (2 + 1) = ETB 6,000,000.00. If it has paid ETB 1,500,000.00 in advance, then customers can receive up to ETB 7,500,000.00 before the cut-off.

### 4.6 Three sides

Each payment that crosses the border of the system leaves three traces: the movement with its state, the lines in the ledger, and the line in a statement of the bank, network, processor or biller. The payment is **proven** when all three agree in reference, side, amount and currency, and their dates lie within `settlement.dateShift`.

- The rules of §15.3 run in order. What they match needs no person.
- After the comparison the module prepares the **booking of the day**: one `network_settlement` for each account and side brings account `1000` to the balance of the statement. A line that nothing explains goes to `1900` or `2900` and becomes an exception. Two staff sign the booking of the day once.
- `wallets` receives balance and items with `wallet.PutStatement`. The watch compares its own sums with its own copy of the statement ([watch](watch.md) §4.3).

## 5. Requirements

### 5.1 Agreements and payout accounts

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `STL-001` | Each counterparty **MUST** have exactly one agreement in force for a currency. When a new version comes into force, the module **MUST** close the open batch first, so that every batch has one version. | U, I | High | WIP |
| `STL-002` | If a document names an unknown counterparty, a schedule without a date in the next 35 days, a share outside its bounds or an account that is not registered, then the module **MUST** refuse it with `WLT-1256` and name the entry. | U, C | Medium | WIP |
| `STL-003` | A payout account **MUST** be used only while it is `active` in the register of the guard. The module **MUST** hand over the confirmation of the owner unchanged, and **MUST NOT** take an account from an event, a file or a message. | S, I | High | WIP |
| `STL-004` | If no account is active, then batches **MUST** be built and wait as `approved` with their money in `2210`. A payout at once **MUST** be refused with `WLT-1252` or `WLT-1253`, with the merchant wallet as an alternative. | I, E | High | WIP |

### 5.2 Building a batch

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `STL-010` | Every line on the ledger account of a counterparty **MUST** belong to exactly one batch, also after a crash, a repeat or two jobs at the same moment. The ranges of its batches **MUST** follow each other without gap or overlap. | P, M, F | High | WIP |
| `STL-011` | Cut-off, sums, movements of reserve and debt, and the hold over the payout **MUST** be stored in one database transaction. | I, F | High | WIP |
| `STL-012` | If the sums of a batch do not agree with its lines and with the balance of the ledger account, then the module **MUST** hold the batch, open an exception `batch_differs` and pay nothing from it. | P, I | High | WIP |
| `STL-013` | The module **MUST** keep `reserve_share` of the net payments of each batch on `2220` until `reserve_max` is reached, and **MUST** release each part in the first batch after `reserve_days`. | U, P, I | High | WIP |
| `STL-014` | A chargeback **MUST** take the money of the merchant in this order: `2210`, `2220`, `2200`, and the rest as a debt on `1320` (`MOV-103`). The batch **MUST** show it together with the original payment. | P, I | High | WIP |
| `STL-015` | While a merchant or agent owes money on `1320`, each batch **MUST** first recover it with `debt_recovery`, at most to zero. A payout **MUST NOT** be below zero. | P, I | High | WIP |
| `STL-016` | If the result is zero or below `minimum`, then the batch **MUST** become `carried`, and the amount **MUST** stand in the next batch. | U, I | Medium | WIP |
| `STL-017` | A formal model of cut-off, payout, crash, repeat and unknown outcome **MUST** show that no line is paid twice or lost. | M, R | High | WIP |

### 5.3 Decision and payout

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `STL-020` | A batch **MUST** go out without a person only when §4.4 allows it and every input of the rule is stored: version, range, sums and hash of the lines. The movement **MUST** name these inputs as its proof. | S, I | High | WIP |
| `STL-021` | Where §4.4 asks for people, the module **MUST** check both signatures, their rights and the second look itself (`STF-030`, `STF-033`, `SAF-043`). If one is missing, then the batch **MUST** stay `held`. | S, I | High | WIP |
| `STL-022` | For one batch at most one payout **MUST** be under way. A new attempt **MUST** need the proof that the one before was not executed. | P, F, M | High | WIP |
| `STL-023` | If the outcome of a payout is unknown, then the batch **MUST** stay `paying` with its hold. Neither a person nor the next batch **MUST** be able to pay the amount before `movement` has a clear result. | F, C | High | WIP |
| `STL-024` | If a payout fails, then the money **MUST** stay with the merchant in `2210`, and `settlement.batchFailed` **MUST** name the reason and the next step. | F, E | High | WIP |
| `STL-025` | If the bank returns a payout that was completed, then the amount **MUST** be a line of the next batch, and the account **MUST NOT** be used again before its owner has confirmed it. | I, E | High | WIP |
| `STL-026` | When `merchant.statusChanged` says `suspended`, the module **MUST** hold every batch that is not yet `paying`. Only two staff **MUST** be able to release it (`MER-085`). | F, S | High | WIP |
| `STL-027` | `settlement.PreparePayOutNow` **MUST** show amount, charge, destination and arrival. `settlement.PayOutNow` **MUST** need the confirmation of exactly this content by the owner, and **MUST** close the open batch as `instant`. | E, S | High | WIP |
| `STL-028` | If payout at once is not agreed, the timing is `delayed`, `settlement.instantPerDay` is reached or the merchant is held, then the module **MUST** refuse with `WLT-1254` or `WLT-1255` and name the date of the next payout. | U, E | Medium | WIP |
| `STL-029` | If a cut-off and a payout at once, or two payouts at once, arrive at the same moment, then each line **MUST** be in one of both batches. The same key **MUST** return the same batch. | P, F | High | WIP |
| `STL-030` | At the end of a contract the module **MUST** pay the unsettled money in a batch of the kind `closing`, and the reserve as soon as its last day has passed. | I, E | High | WIP |
| `STL-031` | Where an agent has agreed a ceiling for the float, the module **MUST** pay the part above it to the registered account at the end of each period, and **MUST NOT** take the float below the ceiling. | P, I | High | WIP |

### 5.4 Statements for merchants and agents

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `STL-035` | `settlement.GetBatch` **MUST** give every line with reference, order reference, gross, fee, tax and net, and commission where there is one. The lines **MUST** add up to the payout. For a batch of somebody else the answer **MUST** be `WLT-0004`. | P, C, S | High | WIP |
| `STL-036` | A batch that is `paid` **MUST NOT** change. A correction **MUST** be a line of a later batch that names the original. | I, S | High | WIP |

### 5.5 Positions and money paid in advance

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `STL-040` | The module **MUST** know the exposure of every counterparty at most 1 s after a movement, from the balances of the ledger and the movements in flight. | I, L | High | WIP |
| `STL-041` | If the exposure reaches the cap, then new movements with this counterparty **MUST** be refused with `WLT-1262` within 5 s. Movements under way **MUST** finish, and staff **MUST** be told. | F, L, E | High | WIP |
| `STL-042` | When booked money brings the exposure below the first share of `settlement.exposureWarn`, the module **MUST** open the counterparty again by itself. A higher cap **MUST** need two staff and act as class `S4`. | E, S | High | WIP |
| `STL-043` | Where a supplier is paid in advance, the module **MUST** propose a payment as soon as the rest covers less than the expected use until the next refill. | U, I | Medium | WIP |
| `STL-044` | If a settlement account holds more than the need until the next supply and `settlement.supplyReserve`, then the module **MUST** report it every day and propose to move the rest back (`BRC-010`). | I, E | High | WIP |
| `STL-045` | A payment to a network, biller, partner or authority **MUST** go only to a registered account (`WLT-1264`). If ledger and outside report differ, then only the amount on which both agree **MUST** be proposed. | S, I | High | WIP |
| `STL-046` | If an `income_withdrawal` is above the own money of the last proof (`wallet.GetSafeguarding`), or this proof is not `covered`, then it **MUST** be refused with `WLT-1263`. | I, S | High | WIP |

### 5.6 Statements from outside

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `STL-050` | The module **MUST** take lines only from `FileHandler`, `core_banking.GetStatement` and the entries of the bank's wallet system, in parts with positions, each once, however often a part arrives. A file **MUST** be read only in `worker` or a connector program (`ARC-089`). | S, P, F | High | WIP |
| `STL-051` | If a person brings a statement by hand, then it **MUST** act only after a second person has signed its origin and hash; otherwise `WLT-1258`. | S, I | High | WIP |
| `STL-052` | If number or opening balance does not follow the statement before, then the module **MUST** answer `WLT-1257`, open an exception `balance_break` and prepare no booking of the day. | P, I | High | WIP |
| `STL-053` | If a statement is late, then the run **MUST** stay `waiting`, an exception `statement_missing` **MUST** be opened, and no movement **MUST** be judged by the absence of a line. | F, I | High | WIP |
| `STL-054` | When two people have accepted a corrected statement (`CNX-052`), unchanged lines **MUST** keep their matches. If a line has changed or is gone, then its match **MUST** end, and an exception `statement_changed` **MUST** name what was booked on it. | P, I | High | WIP |
| `STL-055` | For each account the module **MUST** show whether its bank or network also delivers straight to the watch (`SAF-005`). A statement that passed the cell **MUST NOT** count as this second delivery. | R, S | High | WIP |

### 5.7 Comparison of three sides

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `STL-060` | Every movement with an exit, every payment from outside and every line of a statement **MUST** be compared as §4.6 says and end as matched, cancelled out or an exception. | P, I | High | WIP |
| `STL-061` | The rules of §15.3 **MUST** run in order, and a rule **MUST** match only when it gives exactly one result. The same inputs **MUST** give the same matches, whatever the order of their arrival. | P, U | High | WIP |
| `STL-062` | A many-to-one match **MUST** name every part. If the sum differs from the line within `settlement.tolerance`, then the difference **MUST** be booked as `network_cost`, never left out. | P, I | High | WIP |
| `STL-063` | If a line belongs to a movement with an unknown outcome, then the module **MUST** hand it over as evidence with `movement.ReportResult` (`MOV-024`). A missing line **MUST** count as not executed only when a complete statement covers the whole time in which the payment could be executed. | C, F | High | WIP |
| `STL-064` | If a line contradicts the final state of a movement, then the movement **MUST** stay as it is, and the module **MUST** open an exception `contradicts_final` (`MOV-026`). | C, F | High | WIP |
| `STL-065` | If a line takes back another line, then both **MUST** cancel each other out. If the first was matched before, then an exception `contradicts_final` **MUST** name its movement. | U, P | High | WIP |
| `STL-066` | If the outside amount is in another currency, then the module **MUST** compare the amount in the currency of the movement that the line names, and book the difference of the rate. Without such an amount it **MUST** open an exception `currency_differs`. | U, I | Medium | WIP |
| `STL-067` | In connected mode the module **MUST** compare for each business day the mirror accounts with the entries of the bank's wallet system, and a transit account of the core with the open holds. | I, C | High | WIP |
| `STL-068` | After the comparison the module **MUST** prepare the booking of the day, so that the balance of account `1000` equals the statement, and **MUST** hand balance and items to `wallet.PutStatement`. | P, I | High | WIP |

### 5.8 Exceptions

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `STL-080` | Each difference **MUST** open exactly one exception with kind, amount, references and deadline, and one item in the queue `reconciliation` through `StaffQueue` {`Put`, `Withdraw`}. | I, F | High | WIP |
| `STL-081` | If money left a customer without a completed payment, then the exception **MUST** carry `customer_charged`, have the shorter deadline and be published at once, so that `support` can act (`SUP-071`). | I, E | High | WIP |
| `STL-082` | An exception **MUST** be resolved only by a match or by movements that §15.2 allows for its kind, with evidence and the signatures of two people. Otherwise the module **MUST** refuse with `WLT-1259` or `WLT-1260`. | S, I | High | WIP |
| `STL-083` | If a later statement explains an exception, then the module **MUST** resolve it and withdraw the item. If this and a signature arrive at the same moment, then exactly one **MUST** act; the other gets `WLT-1261`. | P, F | High | WIP |
| `STL-084` | An exception **MUST NOT** end by time. If its deadline has passed, then it **MUST** be shown as overdue and raise an alert every business day. | F, I | Medium | WIP |
| `STL-085` | If a statement shows money that left without a movement, then the module **MUST** raise an alert of the highest level at once, and **MUST** propose no payment from this account until two people have judged the line. | S, F | High | WIP |

### 5.9 Working reliably

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `STL-090` | For each source and business day exactly one run **MUST** finish or be visible as `waiting`. `settlement.reconciliationFinished` **MUST** carry number and sum of matched lines, open lines and exceptions. | I, E | Medium | WIP |
| `STL-091` | After a crash at any point every job **MUST** continue from its last stored part within 30 s, with the same result as without the crash. | F | High | WIP |
| `STL-092` | While a stop order covers the exit, this module or the counterparty, batches **MUST** be built and wait as `approved`. When it ends, they **MUST** go out in the order of their cut-off, each once. | F, S | High | WIP |
| `STL-093` | In the level `safe` the module **MUST** start payouts only to the merchant wallet or to accounts used before, and **MUST** refuse payments of staff with `WLT-0017`. In `read_only` and `closed` it **MUST** start none, and **MUST** keep statements to compare them later. | F, S | High | WIP |
| `STL-094` | When `wallets` publishes that unclaimed money, a claim, an estate or a list for the authority is due, the module **MUST** read the item from `wallets` and submit exactly one `dormancy_transfer` for it, with the ID of the item as key. | I, F | High | WIP |
| `STL-095` | On RI-1, 50,000 batches **MUST** be closed within 30 min after a cut-off and 1,000,000 lines of a statement compared within 15 min, without raising the latency of movements above its target. | L | Medium | WIP |

## 6. Operations

| Operation | Caller | Purpose | Approval |
|---|---|---|---|
| `settlement.ListBatches`, `GetBatch`, `ExportBatch` | `merchant`, `business`, `agent`, `system`, `staff` | Batches with lines, reserve and held amounts; file as CSV or PDF | `session`, `permission` |
| `settlement.PreparePayOutNow` | `merchant`, `business`, `agent`, `system` | Amount, charge, destination and arrival | `session` |
| `settlement.PayOutNow` | `merchant`, `business`, `agent`, `system`, `staff` | Close the open batch and pay it at once | `approve`, `four-eyes+reason` |
| `settlement.SetPayoutAccount` | `system` (`merchants`, `agents`) | Hand a confirmed account to the register of the guard | `approve` |
| `settlement.EndPayoutAccount` | `system` (`merchants`, `agents`) | End a payout account | `session` of `merchant.EndPayoutAccount`, `agent.EndPayoutAccount` for `system` |
| `settlement.ApproveBatch` | `staff` | Release held batches, or carry them to the next one | `four-eyes+reason` |
| `settlement.HoldBatch` | `staff` | Stop a batch before its payout | `permission+reason` |
| `settlement.ListPositions`, `GetPosition` | `system`, `staff` | Exposure, cap, state and proposals; the agreement in force | `none`, `permission` |
| `settlement.PayCounterparty` | `staff` | Net payment, supply, money in advance, cost, withdrawal of income, booking of the day | `four-eyes+reason` |
| `settlement.ImportStatement` | `system`, `staff` | Fetch a statement, or accept one brought by hand | `none`, `four-eyes+reason` |
| `settlement.ListStatements`, `GetStatement` | `staff` | Statements with lines and results | `permission` |
| `settlement.StartReconciliation`, `GetReconciliation` | `system`, `staff` | Start or continue the run of a source and day; its result | `none`, `permission` |
| `settlement.ListExceptions`, `GetException` | `system`, `staff` | By kind, age, counterparty or movement | `none`, `permission` |
| `settlement.ResolveException` | `staff` | Match, correct or write off, with evidence | `four-eyes+reason` |

## 7. Events

| Event | When | Content |
|---|---|---|
| `settlement.batchClosed` | A cut-off was made | Batch ID, kind, counterparty, party ID, currency, period, sums |
| `settlement.batchHeld` | A batch waits for people | Batch ID, counterparty, party ID, reason code |
| `settlement.batchPaid` | The payout is completed; once for each batch | Batch ID, counterparty, party ID, amount, currency, kind of destination, movement ID |
| `settlement.batchFailed` | The payout failed or came back | Batch ID, counterparty, party ID, amount, reason code, next step |
| `settlement.payoutAccountChanged` | An account was registered, became active or ended | Counterparty, party ID, destination ID, state, time from which it can be used |
| `settlement.positionChanged` | A position became `warned`, `cut_off` or `normal` | Counterparty, currency, state, exposure, cap |
| `settlement.reconciliationFinished` | A run is finished | Run ID, source, business date, numbers and sums |
| `settlement.exceptionOpened` | A difference was found | Exception ID, kind, source, movement ID, batch ID, counterparty, amount, `customer_charged`, deadline |
| `settlement.exceptionResolved` | An exception has ended | Exception ID, kind, resolution, movement IDs |

## 8. Errors

| Code | Reason | When | Customer sees |
|---|---|---|---|
| `WLT-1250` | `BATCH_STATE` | The state of the batch does not allow the action | — (staff) |
| `WLT-1251` | `NOTHING_TO_PAY` | The amount is zero or below the minimum | There is nothing to pay out now, with the amount and the next date |
| `WLT-1252` | `PAYOUT_ACCOUNT_MISSING` | No account is active | Add a payout account, or take the money into the merchant wallet |
| `WLT-1253` | `PAYOUT_ACCOUNT_WAITING` | The account is new | This account can be used from the time shown. The merchant wallet can be used at once |
| `WLT-1254` | `INSTANT_NOT_OFFERED` | Not agreed, timing `delayed`, or the number for the day is used up | A payout at once is not possible. The next payout is on the date shown |
| `WLT-1255` | `BATCH_HELD` | People must decide first | This payout is being checked, with the date of the answer |
| `WLT-1256` | `AGREEMENT_INVALID` | A document failed a check | — (staff) |
| `WLT-1257` | `STATEMENT_GAP` | Number or opening balance does not follow | — (staff) |
| `WLT-1258` | `STATEMENT_NOT_SIGNED` | A statement by hand without two signatures | — (staff) |
| `WLT-1259` | `RESOLUTION_NOT_ALLOWED` | §15.2 does not allow it for this kind | — (staff) |
| `WLT-1260` | `EVIDENCE_MISSING` | No evidence from the outside system | — (staff) |
| `WLT-1261` | `EXCEPTION_DECIDED` | Somebody else or a later statement was first | — (staff) |
| `WLT-1262` | `COUNTERPARTY_CUT_OFF` | The exposure has reached the cap | This service is not available at the moment. Nothing was charged |
| `WLT-1263` | `OWN_MONEY_EXCEEDED` | More than the own money that the proof shows | — (staff) |
| `WLT-1264` | `DESTINATION_NOT_REGISTERED` | A payment to an account outside the register | — (staff, alarm) |

## 9. Settings

The terms of an agreement (§2.1) replace these values for one counterparty, within the same bounds.

| Key | Default | Bounds | Set by | Change |
|---|---|---|---|---|
| `settlement.schedules` | merchants each business day at 02:00; agents at the end of the month; billers and partners each business day at 16:00; networks as in the country pack | at least once in 35 days | Institution, Product | Dated |
| `settlement.delayDays` | 3 business days | 1–30 | Institution, Product | Dated |
| `settlement.minimumPayout` | 1 major unit | 0–1 daily limit | Institution, Product | Dated |
| `settlement.reserveShare` | 0; new merchants 5% | 0–100% | Institution, Product | Dated |
| `settlement.reserveDays` | 90 d | 0–365 d | Institution, Product | Dated |
| `settlement.instantPerDay` | 1 | 0–24 | Institution, Product | Dated |
| `settlement.warnings` | first payout; account active for less than 30 d; more than 3 times the average of the last 10 batches; refunds and chargebacks above 5% | the first payout always counts | Institution | Four-eyes |
| `settlement.agentCeiling` | off | off, or an amount for each class of agents | Institution, Customer | Dated |
| `settlement.exposureDaily` | highest day of the last 28 days | an amount for each counterparty | Institution | Four-eyes |
| `settlement.refillDays` | 2 business days | 0–10 | Institution | Four-eyes |
| `settlement.exposureWarn` | 70% and 90% of the cap | 10–99% | Institution | Live |
| `settlement.supplyReserve` | need of 4 h | 0–3 d | Institution | Four-eyes |
| `settlement.partialRun` | 15 min | 1 min–24 h | Institution, by source | Live |
| `settlement.tolerance` | 0 | 0–100 minor units for a line | Institution, by source | Four-eyes |
| `settlement.dateShift` | 2 business days | 0–5 | Institution, by source | Four-eyes |
| `settlement.autoMatchMax` | 10% of a daily limit | 0–1 daily limit | Institution | Four-eyes |
| `settlement.exceptionDeadline` | 3 business days; 1 where a customer was charged | 1–10 | Country, Institution | Four-eyes |

## 10. Permissions

| Permission | Allows | Operations |
|---|---|---|
| `wallet.settlement.view` | Read batches, positions, statements, runs and exceptions | `settlement.ListBatches`, `GetBatch`, `ListPositions`, `GetPosition`, `ListStatements`, `GetStatement`, `GetReconciliation`, `ListExceptions`, `GetException` |
| `wallet.settlement.import` | Fetch a statement or bring one by hand | `settlement.ImportStatement`, `StartReconciliation` |
| `wallet.settlement.prepare` | Hold batches; prepare payments and resolutions | `settlement.ExportBatch`, `HoldBatch`, `ApproveBatch`, `PayOutNow`, `PayCounterparty`, `ResolveException` |
| `wallet.settlement.approve` | Sign batches, payments, statements by hand and resolutions as the second person | Signs `settlement.ApproveBatch`, `PayOutNow`, `PayCounterparty`, `ImportStatement`, `ResolveException` |

## 11. App pages

None. The plugins `merchant_tools` and `agent_tools` show batches, reserve and the payout at once.

## 12. Portal pages

- Batches: state, sums, warnings and lines; hold, sign, export.
- Positions: exposure against the cap, money in advance, next supply, proposals.
- Statements: expected, received, late and corrected ones; whether the watch gets a second delivery.
- Comparison: runs by source and day; booking of the day with its signatures.
- Exceptions: by age and kind, with the three sides next to each other; proposal and signature.

All of them: [operations portal](../ui/operations-portal.md). Merchants see their batches in the [business portal](../ui/business-portal.md).

## 13. Acceptance examples

| ID | Given | When | Then |
|---|---|---|---|
| `STL-003/a` | An intruder in `merchants` hands over a new payout account without the confirmation of the owner | A batch of ETB 40,000.00 is due | The guard refuses the account with `EVIDENCE_INVALID`; the money goes to the account registered before |
| `STL-004/a` | A merchant ended the old account and confirmed a new one on Monday at 10:00 | The cut-off on Tuesday at 02:00 gives ETB 5,200.00 | The batch waits as `approved` until 10:00 and is then paid once |
| `STL-010/a` | Payments of ETB 100.00, 200.00 and 300.00; the third is posted in the second of the cut-off | Two jobs close the batch at the same moment | One batch with ETB 300.00 and the next with ETB 300.00, or one with ETB 600.00; no line is in two |
| `STL-013/a` | Reserve share 10% for 90 days | Day 1 brings net payments of ETB 10,000.00 | ETB 1,000.00 are kept on day 1 and released in the batch of day 91 |
| `STL-014/a` | Unsettled ETB 500.00, reserve ETB 300.00, wallet ETB 200.00 | A chargeback of ETB 1,350.00 arrives | 500.00, 300.00 and 200.00 are taken; ETB 350.00 stand on `1320` |
| `STL-015/a` | The same merchant, reserve share 0 | The next day brings net payments of ETB 2,000.00 | ETB 350.00 are recovered, ETB 1,650.00 are paid |
| `STL-016/a` | Minimum ETB 100.00 | A batch gives ETB 64.50 | `carried`; the next batch begins with ETB 64.50 |
| `STL-021/a` | A batch of ETB 900,000.00 is above the step | Finance operator and finance controller sign in the operations portal | `WLT-2759`; the batch stays `held` until a finance controller signs in the safety console |
| `STL-023/a` | The answer to a payout of ETB 12,000.00 is lost | The next cut-off comes before the bank has answered | The new batch does not contain the ETB 12,000.00; the enquiry finds the transfer, and the first batch is `paid` once |
| `STL-025/a` | A payout of ETB 8,000.00 was completed | The bank returns it, because the account was closed | A line `return` of ETB 8,000.00 stands in the next batch; the account waits for a new confirmation |
| `STL-028/a` | A new merchant with the timing `delayed` | The owner asks for ETB 1,500.00 at once | `WLT-1254` with the date of the next payout |
| `STL-029/a` | ETB 3,000.00 are unsettled at 02:00:00 | Cut-off and payout at once arrive together | One batch with ETB 3,000.00; the later request finds nothing (`WLT-1251`) |
| `STL-041/a` | Cap ETB 6,000,000.00, exposure ETB 5,998,000.00 | A payment of the partner of ETB 4,000.00 is booked | The position is `cut_off`; after at most 5 s the next payment gets `WLT-1262`. ETB 3,000,000.00 from the partner open it again |
| `STL-044/a` | Need until the next supply ETB 3,000,000.00, reserve ETB 500,000.00 | The settlement account holds ETB 9,000,000.00 | A report and a proposal to move ETB 5,500,000.00 back |
| `STL-046/a` | The last proof shows own money of ETB 100,000.00 | Two staff sign a withdrawal of ETB 120,000.00 | `WLT-1263` |
| `STL-052/a` | Statement 118 closed with ETB 7,200,000.00 | Statement 119 opens with ETB 7,150,000.00 | `WLT-1257`; `balance_break` over ETB 50,000.00; the lines are compared, nothing is booked |
| `STL-054/a` | Report 88 with 1,000 lines was compared; one line said ETB 500.00 | Two people accept the correction to ETB 50.00 | 999 matches stay; `statement_changed` over ETB 450.00 |
| `STL-061/a` | Two transfers of ETB 250.00 on one day | One line of ETB 250.00 arrives without a reference | No match; an exception shows both candidates |
| `STL-062/a` | A file with 412 payments, together ETB 1,204,310.00; tolerance 5 minor units | The bank shows one debit of ETB 1,204,310.02 | 412 payments are matched to one line; ETB 0.02 are booked as `network_cost` |
| `STL-063/a` | A transfer of ETB 750.00 is `pending`, outcome unknown | The report of the network lists it as paid | The movement is `completed` with the line as evidence |
| `STL-064/a` | A transfer of ETB 2,500.00 is `failed`, the money is free again | The report lists it as paid | The movement stays `failed`; `contradicts_final`; ETB 2,500.00 stand on `1900` |
| `STL-081/a` | A bill payment of ETB 480.00 is `completed` | The report of the biller for its day does not contain it | `missing_outside` with `customer_charged`, due after 1 business day; `support` opens a dispute |
| `STL-092/a` | The exit `settlement` is stopped from 01:50 to 04:10 | Batches of ETB 10,000.00, 20,000.00 and 30,000.00 are closed at 02:00 | They wait as `approved` and are paid after 04:10 in this order, each once |

## 14. Decisions taken here

| Decision | Reason | How to change it |
|---|---|---|
| The step of a payout is `staff.moneyStep` times the smallest daily limit of the levels in use; a currency without a limit of the country has no terms, so that nothing is paid in it | Stricter reading of "daily product limit": a smaller step calls two people sooner | ADR |
| A payout at once to a bank is told to arrive at the end of the next business day | No bank says in advance when it books; a promise that is too early is worse | A time of the connector |
| A batch is a range of ledger lines, not a choice by time | No line can be lost or taken twice, also when clocks differ | Decision record |
| Payouts below the step need no person | The watch computes the rule again, and the money can go only to a registered account | `staff.moneyStep`, `settlement.warnings` |
| The money of an unclear payout never enters another batch | Paying twice is worse than paying late | Decision record |
| A line without explanation is booked to `1900` or `2900` at once | Account `1000` always equals the bank, and nothing hides in a balance | Decision record |
| Equal amount and date alone are a weak match | Equal amounts on one day are frequent | `settlement.autoMatchMax` |
| Agents are paid the float above a ceiling | Float is money paid in advance; `agents` pays the commission itself | Agreement |
| The cap covers the refill days and one day more | Money of a day arrives after the refill days, while the next day already runs | `settlement.refillDays` |
| `settlement.EndPayoutAccount` takes the pass of `merchant.EndPayoutAccount` or `agent.EndPayoutAccount` only; every older account of the counterparty then waits for a new confirmation; a company owner needs `shop.owner` | W-0021 point 1; stricter reading | — |
| Batches and payouts at once open to the party of the pass: the counterparty's own party, or a person who acts for it with `shop.report` or `shop.owner` for reading and `shop.owner` for a payout. A pass that a module hands on is checked the same way; a pass for one shop opens nothing | The table of this module names the party, so nobody else has to be believed (`ARC-087`) | The shops of a merchant in this module |
| The console of a signer is not in the evidence: `staff` is asked (`may_decide`) with the total and whether it is above `staff.moneyStep`; no answer keeps the batch `held` | Stricter reading | `staff` states the second look |
| A batch that differs books nothing, pays nothing and cannot be released or carried | `STL-012`; resolving it is `STL-082` | Exceptions step |
| What a carried batch holds is taken by the batch that is closed next (`carried_into`), not fixed when a batch opens | A held batch can be carried after the next one is open | — |
| The reserve is its share of the net payments, rounded half to even; a negative result is carried | Platform rounding; a payout is never below zero | — |
| The first batch takes the first version of its agreement, each later one the version that came into force next | Lines posted before a new version stay under the old one, also when the first cut-off comes later (`STL-001`) | Decision record |
| A payout at once must name the destination that was shown, also for the wallet | Only exactly that content was confirmed (`STL-027`) | Decision record |
| A batch that the rule approved is held when its account is younger than the warning window, also after it has waited as in `STL-004/a` | Stricter than the example: a young account needs two staff | `settlement.warnings` |
| The float up to the ceiling is kept apart and carried into the next batch; the interface counts it in `carriedOut`. A ceiling needs payment to an account; a `closing` batch keeps none | The sums of a batch stay complete (`STL-031`) | Agreement |
| The first answer of `PayOutNow` is kept for its key, the batch as it then was | Two calls at one moment get one answer | Decision record |
| A new account retries a failed payout; while the counterparty is suspended the batch is then `held` | A decision from before the suspension releases nothing (`STL-026`) | Decision record |
| The delay also holds for a batch of the kind `closing`: its younger lines go into a later `closing` batch | The document names no exception, and money that leaves early is not taken back (`STL-030`) | Agreement |
| While the bound of a delayed cut-off lies before a new version, the next batch keeps the old version | Lines that wait were posted under it (`STL-001`) | Decision record |
| A bound that is fewer than `delay_days` − 1 days of 23 hours back is no answer, for the module and for the database | A business day is never nearer than a calendar day | Settings |
| A run does its steps one by one, each stored with its result: what cancels out, rules 1 to 6, what is left, the booking, the end. At most 50,000 exact matches or 1,000 differences are stored at once | A stop loses at most one part (`STL-091`), and a day of a million lines holds no long lock (`STL-095`) | — |
| What the engine of movements says about a contradicting result opens one `contradicts_final` for each movement, for ever: also after people have decided, a repeat opens nothing. A completed movement that was not carried out counts as money that left a customer | `MOV-026`; the engine offers it at least once | — |
| An exception whose posting is under way (`proposed`) is not ended by a later statement; that statement then opens `contradicts_final` for its line. An open one is ended by it | Exactly one of the two acts (`STL-083`) | Decision record |
| The first statement of an account has nothing to follow and is taken as the start of its chain | There is no balance to compare it with | — |
| A line that a correction adds, and that no run has judged yet, counts as unclear in the booking of its day | Account `1000` always equals the statement (`STL-068`) | — |
| A net payment is never above the smaller of ledger and outside report, less what is under way; a withdrawal never above the own money, less everything signed since the proof | Two orders at one moment cannot spend the same money (`STL-045`, `STL-046`) | Decision record |
| A payment from an account with an open `missing_inside` is refused with `WLT-0018`, not only not proposed | Stricter reading of `STL-085` | Decision record |
| The booking of the day moves nothing and is carried out in every level of the platform; every other order waits for the level normal | It writes down what the bank has done (§15.4) | `resilience` |
| `ExportBatch` writes amounts in minor units, parts of 48 KiB, and no cell that a table program reads as a formula. The page (`PDF`) comes from the part `worker` and the form `batch`, with every line and at most 50,000; a larger batch, and an installation without the part, get `FEATURE_DISABLED` and the table | Nothing is left out of a page in silence | — |
| `changeId` of an exception stays empty | The evidence of a call names both signers but not the change of `staff` | `staff` adds it to the evidence |
| A payout to a wallet that failed is carried by the next run of the job; one to an account only when that account is ended, returned or no longer in the register, else it waits for its owner | Nobody can name another wallet; an account that can be used is not replaced by the module | Decision record |
| Before a carry `movement` is asked again and must still say `failed` or nothing under the key; while the counterparty is suspended nothing is carried and the hold stays | Nothing unknown ends a hold (`STL-023`, `STL-026`) | Decision record |
| The refusal `WLT-1255` carries the next date of the schedule as the date of the answer; where no date can be read, the refusal is that of no answer | No deadline for the decision of people is set anywhere, and `STL-028` names the next payout | Setting of a deadline |


## 15. Reference tables

### 15.1 Counterparties

| Counterparty | Accounts | Paid with | Lines |
|---|---|---|---|
| Merchant, partner with a merchant account | `2210`, `2220`, `2200`, `1320` | `settlement_payout` | Payments with fee and tax, refunds, chargebacks, returns |
| Agent | `2100`, `1320` | `settlement_payout`, above the ceiling or at the end of the contract | Cash services, float transfers, commission as paid by `agents` |
| Biller | `2410`, in advance `1120` | `network_settlement` | Bills, airtime, prepaid products, reversals |
| Partner without a merchant account, remittance | `2420`, `1120` | `network_settlement` | Payments to and from the partner |
| Payment network | `2400`, `1100` | `network_settlement`, net | Payments out and in, returns, fees |
| Card processor | `1110` | `network_settlement`, net | Cleared payments, top-ups, chargebacks, fees |
| Authority | `2500`, `2510`, `2420` | `network_settlement` | Taxes, amounts for charity, unclaimed money |
| The institution | `3000`, `5100` | `income_withdrawal`, `network_cost` | — |

### 15.2 Kinds of exceptions

| Kind | What was found | Allowed resolutions |
|---|---|---|
| `missing_outside` | A completed payment is not in the statements that cover its time | `match` to a later line; `return`; `reversal` |
| `missing_inside` | Money left, and no movement explains it | `match`; `network_settlement` when it comes back; `network_cost` |
| `unknown_credit` | Money came, and no movement explains it | `match`; `adjustment` to the receiver; `network_settlement` back to the sender |
| `amount_differs` | Same reference, other amount | `network_cost`; `adjustment`; corrected statement |
| `contradicts_final` | The outside result contradicts a final state | `return`; `reversal`; `adjustment`; `network_settlement`; `network_cost` |
| `executed_twice` | One payment stands in the statement twice | `return`; `network_settlement`; `network_cost` |
| `currency_differs` | No amount in the currency of the movement | `match` with the amount that the counterparty confirms; `network_cost` |
| `date_differs` | Dates further apart than `settlement.dateShift` | `match` |
| `balance_break`, `statement_missing` | Gap between two statements, or a late one | The missing or corrected statement |
| `statement_changed` | A correction contradicts what was booked | `reversal`; `adjustment`; `network_settlement` |
| `batch_differs` | Sums, lines and ledger do not agree | `adjustment` after a proof of the ledger |
| `mirror_differs`, `transit_differs` | Difference in connected mode, or between transit account and open holds | `match`; `adjustment`; correction in the bank's system |

A written-off difference is a `network_cost`. Above `staff.moneyStep` each resolution is of class `S3`.

### 15.3 Matching rules

| No. | Rule | Needs a person |
|---|---|---|
| 1 | The request key is equal | no |
| 2 | The reference of the movement stands in the line | no |
| 3 | The reference of the outside system is the one stored with the movement | no |
| 4 | Structured reference, side and amount are equal, dates within `settlement.dateShift` | no |
| 5 | Known parts add up to the line: payments of one file, net amount of one report, lines of one clearing | no |
| 6 | Side, amount and account are equal, dates within the shift, exactly one candidate on each side | above `settlement.autoMatchMax` |

Rules 1 to 3 also need equal side, amount and currency; if only the amount differs, then the result is `amount_differs`.

| Outside system | Statement | Rules | Compared with | Parts of a sum |
|---|---|---|---|---|
| Bank: safeguarded and settlement accounts | `account_statement` by call or file, each business day or more often | 1 to 6 | `1000` | Payment files, net payments |
| Payment network | `settlement_report` after each settlement | 1, 3, 5 | `1100`, `2400` | The net amount is one line at the bank |
| Card processor | `card_clearing`, `settlement_report` | 3, 5 | `1110`, with the cleared amount | All lines of a settlement date |
| Biller | `settlement_report` | 1, 3, 5 | `2410`, `1120` | Payments of a day |
| Remittance partner | `settlement_report` | 3, 1, 5 | `2420`, `1120` | Transfers of a day |
| Bank's wallet system | Entries of each business day | 1, 5 | Mirror accounts | Lines of the collecting wallet |
| Transit account of the core | `account_statement` | 1 | Open holds | — |

### 15.4 Journals of the types defined here

| Type and use | Journal |
|---|---|
| `settlement_payout` to a merchant; F and T only at once | Dr `2210` total · Cr `2200` or `2400` A · Cr `4000` F · Cr `2500` T |
| `settlement_payout`, reserve kept or released | Dr `2210` A · Cr `2220` A, or back |
| `settlement_payout` to an agent | Dr `2100` A · Cr `2400` A |
| `network_settlement`, payment out | Dr `2400`, `2410`, `2420`, `2500`, `2510` or `1110` A · Cr `1000` A |
| `network_settlement`, payment in | Dr `1000` A · Cr `1100`, `1110`, `1120` or `2420` A |
| `network_settlement`, in advance to a supplier | Dr `1120` A · Cr `1000` A |
| `network_settlement`, supply of a settlement account | Dr `1000` A · Cr `1000` A of another bank account |
| `network_settlement`, line without explanation | Dr `1900` A · Cr `1000` A, or Dr `1000` A · Cr `2900` A; cleared by the opposite journal |
| `network_cost` | Dr `5100` A · Cr `1000`, `1100`, `1110`, `1120`, `1900`, `2400`, `2410` or `2420` A |
| `income_withdrawal` | Dr `3000` A · Cr `1000` A |

Money in transit (`1200`) is cleared by the second step of `bank_transfer_in` when its line is matched. A booking of what the bank or network has already done sends nothing and needs no permit.
