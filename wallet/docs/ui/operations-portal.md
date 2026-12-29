# Operations Portal

The workspace of the staff of an institution, in the frame `WorkspaceLayout`, and the safety console of the watch, in the frame `SafetyFrame` ([extensions](portal-ui-extensions.md) §5). This file holds what is common to all pages, the navigation and the index. The pages themselves stand as cards in [pages/](pages/). Rules of the work behind them: [operations](../modules/operations.md), [staff](../modules/staff.md), [watch](../modules/watch.md).

What the portal is not: a second place for rules. Every rule about money, rights, limits and customers is enforced by a module. The portal makes the work quick, shows what is true, and shows it before somebody signs.

## 1. How to read a card

| Row | Meaning |
|---|---|
| Line under the title | Addresses, with IDs after a colon · layout of [extensions](portal-ui-extensions.md) §6 · right that opens the page. With "or" one right is enough, with "and" both conditions count |
| Reads | Operations that the page calls when it opens. "with" and a right: this part is read and shown only if the person has the right; without it the part is left out, without a gap |
| Shows, Sections, Steps | Parts in their order, the most important first. A name in code letters such as `Waterfall` is a part of the kit |
| Filters, Columns | In their order on the page. The first column names the record and stays in sight |
| Actions, Decisions | Text on the control, operation, class. Two classes: the higher one counts above the step of the action or where the change loosens a protection ([operations](../modules/operations.md) §17) |
| Rules | What differs from §2 or needs special care |
| Faults | Faults that the page treats in a way of its own; all others follow §2.2 |
| Phone | Deviation from the layout on a phone |

An action needs the right that opens its operation in the permission table of its module. The card names the right only where it differs from the one of the page and is easily missed.

Numbers `OP-n` and `SC-n` are names and have gaps. A new page takes a free number; a number is never used again.

## 2. Behaviour of every page

### 2.1 Opening

1. The frame, the title and the outlines of the parts are there at once, in their final size.
2. Each part reads on its own. Nothing waits for the slowest part, and nothing moves when it arrives.
3. A page with data of a customer first asks for the reason of the view, unless one is open for this customer.
4. The title of the browser tab names the kind of page and the ID, never a person.

### 2.2 Empty, unknown, refused, broken

| Case | The page shows |
|---|---|
| Nothing exists yet | One sentence about what will stand here and who creates it |
| The filter leaves nothing | "Nothing with this filter" and "Remove the filter" |
| The right covers nothing | "Nothing in your area", with the area of the right |
| The source does not answer | "Not known, last value 14:02" with a dashed line; "Try again" |
| The right is missing | "This page needs the right …" with the name of the right and "Ask your head of unit". Whether the record exists is not said |
| An operation fails | Text of the error for staff, its code, time and reference of the request, all in one line that can be copied |
| The service level forbids it | The action stays visible, disabled, with the level and since when |
| The connection is lost | A line at the top; all values stay with their time; all actions wait |

### 2.3 Lists

- 50 rows at a time. The next ones are read before the end is reached. The place is kept when a record is opened and left.
- `Enter` or a click opens the row, `Ctrl` with a click opens it in a new tab. `J` and `K` move.
- Filters stand in one line above the table and in the address as codes. A set of filters can be saved under a name.
- New rows wait behind "12 new".
- Holders of `wallet.ops.export` see "Export", which opens OP-106 with the same filters.
- On a phone each row is a card with the first column, the state and two more columns.

### 2.4 Records

- The title holds the short number, the state and at most three actions; further actions are in one menu.
- The first block answers the main question of the page in one sentence or one picture, for example where the money is.
- Every ID opens its record (§4).
- A history with source and time stands at the end of every record.
- A value that changed while the page was open is marked until it has been looked at.

### 2.5 Actions

| Step | `S0` | `S1` | `S2` | `S3` | `S4` |
|---|---|---|---|---|---|
| Reason | code, text where the code asks | same | same | same | same |
| Values | those that the action needs | same | same | same | same |
| Effect | one sentence | what changes, message to the customer | same, and what it would have done where a trial exists | same | same |
| Signature of the person who starts | — | `SignSheet` | `SignSheet` | `SignSheet` | `SignSheet` |
| Approving signature | — | — | on OP-06 | in the safety console | same, then the waiting time |
| Afterwards | done at once | done at once | OP-06 stays open and shows who can sign, as roles | same | same, with the time at which it acts |

An answer to a queue item uses the decision dock instead of the sheet where the class is `S1` (`UIX-034`). The page says after every action what has happened and what the customer has been told.

### 2.6 Forms

- Rules of a field come from the interface description of the operation and are shown when the field is left.
- The first field with a fault gets the focus, and a list of faults stands above the form.
- Drafts lie on the server. Leaving a page with something unsent asks once.
- Amounts are typed with the decimals of their currency and are repeated in words from `staff.moneyStep` on.

### 2.7 Customer view

- One view belongs to one customer, one reason and one tab. `SubjectBar` names the customer on every page of the view.
- Two minutes before the end the bar shows the time. "Continue" is offered if the reason still holds.
- At the end the page is emptied, also in the memory of the browser.
- What the customer will see about this view stands under the bar: "The customer will see: support, 22 December 14:10, reason: call".

### 2.8 Language, keyboard, paper

As in [extensions](portal-ui-extensions.md) §11 to §14. Help for the page opens with `F1` or "?" in the header and comes from the texts of the release (`OPS-093`).

## 3. Navigation

| Group | Entry | Further pages, as tabs of the entry |
|---|---|---|
| — | Today OP-02 | Wall OP-09, from the find box only |
| — | Work OP-03 | Team OP-04 |
| — | Changes OP-05 | — |
| — | Shift OP-07 | — |
| People | Customers OP-10 | Branch OP-18, Closures OP-16, Duplicates, number claims, deaths OP-17 |
| People | Applications OP-13 | New OP-15 |
| People | Agents OP-20 | Visits OP-23, Confirming persons OP-19 |
| People | Merchants OP-24 | — |
| People | Companies OP-26 | — |
| People | Partners OP-28 | — |
| Money | Movements OP-32 | — |
| Money | Ledger OP-41 | Days and proofs OP-44 |
| Money | Settlement OP-45 | Positions OP-47, Statements OP-50, Comparison OP-51, Differences OP-52, Destinations OP-53, Rates OP-56 |
| Money | Safeguarding OP-49 | Unclaimed money OP-54 |
| Money | Adjustments OP-34 | New OP-36, Bulk actions OP-105 |
| Products | Cards OP-60 | — |
| Products | Loans OP-65 | Applications OP-62 |
| Products | Savings and insurance OP-66 | Groups OP-68 |
| Products | Billers OP-70 | — |
| Products | Offers OP-31 | — |
| Service | Conversations OP-72 | — |
| Service | Complaints and disputes OP-76 | New OP-75, Measures OP-83 |
| Service | Messages OP-79 | Message rules OP-81, Campaigns OP-82 |
| Service | Help and notices OP-77 | Service notices OP-78, Announcements to staff OP-108 |
| Control | Risk OP-84 | Cases OP-85, Rules OP-88, Lists OP-89, Screening OP-90, Reports of suspicion OP-91, Links of staff OP-92, Fraud OP-93 |
| Control | Privacy OP-95 | Holds OP-96, Retention OP-97, Register OP-98, Incidents OP-99 |
| Control | Reports OP-100 | Calendar OP-102, Deliveries OP-104, Exports OP-106 |
| Control | Figures OP-94 | — |
| Control | Audit log OP-107 | — |
| Set-up | Configuration OP-109 | Releases OP-110, Effective value OP-111, Country pack OP-112 |
| Set-up | Fees and limits OP-113 | — |
| Set-up | Texts OP-116 | Journeys OP-118, Insights and access OP-119 |
| Set-up | Features OP-114 | — |
| Set-up | Institution OP-115 | — |
| System | State OP-120 | Jobs OP-121, Sign-in OP-122 |
| System | Connectors OP-123 | Calls OP-125, Files and items OP-126, Conformance OP-127 |
| System | Migration OP-128 | Matches OP-130, Waves OP-131, Launch OP-132, Leaving OP-133 |
| Access | Staff OP-135 | Invite OP-137, Tools OP-141 |
| Access | Roles and rights OP-138 | Review OP-139 |
| Access | Emergency access OP-140 | — |

An entry, a tab or a group that the person cannot open is not shown. Most roles see 8 to 20 entries. All other pages open from a list, a record or the find box. The own profile OP-08 opens from the name in the header.

Counts stand at Work, Changes, Applications, Differences and Risk, and count only what the person can do. They are the only numbers in the navigation.

The console has a flat list of its eleven pages, in the order of their numbers. Persons outside the group `safety` see only those that `SAF-066` opens for them.

## 4. What an ID opens

| ID | Page | ID | Page |
|---|---|---|---|
| Movement reference, `mov_` | OP-33 | `jnl_` | OP-43 |
| `lac_` | OP-42 | `wal_` | OP-48 |
| `pty_` | OP-11 after a reason; for companies OP-27 | `app_` | OP-14, OP-63, OP-21 or OP-25 by its kind |
| `crd_` | OP-61 | `lon_` | OP-64 |
| `sav_` | OP-67 | `grp_` | OP-68 |
| `bil_` | OP-71 | `sch_`, `req_` | OP-69 |
| `agt_` | OP-22 | `mer_`, `sto_`, `til_` | OP-25 |
| `biz_`, `blk_`, `inv_` | OP-27 | `ptn_`, `mna_` | OP-29 |
| `ofr_` | OP-31 | `msg_` | OP-79 in the open customer view |
| `cnv_` | OP-72 | `cas_` | OP-86 |
| `cmp_` | OP-73 | `dsp_` | OP-74 |
| `frp_` | OP-86 | `ntc_` | OP-78 |
| `stb_` | OP-46 | `rec_` | OP-51 |
| `exc_` | OP-52 | `cfg_` | OP-109 |
| `rpt_` | OP-101 | `mig_` | OP-129 |
| `chg_` | OP-06 | `stf_` | OP-136 |
| `aud_` | OP-107 | `ses_`, `dev_` | OP-11, section devices |

An ID whose page the person cannot open is plain text. IDs of the guard and the watch (`prm_`, `itr_`, `cau_`, `stp_`, `fnd_`) are always plain text in the portal and open records only in the console.

## 5. Index

### 5.1 Own work: [pages/own-work.md](pages/own-work.md)

| Page | Name | Address | Layout |
|---|---|---|---|
| OP-01 | Sign-in | `/sign-in` | Sign-in |
| OP-02 | Today | `/` | Overview |
| OP-03 | Work | `/work`, `/work/:kind`, `/work/:kind/:item` | Workbench |
| OP-04 | Queues of the team | `/work/team` | Overview |
| OP-05 | Changes | `/changes` | List |
| OP-06 | Change | `/changes/:id` | Change |
| OP-07 | Shift | `/shift` | Overview |
| OP-08 | Own profile | `/profile` | Editor |
| OP-09 | Wall | `/wall` | Wall |

### 5.2 Customers and applications: [pages/people.md](pages/people.md)

| Page | Name | Address | Layout |
|---|---|---|---|
| OP-10 | Find a customer | `/customers` | List |
| OP-11 | Customer | `/customers/:id`, `/customers/:id/:section` | Dossier |
| OP-12 | Record of a person or organisation | `/customers/:id/record` | Record |
| OP-13 | Applications | `/applications` | List |
| OP-14 | Application | `/applications/:id` | Record |
| OP-15 | Capture an application | `/applications/new` | Steps |
| OP-16 | Closures | `/closures`, `/closures/:id` | List |
| OP-17 | Duplicates, number claims, deaths | `/identity-cases`, `/identity-cases/:id` | List |
| OP-18 | Branch | `/branch` | Steps |
| OP-19 | Agents who confirm persons | `/confirmers` | List |

### 5.3 Agents, merchants, companies, partners: [pages/partners.md](pages/partners.md)

| Page | Name | Address | Layout |
|---|---|---|---|
| OP-20 | Agents | `/agents`, `/agents/outlets` | List |
| OP-21 | Agent | `/agents/:id`, `/agents/:id/:section` | Dossier |
| OP-22 | Outlet | `/outlets/:id` | Record |
| OP-23 | Visits | `/visits`, `/visits/:id` | List |
| OP-24 | Merchants | `/merchants` | List |
| OP-25 | Merchant | `/merchants/:id`, `/merchants/:id/:section` | Dossier |
| OP-26 | Companies | `/companies` | List |
| OP-27 | Company | `/companies/:id`, `/companies/:id/:section` | Dossier |
| OP-28 | Partners | `/partners` | List |
| OP-29 | Partner | `/partners/:id`, `/partners/:id/:section` | Dossier |
| OP-30 | Review of a version | `/partners/:id/versions/:version` | Change |
| OP-31 | Offers | `/offers`, `/offers/:id` | Record |

### 5.4 Money: [pages/money.md](pages/money.md)

| Page | Name | Address | Layout |
|---|---|---|---|
| OP-32 | Movements | `/movements` | List |
| OP-33 | Movement | `/movements/:id` | Record |
| OP-34 | Adjustments | `/adjustments` | List |
| OP-35 | Adjustment | `/adjustments/:id` | Change |
| OP-36 | New adjustment | `/adjustments/new` | Steps |
| OP-41 | Ledger | `/ledger` | List |
| OP-42 | Account | `/ledger/accounts/:id` | Record |
| OP-43 | Journal | `/ledger/journals/:id` | Record |
| OP-44 | Days and proofs | `/ledger/days`, `/ledger/days/:date` | Record |
| OP-45 | Batches | `/settlement/batches` | List |
| OP-46 | Batch | `/settlement/batches/:id` | Record |
| OP-47 | Positions | `/settlement/positions`, `/settlement/positions/:counterparty` | Record |
| OP-48 | Wallet | `/wallets/:id` | Record |
| OP-49 | Safeguarding | `/safeguarding`, `/safeguarding/:date` | Record |
| OP-50 | Statements | `/settlement/statements`, `/settlement/statements/:id` | List |
| OP-51 | Comparison | `/settlement/comparisons`, `/settlement/comparisons/:source/:day` | Record |
| OP-52 | Differences | `/settlement/differences`, `/settlement/differences/:id` | List |
| OP-53 | Payout destinations | `/settlement/destinations` | List |
| OP-54 | Unclaimed money | `/unclaimed`, `/unclaimed/:id` | List |
| OP-55 | Estate | `/estates/:id` | Steps |
| OP-56 | Rates | `/rates` | List |

### 5.5 Products: [pages/products.md](pages/products.md)

| Page | Name | Address | Layout |
|---|---|---|---|
| OP-60 | Cards | `/cards` | Overview |
| OP-61 | Card | `/cards/:id` | Record |
| OP-62 | Loan applications | `/loans/applications` | List |
| OP-63 | Loan application | `/loans/applications/:id` | Record |
| OP-64 | Loan | `/loans/:id` | Record |
| OP-65 | Loans and arrears | `/loans` | List |
| OP-66 | Savings and insurance | `/savings` | Overview |
| OP-67 | Goal, deposit or policy | `/savings/goals/:id`, `/savings/deposits/:id`, `/savings/policies/:id` | Record |
| OP-68 | Group | `/groups`, `/groups/:id` | Record |
| OP-69 | Details of a transfer | `/movements/:id/transfer` | Record |
| OP-70 | Billers | `/billers` | List |
| OP-71 | Biller | `/billers/:id` | Record |

### 5.6 Service: [pages/service.md](pages/service.md)

| Page | Name | Address | Layout |
|---|---|---|---|
| OP-72 | Conversations | `/conversations`, `/conversations/:id` | Workbench |
| OP-73 | Complaint | `/complaints/:id` | Record |
| OP-74 | Dispute | `/disputes/:id` | Record |
| OP-75 | New complaint | `/complaints/new` | Steps |
| OP-76 | Complaints and disputes | `/service/cases` | List |
| OP-77 | Help content | `/help-content`, `/help-content/:code` | Editor |
| OP-78 | Service notices | `/service/notices` | List |
| OP-79 | Deliveries | `/messages`, `/messages/deliveries` | Overview |
| OP-80 | Document | `/documents/:id` | Record |
| OP-81 | Message rules | `/messages/templates`, `/messages/templates/:key` | Editor |
| OP-82 | Campaigns | `/messages/campaigns`, `/messages/campaigns/:id` | Record |
| OP-83 | Measures of the service | `/service/measures` | Overview |

### 5.7 Risk: [pages/risk.md](pages/risk.md)

| Page | Name | Address | Layout |
|---|---|---|---|
| OP-84 | Risk today | `/risk` | Overview |
| OP-85 | Cases | `/risk/cases` | List |
| OP-86 | Case | `/risk/cases/:id` | Record |
| OP-87 | Risk view of a party | `/customers/:id/risk` | Record |
| OP-88 | Rules | `/risk/rules`, `/risk/rules/:id` | Editor |
| OP-89 | Lists | `/risk/lists` | List |
| OP-90 | Screening | `/risk/screening` | List |
| OP-91 | Reports of suspicion | `/risk/suspicion`, `/risk/suspicion/:id` | Record |
| OP-92 | Links of staff | `/risk/staff-links` | List |
| OP-93 | Fraud reports, warnings and notices | `/risk/fraud`, `/risk/fraud/notices` | Overview |

### 5.8 Figures, privacy, reports, audit: [pages/control.md](pages/control.md)

| Page | Name | Address | Layout |
|---|---|---|---|
| OP-94 | Figures | `/figures`, `/figures/:page` | Overview |
| OP-95 | Privacy requests | `/privacy/requests`, `/privacy/requests/:id` | Record |
| OP-96 | Legal holds | `/privacy/holds` | List |
| OP-97 | Retention | `/privacy/retention` | Overview |
| OP-98 | Register of processing | `/privacy/register` | List |
| OP-99 | Data incidents | `/privacy/incidents`, `/privacy/incidents/:id` | Record |
| OP-100 | Reports | `/reports` | List |
| OP-101 | Report run | `/reports/runs/:id` | Record |
| OP-102 | Regulatory calendar | `/reports/calendar` | List |
| OP-103 | Submission | `/reports/submissions/:id` | Change |
| OP-104 | Deliveries to the bank's books | `/reports/deliveries` | List |
| OP-105 | Bulk actions | `/bulk`, `/bulk/:id` | Steps |
| OP-106 | Exports | `/exports`, `/exports/:id` | List |
| OP-107 | Audit log | `/audit` | List |
| OP-108 | Announcements | `/announcements` | List |

### 5.9 Set-up: [pages/setup.md](pages/setup.md)

| Page | Name | Address | Layout |
|---|---|---|---|
| OP-109 | Documents | `/setup/documents`, `/setup/documents/:kind/:name` | Editor |
| OP-110 | Release | `/setup/releases`, `/setup/releases/:id` | Change |
| OP-111 | Effective value | `/setup/values` | List |
| OP-112 | Country pack | `/setup/country` | Record |
| OP-113 | Fees, commission, limits | `/setup/prices`, `/setup/prices/:kind/:name` | Editor |
| OP-114 | Features and maintenance | `/setup/features` | List |
| OP-115 | Institution | `/setup/institution` | Steps |
| OP-116 | Languages, releases and their texts | `/setup/texts` | Editor |
| OP-118 | Journeys | `/setup/journeys`, `/setup/journeys/:id` | Editor |
| OP-119 | Rules of the insights and access measures | `/setup/insights`, `/setup/access` | Overview |

### 5.10 System, connectors, migration: [pages/system.md](pages/system.md)

| Page | Name | Address | Layout |
|---|---|---|---|
| OP-120 | State | `/system` | Overview |
| OP-121 | Jobs and events | `/system/jobs` | List |
| OP-122 | State of the sign-in | `/system/sign-in` | Overview |
| OP-123 | Connectors | `/connectors` | List |
| OP-124 | Connector | `/connectors/:id` | Record |
| OP-125 | Calls | `/connectors/calls`, `/connectors/calls/:id` | List |
| OP-126 | Files and open items | `/connectors/files`, `/connectors/items` | List |
| OP-127 | Conformance | `/connectors/tests` | List |
| OP-128 | Migration runs | `/migration` | List |
| OP-129 | Migration run | `/migration/runs/:id` | Steps |
| OP-130 | Match proposals | `/migration/matches` | List |
| OP-131 | Waves | `/migration/waves` | Overview |
| OP-132 | Launch checklist | `/migration/launch` | List |
| OP-133 | Leaving | `/migration/leaving` | Steps |

### 5.11 Access of staff: [pages/access.md](pages/access.md)

| Page | Name | Address | Layout |
|---|---|---|---|
| OP-135 | Staff | `/access/people` | List |
| OP-136 | Member of staff | `/access/people/:id` | Record |
| OP-137 | Invite | `/access/invite` | Steps |
| OP-138 | Roles and rights | `/access/roles`, `/access/roles/:code` | Record |
| OP-139 | Review of rights | `/access/review` | List |
| OP-140 | Emergency access | `/access/emergency`, `/access/emergency/:id` | Record |
| OP-141 | Tools | `/access/tools` | List |

### 5.12 Safety console: [pages/console.md](pages/console.md)

| Page | Name | Address | Layout |
|---|---|---|---|
| SC-01 | Now | `/` | Safety |
| SC-02 | Stop | `/stop` | Safety |
| SC-03 | Findings | `/findings`, `/findings/:id` | Safety |
| SC-04 | Second look | `/changes`, `/changes/:id` | Change |
| SC-05 | Money | `/money`, `/money/:id` | Safety |
| SC-06 | Evidence | `/evidence` | Safety |
| SC-07 | Damage report | `/reports`, `/reports/:id` | Safety |
| SC-08 | Recovery | `/recovery` | Steps |
| SC-09 | Drills | `/drills` | Safety |
| SC-10 | Guard policy | `/policy` | Change |
| SC-11 | Exits | `/exits` | Safety |
| SC-12 | Sign-in | `/sign-in` | Sign-in |

## 6. How a page is built

1. Read the [extensions](portal-ui-extensions.md) §2, §6 to §9 and §15, §2 of this file, the card, and in each named module the operations, errors and permissions.
2. `make wallet-gen` makes from all cards the register `pages.gen.ts` (number, addresses, layout, right, operations with class) and from the interface descriptions the client code. The register feeds the navigation, the find box, the guard of each address and the tests.
3. One folder for each page: `wallet/portal/operations/src/areas/<file>/<number>/` with `page.tsx`, `data.ts` (all calls), `page.test.tsx` and `page.e2e.ts`. Texts have the keys `portal.<number>.<name>` in the catalogue.
4. A part that is missing in the kit is added to the kit first, by the rules of [extensions](portal-ui-extensions.md) §16.
5. Tests: the states of §2.2, each sentence of the rows Rules and Faults, the roles of `PRT-070`, the picture comparison of `PRT-071`.
6. If the card cannot be followed, the procedure of [conventions](../conventions.md) §7 applies. The card and the page change in the same pull request.

## 7. Requirements

### 7.1 Pages and rights

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `PRT-001` | The register of pages **MUST** be generated from the cards. A page without a card, a card without a page, and a call that the card does not name **MUST** fail the check in CI. | C | Medium | WIP |
| `PRT-002` | The portal **MUST** show a page, part or action only if a right of the person opens the operation behind it (`STF-027`). The module **MUST** refuse the operation for everybody else, whatever the portal shows. | S, E | High | WIP |
| `PRT-003` | When a person opens an address without the right, the portal **MUST** name the missing right, **MUST NOT** say whether the record exists, and the refusal **MUST** be in the audit log. | S, E | High | WIP |
| `PRT-004` | When the same person signs in again, the portal **MUST** open the last address with its filters. It **MUST NOT** bring back revealed values, a reason, an unsent form or a customer view. | S, E | Medium | WIP |
| `PRT-005` | When a right of the person ends or a role changes, the portal **MUST** remove the pages and actions concerned within 10 s and say so. | E, F | Medium | WIP |

### 7.2 Reading

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `PRT-010` | A page **MUST** show its frame in the final size within 1 s, and an answer that arrives later **MUST NOT** move other parts. | L, A | Medium | WIP |
| `PRT-011` | The first part of a page **MUST** be complete after at most three requests one after another and twelve in all. | L | Medium | WIP |
| `PRT-012` | Each part **MUST** have the states of §2.2 with a text of its own for each. An empty part without an explanation **MUST NOT** occur. | E | Medium | SPEC |
| `PRT-013` | If an operation fails, then its part **MUST** show the text for staff, code, time and reference of the request. It **MUST NOT** show an internal message or a personal value. | E, F | Medium | WIP |
| `PRT-014` | If the connection is lost, then all values **MUST** stay with their time, all actions **MUST** be disabled, and the page **MUST** read again by itself when the connection is back. | F, E | Medium | WIP |
| `PRT-015` | If the browser runs an older version of the portal than the server offers, then the portal **MUST** ask to load the new one, keep an unsent form until then, and refuse changes after 30 min. | E, F | Medium | WIP |

### 7.3 Lists

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `PRT-020` | A list **MUST** read rows in blocks of 50, and **MUST** keep its place when a record is opened and left. | E, L | Medium | WIP |
| `PRT-021` | Filters and order **MUST** be those that the operation offers. The browser **MUST NOT** filter, sort or add up rows unless it has read all of them. | U, E | Medium | WIP |
| `PRT-022` | A filter **MUST NOT** hold a name, number or other personal value; such a search **MUST** go through `ops.SearchCustomers`. A free amount or time span **MUST** stay in the page and never be in the address. | S, E | High | WIP |
| `PRT-023` | An action for several rows **MUST** be offered only where the card names it, for at most 50 rows, with a result for each row. | E, S | Medium | SPEC |
| `PRT-024` | A file with rows **MUST** be made only by the server through `ops.RequestExport`. The portal **MUST NOT** make one in the browser. | S, E | High | WIP |

### 7.4 Records and customer view

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `PRT-030` | Each ID **MUST** open the page of §4 if the person has the right, and be plain text otherwise. | E | Low | WIP |
| `PRT-031` | Data of a customer **MUST** be read only inside an open view of this customer. Another customer, also in another tab, **MUST** need a view and a reason of its own. | S, E | High | WIP |
| `PRT-032` | The page **MUST** show the time left from 2 min before the end of a view, and what the customer will see about it from its start. | E | Medium | WIP |
| `PRT-033` | If a record changes while an action on it is prepared, then the action **MUST** be checked again with the new state, and the page **MUST** mark what changed. | F, E | High | WIP |

### 7.5 Actions and forms

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `PRT-040` | An action **MUST** follow the steps of §2.5 for its class, without a missing and without an additional step. | E | Medium | WIP |
| `PRT-041` | A reason **MUST** come from the codes of the action. A text of 10 to 500 characters **MUST** be asked where the code needs it, and a telephone, card or identity number in it **MUST** be refused. | U, E | Medium | SPEC |
| `PRT-042` | If a change for the same record and action is open, then the page **MUST** show it in place of the action. | I, E | Medium | SPEC |
| `PRT-043` | A change **MUST** show which roles can still sign it and whether somebody with such a role is signed in at the moment, before the first signature. | E | Medium | WIP |
| `PRT-044` | After an action the page **MUST** say what has happened, what comes next, and with which text the customer is told. | E | Medium | WIP |
| `PRT-045` | A draft **MUST** be stored only on the server. Leaving a page with an unsent form **MUST** ask once. | S, E | Medium | WIP |
| `PRT-046` | The rules of a field **MUST** be generated from the interface description. The answer of the server **MUST** decide. | C, U | Medium | WIP |

### 7.6 Navigation

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `PRT-060` | The navigation **MUST** have the groups and the order of §3 and show nothing that the person cannot open. | E | Low | WIP |
| `PRT-061` | Counts **MUST** stand only at the five entries of §3, count only what the person can do, and be at most 15 s old. | E | Low | WIP |
| `PRT-062` | Every page **MUST** be reachable from Today in at most four steps with the keyboard alone. | E, A | Medium | SPEC |

### 7.7 Proof

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `PRT-070` | For every role of [operations](../modules/operations.md) §14 a test **MUST** open every page and call every operation of the cards. What is allowed **MUST** be computed from the permission tables; everything else **MUST** be refused by the module itself. | S, E | High | WIP |
| `PRT-071` | Each page **MUST** have end-to-end tests for its rules and faults, for an empty and a full answer, and a picture comparison at 360 and 1280 px in both directions. | E, A | Medium | SPEC |
| `PRT-072` | The training mode **MUST** run the same program with generated customers and mark every page (`OPS-094`). | E | Medium | SPEC |
| `PRT-073` | The wall **MUST** fit 1920 × 1080 without scrolling and **MUST NOT** show a person, a single payment or an action. | S, E | Medium | SPEC |

### 7.8 Safety console

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `PRT-080` | The pages of the console **MUST** be generated from [pages/console.md](pages/console.md) into the program of the watch. The operations portal **MUST NOT** contain one of them or a link to them. | S, C | High | SPEC |
| `PRT-081` | A test **MUST** use every page of the console while all parts of the cell are stopped. Only fields whose source is the guard or the cell may then say "Not known". | F, S | High | SPEC |

## 8. Acceptance examples

| ID | Given | When | Then |
|---|---|---|---|
| `PRT-001/a` | The code of a page calls `party.Get`, and its card does not name it | CI runs | The check fails and names page and operation |
| `PRT-002/a` | A support agent changes the program in the own browser so that "Adjustments" appears | The agent opens it | The module refuses every call with `WLT-0005`; the refusals are in the audit log |
| `PRT-003/a` | A card operator opens the address of a loan that exists, and one that does not | Both pages open | Both say that the right `wallet.lending.view` is missing, word for word the same |
| `PRT-012/a` | A queue is empty because all its items belong to another branch | The page opens | "Nothing in your area" with the branch, not "Nothing to do" |
| `PRT-014/a` | The connection is lost while a payment is looked at | 20 s pass | Values stay with "14:02:11"; "Cancel" is disabled; after the return the page has read again |
| `PRT-022/a` | A person types a telephone number into the filter of the movements | `Enter` is pressed | The filter refuses it and offers the search for a customer with a reason |
| `PRT-031/a` | A view of customer A is open with the reason `call` | A link to customer B is opened in a second tab | The tab asks for a reason; A stays open for its own time |
| `PRT-033/a` | "Cancel" is prepared for a movement in `authorized` | The network confirms it before the signature | The sheet closes; the page marks the state "Sent out" and says that a cancellation is no longer possible |
| `PRT-042/a` | An unblocking of the access is waiting for its second signature | Another agent wants to unblock the same access | In place of the action stands the open change with its time and the roles that can sign |
| `PRT-043/a` | A payout batch at 19:30; no finance controller is signed in | The change is opened | "Finance controllers can sign this. None is signed in now." It stands above the first signature |
| `PRT-070/a` | A new right is added to the role `card_operator` | The test of roles runs | It expects exactly the pages and operations of this right in addition, and fails if one more is possible |
| `PRT-081/a` | All machines of the cell are switched off | A safety officer opens the eleven pages | All open; stops, findings, evidence and recovery work; the traffic of the exits says "Not known since 02:14" |

## 9. Decisions taken here

| Decision | Reason | How to change it |
|---|---|---|
| Cards are the source of the register, the navigation and the role tests | Text and program cannot drift apart unseen | `PRT-001` |
| The card does not repeat common behaviour | A rule that stands once is changed once | §2 |
| No page collects everything about a customer at once | Each section is read on its own, with its own right, and is recorded | `OPS-014` |
| Filters never hold personal values | They end up in addresses, histories and logs | `PRT-022` |
| Changes name roles, not persons, as possible signers | Nobody can pick a person to put under pressure | `PRT-043` |
| The console has its own pages and program | A taken portal must not be able to show a false second look | [watch](../modules/watch.md) §4.8 |
| The answers of `staff.FinishSignIn` and `staff.RenewToken` carry `rights`, the names of the own permissions, for display only; every module decides itself (`STF-020`). While they are missing, nothing that needs a right is shown | The portal needs them to draw; a right named by the server opens nothing | Decided for this order |
| The token is renewed every 8 s, and the rights are taken anew each time | `PRT-005` allows 10 s | An operation that tells a change of rights |
| The page locks after 5 min without use | The portal cannot read `staff.idleLife`; the shortest value it allows | An operation that gives the value |
| The page builds the statement of a change from the change that it shows (`not_before` is `preparedAt`, `expires` is `expiresAt`) and signs it only where the digest of the content is the one named | proofs §4, `UIX-031` | A member of `StaffChange` for `not_before` |
| A signature beside a call is made only where the kind of the operation is known; its effect is said to be `loosens`, it lives 5 min, and every other action is signed on the page of its change | The portal cannot know what an action does to the protections | A register of kind and effect for each operation |
| A draft is kept only where an operation of the module takes one; else leaving an unsent form asks once | No other operation stores a draft, and nothing is kept in the browser | — |
| A count is shown only where every row behind it was read | A part of a number would be a guess | An operation that counts |
| A refused address reads the first read of its card with an empty request, so that the module refuses and records it | `PRT-003` wants the refusal in the audit log, and the address alone reaches no module | A call of its own that reports a refused address |
| Until every card has a description, "a card without a page" is checked for the files of pages that are built (own work, people) | The engine is built before most pages | Each further file joins the test when it is built |
| A step of an unknown class is `S4`; an answer with an unknown field or state is void, and a change with such an answer is "Not known yet" | Stricter reading | — |
