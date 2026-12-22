# CR-0006 Scope of the platform's payments phase

| | |
|---|---|
| From | wallet, `claude/cool-cerf-suik3f` |
| To | platform |
| Date | 2026-12-22 |
| State | open |
| Needed before | Start of the payments phase of the platform |

## Need

The platform plans a phase for payments and commerce. The wallet system has an engine for every movement of money. If both build payment processing, there will be two records of the same payment. The maintainer decided that the wallet system moves money, and that the platform keeps payment screens and actions.

## Proposal

1. The platform keeps: payment widgets, the action `startPayment` for apps without the wallet system, adapters to card and payment providers in the app, purchase components, the payment signature.
2. The platform does not build: balances, wallets, a ledger, settlement, refunds with a money record, agent or merchant functions.
3. The plan of the phase states: "When the wallet system is installed, service plugins move money only through its interface. `startPayment` is not used by them."
4. Useful for both: a payment sheet component that takes the quote of the wallet system (amount, fee, total, payee, rate, warnings) and starts the payment signature, so that every service shows the same sheet. Fields are listed in `wallet/docs/modules/movement.md` §2.1.

## Not asked

No dependency on the wallet system.

## Until then

The wallet plugins use their own review sheet, built from existing widgets.

## Acceptance

The plan of the phase contains the texts of 1 to 3.

## Answer

—

## History

| Date | By | Entry |
|---|---|---|
| 2026-12-22 | wallet | Written |
