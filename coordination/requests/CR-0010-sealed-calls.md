# CR-0010 Calls passed on directly or sealed

| | |
|---|---|
| From | wallet, `claude/cool-cerf-suik3f` |
| To | platform |
| Date | 2026-12-23 |
| State | accepted |
| Needed before | Service plugins of the wallet system (package W3-01) |

**Additional, optional functions.** Everything that exists today stays and remains the default. Each function is switched on and set by the configuration of the application. The platform does not know what it is used for. The whole picture is in [ADR W-0019](../../wallet/docs/adr/w-0019-functions-of-the-platform.md) of the wallet system.

## Need

Today the gateway reads each request, maps it and sends a new one to the application. An application should be able to choose that its request is passed on as it is, without the platform knowing anything about it, and at the highest security level that nobody on the way can read, change, repeat or invent it.

## Proposal

1. **`transport: mapped | direct | sealed`** for each data source and operation; the security profile can demand a lowest one for all. `mapped` is today's way and the default.
2. **`direct`:** the gateway checks device, level, rate and size, adds its signed statement about the device, and passes method, path and body on unchanged. The application's answer comes back unchanged and carries a signature (RFC 9421) that the runtime checks if the application has set a key for it.
3. **`sealed`:** as `direct`, and the runtime encrypts operation, content, plugin release, language and pass (CR-0012) with HPKE (RFC 9180: DHKEM(P-256, HKDF-SHA256), HKDF-SHA256, AES-256-GCM; a version byte for a later hybrid with ML-KEM-768). The answer is encrypted with a key exported from the same context; messages of a stream are numbered. Sizes are padded in steps. The gateway sees only which data source of which application is called.
4. **Keys of the application.** The public key for sealing comes in a key document of the application, signed by a root key built into the app by configuration (two roots, for an exchange). The document names versions, methods and ends. A weaker method than the document names is refused.
5. Cache, refresh, lists with pages and streams (`DAT-010` to `DAT-012`) work with all three. Content is cached after opening, encrypted as today. Mapping rules that need the content cannot be used with `direct` or `sealed`; the compiler says so.
6. **Second address**, optional: after a set time without an answer of the gateway the runtime sends the same sealed call straight to the application.
7. **Between gateway and application:** TLS 1.3 with certificates on both sides and keys that can lie in secure hardware, certificates of at most 24 h, only expected names. This holds for all three ways if the application asks for it.
8. **Permitted releases**, optional: the runtime loads only plugin releases that stand on a list signed by the application.

Encryption runs outside the UI isolate (L-7).

## Not asked

No knowledge about the content. No keys of the application on the platform's server. No change for data sources without the setting.

## Until then

The wallet system builds against a simulator of runtime and gateway.

## Acceptance

A test application uses all three ways side by side with cache, refresh, pages and a stream. For `sealed` a record of all traffic, logs, traces and memory of the platform's server holds neither path, operation nor content. Exchanged, repeated and changed answers are refused by the runtime. The second address works with the gateway switched off.

## Decisions

Points that need the maintainer. The receiver asks in its own conversation and may add more.

| No. | Question to the maintainer | Recommendation | Answer | Date |
|---|---|---|---|---|
| D1 | Does the runtime encrypt itself, instead of a hook for the application's own code? | Yes: one well tested form for every application | As recommended | 2026-12-31 |
| D2 | Are `direct` and `sealed` allowed in all security profiles, and may `maximum` demand `sealed`? | Yes | As recommended | 2026-12-31 |
| D3 | Is a second address allowed that does not pass the gateway? | Yes, only for `sealed` and only if the application sets it | As recommended | 2026-12-31 |

## Delivered

On `plux3_cld` since `f3a3ca2ed`, runtime 0.7.0, [ADR-0150](../../docs/adr/0150-direct-and-sealed-calls.md):

- `transport: direct` and `sealed` on a data source; the contract and the test vectors to check your side against: `schema/testdata/sealed/vectors.json`.
- The runtime reads the application's public keys at the `keysPath` it is given and answers to the status codes 421 and 422 as the ADR says.
- A confirmation may lie inside a sealed call.

Tested in Go and Dart against the same vectors. Not delivered: the signature of an answer (RFC 9421), and client certificates in secure hardware. Not yet proven on a phone; iOS is unproven.

## History

| Date | By | Entry |
|---|---|---|
| 2026-12-22 | wallet | Written |
| 2026-12-23 | wallet | Written again after decisions of the maintainer: today's way stays, `direct` and `sealed` are additions, the encryption is a function of the runtime and no longer a hook |
| 2026-12-31 | platform | Answers of the maintainer entered; built and on `plux3_cld` (`f3a3ca2ed`), to be built against now. State stays `accepted` until it is proven on a phone |
| 2026-12-31 | platform | Beside it, the form for money is there: `money: minorUnits` on a data source (ADR-0154, vectors `schema/testdata/data/minor_units.json`), so `wallet/plugins/platform/money-form.json` can go |
| 2026-12-31 | platform | On a Galaxy A34 (Android 16): the native key agreement of a sealed call gives what the receiver computes, 9 ms each. A whole sealed call from a phone through a gateway is not yet shown, and iOS is not. State stays `accepted` |
