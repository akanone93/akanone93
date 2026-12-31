# Lending (`LND`)

A customer borrows from the bank or from a partner lender, sees the whole cost before accepting, receives the money in the own account, repays by a clear schedule and gets help when repayment becomes difficult. The module holds loan products, applications, decisions, offers, loans, schedules, collection and records for the credit bureau. Money moves only through `movement`.

| | |
|---|---|
| Module | `lending` · prefix `LND` · risk High |
| Depends on | `movement`, `wallets`, `ledger`, `risk`, `consent`, `connectors`, `parties`, `messages`, `configuration` |
| Used by | `onboarding` (closure), `operations`, `reporting`, `marketplace` (offers), through events |
| Package and schema | `wallet/backend/modules/lending`, schema `lending` in `core` |
| Errors | `WLT-1950` to `WLT-1999` |

## 1. Scope

**In:** loan products, eligibility, application, decision, offer and contract, payout, schedule and interest, repayment, cancellation right, arrears, penalties, hardship, restructuring, write-off, guarantors, staff review, records to the credit bureau, loans kept by a bank loan system or a partner lender.
**Out:** execution of payments (`movement`), accounts and journals (`ledger`), approval and PIN (`identity`), consent records (`consent`), risk and screening rules (`risk`), delivery of messages (`messages`), savings (`savings`), card credit (`cards`), settlement of merchants (`settlement`).

## 2. Data

No field of this module is personal data. Names, documents, income evidence and free text are held by `parties` or in the vault and referred to by ID. Money fields are `Money`, rates are `Ppm`.

### 2.1 Product (configuration document of the kind `loan_products`)

| Field | Type | Notes |
|---|---|---|
| `code`, `version` | text, integer | Version by the life cycle of `configuration` |
| `kind` | `instalment`, `short`, `cover`, `salary_advance`, `merchant_advance`, `purchase`, `murabaha` | `short` runs at most 60 days |
| `amount_min`, `amount_max`, `currency` | `Money` | |
| `term_min`, `term_max` | days or months | |
| `rhythm` | `single`, `weekly`, `biweekly`, `monthly`, `share_of_sales` | |
| `interest_method` | `declining`, `flat`, `none` | `murabaha` uses `none` and a mark-up |
| `yearly_rate`, `fixed_fee`, `markup` | `Ppm`, `Money`, `Ppm` | Mark-up as a share of the price |
| `day_count` | `actual/365`, `30/360` | |
| `fees` | list: code, value, moment (`disbursement`, `instalment`) | |
| `penalty` | rate per day or fixed, cap | |
| `grace_days`, `cancellation_days` | integers | |
| `early_repayment` | fee in `Ppm`, may be zero | |
| `partial_auto`, `advance_share`, `advance_max_days` | boolean, `Ppm`, integer | |
| `insurance`, `guarantor` | `none`, `optional`, `required` | |
| `levels`, `segments`, `channels` | lists | |
| `exposure_group`, `exposure_max` | text, `Money` | |
| `interest_on_penalty` | boolean | Default false |
| `islamic` | boolean | Penalties go to account `2510` |

### 2.2 `application`

| Field | Type | Notes |
|---|---|---|
| `id` | `app_` | |
| `party_id`, `acting_for` | `pty_` | |
| `product_code`, `product_version` | | Fixed at start |
| `amount`, `term`, `purpose_code` | | Asked values |
| `payout_target` | `wal_`, `acc_`, `mer_` | |
| `state`, `reason_codes`, `channel`, `language` | | |
| `answers` | map of code to value | Structured answers only |
| `document_refs` | list of references | Held by `parties` |
| `guarantee_id` | ID or empty | |
| `expires_at`, `etag` | instant, integer | |

### 2.3 `decision`

| Field | Type | Notes |
|---|---|---|
| `application_id`, `number` | | Append only |
| `inputs` | map | Every value used, with its source and time |
| `rule_version`, `product_version`, `score_reference` | | |
| `result` | `approve`, `refer`, `refuse` | |
| `approved_amount`, `approved_term` | | |
| `reasons` | list of codes | Ordered by weight |
| `decided_by` | `system` or staff ID | |
| `note_ref` | `nte_` | |

### 2.4 `offer`

| Field | Type | Notes |
|---|---|---|
| `application_id`, `version` | | |
| `amount`, `paid_out`, `instalments`, `total_cost`, `yearly_cost` | | `yearly_cost` in `Ppm` |
| `penalty_text_code`, `cancellation_days` | | |
| `contract_hash`, `fact_sheet_ref`, `contract_ref` | | Documents through `message.GetDocument` |
| `valid_until`, `opened_at`, `accepted_at`, `approval_id` | | |

### 2.5 `loan`

| Field | Type | Notes |
|---|---|---|
| `id` | `lon_` | |
| `application_id`, `party_id`, `product_code`, `product_version` | | |
| `mode` | `native`, `connected` | |
| `provider_reference` | text | Connected mode |
| `principal`, `outstanding`, `interest_due`, `penalty_due`, `costs_due` | `Money` | |
| `accrued_fraction` | decimal, 12 places | Interest not yet posted |
| `state`, `days_late`, `arrears_class` | | |
| `disbursed_on`, `disbursement_movement_id` | date, `mov_` | |
| `auto_permission_id` | | |
| `previous_loan_schedule`, `claim_remaining` | | After restructuring and write-off |
| `penalty_stopped`, `reminders_paused_until` | boolean, date | |
| `etag` | integer | |

### 2.6 `instalment`, `accrual`, `allocation`

| Field | Type | Notes |
|---|---|---|
| `instalment`: `loan_id`, `schedule_version`, `number` | | |
| `instalment`: `due_date`, `pay_date` | date | `pay_date` is the next business day where `due_date` is not one |
| `instalment`: `principal`, `interest`, `fees`, `paid_principal`, `paid_interest`, `paid_fees`, `state` | | |
| `accrual`: `loan_id`, `business_date`, `base`, `amount`, `posted_journal` | decimal, 12 places | Unique per loan and date |
| `allocation`: `loan_id`, `movement_id`, `costs`, `penalty`, `interest`, `principal`, `effective_date` | | Unique per movement |

### 2.7 `permission`, `guarantee`, `hardship`, `contact`, `bureau_record`

| Field | Type | Notes |
|---|---|---|
| `permission`: `loan_id`, `source_ref`, `approval_id`, `partial_allowed`, `state` | | Automatic repayment |
| `guarantee`: `application_id`, `loan_id`, `guarantor_party_id`, `approval_id`, `state` | | Code stored as a keyed hash, `secret` |
| `hardship`: `loan_id`, `reason_code`, `note_ref`, `option`, `new_schedule_version`, `state`, `decided_by`, `approved_by` | | |
| `contact`: `loan_id`, `staff_id`, `at`, `kind`, `outcome_code`, `note_ref` | | Contact recorded by staff |
| `bureau_record`: `loan_id`, `period`, `content_hash`, `state`, `sent_at`, `dispute_reason_code`, `due_at` | | Monthly record and dispute |

## 3. States

### 3.1 Application

```mermaid
stateDiagram-v2
  [*] --> started
  started --> submitted
  submitted --> checking
  checking --> waiting_documents
  waiting_documents --> checking
  checking --> review
  review --> waiting_documents
  checking --> offered
  review --> offered
  checking --> refused
  review --> refused
  offered --> accepted
  started --> withdrawn
  submitted --> withdrawn
  checking --> withdrawn
  waiting_documents --> withdrawn
  review --> withdrawn
  offered --> withdrawn
  started --> expired
  waiting_documents --> expired
  offered --> expired
  accepted --> [*]
  refused --> [*]
  withdrawn --> [*]
  expired --> [*]
```

| From | To | When |
|---|---|---|
| — | `started` | The customer opens an application |
| `started` | `submitted` | All steps complete and data explained and confirmed |
| `submitted` | `checking` | At once |
| `checking` | `waiting_documents` | A required document is missing or unreadable |
| `waiting_documents` | `checking` | The document arrived |
| `checking` | `review` | The result is `refer`, scoring or bureau failed, or a person was asked for |
| `review` | `waiting_documents` | Staff ask for a document |
| `checking`, `review` | `offered` | Approved |
| `checking`, `review` | `refused` | Refused |
| `offered` | `accepted` | Accepted with approval within validity |
| `started` to `offered` | `withdrawn` | The customer withdraws |
| `started`, `waiting_documents` | `expired` | No action for `lending.applicationLifetime` |
| `offered` | `expired` | `lending.offerValidity` has passed |

`accepted`, `refused`, `withdrawn` and `expired` are final. A `refused` application with a request for a person opens a new review entry and a new application in `review`.

### 3.2 Loan

```mermaid
stateDiagram-v2
  [*] --> accepted
  accepted --> disbursing
  disbursing --> active
  disbursing --> cancelled
  active --> overdue
  overdue --> active
  active --> restructured
  overdue --> restructured
  restructured --> overdue
  active --> repaid
  overdue --> repaid
  restructured --> repaid
  active --> cancelled
  overdue --> cancelled
  restructured --> cancelled
  overdue --> written_off
  restructured --> written_off
  active --> written_off
  written_off --> cancelled
  repaid --> [*]
  written_off --> [*]
  cancelled --> [*]
```

| From | To | When |
|---|---|---|
| — | `accepted` | The offer is accepted |
| `accepted` | `disbursing` | The payout movement is submitted |
| `disbursing` | `active` | `movement.completed` of the payout |
| `disbursing` | `cancelled` | Payout `failed`, `refused`, `cancelled` or `expired` |
| `active`, `restructured` | `overdue` | A scheduled amount is unpaid after its pay date |
| `overdue` | `active` | All overdue amounts are paid; a restructured loan returns to `restructured` |
| `active`, `overdue` | `restructured` | A new schedule is agreed |
| `active`, `overdue`, `restructured` | `repaid` | Nothing is owed |
| `active`, `overdue`, `restructured` | `cancelled` | Cancellation right completed, or fraud confirmed |
| `active`, `overdue`, `restructured` | `written_off` | Write-off approved by two persons |
| `written_off` | `cancelled` | Fraud confirmed later |

`repaid` and `cancelled` are final. `written_off` is final except for confirmed fraud; its claim remains.

### 3.3 Other life cycles

| Entity | From | To | When |
|---|---|---|---|
| Instalment | `open` | `partly_paid`, `paid`, `overdue` | Allocation or day-end |
| Instalment | `partly_paid` | `paid`, `overdue` | Allocation or day-end |
| Instalment | `overdue` | `paid` | Allocation |
| Instalment | `open`, `partly_paid`, `overdue` | `replaced` | New schedule, cancellation or write-off; `paid` and `replaced` are final |
| Permission | `active` | `ended` | Withdrawn by the customer, loan closed, or source closed; final |
| Guarantee | `invited` | `accepted`, `declined`, `lapsed` | Guarantor answers or the offer lapses |
| Guarantee | `accepted` | `released` | Loan `repaid` or `cancelled`, application or offer ends, the guarantor withdraws before the payout is submitted, or a new schedule ends later or costs more; `declined`, `lapsed`, `released` are final |
| Hardship | `requested` | `proposed` | Staff propose an option |
| Hardship | `requested`, `proposed` | `refused`, `lapsed` | Staff refuse, or no answer in `lending.hardshipAnswerTime` |
| Hardship | `proposed` | `agreed` | Second staff member approves and the customer accepts; `agreed`, `refused`, `lapsed` are final |
| Bureau record | `pending` | `sent`, `rejected` | Bureau answers |
| Bureau record | `rejected` | `pending` | Corrected |
| Bureau record | `sent` | `disputed` | Customer disputes |
| Bureau record | `disputed` | `corrected`, `confirmed` | Staff decide; `corrected` leads to `pending` of a new record; `confirmed` returns to `sent` |

## 4. How it works

In the `native` mode the loan is kept in this module and on ledger accounts `1300`, `1310` and `1390`. In the `connected` mode a `loan_provider` (the bank's loan system or a partner lender) keeps the loan; this module stores a mirror, shows the same pages and starts the payments. A capability set from the provider says which of these work: `partial_repayment`, `early_settlement_quote`, `cancellation`, `hardship`, `restructure`, `schedule`. An operation without its capability is not offered.

### 4.1 Schedule

For `declining` with monthly, weekly or biweekly rhythm, amount `P`, `n` instalments and periodic rate `i` (yearly rate divided by 12, 52 or 26), the equal instalment is `A = P × i / (1 − (1 + i)^−n)`, rounded half to even to the smallest unit. For `i = 0`, `A = P / n`. Interest of one period is the sum of daily interest `outstanding × yearly rate / 365` (or `/360` with `30/360`, which counts every month as 30 days), kept with 12 decimals and rounded once per period. Principal of instalment `k < n` is `A − interest_k`. Instalment `n` takes the whole remaining principal plus its interest, and so takes the rounding difference. The first due date lies `lending.firstDueMin` to `lending.firstDueMax` days after payout; a first period of odd length changes only its interest and its principal share. A due date on a non-business day keeps its nominal date for interest; payment is due on the next business day.

For `flat`, interest is `amount × yearly rate × term in years`, spread equally. For a fixed fee or `murabaha`, the fee or mark-up is spread equally over the instalments. In both, the last instalment takes the difference.

**Worked example.** ETB 12,000.00, six monthly instalments, 24% a year, `actual/365`, fee 2% (240.00) taken at payout on 2027-01-15, first due 2027-02-15. `i = 0.02`, `A = 2,142.31`.

| No | Due date | Days | Interest | Principal | Instalment | Outstanding |
|---|---|---|---|---|---|---|
| 1 | 2027-02-15 | 31 | 244.60 | 1,897.71 | 2,142.31 | 10,102.29 |
| 2 | 2027-03-15 | 28 | 185.99 | 1,956.32 | 2,142.31 | 8,145.97 |
| 3 | 2027-04-15 | 31 | 166.04 | 1,976.27 | 2,142.31 | 6,169.70 |
| 4 | 2027-05-15 (Saturday; pay by 2027-05-17) | 30 | 121.70 | 2,020.61 | 2,142.31 | 4,149.09 |
| 5 | 2027-06-15 | 31 | 84.57 | 2,057.74 | 2,142.31 | 2,091.35 |
| 6 | 2027-07-15 | 30 | 41.25 | 2,091.35 | 2,132.60 | 0.00 |

Paid out 11,760.00; total repaid 12,844.15; interest 844.15; total cost 1,084.15.

### 4.2 Yearly cost

The yearly cost `X` is the effective yearly rate of the actuarial method: the value that solves

`Σ_k D_k × (1 + X)^(−s_k) = Σ_l C_l × (1 + X)^(−t_l)`

where `D_k` are amounts paid to the borrower, `C_l` all amounts the borrower must pay (principal, interest, fees, compulsory insurance), and `s_k`, `t_l` the days from the first payout divided by 365. `X` is found to an accuracy of 0.0001 percentage point and shown with two decimals. Penalties and optional services are not included. In the example above `11,760.00 = Σ C_l (1 + X)^(−t_l/365)` with `t` = 31, 59, 90, 120, 151, 181 gives `X` = 36.21%.

## 5. Requirements

### 5.1 Modes and products

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `LND-001` | The module **MUST** serve the modes `native` and `connected` of `lending.mode` through the same operations and pages, and **MUST** offer an operation only where the capability of §4 allows it. | C, E | High | WIP |
| `LND-002` | When a product version is submitted for approval, the module **MUST** check the fields of §2.1, the country pack caps on yearly cost, penalties and fees, the cancellation period and the store rule of `LND-004`, and **MUST** refuse with `WLT-1969` naming every failed check and an example case, also for a `short` product with a term above 60 days or a yearly rate on a method `none`. | U, P | High | WIP |
| `LND-004` | The module **MUST NOT** list or accept, on a channel named by a condition of `lending.appStoreRules`, a product whose yearly cost can exceed the condition's cost or whose whole amount can fall due within its days; it **MUST** offer the product on the other channels and answer `WLT-1971` to a direct call. | U, S, E | High | WIP |
| `LND-005` | A loan **MUST** keep the product version of its offer to the end, also when a newer version becomes active; withdrawing a product **MUST** stop new applications only. | I | High | WIP |
| `LND-006` | If an application, offer or loan would take a party's outstanding principal of an exposure group, or of all products, above the limit, then the module **MUST** reduce the offered amount to the rest, or refuse with `WLT-1953` when the rest is below the product minimum. | P, I | High | WIP |
| `LND-009` | The yearly cost **MUST** be worked out by the method that the pack names (`loans.yearlyCostMethod`: `effective` of §4.2, or `nominal`, the periodic rate times the periods of a year), and offer, contract and advertisement **MUST** name the method. | U, P | High | WIP |
| `LND-007` | When several offers or payouts of one party run at the same time, the module **MUST** reserve exposure under a lock of the party, so that the limits of `LND-006` are never exceeded. | P, I, F | High | WIP |

### 5.2 Application

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `LND-010` | Before the first question, the module **MUST** return which data it will use, from where and why, and **MUST** refuse submission with `WLT-0002` until the customer confirms it. | E | High | WIP |
| `LND-011` | The module **MUST** save every completed step, so that an application can be resumed on another device until `lending.applicationLifetime` after the last action; a second start for the same product **MUST** return `WLT-1954` with the open application. | I, E | Medium | WIP |
| `LND-013` | The module **MUST** ask `credit_bureau` `RequestReport` only after `consent.Check` answers yes for `bureau_request`; otherwise it **MUST** refuse with `WLT-1955` and keep the application in `submitted`. | S, I | High | WIP |
| `LND-014` | The module **MUST NOT** ask for, receive or use contacts, call lists, message lists, photographs or files of the phone; no operation or rule field may carry them. | S, R | High | WIP |
| `LND-015` | The module **MUST** use movements of the party for income and spending only after the customer's consent to assessment of the account history, and **MUST** otherwise send the application to `review` or ask for documents. | S, I | High | WIP |
| `LND-016` | If a required document is missing or unreadable, then the module **MUST** set `waiting_documents`, name each document and send one message; after `lending.applicationLifetime` without the document the application **MUST** become `expired`. | E, F | Medium | WIP |
| `LND-017` | While the party is not `active`, below the age of the product or of `party.majorityAge`, below the level or outside the segment, the module **MUST** refuse the start with `WLT-1951` and the step that would remove the obstacle. | U, I | High | WIP |
| `LND-018` | When a principal acts for a company or shop, the module **MUST** call `party.CheckRight` at start and at acceptance and **MUST** pass its refusal unchanged. | S | High | WIP |
| `LND-019` | If `risk.Decide` answers `refuse`, then the application **MUST** become `refused` with the reason code `safety`; if it answers `hold`, `challenge` or gives no answer in time, the application **MUST** go to `review`. | I, F | High | WIP |

### 5.3 Decision

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `LND-020` | The decision **MUST** apply structured rules on age, level, time as customer, income in and out, existing loans, bureau result and party rating, each rule with a reason code; the result **MUST** be `approve`, `refer` or `refuse`. | U, P | High | WIP |
| `LND-021` | A rule **MUST NOT** use religion, ethnic group, sex, political opinion, health, disability, marital status or a field derived from one of them; a rule set naming such a field **MUST** be refused with `WLT-1969`. | U, S | High | WIP |
| `LND-022` | The module **MUST** approve no more than an amount and term whose instalment, with all other known instalments, is at most `lending.maxInstalmentShare` of the average monthly income; if no amount of at least the product minimum fits, it **MUST** refuse with reason `affordability`. | U, P | High | WIP |
| `LND-023` | The module **MUST** store every decision with all inputs, their sources and times, rule and product versions and score reference, append only, so that running the rules again on the stored inputs gives the same result. | P, I | High | WIP |
| `LND-024` | Where the connector `scoring` is configured, the module **MUST** send `RequestDecision` once per application version and **MUST** treat its score only as an input of the rules. | C | High | WIP |
| `LND-025` | If `scoring` or `credit_bureau` does not answer within the connector's time-out, then the module **MUST** send the application to `review` and **MUST NOT** approve or refuse automatically. | F | High | WIP |
| `LND-026` | When an application is refused, the module **MUST** give the main reasons, at most `lending.reasonCount`, in plain words and the language of the application, name the bureau where its data weighed, and offer a review by a person. | E | High | WIP |
| `LND-027` | When the customer asks for a person to look at a refusal within `lending.reviewRequestTime`, the module **MUST** create a `review` item; the person **MUST** be able to change the result and **MUST** record a reason. | E, I | High | WIP |

### 5.4 Offer and acceptance

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `LND-030` | An offer **MUST** come with a fact sheet of one page showing amount, amount paid out, every instalment with its date, total cost, yearly cost by §4.2, penalties, what happens when payment is late, the cancellation right and the way to complain. | U, E | High | WIP |
| `LND-031` | The yearly cost **MUST** equal the value of §4.2 for every schedule. | P | High | WIP |
| `LND-032` | The offer **MUST** be valid for `lending.offerValidity`; later acceptance **MUST** be refused with `WLT-1956`. | U, F | High | WIP |
| `LND-033` | If the fact sheet of this offer version was not opened, then `lending.AcceptOffer` **MUST** refuse with `WLT-1957`. | S, E | High | WIP |
| `LND-034` | Acceptance **MUST** need an approval of the hash of the contract; if the hash differs from the stored offer, the module **MUST** refuse with `WLT-1958`. | S | High | WIP |
| `LND-035` | When the same acceptance is repeated, or two acceptances arrive at once, the module **MUST** create one loan and return it to both; if party state, exposure or product changed before the first acceptance, it **MUST** refuse with `WLT-1974` and decide again. | P, I, F | High | WIP |
| `LND-036` | When an offer is accepted, the module **MUST** put the contract as PDF into the inbox in the chosen language, made in the part `worker`, and send it by email where the customer asks. | E | High | WIP |

### 5.5 Payout

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `LND-040` | The payout **MUST** go only to a wallet or linked account of the borrower, or for `purchase` to the shop named in the contract, as a movement of type `loan_disbursement` of the principal less fees taken at payout. | S, I | High | WIP |
| `LND-041` | If the payout movement ends as `failed`, `refused`, `cancelled` or `expired`, then the loan **MUST** become `cancelled`, no interest, fee or bureau record **MUST** exist, and the customer **MUST** be told. | I, F | High | WIP |
| `LND-042` | While the outcome of the payout is unknown, the loan **MUST** stay `disbursing`, no second payout **MUST** be made, and interest **MUST** start only on the business date of completion. | F | High | WIP |
| `LND-043` | Where the payout completes on a later business date than the offer assumed, the module **MUST** move every due date by the same days, recompute interest, and **MUST NOT** exceed the total cost shown in the offer. | U, P | High | WIP |

### 5.6 Schedule and interest

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `LND-050` | The schedule **MUST** be computed as §4.1; the sum of principal of all instalments **MUST** equal the principal for every amount, rate, term and currency. | U, P | High | WIP |
| `LND-051` | Interest **MUST** be computed per calendar day on the outstanding principal with 12 decimals, and posted as movement `interest` in whole smallest units at each due date and at month end, the posted total equal to the rounded accrued total; interest of late principal is collected with the next payment, and the share of a `flat`, `murabaha` or fixed-fee loan is posted at its due date and never grows with lateness. | P, I | High | WIP |
| `LND-052` | The module **MUST NOT** charge interest on interest or on penalties, unless the country pack allows it and `interest_on_penalty` is true. | P | High | WIP |

### 5.7 Repayment

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `LND-060` | Automatic repayment **MUST** run only with a permission given with the acceptance approval or by a later approval, naming the source wallet and the rule of partial amounts; the customer **MUST** be able to end it at any time. The permission **MUST** be a mandate (`movement.PutMandate`, `movement.EndMandate`). | S, E | High | WIP |
| `LND-061` | On the pay date, the module **MUST** submit `loan_repayment` at each hour of `lending.debitHours` for the unpaid amount due, referring to the permission, and on later days once a day while the amount is overdue. | I, F | High | WIP |
| `LND-062` | An automatic debit **MUST NOT** leave the wallet below `lending.protectedAmount`; a smaller part **MUST** be taken only where the permission allows partial amounts. | P, I | High | WIP |
| `LND-063` | `lending.PrepareRepayment` **MUST** return the amount due now, the amount that settles the loan today (principal outstanding, interest to today, penalties, costs and early repayment fee) and accept any amount up to the second; for a loan `repaid` or `cancelled` it **MUST** refuse with `WLT-1961`. | U, P | High | WIP |
| `LND-064` | If an amount above the settlement amount is asked, then the module **MUST** refuse with `WLT-1962`; if two repayments complete together and more than is owed arrives, the excess **MUST** be returned to the source within one business day. | P, I, F | High | WIP |
| `LND-065` | A repayment **MUST** be allocated in the order of `lending.allocationOrder`, by default costs, penalty, interest, principal, oldest instalment first, within the order the country pack requires. | U, P | High | WIP |
| `LND-066` | A repayment **MUST** count on the business date on which the movement was authorised, not the booking date; where the day-end had already marked it late, the module **MUST** remove the late state, penalty and bureau mark of that day. | F, I | High | WIP |
| `LND-067` | Another person or an agent **MUST** be able to repay with the loan reference; the payer **MUST** see only a masked borrower name and the amount due. | S, E | High | WIP |
| `LND-069` | In `connected` mode the module **MUST** have a repayment reserved with `service_step`, send `loan_provider` `Repay` once with the movement ID as its key, enquire until the answer is clear, and have the money booked when the provider has accepted it. If the provider refuses, then the reservation **MUST** end and staff **MUST** be alerted. | C, F | High | WIP |

### 5.8 Early repayment and cancellation

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `LND-070` | Early repayment **MUST** reduce interest to the day of payment; an early fee **MUST NOT** exceed the country cap and **MUST** be zero within the cancellation period. A partial early repayment **MUST** keep the instalment amount and shorten the term. | U, P | High | WIP |
| `LND-071` | When notice of cancellation is given within `cancellation_days` from payout, the module **MUST** quote the principal, less any fee taken at payout which is given back, plus interest for the days used, and no other cost, as one `loan_cancellation` movement; a later notice **MUST** be refused with `WLT-1960` and early repayment offered. | U, E | High | WIP |
| `LND-073` | If the money of a timely notice is not returned within `lending.cancellationReturnTime`, then the notice **MUST** lapse, the loan **MUST** continue unchanged and the customer **MUST** be told before and after. | F, E | High | WIP |

### 5.9 Arrears

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `LND-080` | The module **MUST** count days late from the pay date of the oldest unpaid amount and set the class `late_1_30`, `late_31_60`, `late_61_90` or `late_90_plus`. | U, P | High | WIP |
| `LND-081` | At each day-end the module **MUST** compute the allowance on principal and interest of each class by `lending.provisionRates` and book the change since the last run as one `loan_provision` movement per currency; a change above `lending.provisionReview` **MUST** wait for `lending.ReleaseAllowance` before it is booked. | I | High | WIP |
| `LND-082` | A penalty **MUST** start only after `grace_days`, follow the product, stop at `lending.penaltyCap` and, for Islamic products, be booked to `2510` and never to income. | U, P | High | WIP |
| `LND-083` | Reminders **MUST** follow `lending.reminderPlan` through `message.Send`, only within `lending.reminderWindow` of the institution's time, one per loan and step. | U, F | High | WIP |
| `LND-084` | A message of arrears **MUST NOT** go to any person other than the borrower and an accepted guarantor, and its template **MUST** state facts and ways to get help without threats. | S, R | High | WIP |
| `LND-085` | When staff contact a borrower about arrears, the module **MUST** record time, kind and outcome, **MUST** give the telephone number for it only within `lending.reminderWindow`, and **MUST** refuse to record a contact with a third person about the debt. | I, S | Medium | WIP |
| `LND-086` | While a hardship request is open or agreed with the option `pause`, penalties and reminders **MUST** stop, and a second request while one is open **MUST** be refused with `WLT-1968`; staff **MUST** also be able to stop penalties with a reason. | U, I | High | WIP |
| `LND-087` | When `party.statusChanged` shows `deceased`, the module **MUST** end permissions, stop interest, penalties and reminders, and put the loan in the queue `loan_review` for the claim against the estate or insurer. | I | High | WIP |

### 5.10 Hardship, write-off and fraud

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `LND-090` | A customer **MUST** be able to ask for help from any loan page; the module **MUST** create a `hardship` queue item with a deadline and pause reminders until the decision. | E | High | WIP |
| `LND-092` | An option (lower instalments, pause, longer term) **MUST** be proposed by one staff member, approved by a second and accepted by the customer before the new schedule takes effect, linked to the old one. | S, I, E | High | WIP |
| `LND-093` | A write-off **MUST** need two persons, use movement `loan_writeoff`, keep the claim in `claim_remaining`, and record later payments against it as `loan_recovery`. | S, I | High | WIP |
| `LND-094` | When staff with two persons confirm that the named borrower did not take the loan, the module **MUST** cancel it, end permissions, return what that person paid and send a removal record to the bureau. | S, I | High | WIP |

### 5.11 Cover, merchant advance, guarantor

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `LND-100` | Where a `cover` product applies to a payment that lacks funds, `lending.CheckCover` **MUST** return the offer with its total cost as a separate choice; nothing **MUST** be borrowed without its own acceptance and approval, and a cover loan already paid out **MUST** remain cancellable if the payment then fails. | S, E | High | WIP |
| `LND-102` | For a `merchant_advance`, when `settlement.batchPaid` arrives, the module **MUST** debit the permitted merchant wallet by `advance_share` of the batch, at most what is owed, once per batch. | P, I, F | High | WIP |
| `LND-103` | If a `merchant_advance` is not repaid after `advance_max_days`, then the rest **MUST** fall due at once and follow the arrears rules. | U | High | WIP |
| `LND-104` | Where a product needs a guarantor, the applicant **MUST** pass an invitation code; the guarantor **MUST** be a different, `active`, identified party of age, not a minor, see by `lending.GetGuarantee` the masked name of the borrower, amount, currency, instalments with dates, total to pay, yearly cost, the most that can ever be owed, when it is asked for, how to withdraw and the documents of contract and guarantee, and no income, score, reason, other loan, balance or contact, and accept with `approve` the hash of exactly that version after `lending.guarantorWait` and after the required documents were opened, else `WLT-1965`. The first eligible person who opens a code is bound to it; a wrong, used or ended code and a person who cannot be a guarantor get the same answer, and tries are limited for each person and phone. The guarantor **MAY** withdraw until the payout is submitted, and the offer then ends ([W-0025](../adr/w-0025-guarantor-view.md)). | S, E | High | WIP |
| `LND-105` | The module **MUST** inform an accepted guarantor before the offer is accepted, when the loan first becomes `overdue`, at each new arrears class and at closure. | E | High | WIP |

### 5.12 Staff, day-end, bureau, USSD

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `LND-110` | A staff member **MUST** decide only up to the limit of the role in `lending.staffLimits` and never an application or loan of the own person or a related one (`WLT-1966`, `WLT-1967`); of two decisions on one item the second **MUST** receive `WLT-0006`, and the item **MUST** show all inputs, documents, reasons, exposure and history on one page. | S | High | WIP |
| `LND-120` | When `ledger.dayClosed` arrives, the module **MUST** run accrual, due, overdue, penalty and allowance once per business date; a repeated or interrupted run **MUST** continue and **MUST NOT** book anything twice. | P, F | High | WIP |
| `LND-121` | The day-end run of 1,000,000 loans **MUST** finish within 30 min on the reference installation. | L | High | WIP |
| `LND-130` | Once a month the module **MUST** send `credit_bureau` `SubmitRecords` for every loan of a party, once per loan and period, only where `consent` or the law permits. | C, I | High | WIP |
| `LND-131` | When a customer disputes a record, the module **MUST** mark it `disputed`, decide within `lending.bureauCorrectionTime` and send the correction; past the time it **MUST** alert staff. | E, F | High | WIP |
| `LND-140` | On USSD, the module **MUST** show eligibility, and for one offer the amount, total cost and due date on one screen before the PIN ([proofs](../contracts/proofs.md) §2.5), send the fact sheet to the inbox and by SMS, count this screen as the opened fact sheet of `LND-033`, create no loan when the session ends before the PIN, and allow balance and repayment. | E | High | WIP |

### 5.13 Closing and provider mirror

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `LND-150` | As `ClosureParticipant`, the module **MUST** list as obligations every loan not `repaid` or `cancelled`, remaining write-off claims and accepted guarantees; at closing it **MUST** withdraw open applications. | I | High | WIP |
| `LND-151` | In `connected` mode, the module **MUST** refresh a loan by `GetLoan` and `ListInstalments` when shown and older than `lending.providerCacheAge`, show the age of the data, and on failure show the last copy marked as old. | C, F | Medium | WIP |
| `LND-152` | If `loan_provider` `CreateLoan` gives no clear answer, then the module **MUST** keep `disbursing`, ask by `GetLoan` with the same key and **MUST NOT** send a second creation. | F, C | High | WIP |

## 6. Operations

| Operation | Caller | Purpose | Approval |
|---|---|---|---|
| `lending.ListProducts` | `customer`, `merchant`, `business` | Products available for this party and channel | `session` |
| `lending.CheckEligibility` | `customer`, `merchant`, `business` | Whether and how much, without a bureau request | `session` |
| `lending.CheckCover` | `customer` | Cover offer for a lacking amount | `session` |
| `lending.StartApplication`, `SaveStep`, `SubmitApplication`, `WithdrawApplication` | `customer`, `merchant`, `business` | Application | `session` |
| `lending.GetApplication` | `customer`, `merchant`, `business`, `staff` | State, offer and reasons; for staff with all inputs of the decision | `session`, `permission` |
| `lending.ListApplications` | `staff` | By state, product and deadline | `permission` |
| `lending.OpenOffer` | `customer`, `merchant`, `business` | Fact sheet and contract | `session` |
| `lending.AcceptOffer` | `customer`, `merchant`, `business` | Accept the contract | `approve` |
| `lending.RequestReview` | `customer`, `merchant`, `business` | A person looks at a refusal | `session` |
| `lending.InviteGuarantor` | `customer` | Invitation code | `session` |
| `lending.GetGuarantee` | `customer` | What a guarantor is asked to stand for: with the code, for a guarantee of the own party, or for the own application before a code is made | `session` |
| `lending.AnswerGuarantee` | `customer` | Accept or decline as guarantor, or withdraw; an acceptance names the hash of the shown version | `approve` |
| `lending.ListLoans`, `GetLoan` | `customer`, `merchant`, `business`, `staff` | Loans and schedule | `session`, `permission` |
| `lending.PrepareRepayment` | `customer`, `merchant`, `business`, `agent` | Quote of a repayment | `session` |
| `lending.SetAutoRepayment` | `customer`, `merchant`, `business` | Give, change or end the permission | `approve` |
| `lending.CancelLoan` | `customer`, `merchant`, `business` | Notice of cancellation and quote | `session` |
| `lending.RequestHardship` | `customer`, `merchant`, `business` | Ask for help | `session` |
| `lending.AcceptHardshipOption` | `customer`, `merchant`, `business` | Accept a new schedule | `approve` |
| `lending.DisputeRecord` | `customer` | Dispute a bureau record | `session` |
| `lending.DecideApplication` | `staff` | Approve, refuse or ask for documents | `permission+reason`, `four-eyes+reason` above the product limit |
| `lending.DecideHardship` | `staff` | Propose and approve an option | `four-eyes+reason` |
| `lending.StopPenalty`, `RecordContact` | `staff` | Arrears work | `permission+reason` |
| `lending.WriteOff`, `ConfirmFraud` | `staff` | Write-off and fraud | `four-eyes+reason` |
| `lending.DecideDispute` | `staff` | Bureau record dispute | `permission+reason` |
| `lending.GetAllowance` | `staff` | Allowance by class and currency with the change since the last run | `permission` |
| `lending.ReleaseAllowance` | `staff` | Book a large change of the allowance | `four-eyes+reason` |
| `lending.RunDayEnd` | `system` | Day-end of one business date | `none` |

## 7. Events

| Event | When | Content |
|---|---|---|
| `lending.applicationReceived` | Submitted | Application ID, party ID, product code |
| `lending.offerMade` | Offer ready | Application ID, party ID, amount, valid until |
| `lending.refused` | Refused | Application ID, party ID, reason codes |
| `lending.disbursed` | Loan `active` | Loan ID, party ID, amount, movement ID |
| `lending.disbursementFailed` | Payout failed | Loan ID, party ID, reason code |
| `lending.instalmentDue` | Reminder step before or on the pay date | Loan ID, party ID, amount, date |
| `lending.overdue` | Loan became `overdue` or changed class | Loan ID, party ID, class, amount |
| `lending.repaid` | Loan `repaid` | Loan ID, party ID |
| `lending.cancelled` | Loan `cancelled` | Loan ID, party ID, reason code |
| `lending.restructured` | New schedule | Loan ID, party ID, schedule version |
| `lending.writtenOff` | Written off | Loan ID, party ID, amount |
| `lending.hardshipRequested` | Request made | Loan ID, party ID |
| `lending.hardshipDecided` | Option proposed or refused | Loan ID, party ID, result code |
| `lending.guarantorNotice` | A notice for the guarantor is due | Loan ID, guarantor party ID, notice code |

## 8. Errors

| Code | Reason | When | Customer sees |
|---|---|---|---|
| `WLT-1950` | `PRODUCT_NOT_AVAILABLE` | Unknown, withdrawn or closed product | This loan is not offered |
| `WLT-1951` | `NOT_ELIGIBLE` | State, age, level or segment | The condition and the next step |
| `WLT-1952` | `AMOUNT_OR_TERM_OUT_OF_RANGE` | Outside the product | The allowed range |
| `WLT-1953` | `EXPOSURE_LIMIT` | Limit across loans reached | The amount still possible |
| `WLT-1954` | `APPLICATION_OPEN` | Open application of the product | The open application |
| `WLT-1955` | `BUREAU_CONSENT_REQUIRED` | No consent for the bureau | The consent is needed to continue |
| `WLT-1956` | `OFFER_EXPIRED` | Validity passed | The offer has expired. A new application is possible |
| `WLT-1957` | `OFFER_NOT_OPENED` | Fact sheet not opened | Please read the summary first |
| `WLT-1958` | `CONTRACT_MISMATCH` | Hash differs | The offer has changed. Please read it again |
| `WLT-1960` | `CANCELLATION_PERIOD_OVER` | Notice too late | The period has ended; early repayment is possible |
| `WLT-1961` | `LOAN_CLOSED` | Loan `repaid` or `cancelled` | This loan is already closed |
| `WLT-1962` | `ABOVE_SETTLEMENT` | More than what settles the loan | The amount that settles the loan |
| `WLT-1963` | `PARTIAL_NOT_ALLOWED` | Product forbids a part payment | The amount to pay |
| `WLT-1965` | `GUARANTOR_NOT_ELIGIBLE` | Own code, minor, not identified or not active; the same for every code that does not serve this person | This person cannot be a guarantor |
| `WLT-1966` | `OWN_OR_RELATED_CASE` | Staff decide own or related case | — (staff) |
| `WLT-1967` | `STAFF_LIMIT` | Above the role limit | — (staff) |
| `WLT-1968` | `HARDSHIP_OPEN` | A request is open | The open request and its date |
| `WLT-1969` | `PRODUCT_INVALID` | Checks of a product failed | — (configuration) |
| `WLT-1970` | `RECORD_NOT_DISPUTABLE` | No sent record or dispute already open | This record cannot be disputed now |
| `WLT-1971` | `CHANNEL_NOT_ALLOWED` | Store rule or channel of the product | Available by other channels, with their names |
| `WLT-1972` | `PROVIDER_UNAVAILABLE` | `loan_provider` down | The loan service is not available. Nothing changed |
| `WLT-1973` | `CAPABILITY_MISSING` | Provider cannot do this | This is handled by the lender, with contact |
| `WLT-1974` | `CONDITIONS_CHANGED` | Approval no longer holds | The offer is checked again |

## 9. Settings

| Key | Default | Bounds | Set by | Change |
|---|---|---|---|---|
| `lending.mode` | `native` | `native`, `connected` | Installation | Restart |
| `lending.products`, `lending.decisionRules` | delivered examples | within the country pack | Country, Institution, Product | Dated |
| `lending.appStoreRules` | iPhone app: yearly cost above 36% or whole repayment within 60 days | list of store, cost, days | Installation, Institution | Four-eyes |
| `lending.maxInstalmentShare` | 40% | 5–60% | Country, Institution, Product | Dated |
| `lending.exposureLimit` | per currency in the country pack | at most the pack | Country, Institution | Dated |
| `lending.offerValidity` | 7 d | 1–30 d | Institution, Product | Dated |
| `lending.applicationLifetime` | 30 d | 1–90 d | Institution, Product | Live |
| `lending.reasonCount` | 3 | 1–5 | Institution | Four-eyes |
| `lending.reviewRequestTime` | 30 d | 7–180 d | Country | Dated |
| `lending.firstDueMin`, `lending.firstDueMax` | 15 d, 45 d | 1–90 d | Product | Dated |
| `lending.cancellationDays` | 14 d | country minimum–30 d | Country, Product | Dated |
| `lending.cancellationReturnTime` | 30 d | 7–60 d | Country | Dated |
| `lending.debitHours` | 08:00, 12:00, 18:00 | 1–6 times | Institution | Live |
| `lending.protectedAmount` | 0 | zero or more, per currency | Country, Institution, Customer | Four-eyes |
| `lending.allocationOrder` | costs, penalty, interest, principal | any order the pack allows | Country, Institution | Dated |
| `lending.penaltyCap` | 10% of the overdue amount | at most the pack | Country, Institution, Product | Dated |
| `lending.reminderPlan` | −3, 0, 1, 3, 7, 15, 30, 60, 90 d | up to 15 steps | Institution, Product | Four-eyes |
| `lending.reminderWindow` | 08:00–20:00 | inside 08:00–20:00 | Country, Institution | Four-eyes |
| `lending.provisionRates` | current 1%, then 5, 25, 50, 100% | 0–100%, rising | Country, Institution | Dated |
| `lending.provisionReview` | 10% of the allowance of the day before | 1–100% | Institution | Four-eyes |
| `lending.hardshipAnswerTime` | 5 bd | 1–20 bd | Country, Institution | Four-eyes |
| `lending.staffLimits` | none | amount per role | Institution | Four-eyes |
| `lending.guarantorWait` | 24 h | 0–7 d | Country, Institution | Four-eyes |
| `lending.guaranteeShare` | 100% of what the loan costs in total | 1–100% | Country, Institution | Four-eyes |
| `lending.guarantorDocuments` | contract, guarantee | at least the guarantee | Country, Institution | Four-eyes |
| `lending.bureauCorrectionTime` | 20 d | country maximum | Country | Dated |
| `lending.providerCacheAge` | 15 min | 1 min–24 h | Institution | Live |
| `lending.ussdMaxAmount` | 0 (off) | up to the product maximum | Institution | Four-eyes |

A customer value of `lending.protectedAmount` can only be higher than the institution's.

## 10. Permissions

| Permission | Allows | Operations |
|---|---|---|
| `wallet.lending.view` | Read applications, loans, schedules | `lending.ListApplications`, `GetApplication`, `ListLoans`, `GetLoan` |
| `wallet.lending.decide` | Decide applications and disputes | `lending.DecideApplication`, `DecideDispute` |
| `wallet.lending.arrears` | Record contacts, stop penalties | `lending.RecordContact`, `StopPenalty` |
| `wallet.lending.hardship` | Propose and approve options | `lending.DecideHardship` |
| `wallet.lending.writeoff` | Prepare and approve write-off and fraud; release a large change of the allowance | `lending.WriteOff`, `ConfirmFraud`, `GetAllowance`, `ReleaseAllowance` |

## 11. App pages

| Plugin / page | Purpose | Guard | Special states |
|---|---|---|---|
| `loans` / `home` | My loans, next payment, products | signed in | Arrears banner with help action |
| `loans` / `product` | Terms and a calculator | signed in | Not offered on this channel |
| `loans` / `apply` | Application steps | signed in | Resumed; waiting for documents |
| `loans` / `offer` | Fact sheet and contract | signed in, `approve` | Expired; changed |
| `loans` / `status` | Progress and refusal reasons | signed in | Refused with review action |
| `loans` / `loan` | Schedule, repay, cancel, permission | signed in | Cancellation open; overdue; data old |
| `loans` / `help` | Ask for help and answer an option | signed in | Request open |
| `loans` / `guarantee` | Accept or decline as guarantor | signed in, `approve` | Invitation lapsed |

**`apply`.** `WizardForm`: first a card listing the data used and why, with `ConsentCheckbox` for the bureau and the account history; amount with `AmountInput` and term, the instalment and total cost updated below; questions; `FileUploader` for documents; summary. Steps are saved. Offline shows the saved steps and disables sending.

**`offer`.** `MoneyText` for amount, payout, instalments and total cost; yearly cost in percent; schedule list; cancellation and late-payment card; `TermsViewer` for the contract; a button to approve that works only after the fact sheet was opened. The approval page is a host page.

**`loan`.** Product with the six characters of the loan ([proofs](../contracts/proofs.md) §1.3), outstanding amount, next payment and date, `StatusTimeline` of payments, list of instalments, buttons Pay (amount due, settle today, other), Cancel loan within the period, Automatic repayment (switch with source), Get help.

**USSD:** eligibility and offer for small loans, balance and next date, repay.

## 12. Portal pages

Application review, loan details, arrears, hardship, write-off and fraud, bureau disputes, loan products and their trial: [operations portal](../ui/operations-portal.md).

## 13. Acceptance examples

| ID | Given | When | Then |
|---|---|---|---|
| `LND-050/a` | 12,000.00, 6 months, 24%, fee 240.00, payout 2027-01-15 | The offer is made | Instalments 2,142.31 five times and 2,132.60; total 12,844.15; paid out 11,760.00 |
| `LND-031/a` | The offer of `LND-050/a` | The yearly cost is shown | 36.21% |
| `LND-004/a` | A product with the cost of `LND-031/a` | It is requested from the iPhone app | It is not listed; `WLT-1971`; it is offered by USSD |
| `LND-004/b` | A product of 30 days | Listed in the iPhone app | Not listed; listed on Android |
| `LND-006/a` | A limit of 50,000.00 with 45,000.00 outstanding | 10,000.00 is asked | The offer is 5,000.00 |
| `LND-007/a` | 5,000.00 left | Two acceptances of 4,000.00 arrive together | One loan is created; the other gets `WLT-1953` |
| `LND-013/a` | No bureau consent | The application is submitted | No report is asked; `WLT-1955`; state `submitted` |
| `LND-022/a` | Income 8,000.00, other instalments 1,000.00, share 40% | 12,000.00 over 6 months is asked | Room 2,200.00; 2,142.31 fits; the amount is approved |
| `LND-025/a` | `scoring` does not answer | The application is checked | State `review`; no offer, no refusal |
| `LND-032/a` | An offer made 2027-01-08 09:00 | Accepted on 2027-01-15 10:00 | `WLT-1956`, state `expired` |
| `LND-035/a` | An offer | Two identical acceptances reach two replicas | One `lon_` and one payout |
| `LND-041/a` | The payout wallet was blocked | The payout is `refused` | Loan `cancelled`, no interest, message sent |
| `LND-042/a` | The payout outcome is unknown | Three days pass | State stays `disbursing`; no interest; no second payout |
| `LND-062/a` | Wallet 2,300.00, protected 500.00, due 2,142.31, partial allowed | The 08:00 debit runs | 1,800.00 is taken; 342.31 remains |
| `LND-063/a` | The loan of `LND-050/a` after instalment 2, outstanding 8,145.97 | Settlement is asked on 2027-04-01 (17 days) | 8,237.03, of which interest 91.06 |
| `LND-065/a` | Instalment 3 unpaid, penalty 15.00, interest 179.03 (with 12.99 for 10 late days) | 500.00 is paid on 2027-04-25 | Penalty 15.00, interest 179.03, principal 305.97 |
| `LND-066/a` | A payment authorised on the pay date at 23:59, booked next day | Day-end marked the loan `overdue` | The mark, penalty and bureau flag are removed; state `active` |
| `LND-071/a` | The loan of `LND-050/a`, notice on 2027-01-25 (10 days) | The quote is made | 11,838.90: 11,760.00 and interest 78.90; no fee kept |
| `LND-071/b` | The period is 14 days | Notice comes on day 15 | `WLT-1960` |
| `LND-082/a` | Penalty 0.1% per day, grace 3 days, amount 2,142.31 | Paid 10 days late | Penalty 15.00 for 7 days |
| `LND-081/a` | A loan 10 days late with 8,145.97 principal and 166.04 interest, rate 5% | Day-end runs twice | Allowance 415.60; one `loan_provision` movement with the change |
| `LND-083/a` | A due reminder at 21:00 | The plan step falls due | It is held until 08:00 the next day |
| `LND-092/a` | 8,145.97 outstanding, option longer term of 8 months from 2027-03-15 | Two staff and the customer approve | New schedule: seven instalments of 1,112.00 and a last of 1,117.30, linked to the old one |
| `LND-100/a` | A payment of 700.00 lacks 500.00; cover fee 25.00, 30 days | The review sheet is shown | A separate choice with total 525.00 and yearly cost 81.05%; nothing borrowed without approval |
| `LND-102/a` | An advance owing 10,800.00 with share 15% | A batch of 4,000.00 is paid twice as event | 600.00 is taken once |
| `LND-104/a` | A guarantor code | The applicant enters it on the own phone | `WLT-1965` |
| `LND-110/a` | A role limit of 20,000.00 | Its holder approves 30,000.00 | `WLT-1967`; the item stays in `loan_review` |
| `LND-120/a` | A day-end run stops after half the loans | It runs again | Every loan has one accrual of that date |
| `LND-140/a` | A USSD offer of 500.00 | The session ends before the PIN | No loan; the offer is still valid |

## 14. Decisions taken here

| Decision | Reason | How to change it |
|---|---|---|
| Two modes with one set of pages | Banks have loan systems; small banks do not | `lending.mode` |
| Instalment uses the yearly rate divided by periods, interest uses actual days, the last instalment corrects | Equal amounts are clear; interest stays exact | Product `day_count` |
| Interest runs between nominal due dates; a moved pay date adds nothing | A holiday must not cost the borrower | — |
| Consent to assessment of history is required for automatic use of movements | Spending data is sensitive; refusal leads to review, not to loss of the service | Consent module lists the purpose |
| Offer is valid 7 days; the yearly cost includes compulsory costs only | Comparable figures and time to decide | `lending.offerValidity` |
| The allowance is booked by the day-end run; only a large change waits for staff | It is a calculation with fixed inputs; a jump is a sign of wrong inputs | `lending.provisionReview` |
| Cancellation gives back a fee taken at payout | The borrower pays only principal and interest used | — |
| In connected mode money passes through `2420` to the provider | The provider keeps the loan; the bank keeps only the payment | Movement definitions of the institution |
| A guarantor is invited by a code | No look-up of another person by phone number | — |
| Penalties are computed per day on the overdue instalment and capped | Simple to explain and bounded | Product `penalty`, `lending.penaltyCap` |
| The principal of an instalment before the last is never below zero nor above what is owed | Tiny amounts and long first periods would make `A − interest` negative or more than the debt | — |
| Equal shares of a fee, mark-up or flat interest are rounded half to even, and down where the last share would be below zero | The last instalment takes a difference that is never negative | — |
| With `30/360` the last day of a month and the 31st count as the 30th; a regular month is 30 days | Every month counts as 30 days, also February | Product `day_count` |
| A yearly cost beyond the largest rate that can be written, or without a payout, refuses the loan | A figure that cannot be shown is not replaced by another one | — |
| `nominal` is the periodic rate of the effective rate times the periods of a year; for a single payment the cost divided by the amount, times 365 over the days | One method for schedules with a first period of odd length | `loans.yearlyCostMethod` |
| A schedule has at most 1,000 instalments | What one list of an answer holds | — |
| A store of a device that is not known has the conditions of every store; only the channel `app` has a store | An app that cannot be told from a restricted one is treated as restricted | `lending.appStoreRules` |
| A month counts as 28 days for the days within which a whole loan can fall due; the highest yearly cost is taken over the smallest and largest amount, term and first due date | The rule speaks of what can happen | — |
| A product needs levels and segments; an empty list admits nobody. A person needs a known age | What is not known is refused | Product |
| A company or shop borrows under its own limits and level; the person who asks has to be active and of age | The borrower owes, the person decides | — |
| The rights asked of `party.CheckRight` are `company.loans.view`, `company.loans.create` and `shop.owner` | The names of the tables of `business` and `merchants` | — |
| An application goes to `review` with `risk_review`, `bureau_unanswered`, `history_unanswered` or `no_history_consent`; a bureau report is asked only where risk did not refuse | No answer is never a yes, and nothing is bought for a refusal | — |
| Without bureau consent the application stays `submitted` and does not expire; a later submission goes on, or the customer withdraws it | The state the text names; it is the open application of its product | — |
| A step is saved only in `started`, documents also in `waiting_documents`; the database holds this and the states of §3.1 | Nothing changes after the submission | — |
| Each product is a document `loan_products` of its own name with all its versions; one more document of the kind holds `decision`, the rules. One fault refuses the release. Without the rules nothing is lent | The rules and the products change apart | `LND-002`, `LND-021` |
| The newest version of a product that breaks a cap of the country is closed for new loans, and the alert `lending.productNotAllowed` is raised; running loans keep it. An older version does not take its place | A pack may change after a product was approved | `LND-002` |
| The pack has no key for the highest penalty, its cap and the highest fees. Until it has, all three are zero, and a product with one of them is closed | What the country does not say is not allowed | `LND-002`, Q-18 |
| A rule names one of nine fields; any other word is refused, so no protected characteristic or derived field can be named | `LND-021` | `decision::Field` |
| A missing answer of assessment, bureau or scoring refers, also where the rules would refuse; a value that is not known never refuses by itself | No answer is never a yes or a no | - |
| A single payment counts whole against a month, weekly and biweekly instalments by 52/12 and 26/12 | The stricter load | - |
| Above the product field `single_decision_max` two signatures; a role without a limit decides nothing; both signers are checked | `LND-110` | Product, `lending.staffLimits` |
| A refusal is reviewed once, as a new application | No endless circle | - |
| Exposure is reserved at acceptance, so a limit answers `WLT-1953`; other changed conditions void the offer (`WLT-1974`), and a void offer that is not approved again expires | `LND-007/a`; the states of 3.1 have no way back from `offered` | - |
| Without a new answer an unfinished debit or payout is only asked about; it is sent again under the same key only where `movement` says it never had it | One movement for a key | - |
| The excess is returned as a movement named `loan_excess_return` | `movement` names no type for it yet | Movement definitions |
| A part payment pays late interest only; more than what is due pays the interest to the day before principal | `LND-065/a`, `LND-070` | - |
| A payment dated before the last counted day takes back interest of the running period only, as far as still owed | Posted periods stay | - |
| The day-end of a date treats amounts with that pay date as unpaid and counts days late as of the next morning | `LND-066/a` | - |
| The penalty grows on what was past grace for all charged days, its cap is a share of what is overdue at the end, and the cap counts all penalties of the loan | The stricter reading of `LND-082`; no penalty on a penalty | - |
| `interest_on_penalty` is not applied | A penalty on a penalty is refused | - |
| Accrued interest, fees and penalties are booked by `interest` movements with the account `income` or `charity`, `_back` for a reversal | `movement` books; the database notes each charge once | Movement definitions |
| The first allowance, and any change above the review share of the last booked one, waits | What has no comparison is large | `lending.provisionReview` |
| A contact has the kind `call`, `visit` or `message` with the borrower; no other kind is recorded | `LND-085` | - |
| In `connected` mode the day-end charges nothing; cancellation, help and guarantees are refused (`WLT-1973`) while `ChangeLoan` is not built | What the lender has to do is not replaced here | - |
| `CreateLoan` is sent at most once for a loan: that it is about to go out is stored first, and from then on only `GetLoan` is asked | `LND-152`; a stop between the two costs an offer, never a second loan | - |
| The proof that the lender never had the creation (`not_sent` after `not_found_after`) and a refusal end the loan as `cancelled`; "not known yet" does neither | Only a clear answer ends the waiting (connectors §4) | - |
| Money goes out only for a loan whose principal is the signed one and whose cost is not above the signed total; anything else stays `disbursing` and alerts staff | The contract was signed here | - |
| With `pays_out: provider` the payout waits for the payment with the reference of the lender | connector types §17 | - |
| A payout that fails after the creation ends the loan here and alerts staff to end it at the lender | `ChangeLoan` is not built | - |
| The answers of `GetLoan` and `ListLoans` carry the time of the lender and `outdated` where it did not answer; a list asks it no more after the first silence | `LND-151` | - |
| A repayment at a lender is quoted only from an answer of now; settlement and any amount other than what is due need their capability | `LND-001`, `LND-069` | - |
| The day-end takes 50 loans in one transaction and eight of these at once; a page with a loan that cannot be handled is done loan by loan | `LND-121`; one damaged loan holds back no other | - |
| A write-off takes the whole claim to the smallest unit; both signers have to be unrelated and within their limit; the database does what follows from the signed row | `LND-093`, `LND-110` | - |
| An agent and another person get only the amount due and the first letter of each word of the name; they cannot ask a quote above what is due | `LND-067` | - |
| A repayment booked on a written off loan takes that part of the write-off back; a `loan_recovery` posts nothing more | `LND-093` | - |
| The number to call is answered only in the window, to unrelated staff, and is not kept with the answer | `LND-085`, `LND-110` | - |
| No early fee is charged | `LND-070`: zero is within every cap | - |
| A cancellation that fits no notice is not booked here and raises `lending.cancellationMismatch`; a repayment after a notice lessens the notice; automatic debits wait while it is open | `LND-071`, `LND-073` | - |
| An option of hardship has at most as many instalments as the longest term of the product and a first due date within 90 days; it adds no charge; a loan with an agreed option gets no further penalty | `LND-092`; no penalty after hardship | - |
| The proposer of an option does not approve it; a payment after the proposal voids it | `LND-092` | - |
| The borrower previews the guarantor's view with `lending.GetGuarantee` for the own application; `InviteGuarantor` needs that preview, else `WLT-1957` | W-0025: the borrower sees it before the code is made | - |
| Tries of a code: 5 refused ones a day for each person, 10 for each phone, then every code is refused | `LND-104` asks for a limit | Settings |
| An acceptance before the waiting time or before the required documents were opened gets `WLT-1957`, another version `WLT-1958`, a withdrawal after the payout is submitted `WLT-0006` | No own code in §8 | Own codes |
| After the payout a new schedule releases the guarantor only where it ends later or costs more; one that only shortens or lowers keeps the guarantee, never above the shown liability | W-0025 ends an acceptance when the terms change; a part payment of the borrower must not free the guarantor | A maintainer's choice to release on every new schedule |
| `consent` for bureau records is the purpose `bureau_request`; a setting says where the law permits without it; a loan repaid is reported once more, a cancelled one not | `LND-130` | Own purpose |
| A dispute that staff confirm returns the record to `sent`; no `confirmed` state is kept | §3.3 returns it | Kept history |
| On USSD an offer above `lending.ussdMaxAmount` is neither shown nor accepted (`WLT-1971`) | `LND-140`, 0 is off | - |
| Identified means identification level 1 or higher | `LND-104` says identified | - |
| Fraud sends back each payment to its source as `loan_fraud_return` | `movement` names no type for it | Movement definitions |
| `lending.ReleaseAllowance` answers `booked` when the change is released; the upkeep books it | One movement under its key | - |
| The loan pages show schedules as lists, have no calculator, and an application starts only on the person's tap | The phone computes nothing; a page that opens must create nothing | Add an operation that quotes a loan, then the calculator |
