# Connection with the Plugin Platform (`PLT`)

How the wallet system uses the plugin platform. The platform is a general tool: it gives any application a fast and secure mobile experience and does not know that this one is a bank ([ADR W-0017](adr/w-0017-neutral-platform.md)). The wallet system plugs into its layers, at its highest security level, and adds what only a bank needs. Facts about the platform come from its specification (`docs/requirements.md`); where they change, this file changes in the same pull request.

## 1. Who does what

| Subject | Plugin platform, for every application | Wallet system |
|---|---|---|
| Screens and flows | Compiles, signs, delivers and renders plugins as native screens | Writes the service plugins and owns their content |
| Releases | Approval of releases, gradual rollout, comparison of variants (A/B), automatic return, immediate stop | Uses them for its plugins; its watch notices a release that the institution has not approved |
| Logic on the phone | Rust compiled to WebAssembly in a sandbox | Shares source code with the backend: formats, checks of input, previews |
| Trust in the phone | Hardware keys, DPoP, attestation, levels `AL0` to `AL3`, protection of screens | Says which level an operation needs; treats the level as a hint and limits what a false one could do |
| Confirmation by the person | Shows a content line by line, asks for finger or face, signs the exact bytes with a key in secure hardware | Writes the content, checks the signature itself, twice |
| Calls | Routes them to the registered address, limits their rate | Seals them, so that they cannot be read on the way |
| Sign-in | None; a delegate for the application's own | Sessions, PIN, recovery |
| USSD | Sessions, menus, rendering of the same plugins as text | The PIN on the operator's line; sign-in; storage of the channel |
| Mini apps | Running foreign plugins and web pages apart from others; functions that the host app registers | Partners, consents, payment sheet |
| Staff | Accounts for building and releasing apps | Own accounts for the bank's staff ([staff](modules/staff.md)) |

## 2. Mapping of names

| Wallet system | Platform |
|---|---|
| Cell (institution and environment) | One upstream `cell` in one environment of the organisation's app |
| Super-app of an institution | App |
| Service | Plugin |
| Environments `test`, `live` | Environments of class development or staging, and production |

The platform learns nothing else: no person, no operation, no amount.

## 3. Security level

The platform applies as much protection as the application asks for. A note-taking app may use the lowest level. The apps of the wallet system use the highest.

### 3.1 Profile of the app

| Protection of the platform | Setting for the service plugins |
|---|---|
| Security profile | `maximum`; only `starter`, with public information, uses `strict` |
| Bundles | Signed, checked before anything is read; fixed roots in the app |
| Device keys | In hardware; software keys are refused in `live` |
| Requests of the runtime | DPoP with a nonce from the server |
| Attestation | At registration, every 24 h, after an update and on request |
| Direct calls past the gateway | Refused, except the second address of §4.5 |
| Screens | Marked `secure` where data of a person is shown |
| Development functions | Not part of the app in `live` |

### 3.2 Protection of an operation

A plugin declares for each data source and action what it needs. The platform carries it out for any content.

| Declaration | Meaning | Used for |
|---|---|---|
| `requiresAssurance` | Lowest level of the device | `AL2` for sign-in and money; `AL1` where the institution allows it with lower limits |
| `sealed` | Content is sealed by the host package before it leaves the phone | Every call to the cell |
| `confirm` | The person must confirm a content with the key in secure hardware | Money, new receivers, changes of protection |
| `secret` (USSD) | The next input is a secret and goes to the relay | PIN |
| `sensitive`, `secure` | Fields and pages that are not logged, copied or shown in previews | Balances, personal data |

`sealed`, `confirm` and `secret` are general functions that the platform does not have in this form today. They are requested in [CR-0009](../../coordination/requests/CR-0009-general-confirmation.md), [CR-0010](../../coordination/requests/CR-0010-sealed-calls.md) and [CR-0007](../../coordination/requests/CR-0007-ussd-delegates.md). §8 says how the wallet system works until then.

## 4. Sealed calls

### 4.1 Idea

The phone and the part `api` of the cell share a protected channel through the gateway. The gateway sees which app calls which cell, how often and how large. It cannot read, change, repeat or invent a call.

### 4.2 Keys

| Key | Made by | Lives | Known to the phone through |
|---|---|---|---|
| Cell root key | Key ceremony | 10 years | Built into the app of the institution; a second one is built in for the exchange |
| Channel key | Key service, every day | Used 24 h, accepted 48 h, then destroyed | A key document signed by the cell root key |
| Phone key | `wallet_identity`, in secure hardware | Life of the registration | — |

Because the channel key is destroyed after two days, a recorded call can never be opened later, not even with every key that still exists.

### 4.3 Form of a call

```
call   = version ‖ key ID ‖ enc ‖ sealed( pass, language, plugin ID and digest, app version, content, padding )
answer = version ‖ sealed( status, content, padding )
```

- Sealing: HPKE (RFC 9180), base mode, DHKEM(P-256, HKDF-SHA256), HKDF-SHA256, AES-256-GCM. The version byte allows the hybrid key agreement with ML-KEM-768 as soon as both sides have it.
- Bound data: cell ID, direction, version.
- The answer uses a key exported from the same context. Messages of a stream are numbered; a missing, repeated or swapped one ends the stream.
- Padding: up to the next step of 256 B, 1 KB, 4 KB, 16 KB, 64 KB, then multiples of 64 KB.
- `pass` is that of [proofs](contracts/proofs.md) §2.4. Before sign-in it has no token and carries only the signature of the phone key.
- The gateway's own refusals (rate, level, unknown app) are outside the seal. The package shows them as "no connection to the bank" with the platform's code, never as an answer of the bank.

### 4.4 What the assertion is used for

Each call arrives with the platform's signed assertion about the device. It is checked and used as a hint:

| Claim | Use |
|---|---|
| `iss`, `aud`, `typ`, `exp`, `jti`, `rh` | Must be right, otherwise the call is refused before it is opened |
| `org`, `app`, `env` | Must be those of this cell |
| `sub` | Device ID, for risk and for support |
| `al` | Level of the device. A level below the need is refused. A sufficient level is never proof of anything about the person |

An intruder in the platform could state any level for any device. What he gains is a phone that counts as sound. He still needs the phone key, the PIN or the finger of the customer.

### 4.5 Second address

If the gateway does not answer, the package sends the same sealed call straight to a second address of the cell. The seal does not depend on the way. Without an assertion the level counts as the last one known for this phone key, for at most 24 h, and the reduced caps of [guard](modules/guard.md) §4.5 apply. So a fault of the platform does not close the bank.

## 5. Confirmation

```mermaid
sequenceDiagram
  participant P as Plugin page
  participant R as Runtime of the platform
  participant W as wallet_identity
  participant A as api of the cell
  P->>W: ask for a quote (sealed)
  W->>A: sealed call
  A-->>P: quote with content: title, rows, reference
  P->>R: confirm this content
  R->>R: shows title and every row in its own sheet; finger or face; signs exactly these bytes
  R-->>W: evidence: content, challenge, signature
  W->>A: submit with evidence (sealed)
  A->>A: identity checks; before money leaves, the guard checks again
```

- The sheet belongs to the app itself. A plugin cannot draw over it, change a row, or start the signature without it.
- The platform does not know which rows are amounts. For it, a row is a label and a value.
- The challenge is computed from the cell ID and the content ([proofs](contracts/proofs.md) §2.2), on the phone and again by each part that checks. A confirmation therefore needs no server of the platform and also works over the second address (§4.5). The reference in the content is used once.
- **With a PIN:** `wallet_identity` shows its own page with the same title and rows, seals the PIN to the PIN service together with the hash of the content, and signs the content with the phone key ([proofs](contracts/proofs.md) §3).
- **On USSD** the last page before the PIN shows the content in short form (§7).
- **Without money** (new number, higher own limit, new approver) the same form is used. The app first calls `identity.PrepareApproval`, which returns the content written by the module that owns the change.

## 6. The host package `wallet_identity`

A Flutter package with native parts in Kotlin and Swift, and the sealing in Rust. It is the only part of the app that touches credentials.

| Task | Detail |
|---|---|
| Sign-in, registration of a phone, recovery | Own native pages, marked secure |
| Phone key | Made in secure hardware. Its hardware proof is checked by `identity` at the enrolment |
| Sealed calls | Function `call(operation, content)` for data sources and actions of the bank's plugins; refuses plugins whose digest the cell has not approved |
| Page for the PIN | Own drawing and key order; the PIN never enters the state of a plugin, the clipboard, a picture of the screen or the memory of the Dart side |
| Sign-in delegate of the platform | Says whether somebody is signed in; gives no token of the wallet system to the platform |
| User context of the platform | Pseudonymous ID and the attributes `roles`, `active_role`, `level`, `segment`, `language`, `features`, so that the platform can show the right plugins, roll out by group and compare variants |
| Push | Registers the address of the phone with the cell. A push message says only that there is news; the content is fetched through a sealed call |
| Switch of role | New session for another role or outlet; clears the state of the plugins |
| Emergency texts | Texts of every service level ([recovery](recovery.md) §5) on the phone |

## 7. USSD

USSD is a function of the platform: it holds the sessions, renders the plugins as menus and knows the operators. The wallet system plugs in at three places.

| Place | What the wallet system does |
|---|---|
| **The operator's line** | The part `ussd` ends the connection of the operator and passes everything on to the platform. When the platform marks the next input as `secret`, the relay seals it for the PIN service with the hash of the page that it has just sent and of the reference that the page carries ([proofs](contracts/proofs.md) §2.5), and passes on a token instead. The platform never sees a PIN |
| **Sign-in** | Recognises the phone number given by the operator, opens the menu without a PIN, and asks for the PIN for private pages or for one action |
| **Storage** | Keeps language and half-filled forms for each person, so that the platform holds no customer data |

A USSD message is not encrypted on the operator's network. Therefore the caps are low, the confirmation is repeated by SMS, and money can leave only within the rules of [guard](modules/guard.md) §4.5.

## 8. Until the general functions exist

| Function | Way until then | Limit |
|---|---|---|
| Sealed calls for data sources | The plugins call the package through the platform's custom native action (`callNative`), which exists today, and write the answer into the page state | A little more work in each plugin; no automatic refresh of data sources |
| General confirmation with evidence | Payments are confirmed with the PIN and the phone key, which needs nothing from the platform | No confirmation with finger or face alone. The platform's present signature is not used, because its evidence stays on the platform's server |
| Secret input on USSD | A simulator of the platform's side | USSD is not in `live` |
| Functions of the host for mini apps | A simulator | Marketplace without mini apps in `live` |

## 9. Service plugins

- Plugins are platform documents in `wallet/plugins/<plugin>/`, reviewed like code and published with the platform's command-line tool through its approvals and rollout.
- **Speed.** Pages are native, show the last known content at once and refresh in place. Lists, pictures and texts are loaded in the order in which they are seen. Budgets are those of [quality](quality.md) §2.1.
- **WebAssembly.** What actions cannot express is a function in Rust from the crates that the backend uses too: amounts and names, account number checks, EMV QR codes, search in lists, preview of charges. A change of such a rule reaches the phones without a new app.
- **Variants.** Texts, order and layout may be compared (A/B). Charges, warnings, the confirmation and anything that decides about money are never part of a comparison.
- **Rollout.** 1%, 10%, 50%, 100% with the platform's automatic return when errors rise, and in addition when the success rate of payments falls.
- Each plugin states the interface version it needs. At start the app reads `config.GetCapabilities` and hides what the server does not offer.
- Showing or hiding a plugin is convenience, not protection. Every right is checked in the cell.
- A plugin page never holds a secret, a full card number or a PIN, and never computes an amount that is later charged.

## 10. Mini apps

The platform runs a mini app apart from all others and lets it call functions that the host app has registered, by name and with a form of input. It does not know what they do. The wallet system registers three ([marketplace](modules/marketplace.md)):

| Function | What happens |
|---|---|
| `consent` | The package shows what the partner asks for; the person agrees or refuses |
| `pay` | The package shows the payment that the partner has announced to the cell, and the confirmation |
| `profile` | Returns only the fields for which a consent exists |

Each shows a page of the app, never one of the mini app.

## 11. Requirements

### 11.1 Calls

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `PLT-001` | The part `api` **MUST** accept a call of the gateway only with a valid assertion: signature, type, issuer, audience, lifetime with at most 30 s clock difference, and the request hash `rh`. | S, C | High | SPEC |
| `PLT-002` | An assertion ID (`jti`) **MUST** be accepted once. If the store of used IDs is unavailable, then calls that change state **MUST** be refused. | S, F | High | SPEC |
| `PLT-003` | The signing keys of the assertion **MUST** be read from the platform's published key set, kept for at most 1 h, and refreshed at once when an unknown key ID appears, at most once per minute. | C, F | High | SPEC |
| `PLT-004` | `org`, `app` and `env` **MUST** be those registered for this cell. Another combination **MUST** be refused with `WLT-0003`. | S | High | SPEC |
| `PLT-005` | Every customer operation **MUST** name the assurance level it needs. The minimum for sign-in and money is `AL2`; an institution **MAY** allow `AL1` with the reduced limits of [pricing-limits](modules/pricing-limits.md). A lower level **MUST** be refused with `WLT-0015`. | S, E | High | SPEC |
| `PLT-007` | Service plugins **MUST** reach the cell only through sealed calls of `wallet_identity`. A check in CI **MUST** refuse a plugin with any other data source. | U | High | SPEC |
| `PLT-008` | An operation that moves money **MUST NOT** be marked `offlineCapable`. A payment is never queued on the phone and sent later. | U, E | High | SPEC |
| `PLT-070` | A call **MUST** be sealed as in §4.3. A call that cannot be opened, has a wrong cell, a used nonce or an expired key **MUST** be refused without telling which of these it was. | S, C | High | SPEC |
| `PLT-071` | A test **MUST** record everything the platform sees, stores and logs during the end-to-end suite and find no operation, person, amount, name, token or PIN in it. | S, E | High | SPEC |
| `PLT-072` | The channel key **MUST** change every 24 h, be accepted for 48 h and then be destroyed in every place. The key document **MUST** be refused by the app unless one of the two built-in cell roots has signed it for this cell. | S, F | High | SPEC |
| `PLT-073` | An answer or stream message **MUST** be accepted by the app only if it opens with the key of the call it belongs to and has the next number. | S, P | High | SPEC |
| `PLT-074` | If the gateway does not answer within 5 s or refuses for a reason of its own, then the package **MUST** use the second address with the same call. The cell **MUST** then apply the reduced caps, and refuse a phone key whose last known level is older than 24 h. | E, F, S | High | SPEC |
| `PLT-075` | The package **MUST** refuse calls of a plugin whose digest is not in the list that the institution has approved and the cell delivers. | S, E | High | SPEC |

### 11.2 Confirmation

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `PLT-010` | The content of a confirmation **MUST** be written by the cell. The page **MUST** hand it to the platform unchanged. | C, E | High | SPEC |
| `PLT-012` | A confirmation **MUST** be bound to one quote, one person and one phone, and **MUST** be used once. | S, P | High | SPEC |
| `PLT-076` | The app **MUST** show the title and every row of the content completely, without cutting, before a signature is possible. A text that does not fit **MUST** be scrolled to its end first. | E, A, S | High | SPEC |
| `PLT-077` | The evidence **MUST** reach the cell as the runtime made it: content, challenge, signature, thumbprint. The cell **MUST NOT** use a statement of the platform that a confirmation was checked. | S, C | High | SPEC |
| `PLT-078` | While another app is drawn over the sheet, the screen is shared or read by a service that is not a registered aid for disabled people, the confirmation **MUST** warn and, for amounts above the first step of `movement.approvalRules`, refuse. | E, S | High | SPEC |

### 11.3 Sign-in and context

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `PLT-021` | The wallet system **MUST** check on every request that the session named in the token is still active. A session ended by the customer, staff or a risk decision **MUST** stop working within 5 s, whatever the lifetime of the tokens. | S, I | High | SPEC |
| `PLT-022` | The user context given to the platform **MUST** contain only the attributes of §6. The user ID in it **MUST** be a keyed hash, different for each app. | U, S | High | SPEC |
| `PLT-023` | When the person signs out, changes role or is replaced by another person, the package **MUST** clear the state, cache and stored data of all plugins before the next page is shown. | E, S | High | SPEC |
| `PLT-024` | `wallet_identity` **MUST** be the only package in the app that receives a PIN, a recovery secret or a token. A test **MUST** search the state, logs and traffic of the plugins for the PIN used in the test and find nothing. | S, E | High | SPEC |
| `PLT-025` | A push message **MUST** contain no name, amount, sender or text of the bank beyond "There is news from <name of the app>". | S, E | High | SPEC |

### 11.4 Plugins

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `PLT-030` | Service plugins **MUST** be complete platform documents in `wallet/plugins/` that compile with the pinned platform version without errors or accessibility warnings. | U | Medium | SPEC |
| `PLT-031` | Each plugin **MUST** declare the minimum interface version. If the server is older, then the app **MUST** keep the previous plugin version and **MUST NOT** show a broken page. | C, E | Medium | SPEC |
| `PLT-032` | Pages that show card details, identity documents, recovery or approval **MUST** be marked `secure`. Receipts **MUST NOT** be, so that customers can keep a picture. | U, E | Medium | SPEC |
| `PLT-033` | Fields with personal data or balances **MUST** be marked `sensitive` in the plugin documents. | U | High | SPEC |
| `PLT-034` | Every page **MUST** define its loading, empty, error, offline and not-allowed states. | U, E | Medium | SPEC |
| `PLT-035` | Switching a service off in the wallet system **MUST** take effect on the server within 10 s and in the app at the next refresh of capabilities, at most 15 min later, without a new release. | I, E | Medium | SPEC |
| `PLT-036` | A release of a service plugin **MUST** need the platform's approval by two people and the entry of its digest in the institution's list, which is a change of class `S2` ([staff](modules/staff.md) §4.4). | S, E | High | SPEC |
| `PLT-037` | A comparison of variants **MUST NOT** change charges, warnings, the confirmation or a legal text. A check in CI **MUST** refuse a variant that touches a marked element. | U, R | High | SPEC |
| `PLT-038` | The rollout of a plugin **MUST** stop and go back by itself when the success rate of payments on phones with the new version is more than 2 points below that of the old one. | E, F | Medium | SPEC |

### 11.5 USSD

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `PLT-040` | The wallet system **MUST** implement the sign-in delegate in two steps. `Start` recognises the phone number given by the operator and allows the menu and public information only. `Verify` checks the PIN for private pages of the session, or for one action together with the hash of its last page. The PIN **MUST** be checked by the PIN service, never stored outside it, and never logged. | C, S | High | SPEC |
| `PLT-041` | The session of USSD **MUST** be bound to the operator's session, live no longer than it, and carry the channel `ussd`, which selects the limits and caps of USSD. | C, S | High | SPEC |
| `PLT-042` | The wallet system **MUST** implement the storage delegate with versions for concurrent changes, encryption, a size limit per person, and the retention rules of [consent](modules/consent.md). | C, S | Medium | SPEC |
| `PLT-043` | While the USSD phase of the platform is not released, the delegates and the relay **MUST** be verified with a simulator of the platform's side. | C | Medium | SPEC |
| `PLT-044` | The relay **MUST** seal an input marked as secret before anything is passed on, sign the envelope as [proofs](contracts/proofs.md) §2.5 says, and **MUST NOT** store the input. It **MUST** take the purpose from the page that it has sent, and **MUST NOT** send a page that asks for a PIN without the mark, or one with the mark that has neither a reference nor one of the fixed texts. | S, F | High | SPEC |

### 11.6 Working together

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `PLT-060` | A contract suite **MUST** run the wallet system against the pinned version of the platform server and check assertion, sealed calls, confirmation, streams, rollout and stop of plugins, USSD and mini apps. | C, E | High | SPEC |
| `PLT-061` | The pinned platform version **MUST** be written in one file. Raising it **MUST** run the contract suite and the end-to-end suite. | C | Medium | SPEC |
| `PLT-062` | A simulator of the gateway **MUST** exist for tests, able to create valid, expired, altered and replayed assertions for any device and level. It **MUST NOT** be part of a production image. | C, S | High | SPEC |
| `PLT-063` | When the wallet system cannot be reached, plugin pages **MUST** show the last known values with their time and **MUST** disable actions that move money. | E, F | Medium | SPEC |
| `PLT-064` | The watch **MUST** receive the platform's release records and compare every published plugin of the institution's app with the approved list ([CR-0011](../../coordination/requests/CR-0011-signals-for-the-watch.md)). | S, E | High | SPEC |
| `PLT-065` | A search of the platform's folders for the words of this product (bank, wallet, payment, transfer, amount, payee and their like in names of fields, operations and tables) **MUST** find none that the platform needs to work. | U, R | Medium | SPEC |

### 11.7 Withdrawn

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `PLT-006` | No operation **MUST** be reachable without the gateway. Replaced by `PLT-070` and `PLT-074`: the seal protects, not the way. | S | High | WITHDRAWN |
| `PLT-011` | Comparison of the summary with `sca.sh` of the assertion **MUST** decide. Replaced by `PLT-077` and [proofs](contracts/proofs.md). | S | High | WITHDRAWN |
| `PLT-013` | Transaction mappings of the upstream **MUST** be registered from a file. No longer used. | C | High | WITHDRAWN |
| `PLT-020` | Public keys for the platform's token exchange **MUST** be published. The platform no longer learns who the person is. | C, F | High | WITHDRAWN |
| `PLT-050` | Staff sessions **MUST** be confirmed by the platform. Replaced by [staff](modules/staff.md). | S, I | High | WITHDRAWN |
| `PLT-051` | Changes of rights **MUST** come from the platform. Replaced by `STF-012`, `STF-020`. | I | High | WITHDRAWN |
| `PLT-052` | Critical operations **MUST** need a fresh key confirmation. Replaced by `STF-030`. | S, E | High | WITHDRAWN |
| `PLT-053` | Without the platform, staff operations **MUST** be refused. Replaced by `STF-025`. | F, S | High | WITHDRAWN |
| `PLT-054` | Local adapters for staff **MUST NOT** start in `live`. There are none any more. | S | High | WITHDRAWN |

## 12. Requests to the platform

| Request | Needed for | Until then |
|---|---|---|
| [CR-0001](../../coordination/requests/CR-0001-register-wallet-component.md) Register the component | Repository documents | `wallet/` documents stand alone |
| [CR-0002](../../coordination/requests/CR-0002-traceability-scope.md) Trace tool skips `wallet/` | Checks of the platform stay green | Wallet tests are not merged to `main` |
| [CR-0005](../../coordination/requests/CR-0005-portal-shell-and-look.md) Look and sign-in of Studio | One look | Both work alone |
| [CR-0006](../../coordination/requests/CR-0006-payments-phase-scope.md) No payments in the platform | A neutral platform | The wallet system uses nothing of that phase |
| [CR-0007](../../coordination/requests/CR-0007-ussd-delegates.md) USSD: secret input and delegates | USSD | Simulator |
| [CR-0008](../../coordination/requests/CR-0008-mini-app-host-hooks.md) Functions of the host for mini apps | Marketplace | Simulator |
| [CR-0009](../../coordination/requests/CR-0009-general-confirmation.md) General confirmation with evidence | Confirmation by finger or face | PIN and phone key |
| [CR-0010](../../coordination/requests/CR-0010-sealed-calls.md) Sealed calls for data sources | Simple plugins | Custom native action |
| [CR-0011](../../coordination/requests/CR-0011-signals-for-the-watch.md) Signals for the watch | Notice of foreign releases | The watch reads the published release metadata itself |

[CR-0003](../../coordination/requests/CR-0003-staff-permissions-and-assertion.md) and [CR-0004](../../coordination/requests/CR-0004-external-approval-resources.md) are withdrawn.

## 13. Acceptance examples

| ID | Given | When | Then |
|---|---|---|---|
| `PLT-007/a` | A plugin in `wallet/plugins/` with a data source that calls an address directly | CI runs | The check refuses it and names the file and the data source |
| `PLT-071/a` | The end-to-end suite with a transfer of ETB 4,711.13 to "Zz-Probe-Name" | All traffic, memory pictures, logs and tables of the platform are searched | Neither amount, name, operation, token nor PIN is found |
| `PLT-072/a` | A call recorded on day 1; on day 4 an attacker takes every key of the cell | He tries to open the recorded call | It cannot be opened, because the channel key no longer exists |
| `PLT-073/a` | An intruder in the gateway exchanges the answers of two customers | The phones receive them | Both are refused; the pages keep the last known values and try again |
| `PLT-074/a` | The platform's gateway is switched off | A customer sends ETB 200 | The payment goes through the second address within 7 s; a payment above the reduced cap is refused with the reason |
| `PLT-075/a` | An intruder publishes a false version of the plugin `send` with the platform's own signature | A phone loads it and it asks for a quote | The package refuses the call; the watch reports `foreign_release` within 60 s |
| `PLT-076/a` | The largest text size and a receiver's name of 70 characters | The sheet opens | Every row is readable; the button works only after the last row was visible |
| `PLT-077/a` | An intruder in the platform's server sends a call with the statement "confirmed" | It reaches the cell | Refused with `WLT-0012`; no movement exists |
| `PLT-044/a` | A USSD page asks for the PIN | The customer types four digits | The platform's log and memory contain a token and no digit of the PIN |
| `PLT-044/b` | A taken-over platform wants a PIN for a change | It sends "Enter PIN to see your balance", marked as secret, without a reference | The text is none of the fixed ones: the page is not sent, the session ends, the watch gets a signal |
