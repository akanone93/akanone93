# CR-0017 The engine uses the settings of wallets, and serves the receivers of events

| | |
|---|---|
| From | W-CORE, `feat/ready-wallet-core` |
| To | W-ENGINE |
| Date | 2027-01-01 |
| State | open |
| Needed before | the whole cell with one command (RUN-01) |

## Need

Three things that only the engine program can do (`CFG-113`, `MOV-091`, `VER-005`):

1. The engine builds `wallets` with `Settings::new`, so what the institution chose for wallets has no effect.
2. `risk` must learn up to which moment the events of `movement` are complete; without that it never says "no finding".
3. Four error codes are raised by nobody, and their places lie in the engine: `WLT-1120` (`movement`), `WLT-1262`
   (`STL-041`), `WLT-1703` and `WLT-1706` (`risk`, as its caller meets them).

## Proposal

1. `parts/books/src/pockets.rs` has `books::pockets(&Chosen, home, currencies) -> Result<wallets::Settings, ConfigFault>`.
   Use it in `parts/engine/src/compose.rs` in place of `wallets::Settings::new`, made anew with each release as `prices` is.
2. Hand on the time up to which every event was delivered, as `Observation::FedUpTo` of `risk` takes it.
3. Raise each code where its document says so, with one test each, or say in this letter why the code can go.

## Not asked

Nothing in `books` itself, and no change of an interface.

## Until then

The values that the documents deliver are in force, and `risk` treats its figures as incomplete.

## Acceptance

A release with `wallet.maxPerParty` of 2 refuses the third wallet over the network; `registers/readers/untested-errors`
gets shorter by the codes.

## Decisions

Written by the receiver. One line for each point that the maintainer has to decide, answered in the receiver's own conversation.

| No. | Question to the maintainer | Recommendation | Answer | Date |
|---|---|---|---|---|
| 2027-01-01 | W-CORE | Written |

## Delivered

Written by the receiver: branch, commit or pull request; what differs from the proposal and why; files of the contract; tests with their commands and results; what the sender has to change now.

## History

| Date | By | Entry |
|---|---|---|
| 2027-01-01 | W-CORE | Written |
