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
| BAS-02 | Save the unfinished work of the USSD session | P-USSD | — | S | open | — |
| BAS-03 | Bring the wallet's last branch to `plux3_cld` | LEAD | D-01 | S | open | — |
| BAS-04 | Close the known weaknesses of libraries | P-OPS | BAS-03 | M | open | — |
| BAS-05 | Make every check green on one commit | P-OPS | BAS-01 BAS-02 BAS-03 BAS-04 | L | open | QA-072 |
| BAS-06 | CI for the common branch and for the wallet | P-OPS | BAS-05 D-03 | L | open | CI-001 |
| BAS-07 | Merge into `main` and protect it | MAINTAINER | BAS-05 D-04 | S | open | CI-009 |
| BAS-08 | Make the plan check itself | LEAD | BAS-03 | S | open | — |
| BAS-09 | Tidy branches and old pull requests | MAINTAINER | BAS-07 | S | open | — |

## Details

### BAS-01 — Save the unfinished work of the AI session

**Now:** the session stopped on 2026-12-24 at a usage limit in the middle of A6.3 (app skeleton). Its server part
and the first Studio files are not on `plux3_cld`; the last AI commit there is `86ed3d16a`.
**Do:** commit and push what exists before anything else, also if it is unfinished, on a branch of its own.
**Done when:** `git log origin/…` shows it, and the session has merged the newest `plux3_cld` into it.

### BAS-02 — Save the unfinished work of the USSD session

**Now:** its branch was joined into `plux3_cld` on 2026-12-24. Whether the session holds more is not known here.
**Do:** push what is left; merge `plux3_cld`; run the checks of `mk/ussd.mk`.
**Done when:** nothing of P17 exists in one container only.

### BAS-03 — Bring the wallet's last branch to `plux3_cld`

**Now:** `feat/m5-finish` is ahead of `plux3_cld` and nothing is missing from it.
**Do:** merge, run the wallet's gates (`make wallet-check wallet-portal-check wallet-registers-check`), `make
spec-lint`, `make reuse-lint`; push without force; tell all areas in the letter box.
**Done when:** the plan and the wallet's last state are on `plux3_cld`.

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
