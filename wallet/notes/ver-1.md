# ver-1 Generator of test data and the rules that hold the tests

| Field | Value |
|---|---|
| State | `open` |
| Side | A |
| Branch | `work/ver-1` |
| Author sessions | session_0127FTLvHUizeGWA4u6BHKUW, 2026-12-26 |
| Reviewer session | not yet named |
| Reviewed with another model | no, no review yet |

## Built

Crate `tools/testdata` (library and command). `reqcheck::rules`, run over the repository by the test `rules` (samples in `rules_samples`). Lists, limits and `run.sh` in `wallet/test/suites`. `WALLET_PICTURE=add` stores new interface lines and digests, and only shortens lists.

## Proven

| Command | Result | Commit |
|---|---|---|
| `t.sh -f testdata`, `-f reqcheck`, `-f movement` | pass | this branch |

Not verified: `make wallet-check`; `reqcheck check` (it has findings from before).

## Rows that stay `WIP`

`VER-004`, `VER-020`: review only. Rows that stay `SPEC`, with what is missing:
`VER-005`: a mention counts, not a caused refusal; no C; 165 codes without a test. `VER-021`: names and addresses not judged, 137 values listed, SQL and local number forms not read.
`VER-022`: documents, faces, accounts, cards, free text, movements, history of RD-0, end-to-end runs. `VER-032`: tests do not yet hold a `Run`.
`VER-124`: import only; origin of expected values needs R. `VER-131`/`VER-132`: finding and repair of a flaky test and the merge gate. `VER-133`: `make` does not call `run.sh`.
`DLV-005`: meanings, and removal when no caller is left. `BRC-005`: the new worst case needs R.

## Rows of other steps that were touched

none

## Breach analysis

Unchanged.

## Choices made while building

Stricter readings: every registered code counts as returnable; only prefixes `INS` and `UIX` may be quarantined; tests ignored by design (13) have their own list that only shrinks; a suite may not name `testdata`. RD-1 has persons only (the documents state no number of agents); pack `XT` states no legal forms, three are invented.

## For the next session

A new field in `wallet/proto` or a changed register of a part fails `rules` until stored. `WLT-1106` has no test: a restricted receiver of `p2p_transfer` is refused with `WLT-1051`. Several movement codes are declared but raised nowhere.

## Questions and requests

none
