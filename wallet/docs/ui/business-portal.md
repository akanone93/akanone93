# Business Portal

The workspace of companies, shops and partners in a browser, in the frame `WorkspaceLayout` ([extensions](portal-ui-extensions.md) §5), and the small pages that anybody may open without a sign-in. This file holds what is common to all pages, the navigation and the index. The pages themselves stand as cards in [pages/](pages/), in the files whose names begin with `biz-`. Rules of the work behind them: [business](../modules/business.md), [merchants](../modules/merchants.md), [marketplace](../modules/marketplace.md), [identity](../modules/identity.md).

**The idea.** A computer is good for preparing, checking and reading. It is a bad place to release money, because nobody can see whether it has been taken over. The portal therefore prepares, and the phone of the approver releases. A taken computer can disturb and can show something false. It cannot move money, because the phone shows what is true.

## 1. How to read a card

The rows are those of the [operations portal](operations-portal.md) §1. These points differ:

| Item | Meaning here |
|---|---|
| Right in the line under the title | A right of [business](../modules/business.md) §10.2 or [merchants](../modules/merchants.md) §10.2. `company.user` and `shop.user` belong to everybody with an access and are not repeated on the card |
| "signed in" | A person who has signed in and has not chosen an organisation, or for whom the choice does not matter |
| "anyone" | A page without a sign-in |
| (`phone`) after an operation | The operation asks for `approve`: the question goes to the trusted phone of the person (§2.3) |
| (`phone+`) after an operation | The operation asks for `approve+`: the phone and a second proof there, for example the PIN |
| No mark after an operation | The signed-in browser is enough, because the operation prepares, reads or stops |

The mark names what the action of the card needs. Where another answer to the same question needs less, for example declining, the card names this answer without a mark.

Numbers `BP-n` are names and have gaps. A new page takes a free number; a number is never used again.

## 2. Behaviour of every page

### 2.1 What holds as in the operations portal

| Subject | [Operations portal](operations-portal.md) | Differs here |
|---|---|---|
| Opening | §2.1 | No reason is asked for. The title of the browser tab names the kind of page only |
| Empty, unknown, refused, broken | §2.2 | Texts are those for customers from the error register. For a missing right: "This needs the right to …. An administrator of the company gives it" |
| Lists | §2.3 | No export from a list; files for accounting are made on BP-40 and BP-81 |
| Records | §2.4 | — |
| Forms | §2.6 | Kept on the server are only invoices, files and applications, because their modules have a draft. Everything else ends with the page |
| Language, keyboard, paper | §2.8 | A printed page names the company |

### 2.2 For whom the person acts

1. The organisation is chosen after the sign-in (BP-02). The choice opens a session with the rights in this organisation alone (`IDN-060`). A company, its shops and its partner record are one choice.
2. The name of the company stands in the header of every page, on every sheet and on every printed page and file. It is written out, never shortened, so that a person who works for several companies does not mix them up.
3. A change of organisation closes the open one. Other tabs of the browser stop, empty themselves and say: "This browser now acts for Sample Trading PLC".
4. After `business.sessionIdle` without action the session ends. Two minutes before, a line at the top shows the time. At the end the page is emptied, also in the memory of the browser. After a new sign-in the last address opens again, without its unsent values.
5. A person without rights in any organisation sees BP-02 with "No organisation" and the way to BP-84.

### 2.3 Asking the phone

Every action with a mark goes through the part `PhoneSheet` ([extensions](portal-ui-extensions.md) §9.2).

1. The page asks with `identity.PrepareApproval`. The sheet opens with the content as the module has written it, the name of the company and the sentence "Look at your phone. Compare receiver and amount there. Only what the phone shows counts".
2. The page behind the sheet stands still. No second question can be asked while one is open.
3. The page waits with `identity.GetApproval` and learns nothing but the state.
4. When the answer is yes, the page repeats its request by itself and shows what the module answers. Only this answer decides about the words "Handed in", "Approved", "Paid" or "Changed".

| State | The sheet says | Offers |
|---|---|---|
| `open` | "Confirm on your phone", with the time left | "Cancel"; after 20 s "No message on the phone?" |
| `review` | "This is being checked first. It can take some minutes" | "Cancel" |
| `partial` | "One more proof is needed", with the ways that are possible | "Cancel" |
| `granted` | "Confirmed. The request is being sent" | — |
| `used` | The answer of the module, for example "Handed in. Two persons have to agree" | "Close" |
| `refused` | "Refused on the phone. Nothing was sent" | "Close", and "That was not me", which opens BP-09 |
| `cancelled` | "Withdrawn. Nothing was sent" | "Close" |
| `expired` | "No answer came in time. Nothing was sent" | "Ask again" |

"No message on the phone?" explains three steps: open the app, where the question stands at the top (`identity.ListOpenApprovals`); check that the phone has a connection; for a single payment, approve on USSD (`BUS-122`). It offers no way around the phone.

If the receiver or the amount on the phone differs from the page, then the sheet has told the person what to do: refuse on the phone, close the browser, call the number on the card or in the app. A question on the phone that nobody has asked for is answered there with "This was not me", which blocks the access at once.

If the browser closes after the yes and before the request has gone out, then nothing is sent. The phone says so (`IDN-094`), and at the next opening the page says: "The payment to … was confirmed but not sent. Prepare it again". It is never sent later by itself.

### 2.4 Who does what, and where

| Step | Who | Where | Proof |
|---|---|---|---|
| Prepare: payment, file, supplier, invoice | A user with the right to create | Portal, app, company software | Session |
| Hand in what others decide about | The same user | Portal or app | Phone |
| Decide about a payment, a file, a standing order | Approvers, never the creator (`BUS-011`) | Question in the portal, answer on the phone; or in the app; single payments on USSD | Phone of each approver |
| Confirm a supplier, a user, a rule | A second administrator or approver | As above | Phone with a second proof |
| Decline, withdraw, pause, stop | Anybody with the right for the matter | Portal, app | Session, because nothing can leave by it |
| Carry out | `movement`, with permit of the guard | — | Evidence of all approvers, checked again by the guard |

### 2.5 Files

1. The browser sends a file as it is, with its length and digest. It neither opens it nor shows a preview.
2. The server checks the type by the content, scans it and reads it in a process of its own (`SCR-060`). The page shows the four steps and the number of lines done.
3. Leaving the page stops nothing. BP-20 shows the file with its state.
4. Lines, faults and warnings on the page are those that the server has read. A correction is made in the line and checked again at once.
5. Every file that leaves the system is made by the server and stands in the record of actions (`BUS-091`).

### 2.6 What the portal never does

| It never | Instead |
|---|---|
| Asks for a PIN, a password, a code by SMS or a card number | The phone |
| Releases money with a click, a key press or a passkey | The phone of the approver (`IDN-093`) |
| Shows the whole account number of somebody else after it has been saved | Name, bank and last four digits |
| Opens an address that stands in a message, a request, a file or a name | The address is text |
| Asks to install a program or to share the screen | The help says that nobody from the institution ever asks for it (`SCR-085`) |
| Hurries: "urgent", "only today", a red countdown | The time left, in the ordinary text colour |

These sentences stand in plain words on BP-07 as well. A page that breaks one of them is not this portal, and a user can recognise that.

## 3. Navigation

| Group | Entry | Further pages, as tabs of the entry |
|---|---|---|
| — | Overview BP-03 | — |
| — | Waiting for me BP-04 | — |
| Payments | Payments BP-15 | Standing orders BP-16, Money asked back BP-17 |
| Payments | Files BP-20 | — |
| Payments | Suppliers BP-21 | Saved receivers BP-23 |
| Income | Invoices BP-26 | Without an invoice BP-29 |
| Income | Collections BP-30 | — |
| Income | Requests BP-32 | — |
| Income | Debit mandates BP-33 | — |
| Money | Accounts BP-36 | — |
| Money | Cash position BP-39 | — |
| Money | Statements BP-40 | Delivery BP-41 |
| Money | Loans BP-42 | — |
| Shops | Sales BP-48 | Payments BP-49, Disputes BP-58 |
| Shops | Take a payment BP-51 | — |
| Shops | Shops BP-52 | Persons BP-54, Links BP-55, Price list BP-56 |
| Shops | Settlement BP-57 | — |
| Shops | Merchant BP-60 | — |
| Partner | Partner BP-64 | — |
| Partner | Mini apps BP-66 | — |
| Partner | Payments BP-68 | Statement BP-70 |
| Partner | Requests to delete data BP-69 | — |
| Partner | Keys and test area BP-71 | — |
| Company | Team BP-74 | Yearly review BP-77 |
| Company | Approval rules BP-78 | Changes BP-79 |
| Company | Company software BP-80 | — |
| Company | Record of actions BP-81 | — |
| Company | Protection BP-11 | — |
| Company | Company BP-82 | — |
| — | Messages BP-06 | — |
| — | Help BP-07 | Complaints and disputes BP-08, Report a fraud BP-09 |

- An entry, tab or group that the person cannot open is not shown. A bookkeeper sees about ten entries, a cashier four, an owner of a small shop about twelve.
- Counts stand at "Waiting for me" and "Messages" only.
- The name of the person in the header opens the own profile BP-10; the name of the company opens BP-02.
- For administrators the header holds the word "Stop". It opens BP-11 from every page, so that nobody has to search for it in a bad moment.
- The find box finds pages, actions and complete references of the own company. Words are compared in the browser and are not sent.

## 4. What an ID opens

| ID | Page | ID | Page |
|---|---|---|---|
| Movement reference, `mov_` | BP-05 with an order of the company, otherwise BP-38; for a payment in a shop BP-50 | `blk_` | BP-19 |
| `inv_` | BP-27 | `sch_`, `mnd_` | BP-16 |
| `req_` | BP-32 | `wal_`, `acc_` | BP-37 |
| `lon_` | BP-44 | `app_` | BP-43 or BP-84 by its kind |
| `mer_` | BP-60 | `sto_`, `til_`, `qrc_` | BP-53 |
| `lnk_` | BP-55 | `stb_` | BP-57 |
| `mna_` | BP-66 | `ptn_` | BP-64 |
| `cmp_`, `dsp_` | BP-08; a dispute of a customer BP-58 | `cnv_` | BP-07 |
| `frp_` | BP-09 | `msg_` | BP-06 |

An ID whose page the person cannot open is plain text. A reference of another company gives the same answer as one that does not exist.

## 5. Index

### 5.1 Start, approvals, messages, help, protection: [pages/biz-own.md](pages/biz-own.md)

| Page | Name | Address | Layout |
|---|---|---|---|
| BP-01 | Sign-in | `/sign-in` | Sign-in |
| BP-02 | For whom | `/choose` | List |
| BP-03 | Overview | `/` | Overview |
| BP-04 | Waiting for me | `/waiting`, `/waiting/:id` | Workbench |
| BP-05 | Payment | `/orders/:id` | Record |
| BP-06 | Messages | `/messages`, `/messages/:id` | List |
| BP-07 | Help | `/help`, `/help/articles/:id`, `/help/conversations/:id` | List |
| BP-08 | Complaints and disputes | `/help/cases`, `/help/cases/new`, `/help/cases/:id` | List |
| BP-09 | Report a fraud | `/help/fraud`, `/help/fraud/:id` | Steps |
| BP-10 | My profile | `/me` | Dossier |
| BP-11 | Protection | `/protection` | Overview |
| BP-12 | Question of the institution | `/questions/:id` | Steps |

### 5.2 Payments, files, suppliers: [pages/biz-payments.md](pages/biz-payments.md)

| Page | Name | Address | Layout |
|---|---|---|---|
| BP-14 | New payment | `/payments/new` | Steps |
| BP-15 | Payments | `/payments` | List |
| BP-16 | Standing orders | `/payments/standing`, `/payments/standing/:id` | List |
| BP-17 | Money asked back | `/payments/recalls` | List |
| BP-18 | New file | `/files/new` | Steps |
| BP-19 | File | `/files/:id` | Record |
| BP-20 | Files | `/files` | List |
| BP-21 | Suppliers | `/suppliers` | List |
| BP-22 | Supplier | `/suppliers/:id` | Record |
| BP-23 | Saved receivers | `/payments/receivers` | List |

### 5.3 Invoices, collections, requests: [pages/biz-income.md](pages/biz-income.md)

| Page | Name | Address | Layout |
|---|---|---|---|
| BP-26 | Invoices | `/invoices` | List |
| BP-27 | Invoice | `/invoices/:id` | Record |
| BP-28 | Write an invoice | `/invoices/new`, `/invoices/:id/edit` | Editor |
| BP-29 | Payments without an invoice | `/invoices/unmatched` | Workbench |
| BP-30 | Collections | `/collections` | List |
| BP-31 | Collection | `/collections/:id` | Record |
| BP-32 | Requests for money | `/requests` | List |
| BP-33 | Debit mandates of payers | `/mandates` | List |

### 5.4 Accounts, statements, loans: [pages/biz-money.md](pages/biz-money.md)

| Page | Name | Address | Layout |
|---|---|---|---|
| BP-36 | Accounts | `/accounts` | Overview |
| BP-37 | Account | `/accounts/:id` | List |
| BP-38 | Entry | `/entries/:id` | Record |
| BP-39 | Cash position | `/position` | Overview |
| BP-40 | Statements | `/statements` | List |
| BP-41 | Delivery | `/statements/delivery` | Record |
| BP-42 | Loans | `/loans` | List |
| BP-43 | Loan application | `/loans/apply`, `/loans/applications/:id` | Steps |
| BP-44 | Loan | `/loans/:id` | Record |

### 5.5 Shops: [pages/biz-shops.md](pages/biz-shops.md)

| Page | Name | Address | Layout |
|---|---|---|---|
| BP-48 | Sales | `/sales` | Overview |
| BP-49 | Payments in shops | `/sales/payments` | List |
| BP-50 | Payment in a shop | `/sales/payments/:id` | Record |
| BP-51 | Take a payment | `/sales/till` | Record |
| BP-52 | Shops | `/shops` | List |
| BP-53 | Shop | `/shops/:id` | Dossier |
| BP-54 | Persons in shops | `/shops/persons` | List |
| BP-55 | Payment links | `/shops/links` | List |
| BP-56 | Price list | `/shops/prices` | Editor |
| BP-57 | Settlement | `/settlement`, `/settlement/:id` | List |
| BP-58 | Disputes of customers | `/sales/disputes`, `/sales/disputes/:id` | List |
| BP-59 | Online shop | `/shops/:id/online` | Dossier |
| BP-60 | Merchant | `/merchant` | Dossier |
| BP-61 | Become a merchant | `/merchant/apply` | Steps |

### 5.6 Partner: [pages/biz-partner.md](pages/biz-partner.md)

| Page | Name | Address | Layout |
|---|---|---|---|
| BP-64 | Partner | `/partner` | Overview |
| BP-65 | Become a partner | `/partner/apply` | Steps |
| BP-66 | Mini apps | `/partner/apps`, `/partner/apps/:id` | Dossier |
| BP-67 | Version | `/partner/versions/:id`, `/partner/versions/new` | Record |
| BP-68 | Partner payments | `/partner/payments` | List |
| BP-69 | Requests to delete data | `/partner/data-requests` | List |
| BP-70 | Partner statement | `/partner/statement` | Record |
| BP-71 | Keys and test area | `/partner/keys` | Dossier |

### 5.7 Team, rules, company: [pages/biz-company.md](pages/biz-company.md)

| Page | Name | Address | Layout |
|---|---|---|---|
| BP-74 | Team | `/team` | List |
| BP-75 | User | `/team/:id` | Dossier |
| BP-76 | Invite | `/team/new` | Steps |
| BP-77 | Yearly review | `/team/review` | Workbench |
| BP-78 | Approval rules | `/rules` | Editor |
| BP-79 | Changes | `/rules/changes`, `/rules/changes/:id` | Change |
| BP-80 | Company software | `/software` | Dossier |
| BP-81 | Record of actions | `/record` | List |
| BP-82 | Company | `/company` | Dossier |
| BP-83 | Close the company account | `/company/close` | Steps |
| BP-84 | Open a company account | `/apply`, `/apply/:id` | Steps |

### 5.8 Pages without a sign-in: [pages/biz-public.md](pages/biz-public.md)

| Page | Name | Address | Layout |
|---|---|---|---|
| BP-90 | Check a document | `/verify`, `/verify/:code` | Record |
| BP-91 | Invoice by link | `/i/:code` | Record |
| BP-92 | Pay a shop | `/pay/:code` | Record |
| BP-93 | Open in the app | `/open/:kind/:code` | Record |
| BP-94 | Stop an account | `/stop`, `/stop/keep/:code` | Steps |
| BP-95 | Fees, help, state | `/info`, `/info/fees`, `/info/help/:id` | List |

## 6. Operations without a page

Operations that a company, a merchant or a partner may call and that stand on no page. An operation that is missing in the cards and in this table fails the check (`PRT-501`).

| Operations | Used by | Why not in the browser |
|---|---|---|
| `movement.ApproveWithPin` | App | The PIN is typed only on the protected screen of the app (`SCR-074`) |
| `message.RegisterPushAddress`, `ReportShown` | App | The browser gets no push messages; new ones appear while the page is open |
| `merchant.RequestByCustomerCode`, `StartCardPayment` | App, terminal | Need a camera or a card reader that the institution trusts |
| `business.ApiCreatePayment`, `ApiUploadFile`, `ApiGetStatus` | Company software | Signed with the key of the software (`BUS-100`) |
| `merchant.CreateOnlinePayment`, `GetOnlinePayment`, `CancelOnlinePayment`, `RefundOnlinePayment` | Server of an online shop | Signed with the key of the shop (`MER-090`) |
| `market.ExchangeCode`, `GetProfile`, `ConfirmDeletion`, `RequestPayment`, `GetPaymentState`, `CancelPayment`, `RefundPayment`, `ChargeMandate` | Server of a partner | Signed with the key of the partner (`MKT-040`) |
| `movement.Quote`, `SubmitContainer`, `GetContainer`, `Get`, `GetByReference`, `List`, `Cancel`, `DecideApproval` | Modules | The page calls the operation of the module that owns the matter |
| `party.AddRelation`, `AcceptRelation` | Module `business` | Users are invited and accept with operations of `business` |

## 7. How a page is built

1. Read the [extensions](portal-ui-extensions.md) §2, §6 to §9 and §15, §2 of this file, the card, and in each named module the operations, errors and rights.
2. `make wallet-gen` makes from all cards the register `pages.gen.ts` (number, addresses, layout, right, operations with their mark) and from the interface descriptions the client code. The register feeds the navigation, the find box, the guard of each address and the tests.
3. One folder for each page: `wallet/portal/business/src/areas/<file>/<number>/` with `page.tsx`, `data.ts` (all calls), `page.test.tsx` and `page.e2e.ts`. Texts have the keys `portal.<number>.<name>` in the catalogue.
4. The pages of [pages/biz-public.md](pages/biz-public.md) are a program of their own, `wallet/portal/public/`, with its own origin and its own small set of kit parts. It is served by the part `business` like the portal, and shares no code with it that knows sessions.
5. A part that is missing in the kit is added to the kit first, by the rules of [extensions](portal-ui-extensions.md) §16.
6. Tests: the states of §2.1, every state of §2.3 for each action with a mark, each sentence of the rows Rules and Faults, the rights of `PRT-580`, the picture comparison of `PRT-582`.
7. If the card cannot be followed, the procedure of [conventions](../conventions.md) §7 applies. The card and the page change in the same pull request.

## 8. Requirements

### 8.1 Pages

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `PRT-500` | The rules `PRT-001`, `PRT-003` to `PRT-005`, `PRT-010` to `PRT-015`, `PRT-020`, `PRT-021`, `PRT-023`, `PRT-030`, `PRT-033`, `PRT-042`, `PRT-044` to `PRT-046`, `PRT-060` and `PRT-062` of the [operations portal](operations-portal.md) **MUST** hold here too, with the differences of §2.1. | E, C | Medium | SPEC |
| `PRT-501` | The register of pages **MUST** carry the marks of the cards. A mark that differs from the approval in the table of the module, and an operation of a company, merchant or partner that stands neither on a card nor in §6, **MUST** fail the check in CI. | C | High | WIP |

### 8.2 For whom, and with which right

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `PRT-510` | The name of the organisation **MUST** stand in the header of every page, on every `PhoneSheet`, on every printed page and in every file that the portal hands out. | E | High | WIP |
| `PRT-511` | The portal **MUST** show a page, part or action only if a right of the person opens the operation behind it (`BUS-019`, `MER-016`). The module **MUST** refuse the operation for everybody else, whatever the portal shows. | S, E | High | WIP |
| `PRT-512` | When the organisation is changed or the session ends in one tab, all other tabs of the browser **MUST** stop within 2 s, empty themselves and name the organisation for which the browser now acts. A form that was open in such a tab **MUST NOT** be sent for the new one. | S, E | High | WIP |
| `PRT-513` | Tab title, address, history of the browser, messages of the browser and the clipboard **MUST NOT** receive a name, an amount, an account number or a payment text from the portal, except a value that the person copies with a button. | S, E | High | WIP |
| `PRT-514` | The page **MUST** show the time left from 2 min before the end of a session. At the end it **MUST** remove all values from the page and the memory of the browser. | S, E | Medium | WIP |
| `PRT-515` | For a person with `company.manage` the emergency stop **MUST** be reachable from every page in at most two steps, also with the keyboard alone, and **MUST** work while other parts of the page fail. | E, F, A | High | WIP |

### 8.3 Asking the phone

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `PRT-520` | Every operation with a mark **MUST** be called through `PhoneSheet` and nowhere else. The portal **MUST NOT** contain a field for a PIN, a password or a code, and **MUST NOT** offer a passkey for a release or a change. | S, C, E | High | SPEC |
| `PRT-521` | While a question is open, the page **MUST** hold its content unchanged and **MUST NOT** open a second question in this session. If the content has changed on the server, then the question **MUST** be cancelled and the page **MUST** say what changed. | E, F, S | High | SPEC |
| `PRT-522` | The sheet **MUST** show the content that the module has written, not the fields of the form, and **MUST** say that only what the phone shows counts and what to do if it differs. | S, E | High | SPEC |
| `PRT-523` | After `refused`, `cancelled` or `expired` the sheet **MUST** say that nothing was sent. A new question **MUST** need a press of the person, and after three expired questions in a row the sheet **MUST** offer the help instead. | E, S | High | SPEC |
| `PRT-524` | Orders **MUST** be decided one at a time, each with a question of its own (`IDN-079`). The page **MUST NOT** offer one confirmation for several orders; for many payments it **MUST** offer a file. | S, E | High | SPEC |
| `PRT-525` | If the browser closes or loses its connection after a yes, then the portal **MUST NOT** send the request later by itself. At the next opening of the page it **MUST** say that the action was confirmed and not carried out. | F, E | High | SPEC |
| `PRT-526` | The words "Handed in", "Approved", "Paid", "Received" and "Changed" **MUST** come only from the answer of the module, never from the state of the question. If the answer is missing, then the page **MUST** say "Not known yet" and ask again with the same idempotency key. | F, E | High | SPEC |

### 8.4 Data on the screen

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `PRT-530` | A person without `company.salary.view` **MUST** see of a salary file only kind, number of lines, total, day and state, also in searches, in the record of actions, in messages and in the answer of the server. | S, E | High | WIP |
| `PRT-531` | A text, name or amount that a person searches for **MUST** go to the server only inside the request, and **MUST NOT** be in an address. A list **MUST** be searched in the page only when it has been read to its end. | S, E | High | WIP |
| `PRT-532` | Files with rows **MUST** be made only by the server, through the operations named on the card. The portal **MUST NOT** make one in the browser. | S, E | High | WIP |
| `PRT-533` | The full account number of a supplier or receiver **MUST** be visible only while the person who enters it has the form open. Afterwards every page **MUST** show name, bank and the last four digits. | S, E | High | SPEC |

### 8.5 Files

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `PRT-540` | The browser **MUST** send a file unread, with length and digest. Every line, sum and fault on the page **MUST** come from the server. | S, E | High | WIP |
| `PRT-541` | An upload that was interrupted **MUST** be refused as a whole or continued from the last complete part. A file **MUST NOT** appear with fewer lines than it has. | F, E | High | SPEC |
| `PRT-542` | The page of a file with 10,000 lines **MUST** show the first screen within 2.5 s and scroll without dropped frames (`QLT-009`). | L | Medium | SPEC |

### 8.6 Keys and test areas

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `PRT-550` | Fields for keys **MUST** take only public keys and certificates. If a text contains a private key, then the portal **MUST** refuse it before it leaves the browser, the server **MUST** refuse it as well and store nothing of it, and the page **MUST** say that this key has to be replaced. | S, E | High | WIP |
| `PRT-551` | Every page, code, link and file of a test shop or test area **MUST** carry the badge "Test". A test code **MUST NOT** be payable with real money, and a live one **MUST NOT** be payable in the test. | S, E | High | SPEC |
| `PRT-552` | An operation for company software, online shops or partner servers **MUST** be refused to a browser session, and an operation of a page **MUST** be refused to such a key. | S, C | High | SPEC |

### 8.7 Pages without a sign-in

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `PRT-560` | The pages without a sign-in **MUST** be a program of their own at an origin of their own. They **MUST NOT** use a session, a cookie or a store of the browser, and **MUST NOT** load anything from another origin. | S, C | High | WIP |
| `PRT-561` | They **MUST NOT** ask for a PIN, a password, a code or a card number. The only personal fields **MUST** be those of the page that stops an account (BP-94), and they **MUST** be emptied after sending. | S, E | High | WIP |
| `PRT-562` | For an unknown, an ended and a foreign code the answer **MUST** be the same in words, status and time. Tries **MUST** be limited for each network address and each code space. | S, L | High | WIP |
| `PRT-563` | They **MUST** show nothing about a person or company beyond what stands on the document, invoice or link itself, **MUST** forbid search engines to list them, and **MUST** send no referrer to another page. | S, E | High | WIP |
| `PRT-564` | They **MUST NOT** start a payment. "Pay in the app" **MUST** only open the app with fields filled in (`SCR-062`), and "Back to the shop" **MUST** lead only to the registered address of the shop. | S, E | High | WIP |
| `PRT-565` | Each of them **MUST** transfer at most 150 KB and show its main content within 5 s on a connection of 400 kbit/s with 400 ms delay. | L, A | Medium | SPEC |

### 8.8 Rights and rules in words

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `PRT-570` | Before a change of rights, users or rules is handed in, and again for the second administrator, the page **MUST** say in words what each person concerned can do alone and what any two persons can do together, before and after the change, as answered by `business.TryRules` (`BUS-025`). | E, U | High | SPEC |
| `PRT-571` | Suspending a user **MUST** be possible from BP-74 in at most two steps, and the page **MUST** say when it has taken effect. | E | High | SPEC |

### 8.9 Proof

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `PRT-580` | For every right of the tables in [business](../modules/business.md) §10.2 and [merchants](../modules/merchants.md) §10.2, alone, together with the user right, and for each model of BP-76, a test **MUST** open every page and call every operation of the cards. What is allowed **MUST** be computed from the tables; everything else **MUST** be refused by the module itself. | S, E | High | SPEC |
| `PRT-581` | A test **MUST** put an intruder into the part `business` who changes pages, contents and answers at will. No payment **MUST** be possible whose content differs from what the phone of an approver has shown, and no right **MUST** grow. | S, F | High | SPEC |
| `PRT-582` | Each page **MUST** have end-to-end tests for its rules and faults, for an empty and a full answer, and a picture comparison at 360 and 1280 px in both directions. | E, A | Medium | SPEC |
| `PRT-583` | Every action with a mark **MUST** be tested against all eight states of an approval, against a browser that closes after the yes, and against an answer of the module that is lost. | F, E | High | SPEC |

## 9. Acceptance examples

| ID | Given | When | Then |
|---|---|---|---|
| `PRT-501/a` | `business.SuspendUser` stands on a card without a mark | CI runs | The check fails: the module asks for `approve`, the card names no phone |
| `PRT-511/a` | A bookkeeper with `company.invoices.create` only | Opens the address of BP-21 | "This needs the right to see suppliers. An administrator of the company gives it"; the call of the browser is refused with `WLT-2150` |
| `PRT-512/a` | Two tabs for company A, one with an unsent payment | The person changes to company B in the other tab | Within 2 s the first tab is empty and says for whom the browser acts; the payment cannot be sent |
| `PRT-520/a` | A signed-in session of an approver on a computer that an attacker controls | The attacker calls `business.DecideApproval` without evidence, then with the session only, then with a passkey | `WLT-0012` each time; no vote exists |
| `PRT-522/a` | A harmful extension of the browser changes the form from ETB 12,000 to ETB 120,000 before it is sent | The person hands in | Sheet and phone show ETB 120,000, because the module wrote the content; the person refuses on the phone; nothing was sent |
| `PRT-523/a` | A question has expired | The person waits | "No answer came in time. Nothing was sent"; no second question appears on the phone until "Ask again" is pressed |
| `PRT-524/a` | Seven payments wait for one approver | The approver works through them | Seven questions on the phone, one after the other; after each the next payment opens |
| `PRT-525/a` | An approver says yes on the phone; the laptop is closed in the same second | The laptop is opened after 10 min | Phone and page say that nothing was sent; the payment still waits for this approver |
| `PRT-526/a` | The connection is lost after the state `granted` | 30 s pass | "Not known yet"; after the return the same request is repeated with the same key; exactly one vote exists |
| `PRT-530/a` | A user with `company.files.view` but not `company.salary.view` | Reads the answer of the server for a salary file | It holds kind, number, total, day and state, and no line, name or account |
| `PRT-541/a` | The connection breaks after 6,000 of 10,000 lines | The person opens BP-20 | The file is not there, or the upload continues; a file with 6,000 lines does not exist |
| `PRT-550/a` | An owner pastes the secret half of a key pair, with the header line of a PEM file, as the key of the online shop | "New key" is pressed | The text does not leave the browser; the page says that this key has to be replaced, because it was copied |
| `PRT-562/a` | An invoice link that ended yesterday, and an invented one | Both are opened 1,000 times | Same words, same status; the times differ by less than their own spread |
| `PRT-564/a` | An attacker changes the return address in the address line of a checkout page | The buyer presses "Back to the shop" | The page leads to the registered address of the shop |
| `PRT-570/a` | An administrator gives the preparer of payments the right to approve | The change is tried | "This person could then enter a supplier and pay it alone up to ETB 50,000"; the second administrator reads the same sentence |
| `PRT-581/a` | An intruder in the part `business` answers every page with false balances and asks for approvals of own payments | Approvers use the portal as usual | Phones show the true receivers; refused questions are signals for the watch; no money leaves |

## 10. Decisions taken here

| Decision | Reason | How to change it |
|---|---|---|
| The browser prepares, the phone releases | A computer that is taken over looks healthy. The phone has a key in its hardware and shows the content itself | `IDN-079`, `IDN-093` |
| No "approve all" | One confirmation for many payments is where fraud hides. A file has a check, a total and one content | `PRT-524` |
| Nothing is sent later after a closed browser | Two hours later nobody expects the payment any more | `PRT-525` |
| Stopping needs only the session | A wrong stop costs a call; a stop that comes late costs the money | `BUS-003`, `TRS-014` |
| Rights are explained as sentences about persons | "Can enter a supplier and pay it alone" is understood; a table with 28 rights is not | `PRT-570` |
| Companies, shops and partners share one portal | Many are two or three of them at once; one sign-in, one team, one record of actions | §3 |
| Pages without a sign-in are a separate program | What anybody can open must not carry code or memory of a session | `PRT-560` |
| The portal says what it never does | People recognise an imitation by what it asks for | §2.6 |
| The stop page offers no way with a stop code | `PRT-561` and the order of the pages refuse every code; the card BP-94 names one, so the stricter reading holds | Say in `PRT-561` that the stop code is the exception |
| A public request carries no pass, and a stop is called received only where the server says so or answers `WLT-2405` | There is no session; an unknown outcome stays unknown | `PRT-560`, `TRS-015` |
| A typed code of up to 16 characters is a short code, a longer one the token | BP-90 has one address for both | Two addresses on the card |
| Sign-in is by passkey alone | No interface gives the page the number after a scan, and the portal has no part that draws the code | `identity.StartSignIn` and a drawing part |
| An operation with a mark is refused before a question is asked | No interface says how the repeated request carries its approval ID, and none withdraws a question | Name both; then `CARRY` in `business/src/phone.ts` |
| A session ends after 5 min without use | `business.sessionIdle` cannot be read by the portal; the shortest value holds | Give the value in an answer |
