# CR-0027 The floats of outlets in the engine program

| | |
|---|---|
| From | wallet, role W-CORE, `feat/ready-wallet-core` |
| To | wallet, role W-ENGINE |
| Date | 2027-01-01 |
| State | open |
| Needed before | FWA-16 |

## Need

`movement` now moves the float of an outlet: `cash_in`, `cash_out`, `float_transfer`, and bills, airtime and claim
transfers that somebody pays in cash (`AGT-050`, `AGT-060`, `AGT-081`, `AGT-082`). `agents`, `payments` and `transfers`
ask for these offers over the network. The engine program refuses every one of them until it names the limits of the
agent, which is the intended default.

## Proposal

In `parts/engine/src/directory.rs`, two methods of `Directory` that today have a refusing default:

1. `learn_agents(ctx, purpose, agents)`: as `learn`, for the party of each agent, asked of `parties` before the
   transaction.
2. `agent(tx, float, agent)`: the `LimitSide` of the agent as `wallet` builds it for a customer, with the keys `Party` and
   `Wallet`. Nothing where the agent is unknown, not `active` or the answer is older than for a customer.

The offer names the outlet in `counter` (and `counter_receiver` for float to float); the module checks with
`Wallets::outlet_of` that the float is the one of exactly this outlet. Nothing has to be added for that.

The fixtures of rules need the channel `outlet` and the role `agent`, otherwise `pricing-limits` finds no fee rule.

## Until then

Every offer at a counter is refused; no money moves. It also needs the phone in the session (CR-0023).

## Acceptance

In `parts/engine/tests/e2e`: a cash-in from offer to booking, one refused because the agent is blocked, and one refused
because the named outlet has another float.

## Decisions

Written by the receiver. One line for each point that the maintainer has to decide, answered in the receiver's own conversation.

| No. | Question to the maintainer | Recommendation | Answer | Date |
|---|---|---|---|---|

## Delivered

Written by the receiver: branch, commit or pull request; what differs from the proposal and why; files of the contract; tests with their commands and results; what the sender has to change now.

## History

| Date | By | Entry |
|---|---|---|
