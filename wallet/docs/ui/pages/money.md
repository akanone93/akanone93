# Pages: Money

Common behaviour, meaning of the rows and navigation: [operations portal](../operations-portal.md). Rules behind the pages: [movement](../../modules/movement.md), [ledger](../../modules/ledger.md), [wallets](../../modules/wallets.md), [settlement](../../modules/settlement.md), [operations](../../modules/operations.md) §5.5.

On every page of this file, light means that the money is proven, and hatching means that it has not finished moving ([extensions](../portal-ui-extensions.md) §2). An amount without a proof is never drawn as if it had one.

### OP-32 Movements

`/movements` · List · `wallet.movement.view`

| | |
|---|---|
| Reads | `movement.List`, `movement.GetByReference` |
| Shows | Head with `BandChart` of payments per minute and success rate of the filtered types for the last 24 h |
| Filters | One exact value of `MOV-092` (reference, network reference, structured reference, quote ID) or a combination of type, state, outcome, amount range, time range, route, reason, channel |
| Columns | Reference, time, type in words, amount, state, outcome, route, reason; source and destination only as kind ("Wallet → bank") |
| Actions | Opens OP-33; "Export" OP-106 |
| Rules | The list names no person. A party or an endpoint as filter comes only from an open customer view (OP-11), so that nobody lists the payments of a person without a reason |
| Phone | Two lines for each row: amount with state, then type with time |

### OP-33 Movement

`/movements/:id` · Record · `wallet.movement.view`

| | |
|---|---|
| Reads | `movement.Get`, `guard.GetPermit` with `wallet.guard.view`, `connector.ListCalls` with `wallet.connector.view`, `ledger.GetJournal` with `wallet.ledger.view`, `risk.ListCases` |
| Shows | Answer first: one sentence that says what happened, where the money is now, and what happens next. Then `MoneyPath` with a step for each part that acted; `ProofStrip` with confirmation, instruction, permit or refusal, gate, bank or network, verdict of the watch (`MOV-095`); amounts with charges, tax, rate and commission; `Journal` with one tab for each posting; links to parent, returns, refunds, container; history with time and key thumbprint |
| Actions | "Cancel" `movement.Cancel` (`S1`) while nothing has been sent; "Settle the outcome" `movement.Resolve` (`S2`, `S3`); "Reverse" `movement.Reverse` (`S2`, `S3`); "Open the case", "Open the customer" with a reason |
| Rules | "Settle the outcome" is offered only when the outcome is `unknown` and the waiting time of the route has passed. The page then asks for the evidence first and shows the calls with their answers beside it; it never proposes an answer. "Reverse" shows the balances of both sides after the act and says when a return or refund is the right way |
| Faults | A missing proof is a dashed step with "Not there" and the time since when. "Not yet proven" by the watch is not an error in the first minutes; after `watch.proofWait` it is amber |
| Phone | `MoneyPath` turns by 90 degrees. Journal lines keep debit and credit in one column with their sign in words |

### OP-34 Adjustments

`/adjustments` · List · `wallet.ops.adjust.prepare` or `wallet.ops.adjust.approve`

| | |
|---|---|
| Reads | `ops.ListAdjustments` |
| Filters | State, reason code, pair of accounts, period, "waits for me" |
| Columns | Amount, pair in words ("Compensation → customer"), reason, case, signatures as `Quorum`, state, ends at |
| Shows | Sum by reason and month as bars, so that a growing reason is seen |
| Actions | Opens OP-35; "New" OP-36 |

### OP-35 Adjustment

`/adjustments/:id` · Change · `wallet.ops.adjust.prepare`, `wallet.ops.adjust.approve` or `wallet.ops.adjust.approve_high`

| | |
|---|---|
| Reads | `ops.GetAdjustment`, `staff.GetChange` |
| Shows | Subject movement, evidence, reason, `Quorum` with two or three places. Then the field for the own entry of the amount. After it is equal: the journal that will be posted, the balances before and after, and what remains for the customer |
| Decisions | "Compare" `ops.EnterAmount`; "Sign" `ops.ApproveAdjustment` (`S2`, `S3`); "Refuse" `ops.RejectAdjustment`; "Withdraw" `ops.WithdrawAdjustment` for the person who prepared it |
| Rules | The person who signs takes the amount from the evidence, not from the proposal: `Rekey` compares it at the server, and until then the page does not have it (`OPS-069`, `UIX-039`). The person who prepared it sees everything. A posted adjustment is corrected only with "Reverse" on OP-33 |
| Faults | `WLT-2520`: "The amount in the evidence and in the proposal differ. Another person must decide". `WLT-2513` at signing: "The balance has changed since it was prepared", with both values |

### OP-36 New adjustment

`/adjustments/new` · Steps · `wallet.ops.adjust.prepare`

| | |
|---|---|
| Reads | `movement.Get`, `wallet.GetBalance` |
| Steps | What went wrong: case and movement; the better way, if there is one; kind of correction from the permitted pairs in words; amount; preview of the journal; reason and evidence; "Send for signatures" `ops.PrepareAdjustment` (`S2`, `S3`) |
| Rules | The second step answers `WLT-2514` before anything is typed: if a return, a refund or a reversal fits, then the page leads there. Accounts are chosen by their meaning, never typed as a number |

### OP-41 Ledger

`/ledger` · List · `wallet.ledger.view`

| | |
|---|---|
| Reads | `ledger.ListAccounts`, `ledger.GetBalances`, `ledger.GetBalanceAt` |
| Shows | `AsOfBar` (now, or the end of an earlier business day); sum of all accounts for each currency, which must be zero, as the first line; `AccountTree` by code with booked, held and available balance; change since the day before |
| Filters | Class, code, currency, state, owner kind, "moved today" |
| Actions | Opens OP-42; "Compare two days" shows the difference of each code as a `Waterfall` |
| Rules | An account that a proof has blocked stands at the top with its reason. The names of customers never appear; customer accounts are shown as sums for each code and opened one by one only from a customer view or a difference |

### OP-42 Account

`/ledger/accounts/:id` · Record · `wallet.ledger.view`

| | |
|---|---|
| Reads | `ledger.GetBalance`, `ledger.GetBalanceAt`, `ledger.ListLines` |
| Shows | `BalanceBar` with booked, held and available; `BandChart` of the closing balance for 90 days; lines with running balance, movement, date of booking and value; policy of the account in words |
| Filters | Period, side, amount range, type of movement |
| Actions | Each line opens OP-43; "Prove this account" `ledger.RunProof` (`S0`) with `wallet.ledger.prove` |

### OP-43 Journal

`/ledger/journals/:id` · Record · `wallet.ledger.view`

| | |
|---|---|
| Reads | `ledger.GetJournal` |
| Shows | `Journal` in the form of a T-account and as a list, both with their sums; movement and reason; rule version that made it; place in the chain: number, digest, block with its root and the second place that confirmed it |
| Rules | There is no action. A wrong journal is answered by another journal, and the page names it if it exists |

### OP-44 Days and proofs

`/ledger/days`, `/ledger/days/:date` · Record · `wallet.ledger.view`

| | |
|---|---|
| Reads | `ledger.ListDays`, `ledger.GetDay`, `ledger.GetProof` |
| Shows | Calendar of 13 months with one square for each day: proven, open, difference. For one day: `DayRail` from opening to closing; steps of the closing with time and duration; the checks of the proof, each as a sentence with its numbers; exports with their receipt |
| Actions | "Prove now" `ledger.RunProof` (`S0`); "Export the day" `ledger.ExportDay` with `wallet.ledger.export` |
| Rules | The page shows the proof of the ledger itself. The independent comparison of the watch stands only in the safety console (SC-05), because this portal cannot reach the watch. A difference is shown with account, amount and first journal after which it exists. The page offers "Prepare a repair", which opens OP-36 with the reason `proof_repair` and the proof as evidence |

### OP-45 Batches

`/settlement/batches` · List · `wallet.settlement.view`

| | |
|---|---|
| Reads | `settlement.ListBatches` |
| Filters | State, kind of counterparty, currency, business date, warning, "waits for signatures" |
| Columns | Counterparty, period, lines, gross, deductions as one figure with its parts on hover, payout, state, warning in words |
| Shows | Head: sum that goes out today by destination, and how much of it still needs a signature |
| Actions | "Sign the selected ones" `settlement.ApproveBatch` (`S2`, `S3`): the sheet names number, total and the largest three; opens OP-46 |
| Rules | A selection contains only batches with the same class. A batch with a warning is never selected by "Select all" |

### OP-46 Batch

`/settlement/batches/:id` · Record · `wallet.settlement.view`

| | |
|---|---|
| Reads | `settlement.GetBatch` |
| Shows | `Waterfall` from gross to payout: fees, taxes, refunds, chargebacks, reserve kept and released, debt, carried amounts; warnings with the figure that caused them; destination with its age in the register of the guard; lines; the payout as a small `MoneyPath` |
| Actions | "Sign", "Carry to the next one" `settlement.ApproveBatch` (`S2`, `S3`); "Hold" `settlement.HoldBatch` (`S0`); "Pay now" `settlement.PayOutNow` (`S2`, `S3`); "Export" `settlement.ExportBatch` |
| Rules | A destination younger than its waiting time is marked, with who registered it |

### OP-47 Positions

`/settlement/positions`, `/settlement/positions/:counterparty` · Record · `wallet.settlement.view`

| | |
|---|---|
| Reads | `settlement.ListPositions`, `settlement.GetPosition` |
| Shows | One row for each counterparty: owed to us, owed by us, in flight (hatched), exposure as `CapBar` against the cap, state. On opening: course of the day against the cap, money paid in advance, next supply with its proposal, statement of the last settlement |
| Actions | "Prepare a payment" `settlement.PayCounterparty` (`S3`): net payment, supply, money in advance, cost, withdrawal of income, booking of the day |
| Rules | A proposal shows how its amount was calculated with `Explain`. At `cut_off` the page says which services are closed for customers because of it |

### OP-48 Wallet

`/wallets/:id` · Record · `wallet.wallet.view`

| | |
|---|---|
| Reads | `wallet.Get`, `wallet.GetBalance`, `wallet.ListEntries` |
| Shows | `BalanceBar` with each hold and its reason; state and `StateTrack`; restrictions with source, side, reason, order number and review date; holders with their right; evidence of the opening; in connected mode the balance of the bank with its time |
| Actions | "Block" `wallet.SetRestriction` (`S0`); "Lift" `wallet.LiftRestriction` (`S2`) with `wallet.wallet.release`, only for a restriction of the own source; "Close" `wallet.Close` (`S2`) |
| Rules | Opened from a customer view, a batch or a difference; otherwise the page asks for the reason first. For a restriction by order the page never offers a message to the customer that names the order |

### OP-49 Safeguarding

`/safeguarding`, `/safeguarding/:date` · Record · `wallet.wallet.view`

| | |
|---|---|
| Reads | `wallet.GetSafeguarding`, `ledger.GetProof` |
| Shows | The result as a sentence: "All customer money is covered. Own money: ETB 100,000.00". Then the calculation of [wallets](../../modules/wallets.md) §4.3 as a `Waterfall` from the statements to the own money; each bank account with statement, ledger and difference; the items that explain the difference; calendar of the results |
| Actions | "Check now" `wallet.RunSafeguarding` (`S1`); "Prepare the movement of money between bank accounts" `settlement.PayCounterparty` (`S3`) |
| Rules | `short`, `differs` and `incomplete` have own colours and own words; `incomplete` is never shown as good or bad |

### OP-50 Statements

`/settlement/statements`, `/settlement/statements/:id` · List · `wallet.settlement.view`

| | |
|---|---|
| Reads | `settlement.ListStatements`, `settlement.GetStatement` |
| Shows | `CalendarHeat` with sources as rows and days as columns: arrived, late, corrected, missing. On opening: balances, lines with result, digest of the file, whether the watch received the second delivery |
| Actions | "Fetch now" and "Bring by hand" `settlement.ImportStatement` (`S3`); the file is read in the page first and shown with number of lines and both balances |
| Rules | A corrected statement shows its difference to the version before. A statement by hand is marked as such for ever |

### OP-51 Comparison

`/settlement/comparisons`, `/settlement/comparisons/:source/:day` · Record · `wallet.settlement.view`

| | |
|---|---|
| Reads | `settlement.StartReconciliation`, `settlement.GetReconciliation`, `settlement.GetStatement`, `settlement.ListExceptions` |
| Shows | Bar from "matched by key" over the other rules to "open", in numbers and money; sentence with the result; three columns of `MatchTable`: movement, ledger, outside; lines still open first; booking of the day with its signatures |
| Actions | "Continue the run" `settlement.StartReconciliation` (`S1`); "Match these two" `settlement.ResolveException` (`S2`, `S3`); "Book the day" `settlement.PayCounterparty` (`S3`) |
| Rules | A match by a person shows the difference in amount, date and reference before it is signed |

### OP-52 Differences

`/settlement/differences`, `/settlement/differences/:id` · List · `wallet.settlement.view`

| | |
|---|---|
| Reads | `settlement.ListExceptions`, `settlement.GetException` |
| Filters | Kind in words, age, counterparty, "a customer was charged", resolution |
| Columns | What was found as a sentence, amount, age against `due_at`, counterparty, customer concerned (yes or no), who works on it |
| Shows | On opening: the three sides next to each other, `TraceLanes` of both systems, similar cases of the last 90 days with their resolution |
| Actions | Resolutions that [settlement](../../modules/settlement.md) §15.2 allows for this kind: `settlement.ResolveException` (`S2`, `S3`). Work on them goes through the queue `reconciliation` (OP-03) |
| Rules | Cases in which a customer was charged come first. Writing off is the last choice in the list and always needs a text |

### OP-53 Payout destinations

`/settlement/destinations` · List · `wallet.guard.destination`

| | |
|---|---|
| Reads | `guard.ListDestinations` |
| Filters | Owner kind, state, waiting time runs, used in the last 30 days |
| Columns | Masked account, owner, who brought the evidence, since when, usable from, state |
| Actions | "New destination of the institution" `guard.RegisterDestination` (`S3`); "End" `guard.EndDestination` (`S1`), also while it waits |
| Rules | The full account number is typed twice and compared with the document. A destination of a merchant or agent can be read here, not made: it needs the confirmation of its owner |

### OP-54 Unclaimed money

`/unclaimed`, `/unclaimed/:id` · List · `wallet.wallet.estate`

| | |
|---|---|
| Reads | `wallet.ListUnclaimed`, `wallet.GetUnclaimed` |
| Filters | State, cause, amount band, handed over within 90 days |
| Columns | Amount, cause, since when, messages sent, day of the hand-over, state |
| Shows | Balance of account `2600` against the sum of the items; next list for the authority |
| Actions | "Decide a claim" `wallet.DecideClaim` (`S2`, `S3`); "Sign the list" `wallet.ReleaseHandOver` (`S2`, `S3`) |

### OP-55 Estate

`/estates/:id` · Steps · `wallet.wallet.estate`

| | |
|---|---|
| Reads | `wallet.GetEstate`, `party.ListCases`, `savings.ListPolicies` |
| Steps | Proof of death; holdings of the person on one page: wallets, savings, group shares, policies, loans, open payments; heirs with documents and shares that add up to the whole; preview of all payments; signature `wallet.ReleaseEstate` (`S2`, `S3`) |
| Rules | The page can be left at each step and shows who did which step. It uses plain words, because it is often read together with the family in a branch |

### OP-56 Rates

`/rates` · List · `wallet.pricing.view`

| | |
|---|---|
| Reads | `pricing.ListRates` |
| Columns | Pair, rate, source, age against `pricing.rateMaxAge`, change since the day before, margin, state |
| Shows | On opening: `BandChart` of 90 days with the permitted jump as band; both directions with the amount that a customer would receive for 1,000 |
| Actions | "Confirm" `pricing.ConfirmRate` (`S2`, `S4`), "Enter" `pricing.EnterRate` (`S2`, `S4`) with `wallet.pricing.rates` |
| Rules | A rate that was refused for its jump is shown beside the last valid one, with the factor between them, so that a slipped decimal point is seen at once |
