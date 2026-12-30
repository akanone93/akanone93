# Pages: Shops

Common behaviour, meaning of the rows and navigation: [business portal](../business-portal.md). Rules behind the pages: [merchants](../../modules/merchants.md), [settlement](../../modules/settlement.md), [support](../../modules/support.md). A manager sees the own shop, the owner all shops (`MER-013`); no page says that there are more.

### BP-48 Sales

`/sales` · Overview · `shop.report`

| | |
|---|---|
| Reads | `merchant.GetReport`, `merchant.ListPayments`, `merchant.GetSettlement`, `merchant.ListDisputes` |
| Shows | Today in one figure beside the same weekday before; the hours of the day as `StackedColumns` by way of payment; the last hour as `MinuteStrip`; shops with today's sum and open tills; what is paid out next and when; disputes with their end; refunds of today with their share |
| Filters | Shop, day, week, month |
| Actions | "Export" `merchant.GetReport` as a file for accounting or tax; "Take a payment" BP-51 with `shop.sell` |
| Rules | Only money that has been received counts; what is not yet received stands beside it, hatched, and in no sum (`MER-051`). Customers who come back appear as a count, never as persons (`MER-072`). Persons at the tills are not compared with each other |
| Phone | Today, next payout, disputes |

### BP-49 Payments in shops

`/sales/payments` · List · `shop.report` or `shop.sell`

| | |
|---|---|
| Reads | `merchant.ListPayments` |
| Shows | Payments, newest first; with `shop.sell` only those of the own till in the own shift (`MER-013`) |
| Filters | Shop, till, way of payment, state, period, amount from and to |
| Columns | Time, amount, state, way of payment, shop and till, receipt code, given back |
| Actions | "Check a receipt" `merchant.CheckReceipt`; a row opens BP-50 |
| Rules | The check says "found" with amount and time, or "not found". It says nothing about a code of another merchant (`MER-053`) |

### BP-50 Payment in a shop

`/sales/payments/:id` · Record · `shop.report` or `shop.sell` or `shop.refund`

| | |
|---|---|
| Reads | `merchant.GetPayment` |
| Shows | "Received" with amount and time, or "Not yet received"; charge, tax and what remains; tip; shop, till, shift; receipt code; `Waterfall` of amount, charge, refunds; batch of the payout |
| Actions | "Give money back" `merchant.PrepareRefund`, then `movement.Submit` (`phone`) with `shop.refund` |
| Rules | The page offers at most what is left of the payment and of the own limit, and says from where the money comes: money not yet paid out, or the account of the shop. The money goes back the way it came (`MER-064`). The payer is not named |
| Faults | `WLT-2107`: the own limit, and who can give more back. `WLT-2109`: "There is not enough money for this refund", with BP-14 |

### BP-51 Take a payment

`/sales/till` · Record · `shop.sell`

| | |
|---|---|
| Reads | `merchant.GetMerchant` with `shop.user`; `merchant.GetPriceList`, `merchant.GetPayment` |
| Shows | Field for the amount or items of the price list; then the QR code over half of the page with amount, name of the shop and time left; then "Received" in figures of 72 px |
| Actions | "Show the code" `merchant.CreateDynamicCode`; "Begin the shift" `merchant.OpenShift`; "End the shift" `merchant.CloseShift` |
| Rules | For a desk where a computer stands and no phone is at hand. Until the payment has arrived the page says "Not yet received"; after a lost connection it asks again before it says anything else (`MER-051`). A second window can turn towards the customer and shows only code, amount and result. Cards and the code of a customer are taken with the app |
| Faults | `WLT-2103`: "Begin the shift first" |
| Phone | Not offered; the app is the till |

### BP-52 Shops

`/shops` · List · `shop.manage` or `shop.owner`

| | |
|---|---|
| Reads | `merchant.GetMerchant` |
| Shows | Shops with their tills; reasons why a shop cannot take payments |
| Columns | Shop, place, tills, persons, state |
| Actions | "New shop" `merchant.AddShop` (`phone`) with `shop.owner` |
| Rules | The largest number is shown when it is near (`MER-010`) |

### BP-53 Shop

`/shops/:id` · Dossier · `shop.manage`

| | |
|---|---|
| Reads | `merchant.GetMerchant`; `merchant.ListPayments` with `shop.report` |
| Sections | Details: name, address, place on the map, language, opening · Tills: number, state, phone at the till, sound and spoken amount, code in force since · Persons BP-54 · Links BP-55 |
| Actions | "Change" `merchant.UpdateShop` (`phone`); "New till" `merchant.AddTill` (`phone`); "Change the till" `merchant.UpdateTill` (`phone`); "Print the poster" `merchant.GetPoster`; "New code" `merchant.ReplaceCode` |
| Rules | "New code" says before that every poster with the old code stops working at once, and offers the new poster right after it. It is the answer to a sticker that somebody has put over the code; this sentence stands beside the button |

### BP-54 Persons in shops

`/shops/persons` · List · `shop.manage`

| | |
|---|---|
| Reads | `merchant.GetMerchant`, `party.GetMasked` with `shop.user` |
| Shows | Persons with their shop and what they may do |
| Filters | Shop, right |
| Columns | Person, shop, rights in words, refund each and per day, on shift now, state |
| Actions | "Add a person" `merchant.AddCashier` (`phone`); "Change" `merchant.UpdateAccess` (`phone`); "End the access" `merchant.RemoveAccess` (`phone`) |
| Rules | A person is added by the own phone number and signs in as that person; a shared access does not exist (`IDN-061`). Beside each right stands what it allows. Ending closes an open shift and shows its count (`MER-015`) |

### BP-55 Payment links

`/shops/links` · List · `shop.manage`

| | |
|---|---|
| Reads | `merchant.ListLinks` |
| Shows | Links with their use; for one the QR code, the address and the picture for a message |
| Filters | Shop, state, single or repeated |
| Columns | For what, amount, uses, paid, ends, state |
| Actions | "New link" `merchant.CreateLink`: amount fixed or open between two bounds, one or many uses, end; "End the link" `merchant.CancelLink`; "Copy" |
| Rules | The page shows what a payer will see on BP-92. While somebody pays, ending is refused and the page says so (`MER-042`) |

### BP-56 Price list

`/shops/prices` · Editor · `shop.manage`

| | |
|---|---|
| Reads | `merchant.GetPriceList` |
| Sections | Items in their order with name and price; beside it the buttons as they stand in the app |
| Actions | "Save" `merchant.PutPriceList` |
| Rules | An item is moved with the keyboard as well. The list helps to add up; it keeps no stock (`MER-074`) |

### BP-57 Settlement

`/settlement`, `/settlement/:id` · List · `shop.report`

| | |
|---|---|
| Reads | `merchant.GetSettlement`, `settlement.ListBatches`, `settlement.GetBatch` |
| Shows | The next payout: sum, day, account; money not yet paid out and reserve as `BalanceBar`; payouts. One payout as `Waterfall`: sales, refunds, charges, tax, reserve, payout; its lines |
| Filters | Period, state |
| Columns | Day, period, payments, sum, charges, paid out, state |
| Actions | "File for the accounting" `settlement.ExportBatch`; "Pay out now" `settlement.PreparePayOutNow`, then `settlement.PayOutNow` (`phone`) with `shop.owner`; "End the payout account" `merchant.EndPayoutAccount` with `shop.owner` |
| Rules | The lines add up to the payout to the last unit, and the page shows the line of light when they do (`MER-097`). "Pay out now" says charge, account and arrival first. A payout that is held names the reason and who can end it |

### BP-58 Disputes of customers

`/sales/disputes`, `/sales/disputes/:id` · List · `shop.report` or `shop.manage`

| | |
|---|---|
| Reads | `merchant.ListDisputes`, `support.GetDispute` |
| Shows | Open ones by their end. One dispute: payment, question of the other side, what is asked for as evidence, files, `Deadline`, result with its effect on the reserve |
| Filters | State, shop, period |
| Columns | Payment, amount, reason, answer until, state |
| Actions | With `shop.manage`: "Send evidence" `merchant.SubmitEvidence`, "Answer" `support.AnswerDispute`. "Give the money back" `merchant.AcceptDispute` with `shop.owner` |
| Rules | The page says what helps for this reason, for example a delivery note with date. Without an answer in time the dispute is decided without the shop; this stands beside the end (`MER-081`). The customer is never named |

### BP-59 Online shop

`/shops/:id/online` · Dossier · `shop.manage`

| | |
|---|---|
| Reads | `merchant.ListKeys`, `merchant.ListWebhooks`; `merchant.ListPayments` with `shop.report` |
| Sections | Test shop: address of the interface, key, payments that succeed, fail or stay open, notices · Keys: name, fingerprint, scopes, addresses, limits, last use, end · Notices: web addresses with the last deliveries, failed ones first · Payments of the online shop |
| Actions | With `shop.owner`: "New key" `merchant.CreateKey` (`phone+`), "End the key" `merchant.RevokeKey` (`phone`), "Change the web address" `merchant.PutWebhook` (`phone+`). "Send again" `merchant.RepeatNotices` |
| Rules | The page takes only a public key and refuses a text that contains a private one (`PRT-550`). While two keys are valid, it shows until when, and which one was used last (`MER-092`). Everything of the test shop carries the badge "Test" (`PRT-551`). The sentence "Only the signed notice proves a payment, not the return of the browser" stands on the page |

### BP-60 Merchant

`/merchant` · Dossier · `shop.user`

| | |
|---|---|
| Reads | `merchant.GetMerchant`; `pricing.GetRemainingLimits` with `shop.owner` |
| Sections | State with its reason and what is possible now · Public name and logo, as payers see them; a new one that waits for the check · Kind, category, contract, charges · Limits: used and left |
| Actions | With `shop.owner`: "Change the name" `merchant.ChangeName` (`phone`), "Change the category" `merchant.ChangeCategory` (`phone`), "Move to a larger kind" `merchant.Upgrade`, "Close" `merchant.Close` (`phone`) |
| Rules | Until the check is done the old name stays in use, and the page shows both. "Close" lists what has to be settled first, with amounts: money not paid out, reserve, disputes, links, keys (`MER-087`) |

### BP-61 Become a merchant

`/merchant/apply` · Steps · `company.owner` or `shop.owner`

| | |
|---|---|
| Reads | `merchant.GetMerchant` with `shop.user` |
| Steps | Kind and category, with what each needs · Public name as payers will see it · First shop and till · Contract as document · Accept · Check, with the day until which an answer comes |
| Actions | "Apply" `merchant.Apply`; "Accept the contract" `merchant.AcceptContract` (`phone`) |
| Rules | A category that is not allowed is refused at the first step, with the reason. The steps of the identity check are the same as for the company; what is known already is not asked again |
| Faults | `WLT-2100`: opens the application that exists. `WLT-2104`: "This name is in use. Choose another one" |
