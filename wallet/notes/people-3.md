# Note: identity (orders people-8 and people-9)

## State (order people-9)
Built and committed: parts 1 (IDN-120), 2 (IDN-079, 093, 094), 3 (IDN-020, 028, 043, 050, 059).
All rows are `WIP`. Stopped at the call limit of the order.

## Next (not built)
- IDN-035, 036: bank sign-in port and stand-in (code flow with PKCE; state, issuer, audience,
  nonce, signature under pinned algorithms, times, code used once). `sign_in.rs` answers
  `ExternalSignInFailed` for every external start. Migrations 0404 and 0405 are free.
- IDN-113: the module computes the content of an approval on USSD itself.
- Stop tests of flows of identity with several steps: all of them, the guardian's too, and the new
  ones (held items, PrepareApproval, RegisterDevice with the pair note, token signing).
- First PIN (`SetPin`), so also that of a child.

## Left out (app, programs)
- No edge program sends the header `wallet-network` yet. It must set it from the connection and
  remove what a caller sent. Without it all unknown addresses share one bucket of attempts.
- App parts of IDN-079, 093, 094 and the screens with the reason and ways out of IDN-043.

## Outside the owned folders (to review)
- `kit/contract`: `Call.network` (the field lives there, not in `kit/request`).
- `kit/request`: `peer::network` and tests in `tests/table.rs`, `tests/pass.rs`.
- `kit/program`: header `wallet-network`.
- `docs/modules/identity.md` §7: row `identity.attemptsSpread` (the generator needs it).

## Proven
`t.sh -f` identity, identity-part, kit-contract, kit-request, kit-program: clean. After part 1
also identity-fake. `cargo test -p crash --test register`: 3 passed, 1 ignored.

## Traps
- A level below `identity.minAssurance` (default AL2) limits the phone; only that sets `limited`,
  so a later level may restore `trusted`. A new setter of `limited` must change this.
- `configuration` test `samples` was red before and is not changed.
- A token needs the listed key in `identity.token_key`; the program supplies `related_to`,
  `masked_name` (identity) and `led_by` (risk).
- `identity.guard_child` guards passkeys too; phones have `guard_child_phone`.
- Over 500 lines: approval.rs, complete.rs, newphone.rs, verify.rs, web_session.rs.
