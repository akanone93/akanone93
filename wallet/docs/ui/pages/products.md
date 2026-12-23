# Pages: Cards, Loans, Savings, Billers

Common behaviour, meaning of the rows and navigation: [operations portal](../operations-portal.md). Rules behind the pages: [cards](../../modules/cards.md), [lending](../../modules/lending.md), [savings](../../modules/savings.md), [payments](../../modules/payments.md), [transfers](../../modules/transfers.md).

The pages of one customer's product open from the customer view (OP-11) or from an item of a queue. Opened in another way they ask for the reason first.

### OP-60 Cards

`/cards` · Overview · `wallet.card.view`

| | |
|---|---|
| Reads | `connector.GetHealth` with `wallet.connector.view`, `report.GetFigures` with `wallet.report.figures`, `support.ListCases` |
| Shows | Approvals per minute against the usual band; refusals by reason in words as `Funnel`; share decided by the processor while the system was away, which is 0 as delivered; cards by state and product; deliveries that are late; card disputes with their deadline at the scheme |
| Actions | "Pause the processor" leads to OP-124; "Disputes" opens OP-76 with the filter for cards |
| Rules | There is no list of cards. A single card is found through its holder |

### OP-61 Card

`/cards/:id` · Record · `wallet.card.view`

| | |
|---|---|
| Reads | `card.Get`, `card.ListAuthorisations`, `card.ListTokens`, `connector.ListCalls` with `wallet.connector.view` |
| Shows | The card as the holder sees it, with last four digits only; `StateTrack` with production and delivery; controls and limits, each with who set it; approvals as a table with merchant, country, decision and reason in words; held amounts as part of `BalanceBar`; phone wallets with the card; open debts; card before and after |
| Actions | "Block" `card.Block` (`S0`); "Unblock" `card.Unblock` (`S2`); "Replace" `card.Replace` (`S1`); "Cancel" `card.Cancel` (`S1`); "Remove from the phone wallet" `card.RemoveToken` (`S1`); "Allow activation again" `card.ReleaseActivation` (`S1`) |
| Rules | A refusal is explained in a sentence that support can read aloud: "Refused because the card is closed for payments abroad. The holder can open it in the app". Number, expiry date and security code do not exist on any page |
| Faults | If the processor has not confirmed a change, the control shows "Waits for the processor since 12 s" |

### OP-62 Loan applications

`/loans/applications` · List · `wallet.lending.view`

| | |
|---|---|
| Reads | `lending.ListApplications` |
| Filters | State, product, channel, amount band, deadline, "decided by the rule" |
| Columns | Masked name, product, amount, term, state, reason codes in words, deadline |
| Shows | `Funnel` from started to paid out for the filter, with the main reason of loss at each step |
| Actions | Opens OP-63 |

### OP-63 Loan application

`/loans/applications/:id` · Record · `wallet.lending.view`

| | |
|---|---|
| Reads | `lending.GetApplication` |
| Shows | On one page (`LND-110`): request; result of the rule with each input, its source and age as `Explain`; income and spending as the bank knows them, as `Waterfall` of a month; what is owed elsewhere; documents; guarantor; earlier applications; schedule of the offer with total cost and yearly cost |
| Decisions | "Offer", "Refuse", "Ask for documents": `lending.DecideApplication` (`S1`, `S2`) |
| Rules | The page shows what the applicant will read, also for a refusal. Origin, religion, place of birth and similar facts are not among the inputs and not on the page. A changed amount computes the affordable instalment at once |

### OP-64 Loan

`/loans/:id` · Record · `wallet.lending.view`

| | |
|---|---|
| Reads | `lending.GetLoan`, `support.ListCases` |
| Shows | What is owed today in one figure with its parts; schedule as a calendar with paid, due and late instalments; allocation of each payment to costs, penalty, interest and principal; contract and offer; permission for automatic payment; guarantee; entries at the credit bureau; contacts |
| Actions | "Stop penalties" `lending.StopPenalty` (`S1`); "Record a contact" `lending.RecordContact` (`S1`); "Offer other terms" `lending.DecideHardship` (`S2`); "Write off" `lending.WriteOff` (`S2`, `S3`); "This loan was a fraud" `lending.ConfirmFraud` (`S2`); "Decide the objection to the bureau entry" `lending.DecideDispute` (`S1`) |
| Rules | Other terms are compared side by side: instalment, end, total cost, now and then. A write-off shows its effect on the books and that the claim itself may remain |

### OP-65 Loans and arrears

`/loans` · List · `wallet.lending.view`

| | |
|---|---|
| Reads | `lending.ListLoans`, `lending.GetAllowance`, `report.GetFigures` with `wallet.report.figures` |
| Shows | Head: money lent by class of arrears as `ShareBar`, movement between the classes since the month before, allowance with its change since the last run |
| Filters | Product, class of arrears, days late, hardship running, contact due, state |
| Columns | Masked name, product, owed, late since, last contact and its result, next step |
| Actions | Opens OP-64; "Next contact" gives one loan after the other in the order of the plan; "Book the allowance" `lending.ReleaseAllowance` (`S2`) with `wallet.lending.writeoff`, when a large change waits (`LND-081`) |
| Rules | Outside `lending.reminderWindow` no telephone number can be opened for a contact, and the page says when it is possible again (`LND-085`) |

### OP-66 Savings and insurance

`/savings` · Overview · `wallet.savings.view`

| | |
|---|---|
| Reads | `savings.ListDepositTerms`, `savings.ListInsuranceProducts`, `savings.QuotePolicy`, `report.GetFigures` with `wallet.report.figures` |
| Shows | Money in goals, deposits and groups by product; deposits that end in the next 30 days as `CalendarHeat`; interest owed and paid; terms in force with their version; insurers with open claims and their answer time |
| Actions | "Change the terms" leads to the document in OP-109 with `wallet.savings.terms` |

### OP-67 Goal, deposit or policy

`/savings/goals/:id`, `/savings/deposits/:id`, `/savings/policies/:id` · Record · `wallet.savings.view`

| | |
|---|---|
| Reads | `savings.GetGoal`, `savings.ListGoals`, `savings.GetInterestStatement`, `savings.GetDeposit`, `savings.ListDeposits`, `savings.ListPolicies`, `savings.GetClaim` |
| Shows | Goal: way to the target, rules with their next run, lock. Deposit: term as a line from opening to end, rate, certificate code. Policy: cover period, premiums, claims with `StateTrack`. For goals and deposits the interest day by day: balance, rate, share of the day, tax |
| Rules | The interest page can be read aloud: each line is a sentence on request. The name that the customer gave to a goal is masked like a note |

### OP-68 Group

`/groups`, `/groups/:id` · Record · `wallet.savings.view`

| | |
|---|---|
| Reads | `savings.ListGroups`, `savings.GetGroup`, `savings.ListGroupEntries` |
| Shows | Kind and rules in words; ring of the members in their order with who has paid and who receives next; entries; payouts with the decisions of the members; proof of the draw: seal before, number after |
| Actions | "Stop payouts" `savings.FreezeGroup` (`S0`), "Allow again" `savings.UnfreezeGroup` (`S2`) with `wallet.savings.freeze`; "Pay the share of a deceased member" `savings.ReleaseDeceasedShare` (`S2`, `S3`) with `wallet.savings.estate` |
| Rules | Names of members are masked. The page says that staff cannot change the order, the rules or a decision of the group |

### OP-69 Details of a transfer

`/movements/:id/transfer` · Record · `wallet.transfer.view`

| | |
|---|---|
| Reads | `transfer.ListEvidence` with `wallet.transfer.evidence`, `transfer.GetRemittance`, `transfer.ListRecalls` |
| Shows | Name check: name typed, name returned, result, choice of the sender with time and the sentence that was shown; transfer abroad: corridor, method, state at the partner, pick-up code masked; recall: question, answer, time left |
| Actions | "Ask the partner to cancel" `transfer.CancelRemittance` (`S1`) with `wallet.transfer.manage` |
| Rules | The evidence opens with a reason, because it contains the name of a third person. A pick-up code is never opened for staff |

### OP-70 Billers

`/billers` · List · `wallet.payment.view`

| | |
|---|---|
| Reads | `payment.ListBillers`, `payment.GetBillerStatistics` |
| Filters | State, category, region, connector, missing tokens |
| Columns | Name with logo, category, state with reason and since when, success rate, time to confirmation, open amounts, version of the catalogue |
| Actions | Opens OP-71 |

### OP-71 Biller

`/billers/:id` · Record · `wallet.payment.view`

| | |
|---|---|
| Reads | `payment.ListBillers`, `payment.ListProducts`, `payment.GetBillerStatistics`, `connector.GetHealth` with `wallet.connector.view` |
| Shows | `MinuteStrip` of 24 h; success and time as `BandChart`; missing tokens with their age; fields that a customer fills in, with the example picture, as the app and USSD show them; products and prices; difference to the catalogue before |
| Actions | "Mark as disturbed", "Stop", "Open again" `payment.SetBillerState` (`S0`) with `wallet.payment.biller`, with the text that customers will read |
| Rules | "Stop" shows how many automatic payments fall into the next 24 h and what happens to them |
