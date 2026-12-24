# W0-13 Interfaces of movement, connectors, identity, pin, guard in the new form

State: open (identity and guard; movement.Replay).

Done: declarations of the five `.proto` files; registers of all five; interface, errors, fake and
samples of movement, connectors and pin. The generator reads the calls of the PIN service from
modules/identity.md §4.3 (`contract-gen/homes.rs`).

Proven: `cargo test -p connectors -p connectors-fake -p pin -p pin-fake -p identity -p kit-contract`
passes; clippy with `-D warnings` on the changed crates passes; `make wallet-registers` runs through
all seven `.proto` files.

Red: `cargo test -p movement-fake`, only `movement.Replay`. It asks a `system` caller for
`four-eyes+reason`; `Principal::module` can carry only a handed-on approval, so the door refuses
every call with `WLT-0012`. No sample can change that.

Next:
- kit-contract: let a call of a module hand on the signatures and reason of staff (call.rs,
  evidence.rs, admitted.rs, testing.rs); then the Replay samples pass.
- identity, guard: errors with class and advice, `mod interface`, fake crates, suites. `make
  wallet-registers` writes their `src/interface` and fakes; those were not committed, so
  `make wallet-registers-check` stays red until then.
- generator: parts without a module (`callback`, `api`, release line) can still not be named as
  callers; no document names one. They need an identity in the request layer first.
