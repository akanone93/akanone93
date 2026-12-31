<!-- SPDX-FileCopyrightText: 2026 Plux contributors -->
<!-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary -->

# Readiness, role W-CORE: how it is built and what is open

The questions for the maintainer stand in [questions-1.md](questions-1.md).

## FWA-10: calls between programs

A program that holds several modules runs one server for each: its own address, its own checks, its own records. The
frame needs no change; `people` does the same for `consent`.

| Called module | Other side | Callers connected | State |
|---|---|---|---|
| `ledger` | `parts/books` | none | Built and tested over TLS; the engine must start it |
| `wallets` | `parts/books` | `parts/service` calls it already | The same |
| `pricing-limits` | `parts/books` | none | The same |
| `settlement` | — | none | Next: needs the schema for the sign-in `engine` and its real surroundings |

What the engine has to do (`W-ENGINE`): read `Books` from its settings, hand over the modules it has composed, and
serve them beside its own interface. The request is in the letter box.

### Found while building

- `wallet.Open` believes only an approval that the call itself carries. The programs that open wallets for a person
  bring none, so every such opening is refused over the network (`WLT-1055`). What they have to bring is question A-01.
- `pricing.GrantTemporaryLimit` runs in a transaction and asks nobody there (`ARC-024`): it is refused for a customer
  whose level is not known yet.
- `cargo test -p engine-part --test e2e` has one failing test on `plux3_cld`, `a_movement_from_quote_to_completed`: its
  release has no document `institution`. It fails without the changes of this role; it belongs to `W-ENGINE`.
