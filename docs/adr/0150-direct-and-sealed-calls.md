# 0150. An application may have its calls passed on unchanged or sealed

- **Status:** Accepted
- **Date:** 2026-12-31
- **Requirements:** SEC-033, SEC-034, SEC-035, SEC-030, SEC-031, DAT-010, DAT-011, DAT-012

## Context and problem

The gateway reads each request of a data source and sends it to the application (ADR-0056). Some applications must be
able to show that nobody on the way, the platform's server included, can read, change, repeat or invent a call. The
maintainer accepted the request CR-0010 as recommended (D1 to D3).

## Decision drivers

- Security first; today's behaviour stays the default and keeps its bytes.
- The platform does not know what the application does.
- No new cryptography: RFC 9180 with the primitives the runtime already has.
- Nothing heavy on the UI isolate (L-7).

## Considered options

1. The runtime seals calls itself, set by the document and by the host's configuration
2. A hook in which the host app seals
3. TLS from the phone through the gateway to the application

## Decision

Chosen option: **Option 1**. A data source, or one of its operations, names its `transport`:

| `transport` | The gateway | The application receives |
|---|---|---|
| `mapped` (default) | As today | Method, path and body of the mapped request |
| `direct` | Checks device, level, rate and size | The fields below, unpadded, as the body |
| `sealed` | The same, and can read nothing | The same fields, sealed |

`direct` and `sealed` are always `POST` to the path `/` of the upstream, with the content type
`application/vnd.plux.call` and with neither operation, plugin, language nor user token beside the body. The assertion's
`rh` covers the body (SEC-031).

**Form, version 1.** `field` is a length of 4 bytes, big-endian, and the bytes.

```
inner  = field(pass) field(language) field(plugin) field(digest) field(app version) field(content)
call   = 01 ‖ key ID (8) ‖ enc (65) ‖ HPKE.Seal(aad(call), inner ‖ zeros)
answer = 01 ‖ AES-256-GCM(key, nonce, aad(answer), status (1) ‖ field(content) ‖ zeros)
aad(d) = field(application) field(d) 01
```

- HPKE base mode, DHKEM(P-256, HKDF-SHA256), HKDF-SHA256, AES-256-GCM. `info` is `<label> sealed call`.
- The key ID is the first 8 bytes of SHA-256 of the application's public key.
- The answer's key (32) and nonce (12) are the HPKE export of 44 bytes with the context `aad(answer)`. A call has one
  answer, so the nonce is used once. Status 0 is an answer, 1 a refusal of the application.
- Zeros fill the plaintext to 256 B, 1, 4, 16, 64 KiB, then multiples of 64 KiB.
- A message `n` (from 1) of a stream has its own key and nonce: the export with the context
  `field(application) field("message") 01 ‖ n (8 bytes)`. A missing, repeated or swapped message does not open and
  ends the stream. A stream is a server-sent-events answer to the call, and each event's data is the base64 text of a
  message. The runtime sends no last event ID; the application continues from the parameters. A WebSocket stream is
  refused.
- `content` is the JSON of the parameters or of the operation's input. `pass` is the canonical JSON object with `op`,
  `bh`, `iat`, `nonce`, and with the session and the request key of ADR-0152 also `token`, `sig` and `key`. `op` is the
  `call` that the source or operation names in its configuration.

**Statuses.** A sealed answer and a sealed refusal come with 200; a direct refusal with 422. The content of a refusal is
an object with `code` and optionally `messageKey` and `params`, which the page reads from its error. An application that
does not have the key of a call answers 421 and does nothing; the runtime then fetches the key document and seals the
call once more, with a new pass.

**User.** `auth` of such a source or operation means that the pass needs a session with the application (ADR-0152). The
host's user token is never sent with it, and without a session nothing is sent.

**Keys.** The host's configuration (`PluxApplicationSecurity`) names the application, its label, its environment and
two root keys. The application signs a **key document** with one of them: a compact JWS, ES256, header exactly `alg`,
`kid`, `typ` = `<label>-keys`, payload canonical with `cell`, `env`, `number`, `versions`, `methods` and `keys`
(`purpose id key end`). The runtime refuses another application or environment, a number below the highest it has
seen, an unknown version, method or member, and a key past its end. It keeps the highest number under the hardware key.
The document travels through the gateway from the path the host names; being signed, it needs no trust in the way.

**Lowest way.** `minimumTransport` of the security settings and of the host's configuration refuse a weaker way; the
stricter one wins. The host's cannot be changed by the server.

**Second address.** If the host sets one and the gateway gives no answer in half the time of the call, the runtime sends
the same bytes there, only for `sealed`. A decision of the gateway, such as a revoked device, is an answer and is not
evaded. The bytes are the same, so an application that remembers
the nonce of a pass serves the call once, whichever way arrives first.

**What cannot be combined.** The compiler refuses `transaction`, GraphQL, file transfers, headers, the offline outbox and a `direct` route
together with `direct` or `sealed`, because each of them needs the gateway to read the content or shows it outside.

## Consequences

- **Positive:** the platform's server holds neither path, operation nor content of a sealed call.
- **Negative:** the gateway's per-operation levels, plugin limits and injected values (SEC-032, SEC-080, DAT-094) do not
  apply; the application checks its operations itself. The size step and the time of a call stay visible.
- **Follow-up:** the hybrid with ML-KEM-768 becomes version 2. Release lists are ADR-0151.

## Options in detail

### Option 2

Every application would write its own cryptography, in the process that also runs its other code.

### Option 3

The gateway could not check rate and size of a call, streams and cache would need a second path, and an application
behind a proxy that ends TLS would lose the protection.
