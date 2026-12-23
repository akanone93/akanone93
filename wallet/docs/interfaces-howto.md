# How to build the interface of a module

For the next builder. Pattern: `ledger` and `wallets`. The generator of `backend/kit/contract` writes everything that can be written from the document of the module and its `.proto` files.

## By hand

| File | Content |
|---|---|
| `proto/wallet/v1/<module>.proto` | One service `<Package>Service`; one rpc for each row of "Operations", names as there; messages `<Package>Service<Rpc>Request` and `…Response`; other names start with the package |
| `proto/wallet/v1/<module>_events.proto` | One message `<Package><Event>` for each row of "Events"; only its `data` |
| `registers/samples/<module>/<event>.json` | One whole event with its envelope, for each event |
| `backend/modules/<module>/` | `Cargo.toml`, `src/lib.rs` with the errors, `cases.json`, `tests/samples.rs` |
| `backend/fakes/<module>-fake/` | `Cargo.toml`, `tests/suite.rs` |

Never by hand: `src/interface/`, `src/lib.rs` of the fake, `registers/{settings,rights,purposes}/`.

## Steps

1. Write both `.proto` files. `make -f mk/wallet-proto.mk wallet-proto-lint` passes.
2. Write the sample events. `make -f mk/wallet-interfaces.mk wallet-registers` names every difference to the document. If the document is wrong, report it; do not bend the interface.
3. Copy the two crates of `wallets`; rename them; write one variant for each error of the document.
4. Write `cases.json`: a good answer for each operation, a second request for each operation that changes something, a refusal for each error. An error that no operation gives stands in `ELSEWHERE` with the reason.
5. Test and lint both crates; run `wallet-registers-check`.

## Rules for fields

- The comment of a text ends in `Type: <word>.`: the prefix of an ID (`wal_`), or `entity`, `code`, `uuid`, `hash`, `token`, `decimal`, `duration`, `country`, `language`, `base64`, `web address`, `personal`, `currency`, `instant`, `business date`, `calendar date`, `movement reference`.
- `optional` means that a field can be absent. Without it a text, message or code is needed; an absent number is 0, an absent `bool` is false.
- Money is `Money`, a share `Ppm`, a rate `Rate`. A `oneof` stands alone in its message. No maps, bytes, floats or inner types.
- `steps` is filled exactly when the operation changes something; then it needs a key. What is approved always has steps.
- No text for customers in an answer, and no personal data in an event.

## Cases

`{name, operation, given?, caller?, request, answer | refusal {code, values?}, varies?}`. `given` names the situation that a real implementation sets up; `varies` lists paths that differ on each run (`account.id`, `lines.*.id`). Messages have the JSON form of Protocol Buffers: names in lowerCamelCase, 64-bit numbers as text, zero and empty left out.

The real module implements the trait and runs `suite::run` with a `Bench` that sets up each `given`.
