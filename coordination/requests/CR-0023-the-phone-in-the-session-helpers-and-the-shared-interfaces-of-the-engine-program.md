# CR-0023 The phone in the session, helpers and the shared interfaces of the engine program

| | |
|---|---|
| From | wallet, role W-CORE, `feat/ready-wallet-core` |
| To | wallet, role W-ENGINE |
| Date | 2027-01-01 |
| State | open |
| Needed before | RUN-01, FWA-02, FWA-10 |

## Need

Four things that modules now bring need the program of the engine or `identity`:

1. **The phone of the person.** `movement` makes an offer only for a known phone (`DeviceId`). Nothing in `kit/request` or
   `kit/program` can fill it, because the session token names no device. So no offer and no payment of the app starts
   over the network, neither directly nor through `transfers`, `payments` or `savings`.
2. **Shared interfaces** (`kit/contract/src/shared.rs`, [ready-core](../../wallet/notes/ready-core.md)): who still has something
   open (`Closing`), what a wallet is used by (`WalletUse`), the queue of staff.
3. **An adult who helps another adult** (`PTY-120` to `PTY-127`, parties.md §15.1).
4. **Two signatures of staff** that `identity` hands to the PIN service itself.

## Proposal

1. `identity` writes the device and its assurance into the session token (or answers it with the check of the session);
   W-CORE then sets it in `kit/request/src/passed.rs` for calls of persons and for passes that are handed on. Tell us
   which of the two you choose, before you build it.
2. The programs of `movement` and `identity` serve their own interface with `serve_sharing`, as `parts/service` does
   for its modules, with the participants of their own module; `Books` reads the addresses of the asked modules.
3. `Engine::with_helpers(Arc<dyn Helpers>)`: for one person and one owner the relation, its terms, and every party in
   which the acting person holds a role (all pages of `party.ListRelations`; an unfinished list is no answer).
   `party.CheckRight` answers the terms in `help` for `help.pay` and `help.pay_named`. And `identity`: `SwitchRole` of a
   customer asks `help.view` where `view` is refused.
4. `identity.ConfirmPerson` and `identity.DecideRecovery` name the digest of what both persons signed
   (operations.md §17, `kit/program/src/staffed`), so that the PIN service checks the same bytes.
5. New movement type for an adjustment by two of the staff; until then money adjustments stay refused.

## Not asked

No change in `movement` or `parties`. Nothing of CR-0014 to CR-0022 changes.

## Until then

Offers over the network are refused with the field `device`. The setting `party.helperMaxDays` is 0, so nobody begins a
relation of a helper.

## Acceptance

A test of the running engine: a person with a session of the app asks `transfer.Prepare` at `service`, gets the offer and
pays it. A helper pays for the owner; the movement names both.

## Decisions

| No. | Question to the maintainer | Recommendation | Answer | Date |
|---|---|---|---|---|

## Delivered
