<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: Apache-2.0
-->

# The USSD gateway of an institution

The contract of `plux-ussd-gateway`, version 1: a small program without a database that an
institution runs itself, so that no program of the platform ever holds a typed secret
(`USSD-020`, `USSD-021`, CR-0007; decided in [ADR-0146](../adr/0146-ussd-gateway-of-an-institution.md)).
It is optional. Without it a PIN is sealed inside the `ussd` role, as
[ussd-auth-delegate.md](ussd-auth-delegate.md) says. How to run it: [the guide](../guides/ussd-gateway.md).

```
operator ──► plux-ussd-gateway ──► role ussd ──► application (auth delegate)
             ends the line,         holds the      opens the envelope,
             checks, seals, signs   session        checks the PIN
```

Byte strings are base64url without padding, texts are UTF-8, and a hash is SHA-256. *Canonical*
means RFC 8785. A reader refuses an unknown member and every form that a writer would not have
written.

## 1. The page of a secret

The gateway writes the page itself from three things: the [content](confirmation.md) that is
confirmed, the language, and the text pack of an approved release (§2). It compares the result with
the page that the role wants to show. One different character ends the session.

The words are translations of the plugin. A code's `_` is written `-` in a key, so the act
`archive_delete` is `confirm-text.ask.archive-delete`.

| Key | Text |
|---|---|
| `confirm-text.act.<act>` | What stands before the rows. May be missing |
| `confirm-text.row.<key>` | A row: plain text that holds `{v}`, the place of the value, once |
| `confirm.<key>.<code>` | The word for the value of a `code` or the rhythm of a `schedule`, as on the sheet of the app |
| `confirm-text.ask.<act>` | The request for the secret; the end of the page |
| `confirm-text.more` | The choice `1` that leads to the second page |
| `confirm-text.secrets` | The words that name a secret, divided by commas |
| `confirm-text.asks`, `confirm-text.negations` | Words that ask and that say no, for whoever checks other messages. May be missing |

The rule of the pages:

1. Title, rows in their order, and request are joined by one space.
2. A value stands as it is signed. Only `•` is written `*`, because GSM-7 has no such point.
3. A page has at most 182 characters in GSM-7, where `^{}\[~]|€` count two, or 70 in UCS-2. One
   character outside GSM-7 anywhere, also in `confirm-text.more`, sends every page in UCS-2.
4. A longer text is divided between two rows, as late as the first page allows. The first page then
   ends with `confirm-text.more`. A row is never divided. What needs a third page is refused.

On such a page the gateway understands `0` (back, passed on as an ordinary reply), `1` on the first
of two pages, and 4 to 12 digits on the last one. It shows the page again for anything else, three
times, and passes nothing of it on.

**Every other page** is searched for the words of `confirm-text.secrets` of all languages. A page
that holds one, also spelled `P.I.N`, `P1N` or with letters of another script, or that holds a
character nobody sees, is not sent, and the session ends.

`schema/testdata/confirmation/pages.json` holds a pack, contents with their pages, and pages with
the answer whether they ask for a secret.

## 2. The text pack

The translations of one published release, for use outside the app: this gateway, messages,
documents.

```json
{"languages":["en"],"release":"sha256:…","texts":{"confirm-text.ask.view":{"en":{"draft":false,"text":"Enter PIN to see this page"}}},"words":{"en":{"asks":[],"draft":false,"negations":[],"secrets":["pin"]}}}
```

`release` is the digest of the bundle of the app, which holds its translations, the same as in
`shown` on this channel. A text is in ICU
MessageFormat. A published release has no drafts. The bytes are canonical. Beside `<name>.json`
stands `<name>.json.sig`:

```json
{"keyid": "…", "alg": "ed25519", "sig": "…"}
```

`sig` is standard base64 of an Ed25519 signature over the text `plux/text-pack/v1`, one zero byte
and the bytes of the pack, made with the key that signs the releases of the environment (the role
`targets` of its metadata). The server makes the pack with the release and signs it when it signs
the release for a channel of the environment. `plux release report <release> --kind text-pack
--env production --out bank.json` writes both files.

A pack in the gateway's folder is an approved release. The gateway reads the folder again every
30 seconds, and changes nothing while one file in it is faulty.

## 3. The link to the role

One `POST` for each event, over TLS 1.3 with a certificate on both sides, to
`/ussd/v1/gateways/<connection>/<secret>` of the role. The role knows the gateway by the SHA-256 of
its certificate and by its network. A message has at most 64 KiB. The gateway sends an event again
when the connection broke, with the same `sequence`.

| Member | Meaning |
|---|---|
| `v` | `1` |
| `kind` | `begin`, `continue`, `secret`, `end` or `abort` |
| `session` | The gateway's own ID of the session, which nobody can guess |
| `sequence`, `at` | The number of the event in the session, from 1, and its time (RFC 3339) |
| `msisdn`, `network` | The number in E.164 and the operator's code |
| `shortCode`, `subCode`, `start` | Only `begin`: what was dialled, and the statement of §5 |
| `text` | Only `continue`: the reply to an ordinary page |
| `sealed` | Only `secret`: `envelope` (§4) and `statement` (§5), both as text |

The reply has `v`, `text`, `end` and, for a page with a secret, `step`. `text` then holds the pages
joined by a line feed.

| Member of `step` | Meaning |
|---|---|
| `content` | The canonical content, as text |
| `language`, `release` | Those of `shown` |
| `challenge` | The 32 bytes of the challenge ([confirmation.md](confirmation.md) §4) |
| `nonce`, `id` | The one-time value and the ID that the application gave for this secret; `id` may be missing |

The gateway never passes on the history that some operators send with each reply.

## 4. The envelope

HPKE (RFC 9180), base mode, DHKEM(P-256, HKDF-SHA256) `0x0010`, HKDF-SHA256 `0x0001`, AES-256-GCM
`0x0002`, to the application's public key.

| Part | Value |
|---|---|
| `bound` | SHA-256 of the 96 signed bytes of [confirmation.md](confirmation.md) §4: challenge, hash of the content, hash of `shown`. The member `lines` of `shown` is the hash of the pages as they were sent, joined by a line feed |
| `info` | Seven parts, each behind its length in 4 bytes (big endian): `plux/secret-envelope/v1`, the application's name, `kid`, `session`, `id` or nothing, `nonce`, the 32 bytes of `bound` |
| `aad` | The 32 bytes of `bound` |
| Plaintext | 64 bytes: the length *n* of the secret (1 to 63), its *n* bytes, zeros |

```json
{"bound":"…","ct":"…","enc":"…","id":"…","kid":"…","nonce":"…","session":"…","v":"1"}
```

The application computes `bound` from the content and the pages that **it** expects, never from the
envelope, opens, and accepts each `nonce` once. An envelope for one content opens nothing for
another.

## 5. The statement

Anybody can seal something to a public key. The gateway therefore signs, with a key that signs
nothing else, a JSON Web Signature in compact form.

| Part | Value |
|---|---|
| Header | Canonical `{"alg":"ES256","kid":"…","typ":"…"}`; `typ` is `plux-ussd-input` unless the institution sets another |
| Payload | Canonical, only texts and one list: `iss`, `aud` (a list), `iat`, `exp` (5 minutes later; UTC with milliseconds), `jti`, `session`, `kind`, `hash`, `network` where the operator is known, and the fixed members the institution sets |
| Signature | 64 bytes, *r* and *s*, with *s* at most half the order of the curve |

| `kind` | `hash` |
|---|---|
| `start` | Of the number in E.164 with its `+`: somebody has dialled |
| `secret` | Of the canonical envelope: the digits were typed on the operator's line |

Without `start` an application opens no session for a number, and with it the public menu only.
Without `secret` it opens no envelope.

`schema/testdata/ussd/secret-envelope/vectors.json` holds envelopes and statements that hold and
that do not, with the keys to check them.

## 6. What the application gets

The [auth delegate](ussd-auth-delegate.md) stays as it is, with these members more:

| Operation | Members |
|---|---|
| `identify` | `start`, the statement. The reply may hold `sealing`: `{"nonce", "id"}` for the first secret |
| `verify` | `secret` in the place of `pin`: `envelope` and `statement`; `content`, the canonical content; `shown`, its canonical bytes; `challenge`. The reply may hold `sealing` for the next secret |

A secret for private pages is asked for with the content of the act `view`, without rows. When the
application gives no `sealing`, the role makes a random `nonce` and no `id`.

The application ends the running sessions of a person with
[`EndUssdSessions`](ussd-auth-delegate.md#ending-the-sessions-of-a-person).

## 7. What version 1 leaves out

- The connection cannot push, send messages or ask for a SIM swap; those need another connection.
- The gateway's signing key is a file. A key in hardware comes with a signer behind the same
  interface.
- A session belongs to one process. Several processes need an operator, or a balancer, that keeps a
  session at one of them; a session whose process ends is over.
