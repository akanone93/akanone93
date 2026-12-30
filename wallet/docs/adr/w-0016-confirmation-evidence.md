# W-0016 The person's own signature travels to the exit

**Status:** Accepted, 2026-12-22. Replaces [W-0006](w-0006-approval-methods.md). Points 1 and 5 are changed by [W-0019](w-0019-functions-of-the-platform.md): the platform's runtime shows codes and values with the words of the plugin and takes the PIN.

## Context

In the first design the gateway of the platform checked the customer's signature and told the wallet system that it was valid. Whoever takes over that server could then approve any payment. In 2025 several large thefts worked this way: all approvals were given, but on the word of a part that had been taken.

## Decision

1. The person confirms on the phone, in a sheet shown by the app itself and not by a plugin. The signature covers every line that was shown.
2. The evidence, not a statement about it, travels with the movement: content, challenge and signature, or a PIN proof signed by the PIN service ([proofs](../contracts/proofs.md)).
3. It is checked by `identity` before a movement starts and again by the guard before money leaves. The guard has its own register of the customers' public keys and computes the shown content again from the instruction.
4. A public key enters both registers only with a PIN proof that names it. The PIN is known neither to the platform nor to the engine.
5. The PIN is entered in a screen of `wallet_identity`, sealed on the phone, and opened only inside the PIN service, a program of its own.
6. Confirmation by signature and by PIN prove the same thing. USSD uses the PIN with low caps.
7. Codes by SMS never approve anything.
8. Payments without the person at that moment (schedule, mandate, interest, inbound) have proof classes of their own ([proofs](../contracts/proofs.md) §13). No movement type is without a class.

## Consequences

- Taking over the gateway, the front programs, `identity` or the engine is not enough to send money out.
- The platform must hand over the evidence and let the app show a general content. Both are asked for in [CR-0009](../../../coordination/requests/CR-0009-general-confirmation.md); a way without a change exists until then ([platform integration](../platform-integration.md) §8).
- The guard needs a definition of the shown text that is computed, not written: it is part of the library `proofs`.
- A customer who loses phone and PIN goes through recovery, and the guard starts a quiet period with low caps by itself.

## Alternatives considered

| Alternative | Reason against |
|---|---|
| Trust in the gateway's assertion | One taken server approves everything |
| An own approval screen and key in `wallet_identity` | Would build the platform's confirmation a second time; the platform offers it to every plugin |
| Proof only for large amounts | Attackers split amounts; the check costs about a millisecond |
