<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: Apache-2.0
-->

# Stage 0: one common, green base

All sessions build on `plux3_cld`. Today it lacks finished work, nobody has run all checks on it, and CI has not
seen it. This stage is short and ends with gate **G0**. Other sessions may begin as soon as BAS-03 is done, but stage 1
cannot end before G0.

| ID | Task | Owner | After | Size | State | Rows |
|---|---|---|---|---|---|---|
| BAS-01 | Save the unfinished work of the AI session | P-AI | — | S | open | — |
| BAS-02 | Save the unfinished work of the USSD session | P-USSD | — | S | done | — |
| BAS-03 | Bring the wallet's last branch to `plux3_cld` | LEAD | D-01 | S | done | — |
| BAS-04 | Close the known weaknesses of libraries | P-OPS | BAS-03 | M | open | — |
| BAS-05 | Make every check green on one commit | P-OPS | BAS-01 BAS-02 BAS-03 BAS-04 | L | open | QA-072 |
| BAS-06 | CI for the common branch and for the wallet | P-OPS | BAS-05 D-03 | L | open | CI-001 |
| BAS-07 | Merge into `main` and protect it | MAINTAINER | BAS-05 D-04 | S | open | CI-009 |
| BAS-08 | Make the plan check itself | P-OPS | BAS-03 | S | open | — |
| BAS-09 | Tidy branches and old pull requests | MAINTAINER | BAS-07 | S | open | — |

## Details

### BAS-01 — Save the unfinished work of the AI session

**Now:** the session stopped on 2026-12-24 at a usage limit in the middle of A6.3 (app skeleton). Its server part
and the first Studio files are not on `plux3_cld`; the last AI commit there is `86ed3d16a`.
**Do:** commit and push what exists before anything else, also if it is unfinished, on a branch of its own.
**Done when:** `git log origin/…` shows it, and the session has merged the newest `plux3_cld` into it.

### BAS-02 — Save the unfinished work of the USSD session

**Done on 2026-12-30:** P17 is on `plux3_cld` (`97398927f`); the approval in the app waits on `claude/magical-goldberg-isfxbm` for D-24.

### BAS-03 — Bring the wallet's last branch to `plux3_cld`

**Done on 2026-12-30** without a merge, because `plux3_cld` had nothing new. Run before: the Go suite, registers and `reqcheck` of
the wallet, `make spec-lint`, `make trace`, `make reuse-lint`. The whole test run of the wallet on the joined state is left to BAS-05.

### BAS-04 — Close the known weaknesses of libraries

**Now:** the scheduled check on `main` reports a weakness of Go 1.27.3 that 1.27.4 corrects. GitHub shows alerts that
only the maintainer can read, and two update requests wait
([46](https://github.com/akanone93/akanone93/pull/46), [47](https://github.com/akanone93/akanone93/pull/47)).
**Do:** raise Go in all places together (`docs/engineering/ci.md` §5); take over the updates that are patches; list
the rest with a recommendation; go through each alert. The secret scan reports four fixtures of an old commit again:
enter their fingerprints, after looking at each one.
**Done when:** `make go-vuln`, `bun audit` and `make wallet-supply` show nothing open without a written reason.

### BAS-05 — Make every check green on one commit

**Now:** `make check` never ran on the joined tree. `studio-e2e` runs in no CI job. The scheduled runs on `main` fail.
Known to be red on 2026-12-31: `make go-cover` for `internal/builder` (77.8 % of 85: its sandbox code runs in a child process that is not
counted); `make dart-analyze` for `wallet/backend/kit/errors` (`W-CORE` repairs it); 13 pictures of `plux_components`, which differ by one row of
pixels on every machine but CI's.
**Do:** run `make check`, `make studio-e2e`, `make gen-check`, `make trace`, `make go-cover`, the wallet's gates and
its whole workspace once; repair the cause of each failure. No check is weakened and no floor is lowered.
**Done when:** the list of commands with their results stands in `docs/WORKLOG.md` for one commit.

### BAS-06 — CI for the common branch and for the wallet

**Now:** CI runs for `main` and pull requests only. The wallet has no CI, by order of the maintainer.
**Do, after D-03:** run the platform's jobs for `plux3_cld`; give the wallet a workflow with its gates (merge gate of
`wallet/docs/testing.md` §14.1), so that `VER-150`, `SCR-104` and the rules of the build plan can be proven in
HRD-21; add `make readiness` to the job `spec`; put `studio-e2e` into a job.
**Done when:** a push to `plux3_cld` shows one result for each product.

### BAS-07 — Merge into `main` and protect it

**Now:** `main` is at the end of P11. **Do:** one pull request from `plux3_cld`; protect `main` (required checks,
linear history, reviews for security paths); repeat at each gate. **Done when:** the nightly runs on `main` are green.

### BAS-08 — Make the plan check itself

**Now:** `make readiness` checks the register by hand. **Do:** run it whenever a specification or a file of this folder
changes: a hook before the commit, and CI with BAS-06. **Done when:** a new requirement without a task is refused.

### BAS-09 — Tidy branches and old pull requests

About 40 old branches are merged. Four hold something of their own and are read first: `work/frame-22` (sign-in by
SMS, for FWA-03), `work/model-1` (money model, for HRD-10), and small rests in `feat/phase-12` and `p11/s46c-rest`.
Only the maintainer can delete branches. **Done when:** every branch that is left belongs to open work.
