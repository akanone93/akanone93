<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-->

# Handover of the leading session, 2026-12-29

Everything that is needed to go on stands in the repository. **The tasks and who does them:
[../areas/finish.md](../areas/finish.md).** Then [open-findings.md](open-findings.md).

## 1. State

| Question | Answer |
|---|---|
| Rows built | 2,171 of 2,553 (85 %), three of them `DONE`; 41 rows were added by [W-0028](../docs/adr/w-0028-one-running-system.md). The independent reviews are parked |
| Branches | `claude/cool-cerf-suik3f` and `plux3_cld` are equal and hold everything, also the tasks M2, M3 and M4 |
| What runs as real programs together | Watch, guard, PIN service, people, identity, services, staff, risk, connector, engine. A transfer between two wallets completes with the real fraud check and the real level of the customer, called inside the program of the engine, not yet over the network |
| What does not work yet from end to end | No customer signs in through the real programs; no approval reaches the engine; no phone can be registered; eleven modules are built and tested but run in no program; no program delivers events or runs a job, and 80 legal keys change nothing ([audit-2](audit-2.md)) |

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

| Order | Branch with what exists | State | Belongs to |
|---|---|---|---|
| `o-model-1.md`: independent money model and random runs against the engine | `work/model-1` | The model compiles; the crate of the runs (`tests/moneyrun`) has 10 compiler errors. Not reviewed | L5 |
| `o-frame-22.md`: sign-in with a code by SMS through the real programs | `work/frame-22` | Points 1 to 3 begun. Not reviewed, not known to compile | L1 |
| `o-cross-1.md`: rows between the modules | none | Nothing written | F5 |

The first line of an order (`@w`) names a folder of a worktree; change it to a folder of the new
machine. `order.sh` makes the worktree with a new branch; for the first two merge the branch above into it.

## 4. The next steps

The building session does F1 to F12. The leading session joins each `READY`: review of the difference,
merge, tests of the modules, `make -s wallet-registers`, lints, push to `plux3_cld`. It then does L1 to L8,
in this order; every fault of money that L5 finds comes before anything else.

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
