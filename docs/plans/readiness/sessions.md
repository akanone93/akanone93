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

Shorter, with the same meaning, for a session that can read this file:

```text
Your role is ROLE in the lead's plan. Fetch the branch plux3_cld, open docs/plans/readiness/sessions.md and follow the start
text of §1 for this role. Begin with the first task that can start.
```

## 2. The four sessions of the first wave

AI and USSD continue where they stopped, with their branch and their own plan. `P-RUNTIME` and `W-CORE` are new. Lines that begin with "My answer" are
decisions of the maintainer: whoever pastes the text gives them. Delete a line if you do not agree.

### `P-AI`

**Order:** BAS-01 FPL-31 FPL-32 FPL-33 FPL-34 FPL-35 FPL-36

- **Branch:** as before; finished slices go to `plux3_cld`.
- **First:** the app skeleton (A6.3) exists only in the session. Save it before anything else.
- **Waits:** FPL-34 for the key of the evaluation (D-08); go on with FPL-32 and FPL-33 meanwhile. FPL-35 for the end of USSD.
- **Others wait for you:** the test cases of the platform (CAS-07) for FPL-36.
- **Not yours:** the outside penetration test (PRE-20), MCP, everything of USSD.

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

**Order:** BAS-02 FPL-22 FPL-23 FPL-02 FPL-21 FPL-24 FPL-25 PRE-11

- **Branch:** as before; finished slices go to `plux3_cld`.
- **Why FPL-02:** the approval in the app, which this session has just built, stands on the same sheet and the same key. It takes one large task off the
  longest chain.
- **Others wait for you:** `P-RUNTIME` with the secret input for the form of the confirmed content, the wallet's sign-in with FPL-02, the AI session with
  FPL-35, the wallet over USSD with FWA-25.
- **Not yours:** menus of the wallet, AI, the speed on the reference machine (PRE-05).

```text
Continue in the role P-USSD. The lead has checked your report against plux3_cld; it holds. Your next tasks and my answers:

My answers
1. Token exchange: yes to both new uses, "plux:messaging" and "plux:approval", off by default.
2. ADR-0128: yes, add list, erase, export and the hand-over of personal-data requests.
3. Licence: separate, do not relicense. The command-line tool links not only adapters and simulator but also the executor
   (textrt), textchan and the renderer. Make "plux ussd simulate" and "plux ussd contract" a small AGPL program that the tool
   starts. Only the general helpers httpx and netsim become Apache-2.0. A test fails when the tool links AGPL code again.
4. A bank at a private address: yes, off by default, per connection, by an administrator, as the gateway already has it.
5. CR-0007 (D1 to D3) and CR-0009 (D1, D2): as recommended there. Build both now. No pull request.

Order
1. Fetch plux3_cld and read the section P-USSD in docs/plans/readiness/sessions.md.
2. FPL-23: merge the approval in the app (migration 0090), finish sendSms from the phone, close CHN-027 and USSD-028, and
   carry out answers 2 to 4.
3. FPL-02: the confirmation sheet for any application (CR-0009). Push the form of the content and its test vectors first:
   the runtime session and your PIN gateway use the same form.
4. FPL-21: the small PIN gateway (CR-0007), contract first.
5. FPL-24: the role ussd in the cluster test, then close P17.

The reference machine (NFR-050 to 053) and a real operator come later and do not hold you. Push each finished slice to
plux3_cld, with the state of the task in the same commit. Never force, never --no-verify, never to main. Report in at most eight lines.
```

### `P-RUNTIME`

**Order:** FPL-01 FPL-03 FPL-04 FPL-05 FPL-06 FPL-09 FPL-07 FPL-08 FPL-10 FPL-12 PRE-06

- **Branch:** `feat/ready-runtime`. **Read:** the requests CR-0009 to CR-0013 in the letter box, `packages/AGENTS.md`, `docs/engineering/security-practices.md`.
- **Where:** on the maintainer's computer, because the first four tasks end with a proof on a real phone.
- **Others wait for you:** the whole wallet app. After each function, tell the letter box and set the file in `wallet/plugins/platform` through a request.
- **Not proven there:** iOS. It needs a Mac and an iPhone (D-14); name it in the report instead of marking it done.

```text
You follow the Apply Register session, on the same computer and in the same folder. Your role is P-RUNTIME in the lead's
plan for the whole project. The wallet app waits for you: your first three tasks decide how fast everything is ready.

My answers
1. CR-0010, CR-0012 and CR-0013: as recommended there. CR-0008 and CR-0011: yes. CR-0009 is agreed too; the USSD session
   builds it (FPL-02) and pushes the form of the confirmed content first.

Order
1. Fetch plux3_cld. Read AGENTS.md, docs/plans/readiness/README.md (§3 to §5), the section P-RUNTIME in
   docs/plans/readiness/sessions.md, and the requests on the branch "coordination".
2. Short first slice: make sure that no old worktree holds unpushed work. Rebuild the local stack from the newest plux3_cld and look
   at the three last fixes on the phone and in Studio (forced rollback, Stepper at 200 %, grid on the canvas). Run make studio-e2e.
   Repair what fails.
3. FPL-01 sealed calls, FPL-03 session, secret input and request key, FPL-04 proven keys, FPL-05 form for money; then the
   rest of your section. Push the contract and test vectors of each function first, so that the wallet builds against them.
4. Prove each function on the phone. If it is not connected, go on and ask me for it once.

Work on feat/ready-runtime. Bring each finished slice to plux3_cld: fetch, merge, run the checks of the changed areas, push, with the
state of the task in the same commit. Never force, never --no-verify, never to main, no pull request. Search the documents before you
ask me; one short question with your recommendation. Report in at most eight lines.
```

### `W-CORE`

**Order:** FWA-01 FWA-10 FWA-14 FWA-11 FWA-13 FWA-12 FWA-16 FWA-15 FWA-17 FWA-18 FWA-19 FWA-21 FWA-02 RUN-02 HRD-14 HRD-17 PRE-10

- **Branch:** `feat/ready-wallet-core`. **Read:** `wallet/AGENTS.md`, `wallet/notes/m5-handoff.md`, [findings.md](findings.md).
- **First** the sheet of questions (FWA-01), because most of the later tasks wait for its answers; then FWA-10 without waiting for them. One slice for
  each called module: `settlement`, `ledger` and `pricing-limits` first.
- **With the first slice:** `make dart-analyze` reports two errors in `wallet/backend/kit/errors`.
- **Two sessions** may share this role, the one with the most work in stage 1. They divide FWA-10 by called module, and each
  takes its half of the numbers in §5 of the overview.
- **Never:** `wallet/guard`, `wallet/watch`, `wallet/proofs`; the engine program and sign-in belong to `W-ENGINE`.

```text
You work on the repository akanone93/akanone93 in the role W-CORE of the lead's plan. You build the wallet system: a
payment system under attack. Its parts are built; you make them one running system.

Order
1. Fetch plux3_cld. Read AGENTS.md, wallet/AGENTS.md, docs/plans/readiness/README.md (§3 to §5), the section W-CORE in
   docs/plans/readiness/sessions.md, and wallet/notes/m5-handoff.md.
2. FWA-01: one sheet with the questions that only I can answer, each with your recommendation. Search the documents first and drop what
   they answer. Show me the sheet and go on without waiting.
3. FWA-10: 195 calls between programs are refused today, because the called program does not answer. One slice for each
   called module; begin with settlement, ledger and pricing-limits. Then the rest of your section.

Rules
- Unknown is never a yes. Money is whole minor units; no payment is lost, doubled or half saved, even after a crash. Money rules are
  enforced in the database and tested as the module's own role. No secrets or personal data in code, logs, errors or events.
- Test refusals, limits, repeats, races and crashes. Never weaken a requirement or a test. Claim only what you ran.
- Access rights, signing, PIN, sessions, approvals and new libraries are my decision: one short question with your recommendation.
- Never touch wallet/guard, wallet/watch or wallet/proofs.
- Work on feat/ready-wallet-core. Bring each finished slice to plux3_cld: fetch, merge, run the checks of the changed parts, push, with the
  state of the task in the same commit. Never force, never --no-verify, never to main, no pull request, no CI files.
- Save tokens: read only what the task names, test only what you changed, report in at most eight lines.
```

## 3. The lead

### `LEAD`

**Order:** BAS-03 CAS-01 ONE-03 HRD-28 TST-05

- **Coordination only** (maintainer, 2026-12-30): keeps this plan, looks where each session stands, finds what blocks whom, collects the
  questions for the maintainer, says when a gate is open, reports.
- **Never:** builds, tests or reviews the products. It changes this folder and the work logs, nothing else.

## 4. Wallet

`W-CORE` stands in §2.

### `W-ENGINE`

**Order:** FWA-06 FWA-03 FWA-05 FWA-20 FWA-08 RUN-01 RUN-06

- **Branch:** `feat/ready-wallet-engine`. **Read:** `wallet/AGENTS.md`, `wallet/notes/m5-handoff.md`, [findings.md](findings.md).
- **First** money that leaves, which waits for nobody. Beside it the wallet's side of sign-in (FWA-03), as soon as `P-RUNTIME` has pushed the first contract.
- **With `W-GUARD`:** the forms both sides share (`wallet/proofs`) are agreed first, in one small change that both read.
- **Never:** guard, PIN service, gates, watch.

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

`P-RUNTIME`, `P-USSD` and `P-AI` stand in §2.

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

**Order:** ONE-01 DOC-15 TST-01 TST-03 PRE-19

- Begins when RUN-06 is done: accounts, app and reset button are there. Reads [test-cases.md](test-cases.md) first.

### `MAINTAINER`

**Order:** BAS-07 BAS-09 PRE-01 PRE-12 PRE-20 PRE-18 PRE-16 PRE-17

- Now only the decisions about features. Everything that needs other people or money is parked until stage 5 ([overview §7](README.md#7-parked-until-stage-5)).
