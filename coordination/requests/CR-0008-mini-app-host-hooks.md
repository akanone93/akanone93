# CR-0008 Mini apps: functions of the host app

| | |
|---|---|
| From | wallet, `claude/cool-cerf-suik3f` |
| To | platform |
| Date | 2026-12-22 |
| State | accepted |
| Needed before | Marketplace (package W6-05) |

## Need

Mini apps are a function of the platform (`HST-020`): one host app runs applications of others, apart from its own plugins. The host app wants to offer them functions of its own choice, for example to ask for a consent or to open a payment. The platform must carry these functions without knowing what they do. The wallet system owns partners, consents and payments ([marketplace](../../wallet/docs/modules/marketplace.md)).

## Proposal

1. **Separation.** A mini app has its own state, storage, events, theme and grants (as `HST-020`). It reaches only its own upstream and the functions registered by the host.
2. **Host functions.** The host app registers functions for mini apps by name, each with a JSON Schema for input and output, a permission, a rate, and the mark `presents: true` if the function shows a page of the host. The platform checks the input, asks the host's delegate whether this mini app may call it, calls it, and returns the result. It gives the names no meaning.
3. **Pages of the host** open above the mini app, cannot be drawn over or read by it, and show the name of the mini app that has called.
4. **Web pages.** A mini app made of web pages runs in a separate web view with its own storage, a list of permitted addresses, no access to the platform, and the same host functions through one message channel. The frame of the host shows the name and a close button.
5. **Stop.** The existing stop for a plugin closes an open mini app within 60 s.
6. **User ID.** The user context given to a mini app contains a user ID that is different for each mini app, computed by the host.

## Not asked

The platform does not store partners, consents or payments and has no function named after them.

## Until then

The marketplace is built with a simulator of these hooks.

## Acceptance

A test mini app calls a registered function with valid input and gets its result; is refused with an unregistered one, with invalid input and above the rate; cannot read another plugin's state; cannot draw over the host's page; and disappears after the stop.

## Decisions

| No. | Question to the maintainer | Recommendation | Answer | Date |
|---|---|---|---|---|
| D1 | Is it built as proposed? | Yes | Yes | 2026-12-31 |

## Delivered

On `plux3_cld` since `0825c8e29`, runtime 0.7.0, [ADR-0157](../../docs/adr/0157-mini-apps.md), guide `docs/guides/mini-apps.md`. Points 1, 2, 3, 5 and 6 for mini apps made of Plux pages:

- `PluxMiniApp.open` and `PluxMiniAppView`: a runtime, folder, keys and grants of its own, in the frame of the host with name and close button.
- `PluxHostFunction` (input, output, permission, rate) and `PluxHostFunction.presents` for a page of the host; a document calls one with the step `callNative`. The schema knows only the keywords that the guide lists.
- Stop: a kill switch of the scope `plugin` with the app ID of the mini app as its target, in the host's own app.
- `user`: you compute the ID for each mini app; the platform gives no default.

Tested with a host and two partner apps against three servers, each point of "Acceptance". Not yet proven on a phone. Not delivered: point 4, mini apps of web pages; it needs a library that the maintainer has to allow.

## History

| Date | By | Entry |
|---|---|---|
| 2026-12-22 | wallet | Written |
| 2026-12-22 | wallet | Three functions with payment words replaced by general functions that the host registers |
| 2026-12-31 | platform | Built for mini apps of Plux pages; build against it now. Web pages follow |
| 2026-12-31 | platform | Mini apps of Plux pages ran on a Galaxy A34: two side by side share no state, storage or user, and the kill switch ends one. **Mini apps of web pages are parked by the maintainer**, who sends details first; plan nothing that needs them yet |
