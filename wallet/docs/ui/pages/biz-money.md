# Pages: Accounts, Statements, Loans

Common behaviour, meaning of the rows and navigation: [business portal](../business-portal.md). Rules behind the pages: [accounts](../../modules/accounts.md), [business](../../modules/business.md), [lending](../../modules/lending.md).

### BP-36 Accounts

`/accounts` · Overview · `company.payments.view` or `shop.owner`

| | |
|---|---|
| Reads | `account.List` |
| Shows | One card for each account: name, number as the company needs it for others, available and held as `BalanceBar`, last movement; accounts at the bank's own core with source and time ("known at 14:02"); sum for each currency |
| Actions | "Statement" BP-40 with `company.statements.view`; "New payment" BP-14 with `company.payments.create`. A card opens BP-37 |
| Rules | The user sees only the accounts of the own right (§2.3 of [business](../../modules/business.md)); the sum says "of the accounts shown". Money that is held is hatched and opens what holds it |

### BP-37 Account

`/accounts/:id` · List · `company.payments.view` or `shop.owner`

| | |
|---|---|
| Reads | `account.Get`, `account.ListEntries`, `account.Search` |
| Shows | Balance available and held; the last 30 days as one line; entries by day with the balance at the end of each day |
| Filters | Period, in or out, kind, amount from and to, text |
| Columns | Day, other side, text, amount, state |
| Actions | A row opens BP-38. "Statement" BP-40; "Copy the account number" |
| Rules | Text and amount of a search go to the server in the request and never into the address of the page (`PRT-531`). An entry whose money has not arrived is hatched. Outgoing and incoming money differ by sign and place, not only by colour |

### BP-38 Entry

`/entries/:id` · Record · `company.payments.view` or `shop.owner`

| | |
|---|---|
| Reads | `account.GetEntry`; `business.GetOrder` with `company.payments.view` |
| Shows | `MoneyPath` with the times of each stop; amount, charges, tax; other side, text, reference; the order with its approvals; the invoice to which it belongs |
| Actions | "Receipt" `account.GetReceipt`; "Ask for the money back" BP-17 with `company.payments.create`; "Something is wrong" BP-08; "This is a fraud" BP-09; "Pay again" BP-14 |
| Rules | A receipt exists only for a completed payment (`ACC-041`); before, the page shows the state. The receipt carries a code that anybody can check on BP-90 |

### BP-39 Cash position

`/position` · Overview · `company.position.view`

| | |
|---|---|
| Reads | `business.GetPosition` |
| Shows | One sentence: "The money lasts for the next 90 days" or "On 24 January ETB 310,000.00 would be missing if customers pay late"; 90 days as `BandChart`: the band reaches from cautious to expected, the line shows late payment, the floor is dashed; below it each week with what comes in and what goes out, and of what it consists |
| Actions | "Set the floor" `business.SetAlertFloor` with `company.manage` |
| Rules | Every figure opens its parts through `Explain`: invoices, collections, standing orders, files. The page calls it a calculation from known items and names what it does not know, for example wages that are paid from another bank. It recommends no loan |

### BP-40 Statements

`/statements` · List · `company.statements.view` or `company.statements.export`

| | |
|---|---|
| Reads | `account.List` with `company.payments.view`; `account.ListDocuments` with `company.statements.view`; `business.GetExport` with `company.statements.export` |
| Shows | Months by account; exports made in this session with their state |
| Filters | Account, year |
| Columns | Month, entries, closing balance, format |
| Actions | With `company.statements.view`: "Statement" `account.RequestStatement`, `account.GetStatement`; "Letter of the institution" `account.PrepareDocument`, paid with `movement.Submit` (`phone`) with `company.payments.create`. With `company.statements.export`: "For the accounting" `business.RequestExport`, `business.GetExport` in `camt.053`, MT940 or CSV |
| Rules | Before an export the page names period, accounts, format and the columns. A large one is made while the person goes on working; it appears in the list when it is ready. Each download is in the record of actions (`BUS-091`) |

### BP-41 Delivery

`/statements/delivery` · Record · `company.statements.view`

| | |
|---|---|
| Reads | `business.ListDeliveries` |
| Shows | Targets with kind, address, format, fingerprint of the key, last result; the last 30 business days as a row of marks, one for each day: delivered, open, failed |
| Actions | "Set up", "Change", "End" `business.SetDelivery` (`phone+`) with `company.manage` |
| Rules | A day that was not delivered stands at the top with the cause and the next attempt; no day is skipped (`BUS-091`). The page shows the public key of the institution, which the company enters on its server, and asks for the fingerprint of that server. It never takes a password or a private key (`PRT-550`) |

### BP-42 Loans

`/loans` · List · `company.loans.view` or `shop.owner`

| | |
|---|---|
| Reads | `lending.ListLoans`, `lending.ListProducts` |
| Shows | Running loans; an application that is open; products of the institution with largest amount, term and total cost of an example |
| Columns | Loan, amount, still owed, next instalment, day, state |
| Actions | "What would be possible?" `lending.CheckEligibility`; "Apply" BP-43 with `company.loans.create` or `shop.owner` |
| Rules | The check asks no credit bureau and says so. Costs stand as the total to pay back, first in money, then per year |

### BP-43 Loan application

`/loans/apply`, `/loans/applications/:id` · Steps · `company.loans.view` or `shop.owner`

| | |
|---|---|
| Reads | `lending.GetApplication` |
| Steps | Which data is used, from where and why (`LND-010`) · Product, amount, term, with the instalment that follows · Details of the company · Documents as `FileCheck` · Hand in · Answer: offer, question, or refusal with its reasons |
| Actions | With `company.loans.create` or `shop.owner`: "Begin" `lending.StartApplication`, "Save" `lending.SaveStep`, "Hand in" `lending.SubmitApplication`, "Withdraw" `lending.WithdrawApplication`, "Read the offer" `lending.OpenOffer`, "Have a person look at it" `lending.RequestReview`. "Accept" `lending.AcceptOffer` (`phone`) with `company.owner` or `shop.owner` |
| Rules | An application can be left at each step and continued by another user with the right. "Accept" stands only after the page of facts has been opened (`LND-033`); it repeats amount paid out, instalments and total cost. A refusal says the main reasons in plain words and how a person looks at it |
| Faults | `WLT-1956`: "The offer has ended. A new check is needed" |

### BP-44 Loan

`/loans/:id` · Record · `company.loans.view` or `shop.owner`

| | |
|---|---|
| Reads | `lending.GetLoan` |
| Shows | What settles the loan today, in one figure; next instalment with its day; the plan with paid, open and late instalments; `Waterfall` from the amount paid out to what is still owed; automatic repayment with source and rule |
| Actions | With `company.loans.create` or `shop.owner`: "Pay" `lending.PrepareRepayment`, then `movement.Submit` (`phone`) with `company.payments.create` or `shop.owner`; "Payment will be difficult" `lending.RequestHardship`. With `company.owner` or `shop.owner`: "Repay automatically" `lending.SetAutoRepayment` (`phone`), "Cancel the loan" `lending.CancelLoan`, "Accept the new plan" `lending.AcceptHardshipOption` (`phone`) |
| Rules | "Payment will be difficult" stands on the page before an instalment is late. "Cancel the loan" shows until when it is possible, the amount to give back and the day by which it has to arrive (`LND-071`, `LND-073`) |
