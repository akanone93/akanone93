# Overview

Identifier: `SRS-WALLET-001` · Version 0.1.0 · 2026-12-22 · Structure follows ISO/IEC/IEEE 29148 (stakeholder, system and software requirements).

## 1. Purpose

A bank, or another institution licensed to hold customer money, uses the wallet system to offer one mobile super-app: accounts, wallets, transfers, payments, cards, loans, savings, agents, merchants, business banking and partner services. The institution keeps its core banking system. The wallet system adds everything the core does not provide, and connects to what already exists.

The wallet system and the plugin platform live in one repository and are delivered together. The plugin platform is a general tool: it builds and delivers plugins, gives them a fast and secure mobile experience, and does not know what they do. The wallet system is the financial product. It uses the platform as its application layer and plugs into it in several layers ([platform-integration.md](platform-integration.md)). The platform never depends on the wallet system and can be used alone.

The system is built for the day on which an attacker is inside. It is cut into small parts, none of which can move money, read the data of many people or remove traces alone, and it can be rebuilt from proofs ([architecture.md](architecture.md) §1).

## 2. What is delivered

| Part | Description | Path |
|---|---|---|
| Backend | About 30 small programs in Rust: ledger, wallets, movements of money, customer identity, staff access and all services | `wallet/backend/` |
| Guard, PIN service, gates | Separate programs that let money out only with the owner's proof, check PINs, and hold the credentials of external systems | `wallet/guard/` |
| Watch and safety console | Separate installation that counts the money again, keeps the evidence, stops what is wrong and writes the damage report | `wallet/watch/` |
| `wallet-sim` | Simulators of every external system: bank core, payment networks, card processor, identity registry, billers, message gateways | `wallet/backend/tools/wallet-sim` |
| `walletctl` | Command-line tool for operators: cells, migrations, proofs, restore, replay | `wallet/backend/tools/walletctl` |
| Release line | Two builders, comparison, signatures, delivery of approved programs | `wallet/deploy/` |
| Service plugins | The screens, flows and device logic of every service, as platform documents (JSON), compiled to signed FlatBuffers bundles; logic that actions cannot express runs as sandboxed WebAssembly | `wallet/plugins/` |
| Super-app | The app itself: the runtime of the platform with its configuration, the plugins that are part of the installed app, and one brand per institution. It contains no package of the wallet system | `wallet/app/superapp/` |
| Operations portal | Web workspace for the institution's staff, with its own address and its own sign-in by security key | `wallet/portal/operations/` |
| Business portal | Web workspace for companies and merchants: bulk files, approvals, shops, reports | `wallet/portal/business/` |
| Connectors | Adapters between the wallet system and external systems, one contract per type | `wallet/connectors/` |
| Country packs | Rules, limits, deadlines and texts per country, as signed configuration | `wallet/countries/` |

## 3. People and systems

| Actor | Needs |
|---|---|
| Customer | Hold money, pay, borrow, save, get help; with a smartphone, a basic phone, or an agent |
| Agent and agent assistant | Take in and pay out cash, register customers, watch float and commission |
| Super-agent | Recruit and supply agents, share their commission |
| Merchant and cashier | Accept payments, refund, see settlement |
| Business user (maker, approver, viewer, administrator) | Pay suppliers and salaries, collect invoices, control who may do what |
| Partner | Offer a mini app inside the super-app under the institution's control |
| Bank staff | Serve customers, review cases, control risk, settle, report, configure |
| Safety staff | See what the watch has found, stop, object to large and loosening changes, lead a recovery |
| Institution administrator | Set up brand, products, limits, staff and connectors |
| Installation operator | Run the software for one or many institutions |
| Regulator and auditor | Receive reports and evidence; check a day with the public keys alone |
| External systems | Bank core, the bank's own wallet system, payment networks, card processor, identity registry, bureau, billers, messaging, screening, exchange rates |

## 4. Scope

All areas below are part of the first release and have the same priority. The build order in [build-plan.md](build-plan.md) follows technical dependency only.

| # | Area | Module files |
|---|---|---|
| 1 | Onboarding and identity | [onboarding](modules/onboarding.md), [identity](modules/identity.md), [parties](modules/parties.md) |
| 2 | Accounts and wallets | [accounts](modules/accounts.md), [wallets](modules/wallets.md) |
| 3 | Transfers | [transfers](modules/transfers.md) |
| 4 | Payments | [payments](modules/payments.md) |
| 5 | Cards | [cards](modules/cards.md) |
| 6 | Lending | [lending](modules/lending.md) |
| 7 | Savings, insurance and investments | [savings](modules/savings.md) |
| 8 | Agent network | [agents](modules/agents.md) |
| 9 | Merchant services | [merchants](modules/merchants.md) |
| 10 | Business banking | [business](modules/business.md) |
| 11 | Partner marketplace and rewards | [marketplace](modules/marketplace.md) |
| 12 | Messages and support | [messages](modules/messages.md), [support](modules/support.md) |
| 13 | Financial insights | [insights](modules/insights.md) |
| 14 | Security and trust | [trust](modules/trust.md), [security](security.md), [guard](modules/guard.md), [watch](modules/watch.md), [proofs](contracts/proofs.md), [breach analysis](breach-analysis.md), [recovery](recovery.md) |
| 15 | Reach: languages, accessibility, low-end phones, USSD, Islamic finance | [reach](modules/reach.md) |
| 16 | Bank back office | [operations](modules/operations.md), [staff](modules/staff.md), [reporting](modules/reporting.md), [settlement](modules/settlement.md) |
| 17 | Money movement engine | [movement](modules/movement.md), [pricing-limits](modules/pricing-limits.md) |
| 18 | Integration and simulators | [connectors](modules/connectors.md), [connector contract](contracts/connectors.md), [connector types](contracts/connector-types.md) |
| 19 | Consent and privacy | [consent](modules/consent.md) |
| 20 | Risk, fraud and money-laundering checks | [risk](modules/risk.md) |
| 21 | Bank configuration and branding | [configuration](modules/configuration.md), [countries](countries/README.md) |
| 22 | Migration and launch | [migration](modules/migration.md) |
| 23 | Ledger and wallet | [ledger](modules/ledger.md), [wallets](modules/wallets.md) |

## 5. Channels

| Channel | Used by | How it reaches the wallet system |
|---|---|---|
| Super-app (Android, iOS) | Customers, agents, merchants, business users | Sealed calls through the platform's gateway, or through a second address of the cell |
| USSD | Customers and agents without a smartphone | The USSD gateway of the platform stands on the operator's line, in the cell as the part `ussd`, and seals the PIN; the platform renders the same plugins as menus |
| Operations portal | Staff | Its own web address inside the staff network |
| Safety console | Safety staff; administrators of the guard; staff who approve large or loosening actions, for this one page | Its own web address in the safety zone |
| Business portal | Companies, merchants | Its own web address, with the customer sign-in |
| Partner interface | Merchants' and partners' servers | HTTPS interface with signed requests |
| Agent and merchant terminals | Agents, merchants | A supported phone or a certified terminal through a connector |

## 6. Two ways to hold wallets

| The institution has | Then |
|---|---|
| No wallet system | **Native mode:** wallets live in the wallet system's own ledger. The equal amount of real money sits in a safeguarded account at the bank, and both are compared every business day |
| Its own wallet system | **Connected mode:** that system stays the record of balances and is reached through the wallet-provider contract |

No other module can tell the two modes apart. The same choice exists for savings and lending. Bank accounts, cards, insurance and investments are always connected to an external system.

## 7. Two ways to run

| Model | Description |
|---|---|
| Single institution | A bank runs the product on its own servers or cloud account |
| Shared installation | One operator runs the product for many institutions; each has its own cell with own programs, databases, keys, configuration, brand and staff |

The software is identical in both models. A single institution is an installation with one cell for each environment.

## 8. Goals and how they are measured

| Goal | Measure |
|---|---|
| Money is always explained | Every balance equals the sum of its entries; the daily proof finishes with no unexplained difference |
| A bank goes live without a change to the source code | A new institution is created from configuration, connectors and plugins only; checked with the test country `XT` |
| Payments feel immediate | An internal transfer reaches its final state within 2 s of approval for 95% of customers, on the reference phone and network of [quality.md](quality.md) |
| Nobody is excluded by the phone | Balance, send, cash-in, cash-out, bills, airtime and help work on USSD and through agents |
| Rules are settings | No country or bank name appears in the source code; two real country packs and one test pack pass the same suite |
| Claims are proven | Every requirement marked `DONE` names the tests that verify it |
| A break-in is worth nothing | For every part, a test with a planted intruder measures the damage; none exceeds the [breach analysis](breach-analysis.md) |
| The bank continues | After the loss of a whole cell, all genuine payments are back within 2 h ([recovery.md](recovery.md)) |

## 9. Outside the scope

- Replacing the core banking system. Current accounts and the general ledger of the bank stay in the core.
- Issuing and processing cards. A certified processor does this; the wallet system never receives full card numbers.
- Building credit scoring models. Scores and decisions come from the bank's rules, a bureau or a scoring connector.
- Crypto-assets.
- Advice on investments. Holdings are shown, not recommended.
- Holding a licence. The institution is the licensed party and is responsible to its regulator.
- A website for retail customers. Retail channels are the app, USSD and agents.

## 10. Constraints

- The plugin platform is developed and tested in other sessions at the same time. Changes needed there are requested through [../../coordination/](../../coordination/README.md) and never made directly.
- The platform's server holds no customers and no money (platform specification §3.2). Customer data stays in the wallet system.
- Nothing in `wallet/` is public. Every path carries a proprietary licence ([ADR W-0012](adr/w-0012-proprietary-licence.md)).
- Legal values such as limits and deadlines are the responsibility of the institution's compliance officer, who confirms each one before it takes effect ([countries/README.md](countries/README.md)).

## 11. Acceptance of the first release

The first release is accepted when all of these hold:

1. Every requirement in `wallet/docs/` is `DONE` or `WITHDRAWN` with a recorded decision.
2. The end-to-end suite passes against the simulators in native and in connected mode, for `XT` and for one real country pack.
3. The load, failover, restore and crash tests of [quality.md](quality.md) and [testing.md](testing.md) pass on the reference installation.
4. Every breach test passes, and a complete cell has been rebuilt and replayed within the time of [recovery.md](recovery.md) §1.
5. An independent security test, with access to source code and documents, has no open finding of high or critical severity.
6. One pilot institution has completed the launch checklist of [migration.md](modules/migration.md).
