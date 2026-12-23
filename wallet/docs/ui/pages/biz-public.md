# Pages without a Sign-in

Small pages for everybody, in a program and at a web origin of their own ([business portal](../business-portal.md) §8.7). They know no session, store nothing in the browser, load within seconds on a weak line, and no page asks for a PIN, a password, a code or a card number. Rules behind the pages: [accounts](../../modules/accounts.md), [business](../../modules/business.md), [merchants](../../modules/merchants.md), [trust](../../modules/trust.md), [support](../../modules/support.md).

### BP-90 Check a document

`/verify`, `/verify/:code` · Record · anyone

| | |
|---|---|
| Reads | `account.VerifyDocument`, `savings.VerifyCertificate`, `config.GetBrand` |
| Shows | Before: a field for the short code and a hint where it stands. After: "Genuine" with a line of light, the fields of the document, and the present state in large words: paid, given back, reversed; or "Not known to this institution" |
| Rules | The page shows only what stands on the document (`ACC-043`), so that both can be compared. If the payment was reversed later, then this stands above everything else (`ACC-045`). "Not known" gives no cause |
| Phone | The normal case: the code is read with the camera of the phone |

### BP-91 Invoice by link

`/i/:code` · Record · anyone

| | |
|---|---|
| Reads | `business.OpenInvoice` |
| Shows | Company, number, lines, sum, open amount, day due; state: open, partly paid, paid, cancelled; QR code; "Load as PDF file" |
| Actions | "Pay in the app" opens the app with company, amount and reference filled in |
| Rules | The app finds the name of the receiver itself and shows it again (`SCR-062`). After payment the page says "Paid" and offers no second payment. "Something is wrong with this invoice" names the way to the company and to the institution |
| Faults | An unknown and an ended link look the same: "This invoice cannot be shown any more. Ask the company" |

### BP-92 Pay a shop

`/pay/:code` · Record · anyone

| | |
|---|---|
| Reads | `merchant.OpenCheckout` |
| Shows | Name of the shop as checked by the institution, amount or a field between two bounds, for what, time left; QR code; "Not yet paid", then "Paid" in large words |
| Actions | "Pay in the app"; "Back to the shop" |
| Rules | The page of a link and of an order in an online shop is the same. "Back to the shop" leads only to the address that the shop has registered, with the order reference and without a proof of payment (`MER-094`). The page asks for no name, number or card. What it says about the payment comes from the server, never from the address |
| Faults | An ended or cancelled code: "This payment is no longer possible. Go back to the shop". If the line breaks, then the state is asked for again before anything is shown |

### BP-93 Open in the app

`/open/:kind/:code` · Record · anyone

| | |
|---|---|
| Reads | `config.GetBrand` |
| Shows | "This opens in the app of …", for a request for money, an invitation, a shared receipt or a mini app; the way to the app; a QR code when the page is open on a computer |
| Rules | The page does not say from whom, to whom or how much. It does not ask the server whether the code exists. The app finds the content after the sign-in |

### BP-94 Stop an account

`/stop`, `/stop/keep/:code` · Steps · anyone

| | |
|---|---|
| Reads | `support.GetServiceState` |
| Steps | "Do you still have your phone?" leads to the app or USSD, which need nothing · Phone number and stop code; or phone number, date of birth and the last four characters of the identity document · "The request was received", with what happens now and the number of the help line |
| Actions | "Stop all payments" `trust.SetEmergencyStop`; "Keep the stop" `trust.KeepStop` |
| Rules | The answer is the same, in the same time, whether the entries are right or not (`TRS-015`). The page promises nothing and does not ask for a PIN. "Keep the stop" opens from the message about a lift, works at once and can do nothing else (`TRS-018`) |
| Phone | The page fits one screen without scrolling |

### BP-95 Fees, help, state

`/info`, `/info/fees`, `/info/help/:id` · List · anyone

| | |
|---|---|
| Reads | `support.GetServiceState`, `support.SearchHelp`, `support.GetArticle`, `pricing.GetFeeList`, `pricing.GetRates`, `reach.GetLanguages`, `reach.GetTexts` |
| Shows | Running faults and planned work first; fees by service; rates with their time; search over the public articles |
| Columns | Service, fee, smallest and largest, valid from |
| Rules | The page has a print view for the notice board of an agent. A search keeps no text of the person beyond the rule of the module (`SUP-004`) |
