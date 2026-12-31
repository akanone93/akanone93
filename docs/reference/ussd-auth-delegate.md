<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: Apache-2.0
-->

# The auth delegate of text channels

What an institution builds so that its customers can use an app over USSD (`USSD-020`,
`USSD-021`, `USSD-027`, `CHN-021`; decided in [ADR-0126](../adr/0126-identity-on-ussd.md)).

Plux has no end-user login and stores no PIN. The institution runs an **auth delegate**: an
HTTPS endpoint, or a Plux Function, that knows who a phone number belongs to, verifies the PIN,
issues the end-user token and approves transactions. This page is the contract, version 1. The
Go package `backend/internal/ussd/identity/delegate/delegatetest` implements it for tests.

## The exchange

| Operation | When | Carries a secret |
|---|---|---|
| `identify` | A session opens | No, so the menu can open at once |
| `verify` | A person typed a PIN, to sign in or to confirm a transaction | The PIN, sealed to the institution |
| `consent` | A person answered the question about their data | No |

Every call is `POST {endpoint}` over mutual TLS (TLS 1.2 or later) with a JSON body and the
headers `Content-Type: application/json` and `Plux-Delegate-Version: 1`. The institution checks
Plux's client certificate; Plux checks the endpoint's certificate against the root the app
registered. A Plux Function receives the same body and returns the same reply.

A reply has the status `200` and a JSON object of at most 64 KiB and 16 levels, unless the
installation sets another size (`ussd.delegateResponseBytes`). A wrong PIN is an
outcome with status `200`, not an HTTP error. Redirects are not followed. Plux waits only as long
as the person can wait on the line, so aim to answer within a second.

Byte strings are base64url without padding (RFC 4648 §5), times are RFC 3339.

### Members of every request

| Member | Meaning |
|---|---|
| `v` | `1` |
| `op` | `identify`, `verify` or `consent` |
| `id` | A unique ID of the request, the same when `identify` is repeated |
| `app`, `environment` | The identifier of the app and the key of its environment, such as `production` |
| `channel` | `ussd` |
| `session` | The session at Plux |
| `msisdn` | The number in E.164, as the operator passed it on an authenticated connection |
| `locale` | The language of the session; may be absent |
| `network` | The operator's code (MCC and MNC); may be absent |
| `start` | Only from the [institution's own gateway](ussd-gateway.md): its signed statement that this number has dialled |

### `identify`

```json
{"v": 1, "known": true, "userId": "cust-8841", "user": {"name": "Abebe"}, "consent": "granted", "locale": "am"}
```

| Member | Meaning |
|---|---|
| `known` | Required. Whether the number belongs to a customer |
| `userId` | Required when known: 1 to 128 printable characters that name the customer for good |
| `user` | The user context the app reads as `user.*`; send only what the screens show |
| `consent` | `granted`, `refused` or `unknown`; absent means `unknown` |
| `locale` | The language the customer prefers |
| `sealing` | Only for the institution's own gateway: `{"nonce", "id"}` for the first secret, each 1 to 128 printable characters. Without it Plux makes a random `nonce` and no `id` |

### `verify`

The request adds:

| Member | Meaning |
|---|---|
| `pin` | The [envelope](#the-pin-envelope) |
| `cnf.jkt` | The RFC 7638 thumbprint of the key that will sign the calls made with the token; may be absent |
| `transaction` | Only when the PIN confirms a transaction: `challengeId`, `summary` (the canonical JSON of what the person was shown) and `summaryHash` (its SHA-256) |

From the institution's own gateway a request has these members in the place of `pin` and
`transaction`:

| Member | Meaning |
|---|---|
| `secret` | `envelope` and `statement` ([gateway](ussd-gateway.md) §4 and §5), both as text |
| `content`, `shown` | The canonical content that was confirmed, and what the person was shown, as text ([general confirmation](confirmation.md)). Before private pages the content is the act `view` without rows |
| `challenge` | The 32 bytes of the challenge in base64url. The application computes it again where it knows the parts |
| `challengeId` | Only when a data source sends something: the challenge at the gateway of Plux, which the approval covers |

A reply `ok` or `wrong` may hold `sealing` for the next secret.

```json
{"v": 1, "outcome": "ok", "userId": "cust-8841", "user": {}, "token": "eyJ…", "expiresIn": 300}
```

| `outcome` | Meaning | Members that go with it |
|---|---|---|
| `ok` | The PIN is right | `userId`, `token`, `expiresIn` in seconds, `user`; for a transaction also `approval` |
| `wrong` | The PIN is wrong | `attemptsLeft` |
| `locked` | Too many wrong PINs | `unlockAt` |
| `expired` | The PIN is right and must be changed first | |
| `refused` | The envelope was used before or does not open, or the customer or the transaction is not allowed | |
| `unregistered` | The number belongs to nobody | |

**The token** is the institution's own and opaque to this exchange. The Plux gateway checks it on
every call: it must be a token of the identity provider the app configured, its `sid` must be the
request's `session` and its `cnf.jkt` the request's `cnf.jkt` (`USSD-022`). Plux uses a token for
at most the lifetime the app allows, even when `expiresIn` is longer. It must consist of visible
ASCII characters.

### `consent`

The request adds `granted`, `true` or `false`. The reply is `{"v": 1}`. The institution stores the
answer for the customer and returns it from `identify`.

## The PIN envelope

```json
{"v": 1, "kid": "…", "epk": "…", "iv": "…", "ct": "…", "nonce": "…"}
```

`kid` names the institution's P-256 key, `epk` is an ephemeral public key as an uncompressed point
of 65 bytes, `iv` has 12 bytes, `ct` has 80 bytes (64 of ciphertext and the 16-byte tag) and
`nonce` has 16 bytes.

To open one:

1. Take the private key `kid` names. Refuse an unknown one.
2. Check that `epk` is a point on P-256. Most libraries do so when they import a key; make sure
   that yours does.
3. Compute the ECDH shared secret, the 32-byte x coordinate, from the private key and `epk`.
4. Build **info** from these six parts, each preceded by its length in bytes as a 4-byte big-endian
   number: the text `plux/pin-envelope/v1`; `app`; `environment`; `session`; the 16 bytes of
   `nonce`; the 32 bytes of the summary's SHA-256, or nothing (length 0) without a transaction.
   `app`, `environment` and `session` are the request's. **Compute the hash from `summary` yourself** and refuse
   the request when it differs from `summaryHash`.
5. Derive 32 bytes with HKDF-SHA-256: the input is the shared secret, the salt is `epk` followed by
   your own public point (130 bytes), the info is **info**.
6. Decrypt `ct` with AES-256-GCM under that key, with `iv` and with **info** as additional data.
7. The plaintext has 64 bytes. The first is the length *n* of the PIN, from 1 to 63; the next *n*
   are the PIN; the rest are zeros. Refuse anything else.
8. Accept the `nonce` only if you have not seen it before, and record it in the same step.

Then verify the PIN. Clear the plaintext and the derived key when you are done.

### A worked example

From `schema/testdata/ussd/pin-envelope/vectors.json`, whose first vector it is. The file also holds
a transaction, the longest secret and changes after which an envelope must not open. The keys are
counting bytes; never use them.

| Value | Hex |
|---|---|
| Institution's private key | `2122232425262728292a2b2c2d2e2f303132333435363738393a3b3c3d3e3f40` |
| `app`, `environment`, `session` | the texts `com.example.bank`, `production`, `s-0001` |
| `nonce` | `a0a1a2a3a4a5a6a7a8a9aaabacadaeaf` |
| Info | `00000014` `706c75782f70696e2d656e76656c6f70652f7631` `00000010` `636f6d2e6578616d706c652e62616e6b` `0000000a` `70726f64756374696f6e` `00000006` `732d30303031` `00000010` `a0a1a2a3a4a5a6a7a8a9aaabacadaeaf` `00000000` |
| Shared secret | `a0bbccf82f642c46c4b1bddf265772f3cca2743908cc4b2c586b13f84abce0a7` |
| Derived key | `67f0f71d9db1a6aa44654a1063defcb6cf4edabb46f0dd72d91438ce16a3fe6d` |
| `iv` | `7172737475767778797a7b7c` |
| PIN | the text `1234` |

```json
{
  "v": 1,
  "kid": "pin-2026",
  "epk": "BCYe-9NVDPBo7wE-1zZroy9db-VXtLKrzoreWMuhaKVeF4igsppWpqvsQITAyWvT3LymtQfzXb6p6YVwhHnYvck",
  "iv": "cXJzdHV2d3h5ent8",
  "ct": "NqvgN-s6EiUSyn1W33_5px-I87fJCRU-nMocrvz7_RMjoe3r4_BirKCYSFYslVLqozR7TxgioOU66lJZhAVY9_HKrfPsC1--8ThH4Yx0C2o",
  "nonce": "oKGio6SlpqeoqaqrrK2urw"
}
```

## The approval of a transaction

For a transaction the institution approves the PIN and the summary together (dynamic linking). It
reads amount and payee from `summary`, decides, and answers `ok` with

```json
{"approval": {"signature": "…", "keyId": "approval-1", "signedAt": "2026-05-01T12:00:00Z"}}
```

`signature` is an ES256 signature: ECDSA on P-256 with SHA-256, written as *r* and *s* of 32 bytes
each (64 bytes, as in RFC 7518 §3.4, not ASN.1). It covers the text `plux/ussd-approval/v1`, then
`challengeId`, the 32 bytes of the summary's SHA-256 and the text of `signedAt`, each of the three
preceded by its length as a 4-byte big-endian number. The first text has no length before it.

For a content that was confirmed on the institution's own gateway, the SHA-256 is that of the 96
signed bytes of [confirmation.md](confirmation.md) §4 (challenge, hash of the content, hash of
`shown`) in the place of the summary's.

Plux verifies the signature against the challenge it issued and the summary it showed, with the key
the app registered. An approval is valid for 300 seconds and at most 60 seconds ahead of Plux's
clock. Use another key for approvals than for envelopes.

## Replay

An envelope is accepted **once**. The institution records each nonce for at least as long as the
tokens it issues live, in a store all instances of the delegate share, and answers `refused` for one
it has seen. Checking and recording must be one atomic step. A replayed envelope and one that does
not open do not count as an attempt, because the person typed neither.

Plux sends `verify` and `consent` once and never repeats them by itself. It repeats `identify` once,
with the same `id`, when the connection failed before a response began.

## Ending the sessions of a person

After a stolen phone, a new PIN or a closed account the application calls
`UssdService.EndUssdSessions` with the app, the key of the environment and the number in E.164. It
signs in with a workload identity that has the permission `ussd.sessions.end`. Every session the
number has then ends with the person's next reply, and Plux forgets its token. What is dialled later
is not touched: the application itself decides in `identify` and `verify` whom it lets in. The
answer does not say whether there was a session. End the token on your side in the same step.

## When something is wrong

| What Plux sees | Error | What the person gets |
|---|---|---|
| No answer in time, no connection, a certificate that is not trusted | `PLX-6311` | A message to try again later |
| A status other than `200`, a redirect | `PLX-6311` | The same |
| A reply over 64 KiB or 16 levels, or no strict JSON (a member twice, invalid UTF-8) | `PLX-6311` | The same |
| `v` missing or not `1`, a required member missing, a wrong type, an unknown `outcome` or `consent` | `PLX-6311` | The same |
| `ok` for a transaction without `approval` | `PLX-6311` | The same |
| An approval that is too old, or not signed over this challenge and summary by the registered key | `PLX-6307` | The transaction does not happen |
| `wrong` | `PLX-6300` | The question for the PIN again |
| `locked` | `PLX-6301` | When the lock ends |

The errors name the member that is wrong and never quote the reply, so an institution finds the
details in its own log under the request's `id`. The [catalogue](errors.md) describes each code.

## How the contract grows

Within version 1 only optional members are added, to requests and to replies. Both sides ignore
members they do not know, and `null` in a reply means the same as an absent member. Names are
compared exactly, `Outcome` is not `outcome`. The values of `outcome` and `consent` do not grow:
a new one could not be understood by an older reader. Anything else is a new version, which an app
chooses when its institution is ready.

## What the institution must do

- **Protect the keys.** Keep the private keys of envelopes and approvals in an HSM or a key service,
  as two separate P-256 keys. To replace the envelope key, register the new one and keep the old one
  until the sessions that use it have ended; `kid` tells them apart.
- **Never log the PIN**, the plaintext of an envelope, a derived key or a token, and do not store the
  request bodies of `verify`.
- **Verify the PIN itself.** It is stored as the institution stores PINs for its other channels,
  never in clear.
- **Count attempts and lock.** Plux limits attempts per number and app as well (`USSD-023`), but only
  the institution sees all channels.
- **Limit the rate** per number and in total. `identify` tells whether a number is a customer's, so
  accept it from Plux's certificate only.
- **Accept each nonce once**, as described above.
- **Bind the token** to `session` and `cnf.jkt`, and keep it short-lived.
- **Decide about the summary it read**, not about a hash it was given.
