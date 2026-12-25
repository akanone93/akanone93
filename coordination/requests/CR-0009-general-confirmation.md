# CR-0009 General confirmation that the application can check itself

| | |
|---|---|
| From | wallet, `claude/cool-cerf-suik3f` |
| To | platform |
| Date | 2026-12-23 |
| State | open |
| Needed before | Confirmation in the wallet system (package W3-02) |

**Additional, optional functions.** Everything that exists today stays and remains the default. Each function is switched on and set by the configuration of the application. The platform does not know what it is used for. The whole picture is in [ADR W-0019](../../wallet/docs/adr/w-0019-functions-of-the-platform.md) of the wallet system.

## Need

The platform confirms today with a key in secure hardware that signs `amount`, `currency`, `payee`, `summary`, and only the platform's server checks it (`SEC-027`, `SEC-028`, `SEC-032`, [ADR-0056](../../docs/adr/0056-secure-gateway-and-sca.md)). Two more ways are needed:

1. An application wants a person to confirm something that is no payment, or a payment with more facts.
2. An application with the highest security level wants to check the person's signature itself, so that nobody who takes over the platform's server can state a confirmation that never happened.

## Proposal

1. **Second form of content** beside the present one, chosen per operation: a canonical object (RFC 8785) from the application with `v`, `act` (a code), `rows` (0 to 12, each `key`, `type`, `value`), `ref`, `hash`, `until`. It holds no sentence and no language.
2. **Words from the translations.** The runtime takes the title from `confirm.<act>` and each label from `confirm.<key>` of the plugin's translations. It **formats each value itself** by `type`: `amount`, `account`, `text`, `name`, `number`, `phone`, `date`, `instant`, `percent`, `schedule`, `code`. The words for a value of the type `code` come from `confirm.<key>.<code>`. A label cannot hold the value or replace it. The compiler refuses a release where a title or label is missing in a language. The runtime refuses to sign if one is missing.
3. **What was shown is signed too.** The signature covers challenge, content and `shown`: digest of the plugin release, language, SHA-256 of the lines as shown.
4. **`challenge: platform | application`.** With `application` the challenge is computed on the phone from a fixed text, an ID of the application and the content, so that no call to the platform's server is needed.
5. **`verify: platform | application`.** `platform` is as today and the default. With `application` the runtime gives content, `shown`, challenge, signature and thumbprint of the key to the operation as its evidence; the platform checks what it can and passes it on. `PLX-6073` does not apply then.
6. **`method: biometric | secret | either`.** With `secret` the sheet asks for a secret input (CR-0012), bound to the hash of content and `shown`, and the request key of the phone signs them.
7. **Sheet** of the runtime above all plugins; long text scrolls, and the button works only after the last line was visible. A warning, or a refusal if the application sets it, while another app draws over it or the screen is shared.
8. **Public key** of the confirmation key with its hardware proof is readable by the application, so that it can register it with its own proof of the person.

`SEC-028` and `SEC-032` get the addition: "or the application, where the operation declares `verify: application`". ADR-0056 gets an addition.

## Not asked

No change for applications that use the present form. No knowledge about money.

## Until then

The wallet system builds against a simulator of the runtime.

## Acceptance

A test application confirms "Delete archive" with three rows in two languages and checks the signature with the public key read on the phone. One changed byte in content, language or release fails. A plugin release without a label does not compile. All tests of the present form pass unchanged.

## Decisions

Points that need the maintainer. The receiver asks in its own conversation and may add more.

| No. | Question to the maintainer | Recommendation | Answer | Date |
|---|---|---|---|---|
| D1 | May an operation declare that the application checks the signature itself (`SEC-028`, `SEC-032`, ADR-0056)? | Yes, as an addition; the present way stays the default | | |
| D2 | Are the release and the shown lines part of what is signed? | Yes | | |
| D3 | In which phase is it built? | As early as possible: every wallet payment on the phone waits for it | | |

## Delivered

—

## History

| Date | By | Entry |
|---|---|---|
| 2026-12-22 | wallet | Written |
| 2026-12-23 | wallet | Written again after decisions of the maintainer: codes and values instead of texts, words from the platform's translations, everything as an addition |
