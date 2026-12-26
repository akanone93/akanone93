# Fees, Exchange and Limits (`PRL`)

One place calculates what a movement costs, who receives a share, which exchange rate applies, and whether a limit allows it. Every service asks this module; none calculates by itself. All rules are versioned configuration that takes effect from a date, after a second person has approved it.

| | |
|---|---|
| Module | `pricing-limits` · prefix `PRL` · risk High |
| Depends on | `configuration`, `connectors` (exchange rates) |
| Used by | `movement`, and through quotes every service |
| Package and schema | `wallet/backend/modules/pricing-limits`, package `pricing`, schema `pricing` in `core` |
| Errors | `WLT-1200` to `WLT-1249` |

## 1. Scope

**In:** fee schedules, taxes on fees and amounts, commission and its split, free allowances, exchange rates and margin, limits of every kind and their counters, customers' own limits, trial runs of new rules.
**Out:** loan interest (`lending`), savings interest (`savings`), points (`marketplace`), risk rules on behaviour (`risk`).

## 2. Data

### 2.1 Fee schedule

| Field | Type | Notes |
|---|---|---|
| `code`, `version` | text, integer | Referred to by a movement definition |
| `effective_from` | instant | Start; the version before ends then |
| `rules` | list | Checked from the most specific to the least specific; exactly one applies |
| `rules.when` | conditions | Movement type, channel, role, level, segment, route, payee kind, amount band |
| `rules.charges` | list | `code`, `kind` (`fixed`, `share`, `bands`), value, minimum, maximum, `payer` (`source`, `receiver`, `institution`) |
| `rules.free` | object or empty | Number of free movements per period |
| `taxes` | list | `code`, share in `Ppm`, base (`fee`, `amount`), payer, account of the tax |

### 2.2 Commission plan

| Field | Type | Notes |
|---|---|---|
| `code`, `version`, `effective_from` | | |
| `rules.when` | conditions | Movement type, agent class, region, amount band |
| `rules.shares` | list | Receiver (`agent`, `assistant`, `super_agent`, `partner`), kind, value, minimum, maximum |
| `withholding` | list | Tax kept back from the commission, by receiver class |
| `clawback` | `full`, `share`, `none` | When the movement is reversed or refunded |

### 2.3 Exchange rate

| Field | Type | Notes |
|---|---|---|
| `pair`, `mid`, `source`, `read_at` | | Rate from a connector or entered by staff |
| `margin` | bands in `Ppm` | By pair, segment, amount, direction |
| `customer_rate` | `Rate` | Fixed in the quote until it expires |

### 2.4 Limit

| Field | Type | Notes |
|---|---|---|
| `code` | text | For example `p2p_day_level1` |
| `measure` | `amount`, `count`, `balance`, `receivers` | `receivers`: number of different receivers |
| `scope` | `party`, `wallet`, `device`, `outlet`, `agent`, `merchant`, `channel`, `pair`, `institution` | Whose counter is used; `pair` is sender and receiver together |
| `period` | `movement`, `hour`, `day`, `week`, `month`, `year`, `rolling_24h`, `rolling_30d`, `always` | Calendar periods follow the time zone of the institution |
| `group` | list of movement types | Which movements count |
| `when` | conditions | Level, role, channel, assurance, age of the relation, days since a security event |
| `minimum`, `maximum` | `Money` or number | |
| `effect` | `refuse`, `approve+`, `hold` | What happens above the maximum |
| `owner` | `country`, `institution`, `product`, `customer`, `staff` | A lower level may only be stricter than a higher one |

`counter` holds, per limit, scope value and period: amount used and amount reserved.

## 3. States

### 3.1 Rules

Fee schedules, commission plans, limits and rate margins are configuration documents of the kinds `fees`, `commission`, `limits` and `rates`. They follow the life cycle of [configuration](configuration.md) §3.1; this module has no second one. It supplies two things to it: the validator of these kinds and the trial run of §5.6.

### 3.2 Own limit of a customer

| From | To | When |
|---|---|---|
| any value | lower value | At once |
| any value | higher value, `waiting` | Approved by the customer; starts after `pricing.limitRaiseDelay` |
| `waiting` | cancelled | By the customer at any time, or by a security event |

## 4. Order of calculation

1. Find the fee rule and calculate each charge from the amount sent.
2. Calculate taxes on each charge, then on the amount where a tax asks for it.
3. Apply free allowance and promotions; the waived amount is shown and booked to `5300` if the institution pays a tax on it.
4. Calculate the rate and the received amount.
5. Calculate the commission from the amount and the charges; keep back withholding tax.
6. Evaluate every matching limit with the amount in the limit's currency.

Rounding follows [types](../contracts/types.md) §1: once per line, half to even.

## 5. Requirements

### 5.1 Fees and taxes

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `PRL-001` | For every combination of movement type, channel, role, level and amount that a product allows, exactly one fee rule **MUST** apply. A schedule with a gap or an overlap **MUST** be refused with `WLT-1210` and an example of the case. | P, U | High | WIP |
| `PRL-002` | The same input and versions **MUST** always give the same charges. | P | High | WIP |
| `PRL-003` | Charges **MUST** support a fixed amount, a share of the amount, bands with either, and a minimum and maximum, paid by the source, the receiver, the institution, or divided between them. | U | Medium | WIP |
| `PRL-004` | Every tax **MUST** be a line of its own in the quote, the receipt and the journal, booked to the account of that tax. | U, I | High | WIP |
| `PRL-005` | Free allowances **MUST** be counted when a movement completes and given back when it is reversed. A quote **MUST** say how many are left. | I | Medium | WIP |
| `PRL-006` | When a movement is refunded or reversed, the fee **MUST** be given back completely, in proportion or not at all, as the fee rule states; the tax follows the fee. | U, P | High | WIP |
| `PRL-007` | A customer **MUST** see every charge before approving, and the public list of fees **MUST** be produced from the active schedule, in every language of the institution. | E | High | WIP |
| `PRL-008` | Where a law sets the largest fee for a movement, the country pack **MUST** carry it, and a schedule above it **MUST** be refused. | U | High | WIP |
| `PRL-009` | A tax **MUST** be taken from the pack of the place that its key names (customer, outlet or seller), and a schedule in which a movement type costs more than the one it may not exceed (`fees.notAbove`) **MUST** be refused with `WLT-1210` and an example. | U, P | High | WIP |

### 5.2 Commission

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `PRL-010` | Commission **MUST** be calculated when the movement completes and booked in the same transaction, one line per receiver. | I | High | WIP |
| `PRL-011` | The shares of all receivers plus withholding tax **MUST** equal the total commission for every amount. | P | High | WIP |
| `PRL-012` | If a movement is reversed, then its commission **MUST** be taken back as the plan states. If the receiver's balance is too low, the rest is deducted from later commission. | I, P | High | WIP |
| `PRL-013` | The plan **MUST** be able to exclude movements that look split to earn more commission: several movements of the same pair within a period count as one for the band. | U, I | High | WIP |

### 5.3 Exchange

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `PRL-020` | A rate given in a quote **MUST** stay fixed until the quote expires and **MUST** show the rate, the margin or fee in money, and the amount received. | U, E | High | WIP |
| `PRL-021` | If the newest rate of a pair is older than `pricing.rateMaxAge`, or differs from the previous one by more than `pricing.rateMaxJump`, then quotes in this pair **MUST** be refused with `WLT-1205` until staff confirm or a normal rate arrives. | F, U | High | WIP |
| `PRL-022` | An inverse rate **MUST** be calculated from the same mid rate, so that changing money forth and back never gives a gain. | P | High | WIP |
| `PRL-023` | The open position per currency **MUST** be shown to staff and **MUST** raise an alert above `pricing.positionLimit`. | I | Medium | WIP |

### 5.4 Limits

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `PRL-030` | Every limit whose conditions match **MUST** be applied; the strictest decides. | U, P | High | WIP |
| `PRL-031` | A limit of the institution, a product or a customer **MUST NOT** be less strict than the country pack. A configuration that tries it **MUST** be refused. | U | High | WIP |
| `PRL-032` | The amount **MUST** be reserved in every counter when the movement is authorised, and **MUST** be confirmed or given back in the same transaction as the final state. | I, F | High | WIP |
| `PRL-033` | When many movements of one person run at the same time, the sum of accepted movements **MUST NOT** exceed any limit. | P, I | High | WIP |
| `PRL-034` | Limits on the balance **MUST** be checked for the receiver before money is credited. The sender learns only that the receiver cannot receive this amount. | I, S | High | WIP |
| `PRL-035` | A movement in another currency **MUST** count with the reference rate of the business day. | U | Medium | WIP |
| `PRL-036` | A returned or reversed movement **MUST** free the counter of its period if that period is still running, unless the limit says otherwise. | U | Medium | WIP |
| `PRL-037` | If a limit refuses, then the answer **MUST** name the limit, the amount still possible, and the time from which more is possible. | C, E | Medium | WIP |
| `PRL-038` | The reduced limits for a new device, after recovery, for USSD, for the assurance level `AL1` and for a young account **MUST** be ordinary limits with conditions, not special code. | U | High | WIP |
| `PRL-039` | A principal **MUST** be able to ask what is still possible, for each group of movements and period. | C | Low | WIP |
| `PRL-054` | A limit **MUST** be able to hold for hours of the day at the place of the customer (`limits.windows`), and where the pack allows it the customer **MUST** be able to choose the hours. A wider choice **MUST** act only after `devices.limitRaiseDelayMinimum`. | U, P | High | WIP |

### 5.5 Own limits of customers

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `PRL-040` | A customer **MUST** be able to set lower limits per movement and per day, for all payments or for a group, valid at once. | E | Medium | WIP |
| `PRL-041` | A higher own limit **MUST** need an approval and start only after `pricing.limitRaiseDelay`. The customer **MUST** be informed on every registered channel when it is asked for and when it starts. | I, E | High | WIP |
| `PRL-042` | A recovery, a new device or a report of fraud **MUST** cancel every waiting increase. | I | High | WIP |
| `PRL-043` | Staff **MUST** be able to grant a higher limit to one customer for a set time, with a reason and a second person, never above the country pack. | I, S | High | WIP |

### 5.6 Changing rules

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `PRL-050` | Before a version can become `checked`, it **MUST** pass a trial run over the movements of the last 30 days, or over the reference data if there are fewer, and show: number of movements affected, change in income and commission, and new refusals. | I | Medium | WIP |
| `PRL-051` | The module **MUST** calculate only with versions that `config` reports as active, and **MUST** switch from one version to the next at the exact time of activation. A quote made before keeps its version. | I, F | High | WIP |
| `PRL-052` | Where the country pack asks for notice of fee increases, the start date **MUST** respect it, and customers **MUST** be informed before it. | U, E | High | WIP |
| `PRL-053` | Going back to an earlier version **MUST** be a new version with the old content. | U | Medium | WIP |

## 6. Operations

| Operation | Caller | Purpose | Approval |
|---|---|---|---|
| `pricing.Calculate` | `system` | Charges, tax, commission, rate for a planned movement | `none` |
| `pricing.CheckLimits`, `ReserveLimits`, `ConfirmLimits`, `ReleaseLimits` | `system` | Limits along the life of a movement | `none` |
| `pricing.BookCommission`, `TakeBackCommission` | `system` (`movement`) | Commission lines of a completed movement, and their return, in the transaction of the movement | `none` |
| `pricing.ReturnLimits` | `system` (`movement`) | Counters are freed for a movement that was reversed or returned as a whole | `none` |
| `pricing.GetRemainingLimits` | `customer`, `agent`, `merchant`, `business`, `staff` | What is still possible | `session`, `permission` |
| `pricing.GetFeeList`, `GetRates` | `public` | Public fees and rates | `none` |
| `pricing.SetOwnLimit`, `CancelLimitRaise` | `customer` | Own limits | `approve` |
| `pricing.TrialRules` | `staff` | Trial run of a draft; the result goes to `config.PutTrial` with the content hash and is shown to the approver. Drafts, approval and activation are operations of `config` | `permission` |
| `pricing.GrantTemporaryLimit` | `staff` | Exception for one customer | `four-eyes+reason` |
| `pricing.ListRates` | `staff` | Rates with source, age, margin and history; rates that wait for a confirmation; the open position of each currency (`PRL-023`) | `permission` |
| `pricing.ConfirmRate`, `EnterRate` | `staff` | Handle rates by hand | `four-eyes` |

## 7. Events

| Event | When | Content |
|---|---|---|
| `pricing.limitReached` | A limit refused or raised the approval level | Limit code, scope kind, movement type |
| `pricing.ownLimitChanged` | A customer's limit changed or a raise was asked for | Party ID, group, start time |
| `pricing.rateSuspended`, `pricing.rateResumed` | A pair was stopped or restored | Pair, reason |

## 8. Errors

| Code | Reason | When | Customer sees |
|---|---|---|---|
| `WLT-1200` | `LIMIT_PER_PAYMENT` | Above the maximum for one payment | The largest amount per payment |
| `WLT-1201` | `LIMIT_PERIOD_AMOUNT` | The sum of the period is reached | What is still possible, and when the limit resets |
| `WLT-1202` | `LIMIT_PERIOD_COUNT` | The number of the period is reached | The number, and when it resets |
| `WLT-1203` | `BALANCE_LIMIT` | The own balance would become too high | The largest balance, and how to raise the level |
| `WLT-1204` | `RECEIVER_LIMIT` | The receiver's balance or period limit | This receiver cannot receive this amount |
| `WLT-1205` | `RATE_NOT_AVAILABLE` | No usable rate | Exchange is not possible at the moment |
| `WLT-1207` | `NO_FEE_RULE` | No rule applies; found by a check, alerted | This payment is not possible at the moment |
| `WLT-1208` | `OWN_LIMIT` | The customer's own limit is reached | The own limit, with a link to change it |
| `WLT-1209` | `RAISE_WAITING` | A higher own limit has not started yet | The time from which it applies |
| `WLT-1210` | `RULE_SET_INVALID` | Gap, overlap, or less strict than the country pack | — (staff) |
| `WLT-1211` | `BELOW_MINIMUM` | Below the smallest amount of one payment | The smallest amount per payment |

## 9. Settings

| Key | Default | Bounds | Set by | Change |
|---|---|---|---|---|
| `pricing.limitRaiseDelay` | 4 h; a country pack may set 0 where its law gives a raise effect at once | country value – 72 h | Country, Institution | Four-eyes |
| `pricing.rateMaxAge` | 15 min | 1 min–24 h | Institution, by pair | Live |
| `pricing.rateMaxJump` | 5% | 0.5–50% | Institution, by pair | Four-eyes |
| `pricing.positionLimit` | none | any | Institution, by currency | Four-eyes |
| `pricing.weekStart` | monday | monday–sunday | Institution | Four-eyes |
| `pricing.feeNotice` | country value | country minimum – 90 d | Country | Four-eyes |

## 10. Permissions

| Permission | Allows | Operations |
|---|---|---|
| `wallet.pricing.view` | Read rules, versions, trial results, counters | `pricing.GetRemainingLimits`, `ListRates` |
| `wallet.pricing.edit` | Prepare drafts of these kinds and trial runs | `pricing.TrialRules`; drafts of `limits`, `fees`, `commission`, `rates` |
| `wallet.pricing.approve` | Approve versions of these kinds | Signs `pricing.EnterRate`, `ConfirmRate`; signs `config.Submit` and `config.Activate` for the kinds `limits`, `fees`, `commission`, `rates` |
| `wallet.pricing.rates` | Confirm or enter rates | `pricing.EnterRate`, `ConfirmRate` |
| `wallet.pricing.exception` | Prepare or approve a temporary limit | `pricing.GrantTemporaryLimit` |

## 11. App pages

| Plugin / page | Purpose | Guard | Special states |
|---|---|---|---|
| `security` / `limits` | See remaining limits; lower or raise own limits | signed in, `approve` to raise | Raise waiting with start time and cancel button |
| `starter` / `fees` | Public list of fees and rates | none | Rates suspended |

## 12. Portal pages

Fee schedules, commission plans, limits, trial runs, rates and positions: [operations portal](../ui/operations-portal.md).

## 13. Acceptance examples

| ID | Given | When | Then |
|---|---|---|---|
| `PRL-001/a` | Bands 0–1,000 and 1,001–5,000 with whole birr, while ETB has cents | The schedule is checked | Refused; the example is ETB 1,000.50 |
| `PRL-004/a` | A fee of ETB 10.00 and a tax of 15% on fees | A transfer of ETB 200.00 completes | Total ETB 211.50; the journal has separate lines of 200.00, 10.00 and 1.50 |
| `PRL-011/a` | Commission of 7 minor units shared 50/30/20 | It is booked | The parts are 4, 2 and 1 |
| `PRL-012/a` | An agent earned 5.00 on a cash-in that is reversed; the commission account holds 3.00 | The reversal completes | 3.00 is taken back, 2.00 is deducted from the next commission |
| `PRL-021/a` | A pair at 57.10 with a maximum jump of 5% | A rate of 5.71 arrives | Quotes are refused, staff are alerted, the wrong rate is never used |
| `PRL-033/a` | A daily limit of 5,000 with 4,000 used | Ten transfers of 400 arrive at the same moment | Two succeed, eight are refused with `WLT-1201` |
| `PRL-037/a` | 4,800 of 5,000 used today | A transfer of 500 is quoted | `WLT-1201` with 200 possible now and the time of the reset |
| `PRL-041/a` | An own limit of 1,000 | The customer raises it to 5,000 and tries to send 3,000 at once | The payment is refused with `WLT-1209`; after the delay it works |
| `PRL-042/a` | A raise is waiting | The person signs in on a new phone after recovery | The raise is cancelled and a message is sent |

## 14. Decisions taken here

| Decision | Reason | How to change it |
|---|---|---|
| Limits, fees and commission are data with conditions, not expressions | They can be checked for gaps and contradictions, explained to staff, and edited in the portal | [ADR W-0008](../adr/w-0008-structured-rules.md) |
| The delay for raising own limits is 4 hours by default | The EU payment rules approved in December 2026 use this value; it protects customers under pressure from a fraudster | `pricing.limitRaiseDelay` |
| Rules use the life cycle of configuration | One way to draft, approve, date and undo every rule | [ADR W-0008](../adr/w-0008-structured-rules.md) |
| A quote does not reserve a limit | Otherwise open quotes would block other payments | — |
| Two changes of an own limit at once leave the lower value in force; a higher one that waits beside it can be cancelled | The stricter reading of a race | — |
| Hours that are longer hold at once, shorter ones wait | The stricter reading of "a wider choice" in `PRL-054` | — |
| Notice of a fee increase is the longest of all served places, in days of 24 hours, counted from when customers can be informed | The stricter reading of `PRL-052` for a schedule that serves several places | A notice per place in the schedule |
| A rise for the notice is every new or higher charge that a customer pays, also where the total does not rise, fewer free movements, and a higher exchange margin | The stricter reading of `PRL-052` | — |
| A grant of staff is of two people other than the customer; the newest running grant of a limit holds | One exception per limit, never two added up | — |
| A rate entered or confirmed by two people also lifts a suspension; one person can suspend | Refusing needs less than allowing | — |
| A movement that is given back in part keeps counting for its pair | Never more commission after a partial return | — |
| A counter is changed only by the functions of its owner: triggers refuse every other change, because a module role cannot have rights on single columns | The rule that protects money stands in the database | a change of the kit |
| A trial runs over the reference data where the history is shorter than 30 days; a missing fact fails the whole trial | A trial that skips a movement proves nothing | — |
| Reading fee, limit, rate and commission documents into rules is not built: the owner hook of `configuration` is ready, and without an owner these kinds cannot be drafted | The format of the documents is not defined yet | — |
| A price document is read strictly: unknown field, fraction, negative amount or unknown word refuses it; `when` is a list of tests `{fact, in or notIn}` or `{fact, from, to}` that all hold; the document name is its `code` | A rule that is read differently than written moves money | Format of §2 |
| Taxes stay in the country packs, not in `fees` documents; a `limits` document states only limits of the owners `institution` and `product` | One source for what the law sets | §2.1, §2.4 |
| A tax of a pack is booked to account `2500` of the ledger, owner `tax`, sub-account by the `name` in `taxes.list`; a name without an entry is no tax | One account per tax (ledger.md) | `taxes.list` |
| `level<N>.balanceMax` counts the receiving wallet after every type that credits it; `paymentMax`, `dayMax`, `monthMax` every type that debits the customer, on every channel; `p2pDayMax` customer to customer; `merchantDayMax` to a merchant; `cashIn*`, `cashOut*` cash at an agent, branch or machine; `bill*` to a biller; `contactless*` the channel contactless; `ussdDayMax` every debit on ussd. The table of types is `counted.rs`; a type that no special row names counts in the general ones only | The keys name no types | `limits.*` |
| `none` is no limit; an absent key is a limit of 0 in each currency in which money moves; a pack that cannot be read gives no rules | Stricter reading | `limits.*` |
| Notice (`PRL-052`) is computed for `fees` only; whether a higher exchange margin is a fee increase is open | The requirement names fee increases | - |
| Without products, packs, calendar or movements from the host the owner gives no word, and the version stays unchecked | Unknown is refused | - |
