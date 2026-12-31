<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: Apache-2.0
-->

# General Confirmation

The form of what a person confirms with the key of their phone, or with a secret, when it is more than amount, currency and
payee ([ADR-0145](../adr/0145-general-confirmation.md)). The form for payments of [the SCA guide](../guides/sca.md) stays and is
the default. This page is the contract for everybody who makes, shows or checks a confirmation.

The vectors are `schema/testdata/confirmation/vectors.json`: contents and values to accept and to refuse, and whole
confirmations with every step on the way to the signature. The Go implementation is `backend/internal/confirm`
(Apache-2.0).

## 1. Content

A JSON object in canonical form (RFC 8785). Every single value is a text. It has no title, no label, no sentence and no
language. A member without a value is left out.

| Member | Needed | Form | Meaning |
|---|---|---|---|
| `v` | yes | `1` | Version of the form |
| `act` | yes | Code | What happens |
| `rows` | yes | List, at most `sca.contentRows` | The facts, all shown in this order; may be empty |
| `ref` | yes | Reference | What the confirmation belongs to: an order, a request, a session. It is used once |
| `for` | no | Reference | For whom somebody else confirms |
| `hash` | no | 43 characters | SHA-256 of a document that belongs to it, in base64url without padding |
| `until` | yes | Instant | After this moment the confirmation is void |

- A **code** is 1 to 40 of `a`–`z` and `0`–`9`, in groups joined by one `_`.
- A **reference** is 1 to 128 of letters, digits, `.`, `_`, `:` and `-`, and begins with a letter or digit.
- A **row** has exactly `key` (a code, once in a content), `type` and `value`.
- The whole content has at most `sca.contentBytes` ([limits](limits.md)).

```json
{"act":"archive_delete","ref":"arc_01jv0000000000000000000000","rows":[{"key":"name","type":"text","value":"Reports 2024"},{"key":"files","type":"number","value":"1284"},{"key":"kept_until","type":"date","value":"2027-01-31"}],"until":"2026-12-31T12:00:00.000Z","v":"1"}
```

A reader refuses every other spelling of the same facts, so two contents are the same exactly when their bytes are.

## 2. Values

| `type` | The one form | Example |
|---|---|---|
| `amount` | Digits without groups, a point and all decimals of the currency, a space, the code of the currency | `1250000.00 ETB` |
| `account` | Up to four parts of capitals, digits and `•`, one space between them | `CBETETAA 1000123456789` |
| `text` | 1 to 140 characters | `salaries-12.csv` |
| `name` | 1 to 200 characters | `Abebe Bikila` |
| `number` | Digits without a zero at the start | `12` |
| `phone` | E.164 | `+251911223344` |
| `date` | A day of the Gregorian calendar | `2026-12-22` |
| `instant` | UTC with milliseconds | `2026-12-22T09:15:04.120Z` |
| `percent` | At most four decimals, no zero at the end | `1.5` |
| `schedule` | Rhythm, number of times and last day, joined by `;`, with `-` for a part that does not apply. Rhythm: `once`, `daily`, `weekly`, `biweekly`, `monthly`, `yearly`, `any` | `monthly;12;2027-12-31` |
| `code` | A code | `not_checked` |

A `name` and a `text` stand on one line in the Unicode form NFC, without spaces at their ends or twice, and without
characters that cannot be seen, that change the direction of writing or that begin the text with a mark. An implementation
without the tables of the normal forms leaves out the vectors marked `needsNormalForm`; whoever checks a confirmation needs them.

## 3. Words

| Key in the plugin's translations | Text |
|---|---|
| `confirm.<act>` | The title |
| `confirm.<key>` | The label of a row |
| `confirm.<key>.<code>` | The word for the value of a `code`, and for the rhythm of a `schedule` |

In a key each `_` of a code is written `-`, because a translation key has no underscore: the title of `archive_delete` is
`confirm.archive-delete`.

The compiler puts these words, in every language of the app, into the bundle that declares the confirmation. The digest
of this bundle is the `release` that is signed, so it is also the digest of the words.

The runtime formats every value itself. A word has no placeholder, so a translation can neither hold a value nor replace it.

## 4. What is signed

1. `lines`: SHA-256 of the title, then of each row its label and its value as they stood on the screen, each on a line of
   its own, joined by line feeds, in UTF-8.
2. `shown`: the canonical object with `release` (digest of the bundle that declares the confirmation,
   `sha256:` and 64 hexadecimal digits, as the signed manifest names it), `language` (BCP 47) and `lines`.
3. `challenge`, 32 bytes: with `challenge: platform` random bytes of the Plux server, used once; with
   `challenge: application` `SHA-256(purpose ‖ 0x00 ‖ application ‖ 0x00 ‖ content)`. Both texts stand in the configuration
   of the app. The purpose separates uses, the application one installation of it from another.
4. The **signed bytes**, 96 of them: `challenge ‖ SHA-256(content) ‖ SHA-256(shown)`.
5. The signature: ES256 (ECDSA over P-256 with SHA-256) over the signed bytes, 64 bytes, `r ‖ s`.

A sealed secret names the SHA-256 of the signed bytes, so that it opens nothing for another content.

## 5. In a data source

A data source declares what a person confirms before one of its mutating operations is sent:

```json
{"name": "archive", "kind": "rest", "type": "Archive", "route": "direct",
 "confirmation": {"content": "/content", "evidence": "/evidence",
   "challenge": "application", "verify": "application", "obscured": "refuse",
   "acts": [{"act": "archive_delete", "rows": [
     {"key": "name", "type": "text"}, {"key": "files", "type": "number"},
     {"key": "state", "type": "code", "codes": ["empty", "in_use"]}]}]},
 "config": {"baseUrl": "apiBaseUrl",
   "operations": {"delete": {"method": "POST", "path": "/deletions", "input": "Deletion"}}}}
```

| Member | Meaning |
|---|---|
| `content` | JSON Pointer to the content in the request body (the variables of a GraphQL mutation). The content stands there as the text of its canonical form |
| `acts` | What may be confirmed: every act with its rows, their types and the codes a value may have. The compiler looks for every word in every language (`PLX-1616`); the runtime refuses anything else (`PLX-6072`) |
| `challenge` | `platform` (default): the operation goes through the gateway, whose registered operation has a `confirmation` with the same pointer ([gateway guide](../guides/gateway.md)). `application`: the phone computes it from `PluxConfig.confirmationIdentity`; any route; the Plux server takes no part |
| `verify` | `platform` (default): the gateway checks the signature and forwards its assertion. `application`: the application checks it with the evidence; required with `challenge: application` |
| `evidence` | JSON Pointer where the runtime puts the evidence, with `verify: application`. A place that already holds something is refused |
| `obscured` | `warn` (default) or `refuse`: what happens while another app may see or cover the sheet |

The **evidence** is an object: `content` and `shown` as the texts that were signed, `challenge` and `signature` in base64url
without padding, and `key`, the thumbprint (RFC 7638) of the public key.

**The sheet** belongs to the runtime and lies above every plugin, in the language and direction of the app. The button
works only after the last line was visible. On Android every touch tells whether it came through a window of another app,
and the sheet stays out of recordings; on iOS a recorded or mirrored screen counts as watched. Where the platform does not
answer, the screen counts as watched. The system prompt that follows shows only the title.

**The key.** `Plux.confirmationKey()` returns the public key with its place (`strongbox`, `tee`, `secureEnclave`) and, on
Android, the certificates of its Key Attestation. The application registers it with its own proof of who the person is, and
compares the thumbprint in each evidence with the key it has registered.

An operation with a confirmation is never queued in the outbox, and a file upload has none. Over USSD
it is confirmed with a secret that the institution's own gateway takes ([USSD gateway](ussd-gateway.md)): the page is
written from the same content and words, and the institution's approval takes the place of the key's signature. Over a
connection that does not seal the secret itself, the operation is refused.

## 6. How an application checks

In this order, and only against what it knows itself:

1. Make the content again from the facts it is about to act on, and compare the bytes.
2. The moment `until` has not passed.
3. The release in `shown` is one it has approved and that has the named language.
4. Compute the challenge again; it equals the one that was sent.
5. The signature fits the signed bytes and the public key registered for this person.
6. `ref` was not used before. Store it together with the act, in one transaction.

`lines` is not computed again. Together with release, language and content it proves later what the person has read.
