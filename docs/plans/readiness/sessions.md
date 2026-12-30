<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: Apache-2.0
-->

# The sessions: order of work, borders, start text

Each session finds here its tasks in the order in which it takes them. A task that cannot start yet is skipped and taken
later. What each task means stands in the stage files. In the letter box the sessions `P-…` are
`platform` and the sessions `W-…` are `wallet`; name your role in the text.

## 1. Start text for a new session

Paste this and replace `ROLE` by the name of the role, for example `P-RUNTIME`:

```text
You work on this repository in the role ROLE. The lead has written one plan for everything that is left.

1. Read AGENTS.md, then docs/plans/readiness/README.md (§3 to §5) and your section in
   docs/plans/readiness/sessions.md. Fetch the branch plux3_cld first; only the copy there counts.
2. Look into the letter box between the sessions; its rules are in coordination/README.md on the branch "coordination".
3. Run: make readiness OWNER=ROLE. Take the first task it names, set it to "doing", finish it, then take the next.
4. Work on the branch your section names. Commit and push after every slice, so that nothing lives only with you.
   Bring finished slices to plux3_cld: fetch, merge, run the checks of the changed areas, push. Never use force,
   never use --no-verify, never push to main, open no pull request.
5. A task is done when its "Done when" is proven by something you ran. Set it to "done" in the same commit.
6. Search the documents first. Ask me only what they leave open: one short question with your recommendation.
   Access rights, signing, PIN, sessions, approvals, security defaults and new libraries are always my decision.
7. Save tokens: read only what the task names, test only what you changed, report in at most eight lines.
```

## 2. The two sessions that are already running

Both continue where they stopped. They keep their branch and their own plan; this plan only fixes the order, the end, and what others wait for.

### `P-AI`

**Order:** BAS-01 FPL-31 FPL-32 FPL-33 FPL-34 FPL-35 FPL-36

- **Branch:** as before; finished slices go to `plux3_cld`.
- **First:** the app skeleton (A6.3) exists only in the session. Save it before anything else.
- **Waits:** FPL-34 for the key of the evaluation (D-08); go on with FPL-32 and FPL-33 meanwhile. FPL-35 for the end of USSD.
- **Others wait for you:** the test cases of the platform (CAS-07) for FPL-36.
- **Not yours:** the outside penetration test (HRD-24), MCP, everything of USSD.

```text
Continue where you stopped. From now on your role is P-AI in the lead's plan for the whole project.

1. First save your work: commit everything you have of the app skeleton (A6.3), also what is unfinished, and push it to
   a branch of your own. Then merge the newest plux3_cld into it (task BAS-01).
2. Read docs/plans/readiness/README.md (§3 to §5) and the section P-AI in docs/plans/readiness/sessions.md on plux3_cld.
   Fetch that branch first.
3. Then finish P12 in this order: FPL-31, FPL-32, FPL-33, FPL-34, FPL-35, FPL-36. Your own plan docs/plans/p12.md stays the
   source of the details. Set the state of each task in features-platform.md in the commit that finishes it.
4. Start FPL-35 (USSD) only when FPL-24 is done. Put the questions that only I can answer on one list with your recommendation.
```

### `P-USSD`

**Order:** BAS-02 FPL-22 FPL-23 FPL-21 FPL-24 PRE-11

- **Branch:** as before; finished slices go to `plux3_cld`.
- **First:** push what is not pushed. Then the contract of the small PIN gateway (first part of FPL-21) as soon as D-06 is
  answered, because the wallet builds against it; its program follows after FPL-23. Line 4 of the text is your answer to
  D-06: delete it if you do not agree.
- **Others wait for you:** the AI session with FPL-35, the wallet over USSD with FWA-25, the test cases with CAS-07.
- **Not yours:** menus of the wallet, AI.

```text
Continue where you stopped. From now on your role is P-USSD in the lead's plan for the whole project.

1. First save your work: commit everything you have, also what is unfinished, and push it to your own branch. Then merge
   the newest plux3_cld into it (task BAS-02).
2. Read docs/plans/readiness/README.md (§3 to §5) and the section P-USSD in docs/plans/readiness/sessions.md on plux3_cld.
   Fetch that branch first.
3. Then finish P17 in this order: FPL-22 (Studio), FPL-23 (evidence and status of every row), FPL-21 (small PIN gateway,
   request CR-0007), FPL-24 (deployment, chaos test, runbooks, reference app, close). Your own plan
   docs/plans/pre-12-full-ussd.md stays the source of the details. Set the state of each task in features-platform.md in the
   commit that finishes it.
4. My answer to the three questions of CR-0007 (D1 to D3): as recommended there.
5. All rows of P17 still say SPEC although most of the code is merged: set a row to WIP or DONE only when a test that you ran
   proves it. Put the questions that only I can answer on one list with your recommendation.
```

## 3. The lead

### `LEAD`

**Order:** BAS-03 CAS-01 ONE-03 HRD-28 TST-05

- **Coordination only** (maintainer, 2026-12-30): keeps this plan, looks where each session stands, finds what blocks whom, collects the
  questions for the maintainer, says when a gate is open, reports.
- **Never:** builds, tests or reviews the products. It changes this folder and the work logs, nothing else.

## 4. Wallet

### `W-ENGINE`

**Order:** FWA-01 FWA-06 FWA-03 FWA-05 FWA-20 FWA-08 RUN-01 RUN-06

- **Branch:** `feat/ready-wallet-engine`. **Read:** `wallet/AGENTS.md`, `wallet/notes/m5-handoff.md`, [findings.md](findings.md).
- **First** the sheet of questions (FWA-01): eight tasks of other sessions wait for its answers. Then money that leaves, which waits for nobody.
- **With `W-GUARD`:** the forms both sides share (`wallet/proofs`) are agreed first, in one small change that both read.
- **Never:** guard, PIN service, gates, watch.

### `W-CORE`

**Order:** FWA-10 FWA-11 FWA-13 FWA-14 FWA-12 FWA-16 FWA-15 FWA-17 FWA-18 FWA-19 FWA-21 FWA-02 RUN-02 HRD-14 HRD-17 PRE-10

- **Branch:** `feat/ready-wallet-core`. **Read:** `wallet/AGENTS.md`, `wallet/notes/m5-handoff.md`.
- **Others wait for you:** nearly everybody with FWA-10. One slice for each called module: `settlement`, `ledger` and `pricing-limits` first.
- **Two sessions** may share this role, the one with the most work in stage 1. They divide FWA-10 by called module, and each
  takes its half of the numbers in §5 of the overview.
- **Never:** `wallet/guard`, `wallet/watch`, `wallet/proofs`; the engine program and sign-in belong to `W-ENGINE`.

### `W-GUARD`

**Order:** FWA-04 FWA-07 FWA-09 HRD-13 HRD-26 PRE-08

- **Branch:** `feat/ready-wallet-guard`. **Read:** `wallet/AGENTS.md` §4 and §9, `guard.md`, `watch.md`, `contracts/proofs.md`, `breach-analysis.md`.
- **Condition:** this session has never written code of the engine, the modules or the connectors, and never will.
- **With `W-ENGINE`:** the forms both sides share (`wallet/proofs`) are agreed first, in one small change that both read.

### `W-APP`

**Order:** FWA-22 FWA-23 FWA-24 FWA-26 FWA-25 RUN-05 PRE-13

- **Branch:** `feat/ready-wallet-app`. **Read:** `wallet/docs/platform-integration.md`, `wallet/docs/ui`, `packages/AGENTS.md`.
- **Before FPL-01 is delivered:** the shell of the app, navigation, stored data, and FWA-24 against the programs that already answer.

### `W-REVIEW`

**Order:** HRD-01 HRD-02 HRD-03 HRD-04 HRD-05 HRD-06 HRD-11 HRD-12

- **Branch:** `feat/ready-wallet-review`, records and attack suites only. **Read:** `wallet/docs/testing.md` §10 and §13.
- **Condition:** has written nothing in the wallet.
- **Several sessions** may share this role under the same condition: each takes the next free review, money first. They are the
  best use of more accounts in stage 2.

### `W-REVIEW-B`

**Order:** HRD-07 HRD-10 HRD-08

- **Branch:** `feat/ready-wallet-review-b`. **Condition:** has written nothing in the wallet and does not read the reviews of `W-REVIEW` before its own are finished.

## 5. Platform

### `P-RUNTIME`

**Order:** FPL-01 FPL-02 FPL-03 FPL-04 FPL-05 FPL-06 FPL-09 FPL-07 FPL-08 FPL-10 FPL-12 PRE-06

- **Branch:** `feat/ready-runtime`. **Read:** the requests CR-0009 to CR-0013 in the letter box, `packages/AGENTS.md`, `docs/engineering/security-practices.md`.
- **Others wait for you:** the whole wallet app. After each function, tell the letter box and set the file in `wallet/plugins/platform` through a request.
- **Add to the start text**, if you agree: `My answers to CR-0009, CR-0010, CR-0012 and CR-0013: as recommended there. I also agree to CR-0008 and CR-0011.`

### `P-STUDIO`

**Order:** FPL-41 FPL-43 FPL-42 FPL-47 FPL-44 FPL-11

- **Branch:** `feat/ready-studio`. **Read:** `studio/AGENTS.md`, the end-to-end audit, the build log.
- **Add to the start text**, if you agree: `I agree to the link and the sign-in of CR-0005; the look of Studio stays.`

### `P-OPS`

**Order:** BAS-04 BAS-05 BAS-06 BAS-08 FPL-46 FPL-45 RUN-04 PRE-02 HRD-25 PRE-04 PRE-03 PRE-09 PRE-05 PRE-07 PRE-14 PRE-15

- **Branch:** `feat/ready-ops`. **Read:** `docs/engineering/ci.md`, `deploy/README.md`, `wallet/docs/architecture.md`.
- **CI files** only after D-03.

### `P-SEC`

**Order:** HRD-22 HRD-23 HRD-16 HRD-15 HRD-20 HRD-21 HRD-27 DOC-12

- **Branch:** `feat/ready-security`. **Condition:** did not write the parts it judges. Findings go to the maintainer in its conversation, not into files.

## 6. Tests and documents

### `TEST-AI`

**Order:** CAS-08 CAS-02 CAS-03 CAS-04 CAS-05 CAS-06 CAS-10 CAS-09 RUN-03 CAS-11 CAS-07 ONE-02 TST-02

- **Branch:** `test/ready-suites`. **Read:** [testing.md](testing.md), [test-cases.md](test-cases.md), `wallet/docs/testing.md` §7 to §10.
- **Never:** correct the product, read its code before the first exploring run, or change an expectation without the place in a document.
- **Two sessions** may share this role: one writes the cases for the tester, one builds the test client and the suites.

### `DOCS`

**Order:** DOC-01 DOC-10 DOC-11 DOC-09 DOC-02 DOC-03 DOC-04 DOC-05 DOC-06 DOC-07 DOC-08 DOC-13 DOC-14

- **Branch:** `docs/ready-manuals`. **Read:** [documentation.md](documentation.md). Writes from the running system and the documents, not from the code.

## 7. People

### `TESTER`

**Order:** ONE-01 DOC-15 TST-01 TST-03 TST-04

- Begins when RUN-06 is done: accounts, app and reset button are there. Reads [test-cases.md](test-cases.md) first.

### `MAINTAINER`

**Order:** BAS-07 BAS-09 PRE-01 PRE-12 HRD-24 PRE-16 PRE-17

- First the decisions D-01 to D-07 and D-21, then what others need time for ([overview §7](README.md#7-begin-now-because-others-need-time)).
