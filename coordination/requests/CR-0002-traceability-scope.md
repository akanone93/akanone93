# CR-0002 Leave `wallet/` out of the platform's checks

| | |
|---|---|
| From | wallet, `claude/cool-cerf-suik3f` |
| To | platform |
| Date | 2026-12-22 |
| State | delivered |
| Needed before | First test in `wallet/` (package W0-02) |

## Need

`tools/cmd/reqtrace` walks the whole repository for lines with `Verifies:` and knows only the IDs of `docs/requirements.md`. Tests in `wallet/` name IDs such as `LED-012`, which it would report as unknown. The selection of CI jobs treats a file without a rule as "everything is affected", so that each change in `wallet/` would start all jobs of the platform.

## Proposal

1. `reqtrace trace`: skip the folder `wallet/`, in the same way as `node_modules`. One test for it.
2. `ci/affected.json`: a rule for `wallet/**` and `coordination/**` that starts no job of the platform, except when a file named in `wallet/platform.lock` changes. The wallet jobs live in their own workflow file `.github/workflows/wallet.yml`, selected by the same mechanism.
3. A job of the platform builds and tests it with the folder `wallet/` removed (requirement `ARC-006`: the platform does not depend on it). A weekly run is enough.
4. The always-running jobs (licences, links, hygiene) cover the new folders.

## Not asked

`reqtrace` does not need to understand the wallet format. The wallet system has its own tool, `reqcheck`.

## Until then

Only documents are merged. They start no job except the always-running ones.

## Acceptance

A pull request that changes only `wallet/backend/kit/money/src/lib.rs` starts the wallet workflow and the always-running jobs, and nothing else. `make trace` passes with a test file that names `LED-012`.

## Decisions

| No. | Question to the maintainer | Recommendation | Answer | Date |
|---|---|---|---|---|
| D1 | May the wallet session make the entry in `reqtrace` itself? Asked in the conversation of the wallet session | Yes | Yes | 2026-12-23 |
| D2 | Rules for the CI jobs (`ci/affected.json`, workflow of the wallet system, weekly job without `wallet/`) | With the entry | Not now. No CI for the wallet system until the maintainer says so | 2026-12-23 |

## Delivered

Made by the wallet session on `plux3_cld`: `tools/internal/trace/scan.go` skips the top-level folder `wallet/`, with a test. Points 2 to 4 of the proposal wait for the word of the maintainer about CI.

## History

| Date | By | Entry |
|---|---|---|
| 2026-12-22 | wallet | Written |
| 2026-12-22 | wallet | The backend of the wallet system is written in Rust ([ADR W-0014](../../wallet/docs/adr/w-0014-backend-in-rust.md)). Only the example under "Acceptance" changed; the request is the same |
| 2026-12-23 | wallet | Point 1 made on the word of the maintainer; the rest postponed |
