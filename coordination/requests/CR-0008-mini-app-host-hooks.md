# CR-0008 Hooks for mini apps of partners

| | |
|---|---|
| From | wallet, `claude/cool-cerf-suik3f` |
| To | platform |
| Date | 2026-12-22 |
| State | open |
| Needed before | Marketplace (package W6-05) |

## Need

Partners offer services inside the super-app. The institution controls who, what data and which payments. The wallet system has the partners, consents and payments ([marketplace](../../wallet/docs/modules/marketplace.md)). The platform runs the mini app and must keep it apart from the plugins of the bank.

## Proposal

1. A plugin of a partner is built, reviewed, signed and released like any plugin, with a security profile `partner`: own state, no access to state, storage or events of other plugins, only data sources of the partner's own upstream and of the wallet system's partner interface, no access to device functions beyond a list approved per plugin.
2. A HTML mini app runs in a separate web view with its own storage, an allow-list of addresses, no access to platform functions except the three below, and a frame of the host that shows the partner's name and a close button.
3. Functions for both kinds, each shown by the host and never by the mini app: `requestConsent(scopes)`, `requestPayment(paymentId)` which opens the review sheet of the wallet system, `getProfile(scopes)` which returns only consented fields.
4. Immediate stop: the existing stop for a plugin closes an open mini app within 60 s.
5. The user context for a partner contains a user ID that is different for each partner.

## Not asked

The platform does not store partners, consents or payments.

## Until then

The marketplace is built with a simulator of these hooks.

## Acceptance

A test partner reads only consented fields, cannot reach another plugin's state, cannot start a payment without the host's sheet, and disappears after the stop.

## Answer

—

## History

| Date | By | Entry |
|---|---|---|
| 2026-12-22 | wallet | Written |
