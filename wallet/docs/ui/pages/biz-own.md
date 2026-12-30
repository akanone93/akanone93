# Pages: Start, Approvals, Messages, Help, Protection

Common behaviour, meaning of the rows and navigation: [business portal](../business-portal.md). Rules behind the pages: [identity](../../modules/identity.md), [business](../../modules/business.md), [messages](../../modules/messages.md), [support](../../modules/support.md), [trust](../../modules/trust.md).

### BP-01 Sign-in

`/sign-in` · Sign-in · anyone

| | |
|---|---|
| Reads | `config.GetBrand`, `support.GetServiceState` |
| Shows | Name of the institution; QR code with the time it still holds; two lines on how to scan it; "Sign in with a passkey" where `identity.passkeys` allows it; the button of the bank's own sign-in where `identity.mode` is `external`; language; a running fault; links to BP-90, BP-94 and BP-95 |
| Steps | The browser makes its key and asks with `identity.StartSignIn`; the code appears · After the scan one two-digit number stands in its place, in figures of 72 px · The person chooses this number in the app, which names browser, city and time · `identity.CompleteSignIn` opens the session and leads to BP-02 or to the last address. With a passkey: `identity.GetChallenge`, finger, face or key, `identity.CompleteSignIn` |
| Rules | There is no field for a name, phone number, password, PIN or code. While the person works the browser renews the pass with `identity.RenewToken`, signed with its key. The code is renewed three times; then the page waits for a press, so that a screen without a person shows no codes. The sentence "The app shows browser and city. If they are not right, refuse there" stands beside the number |
| Faults | `WLT-1410`: "The sign-in was stopped. Load the page again", without a cause. If `identity` does not answer: "Sign-in is not possible at the moment. The app can approve payments meanwhile" |
| Phone | A code on the same screen cannot be scanned. The page offers the passkey and says that the app holds the same approvals |

### BP-02 For whom

`/choose` · List · signed in

| | |
|---|---|
| Reads | `party.ListRelations`, `onboarding.GetApplication`; `merchant.GetOwnMerchant` with `shop.user`, after the choice |
| Shows | One row for each organisation for which the person may act: name, rights in words, shops. Below: invitations that wait, with company, rights and end; an application for a company account that is not finished, with its state |
| Actions | "Act for …" `identity.SwitchRole`; "Accept" `business.AcceptInvitation` (`phone`); "Decline" `party.EndRelation` (`phone`); "Open an account for a company" BP-84 |
| Rules | The choice opens a new session and ends the one before; other tabs of this browser stop (`PRT-512`). With one organisation and no invitation the page is passed over. An invitation names the company and the rights, never a text or link written by the person who invites |
| Faults | `WLT-2159`: "The invitation is no longer valid. Ask the company for a new one" |

### BP-03 Overview

`/` · Overview · `company.user`

| | |
|---|---|
| Reads | `business.GetAccount`, `config.GetCapabilities`, `business.ListWaiting`, `message.ListInbox`; `account.List` with `company.payments.view`; `business.ListOrders` with `company.payments.view`; `business.ListFiles` with `company.files.view`; `business.GetPosition` with `company.position.view`; `business.ListInvoices` with `company.invoices.view`; `merchant.GetReport` with `shop.report`; `market.GetHealth` with `company.partner.view`; `trust.GetSecurityOverview` with `company.manage` |
| Shows | One sentence made from the values below, the problem first: "The salaries of 24 December lack ETB 310,000.00"; what waits for this person, at most five rows with the time left; accounts as `BalanceBar`, one bar for each currency; the next 14 days as `Waterfall`; a strip of counts: failed payments of the last 7 days, files being paid, overdue invoices, changes that wait; today's sales beside the same weekday before; what needs attention in the protection of the company |
| Actions | "New payment" BP-14 with `company.payments.create`; "Pay from a file" BP-18 with `company.files.create`; "New invoice" BP-28 with `company.invoices.create` |
| Rules | A part stands on the page only with its right; the others close up. Amounts of different currencies are never added. If nothing waits and nothing lacks, then the page says so in one line under a line of light. Offers of the institution stand on BP-42 only |
| Phone | What waits for the person first, then the money, then the rest |

A person who has only rights for shops starts on BP-48.

### BP-04 Waiting for me

`/waiting`, `/waiting/:id` · Workbench · `company.user`

| | |
|---|---|
| Reads | `business.ListWaiting`; `business.GetOrder`, `trust.GetWarning` with `company.payments.approve`; `business.GetFile` with `company.files.view` or `company.salary.view`; `business.ListSuppliers` with `company.suppliers.view`; `business.ListChanges` with `company.manage` |
| Shows | Queue: urgent first, then by end; payments, files, standing orders, new suppliers, changes of users and rules in one list, each kind with its sign. For one item: what leaves, from which account, to whom, with which charges and for what; who prepared it; `Quorum` with the approvals given and the groups that are missing; checks as `CheckLadder`: name at the bank, first payment to this receiver, details changed, same amount paid before; the warning of `trust`; document; comments |
| Decisions | "Approve" `business.DecideApproval` (`phone`) with `company.payments.approve`, `company.files.approve` or `company.salary.approve`; "Decline" `business.DecideApproval` with a reason that the preparer reads; "Confirm the supplier" `business.ConfirmSupplier` (`phone+`) with `company.suppliers.approve`; "Confirm the change", "Refuse the change" `business.DecideChange` (`phone+`) with `company.manage`; "Comment" `business.AddComment`; answer to a warning `trust.AnswerWarning` |
| Rules | One item at a time. The next opens by itself, and the phone is asked again for each (`PRT-524`). There is no "approve all": many payments go into one file. An own order is not in the list (`BUS-011`), nor is one on which the person cannot decide (`BUS-026`). An approver without `company.salary.view` sees number and total of a salary file and why this is not enough to approve it (`BUS-050`). `A` opens the question to the phone; no key answers it |
| Faults | `WLT-2155`: the content is read again and the difference is marked as `Diff`. `WLT-2156`: "Group A decides first", and the item leaves the list until then |
| Phone | The page works, and names the app as the quicker place |

### BP-05 Payment

`/orders/:id` · Record · `company.payments.view` or `company.payments.approve`

| | |
|---|---|
| Reads | `business.GetOrder`; `account.GetEntry` with `company.payments.view` as soon as money has moved |
| Shows | The state in one sentence, for example "Waits for one of group A until Friday 14:10"; `MoneyPath`, hatched until the money has arrived; receiver, amount, charges, purpose, document; `StateTrack`: prepared, agreed, sent, arrived; approvals with time; for a standing order the largest amount, the rhythm and the next run; comments; history |
| Actions | "Withdraw" `business.WithdrawOrder` with `company.payments.create`; "Comment" `business.AddComment`; "Approve" and "Decline" as on BP-04; "Receipt" `account.GetReceipt`; "Prepare again" BP-14 with the same values; "Ask for the money back" BP-17; "Something is wrong" BP-08 |
| Rules | "Withdraw" stands until the order is being carried out; afterwards the page offers BP-17 and says why. If the content has changed, then the page says when and how many approvals this has ended (`BUS-021`). A declined order shows the reason |
| Faults | `WLT-2153`: the missing approvers by group, and BP-78 for administrators. An open outcome: "The bank of the receiver has not answered. The money stays held. Nothing is sent a second time" |

### BP-06 Messages

`/messages`, `/messages/:id` · List · `company.user` or `shop.user`

| | |
|---|---|
| Reads | `message.ListInbox`, `message.GetMessage` |
| Shows | Messages and documents of the company, new ones marked. One message: text, time, what it is about, documents |
| Filters | New, kind, period |
| Columns | Subject, kind, time, document |
| Actions | Opening marks a message as read: `message.MarkRead`. "Open the document" `message.GetDocument` |
| Rules | What a message is about opens with a button of the portal, never with a link in the text. A document shows who signed it and whether the signature is good. The line "The institution never asks for a PIN or a code" stands at the end of the list |

### BP-07 Help

`/help`, `/help/articles/:id`, `/help/conversations/:id` · List · `company.user` or `shop.user`

| | |
|---|---|
| Reads | `support.GetServiceState`, `support.SearchHelp`, `support.GetArticle`, `support.ListConversations`, `support.GetConversation`, `support.GetCallState` |
| Shows | Running faults; search over the articles; articles for the page from which the person comes; own conversations with their state; opening hours and the time an answer takes at present. One conversation: messages in order, files with the state of their check, "speak with a person" |
| Columns | Subject, state, last message, time |
| Actions | "Write" `support.StartConversation`, `support.SendMessage`; "Add a file" `support.UploadFile`; "Call me back" `support.RequestCallback`; "Number and code for a call" `support.StartCall`; "Solved" `support.SolveConversation` |
| Rules | The page of origin is offered as an attachment, without a tick (`SUP-010`). Above the field stands that no PIN, code or card number belongs into a message |

### BP-08 Complaints and disputes

`/help/cases`, `/help/cases/new`, `/help/cases/:id` · List · `company.user` or `shop.owner`

| | |
|---|---|
| Reads | `support.ListOwnCases`, `support.GetComplaint`, `support.GetDispute` |
| Shows | Open cases first. One case: number, date of answer, `StateTrack`, answers of both sides, documents, amount credited for the time of the check, the way to the outside body named by the country pack |
| Filters | Open or closed, kind, period |
| Columns | Number, about, state, date of answer, opened by |
| Actions | "Complain" `support.OpenComplaint`; "Dispute a payment" `support.OpenDispute`; "Answer the question" `support.AnswerQuestion`; "Withdraw" `support.WithdrawComplaint`, `support.WithdrawDispute`; "Not solved" `support.ReopenComplaint`, `support.AppealDispute` |
| Rules | A dispute starts from a payment (BP-05, BP-38), so that nothing has to be typed again. The page offers only the kinds that fit the payment. If a case about the same matter is open, then it opens instead of a new one (`SUP-043`) |

### BP-09 Report a fraud

`/help/fraud`, `/help/fraud/:id` · Steps · `company.user` or `shop.user`

| | |
|---|---|
| Reads | `trust.ListReports`, `trust.GetReport`; `account.ListEntries` with `company.payments.view` or `shop.owner` |
| Steps | First of all "Stop all payments of the company" BP-11, without leaving the report · What happened, from the kinds of the module · Which payments, chosen from the list or by reference · What the other side said or wrote · Sent, with number and next step |
| Actions | "Report" `trust.ReportFraud` (`phone`); "Add something" `trust.AddToReport`; "Withdraw" `trust.WithdrawReport` |
| Rules | The phone is asked only where an amount is to be kept at the receiver; every other report goes out at once. Two reports about one payment are one case (`TRS-053`). The page promises no return of the money; it says what has been started and when an answer comes |

### BP-10 My profile

`/me` · Dossier · signed in

| | |
|---|---|
| Reads | `identity.ListSessions`, `identity.ListDevices`, `message.GetPreferences`, `reach.GetPreferences` |
| Sections | For whom: company, rights in words, own ceiling, substitute for whom and until when · Sign-ins: open sessions with browser, city and time; passkeys; phones, which only the app manages · Messages: what arrives where, and how much a locked screen shows · Display: language, calendar, larger letters, less movement |
| Actions | "End this session", "End all others" `identity.EndSession`; "Add a passkey" `identity.AddPasskey` (`phone`); "Remove the passkey" `identity.RemovePasskey`; "Save" `message.SetPreferences`, `reach.SetPreferences`; "Give up my access to this company" `business.RemoveUser` (`phone+`); "Sign out" `identity.SignOut` |
| Rules | A session from a city that is new for this person is marked. "This was not me" stands beside each session, ends it and opens BP-09. A person sees what each right allows, in the words of the table and not its code |
| Faults | `WLT-2152`: "This is the last administrator. Another one has to be named first", with BP-76 |

### BP-11 Protection

`/protection` · Overview · `company.manage`

| | |
|---|---|
| Reads | `trust.GetEmergencyStop`, `trust.GetSecurityOverview`, `trust.GetProtection`, `business.GetAccount` |
| Shows | `EmergencyStop` for the company: state, since when, what it covers and what goes on; what needs attention, one sentence and one action for each point (`TRS-001`, `BUS-116`); choice for first payments |
| Actions | "Stop all payments of the company" `trust.SetEmergencyStop`; "Keep the stop" `trust.KeepStop`; "End the stop" `trust.LiftEmergencyStop` (`phone+`); "Later" `trust.PutOffPoint`; "Change the choice" `trust.SetProtection` (`phone+`); "Suspend this user" BP-75 |
| Rules | A stop needs the signed-in browser and a second press, nothing else. Before the press the page says what stops: payments out, files that wait, refunds and payouts of the shops; and that incoming money still arrives. The second proof for the choice is asked only where it becomes looser. The page works while other parts fail (`TRS-004`) |
| Faults | If the stop is not confirmed within 10 s, then the page shows the number of the help line and tries again by itself |
| Phone | The stop button first, over the full width |

### BP-12 Question of the institution

`/questions/:id` · Steps · `company.owner` or `shop.owner`

| | |
|---|---|
| Reads | `risk.GetInformationRequest` |
| Steps | What is asked, in neutral words, about which payment, until when · Answer as text · Documents as `FileCheck` · Sent, with the time of an answer |
| Actions | "Send the answer" `risk.AnswerInformationRequest` |
| Rules | The page names no suspicion and no rule. It says that the payment waits and that the time for the check stands still meanwhile (`RSK-096`). Only the owner sees the content; other users see that a question is open |
