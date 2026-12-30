# Pages: Payments, Files, Suppliers

Common behaviour, meaning of the rows and navigation: [business portal](../business-portal.md). Rules behind the pages: [business](../../modules/business.md), [transfers](../../modules/transfers.md), [payments](../../modules/payments.md), [movement](../../modules/movement.md).

### BP-14 New payment

`/payments/new` · Steps · `company.payments.create`

| | |
|---|---|
| Reads | `account.List`, `transfer.ListPayees`, `payment.ListSavedBillers`, `payment.ListBillers`, `payment.ListProducts` with `company.payments.view`; `business.ListSuppliers` with `company.suppliers.view`; `pricing.GetRemainingLimits` with `company.payments.view` |
| Steps | To whom: supplier, saved receiver, account or number, own account, bill, airtime, shop · How much, from which account, what for, with a document · When: now, on a day, again and again (BP-16) · Check: receiver as the bank knows it, charges, day of arrival, `LimitRows`, who has to agree · Hand in |
| Actions | "Find" `transfer.ResolveReceiver`, `payment.GetBill`; "Check the name" `transfer.CheckPayee`; "Continue" `business.PreparePayment`, `transfer.Prepare`, `payment.PrepareBill`, `payment.PrepareAirtime` or `payment.PrepareMerchant` by the kind; "Hand in" `movement.Submit` (`phone`); answer to a warning `trust.GetWarning`, `trust.AnswerWarning`; "Keep this receiver" `transfer.AddPayee`; "This bill is wrong" `payment.ReportBillMismatch` |
| Rules | The check shows the typed name beside the name at the bank as `MatchTable`; where they differ, "Continue" is a choice of its own with the words of the difference. Details that differ from those of a supplier stand beside each other, masked, with the day of the last change (`BUS-062`). Before "Hand in" the page says who has to agree: "Two persons, one of them of group A". An airtime number that is not the own one is shown in full (`PMT-052`). Nothing of an unfinished payment is kept |
| Faults | `WLT-2170`: the time from which the supplier can be paid, and "Prepare it for that day". `WLT-2153`: which group is missing. A price that has ended is asked for again; values that differ are marked |
| Phone | Steps one below the other; the choice of the receiver over the full height |

### BP-15 Payments

`/payments` · List · `company.payments.view`

| | |
|---|---|
| Reads | `business.ListOrders` |
| Shows | Above the table a line for payments that failed in the last 7 days, with the cause; payments, files and standing orders in one table |
| Filters | State, kind, account, prepared by, period, urgent, amount from and to |
| Columns | Receiver, amount, state, approvals ("1 of 2"), prepared by, day, reference |
| Actions | "New payment" BP-14 with `company.payments.create`. A row opens BP-05, a file BP-19 |
| Rules | The table shows what the company has ordered. What has moved on an account stands on BP-37 |

### BP-16 Standing orders

`/payments/standing`, `/payments/standing/:id` · List · `company.payments.view`

| | |
|---|---|
| Reads | `transfer.ListSchedules`, `payment.ListSavedBillers`, `business.ListOrders` |
| Shows | The next 30 days as `CalendarHeat` with the sum of each day; standing orders and automatic payments of bills. One of them: receiver, largest amount, rhythm, end, approvals, last twelve runs with the reason of each run that was left out |
| Filters | State, kind, account |
| Columns | Receiver or biller, amount or largest amount, rhythm, next run, last run, state |
| Actions | With `company.payments.create`: "New standing order" `transfer.CreateSchedule` (`phone`), "Change" `transfer.ChangeSchedule` (`phone`), "Pause" `transfer.PauseSchedule`, "Go on" `transfer.ResumeSchedule`, "End" `transfer.CancelSchedule`; for direct debits, with `company.debits`: list `payment.ListDebits`, "Confirm" `payment.AnswerDebitMandate` (`phone`), "Block" `payment.BlockDebits`, "Allow" `payment.AllowDebits` (`phone`), "Take back" `payment.ReclaimDebit`; for bills "Pay automatically" `payment.SetAutoPay` (`phone`), "Leave out once" `payment.SkipAutoPay`, `payment.PauseAutoPay`, `payment.ResumeAutoPay`, `payment.CancelAutoPay` |
| Rules | Before "Hand in" the page says that one approval holds for every later run, up to the largest amount, and who has to give it (`BUS-023`). An order that the present rules would not allow any more is marked. Pausing and ending need no phone; what gives permission does |

### BP-17 Money asked back

`/payments/recalls` · List · `company.payments.view`

| | |
|---|---|
| Reads | `transfer.ListRecalls` |
| Shows | Requests of the company to give money back, and requests to the company |
| Filters | Direction, state, period |
| Columns | Payment, amount, other side, state, answer until |
| Actions | With `company.payments.create`: "Ask for the money back" `transfer.RequestRecall`, "Take it further" `transfer.EscalateRecall`, "Answer" `transfer.AnswerRecall`; agreeing prepares a payment back, which goes through BP-14 |
| Rules | The page calls it a request: the receiver decides, inside the institution as well as at another bank. It states until when it is possible (`TRF-073`) |

### BP-18 New file

`/files/new` · Steps · `company.files.create` or `company.salary.create`

| | |
|---|---|
| Reads | `account.List` with `company.payments.view`; `business.ListFiles` with `company.files.view` or `company.salary.view` |
| Steps | Kind: suppliers, salaries, refunds, collections, with the template and a filled example · Account and day of payment · File as `FileCheck`: sent, safe, read, lines checked, with the number of lines done · BP-19 with the result |
| Actions | "Send the file" `business.UploadFile`; "Check again" `business.CheckFile`; "Start from last month" `business.UploadFile`, where a finished salary file exists |
| Rules | The browser does not open the file; the lines on the page are those that the server has read (`PRT-540`). Leaving the page does not stop the check; a message says when it is done. Started from last month, lines whose account or name check has changed since then are marked (`BUS-052`) |
| Faults | `WLT-2162`: the first faults with their rows, and which of the formats was expected. `WLT-2160`: lines or size with the limit. `WLT-2161`: "This file cannot be accepted", nothing more |
| Phone | A file can be sent from a phone; the template is offered on a computer |

### BP-19 File

`/files/:id` · Record · `company.files.view` or `company.salary.view`

| | |
|---|---|
| Reads | `business.GetFile`; `business.GetOrder` with `company.payments.view` |
| Shows | One sentence: "212 lines, ETB 3,186,400.00, 3 need a look"; result of the check in three counts that filter the table; total, charges, lines left out; `Quorum`; while it is paid `ShareBar` with done, under way and failed, hatched until each line has arrived; at the end the answer file in the format of the upload |
| Filters | Result, state of the payment, amount from and to |
| Columns | Row, receiver, account, amount, result in words, state |
| Actions | With `company.files.create` or `company.salary.create`: "Correct", "Leave out", "Invite" `business.CorrectLine`; "Hand in" `business.SubmitFile` (`phone`); "Pay the failed ones again" `business.RepeatFailedLines`. "Stop" `business.StopFile` also with `company.files.approve` or `company.salary.approve`. "Approve" and "Decline" as on BP-04 |
| Rules | A line says what is wrong, what was read and what was expected, and is corrected on the spot. Warnings do not prevent handing in; their number is part of what the approvers confirm. A correction after handing in ends the approvals, and the page says so before. Without `company.salary.view` a salary file shows number and total, no table (`PRT-530`). When every line has arrived and the sum equals the total, the line of light appears |
| Faults | `WLT-2163`: day of the earlier file with the same payments; handing in needs a reason that the approvers read. `WLT-2165`: "The account did not cover the file on the day. Nothing was sent". `WLT-2166`: "All payments of this file have been sent" |
| Phone | Counts and total first; lines as cards, only those that need a look |

### BP-20 Files

`/files` · List · `company.files.view` or `company.salary.view`

| | |
|---|---|
| Reads | `business.ListFiles` |
| Shows | Files of the kinds for which the person has the right |
| Filters | Kind, state, account, period |
| Columns | Kind, day of payment, lines, total, state, failed lines, prepared by |
| Actions | "Pay from a file" BP-18 |
| Rules | The name that the file had on the computer is neither kept nor shown, because it often names persons |

### BP-21 Suppliers

`/suppliers` · List · `company.suppliers.view`

| | |
|---|---|
| Reads | `business.ListSuppliers` |
| Shows | Above the table suppliers that wait for a second person, and those that can be paid from a later time |
| Filters | State, result of the name check, changed in the last 30 days |
| Columns | Name, account, name check, state, can be paid from, last change |
| Actions | "New supplier" `business.AddSupplier` (`phone`) with `company.suppliers.create` |
| Rules | The list is read to its end, so that typing finds a name in the page; what is typed is not sent. A new supplier asks for the name at the bank, the full account number, typed or pasted, and the check digit is tested at once. The page says who confirms it and from when it can be paid |

### BP-22 Supplier

`/suppliers/:id` · Record · `company.suppliers.view`

| | |
|---|---|
| Reads | `business.ListSuppliers`; `business.ListOrders` with `company.payments.view` |
| Shows | Name, bank, account; `StateTrack`: entered, confirmed, waiting, can be paid; entered name beside the name at the bank as `MatchTable`; every change with day and person; payments that wait for this supplier |
| Actions | "Change" `business.ChangeSupplier` (`phone`), "Remove" `business.RemoveSupplier` (`phone`) with `company.suppliers.create`; "Confirm" `business.ConfirmSupplier` (`phone+`) with `company.suppliers.approve`; "Pay" BP-14 with `company.payments.create` |
| Rules | Changed bank details are the most frequent fraud against companies. For a change the page shows the old and the new account beside each other, who entered it and when, and the sentence "Call the supplier on a number that was known before, not on the one in the letter". A name that does not match needs a reason (`BUS-060`). The full number of an account is seen only by the person who types it |
| Faults | `WLT-2171`: "Whoever enters a supplier cannot confirm it. Another person has to do this" |

### BP-23 Saved receivers

`/payments/receivers` · List · `company.payments.view`

| | |
|---|---|
| Reads | `transfer.ListPayees`, `payment.ListSavedBillers` |
| Shows | Receivers, billers with their reference, numbers for airtime |
| Filters | Kind |
| Columns | Name, bank or biller, account or reference, last used |
| Actions | With `company.payments.create`: "Add" `transfer.AddPayee`, `payment.SaveBiller`, `payment.SaveFavourite`; "Remove" `transfer.RemovePayee`, `payment.RemoveBiller`, `payment.RemoveFavourite`; "Pay" BP-14 |
| Rules | A saved receiver is a help for typing, not a supplier: in the approval rules it stays new until it is entered on BP-21. The page says so above the table |
