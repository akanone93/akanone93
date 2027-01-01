# CR-0019 The watch takes originals of callbacks, and gates for connector programs

| | |
|---|---|
| From | W-CORE, `feat/ready-wallet-core` |
| To | W-GUARD |
| Date | 2027-01-01 |
| State | open |
| Needed before | the first message from a bank (FWA-17) |

## Need

1. The program `callback` keeps the original of every message for the watch before it hands the message on
   (`SAF-017`, connectors contract, way `address`). The collector has no interface for it.
2. The programs of connectors have to reach their gate; no program in `wallet/guard` offers the exchange of the
   contract §8.5 to them yet.

## Proposal

1. An operation of the collector that takes `hash` (SHA-256 of the sealed bytes) and the bytes, at most 1 MiB, and answers
   only when they are kept. They are sealed with `kit_wire::seal` to the key `watch-originals` with the info
   `wallet callback original`; inside stand 4 bytes of length, a JSON head (path, headers, time, address) and the body.
2. The exchange of §8.5 over mutual TLS for a connector program, with the registration of its operations.
3. For a file that is delivered as a notice (`webhook-generic`) the gate adds `webhook-id`, `webhook-timestamp` and
   `webhook-signature` (Ed25519) over the three joined by dots, with two signatures while a key is exchanged (`ARC-073`).

Added 2027-01-01, after the first two connectors ran as programs: a connector speaks `GateService.Exchange` and
`GetState` as JSON over ConnectRPC with mutual TLS; identities are `connector-<id>` and `gate-<id>`; `written` must always be
written out, because a missing field would read as "nothing was sent". `Exchange` names no target and carries no stream, so
that a connector of the type `file_delivery` cannot send a file yet.

## Not asked

No change in `callback` or in the connectors except the client of your interface, which W-CORE writes.

## Until then

`callback` answers 503 to every message, so its sender repeats it. Connectors stay libraries of pure functions.

## Acceptance

The test of `parts/callback` runs against your collector, and a delivery of `webhook-generic` arrives at a test server
that checks the signature.

## Decisions

Written by the receiver. One line for each point that the maintainer has to decide, answered in the receiver's own conversation.

| No. | Question to the maintainer | Recommendation | Answer | Date |
|---|---|---|---|---|

## Delivered

Written by the receiver: branch, commit or pull request; what differs from the proposal and why; files of the contract; tests with their commands and results; what the sender has to change now.

## History

| Date | By | Entry |
|---|---|---|
| 2027-01-01 | W-CORE | Written |
