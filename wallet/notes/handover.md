<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-->

# Handover of the leading session, 2026-12-27

The leading session stops here because its weekly limit is reached. Everything that is needed to go
on stands in the repository. Read this file, then [open-findings.md](open-findings.md).

## 1. State

| Question | Answer |
|---|---|
| Rows built (`WIP`), with area money | 1,989 of 2,512 (79 %). No row is `DONE`: the independent reviews are parked |
| Leading branch | `claude/cool-cerf-suik3f` holds all joined work. On 2026-12-27 the tests of every crate that changed are green, also guard, PIN service and watch, and the list of libraries |
| Central branch `plux3_cld` | Equal to the leading branch since 2026-12-27 |
| Area money | Task M2 on `feat/m2-services`, moving again: `6294cdc48` on 2026-12-27. Not joined, not reviewed |
| Area people | Task M3 on `feat/m3-merchants`. Nothing uploaded when this was written; the session goes on by itself |
| What runs as real programs together | Watch, guard, PIN service, people, identity, services, staff, risk, connector, engine. A transfer between two wallets completes with the real fraud check and the real level of the customer, called inside the program of the engine, not yet over the network |
| What does not work yet from end to end | No customer signs in through the real programs; no approval reaches the engine; no phone can be registered |

## 2. The four questions are answered

The documents answered all four ([W-0026](../docs/adr/w-0026-answers-from-the-documents.md)). The
documents are changed, and the code of no. 1 to 3 except the lift by the person. What has to follow in the code:
[open-findings.md](open-findings.md), "Code after W-0026".

| # | Question | Answer |
|---|---|---|
| 1 | `x509-parser` in guard, PIN service and watch? | No. The short list forbids it, and `rustls-webpki`, already on it, reads the same |
| 2 | What stays open after "Stop everything"? | For the person's own stop what `trust.md` §4 says; for every other stop nothing |
| 3 | First access administrators? | The persons on the signed list of the key ceremony, until two others hold the right |
| 4 | Who checks the hardware proof of a phone? | The platform's server; the wallet takes its signed result as a condition (CR-0013) |

## 3. Unfinished work

Three helpers were stopped in the middle by the limit. Their orders are complete and can be given
again as they stand (`wallet/areas/orders/`).

| Order | Branch with what exists | State | Next |
|---|---|---|---|
| `o-model-1.md`: independent money model and random runs against the engine | `work/model-1` | The model compiles; the crate of the runs (`tests/moneyrun`) has 10 compiler errors, so nothing has been run and no statement about faults is possible. Not reviewed | Finish points 3 to 7 of the order, write the note |
| `o-frame-22.md`: sign-in with a code by SMS through the real programs | `work/frame-22` | Points 1 to 3 begun: rules of messages from a signed file, sending through `wallet-connector`. Not reviewed, not known to compile | Compile, then points 4 to 6 |
| `o-cross-1.md`: twelve rows between the modules | none | Nothing written | Start new |

The first line of an order (`@w`) names a folder of a worktree; change it to a folder of the new
machine. `order.sh` makes the worktree with a new branch; for the first two merge the branch above
into it.

## 4. The next steps, in this order

1. Points 4 and 6 of "Code after W-0026" ([open-findings.md](open-findings.md)); 1, 2, 3 and 5 are done.
   Before 4 a design: how every program checks the keys of a person who lifts the own stop.
2. Finish `frame-22`, then the registration of a phone (§2, no. 4), PIN and guard: a customer signs
   in through the real programs.
3. Approvals over the network: a line for `identity.VerifyApproval` in the register of calls, so that
   `identity` sees the session; then the first operation that declares its content (`Marked`).
   Without this no payment may rely on an approval from another phone.
4. A payment from the edge to the ledger through the real programs, with crash tests.
5. Finish `model-1`; every fault of money that it finds comes before anything else.
6. Join M2, then M3: review, merge, tests of the modules, `make -s wallet-registers`, then a new
   prompt for the session. When M2 is joined, rename `PricingError` to `PricingFault` in `movement`
   (`api`, `claims`, `engine`, `exchange`, `process`, `quote`) and give each tax its account
   `2500.<name>` in the tests that open `2500`.
7. `cross-1`, then the test suites that are still missing: fuzzing, intruders in each part, journeys,
   comparison of pages. The list by reason stands in [audit-1.md](audit-1.md) under "Missing".
8. The parked list: [open-findings.md](open-findings.md), then the independent reviews.

About 130 of the 212 open rows of the cross-cutting documents cannot be finished by writing code:
they need real servers, load on reference hardware, drills, custodians, phones, a bank or outside
testers.

## 5. How the leading session works

- Orders, helpers and rules: [../areas/README.md](../areas/README.md). At most three helpers at once,
  the smaller model; one narrow goal for each order works better than a list.
- Review of a finished helper: read the difference in `src` and in the documents, merge with
  `--no-commit --no-ff`, look for conflicts before committing, record weaknesses in
  `open-findings.md`, then test.
- `wallet/scripts/orders/check.sh "<crate> --all-features" …` runs the tests of the named crates, the
  lints of the workspace and the checks of generated files and libraries. Docker must run.
- After a new field in `wallet/proto` or a changed register of a part:
  `WALLET_PICTURE=add cargo test -p reqcheck --test rules`.
- The disk is small: delete `target` folders of finished worktrees.
- Two worktrees never share one `target` folder: cargo takes a program of the other copy for its own,
  and a test then judges the wrong code. Compiled parts of a shared folder are cleared before the check.
- Standing rules of the maintainer: no CI files until told, no pull request until told, never `main`,
  no force, no skipped hooks, new libraries only with approval, who may call an operation is never
  changed by a helper, no real money before the findings are empty and the reviews are done.
