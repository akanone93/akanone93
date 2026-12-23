# CR-0006 No payments in the core of the platform

| | |
|---|---|
| From | wallet, `claude/cool-cerf-suik3f` |
| To | platform |
| Date | 2026-12-22 |
| State | open |
| Needed before | Start of the payments phase of the platform |

## Need

The maintainer decided on 2026-12-22: the platform is a general tool for every application. It builds and delivers plugins, gives them a fast and secure mobile experience, and protects what it touches as strongly as the security level asks. It does not know whether a plugin transfers money or takes notes.

The platform's plan contains a phase for payments and commerce. If the platform processes payments, it knows what its plugins do, and there are two records of the same payment.

## Proposal

1. The core of the platform (server, compiler, runtime, Studio) contains no field, operation or table that means money, a payment, a payee or an account.
2. What an app without the wallet system needs for payments is an **optional package** beside the core, like any other device function: adapters to payment sheets of the operating system and of card providers, purchases in the app stores. It uses the general confirmation of [CR-0009](CR-0009-general-confirmation.md).
3. The platform does not build balances, wallets, a ledger, settlement, refunds with a money record, agent or merchant functions.
4. The phase gets a new title and a new list of requirements. The maintainer decides what stays.

## Not asked

No dependency on the wallet system. No removal of finished code without a decision of the maintainer.

## Until then

The wallet system uses nothing of that phase.

## Acceptance

A search of the core for the words of point 1 finds nothing that is needed to run. The plan of the phase names the optional package and its limits.

## Decisions

| No. | Question to the maintainer | Recommendation | Answer | Date |
|---|---|---|---|---|

## Delivered

—

## History

| Date | By | Entry |
|---|---|---|
| 2026-12-22 | wallet | Written |
| 2026-12-22 | wallet | Changed after the maintainer's decision that the platform does not know what a plugin does: payment screens and actions move from the core into an optional package |
