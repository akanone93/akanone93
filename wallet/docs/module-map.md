# Module Map

Which module does what, in which part it runs, and whom it may call. The tables are data: the call table of the programs, the certificates and the network rules are generated from them (`ARC-004`). What is not listed is impossible.

## 1. Modules

"Part" is the program in which the module runs ([architecture](architecture.md) §4). "May call" lists the only modules whose interface may be used directly. Three things are open to every module and not repeated: settings of `configuration`, the right to act for somebody else (`party.CheckRight`), and the shared crates for types, errors, audit, events and records. The shared request layer checks pass, permission and approval of an operation before the module is called ([proofs](contracts/proofs.md) §2.4). Communication in the other direction happens through events.

### Money

| Module | Prefix | Package and schema | Part | Errors `WLT-` | May call | Responsible for |
|---|---|---|---|---|---|---|
| [ledger](modules/ledger.md) | `LED` | `ledger` | `engine` | 1000–1049 | — | Accounts, journals, holds, balances, proof, day closing |
| [wallets](modules/wallets.md) | `WAL` | `wallet` | `engine` | 1050–1099 | ledger, connectors, parties (right of a person only) | Wallets of every kind, native or connected; safeguarded money |
| [movement](modules/movement.md) | `MOV` | `movement` | `engine` | 1100–1199 | wallets, ledger, pricing-limits, risk, identity, guard, connectors, parties (accounts outside the system only), watch (verdicts, only to be shown) | Every instruction that moves money, from quote to final state |
| [pricing-limits](modules/pricing-limits.md) | `PRL` | `pricing` | `engine` | 1200–1249 | connectors | Fees, taxes, commission, exchange rates, limits |
| [settlement](modules/settlement.md) | `STL` | `settlement` | `engine` | 1250–1299 | movement, wallets, ledger, connectors | Settlement with agents, merchants, billers, networks; reconciliation |

### Exit

| Module | Prefix | Package and schema | Part | Errors `WLT-` | May call | Responsible for |
|---|---|---|---|---|---|---|
| [guard](modules/guard.md) | `GRD` | `guard` (own database) | `guard`; one `gate` for each external system | 2650–2699 | — | Permit for every payment that leaves; credentials of external systems |
| [connectors](modules/connectors.md) | `CNX` | `connector` | `connector`; one program for each external system | 1600–1699 | — | Calls to external systems, callbacks, health, simulators |

### Persons

| Module | Prefix | Package and schema | Part | Errors `WLT-` | May call | Responsible for |
|---|---|---|---|---|---|---|
| [parties](modules/parties.md) | `PTY` | `party` (vault) | `people` | 1300–1349 | — | Persons, organisations, roles, relations, personal data |
| [consent](modules/consent.md) | `CNS` | `consent` (vault) | `people` | 1500–1549 | parties | Consents, privacy requests, retention |
| [identity](modules/identity.md) | `IDN` | `identity` (vault), `pin` (vault, only the PIN service) | `identity`, `pin` | 1350–1449 | parties, guard, connectors, risk, messages, reach (access to USSD) | Sign-in, devices, PIN, check of confirmations, recovery |

### Control

| Module | Prefix | Package and schema | Part | Errors `WLT-` | May call | Responsible for |
|---|---|---|---|---|---|---|
| [staff](modules/staff.md) | `STF` | `staff` (vault) | `staff` | 2750–2799 | guard, watch (signatures of the console) | Staff persons, security keys, rights, changes with signatures |
| [configuration](modules/configuration.md) | `CFG` | `config` | `staff` | 1550–1599 | staff | Institutions, country packs, products, features, brand, versions |
| [risk](modules/risk.md) | `RSK` | `risk` | `risk` | 1700–1749 | parties, wallets (kept amounts only), connectors, watch (stop of a person) | Decisions on fraud and money laundering, screening, cases |
| [watch](modules/watch.md) | `SAF` | `watch` (own database) | `watch` (safety zone), `tap` | 2700–2749 | guard (policy and exits in the console) | Second bookkeeping, evidence, stop orders, damage report |

### Services

Each runs in its own process of the part `service`, or `staff` where noted.

| Module | Prefix | Package and schema | Errors `WLT-` | May call | Responsible for |
|---|---|---|---|---|---|
| [messages](modules/messages.md) | `MSG` | `message` | 2250–2299 | parties, consent, connectors. One read beside the calls: `card.GetMasked` | Push, SMS, email, inbox, message rules |
| [onboarding](modules/onboarding.md) | `ONB` | `onboarding` (vault) | 1450–1499 | parties, identity, consent, risk, wallets, connectors, messages | Registration, identity checks, levels, closing |
| [accounts](modules/accounts.md) | `ACC` | `account` (core; names for the search in vault) | 1750–1799 | wallets, movement, connectors, parties | One view of everything held; history, statements |
| [transfers](modules/transfers.md) | `TRF` | `transfer` | 1800–1849 | movement, parties, wallets, connectors, messages, consent, agents | Payees, transfers, schedules, requests, splits |
| [payments](modules/payments.md) | `PMT` | `payment` | 1850–1899 | movement, merchants, connectors, wallets, parties, messages, reach (blocked categories), consent, agents | Bills, airtime, prepaid, merchant payment by the customer |
| [cards](modules/cards.md) | `CRD` | `card` | 1900–1949 | movement, wallets, connectors, parties, messages, reach (blocked categories), consent, pricing-limits (public rates) | Card life cycle, controls, online approval |
| [lending](modules/lending.md) | `LND` | `lending` | 1950–1999 | movement, wallets, ledger, risk, consent, connectors, parties, messages | Loan products, application, schedule, collection |
| [savings](modules/savings.md) | `SAV` | `savings` | 2000–2049 | movement, wallets, ledger, connectors, parties, messages, consent | Goals, deposits, groups, insurance, investments view |
| [agents](modules/agents.md) | `AGT` | `agent` | 2050–2099 | movement, wallets, parties, identity (payer codes for actions without money only), onboarding, risk, settlement, messages | Agent network, cash services, float, commission |
| [merchants](modules/merchants.md) | `MER` | `merchant` | 2100–2149 | movement, wallets, parties, onboarding, risk, settlement, connectors, messages | Merchants, shops, tills, QR, links, refunds |
| [business](modules/business.md) | `BUS` | `business` | 2150–2199 | movement, wallets, parties, identity, transfers, payments, guard, messages, onboarding | Company users, approval rules, bulk payments, invoices |
| [marketplace](modules/marketplace.md) | `MKT` | `market` | 2200–2249 | movement, wallets, ledger, merchants, consent, parties, messages | Partners, mini apps, offers, points |
| [support](modules/support.md) | `SUP` | `support` | 2300–2349 | movement, accounts, parties, messages, risk, connectors, consent | Help, chat, complaints, disputes |
| [insights](modules/insights.md) | `INS` | `insight` | 2350–2399 | accounts, connectors, consent, parties, messages; for upcoming items also transfers, payments, cards, lending, savings | Categories, budgets, forecasts, credit score view |
| [trust](modules/trust.md) | `TRS` | `trust` | 2400–2449 | identity, risk, movement, cards, transfers, support, parties, messages, watch | Security centre, warnings, fraud report, emergency stop |
| [reach](modules/reach.md) | `RCH` | `reach` | 2450–2499 | parties | Languages, accessibility, light mode, USSD, Islamic finance |
| [operations](modules/operations.md) | `OPS` | `ops` (part `staff`) | 2500–2549 | every module of the cell, only with the pass of the staff person who asks; as itself only `risk.Decide` (risk.md §4.1) | Staff work: search, queues, adjustments, approvals |
| [reporting](modules/reporting.md) | `RPT` | `report` (part `staff`) | 2550–2599 | every module of the cell, only operations that return totals or rows without names | Regulatory, financial and management reports |
| [migration](modules/migration.md) | `MIG` | `migration` (part `staff`) | 2600–2649 | parties, identity, wallets, ledger, movement, consent, accounts, transfers, connectors, messages. The program exists in the cell only from the first import to the end of hypercare | Import, linking, parallel use, launch |

### Rules without a module of their own

| Subject | Prefix | File |
|---|---|---|
| Architecture | `ARC` | [architecture.md](architecture.md) |
| Proofs and signed statements | `PRF` | [contracts/proofs.md](contracts/proofs.md) |
| Breach analysis | `BRC` | [breach-analysis.md](breach-analysis.md) |
| Damage, recovery and continuation | `RCV` | [recovery.md](recovery.md) |
| Connection with the plugin platform | `PLT` | [platform-integration.md](platform-integration.md) |
| Quality: speed, availability, capacity, observability, maintainability | `QLT` | [quality.md](quality.md) |
| Security baseline | `SCR` | [security.md](security.md) |
| Verification | `VER` | [testing.md](testing.md) |
| Delivery by agent sessions | `DLV` | [build-plan.md](build-plan.md) |
| Portal components and look | `UIX` | [ui/portal-ui-extensions.md](ui/portal-ui-extensions.md) |
| Portal pages | `PRT` | [ui/operations-portal.md](ui/operations-portal.md), [ui/business-portal.md](ui/business-portal.md) |

General errors use `WLT-0001` to `WLT-0099`.

## 2. Service plugins

The customer-facing part of a module is delivered as plugins of one platform app per institution. Every plugin runs under the platform's `maximum` security profile, except `starter`, which holds only public information.

| Plugin | Pages for | Shown to | USSD |
|---|---|---|---|
| `access` | Sign-in, registration of a phone, new PIN, recovery, questions that wait, payer code, change of number and role, "Stop everything". Part of the installed app | Everyone | Sign-in, new PIN, payer code |
| `starter` | Before sign-in: language, branch and agent finder, exchange rates, help, first steps | Everyone | Yes |
| `onboarding` | Registration, identity check, level upgrade | Signed out, or signed in with an open application | Phone check and basic registration |
| `home` | Overview, search, notifications, switch of role | Customers | Yes |
| `accounts` | Accounts, wallets, history, receipts, statements | Customers | Balance and last movements |
| `send` | Transfers, payees, requests, schedules, splits | Customers | Yes |
| `pay` | Bills, airtime, prepaid, QR payment, links | Customers | Yes, without camera |
| `cards` | Cards and their controls | Customers with the feature | Block a card |
| `loans` | Offers, application, repayment | Customers with the feature | Balance, repayment, small loans |
| `save` | Goals, deposits, groups, insurance, investments view | Customers with the feature | Goals, groups |
| `insights` | Spending, budgets, forecast, score | Customers | No |
| `market` | Partners, mini apps, offers, points | Customers | Points balance |
| `inbox` | Messages, documents, support, complaints | Customers | Last messages, complaint status |
| `security` | Devices, sessions, limits, consent, emergency stop | Customers | Change PIN, emergency stop |
| `agent_tools` | Cash-in, cash-out, registration, float, commission, assistants | Agents and assistants | Yes |
| `merchant_tools` | Accept, refund, tills, settlement, reports | Merchants and cashiers | Payment status |
| `business_tools` | Approvals, bulk status, team, invoices | Business users | Approvals |

Two things are never plugin pages: the input of a PIN and the confirmation of a payment or change. Both belong to the platform's runtime ([platform-integration.md](platform-integration.md) §5, §6).

## 3. Order of dependency

```mermaid
flowchart LR
  STF[staff] --> CFG
  LED --> WAL --> MOV
  CFG --> WAL
  CNX --> WAL
  PRL --> MOV
  RSK --> MOV
  GRD[guard] --> MOV
  PTY --> IDN --> MOV
  GRD --> IDN
  CNS --> ONB
  PTY --> ONB
  MOV --> ACC & TRF & PMT & CRD & LND & SAV & AGT & MER & BUS & MKT
  MOV --> STL --> AGT & MER
  ACC --> INS & SUP
  IDN --> TRS
  ACC --> OPS --> RPT --> MIG
  LED -.change stream.-> SAF[watch]
  SAF -.cover, stop.-> GRD
```

`messages` reads one thing of `cards`, the digits of a card for a message (`card.GetMasked`). The read calls nothing further, so it is no call of the order above, and it opens no other operation of `cards`.

The module `movement` calls `risk`, `identity` and `guard`; none of them calls `movement`. When a decision needs the history of movements, `risk` builds it from events. The watch calls no part of the cell: it reads the change stream and the records, and its orders reach the parts through their own stream. It calls only the guard, for two pages of the console, and uses nothing from there for a verdict. Four modules may ask it something, and it checks each request itself: `trust` and `risk` ask for the stop of one person, `trust` also for the lift with this person's evidence, `movement` asks for verdicts that are only shown, `staff` fetches the signatures and objections given in the console. No payment waits for an answer of the watch.

### 3.1 Interfaces that many modules have

Three interfaces belong to a shared crate and not to one module. A module that calls one names no module above it: it calls the interface, and the program serves it beside its own operations under the full name, for example `StaffQueue.Put`. The connection opens this interface and no other operation of the called module, so it is no call of the order above.

| Interface | Modules that have it |
|---|---|
| `StaffQueue` | operations |
| `ClosureParticipant` | wallets, movement, transfers, payments, cards, lending, savings, agents, merchants, business, marketplace, support, trust, reach |
| `WalletUse` | cards, lending, savings, transfers, payments, agents, merchants, business |

The caller is always the module itself, also when a person has asked for the work in hand: the pass of the person is never handed on with such a call.

## 4. Who may be reached from outside

| From | Part | Modules behind it |
|---|---|---|
| The app, through the gateway of the platform or the second address; the USSD server of the platform | `api` | identity, parties, consent, all services except operations, reporting, migration |
| The operator's line for USSD, through the USSD gateway | `ussd` | None: pages and calls go through the USSD server of the platform |
| Browsers and software of companies, merchants and partners | `business` | identity, parties, business, accounts, transfers, payments, lending, merchants, marketplace, onboarding, support, trust, messages, reach |
| Browsers of staff | `portal` | staff, operations, configuration, reporting, migration |
| Browsers of safety staff, of the administrators of the guard, and of staff who approve actions of the classes `S3` and `S4` | `watch` | guard |
| External systems that call back | `callback` | connectors |
| Administrators of an installation (`walletctl`) | The release line | Procedures of [recovery](recovery.md) §6 |

Some operations of inner parts have a person as caller, for example `movement.Submit`. The edge has no connection to `engine`, `risk` and `staff`. It hands such a call to one service, which passes it on unchanged with the same pass. The receiving part checks pass, right and evidence itself (`ARC-087`), so the service on the way can delay the call but not change it.

| Operations of | Passed on by |
|---|---|
| movement, wallets, pricing-limits | accounts |
| settlement | merchants or agents, by the role of the person |
| risk, operations (`ops.ListViews`) | trust |
| configuration (`config.GetCapabilities`, `config.GetBrand`) | Nobody: each part of the edge answers from its own signed copy |
