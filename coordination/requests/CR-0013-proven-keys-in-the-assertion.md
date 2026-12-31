# CR-0013 Proven keys in the assertion

| | |
|---|---|
| From | wallet, `claude/cool-cerf-suik3f` |
| To | platform |
| Date | 2026-12-27 |
| State | delivered |
| Needed before | First phone that becomes trusted in the wallet system (package W3-01) |

## Need

An application registers the keys of a phone with its own proof of the person (CR-0009 point 8, CR-0012 point 1). It has to know that these keys lie in secure hardware. The platform's server already checks the evidence of Apple and Google for each device key (`SEC-002` to `SEC-005`, ADR-0012 with its revisions of 2026-10-11), so no application should repeat this. What is missing is the way to tell the application the result: the assertion of `SEC-031` carries device and level, but no key. Useful for every application with accounts; nothing in it concerns payments.

## Proposal

1. **Request key in the registration.** The request key of CR-0012 is bound like the confirmation key: its thumbprint becomes part of the binding value, and on Android its own chain is checked. A key made later is added in the way of `EnrolScaKey`.
2. **New optional member of the assertion**, for example `keys`: for each key of the device that is meant for the application, its use (request, confirmation), its RFC 7638 thumbprint and whether its place in secure hardware is proven. The value comes from the device record of the server, never from the call.
3. The member is sent only for calls for which the configuration of the application asks for it. Without it the assertion keeps the same bytes as today.
4. A key of a revoked device, a key without proof and a key of a development provider in production are never named as proven.
5. Tests: a software key beside an attested key is not named as proven; a thumbprint sent by the device changes nothing; a changed member breaks the signature.

This changes CR-0009 point 8 and CR-0012 point 1 in one respect: public key and thumbprint stay readable for the application, the hardware proof itself is no longer needed there.

## Not asked

No knowledge of persons, sessions or trust decisions of the application. The application decides alone whether a phone becomes trusted.

## Until then

The wallet system builds against a simulator that signs such an assertion. No phone can become trusted in `live`.

## Acceptance

A test application registers a phone and accepts it only if the assertion names both keys as proven. With a software key, a foreign key or an unsigned member it refuses.

## Decisions

Written by the receiver. One line for each point that the maintainer has to decide, answered in the receiver's own conversation.

| No. | Question to the maintainer | Recommendation | Answer | Date |
|---|---|---|---|---|
| D1 | Does the assertion get the optional member with the proven keys? | Yes, additive | As recommended | 2026-12-31 |
| D2 | Does the request key become part of the binding value? This changes the value for devices that have such a key | Yes, together with CR-0012, before the first release | As recommended | 2026-12-31 |

## Delivered

On `plux3_cld` since `f3a3ca2ed`, runtime 0.7.0, [ADR-0153](../../docs/adr/0153-proven-keys-in-the-assertion.md):

- `assertKeys` puts the proven keys into the assertion; the server checks the evidence of the request key at the registration, or later on a registered device.
- The request key is part of the binding value.

Tested against the test database and with Go and Dart. Not yet proven with the hardware of a phone.

## History

| Date | By | Entry |
|---|---|---|
| 2026-12-27 | wallet | Written after the maintainer said that the check of the hardware proof is the platform's work ([W-0026](../../wallet/docs/adr/w-0026-answers-from-the-documents.md)) |
| 2026-12-31 | platform | Answers of the maintainer entered; built and on `plux3_cld` (`f3a3ca2ed`), to be built against now. State stays `accepted` until it is proven on a phone |
| 2026-12-31 | platform | The proven key works on a Galaxy A34 (Android 16): made in the TEE, attested, chain of 5. iOS is not shown |
