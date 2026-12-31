# 0152. The runtime keeps the application's session, signs each call and seals a typed secret

- **Status:** Accepted
- **Date:** 2026-12-31
- **Requirements:** SEC-110, SEC-111, SEC-112, SEC-113, SEC-033, SEC-034

## Context and problem

An application with accounts needs a session, a proof that a call comes from a known phone, and a field for a PIN that no
page can read. Today each host writes these itself. The maintainer accepted the request CR-0012 as recommended: the
request key stands beside the DPoP key, and everything is off by default.

## Decision drivers

- A plugin, a log or a picture of the memory of Dart never holds a token or a typed secret.
- The application alone decides whether a call is valid; the platform's server learns nothing.
- One key signs one kind of statement.

## Considered options

1. Functions of the runtime, set by the host's configuration of the application (ADR-0150)
2. The present auth delegate, extended by the host's own code

## Decision

Chosen option: **Option 1**. The parts can be used alone or together; the auth delegate stays.

**Request key.** `requestKey: true` makes a second P-256 key in secure hardware that signs without a prompt. Each pass
then has two more members:

```
sig = ES256(key, "<label> pass 1" ‖ 00 ‖ canonical JSON of bh, iat, nonce, op and, with a session, token)
key = public key, 65 bytes
```

Both are base64url without padding; `s` is the low one. Page code reads the public key and its RFC 7638 thumbprint
from the runtime, never the private key.

**Session.** The host names the operations that `start` a session, the one that renews it and the one that ends it,
and by JSON Pointer where their answers hold the token, its end, the role and the attributes for a page.

- The sync isolate takes the token out of the answer before the answer leaves it, keeps it encrypted under a hardware
  key and puts it into the pass of each call whose source or operation has `auth`. Without a session such a call is not
  sent.
- It renews the token when a fifth of its life is left, at most once at a time, and once after the application has
  refused a call with the code that the host names. The pass of a renewal may name an ended token.
- A page sees `signedIn`, `role` and the named attributes.
- When a session ends, or its person or role changes, the runtime clears state, cache, outbox and stored data of all
  plugins before the next page is built.

**Time.** An application that refuses a pass for its time names its own time in the member `time` of the refusal, and only
then. Passes follow it from then on, and the call is sent once more. Only a sealed refusal counts: a direct one could
come from the gateway, which could so date a pass ahead.

**Secret input.** The component `SecretInput` is a native view with its own keypad of digits, in mixed order if the page
asks for it. While it is shown the window is protected against pictures and recordings, a touch through a foreign
overlay is ignored, and no system keyboard, autofill or clipboard takes part. The digits are held in one array of
native memory that is overwritten after sealing. Dart gets the number of digits and at the end the envelope:

```
envelope = canonical JSON { cell, ct, enc, env, kid, v }      v = "1", enc and ct in base64url
ct       = HPKE.Seal(info = "<label> pin envelope 1", aad = canonical JSON { cell, env, kid, v }, plaintext)
plaintext = length (2 bytes) ‖ deterministic CBOR ‖ zeros, 512 bytes
CBOR map = device, nonce, party, pin, purpose, sh, time
```

`kid` is a key of the purpose `pin` in the key document. The native side itself reads the thumbprint of the request
key for `device`. Purpose and hash come from what the secret is for; `nonce` and `party` from the application.
Texts come from the plugin's translations.

**Hints.** The host names in `PluxApplicationSecurity.hints` which of `call`, `screen` and `remote` a pass states in its
member `hints`, each `yes`, `no` or `unknown`, for example `{"call":"no","screen":"unknown"}`. They are statements of the
phone about itself and prove nothing. No permission is asked for. Android cannot say that the screen is not recorded, so
`screen` is `yes` or `unknown` there; iOS knows only `screen`.

## Consequences

- **Positive:** a taken-over plugin or server of the platform gets neither token nor secret, and cannot make a pass.
- **Negative:** on a rooted phone the native memory can be read while a digit is typed. iOS cannot prevent a picture of
  the screen; the digits are therefore never drawn there, only their number.
- **Follow-up:** the picture for a face check, and the mark of a proven request key in the assertion (CR-0013).

## Options in detail

### Option 2

Each host would keep tokens in Dart, where every plugin's process memory also lies, and write its own keypad.
