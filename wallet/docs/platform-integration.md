# Connection with the Plugin Platform (`PLT`)

How the wallet system uses the plugin platform. The platform is a general tool: it gives any application a fast and secure mobile experience and does not know that this one is a bank ([ADR W-0017](adr/w-0017-neutral-platform.md)). The wallet system plugs into its layers, at its highest security level, and adds what only a bank needs. What it needs on the phone are optional functions of the platform ([ADR W-0019](adr/w-0019-functions-of-the-platform.md)); the app contains no package of the wallet system. Facts about the platform come from its specification (`docs/requirements.md`); where they change, this file changes in the same pull request.

## 1. Who does what

| Subject | Plugin platform, for every application | Wallet system |
|---|---|---|
| Screens and flows | Compiles, signs, delivers and renders plugins as native screens | Writes the service plugins and owns their content |
| Releases | Approval of releases, gradual rollout, comparison of variants (A/B), automatic return, immediate stop | Uses them for its plugins; its watch notices a release that the institution has not approved |
| Logic on the phone | Rust compiled to WebAssembly in a sandbox | Shares source code with the backend: formats, checks of input, previews |
| Trust in the phone | Hardware keys, DPoP, attestation, levels `AL0` to `AL3`, protection of screens | Says which level an operation needs; treats the level as a hint and limits what a false one could do |
| Confirmation by the person | Shows a content of codes and values line by line with the words of the plugin, asks for finger, face or a secret, signs content and what was shown with a key in secure hardware | Makes the content, checks the signature itself, twice |
| Calls | Carries them mapped, direct or sealed, as the application chooses; limits their rate | Demands sealed calls and opens them in its cell |
| Sign-in | No accounts. Functions of the runtime: session of the application, secret input, request key | Sessions, PIN, recovery, and the pages for them in the plugin `access` |
| Texts | Translations of the plugins; text packs of a release for use outside the app | Approves release and text pack together; uses the pack for messages, documents and USSD |
| USSD | Sessions, menus, short codes, rendering of the same plugins as text; a small gateway that receives a secret | Runs the gateway in its cell; sign-in; the PIN service |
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

A plugin declares for each data source and action what it needs, and the app names its settings once. The platform carries them out for any content. The names are those of the requests in §12.

| Declaration | Meaning | Used by the wallet system |
|---|---|---|
| `requiresAssurance` | Lowest level of the device | `AL2` for sign-in and money; `AL1` where the institution allows it with lower limits |
| `transport` | Way of a call: `mapped`, `direct` or `sealed` (§4.1) | `sealed` for every call to the cell; the security profile of the app demands it for all |
| `challenge`, `verify` | Who makes the challenge of a confirmation and who checks it: `platform` or `application` | `application` for both |
| `method` | Confirmation with `biometric`, `secret` or `either` | `either`; the content of an operation can demand one of them |
| `SecretInput`, step `secret` | Input of a secret, in the app and on USSD | PIN |
| `sensitive`, `secure` | Fields and pages that are not logged, copied or shown in previews | Balances, personal data |

| Setting of the app | Value |
|---|---|
| Request key | On, in hardware |
| Session of the application | Start with `identity.CompleteSignIn` and `identity.SwitchRole`, renewal with `identity.RenewToken`, end with `identity.SignOut` |
| Root keys | The two cell root keys |
| Permitted releases | Public key of the approved list (§9), taken from the key document |
| Second address | Address of the cell, 5 s |

## 4. Calls

### 4.1 Three ways

| Way | What the gateway does | Used for |
|---|---|---|
| `mapped` | Reads the request, maps it and sends a new one | Not used by the wallet system |
| `direct` | Checks device, level, rate and size, and passes the request on unchanged | The calls of the USSD server of the platform to the cell |
| `sealed` | As `direct`; the runtime has encrypted the request, so that only the cell can read it | Every call of the app |

With `sealed` the phone and the part `api` of the cell share a protected channel through the gateway. The gateway sees which app calls which cell, how often and how large. It cannot read, change, repeat or invent a call.

On USSD there is no program on the phone that could seal. The USSD server of the platform renders the pages, so it reads what a page shows while the session runs, as the network of the operator does. It never gets a PIN (§7).

### 4.2 Keys

Each key has one purpose, one user and an end. How the wallet system keeps its own ones stands in [security](security.md) §3.2.

| Key | Purpose | Kept by | Life and exchange | The other side learns it from |
|---|---|---|---|---|
| Certificates of the line | TLS between the servers of the platform and `api` | Each side, in secure hardware | At most 24 h, renewed by itself | Certificate authority of each side, exchanged when the cell is connected |
| Assertion key | Statement of the platform about the device | Platform | Set by the platform | Its published key set (`PLT-003`) |
| Cell root key | Signs the key document | Key ceremony | 10 years | Two are built into the app; the second replaces the first |
| Channel key | Opens sealed calls | Key service, for `api` | Used 24 h, accepted 48 h, then destroyed | Key document |
| PIN envelope key | Opens the sealed PIN | Key service, for the PIN service | 1 year; both keys valid for 30 d | Key document |
| Key of the approved list | Signs the list of permitted releases for the runtime | Key service, for `configuration` | 90 d; both keys valid for 30 d | Key document |
| Text pack key | Signs the text pack of a release | Platform | Set by the platform | Its published key set |
| Key of the USSD gateway | Signs the statement `wallet-ussd-input` | Key service, for `ussd` | 90 d | Register of the cell |
| Phone key, approval key | Pass of a request; confirmation | Secure hardware of the phone | Life of the registration | Enrolment ([proofs](contracts/proofs.md) §2.3) |

The **key document** is signed by a cell root key. It names cell, number, versions and methods, public keys and their ends. The number only rises.

Because the channel key is destroyed after two days, a recorded call can never be opened later, not even with every key that still exists.

### 4.3 Form of a sealed call

```
call   = version ‖ key ID ‖ enc ‖ sealed( pass, language, plugin ID and digest, app version, idempotency key, approval ID, content, padding )
answer = version ‖ sealed( status, content, padding )
```

- Sealing: HPKE (RFC 9180), base mode, DHKEM(P-256, HKDF-SHA256), HKDF-SHA256, AES-256-GCM. The version byte allows the hybrid key agreement with ML-KEM-768 as soon as both sides have it.
- Bound data: cell ID, direction, version.
- The answer uses a key exported from the same context. Messages of a stream are numbered; a missing, repeated or swapped one ends the stream.
- Padding: up to the next step of 256 B, 1 KB, 4 KB, 16 KB, 64 KB, then multiples of 64 KB.
- `pass` is that of [proofs](contracts/proofs.md) §2.4. Before sign-in it has no token and carries only the signature of the phone key.
- The gateway's own refusals (rate, level, unknown app) are outside the seal. The plugin shows them as "no connection to the bank" with the platform's code, never as an answer of the bank.

### 4.4 What the assertion is used for

Each call arrives with the platform's signed assertion about the device. It is checked and used as a hint:

| Claim | Use |
|---|---|
| `iss`, `aud`, `typ`, `exp`, `jti`, `rh` | Must be right, otherwise the call is refused before it is opened |
| `org`, `app`, `env` | Must be those of this cell |
| `sub` | Device ID, for risk and for support |
| Thumbprints of the proven keys ([CR-0013](../../coordination/requests/CR-0013-proven-keys-in-the-assertion.md)) | Condition for a new phone: both keys of the content `phone_add` must be named (`IDN-026`). Never enough alone |
| `al` | Level of the device. A level below the need is refused. A sufficient level is never proof of anything about the person |

An intruder in the platform could state any level for any device, and any key as proven. What he gains is a phone that counts as sound. He still needs the phone key, the PIN or the finger of the customer.

### 4.5 Second address

If the gateway does not answer, the runtime sends the same sealed call straight to a second address of the cell. The seal does not depend on the way. Without an assertion the level counts as the last one known for this phone key, for at most 24 h, and the reduced caps of [guard](modules/guard.md) §4.5 apply. So a fault of the platform does not close the bank.

### 4.6 The contract of the way

| Rule | App | USSD |
|---|---|---|
| Both sides prove who they are | TLS 1.3 with certificates on both sides | The same |
| Every request is bound to a phone | Pass of the phone key, and the assertion with the hash of the request | Statement of the gateway for the number that has dialled, session token, and the assertion with the hash of the request |
| Every answer is bound to its request | Sealed with a key that only the cell can derive from this call | It comes on the connection of the request |
| Nobody on the way can read | Readable only in the app and in `api` | Readable for the USSD server of the platform and the operator while the session runs; a PIN for neither the server nor its logs |
| The cell decides what is needed | Its declaration of the operation counts, not the configuration of the platform | The same |
| No way back to weaker forms | Versions and methods stand in the key document | The same for the PIN envelope |

## 5. Confirmation

```mermaid
sequenceDiagram
  participant P as Plugin page
  participant R as Runtime of the platform
  participant A as api of the cell
  P->>A: ask for a quote (sealed by the runtime)
  A-->>P: quote with content: act, rows, reference
  P->>R: confirm this content
  R->>R: title and labels from the translations, every value formatted by its type; finger, face or PIN
  R->>R: signs content and what was shown
  R-->>P: evidence: content, shown, challenge, signature
  P->>A: submit with evidence (sealed)
  A->>A: identity checks; before money leaves, the guard checks again
```

- The cell sends codes and values, never a sentence ([proofs](contracts/proofs.md) §1.3 and §2.1). The words stand in the translations of the plugin: the title under `confirm.<act>`, the label under `confirm.<key>`, the word for a code under `confirm.<key>.<code>`.
- The runtime formats every value itself by its type. A translation holds only the words beside a value and cannot hold, replace or hide the value.
- If a word is missing in the language, then the runtime shows the first language of the application. If it is missing there too, then it refuses to sign. The compiler refuses a release in which one is missing.
- The sheet belongs to the runtime. A plugin cannot draw over it, change a row, or start the signature without it.
- The platform does not know which rows are amounts of a payment. For it, a row is a key, a type and a value.
- The signature covers the content **and what was shown**: digest of the release, language, hash of the lines. `identity` and the guard compute the content again and check that the release stands on their own copy of the approved list.
- The challenge is computed from the cell ID and the content ([proofs](contracts/proofs.md) §2.2), on the phone and again by each part that checks. A confirmation therefore needs no server of the platform and also works over the second address (§4.5). The reference in the content is used once.
- **With a PIN:** the sheet shows the same title and rows and asks for the secret. The runtime seals it to the PIN service together with the hash of content and shown lines, and signs with the phone key ([proofs](contracts/proofs.md) §3).
- **On USSD** the page before the PIN shows the same content in short form (§7).
- **Without money** (new number, higher own limit, new approver) the same form is used. The page first calls `identity.PrepareApproval`, which returns the content made from the declaration of the operation.

## 6. Functions of the platform's package that the wallet system uses

The app consists of the runtime of the platform and plugins. `wallet/app/superapp` holds only the app itself with its configuration. Credentials are touched by the runtime alone; what the person sees around them are pages of ordinary plugins.

| Task | Function of the platform | What the wallet system adds |
|---|---|---|
| Sign-in, registration of a phone, recovery, "stop my account" | Session of the application, secret input, request key, confirmation | Pages of the plugin `access`, marked `secure`; operations of `identity` and `trust` |
| Phone key | Request key: made in secure hardware, signs the pass of every call | Its hardware proof is checked by `identity` at the enrolment |
| Sealed calls | `transport: sealed` for data sources and actions, with cache, refresh, lists and streams | The part `api` opens them and refuses a release that the institution has not approved |
| PIN | Secret input: own drawing and keypad. The PIN never enters the state of a plugin, the clipboard, a picture of the screen, a log or the memory of the Dart side | Length, characters and order of the keys by configuration; the PIN service. The page hands over the one-time number and the party ID, which are sealed with the PIN |
| Token | Session of the application: kept encrypted under a hardware key, added to each call, renewed before its end, given to no plugin | `identity` gives and ends it |
| User context | Attributes for rollout and comparison of variants | Pseudonymous ID and the attributes `roles`, `active_role`, `level`, `segment`, `language`, `features` |
| Switch of role, sign-out | The runtime clears state, cache and stored data of all plugins before the next page appears | New session for another role or outlet with `identity.SwitchRole` |
| Permitted releases | The runtime loads only releases on the signed list | The approved list (§9) |
| Push | The app hands the push address of the phone to the plugins as an event | The plugin `access` registers it with `message.RegisterPushAddress`. A push message says only that there is news; the content is fetched through a sealed call |
| Emergency texts | Translations of a plugin that lies on the phone | Texts of every service level ([recovery](recovery.md) §5) in the plugin `access` |
| Check of signed orders and permits on the phone | WebAssembly functions | The library of [proofs](contracts/proofs.md): stop order, permit for cash |

## 7. USSD

USSD is a function of the platform: it holds the sessions, renders the plugins as menus and knows the operators. A request goes from there to the cell like one of the app, with the way `direct`.

| Place | Part | What happens |
|---|---|---|
| **The operator's line** | `ussd`, the USSD gateway: a small program of the platform without a database, run by the institution in the zone Edge of its cell | Ends the connection of the operator and signs who has dialled. Passes ordinary pages and inputs on. For a page with a secret it writes the page itself from the text pack, compares, and seals the PIN at once ([proofs](contracts/proofs.md) §2.5) |
| **Menus and sessions** | USSD server of the platform | Renders the plugins. Keeps the state of a running session encrypted and deletes it at its end. It never holds a PIN |
| **Sign-in** | `identity` | `Start` (`identity.StartUssdSession`) recognises the number and answers with token, lifetime and language of the person. `Verify` (`identity.VerifyUssdPin`) checks the PIN for private pages. An action takes the envelope with it. A refusal is a code, never a text |

- The dialled number opens only the public menu. Private pages and every action need the PIN. A PIN from USSD is never enough outside USSD.
- The platform keeps no language, no form and no personal data of a customer beyond a running session. An interrupted session counts as running for `reach.ussdResume`.
- An operation of the application ends the running sessions of a person: when access is blocked, the platform is told and closes them.
- A page on the operator's network is not encrypted. Therefore the caps are low, the confirmation is repeated by SMS, and money can leave only within the rules of [guard](modules/guard.md) §4.5.

## 8. Until the functions are delivered

The functions of §3.2, §6 and §7 are requested in [CR-0007](../../coordination/requests/CR-0007-ussd-delegates.md), [CR-0009](../../coordination/requests/CR-0009-general-confirmation.md), [CR-0010](../../coordination/requests/CR-0010-sealed-calls.md) and [CR-0012](../../coordination/requests/CR-0012-session-secret-input-and-device-key.md).

| Until then | Rule |
|---|---|
| The cell | Built and tested against a simulator of the runtime and of the USSD gateway, which uses the contract files of the platform as soon as they exist |
| The plugins | Written with the declarations of §3.2 and compiled as soon as the platform knows them |
| `live` | Nothing that needs an undelivered function is offered in `live`. There is no other way around it: no own package in the app, no signature that only the platform checks, no unsealed call |
| Mini apps | A simulator of the functions of the host ([CR-0008](../../coordination/requests/CR-0008-mini-app-host-hooks.md)); the marketplace is without mini apps in `live` |

## 9. Service plugins

- Plugins are platform documents in `wallet/plugins/<plugin>/`, reviewed like code and published with the platform's command-line tool through its approvals and rollout.
- **Approved list.** The document `releases` of [configuration](modules/configuration.md) §15 names every approved release of each plugin with its digest, its languages and the digest of its text pack. An entry is a change of class `S2` ([staff](modules/staff.md) §4.4). `api`, `identity` and the guard keep their own copy and check the signatures of the two persons. The runtime and the USSD gateway get the list with the signature of the key of §4.2; it has a number that only rises, so that nobody can hand them an older one.
- **Text pack.** The platform exports the translations of a release as a text pack: digest of the release, languages, keys, texts with typed places, signed with the metadata of the release. It is the one source for SMS, push, e-mail, documents and USSD ([reach](modules/reach.md) §4), so that a text is translated and released once. The portals, which are no plugins, keep their own language files.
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
| `consent` | A page of the plugin `market` shows what the partner asks for; the person agrees or refuses |
| `pay` | A page of the plugin `market` shows the payment that the partner has announced to the cell, then the runtime its confirmation |
| `profile` | Returns only the fields for which a consent exists |

Each shows a page of the institution, never one of the mini app.

## 11. Requirements

### 11.1 Calls

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `PLT-001` | The part `api` **MUST** accept a call of the gateway only with a valid assertion: signature, type, issuer, audience, lifetime with at most 30 s clock difference, and the request hash `rh`. | S, C | High | WIP |
| `PLT-002` | An assertion ID (`jti`) **MUST** be accepted once. If the store of used IDs is unavailable, then calls that change state **MUST** be refused. | S, F | High | WIP |
| `PLT-003` | The signing keys of the assertion **MUST** be read from the platform's published key set, kept for at most 1 h, and refreshed at once when an unknown key ID appears, at most once per minute. | C, F | High | WIP |
| `PLT-004` | `org`, `app` and `env` **MUST** be those registered for this cell. Another combination **MUST** be refused with `WLT-0003`. | S | High | WIP |
| `PLT-005` | Every customer operation **MUST** name the assurance level it needs. The minimum for sign-in and money is `AL2`; an institution **MAY** allow `AL1` with the reduced limits of [pricing-limits](modules/pricing-limits.md). A lower level **MUST** be refused with `WLT-0015`. | S, E | High | WIP |
| `PLT-007` | Service plugins **MUST** reach the cell only through data sources and actions with the way `sealed`. A check in CI **MUST** refuse a plugin with any other one. | U | High | WIP |
| `PLT-008` | An operation that moves money **MUST NOT** be marked `offlineCapable`. A payment is never queued on the phone and sent later. | U, E | High | WIP |
| `PLT-070` | A call **MUST** be sealed as in §4.3. A call that cannot be opened, has a wrong cell, a used nonce or an expired key **MUST** be refused without telling which of these it was. | S, C | High | WIP |
| `PLT-071` | A test **MUST** record everything the platform sees, stores and logs during the end-to-end suite. From the app it **MUST** find no operation, person, amount, name, token or PIN in it; from USSD no PIN at any time, and after the end of a session nothing that a page has shown. | S, E | High | SPEC |
| `PLT-072` | The channel key **MUST** change every 24 h, be accepted for 48 h and then be destroyed in every place. The key document **MUST** be refused by the app unless one of the two built-in cell roots has signed it for this cell. | S, F | High | WIP |
| `PLT-073` | An answer or stream message **MUST** be accepted by the app only if it opens with the key of the call it belongs to and has the next number. | S, P | High | SPEC |
| `PLT-074` | If the gateway does not answer within 5 s or refuses for a reason of its own, then the runtime **MUST** use the second address with the same call. The cell **MUST** then apply the reduced caps, and refuse a phone key whose last known level is older than 24 h. | E, F, S | High | WIP |
| `PLT-075` | The runtime **MUST** load only releases whose digest stands on the approved list, and `api` **MUST** refuse a call that names another one. | S, E | High | SPEC |
| `PLT-080` | The connections between the servers of the platform and `api`, and between the platform and `ussd`, **MUST** use TLS 1.3 with a certificate on both sides, valid for at most 24 h, with keys in secure hardware. Each side **MUST** accept only the registered name of the other. | S, C | High | WIP |
| `PLT-081` | Every key of §4.2 **MUST** serve one purpose only, have an end, and be exchanged as its row says without a new version of the app and without a pause of the service. A statement signed with a key of another purpose **MUST** be refused. | S, F | High | WIP |
| `PLT-082` | Every operation **MUST** name in its declaration the protections it needs: way of the call, level, pass, evidence, channel. A call without one of them **MUST** be refused by `api` and by the part that acts, whatever the platform is set to. A setting of the platform **MUST** only be able to add protection. | S, C | High | WIP |
| `PLT-083` | Versions and methods **MUST** stand in the signed key document. App, `api` and PIN service **MUST** refuse a weaker or unknown one, and the app a key document with a lower number than the last it has seen. | S, P | High | WIP |
| `PLT-084` | `api` **MUST** answer a sealed call only with a key derived from the context of this call, and **MUST NOT** answer it in another form, also not with an error. The answer to a call of the USSD server **MUST** go only to the connection from which the call came. | S, P | High | WIP |

### 11.2 Confirmation

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `PLT-010` | The content of a confirmation **MUST** be made by the cell, as codes and values without a sentence. The page **MUST** hand it to the platform unchanged. | C, E | High | SPEC |
| `PLT-012` | A confirmation **MUST** be bound to one quote, one person and one phone, and **MUST** be used once. | S, P | High | WIP |
| `PLT-076` | The app **MUST** show the title and every row of the content completely, without cutting, before a signature is possible. A text that does not fit **MUST** be scrolled to its end first. | E, A, S | High | SPEC |
| `PLT-077` | The evidence **MUST** reach the cell as the runtime made it: content, `shown`, challenge, signature, thumbprint, and with a PIN the envelope. The cell **MUST NOT** use a statement of the platform that a confirmation was checked. | S, C | High | SPEC |
| `PLT-078` | While another app is drawn over the sheet, the screen is shared or read by a service that is not a registered aid for disabled people, the confirmation **MUST** warn and, for amounts above the first step of `movement.approvalRules`, refuse. | E, S | High | SPEC |
| `PLT-085` | A release **MUST** be approved only if title, labels and words of codes for every act that its pages can confirm exist in every language of the institution. If one is missing on the phone in the language and in the first language, then the runtime **MUST** refuse to sign. | C, E | High | WIP |

### 11.3 Sign-in and context

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `PLT-021` | The wallet system **MUST** check on every request that the session named in the token is still active. A session ended by the customer, staff or a risk decision **MUST** stop working within 5 s, whatever the lifetime of the tokens. | S, I | High | WIP |
| `PLT-022` | The user context given to the platform **MUST** contain only the attributes of §6. The user ID in it **MUST** be a keyed hash, different for each app. | U, S | High | SPEC |
| `PLT-023` | When the person signs out, changes role or is replaced by another person, the runtime **MUST** clear the state, cache and stored data of all plugins before the next page is shown. | E, S | High | SPEC |
| `PLT-024` | The native side of the runtime **MUST** be the only place in the app that holds a PIN, a recovery secret, a token or a pass. A plugin **MUST** get an envelope or a state, never the value. A test **MUST** search state, logs, traffic, clipboard and Dart memory for the PIN and the token used in the test and find nothing. | S, E | High | WIP |
| `PLT-025` | A push message **MUST** contain no name, amount, sender or text of the bank beyond "There is news from <name of the app>". | S, E | High | WIP |

### 11.4 Plugins

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `PLT-030` | Service plugins **MUST** be complete platform documents in `wallet/plugins/` that compile with the pinned platform version without errors or accessibility warnings. | U | Medium | WIP |
| `PLT-031` | Each plugin **MUST** declare the minimum interface version. If the server is older, then the app **MUST** keep the previous plugin version and **MUST NOT** show a broken page. | C, E | Medium | WIP |
| `PLT-032` | Pages that show card details, identity documents, recovery or approval **MUST** be marked `secure`. Receipts **MUST NOT** be, so that customers can keep a picture. | U, E | Medium | WIP |
| `PLT-033` | Fields with personal data or balances **MUST** be marked `sensitive` in the plugin documents. | U | High | WIP |
| `PLT-034` | Every page **MUST** define its loading, empty, error, offline and not-allowed states. | U, E | Medium | WIP |
| `PLT-035` | Switching a service off in the wallet system **MUST** take effect on the server within 10 s and in the app at the next refresh of capabilities, at most 15 min later, without a new release. | I, E | Medium | SPEC |
| `PLT-036` | A release of a service plugin **MUST** need the platform's approval by two people and the entry of its digest and of the digest of its text pack in the approved list (§9), which is a change of class `S2` ([staff](modules/staff.md) §4.4). | S, E | High | SPEC |
| `PLT-037` | A comparison of variants **MUST NOT** change charges, warnings, the confirmation or a legal text. A check in CI **MUST** refuse a variant that touches a marked element. | U, R | High | WIP |
| `PLT-038` | The rollout of a plugin **MUST** stop and go back by itself when the success rate of payments on phones with the new version is more than 2 points below that of the old one. | E, F | Medium | SPEC |

### 11.5 USSD

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `PLT-040` | Sign-in on USSD **MUST** have two steps, both operations of `identity`. `Start` recognises the phone number given by the operator, answers with the language of the person, and allows the menu and public information only. `Verify` checks the PIN for private pages of the session; an action brings its own envelope for its content. The PIN **MUST** be checked by the PIN service, never stored outside it, and never logged. | C, S | High | WIP |
| `PLT-041` | The session of USSD **MUST** be bound to the operator's session, live no longer than it, and carry the channel `ussd`, which selects the limits and caps of USSD. | C, S | High | WIP |
| `PLT-086` | The platform **MUST** keep only the state of a running USSD session, encrypted, and delete it at its end, for an interrupted one after `reach.ussdResume`. Language and personal data **MUST** come from the cell. When `identity` ends the session of a person, the platform **MUST** close it within 5 s. | C, S | High | WIP |
| `PLT-087` | For a page with a secret the gateway **MUST** write the page itself from the content and the text pack of an approved release, and compare it with the page that the platform wants to show. If one character differs, then it **MUST** send nothing, end the session and tell the watch. It **MUST NOT** send another page that asks for a PIN ([proofs](contracts/proofs.md) §2.5). | S, C, F | High | WIP |
| `PLT-088` | The gateway **MUST** seal the typed secret before anything is passed on, bound to content and shown text, sign the envelope as [proofs](contracts/proofs.md) §2.5 says, and **MUST NOT** store, log or pass on the digits. | S, F | High | WIP |
| `PLT-089` | The institution **MUST** run the gateway as the part `ussd` of its own cell, from an image that has passed the release line like every other part. It **MUST** reach only the operators, the USSD server of the platform, the key service and the collector of the watch, and **MUST** hold no database. It **MUST** take approved list, text packs and key document from the USSD server only with their signatures, and **MUST** refuse a list with a lower number than the last. | S, R | High | SPEC |

### 11.6 Working together

| ID | Requirement | Verify | Risk | Status |
|---|---|---|---|---|
| `PLT-060` | A contract suite **MUST** run the wallet system against the pinned version of the platform server and check assertion, sealed calls, second address, session, secret input, request key, confirmation, streams, permitted releases, rollout and stop of plugins, text packs, USSD with the gateway, and mini apps. | C, E | High | WIP |
| `PLT-061` | The pinned platform version **MUST** be written in one file. Raising it **MUST** run the contract suite and the end-to-end suite. | C | Medium | WIP |
| `PLT-062` | A simulator of the gateway **MUST** exist for tests, able to create valid, expired, altered and replayed assertions for any device and level. It **MUST NOT** be part of a production image. | C, S | High | WIP |
| `PLT-090` | While a function of §3.2, §6 or §7 is not delivered, the cell **MUST** be verified with a simulator of the runtime and of the USSD gateway that makes valid, false, repeated and changed calls, evidence, envelopes and statements. A service that needs an undelivered function **MUST NOT** be offered in `live`. | C, S | High | WIP |
| `PLT-063` | When the wallet system cannot be reached, plugin pages **MUST** show the last known values with their time and **MUST** disable actions that move money. | E, F | Medium | WIP |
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
| `PLT-042` | A storage delegate **MUST** keep language and forms of each person for the platform. Replaced by `PLT-086`: the platform keeps only a running session. | C, S | Medium | WITHDRAWN |
| `PLT-043` | Delegates and relay of USSD **MUST** be verified with a simulator. Replaced by `PLT-090`, which covers the runtime as well. | C | Medium | WITHDRAWN |
| `PLT-044` | A relay of the wallet system **MUST** seal the PIN and take the purpose from the page. Replaced by `PLT-087` and `PLT-088`: the gateway of the platform does it. | S, F | High | WITHDRAWN |

## 12. Requests to the platform

| Request | Needed for | Until then |
|---|---|---|
| [CR-0001](../../coordination/requests/CR-0001-register-wallet-component.md) Register the component | Repository documents | `wallet/` documents stand alone |
| [CR-0002](../../coordination/requests/CR-0002-traceability-scope.md) Trace tool skips `wallet/` | Checks of the platform stay green | Wallet tests are not merged to `main` |
| [CR-0005](../../coordination/requests/CR-0005-portal-shell-and-look.md) Look and sign-in of Studio | One look | Both work alone |
| [CR-0006](../../coordination/requests/CR-0006-payments-phase-scope.md) No payments in the platform | A neutral platform | The wallet system uses nothing of that phase |
| [CR-0007](../../coordination/requests/CR-0007-ussd-delegates.md) USSD: a small gateway for secret input, text packs | USSD; texts outside the app | Simulator |
| [CR-0008](../../coordination/requests/CR-0008-mini-app-host-hooks.md) Functions of the host for mini apps | Marketplace | Simulator |
| [CR-0009](../../coordination/requests/CR-0009-general-confirmation.md) General confirmation that the application can check itself | Every confirmation in the app | Simulator |
| [CR-0010](../../coordination/requests/CR-0010-sealed-calls.md) Calls passed on directly or sealed; permitted releases; second address | Every call of the app | Simulator |
| [CR-0011](../../coordination/requests/CR-0011-signals-for-the-watch.md) Signals for the watch | Notice of foreign releases | The watch reads the published release metadata itself |
| [CR-0012](../../coordination/requests/CR-0012-session-secret-input-and-device-key.md) Session, secret input and request key | Sign-in, PIN, pass of a request | Simulator |

[CR-0003](../../coordination/requests/CR-0003-staff-permissions-and-assertion.md) and [CR-0004](../../coordination/requests/CR-0004-external-approval-resources.md) are withdrawn.

## 13. Acceptance examples

| ID | Given | When | Then |
|---|---|---|---|
| `PLT-007/a` | A plugin in `wallet/plugins/` with a data source that calls an address directly | CI runs | The check refuses it and names the file and the data source |
| `PLT-071/a` | The end-to-end suite with a transfer of ETB 4,711.13 to "Zz-Probe-Name" | All traffic, memory pictures, logs and tables of the platform are searched | Neither amount, name, operation, token nor PIN is found |
| `PLT-072/a` | A call recorded on day 1; on day 4 an attacker takes every key of the cell | He tries to open the recorded call | It cannot be opened, because the channel key no longer exists |
| `PLT-073/a` | An intruder in the gateway exchanges the answers of two customers | The phones receive them | Both are refused; the pages keep the last known values and try again |
| `PLT-074/a` | The platform's gateway is switched off | A customer sends ETB 200 | The payment goes through the second address within 7 s; a payment above the reduced cap is refused with the reason |
| `PLT-075/a` | An intruder publishes a false version of the plugin `send` with the platform's own signature | A phone loads it and it asks for a quote | The runtime does not load it and keeps the last approved release; `api` refuses calls that name it; the watch reports `foreign_release` within 60 s |
| `PLT-076/a` | The largest text size and a receiver's name of 70 characters | The sheet opens | Every row is readable; the button works only after the last row was visible |
| `PLT-077/a` | An intruder in the platform's server sends a call with the statement "confirmed" | It reaches the cell | Refused with `WLT-0012`; no movement exists |
| `PLT-082/a` | The platform is set to pass calls of the plugin `send` on without a seal | The plugin asks for a quote | `api` refuses the call, because its operation asks for `sealed`; no quote exists |
| `PLT-083/a` | A taken-over gateway offers the app an older key document with a genuine signature | The app reads it | Refused, because its number is lower than the last one; the app keeps the newer document |
| `PLT-086/a` | A customer reads the balance on USSD and ends the session | The store of the platform is searched 1 s later | It holds neither balance, number, language nor form of this customer |
| `PLT-087/a` | A taken-over platform wants a PIN for a change | It sends the page "Enter PIN to see your balance" with the content of a new assistant | The page that the gateway writes differs: nothing is sent, the session ends, the watch gets a signal |
| `PLT-087/b` | The same platform sends the page "Enter your PIN" as an ordinary page | The gateway reads it | It is not sent: it contains a word for a PIN and has no content |
| `PLT-088/a` | A USSD page asks for the PIN | The customer types four digits | The platform's log and memory contain an envelope and no digit of the PIN |

## 14. Decisions taken here

| Decision | Reason |
|---|---|
| A sealed call is `0x01 ‖ key ID ‖ enc ‖ ciphertext`; the key ID is the first 8 bytes of SHA-256 of the channel key, `enc` 65 bytes. Inside stand pass, language, plugin ID, digest, app version, idempotency key, approval ID (both may be empty) and content, each after its length in 4 bytes, then zeros to the step; the step counts the plaintext | §4.3 names the fields and not their bytes. The runtime of the platform has to use the same ones |
| `info` is `wallet sealed call`; the bound data is cell ID and direction, each after its length, and the version byte. The answer key is the export of 44 bytes with the bound data of the answer: 32 bytes key, 12 bytes nonce. The answer is status, length, content and padding | As above |
| `rustls` has no exporter of HPKE, so the exporter of RFC 9180 §5.3 is written in `api` with HMAC, HKDF and ECDH of `aws-lc-rs`, held by the test vector A.3.1. Opening stays that of `rustls` | §4.3 asks for a key exported from the context |
| A call that is not opened, has a used nonce or assertion ID, a stale pass or a wrong assertion gets 273 bytes of the form of a short answer with random content, at least 100 ms after it arrived. Its code goes to the records only | `PLT-070` and `PLT-084`: there is no context to answer under, or a second answer under it would use key and nonce again |
| Without the shared store no sealed call is answered, reads included. On USSD reads go on and nothing is changed | A replayed call would seal a second answer with the same key and nonce; stricter than `PLT-002` |
| The idempotency key of types §6 and the ID of an approval granted on another phone (identity §4.7) stand inside the seal; `api` hands them on as headers between the programs | The gateway must learn neither, and without the key every operation that changes something is refused |
| The program `api` runs as one instance that keeps used IDs and the last levels in memory. An ID that may have been used before its start counts as "cannot tell", so for about a minute after a start older calls are refused. A second instance needs the shared store | The choice of a shared store is open; a replay must never be answered under the same key |
| The channel keys, the key set of the platform and the certificates are files of folders that an agent of the installation keeps current; `api` reads them and can write nothing | `SCR-045`; the root K-01 signs the key document outside the cell's programs |
| A `direct` call carries the same fields as the inside of a sealed one, without padding, as its body, which `rh` covers | §4.1 names no form |
| `api` passes on for USSD only the operations that its configuration names; the list is empty | No declaration names the operations of the pages of USSD |
| On the second address a call whose pass names no checked phone key is refused, also before sign-in | `PLT-074`: there is no last known level for such a call |
| The level of a phone key is kept when its pass is checked, also when the call is then refused | A lower level has to count |
| The key document is a compact statement of type `wallet-keys`, ES256, header `alg`, `kid`, `typ`, payload in canonical form with `cell`, `env`, `number`, `versions`, `methods` and `keys` as `purpose id key end`. Versions and methods that the reader does not know refuse it | No document gives its form |
| An assertion with a claim that `api` does not know is refused, as is a certificate chain with an intermediate, or a certificate whose life cannot be shown to be at most 24 h | Refuse what is not known |
| The plugin project is `wallet/plugins` itself; a plugin lies in `wallet/plugins/plugins/<plugin>/` | The layout of the platform's tool, which `PLT-030` needs |
| Page names are written in lower kebab case (`phone-number`), operation names in the plugins in lower camel case; the path of a call keeps the name of the proto. The start page of `home` has the route `home` | The platform refuses other forms, and a route is unique in an app |
| The callers of an operation are read from the Operations tables of the module documents; `registers/purposes` names only callers that are modules | A register without a customer or public caller would refuse every page |
| Declarations of functions the platform lacks stand as `x-` keys in the documents, one file for each function in `wallet/plugins/platform/`; the checker refuses such a plugin for `live` whatever the file says | The platform ignores these keys and would send an unsealed call |
| Every data source asks for `AL2` | The stricter reading of `PLT-005`; `AL1` is an institution's choice |
| The words of a confirmation stand under `confirm.<act>` with `_` written as `-` and `:` as `.` | The platform allows neither sign in a key |
| The plugins have no page where no operation or contract exists: fees and limits show that the service is not offered | `wallet/proto` has no operation of pricing; refuse what is not known |
| The phone converts no amount. A plugin that reads money waits for `money-form`, so it is refused for `live` | The platform reads money as amount and currency, the cell sends currency and minor units |
| A call that ends without an answer is shown as not known, and the action that moves money stays off | An unknown result stays unknown |
