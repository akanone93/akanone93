# W-0019 Security functions belong to the platform; the cell sends codes and values

**Status:** Accepted, 2026-12-23. Changes points 1 and 5 of [W-0016](w-0016-confirmation-evidence.md) and completes [W-0017](w-0017-neutral-platform.md).

## Context

The first design had a Flutter package of the wallet system in the app (`wallet_identity`) for PIN entry, sign-in, keys of the phone and sealed calls. It also let the cell write the texts that a customer reads. Both were wrong. A second package beside the runtime doubles the most sensitive code of the app and helps only one application. Texts written by the cell bypass the translations of the platform, which every plugin uses.

## Decision

### 1. No package of the wallet system in the app

The app consists of the platform's runtime and plugins. What the wallet system needs on the phone are **optional native functions of the platform's Flutter package**. Each is switched on and set by the configuration of the application. The platform does not know what they are used for. Without the configuration everything works as it does today.

| Function | What it does | Setting |
|---|---|---|
| **Way of a call** | `mapped`: as today, the gateway reads and maps the request. `direct`: the gateway checks device, rate and size and passes the request on unchanged. `sealed`: as `direct`, and the runtime encrypts it so that only the application's backend can read it | For each data source and operation; the security profile can demand `sealed` for all |
| **Keys of the phone** | A second key in secure hardware, beside the one for confirmations. It needs no prompt and signs every request (the pass of [proofs](../contracts/proofs.md) §2.4) | On or off; required level |
| **Session of the application** | The runtime keeps the application's session token out of reach of every plugin, adds it to each call, renews it, and clears state, cache and stored data of all plugins at the end or at a change of person or role | Names of the operations for start, renewal and end |
| **Secret input** | A native page or field with an own keypad. The secret is encrypted at once to a named key of the application, together with the hash of what it is for. No plugin, log, clipboard, screenshot or Dart memory ever holds it | Length, characters, order of keys, key name |
| **Confirmation** | A sheet of the runtime that shows a content of the application, and evidence that the application can check itself (point 2) | Method `biometric`, `secret` or either; who checks |
| **Permitted releases** | The runtime loads only plugin releases that stand on a list signed by the application | Public key of the list |
| **Second address** | The same sealed call goes straight to the application when the gateway is silent | Address, time |

Sign-in, registration of a phone, recovery and "stop my account" are pages of ordinary plugins that use these functions.

### 2. The cell sends codes and values, the plugin shows words

- An answer of the cell holds codes, amounts, times, names and references, never a sentence for a customer. The plugin shows them with its translations.
- The **content of a confirmation** is a canonical object with `act` (a code such as `payment_send`), `rows` (each `key`, `type`, `value`), `ref`, `hash` and `until`. It has no title, label or language.
- The runtime takes title and labels from the translations of the plugin release and **formats every value itself by its type**. A translation holds only the words beside a value, never the value. If a label is missing in the language, then the runtime shows the first language of the application; if it is missing there too, then it refuses to sign. The compiler refuses a release in which one is missing.
- The evidence covers the content **and what was shown**: digest of the plugin release, language, and the hash of the shown lines.
- `identity` and the guard compute the content again from the facts and compare the bytes. They also check that the release stands on their own copy of the approved list. No part of the cell computes a text.

### 3. One source for texts outside the app

Receipts by SMS, push messages, documents and USSD need words without an open plugin. The platform exports the translations of an approved release as a **text pack**: digest of the release, languages, keys, texts with typed places. The institution approves pack and release together. `messages`, `worker` and the USSD gateway use the pack, so that a text is translated and released once. The portals, which are no plugins, keep their own language files.

### 4. USSD: a small gateway receives the PIN

- The platform has menus, pages, sessions and short codes, made from the same plugins as the app. A request goes from there to the cell exactly like one of the app.
- The line of the operator ends in a **separate, small program of the platform, the USSD gateway**, which the institution runs in the zone Edge of its cell (part `ussd`). It passes ordinary pages on.
- For a page with a secret input it gets the content, the language and the release. It writes the page itself from the text pack, compares it with the page that the platform wants to show, and ends the session if they differ. It encrypts the typed PIN at once for the PIN service, together with the hash of content and shown text, and passes on only the envelope. The large USSD server never holds a PIN.
- The dialled number opens only the public menu. Private pages and every action need the PIN. A PIN from USSD is never enough outside USSD, and the caps of USSD are low.
- The platform keeps only the state of a running session, encrypted, and deletes it at its end. Language and personal data come from the cell.
- Pages on the operator's network are not encrypted. That cannot be changed by either side and is the reason for the low caps.

### 5. The way between platform and cell

| Rule | Detail |
|---|---|
| Both sides prove who they are | TLS 1.3 with certificates on both sides, keys in secure hardware, certificates for at most 24 h, only the two expected names |
| Every request is bound to a phone | Signature of the phone key over operation, hash of the content, time and a number used once; and the platform's signed statement about the device with the hash of the request |
| Every answer is bound to its request | Sealed with a key that only the cell can derive from this call; the channel key is signed by the root of the cell that is built into the app |
| Nobody on the way can read | Content is readable only in the app and in the part `api` |
| One key, one purpose | Transport, statement of the device, channel, PIN, permitted releases and text pack have keys of their own, each with an end |
| The cell decides what is needed | Each operation of the cell names its protections. A call without one of them is refused, whatever the platform's configuration says. The configuration can add protection, never remove it |
| No way back to weaker forms | Versions and methods stand in the signed key document of the cell. A weaker offer is refused |

## Consequences

- `wallet/app/` holds only the app itself, `superapp`, with its configuration.
- The plugin platform gets requests for additional functions: [CR-0007](../../../coordination/requests/CR-0007-ussd-delegates.md), [CR-0009](../../../coordination/requests/CR-0009-general-confirmation.md), [CR-0010](../../../coordination/requests/CR-0010-sealed-calls.md) and [CR-0012](../../../coordination/requests/CR-0012-session-secret-input-and-device-key.md).
- Until they are delivered, the cell is built and tested against a simulator of the runtime and the gateway. There is no way around them in `live`.
- A taken-over server of the platform can delay or drop calls. It cannot read them, change them, invent them, see a PIN, or switch a protection off.
- What a customer read can be shown later: release, language and values give the exact lines again.

## Alternatives considered

| Alternative | Reason against |
|---|---|
| A package of the wallet system in the app | Doubles the most sensitive code; every other application would need its own |
| Texts from the cell | Two systems of translation, and a text that the plugin cannot adapt |
| The guard computes the shown text | It would need every language and calendar; a mistake there stops payments. Codes and values are enough, because the runtime formats every value itself |
| PIN received by the platform's USSD server and encrypted there | One large program would see every PIN for a moment |
