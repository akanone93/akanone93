# How to build the interface of a module

For somebody who does this for the first time. Pattern: `ledger` and `wallets`. The generator in `backend/kit/contract` compares the document of the module with its `.proto` files and writes everything that follows from them. It stops at every difference. If the document is wrong, report it; do not bend the interface.

## By hand

| File | Content |
|---|---|
| `proto/wallet/v1/<module>.proto` | One service `<Package>Service`; one rpc for each operation of the document, with its declaration; messages `<Package>Service<Rpc>Request` and `…Response`; other names start with the package |
| `proto/wallet/v1/<module>_events.proto` | One message `<Package><Event>` for each event; only its `data`, with every value of the column "Content" |
| `registers/samples/<module>/<event>.json` | One whole event with its envelope, for each event |
| `backend/modules/<module>/` | `Cargo.toml`, `src/lib.rs` with the errors, `cases.json`, `tests/samples.rs` |
| `backend/fakes/<module>-fake/` | `Cargo.toml`, `tests/suite.rs` |

Never by hand: `src/interface/`, `src/lib.rs` of the fake, `kit/contract/src/{modules,acts}.rs`, `registers/{settings,rights,purposes}/`, `registers/acts.json`.

## Steps

1. Write both `.proto` files and the sample events. Run `make wallet-registers`; it names what differs from the document.
2. Copy the two crates of `wallets`, rename them, and write one variant for each error of the document, with the errors of the modules below behind `passes`.
3. Write `cases.json`. Run the tests of both crates; the suite names every sample that is missing.
4. Run `make wallet-check`. It includes the checks of registers and fakes.

## The declaration

| Field | Rule |
|---|---|
| `effect` | `READS` changes nothing. `WRITES` changes only the own database, inside the transaction of the caller. `ACTS` has steps outside or several transactions; only its result can be unknown (rust-standards §5.1) |
| `steps` | Filled exactly for `WRITES` and `ACTS`; both need a key |
| `permission` | Every permission and right of the document that opens the operation. The caller holds at least one; `admitted.holds(name)` tells which. Left out if none is needed |
| `approval` | `NONE`, `REQUIRED`, or `BY_CONTENT` if one kind of person has a lighter and a heavier approval |
| `act` | What a person confirms; exactly where a person approves. No subject is used twice |
| `confirmation` | Only for `system`: the field of the type `Confirmation` that a module hands on |
| `assurance`, `feature` | Lowest level of the device, for persons only; the feature that must be on |

The document says who calls and with which approval. Two approvals for one caller need words: `session`, `approve` for a payment above the limit. The first is checked before the module sees the call; for the other the function calls `admitted.demand(…)`, which refuses with `WLT-0012`. `system` alone means every module that may call this one (module-map.md); brackets name fewer.

## What a function gets

`fn(&self, ctx or tx, admitted, request)`. `ctx` and `tx` are those of the caller's database, a real one or none for a fake. `Admitted<Op>` exists only after the check of the declaration; it holds the principal, deadline, key and evidence. The function still checks whose object it is: an object of somebody else is refused as if it did not exist.

- `reads` and `writes` refuse with `Refusal<E>`. `acts` ends with `Halt<E>`: refused, or unknown. `?` keeps unknown as unknown.
- An error of a module below is passed on with its values: `below.await.map_err(Refusal::pass)?`, or `Halt::pass`.
- `Session`, `Approved`, `Signed` and `ActingFor` are built only by the request layer. Tests use `kit_contract::testing`.
- A function that `commits` also takes `with: &impl CommitWith`, the changes of the caller that become final with its answer (`WalletProvider`).

## Fields

- The comment of a text ends in `Type: <word>.`: the prefix of an ID (`wal_`), or `entity`, `code`, `uuid`, `hash`, `token`, `decimal`, `duration`, `country`, `language`, `base64`, `web address`, `currency`, `instant`, `business date`, `calendar date`, `movement reference`, `personal` (one line), `personal text` (with line breaks), `masked`.
- A `code` takes no plus sign and no more than six digits in a row. A number that a person knows is a `token` or `personal`; neither is ever shown in a log.
- `optional` means that a field can be absent. Without it a text, message or code is needed; an absent number is 0, an absent `bool` is false.
- A list has at most 1,000 entries, or the number in its comment: `At most 2000.`
- Money is `Money`, a share `Ppm`, a rate `Rate`, a part of a file `FilePart`. A `oneof` stands alone in its message. No maps, bytes, floats or inner types.
- Requests refuse a field that they do not know; answers and events ignore it.
- No text for customers in an answer, and no personal data in an event.

## Cases

`{name, operation, given?, caller?, approval?, foreign?, request, answer | refusal {code, values?} | unknown {code, movementId}, varies?}`. The file is a list, or `{"objects": {…}, "cases": […]}`; then `{"$": "main wallet", "state": …}` stands for an object with one change. `given` names the situation that a real implementation sets up; `varies` lists paths that differ on each run (`account.id`, `lines.*.id`).

Needed are: an answer for each operation; a second request for each change; a refusal for each error; for each heavier approval the same request refused with the lighter one; and, where a person names an object by its ID, one of somebody else (`foreign`). A code that no operation gives stands in `ELSEWHERE` with the reason.

The real module implements the trait and runs `suite::run` with a `Bench`. Its `effects` counts what was really changed, for example journals, so that a second effect of a repeat is seen.

## Interfaces outside the table "Operations"

- `ClosureParticipant`, `StaffQueue` and `WalletUse` stand in `kit_contract::shared`, each with types, fake and suite. A row whose purpose is only such a name gets no rpc; the module implements the trait and brings its own samples (`closure.json`). Its program serves them beside its own operations (`Beside`, `Common::serve_sharing`), and a caller asks them with `kit_program::shared`; who may ask whom stands in module-map.md §3.1.
- `WalletProvider`, the only way to balances, is `wallets::provider`; its fake is `wallet-provider-fake`.
- A new one is written like `modules/wallets/src/provider.rs`, with `interface!`, a suite and a fake.

## Releases

Each program of a release is built alone (`cargo build -p <program>`), because a build of the whole workspace switches the features of the fakes on for every program.
