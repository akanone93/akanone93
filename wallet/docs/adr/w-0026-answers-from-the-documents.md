<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-->

# W-0026 Four questions that the documents answer

**Status:** Accepted, 2026-12-27. The maintainer decided point 4 and the rule of point 5, and asked that the documents be searched for the other three.

## Context

The leading session had put four questions to the maintainer. The maintainer pointed out that the documents of the plugin platform answer the last one, and asked to search the documents before every question. The search answered the other three as well. Two of the four recommendations made before it were wrong (points 1 and 4), and one was stricter than the text (point 2).

## Decision

1. **Library `x509-parser` in guard, PIN service and watch: no.** [W-0013](w-0013-dependencies.md) §5 gives these programs the row for TLS "and no other library", and §7 says "never more". The row for TLS holds `rustls-webpki`, which reads all that is needed: the name (`valid_uri_names`) and both ends of the lifetime (`Error::CertNotValidYet`, `Error::CertExpired` name them). The code changes, not the list. The programs of the backend keep `x509-parser`.
2. **After "Stop everything": the reason of the stop decides.** [Proofs](../contracts/proofs.md) §10 knows the reason `own_stop` for a stop that the person has asked for.
   - `own_stop`: [trust](../modules/trust.md) §4.1 and §4.3 hold. Reading, messages, reports and incoming money go on, the person can sign in, and the lift needs `approve+` from a phone registered before the stop and `trust.liftWait`. What the person signs for the lift is the act `change`, as for every operation without an act of its own (proofs §2.1).
   - Every other reason: `IDN-124/a` holds. Every request is refused, and only two signatures of staff lift the stop.
   - A stop whose reason a program does not know counts as one of the second kind.
3. **First access administrators: the persons on the list of the key ceremony.** `STF-060` asks for at least four persons in at least two groups, signed by two custodians, and `STF-061` renews the list when access administrators are missing, so the list is what makes them. Their keys may administer persons and rights and nothing else, and only until two persons hold this right by signed assignments. It never comes back for a person from whom it was taken. The guard is built this way (`guard.md`, decisions); `staff`, the PIN service and the shared check of the parts follow.
4. **Hardware proof of a phone: the platform's server checks it.** The platform verifies the evidence of Apple and Google and pins their roots (`SEC-002` to `SEC-005`, `SEC-007`, [ADR-0012](../../../docs/adr/0012-dpop-hardware-keys-and-attestation.md)); device trust belongs to it ([W-0017](w-0017-neutral-platform.md) point 2). The wallet system does not repeat this work.
   - The signed assertion that comes with `identity.RegisterDevice` names the thumbprints of the keys whose hardware proof the platform has checked. This member does not exist yet: [CR-0013](../../../coordination/requests/CR-0013-proven-keys-in-the-assertion.md).
   - `identity` checks the assertion (`PLT-003`), the level `AL2`, and that exactly the thumbprints of the content `phone_add` are named. If one is missing, then the phone does not become trusted (`WLT-1365`).
   - The statement is a condition and never enough. The PIN proof over both thumbprints and the check by the guard stay as they are, and the guard believes no word of the platform.
5. **Rule for every session: search first, ask last** ([conventions](../conventions.md) §7).

## Consequences

- A taken-over platform could state that a key made in software lies in hardware. It gains no payment by this, because the key still needs the PIN of the customer, but the loss of such a phone would weigh more. This is in the [breach analysis](../breach-analysis.md).
- Until CR-0013 is delivered no phone can become trusted in `live`; tests use a simulator of the platform.
- Code that still has to follow stands in [open findings](../../notes/open-findings.md) under "Code after W-0026".

## Alternatives considered

| Alternative | Reason against |
|---|---|
| `x509-parser` in the short lists | One more supplier in the programs that hold keys and PINs, for something a present library can do |
| Refuse everything after an own stop | The person could neither see nor lift the own stop; `trust.md` would be void |
| A right in the signed list of the ceremony | A second source of rights beside the signed assignments |
| `identity` checks the evidence of Apple and Google itself | The same roots, lists of withdrawn keys and changes of two suppliers would be kept twice; W-0017 has already refused it |
