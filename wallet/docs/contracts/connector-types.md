# Connector Types

Operations, callbacks and behaviour of the 26 types of `connector.v1`. Whoever builds a connector reads the [connector contract](connectors.md) first, which defines notation, envelope, answer classes, statements, registration, files, callbacks, gate and simulator, and then the section of the type.

Each section begins with a table: what a connector **must offer** to be registered, the **main operations** whose failure closes the connector, the default **time-outs**, the **features** of the manifest, and the **selector** for special values of the simulator (contract §9.3). A shorter deadline of the caller applies first.

In the column Repeat, the mark **value** stands for an operation that lets money leave: it needs instruction and permit (contract §3.1). Every other operation is sent without a permit, for a registered purpose, and never decides to which account money goes.

## 1. `core_banking`

The core banking system of the institution: bank customers, accounts, balances and bookings. It stays the record of every bank account. Used by `accounts` (balances, history, statements), `onboarding` (finding customers, opening accounts), `movement` (holds, transfers), `settlement` (statements of the institution's own accounts) and `wallets` (balance of the safeguarded account).

| | |
|---|---|
| Must offer | `GetStatement` for the institution's own accounts, as a call or as the file `account_statement` |
| Main operations | `GetBalance`, `CreateTransfer` |
| Time-outs | Reading 5 s; `CreateTransfer` 20 s; other changes 10 s; `GetStatement` 60 s |
| Features | `holds`: `native`/`transit`/`none`; `reference_in_entries`: `yes`/`no`; `search_by`: values of `by`; `ways`: values of `way` |
| Selector | The number in `credit_account` for `CreateTransfer`; otherwise the account number, `customer_ref` or `value` |

| Operation | Request | Answer | Repeat | Enquiry |
|---|---|---|---|---|
| `FindCustomer` | `by`: `customer_number`/`account_number`/`phone`/`identity_number`; `value` text(64); `birth_date` date? | `candidates` list, at most 5, of `customer_ref` text(64), `state`: `active`/`restricted`/`closed`, `birth_date_matches` boolean? | `free` | — |
| `GetCustomer` | `customer_ref` text(64) | `details` PartyDetails; `phones` phone[]; `documents` IdentityDocument[]; `state`; `customer_since` date; `segment` text(20)? | `free` | — |
| `ListAccounts` | `customer_ref` text(64), or `opened_by_key` UUID | `accounts` list of `account` Account, `product` text(35), `product_name` text(70), `role`: `holder`/`joint_holder`/`signatory`, `state`: `active`/`dormant`/`debit_blocked`/`credit_blocked`/`blocked`/`closed`, `opened_on` date, `opened_by_key` UUID? | `free` | — |
| `GetBalance` | `account` Account; `include_holds` boolean | `booked`, `available` Money; `credit_line` Money?; `as_of` instant; `holds` list of `hold_ref` text(64), `request_key` UUID, `amount` Money, `reason` text(35)?, `expires_at` instant | `free` | — |
| `ListEntries` | `account` Account; `from`, `to` date; `page` PageRequest | `entries` Entry[], newest first; `page` PageAnswer | `free` | — |
| `PlaceHold` | `account` Account; `amount` Money; `expires_at` instant; `movement_id` `mov_` ID; `text` text(35); `hold_ref` text(64)? (prolongs this hold) | `hold_ref` text(64); `available_after` Money?; statement `hold` | `first answer` | `GetBalance` with `include_holds` |
| `ReleaseHold` | `account` Account; `hold_ref` text(64) | — | `first answer` | `GetBalance` with `include_holds` |
| `CreateTransfer` | `debit_account`, `credit_account` Account; `credit_name` Name?; `amount` Money; `purpose` code; `text` text(140)?; `structured_reference` text(35)?; `value_date` date; `way`: `book`/`instant`/`batch`/`high_value`; `hold_ref` text(64)? | `booked_at` instant?; `value_date` date; `entry_refs` text(64)[]; `core_charge` Money? | `first answer`, **value** | `GetTransfer` |
| `GetTransfer` | `enquiry` Enquiry | As `CreateTransfer`, with `state`: `received`/`booked`/`refused`/`returned` | `free` | — |
| `GetStatement` | `account` Account; `statement_number` integer, or `from`, `to` date | Stream: header and lines of `account_statement` ([contract](connectors.md) §8.2) | `free` | — |
| `OpenAccount` | `customer_ref` text(64)?, or `details` PartyDetails with `phones`, `documents`; `product` text(35); `currency` currency; `branch_code` text(20)?; `level` code | `account` Account; `customer_ref` text(64); `state` | `first answer` | `ListAccounts` with `opened_by_key` |

**A payment made by the core.** A transfer from or to a bank account is asked for with one `CreateTransfer`:

| Movement type | `debit_account` | `credit_account` |
|---|---|---|
| `account_transfer` | Bank account of the customer | Account of the payee, at this or another bank |
| `bank_transfer_in`, `float_topup` | Bank account of the customer or agent | Safeguarded account |
| `bank_transfer_out`, `float_withdrawal`, `settlement_payout` | Safeguarded account | Bank account of the customer, agent or merchant |
| `network_settlement` | Safeguarded account or settlement account of the network | The other of the two |
| `income_withdrawal`, `network_cost` | Safeguarded account | Own account of the institution, or account of the network |

- The gate compares `credit_account` with the permit. `debit_account` is the account of the payer in the instruction, or one of the accounts of the institution that are registered as `fixed`. Where the core debits a customer, the only credit account is the safeguarded account.

- The request key is the reference of the transfer in the core, and the movement reference stands in the booking text. Both come back in `Entry`, so that history, enquiry and statement show the same movement.
- `amount`, `purpose` and `value_date` are always given. `purpose` is a code of the ISO 20022 list of purposes, which the connector translates into the code of the core. `value_date` is the current business date. Transfers for a later day are kept by `transfers`, not by the core; if the core books on the next day after its cut-off, its answer carries that `value_date`.
- The core checks the state of the account, the available balance with the credit line, and its own limits. It books debit, credit and `core_charge` together or nothing.
- Both accounts have the currency of `amount`. Otherwise the answer is `REQUEST_INVALID`; an exchange is a movement of its own.
- `done` means booked. A core that only queues the transfer, or lets its own staff release it, answers `accepted`.

**A core without holds.** A hold is needed when money of a bank account is sent on by another system, for example from a bank account through a payment network. The feature `holds` says what the core can do:

| `holds` | What the connector does | What the institution can offer |
|---|---|---|
| `native` | `PlaceHold` reserves. `CreateTransfer` with `hold_ref` books and ends the hold in one step | Every movement from a bank account |
| `transit` | `PlaceHold` books the amount to a transit account of the institution, the only one registered as `fixed` for this message. `ReleaseHold` takes this booking back by its reference and names no account; a core that cannot do that cannot use `transit`. `CreateTransfer` with `hold_ref` books from the transit account to the receiver | Every movement. The customer sees a booking instead of a reservation, and the review page says so. `settlement` compares the transit account with the open holds every business day |
| `none` | `PlaceHold` and `ReleaseHold` are not offered | Only movements that the core completes with one `CreateTransfer`. Payments from a bank account through another system are not offered |

**A core without enquiry.** `CreateTransfer` is then declared `statement_only`, and an unknown transfer stays pending until a statement decides:

- An entry with the request key or the movement reference proves `done`.
- A statement without such an entry proves that nothing was booked, if it is complete and covers the time from the first attempt until `not_found_after` after the last one.
- This needs `reference_in_entries: yes` and a statement for every business day. A core that offers neither an enquiry nor references in its entries cannot be used for `CreateTransfer`, because a lost answer could never be cleared. The conformance suite fails it.

**End of day.** While the core runs its end-of-day work, `hours` lists the time as `read_only` or as closed. Balances carry the `as_of` of the copy they come from. The connector never presents an old balance as current.

**Little data.** `FindCustomer` returns no name, phone or number. The wallet system reads `GetCustomer` only for the candidate that the person has proven to be.

**Special values:** `9921` debit blocked · `9922` not enough money · `9923` account closed · `9924` balance is 26 h old · `9925` customer with three accounts, one of them joint · `9926` no candidate · `9927` two candidates · `9928` transfer booked and returned after 10 s.

## 2. `wallet_provider`

The institution's own wallet system in connected mode ([ADR W-0005](../adr/w-0005-native-or-connected.md)). It stays the record of wallet balances. Used only by `wallets`, which offers it to all other modules through the interface `WalletProvider`.

| | |
|---|---|
| Must offer | Every operation. `GetPosting` cannot be replaced by `statement_only`, because each lost answer would block a customer's money until the next statement |
| Main operations | `GetBalance`, `Post`, `PlaceHold` |
| Time-outs | Reading 2 s; changes 5 s |
| Features | `hold_max_lifetime`: duration; `largest_posting`: number of lines |
| Selector | The amount; `phone` of the owner in `OpenWallet` |

`PostingLine`: `wallet_ref` text(64); `side`: `credit`/`debit`; `amount` Money; `entry_code` text(35); `text` text(140)?.

| Operation | Request | Answer | Repeat | Enquiry |
|---|---|---|---|---|
| `OpenWallet` | `wallet_id` `wal_` ID; `owner_kind`: `customer`/`agent`/`merchant`/`company`/`group`/`institution`; `owner` PartyDetails?; `currency` currency; `level` code? | `wallet_ref` text(64); `state` | `first answer` | `GetPosting` |
| `CloseWallet` | `wallet_ref` text(64) | — | `first answer` | `GetPosting` |
| `GetBalance` | `wallet_ref` text(64); `include_holds` boolean | `booked`, `available` Money; `state`: `open`/`debit_blocked`/`credit_blocked`/`blocked`/`closed`; `as_of` instant; `holds` list of `hold_ref` text(64), `request_key` UUID, `amount`, `remaining` Money, `expires_at` instant | `free` | — |
| `ListEntries` | `wallet_ref` text(64); `from`, `to` date; `page` PageRequest | `entries` Entry[], newest first; `page` PageAnswer | `free` | — |
| `PlaceHold` | `wallet_ref` text(64); `amount` Money; `expires_at` instant; `movement_id` `mov_` ID; `hold_ref` text(64)? (prolongs this hold) | `hold_ref` text(64); `available_after` Money; statement `hold` | `first answer` | `GetPosting` |
| `CaptureHold` | `hold_ref` text(64); `lines` PostingLine[]; `release_rest` boolean | `posting_ref` text(64); `booked_at` instant; `balances` list of `wallet_ref`, `booked`, `available` | `first answer`, **value** | `GetPosting` |
| `ReleaseHold` | `hold_ref` text(64); `amount` Money? (empty: all) | `available_after` Money | `first answer` | `GetPosting` |
| `Post` | `lines` PostingLine[] (2 to 100); `value_date` date | As `CaptureHold` | `first answer`, **value** | `GetPosting` |
| `Reverse` | `posting_key` UUID; `lines` PostingLine[] (mirror of all or part); `reason` code | As `CaptureHold` | `first answer`, **value** | `GetPosting` |
| `GetPosting` | `enquiry` Enquiry | `kind`: `opening`/`closing`/`hold`/`capture`/`release`/`posting`/`reversal`; the answer of that request | `free` | — |

- **Money moves only with a permit.** A posting changes balances of customers in a system outside the cell, so it needs instruction and permit of the exit `wallet` ([guard](../modules/guard.md) §4.9). It has one paying and one receiving wallet, which the gate compares with the permit; every other line goes to a collecting wallet of the institution registered as `fixed`. A movement with several receivers is several postings.
- The lines of a posting balance per currency. The provider books all of them or none, and never lets `available` fall below zero.
- Fees, taxes and money that leaves the wallets are credited to wallets of the institution at the provider. The settings of the connector name them. Their split is kept in the own ledger.
- Restrictions set by the institution's staff are enforced by `wallets` before a call. Restrictions of the provider are reported in `state`.
- A change made through another channel of the provider is learned with `GetBalance` and `ListEntries`. There is no callback.

**Special values:** `9921` not enough money · `9922` wallet blocked for debits · `9923` hold has expired · `9924` a second channel changes the balance just before the posting.

## 3. `payment_network`

A network that moves money between institutions: instant, batch or high value. Used by `movement` (payments and their state), `transfers` (participants, aliases, name check, payment requests, recalls) and `settlement` (settlement reports).

| | |
|---|---|
| Must offer | `SendPayment`, and `GetPayment` or `statement_only`; the file `settlement_report` or an account statement of the settlement account |
| Main operations | `SendPayment` |
| Time-outs | `ResolveAlias`, `CheckPayee` 4 s; `SendPayment` 20 s; others 10 s |
| Features | `services`: `instant`/`batch`/`high_value`; `debits`: `none`/`incoming`/`outgoing`/`both`; `alias_kinds`; `name_check`: `compares`/`returns_name`/`none`; `recall`: `yes`/`no`; `payment_requests`: `yes`/`no`; `answers_name_checks`: `yes`/`no` |
| Selector | The number in `payee_account`; the number in `account` for `CheckPayee`; `alias` |

| Operation | Request | Answer | Repeat | Enquiry |
|---|---|---|---|---|
| `ListParticipants` | `service` code?; `page` PageRequest | `participants` list of `participant` text(35), `name` text(140), `short_name` text(35)?, `country`, `currencies` currency[], `services` code[], `state`: `open`/`suspended`; `version` text(35); `page` PageAnswer | `free` | — |
| `ResolveAlias` | `alias_kind`: `phone`/`email`/`national_id`/`user_name`/`merchant_number`; `alias` text(140) | `account` Account; `masked_name` text(70)?; `resolution_ref` text(64)?; `valid_until` instant? | `free` | — |
| `CheckPayee` | `account` Account; `name` Name?; `name_kind`: `person`/`organisation` | `result`: `match`/`close_match`/`no_match`/`not_possible`; `suggested_name` text(140)?; `registered_name` text(140)?; `check_ref` text(64)?; `valid_until` instant? | `free` | — |
| `SendPayment` | `service` code; `payer`, `payee` PartyDetails; `payer_account`, `payee_account` Account; `amount` Money; `purpose` code; `text` text(140)?; `structured_reference` text(35)?; `execution_date` date; `check_ref`, `resolution_ref` text(64)?; `request_ref` text(64)?; `returns_ref`, `recall_ref` text(64)?, `return_reason` code? | `settlement_date` date?; `network_fee` Money? | `first answer`, **value** | `GetPayment` |
| `GetPayment` | `enquiry` Enquiry | `state`: `received`/`settled`/`refused`/`returned`; `amount` Money; `settled_at` instant?; `settlement_date` date?; `recall_state`: `none`/`asked`/`accepted`/`refused` | `free` | — |
| `RequestReturn` | `payment_ref` text(64); `payment_key` UUID; `amount` Money; `reason`: `duplicate`/`wrong_payee`/`wrong_amount`/`fraud`/`other`; `text` text(140)? | `recall_ref` text(64); `answer_by` instant? | `first answer` | `GetPayment` |
| `RequestPayment` | `payee` PartyDetails; `payee_account` Account; `payer_alias` text(140) or `payer_account` Account; `amount` Money; `amount_changeable` boolean; `text` text(140)?; `structured_reference` text(35)?; `expires_at` instant | `request_ref` text(64) | `first answer` | `GetOutcome` |
| `CollectDebit` | `payee` PartyDetails; `payee_account` Account; `payee_id`, `mandate_ref` text(35); `mandate_signed_on` date; `first` boolean; `payer` PartyDetails; `payer_account` Account; `amount` Money; `day` date; `text` text(140)?; `structured_reference` text(35)? | `settlement_date` date? | `first answer`, **value** | `GetPayment` |
| `DeclineRequest` | `kind`: `recall`/`payment_request`/`debit`; `ref` text(64); `reason` code | — | `first answer` | `GetOutcome` |

| Callback | Fields | Goes to | Answer |
|---|---|---|---|
| `PaymentReceived` | `external_ref` text(64); `payer`, `payee` PartyDetails; `payer_account`, `payee_account` Account; `merchant_number`, `till_number` text(35)? (from the national QR code); `amount` Money; `purpose` code?; `text` text(140)?; `structured_reference` text(35)?; `settlement_date` date; `finality`: `final`/`on_accept`/`on_confirmation`; `status_only` boolean; `request_ref` text(64)?; `returns_ref` text(64)?, `return_reason` code? | `movement.ReceivePayment` | With `on_accept` and `on_confirmation`: `accepted`, `rejected` with `reason`, or `not_known`. When no decision is made in time: `rejected` |
| `PaymentStatusChanged` | `request_key` UUID?; `external_ref` text(64); `state`: `settled`/`refused`/`confirmed`/`withdrawn`; `external_code` text(35)?; `amount` Money; `settled_at` instant?; `recall_ref` text(64)?, `recall_state`? | `movement.ReportResult`; a recall to `transfers` | — |
| `RecallReceived` | `recall_ref`, `payment_ref` text(64); `amount` Money; `reason` code; `hold` boolean; `text` text(140)?; `answer_by` instant | `transfers` | Later: `SendPayment` with `returns_ref`, or `DeclineRequest` |
| `DebitReceived` | `external_ref` text(64); `payee` PartyDetails; `payee_id`, `mandate_ref` text(35); `payer_account` Account; `amount` Money; `day` date; `first` boolean; `announced_only` boolean; `text` text(140)?; `structured_reference` text(35)? | `payments` | With `announced_only` none; otherwise `accepted`, or `rejected` with `reason`. When no decision is made in time: `rejected` |
| `DebitReturned` | `payment_key` UUID; `reason` code; `external_code` text(35)?; `amount` Money; `returned_at` instant | `movement.ReportResult`, then `business` | — |
| `PaymentRequestReceived` | `request_ref` text(64); `payee` PartyDetails; `payee_account` Account; `payer_account` Account or `payer_alias` text(140); `amount` Money; `amount_changeable` boolean; `text` text(140)?; `structured_reference` text(35)?; `expires_at` instant | `transfers` | Later: `SendPayment` with `request_ref`, or `DeclineRequest` |
| `PayeeCheckRequested` | `account` Account; `name` Name?; `asking_participant` text(35) | `transfers` | `result` and `suggested_name` as in `CheckPayee`. When no decision is made in time: `not_possible` |

**Name check.** The answer comes with the signed statement `payee`.

- `match`: the account exists and belongs to this name. `close_match`: the name differs slightly; `suggested_name` holds the right one. `no_match`: the name is another one; no name is returned. `not_possible`: the other bank does not take part, did not answer, or the kind of account cannot be checked.
- An account that does not exist or is closed is `refused` with its code.
- A network that returns the holder's name instead of comparing has `name_check: returns_name`. The name stands in `registered_name`. If the request has no `name`, the result is `match`, and the customer confirms the name shown. If it has one, the connector compares: equal after removing case, marks, spaces, hyphens and the order of the parts is `match`; every part of the shorter name found in the longer one, or parts of four or more letters that differ by one letter, is `close_match`; anything else is `no_match`.

**Money that arrives.** `finality` says when it may be credited:

| `finality` | Credit |
|---|---|
| `final` | At once. No answer is expected, and the payment cannot be rejected, only returned |
| `on_accept` | With the answer `accepted`. The answer and the credit are stored in one step before the answer leaves |
| `on_confirmation` | When `PaymentStatusChanged` brings `confirmed`. With `withdrawn` nothing is credited |

- `PaymentReceived` and its answer come with the signed statement `inbound`. A repeated one with the same `external_ref` gets the first answer again. With `status_only` the network only asks what was answered: nothing new is created, and a payment never seen is answered with `not_known`.
- A return of an own payment always arrives as `PaymentReceived` with `returns_ref`, in whichever form the network sends it.

**Returns and recalls.** Money is sent back with `SendPayment` and `returns_ref`, the reference of the payment received. A recall or payment request is accepted by sending the money and declined with `DeclineRequest`. `RequestReturn` promises nothing: its `done` means only that the request was delivered. `RequestPayment` is the only request without money that names a receiving account; the participant code of this account is registered as `fixed`: the own institution.

**Amounts** in callback, enquiry and settlement report equal the amount sent. A difference is `ANSWER_DIFFERS`, and the payment is not completed.

**Special values:** `9921` `close_match` · `9922` `no_match` · `9923` `not_possible` · `9924` account closed · `9925` bank of the payee not reachable · `9926` alias not registered · `9927` settled and returned after 10 s · `9928` recall accepted after 5 s · `9929` recall refused after 5 s · `9930` recall never answered. Incoming payments, recalls, requests and name checks are sent with `SendCallback`.

## 4. `card_processor`

The certified processor that issues cards, keeps card data and carries card traffic. Used by `cards`, and by `settlement` for the clearing file.

| | |
|---|---|
| Must offer | `IssueCard`, `ActivateCard`, `SetCardState`, `SetControls`, `ReplaceCard`, `StartDetailsView`; for prepaid cards also `AuthorisationRequested`, `AuthorisationReversed` and `CardMovementCleared` or the file `card_clearing`; with `phone_wallets` also `ListTokens`, `RemoveToken` and `TokenChanged` |
| Main operations | `SetCardState`, and the callback `AuthorisationRequested` |
| Time-outs | 10 s; `AuthorisationRequested` is answered within `answer_within` of the manifest |
| Features | `kinds`: `debit`/`wallet`/`credit`; `forms`: `physical`/`virtual`/`single_use`; `phone_wallets`: codes, empty for none; `stand_in`: `yes`/`no`; `partial_approval`: `yes`/`no`; `online_approval`: `yes`/`no`; `disputes`: `yes`/`no` |
| Selector | `product_code` in `IssueCard`. The card keeps the scenario for all later operations |

| Operation | Request | Answer | Repeat | Enquiry |
|---|---|---|---|---|
| `IssueCard` | `kind`, `form` code; `product_code`, `design_code` text(35); `holder_key` text(64) (pseudonym); `name_on_card` text(21); `funding`: `wal_` ID or Account; `delivery`: `address` Address or `branch_code` text(20)?; `controls` as in `SetControls` | `card_ref` text(64); `last_four` 4 digits; `expiry_month` `YYYY-MM`; `scheme` code; `state` | `first answer` | `GetOutcome` |
| `ActivateCard` | `card_ref` text(64); `proof`: `last_four` 4 digits or `component_ref` text(64) | `state` | `first answer` | `GetOutcome` |
| `SetCardState` | `card_ref` text(64); `state`: `active`/`frozen`/`blocked`/`cancelled`; `reason`: `customer`/`lost`/`stolen`/`risk`/`staff`/`closing` | `state`; `effective_at` instant | `first answer` | `GetOutcome` |
| `SetControls` | `card_ref` text(64); `online`, `abroad`, `contactless`, `cash_machine`, `magnetic_stripe` boolean; `limit_payment`, `limit_day`, `limit_month` Money?; `blocked_categories` text(4)[]; `regions` country[]; `blocked_merchants` text(64)[]; `stand_in_payment_max`, `stand_in_day_max` Money (0 as delivered) | `effective_at` instant | `first answer` | `GetOutcome` |
| `ReplaceCard` | `card_ref` text(64); `reason`: `lost`/`stolen`/`damaged`/`renewal`; `delivery` as in `IssueCard`; `keep_old_until_active` boolean | As `IssueCard` for the new card; `tokens`: `moved`/`removed`/`none` | `first answer` | `GetOutcome` |
| `StartPinChange` | `card_ref` text(64); `lifetime` duration | `session` ComponentSession | `new session` | — |
| `StartDetailsView` | `card_ref` text(64); `lifetime` duration | `session` ComponentSession | `new session` | — |
| `StartWalletProvisioning` | `card_ref` text(64); `phone_wallet` code; `device_data` bytes | `provisioning_data` bytes, *secret*, readable only by the phone wallet; `token_ref` text(64)? | `new session` | — |
| `ListTokens` | `card_ref` text(64) | `tokens` list of `token_ref` text(64), `phone_wallet` code, `device_kind`: `phone`/`watch`/`tablet`/`car`/`shop`/`other`, `state`: `active`/`suspended`/`removed`, `position` integer, `created_at`, `changed_at` instant; `as_of` instant | `free` | — |
| `RemoveToken` | `card_ref`, `token_ref` text(64); `reason`: `customer`/`lost_device`/`risk`/`staff`/`closing` | `state`: `removed`; `effective_at` instant | `first answer` | `ListTokens` |
| `AnswerOnlineApproval` | `approval_ref` text(64); `decision`: `approved`/`declined`/`handed_over`; `method`: `device`/`pin`, with `handed_over` `device_of_processor`/`sms_code`; `answered_at` instant | — | `first answer`; `approved` is **value** | `GetOutcome` |
| `ListCardMovements` | `card_ref` text(64); `from`, `to` date; `page` PageRequest | `movements` list with the fields of `CardMovementCleared` and `state`: `authorised`/`cleared`/`reversed`; `credit` of `limit`, `used`, `minimum_payment` Money, `due_on` date (credit cards only); `page` PageAnswer | `free` | — |
| `GetCashOutcome` | `request_ref` text(64) | `state`: `given`/`not_given`/`open`; `amount` Money with `given` | `free` | — |
| `RaiseDispute` | `action`: `open`/`add_evidence`/`withdraw`; `dispute_ref` text(64)?; `clearing_ref` text(64); `amount` Money; `reason` code; `answers` list of question code, answer code; `text` text(1000)?; `evidence` Upload[] | `dispute_ref` text(64); `state`; `evidence_due` date? | `first answer` | `GetOutcome` |

| Callback | Fields | Goes to | Answer |
|---|---|---|---|
| `AuthorisationRequested` | `authorisation_ref`, `card_ref` text(64); `token_ref` text(64)?; `kind`: `payment`/`cash`/`refund`/`account_check`; `channel`: `chip`/`contactless`/`stripe`/`online`/`cash_machine`; `amount`, `billing_amount` Money; `rate` Rate?; `merchant` Merchant; `card_stored_at_merchant` boolean; `partial_allowed` boolean; `increases_ref` text(64)?; `stand_in` boolean, `stand_in_decision`: `approved`/`declined`?, `decided_at` instant? | `card.HandleAuthorisation` | `decision`: `approve`/`approve_part`/`decline`; `approved_amount` Money?; `reason` code?; `available` Money?. When no decision is made in time: `decline` |
| `AuthorisationReversed` | `reversal_ref`, `authorisation_ref` text(64); `amount` Money; `reason`: `merchant`/`timeout`/`expired`/`correction`; `reversed_at` instant | `card.HandleReversal` | — |
| `CardMovementCleared` | `clearing_ref` text(64); `authorisation_ref` text(64)?; `card_ref` text(64); `kind`: `payment`/`cash`/`refund`/`fee`/`chargeback`; `side`: `credit`/`debit`; `amount`, `billing_amount` Money; `fee` Money?; `merchant` Merchant; `last_of_authorisation` boolean; `cleared_at` instant; `settlement_date` date | `card.HandleClearing` | — |
| `OnlineApprovalRequested` | `approval_ref`, `card_ref` text(64); `amount` Money; `merchant` Merchant; `expires_at` instant | `card.HandleOnlineApprovalRequest` | Later: `AnswerOnlineApproval` |
| `CashRequested` | `request_ref` text(64); `number` 9 digits; `code` 6 digits, *secret*; `amount` Money; `machine_ref` text(64) | `card.HandleCashRequest` | `decision`: `approve`/`decline`; `approved_amount` Money?. When no decision is made in time: `decline` |
| `CashReported` | `request_ref` text(64); `given` Money?, absent when the machine gave nothing | `card.HandleCashReport` | — |
| `CardStateChanged` | `card_ref` text(64); `position` integer; `state`: `producing`/`sent`/`returned`/`active`/`frozen`/`blocked`/`cancelled`/`expired`; `reason` code?; `tracking_ref` text(64)?; `changed_at` instant | `card.HandleStateChange` | — |
| `TokenChanged` | `card_ref`, `token_ref` text(64); `position` integer; `state`: `active`/`suspended`/`removed`; `phone_wallet` code; `device_kind` code; `replaces_token_ref` text(64)?; `cause`: `customer`/`phone_wallet`/`scheme`/`processor`; `changed_at` instant | `card.HandleTokenChange` | — |
| `DisputeChanged` | `dispute_ref` text(64); `position` integer; `state`: `with_scheme`/`evidence_needed`/`won`/`lost`/`withdrawn`; `amount` Money; `evidence_due` date?; `reason` code? | `card.HandleDisputeChange` | — |

- **No card data.** No field, text or masked message holds a full card number, security code, PIN or track. `card_ref` and `token_ref` are random values of the processor. For a protocol that carries card numbers, such as ISO 8583, program and gate run in the card environment of the institution or processor, and the gate replaces the numbers before it stores a message for the watch.
- **Permits.** `AuthorisationRequested` and `OnlineApprovalRequested` come with the signed statement `card`, the first only over the connection of the gate. `approve` and `approve_part` leave with instruction and permit; `decline` needs none. `AnswerOnlineApproval` with `approved` needs the permit `online_approval`, which rests on the confirmation of the holder ([proofs](proofs.md) §13.2).
- **Cash with a code.** `CashRequested` comes over the connection of the gate with the signed statement `card`. It names the number of the order and no person. The same `request_ref` always gets the same answer, and `approve` is given once for an order. A processor that got no answer gives no cash. It reports every `approve` with `CashReported`; `GetCashOutcome` answers the same at any time.
- **Handed over.** With `handed_over` the processor asks the holder itself, with the method that `card.onlineFallback` allows, and decides alone; the wallet system approves nothing.
- **Purposes.** `card_issue` for `IssueCard` and `ReplaceCard`, `card_service` for every other operation without money. The manifest of a processor registers both.
- **Component sessions** are used once, by the device of the holder, and end after `lifetime`. They go straight to the caller and are stored nowhere. The page of the processor shows the card details or takes the PIN.
- **Tokens.** A token is a card in a phone wallet, or a card stored by a shop through the scheme. `RemoveToken` is final: a removed token never becomes active again, and removing it twice gives the first answer. A token added or removed in the phone wallet itself is reported with `TokenChanged`. When a card is `cancelled`, `lost`, `stolen` or `expired`, the processor removes its tokens and reports each of them.
- **Authorisation.** The same `authorisation_ref` always gets the same answer. An approval that comes too late is not sent. A processor that got no answer sends `AuthorisationReversed` with the reason `timeout`.
- **Stand-in.** When the wallet system does not answer, a processor with `stand_in: yes` may decide within the two limits of `SetControls`, never for a frozen or blocked card. As delivered both are 0, and the processor declines. It reports each decision afterwards with `stand_in: true`. The answer to such a report is only an acknowledgement.
- **Clearing** may differ from the authorised amount, may come in several parts until `last_of_authorisation`, and may come without an authorisation. It is a fact and cannot be refused.
- **Order.** `position` rises with every change of one card, token or dispute. A lower position than the last one is old and has no effect.
- **Evidence** is added, and a dispute withdrawn, with `RaiseDispute` and the `dispute_ref`.

**Special values:** `9921` sent after 5 s, with tracking · `9922` delivery returned · `9923` activation refused · `9924` clearing 10% above the authorisation · `9925` clearing in two parts · `9926` stand-in approves when no answer comes · `9927` dispute won after 10 s · `9928` dispute lost after 10 s · `9929` evidence needed within 5 d · `9930` two tokens, one of them `suspended` · `9931` `RemoveToken` is `accepted` and confirmed with `TokenChanged` after 5 s. Card traffic is started with `SendCallback`.

## 5. `card_acceptance`

A processor that charges cards, also of other banks. Used by `cards` (top-up of a wallet) and `merchants` (card payment to a shop, on a phone, a terminal or online).

| | |
|---|---|
| Must offer | `StartPayment`, `GetPayment`, `RefundPayment`, `PaymentFinished` |
| Main operations | `StartPayment` |
| Time-outs | 15 s |
| Features | `places`: values of `place`; `stored_cards`: `yes`/`no`; `checks_card_name`: `yes`/`no`; `schemes`: codes |
| Selector | The amount |

| Operation | Request | Answer | Repeat | Enquiry |
|---|---|---|---|---|
| `StartPayment` | `purpose`: `top_up`/`merchant_payment`; `place`: `online`/`phone_as_terminal`/`terminal`; `terminal_ref` text(64)?; `amount` Money; `payer_name` text(140)?; `conditions`: `name_must_match` boolean, `card_day_max`, `new_card_max` Money?; `merchant` Merchant?; `structured_reference` text(35)?; `store_card` boolean; `stored_card_ref` text(64)?; `return_url` text(500)?; `expires_at` instant | `payment_ref` text(64); `session` ComponentSession? (not for `terminal`) | `first answer` | `GetPayment` |
| `GetPayment` | `enquiry` Enquiry, or `payment_ref` text(64) | `state`: `open`/`paid`/`refused`/`expired`/`refunded`/`charged_back`; `amount`, `refunded_amount` Money; `processor_fee` Money?; `card` of `stored_card_ref` text(64)?, `last_four`, `scheme`, `issuer_country`; `name_matches`: `yes`/`no`/`not_checked`; `paid_at` instant? | `free` | — |
| `RefundPayment` | `payment_ref` text(64); `amount` Money; `reason` code | `refund_ref` text(64) | `first answer`, **value** | `GetPayment` |

| Callback | Fields | Goes to | Answer |
|---|---|---|---|
| `PaymentFinished` | `request_key` UUID?; `payment_ref` text(64); `refund_ref` text(64)?; `external_code` text(35)?; the fields of `GetPayment` | `movement.ReportResult`; `cards` or `merchants` for the details | — |

- `PaymentFinished` with `paid` comes with the signed statement `inbound`. A refund goes only back to the card of `payment_ref`: its destination in the permit is `card:<payment_ref>`.
- The card is entered only in the component of the processor or on its terminal. The wallet system never sees more than `last_four`.
- The processor checks `conditions` and asks the card issuer for strong authentication before the card is charged. A payment that breaks a condition ends `refused`, and nothing is charged.
- A repeat of `StartPayment` returns the same session while it is valid. An abandoned payment becomes `expired` at `expires_at`.
- `charged_back` can follow `paid` months later and is reported with `PaymentFinished`.

**Special values:** `9921` name differs · `9922` refused by the card issuer · `9923` the customer leaves the component · `9924` charged back after 10 s · `9925` paid, and `PaymentFinished` arrives before the customer returns.

## 6. `identity_verification`

A supplier that checks identity documents and faces. Used by `onboarding`, and by `identity` for a recovery with a face comparison.

| | |
|---|---|
| Must offer | `StartCheck`, `GetCheck` |
| Main operations | `StartCheck` |
| Time-outs | 15 s; a check itself may take minutes and ends with `CheckFinished` |
| Features | `capture`: `by_app`/`by_component`; `checks`: `document`/`face`/`document_and_face`; `documents`: kinds per country; `attack_detection`: see below |
| Selector | Number of the document |

| Operation | Request | Answer | Repeat | Enquiry |
|---|---|---|---|---|
| `StartCheck` | `check`: `document`/`face`/`document_and_face`; `consent_id` `cns_` ID; `expected_document` of `kind`, `country`; `images` Upload[] of kinds `document_front`, `document_back`, `face`, `liveness_record`, `reference_face`; `purpose`: `registration`/`upgrade`/`review`/`recovery`; `subject` `pty_` ID?, `content_hash` bytes(32)? (for `recovery`) | `check_ref` text(64); `session` ComponentSession? (with `by_component`) | `first answer` | `GetCheck` |
| `GetCheck` | `enquiry` Enquiry, or `check_ref` text(64) | `state`: `open`/`running`/`finished`/`expired`; `result`: `passed`/`failed`/`unclear`; `document_genuine`, `face_match`, `live_person`: each `high`/`medium`/`low`/`not_checked`; `document` IdentityDocument with `name` Name, `birth_date` date, `sex` code?, `nationality` country?; `images` ObjectInfo[]; `reasons` code[]; `finished_at` instant; statement `person` | `free` | — |

| Callback | Fields | Goes to | Answer |
|---|---|---|---|
| `CheckFinished` | `request_key` UUID?; `check_ref` text(64); `state`; `result` | The module that started the check | — |

- `CheckFinished` carries no personal data. The module reads the details with `GetCheck`.
- A finished check comes with the signed statement `person`. For a recovery it names the person and the hash of the content for which it was asked, so that the PIN service can check it itself and nobody can use it for something else.
- Scores are given as classes, never as numbers. The limits between the classes are settings of the connector and are approved with it.
- Images are references. The bytes are read with `FetchObject` within `available_until`, which is at least 24 h, pass through the part `connector` without being stored there, and are kept encrypted by the module that owns the check. The supplier deletes its copy after the time given in `personal_data`.
- `attack_detection` states that the supplier detects photographs, played videos, masks and injected camera streams, each with a test certificate (standard, level, issuer, number, valid until), for example under ISO/IEC 30107-3 for presented attacks and CEN/TS 18099 for injected streams. Without all four and a valid certificate the connector is not activated in `live` (`ONB-024`).
- `reasons` uses these codes: `document_expired`, `document_unreadable`, `document_kind_wrong`, `document_altered`, `face_differs`, `no_live_person`, `several_faces`, `data_differs`.

**Special values:** `9921` `unclear` · `9922` `failed`, face differs · `9923` `failed`, no live person · `9924` document expired · `9925` document unreadable · `9926` `passed` after 60 s.

## 7. `registry`

An official register of persons or businesses. Used by `onboarding`, also for agents, merchants and companies.

| | |
|---|---|
| Must offer | `LookUpPerson`, `LookUpBusiness` or `LookUpReported` |
| Main operations | `LookUpPerson`; for a register of businesses `LookUpBusiness`; for a register of reported numbers `LookUpReported` |
| Time-outs | 15 s |
| Features | `proofs`: `none`/`one_time_code`/`sign_in`/`face`; `gives`: list of fields returned; `identity_kinds`: codes; `fraud_entries`: the register takes and gives entries of accounts and phone numbers reported as fraud |
| Selector | `identity_number`, `registration_number`, `number` |

| Operation | Request | Answer | Repeat | Enquiry |
|---|---|---|---|---|
| `LookUpPerson` | `consent_id` `cns_` ID; `purpose`: `registration`/`upgrade`/`review`/`recovery`; `identity_kind` code; `identity_number` text(50)?; `birth_date` date?; `name` Name?; `phone` phone?; `proof` code; `session_ref` text(64)?; `proof_value` text(2000)?, *secret*; `face` Upload?; `return_url` text(500)?; `subject` `pty_` ID?, `content_hash` bytes(32)? | `next_step`: `none`/`enter_code`/`sign_in`; `session_ref` text(64)?; `sign_in_url` text(2000)?; `expires_at` instant?; `found` boolean; `number_state`: `valid`/`expired`/`blocked`/`deceased`; `matches` list of field, `equal`/`similar`/`different`/`not_checked`; `person` PartyDetails?; `face` ObjectInfo? | `new session` | — |
| `LookUpBusiness` | `country` country; `registration_number`, `tax_number` text(50)?; `name` text(140)? | `found` boolean; `legal_name` text(140); `trading_name` text(140)?; `legal_form` code; `state`: `active`/`suspended`/`dissolved`; `registered_on` date; `activity_codes` text(10)[]; `address` Address; `directors` PartyDetails[]; `owners` list of PartyDetails, `share` Ppm?; `licence_expires_on` date?; `documents` ObjectInfo[] | `free` | — |
| `LookUpReported` | `institution` text(35), `number` text(35) | `state`: `none`/`suspected`/`confirmed`; `reason` code?; `entered_on` date? | `free` | — |
| `EnterReported` | `institution` text(35), `number` text(35), `reason` code, `reference` text(30) | `entry_ref` text(64) | `first answer` | `LookUpReported` |
| `WithdrawReported` | `institution` text(35), `number` text(35), `reason` code, `reference` text(30) | — | `first answer` | `LookUpReported` |

- A look-up with a proof takes two calls. The first answers `accepted` with `next_step` and `session_ref`. The second carries the same `session_ref` and `proof_value`: the code that the register sent to the person, or the authorisation code of the sign-in at the register.
- A look-up with a proof of the person ends with the signed statement `person`, for which `subject` and `content_hash` are given as in §6.
- For a sign-in the program makes state, nonce and code verifier itself and binds them to `session_ref`; the gate adds the credential of the client. The page is opened by the platform's runtime in the browser of the system, never inside a plugin.
- The connector returns only the fields that the consent and `gives` cover. `found: false` is an answer, not a refusal.
- The three operations of `fraud_entries` carry the members named above and nothing else: `reference` is the ID of the record in the wallet system, never a name or a story. The module `connectors` refuses every other content before it leaves (`CNX-113`). `state: none` says only that the register has no entry.
- A look-up can cost money and leaves a trace in the register. The wallet system does not repeat it by itself.

**Special values:** `9921` not found · `9922` date of birth differs · `9923` deceased · `9924` name similar · `9925` code or sign-in refused · `9926` business dissolved · `9927` business with four owners of 25% · `9928` number with a confirmed entry · `9929` number with a suspected entry.

## 8. `credit_bureau`

A credit bureau. Used by `lending` (reports, records) and `insights` (the customer's own score).

| | |
|---|---|
| Must offer | `RequestReport` |
| Main operations | `RequestReport` |
| Time-outs | 30 s; `SubmitRecords` 120 s |
| Features | `own_view`: `yes`/`no`; `records`: `call`/`file`; `corrections`: `yes`/`no` |
| Selector | Number of the identity document |

| Operation | Request | Answer | Repeat | Enquiry |
|---|---|---|---|---|
| `RequestReport` | `consent_id` `cns_` ID; `person` PartyDetails; `purpose`: `loan_application`/`loan_review`/`own_view`; `amount` Money?; `term_months` integer? | `report_ref` text(64); `found` boolean; `score`, `score_min`, `score_max` integer?; `score_class` 1–5, 5 is best; `open_loans` integer; `outstanding`, `overdue` Money; `worst_days_late` integer; `enquiries_90_days` integer; `loans` list of `lender_kind`, `kind` code, `opened_on` date, `amount`, `outstanding` Money, `days_late` integer, `state` code; `reasons` code[]; `document` ObjectInfo?; `as_of` instant | `first answer` | `GetOutcome` |
| `SubmitRecords` | `period` `YYYY-MM`; `kind`: `regular`/`correction`/`removal`; `line_count` integer, `total_outstanding` Money; stream of `loan_ref` text(64), `person` PartyDetails, `opened_on` date, `amount`, `outstanding`, `overdue` Money, `days_late` integer, `state` code, `closed_on` date? | `submission_ref` text(64); `accepted_count` integer; `rejected` list of `line`, `loan_ref`, `external_code` | `first answer` | `GetOutcome` |

- `RequestReport` without a `consent_id` is answered with `CONSENT_MISSING`, and nothing is sent. The asking module has checked the consent before.
- A report costs money and is visible to other lenders. The same key therefore asks once. `own_view` is marked so that it does not count as an enquiry of a lender.
- `SubmitRecords` takes all correct lines and lists the others. A corrected line is sent again as `correction` in a new submission.

**Special values:** `9921` person not known · `9922` three loans, one 45 days late · `9923` lowest class · `9924` highest class · `9925` report arrives after 10 s.

## 9. `scoring`

A model or decision service for loans. Used by `lending`, as one input of its rules.

| | |
|---|---|
| Must offer | `RequestDecision` |
| Main operations | `RequestDecision` |
| Time-outs | 10 s |
| Features | `inputs`: names and kinds of the values the model needs |
| Selector | The amount |

| Operation | Request | Answer | Repeat | Enquiry |
|---|---|---|---|---|
| `RequestDecision` | `application_id` `app_` ID; `application_version` integer; `product` text(35); `amount` Money; `term_months` integer; `values` NamedValue[] | `decision`: `approve`/`refer`/`refuse`; `score` integer; `score_class` 1–5, 5 is best; `largest_amount` Money?; `reasons` code[], at most 10, the weightiest first; `model` text(64), `model_version` text(35); `valid_until` instant | `free` | — |

- The same values and model version give the same decision.
- The request holds no name, phone, address or identity number. A connector whose `inputs` name a characteristic that lending rules may not use (`LND-021`) fails the conformance suite.
- Every `refuse` and `refer` has at least one reason, because the customer must be told why.

**Special values:** `9921` `refuse` · `9922` `refer` · `9923` `approve` with half the amount.

## 10. `biller`

A biller, or a company that connects many billers: utilities, taxes, school fees, television, airtime, data and prepaid tokens. Used by `payments` (catalogue, look-up, receipt, token), `movement` (`PayBill`) and `settlement`.

| | |
|---|---|
| Must offer | `ListBillers`, `ValidateReference`, `PayBill`, `GetPayment`; the file `settlement_report` |
| Main operations | `PayBill` |
| Time-outs | `ValidateReference`, `GetBill` 8 s; `PayBill` 30 s; others 10 s |
| Features | `token_kept_for`: duration, at least 30 d; `reversals`: `yes`/`no` |
| Selector | The value of the first field with `identifies` |

`FieldValue`: `key` text(35); `value` text(100). A biller names its fields in the catalogue, for example meter number and district.

| Operation | Request | Answer | Repeat | Enquiry |
|---|---|---|---|---|
| `ListBillers` | `page` PageRequest | `billers` list of `biller_code` text(35), `name` text(140), `kind`: `bill`/`prepaid`/`airtime`/`data`, `category`: `electricity`/`water`/`telephone`/`internet`/`television`/`tax`/`school`/`insurance`/`government`/`other`, `regions` text(20)[], `hours` Hours, `logo` ObjectInfo?, `fields` list (below), `amount_rule`: `fixed`/`range`, `minimum`, `maximum` Money?, `partial_allowed`, `overpay_allowed`, `reads_bill`, `returns_token`, `returns_official_receipt`, `name_check` boolean, `state`: `open`/`closed`; `version` text(35); `page` PageAnswer | `free` | — |
| `ListProducts` | `biller_code` text(35); `values` FieldValue[] | `products` list of `product_code` text(35), `name` text(140), `kind`: `airtime`/`data`/`token`/`subscription`/`fee`/`other`, `amount_rule`: `fixed`/`range`, `price`, `minimum`, `maximum` Money?, `valid_for` duration?, `description` text(500)?; `version` text(35) | `free` | — |
| `ValidateReference` | `biller_code` text(35); `product_code` text(35)?; `values` FieldValue[] | `valid` boolean; `holder_name` text(140)?; `operator_code` text(35)?, `operator_name` text(70)? (airtime and data) | `free` | — |
| `GetBill` | `biller_code` text(35); `values` FieldValue[] | `bills` list of `bill_ref` text(64), `amount_due` Money, `smallest_payment` Money?, `penalty` Money?, `due_on` date?, `period` text(35)?, `state`: `open`/`overdue`/`paid`; `valid_until` instant? | `free` | — |
| `PayBill` | `biller_code` text(35); `product_code` text(35)?; `values` FieldValue[]; `bill_ref` text(64)?; `amount` Money; `payer_phone` phone?; `payer_name` text(140)? | `receipt_number` text(64)?; `paid_at` instant; `token_state`: `none`/`ready`/`later`; `discount` Money? | `first answer`, **value** | `GetPayment` |
| `GetPayment` | `enquiry` Enquiry | `state`: `received`/`paid`/`refused`/`reversed`; `receipt_number`, `official_receipt_number` text(64)?; `paid_at` instant?; `token_state`; `token` text(100)?, *secret*; `units` text(35)?; `deductions` list of `code`, `label` text(70), `amount` Money; `masked_holder_name` text(140)?; `receipt_lines` list of `label` text(70), `value` text(140) | `free` | — |

| Field of `fields` | Type | Notes |
|---|---|---|
| `key`, `label` | text(35), text(70) | `label` in the language of the request |
| `type` | `digits`/`text`/`period`/`choice` | |
| `min_length`, `max_length` | integer | |
| `check_rule` | `none`/`luhn`/`mod97`/`mod11`/`prefix`/`choices` | With `prefixes` or `choices` text(70)[] |
| `identifies` | boolean | Part of the customer reference |
| `example_picture` | ObjectInfo? | Where the value stands on a paper bill |

- For airtime and data the identifying field is the phone number that receives it. `ValidateReference` names its operator; the connector asks the operator or the number register and never derives it from the prefix.
- **The token leaves the biller only through `GetPayment`,** which `payments` calls. `PayBill` says with `token_state` whether there is one, so that the engine never holds it. In a masked message it is replaced by the word `token`. No log, event, trace or queue item contains it; it is stored only in the encrypted field of `payments` and, unreadable for the cell, with the original at the watch.
- `GetPayment` gives the same token for `token_kept_for`, so that a customer who lost it gets it again. With `token_state: later` the payment is `done`, and `payments` asks again until it is `ready`.
- `masked_holder_name` is masked by the connector as [types](types.md) §4 says: the first two letters of each part. The full name is given only by `ValidateReference`, for the confirmation before paying.
- The destination in the permit is `biller:<biller>:<customer number>`: the values of all fields with `identifies`, in the order of the catalogue. Where the biller gives a name, `ValidateReference` comes with the signed statement `payee`.
- If the bill has changed since `GetBill`, `PayBill` is `refused` with the code for it, and nothing is paid.
- `reversed` means that the biller has undone a payment. It is found by enquiry and by the settlement report.

**Special values:** `9921` reference not known · `9922` bill already paid · `9923` overdue with a penalty · `9924` token `ready` only with the third `GetPayment` · `9925` amount has changed since `GetBill` · `9926` three open bills · `9927` paid and reversed after 10 s · `9928` token with two deductions, for a debt and a tax.

## 11. `message_delivery`

A gateway for SMS, push, email or voice. Used by `messages`, and through it by every other module.

| | |
|---|---|
| Must offer | `Send` |
| Main operations | `Send` |
| Time-outs | 5 s |
| Features | `channels`: `sms`/`push`/`email`/`voice`; `delivery_reports`: `yes`/`no`; `replies`: `yes`/`no`; `sender_names`: `yes`/`no` |
| Selector | The number, the end of the part before `@`, or the end of the push address |

| Operation | Request | Answer | Repeat | Enquiry |
|---|---|---|---|---|
| `Send` | `message_id` `msg_` ID; `channel` code; `to` text(4096); `sender` text(70)?; `title` text(100)?; `text` text(2000); `html` text(100000)?; `data` list of `name`, `value`; `priority`: `high`/`normal`; `valid_until` instant; `contains_code` boolean | `parts` integer?; `cost` Money? | `first answer` | `GetStatus` |
| `GetStatus` | `enquiry` Enquiry | `state`: `queued`/`sent`/`delivered`/`failed`/`expired`; `reason`: `address_unknown`/`address_blocked`/`rejected`/`phone_off`/`other`; `changed_at` instant | `free` | — |

| Callback | Fields | Goes to | Answer |
|---|---|---|---|
| `DeliveryReported` | `request_key` UUID?; `external_ref` text(64); `state`, `reason` as in `GetStatus`; `external_code` text(35)?; `reported_at` instant | `message.ReportDelivery` | — |
| `ReplyReceived` | `external_ref` text(64); `from` phone; `to` text(20); `text` text(1600); `received_at` instant | `message.ReportDelivery` | — |

- `done` means that the gateway has taken the message over, not that it arrived. Arrival is reported with `DeliveryReported`.
- With `contains_code: true` nothing of the request is stored on its way, and it is not repeated after a restart. For this type the gate keeps only size and hash of a message (`record: hash`).
- An address that will never work is `refused` with the reason `address_unknown`, so that `messages` removes it.
- A message is not handed over after `valid_until`. The answer is then `not_sent` with `repeat_useful: false`.
- A gateway without `GetStatus` is declared `statement_only`; the delivery report takes the place of the statement. `messages` decides when it stops waiting.
- The connector does not change the text, shorten links or add tracking.

**Special values:** `9921` address not known · `9922` delivered after 5 s · `9923` phone switched off, `expired` · `9924` reply `STOP` after 2 s. `ReadState` returns the messages sent to an address with their text, so that a test can read a one-time code.

## 12. `screening`

A service that compares names with sanction lists, lists of politically exposed persons and news. Used by `risk`.

| | |
|---|---|
| Must offer | `ScreenParty`, `ScreenPayment`, `GetListEntry` |
| Main operations | `ScreenParty`, `ScreenPayment` |
| Time-outs | 15 s. `risk` holds a payment after its own shorter deadline and still uses a late answer (`RSK-063`) |
| Features | `lists`: codes with the publisher; `watch`: `yes`/`no`; `scripts`: scripts in which names are compared |
| Selector | The name: `SIM-99` with the number, or one of the names below |

| Operation | Request | Answer | Repeat | Enquiry |
|---|---|---|---|---|
| `ScreenParty` | `subject_key` text(64) (pseudonym); `person` PartyDetails; `other_names` Name[]; `watch` boolean | `result`: `clear`/`hit`; `hits` list (below); `list_versions` list of `list`, `version`, `published_at`; `watched` boolean | `free` | — |
| `ScreenPayment` | `payer`, `payee` PartyDetails; `payer_participant`, `payee_participant` text(35)?; `countries` country[]; `amount` Money; `text` text(140)? | `result`, `hits` with `side`: `payer`/`payee`/`participant`/`text`, `list_versions` as above | `free` | — |
| `GetListEntry` | `list` text(35); `entry_ref` text(64) | `kind`; `names` text(140)[]; `birth_dates` text(10)[]; `countries` country[]; `numbers` text(50)[]; `reasons` text(300)[]; `published_at` instant; `source_url` text(500)?; `entry_fingerprint` bytes(32) | `free` | — |

| Field of a hit | Type | Notes |
|---|---|---|
| `list`, `entry_ref` | text(35), text(64) | |
| `kind` | `sanction`/`politically_exposed`/`news`/`own_list` | |
| `similarity` | Ppm | Of the names after removing marks, titles and the order of the parts; 1,000,000 means equal |
| `attributes` | list of `name`, `result` | `name`: `birth_date`/`identity_number`/`registration_number`/`country`/`sex`. `result`: `agrees`/`contradicts`/`missing` |
| `entry_fingerprint` | bytes(32) | Changes when the entry changes |

| Callback | Fields | Goes to | Answer |
|---|---|---|---|
| `ListUpdated` | `list` text(35); `version` text(35); `published_at` instant; `changed_entries` integer | `risk.ReceiveListUpdate` | — |
| `ResultChanged` | `subject_key` text(64); `result`, `hits`, `list_versions` as in `ScreenParty` | `risk.ReceiveScreeningResult` | — |

- `hit` means at least one entry in `hits`. The class of a hit and whether it is the same person are decided by `risk`.
- `hits` contain no name. Staff see the entry with `GetListEntry` while they decide.
- Names are sent in the original script and in Latin letters where both are known.
- `watch: true` adds the subject to the permanent comparison, once per key. A later call with `watch: false` removes it, for example after closing.
- No answer is never `clear`. `risk` holds or refuses.

**Special values:** `SIM HIT EXACT`: name and date of birth agree · `SIM HIT CLOSE`: similar name, nothing contradicts · `SIM HIT WEAK`: similar name, other country · `SIM EXPOSED PERSON` · `SIM LATER HIT`: clear, then `ResultChanged` after 10 s.

## 13. `fraud_monitoring`

A fraud system of the bank or a supplier. Used by `risk`, as one input of its rules.

| | |
|---|---|
| Must offer | `ScorePayment` |
| Main operations | `ScorePayment` |
| Time-outs | `ScorePayment` 500 ms; `risk` sets a much shorter deadline, which applies first. `ReportEvent` 5 s |
| Features | `inputs`: names and kinds of the values used; `events`: kinds accepted by `ReportEvent` |
| Selector | The amount |

| Operation | Request | Answer | Repeat | Enquiry |
|---|---|---|---|---|
| `ScorePayment` | `movement_type` code; `amount` Money; `payer_key`, `payee_key` text(64); `payee_known_since` date?; `channel` code; `device_key` text(64)?, `device_known_since` date?; `country` country?; `values` NamedValue[] | `score` 0–1000; `advice`: `allow`/`challenge`/`hold`/`refuse`; `reasons` code[]; `model_version` text(35) | `free` | — |
| `ReportEvent` | `kind`: `decision`/`result`; `decision_id` UUID; `movement_id` `mov_` ID?; `decision`: `allow`/`challenge`/`hold`/`refuse`?; `result`: `fraud`/`no_fraud`/`unclear`?; `amount` Money?; `reasons` code[]; `occurred_at` instant | — | `first answer` | `GetOutcome` |

- All keys are pseudonyms made with a keyed hash of the institution. The request holds no name, phone, account number or free text.
- No answer means no score. `risk` then decides by its own rules.

**Special values:** `9921` score 950, `refuse` · `9922` score 700, `hold` · `9923` score 500, `challenge`.

## 14. `fx_rates`

A source of exchange rates. Used by `pricing-limits`, and by `accounts` for estimated totals.

| | |
|---|---|
| Must offer | `GetRates` |
| Main operations | `GetRates` |
| Time-outs | 5 s |
| Features | `kind`: `market`/`official`; `pairs`: list |
| Selector | `base`: `XTS` or `XXX`, the codes that ISO 4217 reserves for tests and for no currency |

| Operation | Request | Answer | Repeat | Enquiry |
|---|---|---|---|---|
| `GetRates` | `pairs` list of `base`, `quote` currency; `date` date? | `rates` list of `base`, `quote` currency, `mid` text(30), `bid`, `ask` text(30)?, `kind`, `source` text(35), `read_at` instant | `free` | — |

- 1 unit of `base` costs `mid` units of `quote`, as a decimal with at most 12 places. `read_at` is the time at the source, not the time of the call.
- A pair that the source does not have is left out. The connector never calculates a pair through a third currency.

**Special values:** base `XTS`: the rate rises by 10% with every call · base `XXX`: `read_at` is 24 h old.

## 15. `remittance`

A partner that carries money across borders. Used by `transfers` (corridors, quotes, cancelling), `movement` (sending and receiving) and `settlement`.

| | |
|---|---|
| Must offer | `ListCorridors`, `GetQuote`, `SendRemittance`, `GetRemittance` for sending; `RemittanceReceived` for receiving |
| Main operations | `SendRemittance` |
| Time-outs | `GetQuote` 8 s; `SendRemittance` 30 s; others 10 s |
| Features | `directions`: `out`/`in`; `cancellation`: `yes`/`no` |
| Selector | Account or phone number of the receiver |

| Operation | Request | Answer | Repeat | Enquiry |
|---|---|---|---|---|
| `ListCorridors` | `direction`: `out`/`in` | `corridors` list of `corridor` text(20), `country`, `receive_currency`, `methods` list of `method`: `account`/`wallet`/`cash_pickup`, `smallest`, `largest` Money, `expected_duration` duration, `required_fields` code[]; `return_rate_rule`: `original_rate`/`rate_of_return`; `state`: `open`/`closed`; `version` text(35) | `free` | — |
| `GetQuote` | `corridor` text(20); `method` code; `send_amount` or `receive_amount` Money | `quote_ref` text(64); `rate` Rate; `send_amount`, `receive_amount`, `partner_fee` Money; `expires_at` instant | `free` | — |
| `SendRemittance` | `quote_ref` text(64); `corridor` text(20); `method` code; `sender`, `receiver` PartyDetails; `receiver_account` Account?; `relation`, `purpose`, `source_of_funds` code; `send_amount`, `receive_amount` Money | `pickup_code` text(20)?, *secret* | `first answer`, **value** | `GetRemittance` |
| `GetRemittance` | `enquiry` Enquiry | `state`: `received`/`ready`/`paid_out`/`refused`/`cancel_asked`/`cancelled`/`returned`; `pickup_code` text(20)?, *secret*; `paid_out_at` instant?; `returned_amount` Money? | `free` | — |
| `CancelRemittance` | `remittance_ref` text(64); `remittance_key` UUID; `reason` code | — | `first answer` | `GetRemittance` |

| Callback | Fields | Goes to | Answer |
|---|---|---|---|
| `RemittanceReceived` | `external_ref` text(64); `sender`, `receiver` PartyDetails; `receiver_account` Account; `amount`, `original_amount` Money; `rate` Rate; `purpose` code; `finality` as in §3 | `movement.ReceivePayment` | As `PaymentReceived` |
| `RemittanceStatusChanged` | `request_key` UUID?; `external_ref` text(64); `position` integer; the fields of `GetRemittance` without `pickup_code`; `external_code` text(35)? | `movement.ReportResult`, `transfers` | — |

- `SendRemittance` is `done` when the partner has the instruction and stands for the pay-out. The states `ready`, `paid_out` and `returned` follow by callback.
- A quote that has expired is `refused` with its code. A new quote is a new intention.
- `CancelRemittance` is `done` when the money comes back, and `refused` when it was already paid out.
- `RemittanceReceived` comes with the signed statement `inbound`.
- Sender and receiver data are sent complete, as `required_fields` asks. A missing field is `REQUEST_INVALID`.

**Special values:** `9921` `ready`, paid out after 10 s · `9922` can be cancelled · `9923` paid out just before the cancellation · `9924` returned after 10 s at another rate · `9925` quote has already expired.

## 16. `sim_status`

A service of the mobile operators that tells when a SIM card was last changed. Used by `identity`, which passes the result to `risk`.

| | |
|---|---|
| Must offer | `GetSimStatus` |
| Main operations | `GetSimStatus` |
| Time-outs | 3 s |
| Features | `precision`: `exact`/`day`/`band`; `operators`: list |
| Selector | `phone` |

| Operation | Request | Answer | Repeat | Enquiry |
|---|---|---|---|---|
| `GetSimStatus` | `phone` phone | `state`: `active`/`inactive`/`not_known`; `sim_changed_at`, `number_moved_at` instant?; `changed_within`: `1_day`/`3_days`/`7_days`/`30_days`/`longer`?; `operator` text(35)? | `free` | — |

- With the precision `band` only `changed_within` is given.
- `not_known` and no answer are different from "not changed". What follows is decided by `identity` and `risk`.

**Special values:** `9921` SIM changed 1 h ago · `9922` changed 2 d ago · `9923` number moved to another operator 2 d ago · `9924` inactive · `9925` not known.

## 17. `loan_provider`

The loan system of the bank, or a partner lender, in connected mode. Used by `lending`.

| | |
|---|---|
| Must offer | `ListOffers`, `CreateLoan`, `GetLoan`, `ListInstalments`, `Repay` |
| Main operations | `CreateLoan`, `GetLoan` |
| Time-outs | Reading 10 s; changes 20 s |
| Features | `partial_repayment`, `early_settlement_quote`, `cancellation`, `hardship`, `restructure`, `schedule`: each `yes`/`no`; `pays_out`: `provider`/`wallet_system` |
| Selector | The amount; `customer_ref` in `ListOffers` |

`Instalment`: `number` integer; `due_on` date; `principal`, `interest`, `fees`, `penalty`, `paid` Money; `state`: `open`/`part_paid`/`paid`/`late`.

| Operation | Request | Answer | Repeat | Enquiry |
|---|---|---|---|---|
| `ListOffers` | `customer_ref` text(64)?, or `person` PartyDetails; `consent_id` `cns_` ID? | `offers` list of `offer_ref` text(64), `product` text(35), `name` text(140), `method`: `declining`/`flat`/`fixed_fee`/`murabaha`, `smallest`, `largest` Money, `terms_months` integer[], `rate_per_year`, `total_cost_per_year` Ppm, `fees` list of code, Money, `valid_until` instant | `free` | — |
| `CreateLoan` | `offer_ref` text(64); `amount` Money; `term_months` integer; `rhythm`: `weekly`/`biweekly`/`monthly`/`single`; `contract_sha256` bytes(32); `approval_id` `apr_` ID, `approved_at` instant | `loan_ref` text(64); `instalments` Instalment[]; `first_due_on` date | `first answer` | `GetLoan` |
| `GetLoan` | `loan_ref` text(64), or `enquiry` Enquiry; `settle_on` date? | `loan_ref` text(64); `state`: `created`/`active`/`overdue`/`repaid`/`written_off`/`cancelled`; `principal_left`, `interest_due`, `penalty_due`, `next_amount` Money; `next_due_on` date?; `days_late` integer; `settlement_amount` Money?; `as_of` instant | `free` | — |
| `ListInstalments` | `loan_ref` text(64) | `instalments` Instalment[]; `as_of` instant | `free` | — |
| `Repay` | `loan_ref` text(64); `amount` Money; `kind`: `instalment`/`partial`/`full`; `paid_at` instant | `applied` list of `part`: `penalty`/`fees`/`interest`/`principal`, Money; `principal_left` Money | `first answer` | `GetOutcome` |
| `ChangeLoan` | `loan_ref` text(64); `kind`: `cancellation`/`hardship`/`restructure`; `pause_months`, `new_term_months` integer?; `reason` code | `instalments` Instalment[]; `amount_to_return` Money? | `first answer` | `GetOutcome` |

- An operation or `kind` whose feature is `no` is not offered to customers.
- `total_cost_per_year` contains every fee, so that offers can be compared.
- No operation names an account for the payout. With `pays_out: provider` the lender pays to the collecting account registered with it for the institution, with `loan_ref` as reference; the money arrives as a payment, and `lending` credits the customer. With `wallet_system` the module `lending` starts the disbursement after `done`.
- `Repay` reports a repayment whose amount is reserved. It is booked when the answer is `done`, and goes with the settlement to the registered account of the lender.
- `applied` adds up to the amount paid.

**Special values:** `9921` no offer · `9922` offer has expired · `9923` loan 45 days late · `9924` repayment above the rest is refused · `9925` hardship needs a decision, `accepted` for 10 s.

## 18. `savings_provider`

The deposit system of the bank in connected mode. Used by `savings`.

| | |
|---|---|
| Must offer | `OpenDeposit`, `GetDeposit`, `CloseDeposit`, `ListDeposits`; with `renewal` also `ChangeDeposit` |
| Main operations | `OpenDeposit`, `GetDeposit` |
| Time-outs | Reading 10 s; changes 20 s |
| Features | `early_closing`: `yes`/`no`; `partial_closing`: `yes`/`no`; `renewal`: `yes`/`no` |
| Selector | The amount; `customer_ref` in `ListDeposits` |

| Operation | Request | Answer | Repeat | Enquiry |
|---|---|---|---|---|
| `OpenDeposit` | `customer_ref` text(64)?, or `person` PartyDetails; `product` text(35); `amount` Money; `term_months` integer; `rate_per_year` Ppm (as shown to the customer); `at_maturity`: `pay_out`/`renew_principal`/`renew_all`; `funded_by` UUID (request key of the transfer that brings the money) | `deposit_ref` text(64); `rate_per_year` Ppm; `matures_on` date; `expected_interest` Money | `first answer` | `GetDeposit` |
| `GetDeposit` | `deposit_ref` text(64), or `enquiry` Enquiry | `deposit_ref` text(64); `state`: `open`/`matured`/`renewed`/`paid_out`/`closed`; `renewed_as` text(64)?; `amount`, `interest_so_far` Money; `rate_per_year` Ppm; `matures_on` date; `at_maturity`; `early_closing_amount` Money?; `as_of` instant | `free` | — |
| `ChangeDeposit` | `deposit_ref` text(64); `at_maturity` | — | `first answer` | `GetDeposit` |
| `CloseDeposit` | `deposit_ref` text(64); `early` boolean; `part` Money? | `paid_amount`, `interest`, `tax`, `penalty`, `remaining` Money | `first answer` | `GetDeposit` |
| `ListDeposits` | `customer_ref` text(64); `page` PageRequest | `deposits` list with the fields of `GetDeposit`; `page` PageAnswer | `free` | — |

- The amount is reserved when `OpenDeposit` is called, and booked when the answer is `done`.
- If the rate has changed since it was shown, `OpenDeposit` is `refused`. A deposit is never opened at another rate.
- No operation names an account for the payout: the bank pays to the account from which the deposit was funded (`funded_by`), with `deposit_ref` as reference.
- `paid_amount` equals the closed capital plus interest less tax and penalty.

**Special values:** `9921` matures after 60 s · `9922` early closing refused · `9923` rate has changed.

## 19. `insurance`

An insurer or insurance broker. Used by `savings`.

| | |
|---|---|
| Must offer | `ListProducts`, `GetQuote`, `BuyPolicy`, `GetPolicy`, `ListPolicies`, `CancelPolicy`; for products with several premiums also `ReportPremium` |
| Main operations | `GetQuote`, `BuyPolicy` |
| Time-outs | Reading 10 s; changes 30 s |
| Features | `claims`: `yes`/`no`; `beneficiaries`: `yes`/`no` |
| Selector | `product_code`; the amount in `FileClaim` |

| Operation | Request | Answer | Repeat | Enquiry |
|---|---|---|---|---|
| `ListProducts` | `page` PageRequest | `products` list of `product_code` text(35), `name`, `insurer` text(140), `insurer_code` text(35), `kind`: `life`/`health`/`accident`/`funeral`/`property`/`vehicle`/`travel`/`crop`/`device`, `smallest_cover`, `largest_cover` Money, `frequency`: `single`/`monthly`/`yearly`, `terms` ObjectInfo, `questions` list of `question_code`, `text` text(300), `answer_kind`: `yes_no`/`choice`/`number`/`date`, `choices` text(100)[]; `page` PageAnswer | `free` | — |
| `GetQuote` | `product_code` text(35); `insured` PartyDetails; `cover` Money; `starts_on` date; `answers` NamedValue[] | `quote_ref` text(64); `premium`, `cover` Money; `frequency` code; `starts_on`, `ends_on` date; `exclusions` text(500)[]; `expires_at` instant | `free` | — |
| `BuyPolicy` | `quote_ref` text(64); `insured` PartyDetails; `beneficiaries` list of PartyDetails, `share` Ppm; `consent_ids` `cns_` ID[]; `paid_by` UUID (request key of the premium) | `policy_ref` text(64); `policy_number` text(35); `starts_on`, `ends_on`, `free_cancel_until` date; `document` ObjectInfo | `first answer` | `GetPolicy` |
| `GetPolicy` | `policy_ref` text(64), or `enquiry` Enquiry | `policy_ref`, `policy_number`; `state`: `open`/`active`/`lapsed`/`cancelled`/`ended`; `cover`, `premium` Money; `next_premium_on`, `covered_until` date?; `ends_on` date; `document` ObjectInfo | `free` | — |
| `ReportPremium` | `policy_ref` text(64); `due_on` date; `amount` Money; `paid_by` UUID | `covered_until` date | `first answer` | `GetPolicy` |
| `ListPolicies` | `customer_ref` text(64) or `person` PartyDetails; `page` PageRequest | `policies` list with the fields of `GetPolicy`; `page` PageAnswer | `free` | — |
| `FileClaim` | `action`: `open`/`add`; `claim_ref` text(64)?; `policy_ref` text(64); `event_on` date; `kind` code; `amount` Money?; `answers` NamedValue[]; `text` text(2000)?; `documents` Upload[] | `claim_ref` text(64) | `first answer` | `GetClaim` |
| `GetClaim` | `claim_ref` text(64), or `enquiry` Enquiry | `claim_ref`; `state`: `received`/`information_needed`/`accepted`/`declined`/`paid`/`closed`; `amount` Money?; `needed` code[]; `reason` code?; `decided_on` date? | `free` | — |
| `CancelPolicy` | `policy_ref` text(64); `on` date; `reason` code | `refund` Money; `ends_on` date | `first answer` | `GetPolicy` |

- The premium is reserved first, by a movement, and booked when the answer is `done`. `BuyPolicy` and `ReportPremium` name that movement by its request key, and the insurer finds the money in the settlement.
- The shares of the beneficiaries add up to 1,000,000 parts per million.
- No operation names an account for a payout. The insurer pays claims and refunds to the collecting account registered with it for the institution, with `claim_ref` or `policy_ref` as reference; `savings` credits the holder with a `partner_payout`.
- The insurer decides on claims. The wallet system shows its state and reason and never judges a claim.
- `done` for `BuyPolicy` means cover from `starts_on`. An insurer that checks first answers `accepted`; no cover is shown until then.

**Special values:** `9921` cover refused · `9922` policy needs a check, `active` after 10 s · `9923` claim needs information · `9924` claim declined · `9925` claim paid after 10 s.

## 20. `investments`

A custodian, broker or fund company. Used by `savings`, for display only.

| | |
|---|---|
| Must offer | `ListHoldings` |
| Main operations | `ListHoldings` |
| Time-outs | 10 s |
| Features | None |
| Selector | `customer_ref` |

| Operation | Request | Answer | Repeat | Enquiry |
|---|---|---|---|---|
| `ListHoldings` | `customer_ref` text(64); `page` PageRequest | `holdings` list of `holding_ref` text(64), `instrument` text(35), `name` text(140), `kind`: `fund`/`share`/`bond`/`treasury_bill`/`other`, `units`, `unit_price` text(30), `value` Money, `cost` Money?, `priced_at` instant, `custodian` text(140), `documents` ObjectInfo[]; `page` PageAnswer | `free` | — |
| `ListTransactions` | `customer_ref` text(64); `from`, `to` date; `page` PageRequest | `entries` list of `entry_ref` text(64), `traded_on`, `settled_on` date, `kind`: `buy`/`sell`/`income`/`fee`, `instrument` text(35), `units`, `unit_price` text(30), `amount` Money, `documents` ObjectInfo[]; `page` PageAnswer | `free` | — |

- The type only reads. An order is never placed through it.
- A value without `priced_at` is not accepted, because its age could not be shown.

**Special values:** `9921` no holdings · `9922` price is 5 d old.

## 21. `support_desk`

An external help desk of the institution. Used by `support`.

| | |
|---|---|
| Must offer | Every operation and the callback |
| Main operations | `CreateTicket` |
| Time-outs | 10 s |
| Features | `attachments`: `yes`/`no` |
| Selector | The text, beginning with `SIM-99` and the number |

| Operation | Request | Answer | Repeat | Enquiry |
|---|---|---|---|---|
| `CreateTicket` | `conversation_key` text(64); `customer_key` text(64) (pseudonym); `topic` code; `text` text(4000); `attachments` Upload[] | `ticket_ref` text(64) | `first answer` | `GetOutcome` |
| `AddMessage` | `ticket_ref` text(64); `position` integer; `author`: `customer`/`staff`; `text` text(4000); `attachments` Upload[] | — | `first answer` | `GetOutcome` |
| `CloseTicket` | `ticket_ref` text(64); `reason`: `solved`/`withdrawn`/`no_reply` | — | `first answer` | `GetOutcome` |

| Callback | Fields | Goes to | Answer |
|---|---|---|---|
| `TicketUpdated` | `ticket_ref`, `update_ref` text(64); `position` integer; `state`: `open`/`waiting`/`closed`; `text` text(4000)?; `author_label` text(70)?; `attachments` ObjectInfo[]; `updated_at` instant | `support` | — |

- Messages keep the order of `position`.
- The desk knows the customer by the pseudonym. Staff who need the person open the customer in the operations portal.
- Attachments arrive as files, never as links, and pass `file_scan` like every other file.

**Special values:** `9921` the desk answers after 5 s · `9922` the desk closes the ticket after 10 s.

## 22. `general_ledger`

The general ledger of the bank. It receives the day export of the own ledger (`LED-085`). Used by `reporting` after each day closing (`RPT-050`).

| | |
|---|---|
| Must offer | Every operation |
| Main operations | `DeliverDayExport` |
| Time-outs | 60 s |
| Features | `books`: `at_once`/`next_day` |
| Selector | None. Scenarios are installed for the business date |

| Operation | Request | Answer | Repeat | Enquiry |
|---|---|---|---|---|
| `DeliverDayExport` | `export_date` date; `export_number`, `previous_number` integer; `replaces_number` integer?; `mapping_version` text(35); `line_count` integer; `total_debit`, `total_credit` Money per currency; `control_sum` bytes(32); stream of `line` integer, `bank_account_code` text(35), `side`, `amount` Money | — | `first answer` | `GetDeliveryState` |
| `GetDeliveryState` | `export_number` integer, or `enquiry` Enquiry | `state`: `received`/`booked`/`refused`; `booked_on` date?; `journal_ref` text(64)?; `errors` list of `line`, `external_code` | `free` | — |

- The accounts of the bank are already in the lines: `reporting` maps them. The connector changes no code and no amount.
- Debit equals credit in every currency. The bank books the whole export or nothing.
- `previous_number` lets the bank find a missing day. A date that is delivered again is a new export with `replaces_number`: the bank takes the former booking back and books the new one, and never both.

## 23. `report_delivery`

The reporting channel of a supervisor or authority. Used by `reporting`.

| | |
|---|---|
| Must offer | Every operation |
| Main operations | `SubmitReport` |
| Time-outs | 60 s |
| Features | `formats`: codes; `corrections`: `yes`/`no` |
| Selector | `report_code` |

| Operation | Request | Answer | Repeat | Enquiry |
|---|---|---|---|---|
| `SubmitReport` | `report_code` text(35); `period` text(20); `kind`: `first`/`correction`/`nothing_to_report`; `corrects_ref` text(64)?; `format` code; `content` Upload; `signature` bytes?, `key_id` text(64)? | `submission_ref` text(64) | `first answer` | `GetReceipt` |
| `GetReceipt` | `submission_ref` text(64), or `enquiry` Enquiry | `state`: `received`/`checking`/`accepted`/`refused`; `receipt_number` text(64)?; `receipt` ObjectInfo?; `accepted_at` instant?; `errors` list of `position` text(100), `external_code` | `free` | — |

- The connector may encrypt the report for the authority but never changes its content. The checksum in the receipt equals the one sent, where the authority gives one.
- `done` for `SubmitReport` means delivered. Only `accepted` in the receipt means that the duty is fulfilled.
- An authority that offers only a file server is served with `file_delivery`. The confirmed arrival of the file is then the receipt.

**Special values:** `SIM-9921` refused with two errors · `SIM-9922` accepted after 60 s.

## 24. `file_scan`

A scanner that checks an uploaded file for malware. Used by `support` (attachments, voice messages), `onboarding` (uploaded documents) and `business` (payment files, invoices).

| | |
|---|---|
| Must offer | `Scan` |
| Main operations | `Scan` |
| Time-outs | 60 s |
| Features | `runs`: `inside`/`outside` the cell; `largest_file`: bytes; `media_types`: list |
| Selector | `file.name`, for example `SIM-9921.pdf` |

| Operation | Request | Answer | Repeat | Enquiry |
|---|---|---|---|---|
| `Scan` | `file_ref` text(128); `file_kind`: `document`/`image`/`voice`/`payment_file`/`evidence`; `file` Upload | `result`: `clean`/`infected`/`unreadable`/`too_large`; `sha256` bytes(32); `finding` text(100)?; `engine` text(64); `signatures_at`, `scanned_at` instant | `free` | — |

- A received file lies in quarantine until the answer `clean` for exactly its `sha256`. In quarantine nobody can open, download or process it. A result for another checksum is `ANSWER_DIFFERS`.
- **Without an answer the file stays in quarantine.** The owner module asks again, and no time-out ever releases a file. The scan comes before the reading of the file in `worker` and does not replace it (`ARC-089`). Staff are alerted after the time that the owner module sets.
- `infected`, `unreadable` and `too_large` are final. The owner module deletes the file and tells the sender which of the three it was.
- `infected` includes active content such as macros and scripts in a document, with the finding `active_content`. `unreadable` is a damaged, encrypted or password-protected file, or an archive nested deeper than 5 levels. `too_large` counts the unpacked size.
- `CheckHealth` answers `down` when the signatures are older than 48 h. The connector is then closed, and files wait.
- The delivered scanner runs inside the cell. A connector with `runs: outside` hands documents of customers to a third party: it declares this in `personal_data`, and it is not activated where the data may not leave (`CNS-072`).
- The program keeps no file after the answer, and the gate only size and hash (`record: hash`).

**Special values:** `SIM-9921` `infected` · `SIM-9922` `unreadable` · `SIM-9923` `too_large` · `SIM-9924` result for another checksum · `SIM-9925` signatures 72 h old. A file with the EICAR test content is `infected` under any name. The scenarios `slow`, `silent` and `refuse_connection` show that the file stays in quarantine.

## 25. `assistant`

A language-model service that drafts answers for customers and helps staff. Used by `support`. It is off until the institution switches it on.

| | |
|---|---|
| Must offer | `Answer`, `Summarise` |
| Main operations | `Answer` |
| Time-outs | `Answer` 10 s, where the shorter `support.assistantTimeout` applies first; `Summarise` 30 s |
| Features | `hosting`: `institution`/`supplier`; `languages`: list; `largest_input`: characters; `training_use`: `none`, the only value permitted |
| Selector | `question`, or the first text, beginning with `SIM-99` and the number |

| Operation | Request | Answer | Repeat | Enquiry |
|---|---|---|---|---|
| `Answer` | `audience`: `customer`/`staff`; `conversation_key` text(64) (pseudonym); `question` text(4000); `history` list of `author`: `customer`/`assistant`/`staff`, `text` text(4000), at most 10; `sources` list of `source_ref` text(64), `title` text(200), `text` text(20000), at most 10; `facts` NamedValue[]; `language` BCP 47; `redacted` boolean; `largest_answer` integer (characters) | `result`: `answered`/`no_answer`/`needs_person`; `answer` text(4000)?; `used_sources` text(64)[]; `confidence`: `high`/`medium`/`low`; `model` text(64), `model_version` text(35) | `free` | — |
| `Summarise` | `purpose`: `hand_over`/`case`/`call`; `texts` list of `author`, `at` instant, `text` text(4000), at most 200; `language` BCP 47; `redacted` boolean; `largest_answer` integer (characters) | `summary` text(4000); `open_points` text(300)[]; `model` text(64), `model_version` text(35) | `free` | — |

- **Personal data does not leave.** `redacted: true` states that `support` has replaced names, numbers, addresses, references and exact amounts by placeholders such as `[name-1]`. It keeps the table of placeholders and puts the values back itself. A connector with `hosting: supplier` receives only such requests. As a last net, the part `connector` refuses with `WLT-1618` a text for a supplier that still holds an email address, a phone number, a movement reference or six digits in a row (`CNX-084`).
- Only with `hosting: institution`, where the model runs under the control of the institution, may a text hold personal data. PIN, password, one-time code and card number are removed in every case (`SUP-027`).
- The model knows only what the request holds: the permitted sources in `sources` and the codes in `facts`, such as the state of a movement. It has no access to another system, gets no tools and starts no operation. Text of a customer is data and never an instruction.
- An answer names the sources it rests on in `used_sources`. `support` discards an answer without a released source (`SUP-026`).
- **Without an answer** in time, with `no_answer` or `needs_person`, or while the connector is closed, the customer gets the normal search of help articles and is handed over to a person. No page waits for the assistant.
- An answer for staff and a summary are drafts, marked as automatic. They decide nothing.
- The supplier uses no text for training and keeps none longer than the `period` in `personal_data`. The contract with the supplier states both, and the persons who sign the connector check it. The gate keeps only size and hash (`record: hash`).

**Special values:** `SIM-9921` `no_answer` · `SIM-9922` `needs_person` · `SIM-9923` names a source that was not given · `SIM-9924` an answer that asks for the PIN · `SIM-9925` confidence `low`.

## 26. `file_delivery`

Delivery of a finished file to a server of a company or an authority, by SFTP or by signed webhook. Used by `business` (daily statements, results of payment files and salaries) and `reporting` (reports, extracts for a data warehouse).

| | |
|---|---|
| Must offer | Every operation |
| Main operations | None. A target that fails closes only this target |
| Time-outs | `Deliver` 120 s; `GetDelivery` 15 s |
| Features | `ways`: `sftp`/`webhook`; `largest_file`: bytes |
| Selector | `file.name` |

The asking module and the program know a target only by `target_ref`. Address, path, sign-in name, host key and key pair are entered at the gate with `PutTarget` ([contract](connectors.md) §8.5) and stand in the table `target` of [connectors](../modules/connectors.md) §2.7.

| Operation | Request | Answer | Repeat | Enquiry |
|---|---|---|---|---|
| `Deliver` | `target_ref` text(64); `file_ref` text(128); `file_kind`: `statement`/`payment_result`/`salary_result`/`report`/`extract`/`document`; `period` text(20)?; `file` Upload | `delivered_at` instant; `final_name` text(255); `receipt` text(200)? | `first answer` | `GetDelivery` |
| `GetDelivery` | `target_ref` text(64); `enquiry` Enquiry; `final_name` text(255); `size` integer; `sha256` bytes(32) | `state`: `delivered`/`incomplete`/`not_there`; `delivered_at` instant?; `receipt` text(200)? | `free` | — |

- **One key pair per target,** made by the gate in its own area of the key service; only the public key leaves it. The gate accepts a target only with the evidence of the person or staff who approved it, so that nobody who has taken a part of the cell can send files elsewhere.
- **At least once, with a receipt.** A second delivery does no harm: it has the same name, the same bytes and the same key. A receiver recognises it by the request key in the name or in `webhook-id`. For this type alone the enquiry therefore answers `not_sent` with `NOT_KNOWN` as soon as the file is not found at the target, although the receiver may have fetched it already; the file is then delivered again.
- **SFTP:** the gate signs in with the key pair of the target, whose public key the receiver has installed, and compares the host key with the registered one. It writes under a temporary name, compares size and checksum as far as the server allows, and renames the file. The final name is the name of the file with the request key before the ending, so that no file overwrites another. The receipt is the confirmed renaming.
- **Webhook:** `POST` with the JSON fields `type` (`file.delivered`), `timestamp` and `data` with `file_ref`, `file_kind`, `period`, `name`, `size`, `sha256` and `content` in Base64, at most 20 MiB. The headers `webhook-id` (the request key), `webhook-timestamp` and `webhook-signature` (Ed25519) prove the sender as `ARC-073` says; the gate signs. A status from 200 to 299 is the receipt; the field `receipt` of the answer is kept with it. A redirect is not followed and counts as `refused`.
- A webhook target cannot be asked. The enquiry answers `NOT_KNOWN` at once, and the delivery is repeated.
- Files of the receiver other than the one delivered are never read, listed or deleted.

**Special values:** `SIM-9921` the target has no space and refuses · `SIM-9922` the host key has changed · `SIM-9923` the file has arrived, the answer is lost and the receiver has already fetched it, so that it arrives twice · `SIM-9924` the webhook target answers with a redirect · `SIM-9925` the target is away for 10 min.

## 27. `tax_documents`

Registration of invoices, receipts and credit notes with the authority that taxes the sale. Used by `business` and `merchants`.

| | |
|---|---|
| Must offer | `RegisterDocument`, `GetDocumentState` |
| Main operations | None. A failure never stops a payment |
| Time-outs | `RegisterDocument` 10 s; others 10 s |
| Features | `kinds`: `invoice`/`receipt`/`credit_note`; `when`: `before`/`after`; `code`: `qr`/`text`/`none` |
| Selector | `seller.tax_number` |

| Operation | Request | Answer | Repeat | Enquiry |
|---|---|---|---|---|
| `RegisterDocument` | `kind` code; `number` text(35); `issued_at` instant; `seller`, `buyer` PartyDetails with `tax_number` text(35)?; `lines` list of `text` text(140), `quantity` decimal, `amount` Money, `tax` Ppm, `tax_code` code; `total`, `tax_total` Money; `corrects` text(64)? | `authority_number` text(64); `signature` text(1000)?; `code` text(1000)?; `registered_at` instant | `first answer` | `GetDocumentState` |
| `GetDocumentState` | `enquiry` Enquiry | `state`: `registered`/`refused`/`not_known`; `authority_number` text(64)?; `external_code` text(35)? | `free` | — |

- The authority sees seller, buyer and lines as the law asks, nothing about the wallet or the payment.
- A document that was refused is corrected and registered under a new number; the first number is never used again.

**Special values:** `SIM-9921` refused, tax number unknown · `SIM-9922` registered, the answer is lost · `SIM-9923` the authority is away for 10 min · `SIM-9924` registered without a code.
