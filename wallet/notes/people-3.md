# Note: identity (orders people-8 to people-10)

## State (order people-10)
Committed: first PIN (`SetPin`, IDN-130 for a child), bank sign-in (IDN-035, 036), PIN of an
approval on USSD (IDN-113), stop tests (`tests/flows/kill.rs`). Rows `WIP`.
The risk spread threshold stays the constant `SPREAD` in `limits.rs`; §9 has no place for it.

## Open findings of the stop tests (review first)
- `KNOWN` in `kill.rs`: 10 stops after which the same request leaves other rows than a clean run,
  not yet analysed. Check first `SwitchRole` steps 3, 4, `StartUssdSession` step 3, `ChangePin`
  step 3 (a second event), `PrepareApproval` step 3 (a second open approval).
- `UNRUN` in `kill.rs`: 10 samples that the harness cannot answer without a stop; not tried.
- No stop test of the flows without a sample: bank sign-in, USSD approval, recovery jobs.

## Next (not built)
- PIN service (guard/pin): refuses agent proofs, so a first PIN that needs an in-person
  confirmation is refused; no first PIN at a registration or on USSD; no birth date is passed.
- No operation links a person to the bank's subject: every external sign-in ends `WLT-1387`.
- App parts: first PIN, bank sign-in on a phone, IDN-079, 093, 094, screens of IDN-043.

## Left out (programs)
- No edge program sends the header `wallet-network` yet. It must set it from the connection and
  remove what a caller sent. Without it all unknown addresses share one bucket of attempts.
- The program gives no bank keys (`Trust.bank`), so `identity.mode` `external` is not wired.

## Proven
`t.sh -f identity`, `cargo test -p crash --test register`.

## Traps
- A level below `identity.minAssurance` (default AL2) limits the phone; only that sets `limited`,
  so a later level may restore `trusted`. A new setter of `limited` must change this.
- `configuration` test `samples` was red before and is not changed.
- A token needs the listed key in `identity.token_key`; the program supplies `related_to`,
  `masked_name` (identity) and `led_by` (risk).
- `identity.guard_child` guards passkeys too; phones have `guard_child_phone`.
- Over 500 lines: approval.rs, complete.rs, newphone.rs, verify.rs, web_session.rs.
