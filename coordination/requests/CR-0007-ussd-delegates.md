# CR-0007 USSD: secret input and delegates

| | |
|---|---|
| From | wallet, `claude/cool-cerf-suik3f` |
| To | platform (USSD) |
| Date | 2026-12-22 |
| State | open |
| Needed before | USSD in the wallet system (package W7-04) |

**Being rewritten since 2026-12-23** after two decisions of the maintainer (see the announcements in the [README](../README.md)). Nothing should be built from the present text. Decided on 2026-12-23: a small separate gateway, run by the institution, receives the PIN that is typed on USSD and encrypts it at once for the service that checks it. The role `ussd` of plux-server never sees it. Sign-in and PIN should not be started before the new text is here.

## Need

USSD is a function of the platform: the same plugins, shown as text menus, for any application. Some inputs are secrets (a PIN, a one-time code). An application with a high security level wants the platform never to see them, not even for a moment. It also wants to recognise the caller and to keep the data of the channel itself. Requirements `PLT-040` to `PLT-044`.

## Proposal

1. **Secret input.** A step of a USSD page can be marked `secret`. The platform then sends with the page: `secret: true` and an ID of the step. A page can carry an opaque reference of at most 64 characters, which the data source of the application gave for it; pages that follow each other with the same reference belong together. A page can also take its whole text from the data source instead of from the plugin; the platform then sends it unchanged and adds nothing. It accepts as the answer an opaque token instead of digits, passes it to the sign-in delegate or data source, and neither logs nor shows it.
2. **Relay in front.** The interface between the operator's line and the platform is a documented contract with example messages. The application may place its own relay between both, which passes everything on, seals a secret input with a key of the application, and puts the token in its place. The relay may refuse to send a page; the platform then ends the session. Without a relay the platform itself seals the input to a public key that the application has registered (HPKE), so that its memory holds the digits only until then.
3. **Sign-in delegate** in two steps. `Start` gets the phone number confirmed by the operator and answers without a secret, so that the menu opens at once. `Verify` gets the token of a secret input, either for private pages of this session or for one action together with the reference and the text of the pages that belong to it. Both answer with: result, token of the application, lifetime, user context, remaining attempts, time of unlock, and a text key for the refusal.
4. **Storage delegate** with versions, size limit, expiry per entry, and an operation that deletes everything of one person.
5. **End of sessions:** an operation with which the application ends running USSD sessions of a person.
6. The contract files of 2 to 5 are merged before their implementation, with example messages, error codes, time limits and the rules for signatures. A test kit plays the platform's side, so that both sides can be tested without an operator.

## Not asked

No change of the menu model. No word about payments or banks in the contract.

## Until then

The wallet system builds against an own simulator with the expected contract, and adapts when the final files are merged.

## Acceptance

The contract suite of the wallet system passes against the platform's test kit. A search of the platform's logs, traces and memory after a session finds no digit of the PIN.

## Decisions

| No. | Question to the maintainer | Recommendation | Answer | Date |
|---|---|---|---|---|

## Delivered

—

## History

| Date | By | Entry |
|---|---|---|
| 2026-12-22 | wallet | Written |
| 2026-12-22 | wallet | Secret input and the relay added; wording made neutral, because the platform does not know what the input is for |
| 2026-12-23 | wallet | Reference of a page and text from the data source added. The hash of the page is no longer asked of the platform, because the relay computes it from what it has really sent |
