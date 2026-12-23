# CR-0007 USSD: a small gateway for secret input

| | |
|---|---|
| From | wallet, `claude/cool-cerf-suik3f` |
| To | platform (USSD) |
| Date | 2026-12-23 |
| State | open |
| Needed before | USSD in the wallet system (package W7-04), and before the platform builds sign-in and PIN for USSD |

**Additional, optional functions.** Everything that exists today stays and remains the default. Each function is switched on and set by the configuration of the application. The platform does not know what it is used for. The whole picture is in [ADR W-0019](../../wallet/docs/adr/w-0019-functions-of-the-platform.md) of the wallet system.

## Need

An application with a high security level wants that the large USSD server never sees a secret, not even for a moment. In the present design (`USSD-021`) the role `ussd` of plux-server receives the typed digits and encrypts them. A break-in there would expose every PIN.

**Decided by the maintainer on 2026-12-23, in the conversation of the wallet session:** a small separate gateway, run by the institution, receives the PIN and encrypts it at once. The receiver confirms this in its own conversation (D1).

## Proposal

1. **`ussd-gateway`**, a separate small program of the platform, without a database, that an institution runs itself. The operator's line ends there. It passes ordinary pages and inputs between operator and role `ussd` on unchanged. The institution can also run without it; then today's design holds.
2. **Secret step.** A page can have a step `secret`. For it the role `ussd` sends the gateway: the page text; the content that is confirmed (canonical object with `act`, `rows`, `ref`, as in CR-0009; for a private page an `act` without rows); language; digest of the plugin release.
3. **The gateway checks the page.** It holds the text pack of the approved release (point 5), writes the page itself from content and language, and compares. If one character differs, then it sends nothing to the phone and ends the session. The words that ask for a secret stand in the text pack; an ordinary page that contains one of them is refused as well.
4. **The gateway encrypts.** It seals the typed digits with HPKE to the application's public key, bound to the hash of content and shown text, signs the envelope with its own key, and passes the envelope on in the place of the digits. The envelope also takes a one-time number and an ID that the application has given with the page. The role `ussd`, its logs and its memory never hold a digit. The auth delegate of `HST-010` (`verify`, `consent`) gets the envelope and stays otherwise as it is.
5. **Text pack.** An export of the translations of a published release: digest of the release, languages, keys, texts with typed places, signed with the release metadata. It is general: other backends use it for messages outside the app.
6. **Caller.** The gateway signs the start of each session (session, number, operator, time), so that the application knows that somebody has really dialled. `identify` with this statement opens the public menu only. Private pages and actions need `verify`. The application answers with result, opaque token, lifetime, language, remaining attempts, time of unlock, and a code for a refusal, never with a text.
7. **State.** The role `ussd` keeps the state of a running session encrypted and deletes it at the end. An operation of the application ends the running sessions of a person.
8. Long pages: the gateway divides them by one documented rule, so that the same content always gives the same pages. The compiler checks each language with the longest values.
9. The contract files and a test kit that plays operator, role `ussd` and application are merged before the implementation.

## Not asked

No change of the menu model. No word about payments or banks. No storage of PINs or customers.

## Until then

The wallet system builds the receiving side against a simulator. USSD is not in `live`.

## Acceptance

With the gateway: a search of logs, traces and memory of plux-server after a session finds no digit of the PIN. A page changed by the role `ussd` is not sent. An envelope from one page opens nothing for another content. Without the gateway all present tests pass unchanged.

## Decisions

Points that need the maintainer. The receiver asks in its own conversation and may add more.

| No. | Question to the maintainer | Recommendation | Answer | Date |
|---|---|---|---|---|
| D1 | Does the small gateway receive the secret, instead of the role `ussd` as in `USSD-021`? | Yes, as an optional program; `USSD-021` stays for installations without it | | |
| D2 | Is the gateway part of the present USSD phase? | Yes: its contract now, before sign-in and PIN are built; its program in the same phase | | |
| D3 | Is the text pack a published format of the platform? | Yes | | |

## Delivered

—

## History

| Date | By | Entry |
|---|---|---|
| 2026-12-22 | wallet | Written |
| 2026-12-23 | wallet | Written again after decisions of the maintainer: a gateway of the platform instead of a relay of the application, page checked against the text pack, no storage delegate asked for |
