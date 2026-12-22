# Module Map

## 1. Modules

"May call" lists the only modules whose interface may be used directly. Every module may also use `configuration` for its settings, `party.CheckRight` for the right to act for somebody else, and the shared packages for types, errors, audit and events; these are not repeated. The shared request layer verifies the approval that an operation needs, through `identity.VerifyApproval`, before the module is called. Communication in the other direction happens through events.

### Base

| Module | Prefix | Package and schema | Errors `WLT-` | May call | Responsible for |
|---|---|---|---|---|---|
| [ledger](modules/ledger.md) | `LED` | `ledger` | 1000–1049 | — | Accounts, journals, holds, balances, proof, day closing |
| [wallets](modules/wallets.md) | `WAL` | `wallet` | 1050–1099 | ledger, connectors | Wallets of every kind, native or connected; safeguarded money |
| [configuration](modules/configuration.md) | `CFG` | `config` | 1550–1599 | — | Institutions, country packs, products, features, brand, versions |
| [connectors](modules/connectors.md) | `CNX` | `connector` | 1600–1699 | — | Calls to external systems, callbacks, health, simulators |

### Foundations

| Module | Prefix | Package and schema | Errors `WLT-` | May call | Responsible for |
|---|---|---|---|---|---|
| [movement](modules/movement.md) | `MOV` | `movement` | 1100–1199 | wallets, ledger, pricing-limits, risk, connectors, identity, parties (outside accounts only) | Every instruction that moves money, from quote to final state |
| [pricing-limits](modules/pricing-limits.md) | `PRL` | `pricing` | 1200–1249 | connectors | Fees, taxes, commission, exchange rates, limits |
| [settlement](modules/settlement.md) | `STL` | `settlement` | 1250–1299 | movement, wallets, ledger, connectors | Settlement with agents, merchants, billers, networks; reconciliation |
| [parties](modules/parties.md) | `PTY` | `party` (vault) | 1300–1349 | — | Persons, organisations, roles, relations, personal data |
| [identity](modules/identity.md) | `IDN` | `identity` (vault) | 1350–1449 | parties, connectors, risk, messages | Sign-in, devices, PIN, approval of transactions, recovery |
| [consent](modules/consent.md) | `CNS` | `consent` (vault) | 1500–1549 | parties | Consents, privacy requests, retention |
| [risk](modules/risk.md) | `RSK` | `risk` | 1700–1749 | parties, connectors | Decisions on fraud and money laundering, screening, cases |
| [messages](modules/messages.md) | `MSG` | `message` | 2250–2299 | parties, consent, connectors | Push, SMS, email, inbox, templates |

### Services

| Module | Prefix | Package and schema | Errors `WLT-` | May call | Responsible for |
|---|---|---|---|---|---|
| [onboarding](modules/onboarding.md) | `ONB` | `onboarding` (vault) | 1450–1499 | parties, identity, consent, risk, wallets, connectors, messages | Registration, identity checks, levels, closing |
| [accounts](modules/accounts.md) | `ACC` | `account` (core; names for the search in vault) | 1750–1799 | wallets, movement, connectors, parties | One view of everything held; history, statements |
| [transfers](modules/transfers.md) | `TRF` | `transfer` | 1800–1849 | movement, parties, wallets, connectors, messages | Payees, transfers, schedules, requests, splits |
| [payments](modules/payments.md) | `PMT` | `payment` | 1850–1899 | movement, merchants, connectors, wallets, parties, messages | Bills, airtime, prepaid, merchant payment by the customer |
| [cards](modules/cards.md) | `CRD` | `card` | 1900–1949 | movement, wallets, connectors, parties, messages | Card life cycle, controls, online approval |
| [lending](modules/lending.md) | `LND` | `lending` | 1950–1999 | movement, wallets, ledger, risk, consent, connectors, parties, messages | Loan products, application, schedule, collection |
| [savings](modules/savings.md) | `SAV` | `savings` | 2000–2049 | movement, wallets, ledger, connectors, parties, messages | Goals, deposits, groups, insurance, investments view |
| [agents](modules/agents.md) | `AGT` | `agent` | 2050–2099 | movement, wallets, parties, onboarding, risk, settlement, messages | Agent network, cash services, float, commission |
| [merchants](modules/merchants.md) | `MER` | `merchant` | 2100–2149 | movement, wallets, parties, onboarding, risk, settlement, connectors, messages | Merchants, shops, tills, QR, links, refunds |
| [business](modules/business.md) | `BUS` | `business` | 2150–2199 | movement, wallets, parties, identity, transfers, payments, messages | Company users, approval rules, bulk payments, invoices |
| [marketplace](modules/marketplace.md) | `MKT` | `market` | 2200–2249 | movement, wallets, ledger, merchants, consent, parties, messages | Partners, mini apps, offers, points |
| [support](modules/support.md) | `SUP` | `support` | 2300–2349 | movement, accounts, parties, messages, risk | Help, chat, complaints, disputes |
| [insights](modules/insights.md) | `INS` | `insight` | 2350–2399 | accounts, connectors, consent, parties, messages | Categories, budgets, forecasts, credit score view |
| [trust](modules/trust.md) | `TRS` | `trust` | 2400–2449 | identity, risk, movement, cards, messages | Security centre, warnings, fraud report, emergency stop |
| [reach](modules/reach.md) | `RCH` | `reach` | 2450–2499 | parties | Languages, accessibility, light mode, USSD, Islamic finance |
| [operations](modules/operations.md) | `OPS` | `ops` | 2500–2549 | every module | Staff work: search, queues, adjustments, approvals |
| [reporting](modules/reporting.md) | `RPT` | `report` | 2550–2599 | every module, read only | Regulatory, financial and management reports |
| [migration](modules/migration.md) | `MIG` | `migration` | 2600–2649 | every module | Import, linking, parallel use, launch |

### Rules without a module of their own

| Subject | Prefix | File |
|---|---|---|
| Architecture | `ARC` | [architecture.md](architecture.md) |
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

PIN entry, sign-in and approval screens are never plugin pages. They belong to the host package `wallet_identity` ([platform-integration.md](platform-integration.md) §5).

## 3. Order of dependency

```mermaid
flowchart LR
  LED --> WAL --> MOV
  CFG --> WAL
  CNX --> WAL
  PRL --> MOV
  RSK --> MOV
  PTY --> IDN --> MOV
  CNS --> ONB
  PTY --> ONB
  MOV --> ACC & TRF & PMT & CRD & LND & SAV & AGT & MER & BUS & MKT
  MOV --> STL --> AGT & MER
  ACC --> INS & SUP
  IDN --> TRS
  ACC --> OPS --> RPT --> MIG
```

The module `movement` calls `risk` and `identity`; neither of them calls `movement`. When a decision needs the history of movements, `risk` builds it from events.
