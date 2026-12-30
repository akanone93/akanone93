# W-0006 Approval by payment signature or sealed PIN; the PIN stays outside plugins

**Status:** Replaced, 2026-12-22, by [W-0016](w-0016-confirmation-evidence.md). The host package of point 1 is dropped by [W-0019](w-0019-functions-of-the-platform.md)

## Context

A payment must be approved by the right person, for exactly this content. The platform offers a payment signature with a hardware key and biometrics, bound to amount, currency and payee. Not every phone has reliable biometrics, and many customers know only a PIN. Plugins are delivered from a server and must never be able to see a PIN.

## Decision

1. The first method is the payment signature of the platform. The second is a PIN entered in a screen of the host package `wallet_identity`, encrypted on the phone to the public key of the PIN service together with the hash of the approved content.
2. The PIN service is the only place that can open the envelope. Its key stays in the key service. The gateway, the interface role and the plugins pass on ciphertext.
3. USSD uses the PIN over the operator's network with lower limits.
4. Codes by SMS never approve a payment.
5. Every approval is stored with the hash of its content, is used once, and expires after a short time.

## Consequences

- Both methods prove the same thing and are checked in one place, `identity.VerifyApproval`.
- The summary shown to the customer is written by the server and is part of what is signed or sealed.
- The app needs a release when the PIN screens change; plugins do not.

## Alternatives considered

| Alternative | Reason against |
|---|---|
| PIN field in a plugin page | A faulty or hostile plugin could read the PIN |
| One-time code by SMS | Open to SIM swap and to customers reading codes to a caller; regulators are withdrawing it |
| Biometrics only | Excludes phones without it and customers who do not want it |
