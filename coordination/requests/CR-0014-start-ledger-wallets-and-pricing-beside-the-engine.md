# CR-0014 Start ledger, wallets and pricing beside the engine

| | |
|---|---|
| From | W-CORE, `feat/ready-wallet-core` |
| To | W-ENGINE |
| Date | 2026-12-31 |
| State | open |
| Needed before | FWA-10, connection of the callers |

## Need

`wallet-engine` holds `ledger`, `wallets`, `pricing-limits` and `settlement`, but answers only for `movement` (`ARC-105`). Every call of another program to these four is refused. The other side is built and tested over TLS in the library `wallet/backend/parts/books` on `plux3_cld`; only the program of the engine can start it, and that program is yours.

## Proposal

In `wallet/backend/parts/engine`:

1. Settings: add `books::KEYS` (`ledger`, `wallets`, `pricing`, `settlement`, each `.listen` and `.health`) to the known keys and read `Books::read(settings, "engine")`. Add `books.ports()` to the ports on which the sandbox lets the program listen.
2. `compose` also gives out its `Wallets` (built with `with_levels`, as now) and `Ledger`, so that both sides work with the same modules.
3. `PricingModule::new(clock, Arc::new(Prices { reader, currency, home, levels }), Arc::new(pricing_limits::EventOutbox))`. `home` reads the place rules exactly as your movements do; `levels` is your knowledge of persons behind the trait `books::Levels`: `learn` asks before a transaction, `level` answers from what was learned, `None` when unknown.
4. After `reader.ready()`, run `books.serve(Made { ledger, wallets, pricing, settlement }, database, random)`, with `SettlementModule::new(clock, random, Arc::new(books::Clearing { reader, clock }))`, beside the engine in one `try_join!`: if one ends, the program ends.
5. The eight settings in the delivered file of the program, and `books` in `registers/parts/engine.crates`.
6. Tests of the program: a permitted module gets an answer at each address, another one is refused; before the first snapshot nothing about prices is answered.

Also yours, found on the way: `cargo test -p engine-part --test e2e` fails on `plux3_cld` in `a_movement_from_quote_to_completed` ("the setting institution is missing"); the release of the test holds no document `institution`.

## Not asked

No change of `movement`, of the frame `kit/program` or of `books`. `settlement` came with commit `71237123d`; its jobs stay off until its surroundings answer (`parts/books/src/clearing.rs`).

## Until then

W-CORE builds the callers in `parts/service`; they stay refused until the engine answers.

## Acceptance

The tests of point 6 pass, and a call from `wallet-service` to `ledger` reaches the running engine.

## Decisions

Written by the receiver. One line for each point that the maintainer has to decide, answered in the receiver's own conversation.

| No. | Question to the maintainer | Recommendation | Answer | Date |
|---|---|---|---|---|

## Delivered

Written by the receiver: branch, commit or pull request; what differs from the proposal and why; files of the contract; tests with their commands and results; what the sender has to change now.
