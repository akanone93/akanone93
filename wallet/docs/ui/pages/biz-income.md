# Pages: Invoices, Collections, Requests

Common behaviour, meaning of the rows and navigation: [business portal](../business-portal.md). Rules behind the pages: [business](../../modules/business.md), [transfers](../../modules/transfers.md).

### BP-26 Invoices

`/invoices` · List · `company.invoices.view`

| | |
|---|---|
| Reads | `business.ListInvoices`, `business.ListUnmatched` |
| Shows | Open amounts by age as `ShareBar`: not due, up to 30 days, up to 60 days, older; a line "4 payments belong to no invoice yet", which opens BP-29; the table |
| Filters | State, due, period, amount from and to |
| Columns | Number, customer, amount, open, due, state, reminders sent |
| Actions | "New invoice" BP-28 with `company.invoices.create` |
| Rules | A part of the bar filters the table. Credit notes stand in the same table with their own number and a minus sign |

### BP-27 Invoice

`/invoices/:id` · Record · `company.invoices.view`

| | |
|---|---|
| Reads | `business.GetInvoice` |
| Shows | One sentence: "ETB 600.00 of ETB 1,000.00 are open, due in 3 days"; the document as the customer sees it; payments and credit notes that belong to it, with the open amount after each; reminders sent and planned; link and QR code; history |
| Actions | With `company.invoices.create`: "Send", "Send again" `business.SendInvoice`; "Credit note" `business.CreateCreditNote`; "Cancel" `business.CancelInvoice`. For everybody "Copy the link", "Load as PDF file". "Give back what was paid too much" BP-14 with `company.payments.create` |
| Rules | The number appears with the sending. A sent invoice cannot be changed: "Change" leads to a credit note over the difference and says why (`BUS-071`). "Cancel" stands only while nothing is paid. "Send again" ends the earlier link. An invoice that is paid completely has the line of light |
| Faults | `WLT-2177`: the largest amount of a credit note. If a payment is returned, then the invoice opens again and says so at the top (`BUS-074`) |

### BP-28 Write an invoice

`/invoices/new`, `/invoices/:id/edit` · Editor · `company.invoices.create`

| | |
|---|---|
| Reads | `business.GetInvoice` with `company.invoices.view`; `business.GetAccount` with `company.user` |
| Sections | Customer: a customer of the institution by number, or name and address · Lines: text, quantity, price, tax · Due date and reminders · Way of sending: inbox, link, paper |
| Actions | "Save" `business.CreateInvoice`, `business.ChangeInvoice`; "Send" `business.SendInvoice` |
| Rules | Beside the form stands the document as it will be sent, from 1280 px on, otherwise as a tab. Sums and tax come from the server; until its answer they are dashed. Fields that the law of the country asks for are marked and cannot be left empty. "Send" shows number of the series, receiver and sum once more, because a sent invoice cannot be changed |
| Phone | One section after the other |

### BP-29 Payments without an invoice

`/invoices/unmatched` · Workbench · `company.invoices.view`

| | |
|---|---|
| Reads | `business.ListUnmatched` |
| Shows | Queue of incoming payments, oldest first. For one: amount, payer and text as they arrived; invoices and lines of collections that are close, as `MatchTable`: reference, amount, customer, day |
| Decisions | "Belongs to this invoice" `business.MatchPayment` with `company.invoices.create`; "Later" |
| Rules | The page proposes and never books by itself (`BUS-075`). It says before what remains open or is paid too much. Who matched stands in the history of the invoice |

### BP-30 Collections

`/collections` · List · `company.collections.view`

| | |
|---|---|
| Reads | `business.ListCollections` |
| Shows | Collections with the share that is paid |
| Filters | State, due |
| Columns | Title, payers, paid of total as `CapBar`, overdue, due, state |
| Actions | "New collection" `business.CreateCollection` with `company.collections.create`: title, due date, payers typed or from a file (BP-18) |
| Rules | The title is read by all payers. The page says so and refuses a title with a phone, account or identity number |

### BP-31 Collection

`/collections/:id` · Record · `company.collections.view`

| | |
|---|---|
| Reads | `business.GetCollection` |
| Shows | Paid, open and overdue as number and sum; the days on which money came as `StackedColumns`; the payers |
| Filters | State |
| Columns | Payer, amount, paid, reference, state, last reminder |
| Actions | With `company.collections.create`: "Add payers", "Change the amount", "Remove" `business.ChangeCollection`; "Close" `business.CloseCollection` |
| Rules | Reminders go by the plan of the company and only to payers with an open amount; the page shows the day of the next one. A line on which something was paid cannot be changed. The page says that each payer sees only the own line |
| Faults | `WLT-2175`: "This payer has paid ETB 200.00. Give the money back instead", with BP-14 |

### BP-32 Requests for money

`/requests` · List · `company.payments.view`

| | |
|---|---|
| Reads | `transfer.ListRequests` |
| Shows | Two views: asked by the company, asked of the company |
| Filters | State, period |
| Columns | Other side, amount, for what, state, until |
| Actions | With `company.payments.create`: "Ask for money" `transfer.CreateRequest`, "Remind" `transfer.RemindRequest`, "Take back" `transfer.CancelRequest`; for a request to the company "Decline" `transfer.AnswerRequest`, "Pay" BP-14 |
| Rules | A request of somebody with whom the company has never had a payment is marked (`TRF-061`). Paying a request goes through the check and the approvals like every payment. The link of a request is shown once, when it is made. The text of a request never opens an address |

### BP-33 Debit mandates of payers

`/mandates`, `/mandates/:id` · List · `company.files.view`

| | |
|---|---|
| Reads | `business.ListMandates`, `business.GetMandate` |
| Shows | The mandates that the company has uploaded; one mandate with its signed document |
| Filters | State |
| Columns | Reference, account with its last four digits, largest amount, day of signing, state |
| Actions | With `company.files.create`: "Upload a mandate" `business.AddMandate` (`phone`), "End" `business.EndMandate`; with `company.files.approve`: "Confirm" `business.ConfirmMandate` (`phone+`) |
| Rules | A mandate counts only after a second person has confirmed the digest of its document (`BUS-084`). It is never changed, only ended; the payer can end it as well |
