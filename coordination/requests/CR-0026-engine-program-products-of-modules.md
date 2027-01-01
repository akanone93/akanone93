# CR-0026 The engine program puts together what cash by a code and payments by a program need

| | |
|---|---|
| From | wallet, role W-CORE, `feat/ready-wallet-core` |
| To | wallet, role W-ENGINE |
| Date | 2027-01-01 |
| State | open |
| Needed before | FWA-02 |

## Need

`parts/engine` composes transfers between customers only. Two products of FWA-02 are built in `movement` and reach no
customer before the program hands their parts over.

## Proposal

1. `Engine::service(Module::Cards, …)` with the rule `card_withdrawal`: name shown, account of the partner, longest lifetime 24 h,
   one capture. The partner is the one of `card.cashPartner`. Only the program `service` with the module `cards` may then ask
   with `service_step`.
2. `Programs` of `movement` (mandates of programs) and `Merchants`, so that `merchant_payment` can be started by a program.
3. `Screening::screen_program`: `risk` hears that a program started the payment. It answers as for a payment of the person
   until `risk` has rules of its own; an unknown answer refuses.

## Until then

Both functions are off by their settings. Without the parts the engine refuses with `WLT-1103`; nothing is half done.

## Acceptance

In `tests/transfer` or beside it: an order of cash from quote to capture, and a payment of a program, through the running
programs.

## Decisions

| No. | Question to the maintainer | Recommendation | Answer | Date |
|---|---|---|---|---|

## Delivered
