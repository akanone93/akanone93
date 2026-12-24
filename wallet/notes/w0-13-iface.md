# W0-13 Interfaces of movement, connectors, identity, pin, guard in the new form

State: open.

Done: declarations of the five `.proto` files (permission list, act, effect, confirmation); registers
of movement, connectors, identity and guard; movement interface, errors and fake generated and compiling.

Red: `cargo test -p movement-fake` (cases of movement: `foreign` samples, the pairs refused with
`WLT-0012`, the field `confirmation` of PutMandate and ApproveOnlineCard, the cases of Replay).

Next:
- cases.json of movement until the suite passes.
- connectors: wire `interface`, errors with class and advice, fake crate, cases.
- identity, guard: errors with `kit_contract::module_errors!` (values of type `Duration` and
  `&'static str` have no wire form; identity tests change with them), then fake crates and cases.
- generator: `docs/modules/pin.md` is asked for because `pin.proto` has a service, so
  `make wallet-registers` stops there. It was run on an image without `pin.proto`.
- generator: callers that run no module (`callback`, `api`, release line) cannot be named.
