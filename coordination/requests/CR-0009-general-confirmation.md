# CR-0009 General confirmation with evidence for the application

| | |
|---|---|
| From | wallet, `claude/cool-cerf-suik3f` |
| To | platform |
| Date | 2026-12-22 |
| State | open |
| Needed before | Confirmation with finger or face in the wallet system (package W3-02). Not needed for a start with the PIN |

**Being rewritten since 2026-12-23** after two decisions of the maintainer (see the announcements in the [README](../README.md)). Nothing should be built from the present text.

## Need

The platform confirms today with a key in secure hardware that signs a summary with the fixed members `amount`, `currency`, `payee`, `summary` (`SEC-027`, `SEC-028`, [ADR-0056](../../docs/adr/0056-secure-gateway-and-sca.md)). Two things do not fit the maintainer's decision of 2026-12-22 that the platform is neutral and that approvals on the phone stay in the platform:

1. **The content is about payments.** An application that wants a confirmation for signing a document, deleting an archive or opening a door cannot use it.
2. **The proof stays in the platform.** `SEC-028` and `SEC-032` let only the platform's server verify the signature; the application gets a statement that it was verified. Whoever takes over that server can state a confirmation that never happened. An application with the highest security level must be able to check the person's signature itself.

## Proposal

1. **Content.** A confirmation has a content written by the application: canonical JSON (RFC 8785) with `v`, `title`, `rows` (1 to 12, each `key`, `label`, `value`), `ref`, `hash`, `until`, `lang`. The runtime shows the title and every row completely and signs exactly these bytes after the challenge, as today. The platform gives no key a meaning. The present four-member form stays valid as form 1.
2. **Challenge** from the platform's server as today, or 32 bytes from the application, chosen for each operation (`challenge: platform | application`). With `application` no call to the platform's server is needed, so a confirmation also works while that server cannot be reached.
3. **Evidence.** After the signature the runtime hands the application's host package: content bytes, challenge, signature (64 bytes, ES256), thumbprint of the key. The gateway may forward the same in a header; it is not required.
4. **Verification.** `verify: platform` as today, or `verify: application`: the platform checks what it can check (registered key, single use of its own challenge) and forwards; the application verifies the signature itself. For `application`, `PLX-6073` does not apply.
5. **Key on the phone.** The host package can read the public key and its thumbprint, and the attestation evidence of the key, through the runtime's interface (`confirmation.publicKey()`), so that the application enrols it with its own proof of the person.
6. **Sheet.** Drawn by the runtime, above all plugins; long text scrolls and the button works only after the last row was visible; a plugin cannot change, cover or start it without the content on screen.
7. The compiler offers `confirm` for every action and data-source operation, not only for those with a `transaction` mapping.

## What this touches

`SEC-028` ("only the Plux server") and `SEC-032` must be changed, with an ADR that revises ADR-0056. This is signing and a security default: the maintainer decides (AGENTS.md §7).

Wording proposed for `SEC-028`: "… the signed payload contains the content exactly as displayed. The operation declares who verifies it: the Plux server, or the application, which receives the content, the challenge, the signature and the key's thumbprint."

## Not asked

No change for applications that use the present form. No knowledge about money in the platform.

## Until then

Payments are confirmed with the PIN and a key of the wallet system's own host package. The platform's signature is not used for them.

## Acceptance

A test application without any relation to payments confirms "Delete archive 2019" with three rows and verifies the signature with a few lines of code and the public key read on the phone. The wallet system's contract suite passes with `verify: application`. The same content with one changed byte fails. All tests of the present form pass unchanged.

## Decisions

| No. | Question to the maintainer | Recommendation | Answer | Date |
|---|---|---|---|---|

## Delivered

—

## History

| Date | By | Entry |
|---|---|---|
| 2026-12-22 | wallet | Written |
